---
title: '에픽 통합 e2e suite'
type: 'feature'
ticket: '11'
created: '2026-11-01'
status: 'built'
baseline_revision: 'ef6e7aa7374ed9512986f0eb86c470292828a287'
route: 'full'
route_source: 'auto'
risk: 'medium'
review: 'quick'
review_source: 'pinned'
lenses_ran: []
review_loop_iteration: 0
followup_review_recommended: false
context:
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-facilitation-depth/epic-facilitation-depth.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-team-demo/story-kf-2-end-to-end-suite-plan.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-facilitation-depth/story-refactor-sweep-plan.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-facilitation-depth/story-answer-reuse-plan.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-facilitation-depth/story-expert-request-delivery-plan.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-facilitation-depth/story-expert-response-plan.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-facilitation-depth/story-attention-list-plan.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-facilitation-depth/story-individualized-questions-plan.md'
warnings: []
deferred: []
---

<intent-contract>

## Intent

**Problem:** 에픽 4의 엔트리 1–9는 각자 spec(`facilitation-mode`·`answer-reuse`·`expert-request`·`expert-response`·`attention-list`·`breadth-depth`·`individualized-questions`)으로 검증됐지만, 한 사안 안에서 세 사람이 방식 선택 → 기존 답 제시·재질문 → 전문가 요청·응답·범위 있는 재사용 → attention list → 폭·깊이 점검·개별화 이해 확인을 이어 가면서 근거 변경·질문 한도 소진·권한 회수를 겪는 흐름은 어디서도 함께 지나가지 않는다. 엔트리 11(verify)은 이 다중 사용자 흐름이 비공개 노출과 추정된 합의 없이 PG·Turso compose 프로필 모두에서 통과하기를 요구한다(CAP-8, I4, CAP-18, CAP-19, CAP-11).

**Approach:** 새 spec 하나 `e2e/epic-facilitation-depth.spec.ts`에 세 사람(`tracer_owner` = 요청자·사안 소유자, `tracer_observer` = 관련 전문가, `tracer_consultant` = 관련이지만 요청받지 않는 방관자)이 각자 하나의 browser context로 같은 CLI-seed 사안을 여는 시나리오 3개를 둔다: S1 방식·재사용·전문가 교환·attention, S2 폭·깊이 점검·개별화 이해 확인·근거 개정·철회, S3 한도 소진·상향·재개·원 세션 차감·전문가 권한 회수. 모든 여정 동작은 UI로 하고, seed·자료·claim·이의·한도 상향·구성원 제거만 CLI로 한다(기존 spec 관례). 새 spec이 쓰는 helper는 `e2e/support.ts`에서만 가져오며, 지금 한 spec에만 있는 helper는 바이트 그대로 `support.ts`로 옮기고 원래 spec은 import로 바꾼다(4.10 규칙; 테스트 본문·단정·timeout 불변). 제품 코드는 바꾸지 않는다. 체인이 실제 결함을 드러내면 spec에서 우회하지 않고 제품 코드를 최소로 고치고 따로 기록한다.

## Boundaries & Constraints

**Always:**

- spec 하나(`e2e/epic-facilitation-depth.spec.ts`), `test(...)` 셋, 각 `test`는 config 기본 `timeout: 90_000` 안에서 끝난다(`test.setTimeout`으로 90초보다 늘리지 않는다; PG에서 잰 한 시나리오가 60초를 넘으면 늘리지 말고 시나리오를 나눈다). 모든 page는 `signIn`의 `setDefaultTimeout(15_000)`을 쓰고, 다른 프로세스(CLI)가 일으킨 live 변화(자료 개정·철회, `session-limit`, `topic-member remove`)를 기다리는 단정에는 `{ timeout: 30_000 }`을, 그 변화가 일으킨 반영 읽기를 기다리는 `attentionRead`에는 네 번째 인자 `30_000`을 명시한다.
- 세 계정, 계정마다 browser context 하나·page 하나. page 적재는 `signIn`(로그인 화면 → S-01 한 번)과 사안 열기 한 번뿐이고 여정 중 `reload`·S-01(`/`) 재방문을 하지 않는다(S-01 attention 읽기는 계정의 모든 사안을 읽어 반복 실행마다 커진다, 4.7 교훈). 서버 함수에 대한 `expect.poll` 반복은 쓰지 않는다(브라우저 안 `window.sseProbeEvents`에 대한 poll만 허용) — PG 전역 advisory lock 경합을 늘리지 않기 위해서다(4.7·4.9 성능 교훈).
- 단정 순서: 먼저 긍정 대기(서버 응답 `waitForResponse`, 보이는 문구, SSE 알림, 공개 자료 fence), 그 뒤에만 부재 단정(`toHaveCount(0)`, `not.toContain`, `noLeaks`). 다른 구성원의 "없음"은 그 뒤 commit된 공개 자료 알림(fence) 또는 같은 commit이 일으킨 그 page의 반영 읽기 뒤에 한다.
- 누출 검사는 그 page가 스스로 입력하지 않은 문자열만 찾는다(4.6 교훈). 방관자가 자기 입력창에 쓴 질문은 그 page의 비밀 목록에 넣지 않는다.
- 합의 비추정: 어떤 단계(답 사용, 전문가 답, 채택, 이견 표시, attention 읽음 없음)도 다른 사람의 이해 확인·입장·결정 문구를 만들지 않음을 `noUnderstanding`(S-07 기록 없음 + `No decision wording yet.`)과 S-08 문구로 확인한다.
- 사안·자료·질문 문자열은 실행마다 `randomUUID()`로 유일하게 만들어 같은 DB에서 반복 실행(`--repeat-each=2`)해도 서로 간섭하지 않는다. 처음 topic 버전·잔여 질문 수를 하드코딩하지 않고 읽은 값(`topicVersion`)과 `IDEAPOT_QUESTION_LIMIT`(새 세션은 잔여 = 한도)로 계산한다.
- 설정 독립: 개인 알림 설정·배포 공유 기본값을 바꾸지 않고, 그 값에 따라 달라지는 것(`announce`, 공유 미리보기 초기 선택)은 단정하지 않거나(`announce: expect.any(Boolean)`) 명시적으로 고른다(`shareQaWith`가 모든 수신자 checkbox를 직접 정함).
- 체인이 드러낸 결함은 고친다(아래 Design Notes "드러날 수 있는 제품 결함 후보"). 판단 기준: 단정이 4.1–4.9 plan의 확정 계약(문구·상태·권한 규칙)과 같은데 제품이 다르게 동작하면 제품 결함이다 → 제품 코드의 실제 원인을 최소로 고치고, 그 계층(domain/application/web 렌더)의 Rust 테스트로 재현·고정하고, Implementation Notes "발견한 결함"에 증상·원인·수정·테스트를 따로 적는다. 단정이 어느 plan에도 정해지지 않은 동작을 가정했으면 spec을 고치고 Plan Change Log에 근거를 적는다.
- `README.md`의 e2e 절(spec 수, `existing` baseline 수, 새 spec 설명)과 `e2e/playwright.config.ts` testMatch를 갱신한다.

**Never:**

- 결함을 spec에서 우회하기: 재시도 루프, `reload`로 live 실패 가리기, `waitForTimeout`/sleep, 단정 약화·삭제, 순서 바꿔 피하기, `test.skip`/`fixme`, timeout 연장.
- 기존 spec의 `test(...)` 이름·순서·`expect(...)` 단정·대기·timeout 변경(helper 이동에 따른 정의 삭제·import·한 줄 특수화만 허용), 기존 spec의 helper 중 본문이 다른 복사본 합치기(4.10이 다르다고 판정한 `setup`·`ask`(breadth-depth·expert-request·answer-reuse)·attention-list의 `sendRequest`/`answerRequest`·breadth-depth의 `runCheck`·각 spec의 `workbench`/`command`·expert-response·attention-list의 `sentItem`).
- 새 spec 안에 helper 정의(locator const·대기 함수) 두기: 필요하면 `support.ts`에 둔다. spec에 남는 것은 타입, 문구·가짜 모델 상수, `setup`(spec마다 seed가 다름, 4.10 판정)뿐이다.
- 제품 결정이 필요한 변경, 새 의존성, golden·`*.hex` 변경, SQL 직접 쓰기, HTTP API 지름길(여정 동작), 실제 OpenAI, 알림 설정·공유 기본값 변경, S-01 이동.
- `.env*`, `_bmad-output/initiative-ideapot-shared-context/walkthrough-spike-2-1-turso-tracer/` 수정.

