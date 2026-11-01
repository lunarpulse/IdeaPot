---
title: '전문가 응답과 범위 있는 재사용'
type: 'feature'
ticket: '6'
created: '2026-10-31'
status: 'built'
baseline_revision: '319b5e6bec1dfa28e28bda29d5800a85bb8c4e59'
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
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-facilitation-depth/story-expert-request-delivery-plan.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-facilitation-depth/story-expert-request-record-plan.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-facilitation-depth/story-answer-reuse-plan.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-inputs-and-change/story-sharing-defaults-plan.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-inputs-and-change/story-invariant-impact-plan.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md'
warnings: ['oversized']
deferred: []
---

<intent-contract>

## Intent

**Problem:** 4.5까지 요청자는 관련 구성원 한 명에게 명료화 요청을 보내고 수신자는 "Expert requests for you"에서 그것을 읽지만, 수신자가 답하거나 "답할 수 없음"으로 남길 길이 없고 요청자는 응답을 받을 곳이 없다. 대기 요청의 철회(4.4·4.5에서 "4.6에서 정함"으로 미룸)도 없다. CAP-19는 같은 질문을 다시 묻기 전에 질문자·수신자 모두의 접근 범위 안의 기존 답을 먼저 보이고, 다른 사람의 답으로 본인의 이해를 단정하지 않기를 요구한다. 4.3의 기존 답 후보는 AI turn뿐이라 전문가의 답은 재사용되지 않는다.

**Approach:** 응답은 요청마다 하나인 새 "교환(exchange)" stream(`stream_id = request_id`)의 새 이벤트 가족 `DomainEvent::ExpertExchange`로 기록한다(facilitation 소유 새 domain 모듈 `expert_exchange`). 요청자의 비공개 세션 stream은 읽기만 하고 쓰지 않으며 commit guard에도 넣지 않는다. 수신 전문가는 4.5 목록의 요청에서 "Answer"(본문 작성 → 미리보기 → "Send answer") 또는 "Cannot answer"(선택 메모)를 한 번 고른다. 보내는 행위가 곧 명시적 공개이며(미리보기에 "Visible to: you and {요청자} only"), 그 전에는 아무것도 저장되지 않는다. 응답은 전문가 본인의 기여로 남고 요청자와 전문가 두 사람에게만 보인다(새 정책 `AccessTarget::ExpertResponse`). 전문가는 자기 답을 철회할 수 있고 요청자는 아직 응답이 없는 대기 요청을 철회할 수 있다(둘 다 질문 한도는 돌려주지 않음). 요청자는 S-03 "Expert requests you sent"에서 응답을 "Expert answer by {handle} · not your understanding check"로 실시간으로 본다. 4.3 재사용은 두 표면에서 전문가 답을 후보로 더한다: S-03 질문 칸(보는 사람 = 질문자)과 4.5 요청 작성 폼(보는 사람 = 질문자 + 고른 수신자). 후보는 같은 topic·정규화한 같은 질문(방식 무관)·철회되지 않은 답이며 모든 보는 사람이 요청과 답을 지금 읽을 수 있어야 하고, 답 이후 공통으로 보이는 맥락 변경을 이유로 보인다. 응답은 이해 정렬·입장·합의·`ContextAssembler` 입력·S-04 공유 항목 어디에도 들어가지 않으며, 더 넓은 공유 경로는 이 스토리에 만들지 않는다(유일한 미래 경로는 S-04, 결정 3).

## Boundaries & Constraints

**Always:**

- 저장(AD-2·AD-3·AD-4): 새 domain 모듈 `crates/domain/src/expert_exchange.rs`가 이벤트 유형과 교환 stream(`stream_id = request_id`)을 소유한다. `DomainEvent::ExpertExchange(expert_exchange::ExpertExchangeEvent)`, ledger `event_type` `"ExpertExchange"`(serde 외부 태그 enum, `AiSession`과 같은 매핑). 본문은 `ContentRef`(version 1)로 같은 batch의 `content_writes`에 쓴다. migration·projection 열·새 projection·`AiSessionState` 변경은 없다. `workbench_topic_of`는 새 변형에 `None`(topic workbench snapshot·`TopicSnapshotGuard`·S-02 어디에도 귀속되지 않음; 비공개 응답이 다른 구성원의 topic-guard commit을 `Conflict`로 만들지 않는다).
- 이벤트(필드 정확히, canonical은 기존 관례대로 `event_type` 포함 필드 이름순 map):
  - `ExpertAnswerRecorded { request_id, topic_id, requester_id, responder_id, answer: ContentRef, context_topic_version: u64 }`
  - `ExpertRequestDeclined { request_id, topic_id, requester_id, responder_id, note: Option<ContentRef>, context_topic_version: u64 }`
  - `ExpertAnswerWithdrawn { request_id, topic_id, requester_id, responder_id }`
  - `ExpertRequestWithdrawn { request_id, topic_id, requester_id, recipient_id }`
  - 세션 id·`source_turn_id`·질문·이유 참조는 교환 이벤트에 넣지 않는다(요청과의 연결은 `request_id`뿐이며 세션 stream의 4.4 기록이 정본이다). `context_topic_version`은 commit 시점 topic stream 버전(`facts.version`)이다.
- 수명주기(교환 상태 `ExpertExchangeStatus`, 4.4 요청 상태와 별개): 이벤트 없음 = `Open` → `Answered` | `Declined` | `RequestWithdrawn`; `Answered` → `AnswerWithdrawn`. `Declined`·`AnswerWithdrawn`·`RequestWithdrawn`은 끝 상태다(다시 답하기·수정·대상 변경 없음). 교환은 4.4 요청이 `Pending`(발송됨)일 때만 시작된다. `Unresolved` 요청에는 응답·철회가 없다(결정 6).
- 결정(domain 순수 함수, `ExchangeRequestFacts { request_id, topic_id, requester_id, recipient_id, dispatched: bool }`와 교환 상태·`TopicAccessFacts`를 받음):
  - `decide_answer`·`decide_decline`: `dispatched`이고 명령 주체 == `recipient_id`이며 `access::expert_request_visible(responder, facts, requester, responder)`(4.5: 수신자 = 현재 구성원 ∧ 현재 관련, 요청자 = 현재 구성원)가 아니면 `NotVisible`; 상태가 `Open`이 아니면 `NotOpen`; 아니면 이벤트 1개.
  - `decide_withdraw_answer`: 명령 주체 == `recipient_id` ∧ 현재 구성원이 아니면 `NotVisible`(관련 상실만으로는 자기 답 철회를 막지 않음); 상태가 `Answered`가 아니면 `NotAnswered`.
  - `decide_withdraw_request`: 명령 주체 == `requester_id` ∧ 현재 구성원 ∧ `dispatched`가 아니면 `NotVisible`; 상태가 `Open`이 아니면 `NotOpen`(이미 응답·철회된 요청은 철회하지 않음).
- 응답자 자격: 인증된 `ActorKind::Human` 주체만(아니면 `Denied`, 가장 먼저). 그 요청의 기록된 수신자 한 명만, 한 번만 응답한다. 요청자 철회는 세션 소유자 본인만.
- 원자 batch: 답·거절은 교환 stream(`request_id`, 현재 버전; 이벤트 없으면 0)과 topic stream(`AccessService::topic_decision(..).topic_version`, 같은 snapshot) expected version을 선언하고, 전문가·요청자 철회는 교환 stream만 선언한다(철회는 공개 범위를 좁히기만 한다). `topic_guard`는 `None`. 같은 요청의 답·거절·요청 철회는 교환 stream 버전 하나로 경합하고 하나만 commit된다; 패자는 이벤트 없이 `Conflict`이며 같은 command id 재시도는 새 상태로 다시 판정한다(`NotOpen`이면 `Invalid`). 요청자의 세션 stream 버전은 선언하지 않는다(설계 노트·결정 8): 읽는 사실(`ExpertRequestRecorded`의 수신자·요청자·topic, `ExpertRequestDispatched`)은 한 번 참이면 바뀌지 않는다.
- 멱등(4.4 순서: `acquire_command_guard` → `lookup_idempotent` → 새 쓰기; replay·새 commit 모두 현재 상태로 결과를 다시 읽어 만든다):
  - 답 key `{principal, "AnswerExpertRequest", request_id, command_id}`, digest SHA-256(`b"expert-answer-v1"` ‖ request_id 16B ‖ u64 BE 길이 + 답 UTF-8)
  - 거절 key `{principal, "DeclineExpertRequest", request_id, command_id}`, digest SHA-256(`b"expert-decline-v1"` ‖ request_id ‖ 메모 있으면 `1u8` + u64 BE 길이 + 메모, 없으면 `0u8`)
  - 답 철회 key `{principal, "WithdrawExpertAnswer", request_id, command_id}`, digest SHA-256(`b"expert-answer-withdraw-v1"` ‖ request_id)
  - 요청 철회 key `{principal, "WithdrawExpertRequest", request_id, command_id}`, digest SHA-256(`b"expert-request-withdraw-v1"` ‖ session_id ‖ request_id)
  - receipt `result_bytes`는 `ExpertExchangeReceipt { request_id, topic_id, session_id: Option<Uuid> }`(session_id는 요청 철회만).
