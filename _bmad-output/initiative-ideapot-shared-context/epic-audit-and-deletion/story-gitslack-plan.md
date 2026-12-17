---
title: '8.4 웹·Git·Slack에서 가져온 자료에도 삭제 추적을 적용한다'
type: 'feature'
ticket: '4'
created: '2026-12-17'
status: 'done'
baseline_revision: '11aae812f7ff114d82ab06413f1bf7afe41148af'
route: 'full'
route_source: 'auto'
risk: 'medium'
review: 'thorough'
review_source: 'pinned'
lenses_ran: ['blind-hunter','edge-case-hunter','verification-gap','intent-alignment']
review_loop_iteration: 0
followup_review_recommended: false
context:
  - '{project-root}/CONVENTIONS.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-audit-and-deletion/tickets.toml'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-audit-and-deletion/story-untitled-plan.md'
warnings: ['oversized']
deferred: []
---

<intent-contract>

## Intent

**Problem:** 8.3까지의 삭제 요청은 connector 자료(웹·Git·Slack)를 `DeletionUnsupported`로 거절한다. 그래서 connector 자료의 정규화 본문과 검토 버전은 요청 자체가 없고, 새로고침이 찾아 두었지만 채택하지 않은 관찰 본문(`MaterialUpstreamChanged`)은 제거 대상 목록에 없다. 요청이 가능해져도 새로고침·채택·다시 가져오기·버전 비교가 요청 뒤에 새 본문을 기록하거나 지워진 본문을 읽어 되살릴 수 있고, 원격 삭제·접근 상실·철회가 로컬 삭제 요청과 섞여 읽힐 수 있다.

**Approach:** 요청 지원을 connector 자료까지 넓히되 권한은 8.1 그대로 둔다. 8.3의 제거 대상 읽기 모델에 connector 전용 종류(정규화 본문, 미채택 관찰 본문)를 더하고, 인용 파생물은 기존 connector 계보 계산으로 본문 없는 ID 목록에 연결한다. 요청 뒤 connector 새로고침·채택·다시 가져오기·버전 비교와 attention 항목은 원격에 닿거나 본문을 읽기 전에 거절한다. 원격 삭제·접근 상실·복원·철회는 요청과 별개의 사실이라 차단과 목록을 바꾸지 않는다. 선행: 8.3, 11.5, 11.8, 11.9.

## Boundaries & Constraints

**Always:**

- **권한 불변:** 요청 권한은 8.1·8.3 그대로(등록자와 그 토픽의 지속된 관리자, 자료를 볼 수 있어야 함). 읽기·철회·접근 상실 권한으로 넓히지 않는다. connector 자료는 등록자 전용이므로 공유받은 관리자만 새로 요청할 수 있다. 채널만 넓힌다.
- **제거 대상은 기록된 것만:** 요청 이벤트(원인 ID와 자료 버전)에서 출발해 connector 자료의 모든 버전 정규화 본문, 그 버전의 출처 표지·대화 범위 라벨·등록 시 제목·위치, 채택 여부와 무관한 모든 관찰 본문과 그 표지를 종류별 대상으로 낸다. 목록은 읽을 때 원장에서 계산하며 저장하지 않는다. "제거됨"이나 확인 상태는 만들지 않는다(8.5·8.8).
- **인용 파생물은 ID만:** 이 자료를 인용하거나 그 위에 선 주장·반론·논쟁·개념·관계·연결·결정 문구는 `connector_lineage`와 같은 판정으로 본문 없는 ID 목록에 연결한다. 이는 구성원이 쓴 기록이므로 막지도 제거 대상에 넣지도 않는다(8.3 경계). 자료를 읽을 수 있는 사람에게만 보인다.
- **요청은 원격과 무관:** 요청은 fetch 포트를 부르지 않고 원격 원본에 아무것도 하지 않는다. 요청 뒤 원격이 바뀌거나 사라지거나 다시 보여도 차단·목록·파생물은 그대로다. 접근 상실·복원·철회는 별개의 사실로 남고 `text_blocked`를 풀거나 만들지 않는다.
- **fail-closed:** 요청 뒤 새로고침·채택·다시 가져오기·버전 비교는 등록자라도 fetch·본문 읽기·쓰기 이전에 거절한다. 요청이 진행 중인 새로고침·채택과 겹치면 자료 stream 버전 확인으로 `Conflict`가 된다(기존 메커니즘). 이미 읽혀 나간 바이트는 회수하지 않는다.
- **비공개:** 다른 구성원의 Only-me 본문은 목록·진행 행·attention·응답 바이트 어디에도 새로 실리지 않는다. 대상과 파생물의 `visible_to`는 자료를 읽을 수 있는 사람에게만 보인다.

