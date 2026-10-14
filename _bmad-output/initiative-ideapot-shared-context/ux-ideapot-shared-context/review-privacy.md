# Spine Pair Review — IdeaPot / privacy-opus55

- **Actual provider/model:** `anthropic/claude-opus-5-5`
- **Response ID:** `msg_011CfxTiBToJip5rALdYpJRY`
- **Input snapshot SHA-256:** `649613cafb77a898316f5c4f8f9eb45bc10c869d74eded73f3539025d1c67653`
- **Run:** 2026-10-12T13:58:21.254899+00:00 → 2026-10-12T14:03:04.094559+00:00
- **Scope:** document-contract review, not rendered product UI or observed usability

## Overall verdict — adequate

최종 PRD의 핵심 경계는 두 spine에 대체로 행동 계약으로 반영되어 있습니다. 비공개 시작과 소급 공개 금지, 이해·입장·결정 동의·실행·고객 수용의 분리, 불확실성의 사실화 금지, 유한 총 예산, 조용한 직접 기여가 여기에 해당합니다. 다만 몇 가지 경계가 비어 있습니다. 관련성이 없다는 이유로 내비게이션과 링크 접근을 막는 규칙은 누락 당사자의 재개방 경로와 충돌합니다. 공유 중단 후 파생물 처리, 이해 정렬 기록과 비공개 세션 메타데이터의 공개 범위, 알림·영향 표시의 수신자별 권한 적용도 명시되지 않았습니다. 이 때문에 하위 구현이 파생 경로로 비공개 내용을 노출할 위험이 남아 있습니다.

## 1. Private & derived boundaries — adequate

PRD FR-14–16·NFR-1과 addendum L29–38을 기준으로 EXPERIENCE의 S-03/S-04, private-facilitator, sharing-preview, permission-panel, detail-disclosure, Access denied 상태, 정직성/프라이버시 점검(L290)을 대조했습니다. 질문, 요약, 메타데이터, 정렬(readiness), 검색, 계보, 알림, 내보내기 경로를 확인했습니다. DESIGN의 private-facilitator, sharing-preview, permission-panel 시각 규칙도 함께 보았습니다.

### Findings

- **[high] F2 — 공유 중단(철회) 행동과 그 결과가 파생 요약·공식 내용·산출물에 미치는 영향이 UX 계약에 없음** (`_bmad-output/initiative-ideapot-shared-context/prd-ideapot-shared-context/prd-ideapot-shared-context.md:154-154`; `_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md:101-101`; `_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md:106-106`)
  - Evidence: PRD FR-16은 공유 중단 후 새 조회·생성·전달에 변경된 권한을 적용하라고 확정합니다. 그러나 EXPERIENCE에는 권한 확대의 비소급과 외부 사본 회수 비보장만 있습니다. 전문가가 이미 공유한 원문·요약·통찰의 공유를 중단하는 행동, 그리고 그 내용에 의존하는 공유 요약·합의·산출물이 어떻게 표시되고 재검토되는지는 정의되어 있지 않습니다. OQ-7은 보존·삭제·외부 전달 후 통지의 운영 정책이므로 이 확정 요구를 대신하지 못합니다.
  - Risk: 구현자가 공유 철회를 만들지 않거나, 만들더라도 철회한 내용이 이미 반영된 공유 요약·검색 답변·산출물 초안에 계속 남을 수 있습니다. 전문가는 공유 선택을 되돌릴 수 없고, 의존하는 합의는 사라진 근거를 계속 인용할 수 있습니다(FR-3 위반 가능).
  - Fix: S-04/permission-panel에 공유 중단 행동을 추가합니다. 중단 이후의 조회·검색·생성·전달에는 변경된 권한을 적용하고, 그 내용에 의존하는 공유 요약·공식 내용·산출물은 근거 철회와 같은 방식으로 S-09 영향 재검토에 연결한다고 명시합니다. 외부 사본은 회수를 약속하지 않는 기존 문구를 유지하고, 보존·삭제의 구체 운영은 OQ-7에 그대로 둡니다.
  - User decision: False; known open item: False; inference: False
  - Quote: 공유 중단 후 새 조회·생성·전달에 변경된 권한을 적용한다. 이미 외부로 전달된 자료의 회수를 보장하지 않는다.
  - Quote: 이미 전달한 사본 회수는 보장하지 않는다.
  - Quote: 권한 확대는 과거 비공개 원문·파생물·검색·입장/정렬 이력을 소급 공개하지 않는다.

