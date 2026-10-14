# Spine Pair Review — IdeaPot / accessibility-astra

- **Actual provider/model:** `openai-codex/gpt-6-astra`
- **Response ID:** `resp_0b4e64b1d71c1335016acce783330881918e178a4f27ac955d`
- **Input snapshot SHA-256:** `649613cafb77a898316f5c4f8f9eb45bc10c869d74eded73f3539025d1c67653`
- **Run:** 2026-10-12T13:58:25.888725+00:00 → 2026-10-12T14:01:07.147356+00:00
- **Scope:** document-contract review, not rendered product UI or observed usability

## Overall verdict — adequate

현재 계약은 확대·좁은 노트북에서 전체 허용 행동을 유지하고, 색상 외 상태 표식과 오류·오프라인·오래된 버전의 안전 경계를 명시한다(EXPERIENCE.md 149–152, 169, 179행). 다만 오버레이의 포커스 복원, 확대 시 고정 높이 처리, 터치 목표의 가로 범위, 보조기술 알림의 전달 방식은 하위 설계자가 추가로 결정해야 하며, 대비 계산의 완료 여부도 두 문서에서 다르게 서술된다. A-M1은 사용자 결정 전 단계 차단 항목으로 적절히 보존되어 있으므로 모바일 읽기 전용을 승인하거나 그 미결 상태 자체를 결함으로 계산하지 않았다.

## 1. Keyboard & focus — thin

_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md 148, 158–159, 166–167행의 읽기 순서, 키보드 조작, 상세 닫기와 접힌 탐색을 검토했다. “Tab/Shift+Tab은 읽기 순서”와 “Escape는 비파괴적 표면/상세 닫기에만 사용한다”는 규칙은 있지만, 오버레이 진입·종료·무효화에 따른 포커스 목적지는 정해져 있지 않다.

### Findings

- **[medium] F1 — 오버레이와 상세를 닫거나 무효화한 뒤의 포커스 복원 규칙이 없다** (`_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md:148-148`; `_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md:158-159`; `_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md:219-219`)
  - Evidence: 읽기 순서, 첫 포커스 전달, Escape 닫기와 포커스 갇힘 방지는 명시되어 있다. 그러나 미리보기·상세·접힌 탐색을 여는 경우의 진입 위치, 모달과 비모달의 배경 탐색 차이, 닫기·취소·권한 상실·버전 변경으로 표면이 사라질 때의 복귀 위치는 정의되지 않았다. 이는 구현에서 포커스 손실을 관찰한 결과가 아니라 상호작용 계약의 누락이다.
  - Risk: 키보드·스크린리더 사용자가 공유 미리보기나 근거 상세에서 돌아온 뒤 현재 검토 위치를 잃거나, 무효화된 표면의 숨은 요소에 포커스가 남는 설계가 만들어질 수 있다.
  - Fix: 기존 표면을 오버레이로 표현하는 경우에 한해 진입 포커스, 모달의 배경 비활성화와 비모달의 이동 방식, 닫기 시 호출 요소 복귀를 명시한다. 호출 요소가 제거되거나 권한을 잃었으면 현재 허용된 논리적 다음 위치로 이동하도록 대체 규칙을 추가한다. 새로운 모달 사용을 의무화할 필요는 없다.
  - User decision: False; known open item: False; inference: False

## 2. Reading & zoom — adequate

_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/DESIGN.md 14–47, 72–91, 165–178, 199–212, 242–244, 260–262행을 검토했다. 본문·메타 역할, “부차 텍스트도 대비 목표를 낮추지 않는다”, “상태는 형태와 명칭을 같이 제공한다”는 규칙을 확인했다. ink-primary/ink-secondary와 두 표면, on-primary와 primary, 상태색과 표면, control-border/focus-ring과 인접 표면의 지정 조합 및 문서에 기록된 불투명 토큰 계산 결과를 검토했으며 렌더링 대비를 측정하지 않았다. 고정 height 토큰과 확대·줄바꿈 규칙 사이에는 해석 충돌이 남는다.

### Findings

