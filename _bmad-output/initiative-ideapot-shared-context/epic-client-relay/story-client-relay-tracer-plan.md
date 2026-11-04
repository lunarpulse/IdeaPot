---
title: '고객 중계 tracer: 고객 확인 질문과 기록된 고객 답을 S-11에서 구분해 보기'
type: 'feature'
ticket: '1'
created: '2026-11-04'
status: 'built'
baseline_revision: 'd8365c4f7dae7424e1e79592ef7ea778dcf4874a'
route: 'full'
route_source: 'auto'
risk: 'high'
review: 'quick'
review_source: 'pinned'
lenses_ran: []
review_loop_iteration: 0
followup_review_recommended: false
context:
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-client-relay/epic-client-relay.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-client-relay/tickets.toml'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-officialization-and-impact/story-scope-objection-plan.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-officialization-and-impact/story-impact-review-plan.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-officialization-and-impact/story-refactor-sweep-plan.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/architecture-ideapot-shared-context/architecture-ideapot-shared-context.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/deferred-work.md'
warnings: ['oversized']
deferred: []
---

<intent-contract>

## Intent

**Problem:** 구성원이 고객에게 확인할 질문과 고객이 실제로 한 답을 남길 곳이 없다. 지금은 자료(`source`)나 주장(`claim`)으로 적는 수밖에 없어서, 팀이 쓴 질문·고객 진술·팀 해석이 출처 없이 섞인다. 그러면 CAP-25, KF-1 2·5단계, 에픽 Done-when 1("S-11에서 질문·고객 답… 출처와 함께 구분")을 만족하지 못한다. architecture Capability Map은 FR-25를 `client_relay`에 두지만 코드에는 이 모듈이 없다.

**Approach:** 새 domain 모듈 `crates/domain/src/client_relay.rs`(`ideapot_domain::client_relay`)를 만든다. 사안마다 중계 stream 하나(`client_relay_stream_id(topic_id)`, 사안 workbench snapshot에 귀속)에 nested 이벤트 `DomainEvent::ClientRelay(ClientRelayEvent)`(`ClientQuestionPosed`·`ClientStatementRecorded`, 종류 `Answer { question }`)를 쌓는다. 5.10 `topic::scope_objection`과 같은 사안당 단일 stream 전례를 따른다. `services/client_relay.rs`는 5.11 `topic_command` prelude(`person` → 순수 입력 검증 → `member_snapshot` → replay → decide → 원자 commit)로 현재 사안 구성원 누구나(D4) 질문을 보관하고 그 질문에 대한 고객 답을 기록하게 한다. 새 S-11 `Route::ClientRelay`(`/topics/:topic_id/client-relay`)는 S-02 머리 링크에서 열린다. 이 화면은 '팀 질문'·'고객 답(원문)'·'고객 답 미기록'을 서로 다른 고정 표지로, 기록자 handle·채널·말한 날짜와 함께 보인다. 모든 현재 구성원이 같은 내용을 보고, 비구성원은 없는 사안과 같은 `not found`를 받는다(D2). 각 commit은 내용 없는 SSE `client_relay`를 현재 구성원에게 보낸다. 이 기록은 사안 stream·결정·표명·정렬·공식 stream에 쓰지 않으므로 사안 버전·정렬·합의가 바뀌지 않는다.

## Boundaries & Constraints

**Always:**

- 승인된 결정은 그대로 구현한다. D1: 별도 화면 S-11(`Route::ClientRelay`, `/topics/:topic_id/client-relay`)을 두고 기록 종류마다 고정 표지를 쓴다. D2: 모든 현재 구성원에게 같은 내용을 보이고, 비구성원·없는 사안·파싱할 수 없는 id는 같은 `not found`이며, SSE는 내용 없이 현재 구성원에게 보내고, AI 맥락 조립에는 넣지 않는다. D4: 관련 여부와 상관없이 현재 구성원 누구나 기록하고, 기록자 handle을 보이며, 고객 쪽 진술자는 계정이 아닌 표시 텍스트다. 고객은 로그인하지 않고 고객용 화면도 없다. 고객 진술·팀 해석·고객 수용은 서로 다른 기록 종류다. 이 엔트리는 앞의 두 종류 중 질문과 고객 답만 만든다.
- 저장(AD-2·AD-3·AD-4·AD-7). migration·projection 열·port 메서드는 만들지 않는다.
  - namespace `CLIENT_RELAY_NAMESPACE = Uuid::from_bytes([0x4a, 0x71, 0xc2, 0x0d, 0x6e, 0x93, 0x5b, 0x27, 0x8e, 0x63, 0x6c, 0x69, 0x65, 0x6e, 0x74, 0x72])`. 이 값은 decision·official·execution·scope objection·policy·notification namespace와 다르다. `pub fn client_relay_stream_id(topic_id) = Uuid::new_v5(&CLIENT_RELAY_NAMESPACE, topic_id.as_bytes())`. 사안의 질문과 진술은 모두 이 stream 하나에 쌓인다. 질문 번호와 진술 번호는 각자 따로 1부터 stream 순서대로 매기며 유일하고 바뀌지 않는다. 진술 번호는 엔트리 4의 의견도 함께 쓴다.
  - `DomainEvent::ClientRelay(client_relay::ClientRelayEvent)`. ledger `event_type`은 `"ClientRelay"`. serde는 externally tagged newtype arm(`ClientRelayEvent::ClientQuestionPosed(..)`·`::ClientStatementRecorded(..)`)을 쓴다. canonical은 nested 관례대로 arm마다 필드 이름순 map에 `event_type`을 더한다. payload에는 `schema_version`이 없고 header는 `schema_version: 1`이다. `ClientRelayEvent::topic_id()`를 둔다.
  - `ClientQuestionPosed { question: u64, topic_id: Uuid, topic_version: u64, author: Uuid, body: ContentRef }`. canonical 키는 `author, body, event_type, question, topic_id, topic_version`.
  - `ClientStatementRecorded { statement: u64, statement_id: Uuid, topic_id: Uuid, topic_version: u64, kind: ClientStatementKind, quote: ContentRef, speaker: ContentRef, channel: ClientChannel, source_time_micros: i64, recorder: Uuid }`. canonical 키는 `channel, event_type, kind, quote, recorder, source_time_micros, speaker, statement, statement_id, topic_id, topic_version`.
  - `ClientStatementKind::Answer { question: u64 }`. canonical은 `cause.rs` `ChangeTarget`과 같은 모양의 map `kind: "Answer"`, `question`이다. serde 형태는 `{"Answer":{"question":1}}`이다.
  - `ClientChannel { Meeting, Call, Email, Message, Other }`은 `encode_enum_tag`로 인코딩한다.
  - 필드의 의미:
    - `topic_version`은 그 commit이 판단한 snapshot의 사안 버전이다(당시 맥락, AD-7).
    - `source_time_micros`는 고객이 말한 날의 UTC 자정이다(AD-7 `source_time`).
    - `statement_id`는 IdPort 엔티티 id다. 이 엔트리에서는 쓰지 않는다. 엔트리 3의 원인 target과 엔트리 4의 주장 인용에 쓰이며, 어떤 DTO·DOM에도 나오지 않는다.
    - `author`·`recorder`는 명령 주체다.
    - `speaker`는 고객 쪽 진술자의 표시 텍스트 본문이다(계정 아님).
  - 사용자 글은 모두 `ContentRef` 본문(version 1)으로 둔다. 질문 본문, 원문 인용, 진술자 표시가 여기에 해당한다.
  - 귀속: `workbench_topic_of(ClientRelay(e)) = Some(e.topic_id())`. PG/Turso `topic_workbench_stream_projection`에서는 처음 귀속된 사안으로 묶이고, memory에서는 `belongs` arm으로 묶인다. 사안 stream에는 쓰지 않는다.
- domain 규칙(순수, `client_relay.rs`):
  - 상태: `ClientRelayState { version: u64, questions: Vec<QuestionRecord>, statements: Vec<StatementRecord> }`, `QuestionRecord { event_id, posed }`, `StatementRecord { event_id, recorded }`. 메서드는 `question(n)`과 `answers_to(n)`(진술 번호 순)이다.
  - `pub fn evolve(state, event_id, &ClientRelayEvent) -> Result<(), ClientRelayError>`. 다음 경우는 모두 `OutOfOrder`다: 번호가 연속하지 않음, 다른 사안, 없는 질문에 대한 답, 버전 overflow.
  - `pub fn decide_pose(facts: &TopicAccessFacts, state, PoseClientQuestion { topic_id, author, body }) -> Result<ClientQuestionPosed, ClientRelayError>`의 판정 순서:
    1. 사안이 다르거나 작성자가 현재 구성원이 아니면 `NotMember`
    2. ref version 0이면 `InvalidContentReference`
    3. 번호 = `questions.len() + 1`(`checked_add`, 넘치면 `Conflict`). `topic_version: facts.version`.
  - `pub fn decide_record_answer(facts, state, RecordClientAnswer { topic_id, statement_id, recorder, question, quote, speaker, channel, source_time_micros, recorded_at_micros }) -> Result<ClientStatementRecorded, _>`의 판정 순서:
    1. `NotMember`
    2. 질문이 없으면 `NoSuchQuestion`
    3. `source_time_micros > recorded_at_micros.saturating_add(SOURCE_TIME_LEEWAY_MICROS = 86_400_000_000)`이면 `SaidAfterRecording`
    4. ref version 0이면 `InvalidContentReference`
    5. 번호 = `statements.len() + 1`
  - `ClientRelayError { NotMember, NoSuchQuestion, SaidAfterRecording, InvalidContentReference, Conflict, OutOfOrder }`의 Display:
    - `NotMember`: `Only a current topic member can record client questions and answers.`
    - `NoSuchQuestion`: `There is no such client question in this topic.`
    - `SaidAfterRecording`: `The date the client said it cannot be later than today.`
    - `InvalidContentReference`: `Client relay content references require a positive version.`
    - `Conflict`: `Conflict: the topic or the client relay has changed.`
    - `OutOfOrder`: `The client relay record is out of order.`
