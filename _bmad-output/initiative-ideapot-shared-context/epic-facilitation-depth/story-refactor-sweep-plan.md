---
title: 'Refactor sweep(에픽 4 정리)'
type: 'refactor'
ticket: '10'
created: '2026-11-01'
status: 'built'
baseline_revision: '242eb7e82a02c5bbb6290c4624388c9c915ebf3a'
route: 'one-shot'
route_source: 'auto'
risk: 'low'
review: 'quick'
review_source: 'pinned'
lenses_ran: []
review_loop_iteration: 0
followup_review_recommended: false
context:
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-facilitation-depth/epic-facilitation-depth.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-inputs-and-change/story-refactor-sweep-plan.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/deferred-work.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-facilitation-depth/story-attention-list-plan.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-facilitation-depth/story-individualized-questions-plan.md'
warnings: []
deferred: []
---

<intent-contract>

## Intent

**Problem:** 에픽 4(4.1–4.9) 동안 정리가 미뤄졌다. 새 e2e spec 다섯 개(`expert-request`·`expert-response`·`attention-list`·`breadth-depth`·`individualized-questions`)가 같은 helper(로그인·CLI 실행·누출 검사·SSE probe·S-03 locator·반영 읽기 snapshot 수집)를 바이트 단위로 복사했고, `support.ts` 안에도 같은 함수 두 벌(`disclosedForm`/`form`)이 있다. application에는 사용자 입력 한 줄 검증의 복사본(4.8 영역 이름·4.9 채택 질문), 테스트 편의를 위한 이해 확인 진입점 두 개(`handle_understanding`/`handle_understanding_with_sessions`), 세 관심사(항목 도출·읽기 조율·개인 설정 명령)가 섞인 1806줄 `services/attention.rs`, 4.6 cutover 뒤 낡은 모듈 doc 주석, README의 낡은 spec 서수 문장이 남아 있다.

**Approach:** 시작 시점(HEAD `af12583`)의 4.1–4.9 plan Review Triage Log·Implementation Notes, `deferred-work.md`, 코드 검사로 후보를 모으고, 동작·바이트·권한·wire·이벤트·golden을 바꾸지 않는 정리만 낮은 위험 순으로 12개 한다. 같은 helper는 복사본이 바이트 단위로 같음(md5 그룹, 아래 표)을 확인한 spec에서만 옮긴다. 동작 변경·migration·wire/DTO·제품 결정이 필요한 항목은 이유와 함께 deferred로 남긴다.

## Boundaries & Constraints

**Always:**

- 정리만 한다: 관측 동작·HTTP 응답·DOM·SSE·이벤트 바이트·ledger·idempotency digest·오류 문구·PG/Turso 읽기 수가 같다.
- 각 항목 뒤 해당 crate를 `cargo check`(또는 e2e는 `--list`)로 컴파일 확인하고 다음 항목으로 간다. 항목은 독립이며 순서대로 한다.
- e2e helper는 아래 "옮길 helper" 표에 적은 spec의 복사본만 옮긴다. 옮긴 뒤 spec의 `test(...)` 이름·순서·단정(`expect`)·대기·timeout은 한 글자도 바꾸지 않는다(호출부 식별자만 바뀔 수 있음). 쓰지 않게 된 import·type·`declare global` 항목은 지운다.
- 공개 API 재노출(`crates/application/src/lib.rs`)의 이름은 항목 10의 의도된 시그니처 변경을 빼고 그대로다.
- 정리 뒤 fmt·clippy(-D warnings)·workspace test·conformance·라이선스 gate와 RustFS를 쓰는 PG·Turso compose e2e가 통과한다.
- `deferred-work.md`에 해결 표시와 이번에 범위 밖으로 둔 항목을 남긴다.

**Never:**

- 새 기능, migration, 새/변경 persisted 이벤트, golden 변경, wire/DTO·서버 함수 시그니처 변경, 제품 결정이 필요한 변경.
- 새 `#[allow(...)]`(기존 것을 옮기는 것도 같은 줄 그대로만), 새 테스트 추가·삭제(테스트 수 불변), 기존 단정의 수정·약화.
- 동작이 다른 helper를 억지로 합치기(대기 조건·반환 모양·단정이 다른 `setup`·`ask`·`sendRequest`·`runCheck`·`commit`·`ready` 등).
- PG 전역 advisory lock을 잡는 읽기의 수를 늘리는 변경(attention의 topic당 snapshot 1회 + 가벼운 읽기 1회 유지).
- `.env*`, `_bmad-output/initiative-ideapot-shared-context/walkthrough-spike-2-1-turso-tracer/` 수정.

## I/O & Edge-Case Matrix

