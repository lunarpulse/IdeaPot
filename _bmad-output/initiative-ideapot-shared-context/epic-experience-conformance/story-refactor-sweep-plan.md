---
title: 'Refactor sweep: 기록 id의 DOM 제거(AD-8), 늦은 거절 복구(O2), 접근 재확인 재설정, e2e 비구조 중복'
type: 'refactor'
ticket: '13'
created: '2026-11-21'
status: 'ready-for-dev'
baseline_revision: ''
route: 'full'
route_source: 'auto'
risk: 'medium'
review: ''
review_source: ''
lenses_ran: []
review_loop_iteration: 0
followup_review_recommended: false
context:
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-experience-conformance/epic-experience-conformance.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-experience-conformance/tickets.toml'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/deferred-work.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-experience-conformance/story-client-relay-settings-plan.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-experience-conformance/story-impact-review-plan.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-experience-conformance/story-e2e-helpers-plan.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-experience-conformance/story-experience-gate-plan.md'
  - '{project-root}/CONVENTIONS.md'
warnings: ['oversized']
deferred: []
---

표기: **"확인(HEAD)"**는 커밋 `05edd71`(12.10·12.19·12.12 완료, 선행 엔트리 1–22 전부 완료)의 `git show HEAD:`·`git grep HEAD`로 확인한 이름과 줄이다. **"plan-only"**는 이 엔트리가 새로 만드는 이름뿐이다. 줄 번호는 길잡이이고 **찾을 때는 이름으로 찾는다**. 시작 HEAD가 `05edd71`이 아니면 Design Notes "정리 재고"의 명령을 다시 돌려 차이를 Plan Change Log에 적는다. 티켓 13은 "plan과 리뷰에 기록된 정리만 시작 시 범위를 정해 수행"이므로, 아래 재고 중 무엇을 하고 무엇을 남기는지가 이 계획의 범위 결정이다(USER-DECISION 1). 계획 단계 STOP S1·S2는 사용자 결정으로 닫혔다(Plan Change Log 2026-11-21: S1 (a), S2 (a)).

<intent-contract>

## Intent

**Problem:** 에픽 12의 plan·리뷰가 엔트리 13으로 넘긴 정리 넷이 확인(HEAD)에서 그대로 남아 있다. (1) **AD-8:** 작업 공간 기록(주장·이의·불변식·관계·자료)의 전체 UUID가 DOM id·href·`aria-*` 참조·선택지 값에 들어간다(`claim_record.rs:226` `li#claim-{uuid}`, `workbench.rs:573·618`, `materials.rs:616–888` `material-{uuid}…`·`share-material-{uuid}`, 폼 기반 id `raise-objection-{uuid}` 등, `objection_forms.rs:95` 선택지 값 `{uuid}:{v}`, `relation_form.rs:252` 주장 UUID 선택지 값). 12.9 (h)·12.16 Q4 (i)·12.20 (f)는 "도착지 앵커가 아직 UUID라서" href의 UUID를 허용했고 그 정리를 13 후보로 적었다. (2) **O2(12.18):** 재승인 `Topic` 알림이 늦은 거절보다 먼저 오면 `topic_frame.rs`의 패널 읽기는 복구 실행을 받지만 `routes.rs` `FrameTopic`의 사안 읽기와 `workbench.rs` `use_workbench_read`는 받지 않는다. `FrameLatch::refuse`가 모든 읽기의 `need`를 올리므로 이 둘이 다시 돌지 않는 한 거절이 풀리지 않고, 거절 화면에는 Read again이 없다. (3) **접근 재확인 재설정:** `AppLayout`의 `ShellFrame { key: "{epoch}" }`(`app_shell.rs:71`)는 단일 노드라 Dioxus 0.7.9가 키를 비교하지 않는다(`dioxus-core-0.7.9/src/diff/node.rs:15–43`; 키는 목록 diff `diff/iterator.rs`에서만). 그래서 epoch을 올려도 아무것도 다시 마운트되지 않는다. 파싱된 `access_recheck`는 전역 최소 커서로 읽기를 다시 돌리지만, **파싱할 수 없는 프레임**(`notification`이 `None`)과 **닫힌 연결**(오류 처리기)은 epoch만 올리므로 아무 일도 일어나지 않는다. 문서 여덟 곳은 "재마운트된다"고 적고 있다. (4) **12.2 비구조 중복:** e2e 스펙에 같은 helper와 같은 문장 상수의 사본이 남아 있다(Design Notes "정리 재고" 표).

**Approach:** 네 묶음을 각각 독립적으로 검증할 수 있는 배치로 나눈다: R1 O2, R2 재설정, R3 e2e 중복, R4 AD-8, R5 문서. 동작 변경은 세 가족(AD-8 id, O2 복구, 재설정)뿐이고, 모두 회귀 시험과 가드 제거 증거를 함께 둔다. (1) 작업 공간 기록의 모든 DOM 이름은 `form::record_anchor(kind, id)`(종류 + id 끝 12자리 hex, 12.9 이후 S-03·S-04·S-07·전문가 요청이 쓰는 같은 가명)로 만든다. 접두사는 지금 그대로 둔다(`claim-`·`objection-`·`invariant-`·`material-`·`relation-…`). 서버 attention 앵커 `claim-{uuid}`는 12.22 (g)처럼 web의 `topic_links::record_link_anchor`가 가명으로 바꿔 그린다. 선택지 값은 12.18 `client_relay_forms::evidence_value`처럼 가명이고, 초안(메모리)은 지금처럼 id를 쥔다. e2e는 이미 있는 `recordAnchor`로 따라가며, UUID 허용 목록은 사안 id와 원본 내려받기 주소만 남도록 좁힌다(S1·S2). (2) `topic_frame::Recovery`·`use_recovery`·`use_recovery_runs`를 crate에 열고, 사안·작업 공간 읽기를 패널 읽기와 같은 "변경·거절당 한 번" 의미로 잇는다. (3) 재마운트 대신 **재설정 = 모든 보호 읽기의 다시 읽기**로 정한다(USER-DECISION 2). 재설정 세대를 `live_updates::use_minimum`의 결과에 넣어, live 변경을 따르는 모든 읽기가 컴파일 수준에서 재설정도 따르게 한다. 거절(코드, `unauthenticated` 포함)은 지금의 래치·`ReadState`가 보호 상태(초안 포함)를 지우고, 일시 실패는 마지막 허가된 보기와 초안·결과 불명 요청을 남긴다. 죽은 `key: "{epoch}"`를 지우고 문서를 실제 동작에 맞춘다. (4) e2e 사본은 바이트가 같은 것만 `support.ts`의 기존 helper로 합친다.

## Boundaries & Constraints

**Always:**

