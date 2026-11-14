---
title: 'attention-list: S-01·S-02·S-09의 알림·재검토 표시를 하나로'
type: 'feature'
ticket: '20'
created: '2026-11-14'
status: 'ready-for-dev'
baseline_revision: ''
route: 'full'
route_source: 'auto'
risk: 'high'
review: ''
review_source: ''
lenses_ran: []
review_loop_iteration: 0
followup_review_recommended: false
context:
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-experience-conformance/epic-experience-conformance.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-experience-conformance/tickets.toml'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-experience-conformance/story-impact-review-plan.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-experience-conformance/story-relation-list-plan.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-experience-conformance/story-expert-and-checks-plan.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-experience-conformance/story-topic-screen-plan.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/DESIGN.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/architecture-ideapot-shared-context/architecture-ideapot-shared-context.md'
warnings: ['oversized']
deferred: []
---

표기: **"확인(HEAD)"**는 커밋 `f96c5933776de19a9a8913d673ff7dc83b81c26b`(12.21·12.15·12.7·12.9·12.22 코드 포함)를 `git show HEAD:`로 읽은 이름·줄이다. 작업 트리의 12.11 진행 중 편집은 근거로 쓰지 않았다. **"12.11 plan-only"·"12.16 plan-only"**는 승인된 `story-relation-list-plan.md`·`story-impact-review-plan.md`가 정한, 아직 커밋되지 않은 이름이다(둘 다 이 엔트리보다 먼저 커밋된다 — 줄은 길잡이이고 **이름으로 찾는다**; 시작 전에 맨 끝 "의존 이름"을 실제 이름으로 다시 확인하고, 다르면 Plan Change Log에 적고 이 계획의 이름만 바꾼다). **"plan-only"**는 이 계획이 새로 만드는 이름이다. 빌드 순서: 12.11 → 12.16 → **20** → 17(17은 이 계획의 이름을 미확인으로 쓴다).

<intent-contract>

## Intent

**Problem:** 알림·재검토 표시가 세 곳에서 따로 산다. S-01 홈(`home.rs:193` `AttentionList`)과 S-02 개요(`overview.rs:31` 화면 소유 `use_attention`, `NextStep`·`AttentionSection skip_first`)는 이전 세대 클래스(`attention.rs:503` `mt-6 rounded border border-rule bg-surface-card p-4`, `text-doc-h3`·`text-danger`·`border-border-default`, 맨 `button`)와 저장·전송 용어 `Retry attention items`를 쓰고, 읽기·읽음 표시 요청이 화면 컴포넌트의 `use_resource`·`spawn`(`attention.rs:346`·`:464`)이라 개요를 떠나면 끊기며, 거절은 문자열 비교(`attention.rs:319–320`)다. S-09(12.16 plan-only `ImpactSummary`)는 같은 일을 서버 attention 항목과 따로 계산한 "What you need to do" 목록(`actions_of`)으로 다른 문장·다른 링크로 보인다(12.16 남김 (b)). 경험 바닥 e2e는 attention을 `exclude`한다(`experience-tracer.spec.ts:100·105`, `topic-screen.spec.ts:90`).

**Approach:** 명명 컴포넌트 **attention-list**를 `attention.rs`의 한 표현(`AttentionSection`·`AttentionItems`·`AttentionItem`, plan-only)으로 만들어 세 표면이 같은 항목 모양(이유·영향·필요한 행동·이동 경로, 읽음 상태, 읽음 표시)과 같은 목적지를 그리게 한다. 사안의 attention 읽기와 읽음 표시 상태는 사안 프레임이 갖고(개요나 영향 영역을 처음 열 때 시작), S-09의 할 일 목록은 그 읽기 중 영향 영역에 닿는 서버 항목으로 바꾼다(STOP S1 기본값 (a)). 서버가 만든 항목 문장·링크 이름은 그대로다.

## Boundaries & Constraints

**Always:**

- **서버 권위·서버 문장(E6, epic Not).** 항목의 `reason`·`impact`·`action`·`premise`·`conditions`·`topic_title`·링크 `label`(`Review the impact (S-09)`·`Open the participation objection (S-09)`·`Open the draft (S-10)` 등 표면 코드 포함 — 엔트리 19)과 앵커는 서버 값 그대로다. `web`이 감싸는 문구(`Reason: `·`Impact: `·`Needed action: `·`Since …`·`Read`/`Unread`·`Important`/`Normal`·범주·머리·소개·안내·빈 상태·실패·읽음 표시 결과)는 지금 `Msg`(영어·한국어) 그대로이고 영어 값은 바이트까지 같다. 바뀌는 문구는 `Retry attention items` 삭제(→ 기존 `Msg::ReadAgain` `Read again`)와 S-09 머리(12.16 `What you need to do` → `Msg::AttentionHeading` `Needs your attention`)뿐이다.
- **한 표현(EXPERIENCE attention-list :153, DESIGN :159–164·:289).** 항목 `li.attention-item[data-item-key]` 안의 `p` 줄 순서와 문장은 세 표면에서 같다: 범주 줄(`{Important|Normal} · {category}`) → (홈만) `Topic: {title}` → `Reason:`(`p#attention-reason-{key}`) → `Impact:` → `Needed action:` → (있으면) `Premise:` → (있으면) `Conditions:` → `Since {UTC}` → `Read`/`Unread`. 링크는 그 뒤 `div.attention-item__links`(`p` 아님 — 기존 `item.locator("p")` 단언 유지), 읽지 않은 항목에만 `Mark as read`(`ActionControl` Secondary, `aria-describedby` = 이유 줄). 같은 항목의 링크는 세 표면에서 **같은 목적지**(절대 주소)로 간다.
- **읽음·우선순위는 동의·이해 정렬이 아니다.** `Read`/`Unread`와 `Important`/`Normal`은 텍스트로만 구별한다: 같은 색(`ink-secondary`/`ink-primary`), 같은 굵기·배경, 기호·`success`/`warning`/`error` 색·`feedback-message` 없음. 읽음 표시는 S-07·S-08 내용을 바꾸지 않는다. 소개 문장(`AttentionIntro` — "nothing here records understanding, stance or agreement")은 세 표면 모두에 있다.
- **프레임 소유(12.21 USER-DECISION 16, 12.15·12.7·12.9·12.22·12.11·12.16과 같음).** 사안의 attention 읽기(`read_attention_reflected(Some(topic))`), 알림 문장의 "본 키" 집합, 읽음 표시 요청·결과·보존 요청은 `TopicScope` 아래 `FrameTopic`이 갖는다: 영역 이동에 남고, 요청은 프레임 범위(`use_callback` 안 `spawn` — `form.rs:1617` `FormStore.send` 모양)에서 보내 화면이 사라져도 응답이 상태를 정리한다. 화면 컴포넌트에 attention의 `use_resource`·`spawn`이 남지 않는다. 홈(S-01)은 프레임이 아니므로 홈 화면(`AttentionList`)이 같은 모양의 상태를 갖는다.
- **읽기 갱신(12.22 U1 교훈).** 프레임 attention 읽기는 지금 계기를 모두 잃지 않는다: `ATTENTION_KINDS`(`attention.rs:25`) live 최소값, header `Read again`, 확정된(또는 실패한 — 지금 `:474`) 읽음 표시마다 세대 증가, live 버스트 300ms 대기(`:352–355`, fetch 안에서). 홈도 같다.
- **거절(12.7 L6).** 프레임 attention 읽기의 코드 거절(맨 `not found` — `panel_read_refused`)은 프레임 잠금을 걸고 `use_frame_refusal`이 보존 목록·본 키·읽음 표시 상태를 비우며 세대를 올린다(늦은 응답은 아무것도 정리하지 않음). 사안 표면의 `hidden` 상태·`NOT_FOUND_MESSAGE` 비교는 사라진다. 홈의 `unauthenticated` 숨김 비교는 그대로(deferred-work 12.3 목록).
- **보호(AD-8).** 항목은 인가된 읽기에서만 온다. DOM에 새 UUID가 생기지 않는다: 새 id는 `item_key`(SHA-256 64자 16진, UUID 아님)·고정 문자열 기반; 12.22의 전문가 앵커 바꾸기(`topic_links::record_link_anchor`)는 모든 곳(홈·개요·S-09)에서 유지(deferred-work 12.22 (g), 시험 `an_attention_link_reaches_the_expert_record_drawn_for_the_same_request`); 다른 서버 앵커(`claim-{uuid}` 등)는 12.9 (h) 그대로. 권한을 잃은 구성원에게는 그 사안의 항목이 어느 표면에도 없다.
- **경험 바닥(차단).** 세 표면의 attention 부분(항목 링크·`Mark as read`·`Mark all as read`·`Read again`·`Notification settings` 링크): 44px, DESIGN 대비, 3px 포커스 링, 보임 — e2e `exclude` 없이. `attention.rs`의 이 엔트리 항목 정의되지 않은 토큰 클래스 0, 카탈로그 밖 문구 0. 기본 보기 예산은 보고만(`home`·`topic-overview`·`topic-impact`).
- **e2e 규약.** 표면 이동은 `support.ts` helper로만, 영어 고정, 시간 대기 없음(정해진 상한의 `expect`/`waitForResponse`만), 숨겨질 수 있는 대상은 상한 있는 대기. 기존 단언은 Design Notes "e2e 이전"대로만 바꾸고 같거나 더 강하게. 새 동작은 모두 e2e로 단언한다. 공식 뷰에서도 동작한다.
- **배치 순서.** A1 → A2 → A3 → A4, 각 배치 끝 명령이 통과한 뒤 다음. 시작 전 12.11·12.16이 커밋돼 있어야 한다.