- 명령(application 새 `crates/application/src/services/client_relay.rs`, 자유 함수, 새 `#[allow(clippy::...)]` 금지):
  - 타입:
    - `pub struct ClientRelayPorts<'a> { commit, reads, ids, clock }`. `ScopeObjectionPorts`와 같은 네 필드이고, 엔트리 2가 하나로 합친다.
    - `PoseClientQuestionRequest { topic_id, command_id, question: String }`
    - `RecordClientAnswerRequest { topic_id, command_id, question: u64, quote: String, speaker: String, channel: ClientChannel, source_time_micros: i64 }`
    - `ClientRelayReceipt { question: u64, statement: Option<u64>, cursor: String }`. 저장 receipt는 `{question, statement}`이고 cursor는 commit receipt의 마지막 token이다.
    - `pub async fn pose_client_question(ports, principal, request)`, `record_client_answer(..)`. 둘 다 `super::observe::command("client_relay", "PoseClientQuestion"|"RecordClientAnswer", ..)`로 감싼다.
  - 순서:
    1. `topic_command::person(principal, "Only a person can record client questions and answers.")`. 어떤 읽기·guard보다 먼저다.
    2. 순수 입력 검증. 읽기·쓰기는 0이다.
    3. `topic_command_key`, digest
    4. `member_snapshot`. command guard와 snapshot 하나를 잡고, 비구성원이거나 없는 사안이면 `NotFound`다.
    5. `fold_client_relay(&snapshot)`
    6. **여기서** `lookup_idempotent`. 구성원 권한(D4는 구성원이면 누구나)을 판정한 뒤에만 replay한다. 구성원에서 제거된 사람의 재시도는 `NotFound`를 받는다.
    7. `now = clock.now_micros()`를 한 번 읽는다. header `recorded_at`과 `recorded_at_micros`에 같이 쓴다.
    8. id 발급 순서: 답이면 `statement_id`, 본문 ref, 진술자 ref, 그다음 event id
    9. domain `decide_*`
    10. commit
  - batch(AD-2, `topic_guard: None`): expected는 정확히 두 개다. 사안 stream `facts.version`(구성원 사실, snapshot 뒤 제거를 잡음)과 중계 stream `state.version`(번호·질문 존재)이다. 이벤트는 중계 stream에 1개 쓴다. header `causation_id`·`correlation_id`는 command key이고 actor는 principal이다. `content_writes`는 질문이면 1(질문)이고, 답이면 2(원문·진술자)다. 두 번째 snapshot은 읽지 않는다.
  - digest(SHA-256, `lp` = `topic_command::length_prefixed`). command_type은 `"PoseClientQuestion"`·`"RecordClientAnswer"`이다. 같은 key에 다른 digest가 오면 port `Conflict`다.
    - 질문: `b"client-question-v1"` ‖ topic 16B ‖ lp(trim 질문)
    - 답: `b"client-answer-v1"` ‖ topic ‖ u64 BE question ‖ lp(trim 원문) ‖ lp(trim 진술자) ‖ u8 채널(0 Meeting·1 Call·2 Email·3 Message·4 Other) ‖ i64 BE `source_time_micros`
  - 입력 검증. trim한 뒤 char 수로 센다. 저장도 trim한 값이다. NFKC는 없다. 실패하면 `Invalid(문구)`이고 쓰기는 0이다.
    - 질문: `services::text_block` 1–1000. 문구는 `Enter the question for the client.` / `Remove control characters from the question.` / `Keep the question to 1000 characters or fewer.`
    - 원문: `text_block` 1–4000. 문구는 `Enter the client's words.` / `Remove control characters from the client's words.` / `Keep the client's words to 4000 characters or fewer.`
    - 진술자: `services::one_line` 1–120(줄바꿈 포함 제어문자 전부 거부). 문구는 `Enter who said it.` / `Remove control characters and line breaks from who said it.` / `Keep who said it to 120 characters or fewer.`
    - `text_block`은 `\n` 외 제어문자를 거부한다.
  - 오류 매핑:
    - `NotMember` → `NotFound`
    - `NoSuchQuestion`·`SaidAfterRecording` → Display 문구 그대로 `Invalid`
    - domain `Conflict`·port `Conflict` → `WorkbenchError::Conflict`
    - `InvalidContentReference`·`OutOfOrder` → `Unavailable`
- 읽기(S-11, AD-8, 성능 교훈):
  - `pub fn fold_client_relay(snapshot: &WorkbenchSnapshot) -> Result<ClientRelayState, WorkbenchError>`. `header.stream_id == client_relay_stream_id(topic)`이고 `e.topic_id() == topic`인 것만 접는다. `OutOfOrder`면 `Unavailable`이다.
  - `pub struct ClientRelayService { reads, access, content, clock }`(`ImpactReviewService`와 같은 `new`), `pub async fn read_reflected(&self, viewer, topic_id) -> Result<(ClientRelayWire, LedgerPosition), WorkbenchError>`. 순서:
    1. `workbench_snapshot` 1회(없으면 `NotFound`)
    2. `AccessService::topic_decision`(불허면 `NotFound`)
    3. fold
    4. 본문 get. ref는 기록마다 유일하므로 요청 안에서 ref마다 1회이고 캐시는 없다. 없으면 `Unavailable`.
    5. 이름은 `services::member_name`(현재 handle 아니면 `a former member`, UUID fallback 없음)
    6. 마지막에 `recheck_topic_access(viewer, topic_id, s1 사안 버전)`. 이것이 가벼운 접근 snapshot 1회다.
    7. `snapshot.access.authorization_position`을 돌려준다.
  - DTO에는 보는 사람마다 다른 필드가 없다. 모든 현재 구성원이 `read_at_micros`만 빼고 같은 JSON을 받는다.
- wire(새 `crates/wire/src/client_relay.rs`, `lib.rs`에 `pub mod client_relay; pub use client_relay::*;`). enum은 `rename_all = "snake_case"`. 요청은 `deny_unknown_fields`. 선택 필드는 `null`로 항상 직렬화해 키 집합을 고정한다. UUID는 요청의 `command_id`·`topic_id`뿐이고 결과·읽기 DTO에는 UUID가 없다.
  - `ClientChannelWire { Meeting, Call, Email, Message, Other }`
  - `PoseClientQuestionWire { command_id, topic_id, question: String }`
  - `RecordClientAnswerWire { command_id, topic_id, question: u64, quote: String, speaker: String, channel: ClientChannelWire, source_time_micros: i64 }`
  - `ClientRelayResultWire { question: u64, statement: Option<u64>, cursor: String }`
  - `ClientRelayWire { schema_version: u16 /*1*/, topic_version: u64, read_at_micros: i64, questions: Vec<ClientQuestionWire> /*번호 내림차순*/ }`
  - `ClientQuestionWire { question: u64, text: String, author: String, topic_version: u64, posed_at_micros: i64, status: ClientQuestionStatusWire, answers: Vec<ClientAnswerWire> /*진술 번호 오름차순*/ }`
  - `ClientQuestionStatusWire { NoAnswerRecorded, AnswerRecorded }`. 답이 하나 이상이면 `AnswerRecorded`다.
  - `ClientAnswerWire { statement: u64, quote: String, speaker: String, channel: ClientChannelWire, source_time_micros: i64, recorder: String, topic_version: u64, recorded_at_micros: i64 }`
  - `ChangeKind::ClientRelay`. snake_case `"client_relay"`이고 `ParticipationScope` 뒤, `Unknown` 앞에 둔다.
- 서버 함수(새 `crates/web/src/client_relay.rs`, `lib.rs`에 `pub mod client_relay;`). `scope_objection.rs`의 `ports()`·`principal()` 형태와 `impact.rs`의 `service()`·`viewer()` 형태를 따른다.
  - `#[server] pose_client_question(request: PoseClientQuestionWire)`, `#[server] record_client_answer(request: RecordClientAnswerWire)`는 `ClientRelayResultWire`를 돌려준다. principal이 없으면 `not found`이고, `WorkbenchError` Display는 그대로 `ServerFnError::new`에 넣는다.
  - `#[server] read_client_relay_reflected(topic_id: String, minimum: Option<String>)`는 `ReflectedReadWire<ClientRelayWire>`를 돌려주고 `live_updates::reflected`를 거친다. 파싱할 수 없는 id는 `not found`다.
  - `#[cfg(feature = "server")] pub async fn read_client_relay(topic_id: String)`는 서버 테스트용 unreflected 읽기다.
- 알림(AD-15, 내용 없음):
  - 새 `NotificationDecision::ClientRelay`.
  - `notification_topic(ClientRelay(e)) = Some(e.topic_id())`.
  - `notification_decision`의 `ClientRelay(_)` arm은 현재 구성원이고 `notification_topic == Some(topic)`이면 `N::ClientRelay`, 그 밖은 `N::None`이다.
  - SSE에서는 `NotificationDecision::ClientRelay => ChangeKind::ClientRelay`.
  - 재전송·실시간 모두 전달 시점의 사실로 다시 판정한다(기존 `AccessService::notifications` 경로).
- UI(S-11, S-09 규약). 목록은 `ol/ul/li`만 쓰고 `article`은 쓰지 않는다. `role="status"`·`role="alert"`는 로딩·사용자 동작의 결과와 실패에만 붙인다. 폼은 닫힌 `<details>` 안에 두고, summary는 폼 이름과 같게 한다. 정확한 문구는 Design Notes의 "S-11 DOM·문구"에 있다.
- 명령 소유권(Added lessons):
  - 질문 명령의 controller는 `div[data-reflected-cursor]` 안에서 언제나 mount된 `ClientRelayRecords`/질문 절 component에 둔다.
  - 각 답 명령의 controller는 질문 번호로 key된 `QuestionItem`에 둔다. 질문은 사라지지 않는다.
  - live 갱신·Reload가 unknown 요청을 지우지 않는다. 확정된 Conflict만 Reload 뒤 command id를 새로 만든다.
  - 폼 밖의 복구 동작은 보존된 **정확한** 요청을 다시 보낸다.
  - `crate::command`의 `Retry`·`use_retry`·`Command`·`check`·`failure`·`RecoveryWording`을 재사용한다. 두 wire 요청에 `impl Command`를 둔다.
- live·성능:
  - S-11의 `CLIENT_RELAY_KINDS = &[ChangeKind::Topic, ChangeKind::ClientRelay]`. `Topic`을 넣는 이유는 구성원 제거 시 이름이 `a former member`로 바뀌고 사안 버전 줄이 바뀌기 때문이다.
  - live에서 온 읽기는 300 ms debounce한다(`impact.rs`의 `read_minimum`·`gloo_timers` 패턴).
  - S-02·S-07·S-08·공식 뷰·attention의 live 종류와 요청 수는 그대로다. 사안 화면 첫 로드 요청은 +0이고, 링크 하나만 늘어난다.
- 세 backend(memory·PG·Turso)는 귀속·번호·멱등·conflict·rollback에서 같은 결과를 내야 하고, 공용 conformance로 고정한다. README에 S-11 절과 S-02 링크, e2e 목록·수를 갱신한다.

**Never:**

