---
title: 'Refactor sweep(에픽 6 정리)'
type: 'refactor'
ticket: '10'
created: '2026-11-06'
status: 'built'
baseline_revision: 'c26e55d216da64f964108d9e19e84f7cfd1bf0ba'
route: 'full'
route_source: 'pinned'
risk: 'medium'
review: 'quick'
review_source: 'pinned'
lenses_ran: []
review_loop_iteration: 0
followup_review_recommended: false
context:
  - '{project-root}/AGENTS.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-client-relay/tickets.toml'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/deferred-work.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-officialization-and-impact/story-refactor-sweep-plan.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-facilitation-depth/story-refactor-sweep-plan.md'
warnings: ['oversized']
deferred: []
---

<intent-contract>

## Intent

**Problem:** 엔트리 10은 6.1–6.9에서 실제로 남은 정리만 처리한다(`tickets.toml:125-134`). 현재 작업 트리에는 application 중계 서비스 3531줄, web 중계 모듈 9895줄, domain 중계 모듈 2288줄과 반복된 명령 장치·원문 제어문자 검사·테스트 helper가 있다. 6.1 기본값 18은 웹 부품 통합을 이 엔트리 후보로 미뤘고, 전체 suite에서만 나타나는 workbench 응답 유실 문제는 별도 원인 조사가 필요하다.

**Approach:** 아래 9개 항목으로 한정한다. 1–7은 동작 보존 이동·중복 제거, 8은 이미 보고된 flake의 원인 조사와 기존 복구 계약 복원 여부 판정, 9는 해결·보류 근거 기록이다. 공유 trim-first 검증의 거부 범위 확대와 인용 phantom guard는 refactor가 아니므로 이번에 고치지 않는다.

## Boundaries & Constraints

**Always:**

- **시작 기준은 커밋된 6.9 이후다.** 이 계획의 행 번호·크기는 작성 시점의 6.9 작업 트리 조사값이지 확정 baseline이 아니다. 구현 전에 6.9의 최종 Implementation Notes·Plan Change Log·Review Triage Log와 `deferred-work.md`를 다시 읽고, 아래 이름·호출부·중복·크기 검색을 재실행한다. `baseline_revision`에 그 시작 커밋을 기록한 뒤 코드에 손댄다. 이미 해결된 후보는 증거와 함께 중복 작업하지 않는다. 새 기능·새 결함을 임의로 추가하지 않는다.
- 1–7은 입력 수용/거부·오류 우선순위/문구·HTTP/server-fn 경로·직렬화 wire/DTO·DOM 트리/속성/id/문구·focus·SSE·canonical/ledger·digest 바이트/순서·receipt·expected stream/순서·guard 수명·snapshot/본문 읽기 수가 같다. 새 allocation·clone·동적 dispatch·추가 snapshot을 만들지 않는다.
- 안정된 component의 controller·unknown retained request·최초 편집의 diff/version baseline 소유권을 유지한다. live/Reload는 unknown 요청을 지우지 않고, 확정 Conflict 뒤 명시적 Reload만 명령 정체성을 갱신한다. 이동한 컴포넌트도 기존 mount 위치·key·hook 호출 순서를 유지한다.
- golden `.hex`는 추가·변경·재생성 모두 0건이다. Rust 테스트 등록 수와 workspace 최종 실행 총수, e2e 파일·이름·project·등록 수는 baseline과 같다. 옮긴 테스트는 입력·단정·panic·timeout·ignored 속성을 그대로 보존한다. 테스트 경로가 이동하면 경로 대응표로 이름 multiset을 비교한다. 삭제로 수를 맞추지 않는다.
- **테스트 수는 crate 하나씩 before/after 측정**한다. 같은 feature를 사용하고 passed/ignored/doc test와 이름 목록을 별도로 보존한다. package별 합과 workspace feature 통합 합을 혼동하지 않으며 workspace 총수는 커밋된 6.9 gate와 최종 orchestrator gate를 대조한다. 6.2의 1754나 6.9 계획의 예상 수를 새 실측값처럼 쓰지 않는다.
- 8의 영구 수정은 기존 응답 유실 복구 계약을 복원하는 최소 변경만 허용한다. 기존 테스트 안의 재현·단정 보강은 가능하나 테스트 수·문구·DOM 규약은 그대로다. 동작 보존 정리와 결함 수정의 diff/증거를 구분한다.
- 최종 full gate 전체가 필요하다. 구현자는 `local://impl-rules.md`의 단독 cargo·외부 target/sccache·대상 검증 규칙을 따르고 repo-wide gate/전체 compose suite는 orchestrator가 실행한다. stage/commit은 하지 않는다.

**Never:**

- whole-workspace `cargo test --workspace -- --list` 또는 workspace 전체를 묶은 `--list`를 실행하지 않는다(5.11/6.2에서 빌드 중단 전례). 대상 crate 측정도 한 번에 하나다. 중단된 명령을 승인 없이 자동 반복하지 않는다.
- 새 `#[allow(...)]`, `serde_json::Value`, 호환 shim/옛 구현의 이중 경로, migration·port/guard 종류·의존성 추가, persisted event/DTO shape 변경, 광범위 오류 타입·retry 재설계.
- `one_line`/`text_block`/`command::check`를 원문 우선으로 전환하여 기존 execution·scope objection 등의 거부 범위를 넓히지 않는다. 진술 phantom race를 topic-wide guard로 덮지 않는다.
- e2e timeout 상향·임의 sleep·retry 횟수 증가·실패 단정 삭제·skip/프로젝트 직렬화로 flake를 숨기지 않는다. `.env*`·다른 작업자의 파일·retired build 경로는 건드리지 않는다.

## I/O & Edge-Case Matrix

