---
title: '에픽 통합 e2e suite: KF-1 중계 단계'
type: 'feature'
ticket: '11'
created: '2026-11-06'
status: 'built'
baseline_revision: '694598201dc48644fc97d808419e9a10f424f529'
route: 'full'
route_source: 'auto'
risk: 'medium'
review: 'quick'
review_source: 'pinned'
lenses_ran: []
review_loop_iteration: 0
followup_review_recommended: false
context:
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-client-relay/epic-client-relay.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-client-relay/tickets.toml'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-officialization-and-impact/story-kf3-integration-suite-plan.md'
warnings: ['oversized']
deferred: []
---

<intent-contract>

## Intent

**Problem:** 엔트리 1–9의 개별 브라우저 spec은 각 기록의 규칙을 덮지만, KF-1 2·5·9·10단계의 질문 보관 → 전달 → 답·의견·팀 해석 구분 → 영향 재검토·비가역 실행 정지 → 인용 재검토 → 재합의·재공식화 → 결과 중계·명시 수용 → 과거 버전 수용의 전체 연결을 한 사안에서 증명하지 않는다. 엔트리 11과 envelope의 네 Done-when은 이 연결을 PG·Turso 모두에서, 침묵의 수용 추정과 비공개 노출 없이 요구한다.

**Approach:** `e2e/epic-client-relay.spec.ts` 하나에 다중 사용자 테스트 **2개**를 추가한다. T1은 실제 UI를 잇는 본류와 수신자·외부인·다른 사안 격리, T2는 무응답·팀 합의·공식화·결과 중계가 수용/독촉을 만들지 않는 실패 경로다. 준비용 사안 seed·구성원 admit만 CLI로 하고 여정의 모든 쓰기는 UI와 `support.ts` helper로 한다. 새 제품 기능은 만들지 않는다.

## Boundaries & Constraints

**Always:**

- KF-3의 다섯 계정을 재사용한다. O=`tracer_owner`(소유자·관련), R=`tracer_observer`(전문가·관련·해석 주장 작성자), C=`tracer_consultant`(비관련 구성원·고객 진술/응답 기록자), M=`minseo`(민서·비관련 구성원·질문 작성자), X=`jimin`(사안 비구성원). 고객은 계정이 아니라 진술의 `speaker` 문자열이다. 역할명은 제품 권한을 새로 만들지 않는다.
- 초기 환경 guard는 `IDEAPOT_CLI`, 세 `TRACER_*_PASSWORD`, `DEMO_MINSEO_PASSWORD`, `DEMO_JIMIN_PASSWORD`를 요구한다(KF-3의 같은 오류 문장 재사용). compose seed 자체는 `DEMO_JUNHO_PASSWORD`도 요구한다. `demo/fixture.json:3-6`은 M·X를 생성하고, `e2e/fixtures/tracer.json:3-11`은 O·R을 생성하며 `seedTopicAccounts`가 C를 추가한다. `seedTopicAccounts`가 demo 계정을 만드는 것으로 가정하지 않는다.
- 테스트마다 `randomUUID()`·독립 임시 디렉터리·독립 사안과 계정별 browser context를 사용한다. O·R·C·M의 기본 page는 S-02를 유지해 live·요약·attention을 관찰한다. M·C는 같은 자기 context에 S-11 작업 tab을 하나씩 열어 UI를 조작한다. X는 독립 context의 S-01 page를 유지한다. `finally`와 setup 실패 경로에서 context/임시 디렉터리를 정리한다.
- 모든 baseline은 새로 연 화면의 적용된 read에서 얻는다. `Read at …`와 `read_at_micros`만 정규화한다. 사안 버전·공식 버전·진술 문안 버전·응답 번호는 별개다. 첫 공식화의 사안 버전 `a`, 표시한 답의 `t=a+1`, 정정의 `tc=t+1`은 receipt와 화면 양쪽에서 확인한다. 나머지 단계는 실제 적용된 버전을 읽고 다음 명령에 쓴다. 공식화/중계/수용/무응답이 사안 버전을 전진시킨다고 가정하지 않는다.
- T1 `test.setTimeout(360_000)`, T2 `240_000`; `signIn` 기본 15 s, UI live는 `live` 30 s, CLI 반영은 `cliLive` 60 s, 기존 reflected-read helper는 60 s다. PG에서 T1이 240 s를 넘으면 소요 시간과 병목을 Main에 보고하며 한도를 더 올리지 않는다. `local://impl-rules.md`의 PG advisory-lock 교훈대로 새 서버 polling·추가 상시 read를 만들지 않는다.
- `clientRelayRead`·`workbenchRead`·`attentionRead`·`relaySummaryRead`·`executionsRead`·`impactRead` 대기를 원인 동작 **전에** 등록한다. 같은 commit의 양성 read/실제 rendered 상태를 기다린 뒤 부재를 단정한다. 다른 패널/다른 사람의 후속 쓰기 전에 `expectTopicVersionOf`와 해당 workbench/S-11 버전도 맞춘다. 서버를 재호출하는 `expect.poll`은 금지하고, 기존 helper 내부 및 브라우저 probe 관측만 허용한다.
- 엔트리 9의 `relaySummary`, `relaySummaryRead`, `relayCounts`, `answerReason`, `reviewReason`, `statementChangedImpact`, `recheckAction`, `#client-relay-summary-counts`, `#client-relay-summary-review` 및 attention 수신 규칙은 **built-in-working-tree**다. 계획 작성 때 `story-relay-summary-attention-plan.md`와 실제 `crates/web/src/client_relay.rs:132-190`, `e2e/support.ts:1205-1227`, `e2e/client-relay-attention.spec.ts`에서 확인했다. 옛 계획의 `[P9] plan-only` 표기는 현재 구현 상태를 뜻하지 않는다. 구현 시작 때 엔트리 9가 커밋된 코드에서 이름·문구·수신 규칙을 다시 확인하고, 엔트리 10 helper 정리가 이미 반영됐다면 그 이름을 사용하며 차이는 Plan Change Log에 근거를 적는다.
- `e2e/playwright.config.ts`에 등록하고 README의 설명·targeted 실행 절·수를 갱신한다. 이전 47 spec / `existing` 46 spec / 122 test → 엔트리 9 뒤 **48 / 47 / 125**(현재 작업 트리 README와 일치) → 이 엔트리 뒤 **49 / 48 / 127**. `existing` 테스트는 126개, 정책 변경용 `sharing-defaults`는 1개다. 총 테스트 수와 spec 수를 혼동하지 않는다.
- 실제 결함 규칙: 확정 계약과 실제 컴포넌트 문구에 맞는 단정이 실패하면 테스트에서 우회하지 말고 원인을 최소 수정하고 그 계층(domain/application/web)의 회귀 테스트를 추가한다. 증상·원인·수정·회귀를 Implementation Notes와 최종 보고에 기록한다. 제품 결정, 새 이벤트/저장 규약이 필요하면 그 변경은 멈추고 Main에 보고한다. 근거 없는 테스트 가정이면 테스트/계획 가정을 고치고 출처를 남긴다.

