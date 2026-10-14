# Validation Report — IdeaPot

- **DESIGN.md:** [시각 계약](DESIGN.md)
- **EXPERIENCE.md:** [행동 계약](EXPERIENCE.md)
- **Run at:** 2026-10-12T14:27:32.452018+00:00
- **Frozen input SHA-256:** `649613cafb77a898316f5c4f8f9eb45bc10c869d74eded73f3539025d1c67653`
- 위치는 변경된 현재 파일이 아니라 [불변 입력 스냅샷](review-evidence/input-snapshot.md)의 원문행이다.

## 검토 후 사용자 결정 — 현재 상태

U35/D29–D30으로 A-M1을 해소했다. 간단보기는 읽기 전용이며 전체작업은 기기와 무관하게 명시 전환한다. 창 폭·확대율은 권한이나 모드 기준이 아니다. U36/D31은 12개 논리 표면 모두 spine-only로 진행한 결정이다.

아래 판정·발견·처리 기록은 동일한 불변 입력에 대한 원본 리뷰 시점의 기록이다. 당시의 A-M1/시각 범위 대기는 이후 사용자 결정으로 해소됐으며, 원본 모델 판정이나 당시 부모 판정을 다시 쓰지 않았다. 수정된 두 계약을 모델들이 재검토한 것은 아니다. [후속 결정 증거](review-evidence/follow-up-decisions.json) · [현재 UX 계약 상태](ux-ideapot-shared-context.md).

OQ-2/4/11의 실제 운영 설정과 사전 가드는 유지한다. 시각 값·사용성·실제 UI 및 접근성 적합성은 여전히 미검증이다.

## Overall verdict — 원본 검토 시점

두 실제 모델이 세 관점씩 같은 19개 출처 스냅샷을 독립 검토했다. 원본 발견은 Critical 0 / High 5 / Medium 30 / Low 15이며 중복 제거 전 50건이다. 이 숫자는 구현된 제품 결함 수나 사용자 연구 결과가 아니다.
권한과 관련성 분리, 전문가 초대, 공유 변경/철회, 비공개 이해 기록, 포커스 복귀, 최소 크기/재배치, 조건부 결론과 접근성 안내의 문서 보완을 반영했다. 원본 모델 판정은 유지했으며 수정본을 두 모델이 재검토한 것으로 표현하지 않는다. 모바일 A-M1은 사용자 결정 전 단계 차단이다.
Opus는 포커스와 모바일 경계를 thin으로, Astra는 포커스를 thin·모바일 경계를 strong으로 봤다. 같은 이의 경로 문제도 Opus High / Astra Medium이다. 다수결이나 평균으로 정답을 만들지 않는다. 충분한 이해를 합의 절차에서 제거하는 권고와 접근 철회를 사실 반박으로 취급하는 해석은 원문 요구에 따라 채택하지 않았다.
질문 예산 적용 단위/범위(OQ-4), 실행 판단 대기 기본값(OQ-2), 참여 이의 판정 불일치 절차(OQ-11)는 책임자·재검토 시점과 안전한 미결 상태를 기록했다. 실제 제품 화면·휴대폰 동작·사용성·접근성 적합성은 이번 리뷰로 입증되지 않았다.

## Category verdicts — 원본 스냅샷 판정

| Category | Opus 5.5 | Astra |
|---|---|---|
| Flow coverage | adequate | adequate |
| Token completeness | adequate | strong |
| Component coverage | adequate | adequate |
| State coverage | adequate | strong |
| Visual reference coverage | adequate | strong |
| Bloat & overspecification | adequate | adequate |
| Inheritance discipline | adequate | adequate |
| Shape fit | adequate | strong |

## 추가 관점의 원본 판정

### Opus 5.5 / privacy

최종 PRD의 핵심 경계는 두 spine에 대체로 행동 계약으로 반영되어 있습니다. 비공개 시작과 소급 공개 금지, 이해·입장·결정 동의·실행·고객 수용의 분리, 불확실성의 사실화 금지, 유한 총 예산, 조용한 직접 기여가 여기에 해당합니다. 다만 몇 가지 경계가 비어 있습니다. 관련성이 없다는 이유로 내비게이션과 링크 접근을 막는 규칙은 누락 당사자의 재개방 경로와 충돌합니다. 공유 중단 후 파생물 처리, 이해 정렬 기록과 비공개 세션 메타데이터의 공개 범위, 알림·영향 표시의 수신자별 권한 적용도 명시되지 않았습니다. 이 때문에 하위 구현이 파생 경로로 비공개 내용을 노출할 위험이 남아 있습니다.

- **Private & derived boundaries — adequate:** PRD FR-14–16·NFR-1과 addendum L29–38을 기준으로 EXPERIENCE의 S-03/S-04, private-facilitator, sharing-preview, permission-panel, detail-disclosure, Access denied 상태, 정직성/프라이버시 점검(L290)을 대조했습니다. 질문, 요약, 메타데이터, 정렬(readiness), 검색, 계보, 알림, 내보내기 경로를 확인했습니다. DESIGN의 private-facilitator, sharing-preview, permission-panel 시각 규칙도 함께 보았습니다.
- **Understanding, stance & assent — strong:** PRD §4 용어와 FR-11·12·21·22를 EXPERIENCE Foundation L43, 행동 분리 규칙 L113, alignment-record·consensus-panel, Voice L80–85, KF-1 6–8, KF-2 5–7, A-X1-F2 3–5와 대조했습니다. 이해·입장·결정 동의·공식화·실행·고객 수용의 분리를 확인했습니다. 다수결, 점수, 침묵 승인 같은 규칙이 새로 만들어지지 않았는지도 확인했습니다.
- **Conditional epistemics & corrections — adequate:** PRD FR-5–7·NFR-2와 claim-record, source-record, S-05 입력별 출처 표, KF-3과 실패 경로, OQ-9를 대조했습니다. 검증된 사실·조건부 가정·if 전제·불확실성의 구분, 철회와 접근 상실의 구분, 원기록 보존, 합의에 의한 사실화 금지를 확인했습니다. 파생 출력(요약·답변·알림)으로 조건 상태가 전파되는지도 살폈습니다.
- **Attention & bounded questioning — adequate:** PRD FR-10·17–19·NFR-3·NFR-6을 attention-list, context-summary, detail-disclosure, permission-panel의 개인 알림 범위, Interaction Primitives L160–162, KF-2 3–4, A-X1-F1 2·4, A-X1-F2 2, OQ-4와 대조했습니다. 유한 총 예산의 적용 단위와 기존 답 재사용의 경계를 중점적으로 확인했습니다.
- **Minority contributions & client relay — strong:** PRD §2–3, FR-8, FR-25와 브리프 addendum L11의 조용한 구성원 기여를 기준으로 KF-1 3–5·9, S-11, S-05 오프라인 기록 행, context-summary, DESIGN L193·L270을 대조했습니다. 공개 발언이나 AI 문답이 필수가 아닌 직접 기여 경로, 소수 관점 보존, 고객 진술과 팀 해석의 분리, 무응답 비추정, 고객 수용과 내부 합의의 분리를 확인했습니다.
- **Participation, reopening & execution — adequate:** PRD FR-20·23·24와 그 파일럿 정책 L191, OQ-2를 IA 폐쇄 지도 L71, workspace-nav, impact-review, KF-3 3–6과 실패 경로, OQ-2(UX)와 대조했습니다. 누락 당사자의 발견·이의 경로, 참여 범위 재판단, 중요성·위험·가역성에 따른 부분 실행, 실행 유지와 합의의 분리를 확인했습니다.

### Astra / privacy

현재 UX 계약은 비공개 원문·파생물의 선택적 공유, 이해·입장·결정 동의의 분리, 조건과 불확실성의 보존, 유한한 자동 질문을 구체적인 행동·실패 경로로 연결한다(EXPERIENCE.md 95–113, 192–218, 242–262행). 다만 탐색에서 관련성과 접근 권한을 함께 차단 조건으로 사용하는 문구는 누락 당사자의 참여 범위 이의·재논의 경로와 충돌할 소지가 있어 보완이 필요하다(EXPERIENCE.md 71, 228–229행). A-M1과 운영 설정의 미결 사항은 명시된 차단·보류 경계로 유지되어 있으며, 그 자체를 결함으로 계산하지 않았다.

- **Private & derived boundaries — strong:** _bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md 95–111, 142–152, 193, 242–248, 290행에서 비공개 질문·원문·요약·통찰, 제목과 출처 메타데이터, 이해 정렬 상태·이력, 검색, 계보, 알림 및 외부 전달의 경계를 대조했다. 100행의 “명시적인 공유 선택 없이 원문·파생 내용을 외부 상태로 옮기지 않는다.”와 151행의 “제한 상세는 요약·검색·내보내기로도 노출되지 않는다.”가 핵심 보호 규칙이다. 선택 콘텐츠·수신자 미리보기, 소급 공개 금지, 현재 권한 확인, 외부 사본 회수 비보장을 확인했다.
- **Understanding, stance & assent — strong:** _bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md 43, 80–85, 102–113, 195–201, 211–219, 255–262행에서 이해 확인, 개인 입장, 특정 결정에 대한 명시적 동의, 공식화, 실행 및 고객 수용을 구분하는지 확인했다. 113행의 “UI는 앞 단계를 뒤 단계로 추론하지 않는다.”와 218행의 “개별 주장에 대한 입장 차이만으로 이해 정렬이나 명시적 조건부 합의를 금지하지 않는다.”를 확인했다. 침묵·읽음·문답량·단독 선언의 합의 대체, 사람 점수화 및 사적 이유의 강제 공개는 허용되지 않는다.
- **Conditional epistemics & corrections — strong:** _bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md 43, 97–99, 117–128, 216–218, 226–235, 279행에서 조건 내 검증된 사실, 현재 입증하지 못한 검증 가능한 조건부 가정, 원리상 검증 불가한 if 전제 및 불확실성의 구분을 확인했다. 97행은 “새 근거로 정정·무효화하되 원래 기록을 덮어쓰지 않는다.”고 규정한다. 검토 주체·시점·유효 범위, 원본과 해석의 분리, 근거 철회와 접근 상실의 구별, 필요한 범위의 정정 및 산출물 재검토를 확인했다.
- **Attention & bounded questioning — strong:** _bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md 95, 100, 106–107, 160–162, 210, 242–244, 255, 274행에서 핵심 우선 읽기, 기존 답 활용, 개인별 알림 대상·변화·요청 범위와 묶음 설정, 자동 질문의 총 예산을 확인했다. 162행의 “자식 세션은 예산을 상속하며 증액·재개는 명시 행동과 새 한도가 필요하다.”는 하위 세션을 통한 한도 우회를 막는다. 한도 미설정·소진·무응답은 미해결로 남고, 중요한 이견은 요약이나 알림 설정으로 삭제되지 않는다. 구체적인 예산 수치와 재개 권한은 안전한 사전 설정 항목으로 남아 있다.
- **Minority contributions & client relay — strong:** _bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md 68, 95, 100, 192–199, 201, 255, 278행에서 조용한 구성원의 회의 전·중·후 직접 기여, 선택적 전문가 공유, 사람과 AI의 상호 질문·정정, 소수 관점 보존 및 고객 중계를 확인했다. 192행의 “공개 발언이나 AI 문답은 필수 경로가 아니다.”와 198행의 “내부 합의와 고객 수용은 분리한다.”가 명확하다. 고객 진술·팀 해석·미확인 의도를 구분하며 고객 무응답을 추정으로 채우지 않는다. 고객 수용 방식의 미결은 이 구분을 완화하지 않는다.
- **Participation, reopening & execution — adequate:** _bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md 58–71, 103–105, 226–235, 272행을 최종 PRD FR-20–FR-24와 대조했다. 104행의 “제품 오너와 영향받은 관련 구성원이 중요성·위험·가역성을 함께 판단한다.”와 230행의 “실행 유지 표시를 합의 완료로 처리하지 않는다.”를 확인했다. 영향받은 비가역 실행의 판단 전 정지, 가역 실행의 조건 기록, 과거·새 합의의 분리 및 관련 범위만 재검토하는 규칙은 충분하다. 다만 아직 관련자로 인정되지 않은 당사자가 기존 이의 행동에 도달하는 접근 규칙은 명료하지 않다.

### Opus 5.5 / accessibility

두 spine은 키보드 완전 조작, 가시 포커스, 200% 확대, 색 비의존 상태 표시, reduced-motion, 접근 불가 시 비누설, 오프라인·stale 표시를 노트북 우선 맥락의 하한으로 명시합니다. 다만 오버레이와 패널의 포커스 이동·복귀, 보조기술 안내 목록과 내용 범위, 중간 노트북 폭의 레이아웃 양보 규칙, 모바일 판별 기준과 A-M1 결정 전 임시 동작에는 설계 규칙이 비어 있습니다. 또한 고정 height 토큰이 줄바꿈 규칙과 충돌합니다. A-M1 읽기 전용 경계는 여전히 사용자 결정 대기 상태이며, 이 검토는 이를 승인하지 않습니다.

- **Keyboard & focus — thin:** 다음 항목을 확인했습니다: EXPERIENCE Focus 상태(L148), Interaction Primitives의 Tab/Enter/Space/Escape 규칙(L158), workspace-nav 키보드·라벨 규칙(L93), Accessibility Floor(L166–167), DESIGN 포커스 링·고정 내비 가림 금지·hover 금지(L222, L260), 보조 패널 규칙(L218), 미리보기 무효화 실패 경로(L219). 기본 하한은 명시되어 있으나 오버레이·패널 포커스 관리 규칙이 없습니다.
- **Reading & zoom — adequate:** DESIGN의 타이포 토큰(L27–47), 줄바꿈·메타 규칙(L210–212), 200% 확대·대비 목표(L199, L262), 컴포넌트 frontmatter height 값(L72–78, L172–178), 인접 비교 규칙(L250)을 확인했습니다. EXPERIENCE의 대비 대상 쌍(L138), 미측정 문구(L170), 표·관계 대체 흐름(L167), 원본/추출 나란히 보기(L121)도 대조했습니다. 토큰 산술 외에 렌더링 대비를 측정하지는 않았습니다.
- **Responsive & mobile boundary — thin:** EXPERIENCE 고정 경계(L48–49), Responsive & Platform 표(L174–180), Open Decisions A-M1(L270)을 확인했습니다. DESIGN의 노트북 레이아웃·breakpoint·모바일 제안(L195, L216–220, L274, L281)과 spacing 토큰(L59–62)도 확인했습니다. 화면 폭이 권한이 아니라는 원칙은 일관됩니다. 그러나 모바일 판별 근거와 결정 전 임시 동작, 중간 폭 양보 순서가 없습니다.
- **Touch targets & motion — adequate:** DESIGN control-min 토큰(L58)과 최소 높이 규칙(L222), action/input/context-views/detail-disclosure frontmatter(L85–91, L165–184), 모션 규칙(L264)을 확인했습니다. EXPERIENCE의 터치·모션 하한(L168)도 확인했습니다. 모션은 비필수·reduced-motion 존중이 명시되어 있습니다. 목표 크기는 높이만 규정되어 있습니다.
- **Assistive semantics & announcements — thin:** EXPERIENCE의 보조기술 전달 조항(L148, L166, L169), feedback-message·action-control 규칙(L108–109), Empty·Error·Stale 상태(L147–152), 차단 실패 경로(L201)를 확인했습니다. DESIGN 상태 표식 규칙(L206, L253, L262)도 확인했습니다. 원칙은 있으나 무엇을 어떤 긴급도와 어떤 내용 범위로 안내하는지의 규칙이 없습니다.
- **Error, offline & stale states — adequate:** EXPERIENCE State Patterns(L142–154), feedback-message·input-control 입력 보존(L108, L110), detail-disclosure 권한 재확인(L111), KF 실패 경로(L201, L219, L235)를 확인했습니다. PRD FR-16(L154)·NFR-1(L219)과도 대조했습니다. 오류·오프라인·stale의 비완료 표시는 강합니다. 오프라인 캐시의 권한 최신성 규칙은 비어 있습니다.
- **Permissions & assistive privacy — adequate:** EXPERIENCE 폐쇄 지도 접근 불가 규칙(L71), Access denied(L151), permission-panel·detail-disclosure(L106, L111), 보조기술 비공개 조항(L169), input-control 공개 범위(L110)를 확인했습니다. DESIGN private-facilitator·permission-panel(L245, L251), 폭과 권한 분리(L195)도 확인했습니다. PRD FR-14–16, NFR-1과 대조했습니다. 시각 경로의 비누설은 명확합니다. 보조기술 채널과 좁은 폭에서의 비공개 표식 지속성은 명시되지 않았습니다.

