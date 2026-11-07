---
title: '선택 가능한 UX·아키텍처·에픽·스토리 템플릿'
type: 'feature'
ticket: '4'
created: '2026-11-07'
status: 'ready-for-dev'
baseline_revision: ''
route: 'full'
route_source: 'auto'
risk: 'medium'
review: ''
review_source: ''
lenses_ran: []
review_loop_iteration: 0
followup_review_recommended: false
context:
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-artifacts-and-handoff/epic-artifacts-and-handoff.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-artifacts-and-handoff/tickets.toml'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-artifacts-and-handoff/story-artifact-tracer-plan.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-artifacts-and-handoff/story-artifact-impact-plan.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-artifacts-and-handoff/story-artifact-update-plan.md'
warnings: ['oversized']
deferred: []
---

표기: 7.1 코드·심볼은 확인된 현재 구현이다. 7.2는 구현 중, 7.3은 다음 선행 계획이며 그 영향 판정·갱신·공식 표시의 타입과 이벤트는 **계획 전용**이다. 이 문서에서 새로 제안한 타입·경로·이벤트도 계획 전용이다. 엔트리 3 완료 후 실제 구현을 읽어 그 이름과 규약을 적용하고 차이를 Implementation Notes에 기록한다.

<intent-contract>

## Intent

**Problem:** 팀은 현재 공식 내용에서 PRD만 선택 생성할 수 있어 CAP-26의 UX·아키텍처·에픽·스토리 산출물을 같은 출처와 변경 이력으로 검토할 수 없다.

**Approach:** 기존 단일 generated stream과 공통 가시 입력·부분 계보를 재사용해 네 종류의 결정적 템플릿과 S-10 선택을 추가한다. 각 종류에 7.2 영향 및 7.3 부분 갱신·명시 공식 표시를 같은 안전 규칙으로 적용한다.

## Boundaries & Constraints

**Always:**

- 승인 D1/D2 및 CAP-26/27: 다섯 종류 중 요청된 하나만 생성한다. AI 없이 현재 공식 기록과 같은 snapshot의 모든 구성원이 볼 수 있는 입력만 쓴다. 공식 문구와 공식화 당시 버전, 생성 당시 맥락, 조건·불확실성·조건부/if 전제·상태·공개 이견과 각 인용 근거 버전 및 부분별 lineage를 구분한다. 없는 UX·설계·작업 내용은 `Unconfirmed`이며 합의·사실·검증·고객 수용을 발명하지 않는다.
- 7.1의 공통 가시 `TopicMembers` 근거와 공개 claim/공식 내용·전제 사슬을 사용한다. Registrant, Only-me, 개인 세션, 일부 수신자 공유 및 그 파생물은 작성자에게 보이더라도 본문·lineage·오류·누락 수에 포함하지 않는다. 공통 가시 관점의 실제 절단만 기존 방식으로 알린다. 현재 소스 철회·접근 상실·content 누락은 본문과 diff 및 보호 원인·존재·개수를 안전 차단한다. 비구성원과 없는 사안은 동일 `not found`; DTO·DOM·SSE·오류에 내부 source/content/member/event UUID를 내보내지 않는다.
- 생성·갱신은 현재 사안 구성원, 공식 표시는 현재 구성원이면서 관련 구성원에게만 허용한다. 권한 확인 후 멱등 replay, 동일 snapshot과 expected 및 기존 All guard, 원자 ContentWrite/event/receipt, 충돌·실패 rollback을 유지한다. 새 초안은 자동 공식 표시가 아니다. 산출물 공식 표시는 S-08 합의·S-02 공식 결정·사실 검증이 아니다.
- 7.2의 명시 source identity/version 기반 영향과 7.3의 실제 부분 입력 집합 비교, 새 입력·제거·재공식화, 미확정 범위 차단을 종류별로 적용한다. 영향 부분만 갱신하고 다른 부분의 바이트·lineage·부분 기준은 유지하며 이전 버전·과거 공식 표시를 보존한다. 단순 topic version이나 문자열 유사도로 영향을 추측하지 않는다.
- 한 사안의 generated stream event count와 종류별 business version은 별개다. 7.1 `GeneratedArtifactState::next_version(kind)`는 종류별 카운터다. 동시 존재 시 `(kind, version)`이 식별자이며 표시·anchor·S-09 링크·갱신·공식 표시·최신성 판정·diff·replay에 종류를 포함해 다른 종류의 같은 버전과 혼동하지 않는다. 기존 PRD 식별과 저장 바이트는 보존한다.

