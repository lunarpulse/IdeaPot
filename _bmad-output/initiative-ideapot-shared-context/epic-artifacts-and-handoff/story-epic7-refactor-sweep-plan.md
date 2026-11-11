---
title: 'Refactor sweep(에픽 7 정리)'
type: 'refactor'
ticket: '12'
created: '2026-11-10'
status: 'built'
baseline_revision: 'e652015b76815bd643f5568bdd471acf7915871c'
route: 'full'
route_source: 'auto'
risk: 'low'
review: 'quick'
review_source: 'pinned'
lenses_ran: []
review_loop_iteration: 0
followup_review_recommended: false
context:
  - '{project-root}/AGENTS.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-artifacts-and-handoff/tickets.toml'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/deferred-work.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-client-relay/story-refactor-sweep-plan.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-artifacts-and-handoff/story-handoff-redelivery-plan.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-artifacts-and-handoff/story-artifact-attention-plan.md'
warnings: ['oversized']
deferred: []
---

표기: Code Map·Tasks의 경로·행 번호·심볼은 작성 시점(HEAD `84eab37` = 7.9 커밋 + 7.10 미커밋 작업 트리)에서 **직접 확인**한 값이다. `[P12]`가 붙은 이름(새 helper·새 상수·새 이름)은 이 계획이 제안하는 **계획 전용** 이름이다. 7.10(`story-handoff-redelivery-plan.md`, 작성 시점 구현 중)과 7.11(`story-artifact-attention-plan.md`, 미구현)의 코드는 유동적이므로, 아래 "7.10/7.11 교차 파일" 표의 파일은 착수 시 다시 읽고 검색한다.

<intent-contract>

## Intent

**Problem:** 엔트리 12는 에픽 7(7.1–7.11)의 plan·리뷰·`deferred-work.md`에 **기록된** 정리만 한다(`tickets.toml:155-165`). 7.1–7.9에는 같은 규칙의 복사본이 여러 벌 남았다: 원문 제어문자 검사 후 trim(application 4개 서비스 + web 2벌), 생성 초안의 expected-version·event header 조립(`commands.rs`와 `revise.rs`), 개념 정정의 이중 선언(`Followup.declared` + `reaction.expected`), 개념 정정 원인 문장 접두(`context_reason`·`impact`), 본문 읽기 helper(`body`/`optional_body` 4벌, `text()` 2벌), application과 web에 따로 적힌 handoff·개념 거절 문장, 테스트 helper(`has_uuid` 7벌, e2e `replay`/`replayText`, `targetCandidate`/`candidateOf`)와 이름이 맞지 않는 `relay_woke`·`set_artifact_membership`, 행마다 깊은 복제를 하는 `RelationList`/`LinkList`, 7.3에서 온 `artifact-update.spec.ts` 타입 오류. 한쪽만 바뀌면 경계마다 다른 판정·문구가 되는 드리프트 위험이다.

**Approach:** 아래 15개 항목으로 한정하고 crate 순서(wire → application → web → server → e2e → 기록)로 수행한다. 모두 **동작 보존** 이동·중복 제거·이름 변경이며 입력 수용/거부·오류 우선순위·문구·wire/DTO·persisted 바이트·DOM·ID 호출 순서를 바꾸지 않는다. 성능·의미 변경 후보와 7.10/7.11이 실질적으로 바꾸는 후보는 "남겨 둔 것" 표에 근거와 함께 둔다. **7.12는 7.10과 7.11이 커밋된 뒤에만 착수한다**(그 커밋이 baseline이 된다).

## Boundaries & Constraints

**Always:**

- **시작 기준은 커밋된 7.11 이후다.** 7.10·7.11 커밋 전에는 착수하지 않는다. 착수 시 7.10·7.11의 Implementation Notes·Plan Change Log·Review Triage Log와 `deferred-work.md`의 7.10/7.11 절을 읽고, 아래 각 항목의 심볼·호출부 검색을 다시 실행해 `baseline_revision`에 시작 커밋을 기록한 뒤 코드에 손댄다. 7.10/7.11이 이미 해결했거나 형태를 바꾼 항목은 증거와 함께 Implementation Notes에 적고 중복 작업하지 않는다. 7.10/7.11이 **같은 종류의 복사본을 더 만들었으면**(예: 재전달 거절 문장, 새 `has_uuid`) 같은 항목에 포함한다. 새 기능·새 결함 수정은 넣지 않는다.
- 각 항목의 결과: 사용자 입력의 수용/거부 결과와 오류 문장, 오류 우선순위(Control → Empty → TooLong 등 기존 순서), HTTP/server-fn 경로와 `#[server]` 선언 위치, 직렬화된 wire/DTO 키·값, canonical/ledger/golden 바이트, `CommitBatch`의 expected stream 집합·버전·순서와 `topic_guard`, `IdPort`/`ClockPort` 호출 순서(`next_uuid` → `next_event_id` → `now_micros`), receipt, snapshot·본문 읽기 수, DOM 트리·속성·id·문구·focus·hook 호출 순서·component key가 baseline과 같다.
- 새 allocation·clone·동적 dispatch·snapshot을 만들지 않는다. 문장 접두 공용화는 `fmt::Display`로 해서 추가 `String`을 만들지 않는다. 옮긴 helper가 `&str`을 돌려주면 기존에 `String`을 돌려주던 호출부만 기존과 같은 한 번의 `to_owned`를 한다.
- 한 규칙의 구현은 하나다. 옮긴 뒤 옛 정의·alias·re-export·호환 래퍼를 남기지 않는다(기존 공개 진입점이 그 구현을 노출하는 경로는 유지). 문자열 상수를 옮길 때 다른 crate에 같은 문자열을 다시 적은 생산 상수는 0이어야 한다. **단, 테스트 안의 리터럴 문장·리터럴 배열(독립 oracle)은 그대로 둔다.**
- golden `.hex` 추가·변경·재생성 0. Rust 테스트 등록 수·이름 multiset, workspace 테스트 총수, e2e file/name/project multiset과 수는 baseline과 같다. 옮긴 테스트 helper는 기존 단정을 약화하지 않는다(더 엄격해지는 것만 허용; 그로 인해 실패하면 결함으로 보고하고 helper를 약화하지 않는다).
- 구현자는 `local://impl-rules.md`의 환경·단독 cargo·대상 검증 규칙을 따른다. crate 하나씩 작업하고 cargo는 한 번에 하나다. stage/commit은 하지 않는다.

**Never:**

- 성능·의미 후보(records content 배치, S-06 무제한 이력, `Targets::of` 재접기, S-09 원인 이중 계산, S-10 본문 복제, relay 이차 스캔, handoff 이중 fold, 조건부 전제 인용 이중 계산, `current_topic_version` 복제 등), Dockerfile·wasm-opt, `ProtectedRoutes` epoch 조사, trim-first 공유 검증(`one_line`/`text_block`/web `check`)의 거부 범위 확대, `ChoiceSelect`를 공유 `Choice`로 합치기(DOM 변경), 새 feature flag.
- 새 `#[allow(...)]`, `serde_json::Value`, migration·port·이벤트·DTO 필드·golden 추가, 테스트 삭제·`#[ignore]`·e2e timeout/sleep/retry 증가로 수를 맞추기.
- 7.10/7.11의 frozen `<intent-contract>`·다른 계획 문서·`.env*` 수정, 7.10/7.11이 새로 만든 판정 로직(`delivered_changes`, `standing_of`, attention 항목)의 재설계.

## I/O & Edge-Case Matrix

