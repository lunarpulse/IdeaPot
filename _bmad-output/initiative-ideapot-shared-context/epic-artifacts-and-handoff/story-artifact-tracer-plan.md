---
title: '산출물 tracer: 공식 내용에서 선택한 PRD 초안과 계보 보기'
type: 'feature'
ticket: '1'
created: '2026-11-07'
status: 'built'
baseline_revision: '8ad6ff7a695eaa5b099d752aa7328a0af1d43175'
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
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/DESIGN.md'
warnings: ['oversized']
deferred: []
---

< 前置 표기 규칙: 이 문서에서 기존 코드 경로·심볼은 실제 현재 코드이고, `신규` 또는 `계획 전용`으로 표시한 이름은 구현 전 제안이다. 기존 API 이름을 새 API로 오인하지 않는다. >

<intent-contract>

## Intent

**Problem:** S-02의 공식 결정은 읽을 수 있지만 팀이 선택한 PRD 초안을 그 결정·허용 근거·상태별 전제와 연결해 생성하고 추적하는 S-10이 없다. 기존 artifact는 BMAD Markdown import와 링크/영향 사실이지 공식 결정으로부터 만든 초안이 아니다.

**Approach:** 기존 `artifact` 소유 영역에 파생 초안 하위 모듈을 더하고, 현재 공식 내용과 같은 snapshot의 공통 가시 입력을 결정적 템플릿으로 구성해 `ContentRef` 본문과 부분별 계보를 원자 기록한다. 구성원은 S-02에서 S-10으로 이동해 PRD만 선택·생성하고 원래 공식 내용과 초안을 분리해 읽는다.

## Boundaries & Constraints

**Always:**

- 승인된 D1–D3: PRD만 이 엔트리에서 선택 가능; UX·architecture·epic·story는 엔트리 4. AI 없이 결정적 템플릿; 없는 값은 `Unconfirmed`. 생성된 모든 버전은 `Draft`이며 산출물 공식 표시는 엔트리 3의 현재 관련 구성원 명시 행동이다. S-08 공식 결정, 산출물 공식 표시, 사실 검증은 서로 다르다.
- 현재 사안 구성원인 사람 누구나 생성하고 같은 결과를 읽는다. 관련 여부는 열람 권한이 아니다. 비구성원·없는 사안·잘못된 사안 ID는 같은 `not found`; 재시도 receipt 반환 전에도 현재 구성원 여부를 확인한다. 계정·구성원·이벤트·본문 UUID는 서버 내부 lineage에만 두고 DTO·DOM·SSE·오류에는 내보내지 않는다. 사람은 `services::member_name` handle 또는 `a former member`다.
- PRD와 lineage에 넣는 입력은 **모든 현재 구성원에게 허용되는 공통 범위**만 쓴다. 현재 `MaterialAudience::TopicMembers` 자료와 공개 사안 claim/결정만 선택하고 철회·접근불가 자료는 제외한다. `Registrant`, Only-me, 개인 세션 및 그 파생물, 일부 수신자에게만 공유된 입력은 생성자에게 보이더라도 본문·계보·누락 수·오류에 넣지 않는다. 해당 판단은 같은 snapshot의 현재 audience/철회 상태로 한다. S-04의 내부 수신자 공유를 외부 허용으로 간주하지 않는다.
- 공식 기록의 wording·conditions·uncertainty 각각의 ref와 `DecisionOfficialized` event id, official/wording/공식화 당시 topic 버전 및 생성 판단 당시 topic 버전을 보존한다. 해당 공식 wording의 명시 premises 및 `agreement::premise::PremiseGraph` 의존 사슬, claim의 현재 상태·조건·각 근거 material의 인용 버전, 공개 미해결 이의/`Disputes`/조건부·if·불확실성을 출처별로 보존한다. 공개된 이견이 전제 사슬 밖이더라도 누락하지 않는다. 의견 이유 등 별도 권한이 필요한 개인 내용은 포함하지 않는다. 사슬이 기존 제한으로 잘리면 공통 가시 누락을 `Partial perspectives omitted`와 종류·개수·허용 상세 경로로 명시하며 완전한 분석이라 부르지 않는다. 비가시 항목의 존재/개수는 암시하지 않는다.
- 본문은 이벤트에 싣지 않고 `ContentWrite`로 `ContentStorePort`에 저장하고 새 이벤트에는 `ContentRef`만 둔다(AD-4). 기존 `ArtifactImported`·`ArtifactVersionCreated`의 inline `markdown_body`와 기존 canonical 바이트의 충돌은 에픽에 기록된 deferred 항목이며 수정·재인코딩하지 않는다. 기존 import 링크·`ArtifactImpactRecorded`·S-09 수집은 그대로다.
- 읽기마다 현재 접근과 의존 입력을 재판정한다. 철회·권한 상실 또는 참조 누락 시 저장 본문을 반환하지 않고 안전한 `Source unavailable; draft cannot be displayed.`만 표시하며 원인 식별자·보호 내용은 노출하지 않는다. 공식 기록 교체, 사용된 claim/근거 버전·상태 변경 등 의존 변경은 원래 버전을 덮지 않고 `Review needed — sources changed since generation.`으로 표시한다. 오래된 본문은 현재 결정이 아님을 명확히 하고 생성/외부 전달의 현재 입력으로 사용하지 않는다. 후속 엔트리의 부분 영향 판정·갱신은 만들지 않는다.
- PG의 full workbench snapshot은 요청당 하나, 반환 전 light access 재확인 최대 한 번. 읽기와 생성 모두 공식·lineage·공개 입력을 같은 snapshot에서 계산한다. 포함 입력 및 동적으로 발견되는 공개 이의/전제/자료의 변경·추가/철회와 구성원 변경이 판단 뒤 commit 전에 생기면 conflict여야 하므로 이 생성 명령에 한해 `TopicSnapshotGuard::for_topic`의 `All`을 사용한다. 단순 stream expected만으로 새 stream 삽입을 놓치지 않는다.

