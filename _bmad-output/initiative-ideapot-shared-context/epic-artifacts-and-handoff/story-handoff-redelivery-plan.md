---
title: 'S-10 전달 이후 변경 표시와 별도 재전달 확인'
type: 'feature'
ticket: '10'
created: '2026-11-08'
status: 'ready-for-dev'
baseline_revision: ''
route: 'full'
route_source: 'auto'
risk: 'high'
review: ''
review_source: ''
lenses_ran: []
review_loop_iteration: 0
followup_review_recommended: false
context:
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-artifacts-and-handoff/epic-artifacts-and-handoff.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-artifacts-and-handoff/tickets.toml'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-artifacts-and-handoff/story-handoff-bundle-plan.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-artifacts-and-handoff/story-handoff-delivery-plan.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-artifacts-and-handoff/story-artifact-impact-plan.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-artifacts-and-handoff/story-concept-correction-plan.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/architecture-ideapot-shared-context/architecture-ideapot-shared-context.md'
warnings: ['oversized']
deferred: []
---

표기: 현재 working tree에서 확인한 이름은 Code Map에 "(확인)"으로 적었다. 7.2 `artifact_generated/impact.rs::derive`·`DraftImpact`는 구현됐고 리뷰 중이다. 7.3 `DraftPartsRegenerated`·`ArtifactVersionOfficialMarked`, 7.5 `concept` 모듈·`MeaningCorrected`·`MeaningAdded`, 7.6 `RelationCorrected`·`RelationRetracted`, 7.7 `ChangeCauseKind::ConceptCorrected`·정정 원인 문장, 7.8 `delivery` 모듈·`HandoffService`·`external_share_decision`·`HandoffPreviewRequestWire`·`HandoffCandidatesWire`·`/topics/:topic_id/handoff`·`bundle_sha256`·`handoff_bundle_v1.json`은 **선행 계획 전용** 이름이다. 7.9 `story-handoff-delivery-plan.md`는 이 계획 작성 시점에 병렬 작성 중이었고, 아래 7.9 이름은 그 계획자(Plan79Delivery)가 알려 준 **계획 전용** 이름이다: `delivery_stream_id(topic_id)`, `DomainEvent::Delivery(DeliveryEvent)`, `DeliveryEvent::HandoffExported { export, topic_id, exported_by, topic_version, schema_version, bundle_sha256, bundle, target, purpose, items: Vec<ExportedItem>, inputs: Vec<ExportInput { event_id, content }> }`, `DeliveryEvent::HandoffDeliveryConfirmed { delivery, export, export_event_id, topic_id, bundle_sha256, confirmed_by, delivered_on_micros, topic_version }`(export당 최대 1개), `DeliveryState { exports: Vec<ExportRecord { event_id, recorded_at_micros, exported, delivery: Option<DeliveryRecord> }> }`, 명령 `export_handoff`(`HandoffExportRequestWire`)·`confirm_handoff_delivery`(`HandoffDeliveryRequestWire`), 기록 DTO `HandoffCandidatesWire.records: Vec<HandoffExportRecordWire>`(최신순 최대 20), `section[data-component="handoff-records"]` h2 `Exports and deliveries`, `NotificationDecision::Delivery`·`ChangeKind::Delivery`, `e2e/handoff-delivery.spec.ts`. 이 문서가 새로 제안하는 이벤트·함수·DTO 필드·문구도 모두 **계획 전용**이다. 착수 시 7.8·7.9 실제 구현을 다시 읽어 아래 행동·보안 계약을 보존한 채 이름을 맞추고 차이는 Implementation Notes에 기록한다.

<intent-contract>

## Intent

**Problem:** CAP-28은 "전달한 버전과 이후 변경이 구분"되기를 요구하지만, 7.9가 남긴 export·전달 사실은 그때의 항목·버전·입력·`bundle_sha256`만 가질 뿐 그 뒤 공식 기록 교체·재논의, 초안 새 버전·영향, 개념 정정, 관계 철회, 근거 철회를 보여 주지 않는다. 바뀐 내용을 다시 넘길 때 이전 전달과의 관계도 없어 "어느 버전이 나갔고 무엇이 달라졌는지"를 설명하지 못하거나, 반대로 제품이 외부 사본을 갱신·회수한 것처럼 보일 위험이 있다.

