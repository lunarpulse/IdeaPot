# Spine Pair Review — IdeaPot / rubric-astra

- **Actual provider/model:** `openai-codex/gpt-6-astra`
- **Response ID:** `resp_00275794d8b2df1c016acce78102e481919bfb36df2b517f05`
- **Input snapshot SHA-256:** `649613cafb77a898316f5c4f8f9eb45bc10c869d74eded73f3539025d1c67653`
- **Run:** 2026-10-12T13:58:23.492906+00:00 → 2026-10-12T14:01:17.352159+00:00
- **Scope:** document-contract review, not rendered product UI or observed usability

## Overall verdict — adequate

두 스파인은 최종 PRD의 세 여정을 단계·절정·실패 경로로 연결하고, 19개 공유 컴포넌트와 12개 논리 표면에 행동·시각·상태 계약을 제공한다. 다만 원본 여정의 전문가 초대와 문서가 약속한 전역 검색은 실행 경로가 빠져 있고, 일부 컴포넌트의 고정 높이와 대비 검증 상태 서술은 하위 소비자가 일관되게 해석하기 어렵다. Fast path의 시안 생략, A-V1의 제안 지위, A-M1 및 운영 미결 항목의 명시적 안전 가드는 새 결함으로 계산하지 않았다.

## 1. Flow coverage — adequate

Pass 1에서 원본 UJ-1 ‘민서가 불명확한 의뢰를 전문가 팀의 실행 가능한 결과로 만든다’, UJ-2 ‘지민이 초기 계획의 서로 다른 해석을 정렬한다’, UJ-3 ‘준호가 개발 중 드러난 가정 오류로 필요한 계획만 수정한다’를 KF-1~3의 주인공·번호 단계·Climax·실패 경로와 대조했다. FR-1 목적과 참여 범위, FR-2 다중 입력과 출처, FR-3 입력 변경 추적, FR-4 두 뷰와 미해결 내용, FR-5 사실의 검증 상태와 유효 범위, FR-6 이의와 근거 재검토, FR-7 조건부 가정, if 전제와 조건부 합의, FR-8 여러 퍼실리테이션 방식, FR-9 맥락 기반 양방향 질문, FR-10 반복 한도와 멈춤, FR-11 개인별 이해 정렬, FR-12 독립적인 입장과 계보, FR-13 변경에 따른 재정렬, FR-14 전문가의 공유 선택, FR-15 기본 공유·권한 설정, FR-16 파생 내용과 외부 전달에도 같은 경계, FR-17 핵심에서 상세로 내려가는 맥락, FR-18 관련성과 변화 중심의 전달, FR-19 필요한 질문만 요청, FR-20 합의 참여 범위, FR-21 이해와 합의의 구분, FR-22 공식 내용의 명료화, FR-23 영향 공유와 재논의, FR-24 재논의 중 부분 실행, FR-25 고객 의도 확인과 결과 검토의 중계, FR-26 선택한 산출물의 내부 생성·갱신, FR-27 산출물의 변경 영향, FR-28 외부 에이전트에 맥락 전달, FR-29 개념·의미·관계와 변경을 추출했다. NFR-1 접근 경계, NFR-2 사실과 사람에 대한 정직성, NFR-3 인지 부담, NFR-4 정렬과 버전 일관성, NFR-5 감사와 재현, NFR-6 유한한 자동화도 포함하여 세 핵심 흐름, A-X1-F1/F2, 컴포넌트 및 입력별 출처 규칙의 실제 의미를 대조했다. FR 번호의 열거만으로 충족을 인정하지 않았으며, 전문가 초대와 전역 검색 경로의 공백을 발견했다.

### Findings

