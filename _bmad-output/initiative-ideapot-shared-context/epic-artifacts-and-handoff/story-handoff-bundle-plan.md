---
title: 'S-10 외부 전달 묶음 선택과 안전한 미리보기'
type: 'feature'
ticket: '8'
created: '2026-11-08'
status: 'built'
baseline_revision: '6e0b72402065f04c2f101daf3df14c1cbd53cc56'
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
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-artifacts-and-handoff/story-artifact-tracer-plan.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-artifacts-and-handoff/story-concept-meanings-plan.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-artifacts-and-handoff/story-concept-relations-plan.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/architecture-ideapot-shared-context/architecture-ideapot-shared-context.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md'
warnings: ['oversized']
deferred: []
---

표기: 7.1의 코드 이름은 현재 working tree에서 확인했다(Code Map). 7.2는 구현·수정 중, 7.3 `story-artifact-update-plan.md`(초안/`Official-marked artifact` 표시), 7.4 `story-artifact-templates-plan.md`(PRD 외 네 종류), 7.5 `story-concept-meanings-plan.md`(`concept` 모듈, concept/meaning 공개 handle, `SourceRef`, `ConceptService::read_reflected`, `Route::Concepts`, `ChangeKind::Concept`), 7.6 `story-concept-relations-plan.md`(relation handle·version, `DependsOn`/`Disputes`/`RelatedTo`), 7.7(계획 파일 없음)은 **선행 계획 전용** 이름이다. 이 문서가 새로 제안하는 `delivery` 모듈·타입·함수·route·DTO·문구도 모두 **계획 전용**이다. 7.7 완료 후 실제 구현 이름을 다시 읽고 아래 보안·행동 계약을 보존하여 구현하며 이름 차이는 Implementation Notes에 기록한다.

<intent-contract>

## Intent

**Problem:** CAP-28/AD-14가 요구하는 외부 에이전트용 맥락 묶음(목적·사안·맥락 버전·합의 상태·근거·조건·불확실성·허용 범위와 개념 온톨로지)을 만들 경로가 없고, `services/sharing.rs`는 사안 구성원 수신자만 알아 외부 공유 허용 개념이 없다. 내부 가시성을 외부 허용으로 오인하거나 private-session·Only-me·철회·stale 입력이 묶음에 섞이면 되돌릴 수 없는 유출이 된다.

**Approach:** 새 `delivery` 소유 모듈과 `HandoffService` 읽기로, 현재 구성원이 S-10 하위 화면에서 외부 대상·목적·항목을 명시 선택하고 항목별(계보 포함) 외부 공유 허용을 확인하면 하나의 snapshot에서 권한·버전·철회를 재판정해 결정적·버전 있는 JSON 묶음과 포함/제외 이유를 **미리보기만** 한다(D6/D7, AD-5). 7.8은 어떤 ledger 사실도 기록하지 않으며 내보내기·전달 사실 기록은 7.9가 이 계약 위에서 한다.

## Boundaries & Constraints

**Always:**

- 외부 공유 허용은 **요청 범위의 파생 판정**이다: `externally shareable ⇔ (요청자가 현재 사안 구성원) ∧ (항목이 공통 가시) ∧ (항목의 계보 입력이 모두 공통 가시이고 철회·접근 상실·본문 누락 없음) ∧ (항목이 현재 버전이며 확인 당시 버전과 같음) ∧ (계보가 요구하는 다른 항목도 같은 묶음에 포함) ∧ (요청자가 이 요청에서 그 항목과 표시된 계보를 명시 확인)`. **공통 가시**는 7.1 `artifact_generated/context.rs` `collect`와 같은 규칙이다: 공식 기록·전제 사슬 claim·공개 이견/조건부 claim, `MaterialAudience::TopicMembers`이면서 `excluded()`가 아닌 자료, 사안 구성원 공유로 게시된 7.5 concept/meaning 및 7.6 relation. `Registrant` 자료, Only-me, private-session(turn·insight·summary), S-04 `ItemShared`로 일부/전원에게 공유된 항목과 그 파생물은 내부에서 보이더라도 **후보도 묶음 입력도 아니다**. 내부 가시성은 필요조건일 뿐 충분조건이 아니다(D7, AD-8).
- 판정 로직은 AD-8대로 domain 순수 함수 `crates/domain/src/access.rs` `external_share_decision(ExternalShareFacts) -> ExternalShareDecision`(계획 전용) 하나에 두고 `AccessService::external_share`(계획 전용)로만 호출한다. 우선순위: 비구성원 → 전체 `not found`; 공통 가시 아님 → `PrivateSource`; 철회/읽기 불가 → `Unavailable`; 버전 이동·review needed·확인 후 변경 → `Stale`; 계보 항목 미포함 → `LineageMissing`; 미확인 → `NotConfirmed`; 그 외 `Allow`. 제외 사유 enum `HandoffExclusion`은 `crates/domain/src/delivery/`에 둔다.
- 선택 가능한 항목은 닫힌 네 종류다. `OfficialRecord { official_version }`(현재 공식 기록만), `ArtifactDraft { kind, version }`(7.1/7.3/7.4 생성 초안; standing `Current`만 포함 가능, `ReviewNeeded`는 `Stale`, `SourceUnavailable`은 `Unavailable`), `Concept { concept, meanings: [(meaning, version)] }`(현재 의미 전부; 확인한 `(meaning, version)` 목록이 현재와 다르면 `Stale`), `Relation { relation, version }`(활성이고 현재 version이어야 함; 철회는 `Unavailable`). 계보 요구: 초안은 그 기반 `OfficialRecord`가, relation은 양 끝 `Concept` 둘 다 같은 묶음에 포함되어야 한다. 의미→claim/decision 링크(7.6 `MeaningLink*`)·claim 단독·자료 본문·S-11 진술 본문은 v1 항목이 아니다.
- 사안 공식 기록이 재논의 중(`OfficialAgreementState::UnderReconsideration`)이거나 `NotCurrent`이면 제외하지 않고 그 상태를 묶음에 그대로 싣는다. `EpistemicState`(검증 사실·조건부 가정·if 전제·불확실성), 조건 텍스트, 공식 불확실성, 초안/`Official-marked artifact`(7.3), 팀 합의와 고객 검토 결과를 각자 별도 필드로 유지하고 서로 추론하지 않는다(AD-6). 생략은 7.1 `OmissionKind`의 공통 가시 개수만 싣는다.
- 미리보기는 읽기다. 순서: 서버 인증 주체 → 원문 입력 검증(대상: 한 줄, trim 전 `ideapot_wire::client_text_has_controls(text, false)`, trim 후 1–200자; 목적: 여러 줄 `true`, 1–2000자; 항목 1–32개, 중복 거부, 미지원 kind 거부) → full workbench snapshot **1회** → `AccessService::topic_decision`(비구성원·없는 사안·잘못된 id는 동일 `not found`) → 항목 해석(없는 handle·없는 공식 기록·다른 사안은 동일 Invalid `The selection changed. Reload the handoff and choose again.`) → 항목별 판정 → 포함 항목 본문 `ContentStorePort` 조회(누락은 `Unavailable`로 제외, 실패 아님) → 묶음 조립·크기 검사(2 MiB 초과 Invalid) → 반환 직전 `recheck_topic_access` **1회**(진행 시 Conflict, 제거 시 `not found`). 후보 읽기도 같은 1+1 규칙이다. 서비스 port는 `WorkbenchReadPort`·`AccessReadPort`·`ContentStorePort`·`ClockPort`만이며 `AiSessionReadPort`를 받지 않아 private-session 내용을 구조적으로 읽지 못한다.
- 묶음 JSON은 `crates/wire/src/delivery.rs`의 typed struct(아래 Design Notes 스키마)만으로 만든다. 필드 선언 순서 = JSON 순서, `Vec`만 사용(정렬 규칙 고정), `Option`은 `null`로 항상 직렬화(`skip_serializing_if` 금지), enum은 `snake_case`, Deserialize는 `deny_unknown_fields`. 묶음에는 어떤 UUID(사안·구성원·이벤트·content·자료·claim)와 사람 handle·시각도 넣지 않는다. 같은 snapshot과 같은 요청은 바이트 동일 `serde_json::to_string_pretty` 결과와 그 바이트의 `bundle_sha256`(소문자 hex)을 만든다.
- 제외 행은 viewer별이다. 공통 가시 항목의 제외 사유는 모두에게 같고, 공통 가시가 아닌 meaning 출처는 그 출처를 현재 볼 수 있는 viewer(예: Only-me 소유자)에게만 `PrivateSource` 행으로 보인다. 다른 viewer에게는 제목·존재·개수·placeholder가 없다. 묶음 바이트는 viewer와 무관하다.
- 사람 문구·DTO·DOM에는 구성원 UUID가 없고 사람은 S-10 화면에서도 표시하지 않는다(합의는 개수). 요청 DTO는 topic UUID만 허용하고 `deny_unknown_fields`.