- 입력 검증(읽기·commit 전): 답이 trim 후 비면 `Invalid("Write your answer")`. 거절 메모는 trim 후 비면 `None`. 본문은 받은 그대로 저장한다.
- 오류 매핑(`AiSessionCommandError` 재사용): 비인간 `Denied`; `NotVisible`·없는 요청·`Unresolved` 요청·비구성원·비수신자·비소유자 모두 같은 `NotFound`(존재 비노출); `NotOpen` `Invalid("This request is no longer open")`; `NotAnswered` `Invalid("There is no answer to withdraw")`; 경합 `Conflict`.
- 응답 가시성(AD-8, domain 단일 판정): `AccessTarget::ExpertResponse { topic, requester, responder }`를 `decide_access`에 더한다. principal이 현재 구성원이 아니면 `Deny(TopicMembership)`; principal == responder면 허용(자기 기여); principal == requester이고 `topic.members.contains(responder)`면 허용(S-04 `shared_visible`의 공유자 구성원 규칙과 같음; 응답자가 관련을 잃어도 답은 남음, 결정 4); 그 밖 `Deny(PrivateOwner)`. 공개 helper `pub fn expert_response_visible(principal, topic, requester, responder) -> bool`와 정적 래퍼 `AccessService::<dyn AccessReadPort>::expert_response_visible(principal, facts: &TopicAccessFacts, requester, responder) -> bool`. 답·거절 메모 본문은 `Answered`·`Declined`이고 이 정책을 통과할 때만 DTO에 담긴다. `AnswerWithdrawn`의 본문은 어디에도 다시 담기지 않는다(본문 삭제가 아니라 제공 중단; AD-4 삭제는 별개).
- 읽기 port(4.5 `expert_requests_addressed_to`를 대체·삭제, clean cutover): `AiSessionReadPort::expert_exchanges_for(&self, topic_id: Uuid, participant: Uuid) -> Result<ParticipantExpertExchanges, PortError>` — 한 read snapshot에서 그 topic의 모든 세션 stream(`ai_session_projection.topic_id`)을 `fold_expert_request`로 접어 `status == Pending`이고 participant가 세션 owner이거나 `recipient_id`인 요청만 남기고, 각 요청의 교환 stream(`event_type = 'ExpertExchange'`, `stream_version` 순)을 공용 helper `fold_expert_exchange`로 접는다. 본문은 그 요청들의 질문·이유와, `Answered`면 답·`Declined`면 메모만 같은 snapshot에서 채운다. 반환 `ParticipantExpertExchanges { entries: Vec<ExpertExchangeEntry>, position: LedgerPosition }`, `ExpertExchangeEntry { session_id, requester_id, topic_id, request: ExpertRequestRecord, exchange: ExpertExchangeRecord }`, 정렬 `(dispatched_at_micros desc, request_id desc)`. 권한 판정은 하지 않는다(호출자 책임, 주석). `expert_request_recipient`(4.5 알림용)는 그대로 둔다.
- 기록 모델(`ports/ai_session.rs`): `ExpertExchangeRecord { request_id, version: u64, status: ExpertExchangeStatus, responder_id: Option<Uuid>, answer_ref: Option<ContentRef>, answer: Option<String>, note_ref: Option<ContentRef>, note: Option<String>, context_topic_version: Option<u64>, responded_event_id: Option<EventId>, responded_at_micros: Option<i64>, closed_at_micros: Option<i64> }`. `fold_expert_exchange(&mut ExpertExchangeRecord, &ExpertExchangeEvent, event_id, recorded_at_micros) -> Result<(), PortError>`는 domain `expert_exchange::evolve`로 상태를 옮기고 순서 위반(끝 상태 뒤 이벤트, 다른 `request_id`)은 `PortError::Unavailable`이다. memory·PG·Turso가 같은 helper를 쓴다.
- 명령 서비스(새 `services/expert_exchange.rs`, 4.4처럼 자유 함수, `#[allow(clippy::too_many_arguments)]`): `answer_expert_request(commit, sessions, workbench, content, ids, clock, principal, topic_id, request_id, command_id, answer: String)`, `decline_expert_request(…, note: Option<String>)`, `withdraw_expert_answer(…, topic_id, request_id, command_id)` → `Result<IncomingExpertRequest, AiSessionCommandError>`(commit 뒤 `ExpertRequestDelivery::incoming_reflected`에서 그 request_id 항목을 찾아 돌려줌, 없으면 `NotFound`), `withdraw_expert_request(commit, sessions, workbench, content, ids, clock, principal, session_id, request_id, command_id) -> Result<SentExpertRequest, AiSessionCommandError>`. 판단 읽기: 답·거절·답 철회는 `topic_access_snapshot(topic_id)`(principal 비구성원이면 `NotFound`) → `expert_exchanges_for(topic_id, principal)`에서 `request_id` 항목(없으면 `NotFound`); 요청 철회는 4.4 `owned_view`(비소유자 `NotFound`) → `expert_exchanges_for(view.state.topic_id, owner)`에서 `session_id`·`request_id`가 맞는 항목(없으면 = 미해결 또는 없음 → `NotFound`). 이벤트는 `services::ai_session::record(DomainEvent::ExpertExchange(event), principal, request_id, ids, clock, command_id)`로 교환 stream에 쓴다.
- 읽기 서비스(4.5 `ExpertRequestDelivery` 확장):
  - `incoming_reflected`: 4.5의 ②를 `expert_exchanges_for(topic, viewer)`로 바꾸고 `request.recipient_id == viewer ∧ exchange.status != RequestWithdrawn`인 항목만 남긴다(나머지 두 snapshot 재검증·position 규칙은 4.5 그대로). `IncomingExpertRequest`에 `response: Option<ExpertResponseSummary>`(Open이면 `None`; 그 밖은 자기 답·메모 본문 포함, `available: true`)를 더한다.
  - 새 `sent_reflected(owner, session_id) -> Result<(Vec<SentExpertRequest>, LedgerPosition), AiSessionCommandError>`: `owned_view`(4.5에서 `pub(super)`) → 4.4 `summarize`(`pub(super)`로)로 요약 → `expert_exchanges_for(topic, owner)`를 `session_id`로 거르고 `request_id`로 결합 → 두 번째 `topic_access_snapshot`으로 `available = expert_response_visible(owner, s1) ∧ expert_response_visible(owner, s2)`(응답자 = `recipient_id`)를 다시 계산하고 `available`이 아니면 본문을 비운다 → position = `min(view.authorization_position, exchanges.position, s2.authorization_position)`. `SentExpertRequest { summary: ExpertRequestSummary, response: Option<ExpertResponseSummary> }`, `ExpertResponseSummary { status, answer: Option<String>, note: Option<String>, responded_at_micros: Option<i64>, context_topic_version: Option<u64>, available: bool }`(Open이면 `response = None`).