| 상황 | 입력 / 상태 | 결과 |
|---|---|---|
| 원문 제어문자(공용 helper) | 개념 term/meaning/reason/condition, 관계·연결 condition/reason, relay quote/speaker/question, handoff target/purpose, 초안 kind에 앞/뒤/내부 TAB·CR·VT·FF·NEL·NUL, 한 줄 필드의 LF | baseline과 같은 필드별 Control 문장, 쓰기·snapshot·replay·id·clock 0. 여러 줄 필드의 LF는 허용 |
| 선택 조건 | condition이 공백뿐 / `"\t"`뿐 / 길이 초과 | 공백뿐 = 조건 없음, `"\t"`뿐 = Control 문장(제어문자 판정이 먼저), 초과 = TooLong 문장. web pre-check도 같은 결과 |
| 생성·갱신·표시 commit | 생성(`generate_artifact`), 부분 갱신(`update_artifact`), 공식 표시 | 같은 `topic_guard`, expected = {topic, official, generated} ∪ collected streams(keep-first), event header·content write·idempotency 동일 |
| 개념 정정 선언 | 링크 없음 / 결정 밖 링크만 / 결정에 닿는 링크 | 선언 집합·버전·순서와 반응 이벤트 동일(keep-first 결과 불변) |
| 원인 문장 | 개념 정정이 S-07/S-08 이유와 S-09 행에 나타남 | `Concept c, meaning m was corrected from vP to vN; recorded links …` / `… to vN.` 바이트 동일 |
| 거절 문장 이동 | handoff 미리보기·내보내기·전달 확인 거절, 개념 대상/출처 unavailable | server 응답 문장과 web 표시·분류(`Refused`/`Text`/`UNAVAILABLE` 합침) 동일 |
| 테스트 helper | UUID 검사, 응답 replay, 후보 선택 | 같은 단정, 같은 요청 본문, 같은 실패 메시지 |

</intent-contract>

## Code Map

- `crates/application/src/services/topic_command.rs:26-36` — `invalid`, `line_problem_error`(확인). 공용 raw helper `raw_line`/`raw_block`[P12]의 자리.
- `crates/application/src/services/mod.rs:59-90,125,137` — `one_line`, `text_block`, `member_name`, `recheck_topic_access`(확인). 공용 본문 helper `body`/`optional_body`/`body_if_present`[P12]의 자리.
- raw 검사 복사본(확인): `services/client_relay.rs:587-599` `block`/`line`; `services/concept.rs:282-323` `optional_block`/`block`/`line`(`optional_block`은 제어문자를 두 번 검사); `services/delivery.rs:217-243` `target`/`purpose`(7.10 수정 파일); `services/artifact_generated/commands.rs:24-33` `checked_kind`. 판정은 모두 `ideapot_wire::client_text_has_controls`(`wire/src/client_relay.rs:38`).
- `services/artifact_generated/revise.rs:170-231` `batch`·`recorded`(확인) vs `commands.rs:207-256`의 같은 expected-version·header 인라인 조립(확인). `Collected.streams: BTreeMap<Uuid, u64>`(`context.rs:187`).
- `services/concept/commands.rs:149-157,204-288,298-357` `Followup { declared, reaction }`, `assemble`, `follow_correction`(`declared.clone()`을 `caused_advance`에 넘기고 같은 목록을 다시 보관)(확인); `services/context_change.rs:36-76` `caused_advance`(`expected = declared ++ reaction`)(확인).
- `services/context_reason.rs:813-822` vs `services/impact.rs:1230-1245` — 개념 정정 문장 접두 두 벌(확인).
- 본문 helper(확인): free fn `body`/`optional_body` — `impact.rs:789-809`, `official.rs:602-621`, `client_relay/read.rs:612-631`, `concept/read.rs:40-50,247-256`; `text()` — `artifact_generated/handoff.rs:79-86`, `delivery/items.rs:95-100`. 구조체 method형 `body`(agreement·execution·scope_objection·understanding·workbench)와 `sharing.rs::text`는 범위 밖.
- `services/client_relay.rs:825-849` `citable_materials`가 `ideapot_domain::access::material_common_visible`(`domain/src/access.rs:282-290`; application 래퍼 `services/access.rs:414-420`)과 같은 조건을 인라인(확인). 호출: `client_relay/read.rs:358`, `client_relay/commands/reviews.rs:235`.
- 거절 문장(확인): application `services/delivery.rs:62-75,158-173`(7.8의 11개 + 7.9의 10개) ↔ web `artifacts/handoff.rs:261-291` `SERVER_TEXTS: [&str; 11]`, `handoff/export.rs:31-52` `EXPORT_TEXTS`, `handoff/records.rs:27-44` `DELIVERY_TEXTS`. 개념: application `services/concept.rs:86,101` `SOURCE_UNAVAILABLE`/`TARGET_UNAVAILABLE` ↔ web `concept/relations.rs:51-54` `SERVER_UNAVAILABLE`. 선례: `wire/src/delivery.rs:22,32,34` `HANDOFF_*` 공개 상수, `wire/src/concept.rs:34-47` `CONCEPT_*`.
- web raw pre-check(확인): `web/src/concept.rs:525-540` `check_raw` == `web/src/client_relay/validation.rs:9-23` `check_original`; `web/src/concept/relations.rs:463-480` `checked_condition`(이중 검사). 공용 `web/src/command.rs:82-95` `Wording`, `check`.
- `web/src/workbench.rs:220-238` `relay_woke`(`ClientRelay | Concept`), 호출 `workbench.rs:260`, `official.rs:181`, 테스트 `workbench.rs:4481-4510`(확인).
- `web/src/concept/relations.rs:1001-1044` `RelationList`/`LinkList`가 행마다 `data.concepts.clone()`·`candidates.clone()`·`data.target_candidates.clone()`; 하위 prop `concepts: Vec<ConceptWire>`(`:1052,1114,1183,1256,1353,1389,1683,1868`), `targets: Vec<LinkTargetCandidateWire>`(`:1185,1258,1870`), `Candidates`(`web/src/concept.rs:651`, `Clone + PartialEq`)(확인).
- 실패 마크업(확인): `web/src/concept.rs:1023-1025,1042-1045`, `web/src/artifacts.rs:932-934,945-948`(같은 `p role=alert` + `Retry …` button 두 쌍). `artifacts/handoff.rs:258` `LOAD_FAILED`(7.10 수정 파일).
- `has_uuid`(확인): web `concept/tests.rs:206`, `concept/relations/tests.rs:273`(둘 다 `testkit::inspection::contains_uuid`와 같은 36바이트 창 판정), `artifacts/handoff/tests.rs:430`, `handoff/delivery_tests.rs:129`(단어 분리 + `Uuid::parse_str`), `handoff/redelivery_tests.rs:115`(7.10 신규); wire `tests/handoff_bundle_wire.rs:211`, `tests/handoff_delivery_wire.rs:21`. 원본 `application/src/testkit/inspection.rs:11` `contains_uuid`. web의 `ideapot-application` 의존은 `server` feature 전용(`web/Cargo.toml:18,35`)이고 테스트 모듈은 `#[cfg(test)]`만 걸려 있다.
- `server/src/sse/tests.rs:2559` `set_artifact_membership`, 호출 `:2555,2641,2773,2842,2976,3046,3215,3282`(artifact·concept·delivery fixture 공용)(확인, 7.10 수정 파일).
- e2e(확인): `e2e/support.ts:104` `replay`, `:2091` `replayText`, `:2118` `targetCandidate`; `e2e/concept-relations.spec.ts:53-60` `candidateOf`/`keyOf`(`choiceOf`는 유지); `e2e/artifact-update.spec.ts:21-26` `Draft` 타입에 `official_version` 없음 vs `:236` `second.next.official_version`(wire `ArtifactDraftWire.official_version`, `wire/src/artifact.rs:237`). e2e에는 tsconfig·typescript 설치가 없다(과거 검사: 임시 `tsc --noEmit`).

