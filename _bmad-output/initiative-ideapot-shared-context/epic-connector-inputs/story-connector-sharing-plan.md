---
title: 'connector 자료의 공유·파생 경계: S-04 미리보기, AI 맥락·외부 전달 제외'
type: 'feature'
ticket: '5'
created: '2026-11-11'
status: done
baseline_revision: '75abeee'
route: 'full'
route_source: 'auto'
risk: 'high'
review: 'quick'
review_source: 'pinned'
lenses_ran: ['quick']
review_loop_iteration: 1
followup_review_recommended: false
context:
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-connector-inputs/epic-connector-inputs.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-connector-inputs/tickets.toml'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-connector-inputs/story-connector-online-tracer-plan.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-artifacts-and-handoff/story-handoff-bundle-plan.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md'
warnings: ['oversized']
deferred: []
---

표기: Code Map에서 "확인"으로 적은 경로·심볼은 HEAD `5cc1b11` working tree에서 직접 읽은 실제 코드다. 선행 엔트리의 이름은 **선행 계획 전용**이며 이 계획의 선행 계약이다 — 11.1(`story-connector-online-tracer-plan.md`): `MaterialRegistered.connector: Option<ConnectorSource { kind, connection, provider, boundary: SourceBoundary::{PublicWeb, ConnectionInternal}, collected_at_micros, version, format, body_sha256, issue }>`, `MaterialRefs::ai_excluded()`(= `excluded()` ∨ connector 출처; `ai_session.rs`·`breadth_depth.rs` 적용), `MaterialWire.online: Option<OnlineMaterialWire { source, boundary, collected_at_micros, version_kind, sha256, issue }>`, `sharing.rs`의 `Online material cannot be shared yet.` 거절과 `can_share = false`, 11.1 안내 문장 `… Only you can see it. It cannot be shared yet and is never sent to the AI.`, e2e helper `fakeDocument`·`onlinePreview`·`onlineRegister`; 11.2: `Import again`(등록자만, `MaterialRevised`); 11.4(계획자 `Plan114Scope` 통지): `DomainEvent::ConnectorScope(ConnectorScopeEvent::{ConnectorScopeGranted, ConnectorScopeRevoked})`, `ConnectorSource.grant: Option<Uuid>`, `MaterialRefs::scope_revoked()`(= `excluded()`에 OR), `OnlineMaterialWire.scope_revoked: bool`, S-05 `Connector scope revoked`와 문장 `An administrator revoked the scope this material was fetched under. It keeps its recorded versions, but it cannot be imported again, refreshed, or cited as new evidence.`, e2e helper `grantScope(...)`와 철회 CLI, e2e 목표 65 spec / 64 existing / stack당 179 tests. 이 문서가 새로 제안하는 타입·함수·필드·DTO·문구·spec은 모두 **계획 전용**이다. 착수 시 선행 엔트리의 실제 구현을 다시 읽고 이름이 다르면 실제 이름을 따르되 아래 `<intent-contract>`의 보안·행동 계약을 보존하고 차이를 Implementation Notes에 적는다. 11.6 계획자(`Plan116Refresh`)와 합의: 채택은 등록자만이며, 기존 규칙(확인: `services/workbench.rs:2335` `Stop sharing this material before revising it`)대로 S-04 공유가 활성인 동안 개정·`Import again`·채택이 모두 거절되므로 받는 사람은 공유 당시 버전의 사본만 본다.

<intent-contract>

## Intent

**Problem:** 11.1–11.4 뒤 connector 자료는 항상 등록자 전용이고 S-04 공유와 모든 AI 입력이 막혀 있어, 구성원은 가져온 자료를 동료에게 보여 줄 수 없다. 공유를 여는 순간 "사안 내부 공유 = 원본 권한 확대·외부 전달·AI 전송"으로 오해될 경로가 생긴다: 받는 사람이 원본 접근을 얻었다고 믿거나, 공유본·그것을 인용한 주장·개념·공식 기록·초안이 AI 맥락이나 S-10 외부 전달로 새어 나갈 수 있다.

**Approach:** S-04 자료 공유를 connector 자료에 열되, 미리보기가 원본 경계·받는 사람이 볼 것(저장 사본과 출처, 원본 실시간 아님)·AI/외부 비전송을 고정 문장으로 보이고 등록자가 "사본을 고른 구성원에게 주는 결정"임을 체크로 확인해야만 공유된다(비공개 경계는 경고). 파생 경계는 하나의 닫힌 표지 — `MaterialRegistered.connector`의 존재 — 로 판정한다: domain `material_common_visible`이 connector 자료를 공통 가시 입력에서 빼서 7.8 출처 폐쇄형 규칙의 모든 소비자(외부 전달 후보·미리보기, 생성 초안 계보, client relay 인용)가 connector 파생 계보를 사적 계보로 다루고, AI 조립은 connector 자료를 인용한 주장 기록을 본문을 읽지 않고 보류해 새 누락 관점 `SourceNotSent`로 표시한다. 데이터 처리 결정의 connector opt-in은 DF-3까지 미룬다(AI 맥락은 계속 제외). 새 영속 이벤트는 없다.

## Boundaries & Constraints

**Always:**