- 재사용(4.3 `ReuseCandidates` 확장, 새 이벤트·명령·한도 차감·모델 호출 없음, 기존 turn 경로·wire·문구 불변): `find_expert_answers(asker, recipients: &[Uuid], topic, question) -> Result<Vec<ExpertAnswerCandidateWire>, PortError>`(정규화 3자 미만이면 빈 목록), `read_expert_answer(asker, recipients, topic, request_id) -> Result<Option<ExpertAnswerCandidateWire>, PortError>`(없음·철회·권한 상실을 같은 `None`으로). 공통 수집: viewers = recipients ∪ {asker}; s1 = `workbench_snapshot`, 모든 viewer가 구성원이 아니면 빈 결과; `expert_exchanges_for(topic, asker)` 중 `exchange.status == Answered` ∧ viewers ⊆ {requester, recipient} ∧ 모든 viewer v에 `expert_request_visible(v, s1, requester, recipient) ∧ expert_response_visible(v, s1, requester, recipient)` ∧ (`find`) `normalize_question(request.question) == normalize_question(question)`(같은 wire 공용 함수; 방식은 비교하지 않음) ∧ (`read`) `request_id` 일치. 맥락 변경 이유는 4.3 `changed_events`를 경계 일반화(`&[(stream_id, boundary_event_id)]`)해 경계 = `exchange.responded_event_id`, 추가 stream = 교환 stream으로 계산하고 `common_snapshot(viewers)`의 claim·불변 조건·자료 종류만 쓴다(4.3과 같은 `ReuseContextChangeWire`). 반환 직전 s2 = `workbench_snapshot`으로 구성원·두 정책을 다시 판정한다. 사람의 답은 근거 사용 기록이 있는 AI 파생물이 아니므로 stale·lineage 판정은 적용하지 않는다(맥락 변경은 제외가 아니라 이유로 보임, 결정 5).
- 재사용 표면: S-03 질문 칸(`find_expert_answers(asker, &[asker], …)`, 4.3 목록 바로 뒤)과 4.5 작성 폼(수신자를 고르고 질문이 정규화 3자 이상일 때 `find_expert_answers(asker, &[asker, recipient], …)`). 작성 폼에는 전문가 답만 보인다(제3자의 S-04 공유 turn을 두 사람 기준으로 거르면 제3자 공유 대상의 존재 oracle이 되므로; 결정 7). 두 목록은 제출을 막지 않고 자동 사용·자동 제출이 없다.
- 이해·입장·합의 비생성(AD-6, CAP-19): 응답·거절·철회·재사용은 `AlignmentRecorded`·`StanceRecorded`·`Decision*` 등 어떤 이해·입장·합의 이벤트도 만들거나 읽지 않고, 화면은 응답을 누구의 이해 확인으로도 표시하지 않는다. 응답은 `ContextAssembler` prompt·`AiImpact`·S-04 공유 항목·`ReuseCandidates`의 turn 경로 입력이 아니다(교환 stream은 세션 view·workbench snapshot에 없음; 기존 테스트로 고정하고 새 테스트로 prompt 비포함을 확인).
- 알림(AD-15, 내용 없음, 새 `ChangeKind` 없음): `notification_topic(ExpertExchange(e)) = Some(e.topic_id)`. `notification_decision`의 새 분기 — 답·거절·답 철회: principal == responder ∧ 현재 구성원 → `ExpertRequest`; principal == requester ∧ `expert_response_visible(requester, topic, requester, responder)` → `ExpertRequest`; 그 밖 `None`. 요청 철회: principal == requester ∧ 현재 구성원 → `ExpertRequest`; principal == recipient ∧ `expert_request_visible(recipient, topic, requester, recipient)` → `ExpertRequest`; 그 밖 `None`. `AccessService::notifications`는 이 이벤트에 port 읽기를 추가하지 않는다(이벤트 필드 + topic snapshot만). 4.5의 SSE 매핑 `NotificationDecision::ExpertRequest => ChangeKind::ExpertRequest`를 그대로 쓰고 재전송·실시간 모두 전달 직전 재판정을 거친다. 응답자 제거(`TopicMemberRemoved`)는 요청자에게 기존 `Topic`이다.
- UI 위치·DOM 규칙: 4.5의 두 section 안에서만 확장하고 새 목록은 `ul/li`, `article` 금지. 폼은 버튼을 누르기 전에는 DOM에 없다(닫힌 `<details>` 사용 안 함). 새 `role="status"`·`role="alert"`는 사용자 동작의 결과·실패에서만 나타난다. 기존 문구·label·버튼 이름(4.3·4.4·4.5)은 바꾸지 않되, 응답이 있는 요청의 4.5 상태 줄은 아래 응답 상태 줄로 대체된다.
- 정확한 화면 문구(e2e가 그대로 쓴다; `{handle}`이 현재 구성원이 아니면 4.5처럼 `the recipient`/`the expert`/`the requester`):
  - 수신자 항목(`IncomingExpertRequests`, 4.5 줄 뒤): 질문 줄에 id `incoming-expert-question-{request_id}`, 상태 줄 id `incoming-expert-state-{request_id}`. `Open`: 4.5 `Pending — no response recorded yet.` + 버튼 `Answer`·`Cannot answer`(둘 다 `aria-describedby` = 질문 줄 id). 한 번에 한 폼만 열린다.
  - 답 폼: `form` `aria-label="Expert answer"`, textarea label `Your answer`, 안내 `Only {handle} will see your answer. It stays your own contribution and does not record anyone's understanding, stance or agreement.`, 버튼 `Preview answer`(submit)·`Cancel`. 빈 답은 alert `Write your answer before you preview it.`(서버 호출 없음).
  - 답 미리보기: `section` `aria-labelledby="expert-answer-preview-heading"` `data-component="expert-answer-preview"`, h3 `Answer preview`, 줄 순서대로 `To: {handle}`, `Question: {question}`, `Answer: {answer}`, `Visible to: you and {handle} only`, `Not shared with other members. You can withdraw it later, but {handle} may already have read it.`, 버튼 `Send answer`·`Edit answer`(입력 유지).
  - 거절 폼: `form` `aria-label="Cannot answer"`, textarea label `Note for {handle} (optional)`, 줄 `{handle} will see that you could not answer, and your note if you write one.`, 버튼 `Confirm cannot answer`(submit)·`Cancel`.
  - 수신자 상태 줄: `Answered — {handle} can see your answer.` + `Your answer: {answer}` + `Answered at topic version {v} · {utc} UTC`(`crate::workbench::utc`) + 버튼 `Withdraw answer` → 확인 줄 `Withdraw your answer? {handle} will no longer see it, but may already have read it.` + 버튼 `Confirm withdrawal`·`Keep answer`; `Not answered — you told {handle} you cannot answer.` + (메모 있으면) `Your note: {note}`; `Answer withdrawn — {handle} no longer sees it.`
  - 수신자 결과(section 안 status): `Answer sent to {handle}.` / `{handle} will see that you could not answer.` / `Answer withdrawn.`; 실패 alert: 서버 메시지가 `This request is no longer open`이면 `This request is no longer open.`, 답 전송 그 밖 `The answer could not be sent. Your text is kept; try again.`, 철회 그 밖 `The answer could not be withdrawn. Try again.`
  - 요청자 항목(`SentExpertRequests`, 응답 상태 줄이 4.5 Pending 줄을 대체): `Answered by {handle}.` + `Expert answer by {handle} · not your understanding check`(id `sent-expert-answer-label-{request_id}`) + `Answer: {answer}` + `Answered at topic version {v} · {utc} UTC`; `available == false`면 `Answered — this answer is no longer available.`(본문 없음); `Not answered — {handle} could not answer this request.` + (메모 있고 available) `Note from {handle}: {note}`; `Answer withdrawn by {handle}.`; `Withdrawn — you withdrew this request. The question it used is not returned.`
  - 요청 철회: 응답 없는 `Pending` 항목에만 버튼 `Withdraw request`(`aria-describedby` = 4.5 `sent-expert-question-{request_id}`) → 확인 줄 `Withdraw this request? {handle} will no longer see it. The question it used is not returned.` + 버튼 `Confirm withdrawal`·`Keep request`. 결과 status `Request withdrawn.`; 실패 alert: 서버 메시지가 `This request is no longer open`이면 `This request already has a response and cannot be withdrawn.`, 그 밖 `The request could not be withdrawn. Try again.`
  - 전문가 답 후보 목록(공용 컴포넌트 `ExpertAnswerReuse`, prop `id_prefix: "private" | "composer"`): `section` `aria-labelledby="{id_prefix}-expert-reuse-heading"`, 제목 S-03 h3 `Earlier expert answers you can see` / 작성 폼 h4 `Earlier expert answers you and {handle} can see`, `ul/li`마다 `Answered by: {author}`(id `{id_prefix}-expert-reuse-author-{index}`), `Asked by: {requester}`, `Source: An expert answer to your request` 또는 `Source: Your answer to {requester}'s request`, `Question: {question}`, `Answer: {요약 120자, 넘으면 …}`, `Answered at topic version {v}`, author ≠ You면 `An expert's answer is their own contribution — it is not your understanding check`, 변경 있으면 4.3과 같은 `Context changed since this answer: claim, invariant, material`(보이는 것만), 버튼 `Use this answer`·`Ask again`(`aria-describedby` = 작성자 줄 id). 후보가 없으면 section 없음. 질문 입력이 멈춘 뒤 600ms에 한 번 읽는다(4.3과 같음).
  - Use 결과: `section` `aria-labelledby="{id_prefix}-reused-expert-answer-heading"`, h3/h4 `Expert answer by {author} · not your understanding check`(author가 You면 `Your earlier expert answer · not an understanding check`), `Question: {question}`, `Answer: {answer 전체}`. 다시 읽기에서 없으면 status `This answer is no longer available`, 전송 실패면 목록을 다시 열고 status `Earlier answers could not be loaded. Please try again.`(4.3과 같음). `Ask again`은 목록만 닫는다(입력 유지, 자동 제출 없음).
- 명령 재시도: 같은 `(request_id, 본문)`이면 성공 전까지 같은 command id를 쓴다(4.5 `ask_retry` 패턴). 철회는 요청별 command id를 성공 전까지 유지한다.
- live 갱신: 수신자 목록은 4.5 그대로(`[ExpertRequest, Topic]`). 요청자 목록은 새 `read_sent_expert_requests_reflected(session_id, minimum)`를 `live_updates::read_reflected`로 읽고 세션 signal과 `use_minimum(Some(topic), &[ChangeKind::ExpertRequest, ChangeKind::Topic])`에 따라 다시 읽는다(4.5 컴포넌트의 `list_expert_requests` 호출을 대체; 다른 호출부가 남지 않으면 서버 함수와 그 테스트를 반영 읽기로 옮겨 삭제).
- 세 backend(memory·PG·Turso)는 새 port 메서드·fold·명령에서 같은 결과를 내며 공용 conformance 시나리오로 고정한다. README 전문가 요청 절·e2e 목록을 갱신하고, 결정 3 기본값이면 `_bmad-output/initiative-ideapot-shared-context/deferred-work.md`에 S-04 공유 후속 항목을 남긴다.

**Never:**

- 요청자의 비공개 세션 stream에 응답자의 이벤트를 쓰거나 그 stream 버전을 응답자 batch에 넣지 않는다. 응답자에게 세션 id·`source_turn_id`·요청자의 다른 turn·잔여 한도를 어떤 DTO·DOM·오류·알림으로도 주지 않는다.
- 미리보기 없는 응답 저장, 저장 후 별도 공개 단계, 요청자 이외 구성원에게의 응답 공개, S-04 공유 항목 종류 추가(결정 3 기본값), 응답의 AI 맥락 조립 입력·`EvidenceUsed` 기록, 응답 기반 AI 파생물을 만들지 않는다.
- 응답 수정·다시 답하기·대상 변경·`Unresolved` 요청 철회·철회 시 질문 한도 반환·전문가 응답에 대한 처리 승인(AD-11) 요구를 만들지 않는다.
- 응답·거절·철회·재사용으로 이해 정렬·입장·합의·읽음 상태를 만들거나 바꾸지 않고, 응답을 누구의 이해 확인으로도 표시하지 않는다.
- 비당사자·비구성원 응답을 당사자 응답과 구별 가능하게(개수·오류 문구·지연 분기) 만들지 않는다. 알림에 내용·요청 id·세션 id를 넣지 않는다. 새 `ChangeKind`·migration·projection 열·새 attention 표면(4.7)을 만들지 않는다.
- 기존 이벤트 바이트·golden hex·`decide_*`·`PRIVATE_QUESTION_ASSEMBLY_VERSION`·4.3 turn 후보 계약을 바꾸지 않는다.

