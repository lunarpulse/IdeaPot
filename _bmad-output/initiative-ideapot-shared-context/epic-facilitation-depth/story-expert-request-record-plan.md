---
title: '전문가 요청 기록과 원 세션 질문 한도의 원자적 차감'
type: 'feature'
ticket: '4'
created: '2026-10-31'
status: 'built'
baseline_revision: 'f1084d881e6a7758d176ea34174472623dede10c'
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
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-facilitation-depth/story-answer-reuse-plan.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-inputs-and-change/story-objection-plan.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-inputs-and-change/story-sharing-defaults-plan.md'
warnings: ['oversized']
deferred: []
---

<intent-contract>

## Intent

**Problem:** 비공개 AI 답변은 후속 질문(`ModelAnswer.follow_up{question, reason}`)을 제안하지만 S-03에 수동 텍스트로만 보일 뿐, 그것을 관련 전문가에게 보낼 기록이 없다. 사안·이유·대상·공개 범위·맥락 버전을 담은 요청 사실이 ledger에 없고, 전문가 질문을 원 비공개 세션의 질문 한도에 넣는 결정(OQ-4, 2026-10-31)을 동시 요청에서도 지키는 원자 경로가 없으며, 한도 소진·세션 중지 때 요청이 어떻게 남는지 정해져 있지 않다.

**Approach:** 요청은 원 비공개 AI 세션 stream에 쓰는 새 `AiSessionEvent` 두 개다: `ExpertRequestRecorded`(요청 기록)와 `ExpertRequestDispatched`(발송 = 질문 한 개 차감). 세션 소유자가 그 세션의 기존 AI turn을 출처로 지정하고 사람이 확정한 질문·이유와 관련 구성원 수신자를 보내면, 한 commit에 요청 기록과 — 한도가 남아 있고 세션이 중지되지 않았으면 — 발송 사실과 기존 `QuestionBudgetDebited`(+마지막 한 개면 `QuestionBudgetExhausted`)를 쓴다. 세션 stream의 expected version이 같은 세션의 요청·질문·요약을 한 줄로 세우므로 동시 요청이 한도를 넘지 못한다. 한도 소진·세션 중지면 요청 기록만 남고(미해결, 차감 없음) 관리자 한도 상향(`ideapot-cli admin session-limit`)과 소유자 재개(S-03) 뒤 소유자의 명시적 발송 명령(새 command id)만 그것을 대기로 옮긴다. 모델 호출·새 UI·수신자 전달은 없고 기록은 4.5 전까지 세션 소유자만 볼 수 있다.

## Boundaries & Constraints

**Always:**

- 저장 위치(AD-2·AD-3): 요청은 facilitation(`ai_session`) 모듈이 소유하는 원 세션 stream(`stream_id = session_id`)의 이벤트다. 새 이벤트는 `AiSessionEvent`의 변형이라 ledger `event_type`은 기존 `"AiSession"`이고 `event_wire`·`ledger_codec`의 serde 매핑이 그대로 처리한다. 새 `DomainEvent` 변형·`ChangeKind`·migration·projection 열은 만들지 않고 `AiSessionState`(PG·Turso `ai_session_projection` 행에서 만들어짐)도 바꾸지 않는다.
- 이벤트(필드 정확히): `ExpertRequestRecorded { session_id, owner_id, request_id, topic_id, recipient_id, question: ContentRef, reason: ContentRef, scope: ExpertRequestScope, context_topic_version: u64, source_turn_id: EventId }`, `ExpertRequestDispatched { session_id, request_id }`. `ExpertRequestScope`는 닫힌 enum이며 값은 `Recipient` 하나다(serde `"Recipient"`, canonical `encode_enum_tag("Recipient")`). canonical encoding은 기존 관례대로 `event_type`을 포함한 필드를 이름순으로 쓴다. `QuestionBudgetDebited`·`QuestionBudgetExhausted`의 필드·바이트는 그대로이고 같은 batch(같은 causation/correlation = command id)로 요청과 연결된다.
- 수명주기(4.4가 만드는 것만): `Unresolved`(미해결) = `ExpertRequestRecorded`만 있음, `Pending`(대기) = 그 뒤 `ExpertRequestDispatched`가 한 번 있음. 발송은 요청당 한 번이다. 미해결의 이유는 저장하지 않고 읽을 때 현재 상태로 계산한다(아래 읽기 모델). 전달·응답·전문가의 미해결은 4.5·4.6이 더한다.
- 한도 규칙(AD-10, OQ-4): 도메인 helper `budget_block(state) -> Option<BudgetBlock>`가 `questions_used >= question_limit`이면 `QuestionLimit`, 아니고 `exhausted && !resumed`면 `SessionPaused`를 낸다. `decide_ask`도 같은 helper와 차감 helper(`[QuestionBudgetDebited{used+1}]` + `used+1 == limit`이면 `QuestionBudgetExhausted`)를 쓰도록 바꾸되 기존 이벤트 순서·바이트는 그대로다. 요청 한 건은 질문 한 개다.
  - 생성(`decide_request_expert`): 막힘 없음 → `[Recorded, Dispatched, Debited, (Exhausted)]`; 막힘 → `[Recorded]`(차감 없음, 성공 응답 status `Unresolved`).
  - 발송(`decide_dispatch_expert_request`): 요청이 `Unresolved`가 아니면 `RequestAlreadyDispatched`; 막힘 → `BudgetExhausted`(이벤트 없음, 미해결 유지); 아니면 `[Dispatched, Debited, (Exhausted)]`.
  - 재개(`resume_ai_session`)·한도 상향(`raise_question_limit`)은 요청 상태를 바꾸지 않는다(자동 발송 없음).