**Never:**

- S-10 산출물 생성/전달, S-04 외부 수신자, 고객 로그인·발송·기한·독촉·자동 무응답, AI 호출, 새 제품 기능·의존성·migration·golden 변경을 더하지 않는다. epic 7을 대신 구현하지 않는다.
- SQL/API로 질문·진술·해석·중계·수용·정렬·공식화·실행을 준비하거나 UI 여정을 단축하지 않는다. `replay`는 실제 읽기 요청의 비구성원 접근 비교에만 사용한다(명령 전송 금지).
- `waitForTimeout`, sleep, flake 재시도, live 실패를 숨기는 reload/재방문, `test.skip`/`fixme`, timeout 무제한 증액, `<option>` 문구 단정, 제출 전 낙관 상태 단정을 하지 않는다. 새 목록을 `article`로 만들거나 찾지 않는다(기존 주장 카드 `article#claim-*`는 그대로 쓴다).
- 기존 spec의 경계 사례(응답 유실 복구·diff baseline·날짜/제어문자·위조/경합·멤버 제거·모든 DTO 키·모든 응답 결과)를 복제하지 않는다. 기존 테스트 본문/단정·fixture·`.env*`·`tickets.toml`·다른 계획을 바꾸지 않는다. 이 작업은 stage/commit을 하지 않는다.

## I/O & Edge-Case Matrix

| Scenario | Input / State | Expected Output / Behavior | Error Handling |
|---|---|---|---|
| T1 질문→답·의견·해석 | M 질문을 C가 전달, 답과 의견을 각각 기록, R이 답을 인용한 주장 작성 | 질문·답·의견·해석의 고정 종류/출처가 따로 유지; 전달만으로 `Unconfirmed by client` 제거 안 됨; 인용은 검증된 사실이 아님 | 실패는 결함 규칙 |
| T1 맥락 변경 | 공식 v1·비가역 E1 이후 C가 결정에 표시한 답 기록 | 한 commit에 Topic +1, 재논의 1·S-09 원인, E1 `halted`; O/R 맥락 항목, M만 질문 답 항목, C/X 없음 | 같음 |
| T1 정정·재인용 | R 주장 P가 진술 1/v1 인용, C가 전사 오류 정정 | 진술 v2와 이전 문안·이유 보존, P 재검토·R에게만 주장 항목, 열린 재논의에 합류; R 재검토 뒤 해소 | 같음 |
| T1 결과 검토 | 재합의 공식 v2의 미리보기→중계 1→명시 Accepted 응답 1 | 중계만으로 수용 없음; 수용은 공식 v2 하나에만 매임; O/R 검토 항목, M/C/X 없음 | 같음 |
| T1 이후 고객 변경 | 진술 1을 이후 진술 3으로 대체→재합의 공식 v3 | P 재검토·재논의 2; 과거 공식 v2 수용 보존, 현재 공식 v3 미검토; 수용 attention 사라짐 | 같음 |
| T2 침묵 | 질문 2개, 400일 전 중계 1개, 명시 무응답 1개, 팀 전원 동의·공식화·결과 중계 | 미확인 2·무응답 1·진술 0, 고객 응답/수용 없음, 누구에게도 독촉 항목 없음; 정렬·합의가 고객 응답을 대신하지 않음 | 같음 |
| 격리 | 비관련 M/C·외부인 X·다른 사안 | 구성원은 같은 S-11/요약, 대상별 attention만; X의 실제/없는 사안은 같은 unavailable 응답·SSE 0; 다른 사안 무변화 | 같음 |

</intent-contract>

## Code Map

- `e2e/epic-client-relay.spec.ts` — 유일한 새 spec, T1/T2·타입·고정 문구 상수·setup.
- `e2e/support.ts` — 기존 helper 재사용. 필요한 helper는 이미 있다; 기본 변경 없음. 새 공통 helper가 정말 필요하면 여기에만 둔다. 다른 spec의 helper를 이동해야 한다면 본문 보존·export/import·원 정의 제거만 하고 해당 spec 회귀를 지정한다(복사본을 남기지 않는다).
- `e2e/playwright.config.ts:5` — `epic-client-relay.spec.ts`를 relay 단일 spec들 다음, `sharing-defaults.spec.ts` 이전에 등록. project 의존성/worker 설정은 변경하지 않는다.
- `README.md:869,898-906,914,2314-2414` — 49 spec / 127 test, `existing` 48 baseline spec, 새 suite 설명·실행 절.
- 선례: `e2e/epic-officialization.spec.ts:20-134,500-550` — demo 환경 guard·CLI admit·DecisionFixture 조립·외부인·다른 사안 격리. 해당 KF-3 계획의 계약·결함 규칙도 따른다.
- 엔트리별 근거: `e2e/client-relay.spec.ts`, `client-relay-context.spec.ts`(표시 답·재논의·실행), `client-relay-interpretation.spec.ts`(고정 label·인용 폼), `client-relay-correction.spec.ts`(정정/대체·작성자 attention), `client-relay-record.spec.ts`(침묵), `client-relay-result-review.spec.ts`(정확한 미리보기·multiline SSE), `client-relay-acceptance.spec.ts`(버전 귀속·독립 수용), `client-relay-attention.spec.ts`(working-tree 엔트리 9).
- 제품 문구/DOM: `crates/web/src/client_relay.rs`의 `ClientRelaySummaryDisplay`, `QuestionItem`, 진술/해석/결과/응답 렌더와 `client_review_status`; `crates/web/src/workbench.rs`의 주장 인용·재검토 폼; `crates/web/src/{impact,execution,official,agreement}.rs`의 기존 상태 표시. 수신 근거는 `crates/application/src/services/attention/items.rs`의 중계 항목이다. 제품 수정은 실제 결함일 때만 한다.
- fixture 근거: `demo/fixture.json`, `e2e/fixtures/tracer.json`, `docker-compose.yml:193-258,266-331` — demo→tracer seed 순서, RustFS 공유, PG/Turso 서비스·환경.