**Never:** 합의·검증·공식화·실행·사안 버전·정렬을 생성/변경하지 않는다. AI 호출, 자동 다른 종류 생성, 외부 전송·공유, 산출물 공식화, 부분 갱신/비교, 새 attention 항목은 범위 밖이다. 새 `serde_json::Value`, `#[allow(clippy::...)]`, 기존 golden hex 수정, UUID fallback을 쓰지 않는다.

## I/O & Edge-Case Matrix

| 시나리오 | 입력 / 상태 | 결과 / 오류 |
|---|---|---|
| 최초 생성 | 현재 구성원, 공식 v1, PRD 선택, 조건·if·공개 근거와 이견 | 초안 v1 하나, 본문 ContentRef 하나, 공식 v1·판단 snapshot·부분 계보 보존; 다른 종류 0 |
| 공식 없음 | 유효한 PRD 요청, 공식 기록 없음 | 쓰기 0; `Official content is required before generating a PRD draft.` |
| 원문 입력 | 빈 종류, 미지원 종류, trim 전 제어문자 | 읽기·guard·쓰기 0; 유효성 오류. `client_text_has_controls`로 원문부터 검사 |
| 재시도 | 같은 command id·같은 요청 | 권한 확인 후 같은 receipt; 이벤트·본문 추가 0 |
| 충돌 | 같은 id·다른 요청, stale 기대 버전, 판단 뒤 공식화/공개 입력/구성원 변경 | Conflict; 이벤트·본문·receipt 원자 rollback |
| 제거된 사람 | 성공한 명령을 구성원 제거 후 replay 또는 읽기 | `not found`, receipt와 본문 비노출 |
| 조건·누락 | 조건부 가정, if 전제, uncertainty, 허용 근거 없음 | 각 상태·조건 그대로, 누락은 `Unconfirmed`; 사실/동의로 승격하지 않음 |
| 접근 변경 | 생성 뒤 입력 철회/권한 상실 또는 content get 실패 | 보호 본문 미반환; 안전한 unavailable. 입력 개정은 이전 버전 + review needed |
| 응답 유실 | commit 성공 후 응답 중단, live 갱신 및 Reload | 안정된 controller의 동일 요청 복구, 기존 receipt·초안 하나 |
| 서로 다른 사안 | A 생성 | B snapshot·알림·화면과 기존 import artifact 불변 |

</intent-contract>

## Code Map

