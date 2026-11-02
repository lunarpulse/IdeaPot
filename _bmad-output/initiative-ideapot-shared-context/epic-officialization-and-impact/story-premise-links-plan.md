---
title: '결정 전제 연결과 전제 변경에서 의존 합의 찾기'
type: 'feature'
ticket: '4'
created: '2026-11-01'
status: 'built'
baseline_revision: 'd7df3b31bcb00d314ea47aef244d42294815d10c'
route: 'full'
route_source: 'auto'
risk: 'high'
review: 'quick'
review_source: 'pinned'
lenses_ran: []
review_loop_iteration: 0
followup_review_recommended: false
context:
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-officialization-and-impact/epic-officialization-and-impact.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-officialization-and-impact/tickets.toml'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-officialization-and-impact/story-officialization-tracer-plan.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-officialization-and-impact/story-execution-records-plan.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/architecture-ideapot-shared-context/architecture-ideapot-shared-context.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/spec-ideapot-shared-context/spec-ideapot-shared-context.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-inputs-and-change/story-untitled-8-plan.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-inputs-and-change/story-objection-plan.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-inputs-and-change/story-s07-reason-plan.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-facilitation-depth/story-attention-list-plan.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/deferred-work.md'
warnings: ['oversized']
deferred: []
---

<intent-contract>

## Intent

**Problem:** CAP-7 성공 조건 "전제가 바뀌면 의존하는 합의를 찾을 수 있다"는 에픽 5 소유 잔여다(spec 범위 note, 회고 액션 13). 지금 결정 문구(`DecisionProposed`/`DecisionRevised`, 1.10)는 무엇에 의존하는지 기록하지 않아서, 결정이 기대는 조건부 가정의 상태·조건이 일반 검토(`ReviewClaim`)로 바뀌어도 사안 맥락이 전진하지 않고 표명·정렬·공식 내용(5.1)이 계속 현재처럼 보인다. 이의 정정(3.11)과 Topic members 자료 변경(3.8)은 맥락을 전진시키지만 "그것이 이 결정의 전제였다"는 원인이 없어서 S-08·공식 뷰·attention이 결정과의 관계를 말하지 못하고, 5.7(S-09)·5.8(재논의 자동 열림)·5.10이 쓸 원인 종류도 없다.

**Approach:** 사람(관련 구성원)이 결정 문구 버전을 제안·개정할 때 그 문구가 의존하는 사안 주장(전제)을 고르면 그 id 목록이 `DecisionProposed`/`DecisionRevised`의 기본값 있는 선택 필드 `premises`로 기록된다(없으면 canonical·저장 JSON에서 생략되어 기존 golden·ledger 바이트 그대로). agreement 모듈의 순수 함수 `agreement::premise`가 snapshot에서 현재 문구와 현재 공식 기록 문구의 **전제 사슬**(전제 주장 + `DependsOn` closure, 깊이·크기 cap)과 그 주장들이 인용한 자료를 결정적으로 계산한다. 사슬 안 주장의 검토가 상태·조건을 바꾸거나, 사슬 안 주장이 이의로 정정되거나(3.11), 사슬이 인용한 Topic members 자료가 개정·철회·접근 상실되면(3.8), 그 명령과 **같은 batch**에서 새 원인 `ChangeCause { kind: PremiseChanged, target: ChangeTarget::Decision { id: decision_stream_id(topic) }, event_id: 원천 이벤트 }`로 `TopicContextAdvanced`가 기록되어 사안 맥락이 전진한다(표명·정렬이 현재가 아니게 되는 것은 기존 규칙). 연결되지 않은 주장의 검토는 지금처럼 맥락을 전진시키지 않는다. S-08은 전제 목록과 `Premise changed — review needed`·원인 사슬을, S-02 공식 뷰(5.1)는 현재 공식 기록의 전제와 그 뒤 전제 변경을, attention(4.7)은 새 D6 항목을 보는 사람 권한 안에서 보이며, 새 snapshot 읽기는 없다.

## Boundaries & Constraints

**Always:**

- 사용자 결정(2026-11-01, 그대로 구현): **사람이** 결정 문구에 전제 주장을 연결하고, 전제 사슬과 그 인용 자료의 변경은 `PremiseChanged` 원인으로 사안 맥락을 전진시킨다. AI 추론 의존은 쓰지 않는다(AD-5; deferred-work "AI가 추론한 결정→전제 의존"에 이미 기록). 사안당 결정 하나(`decision_stream_id`). 5.1·5.3의 이름(`DecisionOfficialized`, `official_stream_id`, `OfficialContentService`, `OfficialState`, `execution` 모듈·실행 stream)은 계약이며 바꾸지 않는다.
- 저장(AD-2·AD-3·AD-4·AD-6·AD-7) — 새 이벤트 유형·stream·migration·projection 열·port 메서드 없음:
  - `DecisionProposed`·`DecisionRevised`에 `#[serde(default, skip_serializing_if = "Option::is_none")] pub premises: Option<Vec<Uuid>>`. 의미: `None` = 연결한 전제 없음(옛 이벤트 포함), `Some(v)` = 1..=8개, 중복 없음, 그 사안 주장의 **기록 순서**로 정규화(요청 순서와 무관하게 같은 집합 = 같은 바이트). canonical은 기존 관례대로 이름순 map에 `enc.field("premises", &self.premises)`(None이면 `is_absent`로 키 생략). 키 순서: `DecisionProposed` = `conditions, decision_id, premises, proposed_by, schema_version, topic_id, topic_version, uncertainty, wording`; `DecisionRevised` = `conditions, decision_id, premises, reason, revised_by, schema_version, topic_id, topic_version, uncertainty, wording, wording_version`.
  - 개정은 **전체 집합**이다: `ReviseDecision`의 premises가 새 문구 버전의 전제이며 이전 버전에서 상속하지 않는다(폼이 현재 전제를 미리 체크한다). 전제만 바꾸는 개정도 새 문구 버전이다(관련 구성원 재표명 필요; Q7 결정과 같은 결).
  - `crate::cause`: `ChangeCauseKind::PremiseChanged`(canonical tag `"PremiseChanged"`), `ChangeTarget::Decision { id: Uuid }`(canonical map `id`, `kind: "Decision"`). serde는 기존 externally tagged 그대로(`"PremiseChanged"`, `{"Decision":{"id":…}}`). `valid_context_change`에 arm `ChangeTarget::Decision { .. } if kind == PremiseChanged => id.is_none() && version.is_none()`; 다른 조합(`PremiseChanged`+Material/Claim/Invariant, Decision+다른 kind)은 기존 `_ => false`.
  - `PremiseChanged`를 담는 `TopicContextAdvanced`·`AlignmentInvalidated`는 언제나 `material_id: None`, `material_version: None`이다. 사슬·경로·전제 id는 이벤트에 저장하지 않고 원천 이벤트 id와 ledger에서 결정적으로 다시 계산한다(아래 읽기). `cause.target.id` = `decision_stream_id(topic_id)`, `cause.event_id` = 원천 이벤트(`ClaimReviewed` 또는 `MaterialRevised`/`MaterialWithdrawn`/`MaterialAccessLost`)의 header event id. header `causation_id` = 원천 이벤트 id(기존 반응 관례, AD-7).
- 전제 사슬(domain 순수, 새 `crates/domain/src/agreement/premise.rs` = `agreement::premise` 하위 모듈; agreement 모듈 소유):
  - 상수 `MAX_PREMISES = 8`, `MAX_CHAIN_DEPTH = 8`, `MAX_CHAIN_CLAIMS = 64`.
  - `PremiseGraph`(snapshot 이벤트를 ledger 순으로 `evolve`): 사안 주장(기록 순서, 현재 상태·조건 ref·현재 인용 `Vec<MaterialCitation>`), `DependsOn` 관계(`ClaimRelated.claim_id` → `related_claim_id`, ledger 순; `Disputes`는 사슬 아님), 문구 버전별 전제(`premises`), 현재 문구 버전, 현재 공식 기록(5.1 `DecisionOfficialized`의 `official_version`·`wording_version`·`topic_version`).
  - `chain(premises) -> PremiseChain { claims: Vec<ChainClaim { claim_id, depth, parent: Option<Uuid> }>, materials: BTreeSet<Uuid>, truncated: bool }`: 전제(깊이 0, 저장 순서)에서 BFS, 간선은 ledger 순, 방문 집합으로 순환 차단, 깊이 > 8 또는 주장 수 > 64면 더 넣지 않고 `truncated = true`(결정적 절단). `materials` = 사슬 주장들의 현재 인용 자료 id 합집합.
  - `targets()` = 현재 문구 버전의 전제와 현재 공식 기록 문구 버전의 전제(같은 버전이면 하나). 과거·비공식 문구는 대상이 아니다.
  - `claim_hit(claim_id)`·`material_hit(material_id) -> Option<PremiseHit { wording_versions: Vec<u64> /*오름차순*/, premise: Uuid, path: Vec<Uuid> /*전제 → … → 바뀐(또는 인용한) 주장*/, material: Option<Uuid> }>`: 대상 사슬 중 하나라도 닿으면 Some. 여러 전제가 닿으면 저장 순서상 첫 전제의 최단 경로(BFS 첫 발견)를 쓴다.
  - `normalize_premises(requested: &[Uuid], topic_claims_in_order: &[Uuid]) -> Result<Option<Vec<Uuid>>, AgreementError>` 순서: ① 중복 → 새 `DuplicatePremise` ② 사안 주장 아님(없는 id·다른 사안 주장 모두) → 새 `InvalidPremise` ③ 8 초과 → 새 `TooManyPremises` ④ 빈 목록 → `None`, 그 밖 기록 순서로 정렬한 `Some`.
