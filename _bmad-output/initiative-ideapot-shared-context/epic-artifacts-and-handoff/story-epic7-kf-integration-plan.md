---
title: '에픽 통합 e2e suite: KF-1 산출물·전달과 KF-2·KF-3'
type: 'feature'
ticket: '13'
created: '2026-11-10'
status: 'built'
baseline_revision: 'b3b1d73a0cd56acc8aa81cfce478541167cf6967'
route: 'full'
route_source: 'auto'
risk: 'medium'
review: 'quick'
review_source: 'pinned'
lenses_ran: []
review_loop_iteration: 0
followup_review_recommended: false
context:
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-artifacts-and-handoff/epic-artifacts-and-handoff.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-artifacts-and-handoff/tickets.toml'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-client-relay/story-kf1-relay-e2e-plan.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-artifacts-and-handoff/story-handoff-redelivery-plan.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-artifacts-and-handoff/story-artifact-attention-plan.md'
warnings: ['oversized']
deferred: []
---

표기와 착수 조건: 이 엔트리는 **7.10·7.11·7.12가 모두 커밋된 뒤에만** 착수한다(`after = [12, "6.11", "5.12"]`, 12는 1–11 뒤). 계획 작성 시점(HEAD `84eab37`, 7.1–7.9 커밋)에 이름을 세 등급으로 표시한다. **(확인)** = HEAD 또는 커밋된 `e2e/*.spec.ts`·`crates/**`에서 읽은 이름·문구. **(7.10 작업 트리)** = 커밋 전 작업 트리(`e2e/handoff-redelivery.spec.ts`, `crates/web/src/artifacts/handoff/{compare,records}.rs`)에서 읽은 이름이며 7.10이 진행 중이라 바뀔 수 있다. **(계획 전용)** = 7.11 `story-artifact-attention-plan.md`의 미구현 이름과 아직 작성 중인 7.12 정리 계획의 결과다. 착수 첫 단계에서 커밋된 코드로 모든 (7.10 작업 트리)·(계획 전용) 이름·문구·수신 규칙을 다시 확인하고, 다르면 실제 이름을 따르며 Plan Change Log에 근거를 적는다. 이 문서의 단계 의미(무엇을 증명하는가)는 바뀌지 않는다.

<intent-contract>

## Intent

**Problem:** 엔트리 1–11의 browser spec은 각 기록의 규칙(생성·영향·갱신·공식 표시·개념·관계·정정·미리보기·내보내기·전달·재전달·attention)을 따로 덮지만, KF-1 8–10단계(공식 내용 → 선택 산출물 → 고객 수용과 별개인 허용 전달·버전 확인), KF-2 2·7단계(같은 용어의 다른 의미와 선택 산출물), KF-3 1–2·7단계(조건부 가정·개념 정정·영향 부분 갱신과 명시 재전달)를 한 사안의 연속된 다중 사용자 여정으로 증명하지 않는다. 엔트리 13과 envelope의 네 Done-when은 이 연결을 PG·Turso 모두에서, 비공개 노출 없이 요구한다.

**Approach:** 새 spec `e2e/epic-artifacts-handoff.spec.ts` 하나에 다중 사용자 테스트 **3개**를 둔다. T1은 KF-1 8–10과 KF-3 1–2·6–7을 잇는 본류(공식 → PRD·UX 초안 → 고객 수용 기록 → 불변 조건 개정 영향 → 재공식화 → 영향 부분 갱신·공식 표시 → 개념·관계·연결 → 미리보기 → 내보내기 → 전달 확인 → 전달 후 개념 정정 → 비교 → 별도 재전달), T2는 KF-2(여러 전문가의 충돌·조건부 입력이 조건·불확실성·별개 의미로 남고 합의로 합쳐지지 않음), T3는 비공개 경계(Only-me·비공개 AI 세션이 어떤 산출물·개념 출처·묶음·기록·개수·오류에도 다른 구성원에게 나타나지 않음, 범위 철회 시 내보내기 거부, 제거된 구성원·비구성원 비노출)다. 사안·계정·선행 claim·불변 조건·Only-me 자료 seed와 구성원 제거만 CLI로 하고 여정의 모든 쓰기는 기존 UI와 `e2e/support.ts` helper로 한다. 새 제품 기능은 만들지 않는다.

## Boundaries & Constraints

**Always:**

- 계정은 epic-7 spec과 같은 세 tracer 계정만 쓴다. O=`tracer_owner`(소유자·관련), R=`tracer_observer`(관련 전문가), C=`tracer_consultant`(관련 아님·구성원; KF-1의 컨설턴트 역할로 고객 중계·내보내기·전달 확인을 한다). 역할명은 권한을 새로 만들지 않는다(7.9 내보내기·전달 확인은 현재 구성원 누구나, 7.3 공식 표시는 관련 구성원만 — (확인) `crates/application/src/services/delivery/commands.rs`에 관련성 검사 없음). 환경 guard는 epic-7 spec과 같은 `IDEAPOT_CLI`+세 `TRACER_*_PASSWORD` 오류 문장이다. demo 계정·fixture는 쓰지 않는다.
- 테스트마다 `randomUUID()`·독립 임시 디렉터리·독립 사안·계정별 browser context를 쓴다(`setupDecisionTopic`이 셋 다 소유·정리). 다른 spec이 만든 사안·export·전역 설정을 읽거나 가정하지 않는다. 처리 승인은 마지막 seed가 전역으로 이기므로 **주 사안 seed 뒤에 다른 사안을 seed하지 않는다**(T3의 비공개 AI 질문이 승인에 의존). 개수·번호(export 1·2, 개념 1·2, 관계 1, 재논의 1·2, 초안 v1·v2)는 각 테스트 사안 안에서만 단정한다.
- 모든 기준값은 새로 연 화면의 적용된 read(`openArtifacts`·`openConcepts`·`openHandoff`·`openImpactReview`·`openClientRelay`·`openOfficialView`가 돌려주는 `AppliedRead`)와 명령 receipt에서 얻는다. 사안 버전·공식 버전·초안 version·meaning version·export 번호는 별개이며 하드코딩하지 않는다(초안 생성·공식 표시·미리보기·내보내기·전달 확인이 사안 버전을 바꾸지 않는다는 것은 해당 엔트리 spec의 단정이고, 여기서는 read로 확인만 한다). `Read at …`·`read_at_micros`·export 시각만 정규화한다.
- 읽기 대기(`artifactsRead`, `conceptsRead`, `handoffRead`, `impactRead`, `attentionRead`, `clientRelayRead`)는 원인 동작 **전에** 등록하고, 같은 commit의 양성 read·실제 렌더 상태를 기다린 뒤 부재를 단정한다(양성 fence → 음성). 서버를 재호출하는 `expect.poll`과 sleep·`waitForTimeout`은 금지다. 허용되는 poll은 기존 spec과 같은 브라우저 내 probe 배열 관측(`events`/`kinds`)뿐이다.
- multiline 누출 검사는 `containsJsonString(decodedValue, text)`만 쓴다. 같은 값에서 허용 대상의 양성(`true`)을 먼저 단정하고 비허용 대상에서 `false`를 단정한다. `JSON.stringify(...).not.toContain(rawMultiline)`은 escaping 때문에 실패를 놓치므로 쓰지 않는다. DOM은 `noLeaks`(HTML·aria snapshot·title), DTO·묶음은 `onlyIds(text, unique, allowed)`로 구성원 UUID 부재를 확인하고, 화면에 합법적으로 쓰이는 topic id만 allowlist한다. 자신이 폼에 입력한 문자열을 그 page의 누출 검사에서 찾지 않는다.
- helper 정책: `e2e/support.ts`의 기존 export를 쓴다. 필요한 handoff 조작은 현재 **spec 지역 함수**(`handoff-preview.spec.ts`의 `choose`/`selectBox`/`confirmBox`, `handoff-delivery.spec.ts`의 `previewed`/`stateDelivery`/`recordPart`, `handoff-redelivery.spec.ts`의 `compare`/`changes`/`prepareButton`/`part`, 각 spec의 `sha256`)뿐이다. 착수 때 7.12가 이미 `support.ts`로 옮겼으면 그 이름을 import한다. 옮기지 않았으면 이 엔트리가 **본문을 바꾸지 않고** 옮긴다: `choose`의 상위 집합(handoff-preview 판)을 `chooseHandoff`로, `selectBox`/`confirmBox`를 `handoffSelect`/`handoffConfirm`으로, handoff-delivery 판 `previewed`를 `previewedHandoff`로, `stateDelivery(page, n, date, acknowledged)`를 `stateHandoffDelivery`로, `recordPart`/`part`를 `handoffRecordPart`로, `compare`/`changes`/`prepareButton`을 `handoffCompare`/`handoffChanges`/`handoffRedeliver`로, `sha256`을 `sha256Hex`로 export하고 세 handoff spec의 지역 정의를 지워 import로 바꾼다(복사본 금지, 단정·본문 불변). 옮긴 경우 세 handoff spec을 회귀 목록에 넣는다. 그 밖의 새 공통 helper가 필요하면 `support.ts`에만 둔다.
- 실제 결함 규칙(6.11 선례): 확정 계약·실제 컴포넌트 문구에 맞는 단정이 실패하면 테스트로 우회하지 않고 원인을 최소 수정하며 그 계층(domain/application/web)의 회귀 테스트를 더한다. 증상·원인·수정·회귀를 Implementation Notes에 적는다. 제품 결정·새 이벤트·저장 규약이 필요하면 멈추고 Main에 보고한다. 근거 없는 테스트 가정이면 테스트를 고치고 출처를 남긴다.
- `e2e/playwright.config.ts`의 `existing` testMatch에 마지막 epic-7 spec(7.11의 `artifact-attention.spec.ts`) 다음, `sharing-defaults.spec.ts` 이전에 등록한다. project·worker·timeout 설정은 바꾸지 않는다.
- 테스트 시간: T1 `test.setTimeout(600_000)`, T2 `420_000`, T3 `480_000`(epic-7 spec 관례). PG에서 T1이 300 s, T2가 180 s, T3가 240 s를 넘으면 단계별 시간과 병목을 Main에 보고하고 한도를 올리지 않는다. 새 서버 polling·상시 read를 만들지 않는다(4.7 advisory-lock 교훈).