- **[medium] F2 — 고정 height 토큰이 확대·여러 줄 제목과 레이블의 콘텐츠 증가를 수용하지 않는다** (`_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/DESIGN.md:77-78`; `_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/DESIGN.md:170-171`; `_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/DESIGN.md:262-262`)
  - Evidence: context-header는 height를 spacing.6에, context-views와 action-control·input-control은 height를 control-min에 연결한다. 반면 본문 계약은 확대 시 겹침·잘림을 금지한다. height를 고정값으로 소비하면 여러 줄 사안 제목, 별도 버전 레이블 또는 확대된 컨트롤 레이블이 증가할 때 어느 규칙을 우선할지 불명확하다. 실제 잘림을 확인한 것은 아니며 토큰을 문자 그대로 적용할 경우의 위험이다.
  - Risk: 저시력 사용자가 확대했을 때 사안명·버전·행동 레이블이 겹치거나, 하위 구현자가 고정 높이를 지키기 위해 정보를 잘라내는 결과로 이어질 수 있다.
  - Fix: 해당 height가 고정 상한이 아닌 최소 크기임을 토큰이나 공통 소비 규칙에 명시하고, 제목·상태·컨트롤 레이블의 줄바꿈에 따라 높이가 증가하도록 한다. 기존 A-V1 수치를 새 수치로 대체할 필요는 없다.
  - User decision: False; known open item: False; inference: True
  - Quote:     padding: "{spacing.4}"
    height: "{spacing.6}"
  - Quote:     padding: "{spacing.3}"
    height: "{spacing.control-min}"
  - Quote: 200% 확대와 더 큰 텍스트에서도 읽기 순서, 라벨, 컨트롤 경계가 보존되고 텍스트가 겹치거나 잘리지 않게 한다.

- **[low] F5 — 불투명 토큰 대비 계산의 완료 여부가 두 스파인에서 충돌한다** (`_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/DESIGN.md:199-199`; `_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md:138-138`; `_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md:170-170`)
  - Evidence: DESIGN은 불투명 토큰 17개 조합의 상대휘도 계산 결과를 기록하지만 EXPERIENCE는 실제 비율이 미측정이며 실제 측정이 아직 이뤄지지 않았다고 서술한다. 토큰 계산과 렌더링 검증을 구분하면 양립할 수 있으나, 현재 EXPERIENCE 문구에는 그 구별이 없다. 이는 대비 실패 판정이 아니라 검증 상태 기록의 불일치다.
  - Risk: 후속 검토자가 토큰 계산도 수행되지 않았다고 이해하거나, 반대로 문서의 계산 결과를 실제 UI 대비 검증 완료로 확대 해석할 수 있다.
  - Fix: EXPERIENCE의 두 문장을 DESIGN의 기록과 맞춰 불투명 토큰 계산은 기록되어 있고 렌더링·합성 배경·실제 상태 조합 검증은 미완료라고 구분한다. 기존 계산 결과를 실제 제품 접근성 승인으로 표현하지 않는다.
  - User decision: False; known open item: False; inference: False
  - Quote: 2026-10-12의 불투명 토큰 조합 17개에 대한 WCAG 상대휘도 계산에서는 텍스트 13개 조합의 최솟값이 6.66:1, 컨트롤·포커스 4개 조합의 최솟값이 4.35:1로 목표를 충족했다.
  - Quote: 실제 비율은 미측정이며 디자인 통합 단계에서 검증한다.
  - Quote: 실제 측정은 아직 이뤄지지 않았다.

## 3. Responsive & mobile boundary — strong

_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md 48–49, 174–180, 270행과 DESIGN.md 218–222, 281행을 검토했다. “화면 폭은 인증/인가가 아니다”와 “사용자 확인 전 정책 확정/구현 금지”가 명시되어 있다. 좁은 노트북·확대 시 전체 허용 행동을 유지하는 계약과 A-M1의 안전한 보류를 평가한 것이며, 실제 모바일 행동 범위나 읽기 전용 정책을 승인한 판정은 아니다.

### Findings

- No material finding reported for this category.

## 4. Touch targets & motion — adequate

_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/DESIGN.md 58, 222, 260, 264행과 EXPERIENCE.md 168행을 검토했다. 터치/포인터 목표의 최소 높이와 hover 전용 행동 금지, “장식적 전환·자동 재생·깜박임을 사용하지 않는다”, “시스템의 reduced-motion 설정을 존중”한다는 규칙이 있다. 목표 영역의 가로 크기와 인접 목표 간 구분 규칙은 구체화되지 않았다.

### Findings