**Never:** 도메인·application·adapters·wire·server 제품 코드·마이그레이션 변경(서버 attention 항목·문장·앵커·`AttentionLinkWire`·`item_key` 포함); `read_attention_reflected`·`mark_attention_read`·`read_notification_settings`·`set_notification_settings`의 시그니처·동작 변경; S-12 `NotificationSettings`·`NotificationSettingsSection`·`NotificationSettingsForm`·`DeliveryChoice`(엔트리 18)의 마크업·문구; `serde_json::Value`; 새 `#[allow]`; 12.16 S-09의 "바뀐 것" 요약·변경 행·폼(영향 할 일 목록만 바꿈); 다음 한 걸음 절(`section[data-component=next-step]`)의 자리·머리·안내 문장; 알림 설정·묶음·`announce` 규칙 변경; 새 카탈로그 영어 문장(‡ 없음 — 기존 키만); S-10·S-11 링크 목적지(엔트리 17·18); 이전 세대 토큰 삭제(엔트리 19); 작업 모드(엔트리 10); 시간 대기(sleep).

## I/O & Edge-Case Matrix

| 상황 | 입력 / 상태 | 결과 |
|---|---|---|
| 같은 변경, 세 표면 | 관찰자가 이해 확인 → 소유자가 공식화 뒤 공개 자료 개정(행 `impact-change-v{t}`, 재논의 1 열림) | 관찰자: 홈·개요(다음 한 걸음 또는 목록)·영향 영역 `#impact-actions`에 같은 `data-item-key`의 이해 무효 항목과 재논의 항목; `p` 줄이 같음(홈만 `Topic:` 줄 더함); 링크 `Open understanding and stance`·`Open decision and consensus`·`Review the impact (S-09)`의 절대 주소가 세 표면에서 같음(`/topics/{t}/understanding`, `/topics/{t}/decision`, `/topics/{t}/impact#impact-change-v{t}` — 영향 영역에서는 `href="#impact-change-v{t}"`로 같은 쪽 이동) |
| 영향 영역 거르기 | 같은 사안에 전문가 요청 항목(링크 `incoming-expert-question-…`만) | 홈·개요에는 있음, 영향 영역에는 없음(양성 대조) — 영향 영역은 링크 중 하나가 영향 영역에 닿는 항목만(`screen=impact`, 또는 `screen=topic`이고 `anchor_area`가 `Area::Impact` — `execution-{n}`) |
| 영향 영역 할 일 없음 | 관련 아닌 구성원, 이해 확인 없음 | `#impact-actions`에 `Nothing here needs your action.`(12.16 키), 같은 행·"바뀐 것"은 보임(양성 대조); 개요 목록은 `Nothing needs your attention right now.` |
| 권한 없음 | 그 구성원이 사안에서 빠짐 | 홈: 그 사안 항목 0개, 사안 제목·이유 `noLeaks`; `/topic/{t}`·`/topics/{t}/impact`: 프레임 거절 heading `Topic unavailable`, `attention-list` 0개 |
| 읽음 표시 | 영향 영역에서 `Mark as read` | POST `mark_attention_read {command_id, topic_id, item_keys:[key]}`; 확정 → 그 부분의 `role=status` `Marked as read.`에 포커스(편집 중인 입력이 있으면 옮기지 않음 — FocusScope), 다음 읽기에서 `Read`·버튼 0개; 개요·홈에서도 `Read`; S-07·S-08 텍스트 변화 없음 |
| 중립 표지 | `Read`·`Unread` 항목과 `Important`·`Normal` 항목 | 상태·범주 줄의 계산된 색·굵기·배경이 서로 같고 `Since` 줄과 같은 `ink-secondary`; 항목 안 `[aria-hidden]` 기호·`.feedback-message` 0개 |
| 모두 읽음 | 개요·홈 `Mark all as read` | 지금 의미(보이는 목록의 읽지 않은 키 전부); 영향 영역에는 없음 |
| 요청 실패(서버 미도달) | 읽음 표시 요청이 서버에 닿지 않음 | `Could not mark as read. Try again.`(`role=alert`), 버튼 그대로; 다시 누르면 `command_id`가 같은 요청 → 확정 |
| 응답 유실(서버 기록) | 응답만 잃음 | 실패 줄 → 실패 뒤 다시 읽기가 그 키들을 모두 `Read`로 보이면 보존 요청과 실패 줄이 정리되고(읽기가 확인) 버튼 0개 |
| 떠난 뒤 확정 | 개요에서 누름 → 응답 전에 근거와 주장으로 이동 → 응답 | 돌아오면 항목 `Read`, 개요 목록 결과 줄 `Marked as read.`(프레임 상태), 포커스 끌려가지 않음 |
| 결과 위치 | 다음 한 걸음 항목을 표시 | 결과는 `#next-step-mark-outcome`에만(목록에는 없음 — `getByRole("status")` 하나) |
| 실시간 | 관찰자가 영향 영역에 있는 채 새 항목이 생김(설정 Immediately) | 다시 불러오지 않고 항목이 나타나고 `#attention-announcement`에 `New for you: {category} — {reason}`; 개요 ↔ 영향 이동은 다시 알리지 않음(본 키는 프레임 것) |
| 첫 읽기 전·실패 | 개요·영향 영역 처음 / 첫 읽기 실패 | `role=status` `Loading attention items…` / `Attention items could not be loaded.`(`FeedbackMessage` error) + `ActionControl` `Read again`(프레임 다시 읽기) |
| 일시 실패 | 목록이 있는 뒤 읽기 실패 | header `Not current…`, 마지막 목록 유지(사안 표면에는 지역 경고 없음); 홈은 지역 `FeedbackMessage` + `Read again` |
| 공식 뷰 | 개요에서 공식 뷰 → 개요·영향 영역 | 다음 한 걸음·목록·영향 영역 할 일 그대로; 근거 링크를 누르면 탐색 뷰로 바뀌고 그 기록으로(지금 `scroll_into_view_when_drawn`) |
| 개요의 같은 쪽 링크 | 개요 항목 `Open the request`(받은 요청) | `href="#incoming-request-{pseudonym}"`(12.22); 영향 영역의 같은 링크는 `/topic/{t}#incoming-request-…` — 같은 목적지 |
| 거절 | 열린 읽음 표시 요청이 있는 구성원이 사안에서 빠짐 | 프레임 거절 화면, 목록·본 키·보존 요청 비움, 늦은 응답은 결과 줄을 만들지 않음 |
| 한국어 | `ip_locale=ko`(SSR) | 머리 `내게 필요한 행동`, 줄 머리·범주·상태·버튼·빈 상태 한국어(지금 키); 서버 문장·링크 이름은 영어 |
| 좁은 폭 | 390×844 | 한 열, 링크 줄바꿈, 같은 순서, 바닥 통과 |
| 정적 검사 | `cargo xtask experience-check` | `attention.rs` 새 항목 목록(`Both`) 포함 0 violations |

</intent-contract>

## Code Map

