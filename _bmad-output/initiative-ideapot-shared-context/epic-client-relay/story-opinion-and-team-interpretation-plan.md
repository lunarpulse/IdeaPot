---
title: '고객 의견과 팀 해석의 분리 기록'
type: 'feature'
ticket: '4'
created: '2026-11-04'
status: 'built'
baseline_revision: '0b0f688beef43be5986f3a2722e03c2da0e155e4'
route: 'full'
route_source: 'auto'
risk: 'medium'
review: 'quick'
review_source: 'pinned'
lenses_ran: []
review_loop_iteration: 0
followup_review_recommended: false
context:
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-client-relay/epic-client-relay.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-client-relay/tickets.toml'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-client-relay/story-client-relay-tracer-plan.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-client-relay/story-context-changing-statement-plan.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-officialization-and-impact/story-premise-links-plan.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-facilitation-depth/story-attention-list-plan.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/architecture-ideapot-shared-context/architecture-ideapot-shared-context.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md'
warnings: ['oversized']
deferred: []
---

<intent-contract>

## Intent

**Problem:** 엔트리 1·3 뒤에도 S-11에는 질문에 매인 고객 답만 있다. 고객이 묻지 않은 것에 대해 스스로 말한 의견을 출처 있게 남길 곳이 없다. 팀이 그 말을 어떻게 읽었는지(팀 해석)는 S-02 주장으로만 남고, 어느 고객 진술을 해석한 것인지 연결되지 않는다. 그래서 S-11에서 고객 진술과 팀 해석을 나란히 구분해 볼 수 없고, 에픽 Done-when 1("S-11에서 질문·고객 답·고객 의견·팀 해석이 출처와 함께 구분된다")과 CAP-25를 만족하지 못한다. D8(사용자 승인 2026-11-04)은 팀 해석을 claim 모듈의 주장으로 두기로 정했다. 그 주장은 해석하는 고객 진술을 인용하고, 진술 인용만으로 검증된 사실이 되지 않는다.

**Approach:** 두 가지를 한다.

- 고객 의견: `ClientStatementKind`[E1]에 질문에 매이지 않은 변형 `Opinion`을 더한다. 같은 이벤트 `ClientStatementRecorded`[E1], 같은 출처 필드, 같은 진술 번호, 엔트리 3의 선택 입력 `changes`[E3]를 그대로 쓴다. S-11에는 새 절 'Client opinions'와 의견 기록 명령 `record_client_opinion`을 둔다.
- 팀 해석: `ClaimRecorded`·`ClaimReviewed`에 기본값이 있는 선택 필드 `interprets: Option<Vec<ClientStatementCitation>>`(진술 entity id와 그 진술의 문안 버전)를 더한다. `None`은 canonical에서 빠지므로 기존 golden·ledger 바이트는 그대로다. S-02 주장 기록·검토 폼은 S-11에 보이는 진술 **번호**로 인용을 고른다. 서버가 같은 snapshot의 이 사안 중계 상태에서 번호를 id로 바꾼다. S-11은 각 진술 아래에 그 진술을 현재 인용한 주장을 작성자 handle·인식 상태와 함께 고정 표지 `Team interpretation (written by the team, not a client statement)`로 따로 보인다. 인용이 없으면 `No team interpretation recorded`를 보인다.

## Boundaries & Constraints

**Always:**

- 이름 표기:
  - `[E1]`: 엔트리 1(`story-client-relay-tracer-plan.md`)이 작업 트리에 구현한 이름이다. 커밋되지 않았지만 이름은 확정이다. 근거 파일은 `crates/*/src/client_relay.rs`, `crates/web/src/client_relay.rs`, `e2e/support.ts`의 client relay 절이다.
  - `[E3]`: 엔트리 3 계획(`story-context-changing-statement-plan.md`, 승인, 미구현)에만 있는 이름이다. 그 계획을 계약으로 삼는다. 구현된 이름이 다르면 실제 이름을 따르고 Plan Change Log에 적는다.
  - `[E2]`: 엔트리 2가 만들 topic 명령 ports 묶음이다. 아직 계획이 없다. 의견 명령은 그 묶음을 그대로 쓰고 새 ports struct를 만들지 않는다. 엔트리 2가 끝나지 않았으면 `ClientRelayPorts`[E1]를 쓴다.
  - `[P4]`: 이 계획이 새로 만드는 이름이다. plan-only다.
  - 표시가 없는 이름: HEAD(`4b4b382`) 코드에 있다.
- 승인된 결정은 그대로 구현한다.
  - D8: 팀 해석은 claim 주장이다. 이전 golden은 유지하고 새 golden 파일만 쓴다. 진술 인용만으로 검증된 사실이 되지 않는다. 기존 검증 규칙대로 `Verified fact`는 읽을 수 있는 자료 근거와 검토 결과가 필요하고, 인용은 근거(`MaterialCitation`)가 아니다.
  - D2: 모든 현재 구성원이 같은 의견·해석을 본다. 비구성원은 없는 사안과 같은 `not found`를 받는다. 이 에픽에서는 AI 맥락 조립에 진술을 넣지 않는다.
  - D4: 관련 여부와 상관없이 현재 구성원 누구나 의견을 기록하고, 해석 주장을 기록·검토한다.
  - D5: 의견도 기록자가 대상을 고를 때만 맥락을 바꾼다([E3] 경로).
  - 고객 진술·팀 해석·고객 수용은 섞지 않는다. 주장을 기록·검토·정정해도 진술 이벤트·본문·출처는 바뀌지 않는다. 진술을 기록해도 주장은 바뀌지 않는다.
- 고객 의견(domain `crates/domain/src/client_relay.rs`[E1]):
  - `ClientStatementKind::Opinion`[P4]은 unit 변형이다.
    - canonical은 기존 map 모양에 `kind: "Opinion"`만 넣는다. `question` 키는 없다.
    - serde 형태는 `"Opinion"`이다.
    - `Answer { question }` 바이트·serde(`{"Answer":{"question":1}}`)는 그대로다.
  - `evolve`[E1]의 `let ClientStatementKind::Answer { question } = recorded.kind;`는 match로 바꾼다. `Opinion`은 다음 진술 번호만 확인한다. `answers_to`[E1]은 의견을 내지 않는다(동등 비교, 테스트로 고정).
  - `ClientRelayState::opinions()`[P4]는 진술 번호 순서로 돌려준다. `statement(n)`[P4]는 번호로, `statement_by_id(id)`[P4]는 id로 찾는다.
  - `RecordClientOpinion { topic_id, statement_id, recorder, quote, speaker, channel, source_time_micros, recorded_at_micros, changes: Vec<ClientContextMark>[E3] }`[P4]
  - `pub fn decide_record_opinion(facts, state, context: &ClientContextFacts[E3], command) -> Result<ClientStatementRecorded, ClientRelayError>`[P4]. 판정 순서는 [E3] `decide_record_answer`에서 `NoSuchQuestion`만 뺀 것이다:
    1. `NotMember`
    2. `SaidAfterRecording`
    3. `TooManyContextTargets`
    4. `DuplicateContextTarget`
    5. `NoSuchContextTarget`
    6. `Conflict`(낡은 버전)
    7. `InvalidContentReference`
    8. 번호
  - 두 decide는 공통 비공개 단계를 같이 쓰고, 답의 기존 판정 순서·결과는 바꾸지 않는다.
  - `changes`가 빈 의견은 `changes: None`이다. 표시한 의견은 [E3] `context_cause`·`client_statement_source`·S-07/S-08/attention/5.8 원인 문장을 kind와 무관하게 그대로 쓴다.
- 의견 명령(`crates/application/src/services/client_relay.rs`[E1]):
  - 형태: `pub async fn record_client_opinion(ports, principal, RecordClientOpinionRequest { topic_id, command_id, quote, speaker, channel, source_time_micros, changes: Vec<ClientContextMark> })`[P4]. `observe::command("client_relay", "RecordClientOpinion", ..)`로 감싼다.
  - 흐름은 `record_inner`[E1](+[E3] 반응)와 같다:
    1. `person`(`Only a person can record client questions and answers.`)
    2. `block`/`line` 검증과 자정 날짜 검사. 문구는 답과 같다.
    3. [E3] 표시 개수·중복·version 0 순수 검증. port 호출은 0이다.
    4. key와 digest
    5. `member_snapshot`
    6. `fold_client_relay` + [E3] `ClientContextFacts`
    7. **여기서** `replayed`. 구성원 판정 뒤다.
    8. `now`
    9. id 발급: `statement_id` → 원문 ref → 진술자 ref → event id
    10. `decide_record_opinion`
    11. 표시가 있으면 [E3] 반응(`TopicContextAdvanced` + `reconsideration::react`의 모든 expected·이벤트)
    12. `commit_judged`
  - batch:
    - 표시가 없으면 expected는 정확히 [사안 `facts.version`, 중계 `state.version`]이다. `topic_guard: None`, 이벤트 1개, `content_writes` 2.
    - 표시가 있으면 [E3]의 선언·이벤트 순서를 그대로 따른다.
  - digest:
    - v1: `b"client-opinion-v1"` ‖ topic 16B ‖ lp(trim 원문) ‖ lp(trim 진술자) ‖ u8 채널 ‖ i64 BE `source_time_micros`
    - v2(표시 있음): `b"client-opinion-v2"` ‖ v1과 같은 필드 ‖ [E3] `client-answer-v2`와 같은 표시 인코딩
    - 같은 key에 다른 digest가 오면 `Conflict`다.
  - receipt: `ClientOpinionReceipt { statement: u64, context_topic_version: Option<u64> /*skip if none*/, cursor }`[P4]. 저장 receipt는 `{statement[, context_topic_version]}`이다. `ClientRelayReceipt`[E1]의 `question: u64`는 바꾸지 않는다.
  - 오류 매핑은 [E1]·[E3]와 같다.
