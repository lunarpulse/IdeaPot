---
title: '간단보기/전체작업 전환'
type: 'feature'
ticket: '10'
created: '2026-11-14'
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
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-experience-conformance/story-form-conventions-plan.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-experience-conformance/story-assistance-panel-plan.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-experience-conformance/story-relation-list-plan.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-experience-conformance/story-impact-review-plan.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-experience-conformance/story-attention-list-plan.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-experience-conformance/story-artifact-panel-plan.md'
warnings: ['oversized']
deferred: []
---

표기: **"확인(HEAD)"**는 커밋 `e7a0bfe`(12.21·12.15·12.7·12.9·12.22 코드 포함)를 `git show HEAD:`로 읽은 이름·줄이다. 작업 트리의 12.11 진행 중 편집은 근거로 쓰지 않았다. **"12.11·12.16·12.20·12.17·12.18 plan-only"**는 승인되었거나 작성 중인 계획이 정한, 아직 커밋되지 않은 이름이다. 다섯 엔트리 모두 이 엔트리보다 먼저 커밋된다(순서 11 → 16 → 20 → 17 → **18 → 10** → 19 → 12) — 줄은 길잡이이고 **이름으로 찾는다**; 시작 전에 맨 끝 "의존 이름"을 실제 이름으로 다시 확인하고, 다르면 Plan Change Log에 적고 이 계획의 이름만 바꾼다. **"plan-only"**만 붙은 이름은 이 계획이 새로 정하는 이름이다. 12.18 계획 파일은 이 계획을 쓰는 동안 작성 중이었다(S-11·S-12의 모듈·helper·읽기 컨트롤 이름은 V2 시작 때 그 계획과 커밋에서 가져온다).

<intent-contract>

## Intent

**Problem:** 작업 모드(EXPERIENCE 보기 모드 계약 :226–243, A-M1, epic E8·Decision :67·:74)가 제품에 없다. context-header(확인(HEAD) `context_header.rs` :102–155)에는 콘텐츠 뷰 선택만 있고 현재 작업 모드·전환이 없으며, 모든 표면(S-01..S-12)이 모든 쓰기 컨트롤을 늘 그린다. 읽기만 하려는 구성원(회의 중·모바일)을 위한 읽기 전용 보기가 없고, "전체작업으로 시작·마지막 선택을 브라우저 쿠키에 기억"(D75)도 없다.

**Approach:** 브라우저 쿠키(`ip_work_mode`, 시작값 전체작업)로 기억하는 작업 모드를 `web`에만 둔다(plan-only `work_mode.rs`). 서버 렌더링은 쿠키에서 모드를 읽어 첫 화면부터 그 모드로 그리고, 전환은 페이지를 다시 읽지 않는 명시 행동(클라이언트 상태 + 쿠키 쓰기)이라 사안·버전·영역·콘텐츠 뷰·프레임 상태(초안·보존 요청)가 그대로다. 현재 모드와 전환 버튼은 context-header 안(사안 표면), context-header가 없는 로그인 화면(공간 홈·거절·없는 경로)에서는 셸의 같은 모드 영역에 모든 폭에서 보인다. 간단보기는 공용 컨트롤에서 한 번에 적용한다: `ActionControl`은 간단보기에서 기본으로 그리지 않고(읽기·이동·보기 바꾸기 컨트롤만 `stays_in_simple`로 남김), 폼 영역·폼·쓰기 영역은 숨기되 마운트를 유지해 입력이 남는다. 보내지 않은 입력이나 결과가 확인되지 않은 요청이 있으면 간단보기로 바꾸기 전에 그 실제 보존 상태와 가능한 행동(입력을 두고 전환 / 전체작업에 머물기)을 알린다. 모드는 어떤 서버 함수에도 전달되지 않으며 서버 접근 시험이 쿠키와 무관한 같은 판정을 확인한다.

## Boundaries & Constraints

**Always:**

- **보기 모드 계약(EXPERIENCE :228–243).** 간단보기는 읽기·콘텐츠 뷰(탐색/공식) 전환·사안 이동·영역 이동·허용된 상세 열기만 남기고 쓰기 행동(질의응답, 자료·기여 등록, 공유 변경, 이해 정렬 확인, 입장·결정 표명, 공식화, 산출물·권한·설정 변경, 읽음 표시, 결과 불명 요청의 다시 보내기 포함)을 그리지 않으며, 그 자리 대신 모드 영역의 안내 문장(`WorkModeSimpleNote`)이 전체작업 전환으로 이끈다. 전체작업은 지금 화면 그대로(전환은 권한 확대·미리보기/합의 절차 생략이 아님).
- **현재 모드는 콘텐츠 뷰와 다른 이름으로**(`Work mode: …` 줄, 그룹 이름 `Work mode` — 콘텐츠 뷰는 `Content view`·`Exploration view`·`Official view`), 넓은 폭·390px·확대 모두에서 보이는 자리(접힌 workspace-nav 안이 아님)에 있다. 모드 영역은 페이지마다 정확히 하나(`div#work-mode`)이고 `main` 밖이다.
- **시작값과 기억(D75, EXPERIENCE :237).** 쿠키가 없거나 값이 `full`·`simple`이 아니면 전체작업. 전환 때만 쿠키를 쓴다(`ip_work_mode=full|simple; Path=/; Max-Age=31536000; SameSite=Lax`, https면 `; Secure`; 스크립트가 쓰므로 `HttpOnly` 아님). 폭·확대·회전·기기·`isMobile`·터치로 시작값을 고르거나 모드를 바꾸지 않는다. 기억은 브라우저 단위(계정 아님): 로그아웃 뒤에도 남는다.
- **전환은 제자리(EXPERIENCE :99·:206·:211).** 전환은 라우터 이동·문서 다시 읽기·읽기 다시 시작이 아니다: URL, 사안, header의 목적·버전·최신 줄, 콘텐츠 뷰(`aria-pressed`), 보조 패널 열림, 프레임 소유 상태(폼 초안·여닫음·고정·보존 요청·미리보기 선택), live update가 그대로다. 영역·사안·홈 이동과 접근 재확인(epoch)에도 모드가 남는다(상태는 epoch 키 `ShellFrame` 위 `App`에 있다).
- **숨기되 지우지 않는다.** 간단보기는 폼 영역(`FormRegion`)·폼(`FormShell`)·쓰기 영역(plan-only `WriteRegion`)을 `hidden`으로 숨기고 마운트를 유지한다 — 입력·파일 선택·고정·보존 요청이 그대로 남고 전체작업으로 돌아오면 열렸던 폼이 같은 입력으로 다시 보인다. 버튼(`ActionControl`)만 그리지 않는다(상태 없음).
- **편집 중 전환(EXPERIENCE :211).** 간단보기로 바꿀 때 보내지 않은 입력이 있는 양식이나 결과가 확인되지 않은(보내는 중·결과 불명·올리는 중) 요청이 하나라도 있으면 바로 바꾸지 않고 모드 영역 안에 그 수와 실제 보존 상태(숨겨지되 남음, 저장되지 않음 — 새로 고치거나 다른 사안·공간 홈으로 가면 사라짐, 결과 확인·다시 보내기는 전체작업에서만)를 말하고 `Switch and keep the input` / `Stay in full work`를 준다. 미확인 저장·삭제를 추정하지 않는다. 아무것도 없으면 바로 바꾼다. 전체작업으로 돌아갈 때는 묻지 않는다.
- **포커스.** 전환 뒤 포커스는 같은 `#work-mode-switch`(새 이름, 간단보기에서는 안내 문장 `#work-mode-note`가 `aria-describedby`)에 있다 — 숨겨진 컨트롤로 포커스가 남지 않는다. 확인을 보이면 포커스는 `#work-mode-stay`로, `Stay`·`Switch and keep`은 `#work-mode-switch`로 돌려놓는다. 착지(`use_landing`) 규칙은 그대로이고, 간단보기 때문에 숨겨진 대상은 콘텐츠 뷰를 바꿔 드러내지 않는다(`section_scroll` 스크립트).
- **모드는 권한·서버 판정·읽기를 바꾸지 않는다(E8, AD-13).** 모드는 어떤 `#[server]` 함수의 인자·요청 헤더 해석·wire 타입에도 없다(쿠키는 `web`의 서버 렌더링만 읽는다). 읽기·게으른 읽기 시작·live update·코드 거절 처리·착지·`action_offered`는 모드와 무관하다. `crates/server/tests/work_mode_access.rs`가 쿠키 없음·`full`·`simple`·알 수 없는 값에서 같은 구성원 명령이 같은 결과, 같은 외부인 명령·읽기가 바이트까지 같은 거절임을 확인한다.
- **로그아웃 상태에는 모드가 없다.** 로그인 화면·로그아웃 프레임은 모드 영역이 없고 `Sign in`·언어 전환을 그대로 그린다(쿠키가 `simple`이어도).
- **보호(AD-8).** 모드 영역·확인 영역에 기록 id·사안 제목·UUID가 없다(id는 고정 문자열 `work-mode*`). 거절·없는 사안 화면에서 모드 영역은 같은 HTML이다(존재 여부를 드러내지 않음).
- **카탈로그·로케일(E6).** 모드 문구는 모두 `Msg`(영어·한국어, `// <12.10>` 묶음), 표면 코드 없음. 쿠키 이름·값은 토큰이다.
- **경험 바닥(차단).** 두 모드에서 모드 영역과 각 표면의 보이는 행동·입력: 44px, DESIGN 대비, 3px 포커스 링, 보임. 새 모듈 정의되지 않은 토큰 클래스 0, 카탈로그 밖 문구 0(`work_mode.rs` `SCOPE` `Both`). 예산은 지금처럼 전체작업에서 보고만.
- **e2e 규약.** 표면 이동·폼 열기·모드 전환·쓰기 컨트롤 수집은 `support.ts` helper로만, 영어 고정, 시간 대기 없음(정해진 상한의 `expect`/`waitForResponse`만). 기존 단언은 바꾸지 않는다(모드 기본값이 전체작업이라 기존 스펙은 그대로 통과해야 한다 — 바꿔야 하면 STOP하고 이유를 Notes에).
- **배치 순서.** V1 → V2 → V3 → V4 → V5, 각 배치 끝 명령이 통과한 뒤 다음. 시작 전 12.11·12.16·12.20·12.17·12.18이 커밋돼 있어야 한다.