**Never:** 선택하지 않은 종류 자동 생성, 수동 문서 편집, 외부 전달, 새 합의·결정·실행·attention, 비공개 입력 추론, 기존 import ledger 또는 기존 golden `.hex` 수정, 새 `serde_json::Value`나 `#[allow(clippy::...)]`는 범위 밖이다.

## I/O & Edge-Case Matrix

| 시나리오 | 입력 / 상태 | 결과 / 오류 |
|---|---|---|
| 선택 생성 | 공식 내용 있는 사안, 다섯 종류 중 하나 선택 | 선택한 종류의 초안 한 버전만 생성; 공식 내용·조건·불확실성·공개 근거·계보 및 미확인 유지 |
| 빠진 내용 | 네 템플릿의 목적별 정보가 공식 입력에 없음 | 해당 목적별 항목 `Unconfirmed`; 요구·설계·수행 계획·수용 기준을 지어내지 않음 |
| 입력 오류 / 권한 | 공식 없음, 미지원 종류, trim 전 제어문자, 비구성원 | 기존 안전 오류·인가 경계; 쓰기 없음, 숨겨진 소스의 존재도 비노출 |
| 영향 / 갱신 | 각 종류에서 실제 소비한 근거·조건부 전제·공식 내용 변경 | 해당 부분과 이유만 표시·부분 갱신; 무관 바이트와 기준 불변, 갱신 결과 Draft; 영향 미확정·소스 불가면 차단 |
| 같은 번호 | PRD v1 및 UX v1 등 여러 종류 공존 | 각 kind/version의 이력·영향·diff·공식 표시가 독립; 하나의 새 버전이 다른 종류를 supersede하지 않음 |
| 공식 표시 | 관련 구성원이 최신·현재·접근 가능한 해당 종류 버전 명시 표시 | 그 버전만 공식 표시; 미해결 영향·오래된 버전은 거부; 다른 종류와 기존 결정 불변 |
| 재시도 / 경합 | 응답 유실 후 live/Reload, 권한 상실, stale expected 또는 commit 직전 입력 변경 | 안정 controller가 동일 kind 포함 요청 복구; 현재 권한 우선, 경합 Conflict·원자 rollback; 중복 초안 없음 |

</intent-contract>

## Code Map

- `crates/domain/src/artifact/generated/{events,state,decide}.rs` — 실제 `GeneratedArtifactKind::Prd`, 5개 `DraftSection`, kind별 `next_version`, `DraftGenerated`와 `GeneratedArtifactEvent`가 있다. 7.3이 추가할 갱신/표시 모델은 계획 전용이다.
- `crates/application/src/services/artifact_generated/{commands,context,render,read,digest}.rs` — 실제 `checked_kind`는 `prd`만, `render_prd`는 전체 String, `Collected::lineage`와 `read.rs::SECTIONS`는 다섯 부분에 고정, read의 kind 표시는 PRD만, digest는 kind 문자열을 포함한다. 7.3이 부분 경계와 기준을 변경할 예정이므로 완료된 구현을 우선한다.
- `crates/wire/src/artifact.rs`, `crates/web/src/artifacts.rs` — 실제 문자열 kind 요청·결과 DTO, S-10 `ArtifactRecords` 안정 controller, `GenerateCommand`, `DraftItem`. 현재 문구·검증은 PRD 전용이다. `e2e/artifact-prd.spec.ts`는 정확한 PRD 문자열, DTO 키, 비공개 차단과 응답 유실 복구의 실전 전례다.
- `crates/domain/tests/generated_artifact.rs`, `crates/domain/tests/golden/artifact_draft_generated.canonical.hex`, `crates/adapters/src/{event_wire,ledger_codec,legacy_identity}.rs`, `crates/application/src/testkit/conformance/persistence.rs` — canonical·wire 및 저장 호환과 backend 공용 검증 경계.