## I/O & Edge-Case Matrix

| Scenario | Input / State | Expected Output / Behavior | Error Handling |
|----------|--------------|---------------------------|----------------|
| 방식 선택 (S1) | 소유자가 `Clarification`을 골라 질문 | 응답 `turns[0].facilitation_mode == "clarification"`, 답에 `Facilitation mode: Clarification`·`생성된 내용(검증 아님)`, 제출 뒤 선택이 `""`로 돌아감, 잔여 L−1 | 없음 |
| 본인 기존 답과 재질문 (S1) | 같은 방식으로 정규화상 같은 질문 입력 | 본인 후보 1개(`source: "own"`) 표시, `Ask again` → 후보 사라지고 입력·방식 유지 → 질문 시 차감(잔여 L−2) | 없음 |
| 다른 구성원에게 기존 답 제시 (S1) | 소유자가 Q&A 1을 S-04로 전문가에게만 공유; 전문가가 같은 방식·같은 질문 입력 | 후보 1개(`source: "shared"`, 작성자 소유자, `changed_context: []`, 관점 차이 이유), `Use this answer`는 읽기만(전문가 잔여 L, 이해 확인 없음) | 없음 |
| 방관자 (S1) | 공유받지 않은 방관자가 같은 방식·같은 질문 입력 | 후보 `[]`, 전문가 답 후보 `[]`, 방관자 화면에 소유자 답 marker·전문가 답 없음 | 없음 |
| 전문가 요청 (S1) | 관련 구성원 두 명 중 전문가를 골라 미리보기 뒤 보내기 | 미리보기 8줄(사안·대상·관련 이유·질문·이유·공개 범위·비공유 문구·차감), 보내면 원 세션 잔여 L−3, 전문가에게만 live로 요청과 attention 항목 | 없음 |
| 전문가 응답 (S1) | 전문가가 미리보기 뒤 답 | 요청자에게 live로 `Answered by …`·`Expert answer by … · not your understanding check`, 요청자 attention에 답 항목, 전문가의 요청 항목 끝남, 어느 쪽 잔여도 불변, 이해 확인 없음 | 없음 |
| 범위 있는 재사용 (S1) | 요청자 S-03에 변형 질문, composer에서 방관자 선택, 방관자 S-03 | 요청자에게만 `answer_to_you` 후보; composer는 방관자에게 `[]`; 방관자 `[]`; 이후 공개 자료 등록 뒤 같은 후보가 `changed_context: ["material"]`와 이유 줄 | 없음 |
| attention (S1) | 각자의 S-02 목록 | 요청자: 답 항목 + 이견, 전문가: (답하기 전) 요청 항목 + 이견, 방관자: 이견만(정확히); 어떤 목록 DTO에도 질문·이유·답 본문 없음 | 없음 |
| 개별화 이해 확인 (S2) | 점검(영역 1) → 제안 2개 채택(1개 수정) → 확인 두 번 | 채택은 차감 0; 오해 항목 하나 미표시 → `Alignment held …: 1 key question(s) …`; 모두 답하고 하나를 `I disagree…` → `Aligned at Topic v{v}.` + 이견 비보류 문구; 미해결 이의가 있어도 정렬, 결정 문구 없음 | 없음 |
| 근거 개정 (S2) | CLI `ReviseMaterial`(점검·질문이 쓴 claim의 인용 자료) | 새로고침 없이: Q&A 1 `Evidence changed — regenerate before use`, 제안 Stale 문구·버튼 없음, 집합 Stale 문구·폼에서 빠짐, 본인 재사용 후보 `[]`, 소유자 attention에 claim 재검토·이해 확인 낡음 항목, 전문가·방관자 목록은 이견만 | 없음 |
| 근거 철회 (S2) | CLI `WithdrawMaterial` | 제안·집합 Revoked 문구, 질문·항목 본문이 소유자 화면 어디에도 없음(과거 확인은 `Question no longer available`, 본인 답 유지), claim 재검토 이유가 철회로 바뀜 | 없음 |
| 한도 소진 (S3) | 질문·요청·점검으로 잔여 0 | `Question budget exhausted. Unresolved questions remain.`, 질문·방식·점검 버튼 비활성; 채택은 성공(차감 0); 전문가 답은 소진된 요청자에게 live 도착 | 없음 |
| 한도로 막힌 요청 (S3) | 잔여 0에서 두 번째 요청 | 미리보기 `Not sent now: your question limit is used up…`, `unresolved`·`blocked_by: "question_limit"`, 전문가에게 `expert_request` 알림 없음(fence 뒤), attention 항목 없음 | 없음 |
| 상향·재개·보내기 (S3) | CLI `session-limit --limit L+2` → `Resume session` → `Send now` | 일시중지 문구 → `ready to send` + 요청자 attention `unsent_request` 항목 → 보내면 원 세션 잔여 2→1(전문가 세션 무관), 전문가에게 live 도착, 항목 끝남 | 없음 |
| 권한 회수 (S3) | CLI `topic-member remove`(전문가) | 전문가 `Topic unavailable`; 요청자 화면에서 답 본문 사라짐(`Answered — this answer is no longer available.`), 보류 요청은 `To: a former topic member`·`Pending — the recipient can no longer see…`, 잔여 환불 없음, 요청자 attention 답 항목 끝남(이견 유지), 전문가 답 후보 `[]`, 소유자 집합 Superseded; `Last-Event-ID` replay에 `expert_request`·`ai_session` 없음 | 없음 |
| 비공개 노출 없음 (전 시나리오) | fence 뒤 방관자·전문가 화면 | 다른 사람의 비공개 질문·답 marker·session/turn id·점검·집합·표시·이유가 HTML·접근성 snapshot·title·DTO에 없음 | 단정 실패 = 결함 |

</intent-contract>

## Code Map

- `e2e/epic-facilitation-depth.spec.ts` -- 새 spec(시나리오 3개, `setup`, 타입·상수)
- `e2e/support.ts` -- 새 `workbench(directory, topic, as, action)`(기존 `register`가 이것을 호출하도록 같은 JSON·CLI 인자로 바꿈)과 아래 "옮길 helper" 표의 export
- `e2e/{answer-reuse,expert-request,expert-response,attention-list,individualized-questions,breadth-depth}.spec.ts` -- 옮긴 helper의 정의 삭제·import·한 줄 특수화만(테스트 본문 불변)
- `e2e/playwright.config.ts:5` -- testMatch에 `"epic-facilitation-depth.spec.ts"` 추가(`existing` project에 포함, `sharing-defaults` 앞)
- `README.md:848`(`29 spec files` → `30`), `:862-863` 사이(새 spec 설명), `:874`(`28 baseline` → `29`)
- 참조만(변경 없음): `crates/server/src/test_model.rs:49-109,114-179`(가짜 모델: 답 marker `Synthetic answer marker {hash}`, `Facilitation mode: clarification`, 후속 질문, 점검 coverage·제안 P1/P2), `crates/cli/src/main.rs:893-918`(`admin session-limit`), `crates/domain/src/ai_session.rs:539-569`(`decide_raise_limit`는 올리기만 — `new_limit <= used || <= limit`이면 `InvalidIncrease`; `decide_resume`은 잔여가 있어야 함), `crates/application/src/services/attention/items.rs:139-238,262-400,456-466`(항목 문구), `crates/web/src/expert_request.rs:455-466,1048-1051`(미리보기 한도 줄·보류 상태 줄), `crates/web/src/routes.rs:2118-2153`(소진·일시중지 문구, `Resume session`), `crates/web/src/key_questions.rs:123-126`, `crates/web/src/understanding.rs:317-323`(Stale·Revoked·Superseded 문구), `docker-compose.yml:221-247,300-322`(e2e env: `IDEAPOT_QUESTION_LIMIT` 기본 10, `TRACER_CONSULTANT_PASSWORD` 이미 전달)
- 제품 결함이 발견될 때만: 원인 파일 + 그 계층 테스트(Implementation Notes에 따로 기록)

## Tasks & Acceptance

**Execution:**

