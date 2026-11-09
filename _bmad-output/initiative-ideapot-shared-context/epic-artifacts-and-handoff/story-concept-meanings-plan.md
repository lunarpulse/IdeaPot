---
title: 'S-06 개념과 서로 다른 의미 기록'
type: 'feature'
ticket: '5'
created: '2026-11-07'
status: 'built'
baseline_revision: 'a5e649bd6b127c15e6f912a6bde284a3a64f8ada'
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
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-client-relay/story-client-relay-tracer-plan.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/DESIGN.md'
warnings: ['oversized']
deferred: []
---

표기: 아래 새 `concept` 경로·타입·함수·이벤트·문구는 모두 **계획 전용**이다. 기존 이름은 아래 Code Map에서 확인한 이름이다. 7.2는 구현 중, 7.3–7.4는 계획 전용 선행 작업이다. 7.4 완료 후 실제 코드를 다시 읽고 이 계획의 보안·행동 계약을 유지하며 구현 이름의 차이는 Implementation Notes에 기록한다.

<intent-contract>

## Intent

**Problem:** CAP-29의 같은 용어에 대한 독립적인 해석과 출처·정정 이력을 사안별로 기록하거나 S-06에서 비교할 수 없다. Capability Map은 `concept` 소유를 지정하지만 현재 domain에는 모듈이 없다.

**Approach:** 사안당 concept stream과 명시적 독립 의미 ID·버전 및 ContentRef 이력을 만들고 현재 구성원이 S-06에서 생성·추가·이유 있는 정정을 한다. OQ-6에 대한 승인 D4와 D5를 적용하며 그래프 DB나 형식 언어는 요구하지 않는다.

## Boundaries & Constraints

**Always:**

