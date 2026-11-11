---
title: '산출물·개념·전달 변경 attention과 알림'
type: 'feature'
ticket: '11'
created: '2026-11-08'
status: 'built'
baseline_revision: '69859dbc41147c5645cea81150b0a4725c71def8'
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
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-artifacts-and-handoff/story-artifact-impact-plan.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-artifacts-and-handoff/story-artifact-update-plan.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-artifacts-and-handoff/story-concept-correction-plan.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-artifacts-and-handoff/story-handoff-delivery-plan.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-artifacts-and-handoff/story-handoff-redelivery-plan.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-facilitation-depth/story-attention-list-plan.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-client-relay/story-relay-summary-attention-plan.md'
warnings: ['oversized']
deferred: []
---

표기: Code Map의 "(확인)"은 현재 working tree(7.1 커밋 + 7.2 작업 트리)에서 확인한 이름이다. 7.3 `DraftPartsRegenerated`, 7.4 `GeneratedArtifactKind`의 PRD 외 변형, 7.5 concept fold·`Route::Concepts`, 7.7 `ChangeCauseKind::ConceptCorrected`·`derive`의 개념 정정 입력·`ChangeKind::Concept` attention 구독, 7.8 `/topics/:topic_id/handoff`·`HANDOFF_KINDS`, 7.9 `DomainEvent::Delivery(DeliveryEvent)`·`HandoffExported`·`HandoffDeliveryConfirmed`·`DeliveryState`·`fold_delivery`·`NotificationDecision::Delivery`·`ChangeKind::Delivery`·`section[data-component="handoff-records"]`·7.9 항목 label, 7.10 `HandoffRedeliveryLinked`·`ExportRecord.previous_export`/`successors`·`delivered_changes`·`DeliveredComparison`·`handoffRecord(page, n)`은 **선행 계획 전용** 이름이다. 이 문서가 새로 제안하는 이름(`[P11]`)도 계획 전용이다. 착수 시 실제 구현 이름을 따르되 아래 행동·보안 계약은 바꾸지 않고 차이를 Implementation Notes에 적는다.

<intent-contract>

## Intent

**Problem:** 7.2·7.7은 산출물 초안의 부분 재검토 필요를, 7.10은 전달된 버전과 현재의 차이를 S-09/S-10 화면 안에만 보인다. 7.9의 내보내기 뒤 전달 미확인도 handoff 기록에만 있다. 관련 구성원은 해당 화면을 열지 않으면 산출물이 낡았거나 외부에 넘긴 맥락이 바뀌었음을 모르고, D8(A)이 외부 통지 대신 약속한 "제품 안 attention"이 없다.

**Approach:** 새 이벤트·저장 없이 4.7 `AttentionService`의 사안별 snapshot s0 위에서 세 항목 종류를 순수 파생한다(AD-5): 관련 구성원에게 최신 초안의 재검토 필요(`artifact_draft_review_needed`), 관련 구성원과 그 전달의 담당자(내보낸 사람·전달 확인한 사람)에게 전달 후 변경(`delivered_version_changed`), 내보낸 사람에게 전달 미확인(`delivery_confirmation_pending`). 판정은 S-10이 쓰는 7.2 `derive`·standing과 7.10 `delivered_changes`를 그대로 호출하고, 범주는 기존 `ChangesAffectingMe`라 기존 개인 알림 묶음 설정(즉시/하루 요약)이 그대로 적용된다. 링크는 새 화면 값 둘로 S-10 초안과 handoff 기록을 연다. SSE·알림 결정은 기존 내용 없는 `artifact`·`delivery`를 재사용한다.

## Boundaries & Constraints

**Always:**

