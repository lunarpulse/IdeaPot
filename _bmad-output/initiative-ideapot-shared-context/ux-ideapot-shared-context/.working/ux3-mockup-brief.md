# 시안 갱신 brief — UX-3 구성 (2026-11-12)

`.working/`의 작업 기록이다. `key-screens-brief.md`(U52/D47)를 대체하지 않고 그 위에 더한다. 두 문서가 다르면 이 문서가 우선하고, 어느 쪽이든 DESIGN.md·EXPERIENCE.md가 우선한다.

## 1. 먼저 읽을 것

- `key-screens-brief.md` 전체: 필수 규칙 12개, base CSS, 시나리오 데이터, 주석 블록. 모두 그대로 적용한다.
- `../EXPERIENCE.md`의 § 사안 안의 탐색 구성, § 기본 보기 예산, § 보기 모드 계약, Voice and Tone, Component Patterns, State Patterns.
- `../DESIGN.md`의 Layout & Spacing, Components.

## 2. 바뀐 것

1. **사안은 개요 + 작업 영역이다.** 영역 목록은 `workspace-nav` 안, 현재 사안 아래에 둔다. 본문 위에 탭 줄을 만들지 않는다. 영역에 번호·진행 막대·완료 표시를 붙이지 않는다.
2. **사용자 문구에 내부 표면 코드를 쓰지 않는다.** "S-08에서 표명", "(S-09)" 같은 표기를 "결정 영역에서 표명", "영향 영역"으로 바꾼다. 결정 번호(D26), AD 번호, OQ 번호는 시나리오 데이터의 출처 표기이므로 그대로 둔다. 프레임 밖 `.mock-notice`와 `.mock-annotations`에서는 표면 코드를 써도 된다.
3. **작성 폼은 주문형이다.** 기본 상태 프레임에는 폼을 열지 않고 여는 버튼만 둔다. 폼을 보여야 하면 "연 상태"임을 프레임 제목에 적은 별도 프레임에 둔다.
4. **기본 보기 예산(보고만).** 1440px 기본 상태 프레임 하나가 길이 2,700px, 입력 1, 버튼 8, 본문에서 주요 행동까지 탭 정지 15를 넘지 않게 한다. 넘으면 고치지 말고 반환 요약에 수치를 적는다.
5. **작업 모드.** 1440px 프레임은 "작업 모드: 전체작업"과 "간단보기로 전환" 버튼, 390px 간단보기 프레임은 "작업 모드: 간단보기 · 읽기 전용"과 "전체작업으로 전환" 버튼을 둔다(기존과 같다).

## 3. 공통 shell v2

프레임 바 바로 아래, `.app` 앞에 건너뛰기 링크를 둔다. 한 문서에 프레임이 여럿이므로 id는 프레임마다 다르게 한다.

```html
<a class="skip-link" href="#main-a">본문으로 건너뛰기</a>
```

사안 화면의 `workspace-nav`는 아래 구조다. 현재 영역 하나에만 `aria-current="page"`와 "현재 위치"를 둔다.

```html
<nav class="workspace-nav" data-component="workspace-nav" aria-label="공간과 사안">
<p class="t-label">공간</p>
<ul><li><a href="#">IdeaPot 내부 파일럿 <span>공간 홈</span></a></li></ul>
<p class="t-label nav-group">현재 사안</p>
<p class="nav-topic">파일럿 1차 범위: 입력 채널</p>
<ul aria-label="이 사안의 영역">
<li><a href="#" aria-current="page">개요 <span>현재 위치</span></a></li>
<li><a href="#">근거와 주장</a></li>
<li><a href="#">이해와 입장</a></li>
<li><a href="#">결정</a></li>
</ul>
<p class="t-meta nav-divider">그 밖</p>
<ul aria-label="이 사안의 그 밖 영역">
<li><a href="#">영향</a></li>
<li><a href="#">산출물</a></li>
<li><a href="#">개념</a></li>
<li><a href="#">고객 중계</a></li>
</ul>
<p class="t-label nav-group">다른 사안</p>
<ul><li><a href="#">공유 기본값 관리자 지정</a></li><li><a href="#">질문 예산 정책</a></li></ul>
<p class="t-meta nav-group">로그인: 준호(전문가)</p>
<ul><li><a href="#">내 알림 설정</a></li><li><a href="#">로그아웃</a></li></ul>
</nav>
```

