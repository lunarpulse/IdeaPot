---
title: '비공개 AI 패널 사용성: 질문과 공유를 짧고 한 길로'
type: 'feature'
ticket: '24'
created: '2026-11-22'
status: 'ready-for-dev'
baseline_revision: ''
route: 'full'
route_source: 'auto'
risk: 'high'
review: ''
review_source: ''
lenses_ran: []
review_loop_iteration: 0
followup_review_recommended: false
context:
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-experience-conformance/epic-experience-conformance.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-experience-conformance/tickets.toml'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/DESIGN.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/architecture-ideapot-shared-context/architecture-ideapot-shared-context.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/deferred-work.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-experience-conformance/internal-use-1/agent-usability-pass-2026-11-22.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-experience-conformance/story-assistance-panel-plan.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-experience-conformance/story-expert-and-checks-plan.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-experience-conformance/story-correctness-fixes-plan.md'
warnings: ['oversized']
deferred: []
---

표기: **"확인(HEAD)"**는 커밋 `b6f1953ed3c626e8407ec097e6695593bbcc8ff9`(브랜치 `feat/epic3-inputs-and-change`, 엔트리 23 닫힘·epic 12 닫힘·엔트리 24 추가)에서 `rg`·읽기로 확인한 이름과 줄이다. **"plan-only"**는 이 엔트리가 새로 만드는 이름이다. 줄 번호는 길잡이이고 **찾을 때는 이름으로 찾는다**. 근거는 저장소 안 `internal-use-1/agent-usability-pass-2026-11-22.md`(REC, U1·D5·D7)와 저장소 밖 `/tmp/iu1-agentpass/`의 원 보고서 넷(`report-{dev,research,support,owner}.md`의 S3 절, A1–A4), `audit-defects.md`(AD: D5a·D5b·D5c·D7), `audit-safety.md`(AS: S4–S6), `party-recommendations.md`(결정 3·4·5)다. 감사의 줄 인용은 모두 HEAD에서 다시 읽었고 틀린 곳은 Code Map "근본 원인 재확인"과 Design Notes "감사 대조"에 적었다. `tickets.py find 12.24`의 `plan` 값은 `story-ai-24-plan.md`이지만 오케스트레이터 지시대로 이 파일 이름을 쓴다(Plan Change Log). 선행 `after = [23]`은 충족됐다(23 `done`). 계획 STOP S1–S9는 사용자 결정으로 닫혔다(2026-11-22, 아래 intent-contract "사용자 결정"과 Plan Change Log). 시작 HEAD가 위와 다르면 Verification "찾기"를 다시 돌려 차이를 Plan Change Log에 적는다. `baseline_revision`은 첫 코드 변경 전에 빌더가 `git rev-parse HEAD`로 채운다.

<intent-contract>

## Intent

**Problem:** 2026-11-22 에이전트 사용성 패스에서 네 에이전트 모두(U1, 4/4) 비공개 AI 패널이 쓰기 어렵다고 했다. 질문 하나에 3–5 행동, 통찰 공유에 5–7 행동이 들었고(REC §2), (1) 1280px 창(A2: `report-research.md:5` "viewport 1280x900")에서 패널이 긴 영역 본문 **아래**에 열린다 — 스타일시트가 프레임 폭 1104px 미만에서 패널을 본문 뒤로 감싸는데(`style/tailwind.css:1313-1319`), 내비게이션 240px와 여백 48px 때문에 창이 1392px 미만이면 늘 그렇다(DESIGN :253은 "먼저 내비게이션을 접고"라고 한다). (2) 열면 컨트롤이 많고 `Facilitation mode`(목적 다섯 + 빈 값 `Choose explicitly`)가 설명 없이 필수처럼 보인다. (3) 공유 경로가 둘(`Share insight n` / 선택 상자 → `Review sharing` → 수신자 → `Share`)이고 미리보기는 본문 열 맨 위에 열려 시선이 튄다. (4) 새 계정은 `Open private session`을 한 번 더 눌러야 묻는다. (5) 무관한 다른 구성원의 쓰기 뒤 첫 `Share`가 "Sharing changed since the preview; review again."으로 실패한다(D5b). (6) 모델 실패·처리 승인 없음·사안 충돌이 한 문장이다(D5c). (7) 자료가 질문의 AI 맥락이 되지 않는데 자료 화면은 "offered as AI context"라고 한다(D7). (8) 질문이 외부 모델 제공자로 나간다는 문장이 패널에 없고 "only you and the AI see this"만 있다(AS S5).

**Approach:** `web`·스타일시트·e2e·문서 안에서만 패널의 배치와 흐름을 줄인다. 배치는 DESIGN Layout 규칙대로 고치고(내비게이션 먼저 접기), 질문 칸을 패널 머리 바로 아래에 두고 첫 질문이 세션을 열며, 공유는 항목마다 하나의 `Share …`에서 같은 자리에 열리는 미리보기 한 곳(선택과 수신자를 한 화면에서)으로, 모드는 기본값을 둔 고급 접기로, 제공자 문장·실패 문장·자료 문장은 카탈로그(영어·한국어)로 바꾼다. D5b는 미리보기가 사안의 모든 변경 알림에 다시 읽히게 하는 `web` 쪽 자동 새로고침으로만 다룬다(서버의 미리보기 결합은 보안 리뷰 없이 좁히지 않는다). 구체 모양은 아래 "사용자 결정" S1–S9다. 측정은 커밋된 e2e가 가짜 모델로 질문·공유를 하며 행동 수와 보이는 컨트롤 수를 경험 보고서에 쓰고(보고만), 비공개 경계·동작만 단언한다.

## Boundaries & Constraints

**Always:**

- **경계 = epic Boundaries 안.** 바꾸는 곳은 `crates/web`(제품 코드·시험), `style/tailwind.css`, `e2e/`(helper·스펙·보고서·설정), 문서(`README.md`, `CONVENTIONS.md`, `docs/demo-presentation.md`, `deferred-work.md`)뿐이다. `#[server]` 함수 본문·서명은 바꾸지 않는다(기존 `open_topic_ai_session`·`ask_topic_ai`·`preview_sharing_reflected`·`share_selected_items`를 그대로 부른다). 그 밖이 필요해지면 STOP B1.
- **비공개 경계(AD-8·AD-13).** 패널·미리보기 내용은 지금처럼 세션 소유자의 읽기에서만 온다. 다른 구성원의 페이지 소스·접근성 트리·제목·응답에 소유자의 질문·답·통찰·요약·모드·`Only me` 자료 제목이 없다. 명시적 `Share` 없이 아무것도 패널 밖 상태로 옮기지 않는다. 기록 UUID는 DOM에 없다(`record_anchor`만).
- **서버 권위·미리보기 뒤 명시 실행(EXPERIENCE sharing-preview :147, action-control :155).** `Share`는 보이는 미리보기의 항목·수신자가 지금 선택과 같고 읽기가 끝났고 막힘이 없을 때만 보낸다(`share_ready`, `sharing_preview.rs:117-131` 그대로). 서버의 `expected_versions` 결합(`application/src/services/sharing.rs:62-89`, 비교 `:936-946`)은 그대로다. 실패 뒤 자동 재전송은 없다.
- **라이브 갱신(AD-15).** 새 채널 없음. 미리보기의 다시 읽기는 기존 SSE 알림과 `live_updates::use_minimum`으로만 한다. 라이브 갱신은 열린 패널·질문 초안·미리보기의 수신자를 지우지 않는다(지금 그대로 — 가드 G9).
- **카탈로그.** 새·바뀐 사용자 문장은 모두 `Msg`(영어·한국어). 새 index는 **2103부터 연속**(확인(HEAD): 마지막 `Msg::SummaryObjectionsInaccessible { .. } => 2102`, `crates/web/src/i18n.rs:9275`, `// <12.23>` 묶음). 이 엔트리로 쓰이지 않게 되는 키는 지우지 않고(재번호 금지 — 12.23 Design Notes D6d와 같은 이유) 새 문장에 이름·문장을 바꿔 다시 쓴다(Design Notes "카탈로그"). 기존 영어 문장 변경은 사용자 결정 S8 범위만(CONVENTIONS :178-179 "byte-identical" 예외).
- **e2e.** 영어 고정, 구조 선택자·접기 펼치기·이동은 `e2e/support.ts` helper만(`check:helpers` R-규칙), 시간 대기 없음. 새 스펙은 `e2e/playwright.config.ts` `testMatch`와 README 스펙 목록에 등록한다(12.23 리뷰 R1 교훈 — `--list` 수만으로는 등록 누락을 못 잡았다).
- **확장 가능한 틀.** 14.1(진행 상태 tracer)이 같은 패널의 질문 칸 아래에 진행 줄을 넣는다. 질문 영역은 한 컴포넌트(`AskForm`)로 남기고 그 상태 줄 자리를 비우지 않는다. 진행 표시는 구현하지 않는다(빈 자리표시 마크업도 없음).
- **cargo.** 컨테이너가 준 `CARGO_TARGET_DIR`(지금 `/mnt/build/cargo-magicpot`)를 상속하고 덮어쓰지 않는다(AGENTS.md :28, `/tmp/ideapot-32-gates.sh:7-8`). 한 번에 하나만. bare `cargo clean` 금지. `RUST_LOG=debug`가 환경에 있으므로 cargo 실행은 `env -u RUST_LOG`로.
- **배치 순서.** K1 → K2 → K3 → K4. 각 배치 끝 명령(`cargo fmt --check` 포함)이 통과해야 다음으로 간다.

**Never:** 도메인·application·adapters·wire·server 제품 코드, 이벤트·ledger·권한 판정·projection·마이그레이션, `MessageCodeWire` 변형, wire 모양 변경. 질문 한도·차감 방식(성공 뒤 차감, D78)과 재시도의 command 정체성 변경. 미리보기 결합(`versions`)을 좁히기(보안 리뷰 없이 금지 — 파티 결정 4). 질문에 자료를 넣는 기능(D7은 문장만). 진행 상태 표시(14.1). 13.4의 구성원용 승인 범위 줄. 패널을 본문 위에 덮는 층·모달·서랍(DESIGN :253 "보조 패널은 본문이나 포커스를 덮지 않으며"). 서버 문장(`SharingError` Display `sharing.rs:36` 등) 변경. 결정 표 밖의 기존 영어 문장 변경. `serde_json::Value`. 새 `#[allow(...)]`. golden `.hex` 고정물. 시험 약화(부분 일치로 풀기, 단언 삭제). 에이전트 감사 기록(`internal-use-1/*`)과 `/tmp/iu1-agentpass/*` 수정. 에이전트 재걷기를 이 엔트리의 완료 조건으로 만드는 것(사용자 결정 S9).

