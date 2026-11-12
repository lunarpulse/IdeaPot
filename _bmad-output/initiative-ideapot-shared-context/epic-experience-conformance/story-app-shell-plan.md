---
title: '앱 셸: workspace-nav, context-header, 신원과 로그아웃, 페이지 제목, 없는 경로·오류 화면'
type: 'feature'
ticket: '5'
created: '2026-11-12'
status: 'ready-for-dev'
baseline_revision: ''
route: 'full'
route_source: 'pinned'
risk: 'high'
review: 'thorough'
review_source: 'pinned'
lenses_ran: []
review_loop_iteration: 0
followup_review_recommended: false
context:
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-experience-conformance/epic-experience-conformance.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-experience-conformance/tickets.toml'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-experience-conformance/story-experience-tracer-plan.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/DESIGN.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/mockups/s01-workspace-home.html'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/mockups/s02-topic-workbench.html'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/architecture-ideapot-shared-context/architecture-ideapot-shared-context.md'
warnings: ['oversized']
deferred: []
---

표기: "확인"은 HEAD `fc4ae35` 위의 미커밋 12.3 작업 트리(엔트리 3 구현, `git status`의 35개 파일)에서 읽어 확인한 이름·줄이다. 이 엔트리는 12.3이 커밋된 트리에서 시작하며 `baseline_revision`은 그 커밋으로 오케스트레이터가 코드 변경 전에 채운다(12.3 커밋에서 줄이 바뀌지 않는다는 전제; 바뀌면 이름으로 찾는다). "plan-only"는 이 계획이 새로 정하는 이름이다. 도메인 규칙·이벤트·ledger·권한 판정·영속 스키마는 바꾸지 않는다. 계정 저장소의 읽기 메서드 하나(`AccountStore::handle`)만 epic Boundaries 밖에 걸치며 USER-DECISION 1과 STOP S1이다.

<intent-contract>

## Intent

**Problem:** 앱 셸은 이전 세대 헤더(`AppHeader`: 제품명, 다크 모드 전환, `⌘K` 팔레트 트리거, `components/app_header.rs:21–48`)와 명령 팔레트(`routes.rs:1679`)를 모든 화면에 노출하고, OS 다크 선호를 따라 이전 세대 화면을 어둡게 바꾸며(`style/tailwind.css:116–153`, `:323–330`), workspace-nav·context-header·건너뛰기 링크·신원 표시·로그아웃 UI가 없고(로그아웃은 API뿐, `e2e/tracer.spec.ts:132–136`), 홈에는 로그인한 사람에게 "Sign in" 링크가 있다(`home.rs:194–200`). 없는 경로는 Dioxus 라우터가 `ParseRouteError`를 던져 404 상태로 "Route did not match: Attempted Matches…"라는 내부 문자열 본문을 그대로 보내고(dioxus-router 0.7.9 `contexts/router.rs:261–281`, dioxus-server 0.7.9 `ssr.rs:272–285`, `server.rs:373–381`), 렌더 오류는 화면 없이 평문이 된다. `xtask` a11y 게이트는 이전 세대 스타일시트 내용(`--font-document`·epistemic badge)과 팔레트·홈 "Sign in"을 요구한다(`xtask/src/main.rs:874–905`, `a11y_shell_keyflow_tests.rs:123–149`, `:197–214`).

**Approach:** `AppLayout`을 새 모듈로 옮겨 UX-3 셸을 만든다: 건너뛰기 링크, 로그인한 사람의 workspace-nav(공간 홈 · 현재 사안과 그 영역 목록 · 신원 · 로그아웃 · 3의 언어 전환, 좁은 폭에서 접힘), 접근할 수 있는 사안 표면의 context-header(영역 이름과 사안 제목 h1), 로그아웃 상태의 앱 막대(제품명 · 언어 전환), 본문 래퍼와 오류 경계. 사안 제목은 AD-8로 거른 기존 사안 목록 읽기(`list_topics_reflected`) 하나에서만 오고 epoch로 키된 보호 서브트리 안에 있어, 접근할 수 없는·없는·잘못된 id는 구성상 같은 셸이 된다. 페이지 제목도 같은 근거로 정한다. 신원은 서버 세션에서 얻은 계정 핸들을 SSR에 실어 보낸다. 없는 경로는 catch-all 라우트의 404 안내 화면, `/session`·팔레트·다크 모드 전환은 노출을 끊고 파일은 보존한다. 스타일시트에 셸 컴포넌트 클래스를 더하고 OS 다크 규칙을 지우며, a11y 게이트의 CSS 기준과 셸·홈 SSR 테스트를 새 셸에 맞게 양성 대조와 함께 다시 쓰고, `experience-check` 범위에 셸 모듈을 더한다.

## Boundaries & Constraints

**Always:**

- **AD-8 한 근거.** nav의 현재 사안 절·영역 목록, context-header, 페이지 제목, 언어 전환의 `return_to`는 경로의 사안 id가 현재 사람의 `list_topics_reflected` 결과(서버가 `AccessService`로 거른 목록, `routes.rs:1181–1193`)에 있을 때만 사안 정보를 쓴다. 목록에 없음·목록 로딩 중·목록 읽기 실패는 모두 같은 "사안 정보 없음" 셸이다(fail closed). 접근할 수 없는·없는·잘못된 id의 HTML·접근성 트리·페이지 제목은 셸까지 같고 사안 제목·id를 담지 않는다.
- **권한 상실 즉시 제거.** 셸의 보호 상태(목록·현재 사안)는 `ProtectedRoutes { key: "{epoch}" }`(`routes.rs:1677`) 안에서만 산다. `access_recheck`·알 수 없는 알림·SSE 종료는 기존대로 epoch을 올리므로(`live_updates.rs:150–155`, `:166–169`) 셸 보호 상태도 같은 렌더에서 언마운트된다.
- **신원은 서버 세션에서만.** 핸들은 인증 미들웨어가 세션으로 얻은 계정 id로 조회한다(AD-8, 아키텍처 '인증' :172). 클라이언트가 보낸 값, 세션 토큰, 비밀번호는 셸·DTO·로그에 없다. 조회는 HTML 페이지 요청에만 한다.
- **로케일 격리·카탈로그.** 셸의 모든 문구·접근성 이름·페이지 제목은 `Msg`(영어·한국어)이고 표면 코드(S-01..S-12)가 없다. 로케일은 12.3 규칙 L1–L3 그대로이며 셸은 로케일 어휘를 쓰지 않는다(언어 전환은 `locale_switch.rs` 안에 남는다).
- **경험 바닥(차단).** 셸의 모든 행동·링크(건너뛰기 링크, nav 링크, 로그아웃, 언어 전환, 좁은 폭 토글, 없는 경로·오류 화면의 링크·버튼): 44px, DESIGN 대비, 3px 포커스 링, 보임. 셸 모듈 범위의 정의되지 않은 토큰 클래스 0, 카탈로그 밖 문구 0. 기본 보기 예산은 보고만 한다.
- **보존.** `components/app_header.rs`, `components/command_palette.rs`, `components/shell.rs`와 나머지 `components/*`, `load_artifact`/`RenderedArtifact`(routes.rs)는 지우지 않는다(D32, D68). 제품 경로에서 렌더·등록되지 않을 뿐이다.
- **e2e 규약.** 표면 이동·준비 대기는 `e2e/support.ts` helper로만(12.2 R1–R8), 영어 고정. 스택당 수치는 Design Notes "e2e"의 표를 따른다.
- **배치 순서.** B1 → B2 → B3 → B4 → B5. 각 배치 끝의 검증 명령이 통과한 뒤 다음 배치.

**Never:** 도메인·application 서비스·이벤트·ledger·권한 판정·마이그레이션 변경; 작업 모드 표시나 전환(엔트리 10); context-summary·context-views·버전/최신 여부·목적을 context-header에 넣기(엔트리 6) — 이번 header는 영역 이름과 사안 제목만; 영역 화면 재구성·영역 안 "← Topic"/"Impact review (S-09)" 같은 화면 내 링크 제거(각 표면 엔트리); 탭 바; nav에 사안 목록 전체 넣기(USER-DECISION 2); attention-list 변경(엔트리 20); 이전 세대 토큰·`.dark` 클래스 규칙·`@theme` 제거(엔트리 19); 보존 파일 삭제; `is_protected_path` 변경(관찰된 `/topics/…` 미보호는 deferred에만 기록); 클라이언트가 보낸 사용자 값 신뢰; 오류 화면에 오류 원문 노출; `#[allow(clippy::...)]`·`#[allow(dead_code)]`; `serde_json::Value`를 `web`에서 타입으로 쓰기; 기존 golden `.hex` 수정; 단언 약화(e2e 수정은 Design Notes "e2e"의 목록뿐).