- `crates/domain/src/artifact/mod.rs` — 기존 import, 버전, invariant 링크, `ArtifactImpactRecorded`; 신규 `artifact/generated/`(계획 전용)는 이 소유권 아래 `events.rs`, `state.rs`, `decide.rs`로 분리한다. `crates/domain/src/client_relay/{events,state,decide}.rs`가 현재 분리 전례다.
- `crates/application/src/services/artifact_handler.rs` — 기존 import/reimport와 CLI 링크/impact. 별도 신규 `services/artifact_generated/`(계획 전용; `commands`, `read`, `render`, `context`, `digest`)를 등록하고 기존 handler를 대체하지 않는다. 현재 분리 전례는 `services/client_relay.rs` 및 `services/client_relay/`다.
- `crates/application/src/services/official.rs` — `OfficialContentService::official_content`, `current_official` 및 snapshot을 읽는 기존 구현. 동일한 공식 기록·본문·premises 해석을 snapshot 기반 내부 helper로 추출하여 기존 public 함수와 생성/읽기가 공유한다. public 함수를 다시 호출해 두 번째 full snapshot을 만들지 않는다.
- `crates/application/src/services/{topic_command,workbench,impact,sharing}.rs`, `crates/domain/src/{access,source,agreement/premise}.rs` — 명령 prelude, 공통 가시성·source version과 상태, S-09 기존 처리, `material_visible`, premise 그래프. `TopicCommandPorts`에는 content port가 없으므로 새 묶음(계획 전용)에 기존 ports와 `&dyn ContentStorePort`를 담는다.
- `crates/application/src/ports/persistence.rs`, `crates/application/src/testkit/commit_memory.rs`, `crates/adapters/src/{pg,turso}/topic_store.rs` — topic 귀속, memory fallback, PG/Turso projection.
- `crates/domain/src/{lib,access}.rs`, `crates/adapters/src/{event_wire,ledger_codec,legacy_identity}.rs`, `crates/server/src/sse/`, `crates/wire/src/lib.rs` — 이벤트·canonical·codec·알림·SSE 연결.
- 신규 `crates/wire/src/artifact.rs`, `crates/web/src/artifacts.rs`(모두 계획 전용), 기존 `crates/web/src/{lib,routes,impact,client_relay,command,live_updates}.rs` — DTO, 서버 함수, S-10, stable retry, reflected read. 현재 `Route::ImpactReview`·`Route::ClientRelay`는 S-09/S-11 전례다.
- `e2e/playwright.config.ts`, `e2e/support.ts`, 신규 `e2e/artifact-prd.spec.ts`(계획 전용), `README.md` — 등록과 문서.

## Tasks & Acceptance

**Execution:**

