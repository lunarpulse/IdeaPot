---
title: '개요·결정 화면 사용성: 다음 행동 한 곳, 결정 영역 위쪽 배치, 표명 조건 미리 보이기'
type: 'feature'
ticket: '25'
created: '2026-11-23'
status: 'ready-for-dev'
baseline_revision: ''
route: 'full'
route_source: 'pinned'
risk: 'high'
review: ''
review_source: ''
lenses_ran: []
review_loop_iteration: 0
context:
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-experience-conformance/epic-experience-conformance.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-experience-conformance/tickets.toml'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/DESIGN.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/architecture-ideapot-shared-context/architecture-ideapot-shared-context.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/deferred-work.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-experience-conformance/internal-use-1/agent-usability-pass-2026-11-22.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-experience-conformance/story-private-panel-usability-plan.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-experience-conformance/story-correctness-fixes-plan.md'
  - '{project-root}/CONVENTIONS.md'
warnings: ['oversized']
deferred: []
---

표기: **"확인(HEAD)"**는 커밋 `0561860cb7`(브랜치 `feat/epic3-inputs-and-change`, 14.1 구현 `a95c48d` 뒤 12.25·13.13 엔트리 추가)에서 `rg`·읽기로 확인한 이름과 줄이다. 줄 번호는 길잡이이고 **찾을 때는 이름으로 찾는다**. **"plan-only"**는 이 엔트리가 새로 만드는 이름이다. 근거는 저장소 안 `internal-use-1/agent-usability-pass-2026-11-22.md`(REC, U2–U7·D1–D4)와 저장소 밖 `/tmp/iu1-agentpass/`의 `audit-defects.md`(AD: D1·D2·D3b·D4·U3·U4), `party-recommendations.md`(PR 결정 3·4), 원 보고서 넷 `report-{dev,research,support,owner}.md`(A1–A4), `deferred-work.md`(DW) 12.24·14.1 절, `epic-experience-conformance-retrospective.md`(RETRO) 액션 A2·A4·A7이다. 감사의 줄 인용은 모두 HEAD에서 다시 읽었고 틀린 곳은 Code Map "근본 원인 재확인"과 Design Notes "감사 대조"에 적었다. `tickets.py find 12.25`의 `plan` 값은 `story-untitled-25-plan.md`이지만 오케스트레이터 지시대로 이 파일 이름을 쓴다(Plan Change Log). 선행 `after = [24]`은 충족됐다(12.24 `done`, 커밋 `b6c3518`). **계획 STOP S1–S9는 사용자 결정으로 닫혔다**(2026-11-23, 모두 권장 기본값 — 아래 "사용자 결정"). 빌드·시험·docker·e2e는 이 계획 작성에서 실행하지 않았다.

<frozen-after-approval reason="human-owned intent — do not modify unless human renegotiates">

## Intent

**Problem:** 2026-11-22 에이전트 사용성 패스에서 네 에이전트 모두(U2·U3·U4, 4/4) 개요와 결정 영역에서 길을 잃었다. (1) 1280×900에서 맥락 머리글이 326px(창의 약 36%)를 차지한다(DW :670, 12.24 실측). (2) 개요의 `Next step`은 홈과 같은 목록의 첫 항목 하나뿐이고 나머지는 긴 `Current context` 아래에 있으며, 그 요약 안에 코드에 고정된 `Next actions`(`Register evidence`·`Record a claim`·`Ask AI privately`)가 또 있다; 변경 뒤에는 옛 `Important` 반박 알림이 "v11에서 다시 표명·확인"보다 위에 온다(D1). (3) 결정 영역은 결정 문구·표명 폼이 긴 맥락 블록 아래 약 1,500px·화면 4개 분량에 있고(A3), `Not current — …` 배너도 그 아래에 묻히며, 머리글은 계속 `Up to date`이고 옛 `Statement recorded.`가 남는다(D2·U3). (4) `Agree`가 정렬된 이해 확인을 요구한다는 것을 제출 실패 뒤에만 말한다(U4, A4 20 행동). (5) `Alignment held`·`Cannot be confirmed with your access`가 오류처럼 읽힌다(U4·U7). (6) 개요의 `Current judgments: None yet`은 `Depends on` 관계의 출발 주장만 세서 실제 주장 옆에서 거짓으로 읽힌다(D3b). (7) 라이브 갱신 중 입력 유실(D4)은 재현되지 않았지만 브라우저 회귀 시험이 없다. (8) 세션 가이드의 라벨이 화면과 다르다(U8).

**Approach:** `web`(제품 코드·시험)·스타일시트·e2e·문서 안에서 머리글을 한 줄 도구 막대로 줄이고, 결정 영역을 "배너 → 결정 문구 → 내 표명 → 구성원 표 → … → 맥락 요약·근거" 순으로 바꾸고, `Agree`의 조건을 제출 전에 폼에서 말하며 이해 확인으로 가는 한 단계를 두고, 개요의 다음 행동을 맨 위의 순서 있는 한 목록으로 합친다. 목록의 순서 규칙(자기 재확인 항목을 맨 위로)과 요약의 고정 문구 제거는 `application` 읽기 모델 두 곳이며 사용자 결정 S2로 경계 확장이 승인됐다. 측정은 커밋된 e2e가 1280×900에서 수치를 경험 보고서에 쓰고(보고만) 동작을 단언한다. 레이아웃을 바꾸는 배치마다 바로 실제 브라우저로 잰다(12.24 교훈). 구체 모양은 아래 "사용자 결정" S1–S9다.

## Boundaries & Constraints

**Always:**

- **경계 = epic Boundaries 안 + 사용자 결정 S2.** 바꾸는 곳은 `crates/web`(제품 코드·시험), `style/tailwind.css`, `e2e/`(helper·스펙·보고서·설정), 문서(`README.md`, `CONVENTIONS.md`, `docs/demo-presentation.md`, `deferred-work.md`, `internal-use-1/session-guide.md`), 그리고 S2로 승인된 `crates/application`의 두 곳(attention 정렬 단계 하나, `summarize`의 고정 행동 세 줄 삭제)과 그 시험뿐이다. `#[server]` 함수 본문·서명은 바꾸지 않는다. 그 밖이 필요해지면 STOP B1.
- **판정·권한·이벤트 불변.** `Agree`의 정렬 요구(`domain/src/agreement.rs:500-511` `AlignRequired`)·합의 판정·attention 항목의 존재 규칙·중요도(`High`/`Normal`)·접근 판정은 그대로다. web의 `Agree` 안내는 서버 판정의 예고일 뿐이고 서버가 권위다(AD-13). 순서 단계는 표시 순서만 바꾼다(`wire/src/attention.rs:19-20` "Display order only").
- **E2(요약이 지우지 않음).** 결정 영역에서 맥락 요약은 아래로 가도 접히지 않고 같은 화면에 그대로 있다(이견·조건·불확실성·접근 한계·열린 이의의 존재와 상세 경로). 빈 절의 새 문장은 "없다"를 더 정확히 말할 뿐 항목을 숨기지 않는다.
- **AD-8.** DOM에 기록 UUID 없음(`record_anchor`·`data-item-key` 해시만; 사안 id와 자료 원본 내려받기 주소는 기존 이름 있는 예외). 보고서·attachment에 UUID·사안 제목 없음.
- **라이브 갱신(AD-15).** 새 채널 없음. 라이브 갱신은 열린 폼과 입력(Reason 포함)을 지우지 않는다(지금 그대로 — 새 e2e가 굳힌다).
- **카탈로그.** 새·바뀐 사용자 문장은 모두 `Msg`(영어·한국어). 새 index는 **2115부터 연속**(확인(HEAD): 마지막 `Msg::ProgressElapsed { .. } => 2114`, `crates/web/src/i18n.rs:9325`, `// <14.1>` 묶음). 쓰이지 않게 되는 키는 지우지 않고 재번호 없이 새 이름·문장으로 다시 쓴다(12.24 S8 선례). 기존 영어 문장 변경은 S8 표만(CONVENTIONS :182 byte-identical 예외).
- **e2e.** 영어 고정, 구조 선택자·접기 펼치기·이동은 `e2e/support.ts` helper만(`check:helpers` R-규칙), 고정 시간 대기 없음, 고정 지연 + 한 번만 거는 `route`의 경쟁 금지(DW :672). 새 스펙은 `e2e/playwright.config.ts` `testMatch`(맨 앞)와 README 스펙 목록·수치에 등록하고 이름으로 narrow 실행한다.
- **cargo.** 컨테이너가 준 `CARGO_TARGET_DIR`(지금 `/mnt/build/cargo-magicpot`)를 상속하고 덮어쓰지 않는다. 한 checkout에 cargo·compose 실행 하나. bare `cargo clean` 금지. 환경에 `RUST_LOG=debug`가 있으므로 cargo는 `env -u RUST_LOG`.
- **배치 순서.** K1 → K1-M(실제 브라우저) → K2 → K2-M(실제 브라우저) → K3 → K4. 각 배치 끝 명령(fmt·clippy 둘·experience-check 둘 포함)이 통과해야 다음으로 간다.

**Never:** 도메인·wire·server·adapters 제품 코드, 이벤트·ledger·권한 판정·판정 규칙·projection·마이그레이션, `MessageCodeWire`·wire 모양 변경, attention 항목의 생성 조건·중요도 변경(오래된 반박을 없애거나 `Normal`로 내리기 — D1의 열린 제품 질문으로 남김), 핵심 질문을 화면에서 숨기기(정렬 계산이 모든 핵심 질문을 센다 — 12.26 후보), `Agree` 선택지를 숨기거나 비활성 스타일로만 막기, 12.24 비공개 AI 패널의 흐름·문장, 14.1 진행 표시, `serde_json::Value`, 새 `#[allow(...)]`, golden `.hex`, 시험 약화(부분 일치로 풀기·단언 삭제), 서버 영어 문장의 한국어화(F4 이월), `internal-use-1/*` 중 세션 가이드 밖 문서와 `/tmp/iu1-agentpass/*` 수정, EXPERIENCE.md·DESIGN.md·epic Notes·tickets.toml 수정(오케스트레이터 몫), 에이전트 재걷기를 완료 조건으로 삼기, 사용자 결정 S1이 12.26 후보로 미룬 항목.

