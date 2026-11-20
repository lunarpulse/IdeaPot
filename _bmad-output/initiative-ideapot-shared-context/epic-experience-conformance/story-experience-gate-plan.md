---
title: '경험 게이트: 전 표면 경험 단언, 예산 보고, 사안 화면 a11y 게이트, CI compose e2e job'
type: 'feature'
ticket: '12'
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
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/DESIGN.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-experience-conformance/story-experience-tracer-plan.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-experience-conformance/story-e2e-helpers-plan.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-experience-conformance/story-view-mode-plan.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/deferred-work.md'
warnings: ['oversized']
deferred: []
---

표기: **"확인(HEAD)"**는 커밋 `0ad5cc2`를 `git show HEAD:`·`git grep`으로 재확인한 이름·줄이다. 선행 12.16·12.20·12.17·12.18·12.10·12.19는 모두 커밋되었다. **"plan-only"**는 이제 이 엔트리가 새로 만드는 이름만 뜻한다. 줄은 길잡이이고 **이름으로 찾는다**. 아래 동결 `<intent-contract>`와 USER-DECISION DEFAULTS 1–14·STOP S1–S5는 변경하지 않는다. 동결 계약의 과거 수치(247/80)·작업 환경에 대한 사실 보정은 Code Map·Design Notes·Verification의 HEAD 보정을 따른다(설계 변경 아님).

<intent-contract>

## Intent

**Problem:** 경험 계약(E9)의 차단 기준은 표면 엔트리마다 따로 흩어져 있다. 확인(HEAD)에서 `expectExperienceFloor`는 12개 스펙이 각자 범위(`main`·영역 루트)와 `exclude`(attention·이해·결정 패널·개요 꼬리)를 골라 부르고, 셸·머리·nav·좁은 폭·펼친 상태를 함께 재는 단언은 없으며, 화면 밖·가려진 컨트롤은 바닥이 잡지 못한다. 기본 보기 예산은 8개 화면에서 스펙 데이터로만 재고(EXPERIENCE의 측정 조건 "데모 시드·전체작업·패널 닫힘"이 아님) 탭 정지를 키보드가 아니라 DOM 순서로 세며, 한 실행의 보고가 콘솔 줄로 흩어진다. `xtask` a11y 게이트(`run_a11y_shell_keyflow`)는 셸·홈만 렌더하고 사안 화면은 로딩 상태 경로 하나뿐이다. `e2e/check-helpers.mjs`는 줄 단위라 여러 줄·연결 문자열 우회를 놓치고 compose·CI 어디에서도 돌지 않으며, `.github/workflows/ci.yml`에는 compose e2e job이 없다(deferred-work :85).

**Approach:** 기존 단언과 정적 검사를 바꾸지 않고 "하나의 게이트"로 묶는다: (1) 정적·구조 쪽은 `cargo xtask verify`의 경험 항목(12.19가 전체 제품 모듈로 넓힌 `experience-check`)과, 사안 화면을 더한 a11y 게이트(SSR 구조 검사 + 포커스 규칙의 파생 대조), (2) 브라우저 쪽은 새 `e2e/experience-gate.spec.ts`가 모든 표면을 `body` 전체·제외 없음·기본과 펼친 상태·1440과 390 폭으로 재는 차단 바닥(화면 밖·가려짐을 잡는 하위 검사 추가)과 표면별 주요 행동, (3) 기본 보기 예산은 EXPERIENCE 조건(데모 시드 사안, 1440×900, 전체작업, 패널 닫힘, 건너뛰기 링크부터 키보드로 센 탭 정지)으로 재고 모든 스펙의 측정과 함께 Playwright reporter가 한 보고(`e2e/test-results/experience-report.{json,md}`)로 내며 실패시키지 않고, (4) `check-helpers`를 여러 줄·따옴표·연결 문자열에 강하게 만들어 compose Playwright 명령 앞에서 돌리고, (5) CI에 PG·Turso compose e2e job을 `/tmp/ideapot-32-gates.sh`의 `e2e_pg`·`e2e_turso`와 같은 명령을 부르는 스크립트(`e2e/compose-e2e.sh`)로 더한다.

## Boundaries & Constraints

**Always:**

- **차단 기준(E9, 티켓)** — 주요 행동의 가시성, DESIGN 대비 목표(텍스트 4.5:1·큰 텍스트 3:1·경계와 포커스 3:1), `{spacing.control-min}`(44px), 정의되지 않은 토큰 클래스 0, `web`의 카탈로그 밖 문구 0 — 은 실패다. 이 다섯 밖의 새 기준을 차단으로 더하지 않는다: 같은 이름의 행동(12.21 (d))·예산은 보고만.
- **기존 단언은 약해지지 않는다.** 바닥 helper는 더 많이 잡게만 바뀐다(새 하위 검사 F5). 스펙의 `exclude`는 지우기만 한다(측정 범위가 넓어짐). 시간 대기(`waitForTimeout`) 없음 — 정해진 상한의 `expect`/`toPass`/키보드 걸음 상한만. e2e는 영어 고정(`openLogin`·`locale: "en-US"` 그대로).
- **예산은 보고만(epic Decision :66·:73, D74).** 측정 조건은 EXPERIENCE :103: 1440×900, 데모 시드, 전체작업, 보조 패널 닫힘. 탭 정지는 건너뛰기 링크로 본문(`#main-content`)에 들어온 뒤 주요 행동까지의 실제 `Tab` 수. 초과는 보고의 `over`이고 시험은 통과한다.
- **AD-8.** 게이트가 쓰는 보고·첨부(예산 JSON·마크다운, 같은 이름 행동 목록)에 UUID·기록 id·사안 제목이 없다(`onlyIds(text, unique, [])`, 양성 대조: 심은 UUID를 찾음). 보고의 화면 이름은 고정 토큰(`home`, `topic-impact` …)이다.
- **한 곳의 표.** 표면 목록·표면별 주요 행동·명명 컴포넌트 화면은 `support.ts`의 표 하나씩(12.18 `NAMED_COMPONENT_SCREENS`, plan-only `GATE_SCREENS`·`primaryActionOf`)에서 오고, 스펙의 기존 `reportDefaultViewBudget` 호출도 같은 `primaryActionOf`를 쓴다. 구조 선택자는 `support.ts`에만 둔다(`check-helpers` R1–R8).
- **CI = 로컬 게이트 명령.** CI job은 `e2e/compose-e2e.sh <pg|turso>`만 부르고, 그 스크립트는 `/tmp/ideapot-32-gates.sh`의 `e2e_pg`·`e2e_turso` 단계와 글자까지 같은 compose 명령을 낸다(`--dry-run`이 그 줄을 출력, `--self-test`가 대조).
- **배치 순서.** G1 → G2 → G3 → G4 → G5 → G6, 각 배치 끝 명령이 통과한 뒤 다음. 시작 전 12.16·12.20·12.17·12.18·12.10·12.19가 커밋돼 있어야 한다.

**Never:** `crates/{domain,application,adapters,wire,server}` 제품 코드·마이그레이션 변경; DESIGN.md 토큰 값 변경(A-V1, D76 — 필요하면 STOP S1); 새 차단 기준(예산·같은 이름 행동·화면 밖 비교 외 규칙); e2e 재시도(`retries`)·timeout 늘리기·단언 완화·`exclude` 더하기; 화면별 `if` 예외로 바닥 통과시키기; `experience-check` 규칙·범위 변경(12.19 소유 — 이 엔트리는 그 결과를 게이트에 묶기만); `serde_json::Value`; 새 `#[allow]`; 새 npm·Rust 의존성(`typescript`·`scraper`·`act`·`actionlint` 포함 — USER-DECISION 7·8·10); 저장소 비밀을 CI에 쓰기(`.env`는 실행마다 무작위 값); `/tmp/ideapot-32-gates.sh` 수정(저장소 밖; 오케스트레이터 몫); 이전 세대 파일 삭제(D32); 다크 모드·팔레트 되살리기.

## I/O & Edge-Case Matrix

