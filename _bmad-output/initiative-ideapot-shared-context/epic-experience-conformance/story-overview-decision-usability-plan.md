---
title: '개요·결정 화면 사용성: 다음 행동 한 곳, 결정 영역 위쪽 배치, 표명 조건 미리 보이기'
type: 'feature'
ticket: '25'
created: '2026-11-23'
status: done
baseline_revision: 'e2167a1c25b6c3af5bac07a852c956bce504115a'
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

- [x] **K1 머리글** (소유: 빌더 A — `crates/web/src/context_header.rs`, `style/tailwind.css`, `crates/web/src/app_shell.rs`(토글 행 합침이 markup을 요구할 때만), `crates/web/src/work_mode.rs`(필요할 때만), `crates/web/src/controls.rs` 시험, `crates/web/src/a11y_shell_keyflow_tests.rs`, `crates/web/src/locale_ssr_tests.rs`) -- 메타 한 줄·도구 막대 하나·여백 한 단계, 패널 열림 때 토글과 같은 행(S5). 시험 G1·G1b. -- U5·DW :670.
  - 받아들임: Verification "배치 공통" 다섯 명령 + `cargo test -p ideapot-web --features server --lib -- context_header controls a11y_shell_keyflow workspace_nav work_mode locale_ssr` 통과(새 시험 이름이 `running` 목록에 있음); 가드 G1 실패 관찰.
- [x] **K1b e2e helper 이전** (소유: e2e 작업자 E — `e2e/support.ts`만) -- `topicLine`을 새 구조(메타 줄 안 버전 `span`)로, 머리글 helper 문서 주석. 문장·단언 무변경.
- [x] **K1-M 실제 브라우저 측정(첫 레이아웃 배치 직후, 필수)** (소유: E — 저장소 밖 `/tmp/ideapot-25-k1/diag/`만) -- PG compose에서 진단 스펙으로 1280×900(패널 닫힘·열림), 1440×900, 1200×800(패널 열림: `Ask privately` 창 안?), 390×844, 320×568, 한국어 1280×900의 머리글 상자·막대 줄 수·가로 넘침·컨트롤 크기·패널 보이는 높이를 재고 스크린샷; 그다음 narrow PG·Turso: `topic-workbench.spec`, `work-mode.spec`, `experience-gate.spec`, `live-updates.spec`, `private-panel-usability.spec`, `progress-tracer.spec`, `client-relay-correction.spec`, `artifact-prd.spec`(`topicLine`). 수치는 Implementation Notes에. 240px 초과·겹침·잘림이면 B2.
- [x] **K2 결정 영역·Agree·옛 문장·용어** (소유: 빌더 A — `crates/web/src/topic_areas.rs`, `agreement.rs`, `agreement_forms.rs`, `understanding_forms.rs`, `understanding.rs`(착지 포커스가 필요할 때만), `form.rs`(`OnDemand`·`FormToggle`), `i18n.rs`·`i18n/en.rs`·`i18n/ko.rs`(K2 키), `locale_ssr_tests.rs`, `member_states.rs` 시험 문장) -- S4·S6·S7·S8. 시험 G2–G5·G10.
  - 받아들임: 공통 명령 + `cargo test -p ideapot-web --features server --lib -- agreement agreement_forms understanding understanding_forms form member_states wording_refinement topic_areas i18n locale_ssr` 통과; 가드 G2–G5·G10 실패 관찰.
- [x] **K2b e2e 이전(K2 몫)** (소유: E — `e2e/support.ts`, `e2e/stale.spec.ts`, `invariant-impact.spec.ts`, `kf2-demo.spec.ts`, `withdrawal.spec.ts`(배너 머리), `alignment-stance.spec.ts`, `epic-facilitation-depth.spec.ts`, `individualized-questions.spec.ts`(`Alignment held`), `alignment-consensus.spec.ts`, `consensus.spec.ts`(`Cannot be confirmed`), 결정 패널 순서를 단언하는 스펙(`rg -n "next-steps-heading|consensus-panel__tally|decision-wording"`로 찾음)) -- 같은 강도로 새 문장·순서.
- [x] **K2-M 실제 브라우저 측정** (소유: E — 저장소 밖) -- 1280×900·390×844에서 결정 영역(변경 전·후)의 배너·문구 머리·`Record your statement`·요약 머리 y, `Re-check now`·Agree 링크가 연 폼의 포커스; narrow PG·Turso: K2b 스펙 전부 + `wording-refinement.spec`, `premise-links.spec`, `officialization.spec`, `reconsideration.spec`, `consensus.spec`, `alignment-consensus.spec`, `work-mode.spec`, `experience-gate.spec`. B3·B5·B8이면 멈춤.
- [x] **K3 개요 한 목록·순서·요약** (소유: 빌더 A — `crates/web/src/overview.rs`, `attention.rs`, `context_summary.rs`, `topic_screen_tests.rs`, `i18n*`(K3 키), `locale_ssr_tests.rs`, `crates/application/src/services/attention/{mod.rs,items.rs}`, `crates/application/src/services/workbench.rs`, `crates/application/tests/workbench.rs`, 그 attention 시험 파일(빌더가 `rg -l "statement_not_current\|dissent_items" crates/application`로 찾음)) -- S2·S3·D3b. 시험 G6–G9.
  - 받아들임: 공통 명령 + `cargo test -p ideapot-web --features server --lib -- overview attention context_summary topic_screen i18n locale_ssr` 통과; `env -u RUST_LOG cargo test -p ideapot-application -- attention workbench`와 `env -u RUST_LOG cargo clippy -p ideapot-application --all-targets -- -D warnings` 통과; 그다음 `cargo test -p ideapot-web --features server --lib` 전체 통과(수치를 Notes에); 가드 G6–G9 실패 관찰.
- [x] **K4 e2e·보고서·문서** (소유: E — `e2e/overview-decision-usability.spec.ts`(새), `e2e/support.ts`, `e2e/experience-report.mjs`, `e2e/playwright.config.ts`, `attention-list.spec.ts`·`attention-surfaces.spec.ts`·`epic-facilitation-depth.spec.ts`·`impact-review.spec.ts`·`topic-screen.spec.ts`(`nextStep(` 21곳), `private-panel-usability.spec.ts`(1200×800 조건부); 문서 작성자 D — `README.md`, `CONVENTIONS.md`, `docs/demo-presentation.md`, `deferred-work.md`, `internal-use-1/session-guide.md`) -- Design Notes "새 스펙"·"측정"·"e2e 이전"·"문서". **새 스펙을 `testMatch` 맨 앞과 README 스펙 목록·수치에 등록한다.**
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

### K1 머리글 (빌더 A, 2026-11-23)

**A8 preflight.** `RUST_LOG=debug`(cargo는 모두 `env -u RUST_LOG`), `RUST_BACKTRACE=1`, `RUSTFLAGS` 빈 값, `CARGO_TARGET_DIR=/mnt/build/cargo-magicpot` 상속, `IDEAPOT_*` 없음, `/mnt/build` 여유 174G(82% 사용), 다른 cargo 프로세스 없음, `target/` 없음. HEAD = `baseline_revision` `e2167a1c25`(그대로). 로그 `/tmp/ideapot-125-k1/logs/`, 가드 백업 `/tmp/ideapot-125-k1/backup/`(`fixed.sha256`).

**바꾼 파일.**

- `crates/web/src/context_header.rs` — `ContextHeader` markup: `p.type-meta.context-header__meta` > `span`(영역 이름) + `span.context-header__versions`(`HeaderVersions` 문장 바이트 그대로, 사실이 있을 때만) → `h1` → `p#context-purpose`(그대로, 줄임 없음) → 목적 변경 줄(있을 때, 그대로) → `div.context-header__bar`(사실이 있을 때 `div.freshness[data-component=freshness]`(`#topic-freshness` + `#topic-read-again`) → `ContextViews`(개요·근거·결정만) → `PanelToggle`(`#private-facilitator-toggle`, 예전 `div.action-row` 감싸개 없음), 그리고 늘 마지막에 `WorkModeControl`). 옛 버전 `p`·`div.action-row` 없음. 모듈 문서 갱신. 시험: 기존 `the_header_shows_the_work_mode_on_every_area`를 "막대의 마지막 자식, 막대는 머리글의 마지막 자식"(`…</div></div></header>`)으로 갱신, 새 G1 `the_header_holds_its_controls_in_one_bar`.
- `style/tailwind.css` — `.context-header` margin `space-4 space-5 0` → `space-3 space-5 0`, padding `space-4` → `space-3`; 새 `.context-header__meta`(flex·wrap·gap `space-2`), `.context-header__versions::before`(`content: "·" / ""` — 장식, 접근 가능한 이름·textContent에 없음, `state-mark` 선례), `.context-header__bar`(flex·wrap·`align-items: center`·gap `space-1 space-2`·margin-top `space-1`); `.context-views` padding `space-2` → `0 space-1`; `.freshness` gap `space-3` → `space-2`; 새 미디어 블록 `@media (min-width: 720px) and (max-width: 1391.98px)`: `.app-frame--assistant-open > .app-content`를 2열 grid(`auto minmax(0, 1fr)` × `auto minmax(0, 1fr)`), `.app-content > .nav-toggle` 1행 1열 `align-self: start`, `.app-content > .context-header` 1행 2열 `margin-inline-start: 0`, `.app-content > .app-main` 2행 `1 / -1`. 새 토큰·새 수치 없음(미디어 질의 수치는 기존 1392 접힘 질의와 같은 방식, 시험이 토큰과 대조).
- `crates/web/src/controls.rs`(시험만) — 새 G1b `the_header_bar_wraps_and_spends_one_step_less`(막대 flex·wrap·gap 토큰, 머리글 `space-3`·`space-4` 없음, 보기·최신 여부 값, 간격 선언에 쓴 수치 0 — 보조 `written_spacing`과 그 반대 사례, 높이 상한·`nowrap`·`overflow` 없음; 반대 사례: 독립 작업 모드 gap `space-3` 그대로), 새 `the_folded_toggle_shares_the_headers_first_row`(질의 수치 = 토큰 720·1392, grid 배치, 토글 위 padding = 머리글 위 margin; 반대 사례: 평소 `.app-content`는 flex column, 좁은 폭 토글 규칙에 grid 없음).
- `crates/web/src/a11y_shell_keyflow_tests.rs` — 새 `a11y_shell_keyflow_the_toggle_the_header_and_its_bar_keep_their_order`(라우팅된 셸에서 `#nav-toggle` → 머리글 → `h1` → 막대 → `#work-mode-switch` → `</header>` → `#main-content` DOM 순서 = Tab 순서; 반대 사례: 사안 없는 홈은 머리글·막대 없음, 작업 모드는 토글 뒤·`main` 앞).
- `crates/web/src/locale_ssr_tests.rs` — `the_received_shares_and_the_header_button_render_korean`에 한국어 메타 줄(`근거와 주장` + `목적 v1 · 사안 v1` span)과 막대 안 `다시 읽기`, 영어 양성 대조(`Purpose v1 · Topic v1` span) 추가.
- `crates/web/src/app_shell.rs`·`crates/web/src/work_mode.rs` — 문서 주석만("머리글의 마지막 자식" → "머리글 도구 막대의 마지막 자식"). markup 변경 없음(토글 행은 CSS만으로 됨).

**계획과 다른 점·계획 밖 결정.**

1. **막대 간격.** Design Notes의 `gap: space-2` 대신 `gap: space-1 space-2`(행 사이 `space-1`, 열 사이 `space-2`), 막대 위 `margin-top: space-1`, 콘텐츠 보기 묶음 padding `0 space-1`(묶음 높이 = 버튼 높이). 이유: 높이는 글꼴과 무관하게 줄 높이 토큰으로 정해진다 — 머리글 = 테두리 2 + padding 24 + 메타 18.85 + 제목 31.2 + 목적 24.8(한 줄) + 막대 위 간격 + 막대. 1280×900 패널 닫힘은 내용 폭 966px에 네 묶음(추정 약 970–1090px)이 들어가지 않아 두 줄이 된다. `gap: space-2`·margin `space-2`·보기 padding `space-1`이면 두 줄 머리글이 212.85px(목표 200 초과), 지금 값이면 196.85px. 행 사이 4px는 DESIGN Layout의 "인접 레이블·기호" 작은 값이며 히트 영역은 겹치지 않는다. 사용자 결정 S5(frozen)의 "padding·margin 한 단계 작게"는 머리글 상자에 그대로다.
2. **막대는 사안 머리글에 늘 있다.** 사실(facts)이 아직 없거나 다른 사안의 것이면 막대에는 작업 모드만 있다. 이유: 사실이 도착할 때 `WorkModeControl`이 다른 부모로 옮겨 다시 마운트되지 않게(확인 질문 상태·포커스 보존). G1의 "반대 사례: 사안 아닌 화면은 막대 없음"은 머리글 없는 화면(홈 — 독립 작업 모드)으로 시험한다.
3. **토글 행.** 패널이 열려 내비가 접히는 노트북 폭(720–1391.98px)에서만 토글이 머리글 왼쪽 같은 행에 선다(둘 다 위 `space-3`, 토글 오른쪽 padding `space-5`가 간격). 720px 미만은 토글이 지금처럼 머리글 위 자기 행에 있다(390·320 폭에서 머리글 폭을 줄이지 않으려고). DOM·Tab 순서·`NavControl` 동작 그대로.
4. **메타 줄 구분점** "·"은 CSS `::before`(대체 텍스트 빈 값)다 — 카탈로그 문장 추가 없음(B6 아님). 메타 `p`의 textContent는 영역 이름 + `Purpose v{p} · Topic v{t}`(구분점 없음), 두 `span`은 flex 항목이라 화면 낭독기에는 따로 읽힌다.
5. 새 시험 둘(`the_folded_toggle_shares_the_headers_first_row`, a11y 순서 시험)과 한국어 단언은 계획의 G1·G1b 밖 추가다. 새 카탈로그 키 없음(다음 빈 index 2115 그대로). 이벤트·ledger·권한·application·wire 변경 없음, AD-8: 새 DOM에 기록 id 없음.

**명령·종료 코드·시간(모두 `env -u RUST_LOG CARGO_TARGET_DIR=/mnt/build/cargo-magicpot`, 한 번에 cargo 하나, 최종 바이트 기준).**

| 명령 | 결과 | 시간 | 로그 |
|---|---|---|---|
| `cargo fmt --check` | 첫 실행 exit 1(새 시험 줄바꿈) → `cargo fmt` exit 0 → 다시 exit 0 | 2–3s | `fmt-check-1.log`, `fmt-1.log`, `fmt-check-3.log` |
| `cargo test -p ideapot-web --features server --lib -- context_header controls a11y_shell_keyflow workspace_nav work_mode locale_ssr` | exit 0, `145 passed; 0 failed; 1144 filtered out`; `running` 목록에 G1·G1b·토글 행·a11y 순서 시험 있음 | 123s | `test-k1-2.log`(첫 통과 `test-k1-1.log`) |
| `cargo clippy -p ideapot-web --features server --all-targets -- -D warnings` | exit 0, 경고 0 | 47s | `clippy-server-2.log` |
| `cargo clippy -p ideapot-web --features web --target wasm32-unknown-unknown -- -D warnings` | exit 0, 경고 0 | 17s | `clippy-wasm-2.log` |
| `cargo xtask experience-check` | exit 0, `0 violations in 2385 scoped items` | 8s | `xp-2.log` |
| `cargo xtask experience-check --self-test` | exit 0, `19 rules each found at their planted line, negative fixtures clean` | 0s | `xp-self-2.log` |
| `cargo test -p ideapot-web --features server --lib`(전체, 참고) | exit 0, `1289 passed; 0 failed` — 내 파일 밖에서 깨진 시험 없음 | 1s(빌드 재사용) | `test-web-lib-full.log` |

**가드(백업 `/tmp/ideapot-125-k1/backup/`, 복원 뒤 `sha256sum -c fixed.sha256` → `context_header.rs: OK`, `tailwind.css: OK`; 최종 sha256 `context_header.rs` `e317b8d9…478f`, `tailwind.css` `869aa467…55dc`).**

- **G1** 막대 `div`를 없애고 `PanelToggle`을 예전 `div.action-row`로 → exit 101, 4 실패: `context_header::tests::the_header_holds_its_controls_in_one_bar`(:476), `the_header_shows_the_work_mode_on_every_area`(:439), `a11y_shell_keyflow_the_toggle_the_header_and_its_bar_keep_their_order`(:744), `locale_ssr_tests::the_received_shares_and_the_header_button_render_korean`(:2168). `guard-G1.log`. (`context_header.rs` 최종 바이트는 이 가드 때와 같은 sha256.)
- **G1b** `.context-header__bar`의 `flex-wrap: wrap` 제거 → exit 101, `controls::tests::the_header_bar_wraps_and_spends_one_step_less` 실패(:1518, 최종 CSS 기준 `guard-G1b-2.log`; 간격 조정 전 바이트에서도 같은 결과 `guard-G1b.log`).
- **토글 행(추가)** 접힘 블록의 `.app-content` `display: grid` 제거 → exit 101, `controls::tests::the_folded_toggle_shares_the_headers_first_row` 실패(:1580, `guard-G1c-2.log`; 이전 바이트 `guard-G1c.log`).

**K1b(E)에게 — 바뀐 구조·선택자.**

- 버전 줄: 옛 `header > p`(텍스트 `^Purpose v\d+ · Topic v\d+$`)가 없어졌다. 새 자리 `[data-component="context-header"] > p.context-header__meta > span.context-header__versions`, 텍스트는 바이트 그대로 `Purpose v{p} · Topic v{t}`(영역 이름은 같은 `p`의 첫 `span`, 그 사이 "·"은 CSS라 textContent에 없음). `topicLine`(`support.ts:3908`)을 이 `span`으로 옮기면 된다(문장·정규식 그대로).
- 막대: `[data-component="context-header"] > div.context-header__bar`, 자식 순서 `div.freshness[data-component="freshness"]`(`#topic-freshness`, `#topic-read-again`) → `div.context-views[data-component="context-views"]`(개요·근거·결정만) → `button#private-facilitator-toggle`(더 이상 `div.action-row` 안이 아님) → `div#work-mode`. 사실이 없으면 막대에 `#work-mode`만.
- `expectWorkModePlace`(`support.ts:5715-`): 단언(`header: true`, `last: true` = 부모의 마지막 자식)은 그대로 통과해야 한다 — 부모가 이제 막대다. 문서 주석 "the header's last child"만 낡았다.
- `#nav-toggle`·`readAgainButton`·`privatePanelToggle`·`freshness`·`contextHeader` 이름 기반 선택자는 그대로.

**K1-M(E)에게 — 기대 수치(계산값, 실측 아님).** 줄 높이 토큰으로 정해지는 부분: 머리글 = 2 + 24 + 18.85(메타) + 31.2 × 제목 줄 + 24.8 × 목적 줄 + 4 + 막대; 막대 = 44 × n + 4 × (n − 1)(보기 묶음이 좁은 폭에서 안에서 접히면 그 항목은 44 + 8 + 44 = 96). 제목·목적 한 줄이면 막대 1줄 148.85, 2줄 196.85, 3줄 244.85. 몇 줄이 되는지는 글꼴 폭에 달려 실측이 정한다.

| 창 | 상태 | 머리글 상자(기대) | 막대 줄 | 기대 높이 |
|---|---|---|---|---|
| 1280×900 | 패널 닫힘(내비 240 보임) | x 264, y 12, 폭 992(내용 966) | 2(1이면 149) | ≈197 (목표 ≤200, B2 >240) |
| 1280×900 | 패널 열림(내비 접힘) | `.nav-toggle`이 1열(왼쪽 24 + 버튼 + 오른쪽 24), 버튼 y 12–56; 머리글 x ≈ 190–200, y 12(토글 버튼 위끝과 같음), 폭 ≈ 1056–1066 | 1–2 | ≈149–197; `#main-content` 위끝 ≈ 머리글 아래끝(12 + 높이), 토글 행 없음(예전 y 74 → 12) |
| 1440×900 | 닫힘·열림(≥1392, 내비 그대로, 토글 숨김) | x 264, 폭 1152(내용 1126) | 1 | ≈149 |
| 1200×800 | 닫힘 | 폭 912(내용 886) | 2 | ≈197 |
| 1200×800 | 열림(내비 접힘, 토글 옆) | 폭 ≈ 976–986 | 2 | ≈197 — `Ask privately`가 창 안인지(DW :671 1200×800 복귀 판단) |
| 390×844 | 좁은 폭(토글은 자기 행 56px, 머리글 y 68) | 폭 342(내용 316) | 4(최신 여부 / 보기 묶음 96 / `Private questions` / 작업 모드) | ≈345 + 제목·목적 줄바꿈 |
| 320×568 | 좁은 폭 | 폭 272(내용 246) | 4, 작업 모드도 안에서 접힘(상태 37 + gap 12 + 전환 44) | ≈390 + 줄바꿈 — 화면에 남는 높이가 약 100px로 작다(예전보다는 낮음). 겹침·잘림·가로 넘침은 없어야 하지만 B2 판단은 실측으로 |
| 한국어 1280×900 | 닫힘 | 위와 같음 | 1–2 | ≈149–197 |

확인할 것: 모든 막대 컨트롤 44×44 이상·보임, 가로 넘침 0(`scrollWidth ≤ clientWidth`), 패널 열림 때 `#nav-toggle` 상자와 머리글 상자가 겹치지 않고 세로로 같은 행(토글 위끝 = 머리글 위끝), 포커스 링이 머리글·토글에서 잘리지 않음(`.app-content`는 `overflow: hidden` 그대로), 12.24 `Ask privately` 1280×900 보임이 회귀하지 않음(머리글이 줄어 패널 보이는 높이가 늘어야 함).

**끝 상태.** `ls target` → exit 2(없음). 커밋 안 함. `git diff --name-only e2167a1c25` = 위 7파일 + 이 계획(+ 이 엔트리와 무관한 사용자 변경 `docs/devcontainer-host-browser.md`, 건드리지 않음); 새 `#[allow`·`serde_json::Value` 줄 0, golden `.hex` 변경 0.

### K1b e2e helper 이전 (e2e 작업자 E, 2026-11-23)

**바꾼 파일: `e2e/support.ts`만.** 스펙 파일 변경 없음.

- `topicLine`(:3907-3908): `contextHeader(page).locator(":scope > p")` → `":scope > p.context-header__meta > span.context-header__versions"`, 같은 `filter({ hasText: /^Purpose v\d+ · Topic v\d+$/ })`(문장·정규식 그대로, 머리글의 직계 자식 줄 → 직계 메타 줄 안의 버전 `span`으로 같은 강도). 구분점 "·"은 CSS `::before`라 `textContent`·`innerText`에 없어, `innerText()`로 읽은 줄을 뒤에 `toHaveText`로 다시 견주는 스펙들은 그대로다. 문서 주석 갱신.
- `expectWorkModePlace`(:5716-5725): 문서 주석 "the header's last child" → "the last child of the header's tool bar (the bar being the header's last child)". 단언 강도 유지를 위해 `last`를 "부모의 마지막 자식"에서 "부모의 마지막 자식이고 그 부모가 `[data-component="context-header"] > .context-header__bar:last-child`"로 바꿨다 — 예전 단언(머리글의 마지막 = 머리글 끝)이 막대 도입 뒤 "아무 부모의 마지막"으로 약해지지 않게.
- 옛 머리글 구조에 기대던 다른 선택자 찾기: `rg -n "context-header|action-row|:scope > p|lastElementChild|header > " e2e`. 나머지는 이름·id 기반(`contextHeader`·`readAgainButton`·`privatePanelToggle`·`freshness`(`#topic-freshness`)·`workMode`)이거나 머리글과 무관(`askLayout`의 `.action-row`는 패널 질문 폼). `app-shell.spec` :125 `header.getByText("Impact", { exact: true })`(메타 줄 첫 `span`)와 `epic-officialization.spec` :203·:318 `contextHeader(...).toContainText("Topic v…")`는 새 구조에서도 같은 뜻이라 그대로 두고 narrow로 확인했다.

**정적 확인(모두 `e2e/`에서).** `npm run check:helpers` exit 0 `0 violations in 84 spec files`; `check:helpers:self-test` exit 0 `self-test ok: R1-R8 …`; `report:self-test` exit 0 `self-test ok`; `tsc --noEmit --target ES2024 --lib ES2024,DOM,DOM.Iterable --module nodenext --strict --skipLibCheck --typeRoots /tmp/tsenv/node_modules/@types --types node support.ts` exit 0; dummy env `npx playwright test --list --reporter=list`(`IDEAPOT_CONTEXT_INPUT_BUDGET=1500` 등) exit 0 `Total: 260 tests in 84 files`(변화 없음; 기본 reporter는 root 소유 `test-results/experience-report.json` 쓰기 EACCES라 `--reporter=list`로 돌림). 로그 `/tmp/ideapot-125-k1m/logs/`.

**narrow e2e(`/tmp/ideapot-e2e-narrow.sh <pg|turso> "<spec>"`, 스펙 하나씩, 로그 `/tmp/ideapot-125-k1m/logs/<backend>-<spec>.log`, 요약 `narrow-summary.txt`).** 재실행·flaky 없음.

- PG(`topicLine` 사용 13 + 머리글 구조 사용 `app-shell`·`epic-officialization` + 지정 5 + 계획 K1-M 목록): `work-mode` 5 passed, `topic-screen` 5, `correctness-fixes` 2, `app-shell` 4, `artifact-prd` 3, `experience-gate` 6, `live-updates` 1, `private-panel-usability` 5, `assistance-panel` 4, `topic-workbench` 1, `progress-tracer` 4, `client-relay-correction` 3, `artifact-templates` 4, `artifact-update` 4, `client-relay-interpretation` 3, `client-relay-record` 3, `client-relay` 4, `epic-artifacts-handoff` 3, `epic-client-relay` 2, `execution-freeze` 3, `epic-officialization` 2 — 모두 `exit=0`.
- Turso(바꾼 helper를 쓰는 스펙 + 계획 K1-M 목록 여덟 전부): `work-mode` 5 passed, `correctness-fixes` 2, `topic-screen` 5, `artifact-prd` 3, `client-relay-correction` 3, `topic-workbench` 1, `experience-gate` 6, `live-updates` 1, `private-panel-usability` 5, `progress-tracer` 4 — 모두 `exit=0`.