**Never:** 실제 삭제·본문 제거·백업 재적용(8.5–8.7), 완료·"삭제됨" 표시나 판정(8.8·8.9), 외부 전달 회수, 새 삭제 권한·역할, 새 ledger 이벤트·필드·migration·recovery tag, 주장·반론·결정 문구 차단·제거, 원격 원본 수정·삭제 시도, Teams, 새 인덱스·캐시.

## I/O & Edge-Case Matrix

| 상태 | 동작 | 기대 결과 |
|---|---|---|
| 웹 문서 M(v1, 채택한 v2, 채택하지 않은 관찰 v3), 무관한 connector 자료 U | 등록자가 M 삭제 요청 | 접수. 대상은 M의 v1·v2 정규화 본문과 v3 관찰 본문(표지 포함)이고 U는 없음. M 읽기는 진행 상태만 |
| 요청 뒤 원격 문서가 다시 바뀜 | 등록자 새로고침 | 거절. fetch·credential 읽기·이벤트·content 쓰기 0, 새 관찰 없음 |
| 요청 뒤 채택 가능했던 관찰이 있음 | 채택·비교·다시 가져오기 | 거절, 새 버전·새 본문 없음 |
| 요청 뒤 원격에서 문서가 사라지거나 접근이 막힘 | 새로고침·수동 접근 상실 보고·복원·철회 | 새로고침 거절. 보고·복원·철회는 기록되어도 차단과 대상 목록 그대로 |
| 접근 상실이나 철회가 먼저 기록된 M | 요청 | 접수(철회는 삭제가 아님). 이후 복원이 차단을 풀지 않음 |
| Git(추적 브랜치의 새 커밋 관찰) · Slack(새 대화 관찰) | 같은 요청 | 웹과 같은 대상 종류, 같은 거절. 대화 범위 라벨도 대상 |
| M을 인용한 주장·반론이 있음 | 요청·읽기 | 주장은 그대로 읽히고 막히지 않음. 파생물 ID 목록에는 있고 자료를 읽을 수 없는 구성원에게는 안 보임 |
| 새로고침이 fetch 중일 때 요청 commit | 새로고침 commit | `Conflict`, 새 관찰 없음 |
| 등록자도 관리자도 아닌 구성원·비구성원 | 요청 | 8.1과 같은 거절, 쓰기 0 |
| 같은 명령 재전송 | 요청 | 첫 결과, 두 번째 쓰기 없음 |

</intent-contract>

## Code Map

기준은 baseline `11aae81`이다. `RemovalKind::OnlineNormalizedText` 등은 설계다.

