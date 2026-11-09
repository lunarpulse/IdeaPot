---
title: 'S-06 개념 관계·조건과 주장·결정 연결'
type: 'feature'
ticket: '6'
created: '2026-11-08'
status: 'built'
baseline_revision: 'ccfcd5b39d701d5f2bccafad9880373b139fb1c4'
route: 'full'
route_source: 'auto'
risk: 'high'
review: 'quick'
review_source: 'pinned'
lenses_ran: []
review_loop_iteration: 0
followup_review_recommended: false
context:
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-artifacts-and-handoff/story-concept-meanings-plan.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-artifacts-and-handoff/epic-artifacts-and-handoff.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-artifacts-and-handoff/tickets.toml'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/DESIGN.md'
warnings: ['oversized']
deferred: []
---

표기: `concept` 모듈·S-06 및 7.5의 타입은 **선행 계획 전용**이며 아직 구현 전이다. 아래 새 이벤트·DTO·함수·화면 문구도 **계획 전용**이다. 7.5 완료 후 실제 이름을 다시 확인하고 그 계약을 보존하여 구현한다. 기존 코드 이름은 Code Map에만 확인된 것으로 적었다. 이 엔트리는 7.5 완료 후 시작한다.

<intent-contract>

## Intent

**Problem:** 서로 다른 의미 사이의 조건부 관계와 기존 주장·결정·진술을 사람이 기록한 맥락으로 연결해 탐색할 수 없다. 조건과 if 전제가 사실로 오인되거나 비공개 대상의 존재가 연결을 통해 누출되어서는 안 된다.

**Approach:** 7.5의 사안별 `concept` stream에 버전 있는 방향 관계와 의미→기존 객체 연결을 명시 기록하고 S-06 relation-list에서 출처·조건·이력과 대상의 실제 상태를 분리해 보여준다. D4/OQ-6 및 D5의 승인된 권장안을 따른다.

## Boundaries & Constraints

**Always:**

