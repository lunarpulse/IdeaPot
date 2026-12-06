---
title: '에픽 통합 e2e suite: 진행 상태, 초안 채택, 자동 질문의 시작에서 소진·재개까지'
type: 'feature'
ticket: '8'
created: '2026-12-06'
status: 'built'
baseline_revision: '19e4cfa2cec5e0d3ec333bb41ffee83a833b62cc'
route: 'full'
route_source: 'auto'
risk: 'medium'
review: 'quick'
review_source: 'pinned'
lenses_ran: ['quick']
review_loop_iteration: 0
followup_review_recommended: false
context:
  - '{project-root}/CONVENTIONS.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-facilitation-initiative/epic-facilitation-initiative.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-facilitation-depth/story-epic-integration-e2e-plan.md'
warnings: ['oversized']
deferred: []
---

<intent-contract>

## Intent

**Problem:** 에픽 14의 기능은 각자 spec으로 검증됐다 — `progress-tracer`·`progress-all-jobs`(진행 단계), `claim-drafts`(주장 초안), `individualized-questions`와 `progress-all-jobs`의 점검(핵심 질문 초안과 채택), `automatic-questions`(자동 질문), `automation-policy`(S-12·S-03 한도). 그러나 한 사안 안에서 세 사람이 진행 상태를 보며 질문하고, 초안을 받아 채택하고, 자동 질문을 명시로 시작해 소진·재개까지 겪는 흐름은 어디서도 함께 지나가지 않는다. 티켓(verify)은 이 다중 사용자 흐름이 비공개 경계, 진행 신호의 내용 부재, 채택 전 기록 없음, 한도 초과 없음, 무응답의 미해결 유지와 함께 외부 네트워크 없이 PG·Turso compose에서 통과하기를 요구한다(에픽 Done when 1–5).

**Approach:** 새 spec 하나 `e2e/epic-facilitation-initiative.spec.ts`에 세 사람(`tracer_owner` = 요청자·사안 소유자, `tracer_observer` = 사안 구성원, `tracer_consultant` = 사안 구성원이 아닌 계정 또는 관련 없는 구성원)이 각자 하나의 browser context로 같은 CLI-seed 사안을 여는 시험 셋을 둔다: 진행 상태와 핵심 질문 초안의 채택, 주장 초안의 채택, 자동 질문의 시작·차감·소진·재개와 한도 표시. 여정은 모두 UI로 하고 seed·자료 등록·한도 상향만 CLI로 한다. 새 spec이 쓰는 helper는 `e2e/support.ts`에만 둔다. 제품 코드는 바꾸지 않는다. 체인이 실제 결함을 드러내면 spec에서 우회하지 않고 보고한다.

## Boundaries & Constraints

**Always:**