**Never:** 도메인·application·adapters·wire·server 제품 코드·마이그레이션 변경(서버 POST 경로로 모드를 바꾸기, 모드를 wire·계정·이벤트에 두기 포함); 서버 함수 시그니처·동작 변경; 모드를 읽기·live update·권한·`action_offered`·착지 판정에 넣기; 간단보기에서 폼·입력을 언마운트하거나 초안·보존 요청·고정·여닫음을 지우기; 전환 때 문서를 다시 읽거나 라우터 이동하기; 폭·미디어 쿼리·`navigator`·터치로 모드 정하기; 표면마다 `if simple` 분기를 흩뿌리기(공용 컨트롤·`WriteRegion` 밖의 모드 검사는 `work_mode.rs`·`app.rs`·`app_shell.rs`·`context_header.rs`·`section_scroll.rs`·`form.rs`·`controls.rs`만); `serde_json::Value`; 새 `#[allow]`; 기존 e2e 단언 약화; 링크 문구를 모드별로 바꾸기(USER-DECISION 9); 간단보기 예산 보고 더하기; 계정별 모드 기억; 다크 모드·팔레트 되살리기.

## I/O & Edge-Case Matrix

| 상황 | 입력 / 상태 | 결과 |
|---|---|---|
| 첫 방문 | 쿠키 없음, 1440×900 또는 390×844 `isMobile`·`hasTouch` | 서버 렌더링부터 `p#work-mode-state` `Work mode: Full work`, `#work-mode-switch` `Switch to simple view`(Secondary, 보임), 안내 없음; 모든 쓰기 컨트롤 그대로 |
| 명시 전환 | 홈에서 `Switch to simple view`(보낸 적 없는 입력 없음) | 즉시 `Work mode: Simple view · read-only`, `p#work-mode-note` `Simple view is read-only: …`, 버튼 이름 `Switch to full work`(같은 요소, 포커스 유지, `aria-describedby=work-mode-note`); `Open a topic` 0개, 홈 폼 영역 `hidden`; 쿠키 `ip_work_mode=simple`(Path `/`, SameSite Lax, HttpOnly 아님, 만료 약 1년); URL·문서 그대로(`html[data-client-ready]` 유지, 문서 요청 0) |
| 기억 | 간단보기 뒤 새로 고침 / 같은 브라우저 컨텍스트 새 탭 / 다른 컨텍스트 | 서버 렌더링부터 간단보기(쓰기 컨트롤이 수화 전에도 없음) / 간단보기 / 전체작업 |
| 폭은 모드가 아님 | 간단보기에서 1440 ↔ 390 ↔ 1440, 전체작업에서 같은 변화 | 모드 그대로, 모드 영역 보임(390에서도 접힌 nav 밖) |
| 알 수 없는 값 | 쿠키 `ip_work_mode=bogus` / `ip_work_mode=simple; ip_work_mode=full`(앞이 이김) | 전체작업 / 간단보기 |
| 로그아웃 프레임 | 쿠키 `simple`로 `/login` | 모드 영역 없음, `Sign in`·`한국어로 보기` 있음; 로그인 뒤 홈은 간단보기 |
| S-01 간단보기 | 홈 | 모드 영역(독립, context-header 아님) + 안내; 사안 목록 링크·attention 항목 링크 그대로; `Open a topic`·`Mark as read`·`Mark all as read`(12.20) 0개; `Sign out`·`한국어로 보기`·`Open navigation` 그대로 |
| 사안 표면 간단보기 | 개요·근거와 주장·이해와 입장·결정·개념·영향·산출물(두 화면)·고객 중계·설정 | context-header 끝의 모드 영역 + 안내; 요약·기록·상태·detail-disclosure·링크·`Read again`·콘텐츠 뷰·`Private questions`·`Open material`/`Close material`/`Open version {n}`·읽기 재시도 그대로; 모든 여는 버튼·제출·공유·철회·확인/유지 쌍·`Use this answer`·`Ask again`·`Ask AI about this objection`·`Preview official content`·`Officialize …`·`Generate a draft`·읽음 표시·설정 변경 0개; 빈 상태는 문장만 |
| S-03 간단보기 | 패널 연 채 전환 / 간단보기에서 `Private questions` | 패널 열림 그대로, 지난 문답·통찰·요약·"일부 관점이 빠짐"·잔여 한도 보임; `Open private session`·`Resume session`·질문 폼·`Share Q&A {n}`·통찰·요약 쓰기·전문가 요청·`Clear selected objection` 0개; `Close private questions` 있음 |
| S-04 간단보기 | 공유 미리보기를 연 채(받는 이 선택 중) 전환 확인 | 미리보기 영역 전체 `hidden`(마운트 유지), 확인 문장 수에 그 선택 1; 전체작업으로 돌아오면 미리보기·선택 그대로 |
| 편집 중 전환 | `Record a claim` 열고 입력 + `Revise purpose`(FOLLOWS_READ) 입력, `Switch to simple view` | 모드 그대로 전체작업, `section#work-mode-confirm`(`aria-label` `Before switching to simple view`): `#work-mode-unsent` `2 form(s) have input you have not sent. …`(alert), `Switch and keep the input`·`Stay in full work`; 포커스 `#work-mode-stay`; `#work-mode-switch` `aria-expanded=true`·`aria-controls=work-mode-confirm` |
| 머물기 | 위에서 `Stay in full work` / `#work-mode-switch` 다시 누름 | 확인 영역 사라짐, 모드·폼·입력 그대로, 포커스 `#work-mode-switch`; 쿠키 안 바뀜 |
| 두고 전환 | 위에서 `Switch and keep the input` | 간단보기, 두 폼 `hidden`(값 그대로 DOM에), 포커스 `#work-mode-switch`(`Switch to full work`); 영역 이동 뒤에도 간단보기; `Switch to full work` → 묻지 않고 전체작업, 두 폼 열린 채 같은 값, `Record a claim` 여는 버튼 `aria-expanded=true` |
| 결과 불명 | `Propose invariant` 응답 유실(`formUnknown`) 뒤 `Switch to simple view` | 확인에 `#work-mode-unconfirmed` `1 sent request(s) have no confirmed result yet. …`(입력 문장은 다른 양식이 없으면 없음); 두고 전환 → 그 폼·같은 제출 숨김; 돌아오면 `formUnknown` 줄·같은 입력, 같은 제출 → 같은 command id·바이트까지 같은 요청·기록 하나 |
| 간단보기 중 응답 도착 | 보내는 중 두고 전환 → 응답 `Ok` | 프레임이 지금처럼 확정(성공 문장은 읽기 내용으로 보임 — 여는 버튼 없이), 새 기록 착지는 지금 규칙(기록은 읽기 내용이라 보임); 다른 모드 상태 변화 없음 |
| 아무것도 없음 | 열린 폼은 있으나 손대지 않음 / 성공 뒤 `after_success`가 남긴 초안만 | 묻지 않고 바로 간단보기 |
| 숨겨진 대상 | 간단보기에서 폼 안 요소를 가리키는 조각(`#…-form`)·스크롤 요청 | 콘텐츠 뷰를 바꾸지 않고(`view-exploration` 클릭 없음) 그대로 포기 |
| 공식 뷰 | 결정 화면 공식 뷰에서 간단보기 ↔ 전체작업, 영역 이동 | `Official view` `aria-pressed=true` 유지, 공식 내용 보임, 머리 `Purpose v{p} · Topic v{t}` 같음 |
| 접근 재확인 | 간단보기에서 구성원 제거(epoch) | 프레임 거절 화면(지금 그대로), 모드 영역 독립 자리로 남고 간단보기 유지; 다시 추가되면 간단보기로 다시 그림 |
| 서버 판정 | 쿠키 없음/`full`/`simple`/`bogus`로 `POST /api/submit_workbench` | 구성원: 넷 모두 200·결과; 외부인: 넷 모두 같은 상태·바이트까지 같은 거절 본문; 외부인 `read_topic_workbench` 같음 |
| 한국어 | `ip_locale=ko`(SSR) | `작업 모드: 전체작업`/`작업 모드: 간단보기 · 읽기 전용`, `간단보기로 전환`/`전체작업으로 전환`, 안내·확인 문장·두 버튼 한국어 |
| 정적 검사 | `cargo xtask experience-check` | `work_mode.rs` 포함 0 violations |

</intent-contract>

## Code Map