- 사람만 관계/연결을 생성·정정·철회한다. 관계 양 끝은 `(concept handle, meaning handle, meaning version)`이며 같은 사안의 현재 의미 버전이어야 한다. 의미를 정정해도 과거에 선택한 버전을 재지정하지 않는다. 관계 type은 닫힌 `DependsOn`(출발 의미가 도착 의미에 의존), `Disputes`(출발이 도착에 이견), `RelatedTo`(출발에서 도착으로 관련 기록) 세 값이다. 방향은 모든 값에서 명시적이며 역방향은 생성하지 않는다. 조건 선택 텍스트는 빈 값이면 조건 없음, 있으면 1–4000자이고 어디에도 사실로 승격하지 않는다. 출처는 7.5의 명시 선택 `SourceRef`와 동일한 최대 10개·현재 접근·snapshot·비공개 정책이다.
- 자기 자신(같은 meaning handle, 버전 무관) 관계는 거부한다. 두 개 이상의 의미를 통한 cycle은 허용하고 추론·전이 확장 없이 직접 기록만 표시한다. 활성 관계의 중복 키는 `(출발 meaning, 도착 meaning, type)`으로 버전·조건·출처를 무시한다. 동일 키의 새 생성과 정정은 거부하고 기존 관계를 정정하게 한다. 방향을 바꾼 것은 별개다. 철회된 키는 새 관계로 재생성할 수 있으며 이전 이력은 별도 보존한다. 읽기·탐색은 순회하지 않고 직접 행만 표시한다.
- 관계와 링크는 각각 사안별 독립 ID와 v1부터의 단조 version, 최초 작성자, 각 변경자·기록 시각·topic version을 가진다. `RelationRecorded`, `RelationCorrected`, `RelationRetracted`, `MeaningLinkRecorded`, `MeaningLinkCorrected`, `MeaningLinkRetracted`(모두 계획 전용) 각각을 `DomainEvent::Concept`의 자기 stream에 추가한다. 생성은 전체 대상·type·조건·출처, 정정은 이전 version·새 전체 값·필수 이유, 철회는 이전 version·필수 이유를 기록한다. 철회 후 정정/재철회는 거부한다. 최초 작성·각 version·철회 사실 및 이유는 덮어쓰지 않는다. 이벤트 header의 event ID·causation/correlation·시간을 보존한다. 사유 1–1000자, 선택 조건 1–4000자, 모든 사용자 텍스트는 raw 제어문자를 trim 전에 7.5와 같은 정책으로 검사하고 `ContentWrite`/`ContentRef`로만 저장한다. 이벤트·본문·receipt는 원자 commit이다.
- 링크 출발은 의미의 명시 version이고 대상은 같은 사안의 실제 **claim**, **decision wording**, **official record**, **client statement** 중 하나다. 대상과 근거는 다르다: 링크 생성이 출처·근거를 자동 부여하거나 claim 상태를 바꾸지 않는다. 링크는 선택적 조건과 7.5 출처를 갖는다. 동일 활성 `(meaning handle, target kind, target identity)`는 버전·조건·출처와 무관하게 중복 거부; 정정은 다른 활성 링크와 충돌하지 않는 새 전체 값으로 교체하고 철회 후 재생성은 새 ID로 남긴다. relation/link의 정정은 이전 version을 명시하고 현재 endpoint/target/source 재검증을 통과해야 한다. 철회는 관계/링크의 현재 version과 이유만 필요하며 숨겨진 대상을 재노출하지 않는다.
- DTO는 내부 UUID를 내보내지 않는다. 기존 claim의 `claim_id: Uuid`를 새 DTO에 그대로 싣지 않는다. viewer에게 실제 보이는 claim만 내부 ID 순으로 정렬한 snapshot 한정 숫자 handle과 `candidate_snapshot`, claim version을 제공하고 요청에서 이 셋으로 같은 snapshot의 내부 UUID를 해석한다. 링크 이력의 claim도 현 viewer별 가시 행만 다시 번호를 부여하며 숫자는 snapshot을 넘는 영속 식별자가 아니다. decision은 사안당 기존 `decision_stream_id(topic_id)`의 `wording_version`, official은 `official_version`과 그 기록의 `wording_version`·당시 topic version, statement는 S-11의 `statement` 번호와 version을 쓴다. 서로 다른 버전의 정체성을 혼동하지 않는다. 링크 자체는 내부 영속 ID를 쓰되 DTO에는 viewer별 가시 링크만 snapshot 한정 handle로 정렬·번호 부여한다. 후보 및 링크 handle은 숨은 항목이 번호·개수·순서에 영향을 주지 않게 **필터 후** 부여한다.
- 새로 선택할 대상은 현재 접근 가능하고 현재 유효한 버전이어야 한다. claim의 review version, decision의 wording version, official record의 현재 official version 및 standing, statement의 현재 version·supersession을 같은 snapshot에서 검증한다. 옛 공식/대체된 진술을 새 대상으로 선택하지 않는다. 저장 뒤 대상 변경은 연결된 원래 버전을 보존하며, 현재 볼 권한이 있는 경우 `Recorded version`과 `Current version`/`Changed`를 구분한다. 원래 버전의 본문을 실제 이력에서 복원할 수 없으면 버전 참조만 보이고 현재 본문을 옛 버전으로 가장하지 않는다. 철회/접근 상실 대상은 해당 viewer에겐 링크 행 자체와 제목·type·version·존재·개수·placeholder를 전혀 반환하지 않는다. 권한 상실은 반박이 아니다. 조건과 작성자가 직접 게시한 관계 본문은 자동으로 private 내용에서 생성하지 않는다.
- 현재 사안 구성원 누구나 관련자·원 작성자 여부와 무관하게 명령 가능하다. `person` → raw 검증 → trim/길이 검증 → `member_snapshot` 인가 → idempotent replay → 후보·버전·접근 검증 → decide → 원자 commit 순서다. 비구성원·없는 사안·잘못된 route는 같은 `not found`, 제거된 구성원은 성공한 요청도 replay 불가. 같은 key+전체 입력 digest는 기존 receipt, 다른 digest는 Conflict. 숨은/없는/다른 사안 대상은 동일 안전 오류이며 조건·이유·source·snapshot·handle·version·type·방향을 digest에 포함한다.
- 모든 쓰기는 topic·concept stream expected를 선언한다. 새 대상이나 source를 선택하는 명령은 같은 full snapshot에서 판정하고 대상·source의 실제 소유 stream expected도 선언하며, 후보 집합과 접근/공유 grant·철회가 최종 snapshot과 commit 사이 바뀌지 않게 `TopicSnapshotGuardScope::All`을 적용한다. 대상이 이동하거나 버전/standing/후보 snapshot이 stale이면 Conflict; 없는/접근 불가 대상은 같은 안전 Invalid. commit 경합은 Conflict, 부분 기록 없음. 후보를 쓰지 않는 철회에는 topic/concept expected만 두고 불필요한 전체 guard를 두지 않는다. replay는 인가 후 대상 재판정보다 먼저 한다.
- 읽기 하나당 full workbench snapshot 최대 1회와 반환 직전 light access 재확인 최대 1회를 쓴다. 관계 source 및 링크 target을 viewer별 현재 `AccessService` 정책으로 필터한다. 링크 접근 상실이 DTO·DOM·오류·SSE·내비게이션 및 노출 개수에 나타나지 않도록 한다. 권한 있는 행만 표시하고 private 원문·제목·식별자·존재를 우회하지 않는다. 내용 없는 7.5 Concept 알림을 재사용하고 live/replay에서 현재 자격을 재확인한다. S-06 관련 변경만 약 300ms debounce한다.

**Never:** 자동 관계·역방향·동일 철자 병합·추론, 조건/if 전제의 사실 전환, 인용을 검증으로 해석, claim/agreement/source 소유 stream에 쓰기, 새 합의·검증·정렬·재논의·실행·attention 또는 AI 입력·외부 전달, 그래프 DB/형식 언어/migration, 기존 golden 수정, `serde_json::Value`·새 `#[allow(clippy::...)]`를 금지한다. AD-3 개념 정정→claim/agreement 반응과 S-09 영향은 7.7이 소유 경로로 구현하며 이 엔트리는 연결 및 버전만 보존한다. JSON 교환은 7.8 이후다.

## I/O & Edge-Case Matrix

