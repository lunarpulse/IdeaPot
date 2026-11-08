---
title: '불변 조건·재논의 영향에서 산출물 부분 재검토'
type: 'feature'
ticket: '2'
created: '2026-11-07'
status: 'built'
baseline_revision: '2c05d2f69f776169403ccb2a2a3a2c99fd921789'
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
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/spec-ideapot-shared-context/spec-ideapot-shared-context.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/architecture-ideapot-shared-context/architecture-ideapot-shared-context.md'
warnings: ['oversized']
deferred: []
---

표기: 코드 심볼은 현재 트리에서 확인한 이름이다. 엔트리 1의 `GeneratedArtifactEvent::DraftGenerated`, `artifact/generated/`, `services/artifact_generated/`, `Route::Artifacts`, `ChangeKind::Artifact`, `crates/wire/src/artifact.rs`, `crates/web/src/artifacts.rs`는 **선행 계획 전용**이며 구현된 이름이 다르면 실제 이름을 쓰고 변경을 기록한다. 이 계획의 새 타입·필드·경로 이름도 모두 **계획 전용**이다. 엔트리 1이 완료된 뒤 구현한다.

<intent-contract>

## Intent

**Problem:** 기록된 불변 조건 영향과 공식 재논의 및 고객 진술 변경은 S-09에 있지만, 선택 PRD의 생성 시점 부분별 근거와 연결되지 않아 무엇을 재검토해야 하는지와 모르는 범위를 구별할 수 없다.

**Approach:** 같은 사안 snapshot의 기존 원인·명시 링크·버전 있는 초안 계보를 비교하는 재현 가능한 읽기 판정을 S-09와 S-10이 공유한다. 근거가 증명하는 부분만 표시하고 근거가 부분을 특정하지 못하는 관련 영향은 범위 미확정으로 남긴다.

## Boundaries & Constraints

**Always:**

- CAP-27의 이 엔트리는 영향과 재검토 필요 표시까지다. 내용의 부분 갱신·전후 diff·승인·공식 표시는 엔트리 3이다. 조건부 가정·if·불확실성, 초안과 과거 공식 결정의 구분 및 엔트리 1의 stale/본문 차단 규칙을 유지한다. 재검토 필요는 사람이 검토했다는 사실이 아니다.
- AD-5: 새로운 판정은 ledger와 생성 시점 lineage에서 매 읽기 순수하게 파생한다. 기존 `ArtifactImpactRecorded`는 명시적으로 링크된 **기존 import 산출물의 당시 버전**과 불변 조건 개정에 대한 실제 ledger 사실이다. 그것을 지우거나 변경하거나 생성 초안의 영향으로 위장하지 않는다. 본문과 부분을 담지 않으므로 해당 import에는 범위 미확정을 보여 준다. 이 엔트리에서 새 영향 이벤트·명령·상태·projection·migration은 만들지 않는다.
- AD-8: S-09와 S-10의 기존 인증·현재 사안 구성원 판정, 반환 직전 접근 재확인을 따른다. 비구성원·없는 사안은 같은 `not found`. 영향 후보·원인·계보와 그 제목·접근성 문구·수치도 현재 권한과 엔트리 1의 모든 구성원 공통 가시 범위를 통과한 것만 반환한다. 철회·접근 상실·본문 누락 시 엔트리 1의 `Source unavailable; draft cannot be displayed.`와 동일한 안전 차단을 유지하고 보호 원인·부분·개수는 감춘다. 개인 세션·Only-me·일부 수신자 자료의 존재를 암시하지 않는다. 내부 UUID/ref는 서버 내부 join 전용, wire/DOM/오류/SSE는 사안 경로를 제외하고 숫자 버전·안전한 문구·현재 handle 또는 `a former member`만 쓴다.
- 사안 하나의 full workbench snapshot 하나와 반환 직전 light access 재확인 최대 한 번으로 각 읽기를 처리한다. 두 표면은 같은 snapshot 기반 순수 판정과 인가된 원인 해석을 사용한다. 원인 ID로 중복 제거하며 순서는 원인 ledger 순서, 초안 버전 순서, 문서 부분 순서로 결정적이다. 과거 snapshot을 현재 snapshot처럼 혼합하지 않는다.
- 5.8 `reconsideration::react`가 원인 batch에 기록하는 `ReconsiderationOpened`와 5.9의 비가역 실행 판단 요청·정지는 그대로다. 열린 재논의 중 추가 원인은 별도의 열림 이벤트가 없으므로 `context_reason::causes_since`와 기존 재논의 view의 기간·원인 join으로 찾는다. 닫힘·재공식화는 기존 이력으로 표시하되 그 자체를 초안의 재검토 완료로 오인하지 않는다.

**Never:** 문자열 유사도, 같은 사안이라는 사실, 전역 시간, 같은 버전 숫자만으로 부분 의존을 추측하지 않는다. 누락된 과거 lineage를 현재 상태로 소급 복원하거나 `ArtifactImpactRecorded`를 생성 초안에 임의 연결하지 않는다. 전역 stale을 모든 부분의 확정 영향으로 바꾸지 않는다. 재논의·실행·합의·주장·정렬·고객 수용을 생성/수정하지 않는다. 새 attention 항목은 엔트리 11이고 외부 알림·전달도 범위 밖이다.

