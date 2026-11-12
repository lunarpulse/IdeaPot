# 문서 간 정합성 검토 — 2026-11-12

**판정: 수정 필요.** D63–D82의 주요 결론은 전파됐지만 connector AI 허용 조건, 평가 계약, 해소된 질문과 시안의 세부 계약에 잔존 모순이 있다. 결정 자체를 재논의하지 않는다.

**집계:** critical 0 / high 1 / medium 6 / low 2.

경로 기준: 아래 `file:line`은 `_bmad-output/initiative-ideapot-shared-context/` 기준이다. 범위는 D63–D82, discussion U56–U72/A64–A68, spec·열린 결정·아키텍처·두 UX spine·시안 5개·epic 12/13/14/15 및 11.5·변경 제안 §4.1–§4.5다. 문서와 `a197247..d2b3dc0` 변경을 읽었으며 코드 동작·렌더링·테스트는 실행 검증하지 않았다. 원제안의 초안은 부록 C가 명시한 후속 편성으로 대체된 것으로 취급했다.

## 발견

### C1 — high — 11.5 설명에 connector AI opt-in이 살아 있음

- **위치:** `epic-connector-inputs/tickets.toml:64-65`.
- **문제/증거:** description은 “데이터 처리 결정이 connector 출처를 명시해 허용하기 전까지” AI 맥락에서 제외하라고 한다. 반면 `forge-ideapot-shared-context/decisions.md:593-594`(D82), `epic-connector-inputs/epic-connector-inputs.md:76`, `spec-ideapot-shared-context/open-decisions.md:18`은 파일럿에서 제외하고 opt-in을 만들지 않도록 확정했다. `unknown`만 지워 설명의 허용 분기가 남았다. verify는 제외를 요구해 같은 엔트리 안에서도 갈린다.
- **영향:** 계획 작성자가 데이터 처리 승인만으로 connector 본문 또는 인용 파생물을 모델에 포함하는 경로를 만들 수 있다.
- **수정:** description을 “파일럿에서는 connector 자료와 이를 인용한 주장·개념·공식 기록·초안을 AI 맥락에서 제외하고 누락 표시를 유지한다. opt-in은 만들지 않는다(D82)”로 고친다. 외부 전달 제외는 유지한다.

### C2 — medium — 정본 spec의 평가 가정이 D82 이전 상태

- **위치:** `spec-ideapot-shared-context/spec-ideapot-shared-context.md:169`, `ux-ideapot-shared-context/EXPERIENCE.md:350`.
- **문제/증거:** spec A4는 기존 방식과 파일럿 방식의 수동 비교를 제안하고 표본·기준을 미정으로 남긴다. EXPERIENCE A4도 표본을 미정으로 둔다. 하지만 D82(`forge-ideapot-shared-context/decisions.md:595`), 같은 spec의 OQ-3(`:179`), `spec-ideapot-shared-context/open-decisions.md:9`, `epic-pilot-readiness/tickets.toml:120`은 실제 사안 1건·참가자 확인표·진행자 관찰, 수치 목표·상용화 판단 없음으로 정했다. readiness envelope도 `epic-pilot-readiness/epic-pilot-readiness.md:31`에서 낡은 A4를 인용한다.
- **영향:** 이미 폐기된 비교 설계를 다시 평가 절차의 수용 조건으로 적용할 수 있다.
- **수정:** 두 A4를 D82의 확정 절차로 대체하고 readiness P9의 참조를 OQ-3/D82로 맞춘다. 과거 제안을 보존하려면 명시적으로 대체됐다고 표시한다.

### C3 — medium — EXPERIENCE의 열린 결정 표가 확정된 정책을 다시 엶

- **위치:** `ux-ideapot-shared-context/EXPERIENCE.md:331,333,335,337`.
- **문제/증거:** OQ-1은 관리자 배정을 팀 설정 전 결정할 일로, OQ-3은 평가 표본·목표를 파일럿 전 결정할 일로, OQ-7은 보존·삭제를 실자료 전 결정할 일로 남겼다. OQ-5도 “입력 연동 스토리 승인 전”으로 남아 있다. 정본 동반 문서 `spec-ideapot-shared-context/open-decisions.md:7,9,11,13`은 각각 운영자 CLI 지정, 실제 사안 1건 확인표, 13.11의 자료 표본 측정, 요청 삭제·파생 본문 실삭제·자동 갱신 통지 없음으로 갱신됐다(D82).
- **영향:** UX 담당자가 관리자 역할·삭제 정책·평가 절차를 재선택하거나 실제 입력 예산 결정을 잘못된 시점의 선행 조건으로 둘 수 있다.
- **수정:** EXPERIENCE 해당 행을 같은 날짜·결정·잔여 작업 시점으로 동기화한다. OQ-7을 참조하는 Offline 설명(`EXPERIENCE.md:190`)도 이미 확정된 삭제 정책과 아직 별도인 임시 입력 보존 범위를 구별한다.

### C4 — medium — ‘다음 한 걸음’의 위치가 결정과 spine에서 다름