## I/O & Edge-Case Matrix

| 상황 | 입력 / 상태 | 결과 |
|---|---|---|
| 로그인 홈 | `GET /`(세션, `ip_locale=en`) | 첫 탭 정지 `Skip to main content`(→ `#main-content`), `nav`(이름 `Workspace and topic`): `Home`(`aria-current="page"` + 보이는 `Current location`), `Signed in as {handle}`, `Sign out`(form `POST /api/logout`), 언어 전환; 사안 절 없음; 테마 전환·`⌘K`·`role="dialog"` 없음; 홈 `main`에 `Sign in` 링크·언어 전환 없음; 제목 `Topics · IdeaPot` |
| 한국어 | 같은 요청, `ip_locale=ko`(SSR 테스트) | `본문으로 건너뛰기`, `공간과 사안`, `공간 홈`, `현재 위치`, `로그인: {handle}`, `로그아웃`; 영어 카탈로그 값 없음 |
| 접근 가능한 사안 | `/topic/{id}`, 목록에 있음 | nav `Current topic` 아래 제목(텍스트), `Main flow` 목록 `Overview`(현재)·`Evidence and claims`·`Understanding and stance`·`Decision`, 구분선 `Other areas` 목록 `Impact`·`Artifacts`·`Concepts`·`Client relay`; `header[data-component=context-header]`: meta `Overview` + h1 제목; 페이지의 h1은 하나; 제목 `Overview · {t} · IdeaPot`; 언어 전환 `return_to=/topic/{id}` |
| 영역 화면 | `/topics/{id}/impact`·`artifacts`·`handoff`·`concepts`·`client-relay`·`sharing-settings`, 목록에 있음 | 해당 영역 현재(handoff는 Artifacts, sharing-settings는 영역 없음), header meta가 그 이름, 화면 원래 h1은 h2; 제목 `{영역} · {t} · IdeaPot`(sharing-settings `Sharing settings · {t} · IdeaPot`) |
| 접근 불가 / 없음 / 잘못된 id | `/topic/{남의 id}`, 무작위 UUID, `not-a-topic`(같은 경로 패턴의 영역 화면 포함) | nav에 현재 사안 절·영역 목록 없음, context-header 없음, 제목 `IdeaPot`, 언어 전환 `return_to=/`; 셋의 HTML·접근성 트리·제목 동일, 사안 제목·id 없음(목록 로딩 전후 모두) |
| 목록 읽기 실패 | `list_topics_reflected` 일시 오류 | 위 행과 같음; 다음 경로 변경·알림에 다시 읽음; 오류 문구 없음 |
| 보는 중 접근 상실 | 구성원 제거 → `access_recheck` | epoch 증가로 셸 보호 상태 언마운트 → 다시 읽은 목록에 없음 → 제목·nav·header에서 사라짐; `noLeaks`(`page.content()`·접근성 트리·제목) 통과 |
| 없는 경로(로그인) | `/no-such-page`, `/topic/`, `/topics/{id}/unknown`, `/session/{uuid}` | HTTP 404, `main` h1 `Page not found` + `This address does not lead to a page in IdeaPot.` + 링크 `Go to the home page`; nav(Home 현재 아님); 제목 `Page not found · IdeaPot`; 본문에 `Route did not match`·`Failed to parse`·`Attempted` 없음; `return_to=/` |
| 없는 경로(로그아웃) | 세션 없이 `/no-such-page` | 404, 앱 막대(`IdeaPot` + 언어 전환), nav·신원·로그아웃 없음, SSE 연결 없음 |
| 한국어 없는 경로 | 같은 요청, ko | `페이지를 찾을 수 없음` 등 카탈로그 한국어 |
| 렌더 오류 | 본문 서브트리가 오류를 던짐 | 오류 경계 화면: h1 `This screen could not be shown`, 안내 문장, `Try again`(경계 초기화), `Go to the home page`; 오류 원문·디버그 문자열 없음; SSR이면 HTTP 500; 셸(nav·header)은 그대로 |
| 로그아웃 | nav `Sign out`(같은 Origin form POST) | 303 → `/login`, 세션 폐기; 이후 `/` → `/login`, 옛 쿠키로 `/api/events` 401 |
| Origin 불일치 | 다른 Origin의 `POST /api/logout` | 기존 403 `ErrorEnvelopeWire{Denied}`(auth.rs:109–119) 그대로 |
| 신원 조회 실패 | 세션은 유효, `AccountStore::handle` 오류·없음 | `Signed in`(핸들 없음) + `Sign out`; 오류 문구·로그에 id·토큰 없음 |
| 비 HTML 요청 | `/api/*`, 정적 자산(`Accept`에 `text/html` 없음) | 핸들 조회 안 함, `SignedInWire` 없음 |
| 로그인 화면 | `/login`(세션 있어도) | 로그아웃 프레임(앱 막대), nav 없음, `Sign in · IdeaPot` |
| 좁은 폭 | 390×844 | nav 숨김, `Open navigation`(aria-expanded=false, aria-controls=`workspace-nav`); 누르면 nav 보임·첫 nav 링크로 포커스; Escape → 닫힘·토글로 포커스; nav 링크 선택 → 이동 뒤 닫힘·`#main-content` 포커스; 1440 폭에서는 토글 없음 |
| nav로 영역 이동 | nav 링크 클릭 | 이동 뒤 `#main-content`로 포커스, 제목·현재 위치 갱신 |
| 은퇴한 chrome | `Ctrl+K`/`Meta+K`, OS 다크 선호(`emulateMedia colorScheme: dark`) | 아무것도 열리지 않음(`dialog` 0); 계산된 `html` 배경이 밝은 값 그대로 |
| 정적 검사·게이트 | `cargo xtask experience-check`, `cargo xtask verify` | 셸 모듈 포함 0 violations; 새 a11y CSS 기준 통과, PC 두 개가 심은 위반(포커스 규칙 없음, `prefers-color-scheme`)을 거절 |

</intent-contract>

## Code Map

