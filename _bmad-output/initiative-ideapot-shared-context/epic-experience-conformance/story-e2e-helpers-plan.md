---
title: 'e2e helper 통합: 표면 이동·폼 열기·준비 대기를 공용 helper 한 곳으로'
type: 'refactor'
ticket: '2'
created: '2026-11-12'
status: 'built'
baseline_revision: '6a122c9e9adc11ea382103a4904ce592161882b5'
route: 'full'
route_source: 'pinned'
risk: 'medium'
review: 'quick'
review_source: 'pinned'
lenses_ran: []
review_loop_iteration: 0
followup_review_recommended: false
context:
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-experience-conformance/epic-experience-conformance.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-experience-conformance/tickets.toml'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/architecture-ideapot-shared-context/architecture-ideapot-shared-context.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/change-ux-conformance-pilot-first/change-ux-conformance-pilot-first.md'
warnings: ['oversized']
deferred: []
---

표기: "확인"은 HEAD `d96219c` working tree에서 읽어 확인한 이름·줄이다. 인벤토리 수치는 같은 트리에서 아래 Design Notes의 규칙 R1–R7 정규식으로 센 값이다(주석 줄 `//` 제외). 이 엔트리는 e2e 테스트 코드와 문서만 바꾼다.

<intent-contract>

## Intent

**Problem:** 64개 스펙 중 57개가 화면 구조에 묶인 선택자(`<details>`/`summary` 문구, `data-component` 래퍼, `data-hydrated` 표지)와 폼 열기·commit·준비 대기·로그인·표면 이동의 사본을 직접 갖고 있다(규칙 위반 459건, 지역 사본 함수 58개, 리터럴 경로 `goto` 154곳). 엔트리 3 이후의 화면 재구성이 이 선택자를 바꾸면 스위트가 대량으로 깨지고(change §2.4 "e2e 결합"), E9와 아키텍처 Consistency Conventions 'UI e2e'("표면 이동과 폼 열기는 `e2e/support.ts`의 공용 helper로만")를 지금은 지키지 못한다.

**Approach:** `e2e/support.ts`에 경로 표(`routes`), 표면 이동(`openLogin`/`signIn`/`openHome`/`openTopic`), 준비 대기 원시 함수와 이름 있는 조합, disclosure 계열, 대기 방식을 명시하는 commit 핵심(`submitForm` + 프리셋)과 표면 locator를 더하고, 스펙의 사본을 변형마다 동작이 같은 공용 helper로 1:1 옮긴다. 정적 검사 `e2e/check-helpers.mjs`(자기 시험 포함)가 스펙 파일에 구조 선택자·사본·리터럴 경로가 다시 생기지 않음을 확인한다. 테스트 수·제목·대기 강도·단언은 그대로다.

## Boundaries & Constraints

**Always:**

- **단일 import 표면.** 공용 helper는 `e2e/support.ts` 한 파일에 둔다(분리하지 않음, Design Notes). 화면 구조 선택자(R1–R4)와 리터럴 경로는 스펙이 아닌 helper 모듈(`e2e/support.ts`, 기존 `e2e/sharing-policy.ts`)에만 남는다.
- **1:1 동치 이동.** 옮긴 사본마다 관찰 가능한 대기와 단언이 같다: 같은 대상(선택자 의미·strict mode 결과), 같은 matcher(`toBeVisible` vs `toHaveAttribute`, `toHaveText` vs `toContainText`, `getByRole("status")` vs `locator('[role="status"]')`), 같은 순서(응답 대기 등록이 클릭보다 먼저), 같은 timeout, 같은 `page.setDefaultTimeout` 적용 여부. 없을 때 실패하던 무조건 클릭(암묵 단언)은 조건부 클릭으로 바꾸지 않는다. 약화도 강화도 하지 않는다. 동치가 선택자 표기만 다른 경우(Design Notes "동치 근거")에만 표기를 통일한다.
- **기존 공용 helper 불변.** `ready`·`form`·`disclosure`·`openDisclosure`·`commit`·`submitTo`·`signIn`·`openSession`·`readyUnderstanding`·`openWorkbench`·`checkResult`·`open*Read` 계열은 시그니처 기본값과 동작이 그대로이며, 새 원시 함수 위로 다시 쓰더라도 바이트 동치다. support.ts 안의 같은 사본(`officialTopic` :684–688, `setupDecisionTopic` :773–778, `openWorkbench` :1555–1558)도 같은 조합으로 모은다.
- **테스트 집합 불변.** 64 spec files / `existing` 63 / backend stack당 176 tests. 테스트 제목·`test.step` 이름·project 배치를 바꾸지 않는다(`--list` 제목 diff 0).
- **배치 순서.** B0(helper·검사) → B1 → B2 → B3 → B4. 각 배치 뒤 그 배치 파일의 검사 0건과 PG compose e2e 전체 통과, B4 뒤 전체 검사 0건과 PG·Turso 둘 다 통과.

**Never:** `crates/`·제품 코드·`docker-compose.yml`·`Dockerfile`·`config/`·`e2e/playwright.config.ts` 변경; 새 테스트·테스트 삭제·제목 변경; 단언 약화(사본의 `expect` 제거, matcher 완화, timeout 증가, 조건부 클릭화); 대기 강화나 변형 통합(예: 모든 commit을 workbench식 전체 대기로); 로케일 고정 구현(엔트리 3), 경험 단언(엔트리 3), CI job(엔트리 12); 비구조 중복의 이동(`ask` 11벌, `topicVersion` 6벌, CLI `seed`/`workbench`/`register`, 문장 상수, fixture `open(browser, label)` 3벌, `signInAll`) — 후보로 기록만; `data-reflected-cursor` 내용 읽기(`[data-reflected-cursor] > p`)·요소 id 선택자·`toHaveURL` 단언의 금지; 이전 세대 파일 삭제(D32); 사용자의 미커밋 변경 hunk 재작성.

## I/O & Edge-Case Matrix

| 상황 | 입력 / 상태 | 결과 |
|---|---|---|
| 완료 트리 | B4 뒤 `npm --prefix e2e run check:helpers` | exit 0, 출력 `0 violations in 64 spec files` 형태 |
| 심은 위반 | 자기 시험의 임시 스펙: R1–R8 각 한 줄 | 각 규칙이 정확히 그 줄을 `file:line Rn` 으로 보고, exit 1 |
| helper 모듈 | 임시 `helper.ts`에 `data-component`, `data-hydrated`, `goto("/x")` | 보고 없음(스펙 파일만 검사) |
| 주석 | 스펙의 `// … closed <details> …` 줄 | 보고 없음 |
| 없는 export | 스펙이 `import { notExported } from "./support"` | R8 보고, exit 1 |
| 지역 사본 | 스펙에 `async function ready(`/`const commit = (…) =>` | R5 보고 |
| 진행 중 배치 | `node e2e/check-helpers.mjs <배치 파일들>` | 그 파일들만 검사, 0건이면 exit 0(전체 검사는 B4 전까지 비0이 정상) |
| 테스트 집합 | baseline과 B4 뒤 `--list`(줄:열 제거) | diff 0, `Total: 176 tests in 64 files` |
| 제품 무변경 | `git diff --name-only <baseline> -- . ':!e2e' ':!README.md' ':!_bmad-output'` | 빈 출력 |
| 부하 flake | compose 실행에서 한 테스트 실패 | 같은 스펙을 baseline·현재 트리에서 `--repeat-each`로 대조해 원인을 가린 뒤 기록; 단언·대기를 바꿔 통과시키지 않음 |

</intent-contract>

## Code Map

- `e2e/support.ts`(2592줄) — 확인: `ready` :25–27(`[data-component="topic-workbench"][data-hydrated="true"]` visible), `settledTopicText` :30, `disclosure` :54–57(`:scope > summary` 정확 일치 regex, 이스케이프 없음), `openDisclosure` :60–64(닫혔을 때만 클릭), `form` :66–69, `commit` :71–84(refresh `read_topic_workbench` 등록 → POST `submit_workbench`+클릭 `Promise.all` → ok → json → `getByRole("status")` `Committed.` → `finished()` → `ready`), `signIn` :86–94(`setDefaultTimeout(15_000)`, exact 이름, `main[data-hydrated="true"]`), `privatePanel` :131, `openSession` :136–140(패널 범위 조건부 클릭), `events`/`kinds` :191–192, `probe` :205, `sentList` :285, `answerPreview` :326, `understanding` :397, `checkResult` :403(`section[data-component="breadth-depth-check"]`), `readyUnderstanding` :409–413, `topicVersion` :415, `decisionPanel` :465, `submitTo` :503–518(`Propose decision wording`이면 status 생략, 끝은 패널 cursor), `checkUnderstanding` :527(`form(understanding(page), …)` — 래퍼 범위 form의 선례), `officialTopic` :668(goto :685), `setupDecisionTopic` :754(goto :773), `impactReview` :981, `openImpactReview` :991, `openAppliedRead` :1007–1030, `openTopicAttention` :1149–1157, `live` :1169, `escape` :1179, `openClientRelay` :1281, `topicLine` :1364, `commitWorkbench` :1408–1413, `loseNextResponse` :1532–1544, `openWorkbench` :1554–1559, `openArtifacts` :1834, `openConcepts` :2035, `openMembersFixture` :2250, `signInMembers` :2283–2290, `openHandoff` :2301, `openSettings` :2346–2355, `notified` :2433, `fakeDocument` :2472. support.ts 안 리터럴 `goto`: :88, :685, :773, :991, :1151, :1281, :1555, :1834, :2035, :2301, :2348.
- `e2e/sharing-policy.ts` — 확인: `expectSharingSelection`이 `[data-component="sharing-default-source"]`를 쓰는 helper 모듈. 검사 대상 아님, 변경 없음.
- `e2e/playwright.config.ts` — 확인: `testMatch` 64개(:5), projects `existing`/`sharing-defaults`(:8–11), `timeout` 90 s(:13), `expect.timeout` 15 s(:14), `workers: 1`(:16), `use`에 `baseURL`·`browserName`·`headless`만 있고 `locale`·`actionTimeout` 없음(:18–22). 변경 없음.
- `e2e/package.json` — 확인: scripts `test`만. 검사 script를 더한다.
- 스펙 사본(확인, 줄 = 정의 시작): Design Notes 인벤토리 표.
- `crates/web/src/workbench.rs:339–340` — 확인: `section { "data-component": "topic-workbench", "data-hydrated", "data-reflected-cursor" }`의 첫 자식이 `header`; `rg -n 'header \{' crates/web/src`는 이 줄과 `components/app_header.rs`뿐(동치 근거 3). 읽기 전용.
- `crates/web/src/routes.rs:2086–2088, 2234, 2335` — 확인: `aria-labelledby="private-ai-heading"` 영역 안의 `Open private session`·`Ask privately` 버튼(동치 근거 4). 읽기 전용.
- `README.md` — 확인: e2e 수치 :964(`64 spec files and 176 tests per backend stack`), `existing` 설명 :1023(`61 baseline specifications` — 실제 63), focused run :1040–1041, PG compose :1053–1058, Turso compose :1072–1077, 네이티브 실행 :1091–1105. 이 문단들은 `### S-12 sharing defaults and CLI-designated administrators`(:870) 절 안에 있다.
- 결정·계약 — 확인: 아키텍처 Consistency Conventions 'UI e2e'(:168, "선택자는 역할과 접근 가능한 이름이 먼저이고 `data-component`는 보조", "표면 이동과 폼 열기는 `e2e/support.ts`의 공용 helper로만", "테스트는 영어 로케일로 고정"), D53, D67, D71; change §2.4 :133, 위험표 :163, A-1 :240, 12.2 행 :419; epic E9·Boundaries.

