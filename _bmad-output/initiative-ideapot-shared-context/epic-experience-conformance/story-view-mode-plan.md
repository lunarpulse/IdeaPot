---
title: '간단보기/전체작업 전환'
type: 'feature'
ticket: '10'
created: '2026-11-14'
status: 'built'
baseline_revision: 'd14654ec5ecceafea92735937b8723dce0186475'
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

표기: **"확인(HEAD)"**는 커밋 `2d89f16`(12.18 `2a7c85c`까지 — 12.21·12.15·12.7·12.9·12.22·12.11·12.16·12.20·12.17·12.18 코드 포함)을 `git show HEAD:`·`git grep HEAD`로 다시 읽은 이름·줄이다(2026-11-16 갱신, Plan Change Log). 이 엔트리 앞의 표면 엔트리는 모두 커밋됐으므로 **plan-only 의존 이름은 없다**; **"plan-only"**는 이 계획이 새로 정하는 이름뿐이다. `<intent-contract>`(승인·고정)의 줄 번호는 처음 쓴 때(`e7a0bfe`)의 것으로 그대로 두며, 지금 줄은 Code Map과 맨 끝 "의존 이름"이 정본이다. 빌드 순서 … 17 → 18 → **10** → 19 → 12.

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

- 새 `crates/web/src/work_mode.rs`(plan-only, `SCOPE` `Both`): `WorkMode { Full, Simple }`(`Default = Full`, `Serialize`/`Deserialize` — `use_server_cached`용, `tag()` = `full`/`simple`, `from_cookie_fields(fields)` — 확인(HEAD) wire `locale.rs:42` `UiLocale::from_cookie_fields`와 같은 규칙: 모든 `Cookie` 필드를 `; `로 나눠 첫 `ip_work_mode`만, 알 수 없으면 `Full`), `WORK_MODE_COOKIE = "ip_work_mode"`, `request_work_mode()`(server: `FullstackContext::current()` 요청 `cookie` 헤더 — 확인(HEAD) `i18n.rs:6916–6930` `request_locale`과 같은 모양(비 server 판 :6933); 비 server: `Full`), `WorkModeState { chosen: Signal<WorkMode> }`(App), `WorkModeScope { chosen, applies: bool }`(ShellFrame), `use_simple_view() -> bool`, `Held { unsent: u32, unconfirmed: u32 }`(+ `Add`), `HeldInputs`(ShellFrame 등록부)·`use_held_input(source)`, 순수 `switch_step(mode, held) -> SwitchStep { To(WorkMode), Ask(Held) }`, 컴포넌트 `WorkModeControl`·`WriteRegion { children }`.
- `crates/web/src/app.rs`(확인(HEAD) 16줄, `App` :6–16): `request_locale` :7·`request_identity` :9 옆에 `let mode = use_server_cached(crate::work_mode::request_work_mode);` + `WorkModeState { chosen: use_signal(|| mode) }` 제공(Router 위 — epoch·라우트 이동과 무관).
- `crates/web/src/app_shell.rs`(확인(HEAD) 210줄): `ShellFrame` :82–147 — `WorkModeScope { chosen, applies: identity.is_some() }`와 `HeldInputs` 제공(`TopicContext::provide()` :106 옆; epoch 키 안이라 등록부는 프레임과 함께 죽음). 로그인 가지 :123–134(`NavToggle` :127 → `if let Some(...) = header { ContextHeader }` :128–130 → `{body}` :131 — 12.17·12.18 뒤 `AreaHeading`/`fallback_area`는 없다): `header`가 `None`일 때 `{body}` 앞에 `crate::work_mode::WorkModeControl {}`. 로그아웃 가지 :135–144 그대로. `ShellErrorScreen` :177 `shell-error-retry` :200에 `stays_in_simple: true`. doc :1–13에 모드 한 줄. `RefusedTopic`(`context_header.rs:232`, 제공 `app_shell.rs:91–92` — 프레임이 거절한 사안은 목록·header에서 이름이 빠짐)은 그대로: 살아 있는 접근 취소로 header가 사라지면 모드 영역은 독립 자리로 새로 그려진다(Design Notes "자리와 마크업").
- `crates/web/src/context_header.rs`(확인(HEAD) 397줄): `ContextHeader` :110–162 — `header` :125 끝(사실 블록 `if let Some(facts)` :128–159 밖, 모든 영역 — `is_topic_screen` :95–107이 아홉 영역 모두라 사실 블록도 아홉 화면에 있다)에 `crate::work_mode::WorkModeControl {}`; `ReadAgain` :167(`topic-read-again` :171)·`ContextViews` :185(`ActionControl` :~199, `id` 줄임 표기)에 `stays_in_simple: true`; `PanelToggle` :156 호출은 그대로; doc :1–10. 시험 모듈 :250ff(`HeaderHarness` :288, `the_header_offers_the_private_panel_only_on_an_accessible_topic_screen` :327, `the_concepts_and_impact_screens_have_the_topics_facts_and_read_again_but_no_content_views` :369)에 모드 행.
- `crates/web/src/controls.rs`(확인(HEAD) 1289줄) `ActionControl` :37–~103: 새 prop `#[props(default)] stays_in_simple: bool`, 함수 첫 줄 `let simple = crate::work_mode::use_simple_view();`, 그 뒤 `if simple && !stays_in_simple { return rsx! {}; }`(이유 문장 `{id}-reason`도 함께 없음). `InputControl` :109(12.17 `readonly` :122)·`ChoiceGroup` :260·`CheckOption` :298(12.17 `error`)·`FeedbackMessage` :441은 바꾸지 않는다 — 입력은 폼·`WriteRegion`이 숨긴다.
- `crates/web/src/form.rs`(확인(HEAD) 6697줄): `opener_reason_id` :1337, `FormToggle` :1347–1396(그대로 — 안의 `ActionControl` :1363이 간단보기에서 없어지고 `FormOutcome` :1322는 남음), `FormRegion` :1399–1423 `hidden: !open || simple` + `"data-work-mode-hidden": simple.then_some("true")`(닫기 :1407은 자동으로 없어짐), `FormDisclosure` :1427·`FormDisclosureView` :1466(12.17 분리 — 둘 다 `FormRegion`을 거치므로 바꾸지 않음), `FormShell` :1506–1596(12.18 `blocked_by`·`submit_note`·`described_by`) `form`에 같은 `hidden`·표지(따로 선 폼); `FormModel` :1763–1779 — 새 `start: S::Draft`(기본 :1781·`reset` :1799·확정 `settle` :2001에서 그 초안이 시작한 값)과 `holds_input()`; `unsettled` :1814 그대로; `FormStore` :2108(필드 `answers`·`owner`·`send`) — 새 `pending(self) -> Held`(기존 `unsettled()` :2331·`Answers.slots` 재사용); `use_form_store_with` :2269 — `crate::work_mode::use_held_input(move || store.pending())` 등록(저장소 73곳 모두 자동 — Design Notes "보존 입력"). `FormStatus` :109(12.18 `Refused`)·`action_offered` :2058·`use_landing` :1266·`Landing::hidden_by_official_view` :525는 바꾸지 않는다.
- `crates/web/src/section_scroll.rs`(확인(HEAD) 463줄): `scroll_into_view_when_drawn` :11, `scroll_to_location_hash_when_drawn` :22, `reveal_fragment_in_relied_evidence` :199의 "숨겨졌으면 `view-exploration` 클릭" 앞에 `closest('[data-work-mode-hidden]')`이면 드러내지 않고 끝냄; 새 `remember_work_mode(mode: WorkMode)`(쿠키 쓰기 `document::eval` — 이 모듈은 `SCOPE` 밖이라 스크립트 문자열이 T3 대상 아님). `focus_element_when_settled` :161 재사용.
- `crates/web/src/home.rs`(확인(HEAD) 318줄) `TopicHome` :111–316: `open-topic-form` :223을 `WriteRegion`으로 감쌈(그 `hidden: !form_open()`은 그대로 — 화면 모듈에 모드 검사 없음); `use_held_input`(홈 규칙). `open-topic-toggle` :202·제출 :242·닫기 :304는 자동으로 없어짐.
- 읽기 컨트롤 표시(`stays_in_simple: true`, 확인(HEAD) 전부): `workspace_nav.rs` `nav-toggle` :319(`NavToggle` :314)·`sign-out` :511(로그아웃 `form` :509); `locale_switch.rs` `locale-switch` :25; `app_shell.rs` `shell-error-retry` :200; `refusal.rs` `topic-refresh-retry` :90; `context_header.rs` `topic-read-again` :171·콘텐츠 뷰 :~199; 각 화면의 첫 읽기 실패 `Read again` — `topic_frame.rs` `topic-read-again-first` :1597, `relation_list.rs` `concepts-read-again-first` :640, `impact_review.rs` `impact-read-again-first` :666, `execution_records.rs` `executions-read-again-first` :277, `artifact_panel.rs` `artifacts-read-again-first` :595, `handoff_area.rs` `handoff-read-again` :192, `client_relay_area.rs` `client-relay-read-again-first` :554, `settings_area.rs` `settings-read-again-first` :136, `attention.rs` `attention-read-again` :811; `private_facilitator.rs` `private-facilitator-toggle` :251(`PanelToggle` :246)·`private-facilitator-close` :311(USER-DECISION 3); `materials.rs` `material-{id}-open` :791·`material-{id}-version-{v}` :879; `expert_records.rs` `incoming-expert-requests-retry` :1101; `handoff_area.rs` `handoff-export-download` :710·`handoff-export-copy` :716(이미 내보낸 바이트 — 규칙 R). 그대로 남는 원시 읽기 버튼(`ActionControl` 아님): `official.rs` `Reload official content` :209·`Retry official content` :212(공식 뷰의 `OfficialContent` :162 — `overview.rs:111`·`topic_areas.rs:218`·`workbench.rs:522`가 그림). `member_states.rs` :726–727의 원시 버튼은 시험 모듈(:706) 안이라 제외. `material_forms.rs` `{base}-read-again` :1674는 폼 안이라 표시하지 않음(폼과 함께 숨음).
- 간단보기에서 사라지는 `ActionControl`(표시 없음 — 기본 거부, 확인(HEAD)): 폼 여는 버튼·제출·닫기 전부(`form.rs` :1363·:1407·:1581을 거침), `agreement.rs` `agreement-preview-opener` :536·`agreement-preview-invalid-close` :608·`refine-wording` :682·`agreement-preview-close` :707·`officialize-recovery` :834·`officialize-decision` :889, `answer_reuse.rs` :81·:88·:287·:297, `attention.rs` `{…}-resend` :739·`attention-mark-all` :854·`attention-mark-{key}` :969(USER-DECISION 11), `breadth_depth.rs` :369·:381, `claim_form.rs` `record-claim-submit` :542, `client_relay_area.rs` `client-result-preview-close` :1102, `expert_forms.rs` :478·:526·:534·:780·:1106·:1114, `expert_records.rs` :911·:926·:941·:951·:1236·:1248·:1258·:1294·:1306, `handoff_area.rs` `handoff-redelivery-cancel` :504·`handoff-export-button` :649·`handoff-record-{n}-redeliver` :863, `materials.rs` :446·:479·:781, `online_material.rs` :657·:695·:713, `private_facilitator.rs` `clear-selected-objection` :355·`open-private-session` :402·`resume-session` :434·`ShareButton` :498, `sharing_preview.rs` :937·:971·:1014·:1020·:1057·:1124·:1164·:1187, `wording_refinement.rs` :615·:623·:633, `wording_suggestions.rs` :430·:456·:572·:589·:595, `workbench.rs` `ask-ai-objection` :446, `home.rs` :202·:242·:304, `login.rs` `sign-in` :66(로그아웃 프레임 — `applies=false`라 그대로 보임).
- `WriteRegion`으로 감쌀 곳(확인(HEAD), 숨김·마운트 유지): `sharing_preview.rs` 공유 미리보기 영역 전체(받는 이 `ChoiceGroup` :903·`CheckOption` :908 포함); `private_facilitator.rs` `SelectionBox` :461(공유 선택 `CheckOption` :470 — 패널 :548·:594·:648에서 그림; 상태는 프레임 `sharing.selection`이라 감싸기만); `agreement.rs` 공식화 미리보기 가지(`if let Some(Preview::Invalidated …)` :578부터 :718까지, `agreement-preview-opener` :536이 여는 것)와 문구 다듬기 편집기(`if refinement().is_some()` :719 → `RefinementEditor` :723; 편집기 원시 `form` `wording_refinement.rs:543`); `handoff_area.rs` `HandoffBody` :290의 `PreviewResult`(:313–315, 미리보기 단계 — USER-DECISION 4를 12.17 전달 미리보기에 그대로 적용)와 `ExecutionArea` :316(`ExportResult` :317–319와 기록 절은 읽기라 그대로); `home.rs` `open-topic-form` :223. 결과 미리보기(`client_relay_forms.rs:3677–3681` `ResultPreviewBody`)는 `FormDisclosure` 안이라 자동으로 숨는다. 감쌀 필요 없음(이미 `FormShell`/`FormRegion` 안): `claim_form.rs` 원시 `form` :460(`claim_record.rs:422` `FormRegion` 안), `handoff_area.rs` 입력 :385–:410·:992–:1000(`FormShell` :371·:982).
- `crates/web/src/i18n.rs`(확인(HEAD) 11920줄)·`i18n/en.rs`·`i18n/ko.rs`: 키(`// <12.10>` 묶음 — 12.18 묶음 `// <12.18>`…`// </12.18>` :3064–3637·:6362–6872·:8722–9006 뒤), `EXAMPLES`·`example_index`(12.18의 마지막 `Msg::RetainedEvidenceOption => 2047` :9005 다음 **2048**부터), 영어 고정 표 시험 `work_mode_english_equals_the_contract_sentences`. `crates/web/src/lib.rs`(96줄) — `pub(crate) mod work_mode;`.
- `style/tailwind.css`(`@design-components` :356–2429): Design Notes "클래스". 색·간격은 기존 `--ds-*` 토큰만, 새 수치 없음; `.visually-hidden` :874 재사용.
- `xtask/src/experience.rs` `SCOPE` :78–423(마지막 항목 `i18n/ko.rs` :419): `crates/web/src/work_mode.rs` `Both`. 다른 규칙 변경 없음.
- 시험 하네스: `crates/web/src/test_support.rs`(675줄) `RoutedApp` :45 — 선택 인자 `mode: Option<WorkMode>`(없으면 제공 안 함 = 전체작업)로 `WorkModeState` 제공, `render_routed` :85·`render_routed_with_topics` :93 옆에 `render_routed_in(path, locale, identity, mode)` plan-only; `a11y_shell_keyflow_tests.rs`(767줄 — `render_at` :22, `FRAME_PATTERNS` :517(열 주소), `…_the_frames_routes_show_one_and_the_same_unavailable_screen` :566, `…_the_frame_tells_the_shell_the_topic_it_refuses` :631, `…_unlisted_topics_get_one_and_the_same_shell` :723 — 모드 영역은 모든 주소에서 같은 HTML이라 그대로 통과해야 함), `locale_ssr_tests.rs`(`main_of` :444, `visible_text` :637, `nav_of` :717 — 모드 영역은 그 밖이라 기존 정확 문장 시험은 그대로), `ssr_pipeline_tests.rs`(`BodyApp` :63, `get` :78 — `serve_api_application` :81 하네스로 쿠키에 따른 서버 렌더링).
- 새 `crates/server/tests/work_mode_access.rs`(시험 코드만): 상태·포트는 확인(HEAD) `topic_workbench_access.rs`의 준비(`actor` :84, `submit` :92, `handle_membership` :161, `init_app_state` :183)를, 라우터는 `ideapot_server::app_router_with_state(sse_state())`(`lib.rs:65`; `sse_state` `operational_routes.rs:12`, `DIOXUS_PUBLIC_PATH` 임시 디렉터리 :73·:137)를 따른다; 요청은 `with_request_principal(Some(actor(id)), router.clone().oneshot(request))`(운영 `auth.rs:171`과 같은 감쌈). 서버 함수: `submit_workbench(request: WorkbenchCommandWire)` `workbench.rs:160`, `read_topic_workbench(topic_id: String)` :54. `ideapot-server`의 기본 기능이 `server`(`Cargo.toml:49`)라 `#![cfg(feature = "server")]` 시험이 기본으로 돈다.
- e2e(확인(HEAD) `support.ts` 4706줄): `routes` :64(`handoff` :75·`sharingSettings` :76), `TopicArea` :91(`artifacts`·`client-relay`·`settings` — 전달 화면은 `artifacts` 영역의 두 번째 화면), `contextSummary` :109, `contextHeader` :178, `signOut` :189, `readyConcepts` :254·`readyImpact` :263·`readyArtifacts` :275·`readyHandoff` :282·`readyClientRelay` :289·`readySettings` :295, `signIn` :352, `openHome` :360, `openTopic` :368, `goToArea` :398, `expectExperienceFloor` :649, `openTopicForm` :770, `formOpener` :1140, `form` :1151, `submitForm` :1199, `noLeaks` :1412, `privatePanel` :1455, `openPrivatePanel` :1467, `commandId` :1600, `attention` :1833, `seedTopic` :2118, `openOfficialView` :2140, `setupDecisionTopic` :2359, `openImpactReview` :2643, `topicRevoked` :2807, `onlyIds` :2846, `openClientRelay` :3020, `formUnknown` :3101, `formOutcome` :3109, `expectFormStatus` :3117, `expectFormOutcome` :3127, `topicLine` :3165, `loseNextResponse` :3327, `openArtifacts` :3701, `openConcepts` :3974, `openMembersFixture` :4181, `seedMembersTopic` :4202, `openHandoff` :4244, `openSettings` :4313, `reconnect` :4454, `withoutParagraphs` :4468. `e2e/playwright.config.ts` `testMatch` :5(78 파일, `existing`은 `sharing-defaults` 제외 77). `e2e/check-helpers.mjs` `RULES` :16 — 그대로(새 구조 선택자는 support에만).
- 문서(확인(HEAD)): `README.md` "UI text catalog and locale" :498–516 뒤(다음 절 :517 앞) 새 `### Work mode` 절, :1165 `78 spec files and 236 tests`, :1238 `77 baseline specifications`, 스펙 설명 목록 끝(:1229 `artifact-area.spec.ts` 다음, :1230 `sharing-defaults.spec.ts` 앞), compose 절차 :1283·:1302; `CONVENTIONS.md` "App shell" :210, "Form conventions" :396; `deferred-work.md` 12.10 절(남김이 있을 때만).
- 계약(확인(HEAD), 바뀌지 않음): EXPERIENCE 탐색 구성 "유지되는 것" :99, context-header :140, Interaction Primitives :206·:211, 보기 모드 계약 :228–243(시작값 :237), UX-3 :349; DESIGN :216·:257·:311; 시안 `s01-workspace-home.html` :124·:161–163·:214(pin 7), `s02-topic-workbench.html` :211–243·:246(pin 7); epic E8 :32, Decision :67·:74.

