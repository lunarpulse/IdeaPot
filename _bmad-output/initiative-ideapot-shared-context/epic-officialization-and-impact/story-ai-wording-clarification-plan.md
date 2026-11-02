---
title: 'AI 공식 표현 명료화 제안'
type: 'feature'
ticket: '6'
created: '2026-11-02'
status: 'built'
baseline_revision: 'ae0e49c5741f339a2bed2b09dbffca92292d24f9'
route: 'full'
route_source: 'auto'
risk: 'medium'
review: 'quick'
review_source: 'pinned'
lenses_ran: []
review_loop_iteration: 0
followup_review_recommended: false
context:
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-officialization-and-impact/epic-officialization-and-impact.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-officialization-and-impact/tickets.toml'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-officialization-and-impact/story-officialization-tracer-plan.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-officialization-and-impact/story-premise-links-plan.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-officialization-and-impact/story-wording-refinement-plan.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-facilitation-depth/story-breadth-depth-plan.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-facilitation-depth/story-individualized-questions-plan.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-facilitation-depth/story-facilitation-mode-tracer-plan.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-inputs-and-change/story-ai-stale-plan.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/architecture-ideapot-shared-context/architecture-ideapot-shared-context.md'
warnings: ['oversized']
deferred: []
---

<intent-contract>

## Intent

**Problem:** S-08(1.10·5.1)에서 관련 구성원은 결정 문구·조건·불확실성을 사람이 직접 쓰고 고칠 뿐, 문구가 모호하거나 조건·범위가 흐린 곳을 짚어 줄 도구가 없다. CAP-22의 "AI 공식 표현 명료화 제안"은 이 에픽의 엔트리 6이며, 사용자 결정(Q8, 2026-11-01)대로 요청은 요청자의 비공개 세션 질문 한도에서 1을 쓰고 제안은 요청자에게만 보여야 하며, 채택은 5.5의 "새 문구 버전으로 제출" 경로(관련 구성원 재표명 필요)로만 이어져야 한다. AI 제안이 합의·공식 내용·작성 사실처럼 보이거나 다른 구성원에게 새면 안 된다.

**Approach:** 4.8 폭·깊이 점검과 같은 모양의 비공개 세션 **새 명령** `suggest_wording_clarification`을 둔다. 요청자가 S-08에서 명시적으로 누를 때만, 요청자가 보고 있는 **현재 저장된** 결정 문구 버전(문구·조건·불확실성)과 그 버전에 사람이 연결한 전제(5.4)를 `ContextAssembler`가 요청자 권한으로 조립하고(assembler 소유 첫 줄과 바이트 길이 frame), AD-11 처리 승인을 두 번 판정한 뒤 모델을 부르고, 결과를 **기존 이벤트만으로** 요청자의 비공개 세션 stream에 한 batch로 기록한다: `QuestionAnswered`(질문 = 요청 JSON, 답 = 제안 JSON) + `EvidenceUsed { purpose: "wording-clarification", assembly_version: "wording-clarification-v1" }` + `QuestionBudgetDebited`(+`Exhausted`). 세 backend가 공용 helper로 이 purpose의 출력을 `AiSessionView.turns`에서 새 `AiSessionView.wording_clarifications`로 옮기므로 Q&A·S-04 공유·4.3 재사용·요약·전문가 요청 출처·질문 prompt 이력 어디에도 들어가지 않는다. 제안(더 명확한 문구·조건·불확실성 + "의미·조건이 달라질 수 있는 지점" 목록)은 S-08의 요청자 전용 영역에 `AI generated (not agreement)` 표지와 함께 보이고, 입력 버전이 바뀌거나 3.10 근거 변경이 생기면 stale이다. "Use suggestion {n} in the refinement editor"는 5.5의 다듬기 편집기를 `Refinement::adopt(base, fields)`로 **미리 채워 열기만** 하며, 사람이 고치고 자기 이유로 `Submit as new wording version`을 눌러 그 사람이 새 문구 버전의 작성자가 된다(AI 작성자·자동 동의 없음).

## Boundaries & Constraints

**Always:**

- 사용자 결정(2026-11-01, 그대로 구현): 요청마다 요청자의 비공개 세션 질문 한도에서 1을 **commit과 같은 batch로** 차감하고(소진·일시중지면 모델 호출·쓰기 0), 제안은 **요청자에게만** 보인다. 요청은 명시 클릭으로만(자동 시작·자동 재요청 없음). `ContextAssembler`가 **요청자 권한**으로 결정 문구·조건·불확실성·전제(5.4)를 조립한다. AD-10 근거 사용 기록·AD-11 처리 승인을 따른다. 제안은 `AI generated (not agreement)`로 표시하고 입력이 바뀌면 stale(3.10)이다. 채택하면 **채택자**가 새 문구 버전의 작성자이고(AI 작성자 없음) 어떤 동의·표명도 자동으로 생기지 않는다.
- 저장 — 새 `AiSessionEvent`·`DomainEvent` 변형·이벤트 필드·golden·migration·projection 열·port 메서드·`ChangeKind` 없음(4.8 선례). 따라서 새 이벤트 exhaustive-match 체크리스트는 해당 없다(Design Notes에 구현 중 필요해질 때의 목록).
- domain(`crates/domain/src/ai_session.rs`): `pub const WORDING_CLARIFICATION_PURPOSE: &str = "wording-clarification";`, `pub fn decide_wording_clarification(state: &AiSessionState, mut command: AskQuestion) -> Result<Vec<AiSessionEvent>, AiSessionError>` = `command.facilitation_mode = None` 뒤 `decide_ask`, 두 번째 이벤트(`EvidenceUsed`)의 `purpose`를 이 상수로 교체(`decide_breadth_depth_check`와 같은 형태; 둘이 쓰는 교체 부분은 private helper 하나로 뽑아도 된다 — 기존 함수의 결과·시그니처 불변). 이벤트 순서 `QuestionAnswered`, `EvidenceUsed`, `QuestionBudgetDebited`, (마지막이면) `QuestionBudgetExhausted`. application `lib.rs`가 상수를 re-export한다(AD-1).
- 포트 타입(`crates/application/src/ports/ai_session.rs`):
  - `ModelAnswer`에 `#[serde(default, skip_serializing_if = "Option::is_none")] pub clarification: Option<WordingClarificationProposal>`(없으면 기존 답·receipt·공유 답 바이트 그대로). `WordingClarificationProposal { wording: String, #[serde(default)] conditions: String /*빈 값 = 없음*/, #[serde(default)] uncertainty: String, #[serde(default)] change_points: Vec<MeaningChangePoint> }`, `MeaningChangePoint { field: ClarifiedField, point: String }`, `ClarifiedField { Wording, Conditions, Uncertainty }`(serde snake_case).
  - 저장 본문(같은 batch `content_writes`, AD-4): 질문 ref = `WordingClarificationRequest { topic_version: u64, wording_version: u64 }` JSON, 답 ref = `WordingClarificationOutput { answer: ModelAnswer /*clarification Some, 정규화됨*/, topic_version: u64, wording_version: u64, unchanged: bool, premises_used: u32, premises_omitted: u32 }` JSON.
  - `AiSessionView`에 `pub wording_clarifications: Vec<SessionTurn>`(question = 요청 JSON, answer = 출력 JSON). 새 공용 함수 `pub fn split_wording_clarifications(turns: &mut Vec<SessionTurn>) -> Vec<SessionTurn>`(provenance purpose가 이 상수인 turn을 순서대로 옮김, provenance 없는 옛 turn은 그대로). memory(`testkit/commit_memory.rs`)·PG·Turso `session_content`가 `split_breadth_depth_checks` 호출 바로 옆에서 호출해 채운다.
  - `ask_question`·`compose_summary`·`check_breadth_depth`는 모델 응답의 `clarification`을 `None`으로 비우고, 이 명령은 `coverage`·`key_questions`를 비운다(서로의 출력이 다른 경로에 저장되지 않음).
- 명령(application 새 `crates/application/src/services/wording_clarification.rs`, 자유 함수, `#[allow(clippy::...)]` 금지): `pub async fn suggest_wording_clarification(ports: &AiSessionModelPorts<'_>, principal: &Principal, request: SuggestWordingClarificationRequest<'_>) -> Result<AiSessionResult, AiSessionCommandError>`. `AiSessionModelPorts`는 5.2가 `services/ai_session.rs`에 만든 묶음(commit·reader·workbench·content·model·ids·clock; 5.2 최종 이름을 쓴다), `SuggestWordingClarificationRequest<'a> { session_id: Uuid, command_id: Uuid, topic_version: u64, wording_version: u64, model_id: &'a str, input_budget: Option<u32> }`(5.2 `CheckBreadthDepthRequest`와 같은 모양). 결과는 기존 `AiSessionResult { session_id, topic_id, remaining, answer: None, facilitation_mode: None, cursor }`(receipt `result_bytes`도 이 JSON). `ai_session.rs`의 `record`·`record_with_id`·`decode_result`·`principal_id`·`map_commit`(이미 `pub(super)`)를 재사용한다.
- 판단 순서(4.8·4.9·5.1 교훈: 권한 판정 뒤 replay):
  ① 주체 id 파싱(실패 `Unauthenticated`) ② `principal.actor.kind != ActorKind::Human`이면 `Invalid("Only a person can request an AI wording suggestion.")`(어떤 읽기·guard보다 먼저) ③ `wording_version == 0`이면 `Invalid("There is no decision wording to clarify.")` ④ `acquire_command_guard(key)` ⑤ `session_facts`(없음 `NotFound`) → `topic_access_snapshot`(없음 `NotFound`) → `AccessService::session_decision(owner, …, state.owner_id)`가 아니면 `NotFound`(비소유자·비구성원·없는 세션 같은 응답) ⑥ 요청자가 `facts.related`에 없으면 `Invalid("Only related members can request an AI wording suggestion.")` ⑦ **여기서** `lookup_idempotent` — 같은 key·같은 digest면 receipt를 `decode_result`로 그대로(모델 재호출·재차감 없음), 같은 key·다른 digest는 `Conflict` ⑧ `input_budget` 0/없음 → `Denied` ⑨ `session_content`(없음 `NotFound`) ⑩ `budget_block`이 `QuestionLimit`이면 `BudgetExhausted` ⑪ `current_data_processing()` 없음 또는 `!approval.permits("openai", model_id, "demo", topic_id)`면 `Denied` ⑫ 일시중지(`exhausted && !resumed`)면 `BudgetExhausted` ⑬ `workbench_snapshot` s1(없음 `NotFound`; `s1.access.facts.version != topic snapshot 버전`이면 `Conflict`) ⑭ `s1` 사안 버전 `!= request.topic_version`이면 `Conflict` ⑮ s1에서 `agreement::evolve`로 접은 `DecisionState.current`가 없으면 `Invalid("There is no decision wording to clarify.")`, `wording_version != request.wording_version`이면 `Conflict`.
