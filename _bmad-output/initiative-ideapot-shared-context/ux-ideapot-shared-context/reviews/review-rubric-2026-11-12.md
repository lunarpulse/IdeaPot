# Spine Pair Review — IdeaPot

## Overall verdict
오늘 추가된 탐색 구성·기본 보기 예산·모드 기억·AI 진행 안내는 대부분 계약으로 내려왔고, 고정 토큰·19개 컴포넌트·시안 링크도 유지됐다. 다만 같은 문서 안의 모바일 시작 모드와 개요 순서가 충돌하며, 확정된 로케일·운영 정책과 자동 호출 정의가 빠지거나 미정으로 남아 하위 구현의 분기 위험이 있다.

범위: `a197247..d2b3dc0`의 spine 변경과 현재 두 문서, frontmatter 출처의 여정/요구사항, D63–D82를 대조했다. 코드·실제 렌더링·접근성 실행 검증은 하지 않았다. 아래 상대 경로는 UX 폴더 기준이다. 합계: **critical 0 / high 2 / medium 4 / low 0**.

## 1. Flow coverage — strong
PRD의 UJ-1 민서, UJ-2 지민, UJ-3 준호 제목은 KF-1..3에서 그대로 유지된다(PRD:33,45,49; EXPERIENCE.md:247,264,283). 각 흐름에 실명 별칭 주인공·번호 단계·Climax·실패 경로가 있다. FR-1..29와 NFR-1..6은 세 핵심 흐름 및 A-X1-F1/F2의 적용 범위에 포함된다(EXPERIENCE.md:249–323). 브리프의 초기 계획·개발 중 방향 수정·컨설팅 중계도 각각 KF-2·3·1로 연결된다. 각 FR마다 독립 여정을 복제하지 않은 것은 적절하다.

### Findings
없음.

## 2. Token completeness — strong
DESIGN frontmatter의 colors 13개, typography 4개 역할, rounded 2개, spacing 14개와 components 19개를 추출했다(DESIGN.md:15–205). 색은 모두 hex 문자열이며, 글꼴 객체·CSS 치수·컴포넌트 객체는 design-md-spec의 형식에 맞는다. 두 spine의 `{colors.*}`, `{typography.*}`, `{rounded.*}`, `{spacing.*}` 참조는 정의에 도달한다. 대비 목표 및 부하를 지는 텍스트/컨트롤 조합은 DESIGN.md:220–234에 명시되어 있다. 다크 모드는 미약속이 아니라 제품 전환 미노출로 명확해 별도 dark pair 누락은 없다(DESIGN.md:212).

### Findings
없음. 토큰 이름·값을 바꿀 필요가 없다.

## 3. Component coverage — strong
양쪽 frontmatter 및 시각/행동 표의 19개 이름이 일치한다(DESIGN.md:65–205,275–293; EXPERIENCE.md:14–33,137–155): `workspace-nav`, `context-header`, `context-summary`, `context-views`, `claim-record`, `relation-list`, `source-record`, `private-facilitator`, `sharing-preview`, `alignment-record`, `consensus-panel`, `impact-review`, `artifact-panel`, `permission-panel`, `attention-list`, `feedback-message`, `action-control`, `input-control`, `detail-disclosure`. 각 행에 실제 시각·행동 규칙이 있으며 신규 영역/상태는 새 컴포넌트를 요구하지 않는다.

### Findings
없음. 19개 레지스트리는 그대로 유지한다.

## 4. State coverage — adequate
S-01..12 모두 cold-load·empty·focus·error·offline·access-denied·stale의 적용 범위와 처리가 있다(EXPERIENCE.md:182–192). 공유 무효화, 예산 소진, 미해결, 일부 관점 누락, 비동기 보조기술 안내도 별도로 정의되어 있다(:193–198,208,262–323). 신규 진행 상태는 단계·경과·포커스 비탈취·실패를 담았지만 요청 수명 경계가 빠졌다.

