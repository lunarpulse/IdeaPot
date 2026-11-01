---
title: 'AI 폭·깊이 점검'
type: 'feature'
ticket: '8'
created: '2026-11-01'
status: 'built'
baseline_revision: '0ebb46361b8b2562facd46b53778120d7091744b'
route: 'full'
route_source: 'auto'
risk: 'high'
review: 'quick'
review_source: 'pinned'
lenses_ran: []
review_loop_iteration: 0
followup_review_recommended: false
context:
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-facilitation-depth/epic-facilitation-depth.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/architecture-ideapot-shared-context/architecture-ideapot-shared-context.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-facilitation-depth/story-facilitation-mode-tracer-plan.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-facilitation-depth/story-facilitation-modes-plan.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-facilitation-depth/story-expert-request-delivery-plan.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-facilitation-depth/story-expert-response-plan.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-inputs-and-change/story-ai-stale-plan.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-inputs-and-change/story-objection-ai-plan.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md'
warnings: ['oversized']
deferred: []
---

<intent-contract>

## Intent

**Problem:** S-03 비공개 질문(4.1·4.2)은 사람이 쓴 질문 하나에 답할 뿐, 사안 전체가 어떤 영역을 얼마나 깊이 다뤘고 무엇이 빠졌는지, 관련 구성원의 관점 중 무엇이 기록에 없는지를 보여 주지 않는다. CAP-11의 AI 폭·깊이 점검(에픽 Notes: 첫 마일스톤 잔여)은 이 에픽이 소유하며, 엔트리 9의 개별화 질문이 이 점검 결과를 이어 쓴다.

**Approach:** 점검은 퍼실리테이션 방식(문자열 `facilitation_mode`)이 아니라 비공개 세션의 **새 명령** `check_breadth_depth`다. 4.1의 질문 경로(소유자 판정 → 한도 → AD-11 처리 승인 두 번 → `ContextAssembler` → 모델 → `EvidenceUsed` → 한도 차감 → 한 batch commit)를 단계 그대로 따르고, 기록은 **기존 이벤트만** 쓴다: `QuestionAnswered`(질문 = 점검 요청 JSON, 답 = 점검 결과 JSON) + `EvidenceUsed { purpose: "breadth-depth-check", assembly_version: "breadth-depth-v1" }` + `QuestionBudgetDebited`(+`Exhausted`). 새 이벤트 유형·필드·golden·migration은 없다. 세 backend가 공용 helper로 이 purpose의 출력을 `AiSessionView.turns`에서 새 `AiSessionView.breadth_depth_checks`로 옮기므로, 점검은 Q&A 목록·S-04 공유·4.3 재사용·요약 입력·전문가 요청 출처·이후 prompt 이력 어디에도 들어가지 않고(존재하는 모든 turn 소비자가 코드 변경 없이 제외), `AiImpact`만 점검을 노드로 더해 stale을 표시한다. 요청자는 영역 이름과 영역별 중요도(High/Normal, 고르지 않으면 Normal)를 선택적으로 준다. 모델은 영역별 범위(깊이 있음·얕음·빠짐)와 빠진 영역을 구조화해 돌려주되 중요도는 매기지 않는다. "빠진 관점"은 제품이 결정적으로 계산한다: 요청자에게 보이는 현재 관련 구성원(`TopicMemberRelated`, `expert_recipient_eligible`) 중 요청자가 접근할 수 있는 기록에 기여가 없는 사람이며, 두 snapshot에서 같아야 commit한다. 결과는 요청자 본인의 S-03에만 보이고 근거 사용 요약, 보이는 빠진 관점의 유형·개수·상세 경로(S-02 관련 구성원 줄), 한계 경고를 함께 보이며 이해 확인·입장·합의는 만들지 않는다.

## Boundaries & Constraints

**Always:**

- 사용자 결정(2026-11-01): 중요도는 **요청자**가 점검을 요청할 때 영역마다 `High`/`Normal` 중에서 선택적으로 고르고, 고르지 않으면 결정적 기본값 `Normal`이다. AI는 중요도를 추정하지 않는다(모델 출력 스키마에 중요도 필드가 없고, AI가 지정한 영역은 항상 `Normal`·"default"로 표시). 전문성 입력은 따로 없고 AI가 추정하지도 않는다; 이미 기록된 관련 구성원 관계(`TopicMemberRelated`의 참여 이유)만 쓴다.
- 명령(application, 새 `crates/application/src/services/breadth_depth.rs`, 4.4·4.6처럼 자유 함수, `#[allow(clippy::too_many_arguments)]`): `check_breadth_depth(commit, reader: &dyn AiSessionReadPort, workbench: &dyn WorkbenchReadPort, content: &dyn ContentStorePort, model: &dyn ModelPort, ids, clock, principal, session_id, command_id, areas: Vec<CheckArea>, model_id: &str, input_budget: Option<u32>) -> Result<AiSessionResult, AiSessionCommandError>`. 결과는 기존 `AiSessionResult { session_id, topic_id, remaining, answer: None, facilitation_mode: None, cursor }`(receipt `result_bytes`도 이 JSON). `ai_session.rs`의 `record_with_id`·`decode_result`를 `pub(super)`로 바꿔 재사용한다(`record`·`principal_id`·`hash`·`map_commit`는 이미 `pub(super)`).
- 입력 검증(읽기·guard 전, 모델 호출·쓰기 없음): 영역 0–5개, 각 이름은 trim 후 저장, 비면 `Invalid("Name every area or remove it")`, 80자(char) 초과면 `Invalid("Keep each area name to 80 characters or fewer")`, 6개 이상이면 `Invalid("Use at most 5 areas")`, `ideapot_wire::normalize_reuse_question`(= `reuse_candidates::normalize_question`)으로 같아지는 이름이 둘이면 `Invalid("Area names must be different")`.
- 멱등(4.1 순서: `acquire_command_guard` → `lookup_idempotent` → 새 쓰기): key `{owner, "BreadthDepthCheck", session_id.to_string(), command_id}`, digest SHA-256(`b"breadth-depth-check-v1"` ‖ session_id 16B ‖ u32 BE 영역 수 ‖ 영역마다 `u8` 중요도(0 = Normal, 1 = High) ‖ u64 BE 이름 길이 ‖ trim된 이름 UTF-8). replay는 receipt를 `decode_result`로 그대로 돌려주며 모델을 다시 부르지 않는다. 같은 key·다른 digest는 `Conflict`.
- 판단 순서(`ask_question`과 같은 순서·같은 오류): `input_budget` 0/없음 → `Denied` → `session_facts`(없으면 `NotFound`) → `topic_access_snapshot` + `AccessService::<dyn AccessReadPort>::session_decision(owner, …, state.owner_id)`가 아니면 `NotFound`(비소유자·비구성원·없는 세션 같은 응답) → `session_content` → `questions_used >= question_limit`면 `BudgetExhausted` → `current_data_processing()` 없음 또는 `!approval.permits("openai", model_id, "demo", topic_id)`면 `Denied` → `exhausted && !resumed`면 `BudgetExhausted` → `topic_content` → `workbench_snapshot` s1(버전이 topic snapshot과 다르면 `Conflict`).
- 맥락 수집(s1, 요청자 = viewer, 모두 AD-8 판정을 거친 것만):
  - 고려 구성원 `considered`: `s1.access.facts.related` 중 `ideapot_domain::ai_session::expert_recipient_eligible(&facts, owner, m)`(현재 구성원 ∧ 현재 관련 ∧ 요청자 아님)인 사람, member id 오름차순(`BTreeSet`). 참여 이유는 `workbench::Fold::from_snapshot(&s1).related[m]`(없으면 `Storage`), 그 사람의 마지막 `TopicMemberRelated` 이벤트 id를 lineage에 넣는다.
  - 기여자 집합: 새 `pub(crate) fn visible_contributors(viewer, snapshot: &WorkbenchSnapshot) -> BTreeSet<Uuid>`(`services/workbench.rs`, `Fold` 옆) = `fold.claims[*].current.contributor` ∪ `fold.invariants[*].history[0].by` ∪ `fold.relations[*].recorded_by` ∪ (`allowed_materials(viewer, …)` ∧ `!MaterialRefs::excluded()`인 자료의 `registration.registered_by`) ∪ `objection_models(snapshot, &allowed)`의 `raised_by`. 요청자가 접근할 수 없는 기록은 집합에 영향이 없다(숨은 기여가 결과·prompt·오류를 바꾸지 않음).
  - `unrepresented` = `considered` − 기여자 집합(순서 유지). 입력 예산과 무관하게 계산한다(예산 누락은 아래 기존 표시가 따로 알림).
  - 자료: `allowed_materials` ∧ `!excluded()` ∧ `approval.permits(…, material.registration.topic_id)`(아니면 그 자료 제외가 아니라 `compose_summary`처럼 `Denied`)인 자료의 **제목만**(`registration.title`) — 본문은 보내지 않는다. 제목 ref는 `compose_summary`처럼 `fixed`/`used_content`에 직접 넣는다.
  - 관점 기록: `ContextAssembler::perspectives(&s1, owner)`를 `ask_question`과 똑같이 `filter_evidence_snapshot`으로 거르고 본문을 읽는다(승인 판정 포함). 검증된 사실 claim은 질문 경로와 같이 보내지 않는다(결정 2).
  - 증거 후보: 제목·목적(질문 경로와 같음), 점검 요청 ref(`private_owner: Some(owner)`, event id = 이번 `QuestionAnswered` id), 참여 이유 ref(event id = 그 `TopicMemberRelated` id), 자료 제목 ref.
