---
title: 'attention list와 S-12 개인 알림 설정'
type: 'feature'
ticket: '7'
created: '2026-11-01'
status: 'built'
baseline_revision: 'c850283248ea7877282a8e90f9297aa78282d1a2'
route: 'full'
route_source: 'auto'
risk: 'high'
review: 'quick'
review_source: 'pinned'
lenses_ran: []
review_loop_iteration: 0
followup_review_recommended: false
context:
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-facilitation-depth/epic-facilitation-depth.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/architecture-ideapot-shared-context/architecture-ideapot-shared-context.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-facilitation-depth/story-expert-response-plan.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-facilitation-depth/story-expert-request-delivery-plan.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-inputs-and-change/story-sharing-defaults-plan.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-inputs-and-change/story-objection-plan.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-inputs-and-change/story-invariant-impact-plan.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-inputs-and-change/story-s07-reason-plan.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md'
warnings: ['oversized']
deferred: []
---

<intent-contract>

## Intent

**Problem:** 4.5·4.6으로 전문가 요청·응답이 생겼고 에픽 3이 변경 영향(자료 개정·철회·접근 상실, 이의, 불변 조건 개정, S-07 무효화 사유, 합의 진술 낡음)을 S-02·S-03·S-07·S-08 곳곳에 표시하지만, 구성원이 "지금 내가 해야 할 일"을 한곳에서 볼 수 없다. 수신자는 요청이 온 topic을 열어야만 요청을 알고(4.5 결정 2), 영향은 해당 영역을 직접 찾아야 보인다. AD-8·EXPERIENCE attention-list는 수신자의 현재 권한과 개인 알림 범위·묶음 설정 안에서 이유·영향·필요한 행동을 전달하되 설정이 접근을 넓히거나 중요한 이견·영향과 조건부 결론의 전제를 숨기지 않고, 우선순위·읽지 않음을 이해·동의로 해석하지 않기를 요구한다. 3.15의 S-12는 공유 기본값만 있고 개인 설정 저장소가 없다.

**Approach:** 새 projection·migration 없이 기존 viewer-scoped 읽기(4.5·4.6 `ExpertRequestDelivery`, `TopicWorkbenchService`, `TopicUnderstandingService`, `TopicAgreementService`)와 같은 topic의 workbench snapshot에서 결정적으로(모델 호출 없음) attention 항목을 계산하는 읽기 서비스 `AttentionService`를 둔다. 항목은 사용자 결정의 세 범주(전문가 요청 / 나에게 영향을 주는 변경 / 이견과 조건부 결론의 전제·조건 변경)로 나뉘고 각각 이유·영향·필요한 행동·중요도(범주 3 = high, 나머지 normal)를 고정 문구로 가지며, 그 행동이 가능한 동안에만 목록에 있다. S-01(Home, 모든 topic)과 S-02(topic 화면, 그 topic만)에 같은 컴포넌트로 보이고 항목 링크가 S-09 역할의 기존 S-02 영역으로 이동한다. 개인 설정과 읽음 표시는 그 사람 자신의 개인 stream(새 domain 모듈 `notification`, 이벤트 가족 `DomainEvent::Notification`)에만 기록한다: 범주 1·2의 전달 방식(즉시 | 하루 한 번 한 줄 요약)과 읽은 항목 key. 설정은 S-12 화면에 "Your notifications" 절로 더한다. 설정·읽음은 목록 내용·접근·SSE·이해·입장·합의 어디에도 입력이 아니며 새로운 항목의 실시간 안내(aria-live)와 하루 요약 줄만 바꾼다.

## Boundaries & Constraints

**Always:**

- 범주와 중요도(domain `notification` 모듈의 순수 규칙): `AttentionCategory { ExpertRequests, ChangesAffectingMe, DissentAndPremises }`; `importance(category) = High`는 정확히 `DissentAndPremises`, 나머지 `Normal`. `NotificationDelivery { Immediate, DailySummary }`; 설정 가능한 범주는 `ExpertRequests`·`ChangesAffectingMe` 둘뿐이고 기본값은 둘 다 `Immediate`. `effective_delivery(prefs, DissentAndPremises) = Immediate`(타입상 설정 필드가 없다). 중요도는 표시 순서·문구에만 쓰이고 어떤 판정·AI 입력·접근 판단에도 쓰이지 않는다(DTO 주석에 규칙을 적는다).
- "행동 가능" 정의: 항목은 그 기록의 다음 단계가 보는 사람의 행동일 때만 존재하고, 조건이 거짓이 되면(응답·철회·권한 상실·영향 해소·재검토) 다음 읽기에서 사라진다. 읽음 표시는 항목을 없애지 않는다.
- 항목 어휘(전부 결정적; "출처"는 재사용하는 기존 읽기, `s0` = attention이 그 topic에 대해 읽는 `WorkbenchReadPort::workbench_snapshot`; key 입력의 `revision`은 그 항목을 현재로 만든 사실의 id):
  - 범주 1 `ExpertRequests`(4.5·4.6, `ai_session_read`가 없으면 빈 범주):
    - E1 `incoming_request` — 출처 `ExpertRequestDelivery::incoming_reflected(viewer, topic)` 중 `response == None`. 사라짐: 답·거절·요청 철회·자격 상실. key (request_id, request_id). since `dispatched_at_micros`.
    - E2 `expert_answer_received` / `expert_decline_received` — 출처: `AiSessionReadPort::session_facts_for_topic(topic)`에서 owner == viewer인 세션마다 `ExpertRequestDelivery::sent_reflected(viewer, session_id)` 중 `response.status ∈ {Answered, Declined} ∧ response.available`. 사라짐: 답 철회·응답자 제거(`available == false`)·권한 상실. key (request_id, request_id). since `responded_at_micros`.
    - E3 `unsent_request` — 같은 `sent_reflected` 중 `summary.status == Unresolved ∧ summary.blocked_by == None`(4.5 "Unresolved — ready to send."). 사라짐: 발송. key (request_id, request_id). since 4.4 기록의 `recorded_at_micros`(필요하면 `ExpertRequestSummary`에 `recorded_at_micros` 추가).
  - 범주 2 `ChangesAffectingMe`(에픽 3 영향):
    - C1 `understanding_outdated` — 출처 `TopicUnderstandingService::read_reflected(viewer, topic)`의 `my_checks[0]`(가장 최근 본인 확인)이 `context_changed || invalidation.is_some()`. 사라짐: 현재 버전에서 새 확인 기록. key (alignment_id, 마지막 원인 event id = `context_reason::causes_since(viewer, &s0, check.topic_version, Some(alignment_id))`의 마지막 `cause.event_id`, 원인이 legacy 무효화뿐이면 그 `AlignmentInvalidated` event id). since 그 원인 이벤트의 `recorded_at`(s0). 문구 수 n = `invalidation_reasons.len()`(0이면 1).
    - C2 `claim_review_needed` — 출처 `TopicWorkbenchService::read_reflected(viewer, topic)`의 `ClaimWire` 중 s0 fold(`workbench::Fold::from_snapshot`)의 `current.contributor == viewer`이고 S-02와 같은 판정(아래 wire helper)이 `Some`. 사라짐: 재검토로 판정이 거짓. key (claim_id, 그 claim의 인용 자료 중 viewer가 볼 수 있는 가장 최근 `MaterialRevised`/`MaterialWithdrawn`/`MaterialAccessLost` event id, s0). since 그 이벤트 시각.
    - C3 `objection_on_your_claim` — 출처 같은 workbench wire의 `ObjectionWire.status == "Reviewing"`이고 그 claim의 contributor == viewer(s0)이며 viewer ≠ 제기자(`workbench::objection_models(&s0, allowed)`의 `raised_by`). 사라짐: Reviewing이 아님. key (objection_id, `raised_event_id`). since `raised_at_micros`.
    - C4 `statement_not_current` — 출처 `TopicAgreementService::read_reflected(viewer, topic)`의 `related_members`에서 `is_viewer`인 항목의 `statement`가 있고 `statement.topic_version < view.topic_version`. 사라짐: 현재 버전에서 다시 진술·관련 해제·결정 개정. key (topic_id, viewer의 현재 문구 최신 `DecisionStatementRecorded` event id, s0). since 진술 뒤 첫 topic stream 이벤트 시각(s0).
  - 범주 3 `DissentAndPremises`(설정과 무관하게 항상 보이고 항상 즉시):
    - D1 `unresolved_objection` — workbench wire `ObjectionWire.status == "Unresolved"`(모든 현재 구성원). 사라짐: Accepted/Rejected로 다시 해소. key (objection_id, 마지막 `ObjectionResolved{Unresolved}` event id = `ObjectionResolutionReadModel.event_id`). since 그 시각.
    - D2 `claim_dispute` — workbench wire `ClaimRelationWire.kind == "Disputes"`(모든 현재 구성원; 해소 이벤트가 없으므로 기록되어 있는 동안). key (claim_id, `ClaimRelated` event id, s0). since 그 시각.
    - D3 `decision_dissent` — agreement wire의 현재 문구(`decision.wording_version`)에 대한 구성원별 최신 진술 중 position `Dissent`이고 진술자 ≠ viewer(모든 현재 구성원; 진술 position은 이미 구성원 모두에게 보인다). 사라짐: 진술자가 다른 position으로 다시 진술·문구 개정. key (진술 event id, 진술 event id, s0). since 진술 시각.
    - D4 `premise_changed` — s0에서 결론 claim D가 `ClaimRelated{DependsOn}`로 전제 claim P에 의존하고, P가 관계 기록 시점 또는 현재 `ConditionalAssumption`/`IfPremise`이며, 관계 기록 뒤 P의 `ClaimReviewed`가 상태 또는 condition을 바꿨고, 그 뒤 D에 `ClaimReviewed`가 없음(모든 현재 구성원). 사라짐: D 재검토. key (D claim_id, 그 P `ClaimReviewed` event id). since 그 시각. `premise` 필드에 P의 현재 상태·직전 상태·condition(workbench wire `ClaimWire.state`/`review_history`/`condition`)을 담는다.
    - D5 `decision_conditions_changed` — agreement wire `decision.conditions != decision.earlier_versions[0].conditions`(현재 문구가 조건을 바꾼 개정). 관련 구성원은 현재 문구에 본인 진술이 생길 때까지, 비관련 구성원은 그 문구가 현재인 동안. key (topic_id, 그 `DecisionRevised` event id, s0). since 그 시각. `conditions` 필드에 현재 조건을 담는다.
  - 조건부 결론 보존: 대상 claim이 `Conditional assumption`/`If premise`인 C2·C3·D1 항목도 `premise`(현재 상태·condition)를 반드시 담는다. 숨기거나 줄이는 설정·분기는 없다.