## 사용자 결정(2026-11-23, 계획 STOP S1–S9, 모두 권장 기본값)

- **S1 범위.** 12.25 = 머리글, 개요의 한 목록·순서·고정 행동 삭제, 결정 영역 순서·배너·옛 결과 문장·머리글 일치, `Agree` 안내, 용어 다섯 문장, D3b, D4 회귀 e2e, 세션 가이드 라벨. **12.26 후보**(deferred-work 12.25 절에 적음, 엔트리 생성은 오케스트레이터): 이해 확인 폼을 질문 하나씩·"이 질문을 모르겠다"가 답 칸을 끄는 구조·비었거나 뜻 없는 핵심 질문 처리, 반복 자료 컨트롤(`Open material`·`Register a new version`·`Withdraw this material`·`Reason for new version`)의 자료 제목을 담은 접근 가능한 이름(e2e 15파일·46곳), 버전 용어 풀이(`Topic v`·`Purpose v`·`Decision wording v`), 폼 밖의 옛 결과 문장(`Shared.` 등), 이해와 입장 영역 배치, RETRO A7(SM-C2 존재 매트릭스 e2e)·A3(스펙 등록 정적 검사).
- **S2 경계 확장 승인(application 두 곳).** ① attention 정렬 맨 앞 단계: 보는 사람 자신의 기록이 현재 버전에서 더는 집계되지 않는 항목(`STATEMENT_NOT_CURRENT`, `UNDERSTANDING_OUTDATED`)이 먼저, 그다음 지금 규칙(중요도 → 최신 → 키); 홈의 여러 사안 목록에도 같은 규칙. ② `summarize`의 고정 세 줄(`workbench.rs:1441-1443`) 삭제 — 절 `Next actions`과 조건부 가정 검토 항목(:1444-1453)은 그대로. wire·이벤트·중요도·항목 존재 규칙 불변. epic Notes의 Decision 줄은 오케스트레이터가 적는다.
- **S3 개요 = 맨 위 한 순서 있는 목록.** 홈과 같은 `AttentionSection`(머리 `Needs your attention`, 건너뛰기 없음)이 개요 첫 요소이고 첫 항목에 `Next step` 표지(기존 `NextStepHeading`)와 `OverviewGuidance`; `section[data-component="next-step"]` 없음; 그 아래 맥락 요약 → 영역 상태 → 받은 전문가 요청. 세 화면 일치의 뜻: 개요 = 홈(그 사안 항목) 같은 키·같은 순서, 영향 = 영향에 닿는 항목(`reaches_impact`)의 같은 순서 부분열. EXPERIENCE :93-94는 Design Notes "EXPERIENCE 개정 문안"대로 오케스트레이터가 고친다.
- **S4 결정 영역 순서.** 배너(있으면) → 재논의·무변경 확인(지금 자리) → 문구 절(머리·문구·조건·불확실성·전제·작성자·개정 이유) → `Record your statement` → 구성원 표·집계 → 공식화 → 문구 변경·이전 버전·AI 제안·개정 폼 → 표명 이력 → 맥락 요약(접지 않음) → `Evidence on this topic` 접기. 이해와 입장 영역은 그대로. EXPERIENCE :97은 결정 영역에 한해 Design Notes 문안대로 오케스트레이터가 고친다.
- **S5 머리글.** 메타 한 줄(영역 · `HeaderVersions` — 문장 그대로), 제목, 목적(줄임 없이 줄바꿈), 도구 막대 하나(`flex-wrap`: 최신 여부 + `Read again` | 콘텐츠 보기 | `Private questions` | 작업 모드), 머리글 padding·margin 기존 토큰 한 단계 작게; 패널이 열려 내비가 접힌 동안 내비 토글이 머리글 첫 줄과 같은 행(DOM·Tab 순서 그대로). 목표 1280×900 영어 패널 닫힘 200px 이하(보고만); 240px 초과는 빌드 STOP B2.
- **S6 머리글·배너·옛 결과 문장.** 머리글 `Up to date`(EXPERIENCE :129) 그대로. 배너 머리 `ContextChangeHeading`(625) = `Changed at Topic v{version}: re-check before you state` / `맥락 v{version}에서 바뀜: 표명하기 전에 다시 확인하세요` — "Not current"는 읽기 실패 문장에만 남는다. 배너에 `Re-check now` 행동 하나. 성공 문장(`Statement recorded.` 등 `FormToggle`의 문장과 결정 문구의 `refinement_success`)은 사안 버전이 그 기록이 착지한 읽기의 버전을 넘으면 사라진다(프레임 안 모든 주문형 폼에 한 규칙); 자기 기록이 올린 버전에서는 남는다.
- **S7 Agree 안내.** 표명 폼이 열려 있고 내 이해가 현재 버전에서 `Aligned`가 아니면 `Statement` 아래 늘 보이는 안내(선택 상자의 `aria-describedby`) + 링크 `Check your understanding at Topic v{n}`(이해 영역으로 가며 `check-understanding` 폼을 열고 첫 입력에 포커스, 표명 초안·열림 그대로). `Agree`를 고른 상태에서만 `FormShell.blocked_reason`(제출 버튼 포커스 가능·이유 인접·요청 0); `Dissent`·`Hold`는 막지 않는다. 확인할 핵심 질문이 없으면 안내가 그렇게 말하고 링크는 `Add a key question`.
- **S8 용어 다섯 문장(CONVENTIONS :182 예외 승인).** `StateHeld` 483 `Not aligned yet at Topic v{version}` / `맥락 v{version}에서 아직 정렬되지 않음`; `CheckHeld` 594 `Not aligned yet at Topic v{version}: {unresolved} key question(s) unanswered or marked as not understood.` / `맥락 v{version}에서 아직 정렬되지 않음: 답이 없거나 이해하지 못했다고 표시한 핵심 질문 {unresolved}개.`; `StateLimit` 485 `Not shared with you` / `나에게 공유되지 않음`(긴 설명 `MemberUnderstandingLimit`은 그대로); `MeaningUnclear` 572 `I don't understand this question` / `이 질문의 뜻을 모르겠음`, 짝 `MeaningUnclearFor` `I don't understand this question: {question}` / `이 질문의 뜻을 모르겠음: {question}`; `ContextChangeHeading` 625는 S6. 버전 용어는 그대로(12.26).
- **S9 측정.** 새 스펙 `e2e/overview-decision-usability.spec.ts`(시험 다섯)가 1280×900에서 머리글 높이, 결정 문구·표명 위치, 지금 할 일 찾기 행동 수, 변경 뒤 배너 위치·머리글 문구, `Agree` 경로 행동 수를 경험 보고서에 쓰고(보고만) 동작을 단언한다. 보고서에 접두사 `layout-`과 절 "Layout measurements (report only)"를 더하고 행동 수는 기존 `task-`를 쓴다. K1-M에서 머리글이 허락하면 12.24의 `private-panel-usability.spec.ts` 1200폭 시험을 1200×800으로 되돌린다(DW :671).

## I/O & Edge-Case Matrix

위 사용자 결정 기준이다.

| 상황 | 입력 / 상태 | 결과 | 오류 처리 |
|---|---|---|---|
| 머리글 | 1280×900, 패널 닫힘, 영어 | 메타 한 줄(영역 · `Purpose v{p} · Topic v{t}`), 제목, 목적(줄임 없이 줄바꿈), 도구 막대 하나(최신 여부 + `Read again`, 콘텐츠 보기 둘, `Private questions`, 작업 모드). 높이는 보고(목표 200px 이하) | 240px 초과면 B2 |
| 머리글, 패널 열림 | 1280×900, 패널 열림(내비 접힘) | 내비 토글이 머리글 첫 줄과 같은 행; 머리글 높이·패널의 보이는 높이 보고 | 겹침·잘림이면 B2 |
| 좁은 창 | 390×844, 320×568, 한국어 1280×900 | 막대가 줄바꿈되며 가로 넘침 0, 모든 컨트롤 44px 이상·보임 | F1–F5 위반이면 B2 |
| 개요 목록 | 항목 N ≥ 1 | 개요 맨 위 한 목록(`Needs your attention`)에 N개 전부, 첫 항목에 `Next step` 표지; 그 아래 맥락 요약, 영역 상태 | — |
| 개요 빈 목록 | 항목 0 | 목록 자리에 `Nothing needs your attention right now.` 한 번 | 읽기 실패는 지금 규칙 |
| 순서 | 변경(새 자료 버전) 뒤, 구성원에게 자기 표명·이해 재확인 항목과 다른 구성원의 옛 `Dissent` 항목 | 재확인 항목 둘이 맨 위(사안 안 최신순), 반박 항목은 그 아래 | — |
| 세 화면 | 같은 시점 개요·홈·영향 | 개요 = 홈(그 사안 항목) 같은 키·같은 순서; 영향 = 그중 영향에 닿는 항목의 같은 순서 부분열 | — |
| 요약 고정 행동 | 어떤 사안이든 | `Register evidence`·`Record a claim`·`Ask AI privately` 줄 없음; `Next actions` 절은 조건부 가정 검토 항목이 있으면 그것, 없으면 지금 할 일로 가는 한 문장(개요: 위 목록 / 다른 화면: 개요 링크) | — |
| D3b 빈 절 | `Depends on` 관계 0, `Verified fact` 0, 다른 주장 있음 | `Current judgments`·`Key evidence` 아래 `None yet` 대신 각 절의 뜻을 말하는 문장 | — |
| 결정 순서 | 결정 문구 있음 | 배너(있으면) → 문구·조건·불확실성·전제 → `Record your statement` → 구성원 표·집계 → 공식화 → 문구 변경·이전 버전·AI 제안·개정 폼 → 표명 이력 → 맥락 요약 → `Evidence on this topic` | — |
| 배너 | 맥락 변경 있음 | 결정 영역 첫 요소, 머리 `Changed at Topic v{n}: re-check before you state`, `Re-check now` 행동 하나(내 이해가 현재 버전에서 정렬이 아니면 이해 확인 폼을 연 채 이해 영역으로, 아니면 표명 폼을 열고 포커스), 기존 `Review the impact` 링크 그대로 | — |
| 머리글 문구 | 변경 뒤, 읽기 성공 | 머리글 `Up to date`와 배너가 같은 `Topic v{n}`을 말하고 `Not current`는 읽기 실패 문장에만 | — |
| 옛 결과 문장 | 내 표명 기록 뒤 다른 사람이 사안 버전을 올림 | `Statement recorded.`(과 `New wording version recorded.`)이 사라짐 | 내 기록이 버전을 올린 경우는 남음(B5) |
| Agree 안내 | 내 이해 확인이 현재 버전에서 `Aligned`가 아님, 표명 폼 열림 | `Statement` 아래 늘 보이는 안내 `AgreeNeedsAlignment` + 링크 `Check your understanding at Topic v{n}`; `Agree`를 고르면 제출 버튼이 막힘 이유와 함께 포커스 가능·요청 0; `Dissent`·`Hold`는 막히지 않음 | 서버가 거절하면 지금 문장 그대로 |
| 핵심 질문 없음 | 확인할 핵심 질문 0(`check_blocked`) | 안내가 핵심 질문이 없다고 말하고 링크는 `Add a key question` | — |
| 정렬됨 | 현재 버전 `Aligned` | 안내 없음, 막힘 없음 | — |
| 확인으로 한 단계 | 링크 누름 | 이해 영역으로 이동, `check-understanding` 폼이 열리고 첫 입력에 포커스; 표명 초안(Agree·Reason·공개 범위)과 열림 상태 그대로 | — |
| 라이브 갱신(D4) | 표명 폼에 Reason 입력 중, 다른 구성원이 주장 기록 / 제출 요청이 붙잡힌 동안 같은 일 | Reason·선택값 그대로, 제출이 그 Reason으로 기록됨 | — |
| 용어 | 이해 상태 표·확인 결과 | 사용자 결정 S8 문장(`Not aligned yet at Topic v{n}`, `Not shared with you`, `I don't understand this question`) | — |
| 한국어 | `ip_locale=ko` SSR | 새·바뀐 문장 한국어, 영어 값 없음(영어 렌더 양성 대조) | — |