- 팀 해석 인용(domain):
  - `crates/domain/src/claim.rs`의 `ClientStatementCitation { statement_id: Uuid, version: u64 }`[P4]. canonical map 키는 `statement_id, version`이다. claim 모듈은 client_relay를 참조하지 않는다. id는 그냥 Uuid다.
  - `version`은 진술 문안 버전이다. 이 엔트리에서는 모든 진술이 1이다. 엔트리 5의 정정이 버전을 올리고, 인용 버전 < 현재 버전이 재검토 사유가 된다.
  - `ClaimRecorded.interprets: Option<Vec<ClientStatementCitation>>`[P4]
    - `#[serde(default, skip_serializing_if = "Option::is_none")]`, canonical `enc.field("interprets", &self.interprets)`
    - `None` = 해석 아님. `Some(빈 목록)`은 만들지 않는다.
  - `ClaimReviewed.interprets: Option<Vec<ClientStatementCitation>>`[P4]. 같은 serde·canonical이다.
    - `None` = 인용 그대로. 기존 모든 검토와 5.x 이의 수용 검토가 여기에 해당한다.
    - `Some(목록)` = 교체. `Some(빈 목록)`은 인용 해제이며 present-empty로 인코딩한다.
  - `RecordClaim.interprets: Vec<ClientStatementCitation>`, `ReviewClaim.interprets: Option<Vec<ClientStatementCitation>>`[P4]
    - `decide_record`는 빈 목록을 `None`으로 바꾼다.
    - 두 decide 모두 version 0이면 기존 `InvalidContentReference`다.
    - `validate`의 근거 규칙은 바꾸지 않는다. 인용은 `evidence` 개수에 들어가지 않는다.
  - `claim::evolve`와 `services/workbench.rs` `Fold`의 `ClaimReviewed` arm은 `Some(list)`이면 교체한다(빈 목록이면 `None`). `None`이면 유지한다.
  - 번호 → id 해석은 `client_relay::cite_statements(state, topic_id, &[StatementCite { statement: u64, version: u64 }]) -> Result<Vec<ClientStatementCitation>, ClientRelayError>`[P4]가 한다. 순서:
    1. 개수 > `MAX_CITED_STATEMENTS = 8` → `TooManyCitedStatements`
    2. 같은 번호 두 번 → `DuplicateCitedStatement`
    3. version 0, 이 사안 중계 상태에 없는 번호, 진술의 `topic_id ≠ topic_id` → `NoSuchClientStatement`
    4. version ≠ 현재 버전(이 엔트리에서는 1) → `Conflict`
    5. 결과는 진술 번호 오름차순이다.
  - 새 Display[P4]:
    - `TooManyCitedStatements`: `Cite at most 8 client statements.`
    - `DuplicateCitedStatement`: `Cite each client statement only once.`
    - `NoSuchClientStatement`: `Choose client statements recorded in this topic's client relay (S-11).`
- 해석 명령(`crates/application/src/services/workbench.rs` `handle_workbench`). 기존 순서는 그대로다: digest → command guard → `topic_access` 허가 → `lookup_idempotent` → snapshot. 그래서 replay는 이미 허가 뒤다.
  - `RecordClaim` arm: `interprets`가 비어 있지 않을 때만 같은 snapshot을 `fold_client_relay`[E1]로 접고 `cite_statements`를 부른다. 오류 매핑:
    - 세 새 오류 → Display 그대로 `Invalid`
    - `Conflict` → `WorkbenchError::Conflict`
    - `OutOfOrder` → `Unavailable`
  - `ReviewClaim` arm: `Some(list)`만 같은 방식으로 검증한다. `None`은 읽지 않는다. `ResolveObjection`의 검토는 `interprets: None`이다.
  - 선언(AD-2 부록): 중계 stream은 선언하지 않는다. 판단 입력(진술 존재·버전 1)은 이 엔트리에서 append-only라 되돌려지지 않는다. 그래서 다른 구성원의 질문·진술 기록과 충돌하지 않는다. expected는 기존 claim 명령 그대로다. 엔트리 5가 정정으로 버전을 바꾸게 되면 그때 중계 stream을 선언한다(Design Notes 계약).
  - digest는 기존 `serde_json::to_vec(request)`이다. 새 wire 필드는 비거나 `None`이면 직렬화되지 않는다. 그래서 기존 요청의 digest·receipt는 같다.
- 읽기:
  - S-02(`WorkbenchService::read_reflected`): 첫 snapshot 하나에서 순수 계산만 한다. 본문 get과 snapshot은 늘지 않는다.
    - `TopicWorkbenchWire.client_statements`[P4]는 비면 생략한다. 이 사안의 모든 진술을 번호 오름차순으로 담고, `recorder`는 `services::member_name`으로 만든다. `workbench::handle`은 UUID로 떨어지므로 쓰지 않는다.
    - `ClaimWire.interprets`[P4]는 비면 생략한다. id를 번호로 바꾼 `{statement, version}`이다.
  - S-11(`ClientRelayService::read_reflected`[E1]): snapshot 1회 + 접근 재확인 1회 그대로다.
    - `ClientRelayWire.opinions`[P4]는 비면 생략하고, 진술 번호 내림차순이다.
    - 답과 의견마다 `interpretations`[P4]를 둔다. 비면 생략한다. 그 진술을 **현재** 인용한 주장을 주장 기록 순서(`premise::premise_graph(..).topic_claims()`)로 담는다.
    - 주장 본문은 [E3] `CachedContent`로 ref마다 1회만 읽는다. [E3] 후보와 공유한다.
    - 작성자는 `member_name`이다.
    - 모든 현재 구성원이 `read_at_micros`만 빼고 같은 JSON을 받는다.
- wire:
  - `crates/wire/src/client_relay.rs`[E1]:
    - `ClientStatementKindWire { Answer, Opinion }`(snake_case)[P4]
    - `RecordClientOpinionWire { command_id, topic_id, quote, speaker, channel, source_time_micros, changes: Vec<ClientContextMarkWire>[E3] /*default, skip if empty*/ }`(`deny_unknown_fields`)[P4]
    - `ClientOpinionResultWire { statement: u64, cursor: String, context_topic_version: Option<u64> /*skip if none*/ }`[P4]
    - `ClientRelayWire.opinions: Vec<ClientOpinionWire>`(skip if empty)[P4]
    - `ClientOpinionWire`[P4]는 `ClientAnswerWire`[E1]와 같은 필드다: `statement, quote, speaker, channel, source_time_micros, recorder, topic_version, recorded_at_micros` + [E3] `context_change`(skip if none) + `interpretations`.
    - `ClientAnswerWire.interpretations: Vec<ClientInterpretationWire>`(skip if empty)[P4]
    - `ClientInterpretationWire { claim_id: Uuid, version: u64 /*주장 현재 버전*/, text: String, state: String /*state_label*/, author: String }`[P4]
    - 엔트리 1·3의 키 집합은 의견·해석이 없으면 바뀌지 않는다.
  - `crates/wire/src/workbench.rs`:
    - `ClientStatementCitationWire { statement: u64, version: u64 }`[P4]
    - `WorkbenchActionWire::RecordClaim.interprets: Vec<ClientStatementCitationWire>`(`#[serde(default, skip_serializing_if = "Vec::is_empty")]`)
    - `WorkbenchActionWire::ReviewClaim.interprets: Option<Vec<ClientStatementCitationWire>>`(`default`, skip if none)
    - `ClaimWire.interprets: Vec<ClientStatementCitationWire>`(skip if empty)
    - `TopicWorkbenchWire.client_statements: Vec<ClientStatementCandidateWire>`(default, skip if empty)
    - `ClientStatementCandidateWire { statement: u64, version: u64, kind: ClientStatementKindWire, question: Option<u64>, recorder: String, source_time_micros: i64 }`[P4]
  - `crates/wire/src/impact.rs`[E3]: `ImpactClientStatementWire.question`을 `Option<u64>`(의견이면 `null`)로 바꾸고 `kind: ClientStatementKindWire`를 더한다. 답의 JSON 값은 그대로다.
  - 새 `ChangeKind`·`NotificationDecision`은 없다. 의견은 `client_relay`, 주장은 기존 `claim`이다.
- UI(정확한 문구는 Design Notes):
  - S-11: 새 의견 절과 폼, 진술마다 해석 블록을 둔다.
  - S-02: 주장 기록·검토 폼에 인용 fieldset을 둔다. 사안에 진술이 있거나 검토 대상 주장이 이미 인용했을 때만 보인다. 인용한 주장 기록에는 해석 표지와 S-11 링크를 둔다.
  - S-09[E3]: 의견 원인 문장과 의견 표지를 둔다.
  - 목록은 `ol/ul/li`이고 `article`은 쓰지 않는다. S-02 주장 자체는 기존 `article` 그대로다.
- live·성능:
  - S-11 live 종류는 [E3] `[Topic, ClientRelay, Claim, Agreement]` 그대로다. `Claim`이 해석을 갱신한다. 엔트리 3 구현에 `Claim`이 없으면 이 엔트리가 더한다. 300 ms debounce는 그대로다.
  - S-02 `TopicWorkbench` live 종류에 `ChangeKind::ClientRelay`를 더한다. 후보·인용 번호가 중계 사실에 기대기 때문이다. **`ClientRelay`가 깨운 읽기만** 300 ms 기다린다(`gloo_timers` 패턴). 기존 네 종류의 동작·지연은 그대로다.
  - S-02 읽기의 snapshot·본문 get 수는 그대로다. attention·공식 뷰·S-07·S-08의 live 종류와 요청 수도 그대로다.
- 명령 소유권(Added lessons):
  - 의견 controller는 S-11에서 언제나 mount된 `ClientRelayRecords`[E1]가 소유한다(질문 controller와 같은 자리). 폼 밖 `Recovery`가 보존된 **정확한** `RecordClientOpinionWire`(`changes` 포함)를 다시 보낸다. live 갱신·Reload는 unknown 요청을 지우지 않는다. 확정된 Conflict만 Reload 뒤 command id를 새로 만든다.
  - S-02 주장 폼은 기존 `WorkbenchForm`의 `retry` 계약을 쓴다. 같은 action이면 같은 command id이고, Reload는 Conflict일 때만 지운다. 웹은 고른 번호를 오름차순으로 넣어 같은 선택이 같은 action이 되게 한다. e2e가 응답 유실 → Reload → 같은 본문 재전송을 고정한다. 그 과정에서 폼이 다시 mount되어 보존 요청을 잃으면, 마지막 데이터를 유지하는 수정이 이 엔트리 범위다(Plan Change Log에 적는다).
- 세 backend(memory·PG·Turso)는 의견·해석 인용의 batch·멱등·conflict·rollback·decode에서 같은 결과를 내야 하고, 공용 conformance로 고정한다. README의 S-11·S-02 절과 e2e 목록·수를 갱신한다.

**Never:**

- 다음을 하지 않는다:
  - 진술 기록에 해석을 섞는다(D8-C).
  - `client_relay`에 해석 레코드를 둔다(D8-B).
  - 주장 명령이 중계 stream에 쓴다.
  - 진술 명령이 claim stream에 쓴다.
  - 주장의 기록·검토·정정·이의 수용으로 진술 이벤트·본문·출처를 바꾼다.
