---
title: '폼 규약 공용화: 일괄 검증, 첫 오류로 포커스, 조건부 필드의 점진 노출, 성공 뒤 새 항목으로 이동'
type: 'feature'
ticket: '8'
created: '2026-11-13'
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
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-experience-conformance/story-topic-screen-plan.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/DESIGN.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/architecture-ideapot-shared-context/architecture-ideapot-shared-context.md'
warnings: ['oversized']
deferred: []
---

표기: "확인"은 12.6이 커밋된 트리(`68b7f1d` feat, `35a4623` done; 사안 화면 재구성: `claim_record.rs`의 `ClaimsSection`·`ClaimRecord`, `workbench.rs`의 `WorkbenchForm { bare }`, `topic_frame.rs`, `topic-screen.spec.ts`)에서 다시 읽은 이름·줄이다(2026-11-13 재확인). 줄 번호는 길잡이이고 **이름으로 찾는다**. `baseline_revision`은 오케스트레이터가 채운다. "plan-only"는 이 계획이 새로 정하는 이름이다. 변경은 `web`·스타일시트·e2e·`xtask`·문서 안이다(도메인·application·adapters·wire·server·마이그레이션 변경 없음). 위험은 티켓의 `medium`에서 `high`로 올렸다: 가장 많이 쓰는 작성 폼을 `WorkbenchForm`에서 떼어 내며 결과 불명 재시도(같은 command id)와 충돌 뒤 초안 폐기 의미를 다시 만들고, 잘못되면 주장이 두 번 기록되거나 입력이 사라진다(AD-13).

<intent-contract>

## Intent

**Problem:** 사안 화면의 주장 작성 폼("Record claim", `claim_record.rs`의 `ClaimsSection` 안 `WorkbenchForm { mode: RECORD_CLAIM, bare: true }`)은 클라이언트 검증이 없어(`workbench_field_errors`에 주장 규칙 없음, `workbench.rs:2050–2109`) 서버가 첫 번째로 걸린 규칙 하나만 돌려주고(`application/src/services/workbench.rs:2625–2646`, `domain/src/claim.rs:273–283`), 오류 뒤 포커스가 움직이지 않으며, 확인 조건·검토 결과가 상태와 무관하게 늘 보이고, 성공 뒤 폼이 값이 채워진 채 열려 있고 새 주장은 다른 곳에 나타난다(change-ux-conformance-pilot-first §1.3 :44). 폼 마크업은 이전 세대 클래스와 카탈로그 밖 영어 리터럴이라 경험 단언·정적 검사 범위 밖이다(12.6 "소유 범위"). 뒤의 표면 엔트리(15, 7, 9, 11, 16, 17, 18)가 쓸 공용 폼 동작도 없다.

**Approach:** 12.3의 input-control·feedback-message와 기존 `command.rs`의 재시도 장치(`Retry`, `failure`) 위에 공용 폼 동작(plan-only `form.rs`: 필드 순서대로 모은 오류 목록, 첫 오류 포커스, 제출 결과의 분류와 카탈로그 문장, 주문형 폼의 성공 뒤 닫기·새 항목 포커스)과 공용 컨트롤 두 가지(plan-only `SelectControl`·`ChoiceGroup`)를 만들고, 주장 작성 폼을 `WorkbenchForm`에서 떼어 이 동작 위의 새 컴포넌트(plan-only `claim_form.rs`의 `RecordClaimForm`)로 옮긴다. 제출하면 클라이언트가 서버와 같은 규칙으로 모든 오류를 한 번에 보이고 첫 오류로 포커스를 옮기며(요청 없음), 확인 조건은 조건부 가정일 때만 보이고, 서버 commit 확인 뒤에만 폼을 닫고 초안을 비우며 새 주장 기록으로 포커스를 옮긴다. 검증 실패·서버 거절·충돌·결과 불명에서는 입력을 그대로 두고, 결과 불명은 같은 요청으로만 확인한다. 새 마크업은 DESIGN 클래스·공용 컨트롤·카탈로그(영어·한국어)이고 `experience-check` 범위에 들어간다. e2e는 `e2e/support.ts` helper 한 곳에서 새 동작을 단언하고, 새 스펙 하나가 일괄 오류·첫 오류 포커스·조건부 필드·성공 뒤 이동·응답 유실을 관찰한다.

## Boundaries & Constraints

**Always:**

- **서버 권위(AD-13).** 폼은 `submit_workbench`의 `Ok`를 받은 뒤에만 닫고 초안을 비우며 성공을 말한다. 클라이언트 검증은 서버 규칙의 거울일 뿐 판정을 바꾸지 않는다: 서버는 그대로 모든 규칙을 다시 검사하고, 서버 거절은 지금처럼 `SERVER_FIELD_ERRORS`(`workbench.rs`) 한 표로 필드에 잇는다(두 번째 표 금지).
- **일괄 검증.** 클라이언트가 알 수 있는 주장 규칙(본문 필요, 기여 형태 선택, 검증 상태 선택, 조건부 가정의 확인 조건, 검증된 사실의 검토 결과와 읽을 수 있는 근거, 고객 진술 인용 8개 이하)을 한 번에 모두 검사해 필드 순서대로 모든 오류를 보인다. 오류가 하나라도 있으면 요청을 보내지 않는다. 각 오류는 그 컨트롤의 `aria-invalid`와 `aria-describedby`로 이어지고, 폼에는 오류 개수를 말하는 feedback-message(`alert`) 하나가 있다. 폼은 `novalidate`다(브라우저가 한 번에 하나씩 띄우는 기본 검증을 쓰지 않는다).
- **첫 오류로 포커스.** 클라이언트 검증 실패와 필드에 이어진 서버 거절 뒤, 화면에 그려진 다음 필드 순서의 첫 오류 컨트롤(그룹이면 그 그룹의 첫 입력)로 포커스가 간다. 필드에 잇지 못한 실패(결과 불명·충돌·거절 문장만)는 포커스를 옮기지 않고 feedback-message가 알린다.
- **조건부 필드.** 조건부 필드는 그 조건일 때만 그려지고, 숨어 있는 동안 값은 초안에 남되 검증하지도 보내지도 않는다. 조건을 정하는 컨트롤의 힌트가 어떤 상태에 무엇이 필요한지 미리 말한다.
- **입력 보존.** 검증 실패·서버 거절·결과 불명·영역 이동·콘텐츠 뷰 전환·폼 닫기에서 초안이 남는다(12.6의 숨김이지 언마운트가 아님 유지). 초안이 지워지는 때는 commit 확인(그 내용이 기록된 주장이 됨)과, 충돌로 거절된 초안을 사용자가 header `Read again`으로 명시 폐기할 때(기존 의미)뿐이다.
- **결과 불명.** 같은 입력으로 다시 제출하면 보존된 요청을 그대로(같은 command id) 보낸다. 결과가 확인되기 전 입력을 바꿔 제출하면 새 요청을 만들지 않고 그 사실을 말한다(`command.rs` `Retry`의 규칙).
- **성공 뒤 이동.** 성공하면 폼이 닫히고(`aria-expanded=false`, 숨김), 여는 버튼 옆에 성공 feedback-message(`status`)가 보이며, 포커스는 곧바로 여는 버튼으로 갔다가 그 주장이 들어온 읽기가 화면에 적용되면 새 주장 기록(`li#claim-{id}`)으로 옮겨져 보인다.
- **카탈로그·로케일·AD-8.** 이 엔트리가 만드는 마크업의 모든 문구·접근성 이름은 `Msg`(영어·한국어)이고 표면 코드·저장·전송 용어가 없다. 영어 값은 계약이 바꾸라고 하지 않는 한 지금 문장과 같다(Design Notes "카탈로그"의 ‡만 바뀜). 서버 거절 문장은 그대로 보인다(epic-locale-completion). 근거 선택지는 지금처럼 읽기 모델의 인용 가능 자료(`citable`)만, 고객 진술 선택지는 번호·종류·날짜·기록자만 이름으로 쓴다(진술 본문 없음).
- **경험 바닥(차단).** 열린 주장 작성 폼(오류 표시 상태 포함)의 모든 입력·행동: 44px, DESIGN 대비, 3px 포커스 링, 보임. 새 모듈과 범위 항목의 정의되지 않은 토큰 클래스 0, 카탈로그 밖 문구 0. 기본 보기는 바뀌지 않는다(폼은 닫힌 채 시작).
- **e2e 규약.** 폼 열기·제출·성공 확인은 `e2e/support.ts` helper로만(12.2 R1–R8), 영어 고정. 기존 단언은 Design Notes "e2e 이전" 목록대로만 바꾸고 같은 강도를 유지한다.
- **배치 순서.** F1 → F2 → F3 → F4, 각 배치 끝 명령이 통과한 뒤 다음으로 간다.