- 항목 key(존재·id 비노출): `item_key` = 소문자 hex SHA-256(`b"attention-item-v1"` ‖ kind tag UTF-8 ‖ `0u8` ‖ topic_id 16B ‖ subject_id 16B ‖ revision_id 16B). wire·ledger에는 digest만 나가고 원래 id는 나가지 않는다. 같은 대상에 새 사실이 생기면 새 key(=다시 읽지 않음)다.
- 개인 stream(AD-3, 새 domain 모듈 `crates/domain/src/notification.rs`가 소유): `notification_preferences_stream_id(person_id) -> Uuid`는 3.15 `topic_policy_stream_id`와 같은 방식(새 namespace 상수의 UUID v5, person_id·workspace 정책 stream과 같으면 바이트를 바꾸는 충돌 회피 루프; 상수는 구현 시 고정하고 테스트로 고정). 이벤트 가족 `DomainEvent::Notification(notification::NotificationEvent)`, ledger `event_type` `"Notification"`, serde 외부 태그·canonical은 `ExpertExchangeEvent` 관례 그대로:
  - `NotificationDeliverySet { person_id, expert_requests: NotificationDelivery, changes_affecting_me: NotificationDelivery }`
  - `AttentionItemsMarkedRead { person_id, item_keys: Vec<AttentionItemKey> }`(`AttentionItemKey([u8; 32])`, 비어 있지 않고 정렬·중복 제거, canonical·serde는 소문자 64자 hex)
  - `NotificationPreferences { expert_requests, changes_affecting_me, read: BTreeSet<AttentionItemKey> }`(`Default` = 둘 다 Immediate, 빈 read)와 `evolve`; 다른 person_id의 이벤트는 저장 순서 위반(application이 `Storage`). 결정 `decide_set_delivery(prefs, person_id, expert_requests, changes) -> Option<NotificationEvent>`(같은 값이면 `None`), `decide_mark_read(prefs, person_id, keys: &BTreeSet<AttentionItemKey>) -> Option<NotificationEvent>`(이미 읽은 key 제외, 남는 것이 없으면 `None`).
  - 이 stream은 topic에 귀속되지 않는다: `workbench_topic_of` → `None`, `notification_topic` → `None`, `notification_decision` → `NotificationDecision::None`(소유자 포함 누구에게도 SSE 없음). 읽기는 3.15 `load_policy`처럼 `LedgerReaderPort::load_events(stream)`로 접는다(새 port 메서드·projection·migration 없음).
- 명령(새 `services/attention.rs`, 3.15 `SharingPolicyCommandPorts` 패턴의 포트 묶음):
  - `set_notification_settings(ports, principal, expert_requests, changes_affecting_me, command_id) -> Result<NotificationSettings, AttentionError>`: 비 Human `Denied` → key `{principal, "SetNotificationSettings", "personal-notification-preferences", command_id}`, digest SHA-256(`b"notification-settings-v1"` ‖ 두 값의 tag) → `acquire_command_guard` → `lookup_idempotent`(있으면 현재 설정 반환) → 개인 stream 접기(version v) → `decide_set_delivery` → `Some`이면 batch(expected `[개인 stream v]`, `topic_guard: None`, 이벤트 1개, 본문 없음) → 현재 설정 반환. topic 접근이 필요 없다(어떤 topic의 S-12에서 저장해도 같은 개인 설정).
  - `mark_attention_read(ports, reads, principal, scope: Option<Uuid>, keys: Vec<String>, command_id) -> Result<(), AttentionError>`: 비 Human `Denied`; 64자 소문자 hex가 아니거나 비면 `Invalid("Choose an item to mark as read")`; key `{principal, "MarkAttentionRead", "personal-notification-preferences", command_id}`, digest SHA-256(`b"attention-read-v1"` ‖ scope(`0u8` | `1u8` + 16B) ‖ 정렬된 key 32B들) → guard → receipt(있으면 `Ok`) → 같은 scope의 현재 목록을 `read_reflected`와 같은 경로로 계산해 모든 key가 그 안에 있지 않으면 `NotFound`(부분 적용 없음, 남의 key·없는 key·사라진 항목 key가 같은 응답) → `decide_mark_read` → `Some`이면 개인 stream만 선언한 batch.
  - 오류 매핑(미인증은 4.6 새 서버 함수처럼 `"unauthenticated"`, 나머지는 `sharing_policy::policy_error`와 같은 문자열): `Unauthenticated` → `"unauthenticated"`, `NotFound` → `"not found"`, `Denied` → `"denied"`, `Conflict` → `"conflict"`, `Storage` → `"unavailable"`, `Invalid(m)` → m. 경합은 개인 stream 버전 하나로 `Conflict`이고 같은 command id 재시도는 새 상태로 다시 판정한다.
- 읽기 `AttentionService::read_reflected(viewer: &Principal, scope: Option<Uuid>, now_micros) -> Result<(AttentionList, LedgerPosition), AttentionError>`:
  - 대상 topic: scope가 있으면 그 topic(`topic_access_snapshot`에서 viewer 비구성원·없는 topic은 같은 `NotFound`; 제목은 그 topic의 workbench wire `title`), 없으면 `TopicListPort::list_topics(viewer)` 중 `AccessService::topic_decision` 허용 topic(제목은 그 `TopicListItem.title`).
  - topic마다: s0 → 위 출처 읽기(각 서비스가 이미 두 번째 snapshot으로 재검증) → 항목 계산 → 두 번째 `topic_access_snapshot`(s2)으로 viewer 구성원 재확인(아니면 그 topic 항목 전부 제외, scope면 `NotFound`)하고 E1은 `expert_request_visible(viewer, &s2.facts, requester_id, viewer)`, E2는 `expert_response_visible(viewer, &s2.facts, viewer, recipient_id)`를 다시 적용(이를 위해 4.6 `IncomingExpertRequest`에 `pub requester_id: Uuid`를 더한다; wire 불변). 하위 읽기의 `Conflict`(topic 버전 변경)는 그 topic만 최대 3회 다시 읽고 계속 실패하면 전체 읽기를 `Conflict`로 실패한다(부분 목록 금지: 중요한 이견이 조용히 빠지지 않게).
  - position = `min(list_topics position 또는 s0 position, 모든 하위 읽기 position, 모든 s2.authorization_position)`.
  - 개인 stream을 접어 `read`·`announce`를 채운다: `read = key ∈ prefs.read`, `announce = !read ∧ effective_delivery(category) == Immediate`.
  - 하루 요약: 각 범주의 effective 전달이 `DailySummary`이면, 지금(`ClockPort`)의 직전 UTC 달력일 `[어제 00:00, 오늘 00:00)`에 `since_micros`가 속하는 현재 목록 항목 수 n > 0일 때 그 범주 요약 1개 `{category, day: "YYYY-MM-DD", count: n}`. 같은 날 안에서는 요약이 없고 항목은 목록에 그대로 있다.
  - 정렬 `(importance desc, since_micros desc, item_key asc)`.