- [x] **Domain / stream.** 신규 `generated`(계획 전용) 아래 topic별 결정적 UUID v5 stream 하나를 두되 기존 artifact-import·official·client-relay namespace와 다른 고정 namespace를 사용한다. 신규 nested `DomainEvent::GeneratedArtifact(GeneratedArtifactEvent::DraftGenerated(...))` 및 stream helper는 계획 전용이다. 기존 imported artifact stream이나 `ArtifactState`의 business version을 재사용하지 않는다. 사안당 생성 순서대로 PRD business version 1부터 checked 증가, stream event count는 별도; fold는 다른 topic·순서 위반·0 ref/version을 거절한다. 이벤트는 topic id, 생성자 내부 id, kind PRD, business version, 판단 topic version, source official event id·official/wording/official-topic 버전, body `ContentRef`, section별 ordered typed lineage(원본 event id, content ref, source/version, state/condition, agreeing member/statement id)를 가진다. 본문·handle 문자열을 이벤트에 복제하지 않는다. 각 lineage는 실제 렌더에 사용한 입력을 빠짐없이 명시하고 버전 없음을 임의로 만들지 않는다. 순수 decide/evolve와 canonical round-trip, topic 격리·번호·overflow·불변성 테스트를 추가한다.
- [x] **명령.** 신규 요청/receipt/함수 이름 `GenerateArtifactRequest`, `GenerateArtifactReceipt`, `generate_artifact`(계획 전용): topic id, command id, 선택 문자열, 사용자가 본 topic/official stream 및 generated stream expected version을 받는다. 문자열을 원문 제어문자 검사 후 trim·유효성 검사하고 정확히 `prd`만 허용; 사용자 자유 본문은 없다. `topic_command::person` → 순수 검증 → `topic_command_key`/길이 접두 SHA-256 digest(버전·선택 포함) → `member_snapshot` → 권한 → `lookup_idempotent` → 동일 snapshot fold 및 `OfficialState.version`과 요청 기대값 확인 → 결정적 context/render → 원자 commit 순서다. replay는 현재 공식/입력 변경 전이라도 현재 권한 확인 뒤 원래 receipt를 반환한다. 다른 digest는 Conflict. 공식 기록이 없다면 명확한 오류와 쓰기 0이다. expected는 topic stream, `agreement::official_stream_id`의 **`OfficialState.version`**, generated stream 및 사용된 source stream 버전; snapshot All guard는 새 source/공유/이의 stream의 phantom도 차단한다. 본문 한 개와 이벤트 한 개 및 receipt를 같은 `CommitBatch`에 쓰고 실패는 전부 rollback한다. stream/guard를 중복 선언하지 않는다.
- [x] **공식 내용 및 입력.** `official.rs`의 현 `official_content`와 신규 경로가 공유하는 snapshot 기반 공식 변환 helper를 추출한다. 최신 공식 기록은 `current_official` 정의를 따른다. `OfficialRecord`의 `event_id`, refs, `premises`, `agreements`와 `PremiseGraph`를 실제 이벤트 header 및 `ContentRef`/material citation 버전에 결합한다. 명시된 현재 공개 claim의 이의·분쟁과 조건을 S-02 공식 뷰의 `official::open_points` 의미에 맞게 빠짐없이 가져오되 viewer별 표시를 복제하지 않고 공통 허용 자료만 사용한다. evidence material은 인용 버전 및 현재 유효성 확인; 본문이 없어도 되는 metadata만으로 성공한 척하지 않는다. 비공개 자료의 ref·제목·존재·개수도 결과에 넣지 않는다. 공개 대상 데이터의 가시성/철회 변경 경합은 guard로 막는다.
- [x] **Renderer / lineage.** 순수 renderer(계획 전용)는 안정적인 ledger/명시 목록 순서, UTF-8·LF, 고정 heading과 구분자를 사용하고 시계·ID·해시맵 순회·생성자별 값·AI를 참조하지 않는다. 섹션 순서: `# PRD draft`, `## Official decision`, `## Conditions and uncertainty`, `## Premises and evidence`, `## Open dissent and unresolved points`, `## Unconfirmed`. 공식 문구 원문은 결정으로만 표시; 각 조건과 uncertainty는 명시 상태로 따로; `Conditional assumption`과 `If premise`는 조건으로 표시하고 이견은 `Unresolved`로 둔다. 채워지지 않은 PRD 요구/범위 등은 `Unconfirmed`이며 존재하지 않는 내용·동의·검증을 발명하지 않는다. 템플릿의 각 section은 입력 event/ref/version lineage를 가지고, 합의자는 본문이 아닌 읽기 시 현재 handle로 표시한다. 동일 입력은 byte-identical golden text; 줄바꿈·빈 값·두 종류 전제·미해결 이견·복수 evidence·순서·truncation을 별도 예제로 고정한다.
- [x] **읽기 / wire / S-10.** 신규 요청·결과·읽기 DTO 및 `Route::Artifacts`(`/topics/:topic_id/artifacts`), `ChangeKind::Artifact` 등의 모든 이름은 계획 전용이다. 요청은 unknown field 거부; 응답은 고정 키·numeric 버전·cursor·문자열/handle만, 내부 source id/ref는 숨긴다. 읽기에는 최신 및 이전 생성 순서, kind, draft version, source official/wording/topic 및 generated-from topic version, 문서 본문, section별 lineage·상태, 현재성·읽은 시각을 담는다. 생성 선택지는 PRD만; 상세 영역은 `artifact-panel` 방식의 접근 가능한 제목·목록과 닫힌 `<details>` 폼을 쓴다. 정확한 표지: `Artifacts (S-10)`, `PRD draft`, `Draft — not official content`, `Based on official decision content`, `Generation is not agreement or fact verification.`, `Lineage`, `No official content yet`, `Official content is required before generating a PRD draft.`, `No PRD drafts yet`, `Unconfirmed`, `Partial perspectives omitted`, `Review needed — sources changed since generation.`, `Source unavailable; draft cannot be displayed.` 생성 성공은 `PRD draft v{n} generated.`. 공식 문구·조건·불확실성과 PRD 본문을 별도 라벨로 보이며 공식 내용 링크를 제공한다. 공식 없음이면 생성 비활성 이유를 노출한다. S-02 머리에 링크 `Artifacts (S-10)` 하나만 추가하고 새 항상 열린 읽기는 추가하지 않는다. `article`은 쓰지 않는다.
- [x] **복구 / live.** 신규 component 이름은 계획 전용. 항상 mount된 S-10 controller가 정확한 wire 요청·command id·기대 버전을 소유하고, 조건부 폼/반영 데이터 갱신이 이를 drop하지 않는다. unknown outcome 중 새 생성 금지, 폼 밖 `Retry PRD generation to confirm`이 byte-identical request를 재전송한다. Reload/live는 unknown을 보존하고 확정 Conflict에서만 identity를 새로 만든다. 이 요청은 diff 기반이 아니지만 추후 diff 편집이 추가된다면 요청과 함께 baseline도 고정한다. reflected read 및 최소 cursor를 사용하고 `Topic`, `Agreement`, `Claim`, `Material`, `Share`, 신규 `Artifact` 등 실제 source 변경 종류만 약 300ms debounce하여 S-10에서 재조회한다. 권한 상실 시 이전 본문을 즉시 제거한다.
- [x] **새 영속 이벤트 exhaustive checklist.** domain `DomainEvent` canonical과 모든 exhaustive/no-op fold(`artifact`, comment, constitution, substrate 등), 신규 domain test와 새 `crates/domain/tests/golden/artifact_draft_generated.canonical.hex`(계획 전용 **1개만**), `event_wire` serde/reconstruction 및 `ledger_codec` decode, `legacy_identity`, application projections/anchoring/round_opening의 no-op, `ports/persistence.rs::workbench_topic_of`, memory `commit_memory`의 `belongs` 및 `_ =>` fallback 앞 명시 arm, PG·Turso `topic_store` 귀속·projection/no-op, 모든 cause/impact·`_` fallback, shared persistence conformance, `access` notification topic/decision, wire `ChangeKind` 및 server SSE 매핑을 확인한다. 기존 golden은 변경·재생성하지 않는다. 이벤트는 사안 귀속, imported artifact의 영향 이벤트로 오인하지 않는다.
- [x] **알림 판정표.** 신규 `NotificationDecision::Artifact`(계획 전용): 해당 topic 현재 구성원 → 내용 없는 `artifact`; 비구성원·다른 topic·제거된 구성원 → `None`. SSE `ChangeKind::Artifact`는 snake_case `artifact`, 기존 네 필드 envelope만 보낸다. replay와 live 모두 전달 시점의 현재 권한으로 재판정하고 본문·lineage·사람 식별자를 싣지 않는다. 새 attention 분류/항목은 없다.
- [x] **테스트.** domain 결정·canonical 신규 golden 1개, renderer golden text, application I/O 표 전체 및 서버 접근 테스트(현재 관련/비관련 구성원 JSON 동등, 비구성원/없는 사안 동일, UUID·Only-me·private session 누출 없음, 멀티라인 JSON 누출은 `containsJsonString`), 주체/제어문자 검증의 port 호출 0, 철회 및 누락, read 중 제거·경합, 정확한 batch와 guard, 모든 기존 공식/합의/주장/실행/import/S-09 불변을 고정한다. memory/PG/Turso 공용 conformance에 신규 시나리오(계획 전용)를 등록: 고정 두 실제 principal seed → 공식화·조건부/if premise·공개 versioned evidence → 생성·topic 귀속·원문 ContentRef → 양 구성원 동일 읽기 → replay/다른 digest → stale expected·새 공개 이의/공식화·구성원 제거 경합 → commit fault 단계별 body/event/receipt rollback → 타 사안 불변. 이후 입력 철회 시 읽기 차단도 검증한다. PG FK와 기존 conformance seed 패턴을 따른다.
- [x] **Browser / 문서.** `e2e/artifact-prd.spec.ts`에 정확히 3 tests를 등록: (1) 두 현재 구성원(한 명 비관련)의 공식화된 조건·if·공개 근거·미해결 이견 사안에서 PRD만 생성, S-10 양쪽 live 동일 계보/표지 및 S-08·S-02 불변; (2) 공식 없음·미지원/원문 제어문자·비구성원·Only-me/개인 세션 격리·입력 철회 후 차단(양성 fence 후 누출 부재); (3) `route.fetch()` 성공 후 `route.abort()`로 응답 유실, live 반영·Reload 뒤 복구 요청 body 바이트 동일, receipt 동일·초안 단 하나. 기존 `e2e/support.ts`의 닫힌 폼·reflected read·noLeaks 도구를 재사용하고 필요한 helper만 추가한다. `e2e/playwright.config.ts`의 `testMatch`에 등록한다. README에 S-02 링크·S-10의 범위/보안/초안 구별 및 새 spec을 기술하고 49→**50 spec**, `existing` 48→**49 spec**, backend stack당 127→**130 tests**로 갱신한다.