## 사용자 결정(2026-11-22, 계획 STOP S1–S9, 모두 권장 기본값)

- **S1 배치 = DESIGN :253.** 패널이 열려 있고 창이 1392px 미만이면 내비게이션을 먼저 접어(`nav-toggle` 뒤로) 패널을 본문 옆에 둔다. 1152px 미만에서만 지금처럼 본문 **뒤로** 쌓는다(DOM·Tab 순서 그대로). 패널 높이는 보이는 본문 높이(`.screen`)를 넘지 않는다. 새 토큰·수치 없음.
- **S2 세션·열 때 컨트롤.** 질문 폼이 패널 머리 바로 아래. 세션이 없을 때 첫 `Ask privately`가 세션을 열고 같은 질문을 보낸다. `Open private session`·폭과 깊이 점검·통찰 쓰기·요약 만들기 여는 버튼은 `More private tools` 접기 안.
- **S3 공유 한 길.** 항목마다 `Share …` 하나. 미리보기는 그 항목 자리(패널 안)에 열리고 선택(`Also share`)과 수신자가 한 화면이다. 패널의 선택 상자와 `Review sharing`은 없앤다. 자료 공유의 미리보기는 지금처럼 본문 열 머리.
- **S4 모드.** 질문 폼 안 닫힌 고급 접기 `Advanced: facilitation mode`, 빈 값 문장 `General (no particular mode)`, 한 줄 설명, 고른 모드는 접힌 요약에 보임. 보내는 값은 지금과 같다(빈 값 → `None`).
- **S5 제공자 문장.** `AskProviderNotice`(`Ask privately` 바로 위, 늘 보임, `Question`의 `aria-describedby`)와 `SummaryProviderNotice`(요약 폼 제출 위). 제공자 이름은 카탈로그 리터럴 `OpenAI`.
- **S6 D5b.** 열린 미리보기는 사안의 모든 변경 알림에 다시 읽히고, 다시 읽는 동안 `Share`는 막히고 이유(`PreviewUpdating`)를 말한다. 경합 실패는 새 `ShareFailChanged` 문장과 지금의 자동 다시 읽기. 서버 결합은 그대로.
- **S7 D5c.** 서버 문장 넷을 나눈다: 새 `AskFailConflict`·`AskFailDenied`·`AskFailUnavailable`과 기존 `BudgetExhausted`, 모르는 문장은 기존 `AskNotAnswered`. 문장은 "No question was used"를 말한다. 차감은 바꾸지 않는다. AD-10 조정 기록은 deferred-work 새 절(14.5용).
- **S8 카탈로그 예외 승인.** 기존 영어 문장 342(D7)·728·749·828을 Design Notes 표대로 바꾼다(CONVENTIONS :178-179 예외). 쓰이지 않게 되는 753·790·804는 새 이름·문장으로 다시 쓴다(재번호 없음). 새 index는 2103–2110.
- **S9 측정.** 커밋된 `e2e/private-panel-usability.spec.ts`가 행동 수·보이는 컨트롤 수를 보고서에 쓴다(보고만). 역할 카드 에이전트 재걷기는 14.10 준비 때 선택 단계다. 티켓 verify 문장의 읽기가 바뀐다(epic Notes와 tickets.toml은 오케스트레이터가 고친다 — 제안 문장은 Design Notes "verify 문장 제안").

## I/O & Edge-Case Matrix

위 "사용자 결정" 기준이다.

| 상황 | 입력 / 상태 | 결과 | 오류 처리 |
|---|---|---|---|
| 1280px에서 열기 | 1280×900, 패널 닫힘 → `Private questions` | 패널이 본문 열 **옆**(상자 겹침 0, 폭 360px), 내비게이션은 접혀 `nav-toggle` 뒤로, 패널 상자 전체가 `.screen`의 보이는 높이 안, 포커스 `#private-ai-heading`(지금 그대로) | — |
| 1440px | 1440×900 | 내비게이션 그대로, 패널 옆(지금 그대로) | — |
| 좁은 창 | 창 < 1152px(390×844 포함) | 지금처럼 패널이 본문 뒤로 쌓임(사용자 결정 S1) | — |
| 새 구성원 질문 | 세션 없음, `Question` 입력 → `Ask privately` | POST `open_topic_ai_session` 1 → POST `ask_topic_ai` 1, 새 Q&A 차례에 포커스, `Remaining questions: {n-1}`. 행동 3(열기·입력·묻기) | 세션 열기 실패 → 질문 폼 상태 줄 `SessionUnavailable`, 질문 요청 0, 초안 그대로 |
| 제공자 문장 | 질문 폼이 보임(세션 유무 무관) | `Ask privately` 바로 위에 `AskProviderNotice`(영어·한국어), `Question` 입력의 `aria-describedby`에 그 id | — |
| 모드 기본 | 고급 접기 닫힘 | `details#ask-ai-options` 닫힘, 요약 `Advanced: facilitation mode`; 열면 선택 상자 첫 값 `General (no particular mode)`와 한 줄 설명; 모드 없이 묻기 → 요청 `facilitation_mode: None`(지금과 같음), 차례에 모드 줄 없음 | — |
| 모드 고름 | `Clarification` 고르고 접음 | 접힌 요약 note `Facilitation mode: Clarification`, 차례에 같은 줄 | — |
| 열 때 컨트롤 | 세션 없음 / 세션·기록 없음 | 패널 안 보이는 컨트롤: `Close private questions`·`Advanced…`(summary)·`Question`·`Ask privately`·`More private tools`(summary) = 5 (보고만) | — |
| 다른 도구 | `More private tools` 펼침 | 세션 없으면 `Open private session`(Secondary), 있으면 `Check breadth and depth`·`Write a private insight`·`Generate a summary` 여는 버튼과 요약 폼의 `SummaryProviderNotice` | — |
| 통찰 공유 | 통찰 1 있음 → `Share insight 1` → 수신자 1 체크 → `Share` | 미리보기가 통찰 1 바로 아래(패널 안)에 열림, 포커스 `#sharing-heading`, 창 스크롤 위치 그대로; `Shared.`·받는 사람에게 항목. 행동 3 | 막힘·실패 문장은 지금 규칙(미리보기 안 `#sharing-failure`) |
| 묶음 공유 | 미리보기 안 `Also share`에서 `Select Q&A 1 for sharing` 체크 | 미리보기가 두 항목으로 다시 읽힘, 그동안 `Share` `aria-disabled` + 이유 | 오래된 항목은 목록에서 `disabled`(지금 규칙) |
| 한 길 | 패널 | 패널 안에 선택 상자·`Review sharing` 없음 | — |
| 자료 공유 | 자료 화면 `Share`(Only me 자료) | 미리보기는 지금처럼 본문 열 맨 위 | — |
| 무관한 쓰기(D5b) | 미리보기 열림·수신자 고름, 다른 구성원이 주장 기록 | 미리보기가 저절로 다시 읽히고(그동안 `Share` 막힘 + `PreviewUpdating`), 끝난 뒤 첫 `Share`가 성공 | 경합으로 `Conflict`면 새 `ShareFailChanged` 문장 + 자동 다시 읽기(지금 동작) |
| 라이브 갱신 | 패널 열림, 질문 초안 있음, 다른 구성원이 쓰기 | 패널 열린 채, 초안 그대로 | — |
| 실패 문장(D5c) | 서버 `request conflicts with current state` / `request denied` / `AI response unavailable` / `question budget exhausted` / 그 밖 | `AskFailConflict` / `AskFailDenied` / `AskFailUnavailable` / 기존 `BudgetExhausted` / 기존 `AskNotAnswered`; 입력·같은 command 재시도 그대로 | — |
| 자료 문장(D7) | 자료 권한 줄 `(false, false)` | `Can be cited as evidence and selected as input when you generate a private AI summary.` | — |
| 다른 구성원 | 관찰자 | 소유자 질문·답 표지·통찰·`Only me` 제목이 HTML·접근성 트리·제목에 없음 | — |
| 한국어 | `ip_locale=ko` SSR | 새·바뀐 문장 한국어, 영어 값 없음(양성 대조: 영어 렌더에 있음) | — |

</intent-contract>

## Code Map

**근본 원인 재확인(확인(HEAD), 모두 다시 읽음).**

