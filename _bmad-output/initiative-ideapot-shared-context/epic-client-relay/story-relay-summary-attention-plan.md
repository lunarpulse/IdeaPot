---
title: 'S-02 고객 중계 요약과 attention·알림'
type: 'feature'
ticket: '9'
created: '2026-11-04'
status: 'built'
baseline_revision: 'f1fc5a03c25063238bbbb0d2d9154088ec867709'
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
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-client-relay/story-opinion-and-team-interpretation-plan.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-client-relay/story-statement-correction-plan.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-client-relay/story-relay-record-and-no-response-plan.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-client-relay/story-result-review-relay-plan.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-client-relay/story-client-acceptance-plan.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-facilitation-depth/story-attention-list-plan.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-officialization-and-impact/story-scope-objection-plan.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/architecture-ideapot-shared-context/architecture-ideapot-shared-context.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md'
warnings: ['oversized']
deferred: []
---

<intent-contract>

## Intent

**Problem:** 엔트리 1–8이 끝나도 S-02에는 `Client relay (S-11)` 머리 링크 하나뿐이라, 사안 화면에서 고객 미확인 질문·무응답 기록·현재 공식 버전의 고객 검토 상태를 볼 수 없다(공식 뷰 줄은 "Official view"를 켰을 때만 있다). attention list(4.7)는 중계 기록을 전혀 읽지 않는다. 그래서 고객 진술이 기존 맥락을 바꿔도 관련 구성원은 "왜 바뀌었는지"를 일반 C1/C4 항목으로만 알고, 질문 작성자는 자기 질문에 답이 기록된 것을 S-11을 열어야만 안다. 고객 검토 응답·수용 기록도 관련 구성원에게 전해지지 않는다. 이는 tickets.toml 엔트리 9, D2(A, 사용자 승인 2026-11-04: 맥락 변경 진술·고객 검토 응답은 관련 구성원, 답 기록은 질문 작성자, 무응답 독촉 없음, SSE `client_relay`는 내용 없음), CAP-25, AD-8(attention)·AD-15(알림)를 만족하지 못한다.

**Approach:** 새 이벤트·저장 없이 읽기만 더한다. (1) `ClientRelayService::summary_reflected`[P9]가 snapshot 1회 + 접근 재확인 1회로, 본문 get 없이, 중계 기록만으로 S-02 요약(보관 질문 수·고객 미확인 수·무응답 기록 수·현재 진술 수, 현재 공식 버전의 고객 검토 상태)을 만든다. 시계는 `read_at_micros` 한 곳에만 쓴다. S-02 `Topic` route의 새 `ClientRelaySummary`[P9] 절이 이를 보이고 S-11 링크 `#client-relay-link`를 담는다. 머리의 옛 링크는 지운다. (2) 4.7 `AttentionService`의 사안별 s0에서 순수하게 세 항목 종류를 계산한다: 관련 구성원에게 `client_statement_changed_context`·`client_review_recorded`, 질문 작성자에게 `client_answer_to_your_question`. 모두 `ChangesAffectingMe` 범주라서 개인 설정(즉시·하루 한 번)과 S-01 목록·하루 요약을 그대로 따른다. 사라짐 규칙은 사실(재확인·재진술·대체·재공식화·관련 해제)로만 정한다. 고객의 침묵·미응답 질문·경과 시간은 어떤 항목도 만들지 않는다. (3) live는 attention에 `ChangeKind::ClientRelay`를 더하고, 요약 절은 `ClientRelay`·`Agreement`에 300 ms debounce로 다시 읽는다. SSE·알림 결정은 바꾸지 않는다.

## Boundaries & Constraints

**Always:**

- 이름 표기:
  - `[E1]`: 엔트리 1이 구현하고 커밋한(`2173926`) 이름이다. 최종이다. 근거는 `crates/{domain,application,wire,web}/src/**/client_relay.rs`, `crates/web/src/routes.rs`의 `Link#client-relay-link`, `e2e/support.ts`의 "Client relay (6.1…)" 절이다.
  - `[E2]`: 엔트리 2가 작업 트리에 구현한 이름이다(커밋 전, 이름 최종). `TopicCommandPorts`, `crate::command::topic_command_ports()`다. 이 엔트리는 명령을 더하지 않으므로 직접 쓰지 않는다.
  - `[E3]`–`[E8]`: 엔트리 3–8 승인 계획(`story-context-changing-statement-plan.md`, `story-opinion-and-team-interpretation-plan.md`, `story-statement-correction-plan.md`, `story-relay-record-and-no-response-plan.md`, `story-result-review-relay-plan.md`, `story-client-acceptance-plan.md`)에만 있는 이름이다. 미구현이고 **plan-only**다. 이 계획은 그 이름을 계약으로 쓴다.
  - `[P9]`: 이 계획이 새로 만드는 이름이다. **plan-only**다.
  - 표시가 없는 이름은 HEAD(`bbe3b81`, 코드는 `2173926` + 엔트리 2 작업 트리)에 있다.
  - 구현 시점에 `[E3]`–`[E8]`의 실제 이름이 다르면 실제 이름을 따르고 Plan Change Log에 적는다.
- 승인된 결정은 그대로 구현한다.
  - D2(A): attention은 맥락을 바꾼 고객 진술(3·4·5)·고객 검토 응답(8)이면 **관련 구성원**에게, 자기 질문에 답이 기록되면 **그 질문의 작성자**에게 간다. 무응답·미응답 질문·미응답 결과 중계에 대한 독촉 항목은 누구에게도, 언제도 없다. SSE `client_relay`는 내용 없이 현재 구성원에게 가는 그대로다. 중계 기록은 `ContextAssembler`에 들어가지 않는다. 모든 현재 구성원이 같은 요약을 본다. 비구성원은 없는 사안과 같은 `not found`다.
  - D1(A): S-11은 별도 화면이고 S-02에서 링크로 연다. 이 엔트리의 S-02 요약 줄이 그 링크를 담는다.
  - D3·AD-6: 요약의 고객 검토 상태는 `[E8]` `client_review_for`·`[E7]` `result_relay_currency`의 판정 그대로다. 무응답·팀 합의·공식화·경과 시간에서 수용을 추론하지 않는다. 고객 검토 줄은 팀 합의·공식 상태 표시와 다른 요소다.
- 읽기는 모두 순수 판정이다. 입력은 그 요청의 snapshot 하나뿐이고, 시계·기한·경과 시간·읽음 표시는 항목의 존재·문구·요약 수에 쓰지 않는다. 시계는 기존처럼 `read_at_micros`와 4.7 하루 요약(범주별 "어제" 창)에만 쓴다.
- S-02 요약 읽기(`crates/application/src/services/client_relay.rs`[E1]):
  - `pub async fn summary_reflected(&self, viewer: Uuid, topic_id: Uuid) -> Result<(ClientRelaySummaryWire, LedgerPosition), WorkbenchError>`[P9]를 `ClientRelayService`에 더한다. 순서는 `read_reflected`[E1]와 같다:
    1. `workbench_snapshot` 1회. 없거나 `topic_decision`이 거부면 `NotFound`(같은 응답).
    2. 같은 snapshot에서 `fold_client_relay`[E1]와 `official::current_official`[E7](순수)
    3. 수 계산(아래). 본문 get은 0이다.
    4. `recheck_topic_access`[E1] 1회(snapshot의 사안 버전)
    5. `read_at_micros = clock.now_micros()` 1회
  - 수의 정의(전부 `ClientRelayState`만 읽음):
    - `questions`: 보관한 질문 수(`state.questions.len()`)
    - `unconfirmed_questions`: `question_status(q)`[E6]가 `client_unconfirmed()`[E6]인 질문 수(Kept·Relayed·NoResponseRecorded)
    - `no_response_questions`: `question_status(q) == NoResponseRecorded`인 질문 수(위 수의 부분집합)
    - `statements`: 대체되지 않은(`superseded_by == None`[E5]) 고객 진술 수. 답과 `[E4]` 의견을 모두 센다. 정정(`[E5]`)은 같은 진술이라 수가 늘지 않는다.
  - 고객 검토 상태: 현재 공식 기록이 있으면 `official: Some(ClientRelaySummaryOfficialWire { official_version, latest_client_relay, latest_client_review })`, 없으면 `None`.
    - `latest_client_relay`·`latest_client_review`는 S-02 공식 뷰(`OfficialContentService::read_reflected`, `[E7]`·`[E8]`)가 내는 값과 같은 정의다. 그 계산(`latest_result_relay()` + `result_relay_currency`, `client_review_for(M)` + 그 응답 중계의 currency)을 공용 순수 함수 `pub(crate) fn official_client_review(state: &ClientRelayState, current: &CurrentOfficial) -> (Option<OfficialClientRelayWire>, Option<LatestClientReviewWire>)`[P9]로 뽑아 공식 뷰·`[E8]` S-11 `latest_client_review`·요약이 같이 쓴다. 사본을 만들지 않는다.
  - 보는 사람마다 다른 필드는 없다. 이름·본문·UUID가 없다.
