---
title: '기존 맥락을 바꾸는 고객 진술의 영향 재검토와 재논의 열기'
type: 'feature'
ticket: '3'
created: '2026-11-04'
status: 'built'
baseline_revision: '74f4370033f84bffa68875eba451597b042e3888'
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
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-officialization-and-impact/story-premise-links-plan.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-officialization-and-impact/story-impact-review-plan.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-officialization-and-impact/story-reconsideration-plan.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-officialization-and-impact/story-execution-freeze-plan.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-officialization-and-impact/story-scope-objection-plan.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/architecture-ideapot-shared-context/architecture-ideapot-shared-context.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md'
warnings: ['oversized']
deferred: []
---

<intent-contract>

## Intent

**Problem:** 엔트리 1의 고객 답(`ClientStatementRecorded`)은 일부러 사안 맥락을 바꾸지 않는다. 그래서 고객이 기존 주장·불변 조건·결정을 뒤집는 말을 해도 정렬·표명이 그대로 현재이고, 공식 내용의 재논의(5.8)도 비가역 실행의 정지(5.9)도 열리지 않으며, S-09에 원인 행이 없다. 에픽 Done-when 2("고객 답이 기존 맥락을 바꾸면 영향 재검토로 이어진다")와 CAP-25를 만족하지 못한다. D5(사용자 승인 2026-11-04)는 이 판정을 기록자가 대상을 직접 고를 때만 하도록 정했다. AI 추론과 모든 진술의 자동 전진은 쓰지 않는다.

**Approach:** 엔트리 1의 답 기록 명령에 선택 입력 "이 진술이 바꾸는 기존 기록"을 더한다. 기록자가 이 사안의 주장·불변 조건·결정 가운데서 화면에 보인 현재 버전으로 1–8개를 고른다. 고른 대상은 진술 이벤트의 새 선택 필드 `changes`에 정규화해 남긴다. 고른 것이 하나라도 있으면 5.4·5.10 원인 어휘 확장 규약대로 새 원인 `ChangeCauseKind::ClientStatementRecorded`·`ChangeTarget::ClientStatement { id: statement_id }`를 더한다. 그리고 **같은 batch**에 다음을 넣는다: 중계 stream의 진술, 사안 stream의 원인 있는 `TopicContextAdvanced`(사안 +1), 5.8 `reconsideration::react`가 돌려주는 **모든** expected와 이벤트(공식 내용이 있으면 재논의 열림, 5.9 실행 정지). 기존 원인 읽기 경로(`causes_since`·`context_reason`·5.7 `impact.rs`)에 새 원인을 더해, S-07·S-08 사유, attention C1/C4, 5.8 재논의 원인 목록, S-09 원인 행(원문·진술자·채널·말한 날짜·기록자·고른 대상)이 별도 조립 없이 이 원인을 보이게 한다. S-11 진술과 S-09 행은 서로 링크한다. 고른 것이 없는 답은 엔트리 1의 batch·바이트·digest 그대로다.

## Boundaries & Constraints

**Always:**

- 이름 표기. `[E1]`은 엔트리 1 계획(`story-client-relay-tracer-plan.md`)에만 있는 이름이다. 지금 작업 트리에서 구현 중이고 커밋되지 않았다. 그 계획을 계약으로 삼고, 구현 결과 이름이 다르면 Plan Change Log에 적고 실제 이름을 따른다. `[E2]`는 엔트리 2가 만드는 topic 명령 ports 묶음이다. 이 계획의 명령은 그 묶음을 그대로 쓰며 새 ports struct를 만들지 않는다. 표시가 없는 이름은 HEAD(`d8365c4`) 코드에 있다.
- 승인된 결정은 그대로 구현한다.
  - D5: 맥락 변경은 기록자가 대상을 직접 고를 때만 생긴다. AI 추론이나 자동 판정은 없다.
  - D2: 모든 현재 구성원이 같은 내용을 본다. 비구성원은 없는 사안과 같은 `not found`를 받는다. AI 맥락 조립에 넣지 않는다.
  - D4: 관련 여부와 상관없이 현재 구성원 누구나 기록하고 표시한다.
  - 고객 진술·팀 해석·고객 수용은 섞지 않는다. 진술을 표시해도 주장이 검토·정정되지 않고, 불변 조건·결정 문안도 바뀌지 않는다. 그것은 각 모듈의 기존 명령으로 한다.
- 대상과 검증(domain 순수, `crates/domain/src/client_relay.rs`[E1]):
  - 요청 쪽 `ClientContextMark { Claim { id: Uuid, version: u64 }, Invariant { id: Uuid, version: u64 }, Decision { version: u64 /*wording version*/ } }`.
  - 기록 쪽 `ClientContextTarget { Claim { id, version }, Invariant { id, version }, Decision { id /*decision_stream_id(topic)*/, version /*wording version*/ } }`. canonical은 `ChangeTarget`과 같은 모양의 map `id`, `kind`(`"Claim"|"Invariant"|"Decision"`), `version`이다. serde 형태는 `{"Claim":{"id":..,"version":1}}`이다.
  - 판단 사실 `ClientContextFacts { claims: Vec<(Uuid, u64)>, invariants: Vec<(Uuid, u64)>, decision: Option<(Uuid, u64)> }`. application이 s1 snapshot 하나에서 만든다.
    - 주장: 이 사안의 `ClaimRecorded` 기록 순서(`premise::premise_graph(..).topic_claims()`)와 S-02 `ClaimWire.version`과 같은 값(`Fold::claims[id].version`)
    - 불변 조건: 사안 stream의 `TopicInvariantProposed` 순서와 `Fold::invariants[id].version`
    - 결정: `agreement::DecisionState.current`의 wording version과 `decision_stream_id(topic)`
    - 자료·핵심 질문·사안 목적·AI 산출물·다른 사안의 기록은 사실에 없다. 그래서 대상이 될 수 없다.
  - `RecordClientAnswer`[E1]에 `changes: Vec<ClientContextMark>`를 더한다. `decide_record_answer(facts, state, context: &ClientContextFacts, command)`로 매개변수 하나를 더하고, 모든 호출부를 옮긴다(엔트리 1 테스트 포함, 표시 없음 = `ClientContextFacts::default()`·빈 `changes`). 판정 순서:
    1. `NotMember`
    2. `NoSuchQuestion`
    3. `SaidAfterRecording`
    4. 대상 8개 초과 → `TooManyContextTargets`
    5. 같은 대상 두 번(같은 종류·id, 또는 결정 두 번) → `DuplicateContextTarget`
    6. 사실에 없는 id(종류가 다른 id, 다른 사안의 id, 자료 id, 결정 없이 결정 표시 포함) 또는 version 0 → `NoSuchContextTarget`
    7. 표시한 버전 ≠ 현재 버전 → `Conflict`(낡은 화면)
    8. `InvalidContentReference`
    9. 번호
  - 결과 `changes`의 값:
    - 빈 요청이면 `None`이다. 엔트리 1 이벤트와 바이트가 같다.
    - 그 밖에는 `Some(정규화 목록)`이다. 순서는 주장(기록 순서) → 불변 조건(제안 순서) → 결정이고, 버전은 현재 버전(= 표시한 버전)이다.
  - Display 문구:
    - `TooManyContextTargets`: `Mark at most 8 records the client's words change.`
    - `DuplicateContextTarget`: `Mark each claim, invariant or the decision only once.`
    - `NoSuchContextTarget`: `Choose what the client's words change from this topic's claims, invariants and decision.`
  - `evolve`[E1]은 `changes == Some(빈 목록)`이면 `OutOfOrder`다.
  - `pub fn context_cause(event_id: Uuid, recorded: &ClientStatementRecorded) -> Option<ChangeCause>`는 `changes`가 `Some`일 때만 원인을 만든다. 명령·읽기·엔트리 5·9가 이 함수를 같이 쓴다.
- 이벤트 필드. `ClientStatementRecorded`[E1]에 `#[serde(default, skip_serializing_if = "Option::is_none")] pub changes: Option<Vec<ClientContextTarget>>`를 더하고 canonical에 `enc.field("changes", &self.changes)`를 넣는다. `None`은 absent라서 엔트리 1 golden 2개와 기존 ledger 바이트는 그대로다(`DecisionProposed.premises` 선례). 새 `DomainEvent` 변형은 없다.
- 원인 어휘(`crates/domain/src/cause.rs`). 기존 변형의 바이트는 그대로다.
  - `ChangeCauseKind::ClientStatementRecorded`(tag `"ClientStatementRecorded"`)를 `ParticipationScopeAccepted` 뒤에 둔다.
  - `ChangeTarget::ClientStatement { id: Uuid /*statement_id*/ }`(map `id`, `kind: "ClientStatement"`)를 `ScopeObjection` 뒤에 둔다.
  - `valid_context_change` arm: `ChangeTarget::ClientStatement { .. } if kind == ClientStatementRecorded => id.is_none() && version.is_none()`. 다른 조합은 기존 `_ => false`다.