- **[medium] F1 — UJ-1의 전문가 초대가 참여 범위 확인으로 대체되어 있다** (`_bmad-output/initiative-ideapot-shared-context/prd-ideapot-shared-context/prd-ideapot-shared-context.md:37-37`; `_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md:190-191`; `_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md:237-248`)
  - Evidence: 원본 UJ-1은 민서가 전문가를 초대하는 행동을 명시한다. 현재 KF-1과 공간 설정 보조 흐름은 이미 존재하는 공간·사안·참여 범위를 확인하는 데서 시작하며, S-12에서도 초대 진입, 권한 확인, 결과 또는 실패를 연결하지 않는다. 초기 설정 관리자 배정에 대한 OQ-1의 안전 가드는 존재하지만 초대 행동의 대응 경로를 대신하지는 않는다.
  - Risk: 스토리 작성자가 기존 구성원이 있는 상태만 구현하여 컨설턴트가 전문가 팀을 구성하는 원본 여정의 시작 행동을 누락할 수 있다.
  - Fix: KF-1 또는 A-X1-F1에 기존 S-12와 연결되는 전문가 초대 단계를 추가하고, 실제 권한이 있을 때의 실행과 권한 미배정·실패 시 결과를 명시한다. 초대 채널이나 새로운 관리자 역할까지 임의로 결정할 필요는 없다.
  - User decision: False; known open item: False; inference: False
  - Quote: 1. 민서는 공유 작업 공간에 자료와 고객에게 들은 내용을 출처와 함께 넣고 전문가를 초대한다. 제품 오너와 관련 구성원은 목적·제약·원하는 산출물을 명료화한다.

- **[medium] F2 — 전역 검색 보존을 약속하지만 검색의 진입·결과 경로가 없다** (`_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md:179-179`; `_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md:54-71`; `_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md:182-262`)
  - Evidence: Responsive & Platform은 좁은 노트북에서도 전역 검색을 유지하도록 규정한다. 그러나 유일한 12개 표면의 지도와 다섯 흐름에는 검색을 어디서 시작하고, 결과에서 어떤 표면으로 이동하며, 결과 없음·접근 제한을 어떻게 구별하는지가 없다. 검색·파생 결과에 대한 권한 규칙은 존재하므로 이는 보안 정책의 부재가 아니라 약속한 상호작용의 연결 누락이다.
  - Risk: 하위 소비자가 검색을 누락하거나, 별도 표면·명령 팔레트·검색 범위를 임의로 만들어 폐쇄된 IA와 다른 경험을 구현할 수 있다.
  - Fix: 새 표면이나 검색 기능 범위를 추가하지 말고, 기존 S-01 또는 S-02 안에서 검색 진입과 허용 결과의 상세 이동을 연결한다. 해당 위치의 결과 없음·오류·권한 제한 처리를 기존 상태 규칙에 매핑한다.
  - User decision: False; known open item: False; inference: False
  - Quote: 내비게이션·부차 상세를 접거나 순차화해도 전역 검색/사안 이동과 해당 사용자의 전체 허용 행동은 유지한다.

## 2. Token completeness — strong

Pass 1에서 colors의 primary, on-primary, surface, surface-raised, ink-primary, ink-secondary, border, control-border, focus-ring, warning, error, success 12개와 모두의 hex 값을 확인했다. typography의 heading/body/label/meta 각각 fontFamily·fontSize·fontWeight·lineHeight 16개 필드, rounded의 sm/md, spacing의 1~6·control-min·reading-max·navigation-width·assistant-width·breakpoint-compact·focus-width 12개를 추출했다. 두 스파인의 토큰 참조와 컴포넌트 내부 참조를 정의 경로에 대조했으며, 컴포넌트의 복합 typography 참조도 구분했다. 텍스트·주요 버튼·입력 경계·포커스의 대비 목표가 명시되어 있고, 약속하지 않은 다크 모드의 토큰 쌍은 요구하지 않았다.

### Findings

- No material finding reported for this category.

## 3. Component coverage — adequate

Pass 1에서 workspace-nav, context-header, context-summary, context-views, claim-record, relation-list, source-record, private-facilitator, sharing-preview, alignment-record, consensus-panel, impact-review, artifact-panel, permission-panel, attention-list, feedback-message, action-control, input-control, detail-disclosure의 19개 이름을 양쪽 frontmatter와 표에서 대조했다. 모든 이름에 실제 시각 규칙과 행동 규칙이 있으며, 적용 표면·공개 경계·버전·결과 상태도 확인했다. 다만 context-header와 input-control의 고정 높이는 내용 및 줄바꿈 규칙과 조정이 필요하다.

### Findings

