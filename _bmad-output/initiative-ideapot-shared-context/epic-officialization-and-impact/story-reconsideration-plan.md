---
title: '재논의 자동 열림과 과거·새 합의 구분'
type: 'feature'
ticket: '8'
created: '2026-11-02'
status: 'built'
baseline_revision: 'f3091bfeffedb8ddd044ee4064214e49bbe45544'
route: 'full'
route_source: 'auto'
risk: 'high'
review: 'quick'
review_source: 'pinned'
lenses_ran: []
review_loop_iteration: 0
followup_review_recommended: false
context:
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-officialization-and-impact/epic-officialization-and-impact.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-officialization-and-impact/tickets.toml'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-officialization-and-impact/story-officialization-tracer-plan.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-officialization-and-impact/story-execution-records-plan.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-officialization-and-impact/story-premise-links-plan.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-officialization-and-impact/story-wording-refinement-plan.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-officialization-and-impact/story-impact-review-plan.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/architecture-ideapot-shared-context/architecture-ideapot-shared-context.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/spec-ideapot-shared-context/spec-ideapot-shared-context.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-facilitation-depth/story-attention-list-plan.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/deferred-work.md'
warnings: ['oversized']
deferred: []
---

<intent-contract>

## Intent

**Problem:** 5.1이 공식 기록(`DecisionOfficialized`, `official_stream_id`)을 남기지만, 그 뒤 원인 있는 변경(자료 개정·철회·접근 상실, 이의 정정, 불변 조건 개정, 5.4 `PremiseChanged`)이 공식 내용의 맥락을 바꿔도 공식 뷰는 중립 사실 줄(`official-topic-fact`, 5.4 `official-premise-status`)만 보이고 "재논의 중"이라는 기록·상태가 없다. 그래서 원인 있는 영향과 원인 없는 사안 버전 변경(핵심 질문·구성원)이 구분되지 않고, 과거 합의와 새 합의가 구분되지 않으며, 5.9(비가역 실행 정지)가 같은 batch에서 소비할 agreement 사실(AD-3 교차 모듈 반응 표 "합의 재논의 → 실행 정지")과 5.10(참여 범위 이의 수용)이 원인으로 붙을 지점이 없다(CAP-23 "과거 합의와 새 합의가 구분되며, 재논의 중이라는 이유만으로 합의를 지우지 않는다").

**Approach:** agreement 모듈이 5.1 공식 stream에 쌓는 nested 이벤트 `DomainEvent::Reconsideration(agreement::reconsideration::ReconsiderationEvent)`(`ReconsiderationOpened`·`NoChangeConfirmed`·`ReconsiderationClosed`)를 더한다. 원인 있는 사안 맥락 변경을 commit하는 batch는 하나의 application helper `reconsideration::react`를 거쳐, 현재 공식 기록이 있고 열린 재논의가 없으면 **같은 batch에** `ReconsiderationOpened`(원인·범위 기록)를 붙이고 공식 stream expected를 선언한다(현재 그런 commit 지점은 `handle_workbench_inner`의 반응 블록 하나이고 5.10이 helper를 두 번째로 부른다; 5.9는 helper 안에 정지를 더한다). 재논의는 새 `DecisionOfficialized`(재공식화, fold로 닫힘)나 관련 구성원 전원의 현재 사안 버전 "변경 없음" 확인(마지막 확인 batch의 `ReconsiderationClosed`)으로만 닫힌다. 원인 없는 사안 버전 변경은 이벤트 없이 "현재 합의 아님" 표시만 한다. S-08·S-02 공식 뷰·S-09(5.7)가 재논의 상태·범위·원인·이유와 과거/새 합의를 보이고, 관련 구성원에게 attention 항목이 간다.

## Boundaries & Constraints

**Always:**

- 사용자 결정(2026-11-01, 그대로 구현): 사안당 결정 하나. 원인 있는 영향이 공식 내용에 닿으면 재논의가 **자동으로, 원인과 같은 batch에서** 열린다(정지 자체는 5.9; 이 엔트리는 5.9가 소비할 열림 상태·이벤트를 정의한다). 원인 없는 사안 버전 변경(핵심 질문·구성원·목적·새 불변 조건)은 "현재 합의 아님" 표시만 하고 재논의를 열지 않는다. 재논의는 재공식화(5.1) 또는 관련 구성원 공동의 "변경 없음" 확인으로만 닫힌다. 과거 공식 버전은 이력으로 남고 지워지지 않는다. 다른 사안의 합의·공식 내용은 그대로다. 5.1·5.3·5.4·5.5·5.6·5.7의 이름(`DecisionOfficialized`, `official_stream_id`, `OfficialState`, `evolve_official`, `OfficialContentService`, `OfficialRecord`, `execution` 모듈·`fold_executions`, `PremiseChanged`·`ChangeTarget::Decision`·`premise::recorded_changes`, `#wording-change`, `ImpactReviewService`·`ImpactReviewWire`·`ImpactOfficialWire`·`section#impact-review`·`li#impact-change-v{t}`·`#impact-change-v{t}-official-{n}`)은 계약이다. 구현된 이름이 계획과 다르면 구현된 이름을 쓰고 Implementation Notes에 적는다.
- "공식 내용에 닿음"(결정 2, 기본값 T — 사안 전체): 현재 공식 기록이 있는 사안에서 batch가 원인 있는 사안 맥락 변경을 기록하면 닿은 것이다. 원인 있는 변경 = `cause: Some(_)`인 `TopicContextAdvanced`(3.8 Topic members 자료 개정·철회·접근 상실, 3.11 정정, 5.4 `PremiseChanged`), `TopicInvariantRevised`(3.13; 원인은 반응 코드가 만드는 `InvariantRevised`), 5.10의 참여 범위 이의 수용(5.10이 원인 종류를 더함). 원인 없는 변경 = `TopicMemberAdmitted`·`TopicMemberRemoved`·`TopicMemberRelated`·`TopicKeyQuestionPosed`·`TopicPurposeRevised`·`TopicInvariantProposed`. Only-me 자료 변경은 사안을 전진시키지 않으므로(3.8) 어느 쪽도 아니다. 결정별 정밀도는 deferred-work("사안 안 여러 결정과 결정별 무효화 정밀도")에 이미 있다.
- 저장(AD-2·AD-3·AD-4·AD-6·AD-7) — 새 stream·migration·projection 열·port 메서드 없음:
  - stream: 5.1 `official_stream_id(topic_id)`(agreement 모듈 소유, 5.1 Design Notes 계약 "재논의 열림·닫힘 이벤트는 같은 공식 stream에 쌓는다"). `workbench_topic_of(Reconsideration(e)) = Some(e.topic_id())`.
  - 이벤트(새 파일 `crates/domain/src/agreement/reconsideration.rs` = `agreement::reconsideration`; serde externally tagged enum, newtype arm; canonical은 nested 관례대로 arm마다 필드 이름순 map + `event_type`; payload `schema_version` 없음, header `schema_version: 1` — `ExpertExchangeEvent`·5.3 `ExecutionEvent`와 같음; ledger `event_type` `"Reconsideration"`):
    - `ReconsiderationOpened { reconsideration: u64, topic_id: Uuid, decision_id: Uuid, official_version: u64, official_event_id: Uuid, agreed_topic_version: u64, topic_version: u64, causes: Vec<ChangeCause> }` — 키 순서 `agreed_topic_version, causes, decision_id, event_type, official_event_id, official_version, reconsideration, topic_id, topic_version`.
    - `NoChangeConfirmed { reconsideration: u64, topic_id: Uuid, topic_version: u64, member: Uuid, reason: ContentRef }` — `event_type, member, reason, reconsideration, topic_id, topic_version`.
    - `ReconsiderationClosed { reconsideration: u64, topic_id: Uuid, topic_version: u64, confirmations: Vec<NoChangeConfirmation> }`, `NoChangeConfirmation { member: Uuid, confirmation_id: Uuid /*그 확인 이벤트의 header event_id*/ }`(canonical map `confirmation_id`·`member`) — `confirmations, event_type, reconsideration, topic_id, topic_version`. 이 이벤트는 언제나 "공동 변경 없음" 닫힘이다(재공식화 닫힘은 이벤트가 아니라 새 `DecisionOfficialized` 자체).
  - 의미: `reconsideration` = 그 사안의 재논의 순번(1부터, 열림 이벤트 수 + 1). `official_version`·`official_event_id` = 열림 시점 현재 공식 기록의 순번과 그 `DecisionOfficialized` header event id(5.3 실행 연결과 같은 참조점). `agreed_topic_version` = 그 공식 내용이 마지막으로 합의된 사안 버전(공식 기록의 `topic_version`, 그 기록에 대한 마지막 "변경 없음" 닫힘이 있으면 그 닫힘의 `topic_version`). `topic_version` = 이 batch commit 뒤 사안 버전(s1 + batch의 사안 stream 이벤트 수; 5.4 겹침이면 +2). `causes` = 이 batch가 기록한 원인 전부(batch 순서, 1개 이상).
  - `OfficialState`에 `pub version: u64`(공식 stream 버전 = `DecisionOfficialized`와 `Reconsideration` 이벤트 수) 추가; `evolve_official`이 두 종류 모두에서 `version += 1`(기존 `records` 동작 불변). **공식 stream expected version을 쓰는 모든 곳은 `official.version`을 쓴다**: 5.1 `officialize_decision`(현재 `official.records.len()`), 5.3 `register_execution`. 바꾸지 않으면 재논의 열림 뒤 재공식화가 영원히 `Conflict`다. `official_version = records.len() + 1` 규칙은 그대로.
- 판단(domain 순수, `agreement::reconsideration`):
  - 상태 `ReconsiderationState { agreed: Option<AgreedOfficial { official_version, official_event_id, agreed_topic_version }>, reconsiderations: Vec<ReconsiderationRecord> }`, `ReconsiderationRecord { opened_event_id: Uuid, opened: ReconsiderationOpened, confirmations: Vec<(Uuid, NoChangeConfirmed)>, closure: Option<Closure> }`, `Closure { NoChangeNeeded { event_id: Uuid, closed: ReconsiderationClosed }, Reofficialized { official_version: u64, event_id: Uuid } }`, `fn open(&self) -> Option<&ReconsiderationRecord>`.
  - `pub fn evolve(state, event_id: Uuid, event: &DomainEvent) -> Result<(), ReconsiderationError>`: `DecisionOfficialized` → 열린 재논의가 있으면 `Reofficialized`로 닫고, `agreed` = 새 기록(`agreed_topic_version` = 기록 `topic_version`); `Opened` → 번호가 len+1이 아니거나, 이미 열린 것이 있거나, `agreed`가 없거나 `official_version`·`official_event_id`가 `agreed`와 다르면 `OutOfOrder`; `Confirmed` → 열린 재논의가 없거나 번호가 다르면 `OutOfOrder`; `Closed` → 같은 조건이고, 통과하면 `NoChangeNeeded`로 닫고 `agreed.agreed_topic_version = closed.topic_version`. 그 밖 이벤트 무시.
  - `pub fn decide_open_reconsideration(state, command: OpenReconsideration { topic_id, topic_version, causes: Vec<ChangeCause> }) -> Result<Option<ReconsiderationOpened>, ReconsiderationError>`: causes 비었음·공식 기록 없음·이미 열림 → `Ok(None)`; `topic_version <= agreed_topic_version` → `Conflict`; 그 밖 `Some`(`decision_id` = `decision_stream_id(topic_id)`).
  - `pub fn decide_confirm_no_change(facts: &TopicAccessFacts, state, command: ConfirmNoChange { topic_id, reconsideration, topic_version, member, confirmation_id, reason: ContentRef }) -> Result<Vec<ReconsiderationEvent>, ReconsiderationError>` 순서: ① 현재 구성원이 아니거나 현재 관련 구성원이 아님 → `NotRelated` ② `facts.version != topic_version` → `Conflict` ③ 열린 재논의 없음 → `NotOpen` ④ 번호 불일치 → `Conflict` ⑤ 같은 사람의 같은 재논의·같은 사안 버전 확인 있음 → `AlreadyConfirmed` ⑥ ref version 0 → `InvalidContentReference` ⑦ `[Confirmed]`, 그리고 이 확인을 더한 뒤 `facts.related.len() >= 2` ∧ 현재 관련 구성원 전원이 이 재논의에서 `topic_version`의 확인을 가짐이면 같은 Vec에 `Closed { confirmations: 관련 구성원(BTreeSet 순)과 각자의 그 버전 확인 event id }`.
  - `pub fn no_change_tally(facts, record) -> NoChangeTally { confirmed: usize, required: usize, too_few: bool }`(현재 관련 구성원 중 현재 사안 버전 확인 수).
  - `ReconsiderationError { NotRelated, NotOpen, AlreadyConfirmed, InvalidContentReference, Conflict, OutOfOrder }`, Display: `NotRelated` `Only related members can confirm that no change is needed.`, `NotOpen` `There is no open reconsideration to confirm.`, `AlreadyConfirmed` `You already confirmed at this topic version that no change is needed.`(`Conflict`·`OutOfOrder`·`InvalidContentReference`는 application이 사상).