| 상황 | 입력 / 상태 | 결과 |
|---|---|---|
| 정상 게이트 | 완료 트리, PG·Turso compose | `check:helpers` 0 violations·self-test ok·`experience-report` self-test ok → 스위트 전체 통과(80 files / 247 tests); `experience-gate.spec.ts` 6/6; `e2e/test-results/experience-report.md`·`.json` 생성 |
| 보이지 않는 버튼 | 화면에 `opacity:0`·크기 0·화면 밖(`left:-9999px`, 포커스해도 그대로)·다른 요소에 가려짐·`color: transparent` 버튼을 심음 | `expectExperienceFloor(body)`가 그 컨트롤 이름과 이유(`opacity 0.00`, `without a usable size`, `outside the viewport when focused`, `covered when focused`, `text contrast 1.00 is below 4.5`)로 throw; 심은 것을 지우면 같은 호출이 통과(양성 대조 양쪽) |
| 건너뛰기 링크 | 포커스 전 화면 밖, 포커스 때 보임 | F5 통과(포커스 때의 위치로 판정) |
| 카탈로그 밖 문구 | 제품 모듈 `rsx!`에 `"Planted text"` | `cargo xtask experience-check` exit 1, `path:line T1 Planted text`; `cargo xtask verify` FAIL |
| 정의되지 않은 클래스 | 제품 모듈 `class: "planted-class"` | 같은 검사 `C1` exit 1 |
| 예산 초과 | 화면 `main`에 버튼 9개를 심고 측정 | 보고 행 `buttons 9+ over`, 시험 통과, 콘솔 `[budget] …` 줄과 첨부 |
| 주요 행동에 닿지 못함 | 키보드 60회 안에 주요 행동이 포커스되지 않음 | `tabStops: null`, 보고 `not reached within 60`(`over`), 시험 통과 |
| 계약 조건 측정 | `jimin`, 시드된 데모 사안, 쿠키 없음(전체작업), 패널 닫힘 | 모든 화면 행 `condition: "contract"`, viewport `1440x900`, 측정 전 그 화면의 준비 helper·attention 도착을 기다림 |
| 좁은 폭 | 390×844 `isMobile` | 모든 표면 `body` 바닥 통과(nav 접힘), `Open navigation` 뒤 nav 바닥 통과 |
| 같은 이름 행동 | 주장 둘인 사안의 근거와 주장 | 보고 절 "same-named actions"에 `Review this claim ×2`와 각자의 구분 맥락(이름 있는 조상 영역 또는 `aria-describedby` 문장, 없으면 `none`) — 차단 아님 |
| 사안 화면 SSR a11y | `cargo xtask verify` | `A11y shell keyflow` PASS: 셸·홈 시험 + 모든 영역의 `a11y_shell_keyflow_topic_screen_*`가 실행됨(이름 목록 대조), 구조 규칙 0건 |
| 구조 위반(SSR) | 심은 HTML: 중복 id·풀리지 않는 `aria-describedby`·이름 없는 버튼·레이블 없는 입력·양수 `tabindex`·h1→h3 건너뜀·h1 둘 | `structure_problems`가 규칙마다 정확히 그 줄을 보고(시험) |
| 시험 0개 | 필터가 사안 화면 시험을 하나도 못 찾음 | `A11y shell keyflow` FAIL `topic screen a11y tests did not run: …` |
| CI job | push/PR to `main` | job `e2e-compose` 두 다리(`pg`·`turso`, fail-fast 없음), 각 다리가 `e2e/compose-e2e.sh --ci-env <backend>` exit 0; 보고·`test-results`를 늘 올리고 마크다운을 step summary에 |
| `.env` | CI(없음) / 로컬(있음) | `--ci-env`면 `.env.example`에서 무작위 비밀로 만듦 / 이미 있으면 절대 덮지 않음 |
| dry-run | `e2e/compose-e2e.sh --dry-run pg` | 두 줄: `docker compose --profile e2e down -v` · `docker compose --profile e2e run --rm --build playwright`(turso: `turso-e2e`·`playwright-turso`), 실행 없음, exit 0 |
| CI 설정 삭제 | `ci.yml`에서 job 또는 matrix 다리 하나를 지움 | `cargo xtask verify` `CI compose e2e job` FAIL |
| 우회 철자 | 스펙에 `page.locator(\n  'details')`, `` locator(`summary`) ``, `"data-" + "component"` | `check:helpers`가 각각 R3·R3·R1로 보고(파일:첫 줄) |

</intent-contract>

## Code Map

- `e2e/support.ts`(확인(HEAD) 4920줄): `inspectInPage` :460, `floorProblems` :598(`data-experience-excluded`), `expectPrimaryAction` :608, `expectContrast` :635, `expectMinTarget` :640, `expectFocusRing` :645, `expectExperienceFloor` :651(`exclude`·`present`), `reportDefaultViewBudget` :659–685(DOM 순서 탭 정지, `limits` 2700/1/8/15, 첨부 `budget-${screen}`). `routes` :64, `TopicArea` :91, `areaRoot` :102, `homeReady` :170, `workspaceNav` :176, `contextHeader` :178, `mainContent` :182, `openLogin` :340, `signIn` :354, `openHome` :362, `goToArea` :400, `NAMED_COMPONENT_SCREENS` :428, `formOpener` :1142, `noLeaks` :1414, `openPrivatePanel` :1504, `attention`·`attentionItems` :1870–1871, `uuid`·`uuids` :2880–2881, `onlyIds` :2883, `onlyTopicAndLinks` :2903, `expectFormStatus` :3154, `expectFormOutcome` :3164. `readyImpact` :265, `readyArtifacts` :277, `readyHandoff` :284, `readyClientRelay` :291, `readySettings` :297는 이미 존재한다.
- `e2e/check-helpers.mjs`(확인(HEAD) 168줄): `RULES` :16–27(R1–R7 줄 정규식), `importViolations` :36(R8), `checkFiles` :54, `selfTest` :73–152(심은 줄·비공허성), `main` :156. `e2e/package.json` scripts :5–9(`check:helpers`, `check:helpers:self-test`; 의존성은 `@playwright/test` 1.64.1 하나).
- `e2e/playwright.config.ts`(확인(HEAD)): `testMatch` :5, projects `existing`·`sharing-defaults`, `reporter: "list"`, `timeout` 90 s, `expect` 15 s, `workers: 1`, `use.locale: "en-US"`. 출력 폴더 기본 `e2e/test-results/`(`.gitignore` :23 `test-results/`).
- `docker-compose.yml`(확인(HEAD)): `playwright` :249–297(target `playwright`, `./e2e:/e2e` 쓰기 가능 마운트, command :279 `npm ci … && <HTTP 준비 대기> && npx playwright test`), `playwright-turso` :339–370(같은 command :365). `.env.example`(확인(HEAD)): 비밀 자리 `replace-with-…`·빈 `CURSOR_KEY`; compose가 `:?`로 요구하는 값: `POSTGRES_PASSWORD`, `CURSOR_KEY`(32바이트 hex), `IDEAPOT_E2E_S3_SECRET_ACCESS_KEY`, `TRACER_{OWNER,OBSERVER,CONSULTANT}_PASSWORD`, `DEMO_{JIMIN,JUNHO,MINSEO}_PASSWORD`.
- `Dockerfile`(확인(HEAD)): `builder`(dioxus-cli 0.7.10, `dx bundle` + release 빌드 셋), `test-kit-builder`, `runtime`, `playwright`(`mcr.microsoft.com/playwright:v1.64.1-noble`, `/app/cli` 복사). 제품 `Dockerfile`은 바꾸지 않는다. 단 현재 로컬 게이트는 아래 임시 Dockerfile·compose override로 빌드하므로 CI 이식 시 그 입력을 저장소 산출물로 옮겨야 한다(Design Notes "HEAD 실행 환경 보정").
- `.github/workflows/ci.yml`(확인(HEAD)): jobs `build-server`·`build-daemon`·`build-web-wasm`(wasm build+clippy)·`build-cli`·`clippy`·`test`·`conformance`(PG 18.6·RustFS 1.0.4 서비스, ignored `pg_workbench`·`pg_ledger`·`pg_access_upgrade`·`pg_command_guard`·`s3_blob_store`)·`fmt`; `on: push/pull_request` `main`; toolchain 1.99.0. `.github/workflows/determinism.yml`: `positive-controls`(`cargo xtask verify`), `license-gate`(deny·about·헤더) 등 — 바꾸지 않는다.
- `/tmp/ideapot-32-gates.sh`(저장소 밖, 읽기만): `STAGES` 기본 `fmt clippy clippy_s3 clippy_extract workspace_test local_blob s3_blob extraction pg_ignored conformance xtask_verify wasm_build wasm_clippy license e2e_pg e2e_turso`; `e2e_pg` = `docker compose --profile e2e down -v && docker compose --profile e2e run --rm --build playwright`, `e2e_turso` = 같은 모양 `turso-e2e`·`playwright-turso`. 대응표는 Design Notes "CI". 현재 호출 환경은 `COMPOSE_FILE=docker-compose.yml:/tmp/e2e-gate-override.yml`, `LOG_DIR=<실행별 로그 디렉터리>`, `BUILDX_BAKE_ENTITLEMENTS_FS=0`이다. 단계 순서는 fmt → clippy(기본 PG·s3·extract 세 호출) → workspace_test → local_blob → s3_blob → extraction → pg_ignored → conformance → xtask_verify → wasm_build → wasm_clippy → license → e2e_pg → e2e_turso. env·빌드 입력까지 같아야 명령 동일성이다.
- `xtask/src/main.rs`(확인(HEAD)): `cmd_verify` :193(실 가드 `A11y shell keyflow` :230, `Experience static checks` :231, PC 등록 :305–308), `run_a11y_shell_keyflow` :841(CSS 바닥 → `scan_raw_hex_colors` → cargo의 `a11y_shell_keyflow` 필터 시험, 종료 상태 확인), `A11Y_FOCUS_CLASSES` :874, `A11Y_FOCUS_OUTLINE` :882, `css_rules` :887, `assert_a11y_css_floor` :913, `run_meta_guard` :1039(PC 목록 :1079), `pc_a11y_shell_keyflow` :1469. `xtask/src/experience.rs`는 12.19 완료: lib.rs 비시험 모듈 트리와 모듈 소유권·`#[path]` 해석, `cfg(test)` 분류, `PRESERVED_LEGACY` :73, `CATALOG_FILES` :83, 카탈로그·machine_text·서버 전용 항목/문장은 T4만, `document::eval` 인자는 T3만 면제(T4 유지), CSS byte-boundary 파싱. 19개 규칙(C1–C6·T1–T5·M1–M2·L1–L2·N1–N2·LEGACY), 현재 scoped items 2321; 이 엔트리는 규칙·범위를 바꾸지 않는다.
- `crates/web/src/a11y_shell_keyflow_tests.rs`(확인(HEAD) 833줄): `render_at` :22, `occurrences` :40, `shell_at` :494, `a11y_shell_keyflow_main_flow_links_are_routes_and_exactly_one_is_current` :532, `…the_frames_routes_show_one_and_the_same_unavailable_screen` :567, `…accessible_topic_names_area_title_and_header` :662, `nav_of` :767. 작업 모드 배치·부재 시험도 이미 있다(:775 이후). 이름은 `a11y_shell_keyflow_` 접두로 xtask 필터가 고른다.
- `crates/web/src/test_support.rs`(확인(HEAD)): `RoutedApp` :45, `render_routed` :91, `render_routed_with_topics` :99, `render_routed_in(path, locale, identity, mode)` :109, `render_routed_with_mode(path, locale, identity, topics, mode)` :118, `provide_frame_roots` :143, `provide_frame` :165, `provide_frame_reads` :174, `provide_frame_with` :185, `provide_frame_applied` :198, `provide_frame_attention` :221, `provide_frame_client_relay` :285, `provide_frame_settings` :304, `provide_frame_artifacts` :335, `ModeHarness` :706, `provide_mode_root` :720. `topic_screen_tests.rs`의 공용 하네스로 옮길 원본은 `FrameHarness` :1495·`render_area` :1528·`render_area_with` :1532, `OverviewHarness` :1227, 픽스처 `e2_wire` :143.
- `crates/web/src/app_shell.rs`(확인(HEAD)): 건너뛰기 링크 :133(`href="#main-content"`), `ContextHeader` :142(본문 밖), 독립 `WorkModeControl` :144, `WorkModeScope` 제공 :118, `ShellBody` :167(`div#main-content.app-main[tabindex=-1]` :171). 작업 모드는 머리 또는 독립 자리에 이미 렌더된다.
- `style/tailwind.css`는 12.19 완료: DESIGN 토큰 전용 선언·`@design-components` 클래스·`:focus-visible` 규칙, 이전 `@theme` 제거. `crates/web/src/machine_text.rs`는 모듈 접두를 붙인 비표시 상수와 JS 템플릿 아홉 개(:1127–1178)의 소유자다. `controls.rs` `ActionControl`은 :58 `stays_in_simple`, :63 간단보기 쓰기 숨김, :77 빈 id 생략. `work_mode.rs` `WorkMode` :33·`WorkModeScope` :107·`HeldInputs` :148·`use_held_input` :188·`WorkModeControl` :241·`#work-mode-announce` :301·`WriteRegion` :360; `form.rs` `FormModel::edit_implied` :1919(폼 핸들 :2546). 이 구조를 재사용한다.
- 문서(확인(HEAD)): `README.md` "🧪 Verification & Linting" :381, `experience-check` 범위·예외 :410–430, e2e 수치 :1193(80 files / 243 tests), 스펙 설명 :1195 이후, `existing` :1275(79 baseline specifications). `CONVENTIONS.md` "Styling & Design Tokens" :95, "UI Text Catalog & Locale" :140, "App shell" :186. `deferred-work.md` 참조 :85–86·:444·:460·:492·:512는 유지되며 :512 `official.rs` 소유는 12.19에서 해소되었다. 카탈로그 기존 인덱스는 2101 다음부터 이어진다. 이 계획은 새 카탈로그 키를 미리 할당하지 않는다(시험·보고 문자열은 제품 문구가 아님); 바닥 고침으로 제품 문구가 필요하면 당시 마지막 인덱스 다음(현 기준 2102)부터 en/ko·Msg를 함께 추가한다.
- 계약(확인): EXPERIENCE 기본 보기 예산 :101–112, Accessibility Floor :216–222, Component Patterns :133–; epic E9 :33, Done when 5 :42, Decision :66·:73; architecture Consistency 'UI e2e'("CI runs the compose e2e profile").