- **[medium] F3 — 헤더·입력의 고정 높이가 내용과 확대 규칙을 수용하는 방법이 불명확하다** (`_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/DESIGN.md:75-78`; `_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/DESIGN.md:175-178`; `_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/DESIGN.md:239-239`; `_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/DESIGN.md:262-262`)
  - Evidence: context-header는 32px 높이와 16px 패딩, 24px/1.3 제목을 함께 지정하면서 별도 버전·상태 레이블도 요구한다. input-control은 44px 높이와 12px 패딩, 16px/1.55 본문을 지정한다. 고정 높이를 전체 박스에 적용하면 내용 공간이 부족하고, 콘텐츠 박스로 적용하더라도 여러 줄 제목·상태·입력의 성장 규칙은 정해지지 않는다. 이는 렌더링 오류를 관찰했다는 뜻이 아니라 기계 소비 가능한 값과 비잘림 계약 사이의 해석 충돌이다.
  - Risk: 자동 생성이나 구현 과정에서 소비자마다 높이의 의미를 다르게 해석하여 헤더의 상태 레이블 또는 긴 입력이 잘리거나, 문서의 수치를 임의로 무시할 수 있다.
  - Fix: 해당 고정 height를 제거하거나 최소 높이와 내용에 따른 자동 성장 규칙으로 바꾸고, 패딩을 포함한 치수 해석을 명시한다. 새로운 픽셀 값을 정하지 않고도 기존 토큰과 비잘림 계약을 일치시킬 수 있다.
  - User decision: False; known open item: False; inference: True
  - Quote:     typography: "{typography.heading}"
    rounded: "{rounded.md}"
    padding: "{spacing.4}"
    height: "{spacing.6}"
  - Quote:     typography: "{typography.body}"
    rounded: "{rounded.sm}"
    padding: "{spacing.3}"
    height: "{spacing.control-min}"
  - Quote: 현재 버전·상태는 제목과 경쟁하지 않는 별도 레이블로 표시한다.
  - Quote: 200% 확대와 더 큰 텍스트에서도 읽기 순서, 라벨, 컨트롤 경계가 보존되고 텍스트가 겹치거나 잘리지 않게 한다.

## 4. State coverage — strong

Pass 1에서 S-01 Workspace overview, S-02 Topic workbench, S-03 Private facilitation, S-04 Sharing preview, S-05 Materials/evidence, S-06 Concepts/relations, S-07 Understanding/stance, S-08 Consensus/officialization, S-09 Impact/reconsideration, S-10 Artifacts/context handoff, S-11 Client relay, S-12 Workspace preferences/governance를 각각 점검했다. Cold load·Empty·Focus·Error·Offline·Access denied·Stale/changed의 적용과 처리뿐 아니라 제출 중 중복 방지, 입력 보존, 예산 미설정/소진, 고객 무응답, 근거 철회와 접근 상실의 구분, 변경된 미리보기 차단, 생성·전달 미완료를 해당 컴포넌트와 실패 경로에서 확인했다. 운영 수치나 역할이 미정이어도 안전한 중지·보류 동작이 명시된 항목은 상태 누락으로 처리하지 않았다.

### Findings

- No material finding reported for this category.

## 5. Visual reference coverage — strong

Pass 1에서 제공된 스냅샷의 Foundation, Pass-1 Coverage Inventory, 메모리 기록을 대조했다. 기록상 imports/에는 파일이 없고 mockups/·wireframes/는 생성하지 않았으므로 연결할 개별 시각 파일이나 고아 참고물은 없다. Foundation의 스파인 우선 원칙도 확인했다. 다섯 예시는 형식 비교용으로 먼저 읽었으며 IdeaPot의 브랜드·레이아웃·동작 근거로 상속하지 않았다. 실제 디렉터리 목록을 별도로 확인한 것은 아니다.

### Findings

- No material finding reported for this category.

## 6. Bloat & overspecification — adequate

Pass 2에서 토큰과 본문의 수치 중복, Foundation의 용어 재서술, 핵심·보조 흐름의 중복, Pass-1 Coverage Inventory의 자기평가, Assumption Index와 Open Decisions의 반복을 점검했다. 반복은 다소 있으나 대부분 권한·버전·동의의 오해를 방지하거나 제안 지위를 유지하는 데 쓰인다. 구현 라이브러리·저장 기술·운영 예산·불필요한 산출물을 강제하지 않으며, A-V1 수치를 승인된 요구로 승격하지 않는다.