- `crates/domain/src/source.rs` `decide_request_deletion`, `SourceError::DeletionUnsupported`(변형·메시지·`connector.is_some()` 거절) -- connector 거절을 없애고 변형을 지운다. `crates/domain/tests/material_deletion.rs`(~170–215)가 slack 거절을 단언한다: 접수로 바꾼다.
- `crates/application/src/services/workbench.rs`: `MaterialRefs`(250–), `deletion_supported`(327)·`deletion_requestable_by`·`administrators_for`·`deletion_administrators`(1390–1420)가 `connector.is_none()`을 본다 → 제거. `Fold::from_snapshot`의 `MaterialUpstreamChanged` 팔(~700–770)은 최신 `pending_upstream`만 남기고 `MaterialRevised`·같은 본문 관찰이 그것을 지운다: 모든 관찰(본문·표지·비교 버전·이벤트)을 `MaterialRefs`의 새 목록에 남긴다.
- `crates/application/src/services/ai_impact.rs` `deleted_originals` -- 모델 입력에 실릴 수 있는 콘텐츠 id 집합. 새 관찰 본문·표지, 버전별 표지·대화 라벨을 더한다(connector는 `ai_excluded`라 현재 AI 출력에 못 들어가지만 같은 정의를 쓴다).
- `crates/application/src/services/deletion_targets.rs` -- `RemovalKind`(닫힌 enum; 새 변형은 `OnlineNormalizedText`, `ObservedUpstreamText`), `RemovalTargets::trace`의 버전 루프(현재 attachment·offline·else→`OriginalText`), `lib.rs:298` 재노출, 테스트 `crates/application/tests/deletion_dependents.rs`와 `testkit/conformance/persistence/material_deletion.rs` `read_dependents`의 `describe`.
- `crates/application/src/services/connector_lineage.rs` `ConnectorLineage::of`(모든 connector 자료를 한 집합으로 계산) -- 자료 집합을 인자로 받는 `of_materials`로 나누고 `of`는 그것을 부른다. 파생 집합 접근자를 더한다.
- `crates/application/src/services/connector/refresh.rs` `refresh_inner`(393–), `adopt_inner`(744–), `connector.rs` `import_again_inner`(831–), `connector/diff.rs` `compare_inner`(430–) -- 등록자 판정·`malformed`·철회 검사 다음, fetch·본문 읽기·scope 읽기 이전에 `text_blocked`면 `material_unavailable()`. 멱등 replay는 기존대로 그 앞이다(저장된 영수증은 본문이 없다).
- `crates/application/src/services/attention/items/connector.rs` `connector_items` -- S-05가 막힌 자료에 online 행을 그리지 않으므로 `text_blocked`는 항목이 없다.
- `crates/application/src/services/material_deletion.rs`(문서 주석 3행·`authorize`), `workbench.rs` 주석 -- connector 대기 문구 갱신.
- 테스트 선례: `crates/application/tests/{connector_refresh,git_versions,conversation_material,material_deletion,deletion_dependents}.rs`(harness: `World`, `Recording`, `append_observation`), `testkit/connector_stub.rs`(`seed_connector_material`·`seed_git_material`·`seed_slack_material`), `testkit/conformance/persistence/material_deletion.rs`+`persistence.rs`, `crates/server/tests/material_deletion_access.rs`(~719–751이 connector 거절을 단언), `crates/web/src/i18n/{en,ko}.rs` `DeleteMaterialImpact`.

## Tasks & Acceptance

**구현 에이전트는 파일을 편집만 한다(CONVENTIONS `Delegated edits`): cargo·컴파일러·포매터·테스트를 실행하지 않는다. 각 batch를 마치면 바꾼 파일과 새 테스트 이름을 보고하고 멈춘다. 오케스트레이터가 컴파일·테스트한 뒤 다음 batch를 지시한다.**