- `crates/web/src/routes.rs`(2494줄) — 확인: 모듈 문서 :1–23(세션 목록·팔레트·테마 서술, 고칠 것), imports :29–31(`AppHeader`, `CommandPalette`/`CommandRegistry`, `Shell`/`SheetPanel`), `persistence_failure` :124–138, `request_principal` :1143–1151(`FullstackContext::extension` 선례), `list_topics_snapshot` :1155–1203(AD-8 필터 :1181–1193), `list_topics_reflected` :1205–1211, `load_artifact` :1256–1257(pub, 보존), `Route` :1594–1617(`Session` :1615–1616), `AppLayout` :1619–1685(LiveState :1625–1633, handoff provider :1635, registry :1637–1639, ChromeModal :1641–1644, dark_mode :1646, keyboard·theme hooks :1658–1667, 렌더 :1669–1684: `PageTitle` :1671, `AppHeader` :1672, LiveConnection 조건 :1673–1675, `ProtectedRoutes { key: "{epoch}" }` :1677, `CommandPalette` :1679, `sr-only` 상태 :1680–1682), `ProtectedRoutes` :1687–1690, `ChromeModal` :1701–1749(`new` :1708, `toggle_palette` :1728–1735), `Topic` :1762–2223(거절 처리 :1805–1834, 화면 내 링크 :1889–1912 — 그대로), `Session` :2225–2251, `setup_app_keyboard` :2253–2291.
- `crates/web/src/app.rs`(13줄) — 확인: `use_server_cached(crate::i18n::request_locale)` + `use_context_provider` :7–8(신원도 같은 방식), 스타일시트 :10.
- `crates/web/src/lib.rs`(42줄) — 확인: 모듈 목록 :1–33, 테스트 모듈 :37–42.
- `crates/web/src/i18n.rs`(514줄) — 확인: `Msg` :17–97(`HomeSignInLink` :28 삭제 대상), `EXAMPLES` :102–182, `request_locale` server :218–231 / non-server :235–238(같은 모양으로 `request_identity`), `example_index` :240–.
- `crates/web/src/page_title.rs`(45줄) — 확인: `title_for` :11–17, `PageTitle` :19–25, 테스트 :32–44(`Route::Session` 행 :38 삭제).
- `crates/web/src/home.rs`(327줄) — 확인: h1 :193(main 안 유지), `nav` + `Sign in` 링크 :194–200(삭제), `LocaleSwitch` :323(삭제, 셸로).
- `crates/web/src/login.rs`(77줄) — 확인: `LoginBody` :37–77, `LocaleSwitch` :74(삭제, 셸로).
- `crates/web/src/locale_switch.rs`(33줄) — 확인: `return_to: &'static str` :13(→ `String`), hidden 입력 :22–23.
- `crates/web/src/refusal.rs`(169줄) — 확인: `TopicReadProblem` :52–82(h1 :57, 거절 화면은 header 없음이라 h1 유지).
- `crates/web/src/controls.rs`(423줄) — 확인(12.3): `ActionControl`(`submit`, `expanded`, `controls`, `onmounted`, `lang`), `FeedbackMessage`; 셸 버튼은 이것만 쓴다.
- `crates/web/src/live_updates.rs`(281줄) — 확인: `LiveState::minimum` :15–29(`AccessRecheck`·`Resync`·`Unknown`은 전역), `use_minimum` :34–51, `LiveConnection` :133–203(epoch 증가 :150–155·:166–169).
- `crates/web/src/components/app_header.rs`(116줄) — 확인: `AppHeader` :21–48(테마 전환 :28–34, `⌘K` :35–44), `setup_theme` `pub(crate)` :64(호출자가 사라지므로 `pub`으로; 보존 파일의 한 단어 변경).
- `crates/web/src/components/command_palette.rs`(255줄) — 확인: `CommandRegistry`·`CommandPalette` 모두 `pub`(:13–36) → 렌더하지 않아도 dead code 아님.
- `crates/web/src/components/shell.rs`(528줄) — 확인: `Shell`이 `ChromeModal`·`CommandRegistry` context를 씀 :70, :97(렌더되지 않음; `ChromeModal`은 routes.rs에 남기되 `pub struct`·`pub fn new`로).
- `crates/web/src/a11y_shell_keyflow_tests.rs`(263줄) — 확인: 이전 세대 harness :49–90, `render_topic_home` :92–96(Router 기본 경로 `/`), 테스트 :98–112 landmarks(이전 세대 Shell), :114–121 live region, :123–149 팔레트 dialog·명령, :151–183 `c` composer, :185–195 홈 landmarks, :197–214 홈 컨트롤(`Sign in` :202 포함), :216–227 로딩, :229–263 `a11y_document_view…`(게이트 필터 밖).
- `crates/web/src/locale_ssr_tests.rs`(381줄) — 확인: `Screen` :13–35(`Login`은 `Login {}`만, `Home`은 `Router`), 로그인 영어 :75–101(`Display language: English`·`한국어로 보기` :82–83), 한국어 :103–(:110–111), 홈 영어 :124–(`Sign in` :128, :136), 홈 한국어 :148–(`로그인` :152, :161), 한국어 전체 문장 :273–274·:324–327(언어 전환·`로그인` 링크 문장이 바뀜), `render_app_for_request` :333–356(`/login` + 쿠키).
- `crates/web/src/workbench.rs` — 확인: header h1 제목 :340–343(삭제, header로 이동), Materials 절 :388(`id` 추가 대상), 오류 h1 :477–481(유지). `understanding.rs:135` `section#understanding`, `agreement.rs:490` `section#decision`(영역 조각 링크 대상, 기존).
- 표면 h1(로드된 상태, h2로): `impact.rs:503`, `artifacts.rs:928`, `concept.rs:998`, `client_relay.rs:1400`, `artifacts/handoff.rs:940`, `sharing_policy.rs:118`(오류·거절 h1 `sharing_policy.rs:126`은 유지). 각 표면의 `main` :923·:1396·:994·:499·:936·:114는 그대로.
- `crates/server/src/auth.rs`(393줄) — 확인: `AuthState` :21–47, `logout` :82–102(303 → `/login`), `authenticate_request` :104–154(principal :120–131, extension 삽입 :150–152), `is_protected_path` :156–165(변경 없음; `/topics/` 미보호 관찰), 테스트 :225–393(lazy pg pool 선례 :299–311).
- `crates/server/src/lib.rs` — 확인: `app_router_with_auth_state` :76–99(`/api/logout` :84, auth layer :89–92).
- `crates/adapters/src/auth.rs` — 확인: `AccountStore` :24–38(`account_id(handle)` :37, 역방향 없음), `SessionStore` :42–49. 구현은 `pg/accounts.rs:126–144`, `turso/accounts.rs:32–155`(`account_id` :143–154)뿐(`impl AccountStore for` grep). 테스트: `tests/pg_tracer.rs:140–142`(`#[ignore]`, DATABASE_URL/Docker), `tests/turso_tracer.rs:1354–1362`(세션 선례).
- `crates/wire/src/lib.rs` — 확인: 모듈 목록(12.3이 `locale`·`message` 추가), `TopicListItemWire` :215–220(`topic_id`·`title`·`version`·`cursor`).
- `style/tailwind.css`(644줄) — 확인: OS 다크 블록 :116–153, `.dark` :155–190(남김), 이전 세대 `*:focus-visible` 2px :195–201, reduced-motion :204–210, 배지 다크 :323–330(삭제)·:331–336(남김), `@design-tokens` :349–394, `@design-components` :400–643(포커스 규칙 :635–642).
- `xtask/src/main.rs`(1943줄) — 확인: verify 항목 :229–231, PC :305–308, 게이트 설명 :833–839, `run_a11y_shell_keyflow` :840–870, `assert_a11y_css_floor` :874–905, PC 이름 목록 :1019, `pc_a11y_shell_keyflow` :1405–1421.
- `xtask/src/experience.rs`(1694줄) — 확인: `ScopeEntry` :58–66, `SCOPE` :67–130, 로케일 파일 :133–142; 클래스 수집은 깊이 0 선택자만(:528–569) — `@media` 안에서만 정의한 클래스는 집합에 없음.
- Dioxus 0.7.9(레지스트리 소스 확인) — `RouterContext::current`가 파싱 실패에 `ParseRouteError`를 던짐(`dioxus-router/src/contexts/router.rs:261–281`); SSR이 그것을 404 + 메시지 본문으로 바꿈(`dioxus-server/src/ssr.rs:272–285`, `server.rs:373–381`); 라우트 매크로는 `#` 조각을 떼고 파싱(`dioxus-router-macro/src/lib.rs:530`); `FullstackContext::commit_http_status(StatusCode, Option<String>)`(`dioxus-fullstack-core/src/streaming.rs:214–220`), SSR이 그 상태로 정상 본문을 스트림(`ssr.rs:295–302`); `dioxus::fullstack::StatusCode` 재수출(`dioxus-fullstack/src/lib.rs:41`); `Link`는 `GlobalAttributes` 확장(`components/link.rs:59–60`, `aria-current` 가능).
- e2e — 확인: `support.ts` `routes` :33–43, `homeReady` :82–84, `openLogin` :144–148(영어 쿠키), `expectExperienceFloor` :379–384, `reportDefaultViewBudget` :387–412(`main` 기준), `noLeaks` :581–585; `playwright.config.ts`(projects `existing`/`sharing-defaults`, `locale: "en-US"`); 의존 단언: `smoke.spec.ts:26`(`page.locator("h1")`), `kf2-demo.spec.ts:44–48`, `access-boundary.spec.ts:84–100`·`:150–173`(거절 HTML에 id 없음), `ai-session.spec.ts:126–154`, `topic-workbench.spec.ts:406–413`, `attention-list.spec.ts:290–299`, `sharing-defaults.spec.ts:224–233`, `live-updates.spec.ts:139–152`(제거 뒤 `noLeaks`), `epic-client-relay.spec.ts:767–771`(`page.content()`의 UUID 허용 목록 = 현재 사안), `experience-tracer.spec.ts:20–34`·`:135`(거절 제목 `IdeaPot`), `level: 1` 단언 `artifact-prd.spec.ts:92`·`client-relay.spec.ts:89`·`handoff-preview.spec.ts:230`·`impact-review.spec.ts:124`.
- 문서 — 확인: README :81(팔레트), :339–345(experience-check 범위), :999–1001(`65 spec files and 180 tests`), :1059(`existing` 64), :1103–1106(PG compose), :1122–1125(Turso compose), :3740(`/session`); CONVENTIONS :87–97(팔레트 DoD 규칙), :140–142(토큰 교체 다크 모드), :168–171(범위 목록); deferred-work :446–447(헤더 chrome 미적용 기록).
- 계약 — 확인: EXPERIENCE 사안 안의 탐색 구성 :76–99, workspace-nav·context-header :139–140, Access denied :193, 영역 이동·접힌 탐색·건너뛰기 :206–209, 접근성 바닥 :218–220, 모드 :235–237; DESIGN tokens :15–64, workspace-nav·context-header 토큰 :66–81, A-V1 12.1 결과 :212, 배치 :253–255, 컴포넌트 :275–276; 시안 s01 :109–125·:147–164, s02 :133–160(`다른 사안` :154–155); 아키텍처 AD-8 :105–110, UI 문구 :169, 인증 :172; decisions D68 :508–511, D73 :534–540, D74 :542–545, D75 :549–552, D76 :554–557.