- 명령(`services/client_relay.rs`[E1] `record_client_answer`). 표시가 있는 경우만 아래가 달라진다. 표시가 없는 경로는 엔트리 1 그대로다.
  - 요청: `RecordClientAnswerRequest`[E1]에 `changes: Vec<ClientContextMark>`(요청 순서)를 더한다.
  - 순서:
    1. `topic_command::person`
    2. 순수 입력 검증. 엔트리 1 문구에 더해 표시 8개 초과, 중복, version 0을 본다. 문구는 위 Display 그대로 `Invalid`이고 port 호출은 0이다.
    3. key, digest
    4. `member_snapshot`
    5. `fold_client_relay`[E1]와 `ClientContextFacts`(순수, 같은 s1)
    6. **여기서** `lookup_idempotent`(구성원 판정 뒤에만 replay)
    7. `now`
    8. id 발급: `statement_id`, 원문 ref, 진술자 ref, 진술 event id
    9. `decide_record_answer`
    10. 표시가 있으면 아래 반응
    11. commit
  - 반응(5.10 `scope_objection::acceptance`와 같은 모양):
    1. s1 사안 stream 이벤트로 `TopicWorkbenchState`를 접는다.
    2. `topic::decide_advance_context(AdvanceTopicContext { material_id: None, material_version: None, cause: Some(context_cause(진술 event id, &recorded)), advanced_by: principal })`. 오류는 `Unavailable`이다.
    3. `reconsideration::react(ReconsiderationReactionInput { snapshot: &s1, topic_id, topic_version: facts.version + 1 /*checked_add, 넘치면 Conflict*/, causes: vec![그 원인] })`
    4. 반환된 **모든** `expected`(공식 stream은 언제나, 열림이면 실행 stream)와 **모든** `events`(열림·5.9 정지)를 그대로 batch에 넣는다. 호출부는 그 안을 따로 다루지 않는다.
  - batch(AD-2, `topic_guard: None`). 판단 입력은 모두 선언 stream 안에 있으므로 두 번째 snapshot은 없다.
    - expected는 정확히 다음과 같다:
      - 사안 stream `facts.version`. 구성원·불변 조건 버전의 근거이고, 쓰는 stream이다.
      - 중계 stream `state.version`
      - 고른 주장 stream마다 s1 stream 버전(`Fold::versions`). 정규화 순서를 따른다.
      - 결정을 골랐으면 `decision_stream_id(topic)`의 s1 버전
      - `react`의 expected 전부
    - 이벤트 순서: `[ClientStatementRecorded(중계 stream), TopicContextAdvanced(사안 stream), …react 이벤트]`
    - header:
      - 첫 이벤트 `causation_id` = command key. 나머지는 진술 event id다(AD-7 교차 모듈 반응).
      - `correlation_id` = command key
      - actor = principal
      - `recorded_at`은 모두 같은 `now`다.
    - `content_writes`는 엔트리 1 그대로 2개다(대상은 새 본문이 아니다).
  - digest:
    - 표시가 없으면 엔트리 1 `client-answer-v1` 바이트 그대로다.
    - 표시가 있으면 `b"client-answer-v2"` ‖ v1과 같은 필드 ‖ u64 BE 표시 수 ‖ 표시마다 u8 종류(0 Claim·1 Invariant·2 Decision) ‖ (Claim·Invariant만) 16B id ‖ u64 BE version이다. 요청 순서를 쓴다.
    - 같은 key에 다른 digest가 오면 `Conflict`다.
  - receipt: `ClientRelayReceipt`[E1]·저장 receipt에 `#[serde(default, skip_serializing_if = "Option::is_none")] context_topic_version: Option<u64>`(= `facts.version + 1`)를 더한다. 표시가 없으면 없다.
  - 오류 매핑: `TooManyContextTargets`·`DuplicateContextTarget`·`NoSuchContextTarget`은 Display 그대로 `Invalid`다. `Conflict`는 `WorkbenchError::Conflict`다.
- 원인 읽기(5.4·5.7·5.8·5.10 경로 재사용, 새 snapshot 0, `context_reason.rs`):
  - `pub(crate) fn client_statement_source(viewer, snapshot, cause) -> Option<(&ClientStatementRecorded, &RecordedDomainEvent)>`는 다음을 모두 만족해야 값을 돌려준다:
    - kind와 target이 맞다.
    - 보는 사람이 현재 구성원이다(`authorized_claim_correction`과 같은 보는 사람 기준 유효성. 제거된 사람·비구성원은 일반 문장).
    - header `event_id == cause.event_id`이다.
    - header `stream_id == client_relay_stream_id(topic)`이다.
    - 이벤트가 `ClientRelay(ClientStatementRecorded)`이고 `statement_id == target id`, `topic_id == topic`, `changes.is_some()`이다.
  - 이 함수를 `valid_cause`(material None·None)와 `resolve`에 연결한다.
  - 원인 문장: `Client statement {s} recorded by {recorder} changed the existing context at Topic v{t}.`
    - `t`는 carrier의 사안 버전이고, `{recorder}`는 `services::member_name`이다.
    - 원문은 싣지 않는다. 엔트리 9 attention의 "진술 본문 없는 항목"과 같은 기준이다.
  - 그래서 다음이 무변경 경로로 이 문장을 쓴다: S-07 무효화 사유, S-08 `DecisionContextChangeWire.reasons`, attention C1(`understanding_outdated`)·C4의 S-09 링크, 5.8 재논의 원인 목록과 `Opened reconsideration — …` 줄.
  - `workbench::cause_wire` arm 2개: `"ClientStatementRecorded"`, `ChangeTargetWire::ClientStatement { id }`. 이 carrier는 material None이라 `ContextChangeWire`·`AlignmentInvalidationWire`·`PrivateMaterialRevisionWire`로 나가지 않는다. 테스트로 고정한다.
  - `ai_impact::impacted_derivatives`에 `ChangeTarget::ClientStatement { .. } => false` arm을 더한다(D2·AD-5: AI 산출물은 고객 진술에 기대지 않음).
- S-09(5.7 `impact.rs`, 같은 snapshot):
  - `collect`의 원인 arm에서 고른 주장을 `group.claims`에 새 역할 `ImpactClaimRoleWire::ChangedByClientStatement`로 넣는다. 검토 상태는 기존 `ReviewNeeded`/`ReviewedSince` 규칙이다.
  - `resolve` arm:
    - kind는 `ImpactCauseKindWire::ClientStatementRecorded`이다.
    - 원인 문장은 `Client statement {s} (an answer to question {q}) changes the existing context.`이다.
    - `reason`·`changed_by`는 null이다(5.10처럼 변경자를 지목하지 않음).
    - `client_statement: Some(ImpactClientStatementWire)`를 싣는다.
  - 결정·공식·실행·사람 절은 5.7 규칙 그대로다. 결정 영향은 전제 hit가 없으므로 `Undetermined`이고, 5.8 재논의 줄이 붙는다.
  - `CachedContent`(`impact.rs`)를 `pub(crate)`(+ `new`)로 열어 S-11 읽기도 쓰게 한다.
- wire:
  - `crates/wire/src/client_relay.rs`[E1]에 더하는 것:
    - `ClientContextMarkWire { Claim { claim_id: Uuid, version: u64 }, Invariant { invariant_id: Uuid, version: u64 }, Decision { wording_version: u64 } }`(snake_case, externally tagged)
    - `RecordClientAnswerWire.changes: Vec<ClientContextMarkWire>`(`#[serde(default, skip_serializing_if = "Vec::is_empty")]`)
    - `ClientRelayResultWire.context_topic_version: Option<u64>`(skip if none)
    - `ClientContextTargetKindWire { Claim, Invariant, Decision }`
    - `ClientContextTargetWire { kind, version: u64, text: String /*그 버전의 발췌 160자*/ }`
    - `ClientContextChangeWire { topic_version: u64, targets: Vec<ClientContextTargetWire> }`
    - `ClientAnswerWire.context_change: Option<ClientContextChangeWire>`(skip if none)
    - `ClientRelayWire.context_targets: ClientContextCandidatesWire`. 모두 비면 생략한다. 내용은 `{ claims: Vec<ClientClaimCandidateWire { claim_id, version, text, state }>, invariants: Vec<ClientInvariantCandidateWire { invariant_id, version, text }>, decision: Option<ClientDecisionCandidateWire { wording_version, text }> }`이다.
    - 엔트리 1 키 집합은 표시·후보가 없으면 바뀌지 않는다.
  - `crates/wire/src/impact.rs`: `ImpactCauseKindWire::ClientStatementRecorded`(`Unverified` 앞), `ImpactClaimRoleWire::ChangedByClientStatement`, `ImpactChangeWire.client_statement: Option<ImpactClientStatementWire>`(skip if none, 다른 행 바이트 그대로). `ImpactClientStatementWire { statement, question, quote, speaker, channel: ClientChannelWire, source_time_micros, recorder: String, topic_version, recorded_at_micros, targets: Vec<ClientContextTargetWire> }`.
  - `crates/wire/src/workbench.rs`: `ChangeTargetWire::ClientStatement { id: Uuid }`.
  - 새 `ChangeKind`·알림 종류는 없다.
- S-11 읽기(`ClientRelayService::read_reflected`[E1], 같은 snapshot 1회 + 접근 재확인 1회):
  - 후보는 모든 현재 구성원에게 같다. 주장 본문 발췌·상태, 불변 조건 현재 문장 발췌·버전, 결정 현재 문안 발췌·wording version이다.
  - 표시한 진술의 대상은 표시한 버전의 문장을 보인다(불변 조건은 그 버전 문장, 결정은 그 wording 문안).
  - `context_change.topic_version`은 그 진술의 원인 carrier 사안 버전이다. 같은 `context_cause`로 carrier를 찾는다.
  - 본문은 `CachedContent`로 요청 안에서 ref마다 1회만 읽는다.
  - UUID는 `context_targets`의 `claim_id`·`invariant_id`뿐이다. S-02 `ClaimWire`·`InvariantWire`와 S-08 `premise_candidates`가 모든 구성원에게 이미 주는 엔티티 id다.
- UI(정확한 문구는 Design Notes):
  - S-11 답 폼 안에 선택 `fieldset`을 두고, 진술 아래에 맥락 변경 줄과 S-09 링크를 둔다.
  - S-09 행에 고객 진술 블록과 S-11 링크를 둔다.
  - S-11은 첫 적용 읽기 한 번만 `location.hash`(`client-statement-{s}`)로 스크롤한다(5.7 방식).
  - S-11 live 종류는 `[Topic, ClientRelay, Claim, Agreement]`다. 후보가 바뀌는 종류이고 300 ms debounce는 그대로다.
  - S-02·S-07·S-08·공식 뷰·attention의 live 종류와 요청 수는 그대로다.
- 명령 소유권(Added lessons):
  - 답 명령의 controller는 엔트리 1대로 질문 번호 key의 `QuestionItem`[E1]에 둔다.
  - 보존 요청은 `changes`를 포함한 **정확한** `RecordClientAnswerWire`다.
  - live 갱신(후보 목록 재구성)·Reload는 unknown 요청을 지우지 않는다. 확정된 Conflict(낡은 버전 포함)만 Reload 뒤 command id를 새로 만든다.
  - 폼 밖 복구 동작은 보존 본문을 그대로 다시 보낸다.
- 세 backend(memory·PG·Turso)는 표시한 batch·멱등·conflict·rollback에서 같은 결과를 내야 하고, 공용 conformance로 고정한다. README의 S-11·S-09 절, e2e 목록·수를 갱신한다.

**Never:**