- **동작 변경은 세 가족뿐이다.** AD-8 id(R4), O2 복구(R1), 재설정 다시 읽기(R2)만 동작을 바꾼다. 셋 모두 web 단위·SSR 회귀 시험을 두고, 가드 하나씩 지워 실패를 관찰한 증거를 Implementation Notes에 남긴다. 나머지 배치(R3·R5)는 동작을 바꾸지 않는다. e2e 시험 수·단언 강도·대기 강도가 그대로이고, 바뀌는 것은 정의 위치뿐이다.
- **AD-8 규칙.** 기록 UUID는 DOM 어디에도 없다. 대상은 `id`, `href` 조각, `aria-labelledby`·`aria-describedby`·`aria-controls`·`for`, `option` 값, `data-*`이다. 기록은 `record_anchor(kind, &id)`로 이름 짓는다. 파생 id는 가명 뒤에 지금 접미사를 그대로 붙인다(`{anchor}-title`, `-versions`, `-client-statement-changed` …). 예외는 이름으로 적힌 둘뿐이다: 사안 id(경로·`data-topic-id`), 그리고 S2 (a)이면 자료 원본 내려받기 경로 `materials::original_href`(`/api/topics/{t}/materials/{m}/original`, 서버 라우트). 착지(`form::Landing::element_id`), 세부 요청(`topic_frame::DetailRequest`), 링크(`TopicLink`·`InAppLink`·`AnchorScope::href`), 부분 관점 링크(`ai_output.rs:74–77`)는 모두 같은 함수로 같은 가명을 만든다. 접두사 기반 경로 판정(`topic_links::anchor_area`, `topic_areas.rs:46`, `machine_text::JS_REVEAL_SCRIPT`의 `claim-`/`objection-`)은 접두사가 그대로라 바뀌지 않는다.
- **선택지 값.** 화면 값은 가명이고, 값 → id 대응은 그 폼이 받은 제시 목록 안에서만 한다. 초안 메모리·보내는 command·서버 필드 연결(`SERVER_FIELD_ERRORS`)은 바이트까지 그대로다. 사라진 기록은 지금처럼 맞는 선택지가 없을 뿐이다(새 문장 없음).
- **O2 의미.** 사안·작업 공간 읽기는 패널 읽기와 같은 `use_recovery_runs` 규칙을 따른다: 건강한 프레임에서는 자기 kind가 아닌 변경으로 다시 읽지 않는다. 한 변경은 프레임이 거절되지 않았을 때 최대 한 번, 그 변경보다 오래된 거절이 있는 동안 최대 한 번 더 복구 실행을 시작한다. 같은 변경과 같은 거절로는 그 이상 시작하지 않는다.
- **재설정 의미(USER-DECISION 2 (b)).** epoch이 오를 때마다(파싱된 `access_recheck`·`unknown`, 파싱할 수 없는 프레임, 닫힌 연결) `use_minimum`을 따르는 모든 읽기(확인(HEAD) 호출 열넷: Design Notes)가 한 번 다시 돈다. 결과는 지금 규칙을 따른다: 코드 거절은 래치·`ReadState`가 지우고, 일시 실패는 마지막 보기 + `Not current…`, 성공은 그대로. 프레임 소유 상태(초안·여닫음·결과 불명 요청·선택)는 거절될 때만 지워진다(12.6 규칙). `HandoffCommands`(앱 레이아웃 소유)와 `WorkModeState`(`App`)는 그대로다.
- **e2e 규약.** 영어 고정. 이동·스캔은 `support.ts` helper로만 한다. 시간 대기 없음(상한 있는 `expect`만). 단언 약화 없음. UUID 허용 목록은 **좁히기만** 한다. 허용을 지운 자리에는 심은 UUID 양성 대조를 둔다(`assistance-panel.spec.ts:499`의 형태). 정적 등록 수는 **249 tests / 81 files / `existing` 80** 그대로다(Design Notes "수치").
- **배치 순서.** R1 → R2 → R3 → R4 → R5. 배치마다 그 배치의 Verification 명령이 통과해야 다음으로 간다. R4는 S1 (a)·S2 (a)(사용자 결정 2026-11-21)대로 한다.

**Never:** domain·application·adapters·wire·server·kernel·cli 제품 코드 변경(서버 attention 앵커·원본 라우트·wire 필드 그대로). 새 사용자 문장·카탈로그 키(필요하면 STOP B5). 새 DOM id 체계를 위한 위치 번호(목록 순서는 live update로 바뀐다). 기록 UUID를 남기는 새 예외(S2 밖). 재설정 때 앱 전체 재마운트(USER-DECISION 2 (a)를 고르지 않는 한). `#[allow]` 추가. `serde_json::Value`. 시험 삭제·약화(정확 문장을 부분 일치로 바꾸기, 허용 목록 넓히기, 대기 프리셋을 더 약한 것으로 합치기). 12.2 (b) 대기 프리셋 통합, 12.2 (c) `support.ts` 분리, 12.21 (f)·12.19 (a) `WorkbenchForms` 정리, `machine_text.rs`의 서버 문장 비교를 코드로 바꾸기(epic-locale-completion), 12.12 남김(상수 경유 우회, CI에 없는 여섯 단계, 예산·같은 이름 행동 보고)은 이 엔트리 밖이다(USER-DECISION 1). `e2e/check-helpers.mjs`, `experience-report.mjs`, `compose-e2e.sh`, `.github/workflows`, `xtask/src/experience.rs`의 규칙·범위 변경도 하지 않는다.

## I/O & Edge-Case Matrix

| 상황 | 입력 / 상태 | 결과 | 오류 처리 |
|---|---|---|---|
| 근거 화면 기록 | 주장 C·이의 O·불변식 I·자료 M·관계 C→D가 있는 사안 | `li#claim-{tail(C)}`, `article#objection-{tail(O)}`, `li#invariant-{tail(I)}`, `article#material-{tail(M)}`(+ `-title`·`-open`·`-content`·`-versions`·`-version-{n}`·`-permission`·`-claims-heading`·`-import`), 공유 버튼 `share-material-{tail(M)}`, 관계 행 `relation-{kind}-{tail(C)}-{tail(D)}`, `claim-history-{tail(C)}`, `objections-heading-{tail(C)}`. SSR HTML에 C·O·I·M·D의 UUID가 없다 | 중복 id·없는 참조는 a11y 스캐너 A1·A2가 잡는다 |
| 폼 기반 id | 주장 검토·이의 제기/유지/해결·불변식 수정·자료 개정/철회 폼을 연다 | 기반 `review-claim-{tail}`·`raise-objection-{tail}`·`maintain-objection-{tail}`·`resolve-objection-{tail}`·`revise-invariant-{tail}`·`revise-material-{tail}`·`withdraw-material-{tail}`. 필드·상태 id는 기반 + 지금 접미사 | — |
| 선택지 값 | `Target cited evidence`, `From claim`/`To claim`, `Readable evidence` 체크 | 값·체크 id에 UUID가 없다(`material-{tail}-v{n}`, `claim-{tail}`). 고른 뒤 보내는 command·확인 결과·필드 오류 연결은 지금과 바이트가 같다 | 제시 목록에 없는 값은 고르지 않은 것과 같다(지금 의미) |
| 사안 안 링크 | 이해·결정의 전제 링크, 개요 요약 `View claim`, 공식 보기 열린 점, 영향 행 `Open claim`·원인 자료, 고객 중계 `Open claim`, 부분 관점 링크 | href 조각이 도착지 가명과 같다. 클릭하면 지금처럼 같은 기록에 착지한다(포커스·탐색 보기 켜기) | — |
| 서버 attention 앵커 | 서버 `links[].anchor = "claim-{uuid}"`(wire 그대로) | 그려지는 href는 `…#claim-{tail}`. 전문가 요청 두 앵커는 12.22 (g) 그대로다. UUID가 아닌 꼬리(`claim-c1`)는 그대로 둔다 | — |
| 착지 | 주장 기록·검토, 이의 제기·해결, 불변식 제안·수정, 자료 등록·철회·보고 확인 | 포커스가 `#claim-{tail}` 등 가명 요소로 간다(`Landing::element_id`와 그리기가 같은 함수) | — |
| 원본 내려받기 | 원본이 있는 자료의 `Open the original` | (S2 (a)) href가 `/api/topics/{t}/materials/{m}/original…` 그대로다. e2e는 그 정확한 주소만 면제한다 | (S2 (b)를 고르면 STOP — 서버 라우트 변경은 Never) |
| 경험 게이트 UUID 스캔 | `experience-gate.spec.ts` 주 흐름·나머지 영역·전화 폭 | `identifiersStayScoped`가 `[topic]`과 원본 주소 면제만 허용한다(지금은 `claims.material·p·q·u·objection·changed`). 면제를 지우면 실패하는 양성 대조가 있다 | 남은 UUID가 다른 곳에서 나오면 R4 미완 |
| O2 — 늦은 패널 거절 | 사안·작업 공간 읽기가 시작됨. 제거로 패널 읽기의 거절 응답이 오는 중. 재승인 `Topic` 알림(두 읽기는 자기 kind로 다시 돌아 성공). 그 뒤 늦은 거절이 래치를 건다 | 사안·작업 공간 읽기가 정확히 한 번 더 돌고 모든 시작된 읽기가 성공하면 거절이 풀린다. 같은 변경으로는 더 돌지 않는다 | — |
| O2 — 건강한 프레임 | 거절 없음, `Topic` 알림 | 두 읽기는 자기 kind로 한 번 돈다(지금과 같은 수). 복구 실행은 더해지지 않는다 | 수가 늘면 STOP B4 |
| O2 — 다시 거절 | 복구 실행이 또 거절된다 | 래치가 남고, 같은 변경으로는 더 돌지 않는다. 다음 `Topic` 변경이 다시 한 번 연다 | — |
| 재설정 — 파싱 불가 프레임 | e2e `reconnect(page)`(데이터 `"access recheck"`) | 프레임의 시작된 읽기·홈 목록·nav 목록이 한 번씩 다시 돈다. 결과 불명 내보내기·전달 요청과 폼 초안은 그대로다 | — |
| 재설정 — 닫힌 연결 | 세션이 끝나 `EventSource`가 `CLOSED` | 다시 도는 사안 읽기가 `unauthenticated`로 코드 거절 → 래치가 보호 화면·초안을 지운다. nav 목록 실패 → 사안 이름 없음 | 코드 없는 실패로 보호 내용이 남는 읽기는 STOP B6 |
| 재설정 — 접근 유지 | 공유 중지 수신자(구성원 그대로)가 `access_recheck`를 받는다 | 읽기가 다시 돌아 중지된 자료만 사라진다. 초안·여닫음·선택은 그대로다 | — |
| 재설정 — 건강 | 재설정 뒤 모든 읽기 성공 | 화면은 같고 `View refreshed.`만 지금 규칙대로(최소 커서가 있을 때) 알린다 | — |
| 가명 충돌 | 한 읽기의 같은 종류 두 기록이 끝 12자리 hex가 같다(확률 ~2⁻⁴⁸) | a11y A1 중복 id가 시험에서 드러난다 | 제품 데이터에서 관찰되면 STOP B2 |
| e2e 중복 합치기 | 사본과 support helper가 바이트·대기·fixture 데이터까지 같다 | 사본을 지우고 support helper를 쓴다. 시험 수·이름·단언 그대로다 | 하나라도 다르면 합치지 않고 R3 표에 이유를 적는다 |

