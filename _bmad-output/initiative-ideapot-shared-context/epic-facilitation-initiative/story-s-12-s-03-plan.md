---
title: '한도와 자동화의 설정 표시: S-12의 정책 값, S-03의 자동 진행 상태'
type: 'feature'
ticket: '6'
created: '2026-12-06'
status: 'built'
baseline_revision: 'd3cd1e91fb8f4357a63ff3f4abcc24fecb58990f'
route: 'full'
route_source: 'auto'
risk: 'medium'
review: 'quick'
review_source: 'pinned'
lenses_ran: ['quick']
review_loop_iteration: 0
followup_review_recommended: false
context: ['/mnt/build/wt-ideapot-epic14/CONVENTIONS.md']
warnings: ['oversized']
deferred: []
---

<intent-contract>

## Intent

S-12에 자동화 한도의 정책(적용 단위·값·전문가 대상 질문 포함·재개 권한)이 없고 S-03에 설정 경로와 자동 진행의 현재 상태가 없어서, 구성원이 자동 질문을 켜기 전에 한도와 범위를 확인할 수 없다.

**Approach:** 배포의 버전 있는 설정에서 읽은 자동화 한도 정책을 읽기 전용 와이어 DTO 하나로 S-12 패널에 네 줄로 보인다. S-03의 자동 질문 영역에는 같은 값과 설정 경로, 자동 진행 상태(시작 전·진행 중·소진) 줄을 더한다. 기존의 잔여·소진·재개 표시는 그대로 둔다.

**"버전 있는 설정"의 읽기:** 아키텍처 Consistency Conventions의 설정 항, OQ-4, pilot-readiness P2가 말하는 배포의 버전 있는 설정은 서버가 세션을 열 때 실제로 적용하는 `IDEAPOT_QUESTION_LIMIT`(데모 값 10, 코드에 고정하지 않음)다. 정책 값은 `AppState.ai_question_limit` 한 출처에서 온다. 새 ledger 정책 stream, 실행 중 정책 변경 명령, 정책을 바꾸는 화면은 만들지 않는다.

## Boundaries & Constraints

**Always:**
- S-12와 S-03은 같은 서버 함수 `read_automation_limit_policy`로 읽어 같은 값을 보인다. 세션의 `question_limit`(관리자 CLI로 올릴 수 있다)을 정책 값으로 보이지 않는다.
- 읽기는 사람 주체이고 사안 결정 권한이 있을 때만 허용한다. 없는 사안과 권한 없는 사안은 같은 `NotFound`다. 세션 읽기 포트를 쓰지 않으므로 다른 구성원의 세션 잔여·소진·존재는 S-12에 나오지 않는다(EXPERIENCE `permission-panel`).
- 사용자 문장은 `Msg` 카탈로그에 en·ko로 더하고 번호는 뒤에만 붙인다. 잔여 줄, 소진·일시정지 문장, 재개 버튼, run 상태 줄과 그 시험은 그대로다.
- 미설정(`None`)은 "설정 안 됨"으로 보인다. 자동 진행 상태는 세션 와이어 하나에서 정한다.

**Never:**
- 도메인 이벤트·저장소·conformance 변경, `topic_frame.rs`의 읽기 기계 변경, `AiSessionWire`·`SharingPolicyWire` 모양 변경.
- 새 계약 이름의 `data-component`(EXPERIENCE.md 구성요소 표와 `NAMED_COMPONENT_SCREENS`는 그대로). 기존 e2e의 `questionLimit` 가정 변경. 호스티드 CI 실행.

## I/O & Edge-Case Matrix

| 시나리오 | 입력 / 상태 | 기대 동작 | 오류 처리 |
|---|---|---|---|
| S-12 정책 | 멤버가 설정을 엶, 배포 값 `Some(n)` | 자동화 한도 패널에 적용 단위·값 `n`·전문가 대상 질문 포함·재개 권한의 네 줄 | 없음 |
| S-12 미설정 | 배포 값 `None` | 값 줄이 "설정 안 됨: 세션을 열 수 없다" | 없음 |
| S-12·S-03 일치 | 같은 멤버가 두 화면을 엶 | 두 화면의 값이 같다 | 없음 |
| S-03 세션 없음 | 세션이 없는 패널 | 설정 경로만 보이고 상태 줄과 값 줄은 없다 | 없음 |
| S-03 시작 전 | 세션 있음, 활성 run 없음, 예산이 남음 | 자동 진행 "시작 전" | 없음 |
| S-03 진행 중 | run이 `generating` 또는 `waiting_for_answer` | "진행 중" | 없음 |
| S-03 소진 | `remaining == 0`, 일시정지, 또는 마지막 run이 `exhausted` | "소진" | 없음 |
| S-12 권한 없음 | 비멤버, 없는 사안, 비인간 주체 | 같은 `not found`(비인간은 `denied`), 패널은 실패 문장 | 코드 거절 |
| 타인 잔여 | 두 사용자가 각자 세션을 가짐 | S-12에 어느 누구의 잔여도 보이지 않는다 | 없음 |