- [ ] 1. helper 이동(`support.ts`). 아래 "옮길 helper" 표대로 본문을 바이트 그대로 옮기고(바뀌는 것은 표에 적은 매개변수화·generic 타입뿐) 원래 spec은 정의를 지우고 import한다. 옮기기 전에 표의 "바이트 동일" 묶음을 md5로 다시 확인하고(4.10 방법: 최상위 const·함수 본문 해시), 다르면 그 복사본은 옮기지 않고 그대로 둔 뒤 Plan Change Log에 적는다. 쓰지 않게 된 import·type은 지운다. 증명: 이동 전후 `--list` 출력(이름·파일·project, 줄·열 제외)이 같고, spec 파일 diff에 새 `test(`/`expect(` 줄이 없다.
- [ ] 2. 새 spec `e2e/epic-facilitation-depth.spec.ts`: 아래 Design Notes의 `setup`과 S1·S2·S3를 그대로 구현한다. 시작 검사: `IDEAPOT_CLI`와 세 `TRACER_*_PASSWORD`가 없으면 throw, `IDEAPOT_QUESTION_LIMIT`이 4 미만이면 `Epic integration scenarios require IDEAPOT_QUESTION_LIMIT >= 4`로 throw.
- [ ] 3. `e2e/playwright.config.ts` testMatch 등록, `README.md` 수·설명 갱신(Design Notes "README 문장").
- [ ] 4. 실행: 새 spec을 PG·Turso compose에서 `--repeat-each=2`로, 이어서 두 프로필 전체 suite를 돌린다. 시나리오별 소요 시간을 Implementation Notes에 적는다. 실패가 제품 결함이면 Boundaries의 기준대로 고치고 기록한 뒤 전체 gate를 다시 돈다.

**Acceptance Criteria:**

- Given RustFS를 쓰는 PG compose(`--profile e2e`)와 Turso compose(`--profile turso-e2e`), when 등록된 전체 suite를 돌리면, then 각 73 passed(`existing` 72 + `sharing-defaults` 1; 설정 spec 30개)이고 새 spec의 세 테스트가 각각 90초 안에 통과한다.
- Given 같은 DB, when 새 spec을 `--repeat-each=2`로 돌리면, then 6 passed다(유일한 fixture로 반복 간섭 없음).
- Given 세 구성원, when S1–S3를 지나면, then 비공개 질문·답·점검·집합·표시·요청·응답이 허용된 당사자 밖의 어떤 HTML·접근성 snapshot·title·응답 DTO·SSE 알림에도 없고, 어떤 단계도 다른 사람의 이해 확인·입장·결정 문구를 만들지 않는다.
- Given 기준 commit, when `--list`를 비교하면, then 기존 70개 테스트의 이름·파일·project가 같고 새 테스트 3개만 더해진다; 기존 spec diff에 새·변경 `test(`/`expect(` 줄이 없다.
- Given 기준 commit, when `git diff <baseline> --stat -- '*.hex' crates/domain/tests/golden/`을 보면, then 출력이 없다. 제품 코드 diff는 비어 있거나, 비어 있지 않으면 Implementation Notes "발견한 결함"의 항목마다 재현 테스트와 함께 대응된다.

## Implementation Notes

**구현 결과.** 제품 코드 변경 없음(결함 발견 없음). 새 spec `e2e/epic-facilitation-depth.spec.ts`(`test` 3개, 세 사람, 시나리오마다 새 seed·context 3개)와 `e2e/support.ts` helper 이동, `e2e/playwright.config.ts` testMatch(`s07-reasons` 뒤·`sharing-defaults` 앞), README(`29 spec files` → `30`, `28 baseline` → `29`, 새 spec 설명 한 문장)를 바꿨다. `test.setTimeout`은 쓰지 않았고 모든 `test`가 config 기본 90초 안에서 끝난다. README에는 테스트 수 문구가 없어 `70→73`을 바꿀 곳이 없었다(spec 수 문구만).

**발견한 결함.** 없음. 후보 8개(topic 공통 질문 0개 + Current 개인 집합만 있는 S-07 확인, 점검 관점 기록 근거 개정 시 제안·집합 Stale, 소진된 세션의 채택, 소진된 요청자의 전문가 답 live 수신, `session-limit` 상향·재개 뒤 `unsent_request` 항목 출현·소멸, 공유 수신자 = 요청 수신자 범위, 구성원 제거의 Superseded·attention 답 항목 종료, viewer별 attention 집합)는 모두 계획대로 통과했다. 한 가지 계획 가정이 틀렸고(아래 Plan Change Log) 결함이 아니라 spec 가정이었다.

**helper 이동.** "옮길 helper" 표대로 `support.ts`로 옮기고 원래 spec 여섯 개는 정의를 지우고 import·한 줄 특수화로 바꿨다: `workbench`(`register`가 `workbench(directory, topic, "tracer_owner", …)`를 호출, JSON·CLI 인자 동일), `answerMarker`, `facilitationMode`·`reuseCandidates`·`earlierAnswer`·`perspectiveReason`, `findReuseCandidates<C>`, `shareQaWith`, `composer`·`requestPreview`·`sentList`·`sentItem`·`incoming`·`expertOpener`·`notShared`, `composeExpertRequest`, `sendExpertRequest<P, R>`, `incomingItem`·`incomingState`·`answerForm`·`answerPreview`·`expertReuse`·`reusedExpert`·`commandId`·`expertCandidateKeys`, `sendExpertAnswer<P, I>`, `answerExpertRequest`, `lookupExpertAnswers<C>`·`findExpertAnswers<C>`, `attention`·`attentionItems`·`itemByKey`·`attentionRead<L>`(기본 timeout 60_000 유지), `understanding`·`privateBlock`·`latestCheck`·`checkOpener`·`checkForm`·`checkResult`·`proposalsOf`·`reviewForm`·`understand`·`disagree`, `readyUnderstanding`·`topicVersion`·`openReview`, `runBreadthDepthCheck<P, S>`·`adoptKeyQuestions<P, S>`·`submitUnderstanding<A>`. 표와의 차이: (1) 제거된 모든 줄이 `support.ts`에 고정 문자열로 그대로 있는지(md5 대신 줄 단위 `grep -F`)와 나머지 제거 줄이 표의 매개변수화·generic 줄뿐인지 확인했다; (2) 쓰지 않게 된 import(`attention-list`의 `Request`·`Response` type, `individualized-questions`의 `ready`·`privatePanel`·`UnderstandingPayload` type, 표의 `checkResult as result`는 그 spec이 `result(`를 더 쓰지 않아 import하지 않음)를 지웠다; (3) `answerMarker`의 매개변수 타입은 표대로 구조 타입이고 `incomingState`의 `request`는 `{ request_id: string }`, `lookupExpertAnswers`·`findExpertAnswers`는 `C extends object`다; (4) 새 spec이 필요로 하는 순수 읽기 helper 둘(`attentionReasons(list)` = 이유 정렬 배열, `qaArticle(page, question)` = 질문이 정확히 같은 private Q&A article)은 spec에 정의를 두지 않으려고 `support.ts`에 새로 두었다(표에 없는 추가). 기존 spec의 `test(`·`expect(` 줄은 바뀌지 않았다(`git diff <baseline>` grep 출력 없음); `--list`는 줄·열을 뺀 비교에서 기존 70개 동일 + 새 3개(73 tests / 30 files).

**새 spec 구현 대 계획.** 계획의 S1·S2·S3를 단계 순서대로 구현했고 `test` 이름은 계획과 같다. 다른 점: (1) S2 단계 7의 claim 재검토 이유(Plan Change Log); (2) 전역 점검 몇 개를 계획보다 엄격하게 했다(S1 단계 10·S3 단계 6의 `kinds`는 이 사안의 `material` 뒤만이 아니라 probe 이후 전체에서 `expert_request`·`ai_session`·`share` 부재를 확인); (3) S3 단계 10에서 전문가의 `expert_request` 알림이 2개 이상이 될 때까지 브라우저 안 `kinds`를 poll한다(서버 함수 poll 아님); (4) 계정 로그인·사안 열기는 계정마다 순차이고 각 page는 `signIn`(S-01 한 번)과 사안 열기 한 번만 적재하며 `reload`·S-01 재방문은 없다; (5) 시작 검사 두 개(`IDEAPOT_CLI`·세 `TRACER_*_PASSWORD`, `IDEAPOT_QUESTION_LIMIT >= 4`)는 계획 문구 그대로다.