| 발견 | 근거(파일:줄) | 판정 |
|---|---|---|
| U1 패널이 맨 아래 | `style/tailwind.css:434-440`(`.app-frame` 첫 열 `--ds-space-navigation-width` 240px), `:123-134`(`.screen` padding `--ds-space-5` 24px ×2, `overflow: auto` — 스크롤 용기), `:1272-1282`(`.topic-workspace` flex-wrap, 본문 `min-width` 720), `:1313-1319`(`@container (width < 1104px)` → 패널 `flex: 1 1 100%`로 줄바꿈); 시험 `controls.rs:1251` 주석 "1280px: 992px of frame". 창 < 1392px(= 240 + 48 + 1104)면 패널이 본문 뒤로 감긴다. 내비게이션 접기는 `:1001-1019`(`max-width: 719.98px`)뿐이다. DESIGN :253 "공간이 부족하면 먼저 내비게이션을 접고, 그래도 … 쌓는다"와 다름. e2e가 이 동작을 굳힘: `assistance-panel.spec.ts:343` "At 1280px … the panel stacks after it". 엔트리 9 Review Triage T1도 같은 수치. | 원인 확인(계약 이탈) |
| U1 열린 패널이 화면 밖으로 길다 | `tailwind.css:1293-1296`(`position: sticky; top: 0; max-height: 100vh; overflow: auto`) — 그런데 머리글은 스크롤 용기 밖(`app_shell.rs:143-150`: `NavToggle`·`ContextHeader` 뒤 `.app-main` > `main.screen`)이라 패널이 보이는 본문 높이(창 − 머리글 340–440px, A3)보다 길다. 질문 폼은 차례·전문가 요청 뒤(`private_facilitator.rs:340-382`)라 기록이 늘면 아래로 밀린다(A4 "nested scroll area"). | 원인 확인 |
| U1 미리보기가 위에서 열림 | `routes.rs:2160-2169`(`div.topic-workspace` > `div.screen-column` 첫 자식 `SharingPreview` :2162·`SharingOutcome` :2163, 그 뒤 `PrivateFacilitator` :2166); CONVENTIONS :362-369가 "the preview opens at the head of the main column"을 규약으로 적음. 패널이 아래로 쌓인 창에서 아래 클릭 → 위 미리보기로 점프. | 원인 확인(규약대로의 결과) |
| U1 공유 경로 둘 | `private_facilitator.rs:568-580`(Q&A: `SelectionBox` + `ShareButton`), `:614-624`(통찰), `:668-680`(요약); `sharing_preview.rs:1064-1088`(`SharingSection`의 `review-sharing`), `:417-433`(`open_selection`/`open_item`). | 원인 확인 |
| U1 세션 열기 단계 | `private_facilitator.rs:413-435`(`SessionBlock` 세션 없음 → `open-private-session`), `assistant_forms.rs:332-335`(세션 없음 → `blocked_reason: AskBlockedNoSession`). 세션 열기는 member·topic마다 하나를 돌려주는 멱등 동작(`application/src/services/ai_session.rs:202-220` 기존 세션 반환). | 원인 확인 |
| U1 모드가 필수처럼 보임 | `assistant_forms.rs:248-261`(`SelectControl`, 선택지 다섯, `placeholder: FormChooseExplicitly` "Choose explicitly" `en.rs:311` — 다른 폼에서 "반드시 고르라"는 뜻으로 쓰는 문장), 검증은 질문만(`:175-185`), 요청은 빈 값이면 `None`(`:197`); 서버도 `None` 허용(`ai_session.rs:330-343`). A1이 본 여섯째 "Private"는 HEAD 선택지에 없다(빈 값 문장 또는 패널의 `Private` 표지를 읽은 것 — [INFERENCE]). | 원인 확인(표시 문제) |
| D5a 라이브 갱신에 닫힘 | 열림 플래그 쓰는 곳: 머리 버튼 `private_facilitator.rs:272-278`, 패널 닫기 `:331-335`, 코드 거절 `topic_frame.rs:1487-1488`, 마운트 때 한 번 `routes.rs:1978-1981`, 여는 곳 `topic_links.rs:238-239`·`workbench.rs:435-436`. 라이브 갱신 경로는 없다. 새로 읽는 동안 하위 트리를 유지(`routes.rs:2092-2098`). A3는 같은 시간대에 탭을 다시 열었다(`report-support.md:9`). | 감사와 같음: 아티팩트 가능성 큼 — 코드 변경 없음, 가드 G9로 굳힘 |
| D5b 무관한 쓰기 뒤 첫 Share 실패 | 서버: `versions` `application/src/services/sharing.rs:62-89`(보이는 모든 stream의 이벤트 수 + 토픽 버전), 비교 `:936-946` → `Conflict`(문장 `:36`). 작업 공간 스냅샷에 주장·이의·관계·정렬·입장·결정 이벤트가 들어감(memory 포트 `testkit/commit_memory.rs:741-760`; PG·Turso는 같은 포트 계약 — [INFERENCE: 어댑터 SQL은 읽지 않음]). **web 쪽 원인(감사에 없던 것):** 열린 미리보기는 `Topic`·`Material`·`Share`·`AiSession` 알림에만 다시 읽힌다(`sharing_preview.rs:788-796`) — `Claim`(주장·이의·관계)·`Understanding`·`Agreement` 등은 빠져 있어 이전 `expected_versions`로 보낸다. 실패 뒤에는 이미 자동으로 다시 읽는다(`failure_message` `:195-202` `Changed → reread: true`, `settle_share` `:404-409` `refresh += 1`). | 원인 확인(+web 원인 추가) |
| D5c 한 문장 | `routes.rs:98-114`(`ai_session_failure`: `Denied` :106 "request denied", `Conflict` :107 "request conflicts with current state", `ModelUnavailable \| InvalidModelResponse` :108-110 "AI response unavailable", `BudgetExhausted` :105), `command.rs:39-52`(위 문장은 모두 `Failure::Rejected`), `assistant_forms.rs:237`·`:278-284`(모든 `Rejected` → `AskNotAnswered`). 차감은 성공 뒤뿐: 모델 호출 `ai_session.rs:630`, 차감 이벤트 `decide_ask` `:692`·`QuestionAnswered` `:697`(감사의 `:633-642`·`:664-690`은 HEAD에서 밀림). 같은 네 문장을 이미 나눠 말하는 선례: `wording_suggestions.rs:32-46`(`clarification_failure`, `machine_text::{REQUEST_CONFLICT :947, BUDGET_EXHAUSTED :949, REQUEST_DENIED :951, AI_UNAVAILABLE :953}`), 문장 `en.rs:1258-1261`("No question was used."). | 원인 확인 |
| D7 자료 문장 | `permission_panel.rs:106`·`:264` → `Msg::PermissionEvidenceAndAi`(index 342, `en.rs:488` "…offered as AI context.", `ko.rs:473`), 영어 고정 표 `i18n.rs:10042`. 질문 맥락은 제목·목적·질문·이전 차례·관점(주장·이의)뿐(`ai_session.rs:428-471`, `context_assembler.rs:530` `perspectives`; AS S4), 자료 본문은 요약에서만(`assistant_forms.rs:603-698` `SummaryRequest.materials`; AD D7 `ai_session.rs:906-1010` — 줄은 HEAD에서 밀렸을 수 있음, 빌더가 이름으로 확인). | 원인 확인 |
| 제공자 안내 없음(AS S5) | 패널 문장 `PrivateScope` 728 "Private — only you and the AI see this…"(`en.rs:878`), `QuestionHint` 749 "Only you and the AI see your question…"(`en.rs:899`). 제공자는 코드에 고정: 모든 승인 판정이 `permits("openai", …)`(`ai_session.rs:413,555,626,1011,1025,1088,1142`, `breadth_depth.rs:286,394,477` — 16곳), 승인 기록 `domain/src/data_processing.rs:8-65`의 `provider`. web은 제공자 이름을 받지 않는다(`AiSessionWire` `wire/src/lib.rs:539-555`에 없음). | 원인 확인 |

**바꾸는 곳(확인(HEAD)).**

- `style/tailwind.css` — `.app-frame` :434-440, `.nav-toggle` :587-589, 좁은 폭 접기 :1001-1019, `.topic-workspace` :1272-1282, `.private-facilitator` :1286-1306(높이 상한), 쌓임 :1313-1319. 새 수치 없음(1392 = 토큰 합을 적은 것 — 기존 1104와 같은 방식, 시험이 토큰 합과 같음을 지킴).
- `crates/web/src/app_shell.rs` :141-151 — `TopicContext.assistant`가 켜져 있으면 `.app-frame`에 plan-only 수정자 `app-frame--assistant-open`. `crates/web/src/workspace_nav.rs` `NavToggle` :314·`NavControl` :233-302 — 접힌 내비게이션 열기·닫기 동작 그대로 재사용(새 동작 없음).
- `crates/web/src/controls.rs` 시험 `a_stacked_panel_fills_the_column_and_a_side_by_side_one_keeps_its_width` :1251 — 그대로 통과해야 하며 옆에 새 CSS 시험(G1·G2).
- `crates/web/src/private_facilitator.rs`(1280줄) — `PrivateFacilitator` :286-402 순서 바꿈(머리 → 질문 폼 → 대화 → 통찰·요약 목록 → `More private tools` → 공유 묶음), `SessionBlock` :406-474(세션 없음 블록은 `More private tools` 안으로), `SelectionBox` :478-502 패널에서 제거(미리보기 안 목록으로 옮김), `ShareButton` :506-534(같은 자리 미리보기), `QaTurn`·`InsightList`·`SummaryList`의 선택 상자 제거. 시험 모듈 :695- (`the_share_selection_is_hidden_in_the_simple_view` :864, `a_stale_turn_cannot_be_selected_or_shared` :1080, `insights_and_summaries_are_list_items_with_share_actions` :1112 등은 새 구조에 맞춰 같은 강도로 고침).
- `crates/web/src/assistant_forms.rs`(1348줄) — `AskFormView` :225-290(고급 접기, 제공자 문장, `aria-describedby`, 실패 문장 분기), `AskForm` :290-408(세션 없음이면 열고 묻기), 요약 폼 뷰 :799-930 부근(`SummaryProviderNotice`), plan-only `ask_failure(&ServerFnError) -> Msg`.
- `crates/web/src/sharing_preview.rs`(2187줄) — `PreviewSource`·`ShareOrigin` :31-45(plan-only `PreviewPlace { Panel, Column }`), `SharingState::open_item`·`open_selection` :417-433, `PreviewBody` 알림 종류 :788-796 → plan-only `PREVIEW_WAKE_KINDS`, `PreviewReady` :891-1021(`Also share` 목록, 다시 읽는 동안 이유), `SharingSection` :1064-1088(`Review sharing` 제거), `failure_message` :195-202(문장만).
- `crates/web/src/routes.rs` — `FrameTopic` 마크업 :2160-2169(본문 열 머리 `SharingPreview`는 `PreviewPlace::Column`일 때만), `TopicFrame` 문서 주석 :1620-1623. `ai_session_failure` :98-114는 **바꾸지 않는다**(읽기만).
- `crates/web/src/materials.rs`(자료 공유 → `open_item(..., PreviewPlace::Column)`), `crates/web/src/topic_frame.rs`(`share_material` 모양 그대로), `crates/web/src/permission_panel.rs`(문장 키만 — 코드 무변경 예상).
- `crates/web/src/i18n.rs`·`i18n/en.rs`·`i18n/ko.rs` — Design Notes "카탈로그". 영어 고정 표 `assistance_english_equals_the_contract_sentences` :10461(`PrivateScope` :10469, `ShareFailChanged` :10657 등)과 :10042(`PermissionEvidenceAndAi`)를 사용자 결정 S8 문장으로.
- `crates/web/src/locale_ssr_tests.rs` — 새 문장 한국어 SSR 행.
- 재사용(바꾸지 않음): `controls::DetailDisclosure` :486-509(note 칸으로 고른 모드), `controls::ChoiceGroup` :272, `controls::SelectControl` :210, `live_updates::use_minimum` :52-74, `wording_suggestions::clarification_failure` :32-46(모양 선례), `machine_text` 상수 넷 :947-953, `Msg::{FacilitationModeLine 908, BudgetExhausted, SelectQaForSharing 763, SelectInsight 774, SelectSummary 787, SelectAtLeastOne 791}`.
- e2e(확인(HEAD)): `support.ts` `topicFrameParts` :128, `mainColumn` :130, `sharingPreview` :141, `NAMED_COMPONENT_SCREENS` :444-465(`"private-facilitator": "private-panel"` :452, `"sharing-preview"` :453), `privatePanel`·`askButton`·`questionInput`·`remaining`·`askForm`·`privatePanelToggle` :1870-1880, `openPrivatePanel` :1883, `openSession` :1890, `ask` :1898, `facilitationMode` :2019, `shareQaWith` :2043-2061; `playwright.config.ts` `testMatch` :5, reporter `experience-report.mjs` :17; `experience-report.mjs`(attachment 접두사 `budget-`·`same-named-`, self-test); `access-boundary.spec.ts:95-102`(소스·접근성 트리·제목 스캔 패턴); 가짜 모델 `AI_TEST_SCENARIO: fixed-answer`(`docker-compose.yml:201,317`, `server/src/test_model.rs:16-28`). 선택 상자·`Review sharing`을 쓰는 스펙(이전 대상): `sharing.spec.ts`(14곳), `ai-stale.spec.ts`(7), `kf2-demo`(3), `invariant-impact`(3), `objection`(2), `facilitation-mode`(2), `client-relay-settings`(2, :601-606 이름 있는 컴포넌트 화면), `breadth-depth`(2), `assistance-panel`(1)과 `support.ts` `shareQaWith`. 모드 상자를 고르는 스펙: `epic-facilitation-depth`(8), `facilitation-mode`, `answer-reuse`, `assistance-panel`. `openSession` 사용 스펙 30여 개는 helper 하나로 따라온다.
- 문서(확인(HEAD)): README :739("AI session configuration and e2e"), :1244(82 files / 251 tests), :1254(`assistance-panel.spec.ts` 설명), :1311(`correctness-fixes` 설명 — 새 스펙 설명은 그 뒤), :1328("81 baseline"), :1505-1530("Selective sharing"); CONVENTIONS :140-168(Experience gate), :362-369(패널·미리보기 규약); `docs/demo-presentation.md:35,50,51`(`Review sharing` 안내); `deferred-work.md` 끝(:648 12.23 절 뒤).
- 계약: EXPERIENCE :91(S-03 어느 영역에서나 여는 보조 패널, S-04는 공유할 항목에서 진입), :103(예산 측정은 보조 패널 닫힘), :146 private-facilitator, :147 sharing-preview, :154 feedback-message, :155 action-control, :157 detail-disclosure, :200(미리보기 무효화는 이유·차단을 즉시), :205(비모달·포커스 복귀), :214(한도); DESIGN :62 `assistant-width`, :116-128, :253(Layout: 내비게이션 먼저 접기, 덮지 않기), :282-283; AD-8, AD-10(:121), AD-13(:135-139), AD-15(:147-152).

