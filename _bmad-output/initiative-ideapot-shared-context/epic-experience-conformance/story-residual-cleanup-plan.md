---
title: '잔여 정리: 이전 세대 토큰 제거와 서버 문장의 표면 코드 제거'
type: 'refactor'
ticket: '19'
created: '2026-11-15'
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
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/DESIGN.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/deferred-work.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-experience-conformance/story-experience-tracer-plan.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-experience-conformance/story-app-shell-plan.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-experience-conformance/story-impact-review-plan.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-experience-conformance/story-client-relay-settings-plan.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-experience-conformance/story-view-mode-plan.md'
warnings: ['oversized']
deferred: []
---

표기: **"확인(HEAD)"**는 커밋 `0d7b218`(12.16·12.20·12.17·12.18·12.10 완료)의 `git show HEAD:`·`git grep HEAD`로 확인한 이름과 줄이다. 아래 Code Map·의존 이름이 현재 좌표이며, 동결된 `<intent-contract>` 안의 이전 줄 인용은 설계 기록으로 보존한다(현재 좌표는 Code Map 참고). **"plan-only"**는 이 엔트리가 새로 만들 이름뿐이다. 줄 번호는 길잡이일 뿐이고 **찾을 때는 이름으로 찾는다**. 선행 순서 16 → 20 → 17 → 18 → 10 → **19** → 12는 충족됐다. 시작 HEAD가 바뀌면 이름을 다시 대조하고 차이를 Plan Change Log에 적는다.

<intent-contract>

## Intent

**Problem:** 표면 엔트리가 모두 끝나도 세 가지가 남는다. 첫째, `style/tailwind.css`에는 이전 세대 토큰이 남아 있다: `@theme` :18–92(`--color-*`, `--font-*`, `--spacing-*`, `--radius-*`), `.dark` :119–154, 전역 `*:focus-visible` 2px :159–165, `html`이 이전 토큰을 읽는 규칙 :95–99, 활판·epistemic 컴포넌트 :177–293. 둘째, `cargo xtask experience-check`는 `SCOPE`에 이름이 오른 모듈만 검사한다(`xtask/src/experience.rs:67–334`). 그래서 범위 밖 제품 코드가 이전 세대 클래스와 영어 문장을 그대로 그린다. `official.rs`의 공식 보기(`(S-08)` 두 곳, 원시 버튼, `block underline` — 12.7 deferred (b)·12.16 남김 (d)에서 소유자가 없음), `reconsideration.rs`의 문장 함수(범위 안 `agreement.rs`가 부름), 범위 밖 파일의 서버 문장·토큰 상수(12.15 (g)·12.22 (b))가 그 예다. 셋째, `application`이 만드는 attention 링크 문장과 영향 문장에 표면 코드가 있다(`Review the impact (S-09)`, `Open the draft (S-10)`, `Open the client statement (S-11)` …, `items.rs:86·1105·1340·1395·1420·1487`, `items/artifacts.rs:253·310·354`). 이 셋은 epic 완료 기준 3("스타일시트에 DESIGN 토큰만, 화면과 접근성 이름에 표면 코드 없음")에 어긋난다.

**Approach:** (1) 스타일시트에서 이전 세대 토큰·규칙을 걷어 `--ds-*`만 남긴다. `html` 기본 규칙은 `--ds-*`를 읽게 바꾸고, 새 규칙 C6이 이 상태를 지킨다. (2) 정적 검사 범위를 "`crates/web/src`의 모듈 트리 전체 − 닫힌 보존 목록"으로 뒤집는다. 사람에게 보이지 않는 리터럴은 한 모듈(`machine_text.rs`)로 모으거나 규칙으로 분류한다. 그렇게 해서 드러나는 잔여 화면 코드(`official.rs`, `reconsideration.rs` 문장 함수, 남은 이전 세대 조각)를 카탈로그(영어·한국어)·DESIGN 클래스·공용 컨트롤로 옮긴다. (3) `application`의 사용자 문장에서 괄호 속 표면 코드를 지우고, 그 문장을 단언하는 시험만 고친다. 새 규칙 T5가 서버 쪽 크레이트의 표면 코드를 막는다. e2e는 화면·접근성 이름·제목·서버 문장에 표면 코드가 없음과 내려받는 스타일시트에 이전 세대 이름이 없음을 단언한다.

## Boundaries & Constraints

**Always:**

- **스타일시트에는 DESIGN 토큰만 둔다(E4, 완료 기준 3).** `style/tailwind.css`가 선언하는 사용자 정의 속성은 `@design-tokens` 블록의 `--ds-*`뿐이다. 파일 어디서든 `var(--…)`는 선언된 `--ds-*`만 읽는다. `@theme` 블록은 없다. `@design-components` 블록 밖의 규칙은 요소·전체 선택자(`html`, `body`, 줄임 모션의 `*`)뿐이다. `@import "tailwindcss"`와 `@source`는 남긴다(USER-DECISION 5). a11y CSS 바닥(`xtask/src/main.rs:913` `assert_a11y_css_floor` — 줄임 모션 있음, `prefers-color-scheme` 없음, DESIGN 포커스 규칙, `.skip-link`)은 그대로 통과해야 한다.
- **정적 검사는 제품 모듈 전체를 본다.** `crates/web/src/lib.rs`에서 시작해 `mod` 선언을 따라가는 모든 모듈이 검사 대상이다. `#[cfg(test)]`·`#[cfg(all(test, …))]` 모듈은 들어가지 않는다. 예외는 이름으로 적힌 것만이다: 보존 목록 `PRESERVED_LEGACY`(deferred 12.5 :457의 이전 세대 `components/` 트리와 `routes.rs`의 `ChromeModal`), 카탈로그 두 파일(T4만), `machine_text.rs`(T4만). 규칙 예외는 두 가지다: 서버 전용 항목(`#[server]`·`#[cfg(feature = "server")]`)은 T4만 받고, `document::eval` 인자 리터럴은 T3를 받지 않는다. 보존 목록의 항목이 사라지면 `LEGACY`로 보고하고, 이 목록에 새 이름을 더하지 않는다(D32 이전 세대 파일만).
- **`machine_text.rs`는 사람에게 보이지 않는 리터럴만 담는다.** 서버 거절·서버 문장의 비교용 사본, 서버 문장이 부르는 필드 이름, wire 토큰, 프로토콜 토큰, DOM 선택자 리터럴이 여기에 들어간다. 이 모듈의 항목은 `rsx!` 안에서 쓰지 않고(M1), `use`로 들여오지 않으며 늘 `crate::machine_text::X`로 부른다(M2). 비교의 의미(무엇을 거절로 읽는가)는 바꾸지 않는다. 문자열 비교를 코드 전달로 바꾸는 일은 epic-locale-completion의 몫이다.
- **서버 문장의 표면 코드(E6).** `application`이 만드는 문장에서 괄호 속 `(S-xx)`만 지우고 다른 단어는 그대로 둔다(USER-DECISION 7). 링크 앵커·`screen`·항목 키·순서·개수·읽음 규칙은 바이트까지 그대로다. 서버 문장은 영어로 남는다(코드 전달은 epic-locale-completion). T5는 `crates/{application,domain,server,adapters,wire,kernel}/src`의 비시험 문자열 리터럴에서 표면 코드를 막는다(`application/src/testkit/`은 시험 지원이라 제외). 문서 주석은 대상이 아니다.
- **잔여 화면도 표면 엔트리와 같은 기준으로 옮긴다.** 공식 보기(`OfficialContent`·`OfficialRecords`·`open_points`·`Standing` 문장·과거 기록 줄)와 `reconsideration.rs` 문장 함수는 카탈로그(영어·한국어, `// <12.19>` 묶음)·DESIGN 클래스·`ActionControl`·`InAppLink`/`link-control`을 쓴다. id(`official-*`, `data-component="official-content"`, `data-point-kind`)와 영어 문장은 그대로 둔다. 예외는 표면 코드가 든 세 문장이다(USER-DECISION 11). 읽기는 지금처럼 그 컴포넌트가 가진다(`use_minimum(OFFICIAL_KINDS)` live update 그대로, USER-DECISION 10). 다시 읽기·재시도 버튼은 12.10의 `stays_in_simple: true`를 단다(읽기 컨트롤).
- **보호(AD-8).** 새 DOM id·기록 UUID는 없다. 공식 보기의 열린 점 링크 `#claim-{uuid}`는 12.9 남김 (h)의 작업 공간 기록으로 지금 그대로다. 접근 거절 화면·문장은 바뀌지 않는다. `onlyIds` 허용 목록도 바꾸지 않는다.
- **e2e 규약.** 영어 고정이고 `support.ts` helper로만 이동·스캔한다. 시간 대기는 없다(상한이 있는 `expect`만). 기존 단언은 약해지지 않는다. 서버 문장이 바뀐 곳만 정확한 새 문장으로 바꾸고, 같은 자리에 표면 코드 스캔을 **더한다**.
- **배치 순서.** C1 → C2 → C3 → C4 → C5. 각 배치 끝의 명령이 통과해야 다음으로 간다. 시작 전에 12.16·12.20·12.17·12.18·12.10이 커밋돼 있어야 하고, STOP S1·S2에 사용자 답이 있어야 한다.

**Never:** 도메인 규칙·이벤트·ledger·권한 판정·application 서비스 동작·wire 모양·서버 함수 시그니처 변경. 문장 텍스트 외의 application 변경, `domain` 변경(STOP S2 (a)의 거절 문장 한 줄은 예외), `adapters`·`wire`·`server` 제품 코드 변경. 이전 세대 파일 삭제(D32: `components/*`, `legacy_shell_tests.rs`, `ChromeModal`, `load_artifact`는 남긴다). 보존 목록에 제품 모듈 넣기. 규칙 수준(`Checks`)을 모듈별로 낮추기(`machine_text.rs`와 카탈로그를 빼면 모두 `Both`). `#[allow]` 추가. `serde_json::Value`. 다크 모드 되살리기. `--ds-*` 이름 바꾸기(USER-DECISION 6). `@import "tailwindcss"` 제거. 문자열 비교를 코드 판정으로 바꾸기. 서버 문장을 카탈로그로 옮기기·번역하기. `WorkbenchForms` 저장소 정리(12.21 (f), USER-DECISION 12). e2e 단언 약화(범위 넓히기, 정확 문장을 부분 일치로 바꾸기, 시험 삭제). 시간 대기. `e2e/check-helpers.mjs`, a11y 게이트 함수, `.github/workflows`, `reportDefaultViewBudget` 변경(엔트리 12).