- `crates/web/src/attention.rs`(확인(HEAD) 1514줄) — 이 엔트리의 중심.
  - 그대로: 서버 함수 `read_attention_reflected` :101·`read_notification_settings` :124·`set_notification_settings` :134·`mark_attention_read` :153, `ATTENTION_KINDS` :25, 문장 함수 `category_label` :169·`importance_label` :177·`delivery_label` :184·`settings_line` :191·`summary_line` :199·`premise_line` :208·`conditions_line` :221·`delivers_immediately` :264·`announce` :283, S-12 `NotificationSettings`…`DeliveryChoice` :663–785(범위 밖).
  - 바꿈: `link_href(home: bool, …)` :229 → `link_href(place: LinkPlace, topic_id: Uuid, link: &AttentionLinkWire) -> String`(Design Notes "목적지"); `AttentionSection` :482(DESIGN 클래스·공용 컨트롤·부분별 머리·빈 상태), `AttentionItem` :619(`li.attention-item`, 링크 줄, `ActionControl`).
  - 삭제(클린 컷오버): `UNAUTHENTICATED_MESSAGE`·`NOT_FOUND_MESSAGE` :319–320 중 `NOT_FOUND_MESSAGE`, `AttentionState` :324, `use_attention` :340(→ 홈 전용 `use_home_attention` + 프레임 `use_topic_attention`), `MarkUi` :438–480(→ `AttentionMarks`), `AttentionFirstItem` :581(→ `AttentionItems { part: NextStep }`).
  - 새(plan-only): `LinkPlace { Home, Area(Area) }`, `reaches_impact(&AttentionItemWire) -> bool`, `AttentionPart { Home, NextStep, List, Impact }`, `AttentionView { list: Option<Rc<AttentionListWire>>, failed: bool, announcement: String }`, `AttentionMarks`(Copy; `mark(part, scope, keys)`, `observe(&AttentionListWire)`, `reset()`, `outcome_for(part)`, `pending()`), `use_attention_marks(revision: Signal<u64>) -> AttentionMarks`, `AttentionSnapshot = PanelSnapshot<AttentionListWire>`, `TopicAttention { read: PanelRead<AttentionSnapshot>, active: Signal<bool>, marks: AttentionMarks, revision: Signal<u64>, seen: Signal<Option<BTreeSet<String>>>, announcement: Signal<String> }`, `use_topic_attention(topic_id, read_again, latch) -> TopicAttention`, `use_home_attention() -> (AttentionView, hidden, Callback)`, `AttentionItems`.
  - 시험 `mod tests` :787–: 이름·단언 그대로 통과(하네스만 새 props); `impact_links_open_the_s09_row_from_both_lists_after_the_existing_links`·`client_relay_links_open_the_s11_record_from_both_lists`·`artifact_and_handoff_links_open_the_s10_record_from_both_lists`는 `home` 두 값 → `LinkPlace` 세 곳(홈·개요·영향)으로 넓힘(같은 기대 + 영향 영역 행).
- `crates/web/src/overview.rs` — `Overview` :27: `use_attention` 대신 `TopicFrameState.attention`(마운트가 `active` 켬); `OverviewView` :54 prop `attention: AttentionState` → `attention: AttentionView`·`marks: AttentionMarks`; `if !attention.hidden` :75·:89 삭제; `NextStep` :115은 `AttentionItems { part: NextStep, … }`(첫 항목), 나머지 그대로; 목록 `AttentionSection { part: List, skip_first: true, … }`.
- `crates/web/src/home.rs` :193 — `AttentionList {}` 그대로(내부가 `use_home_attention`·`use_attention_marks`).
- `crates/web/src/impact_review.rs`(12.16 plan-only) — `ImpactSummary`의 할 일 부분(`h3#impact-actions-heading` + `ul#impact-actions`, `actions_of`·`Action`)을 `AttentionSection { part: Impact, … }`(id `impact-actions`, 머리 `h3#impact-actions-heading` `Needs your attention`, 항목 = 프레임 attention 읽기 중 `reaches_impact`)로 바꾼다; `ImpactArea` 마운트가 `attention.active` 켬. `actions_of`·`Action`·그 시험 `the_summary_leads_with_what_the_member_needs_to_do`·`actions_only_ask_what_the_viewer_may_do` 삭제(새 시험이 대신). "바뀐 것"(`summary_of`)·`section#impact-summary`·나머지 그대로.
- `crates/web/src/topic_frame.rs`(확인(HEAD) + 12.11·12.16) — `FrameRead` :73에 `Attention`(12.16의 변형 뒤), `FrameLatch.runs` 길이 +1, `PanelFrame` :380에 `attention: crate::attention::TopicAttention`, `use_frame_refusal` :401의 `fresh`·`in_force`에 `attention.read.latest_refusal()`·`refusal()`, 정리에 `attention.read.state.purge`·`attention.marks.reset()`·`seen`·`announcement` 비움; `frame_freshness` 인자 +1; `TopicFrameState` :533에 `attention: crate::attention::TopicAttention`; doc :1–5. 게으른 시작은 12.11 plan-only `use_panel_read`의 `active`(재사용 — 두 번째 사본 금지).
- `crates/web/src/routes.rs` `FrameTopic` :1668 — `use_topic_attention(id, read_again, latch)`를 12.7 읽기(:1731–1743) 옆에, `TopicFrameState`·`PanelFrame`·`frame_freshness`(:1924)에 넣음; 알림 effect(새 적용 스냅샷마다 `announce` — `attention.rs:388–396` 의미)·`marks.observe` effect를 프레임에. `TopicFrame` doc :1620.
- `crates/web/src/expert_records.rs:2243` — 시험 호출 `link_href(home, …)` → `LinkPlace` 세 곳(`Home`·`Area(Overview)`·`Area(Impact)`), 단언 그대로(조각이 그 기록 id). 가드 12.22 (22) 유지.
- `crates/web/src/topic_screen_tests.rs` :23·:1220 — `OverviewHarness`의 `AttentionState` → `AttentionView` + `use_attention_marks`; 시험 이름·단언 그대로.
- `crates/web/src/test_support.rs` `provide_frame_reads` :129 — `TopicAttention` 기본값(읽기 없음, `active=false`).
- `crates/web/src/locale_ssr_tests.rs` :519 근처 — 한국어 SSR: 개요 목록·다음 한 걸음 항목, 영향 영역 할 일 부분.
- `crates/web/src/i18n.rs`·`i18n/en.rs`·`i18n/ko.rs` — `AttentionRetry`(:79·en :93) 삭제와 `EXAMPLES`; 12.16 plan-only `ImpactActionsHeading`·`ActionRecheck`·`ActionConfirmNoChange`·`ActionJudgeExecution`·`ActionJudgeObjection` 삭제(`ImpactNoActions` 유지). 새 키 없음.
- `style/tailwind.css`(`@design-components`, 확인(HEAD) :356–1895) — Design Notes "클래스". 색은 `--ds-*`만, 새 수치 없음.
- `xtask/src/experience.rs` `SCOPE` :124–141 — `attention.rs` 항목 목록을 `Checks::Both`로: `LinkPlace`, `link_href`, `reaches_impact`, `AttentionPart`, `AttentionView`, `AttentionMarks`, `use_attention_marks`, `TopicAttention`, `use_topic_attention`, `use_home_attention`, `AttentionList`, `AttentionSection`, `AttentionItems`, `AttentionItem`, 지금 문장 함수 일곱과 `announce`. `NotificationSettings*`·`DeliveryChoice`는 넣지 않는다(엔트리 18).
- 읽기 전용 확인(HEAD — 데이터): wire `AttentionItemWire`·`AttentionLinkWire{label, anchor, screen}`·`AttentionScreenWire::{Topic, Impact, ClientRelay, Artifacts, Handoff}`; application `services/attention/items.rs` — `item_key` :50(SHA-256), `link` :61(screen Topic), `impact_link` :80(`Review the impact (S-09)`, screen Impact, 앵커 `impact-change-v{t}` 또는 `impact-review`), `understanding_item` :306(링크 `understanding` + 영향), `reconsideration_item` :940(`decision` + 영향), `execution_request_items` :1008(`execution-{n}` + 영향 앵커가 있으면), `scope_objection_items` :1078(`impact-scope-objection-{n}`, screen Impact), `statement_item` :617·`decision_premise_item` :849·고객 중계 :1282·:1354(영향 링크).
- e2e(확인(HEAD)): `support.ts` `nextStep` :85, `expectExperienceFloor` :535, `reportDefaultViewBudget` :543, `noLeaks` :864, `attention`·`attentionItems`·`attentionParts`·`itemByKey`·`attentionText`·`attentionRead` :1274–1301, `openTopicAttention` :2161(12.16이 실행 대기 줄 삭제), `onlyIds` :2187, `loseNextResponse` :2553, `pin` :3652; 스펙 `attention-list.spec.ts`(509줄: `markRead` :452–466, 항목 `p` 단언 :86·:96·:128·:148·:206·:228), `experience-tracer.spec.ts:100·105`, `topic-screen.spec.ts:68–70·:90`, `impact-review.spec.ts:627`, `client-relay-attention.spec.ts:157–166`, 12.16 plan-only `impact-area.spec.ts`(테스트 1의 할 일 단언)·helper `impactSummary`·`impactActions`·`readyImpact`; `e2e/playwright.config.ts:5` `testMatch`.
- 문서(확인(HEAD)): README `### Attention list and personal notifications` :875–1005(S-09의 같은 목록, 읽음 표시 결과·포커스, `Read again`, "S-02 without access show no section" 문장 → 프레임 거절), 수치 :1101(12.16 뒤 75/223)·:1169(12.16 뒤 74), 스펙 설명 목록; CONVENTIONS "UI Text Catalog & Locale" :170–190(범위 문단 "the attention-list wording items" → attention-list 항목), "Topic screen" :227–262(프레임이 attention 읽기와 읽음 표시를 가짐, 개요와 영향 영역이 같은 표현); deferred-work 새 12.20 절.
- 계약(확인): EXPERIENCE attention-list :153, 사안 안의 탐색 구성 :93–94(개요·다음 한 걸음), Access denied :193, 비동기 안내 :200, Interaction :212; DESIGN `attention-list` :159–164·:289, 공통 포커스 :293–297; 시안 `s01-workspace-home.html:127–131`(항목 = 문장 + 사안 줄 + 영역 링크), `s02-topic-workbench.html:161–163`; epic E1·E4·E6, Notes :84(20이 attention-list 소유).