| 상황 | 입력 / 상태 | 결과 |
|---|---|---|
| 방향·조건 | A v1 → B v1 `DependsOn`, 조건과 출처 | A→B만 관계·버전·기록자·조건·가시 출처 표시, 역방향이나 사실 생성 없음 |
| 분리 상태 | claim이 ConditionalAssumption/IfPremise 또는 decision에 조건·불확실성 보유 | 기존 상태·조건 그대로 표시, 검증 사실·합의나 링크 근거로 바꾸지 않음 |
| 중복·순환 | 자기 관계, 같은 활성 키, A→B→A | 앞 둘 거부, cycle 허용하되 직접 행만 표시; 철회 뒤 새 ID로 재생성 가능 |
| 이력 | 다른 구성원이 현재 v1을 이유와 함께 정정 후 철회 | v2와 철회 이력·작성자·이유 보존, stale version 및 철회된 항목의 재정정 거부 |
| 대상 경합 | claim review, decision 변경, official 교체, statement 정정/대체, source 접근 변경이 선택 후 또는 commit 직전 발생 | stale는 Conflict, 접근 불가는 동일 안전 오류, event/content/receipt 부분 저장 없음 |
| 비공개 경계 | A만 볼 수 있는 source/target에 연결 후 B 조회 또는 A의 접근 철회 | B와 철회된 A에게 보호된 참조/행·개수·placeholder 없음; 명시 공개된 의미와 허용 관계는 유지 |
| replay | 성공 후 A 제거; 같은 key의 변경된 본문 | 제거된 A는 not found; 현 구성원 동일 요청만 원 receipt, 다른 digest Conflict |
| 응답 유실 | 저장 성공 후 응답만 유실되고 live/Reload 발생 | 안정 controller의 정확한 원 요청으로 복구, 이벤트 중복 없음 |

</intent-contract>

## Code Map

- `crates/domain/src/concept/{mod,events,state,decide}.rs`, `crates/application/src/services/concept.rs`, `crates/wire/src/concept.rs`, `crates/web/src/concept.rs` — 7.5 계획 전용 선행 경로. concept·meaning 식별, source 및 ContentRef·S-06 controller를 확장하고 병렬 모델을 만들지 않는다.
- `crates/domain/src/claim.rs` — 실제 `EpistemicState::{VerifiedFact,ConditionalAssumption,IfPremise,Uncertainty}`, `RelationKind::{DependsOn,Disputes}`. 기존 claim 관계와 새 의미 관계는 다른 소유 사실이다. `crates/application/src/services/workbench.rs`의 claim fold는 `ClaimRecorded` v1, `ClaimReviewed`마다 version 증가; `crates/wire/src/workbench.rs`의 `ClaimWire`는 실제 UUID와 version을 제공하므로 새 DTO에서 snapshot 숫자로 변환한다.
- `crates/domain/src/agreement.rs`의 `decision_stream_id`, `OfficialState`, `DecisionOfficialized`; `crates/wire/src/agreement.rs`의 `DecisionWordingWire`, `OfficialRecordWire`, `OfficialContentWire` — 사안당 decision wording과 official record는 서로 다른 version 축. official event ID는 내부에서만 사용한다. `crates/domain/src/client_relay/{events,state}.rs`와 `crates/wire/src/client_relay.rs` — statement 번호/버전 및 내부 `statement_id`, correction/supersession.
- `crates/application/src/services/topic_command.rs`, `services/artifact_generated/commands.rs` — 사람·멤버 인가 후 replay, snapshot guard, 원자 ContentWrite 선례. `crates/application/src/ports/persistence.rs`, `testkit/commit_memory.rs` — stream expected와 guard/원자성.
- `crates/web/src/routes.rs`의 실제 `Route::Topic { id }`는 `/topic/:id`, `Route::ClientRelay`는 `/topics/:topic_id/client-relay`. S-08은 별도 route가 아니라 topic 화면이다. 7.5 계획의 `Route::Concepts`는 선행 구현 전이다. 객체 이동은 실제 topic/S-11 표면에 접근 가능한 anchor를 추가하며 UUID를 URL에 실어 나르지 않는다.
- `crates/adapters/src/{event_wire,ledger_codec,legacy_identity}.rs`, `{pg,turso}/topic_store.rs`, `crates/application/src/testkit/conformance/persistence/`, `crates/domain/src/access.rs`, `crates/wire/src/lib.rs`, `crates/server/src/sse/mod.rs`, `e2e/support.ts`, `e2e/playwright.config.ts` — persistence·귀속·알림·회귀 접점이다.

## Tasks & Acceptance

**Execution:**

