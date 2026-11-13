---
title: '사안 화면 재구성(S-02): UX-3 구성, context-summary 우선, 주장 목록 옆 주문형 작성'
type: 'feature'
ticket: '6'
created: '2026-11-12'
status: 'ready-for-dev'
baseline_revision: ''
route: 'full'
route_source: 'pinned'
risk: 'high'
review: 'thorough'
review_source: 'pinned'
lenses_ran: []
review_loop_iteration: 0
followup_review_recommended: false
context:
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-experience-conformance/epic-experience-conformance.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-experience-conformance/tickets.toml'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-experience-conformance/story-app-shell-plan.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/DESIGN.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/mockups/s02-topic-workbench.html'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/architecture-ideapot-shared-context/architecture-ideapot-shared-context.md'
warnings: ['oversized']
deferred: []
---

표기: "확인"은 HEAD `35055e1` 위의 **미커밋 12.5 작업 트리**(앱 셸: `app_shell.rs`·`workspace_nav.rs`·`context_header.rs`·`not_found.rs`·`client_ready.rs`·`section_scroll.rs`, `StandInHeading`/`HeaderShown`, `AreaHeading`, `#evidence`/`#understanding`/`#decision` 조각 링크(이 엔트리가 경로 링크로 바꾼다), `data-client-ready`, `e2e/support.ts`의 셸 helper)에서 읽은 이름·줄이다. 이 엔트리는 12.5가 커밋된 트리에서 시작하고 `baseline_revision`은 오케스트레이터가 채운다(커밋에서 줄이 움직이면 이름으로 찾는다). "plan-only"는 이 계획이 새로 정하는 이름이다. `web`·스타일시트·e2e·`xtask`·문서 밖의 변경은 없다(wire의 기존 `MessageCodeWire::TopicUnavailable`만 재사용). S-01 홈의 context-summary는 경계 밖 데이터가 필요해 미룬다(STOP S1, 사용자 결정 2026-11-13). 사안은 네 영역 경로(개요·근거와 주장·이해와 입장·결정)로 나뉜다(사용자 결정 2026-11-13).

<intent-contract>

## Intent

**Problem:** 사안 화면(`/topic/{id}`)은 한 경로에 S-02 전부(목적·버전·"Read at"·관련 구성원, 탐색/공식 전환과 "Reload workbench", Core summary, 불변 조건, 자료, 주장, 관계, 실행, 작성 폼 다섯 개)와 S-03·S-04·S-07·S-08·S-11 요약을 이전 세대 클래스로 쌓아(`routes.rs:1793–2117`, `workbench.rs:338–474`) 2026-11-12 측정 5,283px·입력 40·버튼 29·탭 정지 68이고(EXPERIENCE :112), 첫 내용이 표면 코드가 붙은 링크 줄(`routes.rs:1795–1818`, "Impact review (S-09)" 등)이며, 작성 폼은 기본 보기에 늘 있고(`workbench.rs:470–472`), 빈 상태 "None yet"이 일곱 곳·최신 상태 표시가 네 곳(“Read at”, "Reload workbench", 사안 갱신 실패 경고와 "Retry topic refresh", "Retry workbench")으로 흩어져 있다. 문구는 카탈로그 밖 리터럴이고 읽기 실패 분류는 문자열 비교다(`workbench.rs:477`).

**Approach:** UX-3(D73)대로 사안을 개요(`/topic/{id}`)와 근거와 주장·이해와 입장·결정 영역 화면(`/topics/{id}/evidence`·`/understanding`·`/decision`, plan-only)으로 나누고, 네 경로를 사안 프레임 layout 하나(plan-only `TopicFrame`) 안에 둬 사안 읽기·AD-8 거절·작업 공간 읽기·비공개 AI·공유 상태를 영역 이동에도 유지한다. 개요는 맨 위 "다음 한 걸음" → context-summary → 내게 필요한 행동(나머지) → 영역별 상태 순서이고 작성 폼이 없다. 근거와 주장 영역은 context-summary, claim-record 목록과 그 옆의 주문형 "주장 기록", 관계, 불변 조건, 자료(S-05 그대로)를 둔다. context-header에 목적·버전·최신 상태 하나·context-views를 더하고(12.5 deferred), 접히는 상세를 detail-disclosure로, 빈 상태를 한 컴포넌트로 합친다. 이 화면이 소유한 마크업은 DESIGN 클래스·공용 컨트롤·카탈로그(영어·한국어)로 옮기고 `experience-check` 범위에 더하며, 모든 e2e 이동·대기는 `e2e/support.ts` helper로 옮긴다. 이해와 입장·결정 화면은 위쪽 context-summary와 제자리 근거 공개(detail-disclosure) 아래 기존 패널을 그대로 둔다.

## Boundaries & Constraints

**Always:**

- **E2 — 지우지 않는다.** 요약(개요·근거와 주장·이해와 입장·결정 네 화면의 context-summary)은 서버 요약의 모든 절(`application/src/services/workbench.rs:1290–1455`: 판단·핵심 근거·조건·이견과 한계·다음 행동)과 항목을 순서·문장 그대로 보이고, 미해결 이견(`Disputes`)·조건부 가정/if 전제의 조건·불확실성·접근할 수 없는 근거 개수를 걸러내지 않으며 각 항목의 주장 링크(상세 경로)를 근거와 주장 영역의 그 주장으로 잇는다. 접힌 상세(검토 이력·변경 이력)는 이력만 숨기고 주장의 상태·조건·재검토 필요·접근 한계 줄은 접힘 밖에 둔다. 공식 뷰는 지금처럼 `official::open_points`를 보인다.
- **AD-8.** 사안 정보(목적·버전·요약·주장)는 사안 읽기(`load_topic_ai_reflected`, 12.3 코드 거절)와 작업 공간 읽기가 허락한 뒤에만 보인다. 작업 공간 읽기의 `WorkbenchError::NotFound`는 같은 코드 거절(`routes.rs:488–490`의 `topic_refused`)로 보내 거절 화면이 사안 읽기 거절과 같다. context-header의 목적·버전은 셸의 AD-8 목록 판정(12.5 `nav_model`)으로 header가 보일 때만, 그리고 프레임이 같은 사안 id로 읽은 값일 때만 보인다. 새 경로의 접근 불가·없음·잘못된 id는 개요와 같은 거절 화면·같은 셸이다. 접근할 수 없는 근거는 개수와 한계 문장으로만 보이고 이름·제목이 없다.
- **권한 상실 즉시 제거.** 프레임과 header 사실 값은 12.5의 epoch 키 `ShellFrame` 안에 있어 `access_recheck`에서 함께 언마운트된다. 확인된 거절이면 보호 상태(초안 포함)를 지운다. 일시 읽기 실패면 마지막 허가된 보기와 초안을 그대로 두고 "최신 아님"을 보인다(deferred-work :67–70·:81 해소).
- **카탈로그·로케일.** 이 엔트리가 소유한 마크업(Design Notes "소유 범위")의 모든 문구·접근성 이름은 `Msg`(영어·한국어)이고 표면 코드·저장·전송 용어("Reload", "Read at", "workbench")가 없다. 서버가 만든 문장(요약 절 제목·항목, 주장 상태·형태, attention 항목, 관계 종류)은 그대로 보인다(epic-locale-completion). 영어 카탈로그 값은 계약이 바꾸라고 하지 않는 한 지금 영어 문장과 같다(e2e 변경 최소화).
- **경험 바닥(차단).** 개요 핵심부·근거와 주장 영역의 이 엔트리 소유 부분·이해와 입장·결정 화면의 요약과 제자리 근거 공개·context-header의 모든 행동·링크·입력: 44px, DESIGN 대비, 3px 포커스 링, 보임. 소유 모듈 범위의 정의되지 않은 토큰 클래스 0, 카탈로그 밖 문구 0. 기본 보기 예산은 `[budget] topic-overview`·`topic-evidence`·`topic-understanding`·`topic-decision`으로 보고만 한다.
- **주문형 폼(EXPERIENCE :208).** "주장 기록"은 주장 목록 머리의 여는 버튼(`aria-expanded`·`aria-controls`)으로 같은 자리에 비모달로 열리고, 열면 첫 입력으로, 닫으면 여는 버튼으로 포커스가 가며, 닫아도 입력이 남는다(숨김이지 언마운트가 아님).
- **영역 이동(EXPERIENCE :99, :206).** 네 영역 사이 이동에서 사안·콘텐츠 뷰(탐색/공식)·비공개 AI 입력·공유 선택이 유지되고, 이동 뒤 포커스는 `#main-content`(12.5 `NavControl`), 페이지 제목·nav 현재 위치가 바뀐다.
- **e2e 규약.** 표면 이동·준비 대기·폼 열기는 `e2e/support.ts` helper로만(12.2 R1–R8), 영어 고정. 기존 단언은 Design Notes "e2e 이전"의 목록대로만 바꾸고 같은 강도를 유지한다.
- **배치 순서.** B1 → B2 → B3 → B4 → B5 → B6. B2–B5는 한 구현자가 이어서 하고 각 배치 끝 명령이 통과한 뒤 다음으로 간다.

**Never:** 도메인·application·adapters·wire·server·마이그레이션 변경(S1 승인 전); 새 server 판정; 이해와 입장·결정 패널 내부(`understanding.rs`, `agreement.rs`)의 구조·문구·클래스·구성원별 상태 재구성(alignment-record·consensus-panel, 엔트리 7). 이 엔트리는 두 패널을 지금 props 그대로 새 영역 화면에 올리고 그 위에 요약과 제자리 근거 공개만 둔다; 비공개 AI·공유 미리보기 패널화(엔트리 9); 자료 기록(`MaterialRecord`)·자료 폼 재구성(엔트리 15); 폼 규약(일괄 검증·첫 오류 포커스·성공 뒤 닫기, 엔트리 8) — `WorkbenchForm` 안은 그대로; attention 항목 표현 변경(엔트리 20 — 읽기 훅 분리만); 관계의 relation-list화(엔트리 11); 작업 모드(엔트리 10); 이전 세대 토큰 제거(엔트리 19); 다른 표면이 쓰는 `REVIEW_IMPACT`·`SCOPE_LINK` 상수 문구 변경; 주장 상태 문자열로 기호 고르기; 요약 절 제목을 문자열로 골라 카탈로그로 바꾸기; `serde_json::Value`; 새 `#[allow(clippy::…)]`/`#[allow(dead_code)]`; 기존 golden `.hex` 수정; 단언 약화.

## I/O & Edge-Case Matrix