- attention 항목(`crates/application/src/services/attention/items.rs`·`mod.rs`, 4.7 규약):
  - `read_topic_once`에서 s0에 `DomainEvent::ClientRelay(_)`가 하나라도 있을 때만 `fold_client_relay(&s0)`와 (응답이 있을 때만) `current_official(&s0)`을 순수하게 계산하고 `client_relay_items(&read, &state, official.as_ref())`[P9]를 `scope_objection_items` 뒤에 더한다. 없으면 빈 목록이다. 새 snapshot·하위 읽기·본문 get은 0이다.
  - 세 종류(범주는 모두 `AttentionCategory::ChangesAffectingMe`, 중요도 Normal). 정확한 문구는 Design Notes다.
    - K1 `client_statement_changed_context`
      - 출처: `context_reason::causes_since(viewer, s0, premise_changes, 0, None)` 가운데 `valid()`이고 `cause().kind == ChangeCauseKind::ClientStatementRecorded`[E3]인 것. 각 원인의 세부는 `context_reason::client_statement_source(viewer, s0, cause)`[E3, `[E5]`가 `ClientStatementSource::{Recorded, Superseding, Corrected}`로 넓힘]로 얻는다. `[E4]` 의견도 같은 kind라 포함된다.
      - 진술 하나(`statement_id`)에 항목은 많아야 하나다: 그 진술의 가장 늦은 원인(기록·대체 기록 또는 마지막 정정)만 쓴다.
      - 받는 사람: s0 기준 현재 구성원이면서 현재 관련 구성원(`facts.related`)이고, 그 원인 이벤트의 행위자(기록자·`corrected_by`)가 아닌 사람.
      - 사라짐(하나라도 참이면 없음): 그 진술이 대체됨(`superseded_by.is_some()`, 대체한 진술은 자기 원인이 있으면 자기 항목을 가짐), 보는 사람이 원인 사안 버전 t 이상에서 `AlignmentRecorded`·`DecisionStatementRecorded`·`NoChangeConfirmed` 중 하나를 기록함(`acted_since(read, t)`[P9]), 관련 해제, 구성원 제거.
      - key: (kind, topic, `statement_id`, 원인 source event id). since: 그 source event의 `recorded_at`(s0).
    - K2 `client_review_recorded`
      - 출처: 현재 공식 버전 M의 `ClientRelayState::version_review(M)`[E8](그 버전에 매인 현재 응답 가운데 말한 날짜, 그다음 번호가 가장 큰 것). 사안당 많아야 하나다.
      - 받는 사람: 현재 관련 구성원이고 그 응답의 `recorder`가 아닌 사람.
      - 표시한 응답(`changes.is_some()`)의 원인 사안 버전 t는 `causes_since` 가운데 event id가 그 응답 event id이고 kind가 `ClientReviewRecorded`[E8]인 원인의 `topic_version`이다.
      - 사라짐: 그 응답이 더 이상 `version_review(M)`이 아님(대체됨, 같은 버전의 다른 중계에 더 늦게 말한 응답이 기록됨), 재공식화로 M이 바뀜, 관련 해제, 구성원 제거. 표시한 응답은 추가로 `acted_since(read, t)`.
      - 공식 버전 V<M에 매인 응답(재공식화 뒤 과거 중계에 기록한 것 포함)은 항목을 만들지 않는다. S-02 요약의 과거 버전 문장이 보인다.
      - key: (kind, topic, `review_id`, 응답 event id). since: 응답 event의 `recorded_at`.
    - K3 `client_answer_to_your_question`
      - 출처: `posed.author == viewer`인 질문 q마다, `answers_to(q)`[E1] 가운데 대체되지 않은 답 진술 중 번호가 가장 큰 것 A. 질문당 많아야 하나다.
      - A의 "최신 사실"은 A의 마지막 정정 event(`corrections.last()`[E5])가 있으면 그것, 없으면 A의 기록 event다. 행위자는 `corrected_by` 또는 `recorder`다.
      - 받는 사람: 질문 작성자이고 현재 구성원(관련 여부 무관)이며 그 행위자가 아닌 사람.
      - 사라짐: 질문에 대체되지 않은 답이 없음(구조상 생기지 않음), 작성자가 구성원에서 제거됨. 그 밖에는 4.7 E2(`expert_answer_received`)처럼 답이 있는 동안 남는다. 읽음 표시는 항목을 없애지 않는다. 새 정정·대체는 새 key다.
      - key: (kind, topic, 질문 `ClientQuestionPosed` event id, 최신 사실 event id). since: 그 event의 `recorded_at`.
  - 링크는 새 화면 값 `AttentionScreenWire::ClientRelay`[P9]로 S-11 anchor(`client-statement-{s}`[E1], `client-review-{n}`[E8])를 가리킨다. S-09 링크는 기존 `impact_link`/`impact_anchor`다.
  - 문구에는 번호·버전·handle(`member_name` 규칙, 현재 구성원이 아니면 `a former member`)만 담는다. 질문·진술 원문·조건·정정 이유·자료 제목은 담지 않는다.
  - K1 이유 문장은 `[E3]`/`[E5]` 원인 문장 그 자체다. `resolve`의 진술 원인 문장 조립을 순수 `pub(crate) fn client_statement_sentence(snapshot, source: &ClientStatementSource, topic_version: u64) -> String`[P9]로 뽑아 `resolve`와 K1이 같이 쓴다. 이미 순수 함수가 있으면 그것을 쓴다.
- 독촉 금지 불변식(D2):
  - 다음은 어떤 항목·하루 요약·알림도 만들지 않는다: 보관·전달된 미응답 질문, 무응답 기록(`[E6]`), 응답 없는 결과 중계(`[E7]`), 공식화 뒤 미중계 상태, 시간 경과.
  - `client_relay_items`와 `summary_reflected`는 `ClockPort`·`now`를 받지 않는다(시그니처로 고정).
  - 시계를 400일 뒤로 옮겨 읽어도 항목 key·문구 집합과 요약 JSON(`read_at_micros` 제외)이 같음을 테스트로 고정한다.
- live·성능:
  - web `ATTENTION_KINDS`에 `ChangeKind::ClientRelay`를 더한다. 표시 없는 답(K3)·표시 없는 응답(K2)·맥락을 전진시키지 않는 정정·대체(K3 새 key)는 `ClientRelay`만 내기 때문이다. 맥락을 전진시킨 batch(K1, 표시한 K2)는 이미 구독 중인 `Topic`·`Agreement`도 낸다. 기존 300 ms debounce를 그대로 쓴다.
  - `ClientRelaySummary`의 live 종류는 `[ChangeKind::ClientRelay, ChangeKind::Agreement]`다(공식화·재논의는 `Agreement`). live가 깨운 읽기는 모두 300 ms 기다린다(`attention.rs`의 `gloo_timers` 패턴). 첫 로드는 기다리지 않는다.
  - S-02 `TopicWorkbench`·S-07·S-08·공식 뷰·S-09·S-11의 live 종류와 요청 수는 그대로다. S-02 첫 로드에 요청이 정확히 1개(요약 읽기) 는다.
  - `ChangeKind::ClientRelay` doc 주석을 실제 구독자(S-11, S-02 요약, S-02 공식 뷰 `[E7]`, S-02 workbench `[E4]`, attention)로 고친다. enum 값·직렬화는 그대로다.
- 머리 링크 정리: `crates/web/src/routes.rs`의 `Link#client-relay-link`를 지우고, 같은 `id`·접근 이름 `Client relay (S-11)`·`href` `/topics/{id}/client-relay`의 `Link`를 요약 절 안으로 옮긴다. 엔트리 1 spec의 링크 단정(이름·id·href·클릭)은 바꾸지 않고 통과한다.
- 세 backend(memory·PG·Turso)는 요약 읽기와 attention 항목에서 같은 결과를 내야 하고, 공용 conformance로 고정한다. README의 S-02 머리 절·attention 절·S-11 절·e2e 목록·수를 갱신한다.

**Never:**

- 미응답 질문·무응답 기록·응답 없는 중계·미중계 공식 버전·경과 시간에 대한 항목·독촉·기한·timer·배경 작업·예약 알림을 만들지 않는다. 항목 판정·요약 수에 시계·날짜 차이·읽음 표시를 쓰지 않는다.
- 비관련 구성원에게 K1·K2를, 질문 작성자가 아닌 사람에게 K3를 만들지 않는다. 자기가 한 기록(기록자·정정자)으로 자기에게 항목을 만들지 않는다.
- 새 `DomainEvent`·nested arm·`ChangeCauseKind`·`ChangeTarget`·`ChangeKind`·`NotificationDecision`·`AttentionCategory`·알림 설정 필드·migration·projection 열·port 메서드·CLI 명령·golden 파일을 만들지 않는다. 새 `#[allow(clippy::...)]`·`serde_json::Value`를 쓰지 않는다.
- 항목·요약·DOM·접근성 이름·SSE·오류 문구에 구성원·계정·이벤트·진술·응답·content UUID, 질문·진술 원문, 조건, 정정·무응답 이유, 자료 제목을 싣지 않는다(허용: 기존 `topic_id`, 4.7 `item_key` digest, 기존 S-02 anchor). 보는 사람마다 다른 요약 필드, 존재·개수·타이밍 oracle을 만들지 않는다.
- 요약 읽기에서 본문을 get하거나 `OfficialContentService::official_content`·`ClientRelayService::read_reflected`를 부르지 않는다(두 번째 snapshot). attention 읽기에 사안당 snapshot·하위 읽기를 더하지 않는다.
- 고객 검토 상태를 팀 합의·공식 상태와 한 표지로 합치지 않는다. 요약에 `Agreed`·`Approved`·`Confirmed` 같은 합친 문구를 쓰지 않는다.
- 기존 4.7·5.x 항목의 판정·key·문구, `[E3]`–`[E8]` 화면 문구·DOM id·JSON 바이트, 기존 e2e 단정, 기존 golden hex를 바꾸지 않는다. `#client-relay-link`의 이름·id·href를 바꾸지 않는다.
- 이 엔트리 밖: S-01 사안 목록의 요약, 이메일·푸시, 중계 기록의 AI 맥락 조립(deferred-work 그대로), 결과 중계 정정·철회, KF-1 통합 suite(11).

## I/O & Edge-Case Matrix