</frozen-after-approval>

## Code Map

**근본 원인 재확인(확인(HEAD), 모두 다시 읽음).**

| 발견 | 근거(파일:줄) | 판정 |
|---|---|---|
| U5·DW :670 머리글 326px | `context_header.rs:127-163` — 자식이 위에서 아래로 영역 meta `p` :128, `h1` :129, 목적 `p#context-purpose` :131-136, 버전 `p` :137-139(`HeaderVersions` `en.rs:175-177`), 목적 변경 `p` :140-144, `div.freshness`(문장 + `Read again`) :146-153, `ContextViews` :154-156(:188-223, 버튼 둘 + `Selected`), `div.action-row`(`PanelToggle`) :157-159, `WorkModeControl` :162 — 줄 여섯 이상. CSS `style/tailwind.css:598-608`(`.context-header` margin `space-4 space-5 0`, padding `space-4`), `.freshness` :981-997, `.context-views` :662-692(padding `space-2`), `.work-mode` :2282-2310. 머리글은 스크롤 용기 밖(`app_shell.rs:143-150`: `.app-content` > `NavToggle` :144 → `ContextHeader` :146 → `main.screen`)이라 늘 고정. 326px는 12.24 C1 실측(패널 열림·내비 접힘, 머리글 y 74 = 토글 행 뒤, DW :670·12.24 Notes); **패널 닫힘 1280×900 값은 잰 적 없다**(내비 240px 때문에 더 좁아 더 클 수 있음 [INFERENCE]). | 원인 확인 |
| D1 개요 다음 행동 | `overview.rs:110`(`NextStep` 첫째), :120(요약), :122-128(`AttentionSection … skip_first: true`); `NextStep` :138-186이 `list.items.first()` :144-148. `attention.rs:797`(`skip(usize::from(skip_first))`). 같은 컴포넌트가 홈·영향에도(`attention.rs:760-762` 문서). 고정 `Next actions`: `application/src/services/workbench.rs:1441-1443`(감사 `:1438-1440`은 밀림), 절 이름 :1291-1298, 조건부 가정 검토 항목 :1444-1453. 정렬: `application/src/services/attention/mod.rs:309-320`(중요도 → 최신 → 키). 재확인 항목 `statement_item` `items.rs:617-666`(`STATEMENT_NOT_CURRENT` :645, `ChangesAffectingMe` = Normal), `understanding_item` :306-(`UNDERSTANDING_OUTDATED`); 반박 `dissent_items` :744-790(`DissentAndPremises` = High, 표명의 `topic_version`은 보지 않음 :758-762). `Draft`(:35-48)에는 태그가 없다 — web은 와이어에서 재확인 항목을 가려낼 수 없다(`AttentionItemWire` `wire/src/attention.rs:46-64`에 종류 필드 없음). | 원인 확인; 순서는 application만 바꿀 수 있음 → S2 |
| D2 머리글 vs 배너 | 머리글 최신 여부 = 읽기 성공 여부(`topic_frame.rs:1530-1539` `frame_freshness`, `context_header.rs:81-87`). 읽기 실패 문장 `FreshnessNotCurrent` "Not current: updates could not be loaded…"(`en.rs:183-185`)와 결정 배너 `ContextChangeHeading` "Not current — the topic context changed to Topic v{n}"(`en.rs:773`)이 **같은 낱말 "Not current"를 다른 뜻으로** 쓴다(감사에 없던 충돌). 배너는 `agreement.rs:413-426`, 결정 영역은 `topic_areas.rs:218-241`에서 `ReliedEvidence`(요약 :77 + `Evidence on this topic` 접기 :78-133) **뒤**에 `TopicAgreement`. | 원인 확인(+문구 충돌) |
| D2 옛 `Statement recorded.` | `form.rs:1233-1289` `OnDemand`: `recorded`는 `committed` :1261-1265에서 켜지고 `opened` :1251-1255에서만 꺼짐; 그리는 곳 `FormToggle` :1421-1423. `New wording version recorded.`는 다른 경로 — `agreement.rs:584-587` `official_state.refinement_success`. | 원인 확인 |
| U3 결정 문구·폼이 아래 | `topic_areas.rs:218-241`(요약·근거 접기 → 패널), 패널 안 순서 `agreement.rs:413`(배너) → :427(재논의) → :432(무변경 확인) → :439-537(문구 절: 머리 :441-446, 문구 :447, 조건 :448, 전제 :449-455, 변경·이전 버전·AI 제안·제안/개정 폼 :460-536) → :538-546(구성원 표·집계) → :547-(다음 단계: `StatementForm` :550-555, 공식화). 순서를 굳힌 시험 `agreement.rs:1794` `the_consensus_panel_orders_wording_members_next_steps_and_history`. | 원인 확인(규약대로의 결과: EXPERIENCE :97) |
| U4 Agree 막힘 | `agreement_forms.rs:1196-1264` `StatementFormView`는 `FormShell`에 `blocked_reason`을 넘기지 않는다; `FormShell` `form.rs:1544`의 `blocked_reason` :1559-1562·`blocked_by` :1563-1568(제출 버튼 포커스 가능, 요청 없음). 판정 `domain/src/agreement.rs:500-511`(문장 :324-327). 자기 이해 상태는 web에 이미 있다: `member_states.rs:320-345` `own_understanding`(개요가 씀 `overview.rs:198-204`). 이해 확인 폼은 프레임 상태(`understanding_forms.rs:824-860` `CheckForm`, 저장소 `frame.understanding_forms.check`, :578-582) — 다른 영역에서 열림 상태를 켤 수 있다. 확인할 것이 없으면 막힘 `check_blocked` :186-188(`CheckBlocked` `en.rs:669`). | 원인 확인 |
| U4·U7 용어 | `StateHeld` `en.rs:631`/`ko.rs:616`, `CheckHeld` `en.rs:742`/`ko.rs:727`, `StateLimit` `en.rs:633`/`ko.rs:618`, `MemberUnderstandingLimit` `en.rs:652`, `MeaningUnclear`·`MeaningUnclearFor` `en.rs:720-721`/`ko.rs:705-706`, `ContextChangeHeading` `en.rs:773`/`ko.rs:758`. index: 483(`StateHeld`), 485(`StateLimit`), 572(`MeaningUnclear`), 594(`CheckHeld`), 625(`ContextChangeHeading`)(`i18n.rs` `example_index` :7181-). "?" 핵심 질문은 시드 잔여(REC §1)이고 정렬은 모든 핵심 질문을 센다(`CheckHeld` "… unanswered or unclear"); web에서 숨기면 판정이 달라 보인다 — S8. | 원인 확인 |
| D3b | `workbench.rs:1313-1364`(`Current judgments` = `Depends on` 관계의 출발 주장만), :1367-1381(`Key evidence` = `Verified fact`만). 빈 절은 web이 `EmptyNone` "None yet"(`en.rs:298`)으로(`context_summary.rs:128-130`). web은 이미 절을 위치로 다룬다(첫째 = 목적, 마지막 = 다음 행동, :106-116). | 원인 확인(설계대로, 문장 문제) |
| D4 | 초안은 프레임 저장소(`form.rs` `FormStore` :2238-, `FormSlot` :2194-), 버리는 곳은 `reset` :1886·충돌 초안 `observe_reload` :1958뿐(AD D4). 브라우저 회귀 시험 없음. | 감사와 같음 — 코드 변경 없음, 새 e2e로 굳힘 |
| U8 가이드 라벨 | `internal-use-1/session-guide.md:39`(`Propose decision wording / Your statement / Submit statement`), :38(`Check understanding`), :60(`View in English`), :74; 화면은 `Propose a decision wording`(`en.rs:674`, 문구가 있으면 `Revise the wording` :678), `Record your statement` :682, `Check your understanding` :665. | 원인 확인(문서) |

**바꾸는 곳(확인(HEAD)).**