**실행 결과(작업 환경 시각 2026-11-01).** PG compose(`--profile e2e`, 매 실행 전 `down -v`): 새 spec 첫 실행에서 S2만 실패(위 가정, 수정 후 해결) → 수정 뒤 3 passed(시나리오별 13.2s / 8.9s / 21.2s) → `--repeat-each=2` 6 passed(15.1·10.7·18.7s, 15.0·10.5·18.3s) → 이동 helper spec 여섯 개 + 새 spec 22 passed(새 spec 15.9s / 10.2s / 20.2s; answer-reuse 네 개 7.9–9.4s, attention-list 14.2·13.9·5.6s, breadth-depth 7.3·4.7·10.6s, expert-request 7.0·11.4·18.5s, expert-response 9.1·11.1·14.5s, individualized-questions 9.2·5.6·8.9s). Turso compose(`--profile turso-e2e`): 새 spec 3 passed(9.6s / 4.7s / 7.9s) → `--repeat-each=2` 6 passed(9.7·5.6·7.3s, 9.5·5.1·8.4s) → 이동 helper spec 여섯 개 19 passed(전부 12초 미만). 모든 시나리오가 60초(분할 기준)·90초(`timeout`)보다 한참 아래다. 실행 뒤 두 프로필 모두 `down -v` 했다. 임시 `tsc --noEmit`(`@types/node`는 로컬 다른 도구 설치본, `noUnusedLocals`)에서 이번 변경이 만든 오류는 없고, 남은 `attention-list`의 미사용 `remaining` import는 기준 commit에도 있었다.

**남은 일.** 두 프로필의 전체 suite(73 passed 기준)는 이 작업에서 돌리지 않았다(위 부분 집합만): 오케스트레이터의 전체 gate가 필요하다. `sharing-defaults`·`kf2-demo` 등 이동에 관여하지 않은 spec은 건드리지 않았다.

## Plan Change Log

- S2 단계 7(철회)의 "claim 재검토 이유가 철회로 바뀜"은 확정 계약이 아니라 계획의 가정이었고 PG에서 실패했다(첫 실행: 철회 뒤 읽기의 O 이유 집합이 `Evidence you cited changed after you recorded this claim.`·`The topic changed after your understanding check at Topic v{v} (2 change(s)).`·이견이고 `Evidence you cited was withdrawn or became unavailable.`는 없었다). 근거: `story-attention-list-plan.md` Design Notes "C2 판정이 여러 개 동시에 참이면 `claim_review_need`의 우선순위는 Private → CitedEvidenceChanged → EvidenceUnavailable"(`crates/wire/src/workbench.rs:213-223`). 이 claim은 인용 버전 v1이고 자료는 v2로 개정된 뒤 철회되었으므로 두 조건이 함께 참이라 이유는 개정 쪽으로 남는 것이 확정 계약이며, application 테스트 `a_claim_whose_cited_evidence_changed_is_its_contributors_item_until_reviewed`가 철회 문구를 보는 것은 claim을 v2로 재검토한 뒤 철회한 경우다. 그래서 spec은 철회 뒤 소유자 집합을 `{claim 재검토(개정 문구 유지), 이해 확인 낡음(`(2 change(s))` — 개정과 철회 두 변경이 센다), 이견}`로 단정하고 철회 문구는 단정하지 않는다. 결함이 아니므로 제품 코드는 바꾸지 않았다.
- README의 "70→73 tests" 문구는 README에 없어 spec 수(29→30)·baseline 수(28→29)만 갱신했다.

## Review Triage Log

### 2026-11-01 - Review pass (haiku-5.5 reviewer)
- verdicts: 0 findings. 공허한 단언, locator·문자열·요청 본문, helper 이동의 동치성, S2 step 7 기대 변경의 정당성(4.7 attention 우선순위) 모두 결함 없음. 일부 `attentionRead` 대기가 `() => true`라 변경 이전 읽기에 풀릴 수 있으나 이후 단언은 어느 쪽이든 성립해 약한 위험으로만 기록.

## Design Notes

**선례와 범위.** epic-inputs-and-change의 `tickets.toml`(엔트리 1–16)에는 에픽 통합 e2e 엔트리가 없다(마지막이 16 Refactor sweep). 그래서 선례는 1.14 KF-2(`story-kf-2-end-to-end-suite-plan.md`: 세 사람·격리 context·CLI seed는 계정·구성원·관련성·처리 승인만, 여정은 UI, 유일 fixture, 누출 검사는 HTML·접근성·title)와 4.10이 정한 helper 규칙이다. 에픽 4 spec들이 각 엔트리의 경계 사례를 이미 덮으므로 이 spec은 경계 사례를 반복하지 않고 **엔트리 사이의 이음새**(한 사람이 공유 수신자이자 전문가 요청 수신자, 소진된 세션에서 채택·전문가 답, 한도 상향 뒤 attention 항목, 근거 변경이 AI 답·점검·집합·attention·재사용에 동시에 미치는 영향, 권한 회수가 요청·응답·attention·집합·replay에 동시에 미치는 영향)를 지난다.

**한도 소진 방법(코드에서 확인한 사실).** `admin session-limit`은 한도를 **올리기만** 한다: `decide_raise_limit`이 `new_limit <= questions_used || new_limit <= question_limit`이면 `InvalidIncrease`(`crates/domain/src/ai_session.rs:539-550`). 따라서 소진은 실제 차감(질문·전문가 요청·점검, 각 1)으로 만들고, `session-limit`은 소진 뒤 상향(→ 일시중지 `exhausted && !resumed`) 단계에 쓴다. compose 기본 한도 10에서 S3는 질문 7번을 더 한다; 4.10 PG 로그(`/tmp/ideapot-410-e2e-pg.log`)에서 질문 9번을 하는 `breadth-depth` 세 번째 테스트가 9.5s, 한도 시나리오 `expert-request` 세 번째가 13.8s, attention 두 테스트가 14.2s·16.7s였으므로 세 시나리오는 각각 20–45s로 예상한다(90s 한도 안). 한도를 크게 올린 환경에서는 S3가 한도에 비례해 길어진다(기존 `breadth-depth`·`expert-request`와 같은 성질; README에 요구 조건 `≥ 4`만 적는다).

**옮길 helper(새 spec이 쓰는 것만; 원본은 한 spec의 바이트 그대로).** 표의 "원본 spec 변경"은 그 spec에서 바뀌는 유일한 줄들이다. generic 타입 매개변수는 4.10의 `ask<S>`·`incomingRead<T>` 관례다.

