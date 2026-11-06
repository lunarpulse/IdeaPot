---
title: '결과 검토 중계: 공식 버전 중계 미리보기와 중계 기록'
type: 'feature'
ticket: '7'
created: '2026-11-04'
status: 'built'
baseline_revision: '9bc57e31edf96fe3d44452584e40e93ebc570b48'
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
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-client-relay/story-ports-consolidation-plan.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-client-relay/story-context-changing-statement-plan.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-client-relay/story-opinion-and-team-interpretation-plan.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-client-relay/story-statement-correction-plan.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-client-relay/story-relay-record-and-no-response-plan.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-officialization-and-impact/story-officialization-tracer-plan.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-officialization-and-impact/story-execution-records-plan.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-officialization-and-impact/story-reconsideration-plan.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-officialization-and-impact/story-execution-freeze-plan.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/architecture-ideapot-shared-context/architecture-ideapot-shared-context.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md'
warnings: ['oversized']
deferred: []
---

<intent-contract>

## Intent

**Problem:** 엔트리 1–6 뒤에도 팀이 공식화한 결과를 고객에게 전했다는 사실을 남길 곳이 없다. 그래서 S-02 공식 뷰의 "공식 v1(현재)"만 보면 고객이 그 결과를 검토했는지, 아직 전해 듣지도 못했는지 알 수 없다. 팀 합의·공식화가 고객 수용처럼 읽힐 여지도 남는다. 또 재공식화(5.1)·재논의(5.8) 뒤에 고객이 들은 것이 과거 공식 버전이라는 사실을 보일 수 없고, 엔트리 8은 고객 응답을 "중계된 공식 버전 하나"에 매길 대상이 없다. 이는 D7(사용자 승인 2026-11-04)·CAP-25·AD-6(고객 수용은 팀 합의와 독립)·에픽 Done-when의 "팀 합의·공식화는 고객 수용으로 보이지 않는다"를 만족하지 못한다.

**Approach:** 엔트리 1의 사안별 중계 stream에 nested 이벤트 `ResultReviewRelayed`(결과 중계 번호, 중계한 공식 기록의 event id·공식 버전·결정 wording 버전·공식 기록의 사안 버전, 그때의 공식 상태(현재/재논의 중/현재 합의 아님), 채널, 중계한 날짜, 중계자)를 더한다. 현재 사안 구성원 누구나 S-11의 결과 검토 절에서 **중계 미리보기**를 연다. 미리보기는 5.1 공식 읽기와 같은 정의로 고른 현재 공식 버전의 문구·조건·불확실성·버전·공식 상태만 보이고, 고정 문장 `Internal agreement and client acceptance are separate.`를 보인다. 구성원은 그 미리보기에서 채널·날짜만 입력해 "전했다"는 사실을 기록한다. 시스템은 고객에게 아무것도 보내지 않는다. 요청은 미리보기를 연 시점의 공식 버전·공식 상태를 싣는다. commit 시점에 그것이 현재와 다르면 `Conflict`이고, batch는 공식 stream을 `OfficialState.version`으로 선언한다(5.3 규칙). 공식 내용이 없으면 거부한다. 이후 공식 상태가 바뀌면 순수 함수 `result_relay_currency`가 각 중계를 `Current`·`ReconsideredSince`·`Replaced`로 판정한다. S-11은 재공식화된 중계를 `Relayed official version v{N}; current is v{M}.`로 보인다. S-02 공식 뷰는 팀 합의·공식 상태 줄과 따로 `p#official-client-review`(`Client review: … — no client response recorded.`)를 보인다. 실행 정지(5.9)는 미리보기·기록·DTO 어디에도 싣지 않는다.

## Boundaries & Constraints

**Always:**

- 이름 표기:
  - `[E1]`: 엔트리 1이 구현하고 커밋한(HEAD `2173926`) 이름이다. 최종 이름이다. 근거 파일은 `crates/domain/src/client_relay.rs`, `crates/application/src/services/client_relay.rs`, `crates/wire/src/client_relay.rs`, `crates/web/src/client_relay.rs`, `e2e/support.ts`의 "Client relay (6.1…)" 절이다.
  - `[E2]`: 엔트리 2 계획(`story-ports-consolidation-plan.md`, 승인, 구현 중)의 이름이다. `TopicCommandPorts`, `crate::command::topic_command_ports()`가 해당한다.
  - `[E3]`·`[E4]`·`[E5]`·`[E6]`: 엔트리 3–6 승인 계획(`story-context-changing-statement-plan.md`, `story-opinion-and-team-interpretation-plan.md`, `story-statement-correction-plan.md`, `story-relay-record-and-no-response-plan.md`)에만 있는 이름이다. 미구현이고 **plan-only**다.
  - `[P7]`: 이 계획이 새로 만드는 이름이다. **plan-only**다.
  - 표시가 없는 이름은 HEAD(`2173926`) 코드에 있다.
  - 구현 시점에 `[E2]`–`[E6]`의 실제 이름이 다르면 실제 이름을 따르고 Plan Change Log에 적는다. 엔트리 2가 끝나지 않았으면 `ClientRelayPorts`[E1]·모듈 `ports()`[E1]를 쓴다.
- 승인된 결정은 그대로 구현한다.
  - D7(A): 중계 내용은 현재 공식 버전의 문구·조건·불확실성·버전(공식 버전·결정 wording 버전·공식 기록의 사안 버전)과 공식 상태 표지뿐이다. 입장·이유·구성원 handle(동의자·공식화한 사람)·전제·비공개 내용·실행 상태는 미리보기에 없다. 시스템은 고객에게 보내지 않는다. 구성원이 전한 사실(채널·날짜)만 기록한다. S-04 외부 대상 공유는 만들지 않는다.
  - D2: 모든 현재 구성원이 같은 내용을 본다. 비구성원·없는 사안·파싱할 수 없는 id는 같은 `not found`다. SSE는 기존 `client_relay`(내용 없음, 현재 구성원)다. AI 맥락 조립에 넣지 않는다.
  - D4: 관련 여부와 상관없이 현재 구성원 누구나 중계를 기록한다. 중계자 handle이 보인다.
  - D3·AD-6 경계: 중계는 고객 응답·수용이 아니다. 이 엔트리의 모든 중계는 `No client response recorded`다. 응답·수용 기록은 엔트리 8이다.
  - 고정 경계: 고객은 로그인하지 않고 고객용 화면이 없다.
- 공식 내용의 가시성(코드로 확인함): `OfficialContentService`(`crates/application/src/services/official.rs`)는 doc 그대로 "current topic members, related or not"에게 공식 기록을 보인다. 판정은 `AccessService::topic_decision`이고, S-11 읽기(`ClientRelayService::read_reflected`[E1])와 같은 판정이다. 그래서 미리보기 내용을 S-11의 모든 현재 구성원에게 보이는 것은 새 공개가 아니다. 미리보기는 공식 뷰가 보이는 `agreed_by`·`officialized_by`·`premises`도 싣지 않으므로 공식 뷰보다 좁다.
- 저장(AD-2·AD-3·AD-7). migration·projection 열·port 메서드·새 `DomainEvent` 변형은 만들지 않는다.
  - `ClientRelayEvent`[E1]에 arm `ResultReviewRelayed(ResultReviewRelayed)`[P7]를 `[E6]` arm 뒤에 더한다. `DomainEvent::ClientRelay`[E1] 안의 nested arm이다. ledger `event_type`은 `"ClientRelay"` 그대로다. serde는 externally tagged newtype arm이다.
  - `ResultReviewRelayed { result_relay: u64, topic_id: Uuid, topic_version: u64, official_event_id: Uuid, official_version: u64, wording_version: u64, official_topic_version: u64, standing: RelayedOfficialStanding, channel: ClientChannel, relayed_on_micros: i64, relayer: Uuid }`[P7]
    - canonical 키(이름순): `channel, event_type, official_event_id, official_topic_version, official_version, relayed_on_micros, relayer, result_relay, standing, topic_id, topic_version, wording_version`. `event_type`은 `"ResultReviewRelayed"`다.
  - `pub enum RelayedOfficialStanding { Current, UnderReconsideration { reconsideration: u64, since_topic_version: u64 }, NotCurrent { agreed_topic_version: u64 } }`[P7] (`Copy`, serde 기본 externally tagged)
    - canonical은 `ClientStatementKind`[E1]처럼 map이고 키는 이름순이다:
      - `Current`: `kind`
      - `UnderReconsideration`: `kind, reconsideration, since_topic_version`
      - `NotCurrent`: `agreed_topic_version, kind`
    - `kind` 값은 `"Current"|"UnderReconsideration"|"NotCurrent"`다.
  - 필드의 의미:
    - `result_relay`: 사안 중계 stream 안에서 1부터 stream 순서대로 매기는 결과 중계 번호다. 질문·진술·`[E6]` 전달·무응답 번호와 따로 센다. 유일하고 바뀌지 않는다.
    - `topic_version`: 그 commit이 판단한 snapshot의 사안 버전이다(AD-7 당시 맥락).
    - `official_event_id`·`official_version`·`wording_version`·`official_topic_version`: 중계한 `DecisionOfficialized`의 header event id·`official_version`·`wording_version`·`topic_version`(공식 기록이 합의된 맥락 버전)이다. 재공식화 판정의 근거다. `ExecutionRegistered.official_event_id`(5.3)·`ReconsiderationOpened.official_event_id`(5.8)와 같은 출처 연결이다.
    - `standing`: 중계 기록 시점의 그 공식 버전 상태다. application `OfficialAgreementState`에서 그대로 사상한다.
    - `relayed_on_micros`: 중계한 날의 UTC 자정이다.
    - `relayer`: 명령 주체다. 다른 구성원을 중계자로 고르지 않는다.
  - 본문 ref(문구·조건·불확실성)는 이벤트에 복사하지 않는다. 공식 기록은 지워지지 않고 `official_version`이 그 기록을 정한다. 읽기는 `official_event_id`로 그 기록을 찾아 본문을 읽는다.
  - 귀속은 엔트리 1 그대로 `workbench_topic_of(ClientRelay(e)) = Some(e.topic_id())`다. `ClientRelayEvent::topic_id()`에 arm을 더한다. 사안·공식 stream에는 쓰지 않는다.
- domain 규칙(순수, `crates/domain/src/client_relay.rs`[E1]):
  - 상태:
    - `ClientRelayState`[E1]에 `result_relays: Vec<ResultRelayRecord>`[P7](번호 순)를 더한다.
    - `ResultRelayRecord { event_id: Uuid, relayed: ResultReviewRelayed }`[P7]
    - 메서드[P7]: `result_relay(number) -> Option<&ResultRelayRecord>`, `latest_result_relay() -> Option<&ResultRelayRecord>`, `result_relays_of(official_version)`(번호 순)
  - 판단 사실 `CurrentOfficialFacts { official_event_id: Uuid, official_version: u64, wording_version: u64, official_topic_version: u64, officialized_on_micros: i64, standing: RelayedOfficialStanding }`[P7]
    - application이 s1 snapshot 하나에서 만든다. `officialized_on_micros`는 그 `DecisionOfficialized` header `recorded_at`의 UTC 자정(`div_euclid`)이다.
  - `evolve`[E1] arm. 아래는 모두 `OutOfOrder`다:
    - 번호가 연속하지 않음
    - `official_version`·`wording_version`이 0
    - `UnderReconsideration.reconsideration`이 0
    - `official_version`이 앞 결과 중계보다 작음. 공식 버전은 줄지 않고 중계는 commit 시점의 현재 버전만 싣기 때문이다.
    - 엔트리 1의 다른 사안·버전 overflow 규칙은 그대로다.
  - `pub fn decide_record_result_relay(facts: &TopicAccessFacts, state: &ClientRelayState, official: Option<&CurrentOfficialFacts>, command: RecordResultReviewRelay) -> Result<ResultReviewRelayed, ClientRelayError>`[P7]
    - `RecordResultReviewRelay { topic_id, relayer, official_version: u64, standing: RelayedOfficialStanding, channel, relayed_on_micros, recorded_at_micros }`. `official_version`·`standing`은 미리보기에서 본 값이다.
    - 판정 순서:
      1. `NotMember`
      2. `official`이 없으면 `NoOfficialContent`
      3. `command.official_version != official.official_version`이면 `Conflict`(낡은 미리보기: 재공식화)
      4. `command.standing != official.standing`이면 `Conflict`(낡은 미리보기: 재논의 열림·닫힘, 현재 합의 아님)
      5. `relayed_on_micros > recorded_at_micros.saturating_add(SOURCE_TIME_LEEWAY_MICROS)`[E1]이면 `ResultRelayedAfterRecording`
      6. `relayed_on_micros < official.officialized_on_micros`이면 `RelayedBeforeOfficialization`
      7. 번호 = `result_relays.len() + 1`(`checked_add`, 넘치면 `Conflict`). 나머지 필드는 `official`에서 채우고 `topic_version: facts.version`이다.
    - 같은 공식 버전을 여러 번 중계할 수 있다(회의 뒤 메일 등).
  - `pub enum ResultRelayCurrency { Current, ReconsideredSince { reconsideration: u64, since_topic_version: u64 }, Replaced { current_official_version: u64 } }`[P7]
  - `pub fn result_relay_currency(relayed: &ResultReviewRelayed, current: &CurrentOfficialFacts) -> ResultRelayCurrency`[P7]. 판정 순서:
    1. `relayed.official_version != current.official_version`이면 `Replaced { current_official_version }`
    2. `current.standing`이 `UnderReconsideration { reconsideration: r, since_topic_version: s }`이고 `relayed.standing`이 같은 `r`의 `UnderReconsideration`이 아니면 `ReconsideredSince { r, s }`
    3. 그 밖은 `Current`. 재논의가 "변경 불필요"로 닫혀 같은 공식 버전이 다시 현재가 된 경우도 여기에 해당한다.
    - 이 함수는 시계·날짜·실행 상태를 받지 않는다. S-11·S-02 읽기와 엔트리 8·9가 같이 쓴다.
  - `ClientRelayError`[E1]에 더하는 변형과 Display[P7]:
    - `NoOfficialContent`: `There is no official content to relay yet. A result can be relayed to the client only after the decision is officialized.`
    - `ResultRelayedAfterRecording`: `The date the result was relayed cannot be later than today.`
    - `RelayedBeforeOfficialization`: `The date the result was relayed cannot be earlier than the day this official version was officialized.`
