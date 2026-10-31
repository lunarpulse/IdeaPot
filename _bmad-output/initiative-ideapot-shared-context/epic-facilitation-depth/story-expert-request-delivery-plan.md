---
title: '전문가 명료화 요청 미리보기와 수신자 전달'
type: 'feature'
ticket: '5'
created: '2026-10-31'
status: 'built'
baseline_revision: '60998114b53c75f9adb3ce7dd2921f04ca7d8e59'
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
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-facilitation-depth/story-expert-request-record-plan.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-facilitation-depth/story-answer-reuse-plan.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-inputs-and-change/story-sharing-defaults-plan.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md'
warnings: ['oversized']
deferred: []
---

<intent-contract>

## Intent

**Problem:** 4.4는 전문가 요청을 원 비공개 세션 stream에 기록하고(`ExpertRequestRecorded`) 발송과 질문 한 개 차감을 한 commit으로 묶었지만(`ExpertRequestDispatched`), 사람이 쓸 화면이 없고 요청은 세션 소유자만 읽는다. 수신자는 요청이 있는지 모르고 읽을 수도 없으며 알림도 받지 않는다. 사용자 결정(2026-10-31)은 AI가 제안한 후보 중 현재 권한이 있는 관련 구성원을 사람이 직접 고르고, 보내기 전에 사안·이유·대상·공개 범위를 미리 보는 것이다. 원 비공개 세션은 수신자에게 열리면 안 된다.

**Approach:** 새 이벤트·migration 없이 4.4 기록 위에 세 표면을 더한다. (1) S-03에서 소유자가 자기 AI turn의 "Ask an expert about Q&A n"을 누르면 서버가 그 topic의 현재 관련 구성원(본인 제외)을 관련 이유와 함께 후보로 돌려주고(모델 호출 없음), 사람이 한 명을 고르고 질문·이유를 확인한 뒤(그 turn의 AI 후속 질문 제안으로 미리 채움) 미리보기에서 수신자가 받을 내용 그대로와 한도 차감을 확인하고 "Send request"로 4.4 `request_expert_clarification`을 부른다. 소유자는 자기 요청의 상태(대기·미해결과 그 이유·수신자가 아직 볼 수 있는지)를 같은 패널에서 보고 미해결 요청을 명시 발송한다. (2) 수신자는 topic 화면의 "Expert requests for you" 목록에서 자기에게 발송된(대기) 요청만 요청자 handle·질문·이유·공개 범위·맥락 버전·발송 시각으로 본다. 이 읽기는 새 좁은 read port(topic의 세션 stream에서 자기에게 온 발송 요청만, 그 본문만)와 domain 정책 `AccessTarget::ExpertRequest`(수신자 = 현재 구성원 ∧ 현재 관련 구성원, 요청자 = 현재 구성원)로 두 번 판정한다. (3) `ExpertRequestDispatched`는 위 정책을 통과한 현재 수신자에게만 내용 없는 새 알림 종류 `expert_request`를 보내고, SSE 재전송은 전달 시점의 현재 사실로 다시 판정한다. 권한 회수 뒤 수신자는 아무것도 읽거나 받지 못하고 요청자는 "수신자가 더 이상 볼 수 없음"을 본다.

## Boundaries & Constraints

**Always:**

- 저장(AD-2·AD-3): 4.4의 이벤트·결정·한도 계약을 그대로 쓴다. 생성은 4.4 `request_expert_clarification`, 명시 발송은 4.4 `dispatch_expert_request`(서버 함수 `send_expert_request`)뿐이고, 원 세션 질문 한도 차감·동시성·멱등·미해결 규칙은 4.4가 이미 보장한다. 4.5는 읽기·알림·UI만 더한다. 수명주기는 그대로 `Unresolved`·`Pending`이며 4.5 끝에서 `Pending`은 "수신자가 볼 수 있고 아직 응답이 없음"이다(응답은 4.6).
- 수신자 정책(AD-8, domain 단일 판정): `ideapot_domain::access::AccessTarget::ExpertRequest { topic: &TopicAccessFacts, requester: Uuid, recipient: Uuid }`를 `decide_access`에 더한다. 판정: principal이 현재 구성원이어야 하고(아니면 `Deny(TopicMembership)`), principal == requester면 허용, principal == recipient이고 `crate::ai_session::expert_recipient_eligible(topic, requester, recipient)`(recipient ∈ members ∩ related, ≠ requester)이고 `topic.members.contains(requester)`면 허용, 그 밖은 `Deny(PrivateOwner)`. 공개 helper `pub fn expert_request_visible(principal, topic, requester, recipient) -> bool`와 application 정적 래퍼 `AccessService::<dyn AccessReadPort>::expert_request_visible(principal: Uuid, facts: &TopicAccessFacts, requester: Uuid, recipient: Uuid) -> bool`(호출부는 `&snapshot.access.facts`·`&snapshot.facts`를 넘김)를 두고 모든 읽기·알림·요청자 표시가 이것만 쓴다. 요청자 제거 시 숨김은 S-04 공유의 `topic.members.contains(&share.sharer)` 선례를 따른다.
- 수신자가 보는 요청: 상태가 `Pending`이고 위 정책을 통과한 것뿐이다. `Unresolved`는 수신자에게 어떤 경로로도(목록·알림·오류 문구) 보이지 않는다. 보이는 필드는 정확히 `request_id`, 요청자 handle, 질문, 이유, 기록된 맥락 버전(`context_topic_version`), 발송 시각(`dispatched_at_micros`)이다. 세션 id·`source_turn_id`·turn·답변·근거·요약·insight·command id·요청자 잔여 한도·수신자 id는 DTO에 필드로 존재하지 않는다.
- 존재 비노출: 같은 topic의 비수신 구성원과 받은 요청이 없는 수신자는 같은 응답(빈 목록)을 받는다. 비구성원·없는 topic은 기존과 같은 `"not found"`다. 후보·소유자 목록 서버 함수는 4.4처럼 `owned_ai_session` 선확인으로 비소유자에게 `"not found"`다.
- 새 read port(`crates/application/src/ports/ai_session.rs`의 `AiSessionReadPort`, 필수 메서드 2개, 기본 구현 없음):
  - `async fn expert_request_recipient(&self, session_id: Uuid, request_id: Uuid) -> Result<Option<Uuid>, PortError>` — 메타데이터 전용(본문을 읽지 않음). 그 세션 stream의 `ExpertRequestRecorded.recipient_id`, 없으면 `None`. 알림 판정에서만 쓴다.
  - `async fn expert_requests_addressed_to(&self, topic_id: Uuid, recipient: Uuid) -> Result<AddressedExpertRequests, PortError>` — 한 read snapshot에서 그 topic의 모든 세션 stream(`ai_session_projection.topic_id`)을 `fold_expert_request`로 접고 `recipient_id == recipient ∧ status == Pending`인 요청만 남긴 뒤 그 요청들의 질문·이유 본문만 채운다. 반환 `AddressedExpertRequests { requests: Vec<AddressedExpertRequest>, position: LedgerPosition }`(position = 같은 snapshot의 ledger head), `AddressedExpertRequest { session_id, requester_id /* 세션 owner */, topic_id, request: ExpertRequestRecord }`. 정렬은 `(dispatched_at_micros desc, request_id desc)`. 다른 요청의 본문은 읽지 않는다. 권한 판정은 하지 않는다(호출자 책임, 주석으로 명시).
