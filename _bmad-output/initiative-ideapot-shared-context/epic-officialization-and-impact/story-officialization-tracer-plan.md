---
title: '공식화 tracer: 합의된 결정을 공식 내용으로 기록하고 공식 뷰에서 읽기'
type: 'feature'
ticket: '1'
created: '2026-11-01'
status: 'built'
baseline_revision: '0da27d75c1463e9376032a7365d78a42a2260081'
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
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/architecture-ideapot-shared-context/architecture-ideapot-shared-context.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-team-demo/story-s-08-plan.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-team-demo/story-untitled-11-plan.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-backend-parity/story-topic-scoped-commit-guard-ad-2-plan.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-facilitation-depth/story-individualized-questions-plan.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-facilitation-depth/story-attention-list-plan.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md'
warnings: ['oversized']
deferred: []
---

<intent-contract>

## Intent

**Problem:** 1.10 S-08은 관련 구성원 전원의 명시 동의(`agreement::consensus` = `Consensus`)를 계산하고 "Preview official content"로 비공식 미리보기까지만 보이며, S-02 "Official view"는 고정 문구 "No official content yet"뿐이다(CAP-4 범위 note: 공식 내용 읽기는 이 에픽 몫). 합의가 성립해도 그것을 공식 내용으로 기록하는 명령·이벤트가 없어 팀은 "어떤 합의와 맥락에서 나온 공식 내용인가"(CAP-22)를 확인할 수 없고, AD-6이 요구하는 "팀 합의·공식 내용"의 기록 지점과 epic 7(산출물)·5.3(실행 항목)·5.7(S-09)·5.8(재논의)이 붙을 공식 버전 정체성도 없다.

**Approach:** agreement 모듈에 사람 명령 `officialize_decision`과 새 top-level 이벤트 `DomainEvent::DecisionOfficialized`를 더한다. 이벤트는 사안마다 하나인 새 **공식 기록 stream**(`agreement::official_stream_id(topic_id)`, decision stream과 별개)에 쌓이고, 결정 id·문구 버전·사안 맥락 버전·현재 문구의 문구/조건/불확실성 `ContentRef`(복사 없이 합의된 그 ref)·그 시점 관련 구성원과 각자의 동의 표명 id·실행자를 담는다. 명령은 현재 관련 구성원(사람)이면 누구나(제품 오너 = 사안 소유자에게 특별 권한 없음) 낼 수 있고, 현재 문구 버전·현재 사안 버전에서 관련 구성원 전원의 명시 Agree가 있을 때만(기존 `consensus` 그대로) 사안 범위 `TopicSnapshotGuard`(All)와 topic·decision·공식·동의 표명 stream의 expected version 아래 원자적으로 commit된다. 화면은 S-08 미리보기에 "Officialize decision"과 "Officializing is not verification." 줄을 더하고, S-02 Official view를 서버 반영 읽기(`read_official_content_reflected`)로 바꿔 현재 공식 버전(공식 버전·결정 문구 버전·맥락 버전·문구·조건·불확실성·동의한 구성원·실행자)과 과거 공식 버전, 보는 사람의 S-02 탐색 기록에서 계산한 미해결 이의·반박·조건부 주장으로 가는 경로를 보인다. epic 7·5.3·5.7이 쓸 읽기 함수 `OfficialContentService::official_content`(id·ref·event id 포함 application 타입, 보는 사람 권한 판정 뒤)를 둔다. 주장 검증 상태·이해 정렬·사안 맥락 버전은 바뀌지 않는다.

## Boundaries & Constraints

**Always:**

- 사용자 결정(2026-11-01, 그대로 구현): 제품 오너 = 사안 소유자(`TopicOpened.owner_id`). 합의가 성립하면 **관련 구성원 누구나** 공식화한다(소유자에게 추가 권한·추가 요건 없음; 소유자가 관련 구성원이 아니면 그의 동의는 합의 조건이 아니다). 사안당 결정 하나(기존 `decision_stream_id`). 공식 뷰·미리보기 문구에 "Officializing is not verification"을 둔다. 공식화는 어떤 주장의 검증 상태도 바꾸지 않는다(batch는 `DecisionOfficialized` 하나뿐, `ClaimReviewed`·`TopicContextAdvanced`·`AlignmentInvalidated` 없음).
- 저장(AD-2·AD-3·AD-4·AD-6):
  - stream: `agreement::official_stream_id(topic_id) = Uuid::new_v5(&OFFICIAL_NAMESPACE, topic_id.as_bytes())`(새 고정 namespace 상수, `DECISION_NAMESPACE`와 다른 16바이트). agreement 모듈 소유. decision stream에 쓰지 않는다(그 stream의 버전 = 문구 버전이라는 불변식을 `ReviseDecision`·`RecordDecisionStatement`의 expected version이 쓰고 있다).
  - 이벤트(필드 정확히, canonical은 기존 관례대로 필드 이름순 map, enum arm 이름 `"DecisionOfficialized"`, ledger `event_type` `"DecisionOfficialized"`):
    `DecisionOfficialized { schema_version: u32 /*1*/, official_version: u64, decision_id: Uuid, topic_id: Uuid, wording_version: u64, topic_version: u64, wording: ContentRef, conditions: Option<ContentRef>, uncertainty: Option<ContentRef>, agreements: Vec<OfficialAgreement>, officialized_by: Uuid }`, `OfficialAgreement { member: Uuid, statement_id: Uuid }`(canonical map `member`·`statement_id`). canonical 키 순서: `agreements, conditions, decision_id, official_version, officialized_by, schema_version, topic_id, topic_version, uncertainty, wording, wording_version`.
  - 의미: `official_version` = 그 사안의 공식 기록 순번(1부터, = commit 뒤 공식 stream 버전). `topic_version` = 공식화 시점 사안 stream 버전(맥락 버전). `wording`·`conditions`·`uncertainty` = 그 시점 `DecisionState.current`의 ref 그대로(새 본문 쓰기 0, `content_writes` 빈 목록). `agreements` = 그 시점 관련 구성원 전원(`facts.related`의 `BTreeSet` 순서)과 각자의 현재 문구·현재 사안 버전 최신 Agree 표명의 `statement_id`(= 그 표명 stream id); 따라서 `agreements`의 구성원 집합 == 그 시점 관련 구성원 집합(AD-6 "팀 합의" 기록 지점, 인셉션 결정; 합의 자체는 계속 계산값). `officialized_by` = 실행자.
  - migration·projection 열·새 port 메서드 없음. `workbench_topic_of(DecisionOfficialized(e)) = Some(e.topic_id)`라 공식 stream은 사안 workbench snapshot에 들어오고(PG/Turso `topic_workbench_stream_projection` 최초 귀속, memory는 같은 규칙) 모든 읽기는 기존 `WorkbenchReadPort::workbench_snapshot` 하나로 한다.
- 결정(domain 순수 함수, `crates/domain/src/agreement.rs`):
  - 명령 `OfficializeDecision { decision_id, topic_id, topic_version, wording_version, officialized_by }`, 상태 `OfficialState { records: Vec<DecisionOfficialized> }`(ledger 순, 마지막 = 현재), `pub fn evolve_official(state: &mut OfficialState, event: &DomainEvent)`.
  - `pub fn decide_officialize_decision(topic: &TopicAccessFacts, decision: &DecisionState, official: &OfficialState, statements_in_ledger_order: &[DecisionStatementRecorded], command: OfficializeDecision) -> Result<DecisionOfficialized, AgreementError>` 순서: ① 기존 `require_related`(다른 사안의 결정 id `InvalidDecisionId`, 비구성원·비관련 `NotRelated`, `topic.version != topic_version` `Conflict`) ② 기존 `require_decision`(결정 없음 `NoDecision`, 문구 버전 불일치 `Conflict`) ③ 현재 공식 기록이 같은 `(wording_version, topic_version)`이면 새 `AlreadyOfficial` ④ `consensus(&topic.related, Some(wording_version), topic.version, statements)`가 `Consensus`가 아니면 새 `NotConsensus`(관련 구성원 2명 미만·미표명·Hold·Dissent·이전 사안 버전 표명·이전 문구 표명 모두) ⑤ `official_version = records.len() + 1`(`checked_add`, 넘치면 `Conflict`). 동의 표명 id는 `consensus`와 같은 "구성원별 현재 문구의 마지막 표명" 규칙을 쓰는 private helper로 모으고 `consensus`의 결과·시그니처는 바꾸지 않는다.
  - `AgreementError`에 `NotConsensus`, `AlreadyOfficial` 추가. Display: `NotConsensus` → `Officializing requires explicit agreement from every related member on the current wording at the current topic version.`, `AlreadyOfficial` → `This wording is already official at the current topic version.` 기존 변형·문구 불변.