## I/O & Edge-Case Matrix

| Scenario | Input / State | Expected Output / Behavior | Error Handling |
|----------|--------------|---------------------------|----------------|
| 답하기 | 대기·Open 요청, 수신자(현재 구성원 ∧ 관련), 미리보기 뒤 Send answer | `ExpertAnswerRecorded` 1개(교환 stream), 본문 1개; 요청자에게만 `expert_request` 알림; 요청자 목록에 답·귀속·"not your understanding check" | 없음 |
| 답할 수 없음 | Cannot answer, 메모 있음/없음 | `ExpertRequestDeclined`(note `Some`/`None`), 요청자에게 상태와 메모 | 없음 |
| 이중 응답 | 같은 요청에 두 번째 답·거절(다른 command) | commit 없음 | Invalid("This request is no longer open") |
| 동시 경합 | 답 vs 다른 답 / 답 vs 요청자 철회 동시 | 하나만 commit, 패자 이벤트·본문 0; 같은 command 재시도는 `NotOpen` | Conflict |
| 재시도 | 같은 command·같은 본문 | 첫 결과 replay(현재 상태), 두 번째 이벤트 없음 | 없음 |
| 다른 본문 | 같은 command·다른 digest | commit 없음 | Conflict |
| 비수신자 | 요청자·같은 topic 다른 구성원·비구성원·없는 request id | 이벤트·본문·receipt 0, 존재 비노출 | NotFound |
| 미해결 요청 | `Unresolved`에 답·거절·요청 철회 | commit 없음 | NotFound |
| 자격 상실 | 답 전 수신자 관련 해제·제거, 또는 요청자 제거 | 답할 수 없음(목록에서도 사라짐, 4.5) | NotFound |
| 확인 뒤 topic 변경 | 판단 읽기 뒤 topic stream 변경 | commit 없음 | Conflict |
| AI 주체 | non-Human | commit 없음 | Denied |
| 빈 답 | 공백 답 | commit 없음 | Invalid("Write your answer") |
| 답 철회 | `Answered`, 응답자(현재 구성원) | `ExpertAnswerWithdrawn`; 요청자 `Answer withdrawn by …`, 본문 미제공, 재사용 후보에서 제외 | 없음 |
| 철회 재시도 | `AnswerWithdrawn`·`Declined`에 답 철회 | commit 없음 | Invalid("There is no answer to withdraw") |
| 요청 철회 | 요청자, `Pending`·Open | `ExpertRequestWithdrawn`; 수신자 목록에서 사라지고 알림; 한도 불변 | 없음 |
| 응답 뒤 요청 철회 | `Answered`/`Declined` | commit 없음 | Invalid("This request is no longer open") |
| 요청자 가시성 | 응답자 관련 해제(구성원 유지) | 답 계속 보임 | 없음 |
| 응답자 제거 | `TopicMemberRemoved(응답자)` | 요청자 `Answered — this answer is no longer available.`, 본문·메모 없음, 재사용 제외, 요청자 `Topic` 알림 | 없음 |
| 다른 구성원 | 같은 topic 비당사자 | 응답 목록·본문·`expert_request` 알림 없음, 응답은 받은 것 없는 구성원과 같음 | 없음 |
| SSE 재전송 | 답 전 cursor로 재연결 | 전달 시점 사실로 재판정: 당사자만 `expert_request`, 응답자 제거 뒤 요청자 `None` | 없음 |
| 이해·합의 | 답·거절·철회·Use 전후 | 이해 정렬·입장·합의 이벤트·읽기 결과 불변 | 없음 |
| AI 맥락 | 답 뒤 요청자 비공개 질문 | prompt에 답 본문 없음, assembly version 불변 | 없음 |
| S-03 재사용 | 요청자가 대소문자·끝 구두점만 다른 같은 질문 입력 | 전문가 답 후보(Answered by·Source·질문·요약·이유), 방식 무관 | 없음 |
| 응답자 재사용 | 응답자가 같은 질문 입력 | `Source: Your answer to {requester}'s request` | 없음 |
| 작성 폼 재사용 | 요청자가 같은 전문가·같은 질문 | 두 사람 사이 답만 후보 | 없음 |
| 다른 수신자 | 요청자가 그 답을 못 본 다른 관련 구성원 선택 | 후보 없음, section 없음, 이유·개수 없음 | 없음 |
| 맥락 변경 | 답 이후 공통으로 보이는 자료·claim·불변 조건 변경 | 후보에 `Context changed since this answer: …` | 없음 |
| 숨은 변경 | 한 사람에게만 보이는 자료 변경 | 제시 여부·이유 불변 | 없음 |
| Use | 후보 선택 | 다시 읽어 전체 답 표시, 이벤트·차감·모델 호출 없음 | 철회·권한 상실 시 안내만 |
| 다른 topic | 같은 질문 다른 topic | 후보·목록·알림 없음 | 없음 |
| 옛 데이터 | 기존 ledger·golden | 그대로 decode, 교환 없음 = Open | 없음 |
| 기존 화면 | 응답·후보 없음 | 4.5 DOM·locator 불변(버튼 2개만 추가) | 없음 |

</intent-contract>

## Code Map

- `crates/domain/src/expert_exchange.rs`(새), `lib.rs` -- `ExpertExchangeEvent` 4종·serde·`CanonicalEncode`, `ExpertExchangeStatus{Open, Answered, Declined, AnswerWithdrawn, RequestWithdrawn}`, `ExpertExchangeState{status, responder_id}`(`Default` = Open), `ExchangeRequestFacts`, 명령 `AnswerExpertRequest{request_id, responder_id, answer}`·`DeclineExpertRequest{request_id, responder_id, note}`·`WithdrawExpertAnswer{request_id, responder_id}`·`WithdrawExpertRequest{request_id, requester_id}`, `ExpertExchangeError{NotVisible, NotOpen, NotAnswered}`, `decide_answer`·`decide_decline`·`decide_withdraw_answer`·`decide_withdraw_request`·`evolve`; `lib.rs`에 `pub mod expert_exchange`, `DomainEvent::ExpertExchange`, canonical arm `"ExpertExchange"`
- `crates/domain/src/access.rs` -- `AccessTarget::ExpertResponse`, `decide_access` 분기, `expert_response_visible`, `notification_topic`·`notification_decision`의 `ExpertExchange` 분기, 테스트의 `AccessTarget` 매핑 목록(관련 facts 변환 match)과 결정·알림 표 테스트
- exhaustive no-op 목록 -- `crates/domain/src/{comment.rs, artifact/mod.rs, constitution/mod.rs, substrate/mod.rs}`, `crates/domain/tests/round_opened_golden.rs`, `crates/application/src/projections/{artifact.rs, comment.rs, comment_thread.rs}`, `crates/application/src/services/{anchoring.rs, round_opening.rs(2곳)}`, `crates/application/src/ports/persistence.rs`(`workbench_topic_of` → `None`), `crates/adapters/src/pg/topic_store.rs`(`apply_topic_projection`), `crates/adapters/src/turso/topic_store.rs`(projection 적용 match)
- `crates/domain/tests/expert_exchange.rs`(새), `crates/domain/tests/expert_exchange_golden.rs`(새), `crates/domain/tests/golden/{expert_answer_recorded, expert_request_declined, expert_answer_withdrawn, expert_request_withdrawn}.canonical.hex`(새 4개)
- `crates/adapters/src/{event_wire.rs, ledger_codec.rs}` -- 이름 `"ExpertExchange"`·payload·decode; `legacy_identity.rs` 점검만(UUID 이후 도입, numeric 표현 없음); `crates/adapters/tests/event_wire.rs`에 4종 round-trip·payload 키 검증
- `crates/application/src/ports/ai_session.rs` -- `ExpertExchangeRecord`, `ExpertExchangeEntry`, `ParticipantExpertExchanges`, `fold_expert_exchange`, `AiSessionReadPort::expert_exchanges_for`(필수, 기본 구현 없음), `expert_requests_addressed_to`·`AddressedExpertRequest(s)` 삭제
- `crates/application/src/services/expert_exchange.rs`(새), `services/mod.rs`, `lib.rs` re-export(`ExpertExchangeEvent`, 명령 함수, 결과 타입) -- 명령 4개, 오류 매핑, receipt
- `crates/application/src/services/expert_request_delivery.rs` -- `incoming_reflected` port 교체·`response`, `sent_reflected`, `SentExpertRequest`, `ExpertResponseSummary`; `services/expert_request.rs` -- `summarize`를 `pub(super)`로(공개 시그니처 불변)
- `crates/application/src/services/access.rs` -- `expert_response_visible` 정적 래퍼(`notifications()`는 변경 없음: 비세션 경로가 `notification_topic`으로 처리)
- `crates/application/src/services/reuse_candidates.rs` -- `find_expert_answers`·`read_expert_answer`, `changed_events` 경계 일반화(turn 경로 결과 불변)
- `crates/application/src/testkit/commit_memory.rs`(새 메서드, 이벤트 순회), `testkit/notification_reads.rs`(`expert_exchanges_for` = `Err(PortError::Denied)`), `testkit/conformance/persistence.rs`(4.5 `expert_request_delivery_reads`를 새 메서드로 이전, 새 시나리오 `expert_exchange_lifecycle`를 그 뒤에 등록)
- `crates/adapters/src/pg/topic_store.rs`, `crates/adapters/src/turso/topic_store.rs` -- `expert_exchanges_for`(4.5 메서드의 같은 read 트랜잭션 구조 재사용: PG `begin_topic_projection_read`·`decode_recorded_row`·`snapshot_content`, Turso `catch_up_topic_projections`·`ledger_head`·`ledger::decode`·`snapshot_content`·`finish_read`; 교환 이벤트는 `stream_id IN (요청 id들) AND event_type = 'ExpertExchange'` `ORDER BY stream_id, stream_version`), 4.5 메서드 삭제
- AiSessionReadPort 테스트 fake(4.5가 고친 목록 그대로 메서드 교체, 빈 결과) -- `crates/application/tests/{ai_session.rs, reuse_candidates.rs, sharing.rs, workbench.rs, expert_request_delivery.rs}`, `crates/server/tests/{sharing_access.rs, topic_detail_access.rs}`
- `crates/wire/src/lib.rs` -- `ExpertAnswerWire{topic_id, request_id, command_id, answer}`, `ExpertDeclineWire{topic_id, request_id, command_id, #[serde(default, skip_serializing_if = "Option::is_none")] note}`, `ExpertExchangeCommandWire{topic_id, request_id, command_id}`, `ExpertResponseStateWire{Answered, Declined, AnswerWithdrawn, RequestWithdrawn}`(snake_case), `ExpertResponseWire{state, answer?, note?, responded_at_micros?, context_topic_version?, available}`(옵션은 `skip_serializing_if`), `ExpertRequestWire`·`IncomingExpertRequestWire`에 `#[serde(default, skip_serializing_if = "Option::is_none")] response: Option<ExpertResponseWire>`(Open이면 생략 → 4.5 키 집합 유지), `ExpertAnswerCandidateWire{request_id, source, author, requester, question, answer, context_topic_version, changed_context}`, `ExpertAnswerSourceWire{AnswerToYou, YourAnswer}`
- `crates/web/src/expert_request.rs`(4.5 모듈) -- 서버 함수 `answer_expert_request(request: ExpertAnswerWire) -> IncomingExpertRequestWire`, `decline_expert_request(request: ExpertDeclineWire) -> IncomingExpertRequestWire`, `withdraw_expert_answer(request: ExpertExchangeCommandWire) -> IncomingExpertRequestWire`, `withdraw_expert_request(session_id: String, request_id: String, command_id: String) -> ExpertRequestWire`, `read_sent_expert_requests_reflected(session_id: String, minimum: Option<String>) -> ReflectedReadWire<Vec<ExpertRequestWire>>`, `find_expert_answer_candidates(topic_id: String, question: String, recipient_id: Option<String>) -> Vec<ExpertAnswerCandidateWire>`, `read_expert_answer_candidate(topic_id: String, request_id: String, recipient_id: Option<String>) -> Option<ExpertAnswerCandidateWire>`(인증·gating은 4.5 수신 목록과 같음, 명령 실패는 `ai_session_failure`, 읽기 실패는 `persistence_failure`); 컴포넌트 `IncomingExpertRequests`(답·거절·철회 폼), `SentExpertRequests`(응답 줄·요청 철회·반영 읽기), `ExpertRequestComposer`(후보 목록), 새 `ExpertAnswerReuse`
- `crates/web/src/routes.rs` -- `expert_request_wire`의 `response` 채우기, S-03 질문 칸에서 `crate::sharing::ReuseAnswers` 바로 뒤에 `crate::expert_request::ExpertAnswerReuse { key: "expert-{reuse_key}", id_prefix: "private", topic_id, question, recipient_id: None }`
- `crates/application/tests/expert_exchange.rs`(새), `tests/expert_request_delivery.rs`, `tests/reuse_candidates.rs`, `tests/notifications.rs` -- 서비스·읽기·재사용·알림 테스트
- `crates/server/src/sse/tests.rs`, `crates/server/tests/expert_request_access.rs` -- 재전송·서버 함수 접근 테스트
- `e2e/expert-response.spec.ts`(새), `e2e/expert-request.spec.ts`(4.5 수신 키 단정이 Open 항목에서 그대로인지 확인만), `e2e/playwright.config.ts` testMatch, `README.md`(전문가 요청 절, spec 수 26, spec 설명), `_bmad-output/initiative-ideapot-shared-context/deferred-work.md`(결정 3 기본값이면 후속 항목)