| Scenario | Input / State | Expected Output / Behavior | Error Handling |
|---|---|---|---|
| 원문 검사 공용화 | 앞/뒤 TAB·CR·VT·FF·NEL, 진술자의 LF, 여러 줄 원문의 LF | relay는 지금과 같은 필드 오류/허용 결과, trim/길이 순서 그대로 | application은 guard·snapshot·replay·commit·id·clock 0, web은 요청 0 |
| 기존 trim-first 명령 | 앞/뒤 제어문자가 trim으로 사라지던 기존 입력 | 이번에는 기존 동작 그대로 | 거부 범위 확대는 deferred |
| digest 이동 | 미표시 v1·표시 v2, mark 순서, review 조건·근거·대체/정정 | 동일 SHA-256 입력·receipt·commit batch | 기존 Conflict/replay 순서 그대로 |
| controller 공유 | unknown → live → Reload → recover; Conflict → Reload | 정확히 보존한 요청 재전송; Conflict에서만 새 identity | 명령별 기존 실패 문구 |
| UI/테스트 이동 | 질문·진술·결과 중계·검토·요약 | DOM·접근 이름·focus·key·읽기 수 동일 | 기존 unavailable/refresh 보존 규칙 |
| workbench 응답 유실 조사 | click 뒤 SSE/read 반영과 fetch abort 순서가 교차 | 기존 draft·command id·unknown alert 보존, 동일 본문 재전송·이벤트 1회 | 재현된 원인만 최소 수정; 미확정은 근거와 함께 열린 상태로 기록 |

</intent-contract>

## Code Map

- `crates/application/src/services/client_relay.rs:114-558,837-1065,1188-1560,1562-2896,2898-3531` — 상수/요청·receipt, digest, fold/참조 기반 context index, 명령, 읽기/hydration.
- `crates/domain/src/client_relay.rs:94-658,661-1000,1002-1346,1348-1538,1540-2288` — stream·이벤트/canonical, 상태, 요청/오류, evolve, decide/인용.
- `crates/web/src/client_relay.rs:77-194,196-675,1283-1589,1674-1804,1811-4021,4023-9895` — 요약, server-fn 경계, 검증, 명령 장치, S-11 UI, 세 테스트 모듈.
- `crates/web/src/{command,scope_objection,execution,reconsideration,workbench}.rs` — 공용 Retry와 통합 후보/서로 다른 변형, workbench flake 조사 경계.
- `crates/wire/src/client_relay.rs:35-836`, `crates/wire/src/lib.rs:707-731` — DTO 모음과 browser/application 순수 문자열 함수 공유 선례.
- `crates/application/src/testkit/conformance/persistence.rs:23-42`, 같은 디렉터리 `persistence/client_relay*.rs` 8개 — 이미 스토리별 분할된 공용 conformance, 합계 9566줄.
- `e2e/support.ts:1196-1750`, `e2e/client-relay*.spec.ts`, `e2e/topic-workbench.spec.ts:355-402` — 공용 helper와 남은 복사본, 응답 유실 두 구간.

## Tasks & Acceptance

**Execution:** baseline 재검색/측정 → 1–7 이동·중복 제거 → 8 조사/판정 → 9 기록 → 안정 상태에서 검증. 파일 경로는 새 하위 파일의 제안이며 기존 공개 진입점은 유지한다. 공개 facade의 `pub use`는 한 구현을 노출하는 정식 경로이지 옛 구현을 남기는 alias가 아니다. 하위 모듈은 비공개로 두고 필요한 항목만 최소 가시성을 연다.

- [ ] **1. application 서비스 관심사 분할 — 위험 medium.** `services/client_relay.rs`의 상수·공개 요청/receipt와 공용 commit/receipt 조율을 루트에 두고, `client_relay/digest.rs`(현재 `:837-1065`), `context.rs`(`ContextRecords :1204-1543`, `ContextReaction`/`context_reaction`/`caused_reaction`/`with_citing_claims :1874-2021`), `read.rs`(`ClientRelayService :2898` 이후 hydration), `commands/{questions,statements,reviews}.rs`로 함수 본문을 이동한다. 질문/전달/무응답, 답/의견/정정/대체, 결과중계/고객검토의 명령 경계를 쓴다. `fold_client_relay :1188` 및 `context_targets_wire :1545`, `channel_wire`·`outcome_wire`·`official_client_review`의 기존 호출 경로는 루트 단일 facade로 유지한다. **근거:** 6.3 Notes `:341-344`·Change Log `:376`, 6.5 Change Log `:440`은 같은 snapshot의 참조 기반 index·반응 공유를 이미 선택했다. **수락:** 기존 application relay·summary·attention 테스트, batch/port 호출 순서, memory/PG/Turso transcript가 동일하고 새 Fold/clone/snapshot이 없다. guard binding은 `_`가 아니라 기존 이름을 유지한다.

- [ ] **2. domain 순수 규칙 분할 — 위험 medium.** `domain/client_relay.rs`를 기존 공개 API의 facade로 유지하고 `client_relay/{events,state,decide}.rs`로 이벤트/canonical, 상태/evolve, 요청·판정/인용을 각각 옮긴다. `state.rs`의 `next_*`·`statement_mut` 등 형제 모듈 사용에 필요한 private helper만 `pub(super)`로 열고 외부 API로 만들지 않는다. 오류/공용 facts의 귀속은 참조 방향에 맞추되 정의를 복제하지 않는다. **근거:** 현재 이벤트/canonical `:100-658`, 상태 `:661-1000`·evolve `:1359-1538`, 판정 `:1545-2288`은 독립 경계이며 6.5·6.6·6.7·6.8 Notes가 append-only/현재성/날짜 판정의 보존 조건을 기록한다. **수락:** domain 기존 테스트·모든 기존 golden 바이트·out-of-order/권한/날짜/정정·대체/검토 오류 우선순위 그대로. 판정 함수를 일반 명령 framework로 재작성하지 않는다.