## Tasks & Acceptance

**Execution:**

- [ ] **K1 배치와 높이** (소유: 빌더) `style/tailwind.css`(패널이 열려 있고 창이 1392px 미만이면 `.app-frame--assistant-open`에서 내비게이션이 720px 미만과 같은 방식으로 `nav-toggle` 뒤로 접힘; 패널 높이 상한 = `.screen`의 보이는 높이 — 방법은 빌더 선택, 새 토큰·수치 없음; 쌓임 규칙 그대로), `crates/web/src/app_shell.rs`(수정자 클래스), `crates/web/src/controls.rs` 시험(G1·G2), `crates/web/src/a11y_shell_keyflow_tests.rs` SSR 시험(G1b — `app_shell.rs`에는 시험 모듈이 없다, 확인(HEAD); 셸 SSR 시험은 `lib.rs:88-94`의 시험 모듈들에 있다). -- U1 배치(S1).
  - 받아들임: `env -u RUST_LOG cargo fmt --check`; `env -u RUST_LOG cargo test -p ideapot-web --features server --lib -- controls a11y_shell_keyflow workspace_nav context_header` 통과(새 시험 이름이 `running` 목록에 있음); 가드 G1·G2 실패 관찰.
- [ ] **K2 질문 영역** (소유: 빌더) `crates/web/src/private_facilitator.rs`(순서, `More private tools` 접기, 세션 없음 블록 이동), `crates/web/src/assistant_forms.rs`(고급 접기 + `ModeGeneral`·`ModeHelp`, `AskProviderNotice` + `aria-describedby`, 세션 없이 `Ask privately` → 열고 묻기, `ask_failure` 분기, `SummaryProviderNotice`), `crates/web/src/i18n.rs`·`i18n/en.rs`·`i18n/ko.rs`(2103–2110, 재사용 키 753, 바뀐 문장 342·728·749), `crates/web/src/locale_ssr_tests.rs`, 같은 파일들의 시험(Design Notes "시험 K2"). -- U1 컨트롤·세션·모드, AS S5, D5c, D7(S2·S4·S5·S7·S8).
  - 받아들임: `cargo fmt --check`; `cargo test -p ideapot-web --features server --lib -- private_facilitator assistant_forms breadth_depth permission_panel i18n locale_ssr wording_suggestions` 통과; 가드 G3–G6·G10 실패 관찰.
- [ ] **K3 공유 한 길과 미리보기** (소유: 빌더) `crates/web/src/sharing_preview.rs`(`PreviewPlace`, 항목에서 열면 선택 := [그 항목], `Also share` 목록, `Review sharing` 제거, `PREVIEW_WAKE_KINDS`, 다시 읽는 동안 이유 `PreviewUpdating`, `ShareFailChanged` 새 문장), `crates/web/src/private_facilitator.rs`(선택 상자 제거, `ShareButton`이 같은 자리에 미리보기), `crates/web/src/routes.rs`(본문 열 머리는 `Column`만, 문서 주석), `crates/web/src/materials.rs`(자료 공유 = `Column`), 카탈로그(재사용 키 790·804, 바뀐 문장 828), 시험(Design Notes "시험 K3"). -- U1 공유 경로, D5b(S3·S6).
  - 받아들임: `cargo fmt --check`; `cargo test -p ideapot-web --features server --lib -- sharing_preview sharing private_facilitator materials topic_frame locale_ssr` 통과; 그다음 `cargo test -p ideapot-web --features server --lib` 전체 통과(수치를 Notes에); `cargo clippy -p ideapot-web --features web --target wasm32-unknown-unknown -- -D warnings` 경고 0; 가드 G7·G8 실패 관찰.
- [ ] **K4 e2e·보고서·문서** (소유: e2e 작업자 — `e2e/private-panel-usability.spec.ts`(새), `e2e/support.ts`, `e2e/experience-report.mjs`, `e2e/playwright.config.ts`, 이전 대상 스펙; 빌더 — `README.md`, `CONVENTIONS.md`, `docs/demo-presentation.md`, `deferred-work.md`). Design Notes "새 스펙"·"측정"·"e2e 이전"·"문서". **새 스펙을 `testMatch`(12.23처럼 목록 맨 앞)와 README 스펙 목록·수치에 등록한다.** -- 측정과 브라우저 증명.
  - 받아들임: `npm --prefix e2e run check:helpers`·`check:helpers:self-test`·`report:self-test` 통과(`0 violations in 83 spec files`); `rg -c '"private-panel-usability.spec.ts"' e2e/playwright.config.ts` = 1, `rg -c 'private-panel-usability.spec.ts' README.md` ≥ 1; 12.2의 dummy env `--list`가 `Total: 253 tests in 83 files`이고 새 스펙 두 이름이 목록에 있음(수만 보지 않는다); 바꾼 스펙 `tsc`(이전 계획과 같은 설정) 오류 0; 새 스펙과 이전 대상 스펙의 narrow **PG와 Turso 둘 다** 통과(이름으로, 한 번에 하나); 그다음에만 전체 게이트.
- [ ] 각 배치 — Implementation Notes(한국어)에 바꾼 파일, HEAD `b6f1953` 이름과 다른 점, 계획 밖 결정, 가드 제거 결과, 명령·종료 코드·시간·로그 경로(A8)를 적는다.

**Acceptance Criteria:**

- Given 1280×900 창과 닫힌 패널, when `Private questions`를 누르면, then 패널이 본문 열 옆에 겹치지 않고 열리고 패널의 `Ask privately`가 창 안에 보인다.
- Given 세션이 없는 새 구성원, when 패널을 열고 질문을 입력해 `Ask privately`를 누르면(3 행동), then 세션이 열리고 답 차례가 보이며 제공자 문장이 그 질문 입력을 설명한다.
- Given 저장된 통찰 하나, when `Share insight 1` → 수신자 → `Share`(3 행동), then `Shared.`이고 받는 사람만 그 통찰을 받으며, 패널에 선택 상자와 `Review sharing`이 없다.
- Given 열린 미리보기와 고른 수신자, when 다른 구성원이 주장을 기록하면, then 미리보기가 다시 읽힌 뒤 첫 `Share`가 성공한다(공유 POST 1, 실패 줄 없음); Given 열린 패널과 질문 초안, when 라이브 갱신이 오면, then 패널과 초안이 그대로다.
- Given 관찰자, when 소유자의 질문·답·공유하지 않은 통찰·`Only me` 자료가 있는 사안을 열면, then 그 내용이 페이지 소스·접근성 트리·제목에 없다.
- Given 새 스펙 실행, when 보고서가 쓰이면, then `experience-report.md`에 "Task action counts" 표(질문 행동 수, 공유 행동 수, 열 때 보이는 컨트롤 수 둘)가 있고 실패로 바뀌지 않는다.
- Given 전체 게이트(fmt, clippy PG·Turso·wasm, `cargo test --workspace`, PG 무시 시험, conformance, `cargo xtask verify`, `cargo xtask experience-check`·`--self-test`, 라이선스), when 실행하면, then 모두 통과하고 경고 0; Given PG·Turso compose e2e 전체, then 스택마다 `253 passed`.

