---
title: 'Refactor sweep'
type: 'refactor'
ticket: '7'
created: '2026-12-06'
status: 'built'
baseline_revision: '82997ecf2d2d694e2d70422f8d61ebad47fee849'
route: 'oneshot'
route_source: 'auto'
risk: 'low'
review: 'quick'
review_source: 'pinned'
lenses_ran: ['quick']
review_loop_iteration: 1
followup_review_recommended: false
context: ['/mnt/build/wt-ideapot-epic14/CONVENTIONS.md']
warnings: ['oversized']
deferred: []
---

<intent-contract>

## Intent

에픽 14의 계획과 리뷰에 "하지 않은 것"으로 기록된 정리 두 가지만 한다. 둘 다 e2e 시험 코드다. 제품 코드·기능·도메인·저장소·화면은 바꾸지 않는다.

**Problem:** 14.2(`story-progress-all-ai-jobs-plan.md`, Implementation Notes "R-fix … 하지 않은 것")가 받아들임과 함께 남긴 두 항목 — "UX NIT 1(경과 tick 증가 단언)"과 "Intent NIT 4(`privateSession` 시간 여유)" — 가 아직 그대로다. 요약·점검·문구 작업의 진행 줄이 1초 tick으로 초를 세는지 화면에서 확인하는 단언은 질문 작업(`e2e/progress-tracer.spec.ts`)에만 있고(`lineHolds`는 초의 형식만 본다), `privateSession` 도우미는 페이지의 `load_topic_ai_reflected` 요청이 자원 타이밍 항목에 아직 없으면 바로 실패한다.

**Approach:** (1) 요약·점검·문구 작업 세 작업 각각에, 단계가 바뀌지 않고 머무는 동안 페이지의 자기 1초 tick이 줄의 초를 늘리는지 화면에서 확인하는 단언을 `e2e/progress-all-jobs.spec.ts`에 더한다. (2) `e2e/support.ts`의 `privateSession`이 그 주소를 제한 시간 안의 긍정 대기(`expect.poll`)로 찾게 한다. 고정 대기, 대체 경로, 실패 숨김은 두지 않는다.

</intent-contract>

## Implementation Notes

oneshot인 이유: 바꾸는 것이 e2e 파일 두 개의 열두 줄 안팎이고 제품 동작과 공개 모양은 그대로여서 조각 나누기나 위임이 득보다 크다. 범위는 14.2 계획에 "하지 않은 것"으로 기록된 두 항목만이다. 나머지 계획·리뷰의 기록은 이미 고쳐졌거나(14.5 승인 가드, 14.2 낡은 주석) 동작·모양을 바꾸는 항목(14.5·14.9·14.6의 잔여 위험)이거나 미구현 기능(14.10 실사용 확인)이라 이 정리에 넣지 않는다.