- 조립(AD-9, `context_assembler.rs`): 새 상수 `BREADTH_DEPTH_ASSEMBLY_VERSION = "breadth-depth-v1"`, `BREADTH_DEPTH_PROMPT_PREFIX = "IdeaPot breadth and depth check: "`, `BREADTH_DEPTH_INSTRUCTIONS`(assembler 소유 영어 한 문단: 제공된 기록만으로 번호가 붙은 요청 영역마다, 그리고 기록이 다루지 않는 다른 영역마다 깊이 있음·얕음·빠짐을 보고한다; 중요도는 요청자의 선택이므로 매기지 않는다; 제공되지 않은 사람·기록을 이름 짓거나 세거나 추측하지 않는다; 사람을 판정하거나 누구의 이해·입장·합의를 추론하지 않는다; 기록된 근거·가설·미확인을 구분하고 기록된 진술을 확정 사실로 다루지 않는다). 새 `pub(crate) fn breadth_depth_check(title, purpose, areas: &[CheckArea], members: &[(String /*reason*/, bool /*represented*/)], materials: &[String], evidence: EvidenceFilterResult, fixed: &[ContentRef], perspectives, input_budget, approval, model_id) -> Result<AssembledContext, AiSessionCommandError>`. prompt 순서: `"{PREFIX}{k} requested area(s)\n"`(첫 줄, 가짜 모델이 읽는 유일한 위치) → 지침 문단 → `사안 제목:`/`사안 목적:` → `요청 영역:` + `[요청 영역 {i}] 중요도: 높음|보통 / {label}`(없으면 `요청 영역: 없음`) → `관련 구성원 관점:` + `[관련 구성원 {j}] 참여 이유: {reason} / 접근 가능한 기록에 이 구성원의 기여: 있음|없음`(없으면 `없음`) → `자료:` + `[자료] {title}` → `관점 기록:` + 예산 안의 관점 블록 → 빠진 것이 있으면 기존 `일부 관점이 빠짐: …` 줄. 요청 영역·참여 이유·자료 제목은 예산 밖 고정 부분이고(작고 개수가 제한됨), 관점 기록의 예산·`partial_perspective`·`excluded_count` 처리는 `private_question`의 루프를 private helper로 뽑아 두 함수가 함께 쓴다(질문 prompt 바이트 불변; 기존 assembler 테스트가 고정). handle·member id·event id·이전 대화·방식 문단은 prompt에 없다. `PRIVATE_QUESTION_ASSEMBLY_VERSION`(`private-question-v7`)·`SHARE_SUMMARY_ASSEMBLY_VERSION`은 바꾸지 않는다.
- 재확인(AD-8·AD-11, `ask_question`과 같음): 조립 뒤 topic snapshot 재읽기(버전 같고 `session_decision` 허용, 아니면 `Conflict`) → workbench 재읽기와 `ContextAssembler::context_stream_versions(&s, owner, &material_ids)` 일치(아니면 `Conflict`) → 처리 승인 재판정(아니면 `Denied`) → 모델 호출(`ModelRequest { purpose: BREADTH_DEPTH_CHECK_PURPOSE, … }`) → 모델 뒤 workbench s2 재읽기와 stream 버전 일치 → **s2에서 `considered`·`unrepresented`를 다시 계산해 s1과 다르면 `Conflict`**(저장되는 구성원 결과는 s2 = s1이고, 이벤트·본문·차감 0).
- 모델 출력(`ports/ai_session.rs`): `ModelAnswer`에 `#[serde(default, skip_serializing_if = "Vec::is_empty")] pub coverage: Vec<CoverageFinding>`를 더한다. `CoverageFinding { requested_area: Option<u32> /*1부터*/, label: String, level: CoverageLevel, note: String }`, `CoverageLevel { Covered, Shallow, Missing }`(serde snake_case). 비어 있으면 직렬화에서 생략되므로 기존 답·receipt·공유 답 바이트가 같다. 점검 검증: `coverage`가 비었거나, `requested_area`가 `1..=k` 밖이거나 같은 번호가 둘이거나, `requested_area: None`인데 trim한 `label`이 비면 `InvalidModelResponse`(쓰기·차감 0). 요청 영역의 표시 이름은 항상 요청자의 이름이다(모델 label 무시). `answer.inaccessible_evidence_count = context.excluded_count`, `partial_perspective = context.partial_perspective`, `stale.clear()`는 질문 경로와 같다. `ask_question`과 `compose_summary`는 모델 응답의 `coverage`를 비운다(질문·요약에는 점검 결과가 들어가지 않음).
- 저장 본문(같은 batch `content_writes`, AD-4): 질문 ref = `BreadthDepthCheckRequest { areas: Vec<CheckArea> }` JSON(`CheckArea { label, #[serde(default)] importance: AreaImportance }`, `AreaImportance { #[default] Normal, High }` snake_case), 답 ref = `BreadthDepthCheckOutput { answer: ModelAnswer, considered_members: Vec<Uuid>, unrepresented_members: Vec<Uuid>, records_used: RecordsUsed }` JSON(`RecordsUsed { perspective_records: u32 /*예산 안에 들어간 수*/, materials: u32, related_reasons: u32 }`). 모두 application `ports/ai_session.rs` 타입이다(domain·이벤트에 없음).
- domain(`crates/domain/src/ai_session.rs`): `pub const BREADTH_DEPTH_CHECK_PURPOSE: &str = "breadth-depth-check";`와 `pub fn decide_breadth_depth_check(state, mut command: AskQuestion) -> Result<Vec<AiSessionEvent>, AiSessionError>` — `command.facilitation_mode = None` 뒤 `decide_ask`, 두 번째 이벤트(`EvidenceUsed`)의 `purpose`를 이 상수로 바꾼다(`decide_compose_summary`와 같은 형태). 이벤트 순서 `QuestionAnswered`, `EvidenceUsed`, `QuestionBudgetDebited`, (마지막이면) `QuestionBudgetExhausted`. `QuestionAnswered`는 `ask_question`처럼 미리 만든 `question_event_id`로 기록한다. application `lib.rs`가 상수를 re-export한다(adapters는 domain에 직접 의존하지 않음, AD-1).
- 원자 batch(AD-2): expected versions = 위 `context_stream_versions`(topic stream 포함 → 관련·구성원 변경은 `Conflict`) + 세션 stream(`view.version`). `topic_guard: None`(질문 경로와 같음; 숨은 자료 활동이 점검을 `Conflict`로 만들지 않게). `authorization_position = max(topic_access.authorization_position, approval_position)`.
- 읽기 분리(세 backend 공용): `SessionProvenance`에 `#[serde(default)] pub purpose: String`을 더하고 memory(`testkit/commit_memory.rs`)·PG·Turso `session_content`가 `EvidenceUsed.purpose`를 채운다. 새 공용 함수 `pub fn split_breadth_depth_checks(turns: &mut Vec<SessionTurn>) -> Vec<SessionTurn>`(`ports/ai_session.rs`)가 provenance purpose가 `BREADTH_DEPTH_CHECK_PURPOSE`인 turn을 순서대로 옮기고, 세 backend가 provenance를 붙인 직후 호출해 `AiSessionView.breadth_depth_checks: Vec<SessionTurn>`(question = 요청 JSON, answer = 결과 JSON)을 채운다. provenance가 없는 옛 turn은 그대로 turns다.
- stale(AD-5, 3.10): `AiImpact::evaluate`의 노드에 `session.breadth_depth_checks`를 turn과 같은 형태로 더한다(점검은 다른 출력에 의존하지 않고 다른 출력도 점검에 의존하지 않음). 질문 경로의 `view.turns.retain(..)`·이력·공유·재사용 결과는 바뀌지 않는다.
- 표시 모델(application, `breadth_depth.rs`): `pub fn present_breadth_depth_checks(viewer, snapshot: &WorkbenchSnapshot, view: &AiSessionView, impact: &AiImpact) -> Result<Vec<BreadthDepthCheckView>, AiSessionCommandError>`(본문 JSON 해석 실패 `Storage`). 요청 영역은 요청 순서, 각 영역의 결과는 `requested_area == i+1`인 항목(없으면 `level: None` = 평가 없음); 그 뒤 AI 지정 영역(모델 순서, 중요도 `Normal`, `requested: false`). 빠진 구성원은 저장된 `unrepresented_members` 중 **지금** `expert_recipient_eligible(&snapshot.access.facts, view.state.owner_id, m)`인 사람만, handle은 `workbench::handle(snapshot, m)`. `members_changed = (저장된 considered 집합 != 지금 eligible 관련 집합)`. stale은 `impact.stale(check answer content id)`. 이름이 사라진 구성원의 handle·수는 어디에도 남지 않는다.
- wire(`crates/wire/src/lib.rs`, 모두 `Serialize/Deserialize`):
  - 요청 `BreadthDepthCheckRequestWire { session_id: String, command_id: String, #[serde(default)] areas: Vec<CheckAreaRequestWire> }`, `CheckAreaRequestWire { label: String, #[serde(default)] importance: AreaImportanceWire }`, `AreaImportanceWire { #[default] Normal, High }`(snake_case).
  - 결과 `BreadthDepthCheckWire { check_id: String, areas: Vec<CheckAreaWire>, answer: AiAnswerWire, missing_members: Vec<MissingMemberPerspectiveWire>, members_changed: bool, records_used: RecordsUsedWire }`; `CheckAreaWire { label, importance: AreaImportanceWire, requested: bool, #[serde(default, skip_serializing_if = "Option::is_none")] level: Option<CoverageLevelWire>, #[serde(default, skip_serializing_if = "Option::is_none")] note: Option<String> }`; `CoverageLevelWire { Covered, Shallow, Missing }`; `MissingMemberPerspectiveWire { member_id: String, handle: String }`; `RecordsUsedWire { perspective_records, materials, related_reasons }`.
  - `AiSessionWire`에 `#[serde(default, skip_serializing_if = "Vec::is_empty")] breadth_depth_checks: Vec<BreadthDepthCheckWire>`(점검이 없으면 기존 JSON 키 집합 그대로).
  - `crates/wire/src/workbench.rs` `RelatedMemberWire`에 `member_id: String`(S-02 상세 경로 anchor용; 관련 구성원 id는 4.5 `ExpertCandidateWire`로 이미 세션 소유자에게 보임).
