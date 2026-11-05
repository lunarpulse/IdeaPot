---
title: '질문 전달·무응답 기록과 고객 미확인 표시'
type: 'feature'
ticket: '6'
created: '2026-11-04'
status: 'built'
baseline_revision: '5c1941a2df3fe42e852be24386bfb3f7ec5763ed'
route: 'full'
route_source: 'auto'
risk: 'medium'
review: 'quick'
review_source: 'pinned'
lenses_ran: ['quick-core', 'quick-web-e2e']
review_loop_iteration: 0
followup_review_recommended: false
context:
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-client-relay/epic-client-relay.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-client-relay/tickets.toml'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-client-relay/story-client-relay-tracer-plan.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-client-relay/story-ports-consolidation-plan.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-client-relay/story-context-changing-statement-plan.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-client-relay/story-opinion-and-team-interpretation-plan.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/architecture-ideapot-shared-context/architecture-ideapot-shared-context.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md'
warnings: ['oversized']
deferred: []
---

<intent-contract>

## Intent

**Problem:** 엔트리 1–5 뒤에도 S-11에는 보관한 질문과 기록된 고객 진술(답·의견)만 있다. 팀이 그 질문을 고객에게 실제로 전달했는지, 고객이 답하지 않았는지는 남길 곳이 없다. 그래서 '답 미기록' 질문이 "아직 묻지 않음"인지 "물었지만 답이 없음"인지 구분되지 않는다. 또 무응답을 기한·경과 시간·팀 합의로 추정할 여지가 남는다. 이는 에픽 Done-when 3("고객 무응답이 합의나 수용으로 추정되지 않는다"), D3의 무응답 부분("구성원이 명시적으로 기록하며 기한·시간 경과에 따른 자동 전환은 없다"), CAP-25를 만족하지 못한다.

**Approach:** 엔트리 1의 사안별 중계 stream에 nested 이벤트 두 개를 더한다. `ClientQuestionRelayed`(전달 번호·질문·채널·전달한 날짜·전달자)와 `ClientNoResponseRecorded`(무응답 번호·질문·그 무응답이 가리키는 전달 번호·확인한 날짜·이유·기록자)다. 현재 사안 구성원 누구나 S-11에서 두 명령을 쓴다. 명령은 엔트리 1과 같은 prelude를 쓴다(사람 판정 → raw 제어 문자 사전 검사를 포함한 순수 검증 → `member_snapshot` → replay → decide → commit). 질문 상태는 순수 함수 `ClientRelayState::question_status`가 중계 기록만으로 정한다: 보관(`Kept`)·전달됨(`Relayed`)·무응답 기록(`NoResponseRecorded`)·답 기록됨(`AnswerRecorded`). 답이 없는 세 상태는 모두 S-11에 '고객 미확인'(`Unconfirmed by client`)으로 보인다. 이 함수는 시계·기한·읽음·팀 합의·공식 상태를 입력으로 받지 않는다. 무응답 기록은 진술·수용이 아니고 맥락을 전진시키지 않는다. 그 뒤에 기록한 고객 답만 질문을 '답 기록됨'으로 바꾸며, 무응답 기록은 이력으로 남는다.

## Boundaries & Constraints

**Always:**

- 이름 표기:
  - `[E1]`: 엔트리 1(`story-client-relay-tracer-plan.md`)이 작업 트리에 구현한 이름이다. 커밋되지 않았지만 이름은 확정이다. 근거 파일은 `crates/domain/src/client_relay.rs`, `crates/application/src/services/client_relay.rs`, `crates/wire/src/client_relay.rs`, `crates/web/src/client_relay.rs`, `e2e/support.ts`의 client relay 절이다.
  - `[E2]`: 엔트리 2 계획(`story-ports-consolidation-plan.md`, 승인, 미구현)에만 있는 이름이다. `TopicCommandPorts`, `crate::command::topic_command_ports()`가 해당한다. **plan-only**.
  - `[E3]`: 엔트리 3 계획(`story-context-changing-statement-plan.md`, 승인, 미구현)에만 있는 이름이다. **plan-only**.
  - `[E4]`: 엔트리 4 계획(`story-opinion-and-team-interpretation-plan.md`, 승인, 미구현)에만 있는 이름이다. **plan-only**.
  - `[E5]`: 엔트리 5 이름이다. 이 계획을 쓸 때 엔트리 5 계획 파일이 없어서, `tickets.toml` 엔트리 5 description의 이름(`ClientStatementCorrected`, 이전 진술을 대체하는 새 `ClientStatementRecorded`)만 안다. **ticket-only**.
  - `[P6]`: 이 계획이 새로 만드는 이름이다. **plan-only**.
  - 표시가 없는 이름은 HEAD(`e27cfa9`) 코드에 있다.
  - 구현 시점에 `[E2]`–`[E5]`의 실제 이름이 다르면 실제 이름을 따르고 Plan Change Log에 적는다. 엔트리 2가 끝나지 않았으면 `ClientRelayPorts`[E1]를 쓴다.
- 승인된 결정은 그대로 구현한다.
  - D3(무응답 부분): 무응답은 구성원이 명시적으로 기록할 때만 생긴다. 답 기한·경과 시간·읽음·팀 합의·공식화로 상태를 바꾸는 규칙은 어디에도 없다. 무응답은 답·합의·수용이 아니다.
  - D2: 모든 현재 구성원이 같은 내용을 본다. 비구성원·없는 사안·파싱할 수 없는 id는 같은 `not found`다. SSE는 기존 `client_relay`(내용 없음, 현재 구성원)다. AI 맥락 조립에 넣지 않는다. 무응답 독촉 항목은 없다.
  - D4: 관련 여부와 상관없이 현재 구성원 누구나 전달·무응답을 기록한다. 기록자 handle이 보인다.
  - 고정 경계: 고객은 로그인하지 않고 고객용 화면이 없다. 시스템은 고객에게 아무것도 보내지 않는다. '전달'은 구성원이 이미 한 전달의 기록일 뿐이다.
- 저장(AD-2·AD-3·AD-7). migration·projection 열·port 메서드·새 `DomainEvent` 변형은 만들지 않는다.
  - `ClientRelayEvent`[E1]에 arm 두 개를 더한다. `[E5]`가 arm을 더했으면 그 뒤에 둔다:
    - `ClientQuestionRelayed(ClientQuestionRelayed)`[P6]
    - `ClientNoResponseRecorded(ClientNoResponseRecorded)`[P6]
  - 둘 다 `DomainEvent::ClientRelay`[E1] 안의 nested arm이다. ledger `event_type`은 `"ClientRelay"` 그대로다. serde는 externally tagged newtype arm이다.
  - `ClientQuestionRelayed { relay: u64, question: u64, topic_id: Uuid, topic_version: u64, channel: ClientChannel, relayed_on_micros: i64, relayer: Uuid }`[P6]
    - canonical 키(이름순): `channel, event_type, question, relay, relayed_on_micros, relayer, topic_id, topic_version`. `event_type`은 `"ClientQuestionRelayed"`다.
  - `ClientNoResponseRecorded { no_response: u64, question: u64, relay: u64, topic_id: Uuid, topic_version: u64, checked_on_micros: i64, reason: ContentRef, recorder: Uuid }`[P6]
    - canonical 키(이름순): `checked_on_micros, event_type, no_response, question, reason, recorder, relay, topic_id, topic_version`. `event_type`은 `"ClientNoResponseRecorded"`다.
  - 번호. `relay`와 `no_response`는 사안 중계 stream 안에서 각자 1부터 stream 순서대로 매긴다. 질문 번호·진술 번호와 따로 세며, 유일하고 바뀌지 않는다.
  - 필드의 의미:
    - `topic_version`: 그 commit이 판단한 snapshot의 사안 버전(당시 맥락, AD-7)
    - `relayed_on_micros`: 전달한 날의 UTC 자정
    - `checked_on_micros`: 구성원이 응답이 없음을 확인한 날의 UTC 자정
    - `relay`(무응답): 그 무응답이 가리키는 그 질문의 **마지막** 전달 번호
    - `relayer`: 전달한 구성원이고 명령 주체와 같다. `recorder`: 명령 주체다.
    - `reason`: `ContentRef` 본문(version 1)
    - `ClientChannel`[E1]은 그대로 재사용한다. doc만 "how the client said it, or how a question was relayed"로 넓힌다.
  - 엔티티 id 필드(`statement_id` 같은)는 두지 않는다. 이 기록은 원인 target도 주장 인용 대상도 아니다.
  - 귀속은 엔트리 1 그대로 `workbench_topic_of(ClientRelay(e)) = Some(e.topic_id())`다. `ClientRelayEvent::topic_id()`에 arm 두 개를 더한다. 사안 stream에는 쓰지 않는다.
- domain 규칙(순수, `crates/domain/src/client_relay.rs`[E1]):
  - 상태:
    - `ClientRelayState`[E1]에 `relays: Vec<RelayRecord>`·`no_responses: Vec<NoResponseRecord>`[P6]를 더한다. 둘 다 번호 순이다.
    - `RelayRecord { event_id, relayed }`, `NoResponseRecord { event_id, recorded }`[P6]
    - 메서드[P6]: `relays_of(question)`(번호 순), `no_responses_of(question)`(번호 순), `latest_relay(question) -> Option<&RelayRecord>`, `no_response_for(relay) -> Option<&NoResponseRecord>`
  - 상태 판정:
    - `pub enum ClientQuestionStatus { Kept, Relayed, NoResponseRecorded, AnswerRecorded }`[P6]
    - `pub fn question_status(&self, question) -> Option<ClientQuestionStatus>`[P6]. 판정 순서:
      1. `answers_to(question)`[E1]가 비어 있지 않으면 `AnswerRecorded`다. 무응답 뒤의 답도 여기에 해당한다.
      2. 아니면 `latest_relay`가 없으면 `Kept`다.
      3. 마지막 전달에 `no_response_for`가 있으면 `NoResponseRecorded`다.
      4. 그 밖은 `Relayed`다. 무응답 뒤에 다시 전달한 경우가 여기에 해당한다.
    - 이 함수는 시각·날짜·시계·결정·공식·정렬 사실을 받지 않는다. `ClientRelayState`만 읽는다.
    - `impl ClientQuestionStatus { pub fn client_unconfirmed(self) -> bool }`[P6]는 `AnswerRecorded`가 아니면 참이다. 엔트리 9의 S-02 요약 수가 이 함수를 쓴다.
    - `answers_to`는 엔트리 1 의미 그대로다. 질문에 매인 답 진술이고, `[E4]` 의견은 들어가지 않는다. `[E5]`가 정정·대체해도 답 진술은 지워지지 않으므로 '답 기록됨'은 유지된다. `[E5]`가 `answers_to` 의미를 바꾸면 그 의미를 따르고 Plan Change Log에 적는다.
  - `evolve`[E1] arm. 아래는 모두 `OutOfOrder`다:
    - 전달: 번호가 연속하지 않음, 없는 질문
    - 무응답:
      - 번호가 연속하지 않음
      - 없는 질문
      - `relay`가 없거나 다른 질문의 전달임
      - `relay`가 그 시점 그 질문의 마지막 전달이 아님
      - 같은 전달에 이미 무응답이 있음
    - 엔트리 1의 다른 사안·버전 overflow 규칙은 그대로다.
  - `pub fn decide_record_relay(facts, state, RecordClientQuestionRelayed { topic_id, relayer, question, channel, relayed_on_micros, recorded_at_micros }) -> Result<ClientQuestionRelayed, ClientRelayError>`[P6]. 판정 순서:
    1. `NotMember`
    2. `NoSuchQuestion`
    3. `relayed_on_micros > recorded_at_micros.saturating_add(SOURCE_TIME_LEEWAY_MICROS)`[E1]이면 `RelayedAfterRecording`
    4. 번호 = `relays.len() + 1`(`checked_add`, 넘치면 `Conflict`), `topic_version: facts.version`
    - 답이 기록된 질문에도 전달을 기록할 수 있다. 상태는 `AnswerRecorded` 그대로다. 같은 질문을 여러 번 전달할 수 있다.
  - `pub fn decide_record_no_response(facts, state, RecordClientNoResponse { topic_id, recorder, question, relay, checked_on_micros, reason: ContentRef, recorded_at_micros }) -> Result<ClientNoResponseRecorded, ClientRelayError>`[P6]. 판정 순서:
    1. `NotMember`
    2. `NoSuchQuestion`
    3. `checked_on_micros > recorded_at_micros + leeway`이면 `CheckedAfterRecording`
    4. `answers_to(question)`가 비어 있지 않으면 `AlreadyAnswered`
    5. 그 질문에 전달이 없으면 `NotRelayed`
    6. `relay`가 0이거나, 없거나, 그 질문의 전달이 아니면 `NoSuchRelay`
    7. `relay`가 그 질문의 마지막 전달이 아니면 `Conflict`(낡은 화면)
    8. 그 전달에 이미 무응답이 있으면 `NoResponseAlreadyRecorded`
    9. `checked_on_micros < 그 전달의 relayed_on_micros`이면 `CheckedBeforeRelay`
    10. ref version 0이면 `InvalidContentReference`
    11. 번호 = `no_responses.len() + 1`
  - `ClientRelayError`[E1]에 더하는 변형과 Display[P6]:
    - `RelayedAfterRecording`: `The date the question was relayed cannot be later than today.`
    - `CheckedAfterRecording`: `The date you checked for a response cannot be later than today.`
    - `AlreadyAnswered`: `A client answer to this question is already recorded; record no response only for an unanswered question.`
    - `NotRelayed`: `Record that this question was relayed to the client before recording no response.`
    - `NoSuchRelay`: `There is no such relay of this question.`
    - `NoResponseAlreadyRecorded`: `No response is already recorded for the latest relay of this question. Record a new relay first.`
    - `CheckedBeforeRelay`: `The date you checked for a response cannot be earlier than the date of the latest relay.`