**Never:** ledger 이벤트·`ContentWrite`·idempotency receipt·attention·알림을 만들지 않는다(미리보기 기록·확인 사실 영속도 금지). 다운로드·클립보드 버튼·외부 endpoint·자격 증명·push(D6), 관리자 사전 승인 정책(D7 B), 소유자 대리 동의, 자동 항목 선택·자동 확인, 내부 공유에서 외부 허용 추론, private 입력 복사·요약, AI 사용, 쓰기·실행 권한 부여나 회수 약속을 하지 않는다. `serde_json::Value`, 새 `#[allow(clippy::...)]`, 기존 golden `.hex`·기존 DTO 바이트 변경, 기존 S-10 `section[data-component="artifacts"]` 내부 텍스트 변경을 금지한다. 내보내기·전달 사실·재전달은 7.9·7.10, 변경 attention은 7.11이다.

## I/O & Edge-Case Matrix

| 상황 | 입력 / 상태 | 결과 |
|---|---|---|
| 정상 | 공식 v2 + PRD v1(Current) + concept 1·2 + relation 1(1→2), 모두 확인 | 네 항목 `Included`; 묶음에 목적·대상·사안 제목/목적·Topic v·합의 상태·조건·불확실성·전제 claim 상태·근거 제목/버전·허용 범위·고지; 이벤트 0 |
| 미확인 | concept 2 선택, 확인 해제 | concept 2 `Not included: external sharing was not confirmed for this item.`, relation 1은 `Not included: also select and confirm both related concepts.` |
| 계보 | PRD만 선택·확인 | `Not included: also select and confirm the official record it is based on.`; 포함 0이면 `bundle` 없음 |
| stale | 확인 후 다른 구성원이 meaning 정정 / 초안 ReviewNeeded | `Not included: it changed after you chose it. Check it and confirm again.` / `Not included: review needed — its sources changed since it was generated.` |
| 철회 | 초안 근거 자료 철회, relation 철회 | `Not included: a source was withdrawn or can no longer be read.` |
| 조건 보존 | 전제 claim이 `IfPremise`, 공식 조건/불확실성 존재 | `state: "if_premise"`, 조건·불확실성 문자열 그대로, 사실 승격 없음 |
| 비공개 | A의 Only-me 자료를 meaning 출처로 기록, B와 A가 미리보기 | 묶음에 그 출처 없음; A만 `Not included: {title} is private or Only me and is never shared externally.`; B의 응답·DOM에 제목·개수 없음 |
| 권한 | 비구성원·없는 사안·제거된 구성원(snapshot 후 제거 포함) | 동일 `not found`, 부분 결과 없음 |
| 경쟁 | snapshot과 반환 직전 사이 topic 진행 | Conflict `Not previewed: the topic changed while preparing the preview. Preview again.` |
| 입력 | 대상 공백/제어문자/201자, 목적 2001자, 0개·33개·중복 항목, 미지원 kind, 숨은/없는 handle | 해당 고정 Invalid 문구, snapshot 판정 결과 비노출 |

</intent-contract>

## Code Map