- 다음 이벤트를 쓰지 않는다: 사안 stream 이벤트, `TopicContextAdvanced`, 원인 변형(`ChangeCauseKind`·`ChangeTarget`), 결정·표명·정렬·공식·실행 stream 이벤트, `AlignmentInvalidated`. 질문·답 기록이 사안 버전·정렬·합의·재논의를 바꾸거나 열지 않는다(원인 경로는 엔트리 3).
- 고객 계정·로그인·고객용 화면·고객 연락처 레코드·외부 전송을 만들지 않는다. 무응답·미기록을 답·합의·수용으로 표시하거나 추론하지 않는다. 경과 시간에 따른 상태 전환도 없다.
- 다음 위치에 구성원·계정·이벤트·질문·진술·content UUID를 담지 않는다: 결과·읽기 DTO, DOM, 접근성 이름, SSE, 오류 문구. 보는 사람마다 다른 필드나 비구성원에게 존재를 알리는 응답(존재·개수·타이밍 oracle)도 만들지 않는다.
- 중계 기록을 `ContextAssembler` 입력·`EvidenceUsed`·S-04 공유 항목·attention 항목으로 쓰지 않는다(D2, 엔트리 9 전). AI 주체는 어떤 중계 명령도 할 수 없다.
- 다음을 만들지 않는다: 사안 전체 guard(`TopicSnapshotGuard`), migration, projection 열, port 메서드, CLI 명령, 새 `#[allow(clippy::...)]`, `serde_json::Value`.
- 기존 golden hex, 이벤트 바이트, 멱등 digest, 기존 e2e 단정, 기존 화면 문구·DOM id를 바꾸지 않는다. S-02 머리에 링크 하나를 더하는 것만 예외다.
- 이 엔트리 밖에 있는 것: 질문 전달·무응답(엔트리 6), 고객 의견·팀 해석(엔트리 4), 정정·대체(엔트리 5), 맥락 변경 표시와 S-09 원인 행(엔트리 3), 결과 검토 중계·수용(엔트리 7·8), S-02 요약 줄·attention(엔트리 9), Ports 통합(엔트리 2).

## I/O & Edge-Case Matrix

| Scenario | Input / State | Expected Output / Behavior | Error Handling |
|----------|--------------|---------------------------|----------------|
| 질문 보관 | 관련 구성원이 아닌 구성원 C가 질문 Q1 | 중계 stream `[ClientQuestionPosed{1, author C, topic_version a}]`, 본문 쓰기 1, receipt `{question:1, statement:null}`, 사안 버전 a 그대로, 구성원 전원 `client_relay` 알림, S-11 `no_answer_recorded` | 없음 |
| 답 기록 | 소유자 O가 Q1에 원문·진술자·Email·어제 날짜 | `[ClientStatementRecorded{1, Answer{1}, recorder O}]`, 쓰기 2, receipt `{question:1, statement:1}`, Q1 `answer_recorded` | 없음 |
| 한 질문에 여러 답 | Q1에 두 번째 답 | 진술 2, Q1 답 목록 `[1, 2]` | 없음 |
| 없는 질문 | question 9 | 쓰기 0 | Invalid("There is no such client question in this topic.") |
| 미래 날짜 | `source_time_micros` = now + 1일 + 1µs / now + 1일 | 거부 / 기록 | Invalid("The date the client said it cannot be later than today.") |
| 입력 | 빈·공백 질문·원문·진술자, `\u{7}`, 진술자의 `\n`, 1001·4001·121자 | 읽기·쓰기 0(port 호출 0) | Invalid(각 문구) |
| 비구성원 | 비구성원·없는 사안(명령 2개·읽기), 파싱할 수 없는 id(읽기) | 같은 응답, 쓰기 0 | NotFound("not found") |
| AI 주체 | non-Human | 읽기·쓰기 0 | Invalid("Only a person can record client questions and answers.") |
| 재시도 | 같은 command·같은 입력 | 첫 receipt replay, 이벤트 수 그대로 | 없음 |
| 다른 입력 | 같은 command id·다른 입력 | commit 없음 | Conflict |
| replay 권한 | 성공한 뒤 구성원에서 제거된 사람의 같은 command | replay 없음 | NotFound |
| 경합 | s1 뒤 다른 구성원의 중계 쓰기, 또는 s1 뒤 구성원 제거·사안 stream 쓰기 | 하나만 commit, 재시도는 새 s1로 판정 | Conflict |
| 응답 유실 | commit 성공, 응답 유실 | 보존 요청 복구 → 같은 receipt, 진술 1개 | 없음(웹 `Outcome unknown…`) |
| 다른 사안 | 사안 A 기록 | 사안 B 읽기·알림 무변화 | 없음 |
| 옛 데이터 | 기존 ledger·golden | 그대로 decode, S-11 `No client questions in this topic yet.` | 없음 |

</intent-contract>

## Code Map

- `crates/domain/src/client_relay.rs`(새), `crates/domain/src/lib.rs` -- `pub mod client_relay;`, `DomainEvent::ClientRelay` 변형, canonical arm `"ClientRelay"`. 모듈 안: namespace·`client_relay_stream_id`, 이벤트 2종, `ClientStatementKind`·`ClientChannel`(serde·`CanonicalEncode`), 상태·`evolve`, `decide_pose`·`decide_record_answer`, `ClientRelayError`+Display
- `crates/domain/src/access.rs` -- `NotificationDecision::ClientRelay`, `notification_topic`·`notification_decision` arm, 알림 표 테스트
- exhaustive no-op arm(컴파일러가 찾음; 아래는 `ScopeObjection` arm이 있는 곳 전부) -- `crates/domain/src/{comment.rs, artifact/mod.rs, constitution/mod.rs, substrate/mod.rs}`, `crates/domain/tests/round_opened_golden.rs`, `crates/application/src/projections/{artifact.rs, comment.rs, comment_thread.rs}`, `crates/application/src/services/{anchoring.rs, round_opening.rs(2곳)}`, `crates/adapters/src/{pg,turso}/topic_store.rs` `apply_topic_projection`의 no-op 목록
- `crates/domain/tests/client_relay.rs`(새), `crates/domain/tests/golden/client_relay_question_posed.canonical.hex`·`client_relay_statement_recorded.canonical.hex`(새 2개)
- `crates/application/src/ports/persistence.rs` -- `workbench_topic_of` arm
- `crates/application/src/testkit/commit_memory.rs` -- `belongs`에 `DomainEvent::ClientRelay(event) => event.topic_id() == topic_id`. `_ =>` fallback(`stream_id == topic_id`)이 있어서 컴파일러가 강제하지 않으므로 conformance로 고정한다.
- `crates/application/src/services/client_relay.rs`(새), `services/mod.rs`(`pub mod client_relay;`), `services/topic_command.rs`(모듈 doc의 명령 목록에 client relay 추가만), `crates/application/src/lib.rs` re-export. 서비스 쪽: `fold_client_relay`·`pose_client_question`·`record_client_answer`·`ClientRelayPorts`·요청 2종·`ClientRelayReceipt`·`ClientRelayService`. domain 쪽: `client_relay_stream_id`·이벤트·상태·`ClientChannel`·`ClientStatementKind`·`ClientRelayError`
- `crates/application/src/testkit/conformance/persistence.rs`(`mod client_relay;`, `run`에서 `participation_scope_objection` 다음 호출), `.../conformance/persistence/client_relay.rs`(새 시나리오 `client_relay`)
- `crates/adapters/src/event_wire.rs`(이름 `"ClientRelay"`·payload arm), `ledger_codec.rs`(decode arm `ideapot_application::ClientRelayEvent`), `legacy_identity.rs`(doc 한 줄 + 테스트), `crates/adapters/tests/event_wire.rs`
- `crates/wire/src/client_relay.rs`(새), `crates/wire/src/lib.rs`(모듈·`ChangeKind::ClientRelay`), `crates/wire/tests/envelope_round_trip.rs`
- `crates/server/src/sse/mod.rs` 매핑 arm, `crates/server/src/sse/tests.rs`, `crates/server/tests/client_relay_access.rs`(새)
- `crates/web/src/client_relay.rs`(새: 서버 함수 3개 + 테스트용 읽기, `ClientRelay` route component, 질문·답 폼, controller, 렌더 테스트), `crates/web/src/lib.rs`, `crates/web/src/routes.rs`(`use crate::client_relay::ClientRelay;`, `#[route("/topics/:topic_id/client-relay")] ClientRelay { topic_id: String }`를 `ImpactReview` 뒤에, S-02 머리 `Link#client-relay-link`), `crates/web/src/impact.rs`(`read_minimum`을 `pub(crate)`로만), `crates/web/src/workbench.rs`(`date_micros`·`utc_date`를 `pub(crate)`로만), `crates/web/src/live_updates.rs`(테스트 종류 목록)
- 테스트 -- `crates/application/tests/client_relay.rs`(새), `crates/application/tests/notifications.rs`(중계 이벤트 표)
- `e2e/client-relay.spec.ts`(새), `e2e/support.ts`(helper), `e2e/playwright.config.ts`(testMatch), `README.md`

## Tasks & Acceptance

**Execution:**

- [ ] domain -- `client_relay` 모듈 전부, `DomainEvent` 변형과 exhaustive 목록 전부, 알림 분기. 결정 표 테스트(`crates/domain/tests/client_relay.rs`):
  - golden 새 2개(질문: question 1·topic_version 7·author id(3)·body r(5,1); 답: statement 1·statement_id id(2)·Answer{1}·quote r(6,1)·speaker r(7,1)·Email·source_time 1_762_128_000_000_000·recorder id(4)). 기존 hex를 재생성하지 않고, `regen_or_assert`는 새 파일에만 쓴다.
  - nested canonical 모양(`"ClientRelay"` 키 아래), arm별 canonical 키 집합, serde JSON 모양(`{"ClientQuestionPosed":{..}}`, `{"Answer":{"question":1}}`, `"Email"`)
  - stream id: 결정적이고, 같은 사안의 decision·official·execution·scope objection stream id와 다르다.
  - `decide_pose` 3단계 순서
  - `decide_record_answer` 5단계 순서. 날짜 경계: +1일은 허용, +1일+1µs는 거부. 질문 번호와 진술 번호가 따로 증가한다.
  - `evolve` `OutOfOrder` 4종
  - `topic_id()`
- [ ] application·persistence -- `services/client_relay.rs`(명령 2개·fold·`ClientRelayService`), memory `belongs`, `workbench_topic_of`, re-export. conformance `client_relay`:
  - 고정 TOPIC `Uuid::from_u128(0x6A000)`, `owner`·`second_principal`(PG 계정 FK)
  - raw seed batch: `TopicOpened`, `TopicMemberAdmitted{second}`, owner `TopicMemberRelated`, `DecisionProposed`, owner Agree `DecisionStatementRecorded`. `scope_objection` 시나리오의 seed 방식과 같다.
  - second `pose_client_question`(고정 ids·clock) → 중계 stream `load_events` = [Posed]의 필드 전부·`causation_id`·`workbench_topic_of` Some → owner `record_client_answer` → [Posed, Recorded]
  - 같은 command replay → 같은 receipt·이벤트 수 불변. 같은 command·다른 입력 → `Conflict`
  - 없는 질문 → `Invalid`, 쓰기 0. 비구성원 principal → `NotFound`
  - snapshot을 고정한 뒤 다른 중계 쓰기 → `Conflict`. snapshot을 고정한 뒤 raw `TopicMemberRemoved{second}` → second의 commit `Conflict`
  - commit fault 단계 전부에서 rollback(선언 stream 버전·본문·receipt 없음)하고 같은 batch 재시도가 같은 receipt
  - 끝에 사안 stream·decision stream·statement stream 버전이 seed와 같고, `workbench_snapshot`의 중계 stream 밖 이벤트가 seed 직후와 같다.
  - `ClientRelayService::read_reflected`가 owner와 second에게 `read_at_micros` 외 같다.