- 명령(application 새 `crates/application/src/services/official.rs`, 자유 함수, `#[allow(clippy::too_many_arguments)]` 금지 — 4.9 규약대로 묶음 struct):
  - `pub struct OfficializationPorts<'a> { commit: &'a dyn CommitPort, reads: &'a dyn WorkbenchReadPort, ids: &'a dyn IdPort, clock: &'a dyn ClockPort }`, `pub struct OfficializeDecisionRequest { topic_id, command_id, topic_version: u64, wording_version: u64 }`, `pub struct OfficializationReceipt { official_version: u64, cursor: String }`(serde; receipt `result_bytes`는 `{official_version}`이고 cursor는 commit receipt token으로 채움).
  - `pub async fn officialize_decision(ports: &OfficializationPorts<'_>, principal: &Principal, request: OfficializeDecisionRequest) -> Result<OfficializationReceipt, WorkbenchError>` 순서: ① 주체 id 파싱(실패 `NotFound`) ② `principal.actor.kind != ActorKind::Human`이면 `Invalid("Only a person can officialize a decision.")`(어떤 읽기·guard보다 먼저) ③ `acquire_command_guard(key)` ④ s1 = `workbench_snapshot(topic)`(없으면 `NotFound`) ⑤ `AccessService::topic_decision(principal, &s1.access)` 아니면 `NotFound`(비구성원 = 없는 사안과 같은 응답) ⑥ `s1.access.facts.related`에 없으면 `Invalid("Only related members can officialize this decision.")` ⑦ **여기서** `lookup_idempotent` — replay는 ⑤·⑥ 권한 판정을 통과한 뒤에만 receipt를 돌려준다(4.8·4.9 교훈; 관련을 잃은 실행자의 재시도는 ⑥에서 멈춤) ⑧ s1에서 `DecisionState`·`OfficialState`·표명 목록을 접어 `decide_officialize_decision` ⑨ 원자 batch commit ⑩ receipt.
  - 멱등: key `{principal, "OfficializeDecision", topic_id.to_string(), command_id}`, digest SHA-256(`b"decision-officialize-v1"` ‖ topic_id 16B ‖ u64 BE topic_version ‖ u64 BE wording_version). 같은 key·다른 digest는 port의 `Conflict`.
  - 오류 매핑: `Conflict`·`AgreementError::Conflict` → `WorkbenchError::Conflict`(문구 `Context changed since you loaded it; reload to compare`); `NotRelated` → `Invalid("Only related members can officialize this decision.")`; `NoDecision`·`InvalidDecisionId` → `Invalid("There is no decision wording to officialize.")`; `NotConsensus`·`AlreadyOfficial` → 그 Display 문구의 `Invalid`.
  - 원자 batch(AD-2·AD-6, 정확히 이 stream들): expected = topic stream `s1.access.facts.version`(관련 집합·구성원·사안 버전) + decision stream `wording_version`(문구·조건·불확실성 ref) + 공식 stream `official.records.len()`(공식 이력, 쓰는 stream) + `agreements`의 각 `statement_id` stream `1`(AD-6 "포함한 항목의 expected version"; 표명 stream은 단일 이벤트·불변). `topic_guard: Some(TopicSnapshotGuard::for_topic(topic_id, s1.access.authorization_position))`(scope `All`). 이벤트 1개(stream = 공식 stream, header `causation_id`·`correlation_id` = command id, actor = principal, `recorded_at` = clock), `content_writes`·`attachment_writes` 빈 목록. 두 번째 snapshot은 읽지 않는다: guard가 위치 P 이후 사안 귀속 commit(새 표명 stream·정렬·구성원·자료·주장 포함)을 모두 `Conflict`로 만들어 "판단 뒤 commit 전" 창을 원자적으로 닫는다.
- 읽기(application `services/official.rs`, AD-8 보는 사람 권한 판정):
  - `pub struct OfficialContentService { reads: Arc<dyn WorkbenchReadPort>, access: Arc<dyn AccessReadPort>, content: Arc<dyn ContentStorePort>, clock: Arc<dyn ClockPort> }`, `new(reads, access, content, clock)`(`TopicAgreementService`와 같은 모양).
  - **epic 7 소비 함수** `pub async fn official_content(&self, viewer: Uuid, topic_id: Uuid) -> Result<(OfficialContent, LedgerPosition), WorkbenchError>`: s1 = `workbench_snapshot`(없음·`topic_decision` 불허 → `NotFound`) → `evolve_official`·`agreement::evolve`로 접기 → 본문 `ContentStorePort::get`(없으면 `Unavailable`) → 두 번째 확인 `AccessService::topic_access(viewer, topic)`(불허·없음 `NotFound`, `topic_version != s1.access.facts.version`이면 `Conflict`; 기존 agreement 읽기와 같은 재확인) → position = `s1.access.authorization_position`. 반환 `OfficialContent { topic_id, topic_version, current_wording_version: Option<u64>, records: Vec<OfficialRecord> /*최신 먼저; [0]이 현재*/ }`, `OfficialRecord { official_version, event_id, decision_id, wording_version, topic_version, wording_ref, wording: String, conditions_ref: Option<ContentRef>, conditions: Option<String>, uncertainty_ref: Option<ContentRef>, uncertainty: Option<String>, agreements: Vec<OfficialMemberRecord { member_id, statement_id, handle }> /*handle 오름차순*/, officialized_by: OfficialMemberRecord /*statement_id 없음 → Option*/, officialized_at_micros }`. id·ref·event id는 application 타입에만 있고 wire로 나가지 않는다(AD-5 lineage용).
  - 이름 규칙(UUID 비노출): `handle`은 그 id가 **현재 사안 구성원**이고 `snapshot.handles`에 있을 때만 그 handle, 그 밖은 `a former member`(기존 `workbench::handle`의 UUID fallback을 쓰지 않는다).
  - 가시성: 현재 사안 구성원이면 관련 여부와 무관하게 같은 공식 내용을 본다(S-08의 문구·표명 입장·관련 구성원 handle이 이미 모든 구성원에게 보임). 표명 이유(Holder 포함)·이해 정렬·AI 세션은 어떤 공식 읽기에도 없다. 비구성원·없는 사안·파싱 불가 id는 같은 `not found`.
  - `pub async fn read_reflected(&self, viewer, topic_id) -> Result<(OfficialContentWire, LedgerPosition), WorkbenchError>` = `official_content`를 wire로 사상(현재/과거 분리, `read_at_micros` = clock).
  - S-08 상태: `TopicAgreementService::read_reflected`가 같은 s1에서 `evolve_official`로 현재 공식 기록을 접어 `TopicAgreementWire.official: Option<OfficialStatusWire>`를 채운다(추가 port 읽기 0).
- wire(`crates/wire/src/agreement.rs`; 모두 `Serialize/Deserialize`, UUID는 요청의 `command_id`·`topic_id`뿐):
  - 요청 `OfficializeDecisionWire { command_id: Uuid, topic_id: Uuid, topic_version: u64, wording_version: u64 }`, 결과 `OfficializationResultWire { official_version: u64, cursor: String }`.
  - `OfficialStatusWire { official_version, wording_version, topic_version }`; `TopicAgreementWire`에 `#[serde(default, skip_serializing_if = "Option::is_none")] pub official: Option<OfficialStatusWire>`(없으면 기존 키 집합·바이트 그대로).
  - `OfficialContentWire { schema_version: u32 /*1*/, topic_version: u64, read_at_micros: i64, current_wording_version: Option<u64>, current: Option<OfficialRecordWire>, past: Vec<OfficialRecordWire> /*최신 먼저*/ }`(`current`·`current_wording_version`은 없을 때 `null`로 항상 직렬화), `OfficialRecordWire { official_version, wording_version, topic_version, wording: String, conditions: Option<String>, uncertainty: Option<String>, agreed_by: Vec<String> /*handle 오름차순*/, officialized_by: String, officialized_at_micros: i64 }`.
- 서버 함수(새 `crates/web/src/official.rs`, `lib.rs`에 `mod official`): `read_official_content_reflected(topic_id: String, minimum: Option<String>) -> ReflectedReadWire<OfficialContentWire>`(principal 없음·파싱 불가 → `not found`, `crate::live_updates::reflected`), `officialize_decision(request: OfficializeDecisionWire) -> OfficializationResultWire`(principal 없음 `not found`, `WorkbenchError` Display를 그대로 `ServerFnError::new`). 서버 테스트용 비반영 `read_official_content(topic_id)`(cfg server, `read_topic_agreement`와 같은 형태).
- 알림(AD-15, 내용 없음, 새 `ChangeKind` 없음): `notification_topic(DecisionOfficialized(e)) = Some(e.topic_id)`; `notification_decision`은 기존 `DecisionProposed | DecisionRevised | DecisionStatementRecorded` 분기에 합류 → 현재 사안 구성원 `N::Agreement`, 그 밖 `None`. SSE 매핑 `NotificationDecision::Agreement => ChangeKind::Agreement` 그대로, 재전송·실시간 모두 전달 시점 사실로 재판정(제거된 구성원은 replay에서도 받지 않음). `AccessService::notifications`에 port 읽기 추가 없음.
- UI 위치·DOM 규칙: 목록은 `ul/ol/li`, `article` 금지. 새 `role="status"`·`role="alert"`는 사용자 동작의 결과·실패와 기존 패턴의 로딩/읽기 실패에서만. 기존 S-08 문구·버튼·aria(`Preview official content`, `agreement-preview-reason`, 미리보기의 기존 줄 `This preview does not formalize the decision.`·`Agreed by`·`Close preview`)와 S-02 빈 상태 문구는 바꾸지 않는다.
- 정확한 화면 문구(e2e가 그대로 쓴다; `{utc}` = `crate::workbench::utc()`(이미 ` UTC`로 끝남)):
  - S-08 `Officialization` 영역(기존 안내 줄 뒤): `official`이 있으면 `p#decision-official-status` `Official version {n} records decision wording v{w} at Topic v{t}. Read it in the Official view of the topic workbench.`
  - S-08 미리보기(`section aria-label="Official content preview"`, 기존 줄 뒤): (a) 현재 공식 기록이 이 문구·이 사안 버전이면 `This wording is already official as official version {n} at Topic v{t}.`(버튼 없음) (b) 아니고 `viewer_related`이면 `Officializing records this wording, its conditions and uncertainty, Topic v{t} and the members who agreed as the decision's official content.` + `p#officialize-not-verification` `Officializing is not verification. Claims keep their own review states, and unresolved objections and disputes stay open.` + `button#officialize-decision` `Officialize decision`(`aria-describedby="officialize-not-verification"`, 처리 중 `disabled`·텍스트 `Officializing…`) (c) 관련 구성원이 아니면 `Only related members can officialize this decision.`
  - S-08 결과(미리보기 밖, `agreement-preview-reason` 뒤; 미리보기가 무효화돼 닫혀도 보임): 성공 `p#officialization-status role=status tabindex=-1` `Officialized as official version {n}. Read it in the Official view of the topic workbench.`(미리보기를 닫고 focus를 이 줄로); 실패 `p#officialization-error role=alert` — 서버 문구가 Conflict 문구면 `Officialization was not recorded: the topic, the wording or the statements changed. Reload the decision and preview again.`, `NotConsensus` 문구면 `Officialization was not recorded: every related member must explicitly agree on this wording at the current topic version.`, `AlreadyOfficial` 문구면 `This wording is already official at the current topic version.`, 비관련 문구면 `Only related members can officialize this decision.`, `not found`면 `Topic unavailable`, 전송·그 밖 `Outcome unknown: officialization may or may not have been recorded. Officialize again to confirm; the same request is reused.`
  - S-02 Official view(새 컴포넌트 `crate::official::OfficialContent`가 `workbench.rs`의 고정 section을 대체): `section data-component="official-content" data-hydrated aria-labelledby="official-content-heading"`, 안에 `div data-reflected-cursor`와 버튼 `Reload official content`.
    - 공식 기록 없음: h2#official-content-heading `No official content yet` + `Officialization requires decision consent in S-08. Switching views does not publish or commit content.`(기존 두 줄 그대로).
    - 있음: h2 `Official content` + `Official content records what every related member explicitly agreed to. Switching views does not publish or commit content.`; h3#official-current-heading `Official version {n} (current)`; `Decision wording v{w} · Topic v{t}`; 문구(`whitespace-pre-wrap`); h4 `Conditions` + 본문 또는 `None stated`; h4 `Uncertainty` + 본문 또는 `None stated`; h4 `Agreed by` + `ul#official-agreed-by` li handle; `Officialized by {handle} · {utc}`; `p#official-not-verification` `Officializing is not verification. Claims keep their own review states, and unresolved objections and disputes stay open.`; 사안 버전이 다르면 `p#official-topic-fact` `Officialized at Topic v{t}. The topic is now at Topic v{now}.`; 현재 문구 버전이 다르면 `p#official-wording-fact` `Decision wording v{cw} is being discussed in S-08. The official content is still decision wording v{w}.`; 링크 `a href="#decision"` `Open decision and consensus (S-08)`.
    - 미해결 지점(`section aria-labelledby="official-open-points-heading"`, h3 `Unresolved points in this topic`, `These stay open after officialization; officializing does not resolve or verify them.`, 없으면 `None recorded.`, `ul#official-open-points` li `data-point-kind`): `objection` = 상태가 `Reviewing`/`Unresolved`인 이의마다 `Objection by {raised_by} to “{claim}” — under review|unresolved`; `dispute` = `Disputes` 관계마다 `“{claim}” disputes “{related claim}” — unresolved`; `conditional` = 상태가 `Conditional assumption`·`If premise`·`Uncertainty`인 주장마다 `{state}: “{claim}”`. 각 li에 링크 `Open in exploration view`(`href="#claim-{claim_id}"`, 클릭 시 기존 `detail_request`에 `claim-{claim_id}`를 넣어 탐색 뷰로 전환·스크롤; partial-perspective 경로와 같음). 계산은 web 순수 함수 `official::open_points(&TopicWorkbenchWire)`가 **보는 사람의 이미 받은 S-02 workbench payload**에서 한다(새 서버 읽기 없음).
    - 과거(`section aria-labelledby="official-past-heading"`, 있을 때만, h3 `Past official versions`, `ol#official-past-versions` li `id="official-version-{n}"`): `Official version {n} · Decision wording v{w} · Topic v{t} — replaced by official version {m}`, 문구, `Conditions: {…|None stated}`, `Uncertainty: {…|None stated}`, `Agreed by: {a, b}`, `Officialized by {handle} · {utc}`.
    - 로딩 `p role=status` `Loading official content…`; 읽기 실패 `p role=alert` `Official content could not be loaded.` + 버튼 `Retry official content`; `not found` `p role=alert` `Topic unavailable`.