## I/O & Edge-Case Matrix

| 시나리오 | 입력 / 상태 | 결과 / 오류 |
|---|---|---|
| 명시 불변 조건 | 생성 시 실제 포함한 불변 조건 I의 id·버전과 부분 계보, 이후 I 개정 | I를 담은 부분만 그 개정 원인으로 `Review needed`와 이전/현재 불변 조건 버전 표시; 다른 부분 불변 |
| 기존 import 사실 | I에 링크된 기존 import 버전에 대한 `ArtifactImpactRecorded` | 기존 번호·당시 버전·원인 유지, `Affected part: undetermined`; 생성 PRD와 혼동하지 않음 |
| 공식 재논의 | 초안이 인용한 공식 이벤트에 대해 생성 이후 열림 | 원인과 공식 버전을 연결; 명시 소스 일치 부분이 있으면 그 부분만, 공식 기록에만 닿고 부분은 특정 불가면 `Affected part: undetermined` |
| 인용 정정/대체 | 생성 당시 포함한 claim의 `ClientStatementCitation` s v1을 이후 정정하거나 s를 대체 | 해당 claim이 들어간 부분만 원인·이전 인용 버전과 현재 문안 버전 또는 대체 진술 번호를 표시; 대체는 새 진술 id를 대상으로 하는 carrier를 이전 진술의 `supersedes`로 역연결 |
| 무관 / 과거 | 생성 뒤 무관 불변 조건·인용하지 않은 고객 진술; 생성 이전 원인 | 부분 영향 없음. 독립적으로 공식 재논의가 해당 공식 기록에 닿는 경우에는 범위 미확정만; 다른 사안 불변 |
| 오래된 초안 | 계보에 불변 조건/인용 참조가 없거나 이전 스키마 | 없는 링크를 만들어내지 않음. 실제 기록된 공식 재논의/기존 import 사실은 관련 범위 미확정; 이유 없는 영향 없음 |
| 여러 변경 | 한 원인이 같은 부분의 여러 계보에 닿음, 여러 원인이 한 부분에 닿음 | (초안 버전, 부분, 원인)당 한 줄; 서로 다른 원인은 각각 보존. 열린 재논의의 후속 원인도 반영 |
| 권한 상실 | 제거된 구성원, 철회된 source, 비공개 원인 | 제거자는 `not found`; 원천 미가용이면 본문/계보 및 관련 보호 영향 차단, 비가시 원인의 이름·존재·개수 비노출 |
| 읽기와 기록 | 반복 조회·실시간 재조회, 재논의 닫힘 | 이벤트·본문·receipt·실행 판단 변경 0; 과거 원인과 미검토 표시는 보존 |

</intent-contract>

## Code Map

- `crates/domain/src/artifact/mod.rs` — `ArtifactLinkedToTopic`, `ArtifactImpactRecorded`, 현재 버전에 한정한 `decide_record_impact`; 생성 초안과 별개다. `crates/application/src/services/artifact_handler.rs`의 `artifact_invariant_impacts`가 실제 개정 batch에 사실을 쓴다.
- `crates/application/src/services/impact.rs` — `collect`가 링크 번호 및 사실을 모으고 `resolve`가 `impact.cause.event_id`로 S-09 행에 붙인다. `ImpactReviewService::impact_review`는 snapshot 1개·`recheck_topic_access`를 사용한다. 기존 import `ImpactArtifactWire { number, artifact_version }` 의미를 보존한다.
- `crates/application/src/services/{reconsideration,context_reason}.rs`, `crates/domain/src/agreement/reconsideration.rs` — 공식 이벤트 ID와 원인, 열림 뒤 추가 원인, 현재 권한의 원인 문구. `react`는 공식 stream expected와 열림 시 실행 stream expected 및 판단 요청을 반환한다.
- `crates/domain/src/client_relay/{events,state,decide}.rs`, `crates/domain/src/claim.rs`, `crates/application/src/services/client_relay/` — `ClientStatementCorrected`, `ClientStatementRecorded.supersedes`, `StatementRecord` 버전과 선형 대체, `ClientStatementCitation`; 6.5의 정정/대체 원인은 `ClientStatementRecorded` kind다.
- 선행 계획 전용 `artifact/generated/`, `services/artifact_generated/{commands,read,render,context}.rs`, `crates/wire/src/artifact.rs`, `crates/web/src/artifacts.rs` — 생성 시 부분 lineage와 S-10. 실제 구현 경로를 우선한다.
- `crates/wire/src/impact.rs`, `crates/web/src/impact.rs`, `crates/web/src/live_updates.rs`, `crates/domain/src/access.rs`, `crates/server/src/sse/` — S-09 DTO/표시·기존 변경 알림. `crates/application/src/testkit/conformance/persistence.rs`, `e2e/`, `README.md` — 공용 검증·사용자 설명.

## Tasks & Acceptance

**Execution:**