- S-02 claim 판정의 단일 정의: `ideapot_wire::workbench`에 `impl TopicWorkbenchWire { pub fn claim_review_need(&self, claim: &ClaimWire) -> Option<ClaimReviewNeedWire> }`(`CitedEvidenceChanged` | `EvidenceUnavailable` | `PrivateMaterialRevised`; 현재 `crates/web/src/workbench.rs` 372–377행의 세 조건과 같은 순서·의미)를 두고 S-02 렌더링과 attention C2가 함께 쓴다(S-02 문구·DOM 불변).
- 정확한 화면 문구(e2e가 그대로 쓴다; `{handle}`이 현재 구성원이 아니면 4.5처럼 `the requester`/`the expert`/`the recipient`/`a member`; 범주 라벨 `Expert requests` / `Changes that affect you` / `Dissent and conditional premises`; 중요도 라벨 `Important` / `Normal`):
  - section `aria-labelledby="attention-heading"` `data-component="attention-list"`, h2 id `attention-heading` `Needs your attention`, 안내 `Only you can see this list. It shows what you can act on now. Marking an item as read does not remove it, and nothing here records understanding, stance or agreement.`
  - 설정 줄 `Notifications: Expert requests — {Immediately|Once a day} · Changes that affect you — {Immediately|Once a day} · Dissent and conditional premises — Always immediately`; S-02에서는 뒤에 링크 `Notification settings`(→ `/topics/{id}/sharing-settings#notification-settings-heading`), S-01에서는 `Change them under Sharing settings in any of your topics.`
  - 요약 `ul` `aria-label="Daily summaries"`, 줄 `Daily summary for {day} UTC — {Category}: {n} item(s) from that day still need your attention.`
  - 실시간 안내 `p` id `attention-announcement` `aria-live="polite"`(role 없음): 같은 화면 수명 안에서 다음 반영 읽기에 처음 나타난 `announce == true` 항목이 있으면 `New for you: {Category} — {Reason 문장}`(가장 최근 하나), 없으면 빈 문자열. 첫 로드는 안내하지 않는다. 안내 상태는 메모리에만 있다.
  - 빈 목록 `Nothing needs your attention right now.`; 항목 `ul` `aria-label="Attention items"`, `li`(`data-item-key="{item_key}"`)마다 순서대로 `{Importance} · {Category}`, (S-01만) `Topic: {title}`, `Reason: …`(id `attention-reason-{item_key}`), `Impact: …`, `Needed action: …`, (있으면) `Premise: {state}` + (직전 상태가 다르면) ` (was {previous_state})` + ` · Condition: {condition 또는 Unknown}`, (D5) `Conditions: {conditions 또는 None}`, `Since {utc}`(`crate::workbench::utc`), `Unread`/`Read`, 링크들, 미읽음이면 버튼 `Mark as read`(`aria-describedby` = 이유 줄 id). 미읽음이 하나 이상이면 목록 뒤 버튼 `Mark all as read`.
  - 종류별 Reason / Impact / Needed action / 링크(href = S-01 `/topic/{topic_id}#{anchor}`, S-02 `#{anchor}`):
    - E1 `{requester} asked you a clarification question.` / `{requester} is waiting for your answer.` / `Answer it or tell {requester} you cannot answer.` / `Open the request` → `incoming-expert-question-{request_id}`
    - E2 답 `{expert} answered your request.` / `An expert answer is available to you. It is not your understanding check.` / `Read the answer.`; 거절 `{expert} could not answer your request.` / `Your request has no answer.` / `Ask someone else if you still need an answer.` / 둘 다 `Open your request` → `sent-expert-question-{request_id}`
    - E3 `Your request to {recipient} was saved but not sent.` / `{recipient} has not received it.` / `Send it from your private session.` / `Open your request` → `sent-expert-question-{request_id}`
    - C1 `The topic changed after your understanding check at Topic v{v} ({n} change(s)).` / `Your understanding check is no longer current.` / `Check your understanding again at Topic v{current}.` / `Open understanding and stance` → `understanding`
    - C2 `Evidence you cited changed after you recorded this claim.` | `Evidence you cited was withdrawn or became unavailable.` | `Your Only-me material cited here was revised.` / `Your claim may no longer be current.` / `Review your claim.` / `Open your claim` → `claim-{claim_id}`
    - C3 `{raiser} raised an objection to your claim.` / `Your claim is under review.` / `Respond to the objection.` / `Open the objection` → `claim-{claim_id}`
    - C4 `The topic changed after your decision statement at Topic v{v}.` / `Your statement no longer counts toward consensus.` / `State your position again at Topic v{current}.` / `Open decision and consensus` → `decision`
    - D1 `An objection by {raiser} remains unresolved.` / `Members disagree about this claim.` / `Read the objection before relying on this claim.` / `Open the objection` → `claim-{claim_id}`
    - D2 `A claim by {contributor} disputes another claim.` / `The two claims are in unresolved dispute.` / `Read both claims.` / `Open the disputing claim` → `claim-{claim_id}`, `Open the disputed claim` → `claim-{related_claim_id}`
    - D3 `{member} dissents from decision wording v{n}.` / `There is no consensus on this wording.` / `Read the dissent before stating or relying on the decision.` / `Open decision and consensus` → `decision`
    - D4 `A premise of a conclusion changed.` / `A conclusion depends on this premise.` / `Review the conclusion.` / `Open the conclusion` → `claim-{D}`, `Open the premise` → `claim-{P}`
    - D5 `The conditions of decision wording v{n} changed.` / `Statements on earlier wording do not apply.` / 관련 `Review the conditions and state your position.`, 비관련 `Review the conditions.` / `Open decision and consensus` → `decision`
  - 결과·실패: 읽음 성공 status `Marked as read.`; 실패 alert `Could not mark as read. Try again.`; 읽기 실패 alert `Attention items could not be loaded.` + 버튼 `Retry attention items`. 로딩 중에는 role 없는 `Loading attention items…`. S-01에서 `"unauthenticated"`이면 section을 렌더링하지 않고, S-02에서 `"not found"`이면 렌더링하지 않는다(topic 화면이 이미 unavailable을 보임).
  - S-12 개인 절(`SharingSettings` 페이지의 `Ok` 분기, 기존 내용과 "Reload sharing settings" 뒤): `section` `aria-labelledby="notification-settings-heading"`, h2 id `notification-settings-heading` `Your notifications`, 안내 `These settings are yours and apply to all your topics. They only change how new items are announced: your attention list always shows every item you can act on, and no setting widens what you can see.`, `form` `aria-label="Your notification settings"` 안 `fieldset` legend `Expert requests`·`Changes that affect you`마다 radio `Immediately`·`Once a day, as a one-line summary`(현재 값 선택), 고정 줄 `Dissent and conditional premises: always shown immediately. This cannot be turned off.`, 버튼 `Save notification settings`; status `Notification settings saved.`; 실패 alert `Notification settings could not be saved. Try again.`
- 배치·DOM 규칙: S-01 `TopicHome`에서 h1 `Topics`와 nav 뒤, "Open a topic" 카드 앞. S-02 `Topic` route에서 `Sharing settings` 링크·refresh alert 뒤, `crate::workbench::TopicWorkbench` 앞(scope = 그 topic). 목록은 `ul/li`, `article` 금지. 어떤 링크의 접근 이름도 topic 제목과 같지 않다(기존 spec의 `getByRole("link", { name: title, exact: true })` 보호; 제목은 `Topic: {title}` 일반 텍스트). 항목에는 질문·답·claim 본문·이의 이유·자료 제목·S-07 사유 문장을 넣지 않는다(본문은 링크 대상에만; 예외는 범주 3의 전제 condition과 결정 conditions). 기존 S-07·S-08 section에 문구 변경 없이 `id="understanding"`·`id="decision"`만 더한다. 새 `role="status"`/`role="alert"`는 사용자 동작 결과·실패에서만. 모든 attention 상태는 epoch 키 `ProtectedRoutes` 아래에 있어 권한 재확인 때 지워진다.
- live 갱신(SSE 불변): S-01은 `read_attention_reflected(None, minimum)`을 `use_minimum(None, ATTENTION_KINDS)`, S-02는 `use_minimum(Some(topic), ATTENTION_KINDS)`로 다시 읽는다. `ATTENTION_KINDS = [Topic, Material, Claim, Share, AiSession, ExpertRequest, Understanding, Agreement]`. 명령 성공 뒤에는 같은 화면이 반영 읽기를 한 번 더 한다. 개인 이벤트는 알림을 만들지 않으므로 다른 기기의 읽음·설정은 그 기기의 다음 읽기에서 반영된다.
- 이해·입장·합의 비생성(AD-6): 설정·읽음·attention 읽기는 `AlignmentRecorded`·`StanceRecorded`·`Decision*`·`AlignmentInvalidated` 등 어떤 이해·입장·합의 이벤트도 만들지 않고, `TopicUnderstandingService`·`TopicAgreementService`·`ContextAssembler`·`AiImpact`·`ReuseCandidates`는 `notification` 모듈·개인 stream·attention 결과를 읽지 않는다. 화면은 읽음·중요도를 이해·동의 표시로 쓰지 않는다.
- 세 backend(memory·PG·Turso)는 개인 stream 쓰기·읽기에서 같은 결과를 내며 공용 conformance 시나리오로 고정한다. README에 attention list·개인 알림 절과 e2e 목록을 더한다.

**Never:**