- **원본 권한 비확대(D4).** 공유는 `ItemShared`(기존 이벤트, 바이트 불변)로 고른 구성원에게 저장 사본·출처를 읽을 권한만 준다. 공유된 connector 자료는 `MaterialAudience::Registrant`로 남고(전원에게 공유해도) 결코 공통 가시가 아니다. 받는 사람의 읽기는 저장된 본문·`ConnectorSource`만 읽고 `ConnectorFetchPort`를 부르지 않는다(stub 호출 0으로 고정). 원본 위치(URL)는 출처로 보이지만 접근을 주지 않는다는 문장을 함께 둔다.
- **공유 선택 규칙**(`services/sharing.rs` `select`): connector 자료는 등록자·`Registrant`일 때만 선택 가능(기존 규칙)하고, 11.1의 `Online material cannot be shared yet.` 거절을 제거한다. `MaterialRefs::scope_revoked()`인 자료는 새 공유를 `Invalid("The connector scope of this material was revoked, so it cannot be shared.")`로 거절한다(미리보기·공유 모두, 쓰기 0). 미확인(`issue` 있음)·철회·접근 상실 자료의 공유 가능 여부는 파일 자료의 기존 규칙 그대로다. connector 자료를 고르면 `expected`에 11.4의 `connector_scope_stream_id(topic)`와 snapshot 버전을 넣어 미리보기~commit 사이 철회가 `Conflict`가 되게 한다. `MaterialWire.can_share`는 `registrant ∧ Registrant ∧ ¬scope_revoked`.
- **확인(사본 결정).** 미리보기에 connector 자료가 하나라도 있으면 S-04 `Share` 버튼은 체크박스 `I am giving the members I choose a copy of this material. They do not get access to its source.`가 체크될 때까지 비활성이고, 선택·받는 사람·미리보기 응답이 바뀌면 체크가 풀린다. 이 확인은 인가 경계가 아니라 등록자 자신의 UX 확인이다(서버는 기존 preview token으로 미리보기 검토를 증명; 와이어 변경 없음).
- **닫힌 파생 표지(외부 전달, 7.8 확장).** `ideapot_domain::access::material_common_visible`에 `material.connector.is_none()`을 더한다(문서: connector 자료는 공유돼도 공통 가시 입력이 아니다). 모든 호출자(확인: `delivery/items.rs` `cite`, `delivery/compare.rs`, `artifact_generated/context.rs` `collect`의 `visible_materials`, `client_relay.rs` `citable_materials`)가 같은 규칙을 쓰고, `context.rs`의 `private_citation`(audience 직접 비교)을 같은 함수로 바꾼다. 결과: connector 자료와 그것을 인용한 개념·관계·공식 기록·초안은 S-10 후보에 흔적 없이 없고, 고른 요청은 기존처럼 `Invalid`다. `Index.own_private`를 `BTreeMap<String, OwnSource::{Restricted, Connector}>`(계획 전용)로 바꿔 등록자 자신의 connector 원천 행은 connector 문장으로 보인다.
- **AI 맥락 제외(D4, 데이터 처리 opt-in 없음).** 자료 첨부·breadth-depth 자료는 11.1 `ai_excluded()` 그대로. `ContextAssembler::perspectives`는 현재 버전 인용 중 `registration.connector`가 있는 자료를 인용한 주장 기록(주장, 양끝 중 하나라도 해당하는 반박 관계)을 본문을 읽지 않고 `withheld: Vec<MissingPerspective>`(kind `SourceNotSent`, target 기존 Claim/Disputes)로 돌려준다. 판정은 viewer와 무관(모든 자료 기준)하다. private question·share summary·breadth-depth는 withheld를 예산과 무관하게 `partial_perspective.missing`에 먼저 넣고, 그 기록의 content·event id를 `used_content`/`used_event_ids`에 넣지 않으며, assembler 소유 문장 `\nSome records were withheld because their sources are not sent to the AI. Do not present this as a complete analysis.\n`를 붙인다. 선택한 이의(`selected_objection`)의 주장 또는 이의 인용 근거가 connector 자료면 `Invalid("This objection rests on a source that is not sent to the AI.")`, wording clarification의 전제 중 하나라도 해당하면 `Invalid("Wording clarification is unavailable: a premise of this decision rests on a source that is not sent to the AI.")` — 둘 다 모델 호출·쓰기 0이며 인가·snapshot 검사 뒤에 판정한다. assembly version을 `private-question-v8`, `share-summary-v4`, `breadth-depth-v3`로 올린다(wording clarification은 거절만이므로 그대로).
- **viewer 범위 표지.** 자료 제목·원천·connector 여부는 그 자료를 볼 수 있는 viewer(등록자·받는 사람)에게만 보인다. 볼 수 없는 구성원은 기존 '접근 불가 근거' 표시 외에 추가로 얻는 것이 AI 응답의 중립 누락 표시(`SourceNotSent`, 원천·제목 없음)뿐이다.
- **범위 철회 뒤(11.4).** 기존 공유는 자동 중단하지 않는다: 받는 사람은 저장 사본·출처와 11.4의 `Connector scope revoked` 줄·문장을 계속 보고, 등록자는 `Stop sharing`을 쓸 수 있다. 새 공유·AI·외부 전달은 막힌다.
- **와이어 확장.** `SharingMaterialMetadataWire`에 `#[serde(default, skip_serializing_if = "Option::is_none")] online: Option<OnlineMaterialWire>`와 `#[serde(default, skip_serializing_if = "std::ops::Not::not")] private_source_boundary: bool`(경계가 `PublicWeb`이 아니면 참, `SourceBoundary` exhaustive match), `ConceptSourceWire`에 `#[serde(default, skip_serializing_if = "std::ops::Not::not")] connector: bool`, `PerspectiveKind`·`PerspectiveKindWire`에 `SourceNotSent`(`source_not_sent`) — 비connector 데이터의 JSON 키 집합 불변. 구성원 UUID를 DTO에 더하지 않는다.
- **compose·문서.** `README.md`의 사용자 OTel 절 근처를 건드리지 않고 삽입·수치 줄만 바꾼다. 구현자는 stage·commit하지 않는다.

