---
title: 'S-02의 나머지 작성 폼을 폼 규약으로: 주장 검토, 반론 셋, 목적 수정, 불변식 제안·수정, 주장 관계'
type: 'feature'
ticket: '21'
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
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-experience-conformance/story-form-conventions-plan.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-experience-conformance/story-topic-screen-plan.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/DESIGN.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/architecture-ideapot-shared-context/architecture-ideapot-shared-context.md'
warnings: ['oversized']
deferred: []
---

표기: **"확인(HEAD)"**은 커밋 `8dd133f`(12.6 완료 트리)를 `git show HEAD:`로 읽은 이름·줄이다. **"확인(12.8)"**은 12.8 커밋 `4fd3f20`(feat)·`3e47d8f`(done) 트리에서 다시 읽은 실제 이름·줄과 12.8 계획의 Implementation Notes·Review Triage Log(R1–R12, E1–E7, P1–P3, G1)다(2026-11-13 재확인; 사이에 사용자 커밋 `df79383`). 12.8이 `workbench.rs`·`claim_record.rs`·`topic-workbench.spec.ts` 등을 고쳐 HEAD 줄 번호가 밀렸으니 줄은 길잡이이고 **이름으로 찾는다**. **"plan-only"**는 이 계획이 새로 정하는 이름이다. `baseline_revision`은 오케스트레이터가 채운다(`3e47d8f` 이후). 변경은 `web`·스타일시트·e2e·`xtask`·문서 안이다(도메인·application·adapters·wire·server·마이그레이션 변경 없음 — 12.8 deferred의 `NotFound` 구분도 하지 않음, USER-DECISION 17). 위험 `high`(티켓 그대로): S-02에서 가장 많이 쓰는 여덟 폼을 `WorkbenchForm`에서 떼어 프레임 소유 상태로 옮기며 버전 고정·결과 불명 재시도(같은 command id)·충돌 뒤 명시 폐기·인용 기준선 의미를 다시 만들고, 잘못되면 검토·반론·목적이 두 번 기록되거나 다른 버전에 기록되거나 입력이 사라진다(AD-13). 기존 e2e 15개 스펙 파일이 이 폼들을 UI로 쓴다(그중 9개는 단언·호출을 고침, Design Notes "e2e 이전").

<intent-contract>

## Intent

**Problem:** S-02의 주장 작성 폼 말고 나머지 작성 폼 여덟(`Review claim`, `Raise objection`·`Maintain objection`·`Resolve objection`, `Revise purpose`, `Propose invariant`·`Revise invariant`, `Relate claims`)은 아직 `WorkbenchForm`의 모드다. `<details><summary>{mode}</summary>`로 열리고(주문형 규칙 CONVENTIONS "Topic screen"과 다름), 클라이언트 검증이 거의 없어 서버가 첫 규칙 하나만 돌려주고(`application/src/services/workbench.rs` 각 분기의 `required(..)?` 순서), 오류 뒤 포커스가 움직이지 않으며, 성공 뒤 폼이 값이 채워진 채 열려 있고 결과는 폼 안의 `Committed.`뿐이다. 상태가 라우트 아래 컴포넌트의 신호라 다른 영역으로 갔다 오면 초안과 보존된 요청이 사라진다(12.8 R1이 주장 작성 폼에서 고친 것과 같은 결함). 마크업은 이전 세대 클래스와 카탈로그 밖 영어 리터럴(`Committing…`, `Contributions are visible… Material visibility follows…`, "(S-11)" 포함 도움말)이라 경험 단언·`experience-check` 범위 밖이다(E4·E5·E6 미충족).

**Approach:** 12.8이 만든 공용 폼 동작(`form.rs`의 `Issues`·`FormStatus`·`classify`·`FormStatusLine`·`OnDemand`, `command.rs`의 `Retry::resubmit`, `controls.rs`의 `SelectControl`·`ChoiceGroup`·`CheckOption`, `section_scroll`의 `focus_field_when_drawn`·`focus_element_when_shown`)과 주장 작성 폼의 구조(순수 모델 `ClaimFormModel` — 초안·문제·상태 줄·보존된 요청·세대; 프레임이 사안마다 만들고 요청을 보내는 `ClaimFormState`; 상태 없는 `…View`)를 **폼 종류에 무관한 모델 하나**(plan-only `FormModel<S: FormSpec>`, `form.rs`)로 일반화하고, 여덟 폼을 그 위의 새 모듈 넷(plan-only `review_form.rs`·`objection_forms.rs`·`topic_forms.rs`·`relation_form.rs`)으로 옮긴다. 여덟 폼의 상태도 주장 작성 폼처럼 **프레임 소유**(plan-only `WorkbenchForms`, `TopicFrameState`)이고 프레임이 요청을 보낸다. 열기·닫기·성공 줄·착지 포커스(공식 뷰 동안 미룸, 화면을 떠나면 대기 종료)는 `ClaimsSection`의 손 배선을 공용 조각(plan-only `use_landing`·`FormToggle`·`FormRegion`·`FormDisclosure`, `form.rs`)으로 꺼내 아홉 폼이 함께 쓴다. 제출하면 입력만으로 판정되는 서버 규칙을 같은 영어 문장으로 한 번에 모두 보이고 첫 오류로 포커스를 옮기며(요청 없음), 조건부 필드는 필요한 때만 보이고, 서버 commit 확인 뒤에만 닫고 초안을 비우며 새(또는 바뀐) 항목으로 포커스를 옮긴다. 검증 실패·서버 거절·충돌·결과 불명·영역 이동에서 입력을 두고, 결과 불명은 같은 요청으로만 확인한다. 문구는 카탈로그(영어·한국어), 마크업은 DESIGN 클래스·공용 컨트롤이고 새 모듈은 `experience-check` 범위에 든다. e2e는 `support.ts`의 `form`·`submitForm`을 아홉 폼의 한 표로 일반화하고, 새 스펙 하나가 폼마다 일괄 오류·첫 오류 포커스·성공 뒤 이동·응답 유실·영역 이동 보존을 관찰한다.

## Boundaries & Constraints

**Always:**

- **서버 권위(AD-13).** 폼은 `submit_workbench`의 `Ok`를 받은 뒤에만 닫고 초안을 비우며 성공을 말한다. 클라이언트 검증은 **입력만으로 판정되는** 서버 규칙의 거울이다(같은 영어 문장, Design Notes "폼별 필드·규칙"). 저장된 기록에 기대는 규칙(자료 공개 범위, if 전제의 현재 상태, 주장의 이전 확인 조건, 중복 관계, 이미 유지한 입장, 인용 가능성)은 서버만 판정하고, 그 거절은 `SERVER_FIELD_ERRORS` **한 표**로 필드에 잇고 서버 문장 그대로(`Msg::ServerSentence`) 보인다(두 번째 표 금지).
- **일괄 검증·첫 오류 포커스.** 각 폼은 클라이언트 규칙을 한 번에 모두 검사해 필드 순서(`Issues::new`의 정렬)대로 오류를 보이고, 오류가 있으면 요청을 보내지 않는다. 각 오류는 컨트롤(그룹이면 그룹 — `aria-invalid`·`tabindex="-1"`)의 `aria-invalid`·`aria-describedby`로 잇고 폼에 개수 요약 `alert` 하나(`FormStatus::Invalid`). 폼은 `novalidate`. 클라이언트 검증 실패와 필드에 이어진 서버 거절 뒤 `Issues::first()`의 컨트롤로 포커스(`focus_field_when_drawn`, 입력 없는 그룹은 그룹 자체), 필드에 잇지 못한 실패는 포커스를 옮기지 않는다. 조건을 정하는 필드를 바꾸면 더는 적용되지 않는 클라이언트 오류가 지워지고 보이던 개수가 따라간다(12.8 R7; 서버 문장은 그 필드를 고칠 때까지).
- **조건부 필드.** 검토의 `Confirmation condition`은 `Verification state = Conditional assumption`일 때만, 해결의 상태·조건·검토 결과·근거는 `Resolution = Accepted`일 때만(지금처럼) 그려지고, 숨은 값은 초안에 남되 검증하지도 보내지도 않는다(렌더·검증·요청 조립이 같은 술어 하나 — 12.8 `ClaimField::shown` 모양).
- **프레임 소유 상태(12.8 R1·P1·P2와 같음).** 여덟 폼의 초안·문제·상태 줄·보존된 요청·주문형 상태는 사안마다 프레임이 가진다: 영역 이동·콘텐츠 뷰 전환·폼 닫기·일시 읽기 실패에 남는다. 요청은 프레임의 콜백이 보내 화면이 없는 동안 온 응답도 상태를 정리한다. 코드 거절(사안 접근 상실·사안 변경)은 모두 비우고 세대를 올려, 그 전에 보낸 요청의 늦은 응답은 아무것도 정리하지 않는다. 화면(그 폼을 그리는 절)이 사라지면 대기 중 착지 포커스만 끝나고 초안·보존된 요청·성공 줄은 남는다.
- **버전 고정과 기준선(지금 의미 그대로).** 초안이 처음 손대질 때 그때 읽기의 대상 버전을 초안에 고정해 보낸다(검토·반론 제기: 주장 버전; 유지·해결: 반론 버전, 해결은 주장 버전도; 목적: 목적 버전; 불변 조건 수정: 불변 조건 버전). 손대지 않은 초안은 읽기를 따른다(목적·불변 조건의 현재 값, 검토의 현재 근거·인용). 검토의 인용 기준선은 초안이 생길 때의 것을 지켜 결과 불명 뒤에도 같은 action을 다시 만든다.
- **입력 보존과 폐기.** 초안이 지워지는 때는 commit 확인, 충돌로 거절된 초안을 header `Read again`으로 명시 폐기할 때(판정은 상태 줄이 아니라 보존된 요청의 `Retry::conflicted` — 12.8 R2), 코드 거절뿐이다. 폐기 뒤 수정 폼은 현재 값으로 돌아간다.
- **결과 불명.** 결과 불명이면 검증보다 먼저 보존된 요청과 비교한다(12.8 R3): 같은 입력만 보존된 요청을 그대로(같은 command id) 보내고, 바뀐 입력(유효하든 아니든)은 보내지 않고 `FormStatus::UnconfirmedEdited`를 말하며 포커스를 옮기지 않는다(`Retry::resubmit`).
- **성공 뒤 이동.** 닫힘(`aria-expanded=false`, 숨김) → 여는 버튼 옆 성공 문장(`status`) → 포커스 여는 버튼 → 그 commit이 든 읽기가 적용되고 착지 요소가 보일 때 새(또는 바뀐) 항목으로(Design Notes "착지"). 공식 뷰가 내용을 숨긴 동안은 미루고(`data-focus-deferred`), 포커스가 실제로 닿았을 때만 대기를 끝낸다. 다시 열면 빈 초안(수정 폼은 그때의 현재 값).
- **카탈로그·로케일·AD-8.** 이 엔트리의 마크업 문구·접근성 이름은 `Msg`(영어·한국어)이고 표면 코드·저장·전송 용어가 없다. 영어 값은 지금 문장과 같고 Design Notes "카탈로그"의 ‡만 바뀐다. 서버 거절 문장은 그대로 보인다. 선택지 `value`는 서버 토큰(영어). 근거 선택지는 읽기 모델의 인용 가능 자료(`citable`)만, 고객 진술은 번호·종류·날짜·기록자만(`StatementChoice`).
- **경험 바닥(차단).** 열린 여덟 폼(오류 표시 상태 포함)과 여는 버튼의 모든 입력·행동: 44px, DESIGN 대비, 3px 포커스 링, 보임. 새 모듈 정의되지 않은 토큰 클래스 0, 카탈로그 밖 문구 0. 기본 보기 구성은 바뀌지 않는다(모든 폼은 닫힌 채 시작).
- **e2e 규약.** 폼 열기·제출·성공 확인은 `support.ts` helper로만(12.2 R1–R8), 영어 고정, 시간 대기 없음. 기존 단언은 Design Notes "e2e 이전" 목록대로만 바꾸고 같은 강도를 유지한다.
- **배치 순서.** P1 → P2 → P3 → P4, 각 배치 끝 명령이 통과한 뒤 다음.

**Never:** 도메인·application·adapters·wire·server·마이그레이션 변경(규칙·메시지·`MessageCodeWire` 추가, `WorkbenchError::NotFound`를 "사안 접근 불가"와 "인용 자료·관계 대상 접근 불가"로 가르는 변경 포함 — USER-DECISION 17); 자료 폼(`Register material`·`Register new version`·`Withdraw material`·`Report original location unavailable` — 엔트리 15, `WorkbenchForm`에 그대로)과 다른 표면의 폼; `command.rs`의 `Controller`·`Recovery`·`failure` 동작 변경; 기본 보기 구성·영역 배치(12.6) 변경(여는 버튼은 지금 `<summary>` 자리); 저장된 기록에 기대는 규칙을 클라이언트로 옮기기; 클라이언트 검증만 믿고 서버 거절 처리 생략; 숨은 필드 값을 지우기; 주장 작성 폼의 동작·마크업·id 변경(공용 조각으로 옮겨도 같은 결과); `AskAiAboutObjection`(비공개 AI, 엔트리 9) 변경; `serde_json::Value`; 새 `#[allow(clippy::…)]`/`#[allow(dead_code)]`; golden `.hex` 수정; 단언 약화.