**Never:** 도메인·application·adapters·wire·server·마이그레이션 변경(주장 규칙·메시지·`MessageCodeWire` 변형 추가 포함); S-02의 다른 작성 폼(`Review claim`, 이의 세 가지, `Revise purpose`, `Propose invariant`·`Revise invariant`, `Relate claims` — 엔트리 21)과 자료 폼(엔트리 15), 다른 표면의 폼에 규약 적용(각 표면 엔트리) — 그 폼들은 `WorkbenchForm`·`Controller`·`Recovery` 그대로; `command.rs`의 `Controller`·`Recovery`·`failure` 동작 변경(다른 표면이 씀); 기본 보기 구성·주문형 열기/닫기 규칙(12.6) 변경; 확인 조건 외 필드를 숨겨 기록할 수 있는 내용을 줄이기; 클라이언트 검증만 믿고 서버 거절 처리 생략; `serde_json::Value`; 새 `#[allow(clippy::…)]`/`#[allow(dead_code)]`; 기존 golden `.hex` 수정; 단언 약화.

## I/O & Edge-Case Matrix

| 상황 | 입력 / 상태 | 결과 |
|---|---|---|
| 처음 열기 | `Record a claim` | 폼(`form[aria-label=Record claim][novalidate]`)이 같은 자리에 열리고 `Claim body`에 포커스(12.6 그대로). 필드 순서: `Claim body` → `Contribution form` → `Verification state`(힌트) → [`Confirmation condition`] → `Review result` → `Valid scope` → `Readable evidence`(그룹) → [`Client statements this claim interprets (optional)`](진술이 있을 때, 지금 규칙) → `Record claim`·`Close`. 확인 조건 없음 |
| 조건부 필드 | `Verification state` = `Conditional assumption` → 조건 입력 → `Uncertainty` → 다시 `Conditional assumption` | 조건부 가정일 때만 `Confirmation condition`이 보임; 바꿨다 돌아오면 입력한 값 그대로; `Uncertainty`로 제출하면 요청의 `condition`은 `null` |
| 일괄 오류 | 본문 비움, 형태 `Claim`, 상태 `Conditional assumption`, 조건 비움 → 제출 | 요청 없음. `alert` `Not submitted: 2 fields need attention.`; `Claim body`·`Confirmation condition`이 `aria-invalid=true`이고 설명이 `Claim body is required`·`A confirmation condition is required for a conditional assumption`; 포커스 `Claim body` |
| 첫 오류는 순서로 | 위에서 본문만 채워 다시 제출 | `Not submitted: 1 field needs attention.`, 포커스 `Confirmation condition` |
| 검증된 사실 | 본문·형태·`Verified fact`, 검토 결과·근거 없음 | 요청 없음, `Review result`(`A review result is required for a verified fact`)와 `Readable evidence` 그룹(`A verified fact requires readable evidence`) 두 오류, 포커스 `Review result` |
| 인용 초과 | 고객 진술 9개 선택 | 그 그룹 오류 `Cite at most 8 client statements.`, 요청 없음 |
| 오류 고치기 | 오류 필드를 고침 | 그 필드의 오류가 사라지고 요약 개수가 줄며 0이면 요약이 없어짐 |
| 서버 거절(필드) | 열어 둔 사이 인용 자료가 철회됨 → 제출 | `Not committed: Withdrawn or unavailable material cannot be cited as evidence. Your inputs are retained.`, `Readable evidence` 그룹 오류, 포커스 그 그룹 첫 입력, 입력 그대로 |
| 충돌 | 근거 v3을 고른 사이 v4가 됨 → 제출 | `Not committed: Context changed since you loaded it; reload to compare. Your inputs are retained.`(지금 문장); header `Read again`을 누르면 초안이 비워지고 폼은 열린 채(지금 의미, `stale.spec.ts`) |
| 결과 불명 | 응답 유실 | `Outcome unknown: the result could not be confirmed. Your inputs are retained; submit again to confirm (the same request is reused).`, 폼 열린 채 입력 그대로, `Read again`·영역 이동 뒤에도 그대로 |
| 불명 뒤 확인 | 입력 그대로 다시 제출 | 보존된 요청과 바이트까지 같은 요청, 같은 `target_id`, 주장 하나; 성공 처리(아래) |
| 불명 뒤 수정 | 본문을 바꿔 제출 | 요청 없음, `The earlier submission is not confirmed yet. Submit it unchanged to confirm it before changing anything.`; 원래대로 되돌려 제출하면 위 확인 |
| 제출 중 | 응답 대기 | 버튼 `Recording…`(중복 실행 없음), 입력 비활성 |
| 성공 | 유효한 입력 → 제출 → `Ok` | 폼 닫힘(토글 `aria-expanded=false`), 토글 옆 `status` `Claim recorded.`, 포커스 토글 → 새 읽기가 적용되면 `li#claim-{target_id}`(화면 안); 다시 열면 모든 필드 빈 값·`Choose explicitly`, 조건 숨김, 성공 문장 사라짐 |
| 성공했으나 새 읽기 실패 | 작업 공간 읽기 일시 실패 | 폼 닫힘·성공 문장·포커스는 토글에 머묾, header `Not current…`(12.6); 다음 읽기에 그 주장이 들어오면 포커스가 옮겨감 |
| 거절된 사안 | 제출 시 사안 접근 상실(코드 거절) | `Topic unavailable`(카탈로그), 입력 그대로; 프레임의 거절 처리(12.6 epoch)는 그대로 |
| 공식 뷰 전환 | 작성 중 `Official view` → `Exploration view` | 초안·선택 그대로(12.6 `topic-workbench.spec.ts:216–242`) |
| 한국어 | `ip_locale=ko`(SSR) | 라벨·선택지 라벨·힌트·오류·요약·성공·결과 불명 문장이 한국어; 선택지 `value`는 서버 토큰(영어) 그대로; 영어 카탈로그 값 없음(서버 거절 문장 제외) |
| 좁은 폭 | 390×844 | 한 열, 같은 순서와 포커스 동작 |
| 정적 검사 | `cargo xtask experience-check` | `form.rs`·`claim_form.rs` 포함 0 violations |

</intent-contract>

## Code Map