- [ ] **생성 시 lineage 보강.** 엔트리 1의 템플릿에서 실제 포함된 현재 사안 불변 조건을 `Premises and evidence` 안에 상태·내용·버전과 함께 결정적으로 나열하고 각 항목을 그 부분의 invariant id, 해당 제안/개정 event id 및 당시 버전과 연결한다. 입력은 엔트리 1의 공통 가시·동일 snapshot 규칙을 따른다. 해당 부분에 포함된 claim마다 생성 당시 claim 버전의 `interprets`에서 진술 id와 인용 wording version을 서버 내부 계보에 보존한다. 진술 원문을 PRD에 추가하거나 인용을 검증된 근거로 취급하지 않는다. 실제 어떤 claim이 어느 부분에 들어갔는지도 함께 보존한다. 존재하지 않는 invariant↔claim 관계를 만들지 않는다. 생성 snapshot의 event ordering/position을 기준으로 이후 변경을 판단한다.
- [ ] **호환성.** 엔트리 1이 이미 저장한 초안은 새 필드가 없을 수 있다. 선행 `DraftGenerated`의 기존 인코딩·golden·읽기를 유지하고, 필요하면 부재 시 생략되는 선택적 typed lineage 확장만 추가한다. 과거 본문을 다시 쓰지 않고 결손은 알 수 없는 것으로 둔다. 새 필드의 도입이 event wire/canonical에 영향을 주면 populated 사례에 새 golden을 추가하고 이전 바이트 decode 및 round-trip을 고정한다. 이미 선행 구현이 같은 계보를 제공하면 중복 필드 없이 재사용한다.
- [ ] **공유 판정.** `services/artifact_generated/` 아래 snapshot 기반 helper(계획 전용)를 S-10과 S-09에서 재사용한다. 각 생성 버전의 각 부분에 기록된 invariant id/version과 생성 뒤 같은 topic의 `TopicInvariantRevised`를 비교한다. 단일 개정은 그 invariant가 실제 들어간 부분에만 적용한다. 공식 event id가 `ReconsiderationOpened.official_event_id`와 같은 생성 초안만 해당 재논의에 연결하고, 원인이 생성 뒤인 것만 다룬다. 원인이 claim·불변 조건 등 부분 lineage에 정확히 닿으면 그 부분, 명시 경로가 없으면 초안 수준 `undetermined`이다. 재논의가 이미 열려 추가된 원인도 그 기간의 검증된 source event와 join한다. 생성 이전에 열린 재논의는 생성 이후의 추가 원인만 판정하고 기존 열림을 새 영향으로 취급하지 않는다.
- [ ] **고객 진술 판정.** 생성 당시 저장한 claim별 citation을 기준으로 `ClientStatementCorrected.statement_id`와 버전 증가를 비교하고, `ClientStatementRecorded.supersedes`의 이전 번호를 당시 id로 해석해 대체 사슬을 따라간다. 새 진술의 carrier target이 새 id임을 고려한다. 원천 이벤트가 생성 뒤이며 사안이 같고 인용이 실제 포함된 부분일 때만 특정한다. 문안 버전과 대체 번호를 분리해 표시한다. 맥락 carrier가 없는 무관 정정/대체도 직접 인용된 부분은 판정할 수 있으나 없는 S-09 원인 행을 꾸며 만들지 않는다. 공식 재논의 관련성만 있고 citation 경로가 없으면 미확정이다. 현재 claim의 이후 인용으로 과거 초안을 재해석하지 않는다.
- [ ] **wire와 화면.** S-09의 기존 `artifacts`는 유지하고 생성 초안용 별도 목록(계획 전용)을 각 실제 원인 행에 추가한다. 초안 버전·source official 버전·생성 당시 topic 버전·현재 topic 버전·부분의 안정된 템플릿 제목 또는 미확정, 재논의 번호/상태, 안전한 원인 문장을 담는다. S-10은 각 과거/최신 초안에 같은 결과를 표시하고 해당 S-09 실제 행으로 링크한다. 직접 인용 변경에 S-09 행이 없다면 링크를 숨긴다. S-09에서 S-10은 해당 숫자 버전의 안정된 anchor로 연결한다. import 번호와 생성 초안 버전 namespace는 분리한다. wire optional 빈 목록은 생략하여 기존 S-09 키 호환을 유지한다. 링크 anchor는 숫자와 고정 section slug만 사용하며 UUID를 싣지 않는다.
- [ ] **정확한 표지.** S-10에 `Artifact impact review`, `Review needed`, `Affected part: {section}`, `Affected part: undetermined`, `Cause: {safe cause}`, `Draft v{draft} · based on official v{official} · generated at Topic v{generated} · current Topic v{current}`, `Open recorded change (S-09)`. S-09 원인 행에 `Generated artifact drafts`, `PRD draft v{draft}`, 동일한 `Affected part`·`Cause`, `Open artifact draft (S-10)`을 쓴다. 기존 import 행은 `Recorded artifact impact`과 `Affected part: undetermined`를 추가하되 기존 번호·버전 문자열을 바꾸지 않는다. 실제 미결 영향이 없으면 `No recorded impacts for this draft.`; 정보 부족 때문에 무영향이라고 단정하지 않는다. 기존 엔트리 1의 `Review needed — sources changed since generation.`은 일반 stale로 유지하고 부분 확정과 별도다.
- [ ] **실시간 / 알림.** S-10은 선행 계획의 `Topic`, `Agreement`, `Claim`, `Material`, `Share`, `Artifact`에 실제 고객 중계 `ClientRelay`를 더하고 S-09도 관련 `ClientRelay`와 선행 `Artifact`를 포함하도록 기존 구독을 점검한다. 영향은 페이지가 열린 때만 약 300ms debounce 후 reflected read한다. 기존 원천 이벤트의 `topic`, `agreement`, `client_relay` 및 선행 계획 전용 `artifact` 알림만 사용한다. 새 SSE 종류·payload·attention 없음. replay와 live의 현재 접근 재판정을 유지한다.
- [ ] **테스트와 conformance.** I/O 표 전체를 순수 비교 및 application/server 테스트로 고정한다. 특히 명시 invariant의 전/후, 같은 topic의 무관 invariant, 같은 claim의 두 부분, 다른 claim, 과거 초안/재생성, 정정과 여러 단계 대체, 동일 버전의 다른 진술, 원인 중복, 열림 중 추가 원인, 닫힘, 생성 이전 원인, 직접 변경이지만 carrier 없음, lineage 결손, 기록된 import 사실과 별도 namespace, 다른 사안, 읽기 직전 구성원 제거·철회, 보호 정보와 UUID 누출을 검증한다. 이벤트 수·본문·공식·실행 stream은 읽기 전후 동일. 기존 `reconsideration::react`의 원자 batch 및 비가역 정지/무관 실행도 전후 검사한다.
- [ ] **세 backend.** `crates/application/src/testkit/conformance/persistence.rs` 공용 시나리오에서 실제 principal 두 명과 공식화·생성·명시 invariant 포함 및 client citation을 만들고, 개정·정정·대체와 열린 재논의 추가 원인 뒤 양 표면 판정을 memory·PG·Turso에 동일하게 검증한다. 별도 import/link/개정으로 실제 `ArtifactImpactRecorded`와 미확정을 검증하고 초안과 식별을 분리한다. 이전 인코딩 초안과 없는 필드, 현재 접근 철회 및 다른 사안, 반환 전 재확인도 검증한다. DB가 초안을 실제 topic snapshot에 포함함을 확인한다. 새 저장 이벤트는 없으므로 기존 conformance와 canonical을 변경하지 않는다.
- [ ] **Browser / 문서.** 신규 `e2e/artifact-impact.spec.ts`(계획 전용) 정확히 3 tests: (1) 두 구성원이 생성한 PRD에서 포함 I 개정과 무관 I 개정, S-09/S-10 live 원인·부분 및 import 링크 사실의 미확정과 무관 부분 불변; (2) 인용 진술 정정·대체 및 이미 열린 재논의 후속 원인, 과거/현재 버전·해당 부분·무관 부분, 기존 비가역 정지 및 무관 실행 확인; (3) 결손 lineage의 미확정, 비구성원/제거·Only-me/철회 차단과 타 사안 불변. 실제 명령과 양성 fence를 거친 reflected read로 검증하고 `e2e/support.ts` 기존 닫힌 폼·접근·noLeaks helper를 재사용한다. `playwright.config.ts` testMatch에 등록하고 README에 두 화면·미확정·기록 사실과 파생 판정 구분을 쓴다. 엔트리 1 목표 50/49/130에서 각각 +1 spec/+1 existing spec/+3 tests = 전체 **51 specs**, existing **50 specs**, backend stack당 **133 tests**.