### Astra / accessibility

현재 계약은 확대·좁은 노트북에서 전체 허용 행동을 유지하고, 색상 외 상태 표식과 오류·오프라인·오래된 버전의 안전 경계를 명시한다(EXPERIENCE.md 149–152, 169, 179행). 다만 오버레이의 포커스 복원, 확대 시 고정 높이 처리, 터치 목표의 가로 범위, 보조기술 알림의 전달 방식은 하위 설계자가 추가로 결정해야 하며, 대비 계산의 완료 여부도 두 문서에서 다르게 서술된다. A-M1은 사용자 결정 전 단계 차단 항목으로 적절히 보존되어 있으므로 모바일 읽기 전용을 승인하거나 그 미결 상태 자체를 결함으로 계산하지 않았다.

- **Keyboard & focus — thin:** _bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md 148, 158–159, 166–167행의 읽기 순서, 키보드 조작, 상세 닫기와 접힌 탐색을 검토했다. “Tab/Shift+Tab은 읽기 순서”와 “Escape는 비파괴적 표면/상세 닫기에만 사용한다”는 규칙은 있지만, 오버레이 진입·종료·무효화에 따른 포커스 목적지는 정해져 있지 않다.
- **Reading & zoom — adequate:** _bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/DESIGN.md 14–47, 72–91, 165–178, 199–212, 242–244, 260–262행을 검토했다. 본문·메타 역할, “부차 텍스트도 대비 목표를 낮추지 않는다”, “상태는 형태와 명칭을 같이 제공한다”는 규칙을 확인했다. ink-primary/ink-secondary와 두 표면, on-primary와 primary, 상태색과 표면, control-border/focus-ring과 인접 표면의 지정 조합 및 문서에 기록된 불투명 토큰 계산 결과를 검토했으며 렌더링 대비를 측정하지 않았다. 고정 height 토큰과 확대·줄바꿈 규칙 사이에는 해석 충돌이 남는다.
- **Responsive & mobile boundary — strong:** _bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md 48–49, 174–180, 270행과 DESIGN.md 218–222, 281행을 검토했다. “화면 폭은 인증/인가가 아니다”와 “사용자 확인 전 정책 확정/구현 금지”가 명시되어 있다. 좁은 노트북·확대 시 전체 허용 행동을 유지하는 계약과 A-M1의 안전한 보류를 평가한 것이며, 실제 모바일 행동 범위나 읽기 전용 정책을 승인한 판정은 아니다.
- **Touch targets & motion — adequate:** _bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/DESIGN.md 58, 222, 260, 264행과 EXPERIENCE.md 168행을 검토했다. 터치/포인터 목표의 최소 높이와 hover 전용 행동 금지, “장식적 전환·자동 재생·깜박임을 사용하지 않는다”, “시스템의 reduced-motion 설정을 존중”한다는 규칙이 있다. 목표 영역의 가로 크기와 인접 목표 간 구분 규칙은 구체화되지 않았다.
- **Assistive semantics & announcements — adequate:** _bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md 93–111, 148, 164–170행을 검토했다. “의미 있는 제목·랜드마크·입력 라벨”과 “상태 변경의 보조기술 전달”, 상태·결정 버전 제공은 명시되어 있다. 그러나 비동기 결과·차단 오류·관련 변경을 언제 어떤 우선순위로 알리고 읽기 중단을 어떻게 방지할지는 정해져 있지 않다.
- **Error, offline & stale states — strong:** _bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md 108–110, 142–154, 219–220, 235행을 검토했다. “실패한 서버 작업을 저장/공식화/공유 완료로 표시하지 않는다”, “마지막 성공 동기화 버전과 시점”, “오래된 상태에서 공식화/게시/전달은 중단”이라는 계약이 있다. 입력 보존 여부, 재연결 시 차이 검토, 접근 거부와 빈 상태의 구별도 문서 수준에서 확인했다.
- **Permissions & assistive privacy — strong:** _bmad-output/initiative-ideapot-shared-context/prd-ideapot-shared-context/prd-ideapot-shared-context.md 143–154, 219행과 _bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md 100–111, 142, 151, 169행을 대조했다. “무권한 상세는 이름·제목 없이 차단한다”와 “보조기술에는 상태와 결정 버전을 분명히 제공하고 비공개 콘텐츠는 숨긴다”가 명시되어 있다. 현재 권한, 파생 정보, 접근 불가 안내 및 보조기술 노출 경계가 문서상 연결되어 있으며 실제 접근성 트리나 알림 채널의 비노출을 검증한 것은 아니다.

## Findings by severity

### Critical (0)

원본 리뷰에서 보고된 항목 없음. 실제 구현에 결함이 없다는 입증은 아니다.

### High (5)

#### [privacy-opus55/F1] 권한이 있어도 '관련성'이 없으면 사안을 숨기고 링크 접근을 차단해, 누락 당사자가 스스로 영향을 발견하고 이의를 제기할 수 없음

- **Category:** Participation, reopening & execution
- **Evidence:** IA 폐쇄 지도는 관련성과 권한을 같은 조건으로 묶습니다. 그래서 관련성이 없으면 내비게이션에서 숨길 뿐 아니라 이미 도달한 링크도 접근 불가로 처리합니다. 반면 workspace-nav와 PRD는 숨김 기준을 권한으로 두고, 제외된 당사자가 직접 이의를 제기하는 경로를 요구합니다. 관련성 판정에서 빠진 사람이 바로 PRD가 말하는 누락 당사자입니다.
- **Risk:** 하위 구현이 관련성 표시를 접근 제어로 사용하게 됩니다. 그러면 시스템이나 제품 오너의 관련성 판단에서 빠진 영향 당사자는 사안을 찾을 수도, 열 수도 없습니다. FR-20·23의 재개방이 시스템이 이미 아는 사람에게만 가능해지고, 포용적 재합의가 사실상 무력화됩니다.
- **Original fix:** L71의 숨김·접근 불가 조건을 '권한 없음'으로 한정해야 합니다. 권한은 있으나 관련성으로 지정되지 않은 구성원에게는 사안이 덜 두드러지더라도 탐색과 열람이 가능해야 하고, S-09에서 영향 이의를 제기하는 진입점을 유지한다고 명시합니다. 관련성은 알림·질문 대상과 참여 범위에만 쓰고 접근 권한으로 쓰지 않는다는 문장을 덧붙입니다.
- **Parent disposition — applied:** 관련성은 알림/질문/참여 대상이며 인가가 아니다. 권한 있는 누락 당사자의 S-09 이의 경로를 유지했다.
- **Flags:** user decision=False; known open=False; inference=False
- **Original source spans:**
  - `_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md:L71–L71`
    > 관련성/권한이 없으면 탐색 내비게이션에는 숨기고, 이미 도달한 링크는 비공개 이름·제목을 노출하지 않는 안전한 접근 불가 결과를 낸다.
  - `_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md:L93–L93`
    > 사용자가 권한 있는 공간과 사안만 목적·현재 위치와 함께 탐색한다.
  - `_bmad-output/initiative-ideapot-shared-context/prd-ideapot-shared-context/prd-ideapot-shared-context.md:L174–L174`
    > 제외된 당사자가 영향을 설명하며 이의를 제기하면 범위와 근거를 재검토한다.
  - `_bmad-output/initiative-ideapot-shared-context/prd-ideapot-shared-context/prd-ideapot-shared-context.md:L185–L185`
    > 빠진 당사자는 이의를 제기하고 새 합의에 참여할 수 있다.

#### [privacy-opus55/F2] 공유 중단(철회) 행동과 그 결과가 파생 요약·공식 내용·산출물에 미치는 영향이 UX 계약에 없음

- **Category:** Private & derived boundaries
- **Evidence:** PRD FR-16은 공유 중단 후 새 조회·생성·전달에 변경된 권한을 적용하라고 확정합니다. 그러나 EXPERIENCE에는 권한 확대의 비소급과 외부 사본 회수 비보장만 있습니다. 전문가가 이미 공유한 원문·요약·통찰의 공유를 중단하는 행동, 그리고 그 내용에 의존하는 공유 요약·합의·산출물이 어떻게 표시되고 재검토되는지는 정의되어 있지 않습니다. OQ-7은 보존·삭제·외부 전달 후 통지의 운영 정책이므로 이 확정 요구를 대신하지 못합니다.
- **Risk:** 구현자가 공유 철회를 만들지 않거나, 만들더라도 철회한 내용이 이미 반영된 공유 요약·검색 답변·산출물 초안에 계속 남을 수 있습니다. 전문가는 공유 선택을 되돌릴 수 없고, 의존하는 합의는 사라진 근거를 계속 인용할 수 있습니다(FR-3 위반 가능).
- **Original fix:** S-04/permission-panel에 공유 중단 행동을 추가합니다. 중단 이후의 조회·검색·생성·전달에는 변경된 권한을 적용하고, 그 내용에 의존하는 공유 요약·공식 내용·산출물은 근거 철회와 같은 방식으로 S-09 영향 재검토에 연결한다고 명시합니다. 외부 사본은 회수를 약속하지 않는 기존 문구를 유지하고, 보존·삭제의 구체 운영은 OQ-7에 그대로 둡니다.
- **Parent disposition — applied-qualified:** S-04 공유 변경/중단과 파생 접근/검토 영향을 명시했다. 접근 철회를 사실 반박/합의 삭제로 자동 처리하는 해석은 거부했다. 외부 사본 회수는 보장하지 않는다.
- **Flags:** user decision=False; known open=False; inference=False
- **Original source spans:**
  - `_bmad-output/initiative-ideapot-shared-context/prd-ideapot-shared-context/prd-ideapot-shared-context.md:L154–L154`
    > 공유 중단 후 새 조회·생성·전달에 변경된 권한을 적용한다. 이미 외부로 전달된 자료의 회수를 보장하지 않는다.
  - `_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md:L101–L101`
    > 이미 전달한 사본 회수는 보장하지 않는다.
  - `_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md:L106–L106`
    > 권한 확대는 과거 비공개 원문·파생물·검색·입장/정렬 이력을 소급 공개하지 않는다.

#### [privacy-opus55/F3] 이해 정렬 기록(검토한 핵심 질문·확인 이유)과 개인별 정렬 상태의 기본 공개 범위가 정의되지 않음

- **Category:** Private & derived boundaries
- **Evidence:** PRD상 정렬 표시는 검토한 핵심 질문과 확인 이유에 연결되며, 이 질문과 답은 주로 비공개 전문가–AI 대화에서 나옵니다. 파일럿 기본값은 대화와 그 파생물을 비공개로 시작하는 것입니다. EXPERIENCE는 입장과 이력에 대해서만 '별도 표시·권한 통제'를 명시합니다. 정렬 기록 자체, 그리고 consensus-panel 등에서 다른 구성원에게 정렬 상태가 보이는지는 정하지 않았습니다.
- **Risk:** 구현자가 합의 화면에 구성원별 정렬 상태와 그 근거 질문·답을 붙일 수 있습니다. 그러면 비공개 문답이 파생 경로로 노출되고, 정렬 여부가 사람별 준비도 지표가 되어 동의 압박이나 사실상의 평가로 작동할 수 있습니다(PRD §7, DESIGN L193의 인물 평가 금지와 충돌).
- **Original fix:** alignment-record에 다음 규칙을 추가합니다. 정렬 기록(핵심 질문, 답, 확인 이유)은 FR-15 기본값에 따라 비공개로 시작하는 파생물이고, 다른 구성원에게는 본인이 S-04로 선택해 공유한 범위만 보입니다. consensus-panel은 정렬 상태를 동의의 전제 조건이나 사람별 준비도 표시로 쓰지 않습니다.
- **Parent disposition — applied-qualified:** 비공개 문답의 이해 기록·개인 상태도 같은 공유 경계를 따르게 했다. 충분한 이해를 합의 전제에서 제거하라는 권고는 사용자 의도와 FR-11/20/21에 반하므로 거부했다. 정렬과 동의는 독립 확인한다.
- **Flags:** user decision=False; known open=False; inference=False
- **Original source spans:**
  - `_bmad-output/initiative-ideapot-shared-context/prd-ideapot-shared-context/prd-ideapot-shared-context.md:L131–L131`
    > 표시에는 사안·맥락 범위·버전·검토한 핵심 질문과 확인 이유가 연결된다.
  - `_bmad-output/initiative-ideapot-shared-context/prd-ideapot-shared-context/prd-ideapot-shared-context.md:L150–L150`
    > 전문가–AI 대화와 파생 요약·통찰은 비공개로 시작한다.
  - `_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md:L102–L102`
    > 입장과 이력은 별도로 표시·권한 통제한다.
  - `_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md:L103–L103`
    > 먼저 결정 문구·버전·조건·불확실성·관련 구성원/참여 이유와 각 명시 입장을 보여준다.

#### [accessibility-opus55/F1] 패널·오버레이·무효화 시 포커스 진입, 유지, 복귀 규칙 부재

- **Category:** Keyboard & focus
- **Evidence:** 계약은 포커스가 모달에 '갇히지 않는다'와 Escape로 비파괴적 표면을 닫는다는 점만 정합니다. 다음은 정의되어 있지 않습니다: 보조 대화 패널, sharing-preview, 공식화 미리보기, 접힌 내비가 열릴 때의 초기 포커스, 모달 여부와 열린 동안의 포커스 범위, 닫을 때 호출 컨트롤로의 복귀, 미리보기 무효화나 상세 권한 재확인 실패로 포커스된 내용이 사라질 때의 이동 대상. 편집 중인 sharing-preview에서 Escape가 선택을 보존하는지도 불명확합니다.
- **Risk:** 키보드·스크린리더 사용자는 공유·공식화 미리보기에서 위치를 잃을 수 있습니다. 미리보기가 무효화된 사실을 놓치고 문서 처음으로 튕겨 회의 중 흐름이 끊길 수 있습니다. 구현마다 서로 다른 포커스 처리를 임의로 선택하게 됩니다.
- **Original fix:** Interaction Primitives에 다음 규칙을 추가합니다: 각 패널·미리보기·접힌 내비의 모달/비모달 구분, 열 때 제목 또는 첫 의미 요소로의 초기 포커스, 모달인 동안 포커스 범위 유지와 Escape 탈출, 닫을 때 호출 컨트롤로의 복귀, 대상이 사라지면 해당 상태를 설명하는 feedback-message로의 이동. sharing-preview의 Escape는 편집 내용을 버리지 않는 취소로 정의합니다.
- **Parent disposition — applied:** 모달/비모달·진입·복귀·무효화/권한 상실 대체 포커스와 Escape의 비파괴적 처리를 명시했다.
- **Flags:** user decision=False; known open=False; inference=False
- **Original source spans:**
  - `_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md:L148–L148`
    > 포커스가 모달·숨은 상세에 갇히거나 호버에만 동작하지 않는다.
  - `_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md:L158–L158`
    > Escape는 비파괴적 표면/상세 닫기에만 사용한다.
  - `_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/DESIGN.md:L218–L218`
    > 맥락을 읽는 중 보조 대화가 열릴 때에만 `{spacing.assistant-width}` 패널을 더해 핵심 콘텐츠를 밀어내거나 가리지 않는다.
  - `_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md:L219–L219`
    > 공식화 중 관련 맥락이 바뀌면 S-08 미리보기를 무효화하고

#### [accessibility-opus55/F2] '모바일' 판별 근거와 A-M1 결정 전 임시 동작이 정의되지 않음