## I/O & Edge-Case Matrix

| 상황 | 입력 / 상태 | 결과 |
|---|---|---|
| 처음 열기 | 각 여는 버튼(Design Notes "열기") | 같은 자리에 폼이 열리고 첫 필드에 포커스: 검토 `Verification state`, 제기 `Target cited evidence`, 유지 `Known reason`, 해결 `Resolution`, 목적 `Purpose`(현재 목적), 제안·수정 `Statement`(수정은 현재 값), 관계 `From claim`. 확인 조건·수용 필드 없음 |
| 검토 일괄 오류 | 상태 `Verified fact`, 결과 비움, 근거 없음 → 제출 | 요청 없음. `Not submitted: 2 fields need attention.`; `Review result`(`A review result is required`)·`Readable evidence` 그룹(`A verified fact requires readable evidence`); 포커스 `Review result` |
| 검토 상태 없음 | 결과만 채워 제출 | `Verification state`(`Choose a verification state`) 하나, 포커스 그 select |
| 상태 바꾸기 | 위 일괄 오류 뒤 `Uncertainty`로 바꿈 | 근거 오류가 지워지고 요약이 `Not submitted: 1 field needs attention.`(결과 오류만) |
| 검토 조건부 필드 | `Conditional assumption` 고름 → 조건 입력 → `Uncertainty` → 다시 조건부 | 조건부일 때만 `Confirmation condition`, 값 그대로; `Uncertainty`로 보내면 `condition: null` |
| 검토 조건(기록 의존) | 이전 조건 없는 주장을 조건부로, 조건 비움 → 제출 | 클라이언트 통과, 서버 거절 `conditional assumptions require a confirmation condition` → `Confirmation condition` 오류·포커스(`topic-workbench.spec.ts`의 해당 단언 그대로) |
| if 전제 → 검증된 사실 | 서버 거절 `an if-premise cannot become a verified fact directly` | `Not committed: … Your inputs are retained.`, `Verification state`에 이어짐(새 표 행), 포커스 |
| 제기 오류 | 이유 비움 → 제출 | 요청 없음, `Reason`(`An objection reason is required`) 하나, 포커스 `Reason` |
| 유지 | `Known reason` 비움(선택) → 제출 | 클라이언트 규칙 없음 → 요청; 같은 구성원이 다시 유지하면 서버 거절 `this member already maintained a position`(필드 없음, 포커스 그대로) |
| 해결 일괄 오류 | `Resolution` 없이 제출 | `Resolution`(`Choose an objection resolution`) 하나 |
| 해결 수용 필드 | `Accepted` 고름(상태·결과·근거 비움) → 제출 | 수용 필드는 `Accepted`일 때만 보임(양성 대조); 요청 없음, `Verification state`·`Review result`·`Readable evidence`(`Accepting an objection requires readable evidence`) 세 오류, 포커스 `Verification state`; 근거 자료가 없으면 그룹 자체가 포커스 |
| 해결 공개 범위(기록 의존) | 등록자 전용 자료로 수용 | 서버 거절 `Use evidence that every topic member can see to accept an objection` → `Readable evidence` 오류·포커스(`objection.spec.ts`의 문장 포함 단언 유지) |
| 목적 일괄 오류 | 목적 지움, 이유 비움 → 제출 | 요청 없음, `Purpose is required`·`A change reason is required`, 포커스 `Purpose` |
| 불변 조건 일괄 오류 | 제안: 셋 비움 / 수정: 진술·이유 비움 | 제안 3개(`Invariant statement is required`·`Invariant source is required`·`Invariant applicability is required`), 포커스 `Statement`; 수정 2개, 포커스 `Statement` |
| 관계 일괄 오류 | 빈 제출 | `From claim`·`To claim`(`Choose a claim.`)과 `Relation kind`(`Choose a relation kind`) 세 오류, 포커스 `From claim` |
| 자기 관계 | 같은 주장을 양쪽에 | 요청 없음, `To claim`에 `a claim cannot relate to itself`; 중복 관계는 서버 거절 `this claim relation already exists` → `To claim`(새 표 행) |
| 오류 고치기 | 오류 필드를 고침 | 그 필드 오류 사라짐, 요약 개수 줄고 0이면 없음 |
| 충돌 | 다른 사람이 먼저 바꾼 대상에 제출 | `Not committed: Context changed since you loaded it; reload to compare. Your inputs are retained.`; 다시 제출하면 요청이 다시 가고 같은 거절; 그 뒤 클라이언트 검증 실패가 있어도 header `Read again` → 초안·오류·상태 비우고 수정 폼은 현재 값(`topic-workbench.spec.ts` 목적 충돌 구간, `live-updates.spec.ts` 초안 구간) |
| 결과 불명 | 응답 유실 | `alert` `Outcome unknown: the result could not be confirmed. Your inputs are retained; submit again to confirm (the same request is reused).`(`FormUnknown`), 폼 열린 채 입력 그대로; 영역 이동·뷰 전환·다른 폼의 commit·`Read again` 뒤에도 |
| 불명 뒤 확인 | 그대로 다시 제출 | 잃은 요청과 바이트까지 같은 요청·같은 결과, 기록 하나(검토 인용 기준선은 초안 시점 것) |
| 불명 뒤 수정 | 값을 바꿔(무효로 지워도) 제출 | 요청 없음, 오류 표시·포커스 이동 없이 `The earlier submission is not confirmed yet. Submit it unchanged to confirm it before changing anything.` |
| 영역 이동 | 초안 작성 또는 결과 불명 뒤 개요로 갔다 돌아옴 | 같은 폼이 같은 열림 상태·같은 초안·같은 상태 줄; 불명이면 확인 제출이 바이트까지 같은 요청 |
| 사안 읽기의 코드 거절·사안 변경 | 응답 대기 중 접근 상실(프레임의 사안 읽기가 코드 거절) | 모든 폼 상태 비움; 늦은 응답은 아무것도 정리하지 않음(복구 뒤 새 초안 유지) |
| 제출 중 | 응답 대기 | 버튼 `Submitting…`(중복 실행 없음), 필드 비활성 |
| 성공 | 유효 입력 → `Ok` | 닫힘, 여는 버튼 옆 성공 문장(Design Notes "카탈로그" Outcome*), 포커스 여는 버튼 → 읽기 적용 뒤 착지(검토 `li#claim-{id}`, 제기 `#objection-{새 id}`, 유지·해결 `#objection-{id}`, 목적 `#context-purpose`, 제안 `li#invariant-{새 id}`, 수정 `li#invariant-{id}`, 관계 `li#relation-{depends-on|disputes}-{from}-{to}`), 화면 안; 다시 열면 빈 초안(수정 폼은 새 현재 값) |
| 공식 뷰 동안 도착 | 성공 뒤 읽기가 공식 뷰 동안 적용됨 | 착지 포커스 미룸(`data-focus-deferred`=요소 id), 탐색 뷰로 돌아오면 착지 |
| 화면 떠남 | 성공 뒤 착지 전 다른 영역으로 | 대기 착지 끝남(돌아와도 옛 항목으로 끌려가지 않음), 성공 줄은 남음 |
| 끝난 해결 | `Accepted`/`Rejected`로 성공 | 그 반론의 여는 버튼·폼은 더는 그려지지 않고 성공 문장은 남으며 포커스는 `#objection-{id}`; `Unresolved`면 여는 버튼이 남음 |
| 새 읽기 실패 | 성공 뒤 작업 공간 읽기 일시 실패 | 닫힘·성공 문장·포커스 여는 버튼, header `Not current…`; 다음 읽기에 들어오면 착지 |
| 거절된 사안(제출) | 제출이 코드 거절(`TopicUnavailable`)로 끝남 | `Topic unavailable`(`FormTopicUnavailable`), 폼 열린 채 입력 그대로, 포커스 이동 없음; 사안이 정말 접근 불가면 다음 사안 읽기의 코드 거절이 프레임을 비움(위 행) |
| 인용 자료·관계 대상 접근 불가 | 검토·해결 근거나 제기 대상으로 고른 자료의 공유가 그 사이 끝남, 또는 관계 대상 주장이 읽기에서 사라짐 → 제출 | 서버는 `WorkbenchError::NotFound` → 12.8 `workbench_failure`의 코드 거절(AD-8: 사안 접근 불가와 구별하지 않음) → 같은 `Topic unavailable`, 입력 그대로, 사안 읽기는 정상이라 프레임은 비우지 않음; 다시 읽으면 그 자료는 선택지에서 빠지고 고정된 선택은 초안에 남아 다음 제출도 같은 줄(USER-DECISION 17, 문장 구분은 epic-locale-completion) |
| 한국어 | `ip_locale=ko`(SSR) | 여는 버튼·라벨·선택지 라벨·힌트·도움말·오류·요약·성공 문장이 한국어; 선택지 `value`는 영어 토큰; 영어 카탈로그 값 없음(서버 거절 문장 제외) |
| 좁은 폭 | 390×844 | 한 열, 같은 순서와 포커스 |
| 정적 검사 | `cargo xtask experience-check` | 새 네 모듈 포함 0 violations |

</intent-contract>

## Code Map