## Tasks & Acceptance

**Execution:**

- [ ] **종류와 호환.** 기존 enum에 `Ux`, `Architecture`, `Epic`, `Story`를 추가하고 요청 문자열은 각각 `ux`, `architecture`, `epic`, `story`로 정한다. 원문 제어문자 검사 후 유효성 검사, 기존 `prd`와 digest 의미를 유지한다. 7.1 `events.rs`의 `CanonicalEncode`는 kind를 ordinal이 아닌 `encode_enum_tag("Prd")`로 쓰고 serde도 enum 이름을 쓴다. 따라서 새 kind tag는 추가적이며 기존 PRD golden 변경이 필요 없다. 기존 hex를 그대로 두고 네 kind 각각을 담는 **새** canonical golden과 이전 이벤트 decode/round-trip, 새 값 wire/codec round-trip을 고정한다. 기존 이벤트 variant만 재사용하면 새 이벤트가 필요하지 않다. 7.3의 추가 이벤트에 kind가 어떻게 기록·복원되는지도 검토하고 각 kind의 update/official 표시 round-trip을 테스트한다.
- [ ] **식별·버전.** 선행 7.3의 최신 버전, base, 표시 이벤트와 receipt가 kind를 포함하거나 유일하게 복원하는지 확인하고 아니라면 명시 kind를 포함하도록 호환 확장한다. 기존 PRD 기록의 의미와 replay digest는 유지한다. kind별 최신 버전 판단, 전체 stream expected 및 다른 종류 쓰기와의 경합을 분리한다. S-09/S-10의 숫자 전용 anchor·링크, request·wire 및 화면의 이력/diff가 `(kind, version)`을 구분하도록 변경하고 기존 PRD 링크 호환을 확인한다. 외부 UUID는 사용하지 않는다.
- [ ] **템플릿과 계보.** 7.3의 안전한 부분 렌더 경계를 재사용하고 기존 `DraftSection` 다섯 개와 순서를 유지한다: Official decision, Conditions and uncertainty, Premises and evidence, Open dissent and unresolved points, Unconfirmed. 네 종류 모두 공식 원문 및 버전, 공식 조건·uncertainty와 조건부/if 상태·조건, 실제 전제 사슬과 공통 가시 근거 제목/인용 버전·7.2가 포함하는 불변 조건 및 citation lineage, 공개 미해결 이견·절단을 같은 부분에 담는다. 실제 사용한 입력만 해당 부분의 source/event/ref/version/state로 기록하고 `collect`의 본문 참조·계보·현재성 계산이 종류별 렌더와 일치하게 한다. 템플릿은 UTF-8/LF·고정 순서·기존 quote escaping을 유지하며 기존 PRD 바이트는 바꾸지 않는다.
- [ ] **목적별 미확인.** `Unconfirmed` 부분을 kind별로 구체화한다: UX는 사용자·사용 맥락, 여정·상호작용, 접근성; Architecture는 시스템 경계·구성요소, 인터페이스·데이터 흐름, 품질 속성·제약; Epic은 목표·범위, 결과·성공 기준, 의존성; Story는 사용자·필요, 행동·범위, 수용 기준. 이 항목들은 실제 해당 의미를 증명하는 구조화된 입력이 없는 한 전부 `Unconfirmed`다. 공식 문구나 근거를 임의 분류해 확정 항목으로 승격하지 않는다. 네 결과는 각각 독립 제목과 목적별 항목이 있는 실질적 템플릿이어야 한다.
- [ ] **7.2/7.3 통합.** 모든 종류의 생성·읽기·source 재판정과 S-09/S-10 영향 표시는 kind별 실제 부분 lineage를 사용한다. 불변 조건·인용 정정/대체·재논의, 새 근거/조건·재공식화 및 미확정은 선행 계약과 동일하게 다룬다. 각 종류의 정확한 템플릿으로 영향 부분만 재렌더하고 해당 kind의 이전 부분 바이트·lineage·기준을 유지한다. 부분 경계 판정은 인용된 사용자 제목을 구분자로 오인하지 않으며 legacy PRD 본문과 lineage 결손은 선행 규칙대로 처리한다. 갱신·공식 표시는 정확한 kind/version 대상으로만 수행하고 source 차단·권한·최신성·표시 사실과 현재성을 분리한다.
- [ ] **S-10 / 복구.** 접근 가능한 종류 선택에 PRD·UX·Architecture·Epic·Story를 노출하고 실제 선택 하나만 요청한다. 각 목록·상태·성공/빈 상태·오류·복구 문구에 올바른 kind/version을 표시한다. `ArtifactRecords`와 7.3의 안정 controller가 생성·갱신·공식 표시의 원래 전체 요청, kind 및 필요한 diff baseline을 live/Reload 동안 보존하여 응답 유실 복구 시 바이트 동일하게 재전송한다. 기존 PRD 사용과 관련 회귀 테스트를 의도한 UI 문구에 맞춰 갱신한다. 기존 content-free `artifact` 알림과 관련 source의 debounce를 재사용한다.
- [ ] **단위·저장 테스트.** 각 kind의 별도 golden text에 같은 공식 원문·조건·uncertainty·조건부/if·다중 근거·공개 이견·누락과 종류별 `Unconfirmed`, quote heading 및 안정된 순서를 고정하고 동일 입력 byte-identical, 없는 본문 안전 실패를 검증한다. 네 종류 각각 생성→실제 연결 입력 변경→영향 부분만 갱신→관련 구성원 표시를 검사하며 같은 번호 다른 kind, 무관 source/부분·다른 사안, 미확정·철회, 이전 PRD, 권한 상실 후 replay, 잘못된 kind·제어문자, stale/guard 경합·rollback과 누출 부재를 검증한다. memory·PG·Turso 공용 conformance와 서버 접근 테스트에 공존·kind 귀속 및 접근 차단을 포함한다.
- [ ] **이벤트 영향 점검.** 새 enum 값의 모든 exhaustive match, canonical, serde/event_wire·ledger_codec·legacy identity, domain fold·application read/digest, topic 귀속·memory fallback·PG/Turso projection·알림과 SSE를 확인한다. 새 event variant가 정말 필요해지면 각 새 이벤트의 새 golden과 domain canonical/no-op fold, projections·anchoring·round_opening, `workbench_topic_of`, memory `belongs` 및 `_` 앞 arm, PG/Turso topic_store, cause/impact fallback, 공용 conformance, notification decision과 SSE replay/live 현재 권한을 모두 적용한다. 기존 golden은 재생성하지 않는다.
- [ ] **브라우저·문서.** 신규 `e2e/artifact-templates.spec.ts`(계획 전용) 정확히 4 tests: 종류별 한 test로 해당 종류만 명시 생성하고 같은 번호의 다른 종류와 독립함, 두 구성원에게 조건·불확실성·출처·미확인이 보임, 실제 연결 변경의 부분 갱신과 무관 부분 보존, 관련 구성원의 명시 공식 표시 및 결정/검증 불변을 검증한다. 네 테스트에 공식 없음·Only-me/비공개·비구성원/철회 차단과 한 종류의 `route.fetch()` 후 abort→live/Reload→동일 요청 복구를 나누어 포함한다. 양성 fence 및 기존 `e2e/support.ts`의 닫힌 폼·reflected read·noLeaks helper를 재사용한다. `e2e/playwright.config.ts` 등록, `README.md`에 선택·종류별 미확인·보안·갱신/공식 표시 구분을 갱신한다. 7.3 계획 목표 **52 전체 / 51 existing / stack당 137 tests** 대비 +1 / +1 / +4 = **53 / 52 / 141** 목표다.