- `style/tailwind.css` — `.context-header` :598-620, `.context-views` :662-692, `.freshness` :981-997, `.nav-toggle` :594-596·:1022-1025·:1058-1061, `.work-mode` :2282-2310; plan-only `.context-header__meta`·`.context-header__bar`. 새 토큰·수치 없음.
- `crates/web/src/context_header.rs` :112-165(markup: 메타 한 줄, 도구 막대 하나), 시험 모듈 :254-. `crates/web/src/app_shell.rs` :143-150(내비 토글 행을 머리글 첫 줄과 합칠 때만). `crates/web/src/work_mode.rs` `WorkModeControl` :241-(머리글 안·밖 같은 컴포넌트; 막대 안 배치에 markup이 필요할 때만).
- `crates/web/src/topic_areas.rs` `DecisionArea` :183-244(순서), `ReliedEvidence` :27-135(그대로, 위치만).
- `crates/web/src/agreement.rs` `AgreementBody` :250-811(배너를 `DecisionChangeBanner`(plan-only)로, `Re-check now`, 다음 단계의 표명을 구성원 표 앞으로), 시험 :1794·:1907.
- `crates/web/src/agreement_forms.rs` `StatementFormView` :1196-1264·`StatementForm` :1266-1313(안내·`blocked_reason`·링크).
- `crates/web/src/understanding_forms.rs` `CheckForm` :824-860(다른 영역에서 열기: plan-only `open_check_form(frame)` 같은 작은 함수), `understanding.rs`(필요 시 착지 포커스).
- `crates/web/src/form.rs` `OnDemand` :1233-1289·`FormToggle` :1372-1425(옛 결과 문장 규칙).
- `crates/web/src/overview.rs` :79-186, `crates/web/src/attention.rs` `AttentionSection` :763-889(`skip_first` 제거 또는 첫 항목 표지), `NextStep` 제거/축소.
- `crates/web/src/context_summary.rs` :91-173(빈 절 문장, 다음 행동 절 문장).
- `crates/web/src/i18n.rs`·`i18n/en.rs`·`i18n/ko.rs`(Design Notes "카탈로그"), `crates/web/src/locale_ssr_tests.rs`, `crates/web/src/topic_screen_tests.rs` :115-116·:291·:314·:374·:596·:2146.
- `crates/application/src/services/attention/items.rs` `Draft` :35-48·`statement_item` :617-666·`understanding_item` :306-, `attention/mod.rs` :309-320; `crates/application/src/services/workbench.rs` :1441-1443; `crates/application/tests/workbench.rs` :629-647(절 이름 여섯은 그대로) — 사용자 결정 S2.
- 재사용(바꾸지 않음): `member_states::own_understanding` :320, `UnderstandingState` :27-95, `FormShell.blocked_reason`, `form::opener_reason_id` :1368, `topic_links::InAppLink`, `impact::impact_href`, `attention::reaches_impact` :294-304, `controls::{ActionControl, FeedbackMessage, EmptyState, DetailDisclosure}`, `section_scroll::focus_first_field_when_shown`.
- e2e(확인(HEAD)): `support.ts` `contextSummary` :111-114, `nextStep` :116, `notCurrent` :124, `topic-overview` 주요 행동 :710, `expectGateAttentionApplied` :958-979(다음 한 걸음 1 + 목록 N−1 구조를 굳힘), `countedActions` :1956, `visibleControls` :1968, `attention`·`attentionItems`·`attentionParts` :2531-2536, `decisionPanel`·`consensusLine` :2773-, `checkUnderstanding` :2832, `topicLine` :3907-3908(`:scope > p` + `^Purpose v\d+ · Topic v\d+$`); `experience-report.mjs` 접두사 :108(`budget-`·`same-named-`·`task-`), self-test :213-216; `playwright.config.ts` `testMatch` :5(84개, `sharing-defaults` 포함), `expect` 15s :14.
- 문서(확인(HEAD)): README :1307(84 files / 260 tests), :1375-1376(최근 스펙 설명), :1393("82 baseline" — HEAD에서 이미 낡음: `existing` = 84 − 1 = 83); CONVENTIONS :182(byte-identical), :403-423(개요·attention), :424-433(요약), :459-478(머리글 최신 여부), :170-172(`task-` 보고); `docs/demo-presentation.md:24,38,58`; `deferred-work.md` 끝(:674-694 14.1 절 뒤).
- 계약: EXPERIENCE :93-94(개요: 다음 한 걸음 → 요약 → attention-list, 한 번만), :97(이해·결정: 요약을 화면 위쪽), :101-110(예산, 보고만), :129(최신 여부 문구), :140(context-header), :141(context-summary), :149(consensus-panel), :153(attention-list), :155(action-control: 막힘은 인접 이유·다음 단계), :194(Stale/changed), :206(영역 이동 포커스); DESIGN :247(줄임 없음), :253(Layout), :259(포커스 가림 금지), :276-277·:285·:289; spec SM-C1·SM-C2(`spec-…md:162`); AD-8(:105-), AD-13(:135-139), AD-15(:147-).

## Tasks & Acceptance

**Execution:** (소유 = 그 배치의 파일만 바꾼다; 한 checkout에 cargo·compose 하나; 빌더는 배치 중 다른 배치 파일을 건드리지 않는다)

- [ ] **K1 머리글** (소유: 빌더 A — `crates/web/src/context_header.rs`, `style/tailwind.css`, `crates/web/src/app_shell.rs`(토글 행 합침이 markup을 요구할 때만), `crates/web/src/work_mode.rs`(필요할 때만), `crates/web/src/controls.rs` 시험, `crates/web/src/a11y_shell_keyflow_tests.rs`, `crates/web/src/locale_ssr_tests.rs`) -- 메타 한 줄·도구 막대 하나·여백 한 단계, 패널 열림 때 토글과 같은 행(S5). 시험 G1·G1b. -- U5·DW :670.
  - 받아들임: Verification "배치 공통" 다섯 명령 + `cargo test -p ideapot-web --features server --lib -- context_header controls a11y_shell_keyflow workspace_nav work_mode locale_ssr` 통과(새 시험 이름이 `running` 목록에 있음); 가드 G1 실패 관찰.
- [ ] **K1b e2e helper 이전** (소유: e2e 작업자 E — `e2e/support.ts`만) -- `topicLine`을 새 구조(메타 줄 안 버전 `span`)로, 머리글 helper 문서 주석. 문장·단언 무변경.
- [ ] **K1-M 실제 브라우저 측정(첫 레이아웃 배치 직후, 필수)** (소유: E — 저장소 밖 `/tmp/ideapot-25-k1/diag/`만) -- PG compose에서 진단 스펙으로 1280×900(패널 닫힘·열림), 1440×900, 1200×800(패널 열림: `Ask privately` 창 안?), 390×844, 320×568, 한국어 1280×900의 머리글 상자·막대 줄 수·가로 넘침·컨트롤 크기·패널 보이는 높이를 재고 스크린샷; 그다음 narrow PG·Turso: `topic-workbench.spec`, `work-mode.spec`, `experience-gate.spec`, `live-updates.spec`, `private-panel-usability.spec`, `progress-tracer.spec`, `client-relay-correction.spec`, `artifact-prd.spec`(`topicLine`). 수치는 Implementation Notes에. 240px 초과·겹침·잘림이면 B2.
- [ ] **K2 결정 영역·Agree·옛 문장·용어** (소유: 빌더 A — `crates/web/src/topic_areas.rs`, `agreement.rs`, `agreement_forms.rs`, `understanding_forms.rs`, `understanding.rs`(착지 포커스가 필요할 때만), `form.rs`(`OnDemand`·`FormToggle`), `i18n.rs`·`i18n/en.rs`·`i18n/ko.rs`(K2 키), `locale_ssr_tests.rs`, `member_states.rs` 시험 문장) -- S4·S6·S7·S8. 시험 G2–G5·G10.
  - 받아들임: 공통 명령 + `cargo test -p ideapot-web --features server --lib -- agreement agreement_forms understanding understanding_forms form member_states wording_refinement topic_areas i18n locale_ssr` 통과; 가드 G2–G5·G10 실패 관찰.
- [ ] **K2b e2e 이전(K2 몫)** (소유: E — `e2e/support.ts`, `e2e/stale.spec.ts`, `invariant-impact.spec.ts`, `kf2-demo.spec.ts`, `withdrawal.spec.ts`(배너 머리), `alignment-stance.spec.ts`, `epic-facilitation-depth.spec.ts`, `individualized-questions.spec.ts`(`Alignment held`), `alignment-consensus.spec.ts`, `consensus.spec.ts`(`Cannot be confirmed`), 결정 패널 순서를 단언하는 스펙(`rg -n "next-steps-heading|consensus-panel__tally|decision-wording"`로 찾음)) -- 같은 강도로 새 문장·순서.
- [ ] **K2-M 실제 브라우저 측정** (소유: E — 저장소 밖) -- 1280×900·390×844에서 결정 영역(변경 전·후)의 배너·문구 머리·`Record your statement`·요약 머리 y, `Re-check now`·Agree 링크가 연 폼의 포커스; narrow PG·Turso: K2b 스펙 전부 + `wording-refinement.spec`, `premise-links.spec`, `officialization.spec`, `reconsideration.spec`, `consensus.spec`, `alignment-consensus.spec`, `work-mode.spec`, `experience-gate.spec`. B3·B5·B8이면 멈춤.
- [ ] **K3 개요 한 목록·순서·요약** (소유: 빌더 A — `crates/web/src/overview.rs`, `attention.rs`, `context_summary.rs`, `topic_screen_tests.rs`, `i18n*`(K3 키), `locale_ssr_tests.rs`, `crates/application/src/services/attention/{mod.rs,items.rs}`, `crates/application/src/services/workbench.rs`, `crates/application/tests/workbench.rs`, 그 attention 시험 파일(빌더가 `rg -l "statement_not_current\|dissent_items" crates/application`로 찾음)) -- S2·S3·D3b. 시험 G6–G9.
  - 받아들임: 공통 명령 + `cargo test -p ideapot-web --features server --lib -- overview attention context_summary topic_screen i18n locale_ssr` 통과; `env -u RUST_LOG cargo test -p ideapot-application -- attention workbench`와 `env -u RUST_LOG cargo clippy -p ideapot-application --all-targets -- -D warnings` 통과; 그다음 `cargo test -p ideapot-web --features server --lib` 전체 통과(수치를 Notes에); 가드 G6–G9 실패 관찰.