- `crates/web/src/form.rs`(확인(12.8), 324줄, 범위 안): `Issue`·`Issues<F>` :17–74(`new` 정렬, `none`, `first`, `message_of`, `clear`, `retain`, `len`, `is_empty`), `FormStatus` :78–114(`tone`, `message`), `classify` :118–127, `FormStatusLine` :132–140, `OnDemand` :146–184(`open`, `recorded: Option<Uuid>`, `focus_pending: Option<Uuid>`; `opened`/`closed`/`committed(id)`/`settled(Result<Uuid, &FormStatus>)`/`focus_applied`), 테스트 :186–. 여기에 plan-only `FormSpec`·`FormModel<S>`·`Submission`(일반화), `Landing`, `use_landing`·`FormToggle`·`FormRegion`·`FormDisclosure`·`FormOutcome`을 더한다(Design Notes).
- `crates/web/src/claim_form.rs`(확인(12.8), 1724줄, 범위 안): `FORM_CONTAINER` :34, `ClaimField` :38–90(`id`, `shown`, `from_server_name`), `ClaimDraft` :93, `ClaimEdit` :108, `apply_edit` :128, `validate` :188, `record_claim_action` :221, `rejected_issues` :244, `evidence_label` :259, `statement_label` :275, `RecordClaimFormView` :295–484(상태 select·근거 `ChoiceGroup`·인용 `ChoiceGroup` 인라인), `Submission` :488–497(`Invalid(&'static str)`), `ClaimFormModel` :504–648(`reset`/`busy`/`reload_is_new`/`observe_reload`/`edit`/`submit`/`settle(generation, result)`), `ClaimFormState` :657–702(`model`, `on_demand`, `send`; `reset`), `use_claim_form_state` :663–694(프레임 `spawn`·세대·`workbench_revision += 1`·토글 포커스·`focus_field_when_drawn`), `RecordClaimForm` :707–745; 테스트 중 `server_message_is_linked` :1439(R8 고아 검사 도우미). `ClaimFormModel`의 규칙 없는 부분을 `FormModel<RecordClaimSpec>`으로 옮기고(공개 동작·테스트 이름 그대로), 상태 select·근거 그룹·인용 그룹을 `StateSelect`·`EvidenceGroup`·`StatementGroup`(plan-only)으로 꺼낸다.
- `crates/web/src/command.rs`(확인(12.8)): `Retry<T>` :147–215(`request`, `draft`, `pending`, `unknown`, `conflicted`; `submit`, `recover`, `resubmit(version, candidate) -> Result<Option<T>, Edited>`, `succeeded`, `failed`, `reloaded`), `Edited`, `impl Command for WorkbenchCommandWire`(`workbench.rs`). 바꾸지 않는다.
- `crates/web/src/controls.rs`(확인(12.8)): `SelectControl`, `ChoiceGroup`(오류면 `aria-invalid`·`tabindex="-1"`), `CheckOption`. 바꾸지 않는다.
- `crates/web/src/section_scroll.rs`(확인(12.8)): `focus_first_field_when_shown` :38, `focus_field_when_drawn` :48(입력 → 그룹 첫 입력 → 그룹), `focus_element_when_shown`(async, 닿았는지 `bool`), `focus_element_when_settled`. 바꾸지 않는다.
- `crates/web/src/claim_record.rs`(확인(12.8), 463줄, 범위 안): `ClaimRecord`의 `WorkbenchForm{REVIEW_CLAIM}` → `ReviewClaimForm`; `Objections` 호출 그대로; `RecordedOutcome` :326–336(→ 공용 `FormOutcome`로 바꾸고 삭제, 한국어 SSR 시험 R11은 같은 마크업을 확인); `ClaimsSection` :345–463(토글·`data-focus-deferred`·`use_drop` 대기 종료·`focus_element_when_shown` 착지 → `use_landing`·`FormToggle`·`FormRegion`, id·마크업·동작 그대로).
- `crates/web/src/topic_frame.rs`(확인(12.8)): `TopicFrameState` :205–220(`claim_form`) — plan-only `workbench_forms: WorkbenchForms` 추가. `crates/web/src/routes.rs`(확인(12.8)): `use_claim_form_state` :1779 옆에 plan-only `use_workbench_forms(workbench_revision)`, `TopicFrameState` 구성 :1804–1813, 코드 거절 정리 :1892의 `claim_form.reset()` 옆에 `workbench_forms.reset()`; dispute 앵커 :217–218을 `relation_anchor`로(문자열 동일; 시험 :2389–2395 그대로).
- `crates/web/src/workbench.rs`(4861줄 HEAD, 12.8로 밀림; 이름으로):
  - 모드 상수(`REVIEW_CLAIM`·`REVISE_PURPOSE`·`PROPOSE_INVARIANT`·`REVISE_INVARIANT`·`RELATE_CLAIMS`·`RAISE_OBJECTION`·`MAINTAIN_OBJECTION`·`RESOLVE_OBJECTION`) → 컷오버 뒤 삭제. 12.8의 서버 토큰·필드 이름 상수(`VERIFIED_FACT`·`CONDITIONAL_ASSUMPTION`·`UNCERTAINTY`·`FORM_*`·`CLAIM_BODY`·`CONTRIBUTION_FORM`·`VERIFICATION_STATE`·`CONFIRMATION_CONDITION`·`REVIEW_RESULT`·`READABLE_EVIDENCE`·`CLIENT_STATEMENTS`) 옆에 plan-only `RELATION_DEPENDS_ON`·`RELATION_DISPUTES`·`RESOLUTION_ACCEPTED`·`RESOLUTION_UNRESOLVED`·`RESOLUTION_REJECTED`·`CLAIM_ONLY`(`"claim-only"`)와 필드 이름 상수(`PURPOSE`·`CHANGE_REASON`·`STATEMENT`·`SOURCE`·`APPLICABILITY`·`REASON`·`KNOWN_REASON`·`RESOLUTION`·`TARGET_CITED_EVIDENCE`·`FROM_CLAIM`·`RELATION_KIND`·`TO_CLAIM`)를 범위 밖 상수로(CONVENTIONS 범위 문단 선례).
  - `revise_purpose_fields`·`revise_invariant_fields` → 삭제(타입 초안의 초기값으로).
  - `EvidenceBody` — 아래 줄 `for mode in [REVISE_PURPOSE, PROPOSE_INVARIANT, REGISTER_MATERIAL, RELATE_CLAIMS]`를 같은 순서의 `PurposeForm`·`InvariantForm{Propose}`·`WorkbenchForm{REGISTER_MATERIAL}`·`RelateClaimsForm`으로. `claim_form` prop(12.8)은 그대로.
  - `RelationsSection` — `li` id가 `Disputes`에만 있음 → 모든 관계에 plan-only `relation_anchor(kind, from, to)`(`relation-disputes-…` 유지, `Depends on` → `relation-depends-on-…`)·`tabindex="-1"`·`focus-target`.
  - `InvariantsSection` — `li#invariant-{id}.claim-record`에 `tabindex="-1"`, `WorkbenchForm{REVISE_INVARIANT}` → `InvariantForm{Revise}`.
  - `Objections` — `article#objection-{id}.claim-record`에 `tabindex="-1"`, `WorkbenchForm` 셋 → `MaintainObjectionForm`·`ResolveObjectionForm`(끝난 상태에서도 마운트, `offered`만 꺼짐)·`RaiseObjectionForm`. `AskAiAboutObjection` 그대로.
  - `MaterialRecord` — 자료 폼 호출에서 지운 prop 제거만.
  - `Fields`·`value`·`optional`·`FieldError`·`TextField`·`Choice` — 자료 폼이 씀, 그대로.
  - `workbench_failure`(확인(12.8) :113–124) — 그대로: 읽기와 `submit_workbench`의 모든 `WorkbenchError::NotFound`를 코드 거절(`routes::topic_refused("not found")`)로(12.8 G1; 서버 시험 `crates/server/tests/topic_workbench_access.rs`·`client_relay_interpretation_access.rs`가 지킴). 이 엔트리는 이 매핑과 그 시험을 바꾸지 않는다(USER-DECISION 17).
  - `submission_failure`(확인(12.8) :1556–1574) — 자료 폼만 남아 씀. `message == "not found"` 비교를 `refusal::topic_read_refusal`(코드) 판정으로(G1로 `submit_workbench`의 `NotFound`가 모두 코드 거절이라 결과 문장은 지금과 같음; 12.6 deferred·12.8 deferred 첫 줄의 해당 부분 해소). 다른 문장은 그대로(엔트리 15 몫).
  - `initial_evidence`(→ `review_form.rs`의 plan-only `review_evidence`), `CITATIONS_LEGEND`·`CITATIONS_HELP`("(S-11)")·`REVIEW_CITATIONS_HELP`(확인(12.8) :1617–1619 → 카탈로그; 상수 삭제), `MAX_CITED_STATEMENTS`·`TOO_MANY_STATEMENTS`·`cited`(12.8이 씀 — 유지), `initial_citations`·`current_client_citations`·`review_citations`(→ `review_form.rs`), `statement_kind_text`·`statement_choice`·`StatementCitations`(확인(12.8) :1724–, `review` prop 없음, Review claim 전용 → 삭제).
  - `SERVER_FIELD_ERRORS` — 한 표 유지. 새 행: (`an if-premise cannot become a verified fact directly`, `VERIFICATION_STATE`), (`a claim cannot relate to itself`, `TO_CLAIM`), (`this claim relation already exists`, `TO_CLAIM`). `claim_server_field`(확인(12.8) :2015, 주장 필드로 거름)를 plan-only `server_field_name(message, accepts: impl Fn(&str) -> bool) -> Option<&'static str>` 하나로 일반화하고 각 폼 `FormSpec`이 자기 필드 이름으로 거른다(`claim_server_field`는 그 호출로 대체·삭제).
  - `renders_field` — S-02 팔 삭제, 자료 모드만. `workbench_field_errors` — `Raise objection` 조건과 `Relate claims` 부분 삭제.
  - `WorkbenchForm` — 여덟 모드 분기와 `claims`/`materials`/`statements`/`initial_fields` prop(자료 모드가 쓰지 않음)·`evidence`·`citations`·`citation_baseline`·`draft_claim_version`·`current_claim_version`·`state_options`·`evidence_error`·`offers_citations` 삭제(클린 컷오버, 자료 모드만 남음; `target`·`viewed_version`·`original`은 자료가 씀).
  - 테스트(이름으로) — 옮기거나 고칠 것: `server_errors_link_only_exact_messages_to_rendered_fields`(12.8이 `claim_form::tests::server_message_is_linked`로 셈 → 새 폼들의 같은 도우미도 OR), `client_errors_cover_file_reason_date_and_each_claim_choice`(S-02 행만), `submission_failures_distinguish_rejection_from_unknown_outcomes`(`"not found"` 행을 코드 거절로), `review_evidence_starts_with_the_target_claims_visible_citations`, `review_evidence_drops_citations_whose_current_version_is_unconfirmed`, `objections_render_explicit_facts_privacy_limit_and_correction_history`, `raise_requires_a_reason_but_maintaining_never_invents_one`, `render_form` 도우미, `no_client_statement_means_no_citation_fieldset`, `review_claim_starts_from_the_current_citations`, `review_claim_offers_every_client_statement_by_number_after_readable_evidence`(12.8이 바꾼 이름), `resolving_an_objection_never_offers_citations`, `the_same_choice_is_the_same_action_and_more_than_eight_send_nothing`, `a_review_keeps_a_citation_at_the_current_wording_and_sends_it_when_the_version_moved`, `a_checkbox_name_says_a_corrected_wording_and_a_supersession`, `a_review_uses_its_draft_citation_baseline_after_live_reflection_and_reload`, `citation_refusals_name_the_client_statements`. 각 단언은 새 모듈 테스트로 같은 강도로(자료 모드 행은 남김).
- `crates/web/src/context_header.rs`(확인(HEAD), 범위 안): `ContextHeader`의 목적 `p.type-body`(`Msg::HeaderPurpose`) → `id="context-purpose"`·`tabindex="-1"`·`focus-target`(목적 수정의 착지).
- `crates/web/src/refusal.rs`: `topic_read_refusal` :35.
- `crates/web/src/i18n.rs`·`i18n/en.rs`·`i18n/ko.rs` — 새 키, `EXAMPLES`·`example_index`, 영어 고정 표 시험(12.8의 `form_convention_english_equals_the_contract_sentences` 옆에 이 엔트리 것). `ServerSentence`(12.8) 재사용.
- `crates/web/src/locale_ssr_tests.rs`·`topic_screen_tests.rs` — 한국어 SSR·기본 보기 시험 자리.
- `style/tailwind.css` — `@design-components`에 `focus-target:focus`(3px focus-ring). 나머지는 12.8 클래스(`choice-group*`·`.choice-group:focus`·`form-fields`·`claim-record:focus`)와 기존 `input-control*`·`action-control*`·`action-row`·`feedback-message*`.
- `xtask/src/experience.rs` — `SCOPE`에 새 네 모듈(`Both`; 12.8이 `form.rs`·`claim_form.rs`를 넣은 자리 옆).
- 읽기 전용 확인(HEAD — 서버 규칙과 문장): `application/src/services/workbench.rs` `required` :1497, `parse_state` :1504–1514, `RevisePurpose` :2171–2205, `ProposeInvariant` :2206–2228, `ReviseInvariant` :2229–2262, `ReviewClaim` :2670–2753, `RelateClaim` :2754–2784, `RaiseObjection` :2785–2832, `MaintainObjection` :2833–2862, `ResolveObjection` :2863–2963(수용 분기 :2917–2959); `domain/src/claim.rs` 문장 :247–261·:551–559, `validate` :267–291, `decide_review` :328–366(조건은 명령 것 또는 이전 것), `decide_relate` :368–(자기·중복 관계), `decide_maintain_objection` :610–631; `wire/src/workbench.rs` `MaterialWire.audience` :379, `ClaimWire` :468–(`condition`, `state`, `version`), `ObjectionWire` :511–(`version`, `status`), `InvariantWire` :345–, `ClaimRelationWire` :559–.
- e2e(확인(12.8)): `support.ts` `evidenceLegacyParts` :81–84(`form:not(#record-claim-form form)`), `lastDisclosureSummary`, `RECORD_CLAIM`·`form` :595–613, `SubmitWait`, `submitForm`의 `name === RECORD_CLAIM` 분기 :650–662, 프리셋(`clickCommit`, `resolutionCommit`), `commit`, `workbenchUnknown` :2037, `formUnknown` :2040, `formUnconfirmedEdited` :2042, `recordCitationHelp` :2044, `claimFocusDeferred` :2046, `recordClaimOutcome` :2048, `statementCitations`, `commitWorkbench`, `loseNextResponse`; `form-conventions.spec.ts`(테스트 6개); `playwright.config.ts` `testMatch`; `check-helpers.mjs` R1–R8.
- 문서(확인(12.8)): README :1076(`68 spec files and 195 tests`), :1139(`existing` 67), 검증 오류 문단(12.8이 "로컬에서 알 수 있는 모든 규칙"·프레임 소유 문장으로 고침), 고객 진술 인용 문단; CONVENTIONS 범위 문단(12.8이 `claim_form`·`form` 추가, 모드 상수 예 `REVIEW_CLAIM`), "Topic screen"의 주문형 폼·"State local to a panel or form … is lost" 문장, 12.8의 "Form conventions" 절("The other forms stay on `WorkbenchForm` …" 문장 포함); deferred-work 12.6 절의 `submission_failure` 줄, 12.8 절 (b)(c).
- 계약(확인): epic E4·E5·E6 :28–30, Notes Decision :77; EXPERIENCE input-control :156, feedback-message :154, Error :191, Interaction Primitives :205·:208, Accessibility Floor :218–220.

## Tasks & Acceptance

**Execution:**