- 실시간: `OfficialContent`는 `use_minimum(Some(topic), &[ChangeKind::Topic, ChangeKind::Agreement])`로 다시 읽고, 미해결 지점은 부모 S-02의 기존 live 목록(`Topic, Material, Claim, Share`)으로 갱신된다. S-08은 기존 목록 그대로. 공식 뷰는 "Official view"가 눌린 동안만 mount된다.
- 명령 재시도: S-08 버튼은 같은 `(topic_version, wording_version)`이면 성공 전까지 같은 command id를 쓴다(1.10 `retry` 패턴). 미리보기가 무효화되면(기존 `PreviewInvalidation`) 버튼은 사라진다.
- AI·stale(AD-5·AD-10): 공식 내용은 `ContextAssembler` 입력·`EvidenceUsed`·S-04 공유 항목이 아니고(assembly version 불변), AI 주체는 공식화할 수 없다. 공식화 뒤 맥락·문구 변화는 위 사실 줄로만 보이고 공식 기록은 그대로 현재 공식 버전이다(재논의 상태는 5.8).
- attention(4.7): 새 항목·분류·설정 없음. `TopicAgreementWire` 빈 값 literal(`attention/mod.rs`)에 `official: None`만 더하고, 공식화 전후 세 구성원의 attention 결과가 같다.
- 세 backend(memory·PG·Turso)는 새 이벤트의 귀속·guard·멱등·읽기에서 같은 결과를 내며 공용 conformance로 고정한다. README S-08·S-02 절과 e2e 목록·수를 갱신한다.

**Never:**

- decision stream·표명 stream·사안 stream에 공식화 사실을 쓰거나 사안 맥락을 전진시키지 않는다(`TopicContextAdvanced`·정렬 무효화 없음). 공식화로 `ClaimReviewed`·검증 표시·이해 정렬·입장·표명을 만들거나 바꾸지 않는다.
- 미리보기에서 문구·조건·불확실성을 편집하거나 새 본문을 저장하지 않는다(5.5). 공식 기록에 문구 사본 `ContentRef`를 만들지 않는다.
- 제품 오너 단독 공식화, 침묵·Hold·이전 버전 표명의 동의 간주, 관련 구성원 1명 합의, 비관련 구성원·AI 주체의 공식화를 허용하지 않는다.
- 공식 DTO·DOM·접근성 이름·SSE·오류 문구에 구성원·표명·결정·이벤트·content UUID, 표명 이유, 이해 정렬, 다른 사람의 비공개 내용을 담지 않는다. 비구성원 응답을 없는 사안과 구별 가능하게 만들지 않는다.
- 새 `ChangeKind`·알림 분기 밖 수신자·attention 항목·migration·projection 열·port 메서드·CLI 명령을 만들지 않는다. `#[allow(clippy::too_many_arguments)]`를 새로 붙이지 않는다.
- 기존 이벤트 바이트·golden hex·`consensus`·`decide_*`·`AgreementCommandWire` 요청 바이트·멱등 digest·S-08 기존 문구를 바꾸지 않는다.
- 이 엔트리 밖(아래 Design Notes "이 엔트리에 없는 것"): 실행 항목(5.3), 전제 연결·`PremiseChanged`(5.4), 미리보기 다듬기·재검토(5.5), AI 명료화(5.6), S-09(5.7), 재논의 자동 열림·과거/새 합의 상태(5.8), 실행 정지(5.9), 참여 범위 이의(5.10), 명령 묶음 정리·agreement wire 구성원 id(5.2), 산출물(epic 7), 공식화 취소, 조건부 합의, 사안 안 여러 결정.

## I/O & Edge-Case Matrix

| Scenario | Input / State | Expected Output / Behavior | Error Handling |
|----------|--------------|---------------------------|----------------|
| 공식화 | 관련 2명(소유자 아님 포함) 현재 문구·사안 버전 Agree, 관련 구성원이 미리보기에서 Officialize | 공식 stream에 `DecisionOfficialized` 1개(`official_version 1`, ref = 현재 문구 ref, `agreements` 2, `officialized_by`), 본문 쓰기 0; 모든 구성원 `agreement` 알림; S-02 공식 뷰·S-08 상태 줄 | 없음 |
| 소유자 비관련 | 소유자는 관련 아님, 관련 2명 Agree | 공식화 성공(소유자 동의 불필요); 소유자의 공식화 시도 | Invalid("Only related members can officialize this decision.") |
| 동의 부족 | 1명 Hold/Dissent/미표명, 또는 이전 문구 표명 | commit 없음 | Invalid(NotConsensus 문구) |
| 맥락 변경 | 미리보기·판단 뒤 사안 버전 전진(자료 등록 등) | commit 없음, 공식 없음 | Conflict |
| 표명 이전 버전 | 사안 전진 뒤 현재 버전으로 재요청(재표명 전) | commit 없음 | Invalid(NotConsensus 문구) |
| 문구 개정 경합 | 판단 뒤 `DecisionRevised` | commit 없음 | Conflict |
| 새 표명 경합 | 판단 뒤 다른 관련 구성원이 Dissent 표명(새 stream) | guard로 commit 없음 | Conflict |
| 관련 1명 | 관련 구성원 1명 Agree | commit 없음 | Invalid(NotConsensus 문구) |
| 이미 공식 | 같은 문구·사안 버전으로 다른 command | commit 없음 | Invalid("This wording is already official at the current topic version.") |
| 동시 공식화 | 관련 2명이 같은 판단으로 동시 | 하나만 commit, 패자 이벤트 0; 패자 같은 command 재시도 → AlreadyOfficial | Conflict → Invalid |
| 재시도 | 같은 command·같은 버전 | 첫 receipt replay, 이벤트 1개 그대로 | 없음 |
| 다른 요청 | 같은 command id·다른 버전 | commit 없음 | Conflict |
| replay 권한 | 성공 뒤 관련 해제·제거된 실행자가 같은 command 재시도 | replay 없음 | Invalid / NotFound |
| 비구성원 | 비구성원·없는 사안·파싱 불가 id(명령·읽기) | 같은 응답, 쓰기 0 | NotFound("not found") |
| AI 주체 | non-Human | 읽기·쓰기 0 | Invalid("Only a person can officialize a decision.") |
| 결정 없음 | 문구 제안 전 | commit 없음 | Invalid("There is no decision wording to officialize.") |
| 재공식화(문구) | 공식 v1 뒤 문구 v2 개정·전원 Agree | `official_version 2`, v1은 과거 공식 버전 | 없음 |
| 재공식화(맥락) | 공식 뒤 사안 전진·전원 재정렬·재표명(같은 문구) | `official_version 2`(같은 문구, 새 맥락 버전) | 없음 |
| 공식 뒤 변경 | 공식 뒤 사안 전진 또는 문구 개정 | 공식 내용 그대로 현재, 사실 줄 2종 | 없음 |
| 주장 상태 | 공식화 전후 | 모든 주장 상태·검토 이력·이의 상태·관계·사안 버전·정렬 결과 동일 | 없음 |
| 미해결 지점 | Reviewing/Unresolved 이의, Disputes, 조건부·if·불확실성 주장 | 공식 뷰 목록과 탐색 뷰 링크; 보는 사람의 workbench payload만 | 없음 |
| 이전 구성원 | 동의자·실행자가 이후 제거됨 | 이름 `a former member`, UUID 없음 | 없음 |
| 비관련 구성원 | 공식 뷰·S-08 미리보기 | 같은 공식 내용, 버튼 없음·안내 줄 | 없음 |
| SSE 재전송 | 공식화 전 cursor로 재연결, 그 사이 구성원 제거 | 현재 구성원만 `agreement`; 제거된 사람 없음 | 없음 |
| 옛 데이터 | 기존 ledger·golden | 그대로 decode, 공식 없음 = 빈 상태, agreement JSON에 `official` 키 없음 | 없음 |