**끝 상태.** compose `e2e`·`turso-e2e` 프로젝트는 실행마다 `down -v`(남은 컨테이너 `ideapot-32-pg186`뿐), `ls target` exit 2(없음), 제품 코드 변경 없음, 커밋 없음.

### K1-M 실제 브라우저 측정 (e2e 작업자 E, 2026-11-23)

**방법.** 저장소 밖 진단 스펙 `/tmp/ideapot-125-k1m/diag/k1m.spec.ts`(+ `k1m.config.ts`, compose override `/tmp/ideapot-125-k1m/diag-override.yml`, 실행 `/tmp/ideapot-125-k1m/run-diag.sh`)를 PG e2e compose 스택(`/tmp/ideapot-e2e-narrow.sh pg`와 같은 이미지, 작업 트리 = K1 + K1b)의 playwright 컨테이너에서 실제 Chromium으로 돌렸다. 저장소에 스펙을 더하지 않았다. 리사이즈·토글 뒤에는 고정 대기 없이 두 프레임 연속 같은 수치가 나올 때까지 읽었다. 측정마다 머리글 상자, 막대 항목의 서로 다른 위끝 수(= 막대 줄), 각 항목 안 줄바꿈, 머리글·토글의 모든 컨트롤 상자, `scrollWidth − clientWidth`(문서·body·`.app-content`·머리글·막대·`main.screen`), 패널 열림 때 `#nav-toggle`과 머리글의 겹친 넓이·위끝 차, 컨트롤마다 키보드 방식 포커스(Shift 뒤 `focus`) 후 링(외곽선 3px + offset 4px = 7px)이 `overflow`가 있는 모든 조상·창 안에 있는지와 중심 hit, `main.screen` 상자·`clientHeight`·창 안 보이는 높이, 패널 상자와 `#ask-ai-submit`(창 안·패널 상자 안)을 한 프레임에서 읽었다. 원자료 `/tmp/ideapot-125-k1m/diag/all-results.jsonl`, 로그 `/tmp/ideapot-125-k1m/logs/diag-1.log`, 스크린샷 `/tmp/ideapot-125-k1m/diag/shots/`(1280×900 닫힘·열림, 1200×800 열림, 390×844, 320×568, 한국어 1280×900 닫힘·열림, 한국어 390×844, 시드 사안 1280×900·1200×800 열림). 진단 실행은 exit 1이었는데, 원인은 마지막 정리 단계(한국어 화면에서 영어 이름으로 내비를 찾은 `View in English` 클릭)뿐이고 모든 측정은 그 전에 끝나 기록됐다.

**대상.** (가) 시연 사안 `Pilot onboarding scope`(jimin, 개요) — 목적이 길어 1280 폭에서 두 줄. (나) 시드 사안(tracer_consultant, 새 구성원, 근거 영역; 제목 `Private panel usability paths {uuid}`, 목적 한 줄) — 12.24 `private-panel-usability.spec`과 같은 조건.

| 창 | 상태 | 머리글 (x, y, w × h) | 막대 줄 | 컨트롤(전부 44 이상?) | 가로 넘침 | 토글 대 머리글 | 포커스 링 잘림 | `main.screen` 보이는 높이 | `Ask privately` |
|---|---|---|---|---|---|---|---|---|---|
| 1280×900 영어 (가) | 닫힘 | 264, 12, 992 × **224.81** (목적 2줄) | 2 (작업 모드가 둘째 줄) | 102–165 × 45.59, 예 | 0 | 토글 숨김 | 없음 | 663 (y 236.8) | — |
| 1280×900 영어 (가) | 열림 | 180, 12, 1076 × 150.42 (목적 1줄) | 1 | 예(`#nav-toggle` 132 × 45.59 포함) | 0 | 토글 24, 12 — 위끝 차 0, 겹침 0, 같은 행 | 없음 | 738 (y 162.4) | 576.6–622.2, 창 안·패널(186.4–876.0) 안 |
| 1440×900 영어 (가) | 닫힘 / 열림 | 264, 12, 1152 × 150.42 | 1 | 예 | 0 | 토글 숨김 | 없음 | 738 | 열림: 창 안·패널 안 |
| 1200×800 영어 (가) | 닫힘 | 264, 12, 912 × 224.81 | 2 | 예 | 0 | 토글 숨김 | 없음 | 563 | — |
| 1200×800 영어 (가) | 열림 | 180, 12, 996 × 224.81 | 2 | 예 | 0 | 위끝 차 0, 겹침 0 | 없음 | 563 | **651.0–696.6, 창 안·패널(260.8–776.0) 안** |
| 390×844 영어 (가) | 닫힘 | 24, 70, 342 × 422.44 (목적 4줄) | 4 (작업 모드 안에서 접힘 94.4) | 예 | 0 | 토글 자기 행 0–57.6, 겹침 0 | 없음 | 352 (y 492) | — |
| 390×844 영어 (가) | 열림 | 위와 같음 | 4 | 예 | 0 | 위와 같음 | 없음 | 352 | 패널이 쌓임(y 639), 버튼 y 1029 — 화면 스크롤로 닿음(12.24 쌓임 동작) |
| 320×568 영어 (가) | 닫힘 | 24, 70, 272 × **500.83** (목적 5줄) | 4 (보기 묶음 안 접힘 99.2, 작업 모드 94.4) | 예 | 0 | 토글 자기 행 | 없음 | **0** (screen 상자 y 570.4 > 568, `clientHeight` 48 = padding뿐) | — |
| 320×568 영어 (가) | 열림 | 24, 20, 272 × 500.83 (`.app-content`가 50px 스크롤됨) | 4 | 예 | 0 | `#nav-toggle` y −38 | **`#nav-toggle` 45px 잘림(`.app-content`·창), 중심 hit 없음** | 47.6 (padding뿐) | 쌓임, 버튼 y 982 |
| 1280×900 한국어 (가) | 닫힘 | 264, 12, 992 × 175.22 (목적 2줄) | 1 | 94–136 × 45.59, 예 | 0 | 토글 숨김 | 없음 | 713 | — |
| 1280×900 한국어 (가) | 열림 | 142, 12, 1114 × 150.42 | 1 | 예 | 0 | 토글 24, 12(94 × 45.59), 위끝 차 0, 겹침 0 | 없음 | 738 | `비공개로 질문하기` 576.6–622.2, 창 안·패널 안 |
| 390×844 한국어 (가) | 닫힘 | 24, 70, 342 × 373.59 | 4 | 예 | 0 | 토글 자기 행 | 없음 | 401 | — |
| 320×568 한국어 (가) | 닫힘 | 24, 70, 272 × 447.23 | 4 | 예 | 0 | 토글 자기 행 | 없음 | 51 | — |
| 1280×900 영어 (나) 근거·개요 | 닫힘 | 264, 12, 992 × 200.02 | 2 | 예 | 0 | 토글 숨김 | 없음 | 688 | — |
| 1280×900 영어 (나) 근거 | 열림 | 180, 12, 1076 × 150.42 | 1 | 예 | 0 | 위끝 차 0, 겹침 0 | 없음 | 738 | 576.6–622.2, 창 안·패널 안 |
| 1200×800 영어 (나) 근거 | 열림 | 180, 12, 996 × 200.02 | 2 | 예 | 0 | 위끝 차 0, 겹침 0 | 없음 | 588 | **626.2–671.8, 창 안·패널(236.0–776.0) 안** |
| 1200×900 영어 (나) 근거 | 열림 | 180, 12, 996 × 200.02 | 2 | 예 | 0 | 위끝 차 0, 겹침 0 | 없음 | 688 | 창 안·패널 안 |
| 1440×900 영어 (나) 근거·개요 | 닫힘 / 열림 | 264, 12, 1152 × 150.42 | 1 | 예 | 0 | 토글 숨김 | 없음 | 738 | 열림: 창 안·패널 안 |
| 1280×900 한국어 (나) 근거 | 열림 | 142, 12, 1114 × 150.42 | 1 | 예 | 0 | 위끝 차 0, 겹침 0 | 없음 | 738 | 창 안·패널 안 |

**계산값과의 대조.** 막대 컨트롤의 실제 높이는 45.59px(계산 44)라 한 줄 머리글 150.42(계산 148.85, +1.57), 두 줄 200.02(계산 196.85, +3.17)다. 1280×900 패널 닫힘에서 막대는 계산대로 두 줄(최신 여부·보기 묶음·`Private questions` / 작업 모드). 목적 한 줄인 시드 사안은 200.02px — 목표 200에서 0.02 넘음; 시연 사안은 목적이 두 줄이라 +24.8 = **224.81px**(목표 200 초과, 보고만; 240 이하라 B2 아님 — 오케스트레이터가 받아들임). 패널 열림 때 토글과 머리글이 둘 다 y 12(예전 토글 행 y 74 → 12), `main.screen` 위끝 162.4, 패널 보이는 높이 689.6(12.24 측정 때 1440에서 510) — 12.24 `Ask privately` 1280×900 보임은 회귀하지 않았고 여유가 늘었다. 모든 창에서 가로 넘침 0, 모든 막대·토글 컨트롤 45.59px 높이(44 이상), 포커스가 `:focus-visible`이고 링(실선 3px, offset 4px)이 잘리지 않음 — 아래 320×568 열림 한 경우만 예외.

**1200×800 판단(DW :671).** 패널 열림 1200×800에서 `Ask privately`가 두 사안 모두 창 안이고 패널 상자 안이다(시연 사안 버튼 아래끝 696.6, 시드 사안 671.8; 패널 아래끝 776, 창 800). 따라서 12.24 `private-panel-usability.spec`의 1200폭 시험을 1200×800으로 되돌릴 수 있다 — K4에서 단언을 되돌린다(이 배치에서는 스펙을 바꾸지 않음).

**B2(320×568) — 보고, 오케스트레이터 결정.** 320×568 패널 닫힘에서 고정 영역(토글 행 0–57.6 + 머리글 위 margin 12 + 머리글 500.83)이 창 높이 568을 넘어 `main.screen`이 y 570.4에서 시작하고 `clientHeight` 48(= padding) — 화면 내용이 보이는 높이 0px(계획 추정 약 100px). 한국어는 머리글 447.23px로 51px. 패널을 열면 패널 머리로 가는 포커스가 `overflow: hidden`인 `.app-content`를 50px 스크롤해 `#nav-toggle`이 y −38(45px 잘림, 중심 hit 없음)이 되고 사용자는 되돌려 스크롤할 수 없다. 원인: 화면의 스크롤 상자 밖에 있는 스크롤되지 않는 머리 영역 — `.app-frame { height: 100vh }`(`style/tailwind.css:441-447`), `.app-content { overflow: hidden }`(:452-458), `.context-header { flex: 0 0 auto }`(:604-614), `.screen { flex: 1 1 auto; overflow: auto }`(:123-134). 이 구조는 K1 전부터 있었고 K1은 머리글 높이만 줄였다(K1 전 320×568 수치는 재지 않음). 오케스트레이터 결정(2026-11-23): 720px 미만 폭에서는 머리글과 내비 토글 행이 페이지와 함께 스크롤된다(720px 이상은 지금 모양 유지) — 빌더 A가 K1 후속으로 적용하고, 320×568 수치는 그 뒤 다시 잰다. 그래서 K1-M은 이 항목이 다시 측정될 때까지 체크하지 않는다.

### K1 후속(B2) 좁은 폭 머리글 스크롤 (빌더 A, 2026-11-23)

**바꾼 파일: `style/tailwind.css`, `crates/web/src/controls.rs`(시험)만.** 마크업·Rust 제품 코드·카탈로그·이벤트·ledger·권한·application·wire 변경 없음. K1·K1b 미커밋 변경은 그대로 두었다.

**규칙(`style/tailwind.css`).**

- 새 블록 `:1119-1142` — 주석(:1119-1130) + `@media (max-width: 719.98px)`(:1131-1142), K1의 720–1391.98 grid 블록 바로 뒤, 기존 좁은 폭 `.source-record__parts` 블록 앞:
  - `.app-content { overflow-y: auto; }` — 좁은 폭에서는 내용 열(토글 행 + 머리글 + 화면)이 스크롤 상자. 기본 `overflow: hidden`(:452-458)은 그대로라 가로는 계속 숨김(`overflow-x: hidden`), 세로만 `auto`.
  - `.app-content > .app-main { flex: 1 0 auto; }` — 주 영역이 내용 높이 아래로 줄지 않고(기본 `min-height: 0` 축소 막음) 남는 높이는 채운다.
  - `.app-content > .app-main > .screen { overflow: visible; container-type: normal; }` — 화면은 더 이상 자기 스크롤 상자가 아니고, 열린 프레임의 크기 컨테이너(`.app-frame--assistant-open .app-main > .screen { container-type: size }`, :1064-1066)도 좁은 폭에서는 풀린다(크기 컨테이너는 내용 높이를 세지 않아 화면이 padding 48px로 남고 내용이 넘친다). 같은 특이도(0,3,0)이고 그 규칙보다 뒤라 이긴다. 좁은 폭에서 패널은 늘 쌓임(`@container (width < 1104px)` → `max-height: none`)이라 `100cqb`를 읽는 일이 없다.
- 쌓인 패널 주석(:1436-1443)에 "좁은 폭에서는 내용 열이 스크롤한다" 한 구절만 더했다.
- 720px 이상: 규칙 바이트 무변경(`.app-frame` `height: 100vh`, `.app-content` `overflow: hidden`, `.screen` `overflow: auto`, `.context-header` `flex: 0 0 auto`, :1064 크기 컨테이너, 720–1391.98 grid 블록 그대로). 새 규칙은 모두 `max-width: 719.98px` 안이다. 로그인(서명 안 함) 프레임은 `.app-content`가 없어 영향 없음.
- 포커스·스크롤: 패널 머리·`#main-content`(건너뛰기 링크)로 가는 포커스는 이제 `.app-content`(진짜 스크롤 상자)를 스크롤하고, 사용자는 휠·키·터치로 되돌려 `#nav-toggle`에 닿는다. 내용 열 안에 고정(sticky) 요소가 가리는 부분 없음 — 패널의 `position: sticky`는 쌓였을 때 자기 블록의 끝 항목이라 움직일 자리가 없다(전과 같음) → `scroll-padding` 불필요. `scroll-behavior` 규칙이 없어 `prefers-reduced-motion` 영향 없음. DESIGN 토큰 밖 값 없음(키워드만). 열린 내비(`.workspace-nav--open`, 프레임 1행, `max-height: 60vh`)는 그대로 열 위에 남는다(결정 범위 밖).

**시험(`controls.rs:1634-1685`, 새 `below_the_compact_width_the_header_scrolls_with_the_screen`).** 토큰(`ds-space-breakpoint-compact`)으로 만든 `@media (max-width: 719.98px) {\n    .app-content {` 블록에서 세 규칙의 선언(`overflow-y: auto;`, `overflow-x` 없음, `flex: 1 0 auto;`, `overflow: visible;`, `container-type: normal;`), 그 블록이 열린 프레임의 크기 컨테이너 규칙과 기본 `.app-content`보다 뒤임을 단언; 반대 경우로 기본 `.app-content` `overflow: hidden;`, `.screen` `overflow: auto;`, `.context-header` `flex: 0 0 auto;`, `.app-frame` `height: 100vh;`, `    .app-content {` 규칙 하나뿐, `overflow-y: auto;` 하나뿐.

**명령·종료 코드·시간(모두 `env -u RUST_LOG CARGO_TARGET_DIR=/mnt/build/cargo-magicpot`, 한 번에 cargo 하나, 로그 `/tmp/ideapot-125-k1fix/logs/`).**

| 명령 | 결과 | 시간 | 로그 |
|---|---|---|---|
| `cargo fmt --check` | 첫 실행 exit 1(새 시험의 `assert!` 줄바꿈 세 곳) → `cargo fmt` exit 0 → exit 0, 최종 바이트에서 다시 exit 0 | 2–6s | `fmt-check-1.log`, `fmt-1.log`, `fmt-check-2.log`, `fmt-check-3.log` |
| `cargo test -p ideapot-web --features server --lib -- controls::` | exit 0, `31 passed; 0 failed; 1259 filtered out`(새 시험 ok) | 75s | `test-controls-1.log` |
| `cargo test -p ideapot-web --features server --lib`(전체) | exit 0, `1290 passed; 0 failed`(K1 때 1289 + 새 시험 1) | 59s | `test-web-lib.log` |
| `cargo clippy -p ideapot-web --features server --all-targets -- -D warnings` | exit 0, 경고·오류 줄 0 | 28s | `clippy-server.log` |
| `cargo clippy -p ideapot-web --features web --target wasm32-unknown-unknown -- -D warnings` | exit 0, 경고·오류 줄 0 | 16s | `clippy-wasm.log` |
| `cargo xtask experience-check` | exit 0, `0 violations in 2385 scoped items` | 9s | `xp.log` |
| `cargo xtask experience-check --self-test` | exit 0, `19 rules each found at their planted line, negative fixtures clean` | 0s | `xp-self.log` |

**가드(백업 `/tmp/ideapot-125-k1fix/backup/`, 매번 복원 뒤 `sha256sum -c fixed.sha256` → `style/tailwind.css: OK`, `crates/web/src/controls.rs: OK`; 최종 sha256 `tailwind.css` `9bedd2fe…7e40`, `controls.rs` `95e5ff98…d53c` — 위 전체 명령은 이 바이트에서 돌았다).**

- **가드 A** 좁은 폭 `.app-content`의 `overflow-y: auto;` 줄 제거 → exit 101, `controls::tests::below_the_compact_width_the_header_scrolls_with_the_screen` 실패(`controls.rs:1652`), 30 passed. `guard-A.log`.
- **가드 B** 좁은 폭 화면 규칙의 `container-type: normal;` 줄 제거 → exit 101, 같은 시험 실패(`controls.rs:1658`), 30 passed. `guard-B.log`.

**K1-M 재측정(E)에게 — 기대 수치(계산값, 실측 아님; K1-M 수치 + 새 규칙).** 스크롤 상자가 `.app-content`로 바뀌었으니 "보이는 높이"는 스크롤 위치마다 다르다. 문서(`document.scrollingElement`)는 스크롤하지 않는다(scrollHeight = 창 높이). 확인할 계산 스타일: 좁은 폭 `.app-content` `overflowY: auto`·`overflowX: hidden`, `main.screen` `overflow: visible`·`containerType: normal`; 720 이상은 `.app-content` `overflow: hidden`, `main.screen` `overflow: auto`(열림이면 `containerType: size`).

| 창 | 상태 | scrollTop 0일 때 | 스크롤 뒤 | 확인 |
|---|---|---|---|---|
| 320×568 영어 | 닫힘 | 토글 행 0–57.6(버튼 12–57.6), 머리글 24, ≈69.6, 272 × 500.83(바뀌지 않음), `main.screen` 위끝 ≈570.4(창 밖), `.app-content` clientHeight 568, scrollHeight ≈ 570.4 + 화면 높이 | `main.screen` `clientHeight` = 내용 높이(더 이상 48 아님); 화면을 끝까지 스크롤하면 화면 보이는 높이 = min(568, 화면 높이) | 가로 넘침 0(문서·body·`.app-content`), 컨트롤 44 이상 |
| 320×568 영어 | 열림 | 같음(패널은 영역 뒤에 쌓임, `max-height: none`) | 패널 머리 포커스 → `.app-content`가 스크롤해 머리가 창 안; 그 뒤 `.app-content.scrollTop = 0`(또는 휠 위로) → `#nav-toggle` 버튼 y 12–57.6, 잘림 0, 중심 hit 있음 | 예전 y −38·되돌릴 수 없음이 사라져야 함 |
| 320×568 한국어 | 닫힘·열림 | 머리글 447.23 → `main.screen` 위끝 ≈517.2, scrollTop 0에서 화면 보이는 높이 ≈50.8 | 스크롤하면 최대 568 | 위와 같음 |
| 390×844 영어 | 닫힘·열림 | 머리글 24, ≈69.6, 342 × 422.44, `main.screen` 위끝 ≈492.4, scrollTop 0에서 보이는 높이 ≈351.6 | 최대 844; 열림 `Ask privately`(쌓임, 예전 y 1029)는 `.app-content` 스크롤로 닿음 | 위와 같음 |
| 1280×900, 1200×800, 1440×900, 한국어 1280×900 | 닫힘·열림 | K1-M 표와 같은 수치여야 함(규칙 무변경) | — | `.app-content` `overflowY: hidden`, `Ask privately` 1200×800·1280×900 창 안 그대로 |

폭 주의: 헤드리스 Chromium이 스크롤바를 숨기면(Playwright 기본) 머리글 폭은 그대로 272/342다. 스크롤바가 자리를 차지하는 환경이면 `.app-content` 내용 폭이 스크롤바 폭만큼 줄어 머리글 줄바꿈이 늘 수 있다(예전에는 `main.screen`만 스크롤바를 가졌다) — 실측으로 기록. 건너뛰기 링크(`#main-content`로 포커스)는 `.app-content`를 화면 위끝(≈570.4, 또는 최대 scrollTop)까지 스크롤해야 한다. 좁은 폭을 쓰는 스펙(`setViewportSize` 720 미만): `app-shell`, `attention-surfaces`, `private-panel-usability`, `progress-tracer`, `work-mode` — narrow로 다시 돌릴 대상. `partial-perspective.spec` :184의 `main.scrollTop`은 기본 창(1280×720, 720 이상)이라 영향 없음.

**끝 상태.** `ls target` → exit 2(없음). 커밋 안 함. tickets.toml·epic Notes·roadmap·EXPERIENCE 손대지 않음. 새 `#[allow`·`serde_json::Value` 없음, golden `.hex` 변경 없음, docker·e2e 실행 안 함.

### K1-M (재측정) — K1 후속(B2) 뒤 (e2e 작업자 E, 2026-11-23)

**방법.** K1-M과 같은 방법(저장소 밖 진단 스펙, PG e2e compose 스택의 playwright 컨테이너, 실제 Chromium, 두 프레임 연속 같은 수치까지 읽기)으로, 작업 트리 = K1 + K1b + K1 후속(B2). 스펙 `/tmp/ideapot-125-k1m/diag/k1m2.spec.ts`(+ `k1m2.config.ts`, `/tmp/ideapot-125-k1m/diag-override2.yml`, 실행 `/tmp/ideapot-125-k1m/run-diag2.sh`), 키보드 경로 보조 스펙 `k1m3.spec.ts`(`run-diag3.sh`). 결과 `/tmp/ideapot-125-k1m/logs2/k1m2-results.jsonl`(46 측정)·`k1m3-results.jsonl`, 요약 `logs2/summary.txt`, 스크린샷 `diag/shots2/`(좁은 폭은 scrollTop 0·끝·패널 열림 직후 세 장씩). 대상은 K1-M과 같은 두 사안 — (가) 시연 `Pilot onboarding scope`(jimin, 개요), (나) 시드 사안(tracer_consultant, 근거) — 을 영어·한국어 × 1280×900·1200×800·1440×900·390×844·320×568 × 패널 닫힘·열림으로 쟀다. 720 미만에서는 스크롤을 사용자처럼 했다(`.app-content` 위에서 마우스 휠, 멈출 때까지 읽음). 토글 도달 = scrollTop 0으로 휠 올린 뒤 상자, 중심 `elementFromPoint`, Playwright 실행 가능성 검사(`click({ trial: true })`). 건너뛰기 링크 = scrollTop 0에서 링크에 포커스 → Enter. 포커스 링 = 머리글 컨트롤·`#nav-toggle`·패널 버튼·입력에 차례로 포커스(좁은 폭은 포커스가 열을 스크롤하게 둠)하고, 링(3px + offset 4px)을 잘라내는 모든 조상·창과 대조. 진단 스펙 첫 실행은 측정 46개를 모두 기록한 뒤 마지막 한국어→영어 되돌리기에서 실패했다(한국어 화면에서 내비 접근 이름이 바뀌어 `workspaceNav`가 못 찾음 — 진단 스펙 결함, 고침); 수치는 그 실행의 로그에서 가져왔다(`logs2/diag-1.log`).

**계산 스타일.** 720 미만 모든 측정: `.app-content` `overflowX: hidden`·`overflowY: auto`, `main.screen` `overflow: visible`·`containerType: normal`, 문서 스크롤 없음(`document.scrollingElement` scrollHeight = 창 높이 — 예외 하나, 아래 발견 (2)). 720 이상 모든 측정: `.app-content` `overflow: hidden`, `main.screen` `overflow: auto`, 패널 열림이면 `containerType: size`.

**720 미만 (모두 가로 넘침 0 — 문서·body·`.app-content`·머리글·막대·화면; 머리글·토글 컨트롤 전부 45.59 높이(44 이상); 토글은 scrollTop 0에서 버튼 24, 12–57.59, 중심 hit·trial 통과, 머리글과 겹침 0; 건너뛰기 링크 → 포커스 `#main-content`, 그 위끝 y −0.2…0.42).**