**7.10/7.11 교차 파일(착수 시 재확인).** 7.10 작업 트리가 수정 중인 파일: `application/src/services/{delivery.rs, delivery/*, artifact_generated.rs, artifact_generated/impact.rs}`, `domain/src/{access.rs, delivery/*}`, `wire/src/delivery.rs`, `wire/tests/handoff_{bundle,delivery}_wire.rs`, `server/src/sse/tests.rs`, `server/tests/handoff_access.rs`, `web/src/artifacts/handoff.rs`·`handoff/*`, `e2e/support.ts`, `e2e/playwright.config.ts`. 7.11 계획이 바꿀 파일: `artifact_generated/{read,impact}.rs`, `artifact_generated.rs`, `services/delivery*`, `attention/{items,mod}.rs`, `wire/src/{attention,lib}.rs`, `web/src/attention.rs`, `web/src/artifacts.rs`(`artifacts_href`), `web/src/artifacts/handoff.rs`(기록 anchor), `e2e/support.ts`. 이 계획의 후보 중 겹치는 파일: `services/delivery.rs`(항목 2), `delivery/items.rs`(항목 6), `domain/src/access.rs`(항목 7, 읽기만), `wire/src/delivery.rs`·`web/src/artifacts/handoff.rs`·`handoff/{export,records}.rs`(항목 1·10), `web/src/artifacts.rs`·`handoff.rs`(항목 12), web `handoff/*tests.rs`·wire `handoff_*_wire.rs`(항목 13·1), `server/src/sse/tests.rs`(항목 14), `e2e/support.ts`(항목 15). 이 파일들은 7.11 커밋 후 다시 읽고 행·호출부·복사본 수를 갱신한다.

## Tasks & Acceptance

**Execution:** baseline 기록·측정 → wire(1) → application(2–7) → web(8–13) → server(14) → e2e(15) → 기록(16) → 안정 상태에서 검증. domain crate에는 기록된 동작 보존 정리 후보가 없어 변경하지 않는다(`ConceptSource` canonical 모양은 golden 변경이라 제외). 각 crate를 끝낸 뒤 그 crate의 대상 테스트를 돌리고 다음 crate로 간다.

**wire**

- [x] **1. 공유 거절 문장 상수 — 위험 low.** `crates/wire/src/delivery.rs`에 7.8 미리보기 거절 11개(target 3, purpose 3, 항목 없음/32개 초과/중복/선택 변경/너무 큼)와 7.9 내보내기 4개(`PREVIEW_AGAIN`, `CONFIRM_EVERY_ITEM`, `NOT_ALL_INCLUDED`, `BUNDLE_CHANGED`)·전달 확인 6개(`ENTER_DELIVERY_DATE`, `DELIVERED_IN_FUTURE`, `DELIVERED_BEFORE_EXPORT`, `CONFIRM_FILE`, `ALREADY_DELIVERED`, `EXPORT_CHANGED`)를 기존 `HANDOFF_*` 선례대로 `pub const HANDOFF_…: &str`[P12](target/purpose는 `[&str; 3]` 배열)로 한 번만 정의한다. 7.10이 application·web 양쪽에 같은 문장을 둔 재전달 거절도 착수 시 확인해 포함한다. `crates/wire/src/concept.rs`에 `CONCEPT_SOURCE_UNAVAILABLE`, `CONCEPT_TARGET_UNAVAILABLE`[P12]. 문자열 바이트는 현재 application 정의와 같다. 직렬화 타입·DTO 변경 없음(코드 상수만; `client_text_has_controls` 선례). **근거:** deferred `:297`(SERVER_UNAVAILABLE), `:316`(11개 거절 문장), `delivery.rs:60-61` 주석("each is also a constant of the web screen"). **수락:** 항목 2·10이 이 상수만 참조하고 application/web 생산 코드에 같은 문자열 리터럴이 남지 않는다.

**application** (`cargo test -p ideapot-application` 한 crate)

- [x] **2. 원문 제어문자 → trim 순서 helper 하나 — 위험 low.** `services/topic_command.rs`의 `line_problem_error` 옆에 `pub(super) fn raw_line<'t>(text: &'t str, max: usize, messages: [&str; 3]) -> Result<&'t str, WorkbenchError>`와 `raw_block`[P12]을 둔다(본문: `client_text_has_controls(text, false|true)`면 `line_problem_error(Control)`, 아니면 `one_line`/`text_block` 결과를 `line_problem_error`로 매핑 — 현재 `client_relay.rs:587-599` 본문 그대로). 호출부 전환: `client_relay.rs` `block`/`line` 삭제 후 `raw_block`/`raw_line` 호출; `concept.rs` `block`/`line`은 삭제하고 `raw_*(..).map(str::to_owned)`; `concept.rs::optional_block`은 "제어문자 → Control, trim 후 비면 `None`, 아니면 `text_block` 매핑"으로 제어문자 검사 1회만 하게 바꾼다(결과 동일, 두 번째 검사 제거 — deferred `:297`); `delivery.rs` `target`/`purpose`는 `raw_line(text, MAX_TARGET_CHARS, HANDOFF_TARGET_MESSAGES)`/`raw_block(…)` + `to_owned`; `artifact_generated/commands.rs::checked_kind`는 `raw_line(kind, 16, KIND_MESSAGES)` 뒤 `parse`. 대상 밖: `scope_objection.rs::block`, `execution.rs::block`(trim-first 기존 계약, 6.10 결정 유지). **근거:** deferred `:285`, `:297`; 6.10 항목 5. **수락:** 기존 표 테스트 무변경 통과 — application `tests/client_relay.rs::boundary_controls_are_refused_before_any_port_call`, `tests/concept.rs::invalid_text_and_source_lists_are_refused_before_any_port_call`, `tests/delivery.rs::raw_input_is_checked_before_anything_is_read`, `tests/delivery_export.rs::raw_input_is_refused_before_any_read_and_records_nothing`, `tests/artifact_generated.rs::raw_kind_and_principal_are_refused_before_any_port_call`, 단위 `delivery.rs::the_target_is_one_trimmed_line_checked_raw`/`the_purpose_is_a_trimmed_block_checked_raw`, `commands.rs::the_kind_is_checked_on_the_raw_text_and_is_exactly_one_of_five`, 관계·연결 condition 테스트(`tests/concept/relations.rs`).
- [x] **3. 생성 초안 commit 조립 하나 — 위험 low.** `revise.rs`의 `batch`·`recorded`를 `artifact_generated/commands.rs`로 옮겨 `pub(super) fn draft_batch(snapshot, official_stream_version: u64, generated_version: u64, streams: &BTreeMap<Uuid, u64>, event, content_writes, idempotency) -> CommitBatch`와 `pub(super) fn draft_event(ports, principal, key: Uuid, topic_id, GeneratedArtifactEvent) -> RecordedDomainEvent`[P12]로 만들고(`&Judged` 대신 필요한 값만 받음), `generate_inner`의 인라인 조립(`commands.rs:207-256`)과 `update_inner`·mark의 호출(`revise.rs:370-379,495-504`)이 이를 쓴다. 생성에서 `next_uuid`(본문 id) → `next_event_id` → `now_micros` 순서를 유지하도록 `draft_event` 호출 위치는 현재 header 조립 자리 그대로다. **근거:** deferred `:273`(7.3 리뷰: 생성 선언에 stream이 더해질 때 한쪽만 바뀔 위험). **수락:** `tests/artifact_generated.rs::a_member_generates_one_draft_with_the_exact_template_body_and_batch`(guard·expected 집합 단정), `anything_recorded_after_the_update_judgement_conflicts_the_commit`, `anything_recorded_after_the_mark_judgement_conflicts_the_commit`, `stale_expected_versions_conflict_without_writing`, 종류별 갱신·표시 테스트와 공용 conformance `artifact_generated`·`artifact_templates` transcript가 baseline과 같다.
- [x] **4. 개념 정정 이중 선언 제거 — 위험 low.** `concept/commands.rs`의 `Followup`을 `enum Followup { Declared(Vec<ExpectedStreamVersion>), Advance(ContextAdvance) }`[P12]로 바꾼다. `follow_correction`은 결정에 닿지 않으면 `Declared(declared)`, 닿으면 `declared`를 **clone 없이** `caused_advance`에 넘겨 `Advance(advance)`를 돌려준다. `assemble`은 `Declared`의 목록 또는 `Advance.expected`만 keep-first로 넣고 반응 이벤트를 붙인다. `caused_advance`의 `expected = declared ++ reaction`(`context_change.rs:75-76`)이라 keep-first 결과·`BTreeMap` 순서가 같다. **근거:** deferred `:303`. **수락:** `tests/concept/correction.rs::a_correction_reaching_the_official_premise_chain_commits_one_batch_with_its_reaction`, `a_link_to_the_official_record_or_the_current_wording_alone_reaches_the_decision`, `tests/concept/relations.rs::relation_commands_declare_only_the_streams_they_need`, `link_commands_declare_the_streams_that_own_their_targets_and_retractions_only_two`, 공용 conformance `concept/correction` 동일.
- [x] **5. 개념 정정 원인 문장 접두 하나 — 위험 low.** `context_reason.rs`에 `pub(crate) struct ConceptCorrectionPrefix<'a>(&'a MeaningCorrected)`[P12]와 `fmt::Display`(`Concept {c}, meaning {m} was corrected from v{p} to v{n}`)를 두고, `context_reason::resolve`는 `format!("{}; recorded links to it may depend on the earlier meaning.", prefix)`, `impact.rs::resolve`(`:1239`)는 `format!("{}.", prefix)`를 쓴다. 7.10 `delivery/compare.rs`의 `Concept {c} meaning {m} …`(쉼표 없음, 다른 화면 문구)은 다른 문장이므로 합치지 않는다. **근거:** deferred `:305`. **수락:** `tests/concept/correction.rs`의 두 문장 단정(`:493`, `:1344`), conformance `concept/correction.rs:470`, web `impact.rs` 테스트(`:1540`, `:2252-2286`) 바이트 동일.
- [x] **6. 본문 읽기 free helper 하나 — 위험 low.** `services/mod.rs`에 `pub(super) async fn body(content: &dyn ContentStorePort, reference: &ContentRef) -> Result<String, WorkbenchError>`(없으면 `Unavailable`), `optional_body`(참조 없음 = `None`), `body_if_present`[P12](본문 없음 = `None`, 포트 오류 전파)를 한 번만 정의한다. `impact.rs`, `official.rs`, `client_relay/read.rs`, `concept/read.rs`의 `body`/`optional_body`와 `artifact_generated/handoff.rs`·`delivery/items.rs`의 `text`를 삭제하고 import한다(`concept/targets.rs`, `client_relay/context.rs` 등 기존 경로 호출부 포함). 구조체 method형 `body`·`sharing.rs::text`는 field·오류 타입이 달라 그대로 둔다(5.11/6.10 결정). **근거:** deferred `:316`("`text()` helper가 둘"), 7.5가 네 번째 사본을 추가. **수락:** 읽기 수·순서·오류 매핑 불변 — S-09/S-10/S-06/S-11·handoff 기존 application·server 접근 테스트와 conformance가 그대로 통과한다.
- [x] **7. `citable_materials` 판정을 공용 규칙으로 — 위험 low.** `client_relay.rs::citable_materials`의 인라인 조건(`topic_id`·`TopicMembers`·`!excluded()`)을 `ideapot_domain::access::material_common_visible(facts, &material.registration, material.excluded())` 호출로 바꾼다. 인자를 `topic_id` 대신 `&TopicAccessFacts`로 받고 두 호출부는 `&snapshot.access.facts`를 넘긴다. `reviews.rs:235`의 `topic_id`(= `request.topic_id`)가 `member_snapshot`이 돌려준 `snapshot.access.facts.topic_id`와 같음을 착수 시 코드로 확인하고, 증명되지 않으면 이 항목을 하지 않고 Notes에 기록한다. `artifact_generated/context.rs:833-843`·`concept/sources.rs:47-53`은 조건이 달라(excluded 미검사/본인 허용) 대상 밖이다. **근거:** deferred `:316`. **수락:** relay 검토 근거 후보·인용 테스트(`tests/client_relay_result_review.rs`, `client_relay_review.rs`)와 conformance 동일.

