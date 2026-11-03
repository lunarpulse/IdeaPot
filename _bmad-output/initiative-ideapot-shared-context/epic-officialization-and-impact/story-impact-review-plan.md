---
title: 'S-09 영향 재검토 화면'
type: 'feature'
ticket: '7'
created: '2026-11-02'
status: 'built'
baseline_revision: 'eb4c0bd20d6c0786da83bf8164d4715acd8cbf5f'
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
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/architecture-ideapot-shared-context/architecture-ideapot-shared-context.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-inputs-and-change/story-objection-plan.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-inputs-and-change/story-invariant-impact-plan.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-inputs-and-change/story-s07-reason-plan.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-facilitation-depth/story-attention-list-plan.md'
warnings: ['oversized']
deferred: []
---

<intent-contract>

## Intent

**Problem:** 변경 원인은 이미 ledger에 있다: 자료 개정·철회·접근 상실(3.8, `TopicContextAdvanced.cause`), 이의 수용 정정(3.11 `ClaimCorrected`), 불변 조건 개정(3.13 `TopicInvariantRevised`·`ArtifactImpactRecorded`), 그리고 5.4의 `PremiseChanged`. 하지만 그 원인이 무엇에 닿았는지는 화면마다 조각으로만 보인다(S-07·S-08의 "No longer current"/"Not current" 사유 문장, S-02 주장 카드의 "Not current: cited evidence changed…", 5.1 공식 뷰 사실 줄, 5.4 전제 변경 목록, attention 항목). EXPERIENCE `impact-review`(S-09)·KF-3 2단계·에픽 Done-when 2가 요구하는 "바뀐 근거부터 원인→영향 순으로 영향받은 주장·본인 정렬·결정·공식 버전(과거/현재)·실행·사람과 이의의 상태·주체·이유, 과거 합의와 새 합의의 구분"을 한 곳에서 보는 표면이 없고, 5.8(재논의)·5.10(참여 범위 이의)이 붙을 자리도 없다.

**Approach:** 새 읽기 전용 화면 S-09를 별도 route `/topics/:topic_id/impact`(`Route::ImpactReview`)에 둔다. application의 새 `ImpactReviewService`가 사안 workbench snapshot **하나**(+ 반환 전 가벼운 `topic_access` 재확인 하나)에서 원인 있는 사안 맥락 변경을 **원천 이벤트 단위**로 묶고(같은 원천의 직접 원인과 5.4 전제 원인은 한 행), 행마다 보는 사람 권한 안에서 원인(무엇이·왜·누가) → 영향받은 주장 → 그 주장의 근거 이의(상태·제기자·이유·마지막 판정) → 본인 이해 확인 → 결정(전제로 확정/미확정, 변경 직전 합의) → 그때의 공식 버전(지금 현재/과거) → 그 공식 버전에 연결된 실행(5.3 상태·판단) → 연결 산출물 영향 사실(3.13) → 영향받은 사람(handle)을 계산한다. 화면 위에는 "현재 결정 상태"(현재 사안 버전의 합의 = 새 합의, 현재 공식 버전)를 두어 행마다의 "과거 합의"와 구분한다. 새 이벤트·저장·알림 종류는 없다. attention(4.7)의 변경 항목과 S-02·S-07·S-08·공식 뷰의 변경 기록에서 S-09로 가는 링크를 둔다.

## Boundaries & Constraints

**Always:**

- 사용자 결정(2026-11-01) 그대로: 제품 오너 = 사안 소유자(`TopicOpened.owner_id`), 사안당 결정 하나(결정별 무효화 정밀도는 deferred-work에 이미 있음), 실행 = 5.3 실행 항목 레코드, 전제 변경 = 5.4 `PremiseChanged`, 재논의 자동 열림은 5.8(이 엔트리 다음). 5.1·5.3·5.4의 이름(`DecisionOfficialized`, `OfficialContentService`, `OfficialState`/`evolve_official`, `execution` 모듈·`fold_executions`·`topic_owner`·`required_judges`·`round_status`·`operating_state`·`treated_as_irreversible`·`ExecutionStateWire`·`ReversibilityWire`·`RoundStatusWire`·`ExecutionJudgmentWire`, `agreement::premise`·`premise::recorded_changes`·`change_text`·`PremiseHit`, 5.3이 옮긴 `services::member_name`)은 계약이며 바꾸지 않는다.
- 저장 무변경: 새 이벤트·stream·migration·projection 열·port 메서드·`ChangeKind`·알림 분기·CLI 명령 없음. golden·event_wire·ledger_codec·PG/Turso topic_store·testkit `commit_memory`·conformance 무변경(읽기 전용 엔트리).
- 읽기(application 새 `crates/application/src/services/impact.rs`, AD-8):
  - `pub struct ImpactReviewService { reads: Arc<dyn WorkbenchReadPort>, access: Arc<dyn AccessReadPort>, content: Arc<dyn ContentStorePort>, clock: Arc<dyn ClockPort> }`, `new(reads, access, content, clock)`(5.1 `OfficialContentService`와 같은 모양, `#[allow(clippy::...)]` 없음).
  - `pub async fn impact_review(&self, viewer: Uuid, topic_id: Uuid) -> Result<(ImpactReview, LedgerPosition), WorkbenchError>` 순서: ① s1 = `workbench_snapshot(topic)`(없음 → `NotFound`) ② `AccessService::topic_decision(viewer, &s1.access)` 불허 → `NotFound`(비구성원 = 없는 사안) ③ 순수 `collect(viewer, &s1) -> ImpactFacts`(ledger 한 pass, 본문 읽기 0) ④ 본문 해석(`ContentStorePort::get`, 요청 안 `BTreeMap<(content_id, version), String>` 캐시로 같은 ref는 한 번만; 없으면 `Unavailable`) ⑤ 재확인 `AccessService::topic_access(viewer, topic)`(불허·없음 `NotFound`, `topic_version != s1.access.facts.version` → `Conflict`; 5.1 읽기와 같음) ⑥ position = `s1.access.authorization_position`. 두 번째 full snapshot은 없다.
  - `pub async fn read_reflected(&self, viewer, topic_id) -> Result<(ImpactReviewWire, LedgerPosition), WorkbenchError>` = 위 결과를 wire로 사상(`read_at_micros` = clock, 소유 문자열은 move).
  - application 타입 `ImpactReview { topic_id, topic_version, current: Option<ImpactCurrent>, changes: Vec<ImpactChange> }`, `ImpactChange { source_event_id: Uuid, causes: Vec<ChangeCause>, topic_versions: Vec<u64>, .. 아래 wire와 같은 내용 }`: id·원인은 application 타입에만 있고 wire로 나가지 않는다(5.8이 `ChangeCause.event_id`로 재논의를 붙인다).
- 변경 묶기(`collect`):
  - 원천 목록 = 기존 `context_reason::causes_since(viewer, &s1, 0, None)`(5.4가 중복 제거 키를 `(event_id, kind)`로 바꾼 뒤의 것)를 그대로 쓴다: 사안 stream의 원인 있는 `TopicContextAdvanced`와 `TopicInvariantRevised`. `ContextCause`에 `pub(crate) fn cause(&self) -> &ChangeCause`·`pub(crate) fn valid(&self) -> bool` 접근자만 더한다(동작 불변).
  - 한 변경 = 같은 `cause.event_id`(원천 이벤트)를 가진 원인들. `topic_versions` = 그 원인들의 사안 버전 오름차순, `topic_version` = 그 첫 값(DOM·wire 키, 사안 안 고유). 목록은 `topic_version` **내림차순**(최신 먼저). 원인 없는 사안 버전 변경(목적·핵심 질문·구성원·관련 지정·불변 조건 제안)은 행이 아니다(고정 안내 줄만).
  - 원인 종류: `MaterialRevised`·`MaterialWithdrawn`·`MaterialAccessLost`·`ClaimCorrected`·`InvariantRevised`·`PremiseChanged`. 원인이 `valid`가 아니거나 원천을 보는 사람이 볼 수 없으면(위조 carrier·숨은 자료) 그 원인은 `Unverified`로 바뀌고 그 원인에서 나오는 문장·주장·이의·자료 링크·변경자는 없다(5.4 `change_text`가 숨은 자료용 문장을 돌려주는 `PremiseChanged`는 그 문장만 쓴다).