- [ ] `crates/domain/src/concept/` — 위 6개 nested 이벤트 및 순수 decide/fold를 추가한다. relation과 link의 내부 ID·version·전체 상태·이력, 중복 키·철회 상태·동일 사안 endpoint 및 연속 version을 검사한다. 다른 meaning을 정정해도 고정된 참조를 보존한다. canonical 필드는 이름순, 기존 header/stream을 유지한다. 이벤트별 canonical golden은 `relation_recorded.canonical.hex`, `relation_corrected.canonical.hex`, `relation_retracted.canonical.hex`, `meaning_link_recorded.canonical.hex`, `meaning_link_corrected.canonical.hex`, `meaning_link_retracted.canonical.hex` 여섯 **신규 파일만** 추가한다.
- [ ] `crates/application/src/services/concept.rs`와 그 하위 commands/read/digest — 7.5 접근·source·snapshot·controller 계약을 재사용하여 6개 명령과 원자 commit을 구현한다. 전체 입력의 길이 접두 digest와 명령별 tag, 7.5의 source 후보 snapshot, claim 후보 snapshot, 타입별 stream expected 및 `All` guard를 위 규칙대로 적용한다. 저장된 연결을 7.7이 내부 identity와 선택 version으로 역조회할 수 있게 fold에 보존한다. 자동 교차 소유 이벤트는 내지 않는다.
- [ ] `crates/wire/src/concept.rs`, `crates/web/src/concept.rs`, `crates/web/src/routes.rs` 및 필요한 `crates/web/src/{workbench,agreement,client_relay}.rs` — viewer별 후보·visible link/이력 DTO, deny-unknown-fields 요청 및 S-06 관계 목록·생성/정정/철회 양식을 추가한다. meaning과 관계는 공개 handle을 사용하고 민감 링크의 snapshot handle은 사용자별 필터 후 만든다. claim·decision·official·statement는 실제 `Route::Topic` 또는 `Route::ClientRelay`의 접근 가능한 대상 섹션으로 가는 링크를 제공하고, 상세 anchor가 기존에 없으면 snapshot-scoped handle을 재해석하는 안전한 navigation을 구현한다. 대상이 바뀌거나 접근이 없으면 다른 대상을 열지 않는다. 새 URL/DOM에 claim/member/event/content UUID가 없어야 한다.
- [ ] `crates/web/src/concept.rs` — 7.5 S-06 화면에 semantic heading/list와 문장형 방향·type·대상·선택 버전·조건·가시 출처·작성자·이전 version·철회 이유를 표시한다. 색상·그래프·hover만으로 의미를 전달하지 않는다. 고정 문자열: heading `Relations and links`; 빈 공개 관계 상태 `No relations recorded yet.`; 폼/버튼 `Record relation`, `Correct relation`, `Retract relation`, `Link meaning`, `Correct link`, `Retract link`; labels `From meaning`, `Relation type`, `To meaning`, `Condition (optional)`, `Sources`, `Linked target`, `Target version`, `Change reason`, `Recorded version`, `Current version`, `Previous versions`, `Retracted`; 상태 `Relation recorded.`, `Relation corrected.`, `Relation retracted.`, `Link recorded.`, `Link corrected.`, `Link retracted.`; 오류 `The relation, target or source changed. Reload and choose again.`, `The selected target or source is unavailable.`. 조건 안내 `Conditions and if premises are not verified facts.`; 게시 전 `This relation, condition and change reason will be visible to all current topic members.`. 숨은 링크 유무에 따라 빈 상태·개수·placeholder를 바꾸지 않는다. 선택 가능한 대상은 현재 권한과 version을 보여주며 status/alert 및 키보드 포커스를 보장한다.
- [ ] `crates/web/src/concept.rs`, `e2e/support.ts` — 항상 mount된 controller가 명령·원래 대상/source snapshot과 diff baseline을 보유하고 live·Reload에도 unknown outcome을 유지하여 정확한 요청을 재전송한다. 확정 Conflict 후에만 새 identity 및 재선택; 새 section의 loading 상태가 전체 페이지 text 회귀를 깨지 않도록 `settledTopicText`를 확장한다. 기존 helper를 재사용한다.
- [ ] `crates/domain/src/lib.rs`와 domain canonical/folds (`comment.rs`, `artifact/mod.rs`, `constitution/mod.rs`, `substrate/mod.rs`), application projection/anchoring/round_opening·cause/impact, `crates/adapters/src/{event_wire,ledger_codec,legacy_identity}.rs`, `{pg,turso}/topic_store.rs`, `crates/application/src/testkit/commit_memory.rs`, `crates/domain/src/access.rs`, `crates/wire/src/lib.rs`, `crates/server/src/sse/mod.rs` — 새 nested arm의 exhaustive/no-op 처리, topic attribution 및 `_` fallback 앞 처리, codec/legacy identity, notification decision·ChangeKind·SSE live/replay를 모두 명시 점검한다. 7.5의 Concept 분류 재사용 여부를 확인하고 과거 ledger/기존 golden 바이트는 불변이다.
- [ ] domain/application/server/wire tests — 표 전체를 단위·접근·직렬화 검사로 고정한다. 서로 다른 topic, 오류 event 순서/overflow, 이전 버전, duplicate와 반대 방향·cycle, 4종 target identity 혼동, 모든 raw 텍스트 경계, same key/different digest, 제거 후 replay, source/target grant·withdrawal·동시 commit, rollback, viewer별 DTO/DOM/SSE와 접근 재확인·snapshot 횟수 및 숨은 항목 유무 차이 비누출을 포함한다. conditional assumption/if premise 상태와 조건 보존을 검증한다.
- [ ] `crates/application/src/testkit/conformance/persistence/concept.rs` 및 호출부 — 7.5 공용 transcript에 관계 생성→다른 구성원 정정→철회, claim/decision/official/statement 버전 링크, 재생과 다른 사안 격리, target/version/access/guard 경합, 인가 후 replay 및 실패 rollback을 추가하여 memory·PG·Turso에서 같은 결과를 검증한다.
- [ ] `e2e/concept-relations.spec.ts`, `e2e/playwright.config.ts`, `README.md` — 새 `existing` spec **정확히 3 tests**: (1) 두 독립 의미의 조건 있는 A→B 관계와 실제 claim·decision·statement 링크 생성, 대상 이동·상태·조건·작성자와 역방향/자동 추가 부재 및 정정·철회 이력; (2) 두 구성원의 보호 source/target 가시성과 접근 철회 후 네트워크/DOM/링크·숫자 비누출 및 비구성원 차단(양성 접근 fence 포함); (3) `route.fetch()` 뒤 abort, live/Reload 뒤 정확한 요청 복구·중복 없음과 제거 후 replay 거부. 기존 closed-details·noLeaks·reflected read helper 사용. 7.5 목표 **54 전체 / 53 existing / stack당 144 tests** 대비 +1 / +1 / +3 = **55 / 54 / 147**. README에 관계 어휘·조건·버전·권한·범위와 spec 수를 문서화한다.