## Tasks & Acceptance

**Execution:**

- [ ] **B1** `crates/adapters/src/auth.rs` + `pg/accounts.rs` + `turso/accounts.rs` — `AccountStore::handle(&self, account_id: Uuid) -> Result<Option<String>, AccountError>`(id → 핸들, 읽기 전용, `account_id` :37의 역방향). 테스트: `tests/turso_tracer.rs`에 만든 계정의 핸들·없는 id `None`; `tests/pg_tracer.rs`의 기존 ignored 테스트(:140–142) 안에 같은 단언.
- [ ] **B1** `crates/wire/src/identity.rs`(새) + `lib.rs` 모듈 줄 — `SignedInWire { handle: Option<String> }`(serde, plan-only). 서버 미들웨어와 `web` SSR이 같은 타입을 쓰게 한다.
- [ ] **B1** `crates/server/src/auth.rs` — `authenticate_request`: principal이 있고 HTML 페이지 요청(`GET`/`HEAD`, 경로가 `/api/`로 시작하지 않음, `Accept`에 `text/html`)이면 `auth.accounts.handle(account_id)`의 결과로 `SignedInWire { handle: ok().flatten() }`를 request extension에 넣는다(실패는 `None`, id·토큰을 로그에 쓰지 않음). 단위 테스트(가짜 `AccountStore`·`SessionStore`, 하위 핸들러가 extension을 관찰): 세션+HTML → 핸들; 세션+`/api/x` → 없음; 세션+`Accept: */*` 자산 → 없음; 조회 오류 → `handle: None`; 세션 없음 → 없음.
- [ ] **B1** `crates/web/src/app_shell.rs`(새, 일부) + `app.rs` — `request_identity()`(server: `FullstackContext::current()?.extension::<SignedInWire>()`, non-server: `None`; `request_locale` :218–238 모양), `App`에서 `use_server_cached(crate::app_shell::request_identity)` → `use_context_provider`.
- [ ] **B1** `crates/server/tests/topic_list_access.rs`(새) — 셸 사안 정보의 유일한 근거인 `list_topics_reflected`가 비구성원 사안·제거된 구성원의 사안을 빼고 구성원 사안만 돌려줌을 확인(`attention_access.rs:74`의 가짜 `TopicListPort`·`topic_detail_access.rs`의 OnceLock 단일 테스트 함수 모양).
- [ ] **B2** `style/tailwind.css` — `@design-components` 안에 셸 클래스(Design Notes "클래스"); OS 다크 블록 :116–153과 :323–330 삭제(`.dark` 규칙·`@theme`은 그대로); 셸 링크·건너뛰기 링크·토글을 :635–642 포커스 규칙에 더함. A-V1 값은 USER-DECISION 10대로(기본 무변경).
- [ ] **B2** `xtask/src/main.rs` — `assert_a11y_css_floor`를 Design Notes "a11y 게이트"의 기준으로 다시 쓰고 `pc_a11y_shell_keyflow`가 두 위반(포커스 규칙 없음, `prefers-color-scheme`)을 각각 거절하고 적합 fixture는 통과함을 확인; 설명 :833–839, verify 이름 :305–308, PC 목록 :1019 갱신.
- [ ] **B3** `crates/web/src/app_shell.rs` — `AppLayout`·`ProtectedRoutes`를 routes.rs :1619–1690에서 옮겨 Design Notes "셸 구조"대로: LiveState·handoff provider 유지, 신원이 있고 `/login`이 아닐 때만 `LiveConnection`, 건너뛰기 링크, 로그인/로그아웃 프레임, 오류 경계와 `ShellErrorScreen`(SSR에서 500 commit), `visually-hidden` 상태 영역(:1680–1682 대체), nav 이동 뒤 `#main-content` 포커스. `AppHeader`·`CommandPalette`·`CommandRegistry`·`ChromeModal`·테마·키보드 훅은 만들지 않는다.
- [ ] **B3** `crates/web/src/workspace_nav.rs`(새) — 순수 `nav_model(route: &Route, topics: Option<&[TopicListItemWire]>) -> NavModel`(현재 사안·영역·현재 위치·`return_to`)과 `WorkspaceNav`·`NavToggle` 컴포넌트(Design Notes "workspace-nav"); 목록 읽기 `use_current_topic`(경로에 사안 id가 있을 때만 `list_topics_reflected`, `use_minimum(None, &[ChangeKind::Topic])`로 다시 읽기, `live.applied`는 건드리지 않음, 실패 = 없음).
- [ ] **B3** `crates/web/src/context_header.rs`(새) — `ContextHeader { area: Msg, title: String }`: `header.context-header[data-component="context-header"]` 안 meta(영역 이름) + `h1.type-heading`(사안 제목).
- [ ] **B3** `crates/web/src/not_found.rs`(새) — `NotFound { segments: Vec<String> }` 라우트 컴포넌트: server feature에서 `FullstackContext::commit_http_status(StatusCode::NOT_FOUND, None)`, `main.screen` → h1·본문·`Go to the home page`(`Link`, `link-control`).
- [ ] **B3** `crates/web/src/routes.rs` — `Route` 끝에 `#[route("/:..segments")] NotFound { segments: Vec<String> }`, `Session` variant·`Session` 컴포넌트 :2225–2251 삭제(`/session/…` → 404), `setup_app_keyboard`·`AppKeyboardCleanup` :2253–2291과 `ChromeModal::toggle_palette` :1728–1735 삭제(팔레트 노출 배선뿐), `ChromeModal`을 `pub struct`·`pub fn new`로(보존 Shell·Header·Palette가 쓰는 context 타입, `#[allow]` 없이 경고 0), imports :29–31 정리, 모듈 문서 :1–23을 새 셸로, `use crate::app_shell::AppLayout`.
- [ ] **B3** `crates/web/src/page_title.rs` — `PageTitle { route, topic: Option<String> }`(Design Notes "페이지 제목"), 테스트 갱신.
- [ ] **B3** `crates/web/src/locale_switch.rs` — `return_to: String`. `home.rs` :194–200·:323, `login.rs` :74 삭제(셸이 렌더). `i18n.rs`·`i18n/en.rs`·`i18n/ko.rs` — Design Notes "카탈로그" 키 추가, `HomeSignInLink` 삭제, `EXAMPLES`·`example_index` 갱신.
- [ ] **B3** h1 하나 — `workbench.rs:341`의 제목 h1 삭제(제목은 context-header), `workbench.rs:388` Materials 절에 `id: "evidence"`; 로드된 표면 h1 → h2: `impact.rs:503`, `artifacts.rs:928`, `concept.rs:998`, `client_relay.rs:1400`, `artifacts/handoff.rs:940`, `sharing_policy.rs:118`(클래스·텍스트 그대로). `components/app_header.rs:64` `setup_theme` → `pub`.
- [ ] **B4** `crates/web/src/a11y_shell_keyflow_tests.rs` — 새 셸 테스트로 다시 쓰고(Design Notes "테스트"), 이전 세대 Shell·팔레트 테스트 :49–183·:229–263을 `crates/web/src/legacy_shell_tests.rs`(새, `#[cfg(all(test, feature = "server"))]`, 이름 `legacy_shell_*`라 게이트 필터 밖)로 단언 그대로 옮김. `lib.rs` 테스트 모듈 줄.
- [ ] **B4** `crates/web/src/locale_ssr_tests.rs` — 언어 전환이 셸로 옮겨 바뀐 단언(:82–83, :110–111, :128, :136, :152, :161, :274, :327)을 셸 렌더 기준으로 고치고, 셸·없는 경로·오류 화면의 영어·한국어 전체 문장 단언 추가.
- [ ] **B4** `crates/web/src/workspace_nav.rs` 테스트 — `nav_model` 표(Design Notes "테스트"). `xtask/src/experience.rs` — `SCOPE`에 `app_shell.rs`·`workspace_nav.rs`·`context_header.rs`·`not_found.rs`(Both).
- [ ] **B5** `e2e/support.ts` — `routes.unknown()`·`routes.retiredSession(id)`, `workspaceNav(page)`, `contextHeader(page)`, `signOut(page)`(plan-only, Design Notes "e2e").
- [ ] **B5** `e2e/app-shell.spec.ts`(새, 테스트 4개) + `playwright.config.ts` `testMatch`.
- [ ] **B5** `e2e/artifact-prd.spec.ts:92`, `client-relay.spec.ts:89`, `handoff-preview.spec.ts:230`, `impact-review.spec.ts:124` — `level: 1` → `level: 2`(이름·exact 그대로).
- [ ] **B5** `README.md`(:81, :345 범위 목록, :999 수치와 spec 설명, :1059, :3740), `CONVENTIONS.md`(:87–97 팔레트 DoD 규칙을 "제품에서 은퇴(D68)"로, :140–142 다크 모드 규칙을 "다크 모드 없음(D68)"으로, :168–171 범위 목록, "App shell" 절), `deferred-work.md`(Design Notes "남김").
- [ ] 각 배치 — Implementation Notes(한국어)에 바꾼 파일과 계획 밖 결정.

