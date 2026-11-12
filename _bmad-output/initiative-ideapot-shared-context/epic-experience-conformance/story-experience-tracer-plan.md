---
title: '경험 tracer: 로그인과 공간 홈에서 카탈로그·로케일·거절 코드·토큰·공용 컨트롤·경험 단언을 끝까지'
type: 'feature'
ticket: '3'
created: '2026-11-12'
status: 'built'
baseline_revision: 'fe730582d366424b0a4634c4087eb476a936c3bb'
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
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/DESIGN.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/mockups/s01-workspace-home.html'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/architecture-ideapot-shared-context/architecture-ideapot-shared-context.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-experience-conformance/story-e2e-helpers-plan.md'
warnings: ['oversized']
deferred: []
---

표기: "확인"은 HEAD `6a122c9` 작업 트리에서 읽어 확인한 이름·줄이다. "plan-only"는 이 계획이 새로 정하는 이름이다. "12.2 산출"은 엔트리 2가 지금 `e2e/support.ts`에 만드는 중인 helper(미커밋 작업 트리에서 이름 확인, 줄은 유동)로, 이 엔트리는 12.2가 닫힌 트리에서 시작한다. 이 엔트리는 도메인·이벤트·ledger·권한 판정·영속을 바꾸지 않는다.

<intent-contract>

## Intent

**Problem:** `web`의 사용자 문구는 컴포넌트마다 영어 리터럴이고(로케일·`html lang` 없음), 사안 읽기 거절은 server 함수가 `ServerFnError::new("not found")` 문자열을 보내고 `web`이 그 문자열을 비교해(`topic_read_denied`, routes.rs:1894–1900) 화면을 고르며, 스타일시트에는 DESIGN 토큰이 없고 정의되지 않은 클래스(`bg-accent-primary`, `text-on-accent`, `border-border-default`, `text-danger`, `text-page-title`)가 쓰이고, 공용 컨트롤·경험 단언·정적 검사가 없다. 그래서 E4·E6·E9의 계약을 어느 화면에서도 증명하지 못한다.

**Approach:** 로그인과 공간 홈(S-01) 두 화면과 사안 읽기 거절 한 경로를 세로로 끝까지 잇는다: `web`의 문구 카탈로그(영어·한국어, 컴파일 시 완전성), 쿠키 로케일(영어 기본, SSR에서 읽음, `html lang`, e2e 영어 고정), `wire`의 메시지 코드를 기존 Dioxus 오류 payload의 `data`에 실어 보내고 `web`이 코드로 카탈로그 문장을 고르는 거절 경로, 스타일시트의 DESIGN 토큰 블록과 컴포넌트 클래스, 공용 컨트롤 세 가지(action-control, input-control, feedback-message), `e2e/support.ts`의 경험 단언 helper와 `cargo xtask experience-check`의 두 정적 검사(정의되지 않은 토큰 클래스, 카탈로그 밖 문구)를 이행된 모듈 목록 범위로 둔다.

## Boundaries & Constraints

**Always:**

- **영어 기본, 영어 값 보존.** 기본 로케일은 영어이고(epic-locale-completion 전까지), 모르는 쿠키 값도 영어다. 이 엔트리가 옮기는 기존 문구의 영어 값은 지금 리터럴과 바이트가 같다(기존 e2e·SSR 단언 무변경). 새로 생기는 문구만 새로 쓴다(Design Notes 카탈로그 표).
- **로케일 격리.** 로케일은 렌더(카탈로그 선택, `html lang`, 페이지 제목)에만 쓰인다. `#[server]` 함수의 인자·본문, wire DTO의 내용, 권한 판정, 맥락 버전·cursor는 로케일을 모른다(정적 규칙 L1·L2로 강제, e2e T4로 관찰).
- **거절 코드 한 경로.** `load_topic_ai_reflected`(routes.rs:568–578 → `load_topic_ai_snapshot` :485–566)의 모든 거절 분기는 같은 코드 `TopicUnavailable`를 오류 payload `data`에 싣는다. 없는 사안·접근할 수 없는 사안·해석할 수 없는 id의 응답 본문은 바이트까지 같다. HTTP 상태(500)와 `message` 문자열은 지금 그대로다. `web`은 이 경로에서 `message`를 비교하지 않는다. 모르는 코드는 원문 fallback 없이 일반 거절 문장이다.
- **표면 코드 금지.** S-01..S-12 문자열은 카탈로그 값·접근성 이름·페이지 제목에 없다(정적 규칙 T4).
- **A-V1 값 그대로.** DESIGN.md frontmatter의 값을 그대로 렌더한다(정적 규칙 C4·C5가 값 일치를 검사). 값을 바꾸지 않는다(12.1 결정, D76).
- **경험 바닥(차단).** 두 화면과 거절 화면의 `main` 안 모든 행동·입력: 보임(주요 행동), DESIGN 대비 목표(텍스트 4.5:1·큰 텍스트 3:1·컨트롤 경계와 포커스 3:1), `{spacing.control-min}`(44px) 가로·세로, 보이는 포커스. 이행된 범위의 정의되지 않은 토큰 클래스 0, 카탈로그 밖 문구 0. 기본 보기 예산(1440×900)은 보고만 한다.
- **e2e 규약.** 표면 이동·폼 열기는 `e2e/support.ts` helper로만(12.2 규칙 R1–R8 통과), 역할·접근 가능한 이름 우선, 영어 로케일 고정은 `playwright.config.ts`와 `openLogin` 한 곳.
- **배치 순서.** B1 → B2 → B3 → B4 → B5(Tasks). 각 배치 끝의 검증 명령이 통과한 뒤 다음 배치.

**Never:** 도메인·application 서비스·이벤트·ledger·영속·권한 판정 변경(conformance 대상 변경 없음); 새 capability나 새 읽기 필드(홈 목록에 목적·내 상태 추가 금지 — 지금 DTO의 제목·버전만); 탭 바; 작업 모드(엔트리 10); workspace-nav·context-header·건너뛰기 링크·로그아웃·셸 배치·헤더의 테마 전환과 팔레트 제거(엔트리 5); 이전 세대 토큰 제거나 값 변경, `@theme` 수정(엔트리 19); A-V1 값 변경(엔트리 5); 다른 `"not found"` 비교 30여 곳의 코드화(각 표면 엔트리·epic-locale-completion); 서버가 만든 문장(attention 항목 문장·링크 라벨, `open_topic` 거절 이유)의 번역·코드화; AI 응답 언어 지시(D80, 이 엔트리 범위 아님); `Accept-Language` 해석; 문자열 비교로 거절 판정; 카탈로그 원문 fallback; `#[allow(clippy::...)]`, `serde_json::Value` 타입 경로를 `web`에 쓰기(인코딩·디코딩은 `wire`가 한다); 이전 세대 파일 삭제(D32); 다른 plan·`e2e/check-helpers.mjs` 규칙 변경.

## I/O & Edge-Case Matrix

| 상황 | 입력 / 상태 | 결과 |
|---|---|---|
| 첫 방문 | 쿠키 없음, `GET /login` | `<html lang="en">`, 제목 `Sign in · IdeaPot`, 영어 카탈로그 문장 |
| 한국어 선택 | `POST /api/locale` `locale=ko&return_to=/login`(Origin 일치) | 303 → `/login`, `Set-Cookie: ip_locale=ko; Path=/; HttpOnly; SameSite=Lax; Max-Age=31536000`(+`Secure` 조건부), 다음 응답 `<html lang="ko">`·한국어 문장 |
| 잘못된 선택 | `locale=fr` 또는 `return_to=//evil`·`https://x`·`/\x`·제어 문자 | 쿠키 변경 없음 / `return_to`는 `/`로 대체, 303 |
| Origin 불일치 | `POST /api/locale` Origin 다름·없음 | 403 기존 `ErrorEnvelopeWire{Denied}`(auth.rs:105–115), 쿠키 없음 |
| 모르는 쿠키 값 | `ip_locale=xx` | 영어 |
| 접근 불가 사안 | 비구성원이 `/topic/{id}` | 응답 500 `{"message":"not found","code":500,"data":{"schema_version":1,"code":"TopicUnavailable"}}`, 화면 `Topic unavailable` + 두 문장, 재시도 없음, 제목 `IdeaPot` |
| 없는 사안 / 잘못된 id | 무작위 UUID / `not-a-topic` | 위와 본문·화면·접근성 트리·제목이 바이트까지 같음 |
| 한국어 거절 | 같은 오류, 로케일 ko(SSR 테스트) | `사안을 열 수 없음` + 한국어 문장, 사안 제목 없음, 영어 카탈로그 값 없음 |
| 코드 없는 오류 | `ServerFnError::new("not found")`(data 없음) | 이 경로에서는 거절 아님 → 일시 실패(재시도 버튼) |
| 모르는 코드 | `data`가 디코드되지 않음(다른 schema_version·모르는 코드) | 일반 거절 문장, 보호 내용 제거, 재시도 없음 |
| 401 | 미들웨어 401(`code: 401`) | 기존처럼 같은 거절 화면 |
| 일시 실패 | `"topic access unavailable"`, `"request failed"`, `"reflection pending"`, 전송 오류 | 기존 문구 + `Retry topic refresh`(보호 내용은 마지막 승인 상태 유지 규칙 그대로) |
| 홈 주문형 폼 | 홈 진입 | `Open a topic` 버튼(aria-expanded=false), 폼 `hidden`; 누르면 폼 보임·제목 입력에 포커스; 닫으면 버튼으로 포커스·입력 보존 |
| 결과 불명 | `open_topic` 응답 유실 | feedback-message(오류 톤) 카탈로그 문장, 입력 보존, 다시 누르면 같은 command id(기존 동작) |
| 서버 거절 | `open_topic`이 `ServerError{message}` | `The topic was not opened: {message}`(서버 문장은 영어 그대로) |
| 정적 검사 | 완료 트리 `cargo xtask experience-check` | `0 violations in N scoped items`, exit 0 |
| 심은 위반 | `--self-test` | C1–C5·T1–T4·L1·L2 각각 정확히 그 줄 보고, 음성 fixture 0건, exit 0 |
| 예산 | 1440×900 기본 상태 | 길이·입력·행동·탭 정지 보고(첨부·콘솔), 초과해도 통과 |