- 표시하지 않은 답에는 사안 stream 이벤트, 원인, 재논의, 정지를 쓰지 않는다. expected는 엔트리 1의 [사안, 중계]보다 늘리지 않는다. 엔트리 1의 digest·golden·이벤트 바이트도 바꾸지 않는다.
- AI·규칙으로 대상을 추론하거나 제안하지 않는다. 모든 진술을 자동으로 전진시키지 않는다. 기록 뒤에 표시를 더하거나 바꾸는 명령을 만들지 않는다(정정·대체는 엔트리 5).
- 표시로 주장을 검토·정정하지 않고, 불변 조건·결정 문안을 바꾸지 않는다. `AlignmentInvalidated`, `PremiseChanged` 전진, `ArtifactImpactRecorded`를 쓰지 않는다. 사안 전체 guard를 쓰지 않는다.
- 다음 곳에는 진술·이벤트·구성원·계정·content UUID를 싣지 않는다: 결과·읽기 DTO·DOM·SSE·오류 문구·attention·원인 문장. 예외는 위 `claim_id`·`invariant_id`이고, 내부 `ChangeTargetWire`는 material DTO로 나가지 않는다.
- 다른 사안 id, 자료(Only-me 포함) id, 종류가 다른 id를 구별되는 응답으로 만들지 않는다. 모두 같은 `NoSuchContextTarget`이며, 구성원 판정 뒤에만 나온다.
- 기존 golden hex, 5.4 전제 판정, 5.8·5.9 규칙, 5.10 원인, 엔트리 1의 e2e 단정·문구·DOM id를 바꾸지 않는다. 새 golden은 2개만 더한다.
- migration·projection 열·port 메서드·CLI 명령·새 `#[allow(clippy::...)]`·`serde_json::Value`를 만들지 않는다.
- 이 엔트리 밖: 고객 의견(4), 팀 해석(4), 정정·대체(5), 전달·무응답(6), 결과 검토 중계·수용(7·8), 맥락 변경 진술의 전용 attention 항목·S-02 요약(9), S-02 `claim_review_need` 새 사유(5).

## I/O & Edge-Case Matrix

| Scenario | Input / State | Expected Output / Behavior | Error Handling |
|----------|--------------|---------------------------|----------------|
| 표시한 답(공식·비가역 실행 있음) | 비관련 구성원 C가 Q1 답에 주장 A(v1)·결정(wording v1) 표시, 사안 a | 한 batch `[Recorded{changes: [Claim A v1, Decision v1]}, TopicContextAdvanced{ClientStatementRecorded, ClientStatement{statement_id}}, ReconsiderationOpened, JudgmentRequested…]`. expected = [사안 a, 중계, A stream, decision stream, 공식, 실행]. receipt `{question:1, statement:1, context_topic_version:a+1}`. S-09 행 `client_statement_recorded`, 실행 halted, S-07·S-08 원인 문장 | 없음 |
| 표시한 답(공식 없음) | 같은 흐름, 공식 기록 없음 | `[Recorded, TopicContextAdvanced]`, 공식 stream expected 선언(버전 0), 재논의·정지 0, 사안 +1 | 없음 |
| 이미 열린 재논의 | 재논의 1이 열려 있음 | 새 열림 이벤트 0. 원인은 `causes_since`로 재논의 1 원인 목록에 합류 | 없음 |
| 표시 없는 답 | 대상 0 | 엔트리 1 batch·digest v1·바이트 그대로. 사안 버전·정렬·공식 무변화. receipt 키 `cursor, question, statement` | 없음 |
| 불변 조건만 | 불변 조건 I(v2) 표시 | `changes [Invariant I v2]`, expected = [사안, 중계, 공식(+실행)] | 없음 |
| 낡은 버전 | A가 s1 전에 v2로 검토됐는데 v1 표시 | 쓰기 0 | Conflict |
| 없는 대상 | 무작위 id / 다른 사안의 주장 id / Only-me 자료 id / 불변 조건 id를 주장으로 / 결정 없이 결정 / version 0 | 모두 같은 응답, 쓰기 0 | Invalid("Choose what the client's words change from this topic's claims, invariants and decision.") |
| 개수·중복 | 9개 / A 두 번 / 결정 두 번 | port 호출 0 | Invalid(각 문구) |
| 비구성원 | 비구성원·없는 사안에 표시 요청 | 엔트리 1과 같은 응답, 쓰기 0 | NotFound("not found") |
| 재시도 | 같은 command·같은 표시 | 첫 receipt(`context_topic_version` 포함), 사안 +1 한 번 | 없음 |
| 다른 표시 | 같은 command id·표시만 다름 | commit 없음 | Conflict |
| replay 권한 | 표시 성공 뒤 구성원에서 제거된 사람의 같은 요청 | replay 없음 | NotFound |
| 경합 | s1 뒤 A 검토 / 결정 표명 / 공식화 / 실행 등록 / 다른 중계 쓰기 | 하나만 commit | Conflict |
| 무관한 쓰기 | 표시 없는 답 vs A 검토, 표시한 답(A) vs 주장 B 검토 | 둘 다 commit | 없음 |
| 응답 유실 | 표시한 답 commit 성공, 응답 유실 | 보존 요청 복구 → 같은 receipt, 진술 1개, 사안 +1 한 번 | 없음(웹 `Outcome unknown…`) |
| 원인 읽기 | 구성원 / 제거된 사람의 오래된 화면 / 위조 carrier(event id·stream·statement_id·다른 사안·`changes` 없음) | 구성원은 원인 문장. 위조는 일반 문장·`Unverified` 행 | 없음 |
| 전제 주장 | 결정 전제인 주장 표시 | `PremiseChanged` 없음, 결정 영향 `Undetermined` | 없음 |
| 다른 사안 | 사안 A에서 표시 | 사안 B 읽기·알림·공식 무변화 | 없음 |
| 옛 데이터 | 엔트리 1 ledger·golden | 그대로 decode, `changes` 없음, `Not marked as changing the existing context.` | 없음 |

</intent-contract>

## Code Map

- `crates/domain/src/cause.rs`
  - `ChangeCauseKind::ClientStatementRecorded`, `ChangeTarget::ClientStatement { id }`
  - canonical arm 2개, `valid_context_change` arm
- `crates/domain/src/client_relay.rs`[E1]
  - `ClientContextMark`·`ClientContextTarget`(serde·`CanonicalEncode`)·`ClientContextFacts`·`MAX_CONTEXT_TARGETS = 8`
  - `ClientStatementRecorded.changes`, `RecordClientAnswer.changes`
  - `decide_record_answer`의 `context` 매개변수와 판정 단계, `evolve`의 빈 `Some` 거부
  - `context_cause`, 오류 3종 + Display
- `crates/domain/tests/client_relay.rs`[E1] -- `decide_record_answer` 새 서명으로만 이전한다(단정은 그대로).
- `crates/domain/tests/client_relay_context.rs`(새), golden 새 2개: `crates/domain/tests/golden/client_relay_statement_recorded_context.canonical.hex`, `topic_context_advanced_client_statement.canonical.hex`
- `crates/application/src/services/client_relay.rs`[E1]
  - 요청 `changes`, 순수 검증, digest v2, `ClientContextFacts` 조립, 반응 batch
  - `Judged`를 여러 이벤트(stream·causation별)로 일반화한다.
  - receipt `context_topic_version`, S-11 읽기 후보·`context_change`·`CachedContent`
- `crates/application/src/services/context_reason.rs` -- `client_statement_source`, `valid_cause`·`resolve` arm
- `crates/application/src/services/workbench.rs` -- `cause_wire` arm 2개
- `crates/application/src/services/ai_impact.rs` -- `impacted_derivatives` arm
- `crates/application/src/services/impact.rs` -- `collect`·`resolve` arm, `ImpactChange.client_statement`, `CachedContent` `pub(crate)`
- `crates/application/src/services/reconsideration.rs` -- 무변경(`react` 호출만). 원인 kind match가 생기면 그 arm만 더한다.
- `crates/application/src/lib.rs` -- 새 domain 타입·`context_cause` re-export
- `crates/application/src/testkit/conformance/persistence.rs`(`mod client_relay_context;`, `client_relay` 다음 호출), `.../persistence/client_relay_context.rs`(새)
- `crates/adapters/tests/event_wire.rs` -- `changes` 있는 진술·새 원인 `TopicContextAdvanced` round-trip, payload 키 = canonical 키
- `crates/adapters/src/legacy_identity.rs` -- 테스트 `client_statement_context_references_do_not_acquire_legacy_rewrites`. 동작 코드는 무변경이다(`ledger_codec`·`event_wire`는 serde로 처리되어 무변경 예상).
- `crates/wire/src/client_relay.rs`[E1], `crates/wire/src/impact.rs`, `crates/wire/src/workbench.rs`, `crates/wire/tests/envelope_round_trip.rs`(새 enum 값 snake_case)
- `crates/web/src/client_relay.rs`[E1]
  - 서버 함수 `record_client_answer`의 `changes` 사상
  - 답 폼 fieldset, 진술 맥락 줄·링크, hash 1회 스크롤, live 종류, 결과 줄, 클라이언트 검증, 렌더 테스트
- `crates/web/src/impact.rs` -- `kinds_attr`·역할 문장/속성 arm, 고객 진술 블록과 S-11 링크, 렌더 테스트
- 테스트
  - `crates/application/tests/client_relay_context.rs`(새, 5.10 `assert_causes_open_reconsideration` 사본 포함)
  - `crates/application/tests/notifications.rs`(표시한 batch 알림 표)
  - `crates/server/tests/client_relay_context_access.rs`(새)
- `e2e/client-relay-context.spec.ts`(새), `e2e/support.ts`(helper), `e2e/playwright.config.ts`(testMatch), `README.md`

## Tasks & Acceptance

**Execution:**

- [x] domain -- 원인 변형·canonical·`valid_context_change`, `client_relay` 확장. 결정 표 테스트(`client_relay_context.rs`):
  - `valid_context_change`: 8 kind × 6 target 전체 행렬. 새 조합만 참이고 material id·version이 있으면 거짓이다.
  - 새 tag·target의 `encode_hex`: 기존 kind hex가 그대로임을 함께 단정한다(scope_objection.rs 방식).
  - `decide_record_answer` 9단계 순서. 경계: 8개 허용·9개 거부, 결정 없는 사안의 결정 표시, 종류 불일치 id.
  - 정규화: 요청 순서가 섞여도 주장 기록순 → 불변 조건 → 결정이다.
  - 버전: 표시 버전 = 기록 버전, 다르면 `Conflict`.
  - `context_cause`: `None`이면 원인이 없다. 그 밖에는 kind·target·event id가 맞다.
  - `evolve`: 빈 `Some`은 `OutOfOrder`다.
  - serde 모양: `{"Claim":{"id":..,"version":1}}`
  - golden 새 2개:
    - 진술: 엔트리 1 golden 필드 + `changes [Claim id(8) v1, Invariant id(9) v2, Decision decision_stream_id(id(1)) v1]`
    - 전진: `cause {ClientStatementRecorded, ClientStatement{id(2)}, event_id id(10)}`, advanced_by id(4)
    - `changes: None` 진술의 바이트가 엔트리 1 golden과 같음을 단정한다.