- **읽기 계약(4.7 그대로).** 항목은 매 읽기 s0에서 계산하고 저장하지 않는다. `read_topic_once`의 snapshot 수(s0 1 + s2 접근 재확인 1)와 하위 읽기 수는 늘지 않는다. s0에 `DomainEvent::GeneratedArtifact(_)`가 있을 때만 `fold_generated`·`current_official`·`collect`·`causes_since`·7.2 `derive`를, `DomainEvent::Delivery(_)`가 있을 때만 `fold_delivery`·7.5 concept fold·7.10 `delivered_changes`를 계산한다(`derive` 결과는 두 종류가 공유, 한 번만). 판정 함수는 `ClockPort`를 받지 않는다(시그니처로 고정). 시계는 기존처럼 `read_at_micros`와 하루 요약 창에만 쓴다. 판정 오류는 `client_relay_items` 선례처럼 그 사안 읽기 오류로 전파한다(빈 목록으로 위장하지 않음).
- **K-A `artifact_draft_review_needed`.** 대상 초안: 종류(`GeneratedArtifactKind`, 7.4 순서 PRD·UX·Architecture·Epic·Story)마다 **최신** 초안 하나. 조건: 그 초안의 standing이 S-10과 같은 판정으로 `ReviewNeeded`이다. 이를 위해 `ArtifactService::standing`의 판정을 공용 `pub(super) async fn standing_of(content, record, current_event, collected, recomputed) -> (DraftStandingWire, Option<String>)`[P11]로 옮겨 S-10과 attention이 같이 쓴다(사본 금지, S-10 바이트 불변). `SourceUnavailable`·`Current`면 항목 없음. 받는 사람: s0 기준 현재 구성원이면서 현재 관련 구성원(`facts.related`). 원인 행위자도 제외하지 않는다(산출물 영향은 행위자도 예상하지 못한 결과다). 끝남: 같은 종류의 더 새 초안(7.1 생성·7.3 부분 갱신)이 생김, standing이 `Current`/`SourceUnavailable`이 됨, 관련 해제, 구성원 제거. 7.3 공식 표시·재논의 닫힘·읽음 표시는 끝내지 않는다(7.2: 닫힘은 재검토 완료가 아님). key: (kind, topic, 초안 `DraftRecord.event_id`, 그 초안의 `DraftImpact` 중 ledger 위치가 가장 늦은 `event_id`, 없으면 초안 event id). 새 원인은 새 key(다시 Unread). since: 그 revision event의 s0 `recorded_at`.
- **K-D `delivered_version_changed`.** 대상: 7.10 사슬의 head(전달 확인이 있고, 그것을 `previous_export`로 잇는 export 중 전달 확인된 것이 없음)인 export마다 하나. 조건: 7.10 `delivered_changes`의 그 export 비교가 변경 항목을 하나 이상 가짐. 받는 사람: 현재 구성원이면서 (현재 관련 구성원 ∪ 그 export의 `exported_by` ∪ 그 전달 확인의 `confirmed_by`). 끝남: 재전달 export가 전달 확인되어 head가 바뀜, 받는 사람 조건 상실, 제거. 비교 결과는 단조라 그 밖에는 남고 읽음으로만 정리한다. key: (kind, topic, head export event id, 비교 행 중 원천 event가 있는 가장 늦은 것의 event id, 없으면 export event id). since: 그 event의 `recorded_at`. 7.10 `DeliveredComparison`에 viewer 무관 구조 접근자 `changed_items() -> 7.9 항목 label 목록(7.10 순서)`와 `latest_change() -> Option<Uuid>`[P11]가 없으면 `pub(crate)`로만 더한다(비교 규칙·순서 불변).
- **K-P `delivery_confirmation_pending`.** 대상: 전달 확인이 없는 export. 받는 사람: 그 export의 `exported_by`가 viewer이고 현재 구성원. 끝남: 그 export의 전달 확인(누가 하든), 같은 `previous_export`를 가진 다른 export가 전달 확인되어 7.10 규칙상 더는 확인할 수 없음, 제거. key: (kind, topic, export event id, export event id). since: export `recorded_at`. 시간 경과·기한·재알림은 없다.
- **개념 정정(7.7).** 주장·결정에 닿는 정정은 7.7이 재사용한 기존 `claim_review_needed`(새 사유)·`understanding_outdated`·`reconsideration_open`·`execution_judgment_requested`가 그대로 덮는다. 이 엔트리는 그 판정·key·문구를 바꾸지 않는다. 개념 정정이 초안 부분에 닿으면(7.7이 `derive`에 더한 입력) K-A로, 전달된 Concept/Relation이 바뀌면 K-D로 나타난다. 개념 전용 새 항목 종류는 없다.
- **범주·순서·설정.** 세 종류 모두 `AttentionCategory::ChangesAffectingMe`(Normal)이다. 따라서 `effective_delivery`·`announce`·`summaries`의 "Changes that affect you" 하루 요약이 그대로 적용되고 새 설정 필드는 없다. `read_topic_once`에서 `client_relay_items` 뒤에 K-A(종류 순), K-P·K-D(export 번호 순)를 더한다. 목록 정렬(중요도 → since 내림차순 → key)은 기존 그대로다.
- **링크.** `AttentionScreenWire`에 `Artifacts`(`"artifacts"`, S-10 `/topics/{id}/artifacts#{anchor}`)와 `Handoff`(`"handoff"`, `/topics/{id}/handoff#{anchor}`)[P11]를 끝에 더한다. K-A: `Open the draft (S-10)` → `artifact-draft-{n}`(7.4가 앵커를 바꿨으면 그 실제 li id); 가장 늦은 `DraftImpact`에 S-09 행이 있으면 기존 `impact_link(read, Some(event_id))`를 둘째로. K-D: `Open the delivery record (S-10)` → `handoff-export-{n}`. K-P: `Record the delivery (S-10)` → `handoff-export-{n}`. 7.9가 기록 li에 `id="handoff-export-{n}"`과 hash 스크롤(S-10 `artifact-draft-` 선례)을 두지 않았으면 이 엔트리가 더한다.
- **문구·누출.** 항목에는 Design Notes의 고정 문장, 번호·버전·날짜, 템플릿 부분 제목(`section_heading`), 7.9 항목 label만 담는다. 대상·목적 텍스트, 자료 제목, 원인 문장, 본문, 개념 용어·의미 텍스트, 구성원·event·content UUID를 담지 않는다(허용: 기존 `topic_id`, `item_key` digest). 판정 입력은 viewer 자신의 s0·s2 권한과 `causes_since(viewer, …)`·`collect(snapshot, viewer, …)`의 공통 가시 범위뿐이다.
- **live·알림.** web `ATTENTION_KINDS`에 `ChangeKind::Artifact`·`ChangeKind::Delivery`를 더한다(7.7이 `Concept`를 이미 더했는지 확인, 없으면 더함). 기존 300ms debounce 그대로. `NotificationDecision`·`ChangeKind`·SSE payload·`access.rs` 판정은 바꾸지 않는다(내용 없음, 현재 구성원만, live·replay 현재 접근 재판정이 기존 규칙). `ChangeKind::Artifact`·`Delivery`의 doc 주석만 실제 구독자(S-10/S-09/attention, handoff/attention)로 고친다.

**Never:** 외부 메일·push·webhook·자동 대외 알림(D8 B), 자동 재전달·자동 갱신·자동 전달 확인, 새 `DomainEvent`·`ChangeCauseKind`·`ChangeKind`·`NotificationDecision`·`AttentionCategory`·알림 설정 필드·projection·migration·port 메서드·golden, 시계·기한·경과 시간 기반 항목이나 재알림, 비관련·비담당 구성원에게 K-A/K-D, 내보낸 사람 외에게 K-P, 기존 4.7·6.9·7.7 항목의 판정·key·문구 변경, 사안당 추가 snapshot·하위 서비스 읽기, S-10/handoff 화면 문구·DTO 변경(앵커 추가 제외), 새 `serde_json::Value`·`#[allow(clippy::...)]`.

## I/O & Edge-Case Matrix