- `crates/web/src/claim_record.rs`(396줄) — 확인: `ClaimsSection` :316–396(토글 `ActionControl` :335–350 — `focus_first_field_when_shown`/`focus_element_when_settled`, 숨김 영역 `div#record-claim-form` :352, `WorkbenchForm { mode: RECORD_CLAIM, bare: true, viewed_version: data.purpose_version, … oncommitted: workbench_revision += 1 }` :353–363 → `RecordClaimForm`으로, `Close` :364–372, 목록 :374–393), `ClaimRecord`의 `li#claim-{id}.claim-record` :212–215(`tabindex="-1"` 추가), `use` 줄 :16(`RECORD_CLAIM` 제거). 범위 안(`Both`).
- `crates/web/src/workbench.rs`(4861줄, 범위는 이름 붙은 항목만) — 확인:
  - `submit_workbench` :156–197(`.map_err(|error| ServerFnError::new(error.to_string()))` → 코드 거절 매핑), `workbench_read_failure` :114–122(`WorkbenchError::NotFound` → `routes::topic_refused`; 이름을 `workbench_failure`로 바꿔 읽기·제출이 함께 씀).
  - 모드 상수 :345–361(`RECORD_CLAIM` :348 — 컷오버 뒤 쓰는 곳이 없으면 삭제; `IF_PREMISE` :359 옆에 서버 토큰 상수(plan-only `VERIFIED_FACT`·`CONDITIONAL_ASSUMPTION`·`UNCERTAINTY`·`FORM_CLAIM`·`FORM_OPINION`·`FORM_INSIGHT`)를 더해 범위 밖에 둔다 — 12.6의 `IF_PREMISE` 선례, CONVENTIONS :174–177).
  - `Fields`·`value`·`optional` :1365–1372, `field_error_id` :1401, `FieldError`·`TextField`·`Choice` :1415–1480(이전 세대, 다른 모드가 계속 씀 — 바꾸지 않음).
  - `submission_failure` :1529–1547(다른 모드용, 그대로; 12.6 deferred의 `"not found"` 비교는 주장 폼 경로에서만 해소).
  - `citable` :999, `initial_evidence` :1553–1586·`initial_citations`/`current_client_citations` :1601–1631(주장 기록 분기 제거 — Review claim만 남음), `CLIENT_STATEMENTS`·`CITATIONS_LEGEND`·`CITATIONS_HELP`(“(S-11)” 포함)·`MAX_CITED_STATEMENTS`·`TOO_MANY_STATEMENTS` :1589–1595, `cited` :1636–1644(재사용), `statement_choice` :1673–1692·`StatementCitations` :1696–1731(Review claim 전용으로 남음).
  - `SERVER_FIELD_ERRORS` :1733–1878(한 표 유지 — 주장 필드 항목 :1800–1840을 새 폼이 같은 표로 읽는다), `renders_field` :1940–1997(`"Record claim"` 팔 :1965–1974 삭제), `server_field_errors` :1999–2014, `workbench_field_errors` :2081–2140.
  - `WorkbenchForm` :2142–2654: 주장 기록 분기 삭제 — 초기화 :2212, `offers_citations` :2270, 인용 :2291, 동작 :2318, 필드 묶음 :2590–의 `if mode == "Record claim"`, `bare` prop :2160–2162·:2645–2647(쓰는 곳이 주장 기록뿐 → 삭제). Review claim·이의 해결의 근거·인용 필드는 그대로.
  - 테스트(:2656–): `server_errors_link_only_exact_messages_to_rendered_fields` :2666–(목록의 `"Record claim"` :2675 → 새 폼의 필드 판정으로), `"Record claim"`을 렌더하는 테스트 :3639·:4142–4161·:4350·:4564(새 폼 테스트로 옮기거나 Review claim 행만 남김).
- `crates/web/src/command.rs`(398줄, 범위 밖) — 확인: `CONFLICT` :27, `Failure`·`failure` :29–52(주장 폼은 먼저 `refusal::topic_read_refusal`로 코드 거절을 보고 나머지에 `failure`를 쓴다), `Command`·`retained` :127–140, `Retry` :146–214(`submit`은 결과 불명이면 `None`, `recover`는 보존된 요청 그대로, `reloaded`는 충돌만 잊음), `use_retry` :226–238. `Controller`·`Recovery`·`OutcomeLine` :250–398은 다른 표면(`artifacts.rs`, `client_relay/*`)이 쓰므로 바꾸지 않는다. `Retry`에 "결과 불명이면 바뀌지 않은 후보만 복구" 메서드 하나를 더할 수 있다(Design Notes "공용 폼 동작").
- `crates/web/src/refusal.rs` — 확인: `topic_read_refusal` :35–47(코드로만 판정), `Refusal`.
- `crates/web/src/controls.rs`(589줄, 범위 안) — 확인: `ActionControl` :34–(`submit`·`busy`·`busy_label`), `InputControl` :105–(`label for`, `{id}-hint`·`{id}-error`를 `aria-describedby`로, `aria-invalid`, `onmounted`; `required`는 쓰지 않는다), `FeedbackMessage` :186–210(error·warning은 `alert`, success·info는 `status`; 기호는 스타일시트 `::before`라 요소 텍스트는 문장뿐 — e2e `toHaveText`가 문장 그대로 맞음), 테스트 :251–. 여기에 `SelectControl`·`ChoiceGroup`(plan-only)를 더한다.
- `crates/web/src/section_scroll.rs`(74줄) — 확인: `focus_first_field_when_shown` :38, `focus_element_when_settled` :45(새 주장 포커스에 그대로 씀). 첫 오류 포커스 helper(plan-only `focus_first_invalid_when_drawn`)를 같은 모양으로 더한다.
- `crates/web/src/i18n.rs`(1244줄) — 확인: `Msg`, `EXAMPLES`·`example_index`, 영어 고정 표 테스트(이름으로 찾음); `i18n/en.rs`(`StatementKind*` :228–236, `CitationVersion`·`CitationNow` :208–209, `EmptyNone` :300, `RecordClaimOpen`·`FormClose` :196–197), `i18n/ko.rs`.
- `crates/web/src/home.rs` — 확인: 주문형 폼과 `FeedbackMessage` 결과 줄 선례(`OpenOutcomeMessage`, 포커스 효과). 바꾸지 않음.
- `crates/web/src/topic_screen_tests.rs` — 확인: `record_claim_opens_in_place_and_keeps_its_draft` :538–, :561–562가 `aria-label="Record claim"`과 `>Record claim</button>`을 단언(`ActionControl`의 버튼 마크업에 맞춰 갱신, 같은 강도).
- `crates/web/src/locale_ssr_tests.rs` — 한국어 SSR 테스트 자리(선례).
- 읽기 전용 확인: `application/src/services/workbench.rs:2615–2669`(주장 기록 검사 순서와 문장), `domain/src/claim.rs:266–290`(`validate`: 검증된 사실은 근거·검토 결과, 조건부 가정은 조건; 조건·검토 결과는 어느 상태에서도 받음), `wire/src/workbench.rs:193–197`(`WorkbenchResultWire { target_id, cursor }` — 주장 기록이면 새 주장 id).
- `style/tailwind.css` — 확인: `.input-control*` :504–546, `.feedback-message*` :547–581(기호 `::before`), 포커스 묶음 :1049–(`.input-control__field:focus-visible` 포함), `.empty-state` :940. 새 클래스는 `@design-components`에 `var(--ds-*)`만.
- `xtask/src/experience.rs` — 확인: `SCOPE` :67–190(`claim_record.rs` :152–156 `Both`, `workbench.rs` 항목 목록 :167–179), 규칙 머리말 :1–22(T2: 다른 속성의 문장 같은 값, T3: `rsx!` 밖 리터럴 — 서버 토큰은 범위 밖 상수로).
- e2e — 확인: `support.ts` `evidenceLegacyParts` :81–84(`root.locator("form")` 전부 제외 → 주장 작성 폼은 제외하지 않게), `form` :595–613(`RECORD_CLAIM` 토글 열기·첫 입력 포커스 — 그대로), `SubmitWait`·`submitForm` :616–658(폼 안 `Committed.` 단언 → 주장 기록 분기), `workbenchCommit` :662, `topicCommit` :671–674, `attributeStatusCommit` :685, `commit` :693–695, `workbenchUnknown` :2022, `statementCitations` :2031, `commitWorkbench` :2069–, `loseNextResponse` :2193–, `seedTopic` :1161, `workbench(…)` CLI :775; `check-helpers.mjs` RESERVED :13; `playwright.config.ts` `testMatch` :5, 프로젝트 :8–11.
- 문서 — 확인: README :404–421(experience-check 범위), :1075(`67 spec files and 189 tests`), :1079(`topic-screen.spec.ts` 설명), :1137(`existing` 66), :1380–1384(검증 오류 문단), :1386–1398(고객 진술 인용 문단, "(S-11)"), :1182·:1201(PG·Turso compose); CONVENTIONS :166–177(범위 목록과 `WorkbenchForm` 모드 상수 문장), :214–(Topic screen, :246– 주문형 폼); deferred-work :466–477(12.6 절, :473 `submission_failure`).
- 계약 — 확인: epic E5 :29와 Notes :81(폼 규약은 S-02 주장 작성 폼에서 증명); EXPERIENCE input-control :156, feedback-message :154, Error :191, Interaction Primitives :205·:208, Accessibility Floor :218–220; DESIGN input-control :191–197·:292, feedback-message :165·:290, 목표 크기 :259; AD-13 :135–139; change §1.3 :44.

