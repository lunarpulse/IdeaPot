---
title: '개념 정정에서 주장·결정·산출물 영향 찾기'
type: 'feature'
ticket: '7'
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
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-artifacts-and-handoff/story-concept-meanings-plan.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-artifacts-and-handoff/story-concept-relations-plan.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-artifacts-and-handoff/story-artifact-impact-plan.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-client-relay/story-client-acceptance-plan.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-officialization-and-impact/story-reconsideration-plan.md'
warnings: ['oversized']
deferred: []
---

표기: 7.5의 `concept` 모듈·`MeaningCorrected`·S-06·`Route::Concepts`·`ChangeKind::Concept`·`NotificationDecision::Concept`와 7.6의 `MeaningLinkRecorded/Corrected/Retracted`·`RelationRecorded`·snapshot 한정 claim handle은 **선행 계획 전용**이며 아직 구현 전이다. 이 계획의 새 이름(`ChangeCauseKind::ConceptCorrected`, `ChangeTarget::ConceptMeaning`, `services/concept/impact.rs`, `ReachedTargets`, `services/context_change.rs::caused_advance`, `ClaimMeaningCorrectionWire`, `ImpactConceptCorrectionWire`, `ImpactClaimRoleWire::LinkedToCorrectedMeaning`, `ClaimReviewNeedWire::LinkedMeaningCorrected`, `ArtifactImpact` concept arm, `e2e/concept-correction.spec.ts`, 화면 문구)도 모두 **계획 전용**이다. Code Map의 기존 이름은 현재 트리에서 확인했다. 7.6 완료 후 7.5/7.6/7.2(7.3·7.4 포함)의 실제 이름을 다시 읽고 이 계약을 보존해 구현하며 차이는 Implementation Notes에 적는다.

<intent-contract>

## Intent

**Problem:** 개념 의미를 정정해도(7.5) 그 옛 의미에 명시 연결된 주장·결정·공식 기록·고객 진술(7.6)과 그 주장/공식 기록을 계보로 쓴 산출물 부분(7.1/7.2)을 찾을 수 없고, 공식 결정에 닿는 정정이 5.8 재논의·5.9 실행 정지로 이어지지 않는다. AD-3 표(개념 정정 → `claim`·`agreement` 재검토 표시)와 현재 코드(주장 재검토는 읽기 계산 `claim_review_need`, 공식 재논의·실행 정지는 `reconsideration::react`) 사이의 차이를 기존 경로로 메워야 한다.

**Approach:** 정정 시점에 활성이던 7.6 링크·7.5 관계만을 식별자로 따라가는 순수 읽기 판정 하나(`ReachedTargets`)를 S-06·S-09·S-02·attention·S-10이 공유한다. 정정이 결정 쪽(현재 결정 문안·현재 공식 기록 또는 그 premise chain의 주장)에 닿을 때만 정정 명령의 같은 원자 batch에 기존 `TopicContextAdvanced`(새 원인 변형)와 `reconsideration::react`의 열림·실행 판단 요청을 더한다. 주장 재검토는 `claim_review_need`의 읽기 판정으로 유지한다.

## Boundaries & Constraints

**Always:**