**Acceptance Criteria:**

- 공식 내용이 있는 사안에서 현재 구성원이 PRD만 명시 선택하면 양 구성원이 동일한 source versions·조건·불확실성·상태 있는 전제·공개 이견과 부분별 lineage를 보는 초안 한 버전을 얻고, 합의·검증·공식 산출물은 새로 생기지 않는다.
- 공식 없는 생성, 비구성원, 접근 상실, 원문 제어문자, stale/경합 및 응답 유실은 위 표대로 안전하게 처리되고 보호 입력의 내용·존재·개수가 새 표면에 나타나지 않는다.
- memory·PG·Turso가 동일한 귀속·멱등·guard·rollback·접근 결과를 보이며 기존 import/S-09와 기존 golden은 그대로다.

## Implementation Notes

- 도메인: `artifact/generated/{events,state,decide}.rs`. 사안별 UUID v5 stream(`GENERATED_ARTIFACT_NAMESPACE`), `DomainEvent::GeneratedArtifact(GeneratedArtifactEvent::DraftGenerated)`. 본문은 `ContentRef`, section별 `LineageEntry`(source 종류, event id, content ref, source/version, `LineageState`, member/statement id). fold는 다른 topic·번호 순서 위반·0 ref/version·section 순서 위반·overflow를 거절한다. 신규 golden은 `artifact_draft_generated.canonical.hex` 1개뿐이며 기존 hex는 바꾸지 않았다.
- 새 영속 이벤트 체크리스트: domain canonical, comment/constitution/substrate/artifact fold, access notification(`NotificationDecision::Artifact`), application `workbench_topic_of`·projections·anchoring·round_opening, testkit `commit_memory`의 `belongs` 명시 arm(`_ =>` 앞), adapters `event_wire`·`ledger_codec`·PG/Turso `topic_store`·`legacy_identity` 테스트, server SSE `ChangeKind::Artifact`(snake_case `artifact`), wire `ChangeKind::Artifact`.
- 응용: `services/artifact_generated/{commands,context,render,read,digest}`와 `official::official_content_of`(기존 `official_content_snapshot` 본문을 snapshot 기반 helper로 추출, public 함수 동작 불변). 생성은 계획된 순서(person → 원문 제어문자 검사 후 trim → digest → member_snapshot → replay → 공식/expected 확인 → context → render → 원자 commit)이며 `TopicSnapshotGuard::for_topic`의 All guard와 topic/official(`OfficialState.version`)/generated/사용 source stream expected를 선언한다. 읽기는 snapshot 하나와 light access 재확인 최대 한 번이다. 생성 당시 lineage를 현재 snapshot에서 같은 collector로 다시 계산해 달라졌으면 `ReviewNeeded`, 본문/입력을 읽을 수 없으면 `SourceUnavailable`(본문·section 없음).
- 보수적 선택(계획이 열어 둔 부분): 검증 오류 문구(`Choose the kind of artifact to generate.`, `Remove control characters from the artifact kind.`, `Only a PRD draft can be generated.`, `Only a person can generate an artifact draft.`), 공식 없음 확인이 stale 버전 확인보다 먼저, extraction 미확인 TopicMembers 자료는 근거에서 제외, 공개 이견 목록 상한 32개(초과분은 `Partial perspectives omitted`로 정확한 개수와 함께 표시), 전제 사슬 절단은 개수 0(알 수 없음)으로 표시, lineage 256개 초과 근거는 premise chain 누락으로 계산.
- wire/web: `ideapot_wire::artifact`, `crates/web/src/artifacts.rs`(안정된 `ArtifactRecords` controller가 요청·command id·기대 버전을 소유하고 폼 밖 `Retry PRD generation to confirm`으로 동일 요청을 재전송, Topic/Agreement/Claim/Material/Share/Artifact만 300ms debounce 재조회, 접근 상실 시 본문 즉시 제거), `Route::Artifacts`, S-02 head 링크 하나. 기존 `crates/web/src/command.rs` controller를 재사용했다.
- 테스트: domain 10(+access 알림 1), application 단위 9 + 통합 18 + notifications 1, adapters event_wire 1 + legacy_identity 1, 공용 conformance 시나리오 `artifact_generated`(memory·Turso·PG 통과), web 단위 9, server SSE 3, e2e `artifact-prd.spec.ts` 3 tests(playwright 등록, README 50 spec / existing 49 / 130 tests 갱신).
- 리뷰 후속 수정: (1) `crates/server/tests/artifact_access.rs` 추가(구성원 간 JSON 동일, 비구성원·없는 사안·잘못된 id·제거된 구성원 동일 `not found`, 검증/공식 없음/Conflict 오류 문구 매핑, UUID·개인 입력 누출 없음). (2) `OmissionKind::Evidence` 추가(본문 `premise evidence`와 계보 라벨 일치), 개수 0은 `count not known`으로 표시, 사슬 절단과 근거 누락을 둘 다 기록. (3) `LineageState::Premise { state, depth }`로 전제 사슬 깊이를 계보에 저장해 사슬이 짧아지면 `ReviewNeeded`(P→Q→X 후 P→X 테스트). (4) 결정적 렌더/계보 실패는 고정 문장 `A PRD draft cannot be composed from the current topic input.`의 `Invalid`로 매핑하고 진짜 접근 불가만 `Unavailable` 유지. 새 enum 값은 기존 golden을 바꾸지 않았다(golden 재생성 없음). 공식 기록 본문 전체 로딩(5번)은 보류.
- 검증: workspace clippy(`--features ideapot-adapters/pg,ideapot-adapters/turso`) `-D warnings`, wasm clippy, `cargo fmt --check` 통과.