| Scenario | Input / State | Expected Output / Behavior | Error Handling |
|----------|--------------|---------------------------|----------------|
| 맥락 바꾼 답 | 소유자 O(관련)의 Q1에 비관련 C가 결정 표시 답(진술 1, 원인 사안 v t) | O: K1(`Client statement 1 recorded by C changed …`) + K3, 관련 R: K1, C: 없음. K1 링크 S-11 `client-statement-1`·S-09 `impact-change-v{t}` | 없음 |
| 미표시 답 | 같은 상태, 표시 없는 답 | O: K3만, R·C: 없음. 사안 버전 그대로 | 없음 |
| 자기 질문 자기 답 | O가 자기 Q에 답 기록 | O에게 K3 없음 | 없음 |
| 의견 표시 | C가 `[E4]` 의견에 주장 표시 | O·R: K1, K3 없음 | 없음 |
| 재확인으로 해소 | R이 사안 v ≥ t에서 이해 확인·결정 표명·변경 불필요 확인 중 하나 | R의 K1 사라짐, O의 K1 남음 | 없음 |
| 정정 | C가 진술 1을 정정(`[E5]`, 새 원인) | 옛 K1 key 사라지고 새 K1(정정 문장), O의 K3 새 key(읽지 않음) | 없음 |
| 대체 | R이 진술 1을 대체하는 진술 2 기록(`[E5]`, 전진) | 진술 1의 K1 사라짐. O: 진술 2의 K1(대체 문장)과 진술 2로 새 key의 K3. R(행위자)·C(비관련): K1 없음 | 없음 |
| 관련 해제·제거 | R이 관련 해제 / O가 구성원 제거 | 그 사람의 K1·K2 사라짐 / 그 사안 항목 전부 사라짐 | 제거된 scope는 NotFound |
| 수용 응답 | 공식 v1 중계 1, C가 Accepted 기록 | O·R: K2 수용 문구·S-11 `client-review-1`, C 없음. 요약 검토 줄 `accepted` | 없음 |
| 표시한 변경 요청 | R이 응답 1을 대체하는 ChangeRequested + 결정 표시(원인 v t) | 옛 K2 사라짐, O: K2(표시 문구·S-09 링크), R·C 없음. O가 v ≥ t에서 재표명하면 사라짐 | 없음 |
| 재공식화 | 공식 v2 | v1 응답의 K2 사라짐. 요약에 `[E8]` 과거 버전 문장 | 없음 |
| 과거 중계 응답 | v2 뒤 중계 1(v1)에 응답 | K2 없음, 요약 과거 문장만 바뀜 | 없음 |
| 침묵 | 보관 Q2, 전달된 Q1(400일 전), Q1 무응답 기록, 결과 중계 무응답 | 어느 구성원에게도 새 항목 없음. 항목 key 집합이 중계 기록 전과 같음. 요약 `2 kept · 2 unconfirmed … 1 with no response recorded` | 없음 |
| 먼 미래 시계 | 위 상태에서 시계 +400일 | 항목 key·문구 집합 같음, 하루 요약 없음, 요약 JSON `read_at_micros` 외 같음 | 없음 |
| 하루 한 번 설정 | O가 `Changes that affect you` = Once a day | K1·K2·K3 `announce: false`, 다음 UTC일 요약 줄에 수가 들어감, 같은 날 요약 없음 | 없음 |
| 읽음 | O가 K3 `Mark as read` | K3 `Read`로 남음, R 목록 그대로. 새 정정 뒤 새 key는 Unread | 없음 |
| 요약 없음 | 중계 기록·공식 내용 없음 | `No client questions or client statements are recorded yet.`, 검토 줄 없음, 링크 있음 | 없음 |
| 공식만 | 공식 v1, 중계 기록 없음 | 검토 줄 = `[E7]` `not_relayed` 문구 | 없음 |
| 비구성원 | 비구성원·없는 사안·파싱 못 하는 id로 요약 읽기 / attention scope | 같은 응답, 절 렌더 안 함 | NotFound(`not found`) |
| 다른 사안 | 사안 A 중계 기록 | 사안 B의 요약·항목·S-01 B 항목 무변화 | 없음 |
| 경합 | attention s0 뒤 s2 전에 중계 commit(사안 버전 무변화) | s0 기준 목록(부분 목록 아님), 이어지는 `ClientRelay` live 읽기가 반영 | 없음 |
| 옛 데이터 | 엔트리 1–8 ledger·golden | 그대로 decode. 중계 기록 없는 사안의 attention JSON·바이트 그대로 | 없음 |

</intent-contract>

## Code Map

- `crates/application/src/services/client_relay.rs`[E1] -- `summary_reflected`[P9], `official_client_review`[P9](공식 뷰·`[E8]` S-11과 공용)
- `crates/application/src/services/official.rs` -- `[E7]` `current_official`·`[E8]` `latest_client_review` 계산을 `official_client_review`로 바꿔 부름(동작 무변경)
- `crates/application/src/services/context_reason.rs` -- `client_statement_sentence`[P9] 추출(`resolve` 무변경 동작)
- `crates/application/src/services/attention/mod.rs` -- `read_topic_once`의 중계 fold 게이트와 `client_relay_items` 호출
- `crates/application/src/services/attention/items.rs` -- `client_relay_items`·`acted_since`·`client_relay_link`[P9], K1–K3
- `crates/application/src/lib.rs` -- 새 이름 re-export(필요한 것만)
- `crates/application/src/testkit/conformance/persistence.rs`, `…/persistence/client_relay_attention.rs`(새) -- `[E8]` `client_relay_review` 뒤 호출
- `crates/wire/src/client_relay.rs`[E1] -- `ClientRelaySummaryWire`·`ClientRelaySummaryOfficialWire`[P9]
- `crates/wire/src/attention.rs` -- `AttentionScreenWire::ClientRelay`[P9]
- `crates/wire/src/lib.rs` -- `ChangeKind::ClientRelay` doc 주석
- `crates/wire/tests/envelope_round_trip.rs` -- 화면 값 `"client_relay"`, 요약 DTO 키 집합
- `crates/web/src/client_relay.rs`[E1] -- `read_client_relay_summary_reflected` 서버 함수, `ClientRelaySummary` 컴포넌트, `client_relay_href`[P9](`[E3]`/`[E8]`가 같은 helper를 두었으면 재사용), `client_review_line`[E7/E8] 공용 입력
- `crates/web/src/routes.rs` -- 머리 `Link#client-relay-link` 삭제, `ClientRelaySummary` mount
- `crates/web/src/attention.rs` -- `ATTENTION_KINDS`에 `ClientRelay`, `link_href`의 `ClientRelay` arm, 렌더·kind 테스트
- `crates/web/src/official.rs` -- `client_review_line` 호출 입력 정리(문구 무변경)
- 테스트: `crates/application/tests/client_relay_attention.rs`(새), `crates/application/tests/attention.rs`(중계 없는 사안 회귀만, 단정 무변경), `crates/application/tests/notifications.rs`(행 추가), `crates/server/tests/client_relay_attention_access.rs`(새)
- `e2e/client-relay-attention.spec.ts`(새), `e2e/support.ts`(helper, `settledTopicText` 확장), `e2e/playwright.config.ts`(testMatch), `README.md`

## Tasks & Acceptance

**Execution:**

- [ ] `crates/wire/src/client_relay.rs`·`attention.rs`·`lib.rs` -- 요약 DTO 2개(`#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq)]`, Option은 모듈 규칙대로 언제나 직렬화), `AttentionScreenWire::ClientRelay`(`is_topic` 거짓), `ChangeKind` doc -- 요약·링크 계약
- [ ] `crates/application/src/services/client_relay.rs`·`official.rs`·`context_reason.rs` -- `summary_reflected`, `official_client_review` 추출·공용화, `client_statement_sentence` 추출 -- 요약 읽기와 한 정의
- [ ] `crates/application/src/services/attention/{mod,items}.rs` -- 중계 fold 게이트, K1–K3, `acted_since`, 링크 -- 항목 계산
- [ ] `crates/application/tests/client_relay_attention.rs`(새) -- I/O 표 전 행(memory, 4.7 `attention.rs` fixture·가짜 시계·세는 reader 패턴 재사용). 추가 단정:
  - 종류마다 생성·사라짐 표와 key 재계산(새 사실 = 새 key), `Draft` 범주·중요도·링크 정확 일치
  - 먼 미래 시계(+400일): `items` 전부 같음, `summaries` 빔, 요약 JSON이 `read_at_micros` 외 같음
  - 침묵 상태에서 세 구성원의 항목 key 집합이 중계 기록 전과 같음(전달·무응답·결과 중계 각각 뒤)
  - 하루 한 번 설정: `announce == false`, 다음 UTC일 `ChangesAffectingMe` 요약 수, 같은 날 없음
  - 세는 reader: 요약 읽기 = `workbench_snapshot` 1 + `topic_access_snapshot` 1 + 본문 get 0. attention 사안당 snapshot·하위 읽기·본문 get 수가 중계 기록 전과 같음
  - 공용 계산: 요약 `official`이 같은 snapshot의 `OfficialContentService::read_reflected` `latest_client_relay`·`latest_client_review`와 같음
  - 프라이버시: 요약 JSON이 세 구성원에 같고 `contains_uuid` 거짓. 항목 JSON(`topic_id` 제외)에 UUID·원문·조건·이유 없음. 비구성원 요약 == 없는 사안 == 파싱 못 하는 id. 다른 사안 항목 0
  - `mark_attention_read`가 K1–K3 key를 받고, 사라진 K key는 `NotFound`(4.7 규칙 그대로)