- 자동 열림(application 새 `crates/application/src/services/reconsideration.rs`):
  - `pub fn fold_reconsiderations(snapshot: &WorkbenchSnapshot) -> Result<(OfficialState, ReconsiderationState), WorkbenchError>`(한 pass, `OutOfOrder` → `Unavailable`; 5.7·5.9·attention·읽기가 같은 snapshot으로 공유, 추가 port 읽기 0).
  - `pub(crate) struct ReconsiderationReactionInput<'a> { snapshot: &'a WorkbenchSnapshot, topic_id: Uuid, topic_version: u64 /*batch 뒤*/, causes: Vec<ChangeCause> }`, `pub(crate) struct ReconsiderationReaction { expected: ExpectedStreamVersion /*공식 stream = s1 official.version, 원인이 있으면 공식 기록이 없어도(0) 언제나*/, opened: Option<ReconsiderationOpened>, events: Vec<(Uuid /*stream*/, DomainEvent)> }`, `pub(crate) fn react(input) -> Result<ReconsiderationReaction, WorkbenchError>`. **원인 있는 사안 맥락 변경을 commit하는 모든 코드는 이 함수를 부르고 반환된 expected와 events를 같은 batch에 넣는다**(5.9는 이 함수 안에서 `opened`가 Some일 때 실행 stream 이벤트·expected를 같은 반환값에 더하고 호출부는 바꾸지 않는다; 5.10은 수용 batch에서 부른다).
  - `services/workbench.rs` `handle_workbench_inner` 반응 블록: 기존 `reaction`(및 5.4 전제 원인)이 있으면 그 batch가 기록하는 원인 전부를 batch 순서로 모아 `react`를 부르고, `expected`에 공식 stream을 넣고, 반환 이벤트를 정렬 무효화·산출물 영향(3.13) **뒤**에 붙인다. header `causation_id` = 원천 이벤트 id(기존 반응 관례; 이 이벤트는 원인이 있을 때만 생기므로 기존 조건식에 이미 해당), actor = principal. `topic_guard`·기존 expected·이벤트 바이트·receipt·target_id는 그대로. 원인 없는 명령은 `react`를 부르지 않는다(선언 추가 없음).
- "변경 없음" 확인 명령(같은 파일, 자유 함수, `#[allow(clippy::...)]` 금지):
  - `pub struct ReconsiderationPorts<'a> { commit, reads, ids, clock }`(5.1 `OfficializationPorts`와 같은 모양), `pub struct ConfirmNoChangeRequest { topic_id, command_id, reconsideration: u64, topic_version: u64, reason: String }`, `pub struct NoChangeReceipt { reconsideration: u64, closed: bool, cursor: String }`(serde; 저장 receipt는 `{reconsideration, closed}`).
  - `pub async fn confirm_no_change_needed(ports: &ReconsiderationPorts<'_>, principal: &Principal, request) -> Result<NoChangeReceipt, WorkbenchError>` 순서: ① 주체 id 파싱(실패 `NotFound`) ② non-Human → `Invalid("Only a person can confirm that no change is needed.")`(어떤 읽기·guard보다 먼저) ③ 이유 검증(5.3 `services::text_block`, trim 뒤 1–1000자, `\n` 외 제어문자 거부: `Give a reason why no change is needed.`/`Remove control characters from the reason.`/`Keep the reason to 1000 characters or fewer.`) ④ `acquire_command_guard` ⑤ s1 = `workbench_snapshot`(없으면 `NotFound`) ⑥ `topic_decision` 불허 → `NotFound` ⑦ 관련 아님 → `Invalid(NotRelated 문구)` ⑧ **여기서** `lookup_idempotent`(권한 판정 뒤에만 replay) ⑨ `fold_reconsiderations` → `decide_confirm_no_change`(`confirmation_id` = `ids.next_event_id()`를 그 이벤트 header id로 씀).
  - 멱등: key `{principal, "ConfirmNoChangeNeeded", topic_id.to_string(), command_id}`, digest SHA-256(`b"reconsideration-no-change-v1"` ‖ topic 16B ‖ u64 BE reconsideration ‖ u64 BE topic_version ‖ lp(trim 이유)), lp = u64 BE 바이트 길이 ‖ UTF-8.
  - 원자 batch(정확히 이 stream들, `topic_guard: None`): 사안 stream = s1 `facts.version`(관련 집합·사안 버전), 공식 stream = s1 `official.version`(재논의 상태·확인, 쓰는 stream). 이벤트 1개(닫힘이면 2개, 같은 공식 stream), `content_writes` = 이유(새 `ContentRef`, version 1), header `causation_id`·`correlation_id` = command id.
  - 오류 매핑: `Conflict` → `WorkbenchError::Conflict`; `NotRelated`·`NotOpen`·`AlreadyConfirmed` → Display 그대로 `Invalid`; `InvalidContentReference`·`OutOfOrder` → `Unavailable`.
- 읽기(AD-8, 추가 snapshot 0; 보는 사람 판정은 각 서비스의 기존 경로):
  - application 타입 `ReconsiderationView { number, official_version, official_event_id, opened_event_id, agreed_topic_version, opened_topic_version, opened_at_micros, status: ReconsiderationStatus { Open, NoChangeNeeded { topic_version, at_micros }, Reofficialized { official_version, topic_version, at_micros } }, causes: Vec<ReconsiderationCauseView { event_id, topic_version, text, opened: bool }>, confirmations: Vec<NoChangeConfirmationView { member_id, confirmation_id, name, reason, topic_version, confirmed_at_micros, counts }>, tally: NoChangeTally, viewer_may_confirm: bool, viewer_confirmed: bool }`(id는 application 안에만; 5.9·epic 7 lineage).
  - `pub(crate) async fn reconsideration_views(viewer, snapshot, content, state) -> Result<Vec<ReconsiderationView>, WorkbenchError>`(최신 먼저): 원인 목록 = `context_reason::causes_since(viewer, snapshot, agreed_topic_version, None)` 중 사안 버전이 (닫힘 버전 또는 현재) 이하인 것, 문장 = 기존 `context_reason::reasons`(보는 사람 권한 판정·위조 carrier는 `GENERIC_REASON`; 5.4 `PremiseChanged` 문장 포함), `opened` = event id ∈ 열림 이벤트 `causes`. 확인 = 열린 재논의는 전부(`counts` = 현재 관련 ∧ 현재 사안 버전), 닫힌 재논의는 `Closed.confirmations`만(`counts` true). 이름 = 5.3 `services::member_name`(현재 구성원 handle, 그 밖 `a former member`).
  - `OfficialAgreementState { Current, UnderReconsideration { reconsideration, since_topic_version }, NotCurrent { agreed_topic_version } }` = 현재 공식 기록에 대해: 열림 → `UnderReconsideration`; 아니고 `facts.version > agreed_topic_version` → `NotCurrent`; 그 밖 `Current`(순수, 본문 읽기 0).
  - S-08(`TopicAgreementService`, 같은 s1): `OfficialStatusWire`에 `#[serde(default, skip_serializing_if = "Option::is_none")] agreement: Option<OfficialAgreementStateWire>`(Current면 None → 5.1 바이트 그대로; 모든 agreement 읽기에서 채움, 순수). `TopicAgreementWire`에 `#[serde(default, skip_serializing_if = "Option::is_none")] reconsideration: Option<ReconsiderationWire>`(열린 것, 없으면 현재 공식 기록의 마지막 닫힌 것): **S-08 서버 함수의 상세 읽기 경로(5.4가 만든 S-08 전용 읽기)에서만** 채우고 attention·기존 `read_reflected`는 None(attention 본문 읽기 증가 0).
  - 공식 뷰(`OfficialContentService`, 같은 s1): `OfficialContent`에 `agreement: OfficialAgreementState`, `reconsiderations: Vec<ReconsiderationView>`, `OfficialRecord`에 `closed_reconsideration: Option<u64>`(이 공식화가 닫은 재논의). wire `OfficialContentWire`에 `#[serde(default, skip_serializing_if = "Option::is_none")] agreement: Option<OfficialAgreementStateWire>`, `#[serde(default, skip_serializing_if = "Vec::is_empty")] reconsiderations: Vec<ReconsiderationWire>`; `OfficialRecordWire`에 `#[serde(default, skip_serializing_if = "Option::is_none")] closed_reconsideration: Option<u64>`. 5.4 `OfficialRecordWire.premise_changes`와 그 DOM(`official-premise-status`·`official-premise-changes`)은 재논의 원인 목록이 대체하므로 wire·DOM에서 제거한다(application `OfficialRecord.premise_changes`는 epic 7 계약이라 유지).
  - S-09(5.7 `ImpactReviewService`, 같은 snapshot): `ImpactOfficialWire`에 `#[serde(default, skip_serializing_if = "Option::is_none")] reconsideration: Option<ImpactReconsiderationWire { reconsideration: u64, opened_by_this_change: bool }>`(그 변경 행의 원인 event id가 어느 재논의 원인 목록에 있으면), `ImpactReviewWire`에 `#[serde(default, skip_serializing_if = "Vec::is_empty")] reconsiderations: Vec<ReconsiderationWire>`. join은 application의 `ImpactChange.source_event_id`·`causes`와 `ReconsiderationCauseView.event_id`.
- wire(`crates/wire/src/agreement.rs`; `Serialize/Deserialize`; enum `rename_all = "snake_case"`; UUID는 요청의 `command_id`·`topic_id`뿐; 아래 struct의 선택 필드는 `null`로 항상 직렬화해 키 집합 고정):
  - 요청 `ConfirmNoChangeNeededWire { command_id, topic_id, reconsideration: u64, topic_version: u64, reason: String }`, 결과 `NoChangeResultWire { reconsideration: u64, closed: bool, cursor: String }`.
  - `OfficialAgreementStateWire { UnderReconsideration { reconsideration: u64, since_topic_version: u64 }, NotCurrent { agreed_topic_version: u64 } }`.
  - `ReconsiderationWire { reconsideration, official_version, agreed_topic_version, opened_topic_version, opened_at_micros: i64, status: ReconsiderationStatusWire /*open|no_change_needed|reofficialized*/, closed_topic_version: Option<u64>, closed_at_micros: Option<i64>, reofficialized_as: Option<u64>, causes: Vec<ReconsiderationCauseWire>, confirmations: Vec<NoChangeConfirmationWire>, confirmed: usize, required: usize, too_few: bool, viewer_may_confirm: bool, viewer_confirmed: bool }`, `ReconsiderationCauseWire { topic_version: u64, text: String, opened: bool }`, `NoChangeConfirmationWire { member: String /*handle*/, reason: String, topic_version: u64, confirmed_at_micros: i64, counts: bool }`.
