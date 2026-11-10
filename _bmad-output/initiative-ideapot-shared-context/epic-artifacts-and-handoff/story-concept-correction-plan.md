---
title: '개념 정정에서 주장·결정·산출물 영향 찾기'
type: 'feature'
ticket: '7'
created: '2026-11-08'
status: 'built'
baseline_revision: 'c9849f5eee8436559c6ba1a2ca17f01184942828'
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

- 선행 이름 재확인(계획은 7.2–7.6 이전에 작성됨): 실제 커밋된 코드 기준으로 구현했다. domain `crates/domain/src/concept/`(`ConceptState.{links,relations}`, `LinkRecord.current.{meaning,target}`, `LinkTarget::{Claim,Decision,Official,Statement}`, `MeaningEnd`, `RelationType::DependsOn`), 응용 `services/concept/{commands,links,relations,targets,read}.rs`, `premise::{premise_graph,premise_declarations}`+`PremiseGraph::{targets,claim_hit,chain,official}`, `reconsideration::react`, 6.5 `client_relay/context.rs::caused_reaction`, `context_reason::{causes_since,valid_cause,resolve}`, `impact.rs::{collect,resolve}`, `artifact_generated/{impact,judge,read,revise}.rs`, wire `ClaimWire`/`ClaimReviewNeedWire`/`ImpactChangeWire`/`MeaningVersionWire`. 링크는 내부 `link_id: Uuid`를 갖고 DTO에는 7.6의 viewer snapshot handle만 나간다(이 계획의 새 DTO에도 UUID 없음).
- 도달 판정: `services/concept/impact.rs`의 `ConceptImpact::of(snapshot)`이 ledger를 **한 번** 순회하며 concept 상태와 `PremiseGraph`를 함께 접고, 각 `MeaningCorrected`를 적용하기 **직전**에 `Reach::of(state, graph, concept, meaning, previous_version)`로 판정한다(활성 링크 중 연결 version ≤ p의 대상 claim/wording/official/statement, 활성 `DependsOn` 관계의 한 단계 출발 의미, 결정 도달 `DecisionReach::{Reached,Undetermined,None}`). 계획의 `reached() -> BTreeMap`·`decision_reach(&ReachedTargets,&PremiseGraph,&OfficialState)`는 정정 위치(원장 index)가 필요해 `ConceptImpact{corrections: Vec<CorrectionReach>, by_event, stale}`+`Reach::of`로 바꿨고 현재 공식 기록은 `PremiseGraph::official()`로 읽는다(동치). 정정 명령은 같은 `Reach::of`를 정정 직전 snapshot의 최종 concept 상태로 호출하고, 모든 읽기는 같은 ledger 순회 결과를 쓴다(E 뒤 링크·관계·정정은 E의 도달을 바꾸지 않음, 시험으로 고정).
- 결정 도달: 현재 문안·현재 공식 기록의 문안이 링크된 wording, 현재 공식 version 링크, `claim_hit`인 링크 claim. chain이 잘렸고 링크 claim이 hit되지 않으면 `Undetermined`(반응 없음, S-06 `Decision impact: undetermined`). 반응 요건은 `links_decision_context()`(claim·wording·official 링크가 하나라도 있음)이며, 이때만 `premise_declarations`(decision stream·target chain claim streams)와 official stream을 s1 version으로 선언한다. 통계/관계만 닿은 정정은 선언도 추가하지 않는다(보수적: 판정이 그래프에 의존하지 않으므로 불필요한 Conflict 방지).
- 기록된 사실: 정정 명령은 같은 batch에 `context_change::caused_advance`(6.5 `caused_reaction`의 **이동**: `ContextAdvance`, `Pending` 공용화, 바이트·순서 불변, client_relay 호출부 3곳 교체)로 `TopicContextAdvanced(ConceptCorrected/ConceptMeaning{concept,meaning})`+`react`의 이벤트를 더한다. 반응 이벤트 header `causation_id`=E 이벤트 id, `correlation_id`=command id. E 이벤트 id는 반응 이벤트 id보다 먼저 발급한다. receipt·digest 바이트 불변(독립 oracle `correct_digest`로 conformance에서 단정). 배치 조립은 동기 함수 `assemble`로 분리해 debug 스택 사용을 줄였다.
- 새 원인: `ChangeCauseKind::ConceptCorrected`, `ChangeTarget::ConceptMeaning{concept,meaning}`(map 필드 이름순, `valid_context_change`는 두 번호 > 0이고 material·version 없음). 새 golden은 `topic_context_advanced_concept_corrected`·`agreement_reconsideration_opened_concept_corrected` 2개뿐이고 기존 `.hex`는 건드리지 않았다. 전체 kind×target 행렬·수작업 canonical oracle·serde 모양 시험(`domain/tests/concept_correction.rs`).
- 파생 읽기: S-06 `MeaningVersionWire.correction_impact`(v1에는 없음; `CorrectionImpactWire`: decision/claims(7.6 번호)/wordings/officials/statements/dependents/generated_drafts/reconsideration/change_anchor), S-09 `concept_correction`+역할 `LinkedToCorrectedMeaning`+`determined` 판정, S-02 `ClaimWire.meaning_corrections`+`ClaimReviewNeedWire::LinkedMeaningCorrected`(마지막 순위), attention `claim_review_items` 새 arm(S-09 행이 있을 때만 링크), S-07/S-08/5.8 문장은 `context_reason::concept_correction_source`+`valid_cause`/`resolve`(숫자만). 새 필드는 모두 비어 있으면 생략(S-09 `concept_correction`, S-02 `meaning_corrections`)하거나 v≥2에만 존재(S-06)해 기존 키 집합을 지킨다. 영향 없음 단정은 없다(링크 없음 문장·`not_reached`·`undetermined`). 해소: claim 검토·링크를 현재 version으로 정정·철회, 과거 정정/S-09 행은 유지.
- 산출물: `artifact_generated/impact.rs::derive`에 개념 정정 입력(`ConceptImpact`)을 더했다. 초안 부분 렌더 위치 뒤의 E만, 도달 claim id가 lineage 항목(`names_claim`, 기존 claim 규칙과 공용)에 있으면 그 부분, 링크가 초안의 official version/wording version과 같으면 `Affected part: undetermined`. `lineage_parts`는 `ChangeCause`를 받아 `ConceptMeaning`을 명시 처리한다(`_ => false` 제거, 전 arm 명시). 고정 문장 `Concept {c}, meaning {m} corrected (v{p} → v{n}).`.
- **영속 형식 편차(검토 요청)**: `update_artifact`가 impact의 `PartCauseKind`를 `DraftPartsRegenerated.causes`에 기록하므로 `PartCauseKind::ConceptCorrected{concept,meaning,from_version,to_version}` 변형을 추가했다(새 이벤트 타입은 아님, 번호만). 계획의 "새 golden 2개만"을 지키려고 이 변형의 canonical 바이트는 새 `.hex` 파일 없이 수작업 oracle(domain 시험)과 `event_wire`·legacy identity 왕복 시험으로 고정했다. `InputsChanged`를 재사용하는 안은 S-10 이력 문장이 계획의 고정 문장과 달라져 채택하지 않았다.
- 시험 위치 편차: 계획의 `crates/application/tests/concept_correction.rs`는 Fixture를 공유하려고 `tests/concept/correction.rs`(기존 `tests/concept.rs`의 하위 모듈, 18 tests)로, conformance는 `persistence/concept/correction.rs`(7.5 `concept.rs`의 private `Commands`/seed를 쓰는 하위 모듈)로 만들었다. 추가 단위 시험 `concept/impact/tests.rs`(10), S-10 시험 3(`tests/artifact_generated.rs`), 서버 접근 `tests/concept_correction_access.rs`(1)·SSE(`concept_correction_batch…`)·wire 3·domain 6·event_wire 1(+PartCause 케이스)·legacy identity 1, attention `claim_review_items…` 확장(LinkedMeaningCorrected).
- 디버그 스택: Turso conformance가 2 MiB 기본 스택에서 `concept` 시나리오 중 넘쳐(커밋 경로 프레임 증가), `commit_with`의 배치 조립을 동기 `assemble`로 분리하고 `concept`·`concept_correction` 시나리오를 boxed로 호출하며 S-06의 초안 평가는 초안에 닿을 수 있는 링크가 있을 때만 하도록 했다(결과 동일).
- web: `correction_impact` 블록(`section#meaning-{m}-v{n}-impact`), S-09 `Concept correction` 블록·역할 문장, S-02 사유·`Open concept (S-06)`, S-06/S-02/S-09/attention 라이브 `Concept` 종류(기존 debounce), 정정 결과 문장 `Meaning corrected. Linked decision context changed.`(재조회에서 결정 도달 + 기록된 변경이 확인될 때). 새 웹 명령은 없어서 새 lost-response 복구 코드는 없고, 기존 정정 controller의 복구를 반응 batch에 대해 e2e 3으로 검증한다.
- e2e: `e2e/concept-correction.spec.ts`(정확히 3 tests)를 `existing`에 등록했고 README 수치는 실제 README로 재계산해 56 spec files / 150 tests / existing 55로 바꿨다. 기존 `concept-meanings.spec.ts`는 v2 버전 객체의 키 집합에 `correction_impact`가 늘어 그 단정만 갱신했다. `settledTopicText`는 새 always-rendered 섹션이 없어 확장하지 않았다.
- 검증(이 구현자): PG compose(repo 밖 override)에서 새 spec 3 tests와 `concept-meanings`·`concept-relations`·`client-relay-correction`·`client-relay-context`·`reconsideration`·`topic-workbench`·`impact-review`·`artifact-impact`·`execution-freeze`·`ai-stale`·`private-revision`·`invariant-impact`·`consensus`·`premise-links` 37 tests 통과; memory/PG/Turso persistence conformance, 대상 crate 시험(ideapot-domain/wire/application/server/web)·fmt·clippy(pg,turso)·wasm clippy 통과. 미실행: Turso stack e2e와 전체 e2e(두 stack). 선행 7.5 이전(이 계획 이전)의 정정은 소급 반응을 기록하지 않고 파생 표시만 한다(S-06에 `Decision impact: reached`가 보여도 `change_anchor`·S-09 행이 없을 수 있다).
- 리뷰 반영(7.7 review 1): (1) `ConceptImpact::of`와 정정 명령(`follow_correction`)이 도달하는 링크가 있으면 7.6 `Targets::validate`로 모든 링크 version의 대상 튜플(claim version 범위, official wording/topic version 일치 등)을 검증하고 어긋나면 `Unavailable`(명령은 아무것도 commit하지 않음; 명령·S-06/S-02/S-09 시험). (2) `CorrectionClaimWire`에 링크 version의 `epistemic_state`·`condition`을 싣고 S-06이 `Claim state`/`Condition`으로 표시한다. (3) S-10 WAKE_KINDS에 `Concept` 추가, e2e 2가 열린 S-10 페이지가 reload 없이 갱신됨을 단정한다. (4) 새로고침 실패 시 `without_sources`가 `generated_drafts`를 비우고 평가 불가 notice(`role="status"`)를 보인다. (5) 링크가 하나라도 있는 의미의 정정은 도달 여부와 무관하게 decision·chain claim·official stream을 선언한다(승인된 기본값 8, 통계만 링크된 경우 포함; conformance 기대 갱신, 이전 구현의 "statement-only는 선언 없음" 해석을 철회). (6) S-06 연결 claim의 S-02 이동은 S-02 앵커가 `claim-{uuid}`라 handle로 만들 수 없어 구현하지 않는다(UUID가 S-06에 나가면 안 됨); 대신 S-09·S-02의 S-06 링크는 `#meaning-{m}` deep anchor, 평가 불가 notice에 `role="status"`. (7) `ClaimReviewed` 불일치는 `Unavailable`, concept 이벤트가 없으면 premise graph를 접지 않음, `Corrections::of`는 `cause.valid()`만 쓰고 claim은 handle 순 정렬. (8) S-06 claim 검토 표시는 S-02/attention과 같은 해소 판정(`link_pending`): 검토 뒤 `ReviewedSince`, 열려 있으면 `ReviewNeeded`, 링크를 현재 version으로 정정·철회하면 `NotApplicable`. (9) 새 golden `artifact_draft_parts_regenerated_concept_corrected.canonical.hex`(새 파일만) 추가, wire의 무의미한 자기비교 단정 제거. (10) README·doc comment 정정(과거 정정은 파생 표시만, ATTENTION_KINDS 주석).
- 리뷰 반영 시험(11): wording/official 링크만 있을 때 선언 stream, 도달 불가 draft 평가의 `generated_drafts_unavailable`(생성 stream이 fold되지 않음), 이전 빌드가 기록한 반응 없는 정정(legacy 모양: `reached`·`change_anchor` 없음·S-09 행 없음), claim+official 혼합 도달(이름 붙은 부분+undetermined 한 행), 서버 접근의 링크 없는 claim·도달 없는 정정 키 집합. `undetermined`/`joined` 상태는 응용 통합 시험이 실제 read로 이미 검증한다(서버/e2e 경로는 추가하지 않음).