- **(1) 경과 tick 단언** — `e2e/progress-all-jobs.spec.ts` `pressAndMeasure`: 판독의 `elapsed`에서 숫자를 꺼내 첫 단계와 마지막 단계의 초가 모두 유한수이고 마지막이 첫 것보다 큼을 단언한다(작업·창·언어마다). 단계마다 1.2초라 첫 판독은 0 또는 1, 마지막 판독은 2 이상으로 결정적이다. `lineHolds`의 형식 단언은 그대로다.
- **(2) `privateSession` 시간 여유** — `e2e/support.ts`: 주소를 한 번 읽어 바로 실패하던 것을 `expect.poll`의 긍정 대기(기본 15초)로 바꿨다. 이 Playwright(1.64.1)의 `expect.poll`은 값을 돌려주지 않으므로(`invokePollMatcher`가 `undefined`로 끝난다) 주소는 poll 안에서 변수에 보관한다. 실패 문장은 그대로이고 다른 요청으로 대체하거나 `null`을 돌려주지 않는다. 호출하는 모든 스펙이 같은 도우미를 쓴다.
- 바꾼 파일: `e2e/progress-all-jobs.spec.ts`, `e2e/support.ts`, 이 계획. 제품 코드는 바꾸지 않았다(14.6 커밋 `e461f2b`의 런타임 그대로로 브라우저 시험을 돌린다).
- **재계획(1차 실행 이후, 아래 Plan Change Log)**: 범위는 계속 두 항목이다. (1)은 `pressAndMeasure`의 단언 대신 작업별 전용 시험 셋과 한 도우미로 간다. 두 파일 합계 약 70줄이라 여전히 oneshot이다. 1차 시도의 (1) 단언은 되돌렸다.
- **재유도(2차 실행)**: (1)은 `pressAndCountOwnTicks`와 작업별 시험 세 개로 구현했다 — control을 누르고 첫 단계가 보이면 초를 읽고, 페이지의 timer 7초를 한순간에 돌린 뒤 같은 단계가 아직 보이는 한 판독에서 초가 7 이상 늘었음을 단언한다. `open`과 `setupDecisionTopic`에 `clock` 선택 인자를 더했다(첫 load 전 `page.clock.install()`). (2)는 패치의 것 그대로다. 두 파일에 107줄이 더해졌다(주석 포함).
- **알게 된 제약**: Playwright의 clock을 설치한 페이지에서는 `performance.getEntriesByType`이 빈 배열만 돌려준다(`playwright-core` `fakePerformance`). 그래서 그런 페이지에서는 `privateSession`과 그 위에 세운 `ask`·`askSession`을 쓸 수 없다. 요약 tick 시험은 `ask`처럼 폼으로 질문하되 session 읽기를 빼고, 남은 질문은 화면으로 확인한다. `privateSession`의 doc에 이 제약을 적었다. 첫 실행(`narrow3`, PG)에서 점검·문구 tick 시험은 통과했고 요약 시험만 이 제약 때문에 실패해 고쳤다.
- **재유도의 몸통(3차 실행의 최종 모양)**: `pressAndCountOwnTicks`는 작업이 끝날 때까지 줄을 50ms 간격으로 읽어 단계와 초를 한 판독에 기록한다. 새 단계를 처음 만난 판독(`before`) 뒤에 페이지의 timer 7초를 돌리고, 바로 다음 판독이 아직 같은 단계이면 그 초(`after`)가 `before`보다 `OWN_TICKS`(7) 이상 `OWN_TICKS + REAL_SLACK`(3) 이하로 커야 한다(세 단계 중 하나면 충분하다; 그 사이 단계가 바뀌면 그 단계는 증거가 못 된다). 검토 3회차의 패치로 위쪽 한계가 더해졌고, 처음 패치(같은 단계의 아무 두 판독의 차)는 변이 확인에서 100ms tick을 걸러내지 못해 `before`/`after` 쌍으로 바꿨다(아래 트리아지 기록).

## Plan Change Log

### 2026-12-06 — intent gap 해소(1차 실행 blocked 이후, 오케스트레이터)

