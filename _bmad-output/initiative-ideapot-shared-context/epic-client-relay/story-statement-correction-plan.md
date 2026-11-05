---
title: '고객 진술 정정과 고객의 이후 진술'
type: 'feature'
ticket: '5'
created: '2026-11-04'
status: 'built'
baseline_revision: '98a6c13e6e82bfac146eceec5263b94cec7c3625'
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
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-facilitation-depth/story-attention-list-plan.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-officialization-and-impact/story-reconsideration-plan.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/architecture-ideapot-shared-context/architecture-ideapot-shared-context.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md'
warnings: ['oversized']
deferred: []
---

<intent-contract>

## Intent

**Problem:** 엔트리 1·3·4 뒤에도 고객 진술은 한 번 기록되면 고칠 길이 없다. 기록자가 고객 말을 잘못 옮겨 적었을 때(전사 오류)와 고객이 뒤에 다르게 말했을 때를 구분해 남길 수 없다. 그래서 잘못 옮긴 문안이 그대로 맥락 변경(엔트리 3)의 근거로 남고, 그 진술을 해석한 주장(엔트리 4)의 작성자는 해석 대상이 바뀐 사실을 알 수 없다. AD-7의 출처 신뢰("어느 문안을 누가 왜 바꿨나")와 CAP-25를 만족하지 못한다. D6(사용자 승인 2026-11-04, 기본안 A)는 다음을 정했다:
- 삭제·덮어쓰기는 없다.
- 전사 오류는 기록자 본인만 이유를 붙여 정정한다(`ClientStatementCorrected`). 이전 문안은 과거 버전으로 남는다.
- 고객이 뒤에 다르게 말한 것은 이전 진술을 대체하는 새 진술이다.
- 맥락을 바꾼 진술이나 해석 주장에 인용된 진술이 정정·대체되면 같은 원인으로 맥락이 전진하고, 인용 주장 작성자에게 재검토 표시가 간다.

**Approach:** 중계 stream에 두 가지를 더한다.
- 정정: 새 nested 이벤트 `ClientRelayEvent::ClientStatementCorrected`[P5]. 진술 문안 버전(`version`, 기록 = 1)을 1 올리고, 원문·진술자·채널·말한 날짜 전체의 새 문안과 정정 이유·정정자를 싣는다. 명령 `correct_client_statement`[P5]는 그 진술의 기록자인 현재 구성원만 받는다.
- 대체: `ClientStatementRecorded`[E1]에 기본값 있는 선택 필드 `supersedes: Option<u64>`[P5](대체되는 진술 번호)를 더한다. 명령 `supersede_client_statement`[P5]는 현재 구성원 누구나 받는다(D4). 새 진술은 대체되는 진술과 같은 종류(같은 질문의 답, 또는 의견)다.

정정·대체된 진술이 "맥락과 관련된" 진술이면 **같은 batch**에서 다음을 commit한다. 맥락과 관련된 진술이란 이미 사안 맥락을 전진시킨 진술이거나, 현재 해석 주장이 인용한 진술이다. 대체하는 새 진술 자체에 [E3] 표시가 있어도 같다.
- [E3]의 원인 `ChangeCauseKind::ClientStatementRecorded`·`ChangeTarget::ClientStatement { id }`를 쓴 `TopicContextAdvanced`. 원인 event는 정정·대체 이벤트다.
- `reconsideration::react`가 돌려주는 **모든** expected와 이벤트.

재검토 표시는 claim 이벤트가 아니라 읽기 계산이다. `claim_review_need`에 새 사유 `CitedClientStatementChanged`[P5]를 더한다. 이 사유는 S-02 주장 표시와 4.7 attention `claim_review_items`(인용 주장 작성자에게만)를 같은 정의로 먹인다. S-11·S-09는 현재/과거 문안, 정정 이유·주체, 대체 표지를 구분해 보인다. 조용히 바뀌는 문안은 없다.

## Boundaries & Constraints

**Always:**

- 이름 표기:
  - `[E1]`: 엔트리 1이 작업 트리에 구현한 이름이다(커밋 전이지만 최종). 근거 파일은 `crates/{domain,application,wire,web}/src/**/client_relay.rs`, `e2e/support.ts`의 client relay 절이다.
  - `[E2]`: 엔트리 2 계획(`story-ports-consolidation-plan.md`)의 `TopicCommandPorts`·`crate::command::topic_command_ports()`다. 계획에만 있다(plan-only). 엔트리 2가 끝나지 않았으면 `ClientRelayPorts`[E1]를 쓰고 새 ports struct는 만들지 않는다.
  - `[E3]`: 엔트리 3 계획(`story-context-changing-statement-plan.md`, 승인·미구현)에만 있는 이름이다(plan-only). 그 계획을 계약으로 삼는다.
  - `[E4]`: 엔트리 4 계획(`story-opinion-and-team-interpretation-plan.md`, 승인·미구현)에만 있는 이름이다(plan-only). 그 계획을 계약으로 삼는다.
  - `[P5]`: 이 계획이 새로 만드는 이름이다(plan-only).
  - 구현된 [E2]·[E3]·[E4] 이름이 계획과 다르면 실제 이름을 따르고 Plan Change Log에 적는다.
  - 표시가 없는 이름: HEAD(`e27cfa9`)와 작업 트리 코드에 있다.
- 승인된 결정은 그대로 구현한다.
  - D6-A: 삭제·덮어쓰기 명령이 없다. 정정은 기록자 본인만, 이유와 함께 한다. 대체는 새 진술이다.
  - D2: 모든 현재 구성원이 같은 JSON을 받는다(`read_at_micros`만 다름). 보는 사람마다 다른 필드는 없다. 비구성원은 없는 사안과 같은 `not found`다. 진술·정정 이유는 AI 맥락 조립에 넣지 않는다.
  - D4: 대체(새 진술 기록)는 현재 구성원 누구나 한다.
  - D5: AI 추론은 없다. 맥락 전진 여부는 아래 규칙으로만 정한다.
  - D8: 재검토 표시는 claim 이벤트가 아니라 `claim_review_need` 읽기 계산이다.
  - 고객 진술·팀 해석·고객 수용은 섞지 않는다. 정정·대체는 주장·불변 조건·결정을 바꾸지 않는다.
- 진술 버전(domain `crates/domain/src/client_relay.rs`[E1]):
  - `StatementRecord`[E1]에 필드를 더한다:
    - `version: u64`: 기록 = 1, 정정마다 +1
    - `current: ClientWording`[P5]: 현재 문안 `{ quote, speaker: ContentRef, channel, source_time_micros }`
    - `corrections: Vec<CorrectionRecord { event_id, corrected: ClientStatementCorrected }>`[P5]: version 오름차순
    - `superseded_by: Option<u64>`
    - `recorded`는 처음 기록 이벤트(문안 v1) 그대로다.
  - [E4] `ClientStatementCitation.version`과 `cite_statements` 4단계("version ≠ 현재 버전 → `Conflict`")의 현재 버전은 `StatementRecord.version`이다.
- 정정 이벤트 `ClientStatementCorrected { statement, statement_id, topic_id, topic_version /*판정 snapshot 사안 버전*/, version /*새 문안 버전 ≥ 2*/, quote, speaker, channel, source_time_micros, reason: ContentRef, corrected_by: Uuid }`[P5]:
  - canonical은 필드 이름순 map에 `event_type: "ClientStatementCorrected"`를 더한다.
  - `ClientRelayEvent`의 세 번째 arm이다. `topic_id()`·canonical arm을 둔다. serde는 externally tagged다.
  - `corrected_by`는 지금 언제나 기록자와 같지만, AD-7 귀속 사실로 따로 싣는다.
- 대체 필드 `ClientStatementRecorded.supersedes: Option<u64>`[P5]:
  - `#[serde(default, skip_serializing_if = "Option::is_none")]`, canonical은 `enc.field("supersedes", &self.supersedes)`(이름순 자리)다.
  - `None`은 absent다(`Option::is_absent`). 그래서 엔트리 1·3·4 golden과 기존 ledger 바이트는 그대로다.
- `evolve`[E1] 규칙. 어긋나면 `OutOfOrder`이고 상태는 그대로다.
  - 정정: 같은 사안, 있는 번호, `statement_id` 일치, `version == 현재 + 1`. `current`를 바꾸고 `corrections`에 더한다.
  - 대체 기록: `supersedes = Some(n)`이면 다음을 모두 만족해야 한다:
    - n이 새 번호보다 작다.
    - n이 있고 아직 대체되지 않았다.
    - kind가 같다(`Answer{q}`면 같은 q, `Opinion`이면 `Opinion`).
    - 그러면 n의 `superseded_by = Some(새 번호)`다. 대체 사슬은 갈라지지 않는 선형이다.
- 정정 판정:
  - `pub fn authorize_correction(facts, state, topic_id, statement: u64, principal) -> Result<&StatementRecord, ClientRelayError>`[P5] 순서:
    1. `NotMember`
    2. `NoSuchStatement`(없는 번호, 다른 사안)
    3. `NotRecorder`(`recorded.recorder ≠ principal`)
  - `pub fn decide_correct(facts, state, CorrectClientStatement { topic_id, statement, version /*화면의 버전*/, corrected_by, quote, speaker, channel, source_time_micros, reason, recorded_at_micros }) -> Result<ClientStatementCorrected, ClientRelayError>`[P5] 순서:
    1. `authorize_correction` 3단계
    2. `SaidAfterRecording`(엔트리 1 +1일 규칙)
    3. `version ≠ 현재` → `Conflict`
    4. `InvalidContentReference`(세 ref 중 version 0)
    5. `checked_add` 넘침 → `Conflict`
  - 대체된 진술도 정정할 수 있다(전사 오류는 여전히 오류). kind·질문 번호·[E3] `changes`는 정정으로 바뀌지 않는다.
- 대체 판정 `pub fn decide_supersede(facts, state, context: &ClientContextFacts[E3], SupersedeClientStatement { topic_id, statement_id, recorder, supersedes: u64, quote, speaker, channel, source_time_micros, recorded_at_micros, changes: Vec<ClientContextMark>[E3] }) -> Result<ClientStatementRecorded, ClientRelayError>`[P5]. 순서:
  1. `NotMember`
  2. `NoSuchStatement`
  3. `AlreadySuperseded`
  4. `SaidAfterRecording`
  5. [E3] `TooManyContextTargets`
  6. `DuplicateContextTarget`
  7. `NoSuchContextTarget`
  8. `Conflict`
  9. `InvalidContentReference`
  10. 번호

  결과의 kind는 대체되는 진술의 kind다. `changes` 정규화는 [E3] 규칙이다. [E3]·[E4] decide와 공통 비공개 단계를 같이 쓰고, 기존 판정 순서·결과는 바꾸지 않는다.
- 새 `ClientRelayError`[P5]와 Display:
  - `NoSuchStatement`: `There is no such client statement in this topic.`
  - `NotRecorder`: `Only the member who recorded this client statement can correct it.`
  - `AlreadySuperseded`: `This client statement was already superseded. Record what the client said later against the latest statement.`
- 맥락 관련성과 원인(domain 순수):
  - `ClientRevisionFacts { advanced: bool, citing_claims: Vec<(Uuid /*claim_id*/, u64 /*claim stream version*/)> }`[P5]. application이 판정 snapshot s1 하나에서 만든다.
    - `advanced`: 사안 stream에 `cause.kind == ClientStatementRecorded && cause.target == ClientStatement { id: 그 진술 id }`인 `TopicContextAdvanced`가 있다. 표시한 기록·이전 정정·전진한 대체가 모두 여기에 든다.
    - `citing_claims`: 같은 s1 workbench `Fold`에서 현재 `interprets`[E4]에 그 진술 id가 있는 이 사안 주장이다. 기록 순서이고 `Fold::versions`를 쓴다.
  - `pub fn revision_advances(facts: &ClientRevisionFacts) -> bool { facts.advanced || !facts.citing_claims.is_empty() }`[P5]
  - `pub fn revision_cause(event_id: Uuid, statement_id: Uuid) -> ChangeCause`[P5] = `{ kind: ClientStatementRecorded, target: ClientStatement { id: statement_id }, event_id }`
    - 정정: target = 정정된 진술 id, event = 정정 event id
    - 대체: target = **새** 진술 id, event = 새 진술 event id
    - 그래서 새 진술의 [E3] `context_cause`와 같은 원인이 된다. 한 원천 event에 carrier는 하나다(`causes_since`의 "원천 하나에 직접 kind 하나" 규칙).
  - 새 `ChangeCauseKind`·`ChangeTarget`·`valid_context_change` arm은 없다.