**Approach:** 전달 확인된 export마다 기록된 항목·version·입력과 export ledger 위치를 기준으로 현재 상태를 **매 읽기 파생 비교**(AD-5)해 S-10 handoff 화면 기록에 "Delivered version vs current"로 보이고, 외부에는 아무것도 알리지 않는다(D8). 재전달은 기존 기록을 바꾸지 않는 **새** 7.8 미리보기 → 7.9 재판정·내보내기 → 7.9 전달 확인 주기이며, 내보내기와 같은 원자 batch에 새 사실 `HandoffRedeliveryLinked` 하나로 이전 export와의 연결만 더한다.

## Boundaries & Constraints

**Always:**

- **기록된 사실과 파생 비교의 분리.** 7.9 `HandoffExported`·`HandoffDeliveryConfirmed`와 새 `HandoffRedeliveryLinked`만 ledger 사실이다. "변경됨" 여부·변경 행·원인 문장·사본 고지는 저장하지 않고 매 읽기 같은 snapshot에서 다시 계산한다. 비교 기준은 `HandoffExported.items`(안정 ID와 version: 공식 `official_version`·`official_event_id`, 초안 `kind`·`version`·`draft_event_id`, concept의 `(meaning, version)` 목록, relation `version`), `HandoffExported.inputs`, 그 export 이벤트의 snapshot 내 ledger 위치다. `bundle_sha256`은 **나간 바이트의 식별**이며 변경 감지 기준이 아니다(묶음의 `context_version` 때문에 무관한 topic 전진도 해시를 바꾼다). 비교는 `HandoffDeliveryConfirmed`가 있는 export에만 한다. 전달 확인이 없는 export는 7.9 표시 그대로 둔다.
- **항목별 변경 규칙(닫힌 목록).** `OfficialRecord{v}`: 현재 공식 version이 v보다 크면 교체, `OfficialAgreementState::UnderReconsideration`이면 재논의 중, 그 밖에 현재가 아니면 더 이상 현재 아님. `ArtifactDraft{kind,v}`: `GeneratedArtifactState`에 같은 kind의 더 큰 version이 있으면 후속 초안, v가 export 뒤 공식 표시되면(7.3) 표시 행, 7.2 `derive`의 `DraftImpact` 중 그 초안이고 `position > export 위치`인 것마다 원인·부분 행, standing `SourceUnavailable`이면 읽기 불가 행. `Concept{c, meanings}`: 기록된 각 `(meaning, version)`의 현재 version이 크면 정정 행(7.7 원인과 같은 숫자), 기록에 없던 현재 meaning은 추가 행. `Relation{r,v}`: 현재 version이 크면 정정, 철회면 철회 행. 계보: `inputs` 중 export 뒤 철회·접근 상실·본문 누락이 된 것을 항목별 **개수**로만 행에 둔다. 목록 밖의 변경은 추측하지 않고 "기록된 변경만 비교" 문구로 한계를 밝힌다.
- **재전달은 새 주기.** `Prepare a re-delivery`는 7.8 폼을 재전달 모드로 연다: 대상은 이전 export의 대상으로 고정, 목적은 이전 값으로 채워 편집 가능, 항목은 이전 항목의 **현재** version으로 미리 선택하되 확인 checkbox는 모두 해제한다(D7: 확인은 이월되지 않는다). 현재 후보가 아닌 이전 항목은 선택하지 않고 이유 행으로만 보인다. 7.8 미리보기 요청·7.9 내보내기 요청에 `redelivers: Option<u64>`(이전 export 번호)를 더하고 7.8 판정·7.9 내보내기 직전 재판정을 그대로 거친다. 미리보기는 여전히 아무것도 기록하지 않는다.
- **연결 사실.** 7.9 `export_handoff`가 `redelivers = Some(p)`를 받으면 같은 snapshot·decide에서 (1) p가 이 사안의 export이고 `HandoffDeliveryConfirmed`가 있음, (2) p를 `previous_export`로 잇는 다른 export 중 전달 확인된 것이 없음(chain head), (3) 요청 대상 텍스트가 p의 `target` content 텍스트와 바이트 동일을 검사하고, 통과하면 `HandoffExported` 바로 뒤에 `HandoffRedeliveryLinked { topic_id, topic_version, export, previous_export: p, previous_bundle_sha256, linked_by }`를 같은 원자 commit으로 붙인다. 7.9 `confirm_handoff_delivery`는 연결된 export q를 확인할 때 같은 `previous_export`를 가진 다른 export에 이미 전달 확인이 있으면 Conflict로 거부해 사슬 분기를 막는다. 두 검사 모두 7.9가 선언하는 delivery stream expected version 아래에서 하므로 경쟁은 Conflict가 된다. `redelivers`는 7.9 요청 digest에 포함되어 같은 command id·다른 값은 Conflict이고, 인가(현재 구성원)는 replay보다 먼저다.
- **이전 기록 불변.** 어떤 경로도 이전 export·전달 사실을 수정·철회·숨기지 않는다. 이전 기록의 항목·버전·SHA-256·대상·전달 표시는 재전달 뒤에도 바이트 동일하게 보이고, 연결은 `Re-delivered as Export {m}.` 파생 문장으로만 더한다.
- **사본·보존 고지(OQ-7 미결).** 모든 전달 확인 기록에 외부 미통지·회수 불가·재전달은 대체가 아님을 고정 문구로 보이고, 기록 입력이 export 뒤 철회·삭제·읽기 불가가 되면 "여기서의 철회·삭제는 이미 나간 사본에서 지우지 않으며 보존·삭제 규칙은 아직 정해지지 않았다"를 함께 보인다. 제품은 사본 삭제·만료·수신자 갱신 완료를 주장하지 않는다. 7.9가 저장한 `bundle` content의 보존·삭제도 바꾸지 않는다.
- **가시성·비용.** 기록과 비교는 7.9 기록 읽기(`HandoffCandidatesWire.records`)와 같은 범위(현재 사안 구성원; 비구성원·없는 사안·제거된 구성원은 동일 `not found`)이고 같은 full snapshot 1회 + 반환 직전 `recheck_topic_access` 1회 안에서 `current_official`, `fold_generated`, 7.2 `derive`, 7.5/7.6 concept fold, `fold_delivery`를 공유한다. 표시되는 최대 20개 기록에만 비교를 계산한다. 행에는 handle·version 숫자, 7.2/7.7이 이미 viewer별로 거른 원인 문장, 개수만 쓰며 자료 제목·본문·구성원 UUID·이벤트 ID를 넣지 않는다. live 재조회는 7.8 후보 읽기의 kinds에 `Delivery`가 포함되었는지 확인하고(없으면 더함) 300ms debounce를 유지한다.