- 서버 함수(새 `crates/web/src/reconsideration.rs`, `lib.rs`에 `pub mod reconsideration`): `confirm_no_change_needed(request: ConfirmNoChangeNeededWire) -> NoChangeResultWire`(principal 없음 `not found`, `WorkbenchError` Display 그대로 `ServerFnError::new`). 읽기 서버 함수는 새로 만들지 않는다(S-08·공식 뷰·S-09 기존 반영 읽기가 싣는다).
- 알림(AD-15, 내용 없음, 새 `ChangeKind` 없음): `notification_topic(Reconsideration(e)) = Some(e.topic_id())`; `notification_decision`의 `Decision* | DecisionOfficialized` 분기에 합류 → 현재 사안 구성원 `N::Agreement`. 같은 batch의 사안 전진은 기존대로 `topic`. 재전송·실시간 모두 전달 시점 사실로 재판정(기존 경로, port 읽기 추가 없음).
- attention(4.7, `attention/items.rs` 새 `reconsideration_item`, 이미 읽은 s0만 사용 — 추가 snapshot·본문 0): 열린 재논의가 있고, 보는 사람이 s0의 현재 관련 구성원이며, (이 재논의에서 현재 사안 버전 확인이 없음 ∧ 현재 문구·현재 사안 버전 표명이 없음)이면 항목 1개. kind `reconsideration_open`, `AttentionCategory::DissentAndPremises`(결정 10), subject = `official_stream_id(topic)`, revision = 재논의 원인 중 마지막 원인 event id, since = 그 이벤트 시각. reason `Official version {n} is under reconsideration after a recorded change.`, impact `It was agreed at Topic v{a}; the topic is now at Topic v{now}. It stays the official content until the decision is officialized again or every related member confirms that no change is needed.`, action `Review the causes, then confirm that no change is needed or state your position on the decision again.`, links `Open decision and consensus`(`decision`) + 5.7이 정한 S-09 링크 형식으로 마지막 원인 변경 행(`impact-change-v{t}`). 원인 없는 "현재 합의 아님"에는 항목이 없다. 기존 항목(C4·D4–D6·`understanding_outdated`)은 그대로.
- UI 위치·DOM 규칙: 목록은 `ol/ul/li`, `article` 금지. 새 `role="status"`·`role="alert"`는 사용자 동작의 결과·실패에서만. 폼은 닫힌 `<details>`(summary = 폼 이름). S-02 한 페이지에 S-08과 공식 뷰가 같이 있으므로 재논의 목록 id는 화면별 접두사(`decision-`·`official-`·`impact-`)를 쓴다. 기존 문구·id는 아래에 적은 대체 외에는 바꾸지 않는다.
- 정확한 화면 문구(e2e가 그대로 쓴다; `{utc}` = `crate::workbench::utc()`; r = 재논의 번호, n = 그 공식 버전, a = `agreed_topic_version`, t = 열림 사안 버전, now = 현재 사안 버전):
  - 공용 컴포넌트 `crate::reconsideration::ReconsiderationRecords { prefix: &'static str, items: Vec<ReconsiderationWire> }`: `ol#{prefix}-reconsiderations`, li `id="{prefix}-reconsideration-{r}" data-reconsideration-state="open|no_change_needed|reofficialized"`: 첫 줄 `Reconsideration {r} of official version {n} — open since Topic v{t}` / `… — closed at Topic v{c}: no change needed` / `… — closed by official version {m} at Topic v{c}`; `p` `Agreed at Topic v{a}. Opened at Topic v{t} · {utc}`; h4 `Causes` + `ol` li `data-opened="true|false"` `Opened reconsideration — Topic v{x}: {text}` / `Added while open — Topic v{x}: {text}`; 확인이 있으면 h4 `No change needed` + `ul` li `{member}: {reason} · Topic v{x} · {utc}`(+ `counts`가 false면 ` — does not count at Topic v{now}`).
  - S-08(`TopicAgreement`; 기존 `Topic v… · Read at …` 줄과 기존 "Not current" 절 **뒤**, 결정 문구 영역과 5.5 `#wording-change` **앞**): 열린 재논의가 있으면 `section#decision-reconsideration aria-labelledby="decision-reconsideration-heading"`: h3#decision-reconsideration-heading `Reconsideration {r} is open for official version {n}`; `p#decision-reconsideration-status` `A recorded change reached the topic context that official version {n} was agreed in (Topic v{a}). Official version {n} stays recorded as the past agreement and is not deleted; it is not the current agreement while reconsideration is open.`; h4 `Causes` + `ol#decision-reconsideration-causes`(위 li 형식); `p#decision-reconsideration-closes` `Reconsideration closes only when every related member explicitly agrees again and the decision is officialized as a new official version, or when every related member confirms at Topic v{now} that no change is needed.`; h4 `No change needed`; `p#decision-no-change-tally` `{k} of {m} related members confirmed at Topic v{now} that no change is needed.`(too_few면 `Confirming that no change is needed needs at least two related members.`); `ul#decision-no-change-confirmations`(위 li 형식); 보는 사람 상태 줄: 확인함 `You confirmed at Topic v{now} that no change is needed.` / 비관련 `Only related members can confirm that no change is needed.` / `viewer_may_confirm`이면 `details` summary `Confirm no change needed` 안에 `p#no-change-help` `Confirm only if the causes above do not change the decision, its conditions or its uncertainty. Your reason is visible to every topic member.`, textarea `Why no change is needed`, 버튼 `Confirm no change needed`(처리 중 `disabled`·`Confirming…`). 결과(절 끝): 성공 `p#no-change-status role=status tabindex=-1` `No change needed recorded. Reconsideration {r} stays open until every related member confirms.` / `No change needed recorded. Reconsideration {r} is closed: every related member confirmed that no change is needed.`(focus 이동); 실패 `p#no-change-error role=alert`: Conflict 문구면 `Not recorded: the topic or the reconsideration changed. Reload the decision and try again.`, 서버 Display 문구는 그대로, `not found` → `Topic unavailable`, 전송·그 밖 `Outcome unknown. Reload the decision before trying again.`
  - S-08 Officialization 영역(`#decision-official-status` 뒤): `NotCurrent`면 `p#decision-official-not-current` `Official version {n} is no longer the current agreement: the topic changed after Topic v{a} without a change that opens reconsideration. It stays the official content.`; 열린 재논의가 없고 `reconsideration`이 닫힌 것이면 `p#decision-reconsideration-closed` `Reconsideration {r} closed at Topic v{c}: every related member confirmed that no change is needed.` / `Reconsideration {r} closed when the decision was officialized again as official version {m}.`; 미리보기 `OfficializeControls`(버튼이 보일 때, 열린 재논의가 있으면 `officialize-not-verification` 뒤) `p#officialize-closes-reconsideration` `Officializing closes reconsideration {r}. Official version {n} then stays as a past official version.`
  - S-02 공식 뷰(`OfficialRecords`): `h3#official-current-heading`은 열림이면 `Official version {n} (under reconsideration)`, 그 밖 기존 `Official version {n} (current)`. 5.1 `p#official-topic-fact`는 제거하고 그 자리에: 열림 → `p#official-reconsideration` `This is the past agreement, recorded at Topic v{a}. Reconsideration {r} opened at Topic v{t} after a recorded change; the official content stays recorded and is not deleted. A new agreement becomes official only when every related member agrees again and it is officialized.`; `NotCurrent` → `p#official-not-current`(S-08과 같은 문장). 현재 기록의 `closed_reconsideration`이 있으면 `p#official-new-agreement` `New agreement: officialized at Topic v{t} after reconsideration {r} of official version {p}.`; 현재 기록의 마지막 닫힘이 변경 없음이면 `p#official-no-change` `Reconsideration {r} closed at Topic v{c}: every related member confirmed that no change is needed.` 5.1 `p#official-wording-fact`는 그대로(결정 8). 과거 li(`#official-version-{p}`)는 기존 첫 줄을 그대로 두고, 대체한 기록의 `closed_reconsideration`이 있으면 `p` `Reconsidered after a recorded change (reconsideration {r}); replaced by official version {m} at Topic v{t}.`를 더한다. 재논의가 하나라도 있으면 `section aria-labelledby="official-reconsiderations-heading"` h3#official-reconsiderations-heading `Reconsiderations` + `ReconsiderationRecords { prefix: "official" }`.
  - S-09(5.7 `ImpactReview`): 각 `li#impact-change-v{t}-official-{n}` 안에 `p#impact-change-v{t}-official-{n}-reconsideration` `This change opened reconsideration {r}.` / `Reconsideration {r} was already open; this change was added to its causes.`; `ol#impact-changes` 뒤 `section#impact-reconsideration aria-labelledby="impact-reconsideration-heading"` h2 `Reconsideration` + `ReconsiderationRecords { prefix: "impact" }` + S-02 `#decision`로 가는 링크 `Open decision and consensus (S-08)`(5.7 링크 형식).
- 실시간: S-08·공식 뷰는 기존 live 목록(`Topic`·`Agreement`)으로 다시 읽는다(재논의 이벤트 = `Agreement`, 열림 batch = `Topic`도). S-09 live 목록에 `Agreement`가 없으면 더한다(5.7 debounce 그대로). 새 ChangeKind·새 refetch 없음.
- 명령 재시도: 확인 폼은 같은 `(reconsideration, topic_version, 이유)`면 성공 전까지 같은 command id(1.10 `retry` 패턴); 성공·Conflict 뒤 다시 읽기.
- AI(AD-5·AD-10): 재논의·확인은 `ContextAssembler` 입력·`EvidenceUsed`·S-04 항목이 아니다. AI 주체는 확인하지 못한다. 5.6 명료화 요청은 재논의 중에도 가능하고 재논의를 열거나 닫지 않는다(5.6 계약).
- 세 backend(memory·PG·Turso)는 새 이벤트의 귀속·자동 열림·확인·닫힘·멱등·conflict에서 같은 결과를 내며 공용 conformance로 고정한다. README S-08·공식 뷰·S-09 절과 e2e 목록·수를 갱신한다.

**Never:**

- 원인 없는 사안 버전 변경으로 재논의를 열거나, 원인 있는 변경을 commit하면서 열림을 다른 commit으로 미루거나(열림은 언제나 원인과 같은 batch), 읽을 때 열림을 계산해 저장된 상태를 대신하지 않는다.
- 공식 기록·과거 공식 버전·`DecisionOfficialized`를 지우거나 바꾸지 않는다. decision stream·표명 stream·사안 stream에 재논의 사실을 쓰지 않는다. 재논의로 정렬·표명·주장 상태·실행 상태를 만들거나 바꾸지 않는다(정지는 5.9).
- 침묵·미확인·관련 구성원 제거·1명 확인·사안 소유자 단독 확인을 "변경 없음"으로 간주하지 않는다. 이전 사안 버전 확인을 현재 버전에 다시 세지 않는다.
- 사안 전체 guard(`TopicSnapshotGuard`)를 새로 더하지 않는다. 새 ChangeKind·migration·projection 열·port 메서드·CLI 명령·읽기 서버 함수를 만들지 않는다. `#[allow(clippy::...)]`를 새로 붙이지 않는다.
- 재논의 DTO·DOM·접근성 이름·SSE·오류 문구·attention에 구성원·계정·이벤트·결정·공식 기록·content UUID를 담지 않는다. 보는 사람이 볼 수 없는 자료의 제목·존재를 원인 문장으로 드러내지 않는다(`context_reason` 판정 그대로). 비구성원 응답을 없는 사안과 구별 가능하게 만들지 않는다.
- 기존 golden hex·이벤트 바이트·멱등 digest·`consensus`·5.1 공식화 판정 규칙·5.3 실행 규칙·5.4 전제 판정을 바꾸지 않는다(공식 stream expected를 `official.version`으로 바꾸는 것만 예외).
- 이 엔트리 밖: 실행 정지·판단 요청(5.9), 참여 범위 이의와 그 원인 종류(5.10), 결정별·전제 사슬별 무효화 정밀도(deferred), 공식화 취소, 재논의 수동 열기·수동 닫기, 사안 안 여러 결정, 5.8 이전 ledger의 소급 열림.

## I/O & Edge-Case Matrix

