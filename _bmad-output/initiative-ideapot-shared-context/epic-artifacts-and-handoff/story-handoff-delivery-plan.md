---
title: 'S-10 전달 시점 권한 재판정과 내보낸 버전·전달 사실 기록'
type: 'feature'
ticket: '9'
created: '2026-11-08'
status: 'built'
baseline_revision: '39595a34dfee55f7d27edd93c9138fed27b53042'
route: 'full'
route_source: 'auto'
risk: 'high'
review: 'quick'
review_source: 'pinned'
lenses_ran: []
review_loop_iteration: 0
followup_review_recommended: false
context:
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-artifacts-and-handoff/epic-artifacts-and-handoff.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-artifacts-and-handoff/tickets.toml'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-artifacts-and-handoff/story-handoff-bundle-plan.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-artifacts-and-handoff/story-artifact-tracer-plan.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-client-relay/story-result-review-relay-plan.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/architecture-ideapot-shared-context/architecture-ideapot-shared-context.md'
warnings: ['oversized']
deferred: []
---

표기: 현재 working tree에서 확인한 이름은 Code Map에 "확인"으로 적었다(7.1 커밋 `2c05d2f`, 7.2 작업 중 diff 포함). 7.3–7.7 계획 이름과 7.8 `story-handoff-bundle-plan.md`의 `delivery` 모듈·`HandoffItemRef`·`HandoffExclusion`·`external_share_decision`·`AccessService::external_share`·`HandoffService`·`HandoffPreviewRequestWire`·`HandoffSelectionWire`·`HandoffPreviewWire`·`HandoffCandidatesWire`·`HandoffBundleV1`·`bundle_sha256`·`/topics/:topic_id/handoff`·`HANDOFF_KINDS`·`e2e/handoff-preview.spec.ts`는 **선행 계획 전용**이다. 이 문서가 새로 제안하는 이벤트·타입·함수·DTO·server fn·문구·spec도 모두 **계획 전용**이다. 착수 시 7.8의 실제 구현 이름을 다시 읽고, 다르면 실제 이름을 따르되 아래 보안·행동 계약을 보존하고 Implementation Notes에 이름 차이를 적는다.

<intent-contract>

## Intent

**Problem:** 7.8은 묶음을 미리보기만 하고 아무것도 기록하지 않는다. AD-14는 "전달 사실과 전달한 버전은 ledger 이벤트로 남는다"와 "AD-8 판정을 전달 시점에 적용한다"를 요구하고 D7은 미리보기와 **내보내기 직전** 각각의 재판정을, D6은 제품이 아니라 구성원이 실제 전달하고 그 사실을 따로 확인하는 것을 요구한다. 지금은 무엇이 언제 누구에 의해 어떤 버전으로 내보내졌고 실제로 외부에 전해졌는지 남길 경로가 없다.

**Approach:** 새 `delivery` 사안별 stream에 두 사실을 더한다. (1) `export_handoff` 명령은 7.8의 선택·확인과 미리보기의 `bundle_sha256`을 다시 받아, 같은 member snapshot·guard 안에서 7.8 판정 core로 권한·버전·철회·외부 공유를 다시 판정하고 재계산 해시가 같고 선택 항목이 전부 포함될 때만 `HandoffExported`(번호·버전·해시·항목·목적/대상/묶음 `ContentRef`·내보낸 사람)를 원자 기록하고 그 바이트를 돌려준다. 그렇지 않으면 typed 거부이며 아무것도 기록·노출하지 않는다. (2) 별도 `confirm_handoff_delivery` 명령은 구성원이 그 내보낸 파일을 외부 수신자에게 실제로 줬다고 진술할 때만 `HandoffDeliveryConfirmed`(전달 번호·내보내기 번호·해시·전달일·기록자)를 남긴다. 제품은 전송·전달 성공을 스스로 추정하거나 주장하지 않는다.

## Boundaries & Constraints

**Always:**