### Findings

- No material finding reported for this category.

## 7. Inheritance discipline — adequate

Pass 2에서 두 frontmatter의 네 source 경로를 스냅샷의 원본 경로와 대조하고, 최종 PRD 및 부록 우선·브리프 배경 원칙을 적용했다. UJ 제목과 예시 주인공, 검증된 사실·조건부 가정·if 전제·이해 정렬·입장·합의·실행의 구분, 19개 컴포넌트 이름 및 EXPERIENCE의 DESIGN 토큰 참조를 확인했다. 통합 전 reconciliation의 지적을 현재 결함으로 재사용하지 않았다. 다만 대비 계산의 수행 여부가 두 스파인에서 불일치한다.

### Findings

- **[low] F4 — 불투명 토큰 대비 계산의 수행 여부가 두 스파인에서 다르다** (`_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/DESIGN.md:199-199`; `_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md:138-138`; `_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md:170-170`; `_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/DESIGN.md:273-273`)
  - Evidence: DESIGN은 17개 불투명 토큰 조합의 상대휘도 계산 결과를 기록하고 렌더링 검증과 구분한다. EXPERIENCE는 같은 대비 문맥에서 실제 비율이 미측정이고 실제 측정이 아직 이루어지지 않았다고만 기술한다. DESIGN의 Do's and Don'ts도 ‘이 제안의 대비 비율이 이미 검증됐다’는 주장을 포괄적으로 금지하여, 수행된 토큰 계산과 미수행 UI 검증의 경계가 일관되지 않다.
  - Risk: 한쪽 문서만 추출한 소비자가 수행된 토큰 계산을 누락하거나, 반대로 계산 결과를 렌더링·접근성 전체의 검증으로 확대 해석할 수 있다.
  - Fix: EXPERIENCE와 DESIGN의 금지 문구를 ‘불투명 토큰 조합 계산은 기록되어 있으나 렌더링·합성 배경·실제 구현 조합 및 접근성 전체 검증은 미수행’으로 일치시키고 계산 결과의 기준 위치는 DESIGN으로 유지한다.
  - User decision: False; known open item: False; inference: False
  - Quote: 2026-10-12의 불투명 토큰 조합 17개에 대한 WCAG 상대휘도 계산에서는 텍스트 13개 조합의 최솟값이 6.66:1, 컨트롤·포커스 4개 조합의 최솟값이 4.35:1로 목표를 충족했다.
  - Quote: 실제 비율은 미측정이며 디자인 통합 단계에서 검증한다.
  - Quote: 실제 측정은 아직 이뤄지지 않았다.
  - Quote: 이 제안의 대비 비율이 이미 검증됐다고 주장하거나 hover/모션을 유일한 피드백으로 쓴다.

## 8. Shape fit — strong

Pass 2에서 DESIGN의 여덟 정규 섹션 순서와 YAML/본문 분리, EXPERIENCE의 Foundation·Information Architecture·Voice and Tone·Component Patterns·State Patterns·Interaction Primitives·Accessibility Floor·Key Flows를 확인했다. 다중 표면과 반응형 조건에 필요한 Responsive & Platform도 있다. Sources & Open Items, 입력별 출처 경로, Open Decisions는 추적성과 안전한 유보에 기여한다. 비교 제품은 채택된 디자인 영감이나 거부 패턴이 아니라 배경 기능 참고이므로 Inspiration 섹션 부재를 결함으로 보지 않았다.

### Findings

- No material finding reported for this category.

## Limits

- No rendered product UI, observed usability, or implementation verification
- 제공된 동결 스냅샷만 검토했으며 실제 파일시스템의 참고물 목록, 외부 링크 및 상대휘도 계산을 독립적으로 실행·검증하지 않았다.
- 이번 검토는 BMad rubric walker 렌즈에 한정되며 다른 모델이나 렌즈의 검토 결과를 사용하지 않았다.
- A-M1은 알려진 사용자 결정 대기 항목이다. A-V1은 제안이며, 담당자·재검토 시점·안전한 현재 동작이 명시된 OQ 항목은 단순히 미정이라는 이유로 결함 처리하지 않았다.
