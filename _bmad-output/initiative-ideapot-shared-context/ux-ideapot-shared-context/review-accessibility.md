# Spine Pair Review — IdeaPot / accessibility-opus55

- **Actual provider/model:** `anthropic/claude-opus-5-5`
- **Response ID:** `msg_011CfxTjRyhbkAnwiJNbhPnW`
- **Input snapshot SHA-256:** `649613cafb77a898316f5c4f8f9eb45bc10c869d74eded73f3539025d1c67653`
- **Run:** 2026-10-12T13:58:38.089063+00:00 → 2026-10-12T14:03:22.630965+00:00
- **Scope:** document-contract review, not rendered product UI or observed usability

## Overall verdict — adequate

두 spine은 키보드 완전 조작, 가시 포커스, 200% 확대, 색 비의존 상태 표시, reduced-motion, 접근 불가 시 비누설, 오프라인·stale 표시를 노트북 우선 맥락의 하한으로 명시합니다. 다만 오버레이와 패널의 포커스 이동·복귀, 보조기술 안내 목록과 내용 범위, 중간 노트북 폭의 레이아웃 양보 규칙, 모바일 판별 기준과 A-M1 결정 전 임시 동작에는 설계 규칙이 비어 있습니다. 또한 고정 height 토큰이 줄바꿈 규칙과 충돌합니다. A-M1 읽기 전용 경계는 여전히 사용자 결정 대기 상태이며, 이 검토는 이를 승인하지 않습니다.

## 1. Keyboard & focus — thin

다음 항목을 확인했습니다: EXPERIENCE Focus 상태(L148), Interaction Primitives의 Tab/Enter/Space/Escape 규칙(L158), workspace-nav 키보드·라벨 규칙(L93), Accessibility Floor(L166–167), DESIGN 포커스 링·고정 내비 가림 금지·hover 금지(L222, L260), 보조 패널 규칙(L218), 미리보기 무효화 실패 경로(L219). 기본 하한은 명시되어 있으나 오버레이·패널 포커스 관리 규칙이 없습니다.

### Findings

- **[high] F1 — 패널·오버레이·무효화 시 포커스 진입, 유지, 복귀 규칙 부재** (`_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md:148-148`; `_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md:158-158`; `_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/DESIGN.md:218-218`; `_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md:219-219`)
  - Evidence: 계약은 포커스가 모달에 '갇히지 않는다'와 Escape로 비파괴적 표면을 닫는다는 점만 정합니다. 다음은 정의되어 있지 않습니다: 보조 대화 패널, sharing-preview, 공식화 미리보기, 접힌 내비가 열릴 때의 초기 포커스, 모달 여부와 열린 동안의 포커스 범위, 닫을 때 호출 컨트롤로의 복귀, 미리보기 무효화나 상세 권한 재확인 실패로 포커스된 내용이 사라질 때의 이동 대상. 편집 중인 sharing-preview에서 Escape가 선택을 보존하는지도 불명확합니다.
  - Risk: 키보드·스크린리더 사용자는 공유·공식화 미리보기에서 위치를 잃을 수 있습니다. 미리보기가 무효화된 사실을 놓치고 문서 처음으로 튕겨 회의 중 흐름이 끊길 수 있습니다. 구현마다 서로 다른 포커스 처리를 임의로 선택하게 됩니다.
  - Fix: Interaction Primitives에 다음 규칙을 추가합니다: 각 패널·미리보기·접힌 내비의 모달/비모달 구분, 열 때 제목 또는 첫 의미 요소로의 초기 포커스, 모달인 동안 포커스 범위 유지와 Escape 탈출, 닫을 때 호출 컨트롤로의 복귀, 대상이 사라지면 해당 상태를 설명하는 feedback-message로의 이동. sharing-preview의 Escape는 편집 내용을 버리지 않는 취소로 정의합니다.
  - User decision: False; known open item: False; inference: False
  - Quote: 포커스가 모달·숨은 상세에 갇히거나 호버에만 동작하지 않는다.
  - Quote: Escape는 비파괴적 표면/상세 닫기에만 사용한다.
  - Quote: 맥락을 읽는 중 보조 대화가 열릴 때에만 `{spacing.assistant-width}` 패널을 더해 핵심 콘텐츠를 밀어내거나 가리지 않는다.
  - Quote: 공식화 중 관련 맥락이 바뀌면 S-08 미리보기를 무효화하고