**Never:**

- 새 제품 기능·이벤트·DTO 필드·migration·golden·의존성, AI 호출 추가(T3의 기존 fake-model 비공개 질문 1회 제외), 외부 전송, 새 attention 종류, 고객 로그인을 더하지 않는다. 엔트리 1–11·12를 대신 구현하거나 고치지 않는다(실제 결함 규칙의 최소 수정 제외).
- SQL·직접 API·CLI로 여정 동작(초안 생성·갱신·표시, 개념·의미·관계·연결·정정, 불변 조건 개정, 동의·공식화, 중계·고객 응답, 미리보기·내보내기·전달 확인·재전달, 자료 철회)을 준비하거나 단축하지 않는다. CLI는 Design Notes의 seed 표와 구성원 제거만이다. `replay`는 실제 읽기·미리보기 요청의 비구성원 비교에만 쓴다(명령 전송 금지).
- `waitForTimeout`, sleep, flake 재시도·`test.retry`, live 실패를 숨기는 reload·재방문, `test.skip`/`fixme`, timeout 무제한 증액, `<option>` 문구 단정, 제출 전 낙관 상태 단정, 페이지 전체 substring 부재 단정(폼 label·경계 문구가 단어를 포함하므로 id·역할 locator로 좁힌다)을 하지 않는다.
- 개별 엔트리 spec의 경계 사례(응답 유실 복구·diff baseline·날짜·제어문자·위조·경합·모든 DTO 키 집합·모든 거부 문구·사슬 분기·같은 해시 고지)를 복제하지 않는다. 기존 테스트 본문·단정·fixture·`.env*`·`tickets.toml`·다른 계획을 바꾸지 않는다(위 helper 이동 제외). stage/commit하지 않는다.

## I/O & Edge-Case Matrix

| Scenario | Input / State | Expected Output / Behavior | Error Handling |
|---|---|---|---|
| T1 선택 생성 | 공식 v1(조건·multiline 불확실성·조건부 전제 P·불변 조건 1) 뒤 O가 PRD·UX만 선택 | PRD v1·UX v1만 존재, `Draft — not official content`, 조건·불확실성·P의 `Conditional assumption`·불변 조건 원문; Architecture·Epic·Story 0; S-08·공식 내용·사안 버전 불변 | 실패는 결함 규칙 |
| T1 고객 수용 분리 | C가 공식 v1 결과 중계·고객 명시 수용 기록 | S-11·공식 뷰 수용 줄과 팀 합의 줄이 다른 요소; 초안 불변 | 같음 |
| T1 영향 | R이 S-02 UI로 불변 조건 1 개정 | 재논의 1, PRD·UX 각각 `Premises and evidence` 영향 1·원인 `Invariant 1 was revised: version 1 → 2.`·본문 바이트 불변; S-09 행이 두 초안 나열 | 같음 |
| T1 갱신·표시 | 재합의·공식 v2 뒤 O가 PRD만 갱신, R이 PRD v2 공식 표시 | PRD v2, 요청 안 한 부분 바이트 동일, v1 Superseded; UX v1은 Review needed 유지; 표시가 S-08·공식 내용·사안 버전 불변 | 같음 |
| T1 개념 | O·R이 같은 용어 두 의미, 관계(조건), 의미 1↔P·공식 기록 연결 | 두 의미 각각 작성자·version; 자동 병합·추가 관계 없음 | 같음 |
| T1 전달 | C가 공식 v2·PRD v2·개념 2개·관계 미리보기→내보내기→전달 확인 | 묶음의 목적·사안·맥락 버전·합의 상태·근거·조건·불확실성·허용 범위·`grants_write/execution:false`·`recallable:false`, 표시 `official_marked`, 고객 검토는 과거 v1 수용; Export 1 전달 행이 세 구성원에게 같음 | 같음 |
| T1 전달 후 변경 | R이 연결된 의미 1 정정 | 재논의 2, Export 1 비교 행(재논의·PRD v2 재검토·의미 정정), 핵심 블록 불변, 새 export·전달·연결 0, `delivery` 알림 증가 0 | 같음 |
| T1 재전달 | C가 Export 1에서 재전달 → 재확인 → 미리보기 → 내보내기 → 전달 확인 | 확인 이월 없음, `Compared with Export 1`, Export 2 `Re-delivers Export 1.`·Export 1 `Re-delivered as Export 2.`, Export 1 핵심 블록 불변 | 같음 |
| T2 다중 해석 | O·R·C가 같은 용어에 의미 3개, R이 의미 2→1 `disputes`(조건), C의 미해결 이의, If premise | 의미 3개 분리·작성자별; 동의 2명만 합의로 셈; Architecture만 생성; 묶음에 의미 3개·`disputes`·조건부/if 상태·이의, `verified_fact` 없음 | 같음 |
| T3 비공개 | R의 Only-me 자료·비공개 AI 문답, R이 초안 생성·개념 출처로 선택 | R 외에는 제목·본문·개수·자리표시·오류 차이 없음; O·C의 후보·묶음 바이트 동일 | 같음 |
| T3 범위 철회 | R 미리보기 뒤 O가 개념 2의 공개 출처 철회 | 내보내기 거부 `Not exported: some chosen items can no longer be included. Preview again to see why.`, 기록 증가 0 | 거부 자체가 기대값 |
| T3 제거·비구성원 | C 제거, C가 실제 사안·없는 사안 read/preview replay | 둘 다 같은 `not found`; C DOM에 대상·목적·SHA·묶음 없음 | 같음 |

</intent-contract>

## Code Map

- `e2e/epic-artifacts-handoff.spec.ts` — 유일한 새 spec: T1–T3, 고정 문구 상수, 테스트별 setup(`setupDecisionTopic` 조립).
- `e2e/support.ts` — 재사용 (확인): `setupDecisionTopic`, `seedPremiseClaims`, `agreeOnWording`, `officializeFrom`, `openPreview`, `officialize`, `checkUnderstanding`, `stateDecision`, `understanding`, `decisionPanel`, `expectTopicVersionOf`, `openWorkbench`, `openOfficialView`, `officialContent`, `officialReview`, `decisionText`, `topicLine`, `form`, `commit`, `workbench`, `register`, `run`, `seedTopicAccounts`; S-10 `openArtifacts`, `artifactsRead`, `reloadArtifacts`, `generateKind`, `generatePrd`, `artifactDraft`, `artifactDraftOf`, `artifactDraftId`, `artifactBadges`, `artifactBadgesOf`, `artifactBadgeTexts`, `artifactImpacts`, `impactLines`, `artifactStatus`, `markBoundary`, `markFact`, `partsOf`, `draftSectionHeadings`, `updateDraft`, `markDraft`, `openChange`, `generatedDrafts`; S-09 `openImpactReview`, `impactRead`, `impactChange`; S-08 `openHeading`, `closedByOfficial`, `reconsiderationPanel`; S-11 `openClientRelay`, `openResultPreview`, `recordResultRelay`, `recordClientReview`, `reviewLine`, `pastReview`, `reviewBinding`, `reviewStatus`, `utcDay`; S-06 `openConcepts`, `conceptsRead`, `reloadConcepts`, `createConcept`, `addMeaning`, `correctMeaning`, `conceptItem`, `meaningItem`, `conceptMaterialChoice`, `recordRelation`, `recordLink`, `relationItem`, `linkItem`, `endKey`, `targetCandidate`, `relationsNote`, `conceptsDescription`; handoff `openHandoff`, `handoffRead`, `handoffPanel`, `handoffForm`, `handoffPreview`, `handoffExport`, `handoffRecords`, `handoffRecord`; 공통 `probe`, `events`, `kinds`, `containsJsonString`, `noLeaks`, `onlyIds`, `uuid`, `replay`, `live`, `cliLive`, `commandId`, `notificationKeys`, `openSession`, `ask`, `qaArticle`, `attentionRead`, `openTopicAttention`, `itemByKey`. 7.11 문구 함수 `draftReviewReason`·`deliveredChangedReason`·`pendingReason`는 (계획 전용).
- `e2e/playwright.config.ts` — 등록만.
- `README.md` — `:913`(spec·test 수), `:968`(`existing` baseline 수), e2e 목록(`:951-959` epic-7 항목 뒤)에 새 항목, `### S-06 correction impact`(`:3278`) 다음·`## Live updates`(`:3352`) 이전에 새 절 `### Epic 7 integration (KF-1 artifacts and delivery, KF-2, KF-3)`과 targeted 실행 명령. 줄 번호는 7.10 작업 트리 기준이며 7.11·7.12 뒤 다시 찾는다.
- 엔트리별 근거 spec (확인 또는 7.10 작업 트리): `artifact-prd`(7.1), `artifact-impact`(7.2; 불변 조건 개정 UI는 `epic-officialization.spec.ts:256-260`의 `form('#invariant-…','Revise invariant')`+`commit`), `artifact-update`(7.3), `artifact-templates`(7.4), `concept-meanings`(7.5), `concept-relations`(7.6), `concept-correction`(7.7), `handoff-preview`(7.8), `handoff-delivery`(7.9), `handoff-redelivery`(7.10, 작업 트리), `artifact-attention`(7.11, 계획 전용).
- 제품 문구·DOM 출처 (확인): `crates/wire/src/delivery.rs` `BundleAgreementStateV1::{Current,UnderReconsideration,NotCurrent}`, `BundleClientReviewStateV1::{NotRelayed,AwaitingResponse,Accepted,…}`, `BundleMarkingV1::{Draft,OfficialMarked}`; `crates/application/src/services/delivery/items.rs:166-196` `client_review_bundle`(검토의 currency가 Current가 아니면 `official_version`을 채움); `crates/web/src/artifacts/handoff/records.rs:331-357`(`li#handoff-record-{n}`, `-title/-target/-purpose/-items/-sha256/-status`, `-chain-{i}`, `button#handoff-record-{n}-redeliver`; 7.10 작업 트리) , `compare.rs:67-91`(`#handoff-record-{n}-compare`, `-compare-none/-compare-changed`, `ul#handoff-record-{n}-changes`, `.handoff-no-recall`, `.handoff-copies-kept`; 7.10 작업 트리).