- 기록 모델: `ExpertRequestRecord`에 `recorded_at_micros: i64`, `dispatched_at_micros: Option<i64>`를 더하고 `fold_expert_request(requests, event, event_id, causation_id, recorded_at_micros: i64)`로 envelope의 `header.recorded_at`(UTC µs)를 받는다. memory·PG·Turso `session_content`와 새 메서드가 같은 helper를 쓴다. 이벤트 바이트·canonical encoding·golden은 그대로다.
- 수신자 읽기 서비스(두 번째 snapshot 재검증): `ExpertRequestDelivery::incoming_reflected(viewer, topic_id) -> Result<(Vec<IncomingExpertRequest>, LedgerPosition), AiSessionCommandError>` — ① s1 = `workbench_snapshot(topic)`(없거나 viewer가 topic 비구성원이면 `NotFound`) ② `expert_requests_addressed_to(topic, viewer)` ③ `topic_id`·`recipient_id == viewer`·`Pending`·`expert_request_visible(viewer, &s1.access.facts, requester, viewer)`로 거름 ④ s2 = `topic_access_snapshot(topic)`를 다시 읽어(viewer 비구성원이면 `NotFound`) `&s2.facts`로 같은 판정을 다시 거름 ⑤ 요청자 handle은 s1의 `handles`, 반환 position은 `min(s1.access.authorization_position, read.position)`.
- 후보 제안(사용자 결정: AI가 후보만 제안, 사람이 고름): 모델 호출·추가 차감·처리 승인 확인 없이 결정적으로 계산한다. `ExpertRequestDelivery::candidates(principal, session_id) -> Result<Vec<ExpertCandidate>, AiSessionCommandError>` — 4.4 `owned_view`와 같은 소유자·구성원 확인(아니면 `NotFound`) → `workbench_snapshot(view.state.topic_id)` → `facts.related` 중 `expert_recipient_eligible(facts, owner, id)`인 사람만, 관련 이유는 `services::workbench::Fold::from_snapshot(&snapshot).related[id]`의 본문(`ContentStorePort::get`), handle은 `services::workbench::handle`. 정렬 `(handle, member_id)`. 같은 snapshot으로 소유자 접근을 다시 확인한다. 화면은 이것을 "AI가 고른 사람"이라고 말하지 않고, 기본 선택 없이 사람이 한 명을 고른다.
- 요청자 표시: 4.4 `ExpertRequestSummary`에 `recipient_can_see: bool`(= `status == Pending ∧ expert_request_visible(recipient, facts, owner, recipient)`, `owned_view`의 같은 facts)와 `dispatched_at_micros: Option<i64>`를 더한다. 수신자 handle은 `ExpertRequestDelivery::member_handles(topic_id) -> BTreeMap<Uuid, String>`(한 workbench snapshot의 현재 구성원 handle만)로 web이 채운다(현재 구성원이 아니면 `None`). 대기 요청의 수신자가 권한을 잃어도 차감은 반환하지 않는다(새 이벤트 없음).
- 알림(AD-15, 내용 없음): domain `NotificationDecision::ExpertRequest`, wire `ChangeKind::ExpertRequest`(serde `"expert_request"`, `Unknown` 앞), SSE 매핑 `NotificationDecision::ExpertRequest => ChangeKind::ExpertRequest`. `notification_decision`의 마지막 인자를 `session: Option<SessionNotificationFacts>`(`pub struct SessionNotificationFacts { pub owner: Uuid, pub expert_recipient: Option<Uuid> }`)로 바꾸고 `AiSession(event)` 분기는: 소유자 세션 접근 허용 → `AiSession`(기존과 같음); 아니고 event가 `AiSessionEvent::ExpertRequestDispatched`이며 `expert_recipient == Some(principal)`이고 `expert_request_visible(principal, topic, owner, principal)` → `ExpertRequest`; 그 밖 `None`. `ExpertRequestRecorded`·차감·소진 이벤트는 수신자에게 `None`이다. `AccessService::notifications`는 `ExpertRequestDispatched`에 대해서만 `reads.expert_request_recipient(session, request)`를 `(session, request)`별로 한 번 읽는다(본문 읽기 없음, 테스트 `NotificationReads::session_content`는 계속 `Denied`). 알림 JSON은 `schema_version`, `kind`, `topic_id`, `cursor`뿐이다. 재전송·실시간 모두 `sse/mod.rs`의 전달 직전 `access.notifications` 재판정을 그대로 거친다.
- 회수: 수신자 제거(`TopicMemberRemoved`)는 기존대로 그 수신자에게 `AccessRecheck`이고 이후 목록·알림·재전송 어디에도 요청이 없다. 재가입만으로는 보이지 않고(관련 아님) 다시 관련으로 기록되면 현재 사실로 다시 보인다(결정 3). 요청자 제거는 수신자에게 기존 `Topic` 알림으로 목록을 다시 읽게 하고 요청은 사라진다. 요청자 화면은 같은 경우 "the recipient can no longer see this request"를 보인다.
- UI 위치·DOM 규칙(S-03, 기존 locator 보존): 새 목록은 `section`+`ul/li`이며 `article`을 쓰지 않는다(기존 spec이 `getByRole("article")`로 turn을 센다). 새 `role="status"`·`role="alert"`는 사용자의 새 동작 결과·실패에서만 나타난다. 작성 폼·미리보기는 버튼을 누르기 전에는 DOM에 없다(후속 질문 문구 `getByText` exact 검사가 두 번 맞지 않게). 요청·후보가 없으면 새 section은 렌더링하지 않는다. 기존 문구·label·버튼 이름은 바꾸지 않는다.
- 정확한 화면 문구(e2e가 그대로 쓴다):
  - turn 버튼(소유자 turn마다, `SharingAnswer` 뒤): `Ask an expert about Q&A {n}`(id `expert-request-opener-{index}`); 세션 pending 중 비활성.
  - 작성: `section` `aria-labelledby="expert-request-heading"` `data-component="expert-request-composer"`, h3 `Ask an expert`, 안내 `Choose one related member of this topic. Suggestions are the topic's related members with the reason each was added; you decide who receives the request.`, `form` `aria-label="Expert request"`, `fieldset` legend `Recipient` 안에 후보마다 radio(접근 이름 = handle, `aria-describedby`로 이유 문단 `Related because: {reason}`), 후보 없음 `No related member other than you can receive a request in this topic.`, textarea label `Question for the expert`(turn의 `follow_up.question`으로 미리 채움, 없으면 빈칸), textarea label `Reason for asking`(`follow_up.reason`), 미리 채웠으면 힌트 `Prefilled from the AI's follow-up suggestion. Edit it before you preview.`, 버튼 `Preview request`(submit)·`Cancel`. 검증 실패 alert `Choose a recipient and write both the question and the reason.`(서버 호출 없음).
  - 미리보기: `section` `aria-labelledby="expert-request-preview-heading"` `data-component="expert-request-preview"`, h4 `Request preview`, 줄 순서대로 `Topic: {topic title}`, `To: {handle}`, `Related because: {reason}`, `Question: {question}`, `Reason: {reason}`, `Visible to: you and {handle} only`, `Not shared: your private AI session, its other questions and answers, and its evidence.`, 한도 줄(세션 wire 기준: 막힘 없음 `Sending uses 1 of the {remaining} questions left in this private session.`; `remaining == 0` `Not sent now: your question limit is used up. It will be saved as unresolved until you send it later.`; `exhausted ∧ ¬resumed` `Not sent now: this session is paused. It will be saved as unresolved until you send it later.`), 버튼 `Send request`·`Edit request`(입력 유지하고 폼으로). 보내기 실패 alert: 서버 메시지가 `Choose a related topic member other than yourself`면 `This member can no longer receive requests. Choose another recipient.`, 그 밖 `The request could not be sent. Your text is kept; review it and try again.`
  - 소유자 목록: `section` `aria-labelledby="sent-expert-requests-heading"` `data-component="sent-expert-requests"`(비공개 패널 안, turn 목록과 작성 폼 뒤, 한도 소진 status 앞), h3 `Expert requests you sent`, `ul/li`(ledger 순)마다 `To: {handle}` 또는 `To: a former topic member`, `Question: …`(id `sent-expert-question-{request_id}`), `Reason: …`, `Visible to: you and {handle} only`(handle 없으면 `Visible to: you and the recipient only`), `Asked at topic version {v}`, 상태 줄: `Pending — {handle} can see this request. No response yet.` / `Pending — the recipient can no longer see this request. The question it used is not returned.` / `Unresolved — not sent because the question limit is used up. After an admin raises the limit and you resume the session, send it.` / `Unresolved — not sent because the session is paused. Resume the session, then send it.` / `Unresolved — the recipient is no longer a related member, so it cannot be sent.` / `Unresolved — ready to send.` + 버튼 `Send now`(`aria-describedby`=질문 줄 id). 결과 status(section 안): `Request sent to {handle}.` / `Request saved as unresolved; it was not sent.`; 실패 alert `The request could not be sent. Try again.`
  - 수신자 목록: topic 화면에서 `TopicAgreement` 뒤·`Private AI facilitation` 앞, `section` `aria-labelledby="incoming-expert-requests-heading"` `data-component="incoming-expert-requests"`, h2 `Expert requests for you`, 안내 `Only you and the requester can see each request. Their private AI session is not shared with you.`, `ul/li`마다 `From: {handle}`, `Question: …`, `Reason: …`, `Visible to: you and {handle} only`, `Asked at topic version {v} · sent {utc} UTC`(`crate::workbench::utc`), `Pending — no response recorded yet.` 읽기 실패 시에만 alert `Expert requests could not be loaded.` + 버튼 `Retry expert requests`.