- **[high] F3 — 이해 정렬 기록(검토한 핵심 질문·확인 이유)과 개인별 정렬 상태의 기본 공개 범위가 정의되지 않음** (`_bmad-output/initiative-ideapot-shared-context/prd-ideapot-shared-context/prd-ideapot-shared-context.md:131-131`; `_bmad-output/initiative-ideapot-shared-context/prd-ideapot-shared-context/prd-ideapot-shared-context.md:150-150`; `_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md:102-102`; `_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md:103-103`)
  - Evidence: PRD상 정렬 표시는 검토한 핵심 질문과 확인 이유에 연결되며, 이 질문과 답은 주로 비공개 전문가–AI 대화에서 나옵니다. 파일럿 기본값은 대화와 그 파생물을 비공개로 시작하는 것입니다. EXPERIENCE는 입장과 이력에 대해서만 '별도 표시·권한 통제'를 명시합니다. 정렬 기록 자체, 그리고 consensus-panel 등에서 다른 구성원에게 정렬 상태가 보이는지는 정하지 않았습니다.
  - Risk: 구현자가 합의 화면에 구성원별 정렬 상태와 그 근거 질문·답을 붙일 수 있습니다. 그러면 비공개 문답이 파생 경로로 노출되고, 정렬 여부가 사람별 준비도 지표가 되어 동의 압박이나 사실상의 평가로 작동할 수 있습니다(PRD §7, DESIGN L193의 인물 평가 금지와 충돌).
  - Fix: alignment-record에 다음 규칙을 추가합니다. 정렬 기록(핵심 질문, 답, 확인 이유)은 FR-15 기본값에 따라 비공개로 시작하는 파생물이고, 다른 구성원에게는 본인이 S-04로 선택해 공유한 범위만 보입니다. consensus-panel은 정렬 상태를 동의의 전제 조건이나 사람별 준비도 표시로 쓰지 않습니다.
  - User decision: False; known open item: False; inference: False
  - Quote: 표시에는 사안·맥락 범위·버전·검토한 핵심 질문과 확인 이유가 연결된다.
  - Quote: 전문가–AI 대화와 파생 요약·통찰은 비공개로 시작한다.
  - Quote: 입장과 이력은 별도로 표시·권한 통제한다.
  - Quote: 먼저 결정 문구·버전·조건·불확실성·관련 구성원/참여 이유와 각 명시 입장을 보여준다.

- **[medium] F4 — 비공개 세션의 메타데이터(존재·시점·주제·예산 소진·미해결 상태)가 파생 정보로 분류되지 않음** (`_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md:210-210`; `_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md:106-106`; `_bmad-output/initiative-ideapot-shared-context/prd-ideapot-shared-context/prd-ideapot-shared-context.md:154-154`)
  - Evidence: KF-2는 자동 질문 예산의 잔여·소진을 S-12 설정 화면에서도 확인한다고 하고, permission-panel은 사용자·파생물·수신자별 권한과 실제 효과를 보여준다고 합니다. 그러나 누가 이 정보를 보며, 타인의 비공개 세션이 존재한다는 사실이나 그 시점·소비량이 노출되지 않는지는 정의되어 있지 않습니다. PRD는 제목·추론을 통한 노출도 금지합니다.
  - Risk: 설정 권한자나 동료가 예산 소비 기록, 세션 목록, 파생물 권한 표를 통해 특정 구성원이 언제 어떤 사안을 비공개로 탐구했는지 추론할 수 있습니다. 이는 사적 추론 감시(addendum L38에서 배제)에 가까운 효과를 낳습니다.
  - Fix: 비공개 세션의 존재·주제·시점·개인별 소비량·미해결 상태도 비공개 파생물로 취급한다고 명시합니다. S-12는 정책 값과 설정 상태만, permission-panel은 사용자 본인이 볼 권한이 있는 파생물만 보여주도록 한정합니다.
  - User decision: False; known open item: False; inference: True
  - Quote: 자동 질문의 총 예산과 잔여/소진은 S-03 및 권한 설정 S-12에서 확인된다.
  - Quote: 현재 사용자·자료·파생물·수신자별 권한과 실제 효과를 보여준다.
  - Quote: 원문을 숨긴 채 요약·인용·제목·추론으로 비공개 내용을 노출하지 않는다.