## Plan Change Log

- 2026-11-09: 선행 이름을 실제 커밋된 7.2–7.6 코드로 재확인해 `reached`/`decision_reach`/`ReachedTargets`를 `ConceptImpact`·`Reach`·`CorrectionReach`로 구체화했다(정정 원장 위치가 필요하고 premise graph를 같은 순회에서 접기 위함). 현재 공식 기록은 `OfficialState` 대신 `PremiseGraph::official()`로 읽는다.
- 2026-11-09: 반응 명령 선언은 claim·wording·official 링크가 있는 정정에만 decision/chain claim/official stream을 더한다(계획의 "링크가 있는 의미"를 이렇게 해석, 통계·관계만 닿은 정정은 선언 없음).
- 2026-11-09: `PartCauseKind::ConceptCorrected` 변형을 추가했다(영속 형식 확장, 새 이벤트 타입 아님). 새 golden 파일은 계획대로 2개만 두고 이 변형은 수작업 oracle 시험으로 고정했다.
- 2026-11-09: 시험 파일 위치를 `tests/concept/correction.rs`(기존 통합 시험의 하위 모듈), `persistence/concept/correction.rs`로 바꿨다. S-06 정정 영향은 별도 read가 아니라 기존 `ConceptsWire`의 `MeaningVersionWire.correction_impact`로 실었다(읽기 1회 규칙). S-09도 `ChangeKind::Concept`로 라이브 재조회한다.
- 2026-11-09: debug 스택 초과를 피하려고 배치 조립을 동기 함수로 분리하고 conformance 시나리오를 boxed로 호출했다. S-06 초안 평가는 초안에 닿을 수 있는 링크가 있을 때만 수행한다.
- 2026-11-09: 리뷰 반영으로 링크가 있는 의미의 정정은 항상 decision·chain claim·official stream을 선언한다(승인 기본값 8 복원). 도달하는 링크의 대상 튜플은 정정 명령과 모든 파생 읽기에서 검증한다. S-06 연결 claim의 S-02 이동은 UUID 앵커 때문에 구현하지 않았다.