| Scenario | Input / State | Expected | Error |
|---|---|---|---|
| 같은 e2e helper | 표의 spec 복사본(바이트 동일) | `e2e/support.ts` 한 곳으로 이동, spec은 import, 테스트 이름·단정 동일 | 없음 |
| 거의 같은 helper | 이름·전역 변수명만 다른 SSE probe, endpoint·버튼·surface만 다른 snapshot 수집 | 매개변수화한 공용 함수 하나, 전역 이름은 공용 하나 | 없음 |
| 다른 helper | 반환 모양·대기·단정이 다른 복사본(`setup`, breadth-depth `ask`, expert-request `ask`, `live-updates` probe의 `navigator.onLine`) | 그대로 둔다 | 없음 |
| 한 줄 입력 검증 | 영역 이름·채택 질문(빈 값·제어 문자·길이 초과) | 같은 순서·같은 문구로 같은 `Invalid` | 기존 문구 그대로 |
| 이해 확인 진입점 | 테스트(`sessions: None`)·웹(`Some`) | 진입점 하나, 같은 batch·같은 결과 | 없음 |
| attention 분할 | 같은 함수 본문을 하위 모듈로 이동 | 목록·key·순서·position·읽기 수 동일 | 없음 |
| 문서·주석 | README 서수·`pg_access_upgrade` 문장, 낡은 모듈 doc | 사실과 맞는 문장 | 없음 |

</intent-contract>

## Code Map

- `e2e/support.ts` -- 공용 helper가 모이는 곳(현재 `disclosedForm`·`form`·`expectTopicVersionOf`·`ready`·`commit`)
- `e2e/{expert-request,expert-response,attention-list,breadth-depth,individualized-questions}.spec.ts` -- 에픽 4 spec, helper 복사본의 주 출처
- `e2e/{answer-reuse,facilitation-mode,live-updates,kf2-demo,sharing,sharing-defaults,consensus,alignment-stance}.spec.ts` -- 같은 복사본을 가진 기존 spec(표에 적힌 helper만)
- `e2e/{ai-stale,answer-reuse,invariant-impact,objection,objection-ai,s07-reasons,withdrawal}.spec.ts` -- `disclosedForm` import 7곳
- `crates/application/src/services/breadth_depth.rs`(`validate_areas`), `services/key_questions.rs`(`validate_selections`), `services/mod.rs` -- 한 줄 입력 검증
- `crates/application/src/services/sharing.rs:52`(`handle` 복사본), `services/workbench.rs:421`(`pub(crate) fn handle`)
- `crates/application/src/services/understanding.rs:435-481`(`UnderstandingReads`, `handle_understanding`, `handle_understanding_with_sessions`)과 호출부 22곳: `crates/web/src/understanding.rs`(1), `crates/adapters/tests/{pg_agreement(2), pg_context_change(2), pg_understanding(5)}.rs`, `crates/application/tests/{agreement, attention, context_change, expert_exchange, individualized_questions(2), objection(2), objection_impact, reuse_candidates(2), sharing_policy, understanding}.rs`
- `crates/application/src/services/attention.rs`(1806줄) → `services/attention/{mod.rs, items.rs, settings.rs, pinned.rs}`
- `crates/application/src/services/expert_request_delivery.rs:1-7`(모듈 doc), `crates/application/src/testkit/conformance/persistence.rs:5885-5887`(`expert_request_delivery_reads` doc)
- `README.md:352-353, 1388, 1457, 1464, 1640`
- `_bmad-output/initiative-ideapot-shared-context/deferred-work.md`

## Tasks & Acceptance

**Execution (낮은 위험 순):**