## Tasks & Acceptance

**Execution:**

- [ ] **F1** `crates/web/src/i18n.rs`·`i18n/en.rs`·`i18n/ko.rs` — Design Notes "카탈로그" 키, `EXAMPLES`·`example_index`, 영어 고정 표에 ‡ 아닌 새 키. `crates/web/src/controls.rs` — `SelectControl`·`ChoiceGroup`(Design Notes "컨트롤")와 단위 테스트. `style/tailwind.css` — Design Notes "클래스"와 포커스 묶음.
- [ ] **F2** `crates/web/src/form.rs`(새, plan-only) — Design Notes "공용 폼 동작"과 단위 테스트. `crates/web/src/section_scroll.rs` — `focus_first_invalid_when_drawn`. `crates/web/src/command.rs` — 필요하면 `Retry::resubmit`(plan-only, Design Notes)과 테스트. `crates/web/src/workbench.rs` — `workbench_read_failure` → `workbench_failure`(읽기·`submit_workbench` 둘 다), 서버 토큰 상수, `SERVER_FIELD_ERRORS`에서 메시지 → 주장 필드를 찾는 함수(plan-only `claim_server_field`, 표는 하나). `crates/web/src/lib.rs` — 모듈.
- [ ] **F3** `crates/web/src/claim_form.rs`(새, plan-only) — `RecordClaimForm`(상태)·`RecordClaimFormView`(SSR 시험용 순수 렌더)·`ClaimDraft`·`ClaimField`·`validate`·`record_claim_action`(Design Notes "주장 작성 폼"). `crates/web/src/claim_record.rs` — `ClaimsSection`이 `RecordClaimForm`을 쓰고 성공 처리(닫기·성공 문장·포커스), `ClaimRecord` `li`에 `tabindex="-1"`. `crates/web/src/workbench.rs` — 주장 기록 분기·`bare`·`RECORD_CLAIM` 삭제, 옮긴 테스트 정리. 테스트: Design Notes "테스트"(영어·한국어). `xtask/src/experience.rs` — `SCOPE`에 `form.rs`·`claim_form.rs`(`Both`).
- [ ] **F4** `e2e/support.ts`·`e2e/form-conventions.spec.ts`(새, 테스트 3개)·`e2e/playwright.config.ts` `testMatch`·Design Notes "e2e 이전"의 스펙들. `README.md`(:404–421 범위, :1075 `68 spec files and 192 tests`와 새 스펙 설명, :1079 `topic-screen.spec.ts` 설명의 주장 기록 줄, :1137 `existing` 67, :1380–1384 일괄 오류·첫 오류 포커스·조건부 확인 조건·성공 뒤 닫기, :1386–1398의 "(S-11)" 없는 도움말 — 주장 작성 폼만), `CONVENTIONS.md`(:166–177 범위 목록과 모드 상수 문장, 새 "Form conventions" 절), `deferred-work.md`(Design Notes "남김").
- [ ] 각 배치 — Implementation Notes(한국어)에 바꾼 파일과 계획 밖 결정.

**Acceptance Criteria:**

- Given 완료 트리, when `cargo xtask experience-check`·`cargo xtask verify`를 돌리면, then 새 범위 포함 0 violations이고 ALL GUARDS PASSED다.
- Given PG·Turso compose e2e, when 전체를 돌리면, then 스택마다 `192 passed`(68 files)이고 `form-conventions.spec.ts`가 일괄 오류·첫 오류 포커스·조건부 필드·성공 뒤 닫기와 새 주장 포커스·응답 유실의 입력 보존과 같은 요청 확인을 관찰한다.
- Given 기존 스위트, when 같은 실행에서 보면, then 바뀐 단언은 Design Notes "e2e 이전" 목록뿐이고, UI로 주장을 기록하는 기존 13개 스펙 파일과 새 스펙이 `submitForm`의 주장 기록 분기(닫힘·성공 문장·새 주장 포커스)를 통과한다.
- Given 한국어 로케일, when `web` SSR 테스트가 오류가 있는 주장 작성 폼과 성공 문장을 렌더하면, then 이 엔트리 소유 문구가 한국어이고 영어 카탈로그 값이 없다.
- Given `git diff --name-only <baseline>`, when 확인하면, then `crates/{domain,application,adapters,wire,server}`·마이그레이션 변경이 없다.
- Given 근거와 주장 화면, when 주장 작성 폼을 열고 다른 S-02 폼(`Review claim`·이의 세 가지·`Revise purpose`·불변 조건·`Relate claims`)을 쓰는 기존 e2e와 단위 테스트를 돌리면, then 이름이 `Record claim`인 폼은 화면에 하나(새 폼)뿐이고 다른 폼들의 동작과 문장은 그대로다(`WorkbenchForm`의 주장 기록 분기·`bare` 제거는 클린 컷오버로 Tasks F3).

## Implementation Notes

## Plan Change Log

- 2026-11-13 계획 결정: 사용자 (c) 선택(Main 전달) — STOP S1(S-02의 나머지 작성 폼 담당 없음)은 새 엔트리 21 "S-02의 나머지 작성 폼을 폼 규약으로"로 닫혔다(tickets.toml: `after = [8]`, 표 순서 8 바로 뒤·15 앞, 19는 `after = [10, 21]`, 13의 after에 21 추가; epic Notes Decision 줄). 이 계획의 범위는 주장 작성 폼 그대로이고, `Review claim`·이의 세 가지·`Revise purpose`·`Propose/Revise invariant`·`Relate claims`는 엔트리 21이 `form.rs`·`SelectControl`·`ChoiceGroup` 위로 옮긴다. 반영: Never 문구, Design Notes "남김"(deferred-work의 S1 문장 대신 엔트리 21 지시), USER-DECISION 1–13 승인 표시, STOP S1 절 → 해소 기록. 같은 전달로 USER-DECISION 기본안 13개 모두 그대로 승인.

## Review Triage Log

## Design Notes

**공용 폼 동작(`form.rs`, 범위 안).** 뒤 엔트리가 같은 동작을 쓰는 단위다. `command.rs`의 `Retry`·`failure`(재시도·실패 분류)와 `controls.rs`(input-control·feedback-message) 위에 놓고, 두 번째 재시도 규약을 만들지 않는다.

```
pub(crate) struct Issue<F> { field: F, message: Msg }      // F: 폼의 필드 enum, 선언 순서 = 화면 순서
pub(crate) struct Issues<F>(Vec<Issue<F>>)                  // 필드 순서로 정렬된 목록; first(), message_of(F), clear(F), len()
pub(crate) enum FormStatus {                                // 폼 아래 feedback-message 하나로 그려짐(FormStatusLine)
    Invalid(usize),            // 클라이언트 검증 실패 → FormInvalid(n), Error
    Rejected(String),          // 서버 거절 문장(그대로) → FormRejected(text), Error
    Conflict(String),          // 충돌(같은 문장 모양) — 명시 다시 읽기가 초안을 폐기
    Unknown,                   // 결과 불명 → FormUnknown, Error
    UnconfirmedEdited,         // 불명 뒤 입력이 바뀐 제출 → FormUnconfirmedEdited, Warning
    TopicUnavailable,          // 코드 거절 → FormTopicUnavailable, Error
}
pub(crate) fn classify(error: &ServerFnError) -> FormStatus // topic_read_refusal(코드) 먼저, 그다음 command::failure
pub(crate) struct OnDemand { open: bool, recorded: Option<Uuid>, focus_pending: Option<Uuid> }
  // opened(): open=true, recorded=None ; closed(): open=false ; committed(id): open=false, recorded=Some(id), focus_pending=Some(id)
  // focus_applied(): focus_pending=None — 순수 상태, 단위 테스트 대상
```