**Acceptance Criteria:**

- 명시적으로 사용한 불변 조건의 개정과 생성 시 인용한 고객 진술의 정정·대체는 S-09에 실제 원인 행이 있는 경우 양 화면에서 같은 원인과 해당 부분만 연결하고, 미상 범위는 미확정이다. 기존 import 사실은 그 자신의 버전에만 남는다.
- 읽기 및 live 재조회는 ledger·본문·합의·재논의·실행을 변경하지 않는다. 5.8/5.9 원자 반응은 원인 명령의 기존 동작 그대로다.
- 현재 권한이 없는 사람·소스의 내용과 식별 메타데이터가 어떤 표면에도 나오지 않고, memory·PG·Turso가 같은 결과를 낸다.

## Implementation Notes

- 계획 전용 선행 이름은 7.1의 실제 이름과 일치함을 확인했다(`artifact/generated/`, `services/artifact_generated/{commands,context,read,render,digest}`, `crates/wire/src/artifact.rs`, `crates/web/src/artifacts.rs`, `Route::Artifacts`, `ChangeKind::Artifact`, `DomainEvent::GeneratedArtifact(DraftGenerated)`, `LineageState::Premise{state,depth}`, `OmissionKind::Evidence`, `official_content_of`). 새 영속 이벤트·명령·상태·projection·migration은 만들지 않았다(기존 golden `.hex` 불변, 신규 golden 1개).
- 도메인(`artifact/generated/events.rs`): 별도 선택 필드 대신 7.1의 `LineageEntry` 계보를 재사용해 enum 값만 추가했다: `LineageSource::{Invariant, ClientCitation, ImpactBasis}`, `OmissionKind::{Invariants, Citations}`. 기존 인코딩에는 영향이 없고 이전 바이트는 그대로 decode된다. 신규 golden `artifact_draft_generated_impact_lineage.canonical.hex`(populated 사례: 마커·불변 조건·인용·두 누락)와 이전 golden 불변·serde round-trip·fold 수용 테스트, adapters `event_wire` round-trip(payload/canonical 재구성)을 추가했다.
- 생성 시 계보(`context.rs`, `render.rs`): `Premises and evidence` 맨 앞에 `ImpactBasis` 마커(이 계보 기록 여부; 불변 조건·인용이 0개여도 항상 기록) → 현재 사안 불변 조건 최대 16개(제안/개정 순서, 항목마다 invariant id·당시 버전·진술 ref·마지막 제안/개정 event id) → 기존 전제·근거. 포함된 각 claim(전제 사슬·조건 섹션·공개 이견의 claim과 dispute 상대 claim)의 생성 당시 `interprets`를 부분별 `ClientCitation`(진술 id, 인용 wording 버전, claim id, claim의 인용 설정 event id)으로 남긴다. 본문에는 불변 조건 진술과 `Cited client statement n, wording vk (cited by a claim; not verified)`만 쓰고 진술 원문은 넣지 않는다. 인용이 있으면 relay stream expected를 선언해 인용 판단 뒤 정정/대체 커밋이 충돌한다. 인용 목록은 최대 32개(초과분 `Citations` 누락 표시와 정확한 개수), 계보 256 상한은 인용 뒤 근거가 양보한다.
- 호환: `read.rs::lineage_matches`는 `ImpactBasis`가 없는 이전 초안을 새 항목(불변 조건·인용·마커·해당 누락)을 뺀 계보와 비교하므로 이전 초안은 새 항목 때문에 `ReviewNeeded`가 되지 않고, 새 항목이 없다고 부분 영향을 만들지도 않는다. 마커가 있는 초안은 전체 비교(불변 조건을 나중에 추가해도 일반 stale)한다. 마커는 `sections` wire에서 숨긴다.
- 공유 판정(`artifact_generated/impact.rs::derive`): 스냅샷 하나에서 사안 stream 위치/버전, 불변 조건 개정, relay 정정·대체를 한 번 훑고 `(초안, 부분, 원인 event)`당 한 줄로 dedupe한다. (1) 초안이 나열한 불변 조건의 생성 이후 개정 → `Premises and evidence`와 이전/현재 버전; (2) 초안이 부분별로 저장한 인용의 진술이 생성 이후 정정(wording 버전 증가) 또는 대체(번호 기반 해석, 대체 사슬을 따라가며 단계마다 별도 원인); (3) 초안의 공식 event id가 `ReconsiderationOpened.official_event_id`와 같은 재논의의 기간(`max(agreed_topic_version, 생성 topic 버전)` 초과, 닫힘은 닫힌 topic 버전까지)에 있는 유효한 `context_reason::causes_since` 원인 — 위 (1)(2)와 같은 원인이면 재논의 번호/상태만 덧붙이고, 원인 대상이 claim/material이면 계보의 `PremiseClaim·ClaimCondition·ConditionalClaim·Dispute·Objection·Evidence` 항목의 id와 일치하는 부분만, 그 외는 `Affected part: undetermined`. 순서는 원인 ledger 위치, 초안 버전, 부분(미확정 마지막). 생성 이전 변경은 `ledger 위치`와 topic 버전 둘 다로 제외한다.
- 표면: S-10은 `ArtifactDraftWire.impacts`(비면 생략, `source_unavailable`이면 항상 빈 값), S-09는 `ImpactChangeWire.generated_drafts`(비면 생략)에 같은 `ArtifactImpactWire`를 싣는다(키: draft/official/generated/current 버전, 부분 제목 또는 null, 재논의 번호·상태, 안전한 문장, S-09 행 anchor 버전 또는 null). 직접 변경(불변·인용)의 문장은 숫자만으로 만든 고정 문장이고 재논의 연결 원인은 기존 S-09 문장(`context_reason::reasons_of`)이다. S-09는 `for_review`가 같은 스냅샷에서 원인·재논의를 재사용하고 읽을 수 없는 초안(근거 비가시/본문 없음)은 제외하며 판단 실패 시 초안 영향만 숨기고 S-09 자체는 영향을 받지 않는다. 기존 import `artifacts` 행은 `Recorded artifact impact`·`Affected part: undetermined` 표시만 더하고 `Linked artifact n, version v: …` 문장은 그대로다. S-10/S-09 구독은 각각 `ClientRelay`(+S-09는 `Artifact`)를 추가했고 새 SSE·attention은 없다.
- 읽기는 기존과 같이 full snapshot 1개 + light access 재확인 1회다(S-09는 이미 있던 스냅샷을 재사용). 초안이 하나도 없는 사안의 S-09 비용은 `fold_generated` 한 번뿐이다.
- 테스트: domain `generated_artifact` +2(새 golden·이전 golden 불변/round-trip, 태그 단정 확장), adapters `event_wire` +1, wire `envelope_round_trip` +1(생략/키 집합), application 단위 `artifact_generated::impact` 7(정정·대체 사슬·부분별, 생성 이전, 이전 초안, S-09 carrier 유무, 개정 이후만, 재논의 기간/닫힘/다른 공식, 미확정 한 줄)·`read` 2(`lineage_matches`)·`render` +1, 통합 `artifact_generated` +3(불변 개정 양 화면·무관/생성 이전 불변·불가 초안과 비구성원), 공용 conformance `artifact_impact` 시나리오 1개(memory·PG·Turso 통과; 이전 인코딩 초안, 읽기 무쓰기, 철회, 구성원 제거 포함), web `artifacts` +3·`impact` +2(+기존 문자열 갱신), server `artifact_access` 기존 테스트 확장(JSON 동일·키 집합), e2e `artifact-impact.spec.ts` 3 tests(README 51 spec / existing 50 / 133 tests; `support.ts`에 `generatePrd`·`officializedWithPremise`·영향 helper 추가, `artifact-prd.spec.ts`는 `generatePrd`를 공유하도록 정리).
- 보수적 선택: 불변 조건에는 상태 필드가 없어 `Premises and evidence`에 진술·버전만 나열(상태 표시 없음), 불변 조건 번호는 사안 내 제안 순서 번호(`Invariant n`), 불변 조건 16개·인용 32개 상한과 누락 표시, relay 이벤트의 "생성 이후"는 ledger 위치로 판단, 인용 판단은 claim별 마지막 `interprets` 설정만 사용. 브라우저 spec은 "이전 인코딩 초안"을 만들 수 없으므로 결손 lineage는 "불변 조건이 생기기 전에 생성된 초안(마커만 있고 불변 항목 없음)"으로 검증하고, 실제 이전 인코딩과 carrier 없는 직접 변경은 단위 테스트와 공용 conformance로 고정했다. 정정/대체가 인용 claim을 거치면 기존 6.5 동작대로 사안 carrier(와 첫 원인이면 재논의 개시)가 생기므로 browser에서는 모든 인용 변경이 S-09 행을 가진다.
- 검증: `cargo check --workspace --all-targets --features ideapot-adapters/pg,ideapot-adapters/turso`, workspace clippy `-D warnings`(pg,turso), wasm clippy, `cargo fmt --check`, application/web/server/domain/wire/adapters 집중 테스트, memory·PG·Turso 공용 conformance 통과; PG compose e2e는 신규 spec 3건과 `artifact-prd`·`invariant-impact`·`impact-review`·`reconsideration`·`client-relay-correction`·`client-relay-context`·`ai-stale`·`private-revision`·`topic-workbench`·`consensus`를 실행했다.
- 리뷰 후속(7.2): (1) 불변 조건 17개·인용 33개 통합 테스트(유지 16/32, `Invariants` 1·`Citations` 정확한 개수, 계보 ≤256). (2) 본문 `Invariant {n} (version v)`로 제안 순서 번호를 표시해 원인 문장 `Invariant {n} was revised…`와 식별 가능(본문 텍스트만 변경, `InvariantItem.number`, 계보 인코딩·.hex 불변). (3) S-10 첫 렌더에서 `artifact-draft-` fragment를 `scroll_into_view`하고 e2e가 `toBeInViewport`를 확인. (4) `read.rs::impacts()` 실패 시 빈 영향으로 저하(목록·생성 폼은 유지), 테스트 추가. (5) 마커 없는 이전 초안은 저장된 `Evidence` 누락이 있으면 근거 항목을 접두사 비교하고 누락 항목 자체는 무시해 새 예산 때문에 `Review needed`로 뒤집히지 않으며 테스트 추가. (6) 수용: 일반 stale 표지(`Current`가 아닐 때의 `Review needed — sources changed…`)와 부분 영향의 `Review needed`는 계획대로 별개이며, 표준 `Current` 초안에 부분 영향이 `Review needed`로 보일 수 있음. (7) 보류: 마커 없는 이전 초안도 `No recorded impacts for this draft.`를 표시함(변경하지 않음).
- 2차 리뷰 후속(7.2): (A) 대체 사슬은 relay 전체를 훑어 생성 이전의 대체(1→2)도 사슬 구성원으로 인정하고, 생성 이후 이벤트만 영향을 낸다. 사슬의 어떤 구성원(대체 진술 포함)의 생성 이후 정정도 영향이며(원래 인용 진술은 인용 wording 버전 초과일 때, 그 밖은 `version-1 → version`), 사슬 밖 진술은 영향이 아니다. (B) 분쟁(Dispute) 계보는 `related_id`(분쟁 대상 claim)로도 부분에 연결된다. (C) `ImpactBasis` 마커가 없는 초안은 식별자로 부분을 얻지 못하고 미확정으로 남는다(`lineage_parts` 게이트). (D) 영향 판단 실패는 "영향 없음"이 아니다: S-10은 초안별 `impacts_unavailable`(false면 생략)과 문구 `Impact assessment is unavailable for this draft.`, S-09는 `ImpactReviewWire.generated_drafts_unavailable`(false면 생략)과 `Impact assessment is unavailable for generated artifact drafts.`(S-09는 어느 행인지 알 수 없어 행 앞 섹션 수준 한 줄; 문구는 "this draft"가 아닌 복수형으로 달리했다). 원천 불가 초안은 둘 다 표시하지 않는다. (E) S-09 `li` id는 `…-generated-draft-{draft}-{part-slug}`로 부분마다 유일하고 `#artifact-draft-{n}` 앵커는 그대로다. (F) `Closure::Reofficialized`의 창은 닫는 `DecisionOfficialized`의 topic 버전에서 끝나고, 닫는 기록을 해석할 수 없으면 0이 아니라 무제한(보수적 과포함)이며 테스트했다; 웹 라벨 `closed: re-officialized`/`closed: no change needed` 테스트 추가. (G) 불변 조건 번호는 `context::invariant_ordinals` 하나로 본문과 원인 문장이 공유한다. 같은 id의 재제안은 `InvariantExists`로 도메인이 거절하므로 두 번 제안은 도달 불가(반증), 그래서 드리프트 테스트는 추가하지 않았다. (H) 관계 stream 보호 선언은 최종 계보의 `ClientCitation` 항목에서 도출하고 `section_heading`은 완전 match다. (I) 같은 claim이 두 부분에 인용된 정정 테스트를 추가했다. 가져온 산출물의 `ArtifactImpactRecorded`와 생성 초안의 S-09 공존은 공용 conformance에 새 import/link 하네스(수백 줄)가 필요해 추가하지 않고, 실제 PG e2e(`artifact-impact` 테스트 1)가 같은 행에서 검증한다.