- [ ] **3. web 생산 코드/테스트 분할 — 위험 medium.** `web/client_relay.rs`의 route 진입점과 **모든 `#[server]` 함수·생성 경계(`:196-675`)는 그대로 둔다**(이동에 따른 endpoint 식별자 변경 방지). `client_relay/{summary,questions,statements,reviews,validation}.rs`로 UI·순수 검증을 관심사별 이동한다. 세 기존 inline 테스트 모듈(`tests :4024-8650`, `review_tests :8653-9744`, `summary_tests :9747-9895`)은 각각 동명 파일로 먼저 통째로 이동하여 테스트 등록 경로를 유지한다. **근거:** 생산부 약 4022줄보다 테스트부 약 5873줄이 더 크며 6.4 Review `:377`, 6.6 Review `:425`, 6.8 Review `:481-482`가 각각 diff baseline·첫 편집·닫힌 폼 음성 회귀를 이미 보완했다. **수락:** SSR/hook/실제 폼 이벤트 테스트 본문·단정 그대로, stable `ClientRelayRecords`/`QuestionItem`/`StatementItem`/`ResultRelayItem` 소유권과 preview 무효화 유지. `client_review_status`·href·공식 뷰 호출 경로는 그대로다.

- [ ] **4. 동일한 웹 명령 장치만 `crate::command`로 — 위험 medium.** `client_relay.rs:1719-1764`와 `scope_objection.rs:371-416`의 같은 `Controller<T>`·`use_controller`·report/sending/recover를 하나로 옮긴다. settle은 결과 타입과 conflict 문구를 받는 단순 generic method로 공용화하고(`client_relay :1786-1801`, `scope_objection :438-456`), `RelayCommand::Result/CONFLICT` 및 scope의 기존 문구 선택은 각 호출부에 남긴다. `Recovery`(`client_relay :3982-3995`, scope `:741-755`)는 unknown 문구만 명시적 인자로 받고, 같은 `OutcomeLine/OutcomeText`(`:4001-4021`, scope `:760-779`)는 본문 그대로 공유한다. 기존 지역 정의를 삭제하고 모든 해당 호출/테스트를 전환한다. **근거:** 6.1 Design Notes `:481`, 기본값 18 `:573`; 6.4 Design Notes `:487`의 후보다. **수락:** reload hook/seq/focus/fields clear 순서, unknown 문구·복구 id·버튼·DOM 동일, 양쪽 기존 hook/SSR 및 응답 유실 e2e 통과. execution의 `OutcomeSlot`, reconsideration의 no-change 전용 settle/DOM은 합치지 않는다(아래 이유).

- [ ] **5. relay raw-input 사전 검사 한 구현 — 위험 low.** application `block/line :570-584`와 web `check_original :1302-1317`에 복제된 `is_control && !(multiline && LF)` 판정만 allocation 없는 `&str, bool -> bool` 순수 helper 하나로 옮긴다. browser/application 공용 순수 텍스트 함수 선례(`wire/lib.rs::normalize_reuse_question :707-731`)에 맞춰 `wire/client_relay.rs`에 `client_text_has_controls`를 두고 두 경계가 이를 호출한다. 이는 코드 helper 추가일 뿐 serialized wire/DTO 변경이 아니다. 오류 매핑과 뒤의 `one_line`/`text_block`/`check` 호출은 각 경계에 남긴다. **근거:** 6.1 Notes `:340-341`, deferred `:228`; 6.8 입력 계약 `:143`은 relay만 원문 우선임을 요구한다. **수락:** 기존 boundary-controls 반복표(application `tests/client_relay.rs:1318` 이후와 web 기존 표)가 앞/뒤 TAB·CR·VT·FF·NEL 및 speaker LF를 동일하게 거부하고 block LF/Unicode/trim 후 한도는 그대로다. 기존 비-relay helper의 호출부·판정 순서는 무변경이며 새 테스트를 더하지 않는다.

- [ ] **6. conformance framing 복사본 정리 — 위험 low.** `persistence/client_relay.rs:112-115`, `client_relay_context.rs:148-151`, `client_relay_interpretation.rs:168-171`, `client_relay_correction.rs:173-176`의 동일 `lp`만 새 비공개 `persistence/client_relay_support.rs`로 본문 그대로 옮기고 네 파일이 import한다. 부모 `persistence.rs`에 모듈 등록만 추가한다. **근거:** 8개 시나리오는 이미 419–1570줄로 스토리별 나뉘어 있으나 같은 u64-BE 길이 접두 구현 네 벌이 남았다. 생산부는 이미 `topic_command::length_prefixed :39-42`를 사용하므로 생산 digest의 추가 중복 제거는 불필요하다. **수락:** 테스트용 framing은 생산 helper를 호출하지 않는 독립 oracle로 남고, 각 command digest의 tag·field 순서·상수·단정 및 conformance 실행 순서는 그대로다. transcript before/after와 세 backend가 바이트 동일. 다른 모양의 `declarations`, fixture UUID·clock·panic 문구·Recording spy는 이 항목에 섞지 않는다.