- 정정 명령 `pub async fn correct_client_statement(ports: &TopicCommandPorts[E2], principal, CorrectClientStatementRequest { topic_id, command_id, statement: u64, version: u64, quote, speaker, channel, source_time_micros, reason }) -> Result<ClientCorrectionReceipt, WorkbenchError>`[P5]. `observe::command("client_relay", "CorrectClientStatement", ..)`로 감싼다. 순서:
  1. `person`(`NOT_HUMAN`[E1])
  2. 순수 입력 검증. port 호출 0이고 문구는 그대로 `Invalid`다:
     - `block(quote, 4000, QUOTE_MESSAGES)`, `line(speaker, 120, SPEAKER_MESSAGES)`, `block(reason, 1000, REASON_MESSAGES[P5])`([E1] `client_relay::block`/`line`: trim **전** 원문 제어 문자 검사)
     - 자정 날짜 검사
     - `statement == 0 || version == 0` → `NoSuchStatement` 문구
  3. key, digest
  4. `member_snapshot`
  5. `fold_client_relay`
  6. `authorize_correction`: 허가. 기록자는 바뀌지 않는 사실이다.
  7. **여기서** `replayed`
  8. `now`
  9. id: quote ref → speaker ref → reason ref → event id
  10. `decide_correct`
  11. `ClientRevisionFacts`(같은 s1)
  12. `revision_advances`면 반응
  13. commit
  - `REASON_MESSAGES` = `["Give the reason for the correction.", "Remove control characters from the reason.", "Keep the reason to 1000 characters or fewer."]`
  - digest `b"client-correction-v1"` ‖ topic 16B ‖ u64 BE statement ‖ u64 BE version ‖ lp(trim quote) ‖ lp(trim speaker) ‖ u8 채널 ‖ i64 BE `source_time_micros` ‖ lp(trim reason). 같은 key에 다른 digest가 오면 `Conflict`다.
  - receipt `ClientCorrectionReceipt { statement, version, context_topic_version: Option<u64>, cursor }`[P5]. 저장 receipt는 `{statement, version[, context_topic_version]}`이다.
- 대체 명령 `pub async fn supersede_client_statement(ports, principal, SupersedeClientStatementRequest { topic_id, command_id, supersedes: u64, quote, speaker, channel, source_time_micros, changes: Vec<ClientContextMark> }) -> Result<ClientSupersessionReceipt, WorkbenchError>`[P5]. command type은 `SupersedeClientStatement`다. 순서:
  1. `person`
  2. 순수 검증: quote·speaker·날짜, `supersedes == 0` → `NoSuchStatement`, [E3] 표시 개수·중복·version 0
  3. key, digest
  4. `member_snapshot`
  5. `fold_client_relay` + [E3] `ClientContextFacts`
  6. **여기서** `replayed`. 구성원이 허가다(D4).
  7. `now`
  8. id: `statement_id` → quote ref → speaker ref → event id
  9. `decide_supersede`
  10. 대체되는 진술의 `ClientRevisionFacts`
  11. `changes.is_some() || revision_advances`면 반응
  12. commit
  - digest `b"client-supersede-v1"` ‖ topic ‖ u64 BE supersedes ‖ lp quote ‖ lp speaker ‖ u8 채널 ‖ i64 BE ‖ [E3] `client-answer-v2`와 같은 표시 인코딩(u64 BE 개수, 0개 포함)
  - receipt `ClientSupersessionReceipt { statement /*새 번호*/, supersedes, context_topic_version: Option<u64>, cursor }`[P5]
- 반응 batch([E3] 반응과 같은 모양, `topic_guard: None`, 두 번째 snapshot 없음):
  - 이벤트 순서: `[정정 또는 대체 기록(중계 stream), TopicContextAdvanced{cause: revision_cause(첫 event id, target id)}(사안 stream), …react 이벤트]`
  - `decide_advance_context`의 `material_id/version: None`이다.
  - `react`의 `topic_version: facts.version + 1`(checked_add, 넘치면 `Conflict`)이고 `causes: vec![그 원인]`이다. 반환된 **모든** expected와 이벤트를 그대로 넣는다.
  - expected(정확히 이 순서):
    1. 사안 `facts.version`
    2. 중계 `state.version`
    3. (대체만) [E3] 고른 주장 stream·결정 stream
    4. `citing_claims` 각 stream의 s1 버전(기록 순서, 이미 선언된 stream은 한 번만)
    5. `react` expected 전부
  - 반응이 없으면 expected는 정확히 [사안, 중계]이고 이벤트는 1개다. 사안 stream에는 쓰지 않는다.
  - header: 첫 이벤트 `causation_id` = command key이고 나머지는 첫 event id다. `correlation_id` = key, actor = principal, `recorded_at`은 모두 같은 `now`다.
  - `content_writes`: 정정 3개(quote·speaker·reason), 대체 2개
- 해석 주장 명령의 중계 stream 선언([E4] 기본값 9의 예고 이행, `services/workbench.rs` `handle_workbench`):
  - `RecordClaim`이 비지 않은 `interprets`를 받거나 `ReviewClaim`이 `Some(비지 않은 목록)`을 받으면, 같은 s1의 `client_relay_stream_id(topic)`을 `state.version`으로 `expected`에 넣는다.
  - `None`·`Some([])`·인용 없는 주장의 expected는 그대로다.
  - 이것으로 다음이 막힌다:
    - 인용 판정 뒤 정정이 끼어들어 낡은 버전이 조용히 저장되는 일
    - 정정이 "인용 없음"으로 판정돼 맥락이 전진하지 않는 일
- 원인 읽기([E3] `client_statement_source` 확장, `context_reason.rs`, 새 snapshot 0):
  - 반환형을 `ClientStatementSource<'a>`[P5]로 넓힌다. 공통 검사는 [E3]과 같다(kind·target, 보는 사람이 현재 구성원, header `event_id`·`stream_id`, 같은 사안).
    - `Recorded { recorded, record }`: `ClientStatementRecorded`, `statement_id == target`, `changes.is_some()`, `supersedes.is_none()`
    - `Superseding { recorded, superseded: &StatementRecord, record }`: `ClientStatementRecorded`, `statement_id == target`, `supersedes == Some(n)`, n이 carrier 앞에 있음
    - `Corrected { original: &ClientStatementRecorded, corrected: &ClientStatementCorrected, record }`: `ClientStatementCorrected`, `statement_id == target`, 앞선 기록이 있음
  - 원인 문장(S-07·S-08·attention C1/C4·5.8 재논의 원인 목록). 원문·이유는 싣지 않는다:
    - Recorded: [E3] 그대로
    - Superseding: `Client statement {n} recorded by {recorder}, which supersedes client statement {s}, changed the existing context at Topic v{t}.`
    - Corrected: `Client statement {s} corrected by {corrector} to wording v{v} changed the existing context at Topic v{t}.`
  - `ai_impact::impacted_derivatives`의 [E3] `ClientStatement => false`는 그대로다.
- `claim_review_need` 새 사유(`crates/wire/src/workbench.rs`, 순수):
  - `ClientStatementCandidateWire`[E4]에 `superseded_by: Option<u64>`(skip if none)[P5]를 더한다. `version`은 현재 문안 버전이고 `source_time_micros`는 현재 문안 값이다.
  - `TopicWorkbenchWire::client_statement_head(statement: u64) -> u64`[P5]: `superseded_by`를 따라간 사슬 끝이다. 후보 수만큼만 따라간다(순환 방어).
  - `TopicWorkbenchWire::claim_cited_client_statement_changed(&ClaimWire) -> bool`[P5]. `claim.interprets`[E4]의 인용 c 하나라도 다음 중 하나이면 참이다:
    - 후보의 `version ≠ c.version`(인용 뒤 정정됨)
    - 후보가 대체됐고 `client_statement_head(c.statement)`가 이 주장의 인용 번호에 없음
  - `ClaimReviewNeedWire::CitedClientStatementChanged`[P5]를 끝에 더한다. `claim_review_need` 판정 순서의 맨 뒤라서, 기존 사유가 있는 주장의 사유는 바뀌지 않는다.
  - 해제는 작성자 검토로 한다. [E4] 검토 폼의 action 사상을 바꾼다. 웹은 선택 집합의 `{statement, 현재 version}`이 현재 인용 `{statement, version}`과 다를 때 `Some(오름차순)`을 보낸다(번호가 같아도 버전이 다르면 `Some`). 같으면 `None`이다.
- attention(`services/attention/items.rs` `claim_review_items`, 4.7):
  - 새 사유 문장 `A client statement your claim interprets was corrected or superseded.` 뒤 두 줄은 기존 그대로다.
  - `change` key: 이 주장의 현재 인용 진술 id에 대한 중계 stream의 마지막 정정(`ClientStatementCorrected.statement_id ∈ 인용`) 또는 대체(`ClientStatementRecorded.supersedes`가 인용 진술 번호)다. `(event_id, recorded_at)`를 쓴다. 없으면 기존 `recorded` fallback이다.
  - 링크는 `Open your claim`과, 그 event에 carrier가 있으면 `impact_anchor`의 S-09 링크다.
  - 작성자(`refs.current.contributor == viewer`)에게만 간다. 기존 규칙이다.
- S-11 읽기(`ClientRelayService::read_reflected`[E1], snapshot 1회 + 재확인 1회 그대로):
  - 답·의견[E4]의 `quote/speaker/channel/source_time_micros`는 **현재** 문안이다.
  - `corrections: Vec<ClientCorrectionWire>`[P5](skip if empty, version 오름차순): 정정마다 `{ version, reason, corrected_by /*member_name*/, corrected_at_micros, context_topic_version: Option<u64> /*skip if none*/, previous: ClientWordingWire { version, quote, speaker, channel, source_time_micros } }`
  - `superseded_by: Option<u64>`, `supersedes: Option<ClientSupersedesWire { statement, context_topic_version: Option<u64> }>`[P5]. 둘 다 skip if none.
  - `context_topic_version`은 그 event를 원인으로 하는 사안 carrier의 버전이다.
  - [E4] `ClientInterpretationWire`에 `cited_version: Option<u64>`(skip if none, 인용 버전 ≠ 현재일 때만)[P5]를 더한다.
  - 본문은 [E3] `CachedContent`로 ref마다 1회만 읽는다.
  - 정정·대체가 없는 진술의 JSON 키·값은 엔트리 1·3·4 그대로다.
- S-09(5.7 `impact.rs`, [E3] arm 확장):
  - `resolve`는 `ClientStatementSource`별로 원인 li를 만든다(Design Notes).
  - `ImpactClientStatementWire`[E3/E4]의 문안 필드는 carrier 시점 문안이다. 정정이면 그 정정 뒤 문안이다.
  - `revision: Option<ImpactClientRevisionWire>`(skip if none)[P5]를 싣는다: `Corrected { version, reason, corrected_by, corrected_at_micros, previous: ClientWordingWire }` / `Supersedes { statement, previous: ClientWordingWire /*대체 시점 문안*/ }`
  - `targets`: 정정이면 정정된 진술의 [E3] `changes`, 대체면 새 진술의 `changes`다. 없으면 빈 목록이다.
  - 주장 절은 원인 진술을 현재 인용한 주장이다. 정정이면 그 진술, 대체면 대체된 진술이다. 새 역할 `ImpactClaimRoleWire::InterpretsClientStatement`[P5]를 쓰고, 검토 상태는 기존 `ReviewNeeded`/`ReviewedSince` 규칙이다. impact 주장 사실에 현재 인용 id를 같은 fold에서 더한다.
