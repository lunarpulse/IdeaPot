---
title: '고객 검토 응답과 고객 수용 기록'
type: 'feature'
ticket: '8'
created: '2026-11-04'
status: 'built'
baseline_revision: '5bfd552b1cbf1215f62a6dfd984404b47a5d1942'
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
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-client-relay/story-client-relay-tracer-plan.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-client-relay/story-ports-consolidation-plan.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-client-relay/story-context-changing-statement-plan.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-client-relay/story-opinion-and-team-interpretation-plan.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-client-relay/story-statement-correction-plan.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-client-relay/story-relay-record-and-no-response-plan.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-client-relay/story-result-review-relay-plan.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-officialization-and-impact/story-reconsideration-plan.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-officialization-and-impact/story-impact-review-plan.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-officialization-and-impact/story-scope-objection-plan.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/architecture-ideapot-shared-context/architecture-ideapot-shared-context.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md'
warnings: ['oversized']
deferred: []
---

<intent-contract>

## Intent

**Problem:** 엔트리 7 뒤에는 공식 버전을 고객에게 중계한 사실까지만 남는다. 고객이 그 버전을 수용했는지, 조건을 달았는지, 거절했는지, 변경을 요청했는지는 기록할 곳이 없다. 그래서 모든 중계가 `No client response recorded`로 남고, S-02 공식 뷰에서 "공식 v1"과 "고객이 v1을 수용함"을 구분해 보일 수 없다. 재공식화 뒤 "고객은 과거 버전을 수용했고 현재 버전은 검토하지 않았다"는 사실도 보일 수 없다. 이는 D3(A, 사용자 승인 2026-11-04)·CAP-25·AD-6(고객 수용은 팀 합의와 독립)·OQ-8과 에픽 Done-when의 "팀 합의·공식화·무응답은 수용이 아니다"를 만족하지 못한다.

**Approach:** 엔트리 1 중계 stream에 nested 이벤트 `ClientReviewRecorded`를 더한다. 이 이벤트는 엔트리 7의 결과 중계 번호(`result_relay`) 하나와 그 중계의 공식 버전에 매이고, 고객이 명시적으로 말한 검토 응답을 담는다. 응답 결과는 수용·조건부 수용(조건)·미수용·변경 요청이다. 원문 인용·고객 쪽 진술자·채널·말한 날짜·기록자를 함께 남기고, 사안 구성원 모두가 보는 등록 자료의 현재 버전 하나를 근거로 고를 수 있다(선택). 한 중계에 응답을 여러 번 기록할 수 있다. 다만 새 응답은 그 중계의 현재 응답을 명시적으로 대체해야 하고, 대체 종류는 "고객의 이후 응답"이나 "기록자 본인의 전사 정정(이유 포함)"이다. 이전 응답은 지우지 않고 이력으로 보인다. 수용은 그 공식 버전에만 매인다. 순수 판정 `ClientRelayState::client_review_for`와 엔트리 7 `result_relay_currency`가 S-11·S-02 고객 검토 줄을 만든다. 재공식화 뒤에는 `Client accepted past official version 1 … — the current official version 2 has not been reviewed by the client.`로 보인다. 응답 기록은 사안·결정·공식·재논의 상태를 바꾸지 않는다. 예외가 하나 있다. 미수용·변경 요청 응답에 기록자가 엔트리 3의 표시 입력으로 바뀌는 주장·불변 조건·결정을 직접 고르면, 같은 batch에서 새 원인 `ClientReviewRecorded`로 맥락이 전진하고 `reconsideration::react`가 실행된다.

## Boundaries & Constraints

**Always:**

- 이름 표기:
  - `[E1]`: 엔트리 1이 구현하고 커밋한(`2173926`) 이름이다. 최종 이름이다. 근거 파일은 `crates/domain/src/client_relay.rs`, `crates/application/src/services/client_relay.rs`, `crates/wire/src/client_relay.rs`, `crates/web/src/client_relay.rs`, `e2e/support.ts`의 "Client relay (6.1…)" 절이다.
  - `[E2]`–`[E7]`: 엔트리 2–7 승인 계획(`story-ports-consolidation-plan.md`, `story-context-changing-statement-plan.md`, `story-opinion-and-team-interpretation-plan.md`, `story-statement-correction-plan.md`, `story-relay-record-and-no-response-plan.md`, `story-result-review-relay-plan.md`)에만 있는 이름이다. 미구현이고 **plan-only**다. 이 계획은 그 이름을 계약으로 쓴다.
  - `[P8]`: 이 계획이 새로 만드는 이름이다. **plan-only**다.
  - 표시가 없는 이름은 HEAD(`12bec4f`, 코드는 `2173926`과 같음)에 있다.
  - 구현 시점에 `[E2]`–`[E7]`의 실제 이름이 다르면 실제 이름을 따르고 Plan Change Log에 적는다.
- 승인된 결정은 그대로 구현한다.
  - D3(A, 사용자 승인 2026-11-04): 응답은 구성원이 고객의 **명시적** 검토 응답을 원문 인용·채널·말한 날짜와 함께 중계된 공식 버전 하나에 기록할 때만 생긴다. 근거 자료 인용은 선택이다. 서명이나 두 사람 확인은 요구하지 않는다. 수용은 그 공식 버전에만 매인다. 무응답·경과 시간·팀 합의·공식화는 어떤 화면·DTO에서도 수용이 아니다. 자동 전환은 없다.
  - D5(A): 맥락 변경은 기록자가 대상을 직접 고를 때만 생긴다. AI 추론과 자동 전진은 없다.
  - D6(A)의 원칙: 삭제·덮어쓰기는 없다. "기록자가 틀렸다"(기록자 본인 정정, 이유 필수)와 "고객이 뒤에 다르게 말했다"(이후 응답)를 구분한다.
  - D2: 모든 현재 구성원이 같은 내용을 본다. 비구성원·없는 사안·파싱할 수 없는 id는 같은 `not found`다. SSE는 기존 `client_relay`(내용 없음, 현재 구성원)다. AI 맥락 조립에 넣지 않는다.
  - D4: 관련 여부와 상관없이 현재 구성원 누구나 응답을 기록한다. 기록자 handle이 보인다.
  - D7·AD-6: 응답은 중계된 공식 버전의 문구·조건·불확실성에 대한 고객의 말이다. 팀 합의·공식 상태와는 다른 기록이다.
- 저장(AD-2·AD-3·AD-7). migration·projection 열·port 메서드·새 `DomainEvent` 변형은 만들지 않는다.
  - `ClientRelayEvent`[E1]에 arm `ClientReviewRecorded(ClientReviewRecorded)`[P8]를 `[E7]` `ResultReviewRelayed` arm 뒤에 더한다. `DomainEvent::ClientRelay`[E1] 안의 nested arm이고, ledger `event_type`은 `"ClientRelay"` 그대로다.
  - `ClientReviewRecorded { review: u64, review_id: Uuid, topic_id: Uuid, topic_version: u64, result_relay: u64, official_version: u64, outcome: ClientReviewOutcome, quote: ContentRef, speaker: ContentRef, channel: ClientChannel, source_time_micros: i64, evidence: Option<MaterialCitation>, replaces: Option<ClientReviewReplaces>, changes: Option<Vec<ClientContextTarget>>, recorder: Uuid }`[P8]
    - canonical 키(이름순): `changes, channel, event_type, evidence, official_version, outcome, quote, recorder, replaces, result_relay, review, review_id, source_time_micros, speaker, topic_id, topic_version`. `event_type`은 `"ClientReviewRecorded"`다.
    - 새 이벤트이므로 Option 필드는 canonical·serde 모두 언제나 쓴다(`null`). `skip_serializing_if`는 쓰지 않는다.
  - `pub enum ClientReviewOutcome { Accepted, ConditionallyAccepted { conditions: ContentRef }, NotAccepted, ChangeRequested }`[P8]
    - canonical map 키: `Accepted`·`NotAccepted`·`ChangeRequested`는 `kind`, `ConditionallyAccepted`는 `conditions, kind`다.
    - serde는 기본 externally tagged(`"Accepted"`, `{"ConditionallyAccepted":{"conditions":{..}}}`)다.
    - 메서드 `is_acceptance()`(앞 두 종류), `allows_context_marks()`(뒤 두 종류)를 둔다.
  - `pub enum ClientReviewReplaces { LaterResponse { review: u64 }, Correction { review: u64, reason: ContentRef } }`[P8]
    - canonical map 키: `LaterResponse`는 `kind, review`, `Correction`은 `kind, reason, review`다.
  - `MaterialCitation`은 `ideapot_domain::claim::MaterialCitation`을 재사용하고, `ClientContextTarget`은 `[E3]`의 것을 재사용한다.
  - 필드의 의미:
    - `review`: 사안 중계 stream 안에서 1부터 stream 순서대로 매기는 응답 번호다. 다른 모든 중계 번호와 따로 센다. 유일하고 바뀌지 않는다.
    - `review_id`: 엔티티 id다. 원인 target으로만 쓰고 화면에 보이지 않는다.
    - `topic_version`: 그 commit이 판단한 snapshot의 사안 버전이다.
    - `result_relay`·`official_version`: 응답이 매인 결과 중계와 그 중계의 `official_version` 사본이다. `evolve`가 같은지 확인한다.
    - `source_time_micros`: 고객이 말한 날의 UTC 자정이다(AD-7, 엔트리 1과 같은 이름).
    - `replaces`: 같은 중계의 이전 현재 응답을 대체할 때만 있다. `changes`: `[E3]` 표시 정규화 목록이고, 표시가 없으면 `None`이다.
  - 귀속은 `workbench_topic_of(ClientRelay(e)) = Some(e.topic_id())`다. `ClientRelayEvent::topic_id()`에 arm을 더한다.
- 원인 어휘(`crates/domain/src/cause.rs`). 기존 변형의 바이트는 그대로다.
  - `ChangeCauseKind::ClientReviewRecorded`[P8](tag `"ClientReviewRecorded"`)를 `[E3]` `ClientStatementRecorded` 뒤에 둔다.
  - `ChangeTarget::ClientReview { id: Uuid /*review_id*/ }`[P8](map `id`, `kind: "ClientReview"`)를 `[E3]` `ClientStatement` 뒤에 둔다.
  - `valid_context_change` arm: `ChangeTarget::ClientReview { .. } if kind == ClientReviewRecorded => id.is_none() && version.is_none()`. 다른 조합은 기존 `_ => false`다.
- domain 규칙(순수, `crates/domain/src/client_relay.rs`[E1]):
  - 상태:
    - `ClientRelayState`[E1]에 `reviews: Vec<ReviewRecord>`[P8](번호 순)를 더한다.
    - `ReviewRecord { event_id: Uuid, recorded: ClientReviewRecorded }`[P8]
    - 조회 메서드[P8]:
      - `review(n)`
      - `reviews_of(result_relay)`: 번호 순
      - `current_review_of(result_relay)`: 그 중계의 마지막 응답. 대체 사슬이 강제되므로 마지막이 곧 현재다.
      - `replacement_of(review) -> Option<&ReviewRecord>`: 그 응답을 대체한 응답
      - `version_review(official_version)`: 그 공식 버전에 매인 **현재** 응답들 가운데 `(source_time_micros, review)`가 가장 큰 것
      - `client_review_for(current_official_version)`: `version_review(M)`이 있으면 그것이다. 없으면 현재 응답이 있는 가장 높은 공식 버전 V<M의 `version_review(V)`이고, 그것도 없으면 `None`이다.
    - 이 판정들은 중계 기록만 읽는다. 시계·경과 시간·결정·표명·공식 상태를 입력으로 받지 않는다. 응답 기록이 없으면 언제나 `None`이다(무응답 ≠ 수용).
  - 판단 사실 `ReviewEvidenceFacts { citable: Vec<(Uuid /*material_id*/, u64 /*current version*/)> }`[P8]
    - application이 s1 snapshot의 `Fold::from_snapshot` 하나로 만든다.
    - 포함 조건: 이 사안의 자료이고, `registration.audience == MaterialAudience::TopicMembers`이며, `!excluded()`(철회·접근 상실·미확인 추출·설명/누락 오프라인 기록 제외)다.
    - 그래서 모든 현재 구성원에게 같은 집합이다. 보는 사람 플래그가 없다.
  - `evolve`[E1] arm. 아래는 모두 `OutOfOrder`다:
    - 번호가 연속하지 않음
    - `result_relay`가 상태에 없음, `official_version` ≠ 그 중계의 `official_version`
    - `replaces`가 `None`인데 그 중계에 현재 응답이 있음, 또는 `replaces.review` ≠ 그 중계의 현재 응답
    - `Correction`인데 `recorder` ≠ 대체되는 응답의 `recorder`
    - `changes == Some(빈 목록)`, 또는 `changes`가 `Some`인데 `outcome.is_acceptance()`
    - 엔트리 1의 다른 사안·버전 overflow 규칙은 그대로다.
  - `pub fn decide_record_review(facts: &TopicAccessFacts, state: &ClientRelayState, context: &ClientContextFacts[E3], evidence: &ReviewEvidenceFacts, command: RecordClientReview) -> Result<ClientReviewRecorded, ClientRelayError>`[P8]
    - `RecordClientReview { topic_id, review_id, recorder, result_relay, outcome, quote, speaker, channel, source_time_micros, evidence: Option<MaterialCitation>, replaces: Option<ClientReviewReplaces>, changes: Vec<ClientContextMark>[E3], recorded_at_micros }`
    - 판정 순서:
      1. `NotMember`
      2. `result_relay`가 없으면 `NoSuchResultRelay`
      3. 대체 검사:
         - `replaces`가 있는데 그 번호가 이 중계의 응답이 아니면 `NoSuchReview`
         - `replaces`가 그 중계의 현재 응답이 아니면 `Conflict`(낡은 화면)
         - `replaces`가 없는데 그 중계에 현재 응답이 있으면 `Conflict`(낡은 화면)
      4. `Correction`이고 `recorder` ≠ 대체되는 응답의 `recorder`면 `NotTheReviewRecorder`
      5. `source_time_micros > recorded_at_micros.saturating_add(SOURCE_TIME_LEEWAY_MICROS)`이면 `SaidAfterRecording`[E1]
      6. `source_time_micros <` 그 중계의 `relayed_on_micros`이면 `ReviewSaidBeforeRelay`
      7. `changes`가 비어 있지 않은데 `outcome.is_acceptance()`이면 `ContextMarksNotAllowed`
      8. `[E3]` 표시 단계: `TooManyContextTargets` → `DuplicateContextTarget` → `NoSuchContextTarget` → 낡은 버전 `Conflict`. `[E3]`/`[E4]`의 공통 비공개 단계를 그대로 쓴다.
      9. `evidence`가 `citable`에 없는 id면 `NoSuchEvidence`, version ≠ 현재 version이면 `Conflict`
      10. 어떤 ref(원문·진술자·조건·정정 이유)의 version이 0이면 `InvalidContentReference`
      11. 번호 = `reviews.len() + 1`(`checked_add`, 넘치면 `Conflict`). `official_version`은 중계에서, `topic_version`은 `facts.version`에서 채운다.
    - 재공식화 뒤에도 과거 공식 버전의 중계에 응답을 기록할 수 있다. 판정에 현재 공식 상태가 들어가지 않는다.
  - `pub fn review_context_cause(event_id: Uuid, recorded: &ClientReviewRecorded) -> Option<ChangeCause>`[P8]
    - `changes`가 `Some`일 때만 `{kind: ClientReviewRecorded, target: ClientReview{review_id}, event_id}`를 만든다.
    - 명령·원인 읽기·엔트리 9가 같이 쓴다.
  - `ClientRelayError`[E1]에 더하는 변형과 Display[P8]:
    - `NoSuchResultRelay`: `There is no such result relay in this topic.`
    - `NoSuchReview`: `There is no such client response to this relay.`
    - `NotTheReviewRecorder`: `Only the member who recorded a client response can correct it. If the client said something new, record it as the client's later response.`
    - `ReviewSaidBeforeRelay`: `The date the client responded cannot be earlier than the day the result was relayed.`
    - `ContextMarksNotAllowed`: `Mark what the client's response changes only when the client did not accept or requested changes.`
    - `NoSuchEvidence`: `Choose evidence from this topic's materials that every topic member can see.`