## Plan Change Log

- 2026-11-07: 선행 7.1의 실제 계보(`LineageEntry`)가 부분별 출처를 이미 제공하므로 "선택적 typed 확장 필드" 대신 enum 값 추가로 구현한다(`LineageSource`·`OmissionKind`). 필드 확장이 없어 기존 golden은 바뀌지 않는다.
- 2026-11-07: 새 항목이 없는 이전 초안과 불변 조건/인용이 0개인 새 초안을 구별하기 위해 `LineageSource::ImpactBasis` 마커를 추가했다(계획에 없음). 이전 초안은 새 항목을 제외하고 비교하고 부분 영향을 만들지 않는다.
- 2026-11-07: 불변 조건에는 상태가 없어 계획의 "상태·내용·버전" 중 상태를 쓰지 않는다. 불변 조건 16개/인용 32개 상한과 `OmissionKind::{Invariants, Citations}` 누락 표시를 추가했다(256 계보 상한 보호).
- 2026-11-07: 브라우저 spec(2)의 "carrier 없는 직접 인용 변경"은 6.5 동작상 인용 claim이 있으면 carrier가 항상 생기므로 browser가 아닌 단위 테스트와 공용 conformance로 검증하고, browser는 정정·대체·대체 사슬 각 단계의 S-09 행 연결을 검증한다. 결손 lineage(3)는 이전 인코딩 대신 불변 조건 이전에 생성된 초안으로 대체했다.