- 현재 공식 버전의 정의(5.1과 하나):
  - `services/official.rs`에 `pub(crate) fn current_official(snapshot: &WorkbenchSnapshot) -> Result<Option<CurrentOfficial>, WorkbenchError>`[P7]를 둔다.
    - `fold_reconsiderations(snapshot)`(5.8)로 `OfficialState`·`ReconsiderationState`를 얻는다.
    - 현재 기록은 `official.records.last()`다. 5.1 `official_content_snapshot`의 `records[0]`(최신)과 같다.
    - 그 기록의 header(`event_id`·`recorded_at`)는 같은 snapshot에서 찾는다.
    - 상태는 `official_agreement_state(&facts, &reconsideration)`(5.8)다. 5.1 `OfficialContent.agreement`와 같은 함수다.
  - `CurrentOfficial { record: DecisionOfficialized, event_id: Uuid, officialized_at_micros: i64, agreement: OfficialAgreementState, official_stream_version: u64 }`[P7]. `official_stream_version`은 `OfficialState.version`이다.
  - 명령·S-11 읽기·S-02 공식 읽기는 모두 이 함수를 쓴다. `OfficialContentService::official_content`를 부르지 않는다. 그 함수는 자기 snapshot을 또 읽기 때문이다(성능 교훈). 같은 정의임은 parity 테스트로 고정한다(Tasks).
- 명령(`crates/application/src/services/client_relay.rs`[E1], 자유 함수, 새 `#[allow(clippy::...)]` 금지):
  - 타입[P7]:
    - `RecordResultReviewRelayRequest { topic_id, command_id, official_version: u64, standing: RelayedOfficialStanding, channel: ClientChannel, relayed_on_micros: i64 }`
    - `ResultReviewRelayReceipt { result_relay: u64, official_version: u64, cursor: String }`. 저장 receipt는 `{result_relay, official_version}`다.
  - 함수[P7]: `pub async fn record_result_review_relay(ports: &TopicCommandPorts[E2], principal, request)`. `super::observe::command("client_relay", "RecordResultReviewRelay", ..)`로 감싼다.
  - 순서(엔트리 1 `record_inner`와 같은 prelude):
    1. `topic_command::person(principal, NOT_HUMAN[E1])`. 어떤 읽기·guard보다 먼저다.
    2. 순수 입력 검증. port 호출(guard·snapshot·replay·commit·id·clock)은 0이다. 실패하면 `Invalid(문구)`다.
       - `relayed_on_micros.rem_euclid(86_400_000_000) != 0`이면 `Enter the date the result was relayed as YYYY-MM-DD.`
       - `official_version == 0`이거나 `standing`의 `reconsideration == 0`이면 `Preview the current official version before recording a relay.`
       - 자유 텍스트 입력이 없으므로 제어 문자 검사 대상이 없다.
    3. `topic_command_key`, digest
    4. `member_snapshot`. 비구성원이거나 없는 사안이면 `NotFound`다.
    5. 같은 s1에서 `fold_client_relay`[E1]와 `current_official`[P7]
    6. **여기서** `lookup_idempotent`. 구성원 판정(= 권한, D4) 뒤에만 replay한다. 구성원에서 제거된 사람의 재시도는 `NotFound`다.
    7. `now = clock.now_micros()` 1회. header `recorded_at`과 `recorded_at_micros`에 같이 쓴다.
    8. event id 발급
    9. `decide_record_result_relay`
    10. commit
  - batch(AD-2, `topic_guard: None`):
    - expected는 정확히 [사안 stream `facts.version`, 중계 stream `state.version`, 공식 stream `official_stream_version`]이다. 공식 내용이 없으면 decide가 먼저 거부하므로 commit하지 않는다.
    - 이벤트는 중계 stream에 1개다. header `causation_id`·`correlation_id`는 command key이고 actor는 principal이다.
    - `content_writes`는 0이다.
    - 두 번째 snapshot은 읽지 않는다. 사안·결정·표명·공식·실행·claim stream에는 쓰지 않는다.
  - digest(SHA-256). 같은 key에 다른 digest가 오면 `Conflict`다:
    - `b"client-result-relay-v1"` ‖ topic 16B ‖ u64 BE `official_version` ‖ 상태(u8 0 Current / u8 1 ‖ u64 BE reconsideration ‖ u64 BE since / u8 2 ‖ u64 BE agreed) ‖ u8 채널(엔트리 1 `channel_code`) ‖ i64 BE `relayed_on_micros`
  - 오류 매핑(`relay_error`[E1]에 arm을 더함):
    - 새 변형 3개 → Display 문구 그대로 `Invalid`
    - domain `Conflict` → `WorkbenchError::Conflict`
    - 나머지는 엔트리 1 그대로
  - 엔트리 1(+`[E3]`–`[E6]`)의 다른 명령의 판정 순서·digest·바이트는 바꾸지 않는다.
- 읽기 S-11(`ClientRelayService::read_reflected`[E1]). snapshot 1회 + 접근 재확인 1회 그대로다:
  - 같은 snapshot에서 `current_official`과 `ClientRelayState.result_relays`를 쓴다.
  - 본문은 `[E3]` `CachedContent`로 요청 안에서 ref마다 1회만 get한다. 현재 공식 버전 본문(문구·조건·불확실성)과 중계한 공식 버전마다의 본문이다. `CachedContent`가 없으면 이 엔트리가 `impact.rs`의 것을 `pub(crate)`로 연다(엔트리 3 계획과 같음).
  - 중계마다 `official_event_id`로 `OfficialState.records`의 기록을 찾는다. 찾지 못하거나 `official_version`·`wording_version`·`topic_version`이 다르면 `Unavailable`이다(손상).
  - 이름은 `services::member_name`이다. 현재 handle이 아니면 `a former member`이고, UUID fallback은 없다.
  - `self.clock`은 엔트리 1 그대로 `read_at_micros` 한 곳에서만 1회 읽는다.
  - 실행 stream은 접지 않는다. 실행 상태는 S-11 DTO 어디에도 없다.
  - 보는 사람마다 다른 필드는 없다.
- 읽기 S-02 공식 뷰(`OfficialContentService::read_reflected`):
  - 같은 snapshot에서 `fold_client_relay`[E1](순수)만 더한다. 본문 get·snapshot은 늘지 않는다.
  - `latest_client_relay`는 `latest_result_relay()`와 현재 공식 기록에 대한 `result_relay_currency`다. 결과 중계가 하나도 없으면 `None`이다.
  - `official_content`(application 값)·S-08 `OfficialStatusWire`·`OfficialRecordWire`는 바꾸지 않는다.
- wire. 요청은 `deny_unknown_fields`다. 결과·읽기 DTO에는 UUID를 새로 싣지 않는다(`official_event_id`는 싣지 않음).
  - `crates/wire/src/client_relay.rs`[E1]:
    - 요청 `RecordResultReviewRelayWire { command_id, topic_id, official_version: u64, agreement: Option<OfficialAgreementStateWire>, channel: ClientChannelWire, relayed_on_micros: i64 }`[P7]. `agreement`는 5.8 `ideapot_wire::agreement::OfficialAgreementStateWire`를 재사용한다. `null`은 현재다.
    - 결과 `ResultReviewRelayResultWire { result_relay: u64, official_version: u64, cursor: String }`[P7]
    - 상태 `ResultRelayCurrencyWire { Current, ReconsideredSince { reconsideration: u64, since_topic_version: u64 }, Replaced { current_official_version: u64 } }`[P7] (snake_case, externally tagged: `"current"`, `{"reconsidered_since":{..}}`, `{"replaced":{..}}`)
    - `ClientRelayWire.official: Option<ClientRelayOfficialWire>`[P7] (`#[serde(default, skip_serializing_if = "Option::is_none")]`, 공식 내용이 없으면 생략)
      - `ClientRelayOfficialWire { official_version: u64, wording_version: u64, topic_version: u64, wording: String, conditions: Option<String>, uncertainty: Option<String>, agreement: Option<OfficialAgreementStateWire>, officialized_at_micros: i64 }`. Option은 언제나 직렬화한다(`null`, 모듈 규칙).
    - `ClientRelayWire.result_relays: Vec<ResultRelayWire>`[P7] (`#[serde(default, skip_serializing_if = "Vec::is_empty")]`, 최신순 = 번호 내림차순)
      - `ResultRelayWire { result_relay: u64, official_version: u64, wording_version: u64, official_topic_version: u64, agreement: Option<OfficialAgreementStateWire>, currency: ResultRelayCurrencyWire, wording: String, conditions: Option<String>, uncertainty: Option<String>, channel: ClientChannelWire, relayed_on_micros: i64, relayer: String, topic_version: u64, recorded_at_micros: i64 }`
    - 공식 내용도 결과 중계도 없으면 S-11 읽기 키 집합은 엔트리 1(+3–6)과 같다.
  - `crates/wire/src/agreement.rs`:
    - `OfficialContentWire.latest_client_relay: Option<OfficialClientRelayWire>`[P7] (`#[serde(default, skip_serializing_if = "Option::is_none")]`). 결과 중계가 없으면 5.1·5.8 바이트 그대로다.
    - `OfficialClientRelayWire { result_relay: u64, official_version: u64, relayed_on_micros: i64, agreement: Option<OfficialAgreementStateWire>, currency: ResultRelayCurrencyWire }`[P7]. Option은 언제나 직렬화한다.
  - 새 `ChangeKind`·`NotificationDecision`은 없다.
- 서버 함수(`crates/web/src/client_relay.rs`[E1]):
  - `#[server] record_result_review_relay(request: RecordResultReviewRelayWire) -> Result<ResultReviewRelayResultWire, ServerFnError>`[P7]. 엔트리 1 명령 함수와 같은 형태다.
  - principal이 없으면 `not found`다. ports는 `crate::command::topic_command_ports()`[E2]다. `WorkbenchError` Display는 그대로 `ServerFnError::new`에 넣는다. `impl Command for RecordResultReviewRelayWire`를 둔다.
  - `agreement` wire → domain `RelayedOfficialStanding` 사상은 서버 함수에서 한다(`None` → `Current`).
- 알림(AD-15). 코드 변경은 없다. 바깥 arm `ClientRelay(_)`가 새 arm을 덮는다. 현재 구성원에게는 `NotificationDecision::ClientRelay`, 그 밖에는 `None`이고, SSE는 `ChangeKind::ClientRelay`다. 표 테스트에 새 이벤트 행만 더한다. attention 항목·S-01 묶음은 만들지 않는다(엔트리 9).
- UI(정확한 문구는 Design Notes "S-11 DOM·문구"와 "S-02 공식 뷰 줄"):
  - S-11: `[E4]` `section#client-opinions` 뒤(없으면 `section#client-questions` 뒤)에 `section#client-result-review`를 둔다. 순서는 상태 줄 → 미리보기 opener → 미리보기 region → 복구 → 결과 줄 → 중계 목록이다. 같은 S-11 읽기에서 그리므로 새 로딩 상태는 없다.
  - 미리보기는 5.1 S-08 미리보기 규약을 따른다. 열 때 `(official_version, agreement)`를 잡아 두고, 그 뒤 적용된 읽기가 다르면 무효 표시로 바꾸고 폼을 숨긴다. 요청은 잡아 둔 값으로 만든다.
  - S-02 공식 뷰(`crates/web/src/official.rs`): 현재 공식 버전이 있으면 `p#official-client-review`를 `a[href="#decision"]`(`Open decision and consensus (S-08)`) 바로 뒤, 미해결 점 절 앞에 둔다. 표준 줄·`#official-impact-link`의 기존 인접 단정은 그대로다.
  - 목록은 `ol/ul/li`만 쓴다. `article`은 쓰지 않는다. `role="status"`·`role="alert"`는 사용자 동작의 결과와 실패에만 붙인다.
- 명령 소유권(Added lessons):
  - 결과 중계 controller와 미리보기 상태 signal은 S-11에서 언제나 mount된 `ClientRelayRecords`[E1]가 소유한다(질문·`[E4]` 의견 controller와 같은 자리). 미리보기 region·폼은 volatile이지만 controller와 보존 요청은 남는다.
  - 결과가 unknown이면 opener·미리보기·폼을 렌더하지 않고, 절 안의 폼 밖 Recovery만 보인다. Recovery는 보존된 **정확한** 요청을 다시 보낸다. 그 사이 공식 버전이 바뀌어도 보존 요청은 그대로다. 서버는 decide 전에 replay하므로 이미 commit된 요청은 같은 receipt를 받는다.
  - live 갱신·Reload는 unknown 요청을 지우지 않는다. 확정된 Conflict만 Reload 뒤 command id를 새로 만든다.
  - `crate::command`의 `Retry`·`use_retry`·`Command`·`failure`·`RecoveryWording`과 엔트리 1 모듈의 `Controller`·`Recovery`·`OutcomeLine`·`said_on`·`channel_text`·`Choice`를 재사용한다.
- live·성능:
  - S-11 live 종류는 `[E3]` `[Topic, ClientRelay, Claim, Agreement]` 그대로다. `Agreement`가 공식화·재논의를 덮는다. 엔트리 3 구현에 `Agreement`가 없으면 이 엔트리가 더한다. 300 ms debounce는 그대로다.
  - S-02 공식 뷰(`OfficialContent`, "Official view" 토글을 켰을 때만 mount) live 종류에 `ChangeKind::ClientRelay`를 더한다. **`ClientRelay`가 깨운 읽기만** 300 ms 기다린다(`[E4]` `TopicWorkbench` 패턴). `Topic`·`Agreement` 읽기의 동작·지연은 그대로다. 공식 읽기의 snapshot·본문 get 수는 그대로다.
  - S-02 `TopicWorkbench`·S-07·S-08·attention의 live 종류와 요청 수는 그대로다.