- 명령(`crates/application/src/services/client_relay.rs`[E1], 자유 함수, 새 `#[allow(clippy::...)]` 금지):
  - 타입[P8]:
    - `RecordClientReviewRequest { topic_id, command_id, result_relay: u64, outcome: ClientReviewOutcomeKind /*Accepted|ConditionallyAccepted|NotAccepted|ChangeRequested*/, conditions: Option<String>, quote: String, speaker: String, channel: ClientChannel, source_time_micros: i64, evidence: Option<MaterialCitation>, replaces: Option<ClientReviewReplacesRequest /*LaterResponse{review}|Correction{review, reason: String}*/>, changes: Vec<ClientContextMark> }`
    - `ClientReviewReceipt { review: u64, result_relay: u64, official_version: u64, context_topic_version: Option<u64>, cursor: String }`. 저장 receipt는 `{review, result_relay, official_version, context_topic_version}`다.
  - 함수[P8]: `pub async fn record_client_review(ports: &TopicCommandPorts[E2], principal, request)`. `super::observe::command("client_relay", "RecordClientReview", ..)`로 감싼다.
  - 순서(엔트리 1 `record_inner` prelude):
    1. `topic_command::person(principal, NOT_HUMAN[E1])`. 어떤 읽기·guard보다 먼저다.
    2. 순수 입력 검증. port 호출(guard·snapshot·replay·commit·id·clock)은 0이다. 실패하면 `Invalid(문구)`다.
       - **raw 제어 문자 사전 검사**: 엔트리 1 모듈의 `block`(원문·조건·정정 이유, 줄바꿈만 허용)과 `line`(진술자)을 쓴다. 공용 trim-first helper(`text_block`·`one_line`·`required`)를 바로 쓰지 않는다.
       - 원문·진술자는 엔트리 1 문구 그대로다.
       - 조건: `ConditionallyAccepted`면 필수다. `block(conditions, 2000, [Enter the conditions the client stated. / Remove control characters from the conditions. / Keep the conditions to 2000 characters or fewer.])`. 그 밖의 결과에 `conditions`가 `Some`이면 `Conditions apply only to an acceptance with conditions.`
       - 정정 이유: `block(reason, 1000, [Enter why the record is corrected. / Remove control characters from the reason. / Keep the reason to 1000 characters or fewer.])`
       - 날짜가 자정이 아니면 `Enter the date the client responded as YYYY-MM-DD.`
       - `result_relay == 0` → `NoSuchResultRelay` 문구, `replaces.review == 0` → `NoSuchReview` 문구, `evidence.version == 0` → `NoSuchEvidence` 문구
       - 표시가 있는데 수용 결과이면 `ContextMarksNotAllowed` 문구. `[E3]` 표시 개수·중복·version 0 검사.
    3. `topic_command_key`, digest
    4. `member_snapshot`. 비구성원·없는 사안은 `NotFound`다.
    5. 같은 s1에서 `fold_client_relay`[E1], `Fold::from_snapshot` 하나로 `[E3]` `ClientContextFacts`와 `ReviewEvidenceFacts`를 만든다.
    6. **여기서** `lookup_idempotent`. 구성원 판정(= 기록 권한, D4) 뒤다. 정정 권한(기록자 본인)은 decide에서 판정한다. key가 principal을 포함하고 응답의 기록자는 바뀌지 않으므로, 저장 receipt의 replay는 그 사람이 이미 정정 권한으로 commit한 요청뿐이다. 구성원에서 제거된 사람의 재시도는 `NotFound`다.
    7. `now = clock.now_micros()` 1회. header `recorded_at`과 `recorded_at_micros`에 같이 쓴다.
    8. id 발급 순서: `review_id` → 원문 ref → 진술자 ref → 조건 ref(있으면) → 정정 이유 ref(있으면) → event id
    9. `decide_record_review`
    10. 표시가 있으면 `[E3]` 반응과 같은 모양으로 만든다: `topic::decide_advance_context(원인 = review_context_cause(..))`, 그리고 `reconsideration::react(.., topic_version: facts.version + 1 /*checked_add*/, causes: vec![그 원인])`의 **모든** expected·이벤트. `[E3]`의 반응 조립 코드를 공용 비공개 함수로 뽑아 쓴다. 사본을 만들지 않는다.
    11. commit
  - batch(AD-2, `topic_guard: None`). 판단 입력은 모두 선언 stream 안에 있으므로 두 번째 snapshot은 없다.
    - expected:
      - 언제나: 사안 stream `facts.version`, 중계 stream `state.version`
      - 근거 자료가 있으면: 그 자료 stream `fold.versions[material_id]`
      - 표시가 있으면: `[E3]`와 같다. 고른 주장 stream, (결정이면) decision stream, `react`의 expected 전부(공식 stream은 언제나, 열림이면 실행 stream)
      - 공식 stream은 표시가 없으면 선언하지 **않는다**. 응답은 현재 공식 상태를 판단하지 않는다. 그래서 재공식화·재논의와 경합하지 않는다.
    - 이벤트: 표시가 없으면 `[ClientReviewRecorded]`, 있으면 `[ClientReviewRecorded(중계), TopicContextAdvanced(사안), …react]`
    - header:
      - 첫 이벤트 `causation_id` = command key, 나머지는 응답 event id다.
      - `correlation_id` = command key
      - actor = principal
      - `recorded_at`은 모두 같은 `now`다.
    - `content_writes`는 2–4개다(원문·진술자 + 조건·정정 이유).
  - digest(SHA-256). 같은 key에 다른 digest가 오면 `Conflict`다:
    - `b"client-review-v1"` ‖ topic 16B ‖ u64 BE `result_relay` ‖ u8 결과(0 Accepted·1 ConditionallyAccepted·2 NotAccepted·3 ChangeRequested) ‖ 조건(u8 0 / u8 1 ‖ lp(검증된 조건)) ‖ lp(검증된 원문) ‖ lp(검증된 진술자) ‖ u8 채널(엔트리 1 `channel_code`) ‖ i64 BE `source_time_micros` ‖ 근거(u8 0 / u8 1 ‖ 16B ‖ u64 BE) ‖ 대체(u8 0 / u8 1 ‖ u64 BE / u8 2 ‖ u64 BE ‖ lp(검증된 이유)) ‖ u64 BE 표시 수 ‖ 표시마다 `[E3]` `client-answer-v2`와 같은 인코딩(요청 순서)
  - 오류 매핑(`relay_error`[E1]에 arm을 더함): 새 변형 6개 → Display 그대로 `Invalid`, domain `Conflict` → `WorkbenchError::Conflict`, 나머지는 엔트리 1 그대로다.
  - 엔트리 1·`[E3]`–`[E7]` 명령의 판정 순서·digest·바이트는 바꾸지 않는다.
- 원인 읽기(`context_reason.rs`, 5.4·5.7·5.8·5.10·`[E3]` 경로 재사용, 새 snapshot 0):
  - `pub(crate) fn client_review_source(viewer, snapshot, cause) -> Option<(&ClientReviewRecorded, &RecordedDomainEvent)>`[P8]는 다음을 모두 만족해야 값을 돌려준다:
    - kind·target이 맞다.
    - 보는 사람이 현재 구성원이다.
    - header `event_id == cause.event_id`, `stream_id == client_relay_stream_id(topic)`
    - 이벤트가 `ClientRelay(ClientReviewRecorded)`이고 `review_id == target id`, `topic_id == topic`, `changes.is_some()`이다.
  - 이 함수를 `valid_cause`(material None·None)와 `resolve`에 연결한다.
  - 원인 문장: `Client review response {n} recorded by {recorder} changed the existing context at Topic v{t}.`
    - `{recorder}`는 `services::member_name`이다. 원문은 싣지 않는다.
    - S-07 무효화 사유, S-08 `reasons`, attention C1·C4, 5.8 재논의 원인 목록·`Opened reconsideration — …` 줄이 이 문장을 무변경 경로로 쓴다.
  - `workbench::cause_wire` arm 2개: `"ClientReviewRecorded"`, `ChangeTargetWire::ClientReview { id }`[P8]
  - `ai_impact::impacted_derivatives`: `ChangeTarget::ClientReview { .. } => false`
- S-09(`impact.rs`, 같은 snapshot):
  - `collect` 원인 arm은 고른 주장을 새 역할 `ImpactClaimRoleWire::ChangedByClientReview`[P8]로 `group.claims`에 넣는다.
  - `resolve` arm은 kind `ImpactCauseKindWire::ClientReviewRecorded`[P8], `reason`·`changed_by` null, `client_review: Some(ImpactClientReviewWire)`[P8]이다.
  - 결정·공식·실행·사람 절은 5.7 규칙 그대로다.
- 읽기 S-11(`ClientRelayService::read_reflected`[E1], snapshot 1회 + 접근 재확인 1회 그대로):
  - 같은 snapshot에서 `reviews`, `client_review_for(current_official.official_version)`, 근거 후보, 근거 자료의 현재 상태를 읽는다. 현재 공식 상태는 `[E7]` `current_official`을 쓴다.
  - 본문은 `CachedContent`[E3/E7]로 ref마다 1회 get한다. 대상은 원문, 진술자, 조건, 정정 이유, 근거 자료 제목, 후보 제목이다.
  - 근거 후보는 결과 중계가 하나라도 있을 때만 만든다(폼이 그때만 있음).
  - 표시한 응답의 대상 문장은 `[E3]`과 같은 방법(표시한 버전의 문장)으로 만든다.
  - 이름은 `member_name`이다(`a former member`, UUID fallback 없음). 보는 사람마다 다른 필드는 없다.
- 읽기 S-02 공식 뷰(`OfficialContentService::read_reflected`): 같은 snapshot의 `fold_client_relay`(`[E7]`이 이미 더함)에서 `client_review_for`와 그 응답의 중계에 대한 `result_relay_currency`만 더한다. 본문 get·snapshot 수는 그대로다.
- wire. 요청은 `deny_unknown_fields`다. 결과·읽기 DTO에 새 UUID는 근거 후보의 `material_id`뿐이다. 이 id는 S-02 `MaterialWire`·`MaterialCitationWire`가 모든 구성원에게 이미 주는 엔티티 id이고, Topic-members 자료만 해당한다.
  - `crates/wire/src/client_relay.rs`[E1]:
    - `ClientReviewOutcomeWire { Accepted, ConditionallyAccepted, NotAccepted, ChangeRequested }`(snake_case)
    - 요청 `RecordClientReviewWire { command_id, topic_id, result_relay: u64, outcome: ClientReviewOutcomeWire, conditions: Option<String>, quote, speaker, channel: ClientChannelWire, source_time_micros: i64, evidence: Option<MaterialCitationWire>, replaces: Option<ClientReviewReplacesRequestWire>, changes: Vec<ClientContextMarkWire>[E3] /*default, skip if empty*/ }`
    - `ClientReviewReplacesRequestWire { LaterResponse { review: u64 }, Correction { review: u64, reason: String } }`(snake_case, externally tagged)
    - 결과 `ClientReviewResultWire { review, result_relay, official_version, context_topic_version: Option<u64> /*skip if none*/, cursor }`
    - `ResultRelayWire.reviews: Vec<ClientReviewWire>`(`[E7]` 타입, `#[serde(default, skip_serializing_if = "Vec::is_empty")]`, 번호 오름차순)
    - `ClientReviewWire { review, outcome, conditions: Option<String>, quote, speaker, channel, source_time_micros, recorder: String, topic_version, recorded_at_micros, evidence: Option<ClientReviewEvidenceWire>, replaces: Option<ClientReviewReplacesWire>, replaced_by: Option<ClientReviewReplacedByWire>, context_change: Option<ClientContextChangeWire>[E3] }`. Option은 언제나 직렬화한다(모듈 규칙).
      - `ClientReviewEvidenceWire { title: String, version: u64, current_version: u64, available: bool }`. 근거 자료 id는 싣지 않는다.
      - `ClientReviewReplacementKindWire { LaterResponse, Correction }`
      - `ClientReviewReplacesWire { review, kind, reason: Option<String> }`, `ClientReviewReplacedByWire { review, kind }`
    - `LatestClientReviewWire { review, result_relay, official_version, outcome, source_time_micros, currency: ResultRelayCurrencyWire[E7] }`
    - `ClientRelayWire.latest_client_review: Option<LatestClientReviewWire>`(skip if none)
    - `ClientRelayWire.review_evidence_candidates: Vec<ClientReviewEvidenceCandidateWire { material_id: Uuid, version: u64, title: String }>`(skip if empty)
  - `crates/wire/src/agreement.rs`: `OfficialContentWire.latest_client_review: Option<LatestClientReviewWire>`(skip if none)
  - `crates/wire/src/impact.rs`:
    - `ImpactCauseKindWire::ClientReviewRecorded`(`[E3]` `ClientStatementRecorded` 뒤), `ImpactClaimRoleWire::ChangedByClientReview`
    - `ImpactChangeWire.client_review: Option<ImpactClientReviewWire>`(skip if none)
    - `ImpactClientReviewWire { review, result_relay, official_version, outcome, quote, speaker, channel, source_time_micros, recorder, topic_version, recorded_at_micros, targets: Vec<ClientContextTargetWire>[E3] }`
  - `crates/wire/src/workbench.rs`: `ChangeTargetWire::ClientReview { id: Uuid }`(내부 원인 wire, material DTO로 나가지 않음)
  - 응답이 하나도 없으면 S-11·공식 읽기 키 집합·바이트는 엔트리 7 그대로다. 결과 중계가 없으면 근거 후보도 없다.
  - 새 `ChangeKind`·`NotificationDecision`은 없다.
- 서버 함수(`crates/web/src/client_relay.rs`[E1]):
  - `#[server] record_client_review(request: RecordClientReviewWire) -> Result<ClientReviewResultWire, ServerFnError>`[P8]. 엔트리 1 명령 함수와 같은 형태이고, ports는 `crate::command::topic_command_ports()`[E2]다.
  - principal이 없으면 `not found`다. `WorkbenchError` Display를 그대로 넣는다. `impl Command for RecordClientReviewWire`를 둔다.
- 알림(AD-15). 코드 변경은 없다. 바깥 `ClientRelay(_)` arm이 새 arm을 덮는다. 현재 구성원에게 `NotificationDecision::ClientRelay`, 그 밖에는 `None`이다. 표시한 batch는 `[E3]`처럼 `Topic`·`Agreement`(+`Execution`)도 낸다. attention 항목·S-01 묶음은 만들지 않는다(엔트리 9).
- UI(정확한 문구는 Design Notes):
  - S-11: 각 결과 중계 `li#client-result-relay-{k}`[E7] 안에 다음을 둔다. `-response` 줄은 현재 응답 줄로 바꾸고, 그 뒤에 응답 목록 `ol#client-result-relay-{k}-reviews`(오름차순)와 닫힌 `details` 응답 폼을 둔다. 결과 검토 상태 줄(`#client-result-review-status`)은 응답을 반영한다.
  - S-02 공식 뷰 `p#official-client-review`[E7]는 같은 `client_review_line`[E7, 확장]으로 응답을 반영한다. 위치·인접 단정은 그대로다.
  - S-09 행에 고객 검토 응답 블록과 S-11 링크를 둔다. S-11은 첫 적용 읽기에 `location.hash`(`client-review-{n}`)로 한 번 스크롤한다(`[E3]` 방식 확장).
  - 목록은 `ol/ul/li`만 쓴다. `article`은 쓰지 않는다. `role="status"`·`role="alert"`는 사용자 동작의 결과와 실패에만 붙인다.
- 명령 소유권(Added lessons):
  - 응답 controller는 중계 번호 key의 `ResultRelayItem`[E7]이 소유한다. 엔트리 1 `QuestionItem`이 답 controller를 소유하는 것과 같다. 폼은 volatile이지만 controller와 보존 요청은 남는다.
  - 결과가 unknown이면 그 중계의 응답 폼을 렌더하지 않고, li 안 폼 밖의 Recovery만 보인다. Recovery는 보존된 **정확한** 요청(`replaces`·`changes`·`evidence` 포함)을 다시 보낸다.
  - live 갱신·Reload는 unknown 요청을 지우지 않는다. 확정된 Conflict만 Reload 뒤 command id를 새로 만든다.
  - `crate::command`의 `Retry`·`use_retry`·`Command`·`failure`·`RecoveryWording`과 엔트리 1 모듈의 `Controller`·`Recovery`·`OutcomeLine`·`said_on`·`channel_text`·`Choice`·`check_original`을 재사용한다.
- live·성능:
  - S-11 live 종류는 `[E3]` `[Topic, ClientRelay, Claim, Agreement]`에 `Material`을 더한다(근거 후보). 300 ms debounce는 그대로다.
  - S-02 공식 뷰 live 종류는 `[E7]` 그대로다(`ClientRelay` 포함).
  - S-02 `TopicWorkbench`·S-07·S-08·S-09·attention의 live 종류와 요청 수는 그대로다.
- 세 backend(memory·PG·Turso)는 귀속·번호·대체 사슬·멱등·conflict·rollback·decode에서 같은 결과를 내야 하고, 공용 conformance로 고정한다. README의 S-11 절(고객 검토 응답)·S-02 공식 뷰 절·S-09 절·e2e 목록·수를 갱신한다.

**Never:**