- [ ] `crates/application/tests/notifications.rs` -- 행 3개: 작성자가 아닌 구성원의 답 기록, 표시한 답, 응답 기록. 모든 현재 구성원(작성자·관련·비관련)에게 같은 내용 없는 종류(`client_relay`, 표시 batch는 `[E3]` 종류 그대로), 비구성원·다른 사안 `None`, 제거된 사람은 replay에서 제외 -- 알림 결정 무변경 고정
- [ ] `crates/application/src/testkit/conformance/persistence/client_relay_attention.rs`(새) -- 고정 TOPIC `Uuid::from_u128(0x6A900)`, `owner`·`second_principal`. raw seed(구성원·관련·질문·표시 답·공식 v1·중계·응답). 세 backend에서 `summary_reflected` JSON(`read_at_micros` 정규화)과 두 사람의 attention 항목(key·kind 문구·링크)이 같은 transcript -- 읽기 parity
- [ ] `crates/server/tests/client_relay_attention_access.rs`(새) -- 계정 A(소유자·관련), B(관련), C(비관련), E(비구성원). 미인증 요약 `not found`, E 요약 == 무작위 UUID 요약, A·B·C 요약 JSON 같음·키 정확히 `no_response_questions, official, questions, read_at_micros, schema_version, statements, topic_version, unconfirmed_questions`, attention: C 답 기록 뒤 A K1+K3·B K1·C 없음, `link.screen == "client_relay"` 직렬화, UUID 스캔
- [ ] `crates/web/src/client_relay.rs`·`routes.rs`·`attention.rs`·`official.rs` -- 서버 함수, 요약 절(상태 4개), 머리 링크 이전, attention live 종류·href, `client_review_line` 입력 공용화. 렌더 테스트(`dioxus_ssr`): 요약 없음/수 있음/공식 not_relayed/수용/과거 버전 줄, 로딩·오류 줄과 링크가 언제나 있음, `not found`면 절 없음, `article`·`role=status` 없음, 링크 접근 이름·id·href. attention: `ClientRelay` 링크 href가 S-01·S-02 모두 `/topics/{id}/client-relay#{anchor}`, kind 테스트 `a_client_relay_change_refreshes_the_list`, 요약 kind 테스트(`ClientRelay`·`Agreement`만)
- [ ] `e2e/client-relay-attention.spec.ts`(새)·`e2e/support.ts`·`e2e/playwright.config.ts`·`README.md` -- Verification의 3개 시나리오, helper, `settledTopicText`가 요약 절 정착을 기다림, config 등록(`[E8]` `client-relay-acceptance.spec.ts` 바로 뒤), README(S-02 머리 절 "Client relay (S-11)" 문장 → 요약 절, attention 절 종류 3개·독촉 없음, S-11 절 진입 문장, e2e 목록·수)

**Acceptance Criteria:**

- Given 세 구성원(소유자·관련 O, 관련 R, 비관련 C)과 O의 질문 1, when C가 결정을 표시한 고객 답을 기록하면, then 새로고침 없이 O의 attention에 K1과 K3, R에 K1이 생기고 C에는 없으며, 항목에는 번호·handle·사안 버전만 있고 진술 원문·UUID가 없다.
- Given 위 K1, when R이 원인 버전 이상에서 이해 확인이나 결정 표명을 하면, then R의 K1만 사라지고 O의 K1은 남는다.
- Given 공식 v1 중계, when C가 고객 수용을 기록하면, then O·R에 K2가 생기고 S-02 요약 검토 줄이 `[E8]` 수용 문구로 바뀌며 S-08 공식 상태 줄·사안 버전은 그대로다. when 재공식화되면, then K2는 사라지고 요약은 과거 버전 문장을 보인다.
- Given 보관·전달·무응답 기록·응답 없는 결과 중계만 있는 사안, when 누구든 attention을 읽으면(시계를 멀리 옮겨도), then 항목 집합은 중계 기록 전과 같고 S-02 요약 수만 바뀐다.
- Given 어느 사안의 S-02, when 페이지를 열면, then 머리 링크 줄에는 S-11 링크가 없고 요약 절 안에 `Client relay (S-11)`(`#client-relay-link`) 하나가 있으며 엔트리 1 spec이 바꾸지 않고 통과한다.
- Given memory·PG·Turso, when conformance를 돌리면, then `client_relay_attention`이 같은 transcript다. 기존 golden·이벤트 바이트는 그대로이고 새 golden은 없다.
- Given PG·Turso compose, when 등록된 e2e 전체를 돌리면, then 엔트리 8 반영 뒤 수에 spec +1(`existing` +1)·stack당 test +3을 더한 수가 모두 통과한다.

## Implementation Notes

- 요약은 `ClientRelayService::summary_reflected`에서 권한 판정한 하나의 snapshot을 순수 fold하고, 사안 버전으로 접근을 한 번 재확인한 뒤 읽기 시각만 기록한다. 본문 저장소 읽기·하위 read 호출·고객 침묵에서의 상태 추론은 추가하지 않았다.
- `official_client_review`를 공식 뷰·S-11·요약이 공유하고, 고객 진술 원인 문장도 `client_statement_sentence`를 공유한다. 기존 이벤트·canonical/golden·저장소 schema·SSE 전달 결정은 변경하지 않는다.
- S-02의 기존 `#client-relay-link`는 같은 접근 이름·href를 유지한 채 요약 절로 옮긴다. 요약은 적용된 값을 refresh 오류에도 보존하며, 첫 읽기는 즉시, `ClientRelay`·`Agreement` live 읽기는 300ms debounce한다. 기존 workbench·S-07·S-08의 구독 종류는 바꾸지 않는다.
- 새 application 계약 테스트 13개, 서버 접근 테스트 1개, wire 고정 키/화면 왕복 테스트 2개, 요약 SSR/구독 테스트 4개와 attention 링크/구독 테스트를 추가했다. 기존 `attention.rs` 32개·알림 결정 테스트·기존 중계 테스트도 통과했다. memory persistence conformance 및 PG conformance 1개·Turso conformance 7개가 모두 통과했다.
- 최종 검증: workspace all-targets check, workspace clippy `-D warnings`, wasm web clippy `-D warnings`, `cargo fmt --check`, domain/wire/application/web(server)/adapters(pg,turso) 테스트, 서버 접근 3개와 SSE 31개가 exit 0이다. command별 명령·exit·경과 시간·전체 로그는 `/tmp/ideapot-entry69-20261106/commands.json` 및 같은 디렉터리의 `.log`에 남겼다.
- PG compose 이미지를 빌드한 뒤 요청된 20개 spec을 각각 별도 invocation으로 실행하여 54개 테스트가 모두 통과했다(새 spec 3개 포함). 엔트리 1 spec은 수정 없이 2개 모두 통과했다. 빌드 398.81초와 브라우저 실행 시간은 로그에 구분되어 있다. 등록 목록은 `Total: 125 tests in 48 files`였으며 existing은 47 spec이다. 종료 후 `docker compose --profile e2e down -v`도 exit 0이다.
- 기존 golden diff는 비었고 새 golden·이벤트·migration·의존성은 없다. 저장소 루트 `target/`는 계속 없으며 모든 cargo subprocess에 지정된 외부 target/sccache 환경을 명시했다. 전체 PG/Turso compose suite 및 저장소 전체 최종 gate는 오케스트레이터가 실행할 범위로 남긴다. plan 상태·baseline·frozen intent는 보존했다.
- 독립 리뷰의 e2e patch 2건을 반영했다. 재공식화 직전에 공식 v1의 표시 없는 미수용 응답 3을 기록하여 O·R의 같은 K2 key가 실제 DOM에 보임을 확인하고, v2 공식화 전에 시작한 attention 읽기에서 그 정확한 key가 사라짐을 검증한다. 과거 중계 응답은 응답 4로 이동했으며 기존 검토 문장 단정은 번호를 따라 유지했다.
- 답·검토 응답·무응답 이유를 여러 줄 sentinel로 기록한다. decoded attention·요약·알림은 `containsJsonString`으로, 입력하지 않은 S-02의 DOM·접근성 surface는 양성 reflected 상태 뒤 `noLeaks`로 전체 sentinel과 각 줄을 검사한다. 입력 중인 actor 탭이나 원문을 합법적으로 보여 주는 S-11은 스캔하지 않는다.
- 리뷰 patch 검증: TypeScript `tsc --noEmit` 통과, compose 이미지 rebuild 1회(554.35초), PG `client-relay-attention --repeat-each=2` 6개 통과(브라우저 1.3분), 변경 없는 `client-relay` 2개 통과(12.9초), `down -v` exit 0이다. 첫 반복 실행에서 새 검토 문장 단정이 기존 reconsideration 문장을 빠뜨려 실패했으며 기존 `reviewLine(..., {r:1,s:t})` helper 입력을 정확히 고친 후 통과했다. 명령·exit·경과 시간·로그는 `/tmp/ideapot-entry69-review-20261106/commands.json`에 기록했다.

## Plan Change Log