- [ ] **K4 e2e·보고서·문서** (소유: E — `e2e/overview-decision-usability.spec.ts`(새), `e2e/support.ts`, `e2e/experience-report.mjs`, `e2e/playwright.config.ts`, `attention-list.spec.ts`·`attention-surfaces.spec.ts`·`epic-facilitation-depth.spec.ts`·`impact-review.spec.ts`·`topic-screen.spec.ts`(`nextStep(` 21곳), `private-panel-usability.spec.ts`(1200×800 조건부); 문서 작성자 D — `README.md`, `CONVENTIONS.md`, `docs/demo-presentation.md`, `deferred-work.md`, `internal-use-1/session-guide.md`) -- Design Notes "새 스펙"·"측정"·"e2e 이전"·"문서". **새 스펙을 `testMatch` 맨 앞과 README 스펙 목록·수치에 등록한다.**
  - 받아들임: `npm --prefix e2e run check:helpers`·`check:helpers:self-test`·`report:self-test` 통과(`0 violations in 85 spec files`); `rg -c '"overview-decision-usability.spec.ts"' e2e/playwright.config.ts` = 1, `rg -c 'overview-decision-usability.spec.ts' README.md` ≥ 1; dummy env `--list`가 `Total: 265 tests in 85 files`(기준 260/84는 README :1307 값 — `--list`로 다시 셈)이고 새 스펙 다섯 이름이 목록에 있으며 그 밖 목록 diff는 이전한 시험 이름 변화뿐; 바꾼 스펙 `tsc` 오류 0; 새 스펙과 이전한 스펙 narrow **PG와 Turso 둘 다**(이름으로, 하나씩); 그다음에만 전체 게이트.
- [ ] 각 배치 — Implementation Notes(한국어)에 바꾼 파일, HEAD `0561860` 이름과 다른 점, 계획 밖 결정, 가드 제거 결과(sha256 복원), 명령·종료 코드·시간·로그 경로(A8)를 적는다.

**Acceptance Criteria:**

- Given 1280×900·패널 닫힘, when 사안 화면을 열면, then 머리글의 네 가지 컨트롤 묶음(최신 여부·`Read again`, 콘텐츠 보기, `Private questions`, 작업 모드)이 한 도구 막대 안에 있고 머리글 높이가 보고서 "Layout measurements"에 있다; Given 390×844와 320×568, then 가로 넘침이 없고 머리글 컨트롤이 모두 보이며 44px 이상이다.
- Given 맥락 변경이 일어난 결정 영역, when 구성원이 열면, then 영역의 첫 요소가 배너(`Changed at Topic v{n}: …`, `Re-check now`)이고 결정 문구 머리와 `Record your statement`가 맥락 요약보다 DOM 앞이며, 머리글은 `Up to date`이고 "Not current"를 말하지 않고, 옛 `Statement recorded.`가 없고, `#wording-review-status`가 "Every related member has stated"를 말하지 않는다.
- Given 내 이해 확인이 현재 버전에서 정렬이 아닌 구성원, when 표명 폼을 열고 `Agree`를 고르면, then 제출 전에 이유가 폼 안에 보이고 제출해도 표명 요청이 0이며, 링크 한 번으로 열린 이해 확인 폼에서 확인한 뒤 돌아와 같은 초안으로 제출하면 `Agree`가 기록된다.
- Given 변경 뒤, when 개요·홈·영향을 차례로 열면, then 개요와 홈(그 사안)의 지금 할 일이 같은 항목 키·같은 순서이고 영향은 그 부분열의 같은 순서이며, 맨 위 항목이 자기 표명 또는 이해 재확인이다.
- Given 표명 폼에 Reason을 입력한 구성원, when 다른 구성원의 기록으로 라이브 갱신이 오고(제출 요청이 붙잡힌 동안 포함), then Reason과 선택값이 그대로이고 제출된 표명의 이유가 그 문장이다.
- Given 새 스펙 실행, when 보고서가 쓰이면, then `experience-report.md`에 "Layout measurements (report only)"(머리글 높이, 결정 문구·표명 위치, 배너 위치)와 "Task action counts"(지금 할 일 찾기, Agree 경로)가 있고 시험 결과를 바꾸지 않는다.
- Given 전체 게이트(fmt, clippy host·wasm·PG·Turso, `cargo test --workspace`, PG 무시 시험, conformance, `cargo xtask verify`, `cargo xtask experience-check`·`--self-test`, 라이선스), when 실행하면, then 모두 통과하고 경고 0; Given PG·Turso compose e2e 전체, then 스택마다 `265 passed`.

## Implementation Notes

## Plan Change Log

- 2026-11-23 (계획 작성): `tickets.py find 12.25`의 `plan` 경로(`story-untitled-25-plan.md`) 대신 오케스트레이터 지시의 `story-overview-decision-usability-plan.md`로 썼다. `ticket: '25'`, 상태 `draft`, STOP S1–S9 미결. 계획 작성은 빌드·시험·docker·e2e를 실행하지 않았다.
- 2026-11-23 (사용자 결정): 계획 STOP S1–S9를 모두 권장 기본값으로 확정했다 — S1 범위 분할(나머지는 12.26 후보), S2 application 두 곳 경계 확장 승인(attention 정렬 단계, `summarize` 고정 세 줄 삭제), S3 개요 맨 위 한 목록(EXPERIENCE :93-94 개정), S4 결정 영역 순서(EXPERIENCE :97 결정 영역만 개정), S5 머리글 목표 200px 보고·240px 초과 빌드 STOP, S6 `Up to date` 유지·배너 문구 변경·`Re-check now`·옛 성공 문장 사라짐, S7 늘 보이는 `Agree` 안내 + 확인 폼 링크 + `Agree`만 막는 `blocked_reason`, S8 다섯 문장 변경, S9 새 스펙 다섯 시험·`layout-` 보고. 결정을 frozen 블록 "사용자 결정"에 적고 고르지 않은 대안을 지웠으며 Open Questions를 없앴다. EXPERIENCE 개정 문안을 Design Notes에 넣었다. 상태 `ready-for-dev`.

## Review Triage Log

## Design Notes

**감사 대조(감사·보고서와 확인(HEAD)의 차이).** (1) D1: `overview.rs:112-130`·`:145-172` → HEAD `:110-128`·`:138-186`; 고정 `Next actions` `workbench.rs:1438-1440` → `:1441-1443`; `summarize` `:1293-1445` → `:1290-1455`(12.23은 `summarize`를 바꾸지 않고 web에서 이의를 더함 — `context_summary.rs:1-8`). (2) D2: `frame_freshness` `topic_frame.rs:1520-1541` → `:1530-1539`; 결정 영역 `topic_areas.rs:228-246` → `:218-241`. 감사에 없던 것: 머리글의 읽기 실패 문장도 "Not current"로 시작한다(`en.rs:183-185`) — 배너와 같은 낱말이 다른 뜻. (3) U4: `StatementFormView` `:1195-1247` → `:1196-1264`; `FormShell.blocked_reason` `form.rs:1556-1566` → `:1559-1562`; 판정 `domain/src/agreement.rs:326` → 문장 `:324-327`, 판정 `:500-511`. (4) "326px"는 패널을 연 상태(내비 접힘, 머리글 위 토글 행 74px)의 값이다; 패널 닫힘 1280×900은 K1-M이 처음 잰다. (5) 영향 영역의 목록은 같은 목록의 부분열이다(`reaches_impact`) — "같은 항목"의 뜻은 사용자 결정 S3대로(영향 = 같은 순서 부분열). (6) `New wording version recorded.`는 `OnDemand`가 아닌 `refinement_success`(`agreement.rs:584-587`). (7) "?" 핵심 질문은 시드 잔여이고, 정렬 판정이 모든 핵심 질문을 세므로 web이 숨길 수 없다. (8) README :1393의 "82 baseline"은 14.1 뒤 이미 낡았다(83이어야 함).

**머리글(사용자 결정 S5).** 구조: `header.context-header` > `p.context-header__meta`(영역 이름 · `span` `HeaderVersions` — 문장 바이트 그대로) → `h1` → `p#context-purpose`(줄임 없음) → 목적 변경 줄(있을 때) → `div.context-header__bar`(`div.freshness`(문장 + `Read again`), `ContextViews`, `PanelToggle`, `WorkModeControl`). 막대는 `display:flex; flex-wrap:wrap; gap: space-2`; 머리글 padding·margin은 `space-4` → `space-3`. 접힌 내비 토글과 같은 행: `.app-content`에서 토글과 머리글을 한 행에 두는 방법은 빌더 선택(DOM·Tab 순서·`NavControl` 동작 그대로, 겹침 0). 작업 모드가 머리글 밖(사안 없는 화면)일 때 모양은 그대로. 머리글 높이 상한·한 줄 강제는 하지 않는다(확대·좁은 창에서 줄바꿈). 시험: G1 `context_header::tests::the_header_holds_its_controls_in_one_bar`(SSR: 막대 하나 안에 네 묶음이 이 순서, 메타 줄에 버전 `span`, 목적 문장 그대로; 반대 사례: 사안 아닌 화면은 막대 없음), G1b `controls::tests::the_header_bar_wraps_and_spends_one_step_less`(CSS: `__bar` flex-wrap, padding 토큰 한 단계, 새 수치 없음).

**결정 영역(사용자 결정 S4·S6).** `DecisionArea`: 공식 보기 내용(있으면) → `TopicAgreement` → `div[hidden=official]` `ReliedEvidence`(요약 + `Evidence on this topic`). 공식 보기에서 탐색 내용은 지금처럼 숨기되 내리지 않는다(전제 링크). `AgreementBody`: `DecisionChangeBanner`(plan-only; 지금 `consensus-panel__change` 마크업·`ContextChangeStatements`·`ContextChangeRecheck`·`Review the impact` 그대로, 머리만 새 문장, 그리고 `ActionControl#decision-recheck` `Re-check now`) → 재논의·무변경 확인 → 문구 머리·문구·조건·불확실성·전제·작성자·개정 이유 → **`StatementForm`** → 구성원 표·집계 → 공식화 → `WordingChangeSection`·이전 버전·`WordingClarifications`·제안/개정 폼 → 표명 이력. `Re-check now`: 내 이해(`own_understanding`)가 현재 버전 `Aligned`가 아니면 이해 영역으로 이동하며 `check-understanding` 폼을 열고(`OnDemand::opened` + 첫 입력 포커스), 아니면 `record-statement` 폼을 열고 첫 입력에 포커스. 표명 폼이 이미 열려 있으면 닫지 않는다(`FormToggle`의 토글 함정, AD U4 "form did not open"). 시험: G2 `agreement::tests::the_decision_area_leads_with_the_change_the_wording_and_the_statement`(SSR 순서 단언 — 기존 :1794 시험을 새 순서로 같은 강도), G2b `topic_areas` 순서(요약이 패널 뒤, 공식 보기에서 숨김), G3 `the_recheck_action_opens_the_step_that_is_due`.