| 사안·언어·창 | 패널 | 머리글 (x, y, w × h, scrollTop 0) | `.app-content` scrollTop 범위 (scrollHeight) | `main.screen` (scrollTop 0의 y, 높이) / 0에서 보이는 높이 / 끝까지 스크롤 | 열림 직후(패널 머리 포커스) | 건너뛰기 링크 scrollTop | `Ask privately` |
|---|---|---|---|---|---|---|---|
| (가) 영어 320×568 | 닫힘 | 24, 69.59, 272 × 500.83 (목적 5줄, 막대 4줄) | 0–2472 (3040) | 570.42, 2469.53 / **0** / 화면 끝 도달(끝에서 보이는 높이 567.95) | — | 570 | — |
| (가) 영어 320×568 | 열림 | 같음 | 0–3322 (3890) | 570.42, 3319.25(쌓인 패널 825.72 포함) / 0 / 끝 도달 | scrollTop 2785, 머리 y 267.95–299.14 창 안; 토글 y −2773 → 휠로 0 → 12–57.59 hit | 570 | 열림 직후 y 721.3(창 아래 198.9) → 스크롤로 y 261.3–306.89, hit·trial 통과 |
| (가) 한국어 320×568 | 닫힘 | 24, 69.59, 272 × 447.23 | 0–2258 (2826) | 516.83, 2309.48 / **51.17** / 끝 도달 | — | 517 | — |
| (가) 한국어 320×568 | 열림 | 같음 | 0–3082 (3650) | 516.83, 3133.11 / 51.17 / 끝 도달 | scrollTop 2587, 머리 252.31–314.69 창 안; 휠로 0 → 토글 hit | 517 | 679.56 → 스크롤로 261.56–307.16, hit·trial 통과 |
| (가) 영어 390×844 | 닫힘 | 24, 69.59, 342 × 422.44 | 0–1771 (2615) | 492.03, 2123.02 / 351.97 / 끝 도달 | — | 492 | — |
| (가) 영어 390×844 | 열림 | 같음 | 0–2520 (3364) | 492.03, 2871.81 / 351.97 / 끝 도달 | scrollTop 2222, 머리 406.05–437.23; 휠로 0 → 토글 hit | 492 | 열림 직후 783.27–828.86 창 안, hit·trial 통과 |
| (가) 한국어 390×844 | 닫힘 | 24, 69.59, 342 × 373.59 | 0–1611 (2455) | 443.19, 2011.83 / 400.81 / 끝 도달 | — | 443 | — |
| (가) 한국어 390×844 | 열림 | 같음 | 0–2385 (3229) | 443.19, 2785.42 / 400.81 / 끝 도달 | scrollTop 2062, 머리 406.02–437.2; 휠로 0 → 토글 hit | 443 | 783.23 창 안, hit·trial 통과 |
| (나) 영어 320×568 | 닫힘 | 24, 69.59, 272 × **571.64** (제목 4줄·목적 3줄) | 0–1371 (1939) | 641.23, 1298 / 0 / 끝 도달 | — | 641 | — |
| (나) 영어 320×568 | 열림 | 같음 | 0–2221 (2789) | 641.23, 2147.72 / 0 / 끝 도달 | scrollTop 1684, 머리 268.23–299.42; 휠로 0 → 토글 hit | 641 | 721.58 → 스크롤로 261.58–307.17, hit·trial 통과 |
| (나) 한국어 320×568 | 닫힘 | 24, 69.59, 272 × 491.2 | 0–1204 (1772) | 560.8, 1211.63 / 7.2 / 끝 도달 | — | 561 | — |
| (나) 한국어 320×568 | 열림 | 같음 | 0–2028 (2596) | 560.8, 2035.25 / 7.2 / 끝 도달 | scrollTop 1533, 머리 252.42–314.8; 휠로 0 → 토글 hit | 561 | 679.67 → 스크롤로 261.67–307.27, hit·trial 통과 |
| (나) 영어 390×844 | 닫힘 | 24, 69.59, 342 × 435.22 | 0–804 (1648) | 504.81, 1143.19 / 339.19 / 끝 도달 | — | 505 | — |
| (나) 영어 390×844 | 열림 | 같음 | 0–1553 (2397) | 504.81, 1891.98 / 339.19 / 끝 도달 | scrollTop 1255, 머리 406–437.19; 휠로 0 → 토글 hit | 505 | 783.22 창 안, hit·trial 통과 |
| (나) 한국어 390×844 | 닫힘 | 24, 69.59, 342 × 386.38 | 0–755 (1599) | 455.97, 1143.19 / 388.03 / 끝 도달 | — | 456 | — |
| (나) 한국어 390×844 | 열림 | 같음 | 0–1529 (2373) | 455.97, 1916.78 / 388.03 / 끝 도달 | scrollTop 1206, 머리 406.16–437.34; 휠로 0 → 토글 hit | 456 | 783.38 창 안, hit·trial 통과 |

판단: 예전 결함 셋이 사라졌다 — 320×568 영어 닫힘 "보이는 높이 0·닿을 수 없음"(이제 화면 전체 2469.53px이 스크롤로 닿고 끝까지 보임), 한국어 51px(같음), 열림 때 `#nav-toggle` y −38·되돌릴 수 없음(이제 패널 머리 포커스가 열을 스크롤해도 휠로 0까지 되돌아가 토글 12–57.59, hit 있음). scrollTop 0에서 320×568의 화면 첫 줄이 창 밖인 것은 머리글이 내용과 함께 스크롤하는 설계대로다(머리글 높이는 K1-M과 같음: 500.83/447.23/422.44/373.59). 머리글은 스크롤 전후 크기 그대로(예: (가) 영어 320 끝에서 y −2402.41, 272 × 500.83). 쌓인 패널은 `max-height: none`, 화면(`main.screen`) 안.

포커스 링(K1-M 방법 + 열 스크롤): 머리글 컨트롤 5–6개와 `#nav-toggle` — 모든 창에서 잘림 0, 가림 0, `:focus-visible`. 패널 열림 좁은 폭에서 패널 버튼·입력까지 9개: 잘림 0, 예외 `#ask-ai-submit` 하나가 320×568 열림 넷((가) 영어·한국어, (나) 영어·한국어)에서 `.app-content`·창 아래 끝에 6.9–7.3px 잘림 — 프로그램 `focus()` 순서(위에서 내려옴)가 버튼 상자를 열 아래 끝에 맞춘 결과. 실제 키보드 경로(`k1m3`: 패널 머리 포커스 → Tab 3번 → `Ask privately`)에서는 네 창(320·390·1280·1200, (가)·(나)) 모두 잘림 0(320에서 y 261.3–306.89). 이 끝맞춤 잘림은 아래 발견 (1)과 같은 원인이다.

스크롤바(보고): Playwright 기본은 `--hide-scrollbars`(위 수치, 스크롤바 폭 0). 고전 스크롤바를 켜면(`ignoreDefaultArgs: ["--hide-scrollbars"]`, 15px) 열 내용 폭이 375/305로 줄어 머리글 폭 327/257, 높이 (가) 영어 390×844 476.03(+53.59), 320×568 532.02(+31.19, 제목 2줄) — 줄바꿈이 늘지만 가로 넘침 0, 화면 끝 도달, 토글 그대로(`scrollbars-*` 측정·스크린샷). 겹치는 오버레이 스크롤바(모바일)에서는 폭 변화 없음.

**720 이상 — K1-M과 같음(규칙 무변경 확인).**

| 사안·언어·창 | 닫힘 머리글 h / 화면 보이는 높이 | 열림 머리글 h / 화면 | 열림 `Ask privately` (y, 창 안·패널 안) | K1-M 대비 |
|---|---|---|---|---|
| (가) 영어 1280×900 | **224.81** (264, 12, 992) / 663.19 | **150.42** (180.13, 12, 1075.88; 토글 24, 12 같은 행) / 737.58 | 576.64–622.23, 예·예(패널 186.42–876.0) | 같음 |
| (가) 영어 1200×800 | 224.81 / 563.19 | 224.81 / 563.19 | **651.03–696.62**, 예·예(패널 260.81–776.0) | 같음 |
| (가) 영어 1440×900 | 150.42 / 737.58 | 150.42 / 737.58 | 576.64–622.23, 예·예 | 같음 |
| (가) 한국어 1280×900 | 175.22 / 712.78 | 150.42 (142.2, 12) / 737.58 | 576.64–622.23, 예·예 | 같음 |
| (가) 한국어 1200×800 | 175.22 / 612.78 | 150.42 / 637.58 | 576.64–622.23, 예·예 | 새로 잼 |
| (가) 한국어 1440×900 | 150.42 / 737.58 | 150.42 / 737.58 | 576.64–622.23, 예·예 | 새로 잼 |
| (나) 영어 개요 1280×900 / 1440×900 | **200.02** / 687.98; 150.42 / 737.58 | — | — | 같음 |
| (나) 영어 근거 1280×900 | 200.02 / 687.98 | 150.42 / 737.58 | 576.64–622.23, 예·예 | 같음 |
| (나) 영어 근거 1200×800 | 200.02 / 587.98 | 200.02 / 587.98 | **626.23–671.82**, 예·예(패널 236.02–776.0) | 같음 |
| (나) 영어 근거 1440×900 | 150.42 / 737.58 | 150.42 / 737.58 | 576.64–622.23, 예·예 | 같음 |
| (나) 한국어 근거 1280×900 | 150.42 / 737.58 | 150.42 / 737.58 | 576.64–622.23, 예·예 | 같음(열림), 닫힘은 새로 잼 |
| (나) 한국어 근거 1200×800 / 1440×900 | 150.42 / 637.58; 150.42 / 737.58 | 150.42 / 637.58; 150.42 / 737.58 | 576.64–622.23, 예·예 | 새로 잼 |

720 이상 전부: 가로 넘침 0, 컨트롤 45.59(44 이상), 링 잘림 0(K1-M 방법), `.app-content` scrollTop 범위 0(scrollHeight = 창 높이).

**발견 — 기존 결함, B2 후속이 만들지 않음(오케스트레이터: 12.26 후보로 deferred-work, 12.25 범위 아님).**

1. **키보드 포커스 스크롤이 링을 2–7.5px 자름(모든 폭).** 브라우저의 포커스 스크롤은 컨트롤의 border box를 스크롤 상자 끝에 맞추고, 링(outline 3px + offset 4px, `style/tailwind.css:1373-1390`)을 위한 `scroll-margin`/`scroll-padding`이 없다. `k1m3` Tab 경로(건너뛰기 링크부터 60번): 720 이상 1200×800 `main.screen` 안 `Notification settings` 7.5px, `Record a claim` 6.6px, `Register a material` 2.6px, 내비 `#locale-switch` 6.6px(`nav.workspace-nav`); 720 미만 `.app-content` 안 320×568 `Open Client relay` 7.0px, `Open Evidence and claims` 3.2px, 390×844 `Open Client relay` 2.0px, `Propose an invariant` 7.4px. 건너뛰기 링크(`.skip-link` `top: 0`, `:486-490`)는 모든 폭에서 창 위로 7px 잘림. 패널 입력 `#private-ai-question`(textarea)은 320×568에서 Tab으로 포커스할 때 브라우저가 캐럿만 보이게 스크롤해 상자 아래 31px가 창 밖(텍스트 입력의 브라우저 동작).
2. **(나) 영어 320×568에서 문서가 세로로 14px 스크롤됨.** `#work-mode-announce`(`crates/web/src/work_mode.rs:302`, `.visually-hidden` `position: absolute`, `style/tailwind.css:644-654`)의 조상에 위치 지정 요소가 없어(`.work-mode` `:2360`에 `position` 없음) 초기 포함 블록 기준으로 놓이고, 머리글(571.64)이 창보다 길어 y 580.52–581.52가 `.app-content`의 잘라내기를 벗어난다 → `document.scrollingElement` scrollHeight 582 / 568. 다른 측정(머리글이 창 안에 끝나는 경우)에서는 0. 가로 넘침은 0.

**narrow e2e (각 스펙 하나씩, `/tmp/ideapot-e2e-narrow.sh <pg|turso> "<spec>"`, 실행 `/tmp/ideapot-125-k1m/run-narrow2.sh`, 로그 `/tmp/ideapot-125-k1m/logs2/<backend>-<spec>.log`, 요약 `logs2/narrow-summary.txt`).**

- PG: `app-shell` 4 passed, `attention-surfaces` 3, `private-panel-usability` 5, `progress-tracer` 4, `work-mode` 5, `assistance-panel` 4, `experience-gate` 6, `topic-screen` 5 — 모두 `exit=0`, 재시도·flaky 없음.
- Turso: `app-shell` 4 passed, `private-panel-usability` 5, `progress-tracer` 4, `work-mode` 5, `experience-gate` 6 — 모두 `exit=0`, 재시도·flaky 없음.

**정적.** `npm --prefix e2e run check:helpers` exit 0(`0 violations in 84 spec files`), `check:helpers:self-test` exit 0(`R1-R8 each fire on their planted line`), `report:self-test` exit 0. e2e 파일 변경 없음(`git status --short e2e` = K1b의 `e2e/support.ts`만).

**판정.** 720 미만: 화면 전체가 스크롤로 닿고, 토글은 늘 되돌아와 닿으며(320×568 영어·한국어, 닫힘·열림 포함), 패널 머리 포커스는 창 안, 건너뛰기 링크는 `#main-content`를 위끝에, 가로 넘침 0, 컨트롤 44 이상, K1-M 방법의 링 잘림 0, 쌓인 패널의 `Ask privately`는 스크롤로 닿음. 720 이상 수치 K1-M과 같음. K1-M 체크. 발견 (1)(2)는 기존 결함으로 12.26 후보.

**끝 상태.** 제품 코드·e2e·문서 변경 없음(이 Notes와 K1-M 체크만). compose `e2e`·`turso-e2e` 프로젝트는 실행마다 `down -v`(남은 컨테이너 `ideapot-32-pg186`뿐). 커밋 안 함.

### K2 결정 영역·Agree·옛 문장·용어 (빌더 A, 2026-11-23)

**A8 preflight.** `RUST_LOG=debug`(cargo는 모두 `env -u RUST_LOG`), `RUST_BACKTRACE=1`, `RUSTFLAGS` 빈 값, `CARGO_TARGET_DIR=/mnt/build/cargo-magicpot` 상속, `IDEAPOT_*` 0개, `/mnt/build` 여유 172G(82%), 다른 cargo 프로세스 없음, `target/` 없음. HEAD = `baseline_revision` `e2167a1c25`(그대로). K1·K1b·K1 후속 미커밋 변경은 건드리지 않았다. 로그 `/tmp/ideapot-125-k2/logs/`, 가드 백업 `/tmp/ideapot-125-k2/backup/`(`fixed.sha256`, K2가 바꾼 12파일).

**바꾼 파일.**

- `crates/web/src/topic_areas.rs` — `DecisionArea`: 공식 보기 내용(있으면) → `TopicAgreement` → `div[hidden=official]`(`ReliedEvidence` = 맥락 요약(접지 않음) + `details#relied-evidence`). 이해 영역은 그대로(요약 → 패널). 모듈·컴포넌트 문서 갱신. 새 시험 모듈(G2b).
- `crates/web/src/agreement.rs` — `AgreementBody` 순서(S4): `DecisionChangeBanner`(있을 때) → 재논의 → 무변경 확인 → `section[aria-labelledby=decision-wording]`(머리·문구·조건·불확실성·전제·작성자·개정 이유, 관련 구성원 아닐 때 문장, `ProposeWordingForm`) → `section.stack`(`StatementForm`, 결정 문구가 있을 때) → `section.stack`(구성원 표·`p.consensus-panel__tally`) → `section[aria-labelledby=next-steps-heading]`(h3 `Next steps` → h4 `Officialization` → 공식 상태·미리보기 opener·공식화 문장·`#wording-refinement-status`·오류·복구·미리보기·개정 편집기 — 표명만 빠짐) → 새 `section.stack`(`WordingChangeSection`·`details#earlier-wording-versions`·`WordingClarifications`, 그리고 `ReviseWordingForm`) → `details#statement-history`. 새 `DecisionChangeBanner`(예전 `consensus-panel__change` 마크업·문장 그대로, 머리만 새 문장, 끝에 `div.action-row` 안 `button#decision-recheck`(`Re-check now`) + 기존 `a#decision-impact-link`). 새 `Recheck`/`recheck_step`: 내 이해가 현재 버전 `Aligned`가 아니면 이해 단계(핵심 질문이 없으면 `add-key-question`), 아니면 표명 폼(이미 열려 있으면 그대로 두고 `focus_first_field_when_shown("record-statement-form")`), 둘 다 내 몫이 아니면 버튼 없음. `refinement_success`는 `use_outcome_shown(refinement_landing)`일 때만. 시험: :1794를 `the_decision_area_leads_with_the_change_the_wording_and_the_statement`(G2)로 새 순서·같은 강도로, :1907 `a_context_change_leads_the_panel_with_its_reasons`(G10) 새 머리·`Re-check now`·"Not current" 없음, 새 `the_recheck_action_opens_the_step_that_is_due`(G3, 메모리 라우터에서 실제 클릭 리스너 호출), 한국어 시험의 `StateLimit` 값.
- `crates/web/src/agreement_forms.rs` — 새 `AgreeNeeds { CheckFirst { version } | KeyQuestionFirst { version } }`·`AgreeNeeds::of(agreement, understanding)`(`member_states::own_understanding`, 이해 읽기 없으면 합의 읽기의 내 행), `sentence`/`link`/`step`. `StatementFormView`에 `agree_needs`·`topic_id` prop: 안내 문장 = `Statement` 선택 상자의 hint(`#record-statement-position-hint`, `aria-describedby`), 그 바로 아래 `UnderstandingStepLink#record-statement-agree-step`; `draft.position == Agree`일 때만 `FormShell.blocked_reason` = 같은 문장(`#record-statement-submit-reason`, 버튼 `aria-disabled`·포커스 가능·요청 없음). `StatementForm`이 `AgreeNeeds::of(&wire, reads.understanding)`를 넘김. 새 시험 `agree_says_what_it_needs_before_submit`(G5).
- `crates/web/src/understanding_forms.rs` — 새 `UnderstandingStep { Check, KeyQuestion }`(`base()`), `UnderstandingForms::open_step`(닫혀 있을 때만 `opened()`), `go_to_step`(열기 → `navigator().push(/topics/{id}/understanding)` → `focus_first_field_when_shown("{base}-form")`), `UnderstandingStepLink`(수정 키 클릭은 브라우저 기본). `KeyQuestionForm`·`CheckForm`의 base 문자열은 `UnderstandingStep::*.base()`로(바이트 같음). 문서 주석 문장 갱신.
- `crates/web/src/form.rs` — `OnDemand.recorded_at: Option<u64>`(+ `landed_at`, `moved_on`; `opened`·`committed`가 지움), `LandingReads::topic_version()`(읽기들의 최대 사안 버전), `use_landing`이 착지 해소 때 `max(읽기 버전, 머리글 버전)`을 `recorded_at`로, 새 `use_outcome_shown`(문장 = `recorded && !moved_on(머리글 버전)`; 화면이 없을 때 확정된 기록(착지 없음)은 다시 그릴 때의 머리글 버전으로 착지한 것으로 봄), `FormToggle`이 그것을 씀. 새 시험 `a_success_line_goes_once_the_topic_moves_on`(G4).
- `crates/web/src/i18n.rs`·`i18n/en.rs`·`i18n/ko.rs` — `// <12.25>` 2115 `RecheckAction`, 2116 `AgreeNeedsAlignment { version }`, 2117 `AgreeCheckLink { version }`, 2118 `AgreeNeedsKeyQuestion { version }`(Design Notes 문장 그대로). 바뀐 문장(S6·S8, 영어/한국어): 483 `StateHeld`, 485 `StateLimit`, 572 `MeaningUnclear`, 573 `MeaningUnclearFor`, 594 `CheckHeld`, 625 `ContextChangeHeading`. 영어 고정 표(`alignment_consensus_english_equals_the_contract_sentences`) 97 → 98행 + 인자 있는 일곱 문장. **다음 빈 index 2119**(K3 몫 2119–2122; `NextStepNone` 93·`AttentionNoOther` 95 재사용 여부는 K3가 정함).
- `crates/web/src/locale_ssr_tests.rs` — 새 `the_decision_change_and_what_agree_needs_render_korean`(결정 영역: 배너 머리·`Re-check now`·Agree 안내·링크·`StateHeld`·`StateLimit`; 이해 영역: `MeaningUnclear`·`MeaningUnclearFor`; 영어 렌더가 대조, "Not current" 없음).
- 시험 문장만: `member_states.rs`(:850 `StateLimit`, :879 `StateHeld`), `understanding.rs`(:968·:1020 `CheckHeld`, :1156 `MeaningUnclear`, :1336·:1511·:1524 `StateLimit`).
- **K2 소유 밖(계획 밖 결정 7).** `crates/web/src/topic_screen_tests.rs`(K3 소유) 두 줄: :1975 결정 영역에서 패널이 요약·근거보다 앞(예전 단언의 반대, 이해 영역 단언 그대로), :2242 한국어 결정 화면의 "패널 밖" 조각을 요약부터로. S4의 직접 결과라 같은 강도로 고쳤다.

**계획과 다른 점·계획 밖 결정.**

1. **`ProposeWordingForm`은 문구 절 안(표명 앞)에 남겼다.** Design Notes는 "제안/개정 폼"을 공식화 뒤로 묶지만 제안 폼은 결정 문구가 없을 때(또는 첫 문구 요청이 미확정일 때)만 열리며 그때는 표명 폼·문구가 없다 — 문구가 들어갈 자리가 그 행동의 자리다. 매트릭스 "결정 순서"(문구 있음)에는 영향 없음. 개정 폼(`ReviseWordingForm`)은 계획대로 아래 절.
2. **`Next steps` h3를 남겼다.** 표명이 빠져 이제 공식화만 묶는다(카탈로그·한국어 시험 무변경). 표명 절은 머리 없는 `section.stack`(여는 버튼 이름이 이름).
3. `Re-check now`의 이해 단계는 확인할 핵심 질문이 없으면(`check_blocked`) `Add a key question` 폼을 연다(Agree 링크와 같은 규칙, S7). 관련 구성원이 아니고 이미 정렬이면 버튼을 그리지 않는다(할 단계가 없음).
4. 옛 성공 문장의 착지 버전 = `max(LandingReads의 사안 버전, 머리글 버전)` — 자기 기록이 버전을 올렸는데 머리글(작업대 읽기)이 아직 이전 버전인 경쟁에서도 B5를 지킨다(G4가 머리글 v3·읽기 v4로 시험). 착지 없이 확정된 기록(화면이 없을 때)의 대체 규칙은 계획 밖 추가(`use_outcome_shown`).
5. G2b는 계획대로 `topic_areas` 시험(`the_decision_area_puts_its_panel_before_the_summary_and_the_evidence`)으로 새로 만들었다(요약이 어떤 `details`에도 들어 있지 않음, 공식 보기는 공식 내용 → 패널 → 숨은 요약·근거).
6. CSS 변경 없음(기존 `.action-row`·`.link-control`·`.input-control__hint`·`.action-reason`만). D3b는 K3 몫이라 하지 않았다. 이벤트·ledger·권한·application·wire·서버 함수 변경 없음, 판정 규칙 불변(서버 `AlignRequired`는 그대로 안전망), AD-8: 새 DOM의 id는 고정 문자열, 새 href는 사안 id만(`/topics/{id}/understanding`).
7. 위 "K2 소유 밖" `topic_screen_tests.rs` 두 줄.

**명령·종료 코드·시간(모두 `env -u RUST_LOG CARGO_TARGET_DIR=/mnt/build/cargo-magicpot`, 한 번에 cargo 하나, 최종 바이트 = `fixed.sha256`).**

| 명령 | 결과 | 시간 | 로그 |
|---|---|---|---|
| `cargo fmt --check` | 첫 실행 exit 1(새 시험 20곳) → `cargo fmt` exit 0 → 최종 exit 0 | 3–5s | `fmt-check-1.log`, `fmt-1.log`, `fmt-check-final.log` |
| `cargo clippy -p ideapot-web --features server --all-targets -- -D warnings` | exit 0, 경고·오류 0 | 28s | `clippy-server-final.log` |
| `cargo clippy -p ideapot-web --features web --target wasm32-unknown-unknown -- -D warnings` | exit 0, 경고·오류 0 | 17s | `clippy-wasm-final.log` |
| `cargo xtask experience-check` | exit 0, `0 violations in 2396 scoped items` | 8s | `xp-final.log` |
| `cargo xtask experience-check --self-test` | exit 0, `19 rules each found at their planted line, negative fixtures clean` | 0s | `xp-self-final.log` |
| `cargo test -p ideapot-web --features server --lib -- agreement agreement_forms understanding understanding_forms form member_states wording_refinement topic_areas i18n locale_ssr` | exit 0, `622 passed; 0 failed; 673 filtered out`; 새·바뀐 시험 일곱(G2·G2b·G3·G4·G5·G10·한국어) 모두 `running`·ok | 60s | `test-k2-final.log` |
| `cargo test -p ideapot-web --features server --lib`(전체) | exit 0, `1295 passed; 0 failed`(K1 후속 1290 + 새 시험 5) | 2s(빌드 재사용) | `test-web-lib-final.log` |

첫 K2 실행(`test-k2-1.log`)에서 둘 실패 → 고침: `topic_screen_tests::the_decision_screen_in_korean_is_catalog_text_outside_the_panel`(패널이 앞으로 와 조각 기준을 요약부터로), 내 새 한국어 시험의 `CheckHeld` 단언(이해 영역 시드가 그 문장을 그리지 않음 — 단언 제거, `CheckHeld` 영어는 `understanding.rs` 시험·고정 표가, 한국어는 카탈로그 시험이 덮음).

**가드(하나씩 바꾸고 실패 관찰 → 백업 복원 → `sha256sum -c fixed.sha256` 12파일 모두 OK).**

- **G2b** `DecisionArea`에서 요약·근거를 패널 앞으로 → exit 101, `topic_areas::tests::the_decision_area_puts_its_panel_before_the_summary_and_the_evidence`(:294), `topic_screen_tests::understanding_and_decision_areas_mount_the_existing_panels`(:1975). `guard-G2b.log`.
- **G2** 패널에서 표명 절을 구성원 표 뒤로 → exit 101, `agreement::screen_tests::the_decision_area_leads_with_the_change_the_wording_and_the_statement`(:1915). `guard-G2.log`.
- **G3** `recheck_step`이 늘 `Statement` → exit 101, `agreement::screen_tests::the_recheck_action_opens_the_step_that_is_due`(:2080). `guard-G3.log`.
- **G4** `use_outcome_shown`에서 `!moved_on` 비교 제거 → exit 101, `form::tests::a_success_line_goes_once_the_topic_moves_on`(:7358, 다른 사람의 v5에서 문장이 남음). `guard-G4.log`.
- **G5** `StatementFormView`가 `agree_needs`를 무시 → exit 101, `agreement_forms::tests::agree_says_what_it_needs_before_submit`(:2518), `locale_ssr_tests::the_decision_change_and_what_agree_needs_render_korean`(:2619). `guard-G5.log`.
- **G10** `ContextChangeHeading` 영어를 옛 문장으로 → exit 101, `agreement::screen_tests::a_context_change_leads_the_panel_with_its_reasons`(:1870), `i18n::tests::alignment_consensus_english_equals_the_contract_sentences`(:10508), `locale_ssr_tests::the_decision_change_and_what_agree_needs_render_korean`(:3949). `guard-G10.log`.

최종 sha256(앞 12자): `topic_areas.rs` 3921a8d6d3a5, `agreement.rs` 5281ace7d8fe, `agreement_forms.rs` 7fd949f9daf2, `form.rs` 0fe2ca69dac4, `i18n/en.rs` 081a0b82cbfe, `i18n/ko.rs` c1171ba26324, `i18n.rs` 962779a15326, `understanding_forms.rs` b4619a025a09, `understanding.rs` 8d9c3bed4723, `member_states.rs` 506a807b9dd4, `locale_ssr_tests.rs` 73c355bbf333, `topic_screen_tests.rs` 50ea851fed86.