- **[medium] F5 — 알림 문구와 영향 검토의 '영향받은 사람' 표시가 수신자별 접근 경계 적용 채널로 명시되지 않음** (`_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md:151-151`; `_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md:107-107`; `_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md:104-104`; `_bmad-output/initiative-ideapot-shared-context/prd-ideapot-shared-context/prd-ideapot-shared-context.md:219-219`)
  - Evidence: Access denied 상태는 제한 상세의 노출 차단 채널로 요약·검색·내보내기만 열거합니다. attention-list는 관련 변경·이유·영향을 전달하고, impact-review는 영향받은 사람을 표시합니다. 그러나 알림 본문이나 영향 대상 목록을 수신자 각자의 현재 권한으로 다시 필터링한다는 규칙은 없습니다.
  - Risk: '근거 X 철회' 같은 알림이나 영향 대상 목록이, 해당 자료에 접근할 수 없는 수신자에게 제한 자료의 제목이나 타인의 비공개 정렬·입장 의존 여부를 드러낼 수 있습니다.
  - Fix: Access denied 처리 채널에 알림과 S-09 영향 표시를 추가합니다. 알림과 영향 목록은 수신자의 현재 권한으로 렌더링하고, 접근 불가 대상은 이름이나 제목 없이 일반 문구와 권한 요청 경로로만 표시한다고 명시합니다.
  - User decision: False; known open item: False; inference: False
  - Quote: 제한 상세는 요약·검색·내보내기로도 노출되지 않는다.
  - Quote: 사용자에게 적용된 알림 범위·묶음 설정에 따라 관련 변경·이유·영향·필요 행동을 전달한다.
  - Quote: 바뀐 근거부터 의존 사실/가정/정렬/합의/산출물·영향받은 사람을 표시한다.
  - Quote: 조회·검색·생성·내보내기에 현재 권한을 적용한다.

## 2. Understanding, stance & assent — strong

PRD §4 용어와 FR-11·12·21·22를 EXPERIENCE Foundation L43, 행동 분리 규칙 L113, alignment-record·consensus-panel, Voice L80–85, KF-1 6–8, KF-2 5–7, A-X1-F2 3–5와 대조했습니다. 이해·입장·결정 동의·공식화·실행·고객 수용의 분리를 확인했습니다. 다수결, 점수, 침묵 승인 같은 규칙이 새로 만들어지지 않았는지도 확인했습니다.

### Findings