**옛 결과 문장(사용자 결정 S6).** `OnDemand`에 plan-only `recorded_at: Option<u64>`: 기록이 착지한 읽기(착지 해소 때)의 사안 버전. `FormToggle`은 `TopicContext.facts`의 `topic_version`이 그보다 크면 문장을 그리지 않는다(`recorded`는 그대로라 다시 열면 지금처럼 꺼짐). 자기 기록이 버전을 올리면 착지 읽기가 이미 새 버전이므로 남는다(B5 가드). `refinement_success`도 같은 버전 비교. 시험: G4 `form::tests::a_success_line_goes_once_the_topic_moves_on`(다른 사람의 버전 이동 → 없음, 자기 기록의 버전 이동 → 있음, 같은 버전 → 있음).

**Agree 안내(사용자 결정 S7).** `StatementForm`이 `reads.understanding`과 `wire`로 `own_understanding(…, wire.topic_version)`을 계산해 `StatementFormView`에 `agree_needs: Option<AgreeNeeds>`(plan-only: `CheckFirst { version }` | `KeyQuestionFirst { version }`)를 넘긴다. 뷰: `Statement` `SelectControl`의 hint 자리(`aria-describedby`)에 안내 문장, 그 아래 `InAppLink`(이해 영역 + 폼 열기; `KeyQuestionFirst`면 `Add a key question` 폼 열기). `draft.position == STATEMENT_AGREE`이고 `agree_needs`가 있으면 `FormShell.blocked_reason = Some(안내 문장)`; 제출을 눌러도 `submit` 호출 없음(지금 `FormShell` 동작). 서버 거절 문장(`AlignRequired`)은 그대로 남는 안전망. 시험: G5 `agreement_forms::tests::agree_says_what_it_needs_before_submit`(Held/NotCurrent/NoCheck → 안내·링크, Agree 선택 → 막힘 이유 `aria-describedby`, Dissent/Hold → 막힘 없음, Aligned 현재 → 없음, `check_blocked` → 핵심 질문 문장; 한국어 행).

**개요 한 목록(사용자 결정 S3·S2).** `OverviewView`: `AttentionSection { part: List, skip_first: false, lead: true }`(plan-only `lead` = 첫 항목에 `NextStepHeading` 표지와 `OverviewGuidance`) → 공식 보기/요약 → 영역 상태 → 받은 전문가 요청. `NextStep` 컴포넌트와 `AttentionPart::NextStep`은 쓰이지 않으면 지운다(그 결과 줄은 `List` 부분의 것). 목록의 머리 문장·설정 줄·알림 링크 순서는 그대로(이전 범위 제한). 순서(S2 ①): `Draft.redo`를 `statement_item`·`understanding_item`에서 켜고 정렬 키 맨 앞에 `Reverse(redo)`. 요약(S2 ②): 고정 세 줄 삭제; web은 마지막 절이 비면 `EmptyNone` 대신 개요에서는 `SummaryActionsAbove`, 다른 화면에서는 `SummaryActionsOnOverview` 링크(`/topic/:id`); `nothing_between` 규칙(:106-116)은 그대로. D3b: 둘째 절(`Current judgments`)·셋째 절(`Key evidence`)이 비면 `SummaryJudgmentsEmpty`·`SummaryEvidenceEmpty`(위치 규칙은 `summarize`의 고정 순서 — 지금 첫째·마지막 규칙과 같은 방식, 문서 주석에 `workbench.rs:1291-1298` 명시). 시험: G6(application) `attention_puts_your_own_rechecks_first`(재확인 둘이 오래된 High 반박보다 앞; 반대 사례: 재확인 없으면 지금 순서), G7(application) `the_summary_has_no_fixed_actions`(절 이름 여섯 그대로, 고정 세 줄 없음, 검토 항목 그대로), G8 `overview::tests::the_overview_leads_with_one_ordered_list`(목록 하나·N개·첫 항목 표지·`next-step` 섹션 없음·요약은 목록 뒤), G9 `context_summary::tests::empty_judgments_and_evidence_say_what_they_mean`(한국어 포함).

**EXPERIENCE 개정 문안(사용자 결정 S3·S4; 오케스트레이터가 `ux-ideapot-shared-context/EXPERIENCE.md`에 그대로 적용 — 빌더는 고치지 않는다).** 확인(HEAD) 원문은 :93·:94·:97 세 줄이다. 각 줄 전체를 아래 줄로 바꾼다.

- :93 바꿀 줄(전체): `- **개요:** 맨 위에 "다음 한 걸음" 한 문장을 두고 바로 아래에 context-summary를 잇는다. 그다음 "내게 필요한 행동"(attention-list)에 나머지 행동을, 그다음 영역별 상태 한 줄을 둔다. 작성 폼을 두지 않는다. 다음 한 걸음이 요약보다 앞서도 요약은 이견·조건·불확실성·접근 한계를 지우지 않는다.`
  새 줄: `- **개요:** 맨 위에 "내게 필요한 행동"(attention-list) 한 목록을 두고 그 첫 항목이 "다음 한 걸음"이다. 목록은 공간 홈·영향 검토와 같은 항목을 같은 순서로 보인다(영향 검토는 그 영역에 닿는 항목만 같은 순서로). 그 아래에 context-summary를, 그다음 영역별 상태 한 줄을 둔다. 작성 폼을 두지 않는다. 목록이 요약보다 앞서도 요약은 이견·조건·불확실성·접근 한계를 지우지 않는다. (사용자 결정, 2026-11-23, 12.25)`
- :94 바꿀 줄(전체): `- **다음 한 걸음:** 현재 구성원에게 필요한 행동 하나를 문장으로 말하고 해당 영역으로 연결한다. 이 행동은 개요 맨 위에 한 번만 보이고 "내게 필요한 행동"에는 되풀이하지 않는다(필요한 행동이 하나뿐이면 그 목록은 "다른 행동 없음"으로 보인다). 안내는 차단이 아니다. 따르지 않아도 모든 영역과 허용된 행동을 쓸 수 있다. 필요한 행동이 없으면 없다고 말한다. 그 밖 영역의 행동(고객 확인 포함)도 필요하면 여기에 올린다.`
  새 줄: `- **다음 한 걸음:** 개요 목록의 첫 항목이며 "다음 한 걸음" 표지를 단다. 현재 구성원에게 필요한 행동 하나를 문장으로 말하고 해당 영역으로 연결한다. 따로 되풀이하지 않고 목록 안에 한 번만 보인다. 순서는 내 기록이 현재 버전에서 더는 반영되지 않아 다시 확인·표명해야 하는 항목을 맨 위에 두고, 그다음 중요도와 최신 순이다. 안내는 차단이 아니다. 따르지 않아도 모든 영역과 허용된 행동을 쓸 수 있다. 필요한 행동이 없으면 목록이 없다고 말한다. 그 밖 영역의 행동(고객 확인 포함)도 필요하면 이 목록에 올린다. (사용자 결정, 2026-11-23, 12.25)`
- :97 바꿀 줄(전체): `- **떠나지 않고 근거 보기:** 이해와 입장, 결정 영역은 그 판단이 기대는 근거·조건·이견의 요약(context-summary)을 화면 위쪽에 두고 detail-disclosure로 그 자리에서 펼친다. 펼치거나 접어도 작성 중인 입력을 지우지 않는다. 접근할 수 없는 근거는 개수와 한계로만 보인다.`
  새 줄: `- **떠나지 않고 근거 보기:** 이해와 입장 영역은 그 판단이 기대는 근거·조건·이견의 요약(context-summary)을 화면 위쪽에 두고 detail-disclosure로 그 자리에서 펼친다. 결정 영역은 맥락 변경 안내, 결정 문구(조건·불확실성·전제 포함), 내 표명, 구성원별 표명과 합의 상태, 공식화를 먼저 두고, 그 아래 같은 화면에 요약을 접지 않은 채 두며 근거는 detail-disclosure로 그 자리에서 펼친다. 어느 영역이든 펼치거나 접어도 작성 중인 입력을 지우지 않는다. 접근할 수 없는 근거는 개수와 한계로만 보인다. (결정 영역 배치: 사용자 결정, 2026-11-23, 12.25)`

**카탈로그(`// <12.25>`; 새 index 2115–2122).** 새: 2115 `RecheckAction` `Re-check now`/`지금 다시 확인하기`; 2116 `AgreeNeedsAlignment { version }` `Agree needs your aligned understanding check at Topic v{version}. Dissent and Hold do not.`/`동의하려면 맥락 v{version}에서 내 이해 확인이 정렬되어야 합니다. 이견과 보류는 그렇지 않습니다.`; 2117 `AgreeCheckLink { version }` `Check your understanding at Topic v{version}`/`맥락 v{version}에서 내 이해 확인하기`; 2118 `AgreeNeedsKeyQuestion { version }` `Agree needs an aligned understanding check at Topic v{version}, and this topic has no key question to check against yet.`/`동의하려면 맥락 v{version}에서 이해 확인이 정렬되어야 하는데, 이 사안에는 아직 확인할 핵심 질문이 없습니다.`; 2119 `SummaryJudgmentsEmpty` `No claim is used as a judgment yet: a judgment is a claim that others are linked to with Depends on.`/`아직 판단으로 쓰이는 주장이 없습니다. 판단은 다른 주장이 '근거로 삼음'으로 연결한 주장입니다.`; 2120 `SummaryEvidenceEmpty` `No claim is marked as a verified fact yet.`/`아직 검증된 사실로 표시된 주장이 없습니다.`; 2121 `SummaryActionsAbove` `What to do now is the list at the top of this page.`/`지금 할 일은 이 페이지 맨 위 목록에 있습니다.`; 2122 `SummaryActionsOnOverview` `See what to do now on the overview`/`개요에서 지금 할 일 보기`. 재사용: `NextStepHeading` 92(첫 항목 표지), `AddKeyQuestionOpen`(링크). 쓰이지 않게 되는 `NextStepNone` 93·`AttentionNoOther` 95는 지우지 않는다; 빌더는 `rg 'Msg::(NextStepNone|AttentionNoOther)'`로 사용처 0을 확인한 뒤 2121·2122를 그 두 자리에 다시 써(이름·문장만, 재번호 없음 — 12.24 선례) 새 index를 2115–2120으로 줄여도 된다(택한 쪽을 Notes에). 바뀐 문장: 사용자 결정 S8(483·485·572·`MeaningUnclearFor`·594)과 S6(625). 영어 고정 표·`EXAMPLES`·`example_index`·`examples_cover_every_variant_exactly_once` :9385를 함께.

