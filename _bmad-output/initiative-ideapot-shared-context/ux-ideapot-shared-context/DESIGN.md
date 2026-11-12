---
name: IdeaPot
title: "IdeaPot Shared Context — Visual Design"
description: "제안된 시각 계약: 맥락·근거·이견·불확실성을 명료하게 살피는 차분한 협업 작업 공간."
status: final
stage: final
created: 2026-10-12
updated: 2026-11-12
sources:
  - ../prd-ideapot-shared-context/prd-ideapot-shared-context.md
  - ../prd-ideapot-shared-context/addendum.md
  - ../brief-ideapot-shared-context/brief-ideapot-shared-context.md
  - ../brief-ideapot-shared-context/addendum.md
  - ../forge-ideapot-shared-context/decisions.md
colors:
  primary: "#155E55"
  on-primary: "#FFFFFF"
  surface: "#F6F8F7"
  surface-raised: "#FFFFFF"
  ink-primary: "#172321"
  ink-secondary: "#4B5855"
  border: "#D3DCD9"
  control-border: "#687873"
  focus-ring: "#005FCC"
  warning: "#765000"
  error: "#A12828"
  success: "#286344"
typography:
  heading:
    fontFamily: "system-ui, -apple-system, BlinkMacSystemFont, 'Segoe UI', sans-serif"
    fontSize: 24px
    fontWeight: 650
    lineHeight: 1.3
  body:
    fontFamily: "system-ui, -apple-system, BlinkMacSystemFont, 'Segoe UI', sans-serif"
    fontSize: 16px
    fontWeight: 400
    lineHeight: 1.55
  label:
    fontFamily: "system-ui, -apple-system, BlinkMacSystemFont, 'Segoe UI', sans-serif"
    fontSize: 14px
    fontWeight: 600
    lineHeight: 1.4
  meta:
    fontFamily: "system-ui, -apple-system, BlinkMacSystemFont, 'Segoe UI', sans-serif"
    fontSize: 13px
    fontWeight: 400
    lineHeight: 1.45
rounded:
  sm: 4px
  md: 8px
spacing:
  '1': 4px
  '2': 8px
  '3': 12px
  '4': 16px
  '5': 24px
  '6': 32px
  control-min: 44px
  reading-max: 960px
  navigation-width: 240px
  assistant-width: 360px
  breakpoint-compact: 720px
  focus-width: 3px