- 원자 batch: expected version은 세션 stream(`view.version`, 같은 read snapshot의 상태·요청 목록과 함께 읽은 값)과 topic stream(`session_decision`의 `topic_version`; 구성원·관련 구성원 변경과 기록된 맥락 버전의 현재성을 막는다)이다. 질문·이유 본문은 새 `ContentRef`(version 1)로 같은 batch의 `content_writes`에 쓴다. `topic_guard`는 `None`(세션 stream은 workbench topic에 귀속되지 않는다). 실패하면 기록·차감·본문·receipt 어느 것도 남지 않는다.
- 동시성: 같은 세션의 요청·발송·`ask_question`·`compose_summary`는 세션 stream 버전 하나로 경합하고 하나만 commit된다. 패자는 이벤트 없이 `Conflict`이며 서비스는 자동 재시도하지 않는다. 같은 command id로 다시 보내면 새 상태로 다시 판정한다(그 사이 소진됐으면 미해결 기록이 된다). 불변식: 발송된 요청 수 + 답한 질문 수 + 요약 수 = `questions_used` ≤ `question_limit`.
- 요청자: 인증된 `ActorKind::Human` 주체여야 하고(아니면 `Denied`, AI 제안은 사람의 명령으로만 기록된다 — AD-10), `AccessService::session_decision`으로 세션 소유자이자 현재 topic 구성원이어야 한다(아니면 `NotFound`, 세션 존재 비노출).
- 수신자 자격(record·발송 시점 모두, 도메인 순수 함수 `expert_recipient_eligible(facts: &TopicAccessFacts, requester, recipient) -> bool`): `facts.members`와 `facts.related`에 모두 있고(`related ⊆ members`, `TopicMemberRemoved`가 관련도 지운다) 요청자 본인이 아니다. 실패는 원인을 가리지 않는 한 문구 `Invalid("Choose a related topic member other than yourself")`이며 기록·차감·본문이 없다. 구성원은 CLI·seed가 로그인 계정 handle로만 들이므로 구성원이면 사람이다(별도 Human 확인 없음). 수신자가 요청에 담긴 입력을 읽을 수 있는지와 전달 시점 권한 재확인은 4.5다.
- 출처: `source_turn_id`는 같은 세션 `AiSessionView.turns`에 있는 turn의 `event_id`(`QuestionAnswered` 이벤트 id, wire `turn_id`)여야 한다(아니면 `NotFound`). 그 turn에 `follow_up`이 있을 필요는 없다. 질문·이유는 사람이 확정한 텍스트이고(4.5 UI가 그 turn의 `follow_up`으로 미리 채운다) 4.4는 모델을 호출하지 않으므로 처리 승인(AD-11) 확인·`EvidenceUsed`·assembly version 변경이 없다.
- 입력 검증(읽기·commit 전): 질문·이유가 trim 후 비어 있으면 `Invalid("Write the question and the reason")`. 본문은 받은 그대로 저장한다.
- 멱등: 생성 key `{principal, "RequestExpertClarification", session_id 문자열, command_id}`, digest = SHA-256(`b"expert-request-v1"` ‖ session_id 16B ‖ recipient_id 16B ‖ source_turn_id 16B ‖ u64 BE 길이 + 질문 UTF-8 ‖ u64 BE 길이 + 이유 UTF-8). 발송 key `{principal, "DispatchExpertRequest", session_id, command_id}`, digest = SHA-256(session_id ‖ request_id). 순서는 `acquire_command_guard` → `lookup_idempotent`(같은 key 다른 digest는 기존 계약대로 `Conflict`) → 새 쓰기. receipt `result_bytes`는 `ExpertRequestReceipt{request_id, session_id, topic_id}`이고, replay와 새 commit 모두 소유자 접근을 다시 확인한 뒤 현재 세션 view에서 그 요청의 현재 상태·잔여 한도로 결과를 만든다(receipt는 불변, 상태는 현재 — `present_result`와 같은 원칙). replay는 두 번째 기록·차감을 만들지 않는다.
- 4.5 전 비공개 기본값: 요청과 본문은 세션 소유자 읽기 경로(`owned_ai_session`·`session_decision`)로만 읽힌다. 알림은 기존 `notification_decision`의 `AiSession(_)` 분기로 세션 소유자만 `NotificationDecision::AiSession`을 받고 수신자·다른 구성원은 `None`이다(코드 변경 없음, 테스트로 고정). `workbench_topic_of`가 `AiSession`에 `None`이라 topic snapshot·guard·S-02 어디에도 나타나지 않는다. 요청은 S-04 공유 대상·`ContextAssembler` prompt·`ReuseCandidates`·`AiImpact` 입력이 아니다. `source_turn_id`·세션 id는 4.5에서도 수신자에게 보이면 안 되는 내부 lineage다.
- 읽기 모델: `AiSessionView.expert_requests: Vec<ExpertRequestRecord>`(ledger 순서). `ExpertRequestRecord { request_id, recipient_id, question_ref, reason_ref, question, reason, scope, context_topic_version, source_turn_id, status, recorded_event_id, command_id, dispatched_event_id: Option<EventId> }`. memory·PG·Turso는 `ports/ai_session.rs`의 공용 fold helper `fold_expert_request(&mut Vec<ExpertRequestRecord>, &AiSessionEvent, event_id, causation_id) -> Result<(), PortError>`를 쓰고(기록 없는 발송·중복 발송은 `PortError::Unavailable` 저장 오류) 본문은 같은 read snapshot에서 채운다. application 읽기 `expert_requests`는 소유자 전용이며 `Unresolved`에만 `blocked_by`를 계산한다: 수신자 자격 상실 `RecipientUnavailable` > `QuestionLimit` > `SessionPaused`, 없으면 `None`(명시적 발송 필요).
- 진입점: application `services/expert_request.rs`의 `request_expert_clarification`, `dispatch_expert_request`, `expert_requests`; web `routes.rs` 서버 함수 `request_expert_clarification`, `send_expert_request`, `list_expert_requests`(모두 `owned_ai_session` 선확인, `state.ai_question_limit`이 없으면 "request denied"). UI·CLI·새 Playwright spec은 없다. 한도 상향은 기존 `ideapot-cli admin session-limit`, 재개는 기존 S-03 `resume_topic_ai_session`이다.
- 세 backend(memory·PG·Turso)가 같은 결과를 내며 공용 conformance 시나리오로 고정한다. README AI 세션 절에 요청과 한도·미해결·재개 뒤 명시 발송 규칙을 적는다.