</intent-contract>

## Code Map

- `crates/domain/src/agreement.rs` -- `OFFICIAL_NAMESPACE`·`official_stream_id`, `DecisionOfficialized`·`OfficialAgreement`(serde·`CanonicalEncode`), `OfficializeDecision`, `OfficialState`·`evolve_official`, `AgreementError::{NotConsensus, AlreadyOfficial}`와 Display, `decide_officialize_decision`, 최신 표명 수집 private helper(`consensus` 불변)
- `crates/domain/src/lib.rs` -- `DomainEvent::DecisionOfficialized(agreement::DecisionOfficialized)`, canonical arm `"DecisionOfficialized"`
- `crates/domain/src/access.rs` -- `notification_topic` arm, `notification_decision`의 Decision 분기 합류, 알림 표 테스트(구성원 `Agreement`, 비구성원·다른 사안 `None`)
- exhaustive no-op -- `crates/domain/src/{comment.rs, artifact/mod.rs, constitution/mod.rs, substrate/mod.rs}`, `crates/domain/tests/round_opened_golden.rs`, `crates/application/src/projections/{artifact.rs, comment.rs, comment_thread.rs}`, `crates/application/src/services/{anchoring.rs, round_opening.rs(2곳)}`, `crates/adapters/src/pg/topic_store.rs`(`apply_topic_projection`), `crates/adapters/src/turso/topic_store.rs`(projection 적용 match)
- `crates/domain/tests/officialization.rs`(새), `crates/domain/tests/agreement_golden.rs`, `crates/domain/tests/golden/agreement_decision_officialized.canonical.hex`(새 1개)
- `crates/application/src/ports/persistence.rs` -- `workbench_topic_of` → `Some(e.topic_id)`
- `crates/application/src/testkit/commit_memory.rs` -- `workbench_snapshot`의 `belongs` match에 `DecisionOfficialized(event) => event.topic_id == topic_id`(`_ =>` fallback이 있어 컴파일이 강제하지 않음; 빠지면 memory에서 공식 stream이 사안 snapshot에서 사라진다)
- `crates/application/src/services/official.rs`(새), `services/mod.rs`, `lib.rs` re-export(`DecisionOfficialized`, `OfficialAgreement`, `OfficialState`, `official_stream_id`, `officialize_decision`, `OfficializationPorts`, `OfficializeDecisionRequest`, `OfficializationReceipt`, `OfficialContentService`, `OfficialContent`, `OfficialRecord`, `OfficialMemberRecord`)
- `crates/application/src/services/agreement.rs` -- `read_reflected`의 `official` 상태(같은 snapshot)
- `crates/application/src/services/attention/mod.rs` -- 빈 `TopicAgreementWire` literal에 `official: None`
- `crates/application/src/testkit/conformance/persistence.rs` -- 새 시나리오 `decision_officialization`을 `notification_preferences_stream` 뒤에 등록
- `crates/adapters/src/event_wire.rs`·`ledger_codec.rs` -- 이름 `"DecisionOfficialized"`·payload serde·decode arm; `legacy_identity.rs` 점검만(UUID 이후 도입, numeric event 참조 없음); `crates/adapters/tests/event_wire.rs` round-trip·payload 키
- `crates/wire/src/agreement.rs`, `crates/wire/tests/envelope_round_trip.rs` -- DTO 5종, `TopicAgreementWire.official`, 키 집합·`official` 생략 바이트
- `crates/web/src/official.rs`(새), `crates/web/src/lib.rs` -- 서버 함수 2개(+ cfg server 비반영 읽기), `OfficialContent`, `open_points`, 렌더 테스트
- `crates/web/src/agreement.rs` -- 미리보기 버튼·문구·결과 줄·`decision-official-status`
- `crates/web/src/workbench.rs` -- `if official()` 고정 section을 `crate::official::OfficialContent { key: "official-{topic}", topic_id, points: crate::official::open_points(data), detail_request }`로 교체
- 테스트 -- `crates/application/tests/officialization.rs`(새), `crates/application/tests/{agreement.rs, attention.rs, notifications.rs}`, `crates/server/tests/officialization_access.rs`(새), `crates/server/tests/topic_agreement_access.rs`(literal·키 집합), `crates/server/src/sse/tests.rs`
- `e2e/officialization.spec.ts`(새), `e2e/support.ts`(아래 helper export 추가, 기존 spec 무변경), `e2e/playwright.config.ts` testMatch, `README.md`(S-08 절 마지막 문장 교체, S-02 공식 뷰 문단, spec 수·목록)

## Tasks & Acceptance

**Execution:**

- [ ] domain -- 이벤트·stream·상태·결정·오류·canonical, `DomainEvent` 변형과 모든 exhaustive 목록, 알림 분기; 결정 표 테스트(`crates/domain/tests/officialization.rs`): 관련 2명 Agree → 이벤트 필드 전부(ref = current ref, `agreements` = related 순서·최신 Agree id, `official_version` 1/2), 소유자 비관련 허용, 비구성원·비관련 `NotRelated`, 다른 사안 결정 id `InvalidDecisionId`, 결정 없음 `NoDecision`, 사안·문구 버전 불일치 `Conflict`, Hold·Dissent·미표명·이전 사안 버전·이전 문구·관련 1명 `NotConsensus`, 같은 Agree를 Hold로 바꾼 뒤 다시 Agree한 경우 마지막 표명 id, 같은 버전 `AlreadyOfficial`, 같은 문구·새 사안 버전 허용, `evolve_official` 순서; 새 golden 1개(조건 `Some`·불확실성 `None`·동의 2개), 기존 golden 불변
- [ ] application·persistence -- `official.rs`(명령·읽기·epic 7 함수·이름 규칙), agreement 읽기 `official`, attention literal, memory `belongs` arm, re-export; conformance `decision_officialization`(두 주체 owner·`second_principal` — PG 계정 FK: 사안 열기·구성원 승인·관련 지정·`DecisionProposed`·두 Agree 표명을 raw batch로 → `officialize_decision`(고정 ids·clock) → `load_events(official_stream_id)` 1개·필드, `workbench_snapshot` 포함·`workbench_topic_of` Some, `OfficialContentService::official_content` 결과가 세 backend 같음; 같은 command replay(이벤트 수 불변), 다른 command `AlreadyOfficial`; s1을 고정해 돌려주는 wrapping reader로 판단 뒤 새 Dissent 표명 commit → `Conflict`·이벤트 0; `fail_next_commit_at` 각 단계 rollback(이벤트·receipt 0); transcript `decision_officialization: official_stream attributed replay already_official guard_conflict rollback`)
- [ ] tests(application `officialization.rs`, memory) -- I/O 표 전 행; batch 고정(expected 정확히 topic·decision·공식·동의 표명 stream, guard `All`·s1 위치, 이벤트 1·본문 0); AI 주체는 port 호출 0(호출 기록 reader); 비구성원 응답 == 없는 사안 응답; replay 권한(관련 해제 뒤 재시도 `Invalid`, 제거 뒤 `NotFound`); 동시성(memory `hold_next_commit_at`: A 판단 뒤 B 공식화 commit → A `Conflict`, A 재시도 `AlreadyOfficial`; A 판단 뒤 비관련 구성원의 정렬 commit → A `Conflict` — All guard 성질을 문서화); 주장 불변(공식화 전후 `TopicWorkbenchService` 읽기의 claims·relations·objections·사안 버전, 두 관련 구성원의 `TopicUnderstandingService` 읽기 결과 동일, 새 이벤트가 `DecisionOfficialized` 하나); 읽기(현재/과거 순서·본문·handle 정렬, 제거된 동의자 `a former member`·UUID 문자열 없음, 두 번째 확인에서 보는 사람 제거 → `NotFound`·사안 전진 → `Conflict`, position = s1); `agreement.rs` -- `official` 상태와 공식 전 JSON에 `official` 키 없음; `attention.rs` -- 세 구성원 attention 결과가 공식화 전후 같음; `notifications.rs` -- 구성원 `Agreement`, 비구성원 `None`
- [ ] adapters·server -- `event_wire.rs` round-trip·payload 키(`agreements, conditions, decision_id, official_version, officialized_by, schema_version, topic_id, topic_version, uncertainty, wording, wording_version`); `sse/tests.rs` `officialization_replays_agreement_to_current_members_only`(resume(0) → 구성원 둘 `agreement` 1건·topic_id·키 4개, facts에서 한 명 제거 뒤 같은 replay에 그 사람 없음, 다른 topic sentinel로 순서 fence); `officialization_access.rs`(관련 A·관련 B·비관련 C·비구성원 D: 미인증 두 함수 `not found`; D의 읽기·공식화 == 무작위 사안 UUID 응답; C 공식화 `Only related members can officialize this decision.`·쓰기 0; B 공식화 성공 결과 키 `cursor, official_version`; A·B·C 읽기 JSON이 `read_at_micros` 외 같고 키 집합 고정, UUID 정규식·표명 이유·정렬 문자열 없음)
- [ ] wire·web -- DTO, 서버 함수, S-08 미리보기·결과·상태 줄, `OfficialContent`, `open_points`; 렌더 테스트: 빈 상태 두 줄 그대로, 현재·과거·사실 줄 2종·미해결 지점 3종·`a former member`, 비관련 미리보기 안내 줄·버튼 없음, 이미 공식 줄, `article` 없음, status/alert 기본 부재; `open_points` 단위 테스트(Accepted·Rejected 이의 제외, Verified fact 제외)
- [ ] e2e·README -- 아래 Verification의 spec 3개 시나리오, `e2e/support.ts` helper(`decisionPanel`, `officialContent`, `openOfficialView`, `submitTo(page, target, name, kind)`, `fillStatement`, `checkUnderstanding`, `seedTopic(directory, key, topic)`), config 등록, README