- 서버 함수(`crates/web/src/routes.rs`): `check_topic_breadth_depth(request: BreadthDepthCheckRequestWire) -> Result<AiSessionWire, ServerFnError>` — `ask_topic_ai`와 같은 전처리(`owned_ai_session`, 모델 id 없음 → `AI response unavailable`, `ai_question_limit` 또는 `ai_context_input_budget` 없음/0 → `request denied`, 파싱 불가 세션 id → `not found`, command id → `invalid request`), `ai_session_failure` 매핑, 성공 뒤 `owned_ai_session` → `session_payload`. `session_payload`는 `present_breadth_depth_checks`로 `breadth_depth_checks`를 채운다(`AnswerBody`용 `AiAnswerWire` 변환은 기존 turn 변환 helper를 공용으로 뽑아 재사용).
- UI(새 `crates/web/src/breadth_depth.rs`, S-03 `Private AI facilitation` section 안 질문 `form` 바로 뒤에 `crate::breadth_depth::BreadthDepthChecks { session, pending, onchanged: resource.restart, onfollow: perspective_target.set }`): 점검 결과 목록과 opener·폼을 소유한다. 목록·결과는 `section`/`ul/li`이며 `article` 금지(기존 spec이 turn을 `article`로 센다). 폼은 opener를 누르기 전에는 DOM에 없다. 새 `role="status"`·`role="alert"`는 사용자 동작의 결과·실패에서만 나타난다. 기존 S-03 문구·label·버튼은 바꾸지 않는다.
- 정확한 화면 문구(e2e가 그대로 쓴다):
  - opener: 버튼 `Check breadth and depth`(id `breadth-depth-opener`, `disabled` = `private_question_input_disabled(session, pending)`).
  - 폼 `form` `aria-label="Breadth and depth check"`: 안내 `The AI checks which areas the records you can access cover, how deeply, and what is missing. Only you see the result, and it uses one question from this session.`; `fieldset` legend `Areas to weigh (optional)`; 영역마다 input label `Area {n}`, `fieldset` legend `Importance of area {n}` + radio `Normal`(기본 선택)·`High`, 버튼 `Remove area {n}`; 버튼 `Add area`(5개면 없음); 안내 `Areas you do not mark count as Normal. The AI does not rate importance.`; 버튼 `Run check`(submit)·`Cancel`. 클라이언트 검증 alert(서버 호출 없음): `Name area {n} or remove it.`, `Area names must be different.`, `Keep each area name to 80 characters or fewer.` 진행 중 status `Checking breadth and depth…`. 실패 alert `The check could not be run. Your areas are kept; try again.`(입력 유지, 같은 command id 재사용).
  - 결과(점검마다, ledger 순): `section` `aria-labelledby="breadth-depth-heading-{n}"` `data-component="breadth-depth-check"`, h3 id `breadth-depth-heading-{n}` `tabindex="-1"` 텍스트 `Breadth and depth check {n}`; 줄 `Private to you. Not shared, and not anyone's understanding check.`; 기존 `crate::sharing::SharingAnswer { answer, onfollow }`(stale·`partial-perspective`·접근 불가 개수·`생성된 내용(검증 아님)`·Evidence/Hypotheses/Unknowns·follow-up); h4 `Areas` + `ul/li`(`data-coverage="covered|shallow|missing|unassessed"`)마다 `{label}`, `Coverage: Covered in depth` / `Coverage: Covered only briefly` / `Coverage: Missing from the records you can access` / `Coverage: Not assessed by the AI`, 요청 영역 `Importance: High` 또는 `Importance: Normal`, AI 지정 영역 `Importance: Normal (default — the AI does not rate importance)`, `Source: Your area` 또는 `Source: Designated by the AI`, note가 있으면 `AI note: {note}`; 요약 줄 `Missing areas: {m} ({h} marked High by you).`
  - 빠진 관점(`div data-component="missing-member-perspectives"`): 하나 이상이면 `◐ Some related members' perspectives are missing.`(◐는 `aria-hidden`), `Related members whose perspective is not in the records you can access: {n}.`, 사람마다 링크 `View {handle}'s participation reason`(href `#related-member-{member_id}`, 클릭 시 `onfollow("related-member-{member_id}")`); 0이면 관련 구성원이 있을 때 `Every related member's perspective appears in the records you can access.`, 없을 때 `No related members are recorded for this topic.`; 항상 한계 경고 `This check uses only records you can access. It is not a complete analysis.`; `members_changed`면 `Related members changed since this check. Run a new check for a current view.`
  - 근거 사용 요약(유형·개수, 단·복수 없는 형식): `Records used — perspective records: {p}, materials: {m}, related-member reasons: {r}.`
  - S-02(`crates/web/src/workbench.rs` 관련 구성원 줄): `p { id: "related-member-{member.member_id}", tabindex: "-1", "{member.handle}: {member.reason}" }`(문구 불변).
  - 성공 뒤 `crate::workbench::restore_focus("breadth-depth-heading-{새 n}")`, 폼 닫힘·입력 초기화. 재시도: 같은 `(영역, 중요도)` 목록이면 성공 전까지 같은 command id(4.1 `ask_retry` 패턴).