- **계기**: 1차 실행의 Quick 렌즈 결과 1(중간)·2(낮음) — 계약의 Approach (1)이 적은 "첫 단계와 마지막 단계의 초 비교"는 줄의 자기 tick을 증명하지 못한다(아래 트리아지 기록). 실행은 `blocked`(intent gap)로 멈췄고, 시도한 변경은 이 계획 옆 `story-refactor-sweep-plan.patch`에 두고 코드는 baseline으로 되돌렸다. 1차 실행에서 돌린 확인은 `npm --prefix e2e run check:helpers`(위반 0, 89개 스펙)와 `check:helpers:self-test`(통과), 그리고 위의 스펙 두 개뿐이다.
- **질문과 해소**: "경과 tick 증가 단언"을 "단계가 바뀌지 않는 동안 페이지의 자기 tick이 줄의 초를 늘리는 화면 단언"으로 읽는 것이 유일한 읽이다 — 서버가 단계마다 새 `elapsed_s`를 보내므로 단계가 다른 두 판독의 비교는 tick과 무관하고, 티켓은 그 단언을 마무리할 정리로 요구한다. 사용자 입력은 없었고, 티켓 원문과 14.2 계획의 기록 항목만으로 해소했다.
- **고친 것**: 계약의 Approach (1)만 — 틀린 "how"를 "what"으로 바꿨다. 계약은 실행 안에서는 읽기 전용이므로 실행 사이에, 해소 기록과 함께 고쳤다. 그 밖에 설계 노트 (1)을 같은 단계 안에서의 증가 증명으로 다시 쓰고, 확인 절에 새 시험을 넣었다.
- **피한 상태**: tick이 멈춰도 통과하는 단언이 남아 기록된 정리가 끝난 것으로 잘못 세어지는 상태.
- **KEEP(재유도에서 반드시 살아남는 것)**: `privateSession`의 poll 안 보관 방식과 같은 실패 문장(패치의 (2) 부분 그대로 — 1차 실행에서 PG·Turso 각 11개 통과, `/mnt/build/ideapot-epic14.7-evidence/narrow2/`). 이 Playwright(1.64.1)의 `expect.poll`은 값을 돌려주지 않으므로 poll 안에서 값을 보관해야 한다(첫 시도 `narrow/`는 그것을 놓쳐 8개 실패). 배치 측정 시험(`pressAndMeasure`, `lineHolds`)은 건드리지 않는다.

### 2026-12-06 — 검토 2회차 보강(bad_plan)

- **계기**: Quick 렌즈 2회차 결과(중간). tick 시험이 첫 단계가 실제 시간으로 끝나기 전에 여러 브라우저 왕복과 timer 7초를 마쳐야 한다 — `toHaveText(stage)` 뒤나 `runFor` 도중에 단계가 바뀌면 poll이 이미 지나간 단계를 요구해 tick이 정상이어도 실패한다. 또 첫 `progressLayout` 판독에서 단계를 버려 기준 초가 그 단계의 것임을 보이지 못한다.
- **원인**: 설계 노트 (1)의 꼴이 "첫 단계를 기다려 읽고 → timer 실행 → 같은 첫 단계인지 15초 안에 확인"이었다. 단계의 1.2초는 실제 시간이고 페이지 시계로 멈출 수 없는데, 계획이 그것을 다루지 않았다.
- **고친 것**(의도 계약 밖): 설계 노트 (1)의 꼴을 "작업이 끝날 때까지 판독을 모으고, 같은 단계의 두 판독으로 판정"으로 바꿨다(단계가 바뀌어도 기다리지 않고 다음 단계가 기회를 얻는다). 확인 절에 tick 단언이 정말 실패하는지의 수동 확인을 더했다.
- **피한 상태**: 느린 기계에서 tick이 정상인데 세 시험이 빨간 것으로 나오는 상태, 그리고 단계가 바뀐 뒤의 초를 앞 단계 것으로 세는 상태.
- **KEEP(재유도에서 반드시 살아남는 것)**: `/mnt/build/ideapot-epic14.7-evidence/pass2.patch`를 먼저 적용한다. 그대로 살아남는 것: `privateSession`의 poll 안 보관 방식, `open`·`setupDecisionTopic`의 `clock` 선택 인자, 세 시험의 준비 과정과 착지 확인(요약 시험의 session 읽기 없는 질문 포함), `OWN_TICKS = 7`. 다시 쓰는 것은 `pressAndCountOwnTicks`의 몸통과 그 호출의 `stage` 인자뿐이다. 1차 시도의 patch는 `/mnt/build/ideapot-epic14.7-evidence/pass1.patch`에 있다(계획 옆에서 옮겼다).

## Review Triage Log

