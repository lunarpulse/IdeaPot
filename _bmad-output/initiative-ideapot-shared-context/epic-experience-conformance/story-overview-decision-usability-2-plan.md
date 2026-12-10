---
title: '개요·결정 화면 사용성 2: 키보드 포커스 링과 좁은 화면 스크롤'
type: 'feature'
ticket: '26'
created: '2026-11-26'
status: done
baseline_revision: '9f9691afe6'
route: 'full'
risk: 'medium'
model: 'GPT-6.2-Astra Medium'
---

## Intent

**결정 S1=A (사용자, 2026-11-27).** 12.26은 이월 (g) Tab으로 이동할 때 잘리는 포커스 링, (h) 320×568에서 화면 낭독용 작업 모드 알림이 만드는 문서 루트의 여분 스크롤만 고친다. 12.25와 13.14는 완료됐다. 12.26 완료 뒤 다음 실행은 **13.8**이다. S2–S7은 12.27–32의 미결 질문이며 이 계획의 선행 조건이 아니다. 시작을 막는 선택 없음. 구현 시작 시점 HEAD를 `baseline_revision`에 기록한다.

근거: `deferred-work.md`의 12.25 절 (g,h), `story-overview-decision-usability-plan.md`의 K1-M, epic Notes의 2026-11-27 Decision. 12.25가 보고한 값은 링 7px 중 2–7.5px 잘림, 시드 사안 EN 320×568 루트 여분 14px다. 수용 기준은 과거 수치의 재현이 아니라 **실제 키보드 경로에서 손실 0, 문서 넘침 0, 본문은 계속 스크롤 가능**이다.

## 설계와 파일 소유권

|배치·소유|변경과 경계|
|---|---|
|K1 · 화면 담당 — `style/tailwind.css`만|`.skip-link`(514행 부근)의 초점 시 상단 여백을 기존 `--ds-space-2`(8px)로 확보한다. 숨김 transform·Tab 첫 순서·`#main-content` 이동은 보존한다. 활성 스크롤 용기(`.screen`, 719.98px 이하 `.app-content`, 스크롤 가능한 `.workspace-nav`·`.private-facilitator`)에 기존 토큰의 `scroll-padding`을 적용해 3px outline + 4px offset 여백을 확보한다. 용기 경계에 실제 여백이 없는 경우 같은 토큰으로 해당 경계만 보완하고 실측한다. 동일 경로에 scroll-margin과 padding을 중복 적용하지 않는다. `.work-mode`에 `position: relative`를 두어 절대 위치 알림의 containing block을 그 컨트롤에 한정한다. 전역 `.visually-hidden`은 바꾸지 않는다.|
|K1-M · 브라우저 담당 — 저장소 밖 진단|첫 CSS 배치 직후 아래 실측표를 확인한다. CSSOM의 계산값만 보지 말고 실제 scroll owner와 포커스 경계를 잰다. 막힌 키 경로와 잘린 변/양을 기록한 뒤 해결하고 넘어간다.|
|K2 · e2e 담당 — `e2e/support.ts`, 기존 `e2e/overview-decision-usability.spec.ts`|구조 접근·라우팅·기하 측정은 공용 helper, 사용 시나리오와 합격 판단은 spec. 기존 등록 spec에 독립 시험 **두 개**(G1 키보드 링, G2 루트/모드 알림)를 추가한다. 새 spec/reporter/접두사·별도 인프라는 만들지 않는다.|
|K3 · 게이트/기록 담당 — `README.md` suite 수치와 이 계획의 구현 기록|기존 목록·이름을 보존하고 두 시험을 추가한 수와 시나리오, 실제 양 스택 결과를 기록한다. 보고에는 뷰포트, 방향, 제어 종류, 잘린 변과 픽셀, scroll 범위만 남긴다.|

`crates/web/src/app_shell.rs:138`의 skip link, `work_mode.rs:302`의 `role=status` 및 명시 전환 후에만 넣는 문구는 **읽기 전용 계약**이다. EN/KO 문장·카탈로그 키, 노출·권한(AD-8), 원시 UUID 비노출, 이벤트·ledger·읽기 모델·서버 권위·wire·DB, 12.25의 표시 순서·기본 보기 및 보고 전용 높이 목표는 불변이다. 내비 정책·머리글 압축·시각 순서 감사·실제 스크린리더 발화 판정은 A의 범위가 아니다. 루트 overflow를 숨기거나 body에 고정 위치를 주거나 링을 줄여 통과하지 않는다.