- [ ] tests(application `crates/application/tests/client_relay.rs`, memory):
  - I/O 표 전 행
  - batch 고정: expected 정확히 [사안, 중계], guard 없음, 이벤트 1개, stream·causation·본문 쓰기 수, trim 저장
  - 사람 판정·입력 검증의 port 호출 0. `crates/application/tests/scope_objection.rs`의 기록 reader·commit 패턴을 쓴다.
  - 비구성원 응답 == 없는 사안 응답
  - replay 권한: 제거된 뒤 `NotFound`
  - 동시성(`hold_next_commit_at`): 두 구성원의 동시 질문 → 하나만 commit, 같은 command 재시도 → 질문 2. 보관 vs 구성원 제거 → `Conflict`
  - 읽기: 질문 내림차순·답 오름차순, 상태 2종, handle·`a former member`, `contains_uuid` 거짓, 구성원 간 동일, `workbench_snapshot` 1회 + 접근 재확인 1회(세는 reader), 마지막 재확인 실패 시 `NotFound`/`Conflict`, 다른 사안 중계 이벤트 제외
  - `notifications.rs`: 구성원(관련·비관련) `ClientRelay`, 비구성원·다른 사안 `None`, 제거된 사람은 replay에서 제외
- [ ] adapters·server:
  - `event_wire.rs`: 두 arm round-trip, payload 키 = canonical 키 집합, golden 바이트, `reconstruct_event`·`verify_reconstructed_event_payload`
  - `legacy_identity.rs`: `client_relay_references_do_not_acquire_legacy_rewrites`, `rewrite_references` doc에 "client relay facts" 추가
  - `sse/tests.rs`:
    - `client_relay_replays_client_relay_to_current_members_only`: resume(0) → 구성원에게 `client_relay`·topic_id·키 4개. 한 명을 제거하면 replay에 없다. 다른 topic sentinel.
    - `client_relay_change_kind_is_snake_case_on_the_wire`
  - `client_relay_access.rs`. 계정은 소유자·관련 A, 관련 B, 비관련 C, 비구성원 E.
    - 미인증이면 세 함수 모두 `not found`.
    - E의 보관·기록·읽기는 무작위 사안 UUID에 대한 응답과 같다.
    - C의 보관·기록이 성공한다(D4). 결과 키는 `cursor, question, statement`.
    - A·B·C의 읽기 JSON이 `read_at_micros` 외 같다. 키 집합이 고정이고 응답에 UUID가 없다.
    - 제어문자 원문이면 그 문구가 나오고 다시 읽어도 무변화다.
- [ ] wire·web:
  - DTO·`ChangeKind`, envelope round-trip(`"client_relay"`), DTO 키 집합 테스트
  - `client_relay.rs`의 서버 함수·S-11 component·controller, routes 변형·S-02 링크
  - 렌더 테스트(`dioxus_ssr`):
    - 빈 상태
    - 답 없는 질문: 표지 3종과 `data-record-kind`·`data-question-status`
    - 답 있는 질문: 출처 줄·기록자 줄·`#client-question-{n}-status` 없음
    - 순서
    - `article` 없음, status/alert 기본 부재
    - 결과 2문구·실패 규칙 4종
    - unknown 뒤 Recovery만 보이고 폼이 숨음
    - Reload가 unknown 요청을 보존하고 Conflict만 잊음
  - 클라이언트 검증 단위 테스트: 서버와 같은 한도·문구, `Choose the channel.`, 날짜 문구
- [ ] e2e·README:
  - 아래 Verification의 spec 2개 시나리오
  - `e2e/support.ts`:
    - `openImpactReview`·`impactRead`의 몸체를 비공개 `openAppliedRead(page, surface, endpoint, topic, navigate)`·`settledRead(page, endpoint, accept, timeout)`로 추출한다. 두 helper의 서명·동작은 그대로 둔다.
    - 새 helper `clientRelay`·`clientQuestion`·`openClientRelay`·`clientRelayRead`·`reloadClientRelay`·`poseClientQuestion`·`fillClientAnswer`·`recordClientAnswer`, 상수 `clientRelayUnknown`, 타입 3개
  - config `testMatch`에 `client-relay.spec.ts`(`existing`). README S-11 절·S-02 링크·목록·수.

**Acceptance Criteria:**

- Given 소유자(관련)와 관련 구성원이 아닌 구성원, when 비관련 구성원이 S-02 링크로 S-11을 열어 질문 2개를 보관하고 소유자가 질문 1에 고객 답을 기록하면, then 두 사람의 S-11이 새로고침 없이 같은 내용을 보인다. 질문 1은 `Team question (written by the team)`과 `Client answer (client statement, verbatim)`를, 질문 2는 `No client answer recorded`를 각각 작성자·기록자 handle과 함께 보인다. S-02의 사안 버전 줄과 S-08 결정 패널 텍스트는 기록 전과 같다.
- Given 비구성원, when S-11을 열거나 두 명령을 보내면, then 없는 사안과 같은 응답을 받고 사안 제목·내용이 어떤 표면에도 없다.
- Given 답 기록의 응답 유실, when Reload 뒤 복구 동작을 누르면, then 원래 요청 본문 그대로 재전송되어 같은 receipt를 받고 진술은 1개다.
- Given memory·PG·Turso, when conformance를 돌리면, then `client_relay`가 같은 transcript다.
- Given 기존 golden·ledger 바이트, when 테스트를 돌리면, then 그대로이고 새 golden 2개만 더해진다. 기존 e2e는 바꾸지 않고 통과한다.
- Given PG·Turso compose, when 등록된 e2e 전체를 돌리면, then 41 spec(`existing` 40)·stack당 104 test가 모두 통과한다.

## Implementation Notes

### 구현 결과

- 승인된 기본값 19개와 `<intent-contract>`를 그대로 유지했다. 실제 기반 커밋은 `d8365c4f7dae7424e1e79592ef7ea778dcf4874a`이며 상태는 요청대로 `in-progress`로 남겼다. staging·commit은 하지 않았다.
- 최상위 `client_relay` 도메인, 사안당 단일 중계 stream, 질문·답 이벤트, 독립 번호, canonical·serde·오류 문구를 구현했다. 새 golden은 `client_relay_question_posed.canonical.hex`와 `client_relay_statement_recorded.canonical.hex` 두 개뿐이며 기존 golden을 재생성하지 않았다.
- `topic_command` prelude를 재사용했다. 사람 판정·순수 검증 뒤 snapshot 하나에서 구성원 권한을 확인하고 replay를 조회한다. 명령마다 시계는 한 번만 읽으며, expected는 사안·중계 stream 두 개이고 `topic_guard`는 없다. 사안 버전·결정·표명·정렬·공식·실행 stream은 바뀌지 않는다.
- 읽기는 full snapshot 1회와 마지막 light 접근 재확인 1회다. 본문은 ref마다 한 번 읽고 이름은 현재 handle 또는 `a former member`로만 내보낸다. DTO에는 계정·구성원·이벤트·진술·본문 UUID가 없다.
- canonical, `event_wire`, `ledger_codec`, PG/Turso 귀속·projection no-op, memory `belongs`의 숨은 fallback 앞 arm, 공용 conformance, legacy identity, 알림 판정, SSE 매핑을 연결했다. 기존 `ContextAssembler`의 `_ => continue`·`_ => false` 경로는 중계 이벤트를 계속 제외하므로 수정하지 않았다.
- S-11 route·서버 함수·닫힌 질문/답 폼·고정 표지·출처 줄을 구현했다. 질문 controller는 항상 mount된 기록 component가, 답 controller는 질문 번호로 key된 항목이 소유한다. 실브라우저에서 응답 유실 → live 반영 → Reload → 보존한 본문 그대로 복구 → 같은 receipt·답 1개를 확인했다. S-02에는 머리 링크 하나만 추가했고 읽기와 live 종류는 늘리지 않았다.
- 공용 e2e helper를 추출하되 기존 `openImpactReview`·`impactRead` 서명과 동작은 유지했다. 기존 spec의 단정은 변경하지 않았다. README의 S-11 설명·S-02 링크·목록·수를 갱신했다.

### 최초 구현 검증 근거

모든 cargo 명령은 상속한 `/mnt/build/cargo-magicpot`·sccache 설정을 확인한 뒤 하나씩 실행했다. `RUST_LOG`를 해제하고 `RUST_BACKTRACE=1`을 사용했으며 저장소 루트 `target/`은 만들지 않았다. 전체 로그 위치는 `/tmp/ideapot-client-relay-tracer-20261104/`이다.

| 실행 명령 | 결과 | 총 소요 | 로그 |
|---|---|---:|---|
| `cargo fmt --all` | 종료 0 | 1.35초 | `fmt.log` |
| `cargo fmt --check` | 종료 0 | 1.16초 | `fmt-check.log` |
| `cargo check --workspace --all-targets --features ideapot-adapters/pg,ideapot-adapters/turso` | 종료 0 | 16.33초 | `workspace-check-fixed.log` |
| `cargo clippy --workspace --all-targets --features ideapot-adapters/pg,ideapot-adapters/turso -- -D warnings` | 종료 0 | 27.87초 | `workspace-clippy.log` |
| `cargo clippy -p ideapot-web --features web --target wasm32-unknown-unknown -- -D warnings` | 종료 0 | 13.92초 | `wasm-clippy.log` |
| `cargo test -p ideapot-domain` | 417 통과 | 4.57초 | `domain-tests.log` |
| `cargo test -p ideapot-wire` | 103 통과 | 4.73초 | `wire-tests.log` |
| `cargo test -p ideapot-application` | memory conformance 포함 721 통과 | 49.41초 | `application-tests.log` |
| `cargo test -p ideapot-adapters --test event_wire` | 18 통과 | 13.90초 | `event-wire-tests.log` |
| `cargo test -p ideapot-adapters --features pg --lib legacy_identity` | 13 통과 | 2.06초 | `legacy-identity-tests.log` |
| `cargo test -p ideapot-web --features server` | 253 통과 | 34.50초 | `web-tests.log` |
| `cargo test -p ideapot-server --features test-kit --test client_relay_access` | 1 통과 | 41.68초 | `server-access-tests.log` |
| `cargo test -p ideapot-server --features test-kit --lib sse::tests` | 30 통과 | 43.48초 | `server-sse-tests.log` |
| `DATABASE_URL=postgres://postgres:postgres@127.0.0.1:55434/postgres cargo test -p ideapot-adapters --features pg --test pg_persistence_conformance -- --ignored` | 1 통과 | 176.73초 | `pg-conformance.log` |
| `cargo test -p ideapot-adapters --features turso --test turso_persistence_conformance` | 7 통과 | 86.80초 | `turso-conformance.log` |