## Tasks & Acceptance

**Execution:**

- [x] **V1 모드 상태·쿠키·모드 영역** `work_mode.rs`(새: `WorkMode`·쿠키 읽기·`WorkModeState`·`WorkModeScope`·`use_simple_view`·`WorkModeControl`과 알림 줄 — 확인 단계 없이 전환만), `app.rs`, `app_shell.rs`(제공·독립 자리·`shell-error-retry` 표시), `context_header.rs`(자리·`stays_in_simple` 둘), `section_scroll.rs` `remember_work_mode`, `i18n*`(키 전부 — 확인 문장 포함, `example_index` 2048부터), `lib.rs`, `style/tailwind.css`, `xtask/src/experience.rs` `SCOPE`, `test_support.rs`. 시험: Design Notes "시험" V1 줄. -- 모드가 보이고 바뀌고 기억되는 경로를 먼저 세운다(아직 아무것도 숨기지 않음).
- [x] **V2 간단보기 게이트** `controls.rs`(`stays_in_simple`·간단보기 early return), `form.rs`(`FormRegion`·`FormShell` 숨김·표지), `work_mode.rs` `WriteRegion`, `section_scroll.rs` 드러내기 막음, Code Map "읽기 컨트롤 표시"의 곳(`workspace_nav`·`locale_switch`·`app_shell`·`refusal`·`context_header`·아홉 화면의 첫 읽기 `Read again`·`attention`·`private_facilitator`·`materials`·`expert_records`·`handoff_area` 내려받기·복사), Code Map "`WriteRegion`으로 감쌀 곳"(`sharing_preview`·`private_facilitator` `SelectionBox`·`agreement` 미리보기와 편집기·`handoff_area` 미리보기와 실행 영역·`home`). 첫 작업: Design Notes "재고 조사" 명령을 HEAD에 다시 돌려 Code Map 목록과 같은지 확인하고 표(파일·id·분류·근거)를 Implementation Notes에 적는다(다르면 그 차이만 규칙 R로 분류). -- 공용 컨트롤 한 곳에서 S-01..S-12 모든 표면에 적용; 표면 코드는 표시·감싸기만.
- [x] **V3 편집 중 전환** `form.rs`(`FormModel::start`·`holds_input`, `FormStore::pending`, `use_form_store_with` 등록), `work_mode.rs`(`Held`·`HeldInputs`·`use_held_input`·`switch_step`·확인 영역·알림·포커스), 저장소 밖 상태 등록 — `home.rs`, `sharing_preview.rs`(`SharingState` :53), `agreement.rs`/`wording_refinement.rs`(공식화 미리보기·`Refinement` :170), `handoff_forms.rs`(`HandoffState` :647·`use_handoff_state_from` :714), `attention.rs`(읽음 표시 보존 요청 — `mark` :565). -- 실제 보존 상태를 알리고 고르게 한다.
- [x] **V4 서버 접근 시험** `crates/server/tests/work_mode_access.rs`(새). -- 모드가 서버 판정을 바꾸지 않음을 HTTP 경계에서.
- [x] **V5 e2e·문서** `e2e/support.ts`(Design Notes "e2e helper"), `e2e/work-mode.spec.ts`(새, 테스트 5개), `e2e/playwright.config.ts` `testMatch` :5(`client-relay-settings.spec.ts` 다음·`sharing-defaults.spec.ts` 앞), `README.md`(새 `### Work mode` 절(:517 앞): 시작값·쿠키 속성·전환이 제자리·숨기되 남김·확인 단계·서버가 모드를 모름·로그아웃 프레임엔 없음; :1165 → `79 spec files and 241 tests`, :1238 → `78 baseline specifications`; 새 스펙 설명(:1229 다음)), `CONVENTIONS.md`("App shell" :210에 모드 영역 자리·`WorkModeScope`; "Form conventions" :396에 `stays_in_simple` 분류 규칙 R·`WriteRegion`·`use_held_input` — 새 표면·컨트롤이 지켜야 할 규칙으로), `deferred-work.md`(Design Notes "남김"이 생길 때만). -- 모든 새 동작을 e2e로 단언하고 문서를 맞춘다.

**Acceptance Criteria:**

- Given 쿠키 없는 브라우저(넓은 폭 또는 390px 모바일), when 아무 로그인 화면을 열면, then 서버 렌더링부터 `Work mode: Full work`와 `Switch to simple view`가 보이고 모든 쓰기 컨트롤이 있으며, 폭을 바꿔도 모드가 바뀌지 않는다.
- Given 간단보기, when S-01..S-12(홈·개요·근거와 주장과 자료·보조 패널·공유 미리보기·이해와 입장·결정·개념·영향·산출물과 전달·고객 중계·설정)를 차례로 열면, then 각 화면의 쓰기 컨트롤 수집이 빈 목록이고(같은 화면을 전체작업에서 수집하면 그 화면의 여는 버튼이 들어 있음 — 양성 대조) 모드 영역의 안내 문장이 보이며 두 모드 모두 경험 바닥을 통과한다.
- Given 입력 중인 폼 둘과 결과 불명 요청 하나, when 간단보기로 바꾸려 하면, then 수와 보존 상태를 정확한 문장으로 말하고, 머물면 아무것도 바뀌지 않으며, 두고 바꾼 뒤 돌아오면 같은 폼이 같은 입력으로 열려 있고 결과 불명 요청이 같은 command id로 한 번만 확정된다.
- Given 결정 화면의 공식 뷰, when 모드를 오가고 영역·사안·홈을 옮기면, then URL·버전 줄·`Official view` 선택·패널 열림이 그대로이고 모드도 그대로다.
- Given `crates/server/tests/work_mode_access.rs`, when 실행하면, then 쿠키 넷 모두에서 구성원 명령은 성공하고 외부인 명령·읽기는 바이트까지 같은 거절이다(실행 시험 수 ≥ 1).
- Given PG·Turso compose e2e, when 전체를 돌리면, then 스택마다 Design Notes "수치"의 전체 수가 통과하고 기존 스펙은 바뀌지 않았다.
- Given `cargo xtask experience-check`·`--self-test`·`verify`, fmt, clippy(서버·wasm), when 실행하면, then `0 violations`·ALL GUARDS PASSED·경고 0이다.

