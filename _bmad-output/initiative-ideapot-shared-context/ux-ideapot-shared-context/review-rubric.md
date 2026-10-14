# Spine Pair Review — IdeaPot / rubric-opus55

- **Actual provider/model:** `anthropic/claude-opus-5-5`
- **Response ID:** `msg_011CfxTdxgjbJPxxEbBi1p6K`
- **Input snapshot SHA-256:** `649613cafb77a898316f5c4f8f9eb45bc10c869d74eded73f3539025d1c67653`
- **Run:** 2026-10-12T13:57:23.849249+00:00 → 2026-10-12T14:02:56.148691+00:00
- **Scope:** document-contract review, not rendered product UI or observed usability

## Overall verdict — adequate

두 spine은 최종 PRD UJ-1..3 제목과 주인공을 그대로 미러링합니다. 19개 컴포넌트 키, 12개 논리 표면, 40개 토큰 경로가 서로 해석되므로 기계적 골격은 견고합니다. 다만 UJ-1의 전문가 초대 단계 누락, 참조만 있고 정의되지 않은 '전역 검색', 고정 높이 토큰과 확대 시 줄바꿈 규칙의 충돌, DESIGN 컴포넌트의 상태별 시각 명세 부재, 세 곳에서 서로 다르게 쓰인 A-M1 제안 문구가 하위 소비자의 추출을 방해합니다. A-M1·A-V1·A-X1이 미결 제안이라는 표시는 일관되게 유지되며, 이 점 자체는 결함으로 보지 않았습니다.

## 1. Flow coverage — adequate

PRD §3 UJ-1..3 원문과 KF-1..3의 제목·주인공·번호 단계·climax·실패 경로를 대조했습니다. A-X1-F1/F2의 적용 FR 목록이 실제 단계와 의미상 맞는지 FR-1..29별로 확인했습니다. stable-ID 목록만으로는 의미 커버리지로 인정하지 않았습니다.

### Findings

- **[medium] F1 — UJ-1의 '전문가 초대' 단계가 KF-1과 어떤 표면 행동에도 없음** (`_bmad-output/initiative-ideapot-shared-context/prd-ideapot-shared-context/prd-ideapot-shared-context.md:37-37`; `_bmad-output/initiative-ideapot-shared-context/prd-ideapot-shared-context/prd-ideapot-shared-context.md:86-86`; `_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md:190-190`; `_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md:69-69`)
  - Evidence: PRD UJ-1 1단계는 민서가 자료를 넣고 전문가를 초대한다고 명시합니다. KF-1 1단계는 사안 열기와 자료 등록만 다루고 초대·구성원 추가는 생략합니다. S-12는 '구성원·관련성'을 나열할 뿐 추가·초대 행동, 권한 확인, 결과 상태를 정의하지 않습니다. FR-1도 관련 구성원의 갱신을 요구합니다.
  - Risk: 스토리 작성자가 UJ-1의 출발점인 구성원 초대·추가를 어느 표면과 컴포넌트에서, 어떤 권한 확인 아래 구현할지 알 수 없습니다. 그 결과 임의 설계를 하거나 해당 단계를 누락하게 됩니다.
  - Fix: KF-1 1단계에 기존 표면(S-12 또는 S-02)과 permission-panel을 이용한 구성원 초대·추가 단계를 추가하고, 실패·권한 부족 경로를 함께 적습니다. 초대 권한의 실제 배정은 OQ-1 경계를 따르며 새 역할을 만들지 않습니다.
  - User decision: False; known open item: False; inference: False
  - Quote: 민서는 공유 작업 공간에 자료와 고객에게 들은 내용을 출처와 함께 넣고 전문가를 초대한다.
  - Quote: 구성원은 공유 작업 공간에서 사안의 목적·요구·제약·불변 조건·원하는 산출물·제품 오너·관련 구성원을 확인하고 갱신할 수 있다.
  - Quote: 민서는 S-01에서 별도 고객 프로젝트/사안을 열고 목적·원하는 산출물·현재 참여 범위를 확인한다.
  - Quote: 실제 권한/기본 공유, 구성원·관련성, 권한 부여된 알림·묶음, 명시적 유한 자동화 예산