- [x] application·persistence -- 명령 반응, 원인 읽기 arm, S-09 arm, S-11 읽기 확장, re-export. conformance `client_relay_context`:
  - 고정 TOPIC `Uuid::from_u128(0x6A300)`, `owner`·`second_principal`
  - seed raw batch(5.8·5.9 시나리오 방식): `TopicOpened`, second 구성원, owner 관련, `ClaimRecorded` A·B, `TopicInvariantProposed` I, `DecisionProposed`, owner Agree, `DecisionOfficialized`, 비가역 실행 등록
  - second 질문 → second가 A·결정을 표시한 답(고정 ids·clock)
    - 중계 stream `load_events` = [Posed, Recorded{changes 정규화}]
    - 사안 stream 마지막 = `TopicContextAdvanced{cause}`(causation = 진술 id)
    - 공식 stream `ReconsiderationOpened{causes:[cause], topic_version:a+1}`, 실행 stream 판단 요청
    - receipt `context_topic_version`
  - replay와 다른 표시 `Conflict`
  - 표시 없는 두 번째 답: 사안·공식·실행 stream 버전 불변
  - snapshot을 고정한 뒤 raw `ClaimReviewed`(A) → `Conflict`. snapshot을 고정한 뒤 raw `ClaimReviewed`(B) → 표시(A) commit 성공
  - 무작위·종류 불일치 id는 `Invalid`이고 쓰기 0
  - commit fault 모든 단계에서 rollback(선언 stream 버전·본문·receipt 없음)하고, 같은 batch 재시도가 같은 receipt를 낸다.
  - `ImpactReviewService`의 행 kind·`client_statement`·재논의 줄이 owner·second에게 `my_understanding` 외 같다.
- [x] tests(application `client_relay_context.rs`, memory):
  - I/O 표 전 행
  - batch 고정: expected 목록·순서 정확, guard 없음, 이벤트 순서·stream·causation, `content_writes` 2
  - `assert_causes_open_reconsideration`를 표시 테스트 끝에 적용
  - 순수 검증의 port 호출 0(호출 기록 reader)
  - 다른 사안 id·Only-me 자료 id·무작위 id 응답이 같다.
  - replay 권한: 제거 뒤 `NotFound`
  - 동시성(`hold_next_commit_at`): 표시(A) vs A 검토 `Conflict`, 표시 vs 공식화 `Conflict`, 표시 없는 답 vs A 검토는 둘 다 성공
  - 원인 읽기
    - S-07 무효화 사유·S-08 `reasons`·5.8 원인 li가 같은 문장이다.
    - 제거된 viewer는 일반 문장이다.
    - 위조 5종은 일반 문장·`Unverified`다.
    - `ContextChangeWire`·`AlignmentInvalidationWire`에 이 원인이 없다.
    - 전제 주장 표시에서 `PremiseChanged`가 0이다.
    - AI 산출물 stale이 0이다(`impacted_derivatives`).
  - S-09 행: kind·문장·`client_statement` 필드 전부, 고른 주장만 `changed_by_client_statement`(고르지 않은 주장 없음), 검토 상태 2종, `changed_by`·`reason` null, UUID ⊆ 5.7 허용 집합
  - S-11 읽기: 후보 순서·발췌·상태, 표시 버전 문장(불변 조건 v1 표시 뒤 v2 개정 → v1 문장), `context_change.topic_version`, 구성원 간 동일, snapshot 1 + 재확인 1, 같은 ref 본문 get 1회
  - `notifications.rs`: 표시한 batch가 구성원에게 `ClientRelay`·`Topic`·`Agreement`·`Execution`을 주고 비구성원에게는 `None`을 준다.
- [x] adapters·server:
  - `event_wire.rs`·`legacy_identity` 테스트
  - `client_relay_context_access.rs`. 계정: 소유자·관련 A, 관련 B, 비관련 C, 비구성원 E.
    - C의 표시한 답이 성공하고 결과 키는 `context_topic_version, cursor, question, statement`다.
    - E의 표시 요청은 무작위 사안 UUID 응답과 같다.
    - 다른 사안 주장 id의 응답은 무작위 id 응답과 같다.
    - A·B·C S-11 JSON은 `read_at_micros` 외 같다. UUID ⊆ `context_targets`의 `claim_id`·`invariant_id`다.
    - A·B·C S-09 JSON은 5.7 viewer 필드 외 같다.
    - 엔트리 1 `client_relay_access.rs`가 후보 있는 사안에서 UUID 0을 단정하면 허용 집합 단정으로 바꾸고 Plan Change Log에 적는다.
- [x] wire·web:
  - DTO·enum·키 집합 테스트, envelope round-trip
  - 서버 함수 사상, 폼 fieldset·결과·진술 줄·링크, S-09 블록, live 종류, hash 스크롤
  - 렌더 테스트
    - 후보 없음 문구
    - 체크박스 접근 이름 3종
    - 표시/미표시 진술(`data-context-change`)
    - 대상 li 3종
    - S-09 블록 순서·링크
    - 역할 문장
    - unknown 뒤 Recovery만 보이고 Reload가 `changes` 포함 요청을 보존함
  - 클라이언트 검증: 9개 선택 → 서버와 같은 문구
- [x] e2e·README -- Verification의 spec 3 시나리오, `support.ts` helper, config 등록, README S-11·S-09 절·목록·수

**Acceptance Criteria:**

- Given 공식 v1과 비가역 실행이 있는 사안, when 관련 구성원이 아닌 구성원이 S-11에서 고객 답을 기록하며 주장 하나와 결정을 '바뀜'으로 고르면, then 같은 commit에서 다음이 모두 일어나고 세 구성원 화면이 새로고침 없이 보인다:
  - 사안 맥락이 +1 전진한다.
  - 재논의 1이 `Client statement 1 recorded by … changed the existing context at Topic v…` 원인으로 열린다.
  - 실행이 5.9 정지가 된다.
  - S-09 행에 원문·진술자·채널·날짜·기록자·고른 대상과 S-11 링크가 보인다.
  - S-11 진술에 고른 대상과 S-09 링크가 보인다.
  - S-07·S-08이 같은 원인 문장을 보인다.
- Given 같은 사안의 다른 고객 답, when 아무것도 고르지 않고 기록하면, then 사안 버전·S-09 행·공식 상태·SSE 종류(`client_relay`만)가 그대로다.
- Given 고른 대상이 다른 사안 것·자료·없는 id, when 기록하면, then 무작위 id와 같은 거부를 받고 쓰기는 0이다.
- Given 표시한 답의 응답 유실, when Reload 뒤 복구 동작을 누르면, then 원래 요청 본문 그대로 재전송되어 같은 receipt를 받고 사안은 한 번만 전진한다.
- Given memory·PG·Turso, when conformance를 돌리면, then `client_relay_context`가 같은 transcript다.
- Given 기존 golden·ledger 바이트(엔트리 1 golden 포함), when 테스트를 돌리면, then 그대로이고 새 golden 2개만 더해지며, 기존 e2e는 바꾸지 않고 통과한다.
- Given PG·Turso compose, when 등록된 e2e 전체를 돌리면, then 42 spec(`existing` 41)·stack당 107 test가 모두 통과한다.

## Implementation Notes

- 구현 기준은 커밋된 엔트리 1·2의 실제 API다. `TopicCommandPorts`를 재사용했고 별도 서비스 ports·port 메서드·migration·의존성을 만들지 않았다. frontmatter의 `status: in-progress`·`baseline_revision`과 `<intent-contract>`는 그대로 보존했다.
- domain: 표시 0개는 `changes: None`, 1–8개는 주장 기록순 → 불변 조건 제안순 → 결정으로 정규화한다. 개수·중복·대상 존재·version 0·현재 버전의 오류 우선순위와 원인 유효성 전체 8×6 행렬을 고정했다. 순수 `check_context_marks`를 domain·application이 함께 사용한다.
- 명령: 사람·raw 입력 제어문자 검증 뒤 순수 표시 검증, 구성원 snapshot 뒤 replay 순서를 지킨다. 표시가 있을 때만 v2 digest와 원인 있는 사안 +1을 만들며, `react`의 expected·이벤트를 모두 같은 batch에 넣는다. header의 causation·correlation·시간, 정확한 선언 stream 순서, 본문 2개, `topic_guard: None`을 테스트했다. 미표시 v1 digest·receipt·batch는 그대로다.
- S-11 읽기는 참조 기반 `ContextRecords` 한 pass로 후보·stream 버전·과거 불변 조건/결정 문안·carrier 버전을 모은다. `Fold`·`premise_graph`·`DecisionState`와 같은 버전 규칙임을 코드 리뷰와 검토/개정 후 테스트로 확인했다. snapshot 1회 + 접근 재확인 1회이며, S-09와 공유하는 `CachedContent`로 ref당 get 1회를 지킨다.
- 읽기: 현재 구성원에게만 유효한 원인 문장을 제공하고 위조 event id·stream·statement id·다른 사안·미표시 원천은 일반 문장/`Unverified`로 돌린다. S-09는 고른 주장만 새 역할로 싣고 기존 검토 상태·결정 영향 `Undetermined`·재논의/정지 경로를 재사용한다. AI stale·전제 변경·정렬 무효화 이벤트를 추가하지 않았다.
- UI: 선택 fieldset, 버전 있는 checkbox, marked/unmarked 줄, 대상 목록, S-09↔S-11 링크와 최초 hash scroll을 구현했다. 질문 key의 안정된 controller가 `changes` 포함 정확한 unknown 요청을 보존하며 Reload 후 복구가 byte-for-byte 동일한 요청을 보낸다. live 종류는 `Topic/ClientRelay/Claim/Agreement`, debounce는 기존 300 ms다.
- exhaustive-match 확인: domain canonical/유효성, context reason, cause wire, AI impact, S-09 collect/resolve, web kind/role, wire enum을 모두 확장했다. ledger codec/event wire/PG·Turso topic store/memory fallback/notification/SSE는 새 `DomainEvent`가 없어 기존 분기를 그대로 쓰며 round-trip·legacy rewrite·알림·SSE·세 backend conformance로 고정했다. attention의 `PremiseChanged` 필터, `premise::recorded_changes`, `authorized_claim_correction`, ContextAssembler의 `_ => continue`는 고객 진술을 전제/AI 근거로 끌어들이지 않으므로 의도적으로 그대로다.
- 새 golden은 `client_relay_statement_recorded_context.canonical.hex`, `topic_context_advanced_client_statement.canonical.hex` **2개뿐**이다. baseline 대비 기존 golden diff는 0이며 domain 18개 새 표시 테스트·adapter 테스트가 실제 encoder로 새 golden과 미표시 구 golden의 바이트를 확인했다.
- 공유 `client_relay_context` conformance가 memory·PG·Turso에서 모두 통과했다. 공식/비가역 실행 seed, 정규화·헤더·digest·재논의·정지, replay/상이한 표시, 미표시 무변화, A/B 경합, 잘못된 대상, 모든 commit fault rollback/retry, 구성원 간 같은 S-09를 검사한다.
- 검증 로그 디렉터리는 `/tmp/ideapot-entry63-context-20261105/`다. 각 `*.log` 첫 줄에 실제 argv, `results.txt`에 exit·전체 경과 초·로그 경로가 있다. 모든 아래 검증의 exit는 0이다. 최초 runner 실행은 `python` 부재(exit 127)로 cargo 전에 끝났고, `python3`로 고쳐 실행했다.