**Acceptance Criteria:**

- Given 완료 트리, when `cargo xtask verify`를 돌리면, then `A11y shell keyflow`(새 CSS 기준 + 새 셸 SSR 테스트), 두 a11y PC, `Experience static checks`(셸 모듈 포함 0건), 그 PC가 모두 PASS다.
- Given PG·Turso compose e2e, when 전체를 돌리면, then 스택마다 `184 passed`(66 files)이고 `app-shell.spec.ts`가 I/O 표의 로그인·사안·거절·없는 경로·로그아웃·좁은 폭·은퇴 chrome 행을 관찰하며 셸의 모든 행동·링크가 경험 바닥을 통과하고 `[budget] not-found` 줄이 나온다.
- Given 기존 스위트, when 같은 실행에서 보면, then 위 네 줄의 `level` 변경 말고는 단언이 바뀌지 않았고 `access-boundary`·`ai-session`·`topic-workbench`·`attention-list`·`sharing-defaults`·`experience-tracer`의 거절 동일성 단언과 `live-updates`의 제거 뒤 `noLeaks`가 셸을 포함한 페이지에서 통과한다.
- Given 한국어 로케일, when `web` SSR 테스트가 셸(로그인·로그아웃 프레임)·없는 경로·오류 화면을 렌더하면, then 셸이 가진 문구가 한국어이고 영어 카탈로그 값이 없다.
- Given `git diff --name-only <baseline>`, when 확인하면, then `crates/domain`, `crates/application/src`, `migrations*`, 보존 파일 삭제가 없고 `crates/adapters`는 `auth.rs`·`pg/accounts.rs`·`turso/accounts.rs`와 두 tracer 테스트만 바뀌었다.

## Implementation Notes

## Plan Change Log

- 2026-11-12 계획 체크포인트: 사용자가 USER-DECISION DEFAULTS 전체를 기본안으로 승인했다(S1 handle 읽기 경계 예외 승인, S2 A-V1 값 유지, S3 부분 적용). 에픽 Notes에 Decision으로 기록했다. `baseline_revision`은 12.3 커밋 뒤 구현 시작 때 채운다.

## Review Triage Log

## Design Notes

**셸 구조(`app_shell.rs`, plan-only 이름).**

```rust
#[component] pub(crate) fn AppLayout() -> Element;   // routes.rs `#[layout(AppLayout)]`가 가리킴
// LiveState·handoff provider(기존) → route, epoch → identity = try_use_context::<Option<SignedInWire>>().flatten()
// signed_in = identity.is_some() && !matches!(route, Route::Login {})
rsx! {
  a { class: "skip-link", href: "#main-content", "{t.get(Msg::SkipToContent)}" }
  if signed_in { crate::live_updates::LiveConnection {} }
  ShellFrame { key: "{epoch}", route, identity: signed_in.then(|| identity) }   // 보호 상태는 여기 안
  p { role: "status", class: "visually-hidden", /* 기존 View refreshed 동작 */ }
}
// ShellFrame: current = use_current_topic(&route)  →  model = nav_model(&route, current.topics())
//   PageTitle { route, topic: model.topic_title() }
//   로그인: div.app-frame { WorkspaceNav { model, identity }, div.app-content { NavToggle, if let Some(t) { ContextHeader }, Body } }
//   로그아웃: div.app-frame.app-frame--signed-out { header.app-bar { span ProductName, LocaleSwitch { return_to } }, Body }
// Body = ErrorBoundary(fallback ShellErrorScreen) { div#main-content.app-main tabindex=-1 { Outlet::<Route> } }
```

- 각 표면은 자기 `main`을 그대로 렌더한다(`home.rs:182`, `login.rs:24`, `refusal.rs:55`, 표면들). 셸의 본문 래퍼는 landmark가 아닌 `div#main-content`(tabindex -1)라 `main`은 하나다. 건너뛰기 링크와 nav 이동 뒤 포커스가 여기로 간다(EXPERIENCE :206, :209). 영역 이름이 든 본문 진입점(`main aria-label`)은 영역 화면을 다시 짜는 엔트리(6, 7, 11, 15, 16, 17, 18)가 한다.
- 오류 경계: Dioxus 0.7 `ErrorBoundary`의 fallback이 `ShellErrorScreen`(오류 내용을 읽지 않음, `Try again`은 경계 초기화, `Go to the home page`)을 렌더하고 server feature에서 `commit_http_status(INTERNAL_SERVER_ERROR, None)`. 경계는 본문만 감싸 nav·header는 남는다.
- 로그아웃 프레임은 `/login`, 세션 없는 없는 경로, 세션 없는 미보호 경로에서 쓰인다. 사안 목록을 읽지 않고 SSE를 열지 않는다.

**workspace-nav(`workspace_nav.rs`).** EXPERIENCE :95·:139, DESIGN :66–74·:275, 시안 s02 :135–157을 따르되 USER-DECISION 2대로 다른 사안 목록은 넣지 않는다.

```
nav#workspace-nav.workspace-nav[data-component=workspace-nav][aria-label=NavLabel]
  p.workspace-nav__label  NavWorkspaceGroup                       // 제목 요소 아님(홈 h1 "Topics" exact 충돌 방지)
  ul > li > Link(Home) [aria-current=page on /] + span.workspace-nav__marker NavCurrentLocation
  (현재 사안이 목록에 있을 때만)
  p.workspace-nav__label NavCurrentTopicGroup ; p.workspace-nav__topic {title}
  p.workspace-nav__label#nav-main-flow NavMainFlow ; ul[aria-labelledby=nav-main-flow]
     Overview → Route::Topic(현재 표시) · Evidence and claims → a href="/topic/{id}#evidence" · Understanding and stance → "#understanding" · Decision → "#decision"
  p.workspace-nav__label.workspace-nav__divider#nav-other NavOtherAreas ; ul[aria-labelledby=nav-other]
     Impact → ImpactReview · Artifacts → Artifacts(Handoff에서도 현재) · Concepts → Concepts · Client relay → ClientRelay
  div.workspace-nav__identity: p IdentitySignedInAs(handle) | IdentitySignedIn ;
     form[method=post][action=/api/logout] ActionControl(Secondary, submit, id "sign-out", SignOutAction) ; LocaleSwitch { return_to }
```

- 현재 위치: `aria-current="page"` + 보이는 `NavCurrentLocation` 텍스트(DESIGN :275 "색만으로 표현하지 않는다"). 주 흐름의 조각 링크 셋은 개요 안의 절이라 현재 표시를 하지 않는다(엔트리 6·7·15가 화면으로 만들면 라우트 링크로 바꾼다). 번호·진행 표시 없음(EXPERIENCE :95).
- `nav_model`: `Route`에서 사안 id(`Topic{id}`, 그 밖 `topic_id`)를 꺼내 `topics`에서 같은 `topic_id.to_string()`을 찾는다. 찾으면 `current = Some{id, title, area}`, `return_to = route.to_string()`; 못 찾거나(`topics`가 `None` 포함) 사안 id가 없는 경로는 `current = None`; `return_to`는 사안 id 없는 `Home`·`Login`이면 경로, 그 밖(거절·`NotFound` 포함) `"/"`. 같은 입력이면 같은 출력이라 접근 불가·없음·잘못된 id가 구성상 같다.
- `use_current_topic`: 경로에 사안 id가 있을 때만 `read_reflected(|| list_topics_reflected(minimum))`(home.rs :138–162 모양, `cfg(feature = "web")`), 경로의 사안 id가 바뀌면 이전 결과를 버린다(다른 사안 제목이 잠깐 남지 않게). SSR에서는 읽지 않는다(사안 정보 없음으로 렌더 → 클라이언트가 채움).
- 좁은 폭: `NavToggle`은 `ActionControl(Secondary, id "nav-toggle", NavOpen, expanded, controls "workspace-nav")`이고 `.nav-toggle`은 넓은 폭에서 `display:none`. 열린 상태는 `workspace-nav--open` 클래스. 열면 첫 nav 링크로 포커스, nav 안 Escape → 닫고 토글로, nav 링크 선택 → 닫고 이동(EXPERIENCE :207). 비모달(배경 비활성화 없음).
- 접근성 이름에 표면 코드·저장 용어 없음. 사안 제목은 사용자 내용이라 번역하지 않는다.