- 새 `crates/web/src/work_mode.rs`(plan-only, `SCOPE` `Both`): `WorkMode { Full, Simple }`(`Default = Full`, `Serialize`/`Deserialize` — `use_server_cached`용, `tag()` = `full`/`simple`, `from_cookie_fields(fields)` — `UiLocale::from_cookie_fields`(wire `locale.rs:40–49`)와 같은 규칙: 모든 `Cookie` 필드를 `; `로 나눠 첫 `ip_work_mode`만, 알 수 없으면 `Full`), `WORK_MODE_COOKIE = "ip_work_mode"`, `request_work_mode()`(server: `FullstackContext::current()` 요청 `cookie` 헤더 — 확인(HEAD) `i18n.rs:3419–3431` `request_locale`과 같은 모양; 비 server: `Full`), `WorkModeState { chosen: Signal<WorkMode> }`(App), `WorkModeScope { chosen, applies: bool }`(ShellFrame, `simple()` = `applies && chosen() == Simple`), `use_simple_view() -> bool`, `Held { unsent: u32, unconfirmed: u32 }`(+ `Add`), `HeldInputs`(ShellFrame 등록부)·`use_held_input(source)`, 순수 `switch_step(mode, held) -> SwitchStep { To(WorkMode), Ask(Held) }`, 컴포넌트 `WorkModeControl`·`WriteRegion { children }`.
- `crates/web/src/app.rs`(확인(HEAD) 16줄): `request_locale`·`request_identity` 옆에 `let mode = use_server_cached(crate::work_mode::request_work_mode);` + `WorkModeState { chosen: use_signal(|| mode) }` 제공(Router 위 — epoch·라우트 이동과 무관).
- `crates/web/src/app_shell.rs`: `ShellFrame` :82–163 — `WorkModeScope { chosen, applies: identity.is_some() }`와 `HeldInputs` 제공(`TopicContext::provide()` :116 옆, epoch 키 안이라 등록부는 프레임과 함께 죽음); 로그인 가지 :133–146에서 `ContextHeader`가 없을 때(`header.is_none()`) `AreaHeading` 뒤·`{body}` 앞에 `crate::work_mode::WorkModeControl {}` — 로그아웃 가지 :147–155는 그대로. `ShellErrorScreen` `shell-error-retry` :212에 `stays_in_simple: true`. doc :1–13에 모드 한 줄.
- `crates/web/src/context_header.rs`: `ContextHeader` :102–155 — `header` 끝(사실 블록 `if let Some(facts)` 밖, 모든 영역)에 `crate::work_mode::WorkModeControl {}`; `ReadAgain` :158–172·`ContextViews` :176–212의 `ActionControl`에 `stays_in_simple: true`; doc :1–10. 시험 모듈 :244ff(`HeaderHarness` :282)에 모드 행.
- `crates/web/src/controls.rs` `ActionControl` :36–102: 새 prop `#[props(default)] stays_in_simple: bool`(doc: "읽기·이동·보기 바꾸기만 하는 컨트롤; 간단보기에도 남는다"), 함수 첫 줄 `let simple = crate::work_mode::use_simple_view();`, 그 뒤 `if simple && !stays_in_simple { return rsx! {}; }`(설명 문장 `{id}-reason`도 함께 없음). 다른 컨트롤(`InputControl` :109 등)은 바꾸지 않는다 — 입력은 폼·`WriteRegion`이 숨긴다.
- `crates/web/src/form.rs`(확인(HEAD) 4174줄 + 12.22·12.11·12.16·12.17·12.18 확장): `FormToggle` :820–863 그대로(안의 `ActionControl`이 간단보기에서 없어지고 `FormOutcome`은 남음); `FormRegion` :868–889 `hidden: !open || simple` + `"data-work-mode-hidden": simple.then_some("true")`; `FormShell` :936–984 `form`에 같은 `hidden`·표지(따로 선 폼); `FormModel` :1143 — 새 `start: S::Draft`(기본·`reset`·확정 `settle`에서 그 초안이 시작한 값)과 `holds_input()`(Design Notes "보존 입력"); `FormStore` :1480 — `pending(self) -> Held`; `use_form_store_with` :1611 — `crate::work_mode::use_held_input(move || store.pending())` 등록(모든 저장소가 자동으로 — 12.11·12.16·12.17·12.18의 저장소 포함).
- `crates/web/src/section_scroll.rs` :11–181: `scroll_into_view_when_drawn` :11, `scroll_to_location_hash_when_drawn` :22, `reveal_fragment_in_relied_evidence` :162의 "숨겨졌으면 `view-exploration` 클릭" 앞에 `closest('[data-work-mode-hidden]')`이면 드러내지 않고 끝냄; 새 `remember_work_mode(mode: WorkMode)`(쿠키 쓰기 `document::eval` — 이 모듈은 `SCOPE` 밖이라 스크립트 문자열 T3 대상 아님).
- `crates/web/src/home.rs` `TopicHome` :111–316: `open-topic-form` :223을 `WriteRegion`으로 감쌈(그 `hidden: !form_open()`은 그대로 — 화면 모듈에 모드 검사 없음); `use_held_input`(Design Notes "보존 입력"의 홈 규칙). `open-topic-toggle` :202·제출 :242·닫기 :304는 자동으로 없어짐.
- 읽기 컨트롤 표시(`stays_in_simple: true`, 확인(HEAD)): `workspace_nav.rs` `nav-toggle` :306·`sign-out` :487; `locale_switch.rs` `locale-switch` :25; `refusal.rs` `topic-refresh-retry` :71; `topic_frame.rs` `topic-read-again-first` :605; `private_facilitator.rs` `private-facilitator-toggle` :251·`private-facilitator-close` :311(USER-DECISION 3); `materials.rs` `material-{id}-open` :791·`material-{id}-version-{v}` :879; `expert_records.rs` `incoming-expert-requests-retry` :1085. 12.11·12.16·12.20·12.17·12.18의 읽기 컨트롤은 Design Notes "분류 규칙 R"로 V2 첫 작업에서 목록을 만들어 같은 표시를 단다(알려진 후보: 12.20 attention 읽기 재시도, 12.17 `Download JSON`·`Copy JSON`, 12.11 relation-list 선택·필터가 버튼이면 그것, 12.18 S-11·S-12의 읽기 재시도·보기 선택).
- `WriteRegion`으로 감쌀 곳(확인(HEAD), 숨김·마운트 유지): `sharing_preview.rs` — 공유 미리보기 영역 전체(`ChoiceGroup` :903, `share-confirm` :971 포함, 보류 선택 = 보존 입력 등록); `wording_refinement.rs` 편집기 `fieldset` :564(+ 등록); `agreement.rs` 공식화 미리보기 영역(`agreement-preview-opener` :550이 여는 :600–725 — 버튼은 자동으로 없어짐, 영역 내용은 쓰기 단계); `command.rs` `{id}-recovery` 원시 버튼 :385가 18 뒤에도 쓰이면 그 자리(읽기 재시도 :400·`official.rs` :208·:212의 원시 읽기 버튼은 그대로 남김). 12.x 모듈의 `ActionControl`·`FormShell`·`FormRegion` 밖 쓰기 입력·원시 쓰기 버튼은 V2 재고 조사로 같은 처리.
- `crates/web/src/i18n.rs`·`i18n/en.rs`·`i18n/ko.rs`: Design Notes "카탈로그" 키(`// <12.10>`), `EXAMPLES`·`example_index`(18 뒤 마지막 번호 다음부터), 영어 고정 표 시험 `work_mode_english_equals_the_contract_sentences`. `crates/web/src/lib.rs` — `pub(crate) mod work_mode;`.
- `style/tailwind.css`(`@design-components`): Design Notes "클래스". 색·간격은 기존 `--ds-*` 토큰만, 새 수치 없음.
- `xtask/src/experience.rs` `SCOPE` :67(18 뒤): `crates/web/src/work_mode.rs` `Both`. 다른 규칙 변경 없음.
- 시험 하네스: `crates/web/src/test_support.rs` `RoutedApp` :28 — 선택 인자 `mode: Option<WorkMode>`(없으면 제공 안 함 = 전체작업)로 `WorkModeState` 제공, `render_routed_in(path, locale, identity, mode)` plan-only; `a11y_shell_keyflow_tests.rs`(`render_at` :22), `locale_ssr_tests.rs`(`visible_text` :637, `main_of`·`nav_of` — 모드 영역은 그 밖이라 기존 정확 문장 시험은 그대로), `ssr_pipeline_tests.rs`(`serve_api_application` 하네스 :76–93 — 쿠키로 서버 렌더링).
- 새 `crates/server/tests/work_mode_access.rs`(시험 코드만): 상태·포트는 확인(HEAD) `topic_workbench_access.rs`의 준비(`init_app_state`, `MemoryCommitPort`, `handle_open_topic`, `handle_membership`, `actor`)를, 라우터는 `ideapot_server::app_router_with_state(sse_state())`(`lib.rs:65`; `sse_state`·`DIOXUS_PUBLIC_PATH` 임시 디렉터리는 `operational_routes.rs:12–25·:69–78`)를 그대로 따른다; 요청은 `with_request_principal(Some(actor(id)), router.clone().oneshot(request))`(운영 `auth.rs:171`과 같은 감쌈).
- e2e(확인(HEAD) `support.ts` + 12.11–12.18): `routes` :51, `signIn` :273, `openHome` :281, `openTopic` :289, `goToArea` :317(12.11–12.18 뒤 영역 확장), `expectExperienceFloor` :535, `openTopicForm` :579, `form`·`submitForm`·`WORKBENCH_FORMS`, `openPrivatePanel` :919, `loseNextResponse` :2553, `formUnknown`, `commandId`, `noLeaks`, `onlyIds` :2187; 표면별 시드 helper는 각 표면 스펙이 쓰는 것(Design Notes "새 스펙"). `e2e/playwright.config.ts` `testMatch` :5. `e2e/check-helpers.mjs` — 규칙 그대로(새 구조 선택자는 support에만).
- 문서: `README.md` "UI text catalog and locale" :495–512 뒤 새 `### Work mode` 절, :1101 수치, :1169 `existing` 수, 스펙 설명 목록(:1140–1165 근처); `CONVENTIONS.md` "App shell" :192, "Form conventions" :290; `deferred-work.md` 12.10 절(남김이 있을 때만).
- 계약(확인): EXPERIENCE 탐색 구성 "유지되는 것" :99, context-header :140, Interaction Primitives :206·:211, 보기 모드 계약 :226–243, A-M1 :49, UX-3 :349; DESIGN :216·:257·:311; 시안 `s01-workspace-home.html` :124·:161–163·:214(pin 7), `s02-topic-workbench.html` :211–243·:246(pin 7); epic E8 :32, 완료 기준 :41, Decision :67·:74.