- 결정(domain `agreement.rs`): `ProposeDecision`·`ReviseDecision`에 `premises: Vec<Uuid>`; `DecisionVersion`에 `premises: Vec<Uuid>`(`evolve`가 채움, None = 빈 목록). `decide_propose_decision(topic, state, topic_claims: &[Uuid], command)`·`decide_revise_decision(topic, state, topic_claims, command)`는 기존 판정(`require_related`·`require_decision`·`require_content`·개정 이유) 뒤 ⑤ `normalize_premises`. Display: `InvalidPremise` → `Choose premises from this topic's claims.`, `TooManyPremises` → `Link at most 8 premises to a decision wording.`, `DuplicatePremise` → `Link each premise only once.` 기존 변형·문구·`consensus`·`decide_officialize_decision`·`decide_record_decision_statement` 불변.
- 전제 연결 명령(application `services/agreement.rs`, 기존 `submit_agreement` → `handle_agreement` 경로; 5.2가 만든 묶음 struct 형태를 그대로 쓰고 `#[allow(clippy::...)]`를 새로 붙이지 않는다):
  - wire `AgreementActionWire::ProposeDecision`·`ReviseDecision`에 `#[serde(default, skip_serializing_if = "Vec::is_empty")] premises: Vec<Uuid>`. 전제 없는 요청의 JSON 바이트 = 기존 바이트 → 기존 멱등 digest(SHA-256(serde_json(request))) 불변.
  - premises가 비어 있지 않고 `principal.actor.kind != ActorKind::Human`이면 어떤 읽기·guard보다 먼저 `Invalid("Only a person can link premises to a decision.")`.
  - topic claims = s1 snapshot의 `ClaimRecorded` 기록 순서(`PremiseGraph::topic_claims`); 새 오류는 기존 `agreement_error` → `domain_error` 경로로 Display 그대로 `Invalid`. batch·guard·expected(topic + decision stream, `TopicSnapshotGuard` All)는 1.10 그대로 — 주장은 지워지지 않고 guard가 s1 이후 사안 귀속 commit을 모두 막으므로 주장 stream을 따로 선언하지 않는다.
- 전제 변경 반응(application `services/workbench.rs`의 workbench 명령 경로, 같은 batch; 새 `services/premise.rs`의 순수 helper를 요청 struct 하나로 호출):
  - 트리거 가능 명령 5종: `ReviewClaim`, `ResolveObjection`(Accepted = 3.11 정정), `ReviseMaterial`·`WithdrawMaterial`·`ReportMaterialAccessLost`(자료 audience가 `TopicMembers`일 때만).
  - 원천 판정(s1의 `PremiseGraph` 기준): (a) 검토 — 검토한 주장이 대상 사슬에 있고 `이전 상태 != 새 상태` 또는 유효 조건 텍스트가 다름(4.7 D4와 같은 정의: 조건 없는 검토는 이전 조건 유지; 사슬 주장일 때만 `ContentStorePort::get`으로 이전 조건 본문 1회 읽고 요청 문자열과 비교) (b) 정정 — 사슬 주장의 Accepted 정정은 언제나 (c) 자료 — 사슬 `materials`에 있는 Topic members 자료의 개정·철회·접근 상실. 근거(인용)만 바뀐 검토, `RelateClaim`(새 `DependsOn` 포함), `RecordClaim`, 이의 제기·유지·Unresolved·Rejected, Only-me(`Registrant`, 공유 여부 무관) 자료의 어떤 변경도 트리거가 아니다.
  - 반응: 기존 `reaction`(3.8 자료 원인·3.11 `ClaimCorrected`)이 **없으면** 전제 원인을 reaction으로 삼아 기존 경로를 그대로 쓴다(`TopicContextAdvanced` 1개 + s1 사안 버전의 현재 정렬마다 `AlignmentInvalidated`(cause = PremiseChanged, material None) + 그 정렬 stream expected). 기존 reaction이 **있으면** 기존 이벤트를 바꾸지 않고 그 뒤에 `PremiseChanged` `TopicContextAdvanced` 하나만 더한다(같은 batch에서 사안 버전 +2, 정렬은 이미 직접 원인으로 무효화). 원천 이벤트는 batch index 0(`source_event_id`)이고 반응 이벤트들의 `causation_id`는 그 id.
  - 선언(AD-2 "판단에 읽은 stream", 트리거 여부와 무관하게 5종 모두): decision stream = s1 버전(결정 없으면 0), 대상 사슬의 모든 주장 stream = s1 `fold.versions`. 기존 선언(사안 stream·대상 주장·인용 자료·이의·숨은 인용)과 `topic_guard`(`ReviewClaim`·Topic members `ReviseMaterial` = None, 이의 명령·철회·접근 상실 = 기존 `All`)는 그대로다. 사안 전체 guard를 새로 더하지 않는다.
  - 결과 receipt·target_id·cursor(마지막 cursor) 규칙은 기존 그대로.
- 읽기(application `services/premise.rs`, AD-8 보는 사람 판정, 추가 snapshot 0):
  - `recorded_changes(snapshot) -> Vec<RecordedPremiseChange { cause, topic_version, hit, previous_state, state, corrected: bool, source: PremiseSourceKind }>`: 사안 stream의 `PremiseChanged` 원인(같은 원인의 `AlignmentInvalidated`는 중복 제거)을 모으고 **한 번의 ledger pass**로 각 원천 이벤트 직전의 `PremiseGraph`에서 hit를 다시 계산해 검증한다(원천이 사안 안 `ClaimReviewed` 또는 Topic members 자료 이벤트, target id = 이 사안 `decision_stream_id`, hit 존재, 검토면 상태 변경·정정·조건 제공 중 하나). 실패하면 그 원인은 전제 표시에서 빠지고 맥락 사유는 기존 `GENERIC_REASON`. `corrected` = 그 review id를 `review_event_id`로 가진 Accepted `ObjectionResolved` 존재.
  - `change_text(viewer, snapshot, content, change) -> Result<Option<String>, WorkbenchError>`(보는 사람이 현재 구성원이 아니면 None). 주장은 모든 구성원에게 보이는 기록이라 발췌(`context_reason::excerpt`, 160자)를 쓰고, 자료 제목은 `AccessService::material_visible`일 때만 쓴다. 정확한 문장(P = 전제 발췌, C = 바뀐 주장 발췌, t = 그 `TopicContextAdvanced`의 사안 버전, 상태는 `state_label`):
    - 전제 자신, 상태 변경: `Premise changed — review needed: decision premise “{P}” changed from {prev} to {state} at Topic v{t}.`
    - 전제 자신, 상태 같음·정정: `Premise changed — review needed: decision premise “{P}” was corrected after an objection at Topic v{t}.` / 상태 같음·조건: `Premise changed — review needed: the condition of decision premise “{P}” changed at Topic v{t}.`
    - 사슬 주장(C ≠ P): 위 세 문장의 `decision premise “{P}”` 자리에 `“{C}”, on which decision premise “{P}” depends,`(예: `Premise changed — review needed: “{C}”, on which decision premise “{P}” depends, changed from {prev} to {state} at Topic v{t}.`).
    - 정정이고 상태도 바뀌면 상태 문장 끝에 ` It was corrected after an objection.`
    - 자료(보임): `Premise changed — review needed: “{title}” {action} at Topic v{t}; it is cited by decision premise “{P}”.` 또는 `…; it is cited by “{C}”, on which decision premise “{P}” depends.` (`{action}` = `changed from v{a} to v{b}` / `was withdrawn` / `has an unavailable original location`, 3.14 문구와 같음).
    - 자료(안 보임): `Premise changed — review needed: a source cited in the chain of decision premise “{P}” changed at Topic v{t}.`
  - `context_reason`: `valid_cause`·`resolve`에 `PremiseChanged` 분기(material None·None ∧ 위 검증, 문장 = `change_text`). `causes_since`의 중복 제거 키를 `event_id`에서 `(event_id, kind)`로 바꿔 같은 원천의 직접 원인과 전제 원인이 둘 다 사유로 남게 한다(같은 kind의 사안·정렬 carrier 병합 규칙은 그대로). 그래서 S-08 "Not current" 사유, S-07 무효화 사유(3.14), attention `understanding_outdated`의 원인 수가 별도 코드 없이 전제 변경을 포함한다.
- S-08 읽기(`TopicAgreementService`, 같은 s1):
  - `DecisionWordingWire`에 `#[serde(default, skip_serializing_if = "Vec::is_empty")] premises: Vec<DecisionPremiseWire>`, `#[serde(default, skip_serializing_if = "Option::is_none")] premise_review: Option<PremiseReviewWire>`, `#[serde(default, skip_serializing_if = "std::ops::Not::not")] premise_chain_truncated: bool`; `EarlierDecisionWordingWire`에 같은 `premises`(skip-empty). 전제가 없는 결정의 S-08 JSON 키·바이트는 기존 그대로.
  - `DecisionPremiseWire { claim_id: Uuid, claim: String /*발췌*/, state: String, condition: Option<String> }`(현재 상태·조건). `PremiseReviewWire { review_needed: bool, changes: Vec<PremiseChangeWire> /*사안 순*/ }`, `PremiseChangeWire { topic_version: u64, premise_claim_id: Uuid, text: String /*change_text*/, path: Vec<String> /*전제→바뀐·인용 주장 발췌, 자료 안 보임이면 [P]만*/ }`.
  - 현재 문구 W의 `changes` = 검증된 전제 변경 중 `hit.wording_versions ∋ W`. `review_needed` = changes가 있고, 현재 관련 구성원 중 W에 대한 최신 표명의 `topic_version`이 마지막 변경의 t 이상이 아닌 사람이 있음.
  - `TopicAgreementWire`에 `#[serde(default, skip_serializing_if = "Vec::is_empty")] premise_candidates: Vec<PremiseCandidateWire { claim_id, claim: String, state: String }>`(사안 주장 기록 순서): **S-08 서버 함수의 읽기에서 보는 사람이 관련 구성원일 때만** 채운다. 새 메서드 `read_reflected_with_premise_candidates(viewer, topic)`가 같은 내부 읽기를 후보 포함으로 부르고, 기존 `read_reflected`(attention·테스트)는 후보를 싣지 않는다(attention 본문 읽기 증가 0).