## Implementation Notes

## Plan Change Log

- 2026-11-22 (계획 작성): `tickets.py find 12.24`의 `plan` 경로(`story-ai-24-plan.md`) 대신 오케스트레이터 지시의 `story-private-panel-usability-plan.md`로 썼다. `ticket: '24'`. STOP S1–S9 미결, 상태 `draft`.
- 2026-11-22 (사용자 결정): 계획 STOP S1–S9를 모두 권장 기본값으로 확정했다 — S1 DESIGN대로 1392px 미만에서 내비 먼저 접기·1152px 미만만 쌓기·높이 상한, S2 첫 `Ask privately`가 세션을 열고 보냄 + `More private tools`, S3 항목마다 `Share …` 하나 + 패널 안 미리보기·`Also share`·수신자, 선택 상자·`Review sharing` 제거, 자료는 본문 열 머리, S4 닫힌 고급 접기 + `General (no particular mode)`, S5 `OpenAI`를 말하는 늘 보이는 제공자 문장(질문·요약 폼, `aria-describedby`), S6 모든 변경에 미리보기 다시 읽기 + 다시 읽는 동안 이유와 함께 `Share` 막힘(서버 결합 그대로), S7 실패 문장 넷 분리·"No question was used"·차감 그대로·AD-10 기록은 deferred-work(14.5), S8 342·728·749·828 영어 문장 예외 승인과 753·790·804 다시 쓰기, S9 커밋된 스펙이 수치를 보고만 하고 에이전트 재걷기는 14.10 준비의 선택 단계(티켓 verify 읽기 변경 — epic Notes와 tickets.toml은 오케스트레이터). 결정을 intent-contract "사용자 결정"에 적고 대안(서랍, 패널 열 때 세션 자동 열기, 묶음 없는 공유, 패널 머리 미리보기, `Clarification` 기본, 이름 없는 제공자 문장, 문장만 바꾸는 D5b, `MessageCodeWire` 코드, 재걷기 필수)과 계획 단계 STOP 목록을 지웠다. Design Notes에 verify 문장 제안을 더했다. 빌드 중 STOP B1–B8은 그대로. 상태 `draft` → `ready-for-dev`.

## Review Triage Log

## Design Notes

**감사 대조(감사·보고서와 확인(HEAD)의 차이).** (1) D5b: 감사는 서버 결합만 봤다. web의 미리보기가 `Claim` 등 알림에 다시 읽히지 않는 것(`sharing_preview.rs:788-796`)이 첫 `Share` 실패의 직접 원인이고, 실패 뒤 자동 다시 읽기는 이미 있다(`:404-409`). 그래서 "실패하면 새 미리보기를 보인다"는 지금도 되고, 고칠 것은 "실패하지 않게 미리 다시 읽기"와 문장이다. (2) D5c: 차감 줄은 `ai_session.rs:692-697`(감사 `:664-690`), 모델 호출 `:630`. (3) D5a: 열림 플래그를 켜는 곳이 둘 더 있다(`topic_links.rs:238-239`, `workbench.rs:435-436`) — 닫지 않으므로 판정은 같다. (4) U1 "여섯 모드": HEAD는 다섯 + 빈 값. (5) U1 "맨 아래": 원인은 창 폭 1280px의 줄바꿈 규칙이지 패널 자체 위치가 아니다; 1440px 이상에서는 이미 옆에 열린다(`assistance-panel.spec.ts` 첫 시험). (6) AS S5의 "Only you and the AI see your question"은 `QuestionHint` 749.

**배치(사용자 결정 S1).** DESIGN :253 순서를 그대로 구현한다: 패널이 열리고 프레임이 1104px를 지킬 수 없으면 먼저 내비게이션을 접는다(창 1392px 미만, 기존 720px 미만 규칙과 같은 접힘·`NavToggle`). 그래도 모자라면(창 1152px 미만 = 1104 + 48) 지금처럼 본문 뒤로 쌓는다. 쌓임 순서는 DOM 순서와 같은 "본문 뒤"를 유지한다(읽기·Tab 순서와 화면 순서가 같다). 패널 높이는 `.screen`의 보이는 높이를 넘지 않는다(머리글이 스크롤 용기 밖이므로 `100vh`는 틀림). 패널을 닫으면 내비게이션은 원래대로다. 포커스 규칙(열면 `#private-ai-heading`, 닫으면 여는 버튼)은 그대로다.

**패널 구성(사용자 결정 S2).** 머리(제목, 비공개 줄, `PrivateNotAgreement`, 닫기) → 세션 줄(`Remaining questions`·한도 안내·소진/재개 — 지금 그대로, 세션이 있을 때만) → 선택된 이의 줄(지금 그대로) → **질문 폼**(`AskForm`: `Question`, 제공자 문장, `Ask privately`, 고급 접기, 재사용 후보 — 14.1 진행 줄은 이 폼의 상태 줄 자리) → 대화(Q&A 차례, 전문가 작성기·보낸 요청 — 엔트리 22 구성요소는 props만) → `Insights and summaries` 목록(기록만) → `DetailDisclosure#private-tools` `More private tools`(세션 없음: `Open private session`; 세션 있음: 폭과 깊이 점검·통찰 쓰기·요약 만들기 여는 버튼과 그 폼) → 공유 묶음(`Your shares`). 세션 없이 `Ask privately`를 누르면 질문 검증이 먼저이고(빈 질문이면 요청 0), 통과하면 프레임이 `open_topic_ai_session`을 보내고 돌아온 세션으로 같은 폼을 제출한다(세션 열기는 멱등). 열기 실패는 질문 폼 상태 줄에 `SessionUnavailable`, 질문 요청 0. `AskBlockedNoSession`(753)은 쓰이지 않으므로 `MoreTools`로 다시 쓴다. `Open private session`은 엔트리 22 문장 `WordingOpenSession`("Open your private session in Private AI facilitation …", `en.rs:1230`)이 가리키므로 남긴다.

**공유 한 길(사용자 결정 S3).** 패널의 Q&A·통찰·요약마다 `Share …` 하나. 누르면 프레임 선택을 `[그 항목]`으로 두고 미리보기(`PreviewPlace::Panel`)가 그 항목의 행동 줄 바로 아래(같은 `li`/`article` 안)에 열리고 포커스는 `#sharing-heading`. 미리보기 안 순서: 출처 줄 → `Selected content` → **`Also share`**(`ChoiceGroup`, 회원의 다른 공유 가능한 항목을 `Select Q&A n for sharing`/`Select insight n for sharing`/`Select summary n for sharing` 라벨로, 오래된 항목 `disabled`) → 제외 줄 → `PermissionPanel`(수신자) → 이유 → `Share`·`Back to edit`·`Cancel`. 선택이 비면 이유 `SelectAtLeastOne`. 미리보기를 연 항목 행동이 없어지면 포커스 규칙은 지금 `focus_return_ids` 그대로. 자료 화면의 `Share`는 `PreviewPlace::Column`(본문 열 머리, 지금 그대로). `PreviewSource::Selection`/`Item` 구분은 하나로 합친다(항목에서 열면 선택 초기화). `ReviewSharing`(790)은 `PreviewAlsoShare`로, `PreviewFromSelection`(804)은 `PreviewUpdating`으로 다시 쓴다. 360px 안에서 경험 바닥(44px, F5 겹침·잘림)을 못 지키면 STOP B6.

**모드(사용자 결정 S4).** 질문 폼 안 `DetailDisclosure#ask-ai-options`, 요약 `Advanced: facilitation mode`, 닫힘 기본. 고른 모드가 있으면 note = 기존 `FacilitationModeLine`(`Facilitation mode: {label}`). 선택 상자 첫 값(빈 값)의 문장 = `ModeGeneral`(이 상자만 — 다른 폼의 `FormChooseExplicitly`는 그대로), 상자 아래 한 줄 `ModeHelp`. 보내는 값은 지금과 같다(빈 값 → `None`). 고급 접기는 네이티브 `details`라 열림 상태는 패널 마운트 동안 남는다(패널은 숨겨질 뿐 내려가지 않음).

**제공자 문장(사용자 결정 S5).** 질문 폼: `Ask privately` 바로 위 `p#ask-ai-provider`(`AskProviderNotice`), 늘 보임(접히지 않음), `Question`의 `aria-describedby`에 포함. 요약 폼: 제출 위 `SummaryProviderNotice`. 제공자 이름은 카탈로그 리터럴 `OpenAI` — application이 모든 승인 판정에서 `"openai"`를 고정하므로 지금은 참이다. 제공자가 설정 가능해지면(AD-11, 13.4) 승인 기록의 `provider`에서 와야 한다(deferred-work에 적음). 머리의 `PrivateScope`와 `QuestionHint`는 "AI만 본다"를 "다른 구성원은 공유 전까지 보지 않는다"로 바꾼다(사용자 결정 S8). 13.4가 나중에 구성원용 승인 범위 줄을 이 문장에서 닿게 한다(이 엔트리 밖).

**D5b(사용자 결정 S6).** `PREVIEW_WAKE_KINDS` = 사안 범위 `ChangeKind` 전부(`Topic`·`Material`·`Claim`·`Share`·`AiSession`·`ExpertRequest`·`Understanding`·`Agreement`·`Execution`·`ParticipationScope`·`ClientRelay`·`Artifact`·`Concept`·`Delivery`; `Resync`·`AccessRecheck`·`Unknown`은 `use_minimum`의 reset으로 이미 다시 읽음). 시험이 `ChangeKind`의 완전한 `match`로 새 종류를 강제로 분류하게 한다. 서버 결합에 무엇이 들어가는지 web이 추측하지 않으려고 "사안의 모든 변경"으로 잡는다(더 깨어나는 것은 읽기 한 번 비용). 첫 읽기 뒤 다시 읽는 동안 `Share`는 `aria-disabled`이고 `#sharing-reason`이 `PreviewUpdating`(EXPERIENCE :200 "미리보기 무효화는 이유와 차단을 즉시"). 경합으로 여전히 `Conflict`면 지금처럼 다시 읽고 새 `ShareFailChanged` 문장. 자동 재전송은 없다.

