---
type: epic
title: "외부 connector 입력: Git·Slack/Teams·온라인"
parent: initiative-ideapot-shared-context
covers: [I2]
after: []
assignee: ""
risk: high
---

# 외부 connector 입력: Git·Slack/Teams·온라인

## Description

구성원이 허용된 Git 문서·Slack/Teams 대화·온라인 자료를 출처·접근 경계와 함께 가져오고, 원본의 변경·철회·접근 상실이 에픽 3의 변경 추적으로 이어진다. 파일·오프라인 입력은 `epic-inputs-and-change`가 맡는다.

## Outcome

구성원이 외부 connector 자료를 출처와 접근 경계가 보이는 근거로 넣고, 원본이 바뀌거나 철회되거나 접근할 수 없게 되면 그 자료에 연결된 판단만 다시 검토한다.

## Requirements

- I2/CAP-2 (부분: connector 채널): Git(repo·경로·revision, 최신/검토 버전 구분, 권한 확대 금지), Slack/Teams(발화자·시각·대화 범위·현재 접근 경계, 메시지 속 합의 자동 승격 금지), 온라인(출처·제공자·수집 시각·버전)을 원본·기여자·버전과 연결한다 (EXPERIENCE S-05 :125-132, spec:28-30).

## Done when

1. Git 문서가 허용된 repo·경로·revision과 함께 등록되고 최신과 검토된 버전이 구분되며 repo 권한을 넓히지 않는다.
2. Slack/Teams 대화 범위가 발화자·시각·출처·현재 접근 경계와 함께 등록되고, 메시지 속 합의가 팀 합의로 자동 승격되지 않는다.
3. 온라인 자료가 출처·제공자·수집 시각(가능하면 버전)과 함께 등록된다.
4. connector 원본의 변경·철회·접근 상실이 에픽 3의 원인 기록과 재검토 표시로 이어진다.
5. connector별 접근 제약과 예산(OQ-5)이 versioned config로 적용되고 실패는 미확인으로 남으며, 흐름이 compose 배포 프로필 e2e로 통과한다.

## Boundaries

connector 인증·가져오기·동기화. Not: 파일·오프라인 입력(epic-inputs-and-change), 원문 삭제(epic-audit-and-deletion), 영향 재논의(epic-officialization-and-impact).

## References

- spec — _bmad-output/initiative-ideapot-shared-context/spec-ideapot-shared-context/spec-ideapot-shared-context.md, CAP-2·3
- design — _bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md, S-05 입력별 원본·출처 경로
- constraint — _bmad-output/initiative-ideapot-shared-context/architecture-ideapot-shared-context/architecture-ideapot-shared-context.md, AD-4·AD-7·AD-8·AD-12
- decisions — _bmad-output/initiative-ideapot-shared-context/spec-ideapot-shared-context/open-decisions.md, OQ-5·DF-3

## Notes