- **[low] F2 — 흐름별 '적용' FR 목록이 단계 내용보다 넓어 stable-ID만으로 커버리지를 주장함** (`_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md:188-188`; `_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md:205-205`; `_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md:230-230`; `_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md:285-285`)
  - Evidence: KF-2와 KF-1은 FR-24(재논의 중 부분 실행)를 적용 목록에 넣었지만, 두 흐름의 단계와 실패 경로에는 부분 실행 판단이 없습니다. 의미상 FR-24는 KF-3 5단계와 impact-review에서만 다뤄집니다. Pass-1 inventory는 이 ID 목록 포함을 근거로 전체 커버리지를 주장합니다.
  - Risk: 추적 소비자가 KF-2 수락 기준에서 FR-24 동작을 찾다가 해당 단계가 없음을 발견하거나, 커버리지가 실제보다 넓다고 오판합니다.
  - Fix: 각 흐름의 적용 목록을 실제 단계가 다루는 FR로 좁히거나, 직접 다루지 않는 FR은 '맥락 적용'으로 구분 표기합니다. 전체 FR 커버리지 근거는 단계 또는 컴포넌트 위치로 제시합니다.
  - User decision: False; known open item: False; inference: False
  - Quote: **적용:** FR-1–2, FR-4–12, FR-14–29; NFR-1–6.
  - Quote: **적용:** FR-1–24, FR-26, FR-28–29; NFR-1–6.
  - Quote: 영향받은 비가역 작업은 판단이 날 때까지 멈추며, 무관한 작업은 가능하다.
  - Quote: 모든 FR-1..29와 NFR-1..6은 위 흐름의 stable-ID 적용 목록에 포함되며

- **[low] F11 — 질문 예산을 설정하는 표면과 주체가 흐름마다 다르게 서술됨** (`_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md:244-244`; `_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md:210-210`; `_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md:274-274`)
  - Evidence: A-X1-F1은 S-03에서 한도를 '설정'한다고 합니다. 반면 S-12 정의와 KF-2는 같은 예산을 S-12 권한 설정에서 확인한다고 하여, 설정 위치와 '승인된'의 승인 주체가 모호합니다. 예산 수치와 재개 권한이 미정이라는 점은 OQ-4의 알려진 미결이지만, 표면 배치의 모호성은 그와 별개입니다.
  - Risk: 스토리 분할 시 예산 설정 UI가 개인 세션과 거버넌스 설정에 중복 구현되거나, 권한 없는 개인이 한도를 설정하는 경로가 생길 수 있습니다.
  - Fix: 한도 설정은 한 표면(S-12의 권한 보유자 또는 OQ-4 결정에 따른 주체)으로 정하고, S-03은 잔여·소진 표시와 설정 경로 안내만 하도록 문구를 정렬합니다.
  - User decision: False; known open item: True; inference: False
  - Quote: S-03에서 자동 질문을 켜기 전 승인된 유한 총 한도를 설정한다.
  - Quote: 자동 질문의 총 예산과 잔여/소진은 S-03 및 권한 설정 S-12에서 확인된다.
  - Quote: 질문 예산 수치·재개 권한·무응답 처리: 사용자; 자동 질문 시작 전

## 2. Token completeness — adequate

DESIGN frontmatter의 colors 12(모두 hex), typography 4역할×4필드, rounded 2, spacing 12를 추출했습니다. 컴포넌트 토큰 참조, 본문 `{path}` 참조, EXPERIENCE Token references가 모두 정의된 경로로 해석됨을 확인했습니다. 다크 모드는 약속하지 않으므로 light/dark 쌍은 적용 대상이 아닙니다. 대비 목표 진술과 레이아웃 기하 토큰의 조합 일관성을 검토했습니다.

### Findings