## Tasks & Acceptance

**Execution:**

- [ ] domain -- `expert_exchange` 모듈(이벤트·상태·명령·결정·evolve·canonical), `DomainEvent::ExpertExchange`와 모든 exhaustive 목록, `AccessTarget::ExpertResponse`·`expert_response_visible`·알림 분기, 결정 표 테스트(답: 수신자 허용, 미발송·요청자·제3자·관련 해제·수신자 제거·요청자 제거 `NotVisible`, Open 아님 `NotOpen`; 거절: 같은 표 + 메모 `Some`/`None`; 답 철회: 응답자(관련 해제여도) 허용, 비구성원 `NotVisible`, Answered 아님 `NotAnswered`; 요청 철회: 요청자 Open 허용, 응답 뒤 `NotOpen`, 미발송·비소유자 `NotVisible`; evolve 전이·끝 상태), 알림 표(답·거절·철회: 응답자·요청자 `ExpertRequest`, 응답자 제거 뒤 요청자 `None`, 제3자·비구성원 `None`; 요청 철회: 요청자·현재 수신자 `ExpertRequest`, 자격 잃은 수신자 `None`), 새 golden 4개, 기존 golden 불변
- [ ] application·persistence -- `fold_expert_exchange`, `expert_exchanges_for`(memory·PG·Turso·`NotificationReads`·테스트 fake), 4.5 `expert_requests_addressed_to` 삭제와 호출부 이전, `services/expert_exchange.rs` 명령 4개(검증 → guard → receipt → 판단 읽기 → 결정 → 원자 batch → 현재 상태 표시), `ExpertRequestDelivery` `incoming_reflected`·`sent_reflected`, `ReuseCandidates` 전문가 답, conformance `expert_exchange_lifecycle`(PG 계정 FK 때문에 소유자·전문가 두 주체: 소유자 세션 요청 3개 발송 + 미해결 1개, 전문가가 1번 답·2번 거절(메모)·3번은 소유자 철회; `expert_exchanges_for`가 participant별 항목·상태·본문(답·메모만, 철회된 답 본문 없음)·version·정렬을 정확히 내고 다른 topic 요청이 없음; 1번 답 철회 뒤 상태; 두 번째 답 `NotOpen`; 답과 요청 철회를 같은 version에서 직렬 commit하면 하나만 성공·패자 `Conflict`; replay·digest Conflict; 단계별 실패 주입 rollback(이벤트·본문·receipt 0); 교환 이벤트가 `workbench_topic_of` `None`이고 topic workbench snapshot 불변이며 답 뒤에도 다른 주체의 topic-guard commit이 성공; 세 backend 같은 transcript)
- [ ] tests -- application `expert_exchange.rs`: 명령 성공·각 거부(이벤트·본문·receipt 0), 비인간 `Denied`, 확인 뒤 topic 변경 `Conflict`, 읽기 뒤 멈춘 답 A와 먼저 commit한 요청 철회 B → A `Conflict`(memory `hold_next_commit_at`), 질문 한도 불변(답·거절·철회 전후 `questions_used` 같음), 이해·입장·합의 비생성(답·거절·철회 뒤 새 이벤트가 `ExpertExchange`뿐이고 `TopicUnderstandingService::read`(요청자·응답자)와 `TopicAgreementService::read` 결과가 전후 같음), AI 맥락 비포함(답 뒤 요청자 `ask_question`의 가짜 모델 prompt에 답 marker 없음); `expert_request_delivery.rs`: 수신 항목 `response`(Open `None`, Answered·Declined·AnswerWithdrawn), 요청 철회 뒤 수신 목록 제외, `sent_reflected` 가용성(응답자 관련 해제 → available, 응답자 제거 → `available == false`·본문 없음), 두 번째 snapshot에서 응답자 제거를 commit하는 wrapping reader로 본문 제외, position = min; `reuse_candidates.rs`: 요청자 S-03 후보(정규화·방식 무관), 응답자 후보(`YourAnswer`), 작성 폼 쌍 후보, 그 답을 못 본 제3 관련 구성원과 쌍이면 빈 결과, 철회·거절·응답자 제거 시 제외, `read_expert_answer` 철회 뒤 `None`, 공통 가시 변경만 이유, 숨은 자료 변경 비누출(이유가 빈 독립 fixture), 다른 topic 제외, 기존 turn 후보 결과 불변; `notifications.rs`: `expert_exchange_events_notify_only_the_two_parties`(요청자·응답자 `[ExpertRequest…]`, 다른 구성원 `None`, 응답자 제거 뒤 요청자 `None`, port 본문 읽기 없음)
- [ ] server -- `sse/tests.rs`: `expert_answer_replays_only_to_requester_and_responder`(resume(0) → 당사자만 `expert_request` 1건, topic_id 있음, 키 4개), `removed_responder_answer_replay_gets_no_expert_request`(facts에서 응답자 제거 뒤 같은 replay에 요청자 `expert_request` 없음, 다른 topic sentinel로 순서 fence); `expert_request_access.rs`: 새 서버 함수 7개의 미인증 거부, 비수신자·bystander 답 `not found`(받은 것 없는 수신자와 같은 응답), 요청자 철회 비소유자 `not found`, 응답 JSON 키 집합 고정·세션 id/turn id 문자열 미포함, `find_expert_answer_candidates`가 bystander·제3 수신자 조합에 빈 배열
- [ ] wire·web -- DTO, 서버 함수·컴포넌트·문구 계약 그대로, 폼은 클릭 전 DOM 없음, focus 복귀(성공 뒤 `crate::workbench::restore_focus("incoming-expert-state-{request_id}")`/`"sent-expert-question-{request_id}"`), 컴포넌트 렌더 테스트(열린 항목 버튼 2개·응답 상태별 줄·후보 목록 귀속 문구·`article` 없음·status/alert 기본 부재)
- [ ] e2e·README·deferred -- 새 spec 3개 시나리오(아래 Verification), config 등록, README, deferred-work 항목