## Tasks & Acceptance

**Execution:**

- [x] 착수 확인 — 7.10·7.11·7.12 커밋 여부와 `git log`로 baseline을 정하고 `baseline_revision`을 채운다. (7.10 작업 트리)·(계획 전용) 이름과 문구, 7.11의 실제 수신 규칙·링크 앵커(7.11 계획은 `handoff-export-{n}`이라 적었으나 7.9 실제 li는 `handoff-record-{n}`이다), 7.12의 helper 이동 결과와 README 줄 위치를 확인하고 차이를 Plan Change Log에 적는다. `npx playwright test --list`로 현재 수를 읽어 아래 기대 수를 다시 계산한다.
- [x] `e2e/epic-artifacts-handoff.spec.ts` — Design Notes의 T1–T3을 `test.step` 단위로 구현한다. matrix의 음성·거부 경우는 세 테스트 안에 있으며 테스트를 더 늘리지 않는다.
- [x] `e2e/support.ts`와 세 handoff spec — helper 정책대로 7.12가 옮기지 않은 handoff 지역 함수만 본문 그대로 옮긴다(옮길 것이 없으면 변경 없음).
- [x] `e2e/playwright.config.ts`, `README.md` — 등록, 수, 목록 항목, 새 절(세 시나리오·배역·seed·Only-me·범위 철회·재전달, S-10/S-06/S-11/S-09만 쓰고 새 기능 없음, 세 tracer 비밀번호 필요)과 `npx --prefix e2e playwright test --config=e2e/playwright.config.ts e2e/epic-artifacts-handoff.spec.ts --repeat-each=2`.
- [x] 검증 담당 — 아래 Verification을 순차 실행하고 단계별 시간·실제 결함 여부를 Implementation Notes에 적는다(targeted까지; 전체 gate와 전체 suite는 Main).

**Acceptance Criteria:**

- 두 backend에서 새 spec `--project=existing --repeat-each=2`가 각각 **6 passed**이고, 목록이 **166 tests / 61 files**(`existing` 165 + `sharing-defaults` 1; `existing` spec 60)이며 기존 163개 `(project, file, name)`이 보존된다. 수 유도: 7.9 커밋 README 58 files / 57 `existing` / 157 tests(확인) → 7.10 +1 spec·+3 tests = 59 / 58 / 160(작업 트리 README `:913`, `:968`과 일치, 확인) → 7.11 계획 +1·+3 = 60 / 59 / 163 → 7.13 +1·+3 = **61 / 60 / 166**. 7.12는 spec을 더하지 않는다. 7.10 계획의 "61/60/159"와 7.11 계획의 "62/61/162"는 잘못 센 값이며 이 계획의 기대값을 따르되 착수 시 `--list`로 다시 확인한다.
- 아래 Done-when 매핑의 네 항목과 tickets 13 verify의 각 구절이 T1–T3의 이름 있는 단계로 증명되고, 공백은 매핑 표에 정직하게 기록된다.
- DTO·DOM/aria/title·SSE·묶음에 구성원 UUID·비공개 본문이 없고, 각 음성 단정 앞에 같은 surface의 양성 fence가 있으며, 테스트 입력값·JSON escaping 때문에 누출 단정이 무효가 되지 않는다.
- 제품 diff는 없거나 실제 결함의 최소 수정·그 계층 회귀로만 설명된다. 테스트를 통과시키기 위한 API 준비·단정 완화·기능 추가는 없다.

### Envelope Done-when 매핑

| envelope Done-when | 소유 엔트리·spec | 7.13 증명 단계 | 공백(정직 기록) |
|---|---|---|---|
| 1. 선택 산출물만 생성, 맥락·합의·근거·조건·불확실성 연결, 초안/공식 구분 | 7.1 `artifact-prd`, 7.3 `artifact-update`(표시), 7.4 `artifact-templates` | T1-1(PRD·UX만, 조건·불확실성·전제 상태), T1-5(공식 표시가 S-08 결정 아님), T2-4(Architecture만), T3-2(비공개 입력 제외) | 다섯 종류 전부의 통합 생성은 하지 않는다(PRD·UX·Architecture만; Epic·Story는 7.4 spec 소유). UX 본문은 조건·불확실성 줄과 `Verified fact` 부재만 단정하고 전제 상태 줄은 PRD 본문으로만 확인한다. |
| 2. 새 근거·합의 영향 시 영향 부분·전후 차이만 재검토; 에픽 3 불변 조건 변경의 산출물 영향 사실 소비 | 7.2 `artifact-impact`, 7.3 `artifact-update`, 7.7 `concept-correction` | T1-3(불변 조건 개정 → 부분·원인·S-09), T1-4/5(재공식화 → 요청 부분만 재생성·나머지 바이트 동일), T1-10(개념 정정 → 초안 재검토) | 3.13 `ArtifactImpactRecorded`(가져온 artifact의 기록된 영향)와 고객 진술 정정·대체의 초안 영향은 7.2 spec만 증명한다. 7.13은 생성 초안 경로만 잇는다. 갱신은 PRD만 한다(UX 갱신은 7.4 spec). T1-10의 "재검토"는 커밋된 모델대로 기록된 영향 + `Review needed` 배지이고 초안 `standing`은 `current`다(Implementation Notes 이탈 참조). |
| 3. 묶음에 목적·사안·맥락 버전·합의 상태·근거·조건·불확실성·허용 범위; 전달 버전 기록; 쓰기·실행 권한 없음 | 7.8 `handoff-preview`, 7.9 `handoff-delivery`, 7.10 `handoff-redelivery` | T1-7(묶음 필드·상태), T1-8/9(export·전달 기록), T1-10/11(전달 버전 vs 현재·재전달), T3-4~6(비공개 제외·범위 철회 거부) | "쓰기·실행 권한 없음"은 묶음의 `grants_write/grants_execution:false`와 제품에 외부 에이전트용 쓰기 경로가 없다는 사실로만 보인다. 외부 에이전트의 실제 행동은 범위 밖(envelope Boundaries). 구현의 T1은 계획의 1–12와 같은 번호이며 7·8은 한 `test.step`이다. 전달 후 변경 attention은 O·C만 단정하고 R의 항목은 단정하지 않는다. |
| 4. 같은 용어의 다른 해석 유지, 개념 정정 영향 탐색 | 7.5 `concept-meanings`, 7.6 `concept-relations`, 7.7 `concept-correction` | T2-1/5(의미 3개·`disputes`·묶음 분리), T1-6(두 의미·연결), T1-10(정정 → 재논의·초안·전달 비교) | S-06 "Correction impact" 블록의 주장별 줄과 S-09 `concept_corrected` 행 세부는 7.7 spec 소유; 7.13은 결과 문장·재논의·S-10 반영만 본다. T2의 이의는 지목된 claim과 `under_review` 상태로만 단정한다(사유 본문은 묶음에 없다). |

| tickets 13 verify 구절 | 증명 단계 |
|---|---|
| PG·Turso compose에서 세 여정 통과 | Verification의 두 stack targeted 반복 + Main 전체 gate |
| 조건·불확실성 | T1-1, T1-7, T2-4, T2-5 |
| 과거/현재 | T1-5(Superseded·새 초안), T1-7(공식 v2·과거 v1 수용), T1-10/11(전달 버전 vs 현재·Export 1/2) |
| 고객 수용 구분 | T1-2, T1-7(`agreement` vs `client_review`) |
| Only-me와 비구성원 비노출 | T3 전체, T1-12 |
| 범위 철회 시 전달 거부 | T3-6 |
| 무관한 부분 불변 | T1-3(본문 바이트), T1-5(`partsOf` 바이트·UX 미갱신), T1-10(Export 1 핵심 블록) |
| DTO·DOM 구성원 UUID 부재 | T1-12, T2-6, T3-8 |

## Implementation Notes

테스트 전용 구현(제품 코드·이벤트·DTO·migration·golden 변경 0). 새 spec `e2e/epic-artifacts-handoff.spec.ts`(테스트 3개)를 `e2e/playwright.config.ts`의 `existing` testMatch에 `artifact-attention.spec.ts` 다음, `sharing-defaults.spec.ts` 이전으로 등록했고 README 수·목록·새 절을 더했다. 실제 결함은 발견하지 못했다.

**착수 재확인(baseline `b3b1d73`, 7.1–7.12 커밋 뒤)**
- 7.10 이름은 커밋된 코드와 같았다(`li#handoff-record-{n}`, `#handoff-record-{n}-compare`, `-compare-none/-compare-changed`, `p.handoff-chain`, `p.handoff-no-recall`, `p.handoff-copies-kept`, `button` 이름 `Prepare a re-delivery`, `p#handoff-redelivery`, `ul#handoff-redelivery-missing`). 7.11의 attention 앵커는 계획 전용 `handoff-export-{n}`이 아니라 실제 `handoff-record-{n}`이며 문장은 `support.ts`의 `draftReview*`/`pending*`/`deliveredChanged*`와 같다(K-A 링크는 `artifact-draft-1`·`artifact-draft-ux-1`, 두 번째 링크는 `impact-change-v{row}`).
- 7.12는 `selectBox`·`confirmBox`·`prepareButton`·`handoffRecordPart`·`choose`·`stateDelivery`·`replayText`·`targetCandidate`·알림 설정 helper를 `support.ts`로 옮겼지만 `previewed`·`notified`·`compare`·`changes`는 옮기지 않았다. 이 엔트리가 helper 정책대로 옮겼다(아래).
- `npx playwright test --list`: **166 tests in 61 files**(README 60 / 163에서 +1 / +3). 두 backend의 기대값과 일치.