## Plan Change Log

## Review Triage Log

- 독립 검토(reviewer, `/tmp/ideapot-71-review.diff`): blocker 없음, 5건.
  - 1 (medium, 서버 access 테스트 누락): 수정. `crates/server/tests/artifact_access.rs` 추가.
  - 2 (low, 계보 누락 표시의 count 0과 evidence/premise-chain 라벨 불일치): 수정. `OmissionKind::Evidence`, `count not known`.
  - 3 (low, 의존 깊이가 계보에 없어 단축된 사슬이 Current로 남음): 수정. `LineageState::Premise { state, depth }`.
  - 4 (low, 결정적 렌더·계보 실패가 `Unavailable`로 매핑되어 재시도만 남음): 수정. 고정 안전 문장의 `Invalid`로 매핑.
  - 5 (low, `official_content_of`가 이전 공식 기록 본문까지 읽음): 보류. 5.1과 공유하는 helper이며 `deferred-work.md`에 기록.
- 게이트: PG e2e 첫 실행에서 `sharing.spec.ts:24`가 1회 실패했다(철회 뒤 `Reload workbench` 클릭 직후 `noLeaks`가 reload 완료를 기다리지 않는 기존 테스트의 대기 부재). 단독 `--repeat-each=4` 4/4 통과, `e2e_pg` 단계 재실행 130 통과. `deferred-work.md`에 기록.