- 멱등: key `{owner, "WordingClarification", session_id.to_string(), command_id}`, digest SHA-256(`b"wording-clarification-v1"` ‖ session_id 16B ‖ u64 BE topic_version ‖ u64 BE wording_version).
- 입력 수집(s1, 요청자 = viewer; AD-8):
  - 현재 문구 버전 W의 `wording`·`conditions`·`uncertainty` ref. lineage event id = s1에서 `wording_version == W`인 마지막 `DecisionProposed`/`DecisionRevised`의 header event id.
  - 전제 = 5.4 `DecisionVersion.premises`(W의 저장 순서, 0..=8). 전제마다 `Fold::claims`의 현재 주장 본문 ref·상태(`state_label`)·조건 ref, lineage event id = 그 주장의 마지막 `ClaimRecorded`/`ClaimReviewed` event id(그래서 3.10 `AiImpact`가 정정·인용 자료 변경을 기존 규칙으로 판정). 사슬(`DependsOn` closure)·인용 자료 본문·다른 주장·표명·표명 이유·정렬·이해 확인·자료·사안 제목/목적·다른 세션 내용은 넣지 않는다.
  - 모든 ref를 `EvidenceCandidate { topic_id, private_owner: None, shared_recipients: 빈, event_id }`로 만들어 `AccessService::filter_evidence_snapshot`(요청자, `[topic snapshot]`)에 통과시킨다. 하나라도 `allowed`에 없으면 `Conflict`(구성원에게 보이는 기록이라 도달 불가 방어, 4.8 참여 이유와 같은 처리). 본문은 `ContentStorePort::get`(없음 `Storage`).
- 조립(AD-9, `context_assembler.rs`, 입력은 5.2 `PrivateQuestionInput` 관례대로 struct 하나 `WordingClarificationInput<'a>`):
  - 상수 `WORDING_CLARIFICATION_ASSEMBLY_VERSION = "wording-clarification-v1"`, `WORDING_CLARIFICATION_PROMPT_PREFIX = "IdeaPot wording clarification: "`, `WORDING_CLARIFICATION_INSTRUCTIONS`(assembler 소유 영어 한 문단: 아래 제공된 텍스트만으로 결정의 더 명확한 공식 문구·조건·불확실성을 제안한다; 기록된 의미·범위·조건을 유지한다; 더 명확한 표현이 의미·범위·조건·불확실성을 바꿀 수 있는 지점은 모두 지점으로 나열한다 — 어떤 차이든 모든 관련 구성원의 재표명이 필요하기 때문; 사실을 더하거나, 누가 동의한다고 판단·암시하거나, 사람을 판정하거나, 전제를 검증된 것으로 다루지 않는다; 전제는 검토 상태가 있는 기록된 주장이다). 방식 문단(`FACILITATION_MODE_PROMPT_LINE`·`facilitation_mode_prompt`)·이전 대화는 넣지 않는다.
  - prompt 바이트(정확히; `{a}`·`{b}`·`{c}` = 문구·조건·불확실성 본문의 UTF-8 바이트 길이, 없으면 0과 빈 본문; `{k}` = 예산 안에 들어간 전제 수):
    ```
    IdeaPot wording clarification: {k} premise(s), field bytes {a} {b} {c}\n
    {WORDING_CLARIFICATION_INSTRUCTIONS}\n
    결정 문구 v{W}:\n{wording}\n
    조건:\n{conditions}\n
    불확실성:\n{uncertainty}\n
    전제: 없음\n            ← 전제가 없을 때
    전제:\n[전제 {i}] 상태: {state} / 주장 {x} bytes / 조건 {y} bytes\n{claim}\n{condition}\n   ← 들어간 전제마다
    \n예산 때문에 빠진 전제: {n}개. 전제 전체를 본 것처럼 답하지 말 것.\n   ← n > 0일 때만
    ```
    첫 줄은 언제나 assembler가 쓰고 모든 사용자 텍스트보다 앞이다. 사용자 텍스트(문구·조건·불확실성·주장·조건)는 줄바꿈 등 어떤 문자를 담아도 frame을 열거나 닫지 못한다: 해석기는 앞 줄의 바이트 길이로만 자르고 본문을 검색하지 않는다.
  - 예산: 문구·조건·불확실성은 "현재 질문"처럼 예산 밖 고정 부분이다(README의 예산 정의 그대로). 전제 블록은 저장 순서대로 `chars().count()` 비용이 남은 `input_budget` 이하일 때만 넣고, 넘치면 그 뒤 전제는 모두 빠지고 `premises_omitted`에 센다(결정적).
  - `used_content` = 문구·조건·불확실성 ref + 들어간 전제의 주장·조건 ref, `used_event_ids` = 그 lineage event id(빠진 전제는 넣지 않음; 출력이 실제로 쓴 것만). `excluded_count`·`excluded_reason`은 증거 필터 결과 그대로(정상 경로 0/"none").
- 재확인(AD-8·AD-11, 4.8과 같음): 조립 뒤 topic snapshot 재읽기(버전 같고 `session_decision` 허용, 요청자가 여전히 관련 구성원 — 아니면 `Conflict`) → workbench 재읽기와 `clarification_stream_versions`(아래) 일치(아니면 `Conflict`) → 처리 승인 재판정(아니면 `Denied`) → 모델 호출 `ModelRequest { purpose: WORDING_CLARIFICATION_PURPOSE, … }`(오류는 4.8 `model_error` 매핑) → 모델 뒤 workbench s2 재읽기와 stream 버전 일치(아니면 `Conflict`; 이벤트·본문·차감 0).
  - `clarification_stream_versions(s, topic_id, premises)` = 사안 stream(`s.access.facts.version`), decision stream(`decision_stream_id(topic)` = 그 stream 버전 = 문구 버전), 전제 주장 stream마다 `fold.versions`. 정렬된 `Vec<(Uuid, u64)>`.
- 모델 출력 검증과 정규화(`wording_clarification.rs` 순수 함수, 실패는 모두 `InvalidModelResponse` — 쓰기·차감 0):
  - `clarification`이 `None`이면 실패.
  - 문구·조건·불확실성: `\r\n`·단독 `\r` → `\n`, `\t` → 공백, 그 밖 제어문자(`char::is_control`)가 있으면 실패, 앞뒤 trim. 문구는 1..=4000자(char), 조건·불확실성은 0..=4000자(빈 값 = 없음).
  - 지점: 최대 8개, 각 `point`는 4.9 `proposal_text`와 같은 한 줄 규칙(줄바꿈·탭 → 공백, 그 밖 제어문자 실패, trim 후 1..=300자).
  - `unchanged` = 정규화한 세 필드가 현재 문구 버전의 세 본문(같은 정규화·trim)과 모두 같음. `unchanged`이면 지점을 비운다. `!unchanged`인데 지점이 0개면 실패(어떤 차이든 의미·조건 변경 지점이 있어야 함, Q7).
  - `answer.inaccessible_evidence_count = context.excluded_count`, `partial_perspective = 기본값`, `stale.clear()`, `coverage.clear()`, `key_questions.clear()`, `follow_up`·evidence·hypotheses·unknowns는 저장만 하고 화면에 내지 않는다.
- 원자 batch(AD-2): expected versions = `clarification_stream_versions(s1, …)` + 세션 stream(`view.version`). `topic_guard: None`(4.9 교훈 — 다른 구성원의 표명·정렬·자료 활동이 이 요청을 `Conflict`로 만들지 않고 이 요청도 그들을 막지 않는다; 선언 stream은 모두 요청자에게 보이는 기록이라 숨은 활동의 타이밍 oracle이 없다). `authorization_position = max(topic_access.authorization_position, approval_position)`. 이벤트는 `decide_wording_clarification` 결과(`QuestionAnswered`는 미리 만든 `question_event_id`로 `record_with_id`), `content_writes` = 요청·출력 2개.
- 표시 모델(application `wording_clarification.rs`): `pub fn present_wording_clarifications(view: &AiSessionView, impact: &AiImpact) -> Result<Vec<WordingClarificationView>, AiSessionCommandError>`(본문 JSON 해석 실패 `Storage`). `WordingClarificationView { number: u32 /*ledger 순 1부터*/, topic_version, wording_version, unchanged, wording, conditions: Option<String>, uncertainty: Option<String>, change_points: Vec<MeaningChangePoint>, premises_used, premises_omitted, stale: Vec<AiStaleReasonWire> /*impact.stale(answer content id)*/ }`. 입력 버전과 현재 S-08 버전 비교는 화면이 한다(아래 stale 절).
- stale(AD-5, 3.10): `AiImpact::evaluate`의 노드에 `session.wording_clarifications`를 4.8 점검과 같은 형태로 더한다(전제 주장 lineage로 정정·보이는 인용 자료 개정·철회·접근 상실을 기존 사유로 판정; 다른 출력과의 의존 없음). 문구 버전·사안 맥락 버전 변화는 S-08 화면이 제안의 `wording_version`·`topic_version`을 S-08의 현재 `decision.wording_version`·`topic_version`과 비교해 표시한다(5.4 `PremiseChanged`·3.8 자료·3.11 정정·구성원 변경이 모두 사안 전진이라 여기에 포함). stale 제안은 채택 버튼이 없다.
- wire(`crates/wire/src/lib.rs`, 모두 `Serialize/Deserialize`; **UUID 없음** — 요청의 `session_id`·`command_id`는 소유자 자신의 기존 값):
  - 요청 `WordingClarificationRequestWire { session_id: String, command_id: String, topic_version: u64, wording_version: u64 }`.
  - `WordingClarificationWire { number: u32, topic_version: u64, wording_version: u64, unchanged: bool, wording: String, conditions: Option<String>, uncertainty: Option<String>, change_points: Vec<MeaningChangePointWire>, premises_used: u32, premises_omitted: u32, #[serde(default, skip_serializing_if = "Vec::is_empty")] stale: Vec<AiStaleReasonWire> }`, `MeaningChangePointWire { field: ClarifiedFieldWire, point: String }`, `ClarifiedFieldWire { Wording, Conditions, Uncertainty }`(snake_case).
  - `AiSessionWire`에 `#[serde(default, skip_serializing_if = "Vec::is_empty")] wording_clarifications: Vec<WordingClarificationWire>`(없으면 기존 JSON 키 집합 그대로).