**Acceptance Criteria:**

- Given 요청자·관련 전문가·다른 관련 구성원이 있는 topic의 대기 요청, when 전문가가 미리보기 뒤 답을 보내면, then 요청자만 새로고침 없이 "Expert answer by {전문가} · not your understanding check"와 답을 보고, 다른 구성원은 답·요청 문구·`expert_request` 알림을 받지 않으며(이후 fence 이벤트까지 확인), 요청자·전문가의 이해 정렬·입장·합의 상태와 질문 한도는 그대로다.
- Given 대기 요청, when 전문가가 "Cannot answer"를 메모와 함께 고르면, then 요청자는 답할 수 없다는 상태와 메모를 보고 그 요청에는 더 답할 수 없다.
- Given 답이 있는 요청, when 전문가가 답을 철회하거나 topic에서 제거되면, then 요청자 화면·재사용 후보·`Use this answer` 다시 읽기 어디에도 답 본문이 없고 상태만 보인다.
- Given 응답 없는 대기 요청, when 요청자가 철회하면, then 수신자 목록에서 실시간으로 사라지고 그 뒤 답·거절은 `This request is no longer open`이며 질문 한도는 돌아오지 않는다.
- Given 같은 topic에서 같은 질문(대소문자·끝 구두점 차이), when 요청자가 S-03 질문 칸이나 같은 전문가를 고른 요청 작성 폼에 입력하면, then 그 전문가의 답이 작성자·출처·맥락 변경 이유와 함께 먼저 제시되고 사람이 쓰거나 다시 묻기를 고르며, 그 답을 못 본 다른 구성원을 수신자로 고르면 제시되지 않는다.
- Given 기존 golden과 ledger 바이트, when 테스트를 돌리면, then 그대로이고 새 golden 4개만 더해진다.
- Given PG·Turso compose, when 등록된 e2e 전체(새 spec 포함 26개)를 돌리면, then 모두 통과한다.

## Implementation Notes

**구현 파일(계층별)**

- domain: `expert_exchange.rs`(새; 이벤트 4종·상태·명령·`decide_*`·`evolve`·canonical), `lib.rs`(`DomainEvent::ExpertExchange`), `access.rs`(`AccessTarget::ExpertResponse`·`expert_response_visible`·`notification_topic`/`notification_decision` 분기·테스트), exhaustive no-op(`comment.rs`, `artifact/mod.rs`, `constitution/mod.rs`, `substrate/mod.rs`, `tests/round_opened_golden.rs`), 새 golden 4개(`expert_answer_recorded`·`expert_request_declined`·`expert_answer_withdrawn`·`expert_request_withdrawn`)와 `tests/expert_exchange.rs`·`tests/expert_exchange_golden.rs`. 기존 golden은 수정하지 않음.
- application: `ports/ai_session.rs`(`ExpertExchangeRecord`/`Entry`·`ParticipantExpertExchanges`·`fold_expert_exchange`·`body_refs`, `expert_exchanges_for`가 4.5 `expert_requests_addressed_to`를 대체), `ports/persistence.rs`(`workbench_topic_of` → `None`), `services/expert_exchange.rs`(새; 명령 4개), `services/expert_request_delivery.rs`(`incoming_reflected` 교체·`sent_reflected`·`ExpertResponseSummary`·`SentExpertRequest`), `services/expert_request.rs`(`require_human`·`summarize` `pub(super)`), `services/access.rs`(`expert_response_visible`), `services/reuse_candidates.rs`(`find_expert_answers`·`read_expert_answer`, `changed_events`를 `(stream, boundary)` 경계로 일반화·`changed_kinds` 추출), no-op 목록(`projections/*`, `anchoring.rs`, `round_opening.rs`), `testkit/commit_memory.rs`·`notification_reads.rs`, conformance `expert_exchange_lifecycle`(4.5 `expert_request_delivery_reads`는 새 메서드로 이전).
- adapters: `event_wire.rs`·`ledger_codec.rs`(`"ExpertExchange"`), PG/Turso `topic_store.rs`(`expert_exchanges_for`, 교환 이벤트 `stream_id = request_id AND event_type = 'ExpertExchange'`, 4.5 메서드 삭제, projection no-op).
- wire/web: `ExpertAnswerWire`·`ExpertDeclineWire`·`ExpertExchangeCommandWire`·`ExpertResponse(State)Wire`·`ExpertAnswerCandidateWire`·`ExpertAnswerSourceWire`와 두 요청 DTO의 선택 `response`; 서버 함수 7개(`list_expert_requests`는 호출부가 없어져 삭제하고 반영 읽기로 이전), `IncomingExpertRequests`·`SentExpertRequests`·`ExpertRequestComposer`·새 `ExpertAnswerReuse`, `routes.rs`(S-03 질문 칸).
- 테스트: `application/tests/{expert_exchange(새), expert_request_delivery, reuse_candidates, notifications}.rs`, `adapters/tests/event_wire.rs`, `server/src/sse/tests.rs`, `server/tests/expert_request_access.rs`, `wire/tests/envelope_round_trip.rs`, web 컴포넌트 렌더 테스트, `AiSessionReadPort` fake 이전.
- e2e·문서: `e2e/expert-response.spec.ts`(새; 3 시나리오), `e2e/playwright.config.ts`(26개), `README.md`, `deferred-work.md`(결정 3 후속 항목).

**계획 밖 결정(보수적 선택)**

1. `ExpertExchangeError`는 계획대로 3종이며, `evolve`의 순서 위반도 `NotOpen`/`NotAnswered`로 표현하고 `fold_expert_exchange`가 `PortError::Unavailable`로 바꾼다(새 오류 변형 없음).
2. 답 철회 명령은 응답자가 관련을 잃어도 commit되지만, 결과는 수신 목록에서 찾으므로 그때는 `NotFound`를 돌려준다(계획 "남는 위험"과 같은 표면 없음; 이벤트는 기록됨). 재사용·`read_expert_answer`는 `Answered` ∧ 응답자·요청자 현재 가시성만 보므로 응답자가 관련을 잃어도 요청자 단독 후보는 남고, 응답자·작성 폼 쌍은 사라진다.
3. 재사용 후보 필터에 `exchange.responder_id == request.recipient_id`와 답 본문 존재를 추가로 요구한다.
4. 웹: 새 서버 함수 7개는 미인증이면 `unauthenticated`(4.5 수신 목록의 `not found`와 다름), 후보 읽기는 4.3 `reuse_asker`를 따르며 파싱 불가 `recipient_id`는 빈 목록/`None`, 질문 한도 설정이 없으면 철회·반영 읽기는 4.5 소유자 함수처럼 `request denied`. "Cannot answer" 실패 문구는 계획에 없어 답 전송 실패 문구를 재사용한다. 계획에 없는 DOM id 추가: `incoming-expert-answer-{id}`·`-decline-{id}`·`-withdraw-{id}`, `sent-expert-withdraw-{id}`, `expert-answer-{id}`, `expert-decline-note-{id}`; 4.5 상태·질문 줄에 `restore_focus`용 id/`tabindex="-1"`. `crate::workbench::utc()`가 이미 ` UTC`로 끝나므로 시각 줄은 `Answered at topic version {v} · {utc}`로 한 번만 UTC를 표시한다. 핸들이 없을 때 대체어는 `the expert`/`The recipient`.
5. e2e 시나리오 2는 시나리오 1의 상태가 아닌 자체 fixture를 쓴다(시나리오 1이 자료를 등록하면 `changed_context`가 비어 있지 않게 되어 "material" 검증이 무의미해짐).

**검증(구현자가 실행한 것)**: `cargo test -p ideapot-domain`(새 golden·결정표·알림표), `-p ideapot-application`(memory conformance 포함), `-p ideapot-wire`, `-p ideapot-adapters`, `-p ideapot-server`, `-p ideapot-web --features server` 통과; PG conformance(`pg_persistence_conformance -- --ignored`)와 Turso conformance 통과; `cargo check --workspace --all-targets --features ideapot-adapters/pg,ideapot-adapters/turso`, `cargo fmt --check`, 변경 crate clippy(`-D warnings`)와 `cargo clippy -p ideapot-web --features web --target wasm32-unknown-unknown -- -D warnings` 통과.

**미검증**: Playwright/compose e2e(26 spec, 특히 새 `expert-response.spec.ts`와 기존 `expert-request.spec.ts`)는 실행하지 않았다(브라우저에서의 debounce·live 갱신·focus·서버 함수 요청 body·`recipient_id: None` 인코딩 미확인; spec은 `null`/생략 둘 다 허용). wasm 번들 빌드(clippy만), `cargo xtask conformance`, 라이선스 deny/NOTICE, 저장소 전체 테스트·clippy 게이트도 실행하지 않았다.

## Plan Change Log

## Review Triage Log

### 2026-11-01 - Review pass (haiku-5.5 reviewer, 2 rounds)
- verdicts: 0 findings - high 0, medium 0, low 0, false 0, maybe-false 0
  - 도메인 이벤트·커밋 안전·가시성·알림 재확인·재사용·e2e 위치자를 모두 검토했고 결함이 없다. 리뷰어 미확인: `notifications.rs`/`envelope_round_trip.rs` 일부 줄은 전체를 읽지 못함(게이트 테스트가 실행으로 확인).