- **[medium] F3 — 고정 'height' 토큰이 다필드 헤더·다행 입력과 확대 시 줄바꿈 규칙에 충돌** (`_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/DESIGN.md:75-78`; `_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/DESIGN.md:57-57`; `_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/DESIGN.md:178-178`; `_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/DESIGN.md:212-212`; `_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/DESIGN.md:254-254`; `_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md:94-94`; `_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md:110-110`)
  - Evidence: context-header는 32px 높이, 16px 패딩, 24px 제목 타이포그래피로 지정돼 있습니다. 그런데 EXPERIENCE는 이 헤더에 사안명·목적·버전·뷰·관련성 범위를 함께 표시하도록 요구합니다. input-control도 다행 텍스트(질문·답변·결정 문구)인데 같은 고정 높이 키를 씁니다. 본문 산문은 이 값을 '최소 높이'로 설명하므로 키 의미(고정 대 최소)가 불일치합니다. DESIGN은 확대 시 잘리지 않고 줄바꿈한다고 규정합니다.
  - Risk: 코드가 spine 토큰을 그대로 옮기면 헤더와 입력이 고정 높이로 잘려 버전·상태 표시가 사라질 수 있습니다. 이는 200% 확대 계약과 정면으로 충돌합니다.
  - Fix: 해당 키를 최소 높이 의미로 명시(예: minHeight)하거나 context-header의 고정 height를 제거합니다. 산문에 최소값이라고 한 번 정의합니다. 값 자체는 A-V1 제안 지위를 유지합니다.
  - User decision: False; known open item: False; inference: False
  - Quote: height: "{spacing.6}"
  - Quote: '6': 32px
  - Quote: height: "{spacing.control-min}"
  - Quote: 모든 본문 및 상태 글은 확대 시 잘리지 않고 줄바꿈된다.
  - Quote: 최소 높이 `{spacing.control-min}`을 사용한다
  - Quote: 사안명, 목적, 버전/최신 여부, 뷰(탐색/공식), 관련성 범위를 표시한다.
  - Quote: 질문·답변·근거·이의·결정 문구 입력

- **[medium] F4 — 보조 패널 추가 시 레이아웃 규칙이 자기모순이며 중간 폭 동작이 미정의, 두 spine의 배치 진술도 불일치** (`_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/DESIGN.md:218-218`; `_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/DESIGN.md:218-218`; `_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md:178-178`; `_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md:54-54`)
  - Evidence: DESIGN은 360px 보조 패널을 '더하면서' 핵심 콘텐츠를 밀어내지도 가리지도 않는다고 합니다. 그러나 두 조건을 동시에 만족하는 방식이 정의되지 않았습니다. 단계 전환 기준은 compact 하나뿐이어서, 내비게이션·보조 패널·읽기 폭의 합보다 좁고 compact보다는 넓은 구간의 동작이 없습니다. 한편 EXPERIENCE는 물리적 열 배치를 지정하지 않는다고 하면서 같은 문서에서 '좌측 전역 내비게이션'을 지정합니다.
  - Risk: 노트북 회의 중 S-03을 열 때 구현자마다 오버레이, 축소, 재배치 중 임의로 선택하게 됩니다. 그 결과 '가리지 않음' 계약 위반이나 비일관 동작이 생깁니다.
  - Fix: 보조 패널을 열 때 공간이 부족하면 무엇을 먼저 접는지(예: 내비게이션 접힘 후 패널을 흐름에 쌓음)를 A-V1 제안으로 명시합니다. 수치는 새로 만들지 않습니다. EXPERIENCE의 배치 진술은 'DESIGN의 A-V1 배치 제안을 따른다'로 정리합니다.
  - User decision: False; known open item: False; inference: False
  - Quote: 맥락을 읽는 중 보조 대화가 열릴 때에만 `{spacing.assistant-width}` 패널을 더해 핵심 콘텐츠를 밀어내거나 가리지 않는다.
  - Quote: 창 폭이 `{spacing.breakpoint-compact}` 미만이면 고정 폭을 제거하고 패널을 문서 흐름에 쌓는다.
  - Quote: 이는 구체적인 물리적 열 배치를 지정하지 않는다.
  - Quote: 좌측 전역 내비게이션은 공간/사안 전환과 현재 위치만 제공하고