## Tasks & Acceptance

**Execution:**

- [ ] `e2e/epic-client-relay.spec.ts` — 아래 setup과 T1/T2를 구현한다. 기존 helper를 가져오고 UI 상태/적용 read/부재 양성 대조를 함께 단정한다. I/O matrix의 오류·음성 경우는 두 테스트에 포함하며 새 테스트를 더 늘리지 않는다.
- [ ] `e2e/playwright.config.ts`, `README.md` — 등록·설명·수·아래 compose targeted 명령을 갱신한다. 기존 125개 테스트의 `(project,file,name)`은 유지하고 새 테스트 2개만 더한다.
- [ ] 검증 담당 — PG/Turso targeted 반복과 relay sibling·KF-3 회귀를 순차 실행하고 결과·단계 시간·실제 결함 여부를 Implementation Notes에 기록한다. 전체 suite는 Main gate다. helper 이동이 없다면 불필요한 기존 spec 편집은 하지 않는다.

**Acceptance Criteria:**

- 두 backend에서 새 spec `--project=existing --repeat-each=2`가 각각 **4 passed**, 등록 목록이 **127 tests / 49 files**이며 기존 125개 이름·project가 보존된다.
- 아래 수락 매핑의 네 Done-when을 T1/T2가 함께 만족한다. 요약·공식 상태·팀 합의·고객 수용은 서로 다른 요소에 있고, 마지막 공식 버전에 수용 기록을 만들어 내지 않는다.
- DTO·DOM/aria/title·SSE에 구성원 UUID나 비공개 본문이 없고, 외부인은 사안 존재도 구분하지 못하며 다른 사안의 baseline은 불변이다. 테스트 자체가 입력한 값/JSON escaping 때문에 누출 단정이 무효가 되지 않는다.
- 제품 diff는 없거나, 실제 결함의 최소 수정과 해당 계층 회귀로만 설명된다. 테스트를 통과시키기 위한 API 준비·단정 완화·기능 추가는 없다.

### KF-1 / envelope 수락 매핑

| envelope Done-when | KF-1 단계 | 검증 지점 |
|---|---|---|
| 1. S-11 질문·답·의견·팀 해석 출처 구분 | 2·5 | T1 1–6: M 질문, C 전달/고객 원문, 독립 의견, R 주장 인용·상태·handle; 정정해도 종류를 바꾸지 않음 |
| 2. 기존 맥락을 바꾼 답이 영향 재검토로 이어짐 | 5 | T1 4·7–9·12: S-09 왕복 링크·원인·공식 재논의·E1 정지·인용 재검토·재합의 |
| 3. 무응답/팀 합의는 수용 추정 없음 | 5·9·10 | T2 전체, T1 9–13: 응답 없는 중계와 명시 수용 분리, 공식 v2만 수용, 공식 v3 미검토 |
| 4. KF-1 중계 단계 e2e 통과 | 2·5·9·10 | PG/Turso의 등록된 두 테스트, 반복 실행·Main 전체 gate; T1 14와 privacy 절의 무관 사안/외부인/UUID 검증 |

## Implementation Notes

- 구현: `e2e/epic-client-relay.spec.ts`(2개 테스트: T1 본류 14단계, T2 침묵 5단계), `e2e/playwright.config.ts`(`client-relay-attention.spec.ts` 다음, `sharing-defaults.spec.ts` 이전 등록), `README.md`(49 spec / 48 baseline / 127 test, 설명, `--repeat-each=2` targeted 절). `support.ts`·다른 spec·제품 코드는 바꾸지 않았다. 새 helper는 spec 안의 로컬 함수(`setup`, `otherState`, `unavailable`, `outsiderSeesNothing`, `questionRows` 등)뿐이다.
- 보수적 선택: 중계/수용 직전 attention 기준선은 `openTopicAttention` 재읽기로 새로 잡고(재방문은 부재 단정에만, 양성 live 확인 뒤), 전역 S-01 확인은 해당 사안 `topic_id`로 한정했다. 비구성원 접근 비교(S-11/S-09/요약 replay)는 T1에서만 하고 T2는 다른 사안 불변과 X의 알림/항목 0만 재사용한다.
- 검증(실행한 것만): strict TypeScript(`tsc --noEmit --strict --noUnusedLocals`, spec+support) 오류 없음. 이미지 빌드 PG 1회·Turso 1회(Turso는 별도 `test-kit-runtime` 타깃이라 약 7분). PG: 새 spec `--project=existing --repeat-each=2` 4 passed(1.9분; T1 35.5/34.4 s, T2 21.1/21.7 s — 240 s 한도 대비 넉넉함, 병목 없음), `client-relay*.spec.ts`(8개, 새 spec 제외) + `epic-officialization.spec.ts` 25 passed(4.4분). Turso: 새 spec `--repeat-each=2` 4 passed(1.7분; T1 33.6/33.4 s, T2 17.4/18.9 s). 각 프로필 `down -v` 완료. `playwright test --list`: 127 tests in 49 files. 전체 suite(127 passed)는 Main gate이며 실행하지 않았다.
- 실제 결함: 발견되지 않음. Rust/제품/golden 변경 없음, cargo 미실행(repo 루트 `target/` 없음 확인).
- 리뷰 후속(2026-11-07): 단계 12에 O·R의 `acceptanceKey` 유지 단정과 M·C 목록 단정을 추가하고 단계 14 첫 줄에 X 확인을 추가했다(Review Triage Log). 재검증: strict TS 오류 없음; 이미지 재빌드(PG, 캐시) 후 새 spec `--repeat-each=2` PG 4 passed(T1 60/56.7 s, T2 34.9/35.2 s; 호스트 부하로 이전보다 느림, 240/360 s 한도 이내), Turso 결과는 아래 최종 보고 참조; 각 프로필 `down -v` 완료. 호스트 5432를 다른 프로젝트가 점유해 임시 override(`ports: !reset []`, 저장소 밖 `/tmp`)로 postgres 호스트 포트 매핑만 제거했고 저장소 파일은 바꾸지 않았다.

## Plan Change Log