- 실시간: 점검 commit은 세션 stream의 `AiSession` 이벤트라 기존 알림 분기대로 소유자에게만 `ai_session`이 가고 S-03이 기존 경로로 다시 읽는다. 새 `ChangeKind`·알림 분기·SSE 매핑은 없다.
- 이해·입장·합의 비생성(AD-6·AD-10): 점검은 `AlignmentRecorded`·`StanceRecorded`·`Decision*`·S-07 질문을 만들거나 읽지 않고, 화면·prompt 어디에서도 누구의 이해 확인으로 표시하지 않는다. 결과는 claim·영역 기록을 자동으로 만들지 않는다.
- 세 backend(memory·PG·Turso)는 provenance purpose·분리·순서에서 같은 결과를 내며 공용 conformance로 고정한다. README AI 절과 e2e 목록을 갱신하고 기본값(결정 5)대로 deferred-work에 항목을 남긴다.

**Never:**

- 새 `AiSessionEvent` 변형·이벤트 필드·`DomainEvent` 변형·golden hex·migration·projection 열·`ChangeKind`를 만들거나 기존 이벤트 바이트·golden·`decide_ask`·`decide_compose_summary`·`PRIVATE_QUESTION_ASSEMBLY_VERSION`·질문 prompt 바이트를 바꾸지 않는다.
- 점검을 `facilitation_mode` 값으로 만들거나 Q&A turn으로 보이게 하거나 S-04 공유·4.3 재사용·요약·전문가 요청 출처·이후 질문 prompt 이력에 넣지 않는다.
- 중요도를 AI가 추정·표시·정렬 근거로 만들거나, 전문성 입력·AI 전문성 추정·구성원 순위를 만들지 않는다. 요청자가 볼 수 없는 구성원·기록의 존재·수·이름·관점을 결과·prompt·오류 문구·지연 분기로 드러내지 않는다(숨은 기여가 있든 없든 같은 출력).
- prompt에 handle·member id·event id·자료 본문·다른 세션 내용을 넣지 않는다. 처리 승인 없이 provider를 부르지 않는다.
- 이해 정렬·입장·합의·읽음 상태를 만들거나 바꾸지 않고, 점검 결과로 S-07 필수 질문을 만들지 않는다(엔트리 9).
- 4.7 `notification::Importance`를 재사용하지 않는다(다른 의미: 알림 중요도).

## I/O & Edge-Case Matrix

| Scenario | Input / State | Expected Output / Behavior | Error Handling |
|----------|--------------|---------------------------|----------------|
| 영역 없는 점검 | 소유자, 승인·한도 있음, 영역 0 | prompt 첫 줄 `…: 0 requested area(s)`, 이벤트 4종(마지막 질문이면 Exhausted 포함), 본문 2, AI 지정 영역만 표시, 잔여 −1 | 없음 |
| 영역·중요도 | `[A High, B 미선택]` | 요청 JSON `[{A, high}, {B, normal}]`, prompt `중요도: 높음/보통`, 화면 `Importance: High`/`Importance: Normal` | 없음 |
| AI 지정 영역 | 모델이 `requested_area: None` 항목 반환 | `Normal (default — …)`·`Source: Designated by the AI` | 없음 |
| 평가 없는 요청 영역 | 모델이 번호 2를 빠뜨림 | 영역 2 `Coverage: Not assessed by the AI` | 없음 |
| 입력 검증 | 빈 이름·81자·6개·정규화 중복 | 모델 호출·쓰기 0 | Invalid(각 문구) |
| 무효 모델 출력 | coverage 비어 있음·범위 밖·중복 번호·빈 label | 쓰기·차감 0 | InvalidModelResponse |
| 한도 | 소진 또는 일시중지 | 모델 호출 0 | BudgetExhausted |
| 처리 승인 | 승인 없음 / 호출 직전 철회 | 모델 호출 0, 쓰기 0 | Denied |
| 재시도 | 같은 command·같은 영역 | 첫 결과, 모델 호출·차감 1회 | 없음 |
| 다른 입력 | 같은 command·다른 영역/중요도 | commit 없음 | Conflict |
| 경합 | 같은 세션에 질문과 점검 동시 | 하나만 commit | Conflict |
| 관련 변경 | s1과 s2 사이 관련/제거 | 이벤트·본문·차감 0 | Conflict |
| 빠진 관점 | 관련 2명, 관찰자만 접근 가능한 기여 | `missing_members = [consultant]`, 개수 1, 상세 경로 링크 | 없음 |
| 숨은 기여 | consultant의 Only-me 자료 | prompt 바이트·구성원 결과·`records_used`·excluded 수 불변(없는 세계와 같음) | 없음 |
| 요청자 본인 | 요청자도 관련 구성원 | `considered`·prompt에 없음 | 없음 |
| 비관련·제거 구성원 | 구성원이지만 비관련 / 관련 뒤 제거 | 고려·표시·prompt 없음 | 없음 |
| 읽기 시 변경 | 점검 뒤 consultant 제거 | 링크·handle 없음, `missing_members == []`, `Related members changed …` | 없음 |
| 예산 누락 | 관점 기록이 예산 초과 | 기존 `partial-perspective`(유형·개수·링크), `records_used.perspective_records`는 들어간 수 | 없음 |
| stale | 점검이 쓴 claim의 근거 자료 개정 | `AiImpact`가 점검 id를 stale로, 결과에 기존 stale 표시 | 없음 |
| 비소유자 | 다른 구성원·비구성원·없는 세션 id로 서버 함수 | 같은 응답, 쓰기 0 | not found |
| 비공개 | 다른 구성원의 S-03·SSE·공유·재사용 | 점검 내용·존재·`ai_session` 알림 없음 | 없음 |
| 공유·재사용 차단 | 소유자가 점검 id로 S-04 Turn 선택·요약 turn·전문가 요청 출처 지정 | commit 없음 | NotFound |
| 이력 비포함 | 점검 뒤 일반 질문 | 질문 prompt에 점검 내용 없음, `private-question-v7` 불변 | 없음 |
| 질문 경로 | 모델이 질문에 coverage 반환 | 저장 답에서 비움 | 없음 |
| 이해·합의 | 점검 전후 | 이해·입장·합의 이벤트·읽기 결과 불변 | 없음 |
| 옛 데이터 | 기존 ledger·golden | 그대로 decode, `breadth_depth_checks` 빈 목록, `AiSessionWire` 키 불변 | 없음 |

</intent-contract>

## Code Map