- 명령(`crates/application/src/services/client_relay.rs`[E1], 자유 함수, 새 `#[allow(clippy::...)]` 금지):
  - 타입[P6]:
    - `RecordClientQuestionRelayedRequest { topic_id, command_id, question: u64, channel: ClientChannel, relayed_on_micros: i64 }`
    - `RecordClientNoResponseRequest { topic_id, command_id, question: u64, relay: u64, checked_on_micros: i64, reason: String }`
    - `ClientQuestionRelayedReceipt { question: u64, relay: u64, cursor: String }`. 저장 receipt는 `{question, relay}`다.
    - `ClientNoResponseReceipt { question: u64, no_response: u64, cursor: String }`. 저장 receipt는 `{question, no_response}`다.
    - `ClientRelayReceipt`[E1]·`[E4]` `ClientOpinionReceipt`는 바꾸지 않는다.
  - 함수[P6]:
    - `pub async fn record_client_question_relayed(ports: &TopicCommandPorts[E2], principal, request)`
    - `pub async fn record_client_no_response(ports, principal, request)`
    - 둘 다 `super::observe::command("client_relay", "RecordClientQuestionRelayed"|"RecordClientNoResponse", ..)`로 감싼다.
  - 순서(엔트리 1 `record_inner`와 같다):
    1. `topic_command::person(principal, "Only a person can record client questions and answers.")`. 어떤 읽기·guard보다 먼저다.
    2. 순수 입력 검증. port 호출(guard·snapshot·replay·commit·id·clock)은 0이다. 실패하면 `Invalid(문구)`다.
       - 전달: `relayed_on_micros.rem_euclid(86_400_000_000) != 0`이면 `Enter the date the question was relayed as YYYY-MM-DD.`
       - 무응답:
         - 이유는 엔트리 1 서비스의 비공개 `block` helper를 쓴다. raw 원문에서 `\n` 밖의 제어 문자를 **trim 전에** 먼저 거부한 뒤 `text_block` 1–1000을 적용한다. 문구: `Enter why you are recording no response.` / `Remove control characters from the reason.` / `Keep the reason to 1000 characters or fewer.`
         - 날짜가 자정이 아니면 `Enter the date you checked for a response as YYYY-MM-DD.`
         - `relay == 0`이면 `NoSuchRelay` 문구
       - 공용 `text_block`·`one_line`·web `check`만 쓰는 것(trim 뒤 검사)은 **금지**다. 앞/뒤 TAB·CR·VT·FF·NEL이 trim으로 사라져 통과하기 때문이다.
    3. `topic_command_key`, digest
    4. `member_snapshot`. 비구성원이거나 없는 사안이면 `NotFound`다.
    5. `fold_client_relay`[E1]
    6. **여기서** `lookup_idempotent`. 구성원 판정 뒤에만 replay한다. 구성원에서 제거된 사람의 재시도는 `NotFound`다.
    7. `now = clock.now_micros()` 1회. header `recorded_at`과 `recorded_at_micros`에 같이 쓴다.
    8. id 발급: 무응답이면 이유 ref 다음 event id, 전달이면 event id만
    9. domain `decide_*`
    10. commit
  - batch(AD-2, `topic_guard: None`). 엔트리 1 답과 같은 모양이다:
    - expected는 정확히 [사안 stream `facts.version`, 중계 stream `state.version`]이다.
    - 이벤트는 중계 stream에 1개다. header `causation_id`·`correlation_id`는 command key이고 actor는 principal이다.
    - `content_writes`는 전달이 0, 무응답이 1(trim한 이유)이다.
    - 두 번째 snapshot은 읽지 않는다. 사안·결정·표명·정렬·공식·실행·claim stream에는 쓰지 않는다.
  - digest(SHA-256, `lp` = `topic_command::length_prefixed`). 같은 key에 다른 digest가 오면 `Conflict`다.
    - 전달: `b"client-question-relayed-v1"` ‖ topic 16B ‖ u64 BE question ‖ u8 채널(엔트리 1 `channel_code`) ‖ i64 BE `relayed_on_micros`
    - 무응답: `b"client-no-response-v1"` ‖ topic 16B ‖ u64 BE question ‖ u64 BE relay ‖ i64 BE `checked_on_micros` ‖ lp(trim 이유)
  - 오류 매핑(`relay_error`[E1]에 arm을 더함):
    - 새 변형 7개 → Display 문구 그대로 `Invalid`
    - domain `Conflict` → `WorkbenchError::Conflict`
    - 나머지는 엔트리 1 그대로
  - 엔트리 1(+`[E3]`·`[E4]`·`[E5]`)의 질문·답·의견 명령의 판정 순서·digest·바이트는 바꾸지 않는다. 답 명령은 무응답 기록을 보지 않는다. 무응답 뒤의 답은 언제나 허용된다.
- 읽기(S-11, `ClientRelayService::read_reflected`[E1]). snapshot 1회 + 접근 재확인 1회 그대로다:
  - 질문마다 `relays`(전달 번호 오름차순)와 `no_responses`(무응답 번호 오름차순)를 싣는다. `status`는 `question_status`로 정한다.
  - 이름은 `services::member_name`이다. 현재 handle 아니면 `a former member`이고, UUID fallback은 없다.
  - 이유 본문은 요청 안에서 ref마다 1회만 get한다(`[E3]` `CachedContent`가 있으면 그것을 쓴다). 없으면 `Unavailable`이다.
  - `self.clock`은 엔트리 1 그대로 `read_at_micros` 한 곳에서만 1회 읽는다. 상태·문구·정렬·필드 어디에도 시계·`recorded_at`·날짜 비교를 쓰지 않는다.
  - 보는 사람마다 다른 필드는 없다. 모든 현재 구성원이 `read_at_micros`만 빼고 같은 JSON을 받는다.
- wire(`crates/wire/src/client_relay.rs`[E1]). 요청은 `deny_unknown_fields`다. 결과·읽기 DTO에는 UUID를 새로 싣지 않는다. 새 필드는 비면 직렬화하지 않는다. 그래서 전달·무응답이 없는 질문의 키 집합은 엔트리 1(+3·4·5)과 같다.
  - `ClientQuestionStatusWire`[E1]에 `Relayed`·`NoResponseRecorded`[P6]를 더한다.
    - 값은 `no_answer_recorded`·`relayed`·`no_response_recorded`·`answer_recorded`(snake_case)다.
    - 사상: `Kept → NoAnswerRecorded`(엔트리 1 값 그대로, '보관·미전달·답 없음'의 뜻), `Relayed → Relayed`, `NoResponseRecorded → NoResponseRecorded`, `AnswerRecorded → AnswerRecorded`
  - 요청·결과[P6]:
    - `RecordClientQuestionRelayedWire { command_id, topic_id, question: u64, channel: ClientChannelWire, relayed_on_micros: i64 }`
    - `RecordClientNoResponseWire { command_id, topic_id, question: u64, relay: u64, checked_on_micros: i64, reason: String }`
    - `ClientQuestionRelayedResultWire { question: u64, relay: u64, cursor: String }`
    - `ClientNoResponseResultWire { question: u64, no_response: u64, cursor: String }`
  - 읽기[P6]:
    - `ClientQuestionWire.relays: Vec<ClientQuestionRelayWire>`(`#[serde(default, skip_serializing_if = "Vec::is_empty")]`)
    - `ClientQuestionWire.no_responses: Vec<ClientNoResponseWire>`(같음)
    - `ClientQuestionRelayWire { relay: u64, channel: ClientChannelWire, relayed_on_micros: i64, relayer: String, topic_version: u64, recorded_at_micros: i64 }`
    - `ClientNoResponseWire { no_response: u64, relay: u64, checked_on_micros: i64, reason: String, recorder: String, topic_version: u64, recorded_at_micros: i64 }`
  - 경과 시간·기한·'며칠 전'·'overdue'·읽음을 나타내는 필드는 두지 않는다.
  - 새 `ChangeKind`·`NotificationDecision`은 없다.
- 서버 함수(`crates/web/src/client_relay.rs`[E1]). 엔트리 1의 두 명령 함수와 같은 형태다:
  - `#[server] record_client_question_relayed(request: RecordClientQuestionRelayedWire) -> Result<ClientQuestionRelayedResultWire, ServerFnError>`[P6]
  - `#[server] record_client_no_response(request: RecordClientNoResponseWire) -> Result<ClientNoResponseResultWire, ServerFnError>`[P6]
  - principal이 없으면 `not found`다. ports는 `crate::command::topic_command_ports()`[E2]로 얻고, 엔트리 2가 없으면 모듈 `ports()`[E1]를 쓴다. `WorkbenchError` Display는 그대로 `ServerFnError::new`에 넣는다. 두 wire 요청에 `impl Command`를 둔다.
- 알림(AD-15). 코드 변경은 없다. 바깥 arm `ClientRelay(_)`가 새 arm을 그대로 덮는다. 즉 현재 구성원에게는 `NotificationDecision::ClientRelay`가, 그 밖에는 `None`이 가고, SSE는 `ChangeKind::ClientRelay`다. 표 테스트에 새 이벤트 행만 더한다.
- attention·독촉(D2·엔트리 9 경계):
  - 전달·무응답·미응답 질문은 누구에게도 attention 항목·S-01 묶음·알림 설정 항목·독촉을 만들지 않는다. `services/attention`은 바꾸지 않는다.
  - 기한·예약 작업·timer·배경 작업을 만들지 않는다. 테스트로 고정한다(Tasks).
- UI(S-11, 정확한 문구는 Design Notes "S-11 DOM·문구"):
  - 질문 li마다 전달 이력·무응답 이력·고객 미확인 줄을 둔다. 닫힌 `<details>` 폼 두 개를 둔다: 전달 기록, 무응답 기록. 무응답 폼은 상태가 `relayed`일 때만 렌더한다.
  - 목록은 `ol/ul/li`만 쓴다. `article`은 쓰지 않는다. `role="status"`·`role="alert"`는 사용자 동작의 결과와 실패에만 붙인다.
- 명령 소유권(Added lessons):
  - 전달·무응답 controller는 엔트리 1 답 controller와 같은 자리, 곧 질문 번호로 key된 `QuestionItem`[E1]에 둔다. 질문은 사라지지 않으므로 live 갱신·상태 변화로 무응답 폼이 사라져도 controller와 보존 요청은 남는다.
  - 한 질문의 세 명령(답·전달·무응답) 중 하나라도 결과가 unknown이면, 그 질문 li는 폼을 하나도 렌더하지 않고 unknown인 명령의 Recovery만 보인다. 폼 밖 Recovery는 보존된 **정확한** 요청을 다시 보낸다.
  - live 갱신·Reload는 unknown 요청을 지우지 않는다. 확정된 Conflict만 Reload 뒤 command id를 새로 만든다.
  - `crate::command`의 `Retry`·`use_retry`·`Command`·`failure`·`RecoveryWording`과 엔트리 1 모듈의 `Controller`·`Recovery`·`OutcomeLine`·`check_original`·`said_on`·`channel_text`를 재사용한다.
  - 엔트리 1 li의 기존 순서는 바꾸지 않는다: 머리 줄 → 답 목록 → 답 폼 → 답 Recovery → 답 결과 줄. 새 이력·미확인 줄은 답 목록 앞에, 새 폼·Recovery·결과 줄은 답 폼 앞에 둔다. 그래야 답 결과 줄이 li의 마지막으로 남는다.