## Tasks & Acceptance

**Execution:**

- [ ] **A1 공용 표현 + S-01** `attention.rs` — `LinkPlace`·`link_href`·`reaches_impact`, `AttentionPart`·`AttentionView`·`AttentionMarks`·`use_attention_marks`(프레임·홈 공용 모델과 요청 운전), `AttentionSection`·`AttentionItems`·`AttentionItem`을 DESIGN 클래스·`ActionControl`·`FeedbackMessage`로, `use_home_attention`과 `AttentionList`(홈); `AttentionState`·`use_attention`·`MarkUi`·`AttentionFirstItem`은 A2에서 지우므로 이 배치에서는 개요가 쓰는 동안 남긴다(새 컴포넌트를 부르는 얇은 자리만). `expert_records.rs` 시험 호출; `i18n*` — `AttentionRetry` 삭제; `style/tailwind.css` — 클래스; `xtask` — `SCOPE`. 테스트: Design Notes "테스트" A1.
- [ ] **A2 프레임 읽기 + S-02** `attention.rs` — `TopicAttention`·`use_topic_attention`(`use_panel_read(FrameRead::Attention, ATTENTION_KINDS, …, active)` + fetch 안 300ms), 남은 옛 이름 삭제; `topic_frame.rs`·`routes.rs` — `FrameRead::Attention`, `PanelFrame`·`use_frame_refusal`·`frame_freshness`·`TopicFrameState`, 알림·`observe` effect; `overview.rs`; `topic_screen_tests.rs`·`test_support.rs`. 테스트 A2.
- [ ] **A3 S-09** `impact_review.rs`(12.16) — 할 일 부분을 `AttentionSection { part: Impact }`로, `actions_of`·`Action`·시험 둘 삭제, `ImpactArea`가 `active` 켬; `i18n*` — 12.16 할 일 키 다섯 삭제; `locale_ssr_tests.rs`. 테스트 A3.
- [ ] **A4 e2e·문서** `e2e/support.ts`(Design Notes "e2e helper"), `e2e/attention-surfaces.spec.ts`(새, 테스트 3개), `e2e/playwright.config.ts` `testMatch`, Design Notes "e2e 이전"의 스펙들, `README.md`(:1101 `76 spec files and 226 tests`, :1169 `75 baseline specifications`, 새 스펙 설명, attention 절), `CONVENTIONS.md`, `deferred-work.md`(새 12.20 절 = Design Notes "남김" (a)–(e); (a)는 STOP S1 (a) 사용자 결정의 결과로 적는다 — S-09 할 일 문장이 서버 영어이고(엔트리 19·epic-locale-completion), 재논의 항목 링크가 `#decision-reconsideration`이 아니라 결정 영역 경로로 간다; 12.16의 할 일 계산(`actions_of`)은 이 엔트리가 지웠다).
- [ ] 각 배치 — Implementation Notes(한국어)에 바꾼 파일, 12.11·12.16 이름과 다른 점, 계획 밖 결정.

**Acceptance Criteria:**

- Given 완료 트리, when `cargo xtask experience-check`·`cargo xtask verify`를 돌리면, then `attention.rs` 새 항목 목록 포함 0 violations, ALL GUARDS PASSED.
- Given PG·Turso compose e2e, when 전체를 돌리면, then 스택마다 `226 passed`(76 files)이고 `attention-surfaces.spec.ts`가 같은 변경의 세 표면 같은 표현·같은 절대 목적지, 영향 영역 거르기(양성 대조), 권한을 잃은 구성원에게 항목 없음, 읽음·우선순위의 중립 표지와 S-07·S-08 불변, 영향 영역 읽음 표시가 개요·홈에 반영됨, 서버 미도달 실패의 같은 command 재전송과 응답 유실의 읽기 정리, 떠난 뒤 확정, 영향 영역의 실시간 항목·알림, 공식 뷰, 좁은 폭, 세 표면 경험 바닥(예외 없음)을 관찰한다.
- Given 기존 스위트, when 같은 실행에서 보면, then 바뀐 단언은 "e2e 이전" 목록뿐이고 `attention-list`·`artifact-attention`·`client-relay-attention`·`epic-*`·`topic-screen`·`experience-tracer`·12.16 `impact-area` 스펙이 통과한다.
- Given `crates/web/src`, when `AttentionState`, `fn use_attention(`, `MarkUi`, `AttentionFirstItem`, `NOT_FOUND_MESSAGE`, `Msg::AttentionRetry`, `actions_of`, `ImpactActionsHeading`, `"mt-6 rounded border`, `text-danger"`(attention.rs 안)을 찾으면, then 없다.
- Given 한국어 로케일, when 홈·개요·영향 영역의 attention 부분 SSR을 렌더하면, then `web` 문구가 한국어이고 서버 문장 밖 영어가 없다(양성 대조: 영어 렌더).
- Given `git diff --name-only <baseline>`, then `crates/{domain,application,adapters,wire,server}`·마이그레이션 변경이 없고 `attention.rs`의 서버 함수 네 본문과 S-12 컴포넌트가 바뀌지 않았다.

## Implementation Notes

## Plan Change Log

- 2026-11-14 계획 결정: 사용자 (a) 선택 — STOP S1(S-09 할 일의 근원)은 S-09 할 일을 프레임 attention 읽기 중 영향 영역에 닿는 서버 attention 항목(같은 `AttentionItem`·같은 목적지)으로 바꾼다(USER-DECISION 1 그대로). 승인된 12.16 USER-DECISION 6(할 일 네 종류의 클라이언트 계산)은 그 부분에서 대체된다. 12.16 계획은 이에 맞춰 고쳐야 한다(Main 소관): 12.16 빌더는 그때 이미 자기 할 일 목록(`actions_of`·`Action`·키 다섯·시험 둘)을 만들었을 것이므로, 이 엔트리 A3가 계획대로 그것을 지운다. Design Notes "STOP S1 (b)일 때"는 쓰지 않는다. 결과(서버 영어 문장, 재논의 링크가 결정 영역 경로)는 deferred-work 12.20 절 (a)에 적는다(A4 할 일).
- 2026-11-14 같은 날 USER-DECISION DEFAULTS 1–13을 쓰인 그대로 승인(위험 `high` 유지). 12.11·12.16 이름 재확인은 두 엔트리 커밋 뒤(Main 요청 시).

## Review Triage Log

## Design Notes

**목적지(`link_href`, A1).** 한 함수가 장소와 화면으로 주소를 만든다(지금 값은 `Home`·`Area(Overview)`에서 바이트까지 같음):