- 2026-11-06: 구현 시점 README의 실제 기준은 47 spec / existing 46 / stack당 122 test였다. 엔트리 9의 +1/+1/+3을 적용해 48/47/125로 갱신했다.
- 2026-11-06: 사전 캡처 검색에서 `client-relay.spec.ts:87/209`의 `settledTopicText(owner, decisionPanel(owner))`가 중계 기록 전후를 비교함을 확인했다. 오케스트레이터가 S-08 패널은 새 요약 절을 포함하지 않으므로 중단 대상이 아니라고 명시했다. 기존 단정은 유지했다. 전체 페이지·`main`·기본 `settledTopicText(page)` 캡처도 검색했으며, 중계 기록 변경을 가로질러 새 요약을 포함하는 비교나 검토 줄의 page-wide `getByText` 단정은 발견되지 않았다.
- 2026-11-06: 엔트리 8의 실제 웹 공용 검토 문장 함수는 `client_review_status(official_version, latest_client_relay, latest_client_review)`였다. `client_review_line`은 응답이 없는 경우의 기존 하위 함수다. 문구·기존 테스트·호출 규약을 보존하기 위해 요약도 `client_review_status`를 재사용하며 사본이나 이름 변경을 만들지 않았다.
- 2026-11-06: 실제 도메인의 `question_status`는 질문 번호를 받고 `Option<ClientQuestionStatus>`를 반환한다. 구현은 `record.posed.question`으로 조회한다. `official_client_review`는 기존 `current_official_facts`의 날짜 산술 및 검토의 중계 참조 검증 오류를 보존하기 위해 계획의 순수 tuple 대신 `Result<(Option<OfficialClientRelayWire>, Option<LatestClientReviewWire>), WorkbenchError>`를 반환한다. 외부 I/O·시계 입력은 추가하지 않았다.
- 2026-11-06: 엔트리 1·3·8의 알림 결정 테스트에 이미 세 원본 batch가 있었다. fixture를 중복하지 않고 해당 테스트 안에 답 1행·표시 답 2행·검토 응답 1행의 명시적 결정 단정을 추가했다. 기존 비구성원·다른 사안·제거 후 replay 단정과 배치 전체 단정은 그대로 유지한다.
- 2026-11-06: 실제 결정 표명 명령은 현재 맥락의 이해 확인을 선행 조건으로 요구한다(`decide_record_decision_statement`). 브라우저 시나리오 1의 소유자 재표명 전에 현재 버전의 이해 확인을 추가하고, K1 해소 대기는 그 확인 전에 시작한다. K3의 Read 유지 단정은 그대로 둔다.
- 2026-11-06: 실제 구성원 명령에는 독립적인 관련 해제 동작이 없다(`MembershipAction`: Admit/Remove/Relate). 관련 해제 회귀는 실제 Remove 후 Admit으로 현재 구성원이면서 관련 집합에서 빠진 상태를 만들어 검증한다. 새 명령·이벤트·테스트 전용 production API는 추가하지 않는다.
- 2026-11-06: 기존 application `attention.rs`의 테스트 전용 `kind()`는 알려지지 않은 action 문장에 panic하므로 새 K1 항목이 있는 기존 fixture 두 개가 실패했다. K1/K2/K3의 정확한 action 분류 arm만 추가했고 기존 항목 판정·기대 집합 단정은 변경하지 않았다. 새 application 해소 테스트의 결정 표명은 이해 확인과 별개로 해당 branch를 검증하도록 `Hold`를 사용한다(Agree는 현재 이해 확인이 선행되어야 함).
- 2026-11-06: 독립 리뷰의 재공식화 해소 증명 부족을 수정하기 위해 합의 재확인 후 표시 없는 미수용 응답 3을 추가한다. 그 K2의 존재·정확한 key를 먼저 확인한 뒤 재공식화만으로 사라지게 하며, 이후 과거 응답은 4로 기록한다. 단정 삭제·완화나 production 변경은 없다.
- 2026-11-06: 독립 리뷰의 프라이버시 검증 범위 부족을 수정했다. 여러 줄 답·응답·이유와 decoded JSON 문자열 검사를 추가하고 K2의 최초·표시 대체·표시 없는 후속·과거 버전 읽기 및 S-02 DOM/접근성 surface까지 누출 검사를 넓혔다.

## Review Triage Log

- [low][patch][해결] `e2e/client-relay-attention.spec.ts`의 기존 재공식화 경로는 이해 확인으로 K2가 이미 사라진 뒤 빈 집합을 검사했다. 표시 없는 현재 공식 응답의 K2를 O·R에게 실제 표시한 다음 공식화 v2 전 waiter를 설치하고 같은 key의 해소를 확인하도록 수정했다. PG 반복 2회 모두 통과했다.
- [low][patch][해결] 같은 spec의 기존 프라이버시 단정은 첫 시나리오의 단일 줄 원문과 직렬화 텍스트에 치우쳤다. 여러 줄 sentinel, `containsJsonString`의 decoded attention·요약 검사, 양성 reflected 상태 이후 비작성 S-02 DOM/접근성 검사(K2 포함)를 추가했다. 입력 actor/S-11은 제외했으며 PG 반복 2회 모두 통과했다.

## Design Notes

- **plan checkpoint 아님:** 엔트리 9는 `plan_checkpoint`가 없다. 사용자 게이트 없이 끝의 기본값대로 구현한다. D2는 기본안 A로 승인되었다(2026-11-04).
- **요약을 어디서 계산하나(기본값 1):**
  - S-02 공식 뷰 줄(`[E7]`)은 "Official view"를 켰을 때만 mount되므로 요약 자리가 될 수 없다.
  - `TopicWorkbenchWire`에 넣으면 요청은 늘지 않지만, 검토 상태 때문에 무거운 workbench 읽기가 `Agreement`(모든 표명)마다 다시 돈다. 또 attention이 안에서 부르는 workbench 읽기의 키 집합이 바뀐다. 그래서 피한다.
  - 그래서 본문 get 0의 가벼운 전용 읽기 하나를 두고, live는 `ClientRelay`·`Agreement`에만 300 ms debounce로 반응한다. 대가는 S-02 첫 로드 요청 +1(snapshot 1 + 접근 재확인 1)이다.
  - ticket이 `workbench.rs`를 S-02로 가리키지만, 절은 같은 S-02 화면의 `Topic` route(`routes.rs`, 옛 링크 자리)에 둔다. `TopicWorkbench` 절의 텍스트·live 종류·읽기를 바꾸지 않기 위해서다.
- **항목 사라짐 규칙의 근거(4.7 "다음 단계가 보는 사람의 행동인 동안"):**
  - K1: 관련 구성원의 다음 단계는 "고객이 한 말을 읽고 바뀐 맥락에서 다시 확인·표명하기"다. 그래서 원인 버전 이상에서 그 사람이 이해 확인·결정 표명·변경 불필요 확인 중 하나를 기록하면 끝난다. 사안 버전 비교라 시계가 없다. 기존 C1/C4와 함께 보이지만, K1은 "고객 진술 때문"이라는 원인과 S-11 링크를 준다.
  - K2: 응답 기록 자체는 팀 상태를 바꾸지 않는다(D3). 그래서 "현재 공식 버전의 고객 검토 상태를 정하는 응답"인 동안만 있다(4.7 E2처럼 읽을 거리). 재공식화·대체로 끝난다. 표시한 응답만 K1과 같은 재확인 규칙이 더해진다.
  - K3: 4.7 E2(`expert_answer_received`)와 같은 성질이다. 답이 있는 동안 남고, 읽음은 `Read`로만 바꾼다. 정정·대체는 새 key라 다시 Unread가 된다.
  - 진술·응답·질문마다 항목이 많아야 하나라서 목록이 중계 기록 수만큼 불어나지 않는다.
- **독촉이 생길 수 없는 이유:** 세 종류 모두 "기록된 사실"(고객 진술·응답)에서만 생긴다. 기록이 없는 상태(미응답·무응답·미중계)는 출처 집합에 들어가지 않는다. 판정 함수가 시계를 받지 않는 것은 시그니처와 먼 미래 시계 테스트로 고정한다.
- **K1 출처를 원인 carrier로 잡는 이유:** "맥락을 바꾼 진술"의 유일한 정의는 `[E3]`/`[E5]`의 `TopicContextAdvanced{ClientStatementRecorded}`이고, 검증(`client_statement_source`: 보는 사람 현재 구성원, event·stream·사안 일치)이 이미 있다. 표시한 답·의견, 맥락 진술의 정정·대체, 인용된 진술의 정정·대체(`[E5]` `revision_advances`)가 모두 같은 원인이라 하나의 출처로 덮인다. 고객 검토 응답은 원인 kind가 `[E8]` `ClientReviewRecorded`라 K1에 들어가지 않고 K2가 표시 여부를 함께 다룬다(같은 사실에 항목 둘을 만들지 않음).
- **S-02 요약 절 DOM·문구**(e2e가 그대로 쓴다. `{q}`·`{u}`·`{r}`·`{s}` = 위 네 수):
  - `section#client-relay-summary[data-component="client-relay-summary"][aria-label="Client relay summary"]`. 읽기가 적용되면 `data-reflected-cursor="{cursor}"`
  - 위치: `Topic` route에서 머리 링크 줄(`← Topics`·`Sharing settings`·`Impact review (S-09)`)과 refresh alert 뒤, `AttentionList` 앞
  - 적용된 읽기가 있을 때:
    - `p#client-relay-summary-counts`
      - 질문·진술이 모두 0: `No client questions or client statements are recorded yet.`
      - 그 밖: `Client questions: {q} kept · {u} unconfirmed by client · {r} with no response recorded (not an answer, agreement or acceptance). Client statements recorded: {s}.`
    - 공식 내용이 있으면 `p#client-relay-summary-review[data-client-review=…]`(+ 과거 버전 응답이면 `data-past-client-review=…`). 문구·속성 값은 `#official-client-review`와 같은 `client_review_line`[E7/E8]이다. 공식 내용이 없으면 없다.
    - `Link#client-relay-link` `Client relay (S-11)` → `/topics/{id}/client-relay`
  - 첫 읽기 전: `p#client-relay-summary-loading` `Loading client relay summary…`(role 없음) + 같은 링크
  - 읽기 실패(적용된 값 없음): `p#client-relay-summary-error[role=alert]` `The client relay summary could not be loaded.` + `button#client-relay-summary-retry` `Retry client relay summary` + 같은 링크. 적용된 값이 있으면 refresh 실패에도 그 값을 유지한다.
  - `not found`: 절을 렌더하지 않는다(사안 화면이 이미 unavailable을 보임).
  - 목록·`article`·`role=status`는 쓰지 않는다. 요약 줄은 S-08·공식 뷰 요소 안에 있지 않다.