- 세 backend(memory·PG·Turso)는 귀속·번호·멱등·conflict·rollback·decode에서 같은 결과를 내야 하고, 공용 conformance로 고정한다. README의 S-11 절(결과 검토 중계)·S-02 공식 뷰 절·e2e 목록·수를 갱신한다.

**Never:**

- 시스템이 고객에게 결과를 보내는 기능, 고객 연락처·계정·고객용 화면·외부 공유 대상(S-04)·내보내기를 만들지 않는다. 중계자를 다른 구성원으로 고르는 입력을 만들지 않는다.
- 미리보기·중계 기록·S-11/S-02 DTO·DOM에 다음을 싣지 않는다: 결정 표명의 입장·이유, 정렬 답·확인 이유, 동의자·공식화한 사람 handle, 전제 주장, 비공개 자료, AI 산출물, 실행 기록·정지 상태(5.9)·판단 요청, S-08에서 논의 중인 새 wording. 자유 요약 입력(D7-C)을 만들지 않는다.
- 공식 내용이 없는 사안의 중계를 기록하지 않는다. 현재 공식 버전이 아닌 버전, 미리보기와 다른 공식 상태의 중계를 기록하지 않는다. 낡은 요청을 현재 값으로 고쳐 기록하지 않는다.
- 중계를 고객 응답·고객 수용·합의·표명으로 세거나 보이지 않는다. `Accepted`·`Client confirmed`·`Reviewed by the client` 같은 문구를 쓰지 않는다. 중계로 사안 버전·정렬·결정·공식·재논의·실행 상태를 바꾸지 않는다. 원인(`ChangeCauseKind`·`ChangeTarget`)·`TopicContextAdvanced`·`reconsideration::react`를 쓰지 않는다.
- 중계에 기한·답 독촉·경과 시간 상태·timer·배경 작업을 만들지 않는다. attention 항목·S-01 묶음·알림 설정 항목·새 알림 종류·새 `ChangeKind`를 만들지 않는다. 중계 기록을 `ContextAssembler`·`EvidenceUsed`·S-04에 넣지 않는다. AI 주체는 명령을 할 수 없다.
- 다음 곳에는 구성원·계정·이벤트·content UUID를 싣지 않는다: 결과·읽기 DTO, DOM, 접근성 이름, SSE, 오류 문구. 보는 사람마다 다른 필드와 존재·개수·타이밍 oracle을 만들지 않는다.
- 사안 전체 guard(`TopicSnapshotGuard`), migration, projection 열, port 메서드, CLI 명령, 새 `#[allow(clippy::...)]`, `serde_json::Value`를 만들지 않는다. `OfficialContentService::official_content`를 명령·S-11 읽기 안에서 부르지 않는다(두 번째 snapshot).
- 기존 golden hex(엔트리 1·3–6 포함), 기존 이벤트 바이트·digest, 5.1·5.8 공식 읽기 바이트(결과 중계가 없는 사안), 기존 e2e 단정·문구·DOM id를 바꾸지 않는다. 새 golden은 2개만 더한다.
- 이 엔트리 밖: 고객 검토 응답·수용(8), 중계 기록의 정정·철회, 결과 중계에 대한 무응답 기록(`[E6]` `ClientNoResponseRecorded`는 질문 전용), S-02 중계 요약과 attention(9).

## I/O & Edge-Case Matrix

| Scenario | Input / State | Expected Output / Behavior | Error Handling |
|----------|--------------|---------------------------|----------------|
| 첫 중계 | 공식 v1(현재, 사안 a), 비관련 구성원 C가 미리보기(v1, `agreement: null`) 뒤 Email·어제 | 중계 `[ResultReviewRelayed{result_relay 1, official_version 1, wording_version 1, official_topic_version a, standing Current, relayer C, topic_version a}]`. expected = [사안 a, 중계, 공식 `OfficialState.version`], 본문 쓰기 0, receipt `{result_relay:1, official_version:1}`. 사안 버전·정렬·공식·재논의·실행 무변화. 구성원 전원 `client_relay`. S-11 li `current`, S-02 `relayed` | 없음 |
| 재논의 중 중계 | 재논의 1 열림(since a+1), 미리보기 `agreement: under_reconsideration{1, a+1}` | standing `UnderReconsideration{1, a+1}`, 미리보기·li에 재논의 표지, currency `Current` | 없음 |
| 중계 뒤 재논의 | 중계 1(Current) 뒤 재논의 1 열림 | 중계 1 currency `ReconsideredSince{1, a+1}`, S-02 `relayed_before_reconsideration` | 없음 |
| 변경 불필요로 닫힘 | 중계 1 뒤 재논의 1이 전원 확인으로 닫힘 | 중계 1 currency `Current`(같은 공식 버전이 현재) | 없음 |
| 재공식화 | 중계 1·2 뒤 공식 v2 | 중계 1·2 currency `Replaced{2}`, li `Relayed official version v1; current is v2.`, S-02 `not_relayed` + 마지막 중계 v1 | 없음 |
| 현재 합의 아님 | 원인 없는 맥락 변경으로 `NotCurrent{a}` | 미리보기 `not_current` 표지, 기록 standing `NotCurrent{a}` | 없음 |
| 공식 내용 없음 | 결정 없음 / 결정만 있음 | S-11 `#client-result-review-none`, opener 없음. 요청은 쓰기 0 | Invalid(`There is no official content to relay yet. …`) |
| 낡은 미리보기(버전) | 요청 v1, 현재 v2 | 쓰기 0 | Conflict |
| 낡은 미리보기(상태) | 요청 `null`, 현재 재논의 열림 / 요청 재논의 1, 현재 닫힘 | 쓰기 0 | Conflict |
| 경합 | s1 뒤 공식화·재논의 열림·변경 불필요 확인·사안 stream 쓰기·구성원 제거·다른 중계 쓰기 | 하나만 commit, 재시도는 새 s1로 판정 | Conflict |
| 무관한 쓰기 | s1 뒤 주장 기록·결정 표명(새 statement stream)·실행 진행 기록 | 둘 다 commit | 없음 |
| 날짜 | 비자정 / 오늘+1일+1µs 이상(자정 정렬 +2일) / 공식화 날짜 전 | 비자정은 port 호출 0, 나머지 쓰기 0 | Invalid(`Enter the date the result was relayed as YYYY-MM-DD.` / `…cannot be later than today.` / `…cannot be earlier than the day this official version was officialized.`) |
| 미리보기 없는 요청 | `official_version 0` / 재논의 번호 0 | port 호출 0 | Invalid(`Preview the current official version before recording a relay.`) |
| 비구성원 | 비구성원·없는 사안·파싱할 수 없는 id(명령·읽기) | 같은 응답, 쓰기 0 | NotFound(`not found`) |
| AI 주체 | non-Human | 읽기·쓰기 0 | Invalid(`Only a person can record client questions and answers.`) |
| 재시도 | 같은 command·같은 입력 | 첫 receipt, 이벤트 수 그대로(그 사이 재공식화돼도) | 없음 |
| 다른 입력 | 같은 command id·다른 입력(날짜·상태) | commit 없음 | Conflict |
| replay 권한 | 성공 뒤 구성원에서 제거된 사람의 같은 command | replay 없음 | NotFound |
| 응답 유실 | commit 성공, 응답 유실 | 보존 요청 복구 → 같은 receipt, 중계 1개. 미리보기가 닫혀도 Recovery는 남음 | 없음(웹 `Outcome unknown…`) |
| 실행 정지 | 재논의로 비가역 실행이 halted | 미리보기·기록·S-11/S-02 DTO·DOM에 실행 사실 0 | 없음 |
| 다른 사안 | 사안 A 중계 | 사안 B 읽기·공식 뷰·알림 무변화 | 없음 |
| 옛 데이터 | 엔트리 1–6 ledger·golden | 그대로 decode. 공식 내용이 없는 사안의 S-11 키 집합 그대로. 결과 중계가 없는 사안의 공식 읽기 바이트 그대로 | 없음 |

</intent-contract>

## Code Map

- `crates/domain/src/client_relay.rs`[E1]
  - `ResultReviewRelayed` + canonical, `RelayedOfficialStanding` + canonical, `ClientRelayEvent` arm·`topic_id()`·canonical arm
  - `ClientRelayState.result_relays`, `ResultRelayRecord`, 조회 메서드
  - `evolve` arm, `CurrentOfficialFacts`, `RecordResultReviewRelay`, `decide_record_result_relay`
  - `ResultRelayCurrency`·`result_relay_currency`, 오류 3종 + Display
- `crates/domain/src/access.rs` -- 코드 무변경. 알림 표 테스트(`notification_topic`·`notification_decision`)에 새 이벤트 행을 더한다.
- `crates/domain/tests/client_relay_result_review.rs`(새)
- golden 새 2개:
  - `crates/domain/tests/golden/client_relay_result_review_relayed.canonical.hex`
  - `crates/domain/tests/golden/client_relay_result_review_relayed_under_reconsideration.canonical.hex`
- `crates/application/src/services/official.rs`
  - `current_official`·`CurrentOfficial`
  - `read_reflected`의 `latest_client_relay`(같은 snapshot `fold_client_relay`)
- `crates/application/src/services/client_relay.rs`[E1]
  - 명령·요청·receipt·digest·저장 receipt
  - `relay_error` arm, standing 사상(`OfficialAgreementState` → `RelayedOfficialStanding`)
  - S-11 읽기 `official`·`result_relays`(`CachedContent`)
- `crates/application/src/services/impact.rs` -- `CachedContent` `pub(crate)`(+ `new`). `[E3]`가 이미 했으면 무변경이다.
- `crates/application/src/lib.rs` -- 새 domain·application 이름 re-export
- `crates/application/src/testkit/conformance/persistence.rs`
  - `mod client_relay_result_review;`
  - 호출은 `[E6]` `client_relay_record` 뒤(없으면 마지막 client relay 시나리오 뒤)
- `crates/application/src/testkit/conformance/persistence/client_relay_result_review.rs`(새)
- `crates/adapters/tests/event_wire.rs` -- 엔트리 1 client relay 표(variant `match`가 컴파일러로 강제됨)에 arm·새 golden 2개. round-trip·payload 키 = canonical 키·`reconstruct_event`.
- `crates/adapters/src/legacy_identity.rs` -- 테스트 `client_result_relays_do_not_acquire_legacy_rewrites`(새). 동작 코드는 무변경이다(바깥 `ClientRelay(_)` arm).
- `crates/wire/src/client_relay.rs`[E1], `crates/wire/src/agreement.rs`, `crates/wire/tests/envelope_round_trip.rs`(새 enum 값·DTO 키 집합. 기존 `OfficialContentWire` literal 2개에 `latest_client_relay: None`)
- `crates/web/src/client_relay.rs`[E1]
  - 서버 함수, `impl Command`, `ResultReviewSection`·`ResultPreview`·`ResultRelayItem`[P7]
  - `ClientRelayRecords`의 controller·미리보기 signal
  - 공용 `client_review_line`[P7](S-11·S-02 공용), 클라이언트 검증, 렌더·hook 테스트
- `crates/web/src/official.rs`
  - `p#official-client-review`, live 종류 `ClientRelay`와 그 debounce
  - 테스트 literal(`content()`)의 `latest_client_relay: None`, 새 렌더 테스트
- 테스트:
  - `crates/application/tests/client_relay_result_review.rs`(새)
  - `crates/application/tests/notifications.rs`(새 이벤트 행)
  - `crates/server/tests/client_relay_result_review_access.rs`(새)
- `e2e/client-relay-result-review.spec.ts`(새), `e2e/support.ts`(helper·타입), `e2e/playwright.config.ts`(testMatch), `README.md`

## Tasks & Acceptance

**Execution:**

- [ ] domain -- 이벤트·상태·판정·오류·currency. 결정 표 테스트(`client_relay_result_review.rs`):
  - golden 새 2개. 기존 hex는 재생성하지 않고 `regen_or_assert`는 새 파일에만 쓴다.
    - 현재: result_relay 1·topic id(1)·topic_version 9·official_event_id id(5)·official_version 1·wording_version 1·official_topic_version 7·`Current`·Email·`relayed_on_micros` 1_762_128_000_000_000·relayer id(4)
    - 재논의 중: result_relay 2·topic id(1)·topic_version 10·official_event_id id(5)·official_version 1·wording_version 1·official_topic_version 7·`UnderReconsideration{reconsideration 1, since_topic_version 8}`·Call·`relayed_on_micros` 1_762_214_400_000_000·relayer id(3)
  - nested canonical 모양(`"ClientRelay"` 키 아래), canonical 키 집합, standing 세 모양의 키 집합, serde 모양(`{"ResultReviewRelayed":{..,"standing":"Current"}}`, `{"UnderReconsideration":{..}}`)
  - `decide_record_result_relay` 7단계 순서. 각 단계는 앞 단계를 통과한 입력으로 확인한다.
  - 경계:
    - 날짜 +1일 허용·+1일+1µs 거부
    - 공식화 날짜 당일 허용·하루 전 거부
    - 같은 공식 버전 두 번째 중계 허용
    - 번호(질문·진술·`[E6]` 전달·무응답·결과 중계)가 서로 따로 증가함
  - `evolve` `OutOfOrder`: 번호 2종(건너뜀·중복), 버전 0 2종, 재논의 번호 0, 공식 버전 감소
  - `result_relay_currency` 표:
    - 같은 버전·둘 다 Current → `Current`
    - 같은 버전·중계 Current·현재 재논의 1 → `ReconsideredSince{1, s}`
    - 같은 버전·중계 재논의 1·현재 재논의 1 → `Current`
    - 같은 버전·중계 재논의 1·현재 재논의 2 → `ReconsideredSince{2, ..}`
    - 같은 버전·중계 재논의 1·현재 Current(변경 불필요로 닫힘) → `Current`
    - 같은 버전·현재 `NotCurrent` → `Current`
    - 다른 버전 → `Replaced{M}`(현재 상태와 무관)
  - `topic_id()` arm
  - 알림 표(`access.rs`): 새 이벤트가 구성원(관련·비관련)에게 `ClientRelay`, 비구성원·다른 사안에 `None`