- 한 사안의 용어와 의미는 사용자 행동으로만 기록한다. 생성은 새 concept와 첫 meaning을 함께 만들고, 의미 추가는 **명시 선택한 concept** 아래 새 독립 meaning을 만든다. 철자가 같아도 생성 명령은 기존 concept를 찾거나 합치지 않는다. concept 번호와 meaning 번호는 사안 내 각각 단조 증가하는 별도 공개 handle이고 `(concept, meaning, version)`이 정확한 대상이다. 서로 다른 concept의 동일 철자도 별도 행이다. 의미 버전은 각 meaning마다 1부터 시작한다. 정정은 지정된 현재 version과 일치할 때 새 version을 추가하고 이전 내용·원 작성자·정정자·이유·출처를 보존한다. 이전 버전이나 다른 의미를 덮지 않는다.
- `ConceptCreated { topic_id, topic_version, concept, meaning, version: 1, term: ContentRef, text: ContentRef, author, sources }`, `MeaningAdded { topic_id, topic_version, concept, meaning, version: 1, text: ContentRef, author, sources }`, `MeaningCorrected { topic_id, topic_version, concept, meaning, previous_version, version, text: ContentRef, reason: ContentRef, author, sources }`를 nested `DomainEvent::Concept(ConceptEvent)`로 기록한다. 이름과 필드는 계획 전용이다. author는 내부 주체 UUID, 출력은 handle 또는 `a former member`다. 헤더의 event ID·recorded_at·causation/correlation과 함께 topic snapshot 버전을 보존한다. 각 meaning version의 sources는 **전체 교체된 명시 목록**이며 빈 목록도 허용한다. 정정 시 UI는 이전 목록을 초기값으로 제시하고 사용자의 선택을 기록한다. 비공개 source는 소유자의 명시 선택이 없으면 기존 목록에서 암묵적으로 복사하지 않는다.
- AD-4: 용어·의미·정정 이유 전부 별도 `ContentWrite`의 version 1 `ContentRef`만 이벤트에 넣는다. 짧은 용어도 원문이므로 inline 예외를 만들지 않는다. ContentWrite·event·receipt는 하나의 원자 commit이며 실패 시 모두 rollback한다. 기존 import/golden 바이트는 변경하지 않는다. 삭제/OQ-7 완료를 주장하지 않는다.
- 출처는 선택 사항, 최대 10개. `SourceRef`(계획 전용)는 `ClientStatement { statement: u64, version: u64 }` 또는 `Material { material_id: Uuid, version: u64 }`의 내부 참조만 보존한다. 사용자 표시·선택은 허용된 출처의 handle과 버전이며, 원문을 복사하거나 존재하지 않는 출처를 생성하지 않는다. 고객 진술 번호·version은 현재 S-11 기록에서 확인한다. 자료는 원래 사안의 실제 등록 및 요청 당시 버전과 현재 접근을 확인한다. 생성/정정 시 다른 사안·미존재·접근 불가·철회·오래된 선택은 같은 안전 오류로 거부한다. 목록 중복은 거부한다.
- 자료 선택 handle은 외부에 UUID를 주지 않는 **조회 snapshot 한정** 1부터의 정수다. 현재 viewer가 볼 수 있고 사용 가능한 자료만 안정적인 내부 ID 순으로 정렬해 번호를 부여하고, read 응답의 `candidate_snapshot` 위치와 각 후보의 버전을 요청에 함께 넣는다. 서버는 같은 위치의 snapshot에서 재구성한 후보에 대해서만 handle을 해석한다. 위치가 달라졌으면 새 후보로 다시 선택하게 Conflict 처리하며 다른 자료로 조용히 해석하지 않는다. 후보 번호는 영속 ID가 아니고 결과 이력에서는 제목·인용 버전과 접근 가능 상태만 표시한다. 진술은 기존 안정적인 statement 번호를 사용한다. 요청 digest에는 후보 snapshot, handle, 버전 및 모든 목록 순서를 포함한다. 숨은 자료는 다른 사람의 후보 목록·번호·개수에 영향을 주지 않는다.
- 개념의 용어·의미·정정 이유는 명시 게시하는 **사안 구성원 공유 내용**이다. S-06의 저장 행동 직전에 `This term, meaning and correction reason will be visible to all current topic members.`를 표시하고 작성자가 직접 입력·저장한다. private-session/Only-me 원문·요약·파생 내용은 자동 복사·제안·생성하지 않는다. 작성자가 사적 내용을 공유하고 싶다면 이 경고를 보고 명시적으로 입력·저장하는 것이 공유 행동이며, 사적 원문 자체의 권한은 바뀌지 않는다. 사적 출처 참조의 제목·handle·버전·존재·개수는 소유자 외에 공개하지 않는다. 소유자에게도 현재 접근이 있을 때만 보인다. 권한 철회/접근 상실 후 어느 viewer에게도 해당 출처를 노출하지 않는다. 사적 출처 유무에 따른 placeholder·count·timing oracle을 만들지 않는다. 공유 본문은 사적 출처의 자동 파생물이 아니라 명시 입력이므로 출처가 숨겨져도 공개 본문을 반환한다. 삭제된 개념 자체의 ContentRef는 조용히 빈 문자열로 바꾸지 않고 안전하게 실패한다.
- 현재 사안 구성원은 관련 여부·원 작성자 여부와 무관하게 사람 주체로 생성·의미 추가·정정할 수 있다. `topic_command::person` → 원문 제어문자 검사 → trim 및 길이 검사 → `member_snapshot` 권한 확인 → idempotent replay → 후보 해석/현재 버전 판정 → decide → 원자 commit 순서다. 제거된 구성원의 replay도 `not found`; 비구성원·없는 사안·잘못된 route ID는 동일 `not found`. 같은 command key와 digest는 같은 receipt, 다른 digest는 Conflict다. raw 입력의 `client_text_has_controls`를 trim **전** 검사한다. term은 한 줄 1–120자, meaning은 1–4000자, correction reason은 1–1000자(문자 수); 줄바꿈 허용 여부와 제어문자는 기존 `one_line`/`text_block` 및 wire helper의 동일 정책을 따른다. 공백만·초과·제어문자는 저장 및 port 호출 없이 거부한다.
- topic stream과 concept stream expected를 선언해 구성원 변경과 의미 동시 수정을 막는다. 출처 선택이 있으면 같은 snapshot에서 접근·해당 소스 버전을 판단하고 source stream expected 및 공유/후보 집합의 경쟁 변경을 막는 `TopicSnapshotGuardScope`의 적절한 guard를 적용한다. 후보 전체 집합을 위치로 고정하므로 출처 선택 명령에는 `All` guard가 필요하다. 출처 없는 명령에는 topic 전체 guard를 두지 않는다. stale meaning version·출처 snapshot은 Conflict, 빠지거나 권한 없는 출처는 안전한 동일 Invalid; commit 직전 변경도 Conflict다.
- 읽기는 full workbench snapshot 1회로 access·concept fold·viewer별 source 후보/출처 가시성을 판단하고 반환 직전 light access 재확인 최대 1회다. 보호 source는 매 읽기 현재 판정한다. DTO·DOM·에러·SSE에는 내부 topic 외 material·member·event·content UUID가 없다. 요청에는 기존 관례의 topic/command UUID만 허용한다. 열람 DTO는 handle·표시 텍스트·버전만 사용한다. 서로 다른 사람이 볼 수 있는 private source 목록은 달라도 공개 의미와 이력은 같다.
- AD-15: `NotificationDecision::Concept` 및 `ChangeKind::Concept`(계획 전용)로 내용 없는 사안 변경만 현재 구성원에게 전송한다. live와 replay 모두 현재 접근을 재판정하고 private source 정보는 전송하지 않는다. S-06만 Topic·Concept·Material·Share·ClientRelay 관련 변경을 약 300ms debounce하여 재조회한다. S-02에는 링크만 추가하고 별도 읽기·live 요청을 늘리지 않는다.

**Never:** 텍스트 유사성·동일 철자에 의한 자동 병합, 정정에서 작성자·버전 삭제, 보호 출처 추정/복사, 관계·주장·결정 연결 자동 생성, 새 합의·검증·정렬·실행·재논의·attention, AI 입력, 외부 전달, 새 migration/그래프 DB, 기존 golden `.hex` 재생성, 새 `serde_json::Value` 또는 `#[allow(clippy::...)]`는 금지한다. 7.6이 사람이 고른 의미 간 방향 관계·조건·출처와 claim/agreement 버전 연결을 확장한다. 7.7이 정정과 7.6 연결을 이용해 claim의 읽기 기반 `claim_review_need`, agreement 소유 재논의 및 `reconsideration::react`의 실행 정지, 산출물 영향과 같은 commit의 인과 반응을 구현한다. AD-3 표의 claim/agreement 반응을 이 엔트리가 이미 구현했다고 주장하지 않는다. 7.8 이후에만 versioned JSON 전달을 만든다.

## I/O & Edge-Case Matrix