components:
  workspace-nav:
    backgroundColor: "{colors.surface}"
    textColor: "{colors.ink-secondary}"
    typography: "{typography.label}"
    rounded: "{rounded.sm}"
    padding: "{spacing.3}"
    width: "{spacing.navigation-width}"
    selectedBackgroundColor: "{colors.surface-raised}"
    selectedTextColor: "{colors.primary}"
  context-header:
    backgroundColor: "{colors.surface-raised}"
    textColor: "{colors.ink-primary}"
    typography: "{typography.heading}"
    rounded: "{rounded.md}"
    padding: "{spacing.4}"
    minHeight: "{spacing.6}"
  context-summary:
    backgroundColor: "{colors.surface-raised}"
    textColor: "{colors.ink-primary}"
    typography: "{typography.body}"
    rounded: "{rounded.md}"
    padding: "{spacing.5}"
  context-views:
    backgroundColor: "{colors.surface}"
    textColor: "{colors.ink-secondary}"
    typography: "{typography.label}"
    rounded: "{rounded.sm}"
    padding: "{spacing.2}"
    minHeight: "{spacing.control-min}"
    minWidth: "{spacing.control-min}"
    selectedBackgroundColor: "{colors.surface-raised}"
    selectedTextColor: "{colors.primary}"
  claim-record:
    backgroundColor: "{colors.surface-raised}"
    textColor: "{colors.ink-primary}"
    typography: "{typography.body}"
    rounded: "{rounded.sm}"
    padding: "{spacing.4}"
  relation-list:
    backgroundColor: "{colors.surface}"
    textColor: "{colors.ink-primary}"
    typography: "{typography.body}"
    rounded: "{rounded.sm}"
    padding: "{spacing.3}"
  source-record:
    backgroundColor: "{colors.surface-raised}"
    textColor: "{colors.ink-primary}"
    typography: "{typography.body}"
    rounded: "{rounded.sm}"
    padding: "{spacing.3}"
  private-facilitator:
    backgroundColor: "{colors.surface}"
    textColor: "{colors.ink-primary}"
    typography: "{typography.body}"
    rounded: "{rounded.md}"
    padding: "{spacing.4}"
    width: "{spacing.assistant-width}"
  sharing-preview:
    backgroundColor: "{colors.surface-raised}"
    textColor: "{colors.ink-primary}"
    typography: "{typography.body}"
    rounded: "{rounded.md}"
    padding: "{spacing.5}"
  alignment-record:
    backgroundColor: "{colors.surface-raised}"
    textColor: "{colors.ink-primary}"
    typography: "{typography.body}"
    rounded: "{rounded.sm}"
    padding: "{spacing.3}"
  consensus-panel:
    backgroundColor: "{colors.surface-raised}"
    textColor: "{colors.ink-primary}"
    typography: "{typography.body}"
    rounded: "{rounded.md}"
    padding: "{spacing.5}"
  impact-review:
    backgroundColor: "{colors.surface}"
    textColor: "{colors.ink-primary}"
    typography: "{typography.body}"
    rounded: "{rounded.md}"
    padding: "{spacing.4}"
  artifact-panel:
    backgroundColor: "{colors.surface-raised}"
    textColor: "{colors.ink-primary}"
    typography: "{typography.body}"
    rounded: "{rounded.md}"
    padding: "{spacing.4}"
  permission-panel:
    backgroundColor: "{colors.surface-raised}"
    textColor: "{colors.ink-primary}"
    typography: "{typography.body}"
    rounded: "{rounded.md}"
    padding: "{spacing.5}"
  attention-list:
    backgroundColor: "{colors.surface}"
    textColor: "{colors.ink-primary}"
    typography: "{typography.body}"
    rounded: "{rounded.sm}"
    padding: "{spacing.3}"
  feedback-message:
    backgroundColor: "{colors.surface-raised}"
    textColor: "{colors.ink-primary}"
    typography: "{typography.body}"
    rounded: "{rounded.sm}"
    padding: "{spacing.3}"
    successColor: "{colors.success}"
    errorColor: "{colors.error}"
    warningColor: "{colors.warning}"
  action-control:
    backgroundColor: "{colors.primary}"
    textColor: "{colors.on-primary}"
    typography: "{typography.label}"
    rounded: "{rounded.sm}"
    padding: "{spacing.3}"
    minHeight: "{spacing.control-min}"
    minWidth: "{spacing.control-min}"
    secondaryBackgroundColor: "{colors.surface-raised}"
    secondaryTextColor: "{colors.ink-primary}"
    dangerBackgroundColor: "{colors.surface-raised}"
    dangerTextColor: "{colors.error}"
    blockedBackgroundColor: "{colors.surface}"
    blockedTextColor: "{colors.ink-secondary}"
    focusColor: "{colors.focus-ring}"
    focusWidth: "{spacing.focus-width}"
    focusOffset: "{spacing.1}"
  input-control:
    backgroundColor: "{colors.surface-raised}"
    textColor: "{colors.ink-primary}"
    typography: "{typography.body}"
    rounded: "{rounded.sm}"
    padding: "{spacing.3}"
    minHeight: "{spacing.control-min}"
  detail-disclosure:
    backgroundColor: "{colors.surface}"
    textColor: "{colors.ink-primary}"
    typography: "{typography.body}"
    rounded: "{rounded.sm}"
    padding: "{spacing.3}"
    minHeight: "{spacing.control-min}"
    minWidth: "{spacing.control-min}"
---

## Brand & Style

**확정된 방향:** 혁신적이고 직관적이며 인체공학적이고, 깔끔하며 복잡하지 않은 시각 경험을 지향한다. 혁신은 목표이지 검증된 독창성이나 장식적 복잡성의 허가가 아니다. 사용자에게 선택된 레퍼런스 브랜드나 기존 UI 시스템은 없다. 구현 프레임워크·컴포넌트 라이브러리를 지정하지 않는다.