- Waits on epic-inputs-and-change because: 입력 채널·출처·미확인 모델과 변경 원인 기록을 이어 쓴다.
- Decision: 외부 connector 채널(Git 문서, Slack/Teams, 온라인)은 에픽 3(파일·오프라인 입력)에서 분리해 이 에픽이 맡는다 (사용자 결정, 2026-10-28).
- Open question: connector 자격 증명의 저장·회전을 누가 소유하고 누가 정하는지. 이 에픽 인셉션 전.
- Open question: OQ-5 connector별 접근·지원 제약과 크기·처리 시간 예산. 각 connector 스토리 승인 전.
- Note: 에픽 5(`epic-officialization-and-impact`)는 이 에픽을 after에 둘 필요가 없다. 변경 원인 기록은 에픽 3의 일반 기제이고 connector는 생산자만 추가한다.
- Waits on epic-officialization-and-impact, epic-facilitation-depth and epic-artifacts-and-handoff because: 채택된 원본 변경은 재논의 반응(5.8)으로 이어지고, attention(4.7·7.11)과 출처 폐쇄형 외부 전달 적격성(7.8)·KF 통합 suite(7.13)를 이어 쓴다. 에픽 1–7이 이미 만들어졌으므로 initiative 순서에서 이 에픽을 에픽 7 뒤로 옮긴다 (에픽 11 인셉션 제안, 2026-11-11, 사용자 승인 2026-11-11).
- Source conflict: epic-inputs-and-change Decision(접근 상실은 원본 위치 접근 불가 source 이벤트) — connector 접근 상실은 회복될 수 있음 vs `crates/domain/src/source.rs`의 `MaterialAccessLost`는 보고자별 집합에 더해지기만 하고 회복 이벤트가 없으며 `MaterialWithdrawn`은 등록자만 기록한다. 엔트리 6이 회복 사실을 더하고 철회는 등록자 확인으로 둔다.
- Source conflict: `crates/application/src/ports/acquisition.rs` 주석은 git·URL adapter를 "Epic 4"로 미뤘다고 쓰지만 이 port는 `markdown_body`를 이벤트에 담는 artifact import(AD-4 충돌) 전용이다. connector는 이를 확장하지 않고 새 `ConnectorFetchPort`로 자료(`source`)를 등록한다.
- Decision: tracer는 1의 온라인 자료(허용된 웹 문서) → 등록자 전용 자료 → S-05 출처·제공자·수집 시각·버전 표시다. 실패·예산(2), 자격 증명(3), 사안 범위(4), 공유·파생 경계(5), 새로고침·원인 연결(6)을 공통 규약으로 먼저 세우고 Git(7–8), Slack(9), Teams(10), attention(11)이 이어 쓴다 (D1, 에픽 11 인셉션 제안, 사용자 승인 2026-11-11, 2026-11-11).
- Decision: 엔트리 1–11은 `DomainEvent`·codec·topic 귀속·`source.rs`·`services/connector.rs`·S-05 `workbench.rs`·test-kit 가짜 서버와 compose 등 공유 파일 충돌 때문에 순차 실행하고, 12는 정리만, 13은 가짜 connector를 쓰는 PG·Turso compose 통합 suite다 (사용자 승인 2026-11-11, 2026-11-11).
- Decision: 자격 증명 Open question의 기본안 — 운영자가 연결 단위 secret을 소유하고 배포 환경의 secret 파일(compose secret 또는 커밋하지 않는 파일)로 주입하며 비밀 없는 versioned 연결 설정이 파일 이름만 가리킨다. 회전은 파일 교체로 다음 가져오기부터, 폐기·거부는 미확인·접근 상실로 다룬다. secret은 ledger·DTO·로그·span·오류에 두지 않는다 (D2, 사용자 승인 2026-11-11, 2026-11-11).
- Decision: OQ-5 Open question의 기본안 — connector 예산은 `config/input-budget.json` v5의 versioned 값(fixture 기준)이고 모든 실패·초과는 미확인이며 실제 파일럿 값은 DF-3 전에 정한다 (D5, 사용자 승인 2026-11-11, 2026-11-11).
- Decision: 1–13의 사용자 선택 기본안 D1–D9와 영향 엔트리는 `local://epic11-decisions.md`에 있고 사용자가 2026-11-11 권장 기본안으로 승인했다.
- 공통 계약: connector 자료는 등록자 전용으로 시작하고 원본 권한(연결 허용 목록 ∩ 관리자의 사안 허용 범위)을 넓히지 않으며, 사안 내부 공유는 외부 전달·AI provider 전송을 뜻하지 않고 인용한 파생물은 그 제한을 물려받는다. 원본 위치·revision·대화 범위는 `ContentRef`로만 ledger에 남기고 제공자 사용자 id·secret·제공자 오류 본문은 저장하지 않는다. 실패는 '없음'이 아니라 미확인이고 손상된 저장 출처는 `Unavailable`이다. 새 명령은 에픽 7 공통 계약의 prelude(인가 뒤 replay)와 6.1 새 이벤트 체크리스트를 따르며 과거 golden을 갱신하지 않는다.