## 2. Reading & zoom — adequate

DESIGN의 타이포 토큰(L27–47), 줄바꿈·메타 규칙(L210–212), 200% 확대·대비 목표(L199, L262), 컴포넌트 frontmatter height 값(L72–78, L172–178), 인접 비교 규칙(L250)을 확인했습니다. EXPERIENCE의 대비 대상 쌍(L138), 미측정 문구(L170), 표·관계 대체 흐름(L167), 원본/추출 나란히 보기(L121)도 대조했습니다. 토큰 산술 외에 렌더링 대비를 측정하지는 않았습니다.

### Findings

- **[medium] F4 — 고정 height 토큰이 줄바꿈·확대 비잘림 규칙과 충돌** (`_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/DESIGN.md:72-78`; `_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/DESIGN.md:28-32`; `_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/DESIGN.md:172-178`; `_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/DESIGN.md:212-212`; `_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/DESIGN.md:254-254`; `_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md:110-110`)
  - Evidence: context-header는 height `{spacing.6}`(32px)에 padding `{spacing.4}`(16px)를 둡니다. heading은 24px·행간 1.3이라 한 줄 박스만으로 이미 높이를 채웁니다. 이 헤더는 제목·범위·버전/최신 여부를 함께 담아야 합니다. input-control도 height 44px 고정인데, 질문·근거·결정 문구 같은 장문 입력에 쓰입니다. prose는 action-control에 '최소 높이'를 쓰지만 frontmatter 키는 height입니다.
  - Risk: 토큰을 그대로 미러링하는 구현은 확대·긴 한국어 제목에서 헤더의 버전·최신 여부 레이블을 잘라낼 수 있습니다. stale 판단 근거가 보이지 않게 되고 긴 결정 문구 입력이 한 줄에 갇힐 수 있습니다.
  - Fix: frontmatter height 값을 최소 높이로 해석한다고 Components 절에 명시하거나, context-header의 고정 height를 제거합니다. 장문 input-control은 내용에 따라 늘어나는 다중 행 입력임을 규정합니다.
  - User decision: False; known open item: False; inference: False
  - Quote: height: "{spacing.6}"
  - Quote: lineHeight: 1.3
  - Quote: height: "{spacing.control-min}"
  - Quote: 모든 본문 및 상태 글은 확대 시 잘리지 않고 줄바꿈된다.
  - Quote: 최소 높이 `{spacing.control-min}`을 사용한다
  - Quote: 질문·답변·근거·이의·결정 문구 입력

- **[medium] F5 — 인접 비교(전후·원본/추출·버전 차이)의 좁은 폭·확대 대체 흐름 규칙 부재** (`_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/DESIGN.md:250-250`; `_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md:121-121`; `_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md:152-152`; `_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/DESIGN.md:218-218`)
  - Evidence: 재배치 규칙은 '표나 관계 정보'만 대상으로 합니다. 반면 artifact-panel 전후 인접 비교, S-05 원본/추출 나란히 확인, stale 버전 비교는 좌우 배치를 전제합니다. 이들이 적층될 때 각 블록의 이전/현재·버전 라벨 유지와 보조기술 읽기 순서가 정의되어 있지 않습니다.
  - Risk: 확대·좁은 창 사용자가 적층된 비교에서 어느 쪽이 이전/현재 버전인지 혼동할 수 있습니다. 그 결과 잘못된 버전을 기준으로 산출물 갱신이나 재합의를 검토할 수 있습니다.
  - Fix: L218과 Accessibility Floor의 재배치 대상에 '비교 보기'를 추가합니다. 적층 시 각 블록에 이전/현재·버전 텍스트 라벨을 붙이고, 읽기 순서를 원인→영향 순으로 유지하도록 명시합니다.
  - User decision: False; known open item: False; inference: False
  - Quote: 영향받은 부분과 이전 내용을 인접 비교하되 조건·불확실성을 잘라내지 않는다.
  - Quote: 원본과 추출 내용을 나란히 확인
  - Quote: 최신 버전과 현재 표시 버전을 비교하고
  - Quote: 표나 관계 정보는 폭이 좁아질 때 읽기 순서와 라벨을 보존해 재배치한다.

