---
type: change
title: "경험 정합과 파일럿 우선: 사안 화면 단순화, AI 주도성, connector 재편"
parent: initiative-ideapot-shared-context
status: approved
approved: 2026-11-12
created: 2026-11-12
mode: batch
scope: major
---

# Sprint Change Proposal — 경험 정합과 파일럿 우선

## 1. 이슈 요약

### 1.1 트리거

제품 오너 판단(2026-11-12): 현재 UI는 너무 복잡하고, 한 화면에 너무 많은 것이 직관적이지 않게 배치되어 쓰기 어렵고 인체공학적이지 않다. 실제 모델 사용에서 답변 품질은 좋고 지연은 받아들일 만하지만, 에이전트가 무엇을 하고 있는지 표시가 없어 사용자가 기다리는 동안 상태를 알 수 없다.

트리거가 된 단일 스토리는 없다. 완료된 epic 1–7의 화면이 누적된 결과이며, epic 11 진행 중에 확인됐다. 유형은 "원래 요구(UX 계약)의 미이행"과 "이해관계자가 제기한 새 요구(AI 진행 상태 표시, UI 언어 확정)"다.

### 1.2 핵심 질문: 프로젝트는 약속한 것을 전달하는가

**아직 아니다.** 규칙은 약속대로 지키지만, 약속의 목적과 우아한 경험은 전달하지 못하며, 결과는 검증된 적이 없다.

| 약속 (PRD §3의 해야 할 일, §8) | 기능 | 규칙의 정확성 | 경험 | 결과 검증 |
|---|---|---|---|---|
| ① 목적·범위의 서로 다른 해석 발견 | 있음 (주장·개념·이의, AI 상충 탐지 방식) | 지킴 | 미달: AI가 먼저 묻지 않고 사용자가 호출해야 함 | 없음 |
| ② 자기 관점에서 충분히 이해 | 있음 (핵심 질문, 이해 확인) | 지킴 (버전 고정, 읽음과 분리) | 미달: 절차 부담이 큼 | 없음 |
| ③ 이해한 상태에서 입장 표현 | 있음 | 지킴 (이해·입장·표명 분리) | 미달: 분리가 고지문으로만 보임 | 없음 |
| ④ 불확실성을 보존한 합의를 산출물로 | 있음 (기록상 완료, e2e 통과 기록) | 지킴 | 이 검토에서 미확인 | 없음 |
| ⑤ 새 근거로 필요한 부분만 재검토 | 있음 (최신 아님, 영향 재검토) | 지킴 | 미달: 가장 강한 기능이 화면에서 묻힘 | 없음 |
| 읽기·질문·알림 부담을 늘리지 않음 (NFR-3, SM-C1) | — | — | 미달 (아래 증거) | 없음 |
| 혁신적·직관적·인체공학적·깔끔·복잡하지 않게 (U32) | — | — | 미달 | 없음 |

기능과 규칙의 판정 근거는 완료 기록과 e2e 통과 기록이며, 이 검토에서 직접 실행해 본 범위는 단일 사용자의 탐색·주장·비공개 AI·결정 문구 제안까지다.

### 1.3 증거

실행 관찰(2026-11-12, `ideapot-app-e2e` 이미지, 데모 시드, 가짜 모델, 1440×900):

- 사안 화면 한 장: 스크롤 높이 5,283px, 탭 정지 123개, 폼 14개, 입력 40개, 버튼 29개, 접힌 상세 16개. "Record claim"은 68번째 탭 정지다. 390px 폭에서는 11,115px이다.
- 버튼 29개 중 21개가 배경도 테두리도 없다. `bg-accent-primary`·`text-on-accent`(각 15곳), `border-border-default`(54곳)에 대응하는 토큰이 `style/tailwind.css`에 없다. 정의된 `border-rule`은 바탕과 대비 1.10:1이다.
- 폼 검증은 제출마다 오류를 하나만 보여 주며, 오류 뒤 포커스가 이동하지 않는다. 주장 등록 뒤 새 주장은 폼에서 1,007px 위에 나타나고 폼은 값이 채워진 채 열려 있다.
- 명령 팔레트(⌘K)는 사안 화면에서 명령이 0개다. 로그인 상태에서도 홈에 "Sign in" 링크가 보이고, 로그아웃과 신원 표시가 없다.
- `/nope`는 라우터 내부 오류를 그대로 보여 준다.

계약과 구현의 불일치(scout 실사와 재확인):

- `DESIGN.md`의 토큰(`primary` `#155E55`, `control-border`, `control-min` 44px, 내비게이션 240px, 보조 패널 360px)이 스타일시트에 없다. `style/tailwind.css`는 2026-07-03 이후 바뀌지 않았고, 2026-10-11 이후 215개 커밋 중 이 파일을 건드린 것은 0개다.
- `EXPERIENCE.md`의 19개 컴포넌트 중 `workspace-nav`, `context-header`, `context-views`, `claim-record`, `relation-list`, `source-record`, `action-control`, `input-control`이 구현에 없다. 간단보기/전체작업 전환과 보조 패널도 없다.
- 시안 S-02의 기본 보기는 행동 버튼 약 3개, 입력 0개다(scout 보고).
- 사용자 문구에 내부 표면 코드가 들어 있다(`Impact review (S-09)` 등, `S-NN`이 든 문자열 111개, 테스트 코드 포함).
- UI 문구는 영어이고 생성 고지 한 종류(`생성된 내용(검증 아님)`)만 한국어다. UI 언어 결정 기록이 없다.
- 다크 모드는 spec 비목표(`spec:152`)인데 헤더 토글로 동작한다.

검증 게이트의 사각:

- e2e 64개 스펙은 역할·이름 선택자만 쓰며 스타일·대비·스크린샷·접근성 규칙 단언이 0건이다. 보이지 않는 버튼도 통과한다.
- `xtask`의 a11y 게이트는 legacy `/session` 화면과 홈만 렌더하고 사안 화면은 렌더하지 않는다.
- CI는 Playwright를 돌리지 않는다(`deferred-work.md:85`에 이월 기록).

방향:

- 티켓 106개 중 95개가 `done`이다. 남은 것은 epic 11의 11개(2개 `built`, 1개 `in-progress`, 8개 `ready-for-dev`, 2개 계획 없음)와 미착수 epic 8이다.
- epic 11의 Git·Slack·Teams는 가짜 서버로만 검증하며 실제 연결은 DF-3 뒤다(epic 11 엔트리 7 notes, `deferred-work.md:375`).
- 파일럿 배포(DF-2, DF-3, DF-8)를 맡은 epic이 없다(initiative Notes의 Open question).
- 팀 발표는 아직 하지 않았다. 이 변경 뒤로 미룬다(사용자 확인, 2026-11-12).
- AI는 사용자가 호출할 때만 동작한다. D61·CAP-10이 말하는 자동 질문·자기 질문 경로를 코드에서 찾지 못했다(scout 보고).

### 1.4 사용자 결정 (2026-11-12)