</intent-contract>

## Code Map

- `crates/wire/src/lib.rs` -- 새 `AutomationLimitPolicyWire { question_limit: Option<u32> }`(없을 때 `null`). `crates/wire/tests/envelope_round_trip.rs`에 왕복 시험.
- `crates/application/src/services/automation_policy.rs` (새) -- `read_automation_limit_policy(access, principal, topic_id, question_limit)`. 판정은 `services/sharing_policy.rs`의 `human_id`·`member_snapshot`과 같다(비인간 `Denied`, 없음·비멤버 `NotFound`). `crates/application/src/lib.rs`에서 내보낸다.
- `crates/web/src/automation_policy.rs` (새) -- `#[server(endpoint = "read_automation_limit_policy")]`(패턴 `crates/web/src/sharing_policy.rs:25–40`)과 정책의 줄을 만드는 순수 함수. 화면은 프레임이 소유한 읽기 `TopicFrameState.automation_policy`에서 값을 얻는다.
- `crates/web/src/settings_area.rs` -- `SettingsBody`의 공유 패널 뒤에 `AutomationPolicyPanel`(`PermissionPanel id="settings-automation"`, 네 줄, note). 읽는 중·실패 문장.
- `crates/web/src/automatic_questions.rs` -- `AutomaticQuestions(topic_id)`: 세션 없는 분기에 설정 경로, 세션 있는 분기 머리에 상태 줄(`data-component="automatic-progress"`, `data-automatic-progress="before_start|in_progress|exhausted"`)·정책 값 줄·설정 경로. 분류 순수 함수는 `active_run`(`:144`)이면 진행 중, `private_facilitator::budget_stop`(`:51`)이 `Some`이거나 마지막 run이 `Exhausted`면 소진, 아니면 시작 전. 설정 경로는 `topic_links::go_in_app`으로 `/topics/{topic_id}/sharing-settings#settings-automation-heading`에 가는 조작이다.
- `crates/web/src/machine_text.rs` -- 새 DOM 선택자 상수(`rsx!` 밖에서 완전 한정).
- `crates/web/src/i18n.rs`, `crates/web/src/i18n/en.rs`, `crates/web/src/i18n/ko.rs` -- 새 `Msg`(번호는 2230 뒤).
- `e2e/playwright.config.ts` -- `testMatch`에 새 스펙. `e2e/automation-policy.spec.ts` (새), `e2e/support.ts`(선택자·도우미), `README.md`(e2e 목록). 설정 화면 도우미는 `e2e/support.ts:5753`의 `openSettings`.
- 바꾸지 않는 것: `topic_frame.rs`의 잠금·거절 기계(`FrameRead`·`PanelRead`·latch 목록), `private_facilitator.rs`의 `SessionBlock`·`budget_stop`, 도메인·어댑터·conformance, `xtask/src/experience.rs`.

## Tasks & Acceptance