| Scenario | Input / State | Expected Output / Behavior | Error Handling |
|----------|--------------|---------------------------|----------------|
| 자료 개정 열림 | 공식 v1(Topic v{a}), Topic members 자료 개정 | 같은 batch: 원천·`TopicContextAdvanced`·정렬 무효화·`ReconsiderationOpened{1, official 1, agreed a, topic a+1, causes[MaterialRevised]}`, expected에 공식 stream; S-08·공식 뷰·S-09 재논의, 관련 구성원 attention | 없음 |
| 다른 원인 | 철회·접근 상실·Accepted 정정·불변 조건 개정·5.4 전제 검토 | 각각 같은 batch에서 열림(원인 kind 그대로) | 없음 |
| 겹치는 원인 | 5.4 사슬 인용 자료 개정(사안 +2) | 열림 1개, `topic_version` = s1+2, `causes` 2개(자료·PremiseChanged) | 없음 |
| 이미 열림 | 열린 재논의 중 다른 원인 | 새 재논의 이벤트 0, 공식 stream expected만 선언, 원인 목록에 `Added while open` | 없음 |
| 공식 없음 | 공식 기록 없는 사안의 원인 | 재논의 이벤트 0, 공식 stream expected 0 | 없음 |
| 원인 없음 | 핵심 질문·구성원 추가/관련/제거·목적 개정·새 불변 조건 | 재논의 없음, `NotCurrent` 표시(S-08·공식 뷰), attention 없음 | 없음 |
| Only-me | Only-me 자료 개정·철회 | 사안 버전·공식 상태 그대로 | 없음 |
| 다른 사안 | 사안 A 원인 | 사안 B 공식 내용·상태 그대로 | 없음 |
| 재공식화 | 열림 중 전원 재정렬·Agree·공식화 | 공식 v2 현재(`New agreement…`), v1 과거(`Reconsidered…`), 재논의 1 `reofficialized`; batch는 `DecisionOfficialized` 1개 | 없음 |
| 변경 없음 확인 | 관련 2명 중 1명 확인 | `NoChangeConfirmed`, tally 1/2, 열림 유지 | 없음 |
| 공동 닫힘 | 두 번째 관련 구성원 확인 | 같은 batch `NoChangeConfirmed`+`ReconsiderationClosed`, 공식 v1 `(current)`, `agreed_topic_version` = 그 버전, `official-no-change` | 없음 |
| 확인 뒤 변경 | 1명 확인 뒤 새 원인(또는 원인 없는 변경) | 이전 확인 `does not count`, tally 0/2 | 없음 |
| 관련 1명 | 관련 구성원 1명뿐 | 확인 기록, 닫힘 없음, `needs at least two` | 없음 |
| 중복 확인 | 같은 사람·같은 버전 두 번째(다른 command) | 쓰기 0 | Invalid(AlreadyConfirmed 문구) |
| 비관련 확인 | 비관련 구성원 | 쓰기 0 | Invalid("Only related members can confirm that no change is needed.") |
| 열림 없음 | 열린 재논의 없이 확인 | 쓰기 0 | Invalid("There is no open reconsideration to confirm.") |
| 버전 경합 | 확인 판단 뒤 사안 전진 / 다른 확인·공식화 commit | 쓰기 0 | Conflict |
| 반응 경합 | 원인 명령 판단 뒤 공식화 commit | 원인 commit 없음, 재시도에서 열림 | Conflict |
| 재시도 | 같은 command·같은 요청 | 첫 receipt replay | 없음 |
| replay 권한 | 확인 뒤 관련 해제·제거된 사람의 재시도 | replay 없음 | Invalid / NotFound |
| 비구성원 | 비구성원·없는 사안·파싱 불가 id | 같은 응답, 쓰기 0 | NotFound("not found") |
| AI 주체 | non-Human 확인 | 읽기·쓰기 0 | Invalid("Only a person can confirm that no change is needed.") |
| 입력 | 빈 이유·제어문자·1001자 | 쓰기 0 | Invalid(각 문구) |
| 숨은 원인 | 보는 사람이 볼 수 없는 자료가 원천(테스트 주입) | 원인 줄 `GENERIC_REASON`, 제목·id 없음 | 없음 |
| 옛 데이터 | 기존 ledger·golden, 5.8 이전 원인 | 그대로 decode, 재논의 없음(소급 없음), wire 키 그대로(Current) | 없음 |

</intent-contract>

## Code Map

- `crates/domain/src/agreement/reconsideration.rs`(새) -- 이벤트 3종·`NoChangeConfirmation`·`ReconsiderationEvent`(`topic_id()`·`reconsideration()`)·canonical, `ReconsiderationState`·`ReconsiderationRecord`·`Closure`·`AgreedOfficial`·`evolve`, `OpenReconsideration`·`decide_open_reconsideration`, `ConfirmNoChange`·`decide_confirm_no_change`, `NoChangeTally`·`no_change_tally`, `ReconsiderationError`·Display
- `crates/domain/src/agreement.rs` -- `pub mod reconsideration;`(5.4의 `pub mod premise;` 옆), `OfficialState.version`, `evolve_official`의 version 증가
- `crates/domain/src/lib.rs` -- `DomainEvent::Reconsideration(agreement::reconsideration::ReconsiderationEvent)`, canonical arm `"Reconsideration"`
- `crates/domain/src/access.rs` -- `notification_topic`·`notification_decision` arm, 알림 표 테스트
- exhaustive no-op -- `crates/domain/src/{comment.rs, artifact/mod.rs, constitution/mod.rs, substrate/mod.rs}`, `crates/domain/tests/round_opened_golden.rs`, `crates/application/src/projections/{artifact.rs, comment.rs, comment_thread.rs}`, `crates/application/src/services/{anchoring.rs, round_opening.rs(2곳)}`, `crates/adapters/src/{pg,turso}/topic_store.rs` projection match, 그 밖 `cargo check`가 찾는 match
- `crates/domain/tests/reconsideration.rs`(새), `crates/domain/tests/golden/agreement_reconsideration_opened.canonical.hex`·`agreement_no_change_confirmed.canonical.hex`·`agreement_reconsideration_closed.canonical.hex`(새 3개)
- `crates/application/src/ports/persistence.rs` -- `workbench_topic_of` → `Some(e.topic_id())`
- `crates/application/src/testkit/commit_memory.rs` -- `belongs`에 `Reconsideration(event) => event.topic_id() == topic_id`(`_ =>` fallback이라 컴파일 비강제; conformance가 고정)
- `crates/application/src/services/reconsideration.rs`(새), `services/mod.rs`, `lib.rs` re-export(이벤트·상태·`fold_reconsiderations`·`confirm_no_change_needed`·`ReconsiderationPorts`·`ConfirmNoChangeRequest`·`NoChangeReceipt`·`ReconsiderationView` 등)
- `crates/application/src/services/workbench.rs` -- 반응 블록의 `react` 호출·expected·이벤트 순서
- `crates/application/src/services/official.rs` -- 공식화 expected `official.version`, `OfficialContent.agreement`·`reconsiderations`, `OfficialRecord.closed_reconsideration`, wire 사상, 5.4 `premise_changes` wire 사상 제거
- `crates/application/src/services/execution.rs`(5.3) -- 등록 expected `official.version`
- `crates/application/src/services/agreement.rs` -- `OfficialStatusWire.agreement`, S-08 상세 읽기의 `reconsideration`
- `crates/application/src/services/impact.rs`(5.7) -- `ImpactOfficialWire.reconsideration`, `ImpactReviewWire.reconsiderations`(같은 snapshot)
- `crates/application/src/services/context_reason.rs` -- 무변경 예상(`causes_since`·`reasons` 재사용, 가시성 `pub(crate)` 그대로); 필요하면 가시성만
- `crates/application/src/services/attention/{items.rs, mod.rs}` -- `reconsideration_item`, 호출 추가, 빈 `TopicAgreementWire` literal `reconsideration: None`
- `crates/application/src/testkit/conformance/persistence.rs` -- 새 시나리오 `decision_reconsideration`(5.7까지의 마지막 시나리오 뒤)
- `crates/adapters/src/event_wire.rs`·`ledger_codec.rs` -- 이름 `"Reconsideration"`·payload serde·decode arm; `legacy_identity.rs` 점검만; `crates/adapters/tests/event_wire.rs` round-trip·arm별 payload 키
- `crates/wire/src/agreement.rs`, `crates/wire/src/impact.rs`(5.7), `crates/wire/tests/envelope_round_trip.rs` -- DTO, 새 필드, 키 집합·생략 바이트
- `crates/web/src/reconsideration.rs`(새), `crates/web/src/lib.rs` -- 서버 함수, `ReconsiderationRecords`, S-08 `ReconsiderationPanel`·확인 폼, 렌더 테스트
- `crates/web/src/agreement.rs` -- 패널 배치, `decision-official-not-current`·`decision-reconsideration-closed`, `OfficializeControls`의 `officialize-closes-reconsideration`
- `crates/web/src/official.rs` -- 제목 상태, `official-topic-fact` 제거·대체 줄, 새 합의/과거 줄, 재논의 절, 5.4 전제 변경 DOM 제거, 렌더 테스트 갱신
- `crates/web/src/impact.rs`(5.7) -- 행별 재논의 줄, `section#impact-reconsideration`, live 목록 `Agreement` 확인
- 테스트 -- `crates/application/tests/reconsideration.rs`(새), `crates/application/tests/{officialization.rs, execution*.rs, premise_links.rs, impact*.rs, attention.rs, notifications.rs}`(영향 갱신), `crates/server/tests/reconsideration_access.rs`(새), `crates/server/tests/{officialization_access.rs, topic_agreement_access.rs}`(키 집합), `crates/server/src/sse/tests.rs`
- `e2e/reconsideration.spec.ts`(새), `e2e/support.ts`(helper), `e2e/playwright.config.ts` testMatch(`existing`), 영향받는 기존 spec(`officialization.spec.ts` 시나리오 3 끝, `premise-links.spec.ts` 시나리오 2, 그 밖 아래 grep 결과), `README.md`

## Tasks & Acceptance

**Execution:**

- [ ] domain -- 이벤트·canonical·`DomainEvent` 변형과 모든 exhaustive 목록, `OfficialState.version`, `evolve`·결정 함수·tally·오류, 알림 arm; 결정 표 테스트(`crates/domain/tests/reconsideration.rs`): 열림(공식 없음·이미 열림·빈 causes → None, 번호 1/2, `agreed_topic_version` = 기록 버전 / 변경 없음 닫힘 버전, `topic_version <= agreed` → Conflict), `evolve`(재공식화로 `Reofficialized`·`agreed` 갱신, 번호 불연속·열림 중 열림·닫힘 없는 확인 → `OutOfOrder`, 다른 이벤트 무시, `OfficialState.version` = 두 종류 이벤트 수·`records` 불변), 확인 7단계 순서(비관련·버전·열림 없음·번호·중복·ref 0), 닫힘(관련 2명 전원 → `Closed` 구성원 순서·id, 관련 1명 닫힘 없음, 제거된 사람의 확인 제외, 이전 버전 확인 제외); golden 새 3개(열림: causes 2개; 확인; 닫힘: 확인 2개), 기존 golden 무변경
- [ ] application·persistence -- `reconsideration.rs`(fold·`react`·명령·읽기 view), workbench 반응 연결, official·execution expected `official.version`, agreement·official·impact 읽기, attention 항목, memory `belongs`, re-export; conformance `decision_reconsideration`(owner·`second_principal`, PG 계정 FK: 사안·구성원·관련 2명·Topic members 자료 M·`DecisionProposed`·두 Agree를 raw batch → `officialize_decision` → `handle_workbench` M 개정 → 공식 stream `load_events` = [Officialized, Opened] 필드 전부·`causation_id`·batch 순서, `workbench_topic_of` Some → M 두 번째 개정: 공식 stream 그대로 → 두 확인(두 번째 batch에 Closed) → 세 번째 개정: Opened 2 → `officialize_decision`(새 사안 버전, 전원 재표명 raw) 성공(공식 stream expected = 버전) → 같은 확인 command replay·이벤트 수 불변 → s1 고정 wrapping reader로 원인 판단 뒤 공식화 commit → 원인 `Conflict`·이벤트 0 → `fail_next_commit_at` 각 단계 rollback; transcript가 세 backend 같음)
- [ ] tests(application `reconsideration.rs`, memory) -- I/O 표 전 행; 원인 6종 각각(자료 개정·철회·접근 상실, Accepted 정정, 불변 조건 개정, 5.4 전제 검토)의 batch 고정(이벤트 순서, 공식 stream expected, 기존 expected·`topic_guard` 불변, `topic_version`·`causes`); 원인 없는 6종(핵심 질문, 구성원 승인·관련·제거, 목적 개정, 불변 조건 제안)과 Only-me 개정·RecordClaim·RelateClaim이 공식 stream을 선언·쓰지 않음; "원인 있는 사안 전진을 담은 모든 batch는 공식 기록이 있으면 열림 또는 이미 열린 재논의와 함께 commit된다"를 memory 저장소 전체 이벤트로 검사하는 helper를 각 테스트 끝에 적용; 동시성(`hold_next_commit_at`: 원인 vs 공식화, 확인 vs 확인, 확인 vs 원인); 확인 명령 순서(사람 판정 전 port 호출 0, replay 권한, 비구성원 == 없는 사안); 읽기(원인 문장 = `context_reason` 문장, `opened` 표시, 닫힌 재논의 확인 목록, 이름 `a former member`, UUID 없음, `OfficialAgreementState` 3종); 5.1 `officialization.rs`·5.3 실행 등록이 재논의 뒤에도 성공; attention(관련 구성원 확인 전·후, 재표명 뒤, 비관련 없음, 원인 없는 NotCurrent 없음, 키가 새 원인으로 바뀜); `notifications.rs` -- 재논의 이벤트가 현재 구성원 `agreement`만
- [ ] adapters·server -- `event_wire.rs` round-trip·arm별 payload 키; `sse/tests.rs` `reconsideration_replays_agreement_to_current_members_only`(resume(0) → 구성원 `agreement`, 한 명 제거 뒤 replay에 없음, 다른 topic sentinel); `reconsideration_access.rs`(관련 A·관련 B·비관련 C·비구성원 D: 미인증 `not found`; D의 확인·S-08/공식 뷰 읽기 == 무작위 사안 응답; C 확인 `Only related members can confirm that no change is needed.`·쓰기 0; A·B 확인 → 결과 키 `closed, cursor, reconsideration`; A·B·C의 공식 뷰 JSON이 `read_at_micros` 외 같고 `reconsiderations` 키 집합 고정; 응답 UUID ∈ {topic id}(5.4 claim id 허용); 표명 이유(Holder)·정렬 문자열 없음); `topic_agreement_access.rs`·`officialization_access.rs` -- 공식 없음·Current면 기존 키 집합 그대로
- [ ] wire·web -- DTO·필드; `ReconsiderationRecords`(prefix 3종), S-08 패널·폼·결과·Officialization 줄·미리보기 줄, 공식 뷰 제목·대체 줄·과거 줄·재논의 절(5.1 `official-topic-fact` 테스트를 새 줄 테스트로 교체, 5.4 전제 변경 DOM 테스트 제거), S-09 행 줄·절; 렌더 테스트: 상태 3종·원인 opened/added·확인 counts·too_few·비관련/확인함/폼, NotCurrent, 새 합의/과거 줄, `article` 없음, status/alert 기본 부재, 같은 S-02 페이지 id 중복 없음
- [ ] e2e·README -- 아래 Verification spec 3개, 영향받는 기존 spec 갱신(먼저 `e2e/`에서 공식화 뒤 원인 있는 변경을 하는 spec을 grep: `ReviseMaterial`·`WithdrawMaterial`·`ReportMaterialAccessLost`·`ResolveObjection`·`ReviseInvariant`·전제 `ReviewClaim` + `officialize`/`Official version`), `e2e/support.ts` helper(`reconsiderationPanel(page)`, `confirmNoChange(page, reason)`, `officialTopic`(5.3 helper가 있으면 재사용)), config 등록, README