- **Category:** Responsive & mobile boundary
- **Evidence:** 폭과 확대율은 권한이 아니며 좁은 폭에도 전체 허용 행동을 유지한다고 합니다. 동시에 DESIGN은 모바일에 게시·공식화 등을 부여하지 않는다고 하고, EXPERIENCE는 사용자 확인 전 모바일 정책 구현을 금지합니다. 그러나 폭이 아니라면 무엇으로 '모바일'을 구분하는지가 없습니다. A-M1 결정 전 휴대폰 브라우저로 웹 공간에 접근할 때 전체 워크플로를 받는지, 쓰기가 막히는지도 정해져 있지 않습니다. A-M1 자체는 알려진 미결이지만, 판별 근거와 임시 경계는 A-M1 질문(L270)에 포함되어 있지 않습니다.
- **Risk:** 구현자가 폭 기반 감지로 모바일 제한을 적용하면 확대한 노트북 사용자의 공식화·공유 행동이 사라집니다(L49 위반). 반대로 판별이 없으면 결정 전 휴대폰에서 쓰기가 가능해집니다. 어느 쪽이든 미승인 정책이 사실상 확정됩니다.
- **Original fix:** A-M1 결정 항목에 '모바일 판별 근거'와 '결정 전 휴대폰 접근 시 임시 동작'을 함께 묻는 하위 항목을 추가합니다. 결정 전까지 폭 기반 판별을 금지한다는 기존 원칙을 재확인합니다. 읽기 전용을 승인된 것으로 서술하지 않습니다.
- **Parent disposition — pending-user:** A-M1에 허용 행동·적용 기준·결정 전 접근 경계를 포함했다. 폭 기반 인가와 승인 전 구현은 금지다. 구현되지 않은 계약의 실제 휴대폰 동작을 관찰한 결함으로 처리하지 않는다.
- **Flags:** user decision=True; known open=True; inference=False
- **Original source spans:**
  - `_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md:L49–L49`
    > 화면 폭이나 확대율은 권한이 아니며 노트북의 전체 워크플로를 숨기지 않는다.
  - `_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md:L180–L180`
    > 사용자 확인 전 정책 확정/구현 금지.
  - `_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/DESIGN.md:L220–L220`
    > 이 문서는 게시·공식화·대량 편집·가져오기·생성·자동 정렬 권한을 모바일에 부여하지 않는다.
  - `_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md:L270–L270`
    > 모바일 읽기 전용 범위 사용자 확인; 구현 범위 확정 전

### Medium (30)

#### [rubric-opus55/F1] UJ-1의 '전문가 초대' 단계가 KF-1과 어떤 표면 행동에도 없음

- **Category:** Flow coverage
- **Evidence:** PRD UJ-1 1단계는 민서가 자료를 넣고 전문가를 초대한다고 명시합니다. KF-1 1단계는 사안 열기와 자료 등록만 다루고 초대·구성원 추가는 생략합니다. S-12는 '구성원·관련성'을 나열할 뿐 추가·초대 행동, 권한 확인, 결과 상태를 정의하지 않습니다. FR-1도 관련 구성원의 갱신을 요구합니다.
- **Risk:** 스토리 작성자가 UJ-1의 출발점인 구성원 초대·추가를 어느 표면과 컴포넌트에서, 어떤 권한 확인 아래 구현할지 알 수 없습니다. 그 결과 임의 설계를 하거나 해당 단계를 누락하게 됩니다.
- **Original fix:** KF-1 1단계에 기존 표면(S-12 또는 S-02)과 permission-panel을 이용한 구성원 초대·추가 단계를 추가하고, 실패·권한 부족 경로를 함께 적습니다. 초대 권한의 실제 배정은 OQ-1 경계를 따르며 새 역할을 만들지 않습니다.
- **Parent disposition — applied:** 기존 S-12/KF-1/A-X1-F1에 실제 권한 기반 초대와 미완료 경로를 연결했다.
- **Flags:** user decision=False; known open=False; inference=False
- **Original source spans:**
  - `_bmad-output/initiative-ideapot-shared-context/prd-ideapot-shared-context/prd-ideapot-shared-context.md:L37–L37`
    > 민서는 공유 작업 공간에 자료와 고객에게 들은 내용을 출처와 함께 넣고 전문가를 초대한다.
  - `_bmad-output/initiative-ideapot-shared-context/prd-ideapot-shared-context/prd-ideapot-shared-context.md:L86–L86`
    > 구성원은 공유 작업 공간에서 사안의 목적·요구·제약·불변 조건·원하는 산출물·제품 오너·관련 구성원을 확인하고 갱신할 수 있다.
  - `_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md:L190–L190`
    > 민서는 S-01에서 별도 고객 프로젝트/사안을 열고 목적·원하는 산출물·현재 참여 범위를 확인한다.
  - `_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md:L69–L69`
    > 실제 권한/기본 공유, 구성원·관련성, 권한 부여된 알림·묶음, 명시적 유한 자동화 예산

#### [rubric-opus55/F3] 고정 'height' 토큰이 다필드 헤더·다행 입력과 확대 시 줄바꿈 규칙에 충돌

- **Category:** Token completeness
- **Evidence:** context-header는 32px 높이, 16px 패딩, 24px 제목 타이포그래피로 지정돼 있습니다. 그런데 EXPERIENCE는 이 헤더에 사안명·목적·버전·뷰·관련성 범위를 함께 표시하도록 요구합니다. input-control도 다행 텍스트(질문·답변·결정 문구)인데 같은 고정 높이 키를 씁니다. 본문 산문은 이 값을 '최소 높이'로 설명하므로 키 의미(고정 대 최소)가 불일치합니다. DESIGN은 확대 시 잘리지 않고 줄바꿈한다고 규정합니다.
- **Risk:** 코드가 spine 토큰을 그대로 옮기면 헤더와 입력이 고정 높이로 잘려 버전·상태 표시가 사라질 수 있습니다. 이는 200% 확대 계약과 정면으로 충돌합니다.
- **Original fix:** 해당 키를 최소 높이 의미로 명시(예: minHeight)하거나 context-header의 고정 height를 제거합니다. 산문에 최소값이라고 한 번 정의합니다. 값 자체는 A-V1 제안 지위를 유지합니다.
- **Parent disposition — applied:** 고정 height를 minHeight로 바꾸고 패딩 포함 최소 외곽/내용 증가 규칙을 명시했다.
- **Flags:** user decision=False; known open=False; inference=False
- **Original source spans:**
  - `_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/DESIGN.md:L75–L78`
    > height: "{spacing.6}"
  - `_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/DESIGN.md:L57–L57`
    > '6': 32px
  - `_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/DESIGN.md:L178–L178`
    > height: "{spacing.control-min}"
  - `_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/DESIGN.md:L212–L212`
    > 모든 본문 및 상태 글은 확대 시 잘리지 않고 줄바꿈된다.
  - `_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/DESIGN.md:L254–L254`
    > 최소 높이 `{spacing.control-min}`을 사용한다
  - `_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md:L94–L94`
    > 사안명, 목적, 버전/최신 여부, 뷰(탐색/공식), 관련성 범위를 표시한다.
  - `_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md:L110–L110`
    > 질문·답변·근거·이의·결정 문구 입력

#### [rubric-opus55/F4] 보조 패널 추가 시 레이아웃 규칙이 자기모순이며 중간 폭 동작이 미정의, 두 spine의 배치 진술도 불일치

- **Category:** Token completeness
- **Evidence:** DESIGN은 360px 보조 패널을 '더하면서' 핵심 콘텐츠를 밀어내지도 가리지도 않는다고 합니다. 그러나 두 조건을 동시에 만족하는 방식이 정의되지 않았습니다. 단계 전환 기준은 compact 하나뿐이어서, 내비게이션·보조 패널·읽기 폭의 합보다 좁고 compact보다는 넓은 구간의 동작이 없습니다. 한편 EXPERIENCE는 물리적 열 배치를 지정하지 않는다고 하면서 같은 문서에서 '좌측 전역 내비게이션'을 지정합니다.
- **Risk:** 노트북 회의 중 S-03을 열 때 구현자마다 오버레이, 축소, 재배치 중 임의로 선택하게 됩니다. 그 결과 '가리지 않음' 계약 위반이나 비일관 동작이 생깁니다.
- **Original fix:** 보조 패널을 열 때 공간이 부족하면 무엇을 먼저 접는지(예: 내비게이션 접힘 후 패널을 흐름에 쌓음)를 A-V1 제안으로 명시합니다. 수치는 새로 만들지 않습니다. EXPERIENCE의 배치 진술은 'DESIGN의 A-V1 배치 제안을 따른다'로 정리합니다.
- **Parent disposition — applied-qualified:** A-V1 공간 부족 시 내비 접힘→패널 적층을 명시하고 두 spine 배치 참조를 정렬했다. reading-max는 최대값이므로 1560px가 필수 최소 폭이라는 해석은 채택하지 않았다.
- **Flags:** user decision=False; known open=False; inference=False
- **Original source spans:**
  - `_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/DESIGN.md:L218–L218`
    > 맥락을 읽는 중 보조 대화가 열릴 때에만 `{spacing.assistant-width}` 패널을 더해 핵심 콘텐츠를 밀어내거나 가리지 않는다.
  - `_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/DESIGN.md:L218–L218`
    > 창 폭이 `{spacing.breakpoint-compact}` 미만이면 고정 폭을 제거하고 패널을 문서 흐름에 쌓는다.
  - `_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md:L178–L178`
    > 이는 구체적인 물리적 열 배치를 지정하지 않는다.
  - `_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md:L54–L54`
    > 좌측 전역 내비게이션은 공간/사안 전환과 현재 위치만 제공하고

#### [rubric-opus55/F6] DESIGN 컴포넌트 명세에 상태별 외형(변형·선택·비활성/제출 중·오프라인/낡음)이 토큰으로 정의되지 않음

- **Category:** Component coverage
- **Evidence:** feedback-message의 토큰은 단일 중립 조합뿐이고, 성공·오류·경고 색이 테두리·아이콘·텍스트 중 어디에 쓰이는지 정해져 있지 않습니다. action-control의 위험·대체 행동, 제출 중 중복 실행 방지 상태, workspace-nav의 '선명한 선택 배경'도 어떤 토큰인지 없습니다. EXPERIENCE가 요구하는 '오프라인/최신 아님' 등 상태 표시에도 대응하는 시각 명세가 없습니다. spec은 컴포넌트별 state appearance를 요구합니다.
- **Risk:** 구현자가 상태 변형의 색·경계·비활성 표현을 임의로 정하게 되어 색 단독 표시나 대비 미달 조합이 생길 수 있습니다. 화면마다 상태 표식이 달라질 수도 있습니다.
- **Original fix:** 기존 토큰만 참조하는 변형 키(feedback-message의 success/error/warning, action-control의 secondary/danger/pending, nav의 selected)를 추가합니다. 비활성 색처럼 기존 토큰으로 표현할 수 없는 값은 새로 만들지 말고 A-V1 검토 항목으로 표시합니다.
- **Parent disposition — applied:** 기존 토큰으로 선택·상태·대체/위험/차단·포커스 변형을 명시했다. 진행/차단은 문구·형태로 표시하고 불투명 대비를 유지한다.
- **Flags:** user decision=False; known open=False; inference=False
- **Original source spans:**
  - `_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/DESIGN.md:L159–L164`
    > feedback-message:
  - `_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/DESIGN.md:L253–L253`
    > 성공·오류·경고 메시지는 `{colors.success}`, `{colors.error}`, `{colors.warning}`와 상태 문구 및 모양 표식을 함께 쓴다.
  - `_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/DESIGN.md:L254–L254`
    > 위험/대체 행동은 시각 위계를 낮추되 라벨을 분명히 하고 색상만으로 구분하지 않는다.
  - `_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/DESIGN.md:L238–L238`
    > 현재 위치는 굵기와 선명한 선택 배경으로 표시하고
  - `_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md:L109–L109`
    > 제출 중 중복 실행을 막고 취소 가능성과 커밋 완료를 구분한다.
  - `.agents/skills/bmad-ux/references/design-md-spec.md:L29–L29`
    > Per-component visual specs: anatomy, color usage, sizing, state appearance.

#### [rubric-opus55/F7] '전역 검색'이 유지 대상으로 참조되지만 어떤 표면·컴포넌트·상태에도 정의되지 않음

- **Category:** Component coverage
- **Evidence:** Responsive 계약은 좁은 노트북에서도 전역 검색을 유지하라고 요구합니다. 그런데 폐쇄 지도는 S-01..S-12만 표면으로 인정하고, 19개 컴포넌트 중 검색을 담당하는 것은 없습니다. PRD는 검색 답변과 검색에 접근 경계를 적용하도록 요구하므로, 검색 결과의 빈 상태와 권한 필터 상태가 필요합니다.
- **Risk:** 스토리 작성자가 검색 진입점과 결과 표시 위치를 정할 수 없습니다. 무권한 항목이 결과 건수나 빈 결과 구분을 통해 존재를 누설하지 않도록 하는 상태 규칙도 없습니다.
- **Original fix:** 검색을 기존 컴포넌트(workspace-nav 등)와 표면 규칙에 귀속시키고, 검색의 빈 결과·권한 필터 상태를 State Patterns에 추가합니다. 검색이 독립 기능으로 의도되지 않았다면 '전역 검색' 문구를 기존 행동 용어로 교체합니다.
- **Parent disposition — applied-qualified:** 독립 전역 검색은 확정 제품 범위가 아니라 UX가 추가한 미연결 약속이었다. 새 검색 기능을 만들지 않고 사안 이동으로 수정했다. 기존 질의/검색 권한 규칙은 유지한다.
- **Flags:** user decision=False; known open=False; inference=False
- **Original source spans:**
  - `_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md:L179–L179`
    > 내비게이션·부차 상세를 접거나 순차화해도 전역 검색/사안 이동과 해당 사용자의 전체 허용 행동은 유지한다.
  - `_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md:L71–L71`
    > 유일한 논리 표면은 S-01..S-12(12개)다.
  - `_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md:L89–L89`
    > 아래 19개가 유일한 명명 컴포넌트다.
  - `_bmad-output/initiative-ideapot-shared-context/prd-ideapot-shared-context/prd-ideapot-shared-context.md:L153–L153`
    > 비공개 원문뿐 아니라 요약·통찰·검색 답변·입장 이력·참조와 외부 에이전트 전달에도 공개·접근 경계를 적용한다.
  - `_bmad-output/initiative-ideapot-shared-context/prd-ideapot-shared-context/prd-ideapot-shared-context.md:L219–L219`
    > 조회·검색·생성·내보내기에 현재 권한을 적용한다.

#### [rubric-opus55/F8] Offline 상태가 캐시 열람·로컬 임시 입력을 함의하지만 권한 변경·비공개 내용과의 관계가 미정의

- **Category:** State coverage
- **Evidence:** Offline 행은 마지막 동기화 버전의 '검토 가능'과 로컬 임시 입력을 전제합니다. 반면 PRD FR-16은 공유 중단 후 새 조회에 변경된 권한을 적용하도록 요구합니다. 오프라인 중 열람되는 캐시가 이미 철회된 권한의 내용을 보일 수 있는지, 비공개 S-03 초안이 기기에 남는지는 정의되지 않았습니다. 또한 PRD는 오프라인 열람 자체를 범위로 명시하지 않습니다.
- **Risk:** 아키텍처가 오프라인 캐시를 설계할 때 철회된 권한의 내용이나 비공개 파생물이 기기에서 계속 보이는 경로가 생길 수 있습니다. 또는 PRD에 없는 오프라인 열람 기능을 범위로 오인할 수 있습니다.
- **Original fix:** Offline 행을 '연결 끊김 시 이미 표시된 내용의 낡음 표시'로 한정할지, 캐시 열람을 허용할지 명시합니다. 허용한다면 재연결 시 권한 재확인 후 표시하고 로컬 비공개 초안의 보존은 OQ-7과 아키텍처 결정에 맡긴다고 적습니다.
- **Parent disposition — applied:** 오프라인을 연결 끊김/이미 표시된 상태 안내로 한정하고 새 보호 상세·지속 캐시 약속을 제거했다. 재연결은 권한/버전 확인 우선, 보존은 OQ-7이다.
- **Flags:** user decision=False; known open=False; inference=True
- **Original source spans:**
  - `_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md:L150–L150`
    > 마지막 성공 동기화 버전과 시점을 “오프라인/최신 아님”으로 표시한다. 검토는 가능하되 쓰기·동의·게시를 서버 확인 없이 공식 상태로 만들지 않는다.
  - `_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md:L150–L150`
    > 로컬 임시 입력은 저장 여부를 명확히 알리고 재연결 시 차이를 검토한다.
  - `_bmad-output/initiative-ideapot-shared-context/prd-ideapot-shared-context/prd-ideapot-shared-context.md:L154–L154`
    > 공유 중단 후 새 조회·생성·전달에 변경된 권한을 적용한다.
  - `_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md:L277–L277`
    > 보존·삭제·외부 전달 후 갱신 알림: 사용자; 실제 팀 자료/외부 전달 전