- [x] `crates/wire/src/lib.rs`, `crates/wire/tests/envelope_round_trip.rs` -- `AutomationLimitPolicyWire`와 왕복 시험 -- 값과 `null`이 그대로 오간다.
- [x] `crates/application/src/services/automation_policy.rs`, `crates/application/src/lib.rs`, `crates/application/tests/automation_policy.rs` -- 권한 판정이 있는 읽기 -- 값 전달(`Some`·`None`), 비멤버·없는 사안 `NotFound`, 비인간 `Denied`를 시험으로 고정한다.
- [x] `crates/server/tests/automation_policy_access.rs` -- 진짜 `AppState`로 엔드포인트 검증(`ai_question_limit: Some(7)` → 7, `None` → `null`, 비멤버 거절; 패턴 `crates/server/tests/ai_input_budget_config.rs`).
- [x] `crates/web/src/automation_policy.rs`, `crates/web/src/settings_area.rs`, `crates/web/src/settings_area/tests.rs` -- S-12의 자동화 한도 패널 -- 네 줄, 미설정, 읽는 중·실패를 시험으로 고정한다.
- [x] `crates/web/src/automatic_questions.rs`와 그 시험 -- S-03의 상태 줄·정책 값 줄·설정 경로 -- 행렬의 S-03 행을 시험으로 덮고 기존 잔여 줄 시험(`private_facilitator.rs` `the_budget_line_stands_alone_with_its_note`)은 그대로 통과한다.
- [x] `crates/web/src/i18n.rs`, `crates/web/src/i18n/en.rs`, `crates/web/src/i18n/ko.rs`, `crates/web/src/machine_text.rs` -- 카탈로그 문장과 선택자 -- en·ko가 모두 있고 `Msg::EXAMPLES` 순서 시험을 통과한다.
- [x] `e2e/automation-policy.spec.ts`, `e2e/playwright.config.ts`, `e2e/support.ts`, `README.md` -- 두 사용자 브라우저 시험 -- 두 사용자의 S-12, S-03의 세 상태, 설정 경로, 값 일치, 타인 잔여 없음.
- [x] 행렬 행마다 그 행을 확인하는 시험이 등록되어 실행되게 한다.

**Acceptance Criteria:**
- Given 배포 값이 `n`인 배포, when 구성원이 S-12를 열면, then 자동화 한도 패널에 적용 단위·값 `n`·전문가 대상 질문 포함·재개 권한이 읽기로 보인다.
- Given 같은 배포, when 구성원이 S-03을 열면, then S-12와 같은 값과 설정 경로가 보이고 경로가 그 사안의 S-12 패널으로 간다.
- Given 두 사용자가 각자 세션을 가진 사안, when 한 사용자가 S-12를 열면, then 다른 사용자의 잔여·소진·세션 존재는 보이지 않는다.
- Given 바꾼 뒤의 S-03, when 세션이 있으면, then 잔여 줄·소진·재개 표시는 이전과 같다.

## Implementation Notes

- **정책 읽기의 소재(구현 중 결정)**: 처음 설계한 화면별 `use_resource` 직접 읽기는 SSR 시험에서 서버 함수를 불러 `app_state must be initialized`로 죽었고, 서버 렌더에서 요청을 내는 것도 프레임의 다른 읽기와 달랐다. 그래서 개인 알림 설정 읽기(`NotificationRead`)와 같은 모양의 프레임 소유 읽기 `AutomationPolicyRead`를 `topic_frame.rs`에 두었다. 잠금·거절 기계 바깥의 읽기라 `FrameRead` 열거와 latch 목록은 바꾸지 않았다(그 시험의 "열세 읽기" 고정도 그대로다). `SettingsArea`와 `AutomaticQuestions`가 `automation_active`를 켜고, 시험은 `FrameReads.automation_policy`·`automation_policy_failed`로 값을 준다.
- **설정 경로는 링크가 아니라 조작(구현 중 결정)**: 개인 패널은 기록 식별자를 HTML에 싣지 않는다는 계약 시험(`the_panel_never_carries_a_record_identifier`) 때문에 사안 id가 든 `href`를 패널에 그릴 수 없었다. 경로는 `topic_links::go_in_app`으로 라우터를 옮기는 `ActionControl`(`id="automatic-settings"`)이고 주소는 클로저 안에만 있다. 패널의 조작 수 계약 시험은 다섯에서 여섯으로 바뀌었다(새 조작 하나).
- 그 밖에 계획이 이름 붙이지 않은 것: `PanelRow`의 선택 필드 `id`·`limit`(값 줄에 `data-limit`·`data-question-limit`), `Msg::AutomationLoading`(다른 읽기 화면 시험과 문장이 겹치지 않게), 서버 시험을 둘로 나눔(`init_app_state`가 `OnceLock`이라 `Some(7)`과 `None`을 한 파일에서 못 본다; `automation_policy_access.rs`, `automation_policy_unset_access.rs`).

## Plan Change Log

## Review Triage Log