- [ ] **P1 공용 모델·조각(화면 무변경 + 앵커)** `crates/web/src/form.rs` — `FormSpec`·`FormModel<S>`·일반 `Submission`, `Landing`, `use_landing`·`FormToggle`·`FormRegion`·`FormDisclosure`·`FormOutcome`; `OnDemand`의 `recorded`·`focus_pending`을 `Landing` 기반으로(Design Notes "모델"·"열기"·"착지")와 단위 테스트. `crates/web/src/claim_form.rs` — `ClaimFormModel`을 `FormModel<RecordClaimSpec>`(별칭 유지 가능)으로, `StateSelect`·`EvidenceGroup`·`StatementGroup` 꺼내기; 12.8 테스트 이름·단언 그대로 통과. `crates/web/src/claim_record.rs` — `ClaimsSection`을 `use_landing`·`FormToggle`·`FormRegion`으로, `RecordedOutcome` → `FormOutcome`(마크업·id 그대로). `crates/web/src/workbench.rs` — `server_field_name`과 표의 새 세 행, `relation_anchor`, 관계 `li`·불변 조건 `li`·반론 `article`의 `tabindex="-1"`, 새 상수. `routes.rs` — `relation_anchor`. `context_header.rs` — `#context-purpose`. `i18n.rs`·`en.rs`·`ko.rs` — Design Notes "카탈로그" 전부. `style/tailwind.css` — `focus-target`.
- [ ] **P2 프레임 저장소, 주장 검토와 반론 셋** `crates/web/src/form.rs` 또는 새 위치의 `WorkbenchForms`·`use_workbench_forms`(Design Notes "프레임 저장소"); `topic_frame.rs`·`routes.rs` — 프레임에 두고 코드 거절 때 `reset`. `crates/web/src/review_form.rs`(새) — `ReviewSpec`·`ReviewDraft`·`ReviewField`·`ReviewEdit`·`validate`·`review_action`·`review_evidence`·`review_citations`·`ReviewClaimFormView`·`ReviewClaimForm`; `crates/web/src/objection_forms.rs`(새) — 제기·유지·해결의 Spec·초안·필드·편집·`validate`·action·`…View`·폼. `claim_record.rs`·`workbench.rs`(`Objections`) — 새 컴포넌트로; `WorkbenchForm`에서 네 모드 분기와 관련 상태·도우미 삭제, 옮긴 테스트 정리. `lib.rs` 모듈. 테스트: Design Notes "테스트".
- [ ] **P3 목적·불변 조건·관계와 정리** `crates/web/src/topic_forms.rs`(새) — 목적·불변 조건(제안·수정)의 Spec·초안·`validate`·action·`PurposeFormView`/`PurposeForm`·`InvariantFormView`/`InvariantForm{Propose|Revise}`; `crates/web/src/relation_form.rs`(새) — `RelateSpec`·`validate`·action·`RelateClaimsFormView`/`RelateClaimsForm`. `workbench.rs` — `EvidenceBody`·`InvariantsSection` 컷오버, 남은 S-02 분기·prop·상수·도우미 삭제, `submission_failure` 코드 판정. `xtask/src/experience.rs` — `SCOPE`에 새 네 모듈. 테스트·한국어 SSR.
- [ ] **P4 e2e·문서** `e2e/support.ts`(Design Notes "e2e helper"), `e2e/workbench-forms.spec.ts`(새, 테스트 4개), `playwright.config.ts` `testMatch`, Design Notes "e2e 이전"의 스펙들. `README.md`(:1076 `69 spec files and 199 tests`와 새 스펙 설명, :1139 `existing` 68, 검증 오류 문단을 S-02 모든 작성 폼으로, 인용 문단 — 검토에도 "(S-11)" 없음), `CONVENTIONS.md`(범위 문단·모드 상수 예를 자료 폼으로(`REGISTER_MATERIAL`), "Topic screen"의 폼 초안 문장을 "S-02 작성 폼의 초안은 프레임이 가진다"로, "Form conventions" 절의 "The other forms stay on `WorkbenchForm`…"를 "S-02의 모든 작성 폼(자료 폼 제외, 엔트리 15)"으로 바꾸고 착지 규칙·`FormModel`/`WorkbenchForms`를 적음), `deferred-work.md`(Design Notes "남김" — 12.8 절의 "S-02의 나머지 작성 폼 → 엔트리 21" 줄은 해소 표시, `WorkbenchError::NotFound` 구분 줄의 담당을 엔트리 21에서 epic-locale-completion으로 바꾸고 이유를 적음).
- [ ] 각 배치 — Implementation Notes(한국어)에 바꾼 파일, 12.8 이름과 다른 점, 계획 밖 결정.

**Acceptance Criteria:**

- Given 완료 트리, when `cargo xtask experience-check`·`cargo xtask verify`를 돌리면, then 새 네 모듈 포함 0 violations, ALL GUARDS PASSED.
- Given PG·Turso compose e2e, when 전체를 돌리면, then 스택마다 `199 passed`(69 files)이고 `workbench-forms.spec.ts`가 여덟 폼의 일괄 오류(클라이언트 규칙이 둘 이상인 폼)·첫 오류 포커스·성공 뒤 닫힘과 착지·응답 유실의 입력 보존과 같은 요청 확인·영역 이동 뒤 보존을 관찰한다.
- Given 기존 스위트, when 같은 실행에서 보면, then 바뀐 단언은 "e2e 이전" 목록뿐이고 여덟 폼과 주장 작성 폼을 UI로 쓰는 기존 스펙이 `submitForm`의 표 분기(닫힘·성공 문장·착지)를 통과하며 12.8의 `form-conventions.spec.ts` 6개가 그대로 통과한다.
- Given `crates/web/src` 전체, when `WorkbenchForm` 호출을 찾으면, then 모드는 자료 넷뿐이고 `REVIEW_CLAIM` 등 여덟 상수·`StatementCitations`·`CITATIONS_HELP`가 없다.
- Given 한국어 로케일, when 새 폼들의 오류 상태 SSR을 렌더하면, then 이 엔트리 문구가 한국어이고 영어 카탈로그 값이 없다.
- Given `git diff --name-only <baseline>`, then `crates/{domain,application,adapters,wire,server}`·마이그레이션 변경이 없다.

## Implementation Notes

## Plan Change Log

- 2026-11-13 12.8 실제 설계 반영(Main 전달, 12.8 Implementation Notes·Review Triage Log R1–R12·E1–E7·P1–P3과 작업 트리 파일): (1) 12.8 plan-only 이름을 실제 이름으로 — `focus_first_invalid_when_drawn` → `focus_field_when_drawn`(`Issues::first()`의 필드 id, 그룹 폴백), `oncommitted` → `OnDemand::settled`, `Retry::resubmit -> Result<Option<T>, Edited>`, 계획의 `settle` 함수 → `ClaimFormModel::settle(generation, result)`, `ServerSentence` 키, `ChoiceGroup`의 `aria-invalid`·`tabindex="-1"`, `focus_element_when_shown`·`data-focus-deferred`·`use_drop` 대기 종료. (2) **여덟 폼의 상태도 프레임 소유**로 바꿨다(12.8 계약의 영역 이동 보존 규칙과 R1·P1·P2를 같은 방식으로 적용): `FormModel<S>` 일반화, `WorkbenchForms` 저장소, 세대로 늦은 응답 버림, 코드 거절 때 비움 — Boundaries·Matrix(영역 이동·코드 거절·공식 뷰·화면 떠남 행)·Code Map·P1/P2·테스트·e2e 4번·USER-DECISION 16(새)·Verification 가드 추가. (3) 버전 고정은 `Retry::drafting` 대신 초안이 생길 때 초안에 고정(`resubmit(0, …)`과 같은 쓰임). (4) e2e 기준이 12.8 뒤 68 files / 195 tests / `existing` 67이라 결과는 **69 / 199 / 68**(전에 쓴 196은 틀림). (5) `live-updates`의 충돌 뒤 재제출이 요청을 보내는 것은 실제 `Retry::submit`(`failed`가 `pending`·`unknown`을 풀고 `retained`가 같은 command id)로 확인해 의존 경고를 지움. (6) USER-DECISION 1의 내용에 `ClaimsSection` 착지 로직(공식 뷰 미룸·`use_drop`)을 `use_landing`으로 꺼내는 것을 더함(기본안 자체는 그대로).
- 2026-11-13 12.8 커밋(`4fd3f20`·`3e47d8f`) 재확인과 G1(Main 전달): 표기·Code Map의 "확인(12.8)"을 커밋 트리로 다시 읽음 — 이름은 그대로, 줄은 `RecordedOutcome` :326–336·`ClaimsSection` :345–463만 고침; README 195/68·`existing` 67, `form-conventions` 6개 그대로라 결과 **69 / 199 / 68** 유지. G1(`submit_workbench`의 모든 `WorkbenchError::NotFound` → 코드 거절 `TopicUnavailable`)과 12.8 deferred의 "사안 접근 불가와 인용 자료·관계 대상 접근 불가 구분 — 담당 엔트리 21" 줄: 보수적 선택 (b) — 이 엔트리 범위 밖, deferred 줄의 담당을 epic-locale-completion으로 바꾼다(USER-DECISION 17 새). 반영: 표기, Never(그 변경 금지 명시), Matrix(제출의 코드 거절 행을 "프레임을 비우지 않음"으로 바로잡고 인용 자료·관계 대상 접근 불가 행 추가; 사안 읽기의 코드 거절 행 이름 정리), Code Map(`workbench_failure` 그대로·서버 시험), P4 deferred-work 할 일, Design Notes "남김" (g), 테스트 하나(`a_coded_refusal_of_a_submission_keeps_the_draft_and_the_frame`). D 번호 결정 변경 없음 → STOP 아님.

## Review Triage Log

## Design Notes

**모델(`form.rs`, 범위 안) — 12.8 `ClaimFormModel`의 일반화.** 주장 작성 폼의 규칙 없는 상태 기계를 폼 종류마다 아홉 번 복사하지 않는다.

```
pub(crate) trait FormSpec: 'static {
    type Draft: Clone + PartialEq; type Field: Copy + Ord; type Edit; type Ctx;        // Ctx: 그 폼이 읽기에서 보는 것(대상 주장·반론·불변 조건 등)
    fn initial(ctx: &Self::Ctx) -> Self::Draft;                 // 손대지 않은 초안 = 읽기가 정하는 시작값(버전 고정·인용 기준선 포함)
    fn apply(draft: &mut Self::Draft, edit: Self::Edit) -> Self::Field;
    fn validate(draft: &Self::Draft) -> Issues<Self::Field>;    // 입력만, 조기 반환 없음, shown 술어 존중
    fn revalidates(field: Self::Field) -> bool;                 // R7: 조건을 정하는 필드(상태·해결)
    fn action(draft: &Self::Draft) -> WorkbenchActionWire;
    fn field_id(field: Self::Field, base: &str) -> String;
    fn field_of_server_name(name: &str) -> Option<Self::Field>; // 그려진 필드만(draft 의존이면 Draft도 받음)
}
pub(crate) struct FormModel<S: FormSpec> { draft: Option<S::Draft>, issues, status, retry: Retry<WorkbenchCommandWire>, applied_reload, generation }
// draft None = 손대지 않음(읽기를 따름). 첫 edit이 S::initial(ctx)로 만든 뒤 적용(그때 버전·기준선 고정).
// reset / busy / reload_is_new / observe_reload(conflicted면 draft=None) / edit / submit(topic_id, ctx) -> Submission / settle(generation, result)
pub(crate) enum Submission { Invalid(String), Edited, Busy, Send(Box<WorkbenchCommandWire>) }
```

- `submit`은 12.8 순서 그대로: 진행 중이면 `Busy`; 결과 불명이 아니면 `validate` → 문제가 있으면 `Invalid(첫 필드 id)`; 그다음 `retry.resubmit(0, candidate)`(결과 불명이면 검증 없이 비교 → `Edited`). `settle`은 세대가 다르면 `None`, `Ok` → `succeeded`·draft `None`, `Err` → `failed`·`classify`·`Rejected` 문장을 `server_field_name`으로 필드 오류(`Msg::ServerSentence`)와 포커스 대상.
- `ClaimFormModel`은 `FormModel<RecordClaimSpec>`이 된다(`Ctx = ()`, `initial` = 빈 초안이라 지금과 같음). 12.8 시험(`an_unknown_outcome_keeps…`, `a_changed_input_after_an_unknown_outcome…`, `a_conflicted_draft_is_discarded…`, `a_reload_keeps…`, `leaving_a_state_clears…`, `a_rejection_ties…`, `an_answer_to_a_request_sent_before_a_reset…`)은 이름·단언 그대로 통과해야 한다(가드).

**프레임 저장소(plan-only `WorkbenchForms`).** `TopicFrameState.workbench_forms`. `ClaimFormState`(12.8)와 같은 모양으로, 폼 종류마다 `Signal<BTreeMap<키, (FormModel<S>, OnDemand)>>` 하나(키: 검토·제기 = 주장 id, 유지·해결 = 반론 id, 불변 조건 수정 = 불변 조건 id; 목적·제안·관계는 키 하나)와 종류마다 프레임 `spawn` 보내기 콜백(세대를 함께 실음; `Ok` → `workbench_revision += 1`·`focus_element_when_settled("{base}-toggle")`, 거절의 필드 → `focus_field_when_drawn`). 항목은 처음 열거나 손댈 때 생기고 `reset()`(코드 거절·사안 변경 — `routes.rs`의 `claim_form.reset()` 옆)이 모두 비우며 세대를 올린다. 폼 컴포넌트는 `use_context::<TopicFrameState>()`로 저장소를 얻는다(기록 안 깊은 자리라 prop을 `ClaimRecord`(읽기 전용으로도 쓰임)로 꿰지 않음; 상태 없는 `…View`는 컨텍스트 없이 SSR 시험).