**Acceptance Criteria:**

- Given 공식 버전 1이 있는 사안, when 관련 구성원이 아닌 사람을 포함한 누군가 Topic members 자료를 개정하면, then 같은 commit에서 재논의 1이 열리고 세 구성원의 S-08·공식 뷰가 새로고침 없이 `Reconsideration 1 is open for official version 1`·`Official version 1 (under reconsideration)`과 원인 문장을 보이며 공식 v1 문구·조건·불확실성은 그대로 보이고, 관련 구성원 두 명에게만 attention 항목이 간다.
- Given 열린 재논의, when 관련 구성원 전원이 다시 정렬·동의해 공식화하면, then 공식 버전 2가 `(current)`이고 `New agreement…`로, 공식 버전 1은 과거 공식 버전에 `Reconsidered after a recorded change (reconsideration 1)…`로 구분되며 재논의 1은 `closed by official version 2`다.
- Given 열린 재논의, when 관련 구성원 두 명이 현재 사안 버전에서 각각 "변경 없음"을 확인하면, then 두 번째 확인 commit에서 닫히고 공식 버전 1이 다시 `(current)`이며 확인 이유·주체가 보인다; 한 명만 확인하거나 확인 뒤 사안이 바뀌면 열린 채다.
- Given 공식 버전이 있는 사안, when 핵심 질문을 추가하면, then 재논의는 열리지 않고 `… is no longer the current agreement …` 줄만 보이며 attention 항목이 없다.
- Given 두 사안의 공식 내용, when 한 사안에 원인 있는 변경이 생기면, then 다른 사안의 공식 뷰·S-08·S-09는 그대로다.
- Given memory·PG·Turso, when conformance를 돌리면, then `decision_reconsideration`이 같은 transcript다.
- Given 기존 golden과 ledger 바이트, when 테스트를 돌리면, then 그대로이고 새 golden 3개만 더해지며 공식 없는 사안과 원인 없는 사안의 기존 e2e(`consensus`·`stale`·`withdrawal`·`objection`·`s07-reasons`·`private-revision`·`ai-stale`·`attention-list`·`kf2-demo`·`execution-records`·`wording-refinement`·`wording-clarification`·`impact-review`)가 무변경 통과하고, 공식화 뒤 원인 있는 변경을 단정하던 spec(`officialization`·`premise-links` 등)은 이 엔트리의 문구로 갱신되어 통과한다.
- Given PG·Turso compose, when 등록된 e2e 전체를 돌리면, then 모두 통과한다(5.7 반영 뒤 수 +1 spec·+3 test).

## Implementation Notes

- 구현 기준은 승인된 기본값 13개와 `f3091bfeffedb8ddd044ee4064214e49bbe45544`이다. `<intent-contract>`와 `status: in-progress`는 그대로 보존했다. 커밋·스테이징은 하지 않았다.
- 도메인: 공식 stream의 nested `Reconsideration` 이벤트 3종, canonical 인코딩, 열림/확인/공동 닫힘 결정, 재공식화에 의한 fold 닫힘, 현재 버전 확인 tally를 구현했다. 기존 `OfficialState.version`을 재사용하여 재논의 이벤트도 stream 버전에 포함한다. 새 golden은 `agreement_reconsideration_opened`, `agreement_no_change_confirmed`, `agreement_reconsideration_closed` 세 파일뿐이며 기존 golden diff는 없다.
- 원자 반응: 현재 port/request-struct 방식의 `handle_workbench_inner` 반응 경로에 `services::reconsideration::react`를 연결했다. 실제 batch의 불변 조건 개정 및 `TopicContextAdvanced.cause`를 순서대로 수집하고, 사안 stream 이벤트 수로 commit 뒤 버전을 구한다. 정렬 무효화·산출물 영향·5.4 전제 전진 뒤에 열림을 붙인다. 원인이 있으면 공식 기록이 없어도 공식 stream expected 0을 선언하고, 원인이 없으면 helper를 호출하지 않는다. `expected`는 처음부터 `Vec<ExpectedStreamVersion>`이므로 5.9는 호출부 변경 없이 실행 stream 반응을 확장할 수 있다.
- 확인 명령: 사람/이유 검증 → command guard → 단일 snapshot → 구성원/관련 권한 → replay 순서를 지켰다. 사안·공식 stream expected만 선언하고 별도 topic guard는 추가하지 않았다. 확인 이유와 마지막 확인의 공동 닫힘을 같은 batch에 저장하며, 이전 사안 버전 확인은 현재 tally에서 제외한다.
- 읽기·전달: 동일 snapshot에서 S-08 상세, 공식 뷰, S-09, attention을 구성한다. 원인 문장은 실제 `context_reason::causes_since`의 전제 변경 인수와 기존 권한 검증을 그대로 사용한다. 기존 `OfficialRecord.premise_changes`는 application 계약으로 남기고 wire/DOM에서는 재논의 원인 목록으로 교체했다. S-09의 기존 `#impact-change-v{t}-official-{o}-reconsideration`, `section#impact-reconsideration`과 `ImpactOfficialWire.reconsideration`을 사용했다. 알림은 기존 `Agreement`이며 본문/식별자를 추가하지 않았다.
- 웹: S-08의 안정적인 상위 컴포넌트가 확인 요청과 비동기 작업을 소유한다. 마지막 확인으로 폼이 사라지거나 live 반영/Reload가 일어나도 unknown-outcome 요청을 보존하고, 폼 밖 복구 버튼이 정확히 같은 요청을 재전송한다. 관련 브라우저 회귀는 응답을 실제로 받은 뒤 abort하고 Reload 후에도 동일 요청으로 복구함을 검증한다. 공식 뷰·S-09는 읽기 전용이다.
- 테스트: 도메인 결정표와 새 golden 3개, application 재논의 21개 테스트(원인 6종 및 중첩, 비원인, 권한/replay, 경쟁, attention, 알림, 전체 batch 불변식), 공용 `decision_reconsideration` conformance(rollback 및 경쟁 포함), wire 고정 키/생략, adapter codec/legacy identity, 서버 접근/SSE, 웹 렌더·controller 테스트를 추가했다. README 및 등록 수는 37 spec / `existing` 36 / stack당 94 test로 갱신했다.
- 검증 로그 디렉터리: `/tmp/ideapot-story58-01a19f05-verification/`. 최종 Cargo 실행은 `CARGO_TARGET_DIR=/mnt/build/cargo-magicpot`, `RUSTC_WRAPPER=/mnt/build/bin/sccache`, `SCCACHE_DIR=/mnt/build/sccache-magicpot`를 사용하고 `RUST_LOG`를 제거했다. 초기 Eval subprocess에 이 세 환경변수가 전달되지 않는 점을 발견하여 정확한 지정값을 복구한 뒤 아래 Cargo 검증을 모두 다시 수행했다. 초기 application 실패는 공식 기록 순번과 stream 이벤트 수를 혼동한 기존 테스트 helper, 서버 실패 두 건은 자기 자신의 Holder 이유 가시성과 합성 SSE stream 버전 gap을 잘못 가정한 신규 fixture 문제였으며 fixture를 수정했다.

| 최종 검증 명령 | 결과 / 실행 시간 | 로그 |
|---|---|---|
| `cargo check --workspace --all-targets --features ideapot-adapters/pg,ideapot-adapters/turso` | exit 0 / 33.23초 | `policy-workspace-check.log` |
| `cargo fmt --all`, `cargo fmt --check` | exit 0 / 최종 check 1.26초 | `fmt-final.log`, `policy-fmt-check.log` |
| `cargo test -p ideapot-domain` | exit 0 / 355 passed / 7.70초 | `policy-domain-tests.log` |
| `cargo test -p ideapot-wire` | exit 0 / 94 passed / 5.94초 | `policy-wire-tests.log` |
| `cargo test -p ideapot-application` | exit 0 / 645 passed / 55.83초 | `policy-application-tests.log` |
| `cargo test -p ideapot-adapters --test event_wire` | exit 0 / 14.04초 | `policy-adapter-event-wire.log` |
| `cargo test -p ideapot-adapters --lib legacy_identity` | exit 0 / 1.38초 | `policy-adapter-legacy-identity.log` |
| `cargo test -p ideapot-web --features server` | exit 0 / 217 passed / 60.95초 | `policy-web-server-tests.log` |
| `cargo test -p ideapot-server --features test-kit --test reconsideration_access --test officialization_access --test topic_agreement_access --test impact_review_access` | exit 0 / 403.86초 | `policy-server-access-tests.log` |
| `cargo test -p ideapot-server --features test-kit --lib sse::tests` | exit 0 / 25 passed / 10.67초 | `policy-server-sse-tests.log` |
| `DATABASE_URL=postgres://postgres:postgres@127.0.0.1:55434/postgres cargo test -p ideapot-adapters --features pg --test pg_persistence_conformance -- --ignored` | exit 0 / 129.85초 | `policy-pg-conformance.log` |
| `cargo test -p ideapot-adapters --features turso --test turso_persistence_conformance` | exit 0 / 7 passed / 78.73초 | `policy-turso-conformance.log` |
| `cargo clippy --workspace --all-targets --features ideapot-adapters/pg,ideapot-adapters/turso -- -D warnings` | exit 0 / 33.70초 | `policy-workspace-clippy.log` |
| `cargo clippy -p ideapot-web --features web --target wasm32-unknown-unknown -- -D warnings` | exit 0 / 11.09초 | `policy-wasm-clippy.log` |