## Tasks & Acceptance

1. **G1 · 키보드 경로.** 실제 Chromium의 깨끗한 인증 페이지에서 합성 사안을 열고 키보드 Tab으로 건너뛰기 링크에 도달한다. 첫 포커스에서 상단 링을 잰 뒤 Enter로 `#main-content`에 이동한다. 새 방문에서는 링크를 활성화하지 않고 헤더→스크롤 본문의 앞/뒤쪽 독립 컨트롤로 Tab, Shift+Tab으로 돌아온다. 초점 때문에 본문 scrollTop이 실제로 변한 정방향·역방향 사례 각각 1개 이상을 요구한다. 패널 열린 데스크톱에서는 패널 안 첫/끝 독립 컨트롤도 거친다. 내비가 스크롤하는 배치에서는 내비 링크의 양 끝도 잰다. 버튼이 아닌 main 자체에는 링을 강제하지 않는다.
2. **G1 측정법.** 각 대상의 `document.activeElement`, `:focus-visible`, 계산된 outline(실선 3px, offset 4px)을 확인한다. border box를 네 방향으로 7px 확장하고 viewport와 overflow가 clip/hidden/auto/scroll인 각 조상의 **실제 client box**(테두리·스크롤바 제외)의 교집합과 비교한다. 각 축은 그 축을 자르는 조상만 고려한다. 잘린 변이 있으면 실패(부동소수점 비교 오차 0.1 CSS px 이내만 허용). 기하를 얻기 전에 클릭·직접 focus·scrollIntoView·스크롤 위치 쓰기를 해서는 안 된다. 좁은 창에서는 루트가 아닌 `.app-content`가, 넓은 창에서는 `.screen`이 움직였음을 확인한다.
3. **G2 · 알림과 스크롤.** 320×568 EN에서 머리글이 창보다 길어지는 12.25 시드 상태를 사용한다. 먼저 높이 조건을 단언해 짧은 fixture가 거짓 통과하지 않게 한다. `document.scrollingElement.scrollHeight - clientHeight == 0`, `scrollWidth - clientWidth == 0`. `.app-content`에는 양의 세로 범위가 있고 끝의 행동까지 키보드로 도달한 뒤 토글로 돌아올 수 있다. 두 지점 모두 루트 scrollTop=0. 모드 알림은 최초 비어 있고 상태 영역이 하나다. 명시적 전환 시 기존 카탈로그의 해당 모드 문구가 그 영역에 나타나며 다시 그려도 별도 알림 영역이 생기지 않는다. 알림을 display:none/aria-hidden으로 지우면 실패해야 한다. 실제 낭독 성공을 DOM 증거로 주장하지 않는다.

|실측 창/상태|확인할 차이|
|---|---|
|320×568 EN, KO 대조·패널 닫힘|G1/G2의 핵심 경로. 영문 긴 시드가 결함 유발 조건, 한국어는 현지화된 상태와 루트/가로 넘침 음성 대조. KO에 영문과 같은 머리글 높이를 요구하지 않는다.|
|390×844, 719px와 720px 폭(높이 900)|skip link·본문 양방향 링; compact 경계에서 scroll owner 전환. 내비 여닫기 정책은 바꾸지 않는다.|
|1280×900 패널 열림/닫힘, 1391×900 열림, 1440×900 닫힘|헤더·내비·본문·패널의 서로 다른 scrollport에서 포커스 추적. 기존 1200×800에서 열린 패널의 `Ask privately`도 계속 도달/표시된다.|

**가드(구현 때).** 같은 fixture·브라우저 설정으로 제품 수정 전/후 G1·G2를 비교한다. 독립 음성 대조: 최종 패치의 skip-link 상단 여백만 회수하면 G1 첫 링크가, 스크롤 경계 여백만 회수하면 G1 경계 사례가, `.work-mode`의 위치 지정만 회수하면 G2 루트가 실패하는지 확인한다. 선택적 회수는 격리한 빌드에서만 수행하고 돌려놓은 뒤 같은 시험이 통과함을 기록한다. 사용자의 미커밋 변경을 되돌리지 않는다. 구조 selector가 없어서 실패한 것을 결함 검출 증거로 쓰지 않는다.