**HEAD 실행 환경 보정(설계 불변).** 동결 계약의 247/80은 이전 241/79 + 새 6개 시험/1개 파일이었다. 현재는 243 tests / 80 files이고 G4가 정확히 6개/1개를 더하므로 완료 예상은 **249 tests / 81 files**(existing baseline 80개 + sharing-defaults 1개)다. G1–G3는 243/80, G4–G6는 249/81로 읽는다. 19 rules / 2321 scoped items와 243/80은 HEAD 12.19 계획의 최종 기록 및 소스 대조이며 이 refresh에서 검사를 재실행하지 않았다.

**기존 helper·예산 표면 보정.** `workModeFloor(page, scope, options)`는 작업 모드 영역과 scope에 `expectExperienceFloor`를 적용하고 `atBothWidths`·`noHorizontalOverflow`를 함께 검사한다. 이를 `bodyFloor`와 혼동하지 말고 기존 작업 모드 시험은 유지한다. 게이트의 전체 body 검사는 작업 모드와 `#work-mode-announce` live status(:301)를 포함한다. announce는 명시적 전환 뒤만 문장이 생기며 초기 전체작업에서는 비어 있다(명시 전환은 `switchToSimpleView`/`switchToFullWork` 사용); 예산 보고는 이 상태를 숨기거나 지우지 않고 실제 문서 높이에 반영한다. `machine_text.rs`의 JS·기계 상수는 비표시라 DOM 예산·사람 문구 보고 항목이 아니며, 정적 예산/범위 설명에는 T4-only 소유 파일로 포함한다. 폼 결과 검사는 `expectFormStatus`/`expectFormOutcome`를 재사용한다. 페이지·tree·title의 AD-8은 `onlyIds` 또는 정확한 기존 href만 허용하는 `onlyTopicAndLinks(surfaces, unique, topic, hrefs, others)`를 쓰고 보고 JSON은 계속 UUID 허용 목록 `[]`다.
## Tasks & Acceptance

**Execution:**

- [ ] **G1 바닥·예산 helper와 보고** `e2e/support.ts` — `inspectInPage` floor 모드에 F5(Design Notes "F5"), `reportDefaultViewBudget`을 키보드 걸음·`condition`·`context`·`sameNamed` 없는 순수 측정으로 다시 씀(시그니처 그대로 + 선택 인자 `{ condition?: "contract" | "spec" }`), 새 `primaryActionOf(page, screen)`·`GATE_SCREENS`·`expandEverything(scope)`·`sameNamedActions(page, screen, testInfo)`(Design Notes "e2e helper"); 기존 `reportDefaultViewBudget` 호출 스펙(확인(HEAD) 여덟 파일: app-shell·artifact-area·attention-surfaces·client-relay-settings·experience-tracer·impact-area·relation-list·topic-screen)이 주 행동 인자로 `primaryActionOf`를 씀(같은 요소 — 이름만 한 곳). 새 `e2e/experience-report.mjs`(Playwright reporter + 순수 `renderReport(entries)` + `--self-test`), `e2e/playwright.config.ts` `reporter: [["list"], ["./experience-report.mjs"]]`, `e2e/package.json` script `report:self-test`. -- 바닥이 화면 밖·가려진 컨트롤을 잡고, 예산이 계약대로 세어 한 보고로 모인다.
- [ ] **G2 구조 선택자 검사 강화와 compose 연결** `e2e/check-helpers.mjs`(Design Notes "check-helpers"), `docker-compose.yml` `playwright`·`playwright-turso` command에서 `npx playwright test` 앞에 `npm run check:helpers && npm run check:helpers:self-test && npm run report:self-test &&`. -- 12.2가 남긴 결합 우회를 막고 게이트가 compose·CI에서 돈다.
- [ ] **G3 사안 화면 a11y 게이트** `crates/web/src/test_support.rs`(공용 `render_topic_area` — `topic_screen_tests.rs`의 `FrameHarness`·`render_area*`를 옮겨 모든 영역(개요·근거와 주장·이해와 입장·결정·개념·영향·산출물 두 화면·고객 중계·설정)을 받게 하고, 원래 자리는 이것을 부름 — 클린 컷오버), `crates/web/src/a11y_shell_keyflow_tests.rs`(구조 검사기 `structure_problems`·`focusable_classes`와 그 양성 대조, `a11y_shell_keyflow_topic_screen_*` 시험 — Design Notes "a11y 게이트"), `xtask/src/main.rs`(`run_a11y_shell_keyflow`가 출력에서 `A11Y_TOPIC_SCREENS` 시험 이름이 모두 `ok`인지 확인하는 순수 `assert_topic_screens_ran`; PC `pc_a11y_topic_screens_ran`; `run_meta_guard` 목록에 그 PC 이름), 실패가 드러낸 `web` 마크업·CSS 수정. -- 사안 화면이 a11y 게이트에서 렌더되고 구조 바닥을 지킨다.
- [ ] **G4 전 표면 게이트 스펙** 새 `e2e/experience-gate.spec.ts`(테스트 6개 — Design Notes "새 스펙"), `playwright.config.ts` `testMatch`, 남은 `exclude:` 전부 삭제(재고 명령 Design Notes "exclude 정리") 후 쓰는 곳이 0이면 `expectExperienceFloor`의 `exclude` 인자·`data-experience-excluded` 표지 삭제, 드러난 바닥 위반의 `web`·CSS 수정(토큰 값 변경이 필요하면 STOP S1). -- 모든 표면이 같은 기준으로 차단 바닥을 통과한다.
- [ ] **G5 CI compose e2e job** 새 `e2e/compose-e2e.sh`(Design Notes "스크립트"), `.github/workflows/ci.yml` job `e2e-compose`(Design Notes "CI"), `xtask/src/main.rs` 실 가드 `run("CI compose e2e job", run_ci_e2e_job_check())`와 PC `pc_ci_e2e_job_check`(+ `run_meta_guard` 목록). -- CI가 PG·Turso compose e2e를 로컬 게이트와 같은 명령으로 돌린다.
- [ ] **G6 문서** `README.md`(새 `### Experience gate` 절: 구성 다섯 부분·실행 명령·보고 위치와 읽는 법·CI job·로컬 dry-run; :1193·:1275 수치; 스펙 목록에 `experience-gate.spec.ts`), `CONVENTIONS.md`("Styling & Design Tokens" 또는 새 "Experience gate" 절: 바닥 F1–F5, 표면 표·주요 행동 표를 고치는 법, 예산 측정 조건, `exclude` 금지), `deferred-work.md`(새 "12.12" 절 — Design Notes "남김", :86에 `Resolved (entry 12)` 표시, :444·:460·:492·:512 줄에 결과 표시). -- 게이트를 쓰는 법과 남은 것을 한 곳에.