- PG compose는 실행 전용 프로젝트 `ideapot-story58-01a19f05-pg`에서 `docker compose --project-name ideapot-story58-01a19f05-pg --profile e2e build app-e2e seed rustfs-init playwright` 한 번으로 빌드했다(exit 0, 549.93초, `compose-image-build.log`). 이후 각 spec을 **별도 invocation**으로 `docker compose --project-name ideapot-story58-01a19f05-pg --profile e2e run --rm playwright /bin/sh -ec "npm ci --no-audit --no-fund && npx playwright test <spec>.spec.ts --project=existing --reporter=list"` 실행했다. 아래 15회 모두 exit 0이며 총 38개 테스트가 통과했다. 테스트 후 이 실행의 프로젝트만 `down --volumes`로 정리했다(exit 0, 11.72초).

| spec (`e2e-<spec>.log`) | passed | invocation 전체 시간 / Playwright 시간 |
|---|---:|---|
| reconsideration | 3 | 48.77초 / 36.7초 |
| officialization | 3 | 29.80초 / 22.5초 |
| premise-links | 3 | 30.38초 / 25.4초 |
| wording-refinement | 3 | 27.04초 / 22.6초 |
| consensus | 3 | 17.21초 / 12.5초 |
| impact-review | 3 | 36.26초 / 32.6초 |
| attention-list | 3 | 31.58초 / 28.1초 |
| execution-records | 3 | 37.89초 / 34.4초 |
| s07-reasons | 3 | 8.16초 / 4.9초 |
| ai-stale | 4 | 22.34초 / 19.1초 |
| private-revision | 1 | 8.14초 / 4.9초 |
| invariant-impact | 1 | 15.76초 / 12.1초 |
| topic-workbench | 1 | 15.80초 / 12.2초 |
| objection | 3 | 24.39초 / 20.2초 |
| withdrawal | 1 | 23.19초 / 16.4초 |

- 미실행/제약: 요청 범위인 targeted PG compose만 실행했으며 PG·Turso의 등록된 전체 e2e 94개씩은 실행하지 않았다. `cargo deny check licenses bans`는 호스트에 cargo-deny가 없어 exit 101(`license-policy.log`); 새 의존성은 추가하지 않았고 `NOTICE` baseline diff 검사는 exit 0(`notice-diff.log`)이다. 기존 golden baseline diff는 비어 있고 새 golden 파일 세 개만 추가되었다.


## Plan Change Log

- 기존 구현 확인: `OfficialState.version`과 공식화/실행 등록의 `official.version` expected는 이미 구현되어 있어 중복 필드를 추가하거나 기존 digest/공식화 batch를 변경하지 않았다. 현재 workbench의 port/request 구조 및 5.4 premise 반응을 유지했다.
- 5.9 확장 계약에 따라 `ReconsiderationReaction.expected`를 처음부터 Vec로 구현했다. 기존 계획의 단일 expected 표기는 frozen 본문을 수정하지 않고 이 로그로 보완한다. 공유 확인 조회는 `ReconsiderationRecord::confirmation_at`으로 모아 domain tally·읽기·attention이 같은 판정을 재사용한다.
- Added lessons 우선 적용: unknown-outcome 안내를 단순 Reload 지시가 아닌 폼 외부의 명시적 동일 요청 복구 버튼으로 구현했다. 성공/실패 결과 줄도 닫힘으로 사라지는 section 밖에 두었다. 공용 기록 컴포넌트에는 무효화된 확인의 현재 사안 버전 문구를 위해 `topic_version` prop을 추가했다.
- 기존 e2e 문구/shape 갱신 목록:
  - `officialization.spec.ts` 시나리오 1·2 및 시나리오 3 초반: 제거된 `official-topic-fact`의 부재 검사를 새 상태 줄 두 개의 부재 검사로 교체했다. 시나리오 3 마지막 fence 개정 뒤에는 공식 v2 제목을 `(under reconsideration)`, 사실 줄을 `official-reconsideration`으로 교체했다. v2/v1 본문과 행동은 그대로다.
  - `premise-links.spec.ts` 시나리오 2: `(current)`와 `official-premise-status`/`official-premise-changes`를 재논의 제목 및 자료·전제 원인 두 줄로 교체했다. 마지막 fence 뒤에는 추가 원인 한 줄과 재논의 1개를 검사한다. 명령과 fence는 그대로다.
  - `impact-review.spec.ts` 시나리오 1·2: 새 선택 키 `reconsiderations`와 `official.reconsideration`의 정확한 shape 및 열림 연결을 기대값에 추가했다. 공유 읽기 비교에서는 원래 보는 사람마다 다른 확인 가능/확인 완료 플래그만 정규화하고 별도로 검사한다. 새 S-09 section에 같은 이름의 링크가 생겨 기존 링크 선택자를 `#impact-current` 안으로 한정했다.
- whole-page text 안정화는 기존 `settledTopicText`에 재논의 원인·tally 대기를 더하는 방식으로 처리했다. `ai-stale`, `private-revision`, `invariant-impact`, `topic-workbench`, `consensus`의 실제 targeted e2e도 모두 통과했다.
- 서버의 공식 뷰 “같은 읽기”는 의도적으로 보는 사람별인 `viewer_may_confirm`·`viewer_confirmed`만 정규화한 뒤 비교하고 두 플래그를 따로 검증한다. 기존 S-08에서는 Holder 이유의 작성자 본인 가시성을 유지한다(공식 뷰에는 해당 이유가 없다). 새 확인 요청의 unknown key 거부는 기존 공식화 요청의 보수적 규칙을 재사용했다.


## Review Triage Log

## Design Notes

- **핵심 설계 질문 — 열림을 어디에 두나(결정 1):** (a) 원인 batch에 `ReconsiderationOpened`를 붙인다 vs (b) 읽을 때 공식 기록·원인 있는 전진에서 열림을 계산하고 닫힘만 저장한다. 비교:
  - commit 지점: 원인 있는 사안 전진(`TopicContextAdvanced` cause Some, `TopicInvariantRevised`)을 만드는 production 코드는 지금 `handle_workbench_inner`의 반응 블록 **한 곳**뿐이다(grep: `decide_advance_context` 호출 1곳, 5.4 전제 원인도 같은 블록). (a)의 추가 지점은 이 한 곳 + 5.10의 수용 batch이며 둘 다 같은 helper `react`를 부른다. (b)도 5.9가 "같은 batch에서 정지"를 하려면 같은 두 지점에서 열림 여부를 계산해야 하므로 commit 지점 수는 같고, 줄어드는 것은 이벤트 1종뿐이다.
  - AD-3·AD-6: 교차 모듈 반응 표는 "입력 수정·철회·접근 상실(source) → 영향 합의·공식 내용 재검토(agreement)", "합의 재논의(agreement) → 실행 정지(execution)"다. (a)는 agreement가 자기 stream에 사실을 남기고 execution(5.9)이 그 사실을 소비한다. (b)는 저장된 agreement 사실이 없어 execution이 agreement 상태를 스스로 추론해야 하고 정지 이벤트가 가리킬 재논의 정체성이 없다.
  - 결정성: (b)의 계산 입력인 원인 carrier 검증(`context_reason::valid_cause`)은 **보는 사람에 따라 다르다**(자료 가시성). 열림 여부가 보는 사람마다 달라질 수 있고, "변경 없음" 닫힘이 어느 재논의를 닫는지 번호를 정할 수 없다. (a)는 열림을 commit 시점에 한 번 판정해 모든 사람이 같은 기록을 본다.
  - 기존 계약: 5.1("재논의 열림·닫힘 이벤트는 같은 공식 stream"), 5.3("5.8 재논의 이벤트가 같은 stream에 쌓이므로 등록과 재논의가 경합하면 하나만 commit"), 5.4(`PremiseReaction`로 "같은 batch에서 재논의를 연다"), 엔트리 9("8의 재논의 열림을 같은 batch에서 소비")가 모두 (a)를 전제한다.
  - golden·체크리스트: (a)는 nested 변형 하나(arm 3개)라 exhaustive 목록에 arm 1개씩이고 새 golden 3개다. (b)는 닫힘 이벤트만이라 golden 1–2개지만 위 결함이 남는다.
  - PG advisory lock: 둘 다 추가 snapshot 0. (a)는 원인 batch에 expected 1개(공식 stream)를 더할 뿐이고, 그 stream의 writer(공식화·확인·열림)와만 경합한다.
  - replay·멱등: (a)의 열림은 원인 명령의 멱등 receipt 안에 있어 재시도가 두 번 열지 않고, 공식 stream expected가 두 원인 commit의 동시 열림을 하나로 직렬화한다. (b)는 저장 상태가 없어 replay 문제는 없지만 위 결정성 문제가 있다.
  - 결론: (a). commit 지점을 helper 하나로 묶어 최소화하고, 열림·5.9 정지·5.10 원인이 한 batch로 원자적이다.