- [ ] **7. 확인된 e2e 복사본만 `support.ts` 재사용 — 위험 low.** 다음 목록으로 한정하고 이동 전에 본문/타입 동등성을 post-6.9에서 다시 확인한다. (a) `client-relay.spec.ts:53-59`의 `utcDay`, `midnight`, `fresh`는 기존 support `:1251-1255`의 `utcDay`, `utcMidnight as midnight`, `freshCommand as fresh`를 import한다. (b) `client-relay-correction.spec.ts:102-114`의 `loseNext`는 support `loseNextResponse :1517-1528`의 같은 본문이므로 import alias와 기존 동등 반환 타입으로 전환한다. (c) `openWorkbench` 세 벌(record `:65`, result-review `:69`, acceptance `:64`)과 `officializeFrom` 두 벌(result-review `:77`, acceptance `:72`)은 동일 본문을 support의 relay 절에 export한다. (d) `officialReview` locator 두 벌(result-review `:65`, acceptance `:59`), `claimBox` 두 벌(context `:68`, correction `:83`), `answerForm(n)` 두 벌(context `:59`, record `:42`)도 공용화한다. support에는 이미 전문가용 `answerForm(page) :326`이 있으므로 중계판은 `clientAnswerFormName`으로 export하고 각 spec에서 alias한다. **수락:** spec test 이름/순서·단정·timeout·요청 관찰 조건이 그대로이며 e2e 목록 동일. helper 안 단정은 support로 그대로 이동한다. `clientRelayAt`은 `toContainText`인데 6.1 지역 `relayAt :61-63`은 전체 정규식 `toHaveText`이므로 치환하지 않는다. 구조가 다른 read type/fixture를 통합하려고 `unknown` cast를 늘리지 않는다.

- [ ] **8. `topic-workbench` full-suite flake 조사와 fix-or-document — 위험 medium, 결함 조사.** 근거는 deferred `:234-236`의 반복된 PG/Turso 전체-suite 실패와 실제 `topic-workbench.spec.ts:355-402`다. 단독 반복 통과를 해결 증거로 삼지 않는다. **구체적 방법:** orchestrator의 기존 실패 trace/report에서 직전 spec·project 순서·workers·backend·CPU 부하를 확보한다. 구현자가 대상 조사에서 그 선행 순서를 보존하고 Chromium CDP `Emulation.setCPUThrottlingRate`(예: rate 4)를 적용해 두 응답 유실 구간을 관찰한다. 전체-suite 원순서/기본 CPU와 동일 순서/제한 CPU의 실행은 orchestrator에게 요청하여 기록한다. 테스트 한 개만 반복한 결과와 구분한다. 영구 코드가 아닌 run-owned trace/임시 관찰로 click, POST 시작, `route.fetch()` 완료, SSE 수신, `read_topic_workbench` 응답·rendered cursor, form mount/drop, pending/dirty/conflicted/reload generation, message 변경, abort, alert text를 시간순으로 수집한다. `WorkbenchForm :2000-2058`의 prop-reactive effect/상태와 `:2182-2245`의 scoped submit task를 대조하여 **click과 abort 사이 live refresh가 폼을 재생성하거나 요청/메시지를 reset하는지** 확인한다. 필요하면 `route.fetch()` 뒤 abort를 제어 가능한 latch로 보류하고, 실제 live 읽기의 적용을 기다린 뒤 해제해 순서를 결정적으로 고정한다(임의 sleep 아님). 반대 순서도 비교한다.
  - **fix 판정:** 실제 상태/소유권 reset 또는 취소가 인과 trace와 제어된 순서에서 입증되고 기존 계약을 지키는 국소 수정이 가능하면 `workbench.rs`의 해당 수명/상태 경계만 수정한다. 기존 test의 두 구간 안에서 live-before-abort/abort-before-live, 뷰 왕복·다른 폼 commit 뒤 draft 보존, 정확한 request body/command id, receipt/이벤트 1회·purpose v4 유지 단정을 보강한다. 기존 6.4 citation baseline 보존을 손상하지 않는다. 새 테스트 등록·DOM/string 변경은 없다. 원인과 수정 전/후 동일 조건 증거를 남긴다.
  - **document 판정:** 원인을 못 잡았거나 더 넓은 소유권/API 재설계가 필요하면 추측성 fix를 하지 않는다. 시도한 순서·CPU/worker/backend·trace 경로·관측된 reset 유무와 미확정 부분을 deferred에 추가하고 열린 결함으로 유지한다. full suite가 실패하면 그 gate는 실패/blocked로 보고하며 통과한 것으로 닫지 않는다. 원인이 test synchronization뿐이라고 입증되면 실제 요청/적용 cursor와 연결된 대기만 고치고 단정/timeout은 유지한다. 영구 telemetry·조사 스크립트는 남기지 않는다.

- [ ] **9. 해결/보류 기록과 문서 일치 — 위험 low.** 이 계획의 Implementation Notes에 1–8의 실제 이동 파일·호출부·측정값·검증·범위 밖 판정을 기록하고, `deferred-work.md`에는 6.1 웹 부품 후보의 해결 범위(동일한 relay/scope만), raw 검사 중복 해결과 trim-first 결함 미해결의 차이, 6.5 phantom 보류, 6.6/6.7 flake 조사 결과를 append한다. 기존 문장·다른 계획의 frozen contract는 고치지 않는다. 경로를 명시한 README 설명이 분할로 틀리게 된 곳만 수정하고 spec 수·제품 문구는 바꾸지 않는다. **수락:** 해결하지 않은 결함에 resolved 표기가 없고, 실제 실행하지 않은 gate/재현 성공을 주장하지 않는다.

**Acceptance Criteria:**

- Given 커밋된 post-6.9 baseline, when 1–7을 적용하면, then 공개 호출 경로를 포함한 모든 해당 caller가 새 단일 구현을 쓰며 기존 복사 정의는 없고 외부 동작·bytes·DOM은 같다. move review와 기존 테스트가 이를 지지한다.
- Given baseline의 crate별 before 기록, when 같은 feature로 after를 측정하면, then crate별 테스트 수/ignored와 경로 정규화한 이름 multiset이 같고 전체 workspace gate 총수도 6.9 기준과 같다. e2e는 file/name/project multiset과 수가 같다(작성 시점 6.9 Notes `:209`의 125 tests/48 files는 참고값만).
- Given 전체 diff, when golden·직렬화·DOM·문구·허용 규칙·새 allow/Value를 조사하면, then golden 변경 0, 새 allow 0, 새 `serde_json::Value` 0이며 1–7의 본문 차이는 경로·가시성·명시적 공용 인자 전달뿐이다. 옮긴 테스트 단정은 보존된다.
- Given 8의 조사, when 결과를 인계하면, then 원인 입증과 최소 fix+동일 조건 회귀 증거 또는 구체적 미해결 기록이 있고, gate 실패를 재실행 통과로 덮지 않는다.
- Given 최종 통합, when 아래 full gate를 실행하면, then 모두 통과한다. 실패/미실행 gate가 있으면 built/완료 검증을 주장하지 않는다.