- **두 사실 분리.** "내보냄(exported)" = `HandoffExported`가 commit되어 그 응답으로 묶음 바이트가 요청 구성원의 브라우저에 전달된 것이다. 그 뒤의 `Download JSON`·`Copy JSON`은 브라우저 안 동작이며 기록하지 않는다(제품이 알 수 없음). "전달됨(delivered)" = 구성원이 `confirm_handoff_delivery`로 진술한 사실뿐이다. 내보내기 하나에 전달 확인은 최대 1건이다(대상이 묶음에 들어 있으므로 다른 대상·재전달은 새 미리보기와 새 내보내기, 7.10).
- **내보내기 명령 순서**(`topic_command.rs` 규약, 인가가 replay보다 먼저): `person` → 원문 입력 검증(7.8과 같은 대상·목적·항목 규칙과 문구, trim 전 `ideapot_wire::client_text_has_controls`; 추가로 `bundle_sha256`은 정확히 소문자 hex 64자, 모든 선택의 `confirmed == true`) → `topic_command_key(principal, "ExportHandoff", topic, command_id)`와 요청 digest → `member_snapshot`(비구성원·제거·없는 사안은 같은 `not found`) → `lookup_idempotent` replay → 같은 snapshot에서 7.8 판정 core 1회(추가 snapshot·`recheck_topic_access` 없음) → 선택 항목 중 하나라도 `Allow`가 아니거나 묶음이 없으면 `NotAllIncluded` 거부 → 크기·입력 수 한도 → 재계산 `bundle_sha256` ≠ 제출값이면 `Changed` 거부 → domain `decide_export` → 원자 commit(대상·목적·묶음 세 `ContentWrite`, 이벤트 1개, receipt). commit은 `TopicSnapshotGuard::for_topic`(`TopicSnapshotGuardScope::All`)과 topic·delivery stream 및 core가 읽은 모든 소유 stream(공식·생성 초안·concept와 근거 자료 stream)의 expected version을 선언한다. 사안 전체 guard는 snapshot과 commit 사이의 공유·철회·구성원 변경이 이미 판정한 외부 허용을 무효로 만들 수 있으므로 이 명령에 실제로 필요하다.
- **replay.** 저장 receipt는 `{ export, bundle_sha256 }`만 담는다(묶음 바이트를 receipt 테이블에 두지 않음). 현재 구성원의 replay는 같은 snapshot에서 같은 요청으로 core를 다시 돌려 전부 `Allow`이고 재계산 해시가 기록 해시와 같을 때만 `bundle_json`을 함께 돌려주고, 아니면 `bundle_json: None`과 번호·해시만 돌려준다. replay는 새 이벤트를 만들지 않는다. 제거된 구성원의 replay는 `not found`다.
- **전달 확인 명령 순서:** `person` → 원문 검증(`export ≥ 1`, `delivered_on_micros`는 UTC 자정, `acknowledged == true`) → key·digest(`"ConfirmHandoffDelivery"`) → `member_snapshot` → replay → delivery state fold → `decide_confirm_delivery`(없는 내보내기, 이미 확인됨, 미래 날짜(`SOURCE_TIME_LEEWAY_MICROS` 확인), 내보낸 날 이전 날짜 거부) → commit(topic·delivery stream expected, `topic_guard: None` — 새 외부 노출이 없고 구성원 제거는 topic stream version이 잡는다). 확인 시점에 항목 권한을 다시 판정하지 않는다: 바이트는 이미 내보내기 때 재판정을 거쳐 나갔고, 이후 철회됐다고 과거 전달 사실을 거부하면 실제 유출 기록을 숨기게 된다.
- **AD-4/AD-5/AD-7.** 이벤트에는 원문이 없다: 대상·목적·묶음 본문은 각각 version 1 `ContentRef`다. 해시는 원문이 아니다. `HandoffExported.inputs`는 묶음에 실린 본문의 입력 event id와 `ContentRef`(정렬·중복 제거)로 파생물 계보를 남긴다. envelope의 `causation_id`/`correlation_id`는 명령 key, `recorded_at`은 `ClockPort`다. 사안 version을 올리지 않는다.
- **조회.** 7.8의 후보 읽기와 **같은 snapshot**에서 기록 목록을 함께 돌려준다(새 snapshot 없음, 후보 읽기의 1+1 규칙 유지). 현재 사안 구성원 누구나 모든 내보내기·전달 행을 같은 내용으로 본다. 행은 번호·Topic v·항목 label(번호·version만, 본문 없음)·대상·목적·해시·내보낸 사람/확인한 사람 handle·시각/전달일이며 묶음 본문은 다시 내려주지 않는다. 최신 20건만, 그 이상은 개수 문장. 구성원 UUID·event id·content id 없음.
- **SSE/알림.** 새 `NotificationDecision::Delivery` → 새 `ChangeKind::Delivery`, 내용 없음, 그 사안의 현재 구성원만(live와 replay 모두 현재 접근 재판정, 기존 `AccessService` 경로). Delivery 변경은 handoff 화면의 기록 목록만 300ms debounce로 재조회하고 7.8 미리보기 배너(`HANDOFF_KINDS`)는 띄우지 않는다. attention 항목은 만들지 않는다(7.11).
- **웹 명령.** 두 명령 모두 응답 유실 가능 명령이다: 안정 컴포넌트가 정확한 retained request(같은 `command_id`·선택·해시)를 소유하고, live 갱신·Reload가 지우지 않으며, 폼 밖 복구 버튼이 같은 요청을 다시 보낸다(`crates/web/src/agreement.rs` officialize recovery 패턴). 확정 `Conflict`·`Invalid`만 명령 identity를 초기화한다. 후보·기록 재조회가 선택 폼이나 retained request의 해시를 바꾸지 않는다.
- 묶음 바이트·해시·스키마는 7.8 v1 그대로다(golden `handoff_bundle_v1.json` 무변경). 내보내기 화면 문구는 Design Notes 목록과 정확히 같다.

**Never:** 외부 endpoint·push·메일·자격 증명(D6 C), 전달 성공 추정·자동 전달 확인·"Delivered" 자동 표시, 다른 구성원 대리 확인, 전달 확인 정정·철회·삭제(회수 약속 포함), 저장된 과거 묶음의 재다운로드 경로, 부분 내보내기(일부 항목만 기록), 미리보기 없이 내보내기, 시간 기반 미리보기 만료, 쓰기·실행 권한 부여, AI 사용, attention·외부 알림, 7.10 재전달 비교·변경 표시, OQ-7 보존·실삭제 처리. `serde_json::Value`, 새 `#[allow(clippy::...)]`, 기존 golden `.hex`·`handoff_bundle_v1.json` 변경, 기존 `section[data-component="artifacts"]` 텍스트 변경을 금지한다.

## I/O & Edge-Case Matrix

| 상황 | 입력 / 상태 | 결과 |
|---|---|---|
| 정상 내보내기 | 7.8 미리보기 제외 행 0, 같은 선택·확인·해시 | `HandoffExported{export:1}` 1개, content 3개, receipt 1개; 응답에 같은 바이트·해시; topic version 불변; 다른 구성원 기록 목록에 live `Export 1 … Not recorded as delivered.` |
| 미확인/제외 포함 | 선택 중 하나 `confirmed:false` / 판정 `Excluded` | Invalid `Confirm external sharing of every chosen item before exporting.` / `Not exported: some chosen items can no longer be included. Preview again to see why.`; 기록 0 |
| 미리보기 후 변경 | 의미 정정·초안 ReviewNeeded·근거 철회·관계 철회 | 제외되면 `NotAllIncluded`, 포함이지만 바이트가 바뀌면 `Not exported: the bundle changed since your preview. Preview again before exporting.`; 이벤트·content·receipt 0 |
| snapshot–commit 경쟁 | 판정 뒤 commit 전 공유·철회·구성원 변경·topic 진행 | guard/expected `Conflict` → `Not exported: the topic changed while exporting. Preview again.`; 기록 0 |
| 권한 | 비구성원, 미리보기 후 제거된 구성원, 없는 사안 | 동일 `not found`(`Topic unavailable`), 바이트·판정 비노출 |
| 응답 유실 | 내보내기 commit 후 응답 유실 → `Retry export` | 같은 번호·해시, 바이트 재판정 통과 시 다시 표시; 이벤트 1개 |
| 유실 뒤 변경 | 응답 유실 후 근거 철회, 같은 요청 재시도 | 번호·해시만, 문구 `Recorded as export 1 earlier. The topic has changed since, so the bundle is not shown again. Preview again to export the current version.` |
| 유실 뒤 제거 | 응답 유실 후 구성원 제거, 재시도 | `not found`, 새 기록 없음 |
| 전달 확인 | 내보내기 1, 오늘 날짜, 확인 체크 | `HandoffDeliveryConfirmed{delivery:1, export:1}`; 행 `Delivered on {date} (recorded by {handle} as delivery 1).` |
| 확인 재시도 | 응답 유실 후 같은 요청 / 다른 command id 두 번째 확인 | 전달 사실 1개(replay) / Invalid `This export is already recorded as delivered.` |
| 확인 날짜 | 미래 / 내보낸 날 이전 / 없음 | `The delivery date cannot be later than today.` / `The delivery date cannot be earlier than the day of the export.` / `Enter the delivery date.` |
| 확인 대상 | 없는 번호·다른 사안 번호 | Invalid `The export changed. Reload the handoff.` |
| 제거 후 확인 replay | 확인 응답 유실 후 제거 | `not found`, 기록 1개 유지 |
| 입력 | 해시 형식 오류·대문자·63자 | Invalid `Preview the bundle again before exporting.`; 대상·목적·항목 오류는 7.8 문구 |