**web** (`cargo test -p ideapot-web --features server` 한 crate, 끝에 wasm clippy)

- [x] **8. web 원문 pre-check 하나 — 위험 low.** `client_relay/validation.rs::check_original`을 본문 그대로 `crate::command`(`check` 옆)로 옮겨 `pub(crate)`로 열고, relay 호출부와 `concept.rs::check_raw`(삭제)·`concept/relations.rs` 호출부가 쓴다. `relations.rs::checked_condition`은 raw 검사 후 비면 `Some(String::new())`, 아니면 `crate::command::check`를 직접 호출해 이중 검사를 없앤다(`check`의 trim 후 판정은 raw에 제어문자가 없을 때 같은 결과). `artifacts/handoff.rs::check_text`는 반환 형태가 달라(`Result<(), &str>`) 그대로 둔다. **근거:** 항목 2의 browser 쪽(6.10 항목 5 선례), deferred `:297`(이중 검사). **수락:** `concept/tests.rs::control_characters_are_refused_in_the_raw_text_before_it_is_trimmed`, `concept/relations/tests.rs::the_condition_is_checked_raw_for_controls_then_for_length_in_characters`, `client_relay/tests.rs::original_boundary_controls_are_rejected_before_form_commands_can_be_built` 무변경 통과.
- [x] **9. `relay_woke` → `burst_woke`[P12] — 위험 low.** 함수 이름·doc만 바꾸고 `workbench.rs:260`, `official.rs:181`, 테스트 `only_a_new_client_relay_change_waits_before_the_workbench_reads_again`의 호출을 갱신한다(테스트 이름·단정 불변). **근거:** deferred `:304`.
- [x] **10. 거절 문장을 wire 상수로 — 위험 low.** `artifacts/handoff.rs`의 `TARGET_*`/`PURPOSE_*`/항목·선택·크기 상수 11개, `handoff/export.rs`의 4개, `handoff/records.rs`의 6개(+7.10 재전달 중복분) 로컬 정의를 삭제하고 `SERVER_TEXTS`/`EXPORT_TEXTS`/`DELIVERY_TEXTS`와 pre-check wording이 항목 1의 wire 상수를 나열·참조하게 한다(`use ideapot_wire::delivery::*` glob과 이름이 겹치지 않게 `HANDOFF_` 접두). `concept/relations.rs::SERVER_UNAVAILABLE`은 `[CONCEPT_TARGET_UNAVAILABLE, CONCEPT_SOURCE_UNAVAILABLE]`. web 고유 문구(`CONFLICT_TEXT`, `PREVIEW_FAILED`, `EXPORT_CONFLICT`, 합친 `UNAVAILABLE` 등)는 그대로. application 쪽은 항목 2와 함께 `delivery.rs`·`concept.rs`의 정의를 지우고 wire 상수를 쓴다(`concept/sources.rs`·`targets.rs` import 갱신). **수락:** 리터럴 oracle 테스트 무변경 통과 — `handoff/tests.rs:139`(`SERVER_TEXTS` 리터럴 배열), `delivery_tests.rs:195,514`, `concept/relations/tests.rs::the_servers_unavailable_sentences_read_as_one_and_others_stay_as_written`, application `tests/delivery.rs`·server `handoff_access.rs`·`concept_access.rs`의 리터럴 상수.
- [x] **11. `RelationList`/`LinkList` 행별 깊은 복제 제거 — 위험 low.** 목록 렌더마다 `concepts`·`targets`를 `Rc<[ConceptWire]>`·`Rc<[LinkTargetCandidateWire]>`[P12]로 한 번 만들고 `Candidates`도 `Rc<Candidates>`로 공유해 행(`RelationItem`/`LinkItem`)과 그 하위(`RelationFacts`, `LinkFacts`, 정정 form 등 `:1114,1183,1256,1353,1389,1683,1868`)의 prop 타입을 바꾼다. `Rc`의 `PartialEq`는 값 비교라 Dioxus prop 비교·재렌더 조건이 같다. component key·hook 순서·DOM 불변, `RelationRecords` 쪽 `data.clone()`(`:974-991`)은 범위 밖. **근거:** deferred `:297`. **수락:** `concept/relations/tests.rs` SSR·hook 테스트(행 controller 유지·live 교체 포함) 무변경 통과, e2e `concept-relations`·`concept-correction`.
- [x] **12. 페이지 읽기 실패 마크업 하나 — 위험 low.** `concept.rs`와 `artifacts.rs`의 `p { role: "alert", "{text}" } button { r#type: "button", onclick: …restart(), "{retry}" }` 두 쌍씩을 private 공용 component `LoadFailure { text: &'static str, retry: &'static str, onretry: EventHandler<()> }`[P12](둘이 공유할 위치: `crate::command`)로 바꾼다. `artifacts/handoff.rs`가 7.11 커밋 후 같은 마크업(같은 속성·순서)이면 포함하고 아니면 제외한다. 다른 화면(execution, impact, agreement 등)은 속성·문구가 달라 범위 밖. **근거:** deferred `:289`. **수락:** DOM 텍스트·속성·순서 동일(기존 SSR 테스트와 `settledTopicText`를 쓰는 e2e 통과), 재시도 버튼 동작 동일.
- [x] **13. web 테스트 `has_uuid` 하나 — 위험 low.** `crates/web/src/lib.rs`에 `#[cfg(test)] mod test_support;`[P12]를 두고 `contains_uuid`와 같은 36바이트 창 판정(8-4-4-4-12, 대소문자 hex) `pub(crate) fn has_uuid` 하나만 둔다. web 테스트 5개 모듈(`concept/tests.rs`, `concept/relations/tests.rs`, `artifacts/handoff/{tests,delivery_tests,redelivery_tests}.rs`)의 지역 정의를 삭제하고 import한다. 단어 분리+`parse_str` 변형보다 같거나 엄격하므로 단정 약화가 없다. web 테스트가 `server` feature 없이도 컴파일되도록 `ideapot_application::testkit`은 import하지 않는다. wire 통합 테스트 두 사본(`handoff_bundle_wire.rs:211`, `handoff_delivery_wire.rs:21`)은 착수 시 본문이 바이트 동일하면 `crates/wire/tests/support/mod.rs`[P12]로 옮겨 두 파일이 `mod support;`로 쓴다(다르면 그대로). **근거:** deferred `:289`. **수락:** 각 crate `-- --list` 이름 목록 동일, 실패 0.

