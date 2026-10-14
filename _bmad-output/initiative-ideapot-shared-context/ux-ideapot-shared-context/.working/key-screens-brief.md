# Key-screen 시안 brief (U52/D47)

`.working/`의 감사 기록이다. 네 시안(S-02, S-03, S-04, S-08)이 같은 shell·시나리오·토큰을 쓰도록 고정한다. 시안은 참고 자료이며 DESIGN.md·EXPERIENCE.md가 우선한다. A-V1 시각 값과 사용성은 미검증이다.

## 1. 읽을 계약

- `../DESIGN.md` 전체 (토큰, Layout & Spacing, Components 표, 공통 포커스·상태·가독성, Do's and Don'ts)
- `../EXPERIENCE.md`의 Voice and Tone, Component Patterns, State Patterns(“일부 관점이 빠짐” 행 포함), Interaction Primitives, Accessibility Floor, 보기 모드 계약, 해당 표면의 Key Flows 단계
- `.agents/skills/bmad-ux/assets/key-screens.md` (renderer 계약)

## 2. 필수 규칙

1. HTML 한 파일, `<html lang="ko">`, inline `<style>` 하나. JS·`<script>`·event handler 속성·외부 URL(`http:`/`https:`/`//`)·`@import`·웹폰트·외부 이미지 금지. 링크는 `href="#..."`만.
2. 색은 아래 base CSS의 12개 토큰 변수만 쓴다. 다른 hex·rgb·named color 금지(`transparent`, `currentColor`는 허용).
3. `<style>` 맨 위 주석에 이 화면을 다스리는 spine 절(DESIGN/EXPERIENCE의 절·행 이름)을 적는다.
4. 제품 UI의 모든 블록 루트에 `data-component="<이름>"`을 단다. 이름은 다음 19개뿐이다: workspace-nav, context-header, context-summary, context-views, claim-record, relation-list, source-record, private-facilitator, sharing-preview, alignment-record, consensus-panel, impact-review, artifact-panel, permission-panel, attention-list, feedback-message, action-control, input-control, detail-disclosure. 새 패턴이 필요하면 만들지 말고 반환 요약에 적는다.
5. 문구는 한국어, EXPERIENCE Voice and Tone을 따른다. lorem·마케팅 문구 금지. 사람의 동기 추측, 동의 유도, 사람 평가 금지.
6. 화면은 로그인한 **준호(전문가)** 시점이다. 준호가 볼 수 없는 원문·제목·이유·존재를 보이지 않는다. 볼 수 없는 근거는 “접근할 수 없는 근거 N개”로만 센다.
7. 상태색 사용: `--warning`은 일부 관점이 빠짐·최신 아님·부분완료·예산 소진, `--error`는 차단·실패, `--success`는 서버가 확인한 작업 결과(예: “표명 저장됨”)에만 쓴다. 인식 상태(검증된 사실·조건부 가정·if 전제·불확실성)와 입장·표명(동의·이견·보류·미표명)은 상태색 없이 `--ink-primary` 텍스트 + 아래 기호·테두리 형태로 구분한다. 색만으로 상태를 전달하지 않는다.
8. 기호 고정표: 검증된 사실 `✓`, 조건부 가정 `◇`, if 전제 `◌`, 불확실성 `?`, 이견 `≠`, 일부 관점이 빠짐 `◐`, 접근할 수 없는 근거 `⊘`, 비공개 `■`, 최신 아님 `↻`, 차단 `✕`, 진행 중·부분완료 `…`. 기호는 항상 텍스트 라벨과 함께 쓰고 기호 `<span>`에 `aria-hidden="true"`를 단다.
9. 차단된 행동은 `disabled`만 쓰지 않는다: `aria-disabled="true"` + `aria-describedby`로 연결한 인접 이유 텍스트 + 다음 행동.
10. 정해지지 않은 정책 수치(질문 예산 등, OQ-4)는 프레임 밖 주석에 “예시 값”으로 표시한다. 시나리오 수(이견 1개 등)는 시나리오 데이터다.
11. 배치는 DESIGN Layout & Spacing(A-V1)을 따른다: 노트북 프레임 1440px, `workspace-nav` 240px + 주 콘텐츠(읽기 폭 최대 960px), 보조 대화가 열릴 때만 오른쪽 360px 패널. 720px 미만은 고정 폭 없이 한 열. spine이 정하지 않은 세부 배치는 컴포넌트 표에 적힌 내용 순서를 따른 가장 단순한 한 열 순서로 두고, 프레임 밖 주석의 “spine 밖 배치 선택”에 적는다.
12. 시맨틱 마크업: `<nav aria-label>`, `<main>`, 제목 순서, `<label>` 연결, 라디오는 `<fieldset>/<legend>`, 버튼은 `<button type="button">`. 포커스 스타일은 base CSS를 쓴다. 이는 마크업 의도이며 접근성 검증 주장이 아니다.