| # | 결정 |
|---|---|
| 1 | epic 11을 보류하고 파일럿을 먼저 한다. epic 11이 방향에 맞지 않으면 수정하거나 폐기한다. |
| 2 | 단계별 화면 구성 채택 여부는 UX 엔지니어와 다른 이해관계자와 논의해 정한다. |
| 3 | 기본 보기 예산은 "쓸 수 있되 너무 적지도 많지도 않게"다. |
| 4 | 간단보기/전체작업 전환은 이번 변경에 포함한다(데모 epic은 이미 닫혔다). |
| 5 | UI 언어를 이번에 정한다: 문구 카탈로그를 도입하고 한국어를 기본, 영어를 두 번째 로케일로 둔다. e2e는 영어 로케일로 고정한다. |
| 6 | 다크 모드와 legacy 화면을 노출하지 않는다. |
| 7 | 합성 사안으로 팀 내부 사용을 허용한다. |
| 8 | AI 초안 제안 범위와 자동 질문 경로를 제대로 구현한다. |
| 9 | AI가 무엇을 하고 있는지 더 알리고 상태를 통지한다. |
| 10 | Slack과 GitHub 연동은 유지한다. epic 11을 이 제안 위로 rebase해 수정한다(승인 조건). |

## 2. 영향 분석

### 2.1 Epic 영향

| Epic | 현재 | 변경 |
|---|---|---|
| 11 `epic-connector-inputs` | 13개 중 2 built, 1 in-progress, 8 ready-for-dev, 2 계획 없음 | **수정(rebase).** 1–3은 지금 닫는다. 남은 엔트리는 epic 13 뒤로 옮기고 이 제안의 새 규약 위에서 다시 계획한다. GitHub와 Slack은 유지하고 Teams(10)만 이월한다. §4.4 |
| 8 `epic-audit-and-deletion` | 미착수, epic 11을 기다림 | **의존 추가.** epic 11을 기다리는 원래 의존은 유지하고 epic 13을 더한다 |
| 12 `epic-experience-conformance` (신설) | — | 사안 화면 단순화, 시각 계약 적용, 문구·로케일, 보기 모드, 경험 게이트 |
| 14 `epic-facilitation-initiative` (신설) | — | AI 진행 상태 표시, 초안 제안 규약, 자동 질문 경로 |
| 13 `epic-pilot-readiness` (신설) | — | 실자료 gate: HTTPS, 백업·복구, 승인 화면, 보안 잔여, 평가 절차 |
| 1–7, 2, 9, 10 | done | 변경 없음. 12가 이들의 화면을 재구성하지만 도메인·서비스·이벤트는 건드리지 않는다 |

새 순서: 12 → 14 → 13 → 11(rebase) → 8 → 실제 사안 파일럿.

순서의 근거:

- 12가 먼저다. 14의 진행 상태와 초안 제안은 12가 만드는 보조 패널과 공용 컨트롤 위에 놓인다.
- 합성 사안 내부 사용과 팀 발표는 12의 마지막 엔트리다. 실자료가 필요 없으므로 13을 기다리지 않는다.
- 11은 13 뒤다. GitHub와 Slack의 실제 연결 확인에는 DF-3 결정과 secret 운영 절차가 필요하고, S-05의 connector 화면은 12가 만드는 구조 위에 놓인다.
- 8은 11 뒤다. 삭제는 connector 입력의 파생물까지 확인해야 완료다(원래 의존).
- 13, 11, 8이 끝나야 실제 팀 자료를 넣는다. 실제 사안 파일럿을 connector보다 먼저 시작하려면 8을 11 앞으로 옮기고 11이 자기 스토리에서 삭제 추적을 더하는 선택지가 있다. 이 제안은 그 선택지를 택하지 않았다.
- 한 checkout에 cargo 실행 에이전트는 하나이므로 epic은 순차 실행한다(`AGENTS.md`).

### 2.2 Story 영향

- 진행 중: 11.3(자격 증명)은 끝낸다. secret 비노출 작업을 반쯤 둔 상태가 완료보다 위험하다.
- `built`: 11.1, 11.2는 정상 검토 절차로 닫는다.
- epic 13 뒤로 이동해 다시 계획: 11.4, 11.5, 11.6, 11.7, 11.8, 11.9, 11.11, 11.12, 11.13. 계획 파일은 보존하고 §4.4의 rebase 규칙으로 고친다.
- 이월: 11.10(Teams). 계획 파일은 보존하고 `deferred-work.md`에 재진입 조건과 함께 옮긴다.
- 추가: 11.14(실제 GitHub·Slack 연결 확인, hitl).
- 완료된 스토리의 롤백은 없다.

### 2.3 아티팩트 충돌

| 아티팩트 | 충돌 여부 | 필요한 변경 |
|---|---|---|
| PRD | 없음. 목표·FR·NFR·§8 그대로 | 변경 없음. 이 변경은 NFR-3과 SM-C1을 이행하는 방향이다 |
| spec | 범위 제약과 충돌하지 않음(29개 capability 유지) | 제약 4건, capability 범위 note 3건, success signal 1건 보완. §4.1 |
| 아키텍처 | AD 변경 없음 | Consistency Conventions 2행, Deferred 1행. §4.2 |
| EXPERIENCE | 계약 미이행이 문제이며 계약 자체는 유효 | 상태 1행, 문구 규칙 2행, Open Decisions 1행. 사안 내 탐색 구성은 UX 세션 결과로 보완. §4.3 |
| DESIGN | 토큰은 그대로 적용 대상 | A-V1 시각 검토를 12.1의 수용 조건으로 명시. §4.3 |
| initiative·tickets·epic | epic 순서와 구성 | §4.4 |
| 결정 기록·열린 결정·deferred-work·README | 기록 불일치 | §4.5 |

### 2.4 기술 영향

- e2e 결합: helper가 `<details>` 요약 문구와 `data-component` 래퍼, `[data-component="topic-workbench"][data-hydrated="true"]`의 가시성에 묶여 있다(`e2e/support.ts:25-69`, `e2e/kf2-demo.spec.ts:298-302`, `e2e/consensus.spec.ts:345-349`). 화면 재구성 전에 helper를 한곳으로 모으지 않으면 스위트가 대량으로 깨진다.
- 문구 카탈로그: e2e는 영어 접근성 이름을 쓴다. 영어 로케일 고정으로 선택자는 유지된다. 로케일은 권한이나 내용을 바꾸지 않는다.
- connector 안전성: connector 자료의 본문은 지금도 AI 맥락에서 빠지고 사안 공유가 거절된다. 그러나 connector 자료를 인용한 주장·개념·공식 기록을 AI 맥락에서 보류하고 외부 전달 후보에서 빼는 처리는 아직 없다(11.5 범위). 따라서 11.5 전에는 e2e 프로필 밖에서 `IDEAPOT_CONNECTORS_CONFIG`를 설정하지 않는다. 기본 `app` 서비스에는 지금도 설정이 없다. (2026-11-12 티켓 검증에서 정정)
- AI 진행 상태: AD-15의 변경 알림은 ledger에 근거한다. 진행 상태는 ledger에 없는 일시 신호이므로 전달 방식을 아키텍처 담당이 정해야 한다.
- 페이지 제목과 내비게이션에도 AD-8 판정이 적용된다. 접근 불가 사안의 제목을 탭 제목으로 흘리지 않는다.
- legacy: `/session` 화면의 서버 함수(`load_artifact`, `post_comment`, `load_comments` 등)는 런타임에 등록되어 있다(서버 시작 로그에서 확인). UI 미노출과 별개로 접근면 축소를 13에서 다룬다.
- 기록 불일치: 세션 수명·승인 재판정 보안 수정은 `epic-platform-hardening`에서 `done`인데 `deferred-work.md:91`은 미해결로 남아 있다.