## Tasks & Acceptance

**Execution:**

- [x] **B0** `e2e/support.ts` — 파일 앞쪽에 "Screen structure" 절을 두고 Design Notes "공용 API"를 더한다: `routes`, `openLogin`/`submitLogin`/`signIn`(옵션), `openHome`, `openTopic`, `openSession`(옵션), `reloadWorkbench`, 준비 원시 함수 `homeReady`·`hydrated`·`reflected`·`versionShown`과 변형별 이름 있는 조합, disclosure 계열(`summaryOf`, `disclosureSummary`, `disclosureSummaryContaining`, `lastDisclosureSummary`, `disclosures`, `isOpen`), `SubmitWait`/`submitForm`과 변형 프리셋, 표면 locator(`workbenchRoot`, `workbenchHeader`, `sharingPreview`, `permissionPanel`, `aiGeneratedNotice`, `aiStaleNotice`, `partialPerspectiveNotice`, `sharedMaterialMetadata`, `feedbackMessage`, `breadthDepthChecks`, `missingMemberPerspectives`, `endsBreadthDepthCheck`). 기존 `ready`·`commit`·`submitTo`·`openWorkbench`·`checkResult`와 support 내부 사본(:684–688, :773–778)을 새 원시 함수 위로 동치 재작성하고 support 안의 리터럴 경로를 `routes`로 바꾼다. 스펙은 건드리지 않는다.
- [x] **B0** `e2e/check-helpers.mjs`(새, 의존성 없는 Node ESM) — Design Notes "정적 검사"의 R1–R8, 인자 없으면 `e2e/*.spec.ts` 전체, 인자 있으면 그 파일만, `--self-test`. `e2e/package.json` scripts에 `"check:helpers": "node check-helpers.mjs"`, `"check:helpers:self-test": "node check-helpers.mjs --self-test"`.
- [x] **B1** (S-02 작업면·로그인, 14 파일, 169건) `topic-workbench`(34), `partial-perspective`(23), `sharing`(31), `sharing-defaults`(22), `live-updates`(15), `smoke`(4), `tracer`(6), `access-boundary`(8), `ai-session`(4), `attachments`(8), `offline-records`(7), `online-material`(3), `connector-credentials`(1), `connector-failures`(3) `.spec.ts` — 매핑 표대로 이동, 지역 사본 삭제, import 추가.
- [x] **B2** (S-07·S-08 패널과 commit 변형, 17 파일, 207건) `alignment-stance`(16), `consensus`(19), `kf2-demo`(21), `stale`(29), `withdrawal`(15), `private-revision`(17), `objection`(8), `objection-ai`(7), `s07-reasons`(9), `invariant-impact`(19), `ai-stale`(8), `premise-links`(6), `epic-officialization`(10), `epic-client-relay`(9), `execution-records`(2), `artifact-prd`(5), `client-relay`(7).
- [x] **B3** (S-03 패널·알림·개념·handoff, 10 파일, 52건) `answer-reuse`(7), `facilitation-mode`(16), `epic-facilitation-depth`(2), `attention-list`(11), `breadth-depth`(3), `individualized-questions`(2), `concept-meanings`(3), `concept-relations`(4), `handoff-delivery`(2), `scope-objection`(2).
- [x] **B4** (경로만, 16 파일, 31건) `artifact-attention`(3), `artifact-impact`(4), `artifact-templates`(1), `artifact-update`(1), `client-relay-attention`(1), `client-relay-correction`(2), `client-relay-interpretation`(5), `client-relay-record`(2), `concept-correction`(1), `epic-artifacts-handoff`(1), `execution-freeze`(1), `expert-request`(3), `expert-response`(1), `handoff-preview`(1), `handoff-redelivery`(1), `impact-review`(3) — 리터럴 `goto`를 `openTopic`/`routes`/기존 `open*` helper로.
- [x] **B4** `README.md` — :1041 뒤에 e2e helper 규약 문단 하나(스펙은 표면 이동·폼 열기·commit·준비 대기를 `e2e/support.ts` helper로만 하고 구조 선택자를 쓰지 않음, 검사 명령과 자기 시험, 배치별 파일 인자 사용), :1023의 `61`을 `63`으로 정정. :964 수치(64/176)는 그대로.
- [x] **B4** `_bmad-output/initiative-ideapot-shared-context/deferred-work.md` — 비구조 중복(Never 목록)과 이 엔트리가 남긴 변형 프리셋 통합 후보를 12.13 정리 후보로 한 항목에 적는다.
- [x] 각 배치 — Implementation Notes에 지운 사본마다 "사본 → 공용 helper, 동치 근거 번호" 한 줄을 남긴다(리뷰의 약화 점검 기준).

**Acceptance Criteria:**

- Given B4 뒤의 트리, when `npm --prefix e2e run check:helpers`를 돌리면, then 64개 스펙 모두 0건이고, `check:helpers:self-test`는 R1–R8 심은 위반을 각각 찾고 helper 모듈·주석은 보고하지 않아 exit 0이다.
- Given 지역 `ready`·`form`·`commit`·`submit`·`signIn`·`openSession`·`openTopic`·`openHome`·`reloadWorkbench` 정의, when 스펙 파일을 찾으면, then 하나도 없고 각 사본의 대기·단언은 인벤토리 표의 공용 helper에 같은 순서·matcher·timeout으로 있다.
- Given baseline과 B4의 `--list`, when 줄:열을 지워 비교하면, then 같고 64 files / 176 tests다.
- Given 제품 무변경 diff 명령, when 실행하면, then 출력이 없다(`crates/` 포함 e2e·README·계획 문서 밖 변경 0).
- Given B4 트리, when PG compose e2e와 Turso compose e2e를 차례로 돌리면, then 둘 다 176 passed다.

## Implementation Notes

**구현 방식.** B0(`e2e/support.ts`의 "Screen structure" 절, `e2e/check-helpers.mjs`, `e2e/package.json` scripts)은 직접 구현했다. B1–B4 스펙 이동은 서로 겹치지 않는 파일 묶음을 7개 작업자(A: topic-workbench·partial-perspective·sharing·sharing-defaults / B: B1 나머지 10 / C·D·E: B2 17 / F: B3 10 / G: B4 16)에 나눠 병렬로 했다(support.ts는 B0 뒤 동결, 필요한 helper 요청 메시지는 0건). 정적 검사·`--list` diff·타입 검사(저장소 밖 `/tmp/tsc`의 `typescript@5`, 아래 "검증")는 이동 뒤 한꺼번에 다시 돌렸다.

**baseline 재확인(HEAD `6a122c9`).** 계획의 R1–R8 수치를 새 검사로 다시 세었다(`node e2e/check-helpers.mjs`, B0 직후): 합계 459 = R1 119 · R2 47 · R3 58 · R4 10 · R5 58 · R6 154 · R7 13, 계획과 같다(d96219c 뒤 HEAD 변경은 connector 코드·문서와 `support.ts`·`connector-credentials.spec.ts`뿐이라 수치 변화 없음). R3은 한 줄에 `locator()` 두 번이 있어도 매치마다 1건으로 센다(줄 수는 42, 매치 수는 58). `--list` baseline: 계획 명령 그대로 `/tmp/e2e-list-before.txt` — 마지막 줄 `Total: 176 tests in 64 files`, 더미 env 추가 필요 없음.

**B0 — support.ts 내부 매핑(옮긴 helper의 본문은 동치).**
- `ready`(:25–27) → 같은 본문(`hydratedWorkbench` 상수 경유). 새: `readyWorkbenchCursor`(V2), `readySurface`(V3), `readyTopic`(V4), `readyDecisionHydrated`(V5), `readyUnderstandingVersion`(V6), `readyWithUnderstanding`(V7), 원시 `hydrated`·`reflected`·`versionShown`·`homeReady`.
- `disclosure`·`openDisclosure`·`form`(:54–69) → `disclosures`/`isOpen`/`summaryOf` 위로 재작성, 동작 동일(조건부 클릭 유지).
- `commit`(:71–84) → `submitForm(…, workbenchCommit)`(동일 순서: refresh 등록 → POST+클릭 `Promise.all` → ok(+본문 메시지) → json → `getByRole("status")` `Committed.` → refresh finished → `ready`).
- `submitTo`(:503–518) → `submitForm(…, panelCommit(kind))`(`Propose decision wording`이면 status 생략, 끝은 패널 cursor).
- `signIn`(:86–94) → `openLogin` + `submitLogin` + `SignInOptions` 기본값(`defaultTimeout` 15_000, `waitHydrated` true; 동작 동일).
- `openSession`(:136–140) → `start` 옵션(`"if-shown"` 기본 = 기존 동작, `"always"` = 무조건 클릭).
- `readyUnderstanding`(:409–413) → `hydrated`/`reflected` 위로 재작성(동일 순서).
- `officialTopic`(:684–688) → `openTopic(page, topic, readyTopic)`; `setupDecisionTopic`(:773–778) → `page.goto(routes.topic)` + 요청 캡처 + `readyTopic`(응답 대기 등록 순서 유지); `openWorkbench`(:1555–1558) → `openTopic(…, readyTopic)`. `checkResult`(:403) → `breadthDepthChecks`. `topicLine`(:1364) → `workbenchHeader(page).locator(":scope > p")`.
- support 안 리터럴 `goto`(:88, :685, :773, :991, :1151, :1281, :1555, :1834, :2035, :2301, :2348) → `routes.*`.
- 새 프리셋 이름(계획의 C/S 표): `workbenchCommit`(C1) · `understandingCommit`(C2) · `decisionCommit(kind)`(C3) · `topicCommit(kind)`(C4) · `clickCommit`(C5) · `proposalClickCommit`(C6) · `endpointCommit(endpoint)`(C7) · `moduleCommit(module)`(S1) · `resolutionCommit(module)`(S2) · `attributeStatusCommit`(S3) · `panelCommit(kind)`(`submitTo`). 계획의 API 목록에 더해 `relationPrevious`(concept-relations:353용)를 추가했다.

**검사 구성.** `e2e/check-helpers.mjs`: 규칙 R1–R8은 계획 그대로이고, 규칙은 `RULES` 객체로 노출되어 자기 시험이 규칙별로 비공허성을 확인한다: (a) 심은 위반 12줄(R5는 세 형태, R3는 두 형태, R6는 따옴표·템플릿)이 정확히 자기 줄에서 보고됨, (b) 같은 내용의 `helper.ts`·주석 줄·깨끗한 스펙·여러 줄 `import`의 정상 이름은 보고 없음, (c) 여러 줄 import의 없는 이름은 그 이름의 줄에서 R8로 보고됨, (d) R1–R7 각각의 matcher를 비우면 결과가 달라지고 그 규칙이 더는 보고되지 않아야 통과, (e) support에 이름을 추가하면 R8 보고가 사라짐. 주석 건너뛰기는 `//`로 시작하는 줄만이다(블록 주석 안의 선택자는 보고된다). `--self-test` 통과 출력은 `self-test ok: …`.