1. [x] **요청 범위와 요청 뒤 거절.** `domain/src/source.rs`(connector 거절·`DeletionUnsupported` 삭제, 문서 주석), `domain/tests/material_deletion.rs`(connector 접수로 갱신), `workbench.rs`(`deletion_supported` 삭제와 호출부 단순화, 모든 관찰을 `MaterialRefs`에 기록), `ai_impact.rs`(`deleted_originals`에 관찰·표지·라벨), `connector/{refresh,diff}.rs`·`connector.rs`(요청 뒤 거절), `attention/items/connector.rs`, `material_deletion.rs` 주석. **Gate:** domain·application 컴파일, clippy.
2. [x] **제거 대상과 인용 파생물.** `deletion_targets.rs`(`OnlineNormalizedText`·`ObservedUpstreamText`, 표지·범위 라벨을 해당 버전 content에, 관찰마다 대상 하나, 인용 파생물 ID 목록과 `derivatives_visible_to`), `connector_lineage.rs`(`of_materials`와 접근자), `lib.rs` 재노출, 기존 테스트·conformance `describe`의 새 변형. **Gate:** application 컴파일, clippy.
3. [x] **테스트.** `application/tests/deletion_connectors.rs`(새): 위 I/O 행 전부를 웹·Git·Slack로(요청 전후 fetch 수, 새로고침·채택·가져오기·비교 거절, 원격 상실·복원·철회와의 구분, 파생물, 경합 Conflict, 권한, 재전송), `testkit/conformance/persistence/material_deletion.rs`에 `online_copies` 시나리오(memory·PG·Turso 같은 transcript), `server/tests/material_deletion_access.rs`의 connector 거절 단언을 접수와 읽기 차단으로, 필요한 `deletion_dependents.rs` 단언. **Gate:** 지정 테스트, 세 backend 지정 케이스.
4. [x] **문구와 문서.** connector 자료에 맞게 어긋나는 문구가 있으면 `i18n` en/ko와 README를 고친다(없으면 바꾸지 않는다). `deferred-work.md`에 8.5·8.8 인계(이 목록의 파생물은 막지도 지우지도 않음, 원격 무변화)를 더한다.

**Acceptance Criteria:**

- **AC1 (이전 버전과 관찰 본문): Given** 웹·Git·Slack 자료 각각이 두 버전과 채택하지 않은 관찰 본문 하나를 가진다. **When** 등록자가 삭제를 요청한다. **Then** 모든 버전의 정규화 본문과 관찰 본문이 요청 원인 ID와 함께 제거 대상에 있고 무관한 connector 자료는 없으며 읽기는 진행 상태만 보인다.
- **AC2 (새 사본 차단): Given** 요청이 끝났다. **When** 원격 문서를 바꾸고 새로고침·채택·다시 가져오기·버전 비교를 시도한다. **Then** 모두 거절되고 fetch·본문 읽기·쓰기가 없으며 재시도 뒤에도 대상 목록과 차단은 그대로다.
- **AC3 (원격과 구분): Given** 요청이 끝났다. **When** 원격이 사라지거나 접근 상실·복원·철회가 기록된다. **Then** 차단과 목록은 변하지 않고, 요청은 fetch 포트를 한 번도 부르지 않는다. 접근 상실·철회가 먼저인 자료의 요청은 접수된다.
- **AC4 (인용 파생물): Given** 자료를 인용한 주장·반론이 있다. **When** 요청한다. **Then** 그것들은 ID만으로 파생물 목록에 오르고 읽기는 막히지 않으며, 자료를 읽을 수 없는 구성원에게는 목록이 비어 있다.
- **AC5 (범위): Given** 등록자도 관리자도 아닌 구성원이나 비구성원. **When** 요청한다. **Then** 8.1과 같이 거절되고 쓰기가 없다. 파일·오프라인·직접 입력의 8.3 동작은 그대로다.

## Implementation Notes