- **[medium] F6 — 대비 검증 조합 목록 미공개, 상태색·선택 배경·주요 버튼 인접 포커스 조합 누락, 문서 간 측정 서술 불일치** (`_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/DESIGN.md:199-199`; `_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md:138-138`; `_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/DESIGN.md:238-238`; `_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/DESIGN.md:260-260`)
  - Evidence: DESIGN은 17개 조합을 계산했다고 하지만 어떤 조합인지 나열하지 않습니다. EXPERIENCE가 지정한 load-bearing 쌍에는 warning/error/success가 없습니다. 상태색이 텍스트·아이콘·경계 중 무엇으로 쓰이는지 정해지지 않아 4.5:1과 3:1 중 어느 목표가 적용되는지 알 수 없습니다. workspace-nav의 '선명한 선택 배경'은 토큰이 없습니다. primary 채움 버튼 옆의 포커스 링 간격은 '충분한 간격'으로만 기술됩니다. EXPERIENCE는 '실제 비율은 미측정'이라 하고, DESIGN은 토큰 계산 결과를 제시합니다. 본 검토는 렌더링 대비를 측정하지 않았습니다.
  - Risk: 구현자가 검증된 조합 밖에서 상태색을 텍스트로 쓰거나 임의의 선택 배경을 만들어도 계약으로는 잡히지 않습니다. 두 spine의 서술 차이로 '이미 검증됨'과 '미측정'이 혼동됩니다.
  - Fix: 계산한 17개 조합을 DESIGN Colors 절에 나열합니다. 상태색의 사용 역할(텍스트/비텍스트)과 적용 목표, 선택 배경 토큰, 포커스 링 간격 토큰을 A-V1 제안으로 추가합니다. EXPERIENCE L138·L170은 '토큰 산술 계산만 수행, 렌더링 대비는 미검증'으로 정렬합니다.
  - User decision: False; known open item: False; inference: False
  - Quote: 텍스트 13개 조합의 최솟값이 6.66:1, 컨트롤·포커스 4개 조합의 최솟값이 4.35:1로 목표를 충족했다
  - Quote: 실제 비율은 미측정이며 디자인 통합 단계에서 검증한다.
  - Quote: 현재 위치는 굵기와 선명한 선택 배경으로 표시하고
  - Quote: 외곽선과 충분한 간격으로 표시한다

- **[low] F7 — 메타 텍스트 단독 표시 금지 대상에 버전·최신 여부·검증 상태가 빠짐** (`_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/DESIGN.md:210-210`; `_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/DESIGN.md:212-212`; `_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md:94-94`)
  - Evidence: 메타는 '출처·버전'을 표현하고, 메타 단독 표시 금지 대상은 이견·권한·미해결뿐입니다. 그러나 버전/최신 여부는 stale·정렬·합의 판단의 핵심 상태로 context-header에 요구됩니다.
  - Risk: '최신 아님'·'오프라인' 같은 판단 영향 상태가 가장 작은 13px 보조 텍스트로만 표시될 수 있습니다.
  - Fix: L212의 대상 목록에 버전·최신 여부·오프라인·검증 상태를 추가합니다.
  - User decision: False; known open item: False; inference: False
  - Quote: 메타는 출처·버전 같은 보조 정보를 표현한다.
  - Quote: 메타 텍스트를 중요한 이견·권한·미해결 상태의 유일한 표시로 쓰지 않는다.
  - Quote: 사안명, 목적, 버전/최신 여부, 뷰(탐색/공식), 관련성 범위를 표시한다.

## 3. Responsive & mobile boundary — thin