**Never:**

- 모델 호출, AI가 요청 문안을 새로 생성하는 단계, 요청용 `EvidenceUsed`, 처리 승인 요구를 만들지 않는다.
- 수신자 후보 제안·미리보기·전달·수신자 읽기 경로·수신자 알림(4.5), 전문가 응답(4.6), S-03 화면 변경, 요청 취소·수정·대상 변경을 만들지 않는다.
- 재개·한도 상향 때 자동 발송, 한도 면제, 미해결 기록의 차감, replay의 이중 차감을 만들지 않는다.
- 기존 이벤트 바이트·golden hex·`decide_ask`의 이벤트 순서·`PRIVATE_QUESTION_ASSEMBLY_VERSION`을 바꾸지 않는다. migration·projection 열·새 `DomainEvent` 변형·새 `ChangeKind`를 만들지 않는다.
- 수신자 id가 계정·구성원·관련 구성원 중 무엇에 해당하지 않는지 구분해 알리지 않고, 비소유자에게 세션·요청의 존재를 드러내지 않는다.

## I/O & Edge-Case Matrix

| Scenario | Input / State | Expected Output / Behavior | Error Handling |
|----------|--------------|---------------------------|----------------|
| 요청(한도 있음) | 소유자, 관련 구성원 수신자, 세션 turn, 질문·이유, used < limit | `Recorded`+`Dispatched`+`Debited`; 상태 대기, remaining − 1 | 없음 |
| 마지막 한 개 | used = limit − 1 | 위 + `QuestionBudgetExhausted`; 이후 질문·요청은 막힘 | 없음 |
| 한도 소진 | used ≥ limit | `Recorded`만, 미해결(`QuestionLimit`), 차감 없음 | 없음(status `Unresolved`) |
| 세션 중지 | 상향 뒤 재개 전(exhausted ∧ ¬resumed) | `Recorded`만, 미해결(`SessionPaused`) | 없음 |
| 상향·재개 뒤 발송 | 미해결 요청, 새 command id | `Dispatched`+`Debited`(+`Exhausted`); 대기 | 없음 |
| 막힌 채 발송 | 상향만 했거나 아무것도 안 함 | commit 없음, 미해결 유지 | BudgetExhausted |
| 재개·상향만 | resume·raise | 요청 상태 불변 | 없음 |
| 대기 요청 재발송 | `Pending` | commit 없음 | Invalid("This request was already sent") |
| 동시 요청 | 남은 한도 k, N > k 동시 | 차감 합계 ≤ limit; 패자는 이벤트 없이 실패; 재시도는 다시 판정(소진이면 미해결 기록) | Conflict |
| 요청 vs 질문 | 같은 세션 `ask_question`과 동시 | 하나만 commit | Conflict |
| 재시도 | 같은 command·같은 입력 | 첫 요청 replay(현재 상태), 두 번째 기록·차감 없음 | 없음 |
| 다른 입력 | 같은 command·다른 digest | commit 없음 | Conflict |
| 부적격 수신자 | 비구성원·관련 아님·본인·다른 topic에만 관련·없는 id | 기록·차감·본문 없음 | Invalid(한 문구) |
| 발송 시 부적격 | 기록 뒤 관련 해제·구성원 제거 | commit 없음, 미해결(`RecipientUnavailable`) | Invalid(한 문구) |
| 출처 없음 | 다른 세션·없는 turn id | commit 없음 | NotFound |
| 빈 입력 | 질문·이유 공백 | commit 없음 | Invalid |
| 비소유자 | 다른 구성원·제거된 소유자 | commit 없음, 존재 비노출 | NotFound |
| AI 주체 | non-Human | commit 없음 | Denied |
| 구성원 경합 | 확인 뒤 topic stream 변경 | commit 없음 | Conflict |
| commit 실패 | 단계별 실패 주입 | 기록·차감·본문·receipt 없음; 같은 command 재시도는 한 번만 성공 | Storage |
| 가시성 | 수신자·다른 구성원 | 알림 `None`, 세션·요청 읽기 불가 | NotFound |
| 다른 topic | topic B | 이벤트·알림·snapshot 변화 없음 | 없음 |
| 옛 데이터 | 기존 ledger·golden | 그대로 decode, `expert_requests` 빈 목록 | 없음 |