- **위치:** `forge-ideapot-shared-context/decisions.md:536`, `epic-experience-conformance/epic-experience-conformance.md:72` ↔ `ux-ideapot-shared-context/EXPERIENCE.md:93-94`.
- **문제/증거:** D73과 epic Notes는 개요 **맨 위**에 다음 한 걸음을 둔다. EXPERIENCE는 context-summary → attention-list → 영역 상태 순서를 명시하고 다음 한 걸음을 attention-list 첫 항목으로 둔다. 시안도 `ux-ideapot-shared-context/mockups/s02-topic-workbench.html:156-158`에서 긴 현재 맥락 다음에 안내를 둔다. 구성 자료의 원탁도 `.working/ux3-topic-navigation-options.md:163`에서 맨 위라고 설명했다.
- **영향:** 12.6의 같은 구성 결정에서 ‘요약 우선’과 ‘안내 최상단’이라는 서로 다른 수용 결과가 나온다.
- **수정:** D73의 비차단 다음 행동 안내를 최상단에 놓되 바로 이어 핵심 맥락을 보이도록 EXPERIENCE와 시안의 순서를 맞춘다. 이를 단순히 attention-list 내부 첫 항목이라는 뜻으로 축소해 기록하지 않는다.

### C5 — medium — 탭 예산의 셈법과 시안 보고값 불일치

- **위치:** `ux-ideapot-shared-context/EXPERIENCE.md:110` ↔ `ux-ideapot-shared-context/mockups/s04-sharing-preview.html:211`, `ux-ideapot-shared-context/mockups/s08-consensus.html:336`.
- **문제/증거:** EXPERIENCE는 본문 진입 뒤부터 세면서 **헤더 정지는 제외**한다고 한다. 그런데 S-04는 main 안의 헤더 전환 버튼(`:122-127`)과 공유 버튼(`:139`)을 합친 2를 보고한다. S-08은 main 안 헤더의 콘텐츠 뷰 링크 2개·모드 버튼 1개(`:149-156`), 근거 상세(`:169-170`), 표명 작성(`:193`)을 합친 5를 보고한다. 헤더 제외 규칙이면 이 구조에서 각각 1과 2다. D74는 본문 진입 후부터 센다고만 정했다(`forge-ideapot-shared-context/decisions.md:544-545`).
- **영향:** 같은 UI도 header를 main 안팎으로 옮기는 것만으로 보고값·달성 판정이 달라진다.
- **수정:** main에 들어온 이후의 모든 정지를 센다는 D74에 맞춰 EXPERIENCE의 일괄 ‘헤더 제외’를 ‘본문 진입 이전 헤더 제외’로 한정하고 시안 주석과 12.12 측정 규칙을 통일한다. 실제 브라우저 측정은 별도 수행한다.

### C6 — medium — S-03 소진 안내의 재개 절차 누락

- **위치:** `ux-ideapot-shared-context/mockups/s03-private-facilitation.html:258-261`.
- **문제/증거:** 시안은 새 한도를 명시적으로 설정해야 한다는 설명과 공간 설정 링크만 제공한다. `spec-ideapot-shared-context/open-decisions.md:10`은 관리자 CLI로 새 한도를 설정한 뒤 **세션 소유자가 명시적으로 재개**한다고 정한다. `epic-facilitation-initiative/tickets.toml:66-67`은 재개만으로 자동 질문을 잇지 않고 새 명시 시작도 요구한다. 설정 표시 스토리도 S-12는 읽기라고 명시한다(`:78`).
- **영향:** 읽기 전용 정책 화면에서 한도를 변경할 수 있다고 오인하거나 한도 증액만으로 자동 진행이 재개된다고 기대한다.
- **수정:** 관리자에게 한도 증액 요청 → 소유자 재개 → 자동 진행은 다시 명시 시작이라는 절차와 가능한 컨트롤을 표시한다. S-12 링크는 ‘정책 확인’으로 명명한다.

### C7 — medium — S-04가 ‘정확한 공유 내용’을 미리 보여 주지 않음

- **위치:** `ux-ideapot-shared-context/mockups/s04-sharing-preview.html:132-135,185-188`.
- **문제/증거:** 공유 대상으로 AI 답변 요약을 선택했는데 카드에는 입력 목록과 누락 상태만 있고 실제 요약 본문이 없다. `ux-ideapot-shared-context/EXPERIENCE.md:145`와 `DESIGN.md:283`은 공개될 정확한 원문·파생 내용을 게시 전에 보도록 한다. 프레임 1의 ‘모든 수신자가 모든 입력을 볼 수 있다’(`s04-sharing-preview.html:137`)는 같은 프레임의 ‘비공개 문답 원문 3개는 공유되지 않는다’(`:135`)와도 권한 근거가 설명되지 않는다.
- **영향:** 무엇을 게시할지 모르는 상태로 공유를 승인하게 하고 파생물 권한 검토의 성공 예시도 모호해진다.
- **수정:** 공유할 요약 본문을 카드에 넣고 누락·조건 표시를 함께 유지한다. 성공 프레임의 각 입력 권한이 어떻게 충족됐는지 명시하거나 비공개 문답을 필요 입력에서 제외한 별도 공유 가능 요약으로 바꾼다. 원문 비공개와 파생물 공유 가능 여부를 한 문장으로 대체하지 않는다.