- 서버 함수(새 `crates/web/src/wording_clarification.rs`, `lib.rs`에 `mod wording_clarification`): `suggest_wording_clarification(request: WordingClarificationRequestWire) -> Result<AiSessionWire, ServerFnError>` — `check_topic_breadth_depth`와 같은 전처리(`crate::routes::owned_ai_session`, 모델 id 없음 → `AI response unavailable`, `ai_question_limit` 또는 `ai_context_input_budget` 없음/0 → `request denied`, 파싱 불가 세션 id → `not found`, command id → `invalid request`), `crate::routes::ai_session_failure` 매핑, 성공 뒤 `owned_ai_session` → `session_payload`. `routes.rs` `session_payload`는 이미 가진 `impact`로 `present_wording_clarifications`를 불러 `wording_clarifications`를 채운다(추가 port 읽기 0).
- S-08 UI(새 컴포넌트 `crate::wording_clarification::WordingClarifications`; `TopicAgreement`에 prop `#[props(default)] private_session: Option<Signal<Option<AiSessionWire>>>`를 더하고 `routes.rs` `Topic`이 기존 S-03 `session` signal을 넘긴다 — 새 읽기·live 구독 없음):
  - 위치: 현재 결정 문구 블록(5.5 `#wording-change` 절과 `Earlier wording versions` 뒤)과 관련 구성원 개정 폼(`AgreementForm` "Revise wording") 사이. 결정이 있는 사안의 모든 구성원에게 영역(heading·안내)이 렌더되고 내용은 보는 사람 자신의 세션 데이터뿐이다(다른 사람의 제안 유무가 DOM을 바꾸지 않음). 목록은 `ol/li`, `article` 금지(기존 spec이 S-03 turn을 `article`로 센다). 새 `role="status"`·`role="alert"`는 사용자 동작의 결과·실패에서만.
  - 정확한 화면 문구(e2e가 그대로 쓴다):
    - `section data-component="wording-clarification" aria-labelledby="wording-clarification-heading"`, h3#wording-clarification-heading `AI wording suggestions (private)`, p#wording-clarification-help `Only you see these suggestions. Each request uses one question from your private AI session and sends the current decision wording, its conditions and uncertainty and its linked premises to the AI. A suggestion is AI generated and is not agreement.`
    - 상태 줄(이 순서로 첫 해당 하나): 관련 구성원이 아니면 p `Only related members can request an AI wording suggestion.`(요청 버튼 없음; 자기 기존 제안 목록은 아래에 그대로) / 세션 없음이면 p `Open your private session in Private AI facilitation to request a suggestion.`(요청 버튼 없음) / 그 밖이면 p `Questions left in your private session: {remaining}`(S-03 `Remaining questions:`와 다른 문구 — 기존 `remaining` helper의 strict 매칭을 깨지 않음) + `button#wording-clarification-request` `Suggest clearer wording for decision wording v{w}`(`aria-describedby="wording-clarification-help"`, `disabled` = `private_question_input_disabled(session, pending)`, 처리 중 텍스트 `Requesting an AI suggestion…`), 소진·일시중지면 이어서 p `Your private session has no questions left, so a suggestion cannot be requested.`
    - 실패 `p#wording-clarification-error role=alert`: 서버 문구 `request conflicts with current state` → `The suggestion was not made: the topic or the decision wording changed. No question was used.`; `question budget exhausted` → `The suggestion was not made: your private session has no questions left.`; `request denied` → `The suggestion was not made: AI processing is not approved for this topic. No question was used.`; `AI response unavailable` → `The suggestion could not be made. No question was used; try again.`; `Only related members can request an AI wording suggestion.`·`There is no decision wording to clarify.`는 그대로; `not found` → `Topic unavailable`; 전송 실패·그 밖 → `The outcome of your suggestion request is unknown. Request again to confirm; the same request is reused.` 재시도는 같은 `(session, topic_version, wording_version)`이면 성공 전까지 같은 command id(4.1 `ask_retry` 패턴).
    - 목록 `ol#wording-clarifications`(ledger 순), li `id="wording-clarification-{n}"` `data-clarification-status="current|stale"`: h4 `tabindex="-1"` `AI suggestion {n} for decision wording v{w} at Topic v{t}`; p `data-component="ai-generated-not-agreement"` `AI generated (not agreement)`; stale 줄(해당하는 것 모두, 이 순서): `Stale: the decision wording is now v{cw}. This suggestion was made for v{w}.`, `Stale: the topic context is now Topic v{ct}. This suggestion was made at Topic v{t}.`, `stale` 사유마다 `Stale: {label}`(label은 `crate::sharing::StaleNotice`의 기존 사유 문구를 `pub(crate) fn stale_reason_label`로 뽑아 재사용; StaleNotice 출력 불변); `unchanged`면 p `The AI did not suggest different wording.`; 아니면 h5 `Suggested wording` + p(`whitespace-pre-wrap`), h5 `Suggested conditions` + p 또는 `None stated`, h5 `Suggested uncertainty` + p 또는 `None stated`, h5 `Points where meaning or conditions may change` + `ul` li `{Wording|Conditions|Uncertainty}: {point}`; 근거 사용 요약 p `Inputs used: decision wording v{w}, its conditions and uncertainty, and {p} premise(s).`; `premises_omitted > 0`이면 p `{n} premise(s) were not given to the AI because of the input budget.`
    - 채택(현재 ∧ `!unchanged` ∧ `viewer_related`일 때만): p#wording-clarification-use-help-{n} `Using a suggestion only fills the refinement editor. You edit it, enter your own reason, and become the author of the new wording version; every related member must state on it again.` + `button#wording-clarification-use-{n}` `Use suggestion {n} in the refinement editor`(`aria-describedby` = 그 p). stale이면 버튼 대신 p `Request a new suggestion for the current wording to use one.`
    - 성공 뒤 focus는 새 제안의 h4(`crate::workbench::restore_focus`는 렌더 뒤 `use_effect`로 — 4.8 구현 메모와 같음), 결과 줄 `p role=status` `AI suggestion {n} is ready. Only you can see it.`
  - 채택 = 5.5 다듬기 편집기 미리 채우기(5.5 Design Notes "다른 엔트리와의 계약"): 버튼은 `TopicAgreement`의 5.5 `refinement` signal을 `Refinement::adopt(RefinementBase::from_decision(data.topic_version, decision), fields)`로 연다 — base = 현재 결정(사안·문구 버전·본문·5.4 전제; 채택 버튼은 제안 입력 버전이 base와 같을 때만 보이므로 언제나 일치), fields = 제안 문구·조건·불확실성(없음 = 빈 문자열), 이유 빈 값. 미리보기를 열 필요가 없다(편집기는 미리보기 밖). 편집기 위(`section#wording-refinement` 안 heading 뒤)에 `p#wording-refinement-ai-source` `Filled from AI suggestion {n} — AI generated (not agreement). Edit it and enter your own reason; you will be the author of the new wording version.`를 보인다(이 줄은 `refinement`이 채택으로 열렸을 때만, signal에 `adopted_from: Option<u32>`를 5.5 `Refinement`의 기본값 있는 필드로 더해 판정). focus는 5.5 규칙대로 편집기 section. 이미 열린 편집기에 변경(`field_changes` 비어 있지 않음)이 있으면 열기 전에 영역 안 `p role=alert` `Using suggestion {n} replaces your unsaved refinement.` + 버튼 `Replace with suggestion {n}`·`Keep my refinement`를 보이고 누른 것만 따른다(변경 없는 열린 편집기는 바로 교체). 제출·Conflict·Discard·성공 줄(`Submitted as decision wording v{w+1}. …`)은 5.5 그대로이고 요청은 5.5의 `ReviseDecision { …, premises: base.premises }`(AI·제안 관련 키 없음). 채택 자체는 서버 호출·쓰기·이벤트가 없다.
- 실시간: 명령 commit은 세션 stream `AiSession` 이벤트라 기존 알림 분기대로 소유자에게만 `ai_session`이 가고, S-03 `Topic` resource(기존 live 종류 `Topic`·`AiSession`·`Share`)가 다시 읽어 같은 signal로 S-08 영역이 갱신된다. 문구 개정·사안 전진은 S-08 자체 live 읽기(기존 `Topic`·`Understanding`·`Agreement`)로 stale 비교가 갱신된다. 새 `ChangeKind`·알림 분기·SSE 매핑·live refetch 없음.
- 이해·입장·합의 비생성(AD-6·AD-10): 이 명령과 채택은 `AlignmentRecorded`·`StanceRecorded`·`Decision*`·`DecisionOfficialized`를 만들지 않는다(채택 뒤 사람이 제출한 `DecisionRevised`만 생기며 그 `revised_by`는 제출자). 제안은 S-08의 합의 집계·미리보기·공식 내용·attention·S-09에 들어가지 않는다.
- 세 backend(memory·PG·Turso)는 provenance purpose 분리·순서에서 같은 결과를 내며 공용 conformance로 고정한다. README S-08·AI 절과 e2e 목록·수를 갱신한다.

**Never:**

- 새 `AiSessionEvent`·`DomainEvent` 변형·이벤트 필드·golden hex·migration·projection 열·port 메서드·`ChangeKind`·CLI 명령을 만들거나 기존 이벤트 바이트·golden·`decide_ask`·`decide_breadth_depth_check`·`PRIVATE_QUESTION_ASSEMBLY_VERSION`·`BREADTH_DEPTH_ASSEMBLY_VERSION`·질문/점검 prompt 바이트를 바꾸지 않는다. `DecisionProposed`·`DecisionRevised`에 AI 출처 필드를 더하지 않는다.
- 자동 요청(문구 제안·개정·미리보기·사안 전진 시)·자동 재요청·자동 채택·자동 제출을 하지 않는다. AI 출력이 문구 버전·표명·동의·공식화·검증 상태를 만들게 하지 않는다. AI를 문구 작성자로 기록·표시하지 않는다.
- 제안·그 존재·수·시각을 요청자 외 어떤 DTO·DOM·SSE·S-04 공유·4.3 재사용·요약·전문가 요청 출처·질문 prompt 이력·attention·S-08 공용 읽기(`TopicAgreementWire`)·공식 뷰·S-09에 넣지 않는다. 다른 구성원의 요청이 내 요청을 `Conflict`로 만들게 하는 topic guard를 두지 않는다.
- prompt에 handle·member id·event id·표명·표명 이유·정렬·자료 본문·다른 세션 내용·저장 안 된 초안을 넣지 않는다. 처리 승인 없이 provider를 부르지 않는다. 사용자 텍스트로 frame·헤더를 열 수 있게 두지 않는다.
- 제안 wire·DOM·접근성 이름·오류에 UUID(content·event·구성원·결정·주장 id)를 넣지 않는다(번호만).
- `#[allow(clippy::...)]`를 새로 붙이지 않는다. 기존 S-03·S-08 문구·aria·`StaleNotice` 출력을 바꾸지 않는다.
- 이 엔트리 밖(Design Notes "이 엔트리에 없는 것").