## 3. 권고 접근

### 3.1 선택지 평가

| 선택지 | 판정 | 노력 | 위험 | 이유 |
|---|---|---|---|---|
| 1. Direct Adjustment: 기존 계획 안에서 epic 추가·재배열 | **가능, 권고** | 높음 | 중간 | 도메인·서비스·이벤트는 그대로 두고 delivery 계층과 순서만 바꾼다. 29개 capability 유지 |
| 2. Rollback | 불가 | 높음 | 높음 | 완료된 스토리의 규칙과 이벤트는 정확하다. 되돌려 얻는 단순화가 없다 |
| 3. PRD MVP Review | 부분만 | 낮음 | 낮음 | 목표와 범위는 그대로다. CAP-2의 Teams 채널만 근거가 생길 때까지 뒤로 미룬다 |

**선택: 1을 기본으로 하고 3의 일부(CAP-2 Teams 채널 연기)를 더한 Hybrid.**

### 3.2 근거

- 문제는 무엇을 만들지가 아니라 어떻게 보이고 어떤 순서로 만드는지다. 승인된 UX 계약이 이미 답의 대부분을 갖고 있다.
- GitHub와 Slack 연동은 실제 연결로 확인할 수 있게 된 뒤(epic 13)에 만들어야 가치를 확인할 수 있다. 화면 정합과 내부 사용은 지금 확인할 수 있다.
- 사용자 결정 8·9는 브리프의 핵심(AI와의 양방향 질문)을 구현 쪽으로 당긴다.

### 3.3 위험과 완화

| 위험 | 완화 |
|---|---|
| 화면 재구성으로 e2e 대량 실패 | 12.2에서 helper를 먼저 통합하고 동작 변화 없이 통과를 확인한 뒤 재구성한다 |
| UX 세션 결과에 따라 12.6 규모가 달라짐 | 12.1을 hitl 엔트리로 먼저 닫고, 12.6 이후 엔트리는 그 결과로 계획한다 |
| 단순화가 이견·불확실성을 가림 | `context-summary`·`detail-disclosure` 규칙을 12의 수용 조건에 넣고 SM-C2를 내부 사용에서 확인한다 |
| 자동 질문이 부담을 늘림 | 명시적 시작, 유한 한도, 소진 시 정지(CAP-10)를 그대로 지키고 SM-C1을 내부 사용에서 확인한다 |
| 진행 상태가 보호 내용을 흘림 | 단계 이름만 보내고 내용·식별자를 넣지 않는다(AD-8). 실제 서버 단계만 표시한다 |
| connector가 반쯤 켜진 채 실자료에 쓰임 | 11.5 전에는 e2e 프로필 밖에서 연결 설정을 두지 않는다는 규칙을 epic 11과 13에 적는다 |
| connector 화면을 옛 구조로 만들어 다시 손봄 | epic 11의 남은 엔트리는 12 뒤에 시작하고, 시작 전에 계획 파일을 rebase 규칙으로 고친다 |
| 카탈로그 전환 중 문구 누락 | 12.12의 게이트가 카탈로그 밖 사용자 문구와 `S-NN`을 잡는다 |

일정: 날짜를 정하지 않는다. 순서와 gate만 정한다. 팀 발표와 합성 사안 내부 사용은 12의 끝이다.

## 4. 상세 변경 제안

### 4.1 Spec (`spec-ideapot-shared-context.md`)

**S-1. Constraints, 첫 마일스톤(D52)**

OLD:
> 간단보기/전체작업 전환은 데모 뒤에 만든다(D59).

NEW:
> 간단보기/전체작업 전환은 데모 뒤에 만든다(D59). 데모 epic이 닫혔으므로 epic-experience-conformance가 만든다(사용자 결정, 2026-11-12, D66).

근거: 사용자 결정 4.

**S-2. Constraints, 화면과 기기 — 문장 추가**

NEW (끝에 추가):
> 이전 세대의 `/session` 작업 화면, 명령 팔레트, 다크 모드 전환은 현재 제품 화면에 노출하지 않는다. 파일은 삭제하지 않는다(D32, D68).

근거: 사용자 결정 6. 다크 모드는 이미 Non-goal이다.

**S-3. Constraints — 항목 추가**

NEW:
> - **UI 언어(D67):** 사용자에게 보이는 문구는 문구 카탈로그 한 곳에서 온다. 한국어가 기본 로케일이고 영어를 두 번째 로케일로 유지한다. 로케일은 권한·내용·맥락 버전을 바꾸지 않는다. UI e2e는 영어 로케일로 고정한다. 내부 표면 코드(S-01..S-12)와 저장 용어를 사용자 문구에 쓰지 않는다.

근거: 사용자 결정 5.

**S-4. Constraints — 항목 추가**

NEW:
> - **경험 게이트(D65):** 화면을 바꾸는 스토리의 완료에는 경험 게이트 통과가 포함된다. 주요 행동의 가시성, DESIGN의 대비 목표, `{spacing.control-min}`, 정의되지 않은 토큰 클래스 0, 카탈로그 밖 문구 0은 차단 기준이다. 기본 보기 예산(스크롤 길이, 기본 보기의 입력·행동 수, 주요 행동까지의 탭 정지)은 UX 세션이 범위로 정하고, 내부 사용에서 확인되기 전까지는 보고만 한다. 차단으로 올리는 것은 사용자 결정이다.

근거: 사용자 결정 3. 수치를 근거 없이 만들지 않는다는 기존 제약을 지킨다.

**S-5. CAP-2 — 범위 note 추가**

NEW:
> - **범위 note:** connector 채널 중 온라인 자료의 기반(등록, 실패·예산, 자격 증명)은 epic-connector-inputs 1–3이 만들었다. GitHub 문서와 Slack 대화 connector는 같은 epic의 남은 엔트리로 epic-pilot-readiness 뒤에 만들며, 가짜 서버 검증에 더해 실제 서비스 확인을 거친다. Teams connector는 파일럿 범위에 남지만 순서를 미룬다: 실제 사안 파일럿에서 필요가 확인된 뒤 다시 인셉션한다. connector가 생기기 전까지 Git 문서는 파일 입력(MD·PDF·DOCX)으로, 대화는 오프라인·직접 기록으로 넣으며 이 경로에는 원본 버전 추적이 없다는 한계를 표시한다(사용자 결정, 2026-11-12, D63).

근거: 사용자 결정 1·10. 범위 삭제가 아니라 순서 조정이며, 한계를 숨기지 않는다.

**S-6. CAP-9, CAP-10 — 범위 note 추가**

NEW (CAP-9):
> - **범위 note:** AI가 구성원에게 먼저 묻는 경로와 AI 작업의 진행 상태 표시는 epic-facilitation-initiative가 소유한다(사용자 결정, 2026-11-12, D70).