**동치 판단에서 계획의 사전 판단을 따른 곳(전 배치 공통).** 각 스펙의 지역 `expect = baseExpect.configure({ timeout: 15_000 })`는 `playwright.config.ts`의 `expect.timeout` 15 s와 같아 공용 helper 안 단언의 timeout이 달라지지 않는다. 응답 대기를 `goto`보다 먼저 등록하거나 `Promise.all` 안에서 `goto`하는 사이트는 `openTopic`으로 바꾸지 않고 `page.goto(routes.*)`로 순서를 보존했다. `Reload workbench` 클릭 뒤 `ready`만 기다리던 사이트(topic-workbench, attachments, offline-records, online-material)는 `reloadWorkbench`(읽기 응답 finished까지 대기해 더 강함)로 바꾸지 않고 그대로 뒀다. `goto("/")`에 홈 hydration 대기가 없던 사이트(tracer 리다이렉트 확인, epic-client-relay, artifact-attention 등)는 `openHome`(hydration 대기 포함)으로 바꾸지 않고 `goto(routes.home())`로 뒀다. `ai-stale`·`objection`·`invariant-impact`·`s07-reasons`의 스펙 고유 단언이 든 `open(page, topic)`은 이름을 유지하되(예약 이름 아님) 안에서 `openTopic`을 부른다.

**이동 기록 — 사본마다 "원래 줄 사본 → 공용 helper (동치 근거)"(줄은 이동 전 파일 기준).**

#### B1 (작업자 A: topic-workbench·partial-perspective·sharing·sharing-defaults)
e2e/topic-workbench.spec.ts:421(원래) signIn 사본 → 공용 signIn(…, { defaultTimeout: null }) (변형 A, 동치 근거 2)
e2e/topic-workbench.spec.ts:429(원래) ready V1 사본 → 공용 ready (openTopic 기본 settle 경유) (동일 본문)
e2e/topic-workbench.spec.ts:432(원래) form F1 사본 → 공용 form(page, name) (동일 본문)
e2e/topic-workbench.spec.ts:438(원래) commit C1 사본 → 공용 commit = workbenchCommit (동일 본문, 실패 메시지만 근거 6)
e2e/topic-workbench.spec.ts:39–40,188–189(원래) goto(`/topic/…`)+ready → openTopic(page, topic) (동일 본문)
e2e/topic-workbench.spec.ts:407,411(원래) goto(`/topic/…`) 단독 → openTopic(page, id, null) (동일 본문)
e2e/topic-workbench.spec.ts:59,197,310,318,393(원래) `[data-component="topic-workbench"] header` → workbenchHeader (동치 근거 3)
e2e/topic-workbench.spec.ts:75,340(원래) locator("summary").filter(/^Revise invariant$/).click() → disclosureSummary(x, "Revise invariant").click() 무조건 클릭 유지 (동치 근거 5)
e2e/topic-workbench.spec.ts:248,279(원래) `:scope > details`.last() summary → lastDisclosureSummary(article) (동일 본문)
e2e/topic-workbench.spec.ts:255,269(원래) `#claim-X > details`.last() summary → lastDisclosureSummary(owner.locator(`#claim-X`)) (동치 근거 1)
e2e/topic-workbench.spec.ts:295–296(원래) details.filter(:scope > summary /^Review history$/) + summary 클릭 → disclosure(x, "Review history") + summaryOf(d).click() (동치 근거 5)
e2e/partial-perspective.spec.ts:264(원래) signIn 사본 → 공용 signIn(…, { defaultTimeout: null }) (변형 A, 동치 근거 2)
e2e/partial-perspective.spec.ts:273(원래) ready V1 사본 → 공용 ready (동일 본문)
e2e/partial-perspective.spec.ts:277(원래) form F1 사본 → 공용 form(page, name) (동일 본문)
e2e/partial-perspective.spec.ts:283(원래) commit C1 사본 → 공용 commit (동일 본문, 근거 6)
e2e/partial-perspective.spec.ts:297(원래) openSession 무조건 클릭 + 페이지 전체 Ask privately enabled → openSession(page, "always") (동치 근거 2: privatePanel 범위·askButton)
e2e/partial-perspective.spec.ts:53–54,74–75,92–93,221–222,234–235(원래) goto(`/topic/…`)+ready → openTopic(page, topic) (동일 본문)
e2e/partial-perspective.spec.ts:104,149,316(원래) `[data-component="partial-perspective"]` → partialPerspectiveNotice(x) (동일 본문)
e2e/partial-perspective.spec.ts:163(원래) `[data-component="topic-workbench"]` toHaveAttribute(cursor 값) → workbenchRoot(owner) (동일 본문)
e2e/partial-perspective.spec.ts:185(원래) `[data-component="topic-workbench"] header` → workbenchHeader (동치 근거 3)
e2e/sharing.spec.ts:267(원래) signIn 사본 → 공용 signIn(…, { defaultTimeout: null }) (변형 A, 동치 근거 2)
e2e/sharing.spec.ts:273(원래) ready V1 사본 → 공용 ready (동일 본문)
e2e/sharing.spec.ts:274(원래) form F1 사본 → 공용 form(page, name) (동일 본문)
e2e/sharing.spec.ts:279(원래) commit C1 사본 → 공용 commit (동일 본문, 근거 6)
e2e/sharing.spec.ts:54(원래) goto(`/topic/…`)+ready 루프 → openTopic(page, topic) (동일 본문)
e2e/sharing.spec.ts:67,138,286,295(원래) `[data-component="sharing-preview"]` → sharingPreview(page) (동일 본문)
e2e/sharing.spec.ts:68–70,75,235–237,247,250,252–253(원래) `[data-component="shared-material-metadata"]` → sharedMaterialMetadata(x) (동치 근거 1)
e2e/sharing.spec.ts:135,234(원래) `[data-component="partial-perspective"]` → partialPerspectiveNotice(x) (동일 본문)
e2e/sharing.spec.ts:287(원래) `[data-component="permission-panel"]` → permissionPanel(preview) (동일 본문)
e2e/sharing-defaults.spec.ts:266(원래) signIn 사본(setDefaultTimeout 15 s + hydration) → 공용 signIn 기본값 (변형 B, 동치 근거 2)
e2e/sharing-defaults.spec.ts:275(원래) ready V7 사본 → readyWithUnderstanding (동치 근거 1)
e2e/sharing-defaults.spec.ts:279(원래) form F1 사본 → 공용 form(page, name) (동일 본문)
e2e/sharing-defaults.spec.ts:284(원래) commit C7(endpoint) 사본 → submitForm(page, target, name, endpointCommit(endpoint)) 6곳 (동치 근거 6 / 기본 결정 5)
e2e/sharing-defaults.spec.ts:64,294(원래) goto(`/topic/…`)+ready → openTopic(page, topic, readyWithUnderstanding) (동일 본문)
e2e/sharing-defaults.spec.ts:337(원래) 응답 대기 등록 뒤 goto(`/topic/…`)+ready → page.goto(routes.topic(topic)) + readyWithUnderstanding (순서 보존, 근거 6)
e2e/sharing-defaults.spec.ts:125,139,146,227,243(원래) goto(`/topics/…/sharing-settings`) → page.goto(routes.sharingSettings(id)) (동일 본문; 227은 응답 대기 등록 뒤 순서 유지)

#### B1 (작업자 B: live-updates·smoke·tracer·access-boundary·ai-session·attachments·offline-records·online-material·connector-credentials·connector-failures)
live-updates.spec.ts:168(원래) signIn 사본 → signIn(page, h, p, { defaultTimeout: null }) (변형 A, 동치 근거 2)
live-updates.spec.ts:176(원래) ready 사본(작업면 hydrated + 루트 cursor /.+/) → readyWorkbenchCursor (V2, 동치 근거 1)
live-updates.spec.ts:57-58(원래) goto(`/topic/..`)+ready → openTopic(page, topic, readyWorkbenchCursor) (동일 본문)
live-updates.spec.ts:54,151(원래) goto("/"), goto(`/topic/${uuid}`) (hydration 대기 없음) → goto(routes.home()), goto(routes.topic(uuid)) (동일 본문)
live-updates.spec.ts:81-82(원래) details.filter(:scope > summary /^Revise purpose$/) + :scope > summary 클릭 → disclosure(observer, "Revise purpose") + summaryOf(..).click() (무조건 클릭 유지, 동치 근거 5); 지역 변수 disclosure → revision(가져온 helper 이름과 충돌)
live-updates.spec.ts:90,106(원래) '[data-component="topic-workbench"] header' → workbenchHeader(observer) (동치 근거 3)
smoke.spec.ts:19-25(원래) 인라인 로그인 → openLogin + 기존 heading 단언 + submitLogin(page, handle, password) (변형 A: setDefaultTimeout 없음, hydration 있음, 동치 근거 2)
smoke.spec.ts:28(원래) 작업면 hydrated visible → ready (V1, 동일 본문)
tracer.spec.ts:107(원래) signIn(page, account) 사본 → signIn(page, account.handle, account.password!, { defaultTimeout: null }) 5곳 (변형 A, 동치 근거 2)
tracer.spec.ts:159(원래) goto("/") (로그인 리다이렉트 확인, hydration 대기 없음) → goto(routes.home()) (동일 본문)
tracer.spec.ts:224-225(원래) goto("/") + main hydrated visible → openHome(ownerPage) (동일 본문)
access-boundary.spec.ts:149(원래) signIn 사본 → signIn(.., { defaultTimeout: null }) (변형 A, 동치 근거 2)
access-boundary.spec.ts:85,107,114,165,176(원래) 리터럴 goto(대기 없음) → goto(routes.topic(..))/goto(routes.home()) (동일 본문)
ai-session.spec.ts:164(원래) signIn 사본 → signIn(.., { defaultTimeout: null }) (변형 A, 동치 근거 2)
ai-session.spec.ts:67(원래) goto(`/topic/..`) → goto(routes.topic(topicId)) (동일 본문)
ai-session.spec.ts:139(원래) 경로 배열 `/topic/..` → routes.topic(..) (new URL(path, baseUrl) 유지, 동일 본문)
attachments.spec.ts:567(원래) signIn 사본 → signIn(.., { defaultTimeout: null }) (변형 A, 동치 근거 2)
attachments.spec.ts:83,226,369(원래) goto+ready → openTopic(page, topic) (동일 본문)
attachments.spec.ts:333(원래) :scope > details last summary 클릭 → lastDisclosureSummary(claimRecord).click() (동일 본문)
offline-records.spec.ts:236(원래) signIn 사본 → signIn(.., { defaultTimeout: null }) (변형 A, 동치 근거 2)
offline-records.spec.ts:36(원래) goto+ready → openTopic(page, topic) (동일 본문)
offline-records.spec.ts:111(원래) "details > summary" hasText → disclosureSummaryContaining(missingRecord, "Register new version") (동일 본문)
offline-records.spec.ts:204-205(원래) sharing-preview / permission-panel locator → sharingPreview(member), permissionPanel(preview) (동일 본문)
online-material.spec.ts:70(원래) goto+ready → openTopic(page, topic) (동일 본문)
online-material.spec.ts:161(원래) "details > summary" hasText → disclosureSummaryContaining(record, "Register new version") (동일 본문)
online-material.spec.ts:193(원래) 응답 리스너 등록 뒤 goto → goto(routes.topic(topic)) (순서 유지, 동치 근거 6)
connector-credentials.spec.ts:43(원래) goto+ready → openTopic(page, topic) (동일 본문; 그 외 줄 무변경, 미사용 ready import 제거)
connector-failures.spec.ts:57,293-294(원래) goto+ready → openTopic(page, topic) (동일 본문)
connector-failures.spec.ts:272(원래) "details > summary" hasText 클릭 → disclosureSummaryContaining(record, "Version history").click() (동일 본문)