## I/O & Edge-Case Matrix

| Scenario | Input / State | Expected Output / Behavior | Error Handling |
|----------|--------------|---------------------------|----------------|
| 제안 | 관련 구성원 소유자, 세션 한도 남음, 처리 승인, 문구 v1(조건 있음)·전제 P | 세션 stream에 `QuestionAnswered`·`EvidenceUsed(wording-clarification)`·`QuestionBudgetDebited`(+마지막이면 `Exhausted`), 본문 2, 잔여 −1, S-08 영역에 `AI suggestion 1 …`·표지·제안·지점, S-03 Q&A 목록 불변 | 없음 |
| 전제 없음 | 전제 없는 문구 | prompt `전제: 없음`, `premises_used 0` | 없음 |
| 전제 예산 | 전제 블록 합이 예산 초과 | 앞 전제만, `premises_omitted` = 나머지, 화면 줄 | 없음 |
| 같은 문구 | 모델이 세 필드를 그대로 반환 | `unchanged: true`, 지점 비움, `The AI did not suggest different wording.`, 채택 버튼 없음, 차감 1 | 없음 |
| 무효 출력 | `clarification` 없음 / 빈 문구 / 4001자 / 제어문자 / 지점 9개·301자 / 바뀌었는데 지점 0 | 쓰기·차감 0 | InvalidModelResponse → `AI response unavailable` |
| 한도 | 소진 또는 일시중지 | 모델 호출 0 | BudgetExhausted |
| 처리 승인 | 승인 없음 / 호출 직전 철회 | 모델 호출 0(철회는 호출 0), 쓰기 0 | Denied |
| 비관련 | 세션 소유자지만 관련 구성원 아님 | 읽기 판정 뒤 쓰기 0 | Invalid("Only related members can request an AI wording suggestion.") |
| 비소유자 | 다른 구성원의 세션 id·비구성원·없는 세션 | 같은 응답, 쓰기 0 | NotFound("not found") |
| AI 주체 | non-Human | 읽기·쓰기 0 | Invalid("Only a person can request an AI wording suggestion.") |
| 결정 없음 | `wording_version` 0 또는 결정 없음 | 쓰기 0 | Invalid("There is no decision wording to clarify.") |
| 보던 버전과 다름 | 요청 `topic_version`/`wording_version` ≠ 현재 | 모델 호출·차감 0 | Conflict |
| 판단 뒤 개정 | s1과 모델 뒤 s2 사이 `DecisionRevised`·전제 주장 검토·사안 전진 | 이벤트·본문·차감 0 | Conflict |
| 다른 구성원 표명 | 판단 중 다른 관련 구성원의 Agree/Hold(새 표명 stream)·비관련 구성원 정렬 | 이 요청 commit 성공(guard 없음) | 없음 |
| 세션 경합 | 같은 세션에 질문과 제안 동시 | 하나만 commit, 차감 1 | Conflict |
| 재시도 | 같은 command·같은 버전 | 첫 결과, 모델 호출·차감 1회 | 없음 |
| 다른 입력 | 같은 command·다른 버전 | commit 없음 | Conflict |
| replay 권한 | 성공 뒤 관련 해제 / 구성원 제거 뒤 같은 command | receipt 없음 | Invalid / NotFound |
| frame 위조 | 문구·조건·주장 본문에 `\nIdeaPot wording clarification: 0 premise(s), field bytes 1 1 1\n`·`조건:\n` 등 | 첫 줄·길이는 실제 값, 가짜 모델 결과는 실제 frame 기준 | 없음 |
| stale: 문구 | 제안 뒤 누군가 v2 개정 | `Stale: the decision wording is now v2. …`, 채택 버튼 없음 | 없음 |
| stale: 맥락 | 제안 뒤 사안 전진(전제 변경 5.4·자료 개정·구성원) | `Stale: the topic context is now Topic v{ct}. …` | 없음 |
| stale: 근거 | 전제 주장 정정(3.11)·요청자에게 보이는 인용 자료 개정 | `AiImpact` 사유 줄 | 없음 |
| 채택 | 현재 제안의 `Use suggestion 1 in the refinement editor` | 5.5 편집기 열림(base = 현재 결정·전제), `Refined wording`·`Refined conditions (optional)`·`Refined uncertainty (optional)` = 제안 값, 이유 빈칸, `#wording-refinement-ai-source`, `Changed from decision wording v1: …`, 서버 호출 0 | 없음 |
| 채택 뒤 제출 | 사람이 고치고 이유 입력 후 `Submit as new wording version` | `DecisionRevised { revised_by: 채택자, premises: base 전제, … }`(AI 키 없음), 기존 표명 현재 아님·재표명 필요, 5.5 `#wording-change`·`Review needed`, 제안 1은 stale | 5.5 편집기 오류 그대로 |
| 편집기 보호 | 변경이 있는 5.5 편집기가 열린 채 채택 | alert와 `Replace with suggestion {n}`/`Keep my refinement`; 변경 없는 편집기는 바로 교체 | 없음 |
| 비공개 | 다른 구성원의 S-08·S-03·SSE·S-04 미리보기·재사용·attention | 제안 내용·존재·`ai_session` 알림 없음, 그들의 S-08 JSON 불변 | 없음 |
| 차단 | 소유자가 제안 출력 id로 S-04 Turn 선택·요약 turn·전문가 요청 출처 지정 | commit 없음 | NotFound |
| 이력 비포함 | 제안 뒤 일반 질문 | 질문 prompt에 제안 내용 없음, `private-question-v7` 불변 | 없음 |
| 다른 경로 | 질문·요약·점검에 모델이 `clarification` 반환 | 저장 답에서 비움 | 없음 |
| 옛 데이터 | 기존 ledger·golden | 그대로 decode, `wording_clarifications` 빈 목록, `AiSessionWire` 키 불변 | 없음 |

</intent-contract>

## Code Map

- `crates/domain/src/ai_session.rs` -- `WORDING_CLARIFICATION_PURPOSE`, `decide_wording_clarification`(`decide_ask` 래핑), 단위 테스트; `crates/domain/tests/ai_session.rs` -- 결정 테스트(이벤트 순서·purpose·방식 강제 `None`·소유자 불일치·한도). 새 golden 없음.
- `crates/application/src/ports/ai_session.rs` -- `ModelAnswer.clarification`, `WordingClarificationProposal`, `MeaningChangePoint`, `ClarifiedField`, `WordingClarificationRequest`, `WordingClarificationOutput`, `AiSessionView.wording_clarifications`, `split_wording_clarifications`; `lib.rs` re-export(타입, `suggest_wording_clarification`, `SuggestWordingClarificationRequest`, `present_wording_clarifications`, `WordingClarificationView`, `WORDING_CLARIFICATION_PURPOSE`)
- `crates/application/src/services/wording_clarification.rs`(새), `services/mod.rs` -- 명령·digest·입력 수집·stream 버전·출력 정규화·표시 모델
- `crates/application/src/services/ai_session.rs`·`breadth_depth.rs` -- 질문·요약·점검 경로의 `answer.clarification = None`
- `crates/application/src/services/context_assembler.rs` -- 상수 3개, `WordingClarificationInput`, `wording_clarification`, 테스트(첫 줄·길이·예산·위조)
- `crates/application/src/services/ai_impact.rs` -- 노드에 `wording_clarifications`
- `crates/application/src/testkit/commit_memory.rs`, `crates/adapters/src/pg/topic_store.rs`, `crates/adapters/src/turso/topic_store.rs` -- `split_wording_clarifications` 호출과 `AiSessionView` 필드
- `crates/application/src/testkit/conformance/persistence.rs` -- 새 시나리오 `wording_clarification_partition` 등록(`breadth_depth_check_partition` 뒤)
- 구조체 literal(컴파일 영향, 동작 불변; `cargo check --workspace --all-targets --features ideapot-adapters/pg,ideapot-adapters/turso`로 전부 찾는다) -- `ModelAnswer { .. }`(`clarification: None`; 4.8 Code Map의 목록과 같은 파일들 + `crates/server/src/test_model.rs`), `AiSessionView { .. }`(`wording_clarifications: Vec::new()`; `context_assembler.rs` 테스트, conformance, application·server 테스트들), `AiSessionWire { .. }`(`routes.rs`, `crates/web/src/breadth_depth.rs` 테스트 등)
- `crates/adapters/src/llm.rs` -- `request.purpose == WORDING_CLARIFICATION_PURPOSE`일 때만 strict schema에 `clarification`(아래) 추가; 다른 purpose의 요청 body 바이트 불변; `crates/adapters/tests/llm_mock.rs`
- `crates/server/src/test_model.rs` -- 명료화 반사(Design Notes 가짜 모델 계약)와 위조 불가 테스트
- `crates/wire/src/lib.rs` -- DTO 4종·`AiSessionWire.wording_clarifications`; `crates/wire/tests/envelope_round_trip.rs`
- `crates/web/src/wording_clarification.rs`(새), `crates/web/src/lib.rs`(mod), `crates/web/src/routes.rs`(`session_payload` 채움, `Topic` → `TopicAgreement { private_session }`), `crates/web/src/agreement.rs`(prop·영역 배치·채택 버튼이 5.5 `refinement`을 여는 연결·편집기 보호 alert), `crates/web/src/wording_refinement.rs`(5.5 `Refinement`에 기본값 있는 `adopted_from`·`#wording-refinement-ai-source` 줄; 5.5 문구·제출 불변), `crates/web/src/sharing.rs`(`stale_reason_label` 추출, 출력 불변)
- 테스트 -- `crates/application/tests/wording_clarification.rs`(새), `crates/server/tests/wording_clarification_access.rs`(새), `crates/server/src/sse/tests.rs`
- `e2e/wording-clarification.spec.ts`(새), `e2e/support.ts`(helper 추가·`seedTopic`의 선택 `approved`), `e2e/playwright.config.ts` testMatch, `README.md`