</intent-contract>

## Code Map

- `crates/domain/src/ai_session.rs` -- `ExpertRequestScope`, `ExpertRequestStatus{Unresolved, Pending}`, 명령 `RequestExpert{session_id, owner_id, request_id, recipient_id, question, reason, scope, source_turn_id}`·`DispatchExpertRequest{session_id, owner_id, request_id}`, `ExpertRequestFacts{request_id, recipient_id, status}`, 이벤트 2종, `BudgetBlock`·`budget_block`, 차감 helper(`decide_ask` 공유), `expert_recipient_eligible`, `decide_request_expert(state, facts, command)`(맥락 버전은 `facts.version`에서 채움), `decide_dispatch_expert_request(state, facts, request, command)`, 새 `AiSessionError::{RecipientIneligible, RequestAlreadyDispatched}`, `evolve` no-op 분기, canonical encoding
- `crates/domain/tests/ai_session.rs`, `crates/domain/tests/ai_session_golden.rs`, `crates/domain/tests/golden/ai_expert_request_recorded.canonical.hex`·`ai_expert_request_dispatched.canonical.hex`(새) -- 결정·fold 테스트, 새 golden 2개
- `crates/application/src/ports/ai_session.rs` -- `ExpertRequestRecord`, `AiSessionView.expert_requests`, `fold_expert_request`
- `crates/application/src/services/expert_request.rs`(새), `services/mod.rs`, `services/ai_session.rs`(`record`·`principal_id`·`map_commit`·`hash`·`decode`를 `pub(super)`로 공유), `lib.rs` re-export -- 생성·발송·읽기, 결과 타입 `ExpertRequestSummary`·`ExpertRequestBlock`, 오류 매핑
- `crates/application/src/testkit/commit_memory.rs`, `testkit/conformance/persistence.rs` -- memory fold, 새 시나리오 `expert_request_budget`를 `run`에 등록
- `crates/adapters/src/pg/topic_store.rs`, `crates/adapters/src/turso/topic_store.rs` -- `session_content` fold·본문 snapshot, `update_ai_session_projection`의 새 변형 no-op 분기
- `crates/adapters/src/{event_wire.rs,ledger_codec.rs,legacy_identity.rs}` -- 점검만(serde enum 경로, 새 이벤트는 UUID 이후 도입이라 numeric 표현 없음), `crates/adapters/tests/event_wire.rs`에 round-trip·payload 검증 테스트
- `AiSessionView` literal(`services/context_assembler.rs` 테스트, `tests/{ai_session,sharing}.rs`, `server/tests/topic_detail_access.rs`)과 `server/tests/sharing_access.rs`의 로컬 exhaustive fold -- 컴파일 영향
- `crates/wire/src/lib.rs` -- `ExpertRequestCreateWire{session_id, command_id, recipient_id, source_turn_id, question, reason}`, `ExpertRequestWire{request_id, session_id, topic_id, recipient_id, question, reason, scope, context_topic_version, source_turn_id, status, blocked_by, remaining}`, `ExpertRequestStatusWire`, `ExpertRequestBlockWire`
- `crates/web/src/routes.rs` -- 서버 함수 3개, `ai_session_failure` 재사용
- `crates/application/tests/expert_request.rs`(새), `tests/notifications.rs`, `crates/server/tests/sharing_access.rs` -- 서비스·알림·서버 함수 접근 테스트
- `README.md` -- AI session configuration 절