#### B2 (작업자 C: alignment-stance·consensus·kf2-demo·stale·withdrawal)
alignment-stance:271 signIn 사본 → signIn(page, h, p, { defaultTimeout: null }) (변형 A, 동치 근거 2: 비exact Account handle)
alignment-stance:279 ready(V3 alignment-record) → readySurface(understanding(page)) (동치 근거 1)
alignment-stance:285 form(F2 alignment-record 고정) → form(understanding(page), name) (동치 근거 1)
alignment-stance:296 commit(C2) → submitForm(page, target, name, understandingCommit) (동치 근거 6: ok 메시지에 본문 추가만)
alignment-stance:36-37 goto(`/topic/${topic}`) → openTopic(page, topic, null) (동일 본문, 뒤 ready 순서 유지)
consensus:330 panel 함수 → import decisionPanel as panel (동일 본문)
consensus:331 ready(V3 consensus-panel) → readySurface(decisionPanel(page)) (동치 근거 1)
consensus:337 signIn 사본 → signIn(..., { defaultTimeout: null }) (변형 A, 동치 근거 2)
consensus:345 form(page, component, name) → form(decisionPanel(page) | understanding(page), name) (동치 근거 1; consensus-panel 18곳, alignment-record 2곳(:30, align :356))
consensus:361 commit(C3, kind) → submitForm(page, target, name, decisionCommit(kind)) (동일 본문)
consensus:25/176/239 goto + ready → openTopic(page, topic, page => readySurface(panel(page))) (동일 순서)
consensus:33 인라인 '[data-component="alignment-record"]' → understanding(page) (동일 본문)
kf2-demo:19 panel / :20 understanding 상수 → import decisionPanel as panel, understanding (동일 본문)
kf2-demo:283 signIn 사본 → signIn(..., { defaultTimeout: null }) (변형 A, 이미 exact)
kf2-demo:291 ready(V4) → readyTopic (동일 순서: workbench visible → S-07 attr·cursor → S-08 attr·cursor)
kf2-demo:298 form(page, component, name) → form(workbenchRoot | understanding | decisionPanel(page), name) (동치 근거 1)
kf2-demo:303 commit(C4, kind) → submitForm(page, target, name, topicCommit(kind)) (동일 본문: afterPost 규칙, Propose 상태 생략)
kf2-demo:323 reloadWorkbench 사본 → reloadWorkbench(page, readyTopic) (동일 본문)
kf2-demo:120 '[data-component="partial-perspective"]' → partialPerspectiveNotice(answer) (동일 본문)
kf2-demo:136 '[data-component="sharing-preview"]' → sharingPreview(minseo) (동일 본문)
kf2-demo:235 locator("summary").filter(/^Register new version$/).click() → disclosureSummary(notesRecord, "Register new version").click() (동치 근거 5, 무조건 클릭 유지)
stale:15 panel / :16 understanding 상수 → import decisionPanel as panel, understanding (동일 본문)
stale:37·124·276 인라인 로그인(타임아웃·hydration 없음) → signIn(..., { defaultTimeout: null, waitHydrated: false }) (변형 D, 동치 근거 2)
stale:42-43 goto + workbench data-hydrated 속성 → openTopic(page, topic, null) + hydrated(workbenchRoot(page)) (동일 본문)
stale:129-130 goto + panel data-hydrated 속성 → openTopic(page, topic, null) + hydrated(panel(page)) (동일 본문)
stale:281-282 goto + 인라인 ready(V2) → openTopic(page, topic, null) + readyWorkbenchCursor(page) (동일 본문)
stale:134·138·253 goto(`/topic/${x}`) 단독 → openTopic(member, x, null) (동일 본문)
stale:162·286 summary 필터 클릭 → disclosureSummary(record, "Register new version").click() (동치 근거 5, 무조건 클릭)
stale:189-190 details 필터 + summary 클릭 → disclosure(dependent, "Review claim") + summaryOf(d).click() (동치 근거 5; strict mode상 유일 summary = 직계)
stale:350 form(page, component, name) → form(workbenchRoot | understanding | decisionPanel(page), name) (동치 근거 1; topic-workbench 1곳, alignment-record 2곳, consensus-panel 4곳)
stale:355 submit(S3, target, name) → submitForm(page, target, name, attributeStatusCommit) (동일 본문; page는 target의 페이지)
withdrawal:15 panel / :16 understanding 상수 → import decisionPanel as panel, understanding (동일 본문)
withdrawal:47 인라인 로그인(setDefaultTimeout 15 s, hydration 없음) → signIn(..., { waitHydrated: false }) (변형 C, 동치 근거 2)
withdrawal:204 ready(V5) → readyDecisionHydrated (동일 본문)
withdrawal:55·61·64·101·169 goto + ready → openTopic(page, x, readyDecisionHydrated) (동일 순서); :200 reload 뒤 ready → readyDecisionHydrated(page)
withdrawal:211 submit(S3) → submitForm(page, target, name, attributeStatusCommit) (동일 본문)
withdrawal:74 '[data-component="sharing-preview"]' → sharingPreview(owner); :144 topic-workbench → workbenchRoot(owner) (동일 본문)

#### B2 (작업자 D: private-revision·objection·objection-ai·s07-reasons·invariant-impact·ai-stale)
private-revision.spec.ts:15 `panel` 상수 → `decisionPanel as panel` (동일 본문)
private-revision.spec.ts:36-41 인라인 로그인(setDefaultTimeout, hydration 없음) → `signIn(page, handles[i], passwords[i]!, { waitHydrated: false })` 변형 C (동치 근거 2)
private-revision.spec.ts:43-44·47-48·131 goto+ready → `openTopic(page, topic, readyDecisionHydrated)` (동일 본문)
private-revision.spec.ts:51-52 응답 대기 등록 뒤 goto → `member.goto(routes.topic(topic))` + `readyDecisionHydrated` (순서 유지, 동치 근거 6)
private-revision.spec.ts:58·59·82·83·159 `[data-component="topic-workbench"]` → `workbenchRoot(page)` (동일 본문)
private-revision.spec.ts:64 `summary` 필터 클릭 → `disclosureSummary(record, "Register new version").click()` 무조건 클릭 (동치 근거 5)
private-revision.spec.ts:99 sharing-preview → `sharingPreview(owner)` (동일 본문)
private-revision.spec.ts:105·115 reload+ready → reload + `readyDecisionHydrated` (동일 본문)
private-revision.spec.ts:151 `ready` V5 → `readyDecisionHydrated` (동일 본문)
private-revision.spec.ts:162 `workbench > header > p` → `workbenchHeader(page).locator(":scope > p")` (동치 근거 1·3)
objection.spec.ts:17 `panel` 상수 → `decisionPanel as panel` (동일 본문)
objection.spec.ts:18 `understanding` 상수 → 공용 `understanding` (동일 본문)
objection.spec.ts:224 `signIn(page, index)` 변형 C → `signIn(page, handles[i], passwords[i]!, { waitHydrated: false })` 6곳 (동치 근거 2)
objection.spec.ts:232 `open` → 지역 `open` 유지: `openTopic(page, topic)`(=ready) + `versionShown(panel(page))` (동일 본문)
objection.spec.ts:240 `commit(target, name)` C6 → `submitForm(target.page(), target, name, proposalClickCommit)` 6곳 (동일 본문)
objection-ai.spec.ts:158 `signIn(page, index)` 변형 C → `signIn(..., { waitHydrated: false })` 3곳 (동치 근거 2)
objection-ai.spec.ts:164 `open` (goto + 작업면 hydrated visible) → `openTopic(page, topic)` 직접 호출 6곳, 지역 함수 삭제 (동일 본문)
objection-ai.spec.ts:169 consensus-panel locator → `decisionPanel(page)` (동일 본문)
objection-ai.spec.ts:174 `commit(target, name)` C5 → `submitForm(target.page(), target, name, clickCommit)` 2곳 (동일 본문)
s07-reasons.spec.ts:17-18 `workbench`/`understanding` 상수 → 공용 `workbenchRoot`(ready 안)·`understanding` (동일 본문)
s07-reasons.spec.ts:127 `open` 인라인 로그인+이동 → 지역 `open` 유지: `signIn(page, owner, password!, { waitHydrated: false })` 변형 C + `openTopic(page, topic, readyUnderstandingVersion)` (동치 근거 2)
s07-reasons.spec.ts:137 `ready` V6 → `readyUnderstandingVersion` (open·assertReloadedReason) (동일 본문)
s07-reasons.spec.ts:143 `submit(target, name, module)` S2 → `submitForm(page, target, name, resolutionCommit(module))` 6곳 (동치 근거 6)
invariant-impact.spec.ts:17·19 `workbench`/`consensus` 상수 → `workbenchRoot`/`decisionPanel` (동일 본문)
invariant-impact.spec.ts:18 `understanding` 상수 → 공용 `understanding` (동일 본문)
invariant-impact.spec.ts:74·141 partial-perspective → `partialPerspectiveNotice(x)` (동치 근거 1)
invariant-impact.spec.ts:75·78·131·132·142·146·148·158 ai-stale → `aiStaleNotice(x)` (동치 근거 1)
invariant-impact.spec.ts:183 `signIn(page, index)` 변형 C → `signIn(..., { waitHydrated: false })` (동치 근거 2)
invariant-impact.spec.ts:191 `open` → 지역 `open` 유지: `openTopic(page, topic)`(=ready) + 패널별 `versionShown` + 고유 region 단언 그대로 (동일 본문)
invariant-impact.spec.ts:198 `submit(target, name, module)` S1 → `submitForm(page, target, name, moduleCommit(module))` 7곳, 반환 JSON 유지 (동치 근거 6)
ai-stale.spec.ts:69 `summary` 필터 클릭 → `disclosureSummary(old, "Historical — evidence changed").click()` 무조건 클릭 (동치 근거 5)
ai-stale.spec.ts:118 sharing-preview → `sharingPreview(owner)` (동일 본문)
ai-stale.spec.ts:175 `signIn(page, index)` 변형 C → `signIn(..., { waitHydrated: false })` 3곳 (동치 근거 2)
ai-stale.spec.ts:183 `ready` V1 → 공용 `ready` (동일 본문)
ai-stale.spec.ts:186 `open` → 지역 `open` 유지: `openTopic(page, topic)` + `openSession(page)`(if-shown: 조건부 클릭 → Ask privately enabled, 같은 순서) (동치 근거 2)

