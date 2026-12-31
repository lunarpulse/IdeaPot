---
type: epic
title: "외부 connector 입력: 온라인·GitHub·Slack"
parent: initiative-ideapot-shared-context
covers: [I2]
after: []
assignee: ""
risk: high
status: in-progress
---

# 외부 connector 입력: 온라인·GitHub·Slack

## Description

구성원이 허용된 GitHub 문서·Slack 대화·온라인 자료를 출처·접근 경계와 함께 가져오고, 원본의 변경·철회·접근 상실이 에픽 3의 변경 추적으로 이어진다. 파일·오프라인 입력은 `epic-inputs-and-change`가 맡는다. Teams 대화는 이월했다(Notes).

## Outcome

구성원이 외부 connector 자료를 출처와 접근 경계가 보이는 근거로 넣고, 원본이 바뀌거나 철회되거나 접근할 수 없게 되면 그 자료에 연결된 판단만 다시 검토한다.

## Requirements

- I2/CAP-2 (부분: connector 채널): Git(repo·경로·revision, 최신/검토 버전 구분, 권한 확대 금지; GitHub가 1차 대상), Slack(발화자·시각·대화 범위·현재 접근 경계, 메시지 속 합의 자동 승격 금지), 온라인(출처·제공자·수집 시각·버전)을 원본·기여자·버전과 연결한다. Teams 채널은 이월했다 (EXPERIENCE S-05 :125-132, spec:28-30).

## Done when

1. Git 문서가 허용된 repo·경로·revision과 함께 등록되고 최신과 검토된 버전이 구분되며 repo 권한을 넓히지 않는다.
2. Slack 대화 범위가 발화자·시각·출처·현재 접근 경계와 함께 등록되고, 메시지 속 합의가 팀 합의로 자동 승격되지 않는다.
3. 온라인 자료가 출처·제공자·수집 시각(가능하면 버전)과 함께 등록된다.
4. connector 원본의 변경·철회·접근 상실이 에픽 3의 원인 기록과 재검토 표시로 이어진다.
5. connector별 접근 제약과 예산(OQ-5)이 versioned config로 적용되고 실패는 미확인으로 남으며, 흐름이 compose 배포 프로필 e2e와 spec의 경험 게이트를 통과하고 가져오기의 진행 상태를 표시한다.
6. GitHub와 Slack은 가짜 서버 검증에 더해 실제 서비스 연결로 등록·새로고침·접근 상실을 확인한다. 그 전에는 실제 서비스 호환을 주장하지 않는다.

## Boundaries

connector 인증·가져오기·동기화. Not: 파일·오프라인 입력(epic-inputs-and-change), 원문 삭제(epic-audit-and-deletion), 영향 재논의(epic-officialization-and-impact), Teams 대화(이월, Notes).

## References