**열기(`form.rs`).** 12.6 규칙(CONVENTIONS "Topic screen" 주문형 폼)과 12.8의 착지 동작을 한 곳에 둔다 — 아홉 폼이 같은 조각.

```
pub(crate) fn use_landing(on_demand: Signal<OnDemand>, data: Rc<TopicWorkbenchWire>) -> Signal<Option<String>> // 대기 착지가 drawn이면 공식 뷰가 아닐 때 focus_element_when_shown → 닿으면 focus_applied; 공식 뷰면 미룬 요소 id 반환; use_drop에서 try_write로 focus_applied
#[component] FormToggle { base, label, on_demand, offered: bool }   // ActionControl #{base}-toggle(expanded, controls={base}-form) + 옆 FormOutcome #{base}-outcome(recorded일 때)
#[component] FormRegion { base, close_label, on_demand, children }   // div#{base}-form.section.stack[hidden=!open] > children + Close #{base}-close(→ closed, 토글 포커스)
#[component] FormDisclosure { base, label, outcome: Msg, offered, on_demand, data, children } // 둘을 쌓고 use_landing; 루트에 data-focus-deferred
```

- 토글 클릭: 열려 있으면 `closed()`·토글 포커스, 닫혀 있으면 `opened()`·`focus_first_field_when_shown("{base}-form")`(12.8 `ClaimsSection` 그대로). `offered=false`면 토글·영역을 그리지 않되 성공 문장과 대기 착지는 남는다(끝난 해결). `ClaimsSection`은 `FormToggle`을 머리 줄에, `FormRegion`을 그 아래에 두고 `data-focus-deferred`는 지금처럼 `section`에(`claimFocusDeferred` helper 그대로).
- 여는 버튼 문구는 폼 이름과 다르다(`Record a claim`/`Record claim` 선례): "카탈로그" `*Open`. 자리는 지금 `<summary>` 자리.

| 폼 | base | 첫 필드 | 착지(`Landing`) |
|---|---|---|---|
| Review claim | `review-claim-{claim_id}` | Verification state | `Claim { id, past: Some(고정 버전) }` |
| Raise objection | `raise-objection-{claim_id}` | Target cited evidence | `Objection { id: target_id, past: None }` |
| Maintain objection | `maintain-objection-{objection_id}` | Known reason | `Objection { id, past: Some(v) }` |
| Resolve objection | `resolve-objection-{objection_id}` | Resolution | `Objection { id: objection_id, past: Some(v) }`(수용이면 `target_id`가 주장이어도 반론으로) |
| Revise purpose | `revise-purpose` | Purpose | `Purpose { past: 고정 목적 버전 }` → `#context-purpose` |
| Propose invariant | `propose-invariant` | Statement | `Invariant { id: target_id, past: None }` |
| Revise invariant | `revise-invariant-{invariant_id}` | Statement | `Invariant { id, past: Some(v) }` |
| Relate claims | `relate-claims` | From claim | `Relation { from, to, kind }` → `relation_anchor` |
| Record claim(12.8, 그대로) | `record-claim` | Claim body | `Claim { id: target_id, past: None }` |

**착지(`form.rs`).** `OnDemand`을 `{ open, recorded: bool, focus_pending: Option<Landing> }`, `committed(landing)`, `settled(Result<Landing, &FormStatus>)`로 일반화(12.8 시험 `on_demand_closes_and_targets_only_after_commit`은 `Landing::Claim`으로 같은 단언).

```
pub(crate) enum Landing { Claim{id,past:Option<u64>}, Objection{id,past:Option<u64>}, Invariant{id,past:Option<u64>}, Purpose{past:u64}, Relation{from,to,kind:String} }
impl Landing { fn element_id(&self) -> String; fn drawn(&self, data: &TopicWorkbenchWire) -> bool } // 있음 그리고 version > past
```

- 착지는 보내기 콜백이 `settle`의 `Ok(target_id)`와 그 폼의 초안(고정 버전·관계 세 값)으로 만든다. 버전이 오르는지는 서버의 충돌 검사(`fold.versions`)에서 온 [INFERENCE] — `drawn` 단위 시험과 e2e 착지 단언이 지킨다.
- 포커스 받는 요소는 `tabindex="-1"`과 3px 외곽선: 주장·불변 조건·반론은 `claim-record:focus`(이미 `claim-record` 클래스), 목적 줄·관계 `li`는 새 `focus-target`.

**폼 공통 모양(12.8 `RecordClaimFormView` 모양).** `form#{base}-form-element[aria-label=*FormName][novalidate][aria-describedby={base}-status]` > `fieldset.form-fields[disabled=제출 중]` > 안내 `p.type-meta` → 컨트롤(`InputControl`·`SelectControl`·`ChoiceGroup`+`CheckOption`) → `div.action-row` { `ActionControl`(Primary, submit, `*Submit`, busy `FormSubmitting`) } → `FormStatusLine`(`{base}-status`). 컨트롤 id `{base}-{slug}`. 각 폼은 상태 없는 `…View`(초안·문제·상태·busy·읽기 조각, `onedit`·`onsubmit`)와 저장소 위의 상태 컴포넌트로 나눈다. 상태 컴포넌트는 `RecordClaimForm`처럼 `reload_generation`을 `observe_reload`에 넘기고, 초안이 `None`이면 `S::initial(ctx)`를 그린다.

**폼별 필드·규칙(필드 enum 선언 순서 = 화면 순서; `[]`는 조건부).** 규칙의 영어는 서버 문장과 같다(어느 쪽이 잡아도 같은 문장).

| 폼 | 필드 | 클라이언트 규칙(입력만) | 서버만(표로 필드에 이음) |
|---|---|---|---|
| Review | `ContributionAudienceNote` · State(`StateSelect`, 힌트 `ClaimStateHint`) · [Condition] · Result · Evidence(`EvidenceGroup`, 도움말 `ReviewEvidenceHelp`) · [Citations(`StatementGroup`, `ClaimCitationsHelp`+`ReviewCitationsHelp`, 지금 `offers_citations` 조건)] | 상태 없음 `ClaimStateRequired`; 결과 공백 `ReviewResultRequired`; 검증된 사실·근거 0 `ClaimEvidenceRequired`; 인용 > 8 `ClaimTooManyCitations` | 조건부 가정의 조건(이전 조건 의존), if 전제 → 검증된 사실, 철회·미확인 자료, 인용 거절 |
| Raise | `ObjectionAudienceNote` · `ObjectionTargetClaim{body,version}` · Target(select: placeholder `FormChooseExplicitly` = 주장만(지금 의미), `ObjectionTargetClaimOnly`, 주장의 볼 수 있는 인용 `CitationVersion`) · Reason(multiline) | 이유 공백 `ObjectionReasonRequired` | 인용 대상 불일치 |
| Maintain | `PositionAudienceNote` · `KnownReasonHelp` · Known reason(multiline, 선택) | 없음 | 이미 유지(필드 없음) |
| Resolve | `PositionAudienceNote` · `KnownReasonHelp` · Resolution(select) · Known reason · [`AcceptanceHelp` · State · [Condition] · Result · Evidence] | 해결 없음 `ResolutionRequired`; 수용이면 상태 없음 `ClaimStateRequired`, 결과 공백 `ReviewResultRequired`, 근거 0 `AcceptanceEvidenceRequired` | 공개 범위, 조건(이전 조건 의존), 다시 해결 불가 |
| Purpose | `ContributionAudienceNote` · Purpose(multiline, 현재 목적) · Change reason(multiline) | `PurposeRequired`, `ChangeReasonRequired` | — |
| Invariant | `ContributionAudienceNote` · Statement(multiline) · Source · Applicability · [수정만: Change reason(multiline)] | `InvariantStatementRequired`·`InvariantSourceRequired`·`InvariantApplicabilityRequired`, 수정은 `ChangeReasonRequired` | — |
| Relate | `ContributionAudienceNote` · From(select: 주장 본문) · Kind(select) · To(select) · `RelationDirectionHelp` | From·To 없음 `ClaimChoiceRequired`; 종류 없음 `RelationKindRequired`; From=To `SelfRelation`(To에) | 중복 관계 |

- 초기값(`S::initial`): 목적 = 현재 목적·빈 이유·목적 버전; 불변 조건 수정 = 현재 값·빈 이유·버전; 검토 = 빈 상태·결과·조건, 근거 `review_evidence`(지금 `initial_evidence`), 인용 `review_citations`의 시작값과 기준선(지금 `initial_citations`·`current_client_citations`), 주장 버전; 제기 = 주장 버전; 유지·해결 = 반론 버전(해결은 주장 버전도). 손대기 전에는 읽기를 따르고(`draft: None`), 처음 손댈 때 고정된다(지금 `dirty`·`draft_version`·`draft_claim_version` 의미).
- 해결이 `Unresolved`·`Rejected`이면 수용 필드는 숨은 필드라 보내지 않는다: `ResolveObjection`의 `state`·`result`는 빈 문자열, `evidence` 빈 목록, `condition` `None`(서버는 `Accepted`일 때만 읽음 — `application/src/services/workbench.rs:2917–2959`). 지금은 숨은 값이 있으면 실려 갔다; 사용자가 그 값을 넣지 않았다면 요청 바이트는 지금과 같다.
- `claim_form.rs`에서 꺼내는 단위(plan-only): `StateSelect`(선택지·힌트), `EvidenceGroup`(인용 가능 자료 `CheckOption`, `evidence_label`의 고정 버전 라벨, 없으면 `EmptyNone`, 오류 그룹 `tabindex`), `StatementGroup`(`statement_label`). 주장 작성·검토·해결이 같은 단위를 쓰고 체크 id는 `{base}-evidence-{material_id}`·`{base}-citations-{n}`(주장 작성은 지금 id 그대로).

**카탈로그(새 키, 영어 / 한국어).** 영어는 지금 문장과 같고 ‡만 바뀐다. 12.8 키(`ClaimState*`, `ClaimStateHint`, `ClaimConditionLabel`, `ClaimReviewResultLabel`, `ClaimEvidenceLegend`, `ClaimCitationsLegend`, `ClaimCitationsHelp`, `StatementChoice`, `ClaimStateRequired`, `ClaimEvidenceRequired`, `ClaimTooManyCitations`, `FormInvalid`, `FormRejected`, `FormUnknown`, `FormUnconfirmedEdited`, `FormTopicUnavailable`, `FormChooseExplicitly`, `ServerSentence`)와 기존 `FormClose`·`CitationVersion`·`CitationNow`·`EmptyNone`은 재사용.