**Acceptance Criteria:**

- Given 두 독립 의미와 조건, when 구성원이 A→B를 기록하고 실제 claim과 decision에 연결하면, then S-06에 정확한 방향·조건·가시 근거·대상 버전과 작동하는 객체 링크가 보이고 자동 역방향·사실·합의가 생기지 않는다.
- Given 현재 구성원의 정정·철회, when 다른 구성원이 이력을 읽으면, then 최초 작성자·모든 version·이유가 유지되며 중복 및 stale 수정은 거부된다.
- Given viewer가 target 또는 source를 볼 수 없거나 접근이 철회되면, when 후보·목록·이력·DOM·알림을 조회하면, then 보호된 존재와 개수도 나타나지 않고 허용된 명시 공유 내용은 유지된다.
- Given 선택 snapshot과 다른 target version 또는 commit 직전 권한 변경, when 명령하면, then 안전 오류/Conflict와 원자 rollback이 발생하고 제거된 구성원의 replay는 인가 단계에서 거부된다.
- Given memory·PG·Turso, when 공용 conformance 및 6개 신규 golden/기존 decode를 검사하면, then 동일한 이력·원자성 및 기존 바이트 호환을 보장한다. 새 spec 등록 목표는 55 / 54 / backend stack당 147이다.

## Implementation Notes