## Design Notes

- 최신 공식 기록 자체는 현재 결정으로 남을 수 있으나 현재 사안이 전진했거나 재논의 중일 수 있다. 그 standing과 원래 공식화 topic 버전, 생성 snapshot 버전을 구분하여 표시한다. 자동으로 `current agreement`라고 단정하지 않는다.
- 공식 기록은 공식화 당시 premise ID만 보유하고 이후 premise 상태는 바뀔 수 있으므로 생성 시점 상태와 event/version을 별도 스냅샷 lineage에 기록한다. 당시 상태를 공식화 시점의 상태로 소급하지 않는다.
- 같은 JSON 규칙을 유지하기 위해 작성자만 볼 수 있는 자료나 개인 공유는 제외한다. 소스가 공통 공개인지 판단 불가하면 보수적으로 제외하며 비가시 항목을 암시하는 수치를 만들지 않는다. 공개 누락은 종류·개수·허용 경로로 표시한다.

## Verification

구현자는 `local://impl-rules.md`의 정확한 build-target·직렬 cargo 정책 및 검증 규칙을 따른다. 구현 후 메인 검증자가 한 번 실행할 범위: `cargo check --workspace --all-targets --features ideapot-adapters/pg,ideapot-adapters/turso`, 관련 domain/application/wire/adapter/server/web 테스트, 공용 memory/PG/Turso conformance, fmt·clippy, 신규 browser 3건과 `ai-stale`, `private-revision`, `invariant-impact`, `topic-workbench`, `consensus` 회귀, 두 backend 전체 e2e. 새 golden만 생성하고 기존 hex는 유지한다.