| 검증 | 결과 | 로그 |
|---|---:|---|
| `cargo fmt --all`, `cargo fmt --check` | 통과 | `fmt.log`, `fmt-check.log` |
| `cargo check --workspace --all-targets --features ideapot-adapters/pg,ideapot-adapters/turso` | 통과 | `workspace-check.log` |
| `cargo clippy --workspace --all-targets --features ideapot-adapters/pg,ideapot-adapters/turso -- -D warnings` | 통과 | `workspace-clippy.log` |
| `cargo clippy -p ideapot-web --features web --target wasm32-unknown-unknown -- -D warnings` | 통과 | `wasm-clippy.log` |
| `cargo test -p ideapot-domain` | 435 passed (새 표시 18) | `domain-tests.log` |
| `cargo test -p ideapot-wire` | 107 passed | `wire-tests.log` |
| `cargo test -p ideapot-application` | 755 passed (새 표시 25, memory conformance 포함) | `application-tests.log` |
| `cargo test -p ideapot-adapters --test event_wire` | 19 passed | `adapter-event-wire.log` |
| `cargo test -p ideapot-adapters --features pg --lib legacy_identity` | 14 passed | `adapter-legacy.log` |
| `cargo test -p ideapot-web --features server` | 262 passed | `web-tests.log` |
| `cargo test -p ideapot-server --features test-kit --test client_relay_context_access --test client_relay_access --test impact_review_access` | 3 passed | `server-access.log` |
| `cargo test -p ideapot-server --features test-kit --lib sse` | 31 passed | `server-sse.log` |
| 계획의 PG ignored conformance 명령 (`DATABASE_URL` 55434) | 1 passed | `pg-conformance.log` |
| `cargo test -p ideapot-adapters --features turso --test turso_persistence_conformance` | 7 passed | `turso-conformance.log` |

- Rust 검증 합계는 1,634 passed·0 failed·0 ignored다. 저장소 root `target/`가 없는 상태와 상속된 세 build 환경변수의 정확한 값을 확인했고 모든 cargo는 직렬로, 긴 작업은 deadline 없는 background job·로그로 실행했다.
- PG compose는 전용 project `ideapot-entry63-pg`에서 이미지 build invocation **1회**(`build playwright app-e2e seed`, 432.19초)만 실행했다. 새 spec(3개, 브라우저 27.7초)을 먼저 실행한 뒤 아래 15개 회귀 spec을 각각 별도 invocation으로 실행했고 모두 통과했다. 총 **16 spec·42 browser tests**, 브라우저 실행 시간 합계 320.3초이며 build/startup/npm 시간과 구별했다.
  - `client-relay` 2, `impact-review` 3, `reconsideration` 3, `execution-freeze` 3, `scope-objection` 3, `officialization` 5, `premise-links` 3, `consensus` 3, `attention-list` 3, `invariant-impact` 1, `ai-stale` 4, `topic-workbench` 1, `private-revision` 1, `s07-reasons` 3, `live-updates` 1.
  - 각 로그는 `e2e-<spec>.log`다. 마지막 `docker compose --project-name ideapot-entry63-pg --profile e2e down -v`도 exit 0으로 완료했다(`compose-down-after.log`).
- README는 42 spec·existing 41·stack당 107 test와 S-11/S-09를 갱신했다. 전체 PG·Turso compose suite·저장소 전체 gate는 요청대로 orchestrator 몫으로 남겼으며 이 실행에서 통과했다고 주장하지 않는다. staging·commit은 하지 않았다.


## Plan Change Log

- 2026-11-05 — 실제 API에 맞춰 `[E1]/[E2]`를 `TopicCommandPorts`와 커밋된 relay 이름으로 연결했다. 중복 순수 검증을 막으려고 `check_context_marks`를 추가했고, 후보·과거 문안 읽기는 본문을 clone하는 별도 `Fold` 대신 참조 기반 단일 pass로 구현했다. 외부 계약·snapshot 수·버전 기준은 바뀌지 않는다.
- 2026-11-05 — **orchestrator 승인:** 계획의 “결정 표명 경합 → Conflict”는 실제 `services/agreement.rs:890–901`에서 결정 stream을 expected로만 읽고 새 `statement_id` stream에 `DecisionStatementRecorded`를 쓰므로, 표명이 먼저 commit되면 감지할 수 없다. 정확한 계획의 expected 목록과 `topic_guard: None`을 유지하고, 실제 decision stream을 쓰는 **결정 문안 개정 경합**으로 검증했다. 동시 표명은 사안 버전 전진이 기존 정렬·합의의 현재성을 무효화하므로 안전하다. 이를 감지하려고 guard나 agreement 쓰기 의미를 넓히지 않았다.
- 2026-11-05 — 제거된 viewer의 공개 읽기는 원인 문장을 내기 전에 `not found`로 거부된다. 공개 경로는 이 거부를 검증하고, 일반 문장 fallback은 `context_reason` 단위 테스트로 별도 검증했다.
- 2026-11-05 — 위조 원천은 domain의 `OutOfOrder`와 맞추어 `changes: Some([])`도 거부한다. 표시된 대상/일치 carrier가 사라진 불가능한 ledger 읽기는 추정 문구 대신 보수적으로 `Unavailable`이다. decision 대상의 id도 이 사안의 decision stream인지 확인한다.
- 2026-11-05 — live에서 고른 checkbox는 엔티티 기준으로 선택을 보존하되 제출 시 화면에 표시된 최신 버전을 보낸다. unknown 복구는 이 재구성과 무관하게 보존 요청을 그대로 보낸다.
- 2026-11-05 — 엔트리 1의 기존 boundary 문자열·DOM id를 바꾸지 않으면서, 미표시 답에만 no-change 규칙이 적용된다는 추가 설명 문단을 넣어 새 표시 도움말과의 혼동을 없앴다. 기존 e2e 단정은 바꾸지 않았다. 기존 server-access 사안에는 후보가 없어 UUID 단정 수정도 필요 없었다.
- 2026-11-05 — 브라우저 시나리오 3의 동시 S-02 관찰 페이지는 소유자 대신 관찰자를 썼다(소유자는 S-11을 보고 있음). 허용된 모든 현재 구성원에게 같은 검증이며 수락 조건은 같다. 결정 없는 후보는 `null`을 엄격히 단정한다. 공용 UUID allowlist helper는 `support.ts`에 둔다.


## Review Triage Log

- 2026-11-05 — domain, 원인/S-09, 명령, S-11 읽기, web, 브라우저의 독립 읽기 리뷰에서 동작 결함은 발견되지 않았다. 브라우저 리뷰의 `onlyIds` 중복 helper 지적은 낮은 유지보수 위험으로 수용해 새 helper를 `support.ts`로 옮겼고 실제 새/회귀 e2e로 검증했다.


## Design Notes

- **대상을 어디에 남기나:**
  - `ChangeCause`는 target이 하나다. 대상마다 carrier를 쓰면 `causes_since`의 "원천 하나에 직접 원인 kind 하나" 규칙(`context_reason.rs`)에 걸려 일반 문장으로 떨어진다.
  - 그래서 원인은 진술 하나(`ClientStatement { statement_id }`)이고, 고른 대상은 원천 사실인 진술 이벤트에 둔다. 진술은 고객이 무엇을 바꿨는지에 대한 출처 사실이다(AD-7).
  - 엔트리 1 Design Notes가 예고한 "`#[serde(default)]` + 기본값이면 canonical 생략" 규칙으로 더한다. 그래서 엔트리 1 golden·digest·기존 이벤트는 그대로다.
- **왜 사안 +1인가:**
  - 5.10은 `TopicMemberRelated` + 전진으로 +2였다. 5.4는 직접 원인 + 전제 전진으로 +2였다.
  - 여기서는 진술이 중계 stream에 있고 사안 stream에는 원인 있는 전진 하나만 쓴다.
  - 5.4 `premise_reaction`은 주장 상태·조건 변화와 자료 변화만 본다. 고객 진술 표시는 주장을 바꾸지 않으므로 `PremiseChanged`를 만들지 않는다. 결정을 직접 고를 수 있어서 전제 경로가 필요 없다.
- **정렬 무효화·산출물 영향을 쓰지 않는 이유(5.10 결정 8과 같음):**
  - 사안 버전 전진만으로 이전 확인·표명은 현재가 아니다. S-07 사유는 `causes_since`가 사안 stream carrier에서 위 문장으로 만든다.
  - `ArtifactImpactRecorded`(불변 조건 개정 반응)는 불변 조건이 실제로 개정될 때의 사실이다. 표시는 개정이 아니다.
  - 선언 stream이 줄어 경합 범위가 작다.
- **"현재"의 판정:** 요청이 화면에 보인 버전을 싣는다. 다르면 `Conflict`가 되어 사용자가 Reload 뒤 다시 본다. 판단한 버전이 commit 시점에도 현재임을 보장하려고 고른 주장 stream과 (결정이면) decision stream을 선언한다. 불변 조건은 사안 stream 안이라 이미 선언되어 있다. 5.4 premise 제안은 버전을 싣지 않지만, 여기는 "그 버전이 바뀌었다"는 사실을 기록하므로 버전 고정이 필요하다.
- **guard 분석(AD-2 부록, "unrelated writes conflict" 교훈):**
  - 표시 없는 답의 선언은 엔트리 1 그대로다.
  - 표시한 답은 판단 입력만 더 선언한다:
    - 고른 주장 stream
    - 결정 stream: 같은 사안의 결정 표명과 수 ms 경합이 생길 수 있다.
    - `react`가 선언하는 공식·실행 stream
  - 고르지 않은 주장·자료·정렬·다른 구성원 쓰기와는 충돌하지 않는다. 테스트로 고정한다.
- **replay 순서:** 사람 판정 → 순수 검증(표시 개수·중복·version 0 포함) → guard·snapshot·구성원 → replay → 상태 판정(질문·날짜·대상 존재·현재 버전). 대상 존재 문구는 구성원 판정 뒤에만 나온다. 주장·불변 조건·결정은 지워지지 않으므로, replay 뒤 판정이 성공했던 요청을 거꾸로 막는 일은 없다.
- **누가 무엇을 보나(존재·개수·타이밍 oracle 점검):**
  - 후보와 표시한 대상은 모든 현재 구성원이 S-02·S-08에서 이미 보는 기록이다(주장 본문·상태, 불변 조건 문장, 결정 문안).
  - Only-me 자료는 대상 종류가 아니다. Only-me 자료를 인용한 주장도 본문 발췌만 보이고, 인용 자료 제목·id는 나오지 않는다.
  - 다른 사안 id·자료 id·무작위 id는 같은 문구다. 원인 문장은 보는 사람과 무관한 진술 기록만 쓴다. 유효성은 현재 구성원일 때만이고, 그 밖은 일반 문장이다.
  - 보는 사람마다 다른 필드는 새로 만들지 않는다.