- spec — _bmad-output/initiative-ideapot-shared-context/spec-ideapot-shared-context/spec-ideapot-shared-context.md, CAP-2·3
- design — _bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md, S-05 입력별 원본·출처 경로
- constraint — _bmad-output/initiative-ideapot-shared-context/architecture-ideapot-shared-context/architecture-ideapot-shared-context.md, AD-4·AD-7·AD-8·AD-12
- decisions — _bmad-output/initiative-ideapot-shared-context/spec-ideapot-shared-context/open-decisions.md, OQ-5·DF-3
- change — _bmad-output/initiative-ideapot-shared-context/change-ux-conformance-pilot-first/change-ux-conformance-pilot-first.md, §4.4 E-2·E-3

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
- Decision: GitHub와 Slack 연동은 유지한다. 엔트리 1–3을 지금 닫고, 남은 엔트리는 epic-pilot-readiness 뒤로 옮겨 change-ux-conformance-pilot-first의 규약 위에서 다시 계획한다. Teams(엔트리 10)는 이월한다 (사용자 결정, 2026-11-12, D63).
- Waits on epic-experience-conformance, epic-facilitation-initiative and epic-pilot-readiness because: S-05의 connector 화면은 새 사안 구성·공용 컨트롤·문구 카탈로그 위에 놓이고, 가져오기는 진행 상태 표시 규약(14.1)을 쓰며, 실제 서비스 확인에는 DF-3 결정(13.1)과 secret 운영 절차(13.3)가 필요하고 시험 연결을 파일럿 프로필(13.2)에 더한다. 남은 엔트리는 epic-pilot-readiness 전체 뒤(13.10)에 시작한다. 같은 AI 맥락 조립·모델 호출·S-12 화면을 epic-facilitation-initiative와 epic-pilot-readiness가 먼저 바꾸기 때문이다. 엔트리 1–3은 이 대기에 걸리지 않는다. 그래서 epic 파일의 `after`(epic 전체 gate)는 비워 두고 엔트리 4, 5, 6, 14의 `after`에 적는다.
- Guard: 엔트리 5 전에는 e2e 프로필 밖 배포에서 `IDEAPOT_CONNECTORS_CONFIG`를 설정하지 않는다. connector 자료의 본문은 지금도 AI 맥락에서 빠지고 사안 공유가 거절되지만, connector 자료를 인용한 주장·개념·공식 기록을 AI 맥락에서 보류하고 외부 전달 후보에서 빼는 처리(엔트리 5)는 아직 없다. `docs/connector-credentials.md`의 production override 예시는 이 Guard보다 앞서 쓰였으므로 엔트리 3을 닫을 때 Guard 문장을 더한다.
- Rebase 규칙: 엔트리 4–9, 11–13을 시작하기 전에 계획 파일을 아래 규칙으로 다시 쓴다. 규칙은 엔트리 설명과 기존 계획 파일의 지시보다 우선한다 (change-ux-conformance-pilot-first §4.4 E-3, 2026-11-12).
  1. 화면: S-05의 connector 경로는 epic-experience-conformance가 만든 사안 구성, 공용 컨트롤, 문구 카탈로그(한국어·영어) 위에 만들고 경험 게이트를 통과한다. 엔트리 설명과 계획 파일이 지시한 `crates/web/src/workbench.rs`와 `sharing.rs`의 직접 확장은 그 구조로 바꾼다.
  2. 진행 상태: 미리보기·등록·새로고침은 epic-facilitation-initiative의 진행 상태 표시 규약을 쓴다. 서버가 실제로 지난 단계만 표시한다. 엔트리 1의 온라인 경로에도 엔트리 6이 적용한다.
  3. 실제 서비스: 가짜 서버 검증은 그대로 두고 GitHub와 Slack의 실제 연결 확인(엔트리 14)을 더한다.
  4. AI 맥락: connector 자료를 AI 맥락에 넣을지는 epic-pilot-readiness 엔트리 1의 결정을 따른다. 결정 전에는 엔트리 5의 기본안(제외와 누락 표시)을 지킨다.
  5. 거절·오류·사유 문장: 코드로 전달하고 문장은 카탈로그에서 고른다. "같은 거절 문장"으로 적힌 검사는 같은 거절 코드로 읽는다. 제품이 만들어 보이는 사유·상태 문장(엔트리 6의 접근 상실 사유 포함)도 화면에서는 닫힌 코드로 판별해 카탈로그 문장으로 보인다. 저장 형식을 바꿀지는 다시 계획할 때 정한다.
  6. e2e: 가짜 connector 제어 helper는 `e2e/support.ts`의 공용 helper 규약을 따른다.