**Acceptance Criteria:**

- 각 선택은 해당 종류만 생성하며 다섯 종류가 공존해도 종류별 버전·영향·갱신·표시가 교차하지 않는다. 출처·조건·불확실성과 미확인, 초안/공식 표시 구분은 모든 종류에서 유지된다.
- 동일 입력의 각 템플릿은 결정적이며 실제 계보로 증명된 부분만 영향 및 갱신된다. 안전 차단·미확정·권한·원자성은 7.1–7.3과 동일하고 기존 PRD 기록과 golden은 읽을 수 있다.
- 세 backend와 S-10에서 각 종류의 선택, 부분 갱신, 명시 표시 및 비공개 경계를 검증한다.

## Implementation Notes

## Plan Change Log

## Review Triage Log

## Design Notes

- 고정 다섯 부분을 종류별로 재사용하면 공식 내용과 근거의 실제 계보를 하나의 검증된 범주로 유지하면서 목적별 미확인 항목만 달리할 수 있다. 실제 입력이 특정 UX 설계나 구현 작업이라는 증거가 없으므로 이를 자동 작성하지 않는다.
- 7.1 kind canonical은 문자열 tag이므로 enum 확장은 기존 PRD 바이트를 바꾸지 않는다. 다만 선행 7.3이 추가할 이벤트의 kind 표현·버전 주소는 아직 계획 전용이므로 구현을 확인하고 구기록 디코딩과 종류별 round-trip으로 호환을 보장한다.