</intent-contract>

## Code Map

- **R1 O2.** `crates/web/src/topic_frame.rs`(확인(HEAD) 5032줄): `FrameRead` :113(13종, `Topic`·`Workbench` 포함), `FrameLatch` :157·`refuse` :202·`in_force` :213, `RECOVERY_KINDS` :442, `Recovery` :462·`RecoveryMarks` :475·`use_recovery` :487·`run_started` :497·`use_recovery_runs` :512(모두 비공개 → `pub(crate)`), `use_panel_read_while` :586(minimum 전환 패턴 :613–623), `use_impact_read_from` :698(주입 fetch 패턴). 시험: `Refuse` :1992·`hold_answers` :2042·`RefusalHarness` :2072·`refuse_with` :2783·`recovery_dom` :4629·`notify_topic` :4663, `a_topic_change_reads_a_failed_summary_or_policy_read_again` :4397, `a_topic_change_lifts_a_refusal_through_every_started_read` :4676, `a_refusal_that_lands_after_the_admission_lifts_by_one_recovery_run` :4736. `crates/web/src/routes.rs`: `TopicFrame` :1623, `TopicScope` :1641, `FrameTopic` :1680(사안 읽기 resource :1700–1721, kinds Topic·AiSession·Share :1688). `crates/web/src/workbench.rs`: `WORKBENCH_KINDS` :242(Topic 포함), `use_workbench_read` :274(resource :287–325).
- **R2 재설정.** `crates/web/src/live_updates.rs`: `LiveState` :8(`#[cfg(feature = "web")] epoch` :10–11), `use_minimum` :34, `classify_notification` :116, 재설정 :152–157(`live.epoch += 1`, `notification.set(parsed)` — 파싱 불가면 `None`), 닫힌 연결 :166–171. `use_minimum` 호출(확인(HEAD) 14): `attention.rs:1010`, `expert_records.rs:764·1005`, `home.rs:154`, `materials.rs:514`, `official.rs:189`, `routes.rs:1688`, `sharing_preview.rs:788·1100·1237`, `topic_frame.rs:489·605`, `workbench.rs:283`, `workspace_nav.rs:171`. `crates/web/src/app_shell.rs`: 모듈 doc :7–9, `AppLayout` :52(`epoch` :56, `ShellFrame { key: "{epoch}" … }` :71), `ShellFrame` doc :83·:108·:111. `LiveState` 시험 생성자의 `#[cfg(feature = "web")] epoch`: `attention.rs:3442`, `breadth_depth.rs:696`, `key_questions.rs:671`, `locale_ssr_tests.rs:151`, `materials.rs:930·1480·1559`, `overview.rs:488`, `private_facilitator.rs:745·832`, `handoff_forms/tests.rs:283`(+ 빌드 때 `git grep -n "epoch: Signal::new" crates/web/src`로 전부). "재마운트" 문서: `app_shell.rs:7–9·64·83·108·111`, `live_updates.rs:154–155`, `attention.rs:15`, `context_header.rs:55`, `artifacts/handoff.rs:8`, `artifacts/handoff/attempt.rs:14`, `handoff_forms.rs:20`, `CONVENTIONS.md:239`, `e2e/support.ts:4962`(`reconnect` doc), `e2e/handoff-delivery.spec.ts:232`, `e2e/artifact-area.spec.ts:521`.
- **R3 e2e 중복.** `e2e/support.ts`(5395줄): `shownTopicVersion` :37, `workbench` :1830, `register` :1836, `ask` :1868, `topicVersion` :2360, `openMembersFixture` :4567, `seedMembersTopic` :4588, `signInMembers` :4600. 사본 좌표는 Design Notes "정리 재고 — 12.2".
- **R4 AD-8 web.** `form.rs`: `record_anchor` :501(plan-only `record_tail(id)`를 옆에 두고 `record_anchor`가 이를 쓴다), `Landing::element_id` :583–592. `topic_links.rs`: `anchor_area` :24(그대로), `record_href` :142, `record_link_anchor` :254(+ `claim-{uuid}` → `record_anchor("claim", …)`), 시험 `record_link_anchor_rewrites_only_the_two_expert_anchors` :638. 그리기·참조(확인(HEAD)): `claim_record.rs:103·132·182·226·244·285·287·353`, `workbench.rs:73·536·540·547·573·612·613·618·626·645`, `workbench::relation_anchor` :852, `materials.rs:449·616·620·621·758·760·780·788·798·803·815·819·826·855·888`(`original_href` :148 — S2), `routes.rs:1938`(공유 `focus_return`), `ai_output.rs:74–77`, `agreement.rs:1079`, `official.rs:340·361`, `context_summary.rs:64`, `impact_review.rs:821·967`, `client_relay_area.rs:995`, `claim_form.rs:363`, `objection_forms.rs:95·102·258·442·812`, `review_form.rs:410`, `topic_forms.rs:577`, `material_forms.rs:1874·1953`, `relation_form.rs:65·252`. 그대로(기록 UUID 아님): `concept_forms.rs:1653`(`handle: u64`), `relation_list.rs:914`(번호), `assistant_forms.rs:866`(위치), `home.rs:56`(사안 id). SSR 가드: `a11y_shell_keyflow_tests.rs` `topic_screen_reads` :1317·`assert_topic_screen` :1504(열 화면 시험 :1567–1629).
- **R4 AD-8 e2e.** `support.ts` `recordAnchor` :1227(종류 합집합에 `claim`·`objection`·`invariant`·`share-material`·`relation-*`·폼 기반 종류를 더함), `WORKBENCH_FORMS` 착지 :1234–, `onlyIds` :3232, `onlyTopicAndLinks` :3252. `(claim|objection|invariant|material|…)-${` 선택자·href·앵커: **39 files / 291 lines**(확인(HEAD) `git grep -cE`; 그중 `impact-claim-${claim.handle}`처럼 번호인 거짓 일치는 그대로 둔다). UUID 값 `selectOption`: `objection-ai.spec.ts:168`, `objection.spec.ts:274`, `s07-reasons.spec.ts:60`, `partial-perspective.spec.ts:86·88·124·126`. 허용 목록: `experience-gate.spec.ts:55–56·131·161·165·187·211·226`, `impact-area.spec.ts:189–196·411`, `attention-surfaces.spec.ts:146·152–159·236·270·292`, `client-relay-settings.spec.ts:158`.
- **R5 문서.** `CONVENTIONS.md` :239(재설정), :278–290(TopicScope 문단, 일반화 시), 새 AD-8 한 문단("record ids never in the DOM", 예외 둘); `README.md` :1242(수치 그대로 확인), :1300·:1317, :2701, :3170–3172(화면이 지니는 id 문장); `deferred-work.md` 새 13 절과 해소 표시(12.5 :460 `impact.rs:499`, 12.9 (h), 12.16 (i), 12.20 (f), 12.2 (a)).