**Never:** 외부 endpoint·메일·webhook·자동 대외 알림(D8 B), 변경 시 자동 재전달·자동 export·자동 선택·자동 확인, 이전 확인의 이월, 7.9 이벤트 필드 추가·이전 export·전달 사실의 수정·철회·삭제·숨김, 외부 사본 회수·갱신·삭제 약속, 보존 기간·실삭제 구현(OQ-7), 묶음 스키마 v1·`handoff_bundle_v1.json` 변경(재전달 묶음도 v1 그대로), 새 attention 항목·알림 묶음·S-09/S-02 표시(7.11), 대상이 다른 재전달 연결, AI 사용, 기존 golden `.hex`·기존 wire golden 수정, `serde_json::Value`, 새 `#[allow(clippy::...)]`, 비교 결과의 projection·migration·캐시.

## I/O & Edge-Case Matrix

| 상황 | 입력 / 상태 | 결과 |
|---|---|---|
| 무변경 | Export 1(공식 v2·PRD v1·Concept 1) 전달 확인 후 무관한 claim 추가 | `No recorded change to the delivered items since export.`; 이벤트 0 |
| 공식 변경 | 전달 후 공식 v2 재논의 열림, 이후 v3 공식화 | 재논의 중 `Official record v2 is under reconsideration.`, v3 뒤 `Official record v2 was replaced by official record v3.` |
| 초안 변경 | 7.2 원인(불변 조건 개정)·7.3 v2 생성 | `PRD draft v1 needs review: {7.2 원인 문장}` + `Affected part: {부분}`/`Affected part: undetermined`, `PRD draft v1 was followed by draft v2.` |
| 개념 변경 | meaning 1 v1→v2 정정, meaning 2 추가, relation 1 철회 | `Concept 1 meaning 1 was corrected from v1 to v2.`, `Concept 1 has a new meaning 2.`, `Relation 1 was retracted.` |
| 철회 | PRD 근거 자료 철회 | `Sources used by PRD draft v1 were withdrawn or can no longer be read here: 1.` + 사본 보존 고지; 자료 제목 없음 |
| 자동 없음 | 위 변경 모두 | 새 export·전달·연결 이벤트 0, 외부 호출 0, `delivery` SSE 0 |
| 재전달 | Export 1에서 `Prepare a re-delivery` → 재확인 → 미리보기 → 내보내기 → 전달 확인 | 미리보기 `Compared with Export 1`; export batch에 `HandoffExported{export:2}` + `HandoffRedeliveryLinked{export:2, previous_export:1}`; Export 2 `Re-delivers Export 1.`, Export 1 `Re-delivered as Export 2.`, Export 1 항목·SHA 불변 |
| 확인 미이월 | 재전달 모드에서 확인 없이 미리보기 | 7.8 `Not included: external sharing was not confirmed for this item.` |
| 사슬 | Export 2 전달 확인 후 Export 1에서 재전달 | Invalid `Export 1 was already re-delivered as Export 2. Start from the latest delivery.` |
| 미전달 | 전달 확인 없는 Export 3을 `redelivers` | Invalid `Export 3 can't be re-delivered because its delivery was never recorded.` |
| 분기 경쟁 | 1을 잇는 Export 2·3, 2 전달 확인 뒤 3 전달 확인 | 3은 Conflict `Export 1 was already re-delivered by another export. Reload the handoff.`; 전달 확인 1개 |
| 대상 | 재전달 요청 대상이 이전과 다름 | Invalid `A re-delivery goes to the same external target as Export {n}. Start a new handoff for a different target.` |
| 응답 유실 | 연결된 export 성공 후 응답 유실, 같은 요청 재시도 | 기존 receipt; `HandoffRedeliveryLinked` 1개 |
| 권한 | 비구성원·제거된 구성원(재시도 replay 포함) | 동일 `not found`, replay 거부, 비교 행 비노출 |