- 공식 뷰(5.1 `services/official.rs`, 같은 s1): `OfficialRecord`(epic 7 소비 타입)에 `premises: Vec<Uuid>`와 현재 기록에만 `premise_changes: Vec<RecordedPremiseChange>`(그 기록의 `wording_version`을 hit가 담고 t > 기록의 `topic_version`). wire `OfficialRecordWire`에 `premises: Vec<DecisionPremiseWire>`(skip-empty), `premise_changes: Vec<PremiseChangeWire>`(skip-empty, 현재 기록만 채움).
- attention(4.7, `attention/items.rs` 새 D6 `decision_premise_item`, 추가 읽기 0 — 이미 읽은 `TopicAgreementWire`만 씀): 현재 문구에 `premise_review.review_needed`가 참이고, 보는 사람이 (관련 구성원 ∧ W에 대한 자기 최신 표명 t ≥ 마지막 변경 t)가 아니면 항목 1개. kind `decision_premise_changed`, `AttentionCategory::DissentAndPremises`, subject `decision_stream_id(topic)`, revision = 마지막 변경의 cause event id, since = 그 이벤트 시각. 문구: reason `A premise of the decision changed — review needed.`, impact `Decision wording v{w} depends on “{P}”. Statements recorded before Topic v{t} do not count.`, action 관련 구성원 `Review the premise change and state your position again.` / 그 밖 `Review the premise change.`; `premise` = `AttentionPremiseWire { state: 전제 현재 상태, previous_state: 전제 자신이 바뀐 경우의 이전 상태(아니면 None), condition }`; links `Open decision and consensus`(`decision`), `Open the premise`(`claim-{P}`). D4(주장 결론의 전제)·D5(조건 변경)·C4(표명 현재 아님)는 그대로다. 공식 기록만 영향받은 경우(현재 문구가 대상이 아님)의 attention은 5.8(재논의)에 둔다.
- 알림(AD-15): 새 `ChangeKind`·알림 분기 없음. `PremiseChanged` 전진은 기존 `TopicContextAdvanced` → 현재 구성원 `topic`, 전제 있는 제안·개정은 기존 `agreement`. 재전송·실시간 재판정은 기존 경로. S-08·공식 뷰·attention의 live 종류 목록도 그대로(전제 변경은 언제나 사안 전진 = `Topic`).
- UI 위치·DOM 규칙: 목록은 `ul/ol/li`, `article` 금지(기존 S-08 `article`은 그대로 둔다). 새 `role="status"`·`role="alert"`는 사용자 동작의 결과·실패에서만. 기존 S-08·공식 뷰·attention 문구·aria 불변. 전제가 없으면 공식 뷰·이전 문구 버전에 새 줄을 렌더하지 않는다.
- 정확한 화면 문구(e2e가 그대로 쓴다):
  - S-08 현재 문구(`WordingContext` 뒤, 작성자 줄 앞): h4 `Premises`; 없음 `p` `No premises linked.`; 있음 `ul#decision-premises` li `data-premise-state="{state}"` 텍스트 `{state}: “{claim}”` + 조건이 있으면 ` Condition: {condition}` + `a href="#claim-{claim_id}"` `Open premise`. `premise_chain_truncated`면 `p#decision-premise-truncated` `Dependencies more than 8 steps away or beyond 64 claims are not followed for this wording.`
  - `premise_review`가 있으면: `review_needed` → `p#decision-premise-status` `Premise changed — review needed. A premise of decision wording v{w} changed at Topic v{t}.`, 아니면 `p#decision-premise-status` `Premise changed at Topic v{t}. Every related member stated on decision wording v{w} again since.`; 이어서 `ol#decision-premise-changes` li `{text}` + path가 2개 이상이면 `p` `Chain: “{a}” → “{b}” → …`(t = 마지막 변경).
  - S-08 이전 문구 버전(기존 `article` 안): 전제가 있을 때만 `p` `Premises: “{a}”; “{b}”`.
  - S-08 제안·개정 폼(기존 `details` 안, `Known uncertainty (optional)` 뒤): `fieldset` legend `Premises (optional)`, `p#premise-help` `Link the claims this wording depends on. If a linked claim, a claim it depends on, or a source they cite changes, the decision is marked for review.`; 후보마다 `label` 안 `input type=checkbox` 접근 이름 `{state}: “{claim}”`(개정은 현재 전제 미리 체크); 후보 없음 `p` `No claims to link yet.`; 9개 이상 체크 → 서버 호출 없이 기존 폼 오류 영역에 `Link at most 8 premises to a decision wording.`; 요청 `premises` = 체크한 claim id(후보 순서). 기존 재시도 규칙(같은 action이면 같은 command id)에 premises가 포함된다.
  - 공식 뷰 현재 기록(5.1 `Uncertainty` 뒤, 전제가 있을 때만): h4 `Premises` + `ul#official-premises` li `{state}: “{claim}”`; `premise_changes`가 있으면 `p#official-premise-status` `Premise changed — review needed. A premise of this official content changed after it was officialized at Topic v{t0}.`(t0 = 기록의 사안 버전) + `ol#official-premise-changes` li `{text}`. 과거 기록: 전제가 있을 때만 `Premises: “{a}”; “{b}”`. 5.1 사실 줄(`official-topic-fact`·`official-wording-fact`)은 그대로.
- 세 backend(memory·PG·Turso)는 전제 필드 decode·반응 batch·선언·conflict에서 같은 결과를 내며 공용 conformance로 고정한다. README S-08·공식 뷰 문단과 e2e 목록·수를 갱신한다.

**Never:**

- AI·모델·`ContextAssembler`가 전제를 연결·추론하거나, 파생물이 맥락 전진·정렬 무효화를 만들게 하지 않는다(AD-5). non-Human 주체의 전제 연결을 허용하지 않는다.
- 새 이벤트 유형·stream·migration·projection 열·port 메서드·`ChangeKind`·CLI 명령·서버 함수를 만들지 않는다. decision stream·공식 stream·표명 stream에 전제 변경 사실을 쓰지 않는다(전제 변경은 topic 모듈의 `TopicContextAdvanced`와 정렬 모듈의 `AlignmentInvalidated`로만 기록).
- 기존 직접 원인(`MaterialRevised`·`MaterialWithdrawn`·`MaterialAccessLost`·`ClaimCorrected`·`InvariantRevised`) 이벤트를 `PremiseChanged`로 바꾸거나 없애지 않는다(3.10 AI stale·3.13·3.14·S-08 자료 목록 회귀 금지). `PremiseChanged` carrier에 `material_id`/`material_version`을 넣지 않는다.
- 연결되지 않은 주장의 검토, 근거만 바뀐 검토, 관계 추가, Only-me 자료의 개정·철회·접근 상실로 사안 맥락을 전진시키지 않는다. 사안 전체 guard를 새로 더하지 않는다.
- 전제 DTO·DOM·접근성 이름·오류 문구·SSE에 구성원·계정·표명·이벤트·content·결정 UUID를 담지 않는다(claim id만, 아래 결정 12). 보는 사람이 볼 수 없는 자료의 제목·존재를 전제 문구로 드러내지 않는다. 비구성원 응답을 없는 사안과 구별 가능하게 만들지 않는다.
- 기존 golden hex·이벤트 바이트·멱등 digest·`consensus`·공식화 규칙·5.3 실행 규칙·S-08/공식 뷰/attention 기존 문구를 바꾸지 않는다. `#[allow(clippy::...)]`를 새로 붙이지 않는다.
- 이 엔트리 밖: S-09 영향 화면(5.7), 재논의 자동 열림·과거/새 합의 상태(5.8), 실행 정지(5.9), 참여 범위 이의(5.10), 미리보기 다듬기(5.5), AI 명료화(5.6), 전제 변경 뒤 재검토 흐름 자체(5.8의 재논의·재공식화), 사안 안 여러 결정, 결정별 무효화 정밀도(deferred), 주장 카드(S-02)의 "결정 전제" 표시.

## I/O & Edge-Case Matrix

| Scenario | Input / State | Expected Output / Behavior | Error Handling |
|----------|--------------|---------------------------|----------------|
| 전제 연결 제안 | 관련 구성원이 주장 P·Q(역순) 체크 후 제안 | `DecisionProposed.premises = Some([P,Q])`(기록 순서), 모든 구성원 `agreement` 알림, S-08 `Premises` 목록 | 없음 |
| 전제 없음 | premises 없이 제안·개정 | 이벤트에 `premises` 키 없음, 요청 JSON·digest 기존과 같음, `No premises linked.` | 없음 |
| 개정 | v1 전제 [P] → 개정에서 [U] | v2 전제 [U], v1은 이전 버전에 `Premises: “P”`, 재표명 필요 | 없음 |
| 검증 | 없는 id·다른 사안 주장 / 중복 / 9개 | commit 없음 | Invalid(각 Display 문구; 없는 id와 다른 사안 id는 같은 문구) |
| AI 주체 | non-Human이 premises 포함 요청 | 읽기·쓰기 0 | Invalid("Only a person can link premises to a decision.") |
| 비연결 검토 | 사슬 밖 주장 U의 상태 변경 | `ClaimReviewed`만, 사안 버전 그대로, 표명·정렬 현재 유지 | 없음 |
| 전제 검토 | 전제 P 상태 변경(일반 검토) | 같은 batch `TopicContextAdvanced(PremiseChanged, Decision, review id)` + 현재 정렬 무효화, 사안 +1, S-08·공식 뷰·D6 | 없음 |
| 사슬 검토 | P DependsOn Q, Q 상태 변경 | 위와 같음, 문장 `“Q”, on which decision premise “P” depends, …`, `Chain: “P” → “Q”` | 없음 |
| 조건만 | 사슬 주장의 조건 텍스트 변경(상태 같음) | PremiseChanged 전진, condition 문장 | 없음 |
| 같은 조건·결과만 | 상태·조건 텍스트 같고 결과만 다른 검토 / 근거만 바뀐 검토 | 전진 없음 | 없음 |
| 이의 정정 | 사슬 주장 Accepted 정정 | 기존 `ClaimCorrected` 전진·무효화 그대로 + `PremiseChanged` 전진 1개(사안 +2) | 없음 |
| 자료 변경 | 사슬 인용 Topic members 자료 개정/철회/접근 상실 | 기존 자료 원인 전진 + `PremiseChanged` 전진(사안 +2), S-08 사유 두 줄 | 없음 |
| Only-me 자료 | 사슬 주장이 인용한 Only-me 자료를 등록자가 개정·철회 | 사안 버전 그대로, 누구에게도 전제 문구 없음(3.8·3.9 그대로) | 없음 |
| 무관 자료 | 사슬이 인용하지 않은 Topic members 자료 개정 | 기존 자료 전진 1개만 | 없음 |
| 공식 기록 | 공식 v1(문구 v1 전제 P) 뒤 Q 변경 | 공식 뷰 `Premise changed — review needed. …officialized at Topic v{t0}.`, 공식 기록 내용 그대로 | 없음 |
| 공식만 대상 | 공식 v1 = 문구 v1[P], 현재 문구 v2[U], P 변경 | 전진 1개, 공식 뷰에만 전제 변경, S-08 현재 문구에는 없음, D6 없음 | 없음 |
| 재표명 | 변경 뒤 관련 구성원 전원 재표명 | `Premise changed at Topic v{t}. Every related member stated …`, D6 사라짐 | 없음 |
| 사슬 cap | 깊이 9 또는 65번째 주장 | 사슬에서 빠짐(변경해도 전진 없음), `#decision-premise-truncated` | 없음 |
| 순환 | P→Q→P | 각 주장 한 번, 종료 | 없음 |
| 경합: 관계 | s1 뒤 사슬 주장에 새 `DependsOn` commit, 그 뒤 검토 commit | 검토 commit 없음(사슬 주장 stream expected) | Conflict(재시도가 새 사슬로 판정) |
| 경합: 문구 | s1 뒤 전제를 바꾼 개정 commit | 검토 commit 없음(decision stream expected) | Conflict |
| 경합: 결정 없음 | 결정 없는 사안의 검토 s1 뒤 전제 있는 제안 commit | 검토 commit 없음(decision stream expected 0) | Conflict |
| 위조 원인 | 원천이 사슬 밖·다른 사안·target id 불일치인 PremiseChanged 이벤트(테스트 주입) | 전제 표시에서 빠지고 맥락 사유는 generic | 없음 |
| 숨은 자료 사유 | 보는 사람이 볼 수 없는 자료가 원천인 원인(테스트 주입) | `a source cited in the chain …` 문장, 제목·id 없음 | 없음 |
| 비구성원 | 비구성원·없는 사안(읽기·명령) | 같은 응답, 쓰기 0 | NotFound("not found") |
| 옛 데이터 | 기존 ledger·golden | 그대로 decode(`premises` None), 전진·표시 변화 없음 | 없음 |