**helper (`e2e/support.ts`)**
- 새 export: `previewedHandoff`(성공 미리보기 + 화면 바이트·SHA-256 재계산), `exportedHandoff`(성공 export의 receipt), `notified`(probe가 기록한 종류·사안별 알림 수), `handoffCompare`·`handoffChanges`(전달 후 비교 블록·행). 모두 T1과 T3 또는 `handoff-redelivery.spec.ts`가 함께 쓴다.
- `officializedWithPremise`에 네 번째 인자 `{ wording?, uncertainty? }`와 반환값 `agreed`(`agreeOnWording`의 flow)를 더했다. 기존 호출자는 영향이 없다(추가 키만).
- `handoff-redelivery.spec.ts`: 지역 `notified`·`compare`·`changes`·`previewed`를 지우고 support의 것을 import(`previewed`는 타입 인자만 고정하는 한 줄 래퍼, 단정 본문 불변). 남은 중복(기록만, 이 엔트리가 고치지 않음): `handoff-delivery.spec.ts`의 `previewed`/`deliveries`/`changes`, `artifact-attention.spec.ts`의 `previewed`/`mine`, 여러 spec의 지역 `unavailable`/`Topic unavailable` 알림 locator(저장소 관용구).

**T1 (KF-1 8–10 + KF-3; PG 약 38–46 s)** — `officializedWithPremise`(조건부 P·Q·U, 다중 줄 단서·불확실성, 불변 조건 1 seed) 위에서:
1. PRD·UX만 선택 생성(세 구성원 read 동일, 초안 label·종류 집합, 다른 세 종류 0, 공식 조건·모든 불확실성 줄·P·`Conditional assumption`·`Invariant 1 (version 1)`, `Verified fact` 없음, S-08 텍스트·헤더 줄·사안 버전 불변).
2. C가 결과 중계 → 고객 명시 수용 기록(`reviewLine("accepted",1,1,1,today)`가 S-11과 O의 공식 뷰에서 같고, S-08 공식 상태 줄·`Official version 1 (current)`·초안은 그대로).
3. R이 S-02에서 불변 조건 개정(UI): 두 초안 각각 영향 1(`Premises and evidence`, `Invariant 1 was revised: version 1 → 2.`, 재논의 1 open), 본문·section 바이트 불변, S-08 `openHeading(1,1)`, S-09 생성 초안 2개와 링크, **K-A attention**: O·R만 초안별 문장·impact·action·링크 일치, C는 같은 S-10 standing을 본 뒤 0.
4. O·R이 이해 확인·재동의 → R이 공식 v2, `closedByOfficial(1,2)`, PRD pending 부분(`Premises and evidence` 포함, `Unconfirmed` 제외, 미확정 아님).
5. O가 PRD만 갱신(재생성 부분 = pending 부분, 나머지 부분·preamble 바이트 동일, v1 Superseded, UX v1 바이트 불변·Review needed), R이 v2를 공식 표시(`markFact`·`markBoundary`, S-08·공식 뷰 current·사안 버전 불변), **attention**: PRD 항목은 끝나고 UX 항목만 O·R에 남음.
6. 개념 1(두 작성자의 두 의미 + Pilot log 출처), 개념 2, 조건부 `depends_on` 관계, 의미 1↔P·공식 기록 연결 2개(자동 병합·추가 관계 없음, O·R read 동일).
7–8. C가 미리보기(후보 read는 세 구성원 동일) → 내보내기: 묶음의 목적·맥락 버전·허용 범위(`grants_*:false`, `recallable:false`)·공식 v2 문구·multi-line 불확실성(`containsJsonString`)·`agreement{current,2}`·`client_review{accepted, official_version:1}`(과거 v1 수용)·불변 조건 v2·전제 상태·열린 점·표시된 PRD v2 본문·두 의미·관계; 선택하지 않은 UX는 묶음에 없음; 기록 행·사안 버전 불변·`delivery` 알림 1; **K-P attention**은 exporter C에게만.
9. C가 전달 확인: 세 구성원 `Delivered on …`, 비교 `No recorded change…`와 no-recall 고지, 핵심 블록 저장, `delivery` 알림 2, K-P 종료.
10. R이 연결된 의미 1을 정정: 세 화면의 비교 행이 read와 같은 문구·순서(첫 행 `Official record v2 is under reconsideration.`, PRD v2 `needs review: Concept 1, meaning 1 corrected (v1 → v2).`, `Concept 1 meaning 1 was corrected from v1 to v2.`), 핵심 블록 불변, 기록 1·재전달 연결 없음, `delivery` 알림 증가 0(양성 fence: `concept` 알림), S-08 `openHeading(2,2)`, **K-D attention**: O·C가 같은 한 항목.
11. C가 재전달: 확인 이월 없음(`Not included: external sharing was not confirmed…` 5행), 다시 확인해 미리보기(`Compared with Export 1` 행 = 변경 1 + 변경 없음 4) → export 2·전달; 두 기록의 chain 문장, Export 1 핵심 블록 불변, Export 1 재전달 버튼 없음, 묶음 2의 의미 1 v2·`under_reconsideration`·과거 v1 수용 그대로, attention 항목 모두 종료.
12. R의 Holder 이유·이해 답·재확인 문구는 R 화면에서 양성 확인 후 O·C가 본 모든 read·묶음에 없고, UUID는 topic·unique 외 없음.

**T2 (KF-2; PG 약 12 s)** — O·R·C의 의미 3개(작성자 3, 자동 병합 없음)와 R의 `disputes` 관계(조건)를 공식화 전에 기록하고 두 관련 구성원이 동의·공식화. 공식 뷰는 의미 텍스트를 담지 않으며(양성: P 문구 있음), Architecture만 생성되어 조건·불확실성(모든 줄)·P `Conditional assumption`·if 전제·C의 이의(`- Objection [Under review] to the claim:` + U)가 각 부분에 있고 `Verified fact`·의미 텍스트는 없다. R과 C의 같은 선택 미리보기는 바이트·SHA가 같고 의미 3개·`disputes`·전제 상태·열린 점(`objection`/`conditional_claim`)·`agreed_members:2`·`not_relayed`·`architecture`/`draft`를 가진다.

**T3 (비공개 경계; PG 약 18 s)** — R의 Only-me 자료 + 비공개 AI 문답, R이 만든 PRD는 O·C read와 같고 흔적 없음, R의 개념(비공개 출처)은 O·C read에 출처가 없으며 어느 구성원에게도 후보가 아님. R의 미리보기 excluded는 비공개 자료 행 정확히 하나, O·C의 같은 요청은 같은 바이트·SHA와 `excluded:[]`, 숨은 개념 1과 없는 개념 9 지명은 같은 `The selection changed…`. R의 export·전달은 세 구성원에게 같은 행. O가 UI로 공개 자료를 철회하면 R의 후보 note가 live로 `Source unavailable`, 내보내기는 `Not exported: some chosen items can no longer be included…`로 거부되고 기록 1·`delivery` 알림 0. C 제거 뒤 `Topic unavailable`, 미리보기·read replay가 없는 사안과 같은 `not found`(남은 구성원의 같은 요청은 성공하는 양성 대조), 제거 뒤 알림 0.

**계획 대비 이탈(커밋된 동작을 따름)**
- T1-10: 개념 정정은 PRD v2에 **기록된 영향**(`Concept 1, meaning 1 corrected (v1 → v2).`, S-10 `Review needed` 배지)을 남기지만 초안 자체의 `standing`은 `current`다(`review_needed`는 초안의 입력 source가 움직인 경우). 그래서 재전달 미리보기에서 PRD v2는 `Not included: review needed…`가 아니라 포함되고(비교 행 `Unchanged: PRD draft v2`), 계획의 "PRD v2 standing review_needed" 문구는 `standing:"current"` + `impacts` + 배지로 바꿨다. `review_needed` 초안 제외 사유는 7.8 spec이 소유한다.
- T2-4/5: 객체 이의는 묶음·Architecture에서 **이의 사유가 아니라 이의가 지목한 claim 문구와 상태 `under_review`**로 나타난다(`BundlePointV1` `kind:"objection"`, `state:"under_review"`; 계획의 "unresolved"·"이의 사유"는 실제 모델과 다름). 이의 사유 본문은 단정하지 않는다.
- T3-3/6: 개념 2와 범위 철회 대상은 `Pilot log`가 아니라 **전용 공개 자료**(`Pilot brief`)다. `Pilot log`는 공식 기록·PRD의 premise 근거라 철회하면 개념 2만이 아니라 모든 항목이 `Unavailable`이 되어 거부의 원인이 흐려진다. 철회는 S-02 UI(`#material-{id}` `Withdraw material`)로 한다.
- T3: 사안 밖 계정 조회용 `seedTopicAccounts`는 비공개 AI 질문이 끝난 **뒤**(제거 단계)에서만 호출한다(처리 승인이 마지막 seed로 전역 교체되므로).
- T3-5: Only-me 소유자는 `official-1`·`prd-1`·`concept-2`를 내보낸다(개념 1은 출처 폐쇄로 후보가 아님: 7.8 Triage 규칙).
- T1-7/11: 후보 접미어는 `official-2`·`prd-2`(대체된 PRD v1은 후보가 아님, kind별 최신만)이며 UX v1은 후보지만 선택하지 않는다(`ux-1` 체크박스 존재·미선택 단정).
- 7.11 attention 단정은 T1 3·5·8·9·10·11에만 붙였다(K-D는 O·C, R의 K-D는 단정하지 않음).