**Never:** 데이터 처리 결정의 connector opt-in(`DataProcessingApproved` 필드·CLI·projection 열; deferred), 공유 받은 사람의 원본 가져오기·새로고침, 공유로 `audience` 변경, 범위 철회 시 기존 공유 자동 중단, 새 `DomainEvent`·새 golden, `HandoffExclusion`·`ExternalShareFacts` 변경, `ShareItemsWire`·`ShareSelectionWire` 변경, 공유 명령의 기존 replay 순서 변경(deferred 기록), 새로고침·채택(11.6), Git·Slack·Teams(11.7–11.10), attention(11.11), `serde_json::Value`, 새 `#[allow(clippy::...)]`, 기존 golden `.hex` 변경, 사용자 WIP 파일(`crates/server/src/{main,otel}.rs`, `xtask/src/observe.rs`, `.env.example`, `docs/devcontainer-host-browser.md`) 수정.

## I/O & Edge-Case Matrix

| 상황 | 입력 / 상태 | 결과 | 오류 처리 |
|---|---|---|---|
| 공유 미리보기 | 등록자, `fake-docs`(ConnectionInternal) 자료 선택, 받는 사람 observer | `SharedContent`(저장 사본·출처 group)와 `source-boundary` 블록·비공개 경고·확인 체크; 쓰기 0, fetch 0 | — |
| 공유 | 체크 후 Share | `ItemShared` 1(기존 모양), observer 받은 공유에 사본·출처·`Not sent to the AI…`; consultant·비구성원에 없음 | 체크 없으면 버튼 비활성 |
| 원본 변경 후 | 가짜 서버 문서 변경, observer 다시 읽기 | 같은 저장 사본·SHA, fetch 0 | — |
| 범위 철회 후 | 11.4 철회 | 기존 공유 유지 + `Connector scope revoked`; 새 미리보기·공유 거절, `can_share` false | 철회 문장 `Invalid`, 쓰기 0 |
| 철회 경합 | 미리보기 뒤·commit 전 철회 | 쓰기 0 | `Conflict`(scope stream expected) |
| AI 질문 | Uncertainty 주장이 connector 자료 인용, 승인된 사안 | 주장 본문이 prompt·`used_content`에 없음, `missing`에 `SourceNotSent` 1, 보류 문장 | — |
| 선택 이의·문구 명확화 | 이의/전제가 connector 자료 인용 | 모델 호출 0, 쓰기 0 | 고정 `Invalid` 문장 |
| 외부 전달 | connector 자료를 인용한 개념·관계·공식 기록·초안 | 후보에 없음; 고르면 `Invalid`; 등록자 미리보기에 connector 원천 행 | — |
| 파일 자료 회귀 | TopicMembers Markdown·Only-me 파일 | 기존 후보·AI·공유 동작·문장 그대로 | — |
| 손상 | connector 출처 검증 실패 자료 | 공유 미리보기·받은 공유 `Unavailable` | 건너뛰지 않음 |

</intent-contract>

## Code Map

- `crates/application/src/services/sharing.rs` — 확인: `SharingService::{select(약 230–411행, Material 분기 254–266), content(412–556, Material 메타데이터 432–468), preview_reflected, received_reflected, own_shares_reflected, blocks, stable}`, `versions`, `version_commitment`, `handle_share_items`(899–1023; replay가 snapshot보다 먼저 — 기존 순서), `filter_shared_answer`.
- `crates/wire/src/sharing.rs` — 확인: `SharingMaterialMetadataWire{original_location, source_revision, authored_at_micros, channel, extraction, extraction_reason, unconfirmed, offline}`, `SharingContentWire`, `SharingPreviewWire`, `ShareItemsWire`. `crates/server/tests/sharing_access.rs:462` — 확인: 메타데이터 정확 비교(필드 추가 시 갱신).
- `crates/web/src/sharing.rs` — 확인: `SharedContent`(506–554, `dl[data-component=shared-material-metadata]`, offline group 선례), `SharingWorkspace`(799–1140, preview 섹션 1043–1107, Share 버튼 1076–1099, `retry` 신호), `excluded_notice`. `crates/web/src/workbench.rs` — 확인: Materials 섹션 `material.can_share`의 `Share` 버튼(385–393), `citable`(768), `MaterialRecord`.
- `crates/application/src/services/workbench.rs` — 확인: `MaterialRefs::{excluded, unavailable, is_unconfirmed, status}`(198–252), `can_share`(672–673), 인용 거절(1463).
- `crates/domain/src/access.rs` — 확인: `material_common_visible`(282–290), `derivative_inputs_visible`, `ExternalShareFacts`, `external_share_decision`(326–347). `crates/application/src/services/access.rs:414` — 확인: wrapper.
- `crates/application/src/services/delivery/{items.rs, read.rs, compare.rs}` — 확인: `Context::cite`(260–338, `own_private`), `Index`, `official`/`draft`의 `private_lineage`, `read.rs`의 `reason`·`private_source_reason`(38–66), 후보의 사적 계보 skip(127, 175, 221), `judge_handoff`의 own 행(476–481), `compare.rs:557`.
- `crates/application/src/services/artifact_generated/{context.rs(collect 610–919, private_citation 833–844), handoff.rs(private_lineage 120)}` — 확인.
- `crates/application/src/services/client_relay.rs:815` — 확인: `citable_materials`.
- `crates/application/src/services/concept/{sources.rs:49–53, read.rs:221}` — 확인: 등록자 자신의 Registrant 자료를 출처로 허용, `ConceptSourceWire` 생성. `crates/wire/src/concept.rs:131` — 확인: `ConceptSourceWire`.
- `crates/application/src/services/context_assembler.rs` — 확인: assembly version 상수(10–12), `missing_perspective_counts -> [usize; 4]`(305), `share_summary`(481–528), `perspectives`(530–676), `selected_objection`(680), wording clarification 조립(약 1200–1247). `crates/application/src/ports/ai_session.rs` — 확인: `PerspectiveKind`(179), `PerspectiveTarget`, `PartialPerspective`.
- `crates/application/src/services/{ai_session.rs(perspectives 462·1076, 자료 선택 1014–1034), breadth_depth.rs(390–405), wording_clarification.rs(전제 317–340)}` — 확인: AI 호출 지점 전부(`current_data_processing()` 사용처 grep 확인).
- `crates/domain/src/data_processing.rs:57` — 확인: `permits(provider, model_id, purpose, topic_id)`(사안 단위, connector 개념 없음).
- `crates/web/src/routes.rs` — 확인: `PartialPerspectiveNotice`(190–248, `[usize; 4]`), `ai_answer_wire`의 kind 매핑(268–281). `crates/wire/src/lib.rs:823` — 확인: `PerspectiveKindWire`.
- `e2e/support.ts` — 확인: `signIn`, `seedTopic`, `workbench`, `run`, `noLeaks`, `probe`, `ask`, `openSession`, `openConcepts`, `loseNextResponse`, `settledTopicText`, `shareQaWith`. `e2e/playwright.config.ts` — 확인: `existing` 프로젝트 `testMatch`. 관련 spec — 확인: `sharing.spec.ts`, `handoff-preview.spec.ts`, `concept-meanings.spec.ts`, `partial-perspective.spec.ts`, `ai-session.spec.ts`, `wording-clarification.spec.ts`, `objection-ai.spec.ts`.
- `README.md` — 확인: `### Selective sharing`(1185), `### S-10 external handoff preview`(2818), e2e 수치 단락(11.1–11.4가 갱신).