- live·성능:
  - S-11 live 종류는 `[E3]` 그대로다(`ClientRelay` 포함). 300 ms debounce도 그대로다. S-02·S-07·S-08·공식 뷰·attention의 live 종류와 요청 수도 그대로다. `[E4]`가 S-02에 `ClientRelay`를 더했다면 중계 쓰기마다 열린 S-02가 debounce된 읽기 1회를 하는 것은 엔트리 4 동작 그대로다.
- 세 backend(memory·PG·Turso)는 귀속·번호·멱등·conflict·rollback·decode에서 같은 결과를 내야 하고, 공용 conformance로 고정한다. README의 S-11 절과 e2e 목록·수를 갱신한다.

**Never:**

- 기한·답 기한 설정·경과 시간·'며칠째 무응답'·읽음·열람으로 상태를 바꾸거나 계산하지 않는다. 팀 합의·공식화·재논의·실행으로 상태를 바꾸지 않는다. 시간에 따라 저절로 생기는 이벤트·timer·배경 작업을 만들지 않는다.
- 무응답 기록을 진술(`ClientStatementRecorded`)·진술 번호·고객 답·고객 의견·고객 수용·합의·표명으로 세거나 보이지 않는다. 무응답에 `[E3]` `changes`를 두지 않는다. 원인(`ChangeCauseKind`·`ChangeTarget`)·`TopicContextAdvanced`·`reconsideration::react`·`AlignmentInvalidated`를 쓰지 않는다. 전달·무응답은 사안 버전·정렬·합의·공식·실행 상태를 바꾸지 않는다.
- 답이 기록된 질문을 '고객 확인됨'·'수용'·'합의'로 표시하지 않는다. 화면이 쓰는 말은 엔트리 1의 '고객 답'뿐이다.
- 시스템이 고객에게 질문을 보내는 기능, 고객 연락처·계정·고객용 화면을 만들지 않는다. 전달자를 다른 구성원으로 고르는 입력도 만들지 않는다(전달자 = 기록자).
- attention 항목·독촉·알림 설정·새 알림 종류·새 `ChangeKind`를 만들지 않는다. 중계 기록을 `ContextAssembler`·`EvidenceUsed`·S-04에 넣지 않는다. AI 주체는 두 명령을 할 수 없다.
- 다음 곳에는 구성원·계정·이벤트·content UUID를 싣지 않는다: 결과·읽기 DTO, DOM, 접근성 이름, SSE, 오류 문구. 보는 사람마다 다른 필드와 존재·개수·타이밍 oracle을 만들지 않는다.
- 사안 전체 guard(`TopicSnapshotGuard`), migration, projection 열, port 메서드, CLI 명령, 새 `#[allow(clippy::...)]`, `serde_json::Value`를 만들지 않는다.
- 기존 golden hex(엔트리 1·3·4·5 포함), 기존 이벤트 바이트·digest, 기존 e2e 단정·문구·DOM id를 바꾸지 않는다. 새 golden은 2개만 더한다. 엔트리 1의 `#client-question-{n}-status` 줄과 `data-question-status="no_answer_recorded"`는 그대로 둔다.
- 이 엔트리 밖: 결과 검토 중계와 그 무응답·수용(7·8. `ClientNoResponseRecorded`는 질문 전용이다), S-02 중계 요약 줄과 attention(9), 기록 정정·철회 명령(전달·무응답의 정정은 없다).

## I/O & Edge-Case Matrix

| Scenario | Input / State | Expected Output / Behavior | Error Handling |
|----------|--------------|---------------------------|----------------|
| 보관만 | 질문 Q1, 전달 0 | `status: no_answer_recorded`, `relays`·`no_responses` 키 없음, S-11 `Unconfirmed by client`·`Not relayed to the client yet.` | 없음 |
| 전달 기록 | 비관련 구성원 C가 Q1을 Email·어제로 전달 | 중계 `[ClientQuestionRelayed{relay 1, question 1, relayer C, topic_version a}]`, expected [사안, 중계], 본문 쓰기 0, receipt `{question:1, relay:1}`, 사안 버전 a 그대로, 구성원 전원 `client_relay`, Q1 `relayed`·고객 미확인 | 없음 |
| 무응답 기록 | 소유자 O가 Q1 relay 1에 이유·오늘 | `[ClientNoResponseRecorded{no_response 1, question 1, relay 1}]`, 본문 쓰기 1, receipt `{question:1, no_response:1}`, Q1 `no_response_recorded`·고객 미확인·`No response recorded (not an answer, agreement or acceptance)`, 진술 수·사안 버전 그대로 | 없음 |
| 뒤늦은 답 | 무응답 뒤 Q1에 고객 답 | 진술 기록(엔트리 1), Q1 `answer_recorded`, 무응답·전달 이력은 그대로 보임, 미확인 줄 없음 | 없음 |
| 다시 전달 | 무응답 뒤 Q1을 다시 전달(relay 2) | Q1 `relayed`, 무응답 1은 relay 1의 이력으로 남음, relay 2에 새 무응답 가능 | 없음 |
| 답 있는 질문 전달 | 답이 있는 Q1 전달 | 기록됨, 상태 `answer_recorded` 그대로 | 없음 |
| 오래된 전달 | 400일 전 날짜로 전달, 시계를 400일 더 앞당겨 읽기 | 상태 `relayed`·고객 미확인 그대로, 이벤트·attention·알림 0 증가, JSON은 `read_at_micros` 외 같음 | 없음 |
| 팀 합의·공식화 | 전달·무응답 뒤 전원 Agree·공식 v1 | 질문 상태·이력 무변화, 공식 뷰는 `Official version 1 (current)`, S-11 미확인 그대로 | 없음 |
| 미전달 무응답 | 전달 없는 Q2에 무응답 | 쓰기 0 | Invalid(`Record that this question was relayed to the client before recording no response.`) |
| 답 뒤 무응답 | 답이 있는 Q1에 무응답 | 쓰기 0 | Invalid(`A client answer to this question is already recorded; record no response only for an unanswered question.`) |
| 같은 전달 두 번째 무응답 | relay 1에 이미 무응답, 새 command | 쓰기 0 | Invalid(`No response is already recorded for the latest relay of this question. Record a new relay first.`) |
| 낡은 전달 번호 | 마지막 전달이 2인데 relay 1 | 쓰기 0 | Conflict |
| 없는 전달 | relay 0 / 9 / 다른 질문의 전달 | 0은 port 호출 0, 나머지 쓰기 0 | Invalid(`There is no such relay of this question.`) |
| 날짜 | 확인일 < 마지막 전달일 / 오늘+1일+1µs 이상(자정 정렬 +2일) / 비자정 | 쓰기 0, 비자정은 port 호출 0 | Invalid(`…cannot be earlier than the date of the latest relay.` / `…cannot be later than today.` / `Enter the date … as YYYY-MM-DD.`) |
| 입력 | 이유 빈·공백, 앞/뒤 TAB·CR·VT·FF·NEL·`\u{7}`, 1001자 | port 호출 0 | Invalid(각 문구) |
| 없는 질문 | question 9(전달·무응답) | 쓰기 0 | Invalid(`There is no such client question in this topic.`) |
| 비구성원 | 비구성원·없는 사안(명령 2개·읽기) | 같은 응답, 쓰기 0 | NotFound(`not found`) |
| AI 주체 | non-Human | 읽기·쓰기 0 | Invalid(`Only a person can record client questions and answers.`) |
| 재시도 | 같은 command·같은 입력 | 첫 receipt, 이벤트 수 그대로 | 없음 |
| 다른 입력 | 같은 command id·다른 입력 | commit 없음 | Conflict |
| replay 권한 | 성공 뒤 구성원에서 제거된 사람의 같은 command | replay 없음 | NotFound |
| 경합 | s1 뒤 다른 중계 쓰기(답·전달·무응답) 또는 구성원 제거·사안 stream 쓰기 | 하나만 commit, 재시도는 새 s1로 판정 | Conflict |
| 응답 유실 | 전달 또는 무응답 commit 성공, 응답 유실 | 보존 요청 복구 → 같은 receipt, 기록 1개. 무응답 폼이 상태 변화로 사라져도 Recovery는 남음 | 없음(웹 `Outcome unknown…`) |
| 다른 사안 | 사안 A 기록 | 사안 B 읽기·알림 무변화 | 없음 |
| 옛 데이터 | 엔트리 1–5 ledger·golden | 그대로 decode, 키 집합 그대로, 질문 상태는 답 유무로 `no_answer_recorded`/`answer_recorded` | 없음 |

</intent-contract>

## Code Map

- `crates/domain/src/client_relay.rs`[E1]
  - 새 이벤트 2종 + canonical, `ClientRelayEvent` arm·`topic_id()`·canonical arm
  - `ClientRelayState`의 `relays`·`no_responses`, `RelayRecord`·`NoResponseRecord`, 조회 메서드, `question_status`·`ClientQuestionStatus`·`client_unconfirmed`
  - `evolve` arm 2개, `RecordClientQuestionRelayed`·`RecordClientNoResponse`·`decide_record_relay`·`decide_record_no_response`, 오류 7종 + Display, `ClientChannel` doc
- `crates/domain/src/access.rs` -- 코드 무변경. 알림 표 테스트(`notification_topic`·`notification_decision`, 행 1956 근처의 이벤트 목록)에 새 이벤트 2개를 더한다.
- `crates/domain/tests/client_relay_record.rs`(새), `crates/domain/tests/golden/client_relay_question_relayed.canonical.hex`·`client_relay_no_response_recorded.canonical.hex`(새 2개)
- `crates/application/src/services/client_relay.rs`[E1]
  - 명령 2개·요청 2종·receipt 2종·digest 2종·저장 receipt 일반화
  - `relay_error` arm, S-11 읽기의 `relays`·`no_responses`·`status`
  - `channel_code`·`block` 재사용
- `crates/application/src/lib.rs` -- 새 domain·application 이름 re-export
- `crates/application/src/testkit/conformance/persistence.rs`(`mod client_relay_record;`, `[E5]` 시나리오 뒤 호출. 없으면 `[E4]` `client_relay_interpretation` 뒤), `.../conformance/persistence/client_relay_record.rs`(새)
- `crates/adapters/tests/event_wire.rs` -- 엔트리 1 client relay 표(행 1482–1529, variant `match`가 컴파일러로 강제됨)에 두 arm과 새 golden을 더한다. round-trip·payload 키 = canonical 키·`reconstruct_event`.
- `crates/adapters/src/legacy_identity.rs` -- 테스트 `client_question_relay_records_do_not_acquire_legacy_rewrites`(새). 동작 코드는 무변경이다(`event_wire`·`ledger_codec`·PG/Turso `topic_store`·`workbench_topic_of`·memory `belongs`는 바깥 `ClientRelay(_)` arm이라 무변경).
- `crates/wire/src/client_relay.rs`[E1], `crates/wire/tests/envelope_round_trip.rs`(새 enum 값·DTO 키 집합)
- `crates/web/src/client_relay.rs`[E1]
  - 서버 함수 2개, `impl Command` 2개, `status_attr` arm
  - `#client-question-{n}-status` 조건을 `answers.is_empty()`로 바꿈(엔트리 1 문구·위치 그대로)
  - 이력 component `QuestionRelayItem`·`NoResponseItem`, 폼 `RelayForm`·`NoResponseForm`[P6], `QuestionItem` controller 2개와 질문 단위 unknown 규칙
  - 클라이언트 검증, 렌더·hook 테스트
- 테스트:
  - `crates/application/tests/client_relay_record.rs`(새)
  - `crates/application/tests/notifications.rs`(새 이벤트 행)
  - `crates/server/tests/client_relay_record_access.rs`(새)
- `e2e/client-relay-record.spec.ts`(새), `e2e/support.ts`(helper·타입), `e2e/playwright.config.ts`(testMatch), `README.md`

## Tasks & Acceptance

**Execution:**