**K2b(E)에게 — 바뀐 문장(영어 / 한국어).**

| 키(index) | 예전 영어 | 새 영어 | 새 한국어 |
|---|---|---|---|
| `ContextChangeHeading`(625) | `Not current — the topic context changed to Topic v{n}` | `Changed at Topic v{n}: re-check before you state` | `맥락 v{n}에서 바뀜: 표명하기 전에 다시 확인하세요` |
| `StateHeld`(483) | `Alignment held at Topic v{n}` | `Not aligned yet at Topic v{n}` | `맥락 v{n}에서 아직 정렬되지 않음` |
| `CheckHeld`(594) | `Alignment held at Topic v{n}: {k} key question(s) unanswered or unclear.` | `Not aligned yet at Topic v{n}: {k} key question(s) unanswered or marked as not understood.` | `맥락 v{n}에서 아직 정렬되지 않음: 답이 없거나 이해하지 못했다고 표시한 핵심 질문 {k}개.` |
| `StateLimit`(485) | `Cannot be confirmed with your access` | `Not shared with you` | `나에게 공유되지 않음` |
| `MeaningUnclear`(572) | `Meaning still unclear` | `I don't understand this question` | `이 질문의 뜻을 모르겠음` |
| `MeaningUnclearFor`(573) | `Meaning still unclear: {q}` | `I don't understand this question: {q}` | `이 질문의 뜻을 모르겠음: {q}` |
| 새 `RecheckAction`(2115) | — | `Re-check now` | `지금 다시 확인하기` |
| 새 `AgreeNeedsAlignment`(2116) | — | `Agree needs your aligned understanding check at Topic v{n}. Dissent and Hold do not.` | (Design Notes 표) |
| 새 `AgreeCheckLink`(2117) | — | `Check your understanding at Topic v{n}` | `맥락 v{n}에서 내 이해 확인하기` |
| 새 `AgreeNeedsKeyQuestion`(2118) | — | `Agree needs an aligned understanding check at Topic v{n}, and this topic has no key question to check against yet.` | (Design Notes 표) |

`MemberUnderstandingLimit`(긴 설명), `ContextChangeStatements`·`ContextChangeRecheck`, `PreviewInvalidContext`("This preview is no longer valid: the topic context changed to Topic v…"), 머리글 `FreshnessNotCurrent`("Not current: …")는 그대로다.

**K2b(E)에게 — 선택자·구조.**

- 결정 영역 `section[data-area="decision"]`의 자식: (공식 보기면 `section[data-component="official-content"]`) → `section#decision[data-component="consensus-panel"]` → `div`(공식 보기면 `hidden`) > `section.context-summary[data-component="context-summary"]` + `details#relied-evidence`. 예전에는 `div` > 요약·근거가 패널 **앞**이었다.
- 패널 `section#decision > div.stack[data-reflected-cursor]`의 자식 순서: `section.consensus-panel__change[data-component="feedback-message"]`(변경 있을 때, **첫 자식**; `h3` = 새 머리, 이유 목록, 두 문장, `div.action-row` > `button#decision-recheck` + `a#decision-impact-link`) → 재논의 패널 → 무변경 확인 → `section[aria-labelledby="decision-wording"]`(`h2#decision-wording`, 문구 `p.alignment-record__text`, 조건·불확실성, 전제, 작성자, 개정 이유, `Propose a decision wording`) → `section.stack` > `#record-statement-toggle`(`Record your statement`)·`#record-statement-form` → `section.stack` > 구성원 표·`p.consensus-panel__tally` → `section[aria-labelledby="next-steps-heading"]`(h3 `Next steps`, h4 `Officialization`, `#agreement-preview-opener`, `#officialization-status`, `#wording-refinement-status`, 미리보기, 개정 편집기) → `section.stack`(문구 변경 절, `details#earlier-wording-versions`, AI 문구 제안, `#revise-wording-toggle`(`Revise the wording`)) → `details#statement-history`.
- Agree 안내(표명 폼 안, 내 이해가 현재 버전 `Aligned`가 아닐 때): `p#record-statement-position-hint.input-control__hint`(= `select#record-statement-position`의 `aria-describedby`, 즉 접근 가능한 설명), 바로 아래 `a#record-statement-agree-step.link-control`(href `/topics/{id}/understanding`, 이름 `Check your understanding at Topic v{n}` 또는 `Add a key question`). `Agree`를 고른 동안만 `button#record-statement-submit[aria-disabled="true"]`(포커스 가능, `aria-describedby="record-statement-submit-reason"`) + `p#record-statement-submit-reason.action-reason`(같은 문장), 클릭해도 `submit_agreement` POST 0. `Dissent`·`Hold`·정렬됨은 막힘 없음.
- 링크·`Re-check now`(이해 단계): 라우터 이동 + 이해 영역의 `#check-understanding-form`(또는 `#add-key-question-form`)이 열리고 첫 입력에 포커스, 결정 화면의 표명 초안·열림은 프레임에 그대로(돌아오면 같은 초안). `Re-check now`(정렬됨): 같은 화면에서 `#record-statement-form`을 열고(열려 있으면 닫지 않음) 첫 입력(`select#record-statement-position`)에 포커스.
- 옛 성공 문장: `#{base}-outcome`(예: `#record-statement-outcome` "Statement recorded.")과 `#wording-refinement-status`는 사안 버전이 그 기록이 착지한 읽기의 버전을 넘으면 사라진다; 자기 기록이 올린 버전·같은 버전에서는 남는다.

**K2b(E)에게 — 이제 실패할(또는 뜻이 약해진) e2e(확인: `rg`, 실행 안 함).**

- 배너 머리(실패): `invariant-impact.spec.ts:95`, `kf2-demo.spec.ts:256`, `stale.spec.ts:171`, `withdrawal.spec.ts:138`. `stale.spec.ts:211`(`/^Not current —/` 0개)은 통과하지만 뜻이 비었다 → 새 머리 정규식으로.
- `StateHeld`·`CheckHeld`(실패): `alignment-stance.spec.ts:97·106`, `epic-facilitation-depth.spec.ts:311`, `individualized-questions.spec.ts:310`. 부정 단언(통과하지만 약해짐): `individualized-questions.spec.ts:371`(비밀 목록의 `"Alignment held at Topic"`), `support.ts:1859` `noUnderstanding`(`/^Alignment held at Topic/` 0개) → `Not aligned yet at Topic`으로.
- `StateLimit`(실패): `alignment-consensus.spec.ts:103`, `consensus.spec.ts:111`, `kf2-demo.spec.ts:234·235`.
- `MeaningUnclearFor` 이름(실패): `alignment-stance.spec.ts:102·182`, `kf2-demo.spec.ts:179`(체크박스 이름 `I don't understand this question: {q}`).
- **Agree 서버 거절 경로(실패, B4/B9 판단 필요):** `alignment-consensus.spec.ts:306-317`와 `consensus.spec.ts:86-91`은 정렬되지 않은 구성원이 `Agree`로 `Submit statement`를 눌러 `submit_agreement` 응답(`ok() == false`)과 알림 "Agreeing requires your aligned understanding check at Topic v…"를 기다린다. 이제 제출 버튼이 막혀 요청이 나가지 않으므로 `waitForResponse`가 끝나지 않는다. 같은 강도의 새 단언: 이유 보임(`#record-statement-submit-reason`, 선택 상자 설명), POST 0, 입력(Reason·선택값) 유지. 서버 거절 문장 자체를 UI로 단언하는 뜻이 꼭 필요하면 B9(멈춤) — 서버 판정은 바뀌지 않았다.
- 순서: `rg -n "next-steps-heading|consensus-panel__tally|decision-wording" e2e`에서 순서를 단언하는 스펙은 찾지 못했다(`wording-refinement.spec.ts:131·429`는 문구 머리의 문장·포커스만). 결정 영역에서 요약·`Evidence on this topic`이 패널 위라는 위치·Tab 수에 기대는 스펙이 있으면 바뀐다(Tab 수 보고는 보고만).
- 옛 성공 문장: 다른 구성원(또는 CLI)이 사안 버전을 올린 뒤에도 `Statement recorded.`·`New wording version recorded.`·다른 폼의 `… recorded.`가 남아 있다고 단언하는 스펙은 실패한다(`submitForm`처럼 자기 기록 직후 확인은 그대로 통과해야 함). 정적으로 찾지 못함 — narrow 실행으로 확인.

**K2-M(E)에게 — 잴 것과 기대(계산 아님, 구조상 기대).** 1280×900(패널 닫힘·열림)·390×844, 변경 전·후: (1) 변경 후 `section#decision > div.stack`의 첫 요소 = 배너, 배너 위끝 = 패널 위끝, `#decision-recheck`가 첫 화면 안. (2) `h2#decision-wording` 위끝 < 900, 변경 없는 상태에서 `#record-statement-toggle` 아래끝 ≤ 900(계획 목표, 보고만); 항상 `#record-statement-toggle` 아래끝 < `[data-component="context-summary"]` 위끝 < `details#relied-evidence` 위끝. (3) 표명 폼을 열고 내 이해가 정렬이 아니면 `#record-statement-position-hint`와 `#record-statement-agree-step`이 보이고(44px 링크), `Agree` 선택 때만 `#record-statement-submit-reason` 보임. (4) `Re-check now`·Agree 링크 → 이해 영역 URL, `#check-understanding-form` 열림, `document.activeElement`가 그 첫 `textarea`(첫 핵심 질문 답), 돌아와 표명 초안 그대로. (5) 정렬된 구성원의 `Re-check now` → `#record-statement-form` 열림·`select#record-statement-position` 포커스. 390×844는 `.app-content`가 스크롤 상자(K1 후속)라 같은 DOM 순서를 스크롤로 잰다. B3(조각 주소·전제 링크의 근거 펼침·착지 포커스)·B5·B8이면 멈춤.

**끝 상태.** `ls target` → exit 2(없음). 커밋 안 함. tickets.toml·epic Notes·roadmap·EXPERIENCE·e2e 손대지 않음, docker·e2e·전체 게이트 실행 안 함. 새 `#[allow`·`serde_json::Value` 줄 0, golden `.hex` 변경 0.

### K2b e2e 이전 (e2e 작업자 E, 2026-11-23)

**바꾼 파일(e2e만, 제품 코드 변경 없음).** `e2e/support.ts`, `alignment-consensus.spec.ts`, `consensus.spec.ts`, `alignment-stance.spec.ts`, `epic-facilitation-depth.spec.ts`, `individualized-questions.spec.ts`, `invariant-impact.spec.ts`, `kf2-demo.spec.ts`, `stale.spec.ts`, `withdrawal.spec.ts`, `topic-screen.spec.ts`(계획 밖 — 아래 B4(a)). 영어 고정, 고정 대기 없음.

- **새 helper(`support.ts`, `consensusLine` 뒤).** `decisionChangeHeading(v)`·`agreeNeedsAlignment(v)`(문장 상수); `expectDecisionOrder(page, banner|null)` — 배너 머리가 있으면 `section#decision > div.stack[data-reflected-cursor]`의 첫 자식에 그 머리와 `Re-check now`(패널 안 정확히 1개), 없으면 배너 머리 0개; 그다음 `#decision-wording` → `#record-statement-toggle` → 맥락 요약 → `details#relied-evidence`가 DOM 순서이고 위끝이 앞 요소 아래끝 이상(화면 아래로), 요약이 어떤 `details` 안에도 없음; `recheckNow(page)` — 배너의 `Re-check now` 클릭 → 이해 영역 URL·준비, `Check understanding` opener `aria-expanded=true`, 폼 보임, 첫 textbox 포커스; `expectAgreeBlocked(page, form, v, sent)` — `Agree` 선택 상태에서 선택 상자 설명 = 안내 문장, `#record-statement-position-hint` 보임, 링크 `Check your understanding at Topic v{n}` 보임, 제출 버튼 `aria-disabled=true`·설명 = 같은 문장, `#record-statement-submit-reason` 보임 → 제출 클릭(`force` — Playwright는 `aria-disabled`를 비활성으로 봄, 기존 `preview.click({ force: true })` 선례) 뒤 버튼 포커스 유지 → 그 뒤 보낸 `Read again` 읽기가 적용될 때까지 기다림(장벽) → `submit_agreement` POST 수 그대로, 선택값·공개 범위·Reason 그대로; `sendStatementDirectly(page, sent, {position, reason, audience})` — 앱이 실제로 보낸 표명 요청(`RecordDecisionStatement`인지 확인)을 같은 주소·content type·사안·버전으로, 새 `command_id`와 주어진 값으로 그 페이지 세션에서 기존 `replay`(페이지 안 `fetch`, 같은 출처·쿠키)로 보내고 서버 답을 돌려줌. `noUnderstanding`(:1859)의 부정 단언은 `/^Not aligned yet at Topic/`로.
- **서버 거절 두 곳(같은 강도: UI + 서버 직접).** `alignment-consensus.spec.ts:307-324` — 관찰자(정렬 안 됨)가 Agree·Reason·Holder 입력 → `expectAgreeBlocked`(이유 보임·POST 0·입력 유지) + `observerPosts() === 0`; 그다음 소유자가 바로 앞에서 앱으로 보낸 Agree 요청(:298-300 `waitForRequest`로 잡음)을 관찰자 세션으로 새 명령으로 직접 보냄 → `ok === false`, 본문에 `Agreeing requires your aligned understanding check at Topic v{n}.`(예전 UI 단언은 `…at Topic v` 접두사, 이제 버전까지). `consensus.spec.ts` — :69-79 소유자(정렬 안 됨)의 빈 제출 문제 목록에서 선택 상자 설명이 `"{안내} Choose a position"`(힌트가 문제보다 먼저 — 정렬 안 된 동안 늘 보이는 힌트), :88-92 `expectAgreeBlocked` + POST 수 그대로 + Reason 유지; :100-105 구성원의 실제 Agree 요청을 잡아 소유자 세션으로 직접 보냄 → `ok === false`, 같은 서버 문장(소유자 정렬은 :153 이후라 이 시점 서버는 거절해야 함). 서버 응답이 실패가 아니거나 문장이 다르면 시험이 실패한다 — B9 아님.
- **문장(S6·S8).** 배너: `invariant-impact:95`·`stale:171`·`withdrawal:139`는 `decisionChangeHeading(...)` exact, `kf2-demo:256`은 `/^Changed at Topic v\d+: re-check before you state$/`(버전을 읽는 기존 흐름 그대로), `stale:212`(비었던 부정 단언)은 새 머리 정규식 0개 + `expectDecisionOrder(member, null)`(같은 로케이터의 양성 대조는 :171). `Not aligned yet at Topic v…`: `alignment-stance:97·106`, `epic-facilitation-depth:311`, `individualized-questions:310`(`CheckHeld` 전체 문장); 비밀 목록의 `"Alignment held at Topic"` → `"Not aligned yet at Topic"`: `individualized-questions:371`, 그리고 같은 이유로 비었던 `alignment-stance:172`, `epic-facilitation-depth:365`(계획 "8곳"). `Not shared with you`: `alignment-consensus:103`, `consensus:118`, `kf2-demo:234·235`. 체크박스 `I don't understand this question: {q}`: `alignment-stance:102·182`, `kf2-demo:179`.
- **순서·`Re-check now`.** 배너 단언 자리마다 `expectDecisionOrder(page, 머리)`: `invariant-impact:96`(두 페이지), `kf2-demo:261`, `stale:172`, `withdrawal:140`. 배너 뒤 이해 영역으로 손으로 가던 자리를 `recheckNow`로: `invariant-impact:107-109`(두 페이지), `kf2-demo:274`(jimin, 그다음 기존 루프), `withdrawal:144`. `stale`은 열린 미리보기를 지키려고 두 번째 탭에서 정렬하는 설계라 그대로.
- **B4(a) — 옛 순서를 단언한 스펙(계획 rg로 못 찾음, narrow에서 발견).** `topic-screen.spec.ts:383`(결정 영역 `tops([요약, 근거, 패널])` 위→아래) → `:384` `tops([패널, 요약, 근거])`(같은 함수·같은 강도, S4의 새 순서). 이어지는 `Open premise` → 근거 펼침·창 안(`toBeInViewport`)·해시는 그대로 통과(B3 아님).
- **README·문서(K4 몫, 수정 안 함).** `README.md:2289-2290`(`Meaning still unclear`, `Alignment held`), `:2294`(`Alignment held at Topic v3`, `Cannot be confirmed with your access`), `docs/demo-presentation.md:53`(`Meaning still unclear`), `:58`(`Not current — the topic context changed to Topic v`). 수치 줄 변경 없음.

**정적(모두 `e2e/`).** `npm run check:helpers` exit 0 `0 violations in 84 spec files`; `check:helpers:self-test` exit 0; `report:self-test` exit 0 `self-test ok`; `tsc --noEmit …`(12.24 설정) 바꾼 11파일 exit 0; dummy env `npx playwright test --list --reporter=list`(`IDEAPOT_QUESTION_LIMIT=10` 등 — 3은 스펙 가드에 걸림) exit 0 `Total: 260 tests in 84 files`, 시험 이름 목록이 K1b `list2.log`와 같음(시험 추가 없음). 로그 `/tmp/ideapot-125-k2b/logs/`.

**narrow(`/tmp/ideapot-e2e-narrow.sh <pg|turso> "<spec>"`, 하나씩, 실행 `/tmp/ideapot-125-k2b/run-narrow.sh`, 요약 `logs/narrow-summary.txt`).** 주의: 인자는 경로 정규식이라 `consensus.spec`은 `alignment-consensus`도, `stale.spec`은 `ai-stale`도, `officialization.spec`은 `epic-officialization`도 잡는다 — 단독 실행은 `/consensus.spec`·`/stale.spec`·`/officialization.spec`로 했다.

- 첫 PG 실행: `consensus`(+`alignment-consensus`) 두 시험 실패 — 원인은 내 helper(`aria-disabled` 버튼에 보통 `click()` → Playwright actionability 대기 15s), 제품 결함 아님 → `force` 클릭으로 고침. `topic-screen` 1 실패 → 위 B4(a). 고친 뒤 모두 통과, 재시도·flaky·15s 일회성 시간 초과 없음.
- PG 최종: `/consensus` 3 passed, `alignment-consensus` 4, `alignment-stance` 1, `/stale` 3, `withdrawal` 1, `invariant-impact` 1, `kf2-demo` 1, `individualized-questions` 3, `epic-facilitation-depth` 3, `topic-screen` 5, `work-mode` 5, `assistance-panel` 4, `experience-gate` 6, `wording-refinement` 3, `premise-links` 3, `/officialization` 3, `reconsideration` 3 — 모두 `exit=0`.
- Turso: `/consensus` 3, `alignment-consensus` 4, `alignment-stance` 1, `/stale` 3, `withdrawal` 1, `invariant-impact` 1, `kf2-demo` 1, `individualized-questions` 3, `epic-facilitation-depth` 3, `topic-screen` 5, `wording-refinement` 3, `premise-links` 3, `/officialization` 3, `reconsideration` 3, `work-mode` 5, `experience-gate` 6 — 모두 `exit=0`.

### K2-M 실제 브라우저 측정 (e2e 작업자 E, 2026-11-23)

**방법.** K1-M과 같은 방법(저장소 밖 진단 스펙, PG e2e compose의 playwright 컨테이너, 실제 Chromium, 두 프레임 같은 수치까지 읽기, 키보드 방식 포커스 링 검사). `/tmp/ideapot-125-k2m/diag/k2m.spec.ts`(+ `k2m.config.ts`, `diag-override.yml`, `run-diag.sh`), 결과 `diag/k2m-results.jsonl`(29 기록; 첫 실행 `k2m-results-run1.jsonl`과 위치 수치 동일), 스크린샷 `diag/shots/`(맨 위·폼으로 스크롤 둘 다), 로그 `logs/diag-2.log`·`diag-3.log`. 대상: 시드 사안(목적 1280에서 두 줄), 자료 1 + 주장 3(요약이 실제 길이), 핵심 질문 1, 문구 v1(조건·불확실성), 소유자·관찰자 둘 다 Agree; 그다음 CLI `ReviseMaterial` → 배너(Topic v6); 소유자만 다시 확인 → **소유자 = 정렬됨, 관찰자 = 정렬 안 됨**. y는 스크롤 0의 창 좌표, "화면" = y / 창 높이.

| 상태 | 머리글 h | 배너 | `Re-check now` | `#decision-wording` | 문구 본문 | `Record your statement` | 구성원 표 | 맥락 요약 | `relied-evidence` |
|---|---|---|---|---|---|---|---|---|---|
| 변경 전, 영어 1280×900 닫힘(관찰자) | 224.81 | — | — | 302.8 | 350–374.8 | **746.0–791.6** (0.88) | 827.2 | 1679.7 (1.87) | 2665.6 |
| 변경 후, 영어 1280×900 닫힘(관찰자·소유자 같음) | 224.81 | 302.8–525.2 | 466.6–512.2 | **541.2** | 588.4–613.2 | **981.8–1027.3** (1.09–1.14) | 1060.3 | 2008.7 (2.23) | 2994.6 |
| 변경 후, 영어 1280×900 열림 | 175.22 | 253.2–500.4 | 441.8–487.4 | 516.4 | 563.6–588.4 | 957.0–1002.6 (1.06–1.11) | 1035.6 | 1983.9 | 2969.8 |
| 변경 후, 영어 390×844 | 453.63 | 589.2–1110.4 | 995.8–1041.4 (1.18) | 1126.4 (1.33) | 1204.7–1254.3 | 1697.3–1742.9 (2.01–2.07) | 1775.9 | 3601.8 (4.27) | 4908.1 |
| 변경 후, 한국어 1280×900 닫힘·열림 | 175.22 | 253.2–475.6 | 417.0–462.6 | 491.6 | 538.8–563.6 | 932.2–977.8 (1.04–1.09) | 1010.8 | 1940.3 | 2926.2 |
| 변경 후, 한국어 390×844 | 404.78 | 540.4–1011.9 | 897.3–942.9 | 1027.9 | 1075.1–1124.7 | 1567.7–1613.3 (1.86–1.91) | 1646.3 | 3382.2 | 4688.5 |

- **순서(S4).** 모든 측정에서 배너가 패널 첫 요소(`bannerFirst`), DOM·y 순서 문구 머리 < 표명 opener < 구성원 표 < 요약 < 근거, 요약은 접히지 않음.
- **첫 화면(1280×900) 답.** 변경 없는 상태: 문구(머리·본문)와 `Record your statement`가 모두 첫 화면 안(opener 아래끝 791.6 ≤ 900, 계획 목표 충족). 변경 뒤(배너 222px): 문구 머리·본문은 첫 화면 안(541–613), **`Record your statement`는 첫 화면 밖 127px**(981.8–1027.3; 패널 열림 102.6px, 한국어 77.8px), 열린 표명 폼은 1.13–1.70화면. 첫 화면 안의 행동은 배너의 `Re-check now`(466–512)이고, 정렬된 구성원에게는 그것이 표명 폼을 열어 첫 필드를 창 안에 포커스한다(아래). 계획 기대 (2)(문구 머리 < 900, 변경 없는 상태 opener ≤ 900)는 충족 — 변경 뒤 opener 위치는 보고만. 문구 본문과 opener 사이 368px = 조건·불확실성·전제·작성자 줄 + 아래 발견 (1)의 빈 상자.
- **Agree 안내(S7).** 정렬 안 된 관찰자: 폼을 열면 선택 전에도 힌트(`#record-statement-position-hint`)와 링크(`Check your understanding at Topic v6`, 44px; 390에서 49.6px)가 보이고, `Agree`를 고르면 `#record-statement-submit-reason`이 제출 버튼 옆(390에서는 아래)에 보이며 버튼 `aria-disabled=true`·`aria-describedby=record-statement-submit-reason`; 버튼은 포커스 가능(`focus()` 뒤 activeElement, 클릭 뒤에도 포커스 유지), 클릭 + `Read again` 장벽 뒤 `submit_agreement` POST **0**(영어·한국어 × 1280 닫힘·열림·390 여섯 경우 모두). 정렬된 소유자: 힌트·링크·이유 없음, 막힘 없음.
- **`Re-check now`·링크(영어·한국어 × 1280·390).** 정렬 안 됨: `Re-check now`와 Agree 링크 모두 → `/topics/{id}/understanding`, `#check-understanding-form` 열림, 포커스 = `textarea#check-understanding-answer-0`(첫 핵심 질문 답), 창 안(1280 y 518.8–594.3, 390 y 396.7–472.3). 브라우저 Back으로 돌아오면 표명 초안(`Agree`, Reason)과 열림 상태 그대로(B8 아님). 정렬됨: 같은 화면에서 `#record-statement-form`이 열리고 `select#record-statement-position` 포커스, 창 안(1280 y 543.9–591.9, 390 y 398.5–446.5).
- **옛 결과 문장(S6).** 변경 전 관찰자 화면에 `record-statement-outcome: Statement recorded.`(같은 버전 → 남음), 변경 뒤 모든 측정에서 결과 문장 0(B5 아님).
- **바닥.** 가로 넘침 0(문서·body·`.app-content`·`main.screen`·결정 영역, 모든 측정); 결정 영역의 보이는 컨트롤(14–17개) 모두 44×44 이상; 모든 컨트롤이 포커스되고 `:focus-visible`, 가림 0. 링 잘림: 프로그램 `focus()`가 창 아래 끝에 맞춘 컨트롤 1–4개에서 6.3–7.5px(`select#record-statement-audience`, `#record-statement-submit`, `summary` 표명 이력, `#revise-wording-toggle`, `View claim` 링크 등) — K1-M 발견 (1)과 같은 기존 원인(`scroll-margin` 없음), 12.26 후보에 이미 있음. 스크린샷(1280 맨 위·Agree 폼, 390 한국어 Agree 폼, `Re-check now` 착지 둘)을 읽어 겹침·잘림·깨진 배치 없음을 확인.

**발견(제품 수정 안 함, 보고).**