## Build STOP과 완료 게이트

- **B1 경계:** 마크업·포커스 이동 JS·루트 소유권·카탈로그 또는 내비/패널 동작 변경 없이는 해결할 수 있을 때가 아니라, **그런 변경이 필요할 때만** 중단하고 실패한 viewport/경로/측정과 대안을 제출한다. 새 제품 선택이 없으면 CSS와 fixture 안에서 해결한다.
- **B2 측정:** 첫 변경 직후 실측에서 링 잘림, 가로 넘침, 44px 독립 컨트롤 축소, 스크롤 불가, 읽기/작업 모드 전환·상태 알림 손실이 있으면 다음 배치로 넘어가지 않는다. 기하 증거 없이 320×568 합격 처리 금지. 과거 절대 수치(14px)를 강제하거나 새 높이 목표를 도입하지 않는다.
- **B3 가드/기존 규약:** 음성 대조가 결함을 잡지 못하면 동일한 읽기 상태·스크롤 위치·포커스 경로를 확인하고 실제 경계에 닿는 fixture로 고친다. 양 스택 차이 또는 다른 회귀는 근거를 남겨 해결한다. assertion 삭제·skip·quarantine·timeout 상향·고정 sleep·재시도 통과로 대체하지 않는다.
- **실행 순서:** 전용 compose 배포, checkout당 cargo/compose 한 실행, 상속한 `CARGO_TARGET_DIR` 사용. K1-M → 두 새 시험과 기존 `experience-gate`, `work-mode`, `private-panel-usability`, `overview-decision-usability`를 compose PG·Turso에서 이름으로 좁게 실행 → `cargo xtask verify`, `cargo xtask experience-check` 및 `--self-test`, `npm --prefix e2e run check:helpers`, `check:helpers:self-test`, `report:self-test`(같은 npm prefix) → 전용 **테스트** 스택에서 `e2e/compose-e2e.sh pg`, `e2e/compose-e2e.sh turso` 각각 전체. 일반 배포 볼륨을 사용하지 않는다.
- **완료 증거:** README 기준 86 spec/275 tests에서 기존 275개 이름·검증 의도 전부 유지. 두 추가로 `--list`가 86 spec/277 tests, 전체가 PG **277 passed**, Turso **277 passed**여야 한다(구현 착수 전 독립 추가 시험이 들어오면 그 기준 +2도 모두 유지). 각 배치에서 실행 명령·종료 코드·익명 측정값·로그 위치·가드 실패/복원과 재실행 결과를 이 계획에 남긴다. B–G 완료를 요구하지 않는다.

## 범위 인계

`tickets.toml`의 12.27(a,e,o)/S2, 12.28(b)/S3, 12.29(c,l,p)/S4, 12.30(j,m)/S5, 12.31(d,i,n)/S6, 12.32(f,q)/S7에 원래 후보와 열린 질문을 보존했다. (k)는 13.13에서 완료했다. 오늘 정한 것은 S1뿐이다. 계획 작업에서는 제품·시험·빌드를 실행하지 않았다.

## Implementation Notes

### K1 · K1-M — CSS와 첫 실제 브라우저 측정