- 진술 인용을 `evidence`·`MaterialCitation`·`EvidenceUsed`·검증 근거로 세지 않는다. 인용만으로 `Verified fact`를 허용하지 않는다. 기존 검증 규칙·문구는 바꾸지 않는다.
- 다음 곳에는 진술 entity id·이벤트·content·구성원·계정 UUID를 싣지 않는다: S-02·S-11·S-09·결과 DTO·DOM·SSE·오류 문구. S-02 인용은 번호다. S-11의 UUID는 [E3] `context_targets`의 주장·불변 조건 id와 `interpretations[].claim_id`뿐이다. 둘 다 S-02가 이미 모든 구성원에게 주는 id다.
- 다른 사안 번호, 없는 번호, version 0을 구별되는 응답으로 만들지 않는다. 모두 같은 `NoSuchClientStatement`이고, 허가 뒤에만 나온다.
- 진술 본문·`interprets`를 `ContextAssembler` 입력·S-04 공유·attention 문장에 넣지 않는다(D2). 해석 주장 자체는 기존 주장 규칙대로 다룬다.
- 다음을 만들지 않는다: `claim_review_need` 새 사유, attention 항목(엔트리 5·9), 새 `DomainEvent`·`ChangeKind`·알림 종류, migration, projection 열, port 메서드, CLI 명령, 새 `#[allow(clippy::...)]`, `serde_json::Value`.
- 기존 golden hex, 엔트리 1·3 golden, 기존 이벤트 바이트, 기존 digest, 기존 e2e 단정·문구·DOM id를 바꾸지 않는다. 새 golden은 4개만 더한다.
- 이 엔트리 밖: 진술 정정·대체와 인용 재검토(5), 전달·무응답(6), 결과 검토 중계·수용(7·8), S-02 중계 요약·attention(9), 해석을 S-11에서 바로 쓰는 폼.

## I/O & Edge-Case Matrix

| Scenario | Input / State | Expected Output / Behavior | Error Handling |
|----------|--------------|---------------------------|----------------|
| 의견 기록 | 비관련 구성원 C가 S-11에서 의견(원문·진술자·Meeting·어제), 표시 없음 | 중계 `[ClientStatementRecorded{statement n, kind Opinion, changes None}]`, 쓰기 2, expected [사안, 중계], receipt `{statement:n}`, 사안 버전 그대로, 구성원 전원 `client_relay`, S-11 `client_opinion` 행 | 없음 |
| 표시한 의견 | 의견 + 주장 A(v1) 표시 | [E3] batch와 같음(`Recorded{Opinion, changes}` + `TopicContextAdvanced` + react), receipt `context_topic_version`, S-09 `Client statement n (a client opinion) changes the existing context.` | 없음 |
| 해석 주장 | 소유자가 S-02에서 `RecordClaim{interprets:[{2,1},{1,1}]}` | `ClaimRecorded{interprets: Some([s1 id v1, s2 id v1])}`(오름차순), expected는 기존 주장 명령 그대로(중계 stream 없음), S-11 두 진술 아래 해석으로 보임 | 없음 |
| 인용 없는 주장 | `interprets` 없음/`[]` | 기존과 같은 요청 JSON·digest·이벤트 바이트(`interprets` 키 없음) | 없음 |
| 검토 · 인용 유지 | `ReviewClaim` `interprets` 없음 | `ClaimReviewed` 키 없음, 인용 그대로, 주장 v+1, 진술 이벤트 무변화 | 없음 |
| 검토 · 교체/해제 | `Some([{1,1}])` / `Some([])` | 교체 / 해제(`interprets: []` 인코딩), S-11 해석 목록 갱신, 진술 무변화 | 없음 |
| 진술만으로 검증 | `Verified fact`·검토 결과·인용만, 자료 근거 없음 (기록/검토) | 쓰기 0 | Invalid(`verified facts require at least one readable evidence item`) / Invalid(`A verified fact requires readable evidence`) |
| 없는 진술 | 번호 999 / 다른 사안에만 있는 번호 / version 0 | 모두 같은 응답, 쓰기 0 | Invalid(`Choose client statements recorded in this topic's client relay (S-11).`) |
| 낡은 버전 | version 2 | 쓰기 0 | Conflict |
| 개수·중복 | 9개 / 같은 번호 두 번 | 쓰기 0 | Invalid(`Cite at most 8 client statements.` / `Cite each client statement only once.`) |
| 비구성원 | 비구성원·없는 사안의 의견·인용 주장 | 없는 사안과 같은 응답, 쓰기 0 | NotFound(`not found`) |
| replay 권한 | 성공 뒤 구성원에서 제거된 사람의 같은 요청(의견·주장) | replay 없음 | NotFound |
| 재시도 | 같은 command·같은 입력 / 같은 command·다른 인용 | 첫 receipt / commit 없음 | 없음 / Conflict |
| 무관한 쓰기 | s1 뒤 다른 구성원의 질문·진술 기록 vs 인용 주장 | 둘 다 commit | 없음 |
| 응답 유실 | 의견 또는 인용 주장 commit 성공, 응답 유실 | 보존 요청 재전송 → 같은 receipt/target, 진술·주장 1개 | 없음(S-11 `Outcome unknown…`, S-02 기존 `Outcome unknown: …`) |
| 다른 사안 | 사안 A의 의견·해석 | 사안 B S-11·S-02·알림 무변화 | 없음 |
| 옛 데이터 | 기존 ledger·golden(엔트리 1·3 포함) | 그대로 decode, `interprets`·`opinions` 없음, 진술마다 `No team interpretation recorded` | 없음 |

</intent-contract>

## Code Map

- `crates/domain/src/client_relay.rs`[E1]
  - `ClientStatementKind::Opinion`, canonical arm, `evolve` match, `opinions`·`statement`·`statement_by_id`
  - `RecordClientOpinion`·`decide_record_opinion`(공통 비공개 단계)
  - `StatementCite`·`cite_statements`·`MAX_CITED_STATEMENTS`, 오류 3종 + Display
- `crates/domain/src/claim.rs`
  - `ClientStatementCitation`(serde·`CanonicalEncode`)
  - `ClaimRecorded`·`ClaimReviewed`·`RecordClaim`·`ReviewClaim`의 `interprets`
  - `decide_record`·`decide_review` 매핑, `evolve` arm
- domain 구조체 literal(컴파일러가 찾음): `tests/workbench_golden.rs`(필드 `None`만, hex 무변경), `tests/objection.rs`, `tests/premise_links.rs`, `tests/workbench.rs` helper, `tests/client_relay.rs`[E1]
- `crates/domain/tests/client_relay_interpretation.rs`(새). 새 golden 4개:
  - `golden/client_relay_statement_recorded_opinion.canonical.hex`
  - `golden/workbench_claim_recorded_interprets.canonical.hex`
  - `golden/workbench_claim_reviewed_interprets.canonical.hex`
  - `golden/workbench_claim_reviewed_interprets_cleared.canonical.hex`
- `crates/application/src/services/client_relay.rs`[E1]
  - `record_client_opinion`·`RecordClientOpinionRequest`·`ClientOpinionReceipt`, digest v1/v2, 오류 매핑 arm
  - S-11 읽기의 `opinions`·`interpretations`
- `crates/application/src/services/workbench.rs`
  - `RecordClaim`/`ReviewClaim` arm의 인용 해석(`fold_client_relay` + `cite_statements`)
  - `Fold` `ClaimReviewed` arm
  - `read_reflected`의 `client_statements`·`ClaimWire.interprets`
- `crates/application/src/services/impact.rs`[E3] -- `resolve` arm의 의견 문장, `ImpactClientStatementWire.kind`·`question`
- `crates/application/src/lib.rs` -- 새 domain 타입·함수 re-export
- application 구조체·variant literal(컴파일러): `testkit/conformance/persistence.rs`(2), `.../persistence/officialization.rs`(2), `tests/{ai_session,premise_links,sharing}.rs`의 `ClaimRecorded`/`ClaimReviewed`, `WorkbenchActionWire::RecordClaim`/`ReviewClaim`를 쓰는 테스트 전부(`grep`으로 약 27개 파일)
- `crates/application/src/testkit/conformance/persistence.rs`(`mod client_relay_interpretation;`, [E3] `client_relay_context` 다음 호출), `.../persistence/client_relay_interpretation.rs`(새)
- `crates/adapters/tests/event_wire.rs` -- 의견 진술·`interprets` 있는 주장 두 종 round-trip, payload 키 = canonical 키. `crates/adapters/tests/pg_workbench.rs` literal
- `crates/adapters/src/legacy_identity.rs` -- doc에 "claim interpretation citations" 추가, 테스트 `claim_interpretation_references_do_not_acquire_legacy_rewrites`. `event_wire`·`ledger_codec` 동작 코드는 serde라 무변경이다.
- `crates/wire/src/client_relay.rs`[E1], `crates/wire/src/workbench.rs`, `crates/wire/src/impact.rs`[E3], `crates/wire/tests/envelope_round_trip.rs`(새 enum·DTO 키 집합)
- `crates/web/src/client_relay.rs`[E1]
  - 서버 함수 `record_client_opinion`, `impl Command for RecordClientOpinionWire`
  - 의견 절·폼·`OpinionRecord`, 의견 controller(`ClientRelayRecords`), 해석 블록, 렌더 테스트
- `crates/web/src/workbench.rs`
  - `TopicWorkbench` live 종류 + `ClientRelay` debounce
  - `WorkbenchForm` `#[props(default)] statements`, 인용 fieldset·선택 signal·action 사상
  - `server_field_errors` 문구 3개 → `Client statements`
  - 주장 기록의 해석 표지·링크, 테스트 literal
- `crates/web/src/official.rs`(테스트 `ClaimWire` literal), `crates/web/src/impact.rs`[E3](의견 표지·문장)
- 테스트:
  - `crates/application/tests/client_relay_interpretation.rs`(새)
  - `crates/application/tests/notifications.rs`(의견 행)
  - `crates/server/tests/client_relay_interpretation_access.rs`(새)
- `e2e/client-relay-interpretation.spec.ts`(새), `e2e/support.ts`(helper), `e2e/playwright.config.ts`(testMatch), `README.md`

## Tasks & Acceptance

**Execution:**

- [ ] domain -- 의견 변형, 인용 타입·필드, `cite_statements`, `decide_record_opinion`. 결정 표 테스트(`client_relay_interpretation.rs`):
  - golden 새 4개:
    - 의견: 엔트리 1 답 golden의 필드 + `kind: Opinion`
    - 기록: `workbench_claim_recorded` 필드 + `interprets [id(20) v1, id(21) v1]`
    - 검토: `workbench_claim_reviewed` 필드 + `Some([id(20) v1])`
    - 해제: `Some([])`
    - `interprets: None`인 같은 값이 기존 `workbench_claim_recorded`/`reviewed` hex와 같음을 `include_str!`(읽기만)로 단정한다. `regen_or_assert`는 새 파일에만 쓴다.
  - serde 모양: `"Opinion"`, `{"Answer":{"question":1}}` 그대로, `interprets` 없음 ↔ 키 없음
  - `evolve`: 의견 번호 연속, 의견은 `answers_to`에 없음, 없는 질문 답은 여전히 `OutOfOrder`
  - `decide_record_opinion` 8단계 순서. +1일 허용·+1일+1µs 거부
  - `cite_statements` 5단계 순서:
    - 경계: 8개 허용·9개 거부
    - 다른 사안 진술이 섞인 상태 → `NoSuchClientStatement`
    - 오름차순 정규화
  - claim:
    - 빈 목록 → `None`
    - version 0 → `InvalidContentReference`
    - 인용만 있는 `VerifiedFact` → `EvidenceRequired`(기록) / `EvidenceRequired`(검토)
    - `evolve` 교체·유지·해제