- `crates/domain/src/lib.rs` — `delivery` 모듈 없음(확인). `pub mod delivery;`만 추가하고 `DomainEvent`는 바꾸지 않는다.
- `crates/domain/src/access.rs` — `TopicAccessFacts`, `AccessTarget`, `decide_access`, `material_visible`, `shared_visible`, `derivative_inputs_visible`, `NotificationDecision`(확인). 외부 판정 순수 함수 위치.
- `crates/domain/src/sharing.rs`·`source.rs`·`sharing_policy.rs` — `SharedItem::{Material,Insight,Turn,Summary}`, `ItemShared.recipients`(사안 구성원 UUID만), `MaterialAudience::{TopicMembers,Registrant}`, `SharingAudience::{OnlyMe,TopicMembers}`(확인). 외부 수신자 개념 없음 → 내부 공유를 외부 허용으로 쓰지 않는 근거.
- `crates/application/src/services/artifact_generated/context.rs` — `collect`, `Collected`, `is_conditional`, `MAX_*`(현재 `pub(super)`); 공통 가시 규칙 원천. `read.rs` — `ArtifactService::read_reflected`, private `standing`/`readable_body`/`lineage_matches`/`source_label`/`state_text`/`section_heading`; `fold_generated`. 7.2가 수정 중이므로 착수 시 최신본을 읽는다.
- `crates/application/src/services/official.rs` — `pub(crate) current_official`, `CurrentOfficial{record,event_id,agreement,official_stream_version}`, private `client_relay_lines`/`official_client_review`. `reconsideration.rs` — `OfficialAgreementState::{Current,UnderReconsideration,NotCurrent}`. `domain/src/agreement.rs` — `DecisionOfficialized{official_version,wording_version,topic_version,wording,conditions,uncertainty,agreements,..}`. `domain/src/topic.rs` — `TopicOpened.title/purpose`, `TopicPurposeRevised.purpose`(ContentRef).
- `crates/application/src/services/mod.rs` — `member_name`, `recheck_topic_access`; `workbench.rs` — `state_label`, `handle`; `access.rs` — `AccessService::{topic_decision, material_visible}`; `topic_command.rs` — 명령 prelude(7.9용, 7.8은 사용 안 함).
- `crates/wire/src/artifact.rs`(`ArtifactsWire`, `DraftStandingWire`), `client_relay.rs`(`client_text_has_controls`, `ClientReviewOutcomeWire::{Accepted,ConditionallyAccepted,NotAccepted,ChangeRequested}`), `agreement.rs`, `lib.rs`(`ChangeKind`, `ReflectedReadWire`).
- `crates/web/src/artifacts.rs` — `HEADING "Artifacts (S-10)"`, `ARTIFACT_KINDS`, `read_artifacts_reflected`, `Artifacts` 컴포넌트(`← Topic` 링크 뒤 `section[data-component="artifacts"]`), `artifacts/tests.rs`. `routes.rs` — `#[route("/topics/:topic_id/artifacts")] Artifacts`. `live_updates::{use_minimum, read_reflected, reflected}`, `impact::read_minimum`.
- 테스트 선례: `crates/server/tests/artifact_access.rs`, `crates/application/tests/artifact_generated.rs`, `crates/application/src/testkit/conformance/persistence/artifact_generated.rs`, `crates/wire/tests/artifact_wire.rs`, `e2e/artifact-prd.spec.ts`, `e2e/support.ts`(`artifactPanel`, `openAppliedRead`, `noLeaks`, `probe`, `kinds`), `e2e/playwright.config.ts`(`existing` testMatch 배열), `README.md`(`### S-10 artifacts`, e2e 수 문단).

## Tasks & Acceptance

**Execution:**