## Tasks & Acceptance

**Execution:**

- [ ] **R1 O2 복구** `topic_frame.rs`(`Recovery`·`use_recovery`·`use_recovery_runs`·`Recovery::run_started`를 `pub(crate)`로), `routes.rs` `FrameTopic`(사안 읽기를 plan-only `topic_frame::use_topic_read_from(id, triggers, latch, fetch)`로 꺼내 `use_recovery` + `use_recovery_runs(recovery, Some(minimum), None, latch, resource, topic_read_refusal)`에 잇고, 복구 실행이면 minimum을 `recovery.change`로 바꾼다 — `use_panel_read_while` :613–623과 같은 방식), `workbench.rs`(같은 방식으로 plan-only `use_workbench_read_from(…, fetch)`; `burst_woke` 디바운스·`selected_objection` 정리·`detail_request` 흐름은 그대로), 시험: Design Notes "시험 R1". -- 늦은 거절 뒤에도 두 프레임 읽기가 한 번 복구되어 거절이 풀리게 한다.
  - 받아들임: `cargo test -p ideapot-web --features server --lib -- topic_frame routes workbench topic_screen` 통과; 새 시험 둘과 확장 표가 통과; 가드 R1-a·R1-b(Verification)가 실패를 보인다.
- [ ] **R2 재설정 = 다시 읽기** `live_updates.rs`(`LiveState.epoch`의 cfg 제거; `use_minimum`이 커서와 재설정 세대를 함께 내는 plan-only `Minimum { cursor: Option<String>, reset: u64 }` 메모를 돌려준다), 호출 14곳(커서만 쓰던 곳은 `.cursor`; `Recovery.change`는 커서만 보는 파생 메모로 두어 재설정이 복구 실행을 만들지 않게 한다), `app_shell.rs`(`key: "{epoch}"` 삭제와 doc 고침), 시험 생성자의 `#[cfg(feature = "web")] epoch` 제거, "재마운트" 문서·주석 고침(Code Map R2 목록). 시험: Design Notes "시험 R2". -- 파싱할 수 없는 프레임과 닫힌 연결이 아무 일도 하지 않는 구멍을 막고, 문서를 실제 동작에 맞춘다.
  - 받아들임: `cargo test -p ideapot-web --features server --lib` 통과; `cargo check`·`clippy -p ideapot-web --features web --target wasm32-unknown-unknown -D warnings` 통과; `git grep -n 'key: "{epoch}"' -- crates/web/src` 0줄; `git grep -n -A1 '#\[cfg(feature = "web")\]' -- crates/web/src | grep -c epoch` 0(확인(HEAD) 24); 가드 R2-a·R2-b 실패 관찰.
- [ ] **R3 e2e 비구조 중복** `e2e/*.spec.ts`의 사본(Design Notes "정리 재고 — 12.2" 표)과 `e2e/support.ts`. 규칙: 사본과 support의 본문·대기·fixture 바이트가 같으면 사본을 지우고 support를 import한다. 인자만 다르면(예: `--as handles[0]`) support helper를 그 인자로 부른다. 다르면 남기고 표에 이유를 적는다. 문장 상수는 USER-DECISION 8대로 합친다. -- 12.2 (a)의 남은 사본을 정리한다.
  - 받아들임: `npm --prefix e2e run check:helpers`·`check:helpers:self-test` 통과; 전체 dummy env `playwright test --list`가 `Total: 249 tests in 81 files`(이름 목록이 R3 전과 같음: `--list` 출력 diff 0); 바꾼 스펙의 `tsc` 0; R3 표에 사본마다 "합침/남김(이유)".
- [ ] **R4 AD-8 기록 가명** web(Code Map R4 그리기·참조 전부, `record_link_anchor` 확장, 선택지 값 가명과 제시 목록 대응, `Landing::element_id`, `DetailRequest` 생성), SSR 가드(`assert_topic_screen`에 기록 UUID 부재 + 심은 UUID 양성 대조), e2e(`recordAnchor` 확장, 선택자·href·`selectOption` 이전, 허용 목록 좁히기 + 양성 대조), `topic_links.rs` 시험 갱신. 첫 작업: Verification "찾기 R4"를 돌려 Code Map 목록과 차이를 Notes에 적는다. -- 기록 id를 DOM에서 없애고 12.9 (h)·12.16 (i)·12.20 (f)를 닫는다.
  - 받아들임: 아래 Acceptance Criteria 1–3, `cargo test -p ideapot-web --features server --lib` 통과, `cargo xtask experience-check` 0 violations, "찾기 R4" 0줄, 가드 R4-a–R4-e 실패 관찰.
- [ ] **R5 문서·남김** `CONVENTIONS.md`, `README.md`(Code Map R5), `deferred-work.md`(새 "Deferred from: epic-experience-conformance 13 refactor sweep" 절: 해소·남김·이유; 해소 표시). -- 문서를 새 상태에 맞춘다.
  - 받아들임: 문서 grep(Verification "찾기 R5") 결과가 기대와 같다.
- [ ] 각 배치 — Implementation Notes(한국어)에 바꾼 파일, HEAD `05edd71` 이름과 다른 점, 계획 밖 결정을 적는다.

**Acceptance Criteria:**

- Given 주장·이의·불변식·관계·자료가 있는 사안, when 근거·이해·결정·개요·영향·고객 중계 화면을 SSR로 그리거나 브라우저에서 열면, then 페이지 HTML·접근성 트리·제목에 사안 id와 (S2 (a)이면) 원본 내려받기 경로 밖의 UUID가 없다. 모든 기록 링크는 지금처럼 같은 기록에 착지한다.
- Given 서버 attention 항목 `Open your claim`(`anchor: claim-{uuid}`), when 홈·개요·영향에서 링크를 따르면, then href는 `…/evidence#claim-{tail}`이고 근거 화면의 그 주장으로 포커스가 간다.
- Given e2e 허용 목록을 좁힌 스펙, when 허용을 하나 되돌리거나 UUID 하나를 화면에 심으면, then 그 스펙의 양성 대조가 실패한다.
- Given 사안·작업 공간 읽기가 시작된 프레임에서 재승인 `Topic` 알림이 늦은 패널 거절보다 먼저 오면, when 그 거절이 래치를 걸면, then 두 읽기가 한 번씩 더 돌아 거절이 풀린다. 같은 변경은 더 돌리지 않는다.
- Given 열린 폼 초안과 결과 불명 내보내기가 있는 프레임, when 파싱할 수 없는 live 프레임이 오면, then 보호 읽기가 다시 돌고 초안·결과 불명 요청이 남는다. when 세션이 끝나 연결이 닫히면, then 사안 읽기의 `unauthenticated` 거절이 보호 화면과 초안을 지운다.
- Given `cargo xtask verify`, fmt, clippy(PG·Turso·wasm), workspace test, `cargo xtask conformance`, 라이선스 헤더 검사, `cargo xtask experience-check`(+`--self-test`), when 실행하면, then 모두 통과하고 경고가 0이다. Given PG·Turso compose e2e(`e2e/compose-e2e.sh pg`, `turso`), when 전체를 돌리면, then 스택마다 249 passed다.

## Implementation Notes

## Plan Change Log

- 2026-11-21 계획 결정: 사용자 STOP S1 (a) — 앵커·href·e2e 허용 목록을 함께 가명으로 바꾼다. 12.16 Q4 예외는 해소로 닫히고, href는 바뀐 앵커를 따른다(12.20 (f) attention 근거 앵커 href와 12.18 고객 중계 `Open claim` href 포함).
- 2026-11-21 계획 결정: 사용자 STOP S2 (a)(기본값) — 원본 내려받기 href(`materials::original_href`)는 이름 있는 예외로 남고, e2e는 그 정확한 href만 면제한다.
- 2026-11-21 계획 결정: 사용자 — R4(AD-8)는 이 엔트리에 남고 순서는 R1 → R2 → R3 → R4 → R5(USER-DECISION 5 그대로, 13b 분리 안 함).
- 2026-11-21 계획 결정: 사용자 — 중복 문장 상수 합치기 범위는 기본 16개(3개 이상 파일의 13개 + support 사본 3개; USER-DECISION 8 그대로, 67개 전부 아님). 상태를 `ready-for-dev`로 바꿨다. 위험 `medium`·`oversized` 경고는 유지한다.