</intent-contract>

## Code Map

- `crates/application/src/services/artifact_generated/impact.rs` — `pub(crate) fn derive(snapshot, generated, reconsiderations, causes) -> Vec<DraftImpact>`, `DraftImpact { draft, part, event_id, reconsideration, row, cause, position }`(확인; `row`/`cause`/`position`은 private). 비교에는 `position`과 원인 문장 해석을 `pub(crate)` 접근자로 노출만 한다.
- `crates/application/src/services/artifact_generated.rs` — private `fold_generated`(확인), `artifact_generated/read.rs` `ArtifactService`(확인). `crates/domain/src/artifact/generated/{events,state}.rs` — `GeneratedArtifactKind`, `DraftSection`, `DraftRecord`, `GeneratedArtifactState`, `GeneratedArtifactEvent::DraftGenerated`(확인; 7.3 이벤트는 계획 전용). `crates/wire/src/artifact.rs` — `DraftStandingWire::{Current, ReviewNeeded, SourceUnavailable}`(확인).
- `crates/application/src/services/official.rs` — `pub(crate) current_official`(확인). `reconsideration.rs` — `OfficialAgreementState::{Current, UnderReconsideration{..}, ..}`(확인). `context_reason.rs` — `pub(crate) causes_since`(확인); 7.7 `concept_correction_source`(계획 전용).
- `crates/application/src/services/mod.rs` — `recheck_topic_access`(확인); `topic_command.rs` — `member_snapshot`(확인); `ports/persistence.rs` — `TopicSnapshotGuardScope`(확인).
- `crates/domain/src/access.rs` — `NotificationDecision`(확인; `Delivery` 변형은 7.9 계획 전용). `crates/wire/src/lib.rs` — `ChangeKind`(확인; `Delivery`는 7.9 계획 전용).
- 7.9 표면(계획 전용): `crates/domain/src/delivery/{events,state,decide}.rs`, `crates/application/src/services/delivery.rs`(`export_handoff`·`confirm_handoff_delivery`, 후보·기록 읽기), `crates/wire/src/delivery.rs`, `crates/web/src/artifacts/handoff.rs`(`handoff-records` section, export·전달 controller).
- 새 이벤트 체크리스트 원천: 7.1 커밋 `2c05d2f`가 `DraftGenerated` 하나로 건드린 파일(확인): `adapters/src/{event_wire,ledger_codec,legacy_identity}.rs`, `adapters/src/{pg,turso}/topic_store.rs`, `adapters/tests/event_wire.rs`, `application/src/ports/persistence.rs`, `application/src/projections/{artifact,comment,comment_thread}.rs`, `services/{anchoring,round_opening}.rs`, `testkit/commit_memory.rs`, `testkit/conformance/persistence.rs`, `domain/src/{access,comment,lib}.rs`, `domain/src/{constitution,substrate}/mod.rs`, `domain/tests/round_opened_golden.rs`, `server/src/sse/{mod,tests}.rs`, `application/tests/notifications.rs`. 7.9가 `DomainEvent::Delivery` 중첩으로 이 목록을 이미 처리하므로 7.10은 내부 `DeliveryEvent` match와 `_ =>` fallback을 확인한다.
- e2e: `e2e/support.ts`(`settledTopicText`, `noLeaks`, `probe`, `kinds`, `form`, `ready` 확인; 7.8 `handoffPanel`/`handoffPreview`·7.9 helper 계획 전용), `e2e/playwright.config.ts`(`existing` testMatch), `e2e/artifact-prd.spec.ts`(`route.fetch()` 후 abort 선례). `README.md` `### S-10 artifacts`(확인, 2443행).