- [ ] `crates/domain/src/delivery/{mod.rs,model.rs}`, `crates/domain/src/lib.rs` — 이벤트 없는 순수 모델: `HandoffItemRef`(네 종류, `ArtifactDraft.kind`는 `GeneratedArtifactKind`), `HandoffExclusion::{NotConfirmed, Stale(StaleKind::{ReviewNeeded, ChangedSinceChosen}), Unavailable, LineageMissing(LineageNeed::{OfficialRecord, BothConcepts}), PrivateSource}`, 한도 `MAX_HANDOFF_ITEMS = 32`, `MAX_TARGET_CHARS = 200`, `MAX_PURPOSE_CHARS = 2000`, `MAX_BUNDLE_BYTES = 2 * 1024 * 1024`, 선택 중복 판정과 계보 요구 함수. 7.9가 `events/state/decide`를 여기에 더한다.
- [ ] `crates/domain/src/access.rs`, `crates/application/src/services/access.rs` — `ExternalShareFacts { member, common_visible, lineage_readable, current, lineage_included, confirmed }`와 위 우선순위의 `external_share_decision`, `AccessService::external_share` 래퍼 및 `material_common_visible(topic, material, excluded: bool)`(같은 사안·`MaterialAudience::TopicMembers`·철회/접근 상실/미확인 추출 아님; `excluded`는 application fold의 기존 `excluded()` 결과를 넘긴다). 표 전체 단위 테스트.
- [ ] `crates/application/src/services/artifact_generated/{context,read}.rs` — 동작 변경 없이 `collect`/`Collected` 필드 접근, 초안 standing 판정(`standing`+`readable_body`+`lineage_matches`), `source_label`/`state_text`/`section_heading`을 `pub(crate)` 공용 helper로 노출한다. S-10 기존 테스트가 그대로 통과해야 한다.
- [ ] `crates/application/src/services/delivery.rs`(필요 시 `delivery/{read,bundle,candidates}.rs`), `services/mod.rs`, `application/src/lib.rs` — `HandoffService::new(reads, access, content, clock)`; `candidates_reflected(viewer, topic)`와 `preview(viewer, request)`. 같은 snapshot에서 `current_official`, `collect`, `fold_generated`, 7.5/7.6 concept fold(계획 전용, 선행 구현 fold 재사용, 두 번째 snapshot 금지)를 공유한다. 후보는 공통 가시 항목만 정렬(공식 → 초안 kind 순 PRD·UX·Architecture·Epic·Story, version 오름차순 → concept handle → relation handle)하고 각 후보의 lineage 요약 개수는 공통 가시 입력만 센다. preview는 Always의 순서·판정·제외 행 viewer 규칙을 구현하고 `HandoffPreviewWire`를 반환한다.
- [ ] `crates/wire/src/delivery.rs`, `crates/wire/src/lib.rs` — 요청 `HandoffPreviewRequestWire { topic_id, target, purpose, items: Vec<HandoffSelectionWire { item: HandoffItemWire, confirmed: bool }> }`(`HandoffItemWire`는 `#[serde(tag = "kind", rename_all = "snake_case")]` `official_record{official_version}`/`artifact_draft{artifact_kind, version}`/`concept{concept, meanings:[{meaning,version}]}`/`relation{relation, version}`), 후보 `HandoffCandidatesWire { schema_version: 1, topic_version, read_at_micros, items: Vec<HandoffCandidateWire { item, title, lineage, note: Option<String> }> }`, 결과 `HandoffPreviewWire { schema_version: 1, topic_version, read_at_micros, included: Vec<HandoffRowWire{title}>, excluded: Vec<HandoffRowWire{title, reason}>, bundle: Option<HandoffBundleV1>, bundle_json: Option<String>, bundle_sha256: Option<String> }`, 그리고 Design Notes의 `HandoffBundleV1` 전체와 상수 `HANDOFF_BUNDLE_SCHEMA_VERSION: u32 = 1`, `HANDOFF_BUNDLE_FORMAT = "ideapot.handoff-bundle"`.
- [ ] `crates/wire/tests/handoff_bundle_wire.rs`, 새 golden `crates/wire/tests/golden/handoff_bundle_v1.json` — 고정 fixture 묶음의 pretty JSON이 golden과 바이트 동일, 필드 순서·`null`·enum 철자·round-trip·unknown field 거부, UUID 정규식 불일치를 고정한다(새 파일만; 기존 golden 무변경).
- [ ] `crates/web/src/artifacts.rs`, 새 `crates/web/src/artifacts/handoff.rs`, `crates/web/src/routes.rs` — `#[route("/topics/:topic_id/handoff")] Handoff { topic_id: String }`(계획 전용). Artifacts 페이지에는 `← Topic` 링크 옆, `section[data-component="artifacts"]` **밖**에 링크 `Prepare an external handoff (S-10)`만 추가한다. 새 화면은 `section[data-component="handoff"]`, server fn `read_handoff_candidates_reflected(topic_id, minimum)`와 `preview_handoff(request)`. 후보 읽기는 `use_minimum`과 `HANDOFF_KINDS = [Topic, Agreement, Claim, Material, Share, ClientRelay, Artifact, Concept]` 및 300ms debounce를 따른다. 미리보기 결과는 live로 재요청하지 않고, 결과를 받은 뒤 위 kinds의 live 변경이 오면 배너만 표시한다. 브라우저도 서버와 같은 제어문자·길이 사전 검사로 같은 문구를 표시한다. 미리보기는 명령이 아니므로 `Controller`/recovery를 쓰지 않고, 응답 유실 시 `Preview bundle`을 다시 누르면 된다.
- [ ] `crates/web/src/artifacts/handoff.rs` 고정 문구(Design Notes 목록과 정확히 일치)와 접근성: semantic heading/list, 각 확인 checkbox는 해당 후보 제목과 lineage 줄을 `aria-describedby`로 연결, 포함/제외는 텍스트로 구분(색상 단독 금지), JSON은 `pre#handoff-bundle-json`.
- [ ] `crates/server/tests/handoff_access.rs`, `crates/application/tests/delivery.rs`, `crates/web/src/artifacts/handoff` tests — I/O 표 전체; 우선순위 조합; snapshot 1회·light recheck 1회(호출 계수); 미리보기 전후 ledger 위치·이벤트 수·content 수·receipt 불변; viewer별 응답의 비공개 제목/개수 차이 없음(소유자 제외 행만 차이); 계보 요구; 재논의 중 공식 상태 보존; `IfPremise`/`ConditionalAssumption`/`Uncertainty` 보존; 묶음 바이트가 viewer·반복 호출과 무관하게 동일; DTO/DOM/묶음 UUID 부재; 숨은/없는 handle의 동일 Invalid; 제거·진행 경쟁.
- [ ] `crates/application/src/testkit/conformance/persistence/delivery.rs` 및 호출부 — memory·PG·Turso에서 같은 fixture의 후보·미리보기가 같은 `bundle_sha256`을 내고 미리보기가 ledger·content·receipt에 아무것도 추가하지 않음을 검증한다.
- [ ] `e2e/handoff-preview.spec.ts`, `e2e/support.ts`, `e2e/playwright.config.ts` — `existing` testMatch에 등록, **정확히 3 tests**: (1) 공식 기록(조건·불확실성·`If premise` 전제)·PRD 초안·concept 둘·relation 하나를 선택하고 하나를 미확인으로 두어 포함/제외 문구·JSON 필드·상태 보존·허용 범위 고지와 SSE kinds 무변화·topic version 불변 및 DOM/JSON의 UUID 부재; (2) Only-me 출처 소유자와 다른 구성원·비구성원의 응답/DOM/네트워크 비누출(양성 fence 포함), 계보 누락·철회 근거 제외; (3) 미리보기 후 다른 구성원의 meaning 정정과 공식 재논의가 배너를 띄우고 재미리보기에서 `Stale` 제외와 재논의 상태 표시, 구성원 제거 후 `Topic unavailable`. 기존 helper(`noLeaks`, `probe`, `kinds`, `form`, `ready`)를 쓰고 새 helper `handoffPanel`, `handoffPreview`만 `support.ts`에 추가한다. 7.7 가정 기준 **58 / 57 / stack당 150 → 59 / 58 / 153**.
- [ ] `README.md` — `### S-10 artifacts` 아래 외부 전달 미리보기 절(선택·확인·제외 규칙, JSON v1 필드, 미리보기는 아무것도 기록·전송하지 않음, 권한 없음·회수 불가)과 e2e spec/test 수를 갱신한다.

**Acceptance Criteria:**

- Given 공식 기록·초안·개념이 있는 사안의 현재 구성원, when 대상·목적·항목을 고르고 확인한 뒤 미리보면, then 확인되고 현재·공통 가시이며 계보가 갖춰진 항목만 묶음에 들어가고 나머지는 정확한 이유와 함께 보이며 ledger·content·알림은 변하지 않는다.
- Given 같은 snapshot과 같은 요청, when 서로 다른 구성원이 미리보면, then `bundle_json`과 `bundle_sha256`은 바이트 동일하고 제외 행만 각자 볼 수 있는 비공개 출처 범위에서 다르다.
- Given 확인 후 의미 정정·초안 review needed·근거 철회·구성원 제거·topic 진행, when 다시 미리보거나 반환 직전 재판정하면, then 해당 항목은 `Stale`/`Unavailable` 제외되거나 전체 `not found`/Conflict이며 부분 묶음이 노출되지 않는다.
- Given memory·PG·Turso, when 공용 conformance를 돌리면, then 같은 해시와 무기록이 확인되고 새 golden은 `handoff_bundle_v1.json` 하나뿐이다. e2e 등록 목표는 59 / 58 / backend stack당 153이다.

## Implementation Notes

구현 완료(7.1–7.7이 커밋된 HEAD 기준). 계획의 보안·행동 계약은 그대로 보존했고, 선행 이름은 실제 코드로 다시 확인했다. 이벤트·`DomainEvent`·`event_wire`·`ledger_codec`·topic_store·`commit_memory`·sse는 건드리지 않았다(미리보기는 읽기).