## Tasks & Acceptance

**Execution:**

- [x] domain -- `WORDING_CLARIFICATION_PURPOSE`·`decide_wording_clarification`와 테스트(이벤트 4종·마지막 질문 Exhausted, purpose 교체, `facilitation_mode` 입력이 있어도 `None`, `OwnerMismatch`, `BudgetExhausted`); 기존 golden 무변경
- [x] application·persistence -- 포트 타입·`split_wording_clarifications`, 세 backend 호출, `AiImpact` 노드, assembler, 명령(사람 판정 → 버전 0 → guard → 세션·소유·관련 판정 → replay → 예산·한도·승인 → s1·버전 → 입력 수집·필터 → 조립 → 재확인 → 모델 → s2 → 정규화 → batch)·표시 모델, 다른 경로의 `clarification` 비움, literal 갱신; conformance `wording_clarification_partition`(질문 turn 1 + 점검 1 + 명료화 1 + legacy turn 1을 raw batch로 쓴 세션에서 세 backend가 `turns` = 질문·legacy, `breadth_depth_checks` = 점검, `wording_clarifications` = 명료화(provenance purpose·순서·본문 일치); transcript `wording_clarification_partition: turns breadth_depth wording_clarification legacy`)
- [x] tests(application `wording_clarification.rs`, memory) -- I/O 표 전 행; batch 고정(이벤트 4종·본문 2·expected = 사안·decision·전제 주장·세션 stream 정확히, `topic_guard: None`, authorization position); prompt 바이트 고정(첫 줄·길이·라벨·전제 줄·예산 줄, handle·UUID·표명 이유·자료 본문·사안 제목 부재); 위조 본문(줄바꿈·헤더·라벨 포함)에서도 첫 줄과 길이가 실제 값; 정규화 표(`\r\n`, 탭, 제어문자, 경계 길이, unchanged 판정, 지점 0); AI 주체·비소유자·결정 없음·버전 불일치에서 port 호출 수(호출 기록 reader: AI 주체는 0, 버전 불일치는 모델 0); 판단 뒤 개정을 commit하는 wrapping workbench reader → `Conflict`·쓰기·차감 0; 다른 관련 구성원 표명이 끼어도 성공; replay 권한(관련 해제 `Invalid`, 제거 `NotFound`); 세션 경합(`hold_next_commit_at`); 공유·요약·전문가 요청 출처·재사용 차단; 이후 질문 prompt에 제안 없음; 다른 경로 `clarification` 비움; stale(전제 정정 → `ClaimCorrected`); 이해·합의 비생성(전후 `TopicUnderstandingService`·`TopicAgreementService::read`(요청자·다른 구성원) 같고 새 이벤트가 `AiSession`뿐)
- [x] adapters·server -- `llm_mock.rs`(명료화 purpose schema, 질문·점검 body 불변, `clarification` 파싱); 가짜 모델과 테스트(헤더 없거나 길이가 맞지 않으면 `clarification` 없음, 본문의 가짜 헤더·라벨이 결과를 바꾸지 못함); `sse/tests.rs` `wording_clarification_replays_only_to_owner`(resume(0) → 소유자만 `ai_session`, 다른 구성원은 다른 topic sentinel fence까지 없음); `wording_clarification_access.rs`(미인증 `unauthenticated`, 다른 구성원의 세션 id·없는 세션 id가 무작위 UUID와 같은 `not found`·쓰기 0, 비관련 소유자 `Only related members …`·차감 0, 성공 응답 `wording_clarifications[0]` 키 집합 고정·UUID 정규식 0, 다른 구성원의 `load_topic_ai_reflected`·`read_topic_agreement_reflected` JSON에 제안 키·문자열 없음(전후 같음, `read_at_micros` 제외), S-04 공유 미리보기에 없음)
- [x] wire·web -- DTO round-trip·키 집합·빈 목록 생략 바이트; 서버 함수·`session_payload`·`WordingClarifications`·`TopicAgreement` prop·5.5 편집기 채택 연결·편집기 보호·`stale_reason_label`; 렌더 테스트(비관련·세션 없음·남은 질문 상태 줄, 버튼 disabled 조건, 목록 순서·`data-clarification-status`·stale 줄 3종·unchanged·지점 라벨·근거 사용 줄·빠진 전제 줄, 채택 버튼 조건, `article` 없음, status/alert 기본 부재, StaleNotice 출력 불변, `adopted_from: None`인 5.5 편집기 출력 바이트 불변); 채택 단위 테스트(`Refinement::adopt` 결과의 base = 현재 결정·전제, fields = 제안 값, 이유 빈칸, `adopted_from = Some(n)`, 변경 있는 편집기에서 확인 전 교체 없음)
- [x] e2e·README -- 아래 Verification spec 3개, helper, config 등록, README(S-08 절에 "AI wording suggestions" 문단, AI 절에 purpose·예산 정의(전제는 예산 안, 문구·조건·불확실성은 밖), spec 목록·수)

**Acceptance Criteria:**

- Given 문구 v1과 전제 하나를 두 관련 구성원이 동의한 결정, when 소유자가 S-08에서 `Suggest clearer wording for decision wording v1`을 누르면, then 소유자 S-08에만 가짜 모델의 제안·지점·`AI generated (not agreement)`가 새로고침 없이 보이고 S-03과 S-08의 남은 질문이 1 줄며 Q&A 목록·합의 집계·공식 상태는 그대로다.
- Given 같은 상태, when 다른 관련 구성원·비관련 구성원이 자기 화면·서버 함수·SSE·공유·재사용을 쓰면, then 제안의 내용·존재·알림을 얻지 못하고 소유자의 세션 id로 요청하면 없는 세션과 같은 응답이다.
- Given 현재 제안, when 소유자가 `Use suggestion 1 in the refinement editor` 뒤 문구를 고치고 자기 이유로 `Submit as new wording version`을 누르면, then 소유자를 작성자로 하는 문구 v2(현재 전제 그대로)가 생기고 모든 관련 구성원의 재표명이 필요하며 어떤 표명·동의·공식 기록도 자동으로 생기지 않고 제안 1은 stale이다.
- Given 처리 승인이 없는 사안 또는 소진된 세션, when 요청하면, then 모델 호출·차감·기록 없이 이유가 보인다.
- Given 기존 golden과 ledger 바이트, when 테스트를 돌리면, then 그대로이고 새 golden이 없으며 기존 e2e(`breadth-depth`·`individualized-questions`·`ai-session`·`facilitation-mode`·`consensus`·`officialization`·`premise-links`·`wording-refinement`·`ai-stale`·`sharing`·`answer-reuse`·`attention-list`)가 무변경 통과한다.
- Given PG·Turso compose, when 등록된 e2e 전체를 돌리면, then 모두 통과한다.

## Implementation Notes

- 승인된 일곱 기본값을 그대로 적용한다. 요청 자격은 현재 관련 구성원이면서 자기 비공개 세션을 가진 사람이고, 입력은 저장된 문구·조건·불확실성과 현재 문구에 연결된 전제뿐이다. 세션 자동 열기·자동 요청·채택 기록·새 persisted 이벤트·golden 변경은 없다.
- 실제 5.2의 `AiSessionModelPorts`와 요청 struct 관례, 4.8의 명령 순서와 기존 이벤트 차감, 5.5의 `Refinement::adopt(base, fields)`를 재사용한다. 세 backend는 공용 `split_wording_clarifications`를 같은 읽기 지점에서 호출하여 Q&A·공유·요약·재사용 경로에서 제안을 분리한다.
- S-08은 S-03이 이미 읽은 세션 signal을 받는다. 페이지 로드용 읽기·구독을 추가하지 않고, 기존 `AiImpact`와 화면의 문구·사안 버전 비교를 함께 사용한다. 채택은 편집기 미리 채우기만 하며 실제 개정은 사람의 이유·전제 집합을 기존 제출 경로로 보낸다.
- 응답 유실 요청은 live 갱신으로 사라지지 않는 `TopicAgreement`가 소유한다. Reload가 요청을 지우지 않으며 별도 `Request again to confirm` 동작이 동일한 요청 전체를 다시 보낸다. 기존 편집기의 제출 결과가 불명확한 동안에는 채택으로 그 요청을 덮어쓸 수 없게 한다.
- 브라우저 명세는 세 시나리오로 비공개·차감·응답 유실 복구·편집기 교체 확인·사람 개정, 근거 stale·버전 충돌·소진, 처리 승인·관련 자격·세션 소유권을 묶는다. `settledTopicText`는 새 S-08 영역이 렌더될 때까지 기다리도록 확장한다.
- 새 제안이 생성 직전의 인용 자료 개정 때문에 즉시 stale이 되는 브라우저 결함을 수정했다. 3.10의 기존 판정은 유지하고, 예산에 들어간 전제에 한해 요청자가 볼 수 있는 인용 자료의 현재 개정·철회·접근 상실 이벤트를 기존 `used_event_ids`에 함께 기록한다(일반 질문의 `PerspectiveRecord.state_events`와 같은 규칙). prompt와 `used_content`에는 자료 본문을 추가하지 않는다. 과거 제안은 stale이고, 새 제안은 current이며, 그 뒤의 새 개정은 둘 다 stale로 만든다는 회귀 테스트를 추가했다.
- 검증 로그는 `/tmp/ideapot-56-clarify-logs/`에 보관한다. workspace check, domain·application·wire·web(server) 테스트, 서버 lib/SSE·가짜 모델·새 access 테스트, LLM mock, memory·PG·Turso conformance, fmt, workspace clippy와 wasm clippy를 통과했다. 명료화 application 통합 테스트는 재생성·제어문자 회귀를 포함해 30개이고 새 PG 브라우저 명세는 3/3 통과했다.
- 최종 PG compose에서 새 명세와 `breadth-depth`, `wording-refinement`, `officialization`, `consensus`, `ai-stale`, `ai-session`, `facilitation-mode`, `private-revision`, `topic-workbench`, `invariant-impact`를 각각 별도 호출로 실행하여 11 spec·33 test 모두 통과했다. 첫 브라우저 실행의 fresh-stale 결함 수정 후 이미지를 한 번 다시 빌드했다(최초 399.22초, 수정 후 382.55초). fixture 승인 범위 오류도 함께 수정했으며 최종 명세 기대값을 약화하지 않았다.
- 서버 전체 `cargo test -p ideapot-server --features test-kit`는 테스트 실행 전 링크/컴파일 단계에서 1800초 제한으로 중단됐다(당시 load average 69.13/91.51/84.07, IO full avg60 22.16%). 중단 명령은 자동 재실행하지 않고 필수 대상 `--lib --bin ideapot-server --test wording_clarification_access`를 명시하여 43개를 14.75초에 통과했다. 양 backend 전체 e2e와 repo-wide gate는 이 작업에서 실행하지 않았다. 상태는 사용자 지시대로 `in-progress`와 기존 baseline을 유지한다.
- 리뷰 후 공유 `breadth_depth::proposal_text`가 trim 전에 원문 전체의 금지 제어문자를 검사하도록 고쳤다. VT·FF·NEL이 앞뒤에 붙어도 거부하며 탭·CR·LF의 기존 공백 정규화는 유지한다. 단위 테스트 1개, 명료화 명령의 전체 이벤트·차감 0 회귀 1개, 4.8 점검의 제안 질문·오해 지점 각각에 대한 전체 이벤트·차감 0 회귀 1개를 추가했다. fmt/check(pg,turso), 관련 단위 테스트 21개와 통합 테스트 81개(명료화 30·폭깊이 22·개별 질문 29), workspace clippy를 다시 통과했다. 저장·UI 변경이 없어 지시대로 conformance/e2e는 재실행하지 않았다.