| `support.ts` export | 원본 | 원본 spec 변경 |
|---|---|---|
| `workbench(directory, topic, as, action): { target_id: string }` | 새(기존 `register` 본문의 일반형) | 없음. `register`는 같은 `RegisterMaterial` JSON을 `workbench(directory, topic, "tracer_owner", …)`로 보냄 |
| `answerMarker(session: { turns: { answer: { evidence: string[] } }[] })` | `answer-reuse:361` = `expert-request:426`(동일) | 두 spec에서 정의 삭제, import |
| `facilitationMode`, `reuseCandidates`, `earlierAnswer`, `perspectiveReason` | `answer-reuse:21-23,25`의 `mode`·`candidates`·`earlierAnswer`·`perspectiveReason`(`turn`은 남김) | `import { facilitationMode as mode, reuseCandidates as candidates, earlierAnswer, perspectiveReason }` |
| `findReuseCandidates<C>(page, question): Promise<C[]>` | `answer-reuse` `find` | `const find = (page: Page, question: string) => findReuseCandidates<Candidate>(page, question);` |
| `shareQaWith(page, members: readonly string[], recipient: string)` | `answer-reuse` `shareTurn`(`handles.slice(1)` → `members`, `handles[1]` → `recipient`) | `const shareTurn = (page: Page) => shareQaWith(page, handles.slice(1), handles[1]);` |
| `composer`, `requestPreview`, `sentList`, `sentItem`, `incoming`, `expertOpener`, `notShared` | `expert-request:25-31`(`preview` → `requestPreview`, `opener` → `expertOpener`; `sentItem`은 `filter({ hasText: question })`판) | `import { composer, requestPreview as preview, sentList, sentItem, incoming, expertOpener as opener, notShared }` |
| `composeExpertRequest(page, index, recipient, question, reason)` | `expert-request` `compose`(`handles[1]` → `recipient`) | `const compose = (page: Page, index: number, question: string, reason: string) => composeExpertRequest(page, index, handles[1], question, reason);` |
| `sendExpertRequest<P, R extends { question: string }>(page): Promise<{ payload: P; sent: R }>` | `expert-request` `sendRequest` | `const sendRequest = (page: Page) => sendExpertRequest<CreateRequest, ExpertRequest>(page);` |
| `incomingItem`, `incomingState`, `answerForm`, `answerPreview`, `expertReuse`, `reusedExpert`, `commandId`, `expertCandidateKeys` | `expert-response:25,29,38-40,42-44`(`candidateKeys` → `expertCandidateKeys`; `declineForm`은 남김) | 정의 삭제·import. 같은 파일의 `composer`·`requestPreview`·`sentList`·`incoming`·`opener`(바이트 동일)도 삭제하고 import(`expertOpener as opener`). `sentItem`(`Question: ` 접두판)은 남김 |
| `sendExpertAnswer<P, I>(page): Promise<{ payload: P; result: I }>` | `expert-response` `sendAnswer` | `const sendAnswer = (page: Page) => sendExpertAnswer<AnswerCommand, Incoming>(page);` |
| `answerExpertRequest(page, request: { request_id: string; topic_id: string; question: string }, answer, requester)` | `expert-response` `answerRequest`(`handles[0]` → `requester`) | `const answerRequest = (page: Page, request: ExpertRequest, answer: string) => answerExpertRequest(page, request, answer, handles[0]);` |
| `lookupExpertAnswers<C>(page, accept, action)`, `findExpertAnswers<C>(page, question)` | `expert-response` `lookup`·`findExpert` | `const lookup = …lookupExpertAnswers<AnswerCandidate>(…)`, `const findExpert = (page: Page, question: string) => findExpertAnswers<AnswerCandidate>(page, question);` |
| `attention`, `attentionItems`, `itemByKey`, `attentionRead<L>(page, scope, accept, timeout = 60_000)` | `attention-list:56,58-59`(`announcement`는 남김), `attentionRead`(본문 그대로, 반환 `list`만 `L`) | 정의 삭제, `import { attentionRead as readAttention, … }` + `const attentionRead = (page: Page, scope: string \| null, accept: (list: AttentionList) => boolean, timeout?: number) => readAttention<AttentionList>(page, scope, accept, timeout);`. 같은 파일의 `composer`·`requestPreview`·`incoming`·`commandId`(바이트 동일)도 import |
| `understanding`, `privateBlock`, `latestCheck`, `checkOpener`, `checkForm`, `checkResult`, `proposalsOf`, `reviewForm`, `understand`, `disagree` | `individualized-questions:69-79`(`opener` → `checkOpener`, `result` → `checkResult`) | `import { checkOpener as opener, checkResult as result, … }` |
| `readyUnderstanding(page)`, `topicVersion(page)`, `openReview(block, name)` | `individualized-questions` `readyAll`·`topicVersion`·`openReview` | `readyUnderstanding as readyAll` import, 나머지 같은 이름 |
| `runBreadthDepthCheck<P, S>(page)`, `adoptKeyQuestions<P, S>(page, review)`, `submitUnderstanding<A>(page, target)` | `individualized-questions` `runCheck`·`adopt`·`submitCheck` | `const runCheck = (page: Page) => runBreadthDepthCheck<CheckPayload, Session>(page);` 등 한 줄 특수화 |
| (위 `checkOpener`·`checkForm`) | `breadth-depth:33-34`의 `opener`·`checkForm`이 바이트 동일 | `import { checkOpener as opener, checkForm }`; `results`·`result`·`runCheck`·`ask`·`register`는 본문이 달라 그대로 |

옮기지 않는 것: 각 spec의 `setup`·타입·문구 상수, `observeWrites`/`observeChecks`/`observeAdoptions`(대상 URL이 다름), `sentRead`·`remainingCount`·`reloadUnderstanding`(새 spec이 쓰지 않음), 4.10이 다르다고 판정한 복사본 전부. `facilitation-mode`·`live-updates`·`kf2-demo`·`consensus`·`alignment-stance`·`stale`·`sharing*`·`objection*`·`withdrawal`·`attachments`·`offline-records`·`private-revision`·`ai-stale`·`invariant-impact`·`s07-reasons`·`partial-perspective`·`smoke`·`tracer`·`topic-workbench`·`access-boundary`·`ai-session` spec은 건드리지 않는다.

**새 spec의 공통 `setup(browser)`** (세 시나리오가 같은 세계를 쓴다; 실패 시 context·임시 디렉터리 정리는 기존 `setup`의 try/catch 모양 그대로):

- 임시 디렉터리 `ideapot-epic-depth-`, context 3개. `unique = randomUUID()`, 제목 `Epic facilitation depth ${unique}`, 목적 `Clarify a pilot decision with facilitation modes, experts and personal checks`.
- seed: `fixtures/tracer.json`에 `{ handle: "tracer_consultant", password_env: "TRACER_CONSULTANT_PASSWORD" }` 추가, topic 하나 `{ key: "epic-depth-${unique}", owner: "tracer_owner", title, purpose, members: ["tracer_observer", "tracer_consultant"], related: [{ handle: "tracer_observer", reason: "Reviews pilot evidence ${unique}" }, { handle: "tracer_consultant", reason: "Reviews pilot costs ${unique}" }] }`, `data_processing.approved_topics = [key]`. `run(["seed", "--fixture", path, "--json"])`에서 topic id와 owner·consultant account id를 읽는다(없으면 기존 spec과 같은 문구로 throw).
- CLI(`workbench`)로, page를 열기 전에: (1) 소유자 자료 M `RegisterMaterial { filename: "evidence.md", title: "Pilot evidence ${unique}", body: "# Pilot evidence ${unique}", audience: "Topic members", original_location: null, source_revision: null, authored_at_micros: null }`; (2) 소유자 claim C `RecordClaim { body: "The pilot evidence supports a May start ${unique}", form: "Claim", state: "Uncertainty", evidence: [{ material_id: M, version: 1 }], condition: null, scope: null, review_result: null }` — 불확실성 claim이라 질문 prompt와 점검의 관점 기록에 들어가 M 개정이 둘 다 stale로 만든다; (3) 소유자 claim D(`Pilot costs are covered ${unique}`, 근거 없음); (4) 방관자 `RaiseObjection { claim_id: D, version: 1, cited_evidence: null, reason: "The cost sample is too small ${unique}" }`; (5) 소유자 `MaintainObjection { objection_id, version: 1, known_reason: "The owner keeps the claim ${unique}" }`; (6) 소유자 `ResolveObjection { objection_id, version: 2, claim_version: 1, status: "Unresolved", known_reason: null, state: "Uncertainty", evidence: [], condition: null, result: "Members still disagree ${unique}" }`(attention-list 첫 테스트와 같은 순서·값). 결과: 모든 구성원의 S-02 attention에 미해결 이견 하나.
- page마다 `signIn` → `/topic/${topic}` → `readyUnderstanding` → 이견 항목(`Reason: An objection by tracer_consultant remains unresolved.`)이 `attentionItems`에 1개 보일 때까지(긍정 대기; 첫 `p`가 `Important · Dissent and conditional premises`).
- 반환: `directory, unique, title, topic, ownerId, consultantId, material: M, pages, as(handle, action)`(= `workbench(directory, topic, handle, action)`), `removeExpert()`(= `run(["admin", "topic-member", "remove", "--topic", topic, "--actor-id", ownerId, "--member-handle", "tracer_observer"])`), `close()`.

이하 `L` = `IDEAPOT_QUESTION_LIMIT`, `O`/`E`/`B` = 소유자/전문가/방관자 page, `dissent` = `An objection by tracer_consultant remains unresolved.`.

**S1 — `test("a chosen facilitation mode, existing answers, an expert exchange and each member's attention list stay scoped and presume no agreement")`**