- wire 요청·결과(`crates/wire/src/client_relay.rs`, 둘 다 `deny_unknown_fields`):
  - `CorrectClientStatementWire { command_id, topic_id, statement, version, quote, speaker, channel, source_time_micros, reason }`[P5]
  - `SupersedeClientStatementWire { command_id, topic_id, supersedes, quote, speaker, channel, source_time_micros, changes: Vec<ClientContextMarkWire>[E3] /*default, skip if empty*/ }`[P5]
  - `ClientCorrectionResultWire { statement, version, cursor, context_topic_version: Option<u64> /*skip*/ }`, `ClientSupersessionResultWire { statement, supersedes, cursor, context_topic_version: Option<u64> /*skip*/ }`[P5]
  - 새 `ChangeKind`·`NotificationDecision`은 없다. 정정 이벤트는 바깥 `DomainEvent::ClientRelay(_)` arm으로 구성원에게 `client_relay`다.
- UI(정확한 문구는 Design Notes):
  - S-11: 진술마다 현재 문안 표지·정정 이력(언제나 보임)·대체 표지와 서로 링크, 진술 li 안의 `Correct this record`·`Record what the client said later` 폼과 폼 밖 복구
  - S-02: 새 재검토 줄·S-11 링크, 인용 체크박스 이름의 버전·대체 꼬리, 검토 action 사상
  - S-09: 정정·대체 원인 문장과 블록
- live·성능:
  - S-11 live 종류는 [E3]/[E4] `[Topic, ClientRelay, Claim, Agreement]` 그대로다. S-02의 [E4] `ClientRelay` debounce도 그대로다.
  - 명령은 snapshot 1회와 순수 fold다. S-02·attention 읽기의 snapshot·본문 get 수는 그대로다(후보·사유는 이벤트 필드 계산).
- 명령 소유권(Added lessons):
  - 정정·대체 controller는 진술 번호 key의 새 `StatementItem`[P5]이 소유한다. 답 목록·의견 목록 안에서 live 갱신으로 unmount되지 않는다.
  - 폼 밖 `Recovery`[E1]가 보존된 **정확한** 요청을 다시 보낸다. 대체 성공으로 진술이 '대체됨'이 되어 폼이 숨어도 복구는 남는다.
  - live·Reload는 unknown 요청을 지우지 않는다. 확정된 Conflict만 Reload 뒤 command id를 새로 만든다.
- 세 backend(memory·PG·Turso)는 정정·대체·반응 batch·멱등·conflict·rollback·decode에서 같은 결과를 내야 하고, 공용 conformance `client_relay_correction`으로 고정한다. README의 S-11·S-02·S-09 절과 e2e 목록·수를 갱신한다.

**Never:**

- 진술을 지우거나 덮어쓰는 명령·이벤트, 기록 이벤트의 in-place 수정, 과거 문안을 숨기는 화면을 만들지 않는다.
- 기록자가 아닌 사람(사안 소유자·관련 구성원 포함)의 정정을 받지 않는다. 제거된 기록자의 정정도 받지 않는다.
- 정정으로 kind·질문 번호·[E3] `changes`를 바꾸지 않는다. 대체로 이전 진술의 문안을 바꾸지 않는다. 이미 대체된 진술은 다시 대체하지 않는다.
- 정정·대체로 주장(해석 포함)·불변 조건·결정을 검토·정정·변경하지 않는다. `ClaimReviewed`나 재검토용 claim 이벤트를 쓰지 않는다. `AlignmentInvalidated`·`PremiseChanged`·`ArtifactImpactRecorded`를 쓰지 않는다. 사안 전체 guard를 쓰지 않는다.
- 다음을 만들지 않는다: 새 `ChangeCauseKind`·`ChangeTarget`·`ChangeKind`·알림 종류·migration·projection 열·port 메서드·CLI 명령, 새 `#[allow(clippy::...)]`, `serde_json::Value`. 기존 shared helper(`text_block`·`one_line`·`required`)를 새 입력의 제어 문자 검사에 바로 쓰지 않는다.
- 맥락과 무관하고 인용되지 않은 진술의 정정·대체에서 사안 stream 쓰기·원인·재논의·정지를 만들지 않는다.
- 진술·정정 이유·과거 문안을 `ContextAssembler`·S-04 공유·attention 문장·원인 문장·SSE에 넣지 않는다.
- S-11·S-02·S-09·결과 DTO·DOM·SSE·오류 문구에 진술·이벤트·content·구성원·계정 UUID를 싣지 않는다(허용 집합은 [E3]/[E4] 그대로). S-11에 보는 사람 플래그를 만들지 않는다.
- 없는 번호·다른 사안 번호·0을 구별되는 응답으로 만들지 않는다. 모두 같은 `NoSuchStatement`다. 상태 의존 응답은 구성원 판정 뒤에만 나온다.
- 기존 golden hex, 엔트리 1·3·4 golden·digest·이벤트 바이트, 기존 e2e 단정·문구·DOM id를 바꾸지 않는다. 단, [E4] 동시성 단정 두 개는 Design Notes 계약대로 뒤집는다. 새 golden은 2개만 더한다.
- 이 엔트리 밖: 전달·무응답(6), 결과 검토 중계·수용(7·8), 맥락 변경 진술 전용 attention·S-02 중계 요약(9), 정정 권한 위임(D6-C), 기록 뒤 표시 변경.

## I/O & Edge-Case Matrix

| Scenario | Input / State | Expected Output / Behavior | Error Handling |
|----------|--------------|---------------------------|----------------|
| 인용된 진술 정정(공식·비가역 실행 있음) | 비관련 기록자 C의 답 s1(v1, 미표시)을 P(소유자)·Q(관찰자)가 인용. C가 원문·이유로 정정(`version:1`) | 한 batch `[Corrected{v2}, TopicContextAdvanced{ClientStatementRecorded, ClientStatement{s1 id}, event=정정 id}, ReconsiderationOpened, …정지]`. expected = [사안, 중계, P, Q, 공식, 실행]. receipt `{statement:1, version:2, context_topic_version:a+1}`. P·Q 작성자 `CitedClientStatementChanged`, S-09 정정 행 | 없음 |
| 표시한 진술 정정 | [E3] 표시로 전진한 s1, 인용 없음 | `advanced` = 참 → 같은 반응. expected는 [사안, 중계, react…](표시 대상 stream은 선언하지 않음) | 없음 |
| 무관한 진술 정정 | 미표시·미인용 s2 | `[Corrected]` 1개, expected 정확히 [사안, 중계], 사안 버전 그대로, receipt 키 `cursor, statement, version`, SSE `client_relay`만 | 없음 |
| 대체(관련) | 관련 구성원 B가 표시한 s1을 대체, 새 진술 미표시 | `[Recorded{s3, supersedes:1, kind=s1 kind}, TopicContextAdvanced{target s3 id, event=s3 id}, …react]`. s1 `superseded_by 3`. 인용 주장 작성자 사유 | 없음 |
| 대체(무관) | 미표시·미인용 s2를 대체, 새 진술 미표시 | 이벤트 1개, expected [사안, 중계], 사안 버전 그대로 | 없음 |
| 대체 + 자기 표시 | 무관한 s2를 대체하며 주장 A 표시 | [E3] 표시 batch와 같음(원인 target 새 진술), 선언에 A stream | 없음 |
| 기록자 아님 | 소유자가 C의 s1 정정 | 쓰기 0 | Invalid(`Only the member who recorded this client statement can correct it.`) |
| 제거된 기록자 | C가 구성원에서 제거된 뒤 정정 / 성공 요청 replay | 쓰기 0, replay 없음 | NotFound(`not found`) |
| 낡은 버전 | s1이 v2인데 `version:1` 새 command | 쓰기 0 | Conflict |
| 이미 대체됨 | s1 다시 대체 | 쓰기 0 | Invalid(`This client statement was already superseded. …`) |
| 없는 진술 | 999 / 0 / 다른 사안에만 있는 번호 | 모두 같은 응답, 쓰기 0 | Invalid(`There is no such client statement in this topic.`) |
| 제어 문자 | 이유·원문 끝 `\u{85}`, 진술자 `\u{7}` | port 호출 0, 쓰기 0 | Invalid(`Remove control characters from the reason.` 등) |
| 비구성원 | 비구성원·없는 사안 | 없는 사안과 같은 응답 | NotFound |
| 재시도 | 같은 command·같은 입력(성공 뒤 버전 2·대체됨 상태) / 같은 command·다른 입력 | 첫 receipt(버전·대체 판정보다 replay 먼저) / commit 없음 | 없음 / Conflict |
| 경합 | 정정 판정 뒤 인용 주장 P 검토 / 인용 주장 판정 뒤 정정 / 다른 중계 쓰기 | 하나만 commit | Conflict |
| 무관한 쓰기 | 무관한 정정 vs 인용 없는 주장 기록, 정정 vs 주장 B(비인용) 검토 | 둘 다 commit | 없음 |
| 재검토 해제 | P 작성자가 검토에서 s1을 현재 버전(v2)으로 다시 인용 | `ClaimReviewed.interprets: Some([s1 v2])`, P 사유 없음. Q는 남음 | 없음 |
| 사슬 | s1 → s3 → s5 대체, 주장이 s1·s5 인용 | 사유 없음(사슬 끝 인용). s1만 인용하면 사유 있음 | 없음 |
| 응답 유실 | 정정·대체 commit 성공, 응답 유실 | 보존 요청 복구 → 같은 receipt, 정정·진술 1개, 사안 전진 한 번 | 없음(`Outcome unknown…`) |
| 다른 사안 | 사안 A의 정정·대체 | 사안 B 읽기·알림·공식 무변화 | 없음 |
| 옛 데이터 | 엔트리 1·3·4 ledger·golden | 그대로 decode, `supersedes`·`corrections` 없음, version 1 | 없음 |

</intent-contract>

## Code Map

- `crates/domain/src/client_relay.rs`[E1]
  - `ClientStatementCorrected`·canonical·`ClientRelayEvent` arm·`topic_id()`
  - `ClientStatementRecorded.supersedes`
  - `ClientWording`·`CorrectionRecord`·`StatementRecord` 필드
  - `evolve` arm 2개
  - `authorize_correction`·`decide_correct`·`decide_supersede`·`ClientRevisionFacts`·`revision_advances`·`revision_cause`
  - 오류 3종 + Display
- domain literal(컴파일러): `src/access.rs` 알림 테스트 목록(정정 이벤트 추가), `tests/client_relay.rs`[E1](`supersedes: None`, `StatementRecord` 필드), [E3]/[E4] 테스트
- `crates/domain/tests/client_relay_correction.rs`(새). 새 golden 2개:
  - `golden/client_relay_statement_corrected.canonical.hex`
  - `golden/client_relay_statement_recorded_supersedes.canonical.hex`
- `crates/application/src/services/client_relay.rs`[E1]
  - 두 명령·요청·receipt·digest·`REASON_MESSAGES`·`revision_facts`, 반응 batch([E3] 일반화된 `Judged` 재사용)
  - 오류 매핑: `NoSuchStatement`·`NotRecorder`·`AlreadySuperseded`는 `Invalid`
  - S-11 읽기 필드
- `crates/application/src/services/context_reason.rs` -- `ClientStatementSource`, `valid_cause`·`resolve` 문장 2개
- `crates/application/src/services/impact.rs` -- `resolve` arm, `revision`, `InterpretsClientStatement` 역할, 주장 사실의 인용 id
- `crates/application/src/services/workbench.rs` -- [E4] 인용 arm의 중계 stream 선언, `client_statements`의 현재 버전·`superseded_by`
- `crates/application/src/services/attention/items.rs` -- `claim_review_items` 새 사유 arm·`change` 탐색
- `crates/application/src/lib.rs` -- 새 domain 타입·함수 re-export
- `crates/application/src/testkit/conformance/persistence.rs`(`mod client_relay_correction;`, [E4] `client_relay_interpretation` 다음 호출), `.../persistence/client_relay_correction.rs`(새)
- 리뷰로 확인할 `_ =>` 자리(컴파일러가 강제하지 않음):
  - `testkit/commit_memory.rs` 바깥 `ClientRelay(_)` arm
  - `ContextAssembler`의 `_ => continue`
  - attention `items.rs`
  - `premise::recorded_changes`
  - [E3] `answers_to`