- **[medium] F3 — 터치 목표 계약이 최소 높이만 정하고 가로 영역과 인접 목표 구분을 빠뜨린다** (`_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/DESIGN.md:222-222`; `_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md:168-168`)
  - Evidence: DESIGN은 터치/포인터 목표의 최소 높이를 지정하고 EXPERIENCE는 충분히 구별되어야 한다고 요구한다. 그러나 독립 컨트롤의 최소 가로 히트 영역과 인접한 상세·관계·근거 링크의 목표 영역을 어떻게 구분할지는 없다. 좁은 목표가 실제로 구현되었다는 의미는 아니다.
  - Risk: 높이는 충분하지만 폭이 좁거나 서로 밀접한 컨트롤이 계약을 충족한 것으로 해석되어, 터치와 정밀 포인팅이 어려운 사용자의 오작동을 유발할 수 있다. 이는 터치 가능한 노트북에도 적용되므로 A-M1 결정만으로 해결되지 않는다.
  - Fix: 독립 컨트롤의 가로 히트 영역에도 기존 control-min 제안을 적용할지 명시하고, 인접 목표의 겹침 방지와 구분 가능한 간격 규칙을 추가한다. 본문 내 링크는 독립 컨트롤과 구별해 처리 규칙을 적되 새로운 수치 기준을 임의로 확정하지 않는다.
  - User decision: False; known open item: False; inference: False

## 5. Assistive semantics & announcements — adequate

_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md 93–111, 148, 164–170행을 검토했다. “의미 있는 제목·랜드마크·입력 라벨”과 “상태 변경의 보조기술 전달”, 상태·결정 버전 제공은 명시되어 있다. 그러나 비동기 결과·차단 오류·관련 변경을 언제 어떤 우선순위로 알리고 읽기 중단을 어떻게 방지할지는 정해져 있지 않다.

### Findings

- **[medium] F4 — 상태 변경의 보조기술 전달 약속에 알림 우선순위와 읽기 중단 방지 규칙이 없다** (`_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md:107-108`; `_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md:146-152`; `_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md:166-169`)
  - Evidence: 상태 변경 전달과 성공·실패·부분완료의 정확한 표현은 요구하지만, 저장·생성 결과, 오프라인 전환, 미리보기 무효화 및 관련 변경을 보조기술에 언제 알릴지 정하지 않았다. 일반 알림의 관련성·묶음 규칙도 보조기술의 자동 읽기와 포커스 이동에 어떻게 적용되는지는 명시하지 않는다.
  - Risk: 하위 설계에 따라 중요한 차단 상태가 뒤늦게 전달되거나, 반대로 반복되는 상태·생성 업데이트가 근거와 결정 문구를 읽는 사용자를 지속적으로 방해할 수 있다.
  - Fix: 일반 진행·완료와 즉시 대응이 필요한 차단 상태를 구분해 보조기술 전달 우선순위를 정한다. 비동기 업데이트는 원칙적으로 현재 포커스를 빼앗지 않고, 관련 변경을 의미 있는 단위로 묶어 알리며, 모든 알림의 이름·설명·내용에 기존 현재 권한 경계를 적용하도록 명시한다.
  - User decision: False; known open item: False; inference: False

## 6. Error, offline & stale states — strong

_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md 108–110, 142–154, 219–220, 235행을 검토했다. “실패한 서버 작업을 저장/공식화/공유 완료로 표시하지 않는다”, “마지막 성공 동기화 버전과 시점”, “오래된 상태에서 공식화/게시/전달은 중단”이라는 계약이 있다. 입력 보존 여부, 재연결 시 차이 검토, 접근 거부와 빈 상태의 구별도 문서 수준에서 확인했다.

### Findings

- No material finding reported for this category.

## 7. Permissions & assistive privacy — strong

_bmad-output/initiative-ideapot-shared-context/prd-ideapot-shared-context/prd-ideapot-shared-context.md 143–154, 219행과 _bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md 100–111, 142, 151, 169행을 대조했다. “무권한 상세는 이름·제목 없이 차단한다”와 “보조기술에는 상태와 결정 버전을 분명히 제공하고 비공개 콘텐츠는 숨긴다”가 명시되어 있다. 현재 권한, 파생 정보, 접근 불가 안내 및 보조기술 노출 경계가 문서상 연결되어 있으며 실제 접근성 트리나 알림 채널의 비노출을 검증한 것은 아니다.

### Findings

- No material finding reported for this category.

## Limits

- No rendered product UI, observed usability, or implementation verification
- 동결 스냅샷의 현재 계약만 검토했으며 파일을 수정하거나 구현 테스트를 수행하지 않았다.
- 대비 비율은 문서에 기록된 계산 결과를 검토한 것으로, 이번 검토에서 독립 재계산하거나 렌더링된 UI를 측정하지 않았다.
- Fast path에서 시각 목업을 생략한 사실, 예시 인물의 비연구 지위, A-V1의 제안 지위를 결함으로 계산하지 않았다.
- A-M1의 정확한 모바일 행동 범위는 여전히 사용자 결정이 필요하다. 문서의 단계 차단을 유지하며 읽기 전용 승인을 추정하지 않았다.
- 다른 모델이나 다른 렌즈의 검토 결과를 참조하거나 종합하지 않았다.