## I/O & Edge-Case Matrix

| 상황 | 입력 / 상태 | 결과 | 오류 처리 |
|---|---|---|---|
| 스타일시트 | `style/tailwind.css` 정리 뒤 | `@theme`, `.dark`, `*:focus-visible`/`*:focus:not(:focus-visible)`, `.text-display`…`.text-mono`, `.epistemic-badge*`, `.comment-anchor-highlight`가 없다. `html`은 `--ds-type-body-family`, `--ds-color-surface`, `--ds-color-ink-primary`를 읽는다. 줄임 모션 블록·토큰 블록·컴포넌트 블록은 그대로다 | C6 위반이 있으면 `experience-check`가 `style/tailwind.css:<줄> C6 …`로 실패한다 |
| 내려받는 스타일시트 | 페이지의 `link[rel=stylesheet]`를 GET | `--ds-color-primary:`가 있다. `--color-surface-page`, `--color-ink-soft`, `--color-rule`, `--color-focus-ring`, `--font-document`, `.dark`, `.epistemic-badge`, `.text-doc-body`는 없다. `html`의 계산값은 배경 `rgb(246, 248, 247)`, 글자 `rgb(23, 35, 33)`, 글꼴 첫 이름 `system-ui`이다 | — |
| 범위 뒤집기 | `cargo xtask experience-check` | lib.rs 모듈 트리의 비시험 모듈 전부를 `Both`로 검사한다(`i18n/en.rs`·`ko.rs`·`machine_text.rs`는 T4만). 결과 `0 violations in N scoped items`이고 N을 Notes에 적는다 | 남은 제품 문구·이전 클래스가 있으면 `<path>:<줄> C1/T1/T2/T3` |
| 시험 모듈 | `#[cfg(test)] mod tests;`가 가리키는 파일, `test_support.rs`, `*_tests.rs` | 검사하지 않는다 | — |
| 보존 이전 세대 | `components/**`, `routes.rs` `ChromeModal`(+`impl`) | 검사하지 않는다 | 목록의 경로·항목이 없으면 `LEGACY`(줄 1) |
| 서버 전용 항목 | `#[server]` fn, `#[cfg(feature = "server")]` 항목·문 블록(`ServerFnError::new("session unavailable")` 등) | T4만 본다 | `"… (S-09)"`면 T4 |
| 스크립트 | `document::eval("…")`·`eval(&format!("…"))` 인자 리터럴(`section_scroll.rs`, `client_ready.rs`, 12.10 `remember_work_mode`) | T3를 받지 않고 T4는 받는다 | — |
| 보이지 않는 리터럴 | `"not found"`, `"Readable evidence"`, `"Holder"`, `"[hidden]"`, `"POST"` | `machine_text.rs`의 상수로 옮기고, 호출은 `crate::machine_text::X`로 한다 | `rsx!` 안에서 `machine_text`가 나오면 M1, `use …machine_text…`면 M2 |
| 공식 보기 — 현재 | 공식 버전 1, 재논의 없음 | `#official-current-heading` `Official version 1 (current)`. 링크 `Open decision and consensus`(`(S-08)` 없음, `link-control`). `Reload official content`는 `ActionControl` 보조. 모든 클래스는 DESIGN이고, 영역은 경험 바닥을 통과한다 | — |
| 공식 보기 — 상태 줄 | 재논의 중 / 현재 아님 / 새 합의 / 변경 불필요 / 다른 문구 논의 중 | 지금과 같은 영어 문장(`#official-reconsideration`·`-not-current`·`-new-agreement`·`-no-change`)을 카탈로그에서 가져온다. `#official-wording-fact`는 `Decision wording v2 is being discussed in the Decision area. The official content is still decision wording v1.`이다 | — |
| 공식 보기 — 없음 | 공식 내용 없음 | `No official content yet` + `Officialization requires decision consent in the Decision area. Switching views does not publish or commit content.` | — |
| 공식 보기 — 열린 점 | 검토 중·미해결 이의, 조건부 주장, 다툼 관계 | 지금과 같은 영어(`Objection by {h} to “{body}” — under review` …)를 카탈로그에서 가져온다. 주장 상태 값(`Conditional assumption`)은 서버 값 그대로다. 링크 `Open in exploration view`도 그대로다 | — |
| 공식 보기 — 실패 | 읽기 `"not found"` / 다른 실패 / 읽는 중 | `Topic unavailable`(alert) / `Official content could not be loaded.` + `Retry official content`(`ActionControl` 보조, `stays_in_simple`) / `Loading official content…`(status) — 문장 그대로, 출처만 카탈로그로 바뀐다 | 판정은 `crate::machine_text::NOT_FOUND`로 한다(지금 의미) |
| 이해·결정의 공식 줄 | `agreement.rs` `decision-official-not-current`·`closed_line` | 같은 영어를 카탈로그에서 가져온다(`reconsideration.rs`의 문장 함수는 `t`를 받는다) | — |
| attention 링크 | 영향·참여 이의·고객 진술·응답·답·초안·전달 기록·전달 항목 | `Review the impact`, `Open the participation objection`, `Open the client statement`, `Open the client response`, `Open the client's answer`, `Open the draft`, `Record the delivery`, `Open the delivery record`. 앵커·`screen`·순서·href 그대로 | — |
| 조건부 수락 영향 | 고객이 조건부 수락 | `… The client's conditions are in the client relay.` | — |
| 고객 진술 인용 거절 | 사안에 없는 진술 인용(STOP S2 (a)) | `Choose client statements recorded in this topic's client relay.`가 `Client statements` 필드 오류로 이어진다(`SERVER_FIELD_ERRORS`) | (b)면 문장 그대로 두고 T5 범위에서 `domain/src`를 뺀다 |
| 같은 이름 링크 | 서버 `Review the impact`와 web `Msg::ReviewImpact`가 한 화면에 있음 | 각 링크는 항목(`itemByKey`)·영역 범위로 찾는다(지금 그대로) | 페이지 범위 locator가 두 개를 만나면 STOP B2 |
| 한국어 | `ip_locale=ko`(SSR) | 공식 보기·재논의 줄이 한국어로 나온다. 서버 attention 문장은 영어지만 표면 코드가 없다 | — |
| 화면 스캔 | 홈·다섯 영역·영향·산출물·전달·고객 중계·설정·열린 보조 패널·로그인·없는 경로 | `page.content()`, `body.ariaSnapshot()`, `page.title()`에 `S-01`…`S-12`(단어 경계)가 없다. 그 사안 밖의 UUID도 없다 | 수화 데이터 때문에 거짓 일치가 나면 STOP B3 |
| 서버 쪽 리터럴 | `crates/application/src/services/**` 등 비시험 문자열 | T5 0 | `"Open the draft (S-10)"`이 남으면 `…:<줄> T5` |

</intent-contract>

## Code Map