**A-V1 — Fast-path 시각 제안:** 아래의 밝은 중성 바탕, 차분한 녹색 상호작용색, 시스템 글꼴 크기, 간격·반경·레이아웃 수치는 구체화 가능한 출발점이다. 사용자 선택값이나 사용성 연구로 측정된 편안함이 아니다. 파일럿 UI 동결 전 비차단 시각 검토를 거친다. 이 검토는 epic-experience-conformance 12.1의 수용 조건이다. 12.1의 결과(사용자 결정, 2026-11-12): 값을 그대로 두고, 값이 실제 화면에 적용된 뒤(12.3) 한 번 더 본다. 그때 바꾸는 값은 12.5가 반영한다. 다크 모드를 약속하지 않으며 제품 화면에 다크 모드 전환을 두지 않는다(D68). `style/tailwind.css`는 이 문서의 토큰만 정의한다.

제품의 시각적 중심은 장식보다 관계의 명료함이다. 현재 판단과 출처를 먼저 읽고, 필요한 근거·관계·변경으로 내려간다. 탐색과 공식 내용, 검증 상태, 조건부 가정, if 전제, 불확실성, 입장과 실행 상태는 서로 다른 문구와 형태로 식별한다. 이견은 내용의 속성으로 표현하고 사람의 능력이나 태도를 평가하는 인물 배지·등급·색을 만들지 않는다. 중요한 소수 관점이나 접근 제한을 덜어내어 화면을 짧게 만들지 않는다.

시각 계약은 문서 검토 및 회의 중 노트북 사용을 우선한다. 사용자는 읽기 전용 간단보기와 기기 독립적 전체작업 전환을 확정했다(U35/D29–D30). 두 모드의 배치는 현재 모드와 콘텐츠 뷰를 명확히 구분한다. 창 폭·확대·회전은 배치만 바꾸며 권한이나 모드를 자동 전환하지 않는다. 상태 표시는 공개 권한을 부여하지 않으며 비공개 원문과 파생 내용의 경계를 눈에 보이게 한다.

## Colors

토큰 값은 모두 **A-V1 제안**이다. 본문 텍스트와 의미 있는 시각 경계는 색상만으로 구분하지 않는다. 일반 텍스트의 각 배경 조합은 최소 4.5:1, 큰 텍스트는 해당 WCAG 기준, 컨트롤·포커스 경계는 인접 표면과 최소 3:1을 목표로 한다. 2026-10-12의 불투명 토큰 조합 17개에 대한 WCAG 상대휘도 계산에서는 텍스트 13개 조합의 최솟값이 6.66:1, 컨트롤·포커스 4개 조합의 최솟값이 4.35:1로 목표를 충족했다. 이는 렌더링된 UI, 합성 배경, 접근성 전체 또는 사용성을 검증한 결과가 아니다. 실제 구현 조합은 별도로 검증한다.

불투명 토큰 산술 계산의 대상은 다음과 같다. 텍스트 13개·비텍스트 4개 조합이며, 표의 숫자는 반올림 값이다. 포커스 링은 채움 버튼에 붙이지 않고 인접 표면이 보이는 `{spacing.1}` 간격을 둔다.

| 용도 / 전경 토큰 | `{colors.surface}` | `{colors.surface-raised}` | 기타 배경 / 비율 | 목표 |
|---|---:|---:|---|---:|
| 텍스트 / `{colors.ink-primary}` | 15.16 | 16.17 | — | 4.5 |
| 텍스트 / `{colors.ink-secondary}` | 6.97 | 7.43 | — | 4.5 |
| 텍스트 / `{colors.primary}` | 7.12 | 7.60 | — | 4.5 |
| 상태 문구·기호 / `{colors.warning}` | 6.75 | 7.20 | — | 4.5 |
| 상태 문구·기호 / `{colors.error}` | 6.91 | 7.37 | — | 4.5 |
| 상태 문구·기호 / `{colors.success}` | 6.66 | 7.10 | — | 4.5 |
| 버튼 텍스트 / `{colors.on-primary}` | — | — | `{colors.primary}` / 7.60 | 4.5 |
| 컨트롤 경계 / `{colors.control-border}` | 4.35 | 4.64 | — | 3 |
| 포커스 경계 / `{colors.focus-ring}` | 5.61 | 5.98 | — | 3 |