NEW (CAP-10):
> - **범위 note:** 첫 마일스톤은 구성원 질문의 한도와 소진만 구현했다. 자동 질문·자기 질문의 시작·차감·소진·명시 재개는 epic-facilitation-initiative가 소유한다(D70).

근거: 사용자 결정 8·9. spec 문구와 구현의 차이를 기록한다.

**S-7. Success signal — 항목 추가**

NEW:
> - **두 번째 마일스톤(D69):** 팀이 합성 사안으로 KF-2를 내부에서 수행하고 팀 발표를 한다. 참가자가 SM-C1(읽기·질문·알림 부담)과 SM-C2(이견·불확실성 보존)를 직접 확인한 결과를 기록한다. 실제 팀 자료는 쓰지 않는다.

근거: 사용자 결정 7.

**S-8. Open Questions와 `open-decisions.md`** — §4.5의 D-2.

### 4.2 아키텍처 (`architecture-ideapot-shared-context.md`)

**A-1. Consistency Conventions, UI e2e 행 — 문장 추가**

NEW (행 끝에 추가):
> 표면 이동과 폼 열기는 `e2e/support.ts`의 공용 helper로만 하고 스펙 파일에 복사하지 않는다. 테스트는 영어 로케일로 고정한다. 화면을 바꾸는 스토리는 경험 단언(주요 행동의 가시성과 대비, 터치 목표 크기, 카탈로그 밖 문구 없음)을 포함한다.

근거: §2.4의 e2e 결합. D53의 선택자 규칙(역할·이름 우선, `data-component` 보조)은 그대로다.

**A-2. Consistency Conventions — 행 추가**

NEW:
> | UI 문구·로케일 | 사용자 문구는 `web`의 문구 카탈로그 한 곳에서 온다. 로케일은 한국어(기본)와 영어다. 접근성 이름·페이지 제목·알림 문구도 카탈로그를 쓰며 AD-8 판정은 로케일과 무관하게 적용한다. 서버가 돌려주는 거절·오류는 코드로 전달하고 문장은 `web`이 고른다 |

근거: 사용자 결정 5. 거절 문장이 application과 web에 중복된 기록(`deferred-work.md:316`)도 이 규칙으로 정리 방향이 정해진다.

**A-3. Deferred — 행 추가**

NEW:
> | AI 작업 진행 상태의 전달 | 진행 상태(맥락 조립, 전송, 응답 수신, 누락 관점 확인)는 ledger에 없는 일시 신호이며 AD-15의 변경 알림이 아니다. 전달 방식은 epic-facilitation-initiative 첫 스토리 전에 아키텍처 담당이 정한다. 그 전까지의 경계: 단계 이름과 경과만 보내고 내용·기록 식별자를 넣지 않는다(AD-8), ledger에 쓰지 않는다, 서버가 실제로 지난 단계만 표시한다, 진행 표시는 완료나 성공을 뜻하지 않는다(AD-13) |

근거: 사용자 결정 9.

**A-4. Deferred, 배포·운영 envelope 행 — 문장 추가**

NEW (행 끝에 추가):
> 소유 epic은 epic-pilot-readiness다(2026-11-12).

### 4.3 UX (`EXPERIENCE.md`, `DESIGN.md`, `mockups/`)

**U-1. EXPERIENCE, State Patterns — 행 추가**

NEW:
> | AI 작업 진행 | AI 답변·요약·문구 제안·폭과 깊이 점검·초안 제안·자동 질문을 보이는 표면, 특히 S-03 | 요청 뒤 완료 전까지 현재 단계(맥락 조립, 전송, 응답 수신, 누락 관점 확인)와 경과를 텍스트로 알린다. 비중단 안내이며 포커스를 빼앗지 않는다. 단계 이름만 보이고 보호 내용을 넣지 않는다. 진행 표시는 성공이나 합의를 뜻하지 않으며, 실패·시간 초과·한도 소진은 Error·미해결로 구분해 알린다. 보존된 입력과 다시 시도 경로를 함께 둔다. |

근거: 사용자 결정 9. 기존 "비동기 안내" 문단과 `action-control`의 "진행 중" 규칙을 AI 작업에 구체화한다.

**U-2. EXPERIENCE, Voice and Tone — 행 추가**

NEW:
> | "영향 검토", "산출물" 같은 표면 이름 | "Impact review (S-09)"처럼 내부 표면 코드를 붙인 이름 |
> | "최신 상태입니다" / "새 내용이 있습니다. 다시 읽기" | "Commit", "Reload workbench", "Read at … UTC" 같은 저장·전송 용어 |

근거: §1.3. 기존 원칙("상태·원인·다음 행동을 함께 말한다")의 적용 예다.

**U-3. EXPERIENCE, Open Decisions — 행 추가**

NEW:
> | UX-3 | 사안 안의 탐색 구성(단계별 구성, 고정 섹션 내비게이션이 있는 단일 화면, 그 밖의 안)과 기본 보기 예산의 범위: UX 디자이너와 이해관계자; epic-experience-conformance 12.1 | 그 전에는 사안 화면의 구조를 바꾸는 구현을 시작하지 않는다. 어느 안이든 context-summary 우선, 숨긴 상태가 이견·불확실성·접근 한계를 요약에서 지우지 않음, 차단 이유의 인접 표시를 지킨다. 예산은 "쓸 수 있되 너무 적지도 많지도 않게"가 기준이다(D64, D65). |

근거: 사용자 결정 2·3. 구성안을 이 제안서가 정하지 않는다.

**U-4. DESIGN, Brand & Style, A-V1 문단 — 문장 추가**

OLD:
> 파일럿 UI 동결 전 비차단 시각 검토를 거친다. 다크 모드를 약속하지 않는다.

NEW:
> 파일럿 UI 동결 전 비차단 시각 검토를 거친다. 이 검토는 epic-experience-conformance 12.1의 수용 조건이다. 다크 모드를 약속하지 않으며 제품 화면에 다크 모드 전환을 두지 않는다(D68). `style/tailwind.css`는 이 문서의 토큰만 정의한다.

근거: 사용자 결정 6. 스타일시트 머리말이 이전 세대의 DESIGN을 출처로 적고 있는 불일치를 없앤다.

**U-5. 시안** — 12.1이 정한 구성으로 S-02, S-03, S-04, S-08 시안을 갱신하고 필요하면 S-01을 더한다. 시안은 참고이며 계약이 우선한다는 지위는 그대로다.

### 4.4 Initiative, epic, 티켓

**E-1. initiative `tickets.toml` — epic 11, epic 8 수정과 epic 12·14·13 추가**

OLD (epic 11의 title):
> `title = "외부 connector 입력: Git·Slack/Teams·온라인"`

NEW:
> `title = "외부 connector 입력: 온라인·GitHub·Slack"`

NEW (epic 11의 after에 추가):
> `{ epic = 12, needs = "사안 구성·공용 컨트롤·문구 카탈로그·경험 게이트" }, { epic = 14, needs = "진행 상태 표시 규약" }, { epic = 13, needs = "DF-3 결정과 secret 운영 절차" }`

NEW (epic 8의 after에 추가; epic 11 항목은 그대로 둔다):
> `{ epic = 13, needs = "OQ-7·UX-1 결정과 배포 프로필" }`