## Verification

구현자는 `local://impl-rules.md`의 target 환경·직렬 cargo 정책을 따른다. 메인 검증자가 구현 후 한 번 실행: `cargo check --workspace --all-targets --features ideapot-adapters/pg,ideapot-adapters/turso`, 관련 domain/application/wire/adapter/server/web 테스트, memory·PG·Turso 공용 conformance, fmt·clippy, 신규 browser 4건과 `artifact-prd`, `artifact-impact`, `artifact-update`, `ai-stale`, `private-revision`, `invariant-impact`, `topic-workbench`, `consensus` 회귀 및 두 backend 전체 e2e. 기존 golden은 유지한다.

## USER-DECISION DEFAULTS

1. D1/D2 승인에 따라 PRD·UX·Architecture·Epic·Story 중 사람이 선택한 하나만 AI 없는 결정적 템플릿으로 생성한다.
2. 네 새 종류는 동일한 공식 내용·조건·불확실성·공통 가시 전제/근거·이견과 다섯 부분 계보를 사용하고 목적별 미기록 항목은 `Unconfirmed`로 둔다.
3. 사안당 단일 generated stream은 유지하고 각 산출물 버전은 `(kind, version)`으로 식별한다. kind별 최신성·부분 갱신·공식 표시를 독립 판정한다.
4. 공통 가시성·철회 차단, 정확한 영향과 미확정 처리, 무관 부분 바이트 보존 및 관련 구성원의 명시 공식 표시에는 7.1–7.3 계약을 그대로 적용한다.
5. 7.1의 문자열 kind canonical을 확장하고 기존 PRD golden은 바꾸지 않으며 네 종류의 새 golden만 추가한다.
6. 신규 browser spec 4건을 더해 7.3 목표 대비 전체 53 specs / existing 52 specs / backend stack당 141 tests를 목표로 한다.