## Design Notes

- **요청마다 교환 stream을 두는 이유(요청자 세션 stream 대신):** 4.4 설계 노트가 예고한 대로 응답은 응답자의 기여라 요청자의 비공개 세션 stream에 둘 수 없다. 세션 stream에 쓰면 (1) 기존 `AiSession` 알림 분기가 저장 즉시 소유자에게 `ai_session`을 보내고, (2) 소유자 `session_content`가 정책 판정 전에 답 본문을 읽으며, (3) 응답자 batch가 요청자 세션 버전을 선언해야 해서 요청자가 비공개로 질문할 때마다 응답자 commit이 `Conflict`가 된다(요청자 비공개 활동의 타이밍 oracle). 교환 stream은 facilitation의 새 aggregate가 소유하고(AD-3: 모듈 단위 소유), 답·거절·요청 철회가 한 stream 버전으로 직렬화되며, `stream_id = request_id`라 색인·migration 없이 세션 stream의 요청 메타데이터에서 찾는다. topic workbench에 귀속하지 않아(AiSession과 같음) 비공개 응답이 다른 구성원의 topic-guard commit을 깨뜨리지 않는다. 비용: 새 `DomainEvent` 변형으로 exhaustive 목록·codec·golden·conformance가 는다(epic-3 새 이벤트 체크리스트를 그대로 따름).
- **요청자 세션 stream 버전을 선언하지 않는 이유(AD-2 해석):** AD-2는 "판단에 읽은 모든 stream"의 expected version을 요구한다. 응답 판단이 세션 stream에서 읽는 사실은 `ExpertRequestRecorded`의 수신자·요청자·topic과 `ExpertRequestDispatched`의 존재뿐이고, 이 둘은 되돌리는 이벤트가 없어 한 번 참이면 영원히 참이다(fold가 중복·순서 위반을 저장 오류로 막음). 낡을 수 없는 사실이므로 덮어쓰기 위험이 없고, 선언하면 위 타이밍 oracle이 생긴다. 바뀔 수 있는 판단 입력(수신자 자격 = topic stream, 교환 상태 = 교환 stream)은 모두 선언한다. 사람이 이 해석을 승인해야 한다(결정 8).
- **"보내기 = 명시적 공개"로 정한 이유(결정 1):** 응답은 요청자가 그 전문가에게 묻고 전문가가 그 요청자에게 쓰는 글이며, 미리보기가 공개 대상("you and {요청자} only")과 철회 가능성을 보인 뒤에만 저장된다. AD-8 "공유 선택을 거친 내용만 허용된 대상에게"는 전문가–AI 대화의 비공개 기본값이고, 응답은 보내는 순간 공개 대상이 한 명으로 고정된 사람의 직접 기여다. 저장 후 별도 공개 단계를 두면 "저장됐지만 비공개인 답" 상태·공개 이벤트·공개 전 알림 억제·요청자 목록의 존재 숨김이 더 필요하고, 작성 중 초안은 클라이언트 입력과 미리보기로 충분하다(AD-13: 보호된 내용을 기기에 영속 캐시하지 않으므로 초안은 화면 상태로만 남고, 새로고침하면 사라진다).
- **철회 규칙(결정 2):** 전문가는 자기 답을 언제든 철회할 수 있고(현재 구성원이면 관련 상실과 무관), 철회 뒤 본문은 어떤 읽기·재사용에도 나오지 않는다. 이미 읽힌 사본의 회수는 약속하지 않으며 화면이 그렇게 말한다(AD-14 전달 원칙과 같은 정직성). 철회·거절은 끝 상태라 다시 답하기·수정이 없다(수정은 철회 + 새 요청). 요청자는 응답 전 대기 요청만 철회할 수 있다; 응답 뒤 철회를 허용하면 요청자가 전문가의 기여를 지우는 셈이고, `Unresolved` 철회는 4.4 발송 경로가 교환 stream을 함께 확인해야 해서 범위를 넓힌다. 질문 한도는 어느 철회에서도 반환하지 않는다(4.5 결정 3과 같음, AD-10 한도 의미 유지).
- **더 넓은 공유를 이 스토리에 만들지 않는 이유(결정 3):** 티켓은 "명시적 S-04 선택·미리보기로만 더 넓게 공유"를 경로의 제약으로 둔다. 이 스토리가 덮는 CAP-19·I4와 에픽 Done-when 4는 범위 안 재사용과 이해 비단정을 요구하고 더 넓은 공유 자체는 요구하지 않는다. S-04 항목 종류를 더하면 `SharedItem` canonical·golden, `shared_visible`가 교환 상태를 알아야 하는 시그니처 변경, 공유 받은 답의 렌더링·재사용 후보 확장, 그리고 답만 공유하고 요청자의 질문은 공유하지 않는 D45 규칙(다른 소유자의 입력을 넓히지 않음)이 필요하다. 기본값은 더 넓은 경로가 전혀 없게(누출 없음) 두고 그 설계 제약을 deferred-work에 남기는 것이다. 응답이 AI 맥락에 들어가지 않으므로 요청자가 AI 파생물을 S-04로 공유해 답을 우회 공개하는 경로도 없다.
- **요청자 가시성에 응답자 관련 여부를 요구하지 않는 이유(결정 4):** 관련 자격은 요청을 받을 자격이다. 답은 이미 쓰인 응답자의 기여이므로 S-04 공유처럼 응답자가 현재 구성원인 동안 보인다. 응답자 제거는 공유자 제거와 같이 즉시 가린다.
- **재사용 규칙(결정 5·7):** 사람의 답은 근거 사용 기록이 있는 AI 파생물이 아니어서 AD-5 stale·lineage 판정이 없다. 대신 "현재"를 철회되지 않은 답 ∧ 두 당사자의 현재 가시성으로 정하고, 답 이후 공통으로 보이는 맥락 변경은 4.3처럼 이유로만 보인다(사람이 쓸지 다시 물을지 판단). 일치 키는 같은 topic과 요청 질문의 정규화 일치이며 방식은 비교하지 않는다(요청에 방식이 없음). 보는 사람 전원이 요청 질문과 답을 지금 읽을 수 있어야 하므로 후보는 두 당사자 사이에서만 생기고 제3자 oracle이 없다. 작성 폼에 4.3 turn 후보를 함께 두지 않는 이유는 두 사람 기준 필터가 제3자 S-04 공유의 수신자 집합을 드러내기 때문이다.
- **새 알림 종류를 만들지 않는 이유:** 4.5의 `expert_request`는 "당신이 볼 수 있는 전문가 요청이 바뀜"으로 뜻을 넓혀도 받는 사람은 같은 두 당사자이고, 두 목록이 이미 그것으로 다시 읽는다. 새 종류는 클라이언트·SSE 매핑·`live_updates` 목록만 늘린다. 이벤트가 topic·당사자 id를 담아 알림 판정에 port 읽기가 필요 없다(본문 금지 경로 유지).
- **4.5 port 메서드를 대체하는 이유:** 수신자 목록·요청자 목록·명령·재사용 모두 "그 topic에서 이 사람이 당사자인 발송 요청 + 교환 상태"가 필요하다. 참여자 기준 한 메서드는 당사자에게 이미 허용된 본문만 같은 snapshot에서 읽고(4.5의 "자기에게 온 요청 본문만" 원칙의 일반화), 비슷한 열거 메서드 두 개를 남기지 않는다(clean cutover). 비용은 topic의 세션 stream 이벤트 decode로 4.5와 같다(파일럿 규모에서 허용, 색인은 후속).
- **e2e 주의(이전 리뷰 교훈):** 문구·대소문자를 컴포넌트와 1:1로 대조한다. 폼은 닫힌 `<details>`에 두지 않으므로 `form`/`disclosedForm` helper가 필요 없지만, 다른 spec 흐름에서 `<details>` 안 폼을 쓰면 `e2e/support.ts`의 `form`/`commit`을 쓴다. textarea·버튼은 exact 접근 이름으로 찾는다(`getByLabel('Your answer', {exact: true})`). 비동기 목록은 응답(`answer_expert_request`·`read_sent_expert_requests_reflected`·`find_expert_answer_candidates`)을 기다린 뒤 단정하고, CLI 구성원 변경 뒤 다른 패널에 의존하는 동작 전에는 `expectTopicVersionOf`로 그 패널의 topic 버전을 기다린다. 비당사자 "없음" 단정은 반드시 이후 fence 이벤트를 받은 뒤 한다. 시각 줄은 정확히 비교하지 않는다(`/^Answered at topic version \d+ · .+ UTC$/`). 목록에 `article`을 쓰지 않는다(기존 spec이 turn을 `article`로 셈). 모든 page에 `page.setDefaultTimeout(15_000)`.
- **남는 위험:** 이미 읽힌 답은 회수되지 않는다. 응답자가 관련을 잃으면 4.5 정책으로 요청 항목이 목록에서 사라져 화면에서 자기 답을 철회할 수 없다(명령은 허용되지만 표면 없음; 다시 관련되면 보임). 거절·철회는 되돌릴 수 없어 요청자는 새 요청(질문 1개 차감)을 보내야 한다. 같은 질문의 의역은 재사용 후보가 되지 않는다(안전한 쪽). 응답자 목록·명령·재사용이 topic의 모든 세션 stream을 읽는다.

**사용자 결정 필요** (plan checkpoint, 권장 기본값으로 진행 가능):