- `style/tailwind.css`: skip link 상단 8px, `.screen`·`.app-content`·내비·개인 패널의 scroll-padding 8px, `.work-mode`의 숨은 상태 영역 위치 기준을 해당 행으로 변경했다. 홈의 독립 `.work-mode` 행은 실제 측정에서 컨트롤이 경계에 닿아 상하좌우 실제 padding 8px을 더했다.
- 기존 `overview-decision-usability.spec.ts` PG 스모크는 5/5 통과했다. 별도 K1-M 실제 Chromium 측정(`/tmp/ideapot-1226-measure/`)에서 320×568 EN 독립 작업 모드 버튼 오른쪽 링 3.67px, 720×900 상단 링 7px 잘림을 각각 발견해 padding을 보완하고 재측정했다. 최종 재측정에서 지정 창의 키보드 도달 독립 컨트롤 링 잘림 0; 320×568 EN·KO 루트 가로·세로 넘침 0, 본문 스크롤 범위 6615/6340px. 719px은 `.app-content`, 720px은 `.screen`이 정·역방향 포커스로 스크롤됐다. 1200×800 열린 패널의 `Ask privately`에 닿았고 링 손실은 없었다.
- EN 320×568의 긴 결정 fixture 헤더 끝은 y=614.39px였다. skip link에서 Enter는 `#main-content`에 포커스를 옮겼다. 모드 상태는 처음 비고 명시적 전환 뒤에만 `Work mode: Simple view · read-only`가 나타났다. 측정은 기하와 DOM 근거이며 스크린리더 실제 발화나 스크린샷 기반 paint 검증은 아니다.
- 화면보다 큰 포커스 가능 `.member-states__scroll` 영역(높이 약 1609px)의 링 전체는 568px 창에 동시에 들어갈 수 없다. 독립 컨트롤의 링 합격과 구분해 기록하며 그 영역 전체가 보인다고 주장하지 않는다. CSS 가드 회수는 K2 이후 수행한다.

### K2 — 키보드 경로와 루트 스크롤 회귀

- `e2e/support.ts`에 현재 포커스 요소의 outline과 각 clipping 조상의 client box를 축별로 비교하는 읽기 전용 기하 helper를 더했다. `overview-decision-usability.spec.ts`의 두 시험은 실제 Tab·Shift+Tab 경로, 창 크기·패널 상태, 긴 헤더의 루트 스크롤과 명시적 모드 전환의 상태 영역을 확인한다.
- 첫 PG 실행은 6/7: 모드 전환이 예약한 두 프레임 뒤 포커스 복귀와 시험의 Tab이 경쟁해 viewport 단언에서 실패했다. 진단에서 처음 도달한 요소의 링 손실은 0이고 이후 포커스가 전환 버튼으로 돌아가는 것을 관찰했다. 제품의 예약된 복귀를 기다린 뒤 Tab을 시작하도록 시험을 고쳤으며 viewport 단언을 유지했다.
- 정적 검사: helper 검사 86파일 위반 0, helper·report 자체 시험 통과, 변경 TS strict 검사 통과. 수정 뒤 PG `overview-decision-usability.spec.ts` 7/7 통과(`local://5075.log`); Turso 같은 스펙도 통과(`/tmp/ideapot-1226-gates/turso-overview-decision-usability.spec.ts.log`). 나머지 스펙·가드·전체 관문은 별도 기록한다.

### K3 — 리뷰·가드·전체 관문

- 독립 CSS·시험 리뷰(GPT-6.1-Terra High)는 구체적 결함을 발견하지 않았다. 시각적 paint와 실제 보조기술 발화는 자동 기하·DOM 검사로 증명하지 않는다.
- 격리 이미지의 세 CSS 음성 대조: skip link 상단 여백을 없애자 G1이 위쪽 링 7px 손실, scroll-padding을 없애자 G1이 작업 모드 버튼 아래쪽 7.390625px 손실, `.work-mode` 위치 지정을 없애자 G2가 루트 세로 넘침 143px을 각각 검출했다(`/tmp/ideapot-1226-guards/{skip,scroll,status}-test.log`). 저장소 CSS는 바꾸지 않았고 이후 정상 코드의 PG 스펙이 다시 통과했다.
- 좁은 실행: `overview-decision-usability`, `experience-gate`, `work-mode`, `private-panel-usability` 모두 PG·Turso 통과(`/tmp/ideapot-1226-gates/`). fmt, workspace clippy, 서버 clippy, wasm clippy, `cargo xtask verify`, `experience-check`·`--self-test` 종료 0.
- 첫 전체 PG는 `withdrawal.spec.ts`의 reflected-read 15초 대기에서 1건 실패(274 통과, 2 미실행), 같은 백엔드 단독 1회 재실행은 1/1 통과했다. 이후 전체 PG 277/277(25.1분), 전체 Turso 277/277(30.1분), 실패·미실행 0(`/tmp/ideapot-1226-gates/final-{pg,turso}/`). 보고 전용 경험 예산은 각 30화면 중 14건 초과다.