| 상황 | 입력 / 상태 | 결과 |
|---|---|---|
| 독립 의미 | 구성원 A가 term `Account`와 뜻 A 생성; B가 해당 concept에 뜻 B 추가 | 뜻 A·B는 별도 meaning handle, 각 v1·기록자·선택 출처를 나란히 표시; 같은 철자의 새 concept도 별도 |
| 정정 | B가 A의 meaning v1을 이유와 새 출처로 정정 | 같은 meaning의 v2와 v1·최초 작성자·정정자·이유·각 버전 출처 유지; B의 별도 meaning 불변 |
| 유효성 | raw 앞뒤 제어문자, 공백, 121/4001/1001자, 출처 11개/중복 | 해당 안전 오류, 읽기·쓰기 없음; 정상 경계 허용 |
| 권한/재시도 | 비구성원·없는 사안; 성공 후 제거된 작성자의 같은 요청 | 모두 `not found`, replay·쓰기 없음; 현재 구성원의 동일 요청만 원 receipt |
| 경합 | 의미 예상 버전 stale, 선택 목록이나 출처/공유가 snapshot 후 변경 | Conflict, 이력·본문·receipt 부분 저장 없음; Reload와 재선택 |
| 사적 출처 | A가 자기 Only-me 자료를 명시 참조하고 게시; B가 조회 | A는 현재 권한이 있을 때 출처를 봄; B에게 출처 제목·버전·존재·개수는 전혀 없음; B는 명시 게시한 의미만 봄 |
| 출처 변경 | 인용된 자료 철회/접근 상실 또는 진술 정정 | 인용 당시 버전은 이력에 유지, 현재 접근 가능한 사용자에게만 현재 상태 구분; 보호된 출처의 존재도 공개하지 않음 |
| 응답 유실 | commit 성공 후 응답 소실, live 갱신과 Reload | 안정 controller가 동일 요청을 보존해 복구; receipt 동일, 이벤트 하나 |

</intent-contract>

## Code Map

- `crates/domain/src/lib.rs`, `crates/domain/src/client_relay/{events,state,decide}.rs` — 현재 `client_relay` nested 이벤트·stream·fold·판정 전례. 새 `crates/domain/src/concept/{mod,events,state,decide}.rs`와 `DomainEvent::Concept`는 계획 전용.
- `crates/application/src/services/topic_command.rs` — 실제 `TopicCommandPorts`, `person`, `member_snapshot`, `topic_command_key`, `length_prefixed`. `services/client_relay/{commands,read,digest}.rs`, `services/artifact_generated/{commands,read}.rs` — commit·인증된 reflected read·ContentRef 전례. 새 `services/concept.rs`와 하위 파일은 계획 전용.
- `crates/wire/src/client_relay.rs`, `workbench.rs` — 실제 statement 번호/버전과 material 내부 UUID·버전; 기존 material wire가 UUID를 포함하므로 새 concept DTO는 별도 viewer-scoped handle을 제공해야 한다. `crates/web/src/artifacts.rs`, `routes.rs` — 실제 S-10 reflected read·안정 controller와 S-02 route 링크 전례.
- `crates/application/src/ports/persistence.rs`, `testkit/commit_memory.rs`, `testkit/conformance/persistence.rs`; `crates/adapters/src/{event_wire,ledger_codec,legacy_identity}.rs`, `{pg,turso}/topic_store.rs` — ledger codec·topic 귀속·공유 persistence conformance 접점.
- `crates/domain/src/access.rs`, `crates/wire/src/lib.rs`, `crates/server/src/sse/mod.rs` — 현재 접근 기반 알림 및 내용 없는 SSE 접점. `e2e/support.ts`, `e2e/playwright.config.ts`, `README.md` — 브라우저 helper·등록·문서.

## Tasks & Acceptance

**Execution:**