</intent-contract>

## Code Map

- `crates/domain/src/lib.rs` — `DomainEvent`(확인, `GeneratedArtifact(artifact::generated::GeneratedArtifactEvent)` 뒤에 새 arm), `CanonicalEncode for DomainEvent`(`enc.field("GeneratedArtifact", event)` 패턴). 7.8이 `pub mod delivery;`를 더한다(계획 전용).
- `crates/domain/src/artifact/generated/events.rs` — 확인: `GENERATED_ARTIFACT_NAMESPACE`/`generated_artifact_stream_id`(v5 namespace stream 패턴), `CanonicalEncode` 수동 구현. `decide.rs` `MAX_LINEAGE_ENTRIES = 256`.
- `crates/domain/src/client_relay/events.rs`·`decide.rs` — 확인: `ResultReviewRelayed{relayed_on_micros(UTC 자정), relayer}`, `SOURCE_TIME_LEEWAY_MICROS`; 사람이 진술한 외부 전달 사실 기록 선례.
- `crates/domain/src/access.rs` — 확인: `NotificationDecision`(마지막 `Artifact`), `notification_topic`, `notification_decision`의 `GeneratedArtifact(_)` arm, `evolve_topic_access`, 테스트 `generated_artifact_notifications_reach_current_members_of_that_topic_only`.
- `crates/application/src/services/artifact_generated/commands.rs` — 확인: 명령 prelude 선례(`person`, `topic_command_key`, `member_snapshot`, 인가 후 `lookup_idempotent`, `StoredReceipt`, `CommitBatch{topic_guard: Some(TopicSnapshotGuard::for_topic(..)), expected_versions, content_writes, idempotency}`, `observe::command`). `artifact_generated.rs` `ArtifactPorts{commit, reads, content, ids, clock}`.
- `crates/application/src/services/topic_command.rs` — 확인: `TopicCommandPorts`, `person`, `topic_command_key`, `line_problem_error`. `services/workbench.rs` — `WorkbenchError::{NotFound, Conflict, Unavailable, Invalid}`, `handle(snapshot, id)`. `services/mod.rs` — `recheck_topic_access`. `ports/persistence.rs` — `TopicSnapshotGuard`, `TopicSnapshotGuardScope::{All, MaterialGrants}`, `CommitBatch`, `workbench_topic_of`.
- `crates/application/src/services/client_relay.rs` — 확인: 비노출 명령의 `topic_guard: None` + expected versions 선례.
- 새 이벤트 접점(7.1 커밋에서 확인한 전체 목록): `crates/domain/src/{comment.rs, constitution/mod.rs, substrate/mod.rs}`, `crates/domain/tests/round_opened_golden.rs::mutant_event_bytes`, `crates/adapters/src/{event_wire.rs (event_type_name, domain_event_payload), ledger_codec.rs (reconstruct_event), legacy_identity.rs (tests), pg/topic_store.rs, turso/topic_store.rs (apply_topic_projection)}`, `crates/application/src/{ports/persistence.rs (workbench_topic_of), projections/{artifact,comment,comment_thread}.rs, services/{anchoring,round_opening}.rs, testkit/commit_memory.rs (belongs; `_ => stream_id == topic_id` fallback 앞), testkit/conformance/persistence.rs, lib.rs}`, `crates/server/src/sse/mod.rs`(`NotificationDecision → ChangeKind`), `crates/wire/src/lib.rs`(`ChangeKind`, `#[serde(other)] Unknown` 앞).
- `crates/web/src/artifacts.rs`·`routes.rs`·`live_updates`(확인), 7.8의 `crates/web/src/artifacts/handoff.rs`(계획 전용). `crates/web/Cargo.toml` web-sys features(확인: `Selection`, `Range`, `Element` 있음; `Blob`·`BlobPropertyBag`·`Url`·`HtmlAnchorElement`·`Navigator`·`Clipboard` 없음).
- 테스트 선례: `crates/application/tests/artifact_generated.rs`, `testkit/conformance/persistence/artifact_generated.rs`, `crates/server/tests/artifact_access.rs`, `crates/server/src/sse/tests.rs`, `crates/adapters/tests/event_wire.rs`, `e2e/artifact-prd.spec.ts`(응답 유실 복구), `e2e/consensus.spec.ts`, `e2e/support.ts`, `e2e/playwright.config.ts`, `README.md` `### S-10 artifacts`.

## Tasks & Acceptance

**Execution:**