- **attention 문구**(4.7 표시 규칙 그대로: `Reason:`·`Impact:`·`Needed action:`·링크. `{t}` = 원인 사안 버전, `{current}` = 지금 사안 버전, `{N}` = 응답이 매인 공식 버전, `{n}` = 응답 번호, `{k}` = 결과 중계 번호, `{q}` = 질문 번호, `{s}`·`{p}` = 진술 번호, `{v}` = 문안 버전, 이름 = `member_name`):
  - K1 `client_statement_changed_context`
    - Reason: `client_statement_sentence` = `[E3]` `Client statement {s} recorded by {recorder} changed the existing context at Topic v{t}.` / `[E5]` `Client statement {n} recorded by {recorder}, which supersedes client statement {s}, changed the existing context at Topic v{t}.` / `[E5]` `Client statement {s} corrected by {corrector} to wording v{v} changed the existing context at Topic v{t}.`
    - Impact: `You are a related member. Understanding checks and decision statements from before Topic v{t} are no longer current.`
    - Needed action: `Read what the client said, then check your understanding or state your position again at Topic v{current}.`
    - 링크: `Open the client statement (S-11)` → `client_relay` `client-statement-{현재 진술 번호}`, `Review the impact (S-09)` → `impact-change-v{t}`(`impact_link`)
  - K2 `client_review_recorded`
    - Reason(결과별): `{recorder} recorded that the client accepted official version {N} (client review response {n} to relay {k}).` / `… accepted official version {N} with conditions (client review response {n} to relay {k}).` / `… did not accept official version {N} (client review response {n} to relay {k}).` / `… requested changes to official version {N} (client review response {n} to relay {k}).`
    - Impact: 수용 `The client's acceptance is recorded only for official version {N}. It does not change the team's agreement or the official content.`, 조건부는 뒤에 ` The client's conditions are in the client relay (S-11).`, 미표시 미수용·변경 요청 `It is not marked as changing the existing context, so the topic, its agreement and its official content are unchanged.`, 표시 `It changed the existing context at Topic v{t}. Understanding checks and decision statements from before it are no longer current.`
    - Needed action: 미표시 `Read the client's response.`, 표시 `Read the client's response, then check your understanding or state your position again at Topic v{current}.`
    - 링크: `Open the client response (S-11)` → `client_relay` `client-review-{n}`. 표시하면 `Review the impact (S-09)`를 더한다.
  - K3 `client_answer_to_your_question`
    - Reason: 기록 `{recorder} recorded the client's answer to your question {q} as client statement {s}.` / 대체 `{recorder} recorded what the client said later in answer to your question {q} as client statement {s}; it supersedes client statement {p}.` / 정정 `{corrector} corrected the record of the client's answer to your question {q} (client statement {s}, wording v{v}).`
    - Impact: `It is the client's answer in their own words, recorded by the team; it is not a team interpretation or the team's agreement.`
    - Needed action: `Read the client's answer.`
    - 링크: `Open the client's answer (S-11)` → `client_relay` `client-statement-{s}`
  - 링크 href(S-01·S-02 공통): `/topics/{topic_id}/client-relay#{anchor}`. S-11의 첫 적용 읽기 hash 스크롤(`[E3]`·`[E8]`)이 그 li로 간다. 어떤 링크 이름도 `Client relay (S-11)`·사안 제목과 같지 않다.
- **exhaustive-match·새 값 체크리스트(새 이벤트 없음 → 새 golden 없음):**
  - 컴파일러가 강제하는 곳: web `attention.rs` `link_href`의 `AttentionScreenWire` match, `ClientRelaySummaryWire`·`ClientRelaySummaryOfficialWire` struct literal(새 곳뿐), `official_client_review`로 바꾼 호출부
  - 리뷰로 확인하는 곳:
    - wire `envelope_round_trip.rs`의 화면 값 `check` 목록(`"client_relay"`)·`is_topic` 단정
    - attention kind tag 문자열 3개가 기존 tag와 겹치지 않음(`item_key` 입력)
    - `client_relay_items`의 원인 kind 필터(`ClientStatementRecorded`, `ClientReviewRecorded`). 뒤에 중계 원인 kind가 늘면 이 필터와 K2 t 계산에 arm이 필요하다는 주석을 둔다.
    - `ClientRelayState` 조회(`question_status`·`superseded_by`·`corrections`·`version_review`)가 `[E5]`–`[E8]` 실제 이름과 맞음
  - 무변경 확인: `DomainEvent`·`ClientRelayEvent`·`ChangeCauseKind`·`ChangeTarget`·`ChangeKind`·`NotificationDecision`·`AttentionCategory`, `event_wire`·`ledger_codec`·PG/Turso `topic_store`·testkit `commit_memory`·legacy identity·SSE 매핑. `git diff --stat <baseline> -- crates/domain/tests/golden/`가 빈 출력이다.
  - `cargo check --workspace --all-targets --features ideapot-adapters/pg,ideapot-adapters/turso`로 나머지를 찾는다.
- **프라이버시 리뷰 체크리스트:**
  1. 요약이 모든 현재 구성원에게 같은가(보는 사람 플래그 없음). 수는 모든 구성원이 S-11에서 이미 보는 기록만 세는가(D2, 존재 oracle 아님).
  2. 비구성원·없는 사안·파싱 못 하는 id가 같은 `not found`이고, 그때 절이 렌더되지 않는가.
  3. 항목이 그 사람 자신의 s0·s2 권한 판정을 거친 사실에서만 나오는가. 관련 여부·질문 작성자는 S-02·S-11에서 이미 모두에게 보이는 사실인가.
  4. 항목·요약·DOM·접근성 이름·링크·`data-*`에 UUID(허용: `topic_id`, `item_key` digest)·원문·조건·이유·자료 제목이 없는가. 이름이 handle 또는 `a former member`인가.
  5. 다른 사안의 중계 stream을 읽지 않는가(`fold_client_relay`는 snapshot 사안의 stream만). S-01에서 사안마다 따로 계산되는가.
  6. SSE가 바뀌지 않았는가(`client_relay`는 내용 없음, 현재 구성원만, replay 재판정).
  7. 중계 기록이 `ContextAssembler`·`EvidenceUsed`·S-04에 들어가지 않는가.
  8. e2e 누출 검사가 자기가 입력한 page를 스캔하지 않는가.
- **성능(PG advisory lock, 4.7 교훈):**
  - 요약 읽기: `workbench_snapshot` 1 + `topic_access_snapshot` 1, 본문 get 0. live는 `ClientRelay`·`Agreement`만, 300 ms debounce.
  - attention: 사안당 snapshot·하위 읽기·본문 get 수 그대로. 중계 fold와 `current_official`은 s0 위의 순수 계산이고 중계 이벤트가 있을 때만 한다(`fold_reconsiderations` 중복은 CPU뿐, snapshot 0). live에 `ClientRelay` 하나가 는다(기존 300 ms debounce).
  - S-02 첫 로드 요청은 +1이다. 다른 화면은 그대로다.
- **e2e·복구 교훈(이전 리뷰):**
  - 이 엔트리는 명령을 더하지 않는다. 그래서 응답 유실 복구 회귀는 필요 없다. 기존 `Mark as read`·중계 명령의 복구 경로는 그대로다(바꾸지 않음).
  - 항목 존재·부재는 `attentionRead`(응답 `json().catch(() => null)`)로 그 동작이 일으킨 live 읽기를 기다린 뒤 단정한다. 대기는 동작 **전에** 시작한다. 부재 단정은 같은 읽기의 양성 조건(예: 다른 항목 존재·요약 줄 갱신) 뒤에 한다.
  - baseline 항목 key 집합은 새로 연 page의 읽기(`openTopicAttention`)에서 잡는다.
  - 한 page commit 뒤 다른 page가 같은 사안 버전을 보일 때까지 기다린 뒤 그 page에서 다음 commit을 한다.
  - 요약 줄·검토 줄은 id로 찾는다(`#official-client-review`와 같은 문구가 Official view에서 함께 보일 수 있음). 구현자는 `e2e/client-relay-*.spec.ts`에서 검토 줄 문구를 page 전체 `getByText`로 찾는 단정을 grep한다. 있으면 멈추고 보고한다(단정을 고치지 않음).
  - `settledTopicText`는 `[data-component="client-relay-summary"]`가 있으면 `data-reflected-cursor`가 비지 않고 `Loading client relay summary…`가 없을 때까지 기다린다. 구현자는 기존 spec의 `innerText`·`settledTopicText`·`stableText` 캡처를 grep한다. 캡처 사이에 중계 기록이 바뀌는 spec이 있으면 멈추고 보고한다.
  - `<option>` 문구·pre-commit 상태를 단정하지 않는다. `Promise.withResolvers`·`page.clock`을 쓰지 않는다(시간 불변식은 application 테스트 몫). 시각 줄은 `/ · .+ UTC$/`, `read_at_micros`는 정규화한다. 목록에 `article`을 쓰지 않는다.
- **다른 엔트리와의 계약:**
  - 3·4·5: K1은 `[E3]`/`[E5]` 원인·`client_statement_source`·원인 문장을 그대로 쓴다. `[E5]` `claim_review_items`의 인용 재검토 항목(주장 작성자)은 그대로이고 K1과 별개다.
  - 6: 요약 수는 `question_status`·`client_unconfirmed`. 무응답·전달은 항목을 만들지 않는다.
  - 7·8: 검토 줄은 `client_review_line`, 공식 뷰와 공용 `official_client_review`. K2는 `version_review(M)`이고 표시 여부는 응답의 `changes`다.
  - 10: 웹 `Controller`·`Recovery` 사본 정리는 이 엔트리와 무관하다.
  - 11: KF-1 10단계 "S-02에서 고객 미확인·미수용 사실이 팀 합의와 따로 분명함"은 이 요약 절과 문구를 쓴다.
- **남는 위험:**
  - 요약 읽기가 S-02 첫 로드와 모든 `Agreement` 변경에 요청 1개를 더한다. 합의가 잦은 spec에서 PG 경합이 조금 는다(debounce로 묶음).
  - 이해 확인·결정이 아직 없는 사안에서는 K1을 끝낼 행동이 늦게 생긴다. 관련 해제나 이후 행동까지 남는다.
  - K3·미표시 K2는 E2처럼 오래 남을 수 있다(읽음으로만 정리).

## Verification