- [ ] application·persistence -- `current_official`, 명령, S-11·S-02 읽기 확장, re-export. conformance `client_relay_result_review`:
  - 고정 TOPIC `Uuid::from_u128(0x6A700)`, `owner`·`second_principal`(PG 계정 FK)
  - raw seed batch는 `officialization_fixture`와 같은 모양이다(TopicOpened, 구성원·관련 2명, DecisionProposed, 두 Agree 표명). 공식화는 실제 `officialize_decision`으로 v1을 만든다.
  - 공식화 전 second의 중계 → `Invalid`(NoOfficialContent), 쓰기 0
  - 공식 v1 뒤 second가 중계(고정 ids·clock):
    - 중계 stream `load_events`의 마지막 = `ResultReviewRelayed`(필드 전부, `official_event_id` = 공식 기록 header id)
    - `causation_id` = command key, `workbench_topic_of` Some
    - 본문 쓰기 0
    - 공식·사안 stream 버전 그대로
  - 같은 command replay → 같은 receipt·이벤트 수 불변. 같은 command·다른 날짜 → `Conflict`
  - 비구성원 `NotFound`. 공식 v2 요청 `Conflict`
  - raw `ReconsiderationOpened`(5.8 `decision_reconsideration` 시나리오와 같은 모양, 공식 stream) 뒤:
    - `agreement: Current` 요청 → `Conflict`
    - 재논의 상태 요청 → 기록(standing `UnderReconsideration`)
  - snapshot을 고정한 뒤 공식 stream 쓰기(raw 재논의 사건) → 중계 commit `Conflict`. snapshot을 고정한 뒤 raw `TopicMemberRemoved{second}` → `Conflict`
  - commit fault 단계 전부에서 rollback(선언 stream 버전·receipt 없음)하고, 같은 batch 재시도가 같은 receipt를 낸다.
  - `ClientRelayService::read_reflected`가 owner·second에게 `read_at_micros` 외 같다. `OfficialContentService::read_reflected`의 `latest_client_relay`가 마지막 중계와 같다.
- [ ] tests(application `crates/application/tests/client_relay_result_review.rs`, memory, `crates/application/tests/client_relay.rs`[E1]의 기록 reader·commit 패턴):
  - I/O 표 전 행
  - batch 고정: expected 정확히 [사안, 중계, 공식 `OfficialState.version`], guard 없음, 이벤트 1개, stream·causation, 본문 쓰기 0
  - 사람 판정·순수 검증(비자정·극값 날짜, 버전 0, 재논의 번호 0)의 port 호출 0. guard·snapshot·replay·commit·id·clock 호출 기록이 모두 0이다. 저장 receipt가 있는 같은 command id에도 port 조회 전에 거부한다.
  - 비구성원 응답 == 없는 사안 응답. replay 권한: 제거 뒤 `NotFound`
  - 동시성(`hold_next_commit_at`):
    - 중계 vs 공식화 → 하나만 commit
    - 중계 vs 재논의 열림 → 하나만 commit
    - 중계 vs 주장 기록 → 둘 다 commit(무관한 쓰기)
  - **5.1 parity:** 같은 ledger 세 가지(현재, 재논의 중, v2 재공식화 뒤 `NotCurrent`)에서 S-11 `official`의 `official_version`·`wording_version`·`topic_version`·`wording`·`conditions`·`uncertainty`·`agreement`·`officialized_at_micros`가 `OfficialContentService::official_content`의 `records[0]`·`agreement`와 같다.
  - **실행 정지 비중계:** 공식 v1 + 비가역 실행 + 재논의로 halted(5.9 raw 이벤트)인 사안에서:
    - S-11·S-02 JSON에 `execution`·`halted`·`Halted`·실행 이름이 없다.
    - 중계 batch의 expected에 실행 stream이 없다.
  - 읽기:
    - `result_relays` 최신순, handle·`a former member`
    - `contains_uuid` 거짓, 구성원 간 동일
    - `workbench_snapshot` 1회 + 접근 재확인 1회(S-11·S-02 각각, 세는 reader)
    - 본문 get은 ref마다 1회(같은 공식 버전 중계 2개 + 현재 미리보기 = 3 ref get)
    - 공식·중계가 없으면 `official`·`result_relays` 키가 직렬화되지 않음. 중계가 없으면 공식 읽기 JSON이 기록 전 바이트와 같음
    - 위조: `official_event_id`가 다른 기록을 가리키는 raw 중계 → S-11 `Unavailable`
  - `notifications.rs`: 구성원 `ClientRelay`, 비구성원·다른 사안 `None`, 제거된 사람은 replay에서 제외
- [ ] adapters·server:
  - `event_wire.rs` arm round-trip, payload 키 = canonical 키, golden 바이트, `verify_reconstructed_event_payload`
  - `legacy_identity` 새 테스트
  - `client_relay_result_review_access.rs`. 계정은 소유자·관련 A, 관련 B, 비관련 C, 비구성원 E다.
    - 미인증이면 `not found`다.
    - E의 중계는 무작위 사안 UUID에 대한 응답과 같다.
    - C의 중계가 성공한다(D4). 결과 키는 정확히 `cursor, official_version, result_relay`다.
    - A·B·C의 S-11 읽기 JSON이 `read_at_micros` 외 같고, 응답에 UUID가 없다(`[E3]` 허용 집합 밖 0).
    - A·B·C의 공식 읽기 `latest_client_relay` 키가 정확히 `agreement, currency, official_version, relayed_on_micros, result_relay`다.
- [ ] wire·web:
  - DTO·enum, envelope round-trip(`"current"`·`"reconsidered_since"`·`"replaced"`), DTO 키 집합. 엔트리 1 S-11 키 집합이 공식·중계 없이 그대로이고, 공식 읽기 키 집합이 중계 없이 그대로임을 함께 단정한다.
  - 서버 함수·절·미리보기·목록·controller, S-02 줄·live 종류
  - 렌더 테스트(`dioxus_ssr`):
    - 공식 없음 문구, opener 없음
    - 상태 줄 5가지(`data-client-review` 3값)
    - 미리보기 standing 3가지(`data-official-standing`)와 고정 문장·제외 문장
    - 미리보기에 handle·동의자·전제·실행 문구가 없음(공식 뷰 데이터 전체를 준 렌더)
    - 무효 미리보기에 폼·버튼이 없음
    - li currency 3가지(`data-relay-currency`)·standing 3가지·`No client response recorded`
    - `article` 없음, status/alert 기본 부재
    - S-02: `#official-client-review`가 `Open decision and consensus (S-08)</a>` 바로 뒤에 있음. 기존 `official.rs` 테스트 단정은 그대로 통과
  - hook 테스트(엔트리 1 `an_unknown_answer_survives_…` 패턴):
    - unknown 중계 → live 반영 → Reload 뒤 opener·미리보기 0개, Recovery만 보이고 보존 요청이 같다.
    - unknown 중계 중 live 읽기가 공식 v2를 보여도 보존 요청의 `official_version`이 1 그대로다.
    - 열린 미리보기 뒤 `agreement`가 바뀐 읽기 → 무효 표시, 폼 0개
    - 확정 Conflict만 Reload 뒤 새 command id
  - 클라이언트 검증: `Choose the channel.`, 날짜 형식, 공식화 날짜 전(서버와 같은 문구). 요청은 0이다.
  - 엔트리 1(+3–6) 렌더·hook 테스트는 단정을 바꾸지 않고 통과해야 한다.
- [ ] e2e·README -- Verification의 spec 3개 시나리오, `support.ts` helper, config 등록, README S-11 절(결과 검토 중계·고정 문장·재공식화 표시)·S-02 공식 뷰 절·목록·수

**Acceptance Criteria:**

- Given 공식 v1(현재)과 세 구성원(소유자·관련, 관련, 비관련), when 비관련 구성원이 S-11에서 미리보기를 열면, then 미리보기가 공식 v1의 문구·조건·불확실성·버전·`This is the current official content.`·`Internal agreement and client acceptance are separate.`만 보이고, 표명 이유·handle·실행 상태는 보이지 않는다.
- Given 그 미리보기, when 채널·날짜로 중계를 기록하면, then 세 사람 화면에 새로고침 없이 다음이 보인다:
  - S-11 중계 1(`current`, `No client response recorded`)
  - S-02 공식 뷰 `Official version 1 (current)`과 다른 줄 `Client review: official version 1 relayed to the client on {date} (relay 1) — no client response recorded. …`
  - 사안 버전·S-08 공식 상태 줄은 그대로다.
- Given 중계 1, when 고객 답이 결정을 바꿈으로 기록되어 재논의 1이 열리면, then 다음이 보인다:
  - 중계 1이 `reconsidered_since`로 보이고, 열린 미리보기가 무효가 된다.
  - 미리보기 시점의 요청은 `Conflict`로 거부된다.
  - 다시 연 미리보기가 재논의 표지를 보이고, 그대로 기록한 중계 2는 재논의 중 중계로 보인다.
- Given 중계 1·2, when 팀이 재합의해 공식 v2를 공식화하면, then 다음이 보인다:
  - 두 중계가 `Relayed official version v1; current is v2.`로 보인다.
  - S-02 줄이 `official version 2 has not been relayed to the client; the last relay was of official version 1 …`다.
  - v1 요청 재전송은 `Conflict`다.
- Given 공식 내용이 없는 사안, when S-11을 열거나 중계 요청을 보내면, then opener가 없고 요청은 쓰기 0으로 거부된다.
- Given 중계의 응답 유실, when Reload 뒤 복구 동작을 누르면, then 원래 요청 본문 그대로 재전송되어 같은 receipt를 받고 중계는 1개다.
- Given memory·PG·Turso, when conformance를 돌리면, then `client_relay_result_review`가 같은 transcript다.
- Given 기존 golden·ledger 바이트(엔트리 1·3–6 포함), when 테스트를 돌리면, then 그대로이고 새 golden 2개만 더해진다. 기존 e2e는 바꾸지 않고 통과한다.
- Given PG·Turso compose, when 등록된 e2e 전체를 돌리면, then 엔트리 6 반영 뒤 수에 spec +1(`existing` +1)·stack당 test +3을 더한 수가 모두 통과한다(Verification의 수 규칙).

## Implementation Notes

- 도메인: `ClientRelayEvent::ResultReviewRelayed`만 추가해 기존 relay stream에 결과 중계를 저장한다. 결과 번호는 사안 전체에서 별도로 증가하며 공식 출처 event id·버전 셋·기록 시 standing·채널·UTC 날짜·중계자를 보존한다. 순수 판정과 `result_relay_currency`는 시계·실행 상태에 의존하지 않는다.
- 명령·읽기: 기존 `TopicCommandPorts`와 `CachedContent`를 재사용한다. 사람 → 순수 검증 → 현재 구성원 확인 → replay → decide 순서이며 expected stream은 사안·중계·공식(`OfficialState.version`) 세 개이고 topic guard·본문 쓰기는 없다. `current_official(snapshot)`를 명령·S-11·S-02가 공유하고 S-11은 중계 출처의 버전 일치를 검사한다.
- UI·프라이버시: 미리보기는 공식 문구·조건·불확실성·버전·standing만 보이고 고정 경계 문장을 갖는다. live 값이 바뀌면 닫기 전까지 무효 상태를 유지한다. 항상 mount된 `ClientRelayRecords`가 controller·미리보기를 소유하고 unknown 요청은 live/Reload/공식 버전 변경 뒤에도 같은 본문으로 복구한다. 공식 뷰에 별도의 고객 검토 줄을 추가하고 `ClientRelay`가 깨운 공식 읽기만 300 ms debounce한다.
- exhaustive-match 확인: 기존 outer `ClientRelay(_)`가 ledger decode·PG/Turso projection no-op·workbench 귀속·memory 귀속·알림/SSE를 계속 처리한다. AI assembler와 attention은 결과 중계를 읽지 않으며 새 migration·port·`DomainEvent`·알림 종류·`ChangeKind`는 없다.
- 브라우저 등록 수: 실제 `playwright --list` 결과는 46개 파일·119개 테스트이며 README는 기존 45개/44개 baseline/116개에서 46개/45개 baseline/119개로 갱신했다. 새 spec은 승인된 세 시나리오이고 재논의는 엔트리 3의 결정 변경 표시 고객 답으로 연다.
- Rust 검증: workspace all-targets check, fmt/check, workspace clippy `-D warnings`, wasm web clippy `-D warnings`가 통과했다. domain·wire·application 전체 패키지 테스트, adapters event wire 20개·legacy identity 17개, web 317개+presence 5개, 서버 접근 5개 target·SSE 31개가 통과했다. 새 결과 중계 domain 16개·application 25개, 두 새 golden, 접근/렌더/unknown 복구 검증이 실제 실행되었다.
- persistence 검증: application memory conformance, PG conformance(`172.695s`), Turso conformance(`99.776s`)가 통과했으며 공용 `client_relay_result_review` 시나리오가 같은 run에 등록되어 있다. 전체 명령·종료 코드·시간·원본 로그 위치는 `/tmp/ideapot-entry67-result-review-20261105/results.jsonl`에 기록했다. 서버 접근 빌드는 약 16분, 실제 접근 테스트는 각 0.00–0.01초로 빌드 시간과 구분한다.
- 통합 중 발견한 테스트 준비 문제는 실제 규칙에 맞게 고쳤다. 맥락 변경으로 핵심 질문이 추가된 뒤의 정렬 준비는 이전 질문 하나가 아니라 현재 질문 전부를 답하고, 무효 미리보기의 폼 부재 단정은 독립 질문/의견 폼이 있는 전체 화면 대신 미리보기 region에 한정한다. 구현의 권한·합의 규칙을 우회하지 않는다.
- PG compose 검증: 전용 project `ideapot-entry67-result-review`의 이미지 빌드가 `444.290s`, stack 시작이 `7.506s`에 성공했다. 새 spec 3개 시나리오를 포함해 19개 spec을 각각 별도 invocation으로 실행하여 51개 테스트가 모두 통과했다: `client-relay-result-review`, `client-relay`, `client-relay-context`, `client-relay-interpretation`, `client-relay-correction`, `client-relay-record`, `officialization`, `reconsideration`, `execution-freeze`, `impact-review`, `wording-refinement`, `premise-links`, `attention-list`, `topic-workbench`, `live-updates`, `consensus`, `ai-stale`, `private-revision`, `invariant-impact`. 새 spec의 실제 브라우저 시간은 `21.3s`, 최종 19개 invocation 총 시간은 `484.06s`다. 완료 뒤 같은 project에 `down -v`가 성공해 전용 컨테이너·볼륨을 정리했다.
- 첫 브라우저 실행에서 새 테스트가 기존 `Call` 채널의 실제 표시 `Phone or video call`을 `Call`로 기대한 오류를 고쳤다. 화면 구현이나 기존 spec의 기대값을 바꾸지 않았고 새 spec 전체를 다시 실행해 재논의·재공식화 경로까지 통과했다. 기존 golden의 tracked diff는 없고 추가 golden은 승인된 두 파일뿐이다.
- 최종 범위: full PG/Turso compose 전체 119개 suite, 라이선스/NOTICE 등 repo-wide gate는 오케스트레이터 소유로 실행하지 않았다. 커밋·stage는 하지 않았고 계획 status와 동결 계약은 그대로 두었다. 저장소 루트 `target/`를 만들지 않았으며 모든 native cargo는 지정된 외부 target/cache 환경에서 한 번에 하나씩 실행했다.
- 독립 리뷰의 multiline SSE 누출 단정을 보강했다. 실제 `AgreementForm`의 `Decision wording`은 `multiline: true`이고 기존 `agreeOnWording`의 `wording` 옵션을 사용해 첫 시나리오에 줄바꿈이 있는 공식 문구를 제안·공식화한다. 미리보기/읽기의 원문 동등 단정은 유지하고, 알림은 JSON 문자열 직렬화가 아닌 `containsJsonString`으로 검사하며 같은 허용된 S-11 읽기에서 완전한 multiline 문구를 찾는 양성 대조를 추가했다. 공유 fixture/제품 코드는 변경하지 않았다.
- 리뷰 수정 검증: 격리된 TypeScript 5.9.3의 strict no-emit type-check가 종료 0(`0.627s`), 요청된 compose 이미지 1회 rebuild가 종료 0(`398.055s`), PG `client-relay-result-review.spec.ts --repeat-each=2`가 6개 모두 통과했다(브라우저 `41.1s`, invocation `48.350s`). 같은 전용 project `ideapot-entry67-result-review-fix`에 `down -v`도 종료 0(`10.865s`)이다. 공유 fixture를 수정하지 않아 조건부 추가 대상 `officialization`·`wording-refinement`는 재실행하지 않았다. 명령·종료 코드·시간·원본 로그는 `/tmp/ideapot-entry67-result-review-20261105/reviewfix-results.jsonl`에 남겼다.