- Batch 1: `decide_request_deletion` accepts connector materials and `SourceError::DeletionUnsupported` is gone; `MaterialRefs::deletion_supported` is gone, so the right to ask is the registrant's or a persisted administrator's for every channel (a connector import is registrant-only, so an administrator needs a share that lets them read it). `Fold` keeps every `MaterialUpstreamChanged` of the material in `MaterialRefs::observations` (`pending_upstream` forgets one when a revision or a same-text observation clears it, but each stored body stays a copy); `connector_marks` names the stored source text of a version (marker, Git reference name, conversation scope and label). `deleted_originals` uses both. After the registrant, malformed and withdrawal judgments, and before any scope, address, fetch or body read, refresh, adopt, import again and compare answer `ONLINE_MATERIAL_UNAVAILABLE` when `text_blocked()`; a replay of a stored receipt stays before them. `connector_items` skips a blocked material (S-05 draws only its progress row).
- Batch 2: `RemovalKind::{OnlineNormalizedText, ObservedUpstreamText}`: one target per connector version (title, location and first marker with version 1) and one per observation (body and marker, readable by the registrant only). `Derivatives` (ids of claims, objections, disputes, concepts, relations, links, wordings) comes from `ConnectorLineage::of_materials` for the one material and is shown through `derivatives_visible_to` to members who can read it; it is never part of `targets()`, never blocked or removed here. It is empty for any channel but a connector so 8.3 readings do not change.
- Batch 3: `crates/application/tests/deletion_connectors.rs` (web, Git, Slack), conformance scenario `online_copies`, domain and server tests that asserted the refusal now assert acceptance and the progress read.
- Batch 4: `deferred-work.md` 8.4 hand-off. The S-05 deletion copy is unchanged (it is accurate for a connector import; the sentence that says the remote original is untouched belongs to the 8.9 screen).
- Known limits: no e2e spec (the fake host contracts are exercised through the service and server tests); a request overlapping a refresh is `Conflict` by the material stream fence, an adoption or import again goes through the same fence; `deleted_originals` covers connector text that no AI output can carry today (connector materials are `ai_excluded`), so a later data-processing opt-in inherits the definition.

## Plan Change Log

## Review Triage Log

### 2026-12-17 — Review pass
- verdicts: 22 findings — high 0, medium 4, low 15, false 3, maybe-false 0 (intent-alignment lens: descriptive, not counted)
- findings:
  - `[low]` `[reject]` Request goes live before the connector wording exists (blind) — the existing copy ("nobody can open, share, cite or reuse this text … claims written from it are not removed") is accurate for an import; the sentence that says the remote original is untouched belongs to the 8.9 screen and is recorded for it in `deferred-work.md`.
  - `[false]` `[reject]` Conformance "not listed" check may pass vacuously (blind) — the mask is exactly `seed_connector_material`'s content-id derivation (`0x5eed… | material << 8 | n`), so an unrelated import's target would equal it; the full-content check also lives in `deletion_connectors.rs` against the ids read from the other import's stream.
  - `[low]` `[patch]` Observations pushed before the validity check, with a stream/topic guard that left a mismatched record's stored body unlisted (blind, edge, gap) — patched: `Fold` pushes every observation naming the material unconditionally (each stored body is a copy whether or not the record is consistent).
  - `[low]` `[patch]` Overlapping adoption/import-again race claimed, only refresh tested (blind) — patched: the `deferred-work.md` sentence says refresh is pinned by a test and the others share the same stream fence; the claim is no longer wider than the evidence.
  - `[medium]` `[patch]` No test for the attention suppression (blind, gap) — added `a_requested_deletion_takes_every_connector_item_away` (registrant and recipient items exist from an access loss, none after the request, an unrequested import keeps its item); verified to fail with the `text_blocked` skip removed.
  - `[low]` `[patch]` Extended `deleted_originals` untested (blind, gap) — added the unit test `a_requested_import_names_every_version_mark_observation_and_stream_event`. The definition covers text no AI output can carry today (connector materials are `ai_excluded`); kept so a later data-processing opt-in inherits one definition.
  - `[low]` `[patch]` Order of refusals only partly pinned (blind) — added `a_member_who_may_not_refresh_gets_that_sentence_and_a_withdrawn_import_stays_withdrawn` (not-registrant sentence before the unavailable error on all four paths, Withdrawn error before the block).
  - `[low]` `[reject]` Conformance thinner than the in-memory suite (blind) — Git and Slack marks are a pure function of the ledger events and run on three channels in `deletion_connectors.rs`; the cross-backend scenario pins that the same ledger gives the same list.
  - `[low]` `[reject]` Plan checkboxes and "refused until 8.4" mentions in earlier plans (blind) — earlier plans are records of their own time; this plan's tasks are checked at finalization.
  - `[low]` `[reject]` `Derivatives` public fields, static empty value, repeated accessors (blind) — the type is ids-only by its fields' types, `Default` is not `const` so the static is what a `&` return needs, and an accessor list per set mirrors the existing `contains_*` style.
  - `[low]` `[reject]` Lineage computed for viewers who never see it (blind) — one topic scan per trace, only for a connector material and only on the trace (a rare read for 8.5/8.8), not a request path.
  - `[false]` `[reject]` Missing blank line before new doc comments in `workbench.rs` (blind) — cosmetic, `cargo fmt --check` passes.
  - `[low]` `[patch]` Stored upstream body of a mismatched stream/topic record never listed (edge) — same root cause and fix as the observation guard above.
  - `[false]` `[reject]` A version with both an attachment and a connector source drops marks (edge) — an online material has no attachment by the registration invariant (`connector_is_consistent`, `InvalidConnectorSource`), so the state cannot occur.
  - `[low]` `[reject]` Claim recordings that once cited the import are not in `Derivatives` (edge) — a citation a later review dropped no longer derives, by the same rule `connector_lineage` documents for every consumer.
  - `[low]` `[reject]` `ObservationRefs` has no event id (edge, low confidence) — a target is keyed by its compared version and stored content ids; an id would add surface nothing reads.
  - `[medium]` `[patch]` Observed bodies registrant-only for a recipient who can read the import is unpinned (gap) — added `observed_bodies_stay_the_registrants_even_for_a_recipient_who_can_read_the_import` on Web, Git and Slack; verified to fail with `readers` widened to the material's readers.
  - `[medium]` `[patch]` Only `Derivatives.claims` asserted (gap) — added `every_kind_of_record_resting_on_the_import_is_listed_under_its_own_field_and_only_for_it` (objection, dispute, concept, relation, link, wording for M and for an unrelated U, every field compared whole, no id shared between kinds); verified to fail with each of four field swaps.
  - `[medium]` `[patch]` Attention suppression untested (gap) — same finding and fix as the attention row above.
  - `[low]` `[patch]` Workbench flags for a connector import never checked (gap) — added `the_workbench_offers_the_request_on_an_import_and_then_shows_only_its_progress` (`can_request_deletion` true before; row absent and id in `pending_deletions` after).
  - `[low]` `[patch]` Observations before the validity check behave differently from `pending_upstream` (gap, other) — same root cause and fix as the first patched row.
  - `[low]` `[patch]` `deleted_originals` extension unreachable and untested (gap, other) — same finding and fix as the `deleted_originals` row.