- [ ] **Domain.** `crates/domain/src/concept/`에 events/state/decide 및 module export를 구현한다. 별도 고정 UUIDv5 namespace를 정하고 사안별 결정적 `concept_stream_id(topic_id)`로 기존 모든 stream namespace와 충돌하지 않게 한다. 각 event의 topic accessor, serde nested arm과 필드명 정렬 canonical encoding을 작성한다. fold는 다른 사안, 빠진 concept/meaning, 연속하지 않는 번호·version, 틀린 previous version, 잘못된 ContentRef, overflow를 거부한다. 두 handle의 카운터는 삭제나 철자로 재사용하지 않는다. 생성·추가·정정 순수 decide와 오류 매핑을 시험한다.
- [ ] **Commands.** `crates/application/src/services/concept.rs`(필요하면 `concept/{commands,read,digest}.rs`) 및 `services/mod.rs`, `application/src/lib.rs`에 등록한다. 세 명령의 request는 topic/command, 명시 대상 handle, text, source 선택, 정정의 expected version·reason을 포함한다. `topic_command` prelude를 재사용하고 길이 접두 SHA-256 digest에 명령별 고유 v1 tag와 모든 논리 입력을 순서대로 넣는다. source 없는 명령 expected는 topic+concept, 있는 명령은 추가 source stream과 All guard; source와 후보의 위치·접근을 commit에 묶는다. 이벤트 1개, ContentWrite는 생성 2·추가 1·정정 2개, receipt는 concept/meaning/version/cursor만. replay는 권한 후이며 다른 입력이면 Conflict. `ContentRef`가 없거나 fold가 손상된 경우 `Unavailable`, 대상 누락은 안전 Invalid, 비구성원은 NotFound. 공용 규칙 `local://impl-rules.md`를 따른다.
- [ ] **읽기·출처.** `ConceptService::read_reflected`(계획 전용)는 snapshot 하나, 현재 member 확인, stream/topic 검증 후 fold, 필요한 content fetch, source별 현재 `AccessService` 판정, 마지막 접근 재확인을 수행한다. 공유 본문을 최신 버전과 명시적인 과거 버전 배열로 내보내고 작성자·정정자를 `member_name`으로 표시한다. 같은 철자는 개념 handle 순, 같은 개념 내 meaning handle 순으로 그리며 텍스트로 그룹핑하지 않는다. source 후보는 viewer가 실제 볼 수 있는 material만 포함하며 일시 handle과 snapshot 위치·제목·버전을 반환한다. 진술 후보는 실제 statement 번호·버전으로 제공한다. 저장된 소유자 전용 출처는 현재 해당 viewer가 볼 수 있을 때에만 출력한다. 철회/비가시로 바뀐 source는 해당 viewer에게도 미노출하고 별도 숫자나 위치를 남기지 않는다. body 누락은 안전 실패한다.
- [ ] **Wire·UI.** 새 `crates/wire/src/concept.rs`와 wire `lib.rs`, 새 `crates/web/src/concept.rs`와 web `lib.rs`, `routes.rs`를 연결한다. 계획 전용 route `Route::Concepts { topic_id: String }`는 `/topics/:topic_id/concepts`, S-02 링크 `Concepts and relations (S-06)`이다. 새 요청은 `deny_unknown_fields`; 결과 DTO는 번호 handle과 cursor, 읽기 DTO는 schema_version 1·topic_version·read_at_micros·개념/의미/이력·허용 출처/후보를 포함한다. 모든 출력에 UUID가 없는지 테스트한다. S-06 전용 mockup은 없으므로 EXPERIENCE의 S-06/빈 상태 및 DESIGN의 relation-list를 따라 S-10 screen 패턴의 시맨틱 목록·키보드·텍스트 라벨을 쓴다. 관계는 7.6 전에는 빈 관계를 꾸며내지 않는다.
- [ ] **고정 UI 문구.** 제목 `Concepts and relations (S-06)`; 설명 `Different meanings remain separate; recording a meaning is not agreement or verification.`; 빈 상태 `No concepts in this topic yet.`; 폼 summary/버튼 `Create concept`, `Add meaning`, `Correct meaning`; 입력 label `Term`, `Meaning`, `Correction reason`, `Sources`, `Source version`; 각 버전 label `Meaning`, `Version`, `Recorded by`, `Sources`, `Correction reason`, `Previous versions`; 출처 없는 경우 `No visible sources.`라고 표시하지 않는다(사적 출처 존재 oracle 방지). 위 공개 경고를 각 폼에 표시한다. 상태 `Loading concepts…`, 성공 `Concept recorded.`, `Meaning added.`, `Meaning corrected.`, 오류 `Concepts could not be loaded.`, `The concept or source changed. Reload and choose again.`, `The selected source is unavailable.`를 고정한다. 상태/오류는 적절한 status/alert, 입력은 `<details>` 내부 label 연결, 유실 복구는 폼 밖에 둔다.
- [ ] **실패 복구.** `crates/web/src/concept.rs`의 항상 mount되는 records controller가 생성 요청, meaning handle로 key된 안정 항목 controller가 추가/정정 요청 및 정정 당시 source baseline을 소유한다. `crate::command`의 controller/recovery를 재사용해 live/Reload에서 unknown 결과 요청·source 선택 snapshot을 보존하고 정확히 같은 요청을 재전송한다. 확정 Conflict 이후에만 새 identity·source 선택을 만든다. 숨겨진 source를 가져오려고 재시도하지 않는다.
- [ ] **Exhaustive/호환.** `DomainEvent` canonical, domain fold 및 `comment.rs`, `artifact/mod.rs`, `constitution/mod.rs`, `substrate/mod.rs`, application projections/anchoring/round_opening의 exhaustive 또는 no-op 경로를 확인한다. `event_wire` type `Concept`, `ledger_codec`, `legacy_identity`, `workbench_topic_of`, memory `commit_memory::belongs`의 `_` fallback **앞** 귀속, PG/Turso `topic_store` topic attribution 및 projection no-op, cause/impact의 `_` fallback, notification decision, wire ChangeKind, SSE replay/live 모두 명시 점검한다. `crates/domain/tests/golden/concept_created.canonical.hex`, `meaning_added.canonical.hex`, `meaning_corrected.canonical.hex` 세 **새** golden만 추가하고 canonical/serde/wire/codec round-trip 및 기존 ledger decode를 시험한다. 기존 golden은 수정하지 않는다.
- [ ] **테스트.** domain과 application에서 표 전체, 독립 번호·버전·이전 author·reason·source, 같은 철자의 독립 concept, 잘못된 순서, 원문 제어문자(선행/후행 포함), 경계값, source 사안/버전/철회/권한, 이름 fallback, 비구성원과 없는 사안 동일 응답, 제거 후 replay, 같은 key 다른 digest, 동시 정정·구성원 제거·source 및 공유 경쟁, 원자 rollback, viewer별 DTO/DOM/SSE 비누출 및 source snapshot 뒤 후보 재정렬을 검사한다. counting reader로 full snapshot 1회·light 최대 1회를 확인한다. server 접근 테스트와 SSE live/replay 제거 후 차단을 포함한다.
- [ ] **공용 conformance.** `crates/application/src/testkit/conformance/persistence/concept.rs`(새)와 호출부에 같은 시나리오를 추가해 memory·PG·Turso에서 두 구성원이 생성→동일 term 의미 추가→다른 구성원이 v1 정정→v1/v2와 출처·작성자 재생을 검증한다. topic 귀속·다른 사안 격리, expected/guard 경합, 잘못된 source, source 접근 철회, 제거 후 replay 거부, 동일 replay와 다른 digest, commit fault의 event/content/receipt rollback, 이전 이벤트 호환을 공통 transcript로 고정한다.
- [ ] **브라우저·문서.** 새 `e2e/concept-meanings.spec.ts`(계획 전용)를 `existing`에 등록하고 정확히 3 tests: (1) 두 구성원이 동일 철자의 독립 의미 둘과 독립 concept를 만들고 출처·작성자·버전을 보며 타인 의미를 이유와 함께 정정, 이전 이력과 무관 의미를 검증; (2) Only-me 자료를 명시 출처로 선택한 소유자와 다른 구성원·비구성원의 응답/DOM 및 철회 후 비누출, 명시 게시 본문과 private 원문의 분리를 검증; (3) `route.fetch()` 후 abort로 응답 유실을 만들고 live/Reload 후 동일 요청 복구 및 중복 없음·제거된 구성원 replay 거부를 검증한다. 기존 `e2e/support.ts`의 closed-details·reflected read·noLeaks·계정 helper를 재사용하고 양성 접근 fence를 둔다. 7.4 목표 **53 전체 / 52 existing / stack당 141 tests** 대비 +1 / +1 / +3 = **54 / 53 / 144**. `README.md`에 S-02 링크·S-06 의미/정정·공유 경고·비공개 출처·범위와 spec 수를 문서화한다.