1. `probe(B)`; 첫 알림 `resync` 대기.
2. O: `openSession` → `facilitationMode(O).selectOption("clarification")` → `ask(O, Q)`(Q = `Which pilot evidence should we trust ${unique}`). 응답 `turns[0].facilitation_mode == "clarification"`; 그 Q&A article에 `Facilitation mode: Clarification`과 `[data-component="ai-generated-notice"]` = `생성된 내용(검증 아님)`; `facilitationMode(O)` 값 `""`; `Remaining questions: L-1`. `marker1 = answerMarker(session)`.
3. O: `shareQaWith(O, ["tracer_observer", "tracer_consultant"], "tracer_observer")`(Q&A 1만 전문가에게).
4. O: 방식 clarification → `findReuseCandidates(O, V)`(V = `Q.toUpperCase() + "?"`) → 1개 `{ source: "own", author: "You", facilitation_mode: "clarification" }` → `Ask again` → `reuseCandidates(O)` 0, 입력 V·방식 clarification 유지 → `ask(O, V)` → `turns[1].facilitation_mode == "clarification"`, `Remaining questions: L-2`.
5. E: `openSession` → clarification → `findReuseCandidates(E, Q)` → `[{ source: "shared", author: "tracer_owner", changed_context: [] … }]`, 항목에 `perspectiveReason` → `Use this answer`(`read_reuse_candidate` 응답 ok) → `earlierAnswer(E, "tracer_owner")`에 marker1; E `Remaining questions: L`; `noUnderstanding(E)`.
6. O: 먼저 후보 확인 — `expertOpener(O, 1)` 클릭(`list_expert_candidates` 응답이 두 관련 구성원 `[tracer_observer, tracer_consultant]`과 각 참여 이유), `Expert request` 폼의 radio 2개·둘 다 미선택 → `Cancel`(composer 0). 이어서 `composeExpertRequest(O, 1, "tracer_observer", Qe, Re)`(Qe = `Which pilot evidence needs an expert ${unique}?`, Re = `The rollout depends on that evidence ${unique}`). 미리보기 `p` 8줄: `Topic: ${title}`, `To: tracer_observer`, `Related because: Reviews pilot evidence ${unique}`, `Question: ${Qe}`, `Reason: ${Re}`, `Visible to: you and tracer_observer only`, `notShared`, `Sending uses 1 of the ${L-2} questions left in this private session.`.
7. 보내기 전에 대기 등록: `incomingRead(E, topic, items => items.length === 1)`, `attentionRead(E, topic, list => list.items.some(i => i.reason === "tracer_owner asked you a clarification question."))`. `sendExpertRequest(O)` → `sent.status == "pending"`, `recipient_can_see == true`; `Remaining questions: L-3`. E: 받은 요청 1개(`From: tracer_owner`, `Question: Qe`, `Reason: Re`, `Visible to: you and tracer_owner only`); incoming 항목 키 = `["context_topic_version","question","reason","request_id","requester","sent_at_micros"]`; attention 항목 `{ category: "expert_requests", importance: "normal", impact: "tracer_owner is waiting for your answer.", action: "Answer it or tell tracer_owner you cannot answer.", links: [{ label: "Open the request", anchor: "incoming-expert-question-${request_id}" }], read: false, announce: expect.any(Boolean) }`, E 목록의 이유 집합 = {요청, dissent}. incoming 응답 본문에 `session_id`·두 turn id·V가 없고, attention 응답 본문에 Qe·Re·Q·V·`session_id`가 없다.
8. 대기 등록: `attentionRead(O, …answered)`, `attentionRead(E, list => list.items.every(i => i.category !== "expert_requests"))`. `answerExpertRequest(E, sent, A, "tracer_owner")`(A = `Expert answer ${unique}`). O: `sentItem(O, Qe)`에 `Answered by tracer_observer.`, `#sent-expert-answer-label-${id}` = `Expert answer by tracer_observer · not your understanding check`, `Answer: A`; O attention 항목 `{ reason: "tracer_observer answered your request.", impact: "An expert answer is available to you. It is not your understanding check.", action: "Read the answer.", links: [{ label: "Open your request", anchor: "sent-expert-question-${id}" }] }`, O 이유 집합 = {답, dissent}, `attention(O)`에 A 없음; E 이유 집합 = {dissent}; O `L-3`, E `L` 불변; `noUnderstanding(O)`, `noUnderstanding(E)`.
9. 범위 있는 재사용: `found = findExpertAnswers(O, Qe.toLowerCase())` → `[{ request_id, source: "answer_to_you", author: "tracer_observer", requester: "You", question: Qe, answer: A, context_topic_version: any, changed_context: [] }]` → `Use this answer`(`read_expert_answer_candidate` 응답이 같은 후보) → `reusedExpert(O, "tracer_observer")`에 `Answer: A`; `L-3` 불변. O composer: `expertOpener(O, 1)` → `lookupExpertAnswers(O, body => body.question === Qe && body.recipient_id === consultantId, …방관자 radio check·`Question for the expert` = Qe…)` → `[]`, composer reuse 영역(`[aria-labelledby="composer-expert-reuse-heading"]`) 0 → `Cancel`.
10. fence: 대기 등록 `attentionRead(B, topic, () => true, 30_000)` → `register(directory, topic, "Fence material ${unique}")` → B 화면에 fence 제목, `kinds(B)`에 이 사안의 `material` 뒤 `expert_request`·`ai_session`·`share` 없음, B attention 읽기 이유 집합 = {dissent}(정확히)이고 응답 본문에 `request_id`·Qe·Re·A 없음, `incoming(B)` 0, `noLeaks(B, [Q, V, marker1, Qe, Re, A, session_id, sent.request_id])`(B는 아직 아무것도 입력하지 않았다). 같은 fence 뒤 O: `findExpertAnswers(O, Qe)` → `[{ ...found[0], changed_context: ["material"] }]`와 `Context changed since this answer: material`(재질문 이유 표시).
11. 방관자 조회(입력은 B 자신의 것이므로 이후 B 누출 검사에서 Q·Qe는 제외): B `openSession` → clarification → `findReuseCandidates(B, Q)` → `[]`, `reuseCandidates(B)` 0 → `findExpertAnswers(B, Qe)` → `[]` → `noLeaks(B, [marker1, A, Re, V])`.
12. E 비노출: `noLeaks(E, [V, session_id, sent.source_turn_id])`(E가 입력한 것은 Q뿐; Q&A 2와 세션 식별자는 공유되지 않음).
13. 합의 비추정: `noUnderstanding`을 O·E·B 모두에.

**S2 — `test("a breadth and depth check's private questions hold only their owner's alignment until changed evidence makes them stale and then revoked")`**