- **공식 stream expected를 원인 batch가 언제나 선언하는 이유:** 원인 명령 s1에 공식 기록이 없고 판단과 commit 사이에 공식화가 commit되면, 원인 commit이 공식 기록 뒤의 원인인데도 열림이 빠진다(공식화는 사안 stream을 쓰지 않아 사안 stream expected로는 못 잡는다; 공식화의 `All` guard는 반대 방향만 막는다). 공식 stream을 s1 버전(없으면 0)으로 선언하면 이 경합은 `Conflict` → 재시도에서 열림으로 끝난다. 이미 열린 경우도 같다(판단 뒤 닫힘이 끼면 열림이 빠지므로). 원인 없는 명령은 선언하지 않는다.
- **guard 분석(AD-2 부록, 4.9·5.1·5.3·5.4 교훈):** 사안 전체 guard를 더하지 않는다. 열림 판단 입력 = 공식 기록·재논의 상태(공식 stream)와 사안 버전(사안 stream, 모든 workbench 명령이 이미 선언). 확인 명령 입력 = 관련 집합·사안 버전(사안 stream)과 재논의·확인(공식 stream); 다른 구성원의 정렬·표명·자료 등록·실행 쓰기는 확인과 충돌하지 않는다. 남는 충돌은 같은 사안의 공식 stream writer(공식화·다른 확인·원인 반응)와 사안 stream writer와의 수 ms 경합이며 모두 재시도 가능한 `Conflict`(내용·주체 비노출)다. 5.3 실행 등록은 이미 공식 stream을 선언하므로 열림과 직렬화된다(정지 범위 판정은 5.9).
- **재공식화 닫힘을 이벤트로 쓰지 않는 이유(결정 3·6):** 공식화와 재논의는 같은 공식 stream이라 `DecisionOfficialized`가 열린 재논의 뒤에 오면 fold가 결정적으로 닫는다(stream 순서 = 의미). 닫힘 이벤트를 공식화 batch에 더하면 5.1의 "batch는 `DecisionOfficialized` 하나" 계약·테스트·conformance transcript를 바꿔야 하고 얻는 정보가 없다. 5.1 공식화에서 바뀌는 것은 공식 stream expected를 `official.version`으로 계산하는 한 줄이다.
- **열린 중의 추가 원인(결정 4):** 재논의 중 원인은 사안 stream(`TopicContextAdvanced`·`TopicInvariantRevised`)에 이미 원인과 함께 기록되므로 공식 stream에 또 쓰지 않는다(공식 stream 경합 증가 없음). 원인 목록은 `causes_since(agreed_topic_version)`로 읽고 열림 이벤트의 `causes`로 "Opened"/"Added while open"을 나눈다. 새 원인은 사안 버전을 바꿔 그 전 확인을 자동으로 세지 않게 한다(현재 사안 버전 규칙).
- **"변경 없음" 닫힘을 이벤트로 기록하는 이유:** 읽을 때 "현재 관련 구성원 전원이 확인"으로 계산하면 구성원 제거가 소급해 닫음을 만든다(5.3 결정 7과 같은 교훈). 마지막 확인 commit이 사안·공식 stream expected 아래 그 시점 관련 구성원과 확인 id를 담아 `ReconsiderationClosed`로 고정한다. 닫힘은 `agreed_topic_version`을 그 버전으로 올려, 이후 원인 없는 변경만 있으면 "현재 합의 아님", 원인 있는 변경이면 새 재논의다.
- **"현재 합의 아님"의 뜻(S-08 현재 합의 의미):** 1.10·5.1에서 표명은 그 사안 버전에서만 센다(`consensus`). 공식 기록의 합의는 `agreed_topic_version`의 것이므로 사안이 그 뒤로 전진하면 그 합의는 현재 합의가 아니다. 원인 없는 전진은 공식 내용·실행에 아무 상태 변화를 만들지 않고 표시만 하며, 현재 합의로 되돌리는 길은 현재 버전 재공식화(5.1 "재공식화(맥락)")다. 재논의가 열려 있으면 그 상태가 이 표시를 대신한다. 불변식: 열린 재논의가 없고 `facts.version > agreed_topic_version`이면 그 사이 전진은 모두 원인 없는 것이다(5.8 이후 ledger; 5.8 이전 원인은 소급하지 않으므로 같은 문장으로 보이며 문장은 "reconsideration을 여는 변경 없이"라고만 말한다 — 남는 위험).
- **누가 무엇을 보나(존재·개수·타이밍 oracle 점검):** 재논의는 팀 수준 기록이고 공식 내용과 같은 가시성(현재 구성원 전원, 관련 여부 무관; 비구성원 `not found`)이다. 원인 문장은 기존 `context_reason`이 보는 사람 권한으로 만들어 볼 수 없는 자료는 `GENERIC_REASON`이다. Only-me 변경은 원인이 아니어서 열림 시각으로 숨은 활동이 새지 않는다. 확인 이유는 모든 현재 구성원에게 보인다(폼이 미리 말함, 결정 9). 이름은 현재 구성원 handle 또는 `a former member`. attention 항목은 관련 구성원에게만 가지만 재논의 자체는 모두에게 보이므로 항목 유무가 새 사실을 드러내지 않는다.
- **exhaustive-match·새 이벤트 체크리스트(`DomainEvent::Reconsideration`):** domain canonical arm + golden **새 파일 3개만**(기존 hex 재생성 금지, `regen_or_assert`는 새 파일에만); `agreement::evolve`·`evolve_statement`·5.4 `PremiseGraph`·5.3 `execution::evolve`는 `_ =>`라 무변경(확인); `evolve_official` version; `access.rs` `notification_topic`·`notification_decision`; no-op arm(`comment.rs`·`artifact/mod.rs`·`constitution/mod.rs`·`substrate/mod.rs`·`round_opened_golden.rs`·application projections 3·`anchoring.rs`·`round_opening.rs` 2곳·그 밖 컴파일러가 찾는 곳); `workbench_topic_of` Some; `event_wire.rs` 이름·payload; `ledger_codec.rs` decode arm(`ideapot_application::ReconsiderationEvent` re-export); PG/Turso `topic_store.rs` projection match no-op(귀속은 공용 `workbench_topic_of`); testkit `commit_memory.rs` `belongs` arm(컴파일 비강제); conformance `decision_reconsideration`; `legacy_identity.rs` 점검만(UUID 이후 도입); 알림 결정 `N::Agreement`; SSE 매핑 무변경. struct literal(`OfficialStatusWire`·`OfficialContentWire`·`OfficialRecordWire`·`TopicAgreementWire`·`ImpactOfficialWire`·`ImpactReviewWire`·`OfficialContent`·`OfficialRecord`)은 `cargo check --workspace --all-targets --features ideapot-adapters/pg,ideapot-adapters/turso`로 찾는다.
- **e2e 주의(이전 리뷰 교훈):** 문구는 컴포넌트와 1:1로 대조하고 `exact` 접근 이름으로 찾는다. 확인 폼은 닫힌 `<details>`라 `form(decisionPanel(page), "Confirm no change needed")`. CLI 원인 변경 뒤에는 `expectTopicVersionOf`로 각 패널 버전을 기다리고, 열림 단정은 `read_official_content_reflected`·`read_topic_agreement_reflected` 응답을 기다린 뒤 한다. "없음" 단정(재논의 0·attention 0·폼 0·다른 사안 무변화)은 같은 화면의 양성 대조 뒤에 한다. attention은 `attentionRead`로 settled 읽기를 기다린다. 확인 이유를 입력한 페이지에서 그 문자열을 누출 검사하지 않는다. `article`을 쓰지 않는다. 응답 처리기 `response.json().catch(() => null)`. 모든 page `page.setDefaultTimeout(15_000)`(support `signIn`).
- **프라이버시 리뷰 체크리스트:** (1) 재논의 DTO·DOM·접근성 이름·SSE·attention에 topic id(·5.4 claim id) 외 UUID가 없는가 (2) 원인 문장이 `context_reason` 권한 판정을 거치는가, 볼 수 없는 자료면 generic인가 (3) Only-me 변경이 열림·문장을 만들지 않는가 (4) 비구성원·없는 사안·파싱 불가 id가 같은 `not found`인가 (5) 사람 판정이 모든 읽기보다 먼저인가 (6) replay가 구성원·관련 판정 뒤인가 (7) 제거된 사람이 `a former member`인가 (8) 알림이 내용 없이 현재 구성원에게만, replay 때 재판정되는가 (9) 확인 이유의 제어문자를 거부하는가 (10) 표명 이유(Holder)·정렬·AI 내용이 재논의 경로에 없는가 (11) `Conflict`가 원인 주체·종류를 말하지 않는가 (12) e2e 누출 검사가 자기 입력을 찾지 않는가.
- **성능(PG advisory lock: projection 읽기마다 전역 lock):** 원인 명령 = 기존 snapshot 1회 + 순수 fold + expected 1개 추가(읽기 증가 0). 확인 명령 = snapshot 1회 + commit(guard 없음). S-08 상세 읽기·공식 뷰·S-09 = 추가 snapshot 0, 본문 get = 재논의 원인 문장당 ≤3 + 확인 이유당 1(재논의가 있을 때만). attention = 추가 snapshot·본문 0(s0 fold). 새 live 종류·refetch 없음; 열림 batch 하나는 이미 있던 `topic` 알림에 `agreement` 하나를 더해 S-08·공식 뷰가 debounce 안에서 한 번씩 다시 읽는다.
- **다른 엔트리와의 계약:** 5.1 — 공식화 판정·batch 모양 불변, expected만 `official.version`; 사실 줄 `official-topic-fact`를 대체. 5.3 — 등록 expected `official.version`; `ExecutionRegistered.official_event_id`와 `ReconsiderationOpened.official_event_id`가 같은 참조점. 5.4 — `PremiseChanged` 원인은 다른 원인과 똑같이 `react`에 넘긴다(기본값 T에서 `PremiseReaction.official_version`은 열림 판정에 쓰지 않음, 대안 P에서만); `official-premise-status`·`OfficialRecordWire.premise_changes`를 재논의 원인 목록으로 대체. 5.5 — 재공식화 경로는 5.5 편집기·개정을 그대로 쓴다; S-08 재논의 절은 `#wording-change` 앞. 5.6 — 재논의와 무관. 5.7 — 위 S-09 이름 그대로, 행 join은 원인 event id(application 안). 5.9 — `react`가 반환하는 `opened`(번호·`official_version`·`official_event_id`)를 같은 함수 안에서 소비해 실행 정지 이벤트·실행 stream expected를 같은 반환값에 더한다(호출부 무변경); 재논의 중 새 실행 등록의 처리(거부 또는 등록 즉시 정지)와 닫힘 뒤 재개 규칙은 5.9가 정한다; `ReconsiderationState::open()`·`fold_reconsiderations`를 쓴다. 5.10 — 수용 batch에서 새 원인 종류(5.10이 `ChangeCauseKind`와 `context_reason` 문장을 더함)로 `react`를 부른다; 그 원인은 사안 stream `TopicContextAdvanced`가 아니므로 5.10이 원인 목록 조립에 그 종류를 더한다. 5.12 — 아래 e2e helper. epic 7 — `OfficialContent.agreement`·`reconsiderations`(id 포함 lineage).
- **이 엔트리에 없는 것:** 실행 정지·판단 요청(5.9), 참여 범위 이의(5.10), 결정별·전제별 정밀도, 재논의 수동 열기·닫기·취소, "변경 필요" 표명 종류(이견은 S-08 Dissent·개정으로), 확인 철회, 5.8 이전 ledger 소급 열림, 공식화 취소, CLI 명령, 재논의의 AI 맥락 조립, 사안 안 여러 결정.
- **남는 위험:** 사안 전체 기준(T)이라 결정과 무관한 Topic members 자료 개정도 재논의를 연다(사용자 결정의 사안당 결정 하나·정밀도 deferred와 같은 결; "변경 없음" 확인이 빠른 닫힘 길이다). 공식 stream 경합 창에서 원인 명령이 재시도 가능한 `Conflict`를 받을 수 있다. 원인 하나에 C4·`understanding_outdated`·D6·재논의 항목이 함께 생겨 attention이 늘어난다. 5.8 이전 원인으로 이미 맥락이 바뀐 공식 기록은 재논의 없이 "현재 합의 아님"으로 보인다.

## Verification