**Acceptance Criteria:**

- Given 완료 트리와 PG·Turso compose, when `e2e/compose-e2e.sh pg`와 `turso`를 차례로 돌리면, then 각 실행이 `check:helpers`·두 self-test 뒤 스위트 전체를 통과하고(스택마다 `249 passed`, `Total: 249 tests in 81 files`) `e2e/test-results/experience-report.md`에 모든 표면의 계약 조건 행과 스펙 측정 행, 같은 이름 행동 절이 있다.
- Given 화면에 심은 보이지 않는 버튼(다섯 형태)이나 가려진 주요 행동, when 게이트 helper를 부르면, then 그 이유로 실패하고 심은 것을 지우면 통과한다; given 제품 모듈에 심은 카탈로그 밖 문구, when `cargo xtask verify`를 돌리면, then FAIL이다(가드 제거 검사 15·16).
- Given 예산을 넘는 화면, when 게이트가 재면, then 보고에 `over`가 나오고 시험은 통과한다.
- Given `cargo xtask verify`, when 실행하면, then `A11y shell keyflow`가 사안 화면 시험 전부의 실행을 확인하고 PASS, `CI compose e2e job` PASS, 두 새 PC PASS, ALL GUARDS PASSED.
- Given `.github/workflows/ci.yml`, when `e2e/compose-e2e.sh --self-test`·`--dry-run pg|turso`를 돌리고 같은 스크립트로 실제 실행하면(로컬 dry-run), then job 단계가 부르는 명령이 게이트 스크립트 단계와 같고 두 실행이 통과한다.
- Given `git diff --name-only <baseline>`, then `crates/{domain,application,adapters,wire,server}`·마이그레이션·`xtask/src/experience.rs`·DESIGN.md 변경이 없고 `e2e/*.spec.ts`에 `exclude:`·`waitForTimeout`·`retries`가 없다.

## Implementation Notes

## Plan Change Log

- 2026-11-15 계획 결정: 사용자 — 기본안 1–14 승인, 위험도 high, STOP 없음(빌드 중 S1–S5 제외). 12.19 계획 승인(S1 (a): 12.19가 `official.rs`를 이행; S2 (a): 도메인 문장의 텍스트 전용 예외) — 이 계획의 12.19 의존 이름과 STOP S4 기본값에 맞음.
- 2026-11-20 사실 재기준화: HEAD `0ad5cc2`에서 선행 12.10·12.19 및 나머지 의존 이름·줄을 소스로 재확인하고 Code Map·의존 이름·G1/G4/G6 작업 목록을 현재 이름으로 맞췄다. 작업 모드 하네스·held 입력·announce·폼 결과·AD-8 helper, machine_text의 JS 9종·모듈 접두 상수·빈 id 생략·DESIGN 전용 CSS, 경험 검사 19규칙/2321항목과 cfg/eval/CSS/모듈 소유권 예외를 반영했다. compose 게이트 단계·환경·CI에 옮길 임시 빌드 입력과 --list 더미 환경, 알려진 flake 목록·재시도 금지, 현재 243/80 → 계획 후 249/81 수치, 문서 줄·카탈로그 다음 인덱스 2102를 보정했다. 동결 intent·기본안 1–14·S1–S5는 그대로다. 새 STOP 없음. 빌드·Docker·Playwright·검사 실행·커밋은 하지 않았다.

## Review Triage Log

## Design Notes

**게이트의 구성(USER-DECISION 1).** 새 명령을 만들지 않고 이미 도는 자리에 묶는다. 한 표로 README에 적는다:

| 부분 | 차단 기준 | 어디서 | 실행 |
|---|---|---|---|
| 정적 문구·클래스 | 카탈로그 밖 문구 0, 정의되지 않은 토큰 클래스 0, 토큰 값 = DESIGN | `cargo xtask experience-check`(12.19 범위) | `cargo xtask verify`(determinism `positive-controls`) |
| 구조 a11y | 랜드마크·건너뛰기·이름·레이블·참조·제목·포커스 규칙 | `A11y shell keyflow`(셸·홈·사안 화면 SSR) | `cargo xtask verify` |
| e2e 규약 | 구조 선택자는 support에만 | `check-helpers` | compose Playwright 명령 첫 단계 |
| 브라우저 바닥 | 주요 행동 가시성·대비·44px·포커스 링·보임(F1–F5) | `experience-gate.spec.ts` + 모든 스펙의 바닥 호출 | compose e2e(로컬 `e2e/compose-e2e.sh`, CI `e2e-compose`) |
| 예산 | 없음(보고만) | `reportDefaultViewBudget` + reporter | compose e2e, 보고 `e2e/test-results/experience-report.md` |

**F5 — 포커스했을 때 보임(바닥 하위 검사).** 지금 floor는 F1 크기, F2 포커스 링, F3 텍스트 대비, F4 경계 대비와 불투명도를 잰다. 화면 밖(`left:-9999px`)·잘림(`clip`, `clip-path`)·다른 요소에 가려진 버튼은 크기·대비가 정상이라 통과한다. F5: `checkRing`이 `focus()`한 직후(브라우저가 스크롤해 보이게 한 뒤) 그 요소의 상자가 viewport와 겹치고, 상자 중심의 `document.elementFromPoint`가 그 요소 또는 자손이며, 계산된 `clip-path`가 `none`이고 `clip`이 `auto`일 때만 통과. 이유 문장: `outside the viewport when focused`, `covered when focused by <describe(top)>`, `clipped`. 포커스 때 나타나는 건너뛰기 링크는 통과한다(포커스 때의 상자로 판정). `disabled` 버튼은 지금처럼 F2를 건너뛰므로 F5도 건너뛴다(포커스할 수 없음). 고정된 머리·nav가 포커스 요소를 가리면 그것도 실패다(진짜 결함).

**예산 측정(`reportDefaultViewBudget`, USER-DECISION 4).** 지금 `limits`·`[budget]` 줄 모양·첨부 이름 `budget-${screen}`은 그대로. 바뀌는 것: (a) 탭 정지 = 키보드 걸음: 문서 처음에서 `Tab` 한 번 → 건너뛰기 링크 포커스 확인 → `Enter` → 포커스가 `#main-content`임을 확인 → `Tab`을 최대 60번, 매번 `document.activeElement === primary`인지; 닿으면 그 수, 못 닿으면 `null`(보고 `not reached within 60`, verdict `over`). 측정 뒤 포커스를 `body`로 돌림. (b) 입력·버튼 수는 지금 규칙 그대로(`main` 안 보이는 것; 내비게이션 링크는 세지 않음 — EXPERIENCE :109). (c) 첨부 JSON에 `condition`(`"contract"`는 게이트 테스트 5만, 그 밖 `"spec"`), `origin`(테스트 파일과 제목 — `testInfo.file`의 basename·`testInfo.title`), `context`(`{ topics: <홈 목록 수>, attention: <attention 항목 수> }` — 그 화면에 보이는 수만, id 없음)를 더한다. 측정 전 화면 준비는 호출자가 보장하고, 계약 조건 측정은 그 화면의 `ready*`와 attention 목록의 정착(12.20 helper)을 기다린다(deferred :460).

```ts
// support.ts (모양만)
export async function reportDefaultViewBudget(page: Page, testInfo: TestInfo, screen: GateScreen, primary: Locator, options: { condition?: "contract" | "spec" } = {}): Promise<BudgetEntry>;
type BudgetEntry = { screen: GateScreen; condition: "contract" | "spec"; origin: string; viewport: "1440x900"; measured: { length: number; inputs: number; buttons: number; tabStops: number | null }; limits: typeof LIMITS; verdict: Record<keyof typeof LIMITS, "within" | "over">; context: { topics?: number; attention?: number } };
```

**보고(`e2e/experience-report.mjs`, USER-DECISION 5).** Playwright reporter(기본 내보내기 class): `onTestEnd`에서 `result.attachments` 중 이름이 `budget-`·`same-named-`로 시작하고 `body`가 있는 것을 JSON으로 읽어 모으고, `onEnd`에서 `renderReport(entries)`로 `<outputDir>/experience-report.json`·`.md`를 쓰고 한 줄 `[experience-report] <n> screens measured, <m> over the budget (report only); same-named actions: <k> groups`를 출력한다. 보고는 실패시키지 않는다(`onEnd`가 상태를 바꾸지 않음). 마크다운: 계약 조건 표(화면 | 길이 | 입력 | 행동 | 탭 정지, 각 칸 `값 ✓`/`값 ▲ over`), 스펙 측정 표(같은 열 + origin), 같은 이름 행동 절. `renderReport`는 순수 함수이고 `node experience-report.mjs --self-test`가 심은 항목(범위 안, 각 항목만 넘침, 닿지 못한 탭 정지, 같은 이름 둘)으로 정확한 표 줄을 대조하고 UUID가 섞인 입력을 거부하는지(던짐) 확인한다. 같은 화면이 여러 번 재지면 모두 행으로 남긴다(덮지 않음).

**같은 이름 행동(12.21 (d), USER-DECISION 6).** `sameNamedActions`(support): `main` 안 보이는 `button`의 접근 가능한 이름(Playwright `ariaSnapshot`이 아니라 페이지 안에서 `aria-label` → `aria-labelledby` 텍스트 → 공백 정리한 텍스트 순)을 모아 둘 이상인 이름마다 각 버튼의 구분 맥락 = 가장 가까운 이름 있는 조상(`article`/`section`/`li`/`[role=group]`의 `aria-label`·`aria-labelledby` 텍스트) 또는 `aria-describedby` 문장, 없으면 `none`; 이름과 맥락 문장은 카탈로그·사용자 내용이므로 UUID 검사를 거쳐 첨부 `same-named-${screen}`로. 차단하지 않는다. 결과(맥락 `none`인 무리 수)는 Implementation Notes와 deferred-work 12.12 절에 적고 차단으로 올릴지는 사용자 결정(엔트리 14 관찰과 함께).