| `screen` | `LinkPlace::Home` | `LinkPlace::Area(a)` |
|---|---|---|
| `Topic` | `anchor_path(t, record_link_anchor(anchor), Overview)` (지금) | `anchor_href(t, record_link_anchor(anchor), a)` — 영향 영역에서 `execution-{n}`은 `#execution-{n}`(12.16 `anchor_area`), `understanding`은 경로, `incoming-request-…`은 `/topic/{t}#…` |
| `Impact` | `impact_href(t)#anchor` (지금) | `a == Impact`이면 `#anchor`, 아니면 `impact_href(t)#anchor` |
| `ClientRelay`·`Artifacts`·`Handoff` | 지금 경로`#anchor` | 같음(엔트리 18·17이 영역으로 옮길 때 바꿈) |

`reaches_impact(item)` = 링크 하나라도 `screen == Impact`이거나 (`screen == Topic` && `anchor_area(anchor, Area::Overview) == Area::Impact`). 시험은 장소×화면×앵커 종류마다 기대 주소를 직접 적은 표(합집합 `or` 단언 금지).

**표현(`AttentionSection`·`AttentionItems`·`AttentionItem`).**

```
AttentionSection { part, view: AttentionView, marks, scope: Option<Uuid>, skip_first }
  section|div .attention-list[data-component=attention-list][aria-labelledby=…]
    Home/List: section, h2#attention-heading.type-heading   Impact: div#impact-actions, h3#impact-actions-heading
    "Needs your attention"(AttentionHeading)
    p.attention-list__note.type-meta  AttentionIntro                      (세 부분 모두)
    p#attention-announcement.attention-list__note[aria-live=polite]      (세 부분 모두; 사안은 프레임 문장)
    Home/List만: 설정 줄 · (Home) AttentionChangeHint | (List) a.link-control Notification settings · 일일 요약 ul
    첫 읽기 전: p[role=status] AttentionLoading / 첫 읽기 실패: FeedbackMessage(Error) AttentionLoadFailed + ActionControl Read again
    항목: AttentionItems / 빈 상태: Home·List AttentionNothing | List(skip_first, 1개) AttentionNoOther | Impact ImpactNoActions
    Home/List만: div.action-row > ActionControl(Secondary, id attention-mark-all) Mark all as read (읽지 않은 항목이 있을 때)
    FeedbackMessage id {part}-mark-outcome tabindex=-1 (그 part의 결과만: Marked as read.(Success) | Could not mark as read. Try again.(Error))
AttentionItems { part, items, marks, place } > ul.item-list.attention-list__items[aria-label=Attention items] > AttentionItem…
  (NextStep은 ul.item-list만 — 지금 `aria-label` 없음 그대로, 결과 id `next-step-mark-outcome`)
AttentionItem: li.attention-item[data-item-key][data-read][data-importance]
  p.attention-item__label · (Home) p.attention-item__meta Topic · p#attention-reason-{key}.attention-item__row Reason · p.__row Impact · p.__row Needed action
  · (p.__row Premise) · (p.__row Conditions) · p.attention-item__meta Since · p.attention-item__state Read|Unread
  · div.action-row.attention-item__links > InAppLink{class link-control}… · (unread) ActionControl{id attention-mark-{key}, Secondary, busy: pending, described_by reason id} Mark as read
```
- 결과 id: Home·List `attention-mark-outcome`, NextStep `next-step-mark-outcome`(지금), Impact `impact-attention-mark-outcome`. 사안 표면의 일시 실패(목록 있음)는 지역 줄 없이 header `Not current`; 홈은 목록이 있어도 실패면 지역 `FeedbackMessage` + `Read again`(지금 의미).
- `Read again`: 사안 표면은 `TopicContext.read_again += 1`(프레임 전체), 홈은 홈 읽기 다시 시작.

**읽음 표시(`AttentionMarks`, Copy).** 신호: `pending: bool`, `outcome: Option<(AttentionPart, bool)>`, `retained: Option<MarkAttentionReadWire>`, `generation: u64`; `send: Callback<(u64, AttentionPart, MarkAttentionReadWire)>`(만든 곳 — 프레임 또는 홈 — 의 `use_callback` 안 `spawn`).
- `mark(part, scope, keys)`: pending이거나 키가 비면 아무것도 안 함; `retained`가 같은 `topic_id`·`item_keys`면 그 요청(같은 `command_id`), 아니면 새 `Uuid::now_v7()`; `outcome=None`, `pending=true`.
- 응답(세대가 같을 때만): `Ok` → `retained=None`, `outcome=Some((part, true))`, `revision += 1`, 그 part의 FocusScope로 결과 줄 포커스(`focus_when_shown` — 텍스트 입력 중이면 훔치지 않음, part가 사라졌으면 취소); `Err` → `outcome=Some((part, false))`, `retained` 유지, `revision += 1`(지금 :474 — 사라진 키가 흔한 원인). 끝에 `pending=false`.
- `observe(list)`: `retained`의 키가 모두 `list`에서 `read == true`면 `retained=None`이고 실패 결과를 지운다(응답 유실 뒤 읽기가 확인). 사안은 프레임의 새 적용 스냅샷마다, 홈은 새 읽기마다.
- `reset()`: 세대 증가, 전부 비움(거절).
- 새 `Landing` 변형은 없다(기록 착지 아님) — `Landing::hidden_by_official_view`는 손대지 않는다.

**프레임 읽기(`use_topic_attention`, A2).** `use_panel_read(FrameRead::Attention, ATTENTION_KINDS, topic_id, revision, read_again, latch, fetch, active)`(12.11 plan-only `active` — 개념 읽기와 같은 함수) → `PanelRead<AttentionSnapshot>`; `fetch(topic, minimum)` = `minimum`이 있으면 300ms 대기 뒤 `read_attention_reflected(Some(topic), minimum)`(버스트 중 새 run이 앞 run을 취소 — 지금 의미). `active`는 `Overview`·`ImpactArea` 마운트가 켜고 프레임이 사는 동안 끄지 않는다. 판정은 `panel_read_refused`(맨 `not found`). 프레임 effect: 새 스냅샷(`cursor`·`reload`가 바뀐 것)마다 `announce(t, seen, list)` → `seen`·`announcement` 갱신, 그리고 `marks.observe(list)`. 화면은 `AttentionView { list: read.snapshot().map(data), failed: read.failed() && snapshot 없음, announcement }`.

**클래스(`@design-components`, `--ds-*`만, 새 수치 없음).** `.attention-list`(DESIGN `attention-list`: `surface` 배경, `ink-primary`, body, `rounded.sm`, `spacing.3` 안쪽, 세로 `spacing.3` 간격, `border` 1px), `.attention-list__note`(meta, `ink-secondary`, margin 0), `.attention-item`(`surface-raised`, `border` 1px, `rounded.sm`, `spacing.3`, 세로 `spacing.2`), `.attention-item__label`(label 글꼴, `ink-primary`), `.attention-item__row`(body, margin 0, `overflow-wrap: anywhere`), `.attention-item__meta`·`.attention-item__state`(meta·label 글꼴, 둘 다 `ink-secondary` — 읽음과 읽지 않음, 중요와 보통이 같은 색·같은 굵기), `.attention-item__links`(`.action-row`와 함께). `::before` 기호·`success`/`warning`/`error` 색 없음. 공용(`item-list`·`action-row`·`link-control`·`action-control`·`feedback-message`·`type-heading`·`type-meta`)을 먼저 쓴다.

