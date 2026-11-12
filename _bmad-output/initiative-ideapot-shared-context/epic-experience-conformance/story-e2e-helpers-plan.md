---
title: 'e2e helper 통합: 표면 이동·폼 열기·준비 대기를 공용 helper 한 곳으로'
type: 'refactor'
ticket: '2'
created: '2026-11-12'
status: 'ready-for-dev'
baseline_revision: ''
route: 'full'
route_source: 'pinned'
risk: 'medium'
review: ''
review_source: ''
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

- [ ] **B0** `e2e/support.ts` — 파일 앞쪽에 "Screen structure" 절을 두고 Design Notes "공용 API"를 더한다: `routes`, `openLogin`/`submitLogin`/`signIn`(옵션), `openHome`, `openTopic`, `openSession`(옵션), `reloadWorkbench`, 준비 원시 함수 `homeReady`·`hydrated`·`reflected`·`versionShown`과 변형별 이름 있는 조합, disclosure 계열(`summaryOf`, `disclosureSummary`, `disclosureSummaryContaining`, `lastDisclosureSummary`, `disclosures`, `isOpen`), `SubmitWait`/`submitForm`과 변형 프리셋, 표면 locator(`workbenchRoot`, `workbenchHeader`, `sharingPreview`, `permissionPanel`, `aiGeneratedNotice`, `aiStaleNotice`, `partialPerspectiveNotice`, `sharedMaterialMetadata`, `feedbackMessage`, `breadthDepthChecks`, `missingMemberPerspectives`, `endsBreadthDepthCheck`). 기존 `ready`·`commit`·`submitTo`·`openWorkbench`·`checkResult`와 support 내부 사본(:684–688, :773–778)을 새 원시 함수 위로 동치 재작성하고 support 안의 리터럴 경로를 `routes`로 바꾼다. 스펙은 건드리지 않는다.
- [ ] **B0** `e2e/check-helpers.mjs`(새, 의존성 없는 Node ESM) — Design Notes "정적 검사"의 R1–R8, 인자 없으면 `e2e/*.spec.ts` 전체, 인자 있으면 그 파일만, `--self-test`. `e2e/package.json` scripts에 `"check:helpers": "node check-helpers.mjs"`, `"check:helpers:self-test": "node check-helpers.mjs --self-test"`.
- [ ] **B1** (S-02 작업면·로그인, 14 파일, 169건) `topic-workbench`(34), `partial-perspective`(23), `sharing`(31), `sharing-defaults`(22), `live-updates`(15), `smoke`(4), `tracer`(6), `access-boundary`(8), `ai-session`(4), `attachments`(8), `offline-records`(7), `online-material`(3), `connector-credentials`(1), `connector-failures`(3) `.spec.ts` — 매핑 표대로 이동, 지역 사본 삭제, import 추가.
- [ ] **B2** (S-07·S-08 패널과 commit 변형, 17 파일, 207건) `alignment-stance`(16), `consensus`(19), `kf2-demo`(21), `stale`(29), `withdrawal`(15), `private-revision`(17), `objection`(8), `objection-ai`(7), `s07-reasons`(9), `invariant-impact`(19), `ai-stale`(8), `premise-links`(6), `epic-officialization`(10), `epic-client-relay`(9), `execution-records`(2), `artifact-prd`(5), `client-relay`(7).
- [ ] **B3** (S-03 패널·알림·개념·handoff, 10 파일, 52건) `answer-reuse`(7), `facilitation-mode`(16), `epic-facilitation-depth`(2), `attention-list`(11), `breadth-depth`(3), `individualized-questions`(2), `concept-meanings`(3), `concept-relations`(4), `handoff-delivery`(2), `scope-objection`(2).
- [ ] **B4** (경로만, 16 파일, 31건) `artifact-attention`(3), `artifact-impact`(4), `artifact-templates`(1), `artifact-update`(1), `client-relay-attention`(1), `client-relay-correction`(2), `client-relay-interpretation`(5), `client-relay-record`(2), `concept-correction`(1), `epic-artifacts-handoff`(1), `execution-freeze`(1), `expert-request`(3), `expert-response`(1), `handoff-preview`(1), `handoff-redelivery`(1), `impact-review`(3) — 리터럴 `goto`를 `openTopic`/`routes`/기존 `open*` helper로.
- [ ] **B4** `README.md` — :1041 뒤에 e2e helper 규약 문단 하나(스펙은 표면 이동·폼 열기·commit·준비 대기를 `e2e/support.ts` helper로만 하고 구조 선택자를 쓰지 않음, 검사 명령과 자기 시험, 배치별 파일 인자 사용), :1023의 `61`을 `63`으로 정정. :964 수치(64/176)는 그대로.
- [ ] **B4** `_bmad-output/initiative-ideapot-shared-context/deferred-work.md` — 비구조 중복(Never 목록)과 이 엔트리가 남긴 변형 프리셋 통합 후보를 12.13 정리 후보로 한 항목에 적는다.
- [ ] 각 배치 — Implementation Notes에 지운 사본마다 "사본 → 공용 helper, 동치 근거 번호" 한 줄을 남긴다(리뷰의 약화 점검 기준).

**Acceptance Criteria:**

- Given B4 뒤의 트리, when `npm --prefix e2e run check:helpers`를 돌리면, then 64개 스펙 모두 0건이고, `check:helpers:self-test`는 R1–R8 심은 위반을 각각 찾고 helper 모듈·주석은 보고하지 않아 exit 0이다.
- Given 지역 `ready`·`form`·`commit`·`submit`·`signIn`·`openSession`·`openTopic`·`openHome`·`reloadWorkbench` 정의, when 스펙 파일을 찾으면, then 하나도 없고 각 사본의 대기·단언은 인벤토리 표의 공용 helper에 같은 순서·matcher·timeout으로 있다.
- Given baseline과 B4의 `--list`, when 줄:열을 지워 비교하면, then 같고 64 files / 176 tests다.
- Given 제품 무변경 diff 명령, when 실행하면, then 출력이 없다(`crates/` 포함 e2e·README·계획 문서 밖 변경 0).
- Given B4 트리, when PG compose e2e와 Turso compose e2e를 차례로 돌리면, then 둘 다 176 passed다.

## Implementation Notes

## Plan Change Log

## Review Triage Log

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