- Rust 검증 합계는 1,564개 통과·실패 0개다. 새 전용 테스트는 domain 16개, application 19개, web 12개이며 wire DTO·알림·adapter round-trip·legacy identity·서버 접근·SSE 회귀도 실행했다. 공용 `client_relay` conformance가 memory·PG·Turso에서 모두 통과했다.
- 최초 workspace check는 web 테스트의 지역 변수 `probe`가 같은 이름의 helper를 가린 `E0618` 한 건으로 실패했다. 지역 변수만 `mounted`로 고친 뒤 위 check·fmt check·clippy·테스트를 통과했다. 최초 시간 측정 wrapper는 `/usr/bin/time`이 없어 cargo 실행 전에 종료 127이었고, shell 내장 `time -p`로 바꿨다. 이 두 최초 실패는 숨기지 않고 원 로그와 실행 기록에 남겼다.
- 읽기 전용 backend·frontend 리뷰에서 수정할 구체적 결함은 남지 않았다. I/O 표의 권한·검증·replay·경합·rollback·다른 사안·옛 데이터 행은 domain/application/server/conformance로, 응답 유실 행은 web 단위 테스트와 새 브라우저 시나리오로 확인했다.

### 최초 구현 PG compose 브라우저 회귀

`docker compose --profile e2e down -v` 후 `docker compose --profile e2e build`를 **한 번만** 실행했다(502.74초). 아래 각 spec은 별도 `docker compose --profile e2e run --rm playwright /bin/sh -ec "npm ci --no-audit --no-fund && npx playwright test <spec>.spec.ts --project=existing --reporter=list"` 호출이며 모두 첫 실행에서 종료 0이었다. 총 시간에는 compose 준비·npm 설치가 포함되고 브라우저 시간은 Playwright가 보고한 값으로 분리했다.

| spec | 통과 | 브라우저 시간 | 총 시간 |
|---|---:|---:|---:|
| `client-relay` | 2 | 11.3초 | 22.15초 |
| `topic-workbench` | 1 | 8.2초 | 11.35초 |
| `impact-review` | 3 | 22.0초 | 25.11초 |
| `scope-objection` | 3 | 38.7초 | 41.83초 |
| `officialization` | 5 | 55.4초 | 58.54초 |
| `attention-list` | 3 | 25.2초 | 28.37초 |
| `consensus` | 3 | 8.3초 | 11.39초 |
| `ai-stale` | 4 | 19.5초 | 22.63초 |
| `private-revision` | 1 | 4.9초 | 7.98초 |
| `invariant-impact` | 1 | 11.2초 | 14.33초 |
| `live-updates` | 1 | 3.8초 | 6.90초 |
| `epic-officialization` | 2 | 46.2초 | 49.74초 |

- 합계 **12 spec·29 test 통과**다. 각 로그는 `e2e-<spec>.log`다. 전체 페이지 텍스트 비교를 하는 `ai-stale`·`invariant-impact`, workbench 범위의 `private-revision`·`epic-officialization`, 거부 화면을 비교하는 `topic-workbench`·`live-updates`를 포함했다.
- `npx playwright test --list --reporter=list`는 `Total: 104 tests in 41 files`를 보고했다(`e2e-registration-list.log`). `existing` 40 spec 등록과 README의 41/40/104 수를 확인했다. 이는 전체 실행 결과가 아니라 등록 수 확인이다.
- 전체 PG·Turso compose suite와 license deny·NOTICE gate는 요청대로 오케스트레이터에게 남긴다. 여기서는 새 의존성·migration·projection 열·port 메서드를 추가하지 않았다.
- 마지막 `docker compose --profile e2e down -v`도 종료 0으로 완료했다(10.86초, `compose-after-down.log`). 기존 standalone PG/RustFS 컨테이너는 건드리지 않았다.
- 변경 manifest는 `/tmp/ideapot-client-relay-tracer-20261104/owned-changed-files.txt`의 49개 파일이다. 기존 golden 변경 0개·새 golden 2개를 확인했다. 별도로 관찰된 다음 엔트리의 `story-context-changing-statement-plan.md` 변경은 사용자 소유로 보존하고 이 구현의 manifest·diff에서 제외했다.


### 독립 리뷰 보정 및 재검증

- 추가 독립 리뷰의 patch 3건을 보정했다. `scope_objection`·`execution`과 공용 text helper·web `check`도 trim 뒤 제어문자를 검사하는 것을 확인했으므로 다른 명령의 동작은 바꾸지 않았다. 중계 전용 원문 precheck를 추가해 질문·원문은 `\n`만 허용하고 진술자는 모든 제어문자를 거부한 뒤 기존 trim·길이 검사를 재사용한다.
- application·web 테스트에 TAB·CR·VT·FF·NEL 각각의 앞/뒤 위치를 세 필드 모두에 추가했고 진술자의 앞/뒤 LF도 확인했다. application spy는 모든 경우 guard·snapshot·replay·commit 호출, id 발급과 clock 읽기가 0임을 확인한다. web의 순수 검증은 정확한 필드 오류를 반환하며 브라우저에서는 질문·원문·진술자 앞 TAB이 요청 0회로 거부됨을 확인했다.
- `source_time_micros.rem_euclid(86_400_000_000) != 0`이면 application의 순수 검증 단계에서 기존 날짜 문구 `Enter the date the client said it as YYYY-MM-DD.`로 거부한다. 저장된 receipt가 있는 같은 command id에도 port 조회 전에 거부하며 server-fn 회귀에서 `1`, `-1`, 극값 등으로 확인했다. 음수·epoch의 정상 자정과 정렬된 +1일 허용 경계는 유지했다. +1일+1µs는 날짜 형식 오류, 정렬된 +2일은 기존 미래 날짜 오류로 각각 검증한다.
- UTC 날짜 표현의 사용자 입력 검증은 application 경계가 소유하도록 했고 domain의 오류 집합·시간 판정 순서는 바꾸지 않았다. domain의 `i64::MIN`·포화 산술 테스트는 내부 시간 판정의 검증이며 서버가 그 입력을 허용한다는 뜻이 아니다. 기존 +1일/+1µs·포화 경계 단정은 그대로 실행했다.
- `said_on`은 숫자 parser를 부르기 전에 정확히 10바이트인 ASCII `YYYY-MM-DD` 모양과 네 자리 연도를 확인한다. 실제 달력 날짜의 왕복 검사는 유지했다. `9223372036854775807-03-01` 등 큰 연도, 음수·다섯 자리 연도·비ASCII 숫자는 오류로 반환하며 정상 경계 연도·윤일·epoch는 유지한다. 공용 `workbench::date_micros`와 다른 화면은 수정하지 않았다.
- 이 절은 보정 **후** 재실행한 범위이며 앞의 1,564개·12 spec 기록은 최초 구현 시점의 검증이다. 보정 로그는 `/tmp/ideapot-client-relay-review-patches-20261104/`에 있다.

| 실행 명령 | 결과 | 총 소요 | 로그 |
|---|---|---:|---|
| `cargo fmt --all` | 종료 0 | 1.19초 | `fmt.log` |
| `cargo fmt --check` | 종료 0 | 1.10초 | `fmt-check.log` |
| `cargo clippy -p ideapot-domain -p ideapot-application -p ideapot-web -p ideapot-server --all-targets --features ideapot-web/server,ideapot-server/test-kit -- -D warnings` | 종료 0 | 19.63초 | `targeted-clippy.log` |
| `cargo clippy -p ideapot-web --features web --target wasm32-unknown-unknown -- -D warnings` | 종료 0 | 8.09초 | `wasm-clippy.log` |
| `cargo test -p ideapot-application --test client_relay` | 21 통과 | 9.18초 | `application-client-relay-tests.log` |
| `cargo test -p ideapot-domain` | 417 통과 | 0.67초 | `domain-tests.log` |
| `cargo test -p ideapot-web --features server` | 255 통과 | 25.37초 | `web-tests.log` |
| `cargo test -p ideapot-server --features test-kit --test client_relay_access` | 1 통과 | 31.33초 | `server-access-tests.log` |

- 보정 후 Rust 테스트는 합계 **694개 통과·실패 0개**다. application·web의 새 단위 테스트 각 2개와 server-fn의 비자정 날짜 회귀를 포함한다. 저장 구조·codec·귀속·persistence 코드는 바뀌지 않아 요청대로 PG/Turso conformance는 재실행하지 않았다. golden·의존성·frozen 계약·상태도 바꾸지 않았다.
- 폼의 거부 동작이 달라져 PG compose image를 한 번 새로 build했다(413.05초). 그 뒤 `client-relay.spec.ts`만 한 번 실행해 **2개 통과**했다(Playwright 11.8초, 준비 포함 21.51초). 앞 TAB의 세 필드·큰 연도 입력의 요청 0회와 raw 비자정 replay 거부를 기존 시나리오에 더했고, 원래의 live·응답 유실·정확한 본문 복구·권한 철회 단정은 유지했다. 브라우저 등록 수는 그대로다.
- build 전과 검증 후 `docker compose --profile e2e down -v`가 모두 종료 0이었다. 마지막 teardown은 10.96초이며 volume 제거를 확인했다. 루트 `target/`은 없고 staging·commit은 하지 않았다.

## Plan Change Log

- 2026-11-04: 승인된 19개 기본값과 frozen 계약의 변경은 없다. 실제 S-02 DOM을 확인해 e2e 기준 버전 줄은 `[data-component="topic-workbench"] > header > p`의 `Purpose v{p} · Topic v{t}`를 사용했다. 계획의 첫 `[data-reflected-cursor] > p`는 다른 패널의 `Read at`을 포함하므로, 같은 의미의 실제 고정 버전 줄을 택했다.
- 2026-11-04: e2e의 미래 날짜 거부는 먼저 실제 답 폼으로 +3일 날짜를 보내 서버 endpoint·요청 본문을 확보하고 나머지 거부 replay의 template로 재사용했다. 없는 endpoint 이름을 가정하지 않았고 검증 범위·기대 문구는 줄이지 않았다.
- 2026-11-04: 날짜의 잘못된 형식을 보수적으로 해석해 `date_micros`와 `utc_date` 왕복 결과가 입력 `YYYY-MM-DD`와 같은지도 확인했다. 따라서 `2025-02-30`·`2025-1-3`은 계획의 날짜 오류 문구로 거부한다. 이름이 정해져 있지 않던 e2e 타입 3개는 `ClientAnswerInput`·`ClientRelayResult`·`ClientRelayCommand<P>`로 정했다. 추가 사용자 기능이나 호환 shim은 없다.