- 응답 기록 없이 수용·조건부 수용·미수용·변경 요청을 보이지 않는다. 무응답·경과 시간·중계 기록·읽음·팀 합의(정렬·표명·전원 동의)·공식화·재논의 닫힘에서 고객 응답을 추론하지 않는다. 응답 종류에 기본 선택값을 두지 않는다(`Choose explicitly`).
- 팀 합의·공식 상태와 고객 응답을 한 표지로 합치지 않는다. `Agreed`·`Approved`·`Accepted by all` 같은 합친 배지나 "합의됨(고객 포함)"류 문구를 만들지 않는다. 고객 검토 줄은 언제나 팀 합의·공식 상태 줄과 다른 요소다.
- 응답 기록(표시 없음)으로 사안 버전·정렬·결정·공식·재논의·실행 상태를 바꾸지 않는다. 수용이 재논의를 닫거나 공식 상태를 바꾸지 않는다. 미수용·변경 요청도 표시 없이는 아무것도 열지 않는다. 정정·이후 응답이 이전 표시로 열린 재논의를 닫거나 되돌리지 않는다.
- 수용을 다른 공식 버전으로 옮기거나 확장하지 않는다. 재공식화 뒤의 현재 버전을 고객이 검토했다고 보이지 않는다.
- 응답을 지우거나 덮어쓰지 않는다. 대체 없이 같은 중계에 두 번째 현재 응답을 만들지 않는다. 기록자가 아닌 사람의 정정을 허용하지 않는다.
- 근거로 Only-me 자료(기록자 본인 것 포함)·다른 사안 자료·철회/접근 상실/미확인 추출 자료·현재가 아닌 버전을 받지 않는다. 그 거부들을 구별되는 응답으로 만들지 않는다. 근거 제목·id를 Topic-members 자료 밖에서 내보내지 않는다.
- 결과 중계에 대한 무응답 기록, 응답 기한·독촉·timer·배경 작업, attention 항목·S-01 묶음·새 알림 종류·새 `ChangeKind`를 만들지 않는다. 응답을 `ContextAssembler`·`EvidenceUsed`·S-04에 넣지 않는다. AI 주체는 명령을 할 수 없다.
- 결과·읽기 DTO·DOM·접근성 이름·SSE·오류 문구·원인 문장에 구성원·계정·이벤트·content·응답 UUID를 싣지 않는다(허용: `[E3]` `claim_id`·`invariant_id`, 이 엔트리의 근거 후보 `material_id`). 보는 사람마다 다른 필드와 존재·개수·타이밍 oracle을 만들지 않는다.
- 사안 전체 guard, 표시 없는 응답의 공식 stream 선언, migration, projection 열, port 메서드, CLI 명령, 새 `#[allow(clippy::...)]`, `serde_json::Value`를 만들지 않는다.
- 기존 golden hex(엔트리 1·3–7 포함), 기존 이벤트 바이트·digest, 엔트리 7 고객 검토 줄 문구(응답 없는 경우), 응답 없는 사안의 S-11·공식 읽기 바이트, 기존 e2e 단정·문구·DOM id를 바꾸지 않는다. 새 golden은 4개만 더한다.
- 이 엔트리 밖: 결과 중계 정정·철회, S-02 요약·attention·알림 설정(9), 고객 서명·두 사람 확인(D3-B/C), 고객용 화면·외부 전달(epic 7).

## I/O & Edge-Case Matrix

| Scenario | Input / State | Expected Output / Behavior | Error Handling |
|----------|--------------|---------------------------|----------------|
| 수용 | 공식 v1(현재)·중계 1(Current, 날짜 d0), 비관련 C가 Accepted·Meeting·d0·근거 E(v1, Topic members) | 중계 stream `[ClientReviewRecorded{review 1, result_relay 1, official_version 1, outcome Accepted, evidence E v1, replaces None, changes None, recorder C}]`. expected = [사안 a, 중계, E stream]. receipt `{review:1, result_relay:1, official_version:1}`. 사안·정렬·공식·재논의 무변화. S-11·S-02 줄 `accepted` | 없음 |
| 조건부 수용 | 같은 중계, ConditionallyAccepted + 조건 | `outcome {ConditionallyAccepted{conditions}}`, 줄 `conditionally_accepted`, li에 조건 | 없음 |
| 조건 누락·오용 | Conditional·조건 없음 / Accepted·조건 있음 | port 호출 0 | Invalid(`Enter the conditions the client stated.` / `Conditions apply only to an acceptance with conditions.`) |
| 미수용(표시 없음) | NotAccepted, 표시 0 | 이벤트 1개, 사안 a 그대로, 재논의 0. li `Not marked as changing the existing context.` | 없음 |
| 변경 요청(표시) | ChangeRequested, LaterResponse{1}, 결정 wording v1 표시 | 한 batch `[ClientReviewRecorded{changes [Decision v1]}, TopicContextAdvanced{ClientReviewRecorded, ClientReview{review_id}}, ReconsiderationOpened…]`. expected = [사안, 중계, decision, 공식(+실행)]. receipt `context_topic_version: a+1`. S-09 행 `client_review_recorded`. 중계 1 currency `reconsidered_since` | 없음 |
| 수용 + 표시 | Accepted + 표시 1개 | port 호출 0 | Invalid(`Mark what the client's response changes only when …`) |
| 이후 응답 | 중계 1에 응답 1, 새 응답 `replaces LaterResponse{1}` | 응답 2가 현재, 응답 1 `replaced_by {2, later_response}`(이력 유지) | 없음 |
| 정정 | 응답 2 기록자가 `Correction{2, reason}` | 응답 3 현재, 응답 2 `replaced_by {3, correction}`, 이유 보임. 응답 2의 표시로 열린 재논의는 그대로 | 없음 |
| 남의 정정 | 기록자가 아닌 구성원의 `Correction{2}` | 쓰기 0 | Invalid(`Only the member who recorded a client response can correct it. …`) |
| 낡은 화면 | 현재 응답 2인데 `replaces null` / `LaterResponse{1}` | 쓰기 0 | Conflict |
| 없는 대상 | `result_relay` 9 / `replaces{7}` / 다른 중계의 응답 번호 | 쓰기 0 | Invalid(`There is no such result relay in this topic.` / `There is no such client response to this relay.`) |
| 날짜 | 중계 날짜 전 / 오늘+1일+1µs 이상 / 비자정 | 비자정은 port 호출 0, 나머지 쓰기 0 | Invalid(`…cannot be earlier than the day the result was relayed.` / `The date the client said it cannot be later than today.` / `Enter the date the client responded as YYYY-MM-DD.`) |
| 근거 거부 | Only-me 자료(남의 것·본인 것) / 다른 사안 자료 / 철회 자료 / 무작위 id | 모두 같은 응답, 쓰기 0 | Invalid(`Choose evidence from this topic's materials that every topic member can see.`) |
| 근거 낡음 | E가 v2인데 v1 인용 / s1 뒤 E 개정 | 쓰기 0 | Conflict |
| 제어 문자 | 원문·조건·정정 이유에 `\u0007`, 진술자에 `\n` | port 호출 0 | Invalid(각 `Remove control characters …`) |
| 재공식화 뒤 | 공식 v2, 중계 1(v1)에 응답 | 기록 허용, `official_version 1`. S-11 li `Past official version v1; current is v2. …`, S-02 줄 v2 미검토 + 과거 문장 | 없음 |
| 경합 | s1 뒤 다른 응답·중계 쓰기·구성원 제거·E 개정 / 표시 시 결정 표명·공식화 | 하나만 commit | Conflict |
| 무관한 쓰기 | 표시 없는 응답 vs 공식화·재논의 열림·주장 기록 | 둘 다 commit | 없음 |
| 비구성원 | 비구성원·없는 사안·파싱할 수 없는 id | 같은 응답, 쓰기 0 | NotFound(`not found`) |
| AI 주체 | non-Human | 읽기·쓰기 0 | Invalid(`Only a person can record client questions and answers.`) |
| 재시도 | 같은 command·같은 입력 | 첫 receipt, 이벤트 수 그대로(그 사이 재공식화돼도) | 없음 |
| 다른 입력 | 같은 command id·다른 결과/날짜 | commit 없음 | Conflict |
| replay 권한 | 성공 뒤 구성원에서 제거된 사람의 같은 command | replay 없음 | NotFound |
| 응답 유실 | commit 성공, 응답 유실 | 보존 요청 복구 → 같은 receipt, 응답 1개 | 없음(웹 `Outcome unknown…`) |
| 무응답 | 중계만 있고 응답 없음, 전원 동의·공식화·시간 경과 | `latest_client_review` 없음, 줄 `— no client response recorded`, 어디에도 수용 없음 | 없음 |
| 다른 사안 | 사안 A 응답 | 사안 B 읽기·공식 뷰·알림 무변화 | 없음 |
| 옛 데이터 | 엔트리 1–7 ledger·golden | 그대로 decode. 응답 없는 사안의 S-11·공식 읽기 바이트 그대로 | 없음 |

</intent-contract>

## Code Map

- `crates/domain/src/client_relay.rs`[E1]
  - `ClientReviewRecorded`·`ClientReviewOutcome`·`ClientReviewReplaces` + canonical, `ClientRelayEvent` arm·`topic_id()`·canonical arm
  - `ClientRelayState.reviews`, `ReviewRecord`, 조회 메서드·`client_review_for`
  - `evolve` arm, `ReviewEvidenceFacts`, `RecordClientReview`, `decide_record_review`, `review_context_cause`, 오류 6종 + Display
- `crates/domain/src/cause.rs` -- kind·target 변형, canonical arm 2개, `valid_context_change` arm
- `crates/domain/src/access.rs` -- 코드 무변경. 알림 표 테스트에 새 이벤트 행을 더한다.
- `crates/domain/tests/client_relay_review.rs`(새)
- golden 새 4개(`crates/domain/tests/golden/`):
  - `client_relay_review_recorded_accepted.canonical.hex`
  - `client_relay_review_recorded_conditional_correction.canonical.hex`
  - `client_relay_review_recorded_change_request.canonical.hex`
  - `topic_context_advanced_client_review.canonical.hex`
- `crates/application/src/services/client_relay.rs`[E1]
  - 명령·요청·receipt·digest·저장 receipt, `relay_error` arm
  - `ReviewEvidenceFacts` 조립, `[E3]` 반응 조립 공용화
  - S-11 읽기 `reviews`·`latest_client_review`·`review_evidence_candidates`
- `crates/application/src/services/official.rs` -- `read_reflected`의 `latest_client_review`(같은 fold)
- `crates/application/src/services/context_reason.rs` -- `client_review_source`, `valid_cause`·`resolve` arm
- `crates/application/src/services/workbench.rs` -- `cause_wire` arm 2개. `Fold`·`MaterialRefs::excluded`는 재사용만 한다.
- `crates/application/src/services/ai_impact.rs` -- `impacted_derivatives` arm
- `crates/application/src/services/impact.rs` -- `collect`·`resolve` arm, `ImpactChange.client_review`
- `crates/application/src/services/reconsideration.rs` -- 무변경(`react` 호출만). 원인 kind match가 있으면 그 arm만 더한다.
- `crates/application/src/lib.rs` -- 새 domain·application 이름 re-export
- `crates/application/src/testkit/conformance/persistence.rs`
  - `mod client_relay_review;`
  - 호출은 `[E7]` `client_relay_result_review` 뒤
- `crates/application/src/testkit/conformance/persistence/client_relay_review.rs`(새)
- `crates/adapters/tests/event_wire.rs` -- client relay 표에 arm·새 golden 3개, 새 원인 `TopicContextAdvanced` golden 1개. round-trip·payload 키 = canonical 키·`reconstruct_event`.
- `crates/adapters/src/legacy_identity.rs` -- 테스트 `client_reviews_do_not_acquire_legacy_rewrites`(새). 동작 코드는 무변경이다.
- `crates/wire/src/client_relay.rs`[E1], `crates/wire/src/agreement.rs`, `crates/wire/src/impact.rs`, `crates/wire/src/workbench.rs`, `crates/wire/tests/envelope_round_trip.rs`(새 enum 값·DTO 키 집합. 기존 `OfficialContentWire`·`ResultRelayWire`·`ImpactChangeWire` literal에 새 필드 기본값)
- `crates/web/src/client_relay.rs`[E1]
  - 서버 함수, `impl Command`
  - `ResultRelayItem`[E7]의 응답 controller, `ReviewForm`·`ReviewRecord`[P8]
  - `client_review_line`[E7] 확장, hash 스크롤 확장, live 종류 `Material`
  - 클라이언트 검증, 렌더·hook 테스트
- `crates/web/src/official.rs` -- `#official-client-review`가 확장된 줄을 씀, 테스트 literal의 `latest_client_review: None`, 새 렌더 테스트
- `crates/web/src/impact.rs` -- `kinds_attr`·역할 arm, 고객 검토 응답 블록과 S-11 링크, 렌더 테스트
- 테스트:
  - `crates/application/tests/client_relay_review.rs`(새)
  - `crates/application/tests/notifications.rs`(새 이벤트 행·표시한 batch)
  - `crates/server/tests/client_relay_review_access.rs`(새)
- `e2e/client-relay-acceptance.spec.ts`(새), `e2e/support.ts`(helper·타입), `e2e/playwright.config.ts`(testMatch), `README.md`

## Tasks & Acceptance

**Execution:**

- [ ] domain -- 이벤트·상태·판정·오류·원인. 결정 표 테스트(`client_relay_review.rs`):
  - golden 새 4개. 기존 hex는 재생성하지 않고 `regen_or_assert`는 새 파일에만 쓴다.
    - 수용: review 1·review_id id(20)·topic id(1)·topic_version 9·result_relay 1·official_version 1·`Accepted`·quote/speaker ref(version 1)·Meeting·`source_time_micros` 1_762_128_000_000_000·evidence None·replaces None·changes None·recorder id(4)
    - 조건부+정정: review 2·review_id id(21)·`ConditionallyAccepted{conditions ref}`·evidence `{id(30), 2}`·replaces `Correction{review 1, reason ref}`·recorder id(4)
    - 변경 요청: review 3·review_id id(22)·`ChangeRequested`·replaces `LaterResponse{2}`·changes `[Decision decision_stream_id(id(1)) v1]`·recorder id(3)
    - 전진: `cause {ClientReviewRecorded, ClientReview{id(22)}, event_id id(40)}`, advanced_by id(3)
  - 단정:
    - nested canonical 모양(`"ClientRelay"` 키 아래), 키 집합, 결과 4모양·대체 2모양의 키 집합, serde 모양
    - 새 kind·target의 `encode_hex`와 기존 kind hex가 그대로임
  - `valid_context_change`: 전체 kind × target 행렬. 새 조합만 참이고 material id·version이 있으면 거짓이다.
  - `decide_record_review` 11단계 순서. 각 단계는 앞 단계를 통과한 입력으로 확인한다.
  - 경계:
    - 날짜 +1일 허용·+1일+1µs 거부, 중계 당일 허용·하루 전 거부
    - 같은 중계의 세 번째 응답(사슬), 다른 중계(같은 버전)의 응답은 독립
    - 번호(질문·진술·전달·무응답·결과 중계·응답)가 서로 따로 증가함
    - 재공식화 뒤 과거 중계 응답 허용
  - `evolve` `OutOfOrder`: 번호 2종, 없는 중계, 버전 불일치, 대체 사슬 3종(없음+현재 있음, 현재 아님, 다른 중계), 남의 정정, 빈 `changes`, 수용 + `changes`
  - `client_review_for` 표:
    - 응답 없음 → `None`(중계·공식 상태와 무관)
    - M의 현재 응답 2개(다른 중계) → 말한 날짜 큰 쪽, 동률이면 번호 큰 쪽
    - 대체된 응답은 후보가 아님
    - M 응답 없음·V<M 응답 있음 → 가장 높은 V
    - M 응답이 있으면 과거 버전 응답은 무시
  - `review_context_cause`: `None`이면 원인 없음. 그 밖에는 kind·target·event id가 맞다.
  - 알림 표(`access.rs`): 새 이벤트가 구성원(관련·비관련)에게 `ClientRelay`, 비구성원·다른 사안에 `None`