## Tasks & Acceptance

**Execution:**

- [ ] `crates/domain/src/delivery/{events,state,decide}.rs` — `DeliveryEvent::HandoffRedeliveryLinked(HandoffRedeliveryLinked { topic_id, topic_version, export: u64, previous_export: u64, previous_bundle_sha256: String, linked_by: Uuid })`를 7.9 열거형 **끝**에 추가하고 canonical(map 필드 이름순)을 구현한다. `DeliveryState`의 `ExportRecord`에 `previous_export: Option<u64>`와 역방향 `successors`를 fold한다(7.9 이벤트 바이트 불변). 순수 판정 `decide_redelivery_link(&DeliveryState, RedeliveryLink { previous_export, export, target_matches }) -> Result<.., RedeliveryError::{Missing, NotDelivered, NotLatest { by }, TargetDiffers}>`와 7.9 전달 확인 decide에 `RedeliveryError::AlreadyRedelivered`를 더한다. `previous_export < export`, 같은 사안, `previous_bundle_sha256`이 p의 기록 SHA와 같음을 검증한다.
- [ ] `crates/domain/tests/golden/delivery_handoff_redelivery_linked.canonical.hex`(새 파일만)와 domain 테스트 — 연결 판정 표 전체, 분기 거부, 연결 후 fold에서 이전 export·전달 필드 불변.
- [ ] 새 변형 exhaustive-match 체크리스트 — `DeliveryEvent` 내부 match 전부, `commit_memory` `belongs`·`_ =>` fallback, `workbench_topic_of`, PG/Turso `topic_store` 사안 귀속, `event_wire` serde·재구성, `ledger_codec`, `legacy_identity`(가능하면 7.9의 `Delivery` arm이 그대로 덮는지 확인), `NotificationDecision::Delivery`(내용 없는 사안 변경, live·replay 모두 현재 구성원 재판정), SSE `ChangeKind::Delivery` 재사용(새 kind 없음). `adapters/tests/event_wire.rs`·`server/src/sse/tests.rs`·`application/tests/notifications.rs`에 새 변형 사례를 더한다.
- [ ] `crates/application/src/services/delivery.rs`(필요 시 `delivery/compare.rs`) — 순수 `pub(crate) fn delivered_changes(snapshot, &DeliveryState, current official, &GeneratedArtifactState, &[DraftImpact], concept fold, reconsiderations) -> BTreeMap<u64 /*export*/, DeliveredComparison>`; Always의 닫힌 규칙과 순서(공식 → 초안 kind 순 PRD·UX·Architecture·Epic·Story → concept → relation → 계보 개수; 같은 항목 안은 ledger 위치 순)를 구현한다. viewer 무관 구조와 viewer별 문장 해석 단계를 나눠 7.11이 그대로 호출하게 한다. 후보·기록 읽기에 비교·`redelivers`·successor를 싣고, 7.8 preview에 `redelivers`가 있으면 같은 snapshot에서 head·대상 검사, `Compared with Export {n}` 행, 동일 해시 판정을 더한다. `export_handoff`에 연결 판정과 `HandoffRedeliveryLinked` 추가, `confirm_handoff_delivery`에 분기 거부를 더한다(prelude 순서 불변: 사람 → 원문 검증 → `member_snapshot`·인가 → replay → decide → commit). 대상 비교는 p의 `target` content를 같은 `ContentStorePort`에서 읽어 trim 전 원문 바이트로 한다(읽기 실패는 `TargetDiffers`가 아니라 기존 7.9 Unavailable 처리).
- [ ] `crates/application/src/services/artifact_generated/impact.rs` — `DraftImpact`의 `position`과 원인 문장 해석을 `pub(crate)` 접근자로 노출(동작·순서 불변, 7.2 테스트 그대로 통과).
- [ ] `crates/wire/src/delivery.rs` — `HandoffPreviewRequestWire`·`HandoffExportRequestWire`에 `#[serde(default)] redelivers: Option<u64>`(기존 요청 바이트 유효). `HandoffExportRecordWire` 끝에 `redelivers: Option<u64>`, `redelivered_as: Vec<HandoffSuccessorWire { export, delivered: bool }>`, `comparison: Option<HandoffComparisonWire { changes: Vec<HandoffChangeWire { item_title, text, part: Option<String> }>, withdrawn_sources: bool }>`를 `skip_serializing_if`(None/빈 Vec)로 추가해 7.9 fixture·wire golden 바이트를 바꾸지 않는다. preview 결과 끝에 같은 규칙으로 `redelivery: Option<HandoffRedeliveryPreviewWire { previous_export, rows: Vec<String>, identical: bool }>`. UUID·자료 제목 없음.
- [ ] `crates/web/src/artifacts/handoff.rs` — `handoff-records`의 전달 확인된 기록마다 h3 `Delivered version vs current` 블록과 Design Notes 고정 문구, chain head이고 전달 확인된 기록에만 `Prepare a re-delivery`, 재전달 모드 폼(대상 읽기 전용, 확인 해제, `Cancel re-delivery`), 미리보기의 `Compared with Export {n}`. export는 7.9 안정 controller를 그대로 쓰고 retained request에 `redelivers`를 포함해 Reload·live 갱신이 이를 바꾸지 않게 한다(재전달 모드 상태도 controller가 소유). 변경 목록은 `ul`, 고지는 `p` 텍스트, 색상 단독 구분 금지. 착수 시 handoff page 전체 텍스트 캡처 spec이 있으면 새 블록의 로딩 상태를 `settledTopicText` 규칙으로 기다리게 한다.
- [ ] 테스트 — `crates/application/tests/delivery.rs`(확장): I/O 표 전체, 변경 규칙 각 arm, export 위치 이전 원인 제외, 무관 변경의 무변경, viewer별 7.2/7.7 문장 필터, 재전달 전후 이전 기록 DTO 바이트 동일, 자동 이벤트 0, snapshot 1회·recheck 1회 계수. `crates/server/tests/handoff_access.rs`(확장): 비구성원·제거 구성원 `not found`, 제거 후 연결 export replay 거부, DTO/DOM UUID 부재. `crates/application/src/testkit/conformance/persistence/delivery.rs`(확장): memory·PG·Turso에서 연결 export 원자성(fault 시 export·link·content·receipt 모두 rollback), 응답 유실 재시도 link 1개, 분기 Conflict, 같은 비교 결과. `crates/web/src/artifacts/handoff` tests: 문구·버튼 노출 조건·retained `redelivers`.
- [ ] `e2e/handoff-redelivery.spec.ts`, `e2e/support.ts`, `e2e/playwright.config.ts` — `existing` testMatch 등록, **정확히 3 tests**: (1) 공식·PRD·concept·relation export·전달 확인 후 meaning 정정·relation 철회·PRD v2·공식 재논의 → Export 1 변경 행 정확 문구, 외부 미통지·회수 불가 고지, `kinds`에 새 `delivery` 없음, export/전달 이벤트 수 불변, 다른 구성원도 같은 행; (2) 재전달: 미리 선택·확인 해제 확인, 확인 후 `Compared with Export 1`, export 응답 유실(`route.fetch()` 후 abort) → 폼 밖 7.9 재시도 → 전달 확인 → Export 2 `Re-delivers Export 1.`·Export 1 `Re-delivered as Export 2.`, Export 1 핵심 블록 텍스트(항목·SHA·전달 표시)가 재전달 전과 같음, Export 1 재전달 버튼 없음; (3) 전달 후 PRD 근거 자료 철회 → 철회·사본 보존 고지와 자료 제목 부재(`noLeaks`, 양성 fence 포함), 재전달 미리보기에서 PRD `Unavailable` 제외, 구성원 제거 후 `Topic unavailable`. 새 helper는 `handoffRecord(page, n)` 하나만 `support.ts`에 둔다. 7.9 기준 **60 / 59 / stack당 156 → 61 / 60 / 159**.
- [ ] `README.md` — `### S-10 artifacts`의 외부 전달 절에 전달 후 비교 규칙, 자동 알림·자동 재전달 없음, 재전달 연결과 이전 기록 불변, 사본 회수 불가·OQ-7 미결 고지, e2e spec/test 수를 갱신한다.