## Review Triage Log

- 독립 CSS·시험 리뷰(GPT-6.1-Terra High) 한 번: 구체적 결함을 발견하지 않았다. 따라서 지적별 처분(patch/reject)은 기록할 것이 없다. 시각적 paint와 실제 보조기술 발화는 자동 기하·DOM 검사로 증명하지 않는다고 함께 적었다. [Implementation Notes, K3 첫 항목]
- 심각도 집계, 리뷰 렌즈 이름, 리뷰가 후속 리뷰를 권고했는지에 대한 기록은 없다: 이 플랜에는 위 한 줄 외에 리뷰 렌즈·지적 기록이 없다. 확인한 곳: 이 플랜 전체, epic Notes의 12.26 항목(2026-11-27 Decision, 엔트리 26 완료), `deferred-work.md`의 12.26 항목(711, 720행), `git show --stat 6d09c03 2b0bf21` 커밋 메시지. [위 출처 전부 검토, 추가 리뷰 기록 없음]
- 구현 중 시험 쪽 결함 하나가 리뷰가 아닌 첫 PG 실행에서 드러나 고쳐졌다(아래 Auto Run Result의 검증 항목 참조). [Implementation Notes, K2 둘째 항목]

## Auto Run Result

**Summary.**
- 키보드 포커스 링이 scrollport 경계에서 잘리지 않도록 `style/tailwind.css`를 고쳤다: skip link 초점 시 상단 여백을 `top: var(--ds-space-2)`(8px)로, `.screen`·719.98px 이하 `.app-content`·스크롤 가능한 내비와 개인 패널에 `scroll-padding: var(--ds-space-2)`를 적용했다. [6d09c03 `style/tailwind.css` diff; Implementation Notes K1]
- 숨은 작업 모드 상태 알림(`role=status`)의 위치 기준을 해당 행으로 한정하려고 `.work-mode`에 `position: relative`를 두었다. 홈의 독립 `.work-mode` 행은 실제 측정에서 컨트롤이 경계에 닿아 8px padding을 더했다. [6d09c03 `style/tailwind.css` diff; Implementation Notes K1 첫 항목]
- 320×568에서 문서 루트의 여분 스크롤이 없어지고(EN·KO 루트 가로·세로 넘침 0) 본문(`.app-content`)은 계속 스크롤된다(범위 6615/6340px). [Implementation Notes K1 둘째 항목]
- 커밋 6d09c03의 변경 파일은 여섯 개뿐이며 (`README.md`, `deferred-work.md`, 이 계획, `e2e/overview-decision-usability.spec.ts`, `e2e/support.ts`, `style/tailwind.css`) 마크업·카탈로그·서버·wire·DB 파일은 포함되지 않는다. 이는 계획의 경계 선언과 별개로 기록된 사실이다. [`git show --numstat 6d09c03`]

**Files changed.** `git show --numstat 6d09c03`의 정확한 수치(추가/삭제): `style/tailwind.css` 11/1, `e2e/support.ts` 111/0(포커스 링·clipping 조상 기하 helper), `e2e/overview-decision-usability.spec.ts` 271/4(시험 둘 추가), `README.md` 2/2(suite 수치 275→277, 이 스펙 설명 five→seven tests), `deferred-work.md` 1/0(12.26 해소 기록), 이 계획 24/2. 완료 표기는 2b0bf21에서 이 계획의 `status: done`과 epic 파일 1줄(`git show --stat`상 2 files, 2 insertions, 1 deletion). [`git show --numstat 6d09c03`, `git show --stat 2b0bf21`; README diff]

**Review.** 독립 CSS·시험 리뷰 한 번, 구체적 결함 없음. 세부는 위 Review Triage Log. [Implementation Notes K3]