### Findings
- **medium — 진행 표시 중단과 작업 결과의 구별 누락.** EXPERIENCE.md:194는 요청 후 완료 전 진행 안내와 재시도만 정하고, 화면 이탈/응답 스트림 단절 시 진행 관찰이 끝나도 작업 결과는 이미 반영될 수 있다는 경계를 정하지 않는다. D77은 AI뿐 아니라 connector 가져오기에도 적용하며 요청자 전용·화면 이탈 시 표시 종료·commit 불변을 명시한다(`../forge-ideapot-shared-context/decisions.md:560–563`). 이 공백에서는 화면을 떠난 작업을 취소/실패로 오인하거나 중복 요청할 수 있다. *Fix:* 같은 상태 행에 connector 적용, 요청자 한정, 관찰 종료≠작업 취소, 재진입 시 실제 결과 확인 후 가능한 행동 안내를 추가한다. 전송 프로토콜 자체는 아키텍처에 위임한다.

## 5. Visual reference coverage — strong
`mockups/`의 전체 파일은 아래 5개다. **모두 양쪽 spine에서 해당 배치/표면을 설명하는 인라인 링크로 연결되어 있고 고아 파일은 없다.**

| 파일 | DESIGN.md | EXPERIENCE.md | 설명 |
|---|---|---|---|
| `mockups/s01-workspace-home.html` | :255 | :74 | 신규 공간 홈 |
| `mockups/s02-topic-workbench.html` | :255 | :74 | 사안 개요·노트북/간단보기 |
| `mockups/s03-private-facilitation.html` | :255 | :74 | 비공개 보조 패널·누락/부분완료/소진 |
| `mockups/s04-sharing-preview.html` | :255 | :74 | 공유 미리보기·파생물 차단 |
| `mockups/s08-consensus.html` | :255 | :74 | 정렬/결정/공식화 분리·최신 아님 |

`imports/`, `wireframes/` 아래 파일은 발견되지 않았다. 나머지 표면은 명시적 spine-only이고, spine 우선 및 시안 세부가 추가 계약이 아니라는 경계도 있다(EXPERIENCE.md:42,74; DESIGN.md:255). 시안의 배치를 독립 정본으로 판정하지 않았다.

### Findings
없음.

## 6. Bloat & overspecification — adequate
토큰을 재정의하는 픽셀 나열은 없고 기본 보기 예산은 D74의 합의값이므로 과잉 지정이 아니다. 권한·이견·조건 보존의 반복은 표면별 구현 경계를 설명한다. 다만 오늘 추가한 개요 규칙 자체의 순서가 결정 기록과 어긋난다.

### Findings
- **medium — ‘다음 한 걸음’의 최상단 위치가 다른 순서로 규정됨.** EXPERIENCE.md:93은 `context-summary → attention-list의 내게 필요한 행동 → 영역별 상태` 순서를 고정하고 :94는 다음 한 걸음을 attention-list 첫 항목으로 둔다. 반면 D73은 개요 **맨 위**에 다음 한 걸음을 둔다(`../forge-ideapot-shared-context/decisions.md:536`). 이대로면 핵심 판단 요약 뒤로 행동 안내가 밀리는 구현과 최상단 구현이 모두 생긴다. *Fix:* 기존 컴포넌트만 써서 다음 한 걸음의 최상단 위치와 나머지 요약·행동 목록·상태의 순서를 하나로 확정해 :93–94를 맞춘다.

## 7. Inheritance discipline — thin
양쪽 sources 5개는 존재하는 동일 파일을 가리키고, UJ 명칭·핵심 용어·컴포넌트 이름·토큰 경로는 일치한다. 그러나 변경된 결정 기록을 출처로 명시하면서도 오늘 확정된 아래 정책은 spine에 내려오지 않았다.