## Implementation Notes

### Resume implementation (2026-11-18)

- Baseline remains `d14654ec5ecceafea92735937b8723dce0186475`. The resumed tree already contained the catalog/CSS, mode scope/control, shared gates and most outside-store registrations (V1/V2 plus V3 scaffolding). The unrelated untracked roadmap was left untouched. Nothing was staged or committed.
- Completed the shared input registry as frame-owned reactive sources, with removal on drop, no temporary callback/slot collection allocations, and no fallback mode signal allocated when App already provides its choice. Fixed the resumed App provider's nested-hook panic: the choice signal is created before `use_context_provider`.
- Completed member-authored starting-draft tracking, pending-first slot counting, home/sharing/agreement/handoff/read-mark mappings and the explicit confirmation/focus/cookie behavior. An official preview is counted once, not again as unsent while its owner's officialization is unconfirmed. Handoff date and acknowledgement drafts count; landing state does not.
- Added the prescribed cookie, switch, mounted-form, control/reason, signed-out, placement/ID, Korean, SSR, topic-screen, selection and handoff-byte tests. The Korean confirmation/event tests live with the work-mode event harness; the handoff gate tests live with its existing full-screen fixture. Existing product authorization, reads, refresh/recovery, refusals, command identity and screen landings were not changed.
- Added one real-router server access test, five browser scenarios and shared helpers, registered the new spec, and updated README/CONVENTIONS. The browser scenarios keep all existing specs unchanged, collect writes under bounded polling, capture full-work positive controls before absence checks and exercise 1440/default plus 390×844 floors. The overview allows an empty full-work sweep when its seed offers no remaining attention action, as the plan permits.
- Browser execution, compose stacks and manual visual checks are delegated to the orchestrator by the assignment; none were run here. Static listing is **241 tests / 79 files**. TypeScript uses the existing `/tmp/tsenv` environment and ES2024; the seven pre-existing errors in `concept-relations.spec.ts` remain outside this ticket.

### V2 inventory (Rule R)

The three prescribed HEAD inventory commands were run before implementation; raw evidence is in `/tmp/view-mode-1210b/{action,raw,input}-inventory.txt`. The current read-control inventory is **26** explicit `stays_in_simple: true` sites: 23 reading/session/navigation sites plus the three mode decisions. All other ActionControl sites default to hidden.

| File | ID(s) / area | Classification | Rule R evidence |
|---|---|---|---|
| `workspace_nav.rs` | `nav-toggle`, `sign-out` | keep | navigation / sign-out, not content authoring |
| `locale_switch.rs` | `locale-switch` | keep | display language only |
| `app_shell.rs`, `refusal.rs` | `shell-error-retry`, `topic-refresh-retry` | keep | failed-read recovery |
| `context_header.rs` | `topic-read-again`, content-view buttons | keep | reads / view choice |
| `topic_frame.rs`, `relation_list.rs`, `impact_review.rs`, `execution_records.rs` | first-read retries | keep | read only |
| `artifact_panel.rs`, `handoff_area.rs`, `client_relay_area.rs`, `settings_area.rs`, `attention.rs` | first-read / attention-read retries | keep | read only |
| `private_facilitator.rs` | panel toggle / close | keep | open already-permitted private reading |
| `materials.rs` | material open/close, version open | keep | detail reading |
| `expert_records.rs` | incoming retry | keep | read only |
| `handoff_area.rs` | export download / copy | keep | existing bytes, no recording |
| `work_mode.rs` | switch / keep / stay | keep | explicit presentation choice |
| every other ActionControl | authoring, preview, sharing, read marks, settings, resend | hide | records or prepares a recording step |
| `official.rs` | raw Reload / Retry official content | keep unchanged | both are reading; cleanup remains 12.19 |
| `claim_form.rs` | raw authoring form | already gated | inside FormRegion |
| `wording_refinement.rs` | raw editor | WriteRegion | mounted authoring editor |
| `home.rs` | raw topic inputs/form description | WriteRegion | mounted authoring outside FormShell |
| `sharing_preview.rs` | preview recipients; stop-sharing confirmation | WriteRegion | all are preparation/confirmation for sharing writes |
| `private_facilitator.rs` | SelectionBox | WriteRegion | chosen sharing inputs |
| `agreement.rs` | valid/invalid preview and refinement | WriteRegion | authoring/officialization preparation |
| `handoff_area.rs` | PreviewResult / ExecutionArea | WriteRegion | preview/export stage; ExportResult and records remain reading |
| `handoff_area.rs` | raw candidate checkboxes | already gated | inside FormShell |
| `workspace_nav.rs`, `locale_switch.rs`, `login.rs` | raw forms/hidden transport inputs | unchanged | sign-out / language / signed-out sign-in |

No new classification contradicts Code Map; hiding home explanatory text and stop-sharing confirmation follows the same Rule R. No render/effect-triggered recording command was found.

### Defaults and build-time STOP outcomes

All approved defaults 1–14 were retained: header-or-standalone placement; default-deny controls; private reading panel toggle kept; mounted hidden previews; unknown requests confirmable only in full work; ask only when held; script-written cookie; no cross-tab synchronization; link wording unchanged; language/sign-out kept; read marks/settings hidden; browser-level remembrance across sign-out; +1 spec/+5 tests/+1 baseline spec; high risk. No new unsettled product decision was introduced.

- **B1:** not triggered by the static inventory: reading retries/details are retained; session creation/resumption is still writing and is not exempted. No new read path or permission exception was added.
- **B2:** not triggered: no automatic recording command was found; mode never gates reads, live refresh, authorization or command eligibility.
- **B3:** not triggered statically: existing browser specs were not edited; main/nav exact-text SSR and unavailable-screen comparisons pass. Browser compatibility remains the orchestrator's runtime gate.
- **Approved V4 transport correction:** see Review Triage Log. No server product code changed.

### Guard-removal evidence

All 21 planned guards plus eight focused resumed-fix/mapping guards were disabled individually. Each listed behavior/runtime test failed (not compilation), then the file was restored with `edit` and compared byte-identically with its run-owned original. Logs: `/tmp/view-mode-1210b/guard-{1..29}.log`.

| Guard | Failing test | Restore evidence |
|---|---|---|
| 1 | `the_mode_cookie_is_read_from_every_field_first_match_wins_unknown_is_full` | behavior/runtime test failure (exit 101); restored, `cmp` identical |
| 2 | `the_mode_cookie_is_read_from_every_field_first_match_wins_unknown_is_full` | behavior/runtime test failure (exit 101); restored, `cmp` identical |
| 3 | `a_write_control_is_not_drawn_in_the_simple_view` | behavior/runtime test failure (exit 101); restored, `cmp` identical |
| 4 | `reading_controls_stay_in_the_simple_view` | behavior/runtime test failure (exit 101); restored, `cmp` identical |
| 5 | `the_sign_in_screen_keeps_its_controls_whatever_the_mode` | behavior/runtime test failure (exit 101); restored, `cmp` identical |
| 6 | `an_open_form_is_hidden_but_kept_in_the_simple_view` | behavior/runtime test failure (exit 101); restored, `cmp` identical |
| 7 | `a_standing_form_is_hidden_but_kept_in_the_simple_view` | behavior/runtime test failure (exit 101); restored, `cmp` identical |
| 8 | `a_write_region_is_hidden_but_mounted` | behavior/runtime test failure (exit 101); restored, `cmp` identical |
| 9 | `a_target_hidden_by_the_simple_view_does_not_switch_the_content_view` | behavior/runtime test failure (exit 101); restored, `cmp` identical |
| 10 | `held_input_counts_only_what_the_member_changed` | behavior/runtime test failure (exit 101); restored, `cmp` identical |
| 11 | `held_input_counts_only_what_the_member_changed` | behavior/runtime test failure (exit 101); restored, `cmp` identical |
| 12 | `a_request_without_a_known_result_is_counted_as_unconfirmed_not_as_input` | behavior/runtime test failure (exit 101); restored, `cmp` identical |
| 13 | `switch_step_asks_only_when_something_is_held` | behavior/runtime test failure (exit 101); restored, `cmp` identical |
| 14 | `the_registry_forgets_a_source_that_is_dropped` | behavior/runtime test failure (exit 101); restored, `cmp` identical |
| 15 | `the_header_shows_the_work_mode_on_every_area` | behavior/runtime test failure (exit 101); restored, `cmp` identical |
| 16 | `the_work_mode_region_is_outside_main_once_per_page` | behavior/runtime test failure (exit 101); restored, `cmp` identical |
| 17 | `the_mode_is_announced_only_after_an_explicit_switch` | behavior/runtime test failure (exit 101); restored, `cmp` identical |
| 18 | `the_share_selection_is_hidden_in_the_simple_view` | behavior/runtime test failure (exit 101); restored, `cmp` identical |
| 19 | `the_handoff_preview_and_export_are_hidden_but_the_exported_bytes_stay` | behavior/runtime test failure (exit 101); restored, `cmp` identical |
| 20 | `the_handoff_preview_and_export_are_hidden_but_the_exported_bytes_stay` | behavior/runtime test failure (exit 101); restored, `cmp` identical |
| 21 | `held_handoff_counts_member_edits_delivery_drafts_and_unconfirmed_commands` | behavior/runtime test failure (exit 101); restored, `cmp` identical |
| 22 | `the_app_renders_the_locale_of_the_request_cookie` | behavior/runtime test failure (exit 101); restored, `cmp` identical |
| 23 | `the_signed_out_frame_has_no_work_mode` | behavior/runtime test failure (exit 101); restored, `cmp` identical |
| 24 | `held_home_input_counts_only_unsent_or_unconfirmed` | behavior/runtime test failure (exit 101); restored, `cmp` identical |
| 25 | `held_sharing_counts_selection_and_preview_but_not_twice_for_a_request` | behavior/runtime test failure (exit 101); restored, `cmp` identical |
| 26 | `held_marks_count_pending_and_retained_requests_only_once` | behavior/runtime test failure (exit 101); restored, `cmp` identical |
| 27 | `held_agreement_counts_changed_refinement_and_unconfirmed_requests` | behavior/runtime test failure (exit 101); restored, `cmp` identical |
| 28 | `held_preview_counts_an_open_step_but_not_the_request_counted_by_its_owner` | behavior/runtime test failure (exit 101); restored, `cmp` identical |
| 29 | `the_home_offers_no_topic_form_in_the_simple_view` | behavior/runtime test failure (exit 101); restored, `cmp` identical |

### Final verification (2026-11-18)

All commands exported `CARGO_TARGET_DIR=/mnt/build/cargo-magicpot`; cargo invocations were sequential. Full command output is under `/tmp/view-mode-1210b/`, with command/exit/wall-seconds recorded in `final-checks.tsv`. Wall time includes compilation; unit execution itself was 0.16s/0.36s/0.30s/0.69s for V1/V2/V3/full, and 0.02s for HTTP access. No browser runtime is included or claimed.