- 선행 이름 재확인(계획은 7.5 이전에 작성됨): 실제 커밋된 7.5 코드 기준으로 구현했다. domain `crates/domain/src/concept/`(`ConceptEvent`, `ConceptState`, `ConceptSource`, `concept_stream_id`), 응용 `services/concept.rs`+`concept/{commands,digest,read,sources}.rs`(`TopicCommandPorts`·`person`·`member_snapshot`·`topic_command_key`·`length_prefixed`, `Candidates`/`resolve`/`check_choices`, `ConceptService::read_reflected`), wire `crates/wire/src/concept.rs`, web `crates/web/src/concept.rs`(`use_controller`·`Retry`·`Recovery`·`pin_draft`·`without_sources`)를 확장했고 병렬 모델은 만들지 않았다. 6개 새 이벤트는 `DomainEvent::Concept(ConceptEvent)` 안의 nested variant라 바깥 `DomainEvent` match(`comment.rs`, `artifact/mod.rs`, `constitution/mod.rs`, `substrate/mod.rs`, projections, anchoring, round_opening, `commit_memory::belongs`, `workbench_topic_of`, PG/Turso `topic_store`, `access.rs` 알림, SSE `ChangeKind::Concept`)은 모두 `Concept(_)`로 이미 처리되어 변경이 없고, 내부 match(`ConceptEvent::topic_id`·canonical·`event_wire`/`ledger_codec` serde·`legacy_identity`)만 점검·시험했다. 기존 golden은 수정하지 않고 신규 6개(`relation_{recorded,corrected,retracted}`, `meaning_link_{recorded,corrected,retracted}`.canonical.hex)만 추가했다.
- 구조: domain은 계획의 `events/state/decide` 외에 `concept/relation.rs`(관계 이벤트·상태·결정)와 `concept/link.rs`(링크 이벤트·상태·결정)를 추가했다(기존 파일이 두 배가 되는 것을 피함). 공용 검증(`check_*`)은 decide와 fold가 같은 함수를 쓴다(parity). 응용은 `concept/{relations,links,targets}.rs`를 추가했고 `commit_judged`·`Judged`·`resolved_with`를 공용으로 일반화했다(`Judged.result`는 직렬화된 receipt).
- 식별: relation은 사안 전체 단조 증가 공개 번호(`relation: u64`), link는 내부 `link_id: Uuid`(명령이 `IdPort::next_uuid`로 발급, DTO에 절대 나가지 않음). 두 끝/출발 의미는 `MeaningEnd{concept,meaning,version}`. 정정은 값 전체(양 끝·type·조건·출처·대상)를 교체하며 철회는 새 version을 만들지 않고 닫힌 version과 이유만 기록한다(`Retraction{version,...}`). 철회된 항목의 정정/재철회는 `Retracted`. 조건은 `Option<ContentRef>`(빈 조건=None, ContentWrite 없음). 모든 ContentRef는 version 1(domain 강제).
- 중복 키: 관계는 `(출발 meaning, 도착 meaning, type)`, 링크는 `(meaning, 대상 종류+식별)`이며 버전·조건·출처를 보지 않는다. 대상 식별은 claim=claim_id, decision/official=사안당 하나, statement=번호이고 네 종류는 서로 섞이지 않는다. 자기 관계는 같은 meaning handle이면 버전과 무관하게 거부, 반대 방향·cycle은 허용(직접 행만 표시, 순회 없음). 정정은 자기 자신을 제외한 활성 키와 충돌하면 거부한다.
- 끝 버전: 양 끝·링크의 meaning은 판정 시점의 **현재 의미 버전**이어야 하고 아니면 `StaleVersion`→`Conflict`(조용한 rebase 없음). 이미 기록된 관계/링크는 선택 당시 버전을 유지하며 UI는 사용자가 새 버전을 명시 선택하게 한다.
- 대상: claim은 사안 claim을 내부 id 순으로 센 snapshot 번호(1..)와 claim 검토 버전, decision은 `wording_version`, official은 현재 `official_version`(기록의 wording_version·topic_version 포함), statement는 S-11 번호와 현재 wording version(대체된 진술은 새 대상 후보에서 제외하되 기존 링크는 유지)이다. `target_snapshot`은 후보 전체(claim id+version, decision wording, official 기록+standing, 진술)의 53비트 해시, `link_snapshot`은 viewer에게 보이는 링크(id+version+철회)의 53비트 해시이며 숨은 활동으로 움직이지 않는다. 링크 번호는 필터 **후** 부여한다. 현재 모든 대상이 사안 구성원 공유 내용이라 가시성은 "대상이 이 사안 이력에 존재하는가"이며(`VisibleLinks`), 어떤 버전의 대상이든 찾을 수 없으면 링크 행을 통째로 숨긴다(보수적). 숨은/없는 링크 번호는 같은 고정 문장이다.
- 대상 사실 표시: claim 본문은 불변이라 항상, claim 상태·조건은 기록된 version의 검토 이력에서, decision/official의 본문·조건·불확실성은 해당 version의 실제 이력(`DecisionState`·`OfficialState.records`)에서 복원한다. 진술은 현재 wording일 때만 본문을 주고 옛 wording은 version만 보인다(현재 본문을 옛 버전으로 가장하지 않음). 후보 목록은 각 텍스트를 160자 excerpt로 줄여 보낸다. 링크의 `Recorded version`/`Current version`/`changed`는 대상별 실제 현재 version과 비교한다.
- 명령 순서(교훈 반영): `person` → 원문 제어문자(trim 전) → trim·길이 → source/대상 형태(port 호출 없음) → `member_snapshot` → **idempotent replay** → 같은 snapshot의 fold·후보 판정 → decide → 원자 commit. 길이 접두 digest + 명령별 v1 tag(`concept-record-relation-v1` 등 6개)에 모든 입력(끝·type·조건·reason·대상 종류/번호/version·각 snapshot·출처 순서)을 넣는다. expected: 모든 쓰기는 topic+concept stream; 대상(링크 생성·정정)은 대상 소유 stream(claim id/decision/official/relay)과 `TopicSnapshotGuardScope::All`, 출처가 있는 관계 생성·정정은 인용 stream+`All`, 출처 없는 관계 명령과 모든 철회는 topic+concept만(전역 guard 없음). 결정적 도메인 거절은 고정 문장(자기 관계·중복·철회됨·없는 관계/링크·`The selected target is unavailable.`)이고 stale은 `Conflict`다.
- 읽기: 기존 `ConceptsWire`에 `relations`·`links`·`link_snapshot`·`target_snapshot`·`target_candidates`를 추가해 snapshot 1회+light 재확인 1회를 유지한다(counting reader 시험). 관계는 공유 내용이라 모두에게 같고 출처만 viewer별이며, 보이지 않는 출처는 자리표시자·개수 없이 빠진다. 본문 누락·불일치 stream의 이벤트는 읽기·명령 전체 `Unavailable`.
- wire/web: 요청은 `deny_unknown_fields`, 숫자/UUID 누출 없음(topic UUID는 링크 href에만). S-06 화면(`concept/relations.rs`)은 항상 mount되는 `RelationRecords`가 기록 두 명령을, 관계 번호/링크 번호로 key된 항목이 정정·철회를 소유한다. 첫 편집·제출이 끝(meaning end)·대상 선택값(옵션 값에 버전 포함)·`candidate_snapshot`/`target_snapshot`/`link_snapshot`·행 version을 고정해 이후 read가 rebase하지 않고 stale은 서버의 확정 Conflict가 된다. 실패한 refresh는 관계/링크의 material 출처를 숨기고 빈 상태를 보이지 않는다. S-06은 기존 알림에 `claim`·`agreement`를 더해 대상 변경(Changed)을 300ms debounce로 반영한다. 객체 이동은 per-object anchor가 없어 topic/client relay 페이지 단위 링크다(UUID anchor를 만들지 않음).
- 시험(추가): domain `tests/concept_relations.rs` 19(+golden 6, serde, fold 거절, 중복·cycle·정정/철회·대상 4종 구분); 응용 `tests/concept/relations.rs` 25(조건부 방향 관계, 정정·철회 이력, 자기·중복·반대·stale 끝, 경계값과 port 호출 없음, 비구성원/제거 후 replay·다른 digest, 선언 stream·guard, 출처 비누출·후보 snapshot, 경합(출처·대상·새 후보·concept stream·제거), 링크 4종 대상/정정/철회, 대상 이동 `changed`, 대체 진술, 롤백 5단계×6명령, 읽기 횟수, 숨은 활동 불변, 다른 사안 격리, 본문 누락·불일치 이벤트 `Unavailable`, 한도 일치); adapters `event_wire` +1·`legacy_identity` +1; server SSE +2(replay·live 6이벤트); wire +1(기존 read 키 셋 갱신); web 31(`concept/relations/tests.rs`); 공용 conformance `concept_relations`(memory·PG·Turso 통과, 단계별 boxed future로 분리해 debug 스택 초과를 피함); e2e +3.
- e2e: `e2e/concept-relations.spec.ts`(정확히 3 tests)를 `existing`에 등록했고 공용 helper는 `support.ts`에 추가했다(`relationsPanel`/`relationItem`/`linkItem`, 6개 명령 helper, `openMembersFixture`/`seedMembersTopic`/`signInMembers`). 기존 `concept-meanings.spec.ts`는 읽기 키 셋이 늘어 `readKeys`만 갱신했다. README 수치는 실제 README로 재계산해 7.5의 **54 spec files / 53 existing / 144 tests per stack → 55 / 54 / 147**(계획과 일치). 토픽 화면에는 항상 렌더되는 새 section이 없어 `settledTopicText`는 확장하지 않았다.
- 미검증/주의: e2e는 이 환경의 PG compose(repo 밖 override)에서만 새 spec·`concept-meanings`·`topic-workbench`를 실행했고 Turso stack e2e와 전체 e2e는 실행하지 않았다.
- 리뷰 반영(7.6 review 1): (1) 링크된 진술은 기록된 wording version의 quote를 진술 이력(최초 기록·`corrections[]`)에서 읽는다. (2) 저장된 링크 대상의 version/튜플(claim·진술 version 범위, official의 wording_version·topic_version 일치, decision wording 존재)이 대상 이력에 없으면 읽기와 링크 명령 전체가 `Unavailable`이다(숨김·저하 행 없음; `exists`/`linked` 규칙을 `validate` 하나로 통일). 대상의 소유 stream이 비어 있으면 0이 아니라 `Unavailable`. (3) 계획이 새 대상은 "현재 유효한 standing"이어야 한다고 하므로 official은 standing이 `Current`일 때만 후보로 제공·수락한다(아니면 `The selected target is unavailable.`); 기록된 링크는 현재 standing을 그대로 읽는다. (4) `LinkedTargetWire.superseded`(읽기 전용)와 'Superseded' 표시를 추가했다. (5) 후보 목록은 이미 160자 excerpt였고 `target_candidates` doc을 보강했다. (6) 철회 양식은 자기 문장을 쓰고 관계·링크 행의 자체 version 라벨을 `Version`으로 통일했다. (7) 잡정리. 시험: domain +2(키 해방, 링크 fold parity), 응용 +6(손상 튜플 8종, official 비현행, 대체 진술, 이전 버전 최신순, correct-link 키 변경 Conflict, 긴 claim excerpt)와 진술 본문 기대 갱신, conformance correct-link digest oracle, web +1, e2e(실제 읽기 요청 replay, 중복 링크, claim 알림 live `Changed`).
- 반박/보류: 없음(모든 PATCH 항목을 검증 후 반영). 보류 항목은 Main이 기록.