- `crates/adapters/tests/event_wire.rs` -- 정정·대체 round-trip, payload 키 = canonical 키, variant match arm
- `crates/adapters/src/legacy_identity.rs` -- 테스트 `client_relay_references_do_not_acquire_legacy_rewrites`에 정정·`supersedes` payload 추가. 동작 코드(`event_wire`·`ledger_codec`·PG/Turso `topic_store`)는 바깥 `ClientRelay(_)` arm이라 무변경이다(확인만 한다).
- `crates/wire/src/client_relay.rs`, `crates/wire/src/workbench.rs`, `crates/wire/src/impact.rs`, `crates/wire/tests/envelope_round_trip.rs`
- `crates/web/src/client_relay.rs`[E1]
  - 서버 함수 `correct_client_statement`·`supersede_client_statement`, `impl Command` 2개
  - `StatementItem`, 표지·이력·폼·복구, 클라이언트 검증, 렌더 테스트
- `crates/web/src/workbench.rs` -- 재검토 줄·링크, 체크박스 이름 꼬리, 검토 action 사상([E4] 변경)
- `crates/web/src/impact.rs` -- 역할 문장·속성, 정정·대체 블록
- 테스트:
  - `crates/application/tests/client_relay_correction.rs`(새)
  - `crates/application/tests/attention.rs`(새 사유 행과 `exercised` 목록)
  - `crates/application/tests/notifications.rs`(정정·반응 batch 행)
  - `crates/application/tests/client_relay.rs`[E1] 본문 ref 수집 match(reason ref)
  - `crates/server/tests/client_relay_correction_access.rs`(새), `crates/server/src/sse/tests.rs`(이벤트 목록)
- `e2e/client-relay-correction.spec.ts`(새), `e2e/support.ts`(helper), `e2e/playwright.config.ts`(testMatch), `README.md`

## Tasks & Acceptance

**Execution:**

- [ ] domain -- 이벤트·필드·상태·판정·원인. 결정 표 테스트(`client_relay_correction.rs`):
  - golden 새 2개:
    - 정정: 엔트리 1 답 golden 값 + `version 2`, ref 3개, `corrected_by id(4)`
    - 대체: 답 golden + `statement 2, supersedes Some(1)`
    - `supersedes: None`인 값이 엔트리 1 hex와 같음을 `include_str!`(읽기만)로 단정한다. `regen_or_assert`는 새 파일에만 쓴다.
  - serde 모양: 정정 arm 키 = canonical 키, `supersedes` 없음 ↔ 키 없음
  - `evolve`: 버전 연속(v3 건너뜀 `OutOfOrder`), id 불일치, 대체 kind·질문 불일치, 이중 대체, 자기·뒤 번호 대체가 모두 `OutOfOrder`다. 사슬 `superseded_by`
  - `authorize_correction`·`decide_correct` 순서. 대체된 진술 정정 허용, +1일 경계
  - `decide_supersede` 10단계 순서. 의견의 대체 = 의견, 답의 대체 = 같은 질문 답
  - `revision_advances` 4조합, `revision_cause` target·event
  - [E4] `cite_statements`: 정정 뒤 v1 `Conflict`, v2 통과
- [ ] application·persistence -- 두 명령, 반응, 주장 arm 선언, 원인 읽기, S-09, S-11·S-02 읽기, attention. conformance `client_relay_correction`:
  - 고정 TOPIC `Uuid::from_u128(0x6A500)`, `owner`·`second_principal`
  - raw seed: `TopicOpened`, second 구성원, owner 관련, `DecisionProposed`, owner Agree, `DecisionOfficialized`, 비가역 실행 등록
  - second 질문·답 s1(미표시) → owner `RecordClaim{interprets:[{1,1}]}`. 그 batch의 expected에 중계 stream(state 버전)이 있다.
  - owner 정정 → `Invalid`(NotRecorder), 쓰기 0
  - second 정정(고정 ids·clock):
    - 중계 `load_events` = [Posed, Recorded, Corrected]의 필드 전부
    - 사안 마지막 = `TopicContextAdvanced{revision_cause}`(causation = 정정 id)
    - 공식 `ReconsiderationOpened`, 실행 판단 요청
    - receipt
  - replay, 다른 입력 `Conflict`, `version:1` 새 command `Conflict`
  - second s2 답·정정(무관): 사안·공식·실행 stream 버전 불변, expected 정확히 [사안, 중계]
  - owner가 s1 대체 → s3 `supersedes 1`, 상속 전진(target s3). 다시 대체 → `Invalid`
  - 경합:
    - snapshot을 고정한 뒤 raw `ClaimReviewed`(P 인용 해제) → 정정 `Conflict`
    - snapshot을 고정한 뒤 raw 중계 쓰기 → 인용 주장 `Conflict`
  - commit fault 모든 단계에서 rollback, 같은 batch 재시도가 같은 receipt
  - owner의 `WorkbenchService` 읽기에서 P `claim_review_need` = `CitedClientStatementChanged`, second에게 같은 `client_statements`
  - S-11 JSON이 owner·second에게 같다.
- [ ] tests(application `client_relay_correction.rs`, memory):
  - I/O 표 전 행
  - batch 고정: expected 목록·순서, guard 없음, 이벤트·stream·causation, `content_writes` 3/2
  - [E3] `assert_causes_open_reconsideration` 사본을 반응 테스트 끝에 적용
  - 순수 검증 port 호출 0(호출 기록 reader). `\u{85}`·`\u{7}`가 trim helper를 통과하지 못한다(원문 사전 검사).
  - 응답 동등: 999 == 다른 사안 번호 == 0. 비구성원 == 없는 사안
  - replay 권한: 제거 뒤 `NotFound`. 성공 뒤 같은 요청은 버전·대체 판정보다 replay가 먼저다.
  - 동시성(`hold_next_commit_at`): 정정 vs P 검토 `Conflict`, 인용 주장 vs 정정 `Conflict`, 무관한 정정 vs 비인용 주장 검토는 둘 다 성공
  - 원인 문장:
    - S-07 사유·S-08 `reasons`·5.8 원인 li가 같은 문장이다.
    - 위조 carrier(다른 stream·id 불일치·`supersedes`/`changes` 없음·앞선 기록 없음)는 일반 문장·`Unverified`다.
    - 제거된 viewer는 일반 문장이다.
    - AI 산출물 stale 0
  - S-09: 정정·대체 행 kind·문장·`revision`·주장 역할·검토 상태(검토 뒤 `ReviewedSince`), UUID ⊆ 5.7 허용 집합
  - S-11: 현재 문안·`corrections`·`supersedes`/`superseded_by`·`cited_version`. 구성원 간 동일, snapshot 1 + 재확인 1, 같은 ref 본문 get 1회
  - S-02: 후보 버전·`superseded_by`, 사유 4종 표(정정·대체 사슬 끝 없음/있음·다른 사유 우선), 검토 해제
  - `attention.rs`: 작성자만 `claim_review_needed`, 새 문장·S-09 링크, 비작성자 없음, `exercised` 목록에 새 사유
  - `notifications.rs`: 정정 = 구성원 `ClientRelay`, 반응 batch = `Topic`·`Agreement`·`Execution`, 비구성원 `None`
- [ ] adapters·server:
  - `event_wire`·`legacy_identity` 테스트, SSE 이벤트 목록
  - `client_relay_correction_access.rs`. 계정: 소유자·관련 A, 관련 B, 비관련 기록자 C, 비구성원 E.
    - C의 정정 결과 키는 `context_topic_version?, cursor, statement, version`이다.
    - A의 C 진술 정정 문구에 UUID가 없다.
    - E 응답 == 무작위 사안 응답
    - A·B·C S-11 JSON은 `read_at_micros` 외 같다. UUID ⊆ [E3]/[E4] 허용 집합
    - 제거된 C의 replay `not found`
- [ ] wire·web:
  - DTO·enum·키 집합 테스트, envelope round-trip, `claim_cited_client_statement_changed` 단위 표(순환 방어 포함)
  - 서버 함수, `StatementItem`·표지·이력·폼·복구, S-02 줄·링크·이름·사상, S-09 블록·역할
  - 렌더 테스트(`dioxus_ssr`):
    - 정정 없음 = 엔트리 1·3·4 DOM 그대로
    - 정정 li 순서·문구
    - 대체 양방향 링크, 대체된 진술의 later 폼 없음
    - 정정 폼 도움말의 기록자 이름
    - unknown 뒤 Recovery만 보이고 대체됨이 되어도 남음, Reload는 보존, Conflict만 잊음
    - `article` 없음
  - 클라이언트 검증: 현재 문안과 같으면 `Nothing to correct: change the client's words, who said it, the channel or the date.`, 요청 0. 이유 빈칸·제어 문자는 서버와 같은 문구
- [ ] e2e·README -- Verification의 spec 3 시나리오, `support.ts` helper, config 등록, README S-11·S-02·S-09 절·목록·수

**Acceptance Criteria:**

- Given 공식 v1·비가역 실행이 있는 사안과 두 해석 주장이 인용한 고객 답, when 그 답의 기록자가 S-11에서 이유를 붙여 정정하면, then 같은 commit에서 다음이 일어나고 세 구성원 화면이 새로고침 없이 보인다:
  - 사안이 +1 전진한다.
  - 재논의 1이 정정 원인 문장으로 열린다.
  - 실행이 정지된다.
  - S-11에 현재 문안(v2)·`Corrected` 표지·이전 문안(v1)·이유·정정자가 보인다.
  - S-09에 정정 행과 두 해석 주장(`Review needed`)이 보인다.
  - 두 주장 작성자에게만 S-02 재검토 줄과 attention `claim_review_needed`가 간다.
- Given 같은 답, when 기록자가 아닌 구성원이 정정하면, then 쓰기 없이 `Only the member who recorded this client statement can correct it.`로 거부된다.
- Given 맥락과 무관하고 인용되지 않은 진술, when 정정하거나 대체하면, then 사안 버전·S-09·공식 상태가 그대로이고 SSE 종류는 `client_relay`뿐이다.
- Given 표시한 답, when 다른 구성원이 고객의 이후 진술로 대체하면, then 이전 진술은 '대체됨' 표지와 링크로 남고, 새 진술이 같은 질문 아래 보이며, 같은 commit에서 맥락이 전진한다.
- Given 재검토 표시가 붙은 주장, when 작성자가 검토에서 현재 버전으로 다시 인용하면, then 그 주장의 표시만 사라진다.
- Given 정정·대체의 응답 유실, when Reload 뒤 복구 동작을 누르면, then 원래 요청 본문 그대로 재전송되어 같은 receipt를 받고 기록은 1개다.
- Given memory·PG·Turso, when conformance를 돌리면, then `client_relay_correction`이 같은 transcript다.
- Given 기존 golden·ledger(엔트리 1·3·4 포함), when 테스트를 돌리면, then 그대로이고 새 golden 2개만 더해진다.
- Given PG·Turso compose, when 등록된 e2e 전체를 돌리면, then 44 spec(`existing` 43)·stack당 113 test가 모두 통과한다.

## Implementation Notes