파일의 epic 순서는 12, 14, 13, 11, 8이 되도록 옮긴다.

NEW (추가):
```toml
[[epic]]
id = 12
slug = "epic-experience-conformance"
title = "경험 정합: 사안 화면 단순화, 시각 계약, 문구·로케일, 보기 모드"
covers = ["CAP-17"]
after = [{ epic = 7, needs = "S-02..S-12 화면과 e2e suite" }]

[[epic]]
id = 14
slug = "epic-facilitation-initiative"
title = "AI 주도성: 진행 상태 표시, 초안 제안, 자동 질문 경로"
covers = ["I4", "CAP-10", "CAP-11"]
after = [{ epic = 12, needs = "보조 패널·공용 컨트롤·문구 카탈로그" }, { epic = 4, needs = "퍼실리테이션 방식·개별화 질문·한도 기록" }]

[[epic]]
id = 13
slug = "epic-pilot-readiness"
title = "파일럿 준비: 실자료 gate"
covers = []
after = [{ epic = 12, needs = "내부 사용에서 확인된 화면" }, { epic = 14, needs = "실제 모델 경로의 진행 상태와 한도" }]
```

`covers`는 기존 CAP의 잔여를 가리킨다. 새 capability를 만들지 않는다.

**E-2. `epic-connector-inputs.md`**

OLD (title):
> 외부 connector 입력: Git·Slack/Teams·온라인

NEW:
> 외부 connector 입력: 온라인·GitHub·Slack

OLD (Done when 2):
> 2. Slack/Teams 대화 범위가 발화자·시각·출처·현재 접근 경계와 함께 등록되고, 메시지 속 합의가 팀 합의로 자동 승격되지 않는다.

NEW:
> 2. Slack 대화 범위가 발화자·시각·출처·현재 접근 경계와 함께 등록되고, 메시지 속 합의가 팀 합의로 자동 승격되지 않는다.

NEW (Done when에 추가):
> 6. GitHub와 Slack은 가짜 서버 검증에 더해 실제 서비스 연결로 등록·새로고침·접근 상실을 확인한다. 그 전에는 실제 서비스 호환을 주장하지 않는다.
> 7. connector 화면이 spec의 경험 게이트를 통과하고 가져오기의 진행 상태를 표시한다.

NEW (Notes에 추가):
> - Decision: GitHub와 Slack 연동은 유지한다. 엔트리 1–3을 지금 닫고, 남은 엔트리는 epic-pilot-readiness 뒤로 옮겨 change-ux-conformance-pilot-first의 규약 위에서 다시 계획한다. Teams(엔트리 10)는 이월한다 (사용자 결정, 2026-11-12, D63).
> - Waits on epic-experience-conformance, epic-facilitation-initiative and epic-pilot-readiness because: S-05의 connector 화면은 새 사안 구성·공용 컨트롤·문구 카탈로그 위에 놓이고, 가져오기는 진행 상태 표시 규약을 쓰며, 실제 서비스 확인에는 DF-3 결정과 secret 운영 절차가 필요하다.
> - Guard: 엔트리 5(AI 맥락·외부 전달 제외) 전에는 e2e 프로필 밖 배포에서 `IDEAPOT_CONNECTORS_CONFIG`를 설정하지 않는다. connector 자료를 인용한 기록이 AI 맥락과 외부 전달 후보에 들어가는 것을 막는 처리가 아직 없다.

**E-3. epic 11 엔트리 처분**

| 엔트리 | 현재 | 처분 |
|---|---|---|
| 1 온라인 자료 tracer | built | 지금 검토 뒤 done |
| 2 실패·예산 | built | 지금 검토 뒤 done |
| 3 자격 증명 | in-progress | 지금 완료 |
| 4 사안별 범위 허용 | ready-for-dev | epic 13 뒤, 다시 계획 |
| 5 공유·파생 경계 | ready-for-dev | epic 13 뒤, 다시 계획. connector를 켜기 전 필수 |
| 6 새로고침·원인 연결 | ready-for-dev | epic 13 뒤, 다시 계획 |
| 7 Git 문서 | ready-for-dev | epic 13 뒤, 다시 계획. GitHub를 1차 대상으로 명시 |
| 8 Git 최신·검토 버전 | ready-for-dev | epic 13 뒤, 다시 계획 |
| 9 Slack | ready-for-dev | epic 13 뒤, 다시 계획 |
| 10 Teams | ready-for-dev | 이월. 계획 보존, 재진입 조건은 D-3 |
| 11 attention | ready-for-dev | epic 13 뒤, 다시 계획. Teams 항목 제외 |
| 12 Refactor sweep | 계획 없음 | 원안대로 epic 끝 |
| 13 통합 e2e | 계획 없음 | 원안대로 epic 끝. Teams 여정 제외 |
| 14 실제 GitHub·Slack 연결 확인 | 신규 | hitl. 13.1의 DF-3 결정과 secret 발급 뒤 |

다시 계획할 때 각 계획 파일에 반영하는 rebase 규칙:

1. **화면:** S-05의 connector 경로는 epic 12의 사안 구성, 공용 컨트롤, 문구 카탈로그(한국어·영어) 위에 만들고 경험 게이트를 통과한다. 계획 파일이 지시한 `crates/web/src/workbench.rs`와 `sharing.rs`의 직접 확장은 12가 만든 구조로 바꾼다.
2. **진행 상태:** 미리보기·등록·새로고침은 epic 14의 진행 상태 표시 규약을 쓴다. 서버가 실제로 지난 단계만 표시한다.
3. **실제 서비스:** 가짜 서버 검증은 그대로 두고 GitHub와 Slack의 실제 연결 확인(엔트리 14)을 더한다.
4. **AI 맥락:** connector 자료를 AI 맥락에 넣을지는 13.1의 결정 묶음에 더한다. 결정 전에는 엔트리 5의 기본안(제외와 누락 표시)을 지킨다.
5. **거절·오류 문장:** 코드로 전달하고 문장은 카탈로그에서 고른다(A-2).
6. **e2e:** 가짜 connector 제어 helper는 `e2e/support.ts`의 공용 helper 규약을 따른다(A-1).

**E-4. `epic-audit-and-deletion.md`, Notes**

NEW (Notes에 추가; epic-connector-inputs를 기다리는 기존 항목은 그대로 둔다):
> - Waits on epic-pilot-readiness because: OQ-7·UX-1 결정과 배포 프로필이 그 epic에서 정해진다 (2026-11-12).
> - Note: Teams connector는 이월됐다. 재진입할 때 자기 스토리에서 삭제 추적을 더한다 (2026-11-12, D63).

**E-5. `initiative-ideapot-shared-context.md`**

OLD (Notes):
> - Open question: 파일럿 배포(DF-8 사용자 네트워크 RustFS endpoint, DF-2 HTTPS·운영 envelope, DF-3 실자료 gate)를 맡을 epic이 없다. 첫 실제 팀 자료 파일럿 전에 소유 epic을 정한다 (사용자 결정, 2026-10-28).