## Review Triage Log

- 1차 검토(구현자와 같은 sonnet-5.5 계열 reviewer): blocker 없음, low 7건. 구현자와 모델이 같아 객관성이 부족하다는 사용자 지시로 2차 검토를 따로 했다.
  - 수정: 상한 테스트, 본문의 `Invariant n (version v)` 번호, S-10 fragment scroll, 영향 파생 실패 시 S-10이 실패하지 않음, 미표식 초안의 evidence 상한 허용.
  - 수용: 일반 standing `Current`와 부분 영향 `Review needed`가 서로 다를 수 있음(계획이 일반 stale 줄과 부분 영향을 분리). 보류: 7.1 초안의 "No recorded impacts" 표시.
- 2차 검토(`bmad-code-review` thorough, gpt-6.1-sol: edge-case-hunter·intent-alignment, glm-5.3: blind-hunter·verification-gap):
  - 수정: 생성 전 supersession 연결과 체인 구성원 정정의 영향 귀속, dispute의 `related_id` 매칭, 미표식 초안의 부분 귀속 금지(undetermined 유지), 평가 실패를 "영향 없음"으로 표시하지 않고 `Impact assessment is unavailable …` 표시, S-09 행 id의 부분별 고유화, `Closure::Reofficialized` 테스트와 창 끝 해석 실패 시 무제한 창 처리, relay stream guard를 lineage에서 도출, `section_heading` 완전 매칭, 같은 claim 두 부분 테스트.
  - 반증: 같은 invariant id의 이중 제안(도메인이 `InvariantExists`로 거부). 공통 helper `invariant_ordinals`로만 정리.
  - 보류(`deferred-work.md`): S-09 이중 원인 계산, `current_topic_version` 복제, 실패 로그, S-09 `Artifact` wake, 조건부 전제 인용 이중 계산, relay 이차 스캔, 브라우저 legacy·live 행 단언, 가져온 artifact 공존의 shared conformance, 접근 경합 주입 테스트.