- **도달 판정(식별자만).** 정정 이벤트 E(`MeaningCorrected { concept, meaning, previous_version p, version }`)가 닿는 대상은 concept stream ledger 순서에서 E **직전에 활성**인 `(concept, meaning)` 링크 중 연결 version ≤ p인 것의 대상뿐이다: claim(내부 id·연결 당시 claim version), decision wording version, official record version, client statement(번호·version). 그리고 E 직전 활성인 관계 중 도착이 이 의미이고 type이 `DependsOn`인 **한 단계** 출발 의미(정보 표시 전용, 그 의미의 링크로 다시 확장하지 않음). 전이·추론·문자열/철자 유사도·같은 사안이라는 사실·시간 근접은 쓰지 않는다. 링크·관계의 조건 텍스트와 source(비공개 가능)는 판정에 참여하지 않는다. E 뒤의 링크 생성·정정·철회는 E의 도달 집합을 바꾸지 않는다(이력 보존). 한 번의 ledger 순회로 계산하며 명령·모든 읽기가 같은 함수를 쓴다.
- **결정 도달(=반응 조건).** 같은 command snapshot(정정 직전)의 `premise::premise_graph`에서 (a) 링크된 wording version이 `PremiseGraph::targets()`(현재 문안·현재 공식 기록의 문안)에 포함되거나, (b) 링크된 official version이 현재 공식 기록이거나, (c) 링크된 claim이 `PremiseGraph::claim_hit`로 target chain에 닿을 때만 "결정 도달"이다. 이전/교체된 문안·공식 버전, chain 밖 claim, statement, 관계만 닿은 정정은 결정 도달이 아니다. chain이 `truncated`이고 링크 claim이 hit되지 않으면 반응하지 않고 `Decision impact: undetermined`로 표시한다.
- **기록된 사실(결정 도달 시에만, AD-3·AD-7).** 7.5 정정 명령의 같은 원자 commit에 (1) `topic::decide_advance_context`의 `TopicContextAdvanced { material_id: None, material_version: None, cause: Some(ChangeCause { kind: ConceptCorrected, target: ConceptMeaning { concept, meaning }, event_id: E }) }`(topic +1), (2) 같은 cause로 `reconsideration::react`가 돌려준 모든 expected·이벤트(공식 기록이 있고 열린 재논의가 없으면 `ReconsiderationOpened` + 5.9 `execution::decide_request_judgments`의 판단 요청/정지; 이미 열려 있으면 열림 없이 carrier가 `context_reason::causes_since`로 기존 재논의에 합류)를 더한다. 반응 이벤트 header의 `causation_id`=E의 event ID, `correlation_id`=command id. 6.5 `client_relay/context.rs::caused_reaction`과 바이트·순서가 같은 경로를 쓴다. 결정 도달이 아니면 concept stream 외 쓰기 0이다. 개념 모듈은 다른 aggregate stream에 자기 이벤트를 쓰지 않고, 반응 이벤트는 각 소유 모듈의 decide가 만든다.
- **파생 읽기(AD-5).** 영향 목록·주장 재검토·산출물 부분·미확정 표시는 저장하지 않고 매 읽기 같은 snapshot에서 ledger(정정·링크·관계·premise graph·초안 lineage·재논의)로 다시 계산한다. 새 영향 이벤트·projection·migration·상태 저장은 없다. 링크와 그 version이 이미 ledger 사실이라 재현 가능하므로, 3.13 `ArtifactImpactRecorded`처럼 별도 사실로 복제하지 않는다. 반대로 공식 합의 standing·실행 허용을 바꾸는 반응은 5.8/5.9와 AD-6(topic version에 묶인 합의) 때문에 반드시 기록된 사실이어야 한다.
- **주장 재검토(`claim_review_need` 읽기 유지).** claim의 활성 링크가 옛 version(< 현재 meaning version)을 가리키고, 그 사이 정정 E 뒤에 해당 claim의 `ClaimReviewed`가 없으면 미해결이다. 링크를 현재 version으로 정정(7.6)·철회하거나 claim을 검토하면 해소된다. 서버가 계산한 미해결 목록을 `ClaimWire`에 싣고 `claim_review_need`가 마지막 순위 `LinkedMeaningCorrected`로 판정한다. claim stream에 쓰지 않는다.
- **산출물(7.2 확장).** 7.2 `artifact_generated/impact.rs::derive`에 개념 정정 arm을 더한다: 초안 생성 ledger 위치 뒤의 E만, E의 도달 claim id가 `lineage_parts`(현행 claim lineage 항목)에 있으면 그 부분, 도달한 official/wording이 초안의 공식 event/문안과 같으면 `Affected part: undetermined`. 결정 도달 E는 S-09 행에 연결하고, 아니면 행 없이(7.2 직접 인용 변경과 같은 규칙) S-10에만 표시한다. `ChangeTarget::ConceptMeaning`이 `lineage_parts`의 `_ => false`에 조용히 빠지지 않게 명시 처리한다. 계보 없는 과거 초안·import 산출물에 영향을 만들어내지 않는다.
- **미확정.** 정정이 아무 링크에도 닿지 않으면 `No recorded links reach claims or decisions; other dependence is not known.`로 표시하고 "영향 없음"이라 단정하지 않는다. truncated chain은 결정 영향 미확정, 부분을 특정하지 못하는 초안은 부분 미확정이다.
- **가시성(AD-8).** 반응 판정은 모든 현재 구성원 공통 가시 대상(claim·decision wording·official record·client statement 기록)만 쓰므로 topic 전진 자체가 비공개 존재를 누설하지 않는다. 표시는 viewer별 7.6 필터 후 링크만, 7.6 snapshot handle 규칙(필터 후 번호)으로 보인다. 비공개 source, 접근 상실 대상, 7.1 공통 가시 범위를 통과하지 못한 초안·부분은 행·개수·placeholder·문장 어디에도 없다. DTO·DOM·URL·SSE·오류에 claim/member/event/content UUID를 새로 싣지 않는다(기존 S-02/S-09 `claim_id`는 유지, 새 DTO에는 금지). 작성자/정정자는 handle 또는 `a former member`.
- **인가·순서.** 정정 명령은 7.5 순서(`person` → raw 제어문자 → trim/길이 → `member_snapshot` → idempotent replay → 판정 → decide → 원자 commit) 그대로다. 반응은 replay 뒤 같은 snapshot에서 판정하며 digest·receipt 바이트는 7.5 그대로다(반응은 입력이 아님). 제거된 구성원의 replay는 `not found`. 링크가 있는 의미의 정정은 반응 여부와 무관하게 decision stream(없으면 0)·`premise::premise_declarations`의 target chain claim streams·official stream을 s1 version으로 선언하고, 반응 시 `react`의 expected(열림이면 execution stream)를 더한다. 7.5의 source 선택 시 `All` guard 규칙은 그대로이며 반응만으로 topic 전체 guard를 추가하지 않는다. 경합은 Conflict, 부분 기록 없음.
- **읽기 비용.** S-06·S-09·S-02·attention·S-10 각 읽기는 full snapshot 1회 + 반환 직전 light access 재확인 최대 1회이고 premise graph·concept fold·재논의 fold·초안 fold를 공유한다. S-02와 attention의 live 재조회 종류에 `Concept`를 더하되 기존 debounce(없으면 약 300ms)로 묶는다. 새 always-open 섹션은 `settledTopicText`에 등록한다.
- **알림.** 새 `ChangeKind`·`NotificationDecision`·SSE payload는 없다. `MeaningCorrected`는 7.5 Concept, 반응 이벤트는 기존 topic/agreement/execution 알림 결정을 그대로 쓰며 live·replay에서 현재 자격을 재판정한다. attention은 기존 `claim_review_needed`(새 사유 arm), `understanding_outdated`, `reconsideration_open`, `execution_judgment_requested`를 재사용한다. 개념/산출물 전용 attention은 7.11이다.