1. **빈 테두리 상자 34px.** 결정 문구가 있을 때 문구 절의 마지막 자식으로 내용 없는 `div.section.stack`(테두리 1px, 높이 34px)이 그려진다 — `ProposeWordingForm`(`crates/web/src/agreement.rs:476`)의 `FormDisclosureView`(`crates/web/src/form.rs:1605-1623`)가 `offered == false`여도 `div.section.stack > div.action-row`를 그린다. 기준선 `e2167a1c25`에서도 같은 컴포넌트가 문구 절 끝(`agreement.rs:535`)에 있었으므로 K2가 만든 것은 아니나, 이제 문구와 `Record your statement` 사이(1280 y 914.8–948.8, 변경 전 676.4–710.4)라 눈에 띈다. 12.26 후보 제안.
2. 위 "첫 화면 답"의 변경 뒤 opener 127px(보고만 — 오케스트레이터 판단).

**끝 상태.** compose `e2e`·`turso-e2e` 프로젝트는 실행마다 `down -v`(남은 컨테이너 `ideapot-32-pg186`뿐), `ls target` exit 2, 제품 코드·README 변경 없음, 커밋 없음, tickets.toml·epic Notes 손대지 않음.

### K3 개요 한 목록·순서·요약 (빌더 A, 2026-11-23)

**A8 preflight.** `RUST_LOG=debug`(cargo는 모두 `env -u RUST_LOG`), `RUST_BACKTRACE=1`, `RUSTFLAGS` 빈 값, `CARGO_TARGET_DIR=/mnt/build/cargo-magicpot` 상속, `IDEAPOT_*` 0개, `/mnt/build` 여유 174G(82%), 다른 cargo 프로세스 없음, `target/` 없음. HEAD = `baseline_revision` `e2167a1c25`(그대로). K1·K1b·K1 후속·K2·K2b 미커밋 변경은 건드리지 않았다(되돌림·재포맷 없음 — 작업 트리 `cargo fmt`는 바뀐 바이트 없이 지나감, 최종 `cargo fmt --check` exit 0). 로그 `/tmp/ideapot-125-k3/logs/`, 가드 백업 `/tmp/ideapot-125-k3/backup/`(`fixed.sha256`, K3가 바꾼 13파일).

**바꾼 파일.**

- `crates/application/src/services/attention/items.rs` — `Draft`에 `redo: bool`(문서: 보는 사람 자신의 기록이 현재 버전에서 더는 집계되지 않음, 표시 순서 전용, 와이어에 없음). `TopicRead::draft`가 `false`, `understanding_item`(`UNDERSTANDING_OUTDATED`)·`statement_item`(`STATEMENT_NOT_CURRENT`)만 `true`. 항목의 존재 조건·문장·링크·범주·중요도·키 무변경.
- `crates/application/src/services/attention/mod.rs` — `read_reflected`의 정렬 키 맨 앞에 `Reverse(redo)`: `(Reverse(redo), Reverse(importance), Reverse(since), key)`. 정렬은 모든 사안의 초안을 모은 뒤 한 번이라 홈(범위 없음)·개요/영향(범위 = 사안)이 같은 규칙. `dedup_by`(같은 키 인접)는 그대로 성립 — 키에 종류 태그가 들어가 같은 키는 같은 `redo`.
- `crates/application/src/services/workbench.rs` — `summarize`의 고정 세 줄(`Register evidence`·`Record a claim`·`Ask AI privately`) 삭제. 절 이름 여섯과 조건부 가정 검토 항목 그대로.
- `crates/application/tests/attention.rs` — 새 G6 `attention_puts_your_own_rechecks_first`(R: 정렬·표명 → 소유자 `Dissent`(10s, High) → 불변식 개정(20s: R의 C1·C4) → R의 Only-me 자료 개정(30s, C2 Normal) → 둘째 사안의 반박(40s, D2 High). 홈 순서 = {C1,C4} → D2(둘째 사안) → D3 → C2; 사안 범위 읽기 = 홈의 그 사안 항목 같은 키·같은 순서(4개); 모든 항목 `importance == importance_of(category)`; 반대 사례: R이 다시 확인·표명하면 D2 → D3 → C2(오래된 High가 새 Normal 위)).
- `crates/application/tests/workbench.rs` — 새 G7 `the_summary_has_no_fixed_actions`(빈 사안: 절 여섯·`Next actions` 비어 있음; Uncertainty 주장: 여전히 비어 있음; 양성 대조: 조건 있는 조건부 가정 → `Review conditional assumption: Pilot scales` 하나와 그 주장 id; 어느 절에도 고정 세 문장 없음).
- `crates/web/src/attention.rs` — `AttentionPart::NextStep` 삭제(부분은 `Home`·`List`·`Impact`), `next-step-mark-outcome` id 삭제. `AttentionSection`의 `skip_first` 삭제 → `#[props(default)] lead: bool`; `AttentionNoOther` 분기 삭제(목록이 비면 `AttentionNothing`/`ImpactNoActions` 한 번). `AttentionItems`에 `lead`(첫 항목만), `aria-label`은 늘 `Attention items`. `AttentionItem`에 `lead`: `li[data-next-step="true"]`, 첫 자식 `h3#next-step-heading.type-label` `Next step`(`NextStepHeading`), 링크 줄 뒤 마지막 자식 `p.type-meta` `OverviewGuidance`. 한 항목만 그리던 다음 한 걸음의 항목별 결과 줄 장치(`MarkState.keys`, `outcome_for`의 `shown`, `AttentionOutcome.shown`)는 쓰는 곳이 없어 삭제, `AttentionOutcome`은 모듈 안 컴포넌트로. 시험 이전(같은 강도): `the_item_reads_the_same_on_every_part`(다음 한 걸음 = `lead` 렌더: 같은 줄 + 마지막 안내 줄, `li` 머리 바이트 단언), `MarksHarness`(개요 목록 `lead: true` + 영향 부분), `the_outcome_shows_only_in_the_part_that_marked`(다음 한 걸음 대 목록 → 영향 대 목록), `a_mark_answered_after_the_overview_is_gone_settles_the_frame_state`(`List`·`#attention-mark-outcome`), `the_next_step_outcome_belongs_to_the_section_and_to_the_item_it_asked_for` → `the_next_steps_outcome_is_the_lists_whatever_item_is_first_now`(결과 줄은 항목이 아니라 목록의 것: 첫 항목이 바뀌어도 줄·포커스 그대로, 항목이 없어도 줄과 `Nothing needs your attention right now.`), 프레임 하네스 `OverviewScreen`은 `lead: true`.
- `crates/web/src/overview.rs` — `OverviewView`: `AttentionSection { part: List, lead: true }`(첫 요소) → 공식 보기 내용 → `div[hidden=official]` 요약 → `AreaStatus` → `IncomingExpertRequests`. `NextStep` 컴포넌트 삭제, 모듈 문서 갱신. 시험 하네스가 목록·서버 여섯 절을 받게 하고 새 G8 `the_overview_leads_with_one_ordered_list`(목록이 `data-reflected-cursor` 섹션의 첫 자식, `attention-list` 하나, `next-step` 섹션 없음, 목록 < 요약 < 영역 상태, 세 항목이 서버 순서 그대로(재정렬 없음)·각 한 번, `data-next-step`·`Next step` h3·안내 각 한 번이고 첫 항목 안, `No other actions.`·`No action is needed…` 없음, 요약의 `Next actions` = `What to do now is the list at the top of this page.`; 빈 목록: `Nothing needs your attention right now.` 한 번·표지 없음; 한 항목: 그것이 다음 한 걸음이고 목록 전부).
- `crates/web/src/context_summary.rs` — 빈 절 문장(D3b): 위치 규칙(`summarize`의 고정 순서, 문서 주석에 명시) 둘째 `Current judgments` → `SummaryJudgmentsEmpty`, 셋째 `Key evidence` → `SummaryEvidenceEmpty`, 그 밖 → `EmptyNone` 그대로; 마지막 `Next actions`가 비면 개요에서는 `EmptyState` `SummaryActionsAbove`, 다른 화면에서는 `p > a#summary-actions-link.link-control[href=/topic/{id}]` `SummaryActionsOnOverview`(사안 id는 기존 예외). `nothing_between` 규칙 그대로. 새 시험 모듈 G9 `empty_judgments_and_evidence_say_what_they_mean`(영어: 두 문장이 제 절 안, 다른 빈 절 `None yet` 한 번(양성 대조), 개요 = 위 목록 문장·링크 없음, 근거 화면 = 링크 바이트·위 목록 문장 없음, 항목 있는 절은 문장 없음; 한국어: 개요·근거 화면 모두 카탈로그 문장, 영어 값 없음 — 아포스트로피는 SSR이 `&#39;`로 씀).
- `crates/web/src/i18n.rs`·`i18n/en.rs`·`i18n/ko.rs` — **재사용(재번호 없음, 12.24 선례)**: `rg 'Msg::(NextStepNone|AttentionNoOther)'` 사용처 0 확인 뒤 93 `NextStepNone` → `SummaryActionsAbove`(`What to do now is the list at the top of this page.` / `지금 할 일은 이 페이지 맨 위 목록에 있습니다.`), 95 `AttentionNoOther` → `SummaryActionsOnOverview`(`See what to do now on the overview` / `개요에서 지금 할 일 보기`). **새** `// <12.25>` 2119 `SummaryJudgmentsEmpty`(`No claim is used as a judgment yet: a judgment is a claim that others are linked to with Depends on.` / `아직 판단으로 쓰이는 주장이 없습니다. 판단은 다른 주장이 '근거로 삼음'으로 연결한 주장입니다.`), 2120 `SummaryEvidenceEmpty`(`No claim is marked as a verified fact yet.` / `아직 검증된 사실로 표시된 주장이 없습니다.`). 문장은 Design Notes 표 그대로. 기존 영어 문장 변경 없음. **다음 빈 index 2121.**
- `crates/web/src/topic_screen_tests.rs` — 서버 요약 픽스처를 서버가 실제로 내는 모양으로(`e2_summary`의 `Next actions` = `Review conditional assumption: Claim 2`(주장 2), 빈 사안 픽스처 넷의 `Next actions` = 빈 절), 빈 사안 시험은 `Record a claim` 대신 위 목록 문장을 단언; 개요 시험 이전: `overview_orders_next_step_summary_attention_and_area_status` → `overview_orders_attention_summary_and_area_status`(목록 < 요약 < 영역 상태, `next-step` 없음), `next_step_takes_the_first_item_and_the_list_skips_it` → `the_first_item_of_the_one_list_is_the_next_step_and_is_not_repeated`, `next_step_with_one_item_leaves_no_other_actions` → `one_item_is_the_next_step_and_the_whole_list`, `next_step_with_no_items_says_so` → `no_items_say_so_once_and_mark_no_next_step`; 한국어 개요 시험에 D3b 한국어 문장(+ 영어 문장·`None yet` 부재).
- **소유 밖(오케스트레이터 승인, 2026-11-23):** `crates/web/src/impact_review.rs` 한 줄 — `AttentionSection`의 죽은 prop `skip_first: false,` 삭제(동작 무변경).

**계획과 다른 점·계획 밖 결정.**

1. **`skip_first`는 `false`로 두지 않고 삭제했다**(Design Notes는 `skip_first: false, lead: true`). 쓰는 곳이 모두 `false`가 되어 죽은 prop이라 지웠고, 그 결과가 위 `impact_review.rs` 한 줄이다. 가드 G8은 그래서 두 가지로 걸었다(아래 G8a·G8b).
2. **다음 한 걸음 표지 = 첫 `li` 안 `h3`**(새 CSS 없음, 기존 `type-label`). 제목 탐색으로 `Next step`에 닿는 길(예전 h2)을 목록의 h2 `Needs your attention` 아래 h3로 남겼다. `OverviewGuidance`는 예전처럼 항목(링크 포함) 뒤, 같은 `li`의 마지막 자식.
3. **표지 항목의 `Mark as read` 결과 줄은 목록의 `#attention-mark-outcome`**(예전 `#next-step-mark-outcome` 없음). 항목별 결과 줄 장치를 지웠으므로 라이브 읽기가 첫 항목을 바꿔도 줄은 목록에 남는다(새 시험이 굳힘).
4. 카탈로그는 재사용 쪽을 택해 새 index가 2119–2120 둘뿐이다(2121·2122 쓰지 않음).
5. `locale_ssr_tests.rs`는 바꾸지 않았다 — 한국어는 G9(요약 문장 넷)·`the_overview_attention_renders_korean`(`NextStepHeading`·`OverviewGuidance`, 그대로 통과)·한국어 개요 시험(D3b)이 덮는다. 이벤트·ledger·권한·wire·서버 함수·중요도·항목 존재 규칙 변경 없음, AD-8: 새 DOM은 고정 id·해시 키·사안 id 링크뿐.

**명령·종료 코드·시간(모두 `env -u RUST_LOG CARGO_TARGET_DIR=/mnt/build/cargo-magicpot`, 한 번에 cargo 하나, 최종 바이트 = `fixed.sha256`).**

| 명령 | 결과 | 시간 | 로그 |
|---|---|---|---|
| `cargo fmt --check` | exit 0(최종) | 2s | `fmt-check-1.log`, `fmt-check-final.log` |
| `cargo clippy -p ideapot-web --features server --all-targets -- -D warnings` | exit 0, 경고·오류 0 | 35s | `clippy-server-1.log` |
| `cargo clippy -p ideapot-application --all-targets -- -D warnings` | exit 0, 경고·오류 0 | 19s | `clippy-app-1.log` |
| `cargo clippy -p ideapot-web --features web --target wasm32-unknown-unknown -- -D warnings` | exit 0, 경고·오류 0 | 17s | `clippy-wasm-1.log` |
| `cargo xtask experience-check` | exit 0, `0 violations in 2396 scoped items` | 22s | `xp-1.log` |
| `cargo xtask experience-check --self-test` | exit 0, `19 rules each found at their planted line, negative fixtures clean` | 0s | `xp-self-1.log` |
| `cargo test -p ideapot-web --features server --lib -- overview attention context_summary topic_screen i18n locale_ssr` | exit 0, `184 passed; 0 failed; 1113 filtered out`; G8·G9·이전한 개요/표지 시험이 `running`·ok | 76s | `test-k3-final.log`(첫 실행 `test-k3-1.log`: G9 한국어 단언의 `&#39;` 1 실패 → 시험 고침) |
| `cargo test -p ideapot-web --features server --lib`(전체) | exit 0, `1297 passed; 0 failed`(K2 1295 + G8·G9) | 52s | `test-web-full-1.log` |
| `cargo test -p ideapot-application`(전체) | exit 0, 합계 `1316 passed; 0 failed`(G6·G7 포함) | 43s | `test-app-full.log` |
| `cargo test -p ideapot-application -- attention workbench`(계획 명령) | exit 0, 합계 11 passed | 22s | `test-app-named.log` |
| `cargo test -p ideapot-server --test attention_access --test artifact_attention_access --test client_relay_attention_access --test execution_freeze_access` | exit 0, 넷 각 `1 passed` | 59s | `test-server-attention.log` |
| `DATABASE_URL=postgres://postgres:postgres@127.0.0.1:55434/postgres cargo xtask conformance`(attention 읽기·요약이 conformance에 있음) | exit 0, `conformance: all 3 backends passed; normalized transcripts identical`(1 + 7 + 1 passed) | 449s | `conformance.log` |

**가드(하나씩 바꾸고 실패 관찰 → 백업 복원 → 마지막에 `sha256sum -c fixed.sha256` 13파일 모두 OK, `sha-final.log`).**

- **G6** 정렬 키에서 `Reverse(redo)` 두 줄 제거 → exit 101, `attention_puts_your_own_rechecks_first` 실패(`tests/attention.rs:2046`, 첫 두 항목이 {C1,C4}가 아님), 33 passed. `guard-G6.log`.
- **G7** 고정 세 줄 복원 → exit 101, `the_summary_has_no_fixed_actions` 실패(`tests/workbench.rs:753`), 59 passed. `guard-G7.log`.
- **G8a** 개요의 `lead: true` → `false`(표지 없음) → exit 101, 5 실패: `overview::tests::the_overview_leads_with_one_ordered_list`(:549), `topic_screen_tests::{one_item_is_the_next_step_and_the_whole_list(:1684), the_first_item_of_the_one_list_is_the_next_step_and_is_not_repeated(:1654), the_overview_in_korean_uses_catalog_sentences_only(:1745), the_overview_attention_renders_korean(:1624)}`. `guard-G8a.log`.
- **G8b**(예전 `skip_first: true`에 해당) `lead`일 때 첫 항목을 건너뜀 → exit 101, 7 실패: G8(:542, 첫 항목 키 0개), `attention::tests::{a_mark_answered_after_the_overview_is_gone_settles_the_frame_state, the_next_steps_outcome_is_the_lists_whatever_item_is_first_now}`(:3140, 첫 항목 버튼 없음), `topic_screen_tests::{one_item_is_the_next_step_and_the_whole_list, the_first_item_of_the_one_list_is_the_next_step_and_is_not_repeated, the_overview_links_attention_to_the_area_that_shows_the_record, the_overview_attention_renders_korean}`. `guard-G8b.log`.
- **G9** `empty_section_text`가 늘 `EmptyNone` → exit 101, `context_summary::tests::empty_judgments_and_evidence_say_what_they_mean`(:316), `topic_screen_tests::the_overview_in_korean_uses_catalog_sentences_only`(:1745). `guard-G9.log`.

최종 sha256(앞 12자): `attention/mod.rs` c0a59ea03848, `attention/items.rs` 687a5524818a, `workbench.rs`(application) b7583a4d4ef6, `tests/attention.rs` 59522ddcebd3, `tests/workbench.rs` 5814aa764bb7, `overview.rs` 7ec6c93ff0d0, `attention.rs`(web) 32fb8a503f7b, `context_summary.rs` 961033e68f81, `topic_screen_tests.rs` 9cfbd4867873, `impact_review.rs` 4fe0787cd370, `i18n.rs` 29b64e2a6bfb, `i18n/en.rs` 8e93d121f935, `i18n/ko.rs` 5defd8014100.

**K4(E·D)에게 — 바뀐 구조·선택자·문장·순서.**

- 개요 `section[data-area="overview"]`의 자식: `section.attention-list[data-component="attention-list"][aria-labelledby="attention-heading"]`(**첫 자식**, h2 `Needs your attention`) → (공식 보기면 `section[data-component="official-content"]`) → `div`(공식 보기면 `hidden`) > `section[data-component="context-summary"]` → `section[data-component="area-status"]` → 받은 전문가 요청. **`section[data-component="next-step"]`·`#next-step-heading`(h2)·`#next-step-mark-outcome` 없음.**
- 목록 안: 기존과 같이 소개·알림 줄·설정 줄·알림 설정 링크·일일 요약 → `ul.item-list[aria-label="Attention items"]` > `li.attention-item[data-item-key]`가 **모든 항목**(서버 순서). 첫 `li`만 `data-next-step="true"`이고 첫 자식 `h3#next-step-heading.type-label` `Next step`, 마지막 자식 `p.type-meta` `This is guidance, not an order: you can use every area and every action you are allowed without following it.` → `Mark all as read` → 결과 줄 `#attention-mark-outcome`(표지 항목의 `Mark as read` 결과도 여기). 항목 0이면 `Nothing needs your attention right now.` 한 번(표지·안내 없음). **없어진 문장:** `No action is needed from you right now.`, `No other actions.`.
- 요약 `Next actions` 절: 고정 `Register evidence`·`Record a claim`·`Ask AI privately` 없음. 조건부 가정 검토 항목이 있으면 그것, 없으면 개요 `What to do now is the list at the top of this page.`(`.empty-state__text`), 다른 화면(근거·이해·결정) `a#summary-actions-link.link-control` `See what to do now on the overview`(href `/topic/{id}`). 빈 `Current judgments` = `No claim is used as a judgment yet: a judgment is a claim that others are linked to with Depends on.`, 빈 `Key evidence` = `No claim is marked as a verified fact yet.`(둘 다 `.empty-state__text`; 다른 빈 절은 `None yet` 그대로).
- **순서 규칙(구현)**: 정렬 키 = (보는 사람 자신의 기록이 현재 버전에서 더는 집계되지 않는 항목 먼저 — 행동 문장 `Check your understanding again at Topic v…`(C1)·`State your position again at Topic v…`(C4)) → 중요도(`Important` 먼저) → `since` 최신 → 키. 홈의 여러 사안 목록에도 같다(다른 사안의 더 새 `Important`보다도 재확인이 위). 개요 = 홈의 그 사안 항목 같은 키·같은 순서, 영향 = 그중 `reaches_impact` 항목의 같은 순서 부분열(같은 사안 범위 읽기를 걸러 그림).
- 실제 브라우저에서 잴 것(K4 새 스펙 2·보고서): 1280×900 개요 첫 화면에서 `[data-component="attention-list"]` 위끝 = `main.screen` 내용 위끝(머리글 바로 아래), `li[data-next-step="true"]`가 목록의 첫 `li`이고 창 안(찾기 행동 0), `h3#next-step-heading` 위끝 < 그 `li`의 `.attention-item__label` 위끝, `[data-component="context-summary"]` 위끝 > 목록 아래끝. 변경 뒤 첫 항목의 행동 문장이 `Check your understanding again…` 또는 `State your position again…`.

**K4에게 — 이제 실패할(또는 뜻이 바뀐) e2e(확인: `rg`, 실행 안 함).**

- `support.ts:116` `nextStep`(= `section[data-component="next-step"]`)이 아무것도 잡지 않는다(21곳). 직접 쓰는 곳은 실패: `attention-surfaces.spec.ts:286·292·293·316·419·421·422(#next-step-mark-outcome)·430·477·492·547·556·626·627`, `epic-facilitation-depth.spec.ts:589`, `topic-screen.spec.ts:65`(h2 `Next step` → 이제 h3, 첫 `li` 안). `.or(attentionItems(page))`로 묶은 `attention-list.spec.ts:53`(`topicItems`)·`impact-review.spec.ts:632`(`attentionItem`)은 목록 갈래만 남아 통과할 수 있으나 뜻(다음 한 걸음 + 나머지)이 비었다 — 같은 강도로 옮길 것. 새 helper 후보: `li[data-next-step="true"]`(목록의 첫 `li`).
- `support.ts:710` `topic-overview` 주요 행동 `nextStep(page).getByRole("link")` → 목록 첫 항목의 링크로.
- `support.ts:959-979` `expectGateAttentionApplied`: 개요는 이제 목록 N(다음 한 걸음 1 + N−1 아님), `No action is needed…`·`No other actions.` 없음, 빈 목록 문장 `Nothing needs your attention right now.` 한 번. `support.ts:2536` `attentionParts`의 `section[data-component="next-step"]` 갈래는 빈 갈래가 된다.
- `topic-screen.spec.ts:62-73`: "list below shows only the rest"(`attentionItems(...).and(itemByKey(first))` 0개, `toHaveCount(1)`) → 이제 두 항목 다 목록 안; `core = [nextStep, contextSummary, attention, areaStatus]` 순서 → `[attention, contextSummary, areaStatus]`.
- `attention-surfaces.spec.ts:282-286`("the next step is the server's first item… the list the rest"): 서버 첫 항목 = 다음 한 걸음이라는 뜻은 그대로지만(`overview.items[0]` = 표지 `li`), 그 사안에서 관찰자에게 자기 재확인(C1/C4) 항목이 있으면 이제 그것이 첫 항목이다 — `reconsideration.item_key`가 첫째라는 기대는 S2 순서와 대조 필요(B4). 같은 스펙의 홈 순서 단언도 같은 이유로 확인. 또 `itemByKey(...).locator("p")).toHaveText(lines[key])`(:288)는 표지 항목이면 마지막 `p`(안내)가 하나 더 있다.
- `epic-facilitation-depth.spec.ts:589-591`: 첫 항목의 첫 `p`는 여전히 범주 줄(`h3`가 `p`가 아님)이지만 `nextStep(page)`가 비어 실패.
- 요약 고정 행동·`None yet`: e2e에서 `Register evidence`·`Ask AI privately`·`Next actions`·`None yet`을 단언하는 곳은 `rg`로 찾지 못했다(README·CONVENTIONS·docs는 K4 문서 몫: CONVENTIONS :403-433의 개요·`AttentionPart::NextStep`·요약 다음 행동 문장).

**끝 상태.** `ls target` → exit 2(없음). 커밋 안 함. tickets.toml·epic Notes·roadmap·EXPERIENCE·e2e·README·CONVENTIONS 손대지 않음, docker e2e·전체 게이트 실행 안 함(conformance만 계획대로). 새 `#[allow`·`serde_json::Value` 줄 0, golden `.hex` 변경 0, `crates/{domain,wire,server,adapters,kernel}`·`migrations` 변경 0, `crates/application`은 S2의 세 제품 파일과 시험 둘뿐.

### K4 1부 e2e 이전·새 스펙·보고서 (e2e 작업자 E, 2026-11-23, 미완 — K4 체크 안 함)

**바꾼 파일(e2e·README만, 제품 코드 변경 없음).** `e2e/support.ts`, `e2e/overview-decision-usability.spec.ts`(새), `e2e/experience-report.mjs`, `e2e/playwright.config.ts`(`testMatch` 맨 앞), `attention-surfaces.spec.ts`, `attention-list.spec.ts`, `topic-screen.spec.ts`, `impact-review.spec.ts`, `epic-facilitation-depth.spec.ts`, `expert-and-checks.spec.ts`(계획 밖: `attentionParts` 제거의 결과), `private-panel-usability.spec.ts`(1200×800 복귀), `README.md`(수치 줄 :1307 84/260 → 85/265, :1394 `existing` 82 → 84, 새 스펙 설명 한 줄 :1377, private-panel 설명의 "1200×900" → "1200×800" 한 구절; 산문 절은 문서 배치 몫 — `topic-screen` 설명 :1312 "leads with the next step … then what needs attention"도 문서 배치가 고칠 것).