- [x] domain -- 이벤트·상태·판정·오류. 결정 표 테스트(`client_relay_record.rs`):
  - golden 새 2개. 기존 hex는 재생성하지 않고 `regen_or_assert`는 새 파일에만 쓴다.
    - 전달: relay 1·question 1·topic id(1)·topic_version 7·Email·`relayed_on_micros` 1_762_128_000_000_000·relayer id(4)
    - 무응답: no_response 1·question 1·relay 1·topic id(1)·topic_version 7·`checked_on_micros` 1_762_732_800_000_000·reason r(8,1)·recorder id(3)
  - nested canonical 모양(`"ClientRelay"` 키 아래), arm별 canonical 키 집합, serde 모양(`{"ClientQuestionRelayed":{..}}`, `{"ClientNoResponseRecorded":{..}}`)
  - `decide_record_relay` 4단계, `decide_record_no_response` 11단계 순서. 각 단계는 앞 단계를 통과한 입력으로 확인한다.
  - 경계:
    - +1일 허용·+1일+1µs 거부(두 날짜)
    - 확인일 = 전달일 허용·하루 전 거부
    - 번호 4종(질문·진술·전달·무응답)이 서로 따로 증가함
  - `evolve` `OutOfOrder`: 전달 2종, 무응답 5종(번호·질문·다른 질문의 전달·마지막 아닌 전달·같은 전달 두 번째)
  - `question_status` 표:
    - 보관 → `Kept`
    - 전달 → `Relayed`
    - 무응답 → `NoResponseRecorded`
    - 무응답 뒤 답 → `AnswerRecorded`
    - 무응답 뒤 재전달 → `Relayed`
    - 답 뒤 전달 → `AnswerRecorded`
    - `[E4]` 의견만 있음 → 답이 아님
    - `client_unconfirmed` 진리표
  - `topic_id()` arm 2개
  - 알림 표(`access.rs`): 새 이벤트 2개가 구성원(관련·비관련)에게 `ClientRelay`, 비구성원·다른 사안에 `None`
- [x] application·persistence -- 명령 2개·읽기 확장·re-export. conformance `client_relay_record`:
  - 고정 TOPIC `Uuid::from_u128(0x6A600)`, `owner`·`second_principal`(PG 계정 FK)
  - raw seed batch: `TopicOpened`, `TopicMemberAdmitted{second}`, owner `TopicMemberRelated`, `DecisionProposed`, owner Agree `DecisionStatementRecorded`(엔트리 1 `client_relay` 시나리오와 같은 방식)
  - second 질문 Q1·Q2 보관 → owner Q1 전달(고정 ids·clock)
    - 중계 stream `load_events`의 마지막 = `ClientQuestionRelayed`(필드 전부)
    - `causation_id` = command key, `workbench_topic_of` Some
    - 본문 쓰기 0
  - second가 Q1 relay 1에 무응답 → 이벤트 필드 전부·본문 1
  - 같은 command replay → 같은 receipt·이벤트 수 불변. 같은 command·다른 입력 → `Conflict`
  - 쓰기 0 거부: Q2 무응답 `Invalid`(NotRelayed), Q1 relay 1 두 번째 무응답 `Invalid`, 비구성원 `NotFound`
  - Q1 재전달(relay 2) → relay 1 무응답 요청 `Conflict`
  - owner Q1 답 → `question_status` `AnswerRecorded`, 무응답 이력 유지. 이후 Q1 무응답 `Invalid`(AlreadyAnswered)
  - snapshot을 고정한 뒤 다른 중계 쓰기 → `Conflict`. snapshot을 고정한 뒤 raw `TopicMemberRemoved{second}` → second의 commit `Conflict`
  - commit fault 단계 전부에서 rollback(선언 stream 버전·본문·receipt 없음)하고, 같은 batch 재시도가 같은 receipt를 낸다.
  - 끝에 사안·decision·statement stream 버전이 seed와 같다.
  - `ClientRelayService::read_reflected`가 owner·second에게 `read_at_micros` 외 같고, 상태·이력이 위 순서와 맞는다.
- [x] tests(application `crates/application/tests/client_relay_record.rs`, memory, `crates/application/tests/client_relay.rs`의 기록 reader·commit 패턴):
  - I/O 표 전 행
  - batch 고정: expected 정확히 [사안, 중계], guard 없음, 이벤트 1개, stream·causation, 본문 쓰기 0/1, trim 저장
  - 사람 판정·순수 검증(제어 문자 앞/뒤 위치 TAB·CR·VT·FF·NEL·BEL, 빈·공백, 1001자, 비자정·극값 날짜, relay 0)의 port 호출 0. guard·snapshot·replay·commit·id·clock 호출 기록이 모두 0이다. 저장 receipt가 있는 같은 command id에도 port 조회 전에 거부한다.
  - 비구성원 응답 == 없는 사안 응답. replay 권한: 제거 뒤 `NotFound`
  - 동시성(`hold_next_commit_at`):
    - 같은 질문의 전달 vs 무응답 → 하나만 commit, 무응답 재시도는 새 s1에서 `Conflict`(낡은 전달 번호)
    - 무응답 vs 답 → 하나만 commit
  - **시계 독립성:**
    - `ClientRelayService`에 세는 clock(t0, t0+400일, t0+10년을 돌려줌)을 주고 읽는다. 질문 배열이 세 번 모두 같고, 다른 것은 `read_at_micros`뿐이다.
    - 읽기 1회당 clock 호출이 정확히 1회다.
    - 그 사이 commit·이벤트는 0이다.
  - **합의·공식화 독립성:** 전달·무응답 뒤 raw `DecisionStatementRecorded`·`DecisionOfficialized`·사안 stream 쓰기를 더해도 질문 배열(사안 버전 줄 제외)이 같다.
  - **독촉 없음:**
    - 같은 clock에서 전달·무응답 기록 전과 후의 `AttentionService::read_reflected`(owner·관련·비관련, 사안·S-01 범위)가 같다.
    - clock을 400일 앞당긴 읽기에서도 중계 사실에서 나온 항목이 0이다. 항목에 질문 번호·이유·S-11 링크가 없다.
  - 읽기:
    - 전달·무응답 오름차순
    - handle·`a former member`
    - `contains_uuid` 거짓, 구성원 간 동일
    - `workbench_snapshot` 1회 + 접근 재확인 1회(세는 reader), 이유 본문 ref마다 get 1회
    - 전달·무응답이 없으면 `relays`·`no_responses` 키가 직렬화되지 않음
  - `notifications.rs`: 두 이벤트의 구성원 `ClientRelay`, 비구성원·다른 사안 `None`, 제거된 사람은 replay에서 제외
- [x] adapters·server:
  - `event_wire.rs` 두 arm round-trip, payload 키 = canonical 키, golden 바이트, `verify_reconstructed_event_payload`
  - `legacy_identity` 새 테스트
  - `client_relay_record_access.rs`. 계정은 소유자·관련 A, 관련 B, 비관련 C, 비구성원 E다.
    - 미인증이면 두 함수 모두 `not found`다.
    - E의 전달·무응답은 무작위 사안 UUID에 대한 응답과 같다.
    - C의 전달·무응답이 성공한다(D4). 결과 키는 정확히 `cursor, question, relay` / `cursor, no_response, question`이다.
    - A·B·C의 읽기 JSON이 `read_at_micros` 외 같고, 응답에 UUID가 없다. 이 사안에는 주장·불변 조건이 없으므로 `[E3]`·`[E4]` 허용 집합도 비어 있다.
    - 앞 TAB 이유와 `\u{7}` 이유는 그 문구로 거부되고, 다시 읽어도 무변화다.
- [x] wire·web:
  - DTO·enum, envelope round-trip(`"relayed"`·`"no_response_recorded"`), DTO 키 집합. 엔트리 1 질문 키 집합이 전달·무응답 없이 그대로임을 함께 단정한다.
  - 서버 함수·폼·이력·controller
  - 렌더 테스트(`dioxus_ssr`):
    - 네 상태 각각의 `data-question-status`, 미확인·단계 줄의 문구와 `data-record-kind`
    - 답 있는 질문에 미확인·단계 줄이 없음
    - 무응답 폼은 `relayed`에서만 렌더됨
    - 이력 li 문구·순서
    - 뒤늦은 답에서 무응답 li가 유지됨
    - 같은 질문을 `read_at_micros`만 다르게 두 번 렌더하면 li HTML이 같음(시간 파생 문구 없음)
    - `article` 없음, status/alert 기본 부재
  - hook 테스트(엔트리 1 `an_unknown_answer_survives_…` 패턴):
    - unknown 전달 → live 반영 → Reload 뒤 그 질문의 폼이 0개이고 전달 Recovery만 보이며, 보존 요청이 같다.
    - unknown 무응답 → live가 `no_response_recorded`로 바꿔 무응답 폼 조건이 거짓이 되어도 Recovery와 보존 요청이 남는다.
    - 확정 Conflict만 Reload 뒤 새 command id
  - 클라이언트 검증: 서버와 같은 한도·문구, raw 제어 문자(앞 TAB 포함), `Choose the channel.`, 두 날짜 문구. 요청은 0이다.
  - 엔트리 1 렌더·hook 테스트는 단정을 바꾸지 않고 통과해야 한다(Design Notes "엔트리 1 테스트와의 정합").
- [x] e2e·README -- Verification의 spec 3개 시나리오, `support.ts` helper, config 등록, README S-11 절(전달·무응답·고객 미확인·시간 규칙 없음)·목록·수

**Acceptance Criteria:**

- Given 세 구성원(소유자·관련, 관련, 비관련)과 질문 세 개, when 질문 2를 400일 전 날짜로 전달하고, 질문 1을 전달한 뒤 무응답을 기록하고, 질문 3은 보관만 하면, then 세 사람의 S-11이 새로고침 없이 같은 내용을 보인다:
  - 질문 3: `no_answer_recorded`·`Not relayed to the client yet.`
  - 질문 2: `relayed`·`Relayed to the client; no client answer recorded yet.`
  - 질문 1: `no_response_recorded`·`No response recorded (not an answer, agreement or acceptance)`
  - 세 질문 모두 `Unconfirmed by client`이고, 사안 버전 줄은 기록 전과 같다.
- Given 위 상태, when 팀이 전원 Agree하고 공식화하면, then 공식 뷰는 공식 v1을 보이지만 S-11 세 질문의 상태·이력·고객 미확인은 바뀌지 않는다.
- Given 무응답이 기록된 질문 1, when 고객 답을 기록하면, then 질문 1만 `answer_recorded`가 되고 미확인 줄이 사라진다. 무응답·전달 이력은 그대로 보인다.
- Given 전달·무응답의 응답 유실, when Reload 뒤 복구 동작을 누르면, then 원래 요청 본문 그대로 재전송되어 같은 receipt를 받고 기록은 1개다.
- Given memory·PG·Turso, when conformance를 돌리면, then `client_relay_record`가 같은 transcript다.
- Given 기존 golden·ledger 바이트(엔트리 1·3·4·5 포함), when 테스트를 돌리면, then 그대로이고 새 golden 2개만 더해진다. 기존 e2e는 바꾸지 않고 통과한다.
- Given PG·Turso compose, when 등록된 e2e 전체를 돌리면, then 엔트리 5 반영 뒤 수에 spec +1(`existing` +1)·stack당 test +3을 더한 수가 모두 통과한다(Verification의 수 규칙).

## Implementation Notes