**context-header(`context_header.rs`).** 접근 가능한 사안 경로에서만: `header.context-header[data-component=context-header]` → `p.type-meta` 영역 이름(Overview·Impact·Artifacts·Concepts·Client relay·Sharing settings) → `h1.type-heading` 사안 제목. 목적·버전/최신·콘텐츠 뷰는 엔트리 6, 작업 모드는 엔트리 10(USER-DECISION 4). 홈에는 없다(EXPERIENCE :140 "모든 사안 표면"; 홈 h1 `Topics`는 `main` 안 그대로). 페이지마다 h1이 하나가 되도록 S-02 제목 h1을 지우고 로드된 표면 h1을 h2로 낮춘다(USER-DECISION 5).

**페이지 제목(`page_title.rs`).** `Login` → `PageTitleSignIn`, `Home` → `PageTitleTopics`, `NotFound` → `PageTitleNotFound`, 사안 경로에서 `topic`이 `Some(t)` → `PageTitleArea{area, topic: t}` = `{area} · {t} · IdeaPot`(Topic=Overview, ImpactReview=Impact, Artifacts·Handoff=Artifacts, Concepts, ClientRelay, SharingSettings=Sharing settings), 그 밖(사안 정보 없음, 거절 포함) `ProductName`(`IdeaPot`, 12.3·`experience-tracer.spec.ts:135` 그대로). `PageTitle`은 `ShellFrame`(epoch 키) 안이라 접근 상실 때 함께 다시 그려진다.

**카탈로그(영어·한국어, `*` 전부 새 키).**

| 키 | English | 한국어 |
|---|---|---|
| SkipToContent | Skip to main content | 본문으로 건너뛰기 |
| NavLabel / NavWorkspaceGroup / NavHome | Workspace and topic / Workspace / Home | 공간과 사안 / 공간 / 공간 홈 |
| NavCurrentLocation / NavCurrentTopicGroup | Current location / Current topic | 현재 위치 / 현재 사안 |
| NavMainFlow / NavOtherAreas | Main flow / Other areas | 주 흐름 / 그 밖 |
| AreaOverview / AreaEvidence / AreaUnderstanding / AreaDecision | Overview / Evidence and claims / Understanding and stance / Decision | 개요 / 근거와 주장 / 이해와 입장 / 결정 |
| AreaImpact / AreaArtifacts / AreaConcepts / AreaClientRelay / AreaSharingSettings | Impact / Artifacts / Concepts / Client relay / Sharing settings | 영향 / 산출물 / 개념 / 고객 중계 / 공유 설정 |
| IdentitySignedInAs(h) / IdentitySignedIn / SignOutAction | Signed in as {h} / Signed in / Sign out | 로그인: {h} / 로그인됨 / 로그아웃 |
| NavOpen | Open navigation | 탐색 열기 |
| PageTitleArea{area, topic} / PageTitleNotFound | {area} · {topic} · IdeaPot / Page not found · IdeaPot | {area} · {topic} · IdeaPot / 페이지를 찾을 수 없음 · IdeaPot |
| NotFoundHeading / NotFoundBody / GoHome | Page not found / This address does not lead to a page in IdeaPot. / Go to the home page | 페이지를 찾을 수 없음 / 이 주소에는 IdeaPot 화면이 없습니다. / 공간 홈으로 가기 |
| ShellErrorHeading / ShellErrorBody / ShellErrorRetry | This screen could not be shown / Something unexpected stopped this screen. Try again, or go to the home page. / Try again | 이 화면을 보여 줄 수 없습니다 / 예기치 않은 문제로 이 화면이 멈췄습니다. 다시 시도하거나 공간 홈으로 가세요. / 다시 시도 |

`HomeSignInLink`는 삭제. `ProductName`은 앱 막대에서도 쓴다. 이름 충돌 검사: e2e의 exact 링크·제목 이름(`Client relay (S-11)`, `Impact review (S-09)`, `Artifacts (S-10)`, `Sharing settings`, `Topics`, `Understanding and stance` 제목 등)과 nav 링크 이름이 같지 않다 — nav의 `Sharing settings` 링크는 만들지 않는다(엔트리 18).

**클래스(`@design-components` 안, `var(--ds-*)`만).** `app-frame`(grid: `--ds-space-navigation-width` + `minmax(0,1fr)`, 높이 100vh, 배경 surface), `app-frame--signed-out`(단일 열), `app-content`(flex column, `min-height:0`, overflow hidden — 이전 세대 `main.flex-1 overflow-auto`가 지금처럼 안에서 스크롤), `app-main`, `app-bar`(surface-raised, 아래 border, padding space-3, label 타이포), `skip-link`(포커스될 때만 화면 위에 보이는 막대: 평소 화면 밖, `:focus`에서 제자리; 44px; USER-DECISION 12), `workspace-nav`(surface, ink-secondary, label 타이포, padding space-3, 오른쪽 border, overflow auto), `workspace-nav__label`(meta 타이포), `workspace-nav__divider`(위 border), `workspace-nav__list`, `workspace-nav__link`(블록, `min-height` control-min, padding space-2 space-3, radius sm, ink-secondary, 밑줄 없음), `.workspace-nav__link[aria-current="page"]`(surface-raised 배경, primary 글자, border), `workspace-nav__marker`(meta), `workspace-nav__topic`(ink-primary), `workspace-nav__identity`, `nav-toggle`(넓은 폭 `display:none`), `workspace-nav--open`, `context-header`(surface-raised, ink-primary, radius md, padding space-4, `min-height` space-6), `visually-hidden`. 좁은 폭 규칙은 `@media (max-width: 719.98px)` 리터럴(C3는 `var(` 안만 검사, 클래스는 깊이 0에서도 정의해야 C1 집합에 듦 — experience.rs :528–569). 포커스 규칙 :635–642의 선택자에 `.skip-link`, `.workspace-nav__link`를 더한다(`action-control`·`link-control`은 이미 있음). 대비: ink-secondary/surface·primary/surface-raised는 DESIGN :220–234의 계산 범위 안.

**a11y 게이트(`assert_a11y_css_floor`, 새 기준).** (1) `prefers-reduced-motion` 있음; (2) 스타일시트 어디에도 `prefers-color-scheme` 없음(D68, 다크 모드 비노출); (3) `@design-components` 블록에 선택자 목록이 `.skip-link`·`.workspace-nav__link`·`.action-control`·`.input-control__field`·`.link-control`·`.topic-link`를 모두 포함하고 본문이 `outline: var(--ds-space-focus-width) solid var(--ds-color-focus-ring)`인 `:focus-visible` 규칙이 있음; (4) `.skip-link` 규칙이 그 블록에 있음. 이전 세대 기준(`--color-focus-ring`, `--font-document|ui|mono`, epistemic tier, `dashed`)은 뺀다 — 제품 모듈이 `epistemic-badge`·`epistemic-tier` 클래스를 쓰지 않고(`crates/web/src`의 `epistemic` 일치는 `epistemic_state` 필드뿐: `concept.rs:1530`, `concept/relations.rs:367`·`:1426`) 폰트 seam은 정리 엔트리 19의 일이다. PC: 적합 fixture 통과 + 포커스 규칙 없는 fixture 거절 + 적합 fixture에 `@media (prefers-color-scheme: dark) {}`를 더한 fixture 거절(셋 다 한 PC 함수 안, 비공허). SSR 부분은 기존 명령(:848–856) 그대로 `a11y_shell_keyflow` 필터.