- **[low] F5 — 대비 측정 상태가 두 spine에서 상반되게 진술되고, 계산 대상 17개 조합이 열거되지 않음** (`_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/DESIGN.md:199-199`; `_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md:138-138`; `_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md:170-170`)
  - Evidence: DESIGN은 17개 불투명 토큰 조합의 상대휘도 계산으로 목표를 충족했다고 기록합니다. EXPERIENCE는 실제 비율이 미측정이라고 두 번 진술합니다. DESIGN에는 어떤 17개 조합인지(상태색이 텍스트인지 아이콘인지 포함) 목록이 없습니다. 이 리뷰는 해당 계산을 재검증하지 않았습니다.
  - Risk: 구현·접근성 검토자가 어느 조합이 이미 계산됐는지, 무엇을 다시 확인해야 하는지 재현할 수 없습니다. 두 문서 중 어느 진술을 따를지도 모호합니다.
  - Fix: DESIGN에 계산한 조합 목록을 표로 명시합니다. EXPERIENCE 문구는 '토큰 수준 계산은 DESIGN 참조, 렌더링 UI 측정은 미수행'으로 정렬합니다.
  - User decision: False; known open item: False; inference: False
  - Quote: 2026-10-12의 불투명 토큰 조합 17개에 대한 WCAG 상대휘도 계산에서는 텍스트 13개 조합의 최솟값이 6.66:1, 컨트롤·포커스 4개 조합의 최솟값이 4.35:1로 목표를 충족했다.
  - Quote: 실제 비율은 미측정이며 디자인 통합 단계에서 검증한다.
  - Quote: 실제 측정은 아직 이뤄지지 않았다.

## 3. Component coverage — adequate

DESIGN frontmatter, DESIGN Components 표, EXPERIENCE frontmatter, Component Patterns 표의 19개 이름이 모두 동일함을 확인했습니다. 각 행이 실질 규칙인지 검토했습니다. spine 본문에서 레지스트리 밖 컴포넌트·기능(전역 검색, 모달, 떠 있는 레이어)을 참조하는지와 DESIGN 행의 상태 외형(state appearance) 명세 여부를 확인했습니다.

### Findings

- **[medium] F6 — DESIGN 컴포넌트 명세에 상태별 외형(변형·선택·비활성/제출 중·오프라인/낡음)이 토큰으로 정의되지 않음** (`_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/DESIGN.md:159-164`; `_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/DESIGN.md:253-253`; `_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/DESIGN.md:254-254`; `_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/DESIGN.md:238-238`; `_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md:109-109`; `.agents/skills/bmad-ux/references/design-md-spec.md:29-29`)
  - Evidence: feedback-message의 토큰은 단일 중립 조합뿐이고, 성공·오류·경고 색이 테두리·아이콘·텍스트 중 어디에 쓰이는지 정해져 있지 않습니다. action-control의 위험·대체 행동, 제출 중 중복 실행 방지 상태, workspace-nav의 '선명한 선택 배경'도 어떤 토큰인지 없습니다. EXPERIENCE가 요구하는 '오프라인/최신 아님' 등 상태 표시에도 대응하는 시각 명세가 없습니다. spec은 컴포넌트별 state appearance를 요구합니다.
  - Risk: 구현자가 상태 변형의 색·경계·비활성 표현을 임의로 정하게 되어 색 단독 표시나 대비 미달 조합이 생길 수 있습니다. 화면마다 상태 표식이 달라질 수도 있습니다.
  - Fix: 기존 토큰만 참조하는 변형 키(feedback-message의 success/error/warning, action-control의 secondary/danger/pending, nav의 selected)를 추가합니다. 비활성 색처럼 기존 토큰으로 표현할 수 없는 값은 새로 만들지 말고 A-V1 검토 항목으로 표시합니다.
  - User decision: False; known open item: False; inference: False
  - Quote: feedback-message:
  - Quote: 성공·오류·경고 메시지는 `{colors.success}`, `{colors.error}`, `{colors.warning}`와 상태 문구 및 모양 표식을 함께 쓴다.
  - Quote: 위험/대체 행동은 시각 위계를 낮추되 라벨을 분명히 하고 색상만으로 구분하지 않는다.
  - Quote: 현재 위치는 굵기와 선명한 선택 배경으로 표시하고
  - Quote: 제출 중 중복 실행을 막고 취소 가능성과 커밋 완료를 구분한다.
  - Quote: Per-component visual specs: anatomy, color usage, sizing, state appearance.