**D5c와 AD-10(사용자 결정 S7).** plan-only `ask_failure(error) -> Msg`: `REQUEST_CONFLICT` → `AskFailConflict`, `REQUEST_DENIED` → `AskFailDenied`, `AI_UNAVAILABLE` → `AskFailUnavailable`, `BUDGET_EXHAUSTED` → 기존 `BudgetExhausted`, 그 밖 → 기존 `AskNotAnswered`(`wording_suggestions::clarification_failure`와 같은 모양, `machine_text` 상수 재사용). `FormStatus::Rejected(text)` 안의 서버 문장으로 고른다. 재시도·command 정체성은 그대로. 문장의 "No question was used"는 지금 코드(성공 뒤 차감, D78 `epic-facilitation-initiative.md:64`)와 엔트리 22 문장(`en.rs:1258-1261`)과 같다. **조정 기록:** AD-10(`architecture-…md:121`)은 "모든 실제 모델 호출은 시작 전 차감"이라 적고, 코드와 D78은 구성원 질문을 성공 뒤 차감한다. 이 엔트리는 차감을 바꾸지 않는다. 14.5가 자동·자기·하위 호출의 선차감을 정할 때 구성원 질문이 바뀌면 `AskFail*`·`WordingFail*`의 "No question was used"를 함께 고친다 — deferred-work 새 절과 14.5 계획 체크포인트용 한 줄.

**카탈로그(`// <12.24>`; 사용자 결정 S5·S7·S8).**

| 키 | index | 영어 | 한국어 |
|---|---|---|---|
| `AskProviderNotice` (새) | 2103 | `Asking sends your question, your earlier questions in this session, the topic's title and purpose, and the claims, conditions and objections you can see here to OpenAI, the external model provider, under this topic's data-processing approval. Material contents are not sent; to use materials, generate a summary.` | `질문하면 질문, 이 세션의 이전 질문, 사안의 제목과 목적, 여기서 볼 수 있는 주장·조건·이의가 이 사안의 데이터 처리 승인에 따라 외부 모델 제공자 OpenAI로 전송됩니다. 자료 본문은 전송되지 않습니다. 자료를 쓰려면 요약을 만드세요.` |
| `SummaryProviderNotice` (새) | 2104 | `Generating a summary sends the selected questions and answers and the contents of the selected materials to OpenAI, the external model provider, under this topic's data-processing approval.` | `요약을 만들면 고른 질문과 답, 고른 자료의 본문이 이 사안의 데이터 처리 승인에 따라 외부 모델 제공자 OpenAI로 전송됩니다.` |
| `AskFailConflict` (새) | 2105 | `The topic changed while the answer was being prepared. No question was used; ask again.` | `답을 준비하는 동안 사안이 바뀌었습니다. 질문은 쓰지 않았으니 다시 물어보세요.` |
| `AskFailDenied` (새) | 2106 | `Not asked: AI processing is not approved for this topic. No question was used.` | `질문하지 않았습니다: 이 사안에는 AI 처리가 승인되지 않았습니다. 질문은 쓰지 않았습니다.` |
| `AskFailUnavailable` (새) | 2107 | `The AI model did not return a usable answer. No question was used; your question is still here to try again.` | `AI 모델이 쓸 수 있는 답을 주지 않았습니다. 질문은 쓰지 않았고 그대로 있으니 다시 시도하세요.` |
| `AskOptions` (새) | 2108 | `Advanced: facilitation mode` | `고급: 퍼실리테이션 목적` |
| `ModeGeneral` (새) | 2109 | `General (no particular mode)` | `일반(목적 지정 없음)` |
| `ModeHelp` (새) | 2110 | `Optional. General gives an ordinary answer; a mode asks the AI to clarify, find conflicts, gather minority views, generate insights or question you Socratically.` | `선택 사항입니다. 일반은 보통의 답을 주고, 목적을 고르면 AI가 명료화, 상충 찾기, 소수 관점 모으기, 통찰 만들기, 소크라테스식 질문을 합니다.` |
| `AskBlockedNoSession` → `MoreTools` (다시 씀) | 753 | `More private tools` | `다른 비공개 도구` |
| `ReviewSharing` → `PreviewAlsoShare` (다시 씀) | 790 | `Also share` | `함께 공유` |
| `PreviewFromSelection` → `PreviewUpdating` (다시 씀) | 804 | `The topic changed; this preview is being updated before you can share.` | `사안이 바뀌어 공유하기 전에 미리보기를 다시 읽는 중입니다.` |
| `PermissionEvidenceAndAi` (문장 변경, D7) | 342 | `Can be cited as evidence and selected as input when you generate a private AI summary.` | `근거로 인용할 수 있고, 비공개 AI 요약을 만들 때 입력으로 고를 수 있습니다.` |
| `PrivateScope` (문장 변경) | 728 | `Private — other topic members do not see this until you choose to share it.` | `비공개 — 공유를 고르기 전까지 다른 구성원은 보지 않습니다.` |
| `QuestionHint` (문장 변경) | 749 | `Other topic members do not see your question or its answer until you share them.` | `공유하기 전까지 다른 구성원은 질문과 답을 보지 않습니다.` |
| `ShareFailChanged` (문장 변경, D5b) | 828 | `This preview changed after another update in the topic. Review the updated preview and share again.` | `사안의 다른 변경으로 미리보기가 바뀌었습니다. 바뀐 미리보기를 확인하고 다시 공유하세요.` |

새 index는 2103–2110 여덟이다. 다시 쓰는 키의 `EXAMPLES`·`example_index` 자리는 그대로이고 이름만 바뀐다. 새 키는 `EXAMPLES`·`example_index`·en·ko를 함께 고치고(`examples_cover_every_variant_exactly_once` :9335) 영어 고정 표에 행을 더한다. 다른 사용처가 있는지 빌더가 `rg 'Msg::(AskBlockedNoSession|ReviewSharing|PreviewFromSelection)'`로 확인한다(확인(HEAD): `assistant_forms.rs:334`, `sharing_preview.rs:1078`·`:425`뿐).

**시험 K1.** G1 `the_navigation_folds_first_when_the_open_panel_cannot_sit_beside_the_area`(CSS: 수정자 규칙의 너비 = `navigation-width + 2×space-5 + breakpoint-compact + space-5 + assistant-width` = 1392, 규칙 안에 내비 숨김·`nav-toggle` 표시; 반대 사례: 수정자 없는 `.app-frame` 규칙은 그대로); G1b `the_shell_marks_the_frame_while_the_private_panel_is_open`(SSR: 열림 → 클래스 있음, 닫힘 → 없음); G2 `the_open_panel_is_never_taller_than_the_visible_screen`(CSS: `.private-facilitator`에 `max-height: 100vh` 없음, 빌더가 고른 상한 선언이 있음). 기존 `a_stacked_panel_fills_the_column_and_a_side_by_side_one_keeps_its_width` 그대로 통과.

**시험 K2.** G3 `the_question_form_comes_right_after_the_panel_head`(SSR: `#private-ai-question`이 첫 `article.qa-turn`·`#private-tools`보다 앞); G3b `on_open_the_panel_shows_five_controls_for_a_new_member`(SSR: 세션 없음 → 보이는 컨트롤 = 닫기·고급 summary·질문·묻기·도구 summary, `open-private-session`은 `details` 안); G4 `asking_without_a_session_opens_it_then_sends_the_same_question`(모델/상태 시험: 세션 없음 + 유효 질문 → 열기 요청 하나 다음 같은 폼 제출; 빈 질문 → 요청 0; 열기 실패 → `SessionUnavailable`, 질문 요청 0); G5 `the_provider_notice_describes_the_question_in_both_locales`(정확 문장, `aria-describedby`에 `ask-ai-provider`, 한국어 행, 요약 폼 문장); G6 `each_ask_refusal_says_its_own_sentence`(네 서버 문장 → 네 키, 모르는 문장 → `AskNotAnswered`, `BudgetExhausted` 재사용; 반대 사례로 같은 입력 재시도가 같은 command); G10 `the_mode_waits_behind_advanced_and_defaults_to_general`(닫힌 `details`, 빈 값 문장 `ModeGeneral`, 고른 모드의 note, 요청 `facilitation_mode` None/Some). `PermissionEvidenceAndAi` 문장은 `permission_panel` 기존 시험과 고정 표로.

**시험 K3.** G7 `the_panel_has_one_share_action_per_item_and_no_selection_review`(SSR: 패널에 `review-sharing`·`select-qa-`·`select-insight-`·`select-summary-` 없음, 항목마다 `share-…` 하나; 항목에서 연 미리보기는 그 항목 안에 있고 본문 열 머리에는 없음; 자료 공유는 본문 열 머리 — 양성 대조); G7b `also_share_lists_the_members_other_shareable_items`(오래된 항목 disabled, 선택 바꾸면 미리보기 요청 항목이 바뀜); G8 `the_sharing_preview_reads_again_on_every_topic_change`(`PREVIEW_WAKE_KINDS`가 사안 범위 종류 전부 — 완전한 `match`); G8b `a_preview_read_again_blocks_share_with_its_reason`(첫 읽기 뒤 다시 읽는 중 → `share_ready` false, `#sharing-reason` = `PreviewUpdating`); 기존 `failure_message` 표 시험(:1702-1731)은 새 문장으로. 기존 시험 `closing_asks_for_the_control_that_opened_it_…`·`a_late_s…`(epoch)는 그대로 통과.