| 상황 | 입력 / 상태 | 결과 |
|---|---|---|
| 초안 영향 | O(관련) PRD v1 생성, R(관련)이 포함 불변 조건 개정 | O·R: K-A `PRD draft v1 needs review. Recorded changes since it was generated reach: Premises and evidence.`, 링크 S-10 `artifact-draft-1` + S-09; C(비관련) 없음 |
| 범위 미확정 | 공식 재논의만 닿음 | 부분 목록 `an undetermined part` |
| standing만 | `derive` 영향 0, lineage 불일치로 `ReviewNeeded` | `PRD draft v1 needs review. A source it was generated from changed since.`, S-10 링크만 |
| 새 원인 | 같은 v1에 개념 정정(7.7)이 추가로 닿음 | 이전 key 사라지고 새 key(Unread), 부분 목록 갱신 |
| 갱신 | 7.3로 v2 생성 | v1 항목 사라짐, v2가 `Current`면 항목 없음 |
| 원천 불가 | v1 근거 자료 철회 | K-A 없음(S-10 `Source unavailable`과 같음), 자료 제목·원인 비노출 |
| 내보냄 | C가 Export 1 내보냄 | C: K-P, O·R 없음 |
| 전달 확인 | R이 Export 1 전달 확인 | C의 K-P 사라짐 |
| 전달 후 변경 | Export 1(PRD v1·Concept 1) 전달 후 meaning 정정 | O·R(관련)·C(내보낸 사람)·R(확인자): K-D `… Concept 1 changed since delivery.`, 링크 `handoff-export-1`; 새 이벤트·외부 호출 0 |
| 재전달 | Export 2(재전달) 내보냄 → 확인 | 내보낸 사람 K-P(재전달 문장) → 사라짐; Export 1 K-D 사라짐, Export 2 변경 없으면 항목 없음 |
| 분기 | Export 2·3이 1을 잇고 2 확인 | 3의 K-P 사라짐 |
| 설정 | O의 Changes that affect you = Once a day | 새 항목 `announce: false`, 다음 UTC일 요약 수에 포함 |
| 권한 | C 제거 / 비구성원 scope | C의 그 사안 항목 전부 없음 / 같은 `not found` |
| 시계 | 시계 +400일 | 항목 key·문구 집합 동일 |

</intent-contract>

## Code Map

- `crates/application/src/services/attention/mod.rs` — `read_topic_once`(s0/s2, `TopicRead`, `client_relay_items` 조건부 호출 선례), `read_reflected` 정렬·`announce`·`summaries`(확인). `attention/items.rs` — `Draft`, `TopicRead::draft`, `item_key`, `impact_link`/`impact_anchor`, `client_relay_link`(새 화면 링크 선례), `member_name`(확인).
- `crates/domain/src/notification.rs` — `AttentionCategory::ChangesAffectingMe`, `importance`, `effective_delivery`(확인; 무변경).
- `crates/wire/src/attention.rs` — `AttentionScreenWire::{Topic, Impact, ClientRelay}`, `is_topic`(확인). `crates/wire/tests/envelope_round_trip.rs` — 화면 값 목록(확인).
- `crates/web/src/attention.rs` — `ATTENTION_KINDS`, `link_href`(exhaustive match)(확인). `crates/web/src/impact.rs::impact_href`, `client_relay.rs::client_relay_href`(확인), `artifacts.rs` `li#artifact-draft-{v}`와 hash 스크롤(확인), `routes.rs` `Route::Artifacts`(확인), `AttentionList` mount(1769·2059행, 확인; 무변경).
- `crates/application/src/services/artifact_generated/{impact,read,context}.rs` — `derive`, `DraftImpact{draft, part, event_id, ..}`(position private), `readable_body`, `ArtifactService::standing`(private), `collect`·`Collected::lineage`, `section_heading`(확인). `artifact_generated.rs` — private `fold_generated`, `pub(crate) use impact::for_review` 선례(확인).
- `crates/application/src/services/{official,context_reason,premise,reconsideration}.rs` — `current_official`, `causes_since`, `recorded_changes`, `fold_reconsiderations`(확인).
- `crates/wire/src/lib.rs` `ChangeKind::Artifact`, `crates/domain/src/access.rs` `NotificationDecision::Artifact`, `crates/server/src/sse/mod.rs` 매핑(확인; doc만). `crates/application/tests/notifications.rs`, `crates/server/src/sse/tests.rs`(확인).
- 테스트 선례: `crates/application/tests/client_relay_attention.rs`, `crates/server/tests/client_relay_attention_access.rs`, `crates/application/src/testkit/conformance/persistence/client_relay_attention.rs`(확인).
- e2e: `e2e/support.ts` `attention`, `itemByKey`, `attentionRead`, `openTopicAttention`, `attentionReasons`, `noLeaks`, `probe`, `kinds`, `settledTopicText`(확인), `e2e/playwright.config.ts`, `e2e/client-relay-attention.spec.ts`(선례). `README.md` `### Attention list and personal notifications`(695행)·S-10 절(확인).

## Tasks & Acceptance

**Execution:**