**계층별 변경**
- domain: `crates/domain/src/delivery/{mod,model}.rs`(`HandoffItemRef`, `HandoffItemKey`(정렬 = 묶음 항목 순서), `check_selection`, `SelectionError`, `StaleKind`, `LineageNeed`, `HandoffExclusion`, 한도 상수), `access.rs`(`material_common_visible`, `ExternalShareFacts`, `ExternalShareDecision`, `external_share_decision`; 전 우선순위 표 단위 테스트).
- application: `services/access.rs`(`AccessService::material_common_visible`·`external_share`: 구성원 여부를 호출자가 준 값이 아닌 topic facts에서 판정), `services/artifact_generated/handoff.rs`(`GeneratedInputs`: 같은 snapshot의 `collect`·초안 standing·공식 묶음 조립을 `artifact_generated` 내부에 두고 `pub(crate)`로만 노출; `collect`는 이제 `material_common_visible`를 쓴다), `read.rs`의 `source_label`/`state_text`를 `pub(super)`로, `workbench.rs` `Fold::{title_ref,purpose_ref}`, `concept.rs` `fold_concepts`를 `pub(crate)`로, `services/delivery.rs`·`delivery/{items,bundle,read}.rs`(`HandoffService::{new,candidates_reflected,preview}`, 포트는 `WorkbenchReadPort`·`AccessReadPort`·`ContentStorePort`·`ClockPort`뿐).
- wire: `crates/wire/src/delivery.rs`(요청·후보·결과·`HandoffBundleV1` 전체, 한도·고정 고지 문구 상수), `wire/tests/handoff_bundle_wire.rs` + 새 golden `handoff_bundle_v1.json`(손으로 쓴 독립 oracle).
- web: `crates/web/src/artifacts/handoff.rs`(+`tests.rs`), `artifacts.rs`(링크 하나, section 밖), `routes.rs`(`Handoff`).
- 테스트: `domain` 표 테스트, `application/tests/delivery.rs`(19), `delivery` 모듈 단위 테스트, `server/tests/handoff_access.rs`, conformance `persistence/delivery.rs`(memory·PG·Turso 동일 `bundle_sha256`, 쓰기 시 panic하는 read-only content 래퍼, 전 ledger·stream 버전 불변), `e2e/handoff-preview.spec.ts`(3 tests).

**실제 이름·구조로 다시 잡은 것(계획 전용 이름과의 차이)**
- 7.7까지 실제 README 수치는 56 spec files / 150 tests이고 `existing` 55였다. 목표는 계획의 59/58/153이 아니라 **57 spec files / 56 existing / stack당 153 tests**(+1 spec, +3 tests)이다. README 문단과 `playwright.config.ts` 모두 이 수치다.
- concept/meaning/relation은 실제로 `u64` 공개 번호이고 `ConceptState`(`fold_concepts`)·`RelationRecord`(`is_active`, `current`, `retracted`)를 쓴다. 계획의 `MeaningLink*`는 v1 항목이 아니므로 읽지 않는다.
- `ExternalShareFacts`는 계획의 `{current, lineage_included, lineage_readable}` 대신 `{member, common_visible, readable, stale: Option<StaleKind>, lineage_missing: Option<LineageNeed>, confirmed}`다(제외 사유가 종류를 실어야 해서). 우선순위는 계획과 같다.
- 응답 행은 계획의 `HandoffRowWire` 하나 대신 `HandoffIncludedWire{title}`/`HandoffExcludedWire{title,reason}` 두 타입이다.
- 묶음 `open_points`에 `disputes: Option<String>`을 추가했다(`Disputes` 관계의 상대 claim 본문을 별도 필드로; 한 `text`에 합치면 구분이 사라진다). 새 golden에 포함.
- `client_review`: 결과 전달이 없으면 `not_relayed`, 전달만 있고 현재 공식 버전의 응답이 없으면 `awaiting_response`, 응답이 있으면 그 결과; 최신 전달이 **다른(이전) 공식 버전**의 것이면 `awaiting_response`가 아니라 `not_relayed`(보수적). 응답의 `currency`가 `Current`가 아니면 그 응답의 `official_version`을 함께 싣는다.
- 클라이언트 진술 출처는 `{kind: client_statement, statement: <S-11 번호>, version}`만 싣는다(본문 없음). relay가 모르는 번호는 조용히 뺀다(S-06과 같음).
- 후보 초안은 **kind별 최신 draft 하나**만이다(계획의 "version 오름차순 전부" 대신). 대체된(superseded) 초안을 고르면 `ChangedSinceChosen`, 최신이면서 입력이 바뀐 초안은 `ReviewNeeded`.
- (리뷰 반영으로 대체됨) 자격은 **출처 폐쇄(provenance-closed)**: concept·relation은 현재 meaning/relation이 인용한 모든 출처가 공통 가시(TopicMembers 자료·S-11 진술)이고 인용 버전이 현재일 때만 후보·포함 가능하다. 비공통 자료(Only-me·Registrant·S-04 공유)를 인용하면 모든 구성원에게 후보가 아니며, 그 항목을 지목한 요청은 존재하지 않는 항목과 같은 고정 Invalid(`The selection changed…`)다. 철회·접근 상실·읽기 불가 출처는 `Unavailable`, 인용 후 개정된 출처는 `ReviewNeeded` 제외. 공식 기록·초안은 나열된 premise/open point claim이 비공통 자료를 인용하면 후보가 아니다(`Collected.private_lineage`). 후보 목록과 개수는 전체 계보 기준으로 모든 구성원이 같다. 유효한 미리보기 뒤 자기 소유 비공통 자료가 무언가를 막고 있을 때만 그 소유자에게 출처 제목으로 된 `Not included: {title} is not shared with every member so it is never shared externally.` 행 한 줄(출처당 1회)을 보인다. relation의 자체 출처와 끝점 concept도 같은 규칙이다.
- 후보/미리보기 한 요청당 full snapshot 1회 + 반환 직전 light access recheck 1회(호출 계수 테스트). recheck는 구성원·topic version에 더해 ledger position도 비교해 concept 정정·relation 철회 등 판정이 읽은 다른 stream의 쓰기도 `Conflict`로 잡는다(경량 포트에는 stream별 버전이 없어 전역 head로 보수적으로 판정; 무관한 동시 쓰기도 Conflict가 될 수 있으나 창이 ms 단위). 본문 누락은 항목 `Unavailable` 제외, 포트 오류는 `Unavailable`로 전체 실패(제외로 숨기지 않음). 후보의 concept term 누락은 제목 `Concept {n}` + 노트 `Source unavailable`.
- 요청의 알 수 없는 아이템 `kind` 태그는 전송 계층(serde)에서 거부되고, 지원하지 않는 `artifact_kind` 문자열은 서비스에서 고정 Invalid(`The selection changed…`). 한 concept 항목 안의 중복 meaning도 `Each item can be chosen once.`.
- web: 후보 확인은 선택 체크박스와 확인 체크박스 두 개(미확인 선택 사례를 만들기 위해). 응답 유실/알 수 없는 오류는 고정 문구 `Not previewed: the preview could not be completed. Preview again.`(계획 목록에 없어 추가). 미리보기 결과는 대상·목적·선택·확인 중 무엇이든 편집하면 즉시 제거(보수적), live 변경은 배너만. 변경된 concept은 기존 meaning 목록을 유지하되 확인은 해제한다.
- e2e: 계획의 두 helper(`handoffPanel`, `handoffPreview`) 외에 `handoffForm`, `openHandoff`, `handoffRead`를 `support.ts`에 더했다(`openAppliedRead`/`settledRead`가 비공개라 같은 패턴 필요). SSE 연결 직후의 `resync` 알림은 "변경 없음" 판정에서 제외한다.