#### [rubric-opus55/F9] A-M1 제안의 금지 행동 목록이 세 곳에서 서로 다르고, '자동 정렬'은 미정의이며, 모바일 판별 기준이 없음

- **Category:** Inheritance discipline
- **Evidence:** EXPERIENCE 고정 경계 목록에는 '발행·…·일괄 편집'이 있습니다. Responsive 표에는 '공유·합의'가 추가돼 있고, DESIGN에는 '게시·대량 편집'만 있습니다. 따라서 모바일에서 입장·동의 표명이나 공유가 막히는지가 문서마다 다릅니다. '자동 정렬'은 PRD 용어(이해 정렬)와 연결되지 않습니다. 또 화면 폭은 인가가 아니라고 하면서 compact breakpoint 외에는 모바일 판별 근거가 없습니다. A-M1이 미결이라는 점 자체는 결함이 아닙니다.
- **Risk:** 사용자가 A-M1을 승인하거나 수정할 때 어느 문구를 기준으로 판단하는지 불분명합니다. 승인 후에도 사본들이 어긋나 S-04·S-07·S-08의 모바일 동작이 구현자마다 달라집니다.
- **Original fix:** Open Decisions의 A-M1 행에 하나의 정본 제안 문구(금지 행동, '자동 정렬'의 PRD 용어 대응, 모바일 판별 기준을 결정 항목으로 포함)를 두고, 나머지 위치는 이를 참조만 하게 합니다. 경계 자체는 계속 사용자 결정으로 남깁니다.
- **Parent disposition — applied-pending-user:** A-M1 제안은 EXPERIENCE Open Decisions 한 곳으로 통합하고 자동 정렬을 이해 정렬 확인/갱신으로 명료화했다. 허용 행동·적용 기준은 사용자 미결이다.
- **Flags:** user decision=False; known open=True; inference=False
- **Original source spans:**
  - `_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md:L48–L48`
    > 모바일에서 발행·공식화·일괄 편집·가져오기·생성·자동 정렬은 하지 않는다.
  - `_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md:L180–L180`
    > 생성·가져오기·공유·합의·공식화·일괄 변경·자동 정렬을 허용하지 않는 것으로 제안한다.
  - `_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/DESIGN.md:L281–L281`
    > 게시, 공식화, 대량 편집, 가져오기, 생성 또는 자동 정렬을 허용하지 않는다.
  - `_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md:L174–L174`
    > 화면 폭은 인증/인가가 아니다.

#### [privacy-opus55/F4] 비공개 세션의 메타데이터(존재·시점·주제·예산 소진·미해결 상태)가 파생 정보로 분류되지 않음

- **Category:** Private & derived boundaries
- **Evidence:** KF-2는 자동 질문 예산의 잔여·소진을 S-12 설정 화면에서도 확인한다고 하고, permission-panel은 사용자·파생물·수신자별 권한과 실제 효과를 보여준다고 합니다. 그러나 누가 이 정보를 보며, 타인의 비공개 세션이 존재한다는 사실이나 그 시점·소비량이 노출되지 않는지는 정의되어 있지 않습니다. PRD는 제목·추론을 통한 노출도 금지합니다.
- **Risk:** 설정 권한자나 동료가 예산 소비 기록, 세션 목록, 파생물 권한 표를 통해 특정 구성원이 언제 어떤 사안을 비공개로 탐구했는지 추론할 수 있습니다. 이는 사적 추론 감시(addendum L38에서 배제)에 가까운 효과를 낳습니다.
- **Original fix:** 비공개 세션의 존재·주제·시점·개인별 소비량·미해결 상태도 비공개 파생물로 취급한다고 명시합니다. S-12는 정책 값과 설정 상태만, permission-panel은 사용자 본인이 볼 권한이 있는 파생물만 보여주도록 한정합니다.
- **Parent disposition — applied:** 개인 세션 메타데이터 경계를 명시하고 S-12 정책/설정과 S-03 세션 잔여를 분리했다.
- **Flags:** user decision=False; known open=False; inference=True
- **Original source spans:**
  - `_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md:L210–L210`
    > 자동 질문의 총 예산과 잔여/소진은 S-03 및 권한 설정 S-12에서 확인된다.
  - `_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md:L106–L106`
    > 현재 사용자·자료·파생물·수신자별 권한과 실제 효과를 보여준다.
  - `_bmad-output/initiative-ideapot-shared-context/prd-ideapot-shared-context/prd-ideapot-shared-context.md:L154–L154`
    > 원문을 숨긴 채 요약·인용·제목·추론으로 비공개 내용을 노출하지 않는다.

#### [privacy-opus55/F5] 알림 문구와 영향 검토의 '영향받은 사람' 표시가 수신자별 접근 경계 적용 채널로 명시되지 않음

- **Category:** Private & derived boundaries
- **Evidence:** Access denied 상태는 제한 상세의 노출 차단 채널로 요약·검색·내보내기만 열거합니다. attention-list는 관련 변경·이유·영향을 전달하고, impact-review는 영향받은 사람을 표시합니다. 그러나 알림 본문이나 영향 대상 목록을 수신자 각자의 현재 권한으로 다시 필터링한다는 규칙은 없습니다.
- **Risk:** '근거 X 철회' 같은 알림이나 영향 대상 목록이, 해당 자료에 접근할 수 없는 수신자에게 제한 자료의 제목이나 타인의 비공개 정렬·입장 의존 여부를 드러낼 수 있습니다.
- **Original fix:** Access denied 처리 채널에 알림과 S-09 영향 표시를 추가합니다. 알림과 영향 목록은 수신자의 현재 권한으로 렌더링하고, 접근 불가 대상은 이름이나 제목 없이 일반 문구와 권한 요청 경로로만 표시한다고 명시합니다.
- **Parent disposition — applied:** 알림·영향 대상·보조기술 등 모든 명시 채널에 수신자의 현재 권한을 적용했다.
- **Flags:** user decision=False; known open=False; inference=False
- **Original source spans:**
  - `_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md:L151–L151`
    > 제한 상세는 요약·검색·내보내기로도 노출되지 않는다.
  - `_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md:L107–L107`
    > 사용자에게 적용된 알림 범위·묶음 설정에 따라 관련 변경·이유·영향·필요 행동을 전달한다.
  - `_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md:L104–L104`
    > 바뀐 근거부터 의존 사실/가정/정렬/합의/산출물·영향받은 사람을 표시한다.
  - `_bmad-output/initiative-ideapot-shared-context/prd-ideapot-shared-context/prd-ideapot-shared-context.md:L219–L219`
    > 조회·검색·생성·내보내기에 현재 권한을 적용한다.

#### [privacy-opus55/F6] '기존 답 재사용'에 비공개 경계와 '타인의 답으로 이해 단정 금지' 규칙이 붙어 있지 않음

- **Category:** Attention & bounded questioning
- **Evidence:** KF-2와 A-X1-F2는 중복 질문을 피하려고 기존 답을 참조·활용하라고 합니다. 그러나 그 답이 다른 구성원의 비공개 세션에서 나온 경우 재사용할 수 있는지는 정하지 않았습니다. PRD FR-19의 '다른 사람의 답변만으로 해당 전문가가 이해했다고 단정하지 않는다'는 확인 조건도 EXPERIENCE에 명시적으로 이어지지 않았습니다. A-X1-F2의 '한쪽 답변'은 사람–AI 양측을 가리킵니다.
- **Risk:** AI가 'A가 이미 답했다'며 B에게 비공개 답의 내용을 암시해 추론 경로로 노출할 수 있습니다. 또는 질문 부담을 줄이려고 B의 핵심 질문을 건너뛰어 이해를 추정하게 될 수 있습니다.
- **Original fix:** 재사용 대상을 질문자와 수신자가 모두 접근할 수 있는 공유 내용으로 한정하고, 비공개 답은 그 소유자의 세션 안에서만 활용한다고 명시합니다. alignment-record에는 '다른 구성원의 답변은 해당 구성원의 핵심 질문 확인을 대신하지 않는다'는 FR-19 문장을 추가합니다.
- **Parent disposition — applied:** 답 재사용은 질문자/수신자의 접근 범위 안에서만 가능하고 타인의 답은 본인 정렬을 대신하지 않는다.
- **Flags:** user decision=False; known open=False; inference=False
- **Original source spans:**
  - `_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md:L210–L210`
    > AI/전문가는 질문 대상을 적절히 정하고 중복 질문 전 기존 답을 참조한다.
  - `_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md:L255–L255`
    > 기존 답을 활용하고 이유 없는 반복 질문·팀 전체 토큰 알림을 피한다.
  - `_bmad-output/initiative-ideapot-shared-context/prd-ideapot-shared-context/prd-ideapot-shared-context.md:L168–L168`
    > 다른 사람의 답변만으로 해당 전문가가 이해했다고 단정하지 않는다.

#### [privacy-opus55/F7] '총 유한 한도'의 적용 단위와, 다른 구성원에게 보내는 AI 질문의 포함 여부가 미정

- **Category:** Attention & bounded questioning
- **Evidence:** EXPERIENCE는 자동 질문과 자기 질문이 하나의 총 한도를 공유하고 하위 세션이 이를 상속한다고 합니다. 그러나 그 총량이 세션·사안·구성원·공간 중 어디에 걸리는지는 정하지 않았습니다. AI가 공유 사안에서 관련 전문가에게 보내는 질문이 같은 예산을 소비하는지도 정하지 않았습니다. OQ-4는 수치·재개 권한·무응답 처리만 다루고 적용 단위는 다루지 않습니다.
- **Risk:** 적용 단위가 없으면 세션을 새로 열거나 대상을 바꾸는 방식으로 사실상 한도를 우회할 수 있습니다. 또 구성원에게 보내는 AI 질문이 무한정 쌓여 관련 구성원의 질문 부담이 커질 수 있습니다(FR-10, NFR-6, SM-C1).
- **Original fix:** OQ-4의 결정 항목에 '한도의 적용 단위와 구성원 대상 AI 질문의 포함 여부'를 추가합니다. 결정 전에는 자동 질문을 시작하지 않는다는 기존 경계를 그대로 적용합니다. 수치는 만들지 않습니다.
- **Parent disposition — pending-operational:** OQ-4에 적용 단위·전문가 질문 포함 범위를 추가했다. 책임은 사용자, 재검토는 자동 질문 시작 전이다. 값/범위가 없으면 자동 시작을 막아 UX에서 임의 예산을 만들지 않는다.
- **Flags:** user decision=True; known open=False; inference=False
- **Original source spans:**
  - `_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md:L162–L162`
    > 자동 질문·AI 자기 질문은 사전에 정한 총 유한 한도를 공유한다.
  - `_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md:L209–L209`
    > AI는 S-03 또는 공유 가능한 사안 질문에서 상충 해석·소수 관점·사각지대에 대한 이유 있는 질문을 제안한다.
  - `_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md:L274–L274`
    > 질문 예산 수치·재개 권한·무응답 처리: 사용자; 자동 질문 시작 전
  - `_bmad-output/initiative-ideapot-shared-context/prd-ideapot-shared-context/prd-ideapot-shared-context.md:L127–L127`
    > 내부 자기 질문이나 다른 퍼실리테이터 호출로 한도를 우회하거나 자동으로 무한 갱신하지 않는다.

#### [privacy-opus55/F8] 조건부 가정·if 전제의 상태가 요약·검색/AI 답변·알림 같은 파생 출력으로 전파된다는 규칙이 없음

- **Category:** Conditional epistemics & corrections
- **Evidence:** claim-record는 네 가지 인식 상태를 구분하고, 외부 전달과 산출물은 조건·불확실성을 유지합니다. 그러나 context-summary 규칙은 '불확실성'만 열거하고, 조건부 가정이나 if 전제에서 도출된 결론의 상태와 의존 관계를 함께 표시해야 하는지는 말하지 않습니다. PRD FR-7은 모든 출력에 대해 무조건적 사실로 출력하지 말 것을 요구합니다.
- **Risk:** 요약이나 AI 질의 답변이 if 전제에서 나온 결론을 평서문으로 압축할 수 있습니다. 그러면 소비자가 이를 검증된 판단으로 오인하고, 전제가 바뀌어도 그 출력이 영향 대상으로 인식되지 않을 수 있습니다.
- **Original fix:** context-summary, 공유 맥락 질의 답변, attention-list에 다음 문장을 추가합니다. 조건부 가정이나 if 전제에 의존하는 결론은 그 전제의 상태 이름과 의존 링크를 함께 표시하고, 전제 변경 시 S-09 영향 대상에 포함합니다.
- **Parent disposition — applied:** 전제 상태·조건·허용된 의존 링크 유지와 전제 변경 영향 검토를 모든 파생 결론의 공통 규칙으로 추가했다.
- **Flags:** user decision=False; known open=False; inference=False
- **Original source spans:**
  - `_bmad-output/initiative-ideapot-shared-context/prd-ideapot-shared-context/prd-ideapot-shared-context.md:L113–L113`
    > 조건부 가정이나 if 전제에서 나온 결론을 무조건적 사실로 출력하지 않는다.
  - `_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md:L95–L95`
    > 판단·변경·불확실성·이견·근거 접근 한계·현재 사용자 행동을 우선 요약한다.
  - `_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md:L97–L97`
    > 검증된 사실/조건부 가정/if 전제/불확실성을 구분하고

#### [privacy-opus55/F9] 영향받은 가역 실행이 공동 판단 없이 '조건 기록'만으로 지속되는 것으로 읽히며, 가역성 분류 이견과 판단 대기 상태가 없음

- **Category:** Participation, reopening & execution
- **Evidence:** PRD 파일럿 정책은 영향받은 실행을 제품 오너와 관련 구성원이 함께 확인하고, 가역 실행도 위험·유지 조건을 명시해 판단하라고 합니다. EXPERIENCE impact-review는 가역 작업에 대해 '조건/이유를 남긴다'고만 쓰고 있어 공동 판단 절차를 생략한 것처럼 읽힙니다. 가역 여부나 중요성에 대한 이견, 영향 범위가 미확정일 때의 실행 표시도 정의되지 않았습니다.
- **Risk:** 한 사람이 작업을 '가역'으로 분류해 메모만 남기고 실행을 계속할 수 있습니다. 그러면 영향받은 구성원의 공동 판단이 우회되고, 실제로는 비가역인 실행이 정지되지 않을 수 있습니다.
- **Original fix:** impact-review에 다음을 명시합니다. 가역 실행도 공동 판단 기록(주체·위험·유지 조건)이 있어야 '유지'로 표시합니다. 분류에 이견이 있거나 영향 범위가 미확정이면 '판단 대기'로 표시합니다. 판단 대기 중 가역 실행을 계속할지의 기본값은 사용자 결정으로 OQ-2에 기록합니다.
- **Parent disposition — applied-pending-operational:** 가역 실행도 공동 판단 기록이 있어야 유지 표시가 되며 미확정은 판단 대기다. 대기 중 실제 실행 기본값은 OQ-2로 남겼다. UI가 자동 유지/재개를 승인하지 않는다.
- **Flags:** user decision=True; known open=False; inference=True
- **Original source spans:**
  - `_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md:L104–L104`
    > 영향받는 되돌릴 수 없는 실행은 판단까지 정지, 무관한 작업은 가능, 가역적 작업은 조건/이유를 남긴다.
  - `_bmad-output/initiative-ideapot-shared-context/prd-ideapot-shared-context/prd-ideapot-shared-context.md:L191–L191`
    > 되돌릴 수 있는 실행도 위험과 유지 조건을 명시해 판단한다.
  - `_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md:L235–L235`
    > 영향이 불명확하면 S-09는 범위를 미확정으로 남기고 임의 확정하지 않는다.