## 3. Base CSS (그대로 복사, 필요한 화면별 규칙만 아래에 추가)

```css
:root{
  --primary:#155E55; --on-primary:#FFFFFF; --surface:#F6F8F7; --surface-raised:#FFFFFF;
  --ink-primary:#172321; --ink-secondary:#4B5855; --border:#D3DCD9; --control-border:#687873;
  --focus-ring:#005FCC; --warning:#765000; --error:#A12828; --success:#286344;
  --font:system-ui,-apple-system,BlinkMacSystemFont,'Segoe UI',sans-serif;
  --s1:4px; --s2:8px; --s3:12px; --s4:16px; --s5:24px; --s6:32px;
  --control-min:44px; --reading-max:960px; --nav-w:240px; --assistant-w:360px;
  --compact:720px; --focus-w:3px; --r-sm:4px; --r-md:8px;
}
*{box-sizing:border-box}
body{margin:0;background:var(--surface);color:var(--ink-primary);font:400 16px/1.55 var(--font)}
h1,h2,h3,h4,p,ul,ol,dl,dd,fieldset{margin:0}
ul,ol{padding-left:var(--s5)}
.t-heading{font:650 24px/1.3 var(--font)}
.t-body{font:400 16px/1.55 var(--font)}
.t-label{font:600 14px/1.4 var(--font)}
.t-meta{font:400 13px/1.45 var(--font);color:var(--ink-secondary)}
a{color:var(--primary);text-decoration:underline;text-underline-offset:2px}
:focus-visible{outline:var(--focus-w) solid var(--focus-ring);outline-offset:var(--s1)}
.mock-page{padding:var(--s6) var(--s5)}
.mock-notice,.mock-annotations{max-width:1440px;margin:0 auto var(--s5);padding:var(--s4);background:var(--surface-raised);border:1px solid var(--border);border-radius:var(--r-md)}
.mock-annotations{margin-top:var(--s5)}
.mock-annotations ol{display:grid;gap:var(--s2)}
.frame{width:1440px;margin:0 auto;background:var(--surface);border:1px solid var(--control-border);border-radius:var(--r-md);overflow:hidden}
.frame.compact{width:390px}
.frame-bar{display:flex;gap:var(--s2);align-items:center;padding:var(--s2) var(--s3);background:var(--surface-raised);border-bottom:1px solid var(--border);font:400 13px/1.45 var(--font);color:var(--ink-secondary)}
.app{display:grid;grid-template-columns:var(--nav-w) minmax(0,1fr);min-height:880px}
.app.with-assistant{grid-template-columns:var(--nav-w) minmax(0,1fr) var(--assistant-w)}
.app.single{display:block;min-height:0}
.workspace-nav{background:var(--surface);color:var(--ink-secondary);font:600 14px/1.4 var(--font);padding:var(--s3);border-right:1px solid var(--border)}
.workspace-nav ul{list-style:none;padding:0;display:grid;gap:var(--s1)}
.workspace-nav a{display:flex;flex-direction:column;justify-content:center;min-height:var(--control-min);padding:var(--s2) var(--s3);border-radius:var(--r-sm);color:var(--ink-secondary);text-decoration:none}
.workspace-nav a[aria-current="page"]{background:var(--surface-raised);color:var(--primary);border:1px solid var(--border)}
main{padding:var(--s5);min-width:0}
.reading{max-width:var(--reading-max);display:grid;gap:var(--s5)}
.panel{background:var(--surface-raised);border:1px solid var(--border);border-radius:var(--r-md);padding:var(--s4)}
.panel.roomy{padding:var(--s5)}
.row{background:var(--surface-raised);border:1px solid var(--border);border-radius:var(--r-sm);padding:var(--s3)}
.stack{display:grid;gap:var(--s3)}
.inline{display:flex;flex-wrap:wrap;gap:var(--s2);align-items:center}
.tag{display:inline-flex;gap:var(--s1);align-items:center;padding:0 var(--s2);border:1px solid var(--control-border);border-radius:var(--r-sm);font:600 14px/1.4 var(--font);color:var(--ink-primary);background:var(--surface-raised)}
.tag.warning{color:var(--warning);border-color:var(--warning)}
.tag.error{color:var(--error);border-color:var(--error)}
.tag.success{color:var(--success);border-color:var(--success)}
.notice{border:1px solid var(--control-border);border-left-width:var(--s1);border-radius:var(--r-sm);padding:var(--s3);background:var(--surface-raised)}
.notice.warning{border-color:var(--warning)}
.notice.error{border-color:var(--error)}
.notice.success{border-color:var(--success)}
.notice .lead{font:600 14px/1.4 var(--font)}
.notice.warning .lead{color:var(--warning)}
.notice.error .lead{color:var(--error)}
.notice.success .lead{color:var(--success)}
.btn{display:inline-flex;align-items:center;justify-content:center;min-height:var(--control-min);min-width:var(--control-min);padding:var(--s3);border-radius:var(--r-sm);font:600 14px/1.4 var(--font);background:var(--primary);color:var(--on-primary);border:1px solid var(--primary);cursor:pointer}
.btn.secondary{background:var(--surface-raised);color:var(--ink-primary);border-color:var(--control-border)}
.btn.danger{background:var(--surface-raised);color:var(--error);border-color:var(--control-border)}
.btn.blocked,.btn[aria-disabled="true"]{background:var(--surface);color:var(--ink-secondary);border-color:var(--control-border);cursor:not-allowed}
.field{display:grid;gap:var(--s1)}
.field input,.field textarea,.field select{font:400 16px/1.55 var(--font);color:var(--ink-primary);background:var(--surface-raised);border:1px solid var(--control-border);border-radius:var(--r-sm);padding:var(--s3);min-height:var(--control-min)}
.choice{display:flex;gap:var(--s2);align-items:center;min-height:var(--control-min)}
.private-group{background:var(--surface);border:1px solid var(--border);border-radius:var(--r-md);padding:var(--s4);margin-left:var(--s3)}
.pin{display:inline-flex;align-items:center;justify-content:center;min-width:20px;height:20px;padding:0 var(--s1);border-radius:var(--r-sm);background:var(--ink-primary);color:var(--on-primary);font:600 12px/1 var(--font);vertical-align:middle}
.sym{font-weight:600}
```