1. O: `openSession` → clarification → `ask(O, Q2)`(Q2 = `How firm is the pilot evidence ${unique}`); `v = topicVersion(O)`.
2. O: `checkOpener` → `Add area` → `Area 1` = `Pilot scope ${unique}` → `runBreadthDepthCheck` → `remaining == L-2`, `breadth_depth_checks[0].proposals` = `{ status: "current", questions: [P1 areaQuestion+[costPoint], P2 recordQuestion+recordPoints], replaces_current: false }`(가짜 모델 계약). `latestCheck(O)` 0개(점검은 정렬을 만들지 않음).
3. `openReview(proposalsOf(O, 1), "Review proposed questions")` → `Question 1` = `Owner question ${unique}` → `adoptKeyQuestions` → 응답 `remaining == L-2`, `adopted_for_topic_version == v`; 상태 `Added 2 question(s) to your understanding check for Topic v${v}.`; `privateBlock(O)`에 `For Topic v${v}, from your breadth and depth check 1.`.
4. `form(understanding(O), "Check understanding")`(topic 공통 질문은 없음; 집합만으로 확인) → group `Your private key questions (only you can see these)` 보임, 라디오 기본 미선택. 두 질문에 답, `costPoint`·`recordPoints[0]` `I understand`, `recordPoints[1]` 미표시, `Reason` → `submitUnderstanding` → 요청 `personal.answers[*].marks == [["understood"], ["understood","unmarked"]]` → `latestCheck` 첫 줄 `Alignment held at Topic v${v}: 1 key question(s) unanswered or unclear.`, `Not marked` 1개.
5. 다시: 두 질문 답, `costPoint` `I disagree or have an objection`, `recordPoints` 둘 `I understand` → `Aligned at Topic v${v}.`, `Disagreement you marked does not hold your alignment.`, `You marked: I disagree or have an objection` 1개. 방관자의 미해결 이의(attention의 dissent)가 남아 있어도 정렬된다. O 화면 `No decision wording yet.`(정렬은 결정 동의가 아님).
6. 근거 개정. 대기 등록: `attentionRead(O, topic, list => reasons(list) ⊇ {"Evidence you cited changed after you recorded this claim.", /^The topic changed after your understanding check at Topic v${v} \(/ }, 30_000)`, `attentionRead(E, …, () => true, 30_000)`, `attentionRead(B, …, () => true, 30_000)`. `as("tracer_owner", { ReviseMaterial: { material_id: M, version: 1, filename: "evidence.md", body: "# Pilot evidence v2 ${unique}", reason: "Pilot evidence revised ${unique}" } })`. 새로고침 없이(30s 명시) O: S-07 머리 `Topic v${v+1} ·`; Q2의 Q&A article에 `Evidence changed — regenerate before use`; `proposalsOf(O, 1)`에 `These proposals are out of date because evidence they used changed. Run a new check to get current questions.`와 버튼 0개; `privateBlock(O)`에 `Your private key questions are out of date because evidence they used changed. They are not required now. Run a new breadth and depth check for current questions.`·`ol` 0개; 확인 폼에 개인 질문 group 0개; `latestCheck` 첫 줄은 여전히 `Aligned at Topic v${v}.`(이력). O 이유 집합 = {claim 재검토, 이해 확인 낡음, dissent}. O clarification → `findReuseCandidates(O, Q2)` → `[]`(stale 답 제외). E·B: M 기록에 `Version 2`(fence) → 각 attention 이유 집합 = {dissent}(정확히) → `noLeaks(E|B, [Q2, "Owner question ${unique}", areaQuestion, recordQuestion, costPoint, ...recordPoints, 두 확인의 이유·답, "Your private key questions", "Aligned at Topic", "Alignment held at Topic", "You marked:"])`, `noUnderstanding(E)`, `noUnderstanding(B)`.
7. 철회. 대기 등록 `attentionRead(O, list => reasons ∋ "Evidence you cited was withdrawn or became unavailable.", 30_000)`. `as("tracer_owner", { WithdrawMaterial: { material_id: M, reason: "Pilot evidence withdrawn ${unique}" } })` → O: 제안 `These proposals are no longer available because access to a source they used changed.`, 제안 `li` 0·버튼 0; `privateBlock` `Your private key questions are no longer available because access to a source they used changed. They are not required now.`·`ol` 0; `latestCheck`(v의 Aligned)에 `Question no longer available` 2개와 본인 답 유지; O `page.content()`·접근성 snapshot에 `Owner question ${unique}`·areaQuestion·recordQuestion·costPoint·recordPoints 없음(O가 이 문자열을 입력한 검토 폼은 채택 뒤 DOM에 없다). 끝으로 세 page 모두 `No decision wording yet.`.

**S3 — `test("an exhausted session still adopts questions and receives an expert answer, a raised limit sends the held request from the originating session, and removing the expert hides it everywhere")`**

1. `probe(E)`, `probe(B)`; 각 첫 알림 `resync`; `beforeSend = (await events(E))[0].id`.
2. O: `openSession` → clarification → `ask(O, Q3)` → `L-1`. `composeExpertRequest(O, 1, "tracer_observer", R1q, R1r)`(R1q = `First expert question ${unique}`) → 미리보기 마지막 줄 `Sending uses 1 of the ${L-1} questions left in this private session.` → `sendExpertRequest` → pending, `L-2`; E `incoming` 1개.
3. O: `L-3`번 `ask(O, "Budget question ${i} ${unique}")` → `Remaining questions: 1` → `checkOpener` → (영역 없이) `runBreadthDepthCheck` → `remaining == 0`; O에 `Question budget exhausted. Unresolved questions remain.`, `askButton(O)`·`checkOpener(O)`·`facilitationMode(O)` 비활성.
4. 소진 상태에서 채택: `openReview(proposalsOf(O, 1), "Review proposed questions")` → 그대로 `adoptKeyQuestions` → 응답 `remaining == 0`, 상태 `Added 2 question(s) to your understanding check for Topic v${v}.`(`v = topicVersion(O)`), `privateBlock`에 P1 `How would you explain operating cost in your own words?`. `noUnderstanding(O)`.
5. 한도로 막힌 요청: `composeExpertRequest(O, 1, "tracer_observer", R2q, R2r)`(R2q = `Second expert question ${unique}`; R1q·R2q는 서로의 부분 문자열이 아님 — `sentItem`이 `hasText` 부분 일치) → 미리보기 마지막 줄 `Not sent now: your question limit is used up. It will be saved as unresolved until you send it later.` → `sendExpertRequest` → `{ status: "unresolved", blocked_by: "question_limit", recipient_can_see: false }`, `sent_at_micros` 없음; `sentList(O)` status `Request saved as unresolved; it was not sent.`; 항목 마지막 줄 `Unresolved — not sent because the question limit is used up. After an admin raises the limit and you resume the session, send it.`, `Send now` 0개; `L` 0.
6. fence: `register(… "Fence material ${unique}")` → E·B에 이 사안 `material` 알림 → `kinds(E)`의 `expert_request` 정확히 1개(R1 발송)·`ai_session` 없음; `kinds(B)`에 `expert_request`·`ai_session` 없음; E `incoming` 항목 1개이고 R2q 없음.
7. 소진된 요청자에게 전문가 답: 대기 `attentionRead(O, …"tracer_observer answered your request.")` → `answerExpertRequest(E, sent1, A1, "tracer_owner")` → O `sentItem(O, R1q)`에 `Answered by tracer_observer.`·`Answer: A1`(live), O 잔여 0, 답 항목 확인.
8. 상향: `run(["admin", "session-limit", "--session", session_id, "--limit", String(L + 2), "--actor-id", ownerId])` → (30s 명시) O R2 항목 마지막 줄 `Unresolved — not sent because the session is paused. Resume the session, then send it.`, S-03 `The session is paused. Resume to continue asking questions.`, `Remaining questions: 2`, `askButton(O)` 비활성.
9. 재개: 대기 `attentionRead(O, list => reasons ∋ "Your request to tracer_observer was saved but not sent.")` → `Resume session`(`resume_topic_ai_session` 응답 ok) → R2 `Unresolved — ready to send.`, `askButton(O)` 활성; attention 항목 `{ category: "expert_requests", impact: "tracer_observer has not received it.", action: "Send it from your private session." }`.
10. 보내기: 대기 `incomingRead(E, topic, items => items.length === 2)`, `attentionRead(O, list => !reasons ∋ unsent)` → R2의 `Send now`(`send_expert_request` 요청 본문 `{ session_id, request_id, command_id }`) → 응답 `status: "pending"`, `recipient_can_see: true` → O `Remaining questions: 1`(원 세션에서 차감; E는 세션을 열지 않았다), R2 항목 `Pending — tracer_observer can see this request. No response yet.`; E incoming 2개(R2q 포함), `kinds(E)`의 `expert_request` 증가.
11. 권한 회수: 대기 `attentionRead(O, list => reasons(list) == {dissent}, 30_000)` → `removeExpert()` → E `Topic unavailable`(30s 명시); O: R1 항목 `Answered — this answer is no longer available.`·A1 없음·`#sent-expert-answer-label-…` 0; R2 항목 첫 줄 `To: a former topic member`, 마지막 줄 `Pending — the recipient can no longer see this request. The question it used is not returned.`; `Remaining questions: 1`(환불 없음); O attention 이유 집합 = {dissent}; `findExpertAnswers(O, R1q)` → `[]`; `privateBlock(O)`가 `^Your private key questions were for Topic v${v}; the topic is now at v(\d+)\.`(구성원 제거가 topic을 전진시켜 Superseded); `noLeaks(O, [A1])`.
12. replay: `probe(E, beforeSend)` → `access_recheck`가 2개 이상 쌓일 때까지(브라우저 안 poll), 첫 알림 `access_recheck`, 전체 kind에 `expert_request`·`ai_session` 없음; `noLeaks(E, [R1q, R1r, A1, R2q, R2r])`.
13. 방관자: fence 제목이 보인 상태에서 `incoming(B)` 0, `noLeaks(B, [Q3, R1q, R1r, A1, R2q, R2r, costQuestion, recordQuestion, session_id])`, `noUnderstanding(B)`.