- 설정·읽음·중요도로 목록 내용·접근 판정·SSE 결정·`ChangeKind`·재전송을 바꾸지 않는다. 범주 3을 끄거나 묶거나 숨기는 경로(타입·wire·UI·CLI)를 만들지 않는다. 범주 1·2에 "끔"을 만들지 않는다.
- 새 `ChangeKind`·`NotificationDecision` 변형·migration·projection 열·새 read port 메서드·모델 호출·`NotificationPort`(E1 seam) 사용·이메일/푸시·앱 헤더 배지·기기 영속 저장(localStorage·IndexedDB)을 만들지 않는다.
- 다른 사람의 개인 stream을 읽거나 쓰지 않는다(명령은 인증 주체의 stream만 계산한다; 요청에 person id 필드가 없다). 읽음·설정을 다른 구성원에게 어떤 DTO·DOM·알림으로도 보이지 않는다.
- 항목·요약·오류·응답 시간으로 보이지 않는 기록의 존재·개수를 드러내지 않는다(비구성원 scope = 없는 topic과 같은 `"not found"`, 남의·없는·사라진 key 읽음 = 같은 `"not found"`). 부분 목록을 성공으로 돌려주지 않는다.
- 기존 이벤트 바이트·golden hex·`decide_*`·4.5·4.6 wire 키 집합·S-02/S-07/S-08 문구를 바꾸지 않는다. AI 답변 stale(3.10)·요청자가 볼 수 없게 된 대기 요청을 attention 항목으로 만들지 않는다(결정 4).

## I/O & Edge-Case Matrix

| Scenario | Input / State | Expected Output / Behavior | Error Handling |
|----------|--------------|---------------------------|----------------|
| 받은 요청 | 관련 수신자, 대기·Open 요청 | E1 `Normal · Expert requests`, 이유·영향·행동·링크, Unread; 다른 구성원 목록에 없음 | 없음 |
| 응답 후 | 수신자가 답·거절 | 수신자 E1 사라짐; 요청자 E2(답/거절 문구) | 없음 |
| 미발송 요청 | 소진 뒤 미해결, 상향·재개 완료 | 소유자 E3; 발송 뒤 사라짐 | 없음 |
| 이해 낡음 | 본인 확인 뒤 자료 개정·불변 조건 개정 | C1(변경 수 n); 새 확인 뒤 사라짐 | 없음 |
| 내 claim 낡음 | 내가 기록한 claim의 인용 자료 개정·철회·접근 상실 | C2(S-02와 같은 판정); 재검토 뒤 사라짐; 다른 사람 claim은 없음 | 없음 |
| 내 claim 이의 | 다른 구성원이 Reviewing 이의 | 기여자에게 C3; 해소되면 사라짐 | 없음 |
| 진술 낡음 | 관련 구성원 진술 뒤 topic 변경 | C4; 다시 진술하면 사라짐 | 없음 |
| 미해결 이의 | 이의가 Unresolved | 모든 현재 구성원에게 D1 `Important`, 설정 무관, 항상 announce 대상 | 없음 |
| 반박 관계 | `Disputes` 관계 기록 | 모든 구성원에게 D2 | 없음 |
| 결정 이견 | 다른 구성원의 현재 문구 Dissent | D3(본인 Dissent는 본인에게 없음) | 없음 |
| 전제 변경 | DependsOn 결론의 조건부 전제가 재검토로 상태·조건 변경 | 모든 구성원 D4, `Premise:` 줄·두 링크; 결론 재검토 뒤 사라짐 | 없음 |
| 조건 변경 | 결정 문구 개정으로 conditions 변경 | D5, `Conditions:` 줄; 관련 구성원은 진술 뒤 사라짐 | 없음 |
| 조건부 대상 | C2·C3·D1의 claim이 조건부 가정·if 전제 | `premise` 필드·줄 항상 있음 | 없음 |
| 묶음 설정 | 범주 1·2 `DailySummary` | 항목 목록 불변, 해당 범주 `announce == false`, 다음 UTC일에 요약 1줄 | 없음 |
| 범주 3 설정 시도 | wire에 범주 3 값 | 필드가 없어 역직렬화 거부 | 요청 실패 |
| 설정 저장 | Human, 유효 값 | `NotificationDeliverySet` 1개(같은 값이면 이벤트 없음), 현재 설정 반환 | 없음 |
| 설정 재시도 | 같은 command·같은 값 | 첫 결과 replay(현재 설정), 두 번째 이벤트 없음 | 없음 |
| 설정 digest | 같은 command·다른 값 | commit 없음 | Conflict |
| 비인간 | AI 주체 설정·읽음 | 이벤트 없음 | Denied |
| 읽음 | 현재 목록 key | `AttentionItemsMarkedRead`, 항목은 남고 `Read` | 없음 |
| 이미 읽음 | 읽은 key만 | 이벤트 없음, 성공 | 없음 |
| 남의 key | 다른 구성원 항목 key·임의 hex·사라진 항목 key 섞임 | 이벤트 없음, 같은 응답 | NotFound |
| 잘못된 key | 빈 목록·hex 아님 | 이벤트 없음 | Invalid |
| 동시 쓰기 | 같은 개인 stream 버전에 두 명령 | 하나만 commit | Conflict |
| 새 사실 | 읽은 항목 대상에 새 원인 | 새 key → Unread | 없음 |
| 권한 상실 | viewer 제거 | 그 topic 항목 전부 사라짐; S-02 scope NotFound | NotFound |
| 읽기 중 회수 | 하위 읽기 뒤 s2 전에 제거 | 그 topic 항목 제외 | 없음 |
| 비구성원 | scope = 비구성원·없는 topic | 같은 `"not found"` | NotFound |
| 하위 경합 | topic이 읽는 중 계속 바뀜 | 3회 재시도 뒤 전체 실패, 부분 목록 없음 | Conflict |
| SSE | 개인 이벤트 commit | 누구에게도 알림 없음; 기존 kind 결정·재전송 불변 | 없음 |
| 이해·합의 | 설정·읽음 전후 | S-07·S-08 읽기 결과(시각 제외)·ledger의 이해·입장·합의 이벤트 불변 | 없음 |
| 다른 topic | S-02 scope topic A | topic B 항목 없음 | 없음 |
| 미인증 | S-01 | section 없음 | unauthenticated |
| 옛 데이터 | 기존 ledger·golden | 그대로 decode, 개인 stream 없음 = 기본값 | 없음 |

</intent-contract>

## Code Map

- `crates/domain/src/notification.rs`(새), `lib.rs` -- `NotificationEvent{NotificationDeliverySet, AttentionItemsMarkedRead}`·serde·`CanonicalEncode`, `NotificationDelivery`, `AttentionCategory`, `Importance{High, Normal}`·`importance`, `AttentionItemKey`, `NotificationPreferences`·`evolve`·`effective_delivery`, `decide_set_delivery`·`decide_mark_read`, `notification_preferences_stream_id`; `lib.rs`에 `pub mod notification`, `DomainEvent::Notification`, canonical arm `"Notification"`
- `crates/domain/src/access.rs` -- `notification_topic`의 `None` 목록과 `notification_decision`의 `N::None` 목록에 `Notification(_)`, 알림 표 테스트
- exhaustive no-op 목록(새 변형마다; 3.15 리뷰에서 빠졌던 두 곳 포함) -- `crates/domain/src/{comment.rs, artifact/mod.rs, constitution/mod.rs(constitution_facts), substrate/mod.rs}`, `crates/domain/tests/round_opened_golden.rs`, `crates/application/src/projections/{artifact.rs, comment.rs, comment_thread.rs}`, `crates/application/src/services/{anchoring.rs, round_opening.rs(2곳)}`, `crates/application/src/ports/persistence.rs`(`workbench_topic_of` → `None`), `crates/adapters/src/pg/topic_store.rs`(`apply_topic_projection`), `crates/adapters/src/turso/topic_store.rs`(projection 적용 match), 그 밖에 컴파일러가 가리키는 match; `crates/adapters/src/legacy_identity.rs`는 점검만(UUID 이후 도입)
- `crates/domain/tests/notification.rs`(새), `crates/domain/tests/notification_golden.rs`(새), `crates/domain/tests/golden/{notification_delivery_set, attention_items_marked_read}.canonical.hex`(새 2개)
- `crates/adapters/src/{event_wire.rs, ledger_codec.rs}` -- 이름 `"Notification"`·payload·decode; `crates/adapters/tests/event_wire.rs`에 2종 round-trip·payload 키
- `crates/application/src/services/attention.rs`(새), `services/mod.rs`, `lib.rs` re-export -- `AttentionReadPorts`(topic_list·access·workbench·sessions(Option)·content·ledger·clock), `AttentionCommandPorts`(3.15 `SharingPolicyCommandPorts`와 같은 구성), `AttentionService::read_reflected`, `set_notification_settings`, `mark_attention_read`, `read_notification_settings`, `AttentionError`, 결과 타입 `AttentionList{settings, summaries, items}`·`AttentionItem`·`NotificationSettings`; 항목 계산은 kind별 순수 함수로 나눠 단위 테스트
- `crates/application/src/services/expert_request_delivery.rs` -- `IncomingExpertRequest.requester_id`; `services/expert_request.rs` -- (필요하면) `ExpertRequestSummary.recorded_at_micros`
- `crates/application/src/services/context_reason.rs` -- `ContextCause`의 원인 event id를 `pub(crate)`로 읽는 접근자(문구·판정 불변); `services/workbench.rs` -- `Fold`·`objection_models`·`handle` 재사용(출력 불변)
- `crates/application/src/testkit/conformance/persistence.rs` -- 새 시나리오 `notification_preferences_stream`을 `expert_exchange_lifecycle` 뒤에 등록
- `crates/wire/src/attention.rs`(새), `lib.rs` -- 아래 DTO; `crates/wire/src/workbench.rs` -- `TopicWorkbenchWire::claim_review_need`·`ClaimReviewNeedWire`
- `crates/web/src/attention.rs`(새), `lib.rs` -- 서버 함수·`AttentionList{topic_id: Option<String>}`·`NotificationSettings` 컴포넌트·안내 diff 순수 함수; `routes.rs`(S-01·S-02 배치), `sharing_policy.rs`(S-12 절), `understanding.rs`·`agreement.rs`(section id), `workbench.rs`(claim 판정을 wire helper로 교체, DOM 불변)
- `crates/application/tests/attention.rs`(새), `crates/application/tests/notifications.rs`, `crates/server/src/sse/tests.rs`, `crates/server/tests/attention_access.rs`(새) -- 서비스·알림·재전송·서버 함수 두 주체 접근 테스트
- `e2e/attention-list.spec.ts`(새), `e2e/playwright.config.ts` testMatch, `README.md`(새 attention list·개인 알림 절: 범주·중요도 규칙·묶음 의미·읽음·설정 위치·비노출 규칙·서버 함수 이름; S-12 절에 개인 설정 한 문단; e2e 목록에 spec 설명, spec 수 27과 `existing` 프로젝트 기준 수 문구를 실제 값으로)