- [ ] application·persistence -- 명령, 원인 읽기·S-09 arm, S-11·S-02 읽기 확장, re-export. conformance `client_relay_review`:
  - 고정 TOPIC `Uuid::from_u128(0x6A800)`, `owner`·`second_principal`(PG 계정 FK)
  - raw seed는 `[E7]` `client_relay_result_review`와 같은 모양이다: 공식화 fixture + Topic-members 자료 E(owner 등록) + owner의 Only-me 자료 P. 공식 v1은 실제 `officialize_decision`, 중계 1은 실제 `record_result_review_relay`[E7]로 만든다.
  - second의 수용(근거 E, 고정 ids·clock):
    - 중계 stream 마지막 = `ClientReviewRecorded`(필드 전부)
    - `causation_id` = command key
    - 본문 쓰기 2
    - 사안·공식 stream 버전 그대로, E stream 선언
  - 같은 command replay → 같은 receipt. 같은 command·다른 결과 → `Conflict`
  - 비구성원 `NotFound`. P 인용·무작위 id 인용 → 같은 `Invalid`, 쓰기 0
  - 같은 중계에 `replaces null` → `Conflict`. owner의 `Correction{1}` → `Invalid`(남의 정정). second의 `Correction{1}` → 응답 2
  - 표시한 `ChangeRequested`(`LaterResponse{2}`, 결정 표시) → 사안 +1, 공식 stream `ReconsiderationOpened{causes:[ClientReviewRecorded…]}`, receipt `context_topic_version`
  - snapshot을 고정한 뒤 raw `ResultReviewRelayed`(다른 중계 쓰기) → 응답 commit `Conflict`. snapshot을 고정한 뒤 raw `DecisionOfficialized`(v2) → 표시 없는 응답 commit 성공
  - commit fault 단계 전부에서 rollback(선언 stream 버전·본문·receipt 없음)하고, 같은 batch 재시도가 같은 receipt를 낸다.
  - `ClientRelayService::read_reflected`가 owner·second에게 `read_at_micros` 외 같다. `OfficialContentService::read_reflected`의 `latest_client_review`가 `client_review_for`와 같다.
- [ ] tests(application `crates/application/tests/client_relay_review.rs`, memory, `[E7]` 테스트의 기록 reader·commit 패턴):
  - I/O 표 전 행
  - batch 고정:
    - 표시 없음: expected 정확히 [사안, 중계(, 근거 자료)], 공식 stream 없음, guard 없음, 이벤트 1개
    - 표시 있음: `[E3]` 순서·stream·causation
    - `content_writes` 2–4
  - 사람 판정·순수 검증(제어 문자 4필드, 조건 2종, 비자정, 번호 0 3종, 수용 + 표시, 표시 개수·중복)의 port 호출 0. 저장 receipt가 있는 같은 command id에도 port 조회 전에 거부한다.
  - 비구성원 응답 == 없는 사안 응답. 근거 거부 5종이 같은 응답이다. replay 권한: 제거 뒤 `NotFound`
  - 동시성(`hold_next_commit_at`):
    - 표시 없는 응답 vs 공식화 → 둘 다 commit
    - 표시 없는 응답 vs 재논의 열림 → 둘 다 commit
    - 응답 vs 같은 사안 다른 응답 → 하나만 commit
    - 근거 E 응답 vs E 개정 → 하나만 commit
    - 표시한 응답 vs 공식화 → 하나만 commit
  - `assert_causes_open_reconsideration`[E3]를 표시 테스트 끝에 적용한다.
  - 원인 읽기:
    - S-07 사유·S-08 `reasons`·5.8 원인 li가 같은 문장이다.
    - 제거된 viewer는 일반 문장이다.
    - 위조 carrier(event id·stream·review_id·다른 사안·`changes` 없음) 5종은 일반 문장·`Unverified`다.
    - AI 산출물 stale이 0이다.
  - 불변성: 응답(표시 없음) 전후 `OfficialContentService::official_content`의 `agreement`·`records`, S-08 상태, 정렬·표명 현재성이 같다. 수용 응답 뒤에도 열린 재논의가 열린 채다.
  - 읽기:
    - `reviews` 오름차순, `replaced_by`·`replaces`, 근거 `current_version`·`available`(E 개정·철회 뒤)
    - handle·`a former member`
    - `contains_uuid`가 허용 집합 밖에서 거짓, 구성원 간 동일
    - `workbench_snapshot` 1회 + 접근 재확인 1회(S-11·S-02 각각, 세는 reader)
    - 본문 get은 ref마다 1회
    - 응답이 없으면 `latest_client_review`·`reviews` 키가 직렬화되지 않음. 중계가 없으면 `review_evidence_candidates` 없음. 공식 읽기 JSON이 응답 기록 전 바이트와 같음
  - `notifications.rs`: 구성원 `ClientRelay`, 표시한 batch는 `[E3]`와 같은 종류, 비구성원·다른 사안 `None`, 제거된 사람은 replay에서 제외
- [ ] adapters·server:
  - `event_wire.rs` arm round-trip, payload 키 = canonical 키, golden 바이트, `verify_reconstructed_event_payload`
  - `legacy_identity` 새 테스트
  - `client_relay_review_access.rs`. 계정은 소유자·관련 A, 관련 B, 비관련 C, 비구성원 E다.
    - 미인증이면 `not found`다.
    - E의 응답은 무작위 사안 UUID에 대한 응답과 같다.
    - C의 응답이 성공한다(D4). 결과 키는 정확히 `cursor, official_version, result_relay, review`이고, 표시하면 `context_topic_version`이 더해진다.
    - A·B·C의 S-11 읽기 JSON이 `read_at_micros` 외 같다. UUID ⊆ `[E3]` 허용 집합 ∪ `review_evidence_candidates[].material_id`다.
    - A·B·C의 공식 읽기 `latest_client_review` 키가 정확히 `currency, official_version, outcome, result_relay, review, source_time_micros`다.
    - B가 등록한 Only-me 자료를 C가 인용한 응답 == 무작위 id 인용 응답이다. 그 자료 제목이 어떤 응답에도 없다.
- [ ] wire·web:
  - DTO·enum, envelope round-trip(`"accepted"`·`"conditionally_accepted"`·`"not_accepted"`·`"change_requested"`·`{"later_response":{..}}`·`{"correction":{..}}`), DTO 키 집합. 응답이 없으면 엔트리 7 S-11·공식 읽기 키 집합이 그대로임을 함께 단정한다.
  - 서버 함수, 응답 폼·목록·controller, 고객 검토 줄 확장, S-09 블록, live 종류, hash 스크롤
  - 렌더 테스트(`dioxus_ssr`):
    - 결과 4종 li(`data-review-outcome`·고정 표지 문구), 조건부의 조건 줄, 수용 종류의 경계 줄, 미수용·변경 요청의 맥락 줄 2종(미표시/표시)
    - 대체·정정 줄 4종(`-replaces`·`-replaced` × 이후 응답/정정)
    - 근거 줄 4종(없음·현재·개정됨·철회됨)
    - 바인딩 줄 3종(currency)
    - 중계 li의 `-response` 2종(응답 없음은 엔트리 7 바이트 그대로)
    - 고객 검토 줄 표: 응답 없음 5가지(엔트리 7 문구 그대로), 현재 버전 응답 4결과 × currency 2, 과거 버전 응답 4결과(`data-past-client-review`)
    - 폼: `Client's response` 기본 `Choose explicitly`, 현재 응답이 있으면 대체 선택이 있음, 표시 fieldset, 근거 선택(후보 없음 문구)
    - `article` 없음, status/alert 기본 부재
    - S-02: `#official-client-review`의 위치·기존 인접 단정이 그대로이고, 어떤 경우에도 `#official-current-heading`·`#decision-official-status`와 다른 요소임
    - S-09: 블록 순서·S-11 링크·역할 문장
  - hook 테스트(엔트리 1 `an_unknown_answer_survives_…` 패턴):
    - unknown 응답 → live 반영(새 응답 보임) → Reload 뒤 그 중계의 폼 0개, Recovery만 보이고 보존 요청이 같다(`replaces`·`changes` 포함).
    - 확정 Conflict만 Reload 뒤 새 command id
  - 클라이언트 검증: 서버와 같은 문구(결과 미선택 `Choose the client's response.`, 조건 2종, 대체 미선택 `Choose how this response relates to response {p}.`, 정정 이유, 중계 날짜 전, 수용 + 표시, 9개 표시). 요청은 0이다.
  - 엔트리 1·`[E3]`–`[E7]` 렌더·hook 테스트는 단정을 바꾸지 않고 통과해야 한다.
- [ ] e2e·README -- Verification의 spec 3개 시나리오, `support.ts` helper, config 등록, README S-11 절(응답·수용·과거 버전 표시·정정)·S-02 공식 뷰 절·S-09 절·목록·수

**Acceptance Criteria:**

- Given 공식 v1과 세 구성원(소유자·관련, 관련, 비관련), when 관련 구성원 전원이 동의하고 공식화하고 v1을 중계해도, then S-02·S-11 고객 검토 줄은 `— no client response recorded`이고 어떤 화면·DTO에도 수용 표지가 없다.
- Given 중계 1, when 비관련 구성원이 고객의 수용 발언을 근거 자료와 함께 기록하면, then 세 사람 화면에 새로고침 없이 다음이 보인다:
  - S-11 응답 li `Client accepted official version 1`과 원문·출처·기록자·근거
  - S-02 공식 뷰 `Official version 1 (current)`와 다른 줄 `Client review: the client accepted official version 1 (response 1 to relay 1, said on …). Internal agreement and client acceptance are separate.`
  - 사안 버전·S-08 공식 상태 줄은 그대로다.
- Given 수용된 v1, when 재논의 뒤 v2로 재공식화하면, then S-02·S-11 줄에 `Client accepted past official version 1 (…) — the current official version 2 has not been reviewed by the client.`가 보이고, `Client accepted official version 2`는 어디에도 없다. 그 뒤 과거 중계 1에 기록한 응답도 v1에만 매인다.
- Given 중계된 v1, when 미수용 응답을 표시 없이 기록하면, then 사안 버전·재논의·공식 상태가 그대로다. when 변경 요청 응답에 결정을 표시하면, then 같은 commit에서 맥락이 전진하고 재논의가 `Client review response {n} recorded by … changed the existing context at Topic v…` 원인으로 열리며, S-09 행이 그 응답과 S-11 링크를 보인다.
- Given 기록된 응답, when 기록자 본인이 이유와 함께 정정하거나 누구든 고객의 이후 응답을 기록하면, then 이전 응답이 대체 표지와 함께 남고 새 응답이 현재가 된다. when 다른 구성원이 정정하면, then 쓰기 0으로 거부된다.
- Given 응답 기록의 응답 유실, when Reload 뒤 복구 동작을 누르면, then 원래 요청 본문 그대로 재전송되어 같은 receipt를 받고 응답은 1개다.
- Given memory·PG·Turso, when conformance를 돌리면, then `client_relay_review`가 같은 transcript다.
- Given 기존 golden·ledger 바이트(엔트리 1·3–7 포함), when 테스트를 돌리면, then 그대로이고 새 golden 4개만 더해진다. 기존 e2e는 바꾸지 않고 통과한다.
- Given PG·Turso compose, when 등록된 e2e 전체를 돌리면, then 엔트리 7 반영 뒤 수에 spec +1(`existing` +1)·stack당 test +3을 더한 수가 모두 통과한다(Verification의 수 규칙).

## Implementation Notes
- domain: `ClientReviewRecorded`·`ClientReviewOutcome`·`ClientReviewReplaces`(+canonical), `ClientRelayEvent::ClientReviewRecorded` arm, `ClientRelayState.reviews`·`ReviewRecord`·조회 메서드(`review`·`reviews_of`·`current_review_of`·`replacement_of`·`version_review`·`client_review_for`), `evolve` arm, `ReviewEvidenceFacts`·`RecordClientReview`·`decide_record_review`(11단계)·`review_context_cause`, 오류 6종 + Display, `ChangeCauseKind::ClientReviewRecorded`·`ChangeTarget::ClientReview`·`valid_context_change` arm을 구현했다. 알림 표 테스트(`access.rs`)에 새 이벤트 행 2개를 더했다.
- golden 새 4개(`client_relay_review_recorded_accepted`·`..._conditional_correction`·`..._change_request`·`topic_context_advanced_client_review`)는 cargo를 돌리지 않는 조건이라 커널 canonical 인코더를 Python으로 그대로 옮겨 생성했다. 같은 인코더로 기존 golden 3개(`client_relay_result_review_relayed`·`client_relay_statement_recorded_context`·`topic_context_advanced_client_statement`)를 바이트 단위로 재현해 일치를 확인한 뒤 새 값을 썼다. 기존 hex는 건드리지 않았다.
- application: `record_client_review`(사람 판정 → 순수 검증 → guard·snapshot·구성원 → `fold_client_relay`·`ContextRecords`·`Fold` 1회 → replay → clock 1회 → id 순서 review_id·원문·진술자·조건·이유·event → decide → `[E3]` 공용 `caused_reaction` → commit), digest `client-review-v1`, 저장 receipt, `relay_error` arm, `ContextRecords.advances`에 `ClientReviewRecorded` 원인 포함, S-11 읽기(`reviews`·`latest_client_review`·`review_evidence_candidates`, 결과 중계가 있을 때만 `Fold` 1회), S-02 `client_relay_lines`(같은 fold에서 `latest_client_review`), `context_reason::client_review_source`·`valid_cause`·`resolve`, `workbench::cause_wire` arm 2개, `ai_impact` arm, `impact.rs` `collect`·`resolve` arm과 `client_review_row`, re-export를 구현했다.
- 근거 후보·판정 집합은 `Fold.materials` 중 이 사안·`TopicMembers`·`!excluded()`이고, 근거 `available`은 `!unavailable()`(철회·접근 상실)로 정했다(보수적 선택: 미확인 추출은 인용 시점에만 거부).
- adapters·server·tests: `event_wire.rs` 표 arm·새 golden 3개 + 원인 전진 golden 테스트, `legacy_identity` 새 테스트, 공용 conformance `client_relay_review`(memory·PG·Turso 공통), `crates/application/tests/client_relay_review.rs`, `notifications.rs` 새 테스트, `crates/server/tests/client_relay_review_access.rs`, wire envelope 테스트 3개를 더했다.
- web: 서버 함수 `record_client_review`·`impl Command`, `client_review_status`(엔트리 7 `client_review_line` 확장, S-11 `#client-result-review-status`·S-02 `#official-client-review`에 `data-past-client-review`), S-11 결과 중계 li의 현재 응답 줄·응답 목록(`ReviewRecord`), `impact.rs` `kind_attr`·역할 arm, live 종류 `Material`, `client-review-` hash 스크롤을 구현했다.
- web: `ResultRelayItem`이 중계 번호 key로 안정된 응답 controller를 소유하고 `ResultRelayRecord`가 목록·폼·Recovery를 그린다. unknown → live 반영 → Reload 뒤에도 `replaces`·`changes`를 포함한 요청을 그대로 보존하는 hook 테스트와 확정 Conflict 뒤 Reload에서만 identity를 바꾸는 테스트를 더했다. `ReviewSelect`로 대체 선택 이름 `How this response relates to response {p}`를 그대로 구현하고, `ChangesField`의 기본 문구는 유지하면서 응답 폼에만 승인된 legend·도움말을 주입했다.
- e2e: 새 spec 3개 시나리오는 근거 인용·정확한 요청/읽기 키·멤버 간 동일 읽기·UUID 비누출·재논의·재공식화의 과거 버전 표시·과거 중계 대체·거부 행렬·Only-me/다른 사안/없는 근거의 같은 거부·제거 뒤 replay 거부·응답 유실 복구를 포함한다. `support.ts` helper·config 등록과 README S-11·S-02·S-09를 갱신했다. `playwright --list`는 47 files·122 tests(기존 project 46 spec)를 확인했다.
- 검증 로그는 `/tmp/ideapot-entry8-acceptance-20261106/`에 보존했다. 최종 workspace check·fmt·workspace clippy(`-D warnings`)·wasm web clippy가 통과했다. domain/wire/application 전체 1,539개, web 331개, server access 6개, SSE 31개, event_wire 21개, legacy_identity 18개가 통과했다. memory 공용 conformance는 application 테스트에 포함되며 PG conformance 1개·Turso 7개가 모두 통과했다. 재논의 경합 추가 단독 테스트도 통과했다.
- compose 이미지 빌드 후 PG 새 spec 3개와 `client-relay*` 20개를 실행했고, `officialization`·`reconsideration`·`impact-review`·`attention-list`·`live-updates`·`consensus`·자료 `attachments`·`execution-freeze`·`topic-workbench`·`ai-stale`·`private-revision`·`invariant-impact`를 각각 별도 invocation으로 모두 통과했다. 실행 전용 project `ideapot-entry68-acceptance-20261106`는 마지막 `down -v`로 제거했다. 전체 PG/Turso suite는 orchestrator 범위로 실행하지 않았다.
- CI에 고정된 cargo-deny 0.19.9가 없어 동일 버전을 설치한 뒤 초기 구현의 `cargo deny check licenses`를 통과했다. NOTICE·루트 Cargo.toml·kernel은 baseline과 같고, 기존 golden 수정은 없으며 새 golden만 네 개다. 리뷰에서 `crates/web/Cargo.toml`과 Cargo.lock에는 기존 `dioxus-html`을 web 테스트의 직접 dev-dependency로 잇는 edge만 추가했다(새 crate·버전 없음). 저장소 루트 `target/`는 생성하지 않았다.
- 리뷰 보완: 응답 폼의 첫 `input`/`change`에서 안정된 controller의 `Retry.draft`에 현재 응답 번호를 고정한다(응답 없음은 0). 표시하는 대체 선택·검증·요청의 `replaces`가 같은 기준을 쓰며 live/Reload로 바뀌지 않는다. 성공 또는 확정 Conflict 뒤 Reload만 기준을 비운다. 실제 DOM 폼 이벤트를 dispatch하는 회귀 테스트와 브라우저의 무응답/응답 1 초안 → 경쟁 응답 → live/Reload → stale Conflict 및 대체 응답 유실의 byte-identical 복구를 더했다.
- SSR 비추론 검사는 닫힌 응답 폼 전체를 유지하고 결과 선택의 정확한 정적 `<option>` 네 개만 제외한다. 폼 안에 수용·고객 확인 문장을 주입해도 검사 대상에서 사라지지 않는 음성 회귀 테스트를 더했다. 실제 폼 이벤트 테스트를 위해 이미 사용 중인 `dioxus-html`의 `serialize` 기능을 dev-dependency로만 활성화했다.
- 리뷰 보완 검증(`/tmp/ideapot-entry8-review-patches-20261106/`): fmt·web clippy(`--all-targets --features server -- -D warnings`)·wasm web clippy가 통과했고 web 전체 333개(기존 331개 + 폼 baseline 1개 + SSR 음성 회귀 1개)가 통과했다. compose는 한 번 재빌드하고 PG `client-relay-acceptance --repeat-each=2` 6개, `client-relay` 2개, `client-relay-result-review` 3개를 별도 실행하여 모두 통과했다. 전용 project `ideapot-entry68-review-patches-20261106`는 `down -v`로 제거했다.