- 제출 결과의 처리(plan-only `settle`)는 한 곳이다: `Ok` → 초안 초기화·`Retry::succeeded`·`OnDemand::committed`; `Err` → `classify` 결과를 상태로, 초안 유지, `Retry::failed`. 충돌 뒤 `reload_generation`이 바뀌면 `Retry::reloaded`와 함께 초안·오류·상태를 비운다(지금 `WorkbenchForm` :2184–2209 의미).
- 결과 불명 뒤 제출: 후보 요청의 `action`이 보존된 요청의 `action`과 같으면 `Retry::recover()`(같은 command id·같은 바이트), 다르면 보내지 않고 `UnconfirmedEdited`. `Retry`에 이 판정을 메서드(plan-only `resubmit(candidate) -> Result<T, Edited>`)로 더하면 `command.rs` 테스트에 넣는다. `Command`는 `WorkbenchCommandWire`에 구현한다(`artifacts.rs:668` 모양).
- 첫 오류 포커스: 상태가 `Invalid` 또는 필드에 이어진 `Rejected`로 바뀐 렌더 뒤 `section_scroll::focus_first_invalid_when_drawn("record-claim-form")` — 두 animation frame 뒤 컨테이너 안 문서 순서로 첫 `input|select|textarea[aria-invalid="true"]` 또는 오류가 있는 그룹의 첫 입력에 `focus()`(`focus_first_field_when_shown` :38 모양).
- 조건부 필드: 렌더는 평범한 `if`, 검증과 요청 조립은 같은 술어(plan-only `ClaimField::Condition.shown(&draft)`) 하나로 판정해 "보이면 검사·전송, 숨으면 둘 다 안 함"이 갈라지지 않게 한다.
- 성공 뒤 이동: 폼 컴포넌트는 `oncommitted: EventHandler<Uuid>`(새 `target_id`)를 부른다. `ClaimsSection`이 `OnDemand::committed(id)` 후 `focus_element_when_settled("record-claim-toggle")`, 그리고 `data.claims`에 그 id가 있는 렌더에서 `focus_element_when_settled("claim-{id}")`와 `focus_applied()`(읽기 하나에 한 번). 토글을 다시 누르면 `opened()`가 성공 문장과 대기 중 포커스를 지운다.

**컨트롤(`controls.rs`).**
- `SelectControl { id, label, options: Vec<(String /*value*/, String /*label*/)>, value, placeholder, hint, error, onchange, onmounted }` → `div.input-control[data-component=input-control]` > `label[for]` + `select.input-control__field`(첫 `option value=""`는 `placeholder`) + `{id}-hint`·`{id}-error`(`InputControl`과 같은 `aria-describedby`·`aria-invalid` 규칙).
- `ChoiceGroup { id, legend, hint, error, children }` → `fieldset.choice-group[data-component=input-control][aria-describedby]` > `legend.input-control__label` + 힌트 + children + 오류 `p#{id}-error.input-control__error`; 오류가 있으면 그룹 첫 입력이 포커스 대상이다. `CheckOption { id, label, checked, onchange }` → `label.choice-group__option` > `input.choice-group__check[type=checkbox]` + 텍스트. 체크박스 자체가 44×44 목표·경계 대비 3:1·3px 포커스 링을 가진다(`expectExperienceFloor`가 `input` 상자를 잰다, `e2e/support.ts:428–443`); 체크 상태는 색만이 아니라 체크 표시 형태로도 보인다(DESIGN :278 원칙).

**주장 작성 폼(`claim_form.rs`).**
- `ClaimField` 선언 순서 = 화면 순서: `Body, Form, State, Condition, ReviewResult, Scope, Evidence, Citations`. 각 필드의 컨트롤 id는 `record-claim-{slug}`(plan-only).
- `ClaimDraft { body, form, state, condition, review_result, scope: String, evidence: Vec<MaterialCitationWire>, citations: BTreeMap<u64, u64> }` — 문자열 키 `Fields` 대신 타입 있는 초안. 근거 인용은 고른 순간의 버전을 고정하고 라벨은 `CitationVersion` + 버전이 바뀌었으면 `CitationNow`(지금 `Pilot prep meeting memo v3 (now v4)` 그대로). 인용 가능하지 않게 된 자료의 고정 인용은 화면에 없더라도 초안에 남아 서버 거절로 알려진다(지금과 같음).
- `validate(&ClaimDraft) -> Issues<ClaimField>`: 서버 순서와 문장의 거울(`application/src/services/workbench.rs:2625–2646`, `domain/src/claim.rs:273–283`) — 본문 공백이면 `ClaimBodyRequired`; 형태 없음 `ClaimFormRequired`; 상태 없음 `ClaimStateRequired`; 조건부 가정이고 조건 공백 `ClaimConditionRequired`; 검증된 사실이고 검토 결과 공백 `ClaimReviewResultRequired`; 검증된 사실이고 근거 0 `ClaimEvidenceRequired`; 인용 > `MAX_CITED_STATEMENTS` `ClaimTooManyCitations`. 조기 반환 없음.
- `record_claim_action(&ClaimDraft) -> WorkbenchActionWire::RecordClaim`: `condition`은 조건부 가정일 때만 `optional`, `scope`·`review_result`는 지금처럼 `optional`, `interprets`는 `cited`, `form`·`state`는 선택지 `value`(서버 토큰 상수).
- 서버 거절의 필드: `SERVER_FIELD_ERRORS`의 정확한 문장 일치로 `ClaimField`를 찾고(표 하나, `workbench.rs`의 함수), 찾으면 그 필드 오류 = 서버 문장, 상태 `Rejected(서버 문장)`.
- 마크업: `form#record-claim-form-element[aria-label=RecordClaimFormName][novalidate][aria-describedby=record-claim-status]` > `p.type-meta`(`ClaimAudienceNote`) → `InputControl`(본문, multiline) → `SelectControl`(형태) → `SelectControl`(상태, 힌트 `ClaimStateHint`) → [`InputControl`(확인 조건, multiline)] → `InputControl`(검토 결과, multiline) → `InputControl`(유효 범위) → `ChoiceGroup`(근거; 인용 가능 자료가 없으면 `EmptyNone` 한 줄) → [`ChoiceGroup`(고객 진술, 힌트 `ClaimCitationsHelp`)] → `div.action-row` { `ActionControl`(Primary, submit, `RecordClaimSubmit`, busy `RecordClaimWorking`) } → `FormStatusLine`(`record-claim-status`). 제출 중에는 필드를 감싼 `fieldset`(테두리 없는 `form-fields` 클래스)이 `disabled`. `Close`는 지금처럼 `ClaimsSection`이 폼 밖에 둔다.
- 라이브 갱신: 사용자가 손대지 않은 초안은 새 자료·진술 목록을 그대로 따른다(지금 `dirty` 의미); 손댄 초안은 고정 버전을 지킨다.

**카탈로그(새 키, 영어 / 한국어).** 영어는 지금 문장과 같고 ‡만 바뀐다(이유를 함께 적음). 선택지의 `value`는 서버 토큰이라 번역하지 않는다.