</intent-contract>

## Code Map

- `crates/web/src/routes.rs`(2744줄) — 확인: imports :25–53(형제 route 컴포넌트를 모듈에서 가져오는 선례 :27–34), `persistence_failure` :117–131(`PortError::NotFound` → `"not found"`, `Denied` → `"request denied"`), `load_topic_ai_snapshot` :485–566(거절 분기 :496–501·:506·:511·:514·:523–524·:530·:535·:541·:544·:552·:555, 설정 누락 `"topic unavailable"` :519는 일시 실패), `load_topic_ai_reflected` :568–578, `request_principal` :1094–1102(`FullstackContext::current()` 선례), `list_topics_snapshot`/`list_topics_reflected` :1104–1162, `open_topic` :1164–1205(오류 `error.to_string()` :1191), `Route` :1545–1568(`Home {}`·`Login {}`), `AppLayout` :1574–1635(제목 없음, `route` :1587), `Home`/`TopicHome` :1701–1888(문구·정의되지 않은 클래스, `problem.to_string()` 노출 :1844·:1852–1854, `data-hydrated`·`data-reflected-cursor` :1758–1759), `topic_read_denied` :1890–1900(문자열 비교), `Topic` 읽기 :1923–1962, 실패 분기 :2361–2375, 로딩 :2376–2380, `login_error_in_url` :2384–2389, `Login` :2391–2438, `topic_read_tests` :2671–2705.
- `crates/web/src/app.rs`(12줄) — 확인: `document::Title { "IdeaPot" }` :9, 스타일시트 링크 :8.
- `crates/web/src/lib.rs`(33줄) — 확인: 모듈 목록 :1–26, 테스트 모듈 :30–33.
- `crates/web/src/attention.rs`(1287줄) — 확인: 라벨 helper :166–229, `announce` :278–308, `AttentionList` :311, `AttentionSection` 문구 :449–520, `AttentionItem` :524–565, S-12 `NotificationSettings` :567–(이 엔트리 범위 밖), SSR 단언 :828–849(영어 그대로 통과해야 함).
- `crates/web/src/command.rs` — 확인: `failure` :42–52(다른 경로의 문자열 분류; 이 엔트리는 손대지 않음).
- `crates/web/src/a11y_shell_keyflow_tests.rs` — 확인: `render_topic_home` :92–96(Router, locale context 없음), 홈 단언 :185–227(`Topics`, `Sign in`, `Open a topic`, `Title`, `Purpose`, `Open topic`, `Your topics`, `Loading topics`, `role="status"`, `data-hydrated="false"`). 변경 없이 통과해야 한다.
- `crates/web/Cargo.toml` — 확인: `serde_json`은 `web`·`server` feature에서만(:12, :34–35). `web`은 `serde_json`을 직접 쓰지 않는다(wire helper 사용).
- `crates/wire/src/lib.rs` — 확인: crate 단위 `#![allow(clippy::disallowed_types)]` :7(serde 경계), 모듈 목록 :23–49, `WIRE_SCHEMA_VERSION = 1` :64, `ErrorCodeWire`/`ErrorEnvelopeWire` :218–233(axum 핸들러용, 변경 없음).
- `crates/server/src/auth.rs` — 확인: `SESSION_COOKIE` :18, 쿠키 속성 선례 :63–66, Origin 검사 :105–115, `is_protected_path` :152–158(`/api/login`·`/api/logout`만 예외), `cookie_value` :208–216, 테스트 :220–230·:337–383(클라이언트 `ErrorPayload` 모양 `message`·`code` 선례).
- `crates/server/src/lib.rs` — 확인: `app_router_with_auth_state` :73–94(`/api/login` 라우트 :79, auth layer :85–88).
- `crates/server/tests/topic_detail_access.rs` — 확인: 단일 `#[tokio::test]` :118–274(OnceLock 상태라 한 함수), 거절과 없음의 `to_string()` 동일 :272–273(Display가 details를 포함하므로 같은 data면 계속 성립).
- Dioxus 0.7.9(레지스트리 소스 확인) — `ServerFnError::ServerError { message, code: u16, details: Option<Value> }`(dioxus-fullstack-core error.rs:34–43), `ServerFnError::new` = 500(:86–93), 서버→클라이언트 payload `ErrorPayload { message, code, data }`(dioxus-fullstack magic.rs:89–96, :760–775), 클라이언트가 `data`를 `details`로 복원(magic.rs:300–308, request.rs:63–72); `use_server_cached`(prelude, fullstack-core server_cached.rs:26); `document::Title`은 마운트·변경 때 `set_title`(dioxus-document title.rs:33–59, 언마운트 때 되돌리지 않음); `IndexHtml`은 정적 `<html>`(dioxus-server index_html.rs).
- `style/tailwind.css`(337줄) — 확인: `@import`/`@source` :13–16, 이전 세대 `@theme` :18–92(`--color-surface-raised` #F3EEE4·`--color-focus-ring` #1A56DB·`--spacing-5` 20px·`--spacing-6` 24px가 DESIGN 값과 충돌), base :94–211(`*:focus-visible` :195–201), components :213–337. `crates/server/public/style/tailwind.css`는 dx가 만드는 미추적 산출물(`Dioxus.toml` :4–5, `git ls-files` 빈 결과).
- `xtask/src/main.rs`(1935줄) — 확인: 디스패치 :15–39, `cmd_verify` :190–354(실 가드 :204–227, PC :236–), `run_a11y_shell_keyflow` :832–862, `assert_a11y_css_floor` :866–897(`--color-focus-ring`·`--font-*`·epistemic 요구 — 유지), `scan_raw_hex_colors` :903–960. `xtask/Cargo.toml` 의존성 :7–14(`syn` 2.0.118·`proc-macro2` 1.0.106은 Cargo.lock에 있음).
- `e2e/playwright.config.ts`(23줄) — 확인: `testMatch` :5, projects :8–11, `use` :18–22(`locale` 없음).
- `e2e/support.ts` — 12.2 산출: `routes`, `openLogin`, `submitLogin`, `signIn`, `homeReady`, `openHome`, `openTopic(page, topic, settle|null)`, `feedbackMessage`; 12.2의 `e2e/check-helpers.mjs` R1–R8.
- `e2e/tracer.spec.ts` — 확인: 홈 폼을 바로 채우는 곳 :41–43, :81–100, :128–131(주문형 폼이 되면 폼 열기 helper가 먼저 필요).
- `e2e/access-boundary.spec.ts:158–181` — 확인: 거절과 없음의 본문·접근성 트리·제목 동일 단언 패턴(새 spec이 따름).
- `README.md` — 확인: 검증 블록 :316–337, e2e 수치 :964(12.2 뒤 `64 spec files and 176 tests`), `existing` 수 :1023(12.2가 `63`으로 고침).
- `CONVENTIONS.md` — 확인: Styling & Design Tokens :99–134(옛 DESIGN 경로 :107).
- 계약 — 확인: EXPERIENCE 예산 :101–112, Voice :114–131, feedback/action/input :154–156, Interaction Primitives 주문형 폼 :208, Accessibility Floor :216–222; DESIGN tokens :15–64, 컴포넌트 :165–197, 대비 표 :220–234, 포커스 :295–299; 시안 s01 프레임 1 :111–139; 아키텍처 Consistency 'UI e2e' :168·'UI 문구·로케일' :169·오류 :162; D65·D67·D71·D74·D76.

## Tasks & Acceptance

**Execution:**

- [ ] **B1** `crates/wire/src/locale.rs`(새) + `lib.rs` 모듈 줄 — `UiLocale { En, Ko }`(serde, `Default = En`, `parse(&str)`: `"ko"`만 Ko, 그 밖 En; `tag()`: `"en"`/`"ko"`), `LOCALE_COOKIE = "ip_locale"`, `LOCALE_PATH = "/api/locale"`, `LocaleChoiceWire { locale: String, return_to: String }` — 서버 미들웨어·핸들러와 `web` SSR이 같은 이름을 쓰게 한다.
- [ ] **B1** `crates/wire/src/message.rs`(새) + `lib.rs` 모듈 줄 — `MessageCodeWire { TopicUnavailable }`(PascalCase), `RefusalWire { schema_version: u32, code: MessageCodeWire }`, `refusal_details(code) -> serde_json::Value`, `refusal_code(&serde_json::Value) -> Option<MessageCodeWire>`(schema_version ≠ `WIRE_SCHEMA_VERSION`이거나 디코드 실패면 `None`), 단위 테스트(JSON 모양 `{"schema_version":1,"code":"TopicUnavailable"}` 정확 일치, 왕복, 모르는 코드·다른 버전 → `None`).
- [ ] **B1** `crates/web/src/i18n.rs`, `i18n/en.rs`, `i18n/ko.rs`(새) + `lib.rs` — Design Notes "카탈로그": `Msg` enum, 로케일별 exhaustive `match`, `Text`(Copy, `get(Msg) -> Cow<'static, str>`), `use_text()`/`use_locale()`(`try_use_context`, 없으면 En), `request_locale()`(server feature: `FullstackContext::current()`의 `Cookie` 헤더에서 `LOCALE_COOKIE`), `Msg::EXAMPLES`와 exhaustiveness witness, 카탈로그 테스트.
- [ ] **B1** `crates/web/src/app.rs` — `use_server_cached(request_locale)`로 얻은 `UiLocale`을 `use_context_provider`로 제공한다. 리터럴 `document::Title { "IdeaPot" }`(:9)는 B3에서 `PageTitle`이 들어올 때 함께 지운다(배치 사이에 제목이 비지 않게).
- [ ] **B1** `crates/server/src/locale.rs`(새) + `lib.rs` — `set_locale` 핸들러(`State<AuthState>`의 `cookie_secure`가 필요하면 `AuthState`에 `pub(crate) fn cookie_secure()` 접근자 추가), `return_to` 검증(`/`로 시작, `//`·`\`·제어 문자·2048바이트 초과 거부 → `/`), 303; `html_lang` 미들웨어(`text/html` 응답의 첫 `<html` 여는 태그에 `lang` 쓰기·있으면 값 교체, 청크 경계 처리, 바꾼 경우 `content-length` 제거, `tokio-stream` 사용); `app_router_with_auth_state`에 `.route(LOCALE_PATH, post(locale::set_locale))`와 layer. 단위 테스트: I/O 표의 locale 행들, 비 HTML 무변경, 두 번째 `<html` 무변경, 청크 경계.
- [ ] **B1** `crates/server/src/auth.rs` — `is_protected_path`에서 `LOCALE_PATH` 예외(Origin 검사는 그대로), 테스트 :221–230에 `!is_protected_path("/api/locale")` 추가.
- [ ] **B2** `style/tailwind.css` — 이전 세대 블록 뒤에 표식 주석 `/* @design-tokens begin */…end`(`@layer base`의 `:root`)와 `/* @design-components begin */…end`(`@layer components`)를 더한다. 토큰 매핑과 클래스는 Design Notes "토큰·클래스". `@theme`·이전 세대 규칙은 바꾸지 않는다.
- [ ] **B2** `crates/web/src/controls.rs`(새) + `lib.rs` — `ActionControl`, `InputControl`, `FeedbackMessage`(Design Notes "공용 컨트롤") + SSR 단위 테스트(차단 이유 연결·`aria-disabled`, 진행 중 라벨·`aria-busy`, 레이블·힌트·오류의 `aria-describedby`·`aria-invalid`, 톤별 role, 각 루트의 `data-component` 이름).
- [ ] **B3** `crates/web/src/login.rs`(새) — `Login`을 routes.rs :2384–2438에서 옮긴다: `main.screen` 안에 h1, 오류 feedback-message(`?error=invalid`, 기존 조건), 기존 POST 폼(`id`·`name`·`autocomplete` 그대로)을 `InputControl`·`ActionControl(Primary, submit)`로, `LocaleSwitch`.
- [ ] **B3** `crates/web/src/home.rs`(새) — `Home`/`TopicHome`을 :1701–1888에서 옮겨 Design Notes "S-01 구성"대로: 읽기·재시도·명령 id 보존 로직은 그대로, 주문형 폼(`hidden`), 실패 분류는 `ServerError{message}` → 거절(서버 문장 인자), 그 밖 → 결과 불명(문자열 비교 없음).
- [ ] **B3** `crates/web/src/locale_switch.rs`(새) — `LocaleSwitch { return_to: &'static str }`: 현재 로케일 표시(meta)와 다른 로케일로 바꾸는 `ActionControl(Secondary, submit)` 하나, 버튼에 대상 언어의 `lang` 속성, `method=post action=LOCALE_PATH`, hidden `locale`·`return_to`.
- [ ] **B3** `crates/web/src/page_title.rs`(새) + `app.rs` — `PageTitle { route }`: `Login` → `PageTitleSignIn`, `Home` → `PageTitleTopics`, 그 밖 → `ProductName`; `document::Title { "{text}" }`. routes.rs `AppLayout`에 한 줄로 렌더(경로가 바뀌면 제목이 바뀜 — 언마운트로 되돌지 않는 `Title`의 낡은 제목 방지)하고 app.rs :9의 리터럴 `Title`을 지운다.
- [ ] **B3** `crates/web/src/refusal.rs`(새) — Design Notes "거절 경로": server feature의 `refused(message, code) -> ServerFnError`, `topic_read_refusal(&ServerFnError) -> Option<Refusal>`, `Refusal::{TopicUnavailable, Unrecognized}`의 카탈로그 매핑, `TopicReadProblem { refusal: Option<Refusal>, onretry }` 컴포넌트(:2361–2375의 `main` 전체 대체), 단위 테스트(코드 있는 오류=메시지 무관 거절, 코드 없는 `"not found"`=거절 아님, 401=거절, 일시 오류 목록=거절 아님(:2694–2703 목록 유지), 디코드 실패=Unrecognized).
- [ ] **B3** `crates/web/src/routes.rs` — `Home`·`TopicHome`·`Login`·`login_error_in_url` 삭제와 `use crate::{home::Home, login::Login}`; `load_topic_ai_snapshot`의 거절 분기를 `refused(<기존 message>, TopicUnavailable)`로, 그 안의 `persistence_failure` 호출은 `NotFound`/`Denied`만 `refused`로 바꾸는 지역 helper로, `session_payload` 오류는 접근 재확인 뒤 거절이면 `refused("not found", …)` 아니면 원래 오류; `Topic`의 `access_denied`를 `topic_read_refusal(..).is_some()`로, 실패 분기를 `TopicReadProblem`으로; `topic_read_denied`·`topic_read_tests` 삭제(refusal.rs로 이동); `AppLayout`에 `PageTitle { route: route.clone() }`.
- [ ] **B3** `crates/web/src/attention.rs` — `AttentionList`·`AttentionSection`·`AttentionItem`과 라벨 helper(`category_label`, `importance_label`, `delivery_label`, `settings_line`, `summary_line`, `premise_line`, `conditions_line`, `announce`의 문장)의 문구만 카탈로그로(영어 값 동일, 서버 문장·링크 라벨은 인자). helper는 `(Text, …)`를 받는다(호출부 S-12 `NotificationSettings`도 같은 함수를 부르도록 인자만 맞춤). 클래스·마크업 구조는 그대로(엔트리 20).
- [ ] **B3** `crates/web/src/locale_ssr_tests.rs`(새, `#[cfg(all(test, feature = "server"))]`) + `lib.rs` — Design Notes "테스트" 목록.
- [ ] **B3** `crates/server/tests/topic_detail_access.rs` — 기존 테스트 함수 끝에: 제거된 구성원·없는 사안·`"not-a-topic"` 세 오류가 모두 `ServerError{code: 500, message: "not found"}`이고 `details`가 같으며 `refusal_code(details) == Some(TopicUnavailable)`; 세 `to_string()`이 같음.
- [ ] **B4** `xtask/src/experience.rs`(새) + `main.rs` — Design Notes "정적 검사": `cargo xtask experience-check [--self-test]` 디스패치·usage, `cmd_verify`에 `run("Experience static checks", …)`와 `run("PC: experience checks reject planted violations", …)`. `xtask/Cargo.toml`에 `syn = { version = "2", features = ["full", "visit"] }`, `proc-macro2 = { version = "1", features = ["span-locations"] }`.
- [ ] **B5** `e2e/support.ts` — `openLogin`에 영어 고정(`ip_locale=en` 쿠키를 `PLAYWRIGHT_BASE_URL ?? "http://app:8080"`에 추가한 뒤 이동)과 Design Notes "경험 단언 helper"의 export, 홈 폼 helper `openTopicForm(page)`·`openTopicFromHome(page, title, purpose): Promise<string>`(topic id 반환).
- [ ] **B5** `e2e/playwright.config.ts` — `use.locale: "en-US"`, `testMatch`에 `experience-tracer.spec.ts`.
- [ ] **B5** `e2e/tracer.spec.ts` — 홈 폼을 채우기 전 `openTopicForm(page)`(:41, :81, :128 앞). 단언·제목 무변경.
- [ ] **B5** `e2e/experience-tracer.spec.ts`(새) — 테스트 4개(Design Notes "e2e").
- [ ] **B5** `README.md` — :337 뒤 `cargo xtask experience-check`·`--self-test` 줄과 문단(범위 목록 위치, 규칙 요약, 새 화면 이행 방법); `### UI text catalog and locale` 절(쿠키·`/api/locale`·영어 기본·서버 문장은 영어·e2e 고정·문구 추가 절차); :964 `64 spec files and 176 tests` → `65 … 180`과 spec 목록에 `experience-tracer.spec.ts` 설명; :1023 `63` → `64`.
- [ ] **B5** `CONVENTIONS.md` — "Styling & Design Tokens" 절에 DESIGN 블록·`--ds-*` 매핑·이행 모듈은 DESIGN 컴포넌트 클래스만, DESIGN 경로를 현재 파일로(:107) 고침; 새 절 "UI Text Catalog & Locale"(카탈로그·키 규칙·로케일 격리·거절 코드 규약·정적 검사 범위 목록).
- [ ] **B5** `_bmad-output/initiative-ideapot-shared-context/deferred-work.md` — 한 항목: 남은 `"not found"` 문자열 비교 위치 목록(grep 기준), `--ds-*` 이름 재검토(엔트리 19), 헤더 chrome의 경험 바닥 미적용(엔트리 5), attention 컨트롤(엔트리 20).
- [ ] 각 배치 — Implementation Notes(한국어)에 바꾼 파일과 계획 밖 결정을 적는다.

**Acceptance Criteria:**

- Given 완료 트리, when `cargo xtask experience-check`를 돌리면, then 범위 목록의 모든 항목이 0건이고 `--self-test`는 규칙마다 심은 위반을 그 줄로 찾고 음성 fixture는 0건이며, `cargo xtask verify`의 두 새 항목이 PASS다.
- Given 영어 고정 e2e, when `experience-tracer.spec.ts`를 PG·Turso compose에서 돌리면, then 두 화면과 거절 화면이 카탈로그 영어 문장으로 보이고 모든 행동·입력이 경험 바닥을 통과하며, 거절 응답 본문 셋이 바이트까지 같고 코드가 `TopicUnavailable`이며, 로케일 전환 전후로 목록 값과 거절 본문이 같고 `html lang`만 바뀐다.
- Given 한국어 로케일, when `web` SSR 테스트가 로그인·홈·거절을 렌더하면, then `web`이 가진 문구가 한국어이고(서버가 만든 attention 문장은 영어 인자로 남음) 거절이 한국어이며, 거절·없음·잘못된 id의 HTML이 같고 사안 제목·id가 없다.
- Given 기존 스위트, when 전체 PG·Turso compose e2e와 `cargo test -p ideapot-web --features server`(a11y SSR 포함)를 돌리면, then 기존 테스트가 단언 변경 없이 통과한다(`tracer.spec.ts`의 폼 열기 줄 추가만).
- Given `git diff --name-only <baseline>`, when 확인하면, then `crates/domain`, `crates/application`, `crates/adapters`, `migrations*`, `@theme` 블록 변경이 없다.

## Implementation Notes

**B1 (wire·카탈로그·server).** `crates/wire/src/{locale,message}.rs`(새, `lib.rs` 모듈 줄), `crates/web/src/{i18n.rs,i18n/en.rs,i18n/ko.rs}`(새), `app.rs`(`use_server_cached(request_locale)` + `use_context_provider`), `crates/server/src/locale.rs`(새: `set_locale`, `html_lang`, 스트림 재작성), `auth.rs`(`cookie_secure()` 접근자, `/api/locale` 보호 예외와 테스트), `lib.rs`(라우트·layer). 계획 밖 결정: `Msg::EXAMPLES`는 테스트 전용 const이고(인자는 빈 값) 와일드카드 없는 `example_index`로 누락을 막는다. `html_lang`은 HTML 응답의 `content-length`를 항상 지우고, 압축된 본문은 건드리지 않으며, 64 KiB 안에 `<html` 여는 태그가 없으면 그대로 통과시킨다. `set_locale`은 `en`·`ko`만 쿠키를 바꾼다(그 밖 값은 쿠키 없이 303). 보수적 선택.

**B2 (토큰·컨트롤).** `style/tailwind.css` 끝에 `@design-tokens`·`@design-components` 블록(이전 세대 규칙·`@theme` 무변경), `crates/web/src/controls.rs`(`ActionControl`·`InputControl`·`FeedbackMessage`). 계획 밖 결정: ① 컨트롤과 두 enum을 `pub`(+`pub mod controls`)으로 두었다 — `#[allow(clippy::...)]`·`dead_code` 허용 없이 아직 쓰이지 않는 변형(`Danger`, `Success`, `Warning`)을 공용 API로 유지하기 위해서다. ② 포커스 이동을 위해 `ActionControl`·`InputControl`에 `onmounted` prop을 더했다(계획의 시그니처에 없음). ③ `aria-describedby`는 `join_ids`로 이어 붙인다(T3가 공백 있는 리터럴을 거부하므로).

**B3 (화면·거절 경로·attention).** 새 `login.rs`·`home.rs`·`locale_switch.rs`·`page_title.rs`·`refusal.rs`·`locale_ssr_tests.rs`, `routes.rs`(Home/TopicHome/Login/`topic_read_denied`·테스트 삭제, `topic_refused`·`topic_read_failure` 도입, `Topic`은 `topic_read_refusal`·`TopicReadProblem` 사용, `AppLayout`에 `PageTitle`), `attention.rs`(문구 카탈로그, 라벨 helper에 `Text` 인자), `topic_detail_access.rs`(세 거절의 코드·형태 동일 단언). 계획 밖 결정: ① `session_payload` 오류는 접근 재확인 뒤 접근 상실이면 거절, 아니면 원래 오류(계획대로)이고 재확인 자체가 `NotFound`/`Denied`면 거절로 본다. ② 홈은 `ServerError{message}`를 거절 문장으로, 그 밖 오류를 결과 불명으로 나눈다(메시지 비교 없음). ③ `AttentionList`의 `"unauthenticated"`/`"not found"` 비교 리터럴은 정적 검사 T3 때문에 범위 밖 상수(`UNAUTHENTICATED_MESSAGE`, `NOT_FOUND_MESSAGE`)로 올렸다(비교 자체는 계획대로 유지, deferred-work에 기록). ④ `Login`·`Home`은 `Route`가 공개 enum이라 `pub`.

**B4 (정적 검사).** `xtask/src/experience.rs`(새, `syn` 토큰 걸음 + 계획의 C1–C5·T1–T4·L1·L2), `main.rs`(디스패치·usage·verify 두 항목), `xtask/Cargo.toml`(`syn`·`proc-macro2`에 더해 `quote` — `ToTokens` 필요, Cargo.lock은 이미 있던 버전으로 갱신). 계획 밖 결정: ① 범위 항목에 이름이 없는 항목이 있으면 규칙 `SCOPE`로 보고한다(범위 목록이 낡는 것을 막음). ② 범위 항목에 `app.rs`(Both)와 카탈로그 두 파일(T4만)을 계획대로 넣었다. ③ 자체 시험은 픽스처 줄의 `// expect:RULE` 표식과 출력의 (규칙, 줄) 정확 일치로 본다. ④ 각 규칙을 실제 소스에 한 번씩 심어 보고되는지 확인한 뒤 되돌렸다.

**B5 (e2e·문서).** `e2e/support.ts`(`openLogin` 영어 쿠키, `expectPrimaryAction`·`expectContrast`·`expectMinTarget`·`expectFocusRing`·`expectExperienceFloor`·`reportDefaultViewBudget`·`openTopicForm`·`openTopicFromHome`), `playwright.config.ts`(`locale: "en-US"`, `testMatch`), `tracer.spec.ts`(폼 열기 줄 네 곳), `experience-tracer.spec.ts`(새, 테스트 4개), `README.md`, `CONVENTIONS.md`, `deferred-work.md`. 계획 밖 결정: 경험 단언은 한 번의 페이지 내 측정(`inspectInPage`)으로 모든 컨트롤을 훑고, 제외 영역은 임시 `data-experience-excluded` 표식으로 뺀다.

## Plan Change Log

- 2026-11-12 구현: `Msg::EXAMPLES`를 테스트 전용 const로, 컨트롤 모듈과 enum을 `pub`으로, `ActionControl`·`InputControl`에 `onmounted` prop을 더했다(위 B2 참고).
- 2026-11-12 구현: `xtask`에 `quote` 의존성과 `SCOPE` 규칙(없는 범위 항목 보고)을 더했다.
- 2026-11-12 구현: `AttentionList`의 비교 리터럴을 범위 밖 상수로 올렸다.
- 2026-11-12 구현(관찰로 바로잡음): 실제 Dioxus 오류 payload는 `{"message":"error running server function: not found (details: Some(…))","code":500,"data":{"ServerError":{"message":"not found","code":500,"details":{"schema_version":1,"code":"TopicUnavailable"}}}}`이다. I/O 표의 응답 본문 예시는 `data`가 `details`를 바로 담는 것으로 적었으나 `data`는 직렬화된 `ServerFnError` 전체다(최상위 `message`는 Display라 details를 포함한다). 불변식(세 거절 본문이 바이트까지 같음, 코드 `TopicUnavailable`, HTTP 500, `ServerError.message == "not found"`)은 그대로이고 e2e T3는 `data.ServerError`를 비교한다. 의도 계약 블록은 고치지 않았다.
- 2026-11-12 리뷰 반영: 정적 규칙 L3(다른 이름의 로케일, wire 포함)과 실제 진입점 통합 양성 대조를 더했고, `UiLocale::from_cookie_fields`를 공용 쿠키 읽기로 두었다. 정적 규칙 L1·L2의 `crates/web`·`crates/server` 범위는 그대로다.
- 2026-11-12 게이트 반영: Turso 재실행에서 `experience-tracer.spec.ts:89`의 `expectPrimaryAction`이 홈 토글을 "outside the viewport"·"covered by another element"로 보고했다. 토글은 S-01 시안처럼 attention과 사안 목록 뒤에 있고 두 목록이 클라이언트에서 늦게 채워져 스크롤 뒤 측정 전에 위치가 밀렸다. `expectPrimaryAction`이 스크롤과 측정을 `toPass`(10 s)로 다시 재며, 가려지거나 화면 밖이거나 반투명한 행동은 여전히 실패한다.

## Review Triage Log

- 2026-11-12 리뷰 반영(gpt-6.1-sol·terra 등), 모두 확인 뒤 반영:
  - P1 `html_lang`은 첫 `Cookie` 필드만 읽었다. `UiLocale::from_cookie_fields`(wire, 모든 필드·첫 일치 우선)를 만들어 `html_lang`과 `request_locale`이 같은 읽기를 쓴다. 분리된 `Cookie` 필드 시험(server 미들웨어, web 요청 단위 `App` 렌더) 추가.
  - P2 `<html` 탐색이 주석·`<script>`/`<style>` 원문 안의 것을 잡았다. `find_root_tag`가 주석과 원문 텍스트를 건너뛰고(청크 경계에서는 불완전으로 대기) 시험(주석이 청크에 걸침 포함) 추가.
  - P3 전체 파일 범위가 `mod`를 건너뛰었다. 비테스트 인라인 모듈로 내려가며 자체 시험에 중첩 모듈 픽스처 추가.
  - P4 e2e 단언: 테두리 없는 컨트롤은 채움 대비로 경계를 잰다(버튼은 항상 경계 검사), 요소·조상 `opacity`<1은 거절, 렌더됐지만 크기가 없는 컨트롤은 위반으로 보고, `present` 옵션으로 기대한 컨트롤이 보이는지 먼저 단언. 기존 4개 테스트 안에서 `page.setContent` 음성 대조(작은 목표·낮은 대비·불투명도 0.1·테두리 없는 보조 버튼·무너진 기대 행동·포커스 링 없음이 throw, 적합한 컨트롤은 통과) 추가.
  - P5 로케일 불변 시험이 거절·빈 목록만 비교했다. 관찰자가 직접 연 접근 가능한 사안을 만들어 목록 본문과 그 사안 읽기 본문, 거절 본문을 영어·한국어에서 비교한다. 일부 반박: 요구한 "커서를 지우지 않고 비교"는 불가능하다 — 커서는 인코딩마다 새 nonce를 쓰는 암호화 토큰이라 변하지 않은 상태의 두 읽기도 바이트가 다르다(실측: 같은 목록의 커서 문자열이 다름). 그래서 커서는 존재·비어 있지 않음만 단언하고 id·제목·버전과 나머지는 정확히 비교한다.
  - P6 (a) 임시 작업 공간에 위반을 심고 실제 진입점(`check_workspace_at`)을 통과시키는 통합 양성 대조(범위·스타일시트·허용 목록 안팎·모든 규칙). (b) L3 신설: 허용 목록 밖 `crates/{server,wire,application,domain,kernel,adapters}/src`의 비테스트 코드에서 식별자 `locale`·`ui_locale`·`lang`·`language`·`display_language`·`accept_language`와 문자열 `ip_locale`을 거절(코드 언어 이름 `language`를 쓰는 `render.rs` 두 파일만 예외). wire DTO도 포함.
  - P7 (a) 거절 SSR 시험이 실제 분기 결과(`topic_read_failure`의 NotFound·Denied, `topic_refused`)를 쓴다. (b) 로그인 오류·목록 상태·열기 결과·거절·일시 실패·홈 `main`·attention 섹션의 한국어 전체 문장 단언(서버 문장 인자만 영어 예외). (c) 이전 영어 바이트를 `git show HEAD`에서 손으로 옮긴 표로 고정. (d) `FullstackContext` 범위 안에서 `App`을 렌더해 쿠키 로케일을 확인.
  - P8 gzip 본문 통과(헤더 유지)와 64 KiB 탐색 한계 앞뒤 시험 추가.
  - P9 가드 제거 확인: 인코딩 건너뛰기, `SCOPE` 규칙, `refusal.rs`의 401·일시 실패 분기, `/api/locale`의 Origin 검사를 각각 한 번 제거해 시험이 실패함을 보고 복원했다.
  - 계획 밖 결정: 홈 목록·열기 결과·로그인 본문을 컴포넌트(`TopicsList`·`OpenOutcomeMessage`·`LoginBody`)로 뺐다(상태별 SSR 시험용). 목록 항목의 `Link`는 라우터 없는 SSR에서 못 그려 적재 상태 전체 문장은 단위로 단언하지 못한다(빈·실패·로딩 상태와 카탈로그 `TopicVersion`으로 갈음).

## Design Notes

**카탈로그(`crates/web/src/i18n.rs`, plan-only 이름).**

```rust
pub(crate) enum Msg { ProductName, PageTitleSignIn, PageTitleTopics, SignInHeading, /* … */
    TopicVersion(u64), OpenTopicRejected(String), AttentionSince(String), /* 인자 있는 문장 */ }
pub(crate) struct Text(UiLocale);                         // Copy
impl Text { pub(crate) fn get(self, msg: Msg) -> Cow<'static, str> { match self.0 { En => en::text(msg), Ko => ko::text(msg) } } }
pub(crate) fn use_locale() -> UiLocale { try_use_context::<UiLocale>().unwrap_or_default() }
pub(crate) fn use_text() -> Text;                         // rsx!: "{t.get(Msg::SignInHeading)}"
#[cfg(feature = "server")] pub(crate) fn request_locale() -> UiLocale;  // App의 use_server_cached 안에서만
```

- 키 규칙: `Msg` 변형 이름 = `<영역><요소><역할>` PascalCase, 영역은 제품 개념(`SignIn`, `Home`/`Topics`, `OpenTopic`, `TopicUnavailable`, `Refusal`, `Locale`, `Attention`, `Page`)이고 표면 코드(S-xx)·저장·전송 용어(commit, cursor, ledger, payload, reload)를 키와 값에 쓰지 않는다. 인자는 typed(숫자·서버가 준 문장·사용자 내용)이며 인자는 번역하지 않는다.
- 각 로케일 파일은 `pub(super) fn text(msg: Msg) -> Cow<'static, str>`의 와일드카드 없는 `match`다: 키를 더하고 한국어를 빼면 컴파일이 깨진다(누락 키 런타임 경로 없음). 모르는 로케일은 `UiLocale::parse`에서 영어로 닫힌다. 카탈로그는 원문 fallback이 없다.
- 컴포넌트는 `use_text()`로 얻은 `Text`로 문장을 고른다(context: 로케일은 요청 단위 값이고 모든 화면에 같으며 이벤트 핸들러·async로 Copy 전달). 접근성 이름(`aria-label`, 레이블 텍스트, 버튼 텍스트)과 페이지 제목도 같은 `Text`에서 온다.
- 완전성 검증: `Msg::EXAMPLES: &[Msg]`(인자 변형은 예시 값)와 와일드카드 없는 `fn example_index(&Msg) -> usize` witness로 예시 누락을 컴파일 오류로 만들고, 테스트가 (a) 모든 예시의 한국어 값에 한글이 있고 영어 값과 다르며(예외 목록 `ProductName`, `LocaleSwitchAction` — 대상 언어 이름), (b) 영어 값에 한글이 없고, (c) 어떤 값에도 `S-0[1-9]|S-1[0-2]`가 없음을 확인한다. SSR 테스트가 한국어 렌더에 영어 카탈로그 값(예외 제외, 3자 이상)이 하나도 없음을 확인해 하드코딩된 영어를 잡는다.

카탈로그 표(영어는 기존 리터럴과 바이트 동일, `*`는 새 문구):

| 키 | English | 한국어 |
|---|---|---|
| ProductName | IdeaPot | IdeaPot |
| PageTitleSignIn* / PageTitleTopics* | Sign in · IdeaPot / Topics · IdeaPot | 로그인 · IdeaPot / 사안 · IdeaPot |
| SignInHeading / SignInInvalid | Sign in to IdeaPot / Invalid account handle or password. Please try again. | IdeaPot에 로그인 / 계정 핸들 또는 비밀번호가 올바르지 않습니다. 다시 시도하세요. |
| AccountHandleLabel / PasswordLabel / SignInAction | Account handle / Password / Sign in | 계정 핸들 / 비밀번호 / 로그인 |
| HomeHeading / HomeSignInLink | Topics / Sign in | 사안 / 로그인 |
| OpenTopicAction* / OpenTopicDescription* | Open a topic / Opens a new topic in this workspace. The form opens below. | 새 사안 열기 / 이 작업 공간에 새 사안을 엽니다. 양식은 아래에 열립니다. |
| TopicTitleLabel / TopicPurposeLabel / OpenTopicSubmit | Title / Purpose / Open topic | 제목 / 목적 / 사안 열기 |
| OpenTopicClose* / OpenTopicWorking* | Close the form / Opening the topic… | 양식 닫기 / 사안을 여는 중… |
| OpenTopicUnknown* | We could not confirm whether the topic was opened. Open topic again sends the same request, so it is not opened twice. | 사안이 열렸는지 확인하지 못했습니다. 다시 사안 열기를 누르면 같은 요청을 보내므로 두 번 열리지 않습니다. |
| OpenTopicRejected(r)* | The topic was not opened: {r} | 사안을 열지 못했습니다: {r} |
| YourTopicsHeading / TopicsEmpty | Your topics / No topics yet. Open one to get started. | 내 사안 / 아직 사안이 없습니다. 사안을 열어 시작하세요. |
| TopicsLoadFailed / TopicsLoading / TopicVersion(n) | Topics could not be loaded. / Loading topics… / Version {n} | 사안 목록을 불러오지 못했습니다. / 사안 목록을 불러오는 중… / 버전 {n} |
| TopicUnavailableHeading / TopicUnavailableBody / TopicAccessHint | Topic unavailable / This topic could not be loaded. / If you believe you should have access, ask a workspace admin. | 사안을 열 수 없음 / 이 사안을 불러올 수 없습니다. / 접근할 수 있어야 한다고 생각하면 작업 공간 관리자에게 문의하세요. |
| TopicRefreshRetry / RefusalGeneric* | Retry topic refresh / This request was refused. | 사안 다시 불러오기 / 요청이 거절되었습니다. |
| LocaleCurrent* / LocaleSwitchAction* | Display language: English / 한국어로 보기 | 화면 언어: 한국어 / View in English |
| Attention…(약 35개) | attention.rs :166–229·:299·:453–517·:533–560의 현재 영어 그대로 | 각 한국어(예: Needs your attention → 내게 필요한 행동, Mark as read → 읽음으로 표시, Reason: {r} → 이유: {r}) |

**로케일.** 쿠키 `ip_locale`(값 `en`|`ko`, `Path=/; HttpOnly; SameSite=Lax; Max-Age=31536000`, `cookie_secure`면 `Secure`). 클라이언트 스크립트는 쿠키를 읽지 않는다: 서버가 SSR 때 `request_locale()`로 읽은 값을 `use_server_cached`가 hydration 데이터로 넘겨 SSR과 클라이언트가 같은 로케일을 쓴다. 바꾸기는 `POST /api/locale` 폼 제출(스크립트 없이 동작, Origin 검사로 CSRF 방어, 303 뒤 전체 재요청)이라 세션 중 로케일이 바뀌는 클라이언트 상태가 없다. `<html lang>`은 `IndexHtml`이 정적이므로 server의 `html_lang` 미들웨어가 쿠키로 응답의 첫 `<html` 태그에 쓴다. 선택 컨트롤은 두 화면 `main`의 끝(엔트리 5가 셸로 옮김)이고 버튼 하나다(로케일 둘). 로케일 격리 증거: (1) 정적 L1 — `UiLocale`·`LOCALE_COOKIE`·`LOCALE_PATH`·`request_locale` 토큰은 `crates/web/src/{i18n.rs,i18n/*,app.rs,locale_switch.rs,locale_ssr_tests.rs}`와 `crates/server/src/{locale.rs,auth.rs,lib.rs}`에만 나온다, L2 — 그 web 파일들에 `#[server]`가 없다; (2) e2e T4가 같은 사용자의 목록 응답 값·거절 응답 본문이 두 로케일에서 같음을 본다; (3) server 테스트가 `set_locale`이 세션 쿠키를 건드리지 않음을 본다.

**거절 경로.** 기존 envelope = Dioxus 오류 payload `{message, code, data}`. 서버(`refused`):

```rust
ServerFnError::ServerError { message: message.into(), code: 500, details: Some(ideapot_wire::refusal_details(code)) }
```

`message`·상태는 지금 값 그대로라 다른 소비자(server 테스트의 `to_string()` 비교, 다른 화면)는 영향이 없고, 거절 분기 모두 같은 `data`라 없는 사안과 접근 불가가 구별되지 않는다(`message`는 이미 `"not found"`로 같음; principal 누락만 `"unauthenticated"`이고 존재 신호가 아니다). 코드 어휘는 `wire`(아키텍처 'UI 문구·로케일': 버전 있는 메시지 코드), mapping은 delivery(server 함수) 한 곳이며 application은 바뀌지 않는다. `web`: `topic_read_refusal`은 `details`를 `refusal_code`로만 읽고(`message` 미사용), 401 상태는 기존 동작대로 거절로 본다. `Refusal::TopicUnavailable` → (`TopicUnavailableHeading`, `TopicUnavailableBody`, `TopicAccessHint`), `Unrecognized` → (`TopicUnavailableHeading`, `RefusalGeneric`). 같은 모양의 다른 경로는 각자의 엔트리가 `MessageCodeWire`에 변형을 더하고 `refused`를 쓴다. `ErrorEnvelopeWire`(axum 핸들러용)는 그대로다.

**토큰·클래스(style/tailwind.css).** DESIGN 토큰은 `@theme`이 아니라 `@layer base`의 `:root` custom property로 둔다: 이전 세대 `@theme`과 같은 이름(`--color-surface-raised`, `--color-focus-ring`, `--spacing-5/6`)의 값이 달라, 같은 이름을 쓰면 이전 세대 화면 약 100곳이 바뀐다. 매핑(기계적): `{colors.X}` → `--ds-color-X`, `{spacing.X}` → `--ds-space-X`(`breakpoint-compact` 포함, 미디어 쿼리에는 같은 값의 리터럴), `{rounded.X}` → `--ds-radius-X`, `{typography.R.fontFamily|fontSize|fontWeight|lineHeight}` → `--ds-type-R-family|size|weight|line-height`; 값은 DESIGN.md frontmatter 문자열 그대로. 컴포넌트 클래스(DESIGN 블록 안에서만 정의, 모두 `var(--ds-*)`만 참조): 타이포 `type-heading|body|label|meta`; 배치 `screen`(배경 surface, 글자 ink-primary, body 타이포, 패딩 space-5), `screen-column`(최대 reading-max, 세로 간격 space-5), `stack`, `stack-tight`, `section`(surface-raised, 1px border, radius-md, 패딩 space-4), `item-list`, `item`; 링크 `topic-link`·`link-control`(블록, 최소 control-min, primary 색, 밑줄); `action-control`과 `--secondary|--danger|--blocked`, `action-row`, `action-reason`; `input-control`, `input-control__label|field|hint|error`; `feedback-message`와 `--success|--error|--warning|--info`, `feedback-message__symbol`; `locale-switch`. 포커스: 대화형 클래스의 `:focus-visible`은 `outline: var(--ds-space-focus-width) solid var(--ds-color-focus-ring); outline-offset: var(--ds-space-1)`. `disabled`·`aria-disabled`·진행 중 상태는 투명도를 낮추지 않는다. `[hidden]`은 Tailwind preflight의 `display:none !important`가 이긴다(컴포넌트 클래스가 `display`를 정해도 숨김 유지).

**공용 컨트롤(`crates/web/src/controls.rs`).**

```rust
#[component] pub(crate) fn ActionControl(id: String, label: String, kind: ActionKind /* Primary|Secondary|Danger */,
    #[props(default)] submit: bool, #[props(default)] busy_label: Option<String>, #[props(default)] busy: bool,
    #[props(default)] blocked_reason: Option<String>, #[props(default)] described_by: Option<String>,
    #[props(default)] expanded: Option<bool>, #[props(default)] controls: Option<String>, #[props(default)] lang: Option<&'static str>,
    #[props(default)] onclick: Option<EventHandler<MouseEvent>>) -> Element;
#[component] pub(crate) fn InputControl(id: String, label: String, #[props(default)] multiline: bool, #[props(default)] value: Option<String>,
    #[props(default)] name: Option<&'static str>, #[props(default)] input_type: Option<&'static str>, #[props(default)] autocomplete: Option<&'static str>,
    #[props(default)] required: bool, #[props(default)] disabled: bool, #[props(default)] hint: Option<String>, #[props(default)] error: Option<String>,
    #[props(default)] oninput: Option<EventHandler<FormEvent>>) -> Element;
#[component] pub(crate) fn FeedbackMessage(id: String, tone: Tone /* Success|Info|Warning|Error */, text: String) -> Element;
```

- action-control: 버튼 텍스트 = `label`(진행 중이면 `busy_label`), 진행 중은 `disabled`+`aria-busy="true"`로 중복 실행 방지, 차단은 `aria-disabled="true"`(포커스 가능, 클릭 무시)와 인접 `p.action-reason#{id}-reason`을 `aria-describedby`로 연결(비활성 스타일만 쓰지 않음), `expanded`/`controls`는 주문형 토글용. 루트 `data-component="action-control"`.
- input-control: `label[for]` + `input|textarea#{id}`, 힌트 `#{id}-hint`·오류 `#{id}-error`를 `aria-describedby`로 잇고 오류면 `aria-invalid="true"`, 자리표시자 미사용, 최소 높이 control-min, `value`가 있으면 제어형, 없으면 `name`으로 기본 폼 제출. 루트 `data-component="input-control"`.
- feedback-message: Success·Info → `role="status"`, Warning·Error → `role="alert"`, 텍스트 앞에 `aria-hidden` 기호(✓·i·!·✕ 계열, 글자 아님)와 톤 색은 기호에만, 본문은 ink-primary. 루트 `data-component="feedback-message"`(12.2 `feedbackMessage` locator와 맞음).
- 접근성 바닥: 키보드만으로 조작, 보이는 포커스, 의미 있는 레이블, 색만으로 상태 구분 금지, 44×44. 포커스 순서 = DOM 순서(양수 `tabindex` 금지).

**S-01 구성(`home.rs`).** 시안 s01 프레임 1(:126–139)의 본문 순서를 지금 있는 것만으로: `main.screen`(기존 `data-hydrated`·`data-reflected-cursor` 유지) → h1 `Topics`(`tabindex=-1` 유지) → `Sign in` 링크(`link-control`, 엔트리 5가 제거) → `AttentionList`(내게 필요한 행동; 문구만 카탈로그) → `section` `Your topics`(항목: h3 안 `topic-link` 제목 링크 + meta `Version {n}`; 목적·내 상태 줄은 지금 DTO에 없어 넣지 않음) → `action-row`: 주요 행동 `Open a topic`(Primary, `aria-expanded`, `aria-controls="open-topic-form"`, 설명 `OpenTopicDescription`을 `aria-describedby`) → `div#open-topic-form`(`hidden: !open`; 제목·목적 `InputControl`(id `topic-title`·`topic-purpose` 유지), `Open topic`(Primary, 진행 중 라벨), `Close the form`(Secondary), 결과 feedback-message) → `LocaleSwitch`. 열면 제목 입력에 포커스, 닫으면 토글 버튼에 포커스, 입력 보존(EXPERIENCE :208). 성공하면 지금처럼 입력을 비우고 폼은 열린 채 둔다(닫고 새 항목으로 이동은 엔트리 8). context-header·작업 모드·공간 이름·관련 구성원 수는 없다(엔트리 5·10, 지금 데이터 없음).

**정적 검사(`xtask/src/experience.rs`, `cargo xtask experience-check`).** xtask로 하는 이유: 검사 대상이 Rust 소스이고 `syn`/`proc-macro2` 토큰으로 `rsx!` 안의 리터럴 위치·속성 이름·`#[cfg(test)]` 항목을 정확히 가를 수 있으며(Node는 Rust 문자열·raw string·중첩 매크로 lexer를 새로 써야 함), `scan_raw_hex_colors`·PC 선례와 DESIGN.md·스타일시트 파싱이 같은 곳에 있고, 엔트리 12의 게이트가 xtask와 e2e를 묶는다(12.2가 TS spec 검사를 Node로 둔 것과 같은 원칙: 검사 대상 언어의 도구).

- 범위: `const SCOPE: &[ScopeEntry]`(path, `items: Option<&[&str]>` = 그 파일의 최상위 항목 이름만, `checks: Text|Classes|Both`). 시작 값: `controls.rs`·`login.rs`·`home.rs`·`locale_switch.rs`·`page_title.rs`·`refusal.rs`·`app.rs`(Both), `attention.rs` 항목 `AttentionList, AttentionSection, AttentionItem, category_label, importance_label, delivery_label, settings_line, summary_line, premise_line, conditions_line, announce`(Text). 카탈로그 `i18n/en.rs`·`i18n/ko.rs`는 T4만. 다음 표면 엔트리는 자기 모듈을 더하고 엔트리 19가 범위를 제품 화면 전체로 뒤집는다(Design Notes "이행"). `#[cfg(test)]` 항목·주석·doc 속성은 건너뛴다.
- C1 이행 항목의 `class:` 값 식(다음 최상위 `,`까지)의 모든 문자열 리터럴을 공백으로 나눈 토큰이 DESIGN 컴포넌트 블록의 클래스 선택자 집합에 있다. C2 `class` 리터럴에 `{`(동적 클래스) 금지. C3 DESIGN 블록의 `var(--ds-…)`가 토큰 블록에 선언돼 있다. C4 선언된 `--ds-*` 값이 DESIGN.md frontmatter(`colors`·`spacing`·`rounded`·`typography`, 들여쓰기 줄 파서)의 해당 경로 값과 같다(hex 대소문자 무시). C5 frontmatter의 모든 토큰이 선언돼 있다.
- T1 `rsx!` 자식 위치(바로 앞이 `이름:`이 아닌) 문자열 리터럴에서 `{…}`를 지운 뒤 `char::is_alphabetic` 문자가 있으면 위반(`"{t.get(..)}"`·기호·숫자는 통과). T2 `이름: "리터럴"`: 엄격 이름(`aria-label`, `aria-description`, `aria-roledescription`, `aria-valuetext`, `aria-placeholder`, `title`, `placeholder`, `alt`, prop `label`·`text`·`reason`·`hint`·`error`·`heading`·`description`·`busy_label`·`blocked_reason`)은 글자가 있으면 위반, 비문구 이름(`class`(C규칙), `id`, `key`, `r#for`, `r#type`, `name`, `autocomplete`, `method`, `action`, `role`, `href`, `rel`, `lang`, `tabindex`, `inputmode`, `aria-labelledby|describedby|controls|current|live|hidden|expanded|invalid|busy|disabled|modal|atomic`, `data-*`, `to`)은 통과, 그 밖 이름은 식별자 모양(`^[a-z0-9_./:#?=&{}()-]*$`)이 아니면 위반. T3 `rsx!` 밖(다른 매크로 인자·`const`·식 포함) 리터럴: 글자가 있고 식별자 모양이 아니면 위반. T4 범위 파일과 카탈로그 값에 `\bS-(0[1-9]|1[0-2])\b`.
- L1·L2 위 "로케일" 참조.
- 출력 `path:line RULE <리터럴 앞 60자>`, 합계 `N violations in M scoped items`, 위반이 있으면 exit 1. `--self-test`: 코드 안 fixture 문자열(규칙마다 양성 한 줄 + 음성 fixture: 주석, `#[cfg(test)]` 모듈, `"{id}-error"`, `"{t.get(Msg::X)}"`, DESIGN 클래스, `data-*`)로 기대 (규칙, 줄) 목록과 정확히 일치를 확인. verify의 PC 항목이 같은 함수를 부른다. gate registry(`xtask/src/gates`)에는 등록하지 않는다(그 registry의 epic 번호 체계가 이 epic과 다름).

**경험 단언 helper(`e2e/support.ts`, plan-only export).**

```ts
export async function expectPrimaryAction(action: Locator): Promise<void>;     // 보임·활성(또는 aria-disabled+describedby)·닫힌 <details> 밖·scrollIntoViewIfNeeded 뒤 viewport 안·중심점 elementFromPoint가 자신/자손·opacity 사슬 1·visibility visible
export async function expectContrast(element: Locator, kind: "text" | "boundary"): Promise<void>; // 계산 스타일 + 조상 배경 합성(알파 블렌드), background-image 만나면 실패(측정 불가), WCAG 상대휘도; text 4.5(큰 텍스트 24px 이상 또는 18.66px·700 이상은 3), boundary 3(border 또는 outline 색 대 인접 배경)
export async function expectMinTarget(control: Locator): Promise<void>;        // boundingBox 가로·세로 ≥ 44
export async function expectFocusRing(control: Locator): Promise<void>;        // Shift 키 입력 뒤 focus(), :focus-visible 일치, outline-style≠none, outline-width ≥ 3px, outline 색 대 배경 ≥ 3
export async function expectExperienceFloor(scope: Locator, options?: { exclude?: Locator[] }): Promise<void>; // 보이는 button·a[href]·input(hidden 제외)·select·textarea·summary마다 min target·focus ring·텍스트 대비(+ secondary·input은 boundary), 보이는 h1–h3·p·label·li 직접 텍스트 대비
export async function reportDefaultViewBudget(page: Page, testInfo: TestInfo, screen: string, primary: Locator): Promise<void>; // 1440×900로 바꿔 측정: scrollHeight, main 안 보이는 입력 수·버튼 수, main 첫 tabbable부터 primary까지 탭 정지; JSON 첨부 + `[budget] …` 한 줄, D74 범위와 비교 표시, 실패 없음
export async function openTopicForm(page: Page): Promise<void>;                 // 'Open a topic'이 aria-expanded=false면 클릭, 'Title' 입력 포커스 확인
export async function openTopicFromHome(page: Page, title: string, purpose: string): Promise<string>; // openTopicForm → 채우기 → open_topic 응답 대기 등록 후 클릭 → ok·json.topic_id 반환
```

단언 범위는 두 화면·거절 화면의 `main`이다. 앱 헤더(테마 전환·팔레트, 엔트리 5)와 attention-list 하위의 컨트롤(엔트리 20)은 `exclude`로 뺀다(헤더는 `main` 밖, attention은 `getByRole("region", { name: "Needs your attention" })`).

**e2e(`experience-tracer.spec.ts`, 테스트 4개, tracer 계정).**
1. `the sign-in screen meets the experience floor` — `openLogin`, `html[lang=en]`, 제목 `Sign in · IdeaPot`, h1, `expectPrimaryAction(Sign in)`, `expectExperienceFloor(main)`, `reportDefaultViewBudget`; 틀린 비밀번호 제출 뒤 alert(feedback-message) 보임과 바닥 재확인.
2. `the home shows topics and opens the topic form on demand` — `signIn` owner, 제목 `Topics · IdeaPot`, `Title` 입력이 보이지 않음, `expectPrimaryAction(Open a topic)`, 바닥(attention 제외), 예산 보고, `openTopicForm` → 제목 입력 포커스·바닥 재확인, `Close the form` → 토글 포커스·입력 값 보존, `openTopicFromHome`으로 연 사안 링크가 목록에 보임.
3. `inaccessible, missing and malformed topics get the same coded refusal` — owner가 연 사안을 observer가 `openTopic(page, id, null)`; 각 이동 전에 `load_topic_ai_reflected` 응답 대기를 등록하고 status 500·JSON이 I/O 표의 값과 정확히 같음; 무작위 UUID와 `not-a-topic`도 같은 JSON; 세 화면의 `body` innerText·ariaSnapshot·`page.title()`(`IdeaPot`) 동일, 사안 제목·id 없음, `Retry topic refresh` 없음, 바닥(main).
4. `switching the language changes only the language` — observer가 홈에서 `list_topics_reflected` 응답의 값(`cursor` 제외)과 owner 사안 거절 JSON을 기록 → `LocaleSwitchAction` 버튼(이름 `한국어로 보기`) → `html[lang=ko]`, 같은 두 응답 값 일치 → 버튼 `View in English` → `html[lang=en]`. 한국어 문구는 단언하지 않는다(영어 고정 원칙; 한국어 문장 검증은 SSR 테스트).
수치: 65 spec files, `existing` 64, backend stack당 180 tests(12.2 뒤 64/63/176에서 +1/+1/+4).

**테스트(`web` SSR·단위).** `locale_ssr_tests.rs`: `login_renders_catalog_english` / `login_renders_korean`(한국어 레이블·버튼·제목, 영어 카탈로그 값 없음), `home_renders_catalog_english`(a11y 단언 문자열 포함) / `home_renders_korean`(attention 래퍼 한국어, 서버 문장 인자는 그대로), `open_topic_form_is_hidden_until_opened`(`hidden`·`aria-expanded`·`aria-controls`), `refusal_renders_korean_and_identical_for_denied_missing_malformed`(세 `ServerFnError`를 `refused`로 만들어 `topic_read_refusal` → 렌더, HTML 동일·제목 없음), `unknown_refusal_code_renders_generic`, `page_title_by_route_and_locale`. 카탈로그 테스트(i18n.rs), 컨트롤 테스트(controls.rs), 거절 매핑 테스트(refusal.rs), wire·server 단위 테스트, `topic_detail_access` 확장. conformance는 필요 없다: domain·ledger·영속·application을 바꾸지 않는다.

**이행 전략(나머지 화면).** 이행되지 않은 화면은 지금 영어 리터럴·이전 세대 클래스·문자열 비교를 그대로 두고 그 표면의 엔트리(6, 15, 7, 9, 11, 16, 20, 17, 18)가 자기 모듈을 `SCOPE`에 더하는 순간 C·T 규칙의 대상이 된다. 그래서 검사는 범위 밖 파일 때문에 붉어지지 않고, 이행한 모듈은 되돌아갈 수 없다. 범위의 단위는 파일 또는 최상위 항목이며(공용 파일 `attention.rs`처럼), 엔트리 19가 모든 표면 뒤 범위를 "`crates/web/src` 전체 − 보존하는 이전 세대 모듈 이름 목록"으로 뒤집는다. 다른 경로의 `"not found"` 비교는 그 표면 엔트리가 `MessageCodeWire`에 변형을 더해 같은 방식으로 바꾸거나, 서버 문장 전체의 코드 전달(epic-locale-completion)이 맡는다. e2e는 영어 값이 같아 이행 때마다 고칠 필요가 없다.

**규모.** 위험이 높고 파일이 많아 `oversized`다. 한 계획으로 두는 이유: 같은 계약(카탈로그·로케일·코드·토큰·컨트롤·단언)을 처음 끝까지 잇는 tracer이고 나누면 각 조각이 증명하지 못한다. 대신 배치로 나눈다: B1 로케일·카탈로그·wire·server(문구 이행 없음, 기존 테스트 통과) → B2 토큰·컨트롤 → B3 화면·거절 경로·attention 문구 → B4 정적 검사 → B5 e2e·문서.

## Verification

메인 검증자가 배치 끝마다 실행한다. cargo 명령은 `local://impl-rules.md`의 BUILD-TARGET POLICY를 따른다.

**Commands:**
- B1–B4 뒤 각각: `cargo check --workspace --all-targets --features ideapot-adapters/pg,ideapot-adapters/turso` — 성공.
- B1: `cargo test -p ideapot-wire`, `cargo test -p ideapot-server --lib`(locale·auth), `cargo test -p ideapot-web --features server` — 통과.
- B2–B3: `cargo test -p ideapot-web --features server`(a11y SSR·attention 영어 단언 무변경 포함), `cargo test -p ideapot-server --test topic_detail_access` — 통과.
- B4: `cargo xtask experience-check --self-test` — exit 0; `cargo xtask experience-check` — exit 0, 0 violations; `cargo xtask verify` — 새 두 항목 포함 FAIL 0.
- 마무리: `cargo fmt --all` 뒤 `cargo fmt --check`; `cargo clippy --workspace --all-targets --features ideapot-adapters/pg,ideapot-adapters/turso -- -D warnings`; `cargo clippy -p ideapot-web --features web --target wasm32-unknown-unknown -- -D warnings` — 경고 0.
- B5: `npm --prefix e2e run check:helpers` — 0 violations(65 files); `--list`(12.2 Verification의 명령) — `Total: 180 tests in 65 files`; PG compose e2e(README 12.2 뒤 줄) 다음 Turso compose e2e — 각각 180 passed, `[budget]` 줄 출력.

**Manual checks:**
- 이미지로 빌드한 앱에서 `/login`·`/` 한국어·영어 화면과 A-V1 값의 실제 렌더(12.1 D76의 "적용 뒤 다시 보기" 입력; 값 변경은 엔트리 5).
- dx가 만든 `index.html`의 `<html` 태그 모양(`lang` 유무)을 이미지 안 `/app/dist/public/index.html`에서 확인하고 미들웨어 테스트 fixture를 그 모양에 맞춘다 [INFERENCE: 지금 `lang` 없음].

## USER-DECISION DEFAULTS

1. 카탈로그는 Rust 코드(`Msg` enum + 로케일별 와일드카드 없는 `match`)로 두어 한국어 누락을 컴파일 오류로 만든다. Fluent·TOML 같은 데이터 파일은 쓰지 않는다.
2. 로케일은 쿠키 `ip_locale`(HttpOnly, SameSite=Lax, 1년, HTTPS면 Secure) 하나로 정하고 `POST /api/locale` 폼으로 바꾼다. `Accept-Language`는 보지 않으며 기본과 모르는 값은 영어다.
3. 선택 컨트롤은 로그인·홈 `main` 끝의 "다른 로케일로 보기" 버튼 하나다(버튼 이름은 대상 언어로, `lang` 속성). 셸 배치는 엔트리 5.
4. `<html lang>`은 server 미들웨어가 HTML 응답의 첫 `<html` 태그에 쓴다(Dioxus의 index가 정적이라서).
5. 거절 코드는 `wire`의 `MessageCodeWire::TopicUnavailable` 하나와 `RefusalWire`이며 기존 오류 payload의 `data`에 싣는다. `message`와 HTTP 500은 그대로 둔다.
6. 코드화하는 경로는 사안 화면 읽기(`load_topic_ai_reflected`) 하나다. 다른 `"not found"` 비교는 그대로 두고 deferred-work에 목록을 남긴다.
7. 401 상태는 코드가 없어도 지금처럼 같은 거절 화면이다. 코드 없는 `"not found"`는 이 경로에서 더 이상 거절이 아니다(서버가 항상 코드를 붙인다).
8. DESIGN 토큰은 `@theme`이 아니라 `--ds-*` custom property로 둔다(이전 세대 이름과 값 충돌 회피). 이름 재검토는 엔트리 19.
9. 이행된 모듈은 DESIGN 블록의 컴포넌트 클래스만 쓰고 Tailwind 유틸리티를 쓰지 않는다. 정의되지 않은 토큰 클래스 검사는 이 집합 대조다.
10. 정적 검사는 `cargo xtask experience-check`(syn 기반)이고 범위 목록은 xtask 안 상수다. `cargo xtask verify`가 실행과 심은 위반 PC를 돌리며 gate registry에는 넣지 않는다.
11. 홈의 사안 열기 폼은 `hidden`으로 DOM에 두는 주문형이다. 성공 뒤 폼은 열린 채 입력만 비운다(닫고 새 항목으로 이동은 엔트리 8).
12. 경험 단언 범위는 두 화면과 거절 화면의 `main`이다. 앱 헤더의 테마 전환·팔레트(엔트리 5)와 attention-list 안의 컨트롤(엔트리 20)은 이번 단언에서 뺀다.
13. attention-list의 `web` 문구(목록·항목 래퍼와 라벨 helper)는 verify의 한국어 SSR 요구 때문에 이번에 카탈로그로 옮긴다. 그 클래스·컨트롤·구조는 엔트리 20.
14. 기존 문구의 영어 값은 바이트 그대로 옮긴다(홈 h1 `Topics`, 홈의 `Sign in` 링크, `Topic unavailable` 등 유지). 새 문구만 새로 쓴다.
15. 페이지 제목은 `AppLayout`에서 경로로 정한다: 로그인 `Sign in · IdeaPot`, 홈 `Topics · IdeaPot`, 그 밖(거절 화면 포함) `IdeaPot`. 데이터에 따라 바뀌는 제목은 엔트리 5.
16. 서버가 만든 문장(`open_topic` 거절 이유, attention 항목 문장·링크 라벨·전제 상태)은 카탈로그 틀의 인자로 영어 그대로 보인다(D71).
17. e2e는 새 spec 하나(테스트 4개)로 65 files / 180 tests가 된다. 로케일 불변 테스트는 한국어 화면을 거치지만 문구는 단언하지 않는다.
18. 기본 보기 예산은 1440×900에서 재고 테스트 첨부와 `[budget]` 콘솔 줄로만 보고한다(공유 e2e DB의 사안 수 때문에 홈 길이·탭 정지는 실행마다 다를 수 있다).
19. 작업은 B1–B5 다섯 배치로 나누고 배치마다 검증 명령을 통과한 뒤 넘어간다.

## Auto Run Result

- status: built. 기준 revision `fe73058`.
- 게이트(`/tmp/ideapot-32-gates.sh`): fmt, clippy(기본·s3·extract), workspace test 3062, local/s3 blob, extraction, pg_ignored, conformance(3 backend), `xtask verify`(experience-check와 양성 대조 포함), wasm build·clippy, license 모두 통과.
- e2e: 전체 실행 두 번씩(PG·Turso) 매번 실패 1건과 그 때문에 실행되지 않은 `sharing-defaults` 1건. PG `invariant-impact.spec.ts:25`(goto 15 s 시간 초과)와 `artifact-attention.spec.ts:74`(context changed 경쟁), Turso `stale.spec.ts:18`은 알려진 부하 flake로 다른 실행에서 통과했고, Turso `experience-tracer.spec.ts:89`는 위 Plan Change Log의 측정 경쟁으로 helper를 고쳤다. 고친 뒤 새 스택 표적 실행(네 spec 15 tests + `sharing-defaults.spec --no-deps` 1 test)이 PG·Turso 모두 통과했다. 그 밖의 테스트는 전체 실행에서 두 스택 모두 통과했다(180 tests / 65 files per stack).
- 기본 보기 예산(보고만): sign-in 길이 900px, 입력 2(예산 1 초과, 보고만), 행동 2, 탭 정지 3. home 길이 900px, 입력 0, 행동 2, 탭 정지 2.
- 리뷰: thorough lens(gpt-6.1-sol·terra, 구현자 sonnet-5.5와 다름). 위 Review Triage Log.