- [ ] `crates/domain/src/delivery/{events,state,decide}.rs`, `delivery/mod.rs` — `DELIVERY_NAMESPACE`(새 고정 16바이트, 기존 namespace와 다름)·`delivery_stream_id(topic_id)`. `DeliveryEvent::{HandoffExported(HandoffExported), HandoffDeliveryConfirmed(HandoffDeliveryConfirmed)}`와 `topic_id()`. `HandoffExported { export: u64, topic_id, exported_by: Uuid, topic_version: u64, schema_version: u32, bundle_sha256: String, bundle: ContentRef, target: ContentRef, purpose: ContentRef, items: Vec<ExportedItem>, inputs: Vec<ExportInput> }`; `ExportedItem::{OfficialRecord{official_version, official_event_id}, ArtifactDraft{kind: GeneratedArtifactKind, version, draft_event_id}, Concept{concept, meanings: Vec<ExportedMeaning{meaning, version}>}, Relation{relation, version}}`(묶음 순서; concept·meaning·relation은 7.5/7.6 이벤트가 쓰는 **안정 식별자**이며 snapshot 한정 handle이 아님); `ExportInput { event_id: Uuid, content: Option<ContentRef> }`. `HandoffDeliveryConfirmed { delivery: u64, export: u64, export_event_id: Uuid, topic_id, bundle_sha256: String, confirmed_by: Uuid, delivered_on_micros: i64, topic_version: u64 }`. 수동 `CanonicalEncode`(키 이름순 + `event_type`). `DeliveryState { exports: Vec<ExportRecord { event_id, recorded_at_micros, exported, delivery: Option<DeliveryRecord { event_id, recorded_at_micros, confirmed }> }> }`, `evolve`, `export(n)`, `delivered_count()`. `decide_export(facts, state, ExportHandoff) -> Result<HandoffExported, DeliveryError>`(비구성원, 항목 1–32·중복, 해시 형식, `inputs ≤ MAX_EXPORT_INPUTS = 2048`, 번호 `checked_add`), `decide_confirm_delivery(facts, state, ConfirmDelivery) -> Result<HandoffDeliveryConfirmed, DeliveryError>`(Matrix 규칙; 번호는 확인 수+1). `DeliveryError::{NotMember, UnknownExport, AlreadyDelivered, DeliveredInFuture, DeliveredBeforeExport, InvalidDigest, InvalidItems, TooManyInputs, Overflow}`.
- [ ] **Exhaustive-match 체크리스트**(새 영속 이벤트, 하나도 생략 금지): `DomainEvent::Delivery(delivery::DeliveryEvent)` arm과 canonical `enc.field("Delivery", event)`; domain `comment.rs`·`constitution/mod.rs`·`substrate/mod.rs` no-op, `round_opened_golden.rs::mutant_event_bytes`; `access.rs` `notification_topic`(Some(topic)), `NotificationDecision::Delivery`, `notification_decision`(현재 구성원 ∧ 같은 사안), `evolve_topic_access`가 version·related를 바꾸지 않음(테스트); adapters `event_wire` type `"Delivery"`+payload, `ledger_codec::reconstruct_event` `"Delivery"`, `legacy_identity` 테스트 `a_handoff_export_and_delivery_carry_no_legacy_event_reference`; PG/Turso `apply_topic_projection` no-op arm과 `workbench_topic_of` 귀속; application `workbench_topic_of`, projections 세 파일·`anchoring`·`round_opening` 두 곳 no-op, `commit_memory` `belongs`에 `DomainEvent::Delivery(event) => event.topic_id() == topic_id`를 `_` 앞에; `impact.rs`·`context_reason.rs`·`attention`의 `_` fallback이 Delivery를 원인·변경으로 세지 않음을 테스트로 확인; `lib.rs` re-export; server `sse/mod.rs` `NotificationDecision::Delivery => ChangeKind::Delivery`; wire `ChangeKind::Delivery`(doc: S-10 handoff 기록만 깨움). 새 golden **두 개만**: `crates/domain/tests/golden/handoff_exported.canonical.hex`, `handoff_delivery_confirmed.canonical.hex`(새 `crates/domain/tests/delivery_events.rs`; canonical·serde round-trip). 기존 `.hex` 무변경.
- [ ] `crates/application/src/services/delivery.rs`(필요 시 `delivery/{commands,digest,records}.rs`), `application/src/lib.rs` — 7.8 `preview`의 판정·조립을 snapshot을 받는 core `judge_handoff(snapshot, viewer, selection, content) -> HandoffJudgement { rows, bundle_json, bundle_sha256, items: Vec<ExportedItem>, inputs, streams: BTreeMap<Uuid,u64> }`로 추출해 preview·export·replay가 공유한다(preview 동작·바이트 무변화). `HandoffPorts { commit, reads, content, ids, clock }`, `export_handoff(ports, principal, ExportHandoffRequest) -> HandoffExportReceipt { export, bundle_sha256, bundle_json: Option<String>, cursor }`, `confirm_handoff_delivery(ports, principal, ConfirmHandoffDeliveryRequest) -> HandoffDeliveryReceipt { delivery, cursor }`, 둘 다 `observe::command`. 후보 읽기에 같은 snapshot의 기록 목록과 대상·목적 본문 조회(행당 2회, 최대 20행)를 더한다. 오류 매핑: `NotMember → NotFound`, 결정적 거부 → 고정 `Invalid`, commit 경합 → `Conflict`.
- [ ] `crates/wire/src/delivery.rs` — `HandoffExportRequestWire { topic_id, command_id, target, purpose, items: Vec<HandoffSelectionWire>, bundle_sha256 }`, `HandoffExportReceiptWire { export, bundle_sha256, bundle_json: Option<String>, cursor }`, `HandoffDeliveryRequestWire { topic_id, command_id, export, delivered_on_micros, acknowledged }`, `HandoffDeliveryReceiptWire { delivery, cursor }`, `HandoffCandidatesWire.records: Vec<HandoffExportRecordWire { export, context_version, item_count, exported_by, exported_at_micros, target, purpose, items: Vec<String>, bundle_sha256, delivery: Option<HandoffDeliveryRecordWire { delivery, confirmed_by, delivered_on_micros }> }>`와 `records_total: u64`, `HandoffPreviewWire.exportable: bool`(선택 항목 전부 포함 ∧ 묶음 있음). 요청은 `deny_unknown_fields`. `crates/wire/tests/handoff_delivery_wire.rs`: round-trip, unknown field 거부, UUID 정규식은 `topic_id`·`command_id` 요청 필드 외 부재.
- [ ] `crates/web/src/artifacts/handoff.rs`, `crates/web/Cargo.toml`(web-sys features `Blob`, `BlobPropertyBag`, `Url`, `HtmlAnchorElement`, `Navigator`, `Clipboard`만; 새 crate 없음) — server fn `export_handoff(request)`, `confirm_handoff_delivery(request)`. 미리보기 결과 아래 내보내기 영역, 결과 영역, `section[data-component="handoff-records"]`(Design Notes 문구). 다운로드는 `bundle_json` 문자열 그대로(BOM·개행 추가 없음) `application/json` Blob, 파일명 `ideapot-handoff-export-{n}.json`. Copy는 Clipboard API, 실패 시 `pre#handoff-bundle-json` 텍스트를 선택하고 실패 문구. 두 명령의 Controller·retained request·복구 버튼(Always). live: 기존 `HANDOFF_KINDS` + `ChangeKind::Delivery`로 후보·기록 재조회(300ms debounce); 미리보기 배너는 `HANDOFF_KINDS`만. 날짜 입력은 브라우저 로컬 날짜를 UTC 자정 micros로 보내고(client relay 선례) 오늘 이후·빈 값은 사전 검사로 같은 문구.
- [ ] 테스트 — `crates/domain` 단위(decide 표 전체, state fold, canonical 키, notification); `crates/application/tests/delivery.rs`(Matrix 전체, 거부마다 이벤트·content·receipt 수 불변, snapshot 호출 1회, guard 경쟁 주입, 응답 유실·변경 뒤 replay `bundle_json: None`, 제거 뒤 replay `not found`, 두 번째 확인 `AlreadyDelivered`, 내보낸 바이트 = 직전 미리보기 바이트, 기록 목록 viewer 무관·UUID 부재); `crates/server/tests/handoff_access.rs`(HTTP 인증·비구성원·unknown field·DTO UUID 부재); `crates/server/src/sse/tests.rs`(Delivery 매핑·제거 구성원 미전송); `crates/adapters/tests/event_wire.rs`(두 이벤트 round-trip); `crates/application/src/testkit/conformance/persistence/delivery.rs`(memory·PG·Turso: 내보내기→확인, 같은 해시·transcript, commit fault rollback(content 3·event·receipt 전부 없음), guard 경합, replay, 다른 사안 격리, codec 재구성); `crates/web/src/artifacts/handoff` 문구·exportable 버튼 상태 테스트.
- [ ] `e2e/handoff-delivery.spec.ts`(새), `e2e/playwright.config.ts`(`existing` 등록), `e2e/support.ts`(새 helper `handoffExport`, `handoffRecords`만; 기존 `form`/`commit`/`ready`/`probe`/`events`/`kinds`/`noLeaks`/`reloadReflected`/`signIn`/7.8 `handoffPanel`/`handoffPreview` 재사용) — **정확히 3 tests**: (1) 두 구성원; 공식 기록·PRD 초안·concept 둘·relation 미리보기 → `Export bundle` → Playwright download 바이트·파일명·화면 해시 = 미리보기 JSON·해시, Copy(clipboard 권한 부여 후 readText 동일), probe로 `Delivery` 이벤트 정확히 1·topic version 불변, 다른 구성원 기록 live, `Record delivery`를 `route.fetch()` 후 abort로 유실 → `Retry recording the delivery` → 전달 사실 1개·두 구성원 같은 행; (2) 미확인 항목은 `Export bundle` 비활성과 안내 문구, 미리보기 후 다른 구성원의 meaning 정정 → `Changed` 거부, 근거 철회 → `NotAllIncluded` 거부, 각각 probe `Delivery` 0·noLeaks, 확인 날짜 미래 거부; (3) 내보내기 응답 유실 → 구성원 제거 → `Retry export`가 `Topic unavailable`이고 이벤트 1개 유지, 비구성원·제거 구성원의 기록·대상·목적 비노출(양성 fence 포함). 7.8 기준 **59 / 58 / stack당 153 → 60 / 59 / 156**.
- [ ] `README.md` — `### S-10 artifacts`의 외부 전달 절에 내보내기와 전달 확인(재판정 시점, 기록 내용, 다운로드·복사는 기록되지 않음, 제품은 전송·전달을 확인하지 않음, 확인은 정정·철회 불가, 권한 없음·회수 불가, 기록은 모든 현재 구성원에게 보임)과 e2e spec/test 수를 갱신한다.