- 2026-11-04: 독립 리뷰 patch 3건을 반영했다. 제어문자가 trim으로 사라지지 않도록 중계 경계에서 원문을 먼저 검사하고, UTC 날짜 표현을 application 순수 검증에서 강제하며, web 날짜 parser 앞에 네 자리 ASCII 연도·고정 모양 검사를 두었다. 다른 명령의 공용 helper·domain 오류 어휘·기존 golden은 유지했다. 앞/뒤 제어문자, 비자정·극값 날짜, 큰 연도 회귀를 추가했고 필드 문구와 정상 날짜·1일 허용 경계를 보존했다. frozen 계약은 편집하지 않았다.

## Review Triage Log

## Design Notes

- **모듈과 stream:**
  - Capability Map이 FR-25를 `client_relay`에 두므로 새 최상위 domain 모듈이다. topic 하위(`topic::scope_objection`)와 달리, 이 모듈이 쓰는 사실은 topic 소유 사실(`TopicMemberRelated` 등)이 아니다.
  - 사안당 stream 하나에 질문과 진술을 함께 두어 snapshot 하나로 읽기·명령을 끝낸다. 질문 존재 판정과 번호 매기기가 같은 stream expected 하나로 원자적이 된다.
  - 사안 stream에 쓰면 기록마다 사안 버전이 올라 모든 표명·확인이 현재가 아니게 된다. 그러면 고객 답 하나로 합의를 무효로 만드는 경로가 생기므로 쓰지 않는다. 맥락을 바꾸는 답은 엔트리 3이 명시 표시로만 다룬다.
  - 대가: 같은 사안의 동시 중계 쓰기는 재시도할 수 있는 `Conflict`다(5.10과 같음).
- **guard 분석(AD-2 부록, 반복 결함 "unrelated writes conflict"):**
  - 판단 입력은 구성원 여부(사안 stream)와 질문·번호(중계 stream)뿐이므로 두 stream만 선언한다.
  - 다른 구성원의 자료·주장·정렬·표명·결정·실행 쓰기와는 충돌하지 않는다.
  - 사안 stream expected는 snapshot 뒤의 구성원 제거·승인을 잡는다("grants between final snapshot and commit"). 사안 전체 guard는 쓰지 않는다.
- **replay 순서:** 사람 판정 → 순수 입력 검증 → guard·snapshot·구성원(`member_snapshot`) → replay → decide(질문 존재·날짜). 답 기록 권한은 구성원이면 누구나라서(D4) 구성원 판정이 곧 권한 판정이다. 질문은 지워지지 않으므로 질문 존재를 replay 뒤에 봐도 결과는 같다.
- **`statement_id`를 지금 싣는 이유:** 엔트리 3의 `ChangeTarget::ClientStatement { id }`와 엔트리 4의 주장 인용이 이 id를 쓴다. 지금 빼면 뒤에 필드를 더하면서 새 golden을 만들고 옛 이벤트를 위한 대체 규칙이 필요하다. 이 id는 DTO·DOM으로 나가지 않는다.
- **뒤 엔트리가 더할 필드:** 맥락 변경 대상(3), 대체 대상(5)은 `#[serde(default)]`와 "기본값이면 canonical에서 생략" 규칙으로 더한다. `MaterialRegistered.attachment` 선례다. 그래서 이 엔트리의 golden 2개는 바뀌지 않는다.
- **S-11 DOM·문구.** e2e가 그대로 쓴다. `{utc}` = `crate::workbench::utc()`, `{date}` = `crate::workbench::utc_date()`(`YYYY-MM-DD UTC`). 화면 언어는 S-09와 같은 영어다.
  - S-02(`routes.rs` 사안 머리, `#impact-review-link` 뒤): `Link#client-relay-link` `Client relay (S-11)`, `class: "ml-4 text-ui text-ink-soft underline"`, → `/topics/{topic_id}/client-relay`.
  - 화면 뼈대:
    - `main` > `Link` `← Topic`
    - `section#client-relay [data-component="client-relay"][data-hydrated][aria-labelledby="client-relay-heading"]`
    - `h1#client-relay-heading` `Client relay`
    - `p#client-relay-scope` `Questions the team keeps for the client and what the client said, recorded by topic members. The client has no account and does not see this screen. Every topic member sees the same records.`
    - 거부되면 `p[role=alert]` `Topic unavailable`
    - 로딩 중이면 `p[role=status]` `Loading client relay…`
    - 실패하면 `p[role=alert]` `Client relay could not be loaded.` + 버튼 `Retry client relay`
    - 읽기가 있으면 `div[data-reflected-cursor]` 안에 버튼 `Reload client relay`, `p` `Topic v{t} · Read at {utc}`, `p#client-relay-boundary` `A client statement is what the client said, in their own words. It is not the team's interpretation and not the client's acceptance. Recording questions and answers does not change the topic, its agreement or its official content.`
  - 질문 절: `section#client-questions[aria-labelledby="client-questions-heading"]`, h2#client-questions-heading `Client questions and answers`.
  - 보관 폼:
    - `details` summary·form `aria-label` `Add a question for the client`
    - `p#client-question-help` `Write the question the team wants to confirm with the client. It is kept here with your handle and is visible to every topic member. Nothing is sent to the client.`
    - textarea `Question for the client`, 버튼 `Save question`(처리 중 `Saving…`)
    - 성공 줄 `p#client-question-result[role=status][tabindex=-1]` `Question {n} saved. No client answer is recorded yet.`(focus 이동). 실패 줄 `p#client-question-error[role=alert]`.
    - 복구: 이유 `Save question again to confirm sends your earlier request unchanged; it cannot save a second question.`, 버튼 `#client-question-recovery` `Save question again to confirm`(처리 중 `Confirming question…`)
  - 목록:
    - 질문이 없으면 `p#client-questions-none` `No client questions in this topic yet.`
    - 질문이 있으면 `ol#client-questions-list`. 각 li는 `id="client-question-{n}" data-question-status="no_answer_recorded|answer_recorded"`.
    - li 안:
      - `p#client-question-{n}-kind[data-record-kind="team_question"]` `Team question (written by the team)`
      - h3 `Question {n}`
      - `p#client-question-{n}-text.whitespace-pre-wrap` `{text}`
      - `p#client-question-{n}-by` `Written by {author} at Topic v{t} · {utc}`
    - 답이 없으면 `p#client-question-{n}-status[data-record-kind="no_answer_recorded"]` `No client answer recorded`
    - 답이 있으면 `ul#client-question-{n}-answers` > `li#client-statement-{s}[data-record-kind="client_answer"]`:
      - `p#client-statement-{s}-kind` `Client answer (client statement, verbatim)`
      - `blockquote#client-statement-{s}-quote.whitespace-pre-wrap` `{quote}`
      - `p#client-statement-{s}-source` `Said by {speaker} · {channel} · said on {date}`
      - `p#client-statement-{s}-recorder` `Recorded by {recorder} at Topic v{t} · {utc}`
    - 채널 표시: `Meeting` / `Phone or video call` / `Email` / `Chat or message` / `Other channel`
  - 답 폼(각 질문 li 끝):
    - `details` summary·form 이름 `Record the client's answer to question {n}`
    - `p#client-question-{n}-answer-help` `Record only what the client said, in their own words. Your handle is shown as the recorder, and the record is visible to every topic member. The client has no account here: who said it is display text.`
    - textarea `Client's words (verbatim)`, input `Who said it (client side)`
    - `Choice` `Channel`: value는 wire snake_case, label은 위 채널 표시. 기본값 `Choose explicitly`이고 선택하지 않으면 `Choose the channel.`
    - input `Said on (UTC date)`: `YYYY-MM-DD`를 `date_micros`로 변환한다. 비었거나 형식이 틀리면 `Enter the date the client said it as YYYY-MM-DD.`
    - 버튼 `Record answer`(처리 중 `Recording…`)
    - 성공 `p#client-answer-{n}-result[role=status][tabindex=-1]` `Client answer recorded for question {n} as statement {s}.`. 실패 `p#client-answer-{n}-error[role=alert]`.
    - 복구: 이유 `Record answer again to confirm sends your earlier request unchanged; it cannot record a second answer.`, 버튼 `#client-answer-{n}-recovery` `Record answer again to confirm`(처리 중 `Confirming answer…`)
    - field error scope는 `client-answer-{n}`
  - 실패 규칙(두 폼 공통, `crate::command::failure`):
    - Conflict: `Not recorded: the topic or the client relay changed. Reload the client relay and try again.`
    - 서버 Display 문구는 그대로
    - `not found`: `Topic unavailable`
    - 전송 실패·그 밖: `Outcome unknown. Reload the client relay before trying again.`(Recovery가 같은 id `-error`로 보인다)
  - 명령 재시도: 같은 입력이면 성공 전까지 같은 command id를 쓴다(`Retry::submit(0, ..)`, 두 요청 모두 version 없음). 성공하면 `oncommitted(cursor)`로 다음 읽기의 minimum을 commit cursor로 맞춘다(`impact.rs`의 `committed`·`read_minimum` 패턴).
- **누가 무엇을 보나(oracle 점검):**
  - 질문·원문·진술자·채널·날짜·handle은 모든 현재 구성원이 보는 팀 기록이다(D2). 폼 도움말이 이 사실을 미리 알린다.
  - 보는 사람마다 다른 필드는 없다. 서버 테스트로 JSON 동일성을 고정한다.
  - 비구성원은 같은 단일 snapshot 경로에서 `not found`를 받는다. `There is no such client question in this topic.`은 구성원 판정 뒤에만 나온다.
  - 제거된 구성원은 `a former member`로 보인다.
- **exhaustive-match·새 이벤트 체크리스트(`DomainEvent::ClientRelay`):**
  - domain canonical arm + golden **새 파일 2개만**
  - `access.rs` `notification_topic`·`notification_decision`(+ `NotificationDecision::ClientRelay`)
  - no-op arm: Code Map 목록 전부. 그 밖에 `cargo check --workspace --all-targets --features ideapot-adapters/pg,ideapot-adapters/turso`가 찾는 곳.
  - `workbench_topic_of`, memory `belongs`(fallback이라 컴파일러가 강제하지 않음)
  - PG/Turso `apply_topic_projection` no-op 목록
  - `event_wire` 이름·payload arm, `ledger_codec` decode arm
  - `legacy_identity` 테스트
  - SSE 매핑
  - wire `ChangeKind`
  - 공용 conformance
  - 원인 어휘·`context_reason`·`impact.rs`·`cause_wire`·`ai_impact`는 이 엔트리에서 **바꾸지 않는다**(원인 없음).