- 명령 재시도: 미리보기 보내기는 `(turn_id, recipient_id, question, reason)`가 같으면 같은 command id를 다시 쓴다(`ask_retry` 패턴). `Send now`는 요청별 command id를 성공 전까지 유지한다. 성공하면 세션 resource를 다시 읽어 잔여 한도가 갱신된다.
- live 갱신: 수신자 목록은 `read_incoming_expert_requests_reflected(topic_id, minimum)`를 `live_updates::read_reflected`로 읽고 `use_minimum(Some(topic), &[ChangeKind::ExpertRequest, ChangeKind::Topic])`를 쓴다. 소유자 목록은 4.4 `list_expert_requests`를 세션 signal(이미 `AiSession`·`Topic` 반영 읽기)에 따라 다시 읽는다. 후보는 작성 폼을 열 때 `list_expert_candidates(session_id)`로 한 번 읽는다.
- 4.5가 건드리지 않는 것: `ContextAssembler` prompt, `ReuseCandidates`(4.3), S-04 공유 항목, `AiImpact`는 요청을 입력으로 쓰지 않는다(기존 테스트 유지). 4.4 오류 매핑·문구·서버 함수 이름은 그대로다.
- 세 backend(memory·PG·Turso)는 새 두 메서드에서 같은 결과를 내며 공용 conformance 시나리오로 고정한다. README의 전문가 요청 절과 e2e 목록을 갱신한다.

**Never:**

- 새 ledger 이벤트·`DomainEvent` 변형·필드, migration·projection 열, 기존 이벤트 바이트·golden hex·`decide_*`·`PRIVATE_QUESTION_ASSEMBLY_VERSION` 변경을 만들지 않는다.
- 후보를 위한 모델 호출, AI 순위·점수·자동 선택, 미리 선택된 수신자, 미리보기 없는 발송, 재개·한도 상향 때 자동 발송, 대기 요청 수신자 상실 시 한도 반환을 만들지 않는다.
- 수신자에게 원 세션·다른 turn·답변·근거 제목·요약·insight·세션 id·`source_turn_id`·command id·요청자 잔여 한도·숨은 자료 존재를 어떤 DTO·DOM·접근성 이름·알림·오류 문구로도 주지 않는다.
- 수신자의 응답·거절·미해결 처리(4.6), attention list·topic 밖 받은 요청함·알림 설정(4.7), 요청 취소·수정·대상 변경, 요청을 S-04로 공유하기를 만들지 않는다.
- 요청자·수신자 외 구성원에게 요청 알림(`expert_request` 또는 `ai_session`)을 보내거나, 미해결 요청을 수신자에게 알리지 않는다. 알림에 내용·요청 id·세션 id를 넣지 않는다.
- 비수신자·비구성원 응답을 수신자 응답과 구별 가능하게 만들거나(개수·오류 문구·지연 분기), 새 화면에 `article`이나 항상 보이는 status/alert를 두지 않는다.