| 키 | English | 한국어 |
|---|---|---|
| FormInvalid(n) | n=1: `Not submitted: 1 field needs attention.` / 그 밖: `Not submitted: {n} fields need attention.` | 제출하지 않았습니다: 고칠 항목이 {n}개 있습니다. |
| FormRejected(t) | Not committed: {t}. Your inputs are retained. | 기록하지 않았습니다: {t}. 입력은 그대로 두었습니다. |
| FormUnknown ‡(“workbench” 삭제, E6 저장·전송 용어) | Outcome unknown: the result could not be confirmed. Your inputs are retained; submit again to confirm (the same request is reused). | 결과를 알 수 없습니다: 결과를 확인하지 못했습니다. 입력은 그대로 두었습니다. 다시 제출하면 같은 요청으로 확인합니다. |
| FormUnconfirmedEdited | The earlier submission is not confirmed yet. Submit it unchanged to confirm it before changing anything. | 앞의 제출이 아직 확인되지 않았습니다. 바꾸기 전에 그대로 다시 제출해 확인하세요. |
| FormTopicUnavailable | Topic unavailable | 사안을 열 수 없음 |
| FormChooseExplicitly | Choose explicitly | 직접 고르세요 |
| RecordClaimFormName / RecordClaimSubmit / RecordClaimWorking | Record claim / Record claim / Recording… | 주장 기록하기 / 주장 기록하기 / 기록하는 중… |
| ClaimAudienceNote ‡(자료 공개 문장은 이 폼과 무관) | Your claim is visible to all topic members and recorded as your contribution. | 주장은 사안 구성원 모두에게 보이고 내 기여로 기록됩니다. |
| ClaimBodyLabel / ClaimFormLabel / ClaimStateLabel | Claim body / Contribution form / Verification state | 주장 내용 / 기여 형태 / 검증 상태 |
| ClaimFormClaim / ClaimFormOpinion / ClaimFormInsight | Claim / Opinion / Insight | 주장 / 의견 / 통찰 |
| ClaimStateVerified / ClaimStateConditional / ClaimStateIfPremise / ClaimStateUncertainty | Verified fact / Conditional assumption / If premise / Uncertainty | 검증된 사실 / 조건부 가정 / if 전제 / 불확실성 |
| ClaimStateHint | A conditional assumption needs its confirmation condition; a verified fact needs a review result and readable evidence. | 조건부 가정에는 확인 조건이, 검증된 사실에는 검토 결과와 읽을 수 있는 근거가 필요합니다. |
| ClaimConditionLabel / ClaimReviewResultLabel / ClaimScopeLabel / ClaimEvidenceLegend | Confirmation condition / Review result / Valid scope / Readable evidence | 확인 조건 / 검토 결과 / 유효 범위 / 읽을 수 있는 근거 |
| ClaimCitationsLegend / ClaimCitationsHelp ‡(“(S-11)” 삭제, T4) | Client statements this claim interprets (optional) / Citing a client statement records this claim as the team's interpretation of what the client said. A citation is not evidence: a verified fact still needs readable evidence. The client's words on the client relay do not change. | 이 주장이 해석하는 고객 진술(선택) / 고객 진술을 인용하면 이 주장이 고객의 말에 대한 팀의 해석으로 기록됩니다. 인용은 근거가 아닙니다. 검증된 사실에는 여전히 읽을 수 있는 근거가 필요합니다. 고객 중계의 고객 말은 바뀌지 않습니다. |
| StatementChoice{n, kind, date, recorder, version, superseded} | `statement_choice`(:1673–1692)와 글자까지 같게(`Client statement {n} — {kind} · said on {date} · recorded by {r}`[` · wording v{v}`][` · superseded by statement {s}`]), `kind`는 기존 `StatementKind*` 키 | 고객 진술 {n} — {kind} · {date}에 말함 · 기록자 {r}[ · 문구 v{v}][ · 진술 {s}로 대체됨] |
| ClaimBodyRequired / ClaimFormRequired / ClaimStateRequired | Claim body is required / Choose a contribution form / Choose a verification state | 주장 내용을 입력하세요 / 기여 형태를 고르세요 / 검증 상태를 고르세요 |
| ClaimConditionRequired / ClaimReviewResultRequired / ClaimEvidenceRequired | A confirmation condition is required for a conditional assumption / A review result is required for a verified fact / A verified fact requires readable evidence | 조건부 가정에는 확인 조건이 필요합니다 / 검증된 사실에는 검토 결과가 필요합니다 / 검증된 사실에는 읽을 수 있는 근거가 필요합니다 |
| ClaimTooManyCitations | Cite at most 8 client statements. | 고객 진술은 8개까지 인용할 수 있습니다. |
| ClaimRecorded | Claim recorded. | 주장을 기록했습니다. |

오류 문장의 영어는 서버 문장과 같다(어느 쪽이 잡아도 같은 문장 — `topic-workbench.spec.ts:141`의 설명 단언 유지). 카탈로그 값에 `S-0x` 없음(T4).

**클래스(`@design-components`, `var(--ds-*)`만).** `choice-group`(테두리 없음, 세로 간격 space-2), `choice-group__option`(행 min-height control-min, 가운데 정렬, 간격 space-2), `choice-group__check`(가로·세로 control-min, `appearance: none`, 테두리 control-border, 바탕 surface-raised, `:checked`는 primary 채움 + 체크 표시 형태), `form-fields`(테두리·여백 없는 fieldset, 세로 간격 space-3), `claim-record:focus`(3px focus-ring 외곽선 — 새 주장이 포커스를 받을 때 보임). 포커스 묶음(:1042–)에 `.choice-group__check:focus-visible`. 다른 폼 컨트롤은 기존 `input-control__*`·`action-control*`·`action-row`·`feedback-message*`.

**테스트(`web` 단위·SSR, 영어·한국어).**
- `form.rs`: `issues_keep_field_order_whatever_the_insert_order`; `classify_reads_the_refusal_code_before_the_message`(코드 거절 → `TopicUnavailable`, 코드 없는 `"not found"` → `Rejected`, `CONFLICT` → `Conflict`, 전송 오류·`"Topic workbench unavailable"` → `Unknown`; 가드: 코드 판정 제거 시 실패); `on_demand_closes_and_targets_only_after_commit`(committed 뒤 open=false·focus_pending=Some; 가드: 결과 불명에서 닫으면 실패 — 상태 기계에 불명 경로가 닫지 않음을 단언).
- `command.rs`(메서드를 더하면): `an_unknown_outcome_resubmits_only_the_unchanged_request`(같은 action → 같은 command id, 다른 action → `Edited`이고 보존 요청 그대로; 가드: 비교 제거 시 실패).
- `claim_form.rs`: `validation_reports_every_issue_in_field_order`(본문 없음 + 조건부 가정·조건 없음 → `[Body, Condition]`; 검증된 사실 → `[ReviewResult, Evidence]`; 가드: 첫 문제에서 반환하면 실패); `a_hidden_condition_is_neither_checked_nor_sent`(상태 `Uncertainty` + 조건 텍스트 → 문제 없음·`condition: None`; 양성 대조: 조건부 가정 → `Some`); `too_many_citations_is_an_issue`; `server_messages_map_to_claim_fields_through_the_one_table`(주장 필드 문장 전부, 표에 없는 문장 → 필드 없음); `the_form_renders_errors_linked_to_their_controls`(`RecordClaimFormView`에 문제 둘: 두 컨트롤 `aria-invalid="true"`·`aria-describedby`가 오류 `p` id, `alert` 요약 하나, `novalidate`; 가드: `novalidate` 제거·연결 제거 시 실패); `the_condition_field_renders_only_for_a_conditional_assumption`(가드: 늘 렌더하면 실패; 양성 대조: 조건부 가정에서 있음); `citation_choices_name_statements_without_their_words`(기존 `workbench.rs:4158–` 테스트를 옮김); 한국어 SSR(`locale_ssr_tests.rs`): 오류 상태 폼·성공 문장의 이 엔트리 문구 전체가 한국어, 영어 카탈로그 값 부재(양성 대조: 영어 렌더에는 있음), 선택지 `value`는 영어 토큰.
- `controls.rs`: `SelectControl`·`ChoiceGroup`의 라벨 연결·힌트·오류 `aria-describedby`·`aria-invalid`, 체크 옵션 라벨(가드: describedby 연결 제거 시 실패).
- `claim_record.rs`/`topic_screen_tests.rs`: 주장 기록 `li`의 `tabindex="-1"`; `record_claim_opens_in_place_and_keeps_its_draft`(:538–)의 폼·버튼 마크업 단언(:561–562)을 새 마크업에 맞춤(토글 이름 ≠ 제출 이름 유지).
- `workbench.rs`: `server_errors_link_only_exact_messages_to_rendered_fields`가 주장 필드 문장을 새 폼의 판정으로 덮는다(어느 표 항목도 고아가 되지 않음); `submission_failures_…`(:3582–)는 그대로(다른 모드).