- [ ] `crates/application/src/services/artifact_generated/{read,impact}.rs`, `artifact_generated.rs` — `standing` 판정을 `standing_of`로 추출해 S-10이 그것을 호출하게 한다(동작·바이트 불변). 새 `pub(crate) async fn drafts_needing_review(viewer, snapshot, content, premises, reconsiderations) -> Result<ReviewNeeded { drafts: Vec<DraftReview { kind, version, event_id, parts: Vec<Option<DraftSection>>, revision: Uuid, s09: bool }>, impacts: Vec<DraftImpact> }, WorkbenchError>`[P11]: 종류별 최신 초안만 standing 판정(본문 get은 그 초안들뿐), `derive` 1회, 부분은 템플릿 순서·미확정 마지막 dedupe. `impacts`는 K-D에 넘긴다. `DraftImpact`에 `pub(crate) fn position()`·`row()` 접근자만 더한다(7.10이 이미 더했으면 재사용).
- [ ] `crates/application/src/services/delivery.rs`(7.10 `delivered_changes` 위치) — `DeliveredComparison`에 `changed_items()`·`latest_change()` 접근자(없을 때만), 순수 `pub(crate) fn pending_and_heads(&DeliveryState) -> (pending exports, chain heads)`[P11](7.10 head·분기 규칙 재사용, 사본 금지).
- [ ] `crates/application/src/services/attention/items.rs`, `mod.rs` — `artifact_items(read, &ReviewNeeded)`, `delivery_items(read, &DeliveryState, &BTreeMap<u64, DeliveredComparison>)`[P11]; `artifacts_link`/`handoff_link` helper(`client_relay_link` 모양); `read_topic_once`에 Always의 조건부 계산과 호출 순서. kind tag 세 문자열이 기존 tag와 겹치지 않음을 테스트로 고정.
- [ ] `crates/wire/src/attention.rs`, `crates/wire/tests/envelope_round_trip.rs` — `AttentionScreenWire::{Artifacts, Handoff}` 끝에 추가, doc, 직렬화 `"artifacts"`/`"handoff"`, `is_topic` false 단정. 기존 값 바이트 불변.
- [ ] `crates/web/src/attention.rs` — `link_href` 두 arm(`crate::artifacts::artifacts_href(topic_id)`[P11, `pub(crate)` 추가]·7.8 handoff href helper), `ATTENTION_KINDS` += `Artifact`, `Delivery`(+`Concept` 없으면), 단위 테스트(href S-01·S-02 공통, kinds 포함). `crates/web/src/artifacts/handoff.rs` — 기록 li `id="handoff-export-{n}"`와 hash 스크롤이 없으면 추가. `crates/web/src/workbench.rs`는 변경 없음(목록은 `attention.rs`가 렌더).
- [ ] `crates/wire/src/lib.rs` — `ChangeKind::Artifact`·`Delivery` doc 주석만. `crates/application/tests/notifications.rs` — 제거된 구성원·비구성원에게 `DraftGenerated`·7.3·7.9·7.10 이벤트가 live·replay 모두 `None`인 행이 없으면 추가(코드 무변경 확인).
- [ ] 테스트 — `crates/application/tests/artifact_attention.rs`(새): I/O 표 전체, 받는 사람 행렬(관련/비관련/내보낸 사람/확인자/제거), key 변화(새 원인·새 비교 변경), 끝남 규칙 각각, standing·`SourceUnavailable` S-10 일치, 설정 `announce`·하루 요약, +400일 시계 불변, 응답 JSON에 `topic_id` 외 UUID·자료 제목·대상/목적 텍스트·개념 텍스트 없음, 사안당 snapshot 1 + 재확인 1 계수. `crates/server/tests/artifact_attention_access.rs`(새): scope 비구성원·없는 사안 동일 `not found`, 제거 후 항목 없음. `crates/application/src/testkit/conformance/persistence/artifact_attention.rs`(새, `persistence.rs` 등록): memory·PG·Turso에서 같은 항목 key·문구 transcript.
- [ ] `e2e/artifact-attention.spec.ts`(새), `e2e/playwright.config.ts`(`existing` 등록), `e2e/support.ts`(문구 함수만 추가: `draftReviewReason(kind, v, parts)`, `deliveredChangedReason(n, date, labels)`, `pendingReason(n, v, previous?)` 등) — **정확히 3 tests**, 계정 O(`tracer_owner`, 관련)·R(`tracer_observer`, 관련)·C(`tracer_consultant`, 비관련), 시나리오마다 자기 사안: (1) O PRD 생성 → R 포함 불변 조건 개정 → 동작 전 시작한 `attentionRead`로 O·R K-A 정확 문구·`category: "changes_affecting_me"`·링크 `[{"Open the draft (S-10)", "artifact-draft-1", "artifacts"}, {"Review the impact (S-09)", …, "impact"}]`, C 없음(양성 fence); O가 Once a day 설정 시 `announce: false`; 링크 클릭 → S-10 li viewport; 7.3 갱신 v2 → K-A 사라짐. (2) R 내보냄(PRD·Concept 1) → R K-P, O·C 없음; R 전달 확인 → K-P 사라짐; O meaning 정정(7.7) → O·R K-D(`handoff-export-1`, `handoff` 화면), C 없음; `kinds`에 새 kind 없음, export·전달 이벤트 수 불변; R 재전달(7.10) Export 2 내보냄 → R K-P(재전달 문장) → 확인 → Export 1 K-D 사라짐. (3) C 내보냄 → C만 K-P; PRD 근거 자료 철회 → K-A 없음, C 확인 뒤 K-D 문구에 자료 제목 없음(`noLeaks`, 양성 fence), S-01 목록 href `/topics/{T}/handoff#handoff-export-1`; C 제거(CLI) → C scope 읽기 `not found`, S-01에 그 사안 항목 없음. 7.10 기준 **61 / 60 / stack당 159 → 62 / 61 / 162**.
- [ ] `README.md` — attention 절에 세 항목 종류·받는 사람·끝남 규칙·설정 적용·외부 통지 없음, S-10 절에 attention 연결, e2e 목록과 spec/test 수.

**Acceptance Criteria:**

- Given 산출물·개념·전달 변경, when 관련 구성원·담당자가 S-01/S-02 attention을 읽으면, then Design Notes 문구의 항목과 S-10/S-09 링크가 보이고, 무관한 구성원·제거된 구성원·비구성원에게는 항목도 존재 신호도 없다.
- Given 같은 ledger, when S-10과 attention을 읽으면, then K-A 존재는 S-10 최신 초안의 `ReviewNeeded`와 일치하고 K-D는 7.10 비교의 변경 유무와 일치하며 어떤 읽기도 이벤트·본문·receipt를 쓰지 않는다.
- Given memory·PG·Turso, when 공용 conformance를 돌리면, then 같은 항목 transcript이고 새 golden·이벤트·migration은 0이다.

## Implementation Notes

구현 완료(7.1–7.10 커밋 `69859dbc` 기준). `<intent-contract>`는 그대로 두었고 선행 이름은 실제 코드로 다시 확인했다. 새 `DomainEvent`·`ChangeCauseKind`·`ChangeKind`·`NotificationDecision`·`AttentionCategory`·알림 설정 필드·projection·migration·port 메서드·golden은 없다(`git diff <baseline> -- crates/domain/tests/golden/` 비어 있음). S-10/handoff 화면 문구·DTO는 바뀌지 않았다(앵커 스크롤만 추가).