## Plan Change Log

- 2026-11-09: 7.5의 실제 이름·구조로 재확인했고(`ConceptSource`, `ConceptService`, `Candidates`), 계획의 `Route::Concepts`/S-06 controller 가정은 실제 코드(`/topics/:topic_id/concepts`, `use_controller`)로 바꾸었다.
- 2026-11-09: domain에 `concept/relation.rs`, `concept/link.rs`를 추가했다(계획은 events/state/decide 세 파일). 이벤트 필드·직렬화·canonical은 계획의 규칙을 따른다.
- 2026-11-09: 철회는 새 version을 만들지 않고 닫힌 version과 이유를 기록하며, 정정은 양 끝·대상까지 포함한 값 전체 교체다. 정정/생성의 끝 버전은 판정 시점의 현재 의미 버전이어야 하고 어긋나면 `Conflict`다(rebase 없음).
- 2026-11-09: 링크 번호는 viewer별 snapshot handle(`link_snapshot`), claim 번호는 `target_snapshot`과 함께 쓰는 후보 번호이며 둘 다 53비트 해시 snapshot이다(원장 위치 아님; 7.5와 같은 이유). 대상 후보는 대체된 진술을 제외한다.
- 2026-11-09: 대상은 모두 사안 구성원 공유 내용이라 링크 가시성은 "대상이 이력에 존재"로 구현했다(숨김 필터와 번호 부여는 필터 후). 후보 텍스트는 160자 excerpt, 옛 진술 wording의 본문은 version만 보인다.
- 2026-11-09: 객체 이동은 per-object anchor가 없어 topic/client relay 페이지 단위 링크로 구현했다(계획은 snapshot handle 재해석 navigation을 허용했으나 UUID·handle URL을 만들지 않는 보수 선택).
- 2026-11-09: 새 DTO는 별도 read가 아니라 기존 `ConceptsWire`를 확장했다(읽기 1회 규칙). S-06은 `claim`·`agreement` 알림도 구독한다. 새 서버 고정 문장 6개(자기 관계·관계/링크 중복·철회됨·없는 관계/링크·대상 사용 불가)와 비사람 문장을 추가했다.
- 2026-11-09: 기존 `concept-meanings.spec.ts`의 `readKeys`를 새 읽기 키 셋으로 갱신했다. 토픽 화면에는 새 always-rendered section이 없어 `settledTopicText`는 확장하지 않았다. 공용 conformance는 debug 스택 초과를 피하려고 단계별 boxed future로 나누었다.

## Review Triage Log