| Check | Exit | Numeric result | Wall seconds | Log |
|---|---:|---|---:|---|
| V1 plan web-lib filters | 0 | 104 passed, 0 failed | 50 | `v1-final.log` |
| V2 plan web-lib filters | 0 | 792 passed, 0 failed | 1 | `v2-final.log` |
| V3 plan web-lib filters | 0 | 628 passed, 0 failed | 0 | `v3-final.log` |
| `cargo test -p ideapot-web --features server --lib` | 0 | 1197 passed, 0 failed, 0 ignored | 1 | `web-lib-final.log` |
| `cargo test -p ideapot-server --test work_mode_access` | 0 | 1 passed, 0 failed; 4 member commands and cookie-independent outsider read/submit refusals | 42 | `server-access-final.log` |
| `cargo xtask experience-check --self-test` | 0 | 14 rules, planted violations detected, negative fixtures clean | 0 | `experience-self-final.log` |
| `cargo xtask experience-check` | 0 | 0 violations / 1635 scoped items | 6 | `experience-final.log` |
| `cargo xtask verify` | 0 | ALL GUARDS PASSED; 42 passing guard lines | 66 | `verify-final.log` |
| `cargo fmt --check` | 0 | 0 formatting differences | 3 | `fmt-final.log` |
| workspace all-target clippy, pg+turso, `-D warnings` | 0 | 0 warnings | 64 | `clippy-workspace-final.log` |
| wasm32 web clippy, `-D warnings` | 0 | 0 warnings (server/test-only cookie parser cfg corrected after the initial dead-code failure) | 15 | `clippy-wasm-fixed.log` |
| `npm --prefix e2e run check:helpers` | 0 | 0 violations / 79 spec files | 2 combined static seconds | `helpers-final.log` |
| `npm --prefix e2e run check:helpers:self-test` | 0 | R1–R8 positive controls pass | included above | `helpers-self-final.log` |
| Playwright `test --list`, dummy env incl. demo passwords and budget 1500 | 0 | 241 tests / 79 files; no browser launched | 3 | `playwright-list.log` |
| TypeScript ES2024, `/tmp/tsenv`, all e2e | 2 | 0 new errors; exactly 7 acknowledged pre-existing `concept-relations.spec.ts` errors | included above | `tsc-final.log` |
| new-spec structural selectors | 0 | 0; existing specs retain 23 `:scope >` lines | — | `new-spec-selector-hits.log` |
| read-control inventory | 0 | 26 explicit keep sites, matching the table above | — | source inventory |
| guard-removal checks | expected 101 each | 29 behavior/runtime failures; 29 restored byte-identically by `cmp` | 47–51 each | `guard-1.log` … `guard-29.log` |
| repository handoff invariants | 0 | root `target/` absent; staged files 0 | — | final handoff command output |

The TypeScript exception is the one explicitly identified in the assignment: lines 106, 220, 274, 352, 378, 406 and 419 in the unchanged `concept-relations.spec.ts`. They were not hidden, ignored or weakened. The assignment substitutes the stated narrow native/wasm clippy checks for the plan's extra per-batch cargo checks and reserves compose/browser/manual verification for the orchestrator. No new blocker remains.



## Plan Change Log

- 2026-11-15 계획 결정: 사용자 승인 — USER-DECISION DEFAULTS 1–14를 쓰인 그대로 채택한다(모드 영역 자리, 기본 거부 게이트, 보조 패널 여닫기 남김, 미리보기 통째 숨김, 결과 불명 요청은 전체작업에서만 확인, 남은 것이 있을 때만 확인 단계, 클라이언트가 쓰는 `ip_work_mode` 쿠키, 탭 맞춤 없음, 링크 문구 그대로, 로그아웃·표시 언어 남김, 읽음 표시·알림 설정 숨김, 브라우저 단위 기억, 새 스펙 하나 +1/+5/+1, 위험 `high`).
- 2026-11-15 계획 결정: 사용자 — 위험 `high` 확정. 계획 단계 STOP 없음(B1–B3는 빌드 중 발견될 때만의 조건으로 그대로 둔다). 의존 이름(12.11·12.16·12.20·12.17·12.18)의 재확인은 그 엔트리들이 커밋된 뒤 빌드 시작 때 한다.
- 2026-11-16 계획 갱신(사용자 결정 없음): 12.16·12.20·12.17·12.18이 커밋된 HEAD `2d89f16`에 맞춰 모든 의존 이름·줄을 `git show HEAD:`·`git grep HEAD`로 다시 확인했다. 바뀐 것: (1) 표기 — plan-only 의존 이름 없음, 계약의 옛 줄 번호는 그대로 두고 Code Map이 정본. (2) Code Map 전부 새 줄(`form.rs` 6697줄 — `FormToggle` :1347·`FormRegion` :1399·`FormDisclosure`/`FormDisclosureView` :1427/:1466·`FormShell` :1506(`blocked_by`)·`FormModel` :1763·`FormStore` :2108·`use_form_store_with` :2269; `app_shell.rs`에서 `AreaHeading` 없어짐; `context_header.rs` 아홉 화면; i18n 2048부터). (3) 읽기 컨트롤 표시를 확정(아홉 화면의 첫 읽기 `Read again`, attention `Read again`, 전달 `Download JSON`·`Copy JSON` 추가)하고 사라지는 `ActionControl`을 전부 나열; e2e 허용 목록에 원시 읽기 버튼 `Reload official content`·`Retry official content` 추가. (4) `WriteRegion` 대상 추가 — 패널 공유 선택 `SelectionBox`(`CheckOption`이라 기본 거부에 안 걸림), 12.17 전달 `PreviewResult`·`ExecutionArea`(USER-DECISION 4를 전달 미리보기에 그대로 적용), 공식화 미리보기·편집기 줄 확정; HEAD에 없는 `command.rs` 원시 복구 버튼 항목 삭제. (5) 저장소 밖 보존 입력 등록에 `HandoffState`·attention 읽음 표시 보존 요청 추가. (6) 모드 상태 줄을 live region이 아니게 바꾸고 명시 전환 뒤에만 채우는 `#work-mode-announce`를 둠(살아 있는 접근 취소로 header → 독립 자리로 다시 그려질 때 아무것도 알리지 않음 — 12.18 "도착 거절은 알리지 않는다"). (7) 12.17·12.18 리뷰 교훈을 Design Notes "리뷰 교훈 적용"과 시험·스펙에 반영(스펙 5에 살아 있는 취소·같은 자리 회복 추가, 확인 문장의 역할 단언, `expect.poll` 수집). (8) e2e 수치: 78 files / 236 tests / `existing` 77 → **79 / 241 / 78**. (9) 시드·열기 helper를 커밋된 이름으로(`openConcepts`·`openImpactReview`·`openArtifacts`·`openHandoff`·`openClientRelay`·`openSettings`·`seedMembersTopic` 등) 바꾸고 S-06·S-09·S-10·S-11·S-12 양성 대조 이름을 정확히 적음. 고정된 `<intent-contract>`, 승인된 USER-DECISION 1–14, 빌드 중 STOP B1–B3는 그대로. 새 STOP 없음.

## Review Triage Log
- 2026-11-18 — **Approved transport correction (Main):** the plan's literal `POST /api/submit_workbench` answered **405** because Dioxus registers a signature-hashed path. `read_topic_workbench` is `#[cfg(feature = "server")]` only, not `#[server]`; the real HTTP read is `read_topic_workbench_reflected`. V4 resolves real registered endpoints from the Dioxus inventory, exercises the reflected HTTP read with a successful member-read positive control, compares outsider status/body bytes across all four cookies, and confirms all four successful commands by the owner's direct read. The fixture supplies both the task-local principal and request extension, as production auth does (Dioxus dispatch can cross a task boundary). No product endpoint or signature was changed.
- 2026-11-18 — Initial V1 filter exposed the resumed App's nested `use_signal` inside `use_context_provider` (hook borrow panic); the signal now precedes the provider, covered by guard 22. A proposed extra login-route condition survived mutation because AppLayout already owns that boundary; the redundant condition was removed instead of retaining dead weight. Guard 23 disables the real AppLayout identity filter and fails the signed-out-frame test.
- 2026-11-18 — Wasm clippy exposed that cookie parsing is server/test-only (the browser hydrates the server-cached mode). Both parser methods now compile only under `cfg(any(feature = "server", test))`, rather than suppressing dead-code warnings or adding a browser-only cookie read. The corrected wasm clippy passed with 0 warnings.

- 2026-11-19 — **리뷰 라운드 1(4관점) 수정.** (F1, P2×2 중복) 보유 입력 레지스트리가 스토어 밖 요청 소유자 넷을 빠뜨렸다: 보조 패널 세션 동작(`opening`/`resuming`, `held_by_session`), 문구 제안 요청(`held_by_suggestion`), 전문가 주고받기(`sent_actions`·`answer_withdrawals`, `held_by_experts`), 온라인 재수입(`held_by_import`). 넷 모두 `use_held_input`으로 등록 — 결과 불명·진행 중 요청 하나당 패널의 미확정 한 단계로 센다(확정 거절은 세지 않음). 각 헬퍼 단위 테스트 추가. (F2, P2×2 중복) 공유 정책 기본값이 닫힌 폼에 자동 적용될 때 시작 기준점이 안 따라가 미접촉 폼도 미전송 입력으로 물었다: `FormModel::edit_implied`(미접촉 폼만 기준점이 따라감)을 만들고 `AudienceDefault`를 그 경로로 보낸다. 회귀 테스트(미접촉·명시적 선택 후·등록 성공 후 재적용·이미 수정된 폼). (F3, P2) 공식 미리보기와 그 안에서 연 문구 다듬기가 두 단계로 세졌다: `held_by_preview`가 공식화·다듬기 요청 및 다듬기 입력을 한 단계로 병합(미확정 우선). 테스트 갱신. (F4, P3) README의 "모든 기기에서 Full work로 시작" 문장을 기억된 쿠키 우선으로 수정.


## Design Notes

**상태와 쿠키.** 모드는 두 층이다. `App`의 `WorkModeState.chosen`(브라우저 선택 — 수화 때 `use_server_cached`로 서버와 같은 값, 이후 클라이언트 신호)과 `ShellFrame`의 `WorkModeScope { chosen, applies }`(로그인한 프레임에서만 적용). 컨트롤·폼은 `use_simple_view()`만 부른다 — 제공자가 없으면(시험·로그아웃) `false`.

```rust
// work_mode.rs (모양만)
pub(crate) fn use_simple_view() -> bool {
    try_use_context::<WorkModeScope>().is_some_and(|scope| scope.applies && (scope.chosen)() == WorkMode::Simple)
}
// 전환: chosen.set(next); crate::section_scroll::remember_work_mode(next); announced += 1; focus_element_when_settled("work-mode-switch")
```

쿠키 쓰기 스크립트(`remember_work_mode`): `document.cookie = 'ip_work_mode=' + tag + '; Path=/; Max-Age=31536000; SameSite=Lax' + (location.protocol === 'https:' ? '; Secure' : '');` — 값은 `WorkMode::tag()`의 두 토큰뿐(입력 없음). 탭끼리 즉시 맞추지 않는다(USER-DECISION 8).

**자리와 마크업(`WorkModeControl`).** 사안 표면(아홉 영역 열 주소 모두 — `ContextHeader`가 있는 모든 곳)은 `header.context-header`의 마지막 자식, 그 밖의 로그인 화면(공간 홈·없는 경로·거절·목록 읽는 중)은 `app-content` 안 `NavToggle` 다음·`{body}`(`#main-content`) 앞의 독립 영역(`data-component="context-header"` 없음 — `app-shell.spec.ts:136`·`:153`, `live-updates.spec.ts:149`의 "context-header 0개" 단언 유지). 페이지마다 하나, 늘 `main` 밖.

```
div#work-mode.work-mode [role=group][aria-label=WorkModeLabel]
  p#work-mode-state.work-mode__state                 WorkModeFull | WorkModeSimple   (live region 아님)
  (간단보기) p#work-mode-note.work-mode__note        WorkModeSimpleNote
  ActionControl#work-mode-switch Secondary stays_in_simple
      label WorkModeToSimple | WorkModeToFull; 간단보기: described_by "work-mode-note"
      묻는 동안: expanded Some(true), controls "work-mode-confirm"
  p#work-mode-announce.visually-hidden [role=status]  비어 있음; 명시 전환 뒤에만 span{key: 전환 번호} 안에 WorkModeFull|WorkModeSimple
  (묻는 동안) section#work-mode-confirm.work-mode__confirm [aria-label=WorkModeAskLabel]
      FeedbackMessage#work-mode-unsent Warning   (unsent > 0)
      FeedbackMessage#work-mode-unconfirmed Warning (unconfirmed > 0)
      div.action-row: ActionControl#work-mode-keep Primary WorkModeKeep · ActionControl#work-mode-stay Secondary WorkModeStay
```