## Plan Change Log

- 2026-11-05: 엔트리 2–6은 기준 커밋 `9bc57e31edf96fe3d44452584e40e93ebc570b48`에 모두 구현되어 있다. `TopicCommandPorts`, `crate::command::topic_command_ports()`, `CachedContent`, `fold_client_relay`, 질문 중계·무응답 타입과 helper는 실제 코드 이름을 사용하며, 동결 계약의 당시 `plan-only` 설명은 수정하지 않는다.
- 2026-11-05: 공식화된 사안의 S-11 키를 고정한 기존 Rust 서버 테스트(`crates/server/tests/client_relay_context_access.rs`)를 발견해 요구된 STOP을 보고했다. 오케스트레이터가 중단 조건은 예기치 않게 깨지는 e2e spec에 관한 것임을 명확히 하고, 해당 Rust 테스트 및 같은 조건의 키 단정에 의도된 `official` 키(비어 있지 않을 때만 `result_relays`)를 추가하도록 명시 승인했다. 다른 기존 단정은 유지한다.
- 2026-11-05: 승인된 기본값 14와 구현 지시에 따라 중계가 없는 두 고객 검토 줄에도 `— no client response recorded`를 명시한다. Design Notes의 두 생략형 예문보다 승인된 “다섯 변형 모두” 규칙을 우선하며 고정 경계 문장을 유지한다.
- 2026-11-05: wire의 기존 `OfficialContentWire` literal은 계획에 적힌 2개가 아니라 3개이므로 세 곳 모두 `latest_client_relay: None`을 추가한다. 기존 직렬화 바이트는 변경하지 않는다. `decide_record_result_relay`의 버전·standing 불일치는 같은 `Conflict` 결과이므로 하나의 조건으로 검사하고, relay stream의 첫 이벤트가 결과 중계인 경우에도 기존 다른-사안 검사를 유지하도록 `topic()`의 출처 탐색에 결과 중계를 포함한다.
- 2026-11-05: 실행 정지 비중계 테스트의 준비는 raw 이벤트 대신 실제 비가역 실행 등록과 결정 변경을 표시한 고객 의견 명령을 사용해 재논의·정지를 만든다. 동일한 도메인 사실을 실제 명령 경로로 검증한다. 미리보기 무효화 뒤 opener는 5.1처럼 `aria-disabled`와 click guard로 막고 Close 뒤에만 새 미리보기를 열도록 한다.
- 2026-11-05: 독립 리뷰 [low][patch]에 따라 새 e2e의 SSE 비누출 단정을 multiline 문자열에 안전한 기존 `containsJsonString` helper로 바꿨다. 첫 시나리오에만 기존 옵션으로 multiline 공식 문구를 주고 실제 줄바꿈·허용된 읽기의 양성 대조를 단정한다. 접근성 이름의 공백 정규화에 맞춰 결정 변경 표시 helper의 label만 정규화하며 원문/read equality는 그대로 유지한다.

## Review Triage Log

- 2026-11-05 [low][patch] — **수정:** 직렬화된 JSON에 원문 multiline 문자열을 `not.toContain`으로 찾으면 `\\n` escaping 때문에 누출을 놓칠 수 있다는 지적을 수용했다. multiline 공식 문구를 실제 UI로 기록하고 decoded JSON 문자열 탐색 helper와 양성 대조를 사용한다. 기존 프리뷰/읽기 동등 단정과 알림 kind/키 단정은 약화하지 않았다.
- 2026-11-05 [low][patch] — **검증 완료:** strict TypeScript type-check, compose rebuild 1회, PG 새 spec 2회 반복(6/6), `down -v` 모두 종료 0. 기존 동등/가시성/알림 단정은 유지했고 새 multiline fixture·decoded JSON 양성 대조가 실제 실행되었다.

## Design Notes

- **plan checkpoint:** 이 엔트리는 `plan_checkpoint = true`다. 끝의 "Plan Checkpoint" 절 기본값을 사용자에게 확인받은 뒤 구현한다. 승인이 없으면 기본값으로 진행한다.
- **무엇을 "중계 내용"으로 정하나(D7-A):**
  - 내용은 5.1 공식 기록의 `wording`·`conditions`·`uncertainty`와 버전 셋(공식 v·결정 wording v·공식 기록의 사안 v), 그리고 공식 상태 표지다.
  - 공식 상태 표지는 5.8 `OfficialAgreementState` 세 값을 그대로 쓴다. 재논의 중인 결과를 "현재 결과"처럼 전하면 고객을 오도한다. 그래서 미리보기가 표지를 보이고 기록이 그 값을 남긴다. 티켓이 요구한 재논의 표지에 더해, 5.8이 S-02에 이미 보이는 "현재 합의 아님"도 같은 이유로 표지한다(기본값 3).
  - 실행 기록·정지(5.9)는 팀 내부 실행 관리다. 공식 결과의 일부가 아니므로 싣지 않는다. S-11 읽기는 실행 stream을 접지도 않는다.
- **이벤트·stream 선택:**
  - 엔트리 1 stream에 nested arm을 더한다. 그래서 새 `DomainEvent` 변형이 없고, `event_wire`·`ledger_codec`·PG/Turso `topic_store` no-op·`workbench_topic_of`·memory `belongs`·알림·SSE가 바깥 `ClientRelay(_)` arm으로 그대로 덮인다. 번호와 "공식 버전은 줄지 않음" 규칙이 같은 stream expected 하나로 원자적이다.
  - 공식 stream에 쓰지 않는 이유: 공식 stream은 5.1·5.8이 쓰는 "팀 합의의 기록"이다. 고객 쪽 사실을 거기 두면 `OfficialState.version`이 움직여 공식화·재논의 확인과 불필요하게 경합한다. 또 AD-6 분리(팀 합의 ≠ 고객 수용)가 저장 위치에서도 흐려진다.
  - 본문 ref를 복사하지 않는 이유: 공식 기록은 불변이고 `official_event_id`·`official_version`이 그 기록을 정한다. 같은 사실의 두 번째 사본을 두지 않는다. 읽기가 버전 셋 일치를 확인해 손상을 `Unavailable`로 드러낸다.
- **'낡은 중계'의 정의(`result_relay_currency`):**

  | currency | 조건 | S-11 li `data-relay-currency` | 뜻 |
  |---|---|---|---|
  | `Current` | 중계한 공식 버전 = 현재 공식 버전, 중계 뒤 새로 열린 재논의 없음 | `current` | 고객이 들은 것이 지금도 공식 내용이다 |
  | `ReconsideredSince{r, s}` | 같은 공식 버전, 중계 뒤 재논의 r이 열려 있음 | `reconsidered_since` | 고객이 들은 공식 내용이 지금 재논의 중이다 |
  | `Replaced{M}` | 중계한 공식 버전 ≠ 현재 공식 버전 M | `replaced` | 고객은 과거 공식 버전을 들었다(`Relayed official version v{N}; current is v{M}.`) |

  - 판정은 기록과 현재 공식 사실만 쓴다. 시계·경과 시간·응답 유무를 쓰지 않는다.
  - 엔트리 8은 응답을 `result_relay`에 매기고, 같은 currency로 "과거 공식 vN 수용 — 현재 버전은 고객 미검토"를 보인다.
- **"현재와 같아야 함"의 보장(5.1·5.3 규칙):**
  - 요청은 미리보기를 연 시점의 `official_version`·`agreement`를 싣는다. decide는 s1의 현재 값과 비교하고 다르면 `Conflict`다.
  - batch는 공식 stream을 `OfficialState.version`(공식 stream 이벤트 수)으로 선언한다. 그래서 s1 뒤의 공식화·재논의 열림·변경 불필요 확인과 경합하면 하나만 commit된다.
  - "현재 합의 아님"은 사안 버전에 기대므로 사안 stream 선언(엔트리 1 그대로)이 덮는다.
  - 웹은 5.1 S-08 미리보기처럼 열린 미리보기를 무효로 바꾼다. 서버 판정이 최종이고, 웹 무효 표시는 경합 창을 줄이는 장치다.
- **guard 분석(AD-2 부록, "unrelated writes conflict"):**
  - 판단 입력은 셋뿐이고, 셋 다 선언한다:
    - 구성원·사안 버전: 사안 stream
    - 번호·단조성: 중계 stream
    - 공식 기록·재논의 상태·공식화 날짜: 공식 stream
  - 주장·자료·정렬·결정 표명·실행 쓰기와는 충돌하지 않는다. 테스트로 고정한다.
  - 5.1 공식화와 달리 사안 전체 guard를 쓰지 않는다. 공식화는 "새 statement stream"까지 판단에 넣지만, 중계는 표명을 판단하지 않는다.
- **replay 순서:** 사람 판정 → 순수 검증 → guard·snapshot·구성원 → replay → decide.
  - 권한은 "구성원이면 누구나"(D4)라서 구성원 판정이 곧 권한 판정이다.
  - replay는 decide보다 먼저다. 그래서 응답 유실 뒤 공식 버전이 바뀌어도, 이미 commit된 요청의 복구는 같은 receipt를 받는다.
  - 아직 commit되지 않은 요청의 재시도는 새 s1에서 `Conflict`다. 고객이 들은 버전과 다른 버전을 기록하지 않는다.
- **누가 무엇을 보나(존재·개수·타이밍 oracle 점검):**
  - 미리보기 내용은 모든 현재 구성원이 S-02 공식 뷰에서 이미 보는 공식 기록의 부분집합이다(`OfficialContentService` 가시성 확인).
  - 중계 기록은 D2대로 모든 현재 구성원에게 같다. 보는 사람 플래그가 없다.
  - 비구성원·없는 사안은 같은 `not found`이고, 새 문구(공식 없음·날짜)는 구성원 판정 뒤에만 나온다. "공식 없음" 문구는 구성원에게만 나오므로, 공식 내용의 존재가 비구성원에게 새지 않는다.