| 상황 | 입력 / 상태 | 결과 |
|---|---|---|
| 개요 기본 보기 | 구성원, `/topic/{id}`, 필요한 행동 2개 | `main[aria-label=Overview]` 안 순서: `Next step` 절 + 첫 attention 항목(이유·행동·링크) + 비차단 안내 → `Current context` context-summary(서버 요약 절 전부, 관련 구성원과 이유, `Participation scope and objections`·`Sharing settings` 링크) → 기존 `Needs your attention` 목록(둘째 항목부터) → `Areas` 영역별 상태(근거와 주장: 자료 n·주장 m·접근할 수 없는 근거 k, 이해와 입장·결정 줄은 각 영역 경로로 여는 링크) → 고객 중계 요약·받은 전문가 요청·실행(엔트리 18·9·16까지) · 프레임의 비공개 AI·공유. 개요 핵심부에 입력·작성 폼 0 |
| 다음 한 걸음 하나뿐 | attention 항목 1개 | 다음 한 걸음에만 보이고 목록은 `No other actions.`(되풀이 없음) |
| 필요한 행동 없음 | 항목 0 | `No action is needed from you right now.`; 목록은 기존 `Nothing needs your attention right now.` |
| E2 fixture | 판단(Depends on)·미확인 조건부 가정(조건 있음)·if 전제·불확실성·`Disputes` 관계·남의 Only-me 자료를 인용한 주장 | 개요·근거와 주장 요약 모두 이견("… disputes … — unresolved")·조건·불확실성·`1 cited evidence item(s) you cannot access — …`를 보이고 각 항목의 `View claim: …` 링크가 `/topics/{id}/evidence#claim-{cid}`; 주장 기록은 상태 이름·`Condition:`·`Valid scope:`를 접힘 밖에; 비공개 자료 제목은 HTML·접근성 트리·제목 어디에도 없음(양성 대조: 소유자에겐 보임) |
| 근거와 주장 기본 보기 | `/topics/{id}/evidence` | `main[aria-label=Evidence and claims]`: context-summary → `Claims` 머리(제목 + `Record a claim`, `aria-expanded=false`) → claim-record 목록 → 관계 → 불변 조건 → 자료(S-05 그대로, 받은 공유·온라인 자료 포함) → 기타 행동(`Revise purpose`·`Propose invariant`·`Relate claims`·`Register material` 상세 폼). 입력 0(폼이 모두 닫힘) |
| 주장 기록 열기·닫기 | `Record a claim` 클릭 → 입력 → `Close` → 다시 열기 | 열림: 같은 자리 폼(`form[aria-label=Record claim]`), 첫 입력 포커스; 닫힘: 여는 버튼 포커스, 다시 열면 입력 그대로; 제출은 기존 `WorkbenchForm` 동작(commit 뒤 목록에 새 주장) |
| 빈 사안 | 주장·불변 조건·관계·자료 0 | 근거와 주장 본문은 빈 상태 하나(`No evidence or claims yet.` + 허용된 시작 행동 `Record a claim`·`Register material`); 개요 요약은 목적 + 빈 상태 한 줄; 부분적으로 빈 목록은 같은 `EmptyState`의 `None yet`(지금 문장) |
| 최신 상태 | 읽기 적용됨 / 갱신 중 / 갱신 실패 | header 한 줄: `Purpose v{p} · Topic v{t}` + `Up to date` / `Updating…` / `Not current: updates could not be loaded. Your current view has been kept.`; 늘 있는 `Read again`(두 읽기를 다시, 거절된 초안 폐기 의미는 기존 reload와 같음). "Read at", "Reload workbench", "Retry topic refresh", "Retry workbench" 없음 |
| 콘텐츠 뷰 | header `Official view` → nav `Evidence and claims` → nav `Decision` | 두 버튼은 header의 context-views(`aria-pressed`, 개요·근거와 주장·결정에서 보임), 이동 뒤에도 공식 뷰; 공식 뷰는 개요·근거와 주장에서 `OfficialContent`, 결정에서 `OfficialContent` + 결정 패널 그대로, 탐색 내용은 숨김(언마운트 아님); `Open in exploration view` → 탐색 뷰 + 근거와 주장의 그 주장으로 |
| 앵커 이동 | AI 답변·일부 관점·attention·영향·고객 중계·개념·결정의 주장/자료/불변 조건/이의/관계 링크 | Design Notes "앵커" 표대로 한 helper가 `claim-`·`material-`·`invariant-`·`objection-`·`relation-` 앵커를 `/topics/{id}/evidence#…`로(이해와 입장·결정 화면 안의 `claim-`·`objection-`은 같은 페이지의 제자리 근거), `understanding`을 `/topics/{id}/understanding`로, `decision`·`decision-…`을 `/topics/{id}/decision`로, `related-member-`·`execution-`·`incoming-expert-`·`official-content-heading` 등은 `/topic/{id}#…`로; 프레임 안 클릭은 라우터 이동 + 그려진 뒤 스크롤 |
| 거절 | 남의 사안·무작위 UUID·`not-a-topic`의 `/topics/{x}/evidence`·`/understanding`·`/decision` | 개요와 같은 `Topic unavailable` 거절(StandInHeading h1), 셸 동일, 제목 `IdeaPot`, 목적·버전 없음 |
| 이해와 입장·결정 화면 | 접근 가능한 사안 | `main[aria-label=Understanding and stance\|Decision]`: `Current context` 요약 → 닫힌 `Evidence and claims this relies on ({n})` 공개(요약 줄에 접근 한계 개수) → 기존 패널 그대로; 공개를 열고 닫아도 패널의 입력이 남음; 결정 패널의 `Open premise`는 같은 페이지에서 공개를 열고 그 주장으로 스크롤 |
| 작업 공간 읽기 거절 | 사안 읽기는 성공, 작업 공간 읽기가 `NotFound` | 코드 거절 → 프레임이 거절 화면(문자열 비교 없음) |
| 일시 실패 | 로드 뒤 작업 공간 읽기 실패 | 마지막 보기·초안 유지, header `Not current…`; 첫 로드 실패는 본문 오류 메시지 + `Read again` |
| 일시 실패(새 영역) | 이해와 입장·결정 화면에서 작업 공간 읽기 실패 | 요약·공개는 마지막 보기 유지, header `Not current…`; 패널 자체의 읽기 실패 표시는 패널 그대로(엔트리 7) |
| 접근 상실 | 보는 중 구성원 제거 | epoch 언마운트 → 거절; header 목적·버전, 요약, 주장, 초안 사라짐; `noLeaks` 통과 |
| 한국어 | `ip_locale=ko`(SSR 테스트) | `다음 한 걸음:`, `현재 맥락`, `주장 기록`, `최신 상태입니다`, `다시 읽기`, `탐색 보기`/`공식 보기` 등; 영어 카탈로그 값 없음(서버 문장 제외) |
| 좁은 폭 | 390×844 | 같은 순서의 한 열, 12.5 nav 토글; 주장 기록 폼이 목록 위 한 열로 열림 |
| 정적 검사 | `cargo xtask experience-check` | 새 범위 포함 0 violations |

</intent-contract>

## Code Map

- `crates/web/src/routes.rs`(2332줄) — 확인: `PartialPerspectiveNotice` :188–247(같은 페이지 `href "#claim-…"` :207–214 → 앵커 helper), `topic_refused`/`topic_read_failure` :484–505, `load_topic_ai_reflected` :609–619(목적 포함), `Route` :1586–1609(`Topic` :1593–1594; `NotFound` 마지막 유지), `Topic` 컴포넌트 :1667–2129: 읽기 :1669–1692, 상태 신호 :1693–1709(`session` :1694 — 결정 패널에 넘김), 거절 정리 :1711–1767, `main` :1793, 표면 코드 링크 줄 :1795–1818(삭제, `Sharing settings`만 개요로), 갱신 실패 경고 :1819–1829(→ header 최신 상태), `ClientRelaySummary` :1830(→ 개요 임시 꼬리), `AttentionList` :1831(→ 개요), `TopicWorkbench` :1832–1841(→ 근거와 주장), `TopicUnderstanding` :1842(→ 이해와 입장 영역), `TopicAgreement { private_session: session }` :1843(→ 결정 영역), `IncomingExpertRequests` :1844(→ 개요 임시 꼬리), 비공개 AI 절 :1845–2107(엔트리 9, 그대로 프레임에), `SharingWorkspace` :2108–2115(프레임), 거절 :2120–2122, 로딩 :2123–2127. 테스트 `partial_perspective_tests` :2131–2249(href 기대값 :2166–2244).
- `crates/web/src/workbench.rs`(4758줄) — 확인: `read_topic_workbench_reflected` :92–105(오류 `error.to_string()` :103 → `NotFound`는 `topic_refused`), `InvariantHistory` :50–74, `inaccessible_evidence` :190–194, `claim_title` :196–201, `WORKBENCH_KINDS` :211–218, `TopicWorkbench` :240–483(읽기 자원 :262–292 → 프레임 훅으로, 선택 이의 정리 :293–307, 상세 스크롤 :308–334, `data-hydrated` :335–336, 머리 :340–351, 뷰 전환·reload :352–356, 공식 :357–359, Core summary :361–374, 불변 조건 :375–386, 자료 :387–400, 받은 공유 :401–405, 주장 :406–454(검토 이력 `details` :439–449, 검토 폼 :450, 이의 :451), 관계 :455–467, 실행 :468, 온라인 자료 명령 :469, 폼 다섯 :470–472, 오류 :476–480(문자열 비교 :477), 로딩 :481), `Objections` :485–542, `MaterialRecord` :544–(엔트리 15), `submission_failure` :1335–(폼 실패, 엔트리 8 — 그대로), `WorkbenchForm` :2056–2559(`details`+`summary {mode}` :2187–2188, `form aria-label {mode}` :2190, 제출 버튼 이름 `{mode}` :2551).
- `crates/web/src/app_shell.rs`(206줄) — 확인: `ShellFrame` :80–142(header 근거 :88–93, `fallback_area` :98–100 → 프레임 안 네 경로 모두 제외, `HeaderShown` :103–109, `ContextHeader` 렌더 :122–123), `ShellBody` :148–167.
- `crates/web/src/context_header.rs`(83줄) — 확인: `ContextHeader { area, title }` :10–20(목적·버전·최신 상태·context-views 추가), `StandInHeading` :42–52.
- `crates/web/src/workspace_nav.rs`(690줄) — 확인: `Area` :27–60(`Evidence`·`Understanding`·`Decision` 추가, 라벨은 기존 `AreaEvidence`·`AreaUnderstanding`·`AreaDecision`), `Area::of` :38–47, `topic_id_of` :63–, `nav_model` :105–, `AreaLink` :312–, `SectionLink` :344–369(삭제 — 주 흐름 세 링크 :393–401이 `AreaLink`가 되어 쓰는 곳이 없다), 테스트 :519–. `section_scroll.rs:9` `scroll_into_view_when_drawn`은 프레임의 앵커 이동이 계속 쓴다(쓰는 곳이 없어지면 삭제).
- `crates/web/src/page_title.rs`(140줄) — 확인: `title_for` :15–29(`Area::of`로 자동; 표 테스트에 근거와 주장·이해와 입장·결정 행).
- `crates/web/src/attention.rs`(1425줄) — 확인: `link_href` :228–251(`AttentionScreenWire::Topic` :248–249 → 앵커 helper; 서버 앵커 `claim-…`·`understanding`·`decision`·`execution-…`·`incoming-expert-question-…`, `application/src/services/attention/items.rs:201–1640`), `AttentionList` :312–(읽기를 훅으로 분리), `AttentionSection` :439–, `AttentionItem` :532–; 범위 항목 목록 `xtask/src/experience.rs:123–139`.
- `crates/web/src/understanding.rs` — 확인: `TopicUnderstanding(topic_id)` :91(`section#understanding[data-component=alignment-record]` :135, h2 :136, 자체 `Reload understanding` :142·`Retry understanding` :178, 이력 `details` :168·:173). `crates/web/src/agreement.rs` — 확인: `TopicAgreement` :190(`private_session` prop :195, `section#decision[data-component=consensus-panel]` :490, h2 :491, `Open premise` `#claim-…` :858). 두 파일은 바꾸지 않는다(엔트리 7) — 새 영역 화면이 그대로 올린다.
- `crates/web/src/home.rs`(318줄) — 확인: 주문형 폼 선례(토글 `ActionControl` :201–218, `hidden` 영역 :223, 포커스 효과 :165–179). S1 기본안에서 변경 없음.
- `crates/web/src/controls.rs`(423줄) — 확인: `ActionControl` :34–96(`expanded`·`controls`·`onmounted`), `FeedbackMessage` :187–209. `DetailDisclosure`·`EmptyState`(plan-only)를 여기 더한다(범위 안).
- `crates/web/src/refusal.rs` — 확인: `refused` :15–21, `topic_read_refusal` :35–47, `TopicReadProblem` :52–.
- `crates/web/src/official.rs` — 확인: `OfficialContent` :161–, "Open in exploration view" :266(href·`detail_request` → 앵커 helper + 탐색 뷰 전환).
- 다른 표면의 S-02 앵커 링크(대상만 바꿈): `client_relay.rs:829–832` `claim_href`, `impact.rs:556`·`:576`(`#decision`)·`:598`(자료)·`:671`(주장)·`:691`(`#understanding`), `concept/relations.rs:404–420` `navigation`(Claim → 근거와 주장, Decision → 결정 영역, Official → 개요), `breadth_depth.rs:425`(관련 구성원 → 개요, 테스트 :575), `artifacts.rs:379–382`(공식 → 개요, 그대로). `agreement.rs:858` `#claim-…`은 결정 영역의 제자리 근거 공개 안 주장으로 같은 페이지에서 풀리므로 바꾸지 않는다.
- 배치: 개요 임시 꼬리(내부 무변경) `client_relay/summary.rs:6`, `expert_request.rs:1051`, `execution.rs:735`; 프레임(네 영역 모두) 비공개 AI 절, `sharing.rs:799` `SharingWorkspace`; 근거와 주장 `sharing.rs:1152` `ReceivedShares`, `online_material.rs:313` `OnlineMaterialCommands`; 이해와 입장 `understanding.rs:91`; 결정 `agreement.rs:190`.
- `crates/web/src/i18n.rs`(611줄) — 확인: `Msg` :17–129(`AreaEvidence` :105 있음), `EXAMPLES` :135–246; `i18n/en.rs`·`ko.rs`.
- `crates/application/src/services/workbench.rs` — 읽기 전용 확인: `WorkbenchError` :24–45(`NotFound`←`NotFound|Denied`), `summarize` :1290–1455(절 6개 고정 순서). `ports/topic.rs:20–25` `TopicListItem`(목적 없음 → S1).
- `crates/application/src/services/attention/mod.rs:309–320` — 확인: 항목 정렬(중요도 → 최근) → 첫 항목이 다음 한 걸음.
- `style/tailwind.css`(818줄) — 확인: `@design-tokens` :305–350, `@design-components` :356–817(기존 `screen`·`screen-column`·`section`·`stack`·`action-row`·`type-*`·`link-control`·`item-list`·`feedback-message*`·`context-header`·`visually-hidden`).
- `xtask/src/experience.rs`(1717줄) — 확인: `ScopeEntry` :58–63(항목 단위 범위 가능), `SCOPE` :67–150, `WEB_LOCALE_FILES` :154–164.
- e2e — 확인: `support.ts` `routes` :33–47, `workbenchRoot`·`workbenchHeader` :53–55, `ready` 계열 :112–154(`readyTopic` :130–135, `readyDecisionHydrated` :137–140, `readyUnderstandingVersion` :143–148, `readyWithUnderstanding` :151–154), `openTopic` :196–199, `reloadWorkbench` :202–207, `expectExperienceFloor` :406–411, `reportDefaultViewBudget` :414–439(`main` 기준), `form`/`openDisclosure` :479–493, `workbenchCommit`·`understandingCommit`·`decisionCommit`·`topicCommit`·`panelCommit` :542–557, `submitTo` :576–578, `settledTopicText` :581–602, `noLeaks` :608–612, `noUnderstanding` :618, `understanding`·`privateBlock`·`latestCheck` :906–909, `readyUnderstanding` :918, `adoptKeyQuestions` :946, `submitUnderstanding` :956, `decisionPanel` :974, `executions` :1057, `setupDecisionTopic` :1242–1274, `agreeOnWording` :1277–1316, `officialize` :1332, `wordingClarification` :1436, `reconsiderationPanel` :1534, `openTopicAttention` :1635–1643, `relatedMembers` :1646, `relaySummary` :1691, `attention`·`itemByKey` :889–891; `check-helpers.mjs` RESERVED :13; `playwright.config.ts` `testMatch`·projects; `app-shell.spec.ts:254–276`(12.5 조각 링크 단언).
- 문서 — 확인: README :404–420(experience-check 범위), :1071(`66 spec files and 184 tests`), :1132(`existing` 65), :1177(PG), :1196(Turso); CONVENTIONS :166–171(범위 목록), :173–(App shell); deferred-work :67–70·:81(S-02 초안 유지), :448(남은 `"not found"` 비교), :454–456(12.5 남김).
- 계약 — 확인: EXPERIENCE 사안 안의 탐색 구성 :76–99, 기본 보기 예산 :101–112, Voice and Tone :128–129, 컴포넌트 :140–143·:153·:157, State Patterns :189·:192–194, 주문형 폼 :208; DESIGN 컴포넌트 토큰 :82–103·:198–205, 규칙 :276–279·:293; 시안 s02 :160–166(개요)·:197–209(근거와 주장); `.working/ux3-mockup-brief.md` §2·§4; 아키텍처 AD-8 :105–109, UI 문구 :169; decisions D73 :534–540, D74 :542–547.