**wire DTO(`crates/wire/src/attention.rs`, 모두 snake_case enum):**

- `AttentionCategoryWire{ExpertRequests, ChangesAffectingMe, DissentAndPremises}`, `AttentionImportanceWire{High, Normal}`(doc: "High exactly for dissent_and_premises; display order only, never an input to understanding, stance, agreement, access or AI context"), `NotificationDeliveryWire{Immediate, DailySummary}`
- `AttentionListWire{schema_version: u32, scope_topic_id: Option<Uuid>, read_at_micros: i64, settings: NotificationSettingsWire, summaries: Vec<AttentionSummaryWire>, items: Vec<AttentionItemWire>}`
- `AttentionItemWire{item_key: String, category, importance, topic_id: Uuid, topic_title: String, reason: String, impact: String, action: String, #[serde(default, skip_serializing_if = "Option::is_none")] premise: Option<AttentionPremiseWire>, #[serde(default, skip_serializing_if = "Option::is_none")] conditions: Option<String>, links: Vec<AttentionLinkWire>, since_micros: i64, read: bool, announce: bool}` — 세션 id·요청 id·claim id·event id·person id·본문 필드 없음(링크 anchor 문자열 안의 id는 그 viewer가 이미 보는 S-02 anchor뿐)
- `AttentionPremiseWire{state: String, #[serde(default, skip_serializing_if = "Option::is_none")] previous_state: Option<String>, condition: Option<String>}`, `AttentionLinkWire{label: String, anchor: String}`, `AttentionSummaryWire{category, day: String, count: u32}`
- `NotificationSettingsWire{expert_requests, changes_affecting_me}`, `SetNotificationSettingsWire{command_id, expert_requests, changes_affecting_me}`(`deny_unknown_fields`), `MarkAttentionReadWire{command_id, #[serde(default)] topic_id: Option<Uuid>, item_keys: Vec<String>}`
- 서버 함수(`crates/web/src/attention.rs`): `read_attention_reflected(topic_id: Option<String>, minimum: Option<String>) -> ReflectedReadWire<AttentionListWire>`, `read_notification_settings() -> NotificationSettingsWire`, `set_notification_settings(request: SetNotificationSettingsWire) -> NotificationSettingsWire`, `mark_attention_read(request: MarkAttentionReadWire) -> ()`

## Tasks & Acceptance

**Execution:**

- [ ] domain -- `notification` 모듈(이벤트·canonical·stream id·prefs·evolve·결정·범주·중요도·effective 전달), `DomainEvent::Notification`과 위 exhaustive 목록 전부, 알림 표(소유자·다른 구성원·비구성원 모두 `N::None`, `notification_topic` `None`), 결정 표(같은 값 `None`, 다른 값 이벤트, 이미 읽은 key 제외·전부 읽음 `None`, 다른 person 이벤트 evolve 거부), stream id 고정·충돌 회피 테스트, 새 golden 2개, 기존 golden 불변
- [ ] application·persistence -- `services/attention.rs` 읽기·명령, `IncomingExpertRequest.requester_id`, `context_reason` 접근자, conformance `notification_preferences_stream`(PG 계정 FK 때문에 실제 계정 주체로: 설정 → 읽음 2회 commit과 expected version, 낡은 version `Conflict`, replay·digest `Conflict`, `load_events` 순서·decode 동일, `workbench_topic_of` `None`, 어떤 topic `workbench_snapshot.events`에도 없음, 단계별 실패 주입 rollback; 세 backend 같은 transcript)
- [ ] tests -- application `attention.rs`: kind마다 생성·사라짐 조건(E1–E3, C1–C4, D1–D5) 표, 두 구성원(관련 수신자 R `DailySummary`, 비관련 B `Immediate`)에서 각자 자기 항목만·D1은 둘 다 `High`·설정 변경 전후 항목 key 집합 동일, `announce`·요약(가짜 시계로 같은 날 요약 없음/다음 UTC일 1줄/이틀 뒤 없음), 조건부 claim의 `premise` 필수, 읽음이 항목을 없애지 않음·새 원인 새 key, 남의·없는·사라진 key `NotFound`·이벤트 0, 비인간 `Denied`, 재시도·digest, 비구성원 scope `NotFound` = 없는 topic, 하위 읽기 뒤 s2 전에 제거를 commit하는 wrapping reader로 항목 제외, 계속 바뀌는 topic에서 전체 `Conflict`(부분 목록 없음), position = min, 이해·합의 불변(설정·읽음 전후 `TopicUnderstandingService::read`·`TopicAgreementService::read`가 `read_at_micros` 외 같고 새 이벤트가 `Notification`뿐), C2 판정이 `claim_review_need`와 S-02 렌더링에서 같음; `notifications.rs`: 개인 이벤트가 섞인 page에서 모두 `None`·port 추가 읽기 없음
- [ ] server -- `sse/tests.rs` `personal_notification_events_never_notify`(resume(0) replay에 개인 이벤트 2개 + 다른 topic material sentinel: 소유자·다른 구성원 모두 sentinel만 받음); `attention_access.rs`(두 주체를 `with_request_principal`로 번갈아): 미인증 거부, R·B가 각자 자기 항목만·D1은 둘 다, B의 응답에 R의 항목 key·요청 문구 없음, 비구성원 scope `not found` = 없는 topic, R의 key로 B가 읽음 → `not found`·이벤트 0, 설정 저장 뒤 R 목록 key 집합 불변, 응답 JSON 키 집합 고정·세션 id/요청 id/질문 문자열 미포함
- [ ] wire·web -- DTO·서버 함수·컴포넌트·문구 계약 그대로, `claim_review_need` 공용화(S-02 DOM 불변), S-07·S-08 id, S-12 절, 컴포넌트 렌더 테스트(항목 줄 순서·`premise`·링크 href·`article` 없음·status/alert 기본 부재·topic 제목과 같은 링크 이름 없음), 안내 diff 순수 함수 테스트(첫 로드 없음, 새 announce 항목만, DailySummary 범주 무시, 범주 3 항상)
- [ ] e2e·README -- 새 spec 3개 시나리오(아래 Verification), config 등록, README

**Acceptance Criteria:**

- Given 관련 전문가 R(전문가 요청을 `Once a day`로 설정)과 비관련 구성원 B(기본 설정)가 있는 topic, when 요청자가 R에게 요청을 보내면, then R의 S-01·S-02에 그 요청 항목이 이유·영향·필요한 행동·`Normal`과 함께 새로고침 없이 보이되 실시간 안내는 없고, B에게는 항목·안내가 없다(이후 fence 이벤트까지 확인).
- Given 같은 topic, when 한 claim의 이의가 `Unresolved`가 되면, then R과 B 모두에게 `Important · Dissent and conditional premises` 항목과 실시간 안내가 설정과 무관하게 보인다.
- Given 조건부 전제에 의존하는 결론, when 전제의 상태나 조건이 재검토로 바뀌면, then 모든 구성원이 전제 상태·조건과 결론·전제 링크를 가진 `Important` 항목을 보고, 결론을 재검토하면 사라진다.
- Given 보이는 항목, when 사용자가 `Mark as read`를 누르고 다시 열면, then 항목은 `Read`로 남아 있고 다른 구성원의 같은 종류 항목 상태는 그대로이며, 행동이 끝나면(답·해소·재검토·권한 상실) 읽음과 무관하게 사라진다.
- Given 설정·읽음 변경 전후, when S-07·S-08과 ledger를 확인하면, then 이해 정렬·입장·합의 상태와 이벤트는 바뀌지 않고 목록의 항목 집합도 같다.
- Given 기존 golden과 ledger 바이트, when 테스트를 돌리면, then 그대로이고 새 golden 2개만 더해진다.
- Given PG·Turso compose, when 등록된 e2e 전체(새 spec 포함 27개)를 돌리면, then 모두 통과한다.