**server**

- [x] **14. SSE fixture 이름 — 위험 low.** `server/src/sse/tests.rs::set_artifact_membership`을 `set_two_topic_membership`[P12]으로 바꾸고(본문 불변: 다른 사안 101에 구성원 4, `removed`면 사안 100에서 구성원 3 제거) 8개 호출부와 7.10이 더한 호출을 갱신한다. doc 주석 한 줄로 artifact·concept·delivery fixture 공용임을 적는다. **근거:** deferred `:289`, `:297`. **수락:** `cargo test -p ideapot-server --features test-kit --lib sse::tests` 이름 목록·결과 동일.

**e2e**

- [x] **15. e2e helper·타입 정리 — 위험 low.** (a) `support.ts::replay`의 본문을 `return replayText(page, request, JSON.stringify(body));`로 바꾼다(브라우저 안 `JSON.stringify(input.body)`와 같은 바이트. 착수 시 모든 `replay(` 호출부(약 30개 spec)가 일반 JSON 값만 넘김을 확인하고, `Date`·`undefined`·함수 등 Playwright 직렬화와 node `JSON.stringify` 결과가 다를 수 있는 값을 넘기는 호출부가 있으면 (a)를 하지 않는다). `replayText` 정의는 `replay`보다 앞으로 옮기지 않아도 된다(함수 선언 hoisting). (b) `concept-relations.spec.ts`의 지역 `candidateOf`·`keyOf`를 삭제하고 support `targetCandidate`를 import해 `candidateOf(…)` → `targetCandidate(…)`, `keyOf(c)` → `c.key`로 바꾼다(`toMatchObject`는 부분 일치라 `key` 추가 무영향, 실패 메시지 `"${kind} candidate …"` 동일). `choiceOf`는 유지. (c) `artifact-update.spec.ts`의 `Draft` 타입에 `official_version: number`를 더해 7.3 타입 오류를 없앤다(실행 코드 무변경). **근거:** deferred `:289`, `:307`, `:281`. **수락:** Playwright `--list` file/name/project 동일, 임시 `tsc --noEmit --strict`에서 baseline 대비 새 오류 0이고 `artifact-update.spec.ts:236` 오류 사라짐, 대상 spec 통과.

**기록**

- [x] **16. 해결/보류 기록 — 위험 low.** 이 계획 Implementation Notes에 1–15의 실제 파일·호출부·측정값·검증·건너뛴 항목과 이유, 7.10/7.11 교차 파일 재확인 결과를 적는다. `deferred-work.md`에 "epic-artifacts-and-handoff 7.12 refactor sweep" 절을 append해 해결한 후보와 아래 "남겨 둔 것"을 이유와 함께 남긴다. 기존 문장·다른 계획은 고치지 않는다. README에는 바뀐 경로·이름을 가리키는 설명이 없어 수정하지 않는다(착수 시 `grep`으로 재확인).

**Acceptance Criteria:**

- Given 커밋된 post-7.11 baseline, when 1–15를 적용하면, then 각 규칙(raw 검사, 초안 commit 조립, 정정 선언, 정정 접두, 본문 읽기, 공통 가시 자료, 거절 문장, web pre-check, has_uuid)의 생산 구현은 하나이고 옛 정의·alias가 없으며 외부 동작·바이트·DOM은 같다.
- Given crate별 before 측정, when 같은 feature로 after를 측정하면, then 테스트 passed/ignored 수와 이름 multiset이 같고 workspace 총수가 7.11 gate와 같으며 e2e `--list`가 같다.
- Given 전체 diff, when golden·직렬화·문구·새 allow/Value를 조사하면, then golden 변경 0, 새 `#[allow(` 0, 새 `serde_json::Value` 0이고 테스트 단정 변경은 15(b)의 호출 치환뿐이다.

## Implementation Notes

**시작 기준.** HEAD `e652015`(7.10 `69859db`·7.11 `e652015` 커밋 이후, `baseline_revision`과 같다)에서 착수했다. 7.10/7.11 커밋의 새 파일(`delivery/{compare,redelivery}.rs`, `attention/items/{artifacts,tags}.rs`, web `handoff/{compare,redelivery}.rs`)과 이동한 e2e helper를 다시 읽고 모든 항목의 심볼·호출부를 재검색했다. 사용자의 미커밋 observability 작업(`.env.example`·`.gitignore`·`Cargo.lock`·`README.md`·`docker-compose.yml`·`xtask/src/observe.rs`·`crates/server/{Cargo.toml,src/main.rs,src/otel.rs}`)은 건드리지 않았다. `cargo fmt`는 `-p ideapot-application/-wire/-web`만 돌렸고 server는 `--check`만 했다.

**측정(before = 착수 전 `-- --list`, after = 변경 후).** wire 165 이름·application 1204·web(`--features server`) 525·server `sse::tests` 43이 정렬한 이름 목록까지 같다. Playwright `--list`(좌표 정규화, 로컬 env 더미) 163 tests / 60 files 목록 같음. 임시 `tsc --noEmit --strict`(저장소 밖 `/tmp`, 커밋 없음): baseline 9줄 → 8줄, 사라진 것은 `artifact-update.spec.ts` `Property 'official_version' does not exist on type 'Draft'` 하나이고 새 오류 0(나머지는 기존 `AsymmetricMatcher` 오류).

**항목별 결과.**