**Never:** 자동 결정·합의·재공식화·`NoChangeConfirmed`·재논의 닫기·claim 검토/상태 변경·링크 재지정·관계 생성, claim·decision stream 직접 쓰기, `PremiseChanged` 원인 위조, 링크 없는 추측 영향, 전이 확장, 조건/if 전제·불확실성의 사실 전환, 외부 통지·전달(7.8 이후), 새 영속 이벤트 타입·projection·migration·port 메서드, 기존 golden `.hex` 수정, `serde_json::Value`·새 `#[allow(clippy::...)]`, 과거 정정에 대한 소급 반응 기록.

## I/O & Edge-Case Matrix

| 상황 | 입력 / 상태 | 결과 |
|---|---|---|
| 공식 결정 도달 | 공식 v1의 premise claim P에 meaning M v1 링크, 비가역 실행 X; 구성원이 M v1→v2 정정 | 한 batch: MeaningCorrected + `TopicContextAdvanced(ConceptCorrected)` + `ReconsiderationOpened` + X 판단 요청(정지). S-06/S-09에 원인·P·공식 v1·재논의 번호; P 기여자 attention; 무관 claim·실행·다른 사안 불변 |
| 직접 공식/문안 링크 | M이 official v1 또는 현재 wording에 링크 | 위와 같은 반응; decision/official `determined` |
| 재논의 이미 열림 | 다른 원인으로 열린 재논의 중 정정 | 새 열림·판단 요청 없음, carrier가 기존 재논의 원인 목록에 합류 |
| 공식 없음 | 현재 문안 premise에 닿음, 공식 기록 없음 | topic 전진만(이전 topic version 동의는 기존 AD-6 규칙으로 무효), 재논의 없음 |
| chain 밖 claim·statement | M이 chain 밖 claim C와 statement s에만 링크 | concept stream만 기록, topic version 불변, S-09 행 없음; S-06에 C·s, S-02 C `Review needed`, C 기여자 attention(S-09 링크 없음) |
| 이전 버전 링크 | 링크가 교체된 wording/official 버전을 가리킴 | 결정 도달 아님, S-06에 과거 버전 대상으로만 표시 |
| 링크 없음 | 정정한 의미에 활성 링크 없음 | 반응 없음, 미확정 문장 |
| 해소 | C 링크를 v2로 정정 또는 철회, 또는 C 검토 | C의 재검토 필요 해소; 과거 원인 이력·S-09 행 유지 |
| 산출물 | PRD 초안이 C·P를 부분 계보로 사용, 생성 뒤 정정 | 해당 부분만 `Review needed`; official 링크만 닿으면 `Affected part: undetermined`; 생성 전 정정은 무영향 |
| 정정 후 링크 | E 뒤 새 링크 생성 | E의 도달 집합 불변 |
| truncated chain | 링크 claim이 잘린 chain 밖 | 반응 없음, `Decision impact: undetermined` |
| 경합 | snapshot 뒤 문안 개정·premise 변경·공식화·실행 등록·링크 변경 | Conflict, 이벤트·본문·receipt 0 |
| 가시성 | viewer가 볼 수 없는 링크 대상/source, 비구성원, 제거된 구성원 | 행·개수·placeholder 없음; 비구성원·제거자 `not found`; 제거자 replay 거부 |
| 응답 유실 | 반응 batch commit 후 응답 유실, live/Reload | 안정 controller가 원 요청 재전송, 원 receipt, 반응 이벤트 중복 없음 |

