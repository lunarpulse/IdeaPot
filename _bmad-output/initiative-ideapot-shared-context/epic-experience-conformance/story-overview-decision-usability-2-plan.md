---
title: '개요·결정 화면 사용성 2: 키보드 포커스 링과 좁은 화면 스크롤'
type: 'feature'
ticket: '26'
created: '2026-11-26'
status: ready-for-dev
baseline_revision: ''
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