## I/O & Edge-Case Matrix

| Scenario | Input / State | Expected Output / Behavior | Error Handling |
|----------|--------------|---------------------------|----------------|
| 후보 제안 | 소유자, 관련 구성원 R1·R2(이유 있음), 비관련 구성원 M, 소유자 본인도 관련 | R1·R2만 handle·관련 이유와 함께 handle 순, 본인·M 제외, 기본 선택 없음, 모델 호출·이벤트 없음 | 없음 |
| 후보 없음 | 관련 구성원이 본인뿐이거나 없음 | 빈 목록, 안내 문구, 미리보기 불가 | 없음 |
| 후보 접근 | 비소유자·수신자·비구성원·제거된 소유자 | 후보 없음, 존재 비노출 | NotFound |
| 미리보기 | 수신자 선택, 질문·이유 확인 | Topic/To/Related because/Question/Reason/Visible to/Not shared/한도 줄, 쓰기 없음 | 미선택·빈칸은 화면 alert, 서버 호출 없음 |
| 보내기(한도 있음) | 미리보기 뒤 Send request | 4.4 생성 → `Pending`, 잔여 −1, 수신자에게만 `expert_request` 알림 | 4.4 오류 그대로 |
| 보내기(막힘) | 소진 또는 중지 | `Unresolved` 기록, 차감 없음, 수신자 목록·알림 없음, 소유자 목록에 이유와 다음 행동 | 없음 |
| 명시 발송 | `Unresolved`, 막힘 없음, Send now | `Pending`, 수신자에게 보이고 알림 | 4.4 오류 그대로 |
| 수신자 읽기 | 수신자 = 현재 구성원 ∧ 관련, 요청자 현재 구성원, `Pending` | from·question·reason·scope·맥락 버전·발송 시각만 | 없음 |
| 다른 구성원 | 같은 topic 비관련 구성원 | 빈 목록(받은 요청 없는 수신자와 같은 응답), 알림 없음 | 없음 |
| 비구성원 | topic 비구성원·없는 topic | 같은 "not found" | NotFound |
| 미해결 요청 | `Unresolved` | 수신자 목록·알림·재전송 어디에도 없음 | 없음 |
| 수신자 제거 | 발송 뒤 `TopicMemberRemoved` | 수신자 `access_recheck`·Topic unavailable; 요청자 `Pending — the recipient can no longer see…`, `To: a former topic member`, 잔여 불변 | 없음 |
| 재가입만 | 다시 admit, relate 없음 | 수신자 목록 빈 응답, 요청자 `To: {handle}`·볼 수 없음 | 없음 |
| 다시 관련 | relate 재기록 | 수신자에게 다시 보임(`Topic` 알림으로 갱신) | 없음 |
| 요청자 제거 | 요청자 `TopicMemberRemoved` | 수신자 목록에서 사라짐, 재전송 `None` | 없음 |
| 읽기 중 회수 | port 읽기 뒤·두 번째 snapshot 전 제거·관련 상실 | 결과에서 제외(비구성원이면 NotFound) | NotFound |
| SSE 재전송 | `Last-Event-ID`로 발송 전 위치부터 재연결 | 전달 시점 현재 사실로 다시 판정: 자격 있으면 `expert_request`, 없으면 없음 | 없음 |
| 알림 내용 | 모든 `expert_request` 알림 | 키가 `cursor`·`kind`·`schema_version`·`topic_id`뿐 | 없음 |
| 다른 topic | 같은 수신자, topic B | B 목록·알림에 A 요청 없음 | 없음 |
| 옛 데이터 | 기존 ledger·golden | 그대로 decode, 바이트 불변 | 없음 |
| 기존 화면 | 요청·후보 없음 | 새 section 없음, 기존 DOM·locator 불변 | 없음 |

</intent-contract>

## Code Map