**테스트(`web` SSR·단위).** 셸 렌더는 `Router::<Route>`를 시험 경로(dioxus-history의 메모리 history 초기 경로, 0.7.9 방식은 구현자가 확인해 Notes에 적음)와 신원 context(`Option<SignedInWire>`)·로케일 context로 띄운다.
- `a11y_shell_keyflow_signed_in_frame`: 첫 포커스 요소가 `a.skip-link[href="#main-content"]`, `nav[aria-label="Workspace and topic"]`, `#main-content[tabindex="-1"]` 안에 `<main` 하나, `<h1` 하나, 상태 영역.
- `a11y_shell_keyflow_identity_and_sign_out`: `Signed in as tracer_owner`, `method="post"`·`action="/api/logout"`, `Sign out`; `handle: None` → `Signed in`.
- `a11y_shell_keyflow_signed_out_frame`(`/login`): `<nav` 없음·`Sign out` 없음·앱 막대 `IdeaPot`·언어 전환 있음.
- `a11y_shell_keyflow_no_retired_chrome`: 셸 HTML에 `Toggle light/dark theme`, `command-palette-trigger`, `⌘K`, `role="dialog"`, `Go to DAG` 없음; 양성 대조: `legacy_shell_tests`의 harness로 `AppHeader`(ChromeModal context) + 열린 `CommandPalette`를 렌더하면 같은 다섯 문자열이 있음.
- `a11y_shell_keyflow_topic_home_*`(:185–227 대체): landmarks·로딩 그대로, 컨트롤 목록에서 `Sign in` 제거, 홈에 `href="/login"` 없음(양성 대조: `Link { to: Route::Login {} }` 단독 렌더에 `href="/login"` 있음).
- `a11y_shell_keyflow_not_found`: `"/no-such-page"`, `"/session/x"`, `"/topic/"`, `"/topics/x/unknown"`가 `Route::NotFound`로 파싱; 화면 영어·한국어 전체 문장, `Route did not match`·`Failed to parse` 없음.
- `a11y_shell_keyflow_error_boundary`: 경계 안의 throw 컴포넌트(실행됐음을 thread-local 깃발로 확인 — 양성 대조) → 카탈로그 오류 화면, 던진 메시지 문자열 없음.
- `nav_model` 표(`workspace_nav.rs`): 목록에 있는 사안의 각 경로 → 현재 영역·제목·`return_to`; 목록에 없는 id·`None` 목록·`not-a-topic` → 같은 `NavModel`(동등 비교) 이고 `return_to == "/"`; Home·Login → 사안 없음·`return_to` 경로; NotFound → `"/"`.
- `page_title` 표: 위 "페이지 제목" 매핑의 영어·한국어(사안 정보 없음 → `IdeaPot`).
- `locale_ssr_tests`: 바뀐 단언 갱신 + 셸 한국어 전체 문장(앱 막대·nav·없는 경로·오류 화면) + 한국어 렌더에 영어 카탈로그 값 없음.
- server: `auth.rs` 단위(B1 목록), `topic_list_access`. adapters: turso·pg tracer 단언.

**e2e(`app-shell.spec.ts`, 테스트 4개, tracer 계정).**
1. `the signed-in shell names the person, offers sign out and no retired chrome` — `signIn` owner; `workspaceNav`에 `Signed in as tracer_owner`, `Home`(aria-current); `expectExperienceFloor(workspaceNav(page), { present: [home, signOut, localeButton] })`; Tab 한 번 → 건너뛰기 링크 포커스·`expectFocusRing`, Enter → `#main-content` 포커스; `Control+k`·`Meta+k` 뒤 `getByRole("dialog")` 0(양성 대조: `page.setContent`의 `role=dialog`는 1); `emulateMedia({ colorScheme: "dark" })` 전후 `html` 계산 배경 같음(양성 대조: `document.documentElement.classList.add("dark")` 뒤 다름 — `.dark` 규칙은 남아 있음); 테마·`⌘K` 버튼 0; `Sign out` → `/login`, `openHome` 시도 → `/login`, 옛 쿠키로 `/api/events` 401(tracer.spec :128–140 방식).
2. `topic navigation and titles name only topics the viewer can open` — owner `openTopicFromHome`(A, 비공개); observer `openTopicFromHome`(B) → `openTopic(B)`: nav `Current topic` 아래 B, `Overview` 현재, `contextHeader` h1 B, 제목 `Overview · B · IdeaPot`, `expectExperienceFloor(contextHeader(page))`; nav `Impact` 클릭 → URL `routes.impact(B)`, 제목 `Impact · B · IdeaPot`, `Impact` 현재, `#main-content` 포커스; observer가 A·무작위 UUID·`not-a-topic` 방문(`openTopic(…, null)` + `Topic unavailable` 대기): nav에 `Current topic` 없음, `contextHeader` 0, 제목 `IdeaPot`, `page.content()`에 A의 제목·id 없음, 셋의 body 텍스트·접근성 트리 동일; 양성 대조: owner가 A를 열면 nav·header·제목에 A.
3. `unknown addresses and retired screens show the not-found screen` — 로그인: `page.goto(routes.unknown())` 응답 404, h1 `Page not found`, 제목, 본문에 `Route did not match` 없음, `expectExperienceFloor(page.locator("main"))`, `reportDefaultViewBudget(…, "not-found", homeLink)`, 링크 → 홈; `routes.retiredSession(uuid)` 404 같은 화면(양성 대조: `routes.home()` 200); 새 context(로그아웃): `routes.unknown()` 404, `navigation` 0, `Sign out` 0, 언어 전환 있음, `expectExperienceFloor(appBar)`.
4. `the compact navigation opens and closes without trapping focus` — 390×844, `signIn`, `openTopic`(observer 소유 사안): nav 숨김, `Open navigation`(aria-expanded false) 바닥 통과; 클릭 → nav 보임·첫 링크 포커스; Escape → 숨김·토글 포커스; 다시 열어 `Impact` → URL 이동·nav 숨김; 1440 폭으로 바꾸면 토글 숨김·nav 보임.

수치: 66 spec files, `existing` 65, backend stack당 184 tests(12.3 뒤 65/64/180에서 +1/+1/+4). 기존 스펙 수정은 `level: 1` → `level: 2` 네 줄뿐. 거절 동일성 비교들은 접근 불가·없음 모두 nav에 사안 절이 없고 목록 로딩 여부와 무관하게 같은 셸이라 새 대기가 필요 없다(nav에 다른 사안 목록이 없기 때문 — USER-DECISION 2를 바꾸면 이 성질과 `epic-client-relay.spec.ts:769`의 UUID 허용 목록이 깨진다).

**남김(deferred-work에 기록).** `is_protected_path`(auth.rs:156–165)가 `/topics/…` 영역 경로를 보호하지 않아 로그아웃 방문자가 로그아웃 프레임과 401 읽기를 본다(이번 변경 없음); 주 흐름 조각 링크 셋(엔트리 6·7·15가 영역 화면으로 교체); 표면 안 링크(`← Topic`, `Impact review (S-09)` 등, 각 표면 엔트리); context-header의 목적·버전·뷰(6)·모드(10); 이전 세대 `.dark` 규칙·`ChromeModal`·`legacy_shell_tests`(엔트리 19·13); 이전 세대 `*:focus-visible` 2px(:195–201, 엔트리 19). 12.3 항목 :447의 "헤더 chrome은 경험 바닥 밖(엔트리 5)"은 해소로 고친다.

**규모.** `oversized`. 셸·신원·제목·없는 경로·게이트가 같은 레이아웃과 같은 AD-8 근거를 공유해 나누면 각 조각이 증명하지 못한다. 배치: B1 신원 읽기(adapters·wire·server·web context, 화면 무변경) → B2 스타일시트·a11y 게이트 CSS(화면 무변경, 게이트 SSR은 아직 옛 테스트) → B3 셸·라우트·제목·h1·카탈로그 → B4 SSR·단위 테스트·게이트 테스트·정적 검사 범위 → B5 e2e·문서. B3 직후에는 옛 a11y SSR 테스트가 실패하므로 B3와 B4는 같은 구현자가 이어서 하고 검증은 B4 뒤에 한다.

## Verification

메인 검증자가 배치 끝마다 실행한다(B3는 B4와 함께). cargo는 대상 target을 이름으로 지정한다.