#### [privacy-opus55/F10] 참여 범위 이의를 제품 오너와 이의 제기자가 함께 판단하지만, 합의가 안 될 때의 결과와 기록 상태가 없음

- **Category:** Participation, reopening & execution
- **Evidence:** KF-3은 이의가 제기되면 제품 오너와 새로 관련된 당사자가 범위를 다시 판단한다고 합니다. 그러나 두 사람의 판단이 갈릴 때 이의가 어떤 상태로 남는지(수용·미해결·거절과 이유)는 정의되지 않았습니다. PRD는 이의의 현재 상태 기록을 요구하고, 브리프 부록은 관련성 판정 기준을 미정으로 남겼습니다. 이 항목은 최종 PRD나 UX의 열린 항목 표에는 없습니다.
- **Risk:** 제품 오너가 이의를 조용히 기각하면 단독 판단으로 참여가 배제되는 결과가 됩니다. 이의 제기자는 자기 이의의 현재 상태와 이유를 확인할 수 없습니다.
- **Original fix:** S-09에 이의 상태(검토 중·수용·미해결·거절)와 판단 주체·이유를 기록하고 이의 제기자에게 보여준다는 규칙을 추가합니다. 판단이 엇갈릴 때의 해결 방식은 새 정책으로 만들지 말고, 사용자 결정 항목으로 Open Decisions에 올립니다.
- **Parent disposition — applied-pending-operational:** 이의 상태·주체·이유와 미해결 유지 규칙을 명시했다. 판정 불일치 해결 절차는 OQ-11, 사용자/관련 당사자가 첫 해당 이의 해결 전에 정한다. 새 중재자를 만들지 않았다.
- **Flags:** user decision=True; known open=True; inference=False
- **Original source spans:**
  - `_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md:L229–L229`
    > 영향 범위에 이의를 제기한 사람이 있으면 S-09에서 제품 오너와 새로 관련된 당사자가 참여 이유와 범위를 다시 판단한다.
  - `_bmad-output/initiative-ideapot-shared-context/prd-ideapot-shared-context/prd-ideapot-shared-context.md:L186–L186`
    > 이의의 사안·영향·재논의 범위와 현재 상태가 기록된다.
  - `_bmad-output/initiative-ideapot-shared-context/brief-ideapot-shared-context/addendum.md:L48–L48`
    > 관련성·영향의 판정 기준과 이의 중 기존 결정의 효력은 미정이다.

#### [accessibility-opus55/F3] breakpoint 이상 중간 노트북 폭에서 내비·보조 패널·읽기 열의 양보 순서 부재

- **Category:** Responsive & mobile boundary
- **Evidence:** 토큰 합(내비 240 + 보조 패널 360 + 읽기 상한 960)은 1560px입니다. 그런데 규칙은 720px 미만 적층만 정의합니다. 그 이상 폭에서 보조 대화를 열 때 핵심 콘텐츠를 '밀어내거나 가리지 않는다'를 어떻게 만족할지(읽기 열 축소, 내비 접힘, 패널 겹침 등)가 없습니다. EXPERIENCE도 물리적 열 배치를 지정하지 않습니다. 일반 노트북 CSS 폭과 회의 중 창 분할이 이 구간에 속한다는 점은 추론입니다.
- **Risk:** 회의 중 보조 대화를 열면 근거·이견 본문이 가려지거나 과도하게 좁아질 수 있습니다. 구현별로 패널 오버레이를 채택하면 F1의 포커스 문제가 커집니다.
- **Original fix:** A-V1 제안으로 '공간이 부족할 때 양보 순서'(예: 내비 접힘 → 읽기 열 축소 → 패널 적층)를 새 수치 없이 문장으로 명시합니다. 보조 패널은 오버레이로 본문을 덮지 않는다는 규칙을 둡니다.
- **Parent disposition — applied-qualified:** A-V1의 공간 부족 시 양보/적층을 정했다. 읽기 상한을 필수 고정 폭으로 가정하지 않는다.
- **Flags:** user decision=False; known open=False; inference=True
- **Original source spans:**
  - `_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/DESIGN.md:L59–L61`
    > assistant-width: 360px
  - `_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/DESIGN.md:L218–L218`
    > 창 폭이 `{spacing.breakpoint-compact}` 미만이면 고정 폭을 제거하고 패널을 문서 흐름에 쌓는다.
  - `_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md:L178–L178`
    > 이는 구체적인 물리적 열 배치를 지정하지 않는다.

#### [accessibility-opus55/F4] 고정 height 토큰이 줄바꿈·확대 비잘림 규칙과 충돌

- **Category:** Reading & zoom
- **Evidence:** context-header는 height `{spacing.6}`(32px)에 padding `{spacing.4}`(16px)를 둡니다. heading은 24px·행간 1.3이라 한 줄 박스만으로 이미 높이를 채웁니다. 이 헤더는 제목·범위·버전/최신 여부를 함께 담아야 합니다. input-control도 height 44px 고정인데, 질문·근거·결정 문구 같은 장문 입력에 쓰입니다. prose는 action-control에 '최소 높이'를 쓰지만 frontmatter 키는 height입니다.
- **Risk:** 토큰을 그대로 미러링하는 구현은 확대·긴 한국어 제목에서 헤더의 버전·최신 여부 레이블을 잘라낼 수 있습니다. stale 판단 근거가 보이지 않게 되고 긴 결정 문구 입력이 한 줄에 갇힐 수 있습니다.
- **Original fix:** frontmatter height 값을 최소 높이로 해석한다고 Components 절에 명시하거나, context-header의 고정 height를 제거합니다. 장문 input-control은 내용에 따라 늘어나는 다중 행 입력임을 규정합니다.
- **Parent disposition — applied:** minHeight와 장문 다중 행/내용 증가 규칙으로 고정 높이 해석 충돌을 제거했다.
- **Flags:** user decision=False; known open=False; inference=False
- **Original source spans:**
  - `_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/DESIGN.md:L72–L78`
    > height: "{spacing.6}"
  - `_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/DESIGN.md:L28–L32`
    > lineHeight: 1.3
  - `_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/DESIGN.md:L172–L178`
    > height: "{spacing.control-min}"
  - `_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/DESIGN.md:L212–L212`
    > 모든 본문 및 상태 글은 확대 시 잘리지 않고 줄바꿈된다.
  - `_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/DESIGN.md:L254–L254`
    > 최소 높이 `{spacing.control-min}`을 사용한다
  - `_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md:L110–L110`
    > 질문·답변·근거·이의·결정 문구 입력

#### [accessibility-opus55/F5] 인접 비교(전후·원본/추출·버전 차이)의 좁은 폭·확대 대체 흐름 규칙 부재

- **Category:** Reading & zoom
- **Evidence:** 재배치 규칙은 '표나 관계 정보'만 대상으로 합니다. 반면 artifact-panel 전후 인접 비교, S-05 원본/추출 나란히 확인, stale 버전 비교는 좌우 배치를 전제합니다. 이들이 적층될 때 각 블록의 이전/현재·버전 라벨 유지와 보조기술 읽기 순서가 정의되어 있지 않습니다.
- **Risk:** 확대·좁은 창 사용자가 적층된 비교에서 어느 쪽이 이전/현재 버전인지 혼동할 수 있습니다. 그 결과 잘못된 버전을 기준으로 산출물 갱신이나 재합의를 검토할 수 있습니다.
- **Original fix:** L218과 Accessibility Floor의 재배치 대상에 '비교 보기'를 추가합니다. 적층 시 각 블록에 이전/현재·버전 텍스트 라벨을 붙이고, 읽기 순서를 원인→영향 순으로 유지하도록 명시합니다.
- **Parent disposition — applied:** 비교 보기의 역할/버전 라벨과 원본→추출·이전→현재 적층 읽기 순서를 명시했다.
- **Flags:** user decision=False; known open=False; inference=False
- **Original source spans:**
  - `_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/DESIGN.md:L250–L250`
    > 영향받은 부분과 이전 내용을 인접 비교하되 조건·불확실성을 잘라내지 않는다.
  - `_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md:L121–L121`
    > 원본과 추출 내용을 나란히 확인
  - `_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md:L152–L152`
    > 최신 버전과 현재 표시 버전을 비교하고
  - `_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/DESIGN.md:L218–L218`
    > 표나 관계 정보는 폭이 좁아질 때 읽기 순서와 라벨을 보존해 재배치한다.

#### [accessibility-opus55/F6] 대비 검증 조합 목록 미공개, 상태색·선택 배경·주요 버튼 인접 포커스 조합 누락, 문서 간 측정 서술 불일치

- **Category:** Reading & zoom
- **Evidence:** DESIGN은 17개 조합을 계산했다고 하지만 어떤 조합인지 나열하지 않습니다. EXPERIENCE가 지정한 load-bearing 쌍에는 warning/error/success가 없습니다. 상태색이 텍스트·아이콘·경계 중 무엇으로 쓰이는지 정해지지 않아 4.5:1과 3:1 중 어느 목표가 적용되는지 알 수 없습니다. workspace-nav의 '선명한 선택 배경'은 토큰이 없습니다. primary 채움 버튼 옆의 포커스 링 간격은 '충분한 간격'으로만 기술됩니다. EXPERIENCE는 '실제 비율은 미측정'이라 하고, DESIGN은 토큰 계산 결과를 제시합니다. 본 검토는 렌더링 대비를 측정하지 않았습니다.
- **Risk:** 구현자가 검증된 조합 밖에서 상태색을 텍스트로 쓰거나 임의의 선택 배경을 만들어도 계약으로는 잡히지 않습니다. 두 spine의 서술 차이로 '이미 검증됨'과 '미측정'이 혼동됩니다.
- **Original fix:** 계산한 17개 조합을 DESIGN Colors 절에 나열합니다. 상태색의 사용 역할(텍스트/비텍스트)과 적용 목표, 선택 배경 토큰, 포커스 링 간격 토큰을 A-V1 제안으로 추가합니다. EXPERIENCE L138·L170은 '토큰 산술 계산만 수행, 렌더링 대비는 미검증'으로 정렬합니다.
- **Parent disposition — applied:** 17조합과 상태 문구 역할, 선택 배경, 기존 spacing.1 포커스 간격을 명시했다. 실제 제품 렌더링 검증은 별도다.
- **Flags:** user decision=False; known open=False; inference=False
- **Original source spans:**
  - `_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/DESIGN.md:L199–L199`
    > 텍스트 13개 조합의 최솟값이 6.66:1, 컨트롤·포커스 4개 조합의 최솟값이 4.35:1로 목표를 충족했다
  - `_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md:L138–L138`
    > 실제 비율은 미측정이며 디자인 통합 단계에서 검증한다.
  - `_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/DESIGN.md:L238–L238`
    > 현재 위치는 굵기와 선명한 선택 배경으로 표시하고
  - `_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/DESIGN.md:L260–L260`
    > 외곽선과 충분한 간격으로 표시한다

#### [accessibility-opus55/F8] 보조기술 안내 대상, 긴급도, 내용 범위 목록 부재

- **Category:** Assistive semantics & announcements
- **Evidence:** 계약은 '상태 변경의 보조기술 전달을 보장'한다고만 합니다. 다음이 정해져 있지 않습니다: stale/변경 도착, 오프라인 전환, 미리보기 무효화, 예산 소진, S-03 AI 답변 도착, attention-list 갱신 중 무엇을 자동 안내할지; 즉시 중단 안내와 비중단 안내의 구분; 안내가 상태만 말하는지 내용을 읽는지. 회의 중 노트북 사용 맥락에서 음성 안내가 주변에 들릴 수 있다는 위험은 추론입니다.
- **Risk:** 스크린리더 사용자는 stale 전환이나 공식화 차단을 놓칠 수 있습니다. 반대로 AI 응답·알림 과다 안내로 인지 부담이 커질 수 있고(NFR-3), 비공개 세션 내용이 소리로 노출될 수 있습니다.
- **Original fix:** State Patterns에 상태별 안내 여부와 긴급도(중단/비중단) 열을 추가합니다. 자동 안내는 상태·원인·다음 행동만 전달하고 본문은 사용자가 포커스할 때 읽게 한다는 내용 최소화 규칙을 둡니다. 입력 오류 문구의 프로그램적 연결도 명시합니다.
- **Parent disposition — applied:** 비중단/즉시 차단 안내와 본문 자동 읽기/포커스 탈취 금지·권한 필터를 명시했다.
- **Flags:** user decision=False; known open=False; inference=True
- **Original source spans:**
  - `_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md:L166–L166`
    > 상태 변경의 보조기술 전달을 보장한다.
  - `_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md:L169–L169`
    > 보조기술에는 상태와 결정 버전을 분명히 제공하고 비공개 콘텐츠는 숨긴다.
  - `_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md:L108–L108`
    > 성공·실패·미해결·부분완료를 정확히 말하고 원인/다음 가능한 행동을 제공한다.
  - `_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md:L39–L39`
    > 노트북에서 문서 검토와 회의 중 참여가 우선 용도다(U32)

#### [accessibility-opus55/F10] 오프라인 캐시 검토 시 권한 최신성 표시와 상세 열기 규칙 부재

- **Category:** Error, offline & stale states
- **Evidence:** 오프라인에서는 마지막 동기화 버전을 '최신 아님'으로 표시하고 검토를 허용합니다. 그런데 상세는 열 때 현재 권한을 재확인해야 하고, PRD는 공유 중단 후 새 조회에 변경 권한을 적용하라고 합니다. 오프라인에서는 권한을 재확인할 수 없습니다. 이때 캐시된 보호 상세를 열 수 있는지, '권한 확인 불가'를 표시하는지, 재연결 시 권한을 먼저 재적용하는지가 없습니다.
- **Risk:** 권한이 회수된 자료가 오프라인 캐시로 계속 보이거나, 회의 중 화면에 노출될 수 있습니다. 반대로 구현자가 임의로 오프라인 검토를 전면 차단할 수도 있습니다.
- **Original fix:** Offline 행에 다음을 추가합니다: 이미 로드된 내용만 '권한 확인 불가·최신 아님'과 함께 표시하고, 로드되지 않은 상세는 열지 않습니다. 재연결 시 표시 전에 권한을 재적용합니다. 보존·삭제 정책은 OQ-7로 남깁니다.
- **Parent disposition — applied:** 오프라인 새 보호 상세를 열지 않고 재연결 시 현재 권한/버전 적용을 우선한다.
- **Flags:** user decision=False; known open=False; inference=True
- **Original source spans:**
  - `_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md:L150–L150`
    > 마지막 성공 동기화 버전과 시점을 “오프라인/최신 아님”으로 표시한다.
  - `_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md:L111–L111`
    > 상세를 사용자가 열 때 현재 권한 재확인 후 관련 항목을 제공한다.
  - `_bmad-output/initiative-ideapot-shared-context/prd-ideapot-shared-context/prd-ideapot-shared-context.md:L154–L154`
    > 공유 중단 후 새 조회·생성·전달에 변경된 권한을 적용한다.

#### [accessibility-opus55/F11] 비누설 채널 목록에 접근성 이름·대체 텍스트·문서 제목·안내가 없음

- **Category:** Permissions & assistive privacy
- **Evidence:** 접근 불가 시 비누설 채널은 요약·검색·내보내기·내비·링크 결과로 열거됩니다. 다음 채널은 명시되지 않았습니다: 컨트롤의 접근성 이름/설명, 툴팁, 이미지 대체 텍스트(S-05 이미지 입력), 페이지/탭 제목, 보조기술 안내. L169의 일반 원칙이 있으나 구현 체크 대상이 아닙니다.
- **Risk:** 시각적으로는 '접근 불가'로 가려도, 스크린리더가 읽는 이름이나 브라우저 탭 제목으로 제한된 자료명이 새어 NFR-1을 위반할 수 있습니다.
- **Original fix:** Access denied 행의 채널 목록에 접근성 이름·설명, 툴팁, 대체 텍스트, 페이지 제목, 보조기술 안내를 추가합니다.
- **Parent disposition — applied:** 접근성 이름/설명·대체 텍스트·제목·툴팁·안내에도 현재 권한과 비누설을 명시했다.
- **Flags:** user decision=False; known open=False; inference=True
- **Original source spans:**
  - `_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md:L151–L151`
    > 제한 상세는 요약·검색·내보내기로도 노출되지 않는다.
  - `_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md:L71–L71`
    > 이미 도달한 링크는 비공개 이름·제목을 노출하지 않는 안전한 접근 불가 결과를 낸다.
  - `_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/DESIGN.md:L251–L251`
    > 민감 제목을 노출하지 않는다.