## Plan Change Log
- bad_spec: I/O 표의 "표시 없는 응답과 재논의 열림 모두 commit"은 선언된 사안 stream 버전 계약과 충돌한다. 재논의 열림은 `TopicContextAdvanced`를 동반하므로 응답의 낡은 snapshot은 `Conflict`여야 한다. 공식화·no-change 확인과의 동시 성공뿐 아니라 재논의 열림과의 충돌도 `unrelated_writes_commit_alongside_and_shared_inputs_conflict`에서 고정했다.
- bad_spec: 계획은 `ClientReviewRecorded`의 Option 필드를 "canonical·serde 모두 언제나 쓴다(null)"고 했지만, 저장소 규약(커널 canonical 인코더의 `is_absent`)은 `None` 필드를 canonical에서 생략한다. parent 결정으로 커널은 바꾸지 않고 생략 규약을 따른다. 새 golden 4개는 생략 출력이 맞다. serde는 `null`을 쓰므로 `event_wire` 표의 "payload 키 = canonical 키" 단정은 값이 `null`인 키를 "canonical에 없음"으로 단정한다(기존 이벤트에는 `null` 키가 없어 기존 단정은 그대로).
- 고객 검토 줄의 과거 버전 문장은 e2e 정의(`reviewNotRelayedSince(...) + " " + pastReview(...)`)를 따라 엔트리 7 줄(경계 문장 포함) 뒤에 붙였다. 경계 문장은 한 번만 나온다.
- 기존 web live 종류 집합 단정에 계획된 `Material`만 추가했다. 결과 중계 SSR의 "수용 추론 없음" 검사는 새 폼의 정확한 정적 결과 option 네 개만 제외하고 도움말·바인딩·폼 본문을 모두 검사한다. 폼 세 개의 존재와 폼 내부에 주입한 잘못된 수용 문장의 검출도 고정했다. 결과 중계 명령 자체가 unknown인 동안 새 응답 폼을 숨겨 엔트리 7의 복구 전용 상태를 보존했다.
- 공식 읽기의 `agreement`는 기존 `skip_serializing_if` 계약에 따라 현재 합의이면 키가 생략된다. e2e 1.9의 `agreement === null` 요구 대신 키 부재를 단정하여 기존 wire 바이트를 유지했다.
- 리뷰 보완: live 응답을 기준으로 대체 선택을 다시 계산하던 구현을 첫 편집의 `Retry.draft` 기준으로 고쳤다. 응답 번호의 없음까지 고정하여 stale 초안이 다른 응답을 조용히 대체하지 않고 서버의 `Conflict`로 끝나게 한다. 시나리오는 기존 세 개 안에서 확장했고 240초 timeout과 byte-identical 재시도 단정을 유지했다.
- 실제 DOM 폼 이벤트 회귀 테스트를 위해 기존 전이 의존성 `dioxus-html`의 serialized event converter를 dev-dependency로 사용한다. production feature·의존성 버전은 바꾸지 않고, Cargo.lock 변경은 web package의 의존성 목록 한 줄뿐이다.

## Review Triage Log
- bad_spec (parent 결정): Option 필드의 canonical `null` 요구는 커널 canonical 규약(`None` 생략)과 충돌한다. 커널 무변경, 생략 출력 유지, golden 4개 그대로. 계획 문구의 오류로 분류한다.
- bad_spec: 재논의 열림과 표시 없는 응답의 동시 성공 요구는 사안 stream의 expected version과 모순된다. 사안 선언을 유지하고 재논의 열림 경합은 `Conflict`로 고정했다. 공식 stream만 바꾸는 공식화·no-change 확인과의 동시 성공은 유지한다.
- [patch][medium][검증 완료] 대체 응답 baseline 유실: 첫 편집 시 응답 번호/없음을 controller에 고정하고 실제 DOM 폼 경로·PG 브라우저 경합 회귀로 보완했다. live/Reload 유지, Conflict 뒤 Reload reset, unknown 원문 재전송이 web 테스트와 반복 브라우저 실행에서 통과했다.
- [patch][low][검증 완료] SSR 비추론 helper의 과도한 제외: 전체 details 제거를 폐기하고 정적 결과 option 네 개만 제거한다. 닫힌 폼 안의 잘못된 수용/고객 확인 문장이 여전히 검출되는 음성 회귀를 포함해 web 전체 테스트가 통과했다.

## Design Notes

- **plan checkpoint:** 이 엔트리는 `plan_checkpoint = true`다. 끝의 "Plan Checkpoint" 절 기본값을 사용자에게 확인받은 뒤 구현한다. 승인이 없으면 기본값으로 진행한다. D3는 권장안 A로 승인되었다(2026-11-04). tickets.toml 엔트리 8 notes의 "사용자 승인 대기" 표기는 orchestrator가 갱신한다.
- **중계당 응답 하나 vs 대체 사슬(기본값 1·2):**
  - 중계당 하나로 제한하면, 고객이 같은 버전에 대해 뒤에 다르게 말할 때(조건부 → 조건 충족 뒤 수용) 구성원이 하지도 않은 "재중계"를 기록해야 한다. 그러면 중계 기록(채널·날짜)이 거짓이 된다.
  - 그래서 응답을 여러 번 허용한다. 다만 같은 중계의 새 응답은 그 중계의 **현재** 응답 번호를 `replaces`로 명시해야 한다.
    - 명시는 낡은 화면 guard다. 다른 구성원이 그 사이 응답을 기록했으면 `Conflict`다. 중계 stream 선언은 commit 경합만 막고, 낡은 화면은 막지 못하기 때문이다.
    - 사슬이므로 "현재 응답 = 마지막 응답"이 저장 순서만으로 정해진다. S-11은 이전 응답을 지우지 않고 `Replaced by response {m}: …`로 보인다.
  - 대체 종류는 D6 원칙대로 둘이다. 고객의 이후 응답은 누구나 기록한다. 기록자 정정은 기록자 본인만, 이유와 함께 한다.
  - 정정을 엔트리 5처럼 별도 이벤트·문안 버전으로 두지 않는 이유가 있다. 응답은 주장이 인용하지 않으므로(D8 인용은 진술만) 버전 번호가 필요한 소비자가 없다. 대체 사슬 하나로 번호·현재성·이력이 원자적으로 정해지고, 이벤트 종류가 하나로 끝난다.
- **수용이 매이는 곳(D3·AD-6):**
  - 응답은 결과 중계 번호에 매이고, 그 중계의 `official_version` 사본을 가진다. 재공식화(5.1)·재논의(5.8)가 어떤 응답도 옮기지 않는다.
  - 현재 공식 버전 M의 "고객 검토 상태"는 `client_review_for(M)`이다. M에 응답이 없으면 과거 버전의 마지막 응답을 **과거 버전 문장**으로만 보인다.
  - 현재성 표시는 응답 시점이 아니라 그 응답이 매인 중계의 `result_relay_currency`[E7]다. 응답은 고객이 전해 들은 내용에 대한 말이기 때문이다.
  - 응답 명령은 현재 공식 상태를 판단하지 않으므로 공식 stream을 선언하지 않는다(guard 분석). 그래서 재공식화 뒤에도 과거 중계에 기록할 수 있고, 화면이 과거 버전으로 표시한다.
- **"무엇이 수용이 아닌가"의 보장:**
  - 응답 상태의 유일한 원천은 `ClientReviewRecorded`다. `client_review_for`는 중계 기록만 읽고 시계·결정·표명·공식 상태를 받지 않는다. 응답 기록이 없으면 언제나 `None`이다.
  - 웹 결과 선택에 기본값이 없다(`Choose explicitly`). 빈 선택은 클라이언트 검증에서 막히고, 서버는 결과 없는 요청을 역직렬화하지 않는다.
  - S-02 공식 뷰에서 팀 합의(`#official-current-heading`, S-08 상태 줄)와 고객 검토(`#official-client-review`)는 언제나 다른 요소다. 합친 배지는 없다.
  - 수용 응답은 공식·결정·재논의 stream에 쓰지 않는다. 열린 재논의는 수용으로 닫히지 않는다. 닫는 것은 5.8의 팀 확인이나 재공식화뿐이다.
- **재논의와의 관계(기본값 9·10, D3·D5 최소안):**
  - 미수용·변경 요청은 그것만으로 아무것도 열지 않는다(D3 "팀 상태에 자동 효과 없음").
  - 기록자가 `[E3]` 표시 입력으로 바뀌는 주장·불변 조건·결정을 직접 고를 때만 맥락이 전진하고 `react`가 실행된다(D5). 공식 내용은 중계의 전제라서 언제나 있다. 그래서 표시하면 언제나 재논의가 열리거나 열린 재논의에 원인이 합류하고, 비가역 실행이 정지한다(5.8·5.9 규칙). `[E3]`과 같은 대가다.
  - 수용·조건부 수용에는 표시를 받지 않는다. 조건은 고객의 말로 S-11에 남고, 팀이 맥락을 바꿔야 한다고 판단하면 기존 명령(주장 검토·자료 개정·결정 개정)을 쓴다.
  - 정정·이후 응답이 이전 응답의 표시를 되돌리지 않는다. 이미 전진한 맥락과 열린 재논의는 팀 사실이고, 고객 응답이 팀 상태를 바꾸지 않는다는 규칙이 우선한다. 새 응답이 직접 표시하면 자기 원인으로 한 번 더 전진한다. `[E5]`의 "인용 주장 재검토 때문에 정정이 재전진" 규칙은 응답에 필요 없다. 응답을 인용하는 주장이 없기 때문이다.
  - 원인을 `[E3]` `ClientStatementRecorded`로 재사용하지 않고 새 kind·target(`ClientReviewRecorded`/`ClientReview`)을 둔다. 근거는 셋이고, 마지막 줄은 ticket 문구의 해석이다:
    - 검토 응답은 CAP-25에서 고객 진술과 다른 기록 종류다. 저장되는 원인 tag가 기록 종류를 거짓으로 말하면 안 된다.
    - S-07/S-08/S-09 문장이 "client statement {s}"를 말하면 틀린 번호 체계를 가리킨다.
    - `[E3]` `client_statement_source`·`[E5]` 정정 대상 찾기가 진술만 다루는 전제를 깨지 않는다.
    - tickets.toml 엔트리 3의 "8이 이 원인과 경로를 쓴다"는 같은 **표시 입력·같은 batch 반응·같은 원인 읽기 확장점**으로 해석한다(엔트리 3 계획 "8: 변경 요청 응답이 같은 표시 입력을 쓴다"와 같다). 다른 해석은 기본값 9의 대안이다.
- **근거 자료(기본값 5·6):**
  - 응답 기록은 모든 현재 구성원에게 보인다(D2). 그래서 근거 제목도 모두에게 보인다. Only-me 자료는 본인 것이라도 받지 않는다. 받으면 본인 자료의 제목이 다른 구성원에게 새기 때문이다(5.10 이의 수용 "every topic member can see" 선례).
  - 판정 집합 `citable`은 보는 사람과 무관하다. 그 밖의 모든 id(Only-me·다른 사안·철회·무작위)는 같은 문구이고, 구성원 판정 뒤에만 나온다. 존재 oracle이 없다.
  - 현재 버전만 받고 그 자료 stream을 선언한다(claim 인용 `citations` 선례). 나중에 개정·철회되면 기록은 그대로이고, 읽기가 `current_version`·`available`로 표시한다.
- **guard 분석(AD-2 부록, "unrelated writes conflict"):**
  - 판단 입력과 선언:
    - 구성원·사안 버전: 사안 stream
    - 번호·중계 존재·현재 응답(사슬): 중계 stream
    - 근거 자료 현재 버전·철회: 그 자료 stream
    - (표시) 대상 버전·재논의: `[E3]` 선언 그대로
  - 공식 stream은 표시 없는 응답의 판단 입력이 아니다. 중계의 공식 버전은 불변 중계 기록에서 온다. 그래서 선언하지 않고, 공식화·재논의 확인과 경합하지 않는다. 테스트로 고정한다.
  - 같은 사안의 다른 중계 기록(질문·답·전달·결과 중계)과는 중계 stream 경합이 생긴다. 엔트리 1부터 같은 규칙이고 재시도 가능한 `Conflict`다.
- **replay 순서:** 사람 판정 → 순수 검증(제어 문자 포함) → guard·snapshot·구성원 → replay → decide(정정 권한 포함).
  - 기록 권한은 구성원이면 누구나(D4)이므로 구성원 판정이 곧 권한 판정이다.
  - 정정 권한(기록자 본인)은 key의 principal이 같은 사람에게만 replay가 가능하고 응답 기록자가 불변이므로, replay 앞에 둘 필요가 없다.
- **누가 무엇을 보나(존재·개수·타이밍 oracle 점검):**
  - 응답은 모든 현재 구성원에게 같다. 보는 사람 플래그가 없다. 정정 선택지도 모두에게 보이고, 서버가 판정한다(남의 정정 문구는 응답 기록자 handle을 말하지 않는다).
  - 새 오류 문구는 구성원 판정 뒤에만 나온다. `NoSuchEvidence`는 하나다.