- `style/tailwind.css`(확인(HEAD) 2469줄): 머리 주석 :1–11(@theme 설명 → DESIGN 토큰 설명으로 다시 씀), `@import` :13·`@source` :16 그대로, `@theme` :18–92 삭제, `@layer base` :94–175 → `html`(:95–99)을 `--ds-*`로, `body` :101–104 그대로, `.dark` :106–154 삭제, 포커스 :156–165 삭제, 줄임 모션 :167–174 그대로; `@layer components` :177–293(활판·epistemic·하이라이트·`.dark` 배지) 삭제; DESIGN 주석 :295–303의 "@theme와 이름 충돌" 문장 고침; `@design-tokens` :305–350, `@design-components` :355–2469 그대로(12.16–12.10이 더한 클래스 포함). `controls.rs:1192·1230`의 `include_str!` 시험은 그대로 통과한다.
- `xtask/src/experience.rs`(확인(HEAD) 2528줄; 12.18 N1·N2·`EXPERIENCE_PATH` :39, 12.10 `work_mode.rs` 범위 :423–427 포함). 모듈 doc :1–28, `Checks` :51–67(`Classes` 삭제(`Text`는 HEAD에 없음), `Both`·`SurfaceCodes`만 남김), `ScopeEntry`·`SCOPE` :69–428 삭제, 대신 plan-only `WEB_ROOT = "crates/web/src/lib.rs"`, `PRESERVED_LEGACY: &[LegacyEntry { path, items: Option<&[&str]> }]`(`crates/web/src/components` 디렉터리, `crates/web/src/routes.rs` `Some(&["ChromeModal"])`), `CATALOG_FILES`(`i18n/en.rs`, `i18n/ko.rs`), `MACHINE_TEXT = "crates/web/src/machine_text.rs"`, `SERVER_SENTENCE_ROOTS`(application/src − `testkit`, domain/src, server/src, adapters/src, wire/src, kernel/src). `Config` :594–603(`scope` → `web_root`, `preserved`, `server_roots`), `check_workspace_at` :620–653(모듈 트리 걷기 — Design Notes "범위"), `check_stylesheet` :774–863(+C6), `check_source` :970–1025(항목 이름 목록은 보존 항목에만 씀; 서버 전용 항목·`eval` 인자·M1·M2), `Walker::walk` :1149–1202, `surface_code` :1073(T5가 다시 씀), self-test 고정물 :1858–2097·`planted_style` :2099·`workspace_self_test` :2139–2214·`self_test` :2253–2490(규칙 목록에 C6·T5·M1·M2, `LEGACY` 별도 확인). 12.18 N1("SCOPE 모듈의 `data-component` 리터럴")은 "검사하는 제품 모듈"로 읽게 고친다.
- 새 `crates/web/src/machine_text.rs`(plan-only): 사람에게 보이지 않는 리터럴의 유일한 자리. 옮겨 올 것(확인(HEAD)): `command.rs:31` `NOT_FOUND`; `workbench.rs` :355–432(검증 상태·형식·필드 이름·입장·표명·결과·원인·차단 토큰·공식화 거절 문장·관계·해결·이의 상태), :818–838(채널·대상·추출 표지 — `ACCEPT_*`는 소문자라 남겨도 됨), `SERVER_FIELD_ERRORS` 표(:956–1601; S2 사본 :1061), `workbench.rs:759·777` `image_interpretation`/`offline_blocks`의 표지(`"[region: "`, `"[quote]"`, `"[interpretation]"`, `"[missing record]"`); `routes.rs:826–828` `PROPOSALS_OUT_OF_DATE`·`PROPOSALS_GONE`·`STATE_CONFLICT`; `expert_request.rs:27·30·32` `INELIGIBLE_RECIPIENT`·`NO_LONGER_OPEN`·`NO_ANSWER_TO_WITHDRAW`; `wording_clarification.rs:16–21` `REQUEST_CONFLICT`·`BUDGET_EXHAUSTED`·`REQUEST_DENIED`·`AI_UNAVAILABLE`·`NOT_RELATED`·`NO_WORDING`; `attention.rs:361` `UNAUTHENTICATED_MESSAGE`(`NOT_FOUND_MESSAGE`는 HEAD에 없음); `concept.rs:368–371` `TERM`·`MEANING`·`REASON`·`SOURCES`(+ 같은 성격의 관계 이름); `sharing.rs`·`sharing_policy.rs`·`live_updates.rs`·`upload.rs`·`section_scroll.rs:42`(`"[hidden]"`; 스크립트 속 선택자는 eval 규칙으로 분류)의 비교·토큰 리터럴. 12.16·12.17·12.18이 "서버 함수·토큰·주소만" 남긴 `impact.rs`·`execution.rs`·`scope_objection.rs`·`reconsideration.rs`·`artifacts.rs`·`artifacts/handoff*.rs`·`client_relay.rs`·`sharing_policy.rs`는 C3 첫 실행의 보고로 분류한다. `lib.rs`에 `pub(crate) mod machine_text;`를 둔다.
- `crates/web/src/official.rs`(확인(HEAD) 1061줄; `ReconsiderationRecords` import :4, `client_relay_area::client_review_status` 호출 :239): `open_points` :97–153(문장 → `Msg` 인자형, `kind` 토큰 그대로), `OfficialContent` :162–218(`section` 클래스, 원시 버튼 :209·:213 → `ActionControl` 보조 + `stays_in_simple: true`, `"not found"` → `crate::machine_text::NOT_FOUND`), `OfficialRecords` :221–329(`whitespace-pre-wrap` → `pre-wrap`, `REVIEW_IMPACT` → `t.get(Msg::ReviewImpact)`, `"Open decision and consensus (S-08)"` → 기존 `Msg::OpenDecisionAndConsensus`(`i18n.rs:2092`, index 1288), `S-08` 장소 문장 둘(:236·:268), 모든 머리·줄 → `Msg`), `Standing` :333–395·`reconsidered_line` :412·`premises_line` :422(→ `Msg`), 시험 :432–1061(같은 영어 단언 + 한국어·표면 코드 시험).
- `crates/web/src/reconsideration.rs`: 서버 함수 :15, 필드 토큰 `REASON` :43, `is_open` :45, `not_current_line` :51·`closed_line` :56·`no_change_line` :75. 세 문장 함수가 `t: &Text`(또는 `use_text()` 값)를 받아 `Msg`로 바뀐다. 호출자는 `agreement.rs:13·851·853`, `official.rs:3·368·393`이고, 기존 문장 시험은 :151–165다.
- `crates/web/src/impact.rs:29` `REVIEW_IMPACT`: 제품 사용처는 `official.rs:266` 하나이므로 C2에서 함께 지운다. 상수 시험 `impact.rs:113`과 잔존을 단언하는 `impact_review/tests.rs:2185`도 같은 새 상태로 맞춘다(`client_relay/statements.rs`는 12.18에서 삭제됨).
- `command.rs`의 이전 `Recovery`·`workbench.rs`의 `FieldError`·`TextField`·`Choice`는 HEAD에 없다(12.18 삭제 완료). C3 작업 목록에 재생성·이전 작업으로 넣지 않는다. 살아 있는 `Retry`·`Controller`와 공용 `form.rs`·`controls.rs`는 그대로다.
- `crates/web/src/i18n.rs`·`i18n/en.rs`·`i18n/ko.rs`: `// <12.19>` 묶음(Design Notes "카탈로그"), `EXAMPLES`·`example_index`(`EXAMPLES` :3661, `example_index` :6968; 마지막 `Msg::WorkModeStay => 2058` :9048 다음 **2059부터**, 12.10 묶음 뒤에 12.19 묶음 추가).
- `crates/application/src/services/attention/items.rs`: `impact_link_to` :84–90, 참여 이의 링크 :1104–1108, `client_relay_link` 호출 :1340·:1420·:1487, 조건부 수락 문장 :1395. `items/artifacts.rs`: :253·:310·:354. 문장만 바꾸고 다른 줄은 손대지 않는다.
- **S2 경계 예외(사용자 결정 2026-11-15 (a), 문장 텍스트만).** `crates/domain/src/client_relay/decide.rs` :309(HEAD에서도 같은 줄) `NoSuchClientStatement`의 문장 `Choose client statements recorded in this topic's client relay (S-11).` → `Choose client statements recorded in this topic's client relay.` 한 줄만 바꾼다. 거절 변형·규칙·검사 순서·다른 문장은 바꾸지 않는다. golden `.hex` 고정물은 건드리지 않는다(이 문장은 거절 메시지라 저장·전송 바이트에 없다; 확인(HEAD) `git grep`에 `.hex` 일치 없음). 같은 문장의 사본과 단언(모두 같은 새 문장으로): `crates/domain/tests/client_relay_interpretation.rs` :800, `crates/application/tests/client_relay_interpretation.rs` :101, `crates/server/tests/client_relay_interpretation_access.rs` :51, web `SERVER_FIELD_ERRORS`(확인(HEAD) `workbench.rs` :1061 — C3 뒤 `machine_text.rs`; 필드 매핑 `CLIENT_STATEMENTS` 그대로), `crates/web/src/review_form.rs` :1209(시험), `e2e/support.ts` :3099 `noSuchStatement`, `README.md` :1593(인용). 빌드 시작 때 `git grep -n "client relay (S-11)"`로 다시 찾고 문서 주석(`wire/src/attention.rs` :76·:95, `items.rs` :1208)과 다른 epic의 지난 계획 파일은 바꾸지 않는다.
- 시험(문장만 바꿈, 확인(HEAD)): `application/tests/attention.rs` :87 `IMPACT_LINK`·:3593 `SCOPE_LINK`, `artifact_attention.rs` :235·:1420·:1517·:1566·:1623·:1749·:1960, `client_relay_attention.rs` :101·:710·:726·:860·:903·:919·:987, `execution_freeze.rs` :187, `premise_links.rs` :1256, `client_relay_interpretation.rs` :101(S2); `application/src/testkit/conformance/persistence/artifact_attention.rs` :291·:371·:391; `server/tests/artifact_attention_access.rs` :733·:783·:793·:799, `client_relay_interpretation_access.rs` :51(S2); `domain/tests/client_relay_interpretation.rs` :800(S2); web `attention.rs` 시험 :1530–1957(서버 라벨을 흉내 낸 고정 값), `workbench.rs` :1061(→ `machine_text`)·`review_form.rs` :1209(S2). `wire/src/attention.rs` 시험·`wire/tests/envelope_round_trip.rs`는 바꾸지 않는다(USER-DECISION 9).
- e2e(확인(HEAD)): `support.ts` — 새 `SURFACE_CODE`·`noSurfaceCodes(page)`·`servedStylesheet(page)`(plan-only, `noLeaks` :1414 옆), `acceptanceImpact` :2955, `noSuchStatement` :3099(S2). 서버 라벨 단언의 전체 좌표는 아래 "잔여 문장 좌표" 참고. 공식 보기: `officialization.spec.ts:29·117·342`(빈 상태 본문 상수도 포함). 새 `e2e/residual-cleanup.spec.ts`(plan-only), `e2e/playwright.config.ts:5` `testMatch`, :9 `existing`.
- 문서: `CONVENTIONS.md` "Styling & Design Tokens" :95–145(규칙 1·2·4·5 고침), "UI Text Catalog & Locale" :146 이후(범위 목록 :166–208); `README.md` :410 이후 범위 문단, :1191 수치(79 files / 241 tests), :1265 `existing` 수(78), 새 스펙 설명. 사용자 문장 인용은 :978·980·985–986·1000·1226·1253·1592–1593·1614–1615·1636·2003·2088–2089·2651(개발 문서의 절 제목·산문 표면 코드는 USER-DECISION 15대로 유지). `deferred-work.md` 새 12.19 절과 해소 표시.

## Tasks & Acceptance

**Execution:**