- 도메인: `ClientStatementCorrected`를 중계 이벤트의 세 번째 변형으로 추가하고, 원기록은 보존한 채 `StatementRecord.current/version/corrections`를 누적한다. `supersedes`는 선택 필드라 기존 정규 바이트를 바꾸지 않으며, 번호·종류·질문을 지키는 선형 대체 사슬만 허용한다. 새 golden은 정정·대체 2개다.
- 명령: 원문 제어 문자 사전 검사와 이유 필수 검증을 port 호출 전에 수행한다. 정정의 현재 구성원·원기록자 검사는 replay 앞, 문안 버전 검사는 replay 뒤다. 대체도 현재 구성원 검사 뒤 replay를 먼저 처리한다. 관련 진술의 정정·대체는 동일 snapshot의 인용 주장 버전을 선언하고, 원천 이벤트 하나에 carrier 하나와 `react`의 모든 expected·이벤트를 같은 batch에 넣는다.
- 읽기: S-11은 현재 문안과 항상 보이는 이전 문안·정정 이유·정정자·대체 양방향 연결을 반환한다. 기존 `CachedContent`와 중계 event 시각 map을 공유하므로 동일 ref는 한 번 읽고 snapshot·접근 재확인 횟수는 늘리지 않는다. S-09는 원인 시점 문안을 보존하되 해석 주장 포함 여부는 최종 snapshot의 현재 인용으로 계산한다.
- 재검토: 기존 사유 뒤에 `CitedClientStatementChanged`를 추가한다. 인용 버전 차이 또는 대체 사슬 끝 미인용으로 계산하고, 작성자의 현재 버전 재인용으로 해제한다. attention도 같은 정의를 사용하며 작성자에게만 새 문장을 보여 주고 해당 정정·대체 이벤트로 항목과 S-09 링크를 식별한다.
- 웹: 진술 번호로 key를 고정한 `StatementItem`이 정정·대체 controller를 소유하고, unknown 요청 복구 버튼 둘은 변동하는 폼 밖에 둔다. 정정 draft의 문안·버전 baseline과 주장 검토의 인용 baseline은 live·Reload 중 보존한다. `Conflict` 뒤 Reload만 새 명령 정체성을 시작하며, 같은 문안 정정은 웹에서 요청 없이 막는다.
- 경계: `ContextAssembler`의 선택적 이벤트 조립과 `ai_impact`의 `ClientStatement => false`를 유지한다. 진술·정정 이유·이전 문안은 AI 맥락·SSE·attention 원인 문장에 넣지 않는다. persistence/notification의 바깥 `ClientRelay(_)` 경로는 재사용하며 migration·새 알림 종류·새 port를 만들지 않는다.
- 테스트: 도메인 결정표·새 golden·wire 키/사슬·application 권한/replay/동시성/rollback/반응/공개범위·공용 memory/PG/Turso conformance·서버 접근/SSE·웹 렌더와 등록된 e2e 3개 시나리오를 추가한다. 별도 S-11 회귀 테스트는 여러 번 정정된 이전 문안 순서, 구성원 간 동일 읽기, 의견 대체와 제거된 기록자의 표시 이름, 본문 ref 캐시를 검사한다.
- 네이티브 검증: workspace 전체 target check, fmt/check, workspace clippy `-D warnings`, wasm web clippy가 통과했다. application 816개, domain/wire/web 893개, adapter event-wire 20개·legacy identity 15개, 서버 접근 5개·SSE 31개가 통과했다. 공용 conformance는 memory(application 포함)·PG(1개, 실행 173.70초)·Turso(공용 시나리오와 upgrade 회귀 포함 7개, 실행 62.63초)에서 통과했다. 로그는 `/tmp/ideapot-entry65-verification/`에 보존한다.
- 통합 중 수정: 정정 도메인 테스트의 임시 state 참조 수명을 명시적 binding으로 고쳤다. canonical map의 중첩 ref에도 `version` 키가 있으므로 top-level 키 순서 테스트는 앞 필드 이후부터 검색하게 고쳤다(기존·새 golden 바이트는 무변경). clippy가 찾은 명시적 auto-deref·불필요한 borrow 두 곳도 수정했다.
- 브라우저 검증: 전용 PG compose 프로젝트 `ideapot-e65-correction-impl65`에서 이미지를 한 번 빌드했다(558.44초). 새 `client-relay-correction` 3개와 요청된 기존 13 spec의 31개 테스트가 각기 별도 invocation에서 모두 통과했다. 새 spec 실행은 39.1초, 기존 spec 실행 합계는 240.7초다. `client-relay`, `client-relay-context`, `client-relay-interpretation`, `attention-list`, `impact-review`, `reconsideration`, `topic-workbench`, `consensus`, `ai-stale`, `private-revision`, `invariant-impact`, `s07-reasons`, `live-updates`를 포함하며 재실행·단정 약화는 없었다. 검증 뒤 같은 프로젝트에 `down -v`를 실행해 컨테이너·네트워크·볼륨을 제거했다.
- 인계: 변경 파일은 42개(기존 35개·새 7개)이며 기존 golden 수정은 없다. README는 44 spec / baseline 43 / stack당 113 test로 갱신했다. frozen `<intent-contract>`·baseline·`in-progress` 상태는 보존하고 stage·commit은 하지 않았다. 전체 PG/Turso e2e와 나머지 repo-wide gate는 orchestrator 소관으로 남기며, 여기서는 요청된 표적 검증만 실행했다. 저장소 루트 `target/`는 생성하지 않았다.


## Plan Change Log

- 2026-11-05: 계획의 [E1]–[E4] 표기는 승인 당시 상태를 보존한다. 구현은 baseline `98a6c13e6e82bfac146eceec5263b94cec7c3625`에 존재하는 `TopicCommandPorts`, `client_relay_stream_id`, `ClientContextFacts`, `ClientContextMark`, `ClientStatementCitation`을 사용하며 새 ports 계층을 만들지 않는다.
- 2026-11-05: 엔트리 4가 예고한 중계 stream 동시성 계약을 적용한다. 인용 주장 기록·검토는 중계 버전을 선언하고, 기존의 “snapshot 뒤 다른 중계 쓰기와 둘 다 성공” 단정 두 곳(application/conformance)은 의도적으로 `Conflict`로 바꾼다.
- 2026-11-05: 공용 e2e helper의 `noSuchStatement`는 이미 엔트리 4 인용 오류용으로 쓰이므로, 진술 자체 부재 문구는 `noSuchClientStatement`로 구분한다. 두 결과 형태를 보존하려고 `ClientStatementCommand`에 기본값 있는 결과 타입 매개변수를 추가한다.
- 2026-11-05: 새 e2e 둘째 시나리오는 S-07 원인 표시를 위한 소유자의 핵심 질문·이해 확인 상태를 준비한다. 첫째 시나리오의 SSE 검사는 화면 이동으로 연결이 닫히기 전 정정 직후에 수행하며, 같은 번호의 현재 버전을 다시 인용하는 검토에서 응답을 유실시켜 live·Reload 뒤 동일 요청 복구도 검사한다(6.4 diff-baseline 교훈). 새 spec의 시나리오 수는 승인된 3개를 유지한다.
- 2026-11-05: `ClientStatementSource::Superseding`의 이전 진술은 snapshot 이벤트에 직접 저장된 값이 아니라 대체 직전 relay fold의 값이다. 임시 fold에 대한 참조를 반환하지 않도록 해당 필드만 `Box<StatementRecord>`로 소유하고, carrier 시점 문안을 보존한다. 다른 DTO·이벤트 계약은 바꾸지 않는다.
- 2026-11-05: 인용 주장 목록은 새 `Fold`를 한 번 더 만들지 않고, 같은 snapshot을 이미 읽는 `ContextRecords`의 claim 기록 순서·현재 인용·stream 버전에서 계산한다. 의미와 expected 순서는 계획대로 유지하고 두 번째 snapshot은 추가하지 않는다.


## Review Triage Log

- [defer] 정정·대체 batch가 snapshot 뒤에 새로 생긴 인용을 막지 못한다(리뷰 F1, high 표시): 인용이 없던 무표시 진술의 정정이 snapshot을 잡은 뒤, 같은 진술을 처음 인용하는 `RecordClaim`/`ReviewClaim`이 먼저 commit되면 정정은 충돌 없이 commit되고 사안 맥락 전진·재논의·실행 정지가 일어나지 않는다. 막으려면 진술 범위의 인용 phantom guard(topic 전체 guard가 아닌 새 commit guard 종류)가 필요하고 승인된 기본값 12(`topic_guard: None`)를 바꾼다. 인용 주장은 읽기 계산 `CitedClientStatementChanged` 재검토 사유로 여전히 표시되므로(인용 버전이 낡음) 재검토 표시는 잃지 않는다. 좁은 경합이라 사용자 승인 범위 안에서 수정하지 않고 `deferred-work.md`에 기록했다.

## Design Notes

- **정정과 대체를 나누는 이유(D6-A):** "기록자가 틀렸다"와 "고객이 말을 바꿨다"는 출처 사실이 다르다.
  - 정정은 같은 진술의 새 문안 버전이다. 번호·kind·표시·인용 대상은 그대로이고, 이전 문안은 이력으로 남는다.
  - 대체는 새 진술 번호다. 이전 진술은 '고객이 전에 한 말'로 그대로 남는다.
  - 대체를 `ClientStatementRecorded`의 선택 필드로 두면 [E3] `changes`·`context_cause`, [E4] 인용·후보, 진술 번호 규칙을 그대로 쓴다. 새 이벤트는 정정 하나뿐이다.
- **정정 범위:** 원문·진술자·채널·말한 날짜는 모두 전사 사실이라 한 번에 고친다. kind·질문 번호(어느 질문의 답인가)와 [E3] 표시는 기록 시점 판단이라 바꾸지 않는다. 바꿔야 하면 대체한다. 서버는 현재 문안과 같은지 검사하지 않는다. `TopicCommandPorts`에 content port가 없고(엔트리 2 확장 규칙), 같은 문안이어도 이유가 기록된다. 웹이 같은 문안 제출을 막는다.
- **누가 정정하나(제거된 기록자):**
  - 허가 = 현재 구성원 ∧ 기록 이벤트의 `recorder == principal`(계정 id)이다. handle이 바뀌어도 같다.
  - 제거된 기록자는 `member_snapshot`에서 `not found`다. 다시 구성원이 되면(같은 계정) 정정할 수 있다.
  - 기록자가 없는 동안에는 아무도 정정할 수 없다. 이것은 D6-A가 받아들인 대가다(D6-C 거부: 다른 사람이 고객 발언을 고치는 경로가 생김). 팀은 해석 주장으로 의심을 남길 수 있다. 고객이 실제로 다르게 말했다면 대체한다.
- **판정 순서와 replay:**
  - 정정: 사람 → 순수 검증 → guard·snapshot·구성원 → 진술 존재·기록자(허가) → replay → 날짜·버전·ref → 반응
  - 대체: 사람 → 순수 검증 → 구성원(허가) → replay → 존재·이미 대체됨·날짜·표시
  - 버전 `Conflict`와 `AlreadySuperseded`는 **반드시 replay 뒤**다. 성공한 요청의 재시도는 자기 자신이 만든 상태(v2·대체됨) 때문에 거부되면 안 된다.
  - 기록자·존재는 바뀌지 않는 사실이라 replay 앞에 둔다. 그래서 허가가 replay보다 앞선다.
- **원인 모양:**
  - 새 원인 종류 없이 [E3] 원인을 쓴다. 원천 event만 정정·대체 이벤트다.
  - 대체의 target을 새 진술로 두는 이유: 새 진술의 자기 표시 원인과 같은 값이 되어, 한 원천 event에 carrier가 하나뿐이다. 대상 두 개로 carrier 두 개를 쓰면 `causes_since`의 중복 규칙으로 일반 문장이 된다.
  - `advanced`는 target 기준이다. 그래서 전진한 대체로 생긴 진술을 다시 정정·대체하면 그것도 관련 진술이 된다(사슬 전체 보존).
  - 원인 유효성은 [E3]과 같이 보는 사람이 현재 구성원일 때만이다.
- **guard 분석(AD-2 부록, "unrelated writes conflict" 교훈):**
  - 무관한 정정·대체는 [사안, 중계]만 선언한다(엔트리 1 기록과 같음).
  - 관련 정정은 판단 입력인 인용 주장 stream을 더 선언한다. 표시 대상 stream은 다시 판단하지 않으므로 선언하지 않는다.
  - 인용 주장 명령은 이제 중계 stream을 선언한다. 이것은 [E4] 기본값 9가 예고한 계약이다.
    - 대가: 인용한 주장 기록·검토가 같은 사안의 다른 중계 쓰기(질문·답)와 수 ms 동안 `Conflict`가 될 수 있다. 재시도할 수 있다.
    - [E4] 테스트 두 곳("인용 주장 vs 다른 구성원의 진술 기록 둘 다 성공", conformance "snapshot 고정 뒤 다른 중계 쓰기 → 인용 주장 성공")은 `Conflict` 단정으로 뒤집고 Plan Change Log에 적는다.
    - 인용 없는 주장·`None` 검토는 그대로다.
- **재검토 사유 정의:**
  - 버전 비교는 "인용 뒤 정정됨"이다. 대체는 문안이 그대로라 버전을 올리지 않는다. 그 대신 "대체됐고 사슬 끝을 인용하지 않음"으로 본다.
  - 그래서 이전 진술과 새 진술을 함께 인용한 해석(고객 말의 변화를 해석)은 표시가 없다.
  - 처음부터 대체된 진술만 인용하면 바로 표시된다. 사실 그대로이고, 대체된 진술 인용 자체는 허용한다(과거 발언 해석).
  - 순서는 맨 뒤다. 기존 사유가 우선이라 기존 화면·attention 문장이 바뀌지 않는다.