- [ ] 1. README 문장 정리(문서만). (a) `README.md:352-353` "`pg_access_upgrade` creates a schema in the database that `PGDATABASE` selects" → "`pg_access_upgrade` creates a schema in the database `DATABASE_URL` names (or the one `PGDATABASE` selects when the URL omits it), so point it at a database the role owns."(테스트는 `DATABASE_URL`을 `PgConnectOptions::from_str`로 읽는다, `crates/adapters/tests/pg_access_upgrade.rs:135`). (b) 낡은 서수 문장 네 개를 서수 없이 바꾼다: `:1388` "is the eighth configured Playwright specification." → "is a configured Playwright specification.", `:1457` "tenth", `:1464` "ninth"도 같게, `:1640` "is one of ten configured Playwright specifications." → "is a configured Playwright specification."(설정은 29개; `:848` "29 spec files"·`:874` "28 baseline"은 맞으므로 그대로). 증명: 문서만 바뀜(`git diff --stat`에 README만).
- [ ] 2. 낡은 doc 주석(주석만). (a) `crates/application/src/services/expert_request_delivery.rs` 모듈 doc(1-7행)은 4.5의 `expert_requests_addressed_to` 시절 문장이다. 지금 모듈은 `candidates`·`member_handles`·`incoming_reflected`·`sent_reflected`를 갖고 port는 `expert_exchanges_for(topic, participant)`(그 사람이 요청자이거나 수신자인 발송 요청)다. 사실대로 고친다: 보내는 사람의 후보와 보낸 요청 목록(응답 포함), 받는 사람의 목록; 둘 다 당사자에게 이미 허용된 요청만 돌려주는 좁은 port 읽기에서 오며 원 비공개 세션은 열지 않고, 요청·응답 본문은 두 topic snapshot으로 두 번 판정된다. (b) `crates/application/src/testkit/conformance/persistence.rs:5885-5887` `expert_request_delivery_reads`의 doc("The narrow recipient reads return exactly the dispatched requests addressed to one recipient…")을 시나리오가 실제로 하는 것(당사자별 `expert_exchanges_for`가 세 backend에서 받은 요청과 보낸 요청을 발송 순서·본문까지 같게 돌려주고 다른 topic의 요청은 섞이지 않음; 본문 안 주석 146-148·221-222행 참고)으로 고친다. transcript 문자열·단정은 건드리지 않는다. 증명: 코드 토큰 변화 없음(`cargo check -p ideapot-application --all-targets`).
- [ ] 3. `support.ts`의 중복 `disclosedForm` 제거. `disclosedForm(root: Locator, name)`과 `form(scope: Page | Locator, name)`은 Locator 인자에서 같은 selector·같은 열기 동작이다(`"goto" in scope`가 거짓 → `scope.page()`). `disclosedForm`을 지우고 import를 바꾼다: `invariant-impact`·`objection`·`objection-ai`·`s07-reasons`·`withdrawal`은 `disclosedForm as form` → `form`; `answer-reuse`는 `disclosedForm, form` → `form`, 호출부 `disclosedForm(record, …)` → `form(record, …)`; `ai-stale`은 import `form`, 지역 변수 `const form = await disclosedForm(…)`(53·222행)를 `const target = await form(…)`로 바꾸고 그 블록의 사용처만 `target`으로(이름 가림 방지). 증명: 아래 e2e `--list` 동일, 해당 spec 단정 diff 없음.
- [ ] 4. SSE probe 공용화. `breadth-depth`·`expert-request`·`expert-response`·`individualized-questions`의 `probe`·`events`·`kinds`는 전역 이름(`depthProbe*`/`expertProbe*`/`responseProbe*`/`keyQuestionProbe*`)만 다르고, `expert-request`만 `lastEventId?` 인자(`token ? { "Last-Event-ID": token } : {}`; 없으면 `{}` = 헤더 없음과 같음)가 있다. `support.ts`에 `export type ProbeNotification`, `declare global { interface Window { sseProbeEvents: …; sseProbeAbort?: AbortController } }`, `export async function probe(page, lastEventId?: string)`(expert-request 본문, 전역 이름만 `sseProbe*`), `events(page)`, `kinds(page)`를 두고 네 spec의 복사본·`type Notification`·`declare global`의 probe 항목을 지운다. `live-updates.spec.ts`(`navigator.onLine` 조건이 다름, 테스트가 `window.probeEvents`를 직접 읽음)와 `objection.spec.ts`(다른 본문)는 그대로 둔다. 전역 이름을 새로 정해 `live-updates`의 `probeEvents` 선언과 겹치지 않게 한다. 증명: 네 spec의 `kinds(`/`events(` 호출부·단정 diff 없음, e2e 통과.
- [ ] 5. 반영 읽기 snapshot 수집 공용화. `consensus.spec.ts:327` `reloadAgreement`, `alignment-stance.spec.ts:294` `reloadUnderstanding(page, surface)`, `individualized-questions.spec.ts:618` `reloadUnderstanding(page)`는 같은 절차다(`page.on("response")`로 `ok` ∧ URL에 endpoint ∧ `response.json().catch(() => null)`의 `status === "ready"`를 cursor별 Map에 저장 → reload 버튼 클릭 → `expect.poll`로 surface의 `[data-reflected-cursor]` 값이 Map에 있을 때까지 → `finally`에서 `page.off`). `support.ts`에 `export async function reloadReflected<T>(page: Page, surface: Locator, button: string, endpoint: string): Promise<T>`(위 본문, 주석 "A read still in flight when the page closes rejects; that must not fail the test." 유지)를 두고, 세 spec은 같은 이름의 한 줄 특수화로 바꾼다(호출부 25곳 불변): consensus `reloadReflected<AgreementSnapshot>(page, panel(page), "Reload decision", "read_topic_agreement_reflected")`, alignment-stance `reloadReflected<UnderstandingSnapshot>(page, surface, "Reload understanding", "read_topic_understanding_reflected")`, individualized `reloadReflected<Understanding>(page, understanding(page), "Reload understanding", "read_topic_understanding_reflected")`. snapshot type은 각 spec에 남긴다. `invariant-impact`의 `reloadRead`(응답 하나를 기다림)는 다르므로 그대로. 증명: 세 spec 단정 diff 없음, e2e 통과.
- [ ] 6. 바이트 동일한 fixture·I/O helper를 `support.ts`로(본문 그대로 `export`): `signIn(page, handle, password)`(`setDefaultTimeout(15_000)`·exact label 판; attention-list, breadth-depth, expert-request, expert-response, individualized-questions — 다른 11개 spec의 `signIn`은 본문이 달라 그대로), `run(args)`(`execFileSync(process.env.IDEAPOT_CLI!, …)`; 위 다섯 + sharing-defaults; 각 spec의 시작 검사 `if (!cli …) throw`는 남김), `noLeaks(page, secrets)`(위 다섯 + live-updates, kf2-demo·sharing은 매개변수 이름만 다름 — 동기 `not.toContain`이라 kf2-demo의 설정된 `expect`와 결과 같음; sharing-defaults는 `dto` 인자가 있어 그대로), `replay(page, request, body)`(attention-list, breadth-depth, individualized-questions, sharing-defaults), `noUnderstanding(page)`(breadth-depth, expert-response), `register(directory, topic, title)`(expert-request, expert-response — 다른 spec의 `register`는 본문이 달라 그대로). 증명: e2e `--list` 동일, 해당 spec 단정 diff 없음.
- [ ] 7. S-03 비공개 패널 helper를 `support.ts`로(바이트 동일한 spec만): `privatePanel`(answer-reuse, attention-list, breadth-depth, expert-request, expert-response, facilitation-mode, individualized-questions), `askButton`(facilitation-mode 제외 6개 — facilitation-mode는 범위 없는 locator라 그대로), `questionInput`(answer-reuse, attention-list, breadth-depth, expert-request, expert-response), `remaining`(answer-reuse, attention-list, breadth-depth, expert-request, expert-response, facilitation-mode, individualized-questions), `openSession(page)`(attention-list, breadth-depth, expert-request, expert-response, individualized-questions; answer-reuse·facilitation-mode·partial-perspective판은 다름), `ask<S extends { remaining: number }>(page, question): Promise<{ session: S }>`(attention-list, expert-response만; breadth-depth는 반환 모양, expert-request는 payload 단정이 달라 그대로), `incomingRead<T>(page, topic, accept)`(expert-request, expert-response). 증명: e2e `--list` 동일, 단정 diff 없음.
- [ ] 8. 한 줄 사용자 입력 검증 공용화. `breadth_depth.rs::validate_areas`(36-52행)와 `key_questions.rs::validate_selections`(270-286행)는 trim → 빈 값 → `char::is_control` → `chars().count() > max` 순서가 같고 문구만 다르다. `services/mod.rs`(또는 같은 수준의 작은 `services/text.rs`)에 `pub(super) enum LineProblem { Empty, Control, TooLong }`와 `pub(super) fn one_line(text: &str, max_chars: usize) -> Result<&str, LineProblem>`(trim한 slice 반환)를 두고 두 곳이 자기 문구로 `match`한다("Name every area or remove it"/"Keep each area name on one line"/"Keep each area name to 80 characters or fewer", "Write each question you include"/"Keep each question on one line"/"Keep each question to 300 characters or fewer"). 개수 검사·정규화 중복·proposal 검사의 위치와 순서는 그대로. 모델 출력용 `proposal_text`(줄바꿈을 공백으로 바꿈)와 전문가 질문·답의 빈 값 검사는 규칙이 달라 그대로. 증명: `cargo test -p ideapot-application --test breadth_depth --test individualized_questions`(입력 검증 행이 같은 문구로 통과).
- [ ] 9. `sharing.rs:52`의 private `handle`(`workbench::handle`과 본문 동일)을 지우고 `use super::workbench::handle`로 바꾼다(호출부 8곳 불변). 증명: `cargo test -p ideapot-application --test sharing`.
- [ ] 10. 이해 확인 진입점 하나로(clean cutover). `handle_understanding`(sessions `None`으로 감싸는 래퍼)을 지우고 `handle_understanding_with_sessions`를 `handle_understanding(commit, reads: UnderstandingReads<'_>, ids, clock, principal, request)`로 이름을 바꾼다. 호출부 22곳(Code Map)을 `UnderstandingReads { reads: …, access: …, sessions: None }`(웹·`individualized_questions.rs`는 지금처럼 `Some(…)`)로 옮긴다. `lib.rs` 재노출은 `handle_understanding, UnderstandingReads`. 래퍼가 하던 일과 정확히 같아 batch·digest·결과가 같다. 증명: `cargo test -p ideapot-application`(understanding·agreement·objection·individualized_questions 등 기존 테스트 수·결과 동일), PG ignored `pg_understanding`·`pg_agreement`·`pg_context_change`.
- [ ] 11. `services/attention.rs`를 관심사별 하위 모듈로 기계적 분할(본문 수정 없음, 가시성만 `pub(super)`): `attention/mod.rs` — `SCHEMA_VERSION`·`DAY_MICROS`·`TOPIC_READ_ATTEMPTS`, `AttentionError`와 변환, `AttentionReadPorts`·`AttentionCommandPorts`·`AttentionService`, `human_id`, `read_reflected`·`read_topic`·`member_snapshot`·`read_topic_once`, `TopicResult`, 목록 조립용 `summaries`·`civil_date`·`category_wire`·`settings_wire`·`load_preferences`, `empty_workbench`, `pub use settings::{mark_attention_read, read_notification_settings, set_notification_settings}`; `attention/items.rs` — `Draft`·`item_key`·`link`·`member_name`·`conditional`·`claim_premise`·`TopicRead`(+impl)·`ExpertInputs`와 항목 도출 함수 전부(`expert_items`, `topic_event_after`, `understanding_item`, `claim_review_items`, `objection_items`, `statement_item`, `dispute_items`, `dissent_items`, `conditions_item`, `premise_items`, `condition_text`; 현재 167-1020행); `attention/settings.rs` — `delivery_wire`·`delivery_domain`·`command_key`·`record`·`delivery_tag`·`read_notification_settings`·`set_notification_settings`·`mark_attention_read`; `attention/pinned.rs` — `Pinned`·`PinnedSessions`와 port impl(현재 1674-1806행). `git mv`로 이력을 남기고 이동은 `git diff --color-moved`로 본문 동일함을 확인한다. `crates/application/src/lib.rs`의 `pub use services::attention::{…}`는 그대로 컴파일돼야 한다. 증명: `cargo test -p ideapot-application --test attention --test notifications`(읽기 수 `last == 2` 단정 포함), conformance `notification_preferences_stream`.
- [ ] 12. `deferred-work.md` 갱신: (a) 4.1 항목 "PG compose e2e intermittently fails one multi-user consensus step…"(125-127행)에 `resolved:` 줄로 4.3 항목(2026-10-31 원인 규명·`expectTopicVersionOf` 수정)을 가리키고, (b) `pg_access_upgrade` README 항목(100-102행)에 이 스토리에서 고친 것을 적고, (c) 아래 Design Notes "범위 밖(새로 기록)" 세 항목을 `source_plan: …/epic-facilitation-depth/story-refactor-sweep-plan.md`로 더한다. 기존 항목 문장은 지우지 않는다.