- 2026-11-07: 엔트리 9가 커밋된 뒤 이름·문구·수신 규칙을 `crates/web/src/client_relay/*.rs`와 `e2e/support.ts`(6.10 정리 반영)에서 다시 확인했다. 계획의 `built-in-working-tree` 표기는 더 이상 유효하지 않으며 같은 이름(`relaySummary`, `relaySummaryRead`, `relayCounts`, `answerReason`, `reviewReason`, `statementChangedImpact`, `recheckAction`)을 그대로 import한다. 계획의 `client_relay.rs:132-190` 줄 번호는 분할된 `client_relay/{questions,statements,reviews,summary}.rs`로 옮겨졌을 뿐 내용은 같다.
- 2026-11-07: 실제 UI와 맞지 않아 단정을 바로잡은 곳(제품 결함 아님, 근거는 컴포넌트·기존 spec): (1) 한 사안 안의 O 페이지가 Official view로 전환되면 탐색 뷰의 주장 카드가 숨겨지므로 주장 카드 단정은 R(작성자) 페이지에서 한다. (2) `<option>` 문구(`Verified fact`) 단정은 규칙상 제거하고 `Uncertainty · Claim · Contributor: …` 양성 줄만 남겼다. (3) 대체된 진술 1의 주장 인용 체크박스 이름은 `… · wording v2 · superseded by statement 3`이다. (4) 질문 목록의 읽기 순서는 최신 우선이라 번호로 정렬해 비교한다(`questionRows`), 진술 답 목록은 시간순 `[1, 3]`이다. (5) 공식 3 뒤에도 요약·S-11·공식 읽기의 `latest_client_review`는 사라지지 않고 `{review:1, official_version:2, currency:{replaced:{current_official_version:3}}}`로 남는다(공식 3에 대한 수용은 없음): 계획의 S-11 DTO 기대와 같고, 요약 DTO의 `latest_client_review: null` 가정만 고쳤다. (6) `link(label, anchor)`의 `screen` 기본값이 `client_relay`라 `Open your claim` 링크는 `screen` 없는 리터럴로 비교한다.

## Review Triage Log

- 2026-11-07 [low][patch] 수용 attention의 부재 증명이 약함: 단계 12에서 진술 3 + 재논의 2 뒤에도 O·R 목록에 `acceptanceKey`가 남아 있음을 양성으로 단정했다(제품 동작 확인: 항목은 새 공식 버전 전까지 유지되며 더 일찍 지워지지 않음). 따라서 단계 13의 소멸 단정은 공식 3 officialize가 원인임을 뜻한다. → 처리.
- 2026-11-07 [low][patch] X의 SSE·전역 목록 확인이 마지막 두 중계 commit에서 빠짐: 단계 14 첫 줄에 `outsiderSeesNothing`을 추가. → 처리.
- 2026-11-07 [low][defer→do] 단계 12에서 M·C 목록 미검사: M에게 `… recorded what the client said later in answer to your question 1 as client statement 3; it supersedes client statement 1.` 항목(분류·impact·action·링크 포함)을 양성 단정하고, M·C에 `supersedeReason`·`statementChangedReason`·`acceptReason` 부재, C에 later-answer 항목 부재, 4개 목록 전체에 `absentFrom`/`idsAbsent`를 적용. → 처리.
- [low][defer] X의 빈 probe/전역 목록에 대한 별도 양성 대조 없음: 허용 구성원(O)의 `client_relay` 알림 도착을 fence로 삼는 기존 방식을 유지. 이유: X 전용 양성 신호는 X가 구독할 수 있는 사안이 없어 제품 동작 밖의 장치를 만들어야 함. 후속 필요 시 별도 항목.
- [low][defer] S-09 DOM/aria 스캔 미적용: S-09 읽기 DTO의 id 검사(단계 7·8)와 S-02/S-11 DOM·aria·title id 스캔은 있으나 S-09 화면 자체의 aria 스캔은 없음. 이유: S-09 본문 렌더는 기존 impact spec이 소유하고 DTO 검사가 같은 필드를 덮음.

## Design Notes

### setup과 helper 재사용

1. KF-3 setup 모양으로 `mkdtempSync`·context 정리를 구성한다. 무관한 사안 B를 **먼저**, 주 사안 A를 나중에 `seedTopicAccounts`로 만든다(마지막 seed의 처리 승인이 전역으로 이긴다). B는 O 소유·R/C 구성원·O만 관련, A는 O 소유·R/C 구성원·O/R 관련이다. A/B의 title/purpose/key는 unique marker를 포함한다.
2. `ownerId = accountId("tracer_owner")`; A와 B 각각 `run(["admin", "topic-member", "admit", "--topic", id, "--actor-id", ownerId, "--member-handle", "minseo"])`. X를 admit하지 않는다. M/X를 tracer fixture accounts에 추가하거나 demo fixture를 바꾸지 않는다. 모든 역할은 seed/admit 결과와 UI 관련 구성원 목록으로 확인한다.
3. O/R/C/M을 `signIn`하고 A의 S-02를 연다. R의 최초 `read_topic_workbench_reflected`도 필요하면 관측하되 `DecisionFixture.workbenchRequest`는 O의 실제 요청을 넣는다. `readyUnderstanding`, `decisionPanel` hydration/cursor를 기다린다. `fixture.pages=[O,R,C,M]` 순서라 `agreeOnWording`의 첫 두 page가 관련 구성원이고 나머지는 관찰자다.
4. M의 별도 tab에서 B의 `settledTopicText`(workbench scope)·`openClientRelay` read·`openTopicAttention` list baseline을 캡처한다. read time만 정규화하고 다시 A S-02→S-11 링크로 이동해 질문 tab으로 쓴다. C의 별도 tab도 A S-11을 연다. X는 로그인한 S-01에서 global attention read를 관측한 뒤 `probe`를 시작한다.
5. `support.ts`에서 `seedTopicAccounts/run/signIn/ready/readyUnderstanding/settledTopicText`, `form/commit/commitWorkbench/expectTopicVersionOf/topicLine/topicVersion`, `agreeOnWording/checkUnderstanding/stateDecision/openPreview/officialize/openOfficialView/officialContent`, `poseClientQuestion/recordClientRelay/recordClientNoResponse/recordClientAnswer/recordClientOpinion/correctClientStatement/recordLaterStatement/recordClientReview/openResultPreview/recordResultRelay`, `clientQuestion/clientStatement/interpretations/statementCitations/statementChoice`, `openClientRelay/clientRelayRead/reloadClientRelay/workbenchRead/impactRead/openImpactReview/impactChange`, `registerExecution/executionItem/executionRequest/executionsRead`, `openTopicAttention/attentionRead/attentionReasons/attentionItems/itemByKey`, `relaySummary/relaySummaryRead/relayCounts`, `probe/events/kinds/noLeaks/onlyIds/containsJsonString/utcDay/escape/live/cliLive`를 재사용한다. 이 spec에 별도 locator/wait/명령 helper 사본을 두지 않는다.
6. 의미 있는 모든 단계는 `test.step`으로 묶는다. 필드에 입력할 예시 본문은 fixture 데이터이지 새 UI label이 아니다. 답·정정 이유·수용 인용·공식 문구 중 적어도 하나씩 `\n`을 포함해 decoded-value 누출 검사가 실제로 필요하게 한다. M이 쓴 질문은 C가 기록하고, 수용도 C가 기록하므로 M의 자기 알림 억제와 일반 수신자를 혼동하지 않는다.