## Tasks & Acceptance

**Execution:**

- [ ] domain -- 이벤트·명령·scope·status·`budget_block`·차감 helper(`decide_ask` 바이트 불변)·수신자 자격·두 결정 함수, 새 golden 2개, 기존 golden·옛 바이트 decode 그대로
- [ ] application·persistence -- `AiSessionView.expert_requests`와 공용 fold, memory·PG·Turso fold·no-op 분기, `services/expert_request.rs`(검증 → guard → receipt → 접근 → 자격 → 결정 → 원자 batch → 현재 상태 표시), 세 backend conformance 시나리오
- [ ] tests -- 도메인 결정 표(한도 있음·마지막·소진·중지·재발송·부적격·소유자 불일치), 서비스 테스트(결정적 경합: 읽기 뒤 멈춘 요청 A와 먼저 commit한 요청·질문 B → A `Conflict`; N 동시 요청 불변식; replay·digest Conflict; 단계별 실패 rollback; 부적격·출처 없음·빈 입력·비소유자·AI 주체 시 이벤트·content·receipt 0; 상향만·재개만·상향+재개+발송; 다른 topic 무변화), 알림(소유자 `AiSession`, 수신자·구성원 `None`), codec round-trip
- [ ] wire·web -- DTO, 서버 함수 3개, 서버 함수 접근 테스트(미인증, 비소유자·수신자 NotFound, 소유자 생성·목록, 소진 시 `Unresolved`)
- [ ] README -- 전문가 요청이 같은 세션 한도를 쓰고, 소진·중지 시 미해결로 남으며, `admin session-limit` 상향과 S-03 재개 뒤 명시 발송만 진행한다는 설명

**Acceptance Criteria:**

- Given 한도가 k 남은 세션, when N > k개의 요청을 동시에 보내고 실패한 것을 같은 command id로 다시 보내면, then 대기 요청은 정확히 k개이고 `questions_used = question_limit`이며 나머지는 미해결이고 memory·PG·Turso가 같은 결과다.
- Given 한도 소진 또는 중지된 세션, when 요청하면, then 미해결 기록만 남고 차감이 없으며, 관리자 상향과 소유자 재개 뒤 명시적 발송에서만 대기가 되고 상향·재개만으로는 바뀌지 않는다.
- Given 부적격 수신자·없는 출처 turn·빈 입력·비소유자·AI 주체, when 요청하면, then 기록·차감·본문·receipt가 없다.
- Given 요청 기록, when 수신자와 다른 구성원이 알림을 받거나 세션·요청을 읽으려 하면, then 아무것도 받거나 보지 못하고 소유자만 `AiSession` 알림을 받는다.
- Given 같은 command 재시도, then 첫 요청이 현재 상태로 replay되고 두 번째 차감이 없으며, 입력이 다르면 `Conflict`다.
- Given commit 단계 실패, then 기록·차감·본문·receipt 어느 것도 남지 않는다.
- Given 기존 golden과 ledger 바이트, when 테스트를 돌리면, then 그대로이고 새 이벤트 2개만 새 golden을 더한다.
- Given PG·Turso compose, when 등록된 e2e 전체를 돌리면, then 모두 통과한다(새 spec 없음, S-03 흐름 불변).