- 행 내용(모두 s1에서, 원인 시점 = 그 변경의 원천 이벤트 index, `b` = `topic_version - 1`):
  - 원인 문장 `causes`(원인마다 하나, 원인 순서): `“{title}” changed from v{a} to v{b}.` / `“{title}” was withdrawn.` / `“{title}” has an unavailable original location.` / `“{claim}” was corrected after an objection: {prev} → {state}.` / `Invariant “{statement}” was revised to v{n}.` / 5.4 `change_text` 문장 그대로 / `Unverified` → `The topic context changed at Topic v{t}.`(`{claim}`·`{statement}` = `context_reason::excerpt` 160자, 이를 `pub(crate)`로; 상태 = `state_label`). `reason` = 자료 변경 이유 / 정정한 검토의 결과 본문 / 불변 조건 변경 이유(없으면 null). `changed_by` = 원천 이벤트 주체(`revised_by`·`withdrawn_by`·`reported_by`·`reviewer`·`revised_by`)의 `member_name`(현재 구성원 handle, 아니면 `a former member`; `Unverified`만이면 null). `material_id` = 원인 자료가 보는 사람에게 보일 때만(그 사람의 S-02 payload에 이미 있는 id).
  - 영향받은 주장 `claims`(사안 주장 기록 순서, 중복은 첫 역할만): 자료 원인 → 원인 시점에 그 자료를 현재 인용하던 주장(`CitesSource`); 정정 → 정정된 주장(`Corrected`, 이전·새 상태)과 원인 시점까지 기록된 `DependsOn`으로 그 주장에 기대는 결론(`DependsOnCorrected`); 전제 → 5.4 `RecordedPremiseChange.hit.path`의 첫 주장(`Premise`)과 나머지(`PremiseChain`); 불변 조건 → 없음. `state` = 현재 상태, `review` = 원인 뒤 그 주장의 `ClaimReviewed`가 있으면 `ReviewedSince`, 없으면 `ReviewNeeded`(`Corrected`는 `NotApplicable`).
  - 근거 이의 `objections`: 위 주장들에 걸린 모든 이의(기존 `objection_models(&s1, &allowed)`, 제기 순): 제기자(`member_name`), 이유 본문, 현재 상태(`Reviewing`/`Accepted`/`Unresolved`/`Rejected`), 마지막 판정(상태·판정자·`known_reason` 본문 또는 없음), `made_this_change` = Accepted 판정의 `review_event_id == source_event_id`. 인용 근거는 싣지 않는다.
  - 본인 이해 확인 `my_understanding`(보는 사람 자신의 `AlignmentRecorded`만): 원인 직전 마지막 확인의 사안 버전 `a`가 `b`이거나 그 확인의 `AlignmentInvalidated`가 이 원천을 원인으로 가질 때만 `{ checked_at_topic_version: a, checked_again_at_topic_version: 마지막 원인 버전 이상에서 한 가장 이른 확인 }`; 그 밖 null. 다른 구성원의 확인·무효화는 어떤 경로로도 읽지 않는다.
  - 결정 `decision`: 원인 직전(사안 버전 `b`)에 결정 문구가 있었을 때만. `wording_version` = 그때 현재 문구. `determined` = 같은 변경 안의 유효한 `PremiseChanged`의 `hit.wording_versions`가 그 문구를 포함; 그때 `premise_changes`(5.4 `change_text`)·`chain`(5.4 path 발췌). `before` = ledger를 원인 직전까지 접은 관련 구성원(`ideapot_domain::access::evolve_topic_access`)·문구(`agreement::evolve`)·표명 목록으로 계산한 기존 `agreement::consensus(related_b, Some(w), b, statements_b)` → `ImpactAgreementWire`(Consensus면 `agreed_by` = 그 관련 구성원 `member_name` 오름차순, 아니면 빈 목록).
  - 공식 버전 `official`: 원인 직전 현재였던 공식 기록(`OfficialState`, `topic_version ≤ b`인 마지막)만. `current` = 지금도 마지막 기록인가, `replaced_by` = 다음 기록 번호, `determined` = 같은 변경의 `PremiseChanged` hit가 그 기록의 `wording_version`을 포함.
  - 실행 `executions`: 5.3 `fold_executions(&s1)`에서 `registered.official_version == official.official_version`인 실행(번호 순): 이름 본문, 담당 `member_name`, `operating_state`, 가역성, `treated_as_irreversible`, `round_status(record, &required_judges(topic_owner(&s1)?, &s1.access.facts))`, 마지막 성립 판단, 완료 여부. 상태를 바꾸지 않는다(5.9).
  - 산출물 `artifacts`: `ArtifactImpactRecorded`(이 사안) 중 `cause.event_id == source_event_id`인 것 → `{ number, artifact_version }`, `number` = 이 사안에 처음 연결된 순서(1부터, `ArtifactLinkedToTopic` ledger 순). 산출물 id·제목·본문 없음.
  - 사람 `people`(현재 구성원만, handle 오름차순, 중복 병합): 현재 관련 구성원 전원(`related`) ∪ 위 실행의 담당(`assignee_of` 번호 목록) ∪ 위 실행이 있을 때 사안 소유자(`owner`, 5.3 필요한 판단자). 이전 구성원은 목록에 없다(행 안에서는 `a former member`).
  - `current`(변경이 하나 이상일 때만): 현재 문구가 있으면 `agreement` = 현재 관련·현재 문구·현재 사안 버전의 `consensus`(S-08과 같은 값), `official` = 마지막 공식 기록 `{official_version, wording_version, topic_version}`.
- wire(새 `crates/wire/src/impact.rs`, `lib.rs`에 `pub mod impact; pub use impact::*;`; 모두 `Serialize/Deserialize`; enum `rename_all = "snake_case"`; 선택 필드도 `null`로 항상 직렬화해 키 집합 고정; UUID는 `claim_id`와 보이는 `material_id`뿐):
  - `ImpactReviewWire { schema_version: u32 /*1*/, topic_version: u64, read_at_micros: i64, current: Option<ImpactCurrentWire>, changes: Vec<ImpactChangeWire> }`, `ImpactCurrentWire { agreement: Option<ImpactAgreementWire>, official: Option<ImpactOfficialRecordWire> }`, `ImpactAgreementWire { wording_version: u64, topic_version: u64, outcome: ImpactAgreementOutcomeWire /*agreement|no_agreement|too_few_related_members*/, related: u64, agree: u64, agreed_by: Vec<String> }`, `ImpactOfficialRecordWire { official_version, wording_version, topic_version }`.
  - `ImpactChangeWire { topic_version: u64, topic_versions: Vec<u64>, recorded_at_micros: i64, kinds: Vec<ImpactCauseKindWire>, causes: Vec<String>, reason: Option<String>, changed_by: Option<String>, material_id: Option<Uuid>, claims: Vec<ImpactClaimWire>, objections: Vec<ImpactObjectionWire>, my_understanding: Option<ImpactUnderstandingWire>, decision: Option<ImpactDecisionWire>, official: Option<ImpactOfficialWire>, executions: Vec<ImpactExecutionWire>, artifacts: Vec<ImpactArtifactWire>, people: Vec<ImpactPersonWire> }`; `ImpactCauseKindWire { MaterialRevised, MaterialWithdrawn, MaterialAccessLost, ClaimCorrected, InvariantRevised, PremiseChanged, Unverified }`.
  - `ImpactClaimWire { claim_id: Uuid, claim: String, state: String, previous_state: Option<String>, role: ImpactClaimRoleWire /*cites_source|corrected|depends_on_corrected|premise|premise_chain*/, review: ImpactClaimReviewWire /*review_needed|reviewed_since|not_applicable*/ }`; `ImpactObjectionWire { claim_id: Uuid, claim: String, raised_by: String, reason: String, status: ImpactObjectionStatusWire /*reviewing|accepted|unresolved|rejected*/, resolution: Option<ImpactResolutionWire { status, resolved_by: String, reason: Option<String> }>, made_this_change: bool }`; `ImpactUnderstandingWire { checked_at_topic_version: u64, checked_again_at_topic_version: Option<u64> }`; `ImpactDecisionWire { wording_version: u64, determined: bool, premise_changes: Vec<String>, chain: Vec<String>, before: ImpactAgreementWire }`.
  - `ImpactOfficialWire { official_version: u64, wording_version: u64, topic_version: u64, current: bool, replaced_by: Option<u64>, determined: bool }`(5.8이 `#[serde(default, skip_serializing_if = "Option::is_none")] reconsideration: Option<u64>`를 더한다). `ImpactExecutionWire { number: u64, name: String, assignee: String, state: ExecutionStateWire, reversibility: ReversibilityWire, treated_as_irreversible: bool, round_status: RoundStatusWire, held: Option<ExecutionJudgmentWire>, completed: bool }`(5.3 enum 재사용 — 5.9가 정지 상태를 더하면 컴파일러가 S-09 사상을 강제). `ImpactArtifactWire { number: u64, artifact_version: u32 }`, `ImpactPersonWire { handle: String, owner: bool, related: bool, assignee_of: Vec<u64> }`.
  - attention 링크 대상: `crates/wire/src/attention.rs`에 `#[derive(Default)] enum AttentionScreenWire { #[default] Topic, Impact }`(snake_case)와 `AttentionLinkWire`의 `#[serde(default, skip_serializing_if = "AttentionScreenWire::is_topic")] pub screen: AttentionScreenWire`(기존 링크 JSON 바이트·키 그대로).