### 2026-12-06 — Review pass
- verdicts: 4 findings — high 0, medium 1, low 3, false 0, maybe-false 0
- findings:
  - `[low]` `[reject]` 설정 경로 조작에 `stays_in_simple`이 없어 단순 보기가 개인 패널의 설정 경로를 가린다(`crates/web/src/automatic_questions.rs`) — 사실이지만 단순 보기의 계약이다: `e2e/work-mode.spec.ts:94`가 단순 보기의 개인 패널에 쓰기 조작이 없음(`writeControls(privatePanel)`이 빈 목록)을 고정하고 전체 작업으로 돌아가면 조작이 돌아온다. 패치로 `stays_in_simple: true`를 줬다가 브라우저 회귀 시험이 잡아내 되돌렸다. 대신 단위 시험 `in_the_simple_view_the_private_panel_keeps_no_settings_control`이 단순 보기에서 그 조작이 없고 전체 작업에서 돌아옴을 고정한다.
  - `[low]` `[reject]` 정책을 한 번 읽은 뒤 실패한 다시 읽기가 옛 값을 최신인 것처럼 보인다(`crates/web/src/settings_area.rs`, `crates/web/src/routes.rs`의 최신성 집계) — 사실이지만 배포 설정은 프로세스 동안 바뀌지 않아 마지막 성공 값이 여전히 옳고, 접근을 잃으면 공유 정책 읽기가 프레임을 잠가 거절 화면이 내용을 대신한다. "이전 읽기" 문장과 헤더 최신성 집계를 더하는 일은 직접 수정보다 커서 기각하고 잔여 위험으로 적었다.
  - `[medium]` `[patch]` 닫힌 개인 패널도 내용을 마운트한 채 두므로 사안을 열 때마다 `read_automation_limit_policy` 요청이 나간다(`crates/web/src/automatic_questions.rs`의 effect) — 확인: S-03도 S-12도 열지 않은 사안 방문마다 요청 하나가 늘어 프레임의 게으른 읽기 규칙과 다르다. 고침: `TopicContext::assistant`가 참일 때만 `automation_active`를 켜고, 회귀 시험 `the_read_starts_only_while_the_private_panel_is_open`을 더했다.
  - `[low]` `[patch]` `stopAutomatic` 도우미가 `waitForResponse`가 끝난 뒤 응답 본문을 읽는다(`e2e/support.ts`) — 확인: e2e 규칙은 본문을 predicate 안에서만 읽게 한다. 고침: `responseText`로 고쳤다.

## Design Notes

- **S-12 네 줄의 값.** 적용 단위: "Each member's own private AI session; every model call spends one of it." 값: `n` questions per session, 없으면 "Not set: a private AI session cannot be opened." 전문가 대상 질문: "Included: a request to an expert spends one of the session's questions." 재개 권한: "After an administrator raises the limit, the session's owner resumes it explicitly; nothing resumes by itself." 세 줄은 사용자 결정(2026-10-31, 2026-11-12, D61)을 적은 카탈로그 문장이고 값 줄만 설정에서 온다.
- **S-03 상태 분류.** 활성 run(`generating`·`waiting_for_answer`)이 있으면 진행 중. 그 밖에서 `budget_stop`이 `Some`(남은 질문 0 또는 재개 전 일시정지)이거나 마지막 run이 `exhausted`이면 소진. 아니면 시작 전. 정지·중단·완료된 run은 시작 전으로 세는데 새 명시 시작을 막지 않기 때문이다.
- **값을 바꾼 배포에서의 브라우저 시험.** 스펙은 기댓값을 세션 와이어의 `question_limit`(서버가 세션을 열 때 적용한 설정 값)에서 얻어 S-12·S-03와 비교한다. 로컬 증거 실행은 두 번: 기본 배포(10)와 `IDEAPOT_QUESTION_LIMIT=6`으로 바꾼 배포. 스펙 어디에도 10을 적지 않는다.
- 14.9 계획(`story-untitled-9-plan.md`)의 이름 계약과 `automatic_questions.rs`의 `data-component`·`status_attr`·`status_text`를 그대로 쓴다.
- **이름 계약(모든 조각이 같은 이름을 쓴다).**
  - 와이어·서버: `AutomationLimitPolicyWire { question_limit: Option<u32> }`(필드는 없을 때 `null`). 서버 함수 엔드포인트 `read_automation_limit_policy`, 인자 `topic_id`(문자열). 애플리케이션 함수 `read_automation_limit_policy(access, principal, topic_id, question_limit)`, 오류 `AutomationPolicyError { Unauthenticated, NotFound, Denied, Storage }`.
  - S-12 DOM: 패널 `id="settings-automation"`, 제목 `id="settings-automation-heading"`, 네 줄의 id `settings-automation-unit`·`settings-automation-limit`·`settings-automation-expert`·`settings-automation-resume`, 값 줄에 `data-limit="set"|"unset"`와 `data-question-limit="<n>"`(설정된 때만).
  - S-03 DOM: 상태 줄 `data-component="automatic-progress"`에 `data-automatic-progress="before_start"|"in_progress"|"exhausted"`, 값 줄 `data-component="automatic-limit"`에 같은 `data-limit`·`data-question-limit`, 설정 경로는 `data-component="automatic-settings-link"`인 `p`가 감싼 조작 `id="automatic-settings"`(라우터로 `/topics/{topic_id}/sharing-settings#settings-automation-heading`에 간다; 패널 표시에는 주소가 없다). 세션이 없을 때도 설정 경로는 있다.
  - 웹 순수 함수: `automation_policy.rs`의 `policy_rows(&AutomationLimitPolicyWire) -> Vec<(Msg, Msg)>`, `automatic_questions.rs`의 `AutomaticProgress { BeforeStart, InProgress, Exhausted }`와 `automatic_progress(&AiSessionWire) -> AutomaticProgress`.
  - 프레임 읽기: `AutomationPolicyRead { resource, state, active }`(`policy()`·`failed()`·`status()`), `use_automation_policy_read(topic_id, reload, active)`와 `_from`, `TopicFrameState.automation_policy`·`automation_active`, 시험 지원 `FrameReads.automation_policy`·`automation_policy_failed`, 라우터 이동 `topic_links::go_in_app`.