**테스트(`web` 단위·SSR, 영어·한국어; 가드 = 그 줄을 지우면 실패).**
- A1 `attention.rs`: `link_href_names_one_destination_per_place_and_screen`(표 — Home·Overview·Evidence·Impact × Topic(`claim-`·`understanding`·`decision`·`execution-`·`incoming-expert-question-{uuid}`)·Impact(`impact-change-v5`·`impact-review`)·ClientRelay·Artifacts·Handoff; 기대 주소 직접); `the_same_link_resolves_to_one_address_from_every_place`(시험 안 해석기로 `#…`를 그 장소 경로에 붙여 세 곳 같음); `an_item_reaches_the_impact_area_only_through_its_links`(Impact 링크 → 예; `execution-1` → 예; `claim-…`·`understanding`만 → 아니오; ClientRelay만 → 아니오); `the_item_reads_the_same_on_every_part`(Home·List·NextStep·Impact 렌더의 항목 `p` 텍스트가 홈의 `Topic:` 줄 말고 같음); `read_and_importance_carry_no_agreement_marker`(상태·범주 줄 클래스가 `attention-item__state`/`__label`이고 `feedback-message`·`aria-hidden`·기호(`✓ ✕ ≠ ◇ ⊘`) 없음; `Read`·`Unread` 항목의 상태 `p` 클래스가 같음; 범주 `High`·`Normal`의 클래스가 같음); `a_failed_mark_is_sent_again_with_the_same_command`(가드: `retained` 비교 제거); `a_read_showing_every_retained_key_read_settles_a_lost_mark`(가드: `observe` 제거); `a_mark_answer_after_a_reset_settles_nothing`(세대); `the_outcome_shows_only_in_the_part_that_marked`(NextStep 표시 → List 렌더에 결과 없음); `the_impact_part_has_no_settings_summaries_or_mark_all`; 지금 시험 전부 그대로(하네스 props만) — `s01_item_lines_follow_the_contract_order_with_topic_and_absolute_links`·`s02_items_have_no_topic_line_and_stay_on_the_topic_screen`·`empty_list_summaries_loading_and_failure`(실패 단언 `>Retry attention items</button>` → `>Read again</button>` — 문구 변경, 같은 강도)·`the_korean_section_has_no_english_outside_server_content`(`행동 항목 다시 불러오기` → `ReadAgain` 한국어 값). `expert_records.rs`: `an_attention_link_reaches_the_expert_record_drawn_for_the_same_request` 세 장소.
- A2 `topic_frame.rs`: `the_attention_read_starts_only_once_the_overview_or_impact_area_opened`(마운트 전 요청 0; 연 뒤 떠나도 계속); `the_attention_read_restarts_on_its_live_kinds_read_again_and_a_confirmed_mark`(12.22 U1; 가드: `revision` 무시·kinds 비움); `a_refused_attention_read_refuses_the_whole_frame_and_clears_the_marks`(양성 대조: 일시 실패는 목록 유지); `the_latch_waits_only_for_started_reads`(12.11 이름 그대로 통과); `routes`/프레임 하네스: `a_mark_answered_after_the_overview_is_gone_settles_the_frame_state`(12.15 H4 모양: 개요가 프레임 자식으로 요청을 보낸 뒤 화면을 지우고 응답을 놓아 주면 프레임 `marks`가 확정·`revision` 증가 — 양성 대조: 화면이 있을 때도 같음; 가드: 요청을 화면 범위 `spawn`으로 되돌림); `moving_between_overview_and_impact_announces_nothing_again`(본 키가 프레임 것). `topic_screen_tests.rs`의 개요 시험 이름·단언 그대로.
- A3 `impact_review.rs`: `the_impact_area_lists_the_attention_items_that_reach_it`(이해 무효·재논의·실행 판단·참여 이의 항목 있음, 전문가 요청 없음 — 순서는 서버 순서; 가드: 거르기 제거); `the_attention_part_leads_the_impact_summary`(바이트 위치: `#impact-actions`가 "What changed" 앞); `nothing_reaching_the_impact_area_says_so_here`(`Nothing here needs your action.`; 개요 문장 아님); `locale_ssr`: 한국어 개요 목록·다음 한 걸음·영향 영역 할 일.

**e2e helper(`support.ts` 먼저, 스펙은 helper만).**

| helper | 바뀐 뜻 |
|---|---|
| `attention`·`attentionItems`·`attentionParts`·`itemByKey`·`attentionText`·`attentionRead`·`openTopicAttention` | 이름·선택자 그대로(영향 영역의 `div#impact-actions[data-component=attention-list]`도 `attention(page)`) |
| 새 `impactAttention(page)` | `page.locator("#impact-actions")` — 12.16 `impactActions(page)`(`ul#impact-actions > li`)를 이것의 `attentionItems` 범위 판으로 바꿈(`impactActions(page)` = `impactAttention(page).getByRole("list", { name: "Attention items", exact: true }).getByRole("listitem")`) |
| 새 `attentionHrefs(item)` | 항목 링크의 `[label, a.href(절대)]` 목록 |
| 새 `failNextRequest(page, endpoint)` | 다음 요청을 서버에 보내지 않고 `abort`, 보낸 본문을 돌려줌(`loseNextResponse`의 쌍) |
| 새 `holdNextResponse(page, endpoint)` | 다음 요청을 서버로 보내고 응답을 `release()`까지 붙듦(상한 있는 대기) |
| 새 `markRead(page, scope, key)` | 지금 `attention-list.spec.ts` 지역 `markRead`(:452–466)를 support로 옮김(같은 단언: 설명·POST 본문·`Marked as read.`·`Read`·버튼 0) + 결과 줄 `toBeFocused()` — 그 스펙은 import로 바꿈 |
| 새 `recordAnnouncements`·`announced(page)`·`memberSections(page, topic)` | 지금 `attention-list.spec.ts` 지역 함수(:394–406·:440–450)를 support로 옮김(본문 그대로) — 두 스펙이 함께 씀 |

**e2e 이전(같은 강도 이상; 줄은 확인(HEAD)/12.16 plan-only).**
1. `experience-tracer.spec.ts:100·105` — `exclude: [attention(page)]` 삭제(강화).
2. `topic-screen.spec.ts:90` — `exclude`에서 `attention(page)`·`itemByKey(page, first)` 삭제(남는 `overviewTail`은 12.16 뒤 그대로), `present`에 `itemByKey(page, first).getByRole("button", { name: "Mark as read", exact: true })` 더함(강화).
3. `attention-list.spec.ts` — 항목 `p` 단언(:86·:96·:128·:148·:163·:166·:170·:206·:228·:234) 그대로; 지역 `markRead`·`recordAnnouncements`·`announced`·`memberSections` → support import(같은 본문, `markRead`는 포커스 단언 더함); :252–253 그대로(프레임 거절 heading·`attention` 0).
4. `client-relay-attention.spec.ts:157–158` 그대로(`Marked as read.` 하나 — 결과는 그 부분에만).
5. 12.16 `impact-area.spec.ts` 테스트 1(12.16 plan-only 문장 기준) — 컨설턴트 `Nothing here needs your action.` 그대로; 소유자 "할 일 세 줄 순서(이해 → 재논의 → 실행) 정확 문장" → 소유자의 `impactActions`가 그 문서의 `attentionRead` 목록 중 영향에 닿는 항목(이해 무효·재논의·실행 판단)과 같은 키·같은 순서(서버 순서: 중요도 → 최근)이고 각 항목 `Needed action:` 줄이 정확(`Check your understanding again at Topic v{t}.`, `Review the causes, then confirm that no change is needed or state your position on the decision again.`, `State your judgment on Execution 1.`); "`Execution 1 …` 링크 → `#execution-1` 화면 안" → 실행 항목 `Open execution`의 `href="#execution-1"`·누르면 `#execution-1` 화면 안(그대로); "재논의 링크 → 결정 영역 라우터 이동·`#decision-reconsideration` 보임" → 재논의 항목 `Open decision and consensus`가 라우터 이동(`html[data-shell-marker]` 유지)으로 `/topics/{t}/decision`에 가고 `#decision-reconsideration` 보임 — 같은 강도(문장 정확·목적지·보임). 12.16 커밋의 실제 줄을 읽어 이 대응으로 바꾸고 줄 번호를 Notes에.
6. 구조 선택자 확인(A4): `rg -n 'Retry attention items|What you need to do|ul#impact-actions|impact-actions > li|next-step-mark-outcome|attention-list\.spec.*markRead' e2e` — support의 helper 정의와 위 이전 줄만.

수치: 12.16 뒤 75 files / 223 tests / `existing` 74 → **76 files / 226 tests / `existing` 75**(+1/+3/+1). 17은 이 수치 위에서 센다.