- spec 하나, `test(...)` 셋(아래 Design Notes의 T1·T2·T3). 각 시험은 `test.setTimeout`을 쓰지 않고 config 기본 90초 안에서 끝난다. PG에서 잰 한 시험이 60초를 넘으면 늘리지 말고 시험을 나눈다. 모든 page는 `signIn`의 15초 기본 timeout을 쓴다. 다른 프로세스(CLI)가 일으킨 live 변화(`session-limit` 상향)를 기다리는 단정에는 30초를 명시한다.
- 시험마다 새 seed·새 context(`randomUUID()`로 사안·자료·질문 문자열을 유일하게)여서 같은 DB에서 `--repeat-each=2`로 돌려도 서로 간섭하지 않는다. 처음 잔여 질문 수를 하드코딩하지 않고 읽은 세션(`privateSession`)의 `question_limit`로 계산하며, 시작 검사로 `IDEAPOT_CLI`·세 `TRACER_*_PASSWORD`가 없으면 throw, 한도가 `automatic-questions.spec.ts`가 요구하는 값 미만이면 같은 방식으로 throw한다.
- 단정 순서: 먼저 긍정 대기(서버 응답 `waitForResponse`, 보이는 문구, SSE 알림, 공개 자료 fence), 그 뒤에만 부재 단정(`toHaveCount(0)`, `not.toContain`, `noLeaks`). 다른 구성원의 "없음"은 live임이 증명된 뒤(`probe`로 받은 첫 알림 또는 그 page의 반영 읽기 뒤) 한다. 누출 검사는 그 page가 스스로 입력하지 않은 문자열만 찾는다.
- 진행 상태는 시작 전에 `progressLog`를 걸고 클릭한 뒤, 단계 문장이 순서대로 나왔고 마지막에 빈 상태로 돌아왔음을 확인한다. 단계를 붙잡는 1.2초는 실제 시간이라 보이는 단계에 기대지 않고 로그의 순서로 단정한다(`progress-tracer.spec.ts`가 하는 방식).
- 다른 구성원에게는 이 여정의 비공개 질문·답·초안 본문·핵심 질문 제안·자동 질문 본문·세션 식별자·단계 문장이 HTML·접근성 snapshot·title·알림에 없다(`noLeaks`, `kinds`). 진행 신호의 내용 부재는 같은 요청을 직접 보내(`jobDirectly`, 예산 1 차감) 진행 프레임의 키가 정확히 `elapsed_s`·`frame`·`job`·`schema_version`·`stage`이고 질문·답·식별자가 없음을 확인한다(`progress-tracer.spec.ts` 두 번째 시험과 같은 방식).
- 채택 전 기록 없음: 핵심 질문 제안·주장 초안을 받고 검토 화면을 열어 고치는 동안 비공개 집합·주장 기록·이해 정렬·입장·동의·합의가 생기지 않고(`noUnderstanding`, `workbenchValue`), 채택 명령 뒤에야 정확히 하나 생긴다. 주장 초안의 채택은 사람이 형태·검증 상태를 고르고 자기 form으로 제출한 뒤에만 `AI-proposed` 표시가 붙은 사람 주장이다.
- 한도 초과 없음: 소진 뒤 질문·점검·자동 시작이 막히고(`Question budget exhausted…` 문구와 비활성 버튼 또는 서버 거절), 세션의 `questions_used`가 `question_limit`을 넘지 않으며 잔여는 음수가 아니다. `session-limit` 상향 뒤에도 `Resume session`은 이어 가지 않고 명시 새 시작만 한 단위를 쓴다.
- 무응답의 미해결 유지: 자동 질문이 낸 질문에 답하지 않으면 소진·상향·재개 뒤에도 `unresolved`로 남고 다음 확인 대상이 바뀌지 않는다.
- 외부 네트워크 없음: 각 page의 요청 중 앱 origin 밖으로 나간 것이 없음을 spec 끝에서 확인한다(`support.ts`의 새 helper가 `page.on("request")`로 모은다). 가짜 모델은 compose의 test-kit(`AI_TEST_SCENARIO=fixed-answer`)이다.
- 승인 범위: seed마다 처리 승인 범위가 그 seed의 사안만으로 바뀐다. 관련 없는 사안을 먼저 seed하고 시험할 사안을 마지막에 seed한다.
- `e2e/playwright.config.ts` testMatch에 새 spec을 `sharing-defaults.spec.ts` 앞에 등록하고, README의 e2e 절의 spec 수와 새 spec 설명을 실제 `--list` 결과로 갱신한다(README의 숫자는 이미 낡았으니 실제 값으로 바꾼다).
- `e2e/check-helpers.mjs`(R1–R8)가 위반 0이다. 새 reusable helper는 spec 안에 두지 않고 `support.ts`에 둔다. 기존 spec은 helper 이동·import 한 줄 외에는 바꾸지 않는다.

**Never:**

- 결함을 spec에서 우회하기: 재시도 루프, `reload`로 live 실패 가리기, `waitForTimeout`/sleep, 단정 약화·삭제, `test.skip`/`fixme`, timeout 연장, 순서 바꿔 피하기.
- 제품 코드·golden·`*.hex` 변경, SQL 직접 쓰기, HTTP API 지름길(여정 동작; 진행 프레임 확인만 `jobDirectly`), 실제 OpenAI, 알림 설정·공유 기본값 변경, S-01 반복 방문.
- `sharing-defaults` project 변경, 기존 spec의 `test(...)` 이름·단정·대기 변경.

## I/O & Edge-Case Matrix