**Acceptance Criteria:**

- Given 두 현재 구성원과 같은 철자의 독립 의미, when 두 사람이 생성·추가하고 상대의 의미를 정정하면, then S-06에 각각의 작성자 handle·출처·독립 버전과 이전 버전·정정 이유가 표시되고 자동 병합되지 않는다.
- Given Only-me source를 선택한 작성자와 다른 구성원, when 명시 게시와 조회·철회가 발생하면, then 공유한 의미만 보이고 다른 사람에게 사적 출처 원문·제목·식별자·버전·존재가 노출되지 않는다.
- Given 성공한 명령과 제거된 구성원, when 같은 command를 재전송하면, then 권한 확인이 replay보다 앞서 `not found`이고 중복 이벤트가 없다.
- Given memory·PG·Turso와 새 이벤트, when 공용 conformance 및 codec/golden 검증을 수행하면, then 동일 transcript·원자성과 기존 바이트 호환이 유지되고 새 golden 세 개만 추가된다.
- Given 선행 7.4의 e2e 수, when 새 spec 3건이 두 backend stack에서 등록되어 실행되면, then 전체 54 spec·existing 53 spec·stack당 144 tests다.

## Implementation Notes

- 선행 이름 재확인(계획은 7.2–7.4 이전에 작성됨): 실제 커밋된 7.2–7.4 코드를 기준으로 구현했다. 구조는 `artifact/generated`의 전례를 따른다: domain `crates/domain/src/concept/{mod,events,state,decide}.rs`(`CONCEPT_NAMESPACE`/`concept_stream_id`는 기존 모든 stream namespace와 다른 UUIDv5, 시험으로 고정), 응용 `services/concept.rs`+`concept/{commands,digest,read,sources}.rs`(`TopicCommandPorts`·`person`·`member_snapshot`·`topic_command_key`·`length_prefixed` 재사용, `ConceptService::read_reflected`), wire `crates/wire/src/concept.rs`, web `crates/web/src/concept.rs`(`Route::Concepts`, S-10 `artifacts.rs`의 `ports()/service()/viewer()`·`use_controller`·`read_minimum`·`live_updates` 패턴), e2e는 실제 `support.ts` helper 재사용+S-06 helper 추가. `DomainEvent::Concept(ConceptEvent)`는 `ClientRelay`/`GeneratedArtifact` 바로 뒤에 추가했다. 이름 충돌로 계획의 `SourceRef`는 **`ConceptSource`**로 바꿨다(application 루트에 artifact `SourceRef`가 이미 있음).
- 새 persisted 이벤트 체크리스트(전부 점검): domain `DomainEvent` canonical(`Self::Concept`)·`artifact/mod.rs`·`comment.rs`·`constitution/mod.rs`·`substrate/mod.rs`·`round_opened_golden.rs`의 no-op 목록, `access.rs`(`notification_topic`, `NotificationDecision::Concept`, 현재 구성원만), application `workbench_topic_of`·projections(`artifact`,`comment`,`comment_thread`)·`anchoring`·`round_opening`(2곳), `testkit/commit_memory.rs` `belongs`의 `_` fallback **앞** 귀속 arm, adapters `event_wire`(타입 `Concept`)·`ledger_codec`(`"Concept"` decode)·PG/Turso `topic_store`의 projection no-op(귀속은 공용 `workbench_topic_of`)·`legacy_identity`(참조 재작성 대상 없음, 시험으로 고정), server `sse/mod.rs`(`NotificationDecision::Concept => ChangeKind::Concept`), wire `ChangeKind::Concept`(snake_case `concept`). cause/impact의 `_` fallback은 개념 이벤트가 원인이 아니므로 그대로 둔다(7.7). **새 golden 3개만 추가**(`concept_created`/`meaning_added`/`meaning_corrected.canonical.hex`); 기존 `.hex`는 수정하지 않았다.
- 의미 번호는 **사안 전체에서 단조 증가**하는 handle이고 한 개념에만 속한다(`state.meaning(concept, meaning)`은 다른 개념 아래의 번호를 찾지 못한다). concept 번호와 별도로 센다. 철자는 domain이 보지 않으며 어떤 경로도 텍스트로 병합하지 않는다. 정정은 `previous_version`이 현재 version이어야 한다(stale은 `Conflict`, 없는 대상은 고정 `Invalid`). fold는 다른 사안·다음이 아닌 번호·틀린 previous/version·0 참조·source 11개/중복·overflow를 상태 변경 없이 거부한다.
- 명령 순서(교훈 반영): `person` → **원문** 제어문자 검사(`client_text_has_controls`, trim 전; 용어는 한 줄, 의미·이유는 줄바꿈 허용) → trim·길이(120/4000/1000문자) → source 목록 형태(10개·0·중복; port 호출 없음) → `member_snapshot`(비구성원·없는 사안 `not found`) → **idempotent replay**(인가 뒤) → 같은 snapshot에서 concept fold·source 후보 해석 → decide → 원자 commit. 같은 key·다른 digest는 replay 조회가 `Conflict`. digest는 명령별 v1 tag(`concept-create-v1`/`concept-add-meaning-v1`/`concept-correct-meaning-v1`)+길이 접두 텍스트+(source가 있을 때만) 후보 snapshot·개수·각 선택의 종류/handle/version 순서. 요청당 `workbench_snapshot` 1회; 읽기는 snapshot 1회+light recheck 1회(counting reader 시험).
- **후보 snapshot은 원장 위치가 아니라 viewer 후보 집합의 53비트 해시**다(계획의 "snapshot 위치"에서 변경). 이유: `authorization_position`은 전역 최대 sequence라 다른 사안의 쓰기에도 움직여 허위 Conflict를 만들고, 사안 이벤트 수는 다른 구성원의 비공개 활동을 드러낸다. 해시는 viewer가 인용할 수 있는 자료(id+version)와 진술(번호+version)만 입력으로 하므로 숨은 활동이 후보 목록·번호·개수·snapshot을 바꾸지 않는다(시험: 다른 구성원의 비공개 등록·수정·철회 뒤에도 B의 후보·snapshot 동일). JSON 수 정확도를 위해 53비트로 마스크했다. 후보 번호는 후보 id 순 1부터. 해시가 다르면 `Conflict`; 후보가 아니거나 version이 다르거나 진술이 없으면 고정 `Invalid`(`The selected source is unavailable.`)로 비구성원·숨은 자료와 구별되지 않는다.
- 후보 자격(보수적): 자료는 viewer가 현재 볼 수 있고(`material_visible`) 철회·접근 상실·추출 미확인이 아니며 **TopicMembers 자료이거나 viewer 본인의 Only-me 자료**일 때만 후보다(다른 구성원이 나에게 공유한 비공개 자료도 후보가 아니다). 진술은 모든 진술(대체된 것 포함)을 현재 wording version으로 제시한다. 정정 시 옛 version의 인용은 암묵 복사하지 않으며 새 목록이 전체 교체다.
- 읽기 가시성: 각 version의 source는 viewer의 현재 후보에 속할 때만 출력된다(비공개 자료는 소유자만, 철회·상실·비구성원이면 모든 viewer에게 없음). placeholder·개수·위치·`No visible sources.` 없음. 공유 본문(용어·의미·이유·기록자)은 viewer와 무관하게 동일하며 시험이 비공개 인용 유무 대조 사안과 `json` 바이트 동일을 확인한다. 저장 이벤트는 자료 id+version만 갖고 제목·본문을 갖지 않는다. 본문 누락은 읽기 전체 `Unavailable`(빈 문자열 금지). 탈퇴한 기록자는 `a former member`.
- 동시성: source 없는 명령은 topic+concept stream expected만(topic-wide guard 없음; 무관한 자료·진술 쓰기에 conflict하지 않음을 시험), source 선택 명령은 인용 stream(자료 stream=자료 id, relay stream)의 judged version과 `TopicSnapshotGuardScope::All`을 더한다(자료 수정·신규 자료·신규 진술 후 commit은 `Conflict`, 시험). 구성원 제거·concept 동시 쓰기는 topic/concept expected로 `Conflict`.
- 오류 문구(계획 고정 문구 외 추가, 모두 고정): `Choose at most 10 sources.`, `Choose each source only once.`, `That concept or meaning is not in this topic.`, 결정적 도메인 거절은 `The concept cannot be recorded from the current topic input.`(상세 없음). 비사람 `Only a person can record concepts and meanings.`.
- wire/web(실제 코드와의 차이): `ConceptsWire`에는 계획의 항목 외 시각·내부 topic version을 넣지 않았다(이력 표시는 version·기록자·이유·출처). 자료 출처의 `handle`은 한 번의 읽기 후보 번호이며 UI는 번호를 보여주지 않고 제목을 보여준다. add-meaning controller는 meaning이 아니라 **concept handle로 key된 안정 항목**이 소유한다(plan은 meaning handle 항목이 추가/정정을 모두 소유한다고 했으나 추가는 concept 대상이다). 정정 폼 본문은 미리 채우지 않고 source만 아직 선택 가능한 것(진술=같은 version, 자료=cited==current & 후보)을 미리 선택한다. 첫 편집이 draft version·source 선택·후보 snapshot을 고정(6.4 교훈)하며 소스 선택 순서는 정규(자료 handle순→진술 번호순)라 재전송 digest가 같다. 접근 상실 시 item controller는 항목과 함께 사라지고 생성 recovery만 남는다(서버가 어차피 거절). S-02에는 링크만 추가했고 새 읽기·live는 없다.
- 시험(추가): domain `concept` +14 및 `access` 알림 +1; 응용 `concept` 통합 +25(독립 의미·같은 철자, 정정·보존, 배치 내용·선언, 검증 표, 경계, 대상·stale, 비구성원/없는 사안, replay·제거 후 replay, 원자 rollback 5단계×3명령, 동시성 4건, 후보 snapshot 53비트, source 6건(후보 번호·사적·숨은 활동 불변·공유된 사적 자료·철회·정정 시 비복사), 읽기 1회·누락 본문·사안 격리) + 단위 +1 + `notifications` +1; 공용 conformance `concept`(memory·PG·Turso 모두 통과, transcript 한 줄 추가); wire +3; adapters `event_wire` +1·`legacy_identity` +1; server `concept_access` +1·SSE +3(replay·live·kind); web +27; e2e +3. 기존 시험은 수정하지 않았다.
- e2e 문서: `e2e/concept-meanings.spec.ts`(정확히 3 tests)를 `existing`에 등록, README 수치는 실제 README/`playwright --list`로 재계산해 7.4 후 **53 전체 / 52 existing / stack당 141 → 54 / 53 / 144**(계획과 일치). 관련 shared helper는 `support.ts`에 문서화해 추가했다.
- 리뷰 반영(7.5 review 1): (1) 저장된 Concept 이벤트가 이 사안의 concept stream/topic과 다르면 `fold_concepts`가 건너뛰지 않고 `Unavailable`(시험: 다른 stream에 재커밋한 이벤트). (2) domain 검증은 이제 모든 본문 ContentRef가 **version 1**이어야 한다(AD-4: 용어·의미·이유는 각각 새 ContentWrite; 0·2 이상 거부, fold 포함). (3) source 중복은 domain도 app처럼 (종류, 번호/자료)로 판정(같은 출처를 두 version으로 두 번 넣는 것도 중복), 개수→0 참조→중복 순서; app/domain 한도와 wire 한도 일치 시험, `CONCEPT_CANDIDATE_SNAPSHOT_MAX`(2^53−1)를 wire 상수·시험으로 고정. (4) 시험 보강: source 동반 명령의 동일 재시도는 후보 집합·출처 변경 뒤에도 원 receipt(replay가 해석보다 앞), 공유(grant) 경합은 All guard로 Conflict, 대체된 진술도 현재 wording version으로 인용 가능, `concept_stored`가 개념 이벤트 JSON·canonical 바이트·본문을 실제로 훑는다, 공용 conformance에 source 동반 AddMeaning/CorrectMeaning(expected 선언·All guard·digest·재시도) 추가(memory·PG·Turso). (5) 반박: "정정 폼은 사적 출처를 기본 해제해야 한다"는 계획과 다르다 — 계약은 "정정 시 UI는 이전 목록을 초기값으로 제시하고 사용자의 선택을 기록"하며 본문 저장이 소유자의 명시 행동이므로 `preselected()`를 유지했다(타인의 비공개 출처는 목록에 없어 복사되지 않는다). 읽기 payload의 이력 무제한은 의도된 범위(계획에 한도 없음)로 기록만 한다. 웹/e2e 반영은 아래 별도 항목.
- 미검증/주의: 이 환경의 stock `docker compose build`는 builder 안의 `dx bundle`이 wasm-opt 내려받기에 실패했다(인프라 문제로 repo 변경 없음); 구현자는 repo 밖의 로컬 복사 Dockerfile/override로 PG compose e2e를 돌렸다. Turso stack e2e와 전체 e2e는 실행하지 않았다.