## Tasks & Acceptance

**Execution:**

- [ ] `crates/domain/src/access.rs` — `material_common_visible`에 `&& material.connector.is_none()`과 문서; domain 단위 테스트: 메모리에서 만든 `TopicMembers`+connector 등록(검증기 밖 가정)이 공통 가시가 아님, 기존 표 불변. `external_share_decision`은 그대로.
- [ ] `crates/application/src/services/artifact_generated/context.rs` — `private_citation`을 `!material_common_visible(snapshot, registration, false)`(같은 사안 조건 포함)로 바꿔 규칙을 하나로.
- [ ] `crates/application/src/services/delivery/{items.rs, read.rs}` — `own_private: BTreeMap<String, OwnSource>`; `cite`의 사적 분기에서 등록자 자신의 비제외 자료면 `OwnSource::Connector`(connector 있음)/`Restricted`; `judge_handoff` own 행은 kind별 문장(Design Notes). 후보·`Invalid` 동작은 불변.
- [ ] `crates/application/src/services/sharing.rs`, `services/workbench.rs` — Always의 선택 규칙·`scope_revoked` 거절·scope stream expected·11.1 거절 제거; `content`의 Material 메타데이터에 `online`(11.1 S-05 표시와 같은 값, 11.4 `scope_revoked` 포함)·`private_source_boundary`; connector 검증 실패는 `Unavailable`; `can_share` 갱신.
- [ ] `crates/wire/src/{sharing.rs, concept.rs, lib.rs}`, `crates/application/src/ports/ai_session.rs` — Always의 와이어 확장. `crates/application/src/services/concept/read.rs` — 보이는 자료 출처에 `connector`.
- [ ] `crates/application/src/services/{context_assembler.rs, ai_session.rs, breadth_depth.rs, wording_clarification.rs}` — `perspectives`가 `Perspectives { records, withheld }`(계획 전용)를 반환, 세 조립 입력에 `withheld` 추가, `missing_perspective_counts` 5칸, 보류 문장 상수 `WITHHELD_RECORDS_NOTICE`, 선택 이의·wording 거절, assembly version 증가와 그 리터럴 단언 갱신(`tests/{breadth_depth, expert_exchange, individualized_questions, wording_clarification}.rs`, `server/src/sse/tests.rs`는 상수 사용).
- [ ] `crates/web/src/{sharing.rs, workbench.rs, routes.rs, concept/…}` — S-04 `source-boundary` 블록·확인 체크·버튼 비활성 규칙, `SharedContent`의 online group, `PartialPerspectiveNotice`의 `SourceNotSent`, S-05 자료·주장 표지(주장은 `claim.evidence` ∩ `online` 있는 보이는 자료로 클라이언트 판정), AI 첨부 목록(`Attach material`, private question 자료 선택)에서 `online` 자료를 빼고 고정 줄, S-06 출처 표지, 11.1 안내 문장 교체. 웹 단위 테스트: SSR 문구, 체크 전 비활성·선택 변경 시 해제, `structured_channel`/기존 공유 렌더 불변.
- [ ] Exhaustive-match 체크리스트(새 이벤트 없음): `PerspectiveKind`/`PerspectiveKindWire`의 모든 `match`(grep `PerspectiveKind::`; `routes.rs` 두 곳, `context_assembler.rs`, 테스트), `SourceBoundary` match(경고 판정), `SharingMaterialMetadataWire {`·`ConceptSourceWire {` struct literal(`web/src/sharing.rs` 테스트, `testkit/conformance/persistence/concept.rs:691`, `wire/tests/envelope_round_trip.rs`, `web/src/concept/**/tests.rs`). `cargo check --workspace --all-targets --features ideapot-adapters/pg,ideapot-adapters/turso`로 확인. 새 golden 0, 기존 hex 무변경, 영속 바이트 불변이라 conformance 시나리오 추가 없음(기존 PG·Turso conformance는 회귀로만 실행).
- [ ] `crates/application/tests/connector_sharing.rs`(새) — Matrix 전 행을 stub connector·실제 서비스로: 미리보기 내용·fetch 0; 공유 이벤트 1의 `ItemShared` 독립 비교; 받는 사람·비받는 사람·비구성원 읽기(UUID 없음); 원본 변경(stub 결과 교체) 뒤 받은 공유 동일; 범위 철회 뒤 기존 공유 유지·새 공유 거절·경합 `Conflict`(snapshot 뒤 철회 주입); AI capture model로 주장 본문·자료 본문이 prompt에 없음, `used_content`·`used_event_ids`에 없음, `missing` 정확 값, 보류 문장, 선택 이의·wording 거절과 모델 호출 0; 외부 전달 후보·미리보기(`judge_handoff`)·`client_relay` 인용 후보·초안 `private_lineage`에 connector 계보 없음, 등록자 own 행 문장; 파일 자료 회귀(같은 시나리오를 Markdown TopicMembers 자료로 돌려 기존 결과); 손상 `Unavailable`.
- [ ] `crates/server/tests/connector_sharing_access.rs`(새) — server fn 경로로 공유 미리보기·받은 공유 JSON의 `material_metadata` 정확 키 집합(connector는 `online`·`private_source_boundary` 포함, 파일 자료는 기존 키만), 비받는 사람·비구성원 `not found`/부재, 철회 거절 문장, handoff 후보 JSON에 제목 부재, AI 답의 `partial_perspective.missing`에 `source_not_sent`. `sharing_access.rs:462` 비교 갱신. 이어서 Verification의 server target 전부.
- [ ] `e2e/connector-sharing.spec.ts`(새), `e2e/playwright.config.ts`(`existing`), `e2e/support.ts`(새 helper `shareMaterialWith`만; 11.4 `grantScope`, 11.1 `onlineRegister`·`fakeDocument` 재사용) — **정확히 4 tests**: (1) owner가 범위 허용 뒤 `fake-docs` 문서 등록 → S-05 `Share` → 미리보기의 경계·경고·사본 문장 → 체크 전 `Share` 비활성 → observer에게 공유(응답 유실 `loseNextResponse` → 같은 요청 바이트 재전송, 공유 1) → observer 받은 공유에 저장 사본·출처·`Not sent to the AI…`, consultant·비구성원 `noLeaks`(제목·주소·본문) → `fakeDocument`로 원본 변경 뒤 observer 사본·SHA 불변·가짜 hit 불변. (2) 승인된 사안에서 owner가 connector 자료 인용 Uncertainty 주장 기록 → owner S-05 주장 표지, consultant에는 없음 → observer 질문의 `partial-perspective` 문장과 `View withheld record 1` 링크 → owner AI 첨부 목록에 자료 없음·고정 줄. (3) owner가 connector 자료 인용 개념과 파일 자료 인용 개념 기록 → S-06 출처 표지(owner만) → S-10 후보에 파일 개념만(owner·observer 같은 목록) → owner 미리보기 own 행 connector 문장. (4) 공유 뒤 관리자 범위 철회 → observer 받은 공유 유지 + `Connector scope revoked` → owner S-05 `Share` 없음, 미리보기 요청 거절 문장, 쓰기 0(`kinds` 불변) → `Stop sharing` 동작.
- [ ] `README.md`(삽입·수치만), `_bmad-output/initiative-ideapot-shared-context/deferred-work.md`(추가만) — README `### Selective sharing`에 connector 자료 공유 단락(원본 권한 비확대·사본·확인·경고·철회 뒤 동작), 11.1 온라인 절의 '공유 불가' 문장 교체, `### S-10 external handoff preview`에 connector 계보 문장, AI 절에 `SourceNotSent` 누락 표시, e2e 수치 **66 spec files / 65 baseline / stack당 183 tests**와 spec 설명. deferred-work 에픽 11 절: (a) 데이터 처리 결정의 connector opt-in 설계 초안(Design Notes), (b) `handle_share_items`의 replay-before-authorization 순서, (c) 공식 기록·초안이 등록자 connector 원천 때문에 후보에서 빠질 때의 own 행(현재 개념·관계만).