- **[low] F13 — 결정 동의 표명 자체가 관련 참여자에게 보이는지가 불명확함(이유의 비공개와 구분되지 않음)** (`_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md:113-113`; `_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md:82-82`; `_bmad-output/initiative-ideapot-shared-context/prd-ideapot-shared-context/prd-ideapot-shared-context.md:178-178`)
  - Evidence: 행동 분리 규칙은 입장·이유의 비공개 여부와 동의 여부를 독립 설정으로 둡니다. Voice 예시는 동의 여부는 보이고 이유만 비공개일 수 있다고 암시합니다. PRD는 합의가 참조한 표명을 확인할 수 있어야 한다고 요구합니다. 결정 동의 표명 자체를 비공개로 둘 수 있는지는 명시되어 있지 않습니다.
  - Risk: 동의 표명까지 비공개로 구현되면 합의를 검증할 수 없습니다. 반대로 이유까지 강제로 공개되면 FR-12의 비공개 이유 보호를 위반합니다.
  - Fix: consensus-panel에 다음을 명시합니다. 결정 동의·이견·보류 표명은 해당 결정의 관련 참여 범위에서 확인할 수 있고, 이유와 입장 이력은 기존 권한 통제를 따릅니다.
  - User decision: False; known open item: False; inference: False
  - Quote: 개인 입장이나 이유의 비공개 여부와 동의 여부도 독립 설정이다.
  - Quote: 이번 결정에 동의하지 않았습니다. 이유는 공유되지 않았습니다.
  - Quote: 합의가 참조한 내용·관련 구성원·표명·조건·불확실성을 확인할 수 있다.

## 3. Conditional epistemics & corrections — adequate

PRD FR-5–7·NFR-2와 claim-record, source-record, S-05 입력별 출처 표, KF-3과 실패 경로, OQ-9를 대조했습니다. 검증된 사실·조건부 가정·if 전제·불확실성의 구분, 철회와 접근 상실의 구분, 원기록 보존, 합의에 의한 사실화 금지를 확인했습니다. 파생 출력(요약·답변·알림)으로 조건 상태가 전파되는지도 살폈습니다.

### Findings

- **[medium] F8 — 조건부 가정·if 전제의 상태가 요약·검색/AI 답변·알림 같은 파생 출력으로 전파된다는 규칙이 없음** (`_bmad-output/initiative-ideapot-shared-context/prd-ideapot-shared-context/prd-ideapot-shared-context.md:113-113`; `_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md:95-95`; `_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md:97-97`)
  - Evidence: claim-record는 네 가지 인식 상태를 구분하고, 외부 전달과 산출물은 조건·불확실성을 유지합니다. 그러나 context-summary 규칙은 '불확실성'만 열거하고, 조건부 가정이나 if 전제에서 도출된 결론의 상태와 의존 관계를 함께 표시해야 하는지는 말하지 않습니다. PRD FR-7은 모든 출력에 대해 무조건적 사실로 출력하지 말 것을 요구합니다.
  - Risk: 요약이나 AI 질의 답변이 if 전제에서 나온 결론을 평서문으로 압축할 수 있습니다. 그러면 소비자가 이를 검증된 판단으로 오인하고, 전제가 바뀌어도 그 출력이 영향 대상으로 인식되지 않을 수 있습니다.
  - Fix: context-summary, 공유 맥락 질의 답변, attention-list에 다음 문장을 추가합니다. 조건부 가정이나 if 전제에 의존하는 결론은 그 전제의 상태 이름과 의존 링크를 함께 표시하고, 전제 변경 시 S-09 영향 대상에 포함합니다.
  - User decision: False; known open item: False; inference: False
  - Quote: 조건부 가정이나 if 전제에서 나온 결론을 무조건적 사실로 출력하지 않는다.
  - Quote: 판단·변경·불확실성·이견·근거 접근 한계·현재 사용자 행동을 우선 요약한다.
  - Quote: 검증된 사실/조건부 가정/if 전제/불확실성을 구분하고

## 4. Attention & bounded questioning — adequate

PRD FR-10·17–19·NFR-3·NFR-6을 attention-list, context-summary, detail-disclosure, permission-panel의 개인 알림 범위, Interaction Primitives L160–162, KF-2 3–4, A-X1-F1 2·4, A-X1-F2 2, OQ-4와 대조했습니다. 유한 총 예산의 적용 단위와 기존 답 재사용의 경계를 중점적으로 확인했습니다.

### Findings