### 2026-12-06 — Review pass
- verdicts: 2 findings — high 0, medium 1, low 1, false 0, maybe-false 0
- findings:
  - `[medium]` `[intent_gap]` 새 단언(`e2e/progress-all-jobs.spec.ts` `pressAndMeasure`)은 줄의 자기 tick을 확인하지 않는다 — 단계가 다른 두 판독을 비교한다. 서버는 단계마다 새 `elapsed_s`를 보내고(`crates/web/src/job_progress.rs` `read_job_reporting`) 줄은 `elapsed_s + waited`를 보인다(`ProgressLine`), 그래서 tick이 멈춰도 마지막 단계의 초는 첫 단계의 초보다 크다. 근원은 계약의 Approach (1)("첫 단계와 마지막 단계의 초를 비교하는 단언") 그 자체라 이 실행 안에서는 고칠 수 없다. 시도한 변경은 `story-refactor-sweep-plan.patch`에 저장했고 코드는 baseline으로 되돌렸다.
  - `[low]` `[intent_gap]` 같은 단언이 hard `expect`라 첫 창에서 실패하면 나머지 창·언어의 배치 측정이 끝까지 돌지 않는다 — 같은 파일의 `lineHolds`는 모든 창과 언어를 잰 뒤 실패하도록 soft다. 같은 근원(계약이 그 단언을 `pressAndMeasure` 안에 두게 적음)이라 한 묶음이다.

### 2026-12-06 — Review pass 2
- verdicts: 1 findings — high 0, medium 1, low 0, false 0, maybe-false 0
- findings:
  - `[medium]` `[bad_plan]` `pressAndCountOwnTicks`가 첫 단계를 기본 15초의 poll로 붙잡는다 — 단계는 실제 시간으로 1.2초(`crates/server/src/test_model.rs` `STAGE_DELAY_MS`)라 `toHaveText(stage)` 뒤나 `runFor`·판독 사이에 단계가 바뀌면 tick이 정상이어도 실패한다. 첫 판독(`progressLayout`)이 단계를 버리는 것도 확인했다(코드가 `seconds(reading)`만 남긴다). 설계 노트 (1)의 꼴이 근원이라 노트를 고쳤고(위 Plan Change Log), 코드를 되돌린 뒤 재유도한다.

### 2026-12-06 — Review pass 3
- verdicts: 1 findings — high 0, medium 0, low 1, false 0, maybe-false 0
- findings:
  - `[low]` `[patch]` `e2e/progress-all-jobs.spec.ts` `pressAndCountOwnTicks`의 판정이 "7초 이상 늘었다"라는 아래쪽 한계뿐이라 100ms마다 올리는 tick도 통과한다 — 확인했다: `use_waited`는 1000ms timer마다 한 번 올리고(`crates/web/src/job_progress.rs`), 7초를 돌린 페이지에서 100ms tick이면 70초가 더해져 `>= 7`이 참이다. 적용한 고침은 두 번이다. ① 같은 단계의 아무 두 판독의 차를 `7..=10`으로 묶었으나, 변이 확인(`mutation4`)에서 100ms tick이 통과했다 — 페이지의 시계가 `runFor` 뒤에도 실제 시간으로 흘러 100ms tick이 0.7초 뒤의 두 판독(71→78)을 7초 차로 만들기 때문이다. ② 판정을 timer를 돌리기 바로 전 판독(`before`)과 바로 다음 판독(`after`, 같은 단계일 때만)의 차 `7..=10`으로 바꿨다: 정상 tick은 `0→7`이고 100ms tick은 `0→71`이다. 직접 고침이라 판독 모양·공개 면·상태는 그대로다.

## Design Notes