**Acceptance Criteria:**

- Given 두 관련 구성원이 현재 문구·사안 버전에 Agree한 사안, when 소유자가 아닌 관련 구성원이 S-08 미리보기에서 "Officialize decision"을 누르면, then 비관련 구성원을 포함한 모든 구성원의 S-02 공식 뷰에 새로고침 없이 공식 버전·결정 문구 버전·맥락 버전·문구·조건·불확실성·동의한 구성원·"Officializing is not verification"과 미해결 지점 경로가 보이고, 주장의 상태·검토 이력·이의 상태는 그대로다.
- Given 동의가 모자라거나 미리보기 뒤 사안 맥락이 바뀐 상태, when 공식화를 요청하면, then 거부되고 공식 기록·본문·알림이 없으며 화면이 이유를 말한다.
- Given 공식 버전 1이 있는 사안, when 문구를 개정해 전원이 다시 동의하고 공식화하면, then 공식 버전 2가 현재이고 공식 버전 1은 과거 공식 버전으로 지워지지 않고 보인다.
- Given memory·PG·Turso, when conformance를 돌리면, then `decision_officialization`이 세 backend에서 같은 transcript다.
- Given 기존 golden과 ledger 바이트, when 테스트를 돌리면, then 그대로이고 새 golden 1개만 더해지며 기존 e2e(`consensus`·`stale`·`withdrawal`·`kf2-demo`·`topic-workbench`·`partial-perspective`·`attention-list`·`epic-facilitation-depth`)가 무변경 통과한다.
- Given PG·Turso compose, when 등록된 e2e 전체(31 spec, stack당 76 test)를 돌리면, then 모두 통과한다.

## Implementation Notes

- **웹 표면:** `crates/web/src/official.rs`에 공식 내용의 서버 반영 읽기·공식화 서버 함수와 S-02 `OfficialContent`를 추가했다. 공식 뷰는 선택한 동안만 mount되며 `Topic`·`Agreement` 알림으로 다시 읽는다. 미해결 지점은 이미 권한 판정을 거친 S-02 payload에서만 계산하고 탐색 뷰의 기존 `detail_request` 경로로 연결한다. 현재·과거 공식 버전과 맥락·문구 변경 사실 줄을 구분하며 공식화를 검증으로 표시하지 않는다.
- **S-08:** 기존 미리보기·무효화 규칙을 유지하고 관련 구성원의 명시 공식화, 동일 버전 요청의 command id 재사용, 이미 공식인 문구의 버튼 제거, 성공 포커스 및 오류별 안내를 추가했다. 새 목록에는 `article`을 사용하지 않는다. 공식화 제어부와 공식 내용 렌더링·미해결 지점 계산에 단위 테스트를 추가했다.
- **domain·wire·저장:** `agreement.rs`에 별도 공식 stream·이벤트·순수 공식화 결정·순서 있는 공식 이력을 구현했다. `DomainEvent` canonical·알림·모든 exhaustive no-op·wire/ledger codec·PG/Turso projection·memory 사안 귀속을 연결했다. 새 golden은 `agreement_decision_officialized.canonical.hex` 하나이며 기존 golden diff는 없다. agreement wire의 `official`은 없으면 생략하므로 이전 JSON 바이트를 유지한다.
- **application:** 새 `services/official.rs`의 묶음 ports/request, 사람 판정 → 단일 snapshot → 구성원·관련 권한 → replay → 결정 → 원자 commit 순서를 구현했다. expected versions는 사안·decision·공식·포함한 동의 표명 stream뿐이고 guard scope는 `All`, 이벤트 1개·본문 쓰기 0이다. 공식 읽기는 현재 구성원 권한과 반환 전 접근을 재확인하고 epic 7용 lineage 타입과 UUID 없는 화면 DTO를 분리한다. 화면 DTO 변환은 소유한 본문 문자열을 이동해 불필요한 복사를 하지 않는다. S-08 상태는 기존 snapshot을 재사용하고 attention 읽기는 늘리지 않는다.
- **테스트:** 새 domain/application `officialization.rs`가 I/O 표의 거부·멱등·권한 상실 replay·동시 공식화·판단 뒤 사안 쓰기·주장/정렬 불변·현재/과거 읽기·이름·반환 전 접근 변경을 고정한다. 공유 conformance `decision_officialization`은 attribution·replay·AlreadyOfficial·새 Dissent guard·단계별 rollback을 세 backend에서 확인한다. 서버 접근 테스트는 관련/비관련/비구성원·미인증·UUID/비공개 내용 비노출·구성원별 동일 읽기를 확인하고 SSE 재전송은 전달 시점 구성원으로 다시 판정한다. e2e 3개 시나리오를 등록하고 README를 31 spec/30 baseline/stack당 76 test로 갱신했다.
- **보수적 선택:** 승인된 기본값 10개를 그대로 적용했다. 표명 최신 선택은 기존 합의 규칙과 같은 private helper를 공유하며 `consensus`의 시그니처·결과는 바꾸지 않는다. 명령 관측은 기존 agreement 명령과 같은 `observe::command`를 재사용한다(새 설정·알림·telemetry 표면 없음).
- **리뷰 수정 — 응답 유실 재확인:** 결과 미확인 요청을 `official_unknown`으로 새 공식화와 구분했다. 미리보기 밖 `Officialize again to confirm`은 live 공식 상태·미리보기 무효화와 무관하게 남아 `official_retry`의 정확한 요청을 공통 제출 경로로 재전송한다. 확인된 receipt를 받아야 복구 버튼이 사라지고 성공 줄로 focus가 이동한다. 미확인 동안 새 공식화 버튼은 숨긴다. 서버·저장 계약은 바꾸지 않았다. 렌더 회귀 테스트와 기존 e2e 두 번째 시나리오에 `route.fetch()` commit → `route.abort("failed")` 응답 유실 → live 공식 상태 확인 → UI 복구를 추가해 요청 body 바이트·원 receipt·공식 버전 하나·성공 focus를 확인했다. spec/test 수는 그대로다.

**응답 유실 리뷰 수정 검증** (로그 `/tmp/ideapot-officialization-recovery-20261102/`; 빌드 환경·cargo 직렬 규칙 동일):

| 명령 | 결과·경과 | 로그 |
| --- | --- | --- |
| `df -h /mnt/build/cargo-magicpot /tmp` | exit 0, 0.01초 | `preflight-disk.log` |
| `cargo fmt --all && cargo fmt --check` | exit 0, 1.92초 | `format.log` |
| `cargo check --workspace --all-targets --features ideapot-adapters/pg,ideapot-adapters/turso` | 첫 실행 exit 101, 19.55초: 공유 callback의 `mut` 누락. 수정 후 exit 0, 8.43초 | `check.log`, `check-fixed.log` |
| `cargo test -p ideapot-web --features server` | exit 0, 24.25초; 134 unit + 5 integration 통과 | `tests-web.log` |
| `cargo clippy -p ideapot-web --features web --target wasm32-unknown-unknown -- -D warnings` | exit 0, 9.38초 | `clippy-wasm.log` |
| `cargo clippy --workspace --all-targets --features ideapot-adapters/pg,ideapot-adapters/turso -- -D warnings` | exit 0, 23.31초 | `clippy.log` |
| `cargo fmt --all && cargo fmt --check` | exit 0, 1.67초 | `format-final.log` |
| `docker compose --profile e2e down -v` | exit 0, 0.16초 | `compose-down-before.log` |
| `docker compose --profile e2e build` | exit 0, 449.88초(이미지 빌드) | `compose-build.log` |
| `docker compose --profile e2e run --rm playwright /bin/sh -ec "npm ci --no-audit --no-fund >/dev/null 2>&1 && npx playwright test officialization.spec.ts --project=existing --reporter=list"` | exit 0, 전체 35.22초; 브라우저 **3 passed (20.4s)**, 응답 유실 UI 회귀 포함 | `compose-e2e-pg.log` |
| `docker compose --profile e2e down -v` | exit 0, 11.84초 | `compose-down-after.log` |

- 이 리뷰 수정은 웹·기존 browser 시나리오·README·이 계획만 바꿨다. persistence 변경이 없어 conformance를 반복하지 않았고 전체 compose/xtask gate도 실행하지 않았다. 최신 Rust 코드로 PG 이미지를 다시 빌드해 위 세 시나리오를 한 번 실행했다.


**실행 검증** (모든 로그: `/tmp/ideapot-officialization-20261101/`, `RUST_LOG` 해제, 상속 build target·sccache 유지, cargo 직렬):