</intent-contract>

## Code Map

- `crates/domain/src/cause.rs` -- `ChangeCauseKind::PremiseChanged`, `ChangeTarget::Decision { id }`, canonical 두 arm, `valid_context_change` arm
- `crates/domain/src/agreement.rs` -- `pub mod premise;`, `premises` 필드(명령 2·이벤트 2·`DecisionVersion`), canonical `premises`, `evolve`, `decide_propose_decision`/`decide_revise_decision`의 `topic_claims` 인자와 ⑤ 단계, `AgreementError::{InvalidPremise, TooManyPremises, DuplicatePremise}`와 Display
- `crates/domain/src/agreement/premise.rs`(새) -- 상수, `PremiseGraph`·`evolve`·`topic_claims`·`chain`·`targets`·`claim_hit`·`material_hit`, `PremiseChain`·`ChainClaim`·`PremiseHit`, `normalize_premises`
- exhaustive·literal 수정 -- `crates/domain/src/access.rs` 테스트 literal(`DecisionRevised` 등 `premises: None`), `crates/domain/tests/{officialization.rs, agreement_golden.rs}` literal, 결정 호출 테스트의 `topic_claims` 인자
- `crates/domain/tests/premise_links.rs`(새, 결정 표), `crates/domain/tests/premise_golden.rs`(새) + `golden/agreement_decision_proposed_premises.canonical.hex`·`agreement_decision_revised_premises.canonical.hex`·`premise_changed_topic.canonical.hex`·`premise_changed_alignment.canonical.hex`(새 4개)
- `crates/application/src/services/premise.rs`(새), `services/mod.rs` -- 반응 helper(요청 struct), 선언 계산, `recorded_changes`, `change_text`
- `crates/application/src/services/workbench.rs` -- 5종 명령의 원천 판정·선언·반응(기존 `reaction` 뒤), `causation_id` 조건, `cause_wire`의 `K::PremiseChanged => "PremiseChanged"`·`T::Decision { id } => ChangeTargetWire::Decision { id }`(전제 carrier는 material None이라 이 arm은 DTO로 나가지 않음 — 테스트로 고정)
- `crates/application/src/services/agreement.rs` -- 사람 판정, `premises` 전달·정규화, 읽기의 `premises`·`premise_review`·`premise_chain_truncated`·이전 버전 전제, `read_reflected_with_premise_candidates`
- `crates/application/src/services/context_reason.rs` -- `causes_since` 키 `(event_id, kind)`, `valid_cause`·`resolve`의 `PremiseChanged` 분기, `excerpt`를 `pub(crate)`로
- `crates/application/src/services/ai_impact.rs` -- `impacted_derivatives`의 `ChangeTarget::Decision { .. } => false`(AI 파생물은 결정에 의존하지 않음); 원인 스캔은 `ClaimCorrected`만 보므로 무변경
- `crates/application/src/services/official.rs` -- `OfficialRecord.premises`·`premise_changes`, wire 사상
- `crates/application/src/services/attention/{items.rs, mod.rs}` -- D6 `decision_premise_item`, 호출 추가, 빈 `TopicAgreementWire` literal(`premise_candidates: Vec::new()`)
- `crates/application/src/lib.rs` -- re-export(`PremiseGraph`, `PremiseHit`)
- `crates/application/src/testkit/conformance/persistence.rs` -- 새 시나리오 `decision_premise_change`(5.3 `execution_records` 뒤), raw seed literal `premises: None`
- `crates/application/src/testkit/commit_memory.rs` -- 점검만: `belongs`에 `DecisionProposed`·`DecisionRevised`·`TopicContextAdvanced`·`AlignmentInvalidated` arm이 이미 있고 새 이벤트 유형이 없어 `_ =>` fallback 영향 없음
- `crates/adapters/src/event_wire.rs`·`ledger_codec.rs` -- 코드 무변경(기존 이벤트의 serde payload); `crates/adapters/tests/event_wire.rs`에 round-trip(전제 있는 제안·개정, PremiseChanged carrier 2종, `premises` 키 없는 옛 JSON decode·재직렬화 바이트 동일)
- `crates/adapters/src/{pg,turso}/topic_store.rs` -- 무변경(새 이벤트 유형 없음; 원인은 JSON payload 안, 한 batch 같은 stream 다중 이벤트는 기존 per-event 버전 증가) — conformance가 고정
- `crates/adapters/src/legacy_identity.rs` -- 점검만(UUID 이후 도입, 옛 numeric 행에 Decision target 없음)
- `crates/wire/src/agreement.rs` -- action `premises`, `DecisionPremiseWire`·`PremiseReviewWire`·`PremiseChangeWire`·`PremiseCandidateWire`, `DecisionWordingWire`·`EarlierDecisionWordingWire`·`TopicAgreementWire`·`OfficialRecordWire` 필드; `crates/wire/src/workbench.rs` -- `ChangeTargetWire::Decision { id }`; `crates/wire/tests/envelope_round_trip.rs`
- `crates/web/src/agreement.rs` -- `Premises` 목록·상태·변경 목록·이전 버전 줄, 폼 fieldset·클라이언트 한도, 서버 함수가 후보 포함 읽기 호출, 렌더·단위 테스트
- `crates/web/src/official.rs` -- 현재·과거 기록의 전제와 전제 변경, 렌더 테스트
- `crates/server/src/sse/tests.rs`, `crates/server/tests/premise_links_access.rs`(새), `crates/server/tests/topic_agreement_access.rs`(키 집합: 전제 없는 결정은 무변경)
- 테스트 -- `crates/application/tests/premise_links.rs`(새), `crates/application/tests/{agreement.rs, attention.rs, notifications.rs, officialization.rs}`
- `e2e/premise-links.spec.ts`(새), `e2e/support.ts`(helper), `e2e/playwright.config.ts` testMatch(`existing`), `README.md`

## Tasks & Acceptance

**Execution:**

- [x] domain -- `cause` 변형 2·canonical·`valid_context_change`; `agreement::premise` 전부; `premises` 필드·`evolve`·decide 인자·오류; 결정 표 테스트(`premise_links.rs`): `normalize_premises` 4단계 순서·기록 순서 정렬·빈 목록 None, propose/revise가 기존 판정 뒤 검증(비관련은 `NotRelated`가 먼저), 개정이 상속하지 않음, `chain`(BFS 순서·깊이 8/주장 64 절단·`truncated`·순환·`Disputes` 제외·materials = 현재 인용), `targets`(현재만/공식만/둘/같은 버전 하나), `claim_hit`·`material_hit`(첫 전제 최단 경로, 사슬 밖 None), `valid_context_change` 전체 kind×target 행렬(새 조합 포함); golden 새 4개(전제 2개 제안·개정, PremiseChanged 사안·정렬 carrier), 기존 golden 무변경(literal에 `premises: None`만 추가)
- [x] application·persistence -- `premise.rs`, workbench 반응·선언, agreement 명령·읽기, `context_reason`, `ai_impact` arm, official·attention; conformance `decision_premise_change`(owner·`second_principal`, PG 계정 FK: 사안·구성원·관련 지정, 자료 M(Topic members), 주장 P(조건부 가정, M 인용)·Q·U, `P DependsOn Q`, 정렬 1개를 raw batch로 → `handle_agreement` 제안 premises [P] → U 검토: 사안 버전·이벤트 수 불변 → Q 검토(상태 변경): 사안 +1, `TopicContextAdvanced` cause 필드 전부·material None·`causation_id`, 정렬 무효화 1, expected에 decision stream·P·Q stream → M 개정: 사안 +2, 자료 전진 뒤 PremiseChanged 전진 → s1 고정 wrapping reader로 판단 뒤 `RelateClaim(P DependsOn U)` commit → Q 검토 `Conflict`·이벤트 0 → 같은 command replay; `recorded_changes` 결과가 세 backend 같음; transcript `decision_premise_change: unlinked_no_advance premise_advance material_double_advance chain_conflict replay`)
- [x] tests(application `premise_links.rs`, memory) -- I/O 표 전 행; batch 고정(ReviewClaim 반응 = 원천·전진·무효화, 선언 정확히 기존 + decision + 사슬 주장, `topic_guard` 기존값); 정정·자료 겹침 = 기존 이벤트 바이트 동일 + 전진 1개; Only-me 자료(공유 포함) 변경 무반응; 위조·숨은 자료 원인(raw 주입) 표시 규칙; 공식만 대상·재표명 해소·`review_needed` 계산; AI 주체 port 호출 0; S-07(`TopicUnderstandingService`) 무효화 사유에 전제 문장, S-08 `context_change.reasons`에 직접 원인 문장과 전제 문장이 사안 순서로 둘 다; `ai_impact`가 PremiseChanged에 반응하지 않음(3.10 정정 stale은 그대로); attention D6(관련 재표명 전·후, 비관련, 공식만 대상 없음, 키 결정성), 기존 D4·D5·C4 결과 불변; `notifications.rs` -- 전진 알림이 현재 구성원 `topic`만
- [x] adapters·server -- `event_wire.rs` 테스트; `sse/tests.rs` `premise_change_replays_topic_to_current_members_only`(resume(0) → 구성원 `topic`, 한 명 제거 뒤 replay에 없음); `premise_links_access.rs`(관련 A·관련 B·비관련 C·비구성원 D: D의 읽기·제안 == 무작위 사안 응답; C 읽기에 `premise_candidates` 없음·폼 없음, A·B에만 후보; A·B·C의 `decision.premises`·`premise_review` 동일; 응답의 모든 UUID ∈ {topic id, 사안 claim id}; 표명 이유(Holder)·정렬 문자열 없음; 다른 사안 claim id 제안 → `Choose premises from this topic's claims.`이고 없는 id와 같은 문구)
- [x] wire·web -- DTO·`ChangeTargetWire::Decision`; S-08 목록·상태 2종·변경 목록·Chain 줄·truncated·이전 버전 줄, 폼(후보·미리 체크·없음 문구·9개 클라이언트 오류·요청 premises 순서), 공식 뷰 현재·과거 전제·변경; 렌더 테스트(전제 없음이면 공식 뷰·이전 버전 DOM이 기존과 같음, `article` 새로 없음, status/alert 기본 부재)
- [x] e2e·README -- 아래 Verification spec 3개, `e2e/support.ts` helper(`premiseBox(scope, state, claim)`, `premiseStatus(page)`, `seedPremiseClaims(directory, topic, unique)`; 5.1·5.3 helper가 있으면 재사용), config 등록, README