## Review Triage Log

## Design Notes

**정리 재고(티켓 13의 범위 결정, 확인(HEAD) `05edd71`).** deferred-work·plan·리뷰가 13 후보로 적은 항목 전부와 처리다.

| 출처 | 항목 | 확인(HEAD) | 처리 |
|---|---|---|---|
| deferred 12.9 (h) :532, 12.16 (i) :568(Q4), 12.20 (f) :577 | 작업 공간 기록 UUID id·href, 서버 근거 앵커 href | 그대로(Code Map R4) | **R4**(S1·S2) |
| 12.18 plan :414(O2) | 사안·작업 공간 읽기 복구 없음 | 그대로(`routes.rs:1700–1721`, `workbench.rs:287–325`는 `use_recovery_runs` 없음) | **R1** |
| 12.11 plan :386, 12.17 plan :425 | `ShellFrame { key: "{epoch}" }` 단일 노드 | 그대로(`app_shell.rs:71`), dioxus-core 0.7.9 diff가 키를 비교하지 않음 확인 | **R2**(USER-DECISION 2) |
| deferred 12.2 (a) :440 | `ask`·`topicVersion`·CLI `seed`/`workbench`/`register`·문장 상수·`open(browser,label)` 3벌·`signInAll` | 아래 표(수치 갱신) | **R3**(같은 것만) |
| deferred 12.2 (b) | 대기 변형 프리셋 11·`ready*` V1–V7 통합 | 그대로 | 남김(합치면 대기 강도가 바뀜 — Never) |
| deferred 12.2 (c) | `support.ts` 분리 | 5395줄 | 남김(USER-DECISION 1) |
| deferred 12.2 (d) | R-rule 추가(`[data-reflected-cursor] > p`, id 선택자, `toHaveURL`) | 그대로 | 남김(R4가 id 선택자를 늘리므로 이번에 금지 규칙 불가) |
| deferred 12.5 :460 | `impact.rs:499` 거절 전 본문 링크 | **이미 해소**: `impact.rs`는 124줄이고 `rsx!`가 없다(12.16이 프레임으로 옮김), 줄에 표시만 없음 | R5 해소 표시만 |
| deferred 12.21 (f) :497, 12.19 (a) :605 | `WorkbenchForms` 사라진 대상 항목 | 그대로(`topic_frame.rs:1407`) | 남김(관찰된 필요 없음, 동작 변경) |
| deferred 12.12 절 :613–622 | 상수 경유 우회, CI에 없는 여섯 단계, 예산·같은 이름 행동 보고 | 13 표시 없음 | 남김(소유: 사용자·엔트리 14) |
| 12.10 | deferred 절 없음; plan 남김 (d)는 12.19가 해소 | — | 없음 |

**정리 재고 — 12.2(R3 입력, 확인(HEAD)).**
- `ask` 스펙 사본 11: `ai-stale.spec.ts:193`, `answer-reuse.spec.ts:320`, `attention-list.spec.ts:436`(support `ask` 별칭 감싸기), `breadth-depth.spec.ts:311`, `expert-request.spec.ts:369`, `expert-response.spec.ts:438`(감싸기), `facilitation-mode.spec.ts:387`, `invariant-impact.spec.ts:268`, `objection-ai.spec.ts:173`, `objection.spec.ts:296`, `partial-perspective.spec.ts:267`; 이름 다른 사본 `access-boundary.spec.ts:134 askPrivately`; support `ask` :1868. 본문의 대기가 서로 다르다(응답 대기 유무·빈 입력·답 보임·남은 수). 그래서 support와 대기가 같은 것만 합친다. 감싸기 둘은 support `ask<Session>` 직접 호출로 바꾼다.
- `topicVersion` 사본 5: `invariant-impact.spec.ts:265`·`objection-ai.spec.ts:163`(결정 패널), `objection.spec.ts:267`·`private-revision.spec.ts:148`·`withdrawal.spec.ts:240`(각 `panel`). support `topicVersion` :2360은 **이해** 패널이라 이름이 같아도 다르다. 사본을 `shownTopicVersion(<그 패널>)` 직접 호출로 바꾼다(같은 동작).
- CLI `workbench` 사본 7: `ai-stale.spec.ts:178`, `answer-reuse.spec.ts:350`, `attention-list.spec.ts:405`, `live-updates.spec.ts:168`, `private-revision.spec.ts:145`, `stale.spec.ts:371`, `withdrawal.spec.ts:222`; 같은 호출의 `command`: `objection-ai.spec.ts:152`, `objection.spec.ts:251`. support `workbench(directory, topic, as, action)` :1830(`run` 경유, 같은 CLI 인자). 반환 모양이 다른 사본(`string` 대 `{target_id}`)은 호출자가 `.target_id`를 읽는다. `refuseWorkbench`(`spawnSync`, 실패 기대)는 다르므로 남긴다.
- `register` 사본 6: `ai-stale.spec.ts:183`, `breadth-depth.spec.ts:305`, `individualized-questions.spec.ts:532`, `live-updates.spec.ts:173`, `objection-ai.spec.ts:157`, `objection.spec.ts:256`. support `register` :1836은 `fence.md`·`# {title}`·`Topic members`로 고정이다. 본문·파일명·대상·원 위치가 사본마다 달라 **support의 고정 helper로는 같지 않다**. 남기거나 support에 인자형 plan-only `registerMaterial(directory, topic, as, material)`을 두고 사본이 같은 바이트를 넘기게 한다(USER-DECISION 8).
- CLI `seed` 지역 13(`ai-stale:167`, `artifact-prd:52`, `client-relay:412`, `concept-meanings:56`, `facilitation-mode:366`, `invariant-impact:198`, `objection-ai:142`, `objection:238`, `s07-reasons:113`, `scope-objection:633` 등)은 fixture 데이터가 스펙마다 다르다. 데이터가 같은 것만 합친다.
- 세 벌 `open`+`seed`+`signInAll`: `client-relay.spec.ts:395·412·421`(두 쪽), `concept-meanings.spec.ts:35·56·67`(세 쪽), `scope-objection.spec.ts:616·633·642`. support `openMembersFixture` :4567·`seedMembersTopic` :4588·`signInMembers` :4600은 세 쪽이고 제목·목적 문장이 고정이다. `concept-meanings`는 문장(`Concepts …`, `Record what each member means by the same term`)만 다르므로, support에 문장을 받는 인자를 더해 같은 바이트로 부르게 하거나 남긴다. 두 쪽인 `client-relay`는 남긴다.
- 문장 상수: 같은 리터럴(25자 넘음)이 2개 이상 파일에 정의된 것이 **67개(정의 161개)**다. 3개 이상 파일에 있는 것이 13개(`"Open dissent and unresolved points"` 6, `"Meaning corrected. Linked decision context changed."` 6, `consensusOn` 5, `answerKind` 5, `notCurrent` 4, `notRelated` 4, `unavailable` 4, `limit` 4, `prepareName/linkName` 3, `reconsiderationReason` 3, `noResponse` 3, `neverOffered` 3, `notConfirmed` 3)이다. 이미 support에 있는 것의 사본이 3개다(`client-relay-correction.spec.ts:68` `laterForm` = support :3641, `handoff-delivery.spec.ts:53` `notRecorded` = support :4997, `officialization.spec.ts:23` `notVerification` = support :2725 `officializeDescription`). 재고 명령: Verification "찾기 R3".

**AD-8 가명(R4).** `record_tail(id) = format!("{:012x}", id.as_u128() & 0xffff_ffff_ffff)`이고 `record_anchor(kind, id) = "{kind}-{tail}"`이다(지금 함수 그대로, tail만 꺼냄). 관계 행은 `relation-{kind}-{tail(from)}-{tail(to)}`이고, 부분 관점의 `Disputes` 링크도 같은 함수를 쓴다. 공유 버튼과 미리보기 `focus_return`은 `share-{record_anchor("material", id)}`이다(지금 모양 `share-material-…`이 남는다). 원본 `id`는 메모리(`key:`·초안·command)에만 있다. `key:`는 DOM에 나오지 않으므로 그대로 둔다. 서버 앵커 바꾸기는 `record_link_anchor` 한 함수에 `("claim-", "claim")`을 더한다. 꼬리가 UUID일 때만 바꾸고, 아니면 그대로다(`claim-c1`). 영향의 `screen: impact` 링크 등 다른 앵커는 번호 기반이라 바뀌지 않는다. e2e `recordAnchor`는 같은 식(`id.replace(/-/g,"").slice(-12)`)이다. support의 `WORKBENCH_FORMS` 착지(`claim-${result.target_id}` …)도 이 helper로 옮긴다.