## Plan Change Log

- 2026-11-09: 계획의 "후보 snapshot 위치"를 원장 위치 대신 viewer 후보 집합의 53비트 해시로 구현했다(전역 위치는 다른 사안·비공개 활동으로 움직이고 사안 이벤트 수는 숨은 활동을 드러냄). Conflict·digest·guard 계약은 그대로다.
- 2026-11-09: 계획의 `SourceRef`를 `ConceptSource`로 개명했다(기존 artifact `SourceRef`와 application 루트 충돌). 이벤트 필드·직렬화·canonical은 계획대로다.
- 2026-11-09: 의미 번호를 사안 전체 단조 증가로 정했다(계획: "사안 내 각각 단조 증가"). 후보 자격은 TopicMembers 자료와 본인 Only-me 자료로 제한했다(공유받은 타인의 비공개 자료는 후보 아님).
- 2026-11-09: add-meaning 요청의 controller 소유를 meaning 항목이 아닌 concept 항목으로 두었고, 정정 폼 본문은 미리 채우지 않는다(source만 선택 가능한 것을 미리 선택).
- 2026-11-09: 계획의 고정 UI 오류 문구 3개 외에 서버 고정 Invalid 문구 4개(출처 10개 초과·중복·대상 없음·기록 불가)를 추가했다.
- 2026-11-09: 리뷰 반영으로 domain 본문 ContentRef를 version 1로 강제하고 source 중복 판정을 (종류, 번호)로 통일했으며, 변조된 concept 이벤트는 fold를 `Unavailable`로 만든다(저장 바이트·golden 불변).