- **S-11 DOM·문구**(e2e가 그대로 쓴다. `{k}` = 결과 중계 번호, `{n}`·`{p}`·`{m}` = 응답 번호, `{N}` = 응답이 매인 공식 버전, `{M}` = 현재 공식 버전, `{t}` = 기록 snapshot 사안 버전, `{t'}` = 원인 carrier 사안 버전, `{date}` = `utc_date`, `{utc}` = `utc`, `{channel}` = 엔트리 1 채널 표시):
  - 결과 표지 함수 `outcome_label(outcome, N)`(S-11·S-09 공용):
    - Accepted: `Client accepted official version {N}`
    - ConditionallyAccepted: `Client accepted official version {N} with conditions`
    - NotAccepted: `Client did not accept official version {N}`
    - ChangeRequested: `Client requested changes to official version {N}`
    - `data-review-outcome` 값: `accepted|conditionally_accepted|not_accepted|change_requested`
  - 중계 li `li#client-result-relay-{k}`[E7] 안:
    - 현재 응답이 없으면 `p#client-result-relay-{k}-response[data-record-kind="no_client_response"]` `No client response recorded`(엔트리 7 그대로)
    - 있으면 `p#client-result-relay-{k}-response[data-record-kind="client_review_response"][data-review-outcome=…]` `Current client response: {outcome_label} (response {n}, said on {date}).`
    - 응답이 있으면 `ol#client-result-relay-{k}-reviews`(오름차순) > `li#client-review-{n}[data-record-kind="client_review_response"][data-review-outcome=…][data-review-current="true|false"]`:
      - `p#client-review-{n}-kind` `Client review response {n} (the client's words, recorded by the team)`
      - `p#client-review-{n}-outcome` `{outcome_label}`
      - 조건부만 `p#client-review-{n}-conditions.whitespace-pre-wrap` `Conditions the client stated: {conditions}`
      - `blockquote#client-review-{n}-quote.whitespace-pre-wrap` `{quote}`
      - `p#client-review-{n}-source` `Said by {speaker} · {channel} · said on {date}`
      - `p#client-review-{n}-recorder` `Recorded by {recorder} at Topic v{t} · {utc}`
      - `p#client-review-{n}-evidence`:
        - 없음: `No evidence material cited.`
        - 현재: `Evidence: “{title}” v{v}`
        - 개정됨: `Evidence: “{title}” v{v} — the material is now v{c}.`
        - 철회·사용 불가: `Evidence: “{title}” v{v} — the material has since been withdrawn or become unavailable.`
      - `p#client-review-{n}-binding`(중계 currency):
        - `current`: `About official version {N}, still the current official content.`
        - `reconsidered_since`: `About official version {N}, under reconsideration since Topic v{s} (reconsideration {r}).`
        - `replaced`: `Past official version v{N}; current is v{M}. This response does not review the current official version.`
      - 대체한 응답: `p#client-review-{n}-replaces`
        - 이후 응답: `The client's later response; it replaces response {p}.`
        - 정정: `Corrects the record of response {p}. Reason: {reason}`
      - 대체된 응답: `p#client-review-{n}-replaced`
        - 이후 응답: `Replaced by response {m}: the client responded again.`
        - 정정: `Corrected in response {m} by the member who recorded it.`
      - 수용 종류: `p#client-review-{n}-boundary` `The client's acceptance is recorded only for official version {N}. It does not change the team's agreement or the official content.`
      - 미수용·변경 요청(`[E3]` 모양):
        - 미표시: `p#client-review-{n}-context` `Not marked as changing the existing context.`
        - 표시: `p#client-review-{n}-context` `Changed the existing context at Topic v{t'}. Marked as changed:` + `ul#client-review-{n}-targets`(`[E3]` li 문구) + `a#client-review-{n}-impact` `Review the impact (S-09)` → `/topics/{topic_id}/impact#impact-change-v{t'}`
    - 응답 폼(`details`, summary·form 이름 `Record the client's response to relay {k}`, unknown이 없을 때만):
      - `p#client-result-relay-{k}-review-help` `Record only what the client explicitly said about this relayed official version, in their own words. Silence, the team's agreement and officialization are never the client's acceptance. Recording a response changes nothing in the topic, its agreement or its official content unless you mark what a non-acceptance or change request changes.`
      - `p#client-result-relay-{k}-review-binding` `A response recorded here binds only to official version {N} as relayed in relay {k}.` currency가 `replaced`면 ` Official version {N} is a past version; current is v{M}.`를 붙인다.
      - `Choice` `Client's response`: 값은 `data-review-outcome` 값, 표시는 `Accepted`·`Accepted with conditions`·`Not accepted`·`Requested changes`, 기본 `Choose explicitly`
      - textarea `Conditions the client stated`(설명 `Only for an acceptance with conditions.`)
      - 엔트리 1과 같은 `Client's words (verbatim)`, `Who said it (client side)`, `Channel`, `Said on (UTC date)`
      - `Choice` `Evidence material (optional)`: 값 `""`(표시 `No evidence material`) + 후보마다 값 `{material_id}:{version}`, 표시 `“{title}” v{version}`. 후보가 없으면 `p#client-result-relay-{k}-review-evidence-none` `This topic has no material every member can see to cite.`
      - 현재 응답 p가 있을 때만 `Choice` `How this response relates to response {p}`(값 `later_response`·`correction`, 표시 `The client responded again`·`Correct the record of response {p}`, 기본 `Choose explicitly`)와 textarea `Why the record is corrected`
      - `fieldset#client-result-relay-{k}-review-changes`, legend `What the client's response changes (optional)`, `p` `Only for a response that does not accept or requests changes. Marking any record advances the topic context: understanding checks and decision statements stop being current, the impact review (S-09) lists the change, and the official decision goes under reconsideration. Leave everything unmarked if the response changes nothing yet.` 후보·접근 이름은 `[E3]` 그대로다.
      - 버튼 `Record client response`(처리 중 `Recording…`), field error scope `client-result-relay-{k}-review`. 응답 li id(`client-review-{n}-…`)와 겹치지 않게 scope는 중계 li 접두를 쓴다.
    - 결과 줄(`OutcomeLine` id `client-result-relay-{k}-review`): 성공 `p#client-result-relay-{k}-review-result[role=status][tabindex=-1]` `Client response recorded for relay {k} as response {n}.`, 표시했으면 ` It changed the existing context at Topic v{t'}.`를 붙인다. 실패 `p#client-result-relay-{k}-review-error[role=alert]`.
    - Recovery(id `client-result-relay-{k}-review`, li 안 폼 밖): 이유 `Record client response again to confirm sends your earlier request unchanged; it cannot record a second response.`, 버튼 `#client-result-relay-{k}-review-recovery` `Record client response again to confirm`(처리 중 `Confirming client response…`)
  - 실패 규칙:
    - Conflict: `Not recorded: the client relay, the topic or the cited material changed. Reload the client relay and record the response again.`
    - 그 밖의 서버 문구는 그대로다.
    - `not found` → `Topic unavailable`
    - 그 밖은 `Outcome unknown. Reload the client relay before trying again.`(Recovery가 보임)
  - 명령 재시도: 같은 입력이면 성공 전까지 같은 command id다. 성공하면 `oncommitted(cursor)`다.
- **고객 검토 줄(S-11 `#client-result-review-status`, S-02 `#official-client-review`, `[E7]` `client_review_line` 확장)**. 모두 끝에 ` Internal agreement and client acceptance are separate.`가 한 번 붙는다(아래에서는 생략):
  - 응답이 없으면(`latest_client_review` 없음): `[E7]` 다섯 문구·`data-client-review` 값 그대로다.
  - 현재 버전 응답(`official_version == M`). `data-client-review` = 결과 값이다:
    - accepted: `Client review: the client accepted official version {M} (response {n} to relay {k}, said on {date}).`
    - conditionally_accepted: `Client review: the client accepted official version {M} with conditions (response {n} to relay {k}, said on {date}). The conditions are in the client relay (S-11).`
    - not_accepted: `Client review: the client did not accept official version {M} (response {n} to relay {k}, said on {date}).`
    - change_requested: `Client review: the client requested changes to official version {M} (response {n} to relay {k}, said on {date}).`
    - 그 응답의 중계 currency가 `reconsidered_since{r, s}`면 ` Official version {M} has been under reconsideration since Topic v{s} (reconsideration {r}).`를 붙인다.
  - 과거 버전 응답(`official_version = V < M`): `[E7]` 문구(현재 버전 M에 대한 것, `data-client-review` 그대로) 뒤에 과거 문장을 붙이고 `data-past-client-review` = 결과 값을 단다:
    - accepted: `Client accepted past official version {V} (response {n}, said on {date}) — the current official version {M} has not been reviewed by the client.`
    - conditionally_accepted: `Client accepted past official version {V} with conditions (response {n}, said on {date}) — the current official version {M} has not been reviewed by the client.`
    - not_accepted: `Client did not accept past official version {V} (response {n}, said on {date}) — the current official version {M} has not been reviewed by the client.`
    - change_requested: `Client requested changes to past official version {V} (response {n}, said on {date}) — the current official version {M} has not been reviewed by the client.`
  - S-02 줄은 본문(조건·원문)을 싣지 않는다. 그래서 공식 읽기의 본문 get이 늘지 않는다.
- **S-09 DOM·문구**(`li#impact-change-v{t'}`, `[E3]` 블록과 같은 자리):
  - `data-change-kinds`에 `client_review_recorded`
  - 원인 li는 결과에 따라 두 문장 가운데 하나다(표시는 미수용·변경 요청에만 있으므로):
    - NotAccepted: `Client review response {n} (the client did not accept official version {N}, relay {k}) changes the existing context.`
    - ChangeRequested: `Client review response {n} (the client requested changes to official version {N}, relay {k}) changes the existing context.`
  - `div#impact-change-v{t'}-client-review`:
    - `p` `Client review response (the client's words, verbatim)`
    - `p#impact-change-v{t'}-client-review-outcome` `{outcome_label}`
    - `blockquote#impact-change-v{t'}-client-review-quote.whitespace-pre-wrap`
    - `p#…-client-review-source` `Said by {speaker} · {channel} · said on {date}`, `p#…-client-review-recorder` `Recorded by {recorder} at Topic v{t} · {utc}`
    - h3 `Marked as changed` + `ul#impact-change-v{t'}-client-review-targets`
    - `a` `Open the client response (S-11)` → `/topics/{topic_id}/client-relay#client-review-{n}`
  - 주장 역할 문장 `“{claim}” — {state}. Marked as changed by the client's review response.`, 속성 `changed_by_client_review`
- **exhaustive-match·새 arm 체크리스트(새 `DomainEvent` 변형 없음, nested arm 1개 + 원인 kind·target 1쌍):**
  - 컴파일러가 강제하는 곳:
    - domain `ClientRelayEvent` canonical·`topic_id()`·`evolve`, `ChangeCauseKind`·`ChangeTarget` canonical
    - `context_reason::valid_cause`·`resolve`, `workbench::cause_wire` 두 match, `ai_impact::impacted_derivatives`, `impact.rs` `collect`·`resolve`
    - web `impact.rs` `kinds_attr`·역할 match, `ImpactCauseKindWire`·`ImpactClaimRoleWire`·`ChangeTargetWire` match
    - application S-11 읽기·`relay_error`
    - adapters `event_wire.rs` 테스트 표의 variant match
    - `ClientRelayState`·`ClientRelayWire`·`ResultRelayWire`·`OfficialContentWire`·`ImpactChangeWire` struct literal(application·web·wire 테스트·server 테스트 helper)
  - 바깥 arm이라 무변경인 곳(리뷰로 확인):
    - `event_wire` 이름·payload, `ledger_codec` decode(serde), PG/Turso `apply_topic_projection` no-op
    - `workbench_topic_of`, memory `belongs`, `notification_topic`·`notification_decision`, SSE 매핑
    - testkit `commit_memory`의 `_ =>` fallback(컴파일러가 잡지 않음)
  - 컴파일러가 강제하지 않는 곳(리뷰):
    - `valid_context_change`의 `_ => false`
    - `agreement::evolve_official`·`reconsideration::evolve`·`execution` fold의 `_ => {}`: 응답 이벤트가 공식·재논의·실행 상태를 움직이지 않음을 테스트로 고정한다.
    - `ContextAssembler`의 `_ => continue`
    - attention `items.rs`(`PremiseChanged` 필터, 응답 사실을 직접 읽지 않음)
    - `premise::recorded_changes`, `ai_impact::evaluate`의 `authorized_claim_correction`
    - `[E3]` `client_statement_source`(진술만), `[E4]` `cite_statements`, `[E5]` 정정 대상 찾기, `[E6]` `question_status`, `[E7]` `result_relay_currency`(중계만)
    - `crates/application/tests/client_relay.rs`의 본문 ref 집합 match(`_` arm)
  - 새 golden 4개만, event_wire round-trip, legacy identity 새 테스트, 공용 conformance
  - `cargo check --workspace --all-targets --features ideapot-adapters/pg,ideapot-adapters/turso`로 나머지를 찾는다.
- **프라이버시 리뷰 체크리스트:**
  1. 결과·읽기 DTO·DOM·접근성 이름·SSE·오류 문구·원인 문장에 UUID가 없는가. 허용 집합은 `[E3]` 집합 ∪ 근거 후보 `material_id`뿐인가. `review_id`·근거 `material_id`가 응답 DTO로 나가지 않는가.
  2. Only-me 자료 제목·id가 후보·응답·S-09 어디에도 없는가. 근거 거부가 모두 같은 응답인가.
  3. `recorder`가 handle이나 `a former member`인가. 남의 정정 문구가 원래 기록자를 지목하지 않는가.
  4. 비구성원·없는 사안이 같은 `not found`인가. 새 오류 문구가 구성원 판정 뒤에만 나오는가.
  5. 사람 판정이 모든 읽기보다 먼저인가. 순수 검증이 port 호출 0인가. replay가 구성원 판정 뒤인가.
  6. 알림이 내용 없이 현재 구성원에게만 가고 replay 때 다시 판정되는가.
  7. 응답이 AI prompt·`EvidenceUsed`·S-04에 들어가지 않는가.
  8. e2e 누출 검사가 자기가 입력한 것을 찾지 않는가.
- **성능(PG advisory lock):**
  - 명령은 `workbench_snapshot` 1회 + 순수 fold(`fold_client_relay`, `Fold::from_snapshot`) + commit이다.
  - S-11 읽기는 snapshot 1회 + 접근 재확인 1회 그대로다. 본문 get은 응답 ref·근거·후보 제목마다 1회(캐시) 는다. 후보는 결과 중계가 있을 때만 만든다.
  - S-02 공식 읽기는 snapshot·본문 get 수가 그대로다. 순수 판정 하나만 는다.
  - live: S-11에 `Material` 종류 하나가 는다(열린 S-11만, 300 ms debounce). 그 밖의 화면은 그대로다.
- **e2e·복구 교훈(이전 리뷰):**
  - 응답 폼은 닫힌 `details`다. 엔트리 1 `form(scope, name)`으로 연다. `Client's response`·`Channel`·`Evidence material (optional)`·대체 선택은 그 폼 안에서 `getByRole('combobox', { name, exact: true })`로 찾고 값으로 고른다. `<option>` 문구는 단정하지 않는다.
  - 한 화면 commit 뒤에는 다른 화면의 `clientRelayRead`[E1]·공식 읽기·`impactRead`가 그 기록을 보일 때까지 기다린 뒤 단정한다. 다른 화면의 다음 commit 전에 그 화면의 사안 버전을 기다린다.
  - "없음" 단정은 같은 화면의 양성 대조 뒤에 한다. 예: 줄이 보인 뒤 `accepted` 부재, 응답 li가 보인 뒤 Recovery 부재.
  - 입력한 원문·조건을 같은 page의 DOM에서 찾는 누출 검사를 하지 않는다. 누출 검사는 다른 page나 비구성원 page에서 한다.
  - 응답 유실은 `route.fetch()` 뒤 `abort("failed")`로 만든다. Recovery는 li 안 폼 밖에 있다. Reload가 보존 요청을 지우지 않는다.
  - 시각 줄은 `/ · .+ UTC$/`로 맞춘다. `read_at_micros`·`Read at …`는 정규화한다. 날짜는 `day(offset)`(`[E7]`과 같다)이다.
  - `page.on("response")`는 `json().catch(() => null)`을 쓴다. `Promise.withResolvers`와 `page.clock`은 쓰지 않는다.
  - 기존 spec의 `innerText`·`settledTopicText` 캡처를 grep한다. 줄·목록은 같은 읽기에서 그리므로 새 로딩 문구가 없고, 응답이 없는 spec에서는 값이 바뀌지 않는다.
- **다른 엔트리와의 계약:**
  - 3: 표시 입력·`ClientContextFacts`·반응 조립을 공용 비공개 함수로 같이 쓴다. 표시 단계 판정 순서·문구는 `[E3]` 그대로다.
  - 5: 응답 정정은 `[E5]`의 기록자 본인·이유 규칙을 따르지만, 별도 이벤트가 아닌 대체 사슬이다. `[E5]` 정정 대상 찾기는 진술만 다룬다.
  - 6: 결과 중계에 대한 무응답 기록은 만들지 않는다(기본값 11). `ClientNoResponseRecorded`는 질문 전용 그대로다.
  - 7: `ResultRelayItem`·`client_review_line`·`result_relay_currency`·`current_official`을 확장·재사용한다. 응답이 없는 경우의 `[E7]` 바이트·문구는 그대로다.
  - 9: S-02 요약의 "현재 공식 버전의 고객 검토 상태"는 `client_review_for` + `client_review_line`을 쓴다. "고객 검토 응답·수용 기록(8)은 관련 구성원에게" attention 항목은 `ClientReviewRecorded`(번호·결과만, 원문 없음)로 엔트리 9가 만든다. 표시한 응답은 `review_context_cause`로 ChangesAffectingMe다.
  - 11: KF-1 9·10단계의 고객 검토 응답·수용·"고객 미수용 사실이 팀 합의와 따로 분명함"은 이 화면·문구를 쓴다.
- **남는 위험:**
  - 수용은 기록자 한 명의 전사에 기댄다(D3-A 대가). 기록자 handle·원문·근거와 정정 경로로 줄일 뿐이다.
  - 기록자가 없으면(제거) 전사 오류는 정정할 수 없고, 다른 구성원은 "고객의 이후 응답"만 기록할 수 있다.
  - 과거 중계에 표시한 변경 요청은 현재 공식 버전의 재논의를 연다. 기록자가 현재 기록을 직접 고른 결과다(D5).
  - 같은 사안의 동시 중계 기록은 재시도할 수 있는 `Conflict`다.