### T1 — 중계 전체 연결과 공식 버전별 수용

테스트 제목은 구현자가 이 여정에 맞게 하나 정한다. 고객 원문/전사 오류/이후 발언은 서로 다른 unique fixture 문자열로 하고, 날짜는 `utcDay(0)`을 사용한다(결과 중계는 공식화 날짜보다 빠를 수 없다).

1. M이 A의 S-02 요약 안 `a#client-relay-link`, 접근 이름 **`Client relay (S-11)`**, href `/topics/${topic}/client-relay`를 클릭해 S-11을 연다. `poseClientQuestion(Mtab, q1)`로 질문 1을 보관한다. Ctab에서 같은 질문·M handle·고정 질문 종류를 live로 확인한다. S-02 네 page의 요약은 `relayCounts(1,1,0,0)`; 공식/고객 검토가 아직 없으면 검토 줄도 없다.
2. Ctab에서 `recordClientRelay(…,1,{channel:"email",date:today})`. 전달 기록 1·C handle·Email/date를 확인하고 질문은 `data-question-status="relayed"`, `Unconfirmed by client`와 `stageRelayed`를 유지한다. 읽기 반영 뒤 질문/전달만으로 relay attention이 없음을 O/R/C/M에서 확인한다.
3. S-02 기본 page들로 `flow=agreeOnWording(fixture,"Agree",{wording: multilineWording})`; `a=flow.topicVersion`. O/R 전원 동의와 M/C의 비관련 안내를 확인한다. R이 `openPreview`→`officialize`해 공식 1을 만들고 `statusLine(1,a)`, `reviewNotRelayed(1)`을 확인한다. R이 `registerExecution`으로 자신에게 배정된 비가역 E1을 UI 등록한다. O/M의 E1 표시를 기다리고, 공식/요약 고객 검토는 여전히 수용 아님을 확인한다.
4. O/R/C/M의 live attention·요약·실행 읽기 대기 및 O/X probe를 먼저 등록한다. Ctab이 질문 1의 답 진술 1을 `recordClientAnswer`로 기록하면서 **`Decision wording v1: “${flow.wording.replace(/\s+/g," ")}”`** 체크박스를 표시한다. receipt `context_topic_version=t=a+1`; Ctab의 고정 answer label·출처·기록자와 Mtab의 실제 반영 뒤 질문의 unconfirmed 표시가 사라짐을 확인한다. S-02에서 재논의 `openHeading(1,1)`, 원인 `opened(t,contextCause(1,C,t))`, 공식 `Official version 1 (under reconsideration)`, E1 `haltedState`/`haltedOpen(t,1,1)` 및 progress/completion 폼 부재를 확인한다. 양성 E1/재논의 상태를 기다린 뒤에만 폼 부재를 단정한다.
5. 엔트리 9 **built-in-working-tree** 수신 seam: O/R에만 `contextCause(1,C,t)` 항목, M에게만 `answerReason(C,1,1)` 항목, C에는 둘 다 없음. M은 비관련이어도 질문 답 항목은 받지만 맥락 변경 항목은 받지 않는다. 항목의 고정 impact/action은 `statementChangedImpact(t)`/`recheckAction(t)` 및 `answerImpact`/`readAnswer`; 링크는 `Open the client statement (S-11)`, `Review the impact (S-09)`, `Open the client's answer (S-11)`다. M의 답 링크를 실제 클릭해 `#client-statement-1` hash/viewport에 도달한다. X의 global list/probe에는 A 항목/알림이 없다(허용 구성원 양성 fence 뒤).
6. Ctab이 표시 없는 의견 진술 2를 `recordClientOpinion`으로 기록한다. R의 S-02 `workbenchRead`로 후보 1·2 도착을 먼저 기다리고 `form(R,"Record claim")`: `Claim body`, combobox `Contribution form`=`Claim`, `Verification state`=`Uncertainty`, `statementChoice(1,"answer",1,today,C)` 체크 → `commitWorkbench`. P id와 `interprets:[{statement:1,version:1}]`을 저장한다. Ctab/Mtab에서 답·의견·팀 해석이 서로 다른 `data-record-kind`와 label·원문·출처로 보이고 P의 `Uncertainty · Written by tracer_observer · claim v1`, `Open the claim (S-02)` 링크를 확인한다. 의견 2에는 `No team interpretation recorded`가 남는다. 고객 진술 인용을 Verified fact로 기대하지 않는다(거절 경계는 기존 interpretation spec 소유).
7. Mtab에서 진술 1의 `Review the impact (S-09)` 링크를 `openImpactReview`의 navigate로 클릭한다. 행 `#impact-change-v${t}`의 kind `client_statement_recorded`, `contextRowCause(1,1)`, client quote/source/recorder, 결정 표적, `This change opened reconsideration 1.`과 E1 정지를 확인한다. `Open the client statement (S-11)`로 돌아온다. S-09 대상은 표시한 결정이며 해석 P를 자동으로 결정 전제로 둔 것으로 가정하지 않는다.
8. Ctab이 `correctClientStatement(…,1,{…correctedWords,reason})`로 전사 오류만 정정한다. receipt 문안 v2·`tc=t+1`; Mtab의 `#client-statement-1-corrected`, 이전 문안 blockquote·이유·정정자, `This interpretation cites wording v1; the statement is now at wording v2.`를 확인한다. R 기본 page `#claim-${P}-client-statement-changed`=`statementChanged`; **R에게만** `statementChangedReason`+`Open your claim`/S-09 링크가 생긴다. O/M/C에는 그 주장 항목이 없으며, O/R의 맥락 항목은 최신 정정 원인으로 바뀐다(C는 행위자라 없음). S-09 정정 행은 `correctionRow(1,1,2)`, 이전/현재 원문, P의 `interprets_client_statement`/`review_needed`; 재논의는 새 2가 아니라 기존 1에 추가된다. 이음새는 기존 correction spec의 열린 재논의 합류 확장이지 새 동작 추측이 아니다.
9. R이 P의 `Review claim`에서 현재 문안 v2 인용(기존 choice 뒤 **` · wording v2`**)과 `Uncertainty`, `Review result`를 제출한다. receipt 인용 v2와 Ctab의 P 갱신, R 재검토 표시/항목 해소를 확인하고 진술 원문/정정 이력은 그대로인지 읽기로 확인한다. O/R은 최신 사안 버전·S-07/S-08 반영을 맞춘 뒤 `flow.question`에 `checkUnderstanding`하고 각각 `stateDecision(...,"Agree","RelatedMembers"/"Holder",…)`한다. 현재 핵심 질문이 하나보다 많으면 현재 질문 전부에 답한다(과거 한 질문만 답해 정렬을 위조하지 않는다). 전원 동의 후 O preview→공식 2; 재논의 1 닫힘을 `closedByOfficial(1,2)`/기존 기록 helper로 확인한다. E1은 공동 판단을 하지 않았으므로 **공식화만으로 재개되지 않는다**.
10. Ctab이 `openResultPreview`를 열어 `Relay preview: official version 2`, 정확한 공식 wording/conditions/uncertainty, `resultBoundary`/`resultExcluded`를 확인한다. O/R/M/C handle·입장/정렬 이유·개인 답·실행 내용은 이 region에 없어야 한다. 양성 공식 문구 확인 뒤 부재를 검사한다. `recordResultRelay`로 결과 중계 1(공식2)을 기록한다. `#client-result-relay-1-kind`는 `Official result relayed to the client (recorded by the team)`, `#client-result-relay-1-response`는 **`No client response recorded`**, `data-record-kind="no_client_response"`; S-11·요약·공식 뷰는 `reviewRelayed(2,today,1)`이다.
11. Ctab이 명시 수용 발언을 `recordClientReview(…,1,{outcome:"accepted",quote:multilineAcceptance,speaker,channel:"meeting",date:today})`로 기록한다(자료 인용은 선택이므로 이 suite에서는 생략). receipt `{review:1,result_relay:1,official_version:2}`. Mtab의 응답1 kind/outcome·quote/source/recorder·`outcomeLabel("accepted",2)`·`reviewBinding("current",2)`·`reviewBoundary(2)`를 확인한다. S-11 `reviewStatus`, S-02 `#official-client-review`, 요약 `#client-relay-summary-review`는 `reviewLine("accepted",2,1,1,today)`이고 각각 팀 consensus/official heading과 다른 요소다. 사안/공식 내용/E1은 그대로다. O/R에게만 `reviewReason("accepted",C,1,1,2)`와 `acceptanceImpact(2)`/`readResponse`, `client-review-1` 링크가 있고 M/C/X에게는 없다. O의 attention 응답 링크도 실제 열어 응답 hash/viewport를 확인한 뒤 S-02로 돌아온다.
12. 수용의 버전 경계를 실제 재공식화로 시험한다. Ctab이 진술1의 `Record what the client said later`를 통해 새 답 진술 **3**을 `recordLaterStatement`로 기록한다(의견은 2, 정정은 번호를 소비하지 않음). 1은 v2 상태로 보존되고 3이 supersede한다. receipt의 새 맥락 버전을 읽어 이전 +1, 재논의2가 공식2에 열림을 확인한다. P가 인용한 1은 다시 재검토 대상이 되며 R의 주장 항목을 다시 확인한다. R이 P 검토 폼에서 1 인용을 해제하고 `statementChoice(3,"answer",1,today,C)`를 선택해 새 주장 검토를 기록한다. O/R은 현재 질문 전부 재확인·재동의 후 공식3을 만든다. 이는 새 기능이 아니라 이미 구현된 대체→인용 재검토→재공식화의 연결이다.
13. 공식3은 current, 응답1은 여전히 **공식2 수용**이다. 세 고객 검토 줄은 정확히 `reviewNotRelayedSince(3,2,today,1) + " " + pastReview("accepted",2,1,today,3)`; `data-client-review="not_relayed"`, `data-past-client-review="accepted"`. 응답 binding=`reviewBinding("replaced",2,3)`; DTO currency=`{replaced:{current_official_version:3}}`, response official_version=2. `Client accepted official version 3`가 생기지 않고 공식2의 수용 attention도 사라짐을, 공식3 양성 fence와 적용 attention read 뒤 확인한다. 이때도 공동 판단 없는 E1은 halted다. 마지막 summary=`relayCounts(1,0,0,2)`(현재 답3+의견2, 대체된 답1은 제외)이다.
14. 아래 privacy 절을 최종 화면들에서 적용한다. Mtab을 B로 이동해 정규화된 S-02 text·S-11 read·B topic의 attention key/reason 집합이 baseline과 같음을 확인한다. B의 S-09 `changes=[]`도 확인한다. B의 processing approval 변화 등 이 suite가 만들지 않은 전역 상태를 본문 비교에 끼워 넣지 않는다.