#### [accessibility-opus55/F12] 적층·확대 시 비공개 패널 표식 지속성과 입력 공개 범위의 프로그램적 연결 미정

- **Category:** Permissions & assistive privacy
- **Evidence:** 비공개 머리말은 '계속 보인다'고 하지만, 720px 미만에서 패널이 문서 흐름에 적층되거나 확대되어 머리말이 스크롤로 사라질 때의 처리가 없습니다. 입력 전 공개 범위를 분명히 해야 한다고 하나, 그 범위가 입력의 접근성 설명으로 연결되는지는 명시되지 않았습니다.
- **Risk:** 확대·좁은 창 사용자나 스크린리더 사용자가 비공개 세션 입력란과 공유 사안 입력란을 혼동할 수 있습니다. 공유 의도가 없는 내용을 공유 맥락에 쓸 위험이 있습니다.
- **Original fix:** private-facilitator와 input-control에 다음을 추가합니다: 적층·확대 상태에서도 각 비공개 입력·메시지 그룹 가까이에 공개 범위 텍스트를 유지하고, 그 범위를 입력의 접근성 설명으로 연결합니다.
- **Parent disposition — applied:** 공개 범위를 각 입력/메시지 그룹 가까이 유지하고 입력 접근성 설명에 연결했다.
- **Flags:** user decision=False; known open=False; inference=True
- **Original source spans:**
  - `_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/DESIGN.md:L245–L245`
    > 비공개 시작 상태를 패널 머리말에서 계속 보인다.
  - `_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/DESIGN.md:L218–L218`
    > 창 폭이 `{spacing.breakpoint-compact}` 미만이면 고정 폭을 제거하고 패널을 문서 흐름에 쌓는다.
  - `_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md:L110–L110`
    > 대상 사안/공개 범위와 기여 출처를 입력 전에 분명히 한다.

#### [rubric-astra/F1] UJ-1의 전문가 초대가 참여 범위 확인으로 대체되어 있다

- **Category:** Flow coverage
- **Evidence:** 원본 UJ-1은 민서가 전문가를 초대하는 행동을 명시한다. 현재 KF-1과 공간 설정 보조 흐름은 이미 존재하는 공간·사안·참여 범위를 확인하는 데서 시작하며, S-12에서도 초대 진입, 권한 확인, 결과 또는 실패를 연결하지 않는다. 초기 설정 관리자 배정에 대한 OQ-1의 안전 가드는 존재하지만 초대 행동의 대응 경로를 대신하지는 않는다.
- **Risk:** 스토리 작성자가 기존 구성원이 있는 상태만 구현하여 컨설턴트가 전문가 팀을 구성하는 원본 여정의 시작 행동을 누락할 수 있다.
- **Original fix:** KF-1 또는 A-X1-F1에 기존 S-12와 연결되는 전문가 초대 단계를 추가하고, 실제 권한이 있을 때의 실행과 권한 미배정·실패 시 결과를 명시한다. 초대 채널이나 새로운 관리자 역할까지 임의로 결정할 필요는 없다.
- **Parent disposition — applied:** 기존 S-12 초대·권한/실패 경로를 KF-1/보조 설정 흐름에 연결했다.
- **Flags:** user decision=False; known open=False; inference=False
- **Original source spans:**
  - `_bmad-output/initiative-ideapot-shared-context/prd-ideapot-shared-context/prd-ideapot-shared-context.md:L37–L37`
    > 1. 민서는 공유 작업 공간에 자료와 고객에게 들은 내용을 출처와 함께 넣고 전문가를 초대한다. 제품 오너와 관련 구성원은 목적·제약·원하는 산출물을 명료화한다.
  - `_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md:L190–L191`
  - `_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md:L237–L248`

#### [rubric-astra/F2] 전역 검색 보존을 약속하지만 검색의 진입·결과 경로가 없다

- **Category:** Flow coverage
- **Evidence:** Responsive & Platform은 좁은 노트북에서도 전역 검색을 유지하도록 규정한다. 그러나 유일한 12개 표면의 지도와 다섯 흐름에는 검색을 어디서 시작하고, 결과에서 어떤 표면으로 이동하며, 결과 없음·접근 제한을 어떻게 구별하는지가 없다. 검색·파생 결과에 대한 권한 규칙은 존재하므로 이는 보안 정책의 부재가 아니라 약속한 상호작용의 연결 누락이다.
- **Risk:** 하위 소비자가 검색을 누락하거나, 별도 표면·명령 팔레트·검색 범위를 임의로 만들어 폐쇄된 IA와 다른 경험을 구현할 수 있다.
- **Original fix:** 새 표면이나 검색 기능 범위를 추가하지 말고, 기존 S-01 또는 S-02 안에서 검색 진입과 허용 결과의 상세 이동을 연결한다. 해당 위치의 결과 없음·오류·권한 제한 처리를 기존 상태 규칙에 매핑한다.
- **Parent disposition — applied-qualified:** 새 검색 표면을 만들지 않고 UX의 미연결 전역 검색 약속을 제거했다. 기존 맥락 질의/검색 접근 경계는 유지한다.
- **Flags:** user decision=False; known open=False; inference=False
- **Original source spans:**
  - `_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md:L179–L179`
    > 내비게이션·부차 상세를 접거나 순차화해도 전역 검색/사안 이동과 해당 사용자의 전체 허용 행동은 유지한다.
  - `_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md:L54–L71`
  - `_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md:L182–L262`

#### [rubric-astra/F3] 헤더·입력의 고정 높이가 내용과 확대 규칙을 수용하는 방법이 불명확하다

- **Category:** Component coverage
- **Evidence:** context-header는 32px 높이와 16px 패딩, 24px/1.3 제목을 함께 지정하면서 별도 버전·상태 레이블도 요구한다. input-control은 44px 높이와 12px 패딩, 16px/1.55 본문을 지정한다. 고정 높이를 전체 박스에 적용하면 내용 공간이 부족하고, 콘텐츠 박스로 적용하더라도 여러 줄 제목·상태·입력의 성장 규칙은 정해지지 않는다. 이는 렌더링 오류를 관찰했다는 뜻이 아니라 기계 소비 가능한 값과 비잘림 계약 사이의 해석 충돌이다.
- **Risk:** 자동 생성이나 구현 과정에서 소비자마다 높이의 의미를 다르게 해석하여 헤더의 상태 레이블 또는 긴 입력이 잘리거나, 문서의 수치를 임의로 무시할 수 있다.
- **Original fix:** 해당 고정 height를 제거하거나 최소 높이와 내용에 따른 자동 성장 규칙으로 바꾸고, 패딩을 포함한 치수 해석을 명시한다. 새로운 픽셀 값을 정하지 않고도 기존 토큰과 비잘림 계약을 일치시킬 수 있다.
- **Parent disposition — applied:** height를 최소 크기로 전환하고 내용/확대에 따른 증가를 명시했다.
- **Flags:** user decision=False; known open=False; inference=True
- **Original source spans:**
  - `_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/DESIGN.md:L75–L78`
    >     typography: "{typography.heading}"
    >     rounded: "{rounded.md}"
    >     padding: "{spacing.4}"
    >     height: "{spacing.6}"
  - `_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/DESIGN.md:L175–L178`
    >     typography: "{typography.body}"
    >     rounded: "{rounded.sm}"
    >     padding: "{spacing.3}"
    >     height: "{spacing.control-min}"
  - `_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/DESIGN.md:L239–L239`
    > 현재 버전·상태는 제목과 경쟁하지 않는 별도 레이블로 표시한다.
  - `_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/DESIGN.md:L262–L262`
    > 200% 확대와 더 큰 텍스트에서도 읽기 순서, 라벨, 컨트롤 경계가 보존되고 텍스트가 겹치거나 잘리지 않게 한다.

#### [privacy-astra/F1] 관련성 미인정을 접근 거부와 묶어 누락 당사자의 참여 이의 경로를 막을 수 있다

- **Category:** Participation, reopening & execution
- **Evidence:** 폐쇄 지도는 관련성 또는 권한이 없으면 탐색에서 숨기고 이미 도달한 링크도 접근 불가 결과로 처리한다고 읽힌다. 반면 KF-3의 이의 단계는 이미 권한 내 관련 구성원인 사람에서 시작한다. 누락 당사자의 이의로 참여 범위를 넓힌다는 규칙은 존재하지만, 접근 권한은 있고 현재 관련자로 분류되지 않은 사람이 그 행동에 도달할 경로는 명시되지 않는다. 이는 실제 차단을 관찰한 결과가 아니라 계약 문구 사이의 충돌 가능성이다.
- **Risk:** 하위 설계가 관련성 분류를 인가 조건으로 구현하면, 참여 범위에서 빠진 당사자가 자신의 영향을 설명할 기회도 얻지 못하는 순환적 배제가 생길 수 있다. 그 결과 누락된 관점이나 실행 위험이 재논의에 반영되지 않을 수 있다.
- **Original fix:** 71행에서 관련성에 따른 탐색 노출과 권한에 따른 접근 거부를 분리하고, 현재 관련자로 분류되지 않았더라도 접근 권한이 있는 당사자가 기존 S-09 참여 범위 이의 행동에 도달하는 경로를 명시한다. 이 경로가 비공개 자료 접근이나 자동 참여 승인을 부여하지 않는다는 기존 경계는 유지한다.
- **Parent disposition — applied:** 권한과 관련성을 분리하고 누락 당사자의 S-09 이의 진입을 명시했다.
- **Flags:** user decision=False; known open=False; inference=True
- **Original source spans:**
  - `_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md:L71–L71`
    > 관련성/권한이 없으면 탐색 내비게이션에는 숨기고, 이미 도달한 링크는 비공개 이름·제목을 노출하지 않는 안전한 접근 불가 결과를 낸다.
  - `_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md:L228–L228`
    > 3. 권한 내 관련 구성원은 S-05에서 근거를 재검토하고 S-07에서 자신에게 영향을 준 맥락 변경과 정렬 범위를 확인한다. 필요한 정렬만 무효화하고 변경되지 않은 사안의 표시를 유지한다. 당사자는 S-09에 새 영향/누락 당사자 이의를 추가할 수 있다.
  - `_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md:L58–L71`
  - `_bmad-output/initiative-ideapot-shared-context/prd-ideapot-shared-context/prd-ideapot-shared-context.md:L174–L174`
    > - **확인:** 참여 범위·이유·영향받는 대상을 확인할 수 있다. 제외된 당사자가 영향을 설명하며 이의를 제기하면 범위와 근거를 재검토한다.

#### [accessibility-astra/F1] 오버레이와 상세를 닫거나 무효화한 뒤의 포커스 복원 규칙이 없다

- **Category:** Keyboard & focus
- **Evidence:** 읽기 순서, 첫 포커스 전달, Escape 닫기와 포커스 갇힘 방지는 명시되어 있다. 그러나 미리보기·상세·접힌 탐색을 여는 경우의 진입 위치, 모달과 비모달의 배경 탐색 차이, 닫기·취소·권한 상실·버전 변경으로 표면이 사라질 때의 복귀 위치는 정의되지 않았다. 이는 구현에서 포커스 손실을 관찰한 결과가 아니라 상호작용 계약의 누락이다.
- **Risk:** 키보드·스크린리더 사용자가 공유 미리보기나 근거 상세에서 돌아온 뒤 현재 검토 위치를 잃거나, 무효화된 표면의 숨은 요소에 포커스가 남는 설계가 만들어질 수 있다.
- **Original fix:** 기존 표면을 오버레이로 표현하는 경우에 한해 진입 포커스, 모달의 배경 비활성화와 비모달의 이동 방식, 닫기 시 호출 요소 복귀를 명시한다. 호출 요소가 제거되거나 권한을 잃었으면 현재 허용된 논리적 다음 위치로 이동하도록 대체 규칙을 추가한다. 새로운 모달 사용을 의무화할 필요는 없다.
- **Parent disposition — applied:** 기존 오버레이/상세의 진입·복귀·대체 포커스와 모달/비모달을 구분했다.
- **Flags:** user decision=False; known open=False; inference=False
- **Original source spans:**
  - `_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md:L148–L148`
  - `_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md:L158–L159`
  - `_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md:L219–L219`

#### [accessibility-astra/F2] 고정 height 토큰이 확대·여러 줄 제목과 레이블의 콘텐츠 증가를 수용하지 않는다

- **Category:** Reading & zoom
- **Evidence:** context-header는 height를 spacing.6에, context-views와 action-control·input-control은 height를 control-min에 연결한다. 반면 본문 계약은 확대 시 겹침·잘림을 금지한다. height를 고정값으로 소비하면 여러 줄 사안 제목, 별도 버전 레이블 또는 확대된 컨트롤 레이블이 증가할 때 어느 규칙을 우선할지 불명확하다. 실제 잘림을 확인한 것은 아니며 토큰을 문자 그대로 적용할 경우의 위험이다.
- **Risk:** 저시력 사용자가 확대했을 때 사안명·버전·행동 레이블이 겹치거나, 하위 구현자가 고정 높이를 지키기 위해 정보를 잘라내는 결과로 이어질 수 있다.
- **Original fix:** 해당 height가 고정 상한이 아닌 최소 크기임을 토큰이나 공통 소비 규칙에 명시하고, 제목·상태·컨트롤 레이블의 줄바꿈에 따라 높이가 증가하도록 한다. 기존 A-V1 수치를 새 수치로 대체할 필요는 없다.
- **Parent disposition — applied:** 고정 height를 minHeight로 변경하고 줄바꿈/내용 증가를 허용했다.
- **Flags:** user decision=False; known open=False; inference=True
- **Original source spans:**
  - `_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/DESIGN.md:L77–L78`
    >     padding: "{spacing.4}"
    >     height: "{spacing.6}"
  - `_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/DESIGN.md:L170–L171`
    >     padding: "{spacing.3}"
    >     height: "{spacing.control-min}"
  - `_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/DESIGN.md:L262–L262`
    > 200% 확대와 더 큰 텍스트에서도 읽기 순서, 라벨, 컨트롤 경계가 보존되고 텍스트가 겹치거나 잘리지 않게 한다.

#### [accessibility-astra/F3] 터치 목표 계약이 최소 높이만 정하고 가로 영역과 인접 목표 구분을 빠뜨린다

- **Category:** Touch targets & motion
- **Evidence:** DESIGN은 터치/포인터 목표의 최소 높이를 지정하고 EXPERIENCE는 충분히 구별되어야 한다고 요구한다. 그러나 독립 컨트롤의 최소 가로 히트 영역과 인접한 상세·관계·근거 링크의 목표 영역을 어떻게 구분할지는 없다. 좁은 목표가 실제로 구현되었다는 의미는 아니다.
- **Risk:** 높이는 충분하지만 폭이 좁거나 서로 밀접한 컨트롤이 계약을 충족한 것으로 해석되어, 터치와 정밀 포인팅이 어려운 사용자의 오작동을 유발할 수 있다. 이는 터치 가능한 노트북에도 적용되므로 A-M1 결정만으로 해결되지 않는다.
- **Original fix:** 독립 컨트롤의 가로 히트 영역에도 기존 control-min 제안을 적용할지 명시하고, 인접 목표의 겹침 방지와 구분 가능한 간격 규칙을 추가한다. 본문 내 링크는 독립 컨트롤과 구별해 처리 규칙을 적되 새로운 수치 기준을 임의로 확정하지 않는다.
- **Parent disposition — applied:** 가로/세로 최소 히트 영역과 겹치지 않는 인접 영역·본문 링크 구분을 명시했다.
- **Flags:** user decision=False; known open=False; inference=False
- **Original source spans:**
  - `_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/DESIGN.md:L222–L222`
  - `_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md:L168–L168`

#### [accessibility-astra/F4] 상태 변경의 보조기술 전달 약속에 알림 우선순위와 읽기 중단 방지 규칙이 없다