### C8 — low — Slack·GitHub 유지 결정의 원문 출처가 대화 기록에서 빠짐

- **위치:** `forge-ideapot-shared-context/decisions.md:485-486` ↔ `forge-ideapot-shared-context/discussion.md:1606-1618`.
- **문제/증거:** D63은 Slack·GitHub 유지와 실제 서비스 확인까지 U61을 출처로 달지만 U61에는 epic 11 보류·수정·폐기 허용만 있다. 실제 유지 요청 원문은 `epic-connector-inputs/tickets.toml:170`에 “I want the slack and github integration. modify the epic 11 rebasing on the sprint change proposal”로 남아 있다. `change-ux-conformance-pilot-first/change-ux-conformance-pilot-first.md:84,575`도 이를 승인 조건으로 기록한다. U56–U72/A64–A68 구간에는 이 원문이 없다.
- **영향:** 확정된 사용자 선택을 정본 출처에서 재현할 수 없고 보류·폐기 허용 발화만 읽으면 반대 해석이 가능하다.
- **수정:** 해당 승인 발화를 discussion에 실제 원문·날짜로 보완하고 D63의 출처를 그 항목 및 승인 U64와 연결한다. 기존 U 번호를 다른 발화에 재사용하지 않는다.

### C9 — low — 변경 제안 마지막 ‘열린 결정’ 목록이 이미 해소된 항목을 지시

- **위치:** `change-ux-conformance-pilot-first/change-ux-conformance-pilot-first.md:603`.
- **문제/증거:** 인계 마지막 줄은 A-3, 별도 자동화 한도 여부, 자기 질문 정의, connector opt-in 소유자를 ‘엔트리의 unknown’으로 안내한다. 그러나 D77–D79/D82(`forge-ideapot-shared-context/decisions.md:560-575,594`), `epic-facilitation-initiative/epic-facilitation-initiative.md:63-66`, `epic-connector-inputs/epic-connector-inputs.md:76`은 전부 해소했다. 해당 티켓의 unknown도 삭제됐다. 부록 C는 편성 시점의 기록이지만 이 줄은 현재 위치 안내로 읽힌다.
- **영향:** 재개 담당자가 존재하지 않는 unknown을 찾거나 이미 정한 선택을 다시 묻게 된다.
- **수정:** 과거 목록을 유지하려면 ‘편성 당시 미결정, D77–D79/D82로 해소’라는 후속 주석과 현재 계약 링크를 붙인다.

## 적용 확인 / 발견하지 않은 불일치

- D74 예산 숫자는 결정·EXPERIENCE·epic 12 Notes에서 2,700px / 입력 1 / 행동 8 / 탭 15로 일치한다. 문제는 숫자가 아니라 C5의 셈법이다.
- D71의 영어 기본 → epic 15 뒤 한국어 기본, 영어 e2e 고정은 spec·아키텍처·epic 12/15에서 일치한다. epic 15에 tickets.toml이 없는 것은 envelope의 ‘아직 인셉션하지 않음’(`epic-locale-completion/epic-locale-completion.md:15`)과 일치한다.
- D77 요청 응답 스트림은 아키텍처(`architecture-ideapot-shared-context/architecture-ideapot-shared-context.md:170`), 14.1(`epic-facilitation-initiative/tickets.toml:8`), connector Notes(`epic-connector-inputs/epic-connector-inputs.md:77`)에서 일치한다. AD-15 변경 알림 SSE와 혼동한 새 요구는 발견하지 않았다.
- 시안 5개의 앱 프레임 본문에서 S-01..S-12 표면 코드 잔존은 발견하지 않았다. 프레임 밖 설명과 HTML 문서 제목은 앱 프레임 본문과 구별했다. 예시 사안의 ‘Slack 2차 검토’는 시나리오 기여·미합의 결정 문구이므로 제품 D63 취소로 판정하지 않았다.
- §4.5의 README 제품 정의 교체, CI e2e 소유자, 보안 항목 resolved, Teams 재진입 기록은 반영돼 있다(`README.md:3`, `_bmad-output/README.md:7-9`은 저장소 루트 기준; `deferred-work.md:85-86,92-93,428`).
- 오늘 결정 ID D63–D82 중 존재하지 않는 D 번호 참조는 발견하지 않았다. 11의 D1–D9는 별도 로컬 인셉션 결정 묶음으로 설명돼 있어 전역 D01–D09 오기로 단정하지 않았다(`epic-connector-inputs/epic-connector-inputs.md:60`). U69–U72의 선택값과 D73–D82의 매핑도 위 C4의 위치 차이를 제외하면 일치한다.