- [ ] **C1 서버 문장** `application/.../attention/items.rs`·`items/artifacts.rs`(문장), S2 경계 예외(위 Code Map의 `decide.rs` 한 줄과 그 사본·단언 일곱 곳 — domain·application·server 시험, web `SERVER_FIELD_ERRORS`·`review_form.rs` 시험, e2e `noSuchStatement`, README :1593); 위 Code Map의 application·testkit·server 시험; web `attention.rs` 시험 고정 값. -- 서버가 만드는 사용자 문장에서 표면 코드를 지우고, 그 문장을 단언하는 시험만 맞춘다.
- [ ] **C2 잔여 화면** `official.rs`(공식 보기 전부), `reconsideration.rs` 문장 함수와 호출자(`agreement.rs`), `impact.rs:29` `REVIEW_IMPACT` 삭제와 `impact.rs:113`·`impact_review/tests.rs:2185` 잔존 시험 갱신, `i18n*` `// <12.19>`, `locale_ssr_tests.rs`(공식 보기 한국어), `style/tailwind.css`(새 클래스가 필요할 때만 — 기존 `section`·`stack`·`pre-wrap`·`facts`·`item-list`·`link-control`·`type-*`로 충분하면 없음). 시험: Design Notes "시험" C2. -- 범위를 뒤집기 전에 소유자 없는 화면을 카탈로그·DESIGN으로 옮긴다.
- [ ] **C3 범위 뒤집기** `xtask/src/experience.rs`(모듈 트리 걷기, `PRESERVED_LEGACY`, `CATALOG_FILES`, `MACHINE_TEXT`, 서버 전용·`eval` 규칙, M1·M2, `LEGACY`, T5, 12.18 N1 범위, self-test 고정물), 새 `machine_text.rs` + 상수 이동과 호출자 경로, C3 보고가 드러낸 나머지 제품 문구·클래스(STOP B1 규칙). 첫 작업: 걷기만 먼저 켠 뒤 `cargo xtask experience-check`를 돌리고 보고를 Implementation Notes에 표로 적는다(파일·규칙·건수·분류 (i) 화면 문구/클래스 → 옮김 (ii) 보이지 않는 리터럴 → `machine_text` (iii) 서버 전용·스크립트 → 규칙 (iv) 보존). -- 제품 모듈 전체가 검사 대상이 되고 되돌아갈 수 없게 한다.
- [ ] **C4 스타일시트** `style/tailwind.css`(Code Map대로 삭제·고침), `xtask/src/experience.rs` C6 + 고정물, `CONVENTIONS.md` "Styling & Design Tokens". -- 스타일시트에 DESIGN 토큰만 남긴다.
- [ ] **C5 e2e·문서** `e2e/support.ts`(새 helper 셋, 바뀐 문장), Code Map의 스펙(정확한 새 문장 + 항목이 보이는 자리에 `noSurfaceCodes(page)` 더함, `officialization.spec.ts`에 `expectExperienceFloor(officialContent(page))`), 새 `e2e/residual-cleanup.spec.ts`(테스트 2개), `playwright.config.ts`, `README.md`, `CONVENTIONS.md` "UI Text Catalog & Locale", `deferred-work.md`(Design Notes "남김·해소"). -- 새 동작을 e2e로 단언하고 문서를 맞춘다.
- [ ] 각 배치 — Implementation Notes(한국어)에 바꾼 파일, HEAD 0d7b218 이름과 다른 점, 계획 밖 결정을 적는다.

**Acceptance Criteria:**

- Given 정리된 스타일시트, when `cargo xtask experience-check`를 실행하면, then `style/tailwind.css`에 대한 C3·C4·C5·C6 위반이 0이고, 내려받는 스타일시트에 이전 세대 이름(`--color-surface-page`, `--font-document`, `.dark`, `.epistemic-badge` …)이 없으며, 화면의 `html` 계산 배경·글자·글꼴이 DESIGN 값이다.
- Given 뒤집힌 범위, when `cargo xtask experience-check`를 실행하면, then 출력이 `0 violations in N scoped items`이고(N은 12.10 뒤 값보다 크다), `--self-test`가 C1–C6·T1–T5·M1·M2·L1–L3과 `LEGACY`를 각각 심은 줄에서 찾는다.
- Given 서버가 attention 항목을 만드는 흐름(영향, 참여 이의, 고객 진술·응답·답, 초안, 전달), when 홈·사안·영향에서 항목을 보면, then 링크 이름이 표면 코드 없는 정확한 문장이고 앵커·목적지는 이전과 같으며, 그 페이지의 내용·접근성 트리·제목에 표면 코드가 없다.
- Given 공식 내용이 있는 사안, when 결정 화면의 공식 보기를 열면, then `Open decision and consensus` 링크와 지금 id·영어 문장이 보이고, 영역이 경험 바닥(44px·대비·3px 포커스·보임)을 통과하며, 한국어 SSR에서 같은 영역이 한국어다.
- Given 로그인한 구성원, when 홈·다섯 영역·영향·산출물·전달·고객 중계·설정·열린 보조 패널·로그인 화면·없는 경로를 차례로 열면, then 어느 화면에도 `S-01`…`S-12`가 없고 그 사안 밖의 UUID도 없다.
- Given PG·Turso compose e2e, when 전체를 돌리면, then 스택마다 80 files / 243 tests(`existing` 79)가 통과한다(12.10 뒤 79/241/78 + 1/+2/+1, 시작 때 실제 기준으로 다시 계산).
- Given `cargo xtask verify`, fmt, clippy(서버·wasm), application·domain·server·web 시험, `cargo xtask conformance`, when 실행하면, then 모두 통과하고 경고가 0이다.

## Implementation Notes

## Plan Change Log

- 2026-11-15 계획 결정: 사용자 STOP S1 (a) — 공식 보기(`official.rs`)는 이 엔트리가 C2에서 옮긴다(id·영어 그대로, 표면 코드 문장 셋만 바뀜).
- 2026-11-15 계획 결정: 사용자 STOP S2 (a) — `domain` `decide.rs:309`의 거절 문장 한 줄만 바꾸는 텍스트 경계 예외(규칙·변형·순서 그대로, golden `.hex` 무변경). 사본·단언(domain·application·server 시험, web `SERVER_FIELD_ERRORS`·`review_form.rs` 시험, e2e `noSuchStatement`, README :1494)을 같은 문장으로 맞추고, T5 범위에 `domain/src`를 그대로 둔다. Code Map·C1·Verification에 명시했다.
- 2026-11-15 계획 결정: 사용자 — USER-DECISION 1–15 쓰인 그대로 승인, 위험 `high` 유지, 빌드 중 STOP B1–B4는 쓰인 그대로.
- 2026-11-19 사실 갱신(HEAD `0d7b218`): 선행 12.16·12.20·12.17·12.18·12.10 완료를 확인하고 Code Map·작업 목록·의존 이름의 실제 심벌/줄을 재대조했다. 12.18에서 `client_relay/`·`command::Recovery`·이전 `FieldError`/`TextField`/`Choice`가 이미 삭제됐고, `client_review_status`는 `client_relay_area.rs:170`으로 이동해 공식 보기(:239)가 호출한다. `NOT_FOUND_MESSAGE`는 더 이상 없고 `UNAUTHENTICATED_MESSAGE`만 남는다. `REVIEW_IMPACT`는 :29, 제품 사용처는 `official.rs:266` 하나(잔존 시험 두 곳 포함). 12.10의 work-mode 심벌·held helpers·읽기 컨트롤 분류·edit_implied 기준선·전문가 요청별 held 집계를 반영했다. CSS 2469줄, xtask 2528줄/SCOPE :78–428, 잔여 CSS 이름·제품/시험/e2e 문장 좌표, 기존 카탈로그 키와 마지막 index 2058(새 키 2059부터), README :1191·1265의 79 files/241 tests/existing 78 → 예정 80/243/79를 확인했다. S2 도메인 문장은 이동하지 않아 `decide.rs:309` 그대로다. 동결 intent-contract·USER-DECISION DEFAULTS·S1(a)·S2(a)·B1–B4는 변경하지 않았다. 새 STOP 없음. 빌드·시험·브라우저·커밋 실행 없음.

## Review Triage Log

## Design Notes

**선행 티켓의 현재 바닥(사실만).** 12.18의 거절은 `refusal.rs:56` `use_refusal_announced`와 `TopicReadProblem.announce`(:71)가 관리하고, alert는 제목·본문을 감싼 `div`(:78)에 있다. `topic_frame.rs:437–445`의 Topic wake는 원래 live 구독 외의 읽기에 대해 거절/실패 복구만 하며 정상 읽기를 다시 깨우지 않는다. `FormShell.blocked_by`(`form.rs:1537·1561`)는 제출의 설명 연결을 가진다. C3의 문자열/경로 이동에서 이 DOM·복구·설명 연결을 바꾸지 않는다.

12.10의 `FormModel::edit_implied`(`form.rs:1912–1927`)는 제품 기본값을 draft뿐 아니라 해당 시작 기준선에도 적용해 기본값 도착을 사용자 미전송 입력으로 세지 않는다(다른 사용자 편집은 계속 센다). `held_by_experts`(`expert_records.rs:170–184`)는 보낸 요청/답 철회 각각의 pending 또는 unknown을 하나씩 합산한다. C3의 토큰 이동은 이 집계·등록·기준선 동작을 바꾸지 않는다. 현재 공용 읽기/재시도 `ActionControl`은 `stays_in_simple: true`를 가진다(`attention.rs:825`, `refusal.rs:91`, `topic_frame.rs:1598`, `private_facilitator.rs:267·328`, `expert_records.rs:1126`). C3가 만지는 컨트롤의 이 분류를 보존하고, 공식 보기의 아직 원시인 :209·213 읽기 버튼에는 정해진 대로 같은 prop을 단다. `WriteRegion`/hidden 유지와 `#work-mode-announce`도 새 정리 대상이 아니다.

**잔여 문장 좌표(HEAD `0d7b218`, 삭제 대상과 시험 사본의 인벤토리).** application 제품 문장은 Code Map의 `items.rs:86·1105·1340·1395·1420·1487`, `items/artifacts.rs:253·310·354`, S2는 `domain/src/client_relay/decide.rs:309`다. 공식 보기의 세 장소 문장은 `official.rs:236·268·269`, 영향 상수는 `impact.rs:29` → `official.rs:266`이고, 관련 공식 보기 사본은 :618·632·633·660·917, 상수 시험은 `impact.rs:113`·`impact_review/tests.rs:2185`다. 단순 괄호 검색만으로는 :236·268의 괄호 없는 `S-08`을 찾지 못한다.