- **[medium] F6 — '기존 답 재사용'에 비공개 경계와 '타인의 답으로 이해 단정 금지' 규칙이 붙어 있지 않음** (`_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md:210-210`; `_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md:255-255`; `_bmad-output/initiative-ideapot-shared-context/prd-ideapot-shared-context/prd-ideapot-shared-context.md:168-168`)
  - Evidence: KF-2와 A-X1-F2는 중복 질문을 피하려고 기존 답을 참조·활용하라고 합니다. 그러나 그 답이 다른 구성원의 비공개 세션에서 나온 경우 재사용할 수 있는지는 정하지 않았습니다. PRD FR-19의 '다른 사람의 답변만으로 해당 전문가가 이해했다고 단정하지 않는다'는 확인 조건도 EXPERIENCE에 명시적으로 이어지지 않았습니다. A-X1-F2의 '한쪽 답변'은 사람–AI 양측을 가리킵니다.
  - Risk: AI가 'A가 이미 답했다'며 B에게 비공개 답의 내용을 암시해 추론 경로로 노출할 수 있습니다. 또는 질문 부담을 줄이려고 B의 핵심 질문을 건너뛰어 이해를 추정하게 될 수 있습니다.
  - Fix: 재사용 대상을 질문자와 수신자가 모두 접근할 수 있는 공유 내용으로 한정하고, 비공개 답은 그 소유자의 세션 안에서만 활용한다고 명시합니다. alignment-record에는 '다른 구성원의 답변은 해당 구성원의 핵심 질문 확인을 대신하지 않는다'는 FR-19 문장을 추가합니다.
  - User decision: False; known open item: False; inference: False
  - Quote: AI/전문가는 질문 대상을 적절히 정하고 중복 질문 전 기존 답을 참조한다.
  - Quote: 기존 답을 활용하고 이유 없는 반복 질문·팀 전체 토큰 알림을 피한다.
  - Quote: 다른 사람의 답변만으로 해당 전문가가 이해했다고 단정하지 않는다.

- **[medium] F7 — '총 유한 한도'의 적용 단위와, 다른 구성원에게 보내는 AI 질문의 포함 여부가 미정** (`_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md:162-162`; `_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md:209-209`; `_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md:274-274`; `_bmad-output/initiative-ideapot-shared-context/prd-ideapot-shared-context/prd-ideapot-shared-context.md:127-127`)
  - Evidence: EXPERIENCE는 자동 질문과 자기 질문이 하나의 총 한도를 공유하고 하위 세션이 이를 상속한다고 합니다. 그러나 그 총량이 세션·사안·구성원·공간 중 어디에 걸리는지는 정하지 않았습니다. AI가 공유 사안에서 관련 전문가에게 보내는 질문이 같은 예산을 소비하는지도 정하지 않았습니다. OQ-4는 수치·재개 권한·무응답 처리만 다루고 적용 단위는 다루지 않습니다.
  - Risk: 적용 단위가 없으면 세션을 새로 열거나 대상을 바꾸는 방식으로 사실상 한도를 우회할 수 있습니다. 또 구성원에게 보내는 AI 질문이 무한정 쌓여 관련 구성원의 질문 부담이 커질 수 있습니다(FR-10, NFR-6, SM-C1).
  - Fix: OQ-4의 결정 항목에 '한도의 적용 단위와 구성원 대상 AI 질문의 포함 여부'를 추가합니다. 결정 전에는 자동 질문을 시작하지 않는다는 기존 경계를 그대로 적용합니다. 수치는 만들지 않습니다.
  - User decision: True; known open item: False; inference: False
  - Quote: 자동 질문·AI 자기 질문은 사전에 정한 총 유한 한도를 공유한다.
  - Quote: AI는 S-03 또는 공유 가능한 사안 질문에서 상충 해석·소수 관점·사각지대에 대한 이유 있는 질문을 제안한다.
  - Quote: 질문 예산 수치·재개 권한·무응답 처리: 사용자; 자동 질문 시작 전
  - Quote: 내부 자기 질문이나 다른 퍼실리테이터 호출로 한도를 우회하거나 자동으로 무한 갱신하지 않는다.