## Tasks & Acceptance

**Execution:**

- [ ] **B1** `crates/web/src/i18n.rs`·`i18n/en.rs`·`i18n/ko.rs` — Design Notes "카탈로그" 키, `EXAMPLES`·`example_index`. `crates/web/src/controls.rs` — `DetailDisclosure`(detail-disclosure)·`EmptyState`(plan-only, Design Notes "컴포넌트")와 단위 테스트. `style/tailwind.css` — `@design-components`에 Design Notes "클래스", 포커스 규칙에 새 링크·요약 클래스.
- [ ] **B2** `crates/web/src/routes.rs` — `Route`에 `#[layout(TopicFrame)]`로 네 경로를 묶는다: `Topic { id }`(`/topic/:id` → `crate::overview::Overview`), `#[route("/topics/:topic_id/evidence")] Evidence { topic_id }`(→ `crate::workbench::EvidenceArea`), `#[route("/topics/:topic_id/understanding")] Understanding { topic_id }`, `#[route("/topics/:topic_id/decision")] Decision { topic_id }`(→ `crate::topic_areas::{UnderstandingArea, DecisionArea}`), `#[end_layout]`(Dioxus 0.7.9 중첩 layout과 layout의 경로 인자 읽기는 구현자가 확인해 Notes에). `Topic` 컴포넌트 :1667–2129를 `TopicFrame`으로: 읽기·거절 정리·AI·공유 상태 유지, 작업 공간 읽기 훅을 소유해 context로 제공, AI 세션 신호를 context(plan-only `FrameSession`)로 제공, `main.screen[aria-label=영역 이름]` + `Outlet` + 비공개 AI 절 + `SharingWorkspace`; 링크 줄 :1795–1818·갱신 실패 경고 :1819–1829 삭제; 로딩 문구를 카탈로그로; `onfollow`를 앵커 helper로; `PartialPerspectiveNotice`에 `topic_id`·현재 영역을 받아 href를 앵커 helper로.
- [ ] **B2** `crates/web/src/topic_links.rs`(새, plan-only) — `anchor_area(anchor, current: Area) -> Area`, `anchor_href(topic_id, anchor, current: Area) -> String`(Design Notes "앵커"); 호출처 `attention.rs:248–249`, `client_relay.rs:831`, `impact.rs:556`·`:576`·`:598`·`:671`·`:691`, `concept/relations.rs:404–420`, `official.rs:266`, `routes.rs:207–214`, 프레임 `onfollow`.
- [ ] **B2** `crates/web/src/workbench.rs` — `read_topic_workbench_reflected` :103의 `WorkbenchError::NotFound` → `crate::routes::topic_refused("not found")`(메시지·상태 그대로), 읽기 자원 :248–292를 `use_workbench_read`(plan-only)로 분리.
- [ ] **B2** `crates/web/src/workspace_nav.rs` — `Area::{Evidence, Understanding, Decision}`, `Area::of`·`topic_id_of`에 세 경로, 주 흐름 세 `SectionLink`(:393–401) → `AreaLink`(현재 위치 표시), `SectionLink`와 `overview` 인자 삭제. `app_shell.rs` — `fallback_area` :98에서 프레임 안 네 경로 제외(프레임이 `StandInHeading` 거절을 그림), `TopicContext`(plan-only: header 사실·콘텐츠 뷰·다시 읽기 신호) 제공. `page_title.rs` 테스트 행.
- [ ] **B3** `crates/web/src/overview.rs`(새) — `Overview`·`NextStep`·`AreaStatus`(Design Notes "개요"). `crates/web/src/context_summary.rs`(새) — `ContextSummary`·`RelatedMembers`. `crates/web/src/attention.rs` — 읽기를 `use_attention(topic_id)`(plan-only)로 분리, `AttentionSection`에 첫 항목 건너뛰기와 `No other actions.`; `AttentionList`(홈) 동작 그대로.
- [ ] **B3** `crates/web/src/context_header.rs` — `ContextHeader`에 목적·`Purpose v · Topic v`·목적 변경 줄·최신 상태·`Read again`·`ContextViews`(Design Notes "header"), 사실 값의 사안 id가 header 사안과 같을 때만.
- [ ] **B4** `crates/web/src/claim_record.rs`(새) — `ClaimsSection`(머리 + `Record a claim` 토글 + 주문형 영역 + 목록)·`ClaimRecord { readonly }`·리뷰 줄 함수의 카탈로그판. `crates/web/src/workbench.rs` — `EvidenceArea`(Design Notes "근거와 주장"), 관계·불변 조건 절(`InvariantHistory`를 `DetailDisclosure`로), 빈 상태 하나, `WorkbenchForm`에 `details` 없이 그리는 prop(plan-only `bare`) — "Record claim"에만; `TopicWorkbench` 삭제(호출처 없음).
- [ ] **B4** `crates/web/src/topic_areas.rs`(새) — `UnderstandingArea`·`DecisionArea`·`ReliedEvidence`(Design Notes "이해와 입장·결정 영역"): 영역 루트, 위쪽 context-summary + 제자리 근거 공개, 그 아래 `TopicUnderstanding`/`TopicAgreement`를 지금 props 그대로.
- [ ] **B5** 테스트 — Design Notes "테스트"의 SSR·단위 테스트(영어·한국어, E2·AD-8·순서·주문형·앵커·제자리 근거). `xtask/src/experience.rs` — `SCOPE`에 `overview.rs`·`context_summary.rs`·`claim_record.rs`·`topic_links.rs`·`topic_areas.rs`(Both), `workbench.rs` 항목 목록(`EvidenceArea`·관계 절·불변 조건 절·`InvariantHistory`·`Objections` — 구현자가 실제 이름으로, Both), `attention.rs` 항목 목록에 `use_attention`. 범위 항목 안의 `WorkbenchForm { mode: … }`는 리터럴 대신 `workbench.rs`의 범위 밖 상수(`RECORD_CLAIM`·`REVIEW_CLAIM`·`RAISE_OBJECTION` 등 plan-only, 값은 지금 문자열)를 넘긴다(T2/T3; 폼 문구는 엔트리 8). 그래도 남는 리터럴이 있는 항목은 `Checks::Classes`로만 넣고 Notes에 이유를 적는다. `routes.rs`의 `TopicFrame`, `understanding.rs`·`agreement.rs`는 범위 밖(엔트리 9·7).
- [ ] **B6** `e2e/support.ts`·스펙들·`e2e/topic-screen.spec.ts`(새, 테스트 5개)·`playwright.config.ts` `testMatch`·`check-helpers.mjs` RESERVED(`openEvidence`·`openUnderstanding`·`openDecision`·`goToArea`) — Design Notes "e2e 이전"·"새 스펙".
- [ ] **B6** `README.md`(:404–420 범위, :1071 `67 spec files and 189 tests`와 새 스펙 설명, :1132 `existing` 66), `CONVENTIONS.md`(:166–171 범위 목록, "Topic screen" 절: 개요·네 영역 경로·프레임·앵커 helper·주문형·제자리 근거·최신 상태 하나), `deferred-work.md`(Design Notes "남김"; :67–70·:81 해소, :448의 `workbench.rs:477` 해소, :454의 조각 링크 셋 해소).
- [ ] 각 배치 — Implementation Notes(한국어)에 바꾼 파일과 계획 밖 결정.