- 서버 함수(새 `crates/web/src/impact.rs`, `lib.rs`에 `mod impact`): `read_impact_review_reflected(topic_id: String, minimum: Option<String>) -> ReflectedReadWire<ImpactReviewWire>`(principal 없음·파싱 불가 → `not found`, `WorkbenchError` Display 그대로, `crate::live_updates::reflected`)와 서버 테스트용 비반영 `read_impact_review(topic_id)`(cfg server, 5.1 `read_official_content`와 같은 형태). 서비스 생성은 5.1 `official.rs`의 `service()`와 같은 app_state 필드.
- 화면 위치: `crates/web/src/routes.rs` `Route`에 `#[route("/topics/:topic_id/impact")] ImpactReview { topic_id: String }`(`crate::impact::ImpactReview`), 사안 화면(`Topic`)의 "Sharing settings" 링크 뒤에 `Link { to: Route::ImpactReview { .. }, id: "impact-review-link", "Impact review (S-09)" }`. 사안 화면 자체에는 S-09 읽기를 더하지 않는다.
- UI·DOM 규칙: 목록은 `ol/ul/li`, `article` 금지. 새 `role="status"`·`role="alert"`는 로딩·읽기 실패에서만(이 화면에는 사용자 명령이 없다). 존재하는 것만 렌더한다: 비어 있는 절(주장·이의·결정·공식·실행·산출물·본인 확인)은 heading까지 통째로 없고, 5.8·5.9·5.10 몫의 자리표시 문구("Reconsideration…", "Stopped pending…", "Participation objections…")는 없다.
- 정확한 화면 문구(e2e가 그대로 쓴다; `{utc}` = `crate::workbench::utc()`):
  - 머리: `main` 안 `Link` `← Topic`(→ `/topic/{id}`), `section#impact-review data-component="impact-review" data-hydrated aria-labelledby="impact-review-heading"`, h1#impact-review-heading `Impact review`, `p#impact-review-scope` `Changes with a recorded cause in this topic, newest first, each followed by what it affects. You see only what your access allows; other members' understanding checks are never shown.`, `div data-reflected-cursor`, 버튼 `Reload impact review`, `p` `Topic v{n} · Read at {utc}`, `p#impact-review-uncaused` `Topic changes without a recorded cause (purpose, key questions, members and relatedness) also make earlier statements and understanding checks not current. They are not listed here.`
  - 상태: 로딩 `p role=status` `Loading impact review…`; 읽기 실패 `p role=alert` `Impact review could not be loaded.` + 버튼 `Retry impact review`; `not found` → `p role=alert` `Topic unavailable`(다른 내용 없음). 변경 없음: `p#impact-review-empty` `No changes with a recorded cause in this topic yet. Material revisions, withdrawals and lost original locations, corrected claims, invariant revisions and premise changes appear here.`
  - 현재 결정 상태(`current`가 있을 때, `section#impact-current aria-labelledby="impact-current-heading"`, h2 `Current decision state`): 문구 없음 `No decision wording yet.`; `p#impact-current-agreement` = `New agreement: every related member agreed on decision wording v{w} at Topic v{n}.` + `p` `Agreed by: {a, b}` / `No agreement at Topic v{n} yet: {k} of {r} related members agreed on decision wording v{w}.` / `No agreement at Topic v{n} yet: a decision needs at least two related members.`; `p#impact-current-official` `Current official version {o}: decision wording v{w}, officialized at Topic v{x}.` / `No official content yet.`; 링크 `Open decision and consensus (S-08)`(→ `/topic/{id}#decision`).
  - 변경 목록 `ol#impact-changes`, 행 `li id="impact-change-v{t}" data-change-kinds="{kind …}"`(snake_case 공백 구분): h2 `Change at Topic v{t}`(버전이 둘 이상이면 `Change at Topic v{t}–v{t'}`); `ul#impact-change-v{t}-causes` li 원인 문장; 있으면 `p#impact-change-v{t}-reason` `Reason: {reason}`; 있으면 `p#impact-change-v{t}-by` `Changed by {handle} · {utc}`; `material_id`가 있으면 링크 `Open the source in the topic workbench`(→ `/topic/{id}#material-{material_id}`).
  - h3 `Affected claims` + `ul#impact-change-v{t}-claims` li `data-claim-role="{role}"`: `“{claim}” — {state}. Cites the changed source.` / `“{claim}” — corrected from {prev} to {state}.` / `“{claim}” — {state}. Depends on the corrected claim.` / `“{claim}” — {state}. Decision premise.` / `“{claim}” — {state}. In the premise chain of the decision.` + ` Review needed.`/` Reviewed since this change.`(`not_applicable`이면 없음) + 링크 `Open claim`(→ `/topic/{id}#claim-{claim_id}`).
  - h3 `Objections on these claims` + `ul#impact-change-v{t}-objections` li `data-objection-status="{status}"`: `Objection by {raised_by} to “{claim}”: {reason} — {under review|accepted|unresolved|rejected}.` + 판정이 있으면 `p` `{Accepted|Unresolved|Rejected} by {resolved_by}: {reason}.`(이유 없음 `… by {resolved_by}. No reason recorded.`) + `made_this_change`면 `p` `Accepting this objection made this change.`
  - h3 `Your understanding` + `p#impact-change-v{t}-my-understanding` `Your understanding check at Topic v{a} no longer counts after this change.` + `You checked again at Topic v{c}.` / `Check your understanding again at Topic v{n}.` + 링크 `Open understanding and stance (S-07)`(→ `/topic/{id}#understanding`).
  - h3 `Decision` + `div#impact-change-v{t}-decision`: `p#impact-change-v{t}-decision-impact` `Determined: this change reaches a premise of decision wording v{w}.`(+ `ul` li 전제 문장, chain이 2개 이상이면 `p` `Chain: “{a}” → “{b}” → …`) / `Undetermined: no premise of decision wording v{w} is linked to this change. Statements and understanding checks from before Topic v{t} no longer count because the topic context changed.`; `p#impact-change-v{t}-past-agreement` `Past agreement: every related member agreed on decision wording v{w} at Topic v{b}. It does not count after this change.` + `p` `Agreed by: {a, b}` / `Before this change there was no agreement on decision wording v{w} at Topic v{b}: {k} of {r} related members agreed.` / `Before this change there was no agreement on decision wording v{w} at Topic v{b}: a decision needs at least two related members.`
  - h3 `Official content` + `ul#impact-change-v{t}-official` li `id="impact-change-v{t}-official-{o}" data-official-state="current|past"`: `Official version {o} was the current official content when this change happened: decision wording v{w}, officialized at Topic v{x}.` + `It is still the current official version.` / `It is a past official version now; official version {m} replaced it.` + `Determined: this change reaches a premise of its decision wording.` / `Undetermined: no premise of its decision wording is linked to this change.`
  - h3 `Executions` + `p` `Execution states are separate from agreement and official content.` + `ul#impact-change-v{t}-executions` li `id="impact-change-v{t}-execution-{n}" data-execution-state="{5.3 state}"`: `Execution {n}: {name}`, 5.3 상태 줄 문구 그대로(`Execution state: Not judged` …), 5.3 가역성 문구(`Reversible`/`Irreversible`/`Unclassified — treated as irreversible`), 판단 `Judgment holds: {Maintain|Restrict|Stop|Resume}.` / `Judgment pending.` / `No judgment recorded.`, 완료면 `Progress: Completed`, `Assignee: {assignee}`, 링크 `Open execution (S-02)`(→ `/topic/{id}#execution-{n}`).
  - h3 `Linked artifacts` + `ul#impact-change-v{t}-artifacts` li `Linked artifact {k}, version {v}: marked affected by this change. The artifact itself is unchanged.`
  - h3 `Affected people` + `ul#impact-change-v{t}-people` li `{handle} — {roles}`, roles를 `; `로 이음(순서 고정): `topic owner and required judge for the affected executions`, `related member: statements and understanding checks before Topic v{t} do not count`, `assignee of Execution {n}`(여럿이면 `assignee of Executions {a}, {b}`).
- 다른 화면의 S-09 링크(새 읽기 0, 링크 텍스트 `Review the impact (S-09)`, 대상 `/topics/{id}/impact`):
  - attention(4.7, `attention/items.rs`): C1 `understanding_outdated`, C2 `claim_review_needed`(원인 있는 변경일 때만 — Only-me 개정 사유는 S-09 변경이 아니므로 링크 없음), C4 `statement_not_current`, 5.4 D6 `decision_premise_changed`의 `links` **끝에** `AttentionLinkWire { label: "Review the impact (S-09)", anchor, screen: Impact }`를 더한다. anchor = 새 `impact::change_anchor(viewer, s0, cause_event_id) -> Option<String>`(`impact-change-v{t}`, s0에서 `causes_since`로 계산, 추가 읽기 0); C1 = 마지막 원인, C2 = 그 자료 원천 이벤트, C4 = 자기 표명 버전 뒤 첫 원인, D6 = 마지막 전제 변경 원인; 찾지 못하면 `impact-review`(화면 머리). 기존 링크·문구·item key·D1·D4·D5·이견·반박·전문가 항목은 그대로.
  - web `attention.rs` `link_href`: `screen == Impact`면 S-01·S-02 모두 `/topics/{topic_id}/impact#{anchor}`, 그 밖 기존 규칙.
  - S-07 무효화 사유 영역(`understanding.rs`, "No longer current"/generic 사유가 있을 때)의 끝에 `a#understanding-impact-link`; S-08 `Not current` 절(`agreement.rs`) 끝에 `a#decision-impact-link`; 5.4 `#decision-premise-changes` 뒤 `a#decision-premise-impact-link`; 공식 뷰(`official.rs`)의 `#official-topic-fact`·5.4 `#official-premise-status`가 있을 때 그 뒤 `a#official-impact-link`; S-02(`workbench.rs`)의 불변 조건 `Change history` 버전 2 이상 li, 자료 철회·접근 상실 줄, 주장 `Not current: cited evidence changed…` 줄 뒤에 같은 링크. 모두 기존 문구·순서를 바꾸지 않고 링크만 덧붙인다.
- 실시간·성능: `ImpactReview`는 `use_minimum(Some(topic), &[ChangeKind::Topic, ChangeKind::Claim, ChangeKind::Agreement, ChangeKind::Understanding, ChangeKind::Execution])`로 다시 읽고 `minimum`이 있으면 300 ms 기다린다(4.7·5.3과 같음). S-09 route가 열린 동안만 mount된다. 요청당 projection 읽기 = `workbench_snapshot` 1 + `topic_access` 1. 사안 화면·attention·S-07·S-08·공식 뷰의 요청 수와 live 종류 목록은 바뀌지 않는다.
- 첫 진입 스크롤: 첫 성공 렌더 뒤 한 번만 `location.hash`가 `impact-change-v`로 시작하고 그 요소가 있으면 `scroll_into_view`(cfg web, 5.1 `detail_scroll_pending`과 같은 1회 소비); live 재읽기는 스크롤하지 않는다.
- AI(AD-5·AD-9): S-09는 `ContextAssembler` 입력·`EvidenceUsed`·S-04 공유가 아니고 AI 파생물·비공개 세션·5.6 제안을 읽거나 보이지 않는다.
- README에 S-09 문단(route, 무엇을 묶어 보이는지, 미확정 규칙, 링크)과 e2e 목록·수를 갱신한다.

**Never:**

- 다른 구성원의 이해 확인·입장·표명 이유·비공개 자료·AI 세션·볼 수 없는 자료의 제목·id·존재를 어떤 DTO·DOM·접근성 이름·오류에도 담지 않는다. 비구성원·없는 사안·파싱 불가 id를 서로 구별 가능하게 만들지 않는다.
- 구성원·계정·이벤트·결정·표명·이의·실행·산출물·content UUID를 wire·DOM에 싣지 않는다(`claim_id`·보이는 `material_id`만). 이전 구성원에 `handle()`의 UUID fallback을 쓰지 않는다.
- 영향을 추측해 확정하지 않는다: 결정·공식 버전의 영향은 5.4 전제 hit가 있을 때만 `Determined`, 그 밖은 `Undetermined`. 텍스트·시각·AI로 주장·산출물 연결을 추론하지 않는다.
- 이벤트를 쓰거나 상태를 바꾸지 않는다(재논의 열기 5.8, 실행 정지 5.9, 참여 범위 이의 5.10, 산출물 갱신 epic 7). S-09에 명령·폼을 두지 않는다.
- 사안 화면·attention 읽기에 snapshot을 더하지 않는다. 요청당 두 번째 full snapshot을 두지 않는다. 새 `ChangeKind`·알림 분기를 만들지 않는다. `#[allow(clippy::...)]`를 새로 붙이지 않는다.
- 기존 golden·이벤트 바이트·attention 기존 링크와 문구·item key·S-07/S-08/공식 뷰/S-02 기존 문구·순서를 바꾸지 않는다. 기존 e2e spec의 단정을 바꾸지 않는다.

## I/O & Edge-Case Matrix