- **S-11 DOM·문구**(e2e가 그대로 쓴다. `{t}` = 원인 carrier 사안 버전, `{n}` = 질문 번호, `{s}` = 진술 번호, 발췌 = `context_reason::excerpt` 160자):
  - 답 폼 `Record the client's answer to question {n}`[E1] 안, 채널·날짜 뒤, 버튼 앞:
    - `fieldset#client-answer-{n}-changes`, legend `What the client's words change (optional)`
    - `p#client-answer-{n}-changes-help` `Mark only the records the client's words change. Marking any record advances the topic context: understanding checks and decision statements stop being current, the impact review (S-09) lists the change, and an official decision goes under reconsideration. Leave everything unmarked if the answer changes nothing.`
    - 후보가 없으면 `p#client-answer-{n}-changes-none` `This topic has no claims, invariants or decision to mark yet.`
    - 있으면 `ul` > `li` > `label` + checkbox. 접근 이름은 다음과 같다:
      - `Claim: “{text}” ({state})`
      - `Invariant: “{text}” (v{version})`
      - `Decision wording v{w}: “{text}”`
      - 순서는 주장(기록순) → 불변 조건 → 결정이다.
    - 9개 이상 고르면 필드 오류 `Mark at most 8 records the client's words change.`(scope `client-answer-{n}`)
    - 성공 줄(표시한 경우) `Client answer recorded for question {n} as statement {s}. It changed the existing context at Topic v{t}.`. 표시하지 않은 경우는 엔트리 1 문구 그대로다.
  - 진술 `li#client-statement-{s}`[E1]에 `data-context-change="marked|unmarked"`를 더한다. recorder 줄 뒤에 둔다:
    - 미표시: `p#client-statement-{s}-context` `Not marked as changing the existing context.`
    - 표시:
      - `p#client-statement-{s}-context` `Changed the existing context at Topic v{t}. Marked as changed:`
      - `ul#client-statement-{s}-targets` li `Claim: “{text}” (v{version})` / `Invariant: “{text}” (v{version})` / `Decision wording v{w}: “{text}”`
      - `a#client-statement-{s}-impact` `Review the impact (S-09)` → `/topics/{topic_id}/impact#impact-change-v{t}`
  - 실패 규칙은 엔트리 1 그대로다. 낡은 버전 Conflict도 `Not recorded: the topic or the client relay changed. Reload the client relay and try again.`다.
- **S-09 DOM·문구**(`li#impact-change-v{t}`, `{x}` = 진술 기록 때 사안 버전):
  - `data-change-kinds`에 `client_statement_recorded`
  - 원인 li `Client statement {s} (an answer to question {q}) changes the existing context.`
  - `div#impact-change-v{t}-client-statement`:
    - `p` `Client answer (client statement, verbatim)`
    - `blockquote#impact-change-v{t}-client-quote.whitespace-pre-wrap` `{quote}`
    - `p#impact-change-v{t}-client-source` `Said by {speaker} · {channel} · said on {date}`(엔트리 1 채널 표시·`utc_date`)
    - `p#impact-change-v{t}-client-recorder` `Recorded by {recorder} at Topic v{x} · {utc}`
    - h3 `Marked as changed`
    - `ul#impact-change-v{t}-client-targets`(S-11과 같은 li 문구)
    - `a` `Open the client statement (S-11)` → `/topics/{topic_id}/client-relay#client-statement-{s}`
  - 주장 절의 역할 문장 `“{claim}” — {state}. Marked as changed by the client statement.`, 속성 `changed_by_client_statement`
  - `-reason`·`-by` 줄은 없다.
- **exhaustive-match·원인 확장 체크리스트(새 `DomainEvent` 없음, 새 원인 + 진술 필드):**
  - `ChangeCauseKind`·`ChangeTarget` encode arm·`valid_context_change`
  - `context_reason::valid_cause`·`resolve`(컴파일러가 강제)
  - `workbench::cause_wire` 두 match
  - `ai_impact::impacted_derivatives`
  - `impact.rs` `collect`·`resolve` 두 match
  - web `impact.rs` `kinds_attr`·역할 두 match
  - `ImpactCauseKindWire`·`ImpactClaimRoleWire`·`ChangeTargetWire`
  - `ClientStatementRecorded` 구조체 literal 전부(컴파일러): domain·application·testkit·conformance·엔트리 1 테스트
  - event_wire round-trip, legacy identity 테스트, 새 golden 2개만(`regen_or_assert`는 새 파일에만)
  - 컴파일러가 강제하지 않는 `_ =>`·`if kind ==` 자리는 리뷰로 확인한다:
    - attention `items.rs` `PremiseChanged` 필터
    - `premise::recorded_changes`
    - `ai_impact::evaluate`의 `authorized_claim_correction`
    - `ContextAssembler`의 `_ => continue`
  - `cargo check --workspace --all-targets --features ideapot-adapters/pg,ideapot-adapters/turso`로 나머지를 찾는다.
- **프라이버시 리뷰 체크리스트:**
  1. S-11·S-09·결과 DTO·DOM·SSE·attention·원인 문장에 진술·이벤트·구성원·content UUID가 없는가. 허용은 `claim_id`·`invariant_id`·5.7 기존 집합이다.
  2. 다른 사안·자료·무작위 id가 같은 응답인가. 그 응답이 구성원 판정 뒤에만 나오는가.
  3. 순수 검증이 port 호출 0이고 replay가 구성원 판정 뒤인가.
  4. Only-me 자료 제목이 후보·대상·S-09 블록에 나오지 않는가.
  5. 원인 유효성이 현재 구성원 기준이고, 위조 carrier가 일반 문장인가.
  6. 표시가 AI prompt·`EvidenceUsed`·S-04에 들어가지 않는가.
  7. `Conflict` 문구가 누가·무엇을 바꿨는지 말하지 않는가.
  8. e2e 누출 검사가 자기가 입력한 것을 찾지 않는가.
- **성능(PG advisory lock):**
  - 명령은 snapshot 1회 + 순수 fold + commit이다. 반응도 같은 s1을 쓰므로 읽기 증가는 0이다.
  - S-11은 snapshot 1회 + 재확인 1회 그대로이고, 본문 get은 후보와 대상 ref마다 1회(캐시)다. 후보가 생겨 S-11 한 번 읽기의 본문 get이 늘지만, 열린 S-11에만 해당하고 300 ms로 묶인다.
  - S-09는 기존 읽기에 진술 본문 2개 + 대상 발췌만 더한다(캐시).
  - S-02·attention 요청 수는 그대로다.
- **e2e 주의(이전 리뷰 교훈):**
  - 체크박스는 `getByRole("checkbox", { name, exact: true })`로 찾는다. 폼은 엔트리 1 `form(clientQuestion(page, n), …)`로 연다.
  - 한 화면 commit 뒤에는 다른 화면의 `clientRelayRead`[E1]·`impactRead`·`executionsRead`가 그 상태를 반영할 때까지 기다린 뒤 단정한다.
  - "없음" 단정(미표시 진술의 대상 목록 0, 고르지 않은 주장 행 없음, 재논의 줄 0)은 같은 화면의 양성 대조 뒤에 한다.
  - 시각 줄은 `/ · .+ UTC$/`로 맞춘다. `read_at_micros`는 정규화한다.
  - 기존 `settledTopicText`·`innerText` 캡처를 grep해 S-11 줄 추가가 고정 문자열 기준선에 닿지 않는지 확인한다. S-11은 별도 route라 S-02 전체 텍스트는 바뀌지 않는다.
- **다른 엔트리와의 계약:**
  - 4: `Opinion` 진술도 같은 `changes`·`context_cause` 경로를 쓴다.
  - 5: 정정·대체 이벤트를 carrier의 `event_id`로 하고 target `ClientStatement{statement_id}`는 그대로 둔다. `client_statement_source`를 정정 이벤트까지 넓힌다.
  - 8: 변경 요청 응답이 같은 표시 입력을 쓴다.
  - 9: `context_cause`로 관련 구성원 ChangesAffectingMe 항목을 만든다.
  - 2: 명령은 `[E2]` ports 묶음을 쓴다.
- **이 엔트리에 없는 것:** Never 마지막 줄, 기록 뒤 표시 추가·변경, 표시 대상으로 자료·핵심 질문·사안 목적, 결정 영향 `Determined` 판정 변경, AI가 대상을 제안하는 기능. deferred-work에 새 항목은 더하지 않는다.
- **남는 위험:**
  - 기록자가 표시를 빠뜨리면 재검토가 열리지 않는다(D5의 의도된 대가). S-11의 `Not marked …` 줄이 드러내고, 엔트리 9 attention이 줄인다.
  - 표시 하나로 공식 내용이 있으면 언제나 재논의와 비가역 실행 정지가 생긴다(5.8·5.9 규칙).
  - 결정 stream 선언으로 결정 표명과 수 ms 경합이 생길 수 있다(재시도 가능 `Conflict`).
  - S-11 후보 본문 get이 주장 수만큼 는다.

## Verification

**Commands:** (`set -o pipefail`, run-owned 로그, `unset RUST_LOG`, `RUST_BACKTRACE=1`. 컨테이너에서 물려받은 `CARGO_TARGET_DIR=/mnt/build/cargo-magicpot`·`RUSTC_WRAPPER=/mnt/build/bin/sccache`·`SCCACHE_DIR=/mnt/build/sccache-magicpot`를 먼저 확인하고, 저장소 루트에 `target/`가 없는지 본다. cargo는 한 번에 하나만 실행한다.)

- `cargo check --workspace --all-targets --features ideapot-adapters/pg,ideapot-adapters/turso` -- expected: exit 0
- `cargo fmt --all` 뒤 `cargo fmt --check`, `cargo clippy --workspace --all-targets --features ideapot-adapters/pg,ideapot-adapters/turso -- -D warnings` -- expected: exit 0, 새 `#[allow(clippy::...)]` 0건
- 다음 테스트를 돌린다 -- expected: exit 0(기존 golden 무변경, 새 golden 2개 통과):
  - `cargo test -p ideapot-domain`, `-p ideapot-wire`, `-p ideapot-application`
  - `-p ideapot-adapters --test event_wire`, legacy identity(`-p ideapot-adapters --features pg --lib legacy_identity`)
  - `-p ideapot-web --features server`
  - `-p ideapot-server --features test-kit --test client_relay_context_access --test client_relay_access --test impact_review_access` + SSE 테스트