## Review Triage Log

- 독립 검토(`bmad-code-review` thorough, 두 청크; 구현자 sonnet-5.5와 다른 gpt-6.1-sol: edge-case-hunter(A,B)·intent-alignment, glm-5.3: blind-hunter(A,B)·verification-gap).
  - 수정: 고정된 선택·snapshot으로 제출해 stale 선택이 서버 Conflict가 되게 함과 explicit Reload 뒤 correction pick 초기화, 읽기 실패 뒤 철회된 Only-me 출처 비표시, 불일치 Concept 이벤트를 `Unavailable`로 처리하고 domain이 본문 ContentRef를 version 1로 강제, 출처 중복 규칙(domain/app)과 10개 상한·53-bit snapshot 상한의 일치, 제목 없는 material 고정 문구, 출처 포함 재시도의 원 receipt 반환·공유 경합·superseded 진술 테스트, 공유 conformance의 출처 포함 add/correct, `concept_stored` 오라클, module doc 정정, add-meaning 응답 유실 e2e.
  - 반증: 이전 출처를 정정 form에서 미리 선택하지 말아야 한다는 지적(계획이 이전 목록을 초기값으로 제시하고 사용자의 선택을 기록하도록 정함; 소유자가 아니면 목록에 보이지 않음).
  - 보류(`deferred-work.md`): helper 3중 복제, `ConceptSource` canonical 모양, 읽기 payload 무한 증가, 일부 e2e, 정리 후보, docker 빌드 환경 문제.