- `crates/domain/src/access.rs` -- `AccessTarget::ExpertRequest{topic, requester, recipient}`와 `decide_access` 분기, `expert_request_visible`, `NotificationDecision::ExpertRequest`, `SessionNotificationFacts{owner, expert_recipient}`, `notification_decision(..., session: Option<SessionNotificationFacts>)`의 `AiSession(event)` 분기, 단위 테스트 표(`decide_access`·알림)
- `crates/domain/tests/{sharing_policy.rs,context_change.rs,invariant_impact.rs,objection.rs}` -- 마지막 인자 시그니처 변경(`None`은 그대로, `Some(id(2))`는 `Some(SessionNotificationFacts { owner: id(2), expert_recipient: None })`)
- `crates/application/src/ports/ai_session.rs` -- `ExpertRequestRecord.{recorded_at_micros, dispatched_at_micros}`, `fold_expert_request`의 `recorded_at_micros` 인자, `AddressedExpertRequest`, `AddressedExpertRequests`, `AiSessionReadPort::{expert_request_recipient, expert_requests_addressed_to}`
- `crates/application/src/services/access.rs` -- `AccessService::expert_request_visible` 정적 래퍼, `notifications()`의 `ExpertRequestDispatched` 수신자 조회·`SessionNotificationFacts` 전달
- `crates/application/src/services/expert_request.rs` -- `ExpertRequestSummary.{recipient_can_see, dispatched_at_micros}`와 `summarize` 계산, 후보 읽기가 같은 소유자 확인을 쓰도록 `owned_view`를 `pub(super)`로(4.4 공개 함수 시그니처·오류 매핑 불변)
- `crates/application/src/services/expert_request_delivery.rs`(새), `services/mod.rs`, `lib.rs` re-export -- `ExpertRequestDelivery<'a>{sessions: &dyn AiSessionReadPort, workbench: &dyn WorkbenchReadPort, content: &dyn ContentStorePort}`의 `candidates`, `member_handles`, `incoming_reflected`; 결과 타입 `ExpertCandidate{member_id, handle, reason}`, `IncomingExpertRequest{request_id, requester_handle, question, reason, context_topic_version, dispatched_at_micros}`
- `crates/application/src/testkit/commit_memory.rs` -- fold 인자, 새 메서드 2개(이벤트 순회)
- `crates/application/src/testkit/notification_reads.rs` -- `expert_recipients: Mutex<BTreeMap<(Uuid, Uuid), Uuid>>`, `expert_request_recipient`는 map, `expert_requests_addressed_to`는 `Err(PortError::Denied)`(알림은 본문을 읽지 않음)
- `crates/application/src/testkit/conformance/persistence.rs` -- 새 시나리오 `expert_request_delivery_reads`를 `run`의 `expert_request_budget` 뒤에 등록
- `crates/adapters/src/pg/topic_store.rs`, `crates/adapters/src/turso/topic_store.rs` -- `session_content` fold 인자(`recorded.header.recorded_at`), 새 메서드 2개(같은 read 트랜잭션: PG `begin_topic_projection_read`·`decode_recorded_row`·`snapshot_content`, Turso `catch_up_topic_projections`·`ledger_head`·`ledger::decode`·`snapshot_content`·`finish_read`), 세션 목록은 `ai_session_projection WHERE topic_id`, 이벤트는 `event_type = 'AiSession'` 세션 stream별 `stream_version` 순
- AiSessionReadPort 테스트 fake(컴파일 영향, 빈 결과 구현) -- `crates/application/tests/{ai_session.rs(ReadFixture·RemovalAwareReader·WithdrawingApprovalReader·SnapshotWithdrawingApprovalReader·ClaimMutationReader), reuse_candidates.rs(SessionFixture), sharing.rs(Sessions), workbench.rs(AiReader)}`, `crates/server/tests/{sharing_access.rs(Reader), topic_detail_access.rs(PausedDetailReader)}`
- `crates/wire/src/lib.rs` -- `ChangeKind::ExpertRequest`, `ExpertCandidateWire{member_id, handle, reason}`, `IncomingExpertRequestWire{request_id, requester, question, reason, context_topic_version, sent_at_micros}`, `ExpertRequestWire`에 `#[serde(default, skip_serializing_if = "Option::is_none")] recipient_handle: Option<String>`, `#[serde(default)] recipient_can_see: bool`, `#[serde(default, skip_serializing_if = "Option::is_none")] sent_at_micros: Option<i64>`
- `crates/server/src/sse/mod.rs` -- 결정 → `ChangeKind::ExpertRequest` 매핑; `crates/server/src/sse/tests.rs` -- 재전송 테스트
- `crates/web/src/expert_request.rs`(새), `crates/web/src/lib.rs` -- 서버 함수 `list_expert_candidates(session_id: String) -> Vec<ExpertCandidateWire>`, `read_incoming_expert_requests_reflected(topic_id: String, minimum: Option<String>) -> ReflectedReadWire<Vec<IncomingExpertRequestWire>>`; 컴포넌트 `ExpertRequestComposer`, `SentExpertRequests`, `IncomingExpertRequests`
- `crates/web/src/routes.rs` -- `expert_request_wire(summary, view, &handles)`와 4.4 서버 함수 3개의 handle 채우기, Topic 화면: turn 버튼, `expert_draft` signal(topic 전환·접근 거부 reset 블록에 추가), 작성 폼·소유자 목록·수신자 목록 배치
- `crates/web/src/live_updates.rs` -- 분류 테스트 목록에 `ChangeKind::ExpertRequest`
- `crates/application/tests/expert_request_delivery.rs`(새), `crates/application/tests/notifications.rs`(4.4 테스트 교체), `crates/server/tests/expert_request_access.rs` -- 서비스·알림·서버 함수 테스트
- `e2e/expert-request.spec.ts`(새), `e2e/playwright.config.ts` testMatch, `README.md`(전문가 요청 절, spec 수 25/기준 24, spec 설명)

## Tasks & Acceptance

**Execution:**

- [ ] domain -- `AccessTarget::ExpertRequest`·`expert_request_visible`·`NotificationDecision::ExpertRequest`·`SessionNotificationFacts`와 `notification_decision` 분기, 기존 호출부 시그니처 갱신, 결정 표 테스트(수신자 허용, 관련 아님·비구성원·요청자 제거·본인·제3자 거부; 알림: Recorded→수신자 None, Dispatched→소유자 AiSession·수신자 ExpertRequest·제거/관련 아님/요청자 제거/`expert_recipient` 다름·없음 None, 차감 이벤트 None)
- [ ] application·persistence -- 기록 필드·fold 인자, port 메서드 2개(memory·PG·Turso·NotificationReads·테스트 fake), `AccessService` 래퍼와 `notifications()` 수신자 조회, `ExpertRequestSummary` 필드, `ExpertRequestDelivery`(후보·handle·수신자 읽기 두 snapshot), conformance `expert_request_delivery_reads`(PG 계정 FK 때문에 소유자·전문가 두 주체로: 소유자 세션→전문가 대기 1·미해결 1, 전문가 세션→소유자(관련으로 기록) 대기 1, topic b 요청 1; `expert_requests_addressed_to`가 수신자·topic·Pending만·본문 정확·정렬, `expert_request_recipient`가 Recorded 수신자·없는 요청 `None`; 세 backend 같은 transcript)
- [ ] tests -- application `expert_request_delivery.rs`: 후보(관련만·본인 제외·순서·이유·소유자 한정·제거된 구성원 제외), 수신자 읽기(Pending만, Unresolved 없음, 비수신 구성원 빈 목록=수신자 빈 목록 응답 동일, 비구성원 NotFound, 수신자 제거·재가입·재관련, 요청자 제거, 다른 topic, `expert_requests_addressed_to` 반환 뒤 제거를 commit하는 wrapping reader로 두 번째 snapshot 제외, position = min), `recipient_can_see`; `notifications.rs`의 `expert_request_events_notify_only_the_session_owner`를 `expert_request_dispatch_notifies_owner_and_current_recipient_only`로 교체(소유자 `[AiSession, AiSession]`, 수신자 `[None, ExpertRequest]`, 다른 구성원 `[None, None]`, 관련 해제(제거) 뒤 수신자 `[None, None]`, `session_content` 미호출)
- [ ] server -- SSE 매핑, `sse/tests.rs`에 `expert_request_dispatch_replays_only_to_the_current_recipient`(principal 1 = 관련 수신자, resume(0)→`access_recheck` 뒤 `expert_request` 1건, Recorded·차감 이벤트 없음, topic_id 있음)와 `revoked_recipient_replay_gets_no_expert_request`(facts에서 principal 1 제거·관련 해제 뒤 같은 replay에 `expert_request` 없음, 다른 topic material sentinel로 순서 fence); `expert_request_access.rs`에 후보·수신자 읽기 서버 함수 접근(미인증, 비소유자 후보 NotFound, 수신자·bystander·소유자 수신 목록, bystander 응답이 받은 것 없는 수신자 응답과 같음, 수신 JSON 키 집합 고정·세션 id/turn id 문자열 미포함)
- [ ] wire·web -- DTO·`ChangeKind`, `expert_request_wire` handle, 새 모듈 서버 함수·컴포넌트, Topic 배치·focus 복귀(`crate::workbench::restore_focus("expert-request-opener-{index}")`), 문구 계약 그대로, `live_updates` 테스트 목록
- [ ] e2e·README -- 새 spec 3개 시나리오(아래 Verification), config 등록, README 갱신