**Acceptance Criteria:**

- Given 등록자가 connector 자료를 S-04로 고르면, when 미리보기를 열면, then 받는 사람이 볼 사본·출처와 원본 경계·비공개 경고·AI/외부 비전송 문장이 보이고 확인 체크 전에는 공유할 수 없으며, 공유 뒤 받는 사람은 원본 변경과 무관한 저장 사본만 본다.
- Given connector 자료(공유 여부 무관)와 그것을 인용한 주장·개념·관계·공식 기록·초안, when AI 질문·요약·breadth-depth·이의·문구 명확화나 S-10 후보·미리보기·내보내기가 실행되면, then 그 본문은 prompt와 bundle 어디에도 없고 AI 응답에는 `SourceNotSent` 누락 표시가, S-10에는 흔적 없는 후보 제외와 등록자 own 행만 남는다.
- Given 파일·오프라인 자료만 있는 사안, when 같은 흐름을 돌리면, then 기존 문장·후보·prompt·key 집합이 바뀌지 않는다(assembly version 문자열만 증가).
- Given 새 이벤트가 없으므로, when golden·codec·PG/Turso conformance를 돌리면, then 기존 결과 그대로이고 새 golden은 0개다. e2e 목표는 66 spec / 65 existing / backend stack당 183 tests다.

## Implementation Notes

## Plan Change Log

**Re-plan 2026-12-14 (baseline 75abeee), source Scout115; adopted autonomously under the user's 2026-12-14 instruction to build the connector chain unattended, with the recommended option for every decision.** The behaviour decisions of this plan (the Always/Never lists, the I/O matrix, USER-DECISION DEFAULTS) stand; the code map and the numbers are superseded as listed.