## Tasks & Acceptance

**Execution:**

- [ ] **V1 모드 상태·쿠키·모드 영역** `work_mode.rs`(새: `WorkMode`·쿠키 읽기·`WorkModeState`·`WorkModeScope`·`use_simple_view`·`WorkModeControl` — 확인 단계 없이 전환만), `app.rs`, `app_shell.rs`(제공·독립 자리·`shell-error-retry` 표시), `context_header.rs`(자리·`stays_in_simple` 둘), `section_scroll.rs` `remember_work_mode`, `i18n*`(키 전부 — 확인 문장 포함), `lib.rs`, `style/tailwind.css`, `xtask/src/experience.rs` `SCOPE`, `test_support.rs`. 시험: Design Notes "시험" V1 줄. -- 모드가 보이고 바뀌고 기억되는 경로를 먼저 세운다(아직 아무것도 숨기지 않음).
- [ ] **V2 간단보기 게이트** `controls.rs`(`stays_in_simple`·간단보기 early return), `form.rs`(`FormRegion`·`FormShell` 숨김·표지), `work_mode.rs` `WriteRegion`, `section_scroll.rs` 드러내기 막음, `home.rs` 폼 영역, 읽기 컨트롤 표시(Code Map 목록 + 12.x 재고), `WriteRegion` 감싸기(Code Map 목록 + 12.x 재고). 첫 작업: Design Notes "재고 조사"의 명령으로 목록을 만들어 Implementation Notes에 표로 적는다(파일·id·분류·근거). -- 공용 컨트롤 한 곳에서 모든 표면에 적용; 표면 코드는 표시만.
- [ ] **V3 편집 중 전환** `form.rs`(`FormModel::start`·`holds_input`, `FormStore::pending`, `use_form_store_with` 등록), `work_mode.rs`(`Held`·`HeldInputs`·`use_held_input`·`switch_step`·확인 영역·포커스), `home.rs`·`sharing_preview.rs`·`wording_refinement.rs`(+ 12.x 재고의 저장소 밖 입력) 등록. -- 실제 보존 상태를 알리고 고르게 한다.
- [ ] **V4 서버 접근 시험** `crates/server/tests/work_mode_access.rs`(새). -- 모드가 서버 판정을 바꾸지 않음을 HTTP 경계에서.
- [ ] **V5 e2e·문서** `e2e/support.ts`(Design Notes "e2e helper"), `e2e/work-mode.spec.ts`(새, 테스트 5개), `e2e/playwright.config.ts` `testMatch`, `README.md`(새 `### Work mode` 절: 시작값·쿠키 속성·전환이 제자리·숨기되 남김·확인 단계·서버가 모드를 모름·로그아웃 프레임엔 없음; :1101·:1169 수치; 새 스펙 설명), `CONVENTIONS.md`("App shell"에 모드 영역 자리·`WorkModeScope`; "Form conventions"에 `stays_in_simple` 분류 규칙 R·`WriteRegion`·`use_held_input` — 새 표면·컨트롤이 지켜야 할 규칙으로), `deferred-work.md`(Design Notes "남김"이 생길 때만). -- 모든 새 동작을 e2e로 단언하고 문서를 맞춘다.

**Acceptance Criteria:**

- Given 쿠키 없는 브라우저(넓은 폭 또는 390px 모바일), when 아무 로그인 화면을 열면, then 서버 렌더링부터 `Work mode: Full work`와 `Switch to simple view`가 보이고 모든 쓰기 컨트롤이 있으며, 폭을 바꿔도 모드가 바뀌지 않는다.
- Given 간단보기, when S-01..S-12(홈·개요·근거와 주장과 자료·보조 패널·공유 미리보기·이해와 입장·결정·개념·영향·산출물과 전달·고객 중계·설정)를 차례로 열면, then 각 화면의 쓰기 컨트롤 수집이 빈 목록이고(같은 화면을 전체작업에서 수집하면 그 화면의 여는 버튼이 들어 있음 — 양성 대조) 모드 영역의 안내 문장이 보이며 두 모드 모두 경험 바닥을 통과한다.
- Given 입력 중인 폼 둘과 결과 불명 요청 하나, when 간단보기로 바꾸려 하면, then 수와 보존 상태를 정확한 문장으로 말하고, 머물면 아무것도 바뀌지 않으며, 두고 바꾼 뒤 돌아오면 같은 폼이 같은 입력으로 열려 있고 결과 불명 요청이 같은 command id로 한 번만 확정된다.
- Given 결정 화면의 공식 뷰, when 모드를 오가고 영역·사안·홈을 옮기면, then URL·버전 줄·`Official view` 선택·패널 열림이 그대로이고 모드도 그대로다.
- Given `crates/server/tests/work_mode_access.rs`, when 실행하면, then 쿠키 넷 모두에서 구성원 명령은 성공하고 외부인 명령·읽기는 바이트까지 같은 거절이다(실행 시험 수 ≥ 1).
- Given PG·Turso compose e2e, when 전체를 돌리면, then 스택마다 Design Notes "수치"의 전체 수가 통과하고 기존 스펙은 바뀌지 않았다.
- Given `cargo xtask experience-check`·`--self-test`·`verify`, fmt, clippy(서버·wasm), when 실행하면, then `0 violations`·ALL GUARDS PASSED·경고 0이다.

## Implementation Notes

## Plan Change Log

- 2026-11-15 계획 결정: 사용자 승인 — USER-DECISION DEFAULTS 1–14를 쓰인 그대로 채택한다(모드 영역 자리, 기본 거부 게이트, 보조 패널 여닫기 남김, 미리보기 통째 숨김, 결과 불명 요청은 전체작업에서만 확인, 남은 것이 있을 때만 확인 단계, 클라이언트가 쓰는 `ip_work_mode` 쿠키, 탭 맞춤 없음, 링크 문구 그대로, 로그아웃·표시 언어 남김, 읽음 표시·알림 설정 숨김, 브라우저 단위 기억, 새 스펙 하나 +1/+5/+1, 위험 `high`).
- 2026-11-15 계획 결정: 사용자 — 위험 `high` 확정. 계획 단계 STOP 없음(B1–B3는 빌드 중 발견될 때만의 조건으로 그대로 둔다). 의존 이름(12.11·12.16·12.20·12.17·12.18)의 재확인은 그 엔트리들이 커밋된 뒤 빌드 시작 때 한다.

## Review Triage Log

## Design Notes

**상태와 쿠키.** 모드는 두 층이다. `App`의 `WorkModeState.chosen`(브라우저 선택 — 수화 때 `use_server_cached`로 서버와 같은 값, 이후 클라이언트 신호)과 `ShellFrame`의 `WorkModeScope { chosen, applies }`(로그인한 프레임에서만 적용). 컨트롤·폼은 `use_simple_view()`만 부른다 — 제공자가 없으면(시험·로그아웃) `false`.

```rust
// work_mode.rs (모양만)
pub(crate) fn use_simple_view() -> bool {
    try_use_context::<WorkModeScope>().is_some_and(|scope| scope.applies && (scope.chosen)() == WorkMode::Simple)
}
// 전환: chosen.set(next); crate::section_scroll::remember_work_mode(next); focus_element_when_settled("work-mode-switch")
```

쿠키 쓰기 스크립트(`remember_work_mode`): `document.cookie = 'ip_work_mode=' + tag + '; Path=/; Max-Age=31536000; SameSite=Lax' + (location.protocol === 'https:' ? '; Secure' : '');` — 값은 `WorkMode::tag()`의 두 토큰뿐(입력 없음). 탭끼리 즉시 맞추지 않는다(USER-DECISION 8).

**자리와 마크업(`WorkModeControl`).** 사안 표면은 `header.context-header`의 마지막 자식, 그 밖의 로그인 화면은 `app-content` 안 `ContextHeader`/`AreaHeading` 자리 다음·`#main-content` 앞(독립 — `data-component="context-header"` 없음; 12.5의 "거절 화면에 context-header 0개" 단언 유지). 페이지마다 하나.

```
div#work-mode.work-mode [role=group][aria-label=WorkModeLabel]
  p#work-mode-state.work-mode__state [role=status]   WorkModeFull | WorkModeSimple
  (간단보기) p#work-mode-note.work-mode__note        WorkModeSimpleNote
  ActionControl#work-mode-switch Secondary stays_in_simple
      label WorkModeToSimple | WorkModeToFull; 간단보기: described_by "work-mode-note"
      묻는 동안: expanded Some(true), controls "work-mode-confirm"
  (묻는 동안) section#work-mode-confirm.work-mode__confirm [aria-label=WorkModeAskLabel]
      FeedbackMessage#work-mode-unsent Warning   (unsent > 0)
      FeedbackMessage#work-mode-unconfirmed Warning (unconfirmed > 0)
      div.action-row: ActionControl#work-mode-keep Primary WorkModeKeep · ActionControl#work-mode-stay Secondary WorkModeStay
```