- [ ] application·persistence -- 의견 명령, 주장 arm 인용, `Fold`, S-02·S-11 읽기, re-export. conformance `client_relay_interpretation`:
  - 고정 TOPIC `Uuid::from_u128(0x6A400)`, `owner`·`second_principal`
  - raw seed: `TopicOpened`, second 구성원, owner 관련
  - second `record_client_opinion`(고정 ids·clock) → 중계 `load_events` = [Recorded{Opinion}]의 필드 전부·causation·`workbench_topic_of` Some. owner 질문·답 → 진술 2.
  - owner `handle_workbench` `RecordClaim{interprets:[{2,1},{1,1}]}` → claim stream `ClaimRecorded.interprets` = [s1, s2] 오름차순. 선언 stream에 중계 stream이 없다.
  - `ReviewClaim` `None` → 키 없음·인용 유지. `Some([])` → 해제.
  - 없는 번호·version 0 → `Invalid`, version 2 → `Conflict`, 인용만 있는 `Verified fact` → `Invalid`. 모두 쓰기 0.
  - snapshot을 고정한 뒤 다른 중계 쓰기 → 인용 주장 commit 성공
  - 의견 replay·다른 입력 `Conflict`. commit fault 모든 단계 rollback, 같은 batch 재시도가 같은 receipt.
  - 끝에 중계 stream 진술 이벤트 바이트가 주장 명령 전과 같고, 사안 stream 버전이 seed와 같다.
  - `ClientRelayService`의 `interpretations`와 `WorkbenchService`의 `client_statements`가 owner·second에게 같다.
- [ ] tests(application `client_relay_interpretation.rs`, memory):
  - I/O 표 전 행. 표시한 의견은 [E3] `assert_causes_open_reconsideration` 사본으로 확인한다.
  - 의견 batch 고정: expected 정확히 [사안, 중계], guard 없음, 이벤트 1개, `content_writes` 2, trim 저장
  - 사람 판정·입력 검증의 port 호출 0
  - 의견: 비구성원 응답 == 없는 사안 응답, 제거 뒤 replay `NotFound`
  - 주장:
    - 다른 사안에만 있는 번호의 응답 == 999 응답
    - 제거 뒤 같은 command replay `NotFound`(허가가 replay보다 앞섬)
  - 동시성(`hold_next_commit_at`): 인용 주장 vs 다른 구성원의 진술 기록은 둘 다 성공, 의견 vs 다른 중계 쓰기는 하나만 commit
  - S-11 읽기:
    - 의견 내림차순, 해석은 주장 기록 순서, 현재 인용만, 상태 라벨·handle·`a former member`
    - 구성원 간 동일
    - UUID ⊆ 주장·불변 조건 id
    - snapshot 1 + 재확인 1, 같은 ref 본문 get 1회
  - S-02 읽기:
    - `client_statements` 오름차순·`a former member`, `ClaimWire.interprets` 번호
    - 진술이 없으면 두 키 모두 직렬화 안 됨
    - snapshot·본문 get 수가 이 엔트리 전과 같음(세는 reader)
  - `notifications.rs`: 의견은 구성원 `ClientRelay`·비구성원 `None`, 인용 주장은 기존 `Claim`
- [ ] adapters·server:
  - `event_wire`·`legacy_identity` 테스트
  - `client_relay_interpretation_access.rs`. 계정: 소유자·관련 A, 관련 B, 비관련 C, 비구성원 E.
    - C의 의견이 성공하고 결과 키는 `cursor, statement`다.
    - E의 의견·인용 주장은 무작위 사안 UUID 응답과 같다.
    - 다른 사안 번호 응답 == 999 응답이고 문구에 UUID가 없다.
    - A·B·C의 S-11 JSON은 `read_at_micros` 외 같고, S-02 `client_statements`가 같고 UUID가 없다.
    - 엔트리 1·3 access 테스트의 S-11 UUID 허용 집합에 `interpretations[].claim_id`를 더한다(Plan Change Log).
- [ ] wire·web:
  - DTO·enum·키 집합 테스트, envelope round-trip
  - 의견 서버 함수·절·폼·controller, 해석 블록, S-02 fieldset·표지·링크, S-02 live 종류·debounce, S-09 의견 문장·표지
  - 렌더 테스트(`dioxus_ssr`):
    - 의견 없음 문구
    - 의견 li 표지·`data-record-kind`
    - 해석 있음/없음, 해석 li 4줄·링크 href
    - S-02 fieldset 표시 조건(진술 0 → fieldset 없음)·체크박스 이름 2종·검토 미리 선택
    - 인용 주장 기록 표지·링크 2종
    - unknown 뒤 의견 Recovery만 보이고 폼이 숨음, Reload가 unknown 요청을 보존하고 Conflict만 잊음
    - `article` 없음(S-11)
  - 클라이언트 검증: 9개 선택 → `Cite at most 8 client statements.`, 요청 0. 같은 선택은 순서가 달라도 같은 action이다.
- [ ] e2e·README -- Verification의 spec 3 시나리오, `support.ts` helper, config 등록, README S-11·S-02 절·목록·수

**Acceptance Criteria:**

- Given 관련 구성원 둘과 비관련 구성원, when 비관련 구성원이 질문 1에 고객 답(진술 1)을, 질문 없이 고객 의견(진술 2)을 기록하고 두 관련 구성원이 S-02에서 각각 진술을 인용한 주장을 기록하면, then 세 사람의 S-11이 새로고침 없이 다음을 보인다:
  - 답: `Client answer (client statement, verbatim)`
  - 의견: `Client opinion (client statement, verbatim)`
  - 그 아래 두 작성자의 `Team interpretation (written by the team, not a client statement)`를 인식 상태·handle과 함께 따로 보인다.
  - 사안 버전은 그대로다.
- Given 해석 주장, when 작성자가 검토로 상태를 바꾸거나 인용을 빼면, then S-11 해석 줄만 바뀐다. 진술의 원문·진술자·채널·날짜·기록자는 그대로다.
- Given 고객 진술만 인용하고 자료 근거가 없는 `Verified fact`, when 기록하면, then 기존 근거 문구로 거부되고 주장이 생기지 않는다.
- Given 다른 사안에만 있는 진술 번호, when 인용하면, then 없는 번호와 같은 응답으로 거부된다. 쓰기는 0이다.
- Given 의견 또는 인용 주장의 응답 유실, when Reload 뒤 복구(S-11) 또는 같은 제출(S-02)을 하면, then 원래 요청 본문 그대로 재전송되어 같은 결과를 받고 기록은 1개다.
- Given memory·PG·Turso, when conformance를 돌리면, then `client_relay_interpretation`이 같은 transcript다.
- Given 기존 golden·ledger 바이트(엔트리 1·3 포함), when 테스트를 돌리면, then 그대로이고 새 golden 4개만 더해진다. 기존 e2e는 바꾸지 않고 통과한다.
- Given PG·Turso compose, when 등록된 e2e 전체를 돌리면, then 43 spec(`existing` 42)·stack당 110 test가 모두 통과한다.

## Implementation Notes

- [E1]·[E2]·[E3] 이름을 구현 코드에서 확인했다. 의견 명령은 실제 `TopicCommandPorts`를 사용하며, 기존 `check_context_marks`·`ContextRecords`·`context_reaction`을 공유한다. 원문·진술자 검증은 trim 이전의 제어 문자 검사를 그대로 거친다.
- 의견은 기존 중계 이벤트의 `Opinion` 변형이며 질문 없이 같은 진술 번호를 쓴다. 표시 없는 의견은 사안·중계 stream만 선언하고, 표시한 의견은 답의 동일 batch 반응을 재사용한다. 의견 digest는 `client-opinion-v1/v2`, 저장 receipt는 별도 의견 모양이다.
- 주장 인용은 허가 뒤 기존 snapshot 안에서 번호를 id로 해석한다. 중계 stream 선언이나 본문 읽기를 늘리지 않는다. 기록의 빈 목록은 생략하고 검토의 유지·교체·해제를 구별하며, 진술 인용을 자료 근거로 세지 않는다.
- S-02 후보는 현재 handle(제거된 구성원은 `a former member`)과 번호·종류·날짜만 싣는다. S-11 해석은 현재 인용한 주장만 기록순으로 표시하며 `CachedContent`를 맥락 후보·표시와 공유한다. S-09는 답·의견 종류와 선택 질문 번호를 구별한다.
- domain·wire·application·공용 persistence conformance·adapter·서버 접근·web 렌더·브라우저 회귀 테스트를 추가했다. 새 canonical golden은 계획한 4개만 추가했다. README에는 S-02 인용·S-11 의견/해석 및 43 spec·42 baseline·110 test 수를 반영했다.
- 새 PG compose 브라우저 spec의 3개 시나리오가 통과했다. S-11 의견과 S-02 인용 주장 모두 응답 유실 후 Reload와 정확히 같은 요청 본문 재전송으로 같은 receipt/target을 받았다. 실제 S-02 폼은 Reload 동안 mount와 입력·인용 선택을 유지하므로 별도 생명주기 재구성은 필요하지 않았다.
- domain·wire·application 전체 테스트, web server 테스트, event-wire·legacy-identity, 관련 서버 접근 테스트, 실제 SSE library 테스트 31개, memory·PG·Turso 공용 conformance가 통과했다. workspace check·strict clippy와 wasm web clippy, fmt 검사를 수행했다. 브라우저 등록 목록은 실제 `--list`에서 43 파일·110 테스트로 확인했다. 실행별 명령·종료 코드·시간·원문 로그는 `/tmp/ideapot-entry64-opinion-20261105-050410/`에 남겼다.
- 요청된 PG compose 회귀를 각 spec 별도 invocation으로 실행하여 새 spec 포함 22 spec·61 테스트가 모두 통과했다(`client-relay`, `client-relay-context`, `topic-workbench`, `stale`, `withdrawal`, `offline-records`, `attachments`, `partial-perspective`, `answer-reuse`, `facilitation-mode`, `premise-links`, `objection`, `objection-ai`, `impact-review`, `consensus`, `attention-list`, `ai-stale`, `private-revision`, `invariant-impact`, `s07-reasons`, `live-updates`). 테스트용 compose 프로젝트는 `down -v`로 제거했다.
- 범위에 따라 전체 PG·Turso compose suite와 repo 전체 full gates는 오케스트레이터에게 남겼다. 이 작업의 targeted 검증은 모두 통과했으며 frontmatter의 `in-progress`와 frozen intent-contract는 유지했다. 기존 golden 변경은 없고 신규 파일 4개만 존재한다.
- 독립 리뷰의 medium 지적에 따라 `Review claim`의 인용 비교 기준을 최신 props가 아닌 편집 초안의 기준 인용으로 고정했다. 기준은 초안 버전과 함께 dirty 동안 유지하고 성공 또는 확정 Conflict 후 Reload로 clean 상태가 될 때만 최신 인용을 따른다. 기존 세 번째 브라우저 시나리오에 인용 교체·전체 해제 검토의 응답 유실, live 반영, Reload, 바이트 동일 재전송·원 receipt·검토 이력 1회 검증을 덧붙여 spec/test 수는 바꾸지 않았다.
- 리뷰 수정 후 fmt·workspace strict clippy·wasm web clippy·web server 테스트 280개가 통과했다. compose 이미지를 한 번 재빌드하고 PG에서 `client-relay-interpretation`·`topic-workbench`·`stale`·`attachments`·`epic-officialization`을 각각 실행하여 5 spec·12 테스트가 통과했다. 인용 교체와 해제 모두 live 반영 뒤 Reload해도 바이트 동일 요청과 원 receipt를 재사용하고 검토 버전/이력이 한 번만 증가함을 실제 브라우저에서 확인했다. `down -v` 완료; 검증 원문은 `/tmp/ideapot-entry64-reviewfix-20261105-063416/`에 보존했다.