#### B2 (작업자 E: premise-links·epic-officialization·epic-client-relay·execution-records·artifact-prd·client-relay)
premise-links:90 `[data-component="feedback-message"]` 인라인 → feedbackMessage(decisionPanel(page)) (동치 근거 1)
premise-links:150 `[data-component="feedback-message"] li` → feedbackMessage(decisionPanel(page)).locator("li") (동치 근거 1)
premise-links:228 earlier.locator(":scope > summary") → summaryOf(earlier) (동일 본문)
premise-links:299 goto(`/topic/${topic}`) (응답 대기 뒤) → page.goto(routes.topic(topic)) (동일 본문, 순서 유지)
premise-links:301–303 readyUnderstanding + decision hydrated + decision cursor 사본 → readyTopic (동일 본문: 5단계 바이트 동일)
epic-officialization:114–115 goto + readyUnderstanding → openTopic(page, other, readyUnderstanding) (동일 본문)
epic-officialization:116 `[data-component="topic-workbench"]` → workbenchRoot(page) (동일 본문)
epic-officialization:119 goto(`/topic/${topic}`) (응답 대기 뒤) → page.goto(routes.topic(topic)) (동일 본문, 순서 유지)
epic-officialization:121–123 readyUnderstanding + decision hydrated + cursor → readyTopic (동일 본문)
epic-officialization:171 `[data-component="topic-workbench"] > header` → workbenchHeader(observer) (동치 근거 1·3)
epic-officialization:255 `[data-component="topic-workbench"] > header` → workbenchHeader(owner) (동치 근거 1·3)
epic-officialization:535 goto(`/topics/${id}/impact`) → outsider!.goto(routes.impact(id)) (동일 본문, 응답 대기 순서 유지)
epic-officialization:544–545 goto + readyUnderstanding → openTopic(consultant, other!, readyUnderstanding) (동일 본문)
epic-officialization:546 `[data-component="topic-workbench"]` → workbenchRoot(consultant) (동일 본문)
epic-client-relay:124 goto(`/topic/${topic}`) (응답 대기 뒤) → page.goto(routes.topic(topic)) (동일 본문)
epic-client-relay:126–128 readyUnderstanding + decision hydrated + cursor → readyTopic (동일 본문)
epic-client-relay:134·174·966 goto("/") (attentionRead 대기 뒤, homeReady 없음) → goto(routes.home()) (동일 본문, openHome 아님)
epic-client-relay:152 `[data-component="topic-workbench"]` → workbenchRoot(page) (동일 본문)
epic-client-relay:162 goto(`/topics/${id}/${screen}`) → goto(screen === "impact" ? routes.impact(id) : routes.clientRelay(id)) (동일 본문)
epic-client-relay:166 CSS 합집합 "section#client-questions, [impact-review] [data-reflected-cursor]" → page.locator("section#client-questions").or(impactReview(page).locator("[data-reflected-cursor]")) toHaveCount(0) (동치 근거 1; .or = 두 집합의 합집합이라 0개 조건 동일)
execution-records:393·496 earlier.locator(":scope > summary") → summaryOf(earlier) (동일 본문)
artifact-prd:106–108·203–205 goto + ready + decision cursor → openTopic(owner, topic) + reflected(decisionPanel(owner)) (동일 본문)
artifact-prd:276 goto(`/topics/${empty}/artifacts`) → observer.goto(routes.artifacts(empty)) (동일 본문; openArtifacts는 읽기 적용 대기가 더해져 사용 안 함)
client-relay:53 지역 topicLine 상수 → 공용 topicLine (동치 근거 4·3)
client-relay:76–78·199–201 goto + ready + decision cursor → openTopic(owner, topic) + reflected(decisionPanel(owner)) (동일 본문)
client-relay:84–85 goto + ready → openTopic(consultant, topic) (동일 본문)
client-relay:434 goto(`/topics/${topic}/client-relay`) (응답 대기 뒤) → page.goto(routes.clientRelay(topic)) (동일 본문)

#### B3 (작업자 F: answer-reuse·facilitation-mode·epic-facilitation-depth·attention-list·breadth-depth·individualized-questions·concept-meanings·concept-relations·handoff-delivery·scope-objection)
answer-reuse.spec.ts:289–295(원래) 인라인 로그인(setDefaultTimeout 15_000 + /login + exact 이름 + waitForURL + main hydrated) → signIn(page, handle, password) 기본값 = 변형 B (동일 본문)
answer-reuse.spec.ts:305(원래) 지역 openSession(page, topic)(goto + ready + 패널 범위 조건부 클릭 + askButton enabled) → 지역 openTopicSession = openTopic(page, topic) + 공용 openSession(page) "if-shown" (동일 본문)
answer-reuse.spec.ts:162 alignment-record toHaveAttribute data-hydrated → hydrated(understanding(member)) (동일 본문, attribute)
answer-reuse.spec.ts:164 alignment-record locator → understanding(member) (동일 문자열)
facilitation-mode.spec.ts:347(원래) 지역 signIn(page, index)(setDefaultTimeout 15_000 + 로그인 + main hydrated) → 호출부에서 signIn(page, handles[i], passwords[i]!) 기본값 = 변형 B (동일 본문)
facilitation-mode.spec.ts:357(원래) 지역 openSession(page, topic)(goto + ready + 페이지 전체 "Open private session" 무조건 클릭 + 페이지 전체 askButton enabled) → 지역 openTopicSession = openTopic(page, topic) + openSession(page, "always") (동치 근거 2: 페이지 전체 ≡ privatePanel 범위)
facilitation-mode.spec.ts:225–226 goto + ready → openTopic(member, approved) (동일 본문)
facilitation-mode.spec.ts:49·55·88·152·159·239·254·319 ai-generated-notice → aiGeneratedNotice(scope) (동일 문자열)
facilitation-mode.spec.ts:235–236 sharing-preview / permission-panel → sharingPreview(owner) / permissionPanel(preview) (동일 문자열)
epic-facilitation-depth.spec.ts:101 ai-generated-notice → aiGeneratedNotice(qaArticle(...)) (동일 문자열)
epic-facilitation-depth.spec.ts:553 goto + readyUnderstanding → openTopic(page, topic, readyUnderstanding) (동일 본문)
attention-list.spec.ts:53(원래) 지역 sentItem의 sent-expert-requests locator → sentList(page).getByRole("listitem").filter({ hasText: `Question: …` }) (동치 근거 4; 공용 sentItem 미사용)
attention-list.spec.ts:415(원래) 지역 openTopic → topicAttention: attentionRead 등록 → openTopic(page, topic)(goto + ready) → read → settings 줄 (동일 본문, 순서 유지)
attention-list.spec.ts:424(원래) 지역 openHome → homeAttention: attentionRead 등록 → openHome(page)(goto("/") + homeReady) → read → settings 줄 timeout 60_000 (동일 본문, 순서 유지)
attention-list.spec.ts:244 observer.goto(`/topic/…`) → openTopic(observer, topic, null) (동일 본문)
attention-list.spec.ts:290 goto(`/topics/…/sharing-settings`) → goto(routes.sharingSettings(id)) (응답 대기 등록 뒤 순서 유지)
attention-list.spec.ts:358 goto + ready → openTopic(page, topic) (동일 본문)
attention-list.spec.ts:438–439 section toHaveAttribute data-hydrated / [data-reflected-cursor] > p 첫째 "Topic v" → hydrated(section) / versionShown(section) (동일 본문)
attention-list.spec.ts:491 expert-answer-preview → answerPreview(page) (동치 근거 4)
breadth-depth.spec.ts:35(원래) results → breadthDepthChecks (동일 문자열)
breadth-depth.spec.ts:37(원래) missingBlock → missingMemberPerspectives (동일 문자열)
breadth-depth.spec.ts:283 goto + ready → openTopic(page, topic) (동일 본문)
individualized-questions.spec.ts:112 evaluate(마지막 자식 && 부모 breadth-depth-check) → endsBreadthDepthCheck(block) (동일 본문)
individualized-questions.spec.ts:456 goto + readyAll(readyUnderstanding) → openTopic(page, topic, readyAll) (동일 본문)
concept-meanings.spec.ts:94–95 goto + ready (openFromTopic 안) → openTopic(page, topic) (동일 본문)
concept-meanings.spec.ts:106 goto(`/topics/…/concepts`) → goto(routes.concepts(topic)) (요청 대기 등록 뒤 순서 유지)
concept-meanings.spec.ts:159 HTMLDetailsElement.open → isOpen(closed) (동일 본문)
concept-relations.spec.ts:164 HTMLDetailsElement.open → isOpen(closedForm) (동일 본문)
concept-relations.spec.ts:314 goto(`/topic/…`) 단독 → openTopic(owner, topic, null) (동일 본문)
concept-relations.spec.ts:353 "details#relation-1-previous > summary" → summaryOf(relationPrevious(relationItem(page, 1), 1)) toHaveText 유지 (동치 근거 1: 체인 ≡ 자식 결합자)
concept-relations.spec.ts:513 goto(`/topics/…/concepts`) → goto(routes.concepts(topic)) (요청 대기 등록 뒤 순서 유지)
handoff-delivery.spec.ts:372 record.locator("details") → disclosures(record(page, 1)) (동일 문자열)
handoff-delivery.spec.ts:594 Promise.all 안 goto(`/topics/…/handoff`) → goto(routes.handoff(topic)) (순서 유지)
scope-objection.spec.ts:601(원래) 별칭 const openTopic 삭제 → 호출부 9곳 openTopicAttention<AttentionList>(page, topic) 직접 호출 (동일 본문)
scope-objection.spec.ts:606 goto(`/topics/…/impact`) → goto(routes.impact(topic)) (응답 대기 등록 뒤 순서 유지)