## Implementation Notes

**구현된 파일(층별):**
- domain: `crates/domain/src/notification.rs`(새; 범주·중요도·전달·`AttentionItemKey`(hex serde/canonical)·`NotificationEvent`·`NotificationPreferences::evolve(person_id, event)`·`decide_*`·`notification_preferences_stream_id`), `lib.rs`(`DomainEvent::Notification`·canonical), `access.rs`(`notification_topic` None·`notification_decision` None·표 테스트), no-op 목록(`comment.rs`, `artifact/mod.rs`, `constitution/mod.rs`, `substrate/mod.rs`, `tests/round_opened_golden.rs`), 테스트 `tests/notification.rs`·`tests/notification_golden.rs`, 새 golden 2개(`notification_delivery_set`, `attention_items_marked_read`).
- application: `services/attention.rs`(새; `AttentionService::read_reflected`, `set_notification_settings`, `mark_attention_read`, `read_notification_settings`, `AttentionError`), `lib.rs` re-export, `services/{context_reason,expert_request,expert_request_delivery}.rs`(원인 event id 접근자·`ExpertRequestSummary.recorded_at_micros`·`IncomingExpertRequest.requester_id`), no-op 목록(`ports/persistence.rs`, `projections/{artifact,comment,comment_thread}.rs`, `services/{anchoring,round_opening}.rs`), conformance `notification_preferences_stream`, 테스트 `tests/attention.rs`(25개)·`tests/notifications.rs`.
- adapters: `event_wire.rs`·`ledger_codec.rs`·PG/Turso `topic_store.rs`(no-op 분기), `tests/event_wire.rs`(2종 round-trip). `legacy_identity.rs`는 이벤트 종류 분기가 없어 변경 없음.
- wire: `attention.rs`(새 DTO), `workbench.rs`(`ClaimReviewNeedWire`, `claim_cited_evidence_changed`·`claim_evidence_unavailable`·`claim_private_material_revised`·`claim_review_need`).
- web: `attention.rs`(서버 함수 4개·`AttentionList`·`NotificationSettings`·`announce`), `routes.rs`(S-01·S-02 배치), `sharing_policy.rs`(S-12 절), `understanding.rs`·`agreement.rs`(section id), `workbench.rs`(claim 판정을 wire helper로 교체, DOM 불변).
- server: `src/sse/tests.rs`(`personal_notification_events_never_notify`), `tests/attention_access.rs`.
- e2e·문서: `e2e/attention-list.spec.ts`, `playwright.config.ts`, `README.md`, 기존 `ai-stale`·`invariant-impact` spec의 `stableText`가 `Loading attention items…` 사라짐을 기다리도록 보강.

**계획 밖 결정(보수적 선택):**
- 서비스는 wire DTO(`AttentionListWire`·`NotificationSettingsWire`)를 직접 반환한다(application 전용 결과 타입을 따로 두지 않음). `read_reflected`는 `ClockPort`가 이미 ports에 있어 `now_micros` 인자를 받지 않는다. `AttentionReadPorts`는 하위 서비스가 `Arc`를 요구해 `Arc` 필드 + `&dyn LedgerReaderPort`(`AppState.ledger_reader`가 `Box`)로 구성한다.
- 한 topic의 읽기 일관성(PG 비용 수정 뒤): topic마다 전체 `workbench_snapshot`은 시도당 1회(s0)만 읽고, `TopicWorkbenchService`·`TopicUnderstandingService`·`TopicAgreementService`·`ExpertRequestDelivery`의 모든 하위 읽기는 그 s0를 돌려주는 시도 한정 포트(`Pinned`·`PinnedSessions`; 전문가 교환 읽기는 참여자별 1회 캐시)로 서비스한다. 최종 인가는 새로 읽는 가벼운 `topic_access_snapshot`(s2)로 viewer 구성원·전문가 사실을 다시 판정하고(E1·E2는 s2 facts로 다시 판정), s2의 topic 버전이 s0와 다르면 `Conflict`로 다시 읽는다(읽기 1회 + 재읽기 최대 3회 = 시도 4회, 이후 전체 `Conflict`). 모든 항목과 event id 조회가 같은 s0에서 나오므로 못 찾아 조용히 빠지는 항목이 없다. 구성원이 s2 전에 제거되면 그 topic은 오류 없이 제외(S-02 scope는 `NotFound`). s0에 해당 사실이 없으면 그 읽기를 건너뛴다(claim 없음 → workbench 읽기 없음, viewer의 정렬 확인 없음 → S-07 읽기 없음, 결정 없음 → S-08 읽기 없음, topic에 세션 없음 → 전문가 읽기 없음).
- 비용 수정 근거: PG `begin_topic_projection_read`는 모든 읽기에서 전역 배타 advisory lock(`pg_advisory_xact_lock`)을 잡아 읽기와 커밋을 직렬화한다. 처음 구현은 topic당 전체 snapshot을 7회(+ 하위 읽기마다 가벼운 읽기) 읽어, 구성원인 topic이 늘어난 S-01(로그인 직후 홈)과 모든 열린 화면의 reflected 재읽기가 같은 lock을 오래 잡아 e2e가 느려지고 흔들렸다. 지금은 topic당 전체 snapshot 1회 + 가벼운 읽기 1회다(application 테스트가 `last == 2`로 고정). 클라이언트는 변경 알림 뒤 읽기를 300ms 지연해 연속 알림이 마지막 하나로 합쳐지고(이전 future는 시작 전 취소), `ATTENTION_KINDS`에서 `Share`를 뺐다(공유는 항목을 만들거나 없애지 않는다; 접근 상실은 `AccessRecheck`가 처리).
- D5 `conditions`: 현재 문구에 조건이 없으면 `Some("")`을 보내고 화면이 `Conditions: None`으로 그린다(`None`은 D5가 아님을 뜻함).
- C2 판정이 여러 개 동시에 참이면 `claim_review_need`의 우선순위는 Private → CitedEvidenceChanged → EvidenceUnavailable(S-02 DOM은 세 조건을 각각 그대로 그림). C2 key의 revision은 인용 자료의 viewer 가시 `MaterialRevised/Withdrawn/AccessLost` 중 마지막, 없으면 그 claim의 `ClaimRecorded` event id.
- D4: 리뷰가 condition을 비우면 이전 condition 유지(도메인·워크벤치 fold와 같음); condition 비교는 본문 텍스트로 한다.
- E3 `unsent_request`는 소진되지 않은 흐름에서는 요청이 즉시 발송(Pending)되므로 생기지 않는다(한도 소진 뒤 미해결일 때만); 서버 함수 테스트는 E1·C3·D1을 사용하고 E3는 application 테스트가 고정.
- S-12의 설정 불러오기 실패·재시도 문구(`Notification settings could not be loaded.`, `Retry notification settings`, `Loading notification settings…`)는 계획에 없어 추가했다.
- conformance의 단계별 실패 주입은 Turso `AfterFirstEvent`(이벤트 수 ≥ 2에서 발동) 때문에 선행 topic 이벤트가 있는 fresh 저장소에서 수행한다.

**검증한 명령:** `cargo check --workspace --all-targets --features ideapot-adapters/pg,ideapot-adapters/turso`; `cargo test -p ideapot-domain`(새 golden 2개 포함, 기존 golden 무변경); `-p ideapot-wire`; `-p ideapot-web --features server`; `-p ideapot-application --test attention --test notifications --test persistence_conformance`; `-p ideapot-adapters --test event_wire`; Turso conformance; PG conformance(`--ignored`, 55434); `-p ideapot-server --lib personal_notification`·`--test attention_access`; `cargo fmt --check`; workspace clippy `-D warnings`(pg+turso)·`ideapot-web --features server --all-targets`·wasm32 clippy.

**검증하지 못한 것:** Playwright e2e 전체(새 spec 포함 27개, PG·Turso compose, `--repeat-each=2`)와 `cargo xtask`·전체 `cargo test --workspace`·라이선스 deny는 실행하지 않았다(오케스트레이터 몫). e2e spec은 구문 검사만 했고 실제 브라우저 흐름(특히 R 제거 뒤 소유자의 열린 S-02 E2 항목이 실시간으로 사라지는지, S-01 60초 로딩)은 미검증. 하루 요약의 실제 날짜 전환은 fake clock application 테스트로만 고정.

## Plan Change Log

## Review Triage Log