- `{colors.surface}`는 기본 캔버스, `{colors.surface-raised}`는 표면 위의 읽기·편집 영역이다. 밝기 차이는 절제하고 경계·간격으로 그룹을 보완한다.
- `{colors.ink-primary}`는 주요 텍스트, `{colors.ink-secondary}`는 부차 설명·메타데이터다. 부차 텍스트도 대비 목표를 낮추지 않는다.
- `{colors.primary}`와 `{colors.on-primary}`는 주요 행동 및 선택 위치에만 쓴다. 사실 검증, 합의, 입장 또는 사람의 상태를 뜻하지 않는다.
- `{colors.border}`는 비상호작용 구분선, `{colors.control-border}`는 입력·컨트롤의 가시적 경계다. 장식 구분선을 포커스 표시처럼 사용하지 않는다.
- `{colors.focus-ring}`은 키보드 포커스에만 명확한 외곽선으로 사용한다. 상태 색과 혼동하지 않는다.
- `{colors.warning}`, `{colors.error}`, `{colors.success}`는 상태 문구와 아이콘/기호에 사용하고 본문은 `{colors.ink-primary}`, 배경은 표면 토큰을 유지한다. 상태색 문구는 위의 텍스트 대비 목표를 따른다. 경고·오류·성공은 사실의 진실성이나 합의·사람의 능력을 판정하지 않는다.

## Typography

**A-V1 제안:** heading/body/label/meta 역할의 글꼴은 각각 `{typography.heading.fontFamily}`, `{typography.body.fontFamily}`, `{typography.label.fontFamily}`, `{typography.meta.fontFamily}`로 지정한다. CSS system-ui 계열을 사용하며 한글은 플랫폼의 시스템 한글 글리프를 따른다. 외부 폰트 파일이나 특정 브랜드 서체에 의존하지 않는다. 역할 크기와 행간은 토큰에 명시했다. 제목은 구조를 안내하고, 본문은 근거·조건을 읽을 수 있게 하며, 레이블은 상태·조작 이름을 분명히 하고, 메타는 출처·버전 같은 보조 정보를 표현한다.

모든 본문 및 상태 글은 확대 시 잘리지 않고 줄바꿈된다. 메타 텍스트를 중요한 이견·권한·미해결·버전/최신 여부·오프라인·검증 상태의 유일한 표시로 쓰지 않는다. 대문자 장식, 긴 문장 전체의 굵은 강조, 축소된 고밀도 표기는 피한다.

## Layout & Spacing

간격 단계 `{spacing.1}`–`{spacing.6}`를 사용한다. 작은 값은 인접 레이블·기호, 중간 값은 같은 레코드 내부, 큰 값은 레코드 및 주요 영역 사이에 둔다. 일관된 단일 열 읽기 폭은 `{spacing.reading-max}`를 상한으로 하며, 정보 구조상 필요한 보조 패널만 옆에 둔다.

**A-V1 배치 제안:** 노트북에서는 `{spacing.navigation-width}` 내비게이션과 주 콘텐츠를 제공하고, 보조 대화가 열릴 때만 `{spacing.assistant-width}` 패널을 사용한다. 읽기 폭은 `{spacing.reading-max}` 이하의 가변 폭이다. 공간이 부족하면 먼저 내비게이션을 접고, 그래도 본문과 보조 대화를 읽기 어렵다면 패널의 고정 폭을 풀어 문서 흐름에 쌓는다. `{spacing.breakpoint-compact}` 미만에서는 처음부터 고정 폭을 제거한다. 보조 패널은 본문이나 포커스를 덮지 않으며 재배치해도 노트북의 허용 행동을 없애지 않는다. 표·관계·원본/추출 및 전후 비교는 읽기 순서와 버전·역할 라벨을 보존한다. 적층 비교에서는 원본→추출, 이전→현재의 순서를 명시한다.