- 구현 기준은 `5c1941a2df3fe42e852be24386bfb3f7ec5763ed`에 커밋된 엔트리 1–5다. `TopicCommandPorts`·`crate::command::topic_command_ports()`와 `CachedContent`·`ContextRecords`, `ClientStatementCorrected`·`ClientStatementRecorded::supersedes`의 실제 이름을 확인했다. 기존 질문·답·의견·정정·대체의 digest와 canonical golden은 유지한다.
- 보수적 설계 선택은 승인된 기본값 그대로다. 전달자는 기록 구성원이며 다른 사람 선택 입력은 없다. 무응답은 화면이 본 마지막 전달 번호에만 한 번 연결하고, 다시 전달하면 새 전달 번호가 생긴다. 상태는 중계 기록만 읽는 단일 `question_status`로 정하고 시간·합의·공식 상태로 전환하지 않는다.
- README의 실제 기준 수 `44 spec / 43 existing / 113 tests`에서 새 spec 1개·시나리오 3개를 더해 `45 / 44 / 116`으로 갱신한다.
- 도메인에는 기존 `ClientRelayEvent`의 nested arm 두 개만 추가했다. 질문·진술과 독립된 전달/무응답 번호, 연속 순서 fold, 마지막 전달 고정·중복 방지·답/미전달/날짜 오류 순서를 결정 표와 새 canonical golden 두 개로 고정했다. 기존 `answers_to`는 의견을 제외하고 정정·대체된 답도 유지한다.
- 명령은 사람 → raw 순수 검증 → 구성원 snapshot → replay 순서다. 새 쓰기는 정확히 사안·중계 stream만 선언하고 guard 없이 중계 이벤트 하나를 저장한다. 전달 본문은 0개, 무응답 이유 본문은 trim한 1개이며 header와 판단은 같은 한 번의 시계 값을 쓴다.
- S-11은 기존 `CachedContent`로 이유 ref당 get 1회를 공유한다. 질문 상태는 순수 함수에 위임하고 현재 handle/`a former member`만 싣는다. 빈 새 배열은 wire에서 생략한다. 기존 질문 key 집합·`no_answer_recorded` 값·답 결과 줄의 마지막 위치를 보존했다.
- 질문 번호에 고정된 답·전달·무응답 controller는 live·Reload와 폼 소멸 뒤에도 보존 요청을 유지한다. unknown일 때 답 안의 정정·대체를 포함한 모든 폼을 숨기되 stable controller와 diff baseline은 남긴다. 무응답 성공 문구의 전달 번호는 보존 요청에서 얻는다.
- exhaustive-match 확인: canonical/`topic_id`/fold·application 오류/상태·wire/web 상태·event-wire 표를 확장했다. ledger codec·PG/Turso projection no-op·귀속·memory `belongs`·notification/SSE는 기존 바깥 `ClientRelay(_)` 분기를 쓴다. AI assembler의 선택적 `_ => continue`, attention의 relay 제외, 진술 전용 원천/인용을 그대로 두었다. SSE 표에도 두 이벤트를 넣어 현재 구성원만 내용 없는 기존 종류를 받도록 고정했다.
- 현재 통과한 Rust 검증: domain 497개, wire 120개, application 837개(memory 공용 conformance 포함), web(server) 311개, event-wire 20개, legacy identity 16개, 서버 접근 2개, SSE 31개. 첫 application 실행에서 새 테스트의 전역 전달 번호와 expected stream 버전 오기를 발견해 테스트 seed/기준을 고쳤으며 제품 규칙이나 기대 상태를 바꾸지 않았다.
- 명령·종료 코드·총 경과 초·원문 로그는 `/tmp/ideapot-entry66-relay-record-20261105/evidence.jsonl`과 같은 디렉터리의 단계별 `.log`에 보존한다. 서버 접근 테스트의 637.84초 중 빌드는 10분 36초이고 두 테스트 실행은 각각 0.00초다(빌드와 테스트 시간을 구분).
- PG 공용 conformance는 테스트 실행 130.67초, Turso는 7개 테스트 실행 63.50초로 통과했다. strict workspace clippy·wasm web clippy·workspace check·fmt도 검토 수정 뒤 다시 통과했다. 원래 golden 수정은 0개이며 새 두 파일만 추가했다.
- 실제 Playwright `--list` 결과는 `116 tests in 45 files`이고 `existing`은 44개 spec이다. 새 PG compose spec의 세 시나리오는 모두 통과했다(브라우저 실행 28.0초, compose/npm 포함 invocation 40.97초). 검토 수정 뒤 compose image rebuild는 별도 515.99초다. 첫 편집 → live 새 전달 → 일반 Reload → 옛 전달 Conflict → Conflict 뒤 Reload의 새 요청까지 같은 세 번째 시나리오 안에서 검증했다.
- 사용자 지정 PG compose 회귀 9개 spec을 각각 별도 invocation으로 실행해 총 22개 테스트가 모두 통과했다. `client-relay-record` 3개(28.0초), `client-relay` 2개(11.4초), `client-relay-context` 3개(26.5초), `client-relay-interpretation` 3개(25.8초), `client-relay-correction` 3개(30.7초), `attention-list` 3개(24.8초), `topic-workbench` 1개(8.4초), `live-updates` 1개(3.6초), `consensus` 3개(8.7초)다. 괄호는 브라우저 실행 시간이며 compose/npm overhead는 단계 로그와 `evidence.jsonl`에 별도 총 시간으로 남겼다.
- 새 Rust 테스트는 58개이며 공용 conformance 시나리오 1개·기존 표의 새 이벤트 행·브라우저 시나리오 3개를 더했다. 전용 compose 프로젝트 `ideapot-entry66-record-20261105`는 마지막 `down -v`가 exit 0으로 끝나 disposable DB/RustFS volume까지 정리했다. 저장소 루트 `target/`는 만들지 않았다. 전체 PG/Turso 브라우저 suite와 repo-wide gates·stage/commit은 오케스트레이터 몫으로 남기며 plan 상태는 지시대로 `in-progress`다.
- 독립 검토 후 e2e의 무응답 이유 누출 검사는 JSON 직렬화 문자열의 부분 문자열 검색 대신 공용 `containsJsonString`으로 decode된 문자열 값을 재귀 검색한다. 구성원의 실제 `no_responses` 읽기 이력에서 같은 전체 여러 줄 이유를 찾는 양성 대조를 먼저 둔다. 최초 두 전달과 무응답 쓰기 전부터 소유자·컨설턴트 SSE probe를 열고 사안 알림 3개의 기존 key 집합·`client_relay` 종류·모든 입력 본문 부재를 단정하며, 뒤늦은 답의 별도 probe 단정도 유지한다.
- 위 독립 검토 수정은 spec의 strict TypeScript 검사(exit 0, 1.28초), compose image rebuild 1회(exit 0, 426.20초) 뒤 PG에서 `client-relay-record.spec.ts --project=existing --repeat-each=2`를 두 번 별도 실행해 검증했다. 각각 6개가 통과했고 브라우저 실행은 56.3초/58.3초, compose/npm 포함 invocation은 65.73초/61.87초다. 새 양성 대조와 전달·무응답·답의 내용 없는 SSE 검사가 총 12개 실행 안에서 모두 통과했다. 마지막 `down -v`는 exit 0(11.31초)이며 전체 명령·종료 코드·로그는 `/tmp/ideapot-entry66-reviewfix-20261105/evidence.jsonl`에 남겼다.


## Plan Change Log

- 2026-11-05: frozen 계약의 `[E1]`–`[E5]` 구현 여부 설명은 승인 당시 상태로 보존했다. 실제 구현은 모두 커밋된 현재 API를 사용한다. 엔트리 5의 실제 이름은 `CorrectClientStatementRequest`·`SupersedeClientStatementRequest`, `correct_client_statement`·`supersede_client_statement`, `ClientStatementCorrected`·`ClientStatementRecorded::supersedes`다.
- 2026-11-05: 상세 e2e 시나리오 1의 10단계에서 Q1 전달 이력을 2개로 적은 것은 전역 전달 번호와 질문별 개수를 혼동한 오기다. 같은 시나리오는 Q2에 전역 relay 1, Q1에 전역 relay 2를 각각 한 번 기록하므로 Q1·Q2의 전달 이력은 각각 1개로 검증한다. 기록·상태 전환 범위는 바꾸지 않는다.
- 2026-11-05: Verification의 수식에 등장하는 엔트리 5 예상 증가분을 다시 더하지 않고, 현재 README 실측 기준 `44/43/113`에 이 엔트리의 `+1/+1/+3`만 적용했다. 사용자 지정 targeted PG compose 목록은 각각 별도 invocation으로 실행한다.
- 2026-11-05: 공용 rollback 시나리오는 실제로 도달하는 fault 단계만 전달 batch에 주입한다. 전달은 본문 쓰기가 0개라 memory backend의 `ContentWrite` 단계에 도달하지 않는다. 그 반복에서는 전달을 정상 commit한 뒤, 본문이 1개인 무응답 batch에 `ContentWrite`를 포함한 다섯 단계를 모두 주입한다. 전달의 나머지 네 단계와 무응답의 전체 단계에서 원자 rollback·동일 batch 재시도를 유지한다.
- 2026-11-05: 질문의 전달 결과가 unknown일 때 이미 기록된 답의 정정·대체 폼도 숨기도록 기존 stable `StatementItem`에 기본값 false인 `hide_forms`를 전달한다. controller·draft baseline·복구·결과 줄은 unmount하지 않는다. 답 있는 질문의 전달 응답 유실 회귀도 추가해 “질문 li에 폼 0개” 경계를 지킨다.
- 2026-11-05: 새 e2e의 바깥 사안은 기존 `setupDecisionTopic`의 준비 hook에서 T 다음에 seed한다. 세 계정·명시적 사안 URL·비구성원/무작위 사안의 동일 응답 검증은 그대로이며 기존 fixture convention을 재사용한다.

- 2026-11-05: 검토에서 무응답 이유의 첫 입력 전에 본 마지막 전달 번호가 submit 시점의 live props로 바뀔 수 있는 문제를 확인했다. 기존 `Retry::drafting`의 첫 편집 고정 규칙을 `NoResponseForm`의 input/change에 적용하고, live 새 전달 → 단순 Reload → 옛 전달 번호 제출 Conflict → Conflict 뒤 Reload만 새 번호/명령 id를 쓰는 hook·브라우저 회귀를 추가해 통과했다.
- 2026-11-05: 독립 검토의 테스트 결함을 수정했다. 이유 원문의 실제 줄바꿈은 `JSON.stringify` 결과에서 `\\n`으로 escape되므로 기존 `not.toContain(text.reason)`은 누출을 잡지 못했다. decode된 문자열 재귀 검색과 실제 구성원 이력의 양성 대조로 바꾸고, 기존 뒤늦은 답 외에 앞선 두 전달·무응답 쓰기도 SSE 내용 없음 검증 범위에 넣었다. 제품 코드·계약·spec/test 수는 바꾸지 않았다.

## Review Triage Log

| 검토 | 판정 | 근거·조치 |
|---|---|---|
| quick-core | 해당 없음 | domain/wire/application의 상태·입력 순서·snapshot/commit·privacy와 바깥 relay 분기를 검토했고 구체적 결함은 없었다. 테스트 본문·conformance 전체를 별도 전수 검토한 것으로 확대 주장하지 않는다. |
| quick-web-e2e: 첫 편집 전달 번호 | medium · patch · 해결 | `Retry::submit`만 쓰면 처음 이유를 쓰는 동안 새 전달이 live 반영된 뒤 새 전달 번호에 기록할 수 있었다. 기존 첫 편집 `drafting(relay)` 패턴으로 baseline을 고정했고 hook·PG compose 브라우저 회귀가 실제 경로를 통과했다. |
| 독립 검토: 여러 줄 이유 누출 검사의 양성 대조·SSE 범위 | low · patch · 해결 | 직렬화 JSON에 실제 줄바꿈 원문을 찾는 기존 단정은 참 누출도 통과시킬 수 있었다. decode된 문자열 값을 재귀 검색하고 실제 구성원 이력으로 같은 전체 이유를 찾는 양성 대조를 추가했다. 두 전달·무응답 쓰기 전의 별도 probe 2개가 세 알림을 모두 검증하며 뒤늦은 답 probe도 유지한다. strict typecheck와 PG의 두 번 `--repeat-each=2` 실행(총 12개)이 통과했다. |


## Design Notes

- **plan checkpoint 아님:** 이 엔트리는 `plan_checkpoint`가 없다. 아래 "설계 선택"은 사용자 게이트 없이 이 계획의 기본값으로 진행한다. 구현자는 계약과 다른 선택이 필요하면 보수적인 쪽을 고르고 Plan Change Log에 적는다.
- **'고객 미확인'의 정의(기록만으로):**

  | 질문 상태(`question_status`) | 조건(중계 기록만) | wire `status` | 고객 미확인 | 단계 줄 |
  |---|---|---|---|---|
  | `Kept` | 답 없음, 전달 없음 | `no_answer_recorded` | 예 | `Not relayed to the client yet.` |
  | `Relayed` | 답 없음, 마지막 전달에 무응답 없음 | `relayed` | 예 | `Relayed to the client; no client answer recorded yet.` |
  | `NoResponseRecorded` | 답 없음, 마지막 전달에 무응답 있음 | `no_response_recorded` | 예 | `No response recorded for the latest relay. A recorded no response is not an answer, an agreement or an acceptance.` |
  | `AnswerRecorded` | 질문에 매인 답 진술 ≥ 1(무응답 뒤 포함) | `answer_recorded` | 아니오 | (없음) |

  - '고객 미확인'은 "이 질문에 대한 고객 답이 기록되지 않았다"는 뜻뿐이다. '답 기록됨'도 고객 확인·수용·합의를 뜻하지 않는다. 그래서 반대 표지 '확인됨'은 만들지 않는다.
  - 기록 순서는 stream 순서이고 시간이 아니다. 무응답은 자기가 가리키는 전달 번호(`relay`)로 마지막 전달에 매인다. 그래서 "무응답 뒤 재전달"은 날짜 비교 없이 `Relayed`로 돌아간다.
  - `CheckedBeforeRelay`·`*AfterRecording`의 날짜 비교는 명령 시점의 입력 검증일 뿐이다. 저장된 상태의 판정에는 쓰지 않는다.