EXPERIENCE 고정 경계(L48–49), Responsive & Platform 표(L174–180), Open Decisions A-M1(L270)을 확인했습니다. DESIGN의 노트북 레이아웃·breakpoint·모바일 제안(L195, L216–220, L274, L281)과 spacing 토큰(L59–62)도 확인했습니다. 화면 폭이 권한이 아니라는 원칙은 일관됩니다. 그러나 모바일 판별 근거와 결정 전 임시 동작, 중간 폭 양보 순서가 없습니다.

### Findings

- **[high] F2 — '모바일' 판별 근거와 A-M1 결정 전 임시 동작이 정의되지 않음** (`_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md:49-49`; `_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md:180-180`; `_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/DESIGN.md:220-220`; `_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md:270-270`)
  - Evidence: 폭과 확대율은 권한이 아니며 좁은 폭에도 전체 허용 행동을 유지한다고 합니다. 동시에 DESIGN은 모바일에 게시·공식화 등을 부여하지 않는다고 하고, EXPERIENCE는 사용자 확인 전 모바일 정책 구현을 금지합니다. 그러나 폭이 아니라면 무엇으로 '모바일'을 구분하는지가 없습니다. A-M1 결정 전 휴대폰 브라우저로 웹 공간에 접근할 때 전체 워크플로를 받는지, 쓰기가 막히는지도 정해져 있지 않습니다. A-M1 자체는 알려진 미결이지만, 판별 근거와 임시 경계는 A-M1 질문(L270)에 포함되어 있지 않습니다.
  - Risk: 구현자가 폭 기반 감지로 모바일 제한을 적용하면 확대한 노트북 사용자의 공식화·공유 행동이 사라집니다(L49 위반). 반대로 판별이 없으면 결정 전 휴대폰에서 쓰기가 가능해집니다. 어느 쪽이든 미승인 정책이 사실상 확정됩니다.
  - Fix: A-M1 결정 항목에 '모바일 판별 근거'와 '결정 전 휴대폰 접근 시 임시 동작'을 함께 묻는 하위 항목을 추가합니다. 결정 전까지 폭 기반 판별을 금지한다는 기존 원칙을 재확인합니다. 읽기 전용을 승인된 것으로 서술하지 않습니다.
  - User decision: True; known open item: True; inference: False
  - Quote: 화면 폭이나 확대율은 권한이 아니며 노트북의 전체 워크플로를 숨기지 않는다.
  - Quote: 사용자 확인 전 정책 확정/구현 금지.
  - Quote: 이 문서는 게시·공식화·대량 편집·가져오기·생성·자동 정렬 권한을 모바일에 부여하지 않는다.
  - Quote: 모바일 읽기 전용 범위 사용자 확인; 구현 범위 확정 전

- **[medium] F3 — breakpoint 이상 중간 노트북 폭에서 내비·보조 패널·읽기 열의 양보 순서 부재** (`_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/DESIGN.md:59-61`; `_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/DESIGN.md:218-218`; `_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md:178-178`)
  - Evidence: 토큰 합(내비 240 + 보조 패널 360 + 읽기 상한 960)은 1560px입니다. 그런데 규칙은 720px 미만 적층만 정의합니다. 그 이상 폭에서 보조 대화를 열 때 핵심 콘텐츠를 '밀어내거나 가리지 않는다'를 어떻게 만족할지(읽기 열 축소, 내비 접힘, 패널 겹침 등)가 없습니다. EXPERIENCE도 물리적 열 배치를 지정하지 않습니다. 일반 노트북 CSS 폭과 회의 중 창 분할이 이 구간에 속한다는 점은 추론입니다.
  - Risk: 회의 중 보조 대화를 열면 근거·이견 본문이 가려지거나 과도하게 좁아질 수 있습니다. 구현별로 패널 오버레이를 채택하면 F1의 포커스 문제가 커집니다.
  - Fix: A-V1 제안으로 '공간이 부족할 때 양보 순서'(예: 내비 접힘 → 읽기 열 축소 → 패널 적층)를 새 수치 없이 문장으로 명시합니다. 보조 패널은 오버레이로 본문을 덮지 않는다는 규칙을 둡니다.
  - User decision: False; known open item: False; inference: True
  - Quote: assistant-width: 360px
  - Quote: 창 폭이 `{spacing.breakpoint-compact}` 미만이면 고정 폭을 제거하고 패널을 문서 흐름에 쌓는다.
  - Quote: 이는 구체적인 물리적 열 배치를 지정하지 않는다.