**e2e helper(support, plan-only).**

| helper | 뜻 |
|---|---|
| `GATE_SCREENS` | 고정 토큰 목록: `sign-in`, `home`, `not-found`, `topic-refused`, `topic-overview`, `topic-evidence`, `topic-understanding`, `topic-decision`, `topic-concepts`, `topic-impact`, `topic-artifacts`, `topic-handoff`, `topic-client-relay`, `topic-settings`(12.18 `NAMED_COMPONENT_SCREENS`의 화면 키와 대조하는 시험 줄을 테스트 2·3에 둠 — 표가 낡으면 실패) |
| `primaryActionOf(page, screen)` | 표면별 주요 행동 Locator 한 곳: `sign-in` `Sign in` 버튼, `home` `Open a topic`, `not-found` `Go to the home page`, `topic-refused` 없음(`null` — 바닥만), 개요 다음 한 걸음 링크(없으면 `Open Evidence and claims` — 확인(HEAD) topic-screen.spec :90–96), 근거와 주장 `Record a claim` 여는 버튼, 이해 `Check understanding` 여는 버튼, 결정 `Your statement`(결정 없으면 `Propose a decision wording`), 개념 `Create concept`, 영향 `Open understanding and stance` 링크(impact-area.spec :224·:229), 산출물 `Generate an artifact draft` 여는 버튼(artifactForm, artifact-area.spec :172·:175), 전달 `Choose the handoff` 여는 버튼(handoffForm, :325·:332), 고객 중계 `Add a question for the client` 여는 버튼(poseForm, client-relay-settings.spec :125·:131), 설정 `Your notification settings` 여는 버튼(notificationForm, :559·:563) |
| `expandEverything(scope)` | `scope` 안 보이는 `button[aria-expanded="false"]`(nav 토글 `Open navigation`, 보조 패널 토글 `Private questions`, 작업 모드 `#work-mode-switch` 제외 — 이 셋은 따로 연다)를 차례로 누르고 각자 `aria-expanded="true"`를 기다린 뒤, 닫힌 `details`를 모두 연다(`summary` 클릭, `open` 기다림); 새로 나타난 여는 버튼까지 상한 3회 반복; 연 수를 돌려줌(0이면 그 화면 단언에 기록) |
| `sameNamedActions(page, screen, testInfo)` | 위 "같은 이름 행동" |
| `bodyFloor(page, present)` | `expectExperienceFloor(page.locator("body"), { present })` — 게이트의 범위 한 곳 |

**새 스펙 `e2e/experience-gate.spec.ts`(테스트 6개, 영어, 시간 대기 없음, 긴 테스트는 `test.slow()`).**
1. `the sign-in, home, missing-page and refused-topic screens meet the floor on the whole page and show their primary action` — 로그아웃 `/login`(`bodyFloor` + `expectPrimaryAction(Sign in)`), `tracer_owner` 홈(기본 → `expandEverything(main)` → 다시), 없는 주소, observer가 owner 사안을 연 거절 화면(바닥만, `primaryActionOf`가 `null`), 모두 1440×900·전체작업(`workModeState` `Work mode: Full work`).
2. `every main-flow area of a topic with content meets the floor in its default and expanded states, with the private panel and the sharing preview` — 시드(주장 둘·이의·자료·이해·결정·공유할 문답 — 12.10 `work-mode.spec.ts` 테스트 2와 같은 표면 시드 helper): 개요·근거와 주장·이해와 입장·결정마다 `goToArea` → 기본 `bodyFloor` + `expectPrimaryAction(primaryActionOf)` → `expandEverything(main)`(> 0) → `bodyFloor`; 근거와 주장에서 `sameNamedActions`(주장 둘의 `Review this claim` 무리가 있음을 단언); `openPrivatePanel` → `bodyFloor`; 문답 `Share` → 미리보기 → `bodyFloor`; `GATE_SCREENS`·`NAMED_COMPONENT_SCREENS` 대조; 각 화면 `onlyIds`(페이지 내용·ariaSnapshot·title에 사안 id와 시드가 허용한 기록 id만).
3. `every other area meets the floor in its default and expanded states` — 개념·영향·산출물·전달·고객 중계·설정(12.11·12.16·12.17·12.18 시드 helper), 테스트 2와 같은 단언.
4. `every screen meets the floor at a phone width with the navigation collapsed and opened` — 새 컨텍스트 390×844 `isMobile`·`hasTouch`: 홈·개요·나머지 영역 각각 기본 `bodyFloor`; 홈과 개요에서 `Open navigation` → nav 바닥 → 닫기.
5. `the default view budget is reported for every screen under the contract condition and never fails` — `jimin`(데모 소유자), 새 컨텍스트(쿠키 없음 = 전체작업), 1440×900, 시드된 데모 사안(`Pilot onboarding scope` — 다른 스펙이 쓰지 않음: 확인(HEAD) `smoke.spec.ts`는 읽기만, `kf2-demo.spec.ts`는 자기 사본)과 홈·로그인·없는 주소: 화면마다 준비·attention 정착 뒤 `reportDefaultViewBudget(…, { condition: "contract" })`, 돌려받은 항목의 모양(viewport·limits 2700/1/8/15·verdict 키 넷·`tabStops`가 정수 또는 `null`) 단언; 보조 패널이 닫혔고 모드가 전체작업임을 단언; 양성 대조: 홈 `main`에 버튼 9개를 심고 다시 재면 `verdict.buttons === "over"`이고 throw 없음, 심은 것을 지움; 첨부 JSON 텍스트 `onlyIds(text, unique, [])` 통과(양성 대조: UUID를 심은 문자열은 던짐).
6. `the floor fails on a planted invisible, off-screen, covered, translucent, undersized or low-contrast control and on a covered primary action` — 홈에서 심기마다(`opacity:0`, `width:0;height:0;overflow:hidden`, `position:absolute;left:-9999px`, 위에 덮는 `div` 고정, `color:transparent`, 30×30 버튼) `expect(bodyFloor(page, [])).rejects.toThrow(<정확한 이유 조각>)` → 지움 → `bodyFloor` 통과; 주요 행동 `Open a topic` 위에 덮개 → `expectPrimaryAction` rejects `covered by another element` → 지움 → 통과. 심기·지우기는 support helper `plantControl(page, kind)`(구조 선택자는 support 안).

**exclude 정리(G4 첫 작업).** 확인(HEAD) 실제 `exclude:` 호출은 `topic-screen.spec.ts` :367 `understanding(owner)`·:388 `decisionPanel(owner)`, `work-mode.spec.ts` :336 공식 보기·결정 패널이다. 같은 파일 :29의 `roundTrip(..., exclude: Locator[] = [])`가 옵션을 전달하는 경로도 클린 컷오버한다. 12.20이 attention·개요 꼬리 제외는 이미 제거했다. 모든 제외를 지운 뒤 실패는 제품 쪽에서 고친다(약화 금지). `expectExperienceFloor`뿐 아니라 `workModeFloor` :4881의 `exclude` 옵션과 전달 경로도 제거하고 `floorProblems`·`inspectInPage`의 `data-experience-excluded` 표지를 없앤다. 바닥·폭 검사 자체는 유지한다.