- **이벤트·stream 선택:**
  - 엔트리 1 stream에 nested arm을 더한다. 그래서 새 `DomainEvent` 변형이 없고, `event_wire`·`ledger_codec`·PG/Turso `topic_store` no-op·`workbench_topic_of`·memory `belongs`·알림·SSE가 바깥 `ClientRelay(_)` arm으로 그대로 덮인다. 질문 존재·번호·마지막 전달 판정이 같은 stream expected 하나로 원자적이다.
  - 사안 stream에 쓰지 않으므로 기록이 표명·확인을 현재가 아니게 만들 길이 없다(Never의 핵심).
  - 전달을 진술 kind로 두지 않는 이유: 진술은 "고객이 한 말"이다(엔트리 1 경계 문장). 전달·무응답은 팀이 한 일·확인한 사실이다. 진술 번호를 쓰면 `[E3]` 원인·`[E4]` 인용 후보·`[E5]` 정정 대상에 섞인다.
  - 무응답에 `relay`를 싣는 이유: 무응답이 "어느 전달에 대한 것인지"가 출처다(AD-7). 또 화면이 본 마지막 전달이 commit 시점에도 마지막임을 `Conflict`로 보장한다(`[E3]` 버전 고정과 같은 규칙). 그래서 경합 뒤 재시도가 사용자가 보지 않은 새 전달에 무응답을 붙이는 일이 없다.
- **guard 분석(AD-2 부록, "unrelated writes conflict"):** 판단 입력은 구성원(사안 stream)과 질문·답·전달·무응답(중계 stream)뿐이다. 그래서 두 stream만 선언한다. 다른 구성원의 자료·주장·정렬·결정·실행 쓰기와는 충돌하지 않는다. 같은 사안의 중계 쓰기끼리와 사안 stream 쓰기와의 경합은 엔트리 1과 같은, 재시도할 수 있는 `Conflict`다.
- **replay 순서:** 사람 판정 → 순수 검증 → guard·snapshot·구성원 → replay → decide. 권한은 "구성원이면 누구나"(D4)라서 구성원 판정이 곧 권한 판정이다. 질문·전달·무응답·답은 지워지지 않는다. 그래서 replay 뒤의 상태 판정(답 있음·마지막 전달)이 성공했던 요청을 거꾸로 막지 않는다. 같은 command id의 replay는 decide보다 먼저 첫 receipt를 돌려준다.
- **제어 문자(교차 이슈):** 공용 `services::text_block`·`one_line`과 web `check`는 trim 뒤에 검사한다. 그래서 앞/뒤 TAB·CR 등이 trim으로 사라진다. 이 엔트리의 새 입력(이유)은 엔트리 1 중계 서비스의 raw 사전 검사 helper(`block`)와 web `check_original`만 쓴다. 공용 helper의 동작은 바꾸지 않는다(다른 명령의 계약).
- **S-11 DOM·문구**(e2e가 그대로 쓴다. `{n}` = 질문 번호, `{r}` = 전달 번호, `{k}` = 무응답 번호, `{date}` = `utc_date`(`YYYY-MM-DD UTC`), `{utc}` = `utc`, `{channel}` = 엔트리 1 채널 표시):
  - 질문 절 `section#client-questions`[E1]의 h2 바로 뒤에 `p#client-questions-unconfirmed-help` `A question stays unconfirmed by client until a client answer is recorded for it. Relaying it, a recorded no response, time passing, team agreement and officialization never confirm it.`(속성 없음)
  - 질문 li `li#client-question-{n}[data-question-status=…]`[E1] 안의 순서. `[E3]`·`[E4]`·`[E5]`가 진술 li 안에 더한 것은 그대로 둔다:
    1. 엔트리 1 머리 줄(kind·h3·text·by)
    2. 전달이 있으면 `ul#client-question-{n}-relays` > `li#client-question-relay-{r}[data-record-kind="question_relayed"]`:
       - `p#client-question-relay-{r}-kind` `Relayed to the client (recorded by the team)`
       - `p#client-question-relay-{r}-source` `Relay {r}: relayed by {relayer} · {channel} · relayed on {date}`
       - `p#client-question-relay-{r}-recorded` `Recorded at Topic v{t} · {utc}`
    3. 무응답이 있으면 `ul#client-question-{n}-no-responses` > `li#client-question-no-response-{k}[data-record-kind="no_response_recorded"]`:
       - `p#client-question-no-response-{k}-kind` `No response recorded (not an answer, agreement or acceptance)`
       - `p#client-question-no-response-{k}-reason.whitespace-pre-wrap` `{reason}`
       - `p#client-question-no-response-{k}-source` `Checked on {date} for relay {r} · recorded by {recorder} at Topic v{t} · {utc}`
    4. 답이 없으면:
       - 엔트리 1 `p#client-question-{n}-status[data-record-kind="no_answer_recorded"]` `No client answer recorded`(문구·id 그대로). 조건만 `answers.is_empty()`로 바뀐다.
       - 그 뒤 `p#client-question-{n}-unconfirmed[data-record-kind="client_unconfirmed"]` `Unconfirmed by client`
       - 그 뒤 `p#client-question-{n}-stage` 위 표의 단계 줄
    5. 엔트리 1 답 목록
    6. 질문 단위 unknown이 없을 때만 전달 폼:
       - `details` summary·form 이름 `Record that question {n} was relayed to the client`
       - `p#client-question-{n}-relay-help` `Record only that a topic member passed this question to the client, how and on which day. Nothing is sent from here. Relaying is not an answer: the question stays unconfirmed by client until a client answer is recorded. Your handle is shown as the member who relayed it.`
       - `Choice` `Channel`(엔트리 1 값·표시·`Choose explicitly`), input `Relayed on (UTC date)`
       - 버튼 `Record relay`(처리 중 `Recording…`)
       - field error scope `client-question-{n}-relay`
    7. 질문 단위 unknown이 없고 상태가 `relayed`일 때만 무응답 폼:
       - `details` summary·form 이름 `Record that the client did not respond to question {n}`
       - `p#client-question-{n}-no-response-help` `Record only that the client has not responded to the latest relay of this question (relay {r}). Nothing records this on its own: no deadline or elapsed time does. A recorded no response is not an answer, an agreement or an acceptance, and a later client answer can still be recorded. Your handle is shown as the recorder, and the record is visible to every topic member.`
       - textarea `Reason for recording no response`, input `Checked on (UTC date)`
       - 버튼 `Record no response`(처리 중 `Recording…`)
       - 요청의 `relay`는 렌더한 읽기의 마지막 전달 번호다.
       - field error scope `client-question-{n}-no-response`
    8. 전달 Recovery와 결과 줄(`OutcomeLine` id `client-question-{n}-relay`):
       - 성공 `p#client-question-{n}-relay-result[role=status][tabindex=-1]` `Relay {r} recorded for question {n}.`
       - 실패 `p#client-question-{n}-relay-error[role=alert]`
       - 복구: 이유 `Record relay again to confirm sends your earlier request unchanged; it cannot record a second relay.`, 버튼 `#client-question-{n}-relay-recovery` `Record relay again to confirm`(처리 중 `Confirming relay…`)
    9. 무응답 Recovery와 결과 줄(id `client-question-{n}-no-response`):
       - 성공 `No response recorded for question {n} after relay {r}. It is not an answer, an agreement or an acceptance.`
       - 복구: 이유 `Record no response again to confirm sends your earlier request unchanged; it cannot record a second no response.`, 버튼 `#client-question-{n}-no-response-recovery` `Record no response again to confirm`(처리 중 `Confirming no response…`)
    10. 엔트리 1 답 폼·답 Recovery·답 결과 줄(마지막, 질문 단위 unknown이면 답 폼도 숨음)
  - 클라이언트 검증 문구: `Choose the channel.`(엔트리 1), `Enter the date the question was relayed as YYYY-MM-DD.`, `Enter the date you checked for a response as YYYY-MM-DD.`, 이유 3문구는 서버와 같다. 날짜는 엔트리 1 `said_on`(네 자리 ASCII 연도·달력 왕복)을 쓴다.
  - 실패 규칙은 엔트리 1 그대로다: Conflict `Not recorded: the topic or the client relay changed. Reload the client relay and try again.` / 서버 문구 그대로 / `not found` → `Topic unavailable` / 그 밖 `Outcome unknown. Reload the client relay before trying again.`(Recovery가 보임)
  - 명령 재시도: 같은 입력이면 성공 전까지 같은 command id다(`Retry::submit(0, ..)`). 성공하면 `oncommitted(cursor)`다.
- **엔트리 1 테스트와의 정합(기존 단정 무변경):**
  - 엔트리 1 렌더 테스트에는 다음 단정이 있다:
    - 답 폼의 `"</details></li>"`
    - 답 결과 줄의 `"…</p></li>"`
    - unknown 답 뒤 li 전체에서 `"<form"`·`"<details"` 부재와 `"…</button>", "</li></ol>"` 순서
  - 그래서 새 폼·결과 줄은 답 폼 **앞**에 둔다(li의 마지막은 언제나 엔트리 1 답 부분). 그리고 "질문 단위 unknown이면 그 질문의 폼을 모두 숨김" 규칙을 둔다. 이 규칙은 UX로도 보수적이다. 답 결과를 모르는 동안 무응답을 기록하는 실수를 막는다.
  - 엔트리 1 빈 사안 테스트는 `data-record-kind`가 없다고 단정한다. 그래서 새 도움말 p에는 속성을 두지 않는다.
  - 이 배치로도 깨지는 기존 단정이 있으면, 단정을 고치지 말고 배치를 다시 맞춘다. 그래도 불가능하면 멈추고 보고한다.
- **exhaustive-match·새 arm 체크리스트(새 `DomainEvent` 변형 없음, nested arm 2개):**
  - 컴파일러가 강제하는 곳:
    - domain `ClientRelayEvent` canonical·`topic_id()`·`evolve`
    - application `relay_error`·S-11 읽기
    - wire `ClientQuestionStatusWire` 사상
    - web `status_attr`
    - adapters `event_wire.rs` 테스트 표의 variant match
    - `ClientRelayState` struct literal
  - 바깥 arm이라 무변경인 곳(리뷰로 확인):
    - `event_wire` 이름·payload, `ledger_codec` decode(serde), PG/Turso `apply_topic_projection` no-op
    - `workbench_topic_of`, memory `belongs`, `notification_topic`·`notification_decision`, SSE 매핑
    - comment·artifact·anchoring·round_opening 등의 no-op 목록
  - 컴파일러가 강제하지 않는 곳(리뷰):
    - `ContextAssembler`의 `_ => continue`
    - attention `items.rs`(중계 사실을 읽지 않음)
    - `[E3]` `client_statement_source`(진술만)
    - `[E4]` `cite_statements`(진술만)
    - `crates/application/tests/client_relay.rs`의 본문 ref 집합 match(`_` arm)
  - 새 golden 2개만, event_wire round-trip, legacy identity 새 테스트, 공용 conformance
  - `cargo check --workspace --all-targets --features ideapot-adapters/pg,ideapot-adapters/turso`로 나머지를 찾는다.