**Acceptance Criteria:**

- Given 완료 트리, when `cargo xtask experience-check`·`cargo xtask verify`를 돌리면, then 새 범위 포함 0 violations이고 ALL GUARDS PASSED다.
- Given PG·Turso compose e2e, when 전체를 돌리면, then 스택마다 `189 passed`(67 files)이고 `topic-screen.spec.ts`가 개요·E2·주문형·header·제자리 근거를 관찰하며 `[budget] topic-overview`·`topic-evidence`·`topic-understanding`·`topic-decision` 줄이 나온다.
- Given 기존 스위트, when 같은 실행에서 보면, then 바뀐 단언은 Design Notes "e2e 이전" 목록뿐이고 거절 동일성(`access-boundary`·`experience-tracer`·`ai-session`)·권한 상실 `noLeaks`(`live-updates`)가 새 경로에서도 통과한다.
- Given 한국어 로케일, when `web` SSR 테스트가 개요·근거와 주장·이해와 입장·결정 영역(이 엔트리 소유부)·header를 렌더하면, then 이 엔트리 소유 문구가 한국어이고 영어 카탈로그 값이 없다.
- Given `git diff --name-only <baseline>`, when 확인하면, then `crates/{domain,application,adapters,wire,server}`·마이그레이션 변경이 없다(S1 승인 시 그 목록만 예외).
- Given 완료 트리, when 사용자가 완료 체크포인트 자료(아래)를 보면, then 개요가 context-summary 우선이고 작성 폼이 없으며, 근거와 주장에서 주장 기록이 목록 옆에서 열리고, 이해와 입장·결정이 각자의 화면에서 근거를 제자리에서 펼친다.

## Implementation Notes

## Plan Change Log

- 2026-11-13 계획 체크포인트(사용자 답, Main 전달): S1 = 기본안(홈 변경 없음, deferred-work에 아래 "남김"의 S1 문장을 적는다). S2 = **대안 "지금 옮기기"** — 이해와 입장·결정을 이번 티켓에서 각자의 영역 화면(`/topics/{id}/understanding`·`/topics/{id}/decision`, 같은 `TopicFrame`)으로 옮기고, 12.5의 조각 링크 셋을 `AreaLink`로 바꾸며 `SectionLink`를 지운다(D73: 고정 섹션 링크 단일 화면 없음). 나머지 USER-DECISION 기본안은 그대로 승인. 반영: Code Map(understanding/agreement·impact 앵커·e2e helper), Tasks B2·B4·B5·B6, AC 셋, Design Notes(구성·앵커·이해와 입장·결정 영역·테스트·e2e 이전·새 스펙·남김·규모), Verification, USER-DECISION 2·4·11·12·15·16, 완료 체크포인트 자료.
- 2026-11-13 계획 체크포인트: 사용자 S2 선택에 따라 오케스트레이터 승인으로 intent-contract 1–6을 고쳤다. (1) Never의 이해와 입장·결정 항목 → 패널 내부 재구성만 금지(엔트리 7), 두 패널을 props 그대로 새 영역 화면에 올림; (2) Approach → 네 경로(`/topic/{id}`, `/topics/{id}/evidence`·`/understanding`·`/decision`)와 이해와 입장·결정 화면 구성 문장; (3) Always "영역 이동" → 네 영역 사이; (4) I/O "개요 기본 보기" → 꼬리는 고객 중계 요약·받은 전문가 요청·실행 + 프레임의 비공개 AI·공유, 이해와 입장·결정 줄은 각 영역 경로 링크; (5) I/O "앵커 이동" → Design Notes "앵커" 표대로; (6) I/O "거절" → 세 새 경로 포함, 새 행 "이해와 입장·결정 화면"·"일시 실패(새 영역)" 추가(표 칸 안의 `|`는 `\|`로 이스케이프). 같은 승인으로 이어서 고침: (7) Always E2 → 네 화면의 context-summary; (8) Always 경험 바닥 → 이해와 입장·결정 화면의 요약과 제자리 근거 공개 포함, 예산 줄 넷(`topic-overview`·`topic-evidence`·`topic-understanding`·`topic-decision`); (9) Always 배치 순서 → B2–B5 한 구현자(본문과 같게); (10) I/O "콘텐츠 뷰" → context-views는 개요·근거와 주장·결정, 공식 뷰는 개요·근거와 주장에서 `OfficialContent`, 결정에서 `OfficialContent` + 결정 패널.

## Review Triage Log

## Design Notes

**구성(USER-DECISION 1·2, 2026-11-13 체크포인트 반영).**

```
Route (12.5 AppLayout 안)
  #[layout(TopicFrame)]                 // routes.rs, Topic 컴포넌트를 바꾼 것. 경로에서 사안 id를 읽음
    /topic/:id                          → overview::Overview
    /topics/:topic_id/evidence          → workbench::EvidenceArea
    /topics/:topic_id/understanding     → topic_areas::UnderstandingArea
    /topics/:topic_id/decision          → topic_areas::DecisionArea
  #[end_layout]
TopicFrame: 사안 읽기(load_topic_ai_reflected, 거절 → TopicReadProblem) + use_workbench_read(→ context WorkbenchRead)
  + AI 세션 신호 context(FrameSession) → TopicContext.facts 설정(같은 id, 허가된 읽기 뒤; 거절·언마운트에서 None)
  main.screen[aria-label=영역][data-reflected-cursor] { Outlet ; 비공개 AI 절(그대로) ; SharingWorkspace(그대로) }
Overview: section[data-area=overview][data-hydrated][data-reflected-cursor]
  NextStep → (공식 뷰면 OfficialContent, 아니면 ContextSummary) → AttentionSection(skip first) → AreaStatus
  → 임시 꼬리(내부 무변경): ClientRelaySummary(18) · IncomingExpertRequests(9) · Executions(16)
EvidenceArea: section[data-area=evidence][data-hydrated][data-reflected-cursor]
  공식 뷰면 OfficialContent; 탐색 div(hidden: official, 언마운트 아님) {
    ContextSummary → ClaimsSection → RelationsSection → InvariantsSection
    → 자료 절(MaterialRecord 그대로 + Share + ReceivedShares + OnlineMaterialCommands)
    → 기타 행동: WorkbenchForm "Revise purpose"·"Propose invariant"·"Relate claims"·"Register material"(details 그대로) }
UnderstandingArea: section[data-area=understanding][data-hydrated][data-reflected-cursor]
  ReliedEvidence → TopicUnderstanding { topic_id }(그대로)
DecisionArea: section[data-area=decision][data-hydrated][data-reflected-cursor]
  (공식 뷰면 OfficialContent, 아니면 ReliedEvidence) → TopicAgreement { topic_id, private_session: FrameSession }(그대로)
```

- 프레임이 작업 공간 읽기를 소유하므로 영역 이동에 다시 읽지 않고, 폼의 `oncommitted`는 프레임의 revision을 올린다. `detail_request`(AI·공식 링크의 대상)는 프레임 신호이고 `EvidenceArea`가 기존 스크롤 효과(`workbench.rs:308–334`)를 이어받는다. 다른 영역의 대상은 라우터 이동 뒤 `section_scroll::scroll_into_view_when_drawn`.
- 읽기 실패: 코드 거절이면 프레임이 보호 상태를 지우고 거절 화면(12.3 경로, 네 경로 모두 같은 마크업); 일시 실패면 마지막 데이터를 그대로 그리고 `facts.freshness = NotCurrent`. 첫 로드 실패는 영역 본문에 `FeedbackMessage`(error) + `Read again`. 이해와 입장·결정 패널의 자체 읽기 실패 표시(`understanding.rs:178` 등)와 `Reload understanding`은 패널 안이라 그대로(엔트리 7이 최신 상태 하나로 합친다).
- 임시로 남는 것(최소): 개요의 고객 중계 요약·받은 전문가 요청·실행, 네 영역 모두의 비공개 AI 절·공유 작업 공간. 개요 핵심부(다음 한 걸음~영역별 상태)에는 폼·입력이 없다.
- nav 주 흐름 네 링크는 모두 `AreaLink`(`aria-current` + `Current location`), 12.5의 `NavControl::after_navigation`(닫기 + `#main-content` 포커스) 그대로. 조각 링크는 없다.

**이해와 입장·결정 영역(`topic_areas.rs`)과 엔트리 7의 경계.**
- `ReliedEvidence`: `ContextSummary`(같은 컴포넌트, `RelatedMembers` 없음) → `DetailDisclosure { id: "relied-evidence", summary: EvidenceReliedOn(n), note: 접근할 수 없는 근거가 있으면 InaccessibleEvidence(k) }` 안에 `ClaimRecord { readonly: true }` 목록(지금 보이는 주장 전부, 주장 id `claim-{id}`·이의 id 유지; 검토·이의 폼 없음; 인용 자료 링크는 근거와 주장 경로). 기본 닫힘. 이견·조건·불확실성·접근 한계는 그 위 요약에 늘 보인다(E2).
- 제자리 펼치기: 주소 조각이 공개 안 요소(`claim-…`·`objection-…`)를 가리키면(첫 로드, 링크 클릭, `hashchange`, 프레임 `detail_request`) 공개를 열고 그 요소로 스크롤한다. 그래서 `agreement.rs:858`의 `#claim-…`이 결정 화면을 떠나지 않는다. 열고 닫기는 아래 패널 서브트리를 건드리지 않아 작성 중 입력이 남는다(EXPERIENCE :97).
- 엔트리 6이 하는 것: 경로·영역 루트·`main` 이름·페이지 제목·nav 현재 위치, 위쪽 요약과 제자리 근거 공개, 패널을 지금 props 그대로 올림(`private_session`은 프레임 context에서), 패널 밖에서 패널로 가는 링크의 대상.
- 엔트리 7이 하는 것(이번에 하지 않음): `section#understanding`·`section#decision` 안의 모든 마크업·클래스·문구·h2, alignment-record·consensus-panel 구조, 구성원별 상태 표, 패널 자체의 다시 읽기·오류 표시, 그 판단이 기대는 근거만 고르는 요약(지금은 보이는 주장 전부), 개요 영역별 상태 줄의 내 상태.
- context-views는 개요·근거와 주장·결정에서 보인다(EXPERIENCE :142 S-02/08). 결정 화면의 공식 뷰는 `ReliedEvidence` 대신 `OfficialContent`를 보이고 결정 패널은 지금처럼 그대로 보인다.