**남은 공백(정직 기록)**
- 다섯 종류 중 Epic·Story의 통합 생성, 고객 진술 정정·대체와 가져온 artifact 영향, 응답 유실 복구, 날짜·제어문자·경합 검증은 각 엔트리 spec 소유라 반복하지 않는다.
- 후보 접근 제어(비구성원 replay)는 제거된 구성원 + 없는 사안만 증명한다. 한 번도 구성원이 아니었던 계정(`demo`)은 7.8·7.9 spec 소유.
- DOM UUID 스캔은 handoff 화면의 `innerHTML`로 하고 S-10·S-06 화면은 read JSON `onlyIds`로만 한다. 공식 뷰·S-08 read는 claim·자료 식별자를 정당하게 담으므로(5.x 계약) UUID 스캔에서 제외했다.
- 응답 유실·SSE 재연결의 `access_recheck` 초기화 시나리오는 7.9 spec이 소유한다. 이 spec의 내보내기·전달 응답은 모두 성공 경로다.
- T3 4단계에서 제거 전 비구성원(C)의 DOM 단정은 소유자(O)의 것보다 얇다(C의 handoff 화면은 `noLeaks`만, O는 `noLeaks`와 `excluded` 행 0 + `noUuidIn`). 두 구성원의 미리보기 응답 바이트·SHA·excluded가 같다는 단정이 같은 내용을 보장한다.
- SSE 알림 프레임은 `probe`가 `{id, event, notification{schema_version, kind, topic_id, cursor}}`를 보존하므로 T1(12단계)과 T3(7단계)에서 모든 프레임을 UUID(topic 외)와 비공개 문자열로 스캔한다(각각 `delivery`/`concept`, `material` 프레임이 양성 fence). 프레임은 본문을 싣지 않아 비공개 문자열이 구조상 나올 수 없다는 사실이 이 단정의 한계다.
- 비공개 값의 양성 fence: 첫 라운드 값(`agreed.observerAnswer`·`observerCheckReason`·`observerReason`)은 T1 setup 직후 R의 S-02에서, 둘째 라운드 값은 12단계에서 R의 S-02(`understanding`·`decisionPanel`)로 확인한다. T3의 `privateBody`는 R이 S-02에서 자료를 열어 읽는 것으로 확인한다.

**검증** (리뷰 반영 후 재실행: tsc 오류 0; PG 새 spec 3/3(T1 38 s, T2 12 s, T3 19 s)과 `--repeat-each=2` 6 passed(2.3 min); PG sibling `artifact-attention`·`handoff-redelivery`·`handoff-delivery`·`handoff-preview`·`topic-workbench` 14 passed(2.4 min); Turso `--repeat-each=2` 6 passed(2.0 min). 아래 줄은 첫 구현의 측정값이다.)
- 임시 strict 검사(`tsc --noEmit --strict --noUnusedLocals`, e2e 의존 `node` 타입 포함, 파일을 남기지 않음): 오류 0.
- PG compose(`--project-name ideapot-e7kf-pg`): 새 spec 3/3(T1 38–46 s, T2 12–15 s, T3 18–21 s; 한도 300/180/240 s 이내), `--repeat-each=2` 6 passed(2.3 min), `--list` 166 tests / 61 files. 같은 stack의 epic-7 sibling(`artifact-attention`·`handoff-redelivery`·`handoff-delivery`·`handoff-preview`·`concept-correction`·`artifact-update`·`topic-workbench`) 21 passed(4.0 min).
- Turso compose(`--project-name ideapot-e7kf-turso`): 새 spec `--repeat-each=2` 6 passed(2.0 min; T1 30–33 s, T2 10–12 s, T3 16–19 s).
- 이미지는 `COMPOSE_FILE=docker-compose.yml:/tmp/e2e-gate-override.yml:/tmp/e2e-override.yml`(PG, playwright 포함)와 `…:/tmp/e7kf-turso-override.yml`(Turso의 `playwright-turso`용 같은 Dockerfile.e2e 빌드 override)로 만들었다. 전체 suite·전체 gate는 실행하지 않았다.

## Plan Change Log

- 2026-11-11: 착수 확인 결과를 반영. baseline `b3b1d73`(7.1–7.12 커밋)에서 7.10·7.11·7.12 이름과 문구를 커밋된 코드로 다시 확인했고, attention 링크 앵커는 `handoff-record-{n}`(계획 전용 `handoff-export-{n}` 아님)이다.
- 2026-11-11: 7.12가 옮기지 않은 `previewed`/`notified`/`compare`/`changes`를 helper 정책대로 `support.ts`로 옮기고(`previewedHandoff`, `notified`, `handoffCompare`, `handoffChanges`), `exportedHandoff`와 `officializedWithPremise`의 `wording`·`agreed`를 더했다(둘 이상의 테스트가 사용).
- 2026-11-11: T1-10 `standing:"review_needed"` → 커밋된 동작인 `standing:"current"` + 기록된 영향 + `Review needed` 배지, 그래서 재전달에서 PRD v2가 포함됨(근거: S-10 read와 `handoff-redelivery`/`concept-correction`의 영향 모델).
- 2026-11-11: T2 이의 단정을 `under_review` 상태와 지목된 claim 문구로(근거: `crates/application/src/services/artifact_generated/handoff.rs` `official_bundle`의 `PointKind::Objection`).
- 2026-11-11: T3 범위 철회 대상을 `Pilot log`에서 전용 공개 자료로 바꾸고 외부 계정 seed를 AI 질문 뒤로 미뤘다.
- 2026-11-11 (리뷰 반영): `stateHandoffDelivery(…, acknowledged)`는 만들지 않고 7.12의 `stateDelivery(page, n, date)`를 그대로 썼다(확인 해제 경로는 7.9 spec 소유). T3-6은 4단계의 전체 선택을 다시 미리보기한다(`official-1`·`concept-2`만이 아니라 `prd-1` 포함).
- 2026-11-11 (리뷰 반영): `previewedHandoff`는 handoff-redelivery의 기존 helper보다 강하다(화면 JSON 바이트와 SHA-256 재계산 단정 추가). 그 spec의 `previewed`는 이 helper를 쓰는 한 줄 래퍼이므로 그 spec도 같은 단정을 받는다. 전달 비교 고정 문구 5개와 `topicUnavailable` locator를 `support.ts`로 올려 두 spec의 복사본을 지웠다.
- 2026-11-11 (리뷰 반영): T1-10의 전달 후 변경 행을 순서·개수·`part`까지 고정(`Official record v2…`, `PRD draft v2 needs review: …`×4(`Conditions and uncertainty`, `Premises and evidence`, `Open dissent…`, `undetermined`), `Concept 1 meaning 1 was corrected…`)하고 attention 라벨도 리터럴로 적는다. 5단계는 재생성된 `Premises and evidence`가 `Invariant 1 (version 2)`와 개정 문구를 포함하고 v1 부분과 다름을 확인한다. 3단계는 K-A 항목의 링크(label·anchor·screen)를 고정한다. 7단계는 포함 행 제목과 `states_notice`(T2·T3 포함)를 고정한다. JSON 본문 누출 검사는 모두 `containsJsonString`/파싱 뒤로 바꿨고 T3 7단계의 `probe(consultant)`는 제거 명령 전에 시작한다(제거가 내보낸 프레임도 관찰; 프레임 없음).
- 2026-11-11: 테스트 수 166/61은 `playwright test --list`의 값이다(정적 계수는 반복문으로 생성되는 테스트 때문에 부정확).

## Review Triage Log

- 독립 검토(`bmad-code-review` 변형: 통합 e2e의 vacuous 단언 검증; 구현자 sonnet-5.5와 다른 gpt-6.1-terra·glm-5.3-flash 경량 2개, gpt-6.1-sol edge-case, glm-5.3 blind).
  - 수정: 갱신된 PRD 부분의 내용 단언(`Invariant 1 (version 2)`·바뀐 문장·v1과 다름), 전달 후 변경 행의 정확한 집합·순서·개수와 리터럴 attention 라벨, 모든 비공개 값의 양성 확인 뒤 부재 검사, `privateBody` 양성 확인, 묶음 `states_notice` 단언, 제거 알림 probe를 제거 명령 앞으로, 포함 행 제목 정확 일치, K-A 링크 정확 일치, JSON 텍스트 검사는 `containsJsonString`, 알림 프레임의 UUID·비밀 검사, 반복 문장 상수·locator를 support.ts로, README 서술 정정, Change Log의 미기록 편차 기록.
  - 반증: 없음. 테스트 수 166은 `playwright test --list` 기준(정적 선언 수는 루프 생성 테스트 때문에 다름).
  - 한계(`deferred-work.md`): SSE 프레임에는 본문이 없어 비밀 문자열 검사는 구성상 실패할 수 없다, consultant의 제외 목록 DOM 검사가 owner보다 얇다, 다른 handoff·attention spec의 중복 helper.
- 게이트: 에픽 종결 전체 게이트. PG 166 passed(첫 실행), Turso는 `topic-workbench.spec.ts:15`(전체 suite 전용으로 기록된 flake)가 첫 실행에서 실패하고 재실행에서 166 passed.

## Design Notes

### 공통 setup과 seed(CLI 허용 표)

각 테스트는 `setupDecisionTopic(browser, label, prepare)`를 직접 쓴다(`officializedWithPremise`는 `agreeOnWording`의 `flow`(핵심 질문·개인 이유)를 버리므로 재합의·누출 검사에 쓸 수 없다). 반환된 pages는 [O, R, C] 순이고 세 page 모두 S-02가 열려 있다.