**Acceptance Criteria:**

- Given HEAD `af12583` 기준, when 12개 항목을 마치면, then `cargo fmt --check`, workspace clippy(pg·s3·extract, `-D warnings`), wasm32 clippy, `cargo test --workspace`, `cargo xtask conformance`(memory·PG·Turso), PG ignored suite, `cargo xtask verify`, 라이선스 deny·NOTICE diff, RustFS를 쓰는 PG·Turso compose e2e가 모두 통과한다.
- Given 같은 기준, when `git diff <baseline> --stat -- '*.hex' crates/domain/tests/golden/`를 보면, then 변경이 없다.
- Given 같은 기준, when 테스트 수를 세면, then workspace는 1172 passed(4.9 gate 값)로 같고, e2e는 stack마다 70 passed로 같으며 `npx playwright test --list` 출력(테스트 이름·파일·project)이 정리 전과 같다(새로 생기거나 사라진 e2e 테스트 이름 없음).
- Given 바뀐 e2e spec, when diff를 보면, then `test(` 줄·`expect(` 단정·timeout은 바뀌지 않고 helper 정의 삭제와 import·식별자 변경만 있다.
- Given 바뀐 Rust 코드, when diff를 보면, then 새 `#[allow]`·새 테스트·문구 변경·wire/이벤트 변경이 없다.