- **프라이버시 리뷰 체크리스트:**
  1. 결과·읽기 DTO·DOM·접근성 이름·SSE에 UUID가 없는가(DOM의 `← Topic` 링크의 topic id는 제외)
  2. 이름이 handle이나 `a former member`인가
  3. 비구성원·없는 사안이 같은 `not found`인가
  4. 사람 판정이 모든 읽기보다 먼저인가
  5. 입력 검증이 guard보다 먼저인가
  6. replay가 구성원 판정 뒤인가
  7. 알림이 내용 없이 현재 구성원에게만 가고 replay 때 다시 판정되는가
  8. 제어문자 규칙이 지켜지는가
  9. `ContextAssembler`의 `_ => continue`·`_ => false` arm이 새 이벤트를 건너뛰는가(코드 변경 없음, 리뷰로 확인)
  10. e2e 누출 검사가 자기가 입력한 것을 찾지 않는가
- **성능(PG advisory lock):**
  - 명령은 `workbench_snapshot` 1회 + 순수 fold + commit이다.
  - S-11 읽기는 snapshot 1회 + 접근 재확인 1회이고, 본문 get은 질문당 1회, 답당 2회다.
  - 중계 이벤트 하나가 깨우는 것은 열린 S-11뿐이고 300 ms로 묶는다. S-02·attention은 깨우지 않는다. 새 `ChangeKind`를 두는 이유다.
- **e2e 주의(이전 리뷰 교훈):**
  - 문구는 컴포넌트와 1:1로 맞춘다. 버튼·textarea·input은 exact 접근 이름으로, `Channel`은 `getByRole('combobox', { name: 'Channel', exact: true })`로 찾는다. `<option>` 문구는 단정하지 않는다.
  - 폼은 닫힌 `<details>`라서 `form(clientRelay(page), "Add a question for the client")`·`form(clientQuestion(page, n), "Record the client's answer to question {n}")`로 연다.
  - 한 화면에서 commit한 뒤에는 다른 화면의 `clientRelayRead`가 그 기록을 보일 때까지 기다리고 나서 그 화면에서 의존 동작을 한다.
  - "없음" 단정은 같은 화면의 양성 대조 뒤에 한다(질문 2의 `No client answer recorded`가 있는데 질문 1에는 없음).
  - 시각 줄은 `/ · .+ UTC$/`이다. `read_at_micros`·`Read at …`는 정규화한다.
  - 날짜는 테스트 안에서 `new Date(Date.now() - 86_400_000).toISOString().slice(0, 10)`로 계산한다.
  - `page.on("response")`는 `json().catch(() => null)`을 쓴다. `Promise.withResolvers`는 쓰지 않는다.
- **이 엔트리에 없는 것:** Never의 마지막 줄과 deferred-work의 기존 항목(AI 맥락 조립·S-04 외부 대상·컨설턴트 역할/고객 연락처). deferred-work에 새 항목은 더하지 않는다.
- **남는 위험:**
  - 같은 사안의 동시 중계 쓰기와 사안 stream 쓰기는 `Conflict`를 만든다. 재시도할 수 있고, 수 ms 창이다.
  - 한 기록자의 전사에 기댄다. 정정은 엔트리 5다.
  - 진술 날짜 허용 오차(+1일)가 있어 시간대 때문에 "내일"로 보이는 날짜를 허용한다.
  - 웹 `Controller`·`Recovery`·`OutcomeLine` 사본이 scope_objection·execution·reconsideration에 이어 네 번째가 된다. 엔트리 10 정리 후보다.
  - S-02에 링크만 있고 요약 줄이 없어 미기록 질문이 S-02에서 보이지 않는다. 엔트리 9가 더한다.

## Verification

**Commands:** (`set -o pipefail`, run-owned 로그, `unset RUST_LOG`, `RUST_BACKTRACE=1`, 컨테이너에서 물려받은 `CARGO_TARGET_DIR=/mnt/build/cargo-magicpot`·`RUSTC_WRAPPER=/mnt/build/bin/sccache`·`SCCACHE_DIR=/mnt/build/sccache-magicpot`를 쓰고, cargo는 한 번에 하나만 실행한다)

- `cargo check --workspace --all-targets --features ideapot-adapters/pg,ideapot-adapters/turso` -- expected: exit 0(match·literal 누락 없음)
- `cargo fmt --all` 뒤 `cargo fmt --check`, `cargo clippy --workspace --all-targets --features ideapot-adapters/pg,ideapot-adapters/turso -- -D warnings` -- expected: exit 0, 새 `#[allow(clippy::...)]` 0건
- `cargo test -p ideapot-domain`, `-p ideapot-wire`, `-p ideapot-application`, `-p ideapot-adapters --test event_wire`, legacy identity(`-p ideapot-adapters --features pg --lib legacy_identity`), `-p ideapot-web --features server`, `-p ideapot-server --features test-kit --test client_relay_access` + SSE 테스트 -- expected: exit 0(기존 golden 무변경, 새 golden 2개 통과)
- PG conformance(`DATABASE_URL=postgres://postgres:postgres@127.0.0.1:55434/postgres cargo test -p ideapot-adapters --features pg --test pg_persistence_conformance -- --ignored`)·Turso conformance(`cargo test -p ideapot-adapters --features turso --test turso_persistence_conformance`) -- expected: exit 0(`client_relay` 세 backend 같은 transcript)
- `cargo clippy -p ideapot-web --features web --target wasm32-unknown-unknown -- -D warnings` -- expected: exit 0
- targeted PG compose e2e(`client-relay` + `topic-workbench`·`ai-stale`·`private-revision`·`invariant-impact`·`consensus`·`live-updates`·`impact-review`, 각각 별도 invocation) -- expected: 통과. 전체 PG·Turso compose suite(orchestrator) -- expected: 41 spec·`existing` 40·stack당 104 test 통과. README의 "40 spec files and 102 tests"를 "41 spec files and 104 tests"로, "runs the 39 baseline specifications"를 "40"으로 바꾼다.
- 새 `e2e/client-relay.spec.ts`. 계정: `tracer_owner` = 사안 소유자·관련, `tracer_consultant` = 구성원·비관련 = 질문 작성자. 세 `TRACER_*_PASSWORD`와 `IDEAPOT_CLI`가 필요하다. 시나리오마다 자기 사안을 쓰고 `test.setTimeout(180_000)`이다.
  1. **보관·기록·구분 표시·live·사안 무변화:**
     1. `seedTopicAccounts`(소유자 관련, 컨설턴트 구성원) → 두 사람 로그인
     2. 소유자 `/topic/{T}` `ready` → 기준값 `version = [data-reflected-cursor] > p` 첫 줄, `decision = settledTopicText(owner, decisionPanel(owner))`(`Read at …` 정규화)
     3. 컨설턴트 S-02의 `getByRole("link", { name: "Client relay (S-11)", exact: true })`: id `client-relay-link`, href `/topics/{T}/client-relay` → `openClientRelay(consultant, T, click)` → 읽기 `questions: []`, `#client-questions-none` 문구, 사안 버전 a. 소유자 `openClientRelay(owner, T)`.
     4. 소유자 `probe(owner)`, 컨설턴트 `probe(consultant)`
     5. 컨설턴트 `poseClientQuestion(Q1)`: 요청 `payload.request` 키 정확히 `command_id, question, topic_id`, `question == Q1`. 응답 키 정확히 `cursor, question, statement`, `{question: 1, statement: null}`. 결과 줄 문구·`role=status`·focus.
     6. 소유자 화면 live(`live` timeout): `li#client-question-1[data-question-status="no_answer_recorded"]`, `#client-question-1-kind` `Team question (written by the team)`, `#client-question-1-by` `/^Written by tracer_consultant at Topic v{a} · .+ UTC$/`, `#client-question-1-status` `No client answer recorded`
     7. 컨설턴트 `poseClientQuestion(Q2)` → `question: 2`. 두 화면 li id 순서 `["client-question-2", "client-question-1"]`.
     8. 소유자 `clientRelayRead`로 질문 2를 본 뒤 `recordClientAnswer(owner, 1, { quote, speaker: "Ms. Han, client PM {u}", channel: "email", date })`: 요청 키 정확히 `channel, command_id, question, quote, source_time_micros, speaker, topic_id`, `channel == "email"`, `source_time_micros == Date.parse(date + "T00:00:00Z") * 1000`. 응답 `{question: 1, statement: 1}`. 결과 줄 `Client answer recorded for question 1 as statement 1.`
     9. 두 화면:
        - 질문 1 `data-question-status="answer_recorded"`, `ul#client-question-1-answers > li` 정확히 1개, id `client-statement-1`, `data-record-kind="client_answer"`
        - `#client-statement-1-kind` `Client answer (client statement, verbatim)`, `#client-statement-1-quote` = quote
        - `#client-statement-1-source` `Said by Ms. Han, client PM {u} · Email · said on {date} UTC`
        - `#client-statement-1-recorder` `/^Recorded by tracer_owner at Topic v{a} · .+ UTC$/`
        - 질문 2의 status 줄이 여전히 있고(양성 대조), 그 뒤에 질문 1의 `#client-question-1-status` 0개
     10. 두 사람의 마지막 읽기가 `read_at_micros` 정규화 뒤 같다. `JSON.stringify(read).split(unique).join("")`가 `uuid`와 맞지 않는다. 키 집합 정확히: 최상위 `questions, read_at_micros, schema_version, topic_version`, 질문 `answers, author, posed_at_micros, question, status, text, topic_version`, 답 `channel, quote, recorded_at_micros, recorder, source_time_micros, speaker, statement, topic_version`.
     11. SSE: 두 probe에 `kind == "client_relay" && topic_id == T`가 3개 이상(양성)이고 키는 `notificationKeys`. topic T의 알림 kind 집합 정확히 `["client_relay"]`(이 사이 `topic`·`agreement` 없음). 소유자 probe의 JSON에 Q1이 없고, 컨설턴트 probe의 JSON에 quote가 없다.
     12. 두 S-11의 `Topic v{a} ·`가 그대로다. 소유자가 `/topic/{T}`를 다시 열고 `ready`하면 버전 줄과 정규화한 결정 패널 텍스트가 기준값과 같다.
  2. **거부 쓰기 0·응답 유실 복구·replay 권한·비구성원:**
     1. 바깥 사안(소유자만, 컨설턴트 비구성원)을 먼저 seed하고, 다음에 사안 T를 seed → 로그인 → 두 사람 `openClientRelay`
     2. 컨설턴트가 질문 1을 보관한다(요청을 잡아 둔다).
     3. 빈 질문 `"   "`으로 `Save question` → 필드 오류 `Enter the question for the client.`. `pose_client_question` 요청 수 0(`page.on("request")` 카운터).
     4. 잡아 둔 요청으로 `replay`. 모두 `ok == false`이고 문구를 포함한다.
        - 질문 `"Line\u0007bell"` → `Remove control characters from the question.`
        - `record_client_answer` 본문으로: 원문 `"   "` → `Enter the client's words.`
        - 진술자 `"Ms.\nHan"` → `Remove control characters and line breaks from who said it.`
        - question 9 → `There is no such client question in this topic.`
        - 오늘 + 3일 → `The date the client said it cannot be later than today.`
        - 그 뒤 `reloadClientRelay` 읽기는 질문 1개·답 0개다.
     5. 응답 유실:
        1. 소유자 `route("**/*record_client_answer*")`에서 `route.fetch()`한 뒤 `abort("failed")`(1회) → 답 폼 작성·`Record answer`
        2. `#client-answer-1-error` `Outcome unknown. Reload the client relay before trying again.`·`role=alert`
        3. 잡은 본문 `request`가 `{command_id: commandId, topic_id: T, question: 1, quote, speaker, channel: "meeting", source_time_micros}`와 같고, 잡은 결과가 `{question: 1, statement: 1}`
        4. 두 화면에 live로 `li#client-statement-1`
        5. 소유자 `reloadClientRelay` → 답 1개. 복구 버튼 `Record answer again to confirm`(id `client-answer-1-recovery`, 이유 문구)이 있고, 오류 줄은 그대로다.
        6. 클릭 → 응답 ok, `postData() === lost.body`, `{question: 1, statement: 1}`. 결과 줄 문구·focus. 복구·오류 0개.
        7. 다시 읽기 → `ul#client-question-1-answers > li` 1개
     6. 원래 답 요청 `replay` → 같은 receipt, 답 1개 그대로
     7. 비구성원: 컨설턴트가 질문 요청을 `topic_id`만 바깥 사안/무작위로 바꿔 `replay`하면 두 응답이 같고, `not found`를 포함하고, 바깥 id를 포함하지 않는다. `unavailable(consultant, outside)` == `unavailable(consultant, randomUUID())`(`/topics/{x}/client-relay`, `Topic unavailable` alert, `section#client-questions` 0개, 응답 status+본문 동일). `noLeaks(consultant, [바깥 제목, 바깥 관련 이유])`.
     8. replay 권한: CLI `admin topic-member remove --topic T --actor-id {ownerId} --member-handle tracer_consultant` → 컨설턴트 S-11이 `Topic unavailable`(`cliLive`). 잡아 둔 질문 1 요청(원래 command id)을 `replay`하면 `not found`이고, 소유자 다시 읽기에서 질문 1개 그대로다.