| 명령 | 결과·경과 | 로그 |
| --- | --- | --- |
| `cargo check --workspace --all-targets --features ideapot-adapters/pg,ideapot-adapters/turso` | 첫 실행 exit 101, 27.29초: RSX 과거 버전 줄의 inline `if` 문자열 파싱 실패. `format!` 표현식으로 수정 후 exit 0, 19.01초 | `check.log`, `check-fixed.log` |
| `cargo test -p ideapot-domain` | exit 0, 5.83초; 새 golden·결정표 포함 | `tests-domain.log` |
| `cargo test -p ideapot-wire` | exit 0, 3.77초 | `tests-wire.log` |
| `cargo test -p ideapot-application` | exit 0, 34.62초; memory conformance 포함 | `tests-application.log` |
| `cargo test -p ideapot-adapters --test event_wire && cargo test -p ideapot-adapters --lib ledger_codec` | exit 0, 15.95초 | `tests-adapter-events.log` |
| `cargo test -p ideapot-web --features server` | exit 0, 29.22초; 렌더 테스트 포함 | `tests-web.log` |
| `cargo test -p ideapot-server --features test-kit --test officialization_access --test topic_agreement_access && cargo test -p ideapot-server --features test-kit officialization_replays_agreement_to_current_members_only` | exit 0, 430.15초(컴파일 포함) | `tests-server.log` |
| `DATABASE_URL=postgres://postgres:postgres@127.0.0.1:55434/postgres cargo test -p ideapot-adapters --features pg --test pg_persistence_conformance -- --ignored` | exit 0, 78.31초 | `conformance-pg.log` |
| `cargo test -p ideapot-adapters --features turso --test turso_persistence_conformance` | exit 0, 100.88초 | `conformance-turso.log` |
| `cargo fmt --all && cargo fmt --check` | exit 0, 1.72초 | `format.log` |
| `cargo clippy --workspace --all-targets --features ideapot-adapters/pg,ideapot-adapters/turso -- -D warnings` | exit 0, 22.60초 | `clippy.log` |
| `cargo clippy -p ideapot-web --features web --target wasm32-unknown-unknown -- -D warnings` | exit 0, 25.98초 | `clippy-wasm.log` |
| `docker compose --profile e2e down -v` | exit 0, 10.83초 | `compose-down-before.log` |
| `docker compose --profile e2e build` | exit 0, 485.05초(이미지 빌드) | `compose-build.log` |
| `docker compose --profile e2e run --rm playwright /bin/sh -ec "npm ci --no-audit --no-fund >/dev/null 2>&1 && npx playwright test officialization.spec.ts consensus.spec.ts epic-facilitation-depth.spec.ts topic-workbench.spec.ts partial-perspective.spec.ts stale.spec.ts withdrawal.spec.ts kf2-demo.spec.ts attention-list.spec.ts --project=existing --reporter=list"` | exit 0, 전체 264.94초; 브라우저 4.1분, **24 passed**. Playwright의 `stale.spec.ts` 경로 필터가 `ai-stale.spec.ts`도 포함해 기존 4개가 추가로 실행됨 | `compose-e2e-pg.log` |
| `docker compose --profile e2e down -v` | exit 0, 13.29초 | `compose-down-after.log` |
| `git cat-file -e 0da27d75c1463e9376032a7365d78a42a2260081^{commit} && git merge-base --is-ancestor 0da27d75c1463e9376032a7365d78a42a2260081 HEAD` | exit 0, 0.01초 | `baseline-lineage.log` |
| `git diff --stat 0da27d75c1463e9376032a7365d78a42a2260081 -- crates/domain/tests/golden/` | exit 0, 기존 tracked golden 변경 없음; 새 golden 하나는 untracked | `golden-diff.log` |
| `cargo test -p ideapot-application --test officialization && cargo test -p ideapot-server --features test-kit --test officialization_access` | exit 0, 17.00초; 마지막 DTO 소유권 이동 최적화 후 재확인 | `final-official-read-move.log` |
| `cargo fmt --all && cargo fmt --check` | exit 0, 1.72초 | `final-format.log` |
| `cargo clippy --workspace --all-targets --features ideapot-adapters/pg,ideapot-adapters/turso -- -D warnings` | exit 0, 6.03초 | `final-clippy.log` |
| `cargo clippy -p ideapot-web --features web --target wasm32-unknown-unknown -- -D warnings` | exit 0, 0.41초 | `final-clippy-wasm.log` |

- **미실행·경계:** 요청대로 전체 31 spec의 PG/Turso compose 실행은 하지 않고 PG의 새 spec·인접 spec만 한 번 실행했다. Turso는 persistence conformance만 실행했다. compose green 뒤 최종 수정은 공식 화면 DTO에 소유한 문자열을 복사 대신 이동하는 동작 불변 변경이며 위 targeted 테스트·fmt·clippy로 확인했다. 저장소 전체 test·xtask·라이선스/NOTICE gate는 오케스트레이터 몫으로 실행하지 않았다. 커밋·staging 없이 변경을 남겼고 front matter `in-progress`와 frozen 계약은 그대로 유지했다.


## Plan Change Log

- e2e 거부·이력 시나리오의 사안 전진 fence는 자료를 미리 등록한 뒤 `ReviseMaterial`로 개정한다. 계획 Verification의 `register(...)`는 새 자료 등록만 하므로 사안 맥락 버전을 전진시키지 않는다(기존 4.9와 workbench 변경 규칙). 검증하려는 사안 전진·충돌·공식 내용 보존 동작은 그대로이며 제품 규칙은 바꾸지 않는다.
- 응답 유실 복구는 미리보기 안의 **새** 공식화 행동과 분리하여 미리보기 밖에 둔다. 기존 안내가 약속한 “같은 요청으로 결과 확인”을 live 공식 상태나 무효화가 차단하지 않게 한 리뷰 수정이다. 이미 공식인 문구를 새 명령으로 다시 공식화하는 버튼은 계속 숨기며, 복구는 보관된 원 command만 재전송한다.


## Review Triage Log

- 2026-11-02 리뷰 `[medium]` `[patch]`: commit 성공 뒤 HTTP 응답만 유실되면 live `official` 갱신이 미리보기 버튼을 지워 UI 재시도가 막혔다. 결과 미확인 상태와 별도 복구 행동을 추가하고 원 요청·receipt·단일 공식 버전·성공 focus를 브라우저에서 고정했다. 웹 렌더 회귀·fmt·workspace check/clippy·wasm clippy·새 이미지 PG officialization 3개 시나리오 통과.


## Design Notes