## Implementation Notes

12개 항목을 계획 순서대로 모두 했고, 건너뛴 항목은 없다. 동작·wire·이벤트·golden·오류 문구·테스트 수는 바뀌지 않았다.

1. README: `pg_access_upgrade` 문장(`DATABASE_URL`이 가리키는 database, URL에 없으면 `PGDATABASE`)과 서수 문장 네 개를 고쳤다.
2. doc 주석: `expert_request_delivery.rs` 모듈 doc과 conformance `expert_request_delivery_reads` doc을 현재 동작(`expert_exchanges_for`, 두 snapshot)에 맞췄다. 코드 토큰은 그대로다.
3. `support.ts`의 `disclosedForm`을 지우고 7개 spec이 `form`을 쓰게 했다. `ai-stale`의 지역 변수는 `target`으로 바꿨다.
4. SSE `probe`·`events`·`kinds`와 전역 `sseProbeEvents`/`sseProbeAbort`를 `support.ts`로 옮겼다. `live-updates`·`objection`은 그대로다.
5. `reloadReflected<T>(page, surface, button, endpoint)`를 `support.ts`에 두고 `consensus`·`alignment-stance`·`individualized-questions`는 같은 이름의 한 줄 특수화로 바꿨다(호출부 불변).
6. `signIn`·`run`·`noLeaks`·`replay`·`noUnderstanding`·`register`를 `support.ts`로 옮겼다. `register`는 본문의 `handles[0]`(두 spec 모두 `"tracer_owner"`)을 같은 리터럴로 바꿨다. `run`은 `process.env.IDEAPOT_CLI!`를 읽고 각 spec의 시작 검사는 남겼다.
7. `privatePanel`·`askButton`·`questionInput`·`remaining`·`openSession`·`ask<S>`·`incomingRead<T>`를 옮겼다. 계획 표와 달리 `facilitation-mode`의 `remaining`은 본문이 달라(md5 불일치) 그대로 두고, `privatePanel`만 가져온다. `ask`·`incomingRead`는 호출부를 바꾸지 않으려고 spec에 타입을 채운 한 줄 특수화를 둔다.
8. `services/mod.rs`에 `LineProblem`·`one_line`을 두고 `validate_areas`·`validate_selections`가 자기 문구로 `match`한다. 검사 순서와 문구는 같다.
9. `sharing.rs`의 private `handle`을 지우고 `workbench::handle`을 쓴다.
10. `handle_understanding_with_sessions`를 `handle_understanding`으로 합치고 호출부 20곳(adapters·application 테스트)과 웹·`individualized_questions.rs`를 옮겼다. `lib.rs`는 `UnderstandingReads`도 재노출한다.
11. `services/attention.rs`를 `attention/{mod,items,settings,pinned}.rs`로 나눴다. 이동 전후 줄 집합 비교에서 import 줄과 rustfmt가 다시 접은 함수 시그니처 두 개(`claim_review_items`·`objection_items`)만 달랐다. 가시성과 struct 필드만 `pub(super)`이고 `last == 2` 비용 단정 테스트는 그대로 통과한다. 이력을 위한 `git mv`는 staging 금지 지시로 쓰지 않았다.
12. `deferred-work.md`: 4.1 flake 항목과 `pg_access_upgrade` 항목에 `resolved:` 줄을 더하고 범위 밖 세 항목(`too_many_arguments`, `expert_requests`, `human_id` 평행 복사본)을 추가했다.