**계층별 변경**
- wire: `AttentionScreenWire::{Artifacts, Handoff}`(끝에 추가, `"artifacts"`/`"handoff"`), `ChangeKind::{Artifact, Concept, Delivery}` doc 주석만 실제 구독자로 정정. 단위·envelope 테스트에 두 값의 직렬화·`is_topic` false·왕복 추가.
- application: `attention/items/artifacts.rs`(새, `items.rs`의 하위 모듈 — `item_key`·`TopicRead::draft` 같은 비공개 도구를 그대로 쓰고 1.6k줄 `items.rs`를 더 키우지 않기 위함): `drafts_needing_review`·`artifact_items`·`viewer_exports`·`delivery_items`, 세 kind tag 상수와 기존 21개 tag와 겹치지 않음을 고정하는 단위 테스트. `attention/mod.rs::read_topic_once`는 `client_relay_items` 뒤에 `GeneratedArtifact`/`Delivery` 이벤트가 있을 때만 계산한다(snapshot 수 불변: s0 1 + s2 1). 판정 함수에는 `ClockPort`가 없다. `delivery.rs`(`fold_delivery`·`Context`·`pending_and_heads` `pub(crate)`), `delivery/records.rs`(`is_head`를 records 행과 `pending_and_heads`가 공유, `is_pending`은 domain `decide_confirm_delivery`의 `delivered_successor(previous, Some(export))` 규칙과 같다), `delivery/compare.rs`(`ItemChange.at`(모든 변경), `DeliveredComparison::{changed_items, latest_change}, `structure_with`·`exported_drafts``, `common_impacts`를 `(snapshot, generated, drafts)`로 일반화해 `pub(crate)`), `delivery/items.rs`(`Context::of` `pub(crate)`), `artifact_generated/impact.rs`(`DraftImpact::row()` 접근자).
- web: `attention.rs`(`link_href`의 `Artifacts`·`Handoff` arm, `ATTENTION_KINDS` += `Artifact`·`Delivery`; `Concept`은 7.7이 이미 더함), `artifacts.rs::artifacts_href`·`artifacts/handoff.rs::handoff_href`(`pub(crate)`)와 handoff 화면의 `#handoff-record-` hash 스크롤(첫 성공 읽기에서 한 번만, 라이브 재읽기는 스크롤하지 않음; `li#handoff-record-{n}`은 7.9가 이미 둠).
- 테스트: application `artifact_attention`(10), 단위 2, `notifications`(+1, 7.9 export·전달 확인의 live/replay·제거된 구성원), conformance `artifact_attention`(memory·PG·Turso 같은 transcript), server `artifact_attention_access`(1), wire 단위+envelope(+1·확장), e2e `artifact-attention.spec.ts`(3).
- e2e/문서: `e2e/artifact-attention.spec.ts`, `support.ts`(문구 함수 `draftReview*`·`deliveredChanged*`·`pending*`와 `knownKinds`, `AttentionLink.screen` 두 값), `playwright.config.ts`, README(attention 절·S-10 attention 링크 절·수치 **60 spec / 59 existing / stack당 163 tests**).