- **S-11 DOM·문구**(e2e가 그대로 쓴다. `{N}` = 공식 버전, `{M}` = 현재 공식 버전, `{w}` = 결정 wording 버전, `{t}` = 공식 기록의 사안 버전, `{k}` = 결과 중계 번호, `{r}` = 재논의 번호, `{s}` = 재논의가 열린 사안 버전, `{a}` = 현재 합의였던 사안 버전, `{date}` = `utc_date`(`YYYY-MM-DD UTC`), `{utc}` = `utc`, `{channel}` = 엔트리 1 채널 표시):
  - `section#client-result-review[aria-labelledby="client-result-review-heading"]`, `h2#client-result-review-heading` `Client review of the official result`
  - `p#client-result-review-help`(속성 없음) `Relay only the current official content to the client: its wording, conditions, uncertainty and version. Nothing is sent from here. Record only that you relayed it, how and on which day. A relay is not the client's response or acceptance.`
  - 공식 내용이 없으면 `p#client-result-review-none` `There is no official content to relay yet. A result can be relayed to the client only after the decision is officialized.`만 둔다(opener·상태 줄 없음). 그 뒤 중계 목록 규칙은 같다.
  - 공식 내용이 있으면:
    - `p#client-result-review-status[data-client-review=…]`: 아래 "고객 검토 줄"(S-02와 같은 함수·문구)
    - unknown이 없을 때만 `button#client-result-preview-opener` `Preview the result relay`
    - 미리보기 region `section#client-result-preview[aria-label="Result relay preview"][tabindex=-1]`(열면 focus, Escape·`Close preview`로 닫고 opener로 focus 복귀):
      - `h3` `Relay preview: official version {N}`
      - `p#client-result-preview-version` `Official version {N} · Decision wording v{w} · Topic v{t} · officialized {utc}`
      - `p#client-result-preview-standing[data-official-standing=…]`:
        - `current`: `This is the current official content.`
        - `under_reconsideration`: `Under reconsideration: official version {N} is being reconsidered (reconsideration {r}, since Topic v{s}). Tell the client that this result is under reconsideration.`
        - `not_current`: `Official version {N} is no longer the current agreement: the topic changed after Topic v{a}. It stays the official content; tell the client so.`
      - `h4` `Wording` + `p#client-result-preview-wording.whitespace-pre-wrap`
      - `h4` `Conditions` + `p#client-result-preview-conditions.whitespace-pre-wrap`(없으면 `None stated`)
      - `h4` `Uncertainty` + `p#client-result-preview-uncertainty.whitespace-pre-wrap`(없으면 `None stated`)
      - `p#client-result-preview-boundary` `Internal agreement and client acceptance are separate.`
      - `p#client-result-preview-excluded` `Only the official wording, conditions, uncertainty and version are relayed. Positions, reasons, member handles, private content and execution state are not part of the relay.`
      - `form[aria-label="Record that this result was relayed to the client"][aria-describedby="client-result-preview-boundary"]`: `Choice` `Channel`(엔트리 1 값·표시·`Choose explicitly`), input `Relayed on (UTC date)`, 버튼 `Record result relay`(처리 중 `Recording…`), field error scope `client-result-relay`
      - 버튼 `Close preview`
    - 무효 미리보기(같은 region): `p#client-result-preview-invalid` `This preview is no longer valid: the official version or its reconsideration state changed. Close it and preview the current official version again.` + 버튼 `Close`. 폼은 없다.
    - Recovery(unknown일 때, region 밖): 엔트리 1 `Recovery` id `client-result-relay`. 이유 `Record result relay again to confirm sends your earlier request unchanged; it cannot record a second relay.`, 버튼 `#client-result-relay-recovery` `Record result relay again to confirm`(처리 중 `Confirming result relay…`)
    - 결과 줄(`OutcomeLine` id `client-result-relay`): 성공 `p#client-result-relay-result[role=status][tabindex=-1]` `Relay {k} of official version {N} recorded. No client response is recorded yet.`. 성공하면 미리보기를 닫고 결과 줄에 focus한다. 실패 `p#client-result-relay-error[role=alert]`.
  - 중계 목록:
    - 없으면 `p#client-result-relays-none` `No result relays recorded yet.`
    - 있으면 `ol#client-result-relays`(최신순) > `li#client-result-relay-{k}[data-record-kind="result_relayed"][data-relay-currency=…]`:
      - `p#client-result-relay-{k}-kind` `Official result relayed to the client (recorded by the team)`
      - `p#client-result-relay-{k}-version` `Official version {N} · Decision wording v{w} · Topic v{t}`
      - `p#client-result-relay-{k}-standing`:
        - Current: `Relayed as the current official content.`
        - UnderReconsideration: `Relayed as under reconsideration (reconsideration {r}, since Topic v{s}).`
        - NotCurrent: `Relayed as official content that was no longer the current agreement (the topic changed after Topic v{a}).`
      - `p#client-result-relay-{k}-currency`:
        - `current`: `Official version {N} is still the current official content.`
        - `reconsidered_since`: `Official version {N} has been under reconsideration since Topic v{s} (reconsideration {r}); this relay was recorded before it opened.`
        - `replaced`: `Relayed official version v{N}; current is v{M}.`
      - `blockquote#client-result-relay-{k}-wording.whitespace-pre-wrap` `{wording}`, `p#client-result-relay-{k}-conditions` `Conditions: {conditions|None stated}`, `p#client-result-relay-{k}-uncertainty` `Uncertainty: {uncertainty|None stated}`
      - `p#client-result-relay-{k}-source` `Relay {k}: relayed by {relayer} · {channel} · relayed on {date}`
      - `p#client-result-relay-{k}-recorded` `Recorded at Topic v{t'} · {utc}`(`t'` = 기록 snapshot 사안 버전)
      - `p#client-result-relay-{k}-response[data-record-kind="no_client_response"]` `No client response recorded`(엔트리 8이 이 줄을 응답 상태로 바꾼다)
  - 클라이언트 검증 문구: `Choose the channel.`(엔트리 1), `Enter the date the result was relayed as YYYY-MM-DD.`, `The date the result was relayed cannot be earlier than the day this official version was officialized.`(`officialized_at_micros`의 UTC 날짜와 비교). 날짜는 엔트리 1 `said_on`을 쓴다.
  - 실패 규칙: Conflict `Not recorded: the official content, the topic or the client relay changed. Reload the client relay and preview the current official version again.` / 서버 문구 그대로 / `not found` → `Topic unavailable` / 그 밖 `Outcome unknown. Reload the client relay before trying again.`(Recovery가 보임)
  - 명령 재시도: 같은 입력이면 성공 전까지 같은 command id다(`Retry::submit(official_version, ..)`). 성공하면 `oncommitted(cursor)`다.
- **고객 검토 줄(S-11 `#client-result-review-status`, S-02 `#official-client-review`, 같은 `client_review_line`)**. 모두 끝에 ` Internal agreement and client acceptance are separate.`가 붙는다(아래에서는 생략):
  - 중계 0개 → `data-client-review="not_relayed"` `Client review: official version {M} has not been relayed to the client.`
  - 마지막 중계가 이전 공식 버전 K → `not_relayed` `Client review: official version {M} has not been relayed to the client; the last relay was of official version {K} on {date} (relay {k}).`
  - 마지막 중계가 현재 버전이고 `current`:
    - 중계 standing Current → `relayed` `Client review: official version {M} relayed to the client on {date} (relay {k}) — no client response recorded.`
    - 중계 standing 재논의 → `relayed` `Client review: official version {M} relayed to the client on {date} (relay {k}) as under reconsideration {r} — no client response recorded.`
    - 중계 standing NotCurrent → `relayed` 첫 문구와 같다.
  - 마지막 중계가 현재 버전이고 `reconsidered_since` → `relayed_before_reconsideration` `Client review: official version {M} was relayed to the client on {date} (relay {k}), before reconsideration {r} opened — no client response recorded.`
  - 결과 중계는 공식 버전이 줄지 않으므로 "마지막 중계"가 곧 가장 높은 공식 버전의 마지막 중계다.
- **S-02 공식 뷰 줄:** `p#official-client-review[data-client-review=…]`는 현재 공식 버전이 있을 때만 그린다. 위치는 `a[href="#decision"]` 바로 뒤, `section[aria-labelledby="official-open-points-heading"]` 앞이다. 기존 `official.rs` 테스트의 인접 단정(`disputes stay open.</p>{link}`, `It stays the official content.</p>{link}`)과 부재 목록(`Reconsider`, `role="status"` 등)을 깨지 않는다. 줄 문구에는 `Reconsider`(대문자)가 없다. `reconsideration`(소문자)은 재논의 상태일 때만 나오고, 그 테스트들은 중계가 없는 데이터다. 구현자는 `official-client-review`가 S-08 패널 id와 겹치지 않음을 `the_s08_panel_and_the_official_view_share_no_id_on_one_page`로 확인한다.
- **exhaustive-match·새 arm 체크리스트(새 `DomainEvent` 변형 없음, nested arm 1개):**
  - 컴파일러가 강제하는 곳:
    - domain `ClientRelayEvent` canonical·`topic_id()`·`evolve`
    - application S-11 읽기·`relay_error`
    - adapters `event_wire.rs` 테스트 표의 variant match
    - `ClientRelayState`·`ClientRelayWire`·`OfficialContentWire` struct literal(application·web·wire 테스트·server 테스트 helper)
  - 바깥 arm이라 무변경인 곳(리뷰로 확인):
    - `event_wire` 이름·payload, `ledger_codec` decode(serde), PG/Turso `apply_topic_projection` no-op
    - `workbench_topic_of`, memory `belongs`, `notification_topic`·`notification_decision`, SSE 매핑
  - 컴파일러가 강제하지 않는 곳(리뷰):
    - `agreement::evolve_official`·`reconsideration::evolve`·`execution` fold의 `_ => {}`: 중계 이벤트가 공식·재논의·실행 상태를 움직이지 않음을 테스트로 고정한다.
    - `ContextAssembler`의 `_ => continue`
    - attention `items.rs`(중계 사실을 읽지 않음)
    - `[E3]` `client_statement_source`, `[E4]` `cite_statements`, `[E5]` 정정 대상 찾기(진술만)
    - `[E6]` `question_status`(질문 기록만)
    - `crates/application/tests/client_relay.rs`의 본문 ref 집합 match(`_` arm)
  - 새 golden 2개만, event_wire round-trip, legacy identity 새 테스트, 공용 conformance
  - `cargo check --workspace --all-targets --features ideapot-adapters/pg,ideapot-adapters/turso`로 나머지를 찾는다.
- **프라이버시 리뷰 체크리스트:**
  1. 결과·읽기 DTO·DOM·접근성 이름·SSE·오류 문구에 UUID가 없는가. `official_event_id`가 wire로 나가지 않는가. 엔트리 1·3–6 허용 집합을 넘지 않는가.
  2. 미리보기 DOM·`official` DTO에 동의자·공식화한 사람 handle, 표명 입장·이유, 전제, 실행 사실이 없는가.
  3. `relayer`가 handle이나 `a former member`인가.
  4. 비구성원·없는 사안이 같은 `not found`인가. 새 오류 문구가 구성원 판정 뒤에만 나오는가.
  5. 사람 판정이 모든 읽기보다 먼저인가. 순수 검증이 port 호출 0인가. replay가 구성원 판정 뒤인가.
  6. 알림이 내용 없이 현재 구성원에게만 가고 replay 때 다시 판정되는가.
  7. e2e 누출 검사가 자기가 입력한 것을 찾지 않는가.
- **성능(PG advisory lock):**
  - 명령은 `workbench_snapshot` 1회 + 순수 fold + commit이다.
  - S-11 읽기는 snapshot 1회 + 접근 재확인 1회 그대로이고, 본문 get은 현재·중계 공식 버전의 ref마다 1회가 는다.
  - S-02 공식 읽기는 snapshot·본문 get 수가 그대로이고, 순수 fold 하나만 는다.
  - 새 live 반응은 하나다. 공식 뷰가 열려 있을 때만 `ClientRelay` 알림에 300 ms debounce된 공식 읽기 1회가 는다. 공식 뷰는 토글로 켤 때만 mount되는 절이다.
- **e2e 주의(이전 리뷰 교훈):**
  - 미리보기는 `<details>`가 아니라 opener로 여는 region이다. 새 helper `openResultPreview`가 opener 클릭 → region focus → 고정 문장 확인을 한다. 폼은 region 안에서 `getByRole('form', { name, exact: true })`로 찾는다. `Channel`은 그 폼 안에서 `getByRole('combobox', { name: 'Channel', exact: true })`다. `<option>` 문구는 단정하지 않는다.
  - S-02 공식 뷰는 `openOfficialView`로 켠다. 공식 뷰와 S-11은 다른 route이므로 한 page는 한 번에 하나만 본다. 화면을 바꿀 때는 `goto` 뒤 각 화면의 적용된 읽기를 기다린다.
  - 한 화면 commit 뒤에는 다른 화면의 `clientRelayRead`[E1]·공식 읽기가 그 기록을 보일 때까지 기다린 뒤 단정한다.
  - "없음" 단정은 같은 화면의 양성 대조 뒤에 한다. 예: region의 wording이 보인 뒤 handle·이유 부재, 중계 li가 보인 뒤 Recovery 부재.
  - 시각 줄은 `/ · .+ UTC$/`로 맞춘다. `read_at_micros`·`Read at …`는 정규화한다. 날짜는 `day(offset) = new Date(Date.now() + offset * 86_400_000).toISOString().slice(0, 10)`다.
  - `page.on("response")`는 `json().catch(() => null)`을 쓴다. `Promise.withResolvers`와 `page.clock`은 쓰지 않는다.
  - 기존 spec의 `innerText`·`settledTopicText` 캡처를 grep한다. S-02 공식 뷰 줄은 같은 공식 읽기에서 그리므로 새 로딩 문구가 없고, 중계가 없는 spec에서는 값이 바뀌지 않는다. S-11 결과 검토 절도 같은 S-11 읽기에서 그린다. 그래서 `settledTopicText`를 넓힐 필요가 없다. 구현자는 S-11 전체 텍스트를 캡처하는 기존 spec이 있으면 공식 내용이 생기는 시점 전후 캡처가 같은지 확인한다.
- **다른 엔트리와의 계약:**
  - 3: 재논의를 여는 고객 답(`changes`에 Decision)이 이 엔트리 e2e의 재논의 경로다. 재논의 열림은 `[E3]` 반응의 공식 stream 쓰기이므로, 같은 시점 중계와 `Conflict`로 경합한다.
  - 6: `ClientNoResponseRecorded`는 질문 전용이다. 결과 중계에 대한 무응답은 엔트리 8이 정한다.
  - 8: 고객 검토 응답은 `result_relay` 번호에 매긴다. 수용은 그 중계의 `official_version`에만 매이고, `result_relay_currency`로 과거·현재를 판정한다. `p#client-result-relay-{k}-response`와 고객 검토 줄의 `— no client response recorded`를 엔트리 8이 응답 상태로 바꾼다.
  - 9: S-02 요약의 "현재 공식 버전의 고객 검토 상태"는 `client_review_line`과 같은 판정(`latest_result_relay` + currency)을 쓴다.
  - 11: KF-1 9단계의 "재합의·재공식화한 공식 버전을 중계"는 이 화면·문구를 쓴다.
- **남는 위험:**
  - 기록 standing은 기록 시점의 상태다. 구성원이 며칠 전 중계를 늦게 기록하면, 실제로 전한 날의 상태와 다를 수 있다. 공식화 날짜 하한과 미리보기 확인으로 줄일 뿐이다.
  - 재공식화 뒤에는 과거 공식 버전의 중계를 사후 기록할 수 없다(현재 버전만 허용). 보수적인 선택이다(기본값 7).
  - 잘못 기록한 중계를 고칠 명령이 없다. 이력으로 남는다.
  - 같은 사안의 동시 중계·공식화·재논의 쓰기는 재시도할 수 있는 `Conflict`다.