- Intent-alignment lens: descriptive. It reads the diff as the request-and-trace reading with blocking of every new-copy path; the divergences it names are by design: no bytes are erased (8.5), remote neutrality is shown as no call on any fetch port (the port has only fetch methods), derivatives are listed by id but neither blocked nor removed (8.3 boundary), the S-05 text for a connector import waits for the 8.9 screen.

## Auto Run Result

**Done.**
- **Scope:** deletion requests are accepted for web, Git and Slack imports with authority unchanged (registrant, or a persisted administrator who can read the import). The request never calls a fetch port.
- **Tracking:** `RemovalTargets` lists every version's normalized text with its source marks and every observation of the source, adopted or not (`OnlineNormalizedText`, `ObservedUpstreamText`; observed bodies registrant-only), and links the records that cite or rest on the import as ids only (`Derivatives`, visible to readers of the import, never blocked or removed). No confirmation state exists (8.5, 8.8).
- **Blocking:** after a request, refresh, adopt, import again and compare answer `ONLINE_MATERIAL_UNAVAILABLE` before any fetch, scope read or body read; a request overlapping a refresh is `Conflict`; attention drops the import's connector items. Remote deletion, access loss, restoration and withdrawal are separate facts that neither lift nor add to the block or the list.
- **Files changed:** `domain/src/source.rs`; application `services/{workbench,ai_impact,deletion_targets,connector_lineage,material_deletion}.rs`, `services/connector.rs`, `services/connector/{refresh,diff}.rs`, `services/attention/items/connector.rs`, `lib.rs`; `wire/src/workbench.rs` (comments); tests `application/tests/deletion_connectors.rs` (new), `connector_attention.rs`, conformance `online_copies`, `domain/tests/material_deletion.rs`, `server/tests/material_deletion_access.rs`; `deferred-work.md` (8.4 hand-off).
- **Review breakdown:** 12 patch rows (4 medium, 8 low), grouped into 7 entries: the observation guard, the adoption-race sentence, and test additions for attention, shared-recipient visibility, every derivative field, workbench flags, refusal order and `deleted_originals`; deferred 0; rejected 10 rows (3 false, 7 low) with reasons in the log.
- **Follow-up review recommended:** false (no high patched; the medium patches are tests, three of them verified to fail against a removed or widened production line).
- **Verification (after last edit, `RUST_LOG=warn`, logs under `/tmp/b84`):** `cargo fmt --all -- --check` exit 0; `cargo clippy -p ideapot-application -p ideapot-adapters --features ideapot-adapters/pg --all-targets -- -D warnings` exit 0 (the wider `-p ideapot-domain -p ideapot-server -p ideapot-web` run before the last test-only edits also exit 0); `cargo test -p ideapot-application --test deletion_connectors --test connector_attention --test material_deletion --test deletion_dependents` exit 0; `cargo xtask verify` exit 0 (ALL GUARDS PASSED). Before the last test-only edit: `cargo test -p ideapot-application -p ideapot-domain -p ideapot-wire --no-fail-fast` exit 0 (2785 passed, 0 failed); `cargo test -p ideapot-adapters --features pg --test pg_persistence_conformance material_deletion -- --ignored` (Docker PostgreSQL) exit 0; `cargo test -p ideapot-adapters --features turso --test turso_persistence_conformance material_deletion` exit 0; `cargo test -p ideapot-server --test material_deletion_access` exit 0. Mutation checks (production line removed or widened, new test fails): attention skip, observed-body readers, four `Derivatives` field swaps.
- **Residual risks:** no e2e spec or browser run (the fake host contracts are covered through the service, conformance and server tests); the S-05 deletion text does not say the remote original is untouched (8.9); an adoption or import again overlapping a request relies on the same stream fence as refresh but has no overlap test; `deleted_originals` covers connector text no AI output can carry today.