- **Already true at HEAD (do not redo):** `ai_excluded()` = `excluded() || registration.connector.is_some()` already keeps every connector material body out of direct AI attachments and claim-draft pins; `excluded()` already covers revoked scope (11.4), unconfirmed and malformed data. `material_common_visible` requires `TopicMembers` and `!excluded`; connector registrations are `Registrant`, so common-visible consumers already drop them by audience. `S-04` rejects selecting connector materials and sets `can_share = false` (that is what this ticket opens).
- **What is missing:** (a) records that CITE a connector material (claims and dispute endpoints, objections and their evidence, premise claims, concepts sourced from it, official wording premises, drafts) must be withheld from AI inputs before their bodies are read and the output must show the existing partial-perspective notice; (b) delivery/handoff lineage must exclude connector-derived items explicitly (candidates, selection re-evaluation and the final bundle, including historical drafts); (c) S-04 must let the registrant share the stored copy with selected topic members, showing the closed source boundary and the non-widening statement, with an acknowledgement, race-safe against a scope revoke.
- **Stale anchors:** S-04 is `crates/web/src/sharing_preview.rs` (`SharingPreview`, `PreviewBody`, `SharedContent`) with the entry gate in `crates/web/src/materials.rs`; the omission notice renders in `crates/web/src/ai_output.rs`; DTOs in `crates/wire/src/sharing.rs` (`SharingMaterialMetadataWire`). Consumers beyond the draft's list: automatic questions, answer review and context check (`perspectives_with_fold`, history and `AiImpact` dependencies), claim drafts and wording clarification (premise claim bodies), artifact generation (`private_citation`, `collect` premise claim bodies), breadth/depth. "Cites" is NOT a universal transitive chain: claims carry `evidence: Vec<MaterialCitation>`, concepts cite via `ConceptSource::Material`, official and draft lineage follows the official wording premise graph, relations inherit endpoint-concept lineage; classify each recorded edge, never infer provenance from text.
- **Numbers:** next free `Msg` index 2357; e2e inventory 101 spec files / 90 baseline / 336 tests per stack (one new spec of N tests adds N); the draft's 66/65/183 are obsolete.
- **Recovery (13.18):** no new effect: no new persisted restriction event is added; existing manual `ShareStopped` and 11.4's `ConnectorScopeRevoked` (tag 9) are already recorded and replayed. If the build adds any persisted event or automatic share revocation, stop and revisit.
- **Decisions adopted (recommended options):** (1) the source boundary is a closed wire enum for the two implemented values now (`PublicWeb`, `ConnectionInternal`), channel variants arrive with 11.9; never branch on translated strings. (2) The acknowledgement is UI-only, reset when the selection, recipients or preview change; the server's preview token stays authoritative. (3) A scope revoke does not retract existing shared copies; it blocks NEW shares of that material; the registrant stops existing shares manually. (4) Recorded, traceable connector lineage fails closed at AI and export boundaries including prior outputs; human-to-human expert exchange is unchanged unless its recorded source turn is a disallowed AI output.
- **Batches (one commit, each gated before the next):** (1) lineage classification and AI safety: one shared connector-lineage classifier in the application layer, every prompt path (AI session, breadth/depth, automatic questions and review/context check, claim drafts, wording clarification) and the omission marker, application tests; (2) delivery and export: common-visible hardening, concept/relation and official/draft lineage, compare, preview and final bundle incl. historical drafts, application tests; (3) sharing surface: S-04 selection, preview boundary wire enum, acknowledgement, race-safe commit, stored-copy reads, catalogue (EN+KO), server access tests and multi-user e2e.

## Review Triage Log

Lens115Authority (bypass paths, authority, races) and Lens115Surfaces (UI, tests, catalogue, operability): 17 findings, 15 accepted and patched in one round, 2 parts declined.

| # | Finding | Decision |
|---|---|---|
| A1 P1 | Context-check continuation sent the stored review output of a connector-derived answer | Patched: the stored review's answer is judged with the same impact check before continuing; refused before any model call |
| A2 P1 | Wording clarification rechecked only direct premise streams before the model call | Patched: lineage recomputed from the premise claim ids over the dependency traversal before admission, before the call and before recording |
| A3 P1 | A relation lost the pinned meaning version when classified | Patched: every recorded meaning version's sources are kept; a relation is derived if its pinned version or either current end is |
| A4 P2 | Historical drafts were matched to current claim ids only | Patched: stored premise, condition and conditional-claim entries are judged by the recorded claim recording and review events |
| A5 P2 | Expert request accepted any AI source turn | Patched: the turn's answer is judged at creation and dispatch; requests without a source turn unchanged |
| A6/S4 P2 | Recipient saw a digest-derived revision and `body_sha256`; the revision came from the original registration | Patched: recipient-safe projection (real ETag labels only, no digest), the registrant keeps both; revision read from the current version |
| S1/A8 P2 | Acknowledgement came back after A, A+B, A | Patched: it is cleared on every selection, recipient or preview-read change and read live in the handler |
| S2 P2 | The new refusal rendered as "outcome unknown, request again" | Patched: closed `JobFailureWire::SourceNotSent` with a definite EN/KO message |
| S5 P2 | The registrant got a generic NotFound for every unselectable state | Patched: after the ownership check, a corrupt copy is `Unavailable` and a revoked scope is the 11.4 refusal; unconfirmed and withdrawn stay uniform; non-owners always NotFound |
| S6 P2 | The race test passed even without the scope stream in the commit preconditions | Patched: a commit-port wrapper lands the revoke after the last check; asserts Conflict, no share, no receipt and the scope precondition |
| S7 P3 | e2e ticked the acknowledgement before the new preview was applied | Patched: wait for the exact recipient set's response and its applied cursor |
| S8 P3 | The handoff exclusion reason was false when the copy was shared with every member | Patched: connector-specific reason |
| S9 P3 | No S-05/S-06 marker that citing a connector source keeps the derivative out of the AI and handoff | Patched: shown only to viewers who can see the source; e2e compares registrant, recipient, bystander and a file control |
| A4 (dispute part) | Dispute lineage entries store only the relation event id | Declined: cannot be resolved without changing the stored lineage format and its digests; the current-state guard stays; recorded in deferred work |
| S3 | Provider, collection time and a revoked flag on received shares | Declined: recipients must not learn administrator actions and a revoke does not change an existing share by decision; the registrant already sees the source on S-05 |

## Auto Run Result