묻는 상태(`asking: Signal<bool>`)는 `WorkModeControl`의 지역 상태다(서버 요청·`spawn` 없음 — 화면보다 오래 사는 작업이 없다). 수는 묻는 동안에만 등록부를 읽는다(그동안 입력이 바뀌면 문장이 따라 바뀜; 묻지 않을 때 머리가 키 입력마다 다시 그려지지 않게). `#work-mode-switch`를 다시 누르면 `Stay`와 같다. `Stay` → `asking=false`, 포커스 `#work-mode-switch`. `Keep` → `To(Simple)` 적용(쿠키 포함), 포커스 `#work-mode-switch`. 자리 이동(사안 목록이 늦게 와서 독립 자리 → header)은 새 인스턴스라 묻는 상태를 버린다(머물기와 같음).

```rust
pub(crate) enum SwitchStep { To(WorkMode), Ask(Held) }
pub(crate) fn switch_step(current: WorkMode, held: Held) -> SwitchStep {
    match current {
        WorkMode::Simple => SwitchStep::To(WorkMode::Full),
        WorkMode::Full if held.unsent == 0 && held.unconfirmed == 0 => SwitchStep::To(WorkMode::Simple),
        WorkMode::Full => SwitchStep::Ask(held),
    }
}
```

**분류 규칙 R(`stays_in_simple`).** 컨트롤이 간단보기에 남는 것은 (a) 누름이 무언가를 기록하는 서버 함수를 보내지 않고(읽기 `read_*`·`list_*`·`load_*` 또는 없음) (b) 기록을 보내기 위한 단계를 열거나 준비하거나 확정하지 않을 때만이다. 남음: 읽기 토글(자료 열기·닫기, 버전 열기, 보조 패널 열기·닫기, nav 열기), 콘텐츠 뷰 선택, `Read again`·실패한 읽기의 재시도, 로그아웃, 표시 언어, 이미 화면에 있는 바이트의 내려받기·복사, 모드 전환. 숨김: 모든 폼 여는 버튼·제출·닫기, 미리보기 여는 버튼(공식화·공유·전달·온라인 미리보기), 확인/유지 쌍(철회·공유 중지), `Use this answer`·`Ask again`·`Ask AI about this objection`·`Open private session`·`Resume session`·`Clear selected objection`, 결과 불명 재시도·복구, 다시 가져오기, 읽음 표시, 설정 변경. 판단이 갈리면 숨김(기본 거부 — 잊은 쓰기 버튼은 자동으로 숨는다). 이 규칙을 CONVENTIONS "Form conventions"에 적는다.

**재고 조사(V2 첫 작업, 18 뒤 파일에서).** (1) `ActionControl {` 사이트 전부를 위 규칙으로 분류(남김만 표시); (2) `ActionControl` 아닌 원시 `button {`·`input {`·`textarea {`·`select {`·`form {`(제품 모듈, 보존하는 이전 세대 모듈 제외 — `components/`·`workbench.rs`의 이전 세대 `WorkbenchForm` 필드처럼 화면에서 안 쓰는 것은 근거와 함께 제외) — 쓰기면 `WriteRegion`으로 감싸고, 읽기면 그대로; (3) `InputControl`·`SelectControl`·`ChoiceGroup`·`FileControl`이 `FormShell`·`FormRegion` 밖에 있으면 `WriteRegion`(읽기 필터면 그대로 + e2e 허용 목록); (4) 렌더링·effect가 스스로 보내는 기록 명령(누름 없이) — 있으면 STOP B2; (5) `FormStore` 밖에서 입력을 들고 있는 상태(홈 폼, 문구 다듬기, 공유 선택, 12.x의 같은 것) — `use_held_input` 등록. 명령: `rg -n 'ActionControl \{' crates/web/src`, `rg -n '^\s*(button|input|textarea|select|form) \{' crates/web/src --glob '!**/*tests*' --glob '!components/**'`, `rg -n '(InputControl|SelectControl|ChoiceGroup|FileControl) \{' crates/web/src`, `rg -n 'use_effect|use_resource' crates/web/src` 중 `#[server]` 쓰기 함수 호출. 결과 표를 Implementation Notes에.

**보존 입력(`holds_input`·`pending`·등록부).** `FormModel::holds_input()`은 "구성원이 이 양식의 초안을 시작한 값에서 바꿨다": `FOLLOWS_READ` 종류는 `!following`(첫 손댐이 고정 — 고정 뒤 같은 값으로 되돌려도 입력으로 셈, 보수적), 그 밖은 `draft != start`(`start`는 기본값, `reset` 뒤 기본값, 확정 뒤 `S::after_success(previous)` — 그래서 `after_success`가 남긴 값은 입력이 아님). `FormStore::pending()`은 슬롯마다 `unsettled()`이면 `unconfirmed += 1`, 아니고 `holds_input()`이면 `unsent += 1`(한 양식은 한쪽에만). 등록부 `HeldInputs`는 `Signal<Vec<(u64, Callback<(), Held>)>>`; `use_held_input(source)`는 마운트 때 등록하고 `use_drop`으로 지운다(제공자 없으면 아무것도 안 함). 홈: `unconfirmed` = `submitting || outcome == Some(Unknown)`, 아니면 `unsent` = 제목·목적 중 하나라도 비어 있지 않음. 공유 미리보기: 미리보기가 열려 있으면 `unsent` 1(선택이 입력). 문구 다듬기: 편집기 값이 시작한 값과 다르면 1, 보내는 중·불명이면 `unconfirmed`. 12.x 저장소 밖 상태는 같은 뜻으로.

**클래스(`@design-components`, 토큰만).** `.work-mode`(flex, wrap, 간격·정렬은 `context-views`·`freshness`와 같은 토큰), `.work-mode__state`(시안 `.mode` — `control-border` 테두리·작은 반경·안쪽 여백, 콘텐츠 뷰 선택 모양과 다름), `.work-mode__note`(한 줄 전체), `.work-mode__confirm`(한 줄 전체, grid 간격), `.write-region { display: contents }`·`.write-region[hidden] { display: none }`(`display: contents`가 UA `[hidden]`을 덮지 않게). `WriteRegion`은 `div.write-region[hidden?][data-work-mode-hidden?]`.

**카탈로그(`// <12.10>`, 정확 문장).**

| 키 | 영어 | 한국어 |
|---|---|---|
| `WorkModeLabel` | Work mode | 작업 모드 |
| `WorkModeFull` | Work mode: Full work | 작업 모드: 전체작업 |
| `WorkModeSimple` | Work mode: Simple view · read-only | 작업 모드: 간단보기 · 읽기 전용 |
| `WorkModeToSimple` | Switch to simple view | 간단보기로 전환 |
| `WorkModeToFull` | Switch to full work | 전체작업으로 전환 |
| `WorkModeSimpleNote` | Simple view is read-only: you can read, change the content view, move between topics and areas and open details. To write, state a position or raise an objection, choose “Switch to full work”. | 간단보기는 읽기 전용입니다. 읽기, 콘텐츠 뷰 바꾸기, 사안·영역 이동, 상세 열기만 할 수 있습니다. 쓰기·표명·이의 제기가 필요하면 “전체작업으로 전환”을 직접 선택하세요. |
| `WorkModeAskLabel` | Before switching to simple view | 간단보기로 전환하기 전에 |
| `WorkModeUnsent { forms: u32 }` | {forms} form(s) have input you have not sent. Simple view hides them and keeps the input until you switch back to full work. It is not saved: refreshing the page, or going to another topic or the home page, loses it. | 보내지 않은 입력이 있는 양식이 {forms}개 있습니다. 간단보기는 양식을 숨기고 전체작업으로 돌아올 때까지 입력을 그대로 둡니다. 저장되지는 않으므로 페이지를 새로 고치거나 다른 사안·공간 홈으로 가면 사라집니다. |
| `WorkModeUnconfirmed { requests: u32 }` | {requests} sent request(s) have no confirmed result yet. You can see their result and send them again only in full work. | 보낸 요청 {requests}개의 결과가 아직 확인되지 않았습니다. 결과 확인과 다시 보내기는 전체작업에서만 할 수 있습니다. |
| `WorkModeKeep` | Switch and keep the input | 입력을 두고 전환 |
| `WorkModeStay` | Stay in full work | 전체작업에 머물기 |

"저장되지 않음"·"새로 고침"은 EXPERIENCE :211("실제 보존 상태와 저장/보류/전환 취소 중 가능한 행동을 알리고")이 요구하는 사실이라 E6의 저장·전송 용어 금지(`Reload …`·`Retry …`·`Read at` 같은 기술 문구)와 충돌하지 않는다 — 문장은 기술 용어가 아니라 구성원이 할 행동을 말한다. 문장의 "다른 사안·공간 홈"은 사실이다: 폼 상태는 사안 프레임(사안마다)·홈 화면 컴포넌트가 가진다.