- **Category:** Assistive semantics & announcements
- **Evidence:** 상태 변경 전달과 성공·실패·부분완료의 정확한 표현은 요구하지만, 저장·생성 결과, 오프라인 전환, 미리보기 무효화 및 관련 변경을 보조기술에 언제 알릴지 정하지 않았다. 일반 알림의 관련성·묶음 규칙도 보조기술의 자동 읽기와 포커스 이동에 어떻게 적용되는지는 명시하지 않는다.
- **Risk:** 하위 설계에 따라 중요한 차단 상태가 뒤늦게 전달되거나, 반대로 반복되는 상태·생성 업데이트가 근거와 결정 문구를 읽는 사용자를 지속적으로 방해할 수 있다.
- **Original fix:** 일반 진행·완료와 즉시 대응이 필요한 차단 상태를 구분해 보조기술 전달 우선순위를 정한다. 비동기 업데이트는 원칙적으로 현재 포커스를 빼앗지 않고, 관련 변경을 의미 있는 단위로 묶어 알리며, 모든 알림의 이름·설명·내용에 기존 현재 권한 경계를 적용하도록 명시한다.
- **Parent disposition — applied:** 비동기 안내 우선순위·묶음·포커스 유지·현재 권한을 명시했다.
- **Flags:** user decision=False; known open=False; inference=False
- **Original source spans:**
  - `_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md:L107–L108`
  - `_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md:L146–L152`
  - `_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md:L166–L169`

### Low (15)

#### [rubric-opus55/F2] 흐름별 '적용' FR 목록이 단계 내용보다 넓어 stable-ID만으로 커버리지를 주장함

- **Category:** Flow coverage
- **Evidence:** KF-2와 KF-1은 FR-24(재논의 중 부분 실행)를 적용 목록에 넣었지만, 두 흐름의 단계와 실패 경로에는 부분 실행 판단이 없습니다. 의미상 FR-24는 KF-3 5단계와 impact-review에서만 다뤄집니다. Pass-1 inventory는 이 ID 목록 포함을 근거로 전체 커버리지를 주장합니다.
- **Risk:** 추적 소비자가 KF-2 수락 기준에서 FR-24 동작을 찾다가 해당 단계가 없음을 발견하거나, 커버리지가 실제보다 넓다고 오판합니다.
- **Original fix:** 각 흐름의 적용 목록을 실제 단계가 다루는 FR로 좁히거나, 직접 다루지 않는 FR은 '맥락 적용'으로 구분 표기합니다. 전체 FR 커버리지 근거는 단계 또는 컴포넌트 위치로 제시합니다.
- **Parent disposition — applied:** FR-24는 KF-3의 실제 부분 실행 단계에 남기고 KF-1/2 연결 목록에서 제거했다. 목록만으로 전체 커버리지를 단정한 inventory도 삭제했다.
- **Flags:** user decision=False; known open=False; inference=False
- **Original source spans:**
  - `_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md:L188–L188`
    > **적용:** FR-1–2, FR-4–12, FR-14–29; NFR-1–6.
  - `_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md:L205–L205`
    > **적용:** FR-1–24, FR-26, FR-28–29; NFR-1–6.
  - `_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md:L230–L230`
    > 영향받은 비가역 작업은 판단이 날 때까지 멈추며, 무관한 작업은 가능하다.
  - `_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md:L285–L285`
    > 모든 FR-1..29와 NFR-1..6은 위 흐름의 stable-ID 적용 목록에 포함되며

#### [rubric-opus55/F5] 대비 측정 상태가 두 spine에서 상반되게 진술되고, 계산 대상 17개 조합이 열거되지 않음

- **Category:** Token completeness
- **Evidence:** DESIGN은 17개 불투명 토큰 조합의 상대휘도 계산으로 목표를 충족했다고 기록합니다. EXPERIENCE는 실제 비율이 미측정이라고 두 번 진술합니다. DESIGN에는 어떤 17개 조합인지(상태색이 텍스트인지 아이콘인지 포함) 목록이 없습니다. 이 리뷰는 해당 계산을 재검증하지 않았습니다.
- **Risk:** 구현·접근성 검토자가 어느 조합이 이미 계산됐는지, 무엇을 다시 확인해야 하는지 재현할 수 없습니다. 두 문서 중 어느 진술을 따를지도 모호합니다.
- **Original fix:** DESIGN에 계산한 조합 목록을 표로 명시합니다. EXPERIENCE 문구는 '토큰 수준 계산은 DESIGN 참조, 렌더링 UI 측정은 미수행'으로 정렬합니다.
- **Parent disposition — applied:** 17개 불투명 조합을 Colors 표로 명시하고 토큰 산술과 미수행 UI 측정을 구분했다.
- **Flags:** user decision=False; known open=False; inference=False
- **Original source spans:**
  - `_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/DESIGN.md:L199–L199`
    > 2026-10-12의 불투명 토큰 조합 17개에 대한 WCAG 상대휘도 계산에서는 텍스트 13개 조합의 최솟값이 6.66:1, 컨트롤·포커스 4개 조합의 최솟값이 4.35:1로 목표를 충족했다.
  - `_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md:L138–L138`
    > 실제 비율은 미측정이며 디자인 통합 단계에서 검증한다.
  - `_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md:L170–L170`
    > 실제 측정은 아직 이뤄지지 않았다.

#### [rubric-opus55/F10] EXPERIENCE 용어 재서술이 PRD §4와 달라짐(관계·주체·실행 상태 어휘)

- **Category:** Inheritance discipline
- **Evidence:** 검증된 사실 정의에서 '관계'가 빠졌습니다. 이해 정렬 정의에서는 '특정 구성원과 AI 퍼실리테이터'라는 주체가 빠졌습니다. 실행 상태는 PRD의 '중단' 대신 '정지'로 쓰였습니다. claim-record 규칙도 FR-5가 요구하는 '관계' 연결을 나열하지 않습니다. 다만 relation-list가 관계를 다루므로 의미 손실은 제한적입니다.
- **Risk:** 하위 소비자가 spine 정의를 정본으로 사용하면 PRD와 미묘하게 다른 데이터 모델(관계 누락, 정렬 주체 누락)이나 다른 상태 어휘를 만들 수 있습니다.
- **Original fix:** Foundation 용어를 PRD §4 문구로 맞추거나 'PRD §4를 따른다'는 참조로 대체합니다. 실행 상태 어휘를 PRD와 통일하고, claim-record에 관계 연결(relation-list 참조)을 명시합니다.
- **Parent disposition — applied:** 근거·조건·관계, 사람–AI 상호 이해, 중단 어휘와 관계 연결을 PRD에 맞췄다.
- **Flags:** user decision=False; known open=False; inference=False
- **Original source spans:**
  - `_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md:L43–L43`
    > 명시한 근거·조건에서 검토된 주장이고
  - `_bmad-output/initiative-ideapot-shared-context/prd-ideapot-shared-context/prd-ideapot-shared-context.md:L65–L65`
    > 명시된 근거·조건·관계에서 검증된 주장
  - `_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md:L43–L43`
    > 특정 버전과 맥락 범위에서 필요한 핵심 질문을 통해 확인한 상호 이해이며
  - `_bmad-output/initiative-ideapot-shared-context/prd-ideapot-shared-context/prd-ideapot-shared-context.md:L70–L70`
    > 특정 구성원과 AI 퍼실리테이터가 사안·맥락 범위에서 상호 이해를 확인한 상태
  - `_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md:L43–L43`
    > (유지·제한·정지)는 합의 상태와 독립이다
  - `_bmad-output/initiative-ideapot-shared-context/prd-ideapot-shared-context/prd-ideapot-shared-context.md:L189–L189`
    > 실행을 유지·제한·중단한 범위와
  - `_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md:L97–L97`
    > 근거·조건·유효 범위·검토 주체와 검토 시점·상태 이력을 연결한다.
  - `_bmad-output/initiative-ideapot-shared-context/prd-ideapot-shared-context/prd-ideapot-shared-context.md:L104–L104`
    > 사람과 AI 퍼실리테이터의 사실 주장에 근거·검토 결과·유효 조건·관계·검토 시점을 연결한다.

#### [rubric-opus55/F11] 질문 예산을 설정하는 표면과 주체가 흐름마다 다르게 서술됨

- **Category:** Flow coverage
- **Evidence:** A-X1-F1은 S-03에서 한도를 '설정'한다고 합니다. 반면 S-12 정의와 KF-2는 같은 예산을 S-12 권한 설정에서 확인한다고 하여, 설정 위치와 '승인된'의 승인 주체가 모호합니다. 예산 수치와 재개 권한이 미정이라는 점은 OQ-4의 알려진 미결이지만, 표면 배치의 모호성은 그와 별개입니다.
- **Risk:** 스토리 분할 시 예산 설정 UI가 개인 세션과 거버넌스 설정에 중복 구현되거나, 권한 없는 개인이 한도를 설정하는 경로가 생길 수 있습니다.
- **Original fix:** 한도 설정은 한 표면(S-12의 권한 보유자 또는 OQ-4 결정에 따른 주체)으로 정하고, S-03은 잔여·소진 표시와 설정 경로 안내만 하도록 문구를 정렬합니다.
- **Parent disposition — applied:** S-12는 정책 설정, S-03은 권한 있는 세션 상태와 설정 경로로 정리했다. 실제 수치/권한은 OQ-4이다.
- **Flags:** user decision=False; known open=True; inference=False
- **Original source spans:**
  - `_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md:L244–L244`
    > S-03에서 자동 질문을 켜기 전 승인된 유한 총 한도를 설정한다.
  - `_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md:L210–L210`
    > 자동 질문의 총 예산과 잔여/소진은 S-03 및 권한 설정 S-12에서 확인된다.
  - `_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md:L274–L274`
    > 질문 예산 수치·재개 권한·무응답 처리: 사용자; 자동 질문 시작 전

#### [rubric-opus55/F12] 시각 참고 디렉터리 상태 서술이 같은 문서 안에서 불일치

- **Category:** Visual reference coverage
- **Evidence:** Foundation은 mockups/wireframes/imports가 '비어 있다'고 하고, Pass-1 inventory는 mockups/wireframes를 '생성하지 않았다'고 해 존재 여부가 다르게 진술됩니다. 고아 참조나 존재하지 않는 파일 인용은 없고, spine 우선 원칙은 한 번 선언돼 있습니다.
- **Risk:** 후속 단계에서 mockups 디렉터리 존재를 가정한 도구나 사람이 경로를 잘못 판단할 수 있습니다. 영향은 작습니다.
- **Original fix:** Foundation 문장을 '`.working/imports/`는 비어 있고 mockups/wireframes는 Fast path로 만들지 않았다'로 통일합니다.
- **Parent disposition — applied:** 빈 .working/imports와 미생성 mockups/wireframes를 구분했다.
- **Flags:** user decision=False; known open=False; inference=False
- **Original source spans:**
  - `_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md:L41–L41`
    > 현재 `mockups/`, `wireframes/`, `imports/`는 비어 있어 연결할 시각 참고물이 없다.
  - `_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md:L289–L289`
    > `.working/`와 `imports/`는 비어 있고 `mockups/`와 `wireframes/`는 생성하지 않았다.

#### [rubric-opus55/F13] 자기 인증형 커버리지 섹션·토큰 경로 전체 열거·반복 서술이 소비자 가치 없이 드리프트를 유발

- **Category:** Bloat & overspecification
- **Evidence:** EXPERIENCE는 Pass-1 Coverage Inventory에서 자체 커버리지를 단정합니다(F2 참고). Token references에서는 DESIGN 경로 40개를 다시 나열하지만 Component Patterns 규칙은 이를 사용하지 않습니다. A-M1은 두 spine에 걸쳐 여러 번 재서술돼 이미 F9의 불일치로 이어졌습니다.
- **Risk:** 자기 인증 문구가 검증 결과처럼 읽혀 소비자가 커버리지를 과신할 수 있고, 중복 사본은 갱신 때마다 어긋납니다.
- **Original fix:** Pass-1 inventory는 review-evidence나 memlog로 옮기고, Token references는 'DESIGN frontmatter 경로를 따른다' 한 줄과 대비 대상 쌍만 남깁니다. A-M1은 정본 한 곳을 참조하게 합니다.
- **Parent disposition — applied:** 중복 토큰 경로/자기 인증 inventory를 제거하고 A-M1 정본을 참조하게 했다. 과거 inventory는 frozen snapshot에 보존된다.
- **Flags:** user decision=False; known open=False; inference=False
- **Original source spans:**
  - `_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md:L283–L283`
    > ## Pass-1 Coverage Inventory
  - `_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md:L286–L286`
    > State Patterns는 모든 12개 표면을 cold-load, focus, error, offline, access-denied, stale/change에 명시적으로 포함한다.
  - `_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md:L132–L132`
    > 경험 동작은 아래 DESIGN 경로만 사용한다(시각 값은 DESIGN에서 정의).

#### [rubric-opus55/F14] 소스에 비교 제품과 명시적 거부 패턴이 있는데 Inspiration & Anti-patterns 생략 사유가 없음

- **Category:** Shape fit
- **Evidence:** rubric은 소스나 memlog에 참조 제품 또는 거부 패턴이 있으면 해당 섹션을 요구합니다. 브리프에는 투표 가중치·침묵 승인의 비계승이 명시돼 있고, PRD addendum에는 비교 제품이 나옵니다(채택 아님). EXPERIENCE는 침묵 비승인은 규칙에 반영했지만, 투표 가중치 거부와 비교 제품의 비채택을 섹션이나 생략 사유로 드러내지 않습니다. DESIGN의 비정본 후행 섹션 'Sources & Open Items'와 spec 외 frontmatter 키도 엄격한 파서에서는 무시될 수 있습니다.
- **Risk:** 하위 소비자가 consensus-panel에 투표 가중치 같은 거부된 패턴을 재도입하거나, 비교 제품 기능을 참고 사양으로 오인할 수 있습니다.
- **Original fix:** 짧은 Inspiration & Anti-patterns 섹션을 두어 거부 패턴(침묵 승인, 투표 가중치, 발언량 권위)과 비교 제품의 비채택을 기존 규칙에 연결합니다. 또는 생략 사유를 Foundation에 한 줄로 명시합니다.
- **Parent disposition — applied-qualified:** 기존 거부 패턴/비채택 비교 자료를 짧은 Inspiration & Anti-patterns로 연결했다. 실제 엄격 파서 실패 증거는 없고 workflow 필수 메타데이터를 제거하지 않았다.
- **Flags:** user decision=False; known open=False; inference=False
- **Original source spans:**
  - `_bmad-output/initiative-ideapot-shared-context/brief-ideapot-shared-context/brief-ideapot-shared-context.md:L42–L42`
    > 기존 투표 가중치·침묵의 승인 처리·로컬 데몬·사업 모델을 자동 계승하지 않는다.
  - `_bmad-output/initiative-ideapot-shared-context/prd-ideapot-shared-context/addendum.md:L21–L21`
    > IdeaPot에 그대로 채택할 정책이나 수요·성과·독창성의 증거가 아니다.
  - `.agents/skills/bmad-ux/references/validate.md:L37–L37`
    > Required-when-applicable present where triggered (Inspiration when sources / memlog show reference products or rejects; Responsive when multi-surface or breakpoints).

#### [privacy-opus55/F11] 고객 답변이 해석을 바꿀 때 영향 재검토와 이해 정렬 재검토로 이어지는 경로가 S-11에 직접 연결되지 않음