**Commands:** (`set -o pipefail`, run-owned 로그, `unset RUST_LOG`, `RUST_BACKTRACE=1`. 컨테이너에서 물려받은 `CARGO_TARGET_DIR=/mnt/build/cargo-magicpot`·`RUSTC_WRAPPER=/mnt/build/bin/sccache`·`SCCACHE_DIR=/mnt/build/sccache-magicpot`를 먼저 확인하고, 저장소 루트에 `target/`가 없는지 본다. cargo는 한 번에 하나만 실행한다.)

- `cargo check --workspace --all-targets --features ideapot-adapters/pg,ideapot-adapters/turso` -- expected: exit 0
- `cargo fmt --all` 뒤 `cargo fmt --check`, `cargo clippy --workspace --all-targets --features ideapot-adapters/pg,ideapot-adapters/turso -- -D warnings` -- expected: exit 0, 새 `#[allow(clippy::...)]` 0건
- 테스트 -- expected: exit 0:
  - `cargo test -p ideapot-wire`, `-p ideapot-application`(특히 `--test client_relay_attention --test attention --test notifications`), `-p ideapot-domain`(무변경 회귀)
  - `-p ideapot-web --features server`
  - `-p ideapot-server --features test-kit --test client_relay_attention_access --test attention_access --test client_relay_access` + SSE(`--lib sse::tests`)
- PG conformance(`DATABASE_URL=postgres://postgres:postgres@127.0.0.1:55434/postgres cargo test -p ideapot-adapters --features pg --test pg_persistence_conformance -- --ignored`)·Turso conformance(`cargo test -p ideapot-adapters --features turso --test turso_persistence_conformance`) -- expected: exit 0(`client_relay_attention` 세 backend 같은 transcript)
- `cargo clippy -p ideapot-web --features web --target wasm32-unknown-unknown -- -D warnings` -- expected: exit 0
- targeted PG compose e2e를 각각 별도 invocation으로 -- expected: 통과. 대상: `client-relay-attention`, `client-relay`, `client-relay-context`, `client-relay-interpretation`, `client-relay-correction`, `client-relay-record`, `client-relay-result-review`, `client-relay-acceptance`, `attention-list`, `epic-facilitation-depth`, `live-updates`, `topic-workbench`, `consensus`, `officialization`, `reconsideration`, `ai-stale`, `private-revision`, `invariant-impact`. 무관한 spec 여럿이 timeout으로 실패하면 `cat /proc/loadavg /proc/pressure/io`를 보고 부하가 낮을 때 다시 돌린다.
- 전체 PG·Turso compose suite(orchestrator) -- 수 규칙(상태 공식):
  - 엔트리 8 반영 뒤 실제 수를 S8 spec·`existing` E8·stack당 T8 test라 한다. 엔트리 8 계획의 예상값은 47·46·122다.
  - 이 엔트리는 spec +1(`existing` +1)·test +3을 더한다. expected는 (S8+1) spec·`existing` (E8+1)·stack당 (T8+3) test 통과, 예상값대로면 **48 spec·`existing` 47·125 test**다.
  - 구현 시점에 엔트리 3–8 가운데 반영되지 않은 것이 있으면 HEAD의 실제 수(`npx playwright test --list`와 README)에 같은 +1·+1·+3을 적용하고 Plan Change Log에 적는다. 이 계획을 쓸 때 HEAD README는 41 spec·104 test·baseline 40이다.
  - README의 "N spec files and M tests"와 "runs the K baseline specifications"를 엔트리 8 반영 뒤 값에서 +1·+3·+1로 바꾼다.
- 새 `e2e/client-relay-attention.spec.ts`(`existing` project). 공통: 세 `TRACER_*_PASSWORD`와 `IDEAPOT_CLI`, 시나리오마다 자기 사안, `test.setTimeout(240_000)`, 계정은 `setupDecisionTopic`의 `tracer_owner`(O, 소유자·관련)·`tracer_observer`(R, 관련)·`tracer_consultant`(C, 비관련). `[E1]`·`[E3]`·`[E6]`–`[E8]` helper(`openClientRelay`·`poseClientQuestion`·`recordClientAnswer`(`marks`)·`recordClientRelay`·`recordClientNoResponse`·`openResultPreview`·`recordResultRelay`·`recordClientReview`·`reviewNotRelayed`·`reviewRelayed`·`reviewLine`·`pastReview`·`contextCause`)와 4.7 helper(`attentionRead`·`openTopicAttention`·`itemByKey`·`attentionReasons`)를 재사용한다.
  - `support.ts` 새 helper[P9]: `relaySummary(page)` = `section[data-component="client-relay-summary"]`, `relaySummaryRead<T>(page, accept)`(`settledRead`로 `read_client_relay_summary_reflected`), 문구 함수 `relayCounts(q, u, r, s)`·상수 `noRelayRecords`, K 문구 함수 `statementChangedImpact(t)`·`recheckAction(current)`·`answerReason(actor, q, s)`·`answerImpact`·`readAnswer`·`reviewReason(outcome, recorder, n, k, v)`·`acceptanceImpact(v, conditional?)`·`unmarkedReviewImpact`·`markedReviewImpact(t)`·`readResponse`, 타입 `AttentionLink = { label: string; anchor: string; screen?: "impact" | "client_relay" }`
  1. **맥락 바꾼 답·작성자 항목·해소:**
     1. `setupDecisionTopic(browser, "client-attention", () => {})`, `agreeOnWording(fixture, "Agree")` → a. 세 page의 S-02 요약: `#client-relay-summary-counts` = `noRelayRecords`, `#client-relay-summary-review` 0개, 절 안 `#client-relay-link` `href=/topics/{T}/client-relay`, page 전체 `getByRole("link", { name: "Client relay (S-11)", exact: true })` 1개.
     2. baseline: 세 page `openTopicAttention` → key 집합 K0(page별).
     3. O가 S-11에서 `poseClientQuestion` → Q1. R의 S-02(live): 요약 `relayCounts(1, 1, 0, 0)`. 동작 전에 시작한 R·C의 `attentionRead`가 오면 key 집합 = K0(미응답 질문은 항목 없음).
     4. C `recordClientAnswer(consultant, 1, { …, date: day(0), marks: [`Decision wording v1: “${flow.wording}”`] })` → 진술 1, t = a+1. 동작 전에 세 page의 `attentionRead`를 시작한다:
        - O: K1 reason `contextCause(1, "tracer_consultant", t)`, impact `statementChangedImpact(t)`, action `recheckAction(t)`, links toEqual `[{label: "Open the client statement (S-11)", anchor: "client-statement-1", screen: "client_relay"}, {label: "Review the impact (S-09)", anchor: `impact-change-v${t}`, screen: "impact"}]`, `category === "changes_affecting_me"`, `importance === "normal"`. K3 reason `answerReason("tracer_consultant", 1, 1)`, links `[{… "Open the client's answer (S-11)", "client-statement-1", "client_relay"}]`.
        - R: K1만(같은 문구), K3 reason 없음.
        - C: 그 읽기에 K1·K3 reason 없음(양성: 읽기가 왔고 C의 다른 key는 그대로).
        - O·R 응답 텍스트에서 `topic_id` 값을 지운 뒤 `uuid` 없음, 답 원문 없음(O·R page는 원문을 입력하지 않음).
        - O probe: kind에 `client_relay`가 있고 키는 `notificationKeys`, 원문 없음.
        - O의 S-02 요약(live) `relayCounts(1, 0, 0, 1)`, DOM `itemByKey(O, K1)`의 링크 href `/topics/{T}/client-relay#client-statement-1`.
     5. O가 K1의 `Open the client statement (S-11)` 클릭 → URL `…/client-relay#client-statement-1`, `li#client-statement-1`이 viewport 안. 다시 `/topic/{T}`.
     6. R `checkUnderstanding`(현재 버전 t) → 동작 전에 시작한 R의 `attentionRead`(조건: K1 key 없음 ∧ C1 이유 없음)가 온다. O의 목록(reload)에는 K1이 남는다(양성).
     7. O가 K3 `Mark as read` → `Marked as read.`, reload 뒤 K3 `Read`로 남음. O `stateDecision("Agree", …)`(t) → O의 K1 사라지고 K3(Read) 남음.
  2. **고객 검토 응답 항목·재공식화:**
     1. `setupDecisionTopic(browser, "client-attention-review", () => {})`, `agreeOnWording`, `openPreview(observer)`·`officialize(observer)` → v1(a). O·R S-02 요약 검토 줄 = `reviewNotRelayed(1)`, `data-client-review="not_relayed"`. baseline K0.
     2. C `openResultPreview`·`recordResultRelay` → 중계 1. 요약 줄 = `reviewRelayed(1, day(0), 1)`(live). 동작 전에 시작한 세 `attentionRead`의 key 집합 = K0(응답 없는 중계는 항목 없음).
     3. C `recordClientReview(consultant, 1, { outcome: "accepted", … })` → 응답 1. O·R: K2 reason `reviewReason("accepted", "tracer_consultant", 1, 1, 1)`, impact `acceptanceImpact(1)`, action `readResponse`, links `[{"Open the client response (S-11)", "client-review-1", "client_relay"}]`. C: 없음. 요약 줄 `reviewLine("accepted", 1, 1, 1, day(0))`, `#decision-official-status` 그대로, S-02 `Topic v{a} ·` 그대로.
     4. R `recordClientReview(observer, 1, { outcome: "change_requested", replaces: { review: 1, kind: "later_response" }, marks: [결정 표시] })` → 응답 2, t = a+1. O: 응답 1의 K2 key 사라지고 새 K2 reason `reviewReason("change_requested", "tracer_observer", 2, 1, 1)`, impact `markedReviewImpact(t)`, action `recheckAction(t)`, links에 `impact-change-v{t}` 추가. R(기록자)·C(비관련): K2 없음.
     5. O·R이 현재 버전에서 `checkUnderstanding`·`stateDecision(Agree)` → O의 K2 사라짐(양성: 같은 읽기에서 C4 해소). `openPreview(owner)`·`officialize(owner)` → v2. 요약 줄 = `reviewNotRelayedSince(2, 1, day(0), 1)` + ` ` + `pastReview("change_requested", 1, 2, day(0), 2)`, `data-past-client-review="change_requested"`.
     6. C가 과거 중계 1에 `accepted`(`replaces: later_response 2`) 기록 → 응답 3. 요약 과거 문장이 `pastReview("accepted", 1, 3, day(0), 2)`로 바뀐 뒤(양성) O·R 목록에 K2 reason 없음.
  3. **침묵·프라이버시·요약 수·링크 이전:**
     1. `setupDecisionTopic(browser, "client-attention-silence", prepare)`. prepare에서 바깥 사안 O′(`seedTopicAccounts`, 소유자만, 제목 기록). `agreeOnWording`·공식화 v1. 세 page baseline K0.
     2. C: Q1·Q2 보관, `recordClientRelay(consultant, 1, { channel: "email", date: day(-400) })`. O: `recordClientNoResponse(owner, 1, { reason, date: day(0) })`. C: 결과 중계 1(`day(0)`).
     3. R S-02(live): 요약 `relayCounts(2, 2, 1, 0)`, 검토 줄 `reviewRelayed(1, day(0), 1)`. 세 page의 `relaySummaryRead` JSON이 `read_at_micros` 정규화 뒤 같고, 키 정확히 `no_response_questions, official, questions, read_at_micros, schema_version, statements, topic_version, unconfirmed_questions`, `official` 키 `latest_client_relay, latest_client_review, official_version`, `latest_client_review === null`, `uuid` 없음.
     4. 세 page `openTopicAttention` 새로 열기 → key 집합 = K0, 어떤 링크도 `screen === "client_relay"`가 아님. S-01(`/`)의 `attentionRead(page, null, …)`에도 이 사안의 `client_relay` 링크가 없음.
     5. 비구성원: C의 S-02 로드에서 잡은 요약 읽기 요청을 `topic_id`만 O′·`randomUUID()`로 바꿔 `replay` → 두 `{ok, status, text}`가 같고 `not found` 포함, O′ id 미포함. `noLeaks(consultant, [O′ 제목])`.
     6. 머리 링크: `main` 안 `#client-relay-link`는 정확히 1개이고 `#client-relay-summary` 안에 있다. `#impact-review-link` 다음 형제가 S-11 링크가 아니다.
     7. 제거: CLI `admin topic-member remove --topic T --actor-id {ownerId} --member-handle tracer_consultant` → C `Topic unavailable`(`cliLive`), 그 뒤 `#client-relay-summary` 0개, 잡은 요약 요청 `replay` → `not found`.