| Scenario | Input / State | Expected Output / Behavior | Error Handling |
|----------|--------------|---------------------------|----------------|
| 자료 개정 | 공식 v1·실행 1(비가역, 담당 관찰자)·주장 A가 Topic members 자료 M 인용, M 개정 | 행 `v{t}` 1개: `MaterialRevised`, 원인·이유·변경자, A(`CitesSource`, `review_needed`), A의 이의, 결정 `Undetermined`·`Past agreement … v{t-1}`, 공식 v1 current, 실행 1, 사람(관련 2 + 담당·소유자) | 없음 |
| 철회·접근 상실 | M 철회 / 원래 위치 상실 | 같은 구조, 원인 문장 `was withdrawn`/`has an unavailable original location` | 없음 |
| 이의 정정 | 주장 B에 이의 Accepted 정정, C `DependsOn` B | `ClaimCorrected` 행: B(`Corrected`, 이전→새), C(`DependsOnCorrected`), 이의 `accepted`·판정자·이유·`made_this_change` | 없음 |
| 불변 조건 개정 | I 개정, 산출물 버전 1이 I에 연결 | `InvariantRevised` 행: 문장·이유, 주장 절 없음, `Linked artifact 1, version 1 …` | 없음 |
| 전제 변경 | 결정 v1 전제 P, P DependsOn Q, Q 상태 검토(5.4) | `PremiseChanged` 행: 5.4 문장, P(`Premise`)·Q(`PremiseChain`), 결정·공식 `Determined` + Chain | 없음 |
| 겹치는 원인 | 사슬이 인용한 M 개정(사안 +2) | 행 하나 `v{t}`(`topic_versions [t, t+1]`, kinds 2, heading `v{t}–v{t+1}`), 결정 `Determined` | 없음 |
| 원인 없는 전진 | 핵심 질문·구성원·관련 지정·목적 개정 | 행 없음(안내 줄만), 현재 결정 상태는 갱신 | 없음 |
| Only-me | 관찰자 Only-me 자료 개정(공유 포함) | 누구의 S-09에도 행 없음, 그 제목 없음 | 없음 |
| 다른 사안 | 사안 B의 변경 | 사안 A의 S-09 무변화 | 없음 |
| 결정·공식 없음 | 결정 전·공식 전 변경 | 그 행에 결정/공식/실행 절 없음(사람은 관련 구성원만) | 없음 |
| 재공식화 | 변경 뒤 재합의·공식 v2 | 그 행의 공식 v1 `past`·`replaced by 2`; 현재 결정 상태 `New agreement …`·`Current official version 2` | 없음 |
| 본인 확인 | 소유자 확인 v{t-1}, 컨설턴트 확인 없음 | 소유자만 `Your understanding check …`; 재확인 뒤 `You checked again at Topic v{c}.`; 컨설턴트 절 없음 | 없음 |
| 두 권한 | 관련 A·비관련 C | 두 JSON이 `read_at_micros`·`my_understanding` 외 같음 | 없음 |
| 이전 구성원 | 이의 제기자·담당 제거 | 행 안 `a former member`, 사람 목록에서 빠짐, UUID 없음 | 없음 |
| 위조 원인 | raw로 주입한 잘못된 carrier | `Unverified`, `The topic context changed at Topic v{t}.`, 세부 없음, 결정 `Undetermined` | 없음 |
| 비구성원 | 비구성원·없는 사안·파싱 불가 id | 같은 응답, 읽기 1회 | NotFound("not found") |
| 읽는 중 변화 | 재확인에서 제거 / 사안 전진 | 결과 없음 | NotFound / Conflict |
| attention 링크 | 변경 뒤 C1·C2·C4·D6 항목 | 링크 끝에 `Review the impact (S-09)` → `/topics/{id}/impact#impact-change-v{t}` | 없음 |
| 옛 데이터 | 원인 없는 옛 ledger | 행 없음, 오류 없음 | 없음 |

</intent-contract>

## Code Map

- `crates/application/src/services/impact.rs`(새) -- `ImpactReviewService`(new·`impact_review`·`read_reflected`), 순수 `collect`(변경 묶기·주장·이의·본인 확인·과거 합의·공식·실행·산출물·사람), 본문 캐시, `change_anchor`, application 타입 `ImpactReview`·`ImpactCurrent`·`ImpactChange`
- `crates/application/src/services/mod.rs`(`pub mod impact`), `crates/application/src/lib.rs`(re-export `ImpactReviewService`·`ImpactReview`·`ImpactChange`·`ImpactCurrent`)
- `crates/application/src/services/context_reason.rs` -- `ContextCause::{cause, valid}` 접근자, `excerpt`를 `pub(crate)`(5.4가 이미 열었으면 그대로); 동작 불변
- `crates/application/src/services/attention/items.rs` -- C1·C2·C4·D6에 S-09 링크(끝에 추가), `link` helper에 screen 인자 또는 `impact_link(anchor)` helper
- 재사용(무변경, 호출만) -- `services/workbench.rs`의 `objection_models`·`state_label`, `services/access.rs`의 `material_visible`·`topic_access`, `services/ai_impact.rs`의 `authorized_claim_correction`·`authorized_invariant_revision`, `services/context_reason.rs`의 `material_source`·`causes_since`, 5.3 `services/execution.rs`의 `fold_executions`·`topic_owner`, 5.4 `services/premise.rs`의 `recorded_changes`·`change_text`, `services::member_name`(5.3), domain `agreement::{evolve, evolve_official, consensus}`·`access::evolve_topic_access`·`execution::{required_judges, round_status, operating_state, treated_as_irreversible}`
- `crates/wire/src/impact.rs`(새), `crates/wire/src/lib.rs`(모듈), `crates/wire/src/attention.rs`(`AttentionScreenWire`·`AttentionLinkWire.screen`), `crates/wire/tests/envelope_round_trip.rs`(키 집합·enum 문자열·기존 링크 바이트)
- `crates/web/src/impact.rs`(새) -- 서버 함수 2개, `ImpactReview` 컴포넌트, 행 렌더 함수, 1회 스크롤, 렌더 테스트
- `crates/web/src/lib.rs`(`mod impact`), `crates/web/src/routes.rs`(`Route::ImpactReview`, 사안 화면 `#impact-review-link`), `crates/web/src/attention.rs`(`link_href`·테스트), `crates/web/src/understanding.rs`·`agreement.rs`·`official.rs`·`workbench.rs`(S-09 링크만), `crates/web/src/execution.rs`(5.3 상태·가역성 문구 함수를 `pub(crate)`로 열어 재사용; 5.3 구현에 그런 함수가 없으면 `state_text(&ExecutionStateWire)`·`reversibility_text(&ReversibilityWire)`로 추출하고 5.3 화면도 그것을 쓴다)
- 테스트 -- `crates/application/tests/impact_review.rs`(새), `crates/application/tests/attention.rs`(새 링크), `crates/server/tests/impact_review_access.rs`(새)
- `e2e/impact-review.spec.ts`(새), `e2e/support.ts`(helper), `e2e/invariant-impact.spec.ts`(로컬 `importArtifact`를 support로 옮긴 import 변경만, 단정 불변), `e2e/playwright.config.ts` testMatch(`existing`), `README.md`

## Tasks & Acceptance

**Execution:**

- [ ] application -- `services/impact.rs` 전부, `context_reason` 접근자, re-export; attention C1·C2·C4·D6 링크; 묶기·주장·이의·본인 확인·과거 합의·공식·실행·산출물·사람 규칙은 순수 `collect`에 두고 서비스는 snapshot·본문·재확인만
- [ ] tests(application `impact_review.rs`, memory) -- I/O 표 전 행; 원천 묶기(겹침 = 행 1·버전 2·kinds 2, 같은 kind 사안·정렬 carrier 병합), 최신 먼저 정렬, 주장 역할·순서·중복 제거, `review_needed`/`reviewed_since` 경계(원인 직후 검토), 이의 상태 4종·판정 이유 없음·`made_this_change`, 본인 확인 3경우(직전 확인·무효화 원인·확인 없음)와 재확인 버전, 과거 합의 3결과(합의·불합의·관련 2명 미만, 원인 직전의 관련 집합으로 계산 — 원인 뒤 관련 추가가 과거 합의를 바꾸지 않음), 공식 current/past·`replaced_by`·`determined`, 실행 필터(그 공식 버전만)·5.3 상태 사상, 산출물 번호(연결 순)·다른 원천 제외, 사람 병합·이전 구성원 제외; 프라이버시(C 결과 == A 결과에서 `my_understanding`만 다름, 모든 UUID ∈ {claim ids, 보이는 material ids}, Only-me 제목·표명 이유·정렬 이유 문자열 없음); 비구성원 응답 == 없는 사안 응답; 재확인 제거 → `NotFound`, 전진 → `Conflict`, position = s1; port 호출 기록 reader로 요청당 `workbench_snapshot` 1·`topic_access` 1, 같은 `ContentRef` get 1회; `attention.rs` -- C1·C2·C4(·D6) 링크 끝 `screen: Impact`·anchor, Only-me C2 링크 없음, 기존 링크·item key·D1·D4 불변
- [ ] wire -- `impact.rs` DTO·enum, attention screen; round-trip, 키 집합(선택 필드 `null` 포함), `screen` 기본값이면 기존 `AttentionLinkWire` JSON 바이트와 같음
- [ ] server -- `impact_review_access.rs`(관련 A=소유자·관련 B·비관련 C·비구성원 D, 자료 개정 1건·공식 v1·실행 1: 미인증 `not found`; D 응답 == 무작위 사안 UUID 응답; A·B·C 응답이 `read_at_micros`·`my_understanding` 외 같음, 키 집합 고정, UUID 정규식 결과 ⊆ {claim id, material id}; B의 Only-me 개정 뒤 세 사람 `changes` 수 불변·그 제목 없음; 다른 사안 변경이 A 결과에 없음)
- [ ] web -- 서버 함수, route·사안 화면 링크, `ImpactReview` 렌더, `link_href`, S-07·S-08·공식 뷰·S-02 링크; 렌더 테스트: 빈 상태·안내 줄, 행 전체(원인 7종 문장·heading 범위 표기), 주장 역할 5·검토 3, 이의 상태 4·판정·`made_this_change`, 본인 확인 2문구, 결정 확정/미확정·과거 합의 3, 공식 current/past, 실행(5.3 문구·가역성 3·판단 3), 산출물, 사람 roles 조합, 빈 절은 heading까지 없음, `article` 없음, status/alert 기본 부재, `a former member`, 5.8·5.9·5.10 자리표시 문구 없음; `link_href` Impact 두 위치
- [ ] e2e·README -- 아래 Verification spec 3개, `e2e/support.ts` helper(`impactReview(page)` = `[data-component="impact-review"]`, `impactChange(page, t)` = `#impact-change-v{t}`, `openImpactReview<T>(page, topic)` = 이동 후 `data-reflected-cursor`로 적용된 읽기를 돌려줌(5.1 `openOfficialView` 방식), `impactRead<T>(page, accept)` = 다음 반영 읽기 대기, `importArtifact(directory, as, body)`·`linkArtifact(directory, as, artifact, topic, invariant)`(invariant-impact.spec에서 옮김)), config 등록, README