## Implementation Notes

**구현 결과(시작 기준 c26e55d, 행 번호는 이 baseline에서 재검색).** 1–7은 동작 보존 이동·중복 제거, 8은 조사 후 *문서화* 판정, 9는 이 노트·Change Log·`deferred-work.md`다. trim-first 거부 범위 확대와 6.5 phantom guard는 계획대로 건드리지 않았다.

1. **application**: `services/client_relay.rs` 3531→1009줄(상수·공개 요청/receipt·공용 commit 조율·`fold_client_relay`·`context_targets_wire`·`channel_wire`/`outcome_wire`/`official_client_review` facade 유지). 새 비공개 `client_relay/{digest,context,read}.rs`, `client_relay/commands.rs` + `commands/{questions,statements,reviews}.rs`. 함수 본문은 이동만(줄 multiset 비교: 제거 8줄은 control 검사·시그니처 개행뿐). 가시성은 `pub(super)`만 열었다. 계획은 명령을 `impl` 블록으로 가정했으나 baseline의 명령은 자유 함수라 자유 함수 그대로 이동했다.
2. **domain**: `domain/client_relay.rs` 2288→77줄 facade + `client_relay/{events,state,decide}.rs`. 외부 경로 불변, 줄 multiset 제거 0(추가는 `mod`/`use` 18줄). `state` 도우미는 `pub(super)`.
3. **web**: `web/client_relay.rs` 9895→1542줄. `#[server]` 함수·route는 제자리. 새 `client_relay/{summary,questions,statements,reviews,validation}.rs`, 세 테스트 모듈은 동명 `tests.rs`/`review_tests.rs`/`summary_tests.rs`로 통째 이동(`--list` 이름 목록 동일).
4. **`crate::command`**: `Controller<T>`·`use_controller`·`report/sending/recover`·`settle<R>(sent, conflict: &str)`·`Recovery`(unknown 문구를 `unknown` prop으로 받음)·`OutcomeLine/OutcomeText`를 하나로 옮기고 relay·scope_objection의 지역 정의를 삭제했다. execution/reconsideration은 계획대로 유지.
5. **raw 검사**: `ideapot_wire::client_text_has_controls(&str, multiline: bool) -> bool`(`wire/client_relay.rs`) 하나를 application `block`/`line`과 web `check_original`이 호출. 오류 매핑·뒤의 `one_line`/`text_block`/`check`는 각 경계에 그대로.
6. **conformance**: 새 비공개 `persistence/client_relay_support.rs::lp`(생산 helper 비호출 독립 oracle) 하나를 4개 시나리오가 import, 지역 `lp` 4벌 삭제, 부모에 `mod` 등록만 추가.
7. **e2e**: `client-relay.spec.ts`는 `utcDay`/`utcMidnight as midnight`/`freshCommand as fresh`를, correction은 `loseNextResponse as loseNext`를 support에서 import. support 관계 절에 `openWorkbench`, `officializeFrom`, `officialReview`, `claimBox`, `clientAnswerFormName` export(본문 동일, 단정은 support로 이동). record는 `clientAnswerFormName as answerForm`, context는 `answerForm = clientAnswerFormName`. 쓰지 않게 된 import 정리. `relayAt`·6.9 `formalize`/`at` 등은 계획대로 유지.

**측정(같은 feature, crate 하나씩, `/tmp/sweep10`)**: 테스트 passed/failed/ignored = domain 531/0/0, wire 129/0/0, application 895/0/0, web(`--features server`) 339/0/0 — before/after 동일, `-- --list` 이름 정렬 diff 0줄(경로 포함 동일). 메모리 conformance transcript `before-memory.txt`와 after의 `cmp` 동일, PG(`--ignored`)·Turso transcript도 같은 파일과 `cmp` 동일(Turso 7 passed, PG 1 passed). server relay/scope/attention access 10 target 10 passed, xtask 통과. server·adapters·xtask 전체 *before* 측정은 호스트 부하(load ≈120)로 server 테스트 빌드가 끝나지 않아 중단했다: 해당 crate의 테스트 파일은 이동·수정하지 않았으므로(변경은 application 서비스 내부·web·wire helper뿐) 위 개별 target 실행으로 대신했다(이 항목은 deviation). `allow(` 113→113, `serde_json::Value` 85→85, golden `.hex` 변경·추가 0, 루트 `target/` 부재.

**e2e**: Playwright `--list` before/after 동일(125 tests/48 files, source 좌표 정규화). 대상 PG compose(이미지 1회 build, RustFS 포함) 별도 invocation: `client-relay*` 8개 spec 23 passed, `scope-objection` 3, `topic-workbench` 1, `attention-list` 3, `reconsideration`·`execution-records`·`consensus`·`ai-stale`·`private-revision`·`invariant-impact` 15 — 전부 passed, 이후 `down -v`. fmt/`cargo check --workspace --all-targets`(pg,turso)/clippy `-D warnings`(workspace pg+turso, wasm web) exit 0. 전체 suite·Turso compose·pg_ignored 전체 등은 orchestrator gate다(실행하지 않음).