### T2 — 침묵·무응답·팀 합의는 수용도 독촉도 아님

1. 새 fixture A/B를 만든다. O/R/C/M의 새 `openTopicAttention`을 baseline으로 잡는다. Mtab이 질문1·2를 보관하고 Ctab이 질문1을 `utcDay(-400)`에 email 전달한 사실을 기록한다. Mtab이 명시 이유(줄바꿈 포함)와 오늘 날짜로 `recordClientNoResponse`한다. 각 동작 전에 네 S-02 attention read를 시작하고 같은 동작의 summary/질문 상태 양성 반영 뒤 key 집합이 baseline과 같은지 비교한다. X도 실제 허용 구성원의 client_relay SSE fence 뒤 A 알림/항목 0을 확인한다.
2. S-11 질문1은 `data-question-status="no_response_recorded"`, 고정 `noResponseKind`와 `stageNoResponse`; 질문2는 `no_answer_recorded`·`stageKept`; 둘 다 `clientUnconfirmed`. 요약은 `relayCounts(2,2,1,0)`. 400일 된 전달이 자동 answer/수용이 되지 않았고 기록된 no-response는 명시 UI 동작 하나뿐임을 확인한다. `page.clock`이나 실제 400일 대기를 쓰지 않는다(시계 이동 불변식은 application 테스트가 이미 소유).
3. 기본 S-02 네 page로 `agreeOnWording` 전원 동의 후 R preview→공식1을 만든다. 별도 S-11 tab의 질문·전달·무응답 이력은 변하지 않고, `reviewNotRelayed(1)`·`data-client-review="not_relayed"`; DTO에 `latest_client_review`가 없다. 읽기 정렬만으로 고객 수용이 생기지 않는다. 고객 응답 없음은 상태/DTO로 단정하며 폼의 `Accepted` option이나 경계 문구 때문에 전체 페이지 substring 검사를 하지 않는다.
4. Ctab이 공식1 결과 미리보기/중계1을 기록해도 `reviewRelayed(1,today,1)`와 `No client response recorded`뿐이다. S-11·요약·공식 뷰의 검토 줄을 각각 id로 찾고 `accepted` outcome/`data-past-client-review`/`latest_client_review`가 없음을 확인한다. 중계 직전 새 attention baseline과 직후를 비교해 새 relay 항목이 누구에게도 없음을 증명한다. 전역 S-01 attention 읽기도 O/R/C/M에서 A 항목을 topic_id로 한정해 확인한다(다른 테스트 사안 항목을 0이라고 단정하지 않는다).
5. `openClientRelay`로 다른 구성원의 read를 비교해 read time 외 동일함과 원문 multiline 이유 양성 대조를 확인한다. B의 요약/중계/attention 무변화와 비구성원 접근은 T1과 같은 관측 방법을 재사용하되 이미 T1이 증명한 command refusal/멤버 제거/응답 복구를 추가하지 않는다. T2를 끝낼 때도 질문2는 전달 안 됨, 질문1은 무응답 기록, 고객 답0·수용0이다.