**시험(`web` 단위·SSR, 영어·한국어; 가드 = 그 줄을 지우면 실패).**
- V1 `work_mode.rs`: `the_mode_cookie_is_read_from_every_field_first_match_wins_unknown_is_full`(없음·`full`·`simple`·`bogus`·`x_ip_work_mode=simple`·두 필드·앞이 이김); `the_mode_tag_round_trips`; `switch_step_asks_only_when_something_is_held`(Full+0 → To(Simple), Full+unsent → Ask, Full+unconfirmed → Ask, Simple+held → To(Full)). `context_header.rs`: `the_header_shows_the_work_mode_on_every_area`(사실 있는/없는 네 화면과 프레임 밖 영역 모두 `#work-mode` 하나, 상태·버튼 이름; 간단보기 하네스에서 안내·`aria-describedby`; 콘텐츠 뷰 그룹과 다른 이름). `a11y_shell_keyflow_tests.rs`: `the_work_mode_region_is_outside_main_once_per_page`(홈·없는 경로·거절 사안·사안 개요: `id="work-mode"` 정확히 1, `<main` 앞·`#main-content` 앞, 홈·거절에서는 `data-component="context-header"` 안이 아님); `the_signed_out_frame_has_no_work_mode`(`/login` 신원 없음·있음, 쿠키 `simple` 하네스에서도 `Sign in` 있음 — 양성 대조: 로그인 홈엔 있음). `ssr_pipeline_tests.rs`: `the_mode_cookie_selects_the_server_rendered_mode`(`ip_work_mode=simple` → `Work mode: Simple view · read-only`, `ip_work_mode=bogus`·없음 → `Work mode: Full work`, `ip_locale=ko; ip_work_mode=simple` → 한국어 문장). `locale_ssr_tests.rs`: `the_work_mode_region_renders_korean`(두 모드 + 확인 영역 두 문장·두 버튼 정확 문장, 영어 값 없음). `i18n.rs`: `work_mode_english_equals_the_contract_sentences`(위 표 영어 그대로).
- V2 `controls.rs`: `a_write_control_is_not_drawn_in_the_simple_view`(Simple+applies → 버튼·`{id}-reason` 없음; Full → 있음 — 양성 대조); `reading_controls_stay_in_the_simple_view`(`stays_in_simple` → 있음); `the_sign_in_screen_keeps_its_controls_whatever_the_mode`(applies=false + Simple → 있음). `form.rs`: `an_open_form_is_hidden_but_kept_in_the_simple_view`(열린 `FormRegion` → `hidden`·`data-work-mode-hidden`, 자식 입력 값 그대로 렌더, 여는 버튼 없음, `FormOutcome` 문장 남음; Full → 보임); `a_standing_form_is_hidden_but_kept_in_the_simple_view`(`FormShell` 같은 것); `work_mode.rs`: `a_write_region_is_hidden_but_mounted`. `section_scroll.rs`: `a_target_hidden_by_the_simple_view_does_not_switch_the_content_view`(세 스크립트 문자열에서 `data-work-mode-hidden` 확인이 `view-exploration` 클릭보다 앞). `a11y_shell_keyflow_tests.rs`: `the_home_offers_no_topic_form_in_the_simple_view`(`Open a topic` 없음, `#open-topic-form`이 `hidden` `write-region` 안에 그대로 렌더, `Your topics` 있음; 전체작업 하네스 — 양성 대조). `locale_ssr_tests.rs`: 간단보기 사안 개요 SSR — `main` 안 `<button` 0개(읽기 컨트롤만 있는 상태 기준; 12.20 "Mark as read" 없음 — 양성 대조: 전체작업은 있음).
- V3 `form.rs`: `held_input_counts_only_what_the_member_changed`(가지마다 따로: 손대지 않은 일반 종류 false, 입력 true, 시작값으로 되돌림 false; FOLLOWS_READ 손대지 않음 false, 고정 뒤 true; `after_success`가 값을 남기는 시험 종류(:3475 `DocDraft` 모양)의 확정 뒤 false; `reset` 뒤 false); `a_request_without_a_known_result_is_counted_as_unconfirmed_not_as_input`(`retry.pending`·`retry.unknown`·`uploading` 각각 → unconfirmed 1·unsent 0); `a_store_adds_up_its_slots`(슬롯 셋 → 합). `work_mode.rs`: `the_registry_forgets_a_source_that_is_dropped`(하네스에서 등록 컴포넌트를 내렸다 → 합 0); `switching_with_held_input_asks_first_and_stay_changes_nothing`(VirtualDom 이벤트 — `dioxus-html` serialize 선례: 확인 영역·두 문장·포커스 대상 id, `Stay` 뒤 모드 Full); `keep_switches_and_the_forms_come_back_on_full_work`(`Keep` → Simple, 폼 `hidden`, 다시 전환 → 같은 값·열림).

**서버 접근 시험(`crates/server/tests/work_mode_access.rs`).** 한 `#[test]`(runtime 직접 — `operational_routes.rs`처럼 `DIOXUS_PUBLIC_PATH` 설정·정리). 소유자·구성원·외부인, 소유자가 연 사안, 구성원 추가(`topic_workbench_access.rs` 준비 그대로). 쿠키 `[None, "ip_work_mode=full", "ip_work_mode=simple", "ip_work_mode=bogus"]`마다: 구성원 `POST /api/submit_workbench`(`content-type: application/json`, 본문 `{"request": WorkbenchCommandWire}` — `RecordClaim` 같은 단순 행동, 쿠키마다 새 command id) → 200, 본문이 `WorkbenchResultWire`로 풀림, 그 뒤 소유자 읽기에 넷 모두 기록됨; 외부인 같은 명령 → 상태·본문 바이트가 넷 모두 같고 첫 것(쿠키 없음)과 같음; 외부인 `POST /api/read_topic_workbench` → 같음. 경로 `/api/{함수 이름}`은 e2e(`/\/api\/open_topic(?!_)/`)가 보이는 모양이다 — 구성원 200이 경로의 양성 대조. 시험 수가 0이면(기능 cfg로 빠짐) 실패로 본다.

**e2e helper(`support.ts` 먼저, 스펙은 helper만).**

| helper | 뜻 |
|---|---|
| `workMode(page)` | `#work-mode`(모드 영역 — 사안 표면은 header 안, 그 밖은 독립) |
| `workModeState(page)`·`workModeNote(page)` | `#work-mode-state`·`#work-mode-note` |
| `workModeSwitch(page)` | `workMode(page).locator("#work-mode-switch")`(이름은 모드에 따라 `Switch to simple view`/`Switch to full work` — 단언은 정확 이름으로) |
| `switchToSimpleView(page, { held?: "keep" \| "stay" })` | 버튼을 누르고, 확인이 보이면 `held`대로(없는데 확인이 보이면 실패), 결과 상태 줄·포커스(`#work-mode-switch`)를 기다림 — `held: "stay"`면 확인이 사라지고 Full 그대로임을 기다림 |
| `switchToFullWork(page)` | 누르고 `Work mode: Full work`·포커스 기다림(묻지 않음 — 확인 영역 0개 단언) |
| `workModeConfirm(page)` | `#work-mode-confirm`, 안의 `#work-mode-unsent`·`#work-mode-unconfirmed` |
| `READ_ONLY_CONTROLS`·`isReadOnlyControl(name)` | 간단보기에 남는 정확 이름: `Switch to full work`, `Open navigation`, `Sign out`, `한국어로 보기`, `Read again`, `Exploration view`, `Official view`, `Private questions`, `Close private questions`, `Open material`, `Close material`, `Open version ${n}`(정수 n의 정확 문장), `Try again`, `Retry topic refresh`, `Retry expert requests` + V2 재고의 12.11–12.18 읽기 컨트롤 이름(예: 12.20 attention 읽기 재시도, 12.17 `Download JSON`·`Copy JSON`) |
| `writeControls(scope)` | `scope` 안 `button`·`input:not([type=hidden])`·`select`·`textarea` 중 조상(자기 포함)에 `[hidden]`·`display:none`이 없는 것(닫힌 `details` 안은 **센다** — 접힌 상세 안의 쓰기 버튼도 잡음)의 이름(버튼: 공백 정리한 `textContent`; 입력: 첫 `label`의 텍스트, 없으면 `aria-label`) 중 `isReadOnlyControl`이 아닌 것의 정렬된 목록 |
| `cookieOf(page, name)` | `page.context().cookies()`에서 그 이름 |

`writeControls` 양성 대조(새 스펙 테스트 2 안): 간단보기의 `main`에 `button`("Planted write")을 심으면 목록이 `["Planted write"]`, `hidden` 부모 안에 심으면 `[]`, 닫힌 `details` 안에 심으면 `["Planted write"]`.