- `crates/domain/src/ai_session.rs` -- `BREADTH_DEPTH_CHECK_PURPOSE`, `decide_breadth_depth_check`(`decide_ask` 래핑), 단위 테스트; `crates/domain/tests/ai_session.rs` -- 결정 테스트(이벤트 순서·purpose·방식 강제 `None`·소유자 불일치·한도). 새 golden 없음, `crates/domain/tests/golden/` 불변.
- `crates/application/src/ports/ai_session.rs` -- `ModelAnswer.coverage`, `CoverageFinding`, `CoverageLevel`, `CheckArea`, `AreaImportance`, `BreadthDepthCheckRequest`, `BreadthDepthCheckOutput`, `RecordsUsed`, `SessionProvenance.purpose`, `AiSessionView.breadth_depth_checks`, `split_breadth_depth_checks`; `lib.rs` re-export(타입, `check_breadth_depth`, `BREADTH_DEPTH_CHECK_PURPOSE`)
- `crates/application/src/services/breadth_depth.rs`(새), `services/mod.rs` -- 명령·검증·digest·구성원 계산 호출·결과 검증·`present_breadth_depth_checks`·`BreadthDepthCheckView`
- `crates/application/src/services/ai_session.rs` -- `record_with_id`·`decode_result` `pub(super)`, `ask_question`·`compose_summary`의 `answer.coverage.clear()`
- `crates/application/src/services/context_assembler.rs` -- 상수 3개, `breadth_depth_check`, 관점 예산 루프 helper 추출(질문 바이트 불변), 테스트
- `crates/application/src/services/workbench.rs` -- `visible_contributors`
- `crates/application/src/services/ai_impact.rs` -- 노드에 `breadth_depth_checks`
- `crates/application/src/testkit/commit_memory.rs`, `crates/adapters/src/pg/topic_store.rs`, `crates/adapters/src/turso/topic_store.rs` -- `SessionProvenance.purpose` 채움, `split_breadth_depth_checks` 호출, `AiSessionView` 필드
- `crates/application/src/testkit/conformance/persistence.rs` -- `ai_session_provenance`에 purpose 단정, 새 시나리오 `breadth_depth_check_partition` 등록
- 구조체 literal 갱신(컴파일 영향, 동작 불변) -- `ModelAnswer { .. }`(`coverage: Vec::new()`): `crates/adapters/tests/{pg_ai_session, pg_understanding, pg_workbench}.rs`, `crates/application/tests/{ai_session, expert_exchange, expert_request, expert_request_delivery, objection_impact, reuse_candidates, sharing, workbench}.rs`, `crates/server/src/test_model.rs`, `crates/server/tests/{expert_request_access, sharing_access, topic_detail_access}.rs`; `AiSessionView { .. }`(`breadth_depth_checks: Vec::new()`): `context_assembler.rs`(테스트), `conformance/persistence.rs`, `crates/application/tests/{ai_session, expert_exchange, expert_request, objection_impact, reuse_candidates, sharing}.rs`, `crates/server/tests/topic_detail_access.rs`; `SessionProvenance { .. }`(`purpose`): `conformance/persistence.rs`, `crates/application/tests/objection_impact.rs`; `RelatedMemberWire { .. }`: `services/workbench.rs`; `AiSessionWire { .. }`: `crates/web/src/routes.rs`
- `crates/adapters/src/llm.rs` -- `request.purpose == ideapot_application::BREADTH_DEPTH_CHECK_PURPOSE`일 때만 JSON schema에 `coverage`(strict: `requested_area` integer|null, `label` string, `level` enum, `note` string, 모두 required) 추가; 다른 purpose의 요청 body 바이트 불변; `crates/adapters/tests/llm_mock.rs` 테스트
- `crates/server/src/test_model.rs` -- 점검 반사(아래 가짜 모델 계약)와 위조 불가 테스트
- `crates/wire/src/lib.rs`, `crates/wire/src/workbench.rs` -- DTO; `crates/wire/tests/envelope_round_trip.rs` -- round-trip·기본값·키 집합
- `crates/web/src/breadth_depth.rs`(새), `crates/web/src/lib.rs`(mod), `crates/web/src/routes.rs`(서버 함수·`session_payload`·S-03 배치), `crates/web/src/workbench.rs`(관련 구성원 anchor)
- 테스트 -- `crates/application/tests/breadth_depth.rs`(새), `crates/server/tests/breadth_depth_access.rs`(새), `crates/server/src/sse/tests.rs`
- `e2e/breadth-depth.spec.ts`(새), `e2e/playwright.config.ts` testMatch, `README.md`(`### AI session configuration and e2e` 아래 `#### Breadth and depth check`, spec 수·설명), `_bmad-output/initiative-ideapot-shared-context/deferred-work.md`(결정 5 기본값 항목)

## Tasks & Acceptance

**Execution:**

- [ ] domain -- `BREADTH_DEPTH_CHECK_PURPOSE`·`decide_breadth_depth_check`와 테스트(이벤트 4종·마지막 질문 Exhausted, purpose 교체, `facilitation_mode` 입력이 있어도 `None`, 소유자 불일치 `OwnerMismatch`, 한도 `BudgetExhausted`); 기존 golden 무변경 확인
- [ ] application·persistence -- 포트 타입·`split_breadth_depth_checks`·`SessionProvenance.purpose`, 세 backend 채움, `AiImpact` 노드, `visible_contributors`, assembler(helper 추출 + `breadth_depth_check`), `breadth_depth.rs` 명령(검증 → guard → receipt → 판단 읽기 → 구성원·자료·관점 수집 → 조립 → 재확인 → 모델 → s2 재계산 → 결과 검증 → batch)·표시 모델, 질문·요약의 `coverage` 비움, 모든 literal 갱신; conformance `breadth_depth_check_partition`(질문 turn 1 + 점검 1 + legacy turn 1을 쓴 세션에서 세 backend가 `turns`에 질문·legacy만, `breadth_depth_checks`에 점검만(provenance purpose·순서·본문 일치), 기존 `ai_session_provenance`는 purpose `private-question`/`share-summary`)
- [ ] tests(application `breadth_depth.rs`) -- I/O 표의 모든 행을 memory로: 성공 이벤트·본문·`AiSessionView` 분리, prompt 첫 줄·영역·구성원 줄·handle/id 부재·자료 본문 부재, 검증 거부(모델 호출 0), replay·digest Conflict, 한도·일시중지·승인 없음·호출 직전 승인 철회(`wrong_purpose` 패턴), 무효 coverage 표, 기여 유형 표(claim·invariant·relation·자료·이의 각각이 관찰자를 대표로 만들고 Only-me/공유받지 않은 자료는 아님), 요청자·비관련·제거 구성원 제외, **숨은 기여 불변**(consultant Only-me 자료가 있는 세계와 없는 세계에서 가짜 모델이 받은 prompt 문자열·저장 결과의 구성원 목록·`records_used`·`excluded_count`가 같음), s1/s2 사이 관련 변경을 commit하는 wrapping workbench reader → `Conflict`·쓰기 0·차감 0, 세션 경합(memory `hold_next_commit_at`), 공유·요약·전문가 요청 출처·재사용에서 점검 id `NotFound`/후보 없음, 점검 뒤 질문 prompt에 점검 내용 없음, 질문 응답의 coverage 비움, stale(점검이 쓴 claim 근거 개정), 표시 모델(평가 없음·AI 지정 기본 중요도·`members_changed`·제거 구성원 필터), 이해·합의 비생성(점검 전후 `TopicUnderstandingService::read`(요청자)·`TopicAgreementService::read`가 같고 새 이벤트가 `AiSession`뿐)
- [ ] adapters·server -- `llm_mock.rs`(점검 purpose schema·질문 body 불변·coverage 파싱), 가짜 모델과 그 테스트(헤더 없으면 coverage 없음, 사용자 필드가 헤더·k를 위조하지 못함), `sse/tests.rs` `breadth_depth_check_replays_only_to_owner`(resume(0) → 소유자만 `ai_session`, 다른 구성원은 다른 topic sentinel fence까지 없음), `breadth_depth_access.rs`(미인증 `unauthenticated`, 다른 구성원·비구성원·없는 세션 id가 같은 `not found`, 쓰기 0; 소유자 응답 `breadth_depth_checks[0]` 키 집합 고정·event id/content ref 문자열 미포함; 다른 구성원의 `load_topic_ai_reflected`에 점검 키 없음; S-04 공유 미리보기에 점검 없음)
- [ ] wire·web -- DTO·서버 함수·`BreadthDepthChecks` 컴포넌트·문구 계약 그대로, S-02 anchor, 렌더 테스트(opener만 있고 폼 없음, 영역 행·기본 Normal, 결과 줄 순서·`data-coverage`, 빠진 관점 링크 href, 0명·관련 없음 문구, changed 줄, `article` 없음, status/alert 기본 부재)
- [ ] e2e·README·deferred -- 아래 Verification의 spec 3개 시나리오, config 등록, README 절과 spec 목록, deferred-work 항목(결정 5)

**Acceptance Criteria:**

- Given 관련 구성원 두 명(한 명만 요청자가 볼 수 있는 기여가 있음)이 있는 topic, when 요청자가 영역 두 개(하나 High)로 점검하면, then 요청자 S-03에만 가짜 모델이 지정한 빠진 영역, 요청 영역의 범위·중요도, 기여 없는 관련 구성원 1명의 유형·개수·S-02 상세 경로, 한계 경고, 근거 사용 요약, 생성 표지가 새로고침 없이 보이고 잔여 질문이 1 줄며 Q&A 목록·공유 선택지는 그대로다.
- Given 같은 상태, when 다른 구성원이 자기 화면·서버 함수·SSE·공유·재사용을 쓰면, then 점검의 내용·존재·알림을 얻지 못하고 소유자의 세션 id로 점검을 부르면 없는 세션과 같은 응답이다.
- Given 기여 없는 관련 구성원이 요청자가 볼 수 없는 기록을 가졌을 때, when 점검하면, then 결과와 prompt가 그 기록이 없을 때와 같다.
- Given 점검 전후, when 이해·입장·합의를 읽으면, then 어떤 기록도 생기거나 바뀌지 않는다.
- Given 기존 golden과 ledger 바이트, when 테스트를 돌리면, then 그대로이고 새 golden이 없다.
- Given PG·Turso compose, when 등록된 e2e 전체를 돌리면, then 모두 통과한다.