#### B4 (작업자 G: 경로만 16 파일)
artifact-attention.spec.ts:336 owner.goto("/") (attentionRead 대기 선등록) → owner.goto(routes.home()) (동치 근거 6, 순서 유지)
artifact-attention.spec.ts:346 consultant.goto(`/topic/${topic}`) (대기 선등록) → consultant.goto(routes.topic(topic)) (동치 근거 6)
artifact-attention.spec.ts:358 consultant.goto("/") (대기 선등록) → consultant.goto(routes.home()) (동치 근거 6)
artifact-impact.spec.ts:215 owner.goto(`/topic/${topic}`) 단독 → owner.goto(routes.topic(topic)) (동일 본문)
artifact-impact.spec.ts:270 owner.goto(`/topic/${topic}`) 단독 → owner.goto(routes.topic(topic)) (동일 본문)
artifact-impact.spec.ts:357 observer.goto(`/topics/${outside.topic}/artifacts`) → observer.goto(routes.artifacts(outside.topic)) (동일 본문)
artifact-impact.spec.ts:360 observer.goto(`/topics/${outside.topic}/impact`) → observer.goto(routes.impact(outside.topic)) (동일 본문)
artifact-templates.spec.ts:441 observer.goto(`/topics/${other}/artifacts`) → observer.goto(routes.artifacts(other)) (동일 본문)
artifact-update.spec.ts:461 observer.goto(`/topics/${outside.topic}/artifacts`) → observer.goto(routes.artifacts(outside.topic)) (동일 본문)
client-relay-attention.spec.ts:292 owner.goto("/") (대기 선등록) → owner.goto(routes.home()) (동치 근거 6)
client-relay-correction.spec.ts:525 owner.goto(`/topic/${topic}`) (workbenchRead 선등록) → owner.goto(routes.topic(topic)) (동치 근거 6)
client-relay-correction.spec.ts:723-724 goto + ready(owner) → openTopic(owner, topic) (동일 본문)
client-relay-interpretation.spec.ts:203-204 goto + ready(observer) → openTopic(observer, topic) (동일 본문)
client-relay-interpretation.spec.ts:283-284 goto + ready(observer) → openTopic(observer, topic) (동일 본문)
client-relay-interpretation.spec.ts:369-370 goto + ready(consultant) → openTopic(consultant, topic) (동일 본문)
client-relay-interpretation.spec.ts:520-521 goto + ready(consultant) → openTopic(consultant, topic) (동일 본문)
client-relay-interpretation.spec.ts:589-590 goto + ready(consultant) → openTopic(consultant, topic) (동일 본문)
client-relay-record.spec.ts:317-318 goto + ready(owner) → openTopic(owner, topic) (동일 본문)
client-relay-record.spec.ts:658-659 goto + ready(owner) → openTopic(owner, topic) (동일 본문)
concept-correction.spec.ts:470 observer.goto(`/topics/${other}/concepts`) → observer.goto(routes.concepts(other)) (동일 본문)
epic-artifacts-handoff.spec.ts:989 Promise.all 안 cw.goto(`/topics/${topic}/handoff`) → cw.goto(routes.handoff(topic)) (동치 근거 6, Promise.all 유지)
execution-freeze.spec.ts:493 freshAttention 안 page.goto(`/topic/${topic}`) (attentionRead 선등록, ready는 loaded 뒤) → page.goto(routes.topic(topic)) (동치 근거 6)
expert-request.spec.ts:174 goto + ready(observer) → openTopic(observer, fixture.other) (동일 본문)
expert-request.spec.ts:230 goto + ready(observer) → openTopic(observer, fixture.topic) (동일 본문)
expert-request.spec.ts:344 goto + ready(page) → openTopic(page, topic) (동일 본문)
expert-response.spec.ts:412 goto + ready(page) → openTopic(page, topic) (동일 본문)
handoff-preview.spec.ts:474 consultant.goto(`/topics/${topic}/handoff`) → consultant.goto(routes.handoff(topic)) (동일 본문)
handoff-redelivery.spec.ts:349 Promise.all 안 observer.goto(`/topics/${topic}/handoff`) → observer.goto(routes.handoff(topic)) (동치 근거 6)
impact-review.spec.ts:238-239 goto + readyUnderstanding(owner) → openTopic(owner, topic, readyUnderstanding) (동일 본문, settle=readyUnderstanding)
impact-review.spec.ts:274-275 goto + ready(observer) → openTopic(observer, topic) (동일 본문)
impact-review.spec.ts:646 unavailable() 안 page.goto(`/topics/${topic}/impact`) (응답 대기 선등록) → page.goto(routes.impact(topic)) (동치 근거 6)

**검증(실행한 것만).**
- `npm --prefix e2e run check:helpers:self-test`: exit 0 (`self-test ok: R1-R8 …`). `npm --prefix e2e run check:helpers`: B0 직후 `459 violations in 64 spec files`(계획의 진행 지표와 같음), 이동 뒤 `0 violations in 64 spec files`, exit 0. 배치 파일 인자 검사(`node e2e/check-helpers.mjs <files>`)는 각 작업자가 자기 파일에 대해 0건·exit 0을 확인했다.
- `--list` diff: baseline 명령 그대로 이동 뒤 `diff /tmp/e2e-list-before.txt -` 빈 출력, `Total: 176 tests in 64 files`.
- 타입 검사: 저장소 밖 `/tmp/tsc`(`typescript@5`, `strict`)로 `e2e/*.ts`를 검사 — 이동 전 baseline에도 있던 오류(concept-relations.spec.ts `AsymmetricMatcher` 6건, `withResolvers` 2건)만 남고 새 오류 없음(저장소에 typescript 의존을 더하지 않았다).
- PG compose 전체(`COMPOSE_FILE=docker-compose.yml:/tmp/e2e-gate-override.yml … docker compose --profile e2e run --rm --build playwright`, 새 스택): `176 passed (34.1m)`.
- Turso compose 전체(`… --profile turso-e2e run --rm --build playwright-turso`): 첫 실행 `174 passed, 1 failed, 1 did not run` — 실패는 `topic-workbench.spec.ts:16`의 90 s test timeout(`browserContext.close: Test ended`, 알려진 포화 호스트 flake이고 `sharing-defaults`는 선행 실패로 미실행). 지시된 표준 대응대로 새 스택에서 같은 단계를 다시 돌려 `176 passed (21.2m)`. 단언·대기는 바꾸지 않았다. 각 실행 전후 `docker compose --profile e2e|turso-e2e down -v` 수행, 실행 뒤 남은 컨테이너 없음.
- 제품 무변경: `git diff --name-only`에 `e2e/`·`README.md`·`_bmad-output/…`만 있다(`crates/`·`docker-compose.yml`·`Dockerfile`·`config/`·`e2e/playwright.config.ts` 없음).

**리뷰 점검용 요약.** 약화 후보로 보일 수 있는 사이트는 모두 위 "동치 판단" 문단에 이유와 함께 있다: 로그인 4변형(A `{ defaultTimeout: null }`, B 기본값, C `{ waitHydrated: false }`, D 둘 다)은 사이트마다 원본의 `setDefaultTimeout`·홈 hydration 유무를 읽어 골랐고, 무조건 클릭은 `disclosureSummary(...).click()`으로 남았으며, status matcher(`role` vs `role-contains` vs `attribute`)와 `afterPost` refresh는 프리셋 이름으로 구분된다. 응답 본문 메시지(`expect(ok, await response.text())`)와 JSON 파싱은 POST를 기다리는 모든 프리셋에 공통이다(결정 5; 실패 메시지만 바뀜).

## Plan Change Log

- 2026-11-12 (구현): 검증 순서 편차 — 계획은 각 배치 뒤 그 배치 스펙 이름으로 좁힌 PG 실행을 요구했으나, B1–B4 이동을 서로 겹치지 않는 7개 작업자가 병렬로 끝낸 뒤 배치별 좁힌 PG 실행 대신 PG 전체 1회(176 passed)와 Turso 전체(첫 실행 topic-workbench 알려진 90 s flake 1건, 재실행 176 passed)로 검증했다. 전체 실행이 모든 배치 파일을 포함하므로 검증 범위는 계획 이상이고 약해진 단언·대기는 없다. 배치 단위 파일 인자 검사와 `--list` diff는 이동 뒤 전체로 확인했다.
- 2026-11-12 (구현): 공용 API 보강 — 계획의 목록에 `relationPrevious`(concept-relations:353 `details#relation-1-previous` 용), `clickCommit`·`proposalClickCommit`·`endpointCommit`·`moduleCommit`·`resolutionCommit`·`attributeStatusCommit`·`workbenchCommit`·`understandingCommit`·`decisionCommit`·`topicCommit`·`panelCommit` 프리셋 이름(계획의 C/S 표를 이름으로 확정), `hydratedMarker`·`hydratedWorkbench`(내부) 를 더했다. 본문은 모두 계획의 동치 규칙을 따른다.
- 2026-11-12 (구현): 검사 R3은 줄이 아니라 매치마다 1건으로 센다(계획 합계 459와 맞추기 위해; 줄 기준은 443). 자기 시험은 규칙별 비공허성(규칙 matcher를 비우면 실패)을 추가로 확인한다.

## Review Triage Log

- 리뷰(gpt-6.1-sol 두 lens, gpt-6.1-terra 인수 감사; glm-5.3은 주간 한도 소진으로 사용 불가, 구현자와 다른 모델만 사용): sol 두 lens는 약화·공허 통과·동치 위반 없음(12개 스펙 표본과 매핑 10건 대조). 감사 PATCH 1: R8이 주석 처리된 import를 위반으로 센 것을 고쳤고(자기 시험에 사례 추가), 감사 2·3은 기록 정정이다 — (a) Turso 첫 실행의 `topic-workbench` 90 s 실패는 베이스라인과의 `--repeat-each` 비교로 원인을 확정하지 않았다(문서화된 포화 호스트 flake이고 새 스택 재실행에서 176 통과), (b) 배치별 PG 실행은 하지 못했고 마지막 PG·Turso 전체 실행이 모든 배치 파일을 덮는 것으로 갈음했다(계획 대비 이탈). 이월: 검사 스크립트의 줄 단위 정규식은 따옴표·분할·변수 별칭으로 우회할 수 있다(`deferred-work.md`).

## Design Notes

**인벤토리(사본 패턴 → 사본 파일:정의 줄 → 수 → 공용 대상).**