공간 홈(S-01)의 `workspace-nav`에는 영역 목록이 없다: 공간(현재 위치), 사안 세 개, 로그인·알림 설정·로그아웃.

390px 프레임은 기존처럼 nav를 "탐색 열기" 버튼으로 접는다.

화면별 CSS 영역에 아래를 더한다. 색은 기존 12개 토큰 변수만 쓴다.

```css
.skip-link{display:block;padding:var(--s2) var(--s3);background:var(--surface-raised);border-bottom:1px solid var(--border);font:600 14px/1.4 var(--font)}
.nav-group{margin-top:var(--s4)}
.nav-topic{padding:var(--s1) var(--s3);color:var(--ink-primary)}
.nav-divider{margin:var(--s2) 0 var(--s1);padding:var(--s2) var(--s3) 0;border-top:1px solid var(--border)}
.area-status{list-style:none;padding:0;display:grid;gap:var(--s2)}
.area-status li{display:flex;flex-wrap:wrap;justify-content:space-between;gap:var(--s2);align-items:center;min-height:var(--control-min);padding:var(--s2) var(--s3);border:1px solid var(--border);border-radius:var(--r-sm)}
```

본문은 `<main id="main-a">`처럼 건너뛰기 링크의 대상 id를 단다.

## 4. 컴포넌트 배정

새 컴포넌트를 만들지 않는다. 19개 이름만 쓴다.

- 개요의 "영역별 상태"는 `context-summary`의 일부다(`data-component="context-summary"`, `aria-label="영역별 상태"`).
- "내게 필요한 행동"은 `attention-list`다. 첫 항목이 다음 한 걸음이다.
- 결정·이해와 입장 영역 위쪽의 "이 판단이 기대는 근거"는 `context-summary` + `detail-disclosure`다.
- 프레임 밖 주석의 "spine 밖 배치 선택"에 이 문서가 정하지 않은 배치 선택을 적는다.

## 5. 영역별 상태에 쓸 시나리오 값 (준호 시점)

`key-screens-brief.md` §5에서 센 값이다. 새 사실을 만들지 않는다.

- 근거와 주장: 자료 2개 · 주장과 조건 6개 · 접근할 수 없는 근거 1개
- 이해와 입장: 내 이해 정렬 확인됨(맥락 v14) · 내 이견 1개(이유 공유됨)
- 결정: 결정 문구 v3 · 합의 아님 · 동의 1, 보류 1, 미표명 1 · 내 표명 없음

다른 구성원의 이름은 상태 줄에 넣지 않는다. 준호가 볼 수 없는 기록은 개수에 넣지 않는다.

내게 필요한 행동(준호):

1. 지민이 결정 문구 v3에 대한 표명을 요청했습니다. 이유: 관련 구성원(입력 연동 구현). → 결정 영역에서 동의·이견·보류 표명
2. 근거 "파일럿 준비 회의 메모"가 v2에서 v3로 바뀌었습니다. 영향: 판단 1개 재검토 필요. → 영향 영역

## 6. 점검

- `key-screens-brief.md` §2의 규칙 1(스크립트·외부 URL·웹폰트 금지), 2(색 토큰), 4(`data-component` 19개), 9(차단 이유 인접)를 다시 확인한다.
- 요약과 접힌 상태가 준호의 이견, 미확인 조건부 가정, 접근할 수 없는 근거 1개를 지우지 않는다.
- `.mock-notice`의 출처 표기에 "U52/D47, UX-3 구성으로 갱신 2026-11-12"를 적는다.
- git 명령, 빌드, 테스트를 실행하지 않는다. 자기 파일 하나만 고친다.