| 테스트 | `prepare` CLI seed(로그인 전) | 이후 CLI |
|---|---|---|
| T1 | `seedPremiseClaims`(공개 `Pilot log`, 조건부 P·Q·U, P Depends on Q); `workbench(O, {ProposeInvariant: …})` 불변 조건 1 | 없음 |
| T2 | `seedPremiseClaims`; `workbench(O, {RecordClaim: …"If premise"…})` + `RelateClaim(P Depends on if)`(handoff-preview 선례); `workbench(C, {RaiseObjection: {claim_id: U, …}})` 미해결 이의(artifact-update `objectToU` 선례) | 없음 |
| T3 | `seedPremiseClaims`; `workbench(R, {RegisterMaterial: … audience: "Only me"})`(handoff-preview 선례) | 마지막에 `run(["admin","topic-member","remove",…,"--member-handle","tracer_consultant"])` |

seed한 값은 여정 조작이 아니라 "이미 있던 자료·주장·이견"이다. 이후 모든 쓰기는 UI다. 공식화는 `agreeOnWording(fixture, "Agree", { premise: { state: "Conditional assumption", claim: claims.text.p }, wording: multilineWording })` → `officializeFrom(R, 1)`이고 `flow`를 보관한다(`wording`은 `\n` 포함, 6.11 선례). 세 page에 `#decision-official-status`가 `Official version 1 records decision wording v1`을 포함할 때까지 기다린다.

### T1 — KF-1 8–10 + KF-3 1–2·6–7: 공식 → 선택 초안 → 변경 → 갱신·표시 → 개념 → 전달 → 전달 후 변경 → 재전달

제목 예: `the official content becomes selected drafts, a client acceptance apart from team agreement, an invariant change updates only the affected parts and a marked version, and concepts, a delivered bundle, a later meaning correction and a separate re-delivery keep every version apart`.

1. **선택 생성 (KF-1 8; 7.1·7.4).** S-08 `decisionText(O, topic)`와 `topicLine(O)`를 기준으로 잡는다. O가 S-02 header 링크 `Artifacts (S-10)`로 `openArtifacts`를 열고(R·C도 연다), R·C의 `artifactsRead`를 먼저 등록한 뒤 `generatePrd(O)`, 이어 `generateKind(O, "ux")`. 증명: 세 구성원 read가 정규화 후 같고 초안은 PRD v1·UX v1뿐(`artifactDraftOf(…, "architecture"|"epic"|"story", 1)` 개수 0, read의 kind 집합 `{prd, ux}`); 각 초안 `[data-record-kind="draft_label"]` = `Draft — not official content`(확인, `artifact-prd.spec.ts:29`), section heading = `draftSectionHeadings`; PRD body는 공식 조건·불확실성 원문, `claims.text.p`와 `Conditional assumption`, `Invariant 1 (version 1)`을 포함(양성) 하고 `Verified fact`를 포함하지 않음. `decisionText`·`topicLine` 불변.
2. **고객 수용은 팀 합의와 별개 (KF-1 9; 6.7·6.8).** C가 `openClientRelay(C, topic)` → `openResultPreview` → `recordResultRelay(C, { channel: "email", date: utcDay(0) })` → `recordClientReview(C, 1, { outcome: "accepted", quote: multilineAcceptance, speaker, channel: "meeting", date: utcDay(0) })`. 증명: S-11 `reviewStatus`와 O의 공식 뷰 `officialReview`가 `reviewLine("accepted", 1, 1, 1, today)`이고 consensus 줄과 다른 요소; O의 S-10 read는 초안 수·version·standing이 1단계와 같다(수용이 초안을 바꾸지 않음).
3. **변경이 영향 부분을 표시 (KF-3 1–2; 7.2).** O·C의 `artifactsRead(v => 두 초안 모두 impacts 1개)`를 먼저 등록한다. R이 S-02에서 `form(R.locator('#invariant-${invariant}'), "Revise invariant")`에 Statement·Source·Applicability·Change reason을 넣고 `commit(R, target, "Revise invariant")`. 증명: PRD v1·UX v1 각각 impact 하나 `{ part: "Premises and evidence", cause: "Invariant 1 was revised: version 1 → 2.", reconsideration: { number: 1, status: "open" } }`, DOM `impactLines`와 일치, standing `review_needed`, **body·sections가 1단계 read와 바이트 동일**(재생성 아님). S-08에 `openHeading(1, 1)`. PRD impact의 `Open recorded change (S-09)` 링크를 `openImpactReview(O, topic, () => click)`로 따라가 `impactChange(O, row)`의 `generatedDrafts`가 2개(PRD v1·UX v1)임을 확인한다. [7.11 계획 전용] 동작 전 시작한 `attentionRead`로 O·R에 `draftReviewReason("PRD", 1, parts)`·`("UX", 1, parts)` 항목, C에 없음(같은 read에 O·R 양성이 있은 뒤).
4. **재합의·재공식화 (KF-3 6; 5.8 소유).** O·R 각각 `expectTopicVersionOf(understanding(page), decisionPanel(O))` → `checkUnderstanding(page, flow.question, …)` → `stateDecision(page, "Agree", O ? "RelatedMembers" : "Holder", …)`; consensus 줄 뒤 `officializeFrom(R, 2)`. 증명: 재논의 1이 `closedByOfficial(1, 2)`로 닫힘. O의 S-10 read에서 PRD v1의 `pending.parts`를 읽어 `Premises and evidence`를 포함하고 `Unconfirmed`를 포함하지 않으며 `undetermined:false`임을 확인한다(정확한 부분 목록은 read에서 얻고 하드코딩하지 않는다).
5. **영향 부분만 갱신·검토한 버전 공식 표시 (KF-3 7; 7.3).** `updateDraft(O, 1, "prd")` → 응답 ok, `#artifact-update-result` = `PRD draft v2 created by the update.`(확인, `artifact-update.spec.ts:46`). 반영 read에서 `partsOf(v1.body)`와 `partsOf(v2.body)`를 비교해 pending에 없던 부분은 바이트 동일, 있던 부분은 `update.parts[].regenerated`; v1 badge에 `artifactStatus.superseded`; UX v1은 여전히 `Review needed`(선택한 종류만 갱신). R이 `markDraft(R, 2)`(관련 구성원) → `#artifact-mark-result` = `PRD draft v2 marked as an official artifact.`, badge `artifactStatus.marked`, `#artifact-draft-2-mark` = `markFact("tracer_observer", t)`, `markBoundary`. 표시 전후 `decisionText`·`topicLine`·`openOfficialView(O).value.current`가 같다(표시는 S-08 결정·검증이 아님). [7.11 계획 전용] PRD 항목은 사라지고 UX 항목은 남는다.
6. **개념·다른 의미·관계·연결 (KF-1 2; 7.5·7.6).** O가 S-02 링크 `Concepts and relations (S-06)`로 `openConcepts`; `createConcept(O, { term: pilot, text: meaningA, sources: [conceptMaterialChoice(claims.text.material)] })`; R이 `addMeaning(R, 1, { text: meaningB })`; O가 `createConcept(O, { term: team, text: teamMeaning })`; `reloadConcepts` 후 R이 `recordRelation(R, { from: endKey(1,1,1), relationType: "depends_on", to: endKey(2,3,1), condition })`; O가 `recordLink(O, { meaning: endKey(1,1,1), target: targetCandidate(read, "claim", claims.text.p).key })`와 `target: targetCandidate(read, "official").key`. 증명: 개념 1 meanings 2개(작성자 O·R, 각 version 1, 텍스트 다름), 관계 1 줄에 조건과 `relationsNote`, 연결 2개; 다른 관계·의미가 자동 생기지 않음(read의 `relations.length===1`, `links.length===2`). 의미 번호는 read에서 얻는다(meaning 번호가 사안 전역이면 팀 의미는 3).
7. **외부 전달 미리보기 (KF-1 9; 7.8).** C가 S-10 링크 `Prepare an external handoff (S-10)`로 `openHandoff`(O·R도 연다; O에 `probe`). 후보 read는 세 구성원이 같다. C가 `official-2`, `prd-2`, `concept-1`, `concept-2`, `relation-1`을 선택·확인하고 UX는 선택하지 않는다(`chooseHandoff`), `previewedHandoff`. 증명(묶음 JSON 파싱): `handoff: { target, purpose }`, `topic.context_version` = 후보 read의 topic_version, `allowed_scope: { included: ["official-record-v2","prd-draft-v2","concept-1","concept-2","relation-1"], grants_write: false, grants_execution: false, recallable: false }`, `states_notice` 존재; `official_record`: wording·conditions·uncertainty = O의 공식 뷰 값(multiline 포함 `containsJsonString` 양성), `agreement: { state: "current", agreed_members: 2 }`, `client_review: { state: "accepted", official_version: 1 }`(수용은 과거 v1에 대한 것이며 현재 v2의 수용이 아님 — `client_review_bundle` 규칙에서 유도, 실제 값은 S-11 read의 `latest_client_review` currency와 맞춰 확인), premises의 P `conditional_assumption`+조건, `verified_fact` 없음; `artifacts`는 PRD 하나 `{ kind: "prd", version: 2, marking: "official_marked", based_on_official_version: 2, body: PRD v2 body }`, UX 없음; `concepts[0].meanings` 2개 분리; `relations[0].condition`. `sha256Hex(shown) === bundle_sha256`, `bundle_json`에 `tracer_` 없음, `onlyIds(bundle_json, unique, [])`. 이 시점 `delivery` 알림 0.
8. **내보내기 (7.9).** `handoffExport(C)` → receipt `{ export: 1, bundle_sha256: preview, bundle_json: preview }`. O·R의 `handoffRecord(page, 1)` 상태 `Not recorded as delivered.`(live), 사안 버전 불변, O probe의 `delivery` 1. [7.11 계획 전용] C에게만 `pendingReason(1, v)`; O·R 없음.
9. **구성원의 전달 확인 (7.9·7.10).** `stateHandoffDelivery(C, 1, today, true)` → 세 구성원 `#handoff-record-1-status` = `Delivered on ${today} (recorded by tracer_consultant as delivery 1).`(확인), 비교 블록 `No recorded change to the delivered items since export.`와 no-recall 고지(7.10 작업 트리). Export 1 핵심 블록(title·target·purpose·items·sha256·status)을 저장한다. [7.11 계획 전용] C의 K-P 사라짐.
10. **전달 후 변경 (KF-3 2·7; 7.7·7.10).** O·C의 `handoffRead(v => records[0].comparison?.changes.length > 0)`를 먼저 등록하고 O의 `delivery` 알림 수를 기준으로 잡는다. R이 S-06에서 `correctMeaning(R, 1, { text, reason }, "Meaning corrected. Linked decision context changed.")`(확인). 증명: S-08 `openHeading(2, 2)`; S-10 PRD v2 standing `review_needed`; Export 1에 `Changed since delivery. The recipient still has the delivered version.`과 행 중 `Official record v2 is under reconsideration.`, `PRD draft v2 needs review: …`, `Concept 1 meaning 1 was corrected from v1 to v2.`이 7.10 순서로 있고 DOM 행 텍스트 = read의 `comparison.changes[].text`(+Affected part); 세 구성원 비교 블록 innerText 동일; Export 1 핵심 블록이 9단계 저장값과 같음; `records_total` 1, `redelivers`·`redelivered_as` 없음, O의 `delivery` 알림 증가 0(외부·자동 동작 없음). [7.11 계획 전용] O·R(관련)과 C(내보낸·확인한 사람)에게 `deliveredChangedReason(1, today, labels)`.
11. **별도 재전달 (KF-3 7; 7.10).** C가 `handoffRedeliver(C, 1)` 클릭 → `Re-delivery of Export 1 to the same external target. …` 고지, 대상 입력 읽기 전용, 이전 항목이 현재 version으로 선택되고 **확인은 전부 해제**. 확인 없이 미리보기하면 확인 안 된 항목이 `Not included: external sharing was not confirmed for this item.`(한 번만). 전부 확인 후 미리보기 → `Compared with Export 1` 행이 있음; `handoffExport` → export 2; `stateHandoffDelivery(C, 2, today, true)`. 증명: Export 2 chain `Re-delivers Export 1.`, Export 1 chain `Re-delivered as Export 2.`, Export 1 핵심 블록 불변, Export 1에 재전달 버튼 없음; 묶음 2의 `concepts[0].meanings` 중 의미 1 version 2, `agreement.state: "under_reconsideration"`, `client_review`는 여전히 과거 v1 수용(이월·승격 없음). [7.11 계획 전용] Export 1의 K-D 사라짐, Export 2는 변경 없음이라 항목 없음.
12. **T1 비공개·식별자.** R의 S-08 Holder 이유(`flow.observerReason`)와 R의 이해 답이 R 화면에 보이는 양성 확인 뒤, 두 묶음 객체·모든 handoff/artifact/concepts read value에서 `containsJsonString(…, secret) === false`, C·O page `noLeaks`. 모든 read text에 `onlyIds(text, unique, [topic])`, handoff·S-10 DOM에 `uuid` 없음(topic id 제거 후).