## 4. 공통 shell

- 프레임 바(`aria-hidden="true"`): `IdeaPot — 파일럿 1차 범위: 입력 채널`
- `workspace-nav` (aria-label “공간과 사안”):
  - 공간: **IdeaPot 내부 파일럿**
  - 사안: “파일럿 1차 범위: 입력 채널”(현재 사안), “공유 기본값 관리자 지정”, “질문 예산 정책”
  - 현재 위치는 `aria-current="page"` + “현재 위치” 텍스트 표식
  - 하단: “로그인: 준호(전문가)”, “내 알림 설정”
- `context-header` (S-02·S-08 공통, S-03은 S-02 위에 패널로 열림, S-04도 같은 헤더):
  - 제목(h1): **파일럿 1차 범위: 어떤 입력 채널부터 받을까**
  - 목적: 첫 내부 파일럿에서 받을 입력 채널과 순서를 정한다.
  - 범위: IdeaPot 내부 파일럿 · 관련 구성원 3명(지민 제품 오너, 민서 컨설턴트, 준호 전문가)
  - 버전: 맥락 v14 · 최신 · 10:42 확인
  - 콘텐츠 뷰(`context-views`): 탐색 | 공식 — 선택 표시는 색 + “선택됨” 텍스트
  - 작업 모드: **전체작업** + “간단보기로 전환” 버튼. 작업 모드와 콘텐츠 뷰는 다른 이름·위치로 구분한다.

## 5. 시나리오 데이터 (IdeaPot 내부 파일럿, 2026-10-14)

이름 민서·지민·준호는 PRD A1의 예시 별칭이다. 내용은 이 프로젝트 대화의 실제 결정(D26 기본 비공개, AD-11 provider 데이터 처리 승인, OQ-4 질문 예산, OQ-5 입력 제약)에서 가져왔다.