## 5. Minority contributions & client relay — strong

PRD §2–3, FR-8, FR-25와 브리프 addendum L11의 조용한 구성원 기여를 기준으로 KF-1 3–5·9, S-11, S-05 오프라인 기록 행, context-summary, DESIGN L193·L270을 대조했습니다. 공개 발언이나 AI 문답이 필수가 아닌 직접 기여 경로, 소수 관점 보존, 고객 진술과 팀 해석의 분리, 무응답 비추정, 고객 수용과 내부 합의의 분리를 확인했습니다.

### Findings

- **[low] F11 — 고객 답변이 해석을 바꿀 때 영향 재검토와 이해 정렬 재검토로 이어지는 경로가 S-11에 직접 연결되지 않음** (`_bmad-output/initiative-ideapot-shared-context/prd-ideapot-shared-context/prd-ideapot-shared-context.md:43-43`; `_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md:68-68`; `_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md:194-194`)
  - Evidence: PRD는 고객 답변이 해석을 바꾸면 판단과 이해 정렬을 다시 검토하라고 합니다. S-11의 연결 흐름은 KF-1과 A-X1-F1뿐이고, KF-1 5단계의 재검토 문장은 S-05/S-06의 '원본 변경'과 판단·합의 의존성만 언급합니다. 고객 답변 자체와 이해 정렬 재검토는 명시되지 않았습니다.
  - Risk: 고객 답이 들어와도 그 답에 영향을 받는 정렬 표시가 무효화되지 않을 수 있습니다. 그러면 팀이 낡은 해석에 대한 정렬을 근거로 합의를 진행하게 됩니다.
  - Fix: KF-1 5단계에 다음을 명시합니다. 해석을 바꾸는 고객 답변은 S-09 영향 재검토로 연결되고, 영향받은 판단과 이해 정렬 범위만 무효화합니다.
  - User decision: False; known open item: False; inference: False
  - Quote: 고객 답변이 해석을 바꾸면 해당 판단과 이해 정렬을 다시 검토한다.
  - Quote: 질문·고객 답·의견·팀 해석의 출처 구분 및 결과 검토 연결; 고객 상시 참여 불요 | KF-1, A-X1-F1
  - Quote: S-05/S-06의 원본 변경은 기존 판단·합의 의존성을 찾아 표시한다.

- **[low] F12 — 요약에서 보존할 소수 관점을 '의미 있는' 것으로 한정해 요약 작성자(AI 포함)의 재량적 필터가 됨** (`_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md:95-95`; `_bmad-output/initiative-ideapot-shared-context/prd-ideapot-shared-context/prd-ideapot-shared-context.md:23-23`)
  - Evidence: context-summary는 '의미 있는' 소수 관점을 줄이지 않는다고만 하고, 무엇이 의미 있는지를 누가 판단하는지는 정하지 않았습니다. PRD는 짧게 보이려고 중요한 이견을 숨기지 말라고 요구합니다.
  - Risk: 조용한 구성원의 이견이 '의미 없음'으로 판단되어 요약에서 사라질 수 있습니다. 당사자는 이를 알아차리기 어렵습니다(SM-C2의 역효과).
  - Fix: 요약은 해당 사안에 연결된 미해결 이견 기록이 존재한다는 사실과 접근 경로를 재량 판단 없이 유지한다고 명시합니다. 요약 표현에 대한 문제 제기는 기존 이의 경로(FR-6/FR-23)를 쓰도록 연결합니다. 새 기능은 추가하지 않습니다.
  - User decision: False; known open item: False; inference: True
  - Quote: 의미 있는 소수 관점을 줄여 쓰지 않는다.
  - Quote: 짧게 보이기 위해 중요한 이견을 숨기지도 않는다.

## 6. Participation, reopening & execution — adequate