## Plan Change Log

- 2026-11-05: 실제 코드에서 [E2] ports 이름은 `TopicCommandPorts`임을 확인하여 사용했다. [E3]의 표시·캐시·반응 이름은 기존 구현을 따랐다. 승인된 intent-contract는 수정하지 않았다.
- 2026-11-05: 진술의 현재 문안 버전을 한 곳에서 얻도록 `StatementRecord::version()`을 추가했다(이 엔트리에서는 1). `cite_statements`와 S-02 후보가 같은 버전 원천을 쓴다.
- 2026-11-05: S-09의 `kind` 추가에 맞춰 엔트리 3의 기존 domain 밖 테스트와 `client-relay-context.spec.ts`의 정확한 키 집합에 `kind`를 추가하고 답의 `question = 1`·`kind = answer`를 함께 고정했다. 기존 단정을 제거하거나 약화하지 않았다.
- 2026-11-05: 엔트리 1·3 서버 접근 테스트의 S-11 UUID 허용 집합을 기존 맥락 후보 id와 `interpretations[].claim_id`의 합집합으로 명시했다. 진술·이벤트·content·구성원 UUID 금지는 유지한다.
- 2026-11-05: 기존 S-11 질문 unknown-outcome 렌더 테스트의 “form/details 없음” 검사를 질문 절로 한정했다. 새 독립 의견 폼이 질문 복구 동안 계속 보인다는 양성 단정을 더했으며, 질문 폼 숨김·정확한 요청 보존·Conflict 후 복구 규칙 검사는 유지했다.
- 2026-11-05: 첫 실제 브라우저 실행이 S-02 인용 체크박스 날짜의 불필요한 ` UTC` 접미사를 발견했다. 승인 문구에 맞게 UI와 렌더 테스트를 고쳤고 e2e 기대값은 바꾸지 않았다. 이 실제 결함 수정의 검증을 위해 오케스트레이터가 compose 이미지 추가 빌드를 승인했다(최초 1회 제한의 예외).
- 2026-11-05: 독립 리뷰 [medium][patch]의 검토 인용 unknown-outcome 복구 결함을 수정했다. `Some(교체/빈 목록)`이 live/Reload 후 `None`으로 재계산되어 새 command id를 만들지 않도록 기준 인용을 초안 상태에 보존한다. 기존 브라우저 시나리오를 확장했으므로 README 수는 43/42/110 그대로이며 복구 설명을 보강했다.


## Review Triage Log

- [medium][patch] 주장 검토의 인용 교체·해제 뒤 응답이 유실되면 최신 props와 비교해 요청 action이 달라지는 문제 — 초안 인용 baseline 보존으로 수정. 기준 로직 unit test와 기존 e2e 세 번째 시나리오에 교체·해제 양쪽의 live→Reload→정확 재전송·원 receipt·검토 버전/이력 불변 검사를 추가했다.


## Design Notes

- **의견을 같은 이벤트의 kind로 두는 이유(엔트리 1 golden·digest 호환):**
  - `ClientStatementKind`는 엔트리 1에서 이미 canonical map(`kind`, `question`)이다. 변형을 더해도 `Answer` 바이트는 그대로다. 그래서 엔트리 1 golden 2개·[E3] golden 2개·기존 ledger가 그대로이고, 새 golden은 의견 1개뿐이다.
  - 진술 번호(엔트리 1 "진술 번호는 엔트리 4의 의견도 함께 쓴다")를 공유한다. [E3] `changes`·`context_cause`·`client_statement_source`와 엔트리 5의 정정·대체가 진술 하나의 모양만 다루면 된다.
  - 별도 이벤트(`ClientOpinionRecorded`)를 두면 nested arm·`topic_id()`·canonical·`evolve`와 [E3] 원인 유효성·S-09·엔트리 5에 두 번째 경로가 생긴다. 이벤트 수준에서 얻는 구분은 없다. 표지는 읽기에서 kind로 정한다.
  - 답 digest(`client-answer-v1/v2`)는 그대로다. 의견은 자기 접두(`client-opinion-v1/v2`)와 command_type `RecordClientOpinion`을 쓴다. 그래서 같은 command id로 답과 의견이 섞이지 않는다(key의 command_type이 다르다).
- **팀 해석의 모양(D8-A):**
  - 인용은 주장 상태의 일부라서 `ClaimRecorded`와 `ClaimReviewed`에 있다. 검토가 인용을 바꾸지 않으면 `None`이라 기존 검토·이의 수용 이벤트와 바이트가 같다.
  - `version`을 지금 싣는 이유: AD-7 "어느 문안을 해석했나"를 고정하고, 엔트리 5가 새 golden 없이 "인용한 진술이 바뀜"(인용 버전 < 현재 버전)을 계산하게 한다.
  - 요청은 번호다. S-11·S-02에 보이는 것이 번호이고 진술 id는 어떤 DTO에도 없기 때문이다. 같은 snapshot에서 번호를 id로 바꾼다. 그래서 다른 사안의 id를 넣을 길이 wire에 없다. 다른 사안 번호는 이 사안에서 같은 번호를 찾을 뿐이고, 없으면 없는 번호와 같은 응답이다.
  - 주장 폼·`ContributionForm::Opinion`(팀이 쓴 '의견' 형식)은 고객 의견과 다른 개념이다. 이름을 바꾸지 않는다. 화면은 고객 쪽을 늘 `Client opinion (client statement, verbatim)`으로 부른다.
  - 인용은 형식·인식 상태와 무관하게 모든 주장에 허용한다. `Verified fact`는 기존대로 자료 근거가 따로 필요하다.
- **guard 분석(AD-2 부록, "unrelated writes conflict"):**
  - 의견은 엔트리 1 답과 같은 두 stream을 선언한다(표시하면 [E3] 선언).
  - 인용 주장은 기존 주장 명령과 같다. 중계 stream을 선언하지 않는다. 진술 존재와 버전 1은 이 엔트리에서 되돌릴 수 없는 사실이다. 다른 구성원의 질문·답·의견 기록과 충돌하지 않으며, 테스트로 고정한다.
  - 엔트리 5 계약: 정정이 진술 버전을 바꾸게 되면 인용을 판정하는 주장 명령이 중계 stream을 선언한다.
- **replay 순서:**
  - 의견: 사람 판정 → 순수 검증 → guard·snapshot·구성원 → replay → 상태 판정
  - 인용 주장: 기존 `handle_workbench`대로 guard → `topic_access` 허가 → replay → snapshot → arm 판정. 인용 오류 문구는 허가 뒤에만 나온다. 진술은 지워지지 않으므로, replay 뒤 판정이 성공했던 요청을 거꾸로 막는 일은 없다.
- **누가 무엇을 보나(존재·개수·타이밍 oracle 점검):**
  - 진술은 모든 구성원이 S-11에서 본다(D2). 후보 목록은 번호·종류·질문 번호·날짜·기록자 handle뿐이다. 원문은 S-02에 싣지 않는다(본문 get 0).
  - 해석 주장은 모든 구성원이 S-02에서 이미 보는 주장(본문·상태·작성자)이다. S-11은 근거 자료를 보이지 않는다. 그래서 Only-me 자료 제목·id가 S-11에 나올 길이 없다.
  - 보는 사람마다 다른 필드는 새로 만들지 않는다.
  - 기록자·작성자는 `member_name`이다. 제거된 사람은 `a former member`이고 UUID fallback은 없다. S-02 `handle()`의 UUID fallback은 후보에 쓰지 않는다.
- **S-11 DOM·문구**(e2e가 그대로 쓴다. `{s}` = 진술 번호, `{i}` = 해석 순번 1부터, `{date}` = `utc_date`, `{utc}` = `utc`):
  - 질문 절 뒤에 둔다. `section#client-opinions[aria-labelledby="client-opinions-heading"]`, h2#client-opinions-heading `Client opinions`.
  - 폼:
    - `details` summary·form 이름 `Record a client opinion`
    - `p#client-opinion-help` `Record what the client said on their own, not as an answer to a kept question, in their own words. Your handle is shown as the recorder, and the record is visible to every topic member. The client has no account here: who said it is display text.`
    - 입력은 답 폼과 같은 `Client's words (verbatim)`·`Who said it (client side)`·`Channel`·`Said on (UTC date)`와 [E3] `fieldset#client-opinion-changes`(legend·도움말·후보·문구는 [E3] 답 폼과 같고 id 접두만 `client-opinion`)다.
    - 버튼 `Record opinion`(처리 중 `Recording…`)
    - 성공 `p#client-opinion-result[role=status][tabindex=-1]`: 표시 없으면 `Client opinion recorded as statement {s}.`, 표시 있으면 `Client opinion recorded as statement {s}. It changed the existing context at Topic v{t}.`
    - 실패 `p#client-opinion-error[role=alert]`, field error scope `client-opinion`
    - 복구: 이유 `Record opinion again to confirm sends your earlier request unchanged; it cannot record a second opinion.`, 버튼 `#client-opinion-recovery` `Record opinion again to confirm`(처리 중 `Confirming opinion…`)
    - 실패 규칙은 엔트리 1 그대로다.
  - 목록:
    - 의견이 없으면 `p#client-opinions-none` `No client opinions in this topic yet.`
    - 있으면 `ol#client-opinions-list`(최신순) > `li#client-statement-{s}[data-record-kind="client_opinion"]`: `p#client-statement-{s}-kind` `Client opinion (client statement, verbatim)`, 그 뒤 quote·source·recorder 줄과 [E3] 맥락 줄은 답과 같은 id·문구다.
  - 해석 블록(답·의견 li 끝, [E3] 맥락 줄 뒤):
    - h4#client-statement-{s}-interpretations-heading `Team interpretations`
    - 없으면 `p#client-statement-{s}-interpretations-none[data-record-kind="no_team_interpretation"]` `No team interpretation recorded`
    - 있으면 `ul#client-statement-{s}-interpretations` > `li#client-statement-{s}-interpretation-{i}[data-record-kind="team_interpretation"]`:
      - `p#…-label` `Team interpretation (written by the team, not a client statement)`
      - `p#…-text.whitespace-pre-wrap` `{주장 본문}`
      - `p#…-by` `{state} · Written by {author} · claim v{version}`
      - `a#…-claim` `Open the claim (S-02)` → `/topic/{topic_id}#claim-{claim_id}`
  - S-02에서 온 링크(`#client-statement-{s}`)는 [E3]의 첫 적용 읽기 1회 hash 스크롤을 쓴다.