</intent-contract>

## Code Map

- `crates/domain/src/cause.rs` — `ChangeCauseKind`(마지막 `ClientReviewRecorded`), `ChangeTarget`(마지막 `ClientReview { id }`), canonical impl, `valid_context_change`의 `_ => false`. 새 변형은 끝에 추가.
- `crates/domain/src/topic.rs` — `TopicContextAdvanced`, `AdvanceTopicContext`, `decide_advance_context`. `crates/domain/src/agreement/reconsideration.rs` — `ReconsiderationOpened.causes`, `decide_open_reconsideration`(원인 있고 공식 있고 열린 것 없을 때만 열림). `crates/domain/src/execution.rs` — `decide_request_judgments`, `treated_as_irreversible`. `crates/domain/src/agreement/premise.rs` — `PremiseGraph::{targets, target_claims, claim_hit, chain}`, `PremiseChain.truncated`. `crates/domain/src/agreement.rs` — `DecisionProposed/Revised.premises`, `DecisionOfficialized.wording_version`.
- `crates/application/src/services/reconsideration.rs` — `react(ReconsiderationReactionInput { snapshot, topic_id, topic_version, causes })`, `fold_reconsiderations`. `services/client_relay/context.rs` — `caused_reaction`/`ContextReaction`: topic 전진 + react의 같은 batch 선례. `services/workbench.rs` — 다른 react 호출자, `cause_wire`. `services/premise.rs` — `premise_graph`, `premise_declarations`, `recorded_changes`.
- `crates/application/src/services/context_reason.rs` — `causes_since`, `valid_cause`, `resolve`, `reasons_of`, `client_review_source`(원인 출처 검증 선례). `services/impact.rs` — `collect`/`resolve`(cause kind별 arm). `services/ai_impact.rs` — `impacted_derivatives` target match. `services/attention/items.rs` — `claim_review_items`(`ClaimReviewNeedWire` match), `impact_anchor`, `reconsideration_open`·`execution_judgment_requested`·`understanding_outdated` 항목.
- `crates/wire/src/workbench.rs` — `ClaimWire`, `ClaimReviewNeedWire`, `TopicWorkbenchWire::claim_review_need`, `ChangeTargetWire`. `crates/wire/src/impact.rs` — `ImpactChangeWire`(선택 필드 skip 규칙), `ImpactCauseKindWire`, `ImpactClaimRoleWire`, `ImpactDecisionWire.determined`, `ImpactOfficialWire`. `crates/web/src/impact.rs` — `kind_attr` 문자열 match, 원인 블록 렌더.
- `crates/application/src/services/artifact_generated/impact.rs`(7.2 구현 중) — `derive`, `DraftImpact`, `Found::add`, `lineage_parts`(`_ => false`). `crates/wire/src/artifact.rs` `ArtifactImpactWire`, `crates/web/src/artifacts.rs`.
- 선행 계획 전용: `crates/domain/src/concept/`, `crates/application/src/services/concept.rs`(+ commands/read/digest), `crates/wire/src/concept.rs`, `crates/web/src/concept.rs`, `Route::Concepts`.
- 접점: `crates/adapters/src/{event_wire,ledger_codec,legacy_identity}.rs`, `crates/adapters/tests/event_wire.rs`, `crates/domain/tests/golden/`(`topic_context_advanced_client_review.canonical.hex`, `agreement_reconsideration_opened.canonical.hex` 선례), `crates/domain/src/access.rs`, `crates/application/src/testkit/{commit_memory.rs,conformance/persistence/}`, `crates/server/src/sse/`, `e2e/support.ts`, `e2e/playwright.config.ts`, `README.md`(현재 51 spec files / 133 tests).

## Tasks & Acceptance

**Execution:**