**Commands:** (`set -o pipefail`, run-owned 로그, `unset RUST_LOG`, `RUST_BACKTRACE=1`, 컨테이너에서 물려받은 `CARGO_TARGET_DIR`·`RUSTC_WRAPPER`·`SCCACHE_DIR`, cargo는 한 번에 하나)
- `cargo check --workspace --all-targets --features ideapot-adapters/pg,ideapot-adapters/turso` -- expected: exit 0(match·literal 누락 없음)
- `cargo fmt --check`; `cargo clippy --workspace --all-targets --features ideapot-adapters/pg,ideapot-adapters/turso -- -D warnings` -- expected: exit 0, 새 `#[allow(clippy::...)]` 0건
- `cargo test -p ideapot-domain`, `-p ideapot-wire`, `-p ideapot-application`, `-p ideapot-adapters --test event_wire`, `-p ideapot-web --features server`, `-p ideapot-server --features test-kit --test reconsideration_access --test officialization_access --test topic_agreement_access` + SSE 테스트 -- expected: exit 0(기존 golden 무변경, 새 golden 3개 통과)
- PG conformance(`DATABASE_URL=… cargo test -p ideapot-adapters --features pg --test pg_persistence_conformance -- --ignored`)·Turso conformance -- expected: exit 0(`decision_reconsideration` 세 backend 같은 transcript, 기존 `decision_officialization` 그대로)
- `cargo clippy -p ideapot-web --features web --target wasm32-unknown-unknown -- -D warnings` -- expected: exit 0
- RustFS가 있는 PG·Turso compose e2e -- expected: 등록된 전체 통과. 수는 조건부다: 5.6 계획 기준 35 spec·stack당 88 test → 5.7이 끝난 수에 이 엔트리 새 spec 1개·test 3개(5.7이 +1 spec·+3 test로 끝나면 37 spec·`existing` 36·stack당 94 test). README의 spec 수·`existing` 수·목록을 그에 맞춘다. 새 `e2e/reconsideration.spec.ts`(계정 `tracer_owner` 사안 소유자·관련, `tracer_observer` 관련, `tracer_consultant` 구성원·비관련; `TRACER_CONSULTANT_PASSWORD` 필요; 각 시나리오 자체 사안·`test.setTimeout(240_000)`; 공통 = `seedTopic` + CLI `--as tracer_owner` Topic members 자료 `Pilot log {unique}` → 소유자 `Add key question` → 두 관련 구성원 `checkUnderstanding` → 소유자 `Propose decision wording`(`Adopt a written-decision pilot {unique}`) → 두 사람 `Agree` → 관찰자 공식화(official 1, Topic v{a})):
  1. 원인 열림·추가 원인·재공식화(과거/새 합의): 컨설턴트 SSE probe → CLI `ReviseMaterial`(`Pilot log` v2, 이유 `Log corrected {unique}`) → 세 화면 `expectTopicVersionOf` a+1 → 세 화면 공식 뷰 `#official-current-heading` `Official version 1 (under reconsideration)`, `#official-reconsideration` 문장, `#official-reconsiderations > li` 1개 `data-reconsideration-state="open"`, 원인 li `Opened reconsideration — Topic v{a+1}: No longer current: “Pilot log {unique}” changed from v1 to v2 at Topic v{a+1}. Reason: Log corrected {unique}.`, 공식 v1 문구 그대로; S-08 `#decision-reconsideration-heading` `Reconsideration 1 is open for official version 1`; 컨설턴트 probe에 `agreement`·`topic`; `attentionRead`로 소유자·관찰자에 reason `Official version 1 is under reconsideration after a recorded change.` 1개, 컨설턴트에는 없음(양성: 컨설턴트 공식 뷰 재논의 줄 보임) → CLI 두 번째 `ReviseMaterial`(v3) → li 여전히 1개, 원인 li 2개(두 번째 `Added while open — …`) → 두 사람 `checkUnderstanding`·`Agree`(Topic v{a+2}) → 미리보기 `#officialize-closes-reconsideration` `Officializing closes reconsideration 1. Official version 1 then stays as a past official version.` → 소유자 공식화 → 세 화면 `Official version 2 (current)`, `#official-new-agreement` `New agreement: officialized at Topic v{a+2} after reconsideration 1 of official version 1.`, `#official-version-1` 기존 첫 줄과 `Reconsidered after a recorded change (reconsideration 1); replaced by official version 2 at Topic v{a+2}.`·v1 문구, 재논의 li `data-reconsideration-state="reofficialized"` `Reconsideration 1 of official version 1 — closed by official version 2 at Topic v{a+2}`, S-08 `#decision-reconsideration` 0(양성: `#decision-reconsideration-closed` `Reconsideration 1 closed when the decision was officialized again as official version 2.`), attention 항목 사라짐; 응답 텍스트 UUID 정규식은 topic id 외 0.
  2. 원인 없는 "현재 합의 아님"과 공동 "변경 없음": 소유자 `Add key question`(두 번째) → `expectTopicVersionOf` a+1 → 세 화면 `#official-not-current` `Official version 1 is no longer the current agreement: the topic changed after Topic v{a} without a change that opens reconsideration. It stays the official content.`와 `#decision-official-not-current` 같은 문장, 제목 `(current)`, `#official-reconsideration` 0·`#decision-reconsideration` 0, 소유자 attention에 재논의 reason 0(양성: 같은 읽기에 `statement_not_current` 계열 항목 보임) → CLI `ReportMaterialAccessLost`(`Pilot log`) → a+2 → 재논의 1 열림 → 소유자 `Confirm no change needed`(이유 `The log is mirrored elsewhere {unique}`; 요청 body 키 정확히 `request.{command_id, reason, reconsideration, topic_id, topic_version}`, 값 = 1·a+2; body를 잡아 둔다) → `#no-change-status` `No change needed recorded. Reconsideration 1 stays open until every related member confirms.`, 세 화면 `#decision-no-change-tally` `1 of 2 related members confirmed at Topic v{a+2} that no change is needed.` → 컨설턴트 화면 `Only related members can confirm that no change is needed.`·`Confirm no change needed` disclosure 0(양성: tally 보임) → 잡아 둔 body를 새 command id로 컨설턴트 `replay` → 실패 텍스트 `Only related members can confirm that no change is needed.` → 관찰자 확인 → `No change needed recorded. Reconsideration 1 is closed: every related member confirmed that no change is needed.`, 세 화면 제목 `Official version 1 (current)`, `#official-no-change` `Reconsideration 1 closed at Topic v{a+2}: every related member confirmed that no change is needed.`, li `no_change_needed`와 두 확인 li(`tracer_owner: The log is mirrored elsewhere {unique} · Topic v{a+2} · … UTC` — 이 단정은 소유자 외 화면에서), `#official-not-current` 0 → 잡아 둔 소유자 요청을 새 command id로 `replay` → `There is no open reconsideration to confirm.`
  3. 다른 사안 무변화·확인 무효화: 사안 A·B 둘 다 공통 흐름(공식 1) → CLI A의 `ReviseMaterial` → A 세 화면 재논의 열림(양성) 뒤 B 공식 뷰 `Official version 1 (current)`·재논의 절 0·S-08 `#decision-reconsideration` 0·`read_official_content_reflected` JSON에 `agreement`·`reconsiderations` 키 없음 → A 소유자 확인(1 of 2) → CLI A의 두 번째 `ReviseMaterial` → A `#decision-no-change-tally` `0 of 2 …at Topic v{a+2}…`, 소유자 확인 li 끝 ` — does not count at Topic v{a+2}`, 재논의 li 1개 그대로 → B 그대로.
- 영향받는 기존 spec -- expected: `officialization.spec.ts` 시나리오 3 마지막 블록(공식 v2 뒤 fence `ReviseMaterial`)은 `#official-topic-fact` 대신 `Official version 2 (under reconsideration)`·`#official-reconsideration`·공식 v2·v1 내용 그대로로 갱신; `premise-links.spec.ts` 시나리오 2의 `official-premise-status`·`official-premise-changes` 단정은 재논의 원인 li(자료 문장과 전제 문장 둘 다)로 갱신; 그 밖 grep으로 찾은 spec도 같은 원칙(행동·fence는 그대로, 문구만 이 엔트리 것으로). 갱신은 Plan Change Log에 파일·시나리오별로 적는다.
- 라이선스 deny와 NOTICE diff -- expected: exit 0(새 의존성 없음)
- `git diff --stat <baseline> -- crates/domain/tests/golden/` -- expected: 새 파일 3개만, 수정 없음

**Manual checks (if no CLI):**
- 원인 명령 batch를 테스트 출력으로 열어 이벤트 순서(원천 → 사안 전진(들) → 정렬 무효화 → 산출물 영향 → `ReconsiderationOpened`)와 expected 목록이 기존 + 공식 stream 하나이고 `topic_guard`가 기존값인지 확인한다.
- 공식 기록이 없는 사안과 원인 없는 변경만 있는 사안의 S-08·공식 뷰 JSON이 이 엔트리 전과 같은 키 집합인지 확인한다.

## Plan Checkpoint — 설계 요약과 사용자 승인이 필요한 결정

**설계 요약:** agreement 모듈이 5.1 공식 stream에 nested 이벤트 `Reconsideration`(`ReconsiderationOpened`·`NoChangeConfirmed`·`ReconsiderationClosed`)을 쌓는다. 원인 있는 사안 맥락 변경(자료 개정·철회·접근 상실, 이의 정정, 불변 조건 개정, 5.4 전제 변경, 5.10 수용)을 commit하는 batch는 helper `reconsideration::react`를 거쳐, 현재 공식 기록이 있고 열린 재논의가 없으면 같은 batch에 `ReconsiderationOpened`(원인 목록·공식 버전·합의 버전·열림 버전)를 붙이고 공식 stream expected를 언제나 선언한다(현재 commit 지점은 workbench 반응 블록 하나; 5.9 정지는 이 helper 안에, 5.10은 두 번째 호출자). 재논의 중 추가 원인은 사안 stream 기록으로 목록에 합류한다. 재논의는 새 공식화(fold로 닫힘, 5.1 batch 불변)나 현재 사안 버전에서 관련 구성원(2명 이상) 전원의 이유 있는 "변경 없음" 확인(마지막 확인 batch의 `ReconsiderationClosed`)으로만 닫힌다. 원인 없는 변경은 이벤트 없이 "현재 합의 아님" 표시만 한다. S-08은 재논의 절·확인 폼·현재 합의 아님 줄을, 공식 뷰는 `(under reconsideration)`·과거/새 합의 줄·재논의 이력을, S-09는 변경 행의 재논의 표시와 재논의 절을 같은 snapshot에서 보이고, 관련 구성원에게 attention 항목이 간다. 사안 전체 guard·새 snapshot·ChangeKind·migration은 없고, 공식 stream expected는 이제 stream 버전(`OfficialState.version`)이다.

**사용자 승인이 필요한 결정** (기본값 먼저; 승인 없으면 기본값으로 진행):

1. 열림 위치 — 기본값: (a) 원인 batch에 `ReconsiderationOpened`를 저장(helper 하나, 원인 batch는 공식 stream expected 선언). 대안: (b) 읽을 때 계산하고 닫힘만 저장(보는 사람마다 다를 수 있음, 5.9가 agreement 상태를 추론, 5.1·5.3·5.4 계약 변경).
2. "닿음" 범위 — 기본값: T, 현재 공식 기록이 있으면 사안의 모든 원인 있는 맥락 변경(사안당 결정 하나, 정밀도 deferred). 대안: P, 5.4 전제 사슬이 공식 기록 문구에 닿는 변경과 5.10 수용만(이 경우 불변 조건 개정·사슬 밖 자료 변경은 재논의를 열지 않아 엔트리 원인 목록과 어긋남).
3. 이벤트 형태 — 기본값: nested `DomainEvent::Reconsideration` 3종을 공식 stream에, 재공식화 닫힘은 이벤트 없이 fold. 대안: top-level 변형 3개 / 공식화 batch에 닫힘 이벤트 추가(5.1 batch·conformance 변경).
4. 열린 중 추가 원인 — 기본값: 새 이벤트 없이 사안 stream 원인으로 목록 합류, 재논의 하나 유지. 대안: 원인마다 `ReconsiderationCauseAdded` 이벤트(공식 stream 경합 증가).
5. "변경 없음" 닫힘 — 기본값: 현재 관련 구성원 전원(2명 이상)이 현재 사안 버전에서 각자 이유(1–1000자)를 붙여 확인, 마지막 확인 batch가 닫음, 사안 버전이 바뀌면 이전 확인은 세지 않음, 소유자 추가 권한 없음. 대안: 소유자 + 관련 구성원 / 이유 없음 / 1명이어도 닫힘.
6. 재공식화 닫힘 — 기본값: 열린 중 성립한 모든 새 공식화(5.1 규칙 그대로)가 닫음. 대안: 공식화 요청이 재논의 번호를 명시해야 닫음.
7. 원인 없는 변경 — 기본값: S-08·공식 뷰의 "현재 합의 아님" 줄만, attention·이벤트·정지 없음. 대안: 관련 구성원에게 attention 항목도.
8. 공식 뷰 표시 — 기본값: 열림이면 제목 `(under reconsideration)`, 5.1 `official-topic-fact`와 5.4 `official-premise-status`를 재논의/현재 합의 아님 줄로 대체, 5.1 `official-wording-fact`(S-08 새 문구 논의)는 유지. 대안: 두 5.1 사실 줄 모두 대체 / 제목 `(current)` 유지.
9. 확인 이유 가시성 — 기본값: 모든 현재 사안 구성원(폼이 미리 알림). 대안: 관련 구성원만.
10. attention — 기본값: `reconsideration_open`, `DissentAndPremises`(High, 전달 설정으로 늦출 수 없음), 현재 관련 구성원이 현재 버전에서 확인하거나 현재 문구에 다시 표명할 때까지. 대안: `ChangesAffectingMe` / 모든 구성원.
11. 확인 위치 — 기본값: S-08 재논의 절의 폼, 공식 뷰·S-09는 읽기 전용. 대안: S-09에 폼.
12. S-08 상세 — 기본값: `TopicAgreementWire.reconsideration`(원인 문장·확인 이유)은 S-08 서버 함수 상세 읽기에서만, attention은 s0 fold(본문 읽기 0). 대안: 모든 agreement 읽기에 싣기(attention 본문 get 증가).
13. 옛 데이터 — 기본값: 5.8 이전 원인에 소급 열림 없음(같은 "현재 합의 아님" 줄). 대안: 읽을 때 "재논의 기록 이전의 원인 있는 변경" 표시 추가.

deferred-work 항목은 더하지 않는다(결정별·전제별 정밀도는 "사안 안 여러 결정과 결정별 무효화 정밀도"로 이미 기록되어 있고, 위 대안은 승인 대상이며 실제 미룸이 아니다).

## Auto Run Result

- 결과: built. 2026-11-03.
- 게이트(전부 통과): fmt, clippy(+s3/extract), workspace_test 1554 passed, local_blob, s3_blob, extraction, pg_ignored, conformance(memory/PG/Turso), xtask_verify, wasm_build, wasm_clippy, license, e2e_pg 94 passed, e2e_turso 94 passed.
- 리뷰: gpt-6.1-sol 리뷰어 1회, 결함 0건(원인 반영 단일 경로 확인, 공식 stream 기대 버전 경쟁 양방향 확인, 변경된 기존 assertion이 약해지지 않음 확인).
- 새 이벤트 3종(`Reconsideration`)과 golden 3개(기존 golden 변경 없음), 마이그레이션·의존성 없음.
- 환경 메모: 구현 에이전트의 Eval 하위 프로세스가 build-cache 환경 변수를 상속하지 못해 저장소 루트에 48 GB `target/`(gitignore됨)이 생긴 것을 발견했다. 규칙 파일에 하드 가드를 추가했고 `target/` 삭제는 사용자 확인 대기.