**Acceptance Criteria:**

- Given 7.8 미리보기와 같은 선택·확인·해시, when 권한·버전·철회·외부 공유가 유지된 채 내보내면, then 정확히 그 바이트가 반환되고 `HandoffExported` 하나가 번호·Topic v·해시·항목 version·대상/목적/묶음 `ContentRef`·내보낸 사람과 함께 원자 기록되며 그 밖의 상태(topic version, 합의, 산출물, 개념)는 변하지 않는다.
- Given 미리보기 뒤 철회·구성원 제거·입력 변경·경쟁 commit, when 내보내면, then typed 거부이며 이벤트·content·receipt·SSE가 없고 바이트가 노출되지 않는다.
- Given 내보낸 묶음, when 구성원이 전달을 확인하면, then `HandoffDeliveryConfirmed` 하나만 남고 응답 유실 재시도는 같은 사실로 수렴하며 제거된 사용자의 replay는 거부되고 제품은 어디서도 스스로 전달했다고 표시하지 않는다.
- Given memory·PG·Turso, when 공용 conformance와 codec 검증을 돌리면, then 같은 transcript·원자성이고 새 golden은 정확히 두 개다. e2e 목표는 60 / 59 / backend stack당 156이다.

## Implementation Notes

구현 완료(7.1–7.8 커밋 `39595a3` 기준). 보안·행동 계약(`<intent-contract>`)은 그대로 보존했고, 선행 이름은 실제 코드로 다시 확인했다. 두 신규 이벤트는 7.1(`GeneratedArtifact`)·7.5(`Concept`)와 같은 체크리스트로 모든 exhaustive match에 반영했다.

**계층별 변경**
- domain: `delivery/{events,state,decide}.rs`(+`mod.rs`): `DELIVERY_NAMESPACE`·`delivery_stream_id`, `DeliveryEvent::{HandoffExported, HandoffDeliveryConfirmed}`, `ExportedItem`/`ExportedMeaning`/`ExportInput`, `DeliveryState`/`evolve`, `decide_export`/`decide_confirm_delivery`, 공용 검증 `check_exported`(결정과 fold가 같은 검증을 쓴다). `DomainEvent::Delivery`와 canonical `"Delivery"`, `comment`·`constitution`·`substrate`·`artifact/mod.rs` no-op, `round_opened_golden`, `access.rs`(`NotificationDecision::Delivery`, `notification_topic`, 단위 테스트). 새 golden은 정확히 두 개(`handoff_exported.canonical.hex`, `handoff_delivery_confirmed.canonical.hex`).
- application: `services/delivery.rs`(`HandoffPorts`, 요청·영수증 타입, `fold_delivery`, 거부 문장 상수)와 `delivery/{commands,digest,records}.rs`; `read.rs`의 preview 판정·조립을 `judge_handoff`(snapshot을 받는 free fn)로 추출해 preview·export·replay가 공유(preview 동작·바이트 무변화); `items.rs`는 `Evaluated.exported`/`inputs`를 채우고, `artifact_generated/handoff.rs`에 `official_inputs`·`draft_inputs`·`streams`; `lib.rs` re-export, `ports/persistence.rs::workbench_topic_of`, projections 세 파일·`anchoring`·`round_opening` 두 곳, `testkit/commit_memory.rs::belongs`.
- adapters: `event_wire`(type `"Delivery"`+payload), `ledger_codec::reconstruct_event`, PG/Turso `apply_topic_projection` no-op, `legacy_identity` 테스트.
- wire: `delivery.rs`에 요청/영수증/기록 DTO와 `HANDOFF_MAX_RECORDS`, `HandoffCandidatesWire.records`·`records_total`, `HandoffPreviewWire.exportable`; `ChangeKind::Delivery`. server: `sse/mod.rs` 매핑.
- web: `artifacts/handoff.rs`(server fn `export_handoff`·`confirm_handoff_delivery`, 라이브 종류 분리), `handoff/{attempt,export,records}.rs`, `Cargo.toml` web-sys feature 6개.
- 테스트: domain `delivery_events`(golden)·`delivery_decide`, application `tests/delivery_export.rs`(16)·`digest.rs` 단위(5, 독립 오라클)·conformance `persistence/delivery_export.rs`(memory·PG·Turso), wire `handoff_delivery_wire`, adapters `event_wire`·`legacy_identity`, server `handoff_access`·`sse/tests`, web `handoff/delivery_tests.rs`(24), e2e `handoff-delivery.spec.ts`(3 tests).