**앵커(`topic_links.rs`).**

| 앵커 | 현재 영역이 이해와 입장·결정 | 그 밖 |
|---|---|---|
| `claim-…`, `objection-…` | 같은 페이지(제자리 공개를 열고 스크롤) | `/topics/{id}/evidence#…` |
| `material-…`, `invariant-…`, `relation-…` | `/topics/{id}/evidence#…` | 같음 |
| `understanding` | `/topics/{id}/understanding` | 같음 |
| `decision`, `decision-…` | `/topics/{id}/decision#…`(`decision`이면 조각 없음) | 같음 |
| `related-member-…`, `execution-…`, `incoming-expert-…`, `sent-expert-…`, `official-content-heading`, 그 밖 | `/topic/{id}#…` | 같음 |

현재 영역과 같은 경로면 조각만 돌려준다(라우터 이동 없음).

**소유 범위(카탈로그·DESIGN 클래스·정적 검사가 적용되는 마크업).** `TopicFrame`의 `main` 래퍼·로딩·첫 로드 실패 문구, `overview.rs` 전부, `context_summary.rs` 전부, `context_header.rs`의 추가분, `claim_record.rs` 전부(주장 기록의 재검토·해석·의미 정정 줄 포함), `topic_areas.rs` 전부, `workbench.rs`의 `EvidenceArea`·관계·불변 조건(`InvariantHistory` 포함)·`Objections` 표시부·자료 절 머리·접근 한계 줄·`Share` 버튼, `controls.rs`의 `DetailDisclosure`·`EmptyState`, `topic_links.rs`. 그 밖(개요 임시 꼬리, 이해와 입장·결정 패널 내부, 비공개 AI·공유, `WorkbenchForm`·`MaterialRecord`·`StatementCitations`, attention 항목)은 이전 세대 그대로이고 e2e 경험 바닥에서 `exclude`한다.

**header(context-header 확장).** `ShellFrame`이 `TopicContext { facts: Signal<Option<HeaderFacts>>, view: Signal<ContentView>, read_again: Signal<u64> }`(plan-only)를 제공한다(epoch 키 안). `HeaderFacts { topic_id, purpose, purpose_version, topic_version, purpose_change, freshness }`. `ContextHeader`: meta 영역 이름 → h1 제목 → `p` 목적(`HeaderPurpose`) → `p` `Purpose v{p} · Topic v{t}`(현재 문장 그대로, `topic-workbench.spec.ts:319`의 exact 정규식 유지) → 목적 변경 줄(있으면, `Changed by {by} at {utc}: {reason}` 그대로) → 최신 상태(`Freshness`: 기호 + 문장, `FeedbackMessage` 톤: 현재 info·갱신 중 info·최신 아님 warning) + `Read again`(`ActionControl` Secondary) → `ContextViews`(개요·근거와 주장·결정 경로에서만). facts는 프레임 안 네 영역 모두에서 보이고, 없거나 id가 다르면 목적·버전·최신 상태를 그리지 않는다. 콘텐츠 뷰는 사안 id가 바뀌면 탐색으로 돌아간다.

**context-views.** `div[role=group][aria-label=Content view][data-component=context-views]` 안 `ActionControl` 둘(`Exploration view`·`Official view`, `aria-pressed`). 버튼의 접근성 이름은 지금과 같고(e2e 12곳 그대로), 색 밖의 선택 표시는 선택된 버튼의 테두리·굵기와 버튼 밖에 붙는 `aria-hidden` 텍스트 표식 `Selected`/`선택됨`(상태는 `aria-pressed`가 전달)으로 한다(DESIGN :278). `ActionControl`에 `pressed: Option<bool>` prop이 없으면 controls.rs에 더한다.

**개요(`overview.rs`).**
- `NextStep`: `section[aria-labelledby]`(제목 `Next step`) → 첫 attention 항목을 `AttentionItem` 표현 그대로(`li[data-item-key]`, 이유·영향·행동·링크) + `OverviewGuidance`; 항목 없음 `NextStepNone`. `use_attention`의 상태를 `AttentionSection`과 공유(읽기 하나).
- `ContextSummary`(context_summary.rs): `section.context-summary[data-component=context-summary][aria-labelledby]` → h2 `Current context` → `ContextSummaryNote` → 서버 절 전부(h3 = 서버 제목, 항목 = 서버 문장, 주장 링크 `View claim: {title}` → `anchor_href`; 접근할 수 없는 근거 개수는 서버가 "Disagreements and limits"에 넣는 항목 그대로라 따로 더하지 않는다 — `application/src/services/workbench.rs:1435–1440`) → 모든 절(목적·다음 행동 제외)이 비면 그 절들 대신 `EmptyState` 한 줄 → `RelatedMembers`(h3, 앵커 `related-member-…` 유지, 이유, `Participation scope and objections`(코드 없는 새 키, 기존 `id=participation-scope-link`), `Sharing settings` 링크(`Msg::AreaSharingSettings`)). 같은 컴포넌트를 근거와 주장 위에도 쓴다(`RelatedMembers`는 개요만). 자료 절 머리의 접근 한계 줄(`workbench.rs:390`)은 `InaccessibleEvidence`로 그대로 둔다.
- `AreaStatus`: `section[data-component=context-summary][aria-labelledby]`(제목 `Areas`) → `ul.area-status`: 근거와 주장 `{m} materials · {c} claims · {k} cited evidence items you cannot access`(k=0이면 생략, 권한 안 개수만) + 링크 `Open Evidence and claims` → `/topics/{id}/evidence`; 이해와 입장·결정은 영역 이름 + 여는 링크(`/topics/{id}/understanding`·`/topics/{id}/decision`)만(USER-DECISION 4).
- 개요의 주요 행동(예산 기준): 다음 한 걸음의 첫 링크, 없으면 `Open Evidence and claims`. 이해와 입장의 예산 기준 행동은 패널의 첫 보이는 행동(구현자가 실제 이름으로 Notes에), 결정은 결정 패널의 첫 보이는 행동.

**근거와 주장(`EvidenceArea`, `claim_record.rs`).**
- `ClaimsSection`: `section[aria-labelledby=claims-heading]` → `div.action-row` { h2 `Claims`, `ActionControl`(Primary, id `record-claim-toggle`, `Record a claim`, `expanded`, `controls=record-claim-form`) } → `div#record-claim-form[hidden=!open]` { `WorkbenchForm { mode: "Record claim", bare: true, … }` + `ActionControl`(Secondary, `Close`) } → `ul.claim-list` → `ClaimRecord` 또는 `EmptyState`. 포커스: 열면 폼 첫 입력(`WorkbenchForm`이 첫 필드 `onmounted`를 넘기거나 컨테이너의 첫 `textarea|input`에 포커스 — 구현자 선택), 닫으면 토글(home.rs :165–179 모양).
- `ClaimRecord`: `li.claim-record[data-component=claim-record][id=claim-{id}]` → h3 주장 본문 → 행 분리(DESIGN :279): 상태·형태·기여자(`ClaimMeta`), if 전제면 `ClaimNotAdopted`(기존 비교 `== "If premise"` 유지), `Condition: …`, `Valid scope: …`(없으면 `Unknown`), 인용 근거 링크(`{title} v{n}` + `(now v{m})`, 같은 영역 `#material-…`), 해석 인용(`claim_interpretation`), 재검토 줄(비공개 개정·인용 근거 변경 + `Review the impact`(코드 없는 새 키)·사용 불가·고객 진술 변경·의미 정정), 접근 한계 줄 → `DetailDisclosure`(`Review history`, id `claim-history-{id}` 유지, 내용 id `claim-history-content-{id}` 유지) → 검토 폼(`WorkbenchForm` "Review claim" 그대로) → `Objections`(표시부 DESIGN 클래스, 폼 그대로).
- 관계 절: h2 `Directed relations`, 문장 행(기존 앵커 `relation-disputes-…` 유지), `EmptyState`. 불변 조건 절: h2 `Invariants`, `article#invariant-{id}`, 상태·출처·적용 범위, `InvariantHistory` → `DetailDisclosure`(`Change history`; v2 이상의 `Review the impact` 링크 포함), 개정 폼 그대로.
- 빈 사안(주장·불변 조건·관계·자료 모두 0): 위 절 대신 `EmptyState`(`EvidenceEmpty`) + 허용된 시작 행동(`Record a claim` 토글, `Register material` 폼). 목록 일부만 비면 `EmptyState`(`EmptyNone` = `None yet`).
- 자료 절(h2 `Materials`, `id=evidence` 제거 — 영역 자체가 근거)과 `Share` 버튼(`ShareAction`, id 유지)만 카탈로그로; `MaterialRecord` 안은 그대로(엔트리 15).

**컴포넌트(`controls.rs`).**
- `DetailDisclosure { id, summary: String, note: Option<String>, children }` → `details.detail-disclosure[data-component=detail-disclosure][id]` > `summary.detail-disclosure__summary`(텍스트 + `aria-hidden` 방향 기호, 44px) + `note`(요약에 남길 한계 문장, 선택) + `div.detail-disclosure__body`. S-02 이력은 같은 허가된 읽기에서 오므로 열 때 다시 읽지 않는다(권한 상실은 epoch 언마운트). 열 때 다시 확인하는 상세(자료 원문)는 엔트리 15가 같은 컴포넌트에 더한다.
- `EmptyState { text: String, children }` → `div.empty-state[role]` 문장 + 허용된 시작 행동(children).

**카탈로그(새 키, 영어 / 한국어).** 영어는 지금 문장과 같게 두고(‡ = 계약 때문에 바뀜).