**검증(구현자 실행분).** `cargo fmt --check` ok; workspace clippy(pg·turso, `-D warnings`) ok; wasm32 clippy ok; `cargo check --workspace --all-targets --features ideapot-adapters/pg,ideapot-adapters/turso` ok; `cargo test -p ideapot-application` 482 passed(unit 36, 기존과 같음); `-p ideapot-web --features server`·`-p ideapot-server --features server` 실패 없음. e2e `--list`는 정리 전후 70 tests / 29 files로 이름·project가 같고(줄·열 번호 제외), 타입 검사(임시 `tsc`)는 기존 `Promise.withResolvers` lib 오류 하나를 빼고 통과한다. PG compose e2e(RustFS 포함) 70 passed. `*.hex`·golden 변경 없음, 새 `#[allow]`·`test(`/`expect(` 줄 추가 없음. PG ignored suite(`pg_understanding`·`pg_agreement`·`pg_context_change`)는 컴파일만 확인했고 실행은 repo-wide gate에서 한다.

## Plan Change Log

## Review Triage Log

### 2026-11-01 - Review pass (haiku-5.5 reviewer)
- verdicts: 3 findings - high 0, medium 0, low 3. 동작 보존 점검(검증기 순서·메시지, `handle_understanding` 호출부, `attention` 코드 이동, `support.ts` 이동 helper)에서 결함 없음.
  - `[low]` `[patch]` `breadth-depth`/`expert-response` spec 끝에 `noUnderstanding` helper 이동 후 남은 고아 doc 주석. 삭제. 반영.
  - `[low]` `[patch]` README의 `DATABASE_URL` 테스트 목록에서 `seed_rerun`이 빠졌다. 원래 위치에 복원. 반영.
  - `[low]` `[patch]` 계획의 `handle_understanding` 호출부 수 23곳 → 22곳. 정정. 반영.

## Design Notes

**범위를 정한 방법.** 4.1–4.9 plan의 Review Triage Log·Implementation Notes에서 `[defer]`·남은 `[low]`·"후속"·"중복"·"inline" 메모를 모으고, `deferred-work.md`의 에픽 4 항목과 오래된 순수 정리 항목을 분류했으며, 코드에서 후보 (a)–(i)를 grep·md5 그룹(e2e 최상위 함수·const 본문 해시)으로 확인했다. 리뷰 기록의 정리성 지적은 이미 모두 patch되어 있었다(4.7 '두 snapshot' 주석 정정 확인: `expert_request_delivery.rs:214-217`; 4.9 `#[allow]` 3곳 제거 확인). 따라서 이번 범위의 대부분은 코드 검사에서 나왔다.

**옮길 e2e helper(바이트 동일 확인).** `signIn`(5), `run`(6), `noLeaks`(6 + 매개변수명만 다른 2), `replay`(4), `noUnderstanding`(2), `register`(2), `privatePanel`(7), `askButton`(6), `questionInput`(5), `remaining`(7), `openSession`(5), `ask`(2), `incomingRead`(2), 그리고 전역 이름만 다른 SSE probe(4)와 endpoint·버튼·surface만 다른 snapshot 수집(3). 옮기지 않는 것과 이유: `setup`(spec마다 seed fixture·topic·membership closure·정리 단계가 다름 — attention-list는 설정 복원 `close`가 있음; 공용 빌더는 새 추상화), breadth-depth `ask`(반환 모양), expert-request `ask`(payload 단정 추가), `sendRequest`·`answerRequest`(단정 차이), `runCheck`(individualized는 `request`를 돌려주지 않음), `observeWrites`·`observeChecks`·`observeAdoptions`(대상 URL이 다름), `composer`·`incoming`·`opener`·`checkForm`(각 spec 영역 locator — 동일하지만 S-03 공용 패널이 아닌 기능 locator라 spec에 둔다), `live-updates` probe(`navigator.onLine`), `objection` probe(다른 본문), 서로 다른 `ready`·`commit`·`form`·`stableText`(3.16 결정과 같음).