**실제 이름·구조로 다시 잡은 것(계획 전용 이름과의 차이)**
- e2e 수치: 계획의 60 / 59 / 156이 아니라 7.8 이후 실제 README 기준 **58 spec files / 57 existing / stack당 157 tests**(+1 spec, +4 tests; 리뷰 반영으로 4번째 test 추가). README 본문과 `playwright.config.ts`가 같은 수치다. README의 "55 baseline specifications" 문구는 7.8이 갱신하지 않은 채여서 57로 바로잡았다.
- `judge_handoff`의 반환은 계획의 `HandoffJudgement{rows,…}`가 아니라 실제 `Judgement{topic_version, included, excluded, all_allowed, bundle, items, inputs, streams}`이고 `delivery/read.rs`에 있다(7.8의 `HandoffIncludedWire`/`HandoffExcludedWire` 분리를 따른다). 후보 읽기는 실제 이름 `HandoffService::candidates_reflected`이며 같은 snapshot의 `records`(최신 20건)·`records_total`을 함께 돌려준다(후보 1+1 읽기 규칙 유지; 기록 행당 content 2회).
- **한 판정 core**: export는 7.8 preview와 같은 `judge_handoff`를 자기 `member_snapshot`에 대해 1회 돌린다(출처 폐쇄 적격성 포함: 비공통 출처 항목은 누구에게나 후보가 아니며 export에서도 `NotAllIncluded`). 판정이 `The selection changed…`로 거부하는 경우(없는 항목·비공통 출처 항목)도 export에서는 같은 `NotAllIncluded` 문장으로 통일했다(둘을 구분하는 oracle 없음).
- **마지막 freshness**: 7.8 preview는 최종 light recheck(구성원+topic version+전역 head `authorization_position`)를 유지한다. export는 recheck 대신 `TopicSnapshotGuard::for_topic`(All) + 선언된 expected version(topic, delivery, 생성·공식·concept·client relay stream과 `collected.streams`)으로 commit 시점에 보호한다. 포트가 stream별 버전을 노출하지 않아도 guard가 topic에 귀속된 모든 후속 이벤트를 잡는다.
- **replay**: 저장 receipt는 `{export, bundle_sha256}`/`{delivery}`뿐이다. 인가 뒤 replay에서 같은 snapshot의 같은 `judge_handoff`가 전부 `Allow`이고 재계산 해시가 기록 해시와 같을 때만 `bundle_json`을 돌려주고, 판정이 `Invalid`(선택이 바뀜·크기 초과)면 `None`, 읽기 실패(`Unavailable`)는 `None`으로 숨기지 않고 전파한다.
- **이벤트 모양**: 계획의 필드에 더해 domain 검증 오류 `InvalidDate`·`InvalidReference`·`InvalidSchema`·`OutOfOrder`를 추가했다(ContentRef version 1·세 본문 id 서로 다름·스키마 1·항목 번들 순서 엄격 오름차순·입력 `sort_key` 엄격 오름차순). 저장된 잘못된 delivery 이벤트(번호 어긋남, 다른 stream/사안, 확인 먼저, 두 번째 확인, 해시·event id 불일치)는 `Unavailable`이며 건너뛰지 않는다. `ExportInput`: 공식 기록 = 재계산한 lineage(`ImpactBasis` 제외), 초안 = 본문+기반 공식 event+저장 lineage, concept = concept·의미 event와 term/text + 공통 가시 자료 제목 ref(인용한 의미 event id로), relation = 현재 version event + condition + 제목 ref, topic 제목·목적을 낸 event. 정렬·중복 제거 뒤 2048 초과는 `The bundle is too large. Choose fewer items.`.
- **요청 digest**: `handoff-export-v1`/`handoff-delivery-v1` 접두 길이-prefixed 필드, 항목은 요청 순서(순서가 다르면 다른 요청), 대상·목적은 trim 후. 각 명령에 독립 오라클(손으로 쓴 바이트 배치) 단위 테스트가 있고, 같은 key·다른 입력은 `Conflict`.
- **확인 날짜**: `delivered_on_micros ≤ 0` 또는 UTC 자정이 아니면 `Enter the delivery date.`(웹은 빈 값을 사전 검사로 같은 문구). 미래 판정은 기존 `SOURCE_TIME_LEEWAY_MICROS`(24h)를 쓴다.
- **테스트 파일 위치**: 7.8의 `tests/delivery.rs`(2.5k줄)와 conformance `delivery.rs`를 건드리지 않고 `application/tests/delivery_export.rs`, `testkit/conformance/persistence/delivery_export.rs`를 새로 두었다. 두 개를 별도 파일로 둔 것은 계획과의 위치 차이다. 같은 key·다른 사안은 key에 topic이 들어 있어 Conflict가 아니라 `not found`다(테스트가 실제 동작을 고정).
- **웹**: 내보낸 바이트는 미리보기 `pre#handoff-bundle-json`을 재사용하지 않고 `pre#handoff-export-json`에 따로 둔다(미리보기가 편집으로 사라져도 Copy 실패 시 선택할 대상이 필요). 내보내기 영역은 미리보기 결과가 보일 때만 나타난다(그래서 `Preview the bundle before exporting.`은 그 사이 미리보기가 사라진 뒤 눌렀을 때만 보인다). 확인 체크박스는 네이티브 `required` 대신 `aria-required`(사전 검사 문구를 보이기 위해). 전달 확인의 `Conflict`는 계획에 문장이 없어 `The export changed. Reload the handoff.`로 매핑. 비웹(서버 렌더) 빌드에는 시계가 없으므로 `local_today`가 `9999-12-31`을 돌려주고 서버가 자기 시계로 판정한다(`SystemTime` 사용 금지 lint). 응답 유실 계열은 Retry 외에 새 시도를 막는다. 접근 상실(`not found`) 시 retained request·내보낸 바이트·기록·후보를 모두 버린다.
- 기록 행의 concept label은 계획 문구 그대로 `Concept {n} ({m} meanings)`다(m=1이어도). 기록의 handle이 없는 구성원은 UUID 대신 `a former member`.
- e2e: Copy는 `isSecureContext`일 때만 clipboard 권한 부여 후 `readText`를 비교하고, e2e 기본 URL(`http://app-e2e:8080`, 비보안)에서는 실패 문구와 선택된 텍스트를 확인한다. 한 번 실패 후 Retry 사례(테스트 3)는 candidate 읽기와 SSE를 막아 접근 상실을 관찰하지 못하게 한 뒤 제거하고 Retry를 보낸다.
- 보류: 요청당 중복 fold·`judge_handoff`의 전 항목 읽기(7.8에서 이어지는 항목), 기록 목록의 개수 문장은 `records_total`만 사용.

**검증(메인 에이전트 직접 실행, 모두 통과)**: `cargo check --workspace --all-targets --features ideapot-adapters/pg,ideapot-adapters/turso`; `cargo clippy --workspace --all-targets --features ideapot-adapters/pg,ideapot-adapters/turso -- -D warnings`; `cargo clippy -p ideapot-web --features web --target wasm32-unknown-unknown -- -D warnings`; `cargo fmt --check`; `cargo test -p ideapot-domain -p ideapot-wire`, `-p ideapot-application --lib --test delivery_export --test persistence_conformance`, `-p ideapot-adapters --test event_wire --lib`, `-p ideapot-server`(모든 target, `handoff_access`·SSE 포함), `-p ideapot-web --features server`(485); Turso·PG persistence conformance; e2e(PG compose): `handoff-delivery`(3)·`handoff-preview`(3) 6 passed, `artifact-prd`·`concept-meanings`·`topic-workbench`·`consensus`·`artifact-impact`·`invariant-impact` 14 passed. 미검증: Turso backend e2e와 전체 suite, 라이선스 gate.