**새 스펙 `e2e/overview-decision-usability.spec.ts`(시험 다섯, 영어, 1280×900 기본).** 시드: `seedTopicAccounts`로 사안 하나·소유자·구성원 둘(구성원 계정의 홈에는 이 사안뿐), 핵심 질문 하나, 결정 문구 v1, 구성원 A `Dissent`, 구성원 B `Hold`, B의 이해 확인 정렬. 변경: 소유자가 CLI로 자료 새 버전(`stale.spec.ts:165-169` 흐름의 CLI판). 1 `the header is one bar and the decision area leads with the change, the wording and the statement` — 머리글 높이(패널 닫힘·열림), 막대 안 네 묶음, 변경 뒤 결정 영역 첫 요소 = 배너, 배너·문구·표명 opener·요약의 DOM 순서와 y, 머리글 `Up to date`·"Not current" 없음, 옛 `Statement recorded.` 없음, `#wording-review-status`가 "Every related member has stated"가 아님과 집계 "not stated" 공존 없음; `layout-` 보고. 2 `after a change the same list leads the overview, the home and the impact area with the re-check first` — 세 화면 `li[data-item-key]` 순서 대조(S3 해석), 첫 항목 = 재확인, 개요에서 첫 항목 찾기 행동 수 0·창 안; `task-find-next` 보고. 3 `Agree says what it needs before submit and one link leads to the check` — 붙잡지 않는 POST 수 세기(`page.on("request")` 카운터 + `expect.poll` 상한), 이유 보임·`toHaveAccessibleDescription`, 링크 → 폼 열림·포커스, 확인, 돌아와 제출 → `Agree (v1)`; `countedActions`로 `task-agree` 보고(목표 10). 4 `a live update keeps the typed reason, also while the statement is being sent` — 입력 → CLI `RecordClaim` → `data-reflected-cursor` 변화 기다림 → 값 그대로; 제출 요청을 `route`로 붙잡고(해제는 cursor 변화 관찰 뒤 — 고정 지연 없음) 같은 일 → 해제 → 기록된 이유 = 입력. 5 `the header and the decision area hold at 390×844, 320×568 and in Korean` — 가로 넘침 0(`scrollWidth ≤ clientWidth`), 경험 바닥 helper(F1–F5)로 머리글 컨트롤, 한국어 SSR 쿠키로 높이 보고(문장은 단언하지 않음 — 한국어는 SSR 시험 몫). 모든 구조 선택자·이동은 support helper(`headerBar`, `decisionOrder`, `attentionKeys`, `recheckAction`, `agreeNeeds` plan-only).

**측정(보고만, S9).** 행동 = 페이지에 대한 사용자 입력 한 번(click·fill·check·selectOption·press; 스크롤은 세지 않음), 12.24와 같은 `countedActions`. "지금 할 일 찾기" 시작 = 사안 첫 열기(개요, 기본 로드), 끝 = 첫 항목과 그 링크가 창 안. "Agree 경로" 시작 = 결정 영역, 표명 폼 닫힘, 내 이해 `Held`; 끝 = `Agree` 기록. 위치 = `boundingBox()`의 창 좌표 y(위·아래), 높이 = 머리글 상자 높이. attachment `layout-…` 본문 `{ measure, px, target, viewport, context }`(UUID·제목 없음); `experience-report.mjs`가 접두사 `layout-`을 모아 "## Layout measurements (report only)" 표(measure | px | target | viewport | context, within/over)와 JSON `layout`을 쓰고 self-test에 행·UUID 거부를 더한다. 목표: 머리글 ≤ 200px, 결정 문구 머리 y < 900·`Record your statement` 아래끝 ≤ 900(변경 없는 상태), 배너 위 = 결정 영역 위, 찾기 0, Agree ≤ 10.

**e2e 이전(같은 강도).** `support.ts`: `expectGateAttentionApplied` :958-979(다음 한 걸음 1 + 목록 N−1 → 목록 N, 첫 항목 표지, 빈 목록 문장은 `AttentionNothing`), `nextStep` :116(지우거나 "첫 항목"을 돌려주는 helper로), `topicLine` :3907-3908(K1b), `notCurrent` :124 그대로. 스펙: `nextStep(` 21곳(attention-list, attention-surfaces(:282 "next step is the server's first item" — S2 순서와 대조), epic-facilitation-depth, impact-review, topic-screen), 배너 머리 4곳(invariant-impact :95, kf2-demo :256, stale :171, withdrawal :138), `Alignment held at` 8곳, `Cannot be confirmed with your access` 4곳, `Meaning still unclear` 3곳(alignment-stance :102·:182, kf2-demo :179), 결정 패널 순서 단언(빌더가 `rg`로). 문장 상수가 helper에 있으면 helper만 고친다.

**문서.** README: 수치 84→85 files, 260→265 tests(:1307, `--list` 값에서), `existing` 83→84(:1393, 지금 이미 82로 낡음), 새 스펙 설명(:1376 `progress-tracer` 설명 뒤), 개요·결정 영역 설명이 있는 절(빌더가 `rg -n "Next step|Not current|Needs your attention" README.md`로). CONVENTIONS: :403-408(개요 = 한 목록이 먼저), :409-423(`AttentionPart::NextStep` 문장), :424-433(요약의 다음 행동 절 문장, 빈 절 문장), :459-460(머리글 막대, "Not current"는 읽기 실패에만), Experience gate :170-172에 `layout-` 한 문장. `docs/demo-presentation.md:24,38,58`(결과 문장·목록·배너 머리). `internal-use-1/session-guide.md:31,38,39,60,64,72,74,121`(화면 라벨 그대로: `Propose a decision wording`/`Revise the wording`, `Record your statement`, `Check your understanding`, `한국어로 보기`만 있음, 배너 새 머리; 영어 라벨 + 한국어 짝 규칙 유지). `deferred-work.md` 새 절 "Deferred from: epic-experience-conformance 25 overview and decision usability": S1의 12.26 후보 목록, EXPERIENCE :93-94·:97 개정 필요(오케스트레이터), 1200×800 기준 결과, 머리글 실측표. **EXPERIENCE.md·DESIGN.md·epic Notes·tickets.toml은 빌더가 고치지 않는다**(오케스트레이터가 S3·S4 승인 문장을 반영).

**규모.** `oversized` — 배치 넷(+ 측정 둘), web 약 700–1,000줄(+시험 약 500줄), CSS 약 40줄, application 약 30줄(+시험), e2e 새 스펙 약 350줄 + helper 약 100줄 + 이전 약 15파일 60곳, 보고서 약 60줄, 문서. 계획 본문도 1600 토큰을 넘는다(12.23·12.24와 같은 이유: 결정 아홉, 이전 목록). 사용자 결정 S1이 이미 설계점 (5)(7)의 큰 몫을 12.26 후보로 뺐다.

## Verification

메인 검증자가 배치 끝마다 실행한다. A8 preflight(`RUST_LOG=debug` → `env -u RUST_LOG`, `RUST_BACKTRACE`, `RUSTFLAGS`(지금 빈 값), `CARGO_TARGET_DIR=/mnt/build/cargo-magicpot` 상속, `IDEAPOT_*`, `/mnt/build` 여유, 로그 디렉터리)를 Notes에 적고, 첫 코드 변경 전 `git rev-parse HEAD`를 `baseline_revision`에 그대로 적는다. 로그는 `/tmp/ideapot-25-<stage>/`. 파이프에는 `set -o pipefail`, 원래 명령의 종료 코드를 적는다. cargo·compose는 한 번에 하나.

**Commands:**