| 패턴(의미) | 사본 | 수 | 대상 |
|---|---|---|---|
| ready V1: 작업면 hydrated visible | ai-stale:183, partial-perspective:273, sharing:273, topic-workbench:429 | 4 | `ready`(기존, 동일 본문) |
| ready V2: 작업면 hydrated + 루트 cursor `/.+/` | live-updates:176(+ stale:282 인라인) | 1+1 | `readyWorkbenchCursor` |
| ready V3: 래퍼 hydrated visible + 안쪽 cursor, 래퍼 반환 | alignment-stance:279(alignment-record), consensus:331(consensus-panel) | 2 | `readySurface(surface)` |
| ready V4: V1 + S-07 attr·cursor + S-08 attr·cursor | kf2-demo:291(+ support :684–688, :773–778, :1555–1558) | 1+3 | `readyTopic`(`openWorkbench` = goto + `readyTopic`) |
| ready V5: 작업면 attr + S-08 attr | private-revision:151, withdrawal:204 | 2 | `readyDecisionHydrated` |
| ready V6: 작업면 attr + 루트 cursor + S-07 attr + S-07 `Topic v` | s07-reasons:137 | 1 | `readyUnderstandingVersion` |
| ready V7: V1 + S-07 hydrated visible | sharing-defaults:275 | 1 | `readyWithUnderstanding` |
| form F1: 페이지 전체 `details` | partial-perspective:277, sharing-defaults:279, sharing:274, topic-workbench:432 | 4 | `form(page, name)` |
| form F2: `[data-component=X] details` | alignment-stance:285(alignment-record 고정), consensus:345, kf2-demo:298, stale:350(consensus·kf2-demo·stale의 X 인자 호출: consensus-panel 18·alignment-record 7·topic-workbench 4) | 4 | `form(understanding/decisionPanel/workbenchRoot(page), name)` |
| commit C1: workbench 전체 대기 | partial-perspective:283, sharing:279, topic-workbench:438 | 3 | `commit`(기존, 동일 본문) |
| commit C2–C7, submit S1–S3 | alignment-stance:296, consensus:361, kf2-demo:303, objection-ai:174, objection:240, sharing-defaults:284, invariant-impact:198, s07-reasons:143, stale:355, withdrawal:211 | 10 | `submitForm` + 프리셋(아래 표) |
| signIn | 18 정의: access-boundary:149, ai-session:164, ai-stale:175, alignment-stance:271, attachments:567, consensus:337, facilitation-mode:347, invariant-impact:183, kf2-demo:283, live-updates:168, objection-ai:158, objection:224, offline-records:236, partial-perspective:264, sharing-defaults:266, sharing:267, topic-workbench:421, tracer:107 / 인라인 8: answer-reuse:289, private-revision:36, withdrawal:47, stale:37·124·276, s07-reasons:127(`open`), smoke:19 | 26 | `signIn`(옵션) / smoke는 `openLogin`+heading+`submitLogin` |
| 표면 이동+준비 | ai-stale:186, objection-ai:164, objection:232, invariant-impact:191, s07-reasons:127, connector-credentials:37, connector-failures:51, online-material:64(goto+`ready`), answer-reuse:305·facilitation-mode:357·partial-perspective:297(`openSession`), attention-list:415·424(`openTopic`/`openHome`), scope-objection:601(별칭), concept-meanings:92, kf2-demo:323(`reloadWorkbench`) | 15 | `openTopic`/`openHome`/`openSession`/`reloadWorkbench`, 남는 spec 고유 단언은 이름을 바꾼 지역 함수에 |
| 구조 locator 상수 | `panel` 6(consensus:330, kf2:19, objection:17, private-revision:15, stale:15, withdrawal:15), `understanding` 6, `consensus` invariant-impact:19, `workbench` invariant-impact:17·s07:17·private-revision:159, `topicLine` client-relay:53(support :1364와 동일), `sentItem` attention-list:53, `results`/`missingBlock` breadth-depth:35·37 | 21 | `decisionPanel as panel`, `understanding`, `workbenchRoot`, `topicLine`, `sentList`, `breadthDepthChecks`, `missingMemberPerspectives` |

규칙별 위반(스펙 64개 중 57개, 합계 459): R1 `data-component` 119건/28파일(topic-workbench 38, alignment-record 12, shared-material-metadata 11, sharing-preview 10, consensus-panel 9, ai-generated-notice 9, partial-perspective 8, ai-stale 8, 템플릿 `${component}` 3, permission-panel 3, feedback-message 2, sent-expert-requests·expert-answer-preview·breadth-depth-check·missing-member-perspectives 각 1), R2 `data-hydrated` 47/28, R3 `locator()` 문자열의 `details`/`summary` 태그 58/19, R4 `HTMLDetailsElement` 10/10, R5 예약 이름의 지역 helper 정의 58/25(signIn 18, ready 12, commit 9, form 8, submit 4, openSession 3, openTopic 2, openHome 1, reloadWorkbench 1), R6 리터럴 경로 `goto` 154/56(`/topic/{}` 94, `/login` 26, `/` 11, `/topics/{}/sharing-settings` 6, `artifacts`·`impact`·`handoff` 각 4, `concepts` 3, `client-relay` 1, `/topics/{}/{}` 1), R7 준비 대기 `toHaveAttribute("data-reflected-cursor", /.+/)` 13/11. 깨끗한 7개: client-relay-acceptance, client-relay-context, client-relay-result-review, officialization, reconsideration, wording-clarification, wording-refinement. 예상보다 커서 배치로 나눴다(B1 169, B2 207, B3 52, B4 31).

**공용 API(이름은 아래를 쓴다; 본문은 동치만 지키면 구현자 재량).**

```ts
export const routes = { login: () => "/login", home: () => "/", topic: (id: string) => `/topic/${id}`, impact: …, clientRelay: …, artifacts: …, concepts: …, handoff: …, sharingSettings: … };
export type SignInOptions = { defaultTimeout?: number | null /* 기본 15_000, null = 페이지 기본값 유지 */; waitHydrated?: boolean /* 기본 true */ };
export async function openLogin(page: Page): Promise<void>;                       // goto(routes.login())
export async function submitLogin(page, handle, password, options?: SignInOptions); // 채우기·클릭·waitForURL("**/")·homeReady
export async function signIn(page, handle, password, options?: SignInOptions);     // setDefaultTimeout → openLogin → submitLogin (기본값 = 현재 동작)
export async function homeReady(page: Page): Promise<void>;                        // main[data-hydrated="true"] visible
export async function openHome(page: Page): Promise<void>;                         // goto("/") + homeReady
export async function openTopic(page: Page, topic: string, settle: ((page: Page) => Promise<unknown>) | null = ready);
export async function openSession(page: Page, start: "if-shown" | "always" = "if-shown"); // 기존 = "if-shown"
export async function reloadWorkbench(page: Page, settle = ready);                 // kf2-demo:323 동작
export async function hydrated(surface: Locator, how: "attribute" | "visible" = "attribute");
export async function reflected(surface: Locator, at: "inside" | "root" = "inside"); // cursor /.+/
export async function versionShown(surface: Locator);                              // [data-reflected-cursor] > p 첫째 "Topic v" 포함
// 조합: ready, readyWorkbenchCursor, readySurface(surface): Promise<Locator>, readyUnderstanding(기존), readyTopic,
//       readyDecisionHydrated, readyUnderstandingVersion, readyWithUnderstanding (인벤토리 V1–V7)
export const summaryOf = (details: Locator) => details.locator(":scope > summary");
export const disclosureSummary = (scope, name) => scope.locator("summary").filter({ hasText: new RegExp(`^${name}$`) });
export const disclosureSummaryContaining = (scope, text) => scope.locator("details > summary", { hasText: text });
export const lastDisclosureSummary = (scope: Locator) => scope.locator(":scope > details").last().locator("summary");
export const disclosures = (scope) => scope.locator("details");
export const isOpen = (details: Locator) => details.evaluate(e => (e as HTMLDetailsElement).open);
export type SubmitWait = { post?: string; refresh?: { read: string; afterPost?: boolean };
  status: "role" | "role-contains" | "attribute"; replacesForm?: readonly string[]; settle?: (page: Page) => Promise<unknown> };
export async function submitForm<R = { target_id: string }>(page: Page, target: Locator, name: string, wait: SubmitWait): Promise<R>;
```

`submitForm` 순서: `refresh`가 있으면 클릭 전에 읽기 대기 등록(`afterPost`면 POST 응답 뒤 시작한 요청만, kf2-demo:305–316 규칙) → `post`가 있으면 `Promise.all([POST 응답, 버튼 클릭])`, `expect(ok, await response.text())`, JSON 파싱 / 없으면 클릭만 → `name`이 `replacesForm`에 없으면 `Committed.` 확인(`role` = `getByRole("status")` `toHaveText`, `role-contains` = `toContainText`, `attribute` = `locator('[role="status"]')` `toHaveText`) → `(await refresh).finished()` → `settle(page)`. `commit` = `workbenchCommit` 프리셋, `submitTo` = 패널 프리셋으로 재작성(동작 동일).

| 사본 | 프리셋(support에 이름 있는 값/함수) |
|---|---|
| C1 | `workbenchCommit = { post: "submit_workbench", refresh: { read: "read_topic_workbench" }, status: "role", settle: ready }` |
| C2 alignment-stance | `{ post: "submit_understanding", refresh: { read: "read_topic_understanding" }, status: "role", settle: p => readySurface(understanding(p)) }` |
| C3 consensus(kind) | `{ post: submit_${kind}, refresh: { read: read_topic_${kind}_reflected }, status: "role", replacesForm: [Propose decision wording], settle: p => readySurface(decisionPanel(p)) }` |
| C4 kf2-demo(kind) | `{ post: submit_${kind}, refresh: { read: workbench면 read_topic_workbench 아니면 read_topic_${kind}_reflected, afterPost: true }, status: "role", replacesForm: [Propose…], settle: readyTopic }` |
| C5 objection-ai | `{ status: "role-contains" }` |
| C6 objection | `{ status: "role-contains", replacesForm: [Propose…] }` |
| C7 sharing-defaults(endpoint) | `{ post: endpoint, status: "role" }` |
| S1 invariant-impact(module) | `{ post: submit_${module}, status: "role", replacesForm: [Propose…] }` |
| S2 s07-reasons(module) | `{ post: submit_${module}, status: "role", replacesForm: ["Resolve objection"] }` |
| S3 stale, withdrawal | `{ status: "attribute", replacesForm: [Propose…] }` |
| `submitTo`(기존) | `{ post: submit_${kind}, refresh: { read: read_topic_${kind}_reflected }, status: "role", replacesForm: [Propose…], settle: p => reflected(kind 패널) }` |

signIn 변형: A(타임아웃 없음, 홈 hydration 있음) access-boundary·ai-session·alignment-stance·attachments·consensus·kf2-demo·live-updates·offline-records·partial-perspective·sharing·topic-workbench·tracer·smoke → `{ defaultTimeout: null }`; B(둘 다, 현재 공용) facilitation-mode·sharing-defaults·answer-reuse → 기본값; C(타임아웃, hydration 없음) ai-stale·invariant-impact·objection-ai·objection·private-revision·withdrawal·s07-reasons → `{ waitHydrated: false }`; D(둘 다 없음) stale 3곳 → `{ defaultTimeout: null, waitHydrated: false }`. `page.setDefaultTimeout`은 navigation과 action timeout을 함께 바꾸므로(설정에 `actionTimeout` 없음, :18–22) A·D에 15 s를 새로 걸면 포화된 호스트에서 결과가 달라질 수 있다.

인라인 사이트 매핑(대표): `x.locator("summary").filter({ hasText: /^N$/ }).click()` → `disclosureSummary(x, N).click()`(ai-stale:69, kf2:235, private-revision:64, stale:162·286, topic-workbench:75·340) — 무조건 클릭 유지, `openDisclosure`로 바꾸지 않는다; `x.locator(":scope > details").last().locator("summary")`·`` `#claim-${id} > details` `` → `lastDisclosureSummary(x)`(attachments:333, topic-workbench:248·255·269·279); `x.locator("details").filter({has: :scope > summary /^N$/})` → `disclosure(x, N)` + `summaryOf(d).click()`(live-updates:81, stale:189, topic-workbench:295); `earlier.locator(":scope > summary")` → `summaryOf(earlier)`(execution-records:393·496, premise-links:228); `"details > summary", { hasText }` → `disclosureSummaryContaining`(connector-failures:272, offline-records:111, online-material:161); concept-relations:353 → support에 `relationPrevious(page, n)`(`details#relation-n-previous`) + `summaryOf`; `HTMLDetailsElement` → `isOpen`(concept-meanings:159, concept-relations:164); handoff-delivery:372 → `disclosures(record(page, 1))`; individualized-questions:112 → `endsBreadthDepthCheck(block)`; epic-client-relay:166 CSS 합집합 → `page.locator("section#client-questions").or(impactReview(page).locator("[data-reflected-cursor]"))`; epic-client-relay:162 → `routes.impact`/`routes.clientRelay`; ai-session:139 경로 배열 → `routes.topic`; `settledTopicText(page, page.locator(topic-workbench))` → `workbenchRoot(page)`.