**Acceptance Criteria:**

- Given 전제 P(조건부 가정)와 `P DependsOn Q`를 사람이 연결한 결정, when Q의 상태나 조건이 검토로 바뀌면, then 같은 commit에서 사안 맥락이 `PremiseChanged`로 전진하고 세 구성원의 S-08이 새로고침 없이 `Premise changed — review needed`와 `Chain: “P” → “Q”`를 보이며 기존 표명은 현재가 아니고, 관련 구성원 전원이 다시 표명하면 해소 문구로 바뀐다.
- Given 결정에 연결되지 않은 주장, when 그 주장을 검토하면, then 사안 버전·표명·정렬·S-08·공식 뷰·attention이 그대로다.
- Given 공식 버전이 있는 결정의 전제 사슬이 인용한 Topic members 자료, when 자료를 개정하면, then 기존 자료 원인과 전제 원인이 같은 batch에 기록되고 공식 뷰가 현재 공식 기록 아래 전제 변경을 보이되 공식 내용은 그대로다.
- Given memory·PG·Turso, when conformance를 돌리면, then `decision_premise_change`가 같은 transcript다.
- Given 기존 golden과 ledger 바이트, when 테스트를 돌리면, then 그대로 decode·encode되고 새 golden 4개만 더해지며 기존 e2e(`consensus`·`officialization`·`execution-records`·`stale`·`withdrawal`·`objection`·`s07-reasons`·`private-revision`·`ai-stale`·`attention-list`·`partial-perspective`·`kf2-demo`)가 무변경 통과한다.
- Given PG·Turso compose, when 등록된 e2e 전체를 돌리면, then 모두 통과한다(5.1·5.3 반영 뒤 기준 33 spec, stack당 82 test).

## Implementation Notes

- 2026-11-02 구현: `DecisionProposed`·`DecisionRevised`의 생략 가능한 전제 필드, 기록 순서 정규화·오류 우선순위, `PremiseGraph`의 현재/공식 문구 대상·BFS 깊이 8/주장 64 제한·현재 인용을 구현했다. hit 설명은 전체 사슬의 다중 시작점 BFS 순서를 바꾸지 않고 **저장 순서상 첫 전제에서의 최단 경로**를 선택한다.
- 실제 5.2/5.3 코드의 `AgreementCommandPorts`와 workbench 요청 묶음 규약을 재사용했다. 트리거 5종은 반응 여부와 무관하게 decision + 대상 사슬 주장 stream을 선언하며, 기존 guard는 그대로이고 공식 stream은 선언하지 않는다(결정 8). 공식화·실행 경로의 `OfficialState.version` 의미는 변경하지 않았다.
- 일반 검토의 상태/유효 조건 변경은 원천과 같은 batch에서 전제 원인으로 전진·정렬 무효화한다. 이의 Accepted 정정·공개 인용 자료 변경의 기존 직접 원인은 그대로 보존하고 전제 전진만 하나 추가한다(+2). Only-me·근거만 변경·비연결 주장·관계 추가는 트리거가 아니다. 이전 조건이나 보이는 전제/자료 본문이 없으면 숨은 자료로 가장하거나 기록을 누락하지 않고 `Unavailable`로 실패한다.
- S-08·공식 뷰·S-07 사유·attention D6는 기존 snapshot을 공유한다. 검증된 전제 변경 목록을 읽기당 한 번 계산해 사유 소비자에게 전달한다. `RecordedPremiseChange.recorded_at`은 attention의 원천 시각을 보존하기 위한 application 내부 필드이며 wire 식별자는 주장 id뿐이다. 전제 후보는 관련 구성원의 S-08 서버 읽기에만 포함한다.
- 전제 없는 canonical/요청 JSON은 생략 규칙으로 기존 바이트를 유지했다. 기존 golden 파일 수정은 없고 새 golden 4개만 추가했다. domain 전체(새 전제 결정표 16개·golden 검사 5개 포함), application 대상 174개, server 대상 34개, web 렌더/단위 156개, wire 58개, adapter event-wire 14개가 통과했다. memory·PG·Turso 공용 `decision_premise_change` conformance가 모두 통과했다.
- 검증 로그는 `/tmp/ideapot-premise54-20261102/`에 저장했다. workspace check, fmt, workspace clippy 및 wasm clippy가 통과했다. 처음 검증에서 발견한 잘못된 테스트의 누락 본문/키 순서 fixture와 기존 잘못된 carrier 회귀를 수정한 뒤 관련 대상을 재실행해 통과했다. domain/application/wire/web/server를 묶은 첫 test는 기존 malformed-carrier 회귀에서 중단되었고, 수정 후 위 대상 테스트를 실행했다. 지시대로 전체 workspace test·repo-wide gate는 실행하지 않았다.
- PG compose: 새 `premise-links` 3개와 `officialization`, `consensus`, `s07-reasons`, `ai-stale`, `objection`, `withdrawal`, `attention-list`, `execution-records`, `invariant-impact`, `private-revision`, `topic-workbench`를 같은 대상 캠페인으로 실행해 **29/29 통과**했다. 이미지 build 406.57초, browser 보고 3.7분(기동/seed/npm 포함 run 명령 229.37초), 종료 `down -v` 11.47초. 전체 Turso compose e2e·대상 외 spec은 실행하지 않았다.
- 추가 리뷰 수정: 공식 뷰의 전제/조건/자료 제목 wire hydration을 모두 마친 **뒤** 최종 접근·사안 버전을 재확인하도록 `recheck_access`를 공통화했다. `official_content()`와 `read_reflected()` 모두 snapshot 1개를 유지하며, 전제 본문 get을 실제 gate로 멈춘 동안 구성원 제거/사안 전진을 넣는 회귀가 각각 `NotFound`/`Conflict`를 확인했다.
- 겹치는 대상 설명은 `claim_hit_in`·`material_hit_in` 및 `official_changes`로 원천 직전 공식 문구의 전제 경로를 선택한다. 공식 W1=P→Q, 현재 W2=U→Q의 Q 변경에서 공식 뷰/내부 공식 기록은 P→Q, S-08은 U→Q를 보이는 회귀가 통과했다. 기본 `recorded_changes`의 최신 문구 설명은 유지하고 추가 snapshot·변경별 ledger 재탐색은 없다.
- 자료 트리거 통합 행렬을 개정/철회/접근 상실 3종으로 확장해 직접 원인·전제 원인·+2·causation·선언·기존 guard를 모두 검사했다. Only-me는 미공유/직접 공유 상태의 철회·접근 상실, 미공유 개정 무반응과 공유 중 개정 거부를 검사한다. 후속 검증은 fmt/check, application 대상 100개, domain 전체, web/server 대상 189개, workspace/wasm clippy 모두 통과했다. persistence 쓰기/codec 변경은 없으므로 지시대로 conformance는 재실행하지 않았다.
- 추가 리뷰 PG compose 재검증: build 494.05초 후 `premise-links.spec.ts` + `officialization.spec.ts` **6/6 통과**(browser 28.4초, 기동/seed/npm 포함 run 38.12초), 전후 `down -v` 수행(종료 11.26초). 로그는 같은 디렉터리의 `review-*.log`다.


## Plan Change Log

- 2026-11-02 — 승인된 14개 기본값·`<intent-contract>`·baseline·`in-progress` 상태는 그대로 유지했다. 이름은 계획의 옛 호출 모양 대신 이미 반영된 5.2/5.3 port/request struct를 따랐다.
- 2026-11-02 — `(event_id, kind)` 중복 제거를 유지하면서 같은 원천의 **서로 모순되는 직접 원인**은 하나의 generic 사유로 합쳐 무효화하는 일관성 검사를 추가했다. 정상 직접 원인 + `PremiseChanged` 두 사유는 분리하고 기존 S-07 malformed-carrier 검증 동작은 보존하기 위한 보완이다.
- 2026-11-02 — 현재 정책상 검증된 Topic members 원천은 모든 현재 구성원에게 보이므로 숨은 자료 문장 분기는 실제 Only-me 자료를 참조한 `RecordedPremiseChange`를 읽기 helper에 직접 주입해 검사했다. 읽을 수 없는 공개 본문을 숨은 자료로 처리하는 가짜 fallback은 사용하지 않았다.
- 2026-11-02 — 응답 유실 후 전제를 포함한 개정 요청의 정확한 바이트 재전송·live 갱신·명시적 Reload 보존 회귀를 새 e2e의 세 번째 시나리오 안에 포함했다. 새 spec 1개/테스트 3개 및 README 기준 33 spec·82 test는 유지한다. 전체 compose 두 backend 실행 대신 위임 지시의 대상 PG compose 묶음만 실행 범위로 삼았다.
- 2026-11-02 — 추가 리뷰의 공식 읽기 경합을 수정하기 위해 snapshot 생성과 최종 접근 재확인을 분리했다. 모든 wire 본문 읽기 이후 재확인한다는 기존 AD-8 규칙을 복구했으며 snapshot 수/port/저장 형식은 늘리지 않았다.
- 2026-11-02 — 하나의 전제 변경이 현재/공식 문구 모두에 닿을 때도 각 화면이 자기 문구 버전의 전제·경로로 설명하도록 문구 지정 hit API와 공식 전용 재구성을 추가했다. 승인된 대상 범위·원천·표시 문장 자체는 변경하지 않았다.
- 2026-11-02 — 철회·접근 상실 material-source 할당 누락을 잡도록 공개 3종 및 Only-me 공유/미공유 통합 행렬의 이벤트 수·+2·원인을 직접 검증한다. 별도 mutation 실행은 하지 않았고 행렬의 해당 assertion으로 누락 시 실패하도록 고정했다.