- 게이트: 첫 실행은 `CleanHuge`의 대형 타깃 정리(사용자 지시)로 중단되어 처음부터 재실행했고, 전부 통과했다.

## Design Notes

- `ArtifactImpactRecorded`는 import aggregate의 명시 링크와 현재 business version을 전제로 하므로 엔트리 1의 별도 generated stream에 합칠 수 없다. 기존 사실을 소비하면서 생성 초안은 별도 계보 비교로 도출하는 것이 가장 작은 일관된 경계다.
- 선행 계획은 공식 문구·claim·자료의 부분 계보를 요구하지만 불변 조건 자체나 claim의 고객 진술 citation 보존을 명시적으로 보장하지 않는다. 실제 쓰인 불변 조건과 citation을 생성 시 보존해야 사후 매칭이 허구가 되지 않는다. 과거 데이터에 그 증거가 없으면 범위를 만들어내지 않는다.
- 새 이벤트를 추가하지 않는 설계다. 만약 선행 이벤트의 호환 확장 외에 별도 영속 이벤트가 불가피하다는 사실이 구현 중 발견되면 임의로 추가하지 말고 계획 변경을 기록하고 결정받는다. 새 영속 이벤트가 승인되면 필수 체크: domain canonical·새 golden, `artifact`/`access`/`comment`/`constitution`/`substrate` 등 exhaustive/no-op, application projections·anchoring·round_opening, adapter `event_wire`·`ledger_codec`·`legacy_identity`, `ports/persistence.rs::workbench_topic_of`, memory `commit_memory`의 `belongs`와 `_ =>` fallback 전 명시 arm, PG/Turso `topic_store` 귀속·projection, cause/impact fallback, 공용 conformance, notification decision/topic 및 wire ChangeKind·server SSE replay/live 권한을 모두 점검한다. 기존 golden은 수정하지 않는다.