- **S-02 DOM·문구:**
  - 인용 fieldset. `Record claim`·`Review claim` 폼에서 `Readable evidence` fieldset 뒤에 둔다. `Resolve objection`에는 두지 않는다. `statements`가 비어 있고 검토 대상의 인용도 없으면 렌더하지 않는다.
    - legend `Client statements this claim interprets (optional)`
    - `p` `Citing a client statement records this claim as the team's interpretation of what the client said. A citation is not evidence: a verified fact still needs readable evidence. The client's words on the client relay (S-11) do not change.`
    - 검토 폼에서만: `p` `Current citations start selected. Unchecking removes a citation; the client statement itself does not change.`
    - 체크박스 접근 이름(번호 오름차순):
      - 답: `Client statement {s} — client answer to question {q} · said on {date} · recorded by {recorder}`
      - 의견: `Client statement {s} — client opinion · said on {date} · recorded by {recorder}`
    - field error 이름 `Client statements`. 9개 이상 고르면 `Cite at most 8 client statements.`
    - action 사상:
      - 기록: `interprets` = 고른 `{statement, version}` 오름차순
      - 검토: 선택 집합이 현재 인용과 다를 때만 `Some(오름차순)`, 같으면 `None`(키 없음)
  - 인용한 주장 `article#claim-{id}`, 근거 링크 뒤:
    - `p#claim-{id}-interpretation[data-record-kind="team_interpretation"]` `Team interpretation (written by the team, not a client statement) of:`
    - `ul#claim-{id}-interprets` > li > `a` `Client statement {s} (client answer to question {q})` / `Client statement {s} (client opinion)` → `/topics/{topic_id}/client-relay#client-statement-{s}`. 종류·질문 번호는 `client_statements`에서 찾는다.
- **S-09 문구(의견, [E3] 확장):** 원인 li `Client statement {s} (a client opinion) changes the existing context.`, 블록 첫 줄 `Client opinion (client statement, verbatim)`. 답의 문구는 [E3] 그대로다.
- **exhaustive-match·필드 확장 체크리스트(새 `DomainEvent` 없음):**
  - 컴파일러가 강제하는 곳:
    - `ClientStatementKind` 매치: canonical, `evolve`, S-11 읽기, [E3] `impact.rs` `resolve`, wire 사상
    - `ClientRelayError` 매치: application 오류 매핑 2곳(의견, 주장 arm)
    - `ClaimRecorded`·`ClaimReviewed`·`RecordClaim`·`ReviewClaim` literal: Code Map 목록
    - `WorkbenchActionWire::RecordClaim`/`ReviewClaim` literal: application·adapters·web 테스트
    - `ClaimWire`·`TopicWorkbenchWire` literal: web·wire 테스트
  - 컴파일러가 강제하지 않는 곳(리뷰로 확인):
    - `answers_to`의 동등 필터
    - `request_digest`(serde skip으로 무변경)
    - `attention/items.rs` `ClaimRecorded { .., }` 패턴
    - `ContextAssembler`의 claim fold(인용 무시)
    - `premise::ClaimFacts`
    - [E3] `client_statement_source`(kind 무관)
    - 알림 표(의견 = 기존 `ClientRelay` arm)
  - event_wire round-trip(의견, `interprets` 기록·검토·해제), legacy identity 테스트, 새 golden 4개만
  - `cargo check --workspace --all-targets --features ideapot-adapters/pg,ideapot-adapters/turso`로 나머지를 찾는다.
- **프라이버시 리뷰 체크리스트:**
  1. S-02·S-11·S-09·결과 DTO·DOM·SSE·오류 문구에 진술·이벤트·content·구성원 UUID가 없는가. S-02 인용이 번호인가.
  2. 다른 사안 번호·없는 번호·version 0이 같은 응답이고, 허가 뒤에만 나오는가.
  3. 인용이 근거·검증으로 세지지 않는가.
  4. 후보·해석의 이름이 `member_name`인가.
  5. 진술 본문·인용이 AI prompt·`EvidenceUsed`·S-04·attention에 들어가지 않는가.
  6. 의견 명령의 순수 검증이 port 호출 0이고 replay가 구성원 판정 뒤인가.
  7. e2e 누출 검사가 자기가 입력한 것을 찾지 않는가.
- **성능(PG advisory lock):**
  - 의견 명령은 snapshot 1회 + 순수 fold + commit이다.
  - 인용 주장은 기존 snapshot에 순수 fold만 더한다(인용이 있을 때만).
  - S-02 읽기는 snapshot·본문 get 수가 그대로다. 후보는 이벤트 필드와 handle뿐이다.
  - S-11은 해석 주장 본문을 ref마다 1회만 읽는다([E3] 캐시 공유).
  - 중계 쓰기마다 열린 S-02가 한 번 다시 읽는다. 300 ms로 묶이고, 사람 속도의 기록이다.
- **e2e 주의(이전 리뷰 교훈):**
  - S-02 폼은 `form(page, "Record claim")`·주장 article 안의 `form(.., "Review claim")`로 연다. 체크박스는 `getByRole("checkbox", { name, exact: true })`로 찾는다.
  - 한 화면 commit 뒤에는 다른 화면의 `clientRelayRead`[E1]·S-02 읽기가 그 상태를 반영할 때까지 기다린다.
  - "없음" 단정은 같은 화면의 양성 대조 뒤에 한다.
  - 시각 줄은 `/ · .+ UTC$/`로 맞추고, `read_at_micros`는 정규화한다.
  - 기존 spec의 `settledTopicText`·`innerText` 캡처를 grep한다. 진술이 없는 사안의 S-02 DOM은 바뀌지 않는다(fieldset·표지는 조건부).
- **다른 엔트리와의 계약:**
  - 5: `claim::ClientStatementCitation.version`과 `Fold`의 현재 인용으로 "인용한 고객 진술이 바뀜" 사유와 인용 주장 작성자를 찾는다. 정정·대체가 인용된 진술이면 [E3] 원인으로 전진한다. 그때 주장 명령이 중계 stream을 선언한다.
  - 9: 의견도 [E3] `context_cause`로 attention 항목을 만든다.
  - 11: KF-1 5단계의 의견·해석 분리는 이 화면·문구를 쓴다.
- **이 엔트리에 없는 것:** Never 마지막 줄, S-11에서 해석을 바로 쓰는 폼, 과거 인용 이력 표시(S-02 검토 이력은 그대로). deferred-work에 새 항목은 더하지 않는다.
- **남는 위험:**
  - 의견·답 controller·`Recovery`·`OutcomeLine` 사본이 하나 더 늘어난다(엔트리 10 후보).
  - S-02 주장 폼은 폼 밖 복구 버튼 없이 "같은 요청 재제출"에 기대는 기존 계약 그대로다.
  - 인용은 번호·버전만이라, 엔트리 5 전에는 진술이 바뀌어도 재검토가 없다(정정 명령이 아직 없음).
  - 진술이 많은 사안에서 S-02 체크박스 목록이 길어진다.

## Verification

**Commands:** (`set -o pipefail`, run-owned 로그, `unset RUST_LOG`, `RUST_BACKTRACE=1`. 컨테이너에서 물려받은 `CARGO_TARGET_DIR=/mnt/build/cargo-magicpot`·`RUSTC_WRAPPER=/mnt/build/bin/sccache`·`SCCACHE_DIR=/mnt/build/sccache-magicpot`를 먼저 확인하고, 저장소 루트에 `target/`가 없는지 본다. cargo는 한 번에 하나만 실행한다.)

- `cargo check --workspace --all-targets --features ideapot-adapters/pg,ideapot-adapters/turso` -- expected: exit 0(match·literal 누락 없음)
- `cargo fmt --all` 뒤 `cargo fmt --check`, `cargo clippy --workspace --all-targets --features ideapot-adapters/pg,ideapot-adapters/turso -- -D warnings` -- expected: exit 0, 새 `#[allow(clippy::...)]` 0건
- 다음 테스트를 돌린다 -- expected: exit 0(기존 golden 무변경, 새 golden 4개 통과):
  - `cargo test -p ideapot-domain`, `-p ideapot-wire`, `-p ideapot-application`
  - `-p ideapot-adapters --test event_wire`, legacy identity(`-p ideapot-adapters --features pg --lib legacy_identity`)
  - `-p ideapot-web --features server`
  - `-p ideapot-server --features test-kit --test client_relay_interpretation_access --test client_relay_access --test client_relay_context_access` + SSE 테스트
- PG conformance(`DATABASE_URL=postgres://postgres:postgres@127.0.0.1:55434/postgres cargo test -p ideapot-adapters --features pg --test pg_persistence_conformance -- --ignored`)·Turso conformance(`cargo test -p ideapot-adapters --features turso --test turso_persistence_conformance`) -- expected: exit 0(`client_relay_interpretation` 세 backend 같은 transcript)
- `cargo clippy -p ideapot-web --features web --target wasm32-unknown-unknown -- -D warnings` -- expected: exit 0
- targeted PG compose e2e를 각각 별도 invocation으로 돌린다 -- expected: 통과:
  - 이 엔트리·중계: `client-relay-interpretation`, `client-relay-context`, `client-relay`, `impact-review`
  - S-02 주장 폼을 쓰는 spec: `topic-workbench`, `stale`, `withdrawal`, `offline-records`, `attachments`, `partial-perspective`, `answer-reuse`, `facilitation-mode`, `premise-links`, `attention-list`
  - 전체 텍스트·live: `live-updates`, `consensus`, `ai-stale`, `private-revision`, `invariant-impact`
  - 무관한 spec 여럿이 timeout으로 실패하면 `cat /proc/loadavg /proc/pressure/io`를 확인하고 부하가 낮을 때 다시 돌린다.