**Acceptance Criteria:**

- Given 공식 v1과 비가역 실행이 있는 사안에서 결정 전제와 무관한 Topic members 자료를 개정하면, when 세 구성원이 S-09를 열면(이미 열려 있으면 새로고침 없이), then 원인→영향 순으로 영향받은 주장·그 이의의 상태·주체·이유·결정 `Undetermined`·변경 직전 과거 합의·그때 현재 공식 버전·연결 실행·사람이 보이고, 본인 확인 줄은 확인했던 사람에게만 보이며, 화면 위 현재 결정 상태는 재합의 전 `No agreement …`, 재합의 뒤 `New agreement …`로 바뀌고 행의 과거 합의 줄은 그대로다.
- Given 5.4 전제 사슬에 닿는 변경, when S-09를 보면, then 결정과 그 공식 버전이 `Determined`와 전제 문장·Chain으로 보이고, 같은 원천의 직접 원인과 전제 원인은 한 행이다.
- Given 관련·비관련·비구성원, when 같은 사안의 S-09를 읽으면, then 구성원은 자기 확인 외 같은 내용을, 비구성원은 없는 사안과 같은 `Topic unavailable`을 받고, 응답·DOM에 claim·보이는 자료 id 외 UUID와 비공개 내용이 없다.
- Given 변경 원인이 있는 attention 항목, when 링크 `Review the impact (S-09)`를 누르면, then S-09의 해당 행으로 이동한다.
- Given 기존 ledger·golden, when 테스트를 돌리면, then 저장 바이트·기존 화면 문구·attention 기존 링크가 그대로이고 기존 e2e(`attention-list`·`epic-facilitation-depth`·`consensus`·`officialization`·`execution-records`·`premise-links`·`stale`·`withdrawal`·`objection`·`invariant-impact`·`s07-reasons`·`topic-workbench`·`kf2-demo`)가 단정 변경 없이 통과한다.
- Given PG·Turso compose, when 등록된 e2e 전체를 돌리면, then 모두 통과한다(5.1·5.3·5.4·5.5·5.6 반영 뒤 기준 36 spec, stack당 91 test).

## Implementation Notes

- `ImpactReviewService`는 사안 snapshot 하나에서 원천 이벤트별 구조적 사실을 수집하고 요청 범위 본문 캐시로 문장을 해석한 뒤, 가벼운 접근 재확인 하나로 반환 권한과 사안 버전을 확인한다. 원천 식별자는 application 모델에만 남기고 wire에서는 첫 사안 버전과 허용된 주장·자료 식별자만 사용한다.
- 실제 5.4 구현의 `causes_since`에는 이미 접은 전제 변경 목록 인수가 있으므로 같은 목록을 전달한다. attention anchor 계산도 attention 요청이 이미 보유한 전제 변경 목록과 snapshot을 재사용한다.
- 본문 캐시는 기존 `ContentStorePort`를 감싸 전제 설명(`change_text`/`changes_wire`)까지 공유한다. 따라서 원인·주장·이의·전제 설명에서 같은 `ContentRef`를 다시 참조해도 하위 content get은 한 번이다.
- 판정의 `status`는 별도 enum을 늘리지 않고 `ImpactObjectionStatusWire`를 재사용한다. 실제 판정에서 가능한 값은 accepted·unresolved·rejected이며 application 사상은 기존 domain 판정값을 그대로 따른다.
- 별도 S-09 route에서만 5종 변경 알림을 받아 300 ms 뒤 다시 읽는다. 기존 사안 화면에는 링크만 추가했고 새 상시 읽기·placeholder·저장 이벤트는 없다. 기존 5.3 web의 상태·가역성 문구 함수가 이미 있어 가시성만 열어 공용으로 사용했다.
- application 영향 검토 18개·attention 27개·전제 연결 17개, wire round-trip 57개, server feature의 web 단위 테스트 193개(+ presence 5개), 서버 접근 테스트 1개가 통과했다. workspace check, fmt check, workspace clippy 및 wasm32 web clippy도 통과했다. 실행 로그는 `/tmp/ideapot-impact57-20261102/`에 보관한다.
- 검증 중 새 fixture의 Verified fact 생성에 필요한 review result를 보완했다. 공유한 Only-me 자료는 기존 규칙상 공유 중 개정할 수 없어, 공유 상태에서 S-09 불변을 확인하고 공유 중단 후 개정하는 실제 명령 흐름으로 검증했다.
- PG compose 이미지는 한 번 빌드(578.5초)한 뒤 새 `impact-review` 3개와 요청된 12개 회귀 spec을 각각 별도 실행해 모두 통과했다. 계획에 적힌 추가 `epic-facilitation-depth`·`stale`·`withdrawal`·`kf2-demo`도 같은 이미지로 별도 실행해 통과했다. 총 17회 실행·46개 test 실행(서로 다른 test 42개)이며 `stale.spec.ts` 선택이 `ai-stale.spec.ts` 4개도 함께 선택했다. 기존 spec 단정은 수정하지 않았다.
- 전용 compose project `ideapot-impact57-pg-20261102`의 컨테이너·볼륨·네트워크는 검증 후 제거했다. 전체 PG/Turso 91개 suite, workspace 전체 test, 라이선스 gate는 implementer의 targeted-only 정책에 따라 실행하지 않았다. 저장·golden·의존성 변경이 없어 persistence conformance는 해당하지 않는다. 계획 상태는 요청대로 `in-progress`를 유지했다.
- 후속 리뷰 정정: 이의 read model을 `raised_event_id`로 색인한 뒤 snapshot의 `ObjectionRaised` ledger 순서에 결합해 제기 순서를 보존했다. UUID 순서를 역전한 3개 이의 regression을 추가했다. C2 링크는 원천의 실제 S-09 anchor가 있을 때만 추가하며, 공유 여부와 무관한 Only-me 철회·접근 상실에는 추가하지 않는다.
- 접근 경합 regression은 첫 본문이 아니라 마지막 hydration인 실행 이름 fetch를 중단한 상태에서 실제 구성원 제거·자료 개정을 실행한다. 중단 중 재확인 0회, 반환 전 재확인 1회 및 모든 content fetch 뒤의 최종 접근 읽기 순서를 확인한다. 보완 후 application 영향 검토 19개·attention 28개·전제 연결 17개·서버 접근 1개가 통과했고 fmt·workspace check·workspace/wasm clippy도 통과했다. 후속 로그: `/tmp/ideapot-impact57-review-20261102/`.
- 후속 attention 동작 변경을 반영해 PG 이미지를 다시 한 번 빌드(441.4초)하고 전용 project에서 `impact-review.spec.ts`(3개, browser 33.1초)·`attention-list.spec.ts`(3개, browser 40.5초)를 별도 실행해 모두 통과했다. 시작 11.6초와 테스트/종료 시간을 분리 기록했고 검증 전·후 `down -v`로 해당 project만 정리했다. 새 저장·golden·의존성 변경은 없다.



## Plan Change Log

- 실제 코드의 전제 변경 wire 필드는 `text`·`path`이므로 계획의 전제 문장·사슬 출력에 이를 사용한다. 저장 계약·사용자 표시 계약은 바꾸지 않는다.
- 5.3 실행의 application wire 변환 함수 3개를 `pub(crate)`로 열어 S-09가 기존 전단사 상태·가역성·판단 사상을 그대로 재사용하게 했다. 새 상태를 추가하면 기존 함수의 exhaustive match가 함께 강제된다.
- `linkArtifact` helper는 파일을 읽거나 쓰지 않는 CLI link 명령이라 사용하지 않는 directory 인수 없이 `(as, artifact, topic, invariant)`로 두었다. `importArtifact`는 승인된 `(directory, as, body)` 모양으로 추출했으며 기존 invariant spec의 단정은 그대로다.
- 공식화 전에 불변 조건·전제 setup이 필요한 e2e 시나리오 2·3은 새 사안을 자체 생성하는 `officialTopic` 대신 그 helper가 쓰는 기존 `setupDecisionTopic`·`agreeOnWording`·`openPreview`·`officialize`를 조합했다. Accepted 정정에는 기존 규칙대로 읽을 수 있는 공개 근거를 제공했다.
- 후속 리뷰의 세 지적은 승인 계약 자체를 바꾸지 않고 구현·회귀 검증을 바로잡았다. 공용 `objection_models`의 기존 UUID 정렬은 다른 화면에 영향을 주지 않도록 유지하고 S-09에서만 ledger 순서로 결합한다. C1·C4·D6의 화면 머리 fallback과 기존 attention item key·기존 링크는 유지한다.



## Review Triage Log

- 읽기 모델·wire·attention 검토: 확인된 결함 없음. 숨은 원천 가시성, 전제 사슬 축소, 이전 구성원 이름, 과거 합의·공식 버전, 기존 snapshot 재사용을 확인했다.
- 표면 검토의 반복 링크 지적 — **false**: `workbench.rs`는 철회 기록과 각 접근 상실 기록 바로 뒤에 링크를 붙인다. 승인 계약이 해당 기록 줄 뒤의 링크를 요구하며, 사안 안 여러 자료·불변 조건·주장에도 같은 이름의 링크가 생기는 구조다. 새 e2e는 행·항목 범위로 찾으므로 기존 exact 이름을 바꾸거나 링크를 한 곳으로 옮기지 않는다.
- 후속 리뷰 1 — **low / patch**: 공용 `objection_models`의 `BTreeMap` 반환은 UUID 순서여서 승인한 제기 순서와 달랐다. S-09에서 원천 ledger와 결합하도록 수정했고 역순 UUID fixture로 모든 구성원의 동일한 제기 순서를 검증했다.
- 후속 리뷰 2 — **low / patch**: Only-me 철회·접근 상실은 `EvidenceUnavailable`이지만 사안 carrier가 없어 C2의 화면 머리 fallback은 부적절했다. 실제 anchor가 있는 C2에만 링크를 붙이도록 수정했고 비공유·공유 Only-me 철회/접근 상실 모두 기존 주장 링크만 유지하는 것을 검증했다.
- 후속 리뷰 3 — **medium / patch**: 첫 content get에서만 변화를 주는 테스트로는 늦은 hydration 뒤의 재확인 위치를 보장하지 못했다. 마지막 실행 이름 fetch를 gate하고 실제 제거/전진을 실행하는 경합 테스트와 모든 port 호출의 순서 단정을 추가해 보완했다.