**Acceptance Criteria:**

- Given 관련 구성원 한 명과 비관련 구성원이 있는 topic의 소유자 AI turn, when 소유자가 "Ask an expert about Q&A 1"에서 후보 중 관련 구성원을 고르고 미리보기에서 사안·이유·대상·공개 범위·한도 차감을 확인한 뒤 보내면, then 그 수신자만 새로고침 없이 요청(요청자·질문·이유·범위)을 보고, 원 세션의 다른 질문·답변·근거·세션/turn 식별자는 수신자의 화면·응답·알림 어디에도 없다.
- Given 같은 topic의 비관련 구성원, when 요청이 발송되고 그 뒤 공개 자료가 등록되면(fence), then 그는 `expert_request`·`ai_session` 알림, 요청 목록, 요청 문구 어느 것도 받지 않고 그의 응답은 받은 요청이 없는 수신자와 같다.
- Given 발송된 요청, when 수신자가 제거되거나 관련 자격을 잃거나 요청자가 제거되면, then 수신자의 목록·실시간 알림·`Last-Event-ID` 재전송에서 요청이 사라지고 요청자는 수신자가 더 이상 볼 수 없음을 보며 차감은 반환되지 않는다.
- Given 한도 소진 또는 중지된 세션, when 미리보기 뒤 보내면, then 미해결로 기록되고 수신자에게 보이거나 알려지지 않으며, 관리자 상향과 재개 뒤 "Send now"에서만 수신자에게 전달된다.
- Given 기존 golden과 ledger 바이트, when 테스트를 돌리면, then 그대로이고 새 golden이 없다.
- Given PG·Turso compose, when 등록된 e2e 전체(새 spec 포함 25개)를 돌리면, then 모두 통과한다.

## Implementation Notes

- **계층별 구현:** domain `AccessTarget::ExpertRequest`·`expert_request_visible`·`NotificationDecision::ExpertRequest`·`SessionNotificationFacts`(`access.rs`); application `AccessService::expert_request_visible`·`notifications()`의 `(session, request)`별 수신자 조회, `ExpertRequestRecord.{recorded_at_micros, dispatched_at_micros}`·`fold_expert_request` 인자, port `expert_request_recipient`·`expert_requests_addressed_to`(memory·PG·Turso·`NotificationReads`·테스트 fake), `ExpertRequestSummary.{recipient_can_see, dispatched_at_micros}`, 새 `services/expert_request_delivery.rs`(`candidates`·`member_handles`·`incoming_reflected`); wire `ChangeKind::ExpertRequest`·`ExpertCandidateWire`·`IncomingExpertRequestWire`·`ExpertRequestWire` 필드 3개; server SSE 매핑; web `expert_request.rs`(서버 함수 2개, `ExpertRequestComposer`·`SentExpertRequests`·`IncomingExpertRequests`)와 `routes.rs` Topic 배치; e2e·README.
- **계획 밖 결정:** (1) `candidates`·`incoming_reflected`는 4.4 서비스와 맞춰 `&Principal`을 받는다(`principal_id`로 파싱, 서버 함수는 기존 `owned_ai_session`/`workbench::principal` 선확인 유지). (2) `crate::workbench::utc`가 이미 ` UTC`를 붙이므로 수신자 줄은 `sent {utc}`로 한 번만 UTC가 나온다. (3) 후보 읽기 실패 때만 composer에 alert `Related members could not be loaded.`를 둔다(계획 문구에 없는 실패 경로). (4) 보내기 실패가 `Choose a related topic member other than yourself`이면 선택을 비우고 폼으로 돌아가 후보를 다시 읽는다. (5) 소유자 목록 재읽기는 세션 signal 값이 같아도 갱신되도록 Topic의 `loaded_cursor`를 prop(`refresh`)으로 넘긴다. (6) 보낸 직후 결과 status는 Topic의 `expert_notice` signal로 두어 목록 section 안에 표시한다(목록이 비어 있으면 section 자체가 없다). (7) PG는 `SESSION_EVENTS_QUERY` 상수로 세션 stream 이벤트를 읽는다(동적 SQL 금지).
- **읽기 경계:** 수신자 목록은 세션 `session_content`를 호출하지 않는다. 알림 판정은 `expert_request_recipient`(Recorded 이벤트 메타데이터만)만 읽고 `NotificationReads::session_content`는 계속 `Denied`다. `incoming_reflected`는 첫 snapshot·port 읽기·두 번째 `topic_access_snapshot`으로 두 번 판정하고 position은 두 읽기 중 작은 값이다.
- **검증(실행):** `cargo test -p ideapot-domain -p ideapot-wire -p ideapot-application`(신규 `expert_request_delivery` 11개, `notifications`의 교체 테스트, domain 표 테스트 2개 포함), `-p ideapot-server --lib sse`(신규 2개)와 `--features server --test expert_request_access`, 메모리·Turso·PG 공용 conformance(`expert_request_delivery_reads`), web 서버 clippy·wasm check. e2e `expert-request.spec.ts`는 작성만 했고 실행하지 않았다(오케스트레이터 gate).

## Plan Change Log

## Review Triage Log

### 2026-10-31 - Review pass (haiku-5.5 reviewer)
- verdicts: 1 finding - high 0, medium 0, low 1, false 0, maybe-false 0
  - `[low]` `[defer]` `AccessService::notifications()`가 `ExpertRequestDispatched`마다 수신자 조회로 session stream 전체를 읽어 비수신자 viewer에게도 비용이 든다(결과는 정확). 세션당 한 번 읽거나 현재 구성원일 때만 조회하도록 줄이는 것은 후속(deferred-work).

## Design Notes