**support.ts.** `nextStep` = `attentionItems(page).and('li:first-child[data-next-step="true"]')`(목록의 첫 항목일 때만 잡힘); 새 `nextStepGuidance`, `expectNextStep(page, key)`(첫 항목 키·목록 안 표지 하나·첫 자식 h3 `Next step`·마지막 자식 안내·안내 하나), `expectOverviewLeadsWithList`, `attentionKeys`, `itemLines`(항목의 `p`에서 안내 줄 제외 — 상태 줄이 마지막), `itemParts`, `redoAction`(`^(Check your understanding|State your position) again at Topic v\d+\.$`), `expectAttentionOrder(items)`(재확인 → Important → 최신 → 키, 계획 B4 확인), 요약 문장 상수 `summaryJudgmentsEmpty`·`summaryEvidenceEmpty`·`summaryActionsAbove`·`summaryActionsLink`, `headerBar`·`expectHeaderBar(page, views)`(막대 자식 순서 freshness → context-views → `#private-facilitator-toggle` → `#work-mode`, `Read again`·`Private questions`가 머리글에 하나씩 막대 안), `decisionBanner`·`wordingHeading`·`statementOpener`, `edgesAtScrollStart`(모든 조상 scrollTop을 더한 첫 화면 좌표), `reportLayout`·`LayoutMeasurement`(`layout-{measure}` attachment, UUID 거부, `[layout]` 콘솔 줄), `expectUnderstandingStep`(`recheckNow`에서 떼어 냄, 동작 같음). `attentionParts` 삭제(빈 갈래) → `itemByKey`·`attentionText`는 `attention(page)`. `expectGateAttentionApplied`: 개요 = 목록 N(다음 한 걸음 1 + N−1 아님), 첫 항목 `expectNextStep`, 빈 목록이면 표지 0 + `Nothing needs your attention right now.`, 옛 두 문장 0. `markRead`는 `itemLines(item).last()`. `support.ts:710` 개요 주요 행동은 새 `nextStep`으로 그대로 성립(무변경).

**스펙 이전(같은 강도).** `topic-screen:64-80` "목록이 나머지만" → `expectNextStep(first)` + 화면 키 순서 = `[first, second]` + 각 1개, `core = [목록, 요약, 영역 상태]` 위→아래; 추가: 요약 `Next actions` = `Review conditional assumption: …` 하나, 빈 `Current judgments`·`Key evidence` 문장(그 절에 `None yet` 없음), 고정 세 문장·`What to do now…` 없음. `attention-list`·`impact-review`의 `.or` 별칭 → `attentionItems`(한 목록 = 전부; 별칭 삭제), 개요 항목 줄은 `itemLines`. `epic-facilitation-depth:588` → 목록 1개·그것이 다음 한 걸음(`expectNextStep`)·첫 줄 범주. `expert-and-checks` `attentionParts` 세 곳 → `attention`(목록 정확히 1개를 스캔). `attention-surfaces`: 홈에 `expectAttentionOrder(homeList)` + 화면 키 = 읽기 키(여러 사안 순서, B4); 개요 = 홈의 그 사안 항목 같은 키·같은 순서, 첫 항목은 관찰자 자신의 재확인(`redoAction`)이고 이해 재확인이 reconsideration·dispute보다 앞, 그것이 다음 한 걸음; 시험 2의 "다음 한 걸음 자기 결과 줄"(K3가 없앤 장치) → 목록의 결과 줄 하나(`#attention-mark-outcome`, 페이지의 alert/status 하나)로, 실패·재전송·잃은 답·미확인 중 다른 항목 거절(`formUnconfirmedEdited`) 순서 그대로 같은 부분 안에서; 새 owner dispute(Important, 최신)는 재확인 바로 뒤이고 다음 한 걸음은 그대로(옛 "새 dissent가 다음 한 걸음" → S2 새 순서, B4(a)); 390 폭 바닥은 다음 한 걸음 + 목록의 reconsideration 항목, `linesInOrder`는 항목 자식 전부(표지·줄·링크·안내)가 위→아래.

**발견(B4(a), 제품 결함 아님).** 관찰자의 두 재확인(이해·표명)은 같은 변경 시각(`since`)이라 순서는 키(해시)가 정한다 — 첫 PG 실행에서 `attention-surfaces` 시험 1이 "첫 항목 = 이해 재확인"을 가정해 실패(`:290`, 받은 키는 표명 재확인), 시험 2·3은 그 픽스처의 키 운으로 통과. 규칙 자체(`expectAttentionOrder`)는 통과. 고침: 첫 항목 = 읽기의 첫 항목이고 `redoAction`, 이해 재확인 < reconsideration·dispute, 바닥 링크 이름은 첫 항목의 첫 링크. `topic-screen` 첫 실행: 내가 더한 "다른 절도 `None yet` 없음"이 틀린 가정(관찰자 요약에 빈 절 하나가 있음) → `None yet` 부재를 D3b 두 절로 한정(기존 단언 약화 아님 — 새 단언의 범위 수정). **두 고침 뒤 narrow 재실행 안 함**(예산 종료).

**새 스펙(시험 다섯, PG 2회 모두 `5 passed`).** 1 머리글 막대·변경 뒤 결정 영역(배너 첫 요소·문구·opener·요약 순서, `Up to date`·같은 `Topic v`·"Not current" 없음, 옛 `Statement recorded.` 사라짐, `#wording-review-status` = review needed(변경 전 양성 대조 `Every related member has stated on decision wording v2.`)·집계 `3 not stated`, 결정 요약의 D3b 두 문장·`#summary-actions-link`); 2 B(consultant)의 개요·홈·영향 같은 키·순서(영향 = `reachesImpact` 부분열 = 두 재확인), 재확인 둘이 맨 위·A의 옛 Important dissent가 셋째, 개요 첫 요소가 목록, 찾기 행동 0; 3 Agree: 선택 전 안내(`toHaveAccessibleDescription`)·링크, `expectAgreeBlocked`(POST 0, 읽기 장벽 — 계획의 `expect.poll` 상한 대신 기존 K2b helper), 링크 → 확인 폼 포커스 → 정렬 → Back → 같은 초안 → `Agree (v1)`; 4 라이브 갱신(CLI `RecordClaim`, 결정 영역 루트 `data-reflected-cursor` 변화 관찰)에서 폼 값 유지, 제출 요청을 `route`로 붙잡은 동안 같은 일(해제는 cursor 변화 뒤) → 기록된 이유 = 입력(요청 본문과 결정 읽기의 내 표명); 5 390×844·320×568 가로 넘침 0·머리글과 배너 바닥·결정 순서, 한국어(내비 `한국어로 보기`) 1280×900 넘침 0·바닥. 주장 기록은 사안 버전을 올리지 않으므로(`evolve_topic_access`) 붙잡힌 표명이 Conflict가 되지 않는다.

**보고 수치(PG, `/tmp/ideapot-125-k4/logs/pg-overview-decision-usability.spec.log`, 보고서 사본 `/tmp/ideapot-125-k4/reports/`).** `header-height` 결정 영역 1280×900 닫힘 **200.02**(▲, 목표 200) / 열림 150.42 / 390×844 460.02(창 높이 대비) / 320×568 544.8 / 한국어 1280×900 150.42; `decision-wording-top` 변경 전 278.02, 변경 뒤 516.39; `statement-opener-bottom` 변경 전 807.56(≤900), 변경 뒤 **1043.34**(▲, K2-M 발견 2와 같은 결); `decision-banner-top` 278.02; `decision-banner-offset`(패널 내용 위끝 기준) 0(첫 실행은 패널 테두리+padding 포함 25로 재서 기준을 고침); `overview-next-step-link-bottom` 722.8(항목 3); `task-find-next` 0(목표 0), `task-agree` 10(목표 10).

**`layout-` 보고서.** `experience-report.mjs`: 접두사 `layout-`, 항목 판별 `"measure" in entry`, 판정 `px > target` → over, 절 "## Layout measurements (report only)"(task 절 뒤, `| measure | px | target | viewport | context |`), JSON `layout`, 머리 문장 "…, task action counts and layout measurements are report only.", summary 줄 무변경. self-test: 빈 보고서 전체 바이트, within/over 네 행, 목표와 같은 값은 within, 이스케이프, budgets·tasks 0, 절 순서, mixed에 layout, UUID 세 곳 거부, reporter가 `layout-` body를 모으고 path-only를 무시.

**1200×800 복귀(DW :671).** `private-panel-usability` 시험 3: 1200×800에서 패널 폭 360·영역 옆·패널 아래끝 ≤ 800, `Ask privately`가 창 안이고 패널 상자 안(상대 위치). 이번 실행에서는 돌리지 못함.

**정적(모두 exit 0).** `npm --prefix e2e run check:helpers` `0 violations in 85 spec files`; `check:helpers:self-test` ok; `report:self-test` `self-test ok`; dummy env `--list --reporter=list` `Total: 265 tests in 85 files`, 새 스펙 이름 다섯(`logs/list1.log`); `tsc --noEmit …`(12.24 설정) 바꾼 9파일 exit 0(최종 바이트).

**narrow(`/tmp/ideapot-e2e-narrow.sh`, 하나씩, `/tmp/ideapot-125-k4/run-narrow.sh`, 요약 `logs/narrow-summary.txt`).** PG: `overview-decision-usability` 5 passed ×2, `attention-list` 3 passed, `attention-surfaces` 1 failed 2 passed(위 B4(a) — 고침, 재실행 안 함), `topic-screen` 1 failed 4 passed(위 — 고침, 재실행 안 함). 예산 종료로 배치를 멈춤: PG 미실행 `impact-review`, `epic-facilitation-depth`, `private-panel-usability`, `expert-and-checks`, `work-mode`, `assistance-panel`, `experience-gate`, `app-shell`, `/stale`, `/consensus`, 그리고 고친 둘의 재실행; Turso 전부 미실행. compose `e2e` 프로젝트 down, 남은 컨테이너 `ideapot-32-pg186`뿐, `ls target` exit 2, 커밋 없음.

### K4 검증 (e2e 작업자 E4, 2026-11-23)

**범위.** K4 1부 뒤 남은 narrow e2e를 PG·Turso에서 스펙 하나씩 돌렸다(`/tmp/ideapot-e2e-narrow.sh <pg|turso> "<spec>"`, 순차 실행기 `/tmp/ideapot-125-k4v/run.sh`, 로그 `/tmp/ideapot-125-k4v/logs/`, 요약 `logs/narrow-summary.txt`). 한 번에 compose 하나, 실행마다 그 프로젝트만 `down -v`. **e2e·제품·README 편집 없음**(모두 통과해 고칠 것이 없었다). K4 1부의 미검증 두 고침(`attention-surfaces` 첫 항목 = 읽기의 첫 재확인, `topic-screen` `None yet` 부재를 D3b 두 절로 한정)은 PG·Turso 모두 통과로 확인.

| 스펙 | PG | Turso |
|---|---|---|
| `attention-surfaces` | 3 passed | 1차 1 failed 2 passed → 단독 재실행 3 passed(**flaky**, 아래) |
| `topic-screen` | 5 passed | 5 passed |
| `impact-review` | 3 passed | 3 passed |
| `epic-facilitation-depth` | 3 passed | 3 passed |
| `private-panel-usability`(1200×800 시험 3 포함) | 5 passed | 5 passed |
| `expert-and-checks` | 4 passed | 4 passed |
| `overview-decision-usability` | 5 passed | 5 passed |
| `attention-list` | 3 passed | 3 passed |
| `work-mode` | 5 passed | — |
| `assistance-panel` | 4 passed | — |
| `experience-gate` | 6 passed | — |
| `app-shell` | 4 passed | — |
| `stale.spec`(정규식이 `ai-stale` 4개도 실행) | 7 passed(`ai-stale` 4 + `stale` 3) | — |
| `consensus.spec`(정규식이 `alignment-consensus` 4개도 실행) | 7 passed(`alignment-consensus` 4 + `consensus` 3) | — |
| `alignment-stance`·`invariant-impact`·`kf2-demo`·`withdrawal`(K2b 이전분) | — | 각 1 passed |

**Turso `attention-surfaces` 1차 실패(flaky, 12.25와 무관한 단언).** 시험 1 `:228` `await expect.poll(() => announced(observer)).toContain(\`New for you: ${categoryLabels[newest.category]} — ${newest.reason}\`)` — 기대 `New for you: Dissent and conditional premises — Official version 1 is under reconsideration after a recorded change.`, 받은 배열 `[]`, 15s 시간 초과(`logs/turso-attention-surfaces.log`). 같은 단언이 baseline `e2167a1c25`의 `:229`에 그대로 있고(이번 티켓이 바꾸지 않은 줄), 제품 쪽 `announce`·`#attention-announcement` 변경도 없다(diff 확인). 단독 재실행 3 passed(`logs/turso-attention-surfaces-202901.log`), PG 3 passed. [추정] `recordAnnouncements`는 이미 본 `#attention-announcement` 요소의 글이 바뀔 때만 적으므로, 그 요소가 알림 글을 이미 가진 채 새로 그려지면 기록이 빈다 — 기존 helper의 경합 후보, 12.25 범위 밖이라 고치지 않음.

**새 스펙 보고 수치(`[layout]`·`[task]`, PG·Turso 같은 값).** `header-height` 결정 영역 1280×900 닫힘 **200.02**(목표 200, over) / 열림 150.42 / 390×844 460.02(목표 창 높이 844) / 320×568 544.8(목표 568) / 한국어 1280×900 닫힘 150.42; `decision-wording-top` 변경 전 278.02, 변경 뒤 516.39; `statement-opener-bottom` 변경 전 807.56, 변경 뒤 **1043.34**(목표 900, over); `decision-banner-offset` 0(패널 내용 위끝 기준); `decision-banner-top` 278.02; `overview-next-step-link-bottom` 722.8(항목 3); `task-find-next` 0(목표 0); `task-agree` 10(목표 10). 두 over는 K4 1부·K2-M 발견과 같은 값(보고 전용).

**정적(모두 exit 0).** `npm --prefix e2e run check:helpers` `0 violations in 85 spec files`; `check:helpers:self-test` `self-test ok: R1-R8 …`; `report:self-test` `self-test ok`; dummy env `--list` `Total: 265 tests in 85 files`(새 스펙 줄 5); `tsc --noEmit …` 바뀐/새 e2e TS 18파일(`support.ts`, `playwright.config.ts`, 스펙 16) exit 0. README 수치 줄 `:1307`(85 spec files·265 tests) 맞음 — 손대지 않음.

**끝 상태.** compose `e2e`·`turso-e2e` 프로젝트 내려감(`docker compose ls -a` 비어 있음), 실행 중 컨테이너 `ideapot-32-pg186`뿐, `ls target` exit 2, 커밋 없음, tickets.toml·epic Notes 손대지 않음.

### K4 2부 문서·e2e 가드 (작업자 Build125C4, 2026-11-23)

**바꾼 파일(문서·이 계획만; 제품·e2e 최종 바이트 변경 없음 — 가드 변경은 모두 백업으로 복원해 sha256 확인).** 문서 편집을 모두 마친 뒤에 첫 e2e를 돌렸다(README·`docs/`가 이미지 컨텍스트라 한 번만 다시 빌드되게).

- `README.md`(K4 1부의 수치·새 스펙 줄은 그대로, 산문만): :1027-1041 attention 절 — 개요는 맨 위 한 순서 있는 목록, 첫 항목에 `Next step` 표지·안내, 따로 된 다음 한 걸음 칸 없음, 순서 규칙(자기 재확인 `Check your understanding again…`·`State your position again…` → `Important` → 최신 → 키, 개요 = 홈의 그 사안 항목 같은 순서, 영향 = 닿는 항목 같은 순서, 항목 존재·중요도 불변); :1326 `topic-screen.spec.ts` 설명(목록이 먼저, 첫 항목 `Next step`, 요약 `Next actions`·빈 절 문장); :1675-1694 새 문단(S-02 절) — 머리글 구조(메타 한 줄·제목·목적 줄임 없음·줄바꿈되는 도구 막대 하나), 패널이 내비를 접는 720–1391px에서 토글이 첫 줄, 1280×900 200px 목표는 보고만(`header-height`), 720px 미만은 머리글·토글 행이 페이지와 함께 스크롤, 개요 순서(목록 → `Current context` → `Areas`), 요약 `Next actions`가 고정 목록이 아님(`What to do now is the list at the top of this page.` / `See what to do now on the overview`), 빈 `Current judgments`·`Key evidence` 문장; :480-484 경험 보고서 문단에 `task-`·`layout-` 절 한 문장; :2324-2327(S-07) `Meaning still unclear`·`Alignment held` → `I don't understand this question`·`Not aligned yet`(+`CheckHeld` 문장), :2331 표 예시 `Alignment held at Topic v3`·`Cannot be confirmed with your access` → `Not aligned yet at Topic v3`·`Not shared with you`; :2421(S-08) 성공 문장이 버전을 넘으면 사라지고 자기 기록이 올린 버전에서는 남음, :2423-2430 새 문단 결정 영역 순서(S4), :2461-2473 새 문단 `Agree` 안내(설명·링크·`Agree` 선택 때만 막힘·`Dissent`/`Hold` 안 막힘·서버가 권위), :2485-2493 맥락 변경 = 배너 `Changed at Topic vN: re-check before you state` + `Re-check now`(단계 규칙) + `Review the impact`, 머리글 `Up to date`·같은 `Topic vN`, `Not current`는 읽기 실패에만.
- `CONVENTIONS.md`: :168-175 Experience gate에 `layout-` 첨부·"Layout measurements (report only)" 절·JSON `layout`; :186-190 byte-identical 규칙에 승인된 결정만 예외(12.25 S8 다섯 키, index 유지); :238-239 `#work-mode` = 머리글 도구 막대의 마지막 자식; :411-424 개요 = 한 목록(`AttentionSection` `part: List, lead: true`, 첫 `li[data-next-step]`·`Next step` h3·안내, 건너뛰기 없음), `AttentionPart::List` + `lead`, 결과 줄 `#attention-mark-outcome`; :436-445 새 규칙 attention 순서(`Draft.redo` — `UNDERSTANDING_OUTDATED`·`STATEMENT_NOT_CURRENT`만, 표시 순서 전용 내부 플래그, 와이어 `AttentionItemWire` 불변, 항목 존재·중요도 불변, web은 재정렬 안 함); :455-462 요약 빈 절 위치 규칙(`SummaryJudgmentsEmpty`·`SummaryEvidenceEmpty`·`EmptyNone`)과 `Next actions`(고정 행동 없음, `SummaryActionsAbove`/`#summary-actions-link`); :463-484 새 규칙 결정 영역 순서·배너·`Re-check now`(`recheck_step`)·"Not current"는 머리글 읽기 실패에만; :510-524 새 규칙 머리글 구조·높이 상한 없음(200px는 `layout-header-height` 보고)·720–1391.98 토글 행(grid만)·720px 미만 `.app-content` 스크롤(머리글이 페이지와 함께); :666-677 `Agree` 예고(`AgreeNeeds`, 설명·`UnderstandingStepLink`, `Agree` 선택 때만 `FormShell.blocked_reason`, 숨김·비활성 스타일 금지, 서버가 권위); :760-765 성공 문장이 버전을 넘으면 사라짐(`OnDemand.recorded_at`, `use_outcome_shown`, 자기 기록은 남음).
- `docs/demo-presentation.md`: :24 확인 문장이 다른 사람의 버전 이동 뒤 사라짐; :33(투어 2) 개요 = 맨 위 `Needs your attention`, 첫 항목 `Next step`; :36(투어 5) `Check your understanding`, `Propose a decision wording`, `Record your statement`(문구 바로 아래); :38(투어 7) 개요가 같은 순서; :48(1단계) 개요 목록; :53(6단계) `Check your understanding`, `I don't understand this question: …`; :54·:55 `Propose a decision wording`·`Record your statement`; :58(11단계, 제목 "show the change") 옛 `Not current — …` → 배너 머리·`Re-check now`·`Review the impact`, 머리글 `Up to date`; :59(12단계) `Re-check now`가 확인 폼을 바로 엶, `Record your statement`.
- `internal-use-1/session-guide.md`(영어 라벨 + 한국어 짝 규칙 그대로, 라벨은 `en.rs`·`ko.rs`에서 확인): A2 표 :31-32(개요 = 한 목록 첫 항목 `Next step`, 홈 같은 순서), :38(`Check your understanding → Check understanding`, `Record your stance → Record stance`), :39-42(`Propose a decision wording → Propose decision wording`(문구가 있으면 `Revise the wording`), `Record your statement → Your statement → Submit statement`; 새 줄 `Check your understanding at Topic vN`, 배너 머리·`Re-check now`, S8 용어 셋); S1 :65, S4 :75(`I don't understand this question: …`, `Not aligned yet at Topic vN`), S5 :77(열기/제출 라벨, `Agree` 안내·링크), S6 :79(배너·`Re-check now`·개요 재확인 먼저); B2 관찰 S1 :120, S6 :124(옛 `Not current — …` → 배너).
- `deferred-work.md` :695-718 새 절 「Deferred from: epic-experience-conformance 25 overview and decision usability (2026-11-23)」: 바뀐 것(S1–S9), 적용 경계 확장(`Draft.redo`, 와이어 불변), K2-M 발견, 시연 사안 머리글 224.81px, `layout-` 절, 1200×800 복귀(12.24 절 :670·:671 해소 표시는 새 절에만 적음), 서버 거절 문장 낱말 차이(위험 (6)), **12.26 후보 목록 (a)–(m)**(엔트리 아님).

**e2e 가드(PG, 새 스펙만 `/tmp/ideapot-125-k4b/run.sh pg <이름>` → `/tmp/ideapot-e2e-narrow.sh pg "overview-decision-usability.spec"`, 하나씩, 매번 이미지 다시 빌드 약 550–585초, `wasm-opt … SIGABRT`는 기존대로 출력되고 빌드 계속; 로그 `/tmp/ideapot-125-k4b/logs/guard-<G>.log`, 요약 `logs/summary.txt`).** 백업 `/tmp/ideapot-125-k4b/backup/`(9파일, `fixed.sha256` = 가드 전 sha256 — K1·K2·K3 Notes의 최종 값과 같음). 변경은 edit 도구로, 복원은 백업 `cp -p`, 매번 `sha256sum -c fixed.sha256` 9파일 OK(`logs/sha-after-<G>.log`). G3·G7·G9는 계획의 가드 목록이 단위 시험 가드만 요구해(새 스펙 실패를 요구하지 않음) e2e로 돌리지 않았다(K2·K3가 단위 가드를 관찰함).

| 가드 | 바꾼 것(임시) | 결과(기대한 실패 관찰) |
|---|---|---|
| G1 | `context_header.rs` 막대 안 `PanelToggle`을 옛 `div.action-row`로 감쌈 | exit=1, 2 failed: 시험 1 `:167` `expectHeaderBar`(막대 자식 `[freshness, context-views, null, work-mode]`), 시험 5 `:423` 같은 단언 |
| G1b | `tailwind.css` `.context-header__bar`의 `flex-wrap: wrap;` 삭제 | exit=1, 시험 5 `:425` `noHorizontalOverflow(headerBar)` "area content width" 319 > 316(390×844) |
| G2 | `topic_areas.rs` `DecisionArea`에서 `TopicAgreement`를 요약·근거 `div` 뒤로(요약 먼저) | exit=1, 2 failed: 시험 1 `:177`·시험 5 `:433` `expectDecisionOrder` "context-summary follows #record-statement-toggle" |
| G4 | `form.rs` `use_outcome_shown`이 `state.recorded`만 돌려줌(`!moved_on` 제거) | exit=1, 시험 1 `:204` `formOutcome(record-statement)` 기대 0·받음 1(변경 뒤 옛 `Statement recorded.`가 남음) |
| G5 | `agreement_forms.rs` `StatementForm`의 `agree_needs`를 늘 `None`(`.filter(|_| false)`) | exit=1, 시험 3 `:302` `toHaveAccessibleDescription` 기대 `Agree needs your aligned understanding check at Topic v7. Dissent and Hold do not.`·받음 "" |
| G6 | `attention/mod.rs` 정렬 키의 `Reverse(redo)` 두 줄 삭제 | exit=1, 시험 2 `:237` `expectAttentionOrder` — 받은 순서가 dissent(high) → 표명 재확인 → 이해 재확인 |
| G8 | `attention.rs` `AttentionItems`가 `lead`일 때 첫 항목을 건너뜀(`.skip(usize::from(lead))`, 옛 `skip_first: true`에 해당, K3 G8b 모양) | exit=1, 시험 2 `:244` `attentionKeys` 기대 3·받음 2 |
| G10 | `en.rs` `ContextChangeHeading`을 옛 `Not current — the topic context changed to Topic v{version}` | exit=1, 2 failed: 시험 1 `:188`·시험 5 `:433` 새 배너 머리 `toBeVisible` element(s) not found |
| G11 | `agreement_forms.rs` `StatementForm`에 시험용 `use_effect` — 라이브 알림이 `ChangeKind::Claim`이면(알림 cursor마다 한 번) `StatementEdit::Reason("")`(12.24 G9 방식) | exit=1, 시험 4 `:371` → `kept` `:362` Reason `toHaveValue` 기대 입력 문장·받음 "" |

모든 가드에서 실패는 기대한 시험만이고 나머지 시험은 통과했다(G1·G2·G10은 같은 단언을 쓰는 시험 5도 함께 실패 — 기대 밖 실패 아님). 기대한 시험을 실패시키지 못한 가드는 없다(발견 없음).

**복원 뒤 최종 실행(같은 트리, 한 번씩).** PG `overview-decision-usability.spec` exit=0 `5 passed (23.3s)`(558초, `logs/final-pg.log`); Turso exit=0 `5 passed (21.5s)`(472초, `logs/final-turso.log`). PG 보고 수치는 K4 검증과 같다: `header-height` 200.02(닫힘)/150.42(열림)/460.02(390×844)/544.8(320×568)/150.42(한국어), `decision-wording-top` 278.02 → 516.39, `statement-opener-bottom` 807.56 → **1043.34**, `decision-banner-offset` 0, `decision-banner-top` 278.02, `overview-next-step-link-bottom` 722.8, `task-find-next` 0, `task-agree` 10. 실행마다 그 compose 프로젝트만 `down -v`(narrow 스크립트), 끝에 `docker compose ls -a` 비어 있음·실행 중 컨테이너 `ideapot-32-pg186`뿐.

**정적(모든 실행 뒤, 로그 `/tmp/ideapot-125-k4b/logs/`).** `npm --prefix e2e run check:helpers` exit 0 `0 violations in 85 spec files`; `check:helpers:self-test` exit 0 `self-test ok: R1-R8 each fire on their planted line; …`; `report:self-test` exit 0 `self-test ok`; `env -u RUST_LOG CARGO_TARGET_DIR=/mnt/build/cargo-magicpot cargo fmt --check` exit 0(출력 0줄), 그 전후 `crates/web/src`·`i18n`·`application` attention·workbench·시험 파일 sha256 동일; 가드 대상 9파일 `sha256sum -c fixed.sha256` 모두 OK; `ls target` exit 2(없음).