NEW:
> - Decision: 파일럿 배포(DF-8, DF-2, DF-3 실자료 gate)는 epic-pilot-readiness가 맡는다 (사용자 결정, 2026-11-12).
> - Decision: 순서를 epic-experience-conformance → epic-facilitation-initiative → epic-pilot-readiness → epic-connector-inputs(남은 엔트리) → epic-audit-and-deletion → 실제 사안 파일럿으로 바꾼다. epic-connector-inputs는 GitHub와 Slack을 유지하고 Teams를 이월한다. 29개 capability 범위는 유지한다 (사용자 결정, 2026-11-12, D63).

NEW (Done when에 추가):
> 5. 화면을 가진 모든 표면이 spec의 경험 게이트를 통과하고, 합성 사안 내부 사용에서 SM-C1·SM-C2를 당사자가 확인했다.

**E-6. 신설 epic의 엔트리 초안** (`bmad-ticket`이 확정한다)

epic 12 `epic-experience-conformance`:

| # | 엔트리 | 유형 | 비고 |
|---|---|---|---|
| 12.1 | UX 설계 세션: 사안 내 탐색 구성, 기본 보기와 주문형의 구분, 예산 범위, A-V1 시각 검토, 시안 갱신 | hitl | UX-3을 닫는다. UX 디자이너 + 이해관계자 원탁 |
| 12.2 | e2e helper 통합: 스펙별 `form`·`commit` 사본을 `support.ts`로, 표면 이동 helper, `ready` 일반화 | story | 동작 변화 없음. 전체 suite 통과가 수용 조건 |
| 12.3 | 문구 카탈로그와 로케일: 한국어 기본, 영어 유지, e2e 영어 고정, `html lang`, `S-NN`과 하드코딩 조각 제거 | story | A-2 |
| 12.4 | 시각 토큰과 공용 컨트롤: DESIGN 토큰을 스타일시트에, action-control·input-control·detail-disclosure·feedback-message 공용 컴포넌트 | story | 정의되지 않은 클래스 0 |
| 12.5 | 앱 셸: workspace-nav, context-header, 신원 표시와 로그아웃, 페이지 제목, 없는 경로·오류 화면, legacy 화면·팔레트·다크 모드 미노출 | story | AD-8이 제목과 내비게이션에 적용됨 |
| 12.6 | 사안 화면 재구성: 12.1 결과 적용, context-summary 우선, 작성 폼을 목록 옆으로, 빈 상태 통합, 최신 상태 표시 하나 | story | 12.1 뒤에 계획 |
| 12.7 | 상태의 구조 표현: 구성원별 이해·입장·표명 표, 상태 기호와 이름, 고지문 축소 | story | consensus-panel, alignment-record, claim-record |
| 12.8 | 폼 규약: 일괄 검증, 첫 오류로 포커스, 조건부 필드의 점진 노출, 성공 뒤 닫고 새 항목으로 이동 | story | input-control, feedback-message |
| 12.9 | 비공개 AI 보조 패널과 공유 미리보기 연결 | story | S-03, S-04 |
| 12.10 | 간단보기/전체작업 전환 | story | D29–D30, D66. 보기 모드 계약 그대로 |
| 12.11 | 보조 표면 정합: 개념, 영향, 산출물·전달, 고객 중계, 설정 | story | 내비게이션 항목과 공용 컨트롤 |
| 12.12 | 경험 게이트: Playwright 단언, `xtask` a11y 게이트를 사안 화면으로 확장, CI compose e2e job | story | S-4, `deferred-work.md:85` |
| 12.13 | Refactor sweep | story | |
| 12.14 | 팀 발표와 합성 사안 내부 사용 1회차, SM-C1·SM-C2 기록 | hitl | S-7 |

epic 14 `epic-facilitation-initiative`:

| # | 엔트리 | 유형 | 비고 |
|---|---|---|---|
| 14.1 | 진행 상태 전달 방식 결정과 tracer: 비공개 질문 하나에 단계 표시 | story | A-3을 닫는다. 아키텍처 담당 |
| 14.2 | 진행 상태를 모든 AI 작업에 적용: 요약, 문구 제안, 폭과 깊이 점검 | story | U-1 |
| 14.3 | 초안 제안 공통 규약: 제안은 비공개 파생물, 채택은 사람의 명령, 생성 표시와 "일부 관점이 빠짐" 유지 | story | AD-10. 기존 핵심 질문 채택과 문구 제안을 이 규약으로 맞춤 |
| 14.4 | 자료에서 주장 초안 제안: 근거 인용 포함, 검증 상태는 사람이 고름 | story | "검증된 사실"을 AI가 미리 고르지 않음 |
| 14.5 | 자동 질문 경로: 명시적 시작, AI가 구성원에게 관점별 핵심 질문, 자기 질문·하위 호출의 한도 차감, 소진 시 미해결로 정지, 명시 재개와 새 한도 | story | CAP-10, D61, A-X1-F2 2단계. 차감·소진은 AD-2 경로 |
| 14.6 | 한도와 자동화의 설정 표시: S-12의 정책 값, S-03의 잔여와 소진 | story | 전문가 대상 질문의 포함은 이미 정해졌다(epic-facilitation-depth Notes, 2026-10-31). 2026-11-12 티켓 검증에서 정정 |
| 14.7 | Refactor sweep과 통합 e2e | story | 가짜 모델 시나리오에 지연 단계 추가 |

epic 13 `epic-pilot-readiness`:

| # | 엔트리 | 유형 | 비고 |
|---|---|---|---|
| 13.1 | 결정 묶음: DF-2, DF-3, DF-8, OQ-1, OQ-3, OQ-4, OQ-7, UX-1, UX-2 | hitl | 사용자 결정 |
| 13.2 | HTTPS와 Secure 쿠키, 파일럿 배포 프로필 | story | D62 후속 |
| 13.3 | 백업과 복구 검증, secret 회전 절차 | story | 아키텍처 "사본·백업" 규약 |
| 13.4 | 데이터 처리 승인 화면과 승인 의미 정리 | story | UX-2. 지금은 새 승인이 이전 허용 목록을 대체한다 |
| 13.5 | 프롬프트에서 구성원 텍스트와 지시의 분리 | story | `deferred-work.md:39` |
| 13.6 | 오류 계약의 타입 변환, advisory-lock 연결 bounding, 통지 정책 스냅샷 | story | 회고 액션 5·6·10 |
| 13.7 | legacy 서버 함수의 접근면 축소 | story | D32: 삭제가 아니라 미등록·미노출 |
| 13.8 | hosted CI 실행 증거 | story | remote가 필요함. 13.1에서 결정 |
| 13.9 | 평가 절차 문서와 실제 모델 점검표 | story | SM-1–3, SM-C1–3. 숨은 행동 수집 없음(PRD §8) |
| 13.10 | Refactor sweep | story | |

### 4.5 결정 기록과 그 밖의 문서

**D-0. `forge-ideapot-shared-context/discussion.md`** — 2026-11-12의 사용자 발화를 원래 언어 그대로 U56 이후로 추가한다(결정 기록의 "다음 대화와 기록 방식" 규칙).

**D-1. `forge-ideapot-shared-context/decisions.md` — D63–D70 추가**