- **[medium] F7 — '전역 검색'이 유지 대상으로 참조되지만 어떤 표면·컴포넌트·상태에도 정의되지 않음** (`_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md:179-179`; `_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md:71-71`; `_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md:89-89`; `_bmad-output/initiative-ideapot-shared-context/prd-ideapot-shared-context/prd-ideapot-shared-context.md:153-153`; `_bmad-output/initiative-ideapot-shared-context/prd-ideapot-shared-context/prd-ideapot-shared-context.md:219-219`)
  - Evidence: Responsive 계약은 좁은 노트북에서도 전역 검색을 유지하라고 요구합니다. 그런데 폐쇄 지도는 S-01..S-12만 표면으로 인정하고, 19개 컴포넌트 중 검색을 담당하는 것은 없습니다. PRD는 검색 답변과 검색에 접근 경계를 적용하도록 요구하므로, 검색 결과의 빈 상태와 권한 필터 상태가 필요합니다.
  - Risk: 스토리 작성자가 검색 진입점과 결과 표시 위치를 정할 수 없습니다. 무권한 항목이 결과 건수나 빈 결과 구분을 통해 존재를 누설하지 않도록 하는 상태 규칙도 없습니다.
  - Fix: 검색을 기존 컴포넌트(workspace-nav 등)와 표면 규칙에 귀속시키고, 검색의 빈 결과·권한 필터 상태를 State Patterns에 추가합니다. 검색이 독립 기능으로 의도되지 않았다면 '전역 검색' 문구를 기존 행동 용어로 교체합니다.
  - User decision: False; known open item: False; inference: False
  - Quote: 내비게이션·부차 상세를 접거나 순차화해도 전역 검색/사안 이동과 해당 사용자의 전체 허용 행동은 유지한다.
  - Quote: 유일한 논리 표면은 S-01..S-12(12개)다.
  - Quote: 아래 19개가 유일한 명명 컴포넌트다.
  - Quote: 비공개 원문뿐 아니라 요약·통찰·검색 답변·입장 이력·참조와 외부 에이전트 전달에도 공개·접근 경계를 적용한다.
  - Quote: 조회·검색·생성·내보내기에 현재 권한을 적용한다.

## 4. State coverage — adequate

S-01..S-12 각각에 대해 Cold load, Empty, Focus, Error, Offline, Access denied, Stale/changed 행의 적용 범위와 처리 규칙을 확인했습니다. 컴포넌트 규칙의 예산 소진·차단·부분완료 상태도 확인했습니다. 오프라인 캐시와 권한 변경(FR-16) 사이의 상호작용을 검토했습니다.

### Findings

- **[medium] F8 — Offline 상태가 캐시 열람·로컬 임시 입력을 함의하지만 권한 변경·비공개 내용과의 관계가 미정의** (`_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md:150-150`; `_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md:150-150`; `_bmad-output/initiative-ideapot-shared-context/prd-ideapot-shared-context/prd-ideapot-shared-context.md:154-154`; `_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md:277-277`)
  - Evidence: Offline 행은 마지막 동기화 버전의 '검토 가능'과 로컬 임시 입력을 전제합니다. 반면 PRD FR-16은 공유 중단 후 새 조회에 변경된 권한을 적용하도록 요구합니다. 오프라인 중 열람되는 캐시가 이미 철회된 권한의 내용을 보일 수 있는지, 비공개 S-03 초안이 기기에 남는지는 정의되지 않았습니다. 또한 PRD는 오프라인 열람 자체를 범위로 명시하지 않습니다.
  - Risk: 아키텍처가 오프라인 캐시를 설계할 때 철회된 권한의 내용이나 비공개 파생물이 기기에서 계속 보이는 경로가 생길 수 있습니다. 또는 PRD에 없는 오프라인 열람 기능을 범위로 오인할 수 있습니다.
  - Fix: Offline 행을 '연결 끊김 시 이미 표시된 내용의 낡음 표시'로 한정할지, 캐시 열람을 허용할지 명시합니다. 허용한다면 재연결 시 권한 재확인 후 표시하고 로컬 비공개 초안의 보존은 OQ-7과 아키텍처 결정에 맡긴다고 적습니다.
  - User decision: False; known open item: False; inference: True
  - Quote: 마지막 성공 동기화 버전과 시점을 “오프라인/최신 아님”으로 표시한다. 검토는 가능하되 쓰기·동의·게시를 서버 확인 없이 공식 상태로 만들지 않는다.
  - Quote: 로컬 임시 입력은 저장 여부를 명확히 알리고 재연결 시 차이를 검토한다.
  - Quote: 공유 중단 후 새 조회·생성·전달에 변경된 권한을 적용한다.
  - Quote: 보존·삭제·외부 전달 후 갱신 알림: 사용자; 실제 팀 자료/외부 전달 전