## Implementation Notes

계획대로 구현했다(새 이벤트·필드·golden·migration 없음, `crates/domain/tests/golden/` 무변경). 계획 밖 판단과 확인 사항만 적는다.

- **계층별 변경:** domain `BREADTH_DEPTH_CHECK_PURPOSE`·`decide_breadth_depth_check`; application `ports/ai_session.rs`(`ModelAnswer.coverage`, `CoverageFinding`/`CoverageLevel`, `CheckArea`/`AreaImportance`, `BreadthDepthCheckRequest`/`Output`, `RecordsUsed`, `SessionProvenance.purpose`, `AiSessionView.breadth_depth_checks`, `split_breadth_depth_checks`), `services/breadth_depth.rs`(명령·표시 모델), `context_assembler.rs`(상수 3개, 관점 예산 루프를 `take_perspectives`로 추출해 질문 prompt 바이트 불변, `breadth_depth_check`), `workbench.rs`(`visible_contributors`), `ai_impact.rs`, `ai_session.rs`(`record_with_id`·`decode_result` `pub(super)`, 질문·요약 `coverage.clear()`); 세 backend `SessionProvenance.purpose`·분리 호출; conformance `breadth_depth_check_partition`와 `ai_session_provenance`의 purpose 단정; llm `coverage` schema(점검 purpose만); 가짜 모델; wire/서버 함수 `check_topic_breadth_depth`/`session_payload`(`ai_answer_wire` 공용화); web `breadth_depth.rs`·S-02 `related-member-{handle slug}` anchor(`ideapot_wire::workbench::related_member_anchor`, 중복이면 `-2`… 접미사); README·e2e·deferred-work.
- **계획과 다른 점(작은 편차):** (1) `ContextAssembler::breadth_depth_check`의 `materials`는 `&[String]`이 아니라 `&[(ContentRef, String)]`이고 `(AssembledContext, 관점 기록 수)`를 돌려준다. 자료 제목 ref를 `used_content`에 직접 넣고(계획: `compose_summary`처럼) `records_used.perspective_records`(예산 안에 들어간 수)를 얻기 위해서다. (2) 구성원 참여 이유 ref는 증거 후보(`event_id` = 마지막 `TopicMemberRelated`)로 AD-8 필터를 거치고, 하나라도 통과하지 못하면 `Conflict`로 닫는다(관련 구성원은 항상 통과하므로 도달 불가 방어). (3) 점검 결과의 `AiSessionResult.answer`는 `None`이라 서버 함수는 결과를 쓰지 않고 `owned_ai_session` → `session_payload`로 다시 읽는다. (4) 입력 검증은 영역 개수를 이름 검사보다 먼저 판정한다(6개 + 빈 이름은 `Use at most 5 areas`). (5) `BreadthDepthChecks`는 성공 응답의 `AiSessionWire`로 `session`을 바로 갱신하고, 새 제목으로의 focus는 렌더 뒤 `use_effect`가 옮긴다(`restore_focus`는 즉시 실행이라 요소가 있어야 한다).
- **리뷰 반영(2026-11-01):** (a) `RelatedMemberWire.member_id`와 `MissingMemberPerspectiveWire.member_id`는 만들지 않는다(계약 문구와 다른 편차): S-02 모든 열람자에게 계정 id를 새로 노출하지 않도록 S-02 DOM id와 점검의 링크 href는 이미 보이는 handle만으로 만든 `related-member-{slug}`이고, 점검 wire는 `handle`만 가진다. 슬러그가 겹치면 S-02 목록 순서대로 `-2`가 붙고 점검 링크는 첫 번째를 가리킨다. (b) 영역 이름에 제어 문자(개행 포함)가 있으면 `Invalid("Keep each area name on one line")`로 거절해 prompt 줄 위조를 막는다. (c) 멱등 replay도 `ask_question`처럼 소유자·세션·topic 접근을 먼저 판정하고 접근을 잃었으면 저장 결과 대신 `NotFound`를 준다.
- **성능:** 명령은 `ask_question`과 같은 읽기 수(workbench snapshot 3: s1·모델 전·s2)이고, 표시 모델은 `session_payload`가 이미 가진 snapshot을 쓴다(`AiSessionWire` 읽기에 snapshot·읽기 추가 없음). 새 live refetch·`ChangeKind`·알림 분기 없음. 점검 commit의 세 이벤트가 소유자에게만 `ai_session` 알림 세 개를 보낸다(기존 분기).
- **알려진 한계:** 자료 제목 ref는 증거 필터를 거치지 않아 제목만 개정된 자료는 점검을 stale로 만들지 않는다(claim 근거 개정만 stale; 계획 Design Notes의 "남는 위험"과 같은 범위). `decide_breadth_depth_check` 오류는 `ask_question`처럼 `BudgetExhausted`로 접히며, 소유자 불일치는 앞 단계 `NotFound`가 먼저라 도달하지 않는다. 실제 모델의 지침 준수는 가짜 모델로 보증되지 않는다.
- **4.9 확장 여지:** 요청·결과 본문은 `BreadthDepthCheckRequest { areas }`·`BreadthDepthCheckOutput`(JSON, `serde(default)` 추가 가능)이고 prompt 버전은 `BREADTH_DEPTH_ASSEMBLY_VERSION` 상수 한 곳이다. `EvidenceUsed.assembly_version`이 v1/v2를 구분하므로 `breadth-depth-v2`와 key question 필드는 새 이벤트 없이 같은 분리 경로(`split_breadth_depth_checks`, purpose)를 쓴다.
- **검증(실행한 것):** `cargo test -p ideapot-domain`·`-p ideapot-application`(`tests/breadth_depth.rs` 20개 + assembler 5개 + 기존 전체)·`-p ideapot-wire`·`-p ideapot-web --features server --lib breadth_depth`(9개)·`-p ideapot-adapters --features llm --test llm_mock`·`-p ideapot-server --test breadth_depth_access`·`--lib breadth_depth`·`--features test-kit --bin ideapot-server test_model`(6개) 통과; PG conformance(ignored)와 Turso conformance 통과(`breadth_depth_check_partition`·`ai_session_provenance` 세 backend 같은 transcript); `cargo fmt --check`, `cargo clippy --workspace --all-targets --features ideapot-adapters/pg,ideapot-adapters/turso -- -D warnings`, `-p ideapot-server --features test-kit --all-targets`, wasm32 `-p ideapot-web --features web` clippy 무경고; PG compose e2e `breadth-depth.spec.ts` 3개 시나리오 통과. 실행하지 않은 것: 전체 workspace 테스트·xtask·전체 e2e(Turso compose 포함)·`cargo deny`/NOTICE.

## Plan Change Log

## Review Triage Log

### 2026-11-01 - Review pass (haiku-5.5 reviewer)
- verdicts: 3 findings - high 0, medium 1, low 2, false 0, maybe-false 0
  - `[medium]` `[patch]` `RelatedMemberWire.member_id`가 S-02 모든 열람자와 DOM 앵커에 계정 UUID를 노출한다(기존에는 핸들·이유뿐, 전문가 후보 id는 소유자 전용). `member_id` 제거, 핸들에서 만든 `related-member-<slug>` 앵커(충돌 시 `-2`…)로 대체. 반영.
  - `[low]` `[patch]` `validate_areas`가 개행 등 제어 문자를 허용해 프롬프트의 영역 줄을 위조할 수 있다(요청자 본인에게만 영향). 제어 문자 거부 + 위조 시도 테스트. 반영.
  - `[low]` `[patch]` 멱등 재생이 소유자·세션·토픽 권한 확인보다 먼저 결과를 돌려준다. `ask_question`처럼 권한 확인 후 재생, 접근 상실 시 NotFound + 테스트. 반영.

## Design Notes