**새 스펙 `e2e/work-mode.spec.ts`(테스트 5개, `tracer_owner`·`tracer_observer`(+ 표면 시드가 요구하는 계정), 영어, 시간 대기 없음; 상태마다 `expectExperienceFloor(workMode(page))`와 그 화면의 지금 바닥 호출 범위(같은 `exclude`)).**
1. `work mode starts in full work at every width and on a phone, changes only by the explicit switch and is remembered by the browser` — 새 컨텍스트 390×844 `isMobile`·`hasTouch`: 홈 `Work mode: Full work`·`Switch to simple view` 보임(nav 접힘 상태에서)·`Open a topic` 있음; 1440 ↔ 390 바꿔도 그대로; 전환 → 상태·안내 정확 문장, 포커스 `#work-mode-switch`(`Switch to full work`), 문서 요청 0(`page.on("request")` 문서 유형 수 그대로)·URL 같음; `cookieOf` — 값 `simple`, path `/`, sameSite `Lax`, httpOnly false, 만료 > 지금+300일; 새로 고침 → 수화 전 HTML(`page.content()` 첫 응답 — `waitForResponse` 문서 본문)에 `Work mode: Simple view · read-only`가 있고 `Open a topic` 없음; 같은 컨텍스트 새 탭 → 간단보기; 다른 컨텍스트 → 전체작업; 로그아웃 → `/login`에 모드 영역 0·`Sign in` 있음 → 다시 로그인 → 간단보기; `ip_work_mode=bogus` 쿠키 컨텍스트 → 전체작업; 간단보기에서 1440 ↔ 390 → 그대로.
2. `simple view on the home, the overview and the main-flow areas leaves only reading and points to full work, and full work brings every control back` — 시드(근거·주장·자료·이해·결정·공유할 문답 하나 — 각 표면 스펙의 시드 helper). 전체작업에서 표면마다 `writeControls` 양성 대조(아래 표의 여는 버튼 포함); 간단보기에서 S-01 홈, 개요, 근거와 주장(S-02+S-05: 자료 열기·버전 열기는 됨, 그 본문 보임), 보조 패널 S-03(`openPrivatePanel` — 지난 답 보임, `writeControls(privatePanel)` `[]`), 공유 미리보기 S-04(전체작업에서 열고 → 전환 확인 `Keep` → 미리보기 0 보임 → 돌아오면 같은 선택), 이해와 입장(S-07), 결정(S-08)마다 `writeControls(page.locator("body"))` `[]`, `workModeNote` 정확 문장, 요약(`contextSummary`) 보임, `goToArea`로 이동(모드 유지), 바닥 통과; 위의 심기 양성 대조; 끝에 전체작업 → 각 여는 버튼 다시 보임.
3. `simple view on the other areas and the settings leaves only reading and points to full work` — 개념(S-06, 12.11 시드), 영향(S-09, 12.16 시드), 산출물과 전달(S-10 두 화면, 12.17 시드), 고객 중계(S-11), 설정(S-12, 12.18 시드) — 테스트 2와 같은 단언(전체작업 양성 대조 → 간단보기 `[]`·안내·요약·바닥), 관계 선택·영향 링크·초안 선택 같은 읽기 이동이 간단보기에서 됨.
4. `switching while editing says what is kept, can be cancelled, and full work brings back the open forms, their input and the request whose result was lost` — 근거와 주장: `Record a claim` 열고 본문 입력, `Revise purpose` 입력, `Propose invariant` `loseNextResponse` → `formUnknown`; `Switch to simple view` → `workModeConfirm` 정확 문장 `2 form(s) have input you have not sent. …`·`1 sent request(s) have no confirmed result yet. …`, 포커스 `Stay in full work`, 모드 그대로·쿠키 그대로; `Stay` → 확인 0·폼·값 그대로·포커스 스위치; 다시 → `Keep` → 간단보기, `writeControls` `[]`, 개요로 이동·돌아옴; `Switch to full work` → 확인 0, 세 폼 열림·같은 값·`formUnknown`; 같은 제출 → `commandId` 같음·같은 요청 본문·기록 하나; 홈에서도: 제목만 입력 → 전환 → `1 form(s) …` → `Keep` → 돌아오면 같은 제목. 손대지 않은 열린 폼만 있을 때 → 묻지 않고 바로 전환(확인 0).
5. `switching keeps the place, the versions and the official view, and moving between areas, topics and the home keeps the mode` — 결정 화면에서 `openOfficialView` → 버전 줄(`topicLine`) 값 기록 → 간단보기 → URL·`topicLine`·`Official view` `aria-pressed=true`·공식 내용 보임 그대로, `html[data-client-ready]` 그대로; 영역 셋 이동·다른 사안·홈 → 간단보기 그대로; 전체작업 → 그대로; `noLeaks`/`onlyIds`로 모드 영역(`workMode(page)` innerHTML)에 UUID·사안 id 없음; 거절 화면(접근 없는 사안 id)에서 모드 영역 HTML이 없는 사안 id의 것과 같음.

| 표면 | 전체작업 양성 대조(정확 이름, 그 표면 시드에 있음) |
|---|---|
| S-01 홈 | `Open a topic` |
| 개요 | 12.20 `Mark as read`(시드에 attention 항목이 있을 때 — 없으면 이 행은 양성 대조 없이 `[]`만, Notes에 적음) |
| 근거와 주장·S-05 | `Record a claim`, `Register a material` |
| S-03 | `Write a private insight`(또는 세션이 없으면 `Open private session`) |
| S-04 | `Share`(미리보기 열린 동안) |
| S-07 | `Check your understanding`, `Record your stance` |
| S-08 | `Propose a decision wording` 또는 `Record your statement` |
| S-06·S-09·S-10·S-11·S-12 | 각 표면 계획의 주 여는 버튼(12.11·12.16·12.17·12.18 plan-only — V5 시작 때 커밋에서 정확 이름) |

**e2e 이전.** 없음 — 모드 기본값이 전체작업이라 기존 스펙은 그대로다. 확인할 것(V5): 모드 영역은 `main` 밖이라 `main.getByRole("button")` 0개(experience-tracer :29)·거절 화면 `contextHeader` 0개(app-shell :136·:153)·`body` innerText/ariaSnapshot 비교(app-shell :157, experience-tracer :33 — 거절과 없는 사안의 모드 영역이 같음)·nav의 정확 문장(locale SSR `nav_of`)·홈 `main` 정확 문장은 그대로 통과해야 한다. 하나라도 바뀌어야 하면 STOP하고 그 단언과 이유를 Notes에.

**수치.** 12.17 뒤 77 files / 230 tests / `existing` 76. 12.18이 그 계획의 +f/+t/+e를 더한 뒤(빌드 순서 **18 → 10**), 이 엔트리는 **+1 file / +5 tests / `existing` +1**: 결과 `78+f files / 235+t tests / existing 77+e`(12.18이 +1/+N/+1이면 79/235+N/78). V5 시작 때 README :1101·:1169의 실제 수(18 뒤)에 +1/+5/+1을 더해 적는다.

**남김(deferred-work, 생기면 12.10 절).** (a) 탭끼리 모드 즉시 맞춤 없음(USER-DECISION 8). (b) 간단보기 기본 보기 예산 보고 없음(예산 측정 조건이 전체작업). (c) 링크 문구는 모드와 무관(USER-DECISION 9) — 내부 사용 뒤 다시 볼 것.

**규모.** `oversized`. 예상: Rust 약 900–1,300줄(새 모듈 하나와 시험, 공용 컨트롤·폼 확장, 표시 약 15–30곳, 감싸기 3–8곳), 서버 시험 약 200줄, e2e support 약 150줄 + 새 스펙 약 450줄, 문서.

## Verification

메인 검증자가 배치 끝마다 실행한다. cargo는 한 번에 하나, `CARGO_TARGET_DIR`은 환경 그대로, 대상을 이름으로(넓은 `cargo test -p ideapot-server` 금지).

**Commands:**
- V1–V4 뒤 각각: `cargo check -p ideapot-web --features server --all-targets` 과 `cargo check -p ideapot-web --features web --target wasm32-unknown-unknown` — 성공.
- V1: `cargo test -p ideapot-web --features server --lib -- work_mode context_header app_shell a11y_shell_keyflow ssr_pipeline locale_ssr i18n` — 통과; `cargo xtask experience-check` — `work_mode.rs` 포함 `0 violations`.
- V2: `cargo test -p ideapot-web --features server --lib -- controls form work_mode section_scroll home a11y_shell_keyflow locale_ssr topic_screen materials private_facilitator sharing_preview wording_refinement agreement` — 통과; 그 뒤 `cargo test -p ideapot-web --features server --lib` — 통과(앞 엔트리 시험 전부; 수치를 Notes에 — 기본 거부가 다른 화면 시험을 깨면 그 컨트롤을 규칙 R로 다시 분류하거나, 시험이 간단보기를 쓰지 않으므로 깨질 수 없다는 점을 확인한다); `cargo xtask experience-check` — `0 violations`.
- V3: `cargo test -p ideapot-web --features server --lib -- form work_mode home sharing_preview wording_refinement locale_ssr` — 통과.
- V4: `cargo test -p ideapot-server --test work_mode_access` — `running 1 test`·`1 passed`(0이면 실패).
- V5: `cargo test -p ideapot-web --features server --lib` — 통과; `cargo xtask experience-check --self-test` — exit 0; `cargo xtask experience-check` — `0 violations`; `cargo xtask verify` — ALL GUARDS PASSED; `cargo fmt --check`; `cargo clippy --workspace --all-targets --features ideapot-adapters/pg,ideapot-adapters/turso -- -D warnings`; `cargo clippy -p ideapot-web --features web --target wasm32-unknown-unknown -- -D warnings` — 경고 0; `npm --prefix e2e run check:helpers` 과 `npm --prefix e2e run check:helpers:self-test` — 통과; 구조 선택자 확인 `rg -n '#work-mode|work-mode-|ip_work_mode|data-work-mode-hidden|write-region' e2e/*.spec.ts` — 0줄(모두 `support.ts`); `rg -n 'stays_in_simple' crates/web/src` — Implementation Notes 재고 표의 남김 행과 같은 수; PG·Turso compose(README :1212–1235 절차, 새 프로젝트 이름) — 스택마다 "수치"의 전체 수 `passed`, 실패 0.
- 가드 제거 검사(V1–V3, 하나씩 지우고 실패 확인 뒤 복원, 실패한 시험 이름을 Notes에): (1) `from_cookie_fields`의 첫 일치만 → 마지막 일치로 → `the_mode_cookie_is_read_from_every_field_first_match_wins_unknown_is_full`; (2) 알 수 없는 값 → `Simple` → 같은 시험; (3) `ActionControl`의 간단보기 early return 제거 → `a_write_control_is_not_drawn_in_the_simple_view`; (4) `!stays_in_simple` 조건 제거 → `reading_controls_stay_in_the_simple_view`; (5) `use_simple_view`의 `applies` 제거 → `the_sign_in_screen_keeps_its_controls_whatever_the_mode`·`the_signed_out_frame_has_no_work_mode`; (6) `FormRegion`의 `|| simple` 제거 → `an_open_form_is_hidden_but_kept_in_the_simple_view`; (7) `FormShell`의 `hidden` 제거 → `a_standing_form_is_hidden_but_kept_in_the_simple_view`; (8) `WriteRegion`을 `if !simple { children }`(언마운트)로 → `a_write_region_is_hidden_but_mounted`; (9) 스크립트의 `data-work-mode-hidden` 확인 제거 → `a_target_hidden_by_the_simple_view_does_not_switch_the_content_view`; (10) `holds_input`에서 `FOLLOWS_READ` 가지 제거(늘 `draft != start`) → `held_input_counts_only_what_the_member_changed`(FOLLOWS_READ 행); (11) `settle` 확정에서 `start` 갱신 제거 → 같은 시험(`after_success` 행); (12) `pending`에서 `unsettled` 먼저 보기 제거 → `a_request_without_a_known_result_is_counted_as_unconfirmed_not_as_input`; (13) `switch_step`의 Ask 가지 제거 → `switch_step_asks_only_when_something_is_held`·`switching_with_held_input_asks_first_and_stay_changes_nothing`; (14) `use_held_input`의 `use_drop` 제거 → `the_registry_forgets_a_source_that_is_dropped`; (15) `ContextHeader`의 `WorkModeControl`을 사실 블록 안으로 → `the_header_shows_the_work_mode_on_every_area`; (16) 독립 자리를 `{body}` 뒤로 → `the_work_mode_region_is_outside_main_once_per_page`.