## Implementation Notes

- 도메인: `AiSessionEvent::{ExpertRequestRecorded, ExpertRequestDispatched}`, `ExpertRequestScope::Recipient`, `ExpertRequestStatus`, `BudgetBlock`/`budget_block`, 공용 차감 helper(`decide_ask`는 이벤트 순서·바이트 불변), `expert_recipient_eligible`, `decide_request_expert`, `decide_dispatch_expert_request`. 새 golden 2개만 추가했고 기존 hex는 그대로다. 발송 결정의 검사 순서는 이미 발송됨 → 수신자 자격 → 한도다.
- 응용: `services/expert_request.rs`(생성·발송·목록)와 `fold_expert_request`(memory·PG·Turso 공용). `AiSessionState`·migration·projection 열은 변경 없음. 발송·생성의 expected version은 topic stream(`session_decision.topic_version`)과 세션 stream(`view.version`)이며 `topic_guard`는 `None`. 읽기·replay 표시는 모두 `owned_view`(소유자 접근 확인 후 같은 view)를 거친다.
- 오류 매핑(`AiSessionCommandError` 재사용): 비인간 주체 `Denied`(가장 먼저), 빈 입력·부적격 수신자·재발송은 `Invalid`, 비소유자·없는 출처 turn·없는 요청 `NotFound`, 막힌 발송 `BudgetExhausted`, 경합 `Conflict`.
- 편차(웹 계약): 화면이 쓰는 turn 식별자는 기존 `AiSessionTurnWire.turn_id`(= 답변 content id)라서 서버 함수는 그 값을 받아 서버에서 해당 turn의 `event_id`로 바꿔 서비스에 넘기고, `ExpertRequestWire.source_turn_id`도 같은 `turn_id`로 되돌려 보낸다. 서비스·ledger의 `source_turn_id`는 계획대로 `QuestionAnswered` 이벤트 id다.
- 편차(테스트 위치): 서버 함수 접근 테스트는 전역 `AppState`를 독립 프로세스에서 쓰려고 `crates/server/tests/expert_request_access.rs`에 두었다(`sharing_access.rs`에는 로컬 exhaustive fold만 새 변형을 추가). 서비스 테스트는 `crates/application/tests/expert_request.rs`, 알림은 `tests/notifications.rs`, codec은 `crates/adapters/tests/event_wire.rs`.
- conformance 시나리오 `expert_request_budget`: 단계별 실패 rollback(본문·receipt 포함), 원자 차감, replay·digest Conflict, 부적격 수신자 한 문구, 소유자·사람 한정, 4개 동시 요청(모두 같은 버전을 읽게 한 뒤 직렬 commit; 승자 1, 패자 `Conflict`; 같은 command id 재시도) 불변식, 소진·중지·상향만·재개만·상향+재개+명시 발송, 수신자 이탈 우선순위, 확인 뒤 topic 변경·세션 쓰기 경합. PG는 계정 FK 때문에 구성원을 소유자 외 fixture 계정 하나(전문가)만 쓴다.

## Plan Change Log

- 2026-10-31: Design Notes의 "사용자 결정 필요" 다섯 항목은 계획이 권한 기본값으로 진행하고, 사용자는 4.5 plan checkpoint(전달·미리보기)에서 뒤집을 수 있다. 4.4는 plan checkpoint가 아니다.

## Review Triage Log