- **명령으로 정한 이유(방식 값 대신):** 방식(4.1·4.2)은 같은 질문 입력·같은 응답 스키마·같은 turn 표시를 공유하는 지침 문단이다. 점검은 입력(영역·중요도, 질문 문장 없음)·출력(구조화한 범위 + 제품이 계산한 구성원 결과)·소비자(공유·재사용·요약·전문가 요청 출처에서 빠져야 함)가 모두 다르다. 방식 값으로 만들면 turn 소비자 여섯 곳(S-03 Q&A 번호, S-04 Turn 선택, 4.3 재사용, 요약 turn 선택, 4.4 `source_turn_id`, 질문 prompt 이력)에 각각 필터가 필요하고 하나만 빠져도 누출이다. 대신 질문 경로의 단계·오류·차감·승인을 그대로 복제하고(`ask_question`과 나란히 읽을 수 있게 같은 순서), 읽기에서 한 번 분리해 모든 기존 소비자가 변경 없이 점검을 보지 않게 했다.
- **새 이벤트를 만들지 않는 이유:** AD-10이 요구하는 출력 id·목적·수신자·모델·조립 버전·근거·권한 위치·접근 불가 개수는 기존 `EvidenceUsed`가 모두 담고 `purpose`가 이미 자유 문자열이다(`share-summary` 선례). 점검 요청과 결과 본문은 `QuestionAnswered`의 두 `ContentRef`로 충분하다. 그래서 exhaustive match·codec·golden·conformance codec 체크리스트가 필요 없다(새 변형·필드 0). 비용은 "QuestionAnswered"라는 이름이 점검에도 쓰인다는 것이고, 의미는 `EvidenceUsed.purpose`가 정한다(세 backend 공용 함수 한 곳).
- **"빠진 관점"을 제품이 계산하는 이유:** 사용자 결정대로 전문성은 기록된 관련 관계뿐이고 AI가 추정하지 않는다. 대표 여부를 모델이 말하게 하면 결정적 테스트가 불가능하고 모델이 이름을 지어낼 수 있다. 계산은 요청자가 접근할 수 있는 기록의 작성자만 보므로, 숨은 기여가 있어도 없어도 결과가 같다(존재 oracle 없음). 예산과 무관하게 계산하는 이유는 같은 기록에 대해 입력 예산 설정이 구성원 결과를 바꾸지 않게 하기 위해서다(예산 누락은 기존 D46 표시가 따로 알린다). 두 snapshot에서 같아야 commit하는 것은 사용자 결정("두 번째 snapshot 뒤 계산")의 구현이다.
- **중요도를 매칭이 아니라 번호로 잇는 이유:** 모델이 요청 영역 이름을 바꿔 말해도 요청자의 이름과 중요도가 그대로 표시되도록 `requested_area` 번호로 연결하고, 번호가 없는 항목은 AI 지정 영역으로 기본 `Normal`이다. 화면은 AI 지정 영역의 중요도가 기본값임을 문구로 밝힌다.
- **가짜 모델 계약(e2e 결정성):** `crates/server/src/test_model.rs` `FixedAnswer`는 `request.purpose == BREADTH_DEPTH_CHECK_PURPOSE`이고 prompt가 `BREADTH_DEPTH_PROMPT_PREFIX`로 시작하며 첫 줄이 `"{k} requested area(s)"`(k ≤ 5)로 해석될 때만 `coverage`를 채운다: 요청 영역 1 → `missing`, note `Synthetic depth note for requested area 1`; 요청 영역 2..k → `shallow`, note `Synthetic depth note for requested area {i}`; 이어서 AI 지정 `{ requested_area: None, label: "Operating cost", level: missing, note: "No accessible record covers operating cost." }`, `{ None, "Accessibility", missing, "No accessible record covers accessibility." }`. evidence·hypotheses·unknowns·follow_up은 기존 고정 답과 같다(방식 문단 반사는 점검 prompt에서 일어나지 않음). 헤더가 없거나 해석되지 않으면 `coverage`는 비고 서비스가 `InvalidModelResponse`로 거절한다. 사용자 필드는 첫 줄 뒤에만 오므로 헤더·k를 위조할 수 없다(테스트로 고정).
- **e2e 주의(이전 리뷰 교훈):** 문구·대소문자를 컴포넌트와 1:1로 대조하고, 같은 문구가 S-02와 S-03에 겹치지 않게 범위를 `section[data-component="breadth-depth-check"]`로 잡는다(`partial-perspective`의 `◐ Some perspectives are missing.`과 다른 문구를 쓴 이유). 버튼·입력은 exact 접근 이름(`getByLabel('Area 1', { exact: true })`, radio는 `getByRole('group', { name: 'Importance of area 1' })` 안에서)으로 찾는다. 비동기 결과는 `check_topic_breadth_depth` 응답을 기다린 뒤 단정하고, CLI 구성원 변경 뒤 패널 의존 동작 전에는 `expectTopicVersionOf`로 기다린다. 비당사자 "없음" 단정은 이후 fence 이벤트(공개 자료 등록)를 받은 뒤 한다. 결과에 `article`을 쓰지 않는다. 모든 page에 `page.setDefaultTimeout(15_000)`. 다른 구성원이 조회용으로 입력창에 쓴 문자열을 누출 검사가 자기 화면에서 찾지 않게 조회 뒤 비운다(4.6 첫 실행 실패 교훈).
- **프라이버시 리뷰 체크리스트:** (1) 점검 결과·존재가 소유자 S-03 외 어떤 DTO·SSE·S-04·4.3 재사용·요약·전문가 요청·attention(4.7)에도 나오지 않는가(`split_breadth_depth_checks` 한 곳 + 서버 테스트) (2) 고려·빠진 구성원이 s1·s2 모두에서 `expert_recipient_eligible`인 사람뿐이고 읽기 때 현재 판정으로 다시 거르는가 (3) 대표 여부가 요청자 접근 가능 기록만으로 정해져 숨은 기여가 prompt·결과·오류·`excluded_count`를 바꾸지 않는가(바이트 비교 테스트) (4) provider prompt에 handle·member id·event id·자료 본문·이전 대화가 없고 처리 승인을 조립 전·호출 직전 두 번 판정하는가 (5) wire·DOM에 event id·content ref·세션 밖 id가 없고 member id는 S-02 관련 구성원 anchor와 그 링크에만 있는가 (6) 비소유자·비구성원·없는 세션이 같은 응답·같은 처리 경로인가 (7) 이해·입장·합의 이벤트·읽기 결과가 불변인가 (8) 질문·요약 경로의 저장 답에 `coverage`가 남지 않는가.
- **선행 조건:** 4.7(attention list)이 commit된 뒤 시작하고 그 commit을 `baseline_revision`으로 둔다(둘 다 `routes.rs`·`wire/src/lib.rs`·README·playwright config를 바꾼다). 이 계획의 이름은 c850283(4.6) 기준으로 확인했고, 4.7이 같은 파일의 주변 이름을 바꿨으면 같은 의미의 최종 이름을 쓴다.
- **남는 위험:** 점검은 질문과 같은 window를 가진다(판단 뒤 commit 전에 새 stream으로 생긴 claim은 `Conflict`가 되지 않음; topic guard를 쓰면 숨은 자료 활동이 oracle이 됨). 검증된 사실 claim과 자료 본문은 모델이 보지 않으므로 "얕음/빠짐"은 그 범위의 판단이다(화면의 한계 경고·결정 2). 관련 구성원 변경은 stale이 아니라 `members_changed` 줄로만 표시된다. 실제 모델의 지침 준수는 가짜 모델 테스트로 보증되지 않는다.

**확인이 필요한 미결 항목** (plan checkpoint 아님, 아래 기본값으로 진행):