- **새 이벤트 없이 읽을 때 계산하는 이유:** 4.4의 `ExpertRequestDispatched`가 이미 "수신자에게 보냄"의 사실이다. 수신자의 현재 볼 권한은 구성원·관련 사실로 바뀌므로 저장하면 곧 거짓이 되고, 읽기·알림 시점마다 `AccessTarget::ExpertRequest`로 계산해야 AD-8의 "반환·전달 직전 판정"과 회수 재확인이 성립한다. 전달 이벤트를 따로 두면 바이트·golden·exhaustive 목록이 늘고 회수 시 또 다른 상태 전이가 필요하다.
- **좁은 port를 새로 두는 이유:** 요청은 소유자 전용 세션 stream에 있다(4.4 결정). 수신자 읽기가 `session_content`로 다른 사람의 세션 전체(turn·답변 본문)를 메모리에 올린 뒤 거르면 "권한 판정 전 내용 읽기"가 되고, `session_facts` 주석의 계약("application policy must authorize before reading content")을 어긴다. `expert_requests_addressed_to`는 자기에게 온 발송 요청의 본문만 읽고, 알림용 `expert_request_recipient`는 본문을 읽지 않는다(알림 경로는 본문 금지 — `NotificationReads::session_content`가 `Denied`). 비용: topic의 세션 stream 이벤트를 decode한다. 수신자 목록은 topic 화면을 여는 모든 구성원이 부르고 알림은 연결마다 발송 이벤트당 두 번(page 판정·전달 직전 재판정) 수신자 조회를 한다. 파일럿 규모에서 허용하며 색인(요청 projection)은 후속.
- **후보를 결정적으로 만드는 이유:** 사용자 결정은 "AI는 후보만 제안, 사람이 고름"이다. 관련 구성원과 그 관련 이유는 이미 topic 사실이며(S-02 "Related members"에 구성원 모두에게 보임) 모델 호출은 처리 승인(AD-11)·질문 한도(AD-10)·assembly version·비공개 세션 내용의 provider 전송을 끌어들인다. 화면은 후보를 "관련 구성원과 그 이유"로 정직하게 표시하고 AI 순위처럼 꾸미지 않는다(결정 1).
- **수신자 정책을 공유 선례에 맞추는 이유:** S-04 공유는 공유자가 구성원이 아니면 받은 사람에게 보이지 않는다(`shared_visible`). 요청도 요청자의 개인 기여이므로 같은 규칙을 쓰고, 수신자는 "현재 구성원 ∧ 현재 관련"이어야 한다(관련 사실은 제거로만 지워지고 재가입은 관련을 되살리지 않는다).
- **새 알림 종류를 두는 이유:** 기존 `ai_session`은 "내 비공개 세션이 바뀜"이다. 수신자에게 그 종류를 보내면 수신자 화면이 자기 세션을 다시 읽고 의미가 섞인다. `expert_request`는 수신자 목록만 다시 읽게 하며, 모르는 종류는 기존 클라이언트에서 `Unknown`으로 닫힌다(fail closed). 내용·요청 id는 넣지 않는다(AD-15).
- **미리보기의 범위:** 미리보기는 4.4가 실제로 저장·전달하는 것(질문·이유 본문, 수신자 한 명, 범위 `Recipient`)을 그대로 보여 준다. 맥락 버전은 commit 시점 topic 버전이 기록되므로(4.4) 미리보기가 아닌 보낸 뒤 목록에 `Asked at topic version {v}`로 보인다(미리보기와 commit 사이 topic이 바뀌어도 요청 문구·수신자는 같고, 수신자 자격 상실은 4.4가 거부한다).
- **수신자 표면을 topic 화면 한 section으로 두는 이유:** attention list와 topic 밖 받은 요청함은 4.7이다. 수신자는 요청이 온 topic을 열어 보며, 실시간 `expert_request` 알림이 같은 화면을 갱신한다. 다른 topic 화면을 보고 있으면 목록은 그 topic만 보이므로 4.7 전까지 수신 사실은 해당 topic을 열 때 확인된다(남는 위험, 결정 2).
- **4.4 deferred 항목:** commit 뒤 `present` 재읽기에서 소유자 권한이 회수되면 NotFound가 나는 문제는 4.5 흐름에 새 노출이 없어 그대로 deferred로 둔다. 새 `recipient_can_see`·`dispatched_at_micros`도 같은 현재 view에서 계산한다.
- **e2e 주의(이전 리뷰 교훈):** 문구·대소문자를 컴포넌트와 1:1로 대조한다(3.x 문구 불일치 결함). select가 아닌 radio·textarea를 exact 접근 이름으로 찾는다(`getByRole('radio', {name, exact: true})`, `getByLabel('Question for the expert', {exact: true})`). 세션 준비는 "Ask privately" 활성으로 판정하고, ask 요청 payload는 `payload.request.command_id`, 생성 요청 payload는 `payload.request.{command_id, recipient_id, source_turn_id, question, reason}`다. 모든 page에 `page.setDefaultTimeout(15_000)`. 비동기 목록은 응답을 기다린 뒤 단정하고, 시각처럼 읽을 때마다 달라질 수 있는 값은 정확히 비교하지 않는다. 비구성원 "없음" 단정은 반드시 이후 fence 이벤트를 받은 뒤 한다. PG 첫 실행의 `objection.spec.ts` 간헐 실패(deferred-work H1~H3)는 이 스토리와 무관하게 재실행으로 구분한다.
- **남는 위험:** 대기 요청은 취소·수정할 수 없다(결정 5). 수신자가 권한을 잃은 대기 요청의 질문은 반환되지 않는다. 다시 관련으로 기록되면 이전 요청이 다시 보인다(결정 3). 수신자는 응답할 수 없고 화면은 "no response recorded yet"만 말한다(4.6).

**사용자 결정 필요** (plan checkpoint, 권장 기본값으로 진행 가능):