- 영향받는 기존 spec -- expected: 무변경 통과. 사안 머리에 링크가 하나 더해져도 기존 locator·`article` 순서·`innerText` 비교(같은 페이지의 전후 비교)는 그대로다. 구현자는 `innerText`·`settledTopicText` 캡처를 grep해 고정 문자열 기준선이 없는지 확인한다.
- 라이선스 deny와 NOTICE diff -- expected: exit 0(새 의존성 없음)
- `git diff --stat <baseline> -- crates/domain/tests/golden/` -- expected: 새 파일 2개만, 수정 없음

**Manual checks (if no CLI):**

- 답 기록 batch를 테스트 출력으로 열어 expected가 정확히 [사안 stream `facts.version`, 중계 stream `state.version`]인지, `topic_guard`가 `None`인지, 이벤트 1개가 중계 stream에 있는지, 본문 쓰기 2개가 trim된 값인지 확인한다.
- 중계 기록이 있는 사안의 S-02·S-07·S-08·공식 뷰 JSON이 기록 전과 같은지 확인한다(`read_at_micros` 제외).

## Plan Checkpoint — 설계 요약과 사용자 결정 기본값

**설계 요약:**

- 새 `client_relay` domain 모듈이 사안당 중계 stream 하나(workbench 귀속)에 `ClientRelay` 이벤트 두 가지를 쌓는다. `ClientQuestionPosed`(팀 질문)와 `ClientStatementRecorded`(고객 답: 원문·진술자 표시·채널·말한 날짜·기록자)다.
- 현재 구성원 누구나 S-11에서 기록한다. 명령은 5.11 `topic_command` prelude를 따르고, 사안 stream과 중계 stream만 선언하며, 이벤트는 중계 stream에 하나만 쓴다. 그래서 사안 버전·정렬·합의·공식 내용이 바뀌지 않는다.
- S-11은 모든 현재 구성원에게 같은 내용을 보인다. '팀 질문'·'고객 답(원문)'·'고객 답 미기록'은 서로 다른 고정 표지를 단다. 비구성원은 없는 사안과 같은 `not found`를 받는다.
- 내용 없는 `client_relay` 알림이 열린 S-11만 깨운다.
- 원인·재논의·의견·해석·전달·무응답·정정·수용·요약·attention은 엔트리 2–9가 이 stream과 `statement_id` 위에 더한다.

**사용자 결정 기본값** (D1–D8 밖의 설계 선택이다. 기본값을 먼저 적고, 승인이 없으면 기본값으로 진행한다):

1. 모듈 위치 — 기본값: 최상위 `ideapot_domain::client_relay`(Capability Map). 대안: `topic::client_relay` 하위 모듈.
2. stream 배치 — 기본값: 사안당 stream 하나에 질문과 진술을 함께 두고, 번호는 질문·진술 각각 1부터 매긴다. 대안: 질문 stream과 진술 stream을 나눈다(번호 원자성 판정 때문에 두 stream 모두 선언 필요).
3. 동시성 선언 — 기본값: 사안 stream expected(구성원 사실) + 중계 stream expected만 두고 사안 전체 guard는 없다. 같은 사안의 동시 중계 쓰기는 재시도할 수 있는 `Conflict`다. 대안: 사안 stream을 선언하지 않음(snapshot 뒤 제거된 구성원의 쓰기를 못 막음).
4. `statement_id` — 기본값: 지금 이벤트에 싣되 DTO에는 넣지 않는다(엔트리 3·4용). 대안: 엔트리 3에서 더함(옛 이벤트 대체 규칙·추가 golden 필요).
5. 한 질문의 답 수 — 기본값: 여러 답을 허용한다. 진술 번호 순으로 모두 보이고, 하나라도 있으면 `answer_recorded`다. 대체·정정은 엔트리 5다. 대안: 엔트리 5 전까지 질문당 답 1개.
6. 답 기록자 — 기본값: 질문 작성자뿐 아니라 현재 구성원 누구나 어느 질문에든 답을 기록한다(D4의 연장). 대안: 질문 작성자만.
7. 채널 — 기본값: 고정 5종 `Meeting`·`Phone or video call`·`Email`·`Chat or message`·`Other channel`이고 자유 텍스트는 없다. 대안: 자유 텍스트 또는 `Other` 세부 입력.
8. 말한 시점 — 기본값: 필수 UTC 날짜(`YYYY-MM-DD` → 자정 micros)이고 시각은 없다. 서버는 기록 시각 + 1일보다 늦은 날짜를 거부한다. 대안: 날짜+시각 / `Unknown` 허용 / 허용 오차 0.
9. 고객 쪽 진술자 — 기본값: 필수 한 줄 표시 텍스트 1–120자를 `ContentRef` 본문으로 둔다(지울 수 있음, 계정 아님). 대안: 선택 입력 / 이벤트에 직접 문자열.
10. 길이 한도 — 기본값: 질문 1–1000(블록), 원문 1–4000(블록), 진술자 1–120(한 줄). trim하고 NFKC는 없다. 대안: 원문을 오프라인 기록 인용 한도(20000)에 맞춤.
11. 질문 명령 이름·digest·command_type — 기본값: `PoseClientQuestion`·`RecordClientAnswer`, digest 접두 `client-question-v1`·`client-answer-v1`. 대안: 없음(이름만 바꿀 수 있음).
12. 답 요청의 버전 — 기본값: 버전 필드가 없다. 낡은 화면이어도 질문 번호만으로 기록되고, 경합만 `Conflict`다. 대안: 중계 stream 버전을 요청에 실어 낡은 화면을 거부.
13. 화면 순서 — 기본값: 질문은 최신순(S-09 관례), 한 질문의 답은 기록순. 대안: 질문 번호순.
14. S-02 진입 — 기본값: 사안 머리 `#impact-review-link` 뒤 `Link#client-relay-link` `Client relay (S-11)`만 둔다(요약 줄은 엔트리 9). 대안: S-02 본문 절에 링크.
15. live 종류 — 기본값: 새 `ChangeKind::ClientRelay`를 두고 S-11만 `Topic`+`ClientRelay`에 반응한다. S-02·attention은 반응하지 않는다. 대안: `Topic` 재사용(S-02 재읽기 증가).
16. 보는 사람별 필드 — 기본값: 없다. 모든 구성원이 폼을 보고 같은 JSON을 받는다. 대안: `viewer_may_record` 플래그(지금은 항상 참이라 불필요).
17. 화면 문구 — 기본값: Design Notes의 영어 문구 전부. 특히 표지 `Team question (written by the team)`·`Client answer (client statement, verbatim)`·`No client answer recorded`와 경계 문장 `p#client-relay-boundary`. 대안: 사용자가 고친 문구(실제 고객 자료 반영 전 재확인 — envelope Decision).
18. 웹 명령 부품 — 기본값: `crate::command`를 재사용하고 `Controller`·`Recovery`·`OutcomeLine`은 모듈 안 사본(기존 3개 모듈과 같음)으로 두며, 통합은 엔트리 10 후보다. 대안: 이 엔트리에서 `crate::command`로 올림(기존 3개 모듈 수정).
19. e2e 범위 — 기본값: 2개 시나리오, 2개 계정(소유자·관련, 컨설턴트·비관련 기록자) + 바깥 사안. stack당 +1 spec·+2 test. 대안: 관련 구성원 관찰자를 더한 3인 시나리오.

## Auto Run Result

- 결과: built. 2026-11-04.
- 게이트(전부 통과): fmt, clippy(+s3/extract), workspace_test 1754 passed, local_blob, s3_blob, extraction, pg_ignored, conformance(memory/PG/Turso), xtask_verify, wasm_build, wasm_clippy, license, e2e_pg 104 passed, e2e_turso 104 passed.
- 리뷰: gpt-6.1-sol 리뷰어 1회, medium 2건(raw 입력 제어문자 사전 검사, 서버의 UTC 자정 날짜 검증)과 low 1건(웹 날짜 파서 오버플로)을 패치했다.
- 새 이벤트 2종과 새 golden 2개(기존 golden 변경 없음), 마이그레이션·의존성 없음.
- 남은 위험: 기존 공유 텍스트 헬퍼(`one_line`/`text_block`, web `command::check`)와 5.x 명령들은 여전히 제어문자 검사 전에 trim한다. client_relay만 원문을 먼저 검사한다(deferred-work 참조).