## Design Notes

**관찰 본문은 채택과 별개의 사본이다.** 채택은 관찰 본문을 새 `ContentRef`로 다시 쓰므로 채택된 관찰의 원래 본문도 저장소에 남는다. 접근자가 최신 `pending_upstream`만 보면 이전 관찰이 목록에서 빠지므로, 요청 대상은 원장의 모든 관찰 이벤트에서 모은다.

**차단은 이미 `text_blocked`다.** 읽기·공유·인용·AI 입력은 `MaterialRefs::excluded`가 막는다. connector 쪽에 새로 필요한 것은 그 판정을 거치지 않고 본문을 읽거나 쓰는 네 경로(새로고침·채택·다시 가져오기·비교)와 attention뿐이다.

## Verification

A8에 따라 원래 종료 코드·run-owned 로그를 남긴다.

- `cargo test -p ideapot-domain --test material_deletion`; `cargo test -p ideapot-application --test deletion_connectors --test deletion_dependents --test material_deletion --test connector_refresh --test git_versions --test conversation_material --test connector_version_diff --test connector_attention`.
- `cargo test -p ideapot-application --test persistence_conformance material_deletion`; `cargo test -p ideapot-adapters --features turso --test turso_persistence_conformance material_deletion`; PG는 `--features pg --test pg_persistence_conformance material_deletion`(가능할 때); `cargo test -p ideapot-server --test material_deletion_access`.
- `cargo fmt --all -- --check`; clippy(`-D warnings`, adapters `pg`); 끝으로 `cargo xtask verify`.