### T2 — KF-2 2·7: 다중 전문가의 충돌·조건부 입력은 조건·불확실성·별개 의미로 남는다

1. **같은 용어의 서로 다른 의미 (7.5).** 공식화 **전에** S-06에서 O `createConcept(term, meaningA, sources: [Pilot log])`, R `addMeaning(1, meaningB)`, C `addMeaning(1, meaningC)`. 세 구성원 read 동일, 의미 3개 각자 `recorded_by`·version 1·텍스트 다름; `conceptsDescription` 표시.
2. **충돌 관계와 조건 (7.6).** R이 `recordRelation({ from: endKey(1, m2, 1), relationType: "disputes", to: endKey(1, m1, 1), condition })`. 증명: 관계 줄의 종류·조건·`relationsNote`; 의미 수 3 유지(자동 병합·추가 없음).
3. **합의는 관련 구성원의 명시 동의만 (S-08; 5.1 소유).** `agreeOnWording`(P 연결, multiline 불확실성) → `officializeFrom(R, 1)`. 증명: consensus `all 2 related members agree`; 공식 뷰가 C의 미해결 이의·조건부 claim으로의 링크를 계속 보임(5.1 기존 문구); 의미 텍스트 A·B·C가 공식 내용 read에 없음(양성: S-06 read에 있음).
4. **목적에 맞는 산출물만 (KF-2 7; 7.4).** O가 `generateKind(O, "architecture")`. 증명: Architecture v1만 존재(PRD·UX·Epic·Story 0); body의 `Conditions and uncertainty`에 조건·불확실성 원문, `Premises and evidence`에 P `Conditional assumption`과 if 전제 `If premise`, `Open dissent and unresolved points`에 C의 이의 사유; `Verified fact` 없음.
5. **묶음에서도 분리 유지 (7.8).** R이 `official-1`, `architecture-1`, `concept-1`, `relation-1`을 선택·확인해 미리보기, 이어 C가 같은 선택으로 미리보기. 증명: 두 응답의 `bundle_json`·SHA 동일; `concepts[0].meanings` 3개(텍스트 A·B·C 각각, 하나로 합친 텍스트 없음), `relations[0]` `{ kind: "disputes", condition }`; premises 상태 `conditional_assumption`·`if_premise`, `open_points`에 이의, `verified_fact` 없음; `agreement.agreed_members: 2`(C의 의미·이의가 동의로 세어지지 않음), `client_review.state: "not_relayed"`; `artifacts[0]` `{ kind: "architecture", marking: "draft" }`.
6. **식별자.** 미리보기·read text `onlyIds`, handoff DOM UUID 없음, 묶음 `tracer_` 없음.

### T3 — 비공개 경계와 범위 철회·제거

1. **비공개 입력 (S-03; 4.x 소유).** R이 `openSession(R)` → `ask(R, privateQuestion)`; R에게 `qaArticle(R, privateQuestion)` 양성. 공식화(`agreeOnWording` → `officializeFrom(R, 1)`).
2. **비공개 소유자가 만든 초안에도 없음 (7.1).** R이 `generatePrd(R)`. O·R·C의 S-10 read 정규화 동일(개수 오라클 없음); body·lineage에 Only-me 제목·본문·`Only me`·비공개 질문·답 marker 없음(`containsJsonString` false; 양성 fence: R의 S-02 materials read에 제목 있음).
3. **개념 출처 (7.5).** R이 개념 1을 Only-me 자료와 `Pilot log`를 출처로 만들고, O가 개념 2를 `Pilot log`만 출처로 만든다. R의 concepts read에 Only-me 제목 있음(양성), O·C read·DOM에 제목·자리표시·개수 없음.
4. **후보·미리보기·오류 (7.8).** O·R·C 후보 read 정규화 동일(개념 1 미제공; 개념 2 lineage `1 sources every member can see`). R이 `official-1`, `prd-1`, `concept-2`를 미리보기하면 R의 excluded는 Only-me 제목 사유 행 정확히 하나(7.8 `privateReason(title)`; `handoff-preview.spec.ts:496`의 소유자 동작, 착수 시 확인)이고 included에 개념 1이 없다. O가 같은 요청을 보내면 `bundle_json`·SHA가 R과 같고 excluded는 비어 있다(소유자 외에는 행·제목·개수 없음). O가 숨은 개념 1을 지명한 요청과 없는 개념 9를 지명한 요청을 각각 `replay` → 두 응답이 같고 `The selection changed. Reload the handoff and choose again.`(존재 오라클 없음).
5. **기록과 개수 (7.9).** R이 내보내고 전달 확인한다. O·C의 Export 1 행(제목의 `3 items`, items label, 상태)이 R과 같고 Only-me 흔적 없음; `records_total` 동일.
6. **범위 철회 시 내보내기 거부 (tickets verify; 7.9 소유).** R이 `official-1`, `concept-2`를 다시 미리보기(exportable). O가 S-02 `form(O.locator('#material-${pilotLog}'), "Withdraw material")`로 `Pilot log`를 철회(UI). R 화면 후보 note `Source unavailable`(live)을 기다린 뒤 `handoffExport(R)` → 응답 실패·`p#handoff-export-error` = `Not exported: some chosen items can no longer be included. Preview again to see why.`(확인), `records_total` 1 유지, O probe `delivery` 증가 0.
7. **제거된 구성원·비구성원.** C가 handoff 화면을 연 상태에서 CLI로 C 제거 → C에 `Topic unavailable` alert(cliLive), records·items 없음. C의 이전 handoff read 요청과 미리보기 요청을 `replay`(실제 topic)와 `replay`(임의 topic id) → 둘 다 실패, status·body 동일, `not found`; 응답에 대상·목적·SHA·제목 없음. O의 probe가 이후 `delivery`/`material` 알림을 받은 뒤(양성 fence) C의 probe에는 이 topic 알림이 제거 뒤 없다.
8. **최종 누출 스캔.** O·C의 모든 read value·DOM에서 Only-me 제목·본문·`Only me`·비공개 질문/답 marker 부재(`containsJsonString`·`noLeaks`), R read에는 제목 양성. `onlyIds`·UUID 스캔.

### 고정 문구·DOM 출처

번역 제안이 아니라 실제 컴포넌트·기존 spec 값이다. 공통 상수는 `support.ts`에서 import하고 없는 문구만 spec 상수로 둔다.