## Verification

구현자는 `local://impl-rules.md`의 target 환경·직렬 cargo 정책과 검증 규칙을 따른다. 메인 검증자가 구현 후 한 번 실행: `cargo check --workspace --all-targets --features ideapot-adapters/pg,ideapot-adapters/turso`, 관련 domain/application/wire/server/web 테스트와 memory·PG·Turso 공용 conformance, fmt·clippy, 신규 browser 3건 및 `artifact-prd`, `invariant-impact`, `reconsideration`, 고객 진술 정정·실행 회귀, 두 backend 전체 e2e. 기존 golden은 변경하지 않는다.

## USER-DECISION DEFAULTS

1. 생성 초안의 부분 영향은 새 ledger 사실이 아니라 읽기 파생이며 기존 import의 `ArtifactImpactRecorded`는 그대로 기록된 사실이다.
2. 실제 포함한 불변 조건을 `Premises and evidence`에 싣고 그 부분 계보를 저장한다. 실제 포함한 claim의 고객 진술 인용 버전도 생성 당시 보존하되 고객 진술 원문을 새로 넣지 않는다.
3. 정확한 식별자·버전·명시 인용 경로만 부분 영향의 근거다. 공식 재논의나 기존 import 사실이 대상을 연결하지만 부분을 증명하지 못하면 범위 미확정이다.
4. 생성 이전 변경은 소급 영향이 아니며 이미 열린 재논의에서도 생성 이후 추가된 원인은 개별 판정한다. 닫힘은 초안 검토 완료가 아니다.
5. S-09의 기존 import 번호와 생성 PRD 버전은 분리하고 실제 원인 행과 S-10 버전만 교차 연결한다. carrier 없는 직접 인용 변경에 가짜 S-09 행은 만들지 않는다.
6. 기존 원천 알림을 재사용하고 새 SSE·attention·외부 알림을 만들지 않는다. 영향 범위는 현재 구성원과 공통 공개 소스에 한정한다.
7. 신규 browser spec 3건을 추가해 엔트리 1 목표 대비 51 전체 specs / 50 existing specs / backend stack당 133 tests를 목표로 한다.

## Auto Run Result

- status: built. 기준 revision `2c05d2f`.
- 게이트: fmt, clippy(workspace, s3, extract), workspace test 2255 passed, local/s3 blob, extraction, pg_ignored, conformance(memory/Turso/PG), xtask verify, wasm build/clippy, license 통과.
- e2e: PG 133 passed, Turso 133 passed. README 기준 51 spec files / 50 `existing` / 133 tests per stack.
- 새 이벤트 없음. 새 golden 1개(`artifact_draft_generated_impact_lineage.canonical.hex`), 기존 golden 변경 없음.
- 리뷰: 1차 sonnet-5.5(구현자와 동일 모델), 2차 `bmad-code-review` thorough(gpt-6.1-sol, glm-5.3). 보류 항목은 `deferred-work.md`.