**검증(메인 에이전트 직접 실행)**
- `cargo check --workspace --all-targets --features ideapot-adapters/pg,ideapot-adapters/turso`, `cargo clippy --workspace --all-targets --features ideapot-adapters/pg,ideapot-adapters/turso -- -D warnings`, `cargo clippy -p ideapot-web --features web --target wasm32-unknown-unknown -- -D warnings`, `cargo fmt --check`: 통과.
- `cargo test -p ideapot-domain -p ideapot-wire`, `-p ideapot-application --test delivery --test artifact_generated --test concept`과 `--lib`, `-p ideapot-web --features server`(459), `-p ideapot-server`(모든 test target, `handoff_access`·`artifact_access`·`concept_access` 포함): 통과.
- memory·Turso·PG persistence conformance: 통과, 세 백엔드가 같은 `bundle_sha256`을 확인.
- e2e(PG compose, `/tmp/e2e-override.yml`): 새 `handoff-preview` 3 tests와 영향받는 기존 spec 모두 통과: `artifact-prd`·`artifact-templates`·`concept-meanings`·`topic-workbench`(11 passed) 및 `artifact-impact`·`artifact-update`·`concept-relations`·`consensus` + `handoff-preview`(16 passed). 첫 실행에서 새 spec의 단언 두 개가 틀려 고쳤다(없는 요소에 `not.toContainText` → `toHaveCount(0)`; 연결 직후 `resync` 알림 제외; 자료 등록은 topic version을 올리지 않으므로 울타리 predicate 수정). Turso 백엔드 e2e와 전체 suite는 실행하지 않았다.

## Plan Change Log

- 2026-11-10: 7.2–7.7 구현 이후 실제 코드(`artifact_generated`, `concept`, `access.rs`, `wire/{artifact,concept}.rs`, `web/src/artifacts.rs`, `e2e/support.ts`, README 수치)로 선행 이름을 다시 확인하고 Implementation Notes의 차이를 반영했다. 의도 계약(`<intent-contract>`)은 바꾸지 않았다.
- 2026-11-10: e2e 수치 목표를 59 / 58 / 153에서 **57 / 56 / 153**으로 정정(실제 7.7 이후 README: 56 spec files, 150 tests; 7.8은 spec 1개·test 3개 추가).
- 2026-11-10: 후보 초안을 kind별 최신 하나로 제한, `ExternalShareFacts` 모양, `HandoffIncludedWire`/`HandoffExcludedWire` 분리, `open_points.disputes` 필드, 응답 유실 고정 문구, 선택+확인 체크박스 2개: 위 Implementation Notes에 이유를 적었다.

- 2026-11-10 (리뷰 반영): 위 출처 폐쇄 결정(오케스트레이터 지시, 사용자 기본값 3·계약 '모든 계보 입력'); `HandoffPreviewWire.bundle` 제거(`bundle_json`이 곧 묶음), `HandoffItemWire::ArtifactDraft.artifact_kind`를 `BundleArtifactKindV1`로 타입화, 요청 선택 항목 수·concept 항목 meaning 수(`MAX_ITEM_MEANINGS`=64) 상한을 매핑 전에 검사, draft 본문 읽기 실패는 `Unavailable`로 전파(`standing`), `point_state`의 VerifiedFact는 오류, 후보에서도 relation 끝점 해석 실패는 `Unavailable`, 모르는 자료/진술 id는 `Unavailable`. web: 이동한 official/draft/relation 항목은 선택을 유지하고 확인만 해제(draft는 kind로 키), 확인 체크박스는 선택 전 비활성, 진행 중 Preview 비활성+상태, 오래됨 배너는 이 topic의 관련 kind 알림 cursor로만 판단(Resync/AccessRecheck 무시).
- 2026-11-10: 위 변경으로 conformance fixture의 번들 바이트는 같고(Tenant가 후보에서 빠져 해시 불변: `b28f5d30…e1d6`) 세 백엔드 모두 통과. 검증된 반박 없음; 보류(오케스트레이터 기록): 요청당 중복 fold, 허용될 수 없는 항목의 읽기, `text()` 중복, 11개 거절 문장의 두 crate 중복, 후보의 죽은 `ok_or`, `citable_materials` 중복, test-only `read_handoff_candidates`, 자유 텍스트 어휘 필터링(구조 식별자만).

## Review Triage Log