**새 스펙 `e2e/attention-surfaces.spec.ts`(테스트 3개, `tracer_owner`·`tracer_observer`·`tracer_consultant`, `officialTopic` 시드(소유자·관찰자가 관련 구성원이고 이해를 확인함, 컨설턴트는 관련 아님) + CLI `run(["workbench", …])`로 관찰자의 주장 둘과 그 사이 `Disputes` 관계(`attention-list.spec.ts` `workbench` 모양 — 링크가 `claim-…`뿐인 항목, 영향에 닿지 않음) + 공개 자료 개정; 영어, 시간 대기 없음; 패널은 열지 않음(프레임 마운트마다 닫힘 — `openPrivatePanel` 불필요); 상태마다 `expectExperienceFloor(attention(page), { present: [그 상태의 첫 항목 링크, Mark as read] })`를 `exclude` 없이).**
1. `the same change reads alike on the home, the overview and the impact area, reaches the same places, and is absent for a member who cannot see the topic` — 관찰자가 영향 영역에 있는 채(`goToArea(page, "impact")`) 소유자가 공개 자료 개정 → 다시 불러오지 않고 이해 무효 항목과 재논의 항목이 `impactActions`에 나타나고(`attentionRead`로 키를 얻음, 상한 `cliLive`) `#attention-announcement`가 그 둘 중 최근 것의 `New for you: {category} — {reason}`; 두 키마다 홈(`openHome`)·개요(`openTopic`, 다음 한 걸음 또는 목록)·영향의 `p` 줄이 정확히 같고(홈은 `Topic: {title}` 줄 하나 더) `attentionHrefs`의 절대 주소가 세 표면에서 같음; 영향 영역 S-09 링크의 `href` 속성은 `#impact-change-v{t}`; 분쟁 항목은 홈·개요에 있고 `impactActions`에 없음(양성 대조); 개요에서 공식 뷰를 켠 채 다음 한 걸음·목록과 영향 영역에 같은 키가 그대로 있고, 개요의 분쟁 항목 근거 링크를 누르면 탐색 뷰로 바뀌어 `#claim-{id}`가 화면 안; 컨설턴트: 영향 영역 `Nothing here needs your action.`·같은 변경 행(`impactChange`) 보임(양성 대조), 개요·영향에 두 키 없음(`itemByKey` 0, 읽기 정착 뒤); 소유자가 CLI `admin topic-member remove`로 컨설턴트를 뺌 → 컨설턴트 홈에 그 사안 항목 0·`noLeaks`(사안 제목·두 이유), `/topic/{t}`·`/topics/{t}/impact` 프레임 거절 heading `Topic unavailable`·`attention` 0; 관찰자 세 표면 `attention(page)`의 `outerHTML`·`ariaSnapshot()`을 `onlyIds(…, unique, [topic, 분쟁 주장 둘])`로(양성 대조: 스캔이 사안 UUID를 찾음); 각 표면 바닥; `reportDefaultViewBudget(…, "home", 첫 항목 링크)`.
2. `read marks and importance never read as agreement or alignment, and a mark made on the impact area holds everywhere` — (1 뒤 같은 시드 모양) 관찰자 S-07·S-08 텍스트 기록(`attention-list.spec.ts` `memberSections` 모양 — support로 옮김) → 영향 영역에서 이해 무효 항목 `markRead`(결과 `#impact-attention-mark-outcome` `Marked as read.`에 포커스) → 개요·홈에 그 키 `Read`·버튼 0 → S-07·S-08 텍스트 같음; 중립: `Read`/`Unread` 항목 쌍과 `Important`(재논의·분쟁)/`Normal`(이해 무효) 항목 쌍에서 상태·범주 줄의 계산 `color`·`font-weight`·`background-color`가 같고 상태 줄 색이 `Since` 줄 색과 같음, 항목 안 `[aria-hidden="true"]`·`.feedback-message` 0개; 개요 다음 한 걸음(서버 순서의 첫 항목 — 재논의)에 `failNextRequest` → `#next-step-mark-outcome`만 `Could not mark as read. Try again.`(목록 쪽 결과 0)·버튼 있음 → 다시 누름 → 요청 본문 `command_id`가 버린 요청과 같음 → `#next-step-mark-outcome` `Marked as read.`(`role=status` 하나)·`Read`; 목록의 분쟁 항목에 `loseNextResponse` → `#attention-mark-outcome` 실패 줄 → 실패 뒤 다시 읽기가 오면 실패 줄 0·`Read`·버튼 0(같은 키 POST 하나 — 서버가 기록한 것).
3. `the frame keeps the attention read and marks across areas, and the attention list holds the floor at 390 wide` — 개요 목록에서 `holdNextResponse(…, "mark_attention_read")`로 누른 뒤 `goToArea(page, "evidence")` → 근거 영역의 첫 여는 버튼에 포커스를 두고 `release()` → 응답 뒤에도 그 버튼이 `toBeFocused()`(끌려가지 않음) → 개요로 돌아오면 그 키 `Read`·`#attention-mark-outcome` `Marked as read.`; 개요 ↔ 영향 ↔ 개요 이동 뒤 `announced(page)` 기록 길이가 그대로(다시 알리지 않음); 390×844에서 홈·개요·영향의 attention 바닥(예외 없음)과 항목 줄 순서(바운딩 박스 y 오름차순).

**남김(deferred-work, 12.20 절).** (a) S-09 할 일은 서버 attention 항목이라 문장이 서버 영어이고(엔트리 19·epic-locale-completion), 재논의 링크가 `decision` 영역(그 패널 `#decision-reconsideration`이 아님)이다 — 서버 앵커가 바뀌면 같은 `link_href`가 따라간다. (b) 홈의 `unauthenticated` 숨김 문자열 비교는 남는다(12.3 목록). (c) ClientRelay·Artifacts·Handoff 링크는 문서 경로 그대로 — 엔트리 18·17이 영역으로 옮길 때 `link_href`의 그 줄을 바꾼다. (d) 홈 attention은 프레임 밖 화면 소유라 홈을 떠나면 요청 응답은 버려진다(다음 홈 읽기가 확인). (e) `[budget] topic-impact`: 할 일 항목이 많으면 버튼 수가 늘 수 있다(보고만).

**STOP S1 (b)일 때.** 12.16의 `actions_of` 할 일(네 종류, 클라이언트 계산)을 그대로 두고 그 줄만 attention-item 모양(`li.attention-item`, 문장 = 12.16 키, 링크 하나, 읽음 상태·버튼 없음)으로 그린다 — 서버 항목과 다른 문장·다른 목적지가 남아 "같은 변경, 같은 표현·이동 경로"를 S-09에서 증명할 수 없고(새 스펙 1의 S-09 단언은 "12.16 줄이 같은 목적지"로 약해짐), A3는 클래스만, 12.16 키·시험은 그대로다.

**규모.** `oversized`. 예상: Rust 약 1,600–2,200줄(`attention.rs` 재구성·모델·시험, 프레임 배선, S-09 부분, 시험 하네스), 삭제 약 300줄, CSS 약 80줄, e2e support + 새 스펙(약 300줄) + 이전 다섯 곳.

## Verification

메인 검증자가 배치 끝마다 실행한다. cargo는 한 번에 하나, `CARGO_TARGET_DIR`은 환경 그대로, 대상을 이름으로.

**Commands:**
- A1–A3 뒤 각각: `cargo check -p ideapot-web --features server --all-targets` 과 `cargo check -p ideapot-web --features web --target wasm32-unknown-unknown` — 성공.
- A1: `cargo test -p ideapot-web --features server --lib -- attention expert_records topic_links home i18n locale_ssr` — 통과; `cargo xtask experience-check` — `0 violations`.
- A2: `cargo test -p ideapot-web --features server --lib -- attention topic_frame routes overview topic_screen context_header workbench understanding agreement relation_list impact_review` — 통과.
- A3: `cargo test -p ideapot-web --features server --lib -- impact_review attention locale_ssr i18n` — 통과; 그다음 `cargo test -p ideapot-web --features server --lib` — 통과(수치를 Notes에); `cargo xtask experience-check --self-test` — exit 0; `cargo xtask experience-check` — 0 violations; `cargo xtask verify` — ALL GUARDS PASSED; `cargo fmt --check`; `cargo clippy --workspace --all-targets --features ideapot-adapters/pg,ideapot-adapters/turso -- -D warnings`; `cargo clippy -p ideapot-web --features web --target wasm32-unknown-unknown -- -D warnings` — 경고 0.
- 가드 제거 검사(하나씩 지우고 실패 확인 뒤 복원, 실패한 시험 이름을 Notes에): (1) `link_href`의 `Impact` 팔에서 `a == Impact` 가지 제거 → `link_href_names_one_destination_per_place_and_screen`·`the_same_link_resolves_to_one_address_from_every_place`; (2) `record_link_anchor` 호출 제거 → `an_attention_link_reaches_the_expert_record_drawn_for_the_same_request`; (3) `reaches_impact`에서 `anchor_area` 조건 제거 → `an_item_reaches_the_impact_area_only_through_its_links`·`the_impact_area_lists_the_attention_items_that_reach_it`; (4) 상태 줄에 읽지 않음 전용 클래스(예: `attention-item__state--unread`) 추가 → `read_and_importance_carry_no_agreement_marker`; (5) `mark`의 `retained` 비교 제거 → `a_failed_mark_is_sent_again_with_the_same_command`; (6) `observe` 호출 제거 → `a_read_showing_every_retained_key_read_settles_a_lost_mark`; (7) 응답 처리의 세대 검사 제거 → `a_mark_answer_after_a_reset_settles_nothing`; (8) 결과를 part 구분 없이 그림 → `the_outcome_shows_only_in_the_part_that_marked`; (9) `active` 무시(바로 읽기) → `the_attention_read_starts_only_once_the_overview_or_impact_area_opened`; (10) `use_panel_read`에 넘기는 `revision` 또는 kinds 무시 → `the_attention_read_restarts_on_its_live_kinds_read_again_and_a_confirmed_mark`; (11) `use_frame_refusal`이 attention 읽기를 보지 않음 → `a_refused_attention_read_refuses_the_whole_frame_and_clears_the_marks`; (12) 요청을 화면 범위 `spawn`으로 되돌림 → `a_mark_answered_after_the_overview_is_gone_settles_the_frame_state`; (13) 본 키를 화면 신호로 되돌림 → `moving_between_overview_and_impact_announces_nothing_again`; (14) 영향 부분에 "바뀐 것" 뒤로 배치 → `the_attention_part_leads_the_impact_summary`; (15) 영향 부분 빈 문장을 `AttentionNothing`으로 → `nothing_reaching_the_impact_area_says_so_here`.
- A4: 구조 선택자 확인(Design Notes "e2e 이전" 6); `npm --prefix e2e run check:helpers` — `0 violations in 76 spec files`; `npm --prefix e2e run check:helpers:self-test` — 통과; 12.2의 `--list` 명령(12.6 B6과 같은 더미 환경) — `Total: 226 tests in 76 files`; PG compose e2e(README의 PG 명령) 다음 Turso compose e2e — 각각 `226 passed`.