## 5. Visual reference coverage — adequate

Fast path에 따라 mockups/wireframes가 없고 imports가 비어 있다는 진술을 확인했습니다. 존재하지 않는 참고 파일 인용이 없음을 확인했습니다. spine-wins 선언이 EXPERIENCE Foundation에 한 번 있음을 확인했습니다. 디렉터리 상태 서술의 내부 일관성을 대조했습니다.

### Findings

- **[low] F12 — 시각 참고 디렉터리 상태 서술이 같은 문서 안에서 불일치** (`_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md:41-41`; `_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md:289-289`)
  - Evidence: Foundation은 mockups/wireframes/imports가 '비어 있다'고 하고, Pass-1 inventory는 mockups/wireframes를 '생성하지 않았다'고 해 존재 여부가 다르게 진술됩니다. 고아 참조나 존재하지 않는 파일 인용은 없고, spine 우선 원칙은 한 번 선언돼 있습니다.
  - Risk: 후속 단계에서 mockups 디렉터리 존재를 가정한 도구나 사람이 경로를 잘못 판단할 수 있습니다. 영향은 작습니다.
  - Fix: Foundation 문장을 '`.working/imports/`는 비어 있고 mockups/wireframes는 Fast path로 만들지 않았다'로 통일합니다.
  - User decision: False; known open item: False; inference: False
  - Quote: 현재 `mockups/`, `wireframes/`, `imports/`는 비어 있어 연결할 시각 참고물이 없다.
  - Quote: `.working/`와 `imports/`는 비어 있고 `mockups/`와 `wireframes/`는 생성하지 않았다.

## 6. Bloat & overspecification — adequate

EXPERIENCE의 용어 재서술, Token references 전체 열거, Pass-1 Coverage Inventory, Assumption Index, A-M1 반복 서술을 검토했습니다. DESIGN의 픽셀 수치가 토큰으로 대체 가능한지와 장식적 서사 여부를 검토했습니다.

### Findings

- **[low] F13 — 자기 인증형 커버리지 섹션·토큰 경로 전체 열거·반복 서술이 소비자 가치 없이 드리프트를 유발** (`_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md:283-283`; `_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md:286-286`; `_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md:132-132`)
  - Evidence: EXPERIENCE는 Pass-1 Coverage Inventory에서 자체 커버리지를 단정합니다(F2 참고). Token references에서는 DESIGN 경로 40개를 다시 나열하지만 Component Patterns 규칙은 이를 사용하지 않습니다. A-M1은 두 spine에 걸쳐 여러 번 재서술돼 이미 F9의 불일치로 이어졌습니다.
  - Risk: 자기 인증 문구가 검증 결과처럼 읽혀 소비자가 커버리지를 과신할 수 있고, 중복 사본은 갱신 때마다 어긋납니다.
  - Fix: Pass-1 inventory는 review-evidence나 memlog로 옮기고, Token references는 'DESIGN frontmatter 경로를 따른다' 한 줄과 대비 대상 쌍만 남깁니다. A-M1은 정본 한 곳을 참조하게 합니다.
  - User decision: False; known open item: False; inference: False
  - Quote: ## Pass-1 Coverage Inventory
  - Quote: State Patterns는 모든 12개 표면을 cold-load, focus, error, offline, access-denied, stale/change에 명시적으로 포함한다.
  - Quote: 경험 동작은 아래 DESIGN 경로만 사용한다(시각 값은 DESIGN에서 정의).

## 7. Inheritance discipline — adequate

frontmatter sources 상대경로가 스냅샷 경로로 해석되는지 확인했습니다. UJ 제목이 원문과 같은지, PRD §4 용어와 EXPERIENCE Foundation 용어가 같은지, 컴포넌트·토큰 이름이 두 spine 사이에서 같은지 대조했습니다. 같은 제안(A-M1, 대비 측정 상태, 레이아웃)이 두 spine에서 동일하게 진술되는지 확인했습니다.