1. **wire 상수.** `wire/src/delivery.rs`에 미리보기 11개(`HANDOFF_TARGET_MESSAGES`/`HANDOFF_PURPOSE_MESSAGES`는 `[&str; 3]`, `HANDOFF_NO_ITEMS`·`HANDOFF_TOO_MANY_ITEMS`·`HANDOFF_DUPLICATE_ITEM`·`HANDOFF_SELECTION_CHANGED`·`HANDOFF_TOO_LARGE`), 내보내기 4개, 전달 확인 6개, **7.10 재전달 거절 4개**를 추가했다. 재전달 문장은 export 번호가 끼어 있어 번호 앞·뒤 조각 배열(`HANDOFF_REDELIVERY_NOT_DELIVERED`/`_TARGET_DIFFERS`/`_ALREADY`는 `[&str; 2]`, `_NOT_LATEST`는 번호 둘이라 `[&str; 3]`)로 올렸다. `wire/src/concept.rs`에 `CONCEPT_SOURCE_UNAVAILABLE`/`CONCEPT_TARGET_UNAVAILABLE`. 문자열 바이트는 기존 application 정의와 같다.
2. **원문 검사 helper.** `topic_command.rs`에 `raw_line`/`raw_block`(`&str` 반환). 전환: relay `block`/`line` 삭제(`questions/reviews/statements.rs`·`client_relay.rs`), concept `block`/`line` 삭제 후 `raw_*(..).map(str::to_owned)`(`commands/links/relations.rs`), `optional_block`은 제어문자 검사 1회 → trim 후 비면 `None` → `text_block`, delivery `target`/`purpose`, `checked_kind`(`raw_line(kind, 16, KIND_MESSAGES)` 뒤 `parse`). `scope_objection.rs`·`execution.rs`의 `block`은 대상 밖으로 유지.
3. **초안 commit 조립.** `artifact_generated/commands.rs`에 `draft_batch`/`draft_event`; `revise.rs`의 `batch`·`recorded` 삭제, `generate_inner`·`update_inner`·mark가 사용. `generate_inner`에서 `next_uuid`(본문 id) → `decide_generate` → `draft_event`(`next_event_id` → `now_micros`) 순서 그대로.
4. **`Followup` enum.** `Declared(Vec<ExpectedStreamVersion>)`/`Advance(ContextAdvance)`; `follow_correction`에 `declared.clone()` 없음. `caused_advance`가 `expected = declared ++ reaction`이라 keep-first 결과·순서 같음.
5. **정정 접두.** `context_reason::ConceptCorrectionPrefix`(`Display`). `context_reason::resolve`와 `impact.rs`가 사용; 7.10 `delivery/compare.rs`의 쉼표 없는 문장은 다른 문장이라 합치지 않음.
6. **본문 helper.** `services/mod.rs`에 `body`/`optional_body`/`body_if_present`. 삭제: `impact.rs`·`official.rs`·`client_relay/read.rs`·`concept/read.rs`의 `body`/`optional_body`, `artifact_generated/handoff.rs`·`delivery/items.rs`의 `text`(호출부는 `body_if_present`). 호출부 import 갱신(`client_relay/context.rs`, `concept/targets.rs`). method형 `body`·`sharing.rs::text`는 유지.
7. **`citable_materials`.** `material_common_visible(facts, &material.registration, material.excluded())` 사용, 인자는 `&TopicAccessFacts`. `reviews.rs`의 `topic_id`(= `request.topic_id`)가 `snapshot.access.facts.topic_id`와 같다는 증거: `member_snapshot`이 `workbench_snapshot(topic_id)`를 읽고, 모든 생산 구현(`testkit/commit_memory.rs`는 `facts.topic_id == topic_id`로 찾음, PG·Turso는 `topic_id`로 select, `attention/pinned.rs`는 같은 topic만 돌려줌)이 요청한 사안의 facts만 돌려준다. 그래서 하기로 판단.
8. **web pre-check.** `command::check_original`(본문 그대로), `client_relay`·`concept.rs`·`relations.rs`가 사용, `concept.rs::check_raw` 삭제. `checked_condition`은 raw 제어문자(Control 문장) → 공백뿐이면 `Some("")` → `command::check`로 이중 검사 제거(제어문자 판정이 먼저라는 순서 유지).
9. **`burst_woke`.** `workbench.rs`·`official.rs`·`workbench.rs` 테스트 호출만 이름 변경.
10. **거절 문장.** application `delivery.rs`·`concept.rs`의 로컬 정의 삭제 후 wire 상수 사용(`delivery/commands.rs`·`bundle.rs`·`redelivery.rs`·`concept/{sources,targets}.rs`); 재전달 거절은 `format!("{before}{previous}{after}")`로 같은 한 번의 `String`. web `artifacts/handoff.rs`·`export.rs`·`records.rs`의 로컬 정의 삭제, `SERVER_TEXTS`/`EXPORT_TEXTS`/`DELIVERY_TEXTS`는 wire 상수를 나열, 재전달 판별(`redelivery_message`·`redelivered_as`·`is_branch_refusal`)은 wire 조각을 사용, `SERVER_UNAVAILABLE`은 `[CONCEPT_TARGET_UNAVAILABLE, CONCEPT_SOURCE_UNAVAILABLE]`. web 고유 문구는 유지. **리터럴 oracle 테스트(`SERVER_TEXTS` 리터럴 배열, `delivery_tests`의 문장 단정, `redelivery_tests` 문장, application `tests/*`·conformance·server `handoff_access`/`concept_access`의 리터럴 상수, e2e `redeliveryNotice`)는 그대로 둔다.** 이름이 사라진 web 단위 테스트의 상수 참조(`TARGET_EMPTY` → `HANDOFF_TARGET_MESSAGES[0]` 등)와 application `delivery.rs` 단위 테스트의 상수 이름만 새 이름으로 바꿨다.
11. **행별 복제.** `concepts`·`targets` prop은 `Rc<[ConceptWire]>`·`Rc<[LinkTargetCandidateWire]>`로 목록마다 한 번만 복사한다(`shared_concepts`). 두 목록은 비어 있으면 아무것도 복사하지 않도록 `else if let Some(..)`로 바꿨다(복사가 없던 빈 목록에서 새 복사를 만들지 않기 위함; DOM 불변). `Candidates`는 계획의 `Rc<Candidates>` 대신 **필드(`materials`·`statements`)를 `Rc<[…]>`로** 바꿨다(Plan Change Log 참조).
12. **`LoadFailure`.** `command::LoadFailure { text, retry, onretry: EventHandler<MouseEvent> }`; `concept.rs` 두 곳, `artifacts.rs` 두 곳. `artifacts/handoff.rs`는 `id: "handoff-load-error"` 속성이 있어 마크업이 달라 제외.
13. **`has_uuid`.** web `crate::test_support::has_uuid`(`#[cfg(test)]`, 36바이트 창 판정) 하나, 5개 모듈의 지역 정의 삭제. 단어 분리 + `parse_str` 변형(`handoff/tests.rs`·`delivery_tests.rs`)은 같거나 더 엄격해졌다(실패 없음). wire 두 사본은 본문이 바이트 동일해 `wire/tests/support/mod.rs`로 합쳤다(통합 테스트 대상이 아니라 이름 목록 불변).
14. **SSE fixture.** `set_artifact_membership` → `set_two_topic_membership`(본문 불변, doc 한 줄), 호출부 8개.
15. **e2e.** (a) 약 130개 `replay(` 호출부가 모두 일반 JSON 값(객체·문자열·배열·`null`, `postDataJSON()`/`JSON.parse` 결과)만 넘김을 확인하고 `replay`를 `replayText(page, request, JSON.stringify(body))`로 바꿨다. (b) 7.11이 `replayText`와 `targetCandidate`를 `support.ts`로 이미 올려 두었다(이미 해결); `concept-relations.spec.ts`의 지역 `candidateOf`·`keyOf`만 삭제(`choiceOf` 유지, `targetKey` import 제거). (c) `Draft` 타입에 `official_version: number`.
16. **기록.** 이 노트, Plan Change Log, `deferred-work.md` 7.12 절. README에는 바뀐 이름을 가리키는 설명이 없다(`grep` 0).

**건너뛴·남긴 것.** 계획 항목 중 완전히 건너뛴 것은 없다. 7.10/7.11이 새로 만든 같은 종류의 복사본은 재전달 거절 4개(항목 1·10에 포함)와 `redelivery_tests.rs`의 `has_uuid`(항목 13에 포함)뿐이었고, `handoff-delivery`/`handoff-redelivery` e2e spec 사이의 지역 locator 중복(`exportButton` 등)은 에픽 7 plan·리뷰에 기록되지 않은 후보라 `deferred-work.md`에 남겼다. e2e `replayText`·`targetCandidate`(항목 15)는 7.11이 이미 옮겨 중복 작업을 하지 않았다. domain crate는 변경 없음, golden `.hex` 변경·추가 0, 새 `#[allow(`·`serde_json::Value` 0.