**실제 이름·구조로 다시 잡은 것(계획 전용 이름과의 차이)**
- **기록 앵커**: 계획의 `handoff-export-{n}`이 아니라 7.9가 둔 실제 `li#handoff-record-{n}`을 쓴다(`handoffRecord(page, n)`의 그 li). hash 스크롤만 이 이야기가 추가했다.
- **standing 공용화**: 계획의 `standing_of` 추출 대신 7.9가 이미 만든 `GeneratedInputs::standing`(S-10과 같은 판정이라고 문서화된 함수)을 그대로 호출한다. `ArtifactService::standing`(S-10)은 바이트 불변이다. 차이: 본문 content port 실패를 S-10은 `SourceUnavailable`로 삼키지만 attention은 읽기 오류(`Storage`)로 전파한다("실패한 판정이 항목 없음으로 읽히지 않음").
- **K-A 조건**: 계획의 "standing이 `ReviewNeeded`"만으로는 7.7의 개념 정정이 standing을 바꾸지 않고 초안 부분에만 닿는 경우(계획 본문이 K-A로 나타난다고 한 경우)를 놓친다. S-10의 보이는 "검토 필요"(web `review_needed`)는 standing `ReviewNeeded` ‖ `pending` ‖ 영향 있음이고 `pending`은 `judge(..).is_current()`의 부정이다. 그래서 K-A는 **그 같은 판정 하나** — 새 `GeneratedInputs::needs_review(record, impacts)`(S-10이 쓰는 `judge`를 그대로 호출, 사본 없음)가 참이고 standing이 `SourceUnavailable`이 아닌 최신 초안 — 이며 impacts는 모든 구성원에게 보이는 것만이다. 개념 정정이 닿은 `Current` 초안(S-10: **Pending**)도 항목이 된다. 패리티 테스트 `assert_parity`가 S-10 읽기(standing·pending)와 항목 집합이 같음을 단정한다.
- **K-A 부분·key는 공통 가시 영향만**: 계획의 viewer별 `causes_since` + `derive` 대신 7.10의 viewer 무관 `common_impacts`(모든 현재 구성원의 `derive` 교집합)를 쓴다. 그래서 관련 구성원 모두가 같은 부분·key·문구를 읽고(사람마다 달라지는 비공개 원인 없음), 7.10과 같은 원인 규칙이다. 단점은 사안당 구성원 수만큼의 `derive` CPU(읽기 수는 불변)이고, 그 비용은 최신 초안이 있는 사안의 관련 구성원 읽기에만 든다.
- **`drafts_needing_review`** 시그니처: 계획의 `ReviewNeeded { drafts, impacts }`를 돌려주지 않는다(K-D는 7.10 `structure`의 자체 `common_impacts`를 쓰므로 영향을 넘길 이유가 없다). 대신 `DraftReview { kind, version, event_id, parts, undetermined, reached, revision, s09 }`(attention 하위 모듈 전용)를 돌려준다. `revision`은 가장 늦은 영향의 원인 event id(없으면 초안 event id), `s09`는 그 영향에 S-09 행이 있을 때만 있고 링크는 기존 `impact_link(read, Some(event_id))`.
- **K-D 비교·key**: 7.10 `ItemChange.at: usize`를 **모든 변경**에 둔다(기록된 변경은 그 위치, 출처 상실(`SourcesLost`·`DraftUnreadable`)은 그 출처를 마지막으로 다룬 material·공유 이벤트의 위치(없으면 export), `OfficialReconsidered`는 재논의 열림 이벤트, `OfficialNotCurrent`는 현재 공식 기록 이벤트(없으면 export)). 항목 key의 revision과 since는 비교의 가장 늦은 위치의 **이벤트 id·recorded_at**(계획 그대로; 텍스트 fingerprint는 삭제 — 같은 문장이 다시 생기는 변경(재논의 닫힘 뒤 재개)이 옛 key를 되찾는 결함). 닫힌 `ShareStopped`는 항목을 담지 않아 위치에 쓰지 못한다(공유 중지는 그 material의 다른 이벤트나 export 위치로 날짜가 정해질 수 있다). 구조 단계 `structure(...)`(viewer 무관, 숫자 원인)와 평가 실패=읽기 오류는 그대로.
- **viewer별 비용 절제·공유 파생**: `read_topic_once`는 `viewer_exports`로 이 viewer가 들을 수 있는 export를 먼저 고르고, 그 viewer에게 필요한 초안 key(관련 구성원의 종류별 최신 초안 ∪ 비교할 head가 담은 초안)에 대해 `common_impacts`를 **한 번만** 계산해 K-A와 `structure_with`가 같은 결과를 쓴다(`testkit::inspection::common_impact_passes`로 한 읽기에 1회·할 일 없는 구성원 0회 단정). `Context`가 있으면 그 `GeneratedInputs`를 공유한다. 무관·비담당 구성원은 전달 판정 비용도 실패 전파도 없다.
- **기록 창**: S-10은 최신 `HANDOFF_MAX_RECORDS`(20)개 기록만 그리므로 K-P·K-D도 같은 선택(`shown_exports`)의 export만 다룬다(그 밖의 export 링크는 열 기록이 없음). 21개 export 테스트가 Export 1의 항목이 없음을 단정한다. 더 오래된 기록으로 가는 화면은 이 이야기에서 만들지 않는다(deferred-work).
- **kind tag 레지스트리**: 모든 attention kind tag를 `attention/items/tags.rs` 한 곳에 두고(기존 21개 + 새 3개) `items.rs` 호출부가 그 상수를 쓰며, 충돌 테스트가 그 레지스트리를 순회한다.
- **K-D 받는 사람의 "독립 오라클"**: K-D 문구의 label은 7.9 항목 label(`item_label`)을 7.10 비교 순서로 한 번씩만 잇는다(예: `PRD draft v1, Official record v1`). 서버·e2e 테스트는 S-10 records 읽기(`comparison.changes[].item_title`)에서 기대 label을 독립적으로 만든다.
- **중요한 7.10 동작 확인**: 불변 조건 개정이 공식 재논의를 열면 export의 `OfficialRecord` 항목도 변경(`Official record v1 is under reconsideration.`)이라, 그 K-D 문구는 `Official record v1, Concept 1 (1 meanings) …`처럼 공식 기록 label이 앞에 붙는다(server 테스트).
- **운영 SSE·알림**: `NotificationDecision`·`ChangeKind`·`access.rs` 판정·SSE payload는 바뀌지 않았다. 새 notification kind가 없음을 e2e `onlyKnownKinds`와 export·정정이 `delivery` 알림 수를 늘리지 않음으로 확인한다.

**테스트(추가)**: application `artifact_attention` 16(구성원 행렬·종류별 최신 초안·key 변화·읽음·갱신 끝남·S-10/S-09 일치·standing 단독·`SourceUnavailable`·개념 정정 K-A·미전달 K-P→확인·K-D 수신자(관련·내보낸 사람·확인자)·재전달·분기 확인·head 이동·제거/비구성원/없는 사안 동일 `not found`·설정·하루 요약·+400일 시계 불변·content 실패의 읽기 오류·사안당 snapshot 1 + 재확인 1); conformance `artifact_attention`(순서: 초안→내보냄→확인→개정, 독립 key 오라클·UUID/비공개 텍스트 없음·읽기가 이벤트를 쓰지 않음); server `artifact_attention_access`(member-only 동일 항목·링크 JSON·refusal 동일·제거 후 `not found`).

**검증(구현자 실행)**: `cargo test -p ideapot-wire`; `-p ideapot-application --lib --test artifact_attention --test attention --test client_relay_attention --test notifications --test artifact_generated --test delivery --test delivery_export --test impact_review --test concept --test persistence_conformance`; `-p ideapot-server --features test-kit --lib --test artifact_attention_access --test attention_access --test artifact_access --test handoff_access --test client_relay_attention_access --test concept_correction_access --test concept_access --test impact_review_access`; `cargo fmt --check`; workspace clippy `-D warnings`(pg,turso); wasm web clippy; PG·Turso persistence conformance; PG compose e2e(새 spec과 attention·artifact·handoff·concept·topic-workbench 회귀). 마지막에 실행 결과는 최종 보고에 있다.

## Plan Change Log