## Review Triage Log

- medium → 수정: 다중 시작점 BFS만으로 hit 경로를 고르면 더 가까운 후순위 전제가 선택되었다. 첫 저장 전제의 최단 경로를 우선하는 검색과 거리 차이가 있는 claim/material 회귀 테스트를 추가했다.
- medium → 수정: e2e 누출 검사가 사용자 입력의 unique UUID까지 시스템 식별자로 오인했다. 해당 입력 토큰만 제거하고 허용 식별자 집합은 topic·claim 그대로 유지했다.
- medium → 수정: 전제를 포함한 미확정 명령의 응답 유실 browser 회귀가 없었다. 기존 세 번째 시나리오에 정확한 요청/command id/premises 재전송 및 단일 commit 검사를 추가했다.
- high → 수정: `official.rs` 최종 재확인 뒤 wire hydration의 await 동안 접근 취소/사안 전진이 가능했다. 모든 hydration 뒤 재확인하도록 옮기고 content-store gate로 두 경합을 실제 재현하는 테스트를 추가해 통과했다.
- medium → 수정: 공식 W1과 새 W2가 같은 변경 주장에 닿으면 공식 설명까지 W2의 전제를 가리켰다. 원천 시점 공식 문구 버전으로 hit 경로를 선택하고 W1=P→Q/W2=U→Q 회귀를 통과했다.
- medium → 수정: 자료 반응 통합 테스트가 개정에만 한정되어 철회·접근 상실/Only-me 공유 경계를 고정하지 못했다. 공개 3종 및 Only-me 미공유/직접 공유 행렬로 직접·전제 원인, 버전, causation, 선언, guard, 무전진을 고정해 통과했다.


## Design Notes

- **전제를 문구 버전 이벤트에 두는 이유(결정 1):** 문구 버전은 이미 불변 스냅샷(문구·조건·불확실성 ref)이고 표명·공식화가 `wording_version`을 가리킨다. 전제를 같은 이벤트에 두면 "어떤 문구가 무엇에 의존했는가"가 버전과 함께 고정되고(AD-6 "의존 관계를 이벤트로 유지"), 5.1 공식 기록의 `wording_version`만으로 공식 내용의 전제가 정해진다. 별도 링크 이벤트를 decision stream에 쓰면 stream 버전 = 문구 버전 불변식(1.10 개정·표명 expected)이 깨지고, 다른 stream에 두면 문구와 전제의 원자성·경합 선언이 늘어난다. 선택 필드는 4.1/4.9 관례(`Option` + `skip_serializing_if` + canonical `is_absent`)라 옛 바이트가 그대로다.
- **원인을 이벤트에 최소로 남기고 사슬은 다시 계산하는 이유(결정 7):** `ChangeCause`는 공유 어휘(kind·target·event_id)이고 구조체에 필드를 더하면 모든 원인 literal과 golden이 흔들린다. 관계는 추가 전용(`ClaimRelated`), 주장 상태·인용은 검토 이벤트, 전제는 문구 이벤트, 공식 기록은 공식 stream에 모두 ledger로 있으므로 "원천 이벤트 직전의 그래프"는 snapshot 한 pass로 결정적으로 복원된다. 읽기가 원인을 다시 검증하므로 잘못된 carrier는 구체 문장을 만들지 못한다(3.14 "모든 carrier 검증" 원칙).
- **겹치는 원인에서 전진을 하나 더 하는 이유(결정 6):** 3.11 정정과 Topic members 자료 변경은 이미 직접 원인으로 맥락을 전진시키고, 3.10 AI stale(`ai_impact`의 `ClaimCorrected` 스캔)·S-08 자료 변경 목록·S-07 사유·3.13이 그 원인 kind를 읽는다. 원인을 `PremiseChanged`로 바꾸면 그 소비자 모두가 원천을 다시 풀어야 하고 회귀 위험이 크다. 원인을 그대로 두고 전제 원인을 생략하면 "전제 사슬과 인용 자료의 변경은 `PremiseChanged`로 전진"이라는 사용자 결정과 다르다. 그래서 같은 batch에 `PremiseChanged` 전진을 하나 더 쓴다. 정렬은 첫 전진에서 이미 무효화되었고(정렬 stream은 반복 무효화를 받지 않는 기존 규칙), `causes_since`가 두 원인을 `(event_id, kind)`로 구분해 두 사유가 모두 보인다. 대가는 그 한 동작으로 사안 버전이 2 오르는 것이다.
- **guard·선언 분석(AD-2 부록, 4.9·5.1·5.3 교훈):** 트리거 판단에 읽는 사실은 ① 문구 버전과 전제(decision stream) ② 사슬 주장의 관계·상태·인용(각 주장 stream; 관계는 `claim_id` 쪽 stream에 쌓임) ③ 사안 맥락 버전(사안 stream, 모든 workbench 명령이 이미 선언) ④ 인용 자료(검토가 인용을 바꾸면 기존 `citations`가 그 자료 stream을 선언)다. 그래서 5종 명령은 decision stream(결정 없으면 0)과 대상 사슬 주장 stream을 **트리거 여부와 무관하게** 선언한다: 사슬 밖 주장 X의 검토도, s1 뒤 사슬 주장에서 X로 가는 `DependsOn`이 먼저 commit되면 ledger 순서상 X는 이미 사슬 안이므로 그 검토는 `Conflict` 뒤 새 s1로 다시 판정해야 한다. 공식 stream은 선언하지 않는다: 공식 기록은 언제나 그 시점의 현재 문구라 대상 사슬이 같고, 공식화는 `All` guard라 경합 창의 검토 commit이 있으면 공식화 쪽이 실패한다. 제안·개정은 이미 `All` guard라 s1 이후 주장 기록·관계·검토와 경합하지 않는다. 사안 전체 guard는 더하지 않는다: 위 선언으로 판단 입력이 모두 이름 붙고, 무관한 구성원의 자료 등록·정렬·표명·실행 쓰기는 이 명령들과 충돌하지 않는다. 남는 충돌은 같은 사안의 사슬 주장 쓰기·문구 제안/개정과의 수 ms 경합뿐이며 모두 재시도 가능한 `Conflict`(내용·주체 비노출)다.
- **누가 무엇을 보나(존재·개수·타이밍 oracle 점검):** 주장·관계는 모든 사안 구성원이 S-02에서 이미 보는 기록이라 전제 목록·사슬 경로·주장 발췌는 구성원 공통이다. 자료는 다르다: Only-me 자료 변경은 트리거가 아니어서(3.8의 "Only-me 개정은 사안을 전진시키지 않음"과 같음) 숨은 자료 활동의 시각이 사안 버전으로 새지 않는다. Topic members 자료만 트리거이므로 문장 속 자료 제목은 거의 언제나 보이고, 볼 수 없으면 제목·id 없는 문장을 쓴다. 후보 목록은 관련 구성원에게만(폼이 그들에게만 있음), S-02 주장 집합과 같다. 검증 오류는 없는 id와 다른 사안 id를 같은 문구로 돌려 다른 사안 주장의 존재를 말하지 않는다. 표명 이유(Holder)·정렬·AI 내용은 전제 경로가 읽지 않는다. 비구성원은 기존 단일 snapshot 경로의 같은 `not found`.
- **식별자(결정 12):** 새 DTO의 UUID는 claim id뿐이다. claim id는 모든 구성원의 S-02 `ClaimWire.claim_id`와 `#claim-{id}` anchor에 이미 있는 엔티티 id이고, 개정 폼의 미리 체크와 `Open premise` 링크에 필요하다. 구성원·계정·표명·이벤트·content·결정 id는 어디에도 없다. `ChangeTargetWire::Decision { id }`는 `cause_wire`의 match 완결성 때문에 생기지만 `PremiseChanged` carrier는 material이 None이라 `ContextChangeWire`·`AlignmentInvalidationWire`·`PrivateMaterialRevisionWire`로 가는 경로가 없다(테스트로 고정).
- **exhaustive-match·변경 체크리스트(새 이벤트 유형은 없고 기존 이벤트에 선택 필드와 원인 변형을 더함):** domain canonical — `ChangeCauseKind`·`ChangeTarget` encode arm, `DecisionProposed`·`DecisionRevised` `premises`; golden — **새 파일 4개만**(기존 hex 재생성 금지, `regen_or_assert`는 새 파일에만); `valid_context_change` arm; 원인 kind/target match — `context_reason::valid_cause`·`resolve`, `workbench::cause_wire`, `ai_impact::impacted_derivatives`(컴파일러가 강제); event_wire·ledger_codec — 코드 무변경, 테스트로 전제·원인 round-trip과 옛 JSON decode 고정; PG/Turso `topic_store` — 무변경(새 유형 없음, 같은 stream 다중 이벤트 per-event 버전); testkit `commit_memory` — `belongs`의 해당 arm이 이미 있고 `_ =>` fallback 대상 새 유형 없음(점검만); conformance `decision_premise_change`; `legacy_identity` — 점검만; 알림 결정 — 무변경(전진 = `Topic`, 제안·개정 = `Agreement`), 테스트로 수신자 고정; SSE 매핑 — 무변경. 컴파일러가 잡는 struct literal(`premises`, 결정 함수 인자, wire 필드)은 `cargo check --workspace --all-targets --features ideapot-adapters/pg,ideapot-adapters/turso`로 찾는다.
- **e2e 주의(이전 리뷰 교훈):** 문구·대소문자를 컴포넌트와 1:1로 대조하고 체크박스는 `getByRole("checkbox", { name: "{state}: “{claim}”", exact: true })`로 찾는다. S-08 폼은 닫힌 `<details>` 안이라 `form(decisionPanel(page), "Propose decision wording")`. CLI 검토(`workbench(..., { ReviewClaim: … })`)의 `version`은 추측하지 않고 직전 `read_topic_workbench_reflected` 응답의 claim `version`을 쓴다(관계 기록이 `claim_id` 쪽 버전을 올린다). CLI 사안 변경 뒤에는 `expectTopicVersionOf`로 패널 버전을 기다리고, 사안 +2 전진도 그 helper로 기다린다. "없음" 단정(전진 없음·문구 없음·D6 없음·UUID 없음)은 같은 화면의 양성 대조(S-02의 바뀐 주장 상태, 다른 항목) 뒤에 한다. 요청 본문은 `page.on("request")`로 잡아 `premises` 키·값을 확인하고 응답 처리기의 `response.json()`은 `.catch(() => null)`. 누출 검사는 검사 대상 사람이 직접 입력한 문자열을 찾지 않는다. `article`을 새로 쓰지 않는다. 모든 page `page.setDefaultTimeout(15_000)`.
- **프라이버시 리뷰 체크리스트:** (1) 전제 DTO·DOM·접근성 이름·오류·SSE에 claim id 외 UUID가 없는가 (2) Only-me(공유 포함) 자료 변경이 어떤 전진·전제 문구도 만들지 않는가 (3) 보이지 않는 자료가 원천이면 제목·id 없는 문장인가 (4) 후보 목록이 관련 구성원 S-08 읽기에만 있고 attention 읽기에는 없는가 (5) 없는 id와 다른 사안 id의 오류가 같은가 (6) non-Human 판정이 읽기보다 먼저인가 (7) 위조·불일치 원인이 구체 문장을 만들지 않는가 (8) 알림이 내용 없이 현재 구성원에게만, replay 때 재판정되는가 (9) 표명 이유·정렬·AI 내용이 전제 경로에 없는가 (10) `Conflict`가 원인 주체·종류를 말하지 않는가 (11) e2e 누출 검사가 자기 입력을 찾지 않는가. 새 사용자 텍스트 입력이 없어(전제는 id 목록) 제어문자 규칙은 기존 문구 입력 경로 그대로.
- **성능(PG advisory lock: projection 읽기마다 전역 lock):** 명령 = 기존 `workbench_snapshot` 1회 + 그래프 접기(순수) + 사슬 주장 검토일 때만 이전 조건 본문 get 1회 + commit; 선언 stream이 늘어도 projection 읽기는 늘지 않는다. S-08 읽기 = 추가 snapshot 0, 본문 get = 전제 ≤8 본문·조건 + 변경 문장당 ≤3 + (관련 구성원 S-08 서버 함수에서만) 후보 주장 본문. 공식 뷰 = 추가 snapshot 0, 현재 기록 전제·변경 문장 본문. attention = 추가 snapshot 0, 추가 본문 0(이미 읽은 agreement wire 사용). live 종류·debounce 목록 무변경. 원인 검증은 읽기당 ledger 한 pass.
- **다른 엔트리와의 계약:** 5.2 — 명령 묶음 규약을 그대로 쓰고(`handle_agreement`·workbench 명령 내부) 새 allow 없음. 5.3 — 실행은 공식 버전에 연결되므로 공식 기록이 영향받은 전제 변경(`hit.wording_versions ∋ 공식 문구`, t > 기록 사안 버전)에서 `official_version`으로 실행을 찾는다(5.7·5.9). 5.5·5.6 — 다듬기·AI 제안 채택은 개정 경로이므로 요청에 **현재 전제를 명시해** 실어야 한다(전체 집합 규칙; 생략하면 전제 없는 새 버전). 5.7 — S-09는 `premise::recorded_changes`와 `change_text`, `PremiseHit.path`로 원인→전제→결정·공식 버전을 보이고 이 엔트리의 S-08·공식 뷰 링크를 S-09로 옮긴다. 5.8 — workbench 반응 helper가 돌려주는 `PremiseReaction { official_version: Option<u64> }`(현재 공식 기록이 대상일 때)로 같은 batch에서 재논의를 연다; 이 엔트리의 `official-premise-status`를 재논의 상태로 대체한다. 5.9 — 5.8 재논의를 소비. 5.10 — 참여 범위 수용의 사안 전진은 원인 없는 전진이며 전제 변경이 아니다. 5.12 — 아래 e2e helper. epic 7 — `OfficialRecord.premises`·`premise_changes`.
- **이 엔트리에 없는 것:** S-09(5.7), 재논의 자동 열림과 "재논의 중"·과거/새 합의 구분(5.8), 실행 정지(5.9), 참여 범위 이의(5.10), 미리보기 다듬기(5.5), AI 명료화·AI 추론 전제(5.6·deferred), 공식 기록만 영향받은 경우의 attention(5.8), S-02 주장 카드의 전제 표시, 사안 안 여러 결정과 결정별 무효화 정밀도(deferred), 근거만 바뀐 검토·새 관계의 트리거화(결정 4 대안), CLI 전제 명령.
- **남는 위험:** 겹치는 원인에서 한 동작으로 사안 버전이 2 오른다(결정 6). 사슬 cap 밖 의존은 추적되지 않는다(화면이 말함). 전제가 많은 결정에서는 사슬 주장 쓰기끼리 수 ms 경합으로 재시도 가능한 `Conflict`가 날 수 있다. 공식 기록만 영향받은 경우 5.8 전까지는 공식 뷰 표시뿐이다. 조건 변경 판정은 텍스트 비교라 공백만 다른 조건도 변경으로 본다(4.7 D4와 같음).