1. 영역의 정의 — 기본값: 요청자가 직접 이름 짓는 0–5개 영역(각 80자 이하)마다 `High`/`Normal`(기본 Normal)을 고르고, AI가 그 밖의 빠진 영역을 더 지정할 수 있다(항상 Normal·"default"). 대안: 제품이 정한 고정 영역 목록(목적·사용자·비용·위험 등), 또는 관련 구성원의 참여 이유를 영역으로 사용.
2. 점검이 보는 기록 범위 — 기본값: 질문 경로와 같은 관점 기록(조건·불확실성·미해결 이견·불변 조건; 검증된 사실 제외) + 접근 가능한 자료의 제목 + 보이는 관련 구성원의 참여 이유. 대안: 검증된 사실 claim·자료 본문까지 포함(새 예산 누락 종류와 표시가 필요하고 prompt가 커짐).
3. "관점이 대표됨"의 규칙 — 기본값: 요청자가 접근할 수 있는 기록 중 그 구성원이 작성한 claim·불변 조건 제안·claim 관계·현재 자료 등록·이의가 하나 이상 있으면 대표됨(예산 무관, 요청자 본인 제외). 대안: 실제 prompt에 들어간 기록만 셈(예산에 따라 결과가 달라짐), 또는 claim 검토·결정 진술도 기여로 셈.
4. 처리 승인 범위(AD-11) — 기본값: 비공개 질문과 같은 승인(`permits("openai", model_id, "demo", topic)`)을 쓰고 provider에는 참여 이유·자료 제목이 더 간다. 대안: 점검 전용 처리 목적의 별도 승인을 요구(CLI·S-12 승인 흐름 확장).
5. 점검 결과의 공유·재사용 — 기본값: 요청자 전용(S-04 공유·4.3 재사용·요약 입력·전문가 요청 출처·이후 질문 이력 모두 제외)이고, 공유 가능성은 deferred-work에 남긴다(받는 사람마다 구성원 결과를 다시 계산해야 하므로). 대안: S-04 Turn처럼 공유 허용.

## Verification

**Commands:** (`set -o pipefail`, run-owned 로그, `unset RUST_LOG`, `RUST_BACKTRACE=1`, 컨테이너에서 물려받은 `CARGO_TARGET_DIR`·`RUSTC_WRAPPER`·`SCCACHE_DIR`, cargo는 한 번에 하나)
- `cargo fmt --check`; `cargo clippy --workspace --all-targets --features ideapot-adapters/pg -- -D warnings` -- expected: exit 0
- `cargo test --workspace` -- expected: exit 0(기존 golden 무변경, 새 golden 없음)
- `DATABASE_URL=… cargo xtask conformance`; PG ignored suite -- expected: exit 0(`ai_session_provenance`·`breadth_depth_check_partition` 세 backend 같은 transcript)
- web wasm build·`cargo clippy -p ideapot-web --features web --target wasm32-unknown-unknown -- -D warnings` -- expected: exit 0
- RustFS가 있는 PG·Turso compose e2e -- expected: 전체 spec 통과. 4.7이 먼저 commit되어 27개면 새 spec 포함 28개, 4.7 없이 시작했다면 27개(README·config의 수를 그 값으로). 새 `e2e/breadth-depth.spec.ts`(계정 `tracer_owner` 요청자·`tracer_observer`·`tracer_consultant`, seed `members: [observer, consultant]`, `related: [{handle: "tracer_observer", reason: "Reviews pilot evidence {unique}"}, {handle: "tracer_consultant", reason: "Reviews pilot costs {unique}"}]`, `data_processing.approved_topics`에 topic 포함; CLI `admin workbench --as tracer_observer`로 `Topic members` 자료 `Observer evidence {unique}` 등록(관찰자 대표), `--as tracer_consultant`로 `Only me` 자료 `Hidden consultant note {unique}` 등록(요청자에게 숨은 기여); `IDEAPOT_QUESTION_LIMIT ≥ 3`):
  1. 비공개 점검·빠진 영역·빠진 관점·정렬 비생성: 소유자 세션 열기, 잔여 R 기록 → `Check breadth and depth` → 폼 → `Add area` 뒤 빈 채로 `Run check`는 alert `Name area 1 or remove it.`와 요청 0 → `Area 1` = `Pilot evidence {unique}`, `Importance of area 1`에서 `High` → `Add area`, `Area 2` = `Rollout timeline {unique}`(Normal 그대로) → `Run check`(payload `payload.request`의 키가 정확히 `areas, command_id, session_id`, `areas == [{label: "Pilot evidence {unique}", importance: "high"}, {label: "Rollout timeline {unique}", importance: "normal"}]`; 응답 `breadth_depth_checks.length == 1`, 항목 키가 정확히 `answer, areas, check_id, members_changed, missing_members, records_used`, `missing_members == [{member_id: consultantId, handle: "tracer_consultant"}]`, `records_used == {perspective_records: 0, materials: 1, related_reasons: 2}`, `turns` 수 불변) → 결과 section `Breadth and depth check 1`에 순서대로 `Private to you. Not shared, and not anyone's understanding check.`, `생성된 내용(검증 아님)`, 영역 4개(`Pilot evidence …`·`Coverage: Missing from the records you can access`·`Importance: High`·`Source: Your area`·`AI note: Synthetic depth note for requested area 1`; `Rollout timeline …`·`Coverage: Covered only briefly`·`Importance: Normal`; `Operating cost`·`Accessibility` 각각 `Importance: Normal (default — the AI does not rate importance)`·`Source: Designated by the AI`), `Missing areas: 3 (1 marked High by you).`, `◐ Some related members' perspectives are missing.`, `Related members whose perspective is not in the records you can access: 1.`, 링크 `View tracer_consultant's participation reason`(href `#related-member-{consultantId}`)만 있고 tracer_observer 링크 없음, `This check uses only records you can access. It is not a complete analysis.`, `Records used — perspective records: 0, materials: 1, related-member reasons: 2.` → `Remaining questions: R-1` → focus가 `breadth-depth-heading-1` → 링크 클릭 시 S-02 `#related-member-{consultantId}`가 보이고 `tracer_consultant: Reviews pilot costs {unique}` → 소유자 `page.content()`에 `Hidden consultant note` 없음, `Select Q&A` 선택지 수·`article` 수 불변, `/^Aligned at Topic/`·`/^Alignment held at Topic/` 없음 → 새로고침 뒤 같은 결과 → 관찰자: fence 자료 등록 뒤 `topic` 알림을 받을 때까지 `ai_session` 알림 0, 관찰자 화면·자기 `load_topic_ai_reflected` 응답에 `breadth_depth_checks` 키·`Pilot evidence {unique}`·`Operating cost` 없음, 관찰자가 소유자 세션 id로 `check_topic_breadth_depth` → `not found`(무작위 UUID와 같은 응답), 쓰기 0.
  2. 관련 변경 표시와 재점검: 1의 상태에서 CLI `admin topic-member remove … --member-handle tracer_consultant` → 소유자 화면이 새로고침 없이 `Related members changed since this check. Run a new check for a current view.`, `View tracer_consultant's participation reason` 없음, `Every related member's perspective appears in the records you can access.`(관찰자는 대표) → 영역 없이 새 점검 → `Breadth and depth check 2`의 응답 `records_used.related_reasons == 1`, `missing_members == []`, 두 번째 결과에 changed 줄 없음, 첫 결과의 changed 줄 유지.
  3. 한도(`test.setTimeout(240_000)`): 새 fixture에서 기존 질문 폼으로 `Remaining questions: 1`까지 질문 → 점검 1회로 `Remaining questions: 0` → `Check breadth and depth` 버튼 disabled, 기존 소진 안내 그대로, 점검 결과는 남음.
- 라이선스 deny와 NOTICE diff -- expected: exit 0(새 의존성 없음)
- `git diff --stat <baseline> -- crates/domain/tests/golden/` -- expected: 변경 없음

**Manual checks (if no CLI):**
- `cargo test -p ideapot-application context_assembler`의 기존 질문 prompt 단정이 helper 추출 뒤에도 바이트 그대로인지 diff로 확인한다.

## Auto Run Result

- 결과: built. 2026-11-01.
- 게이트(전부 통과): fmt, clippy(+s3/extract), workspace_test 1098 passed, local_blob, s3_blob, extraction, pg_ignored, conformance(memory/PG/Turso), xtask_verify, wasm_build, wasm_clippy, license, e2e_pg 67 passed, e2e_turso 67 passed.
- 리뷰: haiku-5.5 reviewer 1회, 3건(medium 1, low 2) 모두 패치. 핵심은 S-02에 계정 id를 노출하던 `member_id`를 제거하고 핸들 기반 앵커로 바꾼 것.
- 새 이벤트·golden·마이그레이션·의존성 없음(기존 `QuestionAnswered`/`EvidenceUsed` 재사용).