- **프라이버시 리뷰 체크리스트:**
  1. 결과·읽기 DTO·DOM·접근성 이름·SSE·오류 문구에 UUID가 없는가. 엔트리 1·3·4의 허용 집합을 넘지 않는가.
  2. `relayer`·`recorder`가 handle이나 `a former member`인가.
  3. 비구성원·없는 사안이 같은 `not found`인가. 새 오류 문구가 구성원 판정 뒤에만 나오는가.
  4. 사람 판정이 모든 읽기보다 먼저인가. 순수 검증이 port 호출 0인가. replay가 구성원 판정 뒤인가.
  5. raw 제어 문자 사전 검사가 trim보다 먼저인가.
  6. 알림이 내용 없이 현재 구성원에게만 가고 replay 때 다시 판정되는가.
  7. 이유 본문이 attention·AI·S-04·SSE에 들어가지 않는가.
  8. e2e 누출 검사가 자기가 입력한 것을 찾지 않는가.
- **성능(PG advisory lock):** 명령은 `workbench_snapshot` 1회 + 순수 fold + commit이다. S-11 읽기는 snapshot 1회 + 접근 재확인 1회 그대로이고, 본문 get은 무응답 이유마다 1회가 늘 뿐이다. 새 live 종류·새 읽기·새 표면은 없다.
- **e2e 주의(이전 리뷰 교훈):**
  - 폼은 닫힌 `<details>`라서 `form(clientQuestion(page, n), "Record that question {n} was relayed to the client")` 방식으로 연다. 한 li 안에 `Channel` combobox가 두 개 있을 수 있으므로 항상 그 폼 locator 안에서 `getByRole('combobox', { name: 'Channel', exact: true })`로 찾는다. `<option>` 문구는 단정하지 않는다.
  - 한 화면 commit 뒤에는 다른 화면의 `clientRelayRead`가 그 기록을 보일 때까지 기다린 뒤 단정한다.
  - "없음" 단정은 같은 화면의 양성 대조 뒤에 한다. 예: 질문 2의 `-unconfirmed`가 보이는데 질문 1에는 없음. 질문 2의 무응답 폼 disclosure가 있는데 질문 1에는 없음.
  - 시각 줄은 `/ · .+ UTC$/`로 맞춘다. `read_at_micros`·`Read at …`는 정규화한다.
  - 날짜는 테스트 안에서 `day(offset) = new Date(Date.now() + offset * 86_400_000).toISOString().slice(0, 10)`로 계산한다.
  - `page.on("response")`는 `json().catch(() => null)`을 쓴다. `Promise.withResolvers`와 `page.clock`은 쓰지 않는다(live·debounce timer를 흔든다). 시계 독립성은 Rust 테스트가 증명하고, e2e는 400일 전 전달로 확인한다.
  - 기존 spec의 `innerText`·`settledTopicText` 캡처를 grep한다. S-11은 별도 route라 S-02 전체 텍스트는 바뀌지 않는다. S-11 li에 줄이 더해지는 것은 S-11 캡처가 있는 spec에만 영향이 있으므로 확인한다.
- **다른 엔트리와의 계약:**
  - 5: 정정·대체는 답 진술을 지우지 않는다. 그래서 `AnswerRecorded` 판정은 그대로다. 엔트리 5가 `ClientRelayEvent` arm을 더하면 이 엔트리의 arm은 그 뒤다.
  - 7·8: 결과 검토 중계(`ResultReviewRelayed`)와 그 응답은 별도 기록이다. `ClientNoResponseRecorded`는 질문 전용이다. 7·8이 무응답 개념을 쓰려면 자기 이벤트를 둔다. 팀 합의·공식화·무응답·경과 시간은 수용이 아니다(같은 규칙).
  - 9: S-02 요약의 '고객 미확인 질문 수'는 `question_status(..).client_unconfirmed()`인 질문 수다. '무응답 기록 수'는 `NoResponseRecorded` 상태 질문 수를 권장한다(엔트리 9가 정한다). 무응답·미응답 질문에 대한 attention·독촉 항목은 없다.
  - 11: KF-1 5단계 '무응답 기록'은 이 화면·문구를 쓴다.
- **설계 선택(기본값, 사용자 게이트 없음):**
  1. 전달자 = 기록하는 구성원. 다른 구성원을 전달자로 고르지 않는다(handle 선택 입력·권한 규칙이 없음).
  2. 전달 입력 = 채널(엔트리 1 고정 5종) + UTC 날짜. 메모 본문은 없다.
  3. 무응답 입력 = 이유(필수, 1–1000, `\n` 허용) + 확인한 UTC 날짜. 고정 사유 목록은 없다.
  4. 무응답은 그 질문의 마지막 전달에만, 전달마다 최대 1개다. 답이 기록된 질문에는 기록하지 않는다. 다시 묻으려면 다시 전달한다.
  5. 전달은 언제나 허용한다(여러 번, 답 뒤에도).
  6. 날짜 규칙: 두 날짜 모두 기록일 + 1일까지 허용(엔트리 1 허용 오차). 확인일 ≥ 마지막 전달일. 전달일의 하한은 없다(오래전 전달의 사후 기록 허용).
  7. 번호: 전달·무응답 각각 사안 전체 일련번호. DOM id는 그 번호를 쓴다.
  8. wire `status`는 엔트리 1 enum에 두 값을 더한다. `Kept`는 기존 `no_answer_recorded`로 사상해 엔트리 1 바이트·e2e를 지킨다.
  9. 화면 문구는 위 DOM 절의 영어 문구 전부다(실제 고객 자료 반영 전 재확인 — envelope Decision).
  10. e2e는 3개 시나리오, 세 계정 + 바깥 사안, +1 spec·+3 test다.
- **이 엔트리에 없는 것:** Never 마지막 줄, 전달·무응답 기록의 정정·철회, 고객에게 보내는 기능, 기한 설정, S-02 요약. deferred-work에 새 항목은 더하지 않는다.
- **남는 위험:**
  - 기록자가 전달·무응답을 빠뜨리면 질문은 '보관'으로 남는다. 그래도 고객 미확인이라 수용으로 오해되지 않는다.
  - 잘못 기록한 전달·무응답을 고칠 명령이 없다. 이력으로 남고, 뒤에 기록한 답이 상태를 정한다.
  - 같은 사안의 동시 중계 쓰기는 재시도할 수 있는 `Conflict`다.
  - 웹 `Controller`·`Recovery`·`OutcomeLine` 사용처가 한 질문 li 안에서 셋으로 늘어난다(엔트리 10 정리 후보).

## Verification

**Commands:** (`set -o pipefail`, run-owned 로그, `unset RUST_LOG`, `RUST_BACKTRACE=1`. 컨테이너에서 물려받은 `CARGO_TARGET_DIR=/mnt/build/cargo-magicpot`·`RUSTC_WRAPPER=/mnt/build/bin/sccache`·`SCCACHE_DIR=/mnt/build/sccache-magicpot`를 먼저 확인하고, 저장소 루트에 `target/`가 없는지 본다. cargo는 한 번에 하나만 실행한다.)

- `cargo check --workspace --all-targets --features ideapot-adapters/pg,ideapot-adapters/turso` -- expected: exit 0(match·literal 누락 없음)
- `cargo fmt --all` 뒤 `cargo fmt --check`, `cargo clippy --workspace --all-targets --features ideapot-adapters/pg,ideapot-adapters/turso -- -D warnings` -- expected: exit 0, 새 `#[allow(clippy::...)]` 0건
- 다음 테스트를 돌린다 -- expected: exit 0(기존 golden 무변경, 새 golden 2개 통과):
  - `cargo test -p ideapot-domain`, `-p ideapot-wire`, `-p ideapot-application`
  - `-p ideapot-adapters --test event_wire`, legacy identity(`-p ideapot-adapters --features pg --lib legacy_identity`)
  - `-p ideapot-web --features server`
  - `-p ideapot-server --features test-kit --test client_relay_record_access --test client_relay_access` + SSE 테스트(`--lib sse::tests`)
- PG conformance(`DATABASE_URL=postgres://postgres:postgres@127.0.0.1:55434/postgres cargo test -p ideapot-adapters --features pg --test pg_persistence_conformance -- --ignored`)·Turso conformance(`cargo test -p ideapot-adapters --features turso --test turso_persistence_conformance`) -- expected: exit 0(`client_relay_record` 세 backend 같은 transcript)
- `cargo clippy -p ideapot-web --features web --target wasm32-unknown-unknown -- -D warnings` -- expected: exit 0
- targeted PG compose e2e를 각각 별도 invocation으로 돌린다 -- expected: 통과. 대상: `client-relay-record`, `client-relay`, `client-relay-context`, `client-relay-interpretation`, 엔트리 5 spec, `officialization`, `consensus`, `attention-list`, `topic-workbench`, `live-updates`, `ai-stale`, `private-revision`, `invariant-impact`. 무관한 spec 여럿이 timeout으로 실패하면 `cat /proc/loadavg /proc/pressure/io`를 확인하고 부하가 낮을 때 다시 돌린다.
- 전체 PG·Turso compose suite(orchestrator) -- 수 규칙:
  - 엔트리 4 계획 기준은 43 spec(`existing` 42)·stack당 110 test다.
  - 엔트리 5 계획이 더하는 수를 S5 spec·T5 test라 한다. 이 계획을 쓸 때 엔트리 5 계획 파일이 없어서 미정이다. 전례대로면 S5 = 1, T5 = 3이다.
  - 이 엔트리는 spec +1(`existing` +1)·test +3을 더한다. 그래서 expected는 (44+S5) spec·`existing` (43+S5)·stack당 (113+T5) test 통과다. S5 = 1·T5 = 3이면 45 spec·`existing` 44·116 test다.
  - README의 "N spec files and M tests"와 "runs the K baseline specifications"를 엔트리 5 반영 뒤 값에서 각각 +1·+3·+1로 바꾼다.