PRD FR-20·23·24와 그 파일럿 정책 L191, OQ-2를 IA 폐쇄 지도 L71, workspace-nav, impact-review, KF-3 3–6과 실패 경로, OQ-2(UX)와 대조했습니다. 누락 당사자의 발견·이의 경로, 참여 범위 재판단, 중요성·위험·가역성에 따른 부분 실행, 실행 유지와 합의의 분리를 확인했습니다.

### Findings

- **[high] F1 — 권한이 있어도 '관련성'이 없으면 사안을 숨기고 링크 접근을 차단해, 누락 당사자가 스스로 영향을 발견하고 이의를 제기할 수 없음** (`_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md:71-71`; `_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md:93-93`; `_bmad-output/initiative-ideapot-shared-context/prd-ideapot-shared-context/prd-ideapot-shared-context.md:174-174`; `_bmad-output/initiative-ideapot-shared-context/prd-ideapot-shared-context/prd-ideapot-shared-context.md:185-185`)
  - Evidence: IA 폐쇄 지도는 관련성과 권한을 같은 조건으로 묶습니다. 그래서 관련성이 없으면 내비게이션에서 숨길 뿐 아니라 이미 도달한 링크도 접근 불가로 처리합니다. 반면 workspace-nav와 PRD는 숨김 기준을 권한으로 두고, 제외된 당사자가 직접 이의를 제기하는 경로를 요구합니다. 관련성 판정에서 빠진 사람이 바로 PRD가 말하는 누락 당사자입니다.
  - Risk: 하위 구현이 관련성 표시를 접근 제어로 사용하게 됩니다. 그러면 시스템이나 제품 오너의 관련성 판단에서 빠진 영향 당사자는 사안을 찾을 수도, 열 수도 없습니다. FR-20·23의 재개방이 시스템이 이미 아는 사람에게만 가능해지고, 포용적 재합의가 사실상 무력화됩니다.
  - Fix: L71의 숨김·접근 불가 조건을 '권한 없음'으로 한정해야 합니다. 권한은 있으나 관련성으로 지정되지 않은 구성원에게는 사안이 덜 두드러지더라도 탐색과 열람이 가능해야 하고, S-09에서 영향 이의를 제기하는 진입점을 유지한다고 명시합니다. 관련성은 알림·질문 대상과 참여 범위에만 쓰고 접근 권한으로 쓰지 않는다는 문장을 덧붙입니다.
  - User decision: False; known open item: False; inference: False
  - Quote: 관련성/권한이 없으면 탐색 내비게이션에는 숨기고, 이미 도달한 링크는 비공개 이름·제목을 노출하지 않는 안전한 접근 불가 결과를 낸다.
  - Quote: 사용자가 권한 있는 공간과 사안만 목적·현재 위치와 함께 탐색한다.
  - Quote: 제외된 당사자가 영향을 설명하며 이의를 제기하면 범위와 근거를 재검토한다.
  - Quote: 빠진 당사자는 이의를 제기하고 새 합의에 참여할 수 있다.