- 독립 검토(`bmad-code-review` thorough, 두 청크; 구현자 sonnet-5.5와 다른 gpt-6.1-sol: edge-case-hunter(A,B)·intent-alignment, glm-5.3: blind-hunter(A,B)·verification-gap). P1 프라이버시 결함이 나왔다.
  - 수정(P1): 개념·관계가 Only-me/Registrant/S-04 공유 자료를 인용해도 본문이 외부 묶음에 들어가던 결함. 계획 기본안 3과 동결 계약("모든 lineage 입력")에 따라 **출처 폐쇄형 적격성**으로 바꿨다: 항목과 기록된 모든 출처(개념 의미·관계 자체의 출처·초안 근거·공식 기록의 premise/open point 인용)가 공통 가시·읽기 가능·현재 버전이어야 후보가 되며, 후보 목록과 개수는 모든 구성원에게 같고 출처 소유자만 출처 이름의 안내 행을 본다. `common_visible`을 실제 입력에서 도출한다.
  - 수정: 최종 recheck가 topic 버전만 보던 것을 전역 ledger head(`authorization_position`) 비교로 확장(concept·generated·official·relay 쓰기 포함; 포트가 per-stream 버전을 노출하지 않아 정확한 per-stream은 보류), 초안 본문 포트 오류를 `Unavailable`로 전파, 선택 개수 상한을 매핑 전에 검사, 후보와 미리보기의 비정상 저장 데이터 처리 일치, `point_state`의 조용한 격하를 오류로, 이동한 공식·초안·관계 선택 유지와 서버의 "changed after you chose it" 행 표시, confirm 체크박스 비활성, 미리보기 진행 중 버튼 비활성, stale 배너를 관련 알림 cursor 기준으로, 응답 DTO에서 중복 `bundle` 제거와 `artifact_kind` 타입화, golden 단언 수정, 공식 표시·omissions·읽기 횟수 동일성·ReviewNeeded·recheck 경합 테스트.
  - 보류(`deferred-work.md`): 이중 fold·불필요한 읽기, helper와 거절 문장의 위치, 테스트 전용 pub fn, 일부 e2e, 자유 텍스트 식별자 검사, 느슨한 출처 처리 대안.
- 게이트: 모두 통과(첫 실행).

## Design Notes

**7.8에 이벤트가 없는 이유.** AD-5상 묶음은 파생물이고 미리보기는 상태를 만들지 않는다. D7은 미리보기와 내보내기 직전 **각각** 재판정을 요구하므로 미리보기 시점의 확인을 영속해도 7.9가 다시 받아야 한다. 확인을 사실로 남기면 export 없이 "외부 허용됨" 상태가 생겨 내부 가시성과 혼동되고 미리보기 횟수·시점이 다른 구성원에게 oracle이 된다. 따라서 확인은 요청 필드이고, 7.9는 같은 선택·확인과 `bundle_sha256`을 다시 제출받아 재계산 해시가 같을 때만 내보내고 그때 `delivery` stream에 확인된 항목·버전·대상·목적·해시를 기록한다(명령 prelude: 사람 → 원문 검증 → `member_snapshot` → 인가 → replay → decide → `TopicSnapshotGuardScope::All` commit; 인가가 replay보다 먼저). exhaustive-match 체크리스트·SSE `ChangeKind`·`NotificationDecision`·canonical golden은 7.9의 첫 이벤트와 함께 적용한다. 7.8은 `DomainEvent`, `event_wire`, `ledger_codec`, `legacy_identity`, topic_store, `commit_memory`, sse를 건드리지 않는다.

**묶음 스키마 v1** (`crates/wire/src/delivery.rs`; 선언 순서 = JSON 순서; 모든 enum `snake_case`):

```
HandoffBundleV1 { schema_version: u32 /*1*/, format: String /*"ideapot.handoff-bundle"*/,
  handoff: { target, purpose }, topic: { title, purpose, context_version: u64 },
  allowed_scope: { included: Vec<String>, grants_write: false, grants_execution: false, recallable: false, notice },
  states_notice: String, official_record: Option<BundleOfficialV1>, artifacts: Vec<BundleArtifactV1>,
  concepts: Vec<BundleConceptV1>, relations: Vec<BundleRelationV1>, omissions: Vec<{ kind, count }> }
BundleOfficialV1 { official_version, wording_version, agreed_topic_version, wording, conditions: Option, uncertainty: Option,
  agreement: { state: current|under_reconsideration|not_current, agreed_members: u64, since_topic_version: Option<u64> },
  client_review: { state: not_relayed|awaiting_response|accepted|conditionally_accepted|not_accepted|change_requested, official_version: Option<u64> },
  invariants: Vec<{ number, version, statement }>, premises: Vec<{ number, text, state: verified_fact|conditional_assumption|if_premise|uncertainty, depth, condition: Option, evidence: Vec<{ title, version }> }>,
  open_points: Vec<{ kind: objection|dispute|conditional_claim, text, state: unresolved|under_review|conditional_assumption|if_premise|uncertainty }> }
BundleArtifactV1 { kind: prd|ux|architecture|epic|story, version, marking: draft|official_marked, based_on_official_version, generated_topic_version, body, lineage: Vec<{ section, source, state: Option<String>, version: Option<u64> }> }
BundleConceptV1 { concept, term, meanings: Vec<{ meaning, version, text, sources: Vec<{kind: client_statement, statement, version} | {kind: material, title, version}> }> }
BundleRelationV1 { relation, version, kind: depends_on|disputes|related_to, from: { concept, meaning, recorded_meaning_version, current_meaning_version }, to: {same}, condition: Option }
```

`allowed_scope.included` 키는 `official-record-v{n}`, `{kind}-draft-v{n}`, `concept-{n}`, `relation-{n}`이며 묶음 순서와 같다. 공식 premises/open_points/invariants/omissions는 `collect` 순서, 초안 lineage는 저장 순서에서 `ImpactBasis`와 `member`를 뺀 것이다. 고정 문자열: `notice` = `Read-only context for the stated purpose. It grants no permission to write to or execute anything in IdeaPot, and copies cannot be recalled.`; `states_notice` = `Each item keeps its recorded state. Conditional assumptions, if premises and uncertainty are not facts; drafts are not official content; team agreement is not client acceptance.` `client_review`는 기존 `official_client_review` 결과를 매핑한다(`ResultRelayCurrencyWire`가 `Current`가 아니면 그 검토의 `official_version`과 함께 둔다).