**Built (three gated batches plus one review patch round, one commit).**
- **Lineage and AI safety:** `ConnectorLineage` classifier (claims, concepts, relations including pinned meaning versions, official wording and drafts, prior outputs); `PerspectiveKind::SourceNotSent` and the withheld count; guards on every prompt path (AI session, breadth and depth, automatic questions and the stored review, claim drafts, wording clarification over the dependency traversal, impact, expert request source turns); closed `JobFailureWire::SourceNotSent`; assembly versions `private-question-v8`, `share-summary-v4`, `breadth-depth-v3`.
- **Delivery and export:** `material_common_visible` requires a non-connector material; handoff candidates, preview and bundle judge concept, relation, official and draft lineage including historical drafts; connector-specific exclusion reason.
- **Sharing surface:** a registrant shares the stored copy of a fetched in-scope connector material through S-04 with the closed `SourceBoundaryWire`, the no-access and no-onward statements, a required acknowledgement, race-safe commit (scope stream in the expected versions) and recipient-safe projections; S-05 and S-06 markers; `Msg` 2357-2371 in English and Korean; new `connector-sharing.spec.ts` (3 tests).

**Verification (after the last edit):** `cargo fmt --check`; workspace clippy (pg, turso, test-kit) and wasm clippy; per-crate tests (domain, application, cli, wire, adapters with turso and connector features, server with test-kit, web lib); Turso and PG persistence conformance; `cargo xtask experience-check` and `verify`; e2e typecheck and helper check; e2e on both stacks (see the commit).

**Not covered / residual.** The acknowledgement is UI-only and not durable; a byte-identical preview re-read cannot clear it; dispute lineage entries are judged by current state only; expert-exchange source-turn lineage beyond the AI answer is not classified; channel boundary variants and per-connection AI opt-in wait for the Slack connector and data-processing approval.

## Design Notes

**왜 audience를 바꾸지 않고 `material_common_visible`에 표지를 넣나.** S-04 공유는 `ItemShared` 받는 사람 목록이라 전원 공유도 미래 구성원을 포함하지 않는다 — 이미 7.8 규칙상 connector 자료는 사적 계보다. 그러나 그 보장은 "connector는 항상 Registrant"라는 11.1 검증기에 우연히 기대고 있다. connector 출처 자체를 공통 가시 판정의 닫힌 조건으로 두면 7.8의 모든 소비자(외부 후보, 초안 계보, client relay, compare)가 한 함수로 같은 결론을 내고 이후 엔트리가 audience 규칙을 바꿔도 깨지지 않는다. `HandoffExclusion` 새 변형은 후보가 흔적 없이 빠지는 기존 설계에서 도달하지 않는 죽은 분기라 두지 않는다.

**AI 표지의 정보 노출.** 보류 판정은 viewer와 무관해 같은 사안의 모든 구성원이 같은 누락을 본다. 자료를 볼 수 없는 구성원이 얻는 정보는 "이 주장이 AI로 보내지 않는 원천에 기댄다"뿐이며, 그 주장의 접근 불가 근거는 이미 `inaccessible_evidence_count`로 드러나 있다. 원천·제목·connector 종류는 보이지 않는다.

**데이터 처리 opt-in을 미루는 이유와 초안.** 실제 connector 연결은 DF-3 데이터 처리 승인·실제 secret 뒤(D9)이고 CI·e2e에는 가짜만 있다. 지금 opt-in을 만들면 `DataProcessingApproved` 새 필드(새 golden), PG/Turso `data_processing_approval` 열 migration, CLI·conformance가 실제 사용처 없이 생긴다. 초안(deferred-work 기록): `DataProcessingApproved.approved_connections: Vec<String>`(`skip_serializing_if` 빈 값, 연결 id 단위, 범위 철회·미확인은 여전히 제외), `permits_connector(provider, model, purpose, topic, connection)`, CLI `--connection` 반복 플래그; 승인 전에는 이 계획의 `SourceNotSent` 보류가 그대로 유지된다.

**고정 문구.** S-04 미리보기 `section[data-component="source-boundary"]` h3 `Source boundary`, 자료마다: `“{title}” was fetched from {source} ({boundary}).`, `Members you choose will see the stored copy collected at {utc} and its source details. They do not get access to the source, and the copy does not follow later changes at the source.`, `To adopt a newer version later, you must stop sharing it first.`, `Sharing inside this topic never sends this material, or anything that cites it, to the AI or to an external handoff.`; `private_source_boundary`이면 `⚠ The source is not public. Make sure the members you choose may read this content — IdeaPot cannot check their access at the source.`; 확인 체크 `I am giving the members I choose a copy of this material. They do not get access to its source.`, 미체크 설명 `Confirm the copy decision to share material from a connected source.`. 받은 공유·미리보기 `SharedContent` group `role="group" aria-label="Online source"`: `Source: {source}`, `Source boundary: {boundary}`, `Collected at: {utc}`, `Version kind: …`, `Stored copy SHA-256: {prefix}…`, `Stored copy — it does not change when the source changes.`, `Not sent to the AI. Never shared externally.`, 11.4 철회 줄·문장, 미확인이면 11.1 `Unconfirmed: {reason}`. S-05 connector 자료 줄 `Not sent to the AI. Never shared externally, and neither is anything that cites it.`(11.1 안내 `… Only you can see it. It cannot be shared yet and is never sent to the AI.`는 `… Only you can see it until you share it. It is never sent to the AI or shared externally.`로 교체). S-05 주장 줄 `Cites material from a connected source: this claim is not sent to the AI and is never shared externally.` S-06 출처 줄 `From a connected source — never shared externally.` AI 첨부 목록 줄 `Material from a connected source is not sent to the AI.` AI 누락 표시: 요약 단수 `1 record resting on a source not sent to the AI`, 복수 `{n} records resting on sources not sent to the AI`, 링크 `View withheld record {n}`. S-10 own 행 `Not included: {title} was imported from a connected source, so it and anything that cites it are never shared externally.` 거절: 철회 `The connector scope of this material was revoked, so it cannot be shared.`, 이의 `This objection rests on a source that is not sent to the AI.`, 문구 명확화 `Wording clarification is unavailable: a premise of this decision rests on a source that is not sent to the AI.`