## Verification

**Commands:** (`set -o pipefail`, run-owned 로그, `unset RUST_LOG`, `RUST_BACKTRACE=1`. 컨테이너에서 물려받은 `CARGO_TARGET_DIR=/mnt/build/cargo-magicpot`·`RUSTC_WRAPPER=/mnt/build/bin/sccache`·`SCCACHE_DIR=/mnt/build/sccache-magicpot`를 먼저 확인하고, 저장소 루트에 `target/`가 없는지 본다. cargo는 한 번에 하나만 실행한다.)

- `cargo check --workspace --all-targets --features ideapot-adapters/pg,ideapot-adapters/turso` -- expected: exit 0(match·literal 누락 없음)
- `cargo fmt --all` 뒤 `cargo fmt --check`, `cargo clippy --workspace --all-targets --features ideapot-adapters/pg,ideapot-adapters/turso -- -D warnings` -- expected: exit 0, 새 `#[allow(clippy::...)]` 0건
- 다음 테스트를 돌린다 -- expected: exit 0(기존 golden 무변경, 새 golden 4개 통과):
  - `cargo test -p ideapot-domain`, `-p ideapot-wire`, `-p ideapot-application`
  - `-p ideapot-adapters --test event_wire`, legacy identity(`-p ideapot-adapters --features pg --lib legacy_identity`)
  - `-p ideapot-web --features server`
  - `-p ideapot-server --features test-kit --test client_relay_review_access --test client_relay_result_review_access --test client_relay_context_access --test client_relay_access --test officialization_access --test reconsideration_access` + SSE 테스트(`--lib sse::tests`)
- PG conformance(`DATABASE_URL=postgres://postgres:postgres@127.0.0.1:55434/postgres cargo test -p ideapot-adapters --features pg --test pg_persistence_conformance -- --ignored`)·Turso conformance(`cargo test -p ideapot-adapters --features turso --test turso_persistence_conformance`) -- expected: exit 0(`client_relay_review` 세 backend 같은 transcript)
- `cargo clippy -p ideapot-web --features web --target wasm32-unknown-unknown -- -D warnings` -- expected: exit 0
- targeted PG compose e2e를 각각 별도 invocation으로 돌린다 -- expected: 통과.
  - 대상: `client-relay-acceptance`, `client-relay-result-review`, `client-relay`, `client-relay-context`, `client-relay-interpretation`, `client-relay-correction`, `client-relay-record`, `officialization`, `reconsideration`, `impact-review`, `execution-freeze`, `consensus`, `live-updates`, `topic-workbench`, `ai-stale`, `private-revision`, `invariant-impact`
  - 무관한 spec 여럿이 timeout으로 실패하면 `cat /proc/loadavg /proc/pressure/io`를 확인하고 부하가 낮을 때 다시 돌린다.
- 전체 PG·Turso compose suite(orchestrator) -- 수 규칙(상태 공식):
  - 엔트리 7 반영 뒤 실제 수를 S7 spec·`existing` E7·stack당 T7 test라 한다. 엔트리 7 계획의 예상값은 46·45·119다(엔트리 6 계획 45·44·116 + 1·1·3).
  - 이 엔트리는 spec +1(`existing` +1)·test +3을 더한다. 그래서 expected는 (S7+1) spec·`existing` (E7+1)·stack당 (T7+3) test 통과다. 예상값대로면 47 spec·`existing` 46·122 test다.
  - 구현 시점에 엔트리 2–7 가운데 반영되지 않은 것이 있으면 HEAD의 실제 수(`npx playwright test --list`와 README)에서 같은 +1·+1·+3을 적용하고 Plan Change Log에 적는다. 이 계획을 쓸 때 HEAD README는 41 spec·104 test·baseline 40이다.
  - README의 "N spec files and M tests"와 "runs the K baseline specifications"를 엔트리 7 반영 뒤 값에서 각각 +1·+3·+1로 바꾼다.