### 2026-10-31 - Review pass (haiku-5.5 reviewer)
- verdicts: 3 findings - high 0, medium 0, low 3, false 0, maybe-false 0
  - `[low]` `[defer]` commit 뒤 `present`가 `owned_view`를 다시 읽어 그 사이 소유자 권한이 회수되면 commit된 명령이 NotFound를 돌려주고 replay도 같다. 노출은 없고 오류 문구만 부정확하다. 문서화하고 받아들인다(commit된 이벤트로 요약 만들기는 후속).
  - `[low]` `[patch]` 메모리 `hold_next_commit_at`이 `_stage`를 무시하는 점이 문서에 없었다. patch: 주석으로 밝혔다.
  - `[low]` `[reject]` 새 conformance의 전문가 fallback id(`999_999`)가 도달할 수 없다는 지적은 틀렸다 — 메모리 harness는 보조 fixture 주체가 없어 fallback을 쓴다(`expect`로 바꾸자 gate의 메모리 conformance가 실패해 되돌렸다). 대신 이유를 주석으로 남겼다.

## Design Notes

- **원 세션 stream에 두는 이유:** 한도는 세션 stream의 사실이고 OQ-4 결정으로 요청이 그 한도를 쓴다. 요청 기록과 차감이 한 stream이면 expected version 하나가 요청·질문·요약을 모두 직렬화해 한도를 넘는 차감이 구조적으로 불가능하다(AD-2·AD-10). 별도 요청 stream도 같은 batch에 세션 stream 버전을 넣으면 안전하지만, 새 `DomainEvent` 변형·event_wire·ledger_codec·topic 귀속·알림 분기·exhaustive 목록이 모두 늘고 4.5 전 비공개 기본값을 새로 증명해야 한다. 세션 stream은 이미 소유자 전용 읽기·소유자 전용 알림·topic snapshot 비귀속을 갖고 있어 4.4의 "아무도 못 봄" 기본값을 코드 변경 없이 만족한다. 비용은 4.5가 수신자에게 요청만 보여 줄 좁은 읽기(세션 본문은 열지 않음)를 새로 만들어야 한다는 점이며, 4.6의 전문가 응답은 응답자 소유의 별도 stream이 자연스럽다(4.6 결정).
- **`AiSessionState`를 바꾸지 않는 이유:** PG·Turso는 상태를 `ai_session_projection` 행에서 만든다. 요청 목록을 상태에 넣으면 migration이 필요하다. 요청 수명주기는 `session_content`가 같은 read snapshot에서 이벤트로 fold하고, 그 snapshot의 `view.version`이 commit guard가 된다.
- **미해결을 기록으로 남기는 이유:** 티켓이 "한도 소진·세션 중지에서는 자동 진행 없이 미해결로 남고"를 요구한다. 거부하면 사람이 확정한 요청이 사라진다. verify의 "한도를 넘는 요청 기록이 만들어지지 않고"는 차감된(대기) 요청이 한도를 넘지 않는다는 뜻으로 읽는다(아래 결정 2).
- **미해결 이유를 저장하지 않는 이유:** 소진·중지·수신자 자격 상실은 이후 상향·재개·구성원 변경으로 바뀐다. 저장한 이유는 곧 거짓이 되고, 현재 세션·topic 사실로 계산하면 소유자에게 항상 정확하다.
- **출처 turn을 요구하고 모델을 부르지 않는 이유:** I4는 "AI 퍼실리테이터가 … 명료화를 요청"이고 기존 경로에서 AI의 제안은 답변의 `follow_up`이다. 그 turn을 lineage로 묶으면 요청이 AI 퍼실리테이션에서 나왔음이 남고, 문안은 사람이 확정하므로 AI가 사람 명령을 대행하지 않는다(AD-10). 새 모델 호출은 처리 승인·추가 차감·assembly version 변경을 끌어들여 4.4의 원자 계약과 무관한 위험을 더한다.
- **수신자 자격을 도메인 순수 함수로 두는 이유:** 같은 규칙이 기록·발송·읽기(`blocked_by`)에서 쓰이고 4.5가 후보 제안에 재사용한다. topic stream expected version이 확인 뒤의 관련 해제·제거를 `Conflict`로 막는다.
- **e2e 없음:** 4.4에는 사람이 쓸 화면이 없고 티켓 verify가 conformance와 테스트를 지정한다. 서버 함수는 4.5가 부를 계약이며 서버 함수 테스트가 인증·소유자 경계를 증명한다. 첫 브라우저 경로는 4.5의 미리보기·발송이다.
- **남는 위험:** 미해결 요청은 취소·수정할 수 없다(자격을 잃은 요청은 `RecipientUnavailable`로 남는다). 기록된 맥락 버전과 발송 시점 topic 버전이 다를 수 있다(4.5 미리보기가 표시). 4.5는 `source_turn_id`·세션 id를 수신자에게 노출하지 않는 좁은 읽기를 만들어야 한다. `session_content`가 요청 본문까지 읽으므로 요청이 많은 세션은 읽기 비용이 는다(파일럿 규모에서 허용).