## Design Notes

- **별도 route인 이유(결정 1):** 사안 화면은 이미 attention·S-02·S-07·S-08·전문가 요청·S-03을 한 번에 읽는 상시 열린 화면이고, 4.7 교훈(PG에서 projection 읽기마다 전역 advisory lock)은 "계획 밖의 읽기를 상시 화면에 더하지 말라"다. S-09는 변경이 있을 때 일부러 여는 검토 화면이라(EXPERIENCE: 변경·이의의 영향 링크에서 진입) route로 두면 사안 화면 요청 수가 0 늘고, S-09가 열린 동안만 1 snapshot + 1 access 읽기가 든다. 사안 화면에는 머리 링크와 변경 기록 옆 링크만 둔다. 5.8·5.10은 같은 route·같은 컴포넌트에 절을 더한다.
- **한 행 = 원천 이벤트:** 사용자에게 "무엇이 바뀌었나"는 원천 하나(자료 개정, 검토 하나)이고, 5.4는 같은 원천에 직접 원인과 `PremiseChanged`를 둘 다 기록해 사안 버전이 2 오른다. 원인마다 행을 두면 같은 사건이 두 번 보이고 영향 목록이 갈라진다. 그래서 `cause.event_id`로 묶고, DOM·wire 키는 사안 안에서 고유하고 모든 구성원이 이미 아는 첫 사안 버전 `t`를 쓴다(UUID 없음). 5.8은 application의 `ImpactChange.source_event_id`·`causes`로 재논의를 같은 행에 붙인다(Plan58Reconsider와 합의: 공식 li 안 `#impact-change-v{t}-official-{o}-reconsideration` 줄, `ol#impact-changes` 뒤 `section#impact-reconsideration`, `ImpactOfficialWire.reconsideration`).
- **확정/미확정(KF-3 실패 경로 "영향이 불명확하면 미확정"):** 사안당 결정 하나와 topic 전체 무효화(1.11·3.8·3.11·3.13 규칙) 때문에 원인 있는 모든 변경은 결정의 표명·확인을 "현재 아님"으로 만든다. 그러나 그것이 결정의 의미에 닿았는지는 5.4 전제 연결이 있을 때만 사실로 안다. 그래서 결정·공식 버전 영향은 `Determined`(5.4 hit) / `Undetermined`(전제 연결 없음, 맥락 전진만)로 나누고 추측하지 않는다. 결정별 정밀도는 deferred-work의 기존 항목이다.
- **과거 합의와 새 합의(Done-when 2, 5.8 이전에 있는 것):** 지금 있는 사실은 ① 사안 버전별 표명과 계산된 합의 ② 공식 기록 이력(5.1)이다. 행마다 원인 직전 버전 `b`의 합의를 그 시점 관련 집합·문구·표명으로 다시 계산해 "Past agreement"로, 화면 위에 현재 사안 버전의 합의를 "New agreement"로 둔다. 합의는 계산값이라(AD-6 Source conflict, 인셉션 결정) 저장 없이 ledger 한 pass로 결정적으로 재현된다. 공식 버전은 "그 변경 때 현재였던 것"이 지금 현재인지(`current`)·무엇으로 바뀌었는지(`replaced_by`)로 구분한다. 5.8의 "재논의 중" 상태는 이 행·공식 li에 더해진다.
- **누가 무엇을 보나(존재·개수·타이밍 oracle 점검):** 행의 수·사안 버전·시각은 모든 구성원이 S-02의 사안 버전과 S-07/S-08 사유로 이미 아는 사실이고, 원인 있는 자료 변경은 Topic members 자료뿐이라(Only-me 개정은 사안을 전진시키지 않음, 3.8·3.9) 숨은 자료 활동은 행을 만들지 않는다. 주장·관계·이의(제기자·이유·판정)·결정 표명 입장·공식 기록·실행·산출물 영향 사실은 모든 구성원이 이미 읽는 기록이다. 보는 사람마다 다른 것은 `my_understanding`(자기 확인)과, 보는 사람이 볼 수 없는 원천의 `Unverified` 처리뿐이다. 다른 구성원의 확인·무효화·표명 이유·AI 내용은 경로가 아예 읽지 않는다. 비구성원은 같은 `not found`(같은 단일 snapshot 경로). 이전 구성원은 `a former member`, 사람 목록에서는 빠진다.
- **식별자(결정 11):** `claim_id`(S-02 `ClaimWire.claim_id`·`#claim-{id}` anchor와 같은 값, 5.4 결정 12 선례)와 보는 사람에게 보이는 원인 자료의 `material_id`(S-02 `MaterialWire`와 같은 값)만 싣는다. 이의·실행·산출물은 사안 안 번호나 소속 주장으로 가리킨다.
- **attention 링크(결정 12):** 링크 대상이 다른 route이므로 anchor 문자열 관례 대신 `AttentionLinkWire.screen`이라는 타입 필드를 둔다(기본값 생략으로 기존 JSON 바이트 불변). 기존 행동 링크(`Open understanding and stance` 등)는 직접 행동 경로라 그대로 두고 S-09 링크를 끝에 더한다. anchor는 attention이 이미 가진 s0에서 계산해 읽기가 늘지 않는다. D1(미해결 이의)·D4(주장 수준 전제)는 S-09 변경(사안 맥락 원인)이 아니어서 링크를 더하지 않는다(그 항목의 기존 e2e 단정도 그대로).
- **다른 화면 링크(결정 13):** S-07·S-08·공식 뷰·S-02의 변경 기록에는 S-09 행의 사안 버전이 wire에 없거나(자료 버전 목록, 불변 조건 이력) 원천 단위 첫 버전과 다를 수 있어(5.4 겹침) 화면 머리(`/topics/{id}/impact`)로 연결한다. 행이 최신 먼저라 가장 최근 변경이 맨 위다.
- **본문 읽기:** content get은 projection 읽기가 아니지만 행마다 같은 주장·이의 본문이 반복되므로 요청 안 캐시로 ref당 한 번만 읽는다. 변경 수 상한·페이지는 두지 않는다(결정 15).
- **e2e 주의(이전 리뷰 교훈):** 문구·대소문자를 컴포넌트와 1:1로 대조하고 링크는 exact 접근 이름으로 찾는다. S-09는 route라 `page.goto("/topics/{id}/impact")` 뒤 `data-hydrated="true"`와 `data-reflected-cursor`로 적용된 읽기(`read_impact_review_reflected` 응답)를 기다린 뒤 단정한다. CLI 변경 뒤에는 열린 S-09가 새 행을 반영한 읽기를 `impactRead`로 기다리고, 다른 패널 의존 commit 전에는 `expectTopicVersionOf`. "없음" 단정(본인 확인 절 없음·행 없음·UUID 없음·Only-me 제목 없음)은 같은 화면의 양성 대조(사람 목록·다른 행·fence 읽기) 뒤에 한다. 누출 검사는 검사 대상 사람이 직접 입력한 문자열을 찾지 않는다. 응답 처리기 `response.json().catch(() => null)`. 시각 줄은 `/^Changed by tracer_owner · .+ UTC$/`. `article`을 새로 쓰지 않는다. 모든 page `page.setDefaultTimeout(15_000)`(support `signIn`), live 대기는 명시적으로 더 길게.
- **프라이버시 리뷰 체크리스트:** (1) `ImpactReviewWire`·DOM·접근성 이름에 claim·보이는 material id 외 UUID가 없는가 (2) 다른 구성원의 확인·무효화·표명 이유·Holder 이유·정렬 이유가 없는가 (3) Only-me(공유 포함) 자료 변경이 어떤 행·문장도 만들지 않는가 (4) 볼 수 없는 원천은 `Unverified`이고 제목·id·변경자·이유가 없는가 (5) 비구성원·없는 사안·파싱 불가 id가 같은 `not found`인가 (6) 이전 구성원이 `a former member`이고 UUID fallback이 없는가 (7) `my_understanding`이 보는 사람 자신의 기록에서만 오는가 (8) 산출물 id·제목·본문이 없는가 (9) AI 세션·5.6 제안이 없는가 (10) attention 링크 추가가 항목 key·문구를 바꾸지 않는가 (11) e2e 누출 검사가 자기 입력을 찾지 않는가. 사용자 입력이 없는 읽기 화면이라 제어문자 규칙은 해당 없음.
- **성능(PG advisory lock):** S-09 요청 = `workbench_snapshot` 1 + `topic_access` 1 + 캐시된 본문 get. 사안 화면 첫 로드 요청 수 +0, attention·S-07·S-08·공식 뷰 읽기 +0(링크·anchor는 이미 가진 값). S-09 live 재읽기는 5종 `ChangeKind`·300 ms 묶음이고 route가 열린 동안만. 묶기·합의 재계산은 snapshot 위 순수 한 pass.
- **다른 엔트리와의 계약:** 5.3 — `fold_executions`·`topic_owner`·`required_judges`·`round_status`·`operating_state`·`treated_as_irreversible`·wire enum·`member_name`·S-02 `#execution-{n}` anchor를 그대로 쓴다. 5.4 — `recorded_changes`·`change_text`·`PremiseHit.path`·`causes_since`의 `(event_id, kind)` 키, S-08·공식 뷰 전제 변경 목록 뒤에 S-09 링크를 더한다(5.4 "링크를 S-09로 옮긴다"의 이행). 5.6 — 제안은 S-09에 없다. 5.8 — 위 묶기 키와 DOM 계약으로 재논의 상태를 행·공식 li·별도 절에 더하고, 화면 위 "현재 결정 상태"를 재논의 상태로 확장한다; S-09는 그 자리를 미리 비워 두지 않는다. 5.9 — 5.3 `ExecutionStateWire`에 정지(판단 대기)를 더하면 S-09 실행 사상이 컴파일로 강제된다; 판단 요청 attention의 S-09 링크는 이 엔트리의 `screen: Impact` 링크를 쓴다. 5.10 — 참여 범위 이의는 S-09에 별도 절(이 컴포넌트 안)과 원인 종류를 더한다. 5.12 — 아래 support helper를 쓴다. epic 7 — 산출물 영향 사실 표시는 이 화면의 번호·버전 줄까지이고 갱신은 S-10이다.
- **이 엔트리에 없는 것:** 재논의 열림·닫힘·"재논의 중" 표시(5.8), 실행 정지·판단 요청(5.9), 참여 범위 이의와 이의 제기 진입(5.10, EXPERIENCE "S-09에서 이의 제기"), 산출물 부분 갱신(epic 7), 결정별 무효화 정밀도(deferred), 원인 없는 사안 변경의 행, AI 파생물 stale 목록(S-03 그대로), 다른 구성원의 이해 확인 상태, 변경 목록 검색·필터·페이지, CLI S-09 명령, S-09 안의 명령·폼.
- **남는 위험:** 사안당 결정 하나라 전제 연결이 없는 모든 원인 있는 변경은 결정에 `Undetermined`로 보여 행마다 같은 결정 절이 반복된다(의도된 정직성). 영향 주장은 "원인 시점에 인용하던 주장"이라 원인 뒤 같은 자료를 새로 인용한 주장은 그 행에 없다. 오래된 사안은 행이 많아질 수 있다(상한 없음, 결정 15). S-02·S-07·S-08 링크는 행이 아니라 화면 머리로 간다.