### 2026-11-01 - Review pass (haiku-5.5 reviewer)
- verdicts: 8 findings - high 0, medium 0, low 8, false 0, maybe-false 0
  - `[patch]` e2e `attentionRead` 15 s 기본 timeout → 60 s 명시. 반영.
  - `[patch]` `stableText`가 로딩 문구 사라짐만 기다림 → 'Needs your attention' 제목 가시성 대기 추가. 반영.
  - `[patch]` 공허한 `Aligned at Topic` 부재 단언 → 양성 대기 추가. 반영.
  - `[defer→patch]` `claim_review_items` 폴백 키 `(claim_id,0)` → 항목 생략. 반영.
  - `[defer→patch]` mark 오류 시 목록 재조회. 반영.
  - `[defer→patch]` `item_keys` 불변식은 producer 쪽 문서화. 반영(동작 변경 없음).
  - `[defer]` `dissent_items`의 handle→id 역조회(핸들 충돌 시 오키잉; 누출 없음) → deferred-work.
  - `[bad_spec]` 라이브 안내가 이유 문장을 반복 → 향후 locator는 exact 사용; 코드 변경 없음.

### 2026-11-01 - 재검토 (PG 성능 수정: 토픽당 snapshot 1회 공유, haiku-5.5 reviewer)
- 배경: PG compose e2e에서 attention-list 뒤의 기존 spec(`invariant-impact`, `consensus`)이 반복 실패했다. 원인은 PG 투영 읽기마다 전역 advisory lock을 잡는 구조에서 attention 읽기가 토픽당 `workbench_snapshot` 7회를 해서 락을 오래 잡은 것이다. s0 1회 + 가벼운 s2 1회로 줄이고 클라이언트 재조회를 300 ms 합쳤다.
- verdicts: 2 findings - high 0, medium 0, low 2
  - `[low]` `[patch]` `expert_request_delivery.rs`의 '두 snapshot' 주석은 attention 경로에서 둘 다 s0라서 오해를 부른다(최종 판정은 attention의 s2에서 수행). 주석 정정.
  - `[low]` `[defer]` 전문가 교환은 live로 읽혀 토픽 버전 검사 밖에 있다. 한 번의 새로고침 동안 직전 상태가 보일 수 있으나 s2에서 E1/E2 가시성을 다시 판정하므로 비수신자에게 새지 않는다.

## Design Notes

- **읽어서 계산하는 이유:** attention 항목은 이미 ledger에 있는 사실(요청·응답, 자료 변경 원인, 이의, 관계, 진술, 결정 개정)의 viewer별 "다음 단계가 나에게 있음" 판정이다. 저장하면 권한·관련·해소 사실이 바뀔 때마다 곧 거짓이 되고 회수 처리가 더 필요하다. 기존 서비스가 이미 AD-8 판정·두 번째 snapshot 재검증을 하므로 그 결과를 재사용하고, attention은 id 결합과 최종 구성원 재확인만 더한다. 비용: S-01은 구성원인 topic 수만큼 workbench·S-07·S-08·전문가 읽기를 한다(파일럿 규모 허용, 색인·캐시는 후속).
- **개인 stream과 읽음 이벤트로 정한 이유(결정 1·2):** 3.15는 개인 상태를 두지 않았으므로(정책 stream만) 그 패턴(고정 namespace UUID v5 stream, `load_events` 접기, 명시 expected version)을 개인 stream에 그대로 쓴다. AD-6이 읽음을 독립 이벤트 유형으로 두고, 두 브라우저·두 기기에서 같은 읽음 상태가 필요하며, AD-13은 보호된 상세를 기기에 영속하지 않으므로 클라이언트 저장은 맞지 않는다. 읽음 key는 digest라 개인 stream에도 다른 기록의 id가 남지 않는다. 비용: 클릭마다 이벤트 1개, read 집합은 계속 자란다(파일럿 허용).
- **AD-2 해석(결정 6):** 읽음 명령은 key가 현재 목록에 있는지 확인하려고 topic들을 읽지만 그 버전을 선언하지 않는다. 확인은 쓰레기 key를 막는 필터일 뿐이고, 경합으로 사라진 항목을 읽음으로 표시해도 아무 판단·표시에 영향이 없다(항목이 없으면 읽음은 쓰이지 않음). 판단의 유일한 가변 입력인 개인 stream 버전은 선언한다. 설정 명령은 topic을 읽지 않는다.
- **"실시간 알림"의 뜻(결정 3):** 이 제품의 SSE는 내용 없는 무효화이며 AD-15·티켓이 그대로 두라고 한다. 그래서 묶음 설정은 SSE가 아니라 사람에게 새 항목을 알리는 방식만 바꾼다: 즉시 = 열린 S-01/S-02에서 새 항목을 aria-live로 한 줄 안내, 하루 한 번 = 같은 날 안내 없이 다음 UTC일에 범주별 한 줄 요약. 목록 자체는 항상 같다. 이메일·푸시·헤더 배지는 범위 밖이다.
- **본문을 항목에 넣지 않는 이유:** 이유·영향·행동은 관계자 handle·버전·개수로 충분하고 상세는 링크 대상이 이미 권한 판정 뒤 보여 준다. 본문을 복제하면 노출 표면이 늘고, 4.5에서 배운 것처럼 기존 spec의 `getByText` exact·strict 검사가 두 번 맞는다. 범주 3의 전제 condition과 결정 conditions만 예외다(EXPERIENCE: 조건부 결론은 전제 상태·조건을 유지).
- **이의 두 갈래(결정 9):** `Reviewing` 이의는 claim 기여자의 할 일(범주 2)이고, `Unresolved`는 판단이 갈린 이견이라 모든 구성원에게 숨기지 않는다(범주 3, `High`).
- **e2e 주의(이전 리뷰 교훈):** 문구를 컴포넌트와 1:1로 대조한다. 개인 설정은 계정에 영속되므로 spec은 시작할 때 `read_notification_settings` 응답으로 현재 값을 읽고 필요한 값으로 바꾸며 끝에서 `Immediately`로 되돌린다(3.15 재실행 교훈). 같은 날 실행이라 요약 줄의 존재는 단정하지 않는다(이전 실행의 남은 항목이 어제 요약을 만들 수 있음; 요약은 가짜 시계 application 테스트가 고정). 항목은 `li[data-item-key]`·이유 줄 문구로 범위를 잡고, 같은 이름 버튼(`Mark as read`)은 그 `li` 안에서 찾는다. 같은 이름 radio는 `getByRole('group', { name: 'Expert requests' })` 안에서 찾는다. 비동기 목록은 `read_attention_reflected` 응답을 기다린 뒤 단정하고, 다른 구성원의 "없음" 단정은 이후 fence 이벤트를 받은 뒤 한다. 시각은 정확히 비교하지 않는다. 구현자는 기존 spec이 S-01·S-02에서 새 section의 문구와 겹치는 locator를 쓰는지 한 번 검색한다. 모든 page에 `page.setDefaultTimeout(15_000)`.
- **프라이버시 리뷰 체크리스트:** (1) 모든 항목이 같은 viewer의 기존 권한 판정 읽기에서만 나오고 최종 s2 구성원·전문가 정책 재확인을 거치는가 (2) wire·DOM·접근성 이름·링크·`data-*`에 세션 id·요청 id 원문·person id·event id·질문·답·claim 본문·이의 이유가 없는가(S-02 anchor id 제외) (3) 비구성원·없는 topic·남의 key·사라진 key가 같은 응답이고 처리 경로가 key 유효성과 무관하게 같은가 (4) 개인 이벤트가 어떤 주체에게도 SSE를 만들지 않고 기존 kind 결정이 그대로인가 (5) 설정이 목록 내용·범주 3·접근에 영향이 없는가(테스트로 key 집합 비교) (6) 읽음·중요도가 이해·입장·합의·AI 맥락의 입력이 아닌가 (7) 부분 실패가 부분 목록이 아닌 오류인가 (8) 브라우저 영속 저장이 없는가.
- **선행 조건:** 4.6(전문가 응답)이 commit된 뒤 시작하고 그 commit을 `baseline_revision`으로 둔다. 이 계획의 4.6 이름(`expert_exchanges_for`, `ExpertRequestDelivery::{incoming_reflected, sent_reflected}`, `IncomingExpertRequest`, `SentExpertRequest`, `ExpertResponseSummary.available`, `incoming-expert-question-{id}`·`sent-expert-question-{id}` anchor)은 작업 트리의 미commit 4.6 코드에서 확인한 것이며, 달라졌으면 같은 의미의 최종 이름을 쓴다.
- **남는 위험:** 받은 답·거절(E2)과 `Disputes` 관계(D2)는 행동이 끝나는 사건이 없어 볼 수 있는 동안 계속 목록에 있다(결정 5). 개인 이벤트는 SSE가 없어 다른 기기의 읽음·설정은 다음 읽기에서 반영된다. 수신자가 볼 수 없게 된 대기 요청·AI 답변 stale은 항목이 아니다(S-03에 이미 표시). S-01 읽기 비용이 topic 수에 비례한다. 하루 요약은 UTC 날짜 기준이다.

**사용자 결정 필요** (plan checkpoint, 권장 기본값으로 진행 가능):