**gate override.** 이 엔트리는 compose 서비스·빌드 context를 더하지 않는다. `/tmp` override는 11.1의 `connector-fake` 반영 그대로 쓴다.

## Verification

구현자는 `local://impl-rules.md`의 build-target·직렬 cargo 정책을 따르고 검증은 메인 검증자가 한 번 실행한다:

**Commands:**
- `cargo check --workspace --all-targets --features ideapot-adapters/pg,ideapot-adapters/turso` -- expected: 새 enum 변형·struct literal 누락 없음.
- `cargo test -p ideapot-domain --lib` 및 `-p ideapot-application --lib --test connector_sharing --test sharing --test delivery --test concept --test artifact_generated --test client_relay_context --test ai_session --test breadth_depth --test wording_clarification --test objection_impact --test online_material --test expert_exchange --test individualized_questions` 및 `-p ideapot-wire --test envelope_round_trip --test ai_stale` -- expected: 통과.
- `cargo test -p ideapot-server --features test-kit --test connector_sharing_access --test sharing_access --test handoff_access --test concept_access --test breadth_depth_access --test wording_clarification_access --test online_material_access` 및 `--lib`(SSE) -- expected: 통과(key-set 단언 갱신).
- `cargo test -p ideapot-web --features server --lib` -- expected: 통과.
- PG·Turso persistence conformance(impl-rules 명령) -- expected: 회귀 통과, 새 시나리오 없음.
- `cargo fmt --check`, touched crates clippy `-D warnings`(wasm 포함) -- expected: 통과, 새 `#[allow]` 0.
- PG·Turso compose e2e(gate override): `connector-sharing.spec.ts`와 `sharing`, `sharing-defaults`, `handoff-preview`, `concept-meanings`, `partial-perspective`, `ai-session`, `wording-clarification`, `objection-ai`, `online-material`, `topic-workbench` 회귀, 이어서 전체 -- expected: 66 spec / 65 existing / stack당 183 tests.

**Manual checks (if no CLI):**
- `git diff README.md`에서 사용자 OTel hunk가 그대로이고 이 엔트리의 변경은 삽입·수치 줄뿐인지 확인한다.

## USER-DECISION DEFAULTS

1. 승인 D4: connector 자료는 S-04 명시 공유로만 고른 구성원에게 보이며 audience는 계속 `Registrant`다(전원에게 공유해도 공통 가시가 아님). 공유는 저장 사본·출처를 읽는 권한만 주고 원본 접근·새로고침을 주지 않는다.
2. 공유 미리보기는 모든 connector 자료에 원본 경계와 "사본 결정" 확인 체크를 요구하고, `Public web`이 아닌 모든 경계(연결 내부 문서, 이후 Slack/Teams 채널 포함)에 비공개 경고를 보인다. 확인은 UI 게이트이며 와이어·이벤트에 기록하지 않는다.
3. 공유가 활성인 connector 자료는 기존 규칙대로 개정할 수 없으므로(11.2 `Import again`·11.6 채택 포함, 채택은 등록자만) 받는 사람은 공유 당시 버전의 저장 사본만 본다. 새 버전을 채택하려면 등록자가 먼저 공유를 중단해야 하며 미리보기가 이를 알린다. 새로고침의 관찰·접근 상실/회복은 공유 중에도 동작한다(11.6).
4. 미확인·철회·접근 상실 connector 자료의 공유 가능 여부는 파일 자료의 기존 규칙과 같다. 범위가 철회된 자료는 새 공유만 막는다.
5. 11.4 범위 철회는 기존 공유를 자동 중단하지 않는다: 받는 사람은 사본·출처와 `Connector scope revoked`를 계속 보고, 등록자가 `Stop sharing`으로 거둘 수 있다. 대안은 철회 시 자동 중단(새 이벤트 필요).
6. 데이터 처리 결정의 connector opt-in은 DF-3 실제 연결 전까지 미룬다. 그때까지 connector 자료와 그것을 인용한 주장은 어떤 승인에서도 AI로 가지 않고 `SourceNotSent` 누락으로 표시된다. 초안은 연결 id 단위 `approved_connections`(deferred-work).
7. AI 파생 제외 단위는 connector 자료를 현재 버전에서 인용한 주장 기록(주장·반박 관계)이다. 선택한 이의와 wording clarification은 일부만 보내지 않고 거절한다(결정 문구가 그 전제를 바꿔 쓸 수 있으므로 보수적 선택). 개념·공식 기록·초안은 원래 AI 입력이 아니다.
8. 외부 전달 제외는 `material_common_visible`의 connector 조건(닫힌 파생 표지)으로 7.8 규칙의 모든 소비자에 적용하고, 새 `HandoffExclusion` 변형은 두지 않는다. 등록자 own 행만 connector 문장으로 바꾸며, 공식 기록·초안의 own 행 신설은 deferred-work로 남긴다.
9. 자료 제목·원천·connector 여부는 그 자료를 볼 수 있는 사람에게만 보인다. 볼 수 없는 구성원은 AI 응답의 중립 누락 표시(원천 없음)만 얻는다.
10. 새 영속 이벤트·golden·projection 변경은 없다. assembly version만 `private-question-v8`, `share-summary-v4`, `breadth-depth-v3`로 올린다.
11. 기존 `handle_share_items`의 replay-before-authorization 순서는 이 엔트리에서 바꾸지 않고 deferred-work에 기록한다.
12. 새 browser spec 1개·정확히 4 tests로 11.4 후 65 / 64 / 179에서 66 spec files / 65 existing / backend stack당 183 tests를 목표로 한다.