## Verification

**Commands:** (`set -o pipefail`, run-owned 로그, `unset RUST_LOG`, `RUST_BACKTRACE=1`, 컨테이너에서 물려받은 `CARGO_TARGET_DIR`·`RUSTC_WRAPPER`·`SCCACHE_DIR`, cargo는 한 번에 하나)
- `cargo check --workspace --all-targets --features ideapot-adapters/pg,ideapot-adapters/turso` -- expected: exit 0(`AttentionLinkWire` literal 누락 없음)
- `cargo fmt --check`; `cargo clippy --workspace --all-targets --features ideapot-adapters/pg,ideapot-adapters/turso -- -D warnings` -- expected: exit 0, 새 `#[allow(clippy::...)]` 0건
- `cargo test --workspace` -- expected: exit 0(golden 무변경·새 golden 0)
- `cargo clippy -p ideapot-web --features web --target wasm32-unknown-unknown -- -D warnings` -- expected: exit 0
- conformance -- 저장 경로 변경이 없어 이 엔트리 단독으로는 필요 없음; 전체 gate의 PG·Turso conformance는 그대로 통과해야 한다
- RustFS가 있는 PG·Turso compose e2e -- expected: 등록된 전체 통과. 수는 조건부다: 5.6 계획 기준(5.1·5.3·5.4·5.5·5.6 반영 뒤) 35 spec(`existing` 34 + `sharing-defaults` 1)·stack당 88 test → 이 엔트리 새 spec 1개·test 3개로 **36 spec·`existing` 35·stack당 91 test**(앞 엔트리가 다른 수로 끝나면 그 수 +1 spec·+3 test). README의 spec 수·`existing` 수·목록을 그에 맞춘다. 새 `e2e/impact-review.spec.ts`(계정 `tracer_owner` 사안 소유자·관련, `tracer_observer` 관련, `tracer_consultant` 구성원·비관련; `TRACER_CONSULTANT_PASSWORD` 필요; 각 시나리오 자체 사안·`test.setTimeout(240_000)`; 공식 v1까지는 5.3 `officialTopic`, 실행 등록은 5.3 `registerExecution`, 전제 seed는 5.4 `seedPremiseClaims`를 쓴다 — 실제 이름이 다르면 그 이름):
  1. 자료 개정·두 권한·과거/새 합의·attention 링크: setup CLI `--as tracer_owner` Topic members 자료 `Pilot log {u}`, 주장 A(`Verified fact`, 그 자료 인용) `Pilot covers two teams {u}`, 주장 B(인용 없음) `Lunch moved to noon {u}`, `--as tracer_consultant` A에 `RaiseObjection`(`Only one team signed up {u}`), `--as tracer_observer` Only-me 자료 `Private notes {u}`; 별도 사안 O(소유자·컨설턴트) → `officialTopic`(공식 v1, 사안 버전 {t0}) → 관찰자 실행 1 등록(`Irreversible`, 담당 `tracer_observer`, 이름 `Pilot rollout {u}`) → 컨설턴트 `openImpactReview`: `#impact-review-empty`·`#impact-review-uncaused` 보임, `ol#impact-changes > li` 0 → CLI `ReviseMaterial`(`Pilot log {u}` v2, 이유 `Second team dropped {u}`) → `expectTopicVersionOf`로 {t} = {t0}+1 → 열린 컨설턴트 S-09가 새로고침 없이 `impactRead`로 `li#impact-change-v{t}`(`data-change-kinds="material_revised"`): causes li `“Pilot log {u}” changed from v1 to v2.`, `Reason: Second team dropped {u}`, `/^Changed by tracer_owner · .+ UTC$/`, claims li 정확히 1개 `“Pilot covers two teams {u}” — Verified fact. Cites the changed source. Review needed.`(B 텍스트 0은 이 양성 뒤), objections li `Objection by tracer_consultant to “Pilot covers two teams {u}”: Only one team signed up {u} — under review.`, `#impact-change-v{t}-decision-impact` `Undetermined: no premise of decision wording v1 is linked to this change. …`, `#impact-change-v{t}-past-agreement` `Past agreement: every related member agreed on decision wording v1 at Topic v{t0}. It does not count after this change.`와 `Agreed by: tracer_observer, tracer_owner`, `#impact-change-v{t}-official-1` `data-official-state="current"`·`It is still the current official version.`, `#impact-change-v{t}-execution-1` `Execution 1: Pilot rollout {u}`·`Execution state: Not judged`·`Irreversible`·`Assignee: tracer_observer`, people li 정확히 `[tracer_observer — related member: …; assignee of Execution 1, tracer_owner — topic owner and required judge for the affected executions; related member: …]`, 그 뒤 컨설턴트 `#impact-change-v{t}-my-understanding` 0; `#impact-current-agreement` `No agreement at Topic v{t} yet: 0 of 2 related members agreed on decision wording v1.`, `#impact-current-official` `Current official version 1: decision wording v1, officialized at Topic v{t0}.` → 응답 최상위 키 정확히 `changes, current, read_at_micros, schema_version, topic_version`, 행 키 고정, 응답 텍스트의 UUID 정규식 결과 ⊆ {A id, Pilot log id} → 소유자 S-02 attention의 `understanding_outdated` 항목에서 링크 `Review the impact (S-09)` href `/topics/{topic}/impact#impact-change-v{t}` → 클릭 → URL 일치, `#impact-change-v{t}` in viewport, `#impact-change-v{t}-my-understanding` `Your understanding check at Topic v{t0} no longer counts after this change.`·`Check your understanding again at Topic v{t}.` → 소유자 응답 JSON과 컨설턴트 응답 JSON이 `read_at_micros`·`my_understanding` 외 같음 → 두 관련 구성원 S-07 재확인·S-08 `Agree` → 세 S-09 `New agreement: every related member agreed on decision wording v1 at Topic v{t}.`·`Agreed by: tracer_observer, tracer_owner`, 행의 past-agreement 줄 그대로, 소유자 `You checked again at Topic v{t}.` → 관찰자 CLI Only-me 자료 개정 → 관찰자 S-02에서 기존 사적 개정 줄(양성) → fence CLI `RecordClaim`(`Fence claim {u}`) 뒤 세 S-09 반영 읽기에서 `changes.length == 1`, 응답·DOM에 `Private notes {u}` 0 → 소유자 사안 O S-09 `#impact-review-empty` → 컨설턴트·소유자 `noLeaks`에 관찰자 표명 이유·확인 이유 없음.
  2. 이의 정정·불변 조건 개정·산출물·과거/현재 공식 버전: setup 소유자 불변 조건 I(`Keep an audit trail {u}`), 산출물 import·I에 link(support `importArtifact`·`linkArtifact`), 주장 B(`Conditional assumption`) `Most decisions are written down {u}`, C `Decision log is complete {u}`, `RelateClaim` C `DependsOn` B → `officialTopic`(공식 v1, {t0}) → 컨설턴트 B에 이의(`Slack threads hold decisions {u}`), 소유자가 Accepted 정정(B → `Uncertainty`, 이유 `Audit found Slack decisions {u}`; `objection.spec.ts`가 쓰는 같은 경로 — UI든 CLI든 그 spec의 방식) → {t1} → S-09 `li#impact-change-v{t1}`(`claim_corrected`): `“Most decisions are written down {u}” was corrected after an objection: Conditional assumption → Uncertainty.`, claims `[corrected B, C Depends on the corrected claim. Review needed.]`, 이의 li `… — accepted.`·`Accepted by tracer_owner: Audit found Slack decisions {u}.`·`Accepting this objection made this change.` → 관찰자 C에 이의(`Logs miss hallway talks {u}`) → 소유자 Unresolved 판정(이유 `Members disagree on hallway talks {u}`) → 사안 버전 그대로(양성: S-09 반영 읽기) C 이의 li `… — unresolved.`·`Unresolved by tracer_owner: Members disagree on hallway talks {u}.` → 두 관련 구성원 재확인·`Agree`·관찰자 공식화 → 공식 v2 → 행 v{t1}의 `#impact-change-v{t1}-official-1` `data-official-state="past"`·`It is a past official version now; official version 2 replaced it.`, `#impact-current-official` `Current official version 2: decision wording v1, officialized at Topic v{t1}.` → CLI `ReviseInvariant` I(이유 `Audit scope widened {u}`) → {t2} → `ol#impact-changes > li` 순서 `[impact-change-v{t2}, impact-change-v{t1}]`, 행 v{t2}(`invariant_revised`) `Invariant “Keep an audit trail {u}” was revised to v2.`·`Reason: Audit scope widened {u}`·`Linked artifact 1, version 1: marked affected by this change. The artifact itself is unchanged.`·`#impact-change-v{t2}-official-2` current·`Affected claims` heading 0(양성: artifacts 줄 뒤) → 응답 텍스트에 산출물 id·산출물 본문 문자열 0.
  3. 전제 확정·겹침·비구성원: `seedPremiseClaims`(P `Most decisions are written down {u}`, Q `Teams keep meeting notes {u}`가 `Pilot log {u}` 인용, P DependsOn Q) → 소유자가 P를 전제로 제안(5.4 체크박스) → `officialTopic` 흐름의 확인·동의·공식화(공식 v1, {t0}) → 관찰자 실행 1(`Reversible`, 담당 `tracer_owner`) → CLI Q 검토(`Uncertainty`) → {t} → S-09 `li#impact-change-v{t}`(`premise_changed`): causes li = 5.4 문장 `Premise changed — review needed: “Teams keep meeting notes {u}”, on which decision premise “Most decisions are written down {u}” depends, changed from Conditional assumption to Uncertainty at Topic v{t}.`, claims `[P Decision premise, Q In the premise chain]`, `Determined: this change reaches a premise of decision wording v1.`·`Chain: “Most decisions are written down {u}” → “Teams keep meeting notes {u}”`, 공식 li `Determined: this change reaches a premise of its decision wording.`, 실행 li `Reversible` → 관찰자 attention D6 항목의 `Review the impact (S-09)` href `…#impact-change-v{t}` → CLI `ReviseMaterial` `Pilot log {u}` v2 → `expectTopicVersionOf`로 {t}+2 → 행 하나 `li#impact-change-v{t+1}`(`data-change-kinds="material_revised premise_changed"`), h2 `Change at Topic v{t+1}–v{t+2}`, causes li 2개(자료 문장, 5.4 자료 문장), claims에 Q `Cites the changed source.`, 결정 `Determined …`, `ol#impact-changes > li` 2개 → 컨설턴트가 소속되지 않은 별도 사안 N의 `/topics/{N}/impact`와 `/topics/{randomUUID}/impact` 둘 다 `Topic unavailable`(role alert)이고 두 응답 본문이 같음.