**사용자 결정 필요** (권장 기본값으로 진행 가능, 먼저 확인할 것):

1. 요청 문안의 출처 — 기본값: 소유자 세션의 기존 AI turn을 출처로 반드시 지정하고 질문·이유는 사람이 확정한다(4.5 UI가 그 turn의 후속 질문 제안으로 미리 채움, turn에 제안이 없어도 허용). 4.4는 모델을 부르지 않는다. 대안: 요청 문안을 AI가 새로 생성(모델 호출·처리 승인·추가 차감), 또는 출처 turn 없는 직접 요청 허용.
2. 한도 소진·중지 중 요청 — 기본값: 미해결 기록으로 남기고 차감하지 않으며 상향·재개 뒤 소유자의 명시적 발송에서만 차감한다. 대안: 기록 없이 거부.
3. 공개 범위 값 — 기본값: `Recipient` 하나(요청자와 선택한 수신자 한 명만, 질문·이유 본문만 공개; 원 세션·turn·근거는 공개 대상 아님). 근거 자료를 요청에 붙일지는 4.5에서 수신자 권한 재확인과 함께 정한다.
4. 미해결 요청의 취소·수정·대상 변경 — 기본값: 4.4에는 없다(4.5 계획에서 결정).
5. e2e — 기본값: 새 Playwright spec 없이 세 backend conformance·application·서버 함수 테스트로 검증하고 기존 compose e2e 전체 통과만 확인한다. 첫 브라우저 검증은 4.5.

## Verification

**Commands:** (`set -o pipefail`, run-owned 로그, `RUST_LOG` 해제, 컨테이너에서 물려받은 `CARGO_TARGET_DIR`)
- `cargo fmt --check`; `cargo clippy --workspace --all-targets --features ideapot-adapters/pg -- -D warnings` -- expected: exit 0
- `cargo test --workspace` -- expected: exit 0(기존 golden 무변경, 새 golden 2개 통과)
- `DATABASE_URL=… cargo xtask conformance`; PG ignored suite -- expected: exit 0(`expert_request_budget` 세 backend 같은 transcript)
- RustFS가 있는 PG·Turso compose e2e -- expected: 전체 spec 통과(새 spec 없음)
- 라이선스 deny와 NOTICE diff -- expected: exit 0
- `git diff --stat <baseline> -- crates/domain/tests/golden/` -- expected: 새 파일 2개만, 수정 없음

## Auto Run Result

- status: built (2026-10-31)
- gate(`/tmp/ideapot-44-gates-run1`, conformance 수정 뒤 `run2`): fmt·workspace clippy(pg·s3·extract) 0, `cargo test --workspace`는 `run1`에서 91 passed / 1 failed(실패 1건은 리뷰 patch가 일으킨 메모리 conformance 하나 — 아래), 수정 뒤 `cargo test -p ideapot-application` 362 passed / 0 failed, extraction 0, local blob·RustFS s3 blob 0, PG 18.6 ignored suite 0, `cargo xtask conformance`(세 backend) 0, `cargo xtask verify` 0, wasm build 0, wasm32 clippy 0, 라이선스 deny·NOTICE diff 0, Turso compose e2e 55 passed, PG compose e2e 55 passed(`run2`). 기존 golden hex 무변경, 새 golden 2개만 추가. 4.4는 UI가 없어 새 browser 테스트가 없다(계획대로).
- 리뷰는 haiku-5.5로 수행했고 지적 3건(low)을 닫았다. 그중 conformance fallback id를 `expect`로 바꾸라는 지적은 틀렸다 — 메모리 harness에는 보조 fixture 주체가 없어 fallback이 쓰인다. 바꾸자 gate가 실패해 되돌리고 이유를 주석으로 남겼다.
- PG e2e 첫 실행에서 `objection.spec.ts`가 합의 진술 단계로 한 번 실패했고(같은 종류의 간헐 실패, deferred-work 가설 H1~H3) 재실행에서 통과했다. 최근 세 스토리에서 PG 첫 실행의 약 1/3이다.
- 남은 위험: commit 뒤 `present`가 권한을 다시 읽어 그 사이 권한이 회수되면 commit된 명령이 NotFound를 돌려줄 수 있다(노출 없음, deferred). 요청은 4.5 전까지 소유자만 읽는다.