**Verification (local PG and Turso compose, not hosted CI).**
- 실제 Chromium 측정(`/tmp/ideapot-1226-measure/`): 첫 CSS 배치 뒤 320×568 EN 독립 작업 모드 버튼 오른쪽 링 3.67px, 720×900 상단 링 7px 잘림을 발견해 padding을 보완하고 재측정했다. 최종 재측정에서 지정 창의 키보드 도달 독립 컨트롤 링 잘림 0. [K1 둘째 항목]
- 719px은 `.app-content`, 720px은 `.screen`이 정·역방향 포커스로 스크롤됐고, 1200×800 열린 패널의 `Ask privately`에 도달했으며 링 손실은 없었다. EN 320×568 긴 결정 fixture 헤더 끝은 y=614.39px, skip link Enter는 `#main-content`로 이동, 모드 상태는 처음 비고 명시적 전환 뒤에만 `Work mode: Simple view · read-only`가 나타났다. [K1 둘째·셋째 항목]
- 세 CSS 음성 대조(격리 이미지): skip link 상단 여백 제거 → G1이 위쪽 링 7px 손실 검출; scroll-padding 제거 → G1이 작업 모드 버튼 아래쪽 7.390625px 손실 검출; `.work-mode` 위치 지정 제거 → G2가 루트 세로 넘침 143px 검출(`/tmp/ideapot-1226-guards/{skip,scroll,status}-test.log`). 저장소 CSS는 바꾸지 않았고 이후 정상 코드의 PG 스펙이 다시 통과했다. [Implementation Notes K3 둘째 항목]
- 처음 PG 스펙 실행은 6/7: 모드 전환이 예약한 두 프레임 뒤 포커스 복귀와 시험의 Tab이 경쟁해 viewport 단언에서 실패했다(링 손실 0, 이후 포커스가 전환 버튼으로 복귀). 제품의 예약된 복귀를 기다린 뒤 Tab을 시작하도록 시험을 고쳤고 viewport 단언은 유지했다. 수정 뒤 PG 스펙 7/7(`local://5075.log`), Turso 같은 스펙 통과. [Implementation Notes K2 둘째 항목(실패)·셋째 항목(수정 뒤 PG 7/7, Turso 통과)]
- 정적 검사: helper 검사 86파일 위반 0, helper·report 자체 시험 통과, 변경 TS strict 검사 통과. [Implementation Notes K2 셋째 항목]
- 좁은 실행(`overview-decision-usability`, `experience-gate`, `work-mode`, `private-panel-usability`) PG·Turso 통과; fmt, workspace clippy, 서버 clippy, wasm clippy, `cargo xtask verify`, `experience-check`·`--self-test` 종료 0(`/tmp/ideapot-1226-gates/`). [Implementation Notes K3 셋째 항목]
- 첫 전체 PG는 `withdrawal.spec.ts`의 reflected-read 15초 대기에서 1건 실패(274 통과, 2 미실행); 같은 백엔드 단독 1회 재실행은 1/1 통과. 이후 전체 PG 277/277(25.1분), 전체 Turso 277/277(30.1분), 실패·미실행 0(`/tmp/ideapot-1226-gates/final-{pg,turso}/`). 이 실패의 원인 분석은 기록이 없다. [Implementation Notes K3 넷째 항목]
- 보고 전용 경험 예산은 각 30화면 중 14건 초과다(실패 조건 아님). [Implementation Notes K3 넷째 항목]

**Residual risks.**
- 화면보다 큰 포커스 가능 `.member-states__scroll` 영역(높이 약 1609px)의 링 전체는 568px 창에 동시에 들어갈 수 없다. 독립 컨트롤의 링 합격과 구분하며 그 영역 전체가 보인다고 주장하지 않는다. [K1 넷째 항목; epic Notes 엔트리 26 완료; deferred-work 720행]
- 측정은 기하와 DOM 근거이며 실제 스크린리더 발화나 스크린샷 기반 paint 검증이 아니다. [K1 셋째 항목; K3 첫 항목; deferred-work 720행]
- 세 CSS 음성 대조는 기록상 PG에서 확인했다(`deferred-work.md`: "세 CSS 음성 대조는 PG에서 확인했다"). Turso: 기록 없음. [deferred-work 720행; Implementation Notes K3 둘째 항목]
- 전체 PG 첫 실행의 `withdrawal.spec.ts` 15초 대기 실패의 원인은 기록이 없다. 통과는 두 번 기록됐다: 같은 백엔드 단독 재실행 1/1, 그리고 이후 전체 PG 277/277(실패·미실행 0). [Implementation Notes K3 넷째 항목]