- **누가 무엇을 보나(존재·개수·타이밍 oracle 점검):**
  - 진술·정정 이력·이유는 모든 구성원이 S-11에서 본다(D2). 보는 사람 플래그는 없다. 정정 폼은 모든 구성원에게 보이고, 도움말이 기록자 handle을 밝히며, 서버가 거부한다. 엔트리 1 e2e의 "소유자·컨설턴트 읽기 동일"도 그대로다.
  - `NotRecorder`는 구성원이 이미 보는 기록자 사실만 드러낸다.
  - 원인·attention 문장에는 원문·이유가 없다. attention은 주장 작성자 자신의 주장에만 붙는다.
  - 이름은 `member_name`이다. 제거된 사람은 `a former member`이고 UUID fallback은 없다.
- **S-11 DOM·문구**(e2e가 그대로 쓴다. `{s}` = 진술 번호, `{n}` = 대체하는/된 상대 번호, `{v}` = 문안 버전, `{t}` = carrier 사안 버전, `{date}` = `utc_date`, `{utc}` = `utc`):
  - `li#client-statement-{s}`[E1]에 `data-statement-version="{v}"`, `data-statement-state="current|superseded"`를 더한다.
  - kind 줄 바로 뒤:
    - 대체된 진술: `p#client-statement-{s}-superseded[data-record-kind="superseded_client_statement"]` `Superseded: the client later said something different (statement {n}). This record is kept as what the client said earlier.` + `a#client-statement-{s}-superseded-link` `Go to statement {n}` → `#client-statement-{n}`
    - 대체하는 진술: `p#client-statement-{s}-supersedes` `Supersedes statement {n}: the client later said this instead.` + `a#client-statement-{s}-supersedes-link` `Go to statement {n}`. 전진했으면 `p#client-statement-{s}-supersedes-context` `Recording it advanced the existing context at Topic v{t}.` + `a#client-statement-{s}-supersedes-impact` `Review the impact (S-09)` → `/topics/{topic_id}/impact#impact-change-v{t}`
  - quote·source 줄은 현재 문안이다. recorder 줄[E1] 뒤에 정정이 있으면 다음을 둔다:
    - `p#client-statement-{s}-corrected[data-record-kind="corrected_client_statement"]` `Corrected record: wording v{v} is current. Earlier wording is kept below.`
    - `h4#client-statement-{s}-corrections-heading` `Corrections`
    - `ol#client-statement-{s}-corrections`(버전 오름차순) > `li#client-statement-{s}-correction-{v}`:
      - `p#…-by` `Wording v{v} replaced v{v-1} · corrected by {corrected_by} · {utc}`
      - `p#…-reason.whitespace-pre-wrap` `Reason: {reason}`
      - `p` `Earlier wording (v{v-1}):`
      - `blockquote#…-previous-quote.whitespace-pre-wrap` `{quote}`
      - `p#…-previous-source` `Said by {speaker} · {channel} · said on {date}`
      - 전진했으면 `p#…-context` `This correction advanced the existing context at Topic v{t}.` + `a#…-impact` `Review the impact (S-09)`
  - [E3] 맥락 줄과 [E4] 해석 블록은 그대로다. 해석 li에 `cited_version`이 있으면 `p#…-stale` `This interpretation cites wording v{c}; the statement is now at wording v{v}.`
  - 정정 폼(li 끝, 모든 진술):
    - `details` summary·form 이름 `Correct this record`
    - `p#client-statement-{s}-correct-help` `Correct a transcription error: what was written down differs from what the client said. Only the member who recorded it ({recorder}) can correct it. The earlier wording stays visible as a past version. If the client later said something different, use "Record what the client said later" instead.`
    - 입력은 답 폼 4개(현재 값으로 미리 채움)와 `Reason for the correction`(textarea)이다.
    - 버튼 `Correct record`(처리 중 `Correcting…`)
    - 결과 `p#client-statement-{s}-correct-result[role=status][tabindex=-1]` `Statement {s} corrected to wording v{v}.`. 전진했으면 ` It advanced the existing context at Topic v{t}.`를 붙인다.
    - 실패 `#client-statement-{s}-correct-error[role=alert]`, field scope `client-statement-{s}-correct`
    - 복구 이유 `Correct record again to confirm sends your earlier request unchanged; it cannot record a second correction.`, 버튼 `#client-statement-{s}-correct-recovery` `Correct record again to confirm`(`Confirming correction…`)
  - 대체 폼(대체되지 않은 진술에만):
    - `details` summary·form 이름 `Record what the client said later`
    - `p#client-statement-{s}-later-help` `Record what the client said later that differs from statement {s}. It becomes a new client statement that supersedes statement {s}; statement {s} stays visible as what the client said earlier. Any topic member can record it.`
    - 입력은 답 폼 4개(빈칸)와 [E3] fieldset(`fieldset#client-statement-{s}-later-changes`, 문구·후보는 [E3] 답 폼과 같음)다.
    - 버튼 `Record later statement`(`Recording…`)
    - 결과 `#client-statement-{s}-later-result` `The client's later statement is recorded as statement {n}; it supersedes statement {s}.`(+ 전진 문장)
    - 복구 `#client-statement-{s}-later-recovery` `Record later statement again to confirm`(`Confirming later statement…`, 이유 `… it cannot record a second later statement.`)
  - 실패 규칙은 엔트리 1 그대로다(Conflict 문구, 그 밖은 서버 문구).
- **S-02 DOM·문구:**
  - `article#claim-{id}`에서 기존 재검토 줄들 뒤에 `p#claim-{id}-client-statement-changed` `Not current: a client statement this claim interprets was corrected, or the client later superseded it. Review needed.`를 둔다. 그 뒤 `ul#claim-{id}-client-statement-changes` > li > `a`:
    - 정정: `Client statement {s} (now wording v{v}; cited v{c})`
    - 대체: `Client statement {s} (superseded by statement {h})`
    - 링크 → `/topics/{topic_id}/client-relay#client-statement-{s}`
  - [E4] 체크박스 이름 꼬리: `version > 1`이면 ` · wording v{v}`, 대체됐으면 ` · superseded by statement {n}`. 둘 다 없으면 [E4] 그대로다.
- **S-09 문구**(`li#impact-change-v{t}`, kind는 `client_statement_recorded` 그대로):
  - 원인 li:
    - 정정 `Client statement {s} (an answer to question {q}) was corrected to wording v{v}.`
    - 대체 `Client statement {n} (an answer to question {q}) supersedes client statement {s}.`
    - 의견은 괄호가 `(a client opinion)`이다.
  - 블록 `div#impact-change-v{t}-client-statement`[E3]:
    - 정정: `p#…-client-correction` `Corrected by {by} · {utc}. Reason: {reason}`, `p` `Earlier wording (v{v-1}):`, `blockquote#…-client-previous-quote`, `p#…-client-previous-source`
    - 대체: `p#…-client-supersedes` `Supersedes client statement {s}. What the client said earlier:`, `blockquote#…-client-previous-quote`, `p#…-client-previous-source`, `a` `Open statement {s} (S-11)`
    - 대상이 없으면 `Marked as changed` h3·ul을 두지 않는다.
  - 주장 역할 문장 `“{claim}” — {state}. Interprets the changed client statement.`, 속성 `interprets_client_statement`
- **AI 맥락:** D2대로 진술·정정 이유·과거 문안은 `ContextAssembler`에 들어가지 않는다(`_ => continue` 확인). 사안 전진으로 S-07 AI 이해 확인이 현재가 아니게 되는 것은 기존 규칙이다. AI 산출물은 [E3] `ClientStatement => false`라 stale이 아니다. 해석 주장은 기존 주장 규칙 그대로다.
- **exhaustive-match 체크리스트(새 nested 이벤트 1 + 진술 필드 1):**
  - domain: `ClientRelayEvent` canonical·`topic_id()`·`evolve`, golden 배열·serde arm 목록, `access.rs` 알림 테스트 목록
  - 바깥 `DomainEvent::ClientRelay(_)` arm은 손대지 않고 동작을 확인만 한다: `event_wire`·`ledger_codec`·PG/Turso `topic_store`·`persistence::workbench_topic_of`·projection·anchoring·round opening·`commit_memory`·알림·SSE
  - 컴파일러가 찾는 literal: `ClientStatementRecorded`(`supersedes`), `StatementRecord`, [E3]/[E4] 요청·후보·해석 DTO
  - 컴파일러가 강제하지 않는 곳은 Code Map 목록이다.
  - event_wire round-trip, legacy identity 테스트, 새 golden 2개만
  - `cargo check --workspace --all-targets --features ideapot-adapters/pg,ideapot-adapters/turso`로 나머지를 찾는다.
- **프라이버시 리뷰 체크리스트:**
  1. S-11·S-02·S-09·결과·오류·SSE에 진술·이벤트·content·구성원 UUID가 없는가. S-11이 모든 구성원에게 같은가.
  2. 없는 번호·0·다른 사안 번호가 같은 응답이고 구성원 판정 뒤에만 나오는가.
  3. 허가(구성원·기록자)가 replay보다 앞서고, 버전·대체 판정이 replay 뒤인가.
  4. 순수 검증이 port 호출 0이고 원문 제어 문자 사전 검사를 쓰는가.
  5. 원인·attention 문장에 원문·이유가 없고, attention이 작성자에게만 가는가.
  6. 정정 이유·과거 문안이 AI prompt·S-04에 들어가지 않는가.
  7. e2e 누출 검사가 자기가 입력한 것을 찾지 않는가.
- **성능(PG advisory lock):**
  - 두 명령은 snapshot 1회 + 순수 fold(중계·claim `Fold`·사안 carrier) + commit이다.
  - S-11은 정정마다 본문 get 3회(이전 원문·진술자·이유, 캐시)를 더한다.
  - S-02·attention은 get·snapshot이 늘지 않는다.
  - S-09는 행마다 이전 문안 2회를 더한다.
- **e2e 주의(이전 리뷰 교훈):**
  - 폼은 `form(clientStatement(page, s), "Correct this record")`처럼 진술 li 범위로 연다. 체크박스는 `getByRole("checkbox", { name, exact: true })`, select는 non-exact다.
  - 한 화면 commit 뒤에는 다른 화면의 `clientRelayRead`·`impactRead`·`attentionRead`·S-02 읽기가 반영될 때까지 기다린다.
  - "없음" 단정은 같은 화면의 양성 대조 뒤에 한다. 시각 줄은 `/ · .+ UTC$/`로 맞추고, `read_at_micros`는 정규화한다.
  - 정정·대체가 없는 사안의 S-11·S-02 DOM은 그대로라 기존 `settledTopicText`·`innerText` 기준선에 닿지 않는다. grep으로 확인한다.
- **다른 엔트리와의 계약:**
  - 6: 무응답 상태는 질문 기준이라, 대체된 답도 '답 기록됨'에 센다.
  - 8: 변경 요청 응답은 [E3] 표시 경로를 쓴다. 고객 검토 응답의 정정은 8이 같은 규칙을 따를지 정한다.
  - 9: 정정·대체 carrier를 [E3] `context_cause`와 같은 원인으로 받아 관련 구성원 항목을 만든다.
  - 10: `StatementItem`·`Recovery` 사본은 정리 후보다.
- **남는 위험:**
  - 기록자가 없으면 전사 오류가 남는다(D6-A 대가).
  - 인용 주장과 중계 쓰기의 짧은 경합이 생긴다.
  - 공식 내용이 있으면 인용된 진술의 사소한 정정도 재논의와 비가역 실행 정지를 연다(5.8·5.9 규칙, D6-A "같은 원인으로 전진").
  - 정정 이력이 길면 S-11 li가 길어진다.

## Verification

**Commands:** (`set -o pipefail`, run-owned 로그, `unset RUST_LOG`, `RUST_BACKTRACE=1`. 컨테이너에서 물려받은 `CARGO_TARGET_DIR=/mnt/build/cargo-magicpot`·`RUSTC_WRAPPER=/mnt/build/bin/sccache`·`SCCACHE_DIR=/mnt/build/sccache-magicpot`를 먼저 확인하고, 저장소 루트에 `target/`가 없는지 본다. cargo는 한 번에 하나만 실행한다.)