## USER-DECISION DEFAULTS

1. 현재 사안 구성원인 사람 누구나 PRD를 선택·생성하며 비관련 구성원도 읽고 생성할 수 있다. 공식 산출물 표시는 이후 엔트리 3의 관련 구성원 전용 행동이다.
2. 기존 artifact 소유 모듈의 새 파생 하위 모듈과 사안당 단일 파생 stream을 사용하며 import stream과 번호를 공유하지 않는다.
3. 모든 구성원에게 같은 결과를 주기 위해 topic-members 공개 입력만 포함하고 개인·일부 수신자 공유 자료는 포함하지 않는다. 이를 통해 숨겨진 입력의 존재도 노출하지 않는다.
4. 생성 시 현재 공식 기록 하나와 그 명시 전제 사슬 및 공통 가시 미해결 지점을 선택한다. 공식화 당시 버전과 생성 당시 맥락/전제 상태를 구별한다.
5. 선택 문자열은 `prd` 하나만 허용하고 새 명시 생성마다 PRD 다음 버전을 만든다. 선택 없는 자동 생성은 없다.
6. 생성 판단의 동적 공개 입력 집합을 보호하기 위해 이 명령에 한해 topic-wide `All` snapshot guard를 사용한다.
7. 현재 접근 상실·철회·본문 누락 시 초안 본문을 숨기고, 허용된 입력의 버전 변경은 과거 초안과 `Review needed`를 함께 보인다.
8. S-10은 별도 `/topics/:topic_id/artifacts` 경로이며 S-02에는 링크만 추가한다. 생성 이벤트의 content-free 알림 종류는 `artifact`, attention 항목은 추가하지 않는다.
9. 템플릿은 고정 섹션과 `Unconfirmed`를 쓰고, 공통 가시 미해결 관점의 절단은 `Partial perspectives omitted`로 명시한다. 세부 부분 영향·갱신·공식 표시·다른 네 템플릿은 후속 엔트리에서 구현한다.
10. 새 browser spec은 3 tests로 고정하여 전체 50 spec / existing 49 / stack당 130 tests를 목표로 한다.

## Auto Run Result

- status: built. 기준 revision `8ad6ff7`.
- 게이트: fmt, clippy(workspace, s3, extract), workspace test 2222 passed, local/s3 blob, extraction, pg_ignored, conformance(memory/Turso/PG), xtask verify, wasm build/clippy, license 통과.
- e2e: Turso 130 passed, PG 130 passed(첫 실행의 `sharing.spec.ts` 1회 실패는 위 Review Triage Log 참고). README 기준 50 spec files / 49 `existing` / 130 tests per stack.
- 신규 이벤트 `GeneratedArtifact::DraftGenerated` golden 1개(`artifact_draft_generated.canonical.hex`), 기존 golden 변경 없음.
- 보류: 7.1 리뷰 5, `sharing.spec.ts` 대기 부재(`deferred-work.md`).