- [ ] `crates/domain/src/cause.rs` — `ChangeCauseKind::ConceptCorrected`(tag `"ConceptCorrected"`)와 `ChangeTarget::ConceptMeaning { concept: u64, meaning: u64 }`(map 필드 이름순, `kind: "ConceptMeaning"`)를 각 enum 끝에 추가하고 canonical arm, `valid_context_change` arm(`ConceptMeaning` + `ConceptCorrected` ⇒ `id.is_none() && version.is_none()`)을 더한다. 7.5 구현이 meaning 내부 UUID를 두면 handle 대신 그것을 쓰고 Change Log에 기록한다. 기존 변형 바이트 불변. 테스트: 전체 kind×target `valid_context_change` 행렬, 새 encode hex·serde 모양, 기존 hex 불변.
- [ ] `crates/domain/tests/golden/` — **새 파일 2개만**: `topic_context_advanced_concept_corrected.canonical.hex`, `agreement_reconsideration_opened_concept_corrected.canonical.hex`. 기존 golden은 재생성하지 않는다(`regen_or_assert`는 새 파일에만).
- [ ] `crates/application/src/services/concept/impact.rs`(계획 전용, 7.5 서비스 구조에 맞춤) — 순수 `reached(snapshot) -> BTreeMap<Uuid /*correction event*/, ReachedTargets>`: concept stream 한 번 순회로 정정마다 위 도달 규칙의 claims(id, 연결 claim version)·wording versions·official versions·statements·한 단계 dependent meanings를 기록한다. `decision_reach(&ReachedTargets, &PremiseGraph, &OfficialState) -> DecisionReach { Reached{..}, Undetermined, None }`. 다른 사안·철회·E 뒤 변경·자기 의미 정정 순서를 단위 테스트한다.
- [ ] `crates/application/src/services/context_change.rs`(계획 전용) — 6.5 `client_relay/context.rs::caused_reaction`을 이 공용 `caused_advance`로 **이동**하고 client_relay 호출부를 바꾼다(clean cutover, 6.5 바이트·이벤트 순서·expected 불변; 기존 6.5 테스트가 회귀 검사). 7.5 정정 명령(`services/concept` commands)이 `DecisionReach::Reached`일 때 cause `ConceptCorrected`로 이를 호출해 이벤트·expected를 정정 batch 뒤에 붙인다. 링크 있는 정정은 decision stream·`premise_declarations`·official stream을 항상 선언. receipt·digest 무변경.
- [ ] `crates/application/src/services/context_reason.rs` — `concept_correction_source(viewer, snapshot, cause)`(계획 전용): kind/target 일치, viewer 현재 구성원, cause.event_id가 이 사안 concept stream의 해당 `(concept, meaning)` `MeaningCorrected`일 때만 Some. `valid_cause`·`resolve` arm; 문장 `Concept {c}, meaning {m} was corrected from v{p} to v{n}; recorded links to it may depend on the earlier meaning.`(숫자만, 본문 미포함). S-07 사유·S-08·attention·5.8 원인 목록이 이 경로를 그대로 쓴다.
- [ ] `crates/application/src/services/{workbench,ai_impact,impact}.rs` — `cause_wire` arm(`"ConceptCorrected"`, `ChangeTargetWire::ConceptMeaning { concept, meaning }`); `impacted_derivatives`에 `ConceptMeaning => false`(개념은 AI 입력 아님); `impact.rs` `collect` arm: `reached`의 viewer 가시 claim을 새 역할 `ImpactClaimRoleWire::LinkedToCorrectedMeaning`으로(review 판정은 기존 규칙), 도달 wording/official이 행 직전 문안/공식과 같으면 `determined = true`; `resolve` arm: kind `ImpactCauseKindWire::ConceptCorrected`, `reason`·`changed_by` = 정정 이유·정정자 handle(7.5 공유 내용), 새 선택 필드 `ImpactChangeWire.concept_correction: Option<ImpactConceptCorrectionWire { concept, meaning, previous_version, version, statements: Vec<(u64,u64)> 형태 DTO, dependent_meanings }>`(skip if none, 기존 행 바이트 유지).
- [ ] `crates/application/src/services/workbench.rs` S-02 읽기와 `crates/wire/src/workbench.rs` — 같은 snapshot의 concept fold로 claim별 미해결 목록 `ClaimWire.meaning_corrections: Vec<ClaimMeaningCorrectionWire { concept, meaning, linked_version, current_version }>`(skip if empty)를 채우고 `ClaimReviewNeedWire::LinkedMeaningCorrected`를 마지막 순위로 추가한다. `crates/web/src/workbench.rs` S-02 claim 표시에 사유 `A concept meaning this claim is linked to was corrected.`와 S-06 링크.
- [ ] `crates/application/src/services/attention/items.rs` — `claim_review_items`의 새 arm: change = 해당 링크 의미의 가장 최근 정정 `(event id, recorded_at)`, 사유 `A concept meaning your claim is linked to was corrected.`; S-09 행이 있을 때만 `impact_link_to`. 기존 항목 종류·카테고리 재사용, 새 항목 종류 없음. `claim_review_items_agree_with_the_s02_claim_review_need_for_own_claims_only` 확장.
- [ ] `crates/application/src/services/artifact_generated/impact.rs` — `derive`에 개념 정정 입력(정정 위치·`ReachedTargets`)을 더해 위 산출물 규칙을 구현하고 결정 도달 E는 S-09 행 anchor와, 재논의가 열렸으면 그 번호/상태와 연결한다. 고정 문장 `Concept {c}, meaning {m} corrected (v{p} → v{n}).` S-10·S-09 `generated_drafts`가 그대로 표시한다.
- [ ] `crates/wire/src/concept.rs`, `crates/application/src/services/concept`(read), `crates/web/src/concept.rs` — S-06 각 의미의 정정 이력 항목에 `Correction impact` 블록: `Recorded links at the earlier meaning`, `Linked claim {n}`(7.6 handle·발췌·S-02 이동), `Decision wording v{w}`, `Official record v{o}`, `Client statement {s} v{v}`, `Dependent meaning {c}.{m}`, `Review needed`/`Reviewed since`, `Generated artifact drafts` 부분 목록(7.2 표지 재사용), `Opened reconsideration {r}` 또는 `Joined open reconsideration {r}`, `Open recorded change (S-09)`, `Decision impact: undetermined`, 링크 없음 문장. 결정 도달 반응은 결과 status로 `Meaning corrected. Linked decision context changed.`를 추가한다. 새 섹션 loading이 전체 텍스트 회귀를 깨지 않게 `settledTopicText` 확장. S-02·attention live 종류에 `Concept` 추가(debounce).
- [ ] `crates/web/src/impact.rs` — `kind_attr` `"concept_corrected"`, 역할 arm, `Concept correction` 블록(`Concept {c}, meaning {m}: v{p} → v{n}`, 정정 이유·정정자, statements·dependent meanings, `Open concept (S-06)` 링크; UUID 없음).
- [ ] 소모 점검(컴파일러 강제): `ChangeCauseKind`/`ChangeTarget` canonical·serde, `context_reason::{valid_cause, resolve}`, `workbench::cause_wire`, `ai_impact::impacted_derivatives`, `impact.rs::{collect, resolve}`, web `impact.rs` match, `ImpactCauseKindWire`/`ImpactClaimRoleWire`/`ChangeTargetWire`/`ClaimReviewNeedWire` match, attention `claim_review_items`, `ImpactChangeWire`·`ClaimWire` struct literal(application·web·wire·server 테스트 helper). 리뷰 점검(컴파일러 비강제): `valid_context_change` `_ => false`, `lineage_parts` `_ => false`, `client_relay/context.rs`의 `matches!(kind, ClientStatementRecorded | ClientReviewRecorded)`(개념 원인을 relay advance로 오인하지 않음), `reconsideration::evolve`·`evolve_official`·execution fold `_ => {}`, attention `PremiseChanged` 필터, `ContextAssembler` `_ => continue`. 새 DomainEvent 타입이 없으므로 `event_wire` type·`ledger_codec`·`legacy_identity` 동작·`workbench_topic_of`·memory `belongs`·PG/Turso `topic_store`·notification decision·`ChangeKind`·SSE는 **코드 무변경**을 확인하고 테스트만 더한다: `event_wire.rs` 새 cause의 `TopicContextAdvanced`/`ReconsiderationOpened` round-trip·payload 키=canonical 키·새 golden, `legacy_identity` 새 테스트 `concept_correction_causes_do_not_acquire_legacy_rewrites`, `access.rs` 알림 표에 반응 batch 행, server SSE live/replay 제거 후 차단.
- [ ] 테스트 — domain(cause 행렬·golden), application 단위(`reached`/`decision_reach` 표 전체, truncated chain, 이전 버전 링크, E 뒤 링크, 관계 한 단계, 다른 사안)·통합(`crates/application/tests/concept_correction.rs` 새: I/O 표 전체, 원자 batch 순서·causation, Conflict 경합 5종, 제거 후 replay, 같은 key 다른 digest, commit fault rollback, 읽기 무쓰기, 각 읽기 snapshot 1+1 counting, viewer별 DTO 비누출·UUID 부재, 6.5 이동 회귀), wire envelope(새 필드 생략 시 기존 키 집합), web 렌더/복구 훅, server 접근(`crates/server/tests/concept_correction_access.rs` 새).
- [ ] `crates/application/src/testkit/conformance/persistence/concept_correction.rs`(새)와 호출부 — 두 principal·공식화·premise·비가역 실행·링크·정정 반응, chain 밖 정정의 무반응, 열린 재논의 합류, 경합 Conflict, rollback, 제거 후 replay, 다른 사안 격리를 memory·PG·Turso 같은 transcript로 검증한다.
- [ ] `e2e/concept-correction.spec.ts`(새), `e2e/playwright.config.ts`(`existing` 등록), `e2e/support.ts`(필요한 helper만 추가, 기존 `form`/`commit`/`ready`/`probe`/`events`/`kinds`/`noLeaks`/`reloadReflected`/`attentionReasons`/`settledTopicText` 재사용), `README.md` — **정확히 3 tests**: (1) 공식 premise claim·공식 기록 링크와 비가역 실행에서 정정 → S-06/S-09 원인·대상·재논의·실행 정지, 기여자 attention, 무관 claim/실행/다른 사안 불변, 링크 재지정 후 해소(probe로 이벤트 종류·개수 단정); (2) chain 밖 claim·statement 링크와 그 claim을 쓴 PRD 초안 → topic version 불변·S-09 행 없음, S-02 재검토 필요, S-10 해당 부분만, 링크 없는 의미의 미확정 문장; (3) 비구성원/제거자 `not found`, Only-me source 링크의 비누출과 양성 fence, DOM/네트워크 UUID 부재, `route.fetch()` 후 abort로 반응 batch 응답 유실 → live/Reload 후 원 요청 복구·반응 이벤트 1벌. 7.6 목표 **55 / 54 / 147** 대비 +1 / +1 / +3 = 전체 **56 spec files / existing 55 / backend stack당 150 tests**. README에 결정 도달 규칙, 파생 vs 기록 구분, 미확정, S-06/S-09/S-02 표시와 수치를 문서화한다.