- 게이트: 모두 통과(첫 실행). docker 이미지는 GitHub binaryen 에셋 504 때문에 `/tmp`의 dx tools 사전 복사 override로 빌드했다(저장소 파일 변경 없음).

## Design Notes

- private provenance는 공개 concept의 본문을 만들 때 자동으로 읽거나 옮기는 입력이 아니라 작성자가 선택한 보호 참조다. 참조 표시 자체가 민감하므로 보이지 않는 참조에는 placeholder도 내지 않는다. 사용자가 명시 게시한 내용의 책임과 원본 접근 권한은 별개다.
- 기존 material DTO는 UUID를 사용하므로 새 화면에서는 viewer별 snapshot 후보 번호를 새로 제공한다. 숫자는 해당 snapshot에서만 유효하며 All guard와 위치 확인을 통해 권한 변경이나 정렬 변경 뒤 다른 자료로 오인되는 일을 막는다. 이미 commit된 요청은 현재 구성원 확인 뒤 원 digest로 먼저 replay한다.
- AD-3의 개념 정정 반응은 7.7의 원인 event ID 기반 연결에서 구현한다. 지금은 source와 version을 보존하되 영향이 없다고 단정하지 않는다. D4의 관계·교환은 각각 7.6·7.8 이후의 범위다.

## Verification

구현 후 메인 검증자가 `local://impl-rules.md`의 target 환경과 직렬 cargo 규칙을 적용한다: `cargo check --workspace --all-targets --features ideapot-adapters/pg,ideapot-adapters/turso`, 관련 domain/application/wire/adapter/server/web tests, memory·PG·Turso persistence conformance, fmt·clippy, 신규 browser 3건과 기존 `ai-stale`, `private-revision`, `invariant-impact`, `topic-workbench`, `consensus` 회귀 및 양 backend 전체 e2e. 각 실행의 명령·exit·시간·로그와 미검증을 기록한다.

## USER-DECISION DEFAULTS

1. 승인 D4/OQ-6: 사안별 구조화된 용어·독립 의미·출처·버전을 ledger에 기록하며 같은 철자를 자동 병합하지 않는다. 방향 관계와 versioned JSON은 후속 엔트리다.
2. 승인 D5: 현재 구성원 누구나 생성·의미 추가·이유 있는 정정을 하며 최초 작성자·정정자·이전 버전을 보존한다.
3. 용어·의미·정정 이유는 모두 ContentRef로 저장하고 concept 및 meaning 번호와 의미별 버전으로 식별한다.
4. 개념 내용은 작성자의 명시 게시로 사안 구성원에게 공유한다. 사적 원문은 자동 복사하지 않고 사적 출처 참조는 현재 권한 있는 소유자에게만 보이며 다른 사람에게 존재도 드러내지 않는다.
5. 자료 선택은 viewer별 snapshot 한정 번호와 version으로 주소 지정하고 snapshot/접근 경합을 거부한다. 진술은 기존 statement 번호와 version을 사용한다.
6. 현재 구성원 인가를 replay보다 먼저 검사하며, source 없는 명령은 topic/concept expected, source 선택 명령은 추가 source expected와 All guard를 사용한다.
7. S-06 별도 route와 S-02 링크, 접근 가능한 텍스트 기반 목록, 내용 없는 현재 구성원 SSE 및 정확한 요청의 응답 유실 복구를 쓴다.
8. 7.6은 명시 관계·조건·주장/결정 연결, 7.7은 정정 영향·재논의·실행 반응, 7.8 이후는 JSON 전달을 구현한다. 이 엔트리는 이들을 미리 주장하지 않는다.
9. 신규 browser spec 3건으로 선행 목표 대비 전체 54 specs / existing 53 specs / backend stack당 144 tests를 목표로 한다.

## Auto Run Result

- status: built. 기준 revision `a5e649b`.
- 게이트: fmt, clippy(workspace, s3, extract), workspace test 2422 passed, local/s3 blob, extraction, pg_ignored, conformance(memory/Turso/PG), xtask verify, wasm build/clippy, license 통과.
- e2e: PG 144 passed, Turso 144 passed. README 기준 54 spec files / 53 `existing` / 144 tests per stack.
- 새 이벤트 3개(`DomainEvent::Concept` 아래), 새 golden 3개(`concept_*`), 기존 golden 변경 없음.
- 리뷰: 구현자 sonnet-5.5와 다른 gpt-6.1-sol, glm-5.3의 `bmad-code-review` thorough. 보류 항목은 `deferred-work.md`.
- 환경: `docker compose build`가 GitHub binaryen 에셋 504로 실패해 게이트 e2e는 `COMPOSE_FILE=docker-compose.yml:/tmp/e2e-gate-override.yml BUILDX_BAKE_ENTITLEMENTS_FS=0`로 실행했다.