- **(1)의 근거**: 줄의 초는 서버가 단계마다 한 번 보내는 `elapsed_s`와 그 단계가 도착한 뒤 페이지가 센 초(`waited`, 1초 tick)의 합이다(`crates/web/src/job_progress.rs` `use_waited`, `ProgressLine`). 단계가 머무는 동안 `elapsed_s`는 같고 서버는 heartbeat을 보내지 않는다. 그래서 **같은 단계가 그대로 보이는 두 판독 사이**에 초가 늘었다는 것만이 페이지의 자기 tick의 증거다(단계가 다른 두 판독을 비교하면 tick이 멈춰도 참).
- **(1)의 꼴**: `e2e/progress-tracer.spec.ts`의 `askWideAndMeasure`와 같은 방식으로 페이지의 시계를 첫 load 전에 Playwright의 것으로 설치한다(`open`과 `setupDecisionTopic`에 `clock` 선택 인자 — tracer의 `member(…, clock)`과 한 방식). 작업의 control을 누른 뒤 작업이 끝날 때까지(줄이 다시 빌 때까지) 줄을 50ms 간격으로 읽어 단계와 초를 한 판독에(`progressLayout`) 기록하고, 새 단계를 처음 만난 판독(`before`) 뒤에 페이지의 timer 7초를 한순간에 돌린다(`page.clock.runFor(7000)`). 바로 다음 판독이 아직 같은 단계이면 그 초(`after`)가 `before`보다 7 이상 10 이하로 커야 한다(두 판독 사이에 실제 시간이 조금 지날 수 있어 위쪽에 여유 3초). 단계는 실제 시간으로 1.2초만 머무르고(`crates/server/src/test_model.rs` `STAGE_DELAY_MS`) 페이지 시계와 무관하므로, 그 사이 단계가 바뀌면 그 단계는 증거가 되지 못하고 다음 단계가 기회를 얻는다(세 단계 중 하나만 성공하면 된다). tick이 멈춰 있으면 `after`는 `before`와 같고, 더 빠르면 70 안팎이라 둘 다 실패한다. 실패 문장에 단계별 `before`/`after`가 찍힌다.
- **작업별 전용 시험**: 점검·요약·문구 작업 각각 하나, 기존 시험의 준비 과정을 그대로 따른다(점검: `open` + `openSession`; 요약: `open` + marker를 담은 질문; 문구: `setupDecisionTopic` + `agreeOnWording` + `openSession`). 배치 측정 시험(`pressAndMeasure`)에는 더하지 않는다: 그곳의 단언은 soft로 끝까지 재야 하고 tick 단언은 hard여야 한다.
- (2)의 꼴: `expect.poll`로 `performance.getEntriesByType("resource")`에서 `load_topic_ai_reflected` 주소를 기본 제한 시간(15초) 안에서 기다리고, 끝내 없으면 같은 문장의 실패로 끝낸다. 다른 요청으로 대체하거나 `null`을 돌려주지 않는다.

## Verification

- `npm --prefix e2e run check:helpers`와 `npm --prefix e2e run check:helpers:self-test` -- expected: 위반 0.
- `e2e/progress-all-jobs.spec.ts`와 `e2e/progress-tracer.spec.ts`를 로컬 PG·Turso Compose에서 -- expected: 모두 통과하고 새 시험 세 개(작업마다 하나)가 각 저장소에서 돌았다.
- 수동 확인(저장소에는 남기지 않는 임시 스펙, 증거 `/mnt/build/ideapot-epic14.7-evidence/mutation6/`): 1초 timer를 모두 끈 페이지(`0→0, 1→1, 2→2`)와 100ms로 바꾼 페이지(`0→71, 1→71, 2→72`)에서 tick 단언이 모두 실패하고, 작업은 정상 끝난다 -- expected: 확인됨.
- 티켓의 verify 그대로: `cargo fmt --all --check`, `cargo clippy --locked --workspace --all-targets --features ideapot-adapters/pg -- -D warnings`, `cargo test --locked --workspace`, `cargo xtask conformance`, `cargo xtask check-license-headers`, `cargo xtask experience-check` -- expected: 모두 통과(제품 코드는 바뀌지 않았다).
- PG·Turso compose e2e suite 전체(`existing`과 `sharing-defaults` 두 Playwright 프로젝트) -- expected: 각 저장소에서 `--list` 수만큼 통과.