## Verification

**Commands:** (`set -o pipefail`, run-owned 로그, `unset RUST_LOG`, `RUST_BACKTRACE=1`, 컨테이너에서 물려받은 `CARGO_TARGET_DIR`·`RUSTC_WRAPPER`·`SCCACHE_DIR`, cargo는 한 번에 하나)
- `cargo check --workspace --all-targets --features ideapot-adapters/pg,ideapot-adapters/turso` -- expected: exit 0(literal·match 누락 없음)
- `cargo fmt --check`; `cargo clippy --workspace --all-targets --features ideapot-adapters/pg,ideapot-adapters/turso -- -D warnings` -- expected: exit 0, 새 `#[allow(clippy::...)]` 0건
- `cargo test --workspace` -- expected: exit 0(기존 golden 무변경, 새 golden 4개 통과)
- PG conformance(`DATABASE_URL=… cargo test -p ideapot-adapters --features pg --test pg_persistence_conformance -- --ignored`)·Turso conformance -- expected: exit 0(`decision_premise_change` 세 backend 같은 transcript)
- `cargo clippy -p ideapot-web --features web --target wasm32-unknown-unknown -- -D warnings` -- expected: exit 0
- RustFS가 있는 PG·Turso compose e2e -- expected: 5.1·5.3 반영 뒤 기준 33 spec(`existing` 32 + `sharing-defaults` 1), stack당 82 test 전부 통과(현재 30·29·73 → 5.1 31·30·76 → 5.3 32·31·79 → 이 엔트리 새 spec 1개·test 3개; 앞 엔트리가 다른 수로 끝나면 그 수 +1 spec·+3 test). README의 spec 수·`existing` 수·목록을 그에 맞춘다. 새 `e2e/premise-links.spec.ts`(계정 `tracer_owner` 사안 소유자·관련, `tracer_observer` 관련, `tracer_consultant` 구성원·비관련; `TRACER_CONSULTANT_PASSWORD` 필요; 각 시나리오 자체 사안·`test.setTimeout(240_000)`; 공통 seed = CLI `--as tracer_owner`로 Topic members 자료 `Pilot log {unique}`, 주장 P `Most decisions are written down {unique}`(Conditional assumption, 조건 `Confirm with the decision log audit {unique}`), Q `Teams keep meeting notes {unique}`(Conditional assumption, 조건 `Check three team folders {unique}`, 자료 인용), U `Lunch moved to noon {unique}`(Conditional assumption, 조건), `RelateClaim` P `Depends on` Q):
  1. 연결·비연결 검토·사슬 변경·해소: 소유자 S-08 `Propose decision wording`(`Adopt a written-decision pilot {unique}`)에서 `Conditional assumption: “Most decisions are written down {unique}”` 체크 → 요청 `action.ProposeDecision.premises` = [P id] → 세 화면 `#decision-premises` li `Conditional assumption: “Most decisions are written down {unique}” Condition: Confirm with the decision log audit {unique}`, 컨설턴트 폼 없음(양성: 목록 보임) → 두 관련 구성원 이해 확인·`Agree` → 컨설턴트 SSE probe → CLI U 검토(`Uncertainty`) → 소유자 S-02에서 U `Uncertainty` 보임(양성) 뒤 세 S-08 사안 버전 그대로·`#decision-premise-status` 0·합의 문구 그대로 → CLI Q 검토(`Uncertainty`) → `expectTopicVersionOf`로 +1 → 세 화면 `Premise changed — review needed. A premise of decision wording v1 changed at Topic v{t}.`, li `Premise changed — review needed: “Teams keep meeting notes {unique}”, on which decision premise “Most decisions are written down {unique}” depends, changed from Conditional assumption to Uncertainty at Topic v{t}.`와 `Chain: “Most decisions are written down {unique}” → “Teams keep meeting notes {unique}”`, S-08 "Not current" 사유에 같은 문장, 관찰자·컨설턴트 attention `A premise of the decision changed — review needed.`, probe에 `topic` → agreement 응답의 UUID가 topic id·claim id뿐 → 두 관련 구성원 재확인·`Agree` → `Premise changed at Topic v{t}. Every related member stated on decision wording v1 again since.`, 세 사람 attention의 D6 0(양성: 해소 문구 뒤).
  2. 인용 자료와 공식 뷰: 공통 seed + CLI `register`로 사슬 밖 Topic members 자료 `Fence {unique}` → P 연결 제안 → 두 관련 구성원 이해 확인·`Agree` → 관찰자 공식화(5.1) → CLI `ReviseMaterial`(`Pilot log {unique}` v2, 이유; Q가 인용) → `expectTopicVersionOf`로 +2 → S-08 사유에 자료 문장(3.14 문구)과 `Premise changed — review needed: “Pilot log {unique}” changed from v1 to v2 at Topic v{t}; it is cited by “Teams keep meeting notes {unique}”, on which decision premise “Most decisions are written down {unique}” depends.` 둘 다 → 세 화면 공식 뷰 `Official version 1 (current)`, `#official-premises`, `Premise changed — review needed. A premise of this official content changed after it was officialized at Topic v{t0}.`와 같은 li, 공식 문구 그대로 → CLI `Fence {unique}` `ReviseMaterial` → +1(자료 원인만), `#official-premise-changes` li 수 그대로(양성: 사안 버전 +1 확인 뒤).
  3. 개정·Only-me·검증: 공통 seed + 관찰자 Only-me 자료 `Private notes {unique}` → P 연결 제안 → 소유자 `Revise wording`(같은 문구, P 해제, U 체크, 이유; 요청 본문을 잡아 두고 `premises` = [U id] 확인) → v2 `#decision-premises` = U, `Earlier wording versions`의 v1에 `Premises: “Most decisions are written down {unique}”` → CLI Q 검토 → S-02에서 Q 바뀜(양성) 뒤 사안 버전 그대로(P는 더 이상 대상 아님, 공식 없음) → 관찰자 CLI U 검토(근거에 `Private notes` 추가, 상태·조건 같음, 결과 필수) → S-02에서 U 인용 반영(양성) 뒤 전진 없음 → 관찰자 Only-me 자료 개정 → 관찰자 화면의 기존 사적 개정 줄(양성) 뒤 소유자·컨설턴트 사안 버전 그대로·전제 문구 0 → 잡아 둔 개정 요청을 `premises` = [무작위 UUID], `wording_version`·`topic_version` = 현재 값(그래야 문구 버전 `Conflict`보다 전제 검증이 판정된다), 새 command id로 `replay` → 실패 텍스트 `Choose premises from this topic's claims.`, 쓰기 0.
