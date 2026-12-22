---
type: epic
title: "경험 정합: 사안 화면 단순화, 시각 계약, 문구·로케일, 보기 모드"
parent: initiative-ideapot-shared-context
covers: [CAP-17]
after: []
assignee: ""
risk: high
status: done
---

# 경험 정합: 사안 화면 단순화, 시각 계약, 문구·로케일, 보기 모드

## Description

완료된 epic 1–7의 화면을 승인된 UX 계약(EXPERIENCE, DESIGN)에 맞춘다. 사안 화면은 현재 판단·핵심 근거·남은 불확실성·필요한 행동을 먼저 보이고, 모든 행동과 입력은 보이는 공용 컨트롤이며, `web`의 사용자 문구는 문구 카탈로그(영어, 한국어)에서 온다. 도메인 규칙·이벤트·권한 판정은 바꾸지 않는다. 서버가 만드는 문장의 코드 전달과 한국어 기본 전환은 epic-locale-completion이 맡는다. 근거와 변경 목록은 change-ux-conformance-pilot-first에 있다.

## Outcome

구성원이 사안을 열면 핵심을 먼저 보고 필요한 행동을 찾으며, 합성 사안 내부 사용에서 참가자가 SM-C1(읽기·질문·알림 부담)과 SM-C2(이견·불확실성 보존)를 직접 확인한다.

## Requirements

모든 줄은 CAP-17의 경험 잔여다. 제약에서 온 줄은 그 제약을 함께 적는다.

- E1 (CAP-17): 사안 화면의 기본 보기는 현재 판단·핵심 근거·남은 불확실성·내게 필요한 행동을 먼저 보이고, 작성 폼·이력·출처 상세는 주문형으로 연다. 탐색 구성과 기본 보기 예산의 범위는 UX-3 결정을 따른다 (spec CAP-17·NFR-3; EXPERIENCE context-summary·detail-disclosure; change §4.3 U-3).
- E2 (CAP-17): 요약과 접힌 상태가 미해결 이견(`Disputes` 관계와 열린 이의 모두)·조건·불확실성·근거 접근 한계의 존재와 상세 경로를 지우지 않는다 (spec CAP-17 success·SM-C2; EXPERIENCE context-summary·detail-disclosure).
- E3 (CAP-17): 이해 정렬·개인 입장·결정 표명·합의의 분리를 고지문이 아니라 구조(구성원별 상태 표, 기호와 이름이 있는 상태)로 보인다 (spec Constraints 상태 독립; EXPERIENCE alignment-record·consensus-panel·claim-record).
- E4 (CAP-17): 스타일시트는 DESIGN의 토큰만 정의하고, 모든 행동·입력·상세·결과 표시는 공용 컨트롤(action-control, input-control, detail-disclosure, feedback-message)을 쓴다. 정의되지 않은 토큰 클래스는 없다. EXPERIENCE의 19개 명명 컴포넌트가 화면에 대응된다 (DESIGN; EXPERIENCE Component Patterns·Token references·Accessibility Floor; change §4.3 U-4).
- E5 (CAP-17): 작성 폼은 오류를 한 번에 보이고 첫 오류로 포커스를 옮기며, 조건부 필드를 필요한 때에만 보이고, 서버 commit 확인 뒤 닫고 새 항목으로 이동한다. 검증 실패와 결과 불명에서 입력을 보존한다 (EXPERIENCE input-control·feedback-message·Interaction Primitives; AD-13).
- E6 (CAP-17): `web`이 가진 사용자 문구·접근성 이름·페이지 제목은 `web`의 문구 카탈로그 한 곳에서 오고 영어와 한국어를 갖는다. 로케일은 권한·내용·맥락 버전을 바꾸지 않는다. 내부 표면 코드(S-01..S-12)와 저장·전송 용어를 사용자 문구에 쓰지 않는다. 서버의 거절을 코드로 받아 `web`이 문장을 고르는 계약은 tracer가 한 경로로 증명하고, 나머지 서버 문장과 한국어 기본 전환은 epic-locale-completion이 맡는다. 그 전까지 기본 로케일은 영어다 (change §4.1 S-3, §4.2 A-2, §4.3 U-2).
- E7 (CAP-17): 앱 셸은 workspace-nav와 context-header, 신원 표시와 로그아웃, AD-8 판정을 거친 페이지 제목, 없는 경로·오류 화면을 갖는다. 이전 세대의 `/session` 작업 화면·명령 팔레트·다크 모드 전환은 노출하지 않고 파일은 보존한다 (EXPERIENCE workspace-nav·context-header; spec Non-goals 다크 모드·Constraints 기존 코드; change §4.1 S-2).
- E8 (CAP-17): 간단보기/전체작업 전환은 보기 모드 계약을 따른다. 간단보기는 읽기 전용이고 전환은 모든 폭에서 명시 행동이며 모드는 권한을 바꾸지 않는다 (EXPERIENCE 보기 모드 계약; spec Constraints 화면과 기기; change §4.1 S-1).
- E9 (CAP-17): 화면을 바꾸는 스토리의 완료에는 경험 게이트 통과가 포함된다. 주요 행동의 가시성, DESIGN의 대비 목표, `{spacing.control-min}`, 정의되지 않은 토큰 클래스 0, `web`의 카탈로그 밖 문구 0은 차단 기준이다. 기본 보기 예산은 UX-3의 범위와 비교해 보고만 한다. e2e의 표면 이동과 폼 열기는 `e2e/support.ts`의 공용 helper로만 하고 영어 로케일로 고정한다. CI는 compose e2e를 돌린다 (change §4.1 S-4, §4.2 A-1; architecture Consistency Conventions UI e2e).
- E10 (CAP-17): 팀이 합성 사안으로 KF-2를 내부에서 수행하고 팀 발표를 하며, 참가자가 SM-C1과 SM-C2를 확인한 결과를 기록한다. 실제 팀 자료는 쓰지 않는다 (change §4.1 S-7).