**실행 기록(구현자, 모두 통과).** crate 하나씩, cargo 하나씩 실행했다.

- `cargo test -p ideapot-wire`(전체 target) + `clippy -p ideapot-wire --all-targets -D warnings`; `-- --list` 이름 목록 same.
- `cargo test -p ideapot-application`(64개 test binary 전부 `ok`, `persistence_conformance` 메모리 포함) + `clippy -p ideapot-application --all-targets -D warnings`; `-- --list` same. 메모리 conformance 보고서 before/after `cmp`는 하지 못했다(착수 전 보고서를 만들지 않음; 같은 transcript를 단정하는 conformance 테스트가 그대로 통과).
- `cargo test -p ideapot-web --features server`: 520 + 5 passed; `-- --list` same; `clippy -p ideapot-web --features server --all-targets -D warnings`; wasm `clippy -p ideapot-web --features web --target wasm32-unknown-unknown -D warnings`.
- server: `--lib sse::tests`(43) 이름 목록 same·통과, `artifact_access`·`artifact_attention_access`·`attention_access`·`concept_access`·`concept_correction_access`·`handoff_access`·`client_relay_{result_review,review,}_access`·`client_relay_{record,correction,interpretation,context}_access`·`impact_review_access`·`officialization_access` 통과(`--features test-kit`). `cargo fmt -p ideapot-server -- --check`에 sse/tests.rs diff 없음.
- workspace `clippy --workspace --all-targets --features ideapot-adapters/pg,ideapot-adapters/turso -D warnings` exit 0.
- Turso conformance `turso_persistence_conformance` 7 passed, PG conformance(`pg_persistence_conformance -- --ignored`, 127.0.0.1:55434) 1 passed.
- e2e(PG compose, README 방식 `--project-name ideapot-e2e-pg-sweep ... run --rm --build playwright`, 호스트 dx 도구 override): `artifact-prd artifact-update artifact-templates concept-meanings concept-relations concept-correction handoff-preview handoff-delivery handoff-redelivery artifact-attention topic-workbench client-relay-result-review` 37 passed, 이후 `down -v`. `--list`(163 tests / 60 files)는 before/after same, 임시 `tsc --noEmit --strict` 새 오류 0.
- 미실행: 전체 workspace `cargo test`, Turso compose e2e, RustFS/S3·local_blob·extraction 계열, xtask verify, license(오케스트레이터 gate).

## Plan Change Log

- 2026-11-16: 7.10·7.11 커밋 이후 재검증. 항목 1·10에 **7.10 재전달 거절 4개**를 포함했다. 번호가 끼는 문장이라 wire에는 번호 앞·뒤 조각 배열(`HANDOFF_REDELIVERY_*`)로 올리고 application은 `format!`, web은 `between`/`split_once`로 같은 조각을 쓴다. 문장 바이트는 같다.
- 2026-11-16: 항목 11 변경 — `Rc<Candidates>` 대신 `Candidates`의 `materials`/`statements` 필드를 `Rc<[…]>`로 바꿨다. `Rc<Candidates>`는 `Draft`·`ChangeForm`·`SourceChoices`로 이어져 record form마다 새 `Rc` 상자 할당이 필요하거나 개념 쪽 컴포넌트까지 바꿔야 한다. 필드 방식은 prop 타입이 그대로이고 새 할당이 없다. 대가로 `concept/tests.rs`의 `Candidates { .. }` fixture 4곳이 `vec![..].into()`가 되었다(단정 불변). 항목 11의 목록은 비어 있으면 복사하지 않도록 `else if let`을 썼다(DOM 불변).
- 2026-11-16: 항목 12 — `LoadFailure`의 `onretry` 타입은 계획의 `EventHandler<()>` 대신 `Recovery` 선례를 따라 `EventHandler<MouseEvent>`(원래 click 이벤트를 그대로 전달).
- 2026-11-16: 항목 15(b) — `targetCandidate`·`replayText`는 7.11이 이미 `support.ts`로 옮겼으므로 이동 없이 `concept-relations.spec.ts`의 지역 정의만 삭제했다.
- 2026-11-16: 항목 13 — wire 두 `has_uuid` 사본은 바이트 동일을 확인해 `wire/tests/support/mod.rs`로 합쳤다.

## Review Triage Log

- 독립 검토(`bmad-code-review` 변형: 동작 보존 검증; 구현자 sonnet-5.5와 다른 gpt-6.1-terra·glm-5.3-flash 경량 2개, gpt-6.1-sol edge-case, glm-5.3 blind): 동작 변경·약화된 검사·인가/replay 순서 변경·프라이버시 후퇴·약화되거나 삭제된 테스트를 찾지 못했다(작업별로 raw 제어문자→trim 순서, `draft_batch`의 expected-version 집합과 id·시계 호출 순서, `Followup` 열거형의 keep-first 결과, 상수·조각 문자열의 바이트 동일성, `body` helper의 None-vs-Err 계약, `citable_materials`의 topic 동등성, e2e `replay` 위임을 확인).
  - 수용(`deferred-work.md`에 기록): `Candidates`의 `Rc<[…]>`가 빈 목록에서도 할당(미미), 전후 memory conformance 보고서 `cmp`(기준 보고서를 만들지 못함; 대신 기존 conformance·golden·digest oracle이 변하지 않고 통과), wire 문장이 자체 한도 상수를 인용하는지·재전달 조각 재조립을 wire에서 고정하는 테스트, `has_uuid`의 crate 간 두 구현, `LoadFailure`에 handoff의 id 지원, `RelationList`/`LinkList`가 같은 데이터에서 `shared_concepts`·`Candidates`를 각각 만드는 중복, `set_two_topic_membership` doc 문구(호출 지점 4곳), `replay`의 `undefined` 방어, `has_uuid` 직접 테스트.
- 게이트: PG 163 passed(첫 실행), Turso는 `topic-workbench.spec.ts:15`(전체 suite 전용으로 기록된 flake: 90초 timeout)가 첫 두 실행에서 실패했고 단독 `--repeat-each=6`은 6/6, 3차 전체 실행은 163 passed.

## Design Notes

**근거 수집.** 7.1–7.9 plan의 Plan Change Log·Review Triage Log와 `deferred-work.md` 절 `:245-324`, 7.10 작업 트리, 7.11 계획을 읽고 모든 후보를 현재 코드에서 다시 찾았다. 7.1·7.4의 리뷰 보류는 정리 후보가 아니었고(7.4의 e2e 타입 오류만 항목 15), 7.2의 보류는 전부 성능·의미 항목이다. 7.8 Plan Change Log의 "`text()` 중복·11개 거절 문장·`citable_materials`·test-only pub fn·죽은 `ok_or`" 중 앞의 셋을 넣었다.

**남겨 둔 것(근거).**