**고정 UI 문구** (`crates/web/src/artifacts/handoff.rs`): 링크 `Prepare an external handoff (S-10)`; 뒤로 `← Artifacts`; h1 `External handoff (S-10)`; `p#handoff-scope` `Choose what an external agent receives for its planning, implementation or review. Only items you select and confirm are included. Being visible to topic members never makes anything shareable outside.`; `p#handoff-boundary` `A handoff grants no permission to write to or execute anything in this product. Copies given outside cannot be recalled.`; `p#handoff-preview-only` `Preview only. Nothing is exported, sent or recorded.`; 폼 summary `Choose the handoff`; labels `External target`(help `Who will receive the bundle, for example an implementation agent.`), `Purpose`, legend `Items`, 확인 checkbox `Allow external sharing of this item and the lineage listed with it`; 후보 제목 `Official record v{n}`, `{PRD|UX|Architecture|Epic|Story} draft v{n}`, `Concept {n}: {term}`, `Relation {n}: Concept {a} meaning {m} {depends on|disputes|related to} Concept {b} meaning {k}`; lineage 줄 `Lineage: {p} premise claims, {e} evidence materials, {o} open points`, `Lineage: official record v{n}, {k} recorded inputs`, `Lineage: {k} sources every member can see`, `Lineage: concepts {a} and {b}`; 후보 note `Review needed`, `Source unavailable`; 빈 상태 `No items can be handed off yet.`; 버튼 `Preview bundle`, `Reload handoff`, `Retry handoff`; 결과 h2 `Included`, `Excluded and why`, `Bundle JSON (schema version 1)`; `Context version: Topic v{n}`; `Bundle SHA-256: {hex}`; 포함 0 `Nothing would be included. See the reasons below.`; 배너 `The topic changed after this preview. Preview again before relying on it.`; 제외 사유 `Not included: external sharing was not confirmed for this item.` / `Not included: review needed — its sources changed since it was generated.` / `Not included: it changed after you chose it. Check it and confirm again.` / `Not included: a source was withdrawn or can no longer be read.` / `Not included: also select and confirm the official record it is based on.` / `Not included: also select and confirm both related concepts.` / `Not included: {title} is private or Only me and is never shared externally.`; 오류 `Enter the external target.` / `The external target must be one line without control characters.` / `The external target is too long (200 characters at most).` / `Enter the purpose.` / `The purpose can't contain control characters.` / `The purpose is too long (2000 characters at most).` / `Choose at least one item.` / `Choose at most 32 items.` / `Each item can be chosen once.` / `The selection changed. Reload the handoff and choose again.` / `The bundle is too large. Choose fewer items.` / `Not previewed: the topic changed while preparing the preview. Preview again.` / `Topic unavailable` / `The handoff could not be loaded.`; 로딩 `Loading handoff…`.

**별도 화면 선택.** S-10 artifacts section은 기존 spec이 `artifactPanel(...).innerText()`로 비교하고 7.2–7.4가 계속 바꾸므로, 외부 전달은 하위 route에 두고 section 밖 링크 하나만 더해 기존 바이트·문구 회귀를 피한다. 착수 시 artifacts 페이지 `main` 전체 텍스트를 캡처하는 spec이 있는지 grep하고 있으면 `settledTopicText` 경로로 맞춘다.

## Verification

구현 후 메인 검증자가 `local://impl-rules.md`의 환경·직렬 cargo 규칙으로 실행한다: `cargo check --workspace --all-targets --features ideapot-adapters/pg,ideapot-adapters/turso`; `cargo test -p ideapot-domain`, `-p ideapot-application`(delivery·artifact_generated), `-p ideapot-wire`(handoff_bundle_wire), `-p ideapot-server --test handoff_access --test artifact_access`, `-p ideapot-web`; PG·Turso persistence conformance; `cargo fmt --check`; touched crates clippy `-D warnings`; 새 `handoff-preview.spec.ts`와 `artifact-prd`, `artifact-impact`, `ai-stale`, `private-revision`, `invariant-impact`, `topic-workbench`, `consensus` 회귀 및 양 backend 전체 e2e(목표 59 / 58 / 153). 명령·exit·로그와 미검증 항목을 기록한다.

## USER-DECISION DEFAULTS

1. 승인 D6/D7 A: 현재 사안 구성원 누구나(관련 여부 무관) 외부 대상·목적·항목을 명시 선택하고 항목별로 그 항목과 표시된 계보의 외부 공유를 확인한다. 소유자 대리 동의·관리자 사전 정책은 두지 않는다.
2. 외부 허용은 영속 사실이 아닌 요청 범위의 파생 판정이다. 7.8은 이벤트·content·receipt·알림을 전혀 남기지 않고, 7.9가 같은 선택·확인·`bundle_sha256` 재제출과 재판정 후에만 내보내기·전달 사실을 기록한다.
3. 후보와 묶음 입력은 7.1과 같은 공통 가시 범위뿐이다. `Registrant`·Only-me·private-session·S-04 공유 항목과 그 파생물은 내부에서 보이거나 전원에게 공유됐어도 v1에서 외부 대상이 될 수 없다.
4. v1 항목은 현재 공식 기록, Current 생성 초안, concept(현재 의미 전부), relation 네 종류이며 초안은 기반 공식 기록, relation은 양 끝 concept의 동반 포함을 요구한다. 의미→claim/decision 링크와 자료·진술 본문은 제외한다.
5. 재논의 중·NotCurrent 공식 기록은 제외하지 않고 상태를 싣는다. 조건부 가정·if 전제·불확실성·초안/공식 표시·팀 합의/고객 검토는 별도 필드로 유지한다.
6. 묶음 JSON v1에는 UUID·사람 handle·시각을 넣지 않는다(합의는 인원수). 같은 입력은 바이트 동일 pretty JSON과 SHA-256을 낸다.
7. 미리보기는 S-10 하위 route `/topics/{topic}/handoff`에 두고 다운로드·복사·전송 버튼은 없다. 미리보기 후 관련 live 변경은 재요청 없이 배너로만 알린다.
8. 한도: 항목 32개, 대상 한 줄 200자, 목적 2000자, 묶음 2 MiB.
9. 신규 browser spec 3건으로 7.7 가정 기준 58 / 57 / 150에서 59 spec / 58 existing / backend stack당 153 tests를 목표로 한다.

## Auto Run Result

- status: built. 기준 revision `6e0b724`.
- 게이트: fmt, clippy(workspace, s3, extract), workspace test 2638 passed, local/s3 blob, extraction, pg_ignored, conformance(memory/Turso/PG; 같은 `bundle_sha256`, ledger 쓰기 없음), xtask verify, wasm build/clippy, license 통과.
- e2e: PG 153 passed, Turso 153 passed. README 기준 57 spec files / 56 `existing` / 153 tests per stack.
- 새 이벤트·ledger golden 없음(미리보기는 읽기). 새 golden `crates/wire/tests/golden/handoff_bundle_v1.json`(손으로 쓴 JSON).
- 리뷰: 구현자 sonnet-5.5와 다른 gpt-6.1-sol, glm-5.3의 `bmad-code-review` thorough. 보류 항목은 `deferred-work.md`.