**Acceptance Criteria:**

- Given 결정 도달 링크가 있는 의미, when 구성원이 정정하면, then 한 원자 commit에 정정·topic 전진·(조건 충족 시) 재논의 열림·실행 판단 요청이 원인 event ID causation으로 남고 그 밖의 합의·결정·claim 상태 변경은 없다.
- Given 결정에 닿지 않는 정정, when 정정하면, then concept stream 외 쓰기가 없고 S-06·S-02·S-10만 파생 영향을 보여 주며 S-09 행을 꾸며내지 않는다.
- Given 같은 ledger, when S-06/S-09/S-02/attention/S-10을 반복 읽으면, then 같은 도달 집합에서 같은 결과를 내고 쓰기가 0이며 각 읽기는 snapshot 1 + 재확인 1 이하다.
- Given 볼 수 없는 대상·source·비구성원·제거자, when 어느 표면·알림·오류를 보면, then 존재·개수·식별자가 드러나지 않는다.
- Given memory·PG·Turso와 기존 ledger, when conformance와 codec 테스트를 돌리면, then 같은 transcript이고 기존 golden·바이트는 그대로이며 새 golden 2개만 추가된다. 6.5 경로 바이트도 그대로다.

## Implementation Notes

## Plan Change Log

## Review Triage Log