## Verification

- `cargo test --locked -p ideapot-application --test automation_policy` -- expected: 권한과 값 전달이 통과한다.
- `cargo test --locked -p ideapot-server --test automation_policy_access` -- expected: 엔드포인트 값이 통과한다.
- `cargo test --locked -p ideapot-web --features server --lib settings_area`와 `automatic_questions`, `cargo xtask experience-check`, `npm --prefix e2e run check:helpers` -- expected: 모두 통과한다.
- `cargo clippy --locked --workspace --all-targets --features ideapot-adapters/pg -- -D warnings`, `cargo test --locked --workspace`, `cargo fmt --all --check` -- expected: 모두 통과한다.
- `e2e/automation-policy.spec.ts`를 로컬 PG·Turso Compose에서, 기본 배포와 `IDEAPOT_QUESTION_LIMIT=6` 배포에서 -- expected: 두 화면의 값이 같고 세 상태가 구분되고 타인 잔여가 보이지 않는다.

## Auto Run Result

Status: built

### 구현 요약

- S-12에 배포의 자동화 한도 정책을 읽기 전용 패널로 더했다: 적용 단위, 값, 전문가 대상 질문 포함, 재개 권한의 네 줄. 값은 서버가 세션을 열 때 적용하는 배포 설정(`IDEAPOT_QUESTION_LIMIT`, `AppState.ai_question_limit`)에서 오고 나머지 세 줄은 사용자 결정을 적은 카탈로그 문장이다.
- S-03의 자동 질문 영역에 자동 진행 상태 줄(시작 전·진행 중·소진), 같은 정책 값 줄, 설정 경로 조작을 더했다. 기존 잔여 줄·소진·일시정지·재개 표시는 그대로다.
- 두 화면은 프레임이 소유한 읽기 하나(`AutomationPolicyRead`, 서버 함수 `read_automation_limit_policy`)로 같은 값을 읽는다. 읽기는 사람 주체이고 사안 결정 권한이 있을 때만 허용되고 세션을 읽지 않으므로 다른 구성원의 잔여는 나오지 않는다.
- 도메인·저장소·conformance는 바꾸지 않았다.

### 변경 파일

- 와이어: `crates/wire/src/lib.rs`(`AutomationLimitPolicyWire`), `crates/wire/tests/envelope_round_trip.rs`.
- 애플리케이션: `crates/application/src/services/automation_policy.rs`(새), `crates/application/src/lib.rs`, `crates/application/src/services/mod.rs`, `crates/application/tests/automation_policy.rs`(새).
- 서버 시험: `crates/server/tests/automation_policy_access.rs`, `crates/server/tests/automation_policy_unset_access.rs`(새).
- 웹: `crates/web/src/automation_policy.rs`(새), `crates/web/src/settings_area.rs`와 `crates/web/src/settings_area/tests.rs`, `crates/web/src/automatic_questions.rs`, `crates/web/src/topic_frame.rs`(`AutomationPolicyRead`), `crates/web/src/routes.rs`, `crates/web/src/test_support.rs`, `crates/web/src/topic_links.rs`(`go_in_app`), `crates/web/src/permission_panel.rs`(`PanelRow`의 `id`·`limit`), `crates/web/src/private_facilitator.rs`(조작 수 계약 시험), `crates/web/src/lib.rs`, `crates/web/src/machine_text.rs`, `crates/web/src/i18n.rs`, `crates/web/src/i18n/{en,ko}.rs`(2231–2249).
- e2e·문서: `e2e/automation-policy.spec.ts`(새), `e2e/playwright.config.ts`, `e2e/support.ts`, `README.md`, 이 계획 파일.