| Scenario | Input / State | Expected Output / Behavior | Error Handling |
|----------|--------------|---------------------------|----------------|
| 진행 상태 (T1) | 요청자가 표식을 담은 질문·점검을 보냄 | 요청자의 control 곁(또는 아래)에 단계 문장이 순서대로 나오고 끝나면 빈 상태, 경과 초는 상태 밖; 완료 뒤 잔여 −1 | 없음 |
| 비공개 경계 (T1) | 같은 시간 구성원·관련 없는 구성원 화면 | 단계 문장·질문·답·제안이 어디에도 없음(live 증명 뒤) | 단정 실패 = 결함 |
| 진행 신호 내용 (T1) | 같은 요청을 직접 보냄 | 진행 프레임 키가 정확히 5개, 질문·답·식별자 없음, `Completed`만 결과를 담음 | 없음 |
| 핵심 질문 초안 채택 (T1) | 점검 제안 검토 → 채택 | 검토·수정 중에는 이해 확인 집합 없음·차감 0, 채택 뒤 개인 집합 1개, 정렬·입장 기록 없음 | 없음 |
| 주장 초안 (T2) | 자료를 골라 초안 요청 → 검토 → 사람이 형태·상태를 골라 제출 | 제출 전 주장 기록 없음·다른 구성원에게 초안 없음; 제출 뒤 사람 주장 하나(`AI-proposed` 표시), 구성원에게는 그 주장만 보임 | 없음 |
| 자동 질문 시작·차감 (T3) | 소유자가 명시로 시작 | 한 단위 차감, 이유·`Asked of: You`·`Visible to: Only me`, 답 없음이면 `unresolved`, 구성원에게 아무것도 안 보임 | 없음 |
| 소진 정지 (T3) | 잔여 0까지 질문 | 정지 문구, 버튼 비활성, 한도 초과 없음, 질문은 미해결로 남음 | 없음 |
| 명시 재개 (T3) | CLI `session-limit` 상향 → `Resume session` → (이어 가지 않음 확인) → 명시 새 시작 | 재개만으로는 새 질문 없음, 새 시작이 한 단위를 씀, 미해결 질문은 그대로 | 없음 |
| 한도 표시 (T3) | 소유자·구성원이 S-12·S-03을 봄 | 두 화면의 한도 값이 서로 같고 세션의 값과 같음, S-12에 누구의 잔여도 없음 | 없음 |
| 외부 네트워크 (전 시험) | 모든 page의 요청 | 앱 origin 밖으로 간 요청 0 | 단정 실패 = 결함 |

</intent-contract>

## Code Map

- `e2e/epic-facilitation-initiative.spec.ts` -- 새 spec(시험 셋, 타입·문구 상수, 시작 검사). 필요한 helper는 `support.ts`에서 import한다.
- `e2e/support.ts` -- 새 helper(필요한 만큼만): 외부 요청 수집·확인, 아직 helper가 아닌 흐름(주장 초안 채택 한 번, 세션 재개 한 번)을 spec 안에 두지 않기 위한 helper. 이미 있는 것을 먼저 쓴다: `seedTopic`/`seedTopicAccounts`/`setupDecisionTopic`/`openMembersFixture`/`signInMembers`, `openEvidence`/`goToArea`, `openSession`/`ask`/`privateSession`/`remaining`, `progressLog`/`progressStatus`/`progressElapsed`, `runBreadthDepthCheck`/`proposalsOf`/`openReview`/`adoptKeyQuestions`, `requestClaimDraft`/`claimDraftSession`/`claimDraftReviewButton`/`claimFormElement`, `startAutomatic`/`answerAutomatic`/`automaticSession`, `automaticProgressLine`/`automaticLimitLine`/`automaticSettingsLink`/`openAutomationPolicy`, `probe`/`events`/`kinds`/`noLeaks`/`noUnderstanding`/`attentionRead`/`workbenchValue`, `jobDirectly`, `run`/`registerMaterial`/`workbench`.
- `e2e/playwright.config.ts:5` -- testMatch에 `"epic-facilitation-initiative.spec.ts"`를 `sharing-defaults.spec.ts` 앞에 추가.
- `README.md` -- e2e 절의 spec 수·baseline 수·새 spec 설명 한 문장(기존 `progress-all-jobs` 시험 수 등 낡은 숫자도 실제 `--list`로 맞춘다).
- 참조만(변경 없음): 기능 spec 다섯(`progress-tracer`, `progress-all-jobs`, `claim-drafts`, `automatic-questions`, `automation-policy`)과 `individualized-questions.spec.ts`(점검·채택 흐름의 고정 단정), `crates/server/src/test_model.rs`(표식 `[ip-test:slow-stages]`; 점검은 요청 영역 이름, 질문은 질문 본문, 주장 초안과 자동 시작은 사안 제목이 단계를 붙잡는 입력), `docker-compose.yml`(`AI_TEST_SCENARIO`·`IDEAPOT_QUESTION_LIMIT` 기본 10).