## Done when

1. 사안 화면이 UX-3에서 정한 구성 안에 있고, 기본 보기가 현재 판단·핵심 근거·남은 불확실성·필요한 행동을 먼저 보인다.
2. 미해결 이견(`Disputes` 관계와 열린 이의)·조건·근거 접근 한계가 있는 사안에서 요약과 접힌 상태가 그 존재와 상세 경로를 보인다. (12.23이 충족했다. 근거를 볼 수 없는 열린 이의는 제기자·주장·사유·링크 없이 개수로만 보인다 — 사용자 결정 S3, `story-correctness-fixes-plan.md`.)
3. 스타일시트에 DESIGN 토큰만 있고, `web`의 사용자 문구가 모두 카탈로그에서 오며(영어, 한국어), 화면과 접근성 이름에 내부 표면 코드가 없다.
4. 간단보기/전체작업 전환이 보기 모드 계약대로 동작하고 모드가 서버의 권한 판정을 바꾸지 않는다.
5. 경험 게이트의 차단 기준이 모든 표면에서 통과하고 예산 보고가 나오며, PG·Turso compose 배포 프로필 e2e 전체가 통과한다.
6. 합성 사안 내부 사용과 팀 발표를 마치고 참가자의 SM-C1·SM-C2 확인 결과가 기록돼 있다. **(2026-11-22 면제: 충족되지 않았고 facilitation-initiative 14.10과 파일럿(epic 16)으로 이월한다. 아래 Notes의 Decision 참고.)**

## Boundaries

`web` delivery 계층, 스타일시트, e2e helper와 게이트다. 두 가지만 그 밖에 걸친다. tracer(엔트리 3)의 거절 코드 한 경로가 기존 HTTP 오류 envelope를 통해 wire·server에 걸치고, 엔트리 19가 `application`이 만드는 사용자 문장의 표면 코드 문자열과 그 단언만 고친다. 엔트리 19는 `domain`의 문장 한 곳(`crates/domain/src/client_relay/decide.rs`)에서도 표면 코드 문자열 `(S-11)`만 지웠다(텍스트 전용 예외, 플랜 STOP S2(a) 승인; 규칙·이벤트·판정은 그대로).

Not: 도메인 규칙·이벤트·ledger·권한 판정의 변경, 새 capability, 서버가 만드는 문장(거절, attention 항목, 변경 원인, 영향·비교 행)의 코드 전달과 한국어 기본 전환(epic-locale-completion), AI 동작과 진행 상태(epic-facilitation-initiative), 배포·보안 잔여(epic-pilot-readiness), connector의 새 화면 기능(epic-connector-inputs), 삭제 진행 화면(epic-audit-and-deletion, UX-1). 이전 세대 파일은 삭제하지 않는다(D32).

## References