- **Category:** Minority contributions & client relay
- **Evidence:** PRD는 고객 답변이 해석을 바꾸면 판단과 이해 정렬을 다시 검토하라고 합니다. S-11의 연결 흐름은 KF-1과 A-X1-F1뿐이고, KF-1 5단계의 재검토 문장은 S-05/S-06의 '원본 변경'과 판단·합의 의존성만 언급합니다. 고객 답변 자체와 이해 정렬 재검토는 명시되지 않았습니다.
- **Risk:** 고객 답이 들어와도 그 답에 영향을 받는 정렬 표시가 무효화되지 않을 수 있습니다. 그러면 팀이 낡은 해석에 대한 정렬을 근거로 합의를 진행하게 됩니다.
- **Original fix:** KF-1 5단계에 다음을 명시합니다. 해석을 바꾸는 고객 답변은 S-09 영향 재검토로 연결되고, 영향받은 판단과 이해 정렬 범위만 무효화합니다.
- **Parent disposition — applied:** 고객 답변이 해석을 바꾸면 S-09의 판단·정렬·합의·산출물 영향 검토로 연결했다.
- **Flags:** user decision=False; known open=False; inference=False
- **Original source spans:**
  - `_bmad-output/initiative-ideapot-shared-context/prd-ideapot-shared-context/prd-ideapot-shared-context.md:L43–L43`
    > 고객 답변이 해석을 바꾸면 해당 판단과 이해 정렬을 다시 검토한다.
  - `_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md:L68–L68`
    > 질문·고객 답·의견·팀 해석의 출처 구분 및 결과 검토 연결; 고객 상시 참여 불요 | KF-1, A-X1-F1
  - `_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md:L194–L194`
    > S-05/S-06의 원본 변경은 기존 판단·합의 의존성을 찾아 표시한다.

#### [privacy-opus55/F12] 요약에서 보존할 소수 관점을 '의미 있는' 것으로 한정해 요약 작성자(AI 포함)의 재량적 필터가 됨

- **Category:** Minority contributions & client relay
- **Evidence:** context-summary는 '의미 있는' 소수 관점을 줄이지 않는다고만 하고, 무엇이 의미 있는지를 누가 판단하는지는 정하지 않았습니다. PRD는 짧게 보이려고 중요한 이견을 숨기지 말라고 요구합니다.
- **Risk:** 조용한 구성원의 이견이 '의미 없음'으로 판단되어 요약에서 사라질 수 있습니다. 당사자는 이를 알아차리기 어렵습니다(SM-C2의 역효과).
- **Original fix:** 요약은 해당 사안에 연결된 미해결 이견 기록이 존재한다는 사실과 접근 경로를 재량 판단 없이 유지한다고 명시합니다. 요약 표현에 대한 문제 제기는 기존 이의 경로(FR-6/FR-23)를 쓰도록 연결합니다. 새 기능은 추가하지 않습니다.
- **Parent disposition — applied:** 허용된 미해결 이견의 존재·경로를 요약자의 중요도 판단으로 없애지 않고 기존 이의 경로를 유지했다.
- **Flags:** user decision=False; known open=False; inference=True
- **Original source spans:**
  - `_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md:L95–L95`
    > 의미 있는 소수 관점을 줄여 쓰지 않는다.
  - `_bmad-output/initiative-ideapot-shared-context/prd-ideapot-shared-context/prd-ideapot-shared-context.md:L23–L23`
    > 짧게 보이기 위해 중요한 이견을 숨기지도 않는다.

#### [privacy-opus55/F13] 결정 동의 표명 자체가 관련 참여자에게 보이는지가 불명확함(이유의 비공개와 구분되지 않음)

- **Category:** Understanding, stance & assent
- **Evidence:** 행동 분리 규칙은 입장·이유의 비공개 여부와 동의 여부를 독립 설정으로 둡니다. Voice 예시는 동의 여부는 보이고 이유만 비공개일 수 있다고 암시합니다. PRD는 합의가 참조한 표명을 확인할 수 있어야 한다고 요구합니다. 결정 동의 표명 자체를 비공개로 둘 수 있는지는 명시되어 있지 않습니다.
- **Risk:** 동의 표명까지 비공개로 구현되면 합의를 검증할 수 없습니다. 반대로 이유까지 강제로 공개되면 FR-12의 비공개 이유 보호를 위반합니다.
- **Original fix:** consensus-panel에 다음을 명시합니다. 결정 동의·이견·보류 표명은 해당 결정의 관련 참여 범위에서 확인할 수 있고, 이유와 입장 이력은 기존 권한 통제를 따릅니다.
- **Parent disposition — applied:** 동의/이견/보류 표명은 결정의 허용된 관련 참여 범위에서 확인하며 이유/개인 이력 권한은 분리했다.
- **Flags:** user decision=False; known open=False; inference=False
- **Original source spans:**
  - `_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md:L113–L113`
    > 개인 입장이나 이유의 비공개 여부와 동의 여부도 독립 설정이다.
  - `_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md:L82–L82`
    > 이번 결정에 동의하지 않았습니다. 이유는 공유되지 않았습니다.
  - `_bmad-output/initiative-ideapot-shared-context/prd-ideapot-shared-context/prd-ideapot-shared-context.md:L178–L178`
    > 합의가 참조한 내용·관련 구성원·표명·조건·불확실성을 확인할 수 있다.

#### [accessibility-opus55/F7] 메타 텍스트 단독 표시 금지 대상에 버전·최신 여부·검증 상태가 빠짐

- **Category:** Reading & zoom
- **Evidence:** 메타는 '출처·버전'을 표현하고, 메타 단독 표시 금지 대상은 이견·권한·미해결뿐입니다. 그러나 버전/최신 여부는 stale·정렬·합의 판단의 핵심 상태로 context-header에 요구됩니다.
- **Risk:** '최신 아님'·'오프라인' 같은 판단 영향 상태가 가장 작은 13px 보조 텍스트로만 표시될 수 있습니다.
- **Original fix:** L212의 대상 목록에 버전·최신 여부·오프라인·검증 상태를 추가합니다.
- **Parent disposition — applied:** 버전/최신·오프라인·검증 상태도 작은 메타 텍스트만으로 표현하지 않도록 했다.
- **Flags:** user decision=False; known open=False; inference=False
- **Original source spans:**
  - `_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/DESIGN.md:L210–L210`
    > 메타는 출처·버전 같은 보조 정보를 표현한다.
  - `_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/DESIGN.md:L212–L212`
    > 메타 텍스트를 중요한 이견·권한·미해결 상태의 유일한 표시로 쓰지 않는다.
  - `_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md:L94–L94`
    > 사안명, 목적, 버전/최신 여부, 뷰(탐색/공식), 관련성 범위를 표시한다.

#### [accessibility-opus55/F9] 차단·진행 중 행동의 비활성 표시와 이유 전달 규칙 부재

- **Category:** Assistive semantics & announcements
- **Evidence:** 동의 부재 시 공식화를 '막고', 제출 중 중복 실행을 '막는다'고 합니다. 그러나 해당 컨트롤이 숨겨지는지, 비활성화되는지, 활성 상태로 이유를 안내하는지가 없습니다. 비활성 컨트롤이 키보드로 도달되지 않을 때 이유를 어디서 읽는지도 정해져 있지 않습니다.
- **Risk:** 키보드·스크린리더 사용자는 공식화가 왜 불가능한지 알 수 없습니다. 비활성 표시만으로는 차단 사유인 미해결 이견·동의 부재를 전달하지 못합니다.
- **Original fix:** action-control에 규칙을 추가합니다: 차단된 행동은 포커스 가능한 인접 텍스트로 차단 이유와 필요한 다음 단계를 제공하고, 비활성 스타일만으로 상태를 전달하지 않습니다.
- **Parent disposition — applied:** 차단 이유/다음 단계를 키보드로 읽을 수 있는 인접 설명과 상태 라벨로 제공한다.
- **Flags:** user decision=False; known open=False; inference=False
- **Original source spans:**
  - `_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md:L201–L201`
    > 관련 구성원이 동의하지 않으면 S-08 공식화를 막고
  - `_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md:L109–L109`
    > 제출 중 중복 실행을 막고 취소 가능성과 커밋 완료를 구분한다.

#### [accessibility-opus55/F13] 터치 목표는 높이만 규정, 폭·간격과 비-action 컨트롤 적용 불명확

- **Category:** Touch targets & motion
- **Evidence:** 최소 높이만 정의되어 있습니다. detail-disclosure와 workspace-nav 항목에는 frontmatter 높이가 없습니다. 상세 열기는 A-M1 제안 모바일 보기의 주된 조작입니다. 모션은 비필수·reduced-motion 존중이 명시되어 결함이 없습니다.
- **Risk:** 좁은 상세 토글이나 인접 내비 항목이 터치·포인터에서 오조작될 수 있습니다.
- **Original fix:** control-min을 폭에도 적용하거나 인접 목표 간 간격 규칙을 둡니다. detail-disclosure·workspace-nav 항목에도 같은 최소 목표를 명시합니다. 새 수치는 만들지 않고 기존 토큰을 재사용합니다.
- **Parent disposition — applied:** control-min의 가로/세로 목표와 인접 구분을 독립 컨트롤·내비·상세에 적용했다.
- **Flags:** user decision=False; known open=False; inference=False
- **Original source spans:**
  - `_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/DESIGN.md:L222–L222`
    > 컨트롤의 터치/포인터 목표 최소 높이는 `{spacing.control-min}`이다.
  - `_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md:L168–L168`
    > 터치/포인터 컨트롤은 충분히 구별되고 포커스/활성 상태가 분명해야 한다.

#### [rubric-astra/F4] 불투명 토큰 대비 계산의 수행 여부가 두 스파인에서 다르다

- **Category:** Inheritance discipline
- **Evidence:** DESIGN은 17개 불투명 토큰 조합의 상대휘도 계산 결과를 기록하고 렌더링 검증과 구분한다. EXPERIENCE는 같은 대비 문맥에서 실제 비율이 미측정이고 실제 측정이 아직 이루어지지 않았다고만 기술한다. DESIGN의 Do's and Don'ts도 ‘이 제안의 대비 비율이 이미 검증됐다’는 주장을 포괄적으로 금지하여, 수행된 토큰 계산과 미수행 UI 검증의 경계가 일관되지 않다.
- **Risk:** 한쪽 문서만 추출한 소비자가 수행된 토큰 계산을 누락하거나, 반대로 계산 결과를 렌더링·접근성 전체의 검증으로 확대 해석할 수 있다.
- **Original fix:** EXPERIENCE와 DESIGN의 금지 문구를 ‘불투명 토큰 조합 계산은 기록되어 있으나 렌더링·합성 배경·실제 구현 조합 및 접근성 전체 검증은 미수행’으로 일치시키고 계산 결과의 기준 위치는 DESIGN으로 유지한다.
- **Parent disposition — applied:** 산술 대비 계산과 실제 렌더링/접근성 검증의 상태를 맞췄다.
- **Flags:** user decision=False; known open=False; inference=False
- **Original source spans:**
  - `_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/DESIGN.md:L199–L199`
    > 2026-10-12의 불투명 토큰 조합 17개에 대한 WCAG 상대휘도 계산에서는 텍스트 13개 조합의 최솟값이 6.66:1, 컨트롤·포커스 4개 조합의 최솟값이 4.35:1로 목표를 충족했다.
  - `_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md:L138–L138`
    > 실제 비율은 미측정이며 디자인 통합 단계에서 검증한다.
  - `_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md:L170–L170`
    > 실제 측정은 아직 이뤄지지 않았다.
  - `_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/DESIGN.md:L273–L273`
    > 이 제안의 대비 비율이 이미 검증됐다고 주장하거나 hover/모션을 유일한 피드백으로 쓴다.

#### [accessibility-astra/F5] 불투명 토큰 대비 계산의 완료 여부가 두 스파인에서 충돌한다

- **Category:** Reading & zoom
- **Evidence:** DESIGN은 불투명 토큰 17개 조합의 상대휘도 계산 결과를 기록하지만 EXPERIENCE는 실제 비율이 미측정이며 실제 측정이 아직 이뤄지지 않았다고 서술한다. 토큰 계산과 렌더링 검증을 구분하면 양립할 수 있으나, 현재 EXPERIENCE 문구에는 그 구별이 없다. 이는 대비 실패 판정이 아니라 검증 상태 기록의 불일치다.
- **Risk:** 후속 검토자가 토큰 계산도 수행되지 않았다고 이해하거나, 반대로 문서의 계산 결과를 실제 UI 대비 검증 완료로 확대 해석할 수 있다.
- **Original fix:** EXPERIENCE의 두 문장을 DESIGN의 기록과 맞춰 불투명 토큰 계산은 기록되어 있고 렌더링·합성 배경·실제 상태 조합 검증은 미완료라고 구분한다. 기존 계산 결과를 실제 제품 접근성 승인으로 표현하지 않는다.
- **Parent disposition — applied:** 토큰 계산 완료와 렌더링/UI 접근성 미검증을 구분했다.
- **Flags:** user decision=False; known open=False; inference=False
- **Original source spans:**
  - `_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/DESIGN.md:L199–L199`
    > 2026-10-12의 불투명 토큰 조합 17개에 대한 WCAG 상대휘도 계산에서는 텍스트 13개 조합의 최솟값이 6.66:1, 컨트롤·포커스 4개 조합의 최솟값이 4.35:1로 목표를 충족했다.
  - `_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md:L138–L138`
    > 실제 비율은 미측정이며 디자인 통합 단계에서 검증한다.
  - `_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md:L170–L170`
    > 실제 측정은 아직 이뤄지지 않았다.

## Mechanical notes

- 실제 provider/model, 응답 ID, stop, 동일 입력 SHA, 원본 visible-answer SHA, 8/6/7-category 구조와 severity 집계 검증 통과.
- 원문 인용 범위 179개 검증; 제공된 인용문 166개는 지정 원문 범위에서 공백 정규화 후 일치. 부재 지적의 빈 quote는 인용문 검증으로 계산하지 않았다.
- 원본 여섯 timeout 오류는 보존했다. stdin=DEVNULL 수정 이후 여섯 호출이 완료됐으며 원래 실패를 완료 리뷰로 승격하지 않았다.
- 수정된 스파인과 원본 리뷰 대상은 다르다. 모든 finding의 문서 반영/일부 거부/사용자·운영 결정 대기 이유는 adjudications.json에 남았다.
- 불투명 색 토큰 17조합 산술 계산은 통과(텍스트 최소 6.66:1, 비텍스트 최소 4.35:1). 렌더링/합성 배경/제품 사용성 증거는 아니다.
- Fast path에 따라 제품 mockup/wireframe은 만들지 않았다. 이 HTML은 검증 보고서이며 제품 UI 시안이 아니다.

## Reviewer files

- [review-rubric.md](review-rubric.md) — `anthropic/claude-opus-5-5`, `msg_011CfxTdxgjbJPxxEbBi1p6K`; [receipt](review-evidence/rubric-opus55-receipt.json).
- [review-privacy.md](review-privacy.md) — `anthropic/claude-opus-5-5`, `msg_011CfxTiBToJip5rALdYpJRY`; [receipt](review-evidence/privacy-opus55-receipt.json).
- [review-accessibility.md](review-accessibility.md) — `anthropic/claude-opus-5-5`, `msg_011CfxTjRyhbkAnwiJNbhPnW`; [receipt](review-evidence/accessibility-opus55-receipt.json).
- [review-rubric-astra.md](review-rubric-astra.md) — `openai-codex/gpt-6-astra`, `resp_00275794d8b2df1c016acce78102e481919bfb36df2b517f05`; [receipt](review-evidence/rubric-astra-receipt.json).
- [review-privacy-astra.md](review-privacy-astra.md) — `openai-codex/gpt-6-astra`, `resp_0f496c86d318eabd016acce77374188191b7262cbc46e8b846`; [receipt](review-evidence/privacy-astra-receipt.json).
- [review-accessibility-astra.md](review-accessibility-astra.md) — `openai-codex/gpt-6-astra`, `resp_0b4e64b1d71c1335016acce783330881918e178a4f27ac955d`; [receipt](review-evidence/accessibility-astra-receipt.json).

## Replay & audit

- [판정 원장](review-evidence/adjudications.json) · [호출 프로토콜](review-evidence/review-protocol.json) · [인용 검증](review-evidence/citation-check.json) · [대비 계산](review-evidence/contrast-token-check.json).
- 원본 오류와 원본 모델 보고서는 보존한다. 같은 입력/모델/프로토콜의 재실행은 같은 확률적 응답을 보장하지 않는다.
- 검토 시점에는 A-M1·spine-only 범위·후행 다듬기가 남아 있었다. 이후 사용자 결정과 다듬기는 [후속 결정 증거](review-evidence/follow-up-decisions.json), [문서 다듬기](review-evidence/editorial-polish.md), [현재 UX 상태](ux-ideapot-shared-context.md)를 따른다. 원본 모델 판정은 그대로 보존한다.