## Tasks & Acceptance

**Execution:**

- [ ] 1. `e2e/support.ts`: 위 Code Map의 새 helper. 이미 같은 일을 하는 helper가 있으면 새로 만들지 않는다.
- [ ] 2. `e2e/epic-facilitation-initiative.spec.ts`: Design Notes의 T1·T2·T3와 시작 검사.
- [ ] 3. `e2e/playwright.config.ts` 등록, `README.md` 갱신.

**Acceptance Criteria:**

- Given PG compose(`--profile e2e`)와 Turso compose(`--profile turso-e2e`), when 새 spec을 돌리면, then 각 3 passed이고 각 시험이 90초 안에서 끝난다; `--repeat-each=2`면 6 passed다.
- Given 두 profile의 전체 suite(`existing`과 `sharing-defaults`), when 돌리면, then 각 `--list` 수만큼(기준 289 + 새 시험 3 = 292) 통과하고 기존 289개의 이름·파일·project가 같다.
- Given 세 사람, when T1–T3을 지나면, then 위 Always의 비공개 경계·진행 신호 내용 부재·채택 전 기록 없음·한도 초과 없음·무응답 미해결·외부 네트워크 없음이 모두 단정으로 확인된다.
- Given 기준 commit, when `git diff <baseline> --stat`를 보면, then 제품 코드(`crates/`)와 `*.hex`·golden의 변경이 없다.

## Implementation Notes

**구현(작성만, 이 환경에서는 어떤 e2e·빌드도 돌리지 않았다).** 새 spec `e2e/epic-facilitation-initiative.spec.ts`(`test` 셋 T1·T2·T3, `test.setTimeout` 없음), `e2e/support.ts` helper(`watchExternalRequests`, `probeLive`, `publicFence`, `expectContentFreeProgress`, `automaticAsNewCommand`, `resumeAiSession`, `claimAiOrigins`, `submitClaimDraft`/`ClaimAdoption`, `automation-policy.spec.ts`에서 옮긴 `expectAutomatic`·`expectAutomationPanel`, `progressLog`의 선택 인자 `presence`), `e2e/playwright.config.ts`(`automation-policy` 뒤·`sharing-defaults` 앞), README(spec 수 90·baseline 89·테스트 292는 계획의 289+3과 `testMatch` 파일 수 89+1에서 계산한 값이다 — 실제 `--list`로 확인이 필요하다). `automation-policy.spec.ts`는 두 helper의 정의를 지우고 import(`expectAutomationPanel as expectPanel`)로 바꾼 것 외에 바뀐 줄이 없다.

**계획과 달라진 점(근거는 기능 spec·코드).** (1) T3의 "명시 새 시작"은 소유자의 `Stop automatic questions`가 먼저다. 수동 질문으로 소진된 자동 질문의 run은 `waiting_for_answer`로 열려 있고, 열린 run이 있으면 새 시작은 도메인(`RunAlreadyStarted`)과 화면(`Finish or stop the current run before starting another.`)이 모두 막는다. 그래서 spec은 소진·상향·재개 내내 첫 질문이 `unresolved`이고 재개 뒤에도 시작 버튼이 비활성임을 확인한 뒤, 소유자가 run을 직접 멈추고(`stopped`, 질문은 `unanswered`로 답 없이 그대로) 명시로 새로 시작해 한 단위(L+2 한도에서 잔여 2 → 1)만 쓰는 것을 확인한다. (2) 세 번째 사람 `tracer_consultant`는 T1–T3 모두 "관련 없는 구성원"(사안 구성원, related 아님)이다 — 살아 있는 SSE `probe`가 필요해서다. (3) 자동 질문의 단계 줄은 실행 중에만 그려져 `progressLog`가 처음에 던지므로 `presence: "optional"`을 더했다. (4) 단계 문장은 `crates/web/src/i18n/en.rs`의 문장이다(주장 초안은 `Checking the selected sources` / `Waiting for the AI to draft a claim` / `Checking citations and saving the private draft`, 자동 시작은 `Checking and saving the automatic question`). (5) 구현 중 `node e2e/check-helpers.mjs`(와 `--self-test`)를 정적 검사로 한 번 돌렸다: 위반 0.