### 고정 문구·DOM 출처

아래는 번역용 제안이 아니라 실제 컴포넌트/기존 spec에서 복사한 값이다. 공통 상수는 `support.ts`에서 import한다. whitespace가 있는 label은 기존 result-review spec처럼 명시적으로 정규화하고 새로운 문장을 발명하지 않는다.

| 표면 | 정확한 값 / id | 근거 |
|---|---|---|
| 질문 | `Team question (written by the team)`, `li#client-question-1`, `#client-question-1-kind`, `#client-question-1-unconfirmed` | `client_relay.rs` TEAM_QUESTION/QuestionItem; `client-relay.spec.ts` |
| 답·의견 | `Client answer (client statement, verbatim)` / `Client opinion (client statement, verbatim)`; `#client-statement-N-kind`, `blockquote#client-statement-N-quote`; kind `client_answer` / `client_opinion` | `client_relay.rs:662-681`; interpretation spec 139–160 |
| 출처 | `Said by ${speaker} · Email · said on ${today} UTC`(의견/수용은 `Meeting`); `Recorded by tracer_consultant at Topic v${v} · … UTC` | context/interpretation/acceptance specs; 실제 UTC 시간만 정규식 |
| 해석 | `teamInterpretation`=`Team interpretation (written by the team, not a client statement)`, `noInterpretation`; kind `team_interpretation`; `#client-statement-1-interpretation-1-{label,text,by,claim}` | support 1337–1359; interpretation spec 76–88 |
| 정정 | `Corrected record: wording v2 is current. Earlier wording is kept below.`; `#client-statement-1-correction-2-{reason,previous-quote,previous-source,impact}` | correction spec 214–237 |
| 주장 재검토 | `statementChanged`, `statementChangedReason`, `#claim-${P}-client-statement-changed` | support 1417–1423; correction spec 327–338 |
| 무응답 | `clientUnconfirmed`=`Unconfirmed by client`; `noResponseKind`=`No response recorded (not an answer, agreement or acceptance)` | support 1495–1514; record spec |
| 재논의·실행 | `openHeading`, `opened`, `haltedState`, `haltedOpen`, `closedByOfficial`; `#execution-1-state`, `#decision-reconsideration-heading` | support 1185–1194; context/KF-3 specs |
| 결과 미리보기 | `#client-result-preview-{wording,conditions,uncertainty,boundary,excluded}`, `Result relay preview`, `Relay preview: official version N` | result-review spec 125–139; support 1574–1620 |
| 응답·버전 경계 | `#client-review-1-{outcome,quote,source,recorder,binding,boundary}`, `#client-result-review-status`, `#official-client-review`; `reviewLine`, `pastReview`, `reviewBinding`, `outcomeLabel` | acceptance spec 165–189,251–264; support 1664–1699 |
| 요약·attention | `#client-relay-summary-counts`, `#client-relay-summary-review`, `relayCounts`, `answerReason`, `reviewReason`, `itemByKey` | 엔트리9 **built-in-working-tree**, attention spec 48–242; 실제 컴포넌트 132–190 |

### 프라이버시와 실패할 수 있는 음성 단정

- 허용 구성원에게 실제 보이는 질문·고객 원문·수용 발언·공식 multiline 문구가 먼저 양성 대조다. `containsJsonString(authorizedRelay.value, multilineText) === true`를 단정한 **같은 값**을 `containsJsonString(events/attention/summary, multilineText) === false`로 검사한다. `JSON.stringify(...).not.toContain(rawMultiline)`는 escaping 때문에 실패를 놓치므로 쓰지 않는다. attention/summary에는 질문·답·의견·정정 이유·수용 발언·공식 본문을 싣지 않는다.
- SSE는 허용 구성원의 실제 A `client_relay` 도착을 기다리고 `notificationKeys`만 가지며 내용이 없음을 확인한다. 표시 답 commit은 `topic/agreement/execution`도 양성으로 확인한다. X는 같은 commit이 허용 page에 반영된 뒤 A topic_id 알림0, global list의 A 항목0이다. 다른 사람 계정에서 probe를 시작했다는 사실만으로 전달 성공을 가정하지 않는다. 페이지 이동은 probe를 지우므로 X/O의 probe 결과를 이동 전에 검사하고, 새 이동 뒤에는 probe를 다시 시작한다.
- X의 S-11과 S-09 각각에서 실제 A id/무작위 id를 UI로 방문하고 실제 read endpoint 응답의 status+body가 같으며 `Topic unavailable`만 보이는지 비교한다. `openClientRelay/openImpactReview`는 성공 read helper이므로 unavailable에 호출하지 말고 기존 `client-relay.spec.ts:437-445`/KF-3 532–542의 inline 관측을 사용한다. 존재하지 않는 상태에서 새 성공 helper를 억지로 추가하지 않는다. summary 읽기는 O/M의 실제 성공 요청을 관측해 X에서 `replay`로 A/없는 id를 비교할 수 있다(읽기만). `not found` 응답·해당 summary 미렌더를 확인하고 A title/본문/회원 식별자는 없다.
- S-11과 S-09/공식/요약/attention DTO 및 HTML·aria snapshot·title에서 구성원 UUID가 없음을 검사한다. O/R/C의 실제 account id를 `accountId`로 얻어 명시적 부재도 확인하고 fixture unique marker를 걷은 뒤 일반 UUID 검사를 한다. 일반 검사는 M/X를 포함한 모든 구성원·계정 id를 금지하므로 demo 계정 조회 명령을 새로 가정할 필요가 없다. topic와 공개 claim P·실행 id 등 화면에 합법적으로 쓰이는 **구체적인 객체 id만** allowlist한다. account/event/statement/content UUID를 무턱대고 허용하지 않는다. `onlyIds`의 입력은 문자열, multiline 내용 누출 검사는 `containsJsonString`의 decoded 값이다.
- R의 `Holder` 결정 이유·O/R의 개인 이해 답/확인 이유는 해당 작성자에게 보이는 양성 대조 뒤 C/M/X의 `noLeaks`(HTML/aria/title), relay preview, DTO, SSE에서 없다. O의 `RelatedMembers` 이유는 R에게는 허용될 수 있으므로 모든 구성원에게 비공개라고 가정하지 않는다. 자신이 폼에 입력한 text를 그 page의 leak 검사에서 찾지 않는다. 필요한 검사는 비작성자 page 또는 입력이 실제 cleared된 뒤에 한다.
- 부재는 캡처 배열 한 번이 아니라 적용 read와 live locator로 확인한다. 특히 R 주장 항목/공식2 수용 항목이 사라지는 단계는 해당 항목의 양성 존재·item_key를 먼저 저장한 뒤 action→read→DOM `toHaveCount(0,live)` 순서다. 외부인0·비관련0·침묵0도 허용 수신자의 실제 반영/요약 변화가 fence다.