**README 문장(영문, `attention-list.spec.ts` 설명 바로 뒤):** `` `epic-facilitation-depth.spec.ts` (the epic's three-member integration: an explicit clarification question, an own re-ask and a shared answer offered to the related expert but not the bystander, a previewed expert request answered with attribution and answer reuse limited to the two parties, each member's own attention items with the unresolved dissent shown to all, a breadth and depth check whose adopted private questions hold only their owner's alignment until a marked disagreement aligns it, a cited-evidence revision and withdrawal making the answer, check and private questions stale and then revoked, an exhausted session that still adopts questions and receives an expert answer while a limit-blocked request stays unresolved until a limit raise, resume and explicit send debit the originating session, and the expert's removal hiding the request, answer and attention items live and in `Last-Event-ID` replay; nothing records anyone's understanding, stance or agreement; requires `IDEAPOT_QUESTION_LIMIT` ≥ 4), `` 그리고 `29 spec files` → `30 spec files`, `runs the 28 baseline specifications` → `runs the 29 baseline specifications`.

**드러날 수 있는 제품 결함 후보(이 spec이 처음 함께 지나는 이음새).** 발견되면 Boundaries의 기준대로 고치고 기록한다.

1. topic 공통 핵심 질문이 0개이고 Current 개인 집합만 있는 S-07 확인(4.9 계약 "topic 질문이 없어도 Current 집합이 있으면 제출 가능") — 지금까지 렌더·application 테스트만 있었다(폼 disclosure 존재, submit, held 줄 수).
2. 점검의 관점 기록(불확실성 claim)이 인용한 자료 개정 → 제안 `Stale`·집합 `Stale`(Superseded보다 우선) — application 테스트만 있었고 S-03·S-07 live 반영은 e2e 미검증.
3. 소진된 세션에서 S-03 `Review proposed questions` 버튼·`adopt_key_questions` 경로가 소진을 이유로 막히지 않는지(도메인은 허용).
4. 소진된 요청자 세션의 보낸 요청 목록이 전문가 답을 live로 받는지(`ChangeKind::ExpertRequest` 구독이 세션 상태와 무관한지).
5. 다른 프로세스의 `session-limit` 상향과 재개 뒤 attention `unsent_request` 항목의 live 출현·`Send now` 뒤 소멸 — 이 항목 종류는 e2e에 처음 나온다.
6. 같은 구성원이 S-04 공유 수신자이자 전문가 요청 수신자일 때 공유 Q&A가 4.3 후보·4.6 전문가 답 후보·composer 후보의 범위를 넓히지 않는지.
7. 다른 구성원 제거가 topic을 전진시켜 소유자 집합을 Superseded로 만드는 S-07 live 반영, 그리고 같은 제거가 소유자 attention의 답 항목을 끝내는지(4.7 `[defer]` "attention의 전문가 교환 live 읽기"와 겹친다 — 항목이 다음 반영 읽기에서 사라지면 계약 충족이고, 사라지지 않으면 결함).
8. viewer별 attention 항목 집합이 정확히 계획과 같은지(소유자: 답·claim 재검토·이해 확인 낡음·이견 / 전문가: 요청·이견 / 방관자: 이견만). 예상 밖 항목이 어느 plan의 계약상 정당하면 spec을 고치고 Plan Change Log에, 계약 위반이면 결함으로 처리한다.

**성능·안정성 주의.** 세 page가 동시에 열려 있어 commit마다 각 page의 workbench·S-07·S-08·attention·S-03 반영 읽기가 돈다(4.7: attention은 topic당 snapshot 1 + 가벼운 읽기 1). 그래서 page 적재·`reload`·S-01·서버 poll을 늘리지 않고, CLI 변경 뒤에는 그 변경이 일으킨 읽기 하나만 `attentionRead`/`incomingRead`로 기다린다. 대기는 항상 동작 전에 등록한다(commit 직후 읽기를 놓치지 않게, `commit`의 관례). CLI 변경 뒤 S-07 폼에 쓰기 전에는 머리의 topic 버전이 바뀐 것을 먼저 확인한다(4.3 `expectTopicVersionOf` 교훈; 이 spec은 개정 뒤 S-07에 쓰지 않는다). 전역 상태: 처리 승인은 seed가 이 사안에 새로 기록하고(기존 spec과 같은 관례), 알림 설정·공유 기본값은 읽기만 한다.

**사용자 결정:** 없음. 테스트만 더하는 엔트리이고, `session-limit`이 올리기만 한다는 점은 코드에서 확인한 사실이라 소진은 실제 차감으로 만든다.

## Verification

**Commands:** (`set -o pipefail`, run-owned 로그, 더미 env는 `IDEAPOT_CLI=/bin/false IDEAPOT_QUESTION_LIMIT=10` + 모든 `TRACER_*_PASSWORD`·`DEMO_*_PASSWORD=x`)

- 이동 전 기준: `npx --prefix e2e playwright test --config=e2e/playwright.config.ts --list` 출력 저장 -- expected: 70 tests / 29 files
- 이동 뒤·새 spec 뒤 같은 명령 -- expected: 기존 70개 이름·파일·project 동일(줄·열 제외), 새 `epic-facilitation-depth.spec.ts` 3개 추가 → 73 tests / 30 files
- 임시 `tsc --noEmit`(4.10 방법) -- expected: 기존 `Promise.withResolvers` lib 오류 하나 외 없음
- `git diff <baseline> -- e2e/ ':!e2e/support.ts' ':!e2e/epic-facilitation-depth.spec.ts' ':!e2e/playwright.config.ts' | grep -E '^\+.*\b(test|expect)\('` -- expected: 출력 없음(`-`쪽 `expect(`는 옮긴 helper 본문 안의 것뿐이고 `support.ts`에 그대로 있음)
- PG: `E2E_PROJECT="ideapot-e2e-pg-$(openssl rand -hex 6)"; docker compose --project-name "$E2E_PROJECT" --profile e2e run --rm --build playwright` -- expected: 73 passed; 이어서 같은 프로젝트에서 `docker compose --project-name "$E2E_PROJECT" --profile e2e run --rm playwright sh -ec 'npm ci --no-audit --no-fund && npx playwright test epic-facilitation-depth.spec.ts --repeat-each=2'` -- expected: 6 passed, 각 90s 미만(시간 기록); 끝나면 `down --volumes`
- Turso: 같은 방식으로 `--profile turso-e2e run --rm --build playwright-turso`와 `run --rm playwright-turso sh -ec '… --repeat-each=2'` -- expected: 73 passed, 6 passed
- `git diff <baseline> --stat -- '*.hex' crates/domain/tests/golden/` -- expected: 출력 없음
- 제품 코드가 바뀐 경우에만(발견한 결함): `cargo fmt --check`, workspace clippy(pg·turso·s3·extract, `-D warnings`), wasm32 clippy, `cargo test --workspace`, `cargo xtask conformance`(memory·PG·Turso), PG ignored suite, `cargo xtask verify`, 라이선스 deny·NOTICE diff, 위 두 compose e2e 재실행 -- expected: 모두 exit 0

**Manual checks (if no CLI):**

- 옮긴 helper마다 `support.ts`의 본문과 원본 spec에서 지운 본문을 나란히 비교해 표의 매개변수화·generic 외 차이가 없는지 본다.
- 새 spec에 locator const·대기 함수 정의가 없고(`setup`·타입·상수만) 모든 helper가 `./support`에서 오는지 본다.

## Auto Run Result

- 결과: built. 2026-11-01.
- 게이트(전부 통과): fmt, clippy(+s3/extract), workspace_test 1172 passed(캐시된 재실행 합계; Rust 코드 변경 없음), local_blob, s3_blob, extraction, pg_ignored, conformance(memory/PG/Turso), xtask_verify, wasm_build, wasm_clippy, license, e2e_pg 73 passed, e2e_turso 73 passed(73개 = 기존 70 + 신규 3).
- 제품 코드·golden 변경 없음. 신규 spec은 PG·Turso에서 반복 실행(`--repeat-each=2`)도 통과.
- 리뷰: haiku-5.5 reviewer 1회, 결함 0건.