**Rust 후보 판정.**

- (b) 큰 서비스 파일: 에픽 4에서 새로 크게 생긴 파일 중 `attention.rs`(1806줄)만 세 관심사(순수 항목 도출 / port·재시도·pinning 읽기 조율 / 개인 stream 설정 명령)가 실제로 갈려 분할한다. 항목 함수는 `TopicRead`·`Fold`·허용 자료·`ContentStorePort`만 쓰고, `Pinned*`는 읽기 일관성 어댑터라 경계가 분명하다. `ai_session.rs`(1509줄)는 에픽 4 전부터 1473줄이라 에픽 부채가 아니고, `breadth_depth.rs`(824)·`understanding.rs`(774)·`expert_exchange.rs`(567)·`key_questions.rs`(560)는 명령과 그 표시 모델이 한 관심사라 나누지 않는다.
- (c) 입력 검증: 같은 규칙(빈 값·제어 문자·길이)은 영역 이름·채택 질문 두 곳뿐이다. 전문가 질문·이유·답·거절 메모는 빈 값만 보고, 알림 item key는 domain이 hex로 검증하며, NFKC 정규화는 이미 `ideapot_wire::normalize_reuse_question` 하나다. 제어 문자·길이 검사를 전문가 입력에 더하면 동작 변경이라 하지 않는다.
- (f) `handle_understanding` 두 벌은 정리한다(항목 10). `AttentionReadPorts`의 `Arc` 필드 + `&dyn LedgerReaderPort` 모양은 `AppState.ledger_reader`가 `Box`이기 때문이고, 바꾸려면 server 조립(`AppState`)을 바꿔야 해 이 스토리 밖이다. `Pinned`/`PinnedSessions`는 모양을 바꾸지 않고 파일만 옮긴다.
- (h) 죽은 코드: 4.6이 지운 `list_expert_requests`·`expert_requests_addressed_to`·`AddressedExpertRequest(s)`는 코드·README에 남은 것이 없다(plan 문서에만 있음). `ATTENTION_KINDS`에 `Share`는 없다. e2e에 쓰이지 않는 import·type·const·함수는 없다(정적 검사). Rust 미사용 private 항목은 clippy가 막는다.
- (i) `expert_request_delivery.rs`의 `visible` closure(읽기 필터)와 `expert_exchange.rs`의 `party_exchange`(명령: 가시성은 domain `decide_*`가 판정)는 책임이 달라 중복이 아니다. `reuse_candidates.rs:248-258`의 판정은 두 가시성 함수를 조합한 별도 규칙이다.
- (e) 주석: 리뷰가 지적한 주석은 이미 고쳐졌다. 남은 낡은 주석은 4.6 cutover 이전 의미를 적은 두 doc뿐이다(항목 2). 코드의 story 번호 주석("4.4", "4.9")은 저장소 관례(130곳 이상)라 그대로 둔다.
- (g) README: spec 수(29·28)는 맞고 서수 문장 네 개만 낡았다(항목 1).

**범위 밖으로 둔 것(그대로 deferred).**

- `dissent_items`의 handle→id 역조회(4.7 `[defer]`, `attention.rs:748-758`): 고치려면 agreement wire에 member id를 싣거나(wire/DTO 변경, 모든 열람자에게 계정 id 노출) handle 충돌 때 다른 항목을 내도록 도출을 바꿔야 한다(관측 동작 변경). 정리가 아니다.
- attention의 전문가 교환 live 읽기(4.7 재검토 `[defer]`): 교환 stream 버전을 시도의 일관성 검사에 넣는 것은 읽기·재시도 동작 변경이며 PG lock 비용에 영향.
- `AccessService::notifications()`의 발송 이벤트마다 세션 stream 디코드(4.5 `[defer]`): 결과를 지키는 성능 최적화지만 알림 판정 경로 변경이라 측정과 함께 별도 스토리.
- 4.4 `[defer]` commit 뒤 `present`가 권한 회수 시 `NotFound`를 돌려주는 문구: 오류 결과 변경.
- `deferred-work.md`의 기능·결정 항목: 4.3 자료·본인 이해 확인 후보, 4.6 전문가 답 S-04 공유, 4.8 점검 공유, 4.9 집합 삭제·직접 질문·오해 개별 제외·버전 이월·채택 전 Aligned, 실제 모델 문구 검증(파일럿), prompt-injection 분리, presence 은퇴(AD 필요), S-02 draft 보존, A→B→A 응답 경합 재현, CI compose e2e job·hosted CI(원격 없음), 웹 경계의 문자열 오류 분류·advisory-lock guard 연결 소유, SSE 알림 정책 snapshot, artifact-link 색인(migration), legacy writer 시각 단위(관측 동작), AD-12 삭제(에픽 8), AI vision(AD-11).

**범위 밖(새로 기록, 항목 12c).**