1. 후보 제안 방식 — 기본값: 모델 호출 없이 그 topic의 현재 관련 구성원(본인 제외)을 관련 이유와 함께 handle 순으로 보이고 기본 선택 없이 사람이 한 명을 고른다. 대안: 모델이 질문과 관련 이유를 보고 후보 순위·추천 이유를 생성(처리 승인·질문 한도 차감·비공개 질문 문구의 provider 전송·assembly version 필요).
2. 수신자 표면 — 기본값: 요청이 온 topic 화면의 "Expert requests for you" section(실시간 갱신)만 두고 topic 밖 목록은 4.7 attention list에 맡긴다. 대안: 4.5에 전역 "받은 요청" 화면이나 홈 배지를 추가.
3. 권한 회수 뒤 — 기본값: 수신자가 현재 구성원 ∧ 관련 구성원이 아니게 되면 목록·알림·재전송에서 즉시 사라지고, 다시 관련으로 기록되면 현재 사실로 다시 보인다. 질문 한도는 반환하지 않고 요청자는 "수신자가 더 이상 볼 수 없음"을 본다. 대안: 회수된 요청을 영구히 닫기(새 이벤트), 또는 한도 반환(새 이벤트·AD-10 한도 의미 변경).
4. 요청자 제거 — 기본값: 요청자가 topic 구성원이 아니면 수신자에게도 요청이 보이지 않는다(S-04 공유와 같은 규칙). 대안: 이미 보낸 요청은 요청자 제거와 무관하게 수신자에게 계속 보임.
5. 취소·수정·대상 변경 — 기본값: 4.5에는 없다(미해결·대기 모두). 응답 수명주기가 생기는 4.6 계획에서 철회 규칙과 함께 정한다. 대안: 4.5에 요청 철회 이벤트(`ExpertRequestWithdrawn`)와 수신자 화면 제거를 추가.
6. 요청 버튼 노출 — 기본값: 소유자의 모든 AI turn에 "Ask an expert about Q&A n"을 두고 AI 후속 질문 제안이 있으면 질문·이유를 미리 채운다(없으면 빈칸). 대안: 후속 질문 제안이 있는 turn에만 버튼 노출.
7. 작성 중 기존 답 제시 — 기본값: 4.5 작성 폼에서는 4.3 기존 답 후보(질문자·전문가 모두 볼 수 있는 답)를 보이지 않는다(4.6이 응답 재사용과 함께 다룸). 대안: 작성 폼에 `ReuseCandidates::find(asker, &[asker, recipient], …)` 결과를 보여 같은 질문의 중복 요청을 줄임.

## Verification

**Commands:** (`set -o pipefail`, run-owned 로그, `RUST_LOG` 해제, 컨테이너에서 물려받은 `CARGO_TARGET_DIR`)
- `cargo fmt --check`; `cargo clippy --workspace --all-targets --features ideapot-adapters/pg -- -D warnings` -- expected: exit 0
- `cargo test --workspace` -- expected: exit 0(기존 golden 무변경, 새 golden 없음)
- `DATABASE_URL=… cargo xtask conformance`; PG ignored suite -- expected: exit 0(`expert_request_delivery_reads` 세 backend 같은 transcript)
- web wasm build·wasm32 clippy -- expected: exit 0
- RustFS가 있는 PG·Turso compose e2e -- expected: 전체 25 spec 통과. 새 `e2e/expert-request.spec.ts`(계정 `tracer_owner` 요청자·`tracer_observer` 관련 수신자·`tracer_consultant` 비관련 구성원, seed `members: [observer, consultant]`, `related: [{handle: "tracer_observer", reason: "Reviews pilot evidence {unique}"}]`, 같은 구성의 topic 하나 더, `seeded.people`에서 소유자 id):
  1. 미리보기·발송·수신자 전용: 소유자가 질문 → "Ask an expert about Q&A 1" → `list_expert_candidates` 응답이 관찰자 한 명(handle·관련 이유·id)뿐, 미선택 Preview는 alert와 쓰기 0 → 미리 채운 후속 질문·이유 확인 후 고유 문구로 수정 → 미리보기 줄 전부 → Edit request 뒤 값 유지 → Send request(payload 검증, 응답 `status: "pending"`, `recipient_handle`, `recipient_can_see: true`) → 잔여 −1, `Pending — tracer_observer can see this request. No response yet.` → 수신자 화면이 새로고침 없이 항목 1개(From·Question·Reason·Visible to·Pending 문구), 수신 응답 각 항목 키가 정확히 `context_topic_version, question, reason, request_id, requester, sent_at_micros`, 수신자 `page.content()`·aria snapshot에 소유자 비공개 질문·답변 marker·session_id·turn_id 없음 → 수신자 probe에 `expert_request`(topic_id 일치, 키 4개) → 비관련 구성원: CLI 공개 자료 등록 fence의 `material` 수신 뒤 probe에 `expert_request`·`ai_session` 없음, 수신 section 0개, 요청 문구 없음 → 수신자의 다른 topic에 수신 section 없음.
  2. 회수와 재전송: 발송 전 수신자 probe cursor 보관 → 발송 → CLI `topic-member remove`로 수신자 제거 → 수신자 Topic unavailable, 소유자 항목 `To: a former topic member`·`Pending — the recipient can no longer see this request. The question it used is not returned.`, 잔여 불변 → 보관 cursor로 재연결한 probe가 `access_recheck`만 받고(제거 이벤트의 recheck까지 fence) `expert_request` 없음 → `topic-member admit` 뒤 수신 응답 빈 배열·section 없음 → `topic-member relate --reason …` 뒤 수신자에게 다시 보임.
  3. 소진 뒤 미해결과 명시 발송(`IDEAPOT_QUESTION_LIMIT ≥ 2`, `test.setTimeout(240_000)`): `limit − 1`번 질문 → 요청 1 발송(잔여 0) → 요청 2 미리보기 한도 줄 `Not sent now: your question limit is used up…` → 보내면 응답 `unresolved`·`blocked_by: "question_limit"`, `Request saved as unresolved; it was not sent.` → 수신자 새로고침 뒤 항목 1개뿐 → CLI `admin session-limit --session … --limit {limit+1} --actor-id {owner}` 뒤 소유자 항목이 중지 문구·Send now 없음 → `Resume session` 뒤 `Unresolved — ready to send.`·Send now → 응답 `pending`, 수신자 실시간 항목 2개.
- 라이선스 deny와 NOTICE diff -- expected: exit 0(새 의존성 없음)
- `git diff --stat <baseline> -- crates/domain/tests/golden/` -- expected: 변경 없음

## Auto Run Result

- 결과: built. 2026-10-31.
- 게이트(전부 통과): fmt, clippy(+s3/extract), workspace_test 941 passed, local_blob, s3_blob, extraction, pg_ignored, conformance(memory/PG/Turso), xtask_verify, wasm_build, wasm_clippy, license, e2e_pg 58 passed, e2e_turso 58 passed.
- 리뷰: haiku-5.5 reviewer 1건(low, defer → deferred-work). 패치 없음.
- 새 이벤트·골든·마이그레이션·의존성 없음.