### Findings

- **[medium] F9 — A-M1 제안의 금지 행동 목록이 세 곳에서 서로 다르고, '자동 정렬'은 미정의이며, 모바일 판별 기준이 없음** (`_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md:48-48`; `_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md:180-180`; `_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/DESIGN.md:281-281`; `_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md:174-174`)
  - Evidence: EXPERIENCE 고정 경계 목록에는 '발행·…·일괄 편집'이 있습니다. Responsive 표에는 '공유·합의'가 추가돼 있고, DESIGN에는 '게시·대량 편집'만 있습니다. 따라서 모바일에서 입장·동의 표명이나 공유가 막히는지가 문서마다 다릅니다. '자동 정렬'은 PRD 용어(이해 정렬)와 연결되지 않습니다. 또 화면 폭은 인가가 아니라고 하면서 compact breakpoint 외에는 모바일 판별 근거가 없습니다. A-M1이 미결이라는 점 자체는 결함이 아닙니다.
  - Risk: 사용자가 A-M1을 승인하거나 수정할 때 어느 문구를 기준으로 판단하는지 불분명합니다. 승인 후에도 사본들이 어긋나 S-04·S-07·S-08의 모바일 동작이 구현자마다 달라집니다.
  - Fix: Open Decisions의 A-M1 행에 하나의 정본 제안 문구(금지 행동, '자동 정렬'의 PRD 용어 대응, 모바일 판별 기준을 결정 항목으로 포함)를 두고, 나머지 위치는 이를 참조만 하게 합니다. 경계 자체는 계속 사용자 결정으로 남깁니다.
  - User decision: False; known open item: True; inference: False
  - Quote: 모바일에서 발행·공식화·일괄 편집·가져오기·생성·자동 정렬은 하지 않는다.
  - Quote: 생성·가져오기·공유·합의·공식화·일괄 변경·자동 정렬을 허용하지 않는 것으로 제안한다.
  - Quote: 게시, 공식화, 대량 편집, 가져오기, 생성 또는 자동 정렬을 허용하지 않는다.
  - Quote: 화면 폭은 인증/인가가 아니다.

- **[low] F10 — EXPERIENCE 용어 재서술이 PRD §4와 달라짐(관계·주체·실행 상태 어휘)** (`_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md:43-43`; `_bmad-output/initiative-ideapot-shared-context/prd-ideapot-shared-context/prd-ideapot-shared-context.md:65-65`; `_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md:43-43`; `_bmad-output/initiative-ideapot-shared-context/prd-ideapot-shared-context/prd-ideapot-shared-context.md:70-70`; `_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md:43-43`; `_bmad-output/initiative-ideapot-shared-context/prd-ideapot-shared-context/prd-ideapot-shared-context.md:189-189`; `_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md:97-97`; `_bmad-output/initiative-ideapot-shared-context/prd-ideapot-shared-context/prd-ideapot-shared-context.md:104-104`)
  - Evidence: 검증된 사실 정의에서 '관계'가 빠졌습니다. 이해 정렬 정의에서는 '특정 구성원과 AI 퍼실리테이터'라는 주체가 빠졌습니다. 실행 상태는 PRD의 '중단' 대신 '정지'로 쓰였습니다. claim-record 규칙도 FR-5가 요구하는 '관계' 연결을 나열하지 않습니다. 다만 relation-list가 관계를 다루므로 의미 손실은 제한적입니다.
  - Risk: 하위 소비자가 spine 정의를 정본으로 사용하면 PRD와 미묘하게 다른 데이터 모델(관계 누락, 정렬 주체 누락)이나 다른 상태 어휘를 만들 수 있습니다.
  - Fix: Foundation 용어를 PRD §4 문구로 맞추거나 'PRD §4를 따른다'는 참조로 대체합니다. 실행 상태 어휘를 PRD와 통일하고, claim-record에 관계 연결(relation-list 참조)을 명시합니다.
  - User decision: False; known open item: False; inference: False
  - Quote: 명시한 근거·조건에서 검토된 주장이고
  - Quote: 명시된 근거·조건·관계에서 검증된 주장
  - Quote: 특정 버전과 맥락 범위에서 필요한 핵심 질문을 통해 확인한 상호 이해이며
  - Quote: 특정 구성원과 AI 퍼실리테이터가 사안·맥락 범위에서 상호 이해를 확인한 상태
  - Quote: (유지·제한·정지)는 합의 상태와 독립이다
  - Quote: 실행을 유지·제한·중단한 범위와
  - Quote: 근거·조건·유효 범위·검토 주체와 검토 시점·상태 이력을 연결한다.
  - Quote: 사람과 AI 퍼실리테이터의 사실 주장에 근거·검토 결과·유효 조건·관계·검토 시점을 연결한다.