| 키 | English | 한국어 |
|---|---|---|
| NextStepHeading / NextStepNone / OverviewGuidance | Next step / No action is needed from you right now. / This is guidance, not an order: you can use every area and every action you are allowed without following it. | 다음 한 걸음 / 지금 내게 필요한 행동이 없습니다. / 순서가 아니라 안내입니다. 따르지 않아도 모든 영역과 허용된 행동을 그대로 쓸 수 있습니다. |
| AttentionNoOther | No other actions. | 다른 행동 없음 |
| ContextSummaryHeading ‡ / ContextSummaryNote | Current context / Deterministic summary of the content you can access; not AI-generated. | 현재 맥락 / 볼 수 있는 내용으로 만든 정해진 요약입니다. AI가 만들지 않았습니다. |
| ViewClaim(t) / InaccessibleEvidence(n) | View claim: {t} / {n} cited evidence item(s) you cannot access — a limit of independent review, not a rebuttal | 주장 보기: {t} / 인용 근거 {n}개에 접근할 수 없습니다. 독립 검토의 한계이며 반박이 아닙니다. |
| RelatedMembersHeading / RelatedMember{h,r} / ScopeObjectionLink ‡ | Related members / {h}: {r} / Participation scope and objections | 관련 구성원 / {h}: {r} / 참여 범위와 이의 |
| AreaStatusHeading / AreaStatusEvidence{m,c,k} / AreaOpen(a) | Areas / {m} materials · {c} claims (· {k} cited evidence items you cannot access) / Open {a} | 영역별 상태 / 자료 {m}개 · 주장 {c}개 (· 접근할 수 없는 근거 {k}개) / {a} 열기 |
| HeaderPurpose(p) / HeaderVersions{p,t} / PurposeChanged{by,at,r} | Purpose: {p} / Purpose v{p} · Topic v{t} / Changed by {by} at {at}: {r} | 목적: {p} / 목적 v{p} · 사안 v{t} / {by}님이 {at}에 바꿈: {r} |
| FreshnessCurrent ‡ / FreshnessUpdating ‡ / FreshnessNotCurrent ‡ / ReadAgain ‡ | Up to date / Updating… / Not current: updates could not be loaded. Your current view has been kept. / Read again | 최신 상태입니다 / 새로 읽는 중… / 최신 아님: 새 내용을 불러오지 못했습니다. 지금 보이는 내용은 그대로 두었습니다. / 다시 읽기 |
| ContentViewsLabel / ContentViewExploration / ContentViewOfficial / ViewSelected | Content view / Exploration view / Official view / Selected | 콘텐츠 뷰 / 탐색 보기 / 공식 보기 / 선택됨 |
| TopicLoading / TopicContentFailed ‡ | Loading topic… / This topic's content could not be loaded. | 사안을 불러오는 중… / 이 사안의 내용을 불러오지 못했습니다. |
| ClaimsHeading / RecordClaimOpen ‡ / FormClose | Claims / Record a claim / Close | 주장 / 주장 기록 / 닫기 |
| ClaimMeta{s,f,c} / ClaimNotAdopted / ClaimCondition(x) / ClaimScope(x) / ValueUnknown | {s} · {f} · Contributor: {c} / Not adopted as true / Condition: {x} / Valid scope: {x} / Unknown | {s} · {f} · 기여자: {c} / 참으로 채택하지 않음 / 조건: {x} / 유효 범위: {x} / 알 수 없음 |
| CitationVersion{t,v} / CitationNow(v) | {t} v{v} / (now v{v}) | {t} v{v} / (현재 v{v}) |
| ClaimEvidenceChanged | Not current: cited evidence changed after this claim was recorded. Review needed. | 최신 아님: 이 주장을 기록한 뒤 인용 근거가 바뀌었습니다. 재검토가 필요합니다. |
| ReviewImpact ‡ | Review the impact | 영향 검토 |
| ClaimEvidenceUnavailable(n) | Evidence withdrawn/unavailable — {n} cited evidence item(s). Review needed. | 근거가 철회되었거나 쓸 수 없습니다 — 인용 근거 {n}개. 재검토가 필요합니다. |
| PrivateRevision{a,b} | Cited material revised: v{a} → v{b} (your Only-me material) — review needed | 인용 자료가 바뀌었습니다: v{a} → v{b}(나만 보는 내 자료) — 재검토 필요 |
| ClientStatementChanged | Not current: a client statement this claim interprets was corrected, or the client later superseded it. Review needed. | 최신 아님: 이 주장이 해석한 고객 진술이 정정되었거나 고객이 나중에 대체했습니다. 재검토가 필요합니다. |
| MeaningCorrected | A concept meaning this claim is linked to was corrected. | 이 주장과 연결된 개념 의미가 정정되었습니다. |
| ReviewHistory / ReviewEntry{prev,s,who,at} / ReviewResult(x) | Review history / {prev} → {s} · {who} · {at} / {x} | 검토 이력 / {prev} → {s} · {who} · {at} / {x} |
| ObjectionsHeading | Objections | 이의 |
| RelationsHeading / InvariantsHeading / InvariantSource(x) / InvariantApplicability(x) / ChangeHistory / ChangeVersion(v) / ChangeStatement(x) / ChangeReason(x) / ChangedBy{who,at} | Directed relations / Invariants / Source: {x} / Applicability: {x} / Change history / Version {v} / Statement: {x} / Reason: {x} / Changed by {who} at {at} | 방향 있는 관계 / 불변 조건 / 출처: {x} / 적용 범위: {x} / 변경 이력 / 버전 {v} / 진술: {x} / 이유: {x} / {who}님이 {at}에 바꿈 |
| MaterialsHeading / ShareAction / EmptyNone / EvidenceEmpty | Materials / Share / None yet / No evidence or claims yet. | 자료 / 공유 / 아직 없음 / 아직 근거와 주장이 없습니다. |
| EvidenceReliedOn(n) | Evidence and claims this relies on ({n}) | 이 판단이 기대는 근거와 주장 ({n}) |

나머지 표시 문장(`workbench.rs:1536–1608`의 고객 진술·의미 정정·팀 해석 줄 — 예: `Client statement {n}`, `Concept {c}, meaning {m}: linked v{a} (now v{b})`, `{TEAM_INTERPRETATION} of:` — 과 `Objections` :485–542의 표시 줄 — 예: `Target evidence: {title} v{n}`, `Corrected after objection: {a} → {b}; result {r}`, `No reason recorded`, `View previous state in review history`)도 같은 원칙으로 키를 만든다: 영어 값은 현재 문장과 글자까지 같고 한국어 값을 더한다. 이의 폼(`Raise objection`·`Maintain objection`·`Resolve objection`·`Ask AI about this objection` 등 `WorkbenchForm`/버튼)은 엔트리 8 범위라 그대로 둔다. 시각 문자열은 `workbench::utc`의 결과를 인자로 넘긴다(번역 안 함). 카탈로그 값에 `S-0x` 없음(T4).

**클래스(`@design-components`, `var(--ds-*)`만).** `context-summary`(surface-raised, ink-primary, body, radius md, padding space-5, DESIGN :82–87), `context-summary__section`, `context-views`(surface, ink-secondary, label, radius sm, padding space-2; 버튼은 `action-control--secondary`, 선택 `aria-pressed=true`에 primary 글자색·테두리, DESIGN :88–97), `claim-list`, `claim-record`(surface-raised, radius sm, padding space-4, 행 간격 space-2, DESIGN :98–103), `claim-record__row`, `detail-disclosure`(surface, radius sm, padding space-3; `__summary` 44px·list-item·방향 기호 `::before` ▸/열림 ▾; DESIGN :198–205), `empty-state`, `next-step`(테두리 왼쪽 space-1 primary, surface-raised), `area-status`(목록, 행 44px), `freshness`(meta 타이포 + 상태색은 기호·문장에만), `evidence-area`. 포커스 규칙(:635–642 위치의 묶음)에 `.detail-disclosure__summary`·`.context-summary a`·`.claim-record a`·`.area-status a`·`.next-step a`를 더한다(본문 링크는 `link-control` 클래스로 해결되면 그것으로).

**테스트(`web` SSR·단위, 영어·한국어).** 셸·라우터 하네스는 12.5 `test_support`·`a11y_shell_keyflow_tests` 모양.
- `overview_orders_next_step_summary_attention_and_area_status`: 바이트 위치 순서, 개요 핵심부(꼬리 앞)에 `<form`·`<input`·`<textarea`·`<select` 0. 가드: 순서를 바꾸면 실패.
- `next_step_takes_the_first_item_and_the_list_skips_it`·`…one_item_leaves_no_other_actions`·`…no_items_says_so`.
- `the_summary_keeps_every_server_section_and_item`: 판단·조건·이견·불확실성·접근 한계 항목과 `View claim` 링크가 모두 있고 href가 `/topics/{id}/evidence#claim-…`. 가드: 절 필터(예: "Disagreements" 제외)를 넣으면 실패. `…empty_topic_shows_one_empty_state`(양성 대조: 항목 하나면 빈 상태 없음).
- `claim_record_keeps_state_condition_and_limits_outside_the_disclosure`: 상태·`Condition:`·`Valid scope: Unknown`·재검토 줄·접근 한계가 `<details` 앞, 검토 이력은 `details[data-component=detail-disclosure]` 안. 가드: 한계 줄을 disclosure 안으로 옮기면 실패.
- `an_inaccessible_citation_is_a_count_without_a_name`: 비공개 자료 제목 없음, 개수 문장 있음(양성 대조: 접근 가능한 인용은 제목).
- `record_claim_opens_in_place_and_keeps_its_draft`: 토글 `aria-expanded`·`aria-controls`, 닫힌 상태에서 폼이 `hidden` 속성으로 남음(언마운트 아님), 제출 버튼 `Record claim`과 토글 이름이 다름.
- `topic_links_route_each_anchor_to_its_area`(Design Notes "앵커" 표 전체, 현재 영역별) · `nav_model`: 네 경로의 현재 영역·`return_to`, 목록에 없는 id의 같은 모델 · 주 흐름 네 링크가 모두 경로 링크이고 현재 영역 하나에만 `aria-current`(가드: 조각 링크로 되돌리면 실패) · `page_title`: `Evidence and claims · {t} · IdeaPot`, `Understanding and stance · {t} · IdeaPot`, `Decision · {t} · IdeaPot`/한국어.
- `header_facts_need_the_listed_topic`: facts id ≠ header 사안 → 목적·버전 없음; 거절 셸 → 없음; 양성 대조 → 있음. `freshness_states`·`content_views_mark_the_selection_in_text`.
- `workbench_not_found_is_the_coded_topic_refusal`: 매핑 함수가 `topic_read_refusal`에서 `Some(TopicUnavailable)`, 다른 오류는 `None`(가드: 매핑 제거 시 실패).
- `area_route_refusals_are_the_overview_refusal`: 세 새 경로의 거절 마크업이 개요 거절과 같다.
- `relied_evidence_is_closed_readonly_and_keeps_limits_visible`: 공개 기본 닫힘, 안의 주장 기록에 `<form` 0, 요약 줄에 접근 한계 개수, 위쪽 `context-summary`에 이견·조건·불확실성(가드: 요약을 공개 안으로 옮기면 실패). `understanding_and_decision_areas_mount_the_existing_panels`: `section#understanding[data-component=alignment-record]`·`section#decision[data-component=consensus-panel]`가 각 영역에 하나씩, 다른 영역에는 없음.
- 한국어: 개요·근거와 주장·이해와 입장·결정 영역의 소유부(요약·제자리 근거 공개)·header의 문구 전체 문장과 영어 카탈로그 값 부재(서버 문장과 엔트리 7 패널 내부는 fixture에서 제외를 명시).
- 기존 테스트 갱신: `routes.rs` `partial_perspective_tests` href 기대값, `breadth_depth.rs:575`, `official.rs:591`, `impact.rs:1190–1196·:1246·:1484·:1849`, `concept/relations` 테스트 :585–, `workspace_nav.rs` 테스트 :519–의 조각 링크 기대값, `a11y_shell_keyflow_tests`의 nav 링크 기대값(있으면), workbench 내부 테스트 중 `TopicWorkbench` 렌더에 기댄 것. `agreement.rs:1615`(`#claim-…`)는 `agreement.rs`가 그대로라 그대로 통과해야 한다.

**e2e 이전(`support.ts` 먼저, 스펙은 helper만).**