1. 읽음 저장 — 기본값: 그 사람의 개인 stream에 `AttentionItemsMarkedRead`(digest key) 이벤트로 저장해 기기·브라우저 사이에 같다. 대안: 화면 메모리에만(새로고침하면 모두 미읽음, 이벤트 없음).
2. 설정 범위 — 기본값: 사람 단위(모든 topic에 적용), 아무 topic의 S-12 "Your notifications"에서 바꾼다. 대안: topic별 설정(개인×topic stream).
3. "알림"의 뜻 — 기본값: 열린 S-01/S-02의 aria-live 한 줄 안내(즉시)와 다음 UTC일 범주별 한 줄 요약(하루 한 번). SSE·헤더·이메일은 그대로/없음. 대안: 앱 헤더에 미읽음 배지 추가.
4. 항목 어휘 — 기본값: E1–E3, C1–C4, D1–D5(위 정의). AI 답변 stale과 "수신자가 볼 수 없게 된 대기 요청"은 제외. 대안: 둘을 범주 2·1 항목으로 추가.
5. 끝이 없는 항목 — 기본값: 받은 답·거절(E2)은 답을 볼 수 있는 동안, `Disputes`(D2)는 기록이 있는 동안, 비관련 구성원의 D5는 그 문구가 현재인 동안 남는다(읽음은 지우지 않음). 대안: E2를 요청자가 "Done"을 누를 때까지(새 이벤트), 또는 D2 제외.
6. AD-2 해석 — 기본값: 읽음 batch는 개인 stream만 선언하고 key 확인에 읽은 topic 버전은 선언하지 않는다. 대안: 읽은 모든 topic에 `TopicSnapshotGuard`(다른 구성원 활동마다 읽음이 `Conflict`가 됨).
7. 본문 비포함 — 기본값: 항목에 질문·답·claim·이의 본문을 넣지 않고 범주 3의 전제 condition·결정 conditions만 담는다. 대안: 짧은 발췌(80자) 포함.
8. 하루 요약 창 — 기본값: 직전 UTC 달력일에 생긴 항목 중 지금도 목록에 있는 것의 수를 다음 UTC일 동안 범주별 한 줄로. 대안: 사람별 시간대·시각 설정.
9. 이의 분류 — 기본값: Reviewing 이의는 claim 기여자의 범주 2, Unresolved는 모든 구성원의 범주 3. 대안: 모든 열린 이의를 범주 3으로.
10. 부분 실패 — 기본값: 한 topic이라도 3회 재시도 뒤 읽지 못하면 S-01 전체가 오류(중요 항목이 조용히 빠지지 않게). 대안: 실패한 topic만 "could not be loaded" 줄로 표시하고 나머지 표시.

## Verification

**Commands:** (`set -o pipefail`, run-owned 로그, `RUST_LOG` 해제, 컨테이너에서 물려받은 `CARGO_TARGET_DIR`)
- `cargo fmt --check`; `cargo clippy --workspace --all-targets --features ideapot-adapters/pg -- -D warnings` -- expected: exit 0
- `cargo test --workspace` -- expected: exit 0(기존 golden 무변경, 새 golden 2개 통과)
- `DATABASE_URL=… cargo xtask conformance`; PG ignored suite -- expected: exit 0(`notification_preferences_stream` 세 backend 같은 transcript)
- web wasm build·wasm32 clippy -- expected: exit 0
- RustFS가 있는 PG·Turso compose e2e -- expected: 전체 27 spec 통과. 새 `e2e/attention-list.spec.ts`(`existing` 프로젝트; 계정 `tracer_owner` 요청자·`tracer_observer` 관련 전문가 R·`tracer_consultant` 비관련 구성원 B, seed `members: [observer, consultant]`, `related: [{handle: "tracer_observer", reason: "Reviews pilot evidence {unique}"}]`와 같은 fixture에 `members: [observer]`만 있는 두 번째 topic, `IDEAPOT_QUESTION_LIMIT ≥ 2`, 요청 발송은 4.5 흐름을 spec 안 helper로, claim·이의·관계·재검토는 CLI `admin workbench --as … --command …`; 시작 시 R·B 설정을 읽어 R=`Once a day`(전문가 요청)·B=`Immediately`로 맞추고 끝에서 되돌림):
  1. 두 브라우저 접근·설정 무관 이견(R·B 각자 context): 소유자 질문 → R에게 고유 질문 요청 발송 → R의 S-02·S-01 목록에 `Normal · Expert requests`·`Reason: tracer_owner asked you a clarification question.`·`Needed action: Answer it or tell tracer_owner you cannot answer.`·`Unread`, 링크 href `#incoming-expert-question-…`, `#attention-announcement` 빈 문자열(묶음), R `page.content()`에 질문 문구·session id 없음 → B 목록·응답에 항목 없음(CLI 공개 자료 등록 fence 수신 뒤) → CLI로 소유자 claim에 B가 이의 → 소유자 C3 `Normal · Changes that affect you`·announce 안내 `New for you: Changes that affect you — tracer_consultant raised an objection to your claim.` → 소유자가 CLI로 `Unresolved` 해소 → R·B·소유자 모두 새로고침 없이 `Important · Dissent and conditional premises`·`Reason: An objection by tracer_consultant remains unresolved.`, R에게도 안내 표시(범주 3 항상 즉시), 응답 `importance: "high"`·키 집합 정확히 `action, announce, category, impact, importance, item_key, links, read, reason, since_micros, topic_id, topic_title`(premise·conditions 없는 경우) → R이 D1 `Mark as read` → `Marked as read.`·`Read`, 새로고침 뒤에도 `Read`, B의 같은 항목은 `Unread` → R·B의 S-07·S-08 section innerText가 설정·읽음 전후 같음, 소유자 화면에 `/^Aligned at Topic/` 없음.
  2. 전제 변경과 사라짐: CLI로 조건부 가정 전제 P(condition `C1-{unique}`)·결론 D·`RelateClaim{D DependsOn P}` → P를 같은 상태로 condition만 `C2-{unique}`로 재검토(`ReviewClaim`, 근거 없이 가능한 경로) → R·B 모두 새로고침 없이 `Important · Dissent and conditional premises`·`Reason: A premise of a conclusion changed.`·`Premise: Conditional assumption · Condition: C2-{unique}`, 링크 `Open the conclusion` → `#claim-{D}`·`Open the premise` → `#claim-{P}`, R에게도 안내 표시 → D 재검토 → 두 사람 목록에서 사라짐(상태 변경 경로 `(was …)`는 application 테스트가 고정). R이 1의 요청에 답(4.6 흐름) → R의 E1 사라짐, 소유자에게 `Reason: tracer_observer answered your request.` → 소유자 `Mark as read` 뒤에도 남음 → CLI `topic-member remove`로 R 제거 → 소유자의 E2 사라짐, R S-01에 그 topic 항목 없음·S-02 Topic unavailable.
  3. S-12 개인 설정: `Sharing settings` → `Your notifications` 절, 두 fieldset의 현재 선택, 고정 줄 `Dissent and conditional premises: always shown immediately. This cannot be turned off.` → B가 `Changes that affect you`를 `Once a day, as a one-line summary`로 저장(payload `payload.request.{command_id, expert_requests, changes_affecting_me}`, 응답 키 정확히 `changes_affecting_me, expert_requests`) → `Notification settings saved.`, 다시 열어도 선택 유지, B의 S-01 설정 줄 갱신 → 저장 전후 `read_attention_reflected`의 `item_key` 집합 같음 → B가 구성원이 아닌 두 번째 seed topic의 S-12와 `read_attention_reflected(그 topic)`은 없는 topic과 같은 Topic unavailable/`not found`(개인 절 없음) → 값 되돌림.
- 라이선스 deny와 NOTICE diff -- expected: exit 0(새 의존성 없음)
- `git diff --stat <baseline> -- crates/domain/tests/golden/` -- expected: 새 파일 2개만, 수정 없음

## Auto Run Result

- 결과: built. 2026-11-01.
- 게이트(전부 통과): fmt, clippy(+s3/extract), workspace_test 1051 passed, local_blob, s3_blob, extraction, pg_ignored, conformance(memory/PG/Turso), xtask_verify, wasm_build, wasm_clippy, license, e2e_pg 64 passed, e2e_turso 64 passed.
- 첫 게이트에서 PG e2e가 attention-list 뒤의 기존 spec(`invariant-impact`, `consensus`)에서 반복 실패했다. 원인은 attention 읽기가 토픽당 snapshot을 7회 해서 PG의 전역 advisory lock을 오래 잡은 것이었고, 토픽당 full snapshot 1회 + 가벼운 접근 snapshot 1회로 줄이고 클라이언트 재조회를 300 ms로 합쳐 해결했다. 이후 전체 게이트에서 PG e2e 단계가 기준(약 600 s)보다 짧은 496 s로 통과했다.
- 리뷰: haiku-5.5 reviewer 2회(초기 + 성능 수정 재검토), 결함 0건(low 패치 반영 + defer 2건은 deferred-work).
- 새 이벤트 `Notification` 2종과 golden 2개(기존 golden 변경 없음), 마이그레이션·의존성 없음.