| 후보 | 판정·근거 |
|---|---|
| web `ChoiceSelect` → 공유 `Choice`(deferred `:297`) | **보류.** `ChoiceSelect`(`relations.rs:1488-1518`)는 `selected` 속성, 고정된 stale 선택 option(`STALE_CHOICE`), keyed option, `initial`을 가지며 `Choice`(`workbench.rs:1219-1242`)는 없다. 합치면 workbench 모든 select의 DOM이 바뀌거나 flag 인자가 필요해 동작 보존이 아니다. |
| `read_handoff_candidates` 테스트 전용 `pub`(deferred `:316`) | **보류.** 숨기려면 web에 새 feature(`test-kit` 류)가 필요하다(feature 추가 금지). 7.10이 `handoff.rs`·`handoff_access.rs`를 바꾸는 중이다. |
| 후보의 죽은 `ok_or`(7.8 Change Log) | **보류.** 기록에 위치가 없고 `delivery/read.rs`는 7.10이 수정 중이다. 도달 불가 증명 없이 제거하지 않는다. |
| e2e `artifactBadgeTexts`(deferred `:271`) | **보류.** 대체(리터럴 기대값·fixture)는 e2e 단정 자체를 바꾼다. |
| concept e2e의 쓰지 않는 세 번째 계정·사안 시드(deferred `:289`) | **보류.** fixture 데이터·ledger가 달라져 동작 보존 이동이 아니다. |
| attention `linked_meaning_change` vs `ConceptImpact`(deferred `:306`) | **보류.** 의미 통합이며 `attention/items.rs`는 7.11이 바꾼다. |
| `ConceptSource` canonical 모양(deferred `:286`) | **제외.** golden 재생성 필요. |
| `ArtifactImpactWire.current_topic_version` 상향(deferred `:260`), `LinkReceipt` 보강(`:299`) | **제외.** wire 모양 변경. |
| 성능 후보(deferred `:259,262,263,264,272,287,298,316 이중 fold,323`) | **제외(지시).** records content 배치, S-06 무제한 이력, `Targets::of` 재접기, S-09 원인 이중 계산, `Artifact` wake, 인용 이중 계산(상한 판정이 바뀜), relay 이차 스캔, S-10 본문 복제(`read.rs`는 7.11이 바꿈), handoff 이중 fold. |
| method형 `body`·`sharing.rs::text`, `scope_objection`/`execution`의 `block`, trim-first 공유 검증 | **유지.** 5.11/6.10 Design Notes의 이유(필드·오류 타입 차이, 거부 범위 확대는 bugfix)가 그대로다. |
| web `text`/`text_of`/`value` field helper 4벌 | **범위 밖.** 에픽 7 plan·리뷰에 기록되지 않았다(티켓은 기록된 정리만). |
| wasm-opt Dockerfile, `ProtectedRoutes` epoch 조사(deferred `:290,322`) | **제외(지시).** 저장소 결정·조사 항목. |

**왜 crate 순서인가.** wire 상수(1)가 application(2·10)과 web(10)의 전제이고, application·web은 서로 의존하지 않는 helper만 바꾸므로 crate 하나씩 빌드·측정할 수 있다. server(14)·e2e(15)는 독립이다.

## Verification

계획 작성에서는 실행하지 않는다. 구현자는 `local://impl-rules.md` 환경·단독 cargo 규칙으로, 명령·exit·수를 run-owned 로그로 남긴다.

**Commands:**

- 착수 전/후 crate 하나씩: `cargo test -p ideapot-wire`, `-p ideapot-application`, `-p ideapot-web --features server`, `-p ideapot-server --features test-kit --lib sse::tests` 및 각 `-- --list` -- expected: before/after passed/ignored 수·이름 목록 동일(workspace `--list` 금지)
- `IDEAPOT_CONFORMANCE_REPORT=<run>/before-memory.txt cargo test -p ideapot-application --test persistence_conformance`(baseline), after 같은 명령 → `after-memory.txt` -- expected: `cmp` 동일; 끝에 PG(`DATABASE_URL=postgres://postgres:postgres@127.0.0.1:55434/postgres … --test pg_persistence_conformance -- --ignored`)·Turso conformance 통과
- `cargo test -p ideapot-server --features test-kit --test concept_access --test concept_correction_access --test artifact_access --test handoff_access --test client_relay_result_review_access` -- expected: 실패 0
- `cargo fmt --all` 후 `cargo fmt --check`; `cargo check --workspace --all-targets --features ideapot-adapters/pg,ideapot-adapters/turso`; `cargo clippy --workspace --all-targets --features ideapot-adapters/pg,ideapot-adapters/turso -- -D warnings`; `cargo clippy -p ideapot-web --features web --target wasm32-unknown-unknown -- -D warnings` -- expected: exit 0
- `npx --prefix e2e playwright test --config=e2e/playwright.config.ts --list` before/after(동일 env, 좌표 정규화) -- expected: 동일; 임시 `tsc --noEmit --strict`(kf3 방법, 커밋하지 않음) -- expected: baseline 대비 새 오류 0, `artifact-update.spec.ts` 오류 소멸
- 대상 PG compose(이미지 1회 build): `concept-meanings`, `concept-relations`, `concept-correction`, `artifact-prd`, `artifact-update`, `artifact-templates`, `artifact-impact`, `handoff-preview`, `handoff-delivery`, `handoff-redelivery`, `client-relay*`, `topic-workbench`, `officialization`, `scope-objection` -- expected: 통과
- `git diff --stat <baseline> -- crates/domain/tests/golden/ crates/wire/tests/golden/` -- expected: 빈 출력; `allow(`·`serde_json::Value` 개수 before/after 동일

**Manual checks:**

- 항목 3: `generate_inner`에서 `next_uuid` → `next_event_id` → `now_micros` 순서, 항목 4: `follow_correction`에 `declared.clone()`이 없음, 항목 10: application·web 생산 코드에 옮긴 문장 리터럴 0(`grep`), 항목 13: 지역 `fn has_uuid` 0.

**오케스트레이터:** 통합 뒤 full gate(fmt, workspace clippy(+s3/extract), `cargo test --workspace` 총수 = 7.11 gate, local_blob, s3_blob, extraction, pg_ignored, conformance 3종, xtask verify, wasm build/clippy, license)와 RustFS 포함 PG·Turso compose **전체** e2e(7.11 기준 수 동일).

## USER-DECISION DEFAULTS

정보용 기본안이다(정리 전용 엔트리라 승인 차단 항목 없음).

1. 7.12는 7.10과 7.11이 커밋된 뒤 그 커밋을 `baseline_revision`으로 착수한다. 7.10/7.11이 같은 종류의 복사본을 더 만들었으면 해당 항목에 포함하고, 형태를 바꿨으면 그 항목은 증거와 함께 건너뛴다.
2. 원문 검사 helper는 `topic_command.rs`의 `raw_line`/`raw_block`(`&str` 반환)이다. trim-first 공유 검증과 `scope_objection`/`execution`의 `block`은 바꾸지 않는다.
3. 생성 초안 commit 조립은 `commands.rs`의 `draft_batch`/`draft_event` 하나다.
4. `Followup`은 `Declared`/`Advance` 두 변형 enum이다.
5. 개념 정정 접두는 `ConceptCorrectionPrefix`(`Display`) 하나이며 7.10 비교 행 문구(쉼표 없음)와는 합치지 않는다.
6. 본문 읽기 free helper는 `services/mod.rs`의 `body`/`optional_body`/`body_if_present`이고 method형은 그대로다.
7. 공유 거절 문장은 wire `HANDOFF_*`·`CONCEPT_*_UNAVAILABLE` 상수다. 테스트의 리터럴 문장은 독립 oracle로 남긴다.
8. `relay_woke`는 `burst_woke`, `set_artifact_membership`은 `set_two_topic_membership`으로 바꾼다.
9. web 테스트 `has_uuid`는 `#[cfg(test)] crate::test_support::has_uuid` 하나(36바이트 창 판정, 기존보다 같거나 엄격), wire 테스트 두 사본은 동일할 때만 `tests/support/mod.rs`로 합친다.
10. `RelationList`/`LinkList`는 `Rc<[…]>`/`Rc<Candidates>`로 행 사이를 공유한다. `ChoiceSelect`는 합치지 않는다.
11. 읽기 실패 마크업 공용 component `LoadFailure`는 S-06·S-10(+같으면 handoff)에만 쓴다.
12. "남겨 둔 것" 표의 후보는 `deferred-work.md`에 이유와 함께 남기고 이 엔트리에서 하지 않는다.

## Auto Run Result

- status: built. 기준 revision `e652015`.
- 게이트: fmt, clippy(workspace, s3, extract), workspace test 2865 passed(변경 전과 같음), local/s3 blob, extraction, pg_ignored, conformance(memory/Turso/PG), xtask verify, wasm build/clippy, license 통과.
- e2e: PG 163 passed, Turso 163 passed(3차 실행; 앞 두 번은 `topic-workbench.spec.ts`의 기지 flake). 테스트·spec 수 변화 없음(60 spec files / 59 `existing` / 163 tests).
- 새 이벤트·golden·wire 변경 없음(동작 보존 정리).
- 리뷰: 구현자 sonnet-5.5와 다른 gpt-6.1-sol·terra, glm-5.3·flash.
- 환경: 사용자의 observability 작업(README 포함)은 커밋에서 제외했다.