## 4. Touch targets & motion — adequate

DESIGN control-min 토큰(L58)과 최소 높이 규칙(L222), action/input/context-views/detail-disclosure frontmatter(L85–91, L165–184), 모션 규칙(L264)을 확인했습니다. EXPERIENCE의 터치·모션 하한(L168)도 확인했습니다. 모션은 비필수·reduced-motion 존중이 명시되어 있습니다. 목표 크기는 높이만 규정되어 있습니다.

### Findings

- **[low] F13 — 터치 목표는 높이만 규정, 폭·간격과 비-action 컨트롤 적용 불명확** (`_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/DESIGN.md:222-222`; `_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md:168-168`)
  - Evidence: 최소 높이만 정의되어 있습니다. detail-disclosure와 workspace-nav 항목에는 frontmatter 높이가 없습니다. 상세 열기는 A-M1 제안 모바일 보기의 주된 조작입니다. 모션은 비필수·reduced-motion 존중이 명시되어 결함이 없습니다.
  - Risk: 좁은 상세 토글이나 인접 내비 항목이 터치·포인터에서 오조작될 수 있습니다.
  - Fix: control-min을 폭에도 적용하거나 인접 목표 간 간격 규칙을 둡니다. detail-disclosure·workspace-nav 항목에도 같은 최소 목표를 명시합니다. 새 수치는 만들지 않고 기존 토큰을 재사용합니다.
  - User decision: False; known open item: False; inference: False
  - Quote: 컨트롤의 터치/포인터 목표 최소 높이는 `{spacing.control-min}`이다.
  - Quote: 터치/포인터 컨트롤은 충분히 구별되고 포커스/활성 상태가 분명해야 한다.

## 5. Assistive semantics & announcements — thin

EXPERIENCE의 보조기술 전달 조항(L148, L166, L169), feedback-message·action-control 규칙(L108–109), Empty·Error·Stale 상태(L147–152), 차단 실패 경로(L201)를 확인했습니다. DESIGN 상태 표식 규칙(L206, L253, L262)도 확인했습니다. 원칙은 있으나 무엇을 어떤 긴급도와 어떤 내용 범위로 안내하는지의 규칙이 없습니다.

### Findings

- **[medium] F8 — 보조기술 안내 대상, 긴급도, 내용 범위 목록 부재** (`_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md:166-166`; `_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md:169-169`; `_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md:108-108`; `_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md:39-39`)
  - Evidence: 계약은 '상태 변경의 보조기술 전달을 보장'한다고만 합니다. 다음이 정해져 있지 않습니다: stale/변경 도착, 오프라인 전환, 미리보기 무효화, 예산 소진, S-03 AI 답변 도착, attention-list 갱신 중 무엇을 자동 안내할지; 즉시 중단 안내와 비중단 안내의 구분; 안내가 상태만 말하는지 내용을 읽는지. 회의 중 노트북 사용 맥락에서 음성 안내가 주변에 들릴 수 있다는 위험은 추론입니다.
  - Risk: 스크린리더 사용자는 stale 전환이나 공식화 차단을 놓칠 수 있습니다. 반대로 AI 응답·알림 과다 안내로 인지 부담이 커질 수 있고(NFR-3), 비공개 세션 내용이 소리로 노출될 수 있습니다.
  - Fix: State Patterns에 상태별 안내 여부와 긴급도(중단/비중단) 열을 추가합니다. 자동 안내는 상태·원인·다음 행동만 전달하고 본문은 사용자가 포커스할 때 읽게 한다는 내용 최소화 규칙을 둡니다. 입력 오류 문구의 프로그램적 연결도 명시합니다.
  - User decision: False; known open item: False; inference: True
  - Quote: 상태 변경의 보조기술 전달을 보장한다.
  - Quote: 보조기술에는 상태와 결정 버전을 분명히 제공하고 비공개 콘텐츠는 숨긴다.
  - Quote: 성공·실패·미해결·부분완료를 정확히 말하고 원인/다음 가능한 행동을 제공한다.
  - Quote: 노트북에서 문서 검토와 회의 중 참여가 우선 용도다(U32)