**Manual checks:**
- PG compose 앱 1440×900·390×844에서 홈·개요·근거와 주장·결정·영향을 두 모드로, 확인 영역(두 문장), 간단보기에서 열린 보조 패널, 한국어(`ip_locale=ko`)를 보고 Implementation Notes에 적는다(모드 영역이 머리에서 콘텐츠 뷰와 구별되는지, 좁은 폭에서 줄바꿈).

## USER-DECISION DEFAULTS

**승인됨(사용자, 2026-11-15): 아래 1–14를 쓰인 그대로.**

1. **모드 영역의 자리.** 사안 표면은 context-header 안(EXPERIENCE :140), 그 밖의 로그인 화면(공간 홈·없는 경로·거절·목록 읽는 중)은 셸의 같은 모양 독립 영역(`div#work-mode`, context-header 아님 — 12.5의 "거절 화면에 context-header 없음"을 지킴). 대안: 홈에도 context-header를 두기(S-01 시안 모양 — 12.5 셸·e2e 단언 변경, 거절 화면 처리 따로 필요).
2. **게이트 방향 = 기본 거부.** 간단보기에서 `ActionControl`은 그리지 않고 읽기 컨트롤만 `stays_in_simple`로 남김(잊은 쓰기 버튼이 새지 않음). 대안: 쓰기 사이트마다 `writes: true`(잊으면 간단보기에 쓰기 버튼이 남음).
3. **보조 패널(S-03).** 여닫기는 남김(지난 비공개 문답·통찰·요약 읽기), 묻기·세션 열기·재개·공유·작성은 숨김. 대안: 간단보기에서 패널 버튼도 숨기고 열린 패널을 닫음.
4. **미리보기 단계.** 공유 미리보기(S-04)와 공식화 미리보기는 통째로 숨기되 마운트 유지(선택은 보존 입력으로 셈). 대안: 미리보기 내용을 읽기 전용으로 보이고 실행 버튼만 숨김.
5. **결과 불명·보내는 중 요청.** 간단보기에서 확인·다시 보내기 불가(쓰기), 확인 단계가 그 수와 "전체작업에서만"을 말하고, 돌아오면 같은 요청으로 확인. 대안: 간단보기에도 결과 불명 재시도를 남김(읽기 전용 계약 위반).
6. **확인 단계는 무언가 남아 있을 때만.** 없으면 바로 전환, 전체작업으로 돌아갈 때는 묻지 않음. 버튼 둘(`Switch and keep the input`·`Stay in full work`) — "저장"은 헤더에서 할 수 없어 없음. 대안: 늘 바로 전환하고 전환 뒤 공지만.
7. **쿠키를 클라이언트가 씀.** `ip_work_mode`(`full`/`simple`, `Path=/; Max-Age=31536000; SameSite=Lax`, https면 `Secure`, `HttpOnly` 아님), 전환은 페이지를 다시 읽지 않음(초안 보존). 대안: 로케일처럼 `POST` 경로(server·wire 변경 — 이 epic 경계 밖, 다시 읽기로 초안이 사라짐).
8. **탭끼리 맞춤 없음.** 다른 열린 탭은 새로 고칠 때 새 값을 읽는다. 대안: `storage`/`BroadcastChannel`로 맞춤.
9. **링크 문구 그대로.** 간단보기에서도 attention·다음 한 걸음 링크 문장은 바꾸지 않음(목적지가 간단보기라 읽기 전용; 서버 문장은 어차피 그대로). 대안: 시안 pin (f)처럼 "… 영역 보기"로 바꾸는 간단보기 문장 별도.
10. **로그아웃·표시 언어는 간단보기에 남김**(내용 쓰기가 아님). 대안: 숨김.
11. **읽음 표시(12.20 `Mark as read`·`Mark all as read`)와 알림 설정은 쓰기로 숨김.** 대안: 읽음 표시는 읽기 영수증으로 남김.
12. **모드 상태는 브라우저 단위, 로그아웃에도 남음**(D75 그대로). 대안: 로그아웃 때 지움.
13. **e2e.** 새 스펙 하나(테스트 5개, +1/+5/+1), 기존 스펙 변경 없음. 표면 시드는 각 표면 스펙의 helper 재사용.
14. **위험 `high`**(티켓 `medium`에서 올림 — 공용 `ActionControl`의 기본 동작을 바꿔 모든 표면에 걸치고, 분류가 틀리면 쓰기가 새거나 읽기가 숨는다).

## STOP 항목

계획 단계에서 사용자에게 올릴 데이터 공백은 없다(모드는 `web`의 표시 상태이고 서버 데이터가 필요 없다). 빌드 중 아래가 발견되면 멈추고 보고한다(괄호는 기본값):

- **B1 — 읽기가 쓰기 컨트롤 뒤에만 있다.** 어떤 표면의 읽을 내용이 기록 명령을 보내는 컨트롤로만 열린다(예: 세션을 열어야만 지난 답이 보임). (a) 간단보기에서 그 내용은 볼 수 없음으로 둔다(안내 문장이 전체작업으로 이끔) — **기본**; (b) 그 컨트롤을 간단보기에 남긴다(읽기 전용 계약 예외 — 사용자 승인 필요).
- **B2 — 누름 없는 기록 명령.** 렌더링·effect가 스스로 기록 명령을 보낸다(재고 (4)). (a) 간단보기에서 그 자동 명령을 보내지 않는다(`web`만 바뀜) — **기본**; 그것이 `web` 밖 변경을 요구하면 (b) 그대로 두고 deferred-work에 적는다 — 사용자 결정.
- **B3 — 기존 e2e 단언 변경 필요.** 모드 영역 추가로 기존 단언이 깨진다. (a) 모드 영역 자리를 옮겨(여전히 `main` 밖) 단언을 그대로 둔다 — **기본**; (b) 그 단언을 같은 강도로 옮긴다 — Notes에 이유.

**의존 이름(12.11·12.16·12.20·12.17·12.18 plan-only — 커밋 뒤 시작 전에 실제 이름으로 재확인; 그 밖은 확인(HEAD)).** 확인(HEAD): `controls::ActionControl` :36, `form::{FormToggle :820, FormRegion :868, FormDisclosure :896, FormShell :936, FormModel :1143(following·retry·uploading·unsettled·reset·settle), action_offered :1430, FormStore :1480(slots·pending 자리), use_form_store_with :1611}`, `section_scroll::{scroll_into_view_when_drawn :11, scroll_to_location_hash_when_drawn :22, focus_element_when_settled :130, reveal_fragment_in_relied_evidence :162}`, `context_header::{TopicContext :55, ContextHeader :102, ReadAgain :158, ContextViews :176}`, `app_shell::{AppLayout :50, ShellFrame :82}`, `app::App`, `i18n::{request_locale :3419, Text, use_text}`, wire `UiLocale::from_cookie_fields`, `workspace_nav::NavToggle :301`, `test_support::RoutedApp :28`, server `app_router_with_state :65`, application `with_request_principal`. 12.11: `relation_list.rs`·`concept_forms.rs`(개념 영역의 읽기 선택·여는 버튼, 시드 helper). 12.16: `impact_review.rs`·`impact_forms.rs`·`execution_records.rs`·`reconsideration_records.rs`·`participation_scope.rs`(영향 영역의 여는 버튼·읽기 링크, 시드). 12.20: attention-list의 `Mark as read`·`Mark all as read`·읽기 재시도 이름, 개요·홈의 attention 시드. 12.17: `artifact_panel.rs`·`artifact_forms.rs`·`handoff_area.rs`·`handoff_forms.rs`·`HandoffCommands`(`Download JSON`·`Copy JSON`, `Generate a draft`, 전달 선택 폼), `readyArtifacts`·`goToArea(page, "artifacts")`. 12.18: S-11·S-12 모듈·여는 버튼·설정 변경 컨트롤·읽기 재시도 이름과 시드 helper, 그 계획의 e2e 수치(+f/+t/+e). 모두 `support.ts`의 `TopicArea`·`goToArea`·`areaReady` 확장 이름과 함께.