- 전체 PG·Turso compose suite(orchestrator) -- expected: 43 spec·`existing` 42·stack당 110 test 통과. README의 "42 spec files and 107 tests"를 "43 spec files and 110 tests"로, "runs the 41 baseline specifications"를 "42"로 바꾼다(엔트리 1·3 반영 뒤 수 기준).
- 새 `e2e/client-relay-interpretation.spec.ts`(`existing` project, config `testMatch`에서 `client-relay-context.spec.ts` 뒤). 공통 사항:
  - 계정은 `setupDecisionTopic`의 `tracer_owner`(소유자·관련), `tracer_observer`(관련), `tracer_consultant`(구성원·비관련)다. 세 `TRACER_*_PASSWORD`와 `IDEAPOT_CLI`가 필요하다.
  - 시나리오마다 자기 사안을 쓰고 `test.setTimeout(240_000)`이다. 날짜는 `new Date(Date.now() - 86_400_000).toISOString().slice(0, 10)`다.
  - helper(`support.ts`, 새):
    - 타입 `ClientOpinionResult`·`ClientOpinionCommand<P>`
    - `clientOpinions(page)` = `ol#client-opinions-list`
    - `fillClientOpinion(page, input & { marks?: string[] })`, `recordClientOpinion<P>(page, input)`
    - `interpretations(page, s)` = `ul#client-statement-{s}-interpretations > li`
    - `workbenchRead<T>(page, accept)`: 기존 비공개 `settledRead`로 `read_topic_workbench_reflected`를 읽는다.
    - `statementChoice(s, kind, q, date, recorder)`
    - 문구 상수 `teamInterpretation`·`noInterpretation`·`clientOpinionKind`·`noSuchStatement`·`tooManyStatements`·`duplicateStatement`·`workbenchUnknown`
    - [E3] `clientStatement(page, s)`를 재사용한다.
  1. **답·의견·두 구성원의 해석 분리, S-02 인용, 검토가 진술을 바꾸지 않음, 진술만으로는 검증된 사실 아님:**
     1. `setupDecisionTopic(browser, "client-interpretation", () => {})`
        - 소유자는 S-02에 머문다(`ready`). 기준값은 `[data-component="topic-workbench"] > header > p`의 `Purpose v{p} · Topic v{a}`다.
        - `Record claim` 폼에 `Readable evidence` group이 보이고(양성) `Client statements this claim interprets (optional)` group이 0개다.
     2. 컨설턴트는 S-02 링크로, 관찰자는 `openClientRelay`로 S-11을 연다. 컨설턴트 `probe`를 시작한다. 컨설턴트가 `poseClientQuestion(Q1)` → `recordClientAnswer(1, {quote: A, channel: "email"})`로 진술 1을 만든다.
     3. 컨설턴트 `recordClientOpinion({quote: O, speaker, channel: "meeting", date})`:
        - 요청 `payload.request` 키 정확히 `channel, command_id, quote, source_time_micros, speaker, topic_id`
        - 응답 키 정확히 `cursor, statement`, `{statement: 2}`
        - `#client-opinion-result` `Client opinion recorded as statement 2.`·`role=status`·focus
     4. 컨설턴트·관찰자 S-11(live):
        - `ol#client-opinions-list > li` id 정확히 `["client-statement-2"]`, `data-record-kind="client_opinion"`, `#client-statement-2-kind` = `Client opinion (client statement, verbatim)`, source `Said by {speaker} · Meeting · said on {date} UTC`, recorder `/^Recorded by tracer_consultant at Topic v{a} · .+ UTC$/`
        - `ul#client-question-1-answers > li` 정확히 1개(진술 1, `Client answer (client statement, verbatim)`)
        - 두 진술의 `-interpretations-none` = `No team interpretation recorded`. 양성(`ol#client-opinions-list`) 뒤 `#client-opinions-none` 0개다.
     5. 소유자 S-02(새로고침 없이, `live`):
        - 인용 group의 체크박스 이름이 정확히 `[statementChoice(1, "answer", 1, date, "tracer_consultant"), statementChoice(2, "opinion", null, date, "tracer_consultant")]`다.
        - `workbenchRead`의 `client_statements`가 `[{statement: 1, version: 1, kind: "answer", question: 1, recorder: "tracer_consultant", source_time_micros: t}, {statement: 2, version: 1, kind: "opinion", question: null, recorder: "tracer_consultant", source_time_micros: t}]`과 같고, 원소 키는 정확히 `kind, question, recorder, source_time_micros, statement, version`이다.
        - `Topic v{a}` 그대로다.
     6. 소유자 주장 P(`Claim`·`Conditional assumption`·조건, 진술 1 체크) `commit`:
        - `action.RecordClaim` 키 정확히 `body, condition, evidence, form, interprets, review_result, scope, state`
        - `interprets` toEqual `[{statement: 1, version: 1}]`
     7. 관찰자가 `/topic/{T}`에서 주장 Q(`Uncertainty`)를 진술 2 → 1 순서로 체크해 commit한다. `interprets` toEqual `[{statement: 1, version: 1}, {statement: 2, version: 1}]`(오름차순)이다. 그 뒤 `openClientRelay`로 돌아간다.
     8. 컨설턴트·관찰자 S-11(live):
        - `interpretations(page, 1)` 정확히 2개(기록순), 각 li `data-record-kind="team_interpretation"`, `-label` = `teamInterpretation`
          - li 1: text = P, `-by` = `Conditional assumption · Written by tracer_owner · claim v1`, `-claim` href `/topic/{T}#claim-{P}`
          - li 2: Q, `Uncertainty · Written by tracer_observer · claim v1`
        - `interpretations(page, 2)` 정확히 1개(Q). 양성 뒤 `#client-statement-1-interpretations-none` 0개
        - 읽기: 진술 1의 `interpretations` toEqual `[{claim_id: P, version: 1, text: P본문, state: "Conditional assumption", author: "tracer_owner"}, {claim_id: Q, …}]`, 키 정확히 `author, claim_id, state, text, version`
        - 두 읽기가 정규화 뒤 같고, `JSON.stringify(read).matchAll(uuids)` 집합 ⊆ {P, Q}다.
        - `before` = 진술 객체(`interpretations`·`context_change` 제외)를 저장한다.
     9. 컨설턴트 `/topic/{T}`:
        - `#claim-{P}-interpretation` 문구, `ul#claim-{P}-interprets a` 이름 정확히 `["Client statement 1 (client answer to question 1)"]`, href `/topics/{T}/client-relay#client-statement-1`
        - Q는 `["Client statement 1 (client answer to question 1)", "Client statement 2 (client opinion)"]`
        - `workbenchRead` P `interprets` = `[{statement: 1, version: 1}]`
     10. 소유자가 P를 `Review claim`으로 `Uncertainty`·결과로 검토한다. 진술 1 체크박스는 미리 체크되어 있다(양성).
         - `action.ReviewClaim` 키 정확히 `claim_id, condition, evidence, result, state, version`(`interprets` 없음)
         - 관찰자 S-11 li 1 `-by` = `Uncertainty · Written by tracer_owner · claim v2`
         - 진술 객체 == `before`
     11. 관찰자가 Q 검토에서 진술 2를 해제한다.
         - `interprets` toEqual `[{statement: 1, version: 1}]`
         - 컨설턴트 S-11(live)에서 진술 2 `-interpretations-none`이 보이고, 진술 1은 2개 그대로다.
         - 진술 객체 == `before`
     12. 컨설턴트 S-02 `Record claim`(`Verified fact`·검토 결과·진술 1만 체크, 자료 없음) → 버튼 클릭
         - alert `Not committed: verified facts require at least one readable evidence item. Your inputs are retained.`
         - `section[aria-label="Claims"] > article` 수 2 그대로. `reloadClientRelay` 뒤 진술 1 해석 2개
     13. SSE:
         - 컨설턴트 probe의 T 알림 kind 집합이 정확히 `["claim", "client_relay"]`이고, 각각 3개 이상이다(양성). 키는 `notificationKeys`다.
         - probe JSON에 A·O·P본문이 없다.
         - 소유자 S-02 `Topic v{a}` 그대로다.
  2. **인용 검증, 다른 사안 번호, 개수·중복·낡은 버전, 비구성원, replay 권한:**
     1. prepare(같은 `directory`):
        - 바깥 사안 X(소유자, 컨설턴트 구성원)
        - 바깥 사안 Y(소유자만)
        - `seedTopicAccounts`의 `accountId("tracer_owner")` → `ownerId`
     2. 컨설턴트가 X S-11에서 의견 2개(X의 진술 1·2)를, T S-11에서 의견 1개(T의 진술 1)를 기록한다.
     3. 컨설턴트 T S-02에서 진술 1을 인용한 주장 C를 `commit`한다. `submit_workbench` 요청 R과 결과를 잡아 둔다.
     4. R 본문을 새 `command_id`와 바뀐 `interprets`로 `replay`한다. 모두 `ok == false`다:
        - `[{statement: 2, version: 1}]`(X에만 있음)과 `[{statement: 999, version: 1}]`, `[{statement: 1, version: 0}]`의 `{ok, status, text}`가 deep-equal이고 `noSuchStatement`를 포함하며, `uuid`와 맞지 않는다.
        - `[{statement: 1, version: 2}]` → `conflict`
        - 1–9 → `tooManyStatements`
        - `[{1,1},{1,1}]` → `duplicateStatement`
        - R의 `command_id` 그대로·`interprets: []` → `conflict`(같은 key·다른 digest)
        - 그 뒤 `workbenchRead` 주장 1개, `reloadClientRelay` 진술 1 해석 정확히 [C]
     5. R의 `topic_id`를 Y로, 무작위 UUID로 바꾼 `replay`가 deep-equal이고 `not found`를 포함한다. `noLeaks(consultant, [Y 제목])`.
     6. replay 권한:
        1. CLI `admin topic-member remove --topic T --actor-id {ownerId} --member-handle tracer_consultant` → 컨설턴트 S-02 `Topic unavailable`(`cliLive`)
        2. R을 그대로 `replay` → `not found`(저장 receipt 아님)
        3. 소유자 `openClientRelay`: 진술 1 해석 정확히 1개
  3. **응답 유실 복구(S-11 의견·S-02 인용 주장)와 표시한 의견:**
     1. `setupDecisionTopic(browser, "client-interpretation-lost", () => {})`. 소유자·컨설턴트가 `openClientRelay`. 소유자 S-02 기준값 버전 a.
     2. 컨설턴트 `route("**/*record_client_opinion*")` → `route.fetch()` 뒤 `abort("failed")`(1회). 의견 폼에서 `Record opinion`을 누른다.
        - `#client-opinion-error` = `clientRelayUnknown`·`role=alert`
        - 잡은 본문 키 정확히 엔트리 1 답 키에서 `question`을 뺀 집합
        - 잡은 결과 `{statement: 1}`
     3. 소유자 S-11에 live로 `li#client-statement-1[data-record-kind="client_opinion"]`
     4. 컨설턴트 `reloadClientRelay` → 의견 1개. `#client-opinion-recovery` `Record opinion again to confirm`이 보이고, 오류 줄은 그대로이며, `Record a client opinion` disclosure는 0개다.
     5. 복구 클릭 → 응답 ok, `postData() === lost.body`, 결과는 잡은 결과와 같다. 결과 줄 `Client opinion recorded as statement 1.`·focus. 그 뒤 복구·오류 0개, `clientOpinions` li 정확히 1개.
     6. 컨설턴트 `/topic/{T}`, `route("**/*submit_workbench*")` fetch 뒤 abort(1회). 주장 P(`Conditional assumption`·조건·진술 1 체크) `Record claim` 클릭:
        - 폼 alert = `workbenchUnknown`(`Outcome unknown: the workbench could not confirm the result. Your inputs are retained; submit again to confirm (the same request is reused).`)
        - 잡은 본문 `interprets` `[{statement: 1, version: 1}]`
     7. 소유자 S-11(live) `interpretations(owner, 1)` 정확히 1개(P, `Written by tracer_consultant`)
     8. 컨설턴트가 `Reload workbench`를 누른다.
        - `#claim-{P}` 1개, 폼의 `Claim body` 값과 진술 1 체크가 그대로다(양성 보존).
        - `commit(consultant, record, "Record claim")` → `postData() === lost.body`, `target_id` == P, `Committed.`
        - P 본문 heading 정확히 1개. 소유자 S-11 해석 정확히 1개.
     9. 컨설턴트 S-11에서 `recordClientOpinion({…, marks: ["Claim: “P본문” (Conditional assumption)"]})`:
        - 요청 `changes` toEqual `[{claim: {claim_id: P, version: 1}}]`
        - 응답 키 정확히 `context_topic_version, cursor, statement`, `{statement: 2, context_topic_version: a + 1}`
        - `#client-statement-2` `data-context-change="marked"`
        - `openImpactReview`: 행 `impact-change-v{a+1}` 원인 li 정확히 `["Client statement 2 (a client opinion) changes the existing context."]`, `#impact-change-v{a+1}-client-statement > p` 첫 줄 `Client opinion (client statement, verbatim)`
        - 읽기 `changes[0].client_statement` toMatchObject `{statement: 2, kind: "opinion", question: null, recorder: "tracer_consultant"}`