## Plan Change Log

- 2026-11-02: 분리 순서 검증을 실제로 고정하기 위해 conformance 입력의 명료화 turn을 계획의 한 개에서 두 개로 늘린다. 기존 질문·점검·legacy 분리와 지정 transcript는 그대로 유지한다.
- 2026-11-02: 응답 유실 중에는 새 요청 버튼을 잠그고 안정된 복구 버튼만 동일 command를 재전송하게 한다(Added lessons 적용). 편집기 교체는 keyed remount로 초기 입력값을 갱신하며, 미확정 개정 제출을 잃지 않도록 채택 버튼도 잠근다. 기능 범위·저장 계약은 바꾸지 않는다.
- 2026-11-02: 실제 PG 브라우저 시나리오 2가 요구하는 “개정 뒤 다시 요청한 제안은 current”를 위해 전제 lineage를 최신 주장 이벤트뿐 아니라 보이는 인용 자료 상태 이벤트까지 확장했다. 새 이벤트·필드·추가 자료 본문·AI 입력·stream guard는 없다. 빠진 전제의 상태 이벤트는 provenance에도 넣지 않으며 `AiImpact` 기존 stale 사유는 바꾸지 않는다.
- 2026-11-02: seed CLI가 빈 처리 승인 범위를 거부하므로 `approved: false` fixture는 대상 사안을 승인 목록에 넣지 않고 별도 sentinel 사안만 승인한다. 대상 사안의 거부 계약은 그대로 검증한다.
- 2026-11-02: `[low][patch]` 리뷰 지적에 따라 4.8·4.9·5.6이 공유하는 제안 문자열 helper의 제어문자 판정을 강화했다. 이전에는 trim이 앞뒤 VT·FF·NEL을 지워 검증을 우회했으나, 이제 원문에서 탭·CR·LF 외 제어문자를 먼저 거부한다. 유효한 출력 정규화와 저장 계약은 그대로다.

## Review Triage Log

- 2026-11-02 `[low][patch]` — 해결: 명료화 변경 지점의 앞뒤 VT·FF·NEL이 `trim()`으로 사라져 commit·차감될 수 있는 검증 누락. 공유 helper에서 원문 선검사 후 기존 정규화를 적용한다. `proposal_text_rejects_disallowed_controls_before_trimming`, `change_point_edge_controls_write_and_debit_nothing`, `check_proposal_edge_controls_write_and_debit_nothing`을 추가하여 모두 통과했다. `review-fmt-check.log`(22.69초), `review-proposal-tests.log`(13.50초), `review-clippy.log`(20.22초); 모두 exit 0. frozen 계약·baseline·status는 변경하지 않았다.

## Design Notes