## Verification

계획 작성자는 cargo/docker/playwright를 실행하지 않는다. 아래는 구현/검증 담당에게 주는 명령이며 실행했다고 주장하지 않는다. `local://impl-rules.md`의 build-target·동시 cargo 금지·응답 유실/시간 교훈은 구현 시에도 적용한다. e2e 전용 compose project를 두고 PG와 Turso를 **순차** 실행한다. RustFS를 사용하는 기존 프로필·환경을 그대로 쓰며 `.env`를 바꾸지 않는다. `run --no-build`는 사용하지 않는다.

**Commands:**

```bash
# 이미지 빌드와 준비는 검증 담당이 한 번 수행한다.
docker compose --project-name ideapot-kf1-pg --profile e2e build playwright app-e2e seed
docker compose --project-name ideapot-kf1-pg --profile e2e up -d app-e2e seed
# 아래 run은 준비된 의존성에 대해서만 --no-deps를 쓴다.
docker compose --project-name ideapot-kf1-pg --profile e2e run --rm --no-deps playwright sh -ec 'npm ci --no-audit --no-fund && npx playwright test --list && npx playwright test epic-client-relay.spec.ts --project=existing --repeat-each=2 && npx playwright test "(^|/)client-relay[^/]*\.spec\.ts$" "(^|/)epic-officialization\.spec\.ts$" --project=existing'
docker compose --project-name ideapot-kf1-pg --profile e2e down -v

docker compose --project-name ideapot-kf1-turso --profile turso-e2e build playwright-turso app-e2e-turso
docker compose --project-name ideapot-kf1-turso --profile turso-e2e up -d app-e2e-turso
docker compose --project-name ideapot-kf1-turso --profile turso-e2e run --rm --no-deps playwright-turso sh -ec 'npm ci --no-audit --no-fund && npx playwright test --list && npx playwright test epic-client-relay.spec.ts --project=existing --repeat-each=2 && npx playwright test "(^|/)client-relay[^/]*\.spec\.ts$" "(^|/)epic-officialization\.spec\.ts$" --project=existing'
docker compose --project-name ideapot-kf1-turso --profile turso-e2e down -v
```

- 기대: 목록 127개/49 files, 새 spec 반복 각각 4 passed, relay sibling 23개 테스트와 KF-3 2개가 보존된다(총 25개 회귀; 새 `epic-client-relay`가 sibling 정규식에 포함되지 않도록 필터를 고정한다). helper를 실제 옮겼으면 해당 원 spec도 이 회귀 목록에 명시적으로 추가한다.
- 위 셸 override는 compose 기본 readiness 명령을 대체한다. 검증 담당은 앱/seed 완료·HTTP readiness를 기존 compose 기본 명령과 같은 방법으로 확인한 뒤 `--no-deps` targeted run을 시작한다. 준비 실패를 테스트 timeout으로 숨기지 않는다.
- Main 전체 gate: 준비된 각 stack에서 `docker compose --project-name <해당 project> --profile <해당 profile> run --rm <playwright 서비스>` 기본 명령을 실행해 **127 passed**(`existing`126 + `sharing-defaults`1)를 확인한다. `existing` 실패로 정책 project가 skipped면 127 passed로 보고하지 않는다. 실제 실행 범위만 최종 보고한다.
- README에 위 targeted 사용법·배역·S-10 제외·49/48/127 수를 설명한다. 테스트명/파일/project의 기존 목록 보존과 제품/golden 변경 여부는 실제 diff/목록 증거로 검증 담당이 확인한다. 순수 e2e 추가라 host cargo는 기본 gate가 아니며, 실제 Rust 결함 수정이 생긴 경우에만 그 계층 회귀·fmt/clippy 등 필요한 gate를 cargo 소유자와 조정한다.

## Auto Run Result

- 결과: built. 2026-11-08.
- 게이트: fmt, e2e_turso 127 passed(스택당 127 테스트, 49 spec 파일). Rust 코드 변경이 없어 workspace/clippy/conformance 단계는 6.10 전체 게이트(2166 passed, 전부 통과)를 그대로 유효로 보고 다시 돌리지 않았다.
- e2e_pg 첫 stage 실행에서 `existing` 126건이 전부 통과했고 의존 프로젝트 `sharing-defaults`만 hydration 대기 타임아웃으로 실패했다(호스트 부하). 같은 PG stack에서 `sharing-defaults`를 `--repeat-each=3`로 돌려 existing 126 + sharing-defaults 3 = 129건이 전부 통과했다.
- 리뷰: sonnet 5.5 `reviewer` 1회, low 5건 중 3건(수용 attention 지속 증명, 외부인 마지막 단계 SSE·목록 확인, 3·4번째 구성원 attention 범위)을 패치했고 2건(외부인 프로브 양성 대조, S-09 DOM 스캔)은 이유와 함께 보류했다.
- 제품 결함 발견 없음.