- PG conformance(`DATABASE_URL=postgres://postgres:postgres@127.0.0.1:55434/postgres cargo test -p ideapot-adapters --features pg --test pg_persistence_conformance -- --ignored`)·Turso conformance(`cargo test -p ideapot-adapters --features turso --test turso_persistence_conformance`) -- expected: exit 0(`client_relay_context` 세 backend 같은 transcript)
- `cargo clippy -p ideapot-web --features web --target wasm32-unknown-unknown -- -D warnings` -- expected: exit 0
- targeted PG compose e2e를 각각 별도 invocation으로 돌린다: `client-relay-context`, `client-relay`, `impact-review`, `reconsideration`, `execution-freeze`, `scope-objection`, `s07-reasons`, `premise-links`, `attention-list`, `live-updates`, `topic-workbench`, `consensus`, `ai-stale`, `private-revision`, `invariant-impact` -- expected: 통과. 무관한 spec 여럿이 timeout으로 실패하면 `cat /proc/loadavg /proc/pressure/io`를 확인하고 부하가 낮을 때 다시 돌린다.
- 전체 PG·Turso compose suite(orchestrator) -- expected: 42 spec·`existing` 41·stack당 107 test 통과. README의 "41 spec files and 104 tests"를 "42 spec files and 107 tests"로, "runs the 40 baseline specifications"를 "41"로 바꾼다(엔트리 1 반영 뒤 수 기준).
- 새 `e2e/client-relay-context.spec.ts`(`existing` project, config `testMatch`에서 `client-relay.spec.ts` 뒤). 공통 사항:
  - 계정은 `setupDecisionTopic`이 주는 `tracer_owner`(사안 소유자·관련), `tracer_observer`(관련), `tracer_consultant`(구성원·비관련 = 기록자)다. 세 `TRACER_*_PASSWORD`와 `IDEAPOT_CLI`가 필요하다.
  - 시나리오마다 자기 사안을 쓰고 `test.setTimeout(240_000)`이다.
  - helper(`support.ts`):
    - `clientStatement(page, s)` = `li#client-statement-{s}`
    - `clientContextBox(scope, name)`
    - 엔트리 1 답 입력 타입에 선택 `marks?: string[]`(체크할 상자의 정확한 접근 이름)를 더한다. 없으면 기존 동작이다.
    - 문구 상수 `contextCause(s, recorder, t)`·`contextRowCause(s, q)`·`contextResult(n, s, t)`·`notMarked`·`noSuchTarget`·`tooMany`·`duplicate`
  1. **표시한 답 → 같은 commit의 전진·재논의·정지·S-09/S-07/S-08/S-11 연결:**
     1. `setupDecisionTopic(browser, "client-context", prepare)`. prepare는 CLI `workbench`로 다음을 만든다:
        - 소유자: 주장 A `RecordClaim { state: "Conditional assumption", evidence: [] }`
        - 관찰자: Only-me 자료 M(`Observer private notes {u}`)과 M을 인용한 주장 B(`Uncertainty`)
        - 소유자: `ProposeInvariant` I
     2. `agreeOnWording(fixture, "Agree")` → a, `openPreview(observer)`·`officialize(observer)` → 공식 v1, 관찰자 `registerExecution`(`irreversible`, 담당 `tracer_observer`)
     3. 컨설턴트는 S-02 링크로, 다른 두 사람은 `openClientRelay`[E1]로 S-11을 연다. 읽기 `context_targets`:
        - 키 정확히 `claims, decision, invariants`
        - claims `[{claim_id: A, version: 1, text: A본문, state: "Conditional assumption"}, {claim_id: B, version: 1, text: B본문, state: "Uncertainty"}]`
        - invariants `[{invariant_id: I, version: 1, text: I문장}]`
        - decision `{wording_version: 1, text: wording}`
        - 세 읽기는 정규화 뒤 같다.
     4. 컨설턴트가 질문 1을 보관한다. 세 페이지 `probe`를 시작한다.
     5. 컨설턴트 답 폼: fieldset 체크박스가 정확히 4개다(양성 대조). `recordClientAnswer(consultant, 1, { quote, speaker, channel: "meeting", date, marks: ["Claim: “A본문” (Conditional assumption)", "Decision wording v1: “wording”"] })`.
        - 요청 `payload.request` 키 정확히 `changes, channel, command_id, question, quote, source_time_micros, speaker, topic_id`, `changes` toEqual `[{claim: {claim_id: A, version: 1}}, {decision: {wording_version: 1}}]`
        - 응답 키 정확히 `context_topic_version, cursor, question, statement`, 값 `{question: 1, statement: 1, context_topic_version: t}`(t = a + 1)
        - `#client-answer-1-result` 문구·`role=status`·focus
     6. 세 S-11(live):
        - `clientStatement(page, 1)`의 `data-context-change="marked"`
        - `#client-statement-1-context` `Changed the existing context at Topic v{t}. Marked as changed:`
        - `#client-statement-1-targets > li` 정확히 `["Claim: “A본문” (v1)", "Decision wording v1: “wording”"]`
        - 링크 `Review the impact (S-09)`의 href `/topics/{T}/impact#impact-change-v{t}`
        - `Topic v{t} ·`
     7. 컨설턴트가 그 링크를 누르면 URL이 `#impact-change-v{t}`로 끝나고 행이 viewport 안에 있다. 세 페이지 `openImpactReview`:
        - 행 `data-change-kinds="client_statement_recorded"`, 원인 li 정확히 `[contextRowCause(1, 1)]`
        - quote·source(`Said by {speaker} · Meeting · said on {date} UTC`)·recorder(`/^Recorded by tracer_consultant at Topic v{a} · .+ UTC$/`)·대상 li 2개
        - 주장 절에 `“A본문” — Conditional assumption. Marked as changed by the client statement.`가 있다. 그 뒤 B 문장 0개.
        - `#impact-change-v{t}-official-1-reconsideration` `This change opened reconsideration 1.`
        - 링크 `Open the client statement (S-11)`의 href `/topics/{T}/client-relay#client-statement-1`
        - 양성 뒤 `-by`·`-reason` 0개
        - 읽기 `changes[0]` toMatchObject `{kinds: ["client_statement_recorded"], changed_by: null, reason: null, client_statement: {statement: 1, question: 1, quote, speaker, channel: "meeting", recorder: "tracer_consultant", topic_version: a, targets: [{kind: "claim", version: 1, text: A본문}, {kind: "decision", version: 1, text: wording}]}, official: {official_version: 1, reconsideration: {reconsideration: 1, opened_by_this_change: true}}}`
     8. S-09 링크를 역으로 누르면 S-11 URL이 `#client-statement-1`이고 그 li가 viewport 안에 있다.
     9. 세 페이지 S-02:
        - `executionsRead`로 halted를 확인한다. `#execution-1-state` = `haltedState`, `executionRequest` = `haltedOpen(t, 1, 1)`이다.
        - 소유자·관찰자 S-07: `Recorded for Topic v{a}; the topic is now at v{t}.`, `contextCause(1, "tracer_consultant", t)` 정확히 1개, `genericReason` 없음
        - 소유자 S-08 결정 패널: 같은 문장 1개
        - 컨설턴트 공식 뷰: `Official version 1 (under reconsideration)`, `li[data-opened]` = `[opened(t, contextCause(...))]`
        - 소유자 `attentionRead`: `understanding_outdated` 항목 링크 `{label: "Review the impact (S-09)", anchor: "impact-change-v{t}"}`
        - S-02 주장 A 상태가 `Conditional assumption` 그대로다(표시는 검토가 아님).
     10. SSE: 컨설턴트 probe의 T 알림에 `client_relay`·`topic`·`agreement`·`execution`이 모두 있다(양성). 키는 `notificationKeys`다. probe JSON에 quote·A본문이 없다.
     11. `noLeaks(consultant, [M 제목])`, `noLeaks(owner, [M 제목])`. B본문은 3단계에서 양성으로 보였다.
  2. **표시 없는 답은 무변화 · 대상 검증 · 낡은 버전 · 다른 표시 · replay 권한:**
     1. `setupDecisionTopic(browser, "client-context-unmarked", prepare)`. prepare(로그인 전, 같은 `directory`) 안에서 다음을 한다:
        - 바깥 사안 X(소유자, 컨설턴트 구성원)를 `seedTopicAccounts`로 seed하고 CLI로 주장 X1을 만든다(컨설턴트가 아는 다른 사안 id). 같은 반환값의 `accountId("tracer_owner")`를 `ownerId`로 쓴다. 계정은 seed 간 같은 handle이므로 사안 T에서도 같은 계정이다(`officialTopic`의 `ownerId`와 같은 방식).
        - 사안 T: 주장 A, 관찰자 Only-me 자료 M, 불변 조건 I
     2. `agreeOnWording`·officialize → a. 컨설턴트가 질문 1을 보관한다. 소유자 `probe`를 시작한다.
     3. 컨설턴트 표시 없는 답(체크박스 3개가 보이고 체크하지 않음 = 양성 대조):
        - 요청 키 정확히 엔트리 1 집합(`changes` 없음), 응답 키 정확히 `cursor, question, statement`
        - `#client-statement-1-context` `Not marked as changing the existing context.`, `data-context-change="unmarked"`, 그 뒤 `#client-statement-1-targets` 0개
        - S-11·S-02 `Topic v{a} ·` 그대로
        - S-09 `#impact-review-empty`가 보이고 `ol#impact-changes > li` 0개
        - 공식 뷰 `Official version 1 (current)`
        - 소유자 probe의 T 알림 kind 집합 정확히 `["client_relay"]`
     4. 잡아 둔 요청 본문에 `changes`만 바꿔 `replay`한다. 모두 `ok == false`이고 문구를 포함한다:
        - 9개 → `tooMany`
        - A 두 번 → `duplicate`
        - 무작위 id → R(`noSuchTarget`)
        - X1·M·I(주장으로)·version 0 → 각 응답의 `{ok, status, text}`가 무작위 id 응답과 deep-equal이다. `text`에 X1·M id가 없다.
        - 그 뒤 `reloadClientRelay` 읽기는 진술 1개, 사안 a다.
     5. 낡은 버전:
        1. 소유자 CLI `ReviewClaim { claim_id: A, version: 1, state: "Uncertainty", … }`
        2. 컨설턴트 S-11 체크박스 이름이 live로 `Claim: “A본문” (Uncertainty)`가 된다(양성: `Claim` live 종류).
        3. v1 표시 본문 `replay` → `conflict` 문구를 포함하고 쓰기 0(진술 1개, 사안 a)
        4. 컨설턴트가 UI로 A(v2)를 표시한 답 2를 기록한다. 응답은 `{question: 1, statement: 2, context_topic_version: a + 1}`이다(이 요청을 잡아 둔다).
     6. 같은 command id에 결정 표시만 더한 본문 `replay` → `conflict` 문구, 진술 2개 그대로다.
     7. replay 권한:
        1. CLI `admin topic-member remove --topic T --actor-id {ownerId} --member-handle tracer_consultant` → 컨설턴트 S-11이 `Topic unavailable`이다(`cliLive`).
        2. 잡아 둔 답 2 요청 `replay` → `not found`
        3. 소유자 S-11 다시 읽기: `ul#client-question-1-answers > li`가 정확히 2개이고, 엔트리 1 규칙(한 질문의 답은 진술 번호 오름차순)대로 `data-context-change`가 `["unmarked", "marked"]`다.
        4. S-09 `client_statement_recorded` 행이 정확히 1개다.
  3. **표시한 답의 응답 유실 복구(공식 내용 없음):**
     1. `setupDecisionTopic(browser, "client-context-lost", prepare: 주장 A)`. 결정이 없으므로 `context_targets.decision == null`이다.
     2. 컨설턴트가 질문 1을 보관하고 소유자 `openClientRelay`를 연다. 소유자 S-02 기준값으로 버전 a를 기록한다.
     3. 컨설턴트 `route("**/*record_client_answer*")`에서 `route.fetch()` 뒤 `abort("failed")`(1회)를 건다. A를 표시한 답 폼에서 `Record answer`를 누른다.
        - `#client-answer-1-error` `Outcome unknown. Reload the client relay before trying again.`·`role=alert`
        - 잡은 본문 `request.changes` = `[{claim: {claim_id: A, version: 1}}]`
        - 잡은 결과 `{question: 1, statement: 1, context_topic_version: a + 1}`
     4. 소유자 S-11에 live로 `data-context-change="marked"`가 보인다. 소유자 S-02 `Topic v{a+1} ·`이다.
     5. 컨설턴트 `reloadClientRelay` → 진술 1개. 복구 버튼 `#client-answer-1-recovery` `Record answer again to confirm`이 있고, 오류 줄이 그대로이며, 답 폼 disclosure는 0개다.
     6. 복구 클릭 → 응답 ok, `postData() === lost.body`, 결과는 잡은 결과와 같다. 결과 줄 `contextResult(1, 1, a + 1)`·focus. 그 뒤 복구·오류 0개.
     7. S-09 행 정확히 1개(`impact-change-v{a+1}`). 원인 li 양성 뒤 `Official content` heading·`[id$="-reconsideration"]` 0개. 소유자 S-02는 `Topic v{a+1} ·`이다(a+2 아님).
     8. 원래 요청 `replay` → 같은 receipt, 진술 1개