## Verification

**Commands:** (`set -o pipefail`, run-owned 로그, `unset RUST_LOG`, `RUST_BACKTRACE=1`. 컨테이너에서 물려받은 `CARGO_TARGET_DIR=/mnt/build/cargo-magicpot`·`RUSTC_WRAPPER=/mnt/build/bin/sccache`·`SCCACHE_DIR=/mnt/build/sccache-magicpot`를 먼저 확인하고, 저장소 루트에 `target/`가 없는지 본다. cargo는 한 번에 하나만 실행한다.)

- `cargo check --workspace --all-targets --features ideapot-adapters/pg,ideapot-adapters/turso` -- expected: exit 0(match·literal 누락 없음)
- `cargo fmt --all` 뒤 `cargo fmt --check`, `cargo clippy --workspace --all-targets --features ideapot-adapters/pg,ideapot-adapters/turso -- -D warnings` -- expected: exit 0, 새 `#[allow(clippy::...)]` 0건
- 다음 테스트를 돌린다 -- expected: exit 0(기존 golden 무변경, 새 golden 2개 통과):
  - `cargo test -p ideapot-domain`, `-p ideapot-wire`, `-p ideapot-application`
  - `-p ideapot-adapters --test event_wire`, legacy identity(`-p ideapot-adapters --features pg --lib legacy_identity`)
  - `-p ideapot-web --features server`
  - `-p ideapot-server --features test-kit --test client_relay_result_review_access --test client_relay_access --test officialization_access --test reconsideration_access` + SSE 테스트(`--lib sse::tests`)
- PG conformance(`DATABASE_URL=postgres://postgres:postgres@127.0.0.1:55434/postgres cargo test -p ideapot-adapters --features pg --test pg_persistence_conformance -- --ignored`)·Turso conformance(`cargo test -p ideapot-adapters --features turso --test turso_persistence_conformance`) -- expected: exit 0(`client_relay_result_review` 세 backend 같은 transcript)
- `cargo clippy -p ideapot-web --features web --target wasm32-unknown-unknown -- -D warnings` -- expected: exit 0
- targeted PG compose e2e를 각각 별도 invocation으로 돌린다 -- expected: 통과.
  - 대상: `client-relay-result-review`, `client-relay`, `client-relay-context`, `client-relay-interpretation`, 엔트리 5 spec(`client-relay-correction`), `client-relay-record`, `officialization`, `reconsideration`, `execution-freeze`, `consensus`, `live-updates`, `topic-workbench`, `ai-stale`, `private-revision`, `invariant-impact`
  - 무관한 spec 여럿이 timeout으로 실패하면 `cat /proc/loadavg /proc/pressure/io`를 확인하고 부하가 낮을 때 다시 돌린다.
- 전체 PG·Turso compose suite(orchestrator) -- 수 규칙(상태 공식):
  - 엔트리 6 반영 뒤 실제 수를 S6 spec·`existing` E6·stack당 T6 test라 한다. 엔트리 6 계획의 예상값은 45·44·116이다(엔트리 5 계획 44·43·113 + 1·1·3).
  - 이 엔트리는 spec +1(`existing` +1)·test +3을 더한다. 그래서 expected는 (S6+1) spec·`existing` (E6+1)·stack당 (T6+3) test 통과다. 예상값대로면 46 spec·`existing` 45·119 test다.
  - 구현 시점에 엔트리 2–6 가운데 반영되지 않은 것이 있으면 HEAD의 실제 수(`npx playwright test --list`와 README)에서 같은 +1·+1·+3을 적용하고 Plan Change Log에 적는다.
  - README의 "N spec files and M tests"와 "runs the K baseline specifications"를 엔트리 6 반영 뒤 값에서 각각 +1·+3·+1로 바꾼다.
- 새 `e2e/client-relay-result-review.spec.ts`(`existing` project, config `testMatch`에서 `[E6]` `client-relay-record.spec.ts` 뒤. 없으면 마지막 client relay spec 뒤). 공통 사항:
  - 세 `TRACER_*_PASSWORD`와 `IDEAPOT_CLI`가 필요하다. 시나리오마다 자기 사안을 쓰고 `test.setTimeout(240_000)`이다.
  - 계정은 `setupDecisionTopic`의 `tracer_owner`(소유자·관련), `tracer_observer`(관련), `tracer_consultant`(구성원·비관련)다.
  - `support.ts` 새 helper[P7]:
    - 타입 `ResultRelayInput = { channel: ClientAnswerInput["channel"]; date: string }`, `ResultRelayResult = { result_relay: number; official_version: number; cursor: string }`
    - `resultReview(page)` = `section#client-result-review`, `resultRelay(page, k)` = `ol#client-result-relays > li#client-result-relay-{k}`, `resultPreview(page)` = region `Result relay preview`
    - `openResultPreview(page)`: opener 클릭 → region focus → `Internal agreement and client acceptance are separate.` 확인 → region 반환
    - `fillResultRelay(page, input)`, `recordResultRelay<P>(page, input)`: `[E6]` `clientRelayCommand<P, R>`로 `record_result_review_relay`를 기다리고, 결과 줄 문구·`role=status`·focus를 확인한다.
    - 문구 상수·함수: `resultBoundary`, `resultExcluded`, `standingCurrent`, `standingReconsidered(n, r, s)`, `reviewNotRelayed(m)`, `reviewNotRelayedSince(m, k_version, date, k)`, `reviewRelayed(m, date, k)`, `reviewRelayedAs(m, date, k, r)`, `reviewBeforeReconsideration(m, date, k, r)`, `currencyCurrent(n)`, `currencyReconsidered(n, s, r)`, `currencyReplaced(n, m)`, `noOfficialToRelay`, `relayedBeforeOfficialization`, `resultRelayConflict`, `previewFirst`
  1. **미리보기 내용 · 중계 기록 · S-02 줄 · 재논의 표지 · 재공식화 뒤 낡은 중계:**
     1. `setupDecisionTopic(browser, "client-result", () => {})` → `agreeOnWording(fixture, "Agree")` → `openPreview(observer)`·`officialize(observer)` → 공식 v1, a = `flow.topicVersion`
     2. 소유자 `openOfficialView`:
        - `#official-current-heading` `Official version 1 (current)`
        - `#official-client-review` = `reviewNotRelayed(1)`, `data-client-review="not_relayed"`
     3. 관찰자·컨설턴트 `openClientRelay`. 컨설턴트 `poseClientQuestion` Q1. 두 화면 `#client-result-review-status` = `reviewNotRelayed(1)`.
     4. 컨설턴트 `openResultPreview`:
        - h3 `Relay preview: official version 1`
        - version 줄 `/^Official version 1 · Decision wording v1 · Topic v{a} · officialized .+ UTC$/`
        - `-standing` `data-official-standing="current"`·`standingCurrent`
        - wording = `flow.wording`, conditions = `flow.conditions`, uncertainty = `flow.uncertainty`
        - `-boundary` = `Internal agreement and client acceptance are separate.`, `-excluded` = `resultExcluded`
        - 양성 뒤 region `innerText`에 `tracer_owner`·`tracer_observer`·`tracer_consultant`·`flow.ownerReason`·`flow.observerReason`·`flow.ownerAnswer`·`flow.observerAnswer`·`Agreed by`·`Execution`이 없다.
     5. 소유자·관찰자 `probe` 뒤 컨설턴트 `recordResultRelay(consultant, { channel: "email", date: day(0) })`(공식화한 날 이후여야 하므로 오늘):
        - 요청 `payload.request` 키 정확히 `agreement, channel, command_id, official_version, relayed_on_micros, topic_id`, `agreement === null`, `official_version === 1`
        - `relayed_on_micros == Date.parse(date + "T00:00:00Z") * 1000`
        - 응답 키 정확히 `cursor, official_version, result_relay`, `{result_relay: 1, official_version: 1}`
        - 결과 줄 `Relay 1 of official version 1 recorded. No client response is recorded yet.`, region 0개
        - 이 요청을 `relay1`로 잡는다.
     6. 관찰자·컨설턴트 S-11(live):
        - `ol#client-result-relays > li` 정확히 1개, `data-relay-currency="current"`, `-kind`, `-version` `Official version 1 · Decision wording v1 · Topic v{a}`, `-standing` `Relayed as the current official content.`, `-currency` `currencyCurrent(1)`
        - `-wording` = `flow.wording`
        - `-source` `Relay 1: relayed by tracer_consultant · Email · relayed on {day(0)} UTC`, `-recorded` `/^Recorded at Topic v{a} · .+ UTC$/`
        - `-response` `No client response recorded`, `data-record-kind="no_client_response"`
        - 상태 줄 `reviewRelayed(1, day(0), 1)`, `data-client-review="relayed"`
     7. 소유자 S-02(live, `cliLive`):
        - `#official-client-review` = `reviewRelayed(1, day(0), 1)`
        - `#official-current-heading` `Official version 1 (current)`, `#decision-official-status` = `statusLine(1, a)`, S-08 버전 줄 `Topic v{a} ·` 그대로
     8. 두 probe의 중계 알림 kind 집합 정확히 `["client_relay"]`이고, 키는 `notificationKeys`다. probe JSON에 wording이 없다.
     9. 읽기 JSON:
        - 관찰자·컨설턴트 S-11 읽기가 `read_at_micros` 정규화 뒤 같다.
        - `official` 키 정확히 `agreement, conditions, official_version, officialized_at_micros, topic_version, uncertainty, wording, wording_version`, `agreement === null`
        - `result_relays[0]` 키 정확히 `agreement, channel, conditions, currency, official_topic_version, official_version, recorded_at_micros, relayed_on_micros, relayer, result_relay, topic_version, uncertainty, wording, wording_version`, `currency === "current"`
        - 소유자 공식 읽기(`reloadReflected` `Reload official content`)의 `latest_client_relay` 키 정확히 `agreement, currency, official_version, relayed_on_micros, result_relay`
        - 세 응답 모두 `unique` 제거 뒤 `uuid`와 맞는 값이 없다.
     10. 재논의: 컨설턴트가 다시 `openResultPreview`(열어 둠, 양성: 폼 보임). 관찰자 `recordClientAnswer(observer, 1, { …, marks: [`Decision wording v1: “${flow.wording}”`] })`[E3] → `context_topic_version` = a+1.
         - 컨설턴트(live): `#client-result-preview-invalid` 문구, 폼·`Record result relay` 버튼 0개 → `Close`
         - 중계 1 `data-relay-currency="reconsidered_since"`, `-currency` `currencyReconsidered(1, a+1, 1)`
         - 상태 줄 `reviewBeforeReconsideration(1, day(0), 1, 1)`
         - 소유자 S-02: `#official-current-heading` `Official version 1 (under reconsideration)`, `#official-client-review` 같은 줄
         - `relay1` 본문에 새 command id만 바꿔 `replay` → `ok == false`, `resultRelayConflict` 포함. `reloadClientRelay` 뒤 중계 1개
     11. 재논의 중 중계: 관찰자 `openResultPreview`:
         - `-standing` `data-official-standing="under_reconsideration"`·`standingReconsidered(1, 1, a+1)`
         - `recordResultRelay(observer, { channel: "call", date: day(0) })` → `{result_relay: 2, official_version: 1}`, 요청 `agreement` toEqual `{under_reconsideration: {reconsideration: 1, since_topic_version: a+1}}`. 이 요청을 `relay2`로 잡는다.
         - 세 화면: 중계 2 `current`·`Relayed as under reconsideration (reconsideration 1, since Topic v{a+1}).`, 중계 1은 `reconsidered_since` 그대로, S-11·S-02 줄 `reviewRelayedAs(1, day(0), 2, 1)`
     12. 재공식화:
         - 관찰자 `goto` S-02.
         - 소유자·관찰자가 현재 사안 버전에서 `checkUnderstanding`·`stateDecision(Agree)`(5.8 spec 순서)
         - `openPreview(owner)`·`officialize(owner)` → `official_version` 2
         - 공식 v2의 사안 버전은 a+1이다 `[INFERENCE]`(정렬·표명은 사안 버전을 바꾸지 않음). 화면 값으로 확인한다.
     13. 컨설턴트 S-11(live):
         - 중계 1·2 모두 `data-relay-currency="replaced"`, `-currency` `Relayed official version v1; current is v2.`
         - 상태 줄 `reviewNotRelayedSince(2, 1, day(0), 2)`
         - `openResultPreview` h3 `Relay preview: official version 2`, `-standing` `current`
         - 소유자 S-02 `#official-current-heading` `Official version 2 (current)`, `#official-client-review` 같은 줄
         - `relay2` 본문에 새 command id → `resultRelayConflict`, 중계 2개 그대로
  2. **거부는 쓰기 0 · 공식 없음 · 낡은·위조 미리보기 · 날짜 · 비구성원 · replay 권한:**
     1. `setupDecisionTopic(browser, "client-result-refusals", prepare)`. prepare에서 두 사안을 더 만든다(`impact-review.spec.ts`의 prepare 안 `seedTopic` 선례):
        - 바깥 사안 O: `seedTopicAccounts`로 소유자만 둔다. 컨설턴트는 비구성원이다. `ownerId` = 그 결과의 `accountId("tracer_owner")`다.
        - 공식 없는 사안 N: `seedTopic`으로 소유자 + 컨설턴트 구성원을 둔다. 결정은 없다.
     2. 컨설턴트 `openClientRelay(N)`: h2 `Client review of the official result`(양성), `#client-result-review-none` = `noOfficialToRelay`. 그 뒤 opener·`#client-result-review-status` 0개
     3. T에서 `agreeOnWording`·공식화 → v1. 컨설턴트 `openClientRelay(T)`.
     4. 화면 검증(요청 0, `page.on("request")` 카운터):
        - 채널 미선택 → `Choose the channel.`
        - 날짜 `2025-1-3` → 날짜 형식 문구
        - `day(-400)` → `relayedBeforeOfficialization`
     5. 컨설턴트 UI로 중계(email, `day(0)`) → `{1, 1}`. 이 요청을 `relayReq`로 잡는다.
     6. 잡은 본문을 바꿔 `replay`(새 command id). 모두 `ok == false`이고 문구를 포함한다:
        - `topic_id` = N → `noOfficialToRelay`
        - `official_version` 2 → `resultRelayConflict`
        - `official_version` 0 → `previewFirst`
        - `agreement` `{under_reconsideration: {reconsideration: 1, since_topic_version: a}}` → `resultRelayConflict`
        - `agreement` `{under_reconsideration: {reconsideration: 0, since_topic_version: a}}` → `previewFirst`
        - `relayed_on_micros` +1µs → 날짜 형식 문구
        - `day(3)` → `The date the result was relayed cannot be later than today.`
        - `day(-400)` → `relayedBeforeOfficialization`
        - 그 뒤 `reloadClientRelay`: `result_relays` 길이 1
     7. 같은 command id·같은 본문 `replay` → 같은 receipt. 같은 command id·날짜 `day(1)`(허용 범위 안, digest만 다름) → `resultRelayConflict`, 중계 1개
     8. 비구성원: 컨설턴트가 `relayReq` 본문에서 `topic_id`만 O·`randomUUID()`로 바꾸고 command id를 새로 해 `replay`한다.
        - 두 응답의 `{ok, status, text}`가 같고, `not found`를 포함하며, O id를 포함하지 않는다.
        - `noLeaks(consultant, [O 제목])`
     9. replay 권한:
        - CLI `admin topic-member remove --topic T --actor-id {ownerId} --member-handle tracer_consultant` → 컨설턴트 S-11이 `Topic unavailable`(`cliLive`)이다.
        - `relayReq`(원래 command id)를 `replay`하면 `not found`다.
        - 소유자 `openClientRelay(T)` 읽기에서 `result_relays` 길이 1 그대로다.
  3. **응답 유실 복구:**
     1. `setupDecisionTopic(browser, "client-result-recovery", () => {})` → 공식 v1. 관찰자·컨설턴트 `openClientRelay`.
     2. 컨설턴트 `route("**/*record_result_review_relay*")`에서 `route.fetch()` 뒤 `abort("failed")`(1회) → `openResultPreview`·`fillResultRelay(email, day(0))` → `Record result relay`:
        - `#client-result-relay-error` `clientRelayUnknown`·`role=alert`
        - 잡은 본문 `request`가 `{command_id, topic_id: T, official_version: 1, agreement: null, channel: "email", relayed_on_micros}`와 같다. 잡은 결과는 `{result_relay: 1, official_version: 1}`이다.
     3. 두 화면에 live로 `li#client-result-relay-1`이 보인다(양성). 컨설턴트 화면:
        - `#client-result-relay-recovery` `Record result relay again to confirm`(이유 문구)이 있다.
        - 오류 줄이 그대로다.
        - opener·region은 0개다.
     4. 컨설턴트 `reloadClientRelay` → `result_relays` 1, 복구 버튼 그대로
     5. 클릭 → 응답 ok, `postData() === lost.body`, 결과가 잡은 결과와 같다. 결과 줄·focus. 그 뒤 복구·오류 0개, opener가 다시 보이고, `result_relays` 1
     6. 원래 요청 `replay` → 같은 receipt, 중계 수 그대로