알림은 `AppLayout`(`app_shell.rs:50`)의 `ViewRefreshed` 줄(커서로 키를 준 `span`)과 같은 모양이다: 상태 줄은 live region이 아니고, 전환 번호(`WorkModeControl` 지역 `Signal<u64>`, 0이면 비어 있음)가 바뀔 때만 알림 줄이 그 문장을 갖는다. 그래서 처음 그릴 때·사안 목록이 늦게 와 독립 자리 → header로 옮겨 그릴 때·살아 있는 접근 취소로 header → 독립 자리로 옮겨 그릴 때(12.18 `use_refusal_announced` `refusal.rs:56`이 그 취소만 `role=alert`로 알림) 모드 영역은 아무것도 알리지 않는다. 묻는 상태(`asking: Signal<bool>`)도 지역 상태다(서버 요청·`spawn` 없음 — 화면보다 오래 사는 작업이 없다). 수는 묻는 동안에만 등록부를 읽는다(그동안 입력이 바뀌면 문장이 따라 바뀜; 묻지 않을 때 머리가 키 입력마다 다시 그려지지 않게). `#work-mode-switch`를 다시 누르면 `Stay`와 같다. `Stay` → `asking=false`, 포커스 `#work-mode-switch`. `Keep` → `To(Simple)` 적용(쿠키 포함), 포커스 `#work-mode-switch`. 자리 이동은 새 인스턴스라 묻는 상태를 버린다(머물기와 같음).

id 규칙: 모드 영역의 id는 모두 `work-mode` 접두이고 화면에 하나다. 폼 접미(`-form`·`-form-element`·`-status`·`-note`·`-submit`·`-toggle`·`-toggle-reason`·`-close`·`-outcome`)와 겹치지 않게 `work-mode`를 폼 `base`로 쓰지 않는다(`#work-mode-note`는 폼의 `{base}-note`가 아님 — 코드 주석으로 적음).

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

**분류 규칙 R(`stays_in_simple`).** 컨트롤이 간단보기에 남는 것은 (a) 누름이 무언가를 기록하는 서버 함수를 보내지 않고(읽기 `read_*`·`list_*`·`load_*` 또는 없음) (b) 기록을 보내기 위한 단계를 열거나 준비하거나 확정하지 않을 때만이다. 남음: 읽기 토글(자료 열기·닫기, 버전 열기, 보조 패널 열기·닫기, nav 열기), 콘텐츠 뷰 선택, `Read again`·실패한 읽기의 재시도, 로그아웃, 표시 언어, 이미 화면에 있는 바이트의 내려받기·복사, 모드 전환. 숨김: 모든 폼 여는 버튼·제출·닫기, 미리보기 여는 버튼·닫기(공식화·공유·전달·결과 중계·온라인 미리보기), 확인/유지 쌍(철회·공유 중지), `Use this answer`·`Ask again`·`Ask AI about this objection`·`Open private session`·`Resume session`·`Clear selected objection`, 결과 불명 재시도·복구(`Send the mark again` 포함), 다시 가져오기, 재전달 준비·취소, 내보내기, 읽음 표시, 설정 변경. 판단이 갈리면 숨김(기본 거부 — 잊은 쓰기 버튼은 자동으로 숨는다). 이 규칙을 CONVENTIONS "Form conventions"에 적는다. HEAD의 분류 결과는 Code Map의 두 목록이다.

**재고 조사(V2 첫 작업 — HEAD에서 한 번 돌림, 결과 = Code Map).** (1) `ActionControl {` 사이트 전부를 규칙 R로 분류(남김만 표시); (2) `ActionControl` 아닌 원시 `button {`·`input {`·`textarea {`·`select {`·`form {`(제품 모듈, `components/`와 시험 모듈 제외) — 쓰기면 `WriteRegion`, 읽기면 그대로(HEAD: 원시 버튼은 `official.rs` 읽기 둘뿐; 원시 `form`은 `claim_form.rs:460`(폼 영역 안)·`wording_refinement.rs:543`(감쌈)·`workspace_nav.rs:509` 로그아웃·`locale_switch.rs`·`login.rs`); (3) `InputControl`·`SelectControl`·`ChoiceGroup`·`CheckOption`·`RadioOption`·`FileControl`이 `FormShell`·`FormRegion` 밖이면 `WriteRegion`(HEAD: `SelectionBox`·공유 받는 이·문구 다듬기 편집기); (4) 렌더링·effect가 스스로 보내는 기록 명령(누름 없이) — HEAD에서 찾지 못함, 생기면 STOP B2; (5) `FormStore` 밖에서 입력·보존 요청을 들고 있는 상태 — HEAD: 홈 폼, `SharingState`, 공식화 미리보기·`Refinement`, `HandoffState`, attention 읽음 표시 → `use_held_input` 등록. 명령: `git grep -n 'ActionControl {' -- crates/web/src`, `git grep -nE '^\s*(button|input|textarea|select|form) \{' -- crates/web/src ':!*tests*' ':!crates/web/src/components'`, `git grep -nE '(InputControl|SelectControl|ChoiceGroup|CheckOption|RadioOption|FileControl) \{' -- crates/web/src`. 결과 표를 Implementation Notes에(Code Map과 다르면 그 행만 분류하고 이유를 적음).

**보존 입력(`holds_input`·`pending`·등록부).** `FormModel::holds_input()`은 "구성원이 이 양식의 초안을 시작한 값에서 바꿨다": `FOLLOWS_READ` 종류는 `!following`(첫 손댐이 고정 — 고정 뒤 같은 값으로 되돌려도 입력으로 셈, 보수적), 그 밖은 `draft != start`(`start`는 기본값, `reset` 뒤 기본값, 확정 뒤 `S::after_success(previous)` — 그래서 `after_success`가 남긴 값은 입력이 아님). `FormStore::pending()`은 슬롯마다 `unsettled()`이면 `unconfirmed += 1`, 아니고 `holds_input()`이면 `unsent += 1`(한 양식은 한쪽에만). 등록부 `HeldInputs`는 `Signal<Vec<(u64, Callback<(), Held>)>>`; `use_held_input(source)`는 마운트 때 등록하고 `use_drop`으로 지운다(제공자 없으면 아무것도 안 함). `use_form_store_with`에서 등록하므로 HEAD의 저장소(`git grep use_form_store` 73곳 — 12.11 개념, 12.16 영향, 12.17 산출물, 12.18 고객 중계·설정 포함)가 모두 자동으로 들어간다. 저장소 밖(같은 뜻으로 등록): 홈 — `unconfirmed` = `submitting || outcome == Some(Unknown)`, 아니면 `unsent` = 제목·목적 중 하나라도 비어 있지 않음; `SharingState`(`sharing_preview.rs:53`) — `retry`·`stop_retry`가 있거나 `busy`면 `unconfirmed` 1, 아니고 미리보기가 열렸거나 `selection`이 비어 있지 않으면 `unsent` 1; 공식화 — 미리보기가 열려 있거나 `Refinement`(`wording_refinement.rs:170`)가 시작값과 다르면 `unsent` 1, 보내는 중·불명이면 `unconfirmed`; `HandoffState`(`handoff_forms.rs:647`) — 내보내기·전달 기록의 보존 요청이 보내는 중·불명이면 그 수만큼 `unconfirmed`, 아니고 `member_edits`(12.17 `MemberEdits` :206 — 구성원이 바꾼 것)가 비어 있지 않거나 전달 기록 초안이 있으면 `unsent`; attention 읽음 표시 — 보존된 표시 요청이 보내는 중·불명이면 `unconfirmed` 1. 화면이 가진 착지(12.17 `DraftLandings` `artifact_forms.rs:945`·`KindLandings` :962·`HandoffState.delivery_landing` `handoff_forms.rs:679`, 12.18 `RelayLandings` `client_relay_forms.rs:3984`)는 입력이 아니라 세지 않는다.

**리뷰 교훈 적용(12.21·12.15·12.7·12.9·12.22·12.11·12.16·12.20·12.17·12.18).**
- 프레임 소유: 모드 상태는 `App`, 등록부는 `ShellFrame`, 묻는 상태·알림 번호는 `WorkModeControl` 지역 — 화면보다 오래 사는 `spawn` 없음. 폼 상태는 지금처럼 프레임이 가지고, 간단보기는 그것을 숨길 뿐 지우지 않는다(초안·보존 요청·여닫음·고정·`away`·착지 대기 그대로).
- 읽기: 모드는 열네 프레임 읽기(`FrameRead` `topic_frame.rs:110`·`FrameLatch` :155), live update 커서마다의 새 읽기, 거절 회복(`use_panel_read_while` :583·`use_plain_panel_read_while` :928의 회복 전용 `Topic` 깨움 — 변화·읽기마다 한 번, 더 오래된 거절마다 한 번 더), 알림 설정 읽기의 마지막 정상값 보존을 바꾸지 않는다. 실패한 읽기 뒤 보존된 기록을 현재처럼 보이지 않는 규칙도 그대로(간단보기는 그 화면을 다시 그리지 않음 — 같은 컴포넌트가 버튼만 덜 그린다).
- 거절과 알림: 간단보기 중 살아 있는 접근 취소 → `topicRevoked`(`main` 안 `role=alert`)가 알려지고 모드 영역은 독립 자리로 조용히 옮겨지며 간단보기 유지; 도착 거절(처음부터 거절된 주소)은 알리지 않음(모드 영역도 알림 없음); 같은 자리 회복(구성원 재추가 → `Topic` 변화 → 그 자리 회복)이면 다시 header 안 모드 영역, 여전히 간단보기, 쓰기 컨트롤 0.
- 착지: `Landing` 변형·`hidden_by_official_view` 판정을 더하지 않는다(모드는 착지 대상이 아님). 간단보기 중 확정된 기록의 착지는 지금 규칙 그대로(기록은 읽기 내용이라 보임); 포커스는 편집 중인 필드를 빼앗지 않는다(`FocusScope` — 간단보기에는 편집 중인 필드가 없음); 간단보기 때문에 숨겨진 대상은 콘텐츠 뷰를 바꿔 드러내지 않는다(`data-work-mode-hidden`).
- 결과 불명·보존 요청: 간단보기에서는 확인 불가(USER-DECISION 5), 전체작업으로 돌아오면 같은 폼·같은 요청(같은 command id·바이트)이 `action_offered`(:2058 — 허용 **또는** 진행 중·불명)대로 그대로 제시된다(권한이 사라졌어도).
- 차단 이유는 한 번: 간단보기에서는 여는 버튼과 그 이유(`opener_reason_id` :1337)가 함께 없고, 폼의 제출(`FormShell` `blocked_by`)은 숨은 폼 안이라 보이지 않는다; 전체작업으로 돌아오면 이유가 다시 정확히 한 번(여는 버튼 옆) 그려진다(V2 시험).
- DOM id: `work-mode*`는 화면에 하나(머리 또는 독립 — 동시에 둘이 아님); 폼 접미와 겹치지 않음(위 "id 규칙"). AD-8: 모드 영역에 UUID·사안 제목·기록 id 없음, 거절·없는 사안 주소에서 바이트까지 같음(`FRAME_PATTERNS` 시험이 그대로 통과).
- 문구 순서: 모드 영역은 머리의 **마지막** 자식이라 머리의 기존 내용 `innerText`는 앞부분 그대로(빈 줄·`p` 구분 포함)이고, 독립 자리는 `main` 앞이라 `main`의 `innerText`가 그대로다; 기존 `body` 비교 단언(아래 "e2e 이전")은 비교하는 두 상태가 같은 모드라 같다.
- 상태 문장의 역할: 확인 문장 두 개는 각각 자기 `FeedbackMessage`(`role=alert`); e2e는 문장과 역할을 함께 단언한다(`expectFormStatus`/`expectFormOutcome`과 같은 강도 — 모드 영역용 `expectWorkModeConfirm`); 폼 상태 줄 단언은 그 두 helper로만.
- e2e: 구조 선택자·`:scope >` 연쇄를 새로 쓰지 않는다(모두 id); 비동기로 채워지는 화면의 쓰기 컨트롤 수집은 `expect.poll`(정해진 상한)로; 회원 간 비교를 하지 않으므로 `withoutParagraphs`는 쓰지 않음; 시간 대기 없음; 모든 스펙 구조 선택자 grep(Verification).