- **[low] F9 — 차단·진행 중 행동의 비활성 표시와 이유 전달 규칙 부재** (`_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md:201-201`; `_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md:109-109`)
  - Evidence: 동의 부재 시 공식화를 '막고', 제출 중 중복 실행을 '막는다'고 합니다. 그러나 해당 컨트롤이 숨겨지는지, 비활성화되는지, 활성 상태로 이유를 안내하는지가 없습니다. 비활성 컨트롤이 키보드로 도달되지 않을 때 이유를 어디서 읽는지도 정해져 있지 않습니다.
  - Risk: 키보드·스크린리더 사용자는 공식화가 왜 불가능한지 알 수 없습니다. 비활성 표시만으로는 차단 사유인 미해결 이견·동의 부재를 전달하지 못합니다.
  - Fix: action-control에 규칙을 추가합니다: 차단된 행동은 포커스 가능한 인접 텍스트로 차단 이유와 필요한 다음 단계를 제공하고, 비활성 스타일만으로 상태를 전달하지 않습니다.
  - User decision: False; known open item: False; inference: False
  - Quote: 관련 구성원이 동의하지 않으면 S-08 공식화를 막고
  - Quote: 제출 중 중복 실행을 막고 취소 가능성과 커밋 완료를 구분한다.

## 6. Error, offline & stale states — adequate

EXPERIENCE State Patterns(L142–154), feedback-message·input-control 입력 보존(L108, L110), detail-disclosure 권한 재확인(L111), KF 실패 경로(L201, L219, L235)를 확인했습니다. PRD FR-16(L154)·NFR-1(L219)과도 대조했습니다. 오류·오프라인·stale의 비완료 표시는 강합니다. 오프라인 캐시의 권한 최신성 규칙은 비어 있습니다.

### Findings

- **[medium] F10 — 오프라인 캐시 검토 시 권한 최신성 표시와 상세 열기 규칙 부재** (`_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md:150-150`; `_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md:111-111`; `_bmad-output/initiative-ideapot-shared-context/prd-ideapot-shared-context/prd-ideapot-shared-context.md:154-154`)
  - Evidence: 오프라인에서는 마지막 동기화 버전을 '최신 아님'으로 표시하고 검토를 허용합니다. 그런데 상세는 열 때 현재 권한을 재확인해야 하고, PRD는 공유 중단 후 새 조회에 변경 권한을 적용하라고 합니다. 오프라인에서는 권한을 재확인할 수 없습니다. 이때 캐시된 보호 상세를 열 수 있는지, '권한 확인 불가'를 표시하는지, 재연결 시 권한을 먼저 재적용하는지가 없습니다.
  - Risk: 권한이 회수된 자료가 오프라인 캐시로 계속 보이거나, 회의 중 화면에 노출될 수 있습니다. 반대로 구현자가 임의로 오프라인 검토를 전면 차단할 수도 있습니다.
  - Fix: Offline 행에 다음을 추가합니다: 이미 로드된 내용만 '권한 확인 불가·최신 아님'과 함께 표시하고, 로드되지 않은 상세는 열지 않습니다. 재연결 시 표시 전에 권한을 재적용합니다. 보존·삭제 정책은 OQ-7로 남깁니다.
  - User decision: False; known open item: False; inference: True
  - Quote: 마지막 성공 동기화 버전과 시점을 “오프라인/최신 아님”으로 표시한다.
  - Quote: 상세를 사용자가 열 때 현재 권한 재확인 후 관련 항목을 제공한다.
  - Quote: 공유 중단 후 새 조회·생성·전달에 변경된 권한을 적용한다.

## 7. Permissions & assistive privacy — adequate