```rust
// 그리기·착지·링크가 같은 이름을 만든다(예)
li { id: record_anchor("claim", &claim.claim_id), … }
Landing::Claim { id, .. } => record_anchor("claim", id),
TopicLink { anchor: record_anchor("material", &material.material_id), … }
```

**원본 내려받기(S2).** `materials::original_href`는 서버 라우트(`/api/topics/{t}/materials/{m}/original`)라 자료 UUID가 href에 남는다. 가명으로 바꾸려면 `server` 라우트가 가명을 풀어야 하고, 그것은 Never다. S2 (a)는 이 한 주소를 이름 있는 예외로 둔다. e2e는 `onlyTopicAndLinks(…, [그 정확한 href들])`로만 면제한다.

**O2 결선(R1).** 지금 두 읽기는 `latch.start_topic()`/`start_workbench()`·`*_done`만 쓴다. 바뀌는 것: (1) `use_recovery(&id)`를 얻는다. (2) resource 클로저가 `(recovery.runs)()`를 읽고, 바뀌었으면 minimum 대신 `recovery.change.peek()`를 쓰며 `recovery.run_started()`를 부른다. (3) `use_recovery_runs(recovery, Some(own_minimum), None, latch, resource, crate::refusal::topic_read_refusal)`. `own`이 `Some`이므로 `Topic`을 자기 kind로 따르는 이 두 읽기는 건강한 프레임에서 복구 실행을 만들지 않는다(`followed`). 늦은 거절이 `recovering` 표시를 남기면 "every started read runs once again"에 들어간다. 사안 읽기의 `session_revision`·`read_again`, 작업 공간 읽기의 `detail_request`·`workbench_revision`·디바운스는 그대로다.

**재설정(R2).** 지금: 파싱된 `access_recheck`·`unknown`(스키마 버전 다름 포함)은 `LiveState::minimum`이 전역으로 보고, 모든 `use_minimum` 읽기가 다시 돈다. 파싱할 수 없는 프레임은 `notification`을 `None`으로 두므로 `use_minimum`의 `retained`가 그대로이고, 아무 읽기도 돌지 않는다. 닫힌 연결은 epoch만 올리고 아무도 epoch을 읽지 않는다. 바뀌는 것: `use_minimum`의 메모가 `live.epoch`도 읽어 `Minimum { cursor, reset }`을 낸다. 그래서 메모를 따르는 resource는 재설정 때 같은 커서로 한 번 다시 돈다. 커서만 쓰는 비교(`burst_woke`, `Recovery.change`, `applied` 설정)는 `.cursor`를 본다. 반환형이 바뀌므로 호출 14곳은 컴파일러가 모두 짚는다. 새 읽기가 재설정을 빠뜨릴 수 없다. `TopicScope`(사안별 재마운트)와 `HandoffCommands`(사안 이동을 넘기는 결과 불명 요청)는 그대로 필요하다. 그 doc의 "access recheck remounts"만 "a move to another topic remounts"로 고친다. 시험 하네스의 `for epoch in [epoch]`(`handoff_forms/tests.rs:194–240`)는 사안 이동 재마운트를 흉내 내는 것으로 doc만 고친다.

**시험(web 단위·SSR; 가드 = 그 줄을 지우면 실패).**
- R1: `RefusalHarness`에 plan-only `use_topic_read_from`·`use_workbench_read_from`(stand-in fetch, `refusing`·`hold_answers`를 따름)을 더한다. `a_topic_change_lifts_a_refusal_through_every_started_read` 표에 `(Topic, true)`·`(Workbench, true)`를 더한다. 새 `a_late_refusal_after_the_admission_reads_the_topic_and_the_workbench_again_once`(plan-only): 늦은 패널 거절 → 두 읽기 `started` +1씩, `in_force()` None, 같은 변경으로 더 없음. 새 `a_healthy_topic_change_starts_no_recovery_run_of_the_topic_or_workbench_read`(plan-only): 건강한 `Topic` 알림 → 두 읽기 +1(자기 kind)만.
- R2: `live_updates` 시험 `a_reset_changes_the_minimum_without_a_notification`(plan-only; epoch +1 → `reset`이 바뀌고 `cursor`는 같음, 파싱 불가 프레임 `classify_notification(None)`과 같은 처리). `topic_frame` 시험 `a_reset_reads_every_started_read_again_once`(plan-only; `recovery_dom` 하네스, epoch +1 → 시작된 읽기 각 +1, 시작 안 된 읽기 0). `a_reset_that_meets_unauthenticated_clears_the_frame`(plan-only; 다시 돈 사안 읽기가 `topic_refused("unauthenticated")` → 래치·보호 내용 없음). `a_reset_keeps_drafts_and_unknown_requests_while_reads_succeed`(plan-only; `topic_screen_tests.rs` 하네스, 주장 초안·결과 불명 상태가 재설정 뒤 그대로).
- R4: `assert_topic_screen`(`a11y_shell_keyflow_tests.rs:1504`)에 "`topic_screen_reads()`의 모든 기록 UUID가 HTML에 없음(원본 href 제외)"을 더한다. 시험 맨 앞에 심은 UUID 양성 대조 한 줄을 둔다. `form.rs` 시험 `workbench_landings_use_record_anchors`(plan-only; `assistant_landings_use_record_anchors` :5329 형태). `topic_links` 시험은 `record_link_anchor_rewrites_the_expert_and_claim_anchors`로 바꾼다(`claim-{uuid}` 양성 + 지금 음성 목록 유지). 선택지 시험: `objection_forms`의 토큰 왕복 시험 :1592을 "화면 값 ↔ 제시 목록 ↔ command 바이트" 왕복으로 바꾸고, `relation_form` :437의 `<option value="{uuid}">` 단언을 가명 단언 + UUID 부재로 바꾼다(강화).

**e2e(R4, 강화만).** 선택자 `#claim-${id}` → `#${recordAnchor("claim", id)}`(다른 종류도 같은 방식). `toHaveAttribute("href", …#claim-${id})` → 가명 href. `selectOption(`${material}:1`)` → 가명 값. `partial-perspective`의 주장 UUID 값도 같다. 허용 목록: `experience-gate.spec.ts`의 `identifiersStayScoped(page, unique, topic, records)` → `onlyTopicAndLinks(await surfacesOf(page), unique, topic, originalHrefs)`. 면제 없이 던지는 양성 대조와 심은 UUID 양성 대조를 둔다. `impact-area.spec.ts:189–196`, `attention-surfaces.spec.ts:152–159`의 "그 링크를 면제하지 않으면 던진다" 대조는 면제할 링크가 사라지므로, 같은 자리에서 "그 href가 가명이고 UUID가 없다" 단언 + 심은 UUID 양성 대조로 바꾼다(공허하지 않음). `client-relay-settings.spec.ts:158`은 `onlyIds(…, [topic])`로 바꾼다. 서버 wire 단언(`item.links` = `claim-${claim}`)은 서버가 그대로이므로 바꾸지 않는다.

**수치.** HEAD `05edd71`: README :1242 **81 spec files / 249 tests**, `existing` **80**(:1325), web lib **1227**, `experience-check` **0 violations / 2322 scoped items**(12.12 Auto Run Result), 카탈로그 마지막 index **2101**(`Msg::UtcSuffix`, `i18n.rs:9264`). 이 엔트리는 e2e 스펙·시험을 더하지 않는다: **249 + 0 = 249 tests, 81 + 0 = 81 files, `existing` 80**. R3는 정의만 옮기고 R4는 기존 시험 안에서 강화한다. 빌드 중 가드 스펙이 필요해지면(B3) +1 file / +n tests로 다시 계산해 README :1242·:1325와 `playwright.config.ts` `testMatch`를 함께 고친다. 새 카탈로그 키는 없다(필요하면 STOP B5, index 2102부터). web lib 수는 R1–R4 새 시험만큼 늘고, `experience-check` N은 새 함수만큼 바뀔 수 있다(Notes에 기록).