- `cargo check --workspace --all-targets --features ideapot-adapters/pg,ideapot-adapters/turso` -- expected: exit 0
- `cargo fmt --all` 뒤 `cargo fmt --check`, `cargo clippy --workspace --all-targets --features ideapot-adapters/pg,ideapot-adapters/turso -- -D warnings` -- expected: exit 0, 새 `#[allow(clippy::...)]` 0건
- 다음 테스트를 돌린다 -- expected: exit 0(기존 golden 무변경, 새 golden 2개 통과):
  - `cargo test -p ideapot-domain`, `-p ideapot-wire`, `-p ideapot-application`
  - `-p ideapot-adapters --test event_wire`, legacy identity(`-p ideapot-adapters --features pg --lib legacy_identity`)
  - `-p ideapot-web --features server`
  - `-p ideapot-server --features test-kit --test client_relay_correction_access --test client_relay_interpretation_access --test client_relay_context_access --test client_relay_access --test impact_review_access` + SSE 테스트
- PG conformance(`DATABASE_URL=postgres://postgres:postgres@127.0.0.1:55434/postgres cargo test -p ideapot-adapters --features pg --test pg_persistence_conformance -- --ignored`)·Turso conformance(`cargo test -p ideapot-adapters --features turso --test turso_persistence_conformance`) -- expected: exit 0(`client_relay_correction` 세 backend 같은 transcript)
- `cargo clippy -p ideapot-web --features web --target wasm32-unknown-unknown -- -D warnings` -- expected: exit 0
- targeted PG compose e2e를 각각 별도 invocation으로 돌린다 -- expected: 통과:
  - `client-relay-correction`, `client-relay-interpretation`, `client-relay-context`, `client-relay`
  - `impact-review`, `reconsideration`, `execution-freeze`, `s07-reasons`, `attention-list`, `premise-links`, `stale`, `topic-workbench`
  - `live-updates`, `consensus`, `ai-stale`, `private-revision`, `invariant-impact`
  - 무관한 spec 여럿이 timeout으로 실패하면 `cat /proc/loadavg /proc/pressure/io`를 확인하고 부하가 낮을 때 다시 돌린다.
- 전체 PG·Turso compose suite(orchestrator) -- expected: 44 spec·`existing` 43·stack당 113 test 통과. README의 "43 spec files and 110 tests"를 "44 spec files and 113 tests"로, "runs the 42 baseline specifications"를 "43"으로 바꾼다(엔트리 4 반영 뒤 수 기준).
- 새 `e2e/client-relay-correction.spec.ts`(`existing` project, config `testMatch`에서 `client-relay-interpretation.spec.ts` 뒤). 공통 사항:
  - 계정은 `setupDecisionTopic`의 `tracer_owner`(소유자·관련), `tracer_observer`(관련), `tracer_consultant`(구성원·비관련 = 기록자)다. 세 `TRACER_*_PASSWORD`와 `IDEAPOT_CLI`가 필요하다.
  - 시나리오마다 자기 사안을 쓰고 `test.setTimeout(240_000)`이다. 날짜는 `new Date(Date.now() - 86_400_000).toISOString().slice(0, 10)`다.
  - helper(`support.ts`, 새):
    - 타입 `ClientCorrectionResult`·`ClientSupersessionResult`·`ClientStatementCommand<P>`
    - `correctClientStatement<P>(page, s, input & { reason })`, `recordLaterStatement<P>(page, s, input & { marks?: string[] })`
    - `corrections(page, s)` = `ol#client-statement-{s}-corrections > li`
    - 문구 상수 `notRecorder`·`noSuchStatement`·`alreadySuperseded`·`correctionCause(s, by, v, t)`·`supersedeCause(n, recorder, s, t)`·`correctionRow(s, q, v)`·`supersedeRow(n, q, s)`·`statementChanged`·`reasonControl`·`nothingToCorrect`
    - [E1] `clientStatement`, [E3] `clientContextBox`, [E4] `interpretations`·`workbenchRead`·`statementChoice`를 재사용한다.
  1. **인용된 답의 정정 → 같은 commit의 전진·재논의·정지, 재검토 표시, 이전 문안 보존, 기록자만:**
     1. `setupDecisionTopic(browser, "client-correction", () => {})`, `agreeOnWording(fixture, "Agree")` → a. 관찰자가 `openPreview`·`officialize`(공식 v1)하고, 담당 `tracer_observer`로 `registerExecution`(`irreversible`)한다.
     2. 컨설턴트는 S-02 링크로, 나머지는 `openClientRelay`로 S-11을 연다. 컨설턴트가 Q1을 보관하고 s1을 기록한다(원문 W1, 미표시, `email`).
     3. 소유자가 S-02에서 진술 1을 인용한 주장 P(`Conditional assumption`)를 기록하고, 관찰자가 Q(`Uncertainty`)를 기록한다. 둘 다 `interprets [{statement:1, version:1}]`이다. 소유자 S-02 `Topic v{a}` 그대로다.
     4. 소유자 S-11: s1의 `Correct this record` disclosure가 보이고(양성), `#client-statement-1-correct-help`에 `(tracer_consultant)`가 있다.
        - 소유자가 W2·이유로 제출하면 `#client-statement-1-correct-error`가 `notRecorder`를 포함한다.
        - `reloadClientRelay` 뒤 s1 `data-statement-version="1"`, `#client-statement-1-corrected` 0개, 사안 a 그대로다.
     5. 세 페이지 `probe`를 시작한다. 컨설턴트 `correctClientStatement(1, { quote: W2, speaker, channel: "email", date, reason: R })`:
        - 요청 키 정확히 `channel, command_id, quote, reason, source_time_micros, speaker, statement, topic_id, version`, `version: 1`
        - 응답 키 정확히 `context_topic_version, cursor, statement, version`, `{statement: 1, version: 2, context_topic_version: a + 1}`
        - 결과 줄 `Statement 1 corrected to wording v2. It advanced the existing context at Topic v{a+1}.`·`role=status`·focus
     6. 세 S-11(live):
        - s1 `data-statement-version="2"`, quote = W2, `#client-statement-1-corrected` 문구
        - `corrections(page, 1)` 정확히 1개: `-by` `/^Wording v2 replaced v1 · corrected by tracer_consultant · .+ UTC$/`, reason `Reason: R`, previous quote W1, `-impact` href `/topics/{T}/impact#impact-change-v{a+1}`
        - P·Q 해석 li의 `-stale` = `This interpretation cites wording v1; the statement is now at wording v2.`
        - 읽기: `corrections` toEqual `[{version: 2, reason: R, corrected_by: "tracer_consultant", corrected_at_micros: n, context_topic_version: a + 1, previous: {version: 1, quote: W1, speaker, channel: "email", source_time_micros: t}}]`(n 정규화). 세 읽기는 정규화 뒤 같다. UUID 집합 ⊆ {P, Q}
     7. 세 페이지 `openImpactReview`:
        - 행 `impact-change-v{a+1}` 원인 li 정확히 `[correctionRow(1, 1, 2)]`
        - 블록 quote W2, previous quote W1, correction 줄 `/^Corrected by tracer_consultant · .+ UTC\. Reason: R$/`
        - 주장 절 P·Q `… Interprets the changed client statement. Review needed.`
        - `This change opened reconsideration 1.`
        - 읽기 `client_statement.revision` toMatchObject `{corrected: {version: 2, reason: R, corrected_by: "tracer_consultant", previous: {version: 1, quote: W1}}}`
     8. S-02:
        - `executionsRead` halted
        - 소유자 S-07 `correctionCause(1, "tracer_consultant", 2, a + 1)` 정확히 1개
        - 소유자 P `#claim-{P}-client-statement-changed` = `statementChanged`, 링크 이름 정확히 `["Client statement 1 (now wording v2; cited v1)"]`
        - `attentionRead`: 소유자 항목 kind `claim_review_needed`, reason `A client statement your claim interprets was corrected or superseded.`, 대상 P, S-09 링크 `impact-change-v{a+1}`. 관찰자는 Q 항목이다.
        - 컨설턴트 목록에는 `claim_review_needed`가 0개다(소유자 양성 뒤).
     9. 소유자 P `Review claim`(`Uncertainty`·결과). 진술 1 체크박스 이름이 `statementChoice(1, "answer", 1, date, "tracer_consultant") + " · wording v2"`이고 체크되어 있다.
        - `action.ReviewClaim.interprets` toEqual `[{statement: 1, version: 2}]`
        - 소유자 S-02에서 P 재검토 줄 0개. 양성 대조로 관찰자 S-02의 Q 줄이 보인다.
        - 소유자 attention P 항목 0개, S-11 P `-stale` 0개, Q `-stale` 그대로
     10. SSE: 컨설턴트 probe의 T 알림에 `client_relay`·`topic`·`agreement`·`execution`이 있다. probe JSON에 W1·W2·R이 없다.
  2. **대체·무관한 정정·입력 검증·replay 권한:**
     1. `setupDecisionTopic(browser, "client-correction-later", prepare)`. prepare(같은 `directory`):
        - 사안 T: 소유자 주장 A
        - 바깥 사안 X(소유자, 컨설턴트 구성원)·Y(소유자만): `seedTopicAccounts` → `ownerId`
     2. 컨설턴트가 Q1·Q2를 보관한다.
        - s1(Q1): A 표시(`marks: ["Claim: “A본문” (Conditional assumption)"]`) → t1 = a + 1
        - s2(Q2): 미표시
        - X S-11에서 의견 4개(번호 4는 X에만 있다)
     3. 소유자 `probe`를 시작한다. 컨설턴트가 s2를 정정한다(요청 R을 잡아 둔다):
        - 응답 키 정확히 `cursor, statement, version`
        - S-02 `Topic v{t1}` 그대로, S-09 행 정확히 1개
        - 소유자 probe의 T 알림 kind 집합 정확히 `["client_relay"]`
     4. 관찰자(비기록자)가 s1의 `Record what the client said later`로 W3(미표시)를 기록한다(요청 S를 잡아 둔다):
        - 요청 키 정확히 `channel, command_id, quote, source_time_micros, speaker, supersedes, topic_id`
        - 응답 `{statement: 3, supersedes: 1, context_topic_version: t1 + 1}`
        - 세 S-11(live):
          - s1 `data-statement-state="superseded"`, `#client-statement-1-superseded` 문구(`statement 3`), 링크 href `#client-statement-3`
          - `ul#client-question-1-answers > li` id 정확히 `["client-statement-1", "client-statement-3"]`
          - s3 `-supersedes`·`-supersedes-context`(`Topic v{t1+1}`)·S-09 링크
          - s1의 `Record what the client said later` disclosure 0개(s3에는 있음 = 양성)
        - S-09 행 `impact-change-v{t1+1}` 원인 li `[supersedeRow(3, 1, 1)]`, previous quote = s1 원문
        - 소유자 S-07 `supersedeCause(3, "tracer_observer", 1, t1 + 1)`
        - `workbenchRead` `client_statements`에서 s1 `superseded_by: 3`, s3 `superseded_by` 키 없음
     5. `replay`로 거부를 확인한다. 모두 `ok == false`다:
        - S의 새 `command_id`(대상 1 그대로) → `alreadySuperseded`
        - R의 새 `command_id`·`version: 1` → conflict 문구
        - R의 `statement` 999 / 0 / 4(X에만 있음) → 세 응답의 `{ok, status, text}`가 deep-equal이고 `noSuchStatement`를 포함하며 UUID가 없다.
        - R의 `reason: "Typo\u0085"` → `reasonControl`. `quote: "\u0085" + W2` → `Remove control characters from the client's words.`
        - 소유자 페이지에서 R(새 id, `version: 2`) → `notRecorder`
        - R의 `topic_id`를 Y로, 무작위 UUID로 바꾼 두 응답이 deep-equal이고 `not found`를 포함한다. `noLeaks(consultant, [Y 제목])`.
        - 그 뒤 `reloadClientRelay`에서 진술 3개, s2 version 2, 사안 t1 + 1
     6. replay 권한:
        1. CLI `admin topic-member remove --topic T --actor-id {ownerId} --member-handle tracer_consultant` → 컨설턴트 S-11 `Topic unavailable`(`cliLive`)
        2. R 원본 `replay` → `not found`
        3. 소유자 S-11 `corrections(owner, 2)` 정확히 1개
  3. **응답 유실 복구(정정·대체):**
     1. `setupDecisionTopic(browser, "client-correction-lost", () => {})`. 컨설턴트가 Q1·s1(미표시)을 만들고 소유자가 `openClientRelay`한다. 소유자 S-02 기준 a를 잡는다.
     2. 컨설턴트 `route("**/*correct_client_statement*")` → `route.fetch()` 뒤 `abort("failed")`(1회). s1 정정:
        - `#client-statement-1-correct-error` = `Outcome unknown. Reload the client relay before trying again.`
        - 잡은 결과 `{statement: 1, version: 2}`
        - 소유자 S-11 live `data-statement-version="2"`
     3. 컨설턴트 `reloadClientRelay`:
        - `#client-statement-1-correct-recovery` `Correct record again to confirm`이 보인다. s1 li 안 `Correct this record` disclosure 0개, 오류 줄 그대로
        - 복구 클릭 → `postData() === lost.body`, 같은 결과, 결과 줄·focus, `corrections(page, 1)` 정확히 1개
     4. `route("**/*supersede_client_statement*")` fetch 뒤 abort. s1 대체:
        - unknown, 소유자 live s1 superseded
        - 컨설턴트 reload → s1이 대체됨이라 later 폼이 없지만 `#client-statement-1-later-recovery`는 보인다.
        - 클릭 → 같은 본문·결과 `{statement: 2, supersedes: 1}`, 답 li 정확히 2개
     5. 소유자 S-02 `Topic v{a}` 그대로다(무관한 정정·대체).