- 새 `e2e/client-relay-acceptance.spec.ts`(`existing` project, config `testMatch`에서 `[E7]` `client-relay-result-review.spec.ts` 바로 뒤). 공통 사항:
  - 세 `TRACER_*_PASSWORD`와 `IDEAPOT_CLI`가 필요하다. 시나리오마다 자기 사안을 쓰고 `test.setTimeout(240_000)`이다.
  - 계정은 `setupDecisionTopic`의 `tracer_owner`(소유자·관련), `tracer_observer`(관련), `tracer_consultant`(구성원·비관련)다.
  - `[E7]` helper(`openResultPreview`·`recordResultRelay`·`resultRelay`·`reviewNotRelayed`·`reviewRelayed`·`reviewNotRelayedSince`·`resultBoundary` 등)와 `[E3]` 표시 helper(`recordClientAnswer`의 `marks`)를 재사용한다.
  - `support.ts` 새 helper[P8]:
    - 타입:
      - `ClientReviewInput = { outcome: "accepted" | "conditionally_accepted" | "not_accepted" | "change_requested"; conditions?: string; quote: string; speaker: string; channel: ClientAnswerInput["channel"]; date: string; evidence?: { material: string; version: number }; replaces?: { review: number; kind: "later_response" | "correction"; reason?: string }; marks?: string[] }`
      - `ClientReviewResult = { review: number; result_relay: number; official_version: number; context_topic_version?: number; cursor: string }`
    - `clientReview(page, n)` = `li#client-review-{n}`, `reviewStatus(page)` = `#client-result-review-status`
    - `fillClientReview(page, k, input)`: `form(resultRelay(page, k), "Record the client's response to relay {k}")`로 열고 채운다(제출 없음).
    - `recordClientReview<P>(page, k, input)`: `[E6]` `clientRelayCommand<P, R>`로 `record_client_review`를 기다리고, 결과 줄 문구·`role=status`·focus를 확인한다.
    - 문구 상수·함수: `outcomeLabel(outcome, n)`, `reviewLine(outcome, m, n, k, date, reconsidered?: {r, s})`, `pastReview(outcome, v, n, date, m)`, `reviewBinding(currency, n, m?, r?, s?)`, `reviewBoundary(n)`, `notMarked`, `reviewCause(n, recorder, t)`, `impactReviewCause(outcome, n, v, k)`, `noSuchEvidence`, `noSuchResultRelay`, `noSuchReview`, `notTheRecorder`, `marksNotAllowed`, `conditionsRequired`, `conditionsOnlyForConditional`, `saidBeforeRelay`, `reviewDateFormat`
  1. **수용 바인딩 · 비추론 · 과거 버전 표시:**
     1. `setupDecisionTopic(browser, "client-acceptance", prepare)`. prepare에서 `register(directory, topic, "Client mail {unique}")`로 Topic-members 자료 E를 만든다(id 보관).
     2. `agreeOnWording(fixture, "Agree")`(관련 구성원 전원 동의). 컨설턴트 `openClientRelay`: `#client-result-review-none`(양성). 그 뒤 S-11 읽기에 `latest_client_review` 키가 없고, `section#client-result-review` 텍스트에 `accepted`(대소문자 무시)가 없다.
     3. `openPreview(observer)`·`officialize(observer)` → 공식 v1, a = `flow.topicVersion`. 소유자 `openOfficialView`:
        - `#official-client-review` = `reviewNotRelayed(1)`, `data-client-review="not_relayed"`, `data-past-client-review` 속성 없음
        - 공식 읽기 JSON에 `latest_client_review` 키가 없다.
        - 양성 뒤 `#official-client-review` 텍스트에 `accept`(대소문자 무시)는 고정 문장 `Internal agreement and client acceptance are separate.`의 한 번뿐이다.
     4. 컨설턴트 `openResultPreview`·`recordResultRelay(consultant, { channel: "email", date: day(0) })` → 중계 1. 세 화면(관찰자·컨설턴트 S-11, 소유자 S-02 live)에서 다음을 확인한다:
        - S-11 `#client-result-relay-1-response` `No client response recorded`·`data-record-kind="no_client_response"`, 응답 폼 summary가 보인다.
        - 줄 = `reviewRelayed(1, day(0), 1)`
        - S-11·공식 읽기에 `latest_client_review`가 없고, `result_relays[0]`에 `reviews` 키가 없다.
     5. 소유자·관찰자 `probe` 뒤, 컨설턴트 `recordClientReview(consultant, 1, { outcome: "accepted", quote: q1, speaker: "Ms. Han, client PM", channel: "meeting", date: day(0), evidence: { material: E, version: 1 } })`:
        - 요청 `payload.request` 키 정확히 `channel, command_id, conditions, evidence, outcome, quote, replaces, result_relay, source_time_micros, speaker, topic_id`
        - `outcome === "accepted"`, `conditions === null`, `replaces === null`, `evidence` toEqual `{material_id: E, version: 1}`
        - 응답 키 정확히 `cursor, official_version, result_relay, review`, 값 `{review: 1, result_relay: 1, official_version: 1}`
        - 결과 줄 `Client response recorded for relay 1 as response 1.`
        - 이 요청을 `review1`로 잡는다.
     6. 관찰자 S-11(live):
        - `li#client-review-1` `data-review-outcome="accepted"`·`data-review-current="true"`
        - `-outcome` `Client accepted official version 1`, `-quote` q1, `-source` `Said by Ms. Han, client PM · Meeting · said on {day(0)} UTC`, `-recorder` `/^Recorded by tracer_consultant at Topic v{a} · .+ UTC$/`
        - `-evidence` `Evidence: “Client mail {unique}” v1`, `-binding` `reviewBinding("current", 1)`, `-boundary` `reviewBoundary(1)`
        - `#client-result-relay-1-response` `Current client response: Client accepted official version 1 (response 1, said on {day(0)} UTC).`
        - 줄 `reviewLine("accepted", 1, 1, 1, day(0))`, `data-client-review="accepted"`
     7. 소유자 S-02(live):
        - `#official-client-review` = 같은 줄
        - `#official-current-heading` `Official version 1 (current)`, `#decision-official-status` = `statusLine(1, a)`
        - S-02 상단 `Topic v{a} ·` 그대로(`expectTopicVersionOf` 기준)
        - 세 요소가 서로 다른 요소다(`#official-client-review`가 heading·status 줄 안에 없음).
     8. 두 probe의 응답 알림 kind 집합 정확히 `["client_relay"]`이고, 키는 `notificationKeys`다. probe JSON에 q1이 없다.
     9. 읽기 JSON:
        - 관찰자·컨설턴트 S-11 읽기가 `read_at_micros` 정규화 뒤 같다.
        - `latest_client_review` 키 정확히 `currency, official_version, outcome, result_relay, review, source_time_micros`, `outcome === "accepted"`, `currency === "current"`
        - `result_relays[0].reviews[0]` 키 정확히 `channel, conditions, context_change, evidence, outcome, quote, recorded_at_micros, recorder, replaced_by, replaces, review, source_time_micros, speaker, topic_version`, `evidence` 키 정확히 `available, current_version, title, version`
        - 소유자 공식 읽기(`reloadReflected` `Reload official content`)의 `latest_client_review`가 S-11 값과 같다. `agreement === null`이다(공식 상태 무변화).
        - 세 응답에서 `unique`·E id를 제거한 뒤 `uuid`와 맞는 값이 없다(E id는 `review_evidence_candidates[].material_id`에만 나온다).
     10. 재논의: 관찰자가 Q1을 둔 뒤 `recordClientAnswer(observer, 1, { …, marks: [`Decision wording v1: “${flow.wording}”`] })`[E3] → a+1.
         - 컨설턴트 S-11 줄 `reviewLine("accepted", 1, 1, 1, day(0), { r: 1, s: a + 1 })`, `li#client-review-1` `-binding` `reviewBinding("reconsidered_since", 1, undefined, 1, a + 1)`
         - 소유자 S-02 `#official-current-heading` `Official version 1 (under reconsideration)`, `#official-client-review` 같은 줄. 재논의 패널은 열린 채다(수용이 닫지 않음).
     11. 재공식화: 소유자·관찰자가 현재 사안 버전에서 `checkUnderstanding`·`stateDecision(Agree)` → `openPreview(owner)`·`officialize(owner)` → 공식 v2.
         - 컨설턴트 S-11 줄 = `reviewNotRelayedSince(2, 1, day(0), 1)` 뒤 ` ` + `pastReview("accepted", 1, 1, day(0), 2)`. `data-client-review="not_relayed"`, `data-past-client-review="accepted"`
         - `li#client-review-1` `-binding` `Past official version v1; current is v2. This response does not review the current official version.`, `-outcome`은 여전히 `Client accepted official version 1`
         - 소유자 S-02 `#official-current-heading` `Official version 2 (current)`, `#official-client-review` 같은 줄
         - 양성 뒤 S-11·S-02 텍스트에 `Client accepted official version 2`·`the client accepted official version 2`가 없다.
     12. 과거 중계에 기록: 소유자 `openClientRelay` → `recordClientReview(owner, 1, { outcome: "conditionally_accepted", conditions: c1, quote: q2, …, date: day(0), replaces: { review: 1, kind: "later_response" } })` → `{review: 2, result_relay: 1, official_version: 1}`.
         - `li#client-review-1` `-replaced` `Replaced by response 2: the client responded again.`, `data-review-current="false"`
         - `li#client-review-2` `-replaces` `The client's later response; it replaces response 1.`, `-conditions` `Conditions the client stated: {c1}`
         - 줄의 과거 문장이 `pastReview("conditionally_accepted", 1, 2, day(0), 2)`로 바뀐다. 현재 버전 부분은 그대로다.
     13. v2 중계: 컨설턴트 `openResultPreview`·`recordResultRelay` → 중계 2(v2). 줄 = `reviewRelayed(2, day(0), 2)` + ` ` + 같은 과거 문장. `#client-result-relay-2-response` `No client response recorded`.
  2. **미수용·변경 요청과 재논의 · 정정 · 거부(쓰기 0):**
     1. `setupDecisionTopic(browser, "client-acceptance-refusals", prepare)`. prepare에서 다음을 만든다:
        - Topic-members 자료 E: `register`로 등록
        - 관찰자의 Only-me 자료 P: `workbench(directory, topic, "tracer_observer", { RegisterMaterial: { …, audience: "Only me", … } })`
        - 바깥 사안 O: `seedTopicAccounts`로 소유자만 둔다. `ownerId` = 그 결과의 `accountId("tracer_owner")`이고, O에 Topic-members 자료 OE를 등록한다.
     2. T에서 `agreeOnWording`·공식화 → v1(a). 컨설턴트 중계 1(email, `day(0)`). 세 사람 `openClientRelay`/S-02.
     3. 관찰자 `recordClientReview(observer, 1, { outcome: "not_accepted", quote, …, date: day(0) })` → `{review: 1}`, `context_topic_version` 키 없음.
        - 줄 `reviewLine("not_accepted", 1, 1, 1, day(0))`, `li#client-review-1` `-context` `Not marked as changing the existing context.`
        - 소유자 S-02 `Official version 1 (current)`, S-02 `Topic v{a} ·` 그대로
        - S-08에 `section#decision-reconsideration`이 없다(양성: `#decision-official-status` 보임). probe kind 집합 `["client_relay"]`
     4. 컨설턴트 `recordClientReview(consultant, 1, { outcome: "change_requested", quote: q3, …, replaces: { review: 1, kind: "later_response" }, marks: [`Decision wording v1: “${flow.wording}”`] })`:
        - 결과 `{review: 2, context_topic_version: a + 1}`, 요청 `changes` toEqual `[{decision: {wording_version: 1}}]`
        - 소유자 S-02 `Official version 1 (under reconsideration)`, S-08 재논의 패널 원인 li = `opened(a + 1, reviewCause(2, "tracer_consultant", a + 1))`
        - `li#client-review-2` `-context` `Changed the existing context at Topic v{a+1}. Marked as changed:`, `-targets` li 1개, `-impact` 링크
        - `li#client-review-1` `-replaced` 이후 응답 문구
        - 줄 `reviewLine("change_requested", 1, 2, 1, day(0), { r: 1, s: a + 1 })`
        - `-impact` 링크 클릭 → S-09 `impactChange(page, a + 1)`:
          - `data-change-kinds`에 `client_review_recorded`
          - 원인 li `impactReviewCause("change_requested", 2, 1, 1)`
          - `#impact-change-v{a+1}-client-review-quote` q3
          - `Open the client response (S-11)` → 돌아오면 `li#client-review-2`가 viewport에 있다.
     5. 정정:
        - 관찰자가 UI로 `replaces: { review: 2, kind: "correction", reason }` 제출 → `#client-result-relay-1-review-error` `notTheRecorder`, 응답 2개 그대로
        - 컨설턴트가 같은 입력(원문 q3' 정정, 표시 없음, `change_requested`) → `{review: 3}`, `context_topic_version` 없음
          - S-02 `Topic v{a+1} ·` 그대로, 재논의 패널 열린 채
          - `li#client-review-2` `-replaced` `Corrected in response 3 by the member who recorded it.`
          - `li#client-review-3` `-replaces` `Corrects the record of response 2. Reason: {reason}`, `-context` `notMarked`
        - 이 요청을 `review3`으로 잡는다.
     6. 거부. 기준 본문은 잡은 `review3` 본문에서 `replaces`를 `{later_response: {review: 3}}`(현재 응답)로 바꾼 것이다. 그래야 대체 단계를 통과하고 뒤 단계가 판정된다. 이 기준 본문을 한 곳씩 바꿔 `replay`(새 command id)한다. 대체 행만 `replaces`를 바꾼다. 모두 `ok == false`이고 문구를 포함한다:
        - `replaces: null` → `conflict`(support `conflict` = 서버 `WorkbenchError::Conflict` 문구)
        - `replaces: {later_response: {review: 2}}` → `conflict`
        - `replaces: {later_response: {review: 9}}` → `noSuchReview`
        - `result_relay: 9` → `noSuchResultRelay`
        - `outcome: "accepted"`·`changes` 결정 표시·`replaces` 현재(3) → `marksNotAllowed`
        - `outcome: "conditionally_accepted"`·`conditions: null` → `conditionsRequired`
        - `outcome: "accepted"`·`conditions: "x"` → `conditionsOnlyForConditional`
        - `source_time_micros` = `day(-30)` 자정 → `saidBeforeRelay`
        - `day(3)` → `The date the client said it cannot be later than today.`
        - +1µs → `reviewDateFormat`
        - `quote` 끝에 `\u0007` → `Remove control characters from the client's words.`
        - `speaker`에 `\n` → `Remove control characters and line breaks from who said it.`
        - `conditions`에 `\u0000`(conditional) → `Remove control characters from the conditions.`
        - 정정 이유에 `\u0007` → `Remove control characters from the reason.`
        - 근거:
          - P(관찰자 Only-me), OE(다른 사안), `randomUUID()`의 세 응답 `{ok, status, text}`가 서로 같고 `noSuchEvidence`를 포함한다.
          - 관찰자가 자기 P를 인용해도 같은 응답이다(관찰자 page의 `replay`).
          - E `version: 2` → `conflict`
        - 그 뒤 `reloadClientRelay`: 응답 3개, S-02 `Topic v{a+1} ·` 그대로
        - `noLeaks(consultant, [P 제목])`, `noLeaks(owner, [P 제목])`
     7. 같은 command id·같은 본문 `replay` → 같은 receipt. 같은 command id·결과만 `not_accepted` → `conflict`, 응답 3개
     8. 비구성원: 컨설턴트가 `review3` 본문에서 `topic_id`만 O·`randomUUID()`로 바꿔 `replay`한다. 두 응답의 `{ok, status, text}`가 같고, `not found`를 포함하며, O id를 포함하지 않는다. `noLeaks(consultant, [O 제목])`
     9. replay 권한:
        - CLI `admin topic-member remove --topic T --actor-id {ownerId} --member-handle tracer_consultant` → 컨설턴트 S-11 `Topic unavailable`(`cliLive`)
        - `review3`(원래 command id) `replay` → `not found`
        - 소유자 `openClientRelay(T)` 읽기에서 응답 3개 그대로
  3. **응답 유실 복구:**
     1. `setupDecisionTopic(browser, "client-acceptance-recovery", () => {})` → 공식 v1, 컨설턴트 중계 1. 관찰자·컨설턴트 `openClientRelay`.
     2. 컨설턴트 `route("**/*record_client_review*")`에서 `route.fetch()` 뒤 `abort("failed")`(1회) → `fillClientReview(consultant, 1, accepted)` → `Record client response`:
        - `#client-result-relay-1-review-error` `clientRelayUnknown`·`role=alert`
        - 잡은 본문 `request`의 키·값이 입력과 같다. 잡은 결과는 `{review: 1, result_relay: 1, official_version: 1}`이다.
     3. 두 화면에 live로 `li#client-review-1`이 보인다(양성). 컨설턴트 화면:
        - `#client-result-relay-1-review-recovery` `Record client response again to confirm`(이유 문구)이 있다.
        - 오류 줄은 그대로이고, 중계 1의 응답 폼 summary는 0개다.
     4. 컨설턴트 `reloadClientRelay` → 응답 1개, 복구 버튼 그대로
     5. 클릭 → 응답 ok, `postData() === lost.body`, 결과가 잡은 결과와 같다. 결과 줄·focus. 그 뒤 복구·오류 0개, 응답 폼 summary(이제 대체 선택 포함)가 다시 보이고, 응답 1개다.
     6. 원래 요청 `replay` → 같은 receipt, 응답 수 그대로
- **나타나면 안 되는 것(위 시나리오에 흩어진 단정의 목록, 모두 같은 화면의 양성 대조 뒤):**
  - 무응답에서 수용 추론 없음: 중계 뒤·Reload 뒤 `#client-result-relay-1-response`가 `no_client_response`이고, `latest_client_review` 키가 없다(1.4).
  - 팀 합의에서 추론 없음: 관련 구성원 전원 동의 뒤 S-11에 `accepted`가 없다(1.2).
  - 공식화에서 추론 없음: 공식 v1 직후 `data-client-review="not_relayed"`이고, `accept`는 고정 문장에서만 나온다(1.3).
  - 중계 기록에서 추론 없음: `reviewRelayed(…) — no client response recorded`이고, `reviews` 키가 없다(1.4).
  - 재공식화된 버전으로 수용이 옮겨가지 않음: `Client accepted official version 2`가 없다(1.11).
  - 응답이 팀 상태를 바꾸지 않음: 수용·미수용 뒤 사안 버전·S-08 상태·공식 heading이 그대로다(1.7, 2.3). 수용·정정이 재논의를 닫지 않는다(1.10, 2.5).
  - 응답 DTO·DOM에 UUID·Only-me 제목이 없다(1.9, 2.6).
- 영향받는 기존 spec -- expected: 무변경 통과.
  - 응답이 없는 사안의 S-11·공식 읽기 JSON은 엔트리 7 그대로다. 결과 중계가 있는 사안에서 S-11 읽기에 `review_evidence_candidates`가 생길 수 있다(Topic-members 자료가 있을 때).
  - 구현자는 `[E7]` spec에서 S-11 최상위 키 집합 단정을 grep한다. 자료가 있는 사안의 최상위 키 단정이 있으면 멈추고 보고한다(단정을 고치지 않음).
- 라이선스 deny와 NOTICE diff -- expected: exit 0(새 의존성 없음)
- `git diff --stat <baseline> -- crates/domain/tests/golden/` -- expected: 새 파일 4개만, 수정 없음

**Manual checks (if no CLI):**

- 응답 batch를 테스트 출력으로 열어 확인한다:
  - 표시 없음: expected가 정확히 [사안 `facts.version`, 중계 `state.version`(, 근거 자료 stream)]이고 공식 stream이 없는가
  - 표시 있음: `[E3]`과 같은 순서인가
  - `topic_guard`가 `None`인가
  - 본문 쓰기가 2–4인가
- 코드 리뷰로 확인한다:
  - 응답 명령·S-11·S-02 읽기가 `OfficialContentService::official_content`를 부르지 않는가
  - `client_review_for`·`client_review_line`이 시계·결정·표명·공식 상태를 입력으로 받지 않는가
  - `services/attention`이 바뀌지 않았는가

## Plan Checkpoint — 설계 요약과 사용자 결정 기본값

**설계 요약:**

- 구성원은 S-11 결과 중계 li 안에서 고객의 명시적 검토 응답을 기록한다. 결과는 수용·조건부 수용(조건)·미수용·변경 요청이고, 원문·진술자·채널·말한 날짜를 남기며 Topic-members 자료의 현재 버전 하나를 근거로 고를 수 있다.
- 기록은 엔트리 1 중계 stream의 `ClientReviewRecorded` 하나다. 결과 중계 번호와 그 공식 버전에 매인다. 같은 중계의 새 응답은 현재 응답을 명시적으로 대체하고(고객의 이후 응답 / 기록자 본인 정정), 이력은 남는다.
- 표시 없는 응답은 [사안, 중계(, 근거 자료)]만 선언하고 팀 상태를 바꾸지 않는다. 미수용·변경 요청에 `[E3]` 표시를 하면 새 원인 `ClientReviewRecorded`로 같은 batch에서 맥락이 전진하고 재논의가 열린다.
- S-02 공식 뷰와 S-11은 팀 합의 줄과 따로 `Client review: the client accepted official version {M} …`을 보인다. 재공식화 뒤에는 `Client accepted past official version {V} … — the current official version {M} has not been reviewed by the client.`를 보인다. 무응답·합의·공식화·중계에서 수용을 추론하지 않는다.

**USER-DECISION DEFAULTS** (D1–D8 밖의 설계 선택이다. 기본값을 먼저 적었다. 승인이 없으면 기본값으로 진행한다):

1. 중계당 응답 수 — 기본값: 여러 번 기록할 수 있다. 중계마다 현재 응답은 하나이고, 이전 응답은 대체 표지와 함께 이력으로 남는다. 대안: 중계당 하나(고객이 다시 말하면 재중계를 기록해야 함).
2. 대체 방식과 정정 — 기본값: 같은 중계의 새 응답은 현재 응답 번호를 `replaces`로 명시해야 한다(낡은 화면은 `Conflict`). 종류는 "고객의 이후 응답"(누구나)과 "기록 정정"(기록자 본인, 이유 필수, D6 원칙)이다. 대안: 정정 없음(이후 응답만, 정정은 deferred) / `[E5]`식 별도 `ClientReviewCorrected` 이벤트와 문안 버전.
3. 응답 결과와 고정 표지 — 기본값: `Client accepted official version {N}` / `… with conditions` / `Client did not accept official version {N}` / `Client requested changes to official version {N}`. 합친 "agreed" 배지는 없다. 대안: 사용자가 고친 문구.
4. 조건부 수용의 조건 — 기본값: 조건부면 조건 텍스트 필수(≤2000자, 줄바꿈 허용), 다른 결과에는 조건 금지. 대안: 조건 선택 입력.
5. 근거 자료 — 기본값: 선택이고 하나다. 사안 구성원 모두가 보는(Topic members) 이 사안 자료의 현재 버전만 받고, 철회·접근 상실·미확인 추출은 제외한다. Only-me(본인 것 포함)·다른 사안·무작위는 같은 거부 문구다. 대안: 여러 개 / 본인 Only-me 허용(다른 구성원에게 제목 비공개 처리 필요).
6. 근거 버전 — 기본값: 현재 버전만 받고 그 자료 stream을 선언한다. 나중의 개정·철회는 읽기에서 `now v{c}`·`withdrawn` 표시로 보인다. 대안: 과거 버전 인용 허용.
7. 공식 상태와의 경합 — 기본값: 표시 없는 응답은 공식 stream을 선언하지 않는다. 재공식화 뒤에도 과거 중계에 응답을 기록할 수 있고, 화면이 과거 버전으로 표시한다. 대안: 현재 공식 버전 중계에만 기록 허용(공식 stream 선언).
8. 날짜 규칙 — 기본값: 말한 날짜 ≥ 그 중계 날짜, ≤ 기록일 + 1일(엔트리 1 허용 오차). 대안: 중계 날짜 하한 없음.
9. 변경 요청·미수용의 맥락 변경 — 기본값: 미수용·변경 요청에만 `[E3]` 표시 입력을 받는다. 표시하면 새 원인 `ChangeCauseKind::ClientReviewRecorded`·`ChangeTarget::ClientReview`로 같은 batch에서 전진하고 `react`를 받는다. 표시가 없으면 아무것도 열지 않는다. 대안: `[E3]` 원인 kind 재사용 + 새 target만 / 표시 없음(별도 `[E4]` 의견 진술로 기록하게 안내).
10. 응답과 재논의의 상호작용 — 기본값: 수용은 열린 재논의를 닫지 않는다. 정정·이후 응답은 이전 표시로 전진한 맥락·열린 재논의를 되돌리지 않는다. 표시한 응답의 정정은 다시 전진하지 않는다(새 응답이 직접 표시할 때만 전진). 대안: `[E5]`처럼 표시한 응답의 정정·대체가 다시 전진.
11. 결과 중계에 대한 무응답 기록 — 기본값: 만들지 않는다. 응답이 없으면 `No client response recorded`가 정확한 상태다. 대안: `ResultNoResponseRecorded`(확인 날짜·이유, 수용 아님 표지).
12. 버전별 고객 검토 상태 — 기본값: 그 공식 버전에 매인 현재 응답 가운데 말한 날짜가 가장 늦은 것(동률이면 응답 번호가 큰 것)이다. 대안: 응답 번호가 가장 큰 것(기록 순서).
13. 고객 검토 줄 — 기본값: 현재 버전 응답이 있으면 그 결과 문구를 쓴다(재논의 중이면 한 문장을 더함). 없으면 엔트리 7 문구에 과거 버전 응답 문장(`… past official version {V} … — the current official version {M} has not been reviewed by the client.`)을 붙인다. 응답이 없으면 엔트리 7 문구 그대로다. 대안: 과거 버전 문장 생략.
14. 누가 기록하나 — 기본값: 관련 여부와 무관하게 현재 사안 구성원 누구나(D4)이고 기록자 handle이 보인다. 대안: 관련 구성원만 / 사안 소유자만.
15. S-11 배치 — 기본값: 각 결과 중계 li 안에 현재 응답 줄 → 응답 목록(오름차순) → 닫힌 응답 폼. 대안: 별도 `section#client-reviews`.
16. 기본 선택 — 기본값: `Client's response`·대체 종류에 기본값이 없다(`Choose explicitly`). 대안: 없음(침묵 ≠ 수용 원칙상 비권장).
17. 알림·attention — 기본값: 기존 `client_relay` SSE만 쓴다(표시하면 `[E3]`처럼 `Topic`·`Agreement`·`Execution`도 냄). attention 항목은 엔트리 9가 만든다. 대안: 이 엔트리에서 관련 구성원 attention 항목.
18. S-11 live — 기본값: `[E3]` 종류에 `Material`을 더한다(근거 후보, 300 ms debounce). 대안: 근거 후보는 Reload 때만 갱신.
19. 결과 DTO — 기본값: `{review, result_relay, official_version, context_topic_version?, cursor}`. 대안: `outcome`까지 싣기.
20. 화면 문구 — 기본값: Design Notes의 영어 문구 전부(도움말·표지·줄·대체·근거·S-09·Recovery·결과·오류). 대안: 사용자가 고친 문구(실제 고객 자료 반영 전 재확인 — envelope Decision).
21. golden — 기본값: 새 4개(수용, 조건부+근거+정정, 변경 요청+이후 응답+표시, 새 원인 전진). 대안: 3개(전진을 기존 e2e·round-trip로만 고정).
22. e2e 범위 — 기본값: 3개 시나리오(수용 바인딩·비추론·과거 버전 / 미수용·변경 요청·정정·거부 / 응답 유실), 3개 계정 + 바깥 사안 1개. 엔트리 7 반영 뒤 수 +1 spec·`existing` +1·stack당 +3 test(예상 47·46·122). 재논의는 `[E3]` 결정 표시 고객 답(시나리오 1)과 표시한 변경 요청 응답(시나리오 2)으로 연다. 대안: 2개 시나리오(+2 test).

## Auto Run Result

- 결과: built. 2026-11-07.
- 게이트(전부 통과, 첫 실행): fmt, clippy(+s3/extract), workspace_test 2143 passed, local_blob, s3_blob, extraction, pg_ignored, conformance(memory/PG/Turso), xtask_verify, wasm_build, wasm_clippy, license, e2e_pg 122 passed, e2e_turso 122 passed.
- 리뷰: gpt-6.1-sol 리뷰어 1회, medium 1건(대체 대상 응답 번호를 첫 입력부터 고정하지 않음)과 low 1건(SSR 비추론 단정이 닫힌 폼 전체를 제외)을 패치하고 회귀를 추가했다.
- 새 golden 4개(기존 golden 변경 없음, 커널 변경 없음), 새 이벤트 1종(`ClientReviewRecorded`, 중첩 arm), 새 원인 쌍 `ClientReviewRecorded`/`ClientReview`, 마이그레이션 없음. 웹 dev-dependency에 기존 전이 crate `dioxus-html`(serialize)을 추가했다(실제 폼 이벤트 테스트용, 운영 의존성 변화 없음).
- 계획 정정(승인): canonical은 None을 생략하고 serde는 null을 쓴다(커널 불변). 재논의 열림과 표시 없는 응답의 경합은 충돌한다.