**클래스(`@design-components`, 토큰만).** `.work-mode`(flex, wrap, 간격·정렬은 `context-views`·`freshness`와 같은 토큰), `.work-mode__state`(시안 `.mode` — `control-border` 테두리·작은 반경·안쪽 여백, 콘텐츠 뷰 선택 모양과 다름), `.work-mode__note`(한 줄 전체), `.work-mode__confirm`(한 줄 전체, grid 간격), `.write-region { display: contents }`·`.write-region[hidden] { display: none }`(`display: contents`가 UA `[hidden]`을 덮지 않게). `WriteRegion`은 `div.write-region[hidden?][data-work-mode-hidden?]`. 알림 줄은 기존 `.visually-hidden`(:874).

**카탈로그(`// <12.10>`, 정확 문장, `example_index` 2048–2058).**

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

"저장되지 않음"·"새로 고침"은 EXPERIENCE :211("실제 보존 상태와 저장/보류/전환 취소 중 가능한 행동을 알리고")이 요구하는 사실이라 E6의 저장·전송 용어 금지(`Reload …`·`Retry …`·`Read at` 같은 기술 문구)와 충돌하지 않는다 — 문장은 기술 용어가 아니라 구성원이 할 행동을 말한다. "다른 사안·공간 홈"은 사실이다: 폼 상태는 사안 프레임(사안마다)·홈 화면 컴포넌트가 가진다(12.17 `HandoffCommands`의 재연결 보존 요청은 결과 불명 문장 쪽으로 세어지고 그 문장은 "전체작업에서만"만 말함 — 사실과 어긋나지 않음).

**시험(`web` 단위·SSR, 영어·한국어; 가드 = 그 줄을 지우면 실패).**
- V1 `work_mode.rs`: `the_mode_cookie_is_read_from_every_field_first_match_wins_unknown_is_full`(없음·`full`·`simple`·`bogus`·`x_ip_work_mode=simple`·두 필드·앞이 이김); `the_mode_tag_round_trips`; `switch_step_asks_only_when_something_is_held`(Full+0 → To(Simple), Full+unsent → Ask, Full+unconfirmed → Ask, Simple+held → To(Full)); `the_mode_is_announced_only_after_an_explicit_switch`(첫 렌더·다시 마운트 → `#work-mode-announce` 비어 있음; 전환 → 그 문장 하나). `context_header.rs`: `the_header_shows_the_work_mode_on_every_area`(`Area` 아홉 모두, 사실 있음/없음/다른 사안의 사실 — `#work-mode` 하나, 상태·버튼 이름; 간단보기 하네스에서 안내·`aria-describedby`; 콘텐츠 뷰 그룹 `Content view`와 다른 이름; 모드 영역이 `header`의 마지막 자식). `a11y_shell_keyflow_tests.rs`: `the_work_mode_region_is_outside_main_once_per_page`(홈·없는 경로·`FRAME_PATTERNS` 열 주소의 거절·사안 개요: `id="work-mode"` 정확히 1, `#main-content` 앞, 홈·거절에서는 `data-component="context-header"` 안이 아님, 거절 열 주소의 모드 영역 HTML이 모두 같음); `the_signed_out_frame_has_no_work_mode`(`/login` 신원 없음·있음, 간단보기 하네스에서도 `Sign in` 있음 — 양성 대조: 로그인 홈엔 있음). `ssr_pipeline_tests.rs`: `the_mode_cookie_selects_the_server_rendered_mode`(`ip_work_mode=simple` → `Work mode: Simple view · read-only`, `ip_work_mode=bogus`·없음 → `Work mode: Full work`, `ip_locale=ko; ip_work_mode=simple` → 한국어 문장). `locale_ssr_tests.rs`: `the_work_mode_region_renders_korean`(두 모드 + 확인 영역 두 문장·두 버튼 정확 문장, 영어 값 없음). `i18n.rs`: `work_mode_english_equals_the_contract_sentences`(위 표 영어 그대로).
- V2 `controls.rs`: `a_write_control_is_not_drawn_in_the_simple_view`(Simple+applies → 버튼·`{id}-reason` 없음; Full → 있음, `blocked_reason`이면 `-reason`이 정확히 하나 — 양성 대조); `reading_controls_stay_in_the_simple_view`(`stays_in_simple` → 있음); `the_sign_in_screen_keeps_its_controls_whatever_the_mode`(applies=false + Simple → 있음). `form.rs`: `an_open_form_is_hidden_but_kept_in_the_simple_view`(열린 `FormDisclosure`와 `FormDisclosureView` 둘 다 → 영역 `hidden`·`data-work-mode-hidden`, 자식 입력 값 그대로 렌더, 여는 버튼 없음, `FormOutcome` 문장 남음; Full → 보임); `a_standing_form_is_hidden_but_kept_in_the_simple_view`(`FormShell` 단독, `blocked_by` 있는 경우 포함 — Full로 돌아오면 이유 하나·제출의 `aria-describedby`가 여는 버튼 이유를 가리킴); `work_mode.rs`: `a_write_region_is_hidden_but_mounted`. `section_scroll.rs`: `a_target_hidden_by_the_simple_view_does_not_switch_the_content_view`(세 스크립트 문자열에서 `data-work-mode-hidden` 확인이 `view-exploration` 클릭보다 앞). `a11y_shell_keyflow_tests.rs`: `the_home_offers_no_topic_form_in_the_simple_view`(`Open a topic` 없음, `#open-topic-form`이 `hidden` `write-region` 안에 그대로 렌더, `Your topics` 있음; 전체작업 하네스 — 양성 대조). `topic_screen_tests.rs`(프레임 하네스): `the_simple_view_draws_no_write_control_on_a_topic_screen` — 개요·근거와 주장·결정을 간단보기로 SSR, 숨지 않은 `<button`의 이름이 모두 Code Map "읽기 컨트롤 표시"의 것(양성 대조: 전체작업은 `Record a claim` 등 있음). `private_facilitator.rs`: `the_share_selection_is_hidden_in_the_simple_view`(`SelectionBox` → 숨은 `write-region` 안). `handoff_area.rs`(또는 `handoff_forms/tests.rs`): `the_handoff_preview_and_export_are_hidden_but_the_exported_bytes_stay`(미리보기·`Export bundle` 숨음, `Download JSON`·`Copy JSON`·기록 절 보임).
- V3 `form.rs`: `held_input_counts_only_what_the_member_changed`(가지마다 따로: 손대지 않은 일반 종류 false, 입력 true, 시작값으로 되돌림 false; FOLLOWS_READ 손대지 않음 false, 고정 뒤 true; `after_success`가 값을 남기는 시험 종류(`DocDraft` :5673·`after_success` :5809 모양)의 확정 뒤 false; `reset` 뒤 false); `a_request_without_a_known_result_is_counted_as_unconfirmed_not_as_input`(`retry.pending`·`retry.unknown`·`uploading` 각각 → unconfirmed 1·unsent 0); `a_store_adds_up_its_slots`(슬롯 셋 → 합). `work_mode.rs`: `the_registry_forgets_a_source_that_is_dropped`(하네스에서 등록 컴포넌트를 내렸다 → 합 0); `switching_with_held_input_asks_first_and_stay_changes_nothing`(VirtualDom 이벤트 — `dioxus-html` serialize 선례: 확인 영역·두 문장(`role=alert`)·포커스 대상 id, `Stay` 뒤 모드 Full·쿠키 스크립트 0회); `keep_switches_and_the_forms_come_back_on_full_work`(`Keep` → Simple, 폼 `hidden`, 다시 전환 → 같은 값·열림). `home.rs`·`sharing_preview.rs`·`handoff_forms.rs`·`attention.rs`·`agreement.rs`: 각 저장소 밖 등록의 매핑 시험 하나씩(가지마다: 비어 있음 0, 입력만 unsent 1, 보내는 중·불명 unconfirmed 1 — 둘 다면 unconfirmed만).

**서버 접근 시험(`crates/server/tests/work_mode_access.rs`).** 한 `#[test]`(runtime 직접 — `operational_routes.rs`처럼 `DIOXUS_PUBLIC_PATH` 설정·정리). 소유자·구성원·외부인, 소유자가 연 사안, 구성원 추가(`topic_workbench_access.rs` 준비 그대로). 쿠키 `[None, "ip_work_mode=full", "ip_work_mode=simple", "ip_work_mode=bogus"]`마다: 구성원 `POST /api/submit_workbench`(`content-type: application/json`, 본문 `{"request": WorkbenchCommandWire}` — 단순 행동, 쿠키마다 새 command id) → 200, 본문이 `WorkbenchResultWire`로 풀림, 그 뒤 소유자 읽기에 넷 모두 기록됨; 외부인 같은 명령 → 상태·본문 바이트가 넷 모두 같고 첫 것(쿠키 없음)과 같음; 외부인 `POST /api/read_topic_workbench`(`{"topic_id": "…"}`) → 같음. 경로 `/api/{함수 이름}`은 e2e(`support.ts` `openTopicFromHome` :782의 `/\/api\/open_topic(?!_)/`)가 보이는 모양이다 — 구성원 200이 경로의 양성 대조. 시험 수가 0이면 실패로 본다.

**e2e helper(`support.ts` 먼저, 스펙은 helper만).**

| helper | 뜻 |
|---|---|
| `workMode(page)` | `#work-mode`(모드 영역 — 사안 표면은 header 안, 그 밖은 독립) |
| `workModeState(page)`·`workModeNote(page)`·`workModeAnnounce(page)` | `#work-mode-state`·`#work-mode-note`·`#work-mode-announce` |
| `workModeSwitch(page)` | `workMode(page).locator("#work-mode-switch")`(이름은 모드에 따라 `Switch to simple view`/`Switch to full work` — 단언은 정확 이름으로) |
| `switchToSimpleView(page, { held?: "keep" \| "stay" })` | 버튼을 누르고, 확인이 보이면 `held`대로(없는데 확인이 보이면 실패), 결과 상태 줄·알림 줄 문장·포커스(`#work-mode-switch`)를 기다림 — `held: "stay"`면 확인이 사라지고 Full 그대로임을 기다림 |
| `switchToFullWork(page)` | 누르고 `Work mode: Full work`·알림 줄·포커스 기다림(묻지 않음 — 확인 영역 0개 단언) |
| `workModeConfirm(page)`·`expectWorkModeConfirm(page, { unsent?, unconfirmed? })` | `#work-mode-confirm`; 주어진 문장만 `#work-mode-unsent`/`#work-mode-unconfirmed`에 정확히, 각각 `role=alert`, 주지 않은 것은 0개 |
| `READ_ONLY_CONTROLS`·`isReadOnlyControl(name)` | 간단보기에 남는 정확 이름(HEAD): `Switch to full work`, `Open navigation`, `Sign out`, `한국어로 보기`, `Read again`, `Exploration view`, `Official view`, `Private questions`, `Close private questions`, `Open material`, `Close material`, `Open version ${n}`(정수 n의 정확 문장), `Try again`, `Retry topic refresh`, `Retry expert requests`, `Download JSON`, `Copy JSON`, `Reload official content`, `Retry official content` |
| `writeControls(scope)` | `scope` 안 `button`·`input:not([type=hidden])`·`select`·`textarea` 중 조상(자기 포함)에 `[hidden]`·`display:none`이 없는 것(닫힌 `details` 안은 **센다**)의 이름(버튼: 공백 정리한 `textContent`; 입력: 첫 `label`의 텍스트, 없으면 `aria-label`) 중 `isReadOnlyControl`이 아닌 것의 정렬된 목록. 스펙은 `await expect.poll(() => writeControls(scope)).toEqual([])`로만 씀(비동기로 채워지는 화면) |
| `cookieOf(page, name)` | `page.context().cookies()`에서 그 이름 |

`writeControls` 양성 대조(새 스펙 테스트 2 안): 간단보기의 `main`에 `button`("Planted write")을 심으면 목록이 `["Planted write"]`, `hidden` 부모 안에 심으면 `[]`, 닫힌 `details` 안에 심으면 `["Planted write"]`.