- Decision: 엔트리 14(실제 GitHub·Slack 연결 확인, hitl)를 더한다. Refactor sweep(12)은 14 뒤, 통합 e2e suite(13)는 12 뒤다. 실제 서비스에서 드러난 adapter 차이를 정리와 통합 suite 전에 반영하기 위해서다 (change-ux-conformance-pilot-first §4.4 E-3, 2026-11-12).
- Dropped: 엔트리 10(Teams 대화 범위 connector)은 이 epic에서 내린다. Slack과 GitHub만 유지하고 Teams는 이월한다는 결정에 따른 것이다. 계획 파일 `story-connector-teams-plan.md`는 보존한다. 재진입 조건은 실제 사안 파일럿에서 필요가 확인되고, DF-3 결정이 있으며, 실제 서비스 연결로 확인할 수 있을 때다. 재진입은 새 엔트리로 인셉션하고 엔트리 9의 대화 범위·인용 정규화·경계 표지·합의 비승격 규약과 이 epic의 Rebase 규칙을 따른다 (사용자 결정, 2026-11-12).
- Decision: 엔트리 4–9, 11의 계획 파일을 `draft`로 되돌렸다. 내용은 그대로이며 시작 전에 Rebase 규칙으로 다시 계획한다. 다시 쓸 지시의 위치는 검증 기록에 있다: 화면 직접 확장(scope·sharing·refresh·git·git-versions·slack·attention 계획의 `workbench.rs`·`sharing.rs`·`sharing_policy.rs` 지시), 임시 진행 문구("Checking the source…", "Fetching…", "Comparing…"), 고정 영어 거절과 표면 코드가 든 링크 문구("Open the material (S-05)"), 실제 서비스 smoke를 deferred로 둔 문장, attention 계획의 Teams 행 (사용자 결정, 2026-11-12).
- Decision: 2026-11-12의 re-slice(엔트리 4·5·6·7·11·12·13의 수정, 엔트리 14 추가, 엔트리 10 dropped, 계획 7개 draft)를 승인했다. 엔트리 5의 `unknown`은 열려 있다 (사용자 승인, 2026-11-12).
- Decision: connector 자료는 파일럿에서 AI 맥락에 넣지 않는다(13.1, D82). 엔트리 5는 지금의 제외를 유지하고 인용한 기록까지 넓히며 "일부 관점이 빠짐"으로 표시한다. connector 출처를 허용하는 opt-in과 숨은 문자 거절 집합은 어느 엔트리도 만들지 않는다. 엔트리 5의 `unknown`은 이 결정으로 닫았다 (사용자 결정, 2026-11-12).
- Decision: 엔트리 6의 가져오기 진행 상태는 epic-facilitation-initiative 엔트리 1의 요청 응답 스트림 규약을 쓴다 (사용자 결정, 2026-11-12, D77).
- Decision: 엔트리 4는 epic-pilot-readiness의 정리(13.10)를 더 기다리지 않는다 (사용자 결정, 2026-12-12, 2026-11-12의 "남은 엔트리는 epic-pilot-readiness 전체 뒤" 결정을 바꾼다). 가짜 connector로 하는 4–9·11은 사람 대기와 병행해 만든다(13은 12 뒤다). 시작 전에 draft 계획을 Rebase 규칙으로 다시 쓴다. 실제 GitHub·Slack 연결 확인(14)은 13.15·13.17·13.3과 9 뒤로 남고, 정리(12)와 통합 suite(13)의 순서는 그대로다. 같은 공유 파일 충돌 때문에 4–11은 계속 순차다.
- Decision: 11.14의 실제 서비스 단계는 사용자가 시험용 secret과 저장소·workspace를 주면 에이전트가 수행하고 사용자가 기록에 서명한다. 런북은 epic-pilot-readiness 엔트리 22가 맞춘다 (사용자 결정, 2026-12-23).
- Assumption (2026-12-19): 11.13 uses only the fake connector, so it need not wait for the live GitHub and Slack checks in 11.14. The refactor sweep (11.12) follows both: it must pass the compose suite that 11.13 delivers.
- Decision (2026-12-24, the user asked for the epics to be built autonomously): the refactor sweep (11.12) no longer waits for 11.14. Its only recorded cleanup is a browser assertion that needs no live service. Adapter changes that the live check calls for become their own tickets.