web 서버 라벨 시험 사본도 함께 맞춘다: `attention.rs:1530·1542·1554·1571·1814·1819·1826·1841·1843·1845·1868·1870·1873·1898·1903·1910·1925·1927·1929·1952·1954·1957`, `impact_review/tests.rs:1759·1781·1799·1815·1911·1921`, `locale_ssr_tests.rs:2621`; S2 사본은 `workbench.rs:1061`·`review_form.rs:1209`. `attention.rs:1851`의 옛 `Client relay (S-11)`는 **부재 단언**이므로 사용자 문장 교체 대상이 아니다. `artifact_panel/tests.rs:850·859·871`의 `Agreed on the decision screen (S-08)`는 서버 문장 전달/본문 제외 검사 고정물이고 이번 application 출력 변경 목록에 없으므로 그대로 둔다. wire 시험과 문서 주석도 기존 경계대로 유지한다.

e2e의 괄호 표면 코드가 든 실행 문장/사본(주석 제외; 같은 영어로 교체):
- `e2e/artifact-attention.spec.ts:120·140·141·142·148·153·220·225·248·259·308·333·344`
- `e2e/attention-surfaces.spec.ts:115·120·125·198·199·231`
- `e2e/client-relay-attention.spec.ts:119·121·139·215·242`
- `e2e/client-relay-context.spec.ts:292`
- `e2e/client-relay-correction.spec.ts:334`
- `e2e/concept-correction.spec.ts:226`
- `e2e/epic-artifacts-handoff.spec.ts:289·589`
- `e2e/epic-client-relay.spec.ts:384·389·404·538·542·699·710·754`
- `e2e/epic-officialization.spec.ts:276·279·372·687`
- `e2e/execution-freeze.spec.ts:180`
- `e2e/impact-review.spec.ts:47`
- `e2e/officialization.spec.ts:117`
- `e2e/scope-objection.spec.ts:59`
- `e2e/support.ts:361·2955·2960·3099·3535`

`officialization.spec.ts:29·342`의 괄호 없는 `S-08`도 포함한다. `support.ts:3535`는 12.18 뒤 **이미 코드가 없는** client-review 화면 문장의 옛 helper 사본이다. 제품 `client_relay_area::client_review_status`의 `Msg::ReviewSaidConditionallyAccepted`(`i18n/en.rs:2025`)와 같은 현재 영어로 맞추며, 서버 `acceptanceImpact`(:2955)의 변경과 혼동하지 않는다.

**잔여 스타일 이름 좌표(원본 `style/tailwind.css`).** `@theme` :18–92, `.dark` :119–154 및 배지 override :287–292, 전역 focus :159–165, html의 이전 참조 :96–98, 이전 컴포넌트 :177–293은 HEAD에도 남아 있다. 선언별 좌표(같은 이름의 두 번째 줄은 dark override):
- `--color-surface-page` :21·120; `--color-surface-base` :22·121; `--color-surface-raised` :23·122; `--color-surface-card` :24·123; `--color-surface-inset` :25·124; `--color-ink` :27·125; `--color-ink-soft` :28·126; `--color-ink-faint` :29·127; `--color-doc-ink` :30·128; `--color-rule` :32·129; `--color-rule-strong` :33·130; `--color-trust` :35·131; `--color-accent` :36·132; `--color-caution` :37·133; `--color-conflict` :38·134; `--color-presence` :39·135; `--color-pending` :40·136; `--color-focus-ring` :41·137; `--color-identity-hue-1` :43·138; `--color-identity-hue-2` :44·139; `--color-identity-hue-3` :45·140; `--color-identity-hue-4` :46·141; `--color-identity-hue-5` :47·142; `--color-identity-hue-6` :48·143; `--color-weight-untrusted` :50·144; `--color-dual-bar-naive` :51·145; `--color-highlight-wash` :52·146; `--color-caution-on-badge` :54; `--color-machine-on-badge` :55; `--color-code-bg` :57·147; `--color-code-kw` :58·148; `--color-code-type` :59·149; `--color-code-str` :60·150; `--color-code-com` :61·151; `--color-code-fn` :62·152; `--color-code-num` :63·153
- `--font-document` :66; `--font-ui` :67; `--font-mono` :68
- `--spacing-1` :71; `--spacing-2` :72; `--spacing-3` :73; `--spacing-4` :74; `--spacing-5` :75; `--spacing-6` :76; `--spacing-8` :77; `--spacing-10` :78; `--spacing-gutter` :79; `--spacing-doc-padding` :80; `--spacing-panel-padding` :81; `--spacing-rail-padding` :82
- `--radius-sm` :86; `--radius-DEFAULT` :87; `--radius-md` :88; `--radius-lg` :89; `--radius-xl` :90; `--radius-full` :91


**범위(모듈 트리).** `check_workspace_at`는 `web_root`(lib.rs)를 `syn`으로 읽고, 비시험 `mod name;`(파일 밖 모듈, `is_test_item`이 거짓)을 따라 `name.rs` 또는 `name/mod.rs`로 간다. 이때 하위 모듈은 부모 파일 이름의 디렉터리에서 찾는다(`artifacts.rs` → `artifacts/handoff.rs`). 인라인 `mod {}`는 지금처럼 `production_items`가 내려간다. 각 파일은 이렇게 처리한다. 보존 목록 경로(디렉터리 접두)면 건너뛴다. 항목 목록이 있는 보존 항목은 그 이름만 건너뛴다. `CATALOG_FILES`·`MACHINE_TEXT`면 `SurfaceCodes`이고, 나머지는 `Both`다. 항목마다 `#[server]`(경로 마지막 이름이 `server`) 또는 `#[cfg(feature = "server")]`(`not` 없음)이면 그 항목은 T4만 받는다. `Walker`는 `#[cfg(feature = "server")]` 바로 뒤의 문·블록도 같게 다루고, `eval` 식별자 바로 뒤 괄호 그룹 안 리터럴의 T3를 건너뛴다(T4는 본다). M1은 `rsx!` 그룹 안의 `machine_text` 식별자이고, M2는 `syn::Item::Use` 트리 안의 `machine_text`(파일 `machine_text.rs` 자신은 제외)다. `LEGACY`는 보존 경로가 없거나 보존 항목 이름을 그 파일에서 찾지 못할 때 `path:1`로 보고한다(지금 `SCOPE` 규칙과 같은 모양). 12.18의 N1은 "검사한 모듈의 `data-component` 리터럴"을 센다. 보고 줄 형식은 바꾸지 않는다.

**T5.** `SERVER_SENTENCE_ROOTS`의 `.rs` 파일(`rust_files`, 정렬)을 `syn`으로 읽고, 비시험 항목(인라인 시험 모듈 제외, `application/src/testkit/` 경로 제외)의 문자열 리터럴에 `surface_code`가 참이면 `T5`다. 속성 토큰은 지금처럼 건너뛰고, 문서 주석은 속성이라 대상이 아니다. 비용은 파일 수만큼 파싱하는 것이다(지금 L3가 같은 트리를 읽는다).

**C6.** 블록 주석을 지운 전체 스타일시트에서 다음을 본다. (a) `@theme`이 있으면 위반이다. (b) `@design-tokens` 블록 밖에서 `--이름:` 선언이 있으면 위반이다. (c) 어디서든 `var(--x)`의 `x`가 선언된 `--ds-*`가 아니면 위반이다(C3는 컴포넌트 블록에 한정된 지금 규칙 그대로). (d) `@design-components` 블록 밖에서 클래스 선택자(`.`+글자)가 있는 규칙이 있으면 위반이다. 하나마다 `style/tailwind.css:<줄> C6 <발췌>`로 보고한다.

**스타일시트 결과 모양.** `@import "tailwindcss";` → `@source …;` → `@layer base { html { font-family: var(--ds-type-body-family); background-color: var(--ds-color-surface); color: var(--ds-color-ink-primary); } body {…} @media (prefers-reduced-motion: reduce) {…} }` → 지금의 DESIGN 주석 + 토큰 블록 → 컴포넌트 블록. 전역 2px 포커스 규칙이 사라지면, DESIGN 포커스 목록 밖의 포커스 가능 요소(착지 대상 `tabindex=-1`, `screen h1`)는 브라우저 기본 링을 보인다. 착지 대상은 지금도 DESIGN 규칙(`.screen h1:focus-visible` 등)이 덮는다. C3 보고에서 클래스 없는 원시 `a`·`button`이 나오면 `link-control`·`ActionControl`로 옮긴다(C1·T1이 그 자리를 이미 잡는다).

**공식 보기(C2).** 마크업 순서·id·`data-*`·영어 문장은 지금 그대로다. 바뀌는 것은 다음과 같다. 클래스(`section`이 `mt-5 rounded border border-rule p-5`를, `pre-wrap`이 `whitespace-pre-wrap`을 대신함; 사실 줄은 `facts`/`type-meta`, 목록은 `item-list`), 원시 버튼 두 개 → `ActionControl { kind: Secondary, stays_in_simple: true }`(이름 그대로 `Reload official content`·`Retry official content`), `InAppLink`에 `class: "link-control"`, 열린 점의 `a` → `class: "link-control"`(onclick 그대로), 머리 `h2`·`h3`·`h4` 문장과 `p` 문장 → `Msg`. 상태 머리 `current`/`under reconsideration`은 `Standing.heading`의 토큰을 카탈로그 키로 바꾼다. 읽기 훅·`burst_woke` 디바운스·`data-reflected-cursor`·`data-hydrated`는 그대로다.

**카탈로그(`// <12.19>`, 영어 = 지금 문장, ‡ = 표면 코드를 지운 새 문장).**