**배치 참고(U52/D47, 2026-11-12 갱신):** [S-01 공간 홈](mockups/s01-workspace-home.html), [S-02 사안 개요의 노트북·390px 간단보기](mockups/s02-topic-workbench.html), [S-03 360px 보조 패널](mockups/s03-private-facilitation.html), [S-04 공유 미리보기](mockups/s04-sharing-preview.html), [S-08 합의/공식화](mockups/s08-consensus.html) 시안은 위 A-V1 토큰과 배치를 적용한 예시다. 사안의 영역 목록은 [EXPERIENCE의 사안 안의 탐색 구성](EXPERIENCE.md#사안-안의-탐색-구성)대로 내비게이션 안에 두며 본문 위에 별도의 탭 줄을 만들지 않는다. 인식 상태와 입장·표명은 상태색 없이 텍스트·기호·테두리로, 상태색은 Colors 규칙대로 작업 결과와 주의 상태에만 썼다. 시안의 세부 배치와 기호는 이 계약에 추가된 규칙이 아니다.

확정된 간단보기/전체작업 동작은 [EXPERIENCE 보기 모드 계약](EXPERIENCE.md#보기-모드-계약)을 따른다. 현재 모드와 명시적 전환을 작은 폭에서도 표시하며, 탐색/공식 콘텐츠 뷰와 혼동하지 않는다. 시각 배치나 기기 종류를 조작 권한으로 해석하지 않는다.

독립 컨트롤·내비게이션 항목·상세 열기의 터치/포인터 목표는 가로·세로 모두 `{spacing.control-min}` 이상으로 제안한다. 인접 히트 영역은 겹치지 않고 구분 가능한 간격을 둔다. 본문 내 링크는 문장 흐름을 보존하되 밑줄과 간격으로 구별하며, 밀집된 조작은 같은 행동의 독립 컨트롤로도 접근하게 한다. 페이지·패널은 확대 시 가로 잘림을 요구하지 않으며, 주요 콘텐츠와 키보드 포커스가 고정 내비게이션 뒤에 가려지지 않도록 한다.

## Elevation & Depth

계층은 표면 톤, 테두리, 간격, 제목과 정보 순서로 나타낸다. 그림자는 기본적으로 쓰지 않는다. 떠 있는 레이어는 실제로 배경과 겹칠 때만 절제된 그림자로 경계를 보완하며, 그림자만으로 중요도·선택·공개 범위를 나타내지 않는다. 밝은 표면에 흐린 경계를 중첩해 구분을 잃지 않도록 한다.

## Shapes

**A-V1 제안:** `{rounded.sm}`은 입력·작은 행·액션 컨트롤, `{rounded.md}`는 넓은 정보 패널에 쓴다. 모서리는 구조를 부드럽게 하되 캡슐형 배지와 장식적인 형태를 남용하지 않는다. 버튼/입력은 크기와 경계, 레이블로 조작 가능성을 명확히 한다. 구분선은 `{colors.border}`로 얇고 일관되게, 상호작용 경계는 `{colors.control-border}`로 구별한다.

## Components

아래 표는 공유 컴포넌트 레지스트리의 정확한 19개 이름에 대한 시각 규칙이다. 공통 크기·글꼴·색과 선택/상태 변형은 frontmatter의 동일 키를 따른다. `minHeight`/`minWidth`는 패딩을 포함한 최소 외곽 크기이며 고정 상한이 아니다. 제목·상태·레이블·장문 입력은 내용과 확대에 따라 늘어난다. 상태 표현에서 색은 텍스트 라벨 및 형태와 함께 사용한다.

| 컴포넌트 | 시각 규칙 |
|---|---|
| `workspace-nav` | 작업공간·사안 접근을 간결한 그룹으로 정렬한다. 현재 위치는 selectedBackgroundColor/selectedTextColor와 “현재 위치” 텍스트 표식으로 표시하고, 아이콘/색만으로 표현하지 않는다. |
| `context-header` | 사안 제목과 범위를 최상단에 둔다. 현재 버전·상태는 제목과 경쟁하지 않는 별도 레이블로 표시한다. |
| `context-summary` | 현재 목적, 판단, 다음 행동을 읽기 순서대로 보여 준다. 반론·불확실성·자료 접근 한계를 접힌 상세에만 숨기지 않는다. |
| `context-views` | 탐색 공간과 공식 내용은 텍스트 탭 레이블 및 선택 표시로 구분한다. 선택 상태는 색에만 의존하지 않는다. |
| `claim-record` | 주장과 검증 상태·조건·근거를 분리된 행으로 배치한다. 사실, 조건부 가정, if 전제, 불확실성은 명시적 상태 이름을 유지한다. |
| `relation-list` | 관계를 문장형 라벨과 방향/조건 표시로 표현하고 대상 개념으로 연결한다. 네트워크/색상만으로 관계 의미를 전달하지 않는다. |
| `source-record` | 원본 식별, 기여자/출처, 시점 또는 버전, 접근 가능 여부를 함께 놓는다. 원본과 추출·요약을 시각적으로 구별한다. |
| `private-facilitator` | 비공개 시작 상태를 머리말과 각 입력·메시지 그룹 가까이에 표시해 적층·확대·스크롤에서도 범위를 확인한다. 사적 대화는 공유 맥락과 다른 들여쓰기·배경 그룹으로 분리하며 공유 전환을 시각적으로 명시한다. |
| `sharing-preview` | 공유할 원문·요약·통찰, 수신자, 범위를 구획해 실제 결과를 미리 보여 준다. 비공개 원문/파생 정보가 포함되지 않는지 눈에 띄는 텍스트로 확인한다. |
| `alignment-record` | 사람과 AI의 사안·범위·버전·검토 질문을 함께 표시한다. 이해 정렬을 동의·합의·능력 점수와 혼합하지 않으며 입장은 별도 표식으로 둔다. |
| `consensus-panel` | 결정의 정확한 의미·버전·조건, 관련 참여 범위, 각 표명과 미해결 이견을 나란히 둔다. 침묵이나 단독 결정은 합의 배지로 표현하지 않는다. |
| `impact-review` | 변경된 입력과 영향받은 판단·정렬·산출물 조각을 원인→영향 순으로 나타낸다. 변경 이유와 재검토 범위를 서로 다른 행으로 읽게 한다. |
| `artifact-panel` | 선택한 산출물의 버전·초안/공식 상태와 연결된 맥락을 구분한다. 영향받은 부분과 이전 내용을 인접 비교하되 조건·불확실성을 잘라내지 않는다. |
| `permission-panel` | 현재 실제 적용되는 대상·범위와 기본값/개별 공유 선택을 나누어 표시한다. 권한 거부·접근 제한은 명료한 문구로 설명하고 민감 제목을 노출하지 않는다. |
| `attention-list` | 관련 변경·필요 행동·이유를 항목별로 짧게 묶는다. 긴급도·읽지 않음은 합의 찬반으로 보이는 시각표식을 쓰지 않는다. |
| `feedback-message` | successColor/errorColor/warningColor는 상태 문구·기호에 적용하고 중립 배경과 본문색은 유지한다. 오프라인·최신 아님·미해결도 명시적인 문구·형태로 표시하며 성공으로 보이지 않게 한다. 원인과 필요한 다음 단계를 본문으로 제시한다. |
| `action-control` | 기본 행동은 주요 채움/본문 토큰을 사용한다. 대체·위험·차단 변형은 해당 frontmatter 색과 분명한 행동 라벨을 따른다. 제출 중에는 원래 대비를 유지하면서 “진행 중”을 표시하고, 차단 이유는 접근 가능한 인접 텍스트로 제공한다. 투명도를 낮춰 대비를 잃거나 색만으로 상태를 구분하지 않는다. |
| `input-control` | 입력 경계는 `{colors.control-border}`로 보이고 포커스 때 `{colors.focus-ring}` 외곽선을 추가한다. 장문은 늘어나는 다중 행 입력으로 제공한다. 레이블·공개 범위·힌트·오류를 입력 가까이에 표시하고 자리표시자에만 두지 않는다. |
| `detail-disclosure` | 상세 열기/닫기 텍스트와 방향 기호를 제공한다. 축약된 요약에도 중요한 미해결 상태·이견·접근 한계를 남기며 열림 상태를 명확히 표시한다. |

### 공통 포커스·상태·가독성

키보드 포커스는 `{colors.focus-ring}`의 `{spacing.focus-width}` 외곽선과 `{spacing.1}`의 표면 간격으로 표시한다. 보이는 포커스 대비는 주변 표면과 최소 3:1 목표이며, 포커스만으로 값을 변경하거나 제출하지 않는다. 링크에는 밑줄 또는 분명한 텍스트 스타일을 사용한다. hover에서만 드러나는 동작은 두지 않는다.

이 문서의 색 대비 수치는 목표 기준이다. 본문/상태 조합은 4.5:1, 큰 텍스트는 해당 기준, 컨트롤과 포커스 경계는 주변 표면 대비 3:1 이상을 실제 구현에서 확인한다. 200% 확대와 더 큰 텍스트에서도 읽기 순서, 라벨, 컨트롤 경계가 보존되고 텍스트가 겹치거나 잘리지 않게 한다. 상태는 형태와 명칭을 같이 제공한다.

움직임은 정보 전달에 필수적이지 않게 하고, 장식적 전환·자동 재생·깜박임을 사용하지 않는다. 시스템의 reduced-motion 설정을 존중하고, 움직임을 줄여도 변화·선택·오류 의미를 정지 상태에서 확인할 수 있게 한다.

## Do's and Don'ts

| Do | Don't |
|---|---|
| 중요한 판단과 조건에서 허용된 근거 상세로 시각적 위계를 만든다. | 짧은 요약을 위해 소수 관점, 불확실성, 출처 접근 제한을 숨긴다. |
| 각 상태를 텍스트와 형태로 명시하고 색을 보조로 쓴다. | 색상만으로 진실, 이해, 입장, 합의, 실행, 권한을 표시하거나 사람을 평가한다. |
| 비공개 시작과 실제 공유 대상을 지속적으로 보이게 한다. | 미리보기에서 선택한 공개 결과 또는 현재 권한보다 넓은 공유를 암시한다. |
| 토큰 계산과 실제 UI 검증을 구분하고 확대·키보드 포커스·reduced motion을 지원한다. | 불투명 토큰 계산을 렌더링·접근성 전체 검증으로 확대하거나 hover/모션을 유일한 피드백으로 쓴다. |
| 현재 모드의 허용 흐름과 명시적 전환을 좁은 창·확대에서도 보존한다. | 반응형 폭으로 권한/모드를 바꾸거나 간단보기의 읽기 동작을 정렬·동의·공유로 해석한다. |
| 혁신 목표를 명료한 시각적 관계와 사용 가능한 정보 구조로 표현한다. | 타 브랜드·샘플의 팔레트, 강제 라이브러리, 불필요한 장식으로 독창성을 주장한다. |

## Sources & Open Items

최종 PRD가 제품 동작의 우선 출처이며 브리프는 배경이다. 시각 계약은 기능·권한을 변경하지 않는다. 확인된 목적·범위는 [PRD §1–§4](../prd-ideapot-shared-context/prd-ideapot-shared-context.md), 개인정보·읽기 부담은 [PRD FR-14–FR-19](../prd-ideapot-shared-context/prd-ideapot-shared-context.md#5-기능-요구사항), 공식화·변경 영향은 [PRD FR-20–FR-29](../prd-ideapot-shared-context/prd-ideapot-shared-context.md#5-기능-요구사항) 및 [PRD addendum의 UX 검토점](../prd-ideapot-shared-context/addendum.md#선택적-공유와-낮은-인지-부담의-ux-설계-검토점)에 따른다. 배경은 [제품 브리프](../brief-ideapot-shared-context/brief-ideapot-shared-context.md) 및 [브리프 addendum](../brief-ideapot-shared-context/addendum.md)이며, 최종 PRD와 충돌 시 PRD가 우선한다. 사용자 확정 방향 및 A-V1의 지위는 [workspace memory](.memlog.md) U32 항목(2026-10-12)에 기록되어 있다.

**A-M1 해소:** 사용자 U35/D29–D30이 확정한 [보기 모드 계약](EXPERIENCE.md#보기-모드-계약)을 따른다. 구체적인 A-V1 시각 값의 제안 지위와 미검증 사용성은 이 결정으로 달라지지 않는다.