EXPERIENCE 폐쇄 지도 접근 불가 규칙(L71), Access denied(L151), permission-panel·detail-disclosure(L106, L111), 보조기술 비공개 조항(L169), input-control 공개 범위(L110)를 확인했습니다. DESIGN private-facilitator·permission-panel(L245, L251), 폭과 권한 분리(L195)도 확인했습니다. PRD FR-14–16, NFR-1과 대조했습니다. 시각 경로의 비누설은 명확합니다. 보조기술 채널과 좁은 폭에서의 비공개 표식 지속성은 명시되지 않았습니다.

### Findings

- **[medium] F11 — 비누설 채널 목록에 접근성 이름·대체 텍스트·문서 제목·안내가 없음** (`_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md:151-151`; `_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md:71-71`; `_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/DESIGN.md:251-251`)
  - Evidence: 접근 불가 시 비누설 채널은 요약·검색·내보내기·내비·링크 결과로 열거됩니다. 다음 채널은 명시되지 않았습니다: 컨트롤의 접근성 이름/설명, 툴팁, 이미지 대체 텍스트(S-05 이미지 입력), 페이지/탭 제목, 보조기술 안내. L169의 일반 원칙이 있으나 구현 체크 대상이 아닙니다.
  - Risk: 시각적으로는 '접근 불가'로 가려도, 스크린리더가 읽는 이름이나 브라우저 탭 제목으로 제한된 자료명이 새어 NFR-1을 위반할 수 있습니다.
  - Fix: Access denied 행의 채널 목록에 접근성 이름·설명, 툴팁, 대체 텍스트, 페이지 제목, 보조기술 안내를 추가합니다.
  - User decision: False; known open item: False; inference: True
  - Quote: 제한 상세는 요약·검색·내보내기로도 노출되지 않는다.
  - Quote: 이미 도달한 링크는 비공개 이름·제목을 노출하지 않는 안전한 접근 불가 결과를 낸다.
  - Quote: 민감 제목을 노출하지 않는다.

- **[medium] F12 — 적층·확대 시 비공개 패널 표식 지속성과 입력 공개 범위의 프로그램적 연결 미정** (`_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/DESIGN.md:245-245`; `_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/DESIGN.md:218-218`; `_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md:110-110`)
  - Evidence: 비공개 머리말은 '계속 보인다'고 하지만, 720px 미만에서 패널이 문서 흐름에 적층되거나 확대되어 머리말이 스크롤로 사라질 때의 처리가 없습니다. 입력 전 공개 범위를 분명히 해야 한다고 하나, 그 범위가 입력의 접근성 설명으로 연결되는지는 명시되지 않았습니다.
  - Risk: 확대·좁은 창 사용자나 스크린리더 사용자가 비공개 세션 입력란과 공유 사안 입력란을 혼동할 수 있습니다. 공유 의도가 없는 내용을 공유 맥락에 쓸 위험이 있습니다.
  - Fix: private-facilitator와 input-control에 다음을 추가합니다: 적층·확대 상태에서도 각 비공개 입력·메시지 그룹 가까이에 공개 범위 텍스트를 유지하고, 그 범위를 입력의 접근성 설명으로 연결합니다.
  - User decision: False; known open item: False; inference: True
  - Quote: 비공개 시작 상태를 패널 머리말에서 계속 보인다.
  - Quote: 창 폭이 `{spacing.breakpoint-compact}` 미만이면 고정 폭을 제거하고 패널을 문서 흐름에 쌓는다.
  - Quote: 대상 사안/공개 범위와 기여 출처를 입력 전에 분명히 한다.

## Limits

- No rendered product UI, observed usability, or implementation verification
- 대비는 문서에 기재된 토큰 조합과 목표만 검토했고, 렌더링·합성 배경 대비는 측정하지 않았습니다. F4의 높이 판단은 토큰 산술입니다.
- A-M1 모바일 행동 경계는 사용자 결정 대기 중이며, 이 검토는 읽기 전용 모바일을 승인하거나 결함으로 계산하지 않았습니다.
- 기존 input-reconciliation 보고서는 통합 수정 이전 자료이므로 현재 DESIGN.md·EXPERIENCE.md 계약을 기준으로 판단했습니다.
- 단일 접근성·반응형 렌즈 검토이며, 다른 모델·렌즈의 결과는 보지 않았습니다.