**새 스펙 `e2e/private-panel-usability.spec.ts`(시험 2개, 영어, 1280×900 — A2의 창).**
1. `a new member asks and shares in three actions each, with the provider notice in view, and nobody else sees the panel`. `seedTopic`(owner·member, 관찰자 1). 세는 helper(아래 "측정")로: 영역 화면에서 `Private questions`(1) → 패널 상자가 본문 열 오른쪽·겹침 0·`Ask privately`가 창 안 → 보이는 컨트롤 수 기록(새 구성원) → `Question` 입력(2) → 제공자 문장 보임·`toHaveAccessibleDescription`에 포함 → `Ask privately`(3) → `open_topic_ai_session` POST 1·`ask_topic_ai` POST 1, 차례 보임. 준비(세지 않음): `More private tools` → `Write a private insight` → 저장. 다시 세기: `Share insight 1`(1) → 미리보기가 패널 안(상자 포함 관계)·창 스크롤 그대로 → 수신자 체크(2) → `Share`(3) → `Shared.`. 패널에 선택 상자·`Review sharing` 0. 세션+기록이 있을 때 다시 연 보이는 컨트롤 수 기록. 관찰자 페이지의 `content()`·`ariaSnapshot()`·`title()`에 질문·답 표지·공유 안 한 둘째 통찰·`Only me` 자료 제목이 없음(`access-boundary.spec.ts:95-102` 패턴), 받는 사람에게는 공유한 통찰만. `task-ask`·`task-share`·`task-controls-new`·`task-controls-returning` attachment.
2. `another member's write refreshes an open preview so the first Share goes through, and a live update keeps the panel and the draft`. 소유자: 패널 열고 질문 초안 입력 → 두 번째 구성원이 CLI `workbench` `RecordClaim` → 작업 공간 읽기 cursor가 바뀐 뒤에도 `aria-expanded=true`·초안 그대로. 통찰 공유 미리보기 열고 수신자 고름 → 다른 구성원이 다시 주장 기록 → 미리보기의 `data-reflected-cursor`가 바뀔 때까지(상한 있는 `expect.poll`) → `Share` 한 번 → `Shared.`, `share_selected_items` POST 정확히 1, `#sharing-failure` 0.

**측정(보고만, 사용자 결정 S9).** 정의: 행동 = 페이지에 대한 사용자 입력 한 번(`click`·`fill`(문장 전체 1)·`check`·`selectOption`·`press`), REC §1의 "클릭·입력·선택·이동"과 같다. 스펙은 `support.ts`의 plan-only `countedActions()`(호출마다 1을 더하고 동작을 실행하는 래퍼)로만 사람 행동을 하고, 준비 단계는 세지 않는다. 시작 상태: 질문 = 영역 화면, 패널 닫힘, 세션 없음; 공유 = 패널 열림, 통찰 하나 저장됨. 끝 상태: 차례가 보임 / `Shared.`. 보이는 컨트롤 = plan-only `visibleControls(region)`: 패널 안 `getByRole` `button`·`link`·`textbox`·`combobox`·`checkbox`·`radio`와 `summary` 요소 중 `isVisible()`인 것의 수(구조 선택자는 support에만). 두 맥락: 새 구성원(세션 없음), 돌아온 구성원(세션 + Q&A 1 + 통찰 1). attachment 이름 `task-…`, 본문 JSON `{ task, actions | controls, target, context, viewport, origin }`(UUID·사안 제목 없음). `experience-report.mjs`는 `task-` 접두사를 모아 새 절 "## Task action counts (scripted minimum path, report only)" 표(task | measured | target | context)를 쓰고, self-test에 within/over 행·UUID 거부·혼합 보고를 더한다; Playwright 결과는 바뀌지 않는다. 기준선(REC §2): 질문 3–5(새 계정 4), 공유 5–7(직접 5·가이드 7), 열 때 컨트롤 ≥10(A1·A4). 단언은 비공개·동작(위 1·2의 "단언")뿐이고 수치는 단언하지 않는다. 스크립트가 최소 경로로 끝까지 가는 것 자체가 "그 행동 수로 된다"의 증명이다(예: 세션 단계가 남아 있으면 `Ask privately`가 막혀 시험이 실패). **에이전트 재걷기**(역할 카드 에이전트, 새 사안)는 사용자 결정 S9로 이 엔트리의 완료 조건이 아니며, 14.10 준비 때 가짜 모델의 새 스택에서(또는 데이터 처리 승인 뒤 실제 모델로) 같은 표로 선택 실행한다(deferred-work에 적음).

**verify 문장 제안(사용자 결정 S9 — tickets.toml은 오케스트레이터가 고친다).** 지금 verify의 첫머리 "에이전트 재걷기(역할 카드 에이전트가 새 사안에서 같은 작업을 수행)로 … 보고되고(보고만, 차단 아님)"를 다음으로 바꾸는 것을 제안한다(나머지 조건은 그대로): "커밋된 e2e(`private-panel-usability.spec.ts`, 가짜 모델, 1280×900)가 질문 하나를 보내기까지의 행동 수(목표 3 이하), 통찰 하나를 공유하기까지의 행동 수(목표 3 이하), 패널을 열었을 때 보이는 컨트롤 수(새 구성원·돌아온 구성원, 목표 6 이하)를 경험 보고서에 쓰고(보고만, 차단 아님), 패널이 외부 모델 제공자(OpenAI) 전송 문장을 질문 시점에 보이며(영어·한국어 카탈로그), 공유 경로가 하나이고, 라이브 갱신이 열린 패널과 입력 중인 질문을 지우지 않고, 무관한 쓰기 뒤의 첫 공유가 '미리보기가 바뀌었다'로 실패하지 않으며, 비공개 경계(다른 구성원의 질문·답·통찰, `Only me` 제목)가 페이지 소스·접근성 트리·제목·응답에서 보이지 않음이 단위 테스트와 PG·Turso compose e2e(기존 비공개 경계·공유 스펙 포함)와 경험 게이트로 확인된다. 역할 카드 에이전트 재걷기는 14.10 준비 때의 선택 단계다."

**e2e 이전(같은 강도).** `support.ts`: `openSession`("always"면 `More private tools`를 펼치고 누름; "if-shown"은 세션이 있으면 아무것도 안 함 — 이제 묻기가 세션을 열므로 `askButton` 활성 단언 그대로), `facilitationMode`를 쓰기 전 고급 접기를 펼치는 plan-only `chooseFacilitationMode(page, value)`(접기 펼침은 support에만), `shareQaWith`는 `Share Q&A 1` → 미리보기 → 수신자 → `Share`, plan-only `shareItem(page, label)`·`alsoShare(preview, label)`. 스펙: 선택 상자 + `Review sharing` 묶음은 "첫 항목의 `Share …` → 미리보기 `Also share`에서 나머지 체크"로(`sharing.spec.ts`, `kf2-demo`, `client-relay-settings:601-606`, `facilitation-mode:265-266`, `ai-stale:130-131`), 패널 선택 상자의 `disabled`·개수 단언은 미리보기 `Also share` 목록의 같은 항목 단언으로(`ai-stale:68-107`, `invariant-impact:151-188`, `objection:160-166`, `breadth-depth:54,154`), `Review sharing` 포커스 복귀(`sharing.spec.ts:163`)는 연 `Share …` 버튼으로, `assistance-panel.spec.ts:24`(`privateScope` 문장)·`:171`(선택 상자 단언)·`:343`(1280px 쌓임 → 내비 접힘·옆), 모드 상자 스펙은 `chooseFacilitationMode`로. 각 파일의 바뀐 줄 목록을 Notes 표로.

**문서.** README: 수치 82 → 83 files, 251 → 253 tests(:1244, 실제 `--list` 값에서 다시 계산), `existing` 81 → 82 baseline(:1328), 새 스펙 설명(:1311 뒤), :1254(`assistance-panel` 설명의 1280px·직접 공유 문장), "Selective sharing"(:1505-1530: 한 길, 같은 자리 미리보기, `Also share`, 자료는 본문 열 머리), "AI session configuration and e2e"(:739–: 첫 질문이 세션을 엶, 고급 모드, 제공자 문장). CONVENTIONS :362-369(패널은 내비를 먼저 접고 옆, 미리보기는 연 항목 자리 — 자료만 본문 열 머리, 한 길), Experience gate :159-168에 `task-` 보고 한 문장. `docs/demo-presentation.md:35,50,51`(`Review sharing` → `Share insight 1`). `deferred-work.md` 새 절 "Deferred from: epic-experience-conformance 24 private panel usability": AD-10 조정 기록(14.5), 제공자 이름 리터럴(13.4·AD-11), 에이전트 재걷기 선택 실행(14.10 준비), `internal-use-1/session-guide.md:35-36`의 라벨은 기록이라 고치지 않고 14.10의 새 안내가 쓴다, 1152px 미만 쌓임 순서, 브레드스·문구 제안의 제공자 문장(엔트리 22 파일 — 이 엔트리는 질문·요약만).

**규모.** `oversized` — 네 배치, web 약 600–900줄(+시험 약 400줄), CSS 약 40줄, e2e 새 스펙 약 250줄 + helper 약 80줄 + 이전 10여 파일 약 150줄, 보고서 약 60줄, 문서. 계획 본문도 1600 토큰을 넘는다(12.9·12.23과 같은 이유: 결정 아홉, 이전 목록).

## Verification

메인 검증자가 배치 끝마다 실행한다. A8 preflight(`RUST_LOG`·`RUST_BACKTRACE`·`RUSTFLAGS`·`CARGO_TARGET_DIR`·`IDEAPOT_*`, `/mnt/build` 여유, 로그 디렉터리)를 Notes에 적는다. `CARGO_TARGET_DIR`는 상속(지금 `/mnt/build/cargo-magicpot`), cargo는 `env -u RUST_LOG`로 한 번에 하나. 로그는 `LOG_DIR=/tmp/ideapot-24-<stage>`. 파이프에는 `set -o pipefail`, 원래 명령의 종료 코드를 적는다.