## Review Triage Log

- 독립 검토(`bmad-code-review` thorough, 두 청크; 구현자 sonnet-5.5와 다른 gpt-6.1-sol: edge-case-hunter(A,B)·intent-alignment, glm-5.3: blind-hunter(A,B)·verification-gap).
  - 수정: 영구 저장된 대상 tuple 전체 검증(`Targets::validate`)을 정정 명령과 `ConceptImpact::of`에 적용(비정상 tuple은 `Unavailable`, 아무것도 commit하지 않음), 연결 claim의 인식 상태·조건 표시, S-10의 `Concept` live wake와 열린 S-10 e2e, 읽기 실패 뒤 S-06의 초안 영향 행 제거, 승인된 기본안대로 연결이 있으면 결정·전제 사슬 claim·공식 stream 항상 선언, S-02/S-09의 `#meaning-{m}` anchor와 `role="status"`, `ClaimReviewed` 불일치의 `Unavailable`, 개념이 없는 사안의 premise graph 생략, `Corrections::of`의 `cause.valid()` 필터, claim handle 정렬, S-06 claim 검토 표시를 S-02·attention과 같은 해소 규칙으로(relink·retract 포함), `PartCauseKind::ConceptCorrected`를 고정하는 새 golden, 문서 정정, 선언 stream·초안 평가 불가·legacy 형태·혼합 도달·S-02 부정 사례 테스트.
  - 보류(`deferred-work.md`): 이중 선언 정리, `relay_woke` 이름, 원인 문장 접두 중복, attention의 최근 정정 재계산, e2e helper 중복, S-02의 기존 snapshot 두 번, S-06 claim → S-02 이동(UUID anchor 때문에 handle 해석 경로가 필요).
- 게이트: 모두 통과(첫 실행).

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

## Auto Run Result

- status: built. 기준 revision `c9849f5`.
- 게이트: fmt, clippy(workspace, s3, extract), workspace test 2571 passed, local/s3 blob, extraction, pg_ignored, conformance(memory/Turso/PG), xtask verify, wasm build/clippy, license 통과.
- e2e: PG 150 passed, Turso 150 passed. README 기준 56 spec files / 55 `existing` / 150 tests per stack.
- 새 이벤트 종류 없음. 새 persisted 변형 `PartCauseKind::ConceptCorrected`와 `ChangeCauseKind::ConceptCorrected`; 새 golden 3개(`topic_context_advanced_concept_corrected`, `agreement_reconsideration_opened_concept_corrected`, `artifact_draft_parts_regenerated_concept_corrected`), 기존 golden 변경 없음.
- 리뷰: 구현자 sonnet-5.5와 다른 gpt-6.1-sol, glm-5.3의 `bmad-code-review` thorough. 보류 항목은 `deferred-work.md`.