| helper | 바뀐 뜻 |
|---|---|
| `routes.evidence(t)`·`routes.understanding(t)`·`routes.decision(t)` 새 | 세 영역 경로 |
| `openTopic(page, t, settle = readyOverview)` | 개요; 기본 대기가 개요 준비로 |
| `openEvidence(page, t, settle = ready)`·`openUnderstanding(page, t, settle = readyUnderstanding)`·`openDecision(page, t, settle = readyDecision)` 새 | 각 영역 |
| `goToArea(page, area)` 새 | 지금 그 영역이 아니면 nav의 그 영역 링크를 눌러 이동하고 그 영역 준비를 기다림(이미 있으면 아무것도 안 함); 아래 복합 helper가 씀 |
| `ready`·`readyWorkbenchCursor`·`workbenchRoot` | 근거와 주장 영역 루트(`[data-area=evidence]`) |
| `readyOverview`·`readyDecision` 새; `readyUnderstanding`(:918) | 각 영역 루트 + 그 패널 준비 |
| `readyTopic`(:130) 삭제 | 한 페이지에 세 패널이 없음 — 호출처는 `readyDecision`(결정 흐름) 또는 `readyUnderstanding` |
| `readyDecisionHydrated`(:137)·`readyUnderstandingVersion`(:143)·`readyWithUnderstanding`(:151) | 작업 공간 루트 대신 그 영역 루트 |
| `topicCommit(kind)`(:550) | settle을 kind별 영역 준비로(`workbench`→`ready`, `understanding`→`readyUnderstanding`, `agreement`→`readyDecision`); 읽기 대기는 그대로 |
| `workbenchHeader` 삭제 | `contextHeader` 사용 |
| `reloadWorkbench`, `readAgainButton(page)` 새, `freshness(page)` 새 | header `Read again` + `read_topic_workbench` 응답 대기 |
| `contextSummary(page)`·`nextStep(page)`·`areaStatus(page)`·`reliedEvidence(page)` 새 | 개요·영역 부분 |
| `form(scope, "Record claim")` | 닫힌 주문형이면 `Record a claim` 토글을 열고 `form[aria-label=Record claim]`; 나머지 이름은 기존 disclosure |
| `itemByKey`·`attentionText(page)` 새 | 다음 한 걸음과 목록 둘 다 검색; 본문 포함/부재 단언은 `expect.poll(() => attentionText(page))` |
| `setupDecisionTopic`(:1242–1274) | `routes.decision(topic)`로 가서 `read_topic_workbench_reflected` 요청(프레임이 읽음)과 `readyDecision`을 기다림 |
| `agreeOnWording`(:1277–1316)·`submitUnderstanding`(:956)·`adoptKeyQuestions`(:946)·`officialize`(:1332) | 이해 단계 앞에 `goToArea(…, understanding)`, 결정 단계 앞에 `goToArea(…, decision)` |
| `openTopicAttention`(:1635–1643) | 개요 루트·실행 읽기 대기(결정 패널 대기 삭제 — 개요에 없음) |
| `settledTopicText`(:581–602) | 지금 영역에 있는 절만 기다림(실행·고객 중계 요약은 개요, 결정·문구 제안·재논의는 결정) |
| `check-helpers.mjs` RESERVED | `openEvidence`·`openUnderstanding`·`openDecision`·`goToArea` 추가, self-test 갱신 |

스펙(측정한 수: 근거와 주장 본문 선택자 35개 파일, 이해와 입장·결정 패널 43개 파일, 겹침 있음):
1. **열기 → `openEvidence`** (본문 작업만): `attachments`, `client-relay-interpretation`(본문 부분), `concept-correction`(본문 부분), `connector-credentials`, `connector-failures`, `facilitation-mode`, `live-updates`(작업 공간 부분), `offline-records`, `online-material`, `partial-perspective`, `sharing`, `smoke`, `topic-workbench`, `ai-stale`, `answer-reuse`(본문 부분), `attention-list`(작업 공간 부분), `objection-ai`(본문 부분), `scope-objection`(본문 부분).
2. **열기 → `openUnderstanding`**(이해와 입장 패널만): `alignment-stance:36,37`, `answer-reuse:300`, `breadth-depth:281`, `epic-facilitation-depth:553`, `expert-response:412`, `individualized-questions:456`, `objection:223`, `s07-reasons:127`, `sharing-defaults:64,267,310`, `stale:37,120,125,129`.
3. **열기 → `openDecision`**(결정 패널, 직접 열기): `client-relay:74,81,195`, `consensus:25,175,237`(이해 단계는 `goToArea`), `objection-ai:30,33,91,98`, `private-revision:35,38,41,121`, `execution-freeze:493`, `invariant-impact:181`, `withdrawal:48,53,55,92`, `premise-links:299–301`, `epic-officialization:115,119–121`, `epic-client-relay:124–126`, `kf2-demo:47`(`readyTopic` 대체), `artifact-update`·`execution-records`(support 고정 장치 경유).
4. **`setupDecisionTopic` 경유**(결정 화면에서 시작, 이해 패널을 쓰는 곳에 `goToArea`): `artifact-prd:73`, `client-relay-acceptance:84,289,462`, `client-relay-attention:50`, `client-relay-context:86`, `client-relay-correction:101`, `client-relay-interpretation:92`, `client-relay-record:75,330`, `client-relay-result-review:79,297,419`, `epic-artifacts-handoff`, `impact-review:10,309`, `officialization:6`, `reconsideration:361`, `wording-clarification:30`, `wording-refinement:66,190,298`. `openTopicAttention` 뒤 결정 패널을 쓰는 `concept-correction:220–263`·`scope-objection:168–173`·`client-relay-attention:61`·`client-relay-context:256`·`client-relay-correction:298`·`epic-artifacts-handoff:218–219`·`epic-client-relay:149`은 `openDecision`을 더한다.
5. **두 영역 이상 오감**(본문·이해·결정을 한 테스트에서): `client-relay-context`, `client-relay-correction`, `epic-artifacts-handoff`, `epic-client-relay`, `epic-officialization`, `impact-review`, `invariant-impact`, `kf2-demo`, `objection`, `officialization`, `premise-links`, `private-revision`, `s07-reasons`, `sharing-defaults`, `stale`, `withdrawal`, `consensus` — CLI 시드로 대신할 수 있는 UI 작성은 바꾸지 않고 영역 이동만 helper로.
6. **문구·대상 변경**: `Reload workbench` 직접 클릭(`attachments:185,275,488`, `client-relay-correction:348`, `client-relay-interpretation:409,548,631,648`, `objection:172`, `offline-records:182,210`, `online-material:178,430`, `sharing:74,183,218,232,257`, `stale:318`, `topic-workbench:332`, `invariant-impact:121,251`) → `readAgainButton`/`reloadWorkbench`; `Retry topic refresh`(`live-updates:92–95`) → `freshness` `Not current…` 보임 → `Read again` → 사라짐(같은 강도); `Read at`(`topic-workbench:43` → `freshness` `Up to date`; `private-revision:148–150` → 작업 공간 읽기 시각 정규화 삭제, 다른 패널 정규화 유지); `Core summary`(`kf2-demo:54`, `topic-workbench:189`) → `contextSummary`; `workbenchHeader`(`epic-officialization:169,253`, `live-updates:89,105`, `partial-perspective:183`, `private-revision:148`, `topic-workbench:59,196,309,317–319,392–401`) → `contextHeader`; href 값(`impact-review:178,183`, `kf2-demo:121`, `officialization:399`, `partial-perspective:133–136`) → `/topics/{t}/evidence#…`(`premise-links:55`의 `#claim-…`은 결정 화면 안 같은 페이지라 그대로); 범위 링크 문구(`epic-officialization:283`, `scope-objection:487`) → `Participation scope and objections`; `attention-list:433–442` `memberSections`(두 패널을 한 페이지에서 읽음) → 영역마다 `openUnderstanding`/`openDecision` 뒤 읽기.
7. **본문 링크 줄·조각 링크 삭제**: `app-shell:135`(같은 사안 다른 영역 본문 링크 → 개요 `Open Evidence and claims`), `app-shell:254–262`(결정 링크: 경로 `routes.decision(topic)`, 조각 없음, `Decision`에 `aria-current`, nav 닫힘·`#main-content` 포커스·문서 미재로드 표식 유지), `app-shell:267–276`(근거와 주장 링크: 경로 `routes.evidence(topic)`, `aria-current`, 같은 포커스 단언; 주석의 "section links" 문장 갱신), `impact-review:334–335`·`epic-officialization:241,587`(`#impact-review-link`) → nav `Impact`, `epic-artifacts-handoff:154` → nav `Artifacts`, `concept-meanings:95`(`#concepts-link`) → nav `Concepts`, `client-relay-attention:307`(사라진 줄의 형제 검사) 삭제 — 같은 테스트 :305–306이 `#client-relay-link`의 유일성을 계속 지킨다. `Sharing settings` 링크(`attention-list:264`, `sharing-defaults:109`)는 개요에 그대로.
8. **attention**: `artifact-attention`(`openTopicAttention`·`itemByKey`, :135·:332–333의 `attention(…)` 텍스트 단언 → `attentionText`), `attention-list:96,108`(개요에서면 `attentionText`), `client-relay-attention`.
수치: 67 spec files, `existing` 66, 스택당 189 tests(66/65/184에서 +1/+1/+5).

**새 스펙 `e2e/topic-screen.spec.ts`(테스트 5개, tracer 계정, CLI 시드).**
1. `the overview leads with the next step and the current context` — 1440×900: 다음 한 걸음·요약·필요한 행동·영역별 상태 순서(바운딩 박스 y), 개요 핵심부 입력 0, `expectExperienceFloor(main, { exclude: [attention, 임시 꼬리 절들, 비공개 AI, 공유], present: [다음 한 걸음 링크, Open Evidence and claims] })`, `expectPrimaryAction`, `reportDefaultViewBudget(…, "topic-overview", 주요 링크)`; 다음 한 걸음을 따르지 않고 nav로 다른 영역 이동 가능(비차단).
2. `summaries keep disagreements, conditions, uncertainty and access limits with their paths` — E2 fixture, 구성원 시점: 개요·근거와 주장·이해와 입장·결정 요약에 네 종류와 링크, 개요 링크 클릭 → 근거와 주장의 그 주장; 검토 이력 닫힘 상태에서 한계 줄 보임; `noLeaks(member, [비공개 자료 제목])` 네 영역; 양성 대조: 소유자에게 제목 보임.
3. `a claim is recorded from the form next to the claim list` — `openEvidence`: 토글 `aria-expanded=false`, 열기 → 첫 입력 포커스, 입력 → `Close` → 토글 포커스 → 다시 열기 → 입력 남음, `submitForm`(workbenchCommit) → 목록에 새 주장; `expectExperienceFloor`(소유부, 자료·폼 내부 제외), `reportDefaultViewBudget(…, "topic-evidence", 토글)`.
4. `the header keeps the content view and freshness across areas` — header 목적·`Purpose v1 · Topic v`·`Up to date`, `Official view` → nav `Evidence and claims` → 여전히 `aria-pressed=true`·공식 내용 → nav `Decision` → 여전히 공식; 작업 공간 읽기를 `page.route`로 한 번 실패 → `Not current…` + 화면 유지 → `Read again` → `Up to date`; `expectExperienceFloor(contextHeader)`.
5. `understanding and decision show the evidence they rely on without leaving` — `openUnderstanding`: 요약 → 닫힌 근거 공개 → 패널 순서, 패널에 입력을 쓰다가 공개를 열고 닫아도 입력 남음, 경로 그대로; `openDecision`: 결정 패널의 `Open premise`(전제가 있는 fixture) → 같은 경로에서 공개가 열리고 그 주장이 보임; 세 새 경로의 거절이 개요 거절과 같은 본문·접근성 트리(무작위 UUID·`not-a-topic`·남의 사안); `expectExperienceFloor`(영역 소유부, 패널 제외), `reportDefaultViewBudget(…, "topic-understanding", …)`·`(…, "topic-decision", …)`.