## Verification

메인 검증자가 배치 끝마다 실행한다. cargo는 한 번에 하나만, `CARGO_TARGET_DIR`은 환경 그대로 쓴다. 넓은 `cargo test -p ideapot-server`는 금지다.

**Commands:**
- R1: `cargo test -p ideapot-web --features server --lib -- topic_frame routes workbench topic_screen` — 통과(새 시험 이름이 `running` 목록에 있음); `cargo test -p ideapot-web --features server --lib` — 통과(수치를 Notes에).
- R2: `cargo test -p ideapot-web --features server --lib -- live_updates topic_frame topic_screen handoff` — 통과; `cargo test -p ideapot-web --features server --lib` — 통과; `cargo check -p ideapot-web --features web --target wasm32-unknown-unknown`, `cargo clippy -p ideapot-web --features web --target wasm32-unknown-unknown -- -D warnings` — 경고 0.
- R3: `npm --prefix e2e run check:helpers` 과 `check:helpers:self-test` — `0 violations in 81 spec files`, R1–R8; 12.2의 전체 dummy env `--list` — `Total: 249 tests in 81 files`, R3 전 출력과 diff 0; 바꾼 스펙 `tsc`(ES2024, `/tmp/tsenv` typeRoots, types node) — 오류 0.
- R4: `cargo test -p ideapot-web --features server --lib` — 통과; `cargo xtask experience-check` — `0 violations in N scoped items`; `--self-test` — 19 rules; `--list` 249/81; `check:helpers` 0/81; 바꾼 스펙 `tsc` 0.
- R5(전체 게이트): `cargo fmt --check`; `cargo clippy --workspace --all-targets --features ideapot-adapters/pg,ideapot-adapters/turso -- -D warnings`; wasm clippy; `cargo test --workspace`; `cargo xtask verify` — ALL GUARDS PASSED; `cargo xtask check-license-headers`; `cargo xtask conformance` — 통과; `npm --prefix e2e run report:self-test`; `e2e/compose-e2e.sh pg` 다음 `e2e/compose-e2e.sh turso` — 각각 `249 passed`.
- 찾기 R3(시작·끝): `git grep -nE '^(export )?(async )?function (ask|askPrivately|topicVersion|workbench|command|register|seed|open|signInAll)\b' -- e2e` — 끝에는 `support.ts`의 정의와 R3 표의 "남김" 줄만 남는다(시작 때 출력을 Notes에 붙인다).
- 찾기 R4(시작·끝; 확인(HEAD) 수치는 괄호): `git grep -nE '"[^"]*(claim|objection|invariant|material|claim-history|claim-history-content|invariant-history|objections-heading|review-claim|raise-objection|maintain-objection|resolve-objection|revise-invariant|revise-material|withdraw-material)-\{[a-z_.]*(_id|\.id)\}' -- crates/web/src ':!*tests.rs' ':!**/tests.rs' ':!crates/web/src/components'` — 0줄(32); `git grep -nE 'format!\("(claim|objection|invariant|material|share-material|claim-history|invariant-history|raise-objection|maintain-objection|resolve-objection|review-claim|revise-invariant|revise-material|withdraw-material)-\{' -- crates/web/src ':!*tests.rs' ':!**/tests.rs'` — 0줄(33; 인라인 시험 모듈의 줄도 R4가 같은 가명 단언으로 바꾼다); `git grep -nF '{id}-{material_id}' -- crates/web/src` — 0줄; `git grep -nE '(claim_id|material_id|objection_id|invariant_id)\.to_string\(\)' -- crates/web/src ':!*tests.rs'` — `materials.rs`의 서버 함수 인자(:537)만; `git grep -nE '#(claim|objection|invariant|material)-\$\{' -- e2e` — 0줄(225); `git grep -nF '${material}:1' -- e2e` — 0줄(3).
- 찾기 R5: `rg -n "epoch-keyed|access recheck remounts|protected area remounts" crates/web/src e2e CONVENTIONS.md` — 0줄.
- 가드 제거(하나씩 지우고 실패 관찰 뒤 복원, Notes에 시험·출력): **R1-a** `FrameTopic`의 `use_recovery_runs` 호출 제거 → 새 늦은 거절 시험 실패(`in_force` Some); **R1-b** `workbench.rs`에서 같은 제거 → 같은 시험 실패; **R1-c** `own`을 `None`으로 → 건강한 변경 시험 실패(+2). **R2-a** `use_minimum`에서 `epoch` 읽기 제거 → `a_reset_changes_the_minimum_without_a_notification`·`a_reset_reads_every_started_read_again_once` 실패; **R2-b** `Recovery.change`가 재설정을 따르게 → 재설정 시험의 run 수 불일치. **R4-a** `claim_record.rs` 주장 id를 UUID로 되돌림 → `assert_topic_screen` 근거·이해·결정 실패 + 착지 시험 실패; **R4-b** `record_link_anchor`의 `claim` 줄 제거 → `topic_links` 시험·attention href 시험 실패; **R4-c** `objection_forms` 화면 값을 UUID 토큰으로 되돌림 → 선택지 시험 실패; **R4-d** `materials.rs` 자료 id 하나를 UUID로 → SSR 가드 실패; **R4-e** e2e `experience-gate`의 원본 면제 대신 `[material]` 허용을 되돌림 → 정적 검토로 양성 대조가 공허하지 않음을 보인다(브라우저 실행은 메인 게이트).

**Manual checks:**
- PG compose 앱 1440×900에서 근거 화면 기록·주장 링크·attention `Open your claim`·영향 `Open claim`을 따라가며, 주소 표시줄 조각이 `#claim-{12hex}`이고 착지·포커스가 이전과 같은지 Notes에 적는다. 개발자 도구에서 live 연결을 끊었다 잇고(재연결 첫 프레임 `access_recheck`), 열린 초안이 남는지 본다.

## USER-DECISION DEFAULTS

**승인됨(사용자, 2026-11-21): 아래 1–9를 쓰인 그대로. 5는 한 엔트리·R1→R5, 8은 문장 상수 16개로 확정. 2는 쓰인 기본 (b).**