**검증으로 바로잡은 것(오케스트레이터).** 작성 뒤 PG·Turso에서 돌려 확인했다. (1) 첫 실행에서 T3가 `openAutomationPolicy(…, () => 설정 링크.click())`의 응답 대기로 15초 timeout이 났다 — S-03의 설정 링크는 앱 안 이동이라 프레임이 이미 가진 읽기를 다시 보내지 않는다; `automation-policy.spec.ts`가 고정한 방식(링크 클릭 뒤 URL·panel·한도 행, DTO는 `navigate` 없이 `openAutomationPolicy`)으로 고쳤다. (2) 두 번째 실행에서 `stopped.questions`와 `firstRun.questions`가 `answerable`에서 달랐다(멈춘 run의 질문은 답할 수 없다 — 제품 동작) — `answerable`만 따로 단언하고 나머지를 비교하도록 고쳤다. (3) README의 spec 수 90·baseline 89는 `ls e2e/*.spec.ts`(90, `sharing-defaults` 포함)와 같다.

## Plan Change Log

## Review Triage Log

### 2026-12-06 — Review pass
- verdicts: 8 findings — high 0, medium 0, low 7, false 1, maybe-false 0
- findings:
  - `[low]` `[patch]` `seedWorld`가 `tracer_observer`를 관련 구성원으로 두지 않았다(`related`에 소유자뿐) — 계획 T1은 B를 관련 구성원으로 정했고 관련 구성원의 접근·알림은 다를 수 있다. 확인: seed의 `related`가 `[소유자]` 하나였다. 고침: `related`에 관찰자를 더했다(소비자는 관련 없는 구성원으로 둠). 기존 단정은 모두 그대로 통과했다.
  - `[low]` `[patch]` T1의 누출 검사에 비공개 **답**이 없다(질문·제안·단계·식별자뿐) — 답 누출이 통과할 수 있다. 고침: `answerMarker`로 소유자 세션과 직접 보낸 질문의 답 marker를 얻어 다른 두 page의 `noLeaks` 목록에 더했다.
  - `[low]` `[patch]` T3가 소진 뒤 질문·자동 시작만 막힘을 보이고 점검(`Run check`)을 보이지 않았다 — 계획이 셋 모두를 요구한다. 고침: 소진 뒤 `checkOpener`가 비활성임을 단언(`epic-facilitation-depth`와 같은 방식).
  - `[low]` `[patch]` 소진 뒤의 두 번째 자동 시작 거절을 `toBeTruthy()`로 두고 한도가 막았다고 적었다 — 첫 run이 열려 있어 `RunAlreadyStarted`가 먼저 막는다(`automatic_questions.rs`). 고침: 한도가 막았다고 주장하지 않고 "열린 run과 잔여 0에서 거절되고 아무것도 쓰지 않는다"로 고쳐 거절의 형태(타입 코드, 세션 id 없음)를 단언하고 세션 불변 단정은 그대로 둠.
  - `[low]` `[patch]` 단계 문장을 `toHaveText(ModelWait)`로 기다린 다섯 곳은 1.2초 실제 시간의 단계를 놓치면 정상 실행도 실패한다 — 계획은 로그의 순서로 단정하라고 했다. 고침: 각 page의 `progressLog`를 `expect.poll`로 기다리게 바꿨다(로그는 단계를 놓치지 않는다). 마지막 `[...단계, ""]` 단정은 그대로.
  - `[low]` `[patch]` `watchExternalRequests`가 앱 origin을 각 page의 마지막 `page.url()`에서 구해 외부로 이동하면 그 origin이 허용됨 — 고침: 환경의 `PLAYWRIGHT_BASE_URL` origin과 비교.
  - `[low]` `[patch]` `submitClaimDraft`가 `waitForResponse`가 끝난 뒤 본문을 읽는다(CONVENTIONS: 응답 본문은 predicate 안에서만) — 고침: predicate 안에서 `responseText`로 한 번 읽는다.
  - `[false]` `[reject]` T3가 새 시작 앞에서 run을 멈추면 질문이 `unresolved`에서 `unanswered`로 바뀌어 "미해결 유지"를 보이지 않는다 — 반증: 소진·상향·재개 내내 질문이 `unresolved`임은 단정돼 있다(`item`의 `data-question-state`, 소진 뒤·상향 뒤·재개 뒤). 새 시작 앞의 `Stop automatic questions`는 제품이 새 시작에 요구하는 소유자의 명시 행동(`RunAlreadyStarted`)이고, 멈춘 질문은 답·`next_check`·본문·이유·`Asked of`·`Visible to`가 그대로이며 답 form만 사라진다(단정됨). 이 finding의 고침은 계획의 기대를 바꾸는 것이라 받지 않는다(Implementation Notes에 적음).