**남김(deferred-work).** S1 문장: "S-01 홈의 context-summary(사안마다 목적·내 상태·남은 것, 시안 s01 :132–137)는 12.6에서 하지 않았다. 사안 목록 읽기(`application/src/ports/topic.rs:20–25` `TopicListItem`, `TopicListItemWire`)에 목적과 구성원 상태가 없어 application·adapters(PG·Turso)·wire 변경이 필요하고 epic Boundaries 밖이다(사용자 결정 2026-11-13, 경계 예외 승인 뒤 다시 계획)." 그 밖: 개요 임시 꼬리(고객 중계 요약 18, 받은 전문가 요청 9, 실행 16)와 네 영역의 비공개 AI·공유(9) 및 그 예산 초과; 이해와 입장·결정 패널 내부와 영역 상태 줄의 내 상태, 판단별 근거 선별(7); 패널 자체의 다시 읽기·오류 표시를 header 최신 상태로 합치기(7); 남은 `"not found"` 비교 중 `workbench.rs:1341`(`submission_failure`, 폼 — 8 또는 locale-completion); `REVIEW_IMPACT`·`SCOPE_LINK` 상수의 표면 코드(16); 자료 원문 detail-disclosure의 열 때 재확인(15); `TopicFrame`의 범위 편입(9가 AI 절을 뺀 뒤); 근거와 주장 요약의 영역 맞춤(locale-completion).

**예산 예상([INFERENCE], 측정은 e2e 보고 줄).** 프레임의 비공개 AI 절이 질문 입력과 진행 방식 선택(`support.ts:641`·`:750`)을 늘 보이므로 네 영역 모두 "입력 ≤1"을 넘는다(엔트리 9까지). 개요는 핵심부만이면 범위 안으로 예상되나 실행·받은 전문가 요청·비공개 AI가 길이·버튼을 늘린다. 근거와 주장은 주장 수와 자료 절, 이해와 입장·결정은 패널 내용(엔트리 7)이 길이를 정한다. 2026-11-12 단일 화면 5,283px/40/29/68에서 화면마다 크게 줄 것으로 보지만 수치는 주장하지 않는다.

**규모.** `oversized`. 경로·프레임·header·요약·주장 기록·제자리 근거가 같은 읽기와 같은 AD-8 근거를 공유해 나누면 각 조각이 증명하지 못한다. B1 카탈로그·컨트롤·스타일(화면 무변경) → B2 네 경로·프레임·앵커·nav·거절 코드(옛 본문을 새 경로에서 그대로 그림) → B3 개요·header → B4 근거와 주장·주장 기록·이해와 입장·결정 영역 → B5 테스트·범위 → B6 e2e·문서. B2–B5는 같은 구현자가 이어서 하고 검증은 배치 명령대로 한다. B6의 e2e 이전은 약 60개 스펙 파일을 건드린다.

## Verification

메인 검증자가 배치 끝마다 실행한다. cargo는 대상을 이름으로 지정한다(워크스페이스 전체 `--list`, 넓은 `cargo test -p ideapot-server` 금지).

**Commands:**
- B1–B5 뒤 각각: `cargo check -p ideapot-web --features server --all-targets` 과 `cargo check -p ideapot-web --features web --target wasm32-unknown-unknown` — 성공.
- B1: `cargo test -p ideapot-web --features server --lib -- i18n controls` — 통과; `cargo xtask experience-check` — C3/C4 포함 `0 violations`.
- B2: `cargo test -p ideapot-web --features server --lib -- workspace_nav page_title topic_links refusal partial_perspective a11y_shell_keyflow` — 통과(12.5 셸 불변 포함, 조각 링크 테스트는 경로 링크 테스트로 바뀜).
- B3·B4: `cargo test -p ideapot-web --features server --lib -- overview context_summary context_header claim_record topic_areas workbench attention locale_ssr` — 통과.
- B5: `cargo test -p ideapot-web --features server --lib` — 통과(수치를 Notes에); `cargo xtask experience-check --self-test` — exit 0; `cargo xtask experience-check` — `0 violations`; `cargo xtask verify` — ALL GUARDS PASSED; `cargo fmt --check`; `cargo clippy --workspace --all-targets --features ideapot-adapters/pg,ideapot-adapters/turso -- -D warnings`; `cargo clippy -p ideapot-web --features web --target wasm32-unknown-unknown -- -D warnings` — 경고 0.
- B5 가드 제거 검사(하나씩 지우고 실패 확인 뒤 복원, Notes에 기록): 요약 절 필터, 한계 줄의 disclosure 밖 배치, 다음 한 걸음 건너뛰기, header facts의 id 대조, 작업 공간 `NotFound` 코드 매핑, 앵커 helper의 영역 판정(현재 영역별), 주 흐름 경로 링크의 `aria-current`, 제자리 근거 공개 위 요약, 주문형 폼의 숨김(언마운트로 바꾸면 초안 테스트 실패).
- B6: `npm --prefix e2e run check:helpers` — `0 violations in 67 spec files`; `npm --prefix e2e run check:helpers:self-test` — 통과; 12.2의 `--list` 명령 — `Total: 189 tests in 67 files`; PG compose e2e(README :1177) 다음 Turso compose e2e(README :1196) — 각각 `189 passed`, `[budget] topic-overview`·`topic-evidence`·`topic-understanding`·`topic-decision` 줄.

**Manual checks:**
- 완료 체크포인트 자료(아래)를 PG compose 앱에서 만든다.

## USER-DECISION DEFAULTS

1. **영역 구성.** 개요(`/topic/{id}`)와 근거와 주장(`/topics/{id}/evidence`, 새 경로)을 사안 프레임 layout 하나로 나눈다(UX-3 "일은 영역 화면에서", 12.5 deferred :454). 이해와 입장·결정 경로는 2로 같은 프레임에 더한다. 승인됨.
2. **이해와 입장·결정 지금 옮기기(사용자 결정 2026-11-13, 대안 채택; intent-contract에 반영됨).** 두 패널을 지금 props 그대로 `/topics/{id}/understanding`·`/topics/{id}/decision` 영역 화면으로 옮기고, 각 화면 위쪽에 context-summary와 제자리 근거 공개를 둔다. 개요에 임시로 남는 것은 고객 중계 요약·받은 전문가 요청·실행뿐이고, 비공개 AI·공유는 프레임(네 영역)에 있다. 패널 내부는 엔트리 7.
3. **S-01 홈 context-summary(STOP S1 — 사용자 결정 2026-11-13: 미룸).** 시안의 목적·내 상태·남은 것은 사안 목록 데이터(`ports/topic.rs:20–25`, `TopicListItemWire`)에 없어 application·adapters(PG·Turso)·wire 변경이 필요하다(epic Boundaries 밖). 이번에는 홈을 바꾸지 않고 Design Notes "남김"의 S1 문장을 deferred-work에 적는다.
4. **영역별 상태 줄.** 근거와 주장은 자료·주장·접근할 수 없는 근거 개수, 이해와 입장·결정은 영역 이름과 그 경로로 여는 링크만(내 상태는 엔트리 7). 승인됨.
5. **다음 한 걸음.** 사안 범위 attention 목록의 첫 항목(서버 정렬: 중요도 → 최근)을 그 항목 표현 그대로 맨 위에 두고 목록에서는 뺀다. 항목이 없으면 없다고 말한다. attention 읽기 훅만 나누고 항목 표현은 엔트리 20.
6. **요약 내용.** 서버 요약의 여섯 절을 문장 그대로 모두 보인다(개요·근거와 주장·이해와 입장·결정이 같은 컴포넌트). 절 제목은 서버 문장이라 영어로 남는다(locale-completion). 영역 맞춤 부분 요약은 절 구분 코드가 생긴 뒤.
7. **주장 기록 위치.** `Claims` 머리 줄에 `Record a claim` 토글, 폼은 그 아래·목록 위에서 같은 자리로 열린다(좁은 폭에서도 한 열). 대안: 넓은 폭에서 목록 오른쪽 두 번째 열.
8. **다른 작성 폼.** `Revise purpose`·`Propose invariant`·`Relate claims`·`Register material`은 근거와 주장 끝의 기존 상세 폼 그대로(엔트리 8·15가 규약 적용). 개요에는 폼이 없다.
9. **빈 상태 하나.** 목록마다의 "None yet"을 `EmptyState` 하나로, 근거·주장이 모두 없는 사안은 영역 전체를 빈 상태 하나 + 허용된 시작 행동으로, 개요 요약의 빈 절들은 한 줄로 합친다.
10. **최신 상태 하나.** header의 한 줄(`Up to date`/`Updating…`/`Not current…`)과 늘 있는 `Read again` 하나가 "Read at", "Reload workbench", 사안 갱신 실패 경고와 "Retry topic refresh", "Retry workbench"를 대신한다. 일시 실패에는 마지막 보기와 초안을 유지한다(deferred-work :67–70 해소).
11. **header 내용.** 목적, `Purpose v · Topic v`, 목적 변경 줄, 최신 상태(네 영역), context-views(개요·근거와 주장·결정). 관련 구성원은 개요 요약 안. 작업 모드는 엔트리 10.
12. **콘텐츠 뷰.** 사안별로 셸에 두어 영역 이동에 유지하고 사안이 바뀌면 탐색으로. 공식 뷰는 개요·근거와 주장에서 `OfficialContent`, 결정에서는 `OfficialContent` + 결정 패널.
13. **사안 안 링크 줄.** `← Topics`·`Impact review (S-09)`·`Artifacts (S-10)`·`Concepts and relations (S-06)`을 지우고(nav가 대신) `Sharing settings`만 개요 요약의 관련 구성원 옆으로 옮긴다(nav에 항목이 없음, 엔트리 18).
14. **표면 코드 상수.** S-02에 보이는 `Review the impact`·`Participation scope and objections`는 코드 없는 새 카탈로그 키를 쓰고, 다른 표면이 쓰는 `REVIEW_IMPACT`·`SCOPE_LINK`는 그대로 둔다.
15. **앵커 helper.** S-02·S-07·S-08 앵커로 가는 모든 앱 안 링크(attention·영향·고객 중계·개념·공식·AI 답변)를 한 helper로 영역 경로에 잇는다(Design Notes "앵커"). 다른 표면 파일은 링크 대상 줄만 바뀐다. 이해와 입장·결정 화면 안의 주장 링크는 같은 페이지의 제자리 근거로 풀린다.
16. **e2e.** 새 스펙 하나(테스트 5개)로 67 files / 189 tests, `existing` 66. 기존 스펙은 Design Notes "e2e 이전" 목록만.
17. **배치.** B1–B6, B2–B5는 한 구현자가 이어서.

**완료 체크포인트에서 사용자에게 보일 것.** PG compose 앱(배포 이미지)에서 오케스트레이터가 만든 자료를 `_bmad-output/initiative-ideapot-shared-context/epic-experience-conformance/screens/12.6/`에 둔다: (1) 개요 1440×900 화면 높이분과 전체 페이지, (2) 개요 390×844, (3) 근거와 주장 1440×900 기본(폼 닫힘)과 `Record a claim` 연 상태, (4) 근거와 주장 390×844, (5) 이해와 입장 1440×900(근거 공개 닫힘·열림)과 390×844, (6) 결정 1440×900(근거 공개 닫힘, `Open premise`로 연 상태)과 390×844, (7) E2 fixture 구성원 시점의 개요 요약(이견·조건·불확실성·접근 한계와 링크)과 그 링크로 간 주장 기록, (8) 공식 뷰를 고른 뒤 근거와 주장·결정으로 옮긴 header, (9) `ip_locale=ko` 개요·근거와 주장·이해와 입장·결정 1440 각 한 장. 함께: PG·Turso 두 스택의 `[budget] topic-overview`·`topic-evidence`·`topic-understanding`·`topic-decision` 줄(길이·입력·버튼·탭 정지 대 2,700/1/8/15, 임시 배치 때문의 초과 표시), 두 스택 `189 passed`, 임시 배치와 남김 목록, 가드 제거 검사 결과.