## Plan Change Log

- 2026-11-10: 7.2–7.8 구현 이후 실제 코드(`delivery/{read,items,bundle}.rs`, `artifact_generated/handoff.rs`, `wire/delivery.rs`, `web/artifacts/handoff.rs`, README 수치)로 선행 이름을 다시 확인했다. 의도 계약(`<intent-contract>`)은 바꾸지 않았다.
- 2026-11-10: e2e 수치 목표를 60 / 59 / 156에서 **58 / 57 / 156**으로 정정(실제 7.8 이후 README: 57 spec files, 153 tests; 이 이야기는 spec 1개·test 3개 추가).
- 2026-11-10: 7.8 출처 폐쇄 적격성과 전역 head recheck를 반영: export는 같은 `judge_handoff`를 재사용하고 commit 보호는 사안 전체 guard + expected stream version으로 한다(위 노트). 판정 `Invalid(selection changed)`도 export에서는 `NotAllIncluded`로 통일.
- 2026-11-10: domain 오류에 `InvalidDate`·`InvalidReference`·`InvalidSchema`·`OutOfOrder` 추가, 테스트·conformance 파일을 새 이름(`delivery_export.rs`)으로 분리, 웹의 `pre#handoff-export-json` 분리와 `aria-required`, `local_today` 비웹 처리: 위 노트에 이유를 적었다.
- 2026-11-10 (리뷰 반영): e2e test 3개 -> 4개(58 / 57 / **157**). `HandoffPorts`에 `access`(replay 최종 recheck), `DeliveryError::MissingField`·`check_confirmed`, `HandoffCandidatesWire.records_unavailable`(false면 생략), 내보낸 바이트는 다음 관련 live 변경·Reload·읽기 실패에서 'Recorded as export {n} earlier' 상태로 교체, 미해결 명령 요청 저장소(`HandoffCommands`)를 route epoch 경계 위로 이동, 전달 날짜 '오늘'은 브라우저 UTC 날짜, `who()`: 현재 구성원 핸들 없음 = `a member`·구성원 아님 = `a former member`, 입력의 content/event 귀속을 실제 작성 event로 정정(분쟁 대상 본문·자료 제목).
- 리뷰 주장 반박(증거): P2 "SSE 재연결 AccessRecheck가 route subtree를 언마운트해 재시도 요청을 파괴한다"는 e2e에서 재현되지 않았다. 앱의 EventSource에 파싱 불가 `change` 프레임(reset과 같은 분기)을 직접 전달하면 핸들러는 실행됐지만(카운터 1) `[data-component=handoff]` DOM 노드가 그대로였고 미리보기·복구 UI가 유지됐다. 그래도 요청 저장소는 epoch 경계 위에 두었다(방어적; 단위 테스트 있음). `key: epoch`가 실제로 하위 트리를 교체하는지는 기존 코드의 별도 확인 항목이다.

## Review Triage Log

- 독립 검토(`bmad-code-review` thorough, 두 청크; 구현자 sonnet-5.5와 다른 gpt-6.1-sol: edge-case-hunter(A,B)·intent-alignment, glm-5.3: blind-hunter(A,B)·verification-gap).
  - 수정(P1): 내보내기 성공 뒤 출처 철회·권한 변경이 성공한 읽기로 반영되어도 화면에 JSON과 다운로드·복사가 남던 결함 — 관련 live 변경·Reload·읽기 실패 때 bytes를 "Recorded as export n earlier" 상태로 바꾼다(기록과 unknown-outcome 요청은 유지).
  - 수정(P2): 내보내기 replay가 최종 권한·위치 recheck 없이 bytes를 돌려주던 결함(recheck 추가, 변경 시 bytes 보류하고 영수증만), 공식 기록의 dispute 대상 본문이 `inputs`에 빠지던 결함과 material 제목 입력의 잘못된 event 귀속, domain 검증이 application보다 약하던 곳(의미 수 상한·ContentRef 버전·날짜·topic_version·nil id·topic 일치·`MissingField`), 기록 텍스트 누락 시 `Unavailable`과 후보 목록의 독립 로드(`records_unavailable`), replay 판정 실패 시 영수증만 반환, 문자열 비교 remap을 typed marker로, 현재 구성원 표시('a member'), 날짜 UTC 기준, 전달됨 안내 갱신, 다운로드·복사 보강, 비식별 문구, e2e 4번째 테스트(복사 stub·replay without bytes·확정 거절·실패한 읽기·자신의 알림 배너 없음).
  - 반증: SSE 재연결의 `AccessRecheck`가 `key: epoch` 하위 트리를 unmount한다는 지적(실제 EventSource로 같은 분기를 재현해도 DOM 노드와 복구가 유지됨; 방어적으로 미해결 요청을 epoch 경계 위로 올리고 e2e로 byte-identical 재시도 확인). 기존 reset 보장의 동작 여부는 `deferred-work.md`에 별도 조사로 기록.
  - 유지: 기록 행의 개념 이름 형식(계획의 문구).
  - 보류(`deferred-work.md`): 순차 content 읽기, 서버 함수 직접 호출 auth 테스트, HTTP 원본에서 클립보드 e2e.
- 게이트: 모두 통과(첫 실행).

## Design Notes

**왜 해시 재제출인가.** 묶음 바이트는 snapshot·요청의 결정적 함수(7.8)이므로 재계산 해시 동일성은 "구성원이 미리 본 것과 내보내는 것이 바이트 단위로 같다"는 가장 좁은 증명이다. 맥락 버전은 묶음에 포함되어 topic 진행도 해시를 바꾼다. 바이트에 드러나지 않는 변화(근거 철회로 초안이 `SourceUnavailable`, 공유 철회)는 판정 core가 `Excluded`로 잡고, snapshot 이후의 변화는 사안 전체 guard가 잡는다. 시간 만료는 둘 이상의 근거가 없어 두지 않는다.

**왜 재다운로드가 없나.** 미리보기도 같은 JSON을 보이므로 내보내기의 고유 의미는 기록이다. 저장 묶음은 7.10 비교와 감사를 위한 파생물이며, 과거 묶음을 나중에 내려주면 이후 철회된 내용을 재판정 없이 다시 노출한다. replay는 현재 판정이 같은 바이트를 낼 때만 바이트를 준다.