- 2026-11-11: 7.2–7.10 구현 이후 실제 코드(`attention/{mod,items}.rs`, `delivery/{compare,records,items}.rs`, `artifact_generated/{handoff,impact}.rs`, web `artifacts/handoff*`, README 수치)로 선행 이름을 다시 확인했다. 의도 계약은 바꾸지 않았다. 7.10의 비교 진입점은 `pub(crate) structure(...)`/`common_impacts(...)`로 공개되어 있고 viewer 무관 구조 단계·숫자 원인 규칙을 그대로 쓴다.
- 2026-11-11: 기록 앵커를 `handoff-export-{n}`에서 실제 `li#handoff-record-{n}`로 정정(7.9). `link_href`·README·e2e가 이 앵커를 쓴다.
- 2026-11-11: `standing_of` 추출을 7.9의 기존 `GeneratedInputs::standing` 재사용으로 대체(S-10 바이트 불변). 본문 content 실패는 attention에서 읽기 오류.
- 2026-11-11: K-A 조건을 "standing `ReviewNeeded`"에서 S-10과 **같은 판정 하나**(`GeneratedInputs::needs_review` = S-10 `judge`의 `!is_current()`; standing `SourceUnavailable` 제외)로 보정하고(리뷰 반영: 사본 없이 함수 재사용, 패리티 테스트), 부분·key는 viewer별 `causes_since` 대신 7.10의 viewer 무관 `common_impacts`로 정했다. 근거: S-10의 보이는 검토 필요에 영향·pending이 포함되고 7.7 개념 정정은 standing을 바꾸지 않고 초안에 닿는다.
- 2026-11-11 (독립 리뷰 반영): K-D의 key revision·since를 텍스트 fingerprint 대신 비교의 **가장 늦은 변경의 이벤트 id·recorded_at**으로 정했다. 7.10 `ItemChange.at`을 모든 변경(출처 상실·재논의·공식 기록 비현행 포함)에 두고 fingerprint를 삭제했다. 공통 영향은 한 읽기에 한 번만 파생한다. K-P·K-D는 S-10이 그리는 최신 20개 기록으로 제한하고(older는 deferred), kind tag는 한 레지스트리로 모았다. `pending_and_heads`는 `delivery/records.rs`에서 `is_head`를 records 행과 공유한다.
- 2026-11-11: 새 함수 위치를 계획의 `items.rs`에서 하위 모듈 `attention/items/artifacts.rs`로 옮겼다. 7.12 정리에서 helper를 옮길 때 이 모듈 하나만 보면 된다.
- 2026-11-11: e2e 수치 목표를 62 / 61 / 162에서 **60 / 59 / 163**으로 정정(실제 7.10 이후 README: 59 spec files, 160 tests; 이 이야기는 spec 1개·test 3개 추가).

## Review Triage Log

- 독립 검토(`bmad-code-review`; 구현자 sonnet-5.5와 다른 모델: 경량 gpt-6.1-terra·glm-5.3-flash, 중량 gpt-6.1-sol: edge-case-hunter·intent-alignment, glm-5.3: blind-hunter·verification-gap).
  - 수정: 전달 변경 항목의 key·`since`를 렌더 문장 fingerprint가 아니라 변경의 ledger 위치(이벤트 id·시각)로(모든 변경 종류가 위치를 가짐; 위치 없는 손실은 export 이벤트로 대체; 재논의가 닫혔다 다시 열리면 새 key; 철회는 철회한 날의 일일 요약에 집계), `common_impacts`를 읽기당 한 번만 계산해 K-A와 K-D가 공유(계산 횟수를 테스트로 고정), K-A 판정을 S-10의 review-needed 판정과 같은 함수(`GeneratedInputs::needs_review` → `judge`)로(해석은 Change Log), S-10 기록 창(`shown_exports`)과 같은 최근 20개 export만 다룸(21개 export 테스트), K-A가 끝나지 않는 경우(공식 표시·재논의 종결 한 명 확인)와 K-P의 Once a day·UX 초안 e2e·wire 링크 라벨·server 프라이버시 단서 확장·kind 태그 레지스트리·e2e helper를 support.ts로·README 제목 예외.
  - 보류(`deferred-work.md`): 20개보다 오래된 기록 이동, `ShareStopped`의 자료 매핑 불가, 스크롤의 live 재읽기 검증, 7.2 이전 초안의 K-A.
- 게이트: 모두 통과(첫 실행).

## Design Notes

**왜 새 범주가 아닌가.** 티켓은 "기존 알림 묶음 설정 적용"을 요구한다. 새 `AttentionCategory`는 `NotificationPreferences` canonical·설정 DTO·S-12 UI를 바꾸고, `DissentAndPremises`(High, 끌 수 없음)는 이견·조건부 전제 전용이다. 세 종류는 모두 "내게 영향 있는 변경"이다.

**왜 최신 초안·사슬 head만인가.** 과거 초안은 다음 초안으로, 재전달된 전달은 새 전달로 이미 대체되었다(7.3·7.10). 대체된 것마다 항목을 만들면 같은 행동을 여러 번 요구한다. 대체 자체가 끝남 조건이다.

**왜 원인 문장을 넣지 않는가.** 원인 문장 해석(`reasons_of`)은 본문 get이 든 비동기 읽기이고 viewer별로 다르다. 항목은 번호·부분 제목·label만으로 "무엇을 왜 봐야 하는지"를 말하고 원인은 링크된 S-10/S-09가 자기 인가로 보여 준다(4.7 원칙).

**고정 문구**(`{Kind}` = `PRD|UX|Architecture|Epic|Story`, `{parts}` = `section_heading`을 템플릿 순서로 `, ` 연결하고 미확정이면 끝에 `an undetermined part`, `{labels}` = 7.9 항목 label을 7.10 순서로 `, ` 연결, `{date}` = `YYYY-MM-DD`):

- K-A Reason: `{Kind} draft v{n} needs review. Recorded changes since it was generated reach: {parts}.` / 영향 0: `{Kind} draft v{n} needs review. A source it was generated from changed since.`; Impact: `It is the latest {Kind} draft of this topic. It is a draft, not the team's agreement or the official content, and it describes an earlier context until it is updated.`; Needed action: `Compare the affected parts with the current context, then update the draft or generate a new one.`
- K-D Reason: `Export {n}, delivered on {date}, no longer matches the topic: {labels} changed since delivery.`; Impact: `The recipient still has the delivered version. IdeaPot did not notify anyone outside and cannot recall or change copies already given.`; Needed action: `Review the changes in the delivery record. If the recipient needs the current version, prepare a re-delivery; nothing is sent automatically.`
- K-P Reason: `You exported Export {n} at Topic v{v}; its delivery is not recorded.` / 재전달: `You exported Export {n}, a re-delivery of Export {p}, at Topic v{v}; its delivery is not recorded.`; Impact: `Exported is not delivered. IdeaPot does not send the file and does not know whether the recipient has it.`; Needed action: `If you gave this file to the recipient, record its delivery. If you did not, nothing else is needed.`
- 링크 label: `Open the draft (S-10)`, `Open the delivery record (S-10)`, `Record the delivery (S-10)`, 기존 `Review the impact (S-09)`.