| 키(plan-only) | 영어 | 한국어 |
|---|---|---|
| OfficialReload / OfficialRetry / OfficialLoading / OfficialLoadFailed | Reload official content / Retry official content / Loading official content… / Official content could not be loaded. | 공식 내용 다시 읽기 / 공식 내용 다시 시도 / 공식 내용을 읽는 중… / 공식 내용을 읽지 못했습니다. |
| OfficialNone / ‡ OfficialNoneBody | No official content yet / Officialization requires decision consent in the Decision area. Switching views does not publish or commit content. | 아직 공식 내용이 없습니다 / 공식화하려면 결정 영역에서 결정에 동의해야 합니다. 보기를 바꾸어도 내용이 게시되거나 확정되지 않습니다. |
| OfficialHeading / OfficialIntro / OfficialCurrent{v, standing} / OfficialFacts{w, t} | Official content / Official content records what every related member explicitly agreed to. Switching views does not publish or commit content. / Official version {v} ({standing}) / Decision wording v{w} · Topic v{t} | 공식 내용 / 공식 내용은 관련 구성원 모두가 명시적으로 동의한 것을 기록합니다. 보기를 바꾸어도 내용이 게시되거나 확정되지 않습니다. / 공식 버전 {v}({standing}) / 결정 문구 v{w} · 사안 v{t} |
| StandingCurrent / StandingUnderReconsideration | current / under reconsideration | 현재 / 재논의 중 |
| OfficialConditions / OfficialUncertainty / OfficialPremises / OfficialAgreedBy / NoneStated / OfficializedBy{h, at} / OfficialNotVerification | Conditions / Uncertainty / Premises / Agreed by / None stated / Officialized by {h} · {at} / Officializing is not verification. Claims keep their own review states, and unresolved objections and disputes stay open. | 조건 / 불확실성 / 전제 / 동의한 사람 / 적힌 것 없음 / {h}이(가) 공식화 · {at} / 공식화는 검증이 아닙니다. 주장은 각자의 검토 상태를 유지하고 미해결 이의와 다툼은 열린 채로 남습니다. |
| PastAgreement{a, r, s} / NewAgreement{t, r, p} / ‡ WordingDiscussed{w, c} / OpenDecisionArea‡ | (지금 `Standing` 문장 그대로) / … / Decision wording v{w} is being discussed in the Decision area. The official content is still decision wording v{c}. / Open decision and consensus | (같은 뜻) / … / 결정 문구 v{w}이(가) 결정 영역에서 논의 중입니다. 공식 내용은 여전히 결정 문구 v{c}입니다. / 결정과 합의 열기 |
| OpenPointsHeading / OpenPointsIntro / NoneRecorded / OpenInExploration | Unresolved points in this topic / These stay open after officialization; officializing does not resolve or verify them. / None recorded. / Open in exploration view | 이 사안의 미해결 점 / 공식화 뒤에도 열린 채로 남습니다. 공식화는 이를 해결하거나 검증하지 않습니다. / 기록된 것 없음. / 탐색 보기에서 열기 |
| PointObjection{h, body, status} / ObjectionUnderReview / ObjectionUnresolved / PointConditional{state, body} / PointDispute{a, b} | Objection by {h} to “{body}” — {status} / under review / unresolved / {state}: “{body}” / “{a}” disputes “{b}” — unresolved | {h}의 이의: “{body}” — {status} / 검토 중 / 미해결 / {state}: “{body}” / “{a}”이(가) “{b}”와(과) 다툼 — 미해결 |
| PastHeading / PastRecord{v, w, t, n} / ReconsideredLine{r, v, t} / PastConditions{c} / PastUncertainty{u} / PremisesLine{list} / PastAgreedBy{list} / ReconsiderationsHeading | (지금 문장 그대로) | (같은 뜻) |
| NotCurrentLine{v, t} / ClosedReofficialized{r, n} / ClosedReofficializedPlain{r} / NoChangeClosedAt{r, t} / NoChangeClosed{r} | (`reconsideration.rs` 지금 문장 그대로) | (같은 뜻) |

같은 영어의 기존 `Msg::OpenDecisionAndConsensus`(`i18n.rs:2092`, index 1288)와 `Msg::TopicUnavailableHeading`(:43, index 24)을 쓴다(새 키 금지). 영어 고정 표 시험 `official_english_equals_the_contract_sentences`(plan-only)가 이 표의 영어와 맞는지 확인한다.

**서버 문장(C1, USER-DECISION 7·8).** `Review the impact (S-09)` → `Review the impact`; `Open the participation objection (S-09)` → `Open the participation objection`; `Open the client statement (S-11)` → `Open the client statement`; `Open the client response (S-11)` → `Open the client response`; `Open the client's answer (S-11)` → `Open the client's answer`; `Open the draft (S-10)` → `Open the draft`; `Record the delivery (S-10)` → `Record the delivery`; `Open the delivery record (S-10)` → `Open the delivery record`; 조건부 수락 영향의 끝 `… in the client relay (S-11).` → `… in the client relay.`; (S2 (a)) `… client relay (S-11).` → `… client relay.`. 바꾸기 전 `rg -n 'S-(0[1-9]|1[0-2])' crates/application/src crates/domain/src crates/server/src crates/adapters/src crates/wire/src crates/kernel/src`로 문서 주석이 아닌 줄을 모두 찾는다. 확인(HEAD)으로는 위 열 곳뿐이다.

**시험(web 단위·SSR, 영어·한국어; 가드 = 그 줄을 지우면 실패).**
- C2 `official.rs`: `the_official_view_draws_design_classes_and_catalog_text`(현재·재논의 중, 영어·한국어 — 클래스 집합이 DESIGN 컴포넌트 클래스, 한국어에 영어 계약 문장 없음), `each_standing_line_reads_from_the_catalog`(넷 + 문구 논의 중), `open_points_name_each_kind_from_the_catalog`(검토 중·미해결 이의, 조건부, 다툼), `no_official_content_names_the_decision_area`, `the_official_view_names_no_surface_code`(모든 가지 × 두 로케일, `surface_code` 같은 판정), `reading_controls_of_the_official_view_stay_in_the_simple_view`(12.10 `stays_in_simple`), 기존 시험은 같은 영어 단언으로 옮긴다. `reconsideration.rs` :151–165 → `t`를 받는 같은 단언 + 한국어 한 행. `agreement.rs`의 공식 줄 시험은 그대로 통과해야 한다.
- C3 `xtask` self-test: 모듈 트리 고정물(`src/lib.rs`: `mod shown; mod legacy; mod machine_text; #[cfg(test)] mod tested;`, `src/shown.rs`(심은 C1·T1·T3·M1·M2 + 깨끗한 `#[cfg(feature = "server")]` 영어·`#[server]` fn·`document::eval("let x = 1;")`), `src/legacy/mod.rs`(영어·이전 클래스, 깨끗), `src/tested.rs`(영어, 깨끗), `src/machine_text.rs`(영어 문장 깨끗, `"Open S-04"` T4)), 보존 목록에 없는 항목 하나(`LEGACY`), T5 고정물(`server/sentence.rs`: `"Open the draft (S-10)"` T5, 문서 주석·시험 모듈 깨끗), 걷기가 시험 파일을 세지 않음(`scoped_items` 정확한 수).
- C4 `xtask` self-test: `FIXTURE_CSS`에 `@theme {}`(C6), 토큰 블록 밖 `--color-x: #fff`(C6), `html { color: var(--legacy) }`(C6), 컴포넌트 블록 밖 `.dark {}`(C6), 깨끗한 `html { color: var(--ds-color-primary) }`.

**e2e helper(`support.ts` 먼저, 스펙은 helper만).** `SURFACE_CODE = /(?<![A-Za-z0-9_])S-(0[1-9]|1[0-2])(?![A-Za-z0-9_])/`; `noSurfaceCodes(page)` — `noLeaks`와 같은 세 표면(`page.content()`, `body.ariaSnapshot()`, `page.title()`)에서 `expect(surface).not.toMatch(SURFACE_CODE)`; `servedStylesheet(page)` — `link[rel="stylesheet"]`의 `href`를 `page.request.get`으로 읽은 본문(200 단언). 이전 세대 이름 목록 `LEGACY_STYLE_NAMES`는 스펙 상수가 아니라 support에 둔다.

**새 스펙 `e2e/residual-cleanup.spec.ts`(테스트 2개).**
1. `no screen, accessible name or page title shows a surface code or another record's identifier`. 12.3 tracer 계정(`experience-tracer.spec.ts`가 쓰는 소유자)으로 로그인하고 홈에서 사안을 연다(`openTopicFromHome`). 홈 → `goToArea` 다섯 영역 → 영향·산출물·전달·고객 중계·설정(각 표면 스펙이 쓰는 `open*` helper) → 개요에서 `openPrivatePanel` 순으로 열고, 화면마다 `noSurfaceCodes(page)`와 `onlyIds(content + aria + title, "", [topic])`를 단언한다. 시험 맨 앞에서 정규식의 양성·음성 대조를 한 줄씩 둔다(`"Open the draft (S-10)"`은 일치, `"PS-12, S-13, S-1"`은 불일치) — 깨끗한 화면만 보는 스캔이 공허하지 않음을 보인다. 그다음 로그아웃 뒤 `/login`, `routes.unknown()`도 같게 단언한다.
2. `the served stylesheet holds the DESIGN tokens and none of the previous generation's, and the page draws from them`. 홈에서 `servedStylesheet`이 `--ds-color-primary:`를 갖고 `LEGACY_STYLE_NAMES`는 하나도 갖지 않음을 단언한다. `html`의 계산 `background-color`/`color`/`font-family` 첫 이름을 단언한다. 홈의 주 행동에 `expectFocusRing`을 단언한다(전역 2px 규칙 없이도 3px).

**e2e 이전(C5, 강화만).** 위 Code Map의 서버 라벨 단언을 정확한 새 문장으로 바꾼다. 그 항목이 보이는 시점마다 `noSurfaceCodes(page)`를 더한다(`artifact-attention`, `client-relay-attention`, `epic-officialization` 참여 이의, `scope-objection`, `execution-freeze`, `concept-correction` — 시험마다 한 번). `officialization.spec.ts` :29(빈 상태 본문), :117(`Open decision and consensus`), :342(새 `WordingDiscussed` 문장)를 고치고, 공식 보기가 처음 보이는 곳에 `expectExperienceFloor(officialContent(page))`를 더한다. 시작 때 `rg -n '\((S-(0[1-9]|1[0-2]))\)' e2e/*.ts`를 실행해 각 줄을 분류한다: (i) 19가 바꾼 서버 문장 → 새 문장 (ii) 공식 보기 → 새 문장 (iii) 시험 제목·주석 → 그대로 (iv) 그 밖의 web 문구 → STOP B1.