1. **범위 = R1 O2 + R2 재설정 + R3 같은 사본만 + R4 AD-8 + R5 문서.** 남김: 12.2 (b) 대기 프리셋 통합(합치면 대기 강도가 바뀌어 약화 위험), 12.2 (c) `support.ts` 분리(81 스펙의 import 변경, 깨끗한 전환에는 barrel 재export 금지), 12.2 (d) 새 R-rule, 12.21 (f)/12.19 (a) `WorkbenchForms` 정리(관찰된 필요 없음), 12.12 남김 전부(소유 사용자·엔트리 14), 서버 문장 비교의 코드화(epic-locale-completion). 대안: (c) 분리를 R3에 넣음.
2. **ShellFrame = (b) 재설정은 다시 읽기, 재마운트 없음(권장).** 근거: 서버는 SSE 재연결마다 첫 프레임으로 `access_recheck`를 보낸다(`e2e/support.ts:4927`, `live-updates.spec.ts`). 그래서 재마운트하면 네트워크가 끊길 때마다 모든 초안과 **결과 불명 요청**(12.8 "같은 제출로 확인")이 사라진다. 결과 불명은 바로 그런 끊김에서 생긴다. 12.6의 "확인된 거절만 보호 상태(초안 포함)를 지운다"와 12.17이 결과 불명 전달 요청만 앱 레이아웃으로 올린 설계도 재마운트를 전제하면 서로 맞지 않는다. (b)는 지금 e2e가 통과하는 실제 동작(파싱된 재확인 = 다시 읽기)을 지키고, 파싱 불가 프레임과 닫힌 연결 두 구멍을 막으며, 반환형 변경으로 모든 읽기가 컴파일 수준에서 따르게 한다. 대안: (a) 한 항목 키 루프로 `ShellFrame`을 실제 재마운트(문서 그대로; 중앙에서 확실히 닫힘; 대가는 재연결마다 초안·결과 불명 요청 손실 — 고르면 R2를 "`TopicScope` 형태로 감싸기 + 결과 불명 요청 손실 e2e 기대 갱신"으로 다시 계획); (c) 문서만 고치고 `key` 삭제(두 구멍이 남음).
3. **기록 가명 = `record_anchor(<지금 접두사>, id)`, 파생 id는 지금 접미사.** 자료는 `material-{tail}`, 공유 버튼은 `share-material-{tail}`, 관계는 두 꼬리, 선택지 값은 `{anchor}`/`{anchor}-v{n}`(12.18 선례)이다. 대안: 목록 위치 번호(live update로 바뀌어 착지·링크가 틀림), 서버가 매긴 번호(wire·application 변경 — Never).
4. **서버 attention 앵커는 web이 바꿔 그린다**(`record_link_anchor`, 12.22 (g) 선례). wire·application 앵커와 서버 단언은 그대로다. 대안: application 앵커를 가명으로(제품 크레이트 변경, epic-locale-completion과 겹침).
5. **순서 R1 → R2 → R3 → R4 → R5, 한 엔트리(사용자 확정 2026-11-21).** R1·R2는 작고 서로 독립이다. R3를 R4 앞에 두어 R4가 옮길 helper 사본을 줄인다. 대안(채택 안 함): R4(Rust 약 25파일 + e2e 39파일/291줄)를 별도 엔트리 13b로 떼어 R1–R3·R5만 13에서 닫음.
6. **e2e는 새 스펙 없이 기존 시험 안에서 강화한다**(249/81/80 그대로). 대안: `record-anchors.spec.ts` 하나(+1/+1–2)를 두어 모든 기록 종류의 착지·href를 한곳에서 단언(기존 스펙과 중복).
7. **위험 `medium`**(티켓 `low`에서 올림): 보호 상태의 수명(재설정)과 모든 근거 화면의 DOM 이름·e2e 선택자 약 300줄을 바꾼다.
8. **R3 합치기 기준(문장 상수 범위 사용자 확정 2026-11-21: 16개):** helper는 본문·대기·fixture 바이트가 같을 때만 합친다. 문장 상수는 3개 이상 파일에 같은 리터럴이 있는 13개 + support 사본 3개, 모두 16개를 support로 옮긴다. `register`·members fixture는 인자형으로 같은 바이트를 넘길 수 있을 때만 support에 인자를 더한다. 대안(채택 안 함): 2개 이상 파일의 67개 모두(정의 161 — 이름 충돌 정리 비용이 큼).
9. **문서:** CONVENTIONS에 AD-8 한 문단(예외 둘)과 재설정 문단(:239)을 쓰고, README는 화면이 지니는 id를 말한 줄만 고친다. 12.16 Q4·12.20 (f)·12.9 (h)는 deferred-work에서 해소로 표시한다.

## STOP 항목

**계획 단계: 닫힘(사용자 결정 2026-11-21, Plan Change Log).**

- **S1 — 12.16 Q4 예외를 다시 연다 → (a) 채택.** 도착지 앵커를 가명으로 바꾸면 Q4가 허용한 href(`…/evidence#claim-{uuid}`·`#material-{uuid}`)와 12.20 (f)·12.18 `Open claim` href도 함께 바뀐다(Q4 자체가 "앵커가 바뀌면 href와 허용 목록을 함께 바꾼다"고 적었다). **(a) 앵커·href·e2e 허용 목록을 함께 가명으로 바꾸고 Q4를 해소로 닫는다 — 채택**; (b) Q4를 유지한다: 링크 도착지가 아닌 이름(폼 기반, 이력·제목 id, 공유 버튼, 선택지 값, `aria-*`)만 바꾸고 `claim-`·`objection-`·`invariant-`·`material-`·`relation-` 앵커와 그 href는 UUID로 둔다 — 채택 안 함; (c) AD-8 전체를 이 엔트리에서 빼고 deferred에 남긴다 — 채택 안 함.
- **S2 — 원본 내려받기 경로의 자료 UUID → (a) 채택(기본).** `materials::original_href`(`materials.rs:148`, 그리기 :676·:881)는 서버 라우트라 web만으로는 가명으로 바꿀 수 없다. **(a) 이름 있는 예외로 두고 e2e는 그 정확한 href만 면제한다 — 채택**; (b) 서버 라우트가 가명을 받게 하는 경계 예외(server 변경) — 채택 안 함.

**빌드 중 발견하면 멈추고 보고(괄호 안이 기본값):**

- **B1 — 재설정 방향과 어긋나는 기대.** 어떤 시험이 재설정 뒤 상태가 지워짐(또는 남음)을 단언해 R2 (b)와 충돌한다. (a) 단언이 실제로 겨눈 보호 의미(거절 시 지움)가 같은 시험에서 거절 경로로 성립하면 그 단언을 거절 경로로 옮기고 Notes에 근거를 적는다 — **기본**; (b) 사용자 결정(USER-DECISION 2 재결정).
- **B2 — 가명 충돌.** 실제 데이터에서 같은 종류 두 기록의 끝 12자리가 같다. 기본: 멈춤(꼬리 길이 변경은 12.9 이후 모든 가명에 영향).
- **B3 — 기존 스펙 안에서 강화할 자리가 없다.** 어떤 기록 종류의 착지·href를 단언하는 기존 시험이 없다. (a) 가장 가까운 기존 시험에 단언을 더한다 — **기본**; (b) 새 스펙(+1 file, 수치 다시 계산).
- **B4 — O2 결선이 건강한 프레임의 읽기 수를 바꾼다**(`Topic` 알림에 사안·작업 공간 읽기가 자기 kind보다 더 돈다). 기본: 멈춤.
- **B5 — 새 사용자 문장이 필요하다**(예: 사라진 선택지를 말해야 함). 기본: 멈춤. 지금 의미(맞는 선택지 없음)를 유지할 수 없을 때만 사용자 승인 뒤 index 2102부터.
- **B6 — 재설정 뒤 코드 없는 실패로 보호 내용이 남는 읽기**(R2 재고에서 `unauthenticated`를 거절로 읽지 않는 `use_minimum` 호출). (a) 그 읽기의 실패 처리를 지금 `ReadState`/래치 규칙(코드 거절이면 지움)에 맞춘다 — **기본**; (b) 사용자 결정.

**의존 이름(모두 확인(HEAD) `05edd71`; plan-only는 표시).**
- 12.18: `topic_frame::{FrameRead :113, FrameLatch :157, Recovery :462, use_recovery :487, use_recovery_runs :512, use_panel_read_while :586, use_plain_panel_read_while :932, use_impact_read_from :698, panel_read_refused}`, `refusal::topic_read_refusal`, `routes::{FrameTopic :1680, TopicScope :1641, topic_refused}`, `workbench::use_workbench_read :274`. plan-only: `use_topic_read_from`, `use_workbench_read_from`.
- 12.5/12.10: `app_shell::{AppLayout :52, ShellFrame :85}`, `live_updates::{LiveState :8, use_minimum :34, classify_notification :116, LiveConnection}`, `work_mode::{WorkModeScope, HeldInputs}`, `context_header::{TopicContext, RefusedTopic}`, `artifacts::handoff::attempt::HandoffCommands`. plan-only: `live_updates::Minimum`.
- 12.9/12.22/12.18: `form::{record_anchor :501, Landing::element_id :583}`, `topic_links::{anchor_area :24, anchor_path :117, record_href :142, record_link_anchor :254, AnchorScope}`, `client_relay_forms::evidence_value :1491`, `ai_output` 부분 관점 :74, `workbench::relation_anchor :852`, `materials::original_href :148`. plan-only: `form::record_tail`.
- 12.12: `a11y_shell_keyflow_tests::{structure_problems_with_focus :1092, topic_screen_reads :1317, assert_topic_screen :1504}`, e2e `experience-gate.spec.ts` `identifiersStayScoped` :55, `support.ts` `{recordAnchor :1227, onlyIds :3232, onlyTopicAndLinks :3252, surfacesOf, reconnect, captureSources}`, `e2e/compose-e2e.sh`(`pg`|`turso`), `check-helpers.mjs`, `experience-report.mjs`.
- 12.19: `machine_text::{JS_REVEAL_SCRIPT, RELATION_DISPUTES, SERVER_FIELD_ERRORS}`, `xtask/src/experience.rs`(규칙 19, 범위 = `lib.rs` 모듈 트리).