**Commands:**
- 찾기(시작·끝): `rg -n 'Msg::(AskBlockedNoSession|ReviewSharing|PreviewFromSelection)' crates/web/src`(끝: 0); `rg -n 'review-sharing|select-(qa|insight|summary)-' crates/web/src --glob '!*tests*'`(끝: 패널 0); `rg -n 'Review sharing|for sharing' e2e/*.spec.ts e2e/support.ts`(끝: 미리보기 `Also share` 안뿐); `rg -n 'ChangeKind::' crates/web/src/sharing_preview.rs`.
- K1: `env -u RUST_LOG cargo fmt --check`; `env -u RUST_LOG cargo test -p ideapot-web --features server --lib -- controls a11y_shell_keyflow workspace_nav context_header` — 통과.
- K2: `cargo fmt --check`; `env -u RUST_LOG cargo test -p ideapot-web --features server --lib -- private_facilitator assistant_forms breadth_depth permission_panel i18n locale_ssr wording_suggestions` — 통과.
- K3: `cargo fmt --check`; `env -u RUST_LOG cargo test -p ideapot-web --features server --lib -- sharing_preview sharing private_facilitator materials topic_frame locale_ssr` — 통과; `env -u RUST_LOG cargo test -p ideapot-web --features server --lib` — 통과(수치를 Notes에); `env -u RUST_LOG cargo clippy -p ideapot-web --features web --target wasm32-unknown-unknown -- -D warnings` — 경고 0; `env -u RUST_LOG cargo xtask experience-check`(`0 violations in N scoped items`, N을 Notes에)·`cargo xtask experience-check --self-test`.
- K4 정적: `npm --prefix e2e run check:helpers` 와 `check:helpers:self-test` — `0 violations in 83 spec files`; `npm --prefix e2e run report:self-test` — `self-test ok`; 등록: `rg -c '"private-panel-usability.spec.ts"' e2e/playwright.config.ts` = 1, README에 스펙 이름; 12.2의 dummy env `--list` — `Total: 253 tests in 83 files`, 새 두 이름이 목록에 있고 그 밖 목록 diff 0; 바꾼 스펙 `tsc` — 오류 0.
- K4 narrow(**PG와 Turso 둘 다**, 스펙 하나씩 — 인자 하나 = 그 파일 전체, 공백으로 여럿을 주면 전체 suite가 돈다; 전체 게이트보다 먼저): `/tmp/ideapot-e2e-narrow.sh pg "private-panel-usability.spec"`, `/tmp/ideapot-e2e-narrow.sh turso "private-panel-usability.spec"`, 같은 방식으로 `assistance-panel.spec`, `sharing.spec`(세 번째 인자 `with-sharing`), `ai-stale.spec`, `facilitation-mode.spec`, `epic-facilitation-depth.spec`, `answer-reuse.spec`, `breadth-depth.spec`, `client-relay-settings.spec`, `invariant-impact.spec`, `kf2-demo.spec`, `objection.spec`, `objection-ai.spec`, `access-boundary.spec`, `live-updates.spec`, `materials-screen.spec`(자료 공유 자리), `experience-gate.spec`(이름 있는 컴포넌트 화면), `work-mode.spec`, `wording-clarification.spec`, `expert-request.spec` — 각각 로그 `exit=0`. 새 스펙의 보고서 `e2e/test-results/experience-report.md`에 "Task action counts" 절이 있음을 Notes에 붙인다.
- 전체 게이트: `LOG_DIR=/tmp/ideapot-24-gates STAGES="fmt clippy workspace_test pg_ignored conformance xtask_verify wasm_build wasm_clippy license" /tmp/ideapot-32-gates.sh` — `summary.tsv` 모든 단계 0; 추가로 `env -u RUST_LOG cargo clippy --workspace --all-targets --features ideapot-adapters/pg,ideapot-adapters/turso -- -D warnings`, `cargo xtask experience-check`와 `--self-test` — 통과; 그다음 `LOG_DIR=/tmp/ideapot-24-e2e STAGES="e2e_pg e2e_turso" /tmp/ideapot-32-gates.sh` — 스택마다 `253 passed`.
- 전체 e2e 뒤: 한 번만 난 15초 시간 초과(`expect` 기본 15_000ms, `playwright.config.ts`)는 같은 백엔드에서 그 스펙을 narrow로 이름 실행해 분류한다(통과 = 부하 아티팩트, 실패 = 결함) — 분류와 로그를 Notes에.
- 끝: `test ! -e target`; `git diff --name-only <baseline_revision>`와 새 추적 안 된 파일이 Tasks의 소유 목록과 이 계획 파일뿐(계획 작성 때 이미 있던 사용자 변경 `docs/devcontainer-host-browser.md`는 이 엔트리의 것이 아니며 건드리지 않는다); `git diff --name-only <baseline_revision> -- crates/{domain,application,adapters,wire,server,kernel} migrations` 빈 출력; golden `.hex` 변경 0.
- 가드 제거(하나씩 바꾸고 실패 관찰 뒤 복원, 실패한 시험을 Notes에): **G1** 수정자 접기 규칙 제거 → G1 시험 + 새 스펙 1(1280px 옆 단언) 실패; **G2** `max-height: 100vh` 복원 → G2 시험 실패; **G3** 질문 폼을 대화 뒤로 → G3·G3b 실패; **G4** 세션 없음 막힘 복원 → G4 + 새 스펙 1 실패; **G5** 제공자 문장 제거 → G5 + 새 스펙 1 실패; **G6** `ask_failure`를 늘 `AskNotAnswered`로 → G6 실패; **G7** 패널에 `Review sharing` 복원 → G7 + 새 스펙 1 실패; **G8** `PREVIEW_WAKE_KINDS`를 옛 넷으로 → G8 + 새 스펙 2(첫 `Share` 실패) 실패; **G9** 열림 플래그를 라이브 갱신에서 닫는 효과를 심음(시험용 변경) → 새 스펙 2 실패; **G10** 고급 접기 제거 → G10 실패.

**Manual checks:**
- PG compose 앱에서 1280×900·1440×900·390×844로 패널을 열어 내비 접힘·옆 배치·쌓임과 미리보기 자리를 보고, 한국어(`ip_locale=ko`)로 제공자 문장과 실패 문장 한 번을 본다. 결과를 Notes에.

## STOP 항목

**계획 단계: 닫힘(사용자 결정 2026-11-22, Plan Change Log).** S1–S9의 내용은 intent-contract "사용자 결정".

**빌드 중 발견하면 멈추고 보고(괄호 안이 기본값):**

- **B1 — 경계 밖 변경이 필요해진다**(`application`·`wire`·`server`·`adapters`·`domain`, `#[server]` 서명, `MessageCodeWire`). 기본: 멈춤.
- **B2 — 미리보기 다시 읽기가 과하다**(기존 스펙이 미리보기 POST 수를 단언해 깨짐, 읽기 폭주, `Share`가 오래 막힘). 기본: 멈춤, 증거(스펙·POST 수)와 함께.
- **B3 — "e2e 이전" 밖의 스펙이 지운 컨트롤·옛 문장을 단언한다.** (a) 같은 강도로 새 경로 단언으로 바꾸고 목록을 Notes에 — 기본; (b) 단언의 뜻이 옛 동작을 요구하면 멈춤.
- **B4 — 카탈로그 표 밖의 새 문장이 필요하다.** 기본: 멈춤; 승인 뒤 다음 빈 index(2111부터).
- **B5 — 내비 접힘이 workspace-nav 규칙(포커스 복귀, 영역 이동 뒤 닫힘, 경험 바닥 F5)과 충돌한다.** 기본: 멈춤.
- **B6 — 360px 패널 안의 미리보기가 경험 바닥(44px, F5 겹침·잘림, 대비)을 못 지킨다.** 기본: 멈춤(미리보기 자리를 사용자와 다시 정함).
- **B7 — 세션 열고 묻기가 결과 불명 처리(같은 command 재전송, `FormUnconfirmedEdited`)와 충돌한다.** 기본: 멈춤.
- **B8 — 등록·수치 불일치**(`--list`에 새 스펙 이름 없음, 253/83이 아님). 기본: 고치고 다시 확인, 원인을 Notes에.

**위험.** (1) 이전 대상 e2e가 넓다(10여 파일 + helper) — 단언 약화 위험; 이전 목록과 같은 강도 원칙, 파일별 줄 목록. (2) 미리보기 다시 읽기 증가(실사용 다수 작성자 사안) — B2. (3) 1280–1391px에서 패널을 열면 내비가 사라진다 — DESIGN이 정한 순서지만 사용자에게 새 동작; README·CONVENTIONS에 적음. (4) 제공자 리터럴은 제공자가 바뀌면 틀린다 — deferred-work와 13.4. (5) "No question was used"는 14.5가 구성원 질문 차감을 바꾸면 틀린다 — S7 조정 기록. (6) 14.1이 같은 파일(`assistant_forms.rs`·`private_facilitator.rs`)을 곧 건드린다 — 이 엔트리가 먼저(`14.1 after = [..., "12.24"]`), 질문 폼 상태 줄 자리를 남김. (7) 행동 수는 스크립트의 최소 경로라 사람의 망설임·오독은 재지 못한다(SM-C1은 14.10·16).

**의존 이름(모두 확인(HEAD) `b6f1953`; plan-only는 표시).**
- 12.9/12.22: `private_facilitator::{AssistantState :109, use_assistant_state :129, PanelToggle :261, PrivateFacilitator :287, SessionBlock :407, SelectionBox :479, ShareButton :507, QaTurn :540, InsightList :590, SummaryList :638}`, `assistant_forms::{AskSpec :145, AskFormView, AskForm}`, `sharing_preview::{SharingState :53, share_ready :117, focus_return_ids :140, failure_message :195, use_sharing_state :209, settle_share :369, SharingPreview :765, PreviewBody :782, PreviewReady :891, SharingSection :1065}`, `breadth_depth::BreadthDepthChecks :405`, `wording_suggestions::clarification_failure :32`.
- 12.5/12.6: `app_shell::ShellFrame :89`, `workspace_nav::{NavToggle :314, NavControl}`, `context_header::TopicContext :57`, `routes::{TopicFrame :1625, FrameTopic :1682}`.
- 12.3/12.19/12.23: `i18n.rs` `example_index :7147`(마지막 2102 :9275), `EXAMPLES :3769`, `same_in_both :9286`, `examples_cover_every_variant_exactly_once :9335`, `assistance_english_equals_the_contract_sentences :10461`; `machine_text::{REQUEST_CONFLICT :947, BUDGET_EXHAUSTED :949, REQUEST_DENIED :951, AI_UNAVAILABLE :953}`.
- 12.12: `e2e/experience-report.mjs`(`renderReport`, `ExperienceReporter`, `selfTest`), `NAMED_COMPONENT_SCREENS :444`.
- plan-only: `.app-frame--assistant-open`, `PreviewPlace`, `PREVIEW_WAKE_KINDS`, `ask_failure`, `Msg::{AskProviderNotice, SummaryProviderNotice, AskFailConflict, AskFailDenied, AskFailUnavailable, AskOptions, ModeGeneral, ModeHelp, MoreTools, PreviewAlsoShare, PreviewUpdating}`, `#ask-ai-options`, `#ask-ai-provider`, `#private-tools`, `e2e/private-panel-usability.spec.ts`, support `countedActions`·`visibleControls`·`chooseFacilitationMode`·`shareItem`·`alsoShare`, attachment `task-…`.