- 독립 검토(`bmad-code-review` thorough, 두 청크; 구현자 sonnet-5.5와 다른 gpt-6.1-sol: edge-case-hunter(A,B)·intent-alignment, glm-5.3: blind-hunter(A,B)·verification-gap).
  - 수정: 연결한 진술 버전의 본문을 이력에서 복원, 영구 저장된 대상 참조의 공통 유효성 규칙(`Targets::validate`; 존재하지 않는 버전·공식 기록 tuple은 `Unavailable`, cited stream 부재는 hard failure), 새 공식 대상은 현재 유효할 때만 허용, 연결 진술의 superseded 상태 표시, retract form 문구·버전 라벨·README 문구, 사소한 정리, `correct_link` digest oracle과 same-key Conflict, 공식 standing 이동의 stale snapshot Conflict, 정정으로 key 해제, `previous` 최신순, 연결 fold parity, e2e의 실제 읽기 요청 replay·중복 연결·live `Changed`.
  - 반증: `target_candidates`가 전체 본문을 싣는다는 지적(이미 160자 excerpt이며 doc 주석과 테스트만 추가).
  - 보류(`deferred-work.md`): 객체 단위 이동, 행 controller의 접근 상실 처리, 개별 대상 접근 상실, 중복 정리 후보, 성능 후보, receipt echo.
- 게이트: 첫 실행에서 `workspace_test`가 7.5의 `concept_access` 정확한 키 집합 단언(`ConceptsWire` 확장으로 키 6개 추가) 때문에 실패해 키 집합을 갱신하고 단계를 재실행했다(2511 passed). Turso e2e는 첫 실행에서 `epic-officialization.spec.ts:137`(`selectOption` 15초 시간 초과, 부하)로, 재실행에서 `sharing.spec.ts:24`(7.1에서 기록한 철회 뒤 reload 대기 부재)로 실패했다. 후자는 `#material-<id>`가 사라지길 기다리는 대기를 `noLeaks` 앞에 추가해 고쳤고 Turso 재실행이 통과했다. PG는 첫 실행에서 통과했다.

## Design Notes

- 관계 조건은 사람이 입력한 맥락이지 실행 가능한 논리 규칙이나 검증 결과가 아니다. cycle 허용은 관계를 탐색 사실로만 취급하므로 안전하며 추론을 뜻하지 않는다.
- 기존 S-02 claim은 UUID를 노출하지만 이 기능의 DTO는 노출하지 않는다. viewer별 snapshot 번호를 동일 snapshot과 `All` guard에 결합하고 숨은 링크는 번호 할당 전에 제외한다. 7.5 source의 같은 정책과 함께 사용한다.
- 링크는 과거 참조를 이동시키지 않는다. 현재 target 상태와 이력 접근은 분리하며 7.7이 명시 연결을 따라 영향을 판단한다.

## Verification

구현 후 메인 검증자가 `local://impl-rules.md`의 환경·직렬 cargo 규칙을 적용한다. workspace all-targets 양 adapter feature check, 관련 domain/application/wire/server/web 테스트와 memory·PG·Turso persistence conformance, fmt·clippy, 새 browser spec 및 기존 `ai-stale`, `private-revision`, `invariant-impact`, `topic-workbench`, `consensus` 회귀와 양 backend 전체 e2e를 실행하고 명령·exit·시간·로그 및 미검증을 기록한다.

## USER-DECISION DEFAULTS

1. 승인 D4/D5: 현재 구성원 누구나 사람의 명시 행동으로 사안별 방향 관계·조건·출처와 버전 연결을 기록·이유 있는 정정/철회한다. 형식 언어·그래프 DB는 강제하지 않는다.
2. 관계 어휘는 `DependsOn`, `Disputes`, `RelatedTo`; 자기 관계와 같은 방향/type 활성 중복을 거부하고 cycle과 반대 방향은 허용한다. 철회 뒤 재생성은 새 이력이다.
3. 의미와 claim·decision wording·official record·client statement의 선택 당시 버전을 연결한다. 대상 변경은 과거 버전을 덮지 않으며 조건/if 전제를 사실·검증·합의로 바꾸지 않는다.
4. 사적 source/target은 현재 접근 판정 후에만 보이고 숨은 링크 행과 존재·개수도 표시하지 않는다. 공개 입력은 사용자의 명시 게시이며 사적 내용을 자동 복사하지 않는다.
5. claim과 링크는 viewer별 snapshot 한정 숫자 handle, decision/official/statement는 기존 사안 내 version/번호를 사용한다. 인가가 replay보다 앞서며 대상·source 선택은 stream expected와 `All` guard로 보호한다.
6. S-06의 접근 가능한 relation-list, 안정적인 응답 유실 복구 및 내용 없는 Concept 알림을 재사용한다. 7.7의 영향·재논의와 7.8 이후 교환은 선행 구현하지 않는다.
7. 신규 browser spec 3건을 더해 7.5 목표 대비 전체 55 specs / existing 54 specs / backend stack당 147 tests를 목표로 한다.

## Auto Run Result

- status: built. 기준 revision `ccfcd5b`.
- 게이트: fmt, clippy(workspace, s3, extract), workspace test 2511 passed, local/s3 blob, extraction, pg_ignored, conformance(memory/Turso/PG), xtask verify, wasm build/clippy, license 통과.
- e2e: PG 147 passed, Turso 147 passed. README 기준 55 spec files / 54 `existing` / 147 tests per stack.
- 새 이벤트 6개(`ConceptEvent` 안의 관계·연결 기록/정정/철회), 새 golden 6개, 기존 golden 변경 없음.
- 리뷰: 구현자 sonnet-5.5와 다른 gpt-6.1-sol, glm-5.3의 `bmad-code-review` thorough. 보류 항목은 `deferred-work.md`.
- 환경: GitHub binaryen 504로 게이트 e2e는 `/tmp/e2e-gate-override.yml`로 이미지를 만들었다.