## Auto Run Result

Status: built

- **구현**: 기록된 정리 두 가지만 했다. 제품 코드는 바꾸지 않았다.
  - (1) "경과 tick 증가 단언": 점검·요약·문구 작업마다 시험 하나(`e2e/progress-all-jobs.spec.ts`의 `the … line counts seconds with its own tick while a stage lasts`)와 도우미 `pressAndCountOwnTicks`. 페이지 시계를 Playwright의 것으로 설치하고, 단계가 머무는 동안 timer 7초를 돌려 같은 단계의 초가 7~10 늘었는지 확인한다.
  - (2) "`privateSession` 시간 여유": `e2e/support.ts`의 `privateSession`이 `load_topic_ai_reflected` 주소를 `expect.poll`(기본 15초)의 긍정 대기로 찾는다. 실패 문장은 그대로다.
- **바뀐 파일**: `e2e/progress-all-jobs.spec.ts`(`open`의 `clock` 선택 인자, tick 도우미와 시험 셋), `e2e/support.ts`(`privateSession`의 대기와 doc, `setupDecisionTopic`의 `clock` 선택 인자), 이 계획.
- **검토**: Quick 렌즈 3회. 1회차 2건(중간 1·낮음 1, 둘 다 `intent_gap`) → 실행 `blocked`, 계약의 Approach (1)을 티켓 원문대로 고쳐 재계획. 2회차 1건(중간, `bad_plan`) → 설계 노트를 고쳐 재유도. 3회차 1건(낮음, `patch`) → 적용. 거절한 결과는 없다. 이월한 결과(`deferred`)는 없다.
- **패치 건수**: 3회차에 낮음 1건. 첫 패치는 변이 확인에서 100ms tick을 걸러내지 못해 한 번 더 고쳤다(트리아지 기록).
- **확인**(증거 `/mnt/build/ideapot-epic14.7-evidence/`):
  - `npm --prefix e2e run check:helpers` 0 violations(89개 스펙), `check:helpers:self-test` 통과.
  - 변이 확인(임시 스펙, 저장소에 남기지 않음, `mutation6/`): 1초 timer를 끈 페이지와 100ms로 바꾼 페이지에서 tick 단언이 실패하고 작업은 정상 끝난다.
  - Rust(`ATTEMPT=final`): `cargo fmt --all --check`, `cargo clippy --locked --workspace --all-targets --features ideapot-adapters/pg -- -D warnings`, wasm clippy, `cargo build`(server·daemon·cli, wasm), `cargo test --locked --no-fail-fast --workspace`, `verify-conformance.sh`(memory·PG·Turso) 모두 종료 0. `cargo xtask check-license-headers` PASS, `cargo xtask experience-check` 0 violations.
  - 브라우저: 좁은 범위(`narrow5/`, `progress-all-jobs`·`progress-tracer`)와 전체 suite(`full/`, `existing`과 `sharing-defaults` 두 프로젝트) 모두 PG 289개·Turso 289개 통과, 실패·flaky 0. 3차 패치(판독 쌍으로 바꾼 도우미) 뒤의 전체 suite를 돌렸다.
- **남은 위험**: tick 도우미는 단계가 1.2초 실제 시간만 머무는 것에 기대어 세 단계 중 하나만 증거가 되면 통과한다 — 부하가 아주 큰 기계에서 세 단계 모두 판독 한 번 사이에 끝나면 가짜 실패가 날 수 있다(PG·Turso 전체 suite와 좁은 범위 여러 번에서는 없었다). 세 시험은 `page.clock`을 쓰는 페이지에서 `privateSession`/`ask`를 쓰지 못한다(doc에 적음).