- **[medium] F9 — 영향받은 가역 실행이 공동 판단 없이 '조건 기록'만으로 지속되는 것으로 읽히며, 가역성 분류 이견과 판단 대기 상태가 없음** (`_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md:104-104`; `_bmad-output/initiative-ideapot-shared-context/prd-ideapot-shared-context/prd-ideapot-shared-context.md:191-191`; `_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md:235-235`)
  - Evidence: PRD 파일럿 정책은 영향받은 실행을 제품 오너와 관련 구성원이 함께 확인하고, 가역 실행도 위험·유지 조건을 명시해 판단하라고 합니다. EXPERIENCE impact-review는 가역 작업에 대해 '조건/이유를 남긴다'고만 쓰고 있어 공동 판단 절차를 생략한 것처럼 읽힙니다. 가역 여부나 중요성에 대한 이견, 영향 범위가 미확정일 때의 실행 표시도 정의되지 않았습니다.
  - Risk: 한 사람이 작업을 '가역'으로 분류해 메모만 남기고 실행을 계속할 수 있습니다. 그러면 영향받은 구성원의 공동 판단이 우회되고, 실제로는 비가역인 실행이 정지되지 않을 수 있습니다.
  - Fix: impact-review에 다음을 명시합니다. 가역 실행도 공동 판단 기록(주체·위험·유지 조건)이 있어야 '유지'로 표시합니다. 분류에 이견이 있거나 영향 범위가 미확정이면 '판단 대기'로 표시합니다. 판단 대기 중 가역 실행을 계속할지의 기본값은 사용자 결정으로 OQ-2에 기록합니다.
  - User decision: True; known open item: False; inference: True
  - Quote: 영향받는 되돌릴 수 없는 실행은 판단까지 정지, 무관한 작업은 가능, 가역적 작업은 조건/이유를 남긴다.
  - Quote: 되돌릴 수 있는 실행도 위험과 유지 조건을 명시해 판단한다.
  - Quote: 영향이 불명확하면 S-09는 범위를 미확정으로 남기고 임의 확정하지 않는다.

- **[medium] F10 — 참여 범위 이의를 제품 오너와 이의 제기자가 함께 판단하지만, 합의가 안 될 때의 결과와 기록 상태가 없음** (`_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md:229-229`; `_bmad-output/initiative-ideapot-shared-context/prd-ideapot-shared-context/prd-ideapot-shared-context.md:186-186`; `_bmad-output/initiative-ideapot-shared-context/brief-ideapot-shared-context/addendum.md:48-48`)
  - Evidence: KF-3은 이의가 제기되면 제품 오너와 새로 관련된 당사자가 범위를 다시 판단한다고 합니다. 그러나 두 사람의 판단이 갈릴 때 이의가 어떤 상태로 남는지(수용·미해결·거절과 이유)는 정의되지 않았습니다. PRD는 이의의 현재 상태 기록을 요구하고, 브리프 부록은 관련성 판정 기준을 미정으로 남겼습니다. 이 항목은 최종 PRD나 UX의 열린 항목 표에는 없습니다.
  - Risk: 제품 오너가 이의를 조용히 기각하면 단독 판단으로 참여가 배제되는 결과가 됩니다. 이의 제기자는 자기 이의의 현재 상태와 이유를 확인할 수 없습니다.
  - Fix: S-09에 이의 상태(검토 중·수용·미해결·거절)와 판단 주체·이유를 기록하고 이의 제기자에게 보여준다는 규칙을 추가합니다. 판단이 엇갈릴 때의 해결 방식은 새 정책으로 만들지 말고, 사용자 결정 항목으로 Open Decisions에 올립니다.
  - User decision: True; known open item: True; inference: False
  - Quote: 영향 범위에 이의를 제기한 사람이 있으면 S-09에서 제품 오너와 새로 관련된 당사자가 참여 이유와 범위를 다시 판단한다.
  - Quote: 이의의 사안·영향·재논의 범위와 현재 상태가 기록된다.
  - Quote: 관련성·영향의 판정 기준과 이의 중 기존 결정의 효력은 미정이다.

## Limits

- 렌더링된 제품 UI, 관찰된 사용성, 구현은 검증하지 않았습니다.
- 이번 검토는 개인정보·합의·주의 부담 렌즈만 수행했으며, 다른 렌즈나 다른 모델의 출력은 보지 않았습니다.
- 인용은 동결된 스냅샷의 행 번호를 기준으로 했습니다. 스냅샷에 포함되지 않은 decisions.md, discussion.md, PRD .memlog.md는 검토하지 않았습니다.
- A-M1 모바일 경계와 A-V1 시각 수치는 알려진 미결 제안이므로 결함으로 평가하지 않았습니다.
- 런타임 동작이나 실제 권한 적용은 문서 계약으로만 판단했으며, 실행 증거가 없습니다.