- `#[allow(clippy::too_many_arguments)]`가 application 서비스 함수·메서드 21곳에 있다(에픽 4: `breadth_depth.rs:195`, `expert_exchange.rs` 4곳, `expert_request.rs` 2곳; 나머지 14곳은 에픽 1–3의 `ai_session`·`agreement`·`artifact_handler`·`attachments`·`context_assembler`·`sharing`·`workbench`). 4.9는 port·request 묶음 구조체(`AdoptKeyQuestionsPorts`/`Request`)로 피했다. 일부만 바꾸면 세 번째 관례가 생기므로 모든 명령을 한 관례로 옮기는 별도 정리로 남긴다(공개 함수 시그니처와 웹·테스트 호출부가 모두 바뀜).
- `services/expert_request.rs::expert_requests`(4.4 소유자 목록)는 4.6에서 웹 호출부가 `sent_reflected`로 옮겨 지금은 테스트·conformance(`persistence.rs:5340`)만 쓴다. 지우려면 conformance의 읽기 경로를 바꿔야 해(검증 내용 변경) 남긴다.
- `attention.rs`와 `sharing_policy.rs`의 `human_id`·`command_key`·`record`는 오류 타입·scope marker·이벤트 타입만 다른 평행 복사본이다(4.7이 3.15 패턴을 그대로 따름). 공용화는 오류 변환 trait 같은 새 추상화가 필요해 미룬다.

**사용자 결정:** 없음. 모든 항목은 동작이 같은 정리이고, 범위 밖 항목은 근거와 함께 deferred-work에 남는다.

**위험과 대응.** e2e 이동은 import 해석 실패나 이름 가림(`ai-stale`의 지역 `form`)이 주 위험이라 항목마다 `--list`로 확인한다. 항목 10은 호출부가 많지만 래퍼 본문을 그대로 펼치는 것이다. 항목 11은 이동만 하므로 `--color-moved`로 본문 동일을 보고, 읽기 수 단정 테스트가 PG lock 회귀를 막는다.

## Verification

**Commands:** (`set -o pipefail`, run-owned 로그, `unset RUST_LOG`, `RUST_BACKTRACE=1`, 컨테이너에서 물려받은 `CARGO_TARGET_DIR`·`RUSTC_WRAPPER`·`SCCACHE_DIR`, cargo는 한 번에 하나)

- 정리 전 기준 기록: `npx --prefix e2e playwright test --config=e2e/playwright.config.ts --list`를 더미 env(`IDEAPOT_CLI=/bin/false IDEAPOT_QUESTION_LIMIT=10` + 모든 `TRACER_*_PASSWORD`·`DEMO_*_PASSWORD=x`)로 실행해 출력을 저장 -- 각 e2e 항목 뒤 같은 명령의 출력이 기준과 같음
- 항목마다: `cargo check --workspace --all-targets --features ideapot-adapters/pg,ideapot-adapters/turso` -- expected: exit 0
- `cargo fmt --check`; `cargo clippy --workspace --all-targets --features ideapot-adapters/pg -- -D warnings`(+ s3·extract 조합) -- expected: exit 0
- `cargo clippy -p ideapot-web --features web --target wasm32-unknown-unknown -- -D warnings`, web wasm build -- expected: exit 0
- `cargo test --workspace` -- expected: 1172 passed, 0 failed
- `DATABASE_URL=… cargo xtask conformance`(memory·PG·Turso), PG ignored suite(`pg_understanding`·`pg_agreement`·`pg_context_change` 포함), `cargo xtask verify` -- expected: exit 0
- 라이선스 deny와 NOTICE diff -- expected: exit 0(의존성 변화 없음)
- RustFS를 쓰는 PG·Turso compose e2e -- expected: 각 70 passed
- `git diff <baseline> --stat -- '*.hex' crates/domain/tests/golden/` -- expected: 출력 없음
- `git diff <baseline> -- e2e/ ':!e2e/support.ts' | grep -E '^\+.*\b(test|expect)\('` -- expected: 출력 없음(spec 파일에 새 `test(`/`expect(` 줄이 없고, `-` 쪽 `expect(`는 옮긴 helper 정의 안의 것뿐이며 그 본문은 `support.ts`에 그대로 있음)

**Manual checks (if no CLI):**

- `git diff <baseline> --color-moved=zebra -- crates/application/src/services/attention*`로 항목 11이 이동뿐인지 본다.
- 항목 3·6·7에서 옮긴 helper가 원래 복사본과 같은지 `support.ts`의 본문과 지운 본문을 나란히 비교한다.

## Auto Run Result

- 결과: built. 2026-11-01.
- 게이트(전부 통과): fmt, clippy(+s3/extract), workspace_test 1172 passed(스윕 전과 동일), local_blob, s3_blob, extraction, pg_ignored, conformance(memory/PG/Turso), xtask_verify, wasm_build, wasm_clippy, license, e2e_pg 70 passed, e2e_turso 70 passed(스윕 전과 동일).
- golden·`*.hex` 변경 없음, 새 `#[allow]` 없음, e2e 이름 목록 70개/29개 파일 동일.
- 리뷰: haiku-5.5 reviewer 1회, 문서 수준 low 3건 모두 반영.