> ### D63 — 파일럿 우선, connector 재편
> - 남은 입력 확장보다 화면 정합과 파일럿 준비를 먼저 합니다. Slack과 GitHub 연동은 유지합니다: epic-connector-inputs는 엔트리 1–3을 지금 닫고, 남은 엔트리를 파일럿 준비 뒤로 옮겨 이 변경의 규약 위에서 다시 계획하며 실제 서비스 연결로 확인합니다. Teams는 이월합니다. 29개 capability 범위는 유지합니다.
>
> ### D64 — 사안 화면 구성은 UX 세션에서 정함
> - 단계별 화면 구성은 후보이며 채택하지 않았습니다. UX 엔지니어와 다른 이해관계자와 논의해 정합니다.
>
> ### D65 — 기본 보기 예산과 경험 게이트
> - 기본 보기는 쓸 수 있되 너무 적지도 많지도 않게 합니다. 수치 범위는 UX 세션이 정합니다. 객관적 결함은 차단하고 예산 범위는 내부 사용에서 확인되기 전까지 보고만 합니다.
>
> ### D66 — 간단보기/전체작업 전환을 이번에 만듦
> - 데모 epic이 닫혔으므로 D59의 "데모 뒤"가 충족됐습니다. D29–D30의 보기 모드 계약 그대로 만듭니다.
>
> ### D67 — UI 언어
> - 문구 카탈로그를 도입하고 한국어를 기본, 영어를 두 번째 로케일로 둡니다. e2e는 영어 로케일로 고정합니다.
> - 2026-11-22 수정(사용자 결정): 한국어 기본 전환과 읽기 모델 문장의 코드 전달(S-3)은 이월한다. 기본 로케일은 영어로 남고, epic 15는 거절·오류의 코드 전달과 타입 분류(A-2)만 맡는다. epic 13·16은 epic 15를 기다리지 않는다.
>
> ### D68 — 다크 모드와 legacy 화면 미노출
> - 다크 모드 전환, `/session` 작업 화면, 명령 팔레트를 제품 화면에 노출하지 않습니다. D32대로 파일은 삭제하지 않습니다.
>
> ### D69 — 합성 사안 내부 사용 허용
> - 실제 팀 자료와 개인 식별 정보가 없는 합성 사안으로 팀 내부 사용을 허용합니다. D62의 HTTP 조건(데모 전용 비밀번호)은 그대로이며, 모델 전송은 사안별 데이터 처리 승인을 거칩니다.
>
> ### D70 — AI 초안 제안, 자동 질문 경로, 진행 상태
> - AI 초안 제안의 범위와 자동 질문 경로를 구현합니다. 실제 모델의 품질과 지연은 받아들일 만하지만 진행 상태 표시가 없어, AI가 무엇을 하는지 알리고 상태를 통지합니다. 이해 정렬·입장·동의·합의는 계속 사람의 명령으로만 기록합니다(AD-10).

각 항목의 출처는 D-0에서 붙인 U 번호로 적는다.

**D-2. `spec-ideapot-shared-context/open-decisions.md`**

- DF-2, DF-3, DF-8, OQ-1, OQ-3, OQ-7, UX-1, UX-2 행의 결정 시점에 "epic-pilot-readiness 13.1"을 더한다.
- OQ-4 행에 "전문가 대상 질문은 원 세션 한도에 포함한다(사용자 결정, 2026-10-31, epic-facilitation-depth)"를 반영하고, 자동 질문의 한도가 기존 세션 한도와 같은지는 epic-facilitation-initiative 14.5 전에 정한다고 적는다.
- UX-3 행을 추가한다(U-3과 같은 내용).

**D-3. `deferred-work.md`**

- `:85` "Add a CI compose e2e job" → "epic-experience-conformance 12.12가 소유"를 붙인다.
- `:91` Security story 항목 → "**Resolved (epic-platform-hardening entry 1, 2026-10-25):**"를 붙인다. 스토리는 `done`인데 항목이 열린 채 남아 있다.
- 새 절 "Deferred from: change-ux-conformance-pilot-first (2026-11-12)"에 Teams connector(`epic-connector-inputs/story-connector-teams-plan.md`)와 재진입 조건을 적는다: 실제 사안 파일럿에서 필요 확인, DF-3 결정, 실제 서비스 확인.

**D-4. README**

OLD (`README.md:3`):
> A collaborative document convergence platform with deterministic event sourcing. Built with **Dioxus 0.7** and **Axum**.

NEW:
> A web workspace where an expert team builds shared context from incomplete requests and materials, develops understanding and agreement through two-way questions with an AI facilitator, and produces actionable artifacts. Built with **Dioxus 0.7** and **Axum**.

`_bmad-output/README.md`의 "What is IdeaPot?" 절은 이전 세대 설명이다. 현재 브리프의 제품 정의로 바꾸고, 이전 세대 문서는 `planning-artifacts/`에 보존돼 있음을 한 줄로 적는다.

## 5. 구현 인계

### 5.1 변경 규모

**Major.** epic 3개 신설, epic 2개 수정, spec·아키텍처·UX 계약 보완이 필요하다. 제품 목표와 FR은 바뀌지 않는다.

### 5.2 `bmad-ticket`으로 적용할 epic·스토리 변경

| 변경 | 대상 |
|---|---|
| 추가 | epic 12 `epic-experience-conformance` (엔트리 14개 초안) |
| 추가 | epic 14 `epic-facilitation-initiative` (엔트리 7개 초안) |
| 추가 | epic 13 `epic-pilot-readiness` (엔트리 10개 초안) |
| 범위 수정 | epic 11: 제목·Done when·Notes·after, 엔트리 10 이월, 엔트리 14 추가, 4–9·11–13의 계획 파일을 rebase 규칙으로 수정 |
| 의존 수정 | epic 8: epic 13 추가(epic 11 의존은 유지) |
| 순서 변경 | 12 → 14 → 13 → 11 → 8 |

### 5.3 인계 대상과 책임

| 역할 | 책임 |
|---|---|
| 사용자(제품 오너) | 이 제안의 승인, 12.1 세션 참여와 UX-3 결정, 13.1 결정 묶음, 예산 게이트의 차단 전환 |
| UX 디자이너 (`bmad-agent-ux-designer`, `bmad-ux`) | 12.1 세션 진행, EXPERIENCE·DESIGN 보완(§4.3), 시안 갱신, A-V1 시각 검토 |
| 이해관계자 원탁 (`bmad-party-mode`) | 12.1에서 구성안 검토: 제품 오너, 전문가 역할, 컨설턴트 역할, 접근성·프라이버시 관점 |
| 아키텍트 (`bmad-agent-architect`, `bmad-architecture`) | §4.2 반영, AI 진행 상태 전달 방식 결정(A-3), 문구·로케일 규약 |
| PM (`bmad-agent-pm`, `bmad-spec`, `bmad-ticket`) | spec 보완(§4.1), 결정 기록(§4.5), epic·티켓 편성(§5.2) |
| 개발 (`bmad-build`) | 11.3 완료와 11.1–11.2 정리, 이후 12 → 14 → 13 → 11 → 8 구현 |

### 5.4 성공 기준