- **공식 기록 stream을 따로 두는 이유:** decision stream(`decision_stream_id`)의 버전은 문구 버전과 같고, `ReviseDecision`은 `wording_version`을, `RecordDecisionStatement`는 decision stream을 `wording_version`으로 선언한다. 공식화 이벤트를 거기에 쓰면 이 불변식이 깨져 1.10의 개정·표명 명령과 그 테스트를 함께 바꿔야 한다. 공식 stream은 agreement 모듈이 소유하는 사안당 하나의 stream이라 공식 이력 순서가 stream 버전으로 직렬화되고(동시 공식화 하나만 성공), 5.8의 재논의 열림·5.3의 실행 항목 연결이 같은 stream·같은 `official_version`을 참조점으로 쓴다. top-level 변형(`Decision*`과 같은 층)이라 `ledger_codec`·`event_wire`의 기존 이름 매핑 관례를 그대로 따른다.
- **guard 범위와 선언 stream(AD-2 부록, 4.9 교훈 적용):** 4.9 교훈은 "이야기가 사안 전체 guard를 필요로 하지 않으면 다른 구성원의 쓰기와 충돌하게 하지 말라"다. 공식화는 필요로 한다: 판단 입력인 합의는 관련 구성원 각자의 표명이 **표명마다 새 stream**(`statement_id`)에 쌓이는 열린 집합에서 계산되므로, 판단 뒤 생기는 새 Dissent·Hold 표명은 어떤 expected version으로도 이름 붙일 수 없다. AD-2 부록은 바로 "사안 stream·결정·성명 stream에 걸친 동시 이력"을 위해 `TopicSnapshotGuard`를 두었다. 그래서 선언은 정확히 ① 사안 stream(관련 집합·구성원·맥락 버전) ② decision stream = `wording_version`(문구·조건·불확실성 ref) ③ 공식 stream = 현재 기록 수(공식 이력, 쓰는 stream) ④ 동의 표명 stream들 = 1(AD-6 "포함한 항목") ⑤ `TopicSnapshotGuard::for_topic(topic, s1 위치)`(scope `All`)이다. 선언하지 않는 것: 다른 구성원의 AI 세션·교환·알림 설정·공유 정책 stream(판단 입력 아님, 사안 비귀속), 자료·주장 stream(판단 입력 아님; 사안 귀속이라 guard에는 걸림). 대가: 판단과 commit 사이에 누군가의 사안 귀속 commit(Only-me 자료 개정·비관련 구성원의 정렬 포함)이 끼면 재시도 가능한 `Conflict`가 난다. 이것은 1.10의 표명·개정 명령이 이미 가진 성질이고, 공식화는 드문 일회성 명령이며, `Conflict`는 내용·주체·종류를 드러내지 않는다. 인셉션이 deferred-work("공식화 commit의 Only-me 숨은 개정 재시도 Conflict")에 남은 위험으로 기록했고 범위를 좁히는 `TopicSnapshotGuardScope` 변형은 별도 스토리다(결정 2).
- **두 번째 snapshot이 명령에는 없고 읽기에는 있는 이유:** 명령의 원자성은 commit 경계가 보장한다(guard + expected version이 판단 snapshot 이후의 모든 사안 귀속 변경을 거부; "마지막 snapshot과 commit 사이의 grant" 결함이 구조적으로 없다). 읽기는 commit이 없으므로 기존 agreement 읽기처럼 `topic_access` 재확인으로 "읽는 동안 제거됨"을 `NotFound`로, 버전 어긋남을 `Conflict`로 막는다.
- **replay 순서(4.8·4.9 교훈):** 1.10 `handle_agreement`는 구성원 판정 뒤 바로 replay한다. 공식화는 그 경로를 쓰지 않고 별도 명령으로 두어 사람 판정 → guard → snapshot → 구성원·관련 판정 → replay 순으로 한다. 같은 `submit_agreement`의 새 변형으로 넣으면 요청 enum의 기존 바이트는 지켜지지만 replay 순서를 그 변형만 다르게 해야 하고 `#[allow(clippy::too_many_arguments)]` 함수에 분기가 늘어 5.2 정리와 충돌한다(결정 9).
- **공식 내용 = 합의된 ref 그대로:** 이벤트는 현재 `DecisionVersion`의 `ContentRef`를 복사 없이 담는다. 공식 내용이 동의한 문구와 바이트 단위로 같음이 저장 구조로 보장되고(5.5의 "차이는 모두 새 문구 버전" 규칙의 바탕), 본문 저장·삭제(AD-4) 경로가 늘지 않는다.
- **누가 무엇을 보나(존재·개수·타이밍 oracle 점검):** 공식 내용은 팀 수준 기록이고 S-08은 이미 모든 구성원에게 문구·입장·관련 구성원 handle을 보인다. 그래서 현재 구성원은 관련 여부와 무관하게 같은 공식 읽기 결과를 받고(서버 테스트가 세 사람 JSON 동일을 고정), 공식 버전 수는 설계상 공개다. 비구성원은 없는 사안과 같은 `not found`(같은 오류 문자열, 같은 단일 snapshot 경로). 표명 이유·정렬·AI 내용은 읽기 경로가 아예 읽지 않는다. 동의자·실행자 이름은 현재 구성원일 때만 handle이고 그 밖은 `a former member`라 `handle()`의 UUID fallback이 새지 않는다. 미해결 지점은 보는 사람이 이미 받은 S-02 payload에서만 계산하므로 새 가시성 규칙이 없다.
- **exhaustive-match·새 이벤트 체크리스트(`DomainEvent::DecisionOfficialized`):** domain canonical arm + golden **새 파일만**(`agreement_decision_officialized.canonical.hex`, 기존 hex 재생성 금지; `regen_or_assert`는 새 파일에만); `agreement::evolve`·`evolve_statement`는 `_ => return`이라 무변경; `access.rs` `notification_topic`·`notification_decision`; no-op arm(`comment.rs`·`artifact/mod.rs`·`constitution/mod.rs`·`substrate/mod.rs`·`round_opened_golden.rs`·application projections 3·`anchoring.rs`·`round_opening.rs` 2곳); `workbench_topic_of` Some; `event_wire.rs` 이름·payload; `ledger_codec.rs` decode arm(`ideapot_application::DecisionOfficialized` re-export); PG/Turso `topic_store.rs` projection match no-op(귀속은 공용 `workbench_topic_of` 경로라 코드 변경 없음); testkit `commit_memory.rs` `belongs` arm(컴파일 비강제 — conformance가 고정); conformance `decision_officialization`; `legacy_identity.rs` 점검만; 알림 결정 `N::Agreement`; SSE 매핑 무변경.
- **알림:** 공식화는 모든 현재 구성원에게 `agreement`(내용·id·종류 외 정보 없음, 기존 Decision 이벤트와 같은 수신자)다. S-08과 열린 공식 뷰가 그것으로 다시 읽는다. 새 종류는 클라이언트 매핑·`live_updates` 목록만 늘리고 수신자는 같다.
- **e2e 주의(이전 리뷰 교훈):** 문구·대소문자를 컴포넌트와 1:1로 대조하고 버튼·링크는 exact 접근 이름으로 찾는다. S-08 폼은 닫힌 `<details>` 안이라 `form(decisionPanel(page), name)`을 쓴다. 비동기 결과는 `officialize_decision`·`read_official_content_reflected`·`read_topic_agreement_reflected` 응답을 기다린 뒤 단정하고, CLI 사안 변경 뒤에는 `expectTopicVersionOf`로 패널 버전을 기다린다. "없음" 단정(버튼 없음·알림 없음·UUID 없음)은 같은 화면의 양성 대조(미리보기 문구가 보임, fence 자료 알림 수신) 뒤에 한다. 누출 검사는 검사 대상 사람이 직접 입력한 문자열을 찾지 않는다(4.6 교훈). 시각 줄은 `/^Officialized by tracer_observer · .+ UTC$/`로. `article`을 새로 쓰지 않는다. 응답 처리기의 `response.json()`은 `.catch(() => null)`(4.9 교훈). 모든 page에 `page.setDefaultTimeout(15_000)`(support `signIn`).
- **프라이버시 리뷰 체크리스트:** (1) `OfficialContentWire`·`OfficialStatusWire`·`OfficializationResultWire`·공식 뷰 DOM·접근성 이름·SSE에 구성원·표명·결정·이벤트·content UUID가 없는가(응답 텍스트에 UUID 정규식 0) (2) 표명 이유(Holder·RelatedMembers 모두)·이해 정렬·AI 세션 내용이 공식 읽기·미리보기 추가 줄에 없는가 (3) 비구성원·없는 사안·파싱 불가 id가 같은 `not found`인가(명령·읽기) (4) 비관련 구성원은 읽되 공식화하지 못하고, 오류가 S-08 관련 구성원 정보 이상을 말하지 않는가 (5) 사람 판정이 모든 읽기보다 먼저인가 (6) replay가 구성원·관련 판정 뒤인가 (7) 동의자·실행자가 제거되면 `a former member`이고 UUID fallback이 없는가 (8) 알림이 내용 없이 현재 구성원에게만, replay 때 재판정되는가 (9) 미해결 지점이 보는 사람의 S-02 payload에서만 나오는가 (10) 공식 내용이 AI prompt·`EvidenceUsed`·S-04에 들어가지 않는가 (11) guard `Conflict`가 원인 주체·종류·내용을 말하지 않는가 (12) e2e 누출 검사가 자기 입력을 찾지 않는가. 이 명령에는 사용자 입력 텍스트가 없어 제어문자 규칙은 해당 없음(문구는 1.10 제안·개정 경로에서 이미 저장됨).
- **성능(PG advisory lock: projection 읽기마다 전역 lock):** 명령 = `workbench_snapshot` 1회 + commit(guard의 "P 이후 사안 귀속 이벤트" 조회 1회); replay 경로도 snapshot 1회 뒤 lookup. 공식 읽기 = `workbench_snapshot` + `topic_access` 2회 + 기록당 본문 get ≤3(content는 projection 읽기 아님). S-08 읽기 추가 0회(같은 snapshot에서 접음). attention 읽기 추가 0회. 공식 뷰는 "Official view"가 눌린 동안만 mount되어 기본 탐색 화면의 요청 수는 같다. 공식화 알림 1건은 S-08 1회 + (열려 있으면) 공식 뷰 1회 재읽기를 부른다. 미해결 지점 계산은 클라이언트 순수 함수.
- **다른 엔트리와의 계약:** 5.2 — agreement wire 구성원 id는 `TopicAgreementWire`(attention용)에만 싣고 공식 DTO에는 싣지 않는다; 새 명령은 이미 묶음 규약이라 5.2 대상 아님. 5.3 — 실행 항목은 `(topic_id, official_version)`과 `OfficialRecord.event_id`로 공식 버전에 연결한다. 5.4 — 전제는 결정 문구 버전에 연결되므로 공식 기록의 `wording_version`으로 "공식 결정"을 찾는다; `ChangeTarget::Decision`은 5.4가 더한다. 5.5 — 미리보기 편집·차이 판정은 이 미리보기 section에 더하고, 공식화는 변경 없는 미리보기에서만(이 엔트리의 버튼) 일어난다. 5.7 — S-09는 `official_content`의 현재/과거를 쓴다. 5.8 — 재논의 열림·닫힘 이벤트는 같은 공식 stream에 쌓고(같은 소유 모듈), 이 엔트리의 사실 줄 2종(`official-topic-fact`·`official-wording-fact`)을 재논의 상태 표시로 대체한다; 공식 기록은 지워지지 않는다는 성질을 이 엔트리가 이미 지킨다. 5.9 — 5.8 이벤트를 소비. 5.10 — 관련 구성원 추가는 사안 stream을 전진시켜 이 엔트리의 판단에서 기존 표명을 현재가 아니게 만든다(별도 처리 불필요). epic 7 — `OfficialContentService::official_content`(보는 사람 권한 판정 뒤, ref·event id 포함)만 쓴다.
- **이 엔트리에 없는 것:** 실행 항목·진행/완료 기록·공동 판단(5.3·5.9), 결정 전제 연결과 `PremiseChanged`(5.4), 미리보기에서 문구·조건·불확실성 다듬기와 재검토(5.5), AI 공식 표현 명료화(5.6), S-09(5.7), 재논의 자동 열림·"재논의 중"·과거/새 합의 구분 상태·"현재 합의 아님" 표시(5.8), 참여 범위 이의(5.10), 명령 인자 묶음 일괄 정리·agreement wire 구성원 id(5.2), 산출물 생성·갱신(epic 7), 공식화 취소·철회, 조건부 합의, 사안 안 여러 결정, 공식 내용의 AI 맥락 조립, 공식화 attention 항목, CLI 공식화 명령.
- **남는 위험:** 판단과 commit 사이의 숨은 사안 귀속 commit이 재시도 가능한 `Conflict`를 만든다(위 guard 절). 공식화 뒤 맥락이 바뀌어도 5.8 전까지는 사실 줄만 보이고 재논의가 열리지 않는다. 미해결 지점은 사안 전체의 이의·반박·조건부 주장이며 결정과의 직접 연결은 5.4 전까지 없다(문구가 "in this topic"으로 그 범위를 말한다). 표명 이유를 Holder로 둔 동의자의 이유는 공식 기록 어디에도 없다(의도).

**사용자 승인이 필요한 결정** (plan checkpoint, 아래 기본값으로 진행 가능):

1. 이벤트·stream — 기본값: 새 top-level `DomainEvent::DecisionOfficialized`를 사안당 하나인 새 공식 stream(`official_stream_id`)에 기록하고, 동의 표명은 `agreements: [{member, statement_id}]` 한 목록(= 그 시점 관련 구성원 전원)으로 담는다. 대안: decision stream에 기록(문구 버전 = stream 버전 불변식과 1.10 개정·표명 expected version 변경 필요) 또는 관련 구성원 목록과 표명 id 목록을 따로 저장.
2. guard 범위 — 기본값: `TopicSnapshotGuard` scope `All` + expected(사안·decision·공식·동의 표명 stream). 숨은 사안 귀속 commit이 끼면 재시도 가능한 `Conflict`(인셉션이 deferred-work에 기록). 대안: 새 `TopicSnapshotGuardScope::DecisionStatements`(그 사안의 `DecisionStatementRecorded`만 걸림; memory·PG·Turso 커밋 경로와 conformance 추가).
3. 공식화 권한 — 기본값: 현재 관련 구성원인 사람 누구나; 사안 소유자는 관련 구성원일 때만 동의·공식화에 포함되고 별도 권한·요건이 없다. 대안: 소유자가 관련 구성원이 아니어도 그의 Agree를 추가로 요구.
4. 재공식화 — 기본값: 현재 공식 기록과 `(문구 버전, 사안 버전)`이 다르고 합의가 성립하면 새 공식 버전(n+1)을 기록하고 이전 것은 과거 공식 버전; 같으면 `AlreadyOfficial`. 대안: 문구 버전당 한 번만(맥락만 바뀐 재확인 불가) 또는 5.8 전까지 재공식화 금지.
5. 공식 내용 가시성 — 기본값: 현재 사안 구성원 전원(관련 여부 무관)이 같은 공식 내용과 동의자 handle을 본다; 비구성원은 `not found`. 대안: 관련 구성원만.
6. 공식 뒤 변경 표시(5.8 전) — 기본값: 공식 기록은 계속 "current"이고 중립 사실 줄 두 개(`Officialized at Topic v{t}. The topic is now at Topic v{now}.`, `Decision wording v{cw} is being discussed in S-08. …`)만 보인다. 대안: 사안 전진 시 "Not current" 표지를 지금 추가(5.8의 원인 있음/없음 구분을 앞당김).
7. 미해결 지점의 범위 — 기본값: 보는 사람의 S-02 payload에서 상태 `Reviewing`/`Unresolved` 이의, `Disputes` 관계, `Conditional assumption`·`If premise`·`Uncertainty` 주장 + S-08 링크; 입장(`Oppose` stance)은 넣지 않는다. 대안: 보이는 `Oppose` 입장도 포함(S-07 읽기 추가, PG 읽기 +2) 또는 S-08 링크만.
8. 동의자·실행자 이름 — 기본값: 현재 구성원이면 handle, 제거된 사람은 `a former member`, handle 오름차순. 대안: 제거된 사람도 handle 유지(1.10 표명 이력과 같음).
9. 명령 표면 — 기본값: 별도 서버 함수 `officialize_decision(OfficializeDecisionWire)`와 묶음 struct 명령(권한 판정 뒤 replay). 대안: `AgreementActionWire::OfficializeDecision` 변형으로 `submit_agreement`에 합류(그 변형만 replay 순서를 바꿔야 함).
10. 실행 단계 — 기본값: 미리보기 안의 "Officialize decision" 한 번(미리보기 자체가 확인 단계, 별도 확인 대화 없음). 대안: 누른 뒤 "Confirm officialization" 확인 줄 추가.