| 키 | English | 한국어 |
|---|---|---|
| ReviewClaimOpen / RaiseObjectionOpen / MaintainObjectionOpen / ResolveObjectionOpen | Review this claim / Raise an objection / Maintain this objection / Resolve this objection | 이 주장 검토하기 / 반론 제기하기 / 이 반론 유지하기 / 이 반론 해결하기 |
| RevisePurposeOpen / ProposeInvariantOpen / ReviseInvariantOpen / RelateClaimsOpen | Revise the purpose / Propose an invariant / Revise this invariant / Relate two claims | 목적 수정하기 / 불변 조건 제안하기 / 이 불변 조건 수정하기 / 두 주장 관계 짓기 |
| `*FormName`·`*Submit`(폼마다 둘, 12.8 `RecordClaimFormName`/`RecordClaimSubmit` 선례) | Review claim / Raise objection / Maintain objection / Resolve objection / Revise purpose / Propose invariant / Revise invariant / Relate claims | 주장 검토 / 반론 제기 / 반론 유지 / 반론 해결 / 목적 수정 / 불변 조건 제안 / 불변 조건 수정 / 주장 관계 기록 |
| FormSubmitting ‡(“Committing…”, 저장 용어) | Submitting… | 제출하는 중… |
| OutcomeClaimReviewed / OutcomeObjectionRaised / OutcomePositionMaintained / OutcomeResolutionRecorded | Review recorded. / Objection raised. / Position recorded. / Resolution recorded. | 검토를 기록했습니다. / 반론을 제기했습니다. / 입장을 기록했습니다. / 해결을 기록했습니다. |
| OutcomePurposeRevised / OutcomeInvariantProposed / OutcomeInvariantRevised / OutcomeRelationRecorded | Purpose revised. / Invariant proposed. / Invariant revised. / Relation recorded. | 목적을 수정했습니다. / 불변 조건을 제안했습니다. / 불변 조건을 수정했습니다. / 관계를 기록했습니다. |
| ContributionAudienceNote ‡(자료 공개 문장 삭제) | Contributions are visible to all topic members. | 기여는 사안 구성원 모두에게 보입니다. |
| ObjectionAudienceNote | Audience: Topic members. Your objection and reason are visible to all topic members, even when the target evidence is private. | 공개 대상: 사안 구성원. 반론과 이유는 대상 근거가 비공개여도 사안 구성원 모두에게 보입니다. |
| ObjectionTargetClaim{body, version} | Target claim: {body} · version {version} | 대상 주장: {body} · 버전 {version} |
| PositionAudienceNote / KnownReasonHelp | Audience: Topic members. Records an explicit action, not team consensus. / Known reason is optional; unknown motives are never inferred. | 공개 대상: 사안 구성원. 팀 합의가 아니라 명시한 행동을 기록합니다. / 알려진 이유는 선택입니다. 모르는 동기는 추정하지 않습니다. |
| AcceptanceHelp | Acceptance requires evidence that every topic member can see and a review result. It corrects the claim's review state, not its text. | 수용하려면 사안 구성원 모두가 볼 수 있는 근거와 검토 결과가 필요합니다. 주장 내용이 아니라 검토 상태를 바로잡습니다. |
| RelationDirectionHelp | Direction: From claim depends on or disputes To claim. All disputes remain unresolved. | 방향: 기준 주장이 대상 주장에 의존하거나 반박합니다. 모든 반박은 미해결로 남습니다. |
| ReviewEvidenceHelp ‡(“retained by the server”, 저장 용어) | Current readable citations start selected. Unchecking removes those citations; unconfirmed, withdrawn or unavailable material is not carried forward; existing citations you cannot access are kept. | 지금 읽을 수 있는 인용이 선택된 채 시작합니다. 선택을 풀면 그 인용이 빠집니다. 확인되지 않았거나 철회됐거나 열 수 없는 자료는 이어지지 않고, 내가 열 수 없는 기존 인용은 그대로 남습니다. |
| ReviewCitationsHelp | Current citations start selected. Unchecking removes a citation; the client statement itself does not change. | 지금 인용이 선택된 채 시작합니다. 선택을 풀면 인용이 빠지고 고객 진술 자체는 바뀌지 않습니다. |
| PurposeLabel / ChangeReasonLabel | Purpose / Change reason | 목적 / 변경 이유 |
| InvariantStatementLabel / InvariantSourceLabel / InvariantApplicabilityLabel | Statement / Source / Applicability | 진술 / 출처 / 적용 범위 |
| ObjectionTargetLabel / ObjectionTargetClaimOnly / ObjectionReasonLabel / KnownReasonLabel | Target cited evidence / Claim only (no citation target) / Reason / Known reason | 반론 대상 근거 / 주장만(인용 대상 없음) / 이유 / 알려진 이유 |
| ResolutionLabel / ResolutionAccepted / ResolutionUnresolved / ResolutionRejected | Resolution / Accepted / Unresolved / Rejected | 해결 / 수용 / 미해결 / 거절 |
| FromClaimLabel / RelationKindLabel / ToClaimLabel / RelationDependsOn / RelationDisputes | From claim / Relation kind / To claim / Depends on / Disputes | 기준 주장 / 관계 종류 / 대상 주장 / 의존 / 반박 |
| ReviewResultRequired / ObjectionReasonRequired ‡(지금 클라이언트 “A reason is required.” → 서버 문장) / ResolutionRequired / AcceptanceEvidenceRequired | A review result is required / An objection reason is required / Choose an objection resolution / Accepting an objection requires readable evidence | 검토 결과를 입력하세요 / 반론 이유를 입력하세요 / 해결을 고르세요 / 반론을 수용하려면 읽을 수 있는 근거가 필요합니다 |
| PurposeRequired / ChangeReasonRequired | Purpose is required / A change reason is required | 목적을 입력하세요 / 변경 이유를 입력하세요 |
| InvariantStatementRequired / InvariantSourceRequired / InvariantApplicabilityRequired | Invariant statement is required / Invariant source is required / Invariant applicability is required | 불변 조건 진술을 입력하세요 / 불변 조건 출처를 입력하세요 / 불변 조건 적용 범위를 입력하세요 |
| ClaimChoiceRequired / RelationKindRequired / SelfRelation | Choose a claim. / Choose a relation kind / a claim cannot relate to itself | 주장을 고르세요. / 관계 종류를 고르세요 / 주장은 자기 자신과 관계 지을 수 없습니다 |

카탈로그 값에 `S-0x` 없음(T4). 지금 관계 폼의 `Choose both claims.` 요약은 `FormInvalid`가 대신한다(‡).

**테스트(`web` 단위·SSR, 영어·한국어; 가드 = 그 줄을 지우면 실패).**
- `form.rs`: `landing_is_drawn_only_when_the_read_holds_the_commit`(새 항목: 있음; 바뀐 항목: version > past; 관계: 세 값 일치; 목적: purpose_version > past; 가드: `past` 비교 제거); `an_unoffered_toggle_keeps_its_outcome`(`FormDisclosure` SSR: `offered=false`면 토글·영역 없음, 성공 문장 있음; 양성 대조 `offered=true`에 토글·`aria-controls`); `relation_anchor_keeps_the_dispute_form`; 일반 모델 시험 — `a_model_follows_the_read_until_the_first_edit_and_then_keeps_its_pin`(가드: 첫 edit 고정 제거), `a_conflicted_draft_returns_to_the_read_on_read_again`(수정 폼; 가드: `conflicted` 판정 제거), `an_unknown_outcome_is_compared_before_the_rules`(가드: 검증 먼저), `a_late_answer_after_reset_settles_nothing`(가드: 세대 비교 제거). 12.8의 `claim_form`·`form` 시험 전부 그대로 통과(가드: 일반화가 동작을 바꾸면 실패).
- `review_form.rs`: `review_validation_reports_every_issue_in_field_order`(검증된 사실·결과·근거 없음 → `[Result, Evidence]`; 상태 없음 → `[State, …]`; 가드: 조기 반환); `a_hidden_review_condition_is_neither_checked_nor_sent`(양성 대조: 조건부 → `Some`); `the_review_condition_renders_only_for_a_conditional_assumption`; `the_review_form_renders_errors_linked_to_their_controls`(`novalidate`, `aria-invalid`·`aria-describedby`, `alert` 하나; 가드: 연결·`novalidate` 제거); `server_message_is_linked`(시험 도우미, 12.8 R8 모양) + `every_mapped_review_message_is_linked_on_the_rendered_form`; 옮긴 시험 — `review_evidence_starts_with_the_target_claims_visible_citations`, `review_evidence_drops_citations_whose_current_version_is_unconfirmed`, `review_claim_starts_from_the_current_citations`, `review_claim_offers_every_client_statement_by_number_after_readable_evidence`, `no_client_statement_means_no_citation_fieldset`, `the_same_choice_is_the_same_action_and_more_than_eight_send_nothing`, `a_review_keeps_a_citation_at_the_current_wording_and_sends_it_when_the_version_moved`, `a_checkbox_name_says_a_corrected_wording_and_a_supersession`, `a_review_uses_its_draft_citation_baseline_after_live_reflection_and_reload`(모델로: 초안 생성 뒤 읽기의 인용이 바뀌고 다시 읽어도 같은 action; 가드: 기준선을 현재 읽기로), `citation_refusals_name_the_client_statements`; `a_review_pins_the_claim_version_at_the_first_edit`.
- `objection_forms.rs`: `raise_requires_an_objection_reason_and_maintaining_never_invents_one`(옮김); `resolve_validation_lists_acceptance_issues_only_when_accepted`(`Accepted` → `[State, Result, Evidence]`, `Rejected` → `[]`; 가드: 술어 제거); `acceptance_fields_render_only_for_accepted`(양성 대조); `leaving_accepted_clears_the_acceptance_problems_and_the_count_follows`(R7 모양; 가드: `revalidates` 제거); `resolving_an_objection_never_offers_citations`(옮김); `objections_render_explicit_facts_privacy_limit_and_correction_history`(옮김, 여는 버튼 마크업으로); `a_resolution_sends_the_pinned_objection_and_claim_versions`; 각 폼 `server_message_is_linked`.
- `topic_forms.rs`: `purpose_and_invariant_validation_report_every_blank_field`(목적 2, 제안 3, 수정 4; 가드: 조기 반환); `an_untouched_revision_follows_the_read_and_a_touched_one_keeps_its_pin`; `server_message_is_linked`.
- `relation_form.rs`: `relation_validation_reports_choices_and_self_relation`(빈 → `[From, Kind, To]`, 같은 주장 → `[To]`; 가드: 자기 관계 검사 제거); `server_message_is_linked`.
- 저장소: `the_frame_keeps_each_forms_state_by_target_and_reset_clears_them_all`(`VirtualDom`으로 폼 절을 내렸다 올려도 같은 초안·상태 줄; `reset` 뒤 비어 있고 세대가 오름); `leaving_the_screen_ends_pending_landings_but_keeps_drafts_and_outcomes`(12.8 P2 모양, 공용 `use_landing`으로; 가드: `use_drop` 제거); `a_coded_refusal_of_a_submission_keeps_the_draft_and_the_frame`(모델에 `routes::topic_refused("not found")`로 끝난 제출 → 상태 `TopicUnavailable`, 초안·다른 폼 항목 그대로, 포커스 대상 없음, 세대 그대로 — 인용 자료·관계 대상 접근 불가 경로; 가드: 제출의 코드 거절에서 `reset`하면 실패).
- `workbench.rs`: `server_errors_link_only_exact_messages_to_rendered_fields`(표의 모든 행이 자료 모드의 그려진 필드 또는 어떤 폼의 `server_message_is_linked`로 이어짐 — 고아 없음; 새 세 행 포함; 가드: 새 행 또는 그 폼 연결 제거); `submission_failures_distinguish_rejection_from_unknown_outcomes`(코드 거절 → `Topic unavailable`, 코드 없는 `"not found"` → `Not committed: not found…`; 가드: 코드 판정 제거).
- `locale_ssr_tests.rs`: 여덟 폼 `…View`의 오류 상태와 `FormOutcome`을 `ko`로 — 이 엔트리 문구 전부 한국어, 영어 카탈로그 값 없음(양성 대조: `en` 렌더에 있음), 선택지 `value` 영어 토큰.
- `topic_screen_tests.rs`: 기본 보기 SSR에 여는 버튼(`aria-expanded="false"`, `aria-controls`)과 숨은 영역; 착지 요소의 `tabindex="-1"`; 주장 작성 절 마크업 그대로(12.8 시험).

**e2e helper(`support.ts` 먼저, 스펙은 helper만).**

| helper | 바뀐 뜻 |
|---|---|
| plan-only `WORKBENCH_FORMS` | 이름 → { 여는 버튼 이름, 첫 필드 이름, 성공 문장, `landing(action, result)` → 요소 id }. 12.8의 `RECORD_CLAIM` 분기(`Record a claim`, `Claim body`, `Claim recorded.`, `claim-{target_id}`)를 이 표로 흡수 |
| `form(scope, name)` | 표에 있으면: scope 안 여는 버튼(`getByRole("button", { name: opener })`)이 `aria-expanded=false`면 클릭 → `true` → 첫 필드 포커스; 반환은 `#{aria-controls}` 안의 `getByRole("form", { name })`. 표에 없으면 지금처럼 disclosure |
| `submitForm` | 표의 이름이면 `wait.post` 필수(12.8 분기의 `expect(wait.post…)`). 응답 뒤: 영역 숨김, 여는 버튼이 있으면 `aria-expanded=false`(끝난 해결 — 요청의 `ResolveObjection.status`가 `Accepted`/`Rejected` — 이면 여는 버튼 0개), `#{base}-outcome` 문장; refresh·settle 뒤 착지 요소가 포커스이고 화면 안. `base`는 폼 부모 영역 id에서 `-form`을 뗀 것 |
| `formOutcome(page, base)` 새 | `#{base}-outcome`(`recordClaimOutcome`은 이것의 `record-claim`) |
| `evidenceLegacyParts` | `form:not(#record-claim-form form)` 항목 삭제(남는 이전 세대 폼은 자료 폼 — `details:not(.detail-disclosure)`·`article[id^="material-"]`로 계속 제외; 남는 다른 폼이 있으면 그 폼만 이름으로) |
| 삭제 | `workbenchUnknown`(쓰는 곳 없어짐 — `formUnknown`), `clickCommit`, `resolutionCommit`, `lastDisclosureSummary`(사용처 이전 뒤 0) |
| 그대로 | `formUnknown`, `formUnconfirmedEdited`, `recordCitationHelp`, `claimFocusDeferred`, `commitWorkbench`, `loseNextResponse`, `statementCitations` |