- `e2e/attention-list.spec.ts`·`epic-facilitation-depth.spec.ts`·`consensus.spec.ts`·`officialization.spec.ts`·`execution-records.spec.ts`·`premise-links.spec.ts`·`stale.spec.ts`·`withdrawal.spec.ts`·`objection.spec.ts`·`invariant-impact.spec.ts`(import 변경만)·`s07-reasons.spec.ts`·`topic-workbench.spec.ts`·`kf2-demo.spec.ts` -- expected: 단정 변경 없이 통과(기존 문구·링크 유지, S-09 링크만 추가)
- 라이선스 deny와 NOTICE diff -- expected: exit 0(새 의존성 없음)
- `git diff --stat <baseline> -- crates/domain/tests/golden/` -- expected: 변경 0

**Manual checks (if no CLI):**
- S-09 요청 하나의 port 호출 기록(테스트 출력)에서 `workbench_snapshot` 1·`topic_access` 1인지, 사안 화면 첫 로드의 서버 함수 요청 목록이 이 엔트리 전과 같은지 확인한다.
- 원인 있는 변경이 없는 사안의 S-09가 빈 상태·안내 줄만 보이고 결정·공식·실행 절이 없는지 확인한다.

## Plan Checkpoint — 설계 요약과 사용자 승인이 필요한 결정

**설계 요약:** S-09는 별도 route `/topics/:topic_id/impact`의 읽기 전용 화면이다. 새 `ImpactReviewService`가 사안 snapshot 하나와 반환 전 접근 재확인 하나로, 사안 맥락을 전진시킨 원인(자료 개정·철회·접근 상실, 이의 정정, 불변 조건 개정, 5.4 전제 변경)을 원천 이벤트 단위 행으로 묶어 최신 먼저 보이고, 행마다 원인(무엇·왜·누가) → 영향받은 주장(인용·정정·의존·전제 사슬) → 그 주장의 근거 이의 상태·제기자·이유·판정 → 본인 이해 확인 → 결정(5.4 전제로 `Determined`, 아니면 `Undetermined`)과 원인 직전의 과거 합의 → 그때 현재였던 공식 버전의 지금 상태(current/past) → 그 공식 버전에 연결된 실행의 5.3 상태·판단 → 3.13 산출물 영향 사실 → 영향받은 사람(handle)을 보인다. 화면 위 "현재 결정 상태"가 새 합의와 현재 공식 버전을 보여 행의 과거 합의와 구분한다. 저장·이벤트·알림 종류는 바뀌지 않고, 구성원 사이에 다른 것은 자기 확인 줄뿐이며 UUID는 claim·보이는 자료 id만 나간다. attention C1·C2·C4·D6에는 해당 행으로 가는 `Review the impact (S-09)` 링크(`screen: impact`)가, S-02·S-07·S-08·공식 뷰의 변경 기록에는 화면 머리로 가는 링크가 붙는다. 5.8·5.9·5.10은 같은 행·공식 li·컴포넌트에 재논의·정지·참여 범위 이의를 더하며, S-09는 그 자리를 미리 그리지 않는다.

**사용자 승인이 필요한 결정** (기본값 먼저; 승인 없으면 기본값으로 진행):

1. 화면 위치 — 기본값: 별도 route `/topics/:topic_id/impact`(사안 화면 요청 +0, 열린 동안만 snapshot 1 + access 1, live 5종·300 ms). 대안: 사안 화면의 새 절(상시 읽기 +1) / 사안 화면 안 토글 뷰(5.1 공식 뷰처럼 눌린 동안만 mount).
2. 행 단위·순서 — 기본값: 원천 이벤트 하나 = 행 하나(같은 원천의 직접 원인과 `PremiseChanged`를 묶음), 키 = 첫 사안 버전 `impact-change-v{t}`, 최신 먼저. 대안: 원인마다 행 / 오래된 것 먼저.
3. 대상 변경 — 기본값: 원인 있는 변경 6종만 행으로, 원인 없는 사안 변경(목적·핵심 질문·구성원·관련 지정)은 고정 안내 줄. 대안: 원인 없는 전진도 `Topic changed (no recorded cause)` 행으로.
4. 결정 영향 판정 — 기본값: 5.4 전제 hit가 그 문구에 닿을 때만 `Determined`, 그 밖은 `Undetermined`(맥락 전진으로 표명·확인만 현재 아님). 대안: 모든 원인을 결정 영향으로 확정 표시.
5. 과거/새 합의 — 기본값: 행마다 원인 직전 버전의 합의를 그 시점 관련 집합·문구·표명으로 재계산해 `Past agreement`/`Before this change …`, 화면 위에 현재 합의를 `New agreement`/`No agreement … yet`; 공식은 "그때 현재였던 공식 버전"이 지금 current/past인지. 대안: 관련 구성원별 원인 전·후 표명 입장 목록.
6. 영향 주장·이의 — 기본값: 자료 = 원인 시점에 그 자료를 인용하던 주장, 정정 = 정정된 주장 + 원인 시점까지의 `DependsOn` 결론, 전제 = 5.4 경로; 이의 = 그 주장들의 모든 이의(현재 상태·제기자·이유·마지막 판정), 인용 근거 없음. 대안: 현재 인용 기준 / 열린 이의(Reviewing·Unresolved)만.
7. 본인 확인 — 기본값: 원인 직전에 유효했거나 이 원인으로 무효화된 자기 확인만, 재확인 버전 표시; 다른 구성원 확인은 어떤 형태로도 없음. 대안: 자기 확인 이력 전체.
8. 사람 — 기본값: 현재 관련 구성원 전원 + 영향 실행의 현재 구성원 담당 + 영향 실행이 있을 때 사안 소유자(필요한 판단자), handle 오름차순, 이전 구성원 제외. 대안: 소유자 항상 포함 / 원인 행위자·이의 제기자 포함.
9. 실행 — 기본값: 원인 직전 현재 공식 버전에 연결된 실행만, 5.3 상태·가역성·판단·완료를 읽기만(정지는 5.9). 대안: 사안의 모든 실행.
10. 산출물 — 기본값: 3.13 `ArtifactImpactRecorded`를 `Linked artifact {k}, version {v}`(사안 안 연결 순 번호)로, id·제목·본문 없음. 대안: epic 7 전까지 표시 안 함 / 산출물 제목 표시(제목 접근 규칙 신설 필요).
11. 식별자 — 기본값: wire의 UUID는 `claim_id`와 보이는 원인 자료 `material_id`뿐(같은 사람의 S-02 payload에 이미 있음, 5.4 결정 12 선례). 대안: claim id만(자료 링크 없음) / 사안 안 번호로 대체.
12. attention 링크 — 기본값: C1·C2(원인 있는 변경만)·C4·D6의 `links` 끝에 `Review the impact (S-09)`를 타입 필드 `screen: impact`와 행 anchor로 추가, 기존 링크·key·D1·D4 불변. 대안: 기존 변경 링크를 S-09 링크로 교체 / anchor 문자열 관례(`impact:` 접두).
13. 다른 화면 링크 — 기본값: S-07·S-08 "Not current" 영역, 5.4 전제 변경 목록, 공식 뷰 사실 줄·전제 상태, S-02 머리·불변 조건 이력(v2+)·자료 철회/접근 상실 줄·주장 "Not current" 줄에 화면 머리로 가는 링크(새 wire 필드 없음). 대안: 각 기록에 사안 버전 필드를 더해 행 anchor로.
14. 실시간 — 기본값: `Topic`·`Claim`·`Agreement`·`Understanding`·`Execution` 알림에 300 ms 묶어 재읽기, route가 열린 동안만. 대안: 수동 `Reload impact review`만.
15. 분량 — 기본값: 모든 변경, 페이지·상한 없음, 요청 안 본문 캐시. 대안: 최신 20개 + 나머지 수.
16. 검증 안 된 원인 — 기본값: 위조·숨은 원천은 `Unverified` 행(`The topic context changed at Topic v{t}.`, 세부·변경자 없음, 결정 `Undetermined`)으로 남겨 사안 버전 흐름과 행 수가 구성원 사이에 같게 한다. 대안: 그런 원인은 행에서 뺀다.

deferred-work 항목은 더하지 않는다(결정별 무효화 정밀도는 이미 기록되어 있고, 위 대안은 승인 대상이며 실제 미룸이 아니다).

## Auto Run Result

- 결과: built. 2026-11-03.
- 게이트(전부 통과): fmt, clippy(+s3/extract), workspace_test 1486 passed, local_blob, s3_blob, extraction, pg_ignored, conformance(memory/PG/Turso), xtask_verify, wasm_build, wasm_clippy, license, e2e_pg 91 passed, e2e_turso 91 passed.
- 리뷰: gpt-6.1-sol 리뷰어 1회, medium 1건(늦은 hydration 경쟁 회귀 테스트가 마지막 fetch를 지키지 않음)·low 2건(이의 정렬이 UUID 순, 비공개 자료 철회 attention 항목의 S-09 링크) 모두 패치.
- 새 이벤트·golden·마이그레이션 없음(읽기 전용 route와 읽기 모델).