## Verification

**Commands:** (`set -o pipefail`, run-owned 로그, `unset RUST_LOG`, `RUST_BACKTRACE=1`, 컨테이너에서 물려받은 `CARGO_TARGET_DIR`·`RUSTC_WRAPPER`·`SCCACHE_DIR`, cargo는 한 번에 하나)
- `cargo fmt --check`; `cargo clippy --workspace --all-targets --features ideapot-adapters/pg,ideapot-adapters/turso -- -D warnings` -- expected: exit 0, 새 `too_many_arguments` allow 0건
- `cargo test --workspace` -- expected: exit 0(기존 golden 무변경, 새 golden 1개 통과)
- `DATABASE_URL=… cargo xtask conformance`; PG ignored suite -- expected: exit 0(`decision_officialization` 세 backend 같은 transcript)
- web wasm build·`cargo clippy -p ideapot-web --features web --target wasm32-unknown-unknown -- -D warnings` -- expected: exit 0
- RustFS가 있는 PG·Turso compose e2e -- expected: 31 spec(`existing` 30 + `sharing-defaults` 1), stack당 76 test 전부 통과(현재 30·29·73에서 새 spec 1개·test 3개). README의 "30 spec files"·"29 baseline specifications"를 31·30으로. 새 `e2e/officialization.spec.ts`(계정 `tracer_owner` 사안 소유자·관련, `tracer_observer` 관련, `tracer_consultant` 구성원·비관련; seed `members: [observer, consultant]`, `related: [{handle: "tracer_owner", reason: "Owns pilot scope {unique}"}, {handle: "tracer_observer", reason: "Reviews pilot evidence {unique}"}]`, `data_processing.approved_topics`에 사안; `TRACER_CONSULTANT_PASSWORD` 필요; 공통 흐름 = 소유자 UI `Add key question` → 두 관련 구성원 `Check understanding` → 소유자 `Propose decision wording`(문구 `Officialize a bounded pilot {unique}`, 조건 `Only reversible operations {unique}`, 불확실성 `Pilot duration under review {unique}`) → 두 사람 `Agree`(소유자 `RelatedMembers`, 관찰자 `Holder` 이유 `Observer private reason {unique}`); 각 시나리오는 자체 사안):
  1. 관련 구성원 누구나·전원 공식 뷰·주장 불변(`test.setTimeout(240_000)`): 공통 흐름 전에 CLI `admin workbench --as tracer_owner`로 `Topic members` 자료 `Pilot evidence {unique}`, 주장 A(`Verified fact`, 그 자료 인용) `Pilot covers two teams {unique}`, 주장 B(`Conditional assumption`) `Most decisions are written down {unique}`, `RelateClaim` A Disputes B, `--as tracer_consultant` `RaiseObjection` B(`Slack threads hold decisions {unique}`) → 소유자 `read_topic_workbench_reflected` claims·relations JSON 기록 → 공통 흐름 → 컨설턴트 SSE probe 시작 → 컨설턴트 S-08 `Preview official content` → 미리보기에 문구·`Agreed by` 보임(양성 대조) 뒤 `Only related members can officialize this decision.`, `Officialize decision` 버튼 0 → 관찰자(소유자 아님) 미리보기 → `Officializing is not verification. Claims keep their own review states, and unresolved objections and disputes stay open.` → `Officialize decision`(요청 `payload.request` 키 정확히 `command_id, topic_id, topic_version, wording_version`, 응답 키 정확히 `cursor, official_version`, `official_version == 1`) → 관찰자 status `Officialized as official version 1. Read it in the Official view of the topic workbench.`가 focus → 세 화면 `Official version 1 records decision wording v1 at Topic v{t}. …` → 소유자가 미리보기를 다시 열면 `This wording is already official as official version 1 at Topic v{t}.`, 버튼 0 → 컨설턴트 probe에 `agreement` 1건(topic_id 일치, 키 4개) → 컨설턴트 `Official view`(새로고침 없음): `Official content`, `Official version 1 (current)`, `Decision wording v1 · Topic v{t}`, 문구·조건·불확실성, `#official-agreed-by` li 정확히 `[tracer_observer, tracer_owner]`, `/^Officialized by tracer_observer · .+ UTC$/`, not-verification 줄, `#official-open-points`에 `Objection by tracer_consultant to “Most decisions are written down {unique}” — under review`·`“Pilot covers two teams {unique}” disputes “Most decisions are written down {unique}” — unresolved`·`Conditional assumption: “Most decisions are written down {unique}”`, 사실 줄 0, `Past official versions` 0; 공식 읽기 응답 키 정확히 `current, current_wording_version, past, read_at_micros, schema_version, topic_version`, 기록 키 정확히 `agreed_by, conditions, official_version, officialized_at_micros, officialized_by, topic_version, uncertainty, wording, wording_version`, 응답 텍스트에 UUID 정규식 0 → objection li의 `Open in exploration view` → `Exploration view` pressed, `#claim-{B}` in viewport → 컨설턴트·소유자 `noLeaks`에 `Observer private reason {unique}` 없음 → 소유자 claims·relations JSON이 기록과 같고(상태·검토 이력·이의 상태) S-02 주장 B가 `Conditional assumption`.
  2. 거부(`test.setTimeout(240_000)`): 공통 흐름에서 관찰자가 먼저 `Hold` → 미리보기 opener `aria-disabled="true"`(1.10 문구) → 관찰자 `Agree` 재표명 → 미리보기 → `page.route("**/*officialize_decision*")`가 요청 본문을 잡고 CLI `register(directory, topic, "Fence {unique}")`(Topic members, 사안 전진) 뒤 `route.continue()` → 응답 실패·서버 문구 `Context changed since you loaded it; reload to compare` → `#officialization-error` `Officialization was not recorded: the topic, the wording or the statements changed. Reload the decision and preview again.`, S-08 기존 무효화 alert, 공식 읽기 `current == null`·`past == []`, 공식 뷰 `No official content yet` → `expectTopicVersionOf`로 새 버전 {now} 확인 → 잡은 요청을 `topic_version: now`·새 command id로 관찰자 `replay` → 실패, 텍스트에 `Officializing requires explicit agreement from every related member on the current wording at the current topic version.` → 같은 본문을 컨설턴트 page에서 `replay` → `Only related members can officialize this decision.` → 두 관련 구성원 재정렬·재표명 → 관찰자 공식화 성공 `official_version 1`, 공식 뷰 `Decision wording v1 · Topic v{now}`, `#official-topic-fact` 0 → 성공 요청 본문을 그대로 `replay` → 같은 `official_version 1`, 공식 읽기 `past == []`.
  3. 공식 버전 이력(`test.setTimeout(240_000)`): 공통 흐름 → 소유자 공식화(`official_version 1`) → 소유자 `Revise wording`(`Officialize a two-team pilot {unique}`, 이유) → 관찰자 공식 뷰 실시간 `Official version 1 (current)`과 `#official-wording-fact` `Decision wording v2 is being discussed in S-08. The official content is still decision wording v1.` → 두 사람 v2 `Agree`(사안 버전 그대로라 정렬 유지) → 관찰자 공식화 `official_version 2` → 세 화면 공식 뷰 `Official version 2 (current)`, v2 문구, `#official-version-1` `Official version 1 · Decision wording v1 · Topic v{t} — replaced by official version 2`와 v1 문구 → CLI `register` fence → `#official-topic-fact` `Officialized at Topic v{t}. The topic is now at Topic v{t+1}.`, 공식 버전 2·1 내용이 그대로.
- `e2e/topic-workbench.spec.ts`·`partial-perspective.spec.ts`·`consensus.spec.ts`·`stale.spec.ts`·`withdrawal.spec.ts`·`kf2-demo.spec.ts` -- expected: 무변경 통과(빈 공식 뷰 두 줄, 미리보기 기존 줄 유지)
- 라이선스 deny와 NOTICE diff -- expected: exit 0(새 의존성 없음)
- `git diff --stat <baseline> -- crates/domain/tests/golden/` -- expected: 새 파일 1개만, 수정 없음

**Manual checks (if no CLI):**
- 공식화 batch를 로그나 테스트 출력으로 열어 expected version 목록이 사안·decision·공식·동의 표명 stream뿐이고 guard scope가 `All`인지 확인한다.
- 공식 기록이 없는 계정으로 S-02 Official view를 열어 기존 두 줄 외 새 문구가 없는지 확인한다.

## Auto Run Result

- 결과: built. 2026-11-02.
- 게이트(전부 통과): fmt, clippy(+s3/extract), workspace_test 1219 passed, local_blob, s3_blob, extraction, pg_ignored, conformance(memory/PG/Turso), xtask_verify, wasm_build, wasm_clippy, license, e2e_pg 76 passed, e2e_turso 76 passed.
- 리뷰: gpt-6.1-sol 리뷰어 1회, medium 1건(응답 유실 뒤 재시도 버튼이 라이브 갱신으로 사라짐)을 패치하고 브라우저 회귀 단계를 추가.
- 새 이벤트 `DecisionOfficialized` + golden 1개(기존 golden 변경 없음), 마이그레이션·의존성 없음.