- change — _bmad-output/initiative-ideapot-shared-context/change-ux-conformance-pilot-first/change-ux-conformance-pilot-first.md, §1.3 증거·§2.4 기술 영향·§4.1–§4.4·부록 C
- spec — _bmad-output/initiative-ideapot-shared-context/spec-ideapot-shared-context/spec-ideapot-shared-context.md, CAP-17·Constraints(NFR-1, NFR-3, 상태 독립, 화면과 기기, 서버 권위, UI e2e)·Non-goals
- design — _bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md, Component Patterns·State Patterns·Interaction Primitives·Accessibility Floor·보기 모드 계약
- design — _bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/DESIGN.md, 토큰과 A-V1
- design — _bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/mockups/, S-02·S-03·S-04·S-08 시안(참고이며 계약이 우선한다)
- constraint — _bmad-output/initiative-ideapot-shared-context/architecture-ideapot-shared-context/architecture-ideapot-shared-context.md, AD-8·AD-13·AD-15와 Consistency Conventions 오류·UI e2e
- decisions — _bmad-output/initiative-ideapot-shared-context/forge-ideapot-shared-context/decisions.md, D28–D30·D32·D53·D59
- deferred — _bmad-output/initiative-ideapot-shared-context/deferred-work.md, "New story candidates (refactor sweep 1.13, 2026-10-23)"의 CI compose e2e job

## Notes

- Assumption (2026-12-22): 12.41 needs only the 12.36 runner. Its independence test and latency measurements replace per-stall attribution for 12.38 and 12.40; the workspace suite checks for effects beyond the deletion path.
- Assumption (2026-12-21): 12.40 can start with the 12.36 runner; 12.37 and 12.38 remain blocked until 12.40 lands and the 12.37 closing gate is re-run.
- Assumption (2026-12-19): For 12.37, three full Turso runs establish the baseline; three consecutive clean full Turso runs and one clean full PG run are the closing evidence, not proof that a rare failure is impossible.
- Assumption (2026-12-20): 12.38 needs the 12.36 runner, not closure of 12.37. Deletion must still fail closed; for any product change, the workspace test suite checks beyond the stall regression. Re-run 12.37's closing gate after both residuals land.
- Assumption (2026-12-20): 12.39 needs the 12.36 runner, not 12.38 or closure of 12.37. The sharing change is test-only. The builder runs the independent stories serially, one stack at a time; neither story alone clears 12.37's closing gate.