| 표면 | 값 | 근거 |
|---|---|---|
| 초안 | `Draft — not official content`, `PRD draft v{n} created by the update.`, `PRD draft v{n} marked as an official artifact.`, `artifactStatus.*`, `markBoundary`, `markFact` | `artifact-prd.spec.ts:29`, `artifact-update.spec.ts:46-47`, `support.ts:1889-1897` (확인) |
| 영향 | `Invariant 1 was revised: version {a} → {b}.`, `impactLines`, `Open recorded change (S-09)` | `artifact-impact.spec.ts:30`, `support.ts:1869-1876` (확인) |
| 개념 | `Concept recorded.`, `Meaning added.`, `Meaning corrected. Linked decision context changed.`, `relationsNote` | `support.ts:2067-2101`, `handoff-delivery.spec.ts:59` (확인) |
| 전달 | `Not recorded as delivered.`, `Delivered on {d} (recorded by {h} as delivery {n}).`, `Not exported: some chosen items can no longer be included. Preview again to see why.`, `Not included: external sharing was not confirmed for this item.`, `The selection changed. Reload the handoff and choose again.` | `handoff-delivery.spec.ts:46,52,64`, `handoff-preview.spec.ts:57,534` (확인) |
| 전달 후 비교·재전달 | `Changed since delivery. …`, `No recorded change …`, no-recall, `Re-delivery of Export {n} …`, `Compared with Export {n}`, `Re-delivers Export {n}.`, `Re-delivered as Export {m}.` | `handoff-redelivery.spec.ts:31-44`, `compare.rs`, `records.rs` (7.10 작업 트리) |
| 고객 검토 | `reviewLine`, `pastReview`, `reviewBinding` | `support.ts:1697-1722` (확인) |
| attention | K-A/K-D/K-P 문장·링크 label | `story-artifact-attention-plan.md` Design Notes (계획 전용) |

### 독립성·flake 위험과 대응

- **공유 포화 호스트.** 전체 suite는 worker 1, 160여 테스트가 한 호스트에서 돈다. 모든 live 대기는 `live`(30 s)·`cliLive`(60 s)·reflected-read helper 기본 60 s를 쓰고, 읽기 대기는 동작 전에 등록한다. 테스트 timeout만 넉넉히 두고 개별 대기 상수를 새로 만들지 않는다.
- **`topic-workbench` 전체 실행 전용 flake**(`deferred-work.md:236,243`, 원인 미확정). 이 spec은 `topic-workbench`를 건드리지 않고 같은 응답 유실 패턴을 쓰지 않는다. Main gate에서 그 spec만 실패하면 기존 규칙대로 stage를 한 번 재실행하고 결과를 기록하며 7.13에서 고치지 않는다.
- **SSE 재연결 동작.** 재연결의 첫 frame `access_recheck`은 화면의 보호 상태(유지된 export 결과·미리보기 바이트)를 초기화한다(`handoff-delivery.spec.ts:155-190`). 그래서 내보낸 바이트는 응답 receipt·미리보기 응답에서 단정하고, 이후 단계는 `handoffRecord` 행과 read로만 단정한다. 페이지 이동은 `probe`를 지우므로 probe 결과는 이동 전에 읽고, 이동 뒤 필요하면 다시 시작한다. `delivery`·`concept` 알림 수는 "증가 0"을 단정하기 전에 같은 commit의 다른 종류 알림(양성)을 먼저 기다린다.
- **`sharing.spec.ts` reload 대기 문제**(`deferred-work.md:255`). 같은 실수를 피하려고 이 spec은 `Reload` 버튼 직후 DOM을 읽지 않고 `reloadArtifacts`/`reloadConcepts`처럼 적용된 read를 돌려주는 helper만 쓴다. `sharing.spec.ts`가 전체 gate에서 흔들리면 기록·재실행만 하고 고치지 않는다(별도 deferred 항목).
- **번호 오라클.** 의미·개념 번호는 read에서 얻는다. 재논의 번호는 테스트 사안 안에서만 1·2다.

## Verification

계획 작성자는 cargo/docker/playwright를 실행하지 않았다. 아래는 구현·검증 담당과 Main에게 주는 명령이다. `local://impl-rules.md`의 build-target·직렬 cargo·이미지 빌드 우회(`COMPOSE_FILE=docker-compose.yml:/tmp/e2e-gate-override.yml BUILDX_BAKE_ENTITLEMENTS_FS=0`)를 따른다. PG와 Turso는 **순차**로, 전용 compose project로 실행하고 끝나면 그 project만 `down -v`한다.

**Commands (targeted):**

- `npx --prefix e2e tsc --noEmit --strict --noUnusedLocals`(spec+support; 기존 6.11 방식) -- expected: 오류 0
- PG: `docker compose --project-name ideapot-e7kf-pg --profile e2e build playwright app-e2e seed`, `up -d app-e2e seed`, 준비 확인 뒤 `run --rm --no-deps playwright sh -ec 'npm ci --no-audit --no-fund && npx playwright test --list && npx playwright test epic-artifacts-handoff.spec.ts --project=existing --repeat-each=2 && npx playwright test "(^|/)(artifact|concept|handoff)-[^/]*\.spec\.ts$" --project=existing'`, `down -v` -- expected: 목록 166 tests / 61 files, 새 spec 6 passed, epic-7 sibling 전부 통과(helper를 옮겼으면 세 handoff spec 포함은 이 정규식이 덮음)
- Turso: 같은 명령을 `--project-name ideapot-e7kf-turso --profile turso-e2e`, 서비스 `playwright-turso app-e2e-turso`로 -- expected: 같음
- 제품 diff가 없으면 cargo는 기본 gate가 아니다. 실제 결함 수정이 생기면 그 계층 회귀·fmt·clippy를 cargo 소유자와 조정한다.

**에픽 종료 검증 목록(Main/orchestrator가 7.13 뒤 실행):** 에픽 7 마지막 엔트리이므로 기존 gate 전체를 한 번 돈다 — `fmt`(`cargo fmt --check`), `clippy`(workspace `--features ideapot-adapters/pg,ideapot-adapters/turso -D warnings`, s3, extract), `workspace_test`, `local_blob`, `s3_blob`, `extraction`, `pg_ignored`, `conformance`(memory·PG·Turso), `xtask_verify`, `wasm_build`, `wasm_clippy`, `license`(`cargo deny check licenses`), `e2e_pg`, `e2e_turso`(각 stack 기본 playwright 명령, **166 passed** = `existing` 165 + `sharing-defaults` 1; `existing` 실패로 정책 project가 skipped면 166 passed로 보고하지 않음). 추가 확인: `git diff --stat <7.1 baseline>..HEAD -- crates/domain/tests/golden/`에 새 파일만 있고 기존 golden 수정 0; `rg -n 'allow\(clippy' crates/`에 에픽 7이 더한 줄 0; README 수(61 / 60 / 166)와 `--list` 일치. 각 실패는 단독 `--repeat-each`로 분리하고 known flake(`topic-workbench`, `sharing`)는 stage 재실행 1회로 기록한다. 실제 실행한 범위만 보고한다.

**Manual checks:**

- 새 spec에 `waitForTimeout`·서버 재호출 `expect.poll`·`test.skip`·`retry`가 없는가; 모든 음성 단정 앞에 양성 fence가 있는가; CLI 호출이 seed 표와 구성원 제거뿐인가.

## USER-DECISION DEFAULTS

1. spec 하나(`e2e/epic-artifacts-handoff.spec.ts`)에 테스트 3개(T1 KF-1 8–10+KF-3 본류, T2 KF-2, T3 비공개·범위 철회·제거)로 61 spec / 60 `existing` / backend stack당 166 tests를 목표로 한다. 대안: 비공개를 T1에 섞어 테스트 2개(시간 단축, 실패 원인 분리 약화).
2. 계정은 세 tracer 계정만 쓰고 비구성원은 "제거된 구성원 + 없는 사안 replay 동일 응답"으로 증명한다. 한 번도 구성원이 아니었던 계정의 경우는 7.8·7.9 spec이 소유한다. 대안: demo `jimin`을 외부인으로 추가(환경 변수 2개 추가 필요).
3. KF-1의 컨설턴트 역할은 관련 아닌 구성원 C가 맡아 고객 중계·내보내기·전달 확인·재전달을 한다(7.9·7.10은 현재 구성원 누구나 허용). 공식 표시는 관련 구성원 R이 한다(7.3).
4. 전달 전 변경은 S-02 UI의 불변 조건 개정, 전달 후 변경은 주장·공식 기록에 연결된 의미 정정으로 한다. 고객 진술 정정·대체와 가져온 artifact의 기록된 영향(3.13)은 7.2 spec이 증명하므로 반복하지 않는다(공백으로 기록).
5. 재전달 전에 다시 공식화하지 않는다. 재논의 중인 공식 기록을 상태 그대로 재전달해 "상태는 사실로 바뀌지 않는다"를 보인다.
6. 다섯 산출물 종류 중 PRD·UX(T1)와 Architecture(T2)만 통합 여정에 넣는다. Epic·Story는 7.4 spec이 소유한다.
7. 7.11 attention 확인은 착수 시 커밋된 7.11 규칙을 따라 T1 3·5·8–11단계에 붙인다. 7.11 계획과 실제가 다르면 실제를 따르고 Plan Change Log에 적는다.
8. handoff spec 지역 helper는 7.12가 옮기지 않았을 때만 본문 그대로 `support.ts`로 옮기며 복사본을 남기지 않는다.
9. PG 기준 단계 시간 한도(T1 300 s, T2 180 s, T3 240 s)를 넘으면 한도를 올리지 않고 Main에 보고한다.

## Auto Run Result

- status: built. 기준 revision `b3b1d73`.
- 게이트(에픽 종결): fmt, clippy(workspace, s3, extract), workspace test 2865 passed, local/s3 blob, extraction, pg_ignored, conformance(memory/Turso/PG), xtask verify, wasm build/clippy, license 통과.
- e2e: PG 166 passed, Turso 166 passed. README 기준 61 spec files / 60 `existing` / 166 tests per stack.
- 테스트 전용: 제품 코드·이벤트·golden 변경 없음.
- 리뷰: 구현자 sonnet-5.5와 다른 gpt-6.1-sol·terra, glm-5.3·flash.
- 환경: 사용자의 observability 작업(README의 OTel 절 포함)은 커밋에서 제외했다.