**e2e 이전(`support.ts` 먼저, 스펙은 helper만).**

| helper | 바뀐 뜻 |
|---|---|
| `submitForm`(:628–658) | `name === RECORD_CLAIM`이면 폼 안 `Committed.` 대신: `wait.post`가 없으면 오류(주장 기록은 `target_id`가 필요), 응답 뒤 `#record-claim-toggle` `aria-expanded=false`·폼 숨김·`recordClaimOutcome(page)` 텍스트 `Claim recorded.`, refresh·settle 뒤 `#claim-{target_id}`가 포커스이고 화면 안 |
| `formUnknown` 새 | `FormUnknown` 영어 문장(`workbenchUnknown`은 다른 S-02 폼용으로 남음) |
| `recordClaimOutcome(page)` 새 | `#record-claim-outcome` |
| `recordCitationHelp` 새 | `ClaimCitationsHelp` 영어 문장 |
| `evidenceLegacyParts`(:80–84) | `form` 제외에서 `#record-claim-form` 안의 폼을 뺀다(주장 작성 폼은 경험 바닥 대상) |
| `form`(:601–613) | 그대로(첫 입력 `Claim body`) |

스펙(UI로 주장을 기록하는 기존 13개 파일 — `connector-failures`·`online-material`·`withdrawal`은 폼을 열기만 해서 변경 없음 — 중 고칠 곳만; 나머지 `answer-reuse:133`, `attachments:269`, `client-relay-correction:156`, `client-relay-interpretation:210,224,387`, `epic-client-relay:407`, `facilitation-mode:100`, `kf2-demo:86,100`, `offline-records:176`, `partial-perspective:70,237`, `sharing:130`은 helper 분기만 통과):
1. `topic-workbench.spec.ts:134–167` — 첫 제출(:138–146)은 한 번에 `Review result`와 `Readable evidence` 두 오류(`alert` `Not submitted: 2 fields need attention.`, 그룹 설명 `A verified fact requires readable evidence`, 포커스 `Review result`, `submit_workbench` POST 0), 고친 뒤 commit; 이어지는 세 주장(:149–167)은 각각 `form(owner, "Record claim")`로 다시 열고 비워진 필드에 형태·상태를 다시 고른다(:165–166에 형태 선택 추가), 이전 값을 지우던 줄(:149–150, :158–159, :163)은 삭제.
2. `partial-perspective.spec.ts:80–82`·`:110–116` — 각 commit 전에 `form(…)`로 다시 열고 `Contribution form`을 고른다.
3. `client-relay-interpretation.spec.ts:199` — `citationHelp` → `recordCitationHelp`(Review claim 쪽 단언은 그대로); `:312–327` — 검증된 사실·근거 없음은 클라이언트가 막는다(POST 0, `Readable evidence` 오류, 주장 수 그대로)로 바꾸고, 같은 강도의 서버 경로는 읽을 수 있는 자료 하나를 고른 유효 제출을 `page.route`로 근거를 비워 보내(withdrawal.spec `:178–181` 모양) 서버 문장 `verified facts require at least one readable evidence item`이 `Readable evidence`에 이어지고 기록이 없음을 본다; `:545` — `workbenchUnknown` → `formUnknown`.
4. `stale.spec.ts:350` — `attributeStatusCommit` → `commit`.
5. `topic-screen.spec.ts:246–250` — commit(:246) 뒤 `#record-claim-close` 클릭(:249) 삭제(이미 닫힘, helper가 확인)와 :250의 `aria-expanded=false` 단언은 helper와 겹쳐 그대로 둬도 됨; 바닥·예산 측정(:251–252)은 그대로.

수치: 68 spec files, `existing` 67, 스택당 192 tests(67/66/189에서 +1/+1/+3).

**새 스펙 `e2e/form-conventions.spec.ts`(테스트 3개, `tracer_owner`, CLI 시드: `seedTopic` + `workbench(…, { RegisterMaterial })` 자료 하나, 영어).**
1. `the claim form shows every problem at once and moves focus to the first` — `openEvidence`·`form`, `submit_workbench` POST를 센다. `Confirmation condition` 없음 → `Conditional assumption`을 고르면 보임(부재의 양성 대조). 본문·조건 비운 제출: POST 0, 요약 `Not submitted: 2 fields need attention.`, 두 필드 `aria-invalid`·설명, `Claim body` 포커스; 본문 채워 제출 → `Not submitted: 1 field needs attention.`, `Confirmation condition` 포커스; 조건 입력 → `Uncertainty` → 조건 없음 → `Conditional assumption` → 값 그대로; `Verified fact`로 제출 → `Review result`·`Readable evidence` 오류, `Review result` 포커스; `expectExperienceFloor(폼, { present: [제출 버튼, 체크박스] })`(오류 표시 상태); 마지막에 `Uncertainty`로 `commitWorkbench` → POST 1(양성 대조)이고 `RecordClaim.condition === null`.
2. `a recorded claim closes the form and takes the focus` — 유효한 조건부 가정 + 근거 체크 → `commit`(helper가 닫힘·`Claim recorded.`·포커스 확인) → `#claim-{id}`가 화면 안이고 본문·조건을 보임 → 다시 열면 모든 필드 비고 선택지 `Choose explicitly`, 조건 없음, 성공 문장 없음.
3. `a lost response keeps the inputs and confirming records the claim once` — `loseNextResponse(page, "submit_workbench")` → 제출 → `alert` `formUnknown`, 토글 `aria-expanded=true`, 입력 그대로; 본문을 바꿔 제출 → POST 없음과 `The earlier submission is not confirmed yet…`; 되돌려 `commitWorkbench` → 요청 본문이 잃은 요청과 같고 `target_id`가 같으며 그 본문의 주장 제목이 하나, 폼 닫힘·포커스는 helper 확인.

**남김(deferred-work, 12.8 절).** (a) S-02의 나머지 작성 폼은 deferred-work에 적지 않는다 — 엔트리 21이 맡는다(Plan Change Log 2026-11-13). (b) `"not found"` 비교: 주장 작성 폼은 코드로 판정(해소). `submission_failure`(다른 S-02 폼)는 엔트리 21이, `command.rs:46`의 `failure`는 그 표면 엔트리(17·18)와 epic-locale-completion이 맡는다. (c) `CITATIONS_HELP`의 "(S-11)"은 Review claim 폼에 남음(엔트리 21이 카탈로그로 옮길 때 없앰). (d) `Controller`/`Recovery`(산출물·고객 중계)는 결과 불명에서 폼을 숨기고 별도 확인 버튼을 둔다 — 이 엔트리의 "폼 열린 채 같은 제출로 확인"과 다르다. 엔트리 17·18이 `form.rs`로 옮길 때 하나로 맞춘다. (e) 확인 조건만 조건부 필드로 둔 선택(USER-DECISION 3)의 재검토는 엔트리 14 내부 사용 관찰에서.

**규모.** `oversized`. 공용 동작·컨트롤·주장 작성 폼·e2e helper는 같은 계약(일괄 오류·첫 오류 포커스·성공 뒤 이동·입력 보존)을 증명해야 해서 나누면 각 조각이 증명하지 못한다. F1 카탈로그·컨트롤·스타일(화면 무변경) → F2 공용 폼 동작·코드 거절 매핑(화면 무변경) → F3 주장 작성 폼 컷오버와 테스트·범위 → F4 e2e·문서. 예상 변경: Rust 약 900–1,200줄(새 두 모듈, 테스트 포함), `WorkbenchForm`에서 약 60줄 삭제, e2e 6개 스펙 + support + 새 스펙.

## Verification