- 영향받는 기존 spec -- expected: 무변경 통과.
  - 엔트리 1–6 spec의 S-11 읽기에는 공식 내용이 있는 사안에서만 `official` 키가 생긴다. 질문·답 키 집합·DOM id는 그대로다. 구현자는 기존 spec에서 S-11 최상위 키 집합 단정을 grep하고, 공식 내용이 있는 사안의 최상위 키 단정이 있으면 멈추고 보고한다(단정을 고치지 않음).
  - 결과 중계가 없는 사안의 공식 읽기 JSON은 그대로다. S-02 공식 뷰에 `#official-client-review` 한 줄이 더해진다. 그 줄은 같은 읽기의 값이고, 중계가 없는 spec에서는 변하지 않는다.
- 라이선스 deny와 NOTICE diff -- expected: exit 0(새 의존성 없음)
- `git diff --stat <baseline> -- crates/domain/tests/golden/` -- expected: 새 파일 2개만, 수정 없음

**Manual checks (if no CLI):**

- 중계 batch를 테스트 출력으로 열어 확인한다:
  - expected가 정확히 [사안 `facts.version`, 중계 `state.version`, 공식 `OfficialState.version`]인가
  - `topic_guard`가 `None`인가
  - 이벤트 1개가 중계 stream에 있는가
  - 본문 쓰기가 0인가
- 코드 리뷰로 확인한다:
  - 명령·S-11·S-02 읽기가 `OfficialContentService::official_content`를 부르지 않고 `current_official`만 쓰는가
  - S-11 읽기·미리보기 렌더 어디에도 실행 fold·실행 문구가 없는가
  - `services/attention`이 바뀌지 않았는가

## Plan Checkpoint — 설계 요약과 사용자 결정 기본값

**설계 요약:**

- 구성원은 S-11에서 현재 공식 버전의 중계 미리보기를 연다. 미리보기는 문구·조건·불확실성·버전·공식 상태와 `Internal agreement and client acceptance are separate.`만 보인다. 구성원은 채널·날짜로 "전했다"는 사실만 기록한다. 시스템은 고객에게 보내지 않는다.
- 기록은 엔트리 1 중계 stream의 `ResultReviewRelayed` 하나다. 공식 기록 event id·공식 v·wording v·공식 사안 v·공식 상태를 남긴다. batch는 [사안, 중계, 공식 `OfficialState.version`]을 선언하고, 미리보기 값이 commit 시점 현재와 다르면 `Conflict`다. 공식 내용이 없으면 거부한다.
- `result_relay_currency`가 각 중계를 `current`·`reconsidered_since`·`replaced`로 판정한다. S-11은 재공식화된 중계를 `Relayed official version v{N}; current is v{M}.`로 보인다. S-02 공식 뷰는 팀 합의 줄과 따로 `Client review: … — no client response recorded.`를 보인다.
- 실행 정지는 어디에도 싣지 않는다. 새 `ChangeKind`·알림·attention은 없다. 공식 뷰는 `ClientRelay`에 debounce된 재읽기 1회만 더한다.

**사용자 결정 기본값** (D1–D8 밖의 설계 선택이다. 기본값을 먼저 적었다. 승인이 없으면 기본값으로 진행한다):

1. 누가 중계를 기록하나 — 기본값: 관련 여부와 무관하게 현재 사안 구성원 누구나(D4와 같음). 중계자 = 기록자이고 handle이 보인다. 대안: 관련 구성원만 / 사안 소유자만.
2. 중계 내용 — 기본값: 공식 문구·조건·불확실성·공식 v·결정 wording v·공식 기록의 사안 v·공식 상태 표지. 동의자·공식화한 사람 handle·전제·표명 이유·실행 상태·S-08 논의 중 wording은 제외한다. 대안: 전제 주장 문장 포함 / 동의자 handle 포함.
3. 공식 상태 표지 — 기본값: 5.8 세 상태(현재 / 재논의 중 / 현재 합의 아님)를 모두 미리보기에 보이고 기록에 남긴다. 재논의 중에도 중계를 허용하되 표지한다. 대안: 재논의 중 중계를 거부 / "현재 합의 아님"은 표지하지 않음.
4. 낡은 미리보기 판정 — 기본값: 요청이 미리보기 시점의 `official_version`과 `agreement`(재논의 번호·since 포함)를 싣고, 하나라도 다르면 `Conflict`다. batch는 공식 stream을 `OfficialState.version`으로 선언한다(5.3). 웹은 5.1처럼 열린 미리보기를 무효 표시한다. 대안: `official_version`만 비교(상태 변화는 허용하고 기록 시점 상태를 저장).
5. 기록 필드 — 기본값: `official_event_id`·버전 셋·`standing`만 저장하고 본문 ref는 복사하지 않는다(공식 기록은 불변). 대안: 문구·조건·불확실성 ref를 이벤트에 복사(자기완결 출처, 같은 사실의 사본 2개).
6. 낡은 중계 정의 — 기본값: `Replaced`(공식 버전이 바뀜)와 `ReconsideredSince`(중계 뒤 재논의가 열려 있음)만 낡음으로 본다. 변경 불필요로 닫히면 다시 `Current`다. "현재 합의 아님"으로 바뀐 것은 낡음으로 보지 않는다. 대안: `NotCurrent` 전환도 낡음으로 표시 / 재논의가 닫혀도 `reconsidered_since` 유지.
7. 날짜 규칙 — 기본값: 중계 날짜는 공식화 날짜 이상, 기록일 + 1일 이하(엔트리 1 허용 오차)다. 과거 공식 버전의 사후 기록은 허용하지 않는다(현재 버전만). 대안: 재공식화 뒤에도 과거 버전 중계를 사후 기록(별도 판정·표지 필요).
8. 같은 버전 반복 중계 — 기본값: 허용한다. 번호마다 따로 기록한다(회의 뒤 메일 등). 대안: 같은 공식 버전·같은 상태의 중계는 하나만.
9. 번호 — 기본값: 결과 중계 번호 `result_relay`는 사안 전체 일련번호다. 질문·진술·`[E6]` 전달·무응답 번호와 따로 센다. DOM id는 이 번호다.
10. S-11 배치 — 기본값: `[E4]` 의견 절 뒤 `section#client-result-review`. 상태 줄 → opener → 미리보기 region(폼 포함) → Recovery → 결과 줄 → 중계 목록(최신순). 대안: S-11 맨 위(질문 절 앞) / 중계 목록을 오래된 순.
11. 미리보기 방식 — 기본값: 5.1 S-08처럼 opener로 여는 region이고, 열 때 값을 잡아 두며 바뀌면 무효가 된다. 대안: 항상 보이는 미리보기 + 닫힌 `<details>` 폼(요청은 제출 시점 값, 서버 `Conflict`만 의존).
12. S-02 공식 뷰 줄 — 기본값: 현재 공식 버전이 있으면 언제나 `p#official-client-review`를 `Open decision and consensus (S-08)` 링크 뒤에 보인다(중계 없음도 명시). 데이터는 같은 공식 읽기의 `latest_client_relay`(중계가 없으면 생략해 5.1 바이트 유지)다. 대안: 중계가 하나라도 있을 때만 줄을 보임 / S-02 workbench 읽기(`[E4]`가 이미 `ClientRelay`에 반응)로 데이터를 받음.
13. 공식 뷰 live — 기본값: 공식 뷰 live 종류에 `ClientRelay`를 더하고 그 읽기만 300 ms debounce한다(공식 뷰를 켰을 때만 mount). 대안: live 없이 공식 뷰 Reload·`Agreement` 알림 때만 갱신.
14. 고객 검토 줄 문구 — 기본값: Design Notes의 다섯 문구. 모두 `— no client response recorded`(응답은 엔트리 8)와 ` Internal agreement and client acceptance are separate.`를 쓴다. 대안: 사용자가 고친 문구.
15. 고정 문장 — 기본값: '내부 합의와 고객의 수용은 별개입니다.'의 영어 UI 문장은 `Internal agreement and client acceptance are separate.`다. 미리보기(`#client-result-preview-boundary`, 폼 `aria-describedby`)와 두 고객 검토 줄에 쓴다. 대안: `Team agreement is not the client's acceptance.`
16. 결과 DTO — 기본값: `{result_relay, official_version, cursor}`. 대안: `currency`까지 싣기(다음 읽기로 충분).
17. 알림·attention — 기본값: 기존 `client_relay` SSE만 쓴다. attention 항목·독촉은 없다(엔트리 9). 대안: 관련 구성원에게 "결과가 고객에게 중계됨" attention 항목.
18. 화면 문구 — 기본값: Design Notes의 영어 문구 전부(도움말·미리보기·상태 표지·li·Recovery·결과 줄·오류). 대안: 사용자가 고친 문구(실제 고객 자료 반영 전 재확인 — envelope Decision).
19. e2e 범위 — 기본값: 3개 시나리오(내용·기록·재논의·재공식화 / 거부 / 응답 유실), 3개 계정 + 바깥 사안 1개 + 공식 없는 사안 1개. 엔트리 6 반영 뒤 수 +1 spec·`existing` +1·stack당 +3 test(예상 46·45·119). 재논의는 `[E3]` 결정 표시 고객 답으로 연다. 대안: 재논의를 5.8 spec처럼 CLI 자료 개정으로 연다(엔트리 3 helper 의존 제거, 자료 seed 추가) / 2개 시나리오로 줄임(+2 test).

## Auto Run Result

- 결과: built. 2026-11-07.
- 게이트(전부 통과): fmt, clippy(+s3/extract), workspace_test 2089 passed, local_blob, s3_blob, extraction, pg_ignored, conformance(memory/PG/Turso), xtask_verify, wasm_build, wasm_clippy, license, e2e_pg 119 passed, e2e_turso 119 passed.
- e2e 전체 실행에서 `topic-workbench`(S-02 응답 유실 구간의 알림 문구가 사라짐)가 PG 1회·Turso 1회 실패했고 `partial-perspective`가 Turso 1회 실패했다. 두 spec은 PG에서 `--repeat-each=6`로 18/18 통과했고, 전체 e2e stage를 다시 돌려 각각 전부 통과했다. `topic-workbench`는 5.2·6.6·6.7에서 전체 실행 때만 반복적으로 흔들리므로 6.10 sweep에서 원인을 조사한다(`deferred-work.md` 참조).
- 리뷰: gpt-6.1-sol 리뷰어 1회, low 1건(여러 줄 공식 문구 누출 검사가 JSON 이스케이프 때문에 무의미)을 패치했다.
- 새 golden 2개(기존 golden 변경 없음), 새 이벤트 1종(`ResultReviewRelayed`, 중첩 arm), 마이그레이션·의존성 없음. 기존 Rust 서버 key-set 테스트 1곳에 `official` 키를 의도적으로 추가했다.