## Design Notes

**시험 셋(각각 새 사안·세 page, 모두 `signIn` 한 번과 사안 열기 한 번 뒤 `reload` 없음).** 기능 spec의 고정 단정과 문구를 그대로 쓴다. 이 계획의 문구가 기능 spec이 고정한 실제 화면·응답과 다르면 기능 spec이 이긴다(Implementation Notes에 적는다).

- **T1 진행 상태와 핵심 질문 초안의 채택.** 소유자 O, 구성원 B(관련 구성원), 비구성원 또는 관련 없는 C. `probe(B)`·`probe(C)` 첫 알림 대기. O: 표식 `[ip-test:slow-stages]`를 담은 질문 → `progressLog` 순서 확인 → 잔여 −1; 구성원은 live임이 증명된 뒤 단계·질문·답이 없음. 같은 요청의 직접 전송으로 프레임 키 확인(−1). O: 요청 영역 이름에 표식을 담은 점검 → 제안 검토 화면을 열어 하나를 고침(여기까지 개인 집합·정렬 없음, 차감은 점검 1뿐) → `adoptKeyQuestions` → 이해 확인 영역의 개인 집합 1개. B·C: 어떤 제안·집합·정렬도 없음(`noUnderstanding`, `noLeaks`).
- **T2 주장 초안의 채택.** 사안 제목에 표식을 담아 초안 요청이 단계를 지난다. 자료는 CLI `registerMaterial`로 공유 자료 하나(인용 가능), 사람 기준 주장 하나는 CLI `RecordClaim`. O: 자료를 골라 초안 요청 → 단계 순서 → 출처·인용 확인 → 검토를 열어 form에 넣음(`claimFormElement`; 여기까지 주장 기록 늘지 않음, `workbenchValue`로 확인) → 사람이 형태·검증 상태를 고르고 본문을 고쳐 제출 → 주장 하나가 `AI-proposed` 표시와 함께 기록. B: 제출 전에는 초안·단계 없음, 제출 뒤에는 그 주장만 보임. `claim-drafts.spec.ts`의 해당 단정을 그대로 쓴다.
- **T3 자동 질문과 한도.** 사안 제목에 표식을 담는다. `privateSession`으로 한도 L과 잔여를 읽는다. O: 명시 `Start automatic questions`(`startAutomatic`) → 단계 순서, 잔여 L−1, 이유·`Asked of: You`·`Visible to: Only me`·`unresolved`, 답하지 않음. B·C: 아무것도 안 보임. S-12와 S-03에서 O·B의 한도 값이 같고 `question_limit`과 같으며 S-12에 잔여 없음. O: 질문(`ask`)을 소진까지 반복해 잔여 0 → 소진 문구·정지, 자동 질문은 미해결로 남음, `questions_used ≤ question_limit`. CLI `admin session-limit`로 상향 → `Resume session`(명시) → 새 질문이 생기지 않음(재개 단독으로 이어 가지 않음) → 명시 새 시작 → 한 단위만 차감, 미해결 질문은 그대로. 한도 초과 시도(소진 상태에서 시작)는 거절되고 잔여는 음수가 아님.

**외부 네트워크 helper.** 각 page에 `page.on("request", …)`로 요청 URL의 origin을 모아 두고, 시험 끝에서 앱 origin이 아닌 것이 0임을 단정하는 helper 한 쌍(수집 시작, 확인)을 `support.ts`에 둔다. `data:`·`blob:`·`about:`는 제외한다.

**드러날 수 있는 결함 후보.** 단정이 기능 spec이 고정한 계약과 같은데 제품이 다르게 동작하면 제품 결함이다 — spec에서 우회하지 말고 Implementation Notes에 증상·단정·로그를 적고 보고한다(제품 코드는 고치지 않는다). 단정이 어느 계획에도 정해지지 않은 동작을 가정했으면 spec을 고치고 Plan Change Log에 근거를 적는다.

## Verification

**Commands:**