### Findings
- **high — 로케일 계약이 없고 한국어 예문만 존재함.** EXPERIENCE.md:114–129는 표면 이름·최신 상태 문구를 정하지만 UI 언어, 전환 시점, AI 답변 언어/사용자 요청 우선/인용 보존 규칙은 전혀 정하지 않는다. 출처 D67·D71은 영어 기본 유지 후 locale-completion에서 한국어 기본 전환, D80은 화면 로케일에 따른 모델 지시·명시적 다른 언어 요청 우선·인용 원문 보존을 확정했다(`../forge-ideapot-shared-context/decisions.md:503–505,523–525,577–579`). 하위 UX 소비자는 예문 언어를 기본 로케일로 오해하거나 답변 언어를 별도로 정할 수 있다. *Fix:* Voice and Tone/Foundation에 이 확정 경계와 단계별 기본값을 짧게 연결한다. 카탈로그 구현 방식·테스트 로케일은 기술 계약을 참조한다.
- **high — 확정된 운영 항목을 계속 사용자 결정 대기로 둠.** EXPERIENCE.md:331,333–337은 관리자 배정, 평가 방식, 질문 예산, 삭제 정책 등을 미정으로 둔다. D82는 운영자 CLI 관리자 지정, 실제 사안 1건과 확인표/관찰 기록, 임시 세션 한도 10, 요청 삭제와 원문·파생 본문 실제 삭제를 확정했다(`../forge-ideapot-shared-context/decisions.md:591–596`). 특히 :334의 ‘수치 미정/미설정 자동 시작 금지’만 추출하면 임시 한도 없이 자동화를 막고, :337만 추출하면 삭제 요구를 보류할 수 있다. *Fix:* OQ-1/3/4/7의 확정 부분을 현재 행동 계약으로 옮기고 정말 남은 후속 수치만 open으로 남긴다. OQ-5의 표본 기반 결정은 유지한다.
- **medium — 새 호출 정의 대신 ‘하위 퍼실리테이터’를 남김.** EXPERIENCE.md:208은 ‘하위 퍼실리테이터 호출’, :144는 ‘하위 세션’을 사용하고 :334는 차감 대상을 나열할 뿐 자기 질문/하위 호출을 정의하지 않는다. D79는 자기 질문을 명시 시작한 자동 진행 안의 추가 모델 호출, 하위 호출을 한 요청의 분할 모델 호출로 정하고 별도 역할의 하위 에이전트를 두지 않는다(`../forge-ideapot-shared-context/decisions.md:571–574`). *Fix:* 기존 레지스트리는 그대로 두고 :144/:208/:334의 용어를 D79에 맞춘다. 자동 진행 밖 요청 1회와 호출마다 1 차감이라는 관찰 가능한 한도 규칙을 연결한다.

## 8. Shape fit — adequate
DESIGN의 8개 기본 섹션은 canonical order를 유지한다(:208–303). Sources & Open Items는 보충 섹션으로 뒤에 있다. EXPERIENCE의 필수 8개 섹션과 responsive·inspiration 조건부 섹션이 모두 존재한다. 추가한 탐색 구성·예산은 IA 아래에 있어 소비 위치가 적절하다. 다만 반응형 표의 구 규칙이 새 시작 모드와 충돌한다.

### Findings
- **medium — 모바일 행이 기기 독립 시작 모드를 다시 갈라놓음.** EXPERIENCE.md:231은 모든 기기에서 전체작업 시작 및 브라우저의 마지막 선택 적용을 정한다. :237의 ‘모바일/회의 중 제한 보기’ 행은 조건 없이 ‘간단보기로 핵심을 읽고’, 작업 시 전체작업 전환을 안내한다. D75도 폭·기기로 시작값을 고르지 않는다고 명시한다(`../forge-ideapot-shared-context/decisions.md:549–551`). 반응형 표만 읽은 구현자는 모바일 기본을 간단보기로 만들 수 있다. *Fix:* :237을 ‘사용자가 간단보기를 선택한 경우’로 한정하고, 모바일에서도 미선택 시 전체작업/기억값이라는 :231을 명시 참조한다.

## Mechanical notes
- 고정 이름: 토큰 및 19개 컴포넌트 변경 불필요. 발견한 구조 문제는 기존 컴포넌트 내 규칙 정리로 해결 가능하다.
- sources: 양 spine 동일 5개 상대 경로 존재. 문서 내부에 Mermaid 블록은 없어 문법 점검 대상 없음.
- 신규 S-01 포함 시안 5/5 연결 확인. spine 우선 규칙 존재. 시안의 예시값으로 spine 결정을 덮지 않았다.
- EXPERIENCE.md:96의 ‘내 상태와 권한 안의 개수’는 D73의 자기 상태/개수 경계를 표현한다. 타인 이름을 영역 밖에 추가하도록 해석하지 않아야 한다.
- EXPERIENCE.md:231은 브라우저 기억 의미는 옮겼지만 D75의 저장 수단 ‘쿠키’까지 반복하지 않는다. 의미 계약 위반으로 별도 집계하지 않았다.
- EXPERIENCE.md:97의 접근 불가 근거 개수는 :191/:193의 무권한 존재 비노출을 우선해야 한다. 이미 공개 허용된 참조의 검토 한계와 비공개 기록의 개수를 구별해서 소비해야 하며, 이번 검토에서는 실제 누설을 확인하지 않아 별도 결함으로 집계하지 않았다.