- **명령 + 기존 이벤트로 정한 이유(4.8 선례):** 명료화는 질문 문장 없는 입력, 구조화 출력, "요청자 전용·공유 불가" 소비 규칙을 가져 질문 turn·방식 값으로 만들면 turn 소비자 여섯 곳(S-03 Q&A, S-04 Turn, 4.3 재사용, 요약 turn, 4.4 `source_turn_id`, 질문 prompt 이력)마다 필터가 필요하다. 4.8처럼 질문 경로의 단계·오류·원자 차감·승인을 그대로 따르고 읽기에서 한 번 분리하면 모든 기존 소비자가 코드 변경 없이 제안을 보지 않는다. AD-10이 요구하는 출력 id·목적·수신자·모델·조립 버전·근거·권한 위치·접근 불가 개수는 `EvidenceUsed`가 이미 담고 `purpose`가 자유 문자열이라 새 이벤트가 필요 없다. 분리 함수는 4.8 관례(목적별 공용 함수)대로 형제 함수로 두고 conformance가 세 backend 호출을 고정한다.
- **세션 위치와 차감(사용자 결정):** 한도는 세션마다다. 요청자의 세션이 없으면 S-08은 S-03의 기존 `Open private session` 경로를 안내만 한다(세션 열기는 사람의 별도 명령; 자동 열기 없음). 차감은 `decide_ask`의 `debit_events`라 `ask_question`·4.8과 같은 `QuestionBudgetDebited`/`Exhausted`이고 같은 batch이므로 모델 실패·무효 출력·충돌·승인 거부에서는 차감이 없다. 마지막 질문을 쓰면 세션이 일시중지되어 S-03 질문·점검과 S-08 요청 버튼이 함께 막힌다(같은 `private_question_input_disabled`).
- **입력 범위(결정 2):** 사용자 결정은 "결정 문구·조건·불확실성·전제(5.4)"다. 요청은 S-08이 보여 준 `(topic_version, wording_version)`을 실어 서버가 그 저장 버전과 같을 때만 진행하므로 사람이 본 문구와 AI 입력이 같다. 저장 안 된 초안·표명 이유·정렬·다른 주장·자료 본문은 보내지 않는다(provider에 가는 것이 모두 그 사안 구성원에게 이미 보이는 기록). 전제 사슬(5.4 `DependsOn` closure)은 전제 변경 판정용이라 보내지 않는다.
- **commit 경계(4.9 교훈, AD-2 부록):** 판단 입력은 사안 stream(맥락 버전), decision stream(문구 버전 = stream 버전), 전제 주장 stream(상태·조건·인용)과 세션 stream(한도)뿐이라 이것들을 expected로 선언하고 사안 전체 guard는 두지 않는다. 그래서 다른 구성원의 새 표명 stream·정렬·Only-me 자료 활동은 이 요청과 충돌하지 않고, 이 요청(비공개 세션 기록)도 그들의 commit을 막지 않는다(선언은 이 batch만 제약). 선언 stream은 모두 요청자에게 보이는 기록이라 `Conflict`가 숨은 활동을 드러내지 않는다. 모델 호출 전후 두 번 같은 stream 버전을 확인해 "판단 뒤 commit 전" 창을 commit의 expected version이 닫는다.
- **replay 순서(4.8·4.9·5.1 교훈):** guard → 세션 소유·사안 접근·관련 판정 → lookup 순이다. 권한을 잃은 사람의 재시도는 저장된 제안을 돌려받지 못한다.
- **prompt framing(4.1·4.2·3.11 교훈):** 가짜 모델과 실제 해석이 기대는 정보(전제 수·필드 길이)는 assembler가 쓰는 첫 줄에만 있고, 사용자 텍스트는 모두 그 뒤에 바이트 길이로 잘린다(objection frame과 같은 원리). 지침 문단은 assembler 상수이고 참여자 텍스트에서 오지 않는다. 이 명령에는 새 사용자 입력 텍스트가 없고(요청은 버전 두 개), 저장된 문구의 줄바꿈은 frame이 다룬다. 모델 출력의 제어문자는 정규화 규칙으로 거부한다.
- **stale을 둘로 나눈 이유:** 3.10 `AiImpact`는 근거 이벤트(주장 정정·자료 개정·철회·접근 상실)를 보는 viewer별 판정이라 전제 주장 lineage로 그대로 쓴다. 문구 버전·사안 맥락 버전 변화는 `AiImpact`가 보지 않는 사실이고 S-08이 이미 live로 가진 값이라, 제안이 기록한 버전과 화면에서 비교해 추가 읽기·live 구독 없이 표시한다(5.4 `PremiseChanged` 전진이 사안 버전에 포함). 사안 전진은 기존 표명도 현재가 아니게 하므로 그 맥락에서 만든 제안을 stale로 보는 것이 합의 규칙과 같다. 채택 버튼은 현재 제안에서만 보여 5.5 편집기의 base 버전과 제안 입력 버전이 항상 같다.
- **채택 = 5.5 편집기 미리 채우기(사용자 결정, Q7):** 제안을 바로 문구 버전으로 저장하는 명령은 두지 않는다. 5.5 편집기에서 사람이 고치고 자기 이유로 제출하므로 `DecisionRevised.revised_by`가 사람이고, 5.5 규칙대로 어떤 차이든 새 문구 버전과 관련 구성원 전원의 재표명이 필요하며 "표현만 다듬음" 표시는 없다(편집기의 `Changed from decision wording v{w}: …`·S-08 `#wording-change` 절이 제안 출처를 구분하지 않음). 개정은 전제 전체 집합이므로(5.4) base의 전제를 그대로 싣는다. 편집기가 일반 "Revise wording" 폼이 아닌 이유: 5.5가 이 경로(`Refinement::adopt`)를 계약으로 정했고, 편집기가 before/after 차이를 보여 줘 사람이 AI 제안의 실제 변경을 확인한 뒤 제출하게 한다. 채택 사실은 저장하지 않는다(결정 5).
- **가짜 모델 계약(e2e 결정성, `crates/server/src/test_model.rs`):** `request.purpose == WORDING_CLARIFICATION_PURPOSE`이고 prompt가 `WORDING_CLARIFICATION_PROMPT_PREFIX`로 시작하며 첫 줄이 `"{k} premise(s), field bytes {a} {b} {c}"`로 해석되고, 이어서 정확히 `{WORDING_CLARIFICATION_INSTRUCTIONS}\n` + `결정 문구 v{digits}:\n` + a바이트 + `\n조건:\n` + b바이트 + `\n불확실성:\n` + c바이트 + `\n`로 잘릴 때만 `clarification`을 채운다: wording = `Synthetic clarified wording: {wording}`, conditions = b > 0이면 `Synthetic clarified conditions: {conditions}` 아니면 빈 값, uncertainty = `{uncertainty}` 그대로, change_points = `[{wording, "Synthetic point: the clarified wording may narrow who the decision covers."}]` + b > 0이면 `{conditions, "Synthetic point: the clarified conditions may change when the decision applies."}`. 해석이 실패하면 `clarification` 없음(서비스가 `InvalidModelResponse`). evidence·hypotheses·unknowns·follow_up은 기존 고정 답과 같다. 본문 안의 가짜 헤더·라벨은 길이 기반 해석 위치에 오지 않으므로 결과를 바꾸지 못한다(테스트로 고정).
- **llm schema(`llm.rs`, 이 purpose만):** `clarification` = `{"type":"object","additionalProperties":false,"properties":{"wording":{"type":"string"},"conditions":{"type":"string"},"uncertainty":{"type":"string"},"change_points":{"type":"array","items":{"type":"object","additionalProperties":false,"properties":{"field":{"type":"string","enum":["wording","conditions","uncertainty"]},"point":{"type":"string"}},"required":["field","point"]}}},"required":["wording","conditions","uncertainty","change_points"]}`, top-level `required`에 `clarification` 추가. 다른 purpose의 body 바이트는 그대로(`llm_mock` 테스트).
- **화면 위치와 읽기 수(4.7 성능 교훈):** 영역은 S-08 안이지만 데이터는 이미 페이지가 읽는 S-03 payload(`load_topic_ai_reflected` → `session_payload`)에서 온다. `session_payload`는 이미 workbench snapshot과 `AiImpact`를 가지고 있어 표시 모델은 순수 계산이다. 그래서 페이지 로드 읽기·snapshot 수는 그대로이고 새 live refetch·구독이 없다. 명령은 4.8과 같은 읽기 수(topic access 2, 세션 facts·content 각 1, 처리 승인 2, workbench snapshot 3: s1·모델 전·s2)이며 명시 클릭에서만 일어난다. 성공 응답이 `AiSessionWire`라 같은 signal을 바로 갱신한다(S-03 남은 질문도 함께).
- **e2e 주의(이전 리뷰 교훈):** 문구·대소문자를 컴포넌트와 1:1로 대조하고, 범위는 `[data-component="wording-clarification"]`로 잡는다. 채택 뒤 편집기는 `<details>` 밖이라 5.5 helper `refinementRegion(page)`(= `decisionPanel(page).getByRole("region", { name: "Refine official wording", exact: true })`)와 `submitRefinement(page)`를 쓴다. 비동기 결과는 `suggest_wording_clarification`·`submit_agreement`·`read_topic_agreement_reflected`·`load_topic_ai_reflected` 응답을 기다린 뒤 단정하고, CLI 사안 변경 뒤에는 `expectTopicVersionOf`. "없음" 단정(다른 구성원 화면의 제안·알림·버튼 없음)은 이후 fence(공개 자료 등록) 수신과 양성 대조 뒤에 한다. 누출 검사는 `Synthetic clarified wording`·`Synthetic point` 표지처럼 검사 대상이 직접 입력하지 않은 문자열만 찾는다(편집기에 채워진 제안 문구로 소유자 자신의 page를 훑지 않는다). `page.on("response")`는 `response.json().catch(() => null)`. `article`을 새로 쓰지 않는다. 남은 질문은 S-03 `remaining(page)`(`Remaining questions: n`)와 S-08 `Questions left in your private session: n`을 각각 단정한다. 모든 page `page.setDefaultTimeout(15_000)`(support `signIn`).
- **프라이버시 리뷰 체크리스트:** (1) 제안·존재·수가 소유자 S-03 payload 외 어떤 DTO·SSE·S-04·4.3·요약·전문가 요청·attention·`TopicAgreementWire`·공식 뷰에도 없는가(`split_wording_clarifications` 한 곳 + 서버 테스트) (2) 비소유자·비구성원·없는 세션이 같은 `not found`·같은 처리 경로이고 비관련 소유자에게는 차감·모델 호출이 없는가 (3) 사람 판정이 모든 읽기보다, 권한 판정이 replay보다 먼저인가 (4) provider prompt에 handle·UUID·표명 이유·정렬·자료 본문·사안 제목·다른 세션·초안이 없고 처리 승인을 조립 전·호출 직전 두 번 판정하는가 (5) 첫 줄·길이가 assembler 소유이고 본문으로 위조되지 않는가 (6) 모델 출력의 제어문자가 저장되지 않는가 (7) 제안 wire·DOM에 UUID가 없는가(요청의 소유자 자신 세션·command id 외) (8) `topic_guard: None`이고 선언 stream이 모두 요청자에게 보이는가 (9) 채택이 서버 쓰기를 하지 않고 제출된 개정에 AI 출처·자동 표명이 없는가 (10) 이해·입장·합의·공식 기록이 불변인가 (11) e2e 누출 검사가 자기 입력을 찾지 않는가.
- **새 persisted 이벤트가 구현 중 필요해지면(현재 계획은 0):** Plan Change Log에 이유를 적고 전체 목록을 따른다 — domain canonical + **새** golden(기존 hex 재생성 금지), `event_wire`, `ledger_codec`, PG/Turso `topic_store`(projection match·`session_content` fold), testkit `commit_memory`(`_ =>` fallback 포함), conformance, `legacy_identity` 점검, 알림 결정(`notification_decision`), SSE 매핑.
- **다른 엔트리와의 계약:** 5.2 — `AiSessionModelPorts`·요청 struct 규약(작업 트리에서 확인한 이름; 5.2 최종 이름을 쓴다), allow 없음. 5.4 — 전제는 `DecisionVersion.premises`(W의 저장 순서)이고 5.4 전이면 빈 목록으로 동작한다(그때는 `전제: 없음`); 채택 요청의 전제는 5.5 base가 싣는 현재 전제. 5.5 — 채택은 5.5가 정한 `Refinement::adopt(base, fields)`로 같은 편집기·같은 제출을 쓰고(`crates/web/src/wording_refinement.rs`의 `Refinement`·`RefinementBase::from_decision`; 5.5 최종 이름을 쓴다), 이 엔트리는 그 `Refinement`에 기본값 있는 `adopted_from: Option<u32>` 하나와 AI 출처 줄만 더한다(5.5 편집기 문구·id·제출 규칙 불변); 제출 뒤 이전/새 문구 차이·`Review needed`는 5.5 `#wording-change` 절이 그대로 맡는다. 5.7 — S-09에 제안을 넣지 않는다. 5.8 — 재논의 중에도 같은 요청이 가능하고 재논의를 열거나 닫지 않는다. epic 7 — 공식 내용·산출물 입력이 아니다.
- **이 엔트리에 없는 것:** 저장 안 된 초안·미리보기 편집본의 명료화, 제안의 공유·재사용·S-04·다른 구성원과의 비교, AI 출처 표지가 붙는 문구 버전, 채택 기록 이벤트, 자동 요청·재요청, 제안 삭제 명령, 전제 사슬·인용 자료 본문을 입력에 넣기, 공식 내용(5.1)·과거 공식 버전의 명료화, 사안 안 여러 결정, CLI 명령, 실제 모델의 지침 준수 보증.
- **남는 위험:** 사안 전진은 명료화 입력과 무관한 변화(핵심 질문 추가 등)에도 제안을 stale로 만든다(결정 3, 보수적). 실제 모델이 의미 변경 지점을 빠뜨리지 않는지는 가짜 모델로 보증되지 않는다(화면 문구와 5.5 "모든 차이는 재표명" 규칙이 사람을 보호한다). 전제가 많으면 예산 때문에 일부가 빠질 수 있다(화면이 개수를 말함). S-08 영역은 페이지 S-03 읽기에 기대므로 S-03 읽기 실패 시 제안이 갱신되지 않는다(기존 S-03 alert가 알림).

**확인이 필요한 미결 항목** (plan checkpoint 아님, 아래 기본값으로 진행):

1. 요청 자격 — 기본값: 현재 **관련 구성원**인 세션 소유자만 요청(채택 경로인 개정이 관련 구성원 전용이므로). 관련이 아니게 되어도 자기 기존 제안은 S-08에서 읽기만 가능. 대안: 사안 구성원 누구나 요청(채택 불가 안내).
2. 입력 범위 — 기본값: 현재 저장된 문구 버전의 문구·조건·불확실성 + 그 버전의 전제(주장 본문·상태·조건), 사안 제목·목적·자료·사슬은 제외. 대안: 사안 제목·목적 추가 / 요청자의 저장 안 된 개정 초안(새 사용자 텍스트 → 제어문자 거부·digest 포함 필요).
3. stale 기준 — 기본값: 문구 버전 변화 ∨ 사안 맥락 버전 변화 ∨ `AiImpact` 사유(전제 주장 정정·보이는 인용 자료 변경). 대안: 문구 버전 변화와 5.4 전제 원인(`PremiseChanged`)·`AiImpact`만(무관한 사안 전진은 stale 아님, 5.4 `recorded_changes` 읽기 필요).
4. 세션이 없을 때 — 기본값: S-08은 S-03 `Open private session`을 안내만 하고 자동으로 열지 않는다. 대안: S-08에 같은 `open_topic_ai_session` 버튼을 둔다.
5. 채택 사실 기록 — 기본값: 저장하지 않는다(새 문구 버전은 사람의 개정과 구별되지 않음, AI 작성자 없음). 대안: `DecisionRevised`에 선택 필드로 "AI 제안 참고" 표시(이벤트 필드·golden·S-08 표시 추가, 다른 구성원에게 제안 존재가 드러남).
6. 같은 문구 제안 — 기본값: 모델이 바꾸지 않은 문구를 돌려주면 유효한 결과로 기록·차감하고 `The AI did not suggest different wording.`만 보인다. 대안: `InvalidModelResponse`로 거절(차감 없음, 대신 사용자는 "응답 불가"로 봄).
7. 표시 위치 — 기본값: 제안은 S-08 영역에만 보이고 S-03에는 남은 질문 수 변화만. 대안: S-03에도 목록(4.8 점검처럼)을 두고 S-08에서 링크.

## Verification