**수치.** HEAD 0d7b218(12.10 완료) 79 files / 241 tests / `existing` 78(12.16 75/223 → 12.20 76/226 → 12.17 77/230 → 12.18 78/236 → 12.10 79/241). 이 엔트리는 **+1 file / +2 tests / `existing` +1**이라 결과는 **80 / 243 / 79**다. C5 시작 때 README :1191·:1265의 실제 값에서 다시 계산한다.

**남김·해소(deferred-work, 새 12.19 절).**
- 해소: 12.3 :449(`--ds-*` 이름은 유지로 결정, USER-DECISION 6), 12.5 :457(`.dark`·전역 2px 포커스 삭제; `ChromeModal`·`components/*`·`legacy_shell_tests`·`load_artifact`는 D32로 보존하고 정적 검사의 `PRESERVED_LEGACY`가 이름으로 뺌), 12.7 (b)(공식 보기 소유 = 19, 옮김), 12.15 (g)(상수 → `machine_text.rs`, 범위 안), 12.16 (d), 12.17 (e)·12.20 (a)·12.16·12.18 Never 줄의 서버 링크 문장 표면 코드.
- 남김: (a) 12.21 (f) `WorkbenchForms` 정리는 하지 않았다(필요가 관찰되지 않음 — 엔트리 13 후보). (b) `machine_text.rs`의 서버 문장 비교는 그대로다(epic-locale-completion). (c) 서버 문장은 영어다(표면 코드만 지움). (d) `wire` 시험 고정 값의 옛 라벨(USER-DECISION 9). (e) 내려받는 CSS에는 Tailwind 자체 변수(`--tw-*`, 기본 테마 `--font-sans` 등 프리플라이트가 쓰는 것)가 있다 — 원본 스타일시트 기준은 C6이다(USER-DECISION 5). (f) S2 (b)를 고르면 domain 거절 문장의 `(S-11)`.

**규모.** `oversized`. 예상: xtask 약 500–800줄(걷기·규칙 넷·고정물), web 공식 보기·재논의 약 400–600줄 + 시험 약 400줄, `machine_text` 이동 약 150–300줄(대부분 경로), CSS 약 −330줄, application·시험 문장 약 60줄, e2e 약 250줄, 문서. 배치로 나눈 이유: C1은 서버 쪽만 다루고 독립적이다. C2는 C3 보고를 작게 만든다. C4의 C6은 C3 걷기와 상관없다.

## Verification

메인 검증자가 배치 끝마다 실행한다. cargo는 한 번에 하나만 돌리고, `CARGO_TARGET_DIR`은 환경 그대로 쓴다. 대상은 이름으로 준다(넓은 `cargo test -p ideapot-server`는 금지).

**Commands:**
- C1: `cargo test -p ideapot-application --test attention --test artifact_attention --test client_relay_attention --test client_relay_interpretation --test execution_freeze --test premise_links` — 통과; `cargo test -p ideapot-domain --test client_relay_interpretation` — 통과; `cargo test -p ideapot-server --test artifact_attention_access --test client_relay_interpretation_access` — 각 `running N tests`(N ≥ 1)·통과; `cargo test -p ideapot-web --features server --lib -- attention review_form workbench` — 통과; `cargo xtask conformance` — 통과(PG·Turso·memory).
- C2: `cargo test -p ideapot-web --features server --lib -- official reconsideration agreement locale_ssr i18n` — 통과; 그다음 `cargo test -p ideapot-web --features server --lib` — 통과(수치를 Notes에).
- C3: `cargo xtask experience-check --self-test` — exit 0; `cargo xtask experience-check` — `0 violations in N scoped items`(N을 Notes에, 12.10 뒤 값과 비교); `cargo test -p ideapot-web --features server --lib` — 통과; `cargo check -p ideapot-web --features web --target wasm32-unknown-unknown` — 성공.
- C4: `cargo xtask experience-check` 와 `--self-test` — 위와 같음; `cargo xtask verify` — ALL GUARDS PASSED(a11y CSS 바닥 포함); `cargo test -p ideapot-web --features server --lib -- controls a11y_shell_keyflow` — 통과.
- C5: `cargo fmt --check`; `cargo clippy --workspace --all-targets --features ideapot-adapters/pg,ideapot-adapters/turso -- -D warnings`; `cargo clippy -p ideapot-web --features web --target wasm32-unknown-unknown -- -D warnings` — 경고 0; `npm --prefix e2e run check:helpers` 과 `check:helpers:self-test` — 통과(`0 violations in 80 spec files`); 12.2의 `--list` 명령 — `Total: 243 tests in 80 files`; PG compose e2e 다음 Turso compose e2e(README 명령) — 각각 `243 passed`.
- 찾기 확인(C5 끝): `rg -n '\((S-(0[1-9]|1[0-2]))\)' crates/web/src crates/application/src crates/domain/src` — 시험 모듈·문서 주석 줄만 남는다; S2 가드: `git grep -n -I "client relay (S-11)" -- crates e2e README.md` — 문서 주석(`wire/src/attention.rs`, `items.rs`의 `///`) 줄만 남고, `git grep -n "Choose client statements recorded in this topic's client relay\."`이 domain·application·server·web·e2e의 새 문장을 모두 보인다(T5는 `domain/src`를 포함한 채 0); `rg -n 'whitespace-pre-wrap|border-rule|text-doc-|text-ink|text-ui|bg-surface|epistemic-badge|\.dark\b' e2e/*.ts` — 0줄(이전 클래스에 묶인 구조 선택자 없음); `rg -n -- '--color-|--font-|--spacing-|--radius-|@theme' style/tailwind.css` — 0줄.
- 가드 제거 검사(하나씩 지우고 실패를 확인한 뒤 복원, 실패한 시험·규칙을 Notes에): (1) `PRESERVED_LEGACY`에서 `components` 빼기 → `components/*`의 C1·T1 보고; (2) 보존 항목에 없는 이름 `Gone` 더하기 → `LEGACY`; (3) 서버 전용 규칙 끄기 → `routes.rs` 서버 함수의 T3; (4) `eval` 규칙 끄기 → `section_scroll.rs`·`client_ready.rs`의 T3; (5) 시험 모듈 건너뛰기 끄기 → `*_tests.rs`의 T1; (6) `machine_text::NOT_FOUND`를 `rsx!` 안에서 쓰기 → M1; (7) `use crate::machine_text::NOT_FOUND;` 더하기 → M2; (8) `machine_text.rs`에 `"Open S-04"` → T4; (9) `items.rs`의 `Review the impact`를 `(S-09)`로 되돌리기 → T5 + `attention` 시험 실패; (10) `items/artifacts.rs` 하나를 되돌리기 → T5 + `artifact_attention` 시험·conformance 실패; (11) `style/tailwind.css`에 `@theme {}` → C6; (12) 토큰 블록 밖 `--color-ink: #000;` → C6; (13) `html`이 `var(--color-ink)`을 읽기 → C6; (14) `.dark {}` 되살리기 → C6; (15) `official.rs`에 `class: "whitespace-pre-wrap"` → C1 + `the_official_view_draws_design_classes_and_catalog_text`; (16) 공식 보기 문장 하나를 리터럴로 → T1; (17) `OpenDecisionArea` 영어에 `(S-08)` → T4 + `the_official_view_names_no_surface_code`; (18) `Retry official content`의 `stays_in_simple` 제거 → `reading_controls_of_the_official_view_stay_in_the_simple_view`; (19) `not_current_line`의 한국어 값을 영어로 → `each_standing_line_reads_from_the_catalog`(한국어 행); (20) self-test의 C6 고정물 줄 하나 지우기 → "no planted violation proves rule C6"; (21) `support.ts`의 `SURFACE_CODE`를 `/S-99/`로 바꾸기 → 새 스펙 시험 1 맨 앞의 양성 대조(`expect("Open the draft (S-10)").toMatch(SURFACE_CODE)`; 음성 대조 `expect("PS-12, S-13, S-1").not.toMatch(SURFACE_CODE)`)가 실패.
- 가드 제거 검사 계속(S2): (22) `decide.rs`의 `NoSuchClientStatement` 문장에 `(S-11)`을 되돌리기 → T5(`crates/domain/src/client_relay/decide.rs`) + `ideapot-domain --test client_relay_interpretation`·`ideapot-application --test client_relay_interpretation`·`ideapot-server --test client_relay_interpretation_access` 실패; (23) web `SERVER_FIELD_ERRORS`의 사본만 옛 문장으로 → `review_form.rs`의 필드 오류 시험 실패(서버 문장이 `Client statements` 필드로 이어지지 않음).

**Manual checks:**
- PG compose 앱 1440×900에서 홈·결정의 공식 보기(공식 내용 있음·재논의 중)·영향·산출물을 보고, 이전 세대 토큰을 지운 뒤 배경·글꼴·포커스가 DESIGN 모양인지, 공식 보기가 다른 영역과 같은 간격·활판인지 Implementation Notes에 적는다. 한국어(`ip_locale=ko`)로 공식 보기를 한 번 본다.

## USER-DECISION DEFAULTS

**승인됨(사용자, 2026-11-15): 아래 1–15를 쓰인 그대로.**