**8. topic-workbench 조사 — 판정: document(미해결 유지).** 코드 대조: `WorkbenchForm`의 prop-reactive effect는 `dirty`일 때 필드를 덮지 않고 `conflicted && 명시적 reload`가 아니면 `message`/`retry`를 지우지 않으며, submit 태스크는 `TopicWorkbench`의 `Some(Ok)` 분기에서 `key`된 폼이 유지되는 한 취소되지 않는다. 임시(커밋하지 않은) trace spec(기존 spec 복사본 + `EventSource` 래핑, 폼 DOM 교체·메시지 변화 25 ms 폴링, request/response/requestfailed 타임스탬프, CDP `Emulation.setCPUThrottlingRate`)를 PG compose에서 실행: CPU rate 4·8, 그리고 `route.fetch()` 뒤 abort를 live `read_topic_workbench` 응답 적용까지 보류(live-before-abort, 두 응답 유실 구간 모두)한 rate 1·8 — 모두 통과했고 폼 교체/재mount 없이 abort 뒤 “Outcome unknown” 알림이 표시되며 재전송은 동일 본문·이벤트 1회였다. abort-before-live(기본 순서)도 동일. 즉 live refresh의 순서로는 알림 소실을 재현하지 못했고 `workbench.rs`에 입증된 reset 경로가 없어 추측성 fix는 하지 않았다. 남은 가설: SSE 재연결의 첫 `AccessRecheck`(`sse/mod.rs`의 `resume` → `ChangeKind::AccessRecheck`)이 `live.epoch`를 올려 보호 route를 통째로 unmount하는 설계된 reset이 부하 중 stream 종료(예: `read_notification_page` 실패로 stream 반환)와 겹치는 경우. 오프라인 blip으로 재연결을 강제하려 했으나 stream이 끊기지 않아 검증하지 못했다. 전체-suite 원순서/기본·제한 CPU 실행은 orchestrator 몫이며 기존 실패 trace는 받지 못했다. 임시 trace spec/config는 삭제했다. `deferred-work.md`에 열린 결함으로 기록.

**9.** `deferred-work.md`에 6.10 절을 추가했다(6.1 웹 부품 통합은 relay/scope 동일 장치만 해결, raw 검사 중복 해결 vs trim-first 미해결, 6.5 phantom 보류, flake 조사 결과). README에는 분할 파일을 경로로 가리키는 설명이 없어 수정하지 않았다.

## Plan Change Log

- 2026-11-06: 테스트 본문의 `settle` 호출부를 새 generic 시그니처 `settle::<R>(sent, conflict)`에 맞춰 기계적으로 갱신(orchestrator 승인, shim 없음; 단정/expect는 의미 동일). `client_relay/tests.rs`: `result_and_failure_lines_appear_only_after_an_action`, `an_unknown_question_shows_only_its_recovery_and_a_reload_keeps_the_exact_request`, `only_a_reload_after_a_conflict_starts_a_new_question_command`, `an_unknown_answer_survives_a_live_update_and_a_reload_and_resends_the_exact_request`, `only_a_reload_after_a_conflict_starts_a_new_answer_command`, `an_unknown_marked_answer_keeps_its_exact_request_through_live_candidate_changes_and_a_reload`, `opinion_result_and_failure_lines_appear_only_after_an_action`, `an_unknown_opinion_shows_only_its_recovery_and_live_updates_and_a_reload_keep_the_exact_request`, `only_a_reload_after_a_conflict_starts_a_new_opinion_command`, `an_unknown_later_statement_keeps_its_recovery_after_the_statement_is_superseded`, `only_a_reload_after_a_conflict_starts_new_correction_and_later_statement_commands`, `relay_and_no_response_result_lines_come_before_the_answer_form_and_only_after_an_action`, `an_unknown_relay_hides_every_form_of_its_question_through_a_live_update_and_a_reload`, `an_unknown_no_response_keeps_its_recovery_when_its_form_condition_turns_false`, `an_unknown_answer_hides_the_relay_and_no_response_forms_too`, `only_a_reload_after_a_conflict_starts_new_relay_and_no_response_commands`, `an_unknown_relay_on_an_answered_question_withholds_its_statements_forms_too`, `a_statement_withholding_its_forms_keeps_its_drafts_recoveries_and_result_lines`, `the_first_edit_pins_the_relay_a_no_response_is_drafted_for_until_a_conflict_and_a_reload`, `an_unknown_result_relay_keeps_only_its_recovery_and_the_exact_request_through_a_new_official_version_and_a_reload`, `a_result_relay_conflict_says_to_preview_again_and_only_a_reload_after_it_starts_a_new_command`; `client_relay/review_tests.rs`: `the_form_pins_its_first_edit_including_no_response_through_live_reads_and_reload`, `an_unknown_response_survives_a_live_update_and_a_reload_and_resends_the_exact_request`, `only_a_reload_after_a_conflict_starts_a_new_response_command`; `scope_objection.rs`: `result_and_failure_lines_appear_only_after_an_action`, `an_unknown_judgment_survives_the_form_closing_and_a_reload_and_resends_the_exact_request`, `an_unknown_objection_keeps_its_recovery_outside_the_form_until_a_conflict_and_a_reload`, `only_a_reload_after_a_conflict_starts_a_new_objection_command`. 테스트 이름/수는 불변.
- 2026-11-06: 계획의 `commands/*`를 `impl` 블록 이동으로 가정한 부분은 baseline이 자유 함수라 자유 함수로 이동(동작 동일).
- 2026-11-06: web·scope의 `failure_text`는 이제 생산 호출부가 없어 `#[cfg(test)]` 전용으로 남겨 두었다(기존 테스트가 실패 문구 선택을 단정; relay 쪽은 `conflict` 인자를 받는다). 생산 경로는 `Controller::settle`이다.
- 2026-11-06: server·adapters·xtask 전체 crate의 before 테스트 수 측정은 호스트 부하로 중단해 생략(Implementation Notes 참조). 항목 8은 fix가 아니라 document로 판정.

## Review Triage Log

## Design Notes