**새 스펙 `e2e/work-mode.spec.ts`(테스트 5개, `tracer_owner`·`tracer_observer`·`tracer_consultant`(표면 시드가 요구하는 대로), 영어, 시간 대기 없음; 상태마다 `expectExperienceFloor(workMode(page))`와 그 화면의 지금 바닥 호출 범위(같은 `exclude`)).**
1. `work mode starts in full work at every width and on a phone, changes only by the explicit switch and is remembered by the browser` — 새 컨텍스트 390×844 `isMobile`·`hasTouch`: 홈 `Work mode: Full work`·`Switch to simple view` 보임(nav 접힘 상태에서)·`Open a topic` 있음·`#work-mode-announce` 비어 있음; 1440 ↔ 390 바꿔도 그대로; 전환 → 상태·안내 정확 문장, 알림 줄 `Work mode: Simple view · read-only`, 포커스 `#work-mode-switch`(`Switch to full work`), 문서 요청 0·URL 같음; `cookieOf` — 값 `simple`, path `/`, sameSite `Lax`, httpOnly false, 만료 > 지금+300일; 새로 고침 → 문서 응답 본문(`waitForResponse` — 수화 전 HTML)에 `Work mode: Simple view · read-only`가 있고 `Open a topic` 없음, 알림 줄 비어 있음; 같은 컨텍스트 새 탭 → 간단보기; 다른 컨텍스트 → 전체작업; `signOut` → `/login`에 모드 영역 0·`Sign in` 있음 → 다시 로그인 → 간단보기; `ip_work_mode=bogus` 쿠키 컨텍스트 → 전체작업; 간단보기에서 1440 ↔ 390 → 그대로.
2. `simple view on the home, the overview and the main-flow areas leaves only reading and points to full work, and full work brings every control back` — 시드: `seedTopic`/`setupDecisionTopic`(근거·주장·자료·이해·결정)과 개인 질문 하나(`openPrivatePanel`·`openSession`). 전체작업에서 표면마다 `writeControls` 양성 대조(아래 표); 간단보기에서 S-01 홈(`attention` 항목 링크 보임), 개요, 근거와 주장(S-02+S-05: `Open material`·`Open version 1`은 됨, 그 본문 보임), 보조 패널 S-03(지난 답 보임, `writeControls(privatePanel(page))` `[]` — 공유 선택 확인란 없음), 공유 미리보기 S-04(전체작업에서 `shareItem`으로 열고 → 전환 `held: "keep"` → `sharingPreview` 보이지 않음 → 돌아오면 같은 선택), 이해와 입장(S-07), 결정(S-08 — 공식 뷰에서 `Reload official content` 남음)마다 `writeControls(page.locator("body"))` `[]`(`expect.poll`), `workModeNote` 정확 문장, `contextSummary` 보임, `goToArea`로 이동(모드 유지), 바닥 통과; 심기 양성 대조; 끝에 전체작업 → 각 여는 버튼 다시 보임.
3. `simple view on the other areas and the settings leaves only reading and points to full work` — 개념(S-06 `openConcepts`), 영향(S-09 `openImpactReview`), 산출물과 전달(S-10 `openArtifacts`·`openHandoff` — 내보낸 묶음이 있는 시드에서 `Download JSON`·`Copy JSON` 남음, `Export bundle`·`Choose what to hand off`·`Prepare a re-delivery` 없음), 고객 중계(S-11 `openClientRelay`), 설정(S-12 `openSettings` — 설정 값 표는 보이고 `Change your notification settings`·`Change the workspace default`·`Change the topic default` 없음) — 테스트 2와 같은 단언(전체작업 양성 대조 → 간단보기 `[]`·안내·요약·바닥), 관계 선택·영향 링크·초안 선택 같은 읽기 이동이 간단보기에서 됨.
4. `switching while editing says what is kept, can be cancelled, and full work brings back the open forms, their input and the request whose result was lost` — 근거와 주장: `Record a claim` 열고 본문 입력, `Revise purpose` 입력, `Propose invariant` `loseNextResponse` → `expectFormStatus(page, base, formUnknown)`; `Switch to simple view` → `expectWorkModeConfirm` `2 form(s) have input you have not sent. …`·`1 sent request(s) have no confirmed result yet. …`, 포커스 `Stay in full work`, 모드·쿠키 그대로; `Stay` → 확인 0·폼·값 그대로·포커스 스위치; 다시 → `Keep` → 간단보기, `writeControls` `[]`, 개요로 이동·돌아옴; `Switch to full work` → 확인 0, 세 폼 열림·같은 값·`expectFormStatus(… formUnknown)`; 같은 제출 → `commandId` 같음·같은 요청 본문·기록 하나·`expectFormOutcome`; 홈에서도: 제목만 입력 → 전환 → `1 form(s) …` → `Keep` → 돌아오면 같은 제목. 손대지 않은 열린 폼만 있을 때 → 묻지 않고 바로 전환(확인 0).
5. `switching keeps the place, the versions and the official view, moving between areas, topics and the home keeps the mode, and a live revocation keeps it without a second announcement` — 결정 화면에서 `openOfficialView` → `topicLine` 값 기록 → 간단보기 → URL·`topicLine`·`Official view` `aria-pressed=true`·공식 내용 보임 그대로, `html[data-client-ready]` 그대로; 영역 셋 이동·다른 사안·홈 → 간단보기 그대로; `noLeaks`/`onlyIds`로 모드 영역 innerHTML에 UUID·사안 id 없음; 접근 없는 사안 id와 없는 사안 id의 모드 영역 HTML이 같음(도착 거절 — 알림 줄 비어 있음, `topicRevoked` 0); 간단보기로 사안을 보는 중 CLI로 구성원 제거(`live-updates.spec.ts`의 방식) + `reconnect(page)` → `topicRevoked` 보임(`role=alert`), 모드 영역은 독립 자리·간단보기·알림 줄 비어 있음; 다시 추가 → 같은 자리 회복 → header 안 모드 영역·간단보기·`writeControls` `[]`; 끝에 전체작업.

| 표면 | 전체작업 양성 대조(정확 이름, 그 표면 시드에 있음 — 확인(HEAD) `en.rs`) |
|---|---|
| S-01 홈 | `Open a topic` |
| 개요 | `Mark as read`(시드에 attention 항목이 있을 때 — 없으면 이 행은 양성 대조 없이 `[]`만, Notes에 적음) |
| 근거와 주장·S-05 | `Record a claim`, `Register a material` |
| S-03 | `Write a private insight`(또는 세션이 없으면 `Open private session`) |
| S-04 | `Share`(미리보기 열린 동안) |
| S-07 | `Check your understanding`, `Record your stance` |
| S-08 | `Propose a decision wording` 또는 `Record your statement` |
| S-06 | `Create a concept`(`Add a meaning`) |
| S-09 | `Raise a participation objection`, `Register an execution` |
| S-10 | `Generate a draft`; 전달 화면 `Choose what to hand off`(`Record the delivery`) |
| S-11 | `Record a relay`, `Record the client's answer` |
| S-12 | `Change your notification settings`(설정 관리자면 `Change the workspace default`·`Change the topic default`) |

**e2e 이전.** 없음 — 모드 기본값이 전체작업이라 기존 스펙은 그대로다. 확인할 것(V5, 확인(HEAD) 줄): 모드 영역은 `main` 밖이라 `main.getByRole("button")` 0개(`experience-tracer.spec.ts:28`)·`topicRevoked`(`main` 안 alert)·거절 화면 `contextHeader` 0개(`app-shell.spec.ts:136`·`:153`, `live-updates.spec.ts:149`)·`body` innerText/ariaSnapshot 비교(`app-shell.spec.ts:157`·`:160`, `experience-tracer.spec.ts:32–33`, `access-boundary.spec.ts:167–187`, `topic-workbench.spec.ts:468–473`, `topic-screen.spec.ts:408–424`, `attention-list.spec.ts:315`, `sharing-defaults.spec.ts:259`, `ai-session.spec.ts:131–147` — 비교하는 두 상태의 모드 영역이 같음)·`page.content()` 누출 검사(모드 영역에 id·제목 없음)·nav·홈 `main` 정확 문장(locale SSR `nav_of`·`main_of`)은 그대로 통과해야 한다. 하나라도 바뀌어야 하면 STOP B3.

**수치.** HEAD(12.18 뒤) **78 files / 236 tests / `existing` 77**(README :1165·:1238, `playwright.config.ts` :5). 이 엔트리 **+1 file / +5 tests / `existing` +1** → **79 files / 241 tests / `existing` 78**.

**남김(deferred-work, 생기면 12.10 절).** (a) 탭끼리 모드 즉시 맞춤 없음(USER-DECISION 8). (b) 간단보기 기본 보기 예산 보고 없음(예산 측정 조건이 전체작업). (c) 링크 문구는 모드와 무관(USER-DECISION 9) — 내부 사용 뒤 다시 볼 것. (d) `official.rs`의 원시 `Reload official content`·`Retry official content`는 12.19 정리 대상(이 엔트리는 읽기로 남김).

**규모.** `oversized`. 예상: Rust 약 1,100–1,500줄(새 모듈 하나와 시험, 공용 컨트롤·폼 확장, 표시 약 25곳, 감싸기 6곳, 저장소 밖 등록 5곳), 서버 시험 약 200줄, e2e support 약 180줄 + 새 스펙 약 550줄, 문서.

## Verification

메인 검증자가 배치 끝마다 실행한다. cargo는 한 번에 하나, `CARGO_TARGET_DIR`은 환경 그대로, 대상을 이름으로(넓은 `cargo test -p ideapot-server` 금지).

**Commands:**
- V1–V4 뒤 각각: `cargo check -p ideapot-web --features server --all-targets` 과 `cargo check -p ideapot-web --features web --target wasm32-unknown-unknown` — 성공.
- V1: `cargo test -p ideapot-web --features server --lib -- work_mode context_header app_shell a11y_shell_keyflow ssr_pipeline locale_ssr i18n` — 통과; `cargo xtask experience-check` — `work_mode.rs` 포함 `0 violations`.
- V2: `cargo test -p ideapot-web --features server --lib -- controls form work_mode section_scroll home a11y_shell_keyflow locale_ssr topic_screen materials private_facilitator sharing_preview wording_refinement agreement handoff_area handoff_forms attention client_relay settings` — 통과; 그 뒤 `cargo test -p ideapot-web --features server --lib` — 통과(앞 엔트리 시험 전부; 수치를 Notes에 — 기본 거부가 다른 화면 시험을 깨면 그 컨트롤을 규칙 R로 다시 분류하거나, 시험이 간단보기를 쓰지 않으므로 깨질 수 없다는 점을 확인한다); `cargo xtask experience-check` — `0 violations`.
- V3: `cargo test -p ideapot-web --features server --lib -- form work_mode home sharing_preview wording_refinement agreement handoff_forms attention locale_ssr` — 통과.
- V4: `cargo test -p ideapot-server --test work_mode_access` — `running 1 test`·`1 passed`(0이면 실패).
- V5: `cargo test -p ideapot-web --features server --lib` — 통과; `cargo xtask experience-check --self-test` — exit 0; `cargo xtask experience-check` — `0 violations`; `cargo xtask verify` — ALL GUARDS PASSED; `cargo fmt --check`; `cargo clippy --workspace --all-targets --features ideapot-adapters/pg,ideapot-adapters/turso -- -D warnings`; `cargo clippy -p ideapot-web --features web --target wasm32-unknown-unknown -- -D warnings` — 경고 0; `npm --prefix e2e run check:helpers` 과 `npm --prefix e2e run check:helpers:self-test` — 통과; 구조 선택자 확인(모든 스펙) `git grep -nE '#work-mode|work-mode-|ip_work_mode|data-work-mode-hidden|write-region|:scope >' -- 'e2e/*.spec.ts'` — 새 줄 0(`:scope >`는 이 엔트리 전 줄 수 그대로; 나머지는 모두 `support.ts`); `git grep -n 'stays_in_simple' -- crates/web/src` — Implementation Notes 재고 표의 남김 행과 같은 수; PG·Turso compose(README :1283·:1302 절차, 새 프로젝트 이름) — 스택마다 `241 passed`(79 files), 실패 0.
- 가드 제거 검사(V1–V3, 하나씩 지우고 실패 확인 뒤 복원, 실패한 시험 이름을 Notes에): (1) `from_cookie_fields`의 첫 일치만 → 마지막 일치로 → `the_mode_cookie_is_read_from_every_field_first_match_wins_unknown_is_full`; (2) 알 수 없는 값 → `Simple` → 같은 시험; (3) `ActionControl`의 간단보기 early return 제거 → `a_write_control_is_not_drawn_in_the_simple_view`; (4) `!stays_in_simple` 조건 제거 → `reading_controls_stay_in_the_simple_view`; (5) `use_simple_view`의 `applies` 제거 → `the_sign_in_screen_keeps_its_controls_whatever_the_mode`·`the_signed_out_frame_has_no_work_mode`; (6) `FormRegion`의 `|| simple` 제거 → `an_open_form_is_hidden_but_kept_in_the_simple_view`; (7) `FormShell`의 `hidden` 제거 → `a_standing_form_is_hidden_but_kept_in_the_simple_view`; (8) `WriteRegion`을 `if !simple { children }`(언마운트)로 → `a_write_region_is_hidden_but_mounted`; (9) 스크립트의 `data-work-mode-hidden` 확인 제거 → `a_target_hidden_by_the_simple_view_does_not_switch_the_content_view`; (10) `holds_input`에서 `FOLLOWS_READ` 가지 제거(늘 `draft != start`) → `held_input_counts_only_what_the_member_changed`(FOLLOWS_READ 행); (11) `settle` 확정에서 `start` 갱신 제거 → 같은 시험(`after_success` 행); (12) `pending`에서 `unsettled` 먼저 보기 제거 → `a_request_without_a_known_result_is_counted_as_unconfirmed_not_as_input`; (13) `switch_step`의 Ask 가지 제거 → `switch_step_asks_only_when_something_is_held`·`switching_with_held_input_asks_first_and_stay_changes_nothing`; (14) `use_held_input`의 `use_drop` 제거 → `the_registry_forgets_a_source_that_is_dropped`; (15) `ContextHeader`의 `WorkModeControl`을 사실 블록 안으로 → `the_header_shows_the_work_mode_on_every_area`; (16) 독립 자리를 `{body}` 뒤로 → `the_work_mode_region_is_outside_main_once_per_page`; (17) 알림 줄을 늘 현재 모드 문장으로 채움(전환 번호 무시) → `the_mode_is_announced_only_after_an_explicit_switch`; (18) `SelectionBox`의 `WriteRegion` 제거 → `the_share_selection_is_hidden_in_the_simple_view`; (19) `HandoffBody`의 `PreviewResult`·`ExecutionArea` 감싸기 제거 → `the_handoff_preview_and_export_are_hidden_but_the_exported_bytes_stay`; (20) `handoff-export-download`의 `stays_in_simple` 제거 → 같은 시험(양성 쪽); (21) `HandoffState` 등록에서 `member_edits` 가지 제거 → 그 매핑 시험(`handoff_forms`의 `held_…`).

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