## 8. Shape fit — adequate

DESIGN 본문 순서가 정본 순서이고 마지막에 비정본 'Sources & Open Items' 섹션이 붙어 있음을 확인했습니다. frontmatter에 spec 외 키(title/status/stage/created/updated/sources)가 있음도 확인했습니다. EXPERIENCE 필수 기본 섹션 8개가 모두 있고 Responsive & Platform이 있음을 확인했습니다. Inspiration & Anti-patterns 생략의 정당성과 추가 섹션(Open Decisions, Pass-1 inventory, Assumption Index)의 필요성을 검토했습니다.

### Findings

- **[low] F14 — 소스에 비교 제품과 명시적 거부 패턴이 있는데 Inspiration & Anti-patterns 생략 사유가 없음** (`_bmad-output/initiative-ideapot-shared-context/brief-ideapot-shared-context/brief-ideapot-shared-context.md:42-42`; `_bmad-output/initiative-ideapot-shared-context/prd-ideapot-shared-context/addendum.md:21-21`; `.agents/skills/bmad-ux/references/validate.md:37-37`)
  - Evidence: rubric은 소스나 memlog에 참조 제품 또는 거부 패턴이 있으면 해당 섹션을 요구합니다. 브리프에는 투표 가중치·침묵 승인의 비계승이 명시돼 있고, PRD addendum에는 비교 제품이 나옵니다(채택 아님). EXPERIENCE는 침묵 비승인은 규칙에 반영했지만, 투표 가중치 거부와 비교 제품의 비채택을 섹션이나 생략 사유로 드러내지 않습니다. DESIGN의 비정본 후행 섹션 'Sources & Open Items'와 spec 외 frontmatter 키도 엄격한 파서에서는 무시될 수 있습니다.
  - Risk: 하위 소비자가 consensus-panel에 투표 가중치 같은 거부된 패턴을 재도입하거나, 비교 제품 기능을 참고 사양으로 오인할 수 있습니다.
  - Fix: 짧은 Inspiration & Anti-patterns 섹션을 두어 거부 패턴(침묵 승인, 투표 가중치, 발언량 권위)과 비교 제품의 비채택을 기존 규칙에 연결합니다. 또는 생략 사유를 Foundation에 한 줄로 명시합니다.
  - User decision: False; known open item: False; inference: False
  - Quote: 기존 투표 가중치·침묵의 승인 처리·로컬 데몬·사업 모델을 자동 계승하지 않는다.
  - Quote: IdeaPot에 그대로 채택할 정책이나 수요·성과·독창성의 증거가 아니다.
  - Quote: Required-when-applicable present where triggered (Inspiration when sources / memlog show reference products or rejects; Responsive when multi-surface or breakpoints).

## Limits

- No rendered product UI, observed usability, or implementation verification
- DESIGN이 보고한 대비 계산과 memlog의 스모크 결과를 재실행하거나 재검증하지 않았습니다.
- 이 리뷰는 rubric 렌즈만 다루며, 다른 렌즈나 모델의 출력은 보지 않았습니다.
- A-M1(모바일 경계), A-V1(시각 수치), A-X1(표면 그룹화)은 미결 제안으로 취급했습니다. 그 자체를 결함으로 세지 않았고, 승인 여부도 판단하지 않았습니다.
- frontmatter sources의 상대경로는 스냅샷 경로 구조로만 해석했으며, 실제 파일시스템이나 렌더링된 링크는 확인하지 않았습니다.