1. **범위 뒤집기 = 모듈 트리 걷기 + 닫힌 보존 목록.** lib.rs에서 비시험 `mod`를 따라 모든 모듈을 `Both`로 본다. 보존 목록은 deferred 12.5 :457의 이전 세대 이름(`components/**`, `ChromeModal`)뿐이고 사라지면 `LEGACY`다. 대안: `SCOPE`에 모든 모듈을 손으로 나열(새 모듈이 빠지면 조용히 범위 밖).
2. **보이지 않는 리터럴은 한 모듈(`machine_text.rs`, T4만) + M1·M2.** 대안: xtask에 항목별 면제 이름 목록(파일마다 흩어지고 화면에서 써도 잡히지 않음).
3. **서버 전용 항목은 T4만.** 그 문장은 서버 문장이다(epic Not, epic-locale-completion). 대안: T3도 적용(서버 함수의 모든 오류 문자열을 옮겨야 함).
4. **`eval` 인자는 T3 면제, T4 적용.** 대안: 스크립트도 `machine_text.rs`로.
5. **`@import "tailwindcss"`·`@source` 유지.** 프리플라이트(기준 초기화)는 DESIGN 컴포넌트가 맞춰진 바탕이고, 보존 이전 세대 모듈은 Tailwind 기본 테마로 컴파일된다(노출 없음). "DESIGN 토큰만"은 원본 스타일시트 기준(C6)으로 본다. 대안: Tailwind 가져오기를 지우고 자체 초기화(화면 전체 시각 회귀 위험, Dioxus 파이프라인 변경).
6. **`--ds-*` 이름 유지**(12.3 :449의 재검토 결과). 이전 이름이 사라져 충돌은 없지만, 바꾸면 컴포넌트 블록 약 1,700줄·xtask 파서·a11y 상수·시험이 같이 흔들린다. 대안: DESIGN 경로 이름(`--color-primary` …)으로 바꾸기.
7. **서버 링크 문장은 괄호 속 코드만 지운다**(같은 단어, web `Msg::ReviewImpact`와 같은 영어). 대안: 영역 이름을 넣은 새 문장(`Review it in Impact review` 등 — 서버 문장 다시 쓰기는 epic-locale-completion).
8. **조건부 수락 문장 끝 = `… in the client relay.`** 대안: `… in Client relay.`
9. **`wire`의 시험 고정 값은 그대로.** 직렬화 형식 고정 값일 뿐 application 출력의 단언이 아니고, T5는 시험을 보지 않는다. 대안: 같은 새 문장으로 맞춤(wire 시험 파일 변경).
10. **공식 보기의 읽기는 컴포넌트 소유 그대로**(입력이 없어 영역 이동에 잃을 것이 없음; live update 그대로). 다시 읽기·재시도는 `ActionControl` 보조로 같은 이름을 쓴다(e2e `loadReflected(…, "Reload official content", …)` 그대로). 대안: 프레임 읽기로 옮기고 header `Read again`으로 합치기(여러 스펙의 다시 읽기 단언 변경).
11. **`(S-08)` 문장 셋**: `Open decision and consensus`, `… requires decision consent in the Decision area. …`, `… is being discussed in the Decision area. …`. 대안: 영역 링크만 남기고 문장에서 장소를 빼기.
12. **`WorkbenchForms` 정리(12.21 (f))는 하지 않음** — 관찰된 문제 없음, 엔트리 13 후보. 대안: 사라진 대상의 항목을 읽기 적용 때 지우기.
13. **e2e**: 새 스펙 하나(+1/+2/+1)와 기존 스펙의 정확 문장 교체·스캔 추가(강화만). 대안: 모든 서버 문장 종류를 새 스펙에서 다시 만드는 고정물(시간이 오래 걸리고 기존 스펙과 중복).
14. **위험 `high`**(티켓 `medium`에서 올림): 이후 모든 일이 기대는 게이트의 범위를 다시 짜고, 서버 문장(PG·Turso conformance 단언)과 스타일시트 전체 바탕을 바꾼다. 틀리면 게이트가 위반을 놓치거나 시각이 전부 바뀐다.
15. **README**: UI·서버 문장을 인용한 줄만 새 문장으로 고친다. 절 제목·산문의 표면 코드(개발 문서의 화면 이름)는 그대로 둔다. 대안: README 전체에서 표면 코드 제거.

## STOP 항목

없음(빌드 중 B1–B4 제외). 계획 단계 STOP은 사용자 결정으로 닫혔다(Plan Change Log 2026-11-15): S1 (a) — 19가 `official.rs` 공식 보기를 옮긴다; S2 (a) — `domain` 거절 문장 한 줄의 텍스트 경계 예외(Code Map "S2 경계 예외").

빌드 중 아래가 발견되면 멈추고 보고한다(괄호 안이 기본값):

- **B1 — 범위를 뒤집자 화면 문구·이전 클래스가 공식 보기·재논의 문장·남은 `command.rs`/`workbench.rs` 이전 조각 밖에서 나온다**(어떤 표면 엔트리가 옮기지 않은 화면). (a) 그것이 문장 함수·원시 컨트롤 몇 곳이면 19가 같은 방식(카탈로그·`ActionControl`·DESIGN 클래스)으로 옮기고 Notes에 표로 적는다 — **기본**; (b) 화면 하나 분량이면 멈추고 소유자를 사용자가 정한다.
- **B2 — 서버 라벨에서 코드를 지우자 같은 이름 링크가 한 locator 범위에 둘이 된다**(e2e 엄격 모드·SSR `matches(..).count()`). (a) 그 단언을 항목(`itemByKey`)·영역 범위로 좁히고, 원래 단언이 겨눈 요소가 같음을 Notes에 적는다 — **기본**; (b) 서버 문장을 바꾼다(USER-DECISION 7 재결정).
- **B3 — 화면 스캔의 거짓 일치**(수화 데이터 같은 비사용자 바이트 안의 `S-0x`). (a) 그 화면에서 `page.content()` 대신 `<script>` 내용을 뺀 HTML을 쓰고, 다른 두 표면은 그대로 두며 Notes에 근거를 적는다 — **기본**; (b) 사용자 결정.
- **B4 — 이전 세대 토큰 삭제가 보존 모듈이 아닌 화면의 모양을 바꾼다**(C3·C4 뒤 수동 확인에서 DESIGN 클래스가 없는 요소가 보임). (a) 그 요소에 DESIGN 클래스를 주고 C1에 걸리는지 확인 — **기본**.

**의존 이름(모두 HEAD 0d7b218에서 확인; 새 12.19 이름만 plan-only).**
- 12.16: `impact_review.rs`·`participation_scope.rs`·`execution_records.rs`·`reconsideration_records.rs`(`ReconsiderationRecords`, `official.rs:4` import)·`impact_forms.rs`는 `SCOPE` `Both`. `impact.rs`·`execution.rs`·`scope_objection.rs`·`reconsideration.rs`의 서버 함수·토큰·주소는 남음. 재논의 문장 함수 :51·56·75. `REVIEW_IMPACT`는 `impact.rs:29` → `official.rs:266`만 사용. 기존 키 `Msg::OpenDecisionAndConsensus`를 재사용한다.
- 12.20: `attention.rs`의 `LinkPlace` :242·`link_href` :255·`reaches_impact` :294·`AttentionSection` :769·`use_topic_attention` :1160 등이 `Both`. `UNAUTHENTICATED_MESSAGE` :361 비교는 남지만 `NOT_FOUND_MESSAGE`는 없다. 읽음 작업의 `held_by_marks` :527과 `ActionControl.stays_in_simple: true` :825는 유지한다.
- 12.17: `artifact_panel.rs`·`artifact_forms.rs`·`handoff_area.rs`·`handoff_forms.rs`(`Both`); `artifacts.rs`·`artifacts/handoff*.rs`는 서버 함수·토큰·상태·순수 판정만.
- 12.18: `client_relay_area.rs`·`client_relay_forms.rs`·`settings_area.rs`·`settings_forms.rs`는 `Both`. `client_relay.rs`·`sharing_policy.rs`는 서버 함수·변환·토큰·주소만; `client_relay/` 디렉터리는 삭제됐다. `client_review_status`는 `client_relay_area.rs:170`, 공식 보기 호출 :239. `command::Recovery`·이전 `FieldError`·`TextField`·`Choice` 삭제 완료. `refusal.rs:56·71·78`의 announce 훅·prop·wrapper, `FormShell.blocked_by`(`form.rs:1537`)가 있다. xtask `EXPERIENCE_PATH` :39·N1·N2, `support.ts` `NAMED_COMPONENT_SCREENS` :428, `openSettings` :4315·`openClientRelay` :3022가 현재 이름이다.
- 12.10: 새 `work_mode.rs`의 `WorkMode` :33·`WorkModeScope` :107·`use_simple_view` :121·`HeldInputs` :148·`use_held_input` :188·`WriteRegion` :360, `#work-mode-announce` :301; `controls.rs:57` `ActionControl.stays_in_simple`; `section_scroll.rs:231` `remember_work_mode`(`document::eval`); `form.rs:1919` `FormModel::edit_implied`·:2546 store helper, `test_support.rs:706` `ModeHarness`. `held_by_preview`(`agreement.rs:35`), `held_by_agreement`(`agreement_forms.rs:769`), `held_by_marks`(`attention.rs:527`), `held_by_session`(`private_facilitator.rs:95`), `held_by_suggestion`(`wording_suggestions.rs:95`), `held_by_experts`(`expert_records.rs:173`), `held_by_import`(`online_material.rs:743`)가 현재 이름이다. 공식 보기의 읽기 버튼 :209·213은 아직 원시 버튼이므로 이 엔트리가 `ActionControl` + `stays_in_simple`로 바꾼다.
- 확인(HEAD): `experience.rs` `Checks` :51, `SCOPE` :78–428, `Config` :594, `check_workspace_at` :620, `check_stylesheet` :774, `check_source` :970, `Walker` :1027, `surface_code` :1073, `rust_files` :1308, `LOCALE_ROOTS` :1333, self-test :1858–2528; `main.rs` `assert_a11y_css_floor` :913, `A11Y_FOCUS_CLASSES` :874; `command::NOT_FOUND` :31; `official.rs` `OfficialContent` :162, `OfficialRecords` :221, `Standing` :333; `reconsideration.rs` :45·51·56·75; `routes.rs` `ChromeModal` :1581(+impl :1586), `PROPOSALS_*` :826–828; `workbench.rs` 상수 :355–432·818–838, `SERVER_FIELD_ERRORS` :956; `support.ts` `noLeaks` :1414, `onlyIds` :2848, `routes` :64, `officialContent` :2073, `expectExperienceFloor` :651, `expectFocusRing` :645, `openTopicFromHome` :784, `goToArea` :400, `openPrivatePanel` :1469; `playwright.config.ts` `testMatch` :5, 프로젝트 `existing` :9.