**Acceptance Criteria:**

- Given 전달 확인된 Export 1, when 공식·초안·개념·관계·근거가 바뀌면, then 다음 S-10 읽기에서 Export 1은 기록된 항목·버전·SHA를 그대로 보이고 그 아래 닫힌 규칙의 변경 행과 고지가 보이며, 어떤 export·전달·연결 이벤트나 외부 호출도 생기지 않는다.
- Given 재전달 모드, when 구성원이 항목을 다시 확인하고 미리보기·내보내기·전달 확인을 마치면, then 새 export·전달 확인 각 하나와 연결 사실 하나만 생기고 이전 기록은 바이트·표시 모두 불변이며 두 기록이 서로의 번호와 바뀐 이유를 가리킨다.
- Given memory·PG·Turso, when 공용 conformance를 돌리면, then 연결 원자성·재시도 단일성·분기 거부·같은 비교가 확인되고 새 golden은 `delivery_handoff_redelivery_linked.canonical.hex` 하나뿐이다. e2e 목표는 61 / 60 / backend stack당 159다.

## Implementation Notes

## Plan Change Log

## Review Triage Log

## Design Notes

**왜 연결만 사실인가.** AD-14는 전달 사실과 전달 버전을 ledger에 남기라고 하고 AD-5는 파생 비교를 저장하지 말라고 한다. "무엇이 바뀌었는가"는 ledger와 기록된 항목·입력에서 언제든 재현되므로 사실이 아니다. "이 export가 저 전달을 다시 보낸 것"은 사람의 선택이고 대상 문자열 일치로 추론할 수 없으므로 사실이다. 7.9 `HandoffExported`에 필드를 더하면 7.9 canonical golden을 바꿔야 하므로 별도 변형으로 같은 batch에 둔다(Plan79Delivery 확인: 7.9 이벤트에는 연결 필드가 없다).