**e2e 이전(같은 강도; 줄은 HEAD 기준 — 12.8이 고친 구간 뒤는 밀렸으니 내용으로 찾는다).**
1. `topic-workbench.spec.ts` — 목적 첫 제출(HEAD :50) `Not committed: A change reason is required…` → `Not submitted: 1 field needs attention.`(설명·`aria-invalid` 단언 그대로, POST 0 추가); 첫 불변 조건 수정(:76–77) → `form(invariants, "Revise invariant")`; 빈 관계 제출(:169–174) → `Not submitted: 3 fields need attention.`, From·To `Choose a claim.`(그대로)와 `Relation kind` `Choose a relation kind` 추가; 관계 반복(:175–181)마다 `form(owner, "Relate claims")`로 다시 연다; 중복·자기 관계(:183–188) 다시 연 뒤 빈 제출(alert)·같은 주장(alert + `To claim` 설명 `a claim cannot relate to itself`, POST 0); `lastDisclosureSummary`+`getByRole("form")`로 검토 폼 열기(:250–251·:257·:271·:281) → `form(article, "Review claim")`; 검토 commit 뒤 근거 체크 단언(:265–266) → 다시 연 폼에서; 두 번째 조건 검토(:293–295) → 다시 열고 `Conditional assumption`을 고른 뒤 조건·결과; 목적 재사용(:309·:377) → `form(owner, "Revise purpose")`로 다시 열기; 구성원 불변 조건 수정(:340–341) → `form(memberOriginalInvariant, "Revise invariant")`; 소유자 재수정(:346) → `Keep exact version provenance` 항목 범위로 `form(…, "Revise invariant")`; 응답 유실 뒤 제안 재사용(:391) → 다시 열고 Statement·Source·Applicability 셋 입력. 나머지 그대로.
2. `live-updates.spec.ts:81–83` → `const draft = await form(observer, "Revise purpose")`(나머지 그대로; 충돌 뒤 재제출이 요청을 보내는 것은 실제 `Retry::submit`로 확인됨).
3. `stale.spec.ts` 검토 구간(HEAD :194–199) → `form(dependent, "Review claim")` + `commit(memberWork, review, "Review claim")`.
4. `attachments.spec.ts:331–332` → `form(claimRecord, "Review claim")`.
5. `objection.spec.ts:43`·`:272` → `commit(...)`; :208은 그대로(문장 포함) + `Readable evidence` 그룹 `aria-invalid` 단언 추가.
6. `objection-ai.spec.ts:36`·`:167` → `commit(...)`.
7. `s07-reasons.spec.ts` — 워크벤치 폼 :63(제기)·:71(해결)·:98(불변 조건 수정) → `commit(page, …)`; 자료 폼 :35(`Register new version`) → `endpointCommit("submit_workbench")`; :138·:142(이해 폼) → `endpointCommit("submit_understanding")`(`resolutionCommit` 삭제에 따른 같은 뜻의 대체).
8. `client-relay-correction.spec.ts`(:342·353·359)·`client-relay-interpretation.spec.ts`(:623·636·646)의 검토 쪽 `workbenchUnknown` → `formUnknown`.
9. 그 밖에 여덟 폼을 쓰는 스펙(`epic-officialization`, `epic-client-relay`, `epic-artifacts-handoff`, `invariant-impact`, `partial-perspective`, `impact-review`, `client-relay-interpretation`·`client-relay-correction`의 나머지 검토 구간)은 helper 분기만 통과(변경 없음). 12.8의 `form-conventions.spec.ts` 6개는 표로 흡수된 분기로 그대로 통과.

수치: 12.8 뒤 68 files / 195 tests / `existing` 67(12.8 Review Triage Log "수치 변경") → **69 files / 199 tests / `existing` 68**(+1/+4/+1).

**새 스펙 `e2e/workbench-forms.spec.ts`(테스트 4개, `tracer_owner`·`tracer_observer`, CLI 시드: `seedTopic` + `workbench(…)`로 공개 자료 하나·주장 둘(하나는 그 자료 인용)·불변 조건 하나, 영어, 시간 대기 없음; 각 열린 오류 상태에서 `expectExperienceFloor(#{base}-form, { present: [제출 버튼, 여는 버튼] })`).**
1. `purpose and invariant forms show every problem at once and land on what changed` — 목적: 목적 지우고 이유 비워 제출 → POST 0, 2 오류, 포커스 `Purpose` → 채워 `commit`(helper: 닫힘·`Purpose revised.`·`#context-purpose` 포커스) → 다시 열면 새 목적·빈 이유. 제안: 빈 제출 → 3 오류, 포커스 `Statement` → `commit` → `#invariant-{새 id}`. 수정: 진술·이유 비움 → 2 오류, 포커스 `Statement` → `commit` → `#invariant-{id}`, 다시 열면 새 진술.
2. `claim review and relation forms show every problem at once and land on the claim or relation` — 검토: `Confirmation condition` 없음 → `Conditional assumption`에서 보임 → `Verified fact`·결과·근거 없이 제출 → POST 0, 2 오류, 포커스 `Review result` → `Uncertainty`로 바꾸면 요약 1개 → 결과 채워 `commit` → `#claim-{id}`, 다시 열면 상태 `Choose explicitly`·결과 빈 값. 관계: 빈 제출 → 3 오류, 포커스 `From claim`; 같은 주장 → `To claim` 오류, POST 0 → `Depends on`으로 `commit` → `#relation-depends-on-{a}-{b}`.
3. `objection forms raise, maintain and resolve with the same conventions` — 제기: 이유 없이 → 1 오류·포커스 `Reason`·POST 0 → `commit` → `#objection-{새 id}`. 유지 → `commit` → `#objection-{id}` 포커스. 해결: 수용 필드 없음 → `Accepted`에서 보임 → 빈 수용 제출 → 3 오류, 포커스 `Verification state` → `Uncertainty`·결과·공개 자료로 `commit` → 여는 버튼 없음·`Resolution recorded.`·`#objection-{id}` 포커스.
4. `a lost response keeps each form's inputs across an area move and confirming records once` — 불변 조건 수정·관계·제기·유지·해결(`Unresolved`)마다 `loseNextResponse(page, "submit_workbench")` → 제출 → `alert` `formUnknown`, 여는 버튼 `aria-expanded=true`, 입력 그대로; (불변 조건 수정에서) `goToArea(page, "overview")` 뒤 `goToArea(page, "evidence")` → 같은 열림·입력·경고 줄; (관계에서) 값을 바꿔 제출 → POST 없음·`formUnconfirmedEdited`·`aria-invalid` 없음 → 되돌려 `commitWorkbench` → 요청 본문이 잃은 것과 같고 결과(`target_id`) 같으며 기록 하나(목록 개수). 검토·제안·목적의 응답 유실은 이전한 기존 스펙(`client-relay-correction`·`client-relay-interpretation`·`topic-workbench`)이 지킨다.

**남김(deferred-work, 12.21 절).** (a) 12.6 절·12.8 첫 줄의 `submission_failure` `"not found"` 비교는 해소(코드 판정); 자료 폼의 다른 문장(“Outcome unknown: the workbench…”, `Committing…`, `Committed.`)과 자료 폼의 프레임 소유는 엔트리 15. (b) 12.8 첫 줄의 `CITATIONS_HELP` "(S-11)"은 해소(상수 삭제); 같은 줄의 "S-02의 나머지 작성 폼 → 엔트리 21"은 해소 표시. (c) 검토에서 조건부 가정이 아닌 상태로 확인 조건을 붙이는 길이 없어짐(USER-DECISION 5) — 엔트리 14 내부 사용 관찰에서 재검토. (d) 같은 이름의 여는 버튼이 기록마다(“Review this claim”) — 기록 안에서 구분되나 전역 목록에서 같은 이름; 엔트리 12 게이트의 보조기술 점검에서 재검토. (e) 저장된 기록에 기대는 규칙(공개 범위·if 전제·이전 조건·중복 관계)의 클라이언트 사전 판정은 하지 않음(USER-DECISION 4). (f) 프레임 저장소의 항목은 사라진 대상(삭제된 반론·끝난 해결)도 사안을 떠나거나 코드 거절될 때까지 남는다(작은 값, 그려지지 않음) — 정리가 필요해지면 엔트리 19. (g) 12.8 절의 `WorkbenchError::NotFound` 줄(사안 접근 불가와 인용 자료·관계 대상 접근 불가가 같은 `Topic unavailable`)은 이 엔트리가 하지 않는다: 둘을 가르려면 application 오류 변형과 그것을 실어 나를 거절 코드(wire `MessageCodeWire`)가 필요하고, 서버가 만드는 거절의 코드 전달은 epic Boundaries와 E6에 따라 epic-locale-completion의 일이다 — 그 줄의 담당을 "엔트리 21"에서 "epic-locale-completion(거절 코드 전달; application `WorkbenchError` 변형과 `MessageCodeWire` 변형 하나)"으로 바꾸고, 12.21이 여덟 폼에서 이 경로를 "입력 그대로·프레임 유지"로 다룬다는 사실(Matrix 행)을 덧붙인다.

**규모.** `oversized`. 여덟 폼은 같은 계약(일괄 오류·첫 오류 포커스·착지·입력 보존·영역 이동 보존)을 같은 모델·조각·helper로 증명해야 하고, `WorkbenchForm`의 S-02 분기 삭제는 모두 옮긴 뒤에만 깨끗하다. P1 공용 모델·조각(화면 무변경, 앵커만, 주장 작성 폼이 그 위로) → P2 프레임 저장소와 주장 기록 안의 폼(검토·반론) → P3 아래 행 폼(목적·불변 조건·관계)과 정리 → P4 e2e·문서. 예상: Rust 약 2,200–2,800줄(일반 모델·저장소·새 네 모듈과 시험), `workbench.rs`에서 약 700줄·`claim_form.rs`에서 약 150줄 삭제(일반화), 기존 e2e 9개 스펙 + support + 새 스펙.

## Verification

메인 검증자가 배치 끝마다 실행한다. cargo는 한 번에 하나, `CARGO_TARGET_DIR`은 환경 그대로, 대상을 이름으로(워크스페이스 전체 `cargo test --list`, 넓은 `cargo test -p ideapot-server` 금지).

**Commands:**
- P1–P3 뒤 각각: `cargo check -p ideapot-web --features server --all-targets` 과 `cargo check -p ideapot-web --features web --target wasm32-unknown-unknown` — 성공.
- P1: `cargo test -p ideapot-web --features server --lib -- form claim_form claim_record command controls i18n topic_screen routes locale_ssr` — 통과(12.8 시험 전부 포함, 수치를 Notes에); `cargo xtask experience-check` — `0 violations`.
- P2: `cargo test -p ideapot-web --features server --lib -- form review_form objection_forms claim_form claim_record workbench locale_ssr topic_screen` — 통과.
- P3: `cargo test -p ideapot-web --features server --lib -- topic_forms relation_form workbench locale_ssr topic_screen routes` — 통과; 그다음 `cargo test -p ideapot-web --features server --lib` — 통과(수치를 Notes에); `cargo xtask experience-check --self-test` — exit 0; `cargo xtask experience-check` — 새 네 모듈 포함 `0 violations`; `cargo xtask verify` — ALL GUARDS PASSED; `cargo fmt --check`; `cargo clippy --workspace --all-targets --features ideapot-adapters/pg,ideapot-adapters/turso -- -D warnings`; `cargo clippy -p ideapot-web --features web --target wasm32-unknown-unknown -- -D warnings` — 경고 0.
- P1–P3 가드 제거 검사(하나씩 지우고 실패 확인 뒤 복원, 실패한 시험 이름을 Notes에): (1) 각 `validate`의 조기 반환 → 각 `…validation_reports…`; (2) 숨은 검토 조건 검사·전송 → `a_hidden_review_condition_is_neither_checked_nor_sent`; (3) 수용 필드 술어 제거 → `resolve_validation_lists_acceptance_issues_only_when_accepted`·`acceptance_fields_render_only_for_accepted`; (4) `revalidates` 제거 → `leaving_accepted_clears_the_acceptance_problems_and_the_count_follows`·12.8 `leaving_a_state_clears…`; (5) 자기 관계 검사 제거 → `relation_validation_reports_choices_and_self_relation`; (6) `novalidate`·`aria-describedby` 연결 제거 → `the_review_form_renders_errors_linked_to_their_controls`; (7) `Landing::drawn`의 `past` 비교 제거 → `landing_is_drawn_only_when_the_read_holds_the_commit`; (8) 검토 인용 기준선을 현재 읽기로 → `a_review_uses_its_draft_citation_baseline_after_live_reflection_and_reload`; (9) 첫 edit 고정 제거 → `a_model_follows_the_read_until_the_first_edit_and_then_keeps_its_pin`·`a_review_pins_the_claim_version_at_the_first_edit`·`an_untouched_revision_follows_the_read_and_a_touched_one_keeps_its_pin`; (10) `FormModel::settle`의 세대 비교 제거 → `a_late_answer_after_reset_settles_nothing`·12.8 `an_answer_to_a_request_sent_before_a_reset_settles_nothing`; (11) `submit`의 결과 불명 비교를 검증 뒤로 → `an_unknown_outcome_is_compared_before_the_rules`·12.8 `a_changed_input_after_an_unknown_outcome…`; (12) `observe_reload`의 `conflicted` 판정 제거 → `a_conflicted_draft_returns_to_the_read_on_read_again`·12.8 `a_conflicted_draft_is_discarded…`; (13) `use_landing`의 `use_drop` 제거 → `leaving_the_screen_ends_pending_landings_but_keeps_drafts_and_outcomes`; (14) 표의 새 행 제거 → `server_errors_link_only_exact_messages_to_rendered_fields`; (15) `submission_failure` 코드 판정 제거 → `submission_failures_distinguish_rejection_from_unknown_outcomes`. (16) 제출의 코드 거절에서 저장소·초안을 비우게 바꿈 → `a_coded_refusal_of_a_submission_keeps_the_draft_and_the_frame`. 브라우저에서만 보이는 가드(첫 오류 포커스, 착지 포커스, 여는 버튼 포커스, 공식 뷰 미룸)는 `workbench-forms` 1–3과 12.8 `form-conventions` 5·6이 지킨다.
- P4: `npm --prefix e2e run check:helpers` — `0 violations in 69 spec files`; `npm --prefix e2e run check:helpers:self-test` — 통과; 12.2의 `--list` 명령(12.6 B6과 같은 더미 환경) — `Total: 199 tests in 69 files`; PG compose e2e(README의 PG 명령) 다음 Turso compose e2e — 각각 `199 passed`.