**Commands:** (`set -o pipefail`, run-owned 로그, `unset RUST_LOG`, `RUST_BACKTRACE=1`, 컨테이너에서 물려받은 `CARGO_TARGET_DIR`·`RUSTC_WRAPPER`·`SCCACHE_DIR`, cargo는 한 번에 하나)
- `cargo check --workspace --all-targets --features ideapot-adapters/pg,ideapot-adapters/turso` -- expected: exit 0(literal 누락 없음)
- `cargo fmt --check`; `cargo clippy --workspace --all-targets --features ideapot-adapters/pg,ideapot-adapters/turso -- -D warnings` -- expected: exit 0, 새 `#[allow(clippy::...)]` 0건
- `cargo test --workspace` -- expected: exit 0(기존 golden 무변경, 새 golden 없음)
- PG conformance(`DATABASE_URL=postgres://postgres:postgres@127.0.0.1:55434/postgres cargo test -p ideapot-adapters --features pg --test pg_persistence_conformance -- --ignored`)·Turso conformance -- expected: exit 0(`wording_clarification_partition`·`breadth_depth_check_partition`·`ai_session_provenance` 세 backend 같은 transcript)
- `cargo test -p ideapot-adapters --features llm --test llm_mock`; `cargo test -p ideapot-server --features test-kit` 가짜 모델·`wording_clarification_access`·SSE -- expected: exit 0
- `cargo clippy -p ideapot-web --features web --target wasm32-unknown-unknown -- -D warnings` -- expected: exit 0
- RustFS가 있는 PG·Turso compose e2e -- expected: 등록된 전체 통과. 수는 조건부다: 5.5 계획 기준(5.1·5.3·5.4·5.5 반영 뒤) 34 spec(`existing` 33 + `sharing-defaults` 1)·stack당 85 test → 이 엔트리 새 spec 1개·test 3개로 **35 spec·`existing` 34·stack당 88 test**(앞 엔트리가 다른 수로 끝나면 그 수 +1 spec·+3 test). README의 spec 수·`existing` 수·목록을 그에 맞춘다. 새 `e2e/wording-clarification.spec.ts`(계정 `tracer_owner` 사안 소유자·관련·요청자, `tracer_observer` 관련, `tracer_consultant` 구성원·비관련; `TRACER_CONSULTANT_PASSWORD` 필요; 각 시나리오 자체 사안·`test.setTimeout(240_000)`; `IDEAPOT_QUESTION_LIMIT` ≥ 2(시나리오 2가 남은 1까지 질문; compose 기본 10); 공통 흐름 = `seedTopic`(members `[observer, consultant]`, related owner·observer) → CLI `--as tracer_owner` Topic members 자료 `Pilot log {unique}`, 주장 P `Most decisions are written down {unique}`(Conditional assumption, 조건 `Confirm with the decision log audit {unique}`, 자료 인용; 5.4 helper가 있으면 재사용) → 소유자 S-07 핵심 질문·두 관련 구성원 이해 확인(5.1 helper) → 소유자 `Propose decision wording`(`Adopt a written-decision pilot {unique}`, 조건 `Only reversible operations {unique}`, 불확실성 `Team count is not final {unique}`, 5.4 전제 P 체크) → 두 사람 `Agree` → 소유자 `openSession`; 새 helper `wordingClarification(page)`(= `[data-component="wording-clarification"]`), `suggestWording(page)`(`suggest_wording_clarification` 응답을 기다려 `{ payload, response, request }`), `seedTopic`의 선택 `approved`(기본 참; 거짓이면 `approved_topics`에 넣지 않음)):
  1. 비공개 제안·차감·채택: 소유자 S-03 `remaining` R 기록, 관찰자·컨설턴트 SSE probe 시작 → 소유자 영역 `Questions left in your private session: R` → `suggestWording` → 요청 body 키 정확히 `request.{command_id, session_id, topic_version, wording_version}`, 값 = 패널 버전; 응답 `wording_clarifications.length == 1`, 항목 키 정확히 `change_points, conditions, number, premises_omitted, premises_used, topic_version, uncertainty, unchanged, wording, wording_version`, `premises_used == 1`, 응답 텍스트의 UUID 정규식 매치가 소유자 `session_id` 하나뿐 → li `AI suggestion 1 for decision wording v1 at Topic v{t}`, `AI generated (not agreement)`, `Synthetic clarified wording: Adopt a written-decision pilot {unique}`, `Synthetic clarified conditions: Only reversible operations {unique}`, 불확실성 그대로, 지점 두 줄 `Wording: Synthetic point: the clarified wording may narrow who the decision covers.`·`Conditions: Synthetic point: the clarified conditions may change when the decision applies.`, `Inputs used: decision wording v1, its conditions and uncertainty, and 1 premise(s).`, `data-clarification-status="current"` → S-03 `Remaining questions: R-1`, S-08 `Questions left in your private session: R-1`, S-03 `privatePanel(page).getByRole("article")` 수 그대로 → CLI 공개 자료 `Fence {unique}` 등록 → 관찰자·컨설턴트 S-02에서 fence 보임(양성) 뒤: 관찰자 영역 heading과 `Open your private session in Private AI facilitation to request a suggestion.`, 컨설턴트 영역 heading과 `Only related members can request an AI wording suggestion.`, 두 화면 li 0, `noLeaks(page, ["Synthetic clarified wording", "Synthetic point"])`, probe에 `ai_session` 0, 두 사람의 `read_topic_agreement_reflected` JSON이 요청 전과 `read_at_micros` 외 같음 → 소유자 `Use suggestion 1 in the refinement editor` → `refinementRegion(page)`에 `#wording-refinement-ai-source` `Filled from AI suggestion 1 — AI generated (not agreement). …`, `Refined wording`·`Refined conditions (optional)`·`Refined uncertainty (optional)` `toHaveValue`(제안 값), `Reason for the new wording version` 빈 값, `#wording-refinement-state` `Changed from decision wording v1: wording, conditions. This cannot be officialized directly.` → `Refined wording` 끝에 ` for the pilot quarter` 추가, 이유 `Clearer scope {unique}` → `submitRefinement(page)` → 요청 `action.ReviseDecision`의 키 집합이 5.5 다듬기 제출과 같고(AI·제안 관련 키 없음) `premises` = [P id] → `#wording-refinement-status` `Submitted as decision wording v2. …` → 세 화면 `Decision wording v2`, 작성자 줄 `/^tracer_owner · .+ UTC$/`, 5.5 `#wording-review-status` `Review needed: decision wording v2 replaces v1. …` → 소유자 제안 1 `data-clarification-status="stale"`, `Stale: the decision wording is now v2. This suggestion was made for v1.`, 채택 버튼 0.
  2. stale·충돌·소진: 공통 흐름 → 소유자 제안 1(요청 body 보관) → CLI `ReviseMaterial`(`Pilot log {unique}` v2; P가 인용 → 3.8 + 5.4 전진) → `expectTopicVersionOf`로 새 버전 {t'} → 소유자 `Stale: the topic context is now Topic v{t'}. This suggestion was made at Topic v{t}.`와 `Stale: Evidence changed — regenerate before use`(AiImpact; 반영된 S-03 읽기를 기다린 뒤), 채택 버튼 0 → 보관한 요청 body를 새 command id로 `replay` → 실패 텍스트 `request conflicts with current state`, reload 뒤 S-03 남은 질문 그대로 → 기존 질문 폼으로 `Remaining questions: 1`까지 질문 → `suggestWording`(버튼 `… v1`, 요청 `topic_version` = t') → `Remaining questions: 0`, S-08 `Questions left in your private session: 0`, 요청 버튼 disabled, `Your private session has no questions left, so a suggestion cannot be requested.`, S-03 기존 소진 안내 그대로, li 2개(1은 stale, 2는 current).
  3. 처리 승인·비관련·남의 세션: `seedTopic(..., { approved: false })`로 공통 흐름(전제 없음) → 소유자 요청 → 응답 텍스트 `request denied`, `#wording-clarification-error` `The suggestion was not made: AI processing is not approved for this topic. No question was used.`, 남은 질문 그대로, li 0 → 승인된 새 사안의 공통 흐름에서 소유자 `suggestWording` 1회(요청을 잡아 둔다) → 컨설턴트 S-03 `Open private session` → S-08 영역 `Only related members can request an AI wording suggestion.`(양성: heading 보임) 뒤 요청 버튼 0 → 잡은 body를 컨설턴트가 자기 `session_id`·새 command id로 `replay` → 텍스트 `Only related members can request an AI wording suggestion.`, 컨설턴트 `Remaining questions` 그대로 → 소유자의 `session_id` 그대로·새 command id로 컨설턴트가 `replay` → 텍스트가 무작위 UUID 세션의 응답과 같은 `not found`, 소유자 `Remaining questions` 그대로.
- 기존 spec(`breadth-depth`·`individualized-questions`·`ai-session`·`facilitation-mode`·`answer-reuse`·`sharing`·`ai-stale`·`consensus`·`officialization`·`premise-links`·`wording-refinement`·`attention-list`·`kf2-demo`) -- expected: 무변경 통과(S-03 문구·`Remaining questions` 단일 매칭·S-08 기존 문구·5.5 편집기 문구 유지)
- 라이선스 deny와 NOTICE diff -- expected: exit 0(새 의존성 없음)
- `git diff --stat <baseline> -- crates/domain/tests/golden/` -- expected: 변경 없음

**Manual checks (if no CLI):**
- 명료화 batch를 테스트 출력으로 열어 이벤트 4종·본문 2개, expected가 사안·decision·전제 주장·세션 stream뿐이고 `topic_guard`가 `None`인지 확인한다.
- `cargo test -p ideapot-application context_assembler`의 기존 질문·점검 prompt 단정이 그대로인지 확인한다.

## Auto Run Result

- 결과: built. 2026-11-02.
- 게이트(전부 통과): fmt, clippy(+s3/extract), workspace_test 1446 passed, local_blob, s3_blob, extraction, pg_ignored, conformance(memory/PG/Turso), xtask_verify, wasm_build, wasm_clippy, license, e2e_pg 88 passed, e2e_turso 88 passed.
- 리뷰: gpt-6.1-sol 리뷰어 1회, low 1건(경계 제어 문자 VT/FF/NEL이 trim 뒤 검사되어 통과) 패치. 공용 `proposal_text`가 가장자리 제어 문자에서도 더 엄격해졌다(4.8·4.9 포함).
- 구현 중 발견한 결함: 이전 인용 자료 개정 뒤 새로 만든 제안이 즉시 stale이 되던 문제를 premise 출처에 이미 보이는 인용 상태 이벤트 id를 기록해 해결(private-question과 같은 방식).
- 새 이벤트·golden·마이그레이션 없음(`QuestionAnswered`/`EvidenceUsed` 재사용, purpose `wording-clarification`).