**고정 UI 문구** (`crates/web/src/artifacts/handoff.rs`; `{Kind}` = `PRD|UX|Architecture|Epic|Story`, `{title}`은 7.8 후보 제목 규칙):

- 블록 h3 `Delivered version vs current`; `p.handoff-compare-scope` `Only recorded changes to the delivered items are compared.`
- 무변경 `No recorded change to the delivered items since export.`; 변경 머리 `Changed since delivery. The recipient still has the delivered version.`
- 행 `Official record v{n} was replaced by official record v{m}.` / `Official record v{n} is under reconsideration.` / `Official record v{n} is no longer current.` / `{Kind} draft v{n} was followed by draft v{m}.` / `{Kind} draft v{n} was marked as an official-marked artifact after delivery.` / `{Kind} draft v{n} needs review: {cause}` + `Affected part: {heading}` 또는 `Affected part: undetermined` / `{Kind} draft v{n} can no longer be read here.` / `Concept {c} meaning {m} was corrected from v{p} to v{q}.` / `Concept {c} has a new meaning {m}.` / `Relation {r} was corrected from v{p} to v{q}.` / `Relation {r} was retracted.` / `Sources used by {title} were withdrawn or can no longer be read here: {k}.`
- 항상 `p.handoff-no-recall` `IdeaPot did not notify anyone outside and cannot recall, change or delete copies already given outside. A re-delivery adds a new copy; it does not replace earlier ones.`
- 계보 철회 행이 있을 때 `p.handoff-copies-kept` `Withdrawing or deleting something here does not remove it from copies already given outside. How long records are kept and how they are deleted is not decided yet.`
- 사슬 `Re-delivers Export {n}.` / `Re-delivered as Export {m}.` / `A re-delivery was exported as Export {m}; its delivery is not recorded yet.`
- 버튼 `Prepare a re-delivery`, `Cancel re-delivery`; `p#handoff-redelivery` `Re-delivery of Export {n} to the same external target. Choose and confirm every item again; nothing carries over from the earlier confirmation.`; 이전 항목 중 현재 후보 아님 `Delivered before but not available now: {title}`
- 미리보기 h2 `Compared with Export {n}`, 행 `Delivered: {old title} → Now: {new title}` / `Delivered: {title} → Not included` / `New: {title}` / `Unchanged: {title}`; 동일 해시 `This bundle is identical to the one delivered as Export {n}.`
- 오류 `Export {n} can't be re-delivered because its delivery was never recorded.` / `Export {n} was already re-delivered as Export {m}. Start from the latest delivery.` / `A re-delivery goes to the same external target as Export {n}. Start a new handoff for a different target.` / `Export {n} was already re-delivered by another export. Reload the handoff.`; 없는 번호는 7.8 `The selection changed. Reload the handoff and choose again.`