## Design Notes

- 반응 조건을 "결정 도달"로 좁힌 이유: `decide_open_reconsideration`은 원인만 있으면 공식 기록에 대해 열리므로, 결정과 무관한 claim 링크 정정까지 topic을 전진시키면 모든 구성원의 이해 확인이 무효화되고 실행이 멈춘다. 6.4 인용 진술 정정(전진 없이 `claim_review_need`만)과 5.4 premise 변경(chain 도달 시 전진)의 기존 두 선례를 그대로 나눈 것이다.
- `PremiseChanged`를 재사용하지 않는다: `premise::recorded_changes`는 review/material 출처만 검증하므로 개념 출처를 넣으면 검증 규칙이 바뀐다. 새 원인 kind 하나가 원인 출처를 정확히 가리키고 기존 원인 경로(S-07/S-08/S-09/attention/5.8 목록)를 그대로 탄다.
- 미해결 주장 목록을 서버에서 `ClaimWire`에 싣는 것은 `private_material_revisions`와 같은 방식이다. wire의 `claim_review_need`는 단일 정의를 유지해 S-02와 attention이 일치한다.

```text
MeaningCorrected(E) ─reached(E)→ {claims, wordings, officials, statements, dependents}
  decision_reach == Reached → TopicContextAdvanced{cause: ConceptCorrected/ConceptMeaning, E}
                               + react(...) → ReconsiderationOpened? + ExecutionJudgmentRequested*
  otherwise                 → nothing beyond the concept stream; reads derive the rest
```