계획 단계에서 사용자에게 올릴 데이터 공백은 없다(모드는 `web`의 표시 상태이고 서버 데이터가 필요 없다). 2026-11-16 HEAD 갱신에서도 **새 STOP 없음**: 12.17·12.18의 새 표면은 모두 공용 컨트롤·폼 규약 위에 있어 같은 게이트로 덮이고, 12.17 전달 미리보기는 USER-DECISION 4(미리보기 단계 통째 숨김)를, 12.20 읽음 표시와 12.18 알림·공유 기본값 설정은 USER-DECISION 11을 그대로 따른다. 빌드 중 아래가 발견되면 멈추고 보고한다(괄호는 기본값):

- **B1 — 읽기가 쓰기 컨트롤 뒤에만 있다.** 어떤 표면의 읽을 내용이 기록 명령을 보내는 컨트롤로만 열린다(예: 세션을 열어야만 지난 답이 보임). (a) 간단보기에서 그 내용은 볼 수 없음으로 둔다(안내 문장이 전체작업으로 이끔) — **기본**; (b) 그 컨트롤을 간단보기에 남긴다(읽기 전용 계약 예외 — 사용자 승인 필요).
- **B2 — 누름 없는 기록 명령.** 렌더링·effect가 스스로 기록 명령을 보낸다(재고 (4)). (a) 간단보기에서 그 자동 명령을 보내지 않는다(`web`만 바뀜) — **기본**; 그것이 `web` 밖 변경을 요구하면 (b) 그대로 두고 deferred-work에 적는다 — 사용자 결정.
- **B3 — 기존 e2e 단언 변경 필요.** 모드 영역 추가로 기존 단언이 깨진다. (a) 모드 영역 자리를 옮겨(여전히 `main` 밖) 단언을 그대로 둔다 — **기본**; (b) 그 단언을 같은 강도로 옮긴다 — Notes에 이유.

**의존 이름(모두 확인(HEAD) `2d89f16` — plan-only 의존 없음).** `controls::{ActionControl :37, InputControl :109(readonly :122), ChoiceGroup :260, CheckOption :298, FeedbackMessage :441}`; `form::{FormStatus :109(Refused), use_landing :1266, FormOutcome :1322, opener_reason_id :1337, FormToggle :1347, FormRegion :1399, FormDisclosure :1427, FormDisclosureView :1466, FormShell :1506(blocked_by·submit_note·described_by), FormSpec :1655, FormModel :1763(draft·following·retry·uploading·generation; reset :1799·unsettled :1814·settle :2001), action_offered :2058, FormStore :2108(answers·owner·send; unsettled :2331), use_form_store_with :2269, Landing::hidden_by_official_view :525, 시험 DocDraft :5673·after_success :5809}`; `section_scroll::{scroll_into_view_when_drawn :11, scroll_to_location_hash_when_drawn :22, focus_element_when_settled :161, reveal_fragment_in_relied_evidence :199}`; `context_header::{TopicContext :55·provide :67, is_topic_screen :95, ContextHeader :110, ReadAgain :167, ContextViews :185, RefusedTopic :232}`; `app_shell::{AppLayout :50, ShellFrame :82, ShellErrorScreen :177}`; `app::App :6`; `i18n::{Text :6878, use_text :6908, request_locale :6916}`(마지막 `example_index` 2047 :9005); wire `UiLocale::from_cookie_fields` `locale.rs:42`; `workspace_nav::NavToggle :314`(`nav-toggle` :319, `sign-out` :511); `refusal::use_refusal_announced :56`; `topic_frame::{FrameRead :110, FrameLatch :155, use_panel_read_while :583, use_plain_panel_read_while :928, PanelFrame :1172, use_frame_refusal :1224, TopicFrameState :1460}`; `private_facilitator::{PanelToggle :246, SelectionBox :461}`; `sharing_preview::SharingState :53`; `agreement.rs` 미리보기 :536·:578–:718·편집기 :719–:723; `wording_refinement::{Refinement :170, RefinementEditor :474}`; `handoff_forms::{MemberEdits :206, HandoffState :647, use_handoff_state_from :714}`; `handoff_area::{HandoffBody :290, ExecutionArea :609}`; `artifact_forms::{DraftLandings :945, KindLandings :962}`; `client_relay_forms::RelayLandings :3984`; `attention.rs` 읽음 표시 `mark` :565; `test_support::{RoutedApp :45, render_routed :85}`; server `app_router_with_state` `lib.rs:65`, `auth.rs:171`, `operational_routes.rs:12`, `topic_workbench_access.rs:84·:92·:161·:183`; web `submit_workbench` `workbench.rs:160`·`read_topic_workbench` :54; application `with_request_principal`. e2e `support.ts`: Code Map "e2e" 줄. 화면 모듈(표시·감싸기 대상): `relation_list.rs`·`concept_forms.rs`(12.11), `impact_review.rs`·`impact_forms.rs`·`execution_records.rs`·`reconsideration_records.rs`·`participation_scope.rs`(12.16), `attention.rs`(12.20), `artifact_panel.rs`·`artifact_forms.rs`·`handoff_area.rs`·`handoff_forms.rs`(12.17), `client_relay_area.rs`·`client_relay_forms.rs`·`settings_area.rs`·`settings_forms.rs`(12.18).

## Auto Run Result

- 결과: 12.10 구현 완료. baseline `d14654e`.
- 변경 요약: 간단보기/전체작업 전환을 모든 표면(S-01..S-12)에 한 번에 적용 — `ip_work_mode` 쿠키(SSR·수화 공유), 모드 영역(컨텍스트 헤더 끝/홈 standalone), `ActionControl.stays_in_simple`, `WriteRegion`(숨겨도 마운트 유지 — 초안·보존 요청 복귀 시 그대로), `HeldInputs` 보유 입력 레지스트리(확인 단계는 숨길 것이 있을 때만), `#work-mode-announce`(명시적 전환 시에만 발화), 분류 규칙 R(읽기 컨트롤 유지 26곳·쓰기 컨트롤 숨김 전수), 폼·요청 소유자의 보유 등록, 실제 인벤토리 경로를 쓰는 V4 인가 테스트(`crates/server/tests/work_mode_access.rs`), 새 e2e `work-mode.spec.ts`(5 tests). README·CONVENTIONS·xtask SCOPE 갱신.
- 리뷰: 4관점(F1–F4) + 패치 검증 2회(G1–G2, H1–H3). 구현 모델(sonnet)이 게이트 중 계정 한도로 소실된 뒤 수정은 오케스트레이터가 직접, 검증은 sol 리뷰로 분리 유지(사용자 승인 2026-11-19).
  - F1 보유 입력 레지스트리 미등록 4소유자(보조 패널 세션 동작·문구 제안·전문가 주고받기·온라인 재수입) 등록 + 단위 테스트. F2 정책 기본값이 기준점을 못 따라가 미접촉 폼 거짓 경고 → `FormModel::edit_implied`. F3 공식 미리보기+문구 다듬기 이중 계수 → `held_by_preview` 병합. F4 README 기본 문장. G1 전문가 보유 요청 개수 세기(판넬 1단계 → 요청마다 1). G2 늦은 기본값의 기준점 필드 단위 반영(회원 입력 지운 뒤 거짓 경고 제거).
  - H1–H3(게이트 실패, e2e): `signOut` 헬퍼가 좁은 폭 접힘 내비를 먼저 열게 수정(H1), 참여 이의 제기 컨트롤은 비관련 구성원(컨설턴트)의 양성 대조로 이동(H2 — 서버 `viewer_may_raise` 규칙: 관련 구성원은 표시 안 됨), 이해 영역은 콘텐츠 뷰 토글이 원래 없으므로 부재를 양성 대조로 단언·결정 영역 플로어에서 `decisionPanel` 제외(topic-screen 스펙의 기존 관례와 동일)(H3), 라이브 거절의 `role="alert"`는 래퍼에 있으므로 래퍼 단언으로 수정.
- 검증:
  - 전체 게이트(리뷰 수정 전 트리): fmt·clippy(3종)·workspace_test·local_blob·extraction·xtask_verify·wasm_build/clippy·license 통과. s3_blob·pg_ignored·conformance는 보조 컨테이너(pg186·rustfs)가 30시간 전 비정상 종료(255)해 실패 → 재기동 후 3단계만 재실행하여 모두 통과(환경 원인, 코드 무관).
  - e2e(게이트): PG 235 통과/4 실패(3=work-mode, 1=invariant-impact:33 알려진 플레이크), Turso 235/4(3=work-mode, 1=answer-reuse:117 플레이크). work-mode 3건은 위 H1–H3으로 수정 후 표적 재실행: PG 5 통과, Turso 5 통과. answer-reuse Turso 단독 4 통과, invariant-impact PG 단독 1 통과.
  - 최종 트리 Rust: web lib 1202, experience-check 0/1639 + self-test, verify, fmt, clippy pg·wasm 0 경고. F1–F3 guard-removal 증명(변이 시 해당 테스트 실패, cmp 동일 복원). F1 등록 배선 자체는 관례대로 순수 헬퍼 테스트만.
  - e2e 정적: check:helpers 0/79 + self-test, --list 241 tests / 79 files, tsc(work-mode.spec·support) 오류 없음.
- 한계:
  - 전체 게이트는 리뷰 수정 전 트리 기준(사용자 결정: 리뷰와 병렬). 수정 후 work-mode·플레이크 2종만 표적 재실행으로 마감했다.
  - 수동 시각 확인(1440×900, 390×844, `ip_locale=ko`)·`[budget]` 미수행. F1 등록 배선의 변이 증명 없음.
  - 게이트의 s3/pg/conformance 3단계는 환경(컨테이너) 원인이었고 재실행으로만 확인.