- 영향받는 기존 spec -- expected: 무변경 통과. 엔트리 1 `client-relay.spec.ts`의 사안에는 후보가 없어 `context_targets`가 생략되고 요청·응답·답 키 집합이 그대로다.
- 라이선스 deny와 NOTICE diff -- expected: exit 0(새 의존성 없음)
- `git diff --stat <baseline> -- crates/domain/tests/golden/` -- expected: 새 파일 2개만, 수정 없음

**Manual checks (if no CLI):**

- 표시한 답 batch를 테스트 출력으로 열어 다음을 확인한다:
  - 이벤트 순서가 `[Recorded, TopicContextAdvanced, ReconsiderationOpened, …JudgmentRequested]`인가
  - expected가 [사안, 중계, 고른 주장, 결정, 공식, 실행]인가
  - `topic_guard`가 `None`인가
  - 반응 이벤트 causation이 진술 event id인가
- 표시 없는 답이 있는 사안의 S-02·S-08·공식 뷰·S-09 JSON이 기록 전과 같은지 확인한다(`read_at_micros` 제외).

## Plan Checkpoint — 설계 요약과 사용자 결정 기본값

**설계 요약:**

- 고객 답을 기록할 때 기록자가 이 사안의 주장·불변 조건·결정을 화면에 보인 버전으로 1–8개 고를 수 있다.
- 고른 것이 있으면 다음이 한 commit이다:
  - 진술(`changes`에 정규화된 대상)
  - 새 원인 `ClientStatementRecorded`/`ClientStatement{statement_id}`의 사안 전진(+1)
  - 5.8 `react`의 모든 expected·이벤트(재논의 열림·5.9 정지)
- 고른 것이 없으면 엔트리 1과 바이트까지 같다.
- 기존 원인 읽기가 S-07·S-08·attention·5.8에 원인 문장을 싣는다. S-09 행은 원문·출처·고른 대상을 보이고 S-11과 서로 링크한다.
- 대상 검증(존재·현재 버전·이 사안)은 구성원 판정과 replay 뒤에 한다. 다른 사안·자료·무작위 id는 같은 응답이다.

**사용자 결정 기본값** (D1–D8 밖의 설계 선택이다. 기본값을 먼저 적었다. 승인이 없으면 기본값으로 진행한다):

1. 표시 시점 — 기본값: 답을 기록할 때만 S-11 답 폼 안에서 고른다. 기록 뒤 표시를 더하거나 바꾸는 명령은 없다(정정·대체는 엔트리 5). 대안: 기록 뒤 별도 "맥락 변경 표시" 명령.
2. 고를 수 있는 대상 — 기본값: 이 사안의 주장(모든 상태)·불변 조건·현재 결정 3종. 자료(Only-me 가능)·핵심 질문·사안 목적·AI 산출물은 제외한다. 대안: Topic members 자료 포함 / 사안 목적 포함.
3. 개수 — 기본값: 합계 1–8개(5.4 전제 한도와 같음). 대안: 종류별 한도 / 무제한.
4. 현재 버전 고정 — 기본값: 요청이 화면의 버전(주장 `ClaimWire.version`, 불변 조건 version, 결정 wording version)을 싣는다. 다르면 `Conflict`이고, 고른 주장·결정 stream을 선언한다. 대안: id만 싣고 commit 시점 버전을 기록(낡은 화면 허용, 선언 없음).
5. 사안 전진 — 기본값: 원인 있는 `TopicContextAdvanced` 하나(+1). `PremiseChanged`·`AlignmentInvalidated`·`ArtifactImpactRecorded`는 쓰지 않는다. 대안: 고른 주장이 전제면 `PremiseChanged` 추가(+2) / 현재 정렬마다 무효화 이벤트.
6. 원인 모양 — 기본값: 진술 하나 = 원인 하나(`ClientStatement{statement_id}`). 대상 목록은 진술 이벤트의 `changes`에 둔다. 대안: 대상마다 carrier(현재 `causes_since` 규칙과 충돌).
7. 원인 유효성 — 기본값: 보는 사람이 현재 구성원일 때만 원인 문장, 그 밖은 일반 문장(`ClaimCorrected`와 같음). 대안: 5.10처럼 보는 사람 무관.
8. 원인 문장(S-07·S-08·attention·5.8) — 기본값: `Client statement {s} recorded by {recorder} changed the existing context at Topic v{t}.`(원문 미포함). 대안: 원문 발췌 포함.
9. S-09 행 — 기본값: kind `client_statement_recorded`, 원인 문장 `Client statement {s} (an answer to question {q}) changes the existing context.`, 고객 진술 블록, 고른 주장만 `changed_by_client_statement` + 검토 상태, `changed_by`·`reason` null, 결정 영향 `Undetermined`(5.7 규칙). 대안: 결정을 고르면 `Determined` / `changed_by` = 기록자.
10. 후보 전달 — 기본값: S-11 읽기의 `context_targets`(`claim_id`·`invariant_id` 포함, 비면 생략; S-08 `premise_candidates` 선례). 대안: 사안 안 순번으로 UUID 없이 / 폼을 열 때 별도 읽기 함수(요청 +1 snapshot).
11. S-11 live 종류 — 기본값: `Topic`·`ClientRelay`에 `Claim`·`Agreement`를 더한다(후보가 바뀌는 종류, 300 ms). 대안: 그대로 두고 낡은 버전은 `Conflict` → Reload에 맡김.
12. 미표시 진술 줄 — 기본값: `Not marked as changing the existing context.`를 보인다(D5 위험 완화). 대안: 아무 줄도 없음.
13. AI 영향 — 기본값: `impacted_derivatives`에서 `ClientStatement`는 false(D2: AI 맥락 밖). 대안: 고른 주장을 인용한 AI 산출물을 stale로 표시.
14. 결과 DTO — 기본값: 표시했을 때만 `context_topic_version`을 싣는다. 대안: 없음(다음 읽기로 확인).
15. digest — 기본값: 미표시는 v1 그대로, 표시는 `client-answer-v2` + 요청 순서. 대안: 정규화 순서(같은 집합이면 순서 무관).
16. attention — 기본값: 새 항목은 없다. 기존 C1/C4·5.8·5.9 항목이 원인 문장·S-09 링크를 받는다. 전용 항목은 엔트리 9다. 대안: 이 엔트리에서 관련 구성원 ChangesAffectingMe 항목.
17. S-02 주장 재검토 — 기본값: `claim_review_need`는 바꾸지 않는다(새 사유는 엔트리 5). S-09 행의 검토 상태만 보인다. 대안: 고른 주장에 S-02 재검토 표시.
18. 화면 문구 — 기본값: Design Notes의 영어 문구 전부(fieldset·도움말·체크박스 이름·진술 줄·S-09 블록·결과 줄). 대안: 사용자가 고친 문구(실제 고객 자료 반영 전 재확인 — envelope Decision).
19. e2e 범위 — 기본값: 3개 시나리오, 3개 계정 + 바깥 사안 1개. 엔트리 1 반영 뒤 42 spec·`existing` 41·stack당 107 test. 대안: 2개 시나리오로 줄이고 응답 유실을 시나리오 1에 합침(+2 test).

## Auto Run Result

- 결과: built. 2026-11-05.
- 게이트(전부 통과): fmt, clippy(+s3/extract), workspace_test 1819 passed, local_blob, s3_blob, extraction, pg_ignored, conformance(memory/PG/Turso), xtask_verify, wasm_build, wasm_clippy, license, e2e_pg 107 passed, e2e_turso 107 passed.
- 리뷰: gpt-6.1-sol 리뷰어 1회, 확인된 결함 없음(재논의 `react`의 모든 이벤트·expected 버전이 같은 batch에 포함됨을 확인).
- 새 golden 2개(기존 golden 변경 없음), 새 이벤트 없음(`ClientStatementRecorded`에 선택 필드 `changes` 추가, 비어 있으면 생략), 마이그레이션·의존성 없음.
- 승인된 편차: 결정 문구 표명(statement)은 자체 stream에 쓰므로 동시성 충돌 대상이 아니다. 충돌 테스트는 결정 문구 개정으로 대체했다.