- Waits on epic-artifacts-and-handoff because: S-02..S-12 화면과 e2e suite 전체가 그 epic까지에서 만들어졌다.
- Decision: 사안 안의 탐색 구성은 이 epic의 엔트리 1(UX 설계 세션)에서 UX 디자이너와 이해관계자가 정한다. 단계별 구성은 후보이며 채택하지 않았다 (사용자 결정, 2026-11-12).
- Decision: 기본 보기 예산은 "쓸 수 있되 너무 적지도 많지도 않게"다. 수치 범위는 엔트리 1이 정하고, 객관적 결함은 차단하며 예산 범위는 내부 사용에서 확인되기 전까지 보고만 한다. 차단으로 올리는 것은 사용자 결정이다 (사용자 결정, 2026-11-12).
- Decision: 간단보기/전체작업 전환을 이 epic에서 만든다. 데모 epic이 닫혀 D59의 "데모 뒤"가 충족됐다 (사용자 결정, 2026-11-12).
- Decision: 문구 카탈로그를 도입해 영어와 한국어를 두고 e2e는 영어 로케일로 고정한다. 한국어가 기본, 영어가 두 번째 로케일이라는 목표는 그대로이며 기본 전환은 아래 결정대로 epic-locale-completion이 한다. 이 epic에서 기본 로케일은 영어다 (사용자 결정, 2026-11-12).
- Decision: 구조를 먼저 발표한다. 이 epic은 화면 구조·시각·게이트와 `web` 문구의 카탈로그화(영어, 한국어)까지 하고, 서버 문장의 코드 전달과 한국어 기본 전환은 epic-locale-completion으로 나눠 epic-facilitation-initiative 뒤에 둔다. 그 전까지 기본 로케일은 영어이고 한국어는 고를 수 있으나 서버가 만든 문장은 영어로 남는다 (사용자 결정, 2026-11-12). 근거: 서버가 만드는 영어 문장이 application 서비스에 약 465개(attention 항목 91개 포함), 거절이 약 190곳이고 `web` 문자열이 약 1,690개, e2e 선택자가 1,252개다(검증의 정규식 근사치).
- Decision: 다크 모드 전환, 이전 세대 `/session` 화면, 명령 팔레트를 제품 화면에 노출하지 않는다. 파일은 삭제하지 않는다 (사용자 결정, 2026-11-12).
- Decision: 실제 팀 자료와 개인 식별 정보가 없는 합성 사안으로 팀 내부 사용을 허용한다 (사용자 결정, 2026-11-12).
- Decision: UX-3 — 사안은 개요와 작업 영역으로 구성한다. 개요 맨 위에 차단하지 않는 "다음 한 걸음" 안내를 두고, 이해와 입장·결정 영역에서 떠나지 않고 근거를 펼쳐 본다. 주 흐름 영역은 근거와 주장·이해와 입장·결정 셋이고 영향·산출물·개념·고객 중계는 구분선 아래다. 영역 목록은 workspace-nav 안에 둔다. 개요의 영역별 상태 줄은 내 상태와 권한 안의 개수만 보인다 (사용자 결정, 2026-11-12, D73; EXPERIENCE § 사안 안의 탐색 구성).
- Decision: 기본 보기 예산(보고만) — 1440×900에서 길이 2,700px 이하, 입력 1 이하, 행동 8 이하, 본문부터 주요 행동까지 탭 정지 15 이하 (사용자 결정, 2026-11-12, D74; EXPERIENCE § 기본 보기 예산).
- Decision: 작업 모드는 전체작업으로 시작하고 마지막 선택을 브라우저 쿠키에 기억한다. A-V1 값은 유지하고 12.3이 실제 화면에 적용한 뒤 다시 보며, 바꿀 값은 엔트리 5가 반영한다. 시안은 S-01을 더하고 S-02·S-03·S-04·S-08을 갱신했다 (사용자 결정, 2026-11-12, D75, D76).
- Decision: 엔트리 5의 신원 표시를 위해 경계 밖 예외 하나를 더 둔다. 계정 저장소에 handle 읽기(`AccountStore::handle`, PG·Turso)를 더하고 server 인증 미들웨어가 HTML 페이지 요청에서만 조회한다. 새 이벤트는 없다. A-V1 값은 12.3 뒤 검토에서 바꾸지 않았다 (사용자 결정, 2026-11-12, 12.5 계획 체크포인트).
- Decision: 엔트리 6은 개요와 "근거와 주장"에 더해 "이해와 입장"과 "결정"도 각자의 화면으로 지금 옮긴다(개요에 그 패널을 중간 상태로 두지 않음). 엔트리 7은 옮겨진 화면에서 구성원별 상태 표현(alignment-record·consensus-panel)을 맡는다. 홈의 context-summary는 사안 목록 데이터에 목적·내 상태·남은 일이 없어 미룬다(deferred-work) (사용자 결정, 2026-11-13, 12.6 계획 체크포인트).
- Decision: S-02의 나머지 작성 폼(Review claim, 반론 셋, Revise purpose, Propose/Revise invariant, Relate claims)은 새 엔트리 21이 8의 폼 규약으로 옮긴다. 21은 8 뒤, 15 앞에 두고 19가 21을 기다린다. 엔트리 8은 주장 작성 폼만 한다 (사용자 결정, 2026-11-13, 12.8 계획 STOP S1).
- Decision: 비공개 AI 보조 패널(S-03)과 공유 미리보기(S-04)는 엔트리 9가 옮기되, 패널 안의 전문가 요청(작성기·보낸 목록·답 재사용), 폭과 깊이 점검·핵심 질문 제안, 개요의 받은 전문가 요청, 결정 화면의 AI 문구 제안은 새 엔트리 22가 보조 패널 규약으로 옮긴다. 22는 9 뒤, 11 앞에 두고 19와 13이 22를 기다린다. 그때까지 그 구성요소는 이전 세대 마크업으로 패널 안 자리에 있고 경험 바닥 검사에서 제외된다 (사용자 결정, 2026-11-13, 12.9 계획 체크포인트 STOP S1).
- Note: change §4.1–§4.3과 §4.5의 문서 보완은 2026-11-12에 반영했다(D63–D82).
- Assumption: tracer는 엔트리 3이다. 로그인과 공간 홈 두 화면에서 카탈로그·로케일·거절 코드·토큰·공용 컨트롤·경험 단언·정적 검사를 한 경로로 잇는다. 엔트리 1은 결정(hitl)이고 엔트리 2는 제품 코드를 바꾸지 않는 e2e 정리라서 tracer 앞에 둔다. 1과 2는 서로 기다리지 않는다.
- Assumption: 순서는 2 → 3 → 5 → 6 → 8 → 21 → 15 → 7 → 9 → 22 → 11 → 16 → 20 → 17 → 18 → 10 → 19 → 12 → 13 → 14다. 3 이후의 엔트리는 같은 `web` 파일과 e2e helper를 건드리므로 한 줄로 실행한다. 보기 모드(10)는 모든 표면 뒤에 두어 한 번에 적용한다.
- Assumption: 표면별 세로 나눔이다. 각 표면 엔트리(6, 15, 7, 9, 11, 16, 20, 17, 18)가 그 표면의 구조, 명명 컴포넌트, DESIGN 토큰과 공용 컨트롤, 폼 규약, 카탈로그 문구(영어·한국어), 경험 단언을 함께 끝낸다. 화면마다 e2e를 한 번만 고치기 위해서다. 제안서 초안의 12.3(문구 카탈로그)과 12.4(시각 토큰과 공용 컨트롤)는 tracer(3)와 표면 엔트리로 나뉘었고 id 4는 쓰지 않는다. 초안의 12.11(보조 표면)은 11, 16, 20, 17, 18로 나뉘었고 S-05는 6에서 15로 나왔으며, 초안의 12.12(게이트)에서 잔여 정리(19)가 나왔다.
- Assumption: 폼 규약(8)은 6 뒤에 S-02의 주장 작성 폼에서 증명한다. S-01의 사안 열기 폼에는 필드 검증 규칙이 없고, 규칙을 더하면 이 epic이 하지 않는 도메인 변경이 된다. 그래서 S-02는 6(구조)과 8(폼 동작)에서 두 번 손본다.
- Assumption: 명명 컴포넌트의 소유는 가장 먼저 쓰는 엔트리다. 3이 action-control·input-control·feedback-message, 5가 workspace-nav·context-header, 6이 context-summary·context-views·claim-record·detail-disclosure, 15가 source-record·permission-panel, 7이 alignment-record·consensus-panel, 9가 private-facilitator·sharing-preview, 11이 relation-list, 16이 impact-review, 20이 attention-list, 17이 artifact-panel이다. 뒤의 엔트리는 앞에서 만든 컴포넌트를 쓴다.
- Assumption: 로케일 선택은 쿠키에 둔다. 계정에 두면 새 이벤트가 필요하고 이 epic은 이벤트를 바꾸지 않는다. 한국어 화면의 검증은 `web` SSR 테스트로 하고 e2e는 영어로 고정한다.
- Assumption: 이전 세대 토큰은 제품 화면 약 470곳에서 쓰이므로 표면 엔트리가 자기 화면에서 DESIGN 토큰으로 바꾸고, 스타일시트에서 걷어 내는 일은 엔트리 19가 모든 표면 뒤에 한다. 보존하는 이전 세대 모듈은 정적 검사 범위에서 이름으로 제외한다.
- Assumption: 닫는 통합 e2e suite를 따로 두지 않는다. 엔트리 12의 경험 게이트와 기존 PG·Turso compose e2e 전체가 그 역할을 한다. 엔트리 14(내부 사용)는 Refactor sweep 뒤에 둔다.
- Assumption: epic-connector-inputs의 엔트리 1–3을 닫은 뒤 엔트리 2를 시작한다. 그 엔트리들이 S-05 화면과 e2e 스펙을 건드리기 때문이다. epic-connector-inputs가 initiative 순서에서 이 epic 뒤에 있어 `after`로 적지 않고, 한 checkout에 cargo 실행 에이전트 하나 규칙(AGENTS.md)으로 지킨다.
- Assumption: 엔트리 19개는 보통 범위(8–12)를 넘는다. 한 lane, 한 소유자, 한 checkout이라 한 epic으로 둔다. 나눈다면 엔트리 9 뒤(주 흐름 표면까지)가 경계다.
- Source conflict: spec Non-goals(다크 모드) — 다크 모드는 범위 밖 vs 헤더의 전환 컨트롤이 동작한다. 엔트리 5가 노출을 없앤다.
- Source conflict: DESIGN 토큰 — `primary`, `control-border`, `control-min` 등이 계약 vs `style/tailwind.css`에 정의가 없고 `bg-accent-primary`·`text-on-accent`·`border-border-default` 클래스가 정의 없이 쓰인다. 엔트리 3과 표면 엔트리가 맞추고 19가 닫는다.
- Source conflict: EXPERIENCE Component Patterns — 19개 명명 컴포넌트 vs `workspace-nav`, `context-header`, `context-summary`, `context-views`, `claim-record`, `relation-list`, `source-record`, `private-facilitator`, `action-control`, `input-control`이 구현에 없다. 위 소유 목록대로 갖춘다.
- Source conflict: `xtask` a11y 게이트 — 이전 세대 스타일시트 내용(`--font-document`, `--font-mono`, epistemic badge)과 홈의 "Sign in" 링크, 명령 팔레트를 요구한다 vs 엔트리 5가 그것들을 없앤다. 엔트리 5가 게이트의 CSS 기준과 셸·홈 테스트를 다시 쓴다.
- Decision: 이 breakdown(엔트리 19개와 순서)과 위 Assumption 줄의 선택을 승인했다. 문서 미반영 상태와 규모 근사치를 적은 Assumption 줄은 사실 기록으로 남는다 (사용자 승인, 2026-11-12).
- 엔트리 14 내부 사용 1회차 (2026-11-22): 팀 발표와 사람 세션은 열리지 않았다(참가자 0). 사용자 단독 사용에서 "동작하지만 여전히 쓰기 어렵다"는 평가가 나왔다. 준비물은 `internal-use-1/`과 `docs/internal-use.md`에 있다.
- SM-C1 확인: 참가자 확인 0건. 대체 증거는 에이전트 사용성 패스(역할 카드 에이전트 4개, S0–S7, 라이브 스택)이고 `internal-use-1/agent-usability-pass-2026-11-22.md`에 있다. 에이전트 4/4가 읽기·행동 부담 신호(U1–U5)를 냈다. 이것은 SM-C1의 확인이 아니다.
- SM-C2 확인: 참가자 확인 0건. 에이전트는 존재·위치만 확인했고(이의 카드, Disputes, 접근 한계 개수, `Not current`, 이전 표명 이력) 사람 지각은 확인하지 못했다. 열린 이의가 개요·결정 요약에 없는 것(F1)은 코드로 확인됐다(`summarize`가 이의를 읽지 않음). 12.23이 고친다.
- 발견 사항과 처리: 결함 감사(코드 근거)는 M 1건(D3a), L 4건(D6a·D6c·D6d·U4)을 확인했고 B는 없다. F1은 B 후보이고 12.23에서 고친다. 사용성(U1–U4: 비공개 AI 패널, 개요·결정 영역)은 새 엔트리 12.24·12.25 후보로 `deferred-work.md` 14 절에 있고 사용자 승인 뒤 만든다. D4(입력 유실)는 사람이 재현하지 못했다.
- 쓴 모델: 실제 OpenAI `gpt-6-luna`(서면 승인 2026-11-22, 합성 사안 둘, `demo`, 응답 저장 끔, 호스팅 도구 없음). 에이전트가 질문 한두 개씩 보냈다. 세션 스택·비밀·에이전트 브라우저 프로필은 폐기했다.
- 기본 보기 예산: 보고만 유지한다(기본값; 이 감사에서 차단으로 올릴 근거가 나오지 않았다). 같은 이름 행동·탭 정지의 사람 체감은 확인하지 못했다. 에이전트 행동 수(작업별)를 `agent-usability-pass-2026-11-22.md` 2절에 적었다.
- Decision: 티켓 14(12.14)를 에이전트 감사 증거로 닫는다. 2026-11-22 에이전트 사용성 패스와 읽기 전용 감사 두 건(결함, 안전)이 사람 세션을 대신한다. **이것은 SM-C1·SM-C2의 확인이 아니다.** epic Done when 6·E10과 initiative Done when 5("당사자가 확인했다")는 충족되지 않았고 이 면제로 이월한다. 참가자의 SM-C1과 SM-C2의 사람 지각 부분은 사람 참가자가 처음 참여하는 단계(facilitation-initiative 14.10 또는 파일럿 실행(16)의 13.9 평가 절차)에서 확인한다. 알려진 부정 신호: 에이전트 4/4가 부담을 보고했고 F1이 12.23 전까지 열려 있으며 D1–D4는 사람이 재현하지 않았다. UX-3·D74는 내부 사용 확인 전 상태이고 OQ-4 값은 소진 기록 전까지 10이다. 보완 통제: 13.9와 파일럿은 기록 양식 문항을 그대로 쓰고 역할별 비공개 점검표(페이지 소스·접근성 트리·제목, 공유 철회, 멤버 제거), 제공자 전송 안내(기여자의 기록 포함)를 넣으며 에이전트 패스의 U1–U4·D1–D4를 가설로만 쓴다 (사용자 결정, 2026-11-22).
- Assumption: 엔트리 23(정확성 수정)은 `application`의 요약·attention 항목과 `adapters`·`web`의 읽기 한 곳씩을 고쳐 이 epic의 Boundaries(`web` delivery 계층) 밖에 걸친다. 12.5의 경계 밖 예외와 같은 성격이다. 제안은 파티 모드 권고(2026-11-22)이고 사용자 승인은 이 엔트리의 계획 STOP에서 받는다.
- Decision: 엔트리 23의 경계 확장을 승인한다: `application`의 attention 항목 하나(관계 기록자 자기 알림 제외), 안 쓰는 `TopicListItem.version` 필드와 PG·Turso `list_topics` 읽기·테스트 스텁·wire 주석 한 줄. 도메인 규칙·이벤트·원장·권한 판정·wire 모양은 바꾸지 않는다 (사용자 결정, 2026-11-22, 12.23 계획 STOP S1).
- Decision: F1(열린 이의가 개요·결정 요약에 없음)은 E2에 포함되는 B로 분류한다. 이 epic의 Done when 2는 12.23이 끝날 때까지 열려 있다 (사용자 결정, 2026-11-22, 12.23 계획 STOP S2; 파티 모드 이견: M).
- 엔트리 23 정확성 수정 (2026-11-22): done. 열린 이의가 개요·결정 요약에 보이고(F1, B), 결정 영역의 '모두 표명했다'가 현재 사안 버전 기준이며(D3a, M), 자료 카드·관계 알림·홈 카드 표시를 고쳤다. 이 epic의 Done when 2가 충족됐다. e2e 251 tests / 82 files.
- Decision: 이 epic을 닫는다. Done when 6(참가자 SM-C1·SM-C2 확인)은 위 면제로 이월한다 (사용자 결정, 2026-11-22).
- Decision: 닫은 뒤의 후속 엔트리 24(비공개 AI 패널 사용성)를 만들고 epic-facilitation-initiative 14.1보다 먼저 한다. 14.1의 `after`에 12.24를 더했다. 파티 모드 권고 순서는 12.23 → 12.24 → 14.1 → 12.25 → 13.8이고 12.25(개요·결정 화면)는 아직 엔트리로 만들지 않았다 (사용자 결정, 2026-11-22; 이견: 14.1 먼저).
- Decision: 12.24 계획 STOP S1–S9를 권장값으로 확정한다(사용자 결정, 2026-11-22): S1 패널은 DESIGN :253대로 창이 1392px 미만이면 내비게이션을 먼저 접고 패널을 영역 옆에 두며 1152px 미만에서만 쌓는다. S2 첫 `Ask privately`가 세션을 연다. S3 공유 경로는 항목마다 `Share …` 하나(패널 안 미리보기). S4 `Facilitation mode`는 닫힌 고급 접기. S5 `OpenAI`를 말하는 제공자 문장을 질문 시점에 보인다. S6 공유 미리보기는 사안이 바뀔 때마다 다시 읽는다(서버 검사는 좁히지 않는다). S7 실패 문장을 원인별로 나눈다(차감 규칙 불변, AD-10 불일치는 14.5용). S8 영어 문장 바이트 불변 규칙의 예외(키 342·728·749·828). S9 완료 기준의 측정은 커밋된 e2e의 보고이고 엔트리 24의 verify 첫머리를 그렇게 고쳤다. 에이전트 재걷기는 14.10 준비 때의 선택 단계다.
- 엔트리 24 비공개 AI 패널 사용성 (2026-11-22): done. 첫 `Ask privately`가 세션을 열고, 공유는 항목마다 `Share …` 하나(패널 안 미리보기, `Also share`), 패널이 열리고 창이 1392px 미만이면 내비게이션이 먼저 접히며, 제공자 문장이 `Ask privately` 위에 항상 보이고, 실패 문장이 원인별로 나뉘었다. 실제 Chromium이 K1·K2의 레이아웃 결함 둘(1280px에서 패널 높이 0, `Ask privately`가 보이는 패널 밖)을 처음 드러냈고 고쳤다. 새 e2e가 질문·공유 행동 수(3·3)와 컨트롤 수(새 구성원 5, 돌아온 구성원 8 — 목표 6 초과, 보고만)를 경험 보고에 쓴다. 12.25(개요·결정 화면, 맥락 머리글 326px)는 아직 엔트리가 아니다.
- Decision: 12.25 계획 STOP S1–S9를 권장값으로 확정한다(사용자 결정, 2026-11-23): S1 12.25는 머리글·'지금 할 일' 한 목록·결정 영역 배치·Agree 힌트·용어·D3b·D4 회귀 e2e·가이드 라벨이고 질문 하나씩 이해 확인·"?" 핵심 질문 처리·같은 이름 단추의 접근 가능한 이름·버전 용어 풀이·다른 화면의 오래된 성공 문장·이해와 입장 배치는 12.26 후보. S2 경계 확장 승인(application의 attention 정렬 단계 하나와 하드코딩된 `Next actions` 삭제; wire·이벤트·중요도 불변). S3 개요는 맨 위 순서 있는 목록 하나에 첫 항목이 "다음 한 걸음"이며 EXPERIENCE :93-94를 고쳤다. S4 결정 영역 순서는 배너 → 문구 → 내 표명 → 구성원 표 → 공식화 → 이력 → 요약 → 근거이며 EXPERIENCE :97을 고쳤다. S5 머리글 목표 200px(보고만, 240px 초과 빌드 중단). S6 배너 문구와 `Re-check now`, 성공 문장은 버전이 넘으면 사라짐. S7 Agree 힌트와 제출 전 차단 이유. S8 용어 다섯 문장. S9 새 스펙 `overview-decision-usability.spec.ts`와 `layout-` 보고.
- 엔트리 25 개요·결정 화면 사용성 (2026-11-24): done. 맥락 머리글이 메타 한 줄과 도구 막대 하나가 되었고(1280×900 패널 닫힘 200.02px·시연 사안 224.81px, 목표 초과는 보고만; 720px 미만에서는 머리글이 페이지와 함께 스크롤), 개요는 맨 위 `Needs your attention` 목록 하나에 첫 항목이 `Next step`이며, 결정 영역은 배너(`Changed at Topic v{n}: re-check before you state`, `Re-check now`) → 문구 → `Record your statement` 순서이고, 이해가 정렬되지 않으면 `Agree`가 제출 전에 이유와 함께 막히며(서버가 여전히 권위), 성공 문장은 사안 버전이 넘으면 사라진다. 적용 경계 확장 하나(application attention 정렬의 내부 `redo` 단계, wire·중요도 불변). 변경 뒤 표명 열기는 1280×900 첫 화면 아래 127~143px(보고만). 실제 Chromium이 720px 미만 머리글 접근 불가를 드러내 고쳤고, 전체 게이트가 리포터 `layout-` 접두사 충돌(`screen-measure-`로 개명)을 드러냈다. 12.26 후보 목록은 `deferred-work.md` 25 절, 홈 읽기 지연(전체 e2e 15초 플레이크의 후보 원인)은 13.13의 입력이다.
- Decision: 엔트리 26(개요·결정 화면 사용성 2)을 만든다(사용자 결정, 2026-11-25). 범위는 deferred-work 「Deferred from: epic-experience-conformance 25 overview and decision usability (2026-11-23)」의 12.26 후보 (a)–(q)에서 (k)(13.13에서 끝남)를 뺀 것이며 한 엔트리로는 너무 넓어 계획이 사용자 STOP으로 범위를 정하고 쪼갠다. 순서는 14.2 다음에 13.14, 그다음 12.26, 그다음 13.8이다.
- Decision: S1=A 승인(사용자, 2026-11-27). 12.26은 키보드 포커스·스크롤 (g,h)만 완료하고 바로 13.8을 실행한다. 나머지는 같은 epic의 별도 엔트리 27 B(a,e,o), 28 C(b), 29 D(c,l,p), 30 E(j,m), 31 F(d,i,n), 32 G(f,q)로 보존한다. 이 여섯은 13.8의 선행이 아니다. (k)는 13.13에서 완료. S2–S7은 각각 27–32의 열린 질문이지 승인된 기본값이 아니다. 순서는 이 Notes에 기록하고 13.8의 기존 저장소 선행관계는 바꾸지 않는다.
- 엔트리 26 완료(2026-11-27): 키보드 포커스 링이 scrollport 경계에서 잘리지 않도록 여백을 두고 숨은 작업 모드 알림의 위치 기준을 수정했다. 실제 Chromium의 320×568 EN·KO를 포함한 Tab/Shift+Tab 경로와 세 격리 CSS 음성 대조를 확인했으며, 전체 e2e PG·Turso 각 277/277 통과. 화면보다 큰 포커스 가능 영역의 링 전체와 실제 스크린리더 발화는 별도 한계로 남는다. 후속 후보는 27–32에 보존한다.
- Decision: 이 epic을 닫는다. 2026-12-22 종료 검사를 통과했다 (사용자 결정).