메인 검증자가 배치 끝마다 실행한다. cargo는 한 번에 하나, `CARGO_TARGET_DIR`은 환경 그대로, 대상을 이름으로 지정한다(워크스페이스 전체 `cargo test --list`, 넓은 `cargo test -p ideapot-server` 금지).

**Commands:**
- F1–F3 뒤 각각: `cargo check -p ideapot-web --features server --all-targets` 과 `cargo check -p ideapot-web --features web --target wasm32-unknown-unknown` — 성공.
- F1: `cargo test -p ideapot-web --features server --lib -- i18n controls` — 통과; `cargo xtask experience-check` — `0 violations`.
- F2: `cargo test -p ideapot-web --features server --lib -- form command workbench refusal` — 통과(기존 `submission_failures_…`·`workbench_not_found_is_the_coded_topic_refusal` 포함).
- F3: `cargo test -p ideapot-web --features server --lib -- claim_form claim_record topic_screen locale_ssr workbench` — 통과; 그다음 `cargo test -p ideapot-web --features server --lib` — 통과(수치를 Notes에); `cargo xtask experience-check --self-test` — exit 0; `cargo xtask experience-check` — `form.rs`·`claim_form.rs` 포함 `0 violations`; `cargo xtask verify` — ALL GUARDS PASSED; `cargo fmt --check`; `cargo clippy --workspace --all-targets --features ideapot-adapters/pg,ideapot-adapters/turso -- -D warnings`; `cargo clippy -p ideapot-web --features web --target wasm32-unknown-unknown -- -D warnings` — 경고 0.
- F3 가드 제거 검사(하나씩 지우고 실패 확인 뒤 복원, 실패한 테스트 이름을 Notes에): (1) `validate`의 첫 문제 조기 반환 → `validation_reports_every_issue_in_field_order`; (2) 숨은 조건 검사·전송 → `a_hidden_condition_is_neither_checked_nor_sent`; (3) 확인 조건 늘 렌더 → `the_condition_field_renders_only_for_a_conditional_assumption`; (4) `novalidate` 또는 `aria-describedby` 연결 제거 → `the_form_renders_errors_linked_to_their_controls`·controls 테스트; (5) `classify`의 코드 판정 제거 → `classify_reads_the_refusal_code_before_the_message`; (6) 결과 불명에서 닫기/초안 비우기 → `on_demand_closes_and_targets_only_after_commit`; (7) 불명 뒤 바뀐 요청 전송(`resubmit` 비교 제거) → `an_unknown_outcome_resubmits_only_the_unchanged_request`; (8) `Issues` 정렬 제거 → `issues_keep_field_order_whatever_the_insert_order`. 브라우저에서만 보이는 가드(첫 오류 포커스 JS, 새 주장 포커스)는 e2e `form-conventions` 1·2가 지킨다; `submit_workbench`의 `workbench_failure` 호출 한 줄은 공유 함수 테스트가 매핑을 지키고 호출은 리뷰로 확인한다(전용 테스트 없음을 Notes에).
- F4: `npm --prefix e2e run check:helpers` — `0 violations in 68 spec files`; `npm --prefix e2e run check:helpers:self-test` — 통과; 12.2의 `--list` 명령(12.6 B6과 같은 더미 환경) — `Total: 192 tests in 68 files`; PG compose e2e(README :1182) 다음 Turso compose e2e(README :1201) — 각각 `192 passed`.

**Manual checks:**
- PG compose 앱에서 1440×900과 390×844로 주장 작성 폼의 오류 상태(두 오류), 조건부 가정 선택 전후, 성공 뒤 포커스가 간 새 주장, `ip_locale=ko`의 오류 상태 폼을 보고 Implementation Notes에 적는다(체크박스 44px 모양이 읽기에 방해되는지 포함 — USER-DECISION 9 재검토 입력).

## USER-DECISION DEFAULTS

모두 사용자 승인(2026-11-13, Main 전달, 이견 없음).

1. **공용 폼 동작의 자리.** 새 `form.rs`(오류 목록·결과 분류·주문형 상태·첫 오류 포커스)와 `controls.rs`의 `SelectControl`·`ChoiceGroup`. 재시도·실패 분류는 기존 `command.rs`(`Retry`·`failure`)를 그대로 쓰고 `Controller`·`Recovery`는 건드리지 않는다(엔트리 17·18이 옮길 때 맞춤). 대안: `Controller`를 확장해 모든 표면이 바로 쓰게 하기(산출물·고객 중계 화면의 동작이 함께 바뀜).
2. **주장 작성 폼 분리.** `WorkbenchForm`의 한 모드로 두면 그 컴포넌트를 정적 검사 범위에 넣을 수 없어(다른 모드의 리터럴) `claim_form.rs`로 떼어 낸다. Review claim은 `WorkbenchForm` 그대로.
3. **조건부 필드는 확인 조건 하나.** 조건부 가정일 때만 보이고 숨으면 보내지 않는다. 검토 결과·근거는 모든 상태에서 보인다 — 도메인은 어느 상태에서나 검토 결과를 받고 KF-2 데모(`kf2-demo.spec.ts:84`)가 조건부 가정에 검토 결과를 쓴다. 조건부 가정이 아닌 주장에 기록 시점 조건을 붙이는 길은 없어지고(지금 e2e에 그런 기록 없음), 검토(`Review claim`)로 조건을 더하는 길은 그대로다. 대안: 검토 결과도 검증된 사실일 때만(데모 데이터와 e2e 변경), 또는 조건도 늘 보이기(조건부 필드 증명 없음).
4. **필드 순서.** 상태를 고른 바로 뒤에 조건이 나오도록 `본문 → 형태 → 상태 → [조건] → 검토 결과 → 유효 범위 → 근거 → [고객 진술]`.
5. **오류 요약.** 개수만 말하는 `alert` 하나 + 필드 옆 오류. 첫 오류는 화면 순서. 대안: 요약에 필드 이름 목록이나 링크.
6. **클라이언트 규칙 = 서버 규칙의 거울, 같은 영어 문장.** 서버는 그대로 검사하고 거절은 기존 표로 필드에 잇는다.
7. **성공 뒤.** 닫기 → 초안 비우기 → 토글 옆 `Claim recorded.` → 포커스는 토글, 그 주장이 들어온 읽기가 적용되면 새 주장 기록. 다시 열면 빈 폼.
8. **결과 불명.** 폼은 열린 채 입력을 편집할 수 있고, 같은 입력의 제출만 보존된 요청으로 확인한다. 바뀐 입력은 보내지 않고 알린다. 대안: `Recovery`처럼 폼을 숨기고 확인 버튼만(입력이 보이지 않아 티켓 검증 문장과 어긋남).
9. **체크박스 44px.** 경험 바닥이 체크박스 상자를 재므로 `choice-group__check`를 control-min 크기로 그린다.
10. **코드 거절.** `submit_workbench`도 `WorkbenchError::NotFound`를 `topic_refused`로 보내고(메시지·상태 그대로라 다른 폼의 문자열 비교도 계속 동작) 주장 작성 폼은 코드로만 판정한다(12.6 deferred :473 일부 해소).
11. **바뀌는 영어 문장(‡).** 결과 불명(“workbench” 삭제), 고객 진술 도움말(“(S-11)” 삭제), 공개 안내(자료 문장 삭제). 나머지는 지금 문장.
12. **e2e.** 새 스펙 하나(테스트 3개)로 68 files / 192 tests, `existing` 67. 주장 기록 성공의 닫힘·성공 문장·새 주장 포커스는 `submitForm` 한 곳에서 모든 스펙이 단언한다.
13. **위험 `high`.** 티켓 `medium`에서 올림(머리말 이유).

**STOP S1 — 해소(2026-11-13, 사용자 (c)).** S-02의 나머지 작성 폼(`Review claim`, 이의 세 가지, `Revise purpose`, `Propose invariant`·`Revise invariant`, `Relate claims`)은 새 엔트리 21이 맡는다(8 뒤, 15 앞; 19는 21 뒤). 이 계획은 주장 작성 폼만 한다. 기록: Plan Change Log.