**계획과 다른 점·계획 밖 결정.**

1. G1은 막대 `div`를 없애지 않고 `PanelToggle`만 옛 `div.action-row`로 감쌌다(막대 자식 순서 단언이 같은 자리에서 실패 — 시험 1·5).
2. G8은 `skip_first`가 K3에서 지워져 K3 G8b와 같은 "`lead`이면 첫 항목 건너뜀"으로 걸었다.
3. 과제 지시의 K2-M 수치("1043px, 첫 화면 밖 127px")는 출처가 둘이다 — 1043.34px는 새 스펙(첫 화면 밖 143px), 127px는 K2-M 진단 사안(1027.3px). deferred-work에는 둘을 출처와 함께 적었다.
4. 12.24 절의 :670·:671 줄은 고치지 않고 새 절에서 해소를 말했다(기존 절 무변경, 최소 diff).
5. 전체 게이트·전체 e2e는 실행하지 않았다(이 배치 범위 밖) — K4 받아들임의 "그다음에만 전체 게이트"는 오케스트레이터 몫으로 남는다.

**끝 상태.** 커밋 없음. tickets.toml·epic Notes·roadmap·EXPERIENCE 손대지 않음. 이 배치가 남긴 변경은 위 다섯 문서와 이 계획(K4 체크·이 절)뿐이다.

### Review-fix (작업자 Fix125Review, 2026-11-23)

리뷰(P1 없음)의 고칠 목록 1–9만 적용했다. 오케스트레이터가 승인한 문장 변경 밖의 S1–S9는 그대로다. 새 카탈로그 index 없음(다음 빈 번호 2121 그대로), 새 `#[allow]`·`serde_json::Value` 없음, golden `.hex`·wire 무변경, 커밋 없음.

1. **F1/A1 `SummaryJudgmentsEmpty`(2119).** 코드(`workbench.rs` `summarize`)의 판단은 `Depends on` 관계의 **출발** 주장(`relation.claim_id`, 다른 주장에 기대는 주장)이다. 영어 → `No claim is used as a judgment yet: a judgment is a claim that depends on other claims, linked with Depends on.`(한 문장), 한국어 → `아직 판단으로 쓰이는 주장이 없습니다. 판단은 '의존' 관계로 다른 주장에 기대는 주장입니다.`(화면 라벨 `RelationDependsOn`/`TypeDependsOn` = `의존`; 카탈로그는 다른 키를 끼워 넣는 선례가 없어 낱말을 인용함). 같이 고친 곳: `context_summary.rs`의 문서 주석("a claim others depend on" → 다른 주장에 기대는 주장)·시험 문장·한국어 이스케이프 주석, `e2e/support.ts` `summaryJudgmentsEmpty`, README :1690-1692. 이 계획의 Design Notes 카탈로그 표(:722)는 당시 결정 기록이라 고치지 않았다(이 절이 바뀐 문장).
2. **A2 배너 제목.** `DecisionChangeBanner`의 제목 `h3` → `h2`(`type-label` 그대로, id 없음). 시험 `screen_tests::a_context_change_leads_the_panel_with_its_reasons`가 이제 `<h2 class="type-label">Changed at Topic v3: re-check before you state</h2>` 전체 태그를 고정. 결정 화면 제목 순서(코드에서 확인): `h1` 사안 제목(머리글) → (변경 있으면) `h2` 배너 → (재논의 열림이면) `h3` `#decision-reconsideration-heading` → `h2` `#decision-wording` → `h3` Conditions·Uncertainty, `h4` Premises → `h3` 구성원 표 캡션 → `h3` `#next-steps-heading` → `h4` Officialization·문구 변경 → `h2` `#context-summary-heading` → `h3` 요약 절. 건너뜀 없음. 관찰(고치지 않음, 목록 밖): 변경 없이 재논의만 열려 있으면 `h1` 다음이 `h3`(재논의)이다 — 기준선부터 있던 것, deferred-work (q)의 제목 순서 사각지대에 해당.
3. **A3 `AgreeNeedsAlignment` 한국어.** `이견과 보류는 그렇지 않습니다.` → `이견과 보류에는 필요하지 않습니다.`(앞 문장 그대로). `agreement_forms` 시험의 한국어 문장 갱신(다른 문서에는 한국어 문장이 없음).
4. **A6/R2 죽은 CSS.** `rg`로 `class="next-step"`·`.next-step`을 그리는 곳 0 확인(남은 것은 `data-next-step`·`next-step-heading`·`next-steps-heading`뿐, CSS를 읽는 시험 `controls`·`attention`·`a11y_shell_keyflow`에도 `next-step` 없음) 뒤 `style/tailwind.css`의 `.next-step`·`.next-step p/h2` 규칙과 포커스 선택자 둘(`.next-step a:focus-visible`, `.next-step .feedback-message:focus`)을 지웠다. 대체 강조 없음(S3).
5. **F3 `topic_id`.** `StatementFormView`의 `#[props(default)] topic_id`를 필수 prop으로(빠지면 컴파일 오류). 제품 호출자 하나(`StatementForm`, `wire.topic_id`)는 그대로, 시험 하네스 `StatementHarness`에 `topic_id: TOPIC` 추가.
6. **F4/R1 새 시험** `agreement_forms::tests::an_agree_the_server_refuses_is_said_and_keeps_the_draft`: `agree_needs: None`에서 `FormModel<StatementSpec>`이 `Agree`·이유·`RelatedMembers`로 보낸 뒤 서버가 domain `AlignRequired` 문장(`Agreeing requires your aligned understanding check at Topic v3.`)으로 거절 → 상태 `Rejected`·필드 문제 없음·초안 그대로, 그린 폼의 `#record-statement-status`가 `role="alert"`이고 `Not committed: Agreeing requires your aligned understanding check at Topic v3. Your inputs are retained.`, 선택값 둘 `selected`·이유 `value` 유지, 안내 링크 없음·제출 버튼 막힘 없음. **가드**: 백업 `/tmp/ideapot-125-fix/backup/`(`fixed.sha256`: `agreement_forms.rs` 2d7ed779…, `form.rs` 0fe2ca69…), `FormShell`의 `status`를 `status.filter(|_| false)`로 → `cargo test … an_agree_the_server_refuses` exit 101, `:2676` 상태 줄 개수 단언 실패(`logs/guard-f4.log`) → `cp -p` 복원, `sha256sum -c` 둘 OK(`logs/sha-after-f4.log`). 주의: `cp -p`가 옛 mtime을 되살려 cargo가 다시 빌드하지 않아 첫 전체 실행이 가드 바이너리를 돌렸다(1 failed) — `touch` 뒤 다시 빌드해 통과(아래).
7. **F2/R3 `use_outcome_shown`.** 작은 올바른 고침이 없어 코드는 그대로 두고 deferred-work 12.25 절에 알려진 경계로 적었다: 대부분 영수증은 `Uuid`뿐이라 기록이 만든 버전을 모르고, `Landing`의 버전은 기록이 만들어진 버전(버전을 올리는 자기 기록에 쓰면 B5가 깨짐), 확인 순간의 머리글 버전은 자기 기록의 이동보다 앞선다 — 가르려면 화면이 없는 동안 프레임이 기록을 읽기에서 관찰해야 한다(프레임 단위). 가드 없음(코드 변경 없음).
8. **R4/R5 e2e 보고.** (a) `task-find-next` 행의 `context`에 `measured: "by construction; guarded by the viewport assertion"`과 주석(지키는 것은 위 두 `toBeInViewport`). (b) 390×844·320×568 머리글 행은 새 measure `header-height-narrow`, 목표 = 1280×900 목표 200px(`headerTarget`, context `target: "the 1280×900 header target"`) — 보고 전용 그대로이고 두 값(460.02·544.8)은 앞으로 `▲ over`로 보인다; `reportHeader`가 measure를 받음. README 새 스펙 설명에 `header-height-narrow`와 `task-find-next`가 구성상 0임을 적음; 보고서 self-test는 measure 이름에 무관해 바꾸지 않음. (c) `attention-surfaces` 시험 2: `first.read ? 0 : 1` 대신 알려진 상태 — 첫 항목이 앞서 영향 영역에서 표시한 이해 재확인이면 읽음, 아니면(표명 재확인, 표시한 적 없음) 읽지 않음: `expect(first.read).toBe(firstMarked)`, `data-read`, 상태 줄 `Read`/`Unread`, `Mark as read` 0/1(더 강함).
9. **deferred-work** 12.26 후보 (n) A4 결과 줄 포커스·스크롤, (o) A5 `Re-check now` 버튼 → 링크 검토, (p) A7 `·` 구분자, (q) 게이트 사각지대; (r)은 쉬워서 시험으로 구현해 목록에 넣지 않음: `crates/application/tests/attention.rs` `attention_puts_your_own_rechecks_first`에 같은 세계의 B(확인·표명 없음) 목록 — D3 있음, C1·C4 없음, 중요도 → 최신 → 키 순서, 중요도 불변.

**검증(최종 바이트, 모두 `env -u RUST_LOG CARGO_TARGET_DIR=/mnt/build/cargo-magicpot`, cargo 하나씩, 로그 `/tmp/ideapot-125-fix/logs/`).** `cargo fmt --check` exit 0(출력 0줄); `cargo clippy -p ideapot-web --features server --all-targets -- -D warnings` exit 0; `cargo clippy -p ideapot-application --all-targets -- -D warnings` exit 0; `cargo clippy -p ideapot-web --features web --target wasm32-unknown-unknown -- -D warnings` exit 0; `cargo xtask experience-check` `0 violations in 2396 scoped items`; `--self-test` `19 rules each found at their planted line, negative fixtures clean`; `cargo test -p ideapot-web --features server --lib` `1298 passed; 0 failed`; `cargo test -p ideapot-application --test attention` `34 passed`; `npm --prefix e2e run check:helpers` `0 violations in 85 spec files`, `check:helpers:self-test` ok, `report:self-test` `self-test ok`; `tsc --noEmit …`(12.24 설정) `support.ts`·`overview-decision-usability.spec.ts`·`attention-surfaces.spec.ts` exit 0; 더미 환경 `npx playwright test --list` `Total: 265 tests in 85 files`(새 스펙 5줄); `ls target` exit 2. docker·e2e 실행 없음(다음 게이트 몫).

### Gate fix (작업자 Fix125Report, 2026-11-24)

전체 게이트(증거 `/tmp/ideapot-125-gate/`)가 찾은 e2e 결함 둘. 제품 코드·cargo 변경 없음, 커밋 없음. 버리는 재생·측정 스크립트는 저장소 밖(`/tmp/ideapot-125-fix-replay/`, `/tmp/ideapot-125-measure/`)에만 두었다.

1. **보고서 접두사 충돌(실제 결함, 두 백엔드).** 12.25의 보고서 접두사 `layout-`이 `progress-tracer.spec.ts`의 기존 첨부 `layout-{window}`(`{ window, before, during }`, :172·:210)와 `layout-{window}-after`(askLayout 읽기 하나, :185)에도 맞아, 둘이 budget 가지로 떨어져 `entry.measured`가 undefined → `experience-report.mjs:84` TypeError로 `onEnd`가 깨졌다(전체 실행이 모두 통과해도 exit 1). **첨부 이름 목록**(`e2e/*.ts`·`experience-report.mjs`의 모든 `attach(`; `attachments.push`는 없음): `budget-{screen}`(support.ts:816), `same-named-{screen}`(:949), `task-{task}`(:2011), 12.25의 `layout-{measure}`(:2024), progress-tracer의 `layout-{window}`·`layout-{window}-after`, Playwright 자체의 `screenshot`·`trace`·`video`·`error-context`. **고침:** 12.25 접두사를 `screen-measure-`로 바꿨다(어느 첨부 이름도 이것으로 시작하지 않음) — `support.ts` `reportLayout`(콘솔 줄도 `[screen-measure]`, progress-tracer의 `[layout]` 줄과 구별), 스펙 머리 주석, README :481·:1391, CONVENTIONS Experience gate(:171-180)·머리글 규칙(:522), deferred-work 12.25 절, 이 계획 Design Notes(:740·:742)·Code Map plan-only. progress-tracer 첨부는 그대로다. 날짜 있는 기록(:66 frozen 사용자 결정, K4·Plan Change Log 등)은 당시 기록이라 두었고 이 절이 이름을 바꾼다. `experience-report.mjs`는 `KINDS` 하나(접두사, 절, 그 종류만 가진 키, 오류가 말하는 모양, 모양 검사)로 접두사와 판별을 묶었다: `onTestEnd`는 알려진 접두사의 본문이 그 종류의 모양이 아니면(JSON 아님 포함) `Experience report: attachment "<이름>" is not a <접두사>… entry; expected <모양>`을 던지고(Playwright reporter 오류 → 실행 실패), `renderReport`는 어느 모양에도 맞지 않는 항목을 키 목록과 알려진 모양 넷을 말하는 오류로 거부한다(구멍 난 행·TypeError 없음). self-test 추가: 접두사끼리 서로의 접두가 아님; progress-tracer 첨부 셋(`layout-1280x900`, `layout-1280x900-after`, `layout-ko-320x568-wide`)과 옛 `layout-header-height`를 어느 절도 모으지 않음(충돌 회귀); 그 모양들·`{ window, before: {}, during: {} }`·`null`·두 종류 키를 가진 항목을 `renderReport`에 직접 주면 TypeError가 아닌 이름 있는 오류; 알려진 접두사 아래 틀린 본문 여덟(다른 모양, 문자열 `px`, JSON 아님, metric 빠짐, `contexts` 없음, `actions` 없음 등)이 첨부 이름과 기대 모양을 정확히 말하는 오류.
   - 오프라인 재생(`/tmp/ideapot-125-fix-replay/replay.mjs`): 게이트의 콘솔 줄 60개 전부(`pg-layout-console-lines.txt` 24, `pg-other-report-console-lines.txt` 36)를 본문으로 되살려(새 스펙 줄은 `screen-measure-{measure}`, progress-tracer 줄은 실제 이름 `layout-{window}`·`layout-{window}-after`) 줄마다 `onTestEnd` 한 번 → `onEnd`: 첨부 60(`screen-measure-` 12, `layout-` 12, `budget-` 30, `task-` 6), 모은 항목 48, 예외 없음, JSON `budgets` 30·`tasks` 6·`layout` 12, Markdown "Layout measurements" 12행·"Task action counts" 6행; 옛 재현 `renderReport([{window:"1280x900",before:{},during:{}}])`는 `Experience report: an entry with the keys window, before, during has none of the report's shapes: …`.
   - 실제 실행(좁은 스크립트, 스펙 하나씩): PG `progress-tracer.spec` 4 passed, exit 0, `[experience-report] 0 screens measured…` 줄, reporter 오류 없음, `e2e/test-results/experience-report.md` 작성(Layout 0행 — progress-tracer 첨부는 모이지 않음); PG `overview-decision-usability.spec` 세 번 연속 각 5 passed(22.9s·22.9s·23.0s), exit 0, reporter 오류 없음, 보고서 Layout 12행(`header-height` 200.02 ▲ over … 한국어 `header-height` 150.42)·Task 2행(`find-next` 0, `agree` 10); Turso `progress-tracer.spec` 4 passed(51.8s), Turso `overview-decision-usability.spec` 5 passed(21.3s), 둘 다 exit 0·reporter 오류 없음·보고서 작성(각각 Layout 0행, Layout 12행·Task 2행).
2. **`overview-decision-usability.spec.ts:221`의 홈 읽기 60초 초과(PG 전체 실행 한 번) — 시험 쪽 경쟁이 아니라 제품 지연(STOP, 시험 변경 없음).** 시험 쪽 검토: `attentionRead(b, null, …)`는 `openHome`의 `page.goto` 전에 `waitForResponse`를 건다(응답이 등록 전에 올 수 없음); 새 문서 적재라 앞선 읽기나 실시간 갱신이 만족시킬 수 없다(앞 문서의 읽기 응답이 이동 뒤 도착해도 본문을 읽을 수 없어 술어가 거름 — 측정에서 관찰); 고정 지연·한 번만 거는 `route` 없음; 술어(범위 null·ok·`ready`·이 사안 키 모두)는 개요와 같은 `read_topic` 계산이라 맞다. **측정:** (a) 한 PG 스택에서 새 스펙을 `--repeat-each 30`(150 시험 모두 통과)으로 돌린 앱 요청 로그의 `read_attention_reflected` 서버 시간 — 홈 방문마다 두 개(같은 시간)이고 반복마다(tracer_consultant 사안 +5) 늘어 0.24s(약 20) → 1.2s(약 55) → 5.7s(약 100) → 12.65s(150), 사건은 2,621개뿐; 시험 2는 5.1s → 22.2s, 홈 읽기가 없는 시험 1은 4.1s → 약 9s. (b) 가벼운 사안 200개 시드에서 홈 읽기 2.7–2.9s; 방문마다 첫 읽기(`minimum` 없음)를 약 0.35s 뒤 실시간 연결의 첫 알림이 `minimum` 있는 두 번째 읽기로 다시 시작시키고(버려진 첫 읽기도 서버는 끝까지 계산 — (a)의 쌍), 다른 사안이 1.5초마다 바뀌면 그때마다 다시 시작한다. (c) PG `workbench_snapshot` 질의는 `events` 전체를 훑는다(EXPLAIN: `events_pkey` Index Scan + Filter, `ArtifactLinkedToTopic` 부분질의 Seq Scan; 사건 1.6k에서 0.67ms, 10만 개를 더하면 31ms). **원인:** 홈 attention 읽기 `AttentionService::read_reflected`(scope 없음, `crates/application/src/services/attention/mod.rs:268-306`)가 보는 이의 모든 사안을 차례로(:295) 사안마다 전체 스냅숏(:414 `member_snapshot` → PG `crates/adapters/src/pg/topic_store.rs:1863-1879` `workbench_snapshot`)으로 읽어 서버 시간이 사안 수와 데이터에 따라 초선형으로 늘고, 홈을 열 때마다 클라이언트가 그 읽기를 두 번 시킨다(`crates/web/src/attention.rs:994-1011` `use_home_attention`이 `use_minimum(None, ATTENTION_KINDS)`(:997, `crates/web/src/live_updates.rs:52-74`)를 따라 실시간 연결의 첫 알림에 다시 시작). 전체 실행 #199의 tracer_consultant는 앞선 스펙들의 풍부한 사안 다수에 들어 있어 PG에서 이 읽기가 60초 안에 끝나지 않았다(같은 시험이 Turso 전체 11.3s, 단독 5.2s). 홈 목록 단언을 바꾸거나 시간을 늘리는 것은 약화라 하지 않았다. 판단(오케스트레이터): 13.13(e2e 타임아웃 조사)이나 별도 엔트리 후보 — 홈 attention 읽기의 사안별 스냅숏 비용(병렬화·`events` 인덱스·사안별 범위 질의)과 홈 첫 읽기의 중복 시작.

**검증(Gate fix).** `npm --prefix e2e run check:helpers` `0 violations in 85 spec files`; `check:helpers:self-test` `self-test ok: R1-R8 …`; `report:self-test` `self-test ok`; `tsc --noEmit … --strict … support.ts overview-decision-usability.spec.ts` exit 0; 더미 환경 `npx playwright test --list` `Total: 265 tests in 85 files`(그 뒤 root 소유 `e2e/test-results`에 보고서를 쓰지 못한 EACCES는 이 환경의 권한 문제); `ls target` 실패(없음); compose는 매번 그 프로젝트만 `down -v`.

## Plan Change Log

- 2026-11-23 (계획 작성): `tickets.py find 12.25`의 `plan` 경로(`story-untitled-25-plan.md`) 대신 오케스트레이터 지시의 `story-overview-decision-usability-plan.md`로 썼다. `ticket: '25'`, 상태 `draft`, STOP S1–S9 미결. 계획 작성은 빌드·시험·docker·e2e를 실행하지 않았다.
- 2026-11-23 (사용자 결정): 계획 STOP S1–S9를 모두 권장 기본값으로 확정했다 — S1 범위 분할(나머지는 12.26 후보), S2 application 두 곳 경계 확장 승인(attention 정렬 단계, `summarize` 고정 세 줄 삭제), S3 개요 맨 위 한 목록(EXPERIENCE :93-94 개정), S4 결정 영역 순서(EXPERIENCE :97 결정 영역만 개정), S5 머리글 목표 200px 보고·240px 초과 빌드 STOP, S6 `Up to date` 유지·배너 문구 변경·`Re-check now`·옛 성공 문장 사라짐, S7 늘 보이는 `Agree` 안내 + 확인 폼 링크 + `Agree`만 막는 `blocked_reason`, S8 다섯 문장 변경, S9 새 스펙 다섯 시험·`layout-` 보고. 결정을 frozen 블록 "사용자 결정"에 적고 고르지 않은 대안을 지웠으며 Open Questions를 없앴다. EXPERIENCE 개정 문안을 Design Notes에 넣었다. 상태 `ready-for-dev`.

## Review Triage Log

리뷰 결과가 기록된 곳: 로드맵 12.25 행(세 렌즈 리뷰의 요약), Implementation Notes `### Review-fix`(작업자 Fix125Review, 2026-11-23; 고칠 목록 1–9, 발견을 F·A·R 번호로 부름), deferred-work 12.25 절(후보 (n)(o)(p)(q)와 "알려진 경계"가 각 발견의 출처를 "리뷰 A4"·"리뷰 A5"·"리뷰 A7"·"UX 리뷰가 찾은 게이트 사각지대"·"리뷰 F2/R3"로 적음)이다. 아홉 번호는 리뷰 항목 아홉이고 아홉 건의 수정이 아니다(처분은 줄마다 "수정함", "코드 불변·알려진 제한으로 기록", "엔트리 N으로 이월", "시험 추가"로 적었다). 이 계획의 frontmatter는 `review: ''`, `review_source: ''`, `lenses_ran: []`, `review_loop_iteration: 0`이다 [frontmatter 줄 11–14].

### 2026-11-23 — Review pass
- verdicts: 세 렌즈, P1 없음, P2 4건·P3 일부 수정, 나머지는 12.26 후보 [로드맵 `roadmap-epic12-experience-conformance-2026-11-16.md` 12.25 행]. 발견별 출처로 기록된 것은 "리뷰"(A4·A5·A7·F2/R3)와 "UX 리뷰"(게이트 사각지대) 둘이다 [deferred-work 12.25 절 (n)(o)(p)(q)와 "알려진 경계"]. 세 렌즈 각각의 이름·모델, 렌즈별 발견 수, P3 총수, 어느 넷이 P2인지, F1·A1·A2·A3·A6·F3·F4·R1·R2·R4·R5가 어느 렌즈 몫인지는 `기록 없음`.
- F1/A1 `SummaryJudgmentsEmpty`(2119) 문장이 코드의 "판단"(`Depends on` 관계의 출발 주장)과 반대로 읽힘: patch. 영어·한국어 문장, `context_summary.rs` 주석·시험, `e2e/support.ts` `summaryJudgmentsEmpty`, README를 함께 고침 [Implementation Notes `### Review-fix` 1].
- A2 배너 제목 `h3`가 `h1` 바로 뒤에서 제목 수준을 건너뜀: patch. `DecisionChangeBanner` 제목을 `h2`로, 시험이 `<h2 class="type-label">…</h2>`을 고정. 같이 관찰한 "변경 없이 재논의만 열려 있으면 `h1` 다음이 `h3`"는 기준선부터 있던 것이라 고치지 않고 deferred-work (q)에 둠 [`### Review-fix` 2].
- A3 `AgreeNeedsAlignment` 한국어 `이견과 보류는 그렇지 않습니다.`: patch. `이견과 보류에는 필요하지 않습니다.`로, `agreement_forms` 시험 문장 갱신 [`### Review-fix` 3].
- A6/R2 쓰이지 않는 `.next-step` CSS: patch. `class="next-step"`·`.next-step`을 그리는 곳 0을 `rg`로 확인한 뒤 규칙과 포커스 선택자 둘 삭제 [`### Review-fix` 4].
- F3 `StatementFormView`의 `topic_id`가 `#[props(default)]`: patch. 필수 prop으로, 시험 하네스에 `topic_id: TOPIC` 추가 [`### Review-fix` 5].
- F4/R1 서버가 `Agree`를 거절하는 경로의 화면 시험 부재: patch(새 시험). `agreement_forms::tests::an_agree_the_server_refuses_is_said_and_keeps_the_draft`와 가드 한 건 [`### Review-fix` 6].
- F2/R3(deferred-work의 출처 표기 "리뷰 F2/R3") `form::use_outcome_shown`이 화면이 떠나 있는 동안 확인된 기록에서 옛 성공 문장을 남길 수 있음: 실제 한계로 받아들임, 고치지 않고 코드 불변, 알려진 경계로 deferred-work 12.25 절에 기록. 이유: 작은 올바른 고침이 없고 가르려면 프레임 단위 변경이 필요함. 가드 없음 [`### Review-fix` 7; deferred-work 12.25 절 "알려진 경계(리뷰 F2/R3, 고치지 않음)"].
- R4/R5 e2e 보고: patch. (a) `task-find-next`의 `context`에 구성상 0임을 적음, (b) 390×844·320×568 머리글 행을 `header-height-narrow`(목표 200px)로 분리해 보고 전용 `▲ over`로 보이게 함, (c) `attention-surfaces` 시험 2의 읽음 단언을 알려진 상태로 강화 [`### Review-fix` 8].
- A4(출처 "리뷰 A4") 개요 첫 항목 `Mark as read` 뒤 결과 줄이 포커스를 받아 목록 끝으로 스크롤됨: 엔트리 12.31(`tickets.toml` id 31)로 이월(후보 (n)) [`### Review-fix` 9; deferred-work 12.25 절 (n)과 "12.25 이월 후보의 소유권 결정"].
- A5(출처 "리뷰 A5") 이해 단계로 가는 `Re-check now`가 `<button>`: 엔트리 12.27(id 27)로 이월(후보 (o)) [`### Review-fix` 9; deferred-work (o)와 소유권 결정].
- A7(출처 "리뷰 A7") 메타 줄 `·` 구분자가 CSS뿐이라 보조 기술에 경계가 없음: 엔트리 12.29(id 29)로 이월(후보 (p)) [`### Review-fix` 9; deferred-work (p)와 소유권 결정].
- UX 리뷰가 찾은 게이트 사각지대(720–1391px Tab 대 시각 순서, 720px 미만 포커스 가림, 제목 수준 순서, 라이브 영역 낭독, 한국어 문장의 뜻): 엔트리 12.32(id 32)로 이월(후보 (q)) [`### Review-fix` 9; deferred-work (q)와 소유권 결정].
- (r) `attention_puts_your_own_rechecks_first`에 같은 세계의 구성원 B 목록(확인·표명 없음)이 없음: 쉬워서 시험으로 구현했고 후보 목록에 넣지 않음(시험 추가) [`### Review-fix` 9].
- 리뷰 밖에서 나온 이월 후보 (g,h)(K1-M 발견)는 엔트리 12.26(id 26), (j,m)은 12.30, (d,i)는 12.31, (a,e)는 12.27, (b)는 12.28, (c,l)은 12.29, (f)는 12.32로 갔고 (k)는 13.13 몫이다 [deferred-work "12.25 이월 후보의 소유권 결정"; `tickets.toml` id 26–32].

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