**exhaustive·리뷰 체크리스트.** 컴파일러 강제: web `link_href`, `AttentionScreenWire` match 전부, `standing_of` 호출부. 리뷰: envelope 화면 값 목록, kind tag 중복 없음, `read_topic_once` 조건 guard가 `GeneratedArtifact`/`Delivery` arm을 정확히 잡음, `DeliveryEvent`/`GeneratedArtifactEvent`에 이후 변형이 늘면 K-D/K-P/K-A 판정에 arm이 필요하다는 주석. 무변경 확인: `DomainEvent`, `event_wire`, `ledger_codec`, PG/Turso `topic_store`, `commit_memory`, `NotificationDecision`, SSE 매핑; `git diff --stat <baseline> -- crates/domain/tests/golden/` 빈 출력.

**남는 위험.** 전달 후 변경 K-D는 재전달하지 않기로 한 팀에게도 읽음으로만 정리된다(해제 명령 없음). attention 읽기 CPU는 산출물·전달이 있는 사안에서 fold 몇 개만큼 는다(snapshot 수 불변).

## Verification

구현 후 메인 검증자가 `local://impl-rules.md` 환경·직렬 cargo 규칙으로 실행한다.

**Commands:**

- `cargo check --workspace --all-targets --features ideapot-adapters/pg,ideapot-adapters/turso` -- expected: exit 0
- `cargo test -p ideapot-wire`, `-p ideapot-application`(`--test artifact_attention --test attention --test client_relay_attention --test notifications --test artifact_generated --test delivery`), `-p ideapot-web --features server`, `-p ideapot-server --features test-kit --test artifact_attention_access --test attention_access --test artifact_access --test handoff_access` + `--lib sse::tests` -- expected: exit 0
- PG·Turso persistence conformance(impl-rules 명령) -- expected: `artifact_attention` 포함 통과
- `cargo fmt --check`, workspace clippy `-D warnings`(pg,turso), wasm web clippy -- expected: exit 0, 새 `#[allow(clippy::...)]` 0
- PG·Turso compose e2e: 새 `artifact-attention`과 `attention-list`, `client-relay-attention`, `artifact-prd`, `artifact-impact`, `artifact-update`, `concept-correction`, `handoff-delivery`, `handoff-redelivery`, `topic-workbench`, `live-updates` 회귀, 이후 양 backend 전체 -- expected: 62 spec / 61 existing / stack당 162 tests 통과
- `git diff --stat <baseline> -- crates/domain/tests/golden/` -- expected: 빈 출력

**Manual checks (if no CLI):**

- `artifact_items`·`delivery_items`·`drafts_needing_review`·`pending_and_heads`에 `ClockPort`·`now_micros`가 없고, S-10 standing과 attention이 같은 `standing_of`를 호출하는가.

## USER-DECISION DEFAULTS

1. 새 항목 종류 셋(`artifact_draft_review_needed`, `delivered_version_changed`, `delivery_confirmation_pending`)만 추가하고 개념 정정 전용 종류는 두지 않는다. 주장·결정에 닿는 정정은 7.7이 재사용한 기존 항목이 덮고, 초안·전달에 닿는 정정은 K-A·K-D로 나타난다. 대안: S-06 링크를 가진 개념 전용 항목.
2. 세 종류 모두 기존 `ChangesAffectingMe`(Normal)이며 기존 "Changes that affect you" 즉시/하루 요약 설정을 따른다. 새 범주·설정은 없다. 대안: 전달 후 변경을 `DissentAndPremises`(High, 항상 즉시).
3. K-A는 현재 관련 구성원에게, 종류별 최신 초안 하나에 대해, S-10 standing이 `ReviewNeeded`인 동안 보인다. 원인 행위자도 받는다. 새 초안으로만 끝나고 공식 표시·재논의 닫힘·읽음은 끝내지 않는다.
4. K-D는 현재 관련 구성원과 그 전달의 내보낸 사람·확인한 사람에게, 사슬 head 전달마다 하나 보인다. 재전달 확인으로만 끝나고 "재전달 불필요" 해제 명령은 없다(읽음으로 정리).
5. K-P는 내보낸 사람에게만, 전달 확인 전까지 보인다. 기한·재알림은 없고 분기 확인으로 확인 불가가 되면 끝난다.
6. 항목 문장은 번호·버전·날짜·부분 제목·7.9 label만 담고 원인 문장·대상/목적·자료 제목·개념 텍스트는 링크된 화면에 맡긴다.
7. 링크는 새 화면 값 `artifacts`·`handoff`로 S-10 초안 li와 handoff 기록 li(`handoff-export-{n}`)를 연다. S-09 링크는 영향에 S-09 행이 있을 때만 더한다.
8. SSE·알림 결정은 바꾸지 않고 기존 내용 없는 `artifact`·`delivery`(+7.7 `concept`)로 attention만 재조회한다. 외부 통지는 없다(D8 A).
9. 새 이벤트·golden·migration은 없다.
10. 신규 browser spec 1개 3 tests로 7.10 기준 61 / 60 / 159에서 62 spec / 61 existing / backend stack당 162 tests를 목표로 한다.

## Auto Run Result

- status: built. 기준 revision `69859db`.
- 게이트: fmt, clippy(workspace, s3, extract), workspace test 2865 passed, local/s3 blob, extraction, pg_ignored, conformance(memory/Turso/PG), xtask verify, wasm build/clippy, license 통과.
- e2e: PG 163 passed, Turso 163 passed. README 기준 60 spec files / 59 `existing` / 163 tests per stack.
- 새 이벤트·golden·migration 없음(파생 읽기).
- 리뷰: 구현자 sonnet-5.5와 다른 gpt-6.1-sol·terra, glm-5.3·flash. 보류 항목은 `deferred-work.md`.
- 환경: 사용자의 observability 작업은 커밋에서 제외했다.