- 배치 공통(K1·K2·K3 끝마다, 모두 `env -u RUST_LOG`): `cargo fmt --check` -- 종료 0; `cargo clippy -p ideapot-web --features server --all-targets -- -D warnings` -- 경고 0; `cargo clippy -p ideapot-web --features web --target wasm32-unknown-unknown -- -D warnings` -- 경고 0; `cargo xtask experience-check` -- `0 violations in N scoped items`(N을 Notes에); `cargo xtask experience-check --self-test` -- 규칙마다 심은 줄에서 찾음. (14.1 K2가 experience-check 없이 정적 위반 8건을 넘긴 교훈, DW :685.)
- 배치별 시험: Tasks의 받아들임 명령(K1·K2·K3) -- 통과, 새 시험 이름이 `running` 목록에 있음.
- 실제 브라우저(K1-M·K2-M, 필수, 다음 배치 전): 저장소 밖 진단 스펙 + `/tmp/ideapot-e2e-narrow.sh pg "<spec>"`, `/tmp/ideapot-e2e-narrow.sh turso "<spec>"`(인자 하나 = 스펙 하나; 여럿을 공백으로 주면 전체 suite가 돈다) -- Tasks에 적은 스펙 각각 `exit=0`, 측정표를 Notes에.
- K4 정적: `npm --prefix e2e run check:helpers`·`check:helpers:self-test` -- `0 violations in 85 spec files`; `npm --prefix e2e run report:self-test` -- `self-test ok`; 등록 `rg -c '"overview-decision-usability.spec.ts"' e2e/playwright.config.ts` = 1·README 이름 있음; dummy env `--list`(12.2 방법) -- `Total: 265 tests in 85 files`, 새 다섯 이름; 바꾼 스펙 `tsc --noEmit`(12.24와 같은 설정) -- 오류 0.
- K4 narrow(**PG와 Turso 둘 다**, 이름으로 하나씩, 전체 게이트보다 먼저): `overview-decision-usability.spec`와 K1b·K2b·K4에서 바꾼 스펙 전부, 그리고 `experience-gate.spec`, `work-mode.spec`, `live-updates.spec`, `attention-list.spec`, `attention-surfaces.spec`, `impact-review.spec`, `topic-screen.spec`, `private-panel-usability.spec`, `progress-tracer.spec` -- 각각 `exit=0`; 새 스펙 보고서 사본을 로그 디렉터리에.
- 전체 게이트(최종 트리에서): `LOG_DIR=/tmp/ideapot-25-gates STAGES="fmt clippy workspace_test pg_ignored conformance xtask_verify wasm_build wasm_clippy license" /tmp/ideapot-32-gates.sh` -- `summary.tsv` 모든 단계 0; `env -u RUST_LOG cargo xtask experience-check`와 `--self-test` -- 통과; 그다음 `LOG_DIR=/tmp/ideapot-25-e2e STAGES="e2e_pg e2e_turso" /tmp/ideapot-32-gates.sh`(짧은 마감 없음 — 전체 e2e 약 80분) -- 스택마다 `265 passed`.
- 전체 e2e 뒤: 한 번만 난 15초 시간 초과(`playwright.config.ts:14`)는 같은 백엔드에서 그 스펙을 **한 번** 단독 narrow로 재실행해 분류한다(통과 = 부하 아티팩트, 13.13 목록에 더함; 실패 = 결함) — 분류와 로그를 Notes에.
- 끝: `test ! -e target`; `git diff --name-only <baseline_revision>`와 새 추적 안 된 파일이 Tasks의 소유 목록과 이 계획 파일뿐(계획 작성 때 이미 있던 사용자 변경 `docs/devcontainer-host-browser.md`는 이 엔트리의 것이 아니며 건드리지 않는다); `git diff --name-only <baseline_revision> -- crates/{domain,wire,server,adapters,kernel} migrations` 빈 출력, `crates/application`은 S2의 네 파일과 그 시험뿐; golden `.hex` 변경 0; `rg -n 'serde_json::Value|#\[allow' $(git diff --name-only <baseline_revision> -- crates)`의 새 줄 0.
- 가드 제거(하나씩 바꾸고 실패 관찰 뒤 백업 복원, `sha256sum -c`로 확인, 실패한 시험을 Notes에): **G1** 막대 `div`를 없애 컨트롤을 예전 줄로 → G1 + 새 스펙 1 실패; **G1b** `__bar`의 `flex-wrap` 제거 → G1b + 새 스펙 5(320px 넘침) 실패; **G2** `DecisionArea`를 요약 먼저로 → G2/G2b + 새 스펙 1 실패; **G3** `Re-check now`가 늘 표명 폼만 엶 → G3 실패; **G4** `recorded_at` 비교 제거 → G4 + 새 스펙 1(옛 문장) 실패; **G5** `agree_needs` 무시 → G5 + 새 스펙 3 실패; **G6** 정렬 키에서 `redo` 제거 → G6 + 새 스펙 2 실패; **G7** 고정 세 줄 복원 → G7 실패; **G8** `skip_first: true` 복원 → G8 + 새 스펙 2 실패; **G9** 빈 절 문장 제거 → G9 실패; **G10** 배너 머리를 옛 문장으로 → 배너 시험(:1907 갱신본) + 새 스펙 1 실패; **G11**(e2e만) 표명 폼 Reason을 라이브 갱신에서 비우는 시험용 효과(`ChangeKind::Claim`에만 — 12.24 G9 방식) → 새 스펙 4 실패.

**Manual checks:**

- K1-M·K2-M 스크린샷(1280×900 패널 닫힘·열림, 390×844, 320×568, 한국어 1280×900)에서 머리글 막대·결정 영역 첫 화면을 보고 겹침·잘림·포커스 링 가림이 없음을 Notes에 적는다.

## STOP 항목

**계획 단계: 닫힘**(사용자 결정 2026-11-23, Plan Change Log). S1–S9의 내용은 frozen 블록 "사용자 결정".

**빌드 중 발견하면 멈추고 보고(괄호 안이 기본값):**

- **B1 — S2 밖의 경계 변경이 필요해진다**(`wire`·`server`·`domain`·`adapters`, `#[server]` 서명, attention 항목 존재·중요도, 판정 규칙). 기본: 멈춤.
- **B2 — K1-M에서 머리글이 1280×900 패널 닫힘 240px를 넘거나, 어느 창에서든 겹침·잘림·가로 넘침·F1–F5 위반.** 기본: 멈춤, 수치·스크린샷과 함께(다른 머리글 방식 — 예: 본문과 함께 스크롤되는 머리글 — 을 사용자와 다시 정함).
- **B3 — 결정 영역 순서 변경이 조각 주소·전제 링크의 근거 펼침(`reveal_record_in_relied_evidence`)이나 착지 포커스를 깨뜨린다.** 기본: 멈춤.
- **B4 — 기존 e2e가 옛 순서(다음 한 걸음 = 서버 첫 항목, 패널 순서)를 뜻으로 요구한다.** (a) 같은 강도로 새 순서 단언으로 바꾸고 목록을 Notes에 — 기본; (b) 단언의 뜻이 옛 동작을 요구하면 멈춤.
- **B5 — 옛 결과 문장 규칙이 자기 기록의 성공 문장을 곧바로 지운다**(자기 기록이 버전을 올리는 경우: 핵심 질문 추가, 자료 새 버전). 기본: 멈춤.
- **B6 — 카탈로그 표 밖의 새 문장이 필요하다.** 기본: 멈춤; 승인 뒤 다음 빈 index.
- **B7 — 등록·수치 불일치**(`--list`에 새 스펙 이름 없음, 265/85가 아님). 기본: 고치고 다시 확인, 원인을 Notes에.
- **B8 — 이해 영역으로 가며 폼을 여는 단계가 표명 초안·열림 상태나 `FormToggle` 동작과 충돌한다.** 기본: 멈춤.
- **B9 — 이전할 스펙이 단언을 약화하지 않고는 통과하지 않는다.** 기본: 멈춤.

**위험.** (1) 계약 개정 둘(EXPERIENCE :93-94 개요 순서, :97 결정 영역 요약 위치)은 승인됐지만 문서 반영은 오케스트레이터 몫이다 — K2·K3가 끝나기 전에 Design Notes 문안대로 반영되지 않으면 계약과 코드가 어긋난다. (2) 머리글 실측이 없다(패널 닫힘) — K1-M을 다음 배치의 문으로 둔다(12.24에서 단위 시험이 레이아웃 결함 둘을 놓침). (3) attention 순서 단계가 홈의 여러 사안 순서도 바꾼다 — 의도된 일관성이지만 기존 스펙(attention-surfaces :282)의 전제와 대조 필요(B4). (4) 옛 결과 문장 규칙은 프레임 안 모든 주문형 폼에 닿는다 — B5 가드와 e2e narrow 넓게. (5) e2e 이전 약 15파일 60곳 — 단언 약화 위험(B9), helper로 모음. (6) 용어 변경(S8)은 서버 거절 문장 `Agreeing requires your aligned understanding check…`(domain, 영어 고정)과 web 문장의 낱말이 달라진다 — 서버 문장은 F4 이월이라 그대로, deferred-work에 적음. (7) 행동 수는 스크립트의 최소 경로라 사람의 망설임은 재지 못한다(SM-C1은 14.10·16). (8) 전체 e2e 약 80분과 Turso 이미지 재빌드(약 9분, `.dockerignore`가 `e2e/`·README를 제외하지 않음 — 12.24 운영 메모) — 문서·e2e 수정을 묶고 실행 중에는 그 경로를 건드리지 않는다.

**의존 이름(모두 확인(HEAD) `0561860`; plan-only는 표시).**

- 12.6/12.7/12.20/12.23: `overview::{Overview :30, OverviewView :80, NextStep :138, own_state_lines :193}`, `attention::{AttentionSection :764, AttentionItems :896, reaches_impact :294}`, `context_summary::ContextSummary :92`, `topic_areas::{ReliedEvidence :28, DecisionArea :186}`, `agreement::{TopicAgreement :213, AgreementBody :251}`, `agreement_forms::{StatementFormView :1198, StatementForm :1270}`, `member_states::{UnderstandingState :27, own_understanding :320}`, `wording_refinement::pending_statements :103`.
- 12.5/12.8: `context_header::{ContextHeader :113, freshness_line :81, ContextViews :189, TopicContext :57}`, `app_shell::SignedInFrame :174`, `form::{OnDemand :1237, FormToggle :1378, FormDisclosure :1465, FormShell :1544, opener_reason_id :1368}`, `understanding_forms::{check_blocked :186, CheckForm :825, UnderstandingForms :578}`, `topic_frame::frame_freshness :1530`.
- application: `services::workbench::summarize :1290`, `services::attention::{mod.rs 정렬 :309-320, items::{Draft :36, statement_item :617, understanding_item :306, dissent_items :744}}`.
- 카탈로그: `i18n.rs` `EXAMPLES :3787`, `example_index :7181`(마지막 2114 :9325), `same_in_both :9336`, `examples_cover_every_variant_exactly_once :9385`.
- e2e: `support.ts` Code Map 목록, `experience-report.mjs`(`renderReport`, `selfTest`, 접두사 :108).
- plan-only: `.context-header__meta`, `.context-header__bar`, `DecisionChangeBanner`, `#decision-recheck`, `AgreeNeeds`, `OnDemand.recorded_at`, `Draft.redo`, `AttentionSection.lead`, `Msg::{RecheckAction, AgreeNeedsAlignment, AgreeCheckLink, AgreeNeedsKeyQuestion, SummaryJudgmentsEmpty, SummaryEvidenceEmpty, SummaryActionsAbove, SummaryActionsOnOverview}`, `e2e/overview-decision-usability.spec.ts`, support `headerBar`·`decisionOrder`·`attentionKeys`·`recheckAction`·`agreeNeeds`, attachment `layout-…`.