1. 응답 공개 시점(티켓 unknown) — 기본값: 전문가가 미리보기에서 공개 대상("you and {요청자} only")과 철회 가능성을 확인하고 "Send answer"를 누르는 것이 곧 명시적 공개다. 그 전에는 아무것도 저장되지 않고, 저장되면 요청자에게 바로 보이며 알림이 간다. 대안 A: 저장과 공개를 나눔(비공개로 저장 → 별도 "Release" 명령·`ExpertAnswerReleased` 이벤트, 공개 전 요청자에게 존재·알림 없음). 대안 B: 미리보기 없이 저장 즉시 요청자에게 보임.
2. 철회 규칙(티켓 unknown) — 기본값: 전문가는 현재 구성원인 동안 자기 답을 언제든 철회할 수 있고(본문은 이후 어디에도 제공되지 않음, 이미 읽힌 것은 회수 약속 없음), 철회·"Cannot answer"는 끝 상태다(수정·다시 답하기 없음). 요청자는 응답 전 대기 요청만 철회할 수 있다. 질문 한도는 반환하지 않는다. 대안: 철회 뒤 같은 요청에 다시 답하기 허용(응답 id·재사용 식별 추가), 또는 답 수정(새 버전 `ContentRef`·수정 이벤트).
3. 더 넓은 공유 범위 — 기본값: 4.6에는 요청자 너머로 넓히는 경로가 없다(누출 없음). 유일한 미래 경로는 S-04이며, 답 본문만(요청자의 질문·이유 제외) 응답자가 공유자로 고르고 답 철회 시 공유도 보이지 않게 하는 후속 스토리로 deferred-work에 남긴다. 대안: 4.6에 `SharedItem::ExpertAnswer { request_id, answer }`(새 golden, `shared_visible`의 교환 상태 확인, S-04 미리보기·공유 받은 답 렌더링·재사용 후보 확장)를 포함.
4. 응답자 상태 변화 — 기본값: 요청자는 응답자가 현재 구성원인 동안 답을 본다(관련 해제와 무관); 응답자 제거 시 즉시 가리고 "no longer available"을 보인다. 대안: 응답자가 관련 구성원이어야 보임(요청 정책과 같게), 또는 제거와 무관하게 계속 보임.
5. 재사용의 "현재" 규칙 — 기본값: 철회되지 않은 답 ∧ 모든 보는 사람이 요청과 답을 지금 읽을 수 있음; 답 이후 공통으로 보이는 claim·불변 조건·자료 변경은 제외가 아니라 이유로 보임; 방식 무관. 대안: 답 이후 공통 가시 변경이 하나라도 있으면 제시하지 않음(더 보수적).
6. `Unresolved` 요청 철회 — 기본값: 없음(아무에게도 보이지 않으며, 4.4 발송 경로를 바꾸지 않음). 대안: 미해결 요청도 철회(발송 batch가 교환 stream 버전을 함께 선언하도록 4.4 변경).
7. 요청 작성 폼의 후보 — 기본값: 고른 수신자와 요청자 사이의 전문가 답만 보임(4.5 결정 7을 여기서 닫음). 대안: 4.3 turn 후보(두 사람 모두에게 S-04로 공유된 제3자 turn)도 보임 — 제3자 공유 수신자 집합의 존재 oracle을 받아들여야 함.
8. AD-2 해석 — 기본값: 응답 batch는 교환 stream과 topic stream만 선언하고 요청자 세션 stream은 선언하지 않는다(읽는 사실이 단조라서; 선언하면 요청자 비공개 활동의 타이밍 oracle). 대안: 세션 stream 버전도 선언(요청자가 질문하는 순간과 겹치면 응답자가 `Conflict`로 다시 보내야 함).

## Verification

**Commands:** (`set -o pipefail`, run-owned 로그, `RUST_LOG` 해제, 컨테이너에서 물려받은 `CARGO_TARGET_DIR`)
- `cargo fmt --check`; `cargo clippy --workspace --all-targets --features ideapot-adapters/pg -- -D warnings` -- expected: exit 0
- `cargo test --workspace` -- expected: exit 0(기존 golden 무변경, 새 golden 4개 통과)
- `DATABASE_URL=… cargo xtask conformance`; PG ignored suite -- expected: exit 0(`expert_request_delivery_reads`(이전)·`expert_exchange_lifecycle` 세 backend 같은 transcript)
- web wasm build·wasm32 clippy -- expected: exit 0
- RustFS가 있는 PG·Turso compose e2e -- expected: 전체 26 spec 통과. 새 `e2e/expert-response.spec.ts`(계정 `tracer_owner` 요청자·`tracer_observer` 관련 전문가·`tracer_consultant` 다른 관련 구성원, seed `members: [observer, consultant]`, `related: [{handle: "tracer_observer", reason: "Reviews pilot evidence {unique}"}, {handle: "tracer_consultant", reason: "Reviews pilot costs {unique}"}]`, `IDEAPOT_QUESTION_LIMIT ≥ 6`, 요청 발송은 4.5 흐름(`Ask an expert about Q&A 1` → radio → `Preview request` → `Send request`)을 spec 안 helper로):
  1. 답·공개 범위·이해 비생성: 소유자 질문 1개 → 고유 질문 `Q-{unique}`로 관찰자에게 요청 → 관찰자 화면에 실시간 항목, 버튼 `Answer`·`Cannot answer` → `Answer` → 빈 Preview는 alert와 쓰기 0 → `A-{unique}` 입력 → 미리보기 줄 전부 → `Edit answer` 뒤 값 유지 → `Send answer`(payload `payload.request.{topic_id, request_id, command_id, answer}`, 응답 `response.state == "answered"`, `response` 키가 정확히 `answer, available, context_topic_version, responded_at_micros, state`) → 관찰자 status `Answer sent to tracer_owner.`·`Answered — tracer_owner can see your answer.` → 소유자 probe에 `expert_request`(topic_id 일치, 키 4개) → 소유자 목록이 새로고침 없이 `Answered by tracer_observer.`·`Expert answer by tracer_observer · not your understanding check`·`Answer: A-{unique}`, 잔여 한도는 요청 발송 직후와 같음, 소유자 화면에 `/^Aligned at Topic/`·`/^Alignment held at Topic/` 없음 → 컨설턴트: CLI 공개 자료 등록 fence의 `material` 수신 뒤 probe에 `expert_request` 없음, `page.content()`에 `Q-{unique}`·`A-{unique}` 없음, 수신 section 0개.
  2. 범위 있는 재사용: 1의 상태에서 소유자가 S-03 Question에 `q-{unique}?`(대소문자·끝 구두점 차이) 입력 → `find_expert_answer_candidates` 응답 1개(키 정확히 `answer, author, changed_context, context_topic_version, question, request_id, requester, source`, `source: "answer_to_you"`, `author: "tracer_observer"`, `requester: "You"`) → `Earlier expert answers you can see` 항목 줄 → `Use this answer` → `read_expert_answer_candidate` 뒤 `Expert answer by tracer_observer · not your understanding check`와 전체 답, 쓰기 0·잔여 불변 → 작성 폼(`Ask an expert about Q&A 1`)에서 tracer_observer 선택 + 같은 질문 → `Earlier expert answers you and tracer_observer can see` 1개 → tracer_consultant로 바꾸면 응답 `[]`, section 없음 → 관찰자가 자기 비공개 세션 질문 칸에 같은 질문 → `Source: Your answer to tracer_owner's request` → CLI 공개 자료 등록 뒤 소유자 후보에 `Context changed since this answer: material`.
  3. 거절·철회·회수(`test.setTimeout(240_000)`): 요청 R1·R2·R3·R4 발송 → 소유자가 R2 `Withdraw request` → `Confirm withdrawal` → `Request withdrawn.`·`Withdrawn — you withdrew this request. The question it used is not returned.`, 잔여 불변, 관찰자 목록에서 R2가 실시간으로 사라짐 → 관찰자가 R3 `Cannot answer` + 메모 → 소유자 `Not answered — tracer_observer could not answer this request.`·`Note from tracer_observer: …`, R3에 더는 버튼 없음 → R4 답 → `Withdraw answer` → `Confirm withdrawal` → 소유자 실시간 `Answer withdrawn by tracer_observer.`, `page.content()`에 R4 답 없음, R4 질문의 후보 응답 `[]` → R1 답 → CLI `topic-member remove`로 관찰자 제거 → 소유자 R1 `Answered — this answer is no longer available.`, R1 답 본문 없음, R1 질문 후보 `[]`, 관찰자 Topic unavailable.
- 라이선스 deny와 NOTICE diff -- expected: exit 0(새 의존성 없음)
- `git diff --stat <baseline> -- crates/domain/tests/golden/` -- expected: 새 파일 4개만, 수정 없음

## Auto Run Result

- 결과: built. 2026-11-01.
- 게이트(전부 통과): fmt, clippy(+s3/extract), workspace_test 996 passed, local_blob, s3_blob, extraction, pg_ignored, conformance(memory/PG/Turso), xtask_verify, wasm_build, wasm_clippy, license, e2e_pg 61 passed, e2e_turso 61 passed.
- e2e 첫 실행에서 `expert-response.spec.ts` 시나리오 1이 실패했다(PG·Turso 동일): 다른 구성원이 조회하려고 자기 입력창에 쓴 질문을 누출 검사가 자기 화면에서 발견한 스펙 결함이며 제품 결함이 아니다. 조회 뒤 입력창을 비우도록 고쳤고 두 스택 전체 e2e를 다시 실행해 통과했다.
- 리뷰: haiku-5.5 reviewer 2회, 결함 0건.
- 새 이벤트 `ExpertExchange` 4종과 golden 4개(기존 golden 변경 없음), 마이그레이션·의존성 없음.