**근거 수집과 범위 판정.** 6.1–6.9 각 plan의 Implementation Notes·Plan Change Log·Review Triage Log, deferred-work의 에픽 6 절과 실제 작업 트리 선언/본문을 조사했다. 6.1의 raw 검사 보완, 6.3의 `onlyIds` 공용화(Review `:387`), 6.4 diff-baseline, 6.6 첫 편집 전달 고정/decoded JSON 양성 대조, 6.7 multiline 양성 대조, 6.8 응답 baseline·닫힌 폼 음성 회귀는 이미 patch된 내용이라 다시 결함으로 만들지 않는다. 6.2 ports 통합도 완료되어 재추진하지 않는다. 6.9 Review Triage Log는 작성 시점 비어 있으며 구현자는 commit 후 결과까지 다시 반영해야 한다. 기존 graphify 그래프 질의는 현행 relay 경계를 충분히 담지 않아 코드 직접 조사로 보완했다.

**고려했으나 제외한 것.**

| 후보 | 판정·근거 |
|---|---|
| 공유 `one_line`/`text_block`/web `check`의 trim-before-control 결함 | **별도 bugfix로 보류.** `services/mod.rs:55-84`, `web/command.rs:65-81`, deferred `:228`. 원문 우선으로 바꾸면 기존 명령의 허용 입력·오류 우선순위가 달라져 ticket의 정리 전용 계약을 어긴다. 항목 5는 relay의 이미 존재하는 precheck만 공유한다. 향후 bugfix는 모든 현행 caller를 열거하고 앞/뒤/내부 TAB·CR·VT·FF·NEL·LF, 제어문자만인 입력의 Empty 대 Control 우선순위, block LF 허용, Unicode·trim 후 한도, application 쓰기 0/web 요청 0 및 저장된 receipt replay 전 검증을 양쪽 경계에서 명시적으로 고정해야 한다. 이번에는 그 새 거부를 몰래 넣지 않는다. |
| 6.5 진술 phantom-citation race | **별도 correctness story로 보류.** correction plan Review `:445`, deferred `:232`. 기존에 인용 없던 미표시 진술의 snapshot 후 최초 인용이 먼저 commit되는 경합이며 읽기 재검토 표시는 남지만 원자 맥락 전진은 빠진다. statement-scoped guard는 새 port/commit 동시성 종류와 memory/PG/Turso·claim 기록/검토·정정/대체 caller 전체 변경, 승인된 `topic_guard: None` 계약 변경이 필요하다. 상태 이동과 섞지 않고, topic 전체 guard로 불필요한 conflict를 늘리지 않는다. 후속은 commit hold로 양 commit 순서를 결정적으로 재현하고 unrelated statement 쓰기는 여전히 함께 성공함을 검증해야 한다. |
| execution/reconsideration까지 controller·Recovery·OutcomeLine 완전 통합 | **다른 변형은 유지.** execution `:613-689`는 별도 OutcomeSlot·성공시 fields 미삭제, `:717-729`는 alert 1개와 직접 button id다. reconsideration `:288-305`는 성공 결과 문구와 Conflict 여부 bool 반환, `:418-450`은 고정 `no-change-status/error`·unit recovery event다. relay/scope의 `-result/-error`와 다르므로 flag 많은 renderer나 반환 어댑터를 만들지 않는다. 5.11 Design Notes `:138,148`가 남긴 이유가 여전히 유효하다. |
| wire DTO 파일 분할 | **유지.** 836줄의 schema·request/read DTO 한 관심사이고 code helper 공유 외에 큰 조율 함수가 없다. 직렬화 속성/공개 경로 이동 이득이 작다. |
| conformance 8개 파일 추가 세분화·전체 fixture framework | **유지.** 이미 시나리오별 419–1570줄이고 각각 backend run 한 경계다. `human` 7벌은 작은 fixture, `reference`는 namespace가 다르고 `declarations`는 BTreeMap/Vec 반환도 달라 광범위 통합 근거가 약하다. digest expected 값은 생산 구현과 독립 유지한다. |
| 에픽 5 미결 `body/optional_body`, 옛 prelude/digest, Recording/actor spy, TopicAgreement 분할 | **보류 유지.** 5.11 Design Notes `:135-140,144-149`, 6.2 Design Notes `:236`: field 타입·판정/수명·spy 본문 차이와 에픽 이전 범위가 그대로다. 6.2로 ports 이름만 같아진 것은 spy 동등성 증명이 아니다. |
| e2e 다른 helper·fixture·support 자체 분할 | **유지.** `relayAt`의 더 강한 정규식, 6.9 `formalize`/`at`, spec별 setup/권한·알림 단정은 같은 본문이 아니다. interpretation/correction의 `statements(view)`도 선언한 `StatementRead` 소비 타입을 함께 바꾸지 않고 무리하게 합치지 않는다. support는 기존 단일 공용 진입 관례를 따른다. |
| deferred inception의 AI 맥락·외부 공유·고객 역할/연락처 | **제품 범위 밖.** deferred `:220-224` 및 D2/D4/D7의 의도된 경계이며 정리로 해결할 항목이 아니다. |
| 같은 gate 때 보인 partial-perspective/facilitation-mode/objection 실패 | **이번 조사 범위 밖.** deferred `:236`의 각 1회 관측만으로 별도 원인을 단정하지 않는다. 전체 gate 실패는 보고하되 workbench 결함 수정에 끼워 넣지 않는다. |

## Verification

**계획 작성에서는 실행하지 않는다.** 아래는 구현자/오케스트레이터 인계 계약이다. 명령·exit·실제 테스트 수·build 시간과 test 시간을 run-owned 로그로 보존한다.

**구현자 — 단독 cargo, 안정 상태에서 대상 검증:**