- 새 `e2e/client-relay-record.spec.ts`(`existing` project, config `testMatch`에서 엔트리 5 spec 뒤. 없으면 `client-relay-interpretation.spec.ts` 뒤). 공통 사항:
  - 세 `TRACER_*_PASSWORD`와 `IDEAPOT_CLI`가 필요하다. 시나리오마다 자기 사안을 쓰고 `test.setTimeout(240_000)`이다.
  - `support.ts` 새 helper[P6]:
    - 타입 `ClientRelayInput = { channel: ClientAnswerInput["channel"]; date: string }`, `ClientNoResponseInput = { reason: string; date: string }`, `ClientQuestionRelayedResult = { question: number; relay: number; cursor: string }`, `ClientNoResponseResult = { question: number; no_response: number; cursor: string }`
    - 비공개 `clientRelayCommand<P>`와 타입 `ClientRelayCommand<P>`[E1]에 결과 타입 매개변수 `R = ClientRelayResult`를 더한다(기본값이라 기존 호출부는 그대로).
    - `fillClientRelay(page, n, input)`, `recordClientRelay<P>(page, n, input)`: 결과 줄 문구·`role=status`·focus를 확인한다.
    - `fillClientNoResponse(page, n, input)`, `recordClientNoResponse<P>(page, n, input)`: 같음
    - 상수 `clientUnconfirmed`·`stageKept`·`stageRelayed`·`stageNoResponse`·`relayedKind`·`noResponseKind`·`notRelayed`·`alreadyAnswered`·`noSuchRelay`·`noResponseTwice`·`checkedBeforeRelay`
  1. **보관·전달·무응답·뒤늦은 답 · 합의/공식화와 경과 시간이 상태를 바꾸지 않음:**
     1. `setupDecisionTopic(browser, "client-record", () => {})`. 계정은 `tracer_owner`(소유자·관련), `tracer_observer`(관련), `tracer_consultant`(구성원·비관련)다. 세 사람 `openClientRelay`. 소유자 S-02 기준 버전 줄 `[data-component="topic-workbench"] > header > p`(엔트리 1 Change Log) = a0.
     2. 컨설턴트 `poseClientQuestion` Q1·Q2·Q3
     3. 소유자 `recordClientRelay(owner, 2, { channel: "email", date: day(-400) })`:
        - 요청 `payload.request` 키 정확히 `channel, command_id, question, relayed_on_micros, topic_id`
        - `relayed_on_micros == Date.parse(date + "T00:00:00Z") * 1000`
        - 응답 키 정확히 `cursor, question, relay`, `{question: 2, relay: 1}`
        - 결과 줄 `Relay 1 recorded for question 2.`
     4. 세 화면(live):
        - Q2 `data-question-status="relayed"`
        - `#client-question-2-status` `No client answer recorded`(엔트리 1 줄 유지)
        - `#client-question-2-unconfirmed` `Unconfirmed by client`, `data-record-kind="client_unconfirmed"`
        - `#client-question-2-stage` `stageRelayed`
        - `ul#client-question-2-relays > li` 정확히 1개, id `client-question-relay-1`, `-kind` `relayedKind`, `-source` `Relay 1: relayed by tracer_owner · Email · relayed on {day(-400)} UTC`, `-recorded` `/^Recorded at Topic v\d+ · .+ UTC$/`
        - Q3 `data-question-status="no_answer_recorded"`, `-unconfirmed` 있음, `-stage` `stageKept`. 양성 뒤 `#client-question-3-relays` 0개
     5. 컨설턴트 `recordClientRelay(consultant, 1, { channel: "meeting", date: day(-1) })` → `{question: 1, relay: 2}`. 관찰자가 `clientRelayRead`로 relay 2를 본 뒤 `recordClientNoResponse(observer, 1, { reason, date: day(0) })`:
        - 요청 키 정확히 `checked_on_micros, command_id, question, reason, relay, topic_id`, `relay == 2`
        - 응답 키 정확히 `cursor, no_response, question`, `{question: 1, no_response: 1}`
        - 결과 줄 `No response recorded for question 1 after relay 2. It is not an answer, an agreement or an acceptance.`
     6. 세 화면:
        - Q1 `data-question-status="no_response_recorded"`, `-unconfirmed`, `-stage` `stageNoResponse`
        - `li#client-question-no-response-1`: `-kind` `noResponseKind`, `-reason` = reason, `-source` `/^Checked on {day(0)} UTC for relay 2 · recorded by tracer_observer at Topic v\d+ · .+ UTC$/`
        - 무응답 폼 disclosure(summary `Record that the client did not respond to question 2`)가 Q2에 있고(양성), 그 뒤 Q1의 것은 0개
     7. 읽기 JSON(세 사람, `read_at_micros` 정규화 뒤 같음):
        - Q3 키 정확히 엔트리 1 집합(`answers, author, posed_at_micros, question, status, text, topic_version`)
        - Q2 = 엔트리 1 집합 + `relays`
        - Q1 = 엔트리 1 집합 + `relays, no_responses`
        - 전달 키 정확히 `channel, recorded_at_micros, relay, relayed_on_micros, relayer, topic_version`
        - 무응답 키 정확히 `checked_on_micros, no_response, reason, recorded_at_micros, recorder, relay, topic_version`
        - 응답에 `uuid`와 맞는 값이 없다(자기 입력 제외 규칙).
        - 소유자 S-02 버전 줄 = a0. `before = questions`(정규화)
     8. 팀 합의·공식화: `agreeOnWording(fixture, "Agree")` → `openPreview(observer)`·`officialize(observer)` → 공식 v1. 소유자 공식 뷰 `Official version 1 (current)`(양성). 세 사람이 `openClientRelay`로 다시 연다. `questions`가 `before`와 deep-equal이고, 세 질문 모두 `-unconfirmed`가 있다.
     9. 오래된 전달: Q2(400일 전 전달)가 여전히 `relayed`·`Unconfirmed by client`이고 `no_responses` 키가 없다. 소유자 `probe` 시작 → `reloadClientRelay` 두 번 → 두 읽기의 `questions`가 같다. probe에 T의 알림이 0개다(시간으로 생긴 쓰기 없음).
     10. 뒤늦은 답: 소유자·컨설턴트 `probe` → 컨설턴트 `recordClientAnswer(consultant, 1, …)` → `{question: 1, statement: 1}`. 세 화면:
         - Q1 `answer_recorded`, `ul#client-question-1-answers > li` 1개
         - `ul#client-question-1-no-responses > li` 1개(문구 그대로), `ul#client-question-1-relays > li` 2개
         - Q2 `-unconfirmed`가 있고(양성), 그 뒤 Q1의 `-unconfirmed`·`-stage`·`-status` 0개
     11. 두 probe의 T 알림 kind 집합 정확히 `["client_relay"]`이고, 키는 `notificationKeys`다. probe JSON에 reason·질문 본문이 없다. 소유자 S-02 버전 줄은 8단계 뒤 값과 같다. 공식 뷰는 `Official version 1 (current)`이고 재논의 줄 0개다.
  2. **거부는 쓰기 0 · 순서 규칙 · 낡은 전달 · 비구성원 · replay 권한:**
     1. 바깥 사안(소유자만, 컨설턴트 비구성원)을 먼저 `seedTopicAccounts`로 seed하고, 다음에 사안 T(소유자 관련, 컨설턴트 구성원)를 seed → 로그인 → 두 사람 `openClientRelay` → 컨설턴트 Q1·Q2 보관
     2. 화면 검증(요청 0, `page.on("request")` 카운터 두 endpoint):
        - 전달 폼에서 채널 미선택 → `Choose the channel.`
        - 날짜 `2025-1-3` → 전달 날짜 문구
     3. 소유자가 UI로 Q1 전달(call, `day(-1)`)을 한다. 이 요청을 `relayReq`로 잡는다.
     4. 컨설턴트 Q1 무응답 폼(요청 0 확인):
        - 이유 `"\tNo reply"`(앞 TAB) → `Remove control characters from the reason.`
        - 이유 `"   "` → `Enter why you are recording no response.`
        - 그 뒤 정상 무응답(`day(0)`)을 기록하고 `noResponseReq`로 잡는다 → `{question: 1, no_response: 1}`
     5. 잡은 본문을 바꿔 `replay`(새 command id). 모두 `ok == false`이고 문구를 포함한다:
        - 무응답 Q2(relay 1) → `notRelayed`
        - 무응답 Q1 relay 1 다시 → `noResponseTwice`
        - 이유 `"Line\u0007bell"` / `"No reply\t"` → 제어 문자 문구
        - 확인일 +1µs → 확인 날짜 형식 문구. `day(3)` → `The date you checked for a response cannot be later than today.`
        - relay 0 / 9 → `noSuchRelay`
        - 전달 question 9 → `There is no such client question in this topic.`
        - 전달 `day(3)` → `The date the question was relayed cannot be later than today.`
        - 전달 +1µs → 전달 날짜 형식 문구
        - 그 뒤 `reloadClientRelay`: Q1 relays 1·no_responses 1, Q2에 `relays` 키 없음
     6. 재전달과 낡은 번호:
        1. 소유자가 UI로 Q1을 다시 전달(`day(0)`) → relay 2. Q1 `relayed`, 무응답 li 1개 유지, 무응답 폼이 다시 보인다.
        2. `noResponseReq`의 relay 1 본문을 새 command id로 `replay` → `conflict` 문구
        3. relay 2·확인일 `day(-3)` → `checkedBeforeRelay`
        4. 쓰기 0(no_responses 1)
     7. 답 뒤 무응답: 컨설턴트가 UI로 Q1 답을 기록한다. Q1 `answer_recorded`, 전달 폼 disclosure가 Q1에 있고(양성) 무응답 폼 disclosure는 0개다. relay 2 무응답 본문 `replay` → `alreadyAnswered`, 쓰기 0
     8. 비구성원: 컨설턴트가 `relayReq`·`noResponseReq` 본문에서 `topic_id`만 바깥 사안/`randomUUID()`로 바꾸고 command id를 새로 해 `replay`한다. 두 응답의 `{ok, status, text}`가 같고, `not found`를 포함하며, 바깥 id를 포함하지 않는다. `noLeaks(consultant, [바깥 제목])`
     9. replay 권한: CLI `admin topic-member remove --topic T --actor-id {ownerId} --member-handle tracer_consultant` → 컨설턴트 S-11이 `Topic unavailable`(`cliLive`)이다. 잡아 둔 `noResponseReq`(원래 command id)를 `replay`하면 `not found`이고, 소유자 다시 읽기에서 no_responses 1 그대로다.
  3. **응답 유실 복구(전달·무응답):**
     1. 사안 T(소유자 관련, 컨설턴트 구성원) seed → 로그인 → 두 사람 `openClientRelay` → 컨설턴트 Q1 보관
     2. 소유자 `route("**/*record_client_question_relayed*")`에서 `route.fetch()` 뒤 `abort("failed")`(1회) → 전달 폼(email, `day(-1)`) `Record relay`:
        - `#client-question-1-relay-error` `clientRelayUnknown`·`role=alert`
        - 잡은 본문 `request`가 `{command_id, topic_id: T, question: 1, channel: "email", relayed_on_micros}`와 같다. 잡은 결과는 `{question: 1, relay: 1}`이다.
     3. 두 화면에 live로 `li#client-question-relay-1`이 보인다. 소유자 Q1에 `#client-question-1-relay-recovery` `Record relay again to confirm`(이유 문구)이 있고, 오류 줄이 그대로이며, Q1 폼 disclosure(전달·무응답·답)는 0개다.
     4. 소유자 `reloadClientRelay` → relays 1, 복구 버튼 그대로
     5. 클릭 → 응답 ok, `postData() === lost.body`, 결과가 잡은 결과와 같다. 결과 줄 `Relay 1 recorded for question 1.`·focus. 그 뒤 복구·오류 0개, relays 1
     6. 컨설턴트 `route("**/*record_client_no_response*")` fetch+abort(1회) → 무응답 폼(reason, `day(0)`) → 오류 줄 `clientRelayUnknown`. 잡은 본문 `relay == 1`, 잡은 결과 `{question: 1, no_response: 1}`
     7. 컨설턴트 화면 live:
        - Q1 `data-question-status="no_response_recorded"`
        - 무응답 폼 조건이 거짓이지만 `#client-question-1-no-response-recovery`가 남아 있다(stable controller 회귀)
        - `reloadClientRelay` 뒤에도 남는다
     8. 클릭 → `postData() === lost.body`, 같은 결과, 결과 줄·focus, no_responses 1
     9. 원래 두 요청 `replay` → 같은 receipt, 기록 수 그대로
- 영향받는 기존 spec -- expected: 무변경 통과. 엔트리 1–5 spec의 사안에는 전달·무응답이 없으므로 질문 키 집합·`data-question-status`·`#client-question-{n}-status`가 그대로다. S-11 li에 미확인 줄과 전달 폼 disclosure가 더해진다. 구현자는 기존 spec에서 S-11 li의 `innerText`·`details` 개수 단정을 grep해 영향이 없음을 확인한다.
- 라이선스 deny와 NOTICE diff -- expected: exit 0(새 의존성 없음)
- `git diff --stat <baseline> -- crates/domain/tests/golden/` -- expected: 새 파일 2개만, 수정 없음

**Manual checks (if no CLI):**

- 전달·무응답 batch를 테스트 출력으로 열어 확인한다:
  - expected가 정확히 [사안 `facts.version`, 중계 `state.version`]인가
  - `topic_guard`가 `None`인가
  - 이벤트 1개가 중계 stream에 있는가
  - 본문 쓰기가 0/1(trim한 이유)인가
- 코드 리뷰로 확인한다:
  - `question_status`·S-11 읽기·web 렌더 어디에도 `now_micros`·`Date`·경과 계산이 없는가(`read_at_micros` 한 곳 제외)
  - `services/attention`이 바뀌지 않았는가
- 전달·무응답이 있는 사안의 S-02·S-07·S-08·공식 뷰·attention JSON이 기록 전과 같은지 확인한다(`read_at_micros` 제외).

## Auto Run Result

- 결과: built. 2026-11-07.
- 게이트(전부 통과): fmt, clippy(+s3/extract), workspace_test 2031 passed, local_blob, s3_blob, extraction, pg_ignored, conformance(memory/PG/Turso), xtask_verify, wasm_build, wasm_clippy, license, e2e_pg 116 passed, e2e_turso 116 passed.
- e2e는 첫 실행에서 PG·Turso 모두 `topic-workbench`가 90초 테스트 타임아웃(컨텍스트 close에서 걸림), Turso에서 `facilitation-mode`·`objection` 각 1건이 실패했다. `topic-workbench`는 단독 실행에서 11초에 통과했고 두 stage 재실행에서 전부 통과했다(호스트 부하성 flake로 판단, 5.2의 Turso 1회 flake와 같은 spec).
- 리뷰: gpt-6.1-sol 리뷰어 1회, low 1건(여러 줄 사유 누출 검사가 JSON 이스케이프 때문에 무의미)을 패치하고 SSE 프로브 범위를 넓혔다.
- 새 golden 2개(기존 golden 변경 없음), 새 이벤트 2종(`ClientQuestionRelayed`, `ClientNoResponseRecorded`, 중첩 arm), 마이그레이션·의존성 없음.