## Verification

구현 후 메인 검증자가 `local://impl-rules.md`의 target 환경·직렬 cargo 규칙으로 한 번 실행한다.

**Commands:**

- `cargo check --workspace --all-targets --features ideapot-adapters/pg,ideapot-adapters/turso` -- expected: exit 0
- `cargo test -p ideapot-domain`, `-p ideapot-wire`, `-p ideapot-application`, `-p ideapot-adapters --test event_wire`, `-p ideapot-adapters --features pg --lib legacy_identity`, `-p ideapot-web --features server`, 서버 접근·SSE 테스트 -- expected: exit 0, 새 golden 2개 통과
- memory·PG·Turso persistence conformance(impl-rules 명령) -- expected: `concept_correction` 포함 통과
- `cargo fmt --all` 후 `cargo fmt --check`, workspace clippy `-D warnings`(pg,turso)와 wasm web clippy -- expected: exit 0, 새 `#[allow(clippy::...)]` 0
- PG·Turso compose e2e: 새 spec 3건과 `concept-meanings`, `concept-relations`, `artifact-impact`, `reconsideration`, `execution-freeze`, `impact-review`, `client-relay-context`, `ai-stale`, `private-revision`, `invariant-impact`, `topic-workbench`, `consensus`, 이후 양 backend 전체 -- expected: 56 files / 150 tests 통과
- `git diff --stat -- crates/domain/tests/golden/` -- expected: 새 파일 2개만

## USER-DECISION DEFAULTS

1. 도달은 정정 직전 활성 링크(연결 version ≤ 이전 version)의 대상과 한 단계 `DependsOn` 의미(표시 전용)만이다. 전이 확장·추론·유사도는 쓰지 않는다. 대안: 관계 전이 확장.
2. 기록된 반응(topic 전진 + `reconsideration::react`의 재논의 열림·5.9 판단 요청/정지)은 "결정 도달"(현재 문안·현재 공식 기록 직접 링크 또는 premise target chain의 claim 링크)일 때만이다. 대안: 6.5처럼 claim 링크 하나만 있어도 전진·재논의.
3. 새 원인 `ChangeCauseKind::ConceptCorrected` + `ChangeTarget::ConceptMeaning { concept, meaning }`을 쓰고 `PremiseChanged`는 재사용하지 않는다. 새 영속 이벤트 타입은 없다.
4. 영향 목록·주장 재검토·산출물 부분은 매 읽기 파생(AD-5)이며 새 영향 사실을 저장하지 않는다.
5. 주장 재검토는 `claim_review_need`의 새 마지막 순위 사유 `LinkedMeaningCorrected`로 표시하고, 링크를 현재 version으로 정정·철회하거나 claim을 검토하면 해소된다.
6. truncated premise chain 때문에 도달을 판정할 수 없으면 반응하지 않고 `Decision impact: undetermined`로 표시한다. 링크 없는 정정은 "영향 없음"이 아니라 미확정 문장이다.
7. 반응 판정에는 모든 구성원 공통 가시 대상만 쓰고 링크 조건·source는 쓰지 않는다. 표시는 viewer별 7.6 필터와 handle 규칙을 따른다.
8. 정정 명령의 digest·receipt는 7.5 그대로이고, 링크가 있는 의미의 정정은 decision·target chain claim·official stream을 항상 선언해 경합을 Conflict로 만든다(반응만으로 topic 전체 guard는 두지 않는다).
9. 새 알림 종류·`ChangeKind`·attention 항목 종류는 없다. 기존 `claim_review_needed`(새 사유), `understanding_outdated`, `reconsideration_open`, `execution_judgment_requested`를 재사용하고 개념·산출물 전용 attention은 7.11로 남긴다.
10. 6.5 `caused_reaction`은 공용 `context_change::caused_advance`로 옮겨 client_relay와 concept가 함께 쓴다(바이트 불변).
11. 7.5/7.6 기간의 과거 정정에는 반응을 소급 기록하지 않고 파생 표시만 한다.
12. 신규 browser spec 3건으로 전체 56 spec files / existing 55 / backend stack당 150 tests를 목표로 한다.