- `npm --prefix e2e run check:helpers`와 `npm --prefix e2e run check:helpers:self-test` -- expected: 위반 0.
- 새 spec을 PG·Turso compose에서 `--repeat-each=2`로 -- expected: 각 6 passed, 시험별 소요 시간이 90초 안.
- 두 profile의 전체 suite(`PLAYWRIGHT_PROJECT=all`) -- expected: 각 292 passed(기준 289 + 3).
- `cargo fmt --all --check`, `cargo clippy --locked --workspace --all-targets --features ideapot-adapters/pg -- -D warnings`, `cargo test --locked --workspace`, `cargo xtask conformance`, `cargo xtask check-license-headers`, `cargo xtask experience-check` -- expected: 통과(제품 코드는 바뀌지 않았다).

## Auto Run Result

Status: built

- **구현**: 새 spec `e2e/epic-facilitation-initiative.spec.ts`(시험 셋). T1 진행 상태·비공개 경계·진행 프레임의 내용 부재·핵심 질문 초안의 채택, T2 주장 초안(제출 전 기록 없음, 사람이 형태·상태를 골라 제출한 뒤에만 `AI-proposed` 사람 주장), T3 자동 질문의 명시 시작·차감·한도 표시(S-12·S-03)·소진 정지·상향 뒤 재개가 이어 가지 않음·명시 새 시작 한 단위. 각 시험은 마지막에 앱 origin 밖으로 나간 요청이 0임을 확인한다.
- **바뀐 파일**: `e2e/epic-facilitation-initiative.spec.ts`(새), `e2e/support.ts`(새 helper와 `automation-policy.spec.ts`에서 옮긴 `expectAutomatic`·`expectAutomationPanel`, `progressLog`의 선택 인자), `e2e/automation-policy.spec.ts`(두 helper 정의 삭제·import), `e2e/playwright.config.ts`(등록), `README.md`(spec 수 90·baseline 89·테스트 292와 새 spec 설명), 이 계획. 제품 코드(`crates/`)·golden·`*.hex`는 바뀌지 않았다.
- **검토**: Quick 렌즈 1회, 결과 8건(낮음 7·거짓 1). 낮음 7건은 모두 `patch`(관련 구성원 관찰자, 답 marker 누출 검사, 소진 뒤 점검 막힘, 자동 시작 거절의 정확한 서술, 로그 기반 단계 대기, 외부 origin 기준, 응답 본문 읽기 위치)로 적용했고 거짓 1건(멈춘 질문의 `unanswered`)은 반증과 함께 거절했다. 이월한 결과는 없다. 후속 검토는 권하지 않는다(`followup_review_recommended: false` — 패치는 낮음만이다).
- **확인**(증거 `/mnt/build/ideapot-epic14.8-evidence/`):
  - `npm --prefix e2e run check:helpers` 0 violations(90개 스펙), `check:helpers:self-test` 통과.
  - 새 spec: PG·Turso 각 3 passed(약 40초, 시험당 90초에 한참 못 미침; `narrow4/`), `--repeat-each=2` 각 6 passed(`repeat/`).
  - 전체 suite(`PLAYWRIGHT_PROJECT=all`, `existing`과 `sharing-defaults`; `full/`): PG 292 passed, Turso 292 passed(기준 289 + 새 3), 실패·flaky 0. 패치 뒤의 최종 모양으로 돌렸다.
  - `cargo fmt --all --check`, `cargo xtask check-license-headers` PASS, `cargo xtask experience-check` 0 violations. clippy·workspace test·conformance는 이 변경에서 다시 돌리지 않았다: 14.7 최종 gate(`ideapot-epic14.7-evidence/*-final.log`) 뒤 `crates/`·`xtask/`·`Cargo.*`가 바뀐 경로는 0이다.
- **남은 위험**: T3는 `IDEAPOT_QUESTION_LIMIT`에 비례해 질문을 반복한다(기본 10에서 약 20초; 한도를 크게 올린 환경에서는 길어진다). 소진 뒤 두 번째 자동 시작의 거절은 열린 run이 먼저 막으므로 "한도가 막았다"는 주장은 하지 않는다 — 한도만으로 막히는 자동 시작은 `automatic-questions.spec.ts`가 고정한다. 멈춘 run의 질문은 `unanswered`가 된다(제품 동작, 계획의 "미해결 그대로"는 소진·상향·재개 구간에서 단정).