- `e2e/consensus.spec.ts`·`officialization.spec.ts`·`execution-records.spec.ts`·`stale.spec.ts`·`withdrawal.spec.ts`·`objection.spec.ts`·`s07-reasons.spec.ts`(`causes_since` 중복 제거 키 변경)·`private-revision.spec.ts`(Only-me 무반응)·`ai-stale.spec.ts`(정정 stale 유지)·`attention-list.spec.ts`·`kf2-demo.spec.ts` -- expected: 무변경 통과(전제 없는 결정의 S-08·공식 뷰 DOM과 사안 전진 규칙 불변)
- 라이선스 deny와 NOTICE diff -- expected: exit 0(새 의존성 없음)
- `git diff --stat <baseline> -- crates/domain/tests/golden/` -- expected: 새 파일 4개만, 수정 없음

**Manual checks (if no CLI):**
- 전제 사슬 검토의 batch를 테스트 출력으로 열어 이벤트가 원천·`TopicContextAdvanced(PremiseChanged)`·정렬 무효화이고 expected 목록이 기존 + decision stream + 사슬 주장 stream이며 `topic_guard`가 기존값인지 확인한다.
- 전제 없는 결정의 S-08·공식 뷰 HTML이 이 엔트리 전과 같은지(새 줄 없음) 확인한다.

## Plan Checkpoint — 설계 요약과 사용자 승인이 필요한 결정

**설계 요약:** 관련 구성원이 S-08에서 결정 문구를 제안·개정할 때 체크박스로 고른 사안 주장(최대 8개)이 그 문구 버전의 `premises`(기본값 있는 선택 필드, 없으면 바이트 생략)로 기록된다. agreement 모듈의 순수 `PremiseGraph`가 snapshot 한 pass로 현재 문구와 현재 공식 기록 문구의 전제 사슬(`DependsOn` BFS, 깊이 8·주장 64 cap)과 인용 자료를 계산한다. 사슬 주장의 검토가 상태·조건을 바꾸거나, 사슬 주장이 이의로 정정되거나, 사슬이 인용한 Topic members 자료가 바뀌면 그 workbench 명령과 같은 batch에서 `PremiseChanged`(`ChangeTarget::Decision`) 원인으로 사안 맥락이 전진한다; 정정·자료 변경처럼 기존 직접 원인이 있으면 그 이벤트는 그대로 두고 전제 전진을 하나 더 쓴다. 트리거 가능 명령은 decision stream과 사슬 주장 stream을 선언하고 사안 전체 guard는 더하지 않는다. 읽기는 원천 이벤트에서 사슬·경로를 결정적으로 다시 계산·검증해 S-08(전제 목록·`Premise changed — review needed`·Chain), 공식 뷰(현재 공식 기록의 전제 변경), S-07/S-08 맥락 사유, attention D6에 보는 사람 권한 안에서 보이며 새 snapshot·이벤트 유형·알림 종류는 없다. Only-me 자료와 연결되지 않은 주장은 맥락을 전진시키지 않는다.

**사용자 승인이 필요한 결정** (기본값 먼저; 승인 없으면 기본값으로 진행):

1. 전제 저장 위치 — 기본값: `DecisionProposed`·`DecisionRevised`의 선택 필드 `premises: Option<Vec<Uuid>>`(1..8, 기록 순서 정규화), 개정은 전체 집합(상속 없음, 폼이 현재 전제를 미리 체크). 대안: 개정에서 생략 시 상속 / 별도 전제 연결 이벤트(문구 버전과 원자성 분리, 새 stream 필요).
2. 연결 가능한 주장 — 기본값: 이 사안의 모든 주장(검증 상태·기여 형식 무관), 최대 8, 중복 거부, 없는 id와 다른 사안 id는 같은 오류. 대안: 조건부 가정·if 전제·불확실성만 / 형식 `Claim`만 / 한도 변경.
3. 사슬 범위 — 기본값: 전제 + `DependsOn` closure(BFS, 깊이 8, 주장 64, 초과분 결정적 절단과 화면 안내), 인용 자료 = 사슬 주장의 현재 인용. 대안: 전제 자신만 / cap 없음 / 더 작은 cap.
4. 트리거 — 기본값: 사슬 주장 검토의 상태 또는 유효 조건 텍스트 변경(4.7 D4와 같은 정의), 사슬 주장의 Accepted 정정(항상), 사슬 인용 Topic members 자료의 개정·철회·접근 상실. 근거만 바뀐 검토·새 관계·주장 기록은 트리거 아님. 대안: 근거 변경 포함 / 사슬에 새 `DependsOn`이 붙을 때도 전진.
5. 대상 결정 — 기본값: 현재 문구 버전과 현재 공식 기록 문구 버전의 사슬. 대안: 현재 문구만 / 모든 과거 문구 포함.
6. 겹치는 원인 — 기본값: 기존 직접 원인 전진(정정·자료)을 그대로 두고 같은 batch에 `PremiseChanged` 전진 1개를 더한다(사안 +2). 대안 A: 직접 원인만 기록하고 전제 관계는 읽을 때만 계산(+1, `PremiseChanged`는 일반 검토에만) / 대안 C: 원인을 `PremiseChanged`로 대체(+1)하고 AI stale·S-08 자료 목록·S-07이 원천을 다시 풀게 수정.
7. 원인 형태 — 기본값: `ChangeCause { kind: PremiseChanged, target: Decision { id: decision_stream_id }, event_id: 원천 }`, carrier의 material 필드 None, 사슬·경로는 저장하지 않고 ledger에서 재계산·검증. 대안: `TopicContextAdvanced`에 선택 필드로 전제·경로 기록.
8. 경합 선언 — 기본값: 트리거 가능 5종 명령이 트리거 여부와 무관하게 decision stream(없으면 0)과 대상 사슬 주장 stream을 선언, guard는 기존값. 대안: 트리거일 때만 선언(수 ms 경합에서 놓친 트리거 허용) / `TopicSnapshotGuard` All 추가.
9. 표시 — 기본값: S-08 `Premises` 목록·상태 줄(관련 구성원 전원이 변경 뒤 재표명하면 해소 문구)·변경 목록·Chain 줄, 공식 뷰는 현재 공식 기록의 전제와 그 뒤 변경(5.8이 재논의로 대체), S-07·S-08 맥락 사유에 전제 문장 자동 포함. 대안: 공식 뷰 표시 없이 S-08만 / 해소 문구 없이 사라짐.
10. attention — 기본값: 새 D6 `decision_premise_changed`(DissentAndPremises), 모든 현재 구성원에게, 관련 구성원은 변경 뒤 자기 재표명 시 사라짐, 비관련은 전원 재표명까지; 공식만 영향받은 경우는 5.8. 대안: 관련 구성원만 / C4 문구에 전제 원인을 덧붙이고 새 항목 없음.
11. 전제 후보 — 기본값: S-08 서버 읽기가 관련 구성원에게만 사안 주장 후보(발췌·상태)를 같은 snapshot에서 싣고 attention 읽기는 싣지 않음. 대안: S-02 payload를 client context로 공유(본문 get 0, 컴포넌트 결합) / 폼을 열 때 별도 서버 읽기(snapshot +1).
12. 식별자 — 기본값: 새 DTO의 UUID는 이미 S-02에 있는 claim id뿐(개정 폼·링크용), 구성원·이벤트·content·결정 id 없음; `ChangeTargetWire::Decision { id }`는 match 완결성용이고 DTO로 나가지 않음. 대안: claim id 대신 새 사안 내 주장 번호 도입.
13. Only-me 인용 자료 — 기본값: 트리거 아님(3.8 규칙, 숨은 활동 시각 비노출). 대안: 등록자에게만 사적 전제 영향 표시(3.9 방식, 사안 전진 없음).
14. 사람만 연결 — 기본값: premises가 있는 요청을 non-Human 주체가 보내면 읽기 전에 거부. 대안: 없음(AD-5 결정).

deferred-work 항목은 더하지 않는다(AI 추론 전제와 결정별 무효화 정밀도는 이미 기록되어 있고, 위 대안은 승인 대상이며 실제 미룸이 아니다).

## Auto Run Result

- 결과: built. 2026-11-02.
- 게이트(전부 통과): fmt, clippy(+s3/extract), workspace_test 1355 passed, local_blob, s3_blob, extraction, pg_ignored, conformance(memory/PG/Turso), xtask_verify, wasm_build, wasm_clippy, license, e2e_pg 82 passed, e2e_turso 82 passed.
- 리뷰: gpt-6.1-sol 리뷰어 1회, high 1건(공식 읽기의 premise 본문 hydration이 마지막 접근 재확인 뒤에 일어남)·medium 2건(공식 뷰 설명이 더 새로운 문구의 전제를 가리킬 수 있음, 철회·접근 상실 통합 테스트 누락)을 모두 패치하고 회귀 테스트 추가.
- 새 golden 4개(기존 golden 변경 없음), 마이그레이션·의존성 없음.