**check-helpers(USER-DECISION 7, deferred :444).** 줄 정규식 규칙 R1–R8의 뜻은 그대로, 검사 대상을 줄이 아니라 정규화한 파일 텍스트로 바꾼다: (1) 주석 제거(`//` 줄 끝·`/* */`, 문자열 안의 것은 남김 — 작은 문자열 lexer: `'`·`"`·`` ` ``·이스케이프·템플릿 `${}` 중첩), (2) 인접 문자열 리터럴 연결 접기(`"data-" + "component"` → `"data-component"`, 같은 식 안 `+`와 공백·줄바꿈만 사이에 있을 때), (3) 호출 인자 안의 줄바꿈을 공백으로(`locator(\n 'details')` → 한 줄), (4) 따옴표 종류 무관(R3는 이미 세 종류). 위반 줄 번호는 원문의 첫 줄. 남는 우회(상수 경유 `const tag = "details"; locator(tag)`)는 self-test에 "잡지 않음" 음성 고정물로 두고 README·deferred-work에 한계로 적는다. self-test에 우회 셋(여러 줄 R3, 백틱 R3, 연결 R1)의 양성 고정물과 "주석 안 연결"·"문자열 안 `//`" 음성 고정물을 더한다. 비공허성 규칙(정규식을 비우면 자기 시험 실패)과 지금 출력 모양(`0 violations in N spec files`)은 그대로.

**a11y 게이트(사안 화면, USER-DECISION 8).** 서버가 실제로 보내는 사안 화면 HTML은 읽기 전(로딩) 상태이므로 두 층으로 렌더한다:
- 경로 층: `render_routed_with_topics`로 모든 영역 경로(`/topic/{id}`, `/topics/{id}/evidence|understanding|decision|concepts|impact|artifacts|…` — 12.16–12.18 `area_route` 경로를 시작 때 확인)를 셸과 함께 렌더 — 랜드마크·건너뛰기 대상·nav의 현재 위치 하나·머리·영역 제목.
- 내용 층: 공용 `test_support::render_topic_area(area, reads, locale) -> String`(`provide_frame_with` + 12.16–12.18이 더한 읽기를 적용한 채 영역 컴포넌트를 `ShellBody` 모양의 `div#main-content > main` 안에 마운트)으로 각 영역의 내용이 있는 기본 상태와 "모든 여는 버튼을 연" 상태(프레임 저장소의 여닫음 신호를 연 채 — 각 영역 시험이 이미 쓰는 방식).
- 구조 검사기(시험 전용, 의존성 없음): dioxus SSR 출력의 시작 태그·속성을 읽는 작은 스캐너(`<name a="v" …>`, 이스케이프된 속성값). 규칙 A1 `id` 중복 없음; A2 `aria-describedby`·`aria-labelledby`·`aria-controls`·`for`의 모든 id가 문서에 있음; A3 `button`은 텍스트 또는 `aria-label`/`aria-labelledby`가 비어 있지 않음; A4 `input`(hidden 제외)·`select`·`textarea`는 `label[for=id]` 또는 `aria-label`/`aria-labelledby`; A5 양수 `tabindex` 없음; A6 제목 수준이 건너뛰지 않음(앞 제목보다 2 이상 깊어지지 않음)과 문서의 `h1` 하나(경로 층); A7 경로 층에 `main` 하나·`nav[aria-label]`·건너뛰기 대상 `#main-content`; A8 포커스 가능한 요소(`a[href]`·`button`·`input`·`select`·`textarea`·`summary`)마다 클래스 하나 이상이 `style/tailwind.css`의 `@design-components` `:focus-visible` 규칙 선택자에 있음(`css_rules`와 같은 모양의 시험 쪽 파서 — 스타일시트는 `CARGO_MANIFEST_DIR/../../style/tailwind.css`). 시험 `a11y_shell_keyflow_structure_check_rejects_planted_violations`가 규칙마다 심은 HTML 한 조각으로 정확히 그 규칙 하나를 보고받는지(비공허성) 확인한다.
- 시험 이름(`A11Y_TOPIC_SCREENS`, xtask와 같은 목록): `a11y_shell_keyflow_topic_screen_overview`, `…_evidence`, `…_understanding`, `…_decision`, `…_concepts`, `…_impact`, `…_artifacts`, `…_handoff`, `…_client_relay`, `…_settings`, `…_routes`(경로 층 전체). 각 영역 시험은 기본·펼친 상태 둘 다 `structure_problems(html).is_empty()`이고 영어·한국어 둘 다.
- xtask: `run_a11y_shell_keyflow`가 cargo 출력에서 `test …::a11y_shell_keyflow_topic_screen_<x> ... ok` 줄을 `A11Y_TOPIC_SCREENS` 전부에 대해 찾는 순수 `assert_topic_screens_ran(stdout) -> Result<(), String>`을 부른다(빠진 이름을 나열해 실패). PC `pc_a11y_topic_screens_ran`: 한 이름이 빠진 가짜 출력 → Err, 모두 있는 출력 → Ok(역전 단언). 실 가드 라벨은 `A11y shell and topic screens`로 바꾸고 README의 언급을 맞춘다. CSS 바닥 `A11Y_FOCUS_CLASSES`는 그대로(셸 클래스 목록); 사안 화면 클래스는 A8이 렌더 결과에서 파생해 대조한다.

**스크립트 `e2e/compose-e2e.sh`(USER-DECISION 9·10).** `set -euo pipefail`; 저장소 루트로 이동(`cd "$(dirname "$0")/.."`). 인자 `[--ci-env] [--dry-run] pg|turso` 또는 `--self-test`. 대응: `pg` → 프로필 `e2e`·서비스 `playwright`, `turso` → `turso-e2e`·`playwright-turso`; 그 밖 → usage, exit 2. 실행: `docker compose --profile P down -v` 다음 `docker compose --profile P run --rm --build S`(종료 코드 그대로 반환; 끝의 `down`은 하지 않음 — 게이트 단계와 같고 로컬에서 실패한 스택을 볼 수 있음). `--dry-run`은 그 두 줄만 출력. `--ci-env`: `.env`가 없을 때만 `.env.example`을 복사하고 `replace-with-…` 값과 빈 `CURSOR_KEY`를 `openssl rand -hex 32`(CURSOR_KEY는 정확히 64 hex)로, `COOKIE_SECURE=false` 그대로; `.env`가 있으면 손대지 않고 그렇다고 출력. `--self-test`: 두 백엔드의 `--dry-run` 출력이 게이트 단계 문자열(스크립트 안 상수, 출처 주석 `/tmp/ideapot-32-gates.sh e2e_pg/e2e_turso`)과 같은지, 알 수 없는 인자가 exit 2인지, `--ci-env`가 임시 디렉터리의 기존 `.env`를 바꾸지 않고 없는 `.env`를 만들 때 `replace-with-`가 남지 않는지 확인. 시크릿 값은 출력하지 않는다. HEAD 보정: 두 명령의 문자열 외에 `COMPOSE_FILE`·`BUILDX_BAKE_ENTITLEMENTS_FS`·`LOG_DIR`와 아래 저장소 소유 빌드 입력까지 dry-run/self-test·CI에 반영한다. `/tmp` 경로나 개인 홈의 dx 도구 경로를 CI에 그대로 복사하지 않는다.

**HEAD 실행 환경 보정(CI 이식 입력).** 현재 로컬 gate는 `COMPOSE_FILE=docker-compose.yml:/tmp/e2e-gate-override.yml`, `LOG_DIR=<run log dir>`, `BUILDX_BAKE_ENTITLEMENTS_FS=0`를 받아 실행한다. `/tmp/ideapot-32-gates.sh` 자체는 CI에 복사/커밋할 입력이 아니라 단계·명령의 읽기 전용 근거다. CI가 실제로 필요로 하는 저장소 커밋 산출물은 (1) 계획된 `e2e/compose-e2e.sh`(두 단계·env·로그·self-test의 소유자), (2) `/tmp/e2e-gate-override.yml`에 대응하는 **`e2e/compose-gate-override.yml`**, (3) `/tmp/Dockerfile.e2e`에 대응하는 **`e2e/Dockerfile.gate`**다. override는 app-e2e·seed·rustfs-init·rustfs-turso-init·app-e2e-turso·connector-fake의 공통 build anchor에 임시 Dockerfile 및 `additional_contexts.dxtools`를 설정한다. 현재 dxtools 입력 `/home/lunarpulse/.local/share/.dx/tools`는 러너에 없으므로 스크립트/CI가 버전 고정 dioxus-cli 0.7.10용 도구를 저장소 기준 재현 가능한 경로에 준비하고 해당 context로 연결해야 한다(개인 홈 절대 경로 금지). CI env는 저장소 override 경로로 `COMPOSE_FILE=docker-compose.yml:e2e/compose-gate-override.yml`, 실행별 `LOG_DIR`(artifact에 포함), `BUILDX_BAKE_ENTITLEMENTS_FS=0`; 로컬 외부 gate는 기존 /tmp 경로와 같은 내용을 사용한다. 현재 gate의 `/tmp/ideapot-31-tools/bin`·`/tmp/ideapot-34-rustfs.secret`는 license/S3 단계용이지 compose e2e job 입력이 아니므로 커밋하지 않는다. 기존 CI 예시 YAML의 run 한 줄만으로 임시 파일이 생기는 것으로 가정하지 말고, 같은 job/스크립트에서 이 입력을 준비한 후 두 명령을 실행한다.

**HEAD 알려진 flake 재고(재시도 정책은 불변).** `invariant-impact.spec.ts:33`(PG goto), `epic-facilitation-depth.spec.ts:394`, Turso `answer-reuse.spec.ts:192`·`:117`, `connector-failures.spec.ts:86`·`:84`, Turso `client-relay-acceptance.spec.ts:288`(load), Turso `client-relay-result-review.spec.ts:325`(load — 날짜 검증 지연). 재시도·timeout 증가·단언 약화로 녹색을 만들지 않는다. 실패 시 기존 STOP S3(a)의 상한 있는 상태 대기를 적용하고 관측을 Notes에 남긴다; 이 목록은 허용 실패/skip 목록이 아니다. CI 설명의 "재시도 없음"·Verification의 전체 통과 조건 모두 같은 정책이다.
**CI(`.github/workflows/ci.yml`, USER-DECISION 9).**

```yaml
  e2e-compose:
    name: "Compose e2e (${{ matrix.backend }})"
    runs-on: ubuntu-latest
    timeout-minutes: 180
    strategy:
      fail-fast: false
      matrix:
        backend: [pg, turso]
    steps:
      - uses: actions/checkout@v4
      - name: Free runner disk for the release image build
        run: sudo rm -rf /usr/share/dotnet /usr/local/lib/android /opt/ghc && df -h /
      - name: Compose e2e (same commands as the local gate)
        run: e2e/compose-e2e.sh --ci-env ${{ matrix.backend }}
      - name: Experience report in the job summary
        if: always()
        run: if [ -f e2e/test-results/experience-report.md ]; then cat e2e/test-results/experience-report.md >> "$GITHUB_STEP_SUMMARY"; fi
      - uses: actions/upload-artifact@v4
        if: always()
        with:
          name: e2e-${{ matrix.backend }}-results
          path: e2e/test-results/
          retention-days: 14
          if-no-files-found: warn
```

트리거·`env`는 파일 머리 그대로(push·PR to `main`). Rust 툴체인 단계 없음(모두 Docker 안에서 빌드). 이미지 캐시 없음, 재시도 없음. 실 가드 `run_ci_e2e_job_check`(xtask, 텍스트 대조): `ci.yml`에 `  e2e-compose:` job, `fail-fast: false`, `backend: [pg, turso]`, `run: e2e/compose-e2e.sh --ci-env ${{ matrix.backend }}`, `if: always()`인 `upload-artifact` 단계가 있음; PC `pc_ci_e2e_job_check`: 각 줄을 하나씩 지운 고정물 → Err, 원본 → Ok. HEAD의 임시 override를 쓰는 로컬 환경과 CI의 저장소 소유 override를 같은 내용으로 대응시키고 `env`와 빌드 입력도 가드/self-test의 대조 대상에 포함한다(아래 보정).

게이트 단계 ↔ CI 대응(이 엔트리 뒤):

| `/tmp/ideapot-32-gates.sh` 단계 | CI |
|---|---|
| `fmt` | ci.yml `fmt` |
| `clippy` | ci.yml `clippy` |
| `clippy_s3`, `clippy_extract` | 없음(남김 (c)) |
| `workspace_test` | ci.yml `test` |
| `local_blob`, `extraction` | 없음(남김 (c)) |
| `s3_blob` | ci.yml `conformance`의 S3 단계 |
| `pg_ignored` | ci.yml `conformance`(`pg_workbench`·`pg_ledger`·`pg_access_upgrade`; CI에만 `pg_command_guard`); `pg_context_change`·`pg_sharing`은 없음(남김 (c)) |
| `conformance` | ci.yml `conformance` |
| `xtask_verify` | determinism.yml `positive-controls`(이 엔트리의 a11y·CI 가드 포함) |
| `wasm_build`, `wasm_clippy` | ci.yml `build-web-wasm` |
| `license` | determinism.yml `license-gate` |
| `e2e_pg` | **ci.yml `e2e-compose` (`pg`)** — `e2e/compose-e2e.sh pg`와 같은 두 명령 |
| `e2e_turso` | **ci.yml `e2e-compose` (`turso`)** — 같은 스크립트 |

오케스트레이터 권고(저장소 밖): 게이트 스크립트의 `e2e_pg`·`e2e_turso`를 `e2e/compose-e2e.sh pg|turso`로 바꾸면 한 출처가 된다. 바꾸지 않아도 `--self-test`는 두 compose 명령과 아래 환경·빌드 입력의 대응을 확인한다.

**로컬 dry-run(티켓 verify, USER-DECISION 10).** GitHub 러너 없이 job을 확인하는 정의: (1) `cargo xtask verify`의 `CI compose e2e job` — 워크플로가 그 스크립트를 두 다리로 부름, (2) `bash -n e2e/compose-e2e.sh`·`e2e/compose-e2e.sh --self-test`, (3) `e2e/compose-e2e.sh --dry-run pg`·`turso` 출력이 게이트 단계와 같음, (4) 같은 스크립트로 실제 실행 `e2e/compose-e2e.sh pg` 다음 `turso` — job 단계와 같은 명령의 통과. `--ci-env`는 임시 복사본 checkout(`git worktree add /tmp/…` — 로컬 `.env`를 건드리지 않음)에서 한 번 돌려 무작위 `.env`로 스택이 뜨는지 본다(빌드 캐시 재사용).

**남김(deferred-work 12.12 절에 적을 것).** (a) :85–86 CI compose e2e job — Resolved(entry 12): `e2e-compose`. (b) :444 — 정규화 텍스트 검사로 올림; 상수 경유 우회는 남은 한계. (c) 게이트 스크립트 단계 중 CI에 없는 것: `clippy_s3`, `clippy_extract`, `local_blob`, `extraction`, `pg_context_change`·`pg_sharing` — 후보(이 티켓 범위 밖). (d) :492 같은 이름 행동 — 측정·보고 결과(맥락 `none` 무리 수와 화면), 차단 여부는 사용자. (e) :460 홈 예산의 attention 의존 — 계약 조건 측정은 jimin·데모 사안으로 고정되고 정착을 기다림; 스펙 측정 행은 여전히 데이터에 따라 다름(보고에 `context`로 보임). (f) 예산 초과 화면 목록(첫 PG·Turso 실행의 보고) — 엔트리 14 내부 사용에서 범위 재검토(epic Decision :66). (g) :512 official.rs — 12.19가 맡음(그 결과를 확인 줄로). (h) CI 이미지 캐시 없음(시간) — STOP S2가 일어나면 그 결정.

**규모.** `oversized`. 예상: TS 약 450줄(support 바닥·예산·표·helper 약 200, 새 스펙 약 350 중 일부 재사용), reporter 약 180줄, check-helpers 약 120줄 변경, Rust 시험 약 600줄(스캐너·규칙·열한 시험·하네스 이동) + xtask 약 150줄, 스크립트 약 120줄, 워크플로 약 30줄, 문서, 그리고 바닥·구조 검사가 드러낸 `web` 수정(미지수 — 그래서 위험 `high`).

## Verification

메인 검증자가 배치 끝마다 실행한다. cargo는 한 번에 하나, `CARGO_TARGET_DIR`은 환경 그대로, 대상을 이름으로.

**Commands:**
- HEAD `--list` 더미 환경(검증자가 나중에 실행; 실제 로그인·CLI를 호출하지 않는 목록 수집): `cd e2e && env IDEAPOT_CLI=/bin/true TRACER_OWNER_PASSWORD=list-only TRACER_OBSERVER_PASSWORD=list-only TRACER_CONSULTANT_PASSWORD=list-only DEMO_MINSEO_PASSWORD=list-only DEMO_JIMIN_PASSWORD=list-only DEMO_JUNHO_PASSWORD=list-only IDEAPOT_CONTEXT_INPUT_BUDGET=1500 npx playwright test --list`. G1 기대 243/80, G4 뒤 249/81. `IDEAPOT_CLI`를 비워두거나 데모 비밀번호·budget을 생략한 옛 --list 예시는 쓰지 않는다.
- G1: `npm --prefix e2e run report:self-test` — `self-test ok`; `npm --prefix e2e run check:helpers` — 0 violations; 아래 HEAD 더미 환경의 `--list` 명령 — `Total: 243 tests in 80 files`(아직 새 스펙 없음); 설치된 TypeScript로 `support.ts`·`experience-report.mjs`를 `--strict --lib es2024,dom` 진단 0(12.11 방식, 임시 스크립트는 지움).
- G2: `npm --prefix e2e run check:helpers:self-test` — 새 우회 고정물 포함 ok; `npm --prefix e2e run check:helpers` — `0 violations in 80 spec files`; `docker compose --profile e2e config` 와 `--profile turso-e2e config` — exit 0, command에 세 npm 단계.
- G3: `cargo test -p ideapot-web --features server --lib -- a11y_shell_keyflow topic_screen` — 통과(시험 이름 열한 개 `ok` 확인); `cargo test -p ideapot-web --features server --lib` — 통과(수를 Notes에); `cargo xtask verify` — `A11y shell and topic screens` PASS, `PC: a11y topic screen tests must have run` PASS, ALL GUARDS PASSED; `cargo clippy --workspace --all-targets --features ideapot-adapters/pg,ideapot-adapters/turso -- -D warnings`, `cargo clippy -p ideapot-web --features web --target wasm32-unknown-unknown -- -D warnings` — 경고 0; `cargo fmt --check`.
- G4: `rg -n "exclude:|waitForTimeout|retries" e2e/*.spec.ts` — 0줄; `rg -n "data-experience-excluded" e2e` — 0줄(지웠다면); 구조 선택자 `rg -n 'aria-expanded=|elementFromPoint|#main-content|budget-|same-named-' e2e/*.spec.ts` — 0줄(support만); `npm --prefix e2e run check:helpers` — `0 violations in 81 spec files`; `--list` — `Total: 249 tests in 81 files`; 표적 실행 `docker compose --profile e2e run --rm --build playwright npx playwright test experience-gate.spec.ts`(같은 스택에서 `--no-deps`가 아닌 기본) — 6 passed, 보고 파일 생성.
- G5: `bash -n e2e/compose-e2e.sh`; `e2e/compose-e2e.sh --self-test` — ok; `e2e/compose-e2e.sh --dry-run pg`·`turso` — 게이트 단계와 같은 두 줄; `cargo xtask verify` — `CI compose e2e job` PASS·PC PASS; 그다음 **로컬 dry-run 실행**: `e2e/compose-e2e.sh pg` 다음 `e2e/compose-e2e.sh turso` — 각각 exit 0, `249 passed`, `[experience-report]` 줄, `e2e/test-results/experience-report.md`; `--ci-env`는 임시 worktree에서 한 번(스택이 뜨고 첫 스펙이 시작함까지 확인 뒤 `down -v`, 또는 전체).
- G6: 문서 링크·수치 확인(`rg -n "249 tests|81 spec files|80 baseline" README.md`).
- 가드 제거 검사(하나씩 바꾸고 실패 확인 뒤 복원, 실패한 시험·출력을 Notes에): (1) F5의 viewport 조건 제거 → 게이트 테스트 6 "off-screen" 단언 실패; (2) F5의 `elementFromPoint` 조건 제거 → 테스트 6 "covered" 실패; (3) 불투명도 검사 제거 → 테스트 6 "translucent" 실패; (4) `renderReport`의 verdict를 늘 `within`으로 → `report:self-test` 실패와 테스트 5의 `over` 단언 실패; (5) 키보드 걸음 상한 처리 제거(못 닿으면 throw) → `report:self-test`의 닿지 못함 고정물·테스트 5 실패; (6) check-helpers 줄바꿈 접기 제거 → self-test 여러 줄 R3 실패; (7) 연결 접기 제거 → self-test R1 연결 실패; (8)–(15) 구조 규칙 A1–A8 각각 비움 → `a11y_shell_keyflow_structure_check_rejects_planted_violations` 실패(규칙 이름이 메시지에); (16) `assert_topic_screens_ran`이 늘 Ok → `PC: a11y topic screen tests must have run` FAIL; (17) `run_ci_e2e_job_check`가 늘 Ok → 그 PC FAIL; (18) 스크립트의 `turso` 서비스 이름을 `playwright`로 → `--self-test` 실패; (19) 심기: `home.rs` 홈 `main`에 `div { style: "opacity:0", ActionControl { … } }` → 게이트 테스트 1 표적 실행 실패(`opacity 0.00`) → 되돌림; (20) 심기: 아무 제품 모듈 `rsx!`에 `"Planted text"` → `cargo xtask experience-check` exit 1 `T1` → 되돌림.

**Manual checks:**
- 첫 PG·Turso 실행의 `experience-report.md`를 열어 계약 조건 행 열네 화면, 스펙 측정 행, 같은 이름 행동 절을 Implementation Notes에 옮긴다(넘친 화면 목록 = 남김 (f)).
- CI가 켜진 첫 PR에서 job 시간·디스크(`df -h`)·artifact 크기를 Notes에 적는다(STOP S2 판단 근거).

## USER-DECISION DEFAULTS

**승인됨(사용자, 2026-11-15): 아래 1–14를 쓰인 그대로.**

1. **게이트의 구성.** 새 xtask 명령 없이 기존 자리(verify·compose 명령·새 스펙·reporter)에 묶고 README 표 하나로 정의한다. 대안: `cargo xtask experience-gate` 집계 명령(verify와 중복 실행, node 필요).
2. **차단 바닥의 범위.** 모든 표면의 `body` 전체(셸·nav·머리·모드 영역 포함), 제외 없음, 기본 상태와 `expandEverything` 상태, 1440×900과 390×844, 전체작업(간단보기 바닥은 12.10 스펙 그대로). 대안: `main`만 또는 1440만.
3. **F5(포커스했을 때 보임) 추가.** 화면 밖·잘림·가려진 컨트롤을 "보이지 않는 버튼"으로 잡는다 — 모든 스펙의 바닥 호출이 더 엄격해진다. 대안: 지금 바닥 그대로(보이지 않음 = 불투명도·크기 0·대비만).
4. **예산 측정.** 계약 조건(데모 사안·`jimin`·1440×900·전체작업·패널 닫힘)은 게이트 테스트 5가 열네 화면을 재고, 스펙 측정도 그대로 모아 함께 보고; 탭 정지는 건너뛰기 링크부터 실제 `Tab`(상한 60). 대안: DOM 순서 세기 유지·스펙 측정만.
5. **보고 형식.** Playwright reporter가 `e2e/test-results/experience-report.{json,md}`와 한 줄 요약; CI는 artifact와 step summary. 대안: 콘솔 `[budget]` 줄만.
6. **같은 이름 행동(12.21 (d)).** 재고 보고하고 차단하지 않는다(티켓의 차단 기준 다섯에 없음); 결과를 deferred-work에. 대안: 맥락 `none`을 차단.
7. **check-helpers.** 의존성 없이 정규화 텍스트(주석 제거·줄 접기·연결 접기) 검사로 올리고 상수 경유 우회는 한계로 남김. 대안: `typescript` devDependency로 AST·상수 해석.
8. **사안 화면 a11y.** 경로 층(서버 HTML)과 내용 층(공용 프레임 하네스)을 시험 전용 스캐너(의존성 없음)로 검사, A8은 렌더에서 파생한 포커스 규칙 대조. 대안: `scraper` dev-dependency, 또는 `routes.rs`에 `#[cfg(test)]` 읽기 seed 자리를 두어 전체 라우터로 내용까지 렌더.
9. **CI job 모양.** `ci.yml` 한 job·matrix `pg`/`turso`·fail-fast 없음·이미지 캐시 없음·180분·디스크 비우기·실행마다 무작위 `.env`·artifact 늘 업로드·재시도 없음·push와 PR 모두. 대안: buildx GHA 캐시(`docker buildx bake` + `cache-to`), 또는 야간 스케줄만.
10. **로컬 dry-run의 뜻.** 같은 스크립트의 `--self-test`·`--dry-run`·실제 실행 + xtask의 워크플로 텍스트 가드; `act`·`actionlint`는 설치하지 않음. 대안: 고정 버전 `actionlint`(정적 검사)와 `act -n`(계획 실행)을 도구 폴더에 설치.
11. **게이트 단계 중 CI에 없는 여섯**은 deferred-work 후보로만 남긴다. 대안: 이번에 `ci.yml`에 더함(티켓 밖).
12. **`exclude` 없애기.** 남은 `exclude:`를 모두 지우고 쓰는 곳이 없으면 인자와 표지까지 지운다(클린 컷오버). 대안: 인자를 남겨 둠.
13. **e2e.** 새 스펙 하나(테스트 6개): 12.10 뒤 **79 files / 241 tests / `existing` 78**(12.11 뒤 74/219/73 → 12.16 +1/+4/+1 → 12.20 +1/+3/+1 → 12.17 +1/+4/+1 → 12.18 +1/+6/+1 → 12.10 +1/+5/+1; 12.19는 계획 작성 중 — 바꾸면 그 위에) → **80 files / 247 tests / `existing` 79**(+1/+6/+1). 시작 때 README :1101·:1170의 실제 수에 +1/+6/+1을 더한다.
14. **위험 `high`**(티켓 `medium`에서 올림 — 공용 바닥 helper를 엄격하게 바꿔 모든 화면 스펙에 걸치고, CI 설정이 틀리면 `main`의 모든 PR이 붉어진다).

## STOP 항목

계획 단계에서 사용자에게 올릴 데이터 공백은 없다(게이트는 화면과 설정만 재고 서버 데이터를 새로 요구하지 않는다). 빌드 중 아래가 일어나면 멈추고 보고한다(괄호는 기본값):

- **S1 — 바닥 위반의 고침이 경계 밖이거나 토큰 값을 바꿔야 한다.** (a) `web` 마크업·DESIGN 클래스로 고칠 수 있으면 고친다 — **기본**; 토큰 값(A-V1, D76) 변경만이 답이면 (b) DESIGN.md·스타일시트 값 변경을 사용자 승인 뒤 — 승인 전에는 멈춤; 서버 문장·읽기 변경이 필요하면 (c) deferred-work와 사용자 결정. 어느 경우에도 `exclude`나 화면 예외를 두지 않는다.
- **S2 — CI 러너 한계.** job이 180분·디스크를 넘는다. (a) buildx GHA 캐시(`docker buildx bake -f docker-compose.yml --set *.cache-from=type=gha --set *.cache-to=type=gha,mode=max` 뒤 `run` without `--build` — 스크립트에 `--prebuilt` 인자) — **기본**; (b) PR은 PG만·Turso는 `main` push만.
- **S3 — 재시도 없는 CI에서 부하 flake.** (a) 그 스펙의 대기를 정해진 상한의 상태 대기로 고친다(약화 없음) — **기본**; (b) CI만 `retries: 1` — 사용자 승인 필요(단언 약화와 같은 등급).
- **S4 — 12.19 이름이 다르다.** 범위가 전체가 아니거나 `official.rs`가 이전 세대로 빠졌다. (a) 커밋된 12.19 상태를 그대로 게이트에 묶고 차이를 Notes·deferred-work에 — **기본**; (b) 이 엔트리가 남은 모듈을 범위에 넣음(12.19 소유 변경 — 사용자 결정).
- **S5 — 구조 규칙 A6(제목 수준)·A1(id 중복)이 넓은 마크업 변경을 요구한다**(여러 영역의 제목 체계). (a) 마크업을 고친다(제목 수준·id) — **기본**, Notes에 범위; (b) 규칙을 경로 층만으로 좁힘 — 사용자 결정.

**의존 이름(모두 확인(HEAD) `0ad5cc2`; 새 G1–G5 이름만 plan-only).** 정확한 줄은 위 Code Map. 12.16: `routes.impact`·`TopicArea` "impact"·`readyImpact`·`impactReview`; 12.20: `attention`·`attentionItems`·`onlyTopicAndLinks`(정확 href만 면제, 보고에는 면제 없음), attention exclude 제거 완료. 12.17: `routes.artifacts`·`routes.handoff`·`readyArtifacts`·`readyHandoff`·`artifactPanel`·`artifactForm`·`handoffForm`; 12.18: `routes.clientRelay`·`routes.sharingSettings`·`readyClientRelay`·`readySettings`·`NAMED_COMPONENT_SCREENS`·N1/N2·`poseForm`·`notificationForm`. 12.10: `workMode` :4750·`workModeState` :4751·`workModeAnnounce` :4753·`workModeSwitch` :4754·`WORK_MODE_COOKIE` :4746·`switchToSimpleView` :4780·`switchToFullWork` :4799·`workModeFloor` :4881; 쿠키 없음은 전체작업. `work-mode.spec.ts` 테스트 2 :94·3 :166은 기존 support 시드 helper를 조합한다(새 공용 "표면 시드 helper"가 따로 생긴 것은 아님). SSR은 `render_routed_in` :109, topics도 필요하면 `render_routed_with_mode` :118, `ModeHarness` :706을 재사용. `held_by_*`는 home :113, attention :522, agreement :32, agreement_forms :766, handoff_forms :552, expert_records :173, online_material :741, private_facilitator :95, sharing_preview :344, wording_suggestions :92에 있다(모두 crates/web/src/*.rs). 12.19: 전체 제품 모듈 경험 검사·`PRESERVED_LEGACY`·`CATALOG_FILES`·`machine_text.rs`(T4만)·C6/T5/M1/M2/LEGACY·`OfficialContent` 이행 완료. `residual-cleanup.spec.ts` :21 `seedResidualScanAccount`(support :1440)가 격리된 `residual_scan_*` 계정을 쓴다. 12.19는 check-helpers·a11y 게이트·워크플로·예산 helper를 바꾸지 않았다.