**7.10이 7.11에 남기는 것.** 7.10은 S-10 handoff 화면 안 표시만 한다. 7.11은 `delivered_changes`를 그대로 호출해 현재 권한 있는 관련 구성원의 attention 항목·이유·S-10 링크, 알림 묶음 설정, live/replay 대상 판정, S-09/S-02 연결을 만든다. 7.10은 attention 항목 종류·`AttentionCategoryWire` 변형·알림 문구를 추가하지 않는다.

## Verification

구현 후 메인 검증자가 `local://impl-rules.md`의 환경·직렬 cargo 규칙으로 실행한다: `cargo check --workspace --all-targets --features ideapot-adapters/pg,ideapot-adapters/turso`; `cargo test -p ideapot-domain`(delivery·golden), `-p ideapot-application`(delivery·artifact_generated·notifications), `-p ideapot-adapters --test event_wire`, `-p ideapot-server --test handoff_access`, `-p ideapot-server` sse tests, `-p ideapot-web`; PG·Turso persistence conformance; `cargo fmt --check`; touched crates clippy `-D warnings`; 새 `handoff-redelivery.spec.ts`와 `handoff-preview`, `handoff-delivery`, `artifact-prd`, `artifact-impact`, `ai-stale`, `private-revision`, `invariant-impact`, `topic-workbench`, `consensus` 회귀 및 양 backend 전체 e2e(목표 61 / 60 / 159). 명령·exit·로그와 미검증 항목을 기록한다.

## USER-DECISION DEFAULTS

1. 전달 뒤 변경은 저장하지 않는 파생 비교다. 기준은 7.9 `HandoffExported`의 기록된 항목·version·입력과 export ledger 위치이며 `bundle_sha256`은 식별용일 뿐 변경 판정에 쓰지 않는다. 비교는 전달 확인된 export에만 보인다.
2. 비교 대상 변경은 닫힌 목록(공식 교체·재논의·현재 아님, 초안 후속 version·공식 표시·7.2 영향·읽기 불가, meaning 정정·추가, relation 정정·철회, 기록 입력 철회 개수)뿐이며 그 밖은 "기록된 변경만 비교" 문구로 한계를 밝힌다.
3. 변경 알림은 S-10 handoff 화면 안 표시뿐이다. 외부 통지·자동 재전달은 없고 attention·알림 묶음은 7.11이 `delivered_changes`를 재사용해 만든다.
4. 재전달은 새 7.8 미리보기 → 7.9 재판정·내보내기 → 7.9 전달 확인이다. 이전 항목은 현재 version으로 미리 선택하되 외부 공유 확인은 전부 다시 받는다.
5. 재전달 대상은 이전 export 대상과 바이트 동일해야 한다. 다른 대상은 새 전달로 시작한다. 목적은 편집할 수 있다.
6. 연결은 새 변형 `HandoffRedeliveryLinked` 하나로 export와 같은 원자 batch에 기록한다. 7.9 이벤트는 바꾸지 않고 이전 기록은 수정·철회·숨김 없이 그대로 보이며 연결은 파생 문장으로만 표시한다.
7. 사슬은 선형이다. 전달 확인된 최신 기록에서만 재전달할 수 있고 같은 이전 export를 잇는 두 번째 전달 확인은 Conflict다. 전달 확인되지 않은 export는 재전달 대상이 아니다.
8. 재전달 묶음도 스키마 v1 그대로이며 이전 전달 정보를 묶음에 넣지 않는다. 동일 해시면 고지만 하고 내보내기는 막지 않는다.
9. OQ-7 미결 동안 UI는 외부 사본을 회수·변경·삭제할 수 없고 여기서의 철회·삭제가 사본에 미치지 않으며 보존·삭제 규칙이 아직 정해지지 않았다고만 말한다. 보존 기간·실삭제는 구현하지 않는다.
10. 기록·비교·재전달 권한은 7.9와 같은 현재 사안 구성원 전체다.
11. 신규 browser spec 1개 3 tests로 7.9 기준 60 / 59 / 156에서 61 spec / 60 existing / backend stack당 159 tests를 목표로 한다.