**Manual checks:**
- PG compose 앱 1440×900과 390×844에서 여덟 폼의 오류 상태, 검토의 조건부 필드 전후, 해결의 수용 필드 전후, 성공 뒤 착지(목적 → header 줄의 포커스 외곽선이 보이는지 포함), 영역 이동 뒤 초안, `ip_locale=ko`의 오류 상태를 보고 Implementation Notes에 적는다. `[budget] topic-evidence` 보고의 행동 수 변화(요약 → 여는 버튼)를 함께 적는다(보고만).

## USER-DECISION DEFAULTS

1. **열기 방식.** `<details><summary>` 대신 12.6 규칙의 여는 버튼(`aria-expanded`·`aria-controls`, 숨김이지 언마운트 아님)과 공용 조각(`form.rs`의 `use_landing`·`FormToggle`·`FormRegion`·`FormDisclosure`); 주장 작성 폼의 손 배선(착지·공식 뷰 미룸·`use_drop`)도 같은 조각으로 옮김(동작·마크업 그대로). 대안: `DetailDisclosure`(details) 유지 — 규칙과 다르고 성공 뒤 닫기·착지를 따로 만들어야 함.
2. **여는 버튼 문구.** 폼 이름과 다르게(`Review this claim`, `Raise an objection`, `Maintain this objection`, `Resolve this objection`, `Revise the purpose`, `Propose an invariant`, `Revise this invariant`, `Relate two claims`) — `Record a claim` 선례. 대안: 폼 이름 그대로(열기·제출 버튼 이름이 같아짐).
3. **모듈.** 새 네 모듈(`review_form.rs`, `objection_forms.rs`, `topic_forms.rs`, `relation_form.rs`) + `form.rs`의 일반 모델 + `claim_form.rs`에서 상태·근거·인용 단위 꺼내기. 대안: 한 모듈(1,500줄 이상), 또는 폼마다 `ClaimFormModel`을 복사(아홉 벌).
4. **클라이언트 규칙 = 입력만으로 판정되는 서버 규칙.** 저장된 기록에 기대는 규칙(자료 공개 범위, if 전제, 이전 확인 조건, 중복 관계, 이미 유지)은 서버만 판정하고 한 표로 필드에 잇는다(새 세 행). 대안: 읽기 데이터로 미리 판정(서버 경로 e2e 강도를 유지하려면 `page.route` 우회 시험이 더 필요).
5. **조건부 필드.** 검토의 확인 조건은 조건부 가정일 때만(12.8 USER-DECISION 3과 같음; 다른 상태 검토에 조건을 붙이는 길은 없어지고 지금 e2e에 그런 기록 없음), 해결의 수용 필드는 지금처럼 `Accepted`일 때만. 대안: 검토 조건을 늘 보이기(조건부 필드 증명 없음).
6. **필드 순서.** 조건을 정하는 컨트롤을 앞으로: 검토 `상태 → [조건] → 결과 → 근거 → [인용]`(지금은 조건이 먼저), 해결 `해결 → 알려진 이유 → [수용 필드]`(지금은 이유가 먼저).
7. **착지.** 검토·유지·해결 → 그 주장/반론 기록, 제기·제안 → 새 기록, 불변 조건 수정 → 그 불변 조건, 관계 → 그 관계 행(`Depends on`에도 id를 더함), 목적 → header 목적 줄(`#context-purpose`). 수용으로 끝난 해결은 주장이 아니라 반론으로.
8. **성공 문장.** `Review recorded.`, `Objection raised.`, `Position recorded.`, `Resolution recorded.`, `Purpose revised.`, `Invariant proposed.`, `Invariant revised.`, `Relation recorded.`(폼 안 `Committed.` 대신 여는 버튼 옆).
9. **제출 중 문구.** 여덟 폼 공통 `Submitting…`(지금 `Committing…`, 저장 용어).
10. **바뀌는 영어(‡).** 공통 공개 안내(자료 문장 삭제), 검토 근거 도움말(“retained by the server” → “kept”), 고객 진술 도움말(“(S-11)” 삭제, 12.8 키), 반론 이유 오류(“A reason is required.” → 서버 문장 “An objection reason is required”), 관계 요약(“Choose both claims.” → 개수 요약), 제출 중 문구. 나머지는 지금 문장.
11. **자리.** `Revise purpose`·`Propose invariant`·`Relate claims` 여는 버튼은 지금 아래 행 자리(`Register material` details와 같은 줄 순서). 대안: 각 절 머리(불변 조건·관계 절) — 12.6 배치 변경.
12. **티켓 검증 문장 해석.** "각 폼에서 두 필드가 틀린 제출"은 클라이언트 규칙이 둘 이상인 폼(검토·해결(수용)·목적·불변 조건·관계)에 적용한다. `Raise objection`은 필수 필드 하나(이유)라 한 오류와 포커스를, `Maintain objection`은 클라이언트 규칙이 없어 성공·착지·응답 유실만 관찰한다. 규칙을 새로 만들어 두 오류를 만들지 않는다(서버 규칙의 거울 원칙, 도메인 변경 금지).
13. **`submission_failure`.** 자료 폼에 남는 이 함수의 `"not found"` 비교만 코드 판정으로 바꾸고 문장은 엔트리 15까지 그대로.
14. **e2e. [수치 바뀜 — 12.8 실제 수치]** 새 스펙 하나(테스트 4개) → 12.8 뒤 68/195/67에서 **69 files / 199 tests, `existing` 68**. 검토·제안·목적의 응답 유실은 이전한 기존 스펙이 맡는다.
15. **위험 `high`**(티켓 그대로).
16. **[새 — 12.8 실제 설계에 따름] 프레임 소유 상태.** 여덟 폼의 초안·문제·상태 줄·보존된 요청·주문형 상태를 주장 작성 폼처럼 프레임이 가지고(`WorkbenchForms`, 대상 id별) 프레임이 요청을 보낸다; 일반 모델 `FormModel<S>`(12.8 `ClaimFormModel`의 일반화)과 세대·코드 거절 정리를 같이 쓴다. 12.8 계약의 "영역 이동에서 초안이 남는다"가 S-02 작성 폼 전체의 규칙이 되고, CONVENTIONS "Topic screen"의 "form draft … is lost when its screen is left" 문장은 S-02 작성 폼에 대해 고친다. 대안: 지금처럼 컴포넌트 신호(영역을 떠나면 초안·보존된 요청이 사라짐 — 12.8 R1이 결함으로 판정한 동작, 계약의 입력 보존과 어긋남).

17. **[새 — 12.8 G1에 따름] `NotFound` 구분은 범위 밖.** 12.8 deferred의 "사안 접근 불가 vs 인용 자료·관계 대상 접근 불가" 구분은 12.21이 하지 않는다(보수적 선택 (b)). 여덟 폼은 이 구분 없이도 계약을 지킨다: 그 경로(검토·해결 근거와 제기 대상 자료의 공유 종료, 관계 대상이 읽기에서 사라짐 — 드묾)는 `Topic unavailable`과 입력 보존·성공 없음·프레임 유지로 끝나고 AD-8(존재를 드러내지 않음)도 어기지 않는다; 문장이 덜 정확할 뿐이다. 구분하려면 application `WorkbenchError` 변형 + wire 거절 코드 + server 매핑(+ PG·Turso 서버 접근 시험)이 필요해 epic Boundaries("도메인·application 변경 없음", 서버 거절의 코드 전달은 epic-locale-completion)를 넘는다. deferred 줄의 담당을 epic-locale-completion으로 바꾼다. 대안 (a): 이 엔트리에서 최소 변경(application 변형 하나, `MessageCodeWire` 변형 하나, `workbench_failure` 매핑, 카탈로그 문장 하나, 서버 시험 두 개 갱신) — Boundaries 예외를 사용자 결정으로 새로 열어야 함.

**STOP 없음.** 스펙/UX 충돌이나 D 번호 결정 변경이 필요한 곳을 찾지 못했다. 가장 가까운 것은 티켓 검증 문장과 도메인 규칙의 차이(유지 폼에 필수 필드가 없음, 제기 폼은 하나 — USER-DECISION 12)와 12.8 G1의 `NotFound` 구분(epic Boundaries 안에서 범위 밖으로 두면 D 번호 결정은 그대로 — USER-DECISION 17)이다.

**12.8 의존 이름(확인(12.8) — 12.8 커밋에서 재확인).** `form.rs`: `Issue`(`field`, `message`), `Issues`(`new`/`none`/`first`/`message_of`/`clear`/`retain`/`len`/`is_empty`), `FormStatus`(`Invalid`/`Rejected`/`Conflict`/`Unknown`/`UnconfirmedEdited`/`TopicUnavailable`; `tone`, `message`), `classify`, `FormStatusLine`, `OnDemand`(`open`, `recorded`, `focus_pending`; `opened`/`closed`/`committed`/`settled`/`focus_applied`). `command.rs`: `Retry`(`request`/`draft`/`pending`/`unknown`/`conflicted`; `submit`/`recover`/`resubmit -> Result<Option<T>, Edited>`/`succeeded`/`failed`/`reloaded`), `Edited`, `retained`, `impl Command for WorkbenchCommandWire`. `controls.rs`: `SelectControl`, `ChoiceGroup`(오류면 `aria-invalid`·`tabindex="-1"`), `CheckOption`. `section_scroll.rs`: `focus_first_field_when_shown`, `focus_field_when_drawn`, `focus_element_when_shown`, `focus_element_when_settled`. `claim_form.rs`: `FORM_CONTAINER`, `ClaimField`(`id`/`shown`/`from_server_name`), `ClaimDraft`, `ClaimEdit`, `apply_edit`, `validate`, `record_claim_action`, `rejected_issues`, `evidence_label`, `statement_label`, `RecordClaimFormView`, `Submission`, `ClaimFormModel`(`reset`/`busy`/`reload_is_new`/`observe_reload`/`edit`/`submit`/`settle(generation, result)`, `generation`), `ClaimFormState`(`model`/`on_demand`/`send`; `reset`), `use_claim_form_state`, `RecordClaimForm`, 시험 도우미 `tests::server_message_is_linked`. `claim_record.rs`: `RecordedOutcome`, `ClaimsSection`(`claim_form` prop, `data-focus-deferred`, `use_drop`). `topic_frame.rs`: `TopicFrameState.claim_form`. `routes.rs`: `use_claim_form_state`, `claim_form.reset()`. `workbench.rs`: `workbench_failure`, 서버 토큰·필드 이름 상수, `claim_server_field`, `SERVER_FIELD_ERRORS`(`pub(crate)`), `StatementCitations`(`review` prop 없음), `review_claim_offers_every_client_statement_by_number_after_readable_evidence`. 카탈로그: `FormInvalid`·`FormRejected`·`FormUnknown`·`FormUnconfirmedEdited`·`FormTopicUnavailable`·`FormChooseExplicitly`·`ServerSentence`·`ClaimState*`·`ClaimStateHint`·`ClaimConditionLabel`·`ClaimReviewResultLabel`·`ClaimEvidenceLegend`·`ClaimCitationsLegend`·`ClaimCitationsHelp`·`StatementChoice`·`ClaimStateRequired`·`ClaimEvidenceRequired`·`ClaimTooManyCitations`·`RecordClaimOpen`·`RecordClaimFormName`·`RecordClaimSubmit`·`ClaimRecorded`, 시험 `form_convention_english_equals_the_contract_sentences`. 클래스: `choice-group*`·`.choice-group:focus`·`form-fields`·`claim-record:focus`. e2e: `RECORD_CLAIM` 분기(`form`·`submitForm`), `formUnknown`, `formUnconfirmedEdited`, `recordCitationHelp`, `claimFocusDeferred`, `recordClaimOutcome`, `evidenceLegacyParts`의 `form:not(#record-claim-form form)`, `form-conventions.spec.ts`(6개), 기준 수치 68 files / 195 tests / `existing` 67.