1. 사안 화면이 12.1에서 정한 구성과 예산 범위 안에 있고 spec의 경험 게이트 차단 기준을 통과한다.
2. `DESIGN.md` 토큰만 스타일시트에 있고, 사용자 문구는 모두 카탈로그에서 오며, 내부 표면 코드가 화면에 없다.
3. 요약에서 미해결 이견·조건·불확실성·접근 한계가 사라지지 않는다(SM-C2). 내부 사용 참가자가 확인한다.
4. AI 작업 중 사용자가 현재 단계를 알 수 있고, 자동 질문은 명시적 시작과 유한 한도 안에서만 진행하며 소진되면 멈춘다.
5. 합성 사안 내부 사용과 팀 발표를 마치고 SM-C1·SM-C2 확인 결과가 기록된다.
6. 실제 팀 자료 전에 13.1의 결정이 모두 기록되고 epic 13, epic 11, epic 8이 끝난다.
7. GitHub와 Slack 연동이 실제 서비스 연결로 확인되고, 엔트리 5 전에는 e2e 프로필 밖 배포에 connector 설정이 없다.

## 부록 A. 체크리스트 기록

| 항목 | 상태 | 메모 |
|---|---|---|
| 1.1 트리거 스토리 | N/A | 단일 스토리가 아니라 epic 1–7 화면의 누적. epic 11 진행 중 확인 |
| 1.2 핵심 문제 정의 | Done | 원래 요구(UX 계약)의 미이행 + 이해관계자의 새 요구 |
| 1.3 증거 | Done | §1.3 |
| 2.1 현재 epic | Done | epic 11은 원안대로 끝내지 않는다 |
| 2.2 epic 수준 변경 | Done | 수정 2, 신설 3 |
| 2.3 남은 epic 검토 | Done | epic 8에 epic 13 의존 추가 |
| 2.4 무효·신규 epic | Done | Teams 엔트리 이월, 신설 3 |
| 2.5 순서·우선순위 | Done | 12 → 14 → 13 → 11 → 8 |
| 3.1 PRD | Done | 충돌 없음, 변경 없음 |
| 3.2 아키텍처 | Action-needed | A-3: 진행 상태 전달 방식 결정 |
| 3.3 UI/UX | Action-needed | UX-3: 사안 내 탐색 구성과 예산 범위 |
| 3.4 기타 아티팩트 | Done | e2e helper, CI, README, deferred-work |
| 4.1 Direct Adjustment | Viable | 노력 높음, 위험 중간 |
| 4.2 Rollback | Not viable | |
| 4.3 MVP Review | 부분 Viable | CAP-2 Teams 채널의 순서만 |
| 4.4 권고 경로 | Done | Hybrid(1 + 3 일부) |
| 5.1–5.5 제안서 구성 | Done | |
| 6.1 체크리스트 검토 | Done | Action-needed 2건은 12.1과 14.1이 닫는다 |
| 6.2 제안서 정확성 | Done | 한계는 부록 B |
| 6.3 사용자 승인 | Done | 2026-11-12 승인. 조건: Slack과 GitHub 연동 유지, epic 11을 이 제안 위로 rebase |
| 6.4 다음 단계 확인 | Done | §5.3 |

## 부록 B. 확인하지 못한 것

- 다중 사용자 흐름, 공식화 이후 화면, 산출물 생성, 파일 업로드의 사용성. 이 검토의 실행 범위 밖이었다.
- 화면 재구성으로 수정해야 하는 e2e의 건수. 구조 의존은 확인했고 건수는 세지 않았다.
- 실제 모델의 진행 단계별 소요 시간. 진행 상태 표시의 단계 구분은 14.1에서 서버 코드로 확정한다.
- 자동 질문 경로가 코드에 전혀 없는지. scout가 찾지 못했다는 수준이며 14.5 계획에서 다시 확인한다.
- 시안 S-02 기본 보기의 버튼·입력 수는 scout 보고이며 직접 세지 않았다.

## 부록 C. 티켓 편성에서 바뀐 것 (2026-11-12, `bmad-ticket`)

§4.4 E-6의 엔트리 초안을 확정하면서 독립 검증과 사용자 결정으로 아래가 바뀌었다. 티켓 트리가 정본이다.

| 항목 | 제안서 | 티켓 트리 | 이유 |
|---|---|---|---|
| 순서 | 12 → 14 → 13 → 11 → 8 → 파일럿 | 12 → 14 → 15 → 13 → 11 → 8 → 16 | 아래 두 epic 추가 |
| epic 15 `epic-locale-completion` | 없음(12.3이 문구 카탈로그 전체) | 신설, 인셉션 전 | 영어 사용자 문장을 서버가 만든다(application 서비스 약 465개, 거절 약 190곳; 검증의 근사치). 사용자 결정: 구조를 먼저 발표하고 서버 문장의 코드 전달과 한국어 기본 전환을 나눈다. 그 전까지 기본 로케일은 영어다 |
| epic 16 `epic-pilot-run` | 문장으로만 | 신설, 닫는 hitl 엔트리 1개 | 사용자 결정: 실제 사안 파일럿을 트리에 두어 순서를 강제한다 |
| epic 12 나눔 | 가로 층(12.3 카탈로그, 12.4 토큰·컨트롤, 그다음 재구성) | tracer(12.3) 뒤 표면별 세로 엔트리. 19개, id 4 없음 | 화면마다 e2e를 한 번만 고친다. 초안 12.11은 11·16·20·17·18로, S-05는 15로, 12.12의 잔여 정리는 19로 나뉨. 폼 규약(12.8)은 S-02 주장 폼에서 증명 |
| retro action 5 | 13.6 | epic 15 | 서버 문장의 코드 전달이 그 계약이다 |
| epic 13 | 10개 | 12개 | 13.2에서 운영 envelope(11)을, 13.6에서 통지 스냅샷(12)을 나눔. 13.1에 OQ-5, 승인의 대체·추가 의미, 복구 기준, 숨은 문자 거절 집합, span 속성 processor, hosted CI remote 추가 |
| epic 14 | 7개 | 10개 | 14.5를 5와 9로, 14.7을 sweep(7)과 suite(8)로 나누고 내부 사용 2회차(10) 추가. covers에 CAP-8 추가(가정) |
| epic 11 | 4–9·11–13을 13 뒤로 | 11.4가 13.10을 기다림. 11.14는 12·13 앞. Teams(10)는 dropped, 4–9·11의 계획은 draft | 같은 AI 맥락 조립·모델 호출·S-12를 epic 14·13이 먼저 바꾼다 |
| epic 8 | epic 13 의존 추가 | epic 12 의존과 Done when 5(배포 프로필·e2e·경험 게이트) 추가 | 삭제 화면도 경험 게이트 대상이다 |
| initiative Done when 4 | DF-3·DF-2 결정 | 13.1의 결정 전부와 epic 13·15·11·8 완료 | §5.4 6항과 맞추고 한국어 기본 로케일을 더함 |

열린 결정(편성 당시 엔트리의 `unknown`으로 기록했고 2026-11-12에 모두 해소했다): A-3 진행 상태 전달 방식(14.1; D77 요청 응답 스트림), 자동 질문 한도가 기존 세션 한도와 같은지(14.5; D78 세션 한도 하나), 자기 질문·하위 호출의 설계(14.9; D79), connector 자료를 AI 맥락에 넣을 때 opt-in을 만드는 엔트리(11.5; D82 파일럿에서는 opt-in 없음). 현재 계약은 decisions.md와 각 epic Notes를 따른다.