**새 스펙 `e2e/overview-decision-usability.spec.ts`(시험 다섯, 영어, 1280×900 기본).** 시드: `seedTopicAccounts`로 사안 하나·소유자·구성원 둘(구성원 계정의 홈에는 이 사안뿐), 핵심 질문 하나, 결정 문구 v1, 구성원 A `Dissent`, 구성원 B `Hold`, B의 이해 확인 정렬. 변경: 소유자가 CLI로 자료 새 버전(`stale.spec.ts:165-169` 흐름의 CLI판). 1 `the header is one bar and the decision area leads with the change, the wording and the statement` — 머리글 높이(패널 닫힘·열림), 막대 안 네 묶음, 변경 뒤 결정 영역 첫 요소 = 배너, 배너·문구·표명 opener·요약의 DOM 순서와 y, 머리글 `Up to date`·"Not current" 없음, 옛 `Statement recorded.` 없음, `#wording-review-status`가 "Every related member has stated"가 아님과 집계 "not stated" 공존 없음; `screen-measure-` 보고. 2 `after a change the same list leads the overview, the home and the impact area with the re-check first` — 세 화면 `li[data-item-key]` 순서 대조(S3 해석), 첫 항목 = 재확인, 개요에서 첫 항목 찾기 행동 수 0·창 안; `task-find-next` 보고. 3 `Agree says what it needs before submit and one link leads to the check` — 붙잡지 않는 POST 수 세기(`page.on("request")` 카운터 + `expect.poll` 상한), 이유 보임·`toHaveAccessibleDescription`, 링크 → 폼 열림·포커스, 확인, 돌아와 제출 → `Agree (v1)`; `countedActions`로 `task-agree` 보고(목표 10). 4 `a live update keeps the typed reason, also while the statement is being sent` — 입력 → CLI `RecordClaim` → `data-reflected-cursor` 변화 기다림 → 값 그대로; 제출 요청을 `route`로 붙잡고(해제는 cursor 변화 관찰 뒤 — 고정 지연 없음) 같은 일 → 해제 → 기록된 이유 = 입력. 5 `the header and the decision area hold at 390×844, 320×568 and in Korean` — 가로 넘침 0(`scrollWidth ≤ clientWidth`), 경험 바닥 helper(F1–F5)로 머리글 컨트롤, 한국어 SSR 쿠키로 높이 보고(문장은 단언하지 않음 — 한국어는 SSR 시험 몫). 모든 구조 선택자·이동은 support helper(`headerBar`, `decisionOrder`, `attentionKeys`, `recheckAction`, `agreeNeeds` plan-only).

**측정(보고만, S9).** 행동 = 페이지에 대한 사용자 입력 한 번(click·fill·check·selectOption·press; 스크롤은 세지 않음), 12.24와 같은 `countedActions`. "지금 할 일 찾기" 시작 = 사안 첫 열기(개요, 기본 로드), 끝 = 첫 항목과 그 링크가 창 안. "Agree 경로" 시작 = 결정 영역, 표명 폼 닫힘, 내 이해 `Held`; 끝 = `Agree` 기록. 위치 = `boundingBox()`의 창 좌표 y(위·아래), 높이 = 머리글 상자 높이. attachment `screen-measure-…` 본문 `{ measure, px, target, viewport, context }`(UUID·제목 없음); `experience-report.mjs`가 접두사 `screen-measure-`(다른 첨부 이름이 시작하지 않는 접두사 — `progress-tracer.spec.ts`의 `layout-…` 첨부는 보고서 것이 아님)를 모아 "## Layout measurements (report only)" 표(measure | px | target | viewport | context, within/over)와 JSON `layout`을 쓰고 self-test에 행·UUID 거부를 더한다. 목표: 머리글 ≤ 200px, 결정 문구 머리 y < 900·`Record your statement` 아래끝 ≤ 900(변경 없는 상태), 배너 위 = 결정 영역 위, 찾기 0, Agree ≤ 10.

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
- plan-only: `.context-header__meta`, `.context-header__bar`, `DecisionChangeBanner`, `#decision-recheck`, `AgreeNeeds`, `OnDemand.recorded_at`, `Draft.redo`, `AttentionSection.lead`, `Msg::{RecheckAction, AgreeNeedsAlignment, AgreeCheckLink, AgreeNeedsKeyQuestion, SummaryJudgmentsEmpty, SummaryEvidenceEmpty, SummaryActionsAbove, SummaryActionsOnOverview}`, `e2e/overview-decision-usability.spec.ts`, support `headerBar`·`decisionOrder`·`attentionKeys`·`recheckAction`·`agreeNeeds`, attachment `screen-measure-…`.

## Auto Run Result

이 절은 이 계획의 Implementation Notes·Design Notes·STOP 항목, 에픽 Notes, 로드맵 12.25 행, deferred-work 12.25 절, 커밋 `5f674b5`·`7b79782`의 메시지와 `--stat`에 있는 사실만 옮긴 것이다. 출처는 각 항목 끝 대괄호이고, 기록이 없는 곳은 `기록 없음`이라고 적었다.

**Summary.**
- 맥락 머리글을 메타 한 줄(영역 · `Purpose v{p} · Topic v{t}`), 제목, 목적(줄임 없음), 줄바꿈되는 도구 막대 하나로 줄이고 머리글 padding·margin을 한 단계 줄였다. 패널이 열려 내비가 접히는 720–1391.98px에서는 내비 토글이 머리글 첫 줄과 같은 행에 서고, 720px 미만에서는 `.app-content`가 스크롤 상자가 되어 머리글이 페이지와 함께 스크롤된다 [Implementation Notes K1, K1 후속(B2)].
- 개요는 맨 위 `Needs your attention` 목록 하나가 첫 요소이고 첫 항목에 `Next step` 표지(`h3`)와 안내 문장이 있다. 따로 된 `next-step` 섹션과 `No other actions.`·`No action is needed from you right now.`는 없어졌다 [K3].
- application 두 곳(S2): attention 정렬 키 맨 앞에 내부 플래그 `Draft.redo`(`Reverse(redo)`, `UNDERSTANDING_OUTDATED`·`STATEMENT_NOT_CURRENT`만 켬)와 `summarize`의 고정 세 줄(`Register evidence`·`Record a claim`·`Ask AI privately`) 삭제. 와이어·이벤트·중요도·항목 존재 규칙은 그대로다 [K3; deferred-work 12.25 절].
- 결정 영역은 배너(`Changed at Topic v{n}: re-check before you state`, `Re-check now`) → 문구 절 → `Record your statement` → 구성원 표 → 공식화 → 이전 버전·개정 → 표명 이력 → 접지 않은 맥락 요약 → `Evidence on this topic` 순서이다. 성공 문장(`Statement recorded.` 등)은 사안 버전이 기록이 착지한 버전을 넘으면 사라지고 자기 기록이 올린 버전에서는 남는다 [K2].
- 내 이해가 현재 버전 `Aligned`가 아니면 표명 폼에 `Agree` 안내가 늘 보이고 그 아래 링크가 있다. 링크는 `Check your understanding at Topic v{n}`이고, 확인할 핵심 질문이 없으면 안내가 `AgreeNeedsKeyQuestion`이고 링크는 `Add a key question`(이해 영역의 그 폼을 열고 첫 입력에 포커스)이다. `Agree`를 고른 동안만 제출 버튼이 이유와 함께 막힌다(요청 0). `Dissent`·`Hold`는 막지 않고 서버가 권위다 [K2 `agreement_forms.rs` 항목과 계획 밖 결정 3; deferred-work 12.25 절 (S7)].
- 용어 다섯 문장(`Not aligned yet at Topic v{n}`, `Not shared with you`, `I don't understand this question` 등), 빈 `Current judgments`·`Key evidence`의 새 문장(D3b), 라이브 갱신 중 Reason 유지(D4, 코드 변경 없이 새 e2e로 고정), 세션 가이드 라벨을 고쳤다 [K2, K3, K4 1부·2부].
- 새 스펙 `e2e/overview-decision-usability.spec.ts`(시험 다섯)가 1280×900에서 머리글 높이·결정 문구와 표명 위치·찾기 행동 수·배너 위치·`Agree` 경로 행동 수를 보고서에 쓴다(보고만) [K4 1부; Design Notes "측정"]. 보고서 접두사는 처음 `layout-`이었으나 `screen-measure-`로 바뀌었다 [Gate fix 1].
- **기록된 범위 좁힘.** 티켓의 "변경 뒤 개요·홈·영향의 '지금 할 일'이 같은 항목을 같은 순서로"는 "개요 = 홈(그 사안 항목)은 같은 키·같은 순서, 영향 = 그중 영향에 닿는 항목(`reaches_impact`)만 같은 순서의 부분열"로 지었다. 영향은 영향에 닿지 않는 항목을 보이지 않는다 [frozen 블록 "사용자 결정" S3와 I/O 매트릭스 "세 화면"; Design Notes "감사 대조" (5); 티켓 `verify` 문구는 `tickets.toml` id 25].
- EXPERIENCE :93-94·:97 개정은 오케스트레이터 몫이었다. 커밋 `e2167a1`(`docs(plan): plan entry 12.25 … and amend the overview and decision experience rules`)이 `EXPERIENCE.md`를 고쳤고(`--stat`에 `EXPERIENCE.md | 6 +-`), 에픽 Notes 12.25 줄이 "EXPERIENCE :93-94를 고쳤다"·"EXPERIENCE :97을 고쳤다"고 적는다 [`git show --stat e2167a1`; 에픽 Notes Decision 줄].

**Files changed.** 구현 커밋 `5f674b5`(`e2167a1..5f674b5`) 52 files, 4544 insertions, 735 deletions [`git show --stat 5f674b5`].
- application: `crates/application/src/services/attention/{items.rs,mod.rs}`, `services/workbench.rs`, 시험 `tests/attention.rs`·`tests/workbench.rs`.
- web: `agreement.rs`, `agreement_forms.rs`, `app_shell.rs`, `attention.rs`, `context_header.rs`, `context_summary.rs`, `controls.rs`, `form.rs`, `i18n.rs`·`i18n/en.rs`·`i18n/ko.rs`, `impact_review.rs`, `member_states.rs`, `overview.rs`, `topic_areas.rs`, `understanding.rs`, `understanding_forms.rs`, `work_mode.rs`, 시험 `a11y_shell_keyflow_tests.rs`·`locale_ssr_tests.rs`·`topic_screen_tests.rs`; `style/tailwind.css`.
- e2e: 새 `overview-decision-usability.spec.ts`, `support.ts`, `experience-report.mjs`, `playwright.config.ts`(`testMatch` 맨 앞)와 옮긴 스펙 열다섯(`alignment-consensus`, `alignment-stance`, `attention-list`, `attention-surfaces`, `consensus`, `epic-facilitation-depth`, `expert-and-checks`, `impact-review`, `individualized-questions`, `invariant-impact`, `kf2-demo`, `private-panel-usability`, `stale`, `topic-screen`, `withdrawal`).
- 문서: `README.md`, `CONVENTIONS.md`, `docs/demo-presentation.md`, `internal-use-1/session-guide.md`, `deferred-work.md`, 이 계획.
- 후속 문서 커밋 `7b79782`(4 files): 로드맵 12.25 행과 e2e 수 줄, 에픽 Notes 12.25 줄, deferred-work의 홈 읽기 지연 한 줄, 이 계획 한 줄 [`git show --stat 7b79782`]. `EXPERIENCE.md`는 `e2167a1`에서, 티켓 12.25 엔트리(`tickets.toml` id 25)는 커밋 `0561860`(`docs(plan): add entries 12.25 … and 13.13 …`, `tickets.toml` 두 개 수정)에서 들어갔고 `5f674b5`·`7b79782`에는 둘 다 없다 [`git show --stat e2167a1`, `0561860`, `5f674b5`, `7b79782`].
- `crates/{domain,wire,server,adapters,kernel}`·`migrations` 변경 0, 새 `#[allow`·`serde_json::Value` 줄 0, golden `.hex` 변경 0은 K1–K3 각 배치 "끝 상태"의 기록이다. 최종 트리에서 다시 확인했다는 기록은 `기록 없음`.

**Review.** 세 렌즈 리뷰, P1 없음, P2 4건·P3 일부 수정, 나머지는 12.26 후보 [로드맵 12.25 행]. 렌즈별 이름·건수와 발견별 렌즈 귀속은 위 `## Review Triage Log` 첫 문단과 verdicts 줄에 적은 만큼만 기록돼 있고 그 밖은 `기록 없음`이다. `### Review-fix`의 아홉 번호는 리뷰 항목 아홉이며 처분은 수정(1–6, 8), 코드 불변·알려진 제한으로 기록(7), 후보 넷 이월과 시험 추가 하나(9)로 갈린다 [`### Review-fix` 1–9; deferred-work 12.25 절]. 이 계획의 frontmatter는 `review: ''`, `review_source: ''`, `lenses_ran: []`, `review_loop_iteration: 0`이다 [frontmatter 줄 11–14].

**Verification (local PG and Turso compose, not hosted CI).**
- 배치별 cargo 게이트(아래 최종 재실행은 exit 0, 경고 0): K1 `145 passed`(좁은 목록), web lib `1289 passed`; K1 후속 web lib `1290 passed`; K2 좁은 목록 `622 passed`, web lib `1295 passed`; K3 좁은 목록 `184 passed`, web lib `1297 passed`, `ideapot-application` 합계 `1316 passed`, `-- attention workbench` 합계 `11 passed`, `ideapot-server` attention 시험 넷 각 `1 passed`, `cargo xtask conformance` `all 3 backends passed; normalized transcripts identical` [Implementation Notes K1, K1 후속, K2, K3 명령표]. 기록된 실패한 첫 시도: `cargo fmt --check` 첫 실행 exit 1(새 시험 줄바꿈)이 K1·K1 후속(`assert!` 줄바꿈 세 곳)·K2(새 시험 20곳)에서 있었고 `cargo fmt` 뒤 exit 0이 최종 바이트다; K2 첫 좁은 시험 실행(`test-k2-1.log`)이 둘 실패(`topic_screen_tests` 한국어 결정 화면 시험, 새 한국어 시험의 `CheckHeld` 단언)해 고친 뒤 `622 passed`; K3 첫 좁은 시험 실행(`test-k3-1.log`)이 G9 한국어 단언의 `&#39;`로 1 실패해 시험을 고친 뒤 `184 passed` [K1 명령표 `fmt-check-1.log`; K1 후속 명령표; K2 명령표와 그 아래 문단; K3 명령표].
- Review-fix 최종 바이트: `cargo fmt --check`, clippy(web server·application·wasm) exit 0, `cargo xtask experience-check` `0 violations in 2396 scoped items`, `--self-test` `19 rules each found at their planted line, negative fixtures clean`, `cargo test -p ideapot-web --features server --lib` `1298 passed; 0 failed`, `cargo test -p ideapot-application --test attention` `34 passed`, e2e 정적 검사 `0 violations in 85 spec files`, `--list` `Total: 265 tests in 85 files` [`### Review-fix` 검증]. 그 뒤 최종 트리의 전체 cargo 게이트(워크스페이스 시험, PG 무시 시험, conformance, `cargo xtask verify`, 라이선스)는 로드맵이 "cargo 전 단계"로만 적고 단계별 수치는 이 계획에 `기록 없음` [로드맵 12.25 행; `### Gate fix` 첫 줄의 증거 경로 `/tmp/ideapot-125-gate/`].
- 가드(하나씩 바꾸고 실패 관찰 뒤 복원, sha256 확인): K1 G1·G1b·토글 행, K1 후속 A·B, K2 G2b·G2·G3·G4·G5·G10, K3 G6·G7·G8a·G8b·G9, Review-fix 한 건, K4 e2e 가드 G1·G1b·G2·G4·G5·G6·G8·G10·G11(G3·G7·G9는 단위 가드만 요구해 e2e로 돌리지 않음). 기대한 시험을 실패시키지 못한 가드는 없다 [각 배치 "가드"; K4 2부 e2e 가드].
- narrow e2e(PG·Turso, 스펙 하나씩): 최종 재실행은 지정한 스펙이 모두 `exit=0`이다. 새 스펙 `overview-decision-usability.spec` 복원 뒤 PG `5 passed (23.3s)`, Turso `5 passed (21.5s)` [K1b, K1-M 재측정, K2b, K4 검증, K4 2부]. 기록된 실패한 시도: K1-M 진단 실행은 exit 1(마지막 정리 단계의 `View in English` 클릭 때문이고 모든 측정은 그 전에 기록됨) [K1-M 방법 문단]; K2b 첫 PG 실행에서 `consensus`(+`alignment-consensus`) 두 시험 실패(내 helper가 `aria-disabled` 버튼에 보통 `click()`을 해 15s 대기, 제품 결함 아님 → `force` 클릭으로 고침)와 `topic-screen` 1 실패(옛 순서 단언 → 새 순서로) [K2b]; K4 1부 PG `attention-surfaces` 1 failed 2 passed, `topic-screen` 1 failed 4 passed(둘 다 고침, K4 검증에서 PG·Turso 통과로 확인) [K4 1부 narrow, K4 검증]; K4 검증 Turso `attention-surfaces` 1차 1 failed(15s 시간 초과, `:228`)가 단독 재실행 `3 passed` [K4 검증 표와 "Turso `attention-surfaces` 1차 실패"].
- 보고서 접두사 수정 뒤 재실행: PG `progress-tracer.spec` `4 passed`, PG `overview-decision-usability.spec` 세 번 연속 각 `5 passed`, Turso `progress-tracer.spec` `4 passed`, Turso `overview-decision-usability.spec` `5 passed`, 모두 exit 0·reporter 오류 없음 [Gate fix 1].
- 전체 e2e: 받아들임 기준은 스택마다 `265 passed`였고 [Tasks K4 받아들임; Acceptance Criteria 마지막 줄], 기록된 결과는 PG `261/265`, Turso `265/265`이다 [로드맵 12.25 행]. 이 계획은 PG의 안 통과한 4건 가운데 `overview-decision-usability.spec.ts:221` 한 건(전체 실행 199번째 시험, 홈 읽기 60초 초과)만 적는다. 나머지 셋의 이름과 분류, 보고서 접두사 수정 뒤 전체 e2e를 다시 돌렸는지는 `기록 없음`. deferred-work는 "15초 타임아웃 플레이크(`work-mode`·`invariant-impact` 등)의 후보 원인"이라 적지만 그 실패가 이번 PG 실행의 것이라는 서술은 `기록 없음`이다 [Gate fix 2; deferred-work 12.25 절 "알려진 제한"].
- 플레이크 분류: (1) Turso `attention-surfaces.spec.ts:228` 1차 실패 → 같은 줄이 기준선 `e2167a1c25`에 있고 단독 재실행 `3 passed`, PG `3 passed`. 12.25와 무관한 기존 helper 경합으로 보고 13.13(e2e 플레이크 목록) 몫으로 둠(원인은 [추정]) [K4 검증; deferred-work (k)]. (2) PG `overview-decision-usability.spec.ts:221` 60초 초과 → 시험 쪽 경쟁이 아니라 제품 지연으로 판정, 시험·제품 변경 없음, 13.13 입력 [Gate fix 2].
- 게이트 수정 두 건(Gate fix, 2026-11-24): (1) 보고서 접두사 `layout-`이 `progress-tracer.spec.ts`의 첨부 `layout-{window}`·`layout-{window}-after`와 겹쳐 `experience-report.mjs:84` TypeError로 `onEnd`가 깨짐 → 두 백엔드 결함, `screen-measure-`로 개명하고 알려진 접두사 아래 틀린 모양은 reporter 오류로 실패시킴. (2) 위 홈 읽기 지연. 그 전에 앞선 수정 라운드는 K1 후속(B2 좁은 폭 머리글 스크롤)과 Review-fix 하나씩이다 [Implementation Notes 해당 절].
- 정적 확인: `check:helpers` `0 violations in 85 spec files`, `check:helpers:self-test`, `report:self-test` ok, 바꾼 e2e `tsc --noEmit` exit 0, `--list` `Total: 265 tests in 85 files`(기준 260/84) [K4 검증, Gate fix 검증].
- 측정(보고만, PG·Turso 같은 값) [K4 검증 "새 스펙 보고 수치"; K4 2부 최종 실행]:
  - 머리글 높이(결정 영역, 1280×900 닫힘) `header-height` **200.02px**(목표 200, `▲ over` 0.02px), 열림 150.42px, 390×844 460.02px, 320×568 544.8px, 한국어 닫힘 150.42px. 시연 사안은 목적이 두 줄이라 224.81px [K1-M; deferred-work 12.25 절].
  - 표명 opener 아래끝 `statement-opener-bottom`: 변경 전 807.56px(목표 900 이내), 변경 뒤 **1043.34px**(`▲ over`). K2-M 진단 사안은 1027.3px(첫 화면 아래 127px)였고 새 스펙은 첫 화면 아래 143px다 [K2-M; K4 2부 계획 밖 결정 3].
  - `decision-wording-top` 변경 전 278.02px, 변경 뒤 516.39px, `decision-banner-offset` 0, `decision-banner-top` 278.02px, `overview-next-step-link-bottom` 722.8px.
  - 행동 수: `task-find-next` **0**(목표 0, 구성상 0이고 창 안 단언이 지킴 [`### Review-fix` 8]), `task-agree` **10**(목표 10, 스크립트의 최소 경로).
  - 12.24가 남긴 1200×800 `Ask privately` 보임은 1200×800 패널 열림에서 창 안·패널 안(시연 사안 696.6px, 시드 사안 671.8px)이라 `private-panel-usability.spec.ts`의 1200폭 시험을 1200×800으로 되돌렸고 PG·Turso 각 `5 passed` [K1-M "1200×800 판단"; K4 검증; deferred-work 12.25 절].
- 이 절은 호스티드 CI가 아니라 로컬 PG·Turso compose 실행의 기록이다 [K1b·K1-M·K4 검증의 `/tmp/ideapot-e2e-narrow.sh`].

**Residual risks.**
- 홈 attention 읽기 지연(`AttentionService::read_reflected`가 사안마다 전체 스냅숏, 홈 방문마다 읽기 두 번)이 전체 e2e에서 60초 초과를 만들었고 15초 플레이크의 후보 원인이다. 12.25는 이 코드를 바꾸지 않았다. 13.13의 입력이다 [Gate fix 2; deferred-work 12.25 절 "알려진 제한"; 에픽 Notes 12.25 줄].
- 머리글 목표 200px는 목적이 긴 시연 사안(224.81px)에서 못 지킨다. 고전 스크롤바가 자리를 차지하는 환경에서는 390×844 +53.59px, 320×568 +31.19px 늘어난다 [K1-M 재측정 "스크롤바"; deferred-work (m) → 12.30].
- 맥락 변경 뒤 `Record your statement`는 1280×900 첫 화면(900px) 밖이다(1043.34px). 첫 화면 안의 행동은 배너의 `Re-check now`다 [K2-M; K4 검증; deferred-work 12.25 절].
- `form::use_outcome_shown`은 화면이 떠나 있는 동안 확인된 기록에서 옛 성공 문장을 남길 수 있다(알려진 경계, 고치지 않음) [`### Review-fix` 7; deferred-work].
- 서버의 `Agree` 거절 문장(`Agreeing requires your aligned understanding check at Topic v…`, 영어 고정)과 화면의 `Not aligned yet`(S8)이 같은 사실을 다른 낱말로 말한다. 서버 문장의 카탈로그화(epic-locale-completion)에서 함께 맞춘다 [STOP 위험 (6); deferred-work].
- 행동 수는 스크립트의 최소 경로라 사람의 망설임은 재지 못한다(SM-C1은 14.10·16 몫) [STOP 위험 (7)]. 이 개정이 사람 SM-C1·SM-C2 확인이 아님은 에픽 Notes의 14 면제 Decision이 이미 적고 있다 [에픽 Notes].
- 반복 자료 컨트롤의 접근 가능한 이름 등 12.25가 하지 않은 것은 12.26–12.32로 갔다 [deferred-work "12.25 이월 후보의 소유권 결정"; `tickets.toml` id 26–32]:
  - 12.26(id 26): (g,h) 키보드 포커스 링 잘림, 320×568 시드 사안의 문서 14px 스크롤(K1-M 재측정 발견 (1)(2)).
  - 12.27(id 27): (a,e,o) 핵심 질문 하나씩 확인, 비었거나 `?`인 핵심 질문 처리, 이해와 입장 영역 배치, `Re-check now`의 링크 의미.
  - 12.28(id 28): (b) 반복 자료 컨트롤의 접근 가능한 이름(e2e 15파일·46곳이 지금 이름에 기댐).
  - 12.29(id 29): (c,l,p) 버전 용어, 경과 시간 단위, 메타 줄 `·` 구분자.
  - 12.30(id 30): (j,m) 720px 미만에서 연 내비, 긴 목적·고전 스크롤바와 머리글 높이.
  - 12.31(id 31): (d,i,n) 폼 밖 성공 표시 수명, 34px 빈 테두리 상자(`ProposeWordingForm`), `Mark as read` 뒤 결과 줄 포커스.
  - 12.32(id 32): (f,q) 스펙 등록 정적 검사(A3), SM-C2 존재 매트릭스(A7), 게이트 사각지대.
  - (k) `attention-surfaces.spec.ts:228` Turso 플레이크는 13.13 몫이다(13.13 완료로 표시됨).