- 영향받는 기존 spec -- expected: 무변경 통과. 중계 기록이 없는 사안의 요약 줄은 고정 문구이고 같은 화면 캡처 사이에 바뀌지 않는다. 공식화가 있는 사안은 공식화 뒤 검토 줄이 생긴다(공식화 전후 `main` 텍스트 동일 단정이 있으면 멈추고 보고).
- 라이선스 deny와 NOTICE diff -- expected: exit 0(새 의존성 없음)
- `git diff --stat <baseline> -- crates/domain/tests/golden/` -- expected: 빈 출력(새 golden 없음)

**Manual checks (if no CLI):**

- 코드 리뷰로 확인한다:
  - `client_relay_items`·`acted_since`·`summary_reflected`의 판정 경로에 `ClockPort`·`now_micros`가 없는가(`read_at_micros` 한 곳 제외)
  - 요약 읽기가 본문 get·두 번째 snapshot을 하지 않는가, attention이 사안당 새 읽기를 하지 않는가
  - `official_client_review`·`client_statement_sentence`·`client_review_line`에 사본이 없는가
  - `routes.rs` 머리 링크 줄에 S-11 링크가 없는가

## 설계 기본값(기록용, 사용자 게이트 없음)

1. S-02 요약 계산 위치 — 기본값: `ClientRelayService::summary_reflected` 전용 가벼운 읽기(snapshot 1 + 접근 재확인 1, 본문 0), `Topic` route의 `section#client-relay-summary`에 mount, live `ClientRelay`·`Agreement` 300 ms. 대안: `TopicWorkbenchWire` 필드(요청 0, workbench가 `Agreement`마다 다시 읽음).
2. 요약 수 — 기본값: 보관 질문 수·고객 미확인 수(`client_unconfirmed`)·무응답 기록 수(`NoResponseRecorded`)·대체되지 않은 진술 수(답+의견). 대안: 질문 수 생략 / 맥락 바꾼 진술 수 추가.
3. 요약 검토 줄 — 기본값: 공식 내용이 있을 때만, `#official-client-review`와 같은 `client_review_line` 문구·속성(공용 `official_client_review`). 대안: 짧은 별도 문구(두 번째 문구 정의).
4. 요약 문구 — 기본값: `No client questions or client statements are recorded yet.` / `Client questions: {q} kept · {u} unconfirmed by client · {r} with no response recorded (not an answer, agreement or acceptance). Client statements recorded: {s}.`
5. 머리 링크 — 기본값: 머리 `Link#client-relay-link`를 지우고 같은 id·이름·href로 요약 절 안에 둔다(로딩·오류 상태에도 보임, `not found`면 없음). 대안: 머리 링크 유지 + 요약 절에 별도 링크.
6. 범주 — 기본값: K1·K2·K3 모두 `ChangesAffectingMe`(Normal, 개인 설정·하루 요약을 따름). 대안: 미수용·변경 요청 K2를 `DissentAndPremises`(High, 끌 수 없음).
7. K1 출처 — 기본값: 검증된 `ClientStatementRecorded` 원인 carrier(표시 답·의견, 정정·대체 원인 포함), 진술당 가장 늦은 원인 하나. 대안: 표시한 기록만(정정·대체 원인 제외).
8. K1 받는 사람 — 기본값: 현재 관련 구성원 가운데 원인 행위자가 아닌 사람. 대안: 행위자 포함.
9. K1 사라짐 — 기본값: 원인 버전 이상에서 본인의 이해 확인·결정 표명·변경 불필요 확인, 진술 대체, 관련 해제. 대안: 사안 버전이 원인 버전에서 움직이면 사라짐(5.10 결과 항목 방식).
10. K2 출처 — 기본값: 현재 공식 버전의 `version_review(M)` 하나, 관련 구성원(기록자 제외). 과거 버전 응답은 항목 없음. 대안: 중계마다 현재 응답 하나씩.
11. K2 사라짐 — 기본값: 대체·더 늦은 응답·재공식화·관련 해제, 표시한 응답은 K1 재확인 규칙 추가. 대안: 표시 없는 응답도 재확인 규칙.
12. K3 — 기본값: 질문 작성자(관련 무관, 답 행위자가 아닐 때)에게 질문당 하나, 최신 답 사실(기록·대체·정정)로 key, E2처럼 답이 있는 동안 남음. 대안: 작성자가 그 진술을 인용한 해석 주장을 기록하면 사라짐.
13. 독촉 — 기본값: 미응답·전달·무응답·미중계·응답 없는 중계·경과 시간은 어떤 항목·요약·알림도 만들지 않음, 판정에 시계 없음, +400일 시계 테스트. 대안: 없음(D2).
14. 항목 문구 — 기본값: Design Notes의 영어 문구, K1 이유는 `[E3]`/`[E5]` 원인 문장 그대로. 대안: 사용자가 고친 문구(실제 고객 자료 반영 전 재확인 — envelope Decision).
15. 링크 화면 — 기본값: 새 `AttentionScreenWire::ClientRelay`(`"client_relay"`), href `/topics/{id}/client-relay#{anchor}`(S-01·S-02 공통). 대안: S-02 anchor로만 연결.
16. live — 기본값: `ATTENTION_KINDS` += `ClientRelay`, SSE·알림 결정·`ChangeKind` 무변경(doc만). 대안: 없음.
17. 알림 결정 표 — 기본값: 코드 무변경, application `notifications.rs`에 중계 batch 행 3개 추가. 대안: 행 추가 없음(엔트리 1–8 행으로 충분).
18. golden — 기본값: 없음(새 이벤트 없음). 대안: 없음.
19. conformance — 기본값: 새 `client_relay_attention` 모듈로 요약·항목 parity. 대안: memory application 테스트만.
20. e2e 범위 — 기본값: 3개 시나리오(맥락 바꾼 답·작성자 항목·해소 / 검토 응답·재공식화 / 침묵·프라이버시·요약·링크), 3개 계정 + 바깥 사안 1개. 엔트리 8 반영 뒤 수 +1 spec·`existing` +1·stack당 +3 test(예상 48·47·125). 대안: 2개 시나리오(+2 test).

## Auto Run Result

- 결과: built. 2026-11-08.
- 게이트(전부 통과): fmt, clippy(+s3/extract), workspace_test 2166 passed, local_blob, s3_blob, extraction, pg_ignored, conformance(memory/PG/Turso), xtask_verify, wasm_build, wasm_clippy, license, e2e_pg 125 passed, e2e_turso 125 passed.
- e2e_pg 첫 실행(34분, 호스트 부하)에서 서로 무관한 5건(consensus, facilitation-mode 2건, officialization 외)이 타임아웃으로 실패했고 같은 stage 재실행에서 전부 통과했다.
- 리뷰: gpt-6.1-sol 리뷰어 1회, low 2건(재공식화 시 K2 해소 e2e 미검증, 다중 줄 누출 검사)을 모두 패치했다. 운영 코드 결함 없음.
- 새 golden·이벤트 없음, 마이그레이션·의존성 없음. 구현 중 coder 슬라이스가 provider 429로 중단되어 task 워커가 이어받았다(리뷰가 잔여물 없음 확인).