- 영향받는 기존 spec -- expected: 무변경 통과. 정정·대체가 없는 사안의 S-11·S-02·S-09 JSON·DOM은 엔트리 1·3·4 그대로다. [E4] spec은 S-02 인용과 중계 쓰기가 동시에 일어나지 않아 새 선언에 닿지 않는다. 닿으면 Plan Change Log에 적는다(단정 약화 금지).
- 라이선스 deny와 NOTICE diff -- expected: exit 0(새 의존성 없음)
- `git diff --stat <baseline> -- crates/domain/tests/golden/` -- expected: 새 파일 2개만, 수정 없음

**Manual checks (if no CLI):**

- 관련 정정 batch를 테스트 출력으로 열어 다음을 확인한다:
  - 이벤트 순서 `[Corrected, TopicContextAdvanced, ReconsiderationOpened, …]`
  - expected [사안, 중계, 인용 주장들, 공식, 실행]
  - `topic_guard: None`
  - 반응 causation = 정정 event id
- 인용 주장 batch의 expected에 중계 stream이 있고, 인용 없는 주장에는 없는지 확인한다.
- 정정·대체 뒤 S-02·S-07·S-08·공식 뷰 JSON이 예상 필드 외에 바뀌지 않았는지 확인한다(`read_at_micros` 제외).

## Plan Checkpoint — 설계 요약과 사용자 결정 기본값

**설계 요약:**

- 전사 오류는 새 nested 이벤트 `ClientStatementCorrected`로 고친다:
  - 진술 문안 버전을 +1 하고, 원문·진술자·채널·날짜와 이유·정정자를 싣는다.
  - 기록자인 현재 구성원만 할 수 있다.
  - 이전 문안은 S-11에 언제나 보이는 정정 이력으로 남는다.
- 고객의 이후 진술은 `supersedes`를 단 새 `ClientStatementRecorded`다. 구성원 누구나 기록하고, 같은 kind·질문 아래 보인다. 이전 진술은 '대체됨' 표지와 링크로 남는다.
- 정정·대체된 진술이 맥락과 관련된 진술이면, 같은 batch에서 [E3] 원인(원천 = 정정·대체 event)으로 사안이 전진하고 `react`의 모든 expected·이벤트가 들어간다. 맥락과 관련된 진술이란 이미 맥락을 전진시켰거나 현재 해석 주장에 인용된 진술이다.
- 인용 주장 작성자에게는 `claim_review_need`의 새 사유 `CitedClientStatementChanged`가 S-02 줄과 attention 항목으로 간다. 조건은 인용 버전이 낡았거나, 대체됐는데 사슬 끝을 인용하지 않은 경우다. 작성자가 현재 버전으로 다시 인용하면 사라진다.

**사용자 결정 기본값** (D1–D8 밖의 설계 선택이다. 기본값을 먼저 적었다. 승인이 없으면 기본값으로 진행한다):

1. 정정 표현 — 기본값: 새 nested 이벤트 `ClientStatementCorrected`(문안 버전 +1, 새 golden 1개). 대안: `ClientStatementRecorded`를 같은 번호로 다시 쓰는 방식(번호 유일성·[E3] 원인이 깨짐).
2. 정정 범위 — 기본값: 원문·진술자·채널·말한 날짜를 한 번에 고친다. kind·질문 번호·[E3] 표시는 고치지 않는다. 대안: 원문만 고친다 / 표시도 고친다.
3. 정정 권한 — 기본값: 기록 이벤트의 기록자(계정)이면서 현재 구성원일 때만 한다. 제거된 기록자는 할 수 없고, 다시 구성원이 되면 할 수 있다. 기록자가 없는 동안에는 아무도 정정하지 않는다. 대안: 기록자가 전 구성원이면 사안 소유자가 정정한다(D6-C 일부).
4. 정정 이유 — 기본값: 필수, 1000자, 줄바꿈 허용, 원문 제어 문자 사전 검사. 대안: 선택 / 한 줄 300자.
5. 같은 문안 정정 — 기본값: 서버는 막지 않고 웹이 `Nothing to correct: …`로 막는다(content port 없음). 대안: 명령 struct에 content port를 더해 서버도 거부한다(엔트리 2 확장 규칙).
6. 정정 동시성 — 기본값: 요청이 화면의 문안 버전을 싣고, 다르면 `Conflict`다. 대안: 버전 없이 마지막 정정이 이긴다.
7. 대체 모양 — 기본값: 새 진술의 `supersedes: Option<u64>`(번호). 전용 명령 `SupersedeClientStatement`(digest `client-supersede-v1`), 대체되는 진술과 같은 kind·질문. 대안: 기존 답·의견 명령에 `supersedes` 입력을 더한다 / 다른 질문의 답으로 대체를 허용한다.
8. 대체 권한·사슬 — 기본값: 현재 구성원 누구나 한다(D4). 대체된 진술은 다시 대체할 수 없어 선형 사슬이다. 대체된 진술도 정정할 수 있다. 대안: 원래 기록자만 대체 / 갈라지는 대체 허용.
9. 대체 날짜 순서 — 기본값: 말한 날짜의 선후는 검사하지 않는다(기록 순서가 "이후"). 대안: 새 진술 날짜 ≥ 대체되는 진술 날짜를 강제한다.
10. 맥락 관련성 — 기본값: 그 진술을 target으로 한 사안 carrier가 있거나(표시·전진한 정정·대체), 현재 해석 주장이 인용하면 관련이다. 대체는 새 진술 자체 표시도 포함한다. 대안: [E3] 표시만 관련으로 본다(인용은 재검토 표시만).
11. 원인 — 기본값: 새 원인 종류 없이 [E3] `ClientStatementRecorded`/`ClientStatement{id}`를 쓴다. 원천 = 정정·대체 event, 대체의 target = 새 진술이다. carrier는 하나다. 대안: 새 kind `ClientStatementCorrected`·`ClientStatementSuperseded`(원인 어휘·S-09 kind 확장).
12. 반응 선언 — 기본값: 관련 정정은 인용 주장 stream을 선언하고 표시 대상 stream은 다시 선언하지 않는다. 인용 주장 명령(비지 않은 `interprets`)은 중계 stream을 선언한다([E4] 기본값 9의 이행, [E4] 동시성 단정 2개를 `Conflict`로 뒤집음). 대안: 선언 없이 경합 허용(정정과 동시에 생긴 인용은 전진 없이 재검토 표시만).
13. 재검토 사유 — 기본값: `CitedClientStatementChanged`는 인용 버전 ≠ 현재이거나 대체됐는데 사슬 끝을 인용하지 않은 경우다. `claim_review_need` 순서의 맨 뒤다. 해제는 현재 버전 재인용이다(웹이 버전 차이도 `Some`으로 보냄). 대안: 대체는 사유가 아니다(정정만) / 대체된 진술 인용을 금지한다.
14. attention — 기본값: 기존 `claim_review_needed` 항목에 새 문장 `A client statement your claim interprets was corrected or superseded.`, key = 마지막 정정·대체 event, S-09 링크. 작성자에게만 간다. 대안: 별도 kind `client_statement_changed`.
15. S-11 표시 — 기본값: 현재 문안을 본문으로 보인다. `Corrected record: …` 표지와 정정 이력(이유·정정자·이전 문안)은 언제나 보인다(접지 않음). 대체 양쪽에 표지와 상호 링크를 둔다. 대체된 진술은 목록에 남는다. 대안: 이력을 닫힌 `details`에 둔다 / 처음 문안을 본문으로 보인다.
16. 정정 폼 노출 — 기본값: 모든 구성원에게 보이고, 도움말이 기록자 handle을 밝히며, 서버가 거부한다. 보는 사람 플래그가 없어 S-11 JSON이 같다. 대안: `can_correct` 보는 사람 플래그로 기록자에게만 보인다(엔트리 1 "읽기 동일" 단정 수정 필요).
17. 원인 문장 — 기본값: `Client statement {s} corrected by {corrector} to wording v{v} changed the existing context at Topic v{t}.` / `Client statement {n} recorded by {recorder}, which supersedes client statement {s}, changed the existing context at Topic v{t}.`(원문·이유 없음). 대안: 이유 발췌 포함.
18. S-09 — 기본값: kind `client_statement_recorded` 그대로, 정정·대체 원인 li, 블록에 이전 문안·이유, 인용 주장 역할 `interprets_client_statement` + 검토 상태. 대안: 인용 주장을 S-09에 싣지 않는다.
19. AI 맥락 — 기본값: 진술·정정 이유·과거 문안은 넣지 않는다(D2). AI 산출물은 stale이 아니고, S-07 이해 확인은 사안 전진으로 현재가 아니게 된다(기존 규칙). 대안: 없음.
20. 응답 유실 — 기본값: 진술 번호 key의 `StatementItem`이 두 controller를 소유하고, 폼 밖 `Recovery` 2개를 둔다. 대체 뒤 폼이 숨어도 복구는 남는다. 대안: `ClientRelayRecords`가 번호별 map으로 소유한다.
21. 화면 문구 — 기본값: Design Notes의 영어 문구 전부. 대안: 사용자가 고친 문구(실제 고객 자료 반영 전 재확인 — envelope Decision).
22. e2e 범위 — 기본값: 3개 시나리오, 3개 계정 + 바깥 사안 1개. 엔트리 4 반영 뒤 44 spec·`existing` 43·stack당 113 test다. 대안: 응답 유실을 시나리오 1·2에 나눠 합친다(2개 시나리오, +2 test).

## Auto Run Result

- 결과: built. 2026-11-06.
- 게이트(전부 통과): fmt, clippy(+s3/extract), workspace_test 1973 passed, local_blob, s3_blob, extraction, pg_ignored, conformance(memory/PG/Turso), xtask_verify, wasm_build, wasm_clippy, license, e2e_pg 113 passed, e2e_turso 113 passed.
- e2e_pg는 첫 실행에서 `invariant-impact` 한 건이 `page.goto` 15초 타임아웃(호스트 부하)으로 실패하고 의존 프로젝트가 건너뛰어졌다. 단독 실행에서는 통과했고 같은 단계 재실행에서 전부 통과했다.
- 리뷰: gpt-6.1-sol 리뷰어 1회, high 1건(F1: 인용이 없던 진술의 정정이 snapshot 뒤에 새로 생긴 인용과 경합) — 진술 범위 guard가 필요한 설계 변경이라 Review Triage Log와 `deferred-work.md`에 기록하고 수정하지 않았다. 나머지 결함 없음.
- 새 golden 2개(기존 golden 변경 없음), 새 이벤트 2종(`ClientStatementCorrected`, `supersedes` 선택 필드), 마이그레이션·의존성 없음.