**Commands:**
- B1–B4 뒤 각각: `cargo check --workspace --all-targets --features ideapot-adapters/pg,ideapot-adapters/turso` — 성공.
- B1: `cargo test -p ideapot-adapters --features turso --test turso_tracer`; `cargo test -p ideapot-adapters --features pg --test pg_tracer -- --ignored`(DATABASE_URL 또는 Docker 필요 — 없으면 Notes에 미실행 기록); `cargo test -p ideapot-wire --lib`; `cargo test -p ideapot-server --lib auth`; `cargo test -p ideapot-server --test topic_list_access`; `cargo test -p ideapot-web --features server --lib` — 통과.
- B2: `cargo xtask verify` — `A11y shell keyflow`(CSS 부분)과 새 PC PASS(SSR 부분은 옛 테스트로 아직 PASS).
- B3+B4: `cargo test -p ideapot-web --features server --lib`(a11y_shell_keyflow·legacy_shell·locale_ssr·page_title·workspace_nav); `cargo test -p ideapot-server --test topic_detail_access`; `cargo xtask experience-check --self-test` — exit 0; `cargo xtask experience-check` — `0 violations`; `cargo xtask verify` — FAIL 0.
- 마무리: `cargo fmt --all` 뒤 `cargo fmt --check`; `cargo clippy --workspace --all-targets --features ideapot-adapters/pg,ideapot-adapters/turso -- -D warnings`; `cargo clippy -p ideapot-web --features web --target wasm32-unknown-unknown -- -D warnings` — 경고 0(제품 경로에서 빠진 보존 항목이 dead code가 되지 않음을 포함).
- B5: `npm --prefix e2e run check:helpers` — `0 violations in 66 spec files`; 12.2의 `--list` 명령 — `Total: 184 tests in 66 files`; PG compose e2e(README :1103–1106, `--profile e2e run --rm --build playwright`) 다음 Turso compose e2e(README :1122–1125, `--profile turso-e2e run --rm --build playwright-turso`) — 각각 `184 passed`, `[budget] not-found` 줄.

**Manual checks:**
- 이미지로 빌드한 앱에서 1440·390 폭, 영어·한국어로 홈·사안·영역·없는 경로·로그인 화면을 보고 A-V1 값의 실제 렌더(USER-DECISION 10의 재검토 입력)를 확인한다.
- 브라우저 탭에서 `/session/<uuid>`·`/no-such-page` 응답 헤더가 404이고 본문이 셸 화면인지 확인한다.

## USER-DECISION DEFAULTS

1. **신원 표시의 근거(STOP S1).** 계정 저장소에 읽기 `AccountStore::handle(account_id)`(pg·turso)를 더하고, 인증 미들웨어가 HTML 페이지 요청에만 조회해 `SignedInWire`로 SSR에 넘긴다. epic Boundaries(`web` delivery만, 예외 둘)를 adapters·server로 넓히는 일이라 승인이 필요하다. 거절하면 대안은 핸들 없이 `Signed in` + `Sign out`만 보이는 것이다(adapters 무변경).
2. **nav 구성.** Home · 현재 사안(제목 + 영역 목록) · 신원 · 로그아웃 · 언어 전환만 둔다. 다른 사안 목록(시안 s01 :113–115, s02 :154–155)은 넣지 않고 Home에서 고른다. 넣으면 홈의 사안 링크 이름 충돌로 e2e 8줄을 `main` 범위로 바꾸고 `epic-client-relay.spec.ts:769`의 `page.content()` UUID 검사를 nav 밖으로 좁혀야 한다.
3. **주 흐름 영역 셋.** `Evidence and claims`·`Understanding and stance`·`Decision`은 개요 안 절로 가는 조각 링크(`#evidence`(새 id)·`#understanding`·`#decision`)로 두고 현재 표시하지 않는다. 엔트리 6·7·15가 영역 화면을 만들 때 라우트 링크로 바꾼다. 대안: 그 엔트리까지 목록에서 뺀다.
4. **context-header 내용.** 접근 가능한 사안 경로에서 영역 이름(meta) + 사안 제목(h1)만. 목적·버전/최신·콘텐츠 뷰는 엔트리 6, 작업 모드는 엔트리 10. 홈에는 context-header를 두지 않는다(공간 이름이 제품에 없고, sharing-defaults 문구상 공간은 배포 전체다).
5. **h1 하나.** S-02 workbench의 제목 h1(`workbench.rs:341`)을 지워 header로 옮기고, 로드된 표면 h1 여섯(impact·artifacts·concepts·client-relay·handoff·sharing-settings)을 h2로 낮춘다. e2e `level: 1` 네 줄을 `level: 2`로 바꾼다. 오류·거절 상태의 h1은 그대로.
6. **페이지 제목.** `{영역} · {사안} · IdeaPot`(접근 가능할 때), 사안 정보가 없으면(거절·로딩) `IdeaPot`(12.3 그대로), 없는 경로 `Page not found · IdeaPot`, handoff는 Artifacts 영역 이름.
7. **은퇴 화면.** `/session/:id` 라우트를 지워 없는 경로(404)로 보낸다. `setup_app_keyboard`(⌘K 배선)·`toggle_palette`는 지운다. `components/*`·`load_artifact` 파일·항목은 보존하고 `ChromeModal`·`setup_theme`은 `pub`으로 경고 없이 남긴다. 이전 세대 Shell·팔레트 SSR 테스트는 `legacy_shell_tests.rs`로 옮겨 계속 돌린다(게이트 필터 밖).
8. **없는 경로·오류 화면.** catch-all 라우트에 HTTP 404, 본문 오류 경계에 HTTP 500(SSR), 오류 원문은 보이지 않는다. 로그아웃 방문자에게도 404 안내 화면(로그인으로 보내지 않음).
9. **다크 모드.** OS 다크 선호 규칙(`tailwind.css:116–153`, `:323–330`)을 지운다(전환이 없어도 OS 설정으로 다크가 노출되므로). `.dark` 클래스 규칙은 닿는 코드가 없으니 엔트리 19가 지운다. 게이트가 `prefers-color-scheme`를 거절한다.
10. **A-V1 재검토(STOP S2).** DESIGN.md :212·D76은 "12.3 적용 뒤 다시 보고 바꿀 값은 12.5가 반영"이라 하나 재검토 결과는 어디에도 기록되지 않았다. 기본: 값을 바꾸지 않는다(12.3의 경험 바닥이 이 값으로 통과). 체크포인트에서 사용자가 바꿀 값을 고르면 DESIGN.md frontmatter를 먼저 고치고 스타일시트 토큰 블록을 같게 맞춘다(C4가 강제). 후보로 볼 현재 값: `primary #155E55`, `on-primary #FFFFFF`, `surface #F6F8F7`, `surface-raised #FFFFFF`, `ink-primary #172321`, `ink-secondary #4B5855`, `border #D3DCD9`, `control-border #687873`, `focus-ring #005FCC`, `warning #765000`, `error #A12828`, `success #286344`, 글꼴 heading 24px/650/1.3·body 16px/400/1.55·label 14px/600/1.4·meta 13px/400/1.45, 간격 4/8/12/16/24/32px, `control-min 44px`, `reading-max 960px`, `navigation-width 240px`, `assistant-width 360px`, `breakpoint-compact 720px`, `focus-width 3px`, 반경 4/8px(DESIGN.md :15–64).
11. **a11y 게이트 CSS 기준.** 이전 세대 기준(폰트 seam·epistemic tier·dashed·`--color-focus-ring`)을 빼고 DESIGN 포커스 규칙(셸 클래스 포함)·reduced motion·`prefers-color-scheme` 없음·`.skip-link`를 요구한다. PC는 두 위반을 각각 거절.
12. **건너뛰기 링크.** 포커스될 때만 보이는 막대(평소 화면 밖). 대안: 시안처럼 늘 보이는 44px 막대.
13. **좁은 폭 nav.** 이번에 만든다(EXPERIENCE :207의 workspace-nav 계약): 720px 미만에서 접히고 비모달 토글로 연다.
14. **언어 전환 위치.** 로그인 프레임은 nav 아래쪽, 로그아웃 프레임은 앱 막대. `return_to`는 홈·로그인이면 그 경로, 접근 가능한 사안 경로면 그 경로, 그 밖(거절·없는 경로)은 `/`(접근 불가 id가 HTML에 들어가지 않게).
15. **SSE 연결.** 신원이 있고 `/login`이 아닐 때만 연다(로그아웃 방문자의 401 재연결 없음).
16. **e2e.** 새 spec 하나(테스트 4개)로 66 files / 184 tests, `existing` 65. 기존 스펙은 `level` 네 줄만 바꾼다.
17. **미보호 영역 경로.** `/topics/…`가 `is_protected_path`에 없는 것은 이번에 고치지 않고 deferred-work에 남긴다.
18. **배치.** B1–B5, B3와 B4는 한 구현자가 이어서 하고 그 뒤에 검증한다.