**고정 UI 문구**(`crates/web/src/artifacts/handoff.rs`): `p#handoff-export-notice` `Exporting records the target, purpose, items and SHA-256 of this bundle for every topic member to see. IdeaPot never sends it anywhere; you give it to the recipient yourself.`; 버튼 `Export bundle`, 진행 `Exporting…`; 비활성 안내 `Preview the bundle before exporting.` / `Confirm every chosen item and preview again before exporting.`; 결과 h2 `Exported`, `Exported as export {n}. Bundle SHA-256: {hex}`, 버튼 `Download JSON`, `Copy JSON`, 상태 `Copied.` / `Copy failed. The JSON is selected; copy it with your keyboard.`; `p#handoff-not-delivered` `Exported is not delivered. After you give this file to the recipient, record the delivery below.`; 거부 `Not exported: the bundle changed since your preview. Preview again before exporting.` / `Not exported: some chosen items can no longer be included. Preview again to see why.` / `Not exported: the topic changed while exporting. Preview again.` / `Confirm external sharing of every chosen item before exporting.` / `Preview the bundle again before exporting.` / `Topic unavailable`; 미확정 `The export may or may not have been recorded.` + `Retry export`; replay 무바이트 `Recorded as export {n} earlier. The topic has changed since, so the bundle is not shown again. Preview again to export the current version.`. 기록: h2 `Exports and deliveries`; 빈 상태 `No bundle has been exported yet.`; `p#handoff-records-boundary` `A delivered bundle grants no permission to write to or execute anything in this product, and delivered copies cannot be recalled.`; 행 `Export {n} — Topic v{v} — {k} items — exported by {handle} at {YYYY-MM-DD HH:MM} UTC`, `Target: {target}`, `Purpose: {purpose}`, `Items: {labels, ", "}`(label `Official record v{n}`, `{PRD|UX|Architecture|Epic|Story} draft v{n}`, `Concept {n} ({m} meanings)`, `Relation {n} v{v}`), `SHA-256: {hex}`, 상태 `Not recorded as delivered.` / `Delivered on {YYYY-MM-DD} (recorded by {handle} as delivery {d}).`; 초과 `Showing the latest 20 of {total} exports.`; 확인 폼 summary `Record the delivery of export {n}`, label `Delivered on`, checkbox `I gave exactly this exported file (SHA-256 {첫 12 hex}…) to the recipient named in its target.`, help `IdeaPot records only what you state. It does not send, track or confirm delivery itself.`, 버튼 `Record delivery`; 오류 `Enter the delivery date.` / `The delivery date cannot be later than today.` / `The delivery date cannot be earlier than the day of the export.` / `Confirm that you gave exactly this file to the recipient.` / `This export is already recorded as delivered.` / `The export changed. Reload the handoff.`; 미확정 `The delivery may or may not have been recorded.` + `Retry recording the delivery`. 시각 label은 e2e에서 정규화한다.

## Verification

구현 후 메인 검증자가 `local://impl-rules.md`의 환경·직렬 cargo 규칙으로 실행한다: `cargo check --workspace --all-targets --features ideapot-adapters/pg,ideapot-adapters/turso`(exhaustive 확인); `cargo test -p ideapot-domain`(delivery_events, access), `-p ideapot-application --test delivery`, `-p ideapot-wire --test handoff_delivery_wire --test handoff_bundle_wire`, `-p ideapot-adapters --test event_wire`, `-p ideapot-server --test handoff_access` 및 sse 단위, `-p ideapot-web`; PG·Turso persistence conformance; `cargo fmt --check`; touched crates clippy `-D warnings`; 라이선스 gate; 새 `handoff-delivery.spec.ts`와 `handoff-preview`, `artifact-prd`, `artifact-impact`, `ai-stale`, `private-revision`, `invariant-impact`, `topic-workbench`, `consensus` 회귀 및 양 backend 전체 e2e(목표 60 / 59 / 156). 명령·exit·로그와 미검증 항목을 기록한다.

## USER-DECISION DEFAULTS

1. 승인 D6 A: "내보냄"은 재판정을 통과해 `HandoffExported`가 commit되고 바이트가 요청자에게 반환된 것이며, 다운로드·복사는 기록하지 않는다. "전달됨"은 구성원이 별도로 진술한 `HandoffDeliveryConfirmed`뿐이고 제품은 전송·전달 성공을 추정하지 않는다.
2. 승인 D7 A: 내보내기는 7.8 선택·확인·`bundle_sha256` 재제출을 요구하고 같은 snapshot·사안 전체 guard에서 다시 판정한다. 선택 항목이 하나라도 제외되거나 바이트가 다르면 부분 내보내기 없이 거부한다. 시간 기반 미리보기 만료는 두지 않는다.
3. 현재 사안 구성원 누구나 내보내고, 누구나 아직 확인되지 않은 내보내기의 전달을 확인할 수 있다(기록자 handle 표시). 내보내기당 전달 확인은 1건이며 다른 대상·재전달은 새 미리보기와 새 내보내기다(7.10).
4. 전달 확인은 날짜(UTC 자정, 오늘 이후·내보낸 날 이전 불가)와 "정확히 이 파일을 줬다"는 확인만 받고, 항목 권한을 다시 판정하지 않는다. 확인의 정정·철회·삭제는 v1에 없다.
5. 기록 목록(대상·목적 텍스트 포함)은 모든 현재 사안 구성원에게 같은 내용으로 보이며 최신 20건만 표시한다. 과거 묶음 본문의 재다운로드는 없고, 응답 유실 replay는 현재 판정이 같은 바이트를 낼 때만 바이트를 다시 준다.
6. 대상·목적·묶음 본문은 ContentStore의 `ContentRef`로 보존하며 보존 기간·실삭제는 OQ-7로 남긴다.
7. SSE는 내용 없는 새 `ChangeKind::Delivery`를 현재 구성원에게만 보내고 handoff 기록만 재조회한다. attention·외부 알림은 없다(7.11 범위).
8. 한도: 항목 32(7.8), 계보 입력 2048, 묶음 2 MiB(7.8), 기록 표시 20.
9. 신규 browser spec 1개 3 tests로 7.8 기준 59 / 58 / 153에서 60 spec / 59 existing / backend stack당 156 tests를 목표로 한다.

## Auto Run Result

- status: built. 기준 revision `39595a3`.
- 게이트: fmt, clippy(workspace, s3, extract), workspace test 2757 passed, local/s3 blob, extraction, pg_ignored, conformance(memory/Turso/PG), xtask verify, wasm build/clippy, license 통과.
- e2e: PG 157 passed, Turso 157 passed. README 기준 58 spec files / 57 `existing` / 157 tests per stack.
- 새 이벤트 2개(`HandoffExported`, `HandoffDeliveryConfirmed`), 새 golden 2개(`handoff_exported`, `handoff_delivery_confirmed`), 기존 golden 변경 없음.
- 리뷰: 구현자 sonnet-5.5와 다른 gpt-6.1-sol, glm-5.3의 `bmad-code-review` thorough. 보류 항목은 `deferred-work.md`.