- 첫 cargo/rustc/subprocess 전에 `CARGO_TARGET_DIR=/mnt/build/cargo-magicpot`, `RUSTC_WRAPPER=/mnt/build/bin/sccache`, `SCCACHE_DIR=/mnt/build/sccache-magicpot`가 상속됐는지 확인하고 비었으면 정확히 복구한다. `unset RUST_LOG`, `RUST_BACKTRACE=1`, `CARGO_TERM_COLOR=never`. 루트 `target/`가 생기면 삭제하지 않고 STOP/보고한다.
- 코드 변경 전/후 **각 package를 하나씩** `cargo test -p <package>`, `cargo test -p <package> -- --list`로 같은 feature 아래 측정한다. web은 `--features server` 필수, server 접근 target은 `--features test-kit`를 쓴다. 6.2 Notes `:174-190,223-225`처럼 baseline runtime 수/등록 이름과 feature 통합 차이를 명시한다. 이미 있는 6.9 workspace gate 로그는 비교 기준으로 보존한다. 새 workspace `--list`는 금지다.
- `cargo fmt --all` 다음 `cargo fmt --check`; `cargo check --workspace --all-targets --features ideapot-adapters/pg,ideapot-adapters/turso`; 최종 1회 `cargo clippy --workspace --all-targets --features ideapot-adapters/pg,ideapot-adapters/turso -- -D warnings`; `cargo clippy -p ideapot-web --features web --target wasm32-unknown-unknown -- -D warnings` — 모두 exit 0.
- `cargo test -p ideapot-domain`; `cargo test -p ideapot-wire`; `cargo test -p ideapot-application`; `cargo test -p ideapot-web --features server`; 영향받는 기존 server relay access target들(`--features test-kit`) — 실패 0, 측정한 수 동일. `execution`·`scope_objection`·`reconsideration`·workbench 기존 web 테스트도 포함한다.
- `IDEAPOT_CONFORMANCE_REPORT=<run>/before-memory.txt cargo test -p ideapot-application --test persistence_conformance`를 baseline에서, after에서 같은 명령을 `after-memory.txt`로 실행한다. PG: `DATABASE_URL=postgres://postgres:postgres@127.0.0.1:55434/postgres IDEAPOT_CONFORMANCE_REPORT=<run>/after-pg.txt cargo test -p ideapot-adapters --features pg --test pg_persistence_conformance -- --ignored`; Turso: `IDEAPOT_CONFORMANCE_REPORT=<run>/after-turso.txt cargo test -p ideapot-adapters --features turso --test turso_persistence_conformance` — 모두 성공, transcript `cmp` 동일.
- `npx --prefix e2e playwright test --config=e2e/playwright.config.ts --list` before/after — config가 요구하는 동일 env(질문 한도·context budget·tracer/demo 비밀번호 등)를 갖추고 source 좌표만 정규화한 file/name/project 목록 동일. 대상 PG compose는 RustFS 포함 이미지를 Rust 변경 뒤 한 번 build하고 `client-relay*.spec.ts`, `scope-objection`, `execution-records`, `reconsideration`, `topic-workbench`, `consensus`, `ai-stale`, `private-revision`, `invariant-impact`를 관련 spec별 invocation으로 실행한다. 8의 full-order/CPU 조사와 일반 대상 통과를 구분한다.
- diff/move 검토: golden `.hex` diff 0; 새 allow/Value 0; Rust 테스트 등록/단정 multiset 보존; e2e test/expect/timeout 변화는 이동 helper와 8의 명시적 보강 외 0. digest update 순서, `_guard` binding, server-fn 선언 위치, stable owner/hook 순서를 수동 비교한다. 옮긴 함수의 가시성 때문에 production copy를 남기지 않는다.

**오케스트레이터 — 통합 뒤 full gate 전부:**

- fmt, workspace clippy(+s3/extract), `cargo test --workspace`(post-6.9와 총수 동일), local_blob, RustFS s3_blob, extraction, pg_ignored 전체, conformance(memory/PG/Turso), xtask verify, wasm build, wasm clippy, license deny·NOTICE 차이 검사를 전부 실행한다.
- RustFS를 쓰는 PG·Turso compose **전체** e2e suite가 각각 baseline과 같은 수로 통과해야 한다. 8은 전체 선행 순서/worker 설정을 보존한 기본 CPU·제한 CPU 조사 결과도 함께 남긴다. 제한 CPU 실험은 본 gate 수를 바꾸거나 기본 suite를 대체하지 않는다.
- 구현자 대상 검증만으로 full gate 통과를 주장하지 않는다. full-suite flake가 남았으면 원본 실패와 조사 기록을 인계하고, 이를 해결로 표시하거나 무조건 rerun으로 지우지 않는다.

## Auto Run Result

- 결과: built. 2026-11-07.
- 게이트(전부 통과): fmt, clippy(+s3/extract), workspace_test 2166 passed(6.9 게이트와 동일), local_blob, s3_blob, extraction, pg_ignored, conformance(memory/PG/Turso), xtask_verify, wasm_build, wasm_clippy, license, e2e_pg 125 passed, e2e_turso 125 passed.
- e2e_pg 첫 실행(35분, 호스트 부하 평균 약 45)에서 `ai-stale`·`client-relay-acceptance`·`client-relay-attention`이 로그인·반영 대기 타임아웃으로 실패했다. 세 spec은 단독 `--repeat-each=2`로 20/20 통과했고 같은 stage 재실행에서 전부 통과했다.
- 리뷰: sonnet 5.5 `reviewer` 1회, low 2건: 미사용 `Page` import 1건을 수정했고, `failure_text`가 test 전용이 되어 그 단정이 운영 `settle` 매핑을 직접 덮지 않는 점은 계획 변경 로그의 의도된 결과로 수용했다.
- 동작 보존: golden·wire·DOM·e2e 개수 변경 없음, workspace 테스트 총수 불변. 항목 8(topic-workbench flake)은 재현되지 않아 가설과 필요한 추가 추적을 `deferred-work.md`에 문서화했다.