**Manual checks:**
- PG compose 앱 1440×900·390×844에서 홈·개요(다음 한 걸음·목록)·영향 영역의 attention 부분, 읽음 표시 뒤 결과 줄 포커스 외곽선, 실패 줄, 공식 뷰, `ip_locale=ko`를 보고 Implementation Notes에 적는다. `[budget] home`·`topic-overview`·`topic-impact` 길이·행동·탭 정지를 함께 적는다(보고만).

## USER-DECISION DEFAULTS

**승인됨(사용자, 2026-11-14): 아래 1–13을 쓰인 그대로.**

1. **S-09 할 일 = 서버 attention 항목**(STOP S1 기본값 (a)): 영향 영역 요약 맨 앞의 할 일을 프레임 attention 읽기 중 영향 영역에 닿는 항목으로(같은 `AttentionItem`), 12.16 `actions_of`와 그 키 다섯·시험 둘 삭제. 대안 (b): 12.16 할 일을 모양만 맞춤.
2. **영향 영역 거르기**: 링크 하나라도 `screen=impact` 또는 영향 영역 앵커(`anchor_area == Impact`). 대안: 사안 항목 전부(개요와 같은 목록 반복).
3. **사안 attention 읽기 = 프레임 읽기, 개요·영향 영역 첫 마운트에 시작**(12.11 게으른 `active`), 300ms 버스트 대기 유지. 대안: 프레임 마운트에 바로 / 화면 소유 그대로(떠나면 읽음 표시 응답 유실).
4. **거절·최신 상태**: attention 읽기의 `not found`는 프레임 거절(사안 표면의 `hidden` 삭제), 실패는 header 최신 상태에 더함; 지역 실패 줄은 첫 읽기 실패에만. 홈은 지금 숨김·지역 실패 그대로.
5. **항목 모양 그대로**: `p` 줄 순서·문장 그대로, 링크는 `div` 줄, 버튼은 `ActionControl` — 기존 단언 유지.
6. **중립 표지**: 읽음·중요도는 같은 색·굵기의 텍스트만(기호·상태 색 없음).
7. **S-09 부분의 머리·구성**: 머리 `Needs your attention`(같은 키, h3, id `impact-actions-heading`), 소개·알림 줄 있음, 설정 줄·일일 요약·`Mark all as read` 없음, 빈 상태 `Nothing here needs your action.`(12.16 키).
8. **읽음 표시 상태**: 사안은 프레임, 홈은 홈 화면 소유; 결과는 누른 부분에만; 실패 요청은 같은 키면 같은 command; 응답 유실은 키가 모두 `Read`인 읽기가 정리.
9. **확정 뒤 포커스**: 그 부분의 결과 줄(`tabindex=-1`)로 — 사라진 버튼 때문에 포커스가 `body`로 떨어지지 않게(텍스트 입력 중이면 옮기지 않음, 부분이 사라졌으면 취소). 대안: 포커스 이동 없음(지금).
10. **목적지**: `LinkPlace`로 세 표면 같은 절대 목적지; 영향 영역 안 S-09 링크는 같은 쪽 조각; S-10·S-11 링크는 그대로.
11. **문구**: `Retry attention items` → `Read again`(`Msg::ReadAgain`); 새 영어 문장 없음.
12. **e2e**: 새 스펙 하나(테스트 3개) → **76 files / 226 tests, `existing` 75**; 기존 attention 바닥 `exclude` 삭제.
13. **위험 `high`**(티켓 `medium`에서 올림 — 프레임 거절 잠금·읽기 배선과 S-09 할 일 목록 교체가 이견·전제 항목(SM-C2)의 표시를 좌우함).

## STOP 항목

없음. S1(S-09 할 일의 근원 — 승인된 12.16 USER-DECISION 6을 일부 바꿈)은 사용자 결정 2026-11-14 (a)로 닫혔다(Plan Change Log): S-09 할 일은 영향 영역에 닿는 서버 attention 항목이고 12.16의 할 일 계산은 A3가 지운다. 결과(서버 영어 문장, 재논의 링크가 결정 영역 경로)는 deferred-work 12.20 절 (a). 데이터 틈은 없다(경계 예외 불필요).

**의존 이름(12.11·12.16 plan-only — 두 엔트리 커밋 뒤 시작 전에 실제 이름으로 재확인; 그 밖은 확인(HEAD)).** 12.16: `crates/web/src/impact_review.rs`의 `ImpactArea`·`ImpactSummary`·`actions_of`·`Action`·`summary_of`, `section#impact-summary[aria-labelledby=impact-actions-heading]`·`h3#impact-actions-heading`·`ul#impact-actions`, `Msg::{ImpactActionsHeading, ImpactNoActions, ActionRecheck, ActionConfirmNoChange, ActionJudgeExecution, ActionJudgeObjection}`, 시험 `the_summary_leads_with_what_the_member_needs_to_do`·`actions_only_ask_what_the_viewer_may_do`(12.16 가드 (17)), `Area::Impact`·`Route::ImpactReview`, `topic_links::anchor_area`의 `impact-`·`execution-` → `Area::Impact`와 `area_path`의 영향 팔, `impact::impact_href`(남음), `TopicFrameState.impact_opened`, `FrameRead::{Impact, Executions}`, `frame_freshness` 인자 수, e2e `impactSummary`·`impactActions`·`readyImpact`·`goToArea(page, "impact")`·`overviewTail`(실행 뺌)·`openTopicAttention`(실행 대기 삭제)·`impact-area.spec.ts` 테스트 1의 할 일 단언, README 수치 75/223/74. 12.11: `use_panel_read`의 게으른 `active` 인자(`TopicFrameState.concepts_active`), `FrameRead::Concepts`, `FrameLatch`가 시작된 읽기만 기다림(`the_latch_waits_only_for_started_reads`), `app_shell` `fallback_area`, `test_support::provide_frame_reads` 필드. 12.22(확인(HEAD)): `topic_links::record_link_anchor` :170, `expert_records.rs:2217` 시험, deferred-work 12.22 (g). 확인(HEAD) 그 밖: `topic_frame::{FrameRead, FrameLatch, ReadState, PanelRead, PanelSnapshot, use_panel_read, panel_read_refused, PanelFrame, use_frame_refusal, frame_freshness, TopicFrameState}`, `routes::{TopicFrame, TopicScope, FrameTopic}`, `topic_links::{anchor_area, anchor_path, anchor_href, InAppLink}`, `section_scroll::{use_focus_scope, FocusScope::focus_when_shown, scroll_into_view_when_drawn}`, `controls::{ActionControl, ActionKind, FeedbackMessage, Tone}`, `form.rs` `FormStore.send` 모양 :1617.