### 리뷰 결과

- Quick 렌즈 4건: 중간 1, 낮음 3. 패치 2건(중간 — 닫힌 패널에서 정책 읽기가 시작되던 것; 낮음 — e2e 도우미의 본문 읽기). 기각 2건(낮음 — 단순 보기가 설정 경로 조작을 가리는 것은 단순 보기의 계약이라 패치를 되돌림; 실패한 다시 읽기 뒤 옛 값 표시). 패치한 등급별 건수: medium 1, low 1.
- 연기한 항목: 없음(`deferred: []`).
- 렌즈 밖에서 게이트와 브라우저 시험이 찾아 고친 것: 컴파일 오류 셋, `rsx!` 안의 `machine_text` 사용(M1), SSR 시험을 죽이던 화면별 직접 서버 읽기(프레임 읽기로 바꿈), 스펙의 계정 시드 순서(시드의 처리 승인은 그 시드의 사안에만 든다).

### 후속 리뷰 권고

false — 패치한 항목은 high 없이 medium 1건, low 2건이다.

### 수행한 검증

- 최종 나무에서 `clippy --workspace --all-targets --features ideapot-adapters/pg -- -D warnings`, wasm clippy, `cargo test --workspace`, server·daemon·cli 빌드와 wasm 빌드, application·application-callers·server-jobs·policy-app·policy-server·웹(progress·ask·private·check·wording·claim·automatic·policy·settings·frame)·i18n·experience·helper 게이트, `cargo fmt --check` 통과. 웹 패치 뒤에는 웹 게이트와 웹 라이브러리 시험 전체(1371개)를 다시 돌렸다. 기록은 `/mnt/build/ideapot-epic14.6-evidence/scoped-summary.tsv`(`-full`·`-patch`·`-final2` 행)와 `web-lib-final.log`.
- `cargo xtask verify`(ALL GUARDS PASSED), `cargo xtask check-license-headers`(PASS).
- 행렬 아홉 행 모두를 확인하는 시험이 실행되어 통과했다(애플리케이션 3, 서버 2, 웹 설정 패널 4, 웹 자동 질문 영역 6).
- 브라우저(최종 나무에서 빌드한 런타임 `ideapot-ep14p6-auto-*`, 로컬 Compose): `e2e/automation-policy.spec.ts`가 기본 배포와 `IDEAPOT_QUESTION_LIMIT=6`으로 바꾼 배포에서 PostgreSQL·Turso 모두 통과하고, 증거 로그의 배포 값이 각각 10과 6이다(`fb-default3/`, `fb-limit6c/`). `sharing-defaults` Playwright 프로젝트가 두 저장소에서 2건씩 통과한다(`fb-sharing3/`). 개인 세션 스펙 42개와 `experience-gate.spec.ts`·`automation-policy.spec.ts`의 회귀 실행이 PostgreSQL 143통과·0실패, Turso 143통과·0실패다(`fb-regression/`). 기록은 `/mnt/build/ideapot-epic14.6-evidence/`의 각 디렉터리(`browser-summary.tsv`, `pg.log`, `turso.log`).

### 잔여 위험

- 정책을 한 번 읽은 뒤 실패한 다시 읽기는 옛 값을 그대로 보이고 "이전 읽기" 문장이 없다. 배포 설정은 프로세스 동안 바뀌지 않아 그 값은 여전히 옳다.
- 단순 보기에서는 개인 패널의 설정 경로 조작이 다른 조작과 함께 숨겨진다(단순 보기의 계약). 전체 작업으로 돌아가면 돌아온다.
- 실제 모델과 실사용 확인은 14.10의 몫이고, 호스티드 CI는 돌리지 않았다. 로컬 검증이 CI와 같은 명령을 따랐을 뿐이다.