- 영향받는 기존 spec -- expected: 무변경 통과. 진술이 없는 사안의 S-02 DOM·요청 JSON은 바뀌지 않는다. 엔트리 1·3 spec의 S-11 요청·응답·답 키 집합은 의견·해석이 없어서 그대로다. 엔트리 1·3 spec이 답 li 전체 텍스트를 고정 문자열로 비교하면 Plan Change Log에 적고 해석 줄만큼 기준을 보정한다(단정 약화 금지).
- 라이선스 deny와 NOTICE diff -- expected: exit 0(새 의존성 없음)
- `git diff --stat <baseline> -- crates/domain/tests/golden/` -- expected: 새 파일 4개만, 수정 없음

**Manual checks (if no CLI):**

- 인용 주장 batch를 테스트 출력으로 열어 다음을 확인한다:
  - expected에 중계 stream이 없는가
  - 이벤트가 claim stream 1개인가
  - `interprets`가 오름차순 `{statement_id, version: 1}`인가
- 검토(`None`) 이벤트 payload에 `interprets` 키가 없는가
- 의견이 있는 사안의 S-02·S-07·S-08·공식 뷰 JSON이 기록 전과 같은지 확인한다(`client_statements` 추가와 `read_at_micros` 제외).

## Plan Checkpoint — 설계 요약과 사용자 결정 기본값

**설계 요약:**

- 고객 의견은 `ClientStatementRecorded`의 새 kind `Opinion`이다. 엔트리 1의 답과 같은 출처 필드·진술 번호·[E3] 맥락 변경 표시를 쓰고, S-11의 별도 절과 폼 `Record a client opinion`으로 기록한다. 답 바이트·digest는 그대로다.
- 팀 해석은 주장이다.
  - `ClaimRecorded`·`ClaimReviewed`에 `interprets: Option<Vec<{statement_id, version}>>`를 둔다. `None`은 canonical에서 빠져 기존 golden이 그대로다.
  - S-02 폼은 S-11 진술 번호로 인용하고, 서버가 같은 snapshot에서 이 사안의 진술로 바꾼다. 다른 사안·없는 번호는 같은 거부다.
  - 인용은 근거가 아니어서 `Verified fact` 규칙은 그대로다.
- S-11은 각 진술 아래에 현재 인용한 주장을 고정 표지·작성자·인식 상태와 함께 따로 보인다. S-02 주장에는 해석 표지와 S-11 링크가 붙는다. 두 화면은 live로 갱신된다.

**사용자 결정 기본값** (D1–D8 밖의 설계 선택이다. 기본값을 먼저 적었다. 승인이 없으면 기본값으로 진행한다):

1. 의견의 표현 — 기본값: `ClientStatementRecorded`의 kind 변형 `Opinion`(같은 이벤트·출처 필드·진술 번호, 새 golden 1개). 대안: 별도 nested 이벤트 `ClientOpinionRecorded`(원인·S-09·정정 경로가 둘이 됨).
2. 의견 기록 위치 — 기본값: S-11 별도 절 `Client opinions`(최신순)와 전용 명령 `RecordClientOpinion`(digest `client-opinion-v1/v2`). 대안: 답 폼에 "질문과 무관" 선택지를 둔다.
3. 의견의 맥락 변경 — 기본값: 답과 같은 선택 표시 fieldset([E3] 경로)을 둔다. 대안: 의견은 맥락을 바꾸지 않는다(표시 없음).
4. 인용 내용 — 기본값: 이벤트에 `{statement_id, version}`을 싣고(이 엔트리에서 version은 늘 1), 요청은 `{statement 번호, version}`이다. version이 다르면 `Conflict`다. 대안: 번호만 받고 commit 시점 버전을 기록한다.
5. 인용 위치 — 기본값: S-02 `Record claim`·`Review claim` 폼에서만 인용한다. fieldset은 사안에 진술이 있거나 검토 대상이 이미 인용했을 때만 보인다. 대안: S-11 진술에서 '해석 주장 쓰기'로 S-02 폼을 미리 채워 연다.
6. 후보 표시 — 기본값: 번호·종류(질문 번호)·말한 날짜·기록자 handle만 보이고 원문은 없다(S-02 본문 get 0). 대안: 원문 80자 발췌를 보인다(진술마다 본문 get 2회).
7. 검토의 인용 의미 — 기본값: 필드가 없으면 그대로, 있으면 교체, 빈 목록이면 해제다. 웹은 바뀐 경우에만 보낸다. 대안: 검토마다 전체 목록을 보낸다(기존 검토 요청 키가 바뀜).
8. 개수·정규화 — 기본값: 주장당 1–8개, 중복 거부, 번호 오름차순으로 저장한다. 대안: 무제한 / 1–3개.
9. 동시성 선언 — 기본값: 인용 주장은 중계 stream을 선언하지 않는다(진술이 append-only). 엔트리 5가 정정으로 버전을 바꿀 때 선언을 더한다. 대안: 지금 선언한다(동시 중계 기록과 `Conflict`).
10. 인용할 수 있는 주장 — 기본값: 형식(Claim·Opinion·Insight)·인식 상태와 무관하게 모든 주장이다. `Verified fact`는 기존대로 자료 근거가 필요하다. 대안: `Verified fact`에서는 인용 금지 / 특정 형식만 허용.
11. S-11 해석 표시 — 기본값: 현재 인용한 주장만 주장 기록 순서로 보인다. 본문 전체·`{state} · Written by {author} · claim v{n}`·S-02 링크를 보이고, 없으면 `No team interpretation recorded`다. 과거 인용은 보이지 않는다. 대안: 해제된 과거 인용도 이력으로 보인다.
12. S-11 DTO의 주장 id — 기본값: `interpretations[].claim_id`로 S-02 `#claim-{id}`에 링크한다(S-02가 이미 주는 id, [E3] 선례). 대안: id 없이 S-02 머리로만 링크한다.
13. S-02 표시 — 기본값: 인용한 주장에 해석 표지 `Team interpretation (written by the team, not a client statement) of:`와 진술별 S-11 링크를 단다. 대안: 링크만 단다.
14. S-02 live — 기본값: S-02에 `ClientRelay` 종류를 더하고, 그것이 깨운 읽기만 300 ms debounce한다. 대안: S-02는 반응하지 않고 `Reload workbench`에 맡긴다.
15. S-11 live — 기본값: [E3]의 `Claim` 종류로 해석을 갱신한다(없으면 이 엔트리가 더함). 대안: 없음.
16. 재검토 표시 — 기본값: `claim_review_need`를 바꾸지 않는다(새 사유는 엔트리 5). 대안: 이 엔트리에서 '인용 진술 기록 뒤 미검토' 같은 표시를 더한다.
17. AI 맥락 — 기본값: 해석 주장은 기존 주장처럼 AI 맥락에 들어간다. 진술 원문·`interprets`는 넣지 않는다(D2). 대안: 해석 주장 전체를 AI 맥락에서 뺀다.
18. 응답 유실 — 기본값: S-11 의견은 stable controller와 폼 밖 `Recovery`(새 사본)로 복구한다. S-02 주장 폼은 기존 "같은 요청 재제출" 계약을 e2e로 고정하고 복구 버튼은 더하지 않는다. 대안: S-02 주장 폼에도 폼 밖 Recovery를 둔다(`WorkbenchForm` 재구성, 엔트리 10 후보).
19. [E3] S-09 wire 확장 — 기본값: `ImpactClientStatementWire.question`을 `Option<u64>`로 바꾸고 `kind`를 더한다(답 JSON 값은 그대로). 대안: 의견 전용 필드 `opinion: bool`.
20. 화면 문구 — 기본값: Design Notes의 영어 문구 전부. 특히 `Client opinion (client statement, verbatim)`·`Team interpretation (written by the team, not a client statement)`·`No team interpretation recorded`·후보 체크박스 이름이다. 대안: 사용자가 고친 문구(실제 고객 자료 반영 전 재확인 — envelope Decision).
21. e2e 범위 — 기본값: 3개 시나리오, 3개 계정 + 바깥 사안 2개. 엔트리 1·3 반영 뒤 43 spec·`existing` 42·stack당 110 test다. 대안: 시나리오 2개(응답 유실을 시나리오 1에 합침, +2 test).

## Auto Run Result

- 결과: built. 2026-11-06.
- 게이트(전부 통과): fmt, clippy(+s3/extract), workspace_test 1895 passed, local_blob, s3_blob, extraction, pg_ignored, conformance(memory/PG/Turso), xtask_verify, wasm_build, wasm_clippy, license, e2e_pg 110 passed, e2e_turso 110 passed.
- 리뷰: gpt-6.1-sol 리뷰어 1회, medium 1건(인용을 바꾸는 ReviewClaim의 응답 유실 복구에서 인용 기준선이 최신 props로 바뀜)을 패치하고 브라우저 회귀(교체·비움 두 경우)를 추가했다.
- 새 golden 4개(기존 golden 변경 없음), 새 이벤트 없음(`ClientStatementKind::Opinion`, `ClaimRecorded`/`ClaimReviewed`의 선택 필드 `interprets`), 마이그레이션·의존성 없음.