**동치 근거(Implementation Notes에서 번호로 인용).**
1. 래퍼 범위 선택자: `page.locator('[data-component="X"] details')` ≡ `page.locator('[data-component="X"]').locator("details")`(체인은 각 매치의 자손을 찾는다). 합성 속성 `[data-component][data-hydrated="true"]` ≡ `surface.and(page.locator('[data-hydrated="true"]'))`; 구현은 원래 CSS 문자열을 support 안에 그대로 둬도 된다.
2. exact 이름: 원본의 비exact `getByRole`/`getByLabel`이 strict mode에서 정확히 한 요소였고 exact 집합 ⊆ 비exact 집합이며 공용 `signIn`이 같은 로그인 화면에서 exact로 통과하므로 같은 요소다. 페이지 전체 `Open private session`/`Ask privately`(ai-stale:188–190, partial-perspective:298–299)와 `privatePanel` 범위도 같은 이유와 routes.rs 중첩으로 같은 요소다.
3. `[data-component="topic-workbench"] header`와 `> header`: 작업면의 `header`는 workbench.rs:340의 직계 자식 하나뿐이다.
4. `topicLine`(client-relay:53)과 `answerPreview`(attention-list:491)는 support 정의와 문자열이 같다. attention-list:53 `sentItem`은 필터가 `Question: …`라서 공용 `sentItem`과 다르므로 `sentList(page).getByRole("listitem").filter({ hasText: \`Question: ${q}\` })`로 쓴다.
5. `disclosureSummary`의 `new RegExp(`^${name}$`)`는 현재 이름들(정규식 특수문자 없음)에서 원본 리터럴 regex와 같다. 공용 `disclosure`와 같은 방식이다.
6. 응답 대기를 클릭 전에 등록하고 클릭 뒤 await(S1·S2)와 `Promise.all`은 같은 응답을 잡는다. POST 대기에서 `response.text()`·JSON 파싱을 항상 하는 것은 실패 메시지와 테스트 쪽 읽기만 바꾼다.

**정적 검사 `e2e/check-helpers.mjs`.** 대상: `e2e/*.spec.ts`(인자 = 파일 목록이면 그 파일들). `//`로 시작하는 줄은 건너뛴다. 규칙: R1 `data-component`; R2 `data-hydrated`; R3 `locator\(\s*(["'\`])…(?<![\w-])(details|summary)(?![\w-])`(같은 따옴표 안); R4 `HTMLDetailsElement`; R5 `^\s*(export\s+)?((async\s+)?function\s+NAME\s*[<(]|const\s+NAME\s*=\s*(async\s*)?(\([^)]*\)|\w+)\s*(:[^=]*)?=>)`, NAME = `ready\w*|form|commit|submit|signIn|openSession|openTopic|openHome|reloadWorkbench`; R6 `\.goto\(\s*["'\`]`; R7 `toHaveAttribute\(\s*"data-reflected-cursor"\s*,\s*/\.\+/\s*\)`; R8 `import { … } from "./support"`(여러 줄, `type`, `as` 포함)의 각 이름이 support.ts의 `export (async function|function|const|let|type|interface|class) 이름`에 있어야 함. 출력 `path:line Rn <줄 앞부분>`, 합계, 위반이 있으면 exit 1. `--self-test`: 임시 디렉터리에 R1–R8을 한 줄씩 심은 스펙, 같은 내용의 `helper.ts`, 주석 줄만 있는 스펙, 공용 helper만 쓰는 깨끗한 스펙, 가짜 `support.ts`를 만들어 검사 함수를 디렉터리 인자로 돌리고 "각 규칙이 정확히 자기 줄에서 1회, helper·주석·깨끗한 스펙 0회"가 아니면 exit 1. 어떤 규칙의 정규식을 비우면 자기 시험이 실패해야 한다(비공허성). 검사는 compose 명령·CI에 넣지 않는다(엔트리 12가 게이트로 묶음).

**왜 support.ts를 나누지 않나.** 57개 스펙이 `./support` 하나에서 import하고, 나누면 이 엔트리와 엔트리 3–18이 같은 import 줄을 계속 건드려 충돌이 늘어난다. barrel로 나눠도 이득은 파일 길이뿐이고 R8이 export 위치를 알아야 한다. 구조에 묶인 helper는 support.ts 앞쪽 한 절에 모아 뒤 엔트리가 고칠 곳을 한곳으로 둔다. 분리는 12.13 정리 후보다.

**영어 로케일 고정의 현재 상태(E9 맥락, 구현하지 않음).** 지금은 암묵적이다. `e2e/playwright.config.ts:18–22`의 `use`에 `locale`이 없고 제품에 로케일 처리가 없으며(`crates/web/src`·`crates/server/src`에 `Accept-Language`·`lang` 속성 없음) 모든 문구가 영어 리터럴이라 선택자의 영어 이름이 맞는다. 컨테이너는 `mcr.microsoft.com/playwright:v1.64.1-noble`(`Dockerfile:41`)이고 그 Chromium의 기본 로케일은 en-US다 [INFERENCE]. 엔트리 3이 쿠키 로케일(영어 기본)을 도입할 때 config `use.locale`과 로케일 쿠키를 한 곳(`openLogin`/`signIn`)에 둔다. `use` 옵션은 스펙의 `browser.newContext()`(38개 파일, 69곳) 컨텍스트에도 적용된다: 그 컨텍스트들이 상대 경로 `goto("/login")`을 `use.baseURL`로 해석해 통과한다. 이 엔트리가 모든 표면 이동을 helper로 모으므로 엔트리 3의 고정은 한 곳에서 끝난다.

## Verification

메인 검증자가 실행한다. `cargo`는 필요 없다(제품 무변경).

**Commands:**
- baseline(`baseline_revision`에서, B0 전): `set -a; . ./.env; set +a; IDEAPOT_CLI=/bin/true IDEAPOT_QUESTION_LIMIT=10 IDEAPOT_CONTEXT_INPUT_BUDGET=1500 npx --prefix e2e playwright test --config=e2e/playwright.config.ts --list | sed -E 's/:[0-9]+:[0-9]+//' > /tmp/e2e-list-before.txt` — expected: 마지막 줄 `Total: 176 tests in 64 files`(스펙 최상위 env guard가 더 요구하면 같은 방식으로 더미 값을 주고 Implementation Notes에 적음).
- B0 뒤: `npm --prefix e2e run check:helpers:self-test` — exit 0. `npm --prefix e2e run check:helpers` — exit 1, 합계 459(배치 진행 지표).
- 각 배치 뒤: `node e2e/check-helpers.mjs e2e/<배치 파일들>` — exit 0; 같은 `--list` 명령을 다시 돌려 `diff /tmp/e2e-list-before.txt -` — 빈 출력; PG compose e2e(README :1053–1058) — 176 passed.
- B4 뒤: `npm --prefix e2e run check:helpers` — exit 0; `--list` diff 빈 출력; `git diff --name-only <baseline> -- . ':!e2e' ':!README.md' ':!_bmad-output'` — 빈 출력; PG compose e2e(:1053–1058) 다음 Turso compose e2e(:1072–1077) — 각각 176 passed.

**Manual checks:**
- 리뷰: 지운 사본의 `expect`·대기 줄이 그 호출이 가는 공용 helper나 프리셋에 같은 matcher·순서로 있는지(Implementation Notes 매핑 줄과 동치 근거 번호 대조). 특히 `role`/`attribute` status, `toBeVisible`/`toHaveAttribute` hydration, 무조건 클릭, `setDefaultTimeout`.

## USER-DECISION DEFAULTS

1. `e2e/support.ts`를 한 파일로 두고 구조 helper를 앞쪽 한 절에 모은다. 분리는 12.13 후보.
2. 금지 대상은 R1–R8이다. `data-reflected-cursor` 내용 읽기(`> p`), 요소 id 선택자, `toHaveURL` 단언은 이번에 금지하지 않는다. 준비 대기 형태 `toHaveAttribute("data-reflected-cursor", /.+/)`만 R7로 옮긴다.
3. 변형마다 이름 있는 공용 조합·프리셋 하나로 1:1 옮기고, 더 강하거나 약한 공통 대기로 통합하지 않는다. 통합은 12.13 후보로 deferred-work에 적는다.
4. 비exact 로그인 이름은 공용 `signIn`의 exact로 통일한다(동치 근거 2). `setDefaultTimeout`과 홈 hydration 대기는 `SignInOptions`로 사이트별 보존한다.
5. POST를 기다리는 모든 프리셋은 실패 메시지에 응답 본문을 넣고 응답 JSON을 파싱한다(S1·S2·C7의 차이는 관찰 불가).
6. 배치는 B0–B4 다섯 개이고 각 배치 뒤 PG compose 전체를, 마지막에 PG와 Turso를 돌린다. 배치 사이에는 전체 검사가 비0인 것이 정상이며 배치 파일 인자 검사로 판정한다.
7. 검사는 npm script와 README에만 연결하고 compose 명령·CI·xtask에는 넣지 않는다(엔트리 12의 경험 게이트가 묶는다).
8. README :1023의 `61 baseline specifications`를 실제 수 `63`으로 고친다. 64 / 176은 그대로다.
9. 비구조 중복(`ask`, `topicVersion`, CLI seed·workbench·register, 문장 상수, fixture `open(browser, label)`, `signInAll`)은 옮기지 않고 후보로 기록한다.
10. 영어 로케일 고정은 구현하지 않는다. 엔트리 3이 `use.locale`과 공용 로그인 helper 한 곳에서 고정한다.
11. spec 고유 단언을 가진 지역 이동 함수는 공용 이동 helper를 부르게 하고, 예약 이름과 겹치면 이름만 바꾼다(attention-list `openTopic` → `topicAttention`, `openHome` → `homeAttention`). scope-objection의 별칭은 지우고 `openTopicAttention`을 직접 쓴다.
12. fixture 생성 함수 `open(browser, label)`(client-relay, concept-meanings, scope-objection)은 표면 이동이 아니므로 이름과 본문을 유지한다.

## Auto Run Result

- status: built. 기준 revision `6a122c9`.
- 검사: `check-helpers` 0 violations in 64 spec files, 자기 시험 통과, `--list` 제목 집합 동일(176 tests / 64 files), `git diff`가 `e2e/`·README·`_bmad-output`만 변경(`crates/` 무변경).
- e2e: PG 전체 176 passed, Turso 전체 176 passed(첫 실행의 `topic-workbench` 90 s timeout 한 건은 새 스택 재실행에서 통과).
- 리뷰: gpt-6.1-sol·terra(구현자 sonnet-5.5와 다름). 위 Review Triage Log.
- 게이트: 제품 코드가 바뀌지 않아 cargo 게이트는 해당 없음(`git diff` 확인).