**불변 조건 (검증된 사실 ✓, 출처 표시)**
- 개인 대화와 자료는 기본 비공개다. 출처: 결정 D26.
- provider 데이터 처리 승인 전에는 비공개 자료를 외부 모델에 보내지 않는다. 출처: 아키텍처 AD-11.

**주장·판단 (탐색 뷰)**
- 제안: “1차 파일럿은 MD·PDF 파일과 Git 문서부터 받는다.” 기여: 지민(제품 오너). 근거: PRD FR-2 입력 목록(✓ 검증된 사실: “PRD FR-2는 Git 문서, PDF·MD·DOCX, 이미지, Slack·Teams, 온라인·오프라인 자료와 직접 기여를 요구한다.”). 이 제안은 아래 조건부 가정에 의존한다.
- ◇ 조건부 가정: “팀 결정의 대부분은 문서에 남아 있다.” 확인할 근거: 최근 결정 기록 표본 검토. 상태: 확인되지 않음.
- ◌ if 전제: “Slack을 쓰지 않았다면 팀이 결정을 문서에 더 남겼을 것이다.” 원리상 확인할 수 없어 참으로 채택하지 않는다.
- ? 불확실성: “Slack 내보내기 권한으로 가져올 수 있는 범위가 확인되지 않았다.” 연결: OQ-5.
- ≠ 이견(준호, 이유 공유됨): “Slack 스레드를 빼면 결정 이유의 상당 부분을 놓친다.”
- ⊘ 접근할 수 없는 근거 1개 (제목·소유자 표시 없음)

**자료(근거)**
- PRD v1.0 FR-2 (공유됨, 준호 열람 가능)
- 파일럿 준비 회의 메모 v3 (지민 작성, 사안 구성원에게 공유)
- 민서의 회의 메모 (민서가 준호에게만 공유) — S-04 차단 상태에서만 등장

**알림 (attention-list, 준호 대상)**
- 지민이 결정 문구 v3에 대한 표명을 요청했습니다. 이유: 관련 구성원(입력 연동 구현). 필요한 행동: S-08에서 동의·이견·보류 표명.
- 근거 “파일럿 준비 회의 메모”가 v2→v3로 바뀌었습니다. 영향: 판단 1개 재검토 필요(S-09).

**결정 (S-08)**
- 결정 문구 v3 (맥락 v14): “1차 파일럿은 MD·PDF 파일과 Git 문서를 받는다. Slack은 내보내기 권한 범위를 확인한 뒤 2차에서 다시 검토한다.”
- 조건: Slack 내보내기 권한 범위를 확인하기 전에는 Slack 자료를 근거로 쓰지 않는다.
- 불확실성: “팀 결정의 대부분은 문서에 남아 있다”는 확인되지 않은 조건부 가정이다.
- 관련 구성원과 참여 이유: 지민(제품 오너, 범위 결정), 민서(컨설턴트, 자료 경로), 준호(전문가, 입력 연동 구현)
- 이해 정렬과 표명은 서로 다른 열: 지민 — 정렬 확인됨(v14) / 동의(v3) / 이유 공유됨: “1차 일정 안에서 검증 가능한 입력부터 시작한다.” · 민서 — 정렬 기록은 준호 권한으로 확인할 수 없음 / 보류(v3) / “이유는 공유되지 않았습니다.” · 준호(나) — 정렬 확인됨(v14) / 미표명
- 상태: 합의 아님 — 관련 구성원 3명 중 동의 1, 보류 1, 미표명 1

## 6. 주석 블록 (프레임 밖, 모든 시안 공통 머리)

`.mock-notice`에 다음을 넣는다: 시안 제목, “S-0X 시안 — 참고 자료. DESIGN.md·EXPERIENCE.md와 다르면 계약이 우선한다. A-V1 시각 값과 사용성, 렌더링 접근성은 검증되지 않았다. U52/D47.” 그리고 시점(준호)과 데이터 출처(이 brief §5).

`.mock-annotations`에 번호 목록: 각 `.pin` 번호가 가리키는 spine 행(예: “EXPERIENCE State Patterns — 일부 관점이 빠짐”), 예시 값, “spine 밖 배치 선택” 항목.
