---
title: '진행 상태를 모든 AI 작업에 적용'
type: 'feature'
ticket: '2'
created: '2026-11-25'
status: 'ready-for-dev'
baseline_revision: ''
route: 'full'
route_source: 'auto'
risk: 'medium'
review: ''
review_source: ''
lenses_ran: []
review_loop_iteration: 0
followup_review_recommended: false
context:
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-facilitation-initiative/epic-facilitation-initiative.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-facilitation-initiative/tickets.toml'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-facilitation-initiative/story-progress-tracer-plan.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/architecture-ideapot-shared-context/architecture-ideapot-shared-context.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/DESIGN.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/deferred-work.md'
  - '{project-root}/CONVENTIONS.md'
warnings: ['oversized']
deferred: []
---

표기: **"확인(HEAD)"**는 커밋 `dbd810a`(브랜치 `feat/epic3-inputs-and-change`, 12.25·13.13 닫힘)에서 `rg`·읽기로 확인한 이름과 줄이다. 줄 번호는 길잡이이고 찾을 때는 이름으로 찾는다. **"plan-only"**는 이 엔트리가 새로 만드는 이름이다. **[INFERENCE]**는 코드로 뒷받침되지만 실행으로 확인하지 않은 추론이다 — 남은 [INFERENCE]는 모두 빌드 중 확인할 결정 지점(해당 배치와 B-항목)으로 묶여 있고 사용자에게 열린 질문이 아니다. 선행 `after = [1, "4.8", "5.6"]`: 14.1은 `done`(`tickets.py find 14.1` → `state: done`), 4.8·5.6은 각 epic의 기존 기능(폭·깊이 점검, 문구 명료화)으로 코드에 있다. `tickets.py find 14.2`가 이 파일을 찾도록 frontmatter `ticket: '2'`로 둔다(`join_plans` `tickets.py:408-432`, 14.1과 같은 방식). **계획 STOP S1–S11은 사용자 결정(2026-11-25, 모두 권장 기본값)으로 닫혔다** — frozen 블록 "사용자 결정". 저장소 밖 근거는 없다. 계획 작성은 코드·시험·티켓·epic Notes를 바꾸지 않았고 cargo·docker·e2e를 돌리지 않았다.

<frozen-after-approval reason="human-owned intent — do not modify unless human renegotiates">

## Intent

**Problem:** 14.1은 비공개 질문(`Ask privately`, 이의를 고른 질문 포함) 하나만 진행 스트림으로 바꿨다. 모델을 부르는 나머지 세 호출 — 요약(`Generate summary`), 폭과 깊이 점검과 그 응답 안의 개별화 질문 제안(`Run check`), 문구 명료화(`Suggest clearer wording for decision wording v{n}`) — 은 여전히 요청 하나가 끝날 때까지 버튼의 바쁨 라벨(`Submitting…`·`Checking breadth and depth…`·`Requesting an AI suggestion…`)만 보인다(어댑터 시간 제한 60초, `adapters/src/llm.rs:34`). E1(`epic-facilitation-initiative.md:23`)과 아키텍처 "진행 상태" 행(`architecture-…md:170`)은 모든 AI 작업이 요청자에게만, 그 요청의 응답 스트림으로, 실제로 지난 단계의 닫힌 코드와 경과를 알리라고 한다. 엔트리 2의 verify는 "네 호출 지점 모두가 지연된 가짜 모델에서 단계 표시를 보이고 표시 없는 모델 호출이 없음이 호출 지점 목록 대조와 e2e로 확인되며 화면이 경험 게이트를 통과"이다.

**Approach:** 14.1의 계약을 **그대로 재사용**한다 — `wire::progress`의 framing(`IPF1` magic + `u32` big-endian 길이 + JSON 프레임, `Progress` 여러 번 + 정확히 한 번의 `Completed`, 거절도 상태 200의 `Completed`), 단계 셋 `ContextAssembly`·`ModelWait`·`Recording`, `JobProgress` port, 서버 소유 `tokio::spawn` 작업과 프레임마다의 AD-8 재판정, `Completed` 없이 닫는 결과 불명(이중 차감 방지), 자체 디코더(`JsonStream` 아님), 카탈로그의 단계 문구와 `role=status` 밖의 1초 경과. 새 것은 등록(registry)에 작업 종류 셋과 거절 코드 셋, 세 서비스의 `_with_progress` 판, 세 서버 함수의 스트림 응답, 그리고 14.1의 `ask_progress.rs`를 작업 일반 모듈로 넓힌 것뿐이다(S2). 화면은 각 작업을 시작한 컨트롤 옆 같은 행에 진행 줄을 둔다(S5). 서버 시험·application 시험과 새 e2e 스펙 하나로 확인하고, 응답 본문을 읽던 기존 e2e를 같은 강도로 옮긴다.

## Boundaries & Constraints

**Always:**

- **경계(epic Boundaries "AI 세션과 모델 호출 경로, S-03과 S-12의 해당 표시").** 바꾸는 곳: `crates/wire/src/progress.rs`(등록 확장만), `crates/application`(`ports/progress.rs`의 `StageHook` 서명(S8), 세 서비스의 단계 호출과 `_with_progress` 판, `lib.rs` re-export, 시험), `crates/web`(14.1 `ask_progress.rs`의 일반화(S2), 세 서버 함수의 응답, 세 폼·영역의 진행 줄, 카탈로그, `machine_text.rs` 상수, 시험), `crates/server`(`test_model.rs`, 서버 시험), `e2e/`, 문서(`README.md`, `CONVENTIONS.md`, `deferred-work.md`). 문구 명료화의 영역은 S-08(결정 화면)이지만 epic Boundaries의 "모델 호출 경로"의 표시이므로 포함한다(14.1 D5의 경계 해석과 같음). 이 밖이 필요하면 STOP B1.
- **14.1 계약 재사용.** 프레임 모양·framing·magic·`MAX_FRAME_BYTES`·`MAX_UNFRAMED_BYTES`·디코더는 그대로다. 등록 확장 규칙(`progress.rs` 모듈 문서 "Extension rule")대로 새 작업 종류와 거절 코드는 `crates/wire/src/progress.rs` 한 곳에만 더한다. `Progress`에는 `schema_version`·`job`·`stage`·`elapsed_s`만 있다(문장·질문·영역 이름·문구·기록 식별자 없음). 진행은 ledger·`ContentStorePort`·SSE(AD-15)·로그 본문에 가지 않는다.
- **AD-8 프레임마다.** 첫 `Progress`는 그 작업의 최초 인가·한도·승인·요청 유효성 판정(내용 본문을 읽지 않는 거절 전부)을 지난 뒤에만 나간다. 없는 세션과 남의 세션은 바이트 단위로 같은 `Completed(Refused(NotFound))`, `Progress` 0이다. 프레임 직전마다 `session_access`를 다시 판정한다(14.1 `AskSink::still_allowed`, 저장소 오류는 결과 불명).
- **단계 진입점(R141 규칙).** `ContextAssembly`는 그 거절들 뒤·첫 내용 본문 읽기 전, `ModelWait`는 조립 직후·**호출 직전의 마지막 접근·맥락·승인 재확인 앞**(보고 자체가 I/O를 기다릴 수 있으므로 재확인과 모델 호출 사이에 두지 않는다), `Recording`은 모델 성공 직후다. 작업별 자리는 Design Notes "단계 진입점".
- **차감·command는 그대로.** 세 작업 모두 성공 뒤 차감(`decide_compose_summary`·`decide_breadth_depth_check`·`decide_wording_clarification`, commit 때)이고 command 정체성·idempotency·command guard는 바꾸지 않는다. "No question was used"류 문장은 계속 참이다(deferred-work 12.24 절 "14.5용 AD-10 조정 기록", 14.1 절 "14.5용 AD-10 재확인").
- **거절 분류는 바이트 그대로.** 스트림으로 바꾼 뒤에도 모든 거절이 화면에 오늘과 같은 분류와 같은 문장으로 보인다(요약의 `Not committed: {server sentence}. Your inputs are retained.`, 점검의 `CheckNotRun`, 문구의 `Wording*`). 그래서 지금 문장으로만 구분되는 거절은 새 닫힌 코드를 갖는다(S4). 서버 함수의 사전 판정 순서와 그 문장도 작업마다 지금 그대로다(요약은 질문 한도 미설정 판정이 없고 포트 없음이 `"unavailable"` → 결과 불명).
- **패널·화면 배치(12.24·12.25).** 진행 줄은 시작한 컨트롤을 밀지 않는다(위·아래 ±1px), 최대 두 줄, 행은 감기지 않고, 포커스를 옮기지 않는다. 패널 안 폼은 패널의 보이는 상자와 창 안에 있다. 1280×900·390×844·320×568·한국어에서 확인한다. 12.24 패널 순서(`private_facilitator.rs`)와 12.25 결정 영역 순서는 그대로다.
- **카탈로그.** 새 사용자 문장은 모두 `Msg`(영어·한국어)다. 확인(HEAD): 마지막 `Msg::SummaryEvidenceEmpty => 2120`(`i18n.rs:9355`, `// <12.25>` 묶음), `=> 2121` 없음 — K3의 새 키는 **2121–2123**이다. 그다음 기계적 배치 K3r가 쓰이지 않게 된 `CheckingBreadth`(1015)·`WordingRequesting`(1076)·`WordingRecovering`(1081)을 지우고 12.20 선례대로 뒤 번호를 당긴다(1016–1075 −1, 1077–1080 −2, 1082 이후 −3; 새 키는 2118–2120, 끝 index 2120). 기존 영어 문장은 바이트 그대로다(CONVENTIONS "UI Text Catalog"). `index`는 `examples_cover_every_variant_exactly_once`(`i18n.rs:9415`)가 0..N 연속을 요구한다.
- **e2e.** 영어로 쓴다. 구조 선택자는 `e2e/support.ts` helper만 쓴다(`check:helpers` R-규칙, `ready\w*` 이름 금지 R5). 고정 시간 대기와 한 번만 거는 `route`로 타이밍을 맞추지 않는다. Playwright는 페이지가 스트림으로 읽는 fetch의 본문을 읽지 못하고(`Network.getResponseBody: No data found`) `response.finished()`가 끝나지 않는다 [14.1 K3b·K4에서 관찰, 원인은 INFERENCE] — 그래서 본문은 `jobDirectly`(직접 POST)나 차감 없는 세션 읽기로만 읽는다. 대기는 행동 **앞**에 걸고 응답 본문은 `waitForResponse` 술어 안에서 한 번만 읽는다(13.13 `readyResponse`/`responseText`). 15초 `expect` 한도·90초 시험 한도·helper 한도는 올리지 않는다. 새 스펙은 `e2e/playwright.config.ts` `testMatch` **맨 앞**과 README 스펙 목록·수치에 등록하고 이름으로 돌린다.
- **live 읽기 규칙(12.25·13.13, CONVENTIONS "App shell" :270-285).** 이 엔트리는 live 읽기 hook을 새로 만들지 않는다. 진행 스트림은 요청자 자신의 POST 하나이고 새 읽기를 걸지 않는다. 같은 패널에서 한 번에 하나의 작업만 가고(`AssistantState.pending`, `private_facilitator.rs:130-155`), 문구 영역은 자기 `pending`으로 하나만 간다 — 이 규칙을 바꾸지 않는다.
- **cargo·e2e·디스크.** cargo는 `env -u RUST_LOG CARGO_TARGET_DIR=/mnt/build/cargo-magicpot`로만, 한 checkout에 cargo·e2e·compose는 한 번에 하나, bare `cargo clean` 금지. e2e narrow는 `/tmp/ideapot-e2e-narrow.sh <pg|turso> "<스펙 파일 하나>"`(인자 문자열 하나에 스펙 **하나**; 여러 인자 = 전체 suite — 절대 금지). e2e 배치마다 시작 전 `df -h /mnt/build`; 40G 미만이면 우리 내부 docker의 `docker builder prune -af`만(이미지·볼륨·다른 target은 손대지 않음, `skill://mnt-build-maintenance`). PG ignored·conformance의 DB는 `ideapot-32-pg186`. 끝에 저장소 루트에 `target`이 없다.
- **배치 순서.** K1 → K2 → K3 → K3b(이른 실제 브라우저) → K4 → R(리뷰) → K5(전체 게이트). 배치마다 끝 명령이 통과해야 다음으로 간다. **모든 배치**의 받아들임에 `cargo fmt --check`, `--features server` clippy, wasm32 clippy, `cargo xtask experience-check`와 `--self-test`가 있다(14.1 교훈: K2에 experience-check가 없어 위반 8건이 늦게 나옴). 빌더는 다른 배치의 시험을 고치지 않는다.

**Never:** 도메인·이벤트·ledger·projection·마이그레이션·권한 판정 규칙 변경; golden `.hex`(`crates/domain/tests/golden/`)와 `crates/wire/tests/golden/wire_envelope.json` 변경(framing이 바뀌어야 하면 STOP B1); `MessageCodeWire`·`ModelPort`·`ModelError` 변경; `AppState` 모양 변경(14.1의 `ai_stage_hook`을 그대로 씀); `JsonStream`·`Streaming::spawn`·SSE·폴링·별도 진행 endpoint; 비스트림 판을 남기거나 새 이름의 서버 함수를 더하기(세 서버 함수는 이름·인자 그대로 응답만 바꿈); 차감 시점·방식(14.5 몫); 14.1 질문 스트림의 바이트·질문 폼 마크업의 변화(공유 helper로 옮겨도 바이트 동일); 진행 줄을 SSE·다른 구성원에게 보이기; `serde_json::Value`; 새 `#[allow(...)]`; `std::time::Instant`(clippy 금지, 경과는 `ClockPort`); 모델·제공자 오류 문장의 원문 노출(화면은 카탈로그 문장 또는 지금의 서버 문장 분류만); 시험 약화(단언 삭제·부분 일치로 풀기·한도 올리기·재시도·`skip`); 고정 대기; 자동 질문·자기 질문·하위 호출(14.5·14.9); 서버 거절 문장의 일반 코드화(epic-locale-completion); 11.6 `ConnectorImport`; `docs/devcontainer-host-browser.md`(사용자의 커밋 안 된 변경).

## 사용자 결정(2026-11-25, 계획 STOP S1–S11, 모두 권장 기본값)

- **S1 범위.** 네 호출 지점 모두 이 엔트리다. 질문·이의 응답(①)은 14.1 경로라 바꾸지 않고 e2e로 확인만 한다(새 스펙 시험 7). 요약·점검·문구 셋을 스트림과 진행 줄로 바꾼다. 미루는 작업 없음.
- **S2 공유 helper.** `crates/web/src/ask_progress.rs`를 `crates/web/src/job_progress.rs`로 이름 바꾸고 일반화한다(Design Notes "공유 모듈"). 서버 스트림·sink·결과 처리·실패 대응·클라이언트 reader·`stage_text`·표시 컴포넌트를 공유하고 작업별로는 사전 판정·probe·application 호출만 둔다. 옛 이름·alias·re-export 없음. 서버 시험 helper도 `support/ask.rs` → `support/job.rs`.
- **S3 작업 종류·단계.** `JobKindWire`에 `ShareSummary`·`BreadthDepthCheck`·`WordingClarification`. 새 단계 없음(세 작업 모두 `ContextAssembly`·`ModelWait`·`Recording`만 실제로 지남). 진입점은 Design Notes "단계 진입점".
- **S4 거절 코드.** `JobFailureWire`에 `EvidenceChanged`·`NotRelated`·`NoWording`. 서버 `failure_code`가 `Invalid(문장)`을 `machine_text`의 같은 바이트 상수와 비교해 나누고 클라이언트 `refusal_error`가 같은 문장으로 되돌린다 — 화면 분류·문장 바이트 동일. framing(magic·길이·프레임 union)과 golden(`.hex`, `wire_envelope.json`)은 바꾸지 않는다.
- **S5 진행 줄 자리와 바쁨 라벨.** 진행 줄은 그 작업을 시작한 컨트롤 옆 같은 행이다: 점검·요약은 `FormShell.beside_submit`, 문구는 요청 행 또는 (재확인 행이 보이는 동안) 재확인 행. 진행을 보고하는 네 컨트롤의 바쁨 라벨은 모두 `Working…`(`AskWorking`, 한국어 `처리 중…`). 쓰이지 않게 되는 `CheckingBreadth`·`WordingRequesting`·`WordingRecovering`은 카탈로그에서 지우고 12.20 선례(커밋 `04c4971`의 `AttentionRetry` 삭제)대로 번호를 당긴다 — **기계적 배치 K3r 하나로**, 번호 빈틈 없음 검사와 함께.
- **S6 카탈로그 문구.** 조립·모델 대기 문구는 공유하고 키 이름만 `ProgressContext`·`ProgressModel`로 바꾼다(index·문장 그대로). 저장 단계만 작업별 셋(영어·한국어, Design Notes "카탈로그" 표). 경과 `{seconds} s`/`{seconds}초` 형식은 그대로(14.1 A4의 단위 풀어 쓰기는 하지 않음).
- **S7 결과 불명·차감·취소.** 14.1과 같다: 성공 뒤 차감(14.5 몫, 바꾸지 않음), 페이지를 떠나도 작업은 취소되지 않고 끝나 차감, 결과 불명은 `Completed` 없이 닫고 같은 command가 재생, 클라이언트 취소 없음. 문구의 tick은 사안 프레임 상태(`use_suggestion_state`)에 둔다.
- **S8 test-kit 지연.** `StageHook::after_stage(job, stage, probe)`. probe = 요청자 자신의 글(질문 문장, 요청 영역 이름, 고른 Q&A의 질문). 문구 작업은 hook이 설정됐을 때만(`ai_stage_hook.is_some()`) 사안 제목을 읽어 probe로 쓴다. `[ip-test:model-timeout]`은 작업마다의 요청자 쪽 칸에서만 찾는다(문구는 결정 문구 칸 — 고정물 전용). 새 표지 없음.
- **S9 e2e 설계.** 새 스펙 `e2e/progress-all-jobs.spec.ts` 하나, 시험 일곱(Design Notes "새 스펙"). 측정 attachment 접두사 `jobs-layout-` — 기존 접두사 전부(`layout-`·`budget-`·`same-named-`·`task-`·`screen-measure-`, 확인(HEAD): `rg -n '\.attach\(' e2e`의 일곱 자리)와 어느 쪽으로도 앞부분이 겹치지 않음을 K3b에서 검사한다. 새 `task-`·`screen-measure-` 보고 줄 없음. 14.1 helper는 작업 일반 이름으로 바꾸고 모든 호출을 옮긴다(alias 없음). 응답 본문을 읽던 모든 자리를 같은 강도로 옮긴다: 일반 응답 본문은 `waitForResponse` 술어 안에서 한 번만 읽고(`readyResponse`/`responseText`), 흘려 보낸 본문은 `askSession`/`askDirectly` 방식(이름 바꾼 `jobSession`/`jobDirectly`)으로만 읽는다.
- **S10 모델 배정.** 빌더 A·B·C(K3r 포함)와 e2e 작업자 D = 구현 모델(coder/opus 계열). 리뷰 R = 구현자와 다른 모델의 세 렌즈(intent·security/privacy·UX/a11y). 배정은 오케스트레이터.
- **S11 문서.** README 진행 단락·스펙 설명·수치, CONVENTIONS 패널 규약 문장과 결정 화면 한 문장, deferred-work 새 절(Design Notes "문서"), 세션 가이드 무변경. EXPERIENCE `:196` "AI 작업 진행" 행의 단계 예시 정정은 **오케스트레이터 작업**(Tasks "O1").

## I/O & Edge-Case Matrix

사용자 결정 S1–S11 기준이다. "작업"은 요약(`ShareSummary`)·점검(`BreadthDepthCheck`)·문구(`WordingClarification`) 셋이고, 질문(`PrivateQuestion`)은 14.1 그대로다. "프레임"은 그 서버 함수의 응답 본문을 wire framing으로 읽은 결과다.

| 상황 | 입력 / 상태 | 결과 | 오류 처리 |
|---|---|---|---|
| 정상(세 작업 각각) | 세션 있음, 한도·승인 있음, 유효한 요청 | `Progress(<job>, ContextAssembly, e0)` → `Progress(<job>, ModelWait, e1)` → `Progress(<job>, Recording, e2)` → `Completed(Answered{session})`. 시작한 컨트롤 옆 같은 행에 단계 문구(`role=status`)와 그 밖의 `N s`, 버튼은 `Working…`·`aria-busy`·위치 그대로. 끝나면 줄이 비고 지금의 landing(점검 머리글, 요약 항목, `AI suggestion n is ready` + 제안 머리글)과 `Remaining questions` −1 | — |
| 이의를 고른 질문 | `Ask AI about this objection`(`workbench.rs:422`) → `Ask privately` | 14.1 질문 스트림 그대로(`PrivateQuestion` 세 단계), `Selected objection: …` 상태 줄과 함께 | — |
| 없는 세션 / 남의 세션 | 무작위 id / 다른 구성원의 session id | 두 응답 바이트 동일: magic + `Completed(Refused(NotFound))`, `Progress` 0 | 화면 분류 지금과 같음 |
| 한도 소진·세션 정지 | `questions_used >= question_limit` 또는 정지 | `Completed(Refused(BudgetExhausted))`, `Progress` 0 | 지금 문장, 입력 그대로 |
| 승인 없음·입력 예산 없음 | 승인 없음/불일치, 예산 0 | `Completed(Refused(Denied))`, `Progress` 0 | 요약 `Not committed: request denied. …`, 점검 `CheckNotRun`, 문구 `WordingFailDenied` |
| 문구: 관련 구성원 아님 / 문구 없음 | 관련 아님(`wording_clarification.rs:247`), 문구 없음(`:213`, `:295`) | `Completed(Refused(NotRelated))` / `Completed(Refused(NoWording))`(새 코드, S4), `Progress` 0 | `WordingNotRelated` / `WordingNoWording` 그대로 |
| 문구: 낡은 버전 | `topic_version`·`wording_version`이 지금과 다름(`:289-298`) | `Completed(Refused(Conflict))`, `Progress` 0 | `WordingFailConflict`, retained command 끝남(`failure_resets_request`) |
| 요약: 낡은 차례·위조 자료 | 증거가 바뀐 차례(`ai_session.rs:1020`), 보이지 않거나 제외된 자료(`:1047-1068`) | `Completed(Refused(EvidenceChanged))`(새 코드) / `Refused(NotFound)`·`Refused(Denied)`, `Progress` 0 | `Not committed: Evidence changed — regenerate before use. …` / 지금 문장 그대로(`withdrawal.spec.ts:203-205`) |
| 점검: 영역 오류(위조) | 6개 이상, 빈 이름, 중복 등(`breadth_depth.rs:30-60`) | `Completed(Refused(InvalidRequest))`, `Progress` 0 | `CheckNotRun`(지금도 모든 `Rejected`가 이 문장, `breadth_depth.rs:322-330`) |
| 모델 실패·시간 초과 | 가짜 모델 `failure` 또는 그 작업의 요청자 칸에 `[ip-test:model-timeout]`(S8) | `ContextAssembly`, `ModelWait`, `Completed(Refused(AiUnavailable))`. 진행 줄이 비고 그 작업의 지금 실패 문장(`role=alert`) | 입력·선택 그대로, 버튼 사용 가능, 잔여 그대로, ledger 이벤트 0 |
| 모델 뒤 사안 변경 | 응답 뒤 맥락 버전 다름 | `…, Recording`, `Completed(Refused(Conflict))` | 지금의 conflict 분류 |
| 실행 중 권한 상실 | 첫 단계 뒤 요청자가 사안에서 빠짐 | 그 뒤 `Progress` 없음, `Completed(Refused(NotFound))` 하나 | 작업은 자기 재확인으로 `Conflict`, commit 없음 |
| 판정 자체의 저장소 오류 | 프레임 직전 `session_access`가 `Err` | `Completed` 없이 닫힘(결과 불명) | 같은 command 재전송이 재생 |
| 수신자 끊김·떠남 | 단계 중 새로고침·탭 닫기·다른 화면으로 | 작업은 끝까지 가고 commit·차감된다. 다시 열면 일반 읽기로 결과가 보이고 POST는 늘지 않는다 | — |
| 화면 이동(같은 사안 안) | 문구 요청 중 결정 화면을 떠났다 돌아옴 | 사안 프레임 상태가 단계를 들고 있어 돌아오면 지금 단계와 경과가 보인다(경과는 줄지 않고 실제보다 크지 않다) | `away`면 landing 포커스 없음(지금 규칙) |
| `Completed` 없는 끝 | 연결 끊김·디코드 실패·결과 불명 닫힘 | 점검·요약 `FormStatus::Unknown`(`FormUnknown`, 같은 command), 문구 `WordingUnknown` + `Request again to confirm` | 같은 입력 재전송 → `Progress` 0, `Completed(Answered)` |
| 같은 command 재전송 | 이미 commit됨 | `Progress` 0, `Completed(Answered)` 같은 결과 | — |
| 미들웨어 거절 | 쿠키 만료(401 JSON) | magic 없음 → 본문을 `{message, code}`로 읽어 지금 분류 | 읽지 못하면 결과 불명 |
| 모르는 단계·버전 | 모르는 `stage`, 다른 `schema_version` | 진행 줄 `Working…`(`AskWorking`)과 경과 | 다른 버전의 `Completed` → 결과 불명 |
| 예산 정지 중 | `blocked_reason` 있음 | 진행 줄을 그리지 않음(14.1과 같음) | — |
| 다른 구성원 | 같은 사안·같은 결정 화면을 연 관찰자 | 관찰자 페이지 소스·접근성 트리·제목·네트워크에 단계 문구·코드 없음, 세 서버 함수 POST 0 | — |
| 동시 작업 | 패널 작업 하나 + 문구 요청 하나 | 각자 자기 줄. 패널 안은 지금처럼 하나만(`assistant.pending`) | — |
| 한국어 | `ip_locale=ko` | 단계 문구·경과 단위·`처리 중…`이 한국어 | — |
| 숨은 자료만 다름 | 허용 자료 같고 남의 비공개 자료만 다름 | 프레임열(단계·종류·개수, 고정 시계에서 경과까지) 동일 | — |

</frozen-after-approval>

## Code Map

**AI 호출 지점 대조(확인(HEAD) `dbd810a`) — 엔트리 2 verify의 "호출 지점 목록".** 운영 코드의 모델 호출은 `rg -n '\.answer\(ModelRequest' crates/application/src`의 **넷**뿐이다(나머지 `.answer(` 매치는 시험·`testkit/conformance`·`server/src/test_model.rs` 시험 모듈·이름만 같은 다른 메서드). `ModelPort` 구현은 운영 `OpenAiModel`(`adapters/src/llm.rs:266`)과 test-kit `TestModel`(`server/src/test_model.rs:301`)뿐이다. 다른 바깥 HTTP는 connector(`adapters/src/connector/{auth,web}.rs`, 11.6 몫, AI 아님)와 텔레메트리(`server/src/otel.rs`)다. `open_topic_ai_session`(`routes.rs:627-632`)·`resume_topic_ai_session`(`:818-826`)은 `ai_model` 유무만 보고 부르지 않는다. 개별화 질문 **채택**(`adopt_key_questions` `routes.rs:762`)은 모델을 부르지 않는다. epic Notes의 "모델을 부르는 지점은 넷"과 맞는다.

| # | 작업(`purpose`) | application 서비스 · 모델 호출 | 서버 함수(web) | 화면 진입 · 지금 표시 | 14.2 |
|---|---|---|---|---|---|
| 1 | 비공개 질문(`"private-question"`) | `ai_session::ask_question_with_progress` `ai_session.rs:321`, `model.answer` `:661`; 단계 `:438`(ContextAssembly), `:614`(ModelWait), `:673`(Recording) | `routes::ask_topic_ai` `routes.rs:670-675` → `ask_progress::ask_stream` `ask_progress.rs:235` | `AskFormView` `assistant_forms.rs:353`(진행 줄 `:384-404`), `AskForm` `:485`; 14.1 스트림·진행 줄 | 공유 모듈로 옮김(바이트 동일) |
| 1b | 이의 응답(같은 호출, `objection_id`) | 같은 함수 `:340`, 이의 블록 `:485-492`, 후속 질문 판정 `:689-692` | 같음 | `AskAiAboutObjection` `workbench.rs:422-431`(이의를 고르고 질문 칸에 포커스) → `Ask privately`(`objection-ai.spec.ts:43`) | e2e 확인만 |
| 2 | 요약(`"share-summary"`) | `ai_session::compose_summary` `ai_session.rs:938`, `model.answer` `:1180` | `sharing::generate_sharing_summary(session_id, command_id, turn_ids, material_ids)` `sharing.rs:192-252`(위치 인자) | `SummaryFormView` `assistant_forms.rs:1004`(`FormShell` `:1022`, 바쁨 `FormSubmitting`), `SummaryForm` `:1089`, `SummaryRequest::send` `:826-836`; 바쁨 라벨만 | 스트림·진행 줄 |
| 3 | 폭과 깊이 점검 + 개별화 질문 제안(`BREADTH_DEPTH_CHECK_PURPOSE`; 제안은 같은 응답의 `key_questions`, `normalize_proposals` `breadth_depth.rs:136-164`) | `breadth_depth::check_breadth_depth` `breadth_depth.rs:186`, `model.answer` `:557` | `routes::check_topic_breadth_depth` `routes.rs:678-756` | `BreadthFormView` `breadth_depth.rs:311`(`FormShell` `:322`, 바쁨 `CheckingBreadth` `:326`), 폼 자리 `:424-488`, `FormRequest::send` `:64-74`; 바쁨 라벨만 | 스트림·진행 줄 |
| 4 | 문구 명료화(`WORDING_CLARIFICATION_PURPOSE`) | `wording_clarification::suggest_wording_clarification` `wording_clarification.rs:187`, `model.answer` `:454` | `wording_clarification::suggest_wording_clarification` `crates/web/src/wording_clarification.rs:17-86` | `WordingClarifications` `wording_suggestions.rs:369`(요청 행 `:438-450` 바쁨 `WordingRequesting`, 재확인 행 `:464-474` 바쁨 `WordingRecovering`), 상태 `ClarificationRequestState` `:79-89`, `settle` `:117-173`, `use_suggestion_state` `:177-215`(spawn `:194-197`); 바쁨 라벨만 | 스트림·진행 줄 |

**확인(HEAD) — 재사용할 14.1 계약과 그 자리.**

| 사실 | 근거 |
|---|---|
| 등록: `JobKindWire { PrivateQuestion }`(`#[serde(other)]` 없음 — 모르는 종류는 `Malformed` → 결과 불명), `ProgressStageWire { ContextAssembly, ModelWait, Recording, Unknown }`, `stages_of`, `JobFailureWire { NotFound, Unauthenticated, Denied, BudgetExhausted, Conflict, AiUnavailable, InvalidRequest, Unavailable, Unknown }`, `JobOutcomeWire { Answered { session: AiSessionWire }, Refused(..) }` | `crates/wire/src/progress.rs:58-114`; golden에 progress 타입 없음(`rg 'JobKind\|Progress' crates/wire/tests` → `ExecutionProgressWire`뿐) |
| application: `JobProgress::entered(job, stage)`, `NoProgress`, `StageHook::after_stage(stage, question: &str)` | `crates/application/src/ports/progress.rs:31-32`, re-export `lib.rs:181` |
| 서버 쪽(server cfg): `served_failure` `:183-196`, `failure_code` `:199-211`, `send` `:222-230`, `ask_stream` `:235-252`(spawn `:243`), `AskJob`/`prepare` `:255-331`(사전 판정 순서), `run`/`answer` `:333-382`, `read_back` `:390-398`, `model_ports` `:400-414`, `AskSink`(`still_allowed` `:437-453`, `elapsed_s` `:456-462`, `report` `:469-488`, `finish` `:493-504`) | `crates/web/src/ask_progress.rs` |
| 클라이언트: `refusal_error` `:34-47`, `outcome_unknown` `:52-54`, `stage_text` `:79-88`, `read_ask_stream` `:99-149` | 같은 파일 |
| 폼 틀: `FormShell`(`beside_submit` `:1677`, 행 modifier `:1704-1735`), `ProgressShown` `:1751`, `FormRequest::send_reporting` `:1759-1772`, `FormModel.progress` `:1953`, `progressed` `:1985`, `settle` `:2218`, `drive`(보고 closure `:2475-2481`), `FormHandle::progress` `:2731` | `crates/web/src/form.rs` |
| 질문 폼: `send_reporting` `:100-140`, `use_waited` `:147-162`(web cfg의 1초 tick), `waited_since` `:166-175`, 진행 줄 마크업 `:384-404`(`p#{base}-progress-line.form-progress > span#{base}-progress[role=status] + span.form-progress__elapsed`) | `crates/web/src/assistant_forms.rs` |
| CSS: `.action-row--beside`(`:202`), `.form-progress`·`.form-progress__elapsed`(`:1904-1923`) | `style/tailwind.css` |
| 카탈로그: `ProgressAskContext` 2111, `ProgressAskModel` 2112, `ProgressAskSaving` 2113, `ProgressElapsed` 2114(`i18n.rs:9343-9347`); en `:2283-2286`, ko `:2266-2269`; 바쁨 `AskWorking` en `:901` "Working…"/ko `:886` "처리 중…", `FormSubmitting` en `:378`, `CheckingBreadth` en `:1169`, `WordingRequesting` en `:1230`, `WordingRecovering` en `:1235` | `crates/web/src/i18n*.rs` |
| test-kit: `SLOW_STAGES`·`MODEL_TIMEOUT` `:25-31`, 요청자 칸 `asked_question` `:43-59`(private-question만), `PacedStages` `:62-71`, `stage_hook` `:74-76`; 운영 hook `None` `main.rs:223-226` | `crates/server/src/test_model.rs` |
| 서버 시험 helper: `support/ask.rs`(`body`·`frames`·`answered`), 14.1 시험 `ask_progress_access.rs`(시험 hook `:158-159`) | `crates/server/tests/` |
| 세션 다시 읽기: 세 서버 함수 모두 성공 뒤 `owned_ai_session` + `session_payload`(`routes.rs:754-755`, `sharing.rs:250-251`, `wording_clarification.rs:84-85`) — 14.1 `read_back` 규칙을 그대로 쓸 수 있음 | — |
| 거절 문장의 화면 분류: `command::failure` `command.rs:39-52`(`"unavailable"`·`"Topic workbench unavailable"` → Unknown, 그 밖 → `Rejected(문장)`), 요약 폼 `FormRejected(text)` en `:307` "Not committed: {text}. Your inputs are retained.", 점검 `Rejected(_)` → `CheckNotRun`(`breadth_depth.rs:321-330`), 문구 `clarification_failure` `wording_suggestions.rs:31-45`(`NOT_RELATED`·`NO_WORDING`을 문장으로 구분, 모르는 문장 → `WordingUnknown`) | — |
| `AiSessionCommandError::Invalid(문장)`의 작업별 문장: 요약 "Evidence changed — regenerate before use"(`ai_session.rs:1021`), 점검 영역 검증 다섯(`breadth_depth.rs:32-56`), 문구 `NOT_A_PERSON`·`NO_WORDING`·`NOT_RELATED`(`wording_clarification.rs:31-33`, 쓰는 곳 `:211,:214,:248,:295`). `ai_session_failure`(`routes.rs:97-114`)는 `Invalid(reason)`을 그 문장 그대로 보낸다 | — |
| 한 패널 한 작업: `AssistantState.pending`(질문·요약·점검·세션 행동 중 하나라도), `private_facilitator.rs:130-155`; 요약 `sendable` `assistant_forms.rs:1114`, 점검 `breadth_depth.rs:450` | — |

**확인(HEAD) — 시험·e2e 의존(옮길 곳, 이름으로 다시 찾음).**

- 서버 시험이 세 서버 함수를 직접 부르는 곳: `breadth_depth_access.rs`(4곳, `:351-387`), `individualized_questions_access.rs:392`, `sharing_access.rs:554`, `wording_clarification_access.rs:224`(모든 시험이 쓰는 wrapper; `NOT_RELATED`·`NO_WORDING` 문장 단언 `:55-56`). 모두 `with_request_principal(…)` 모양 — 스트림 수집 helper로 옮긴다.
- application 호출 수(서명을 바꾸지 않고 `_with_progress`를 따로 두는 근거): `compose_summary(` 28곳/8파일, `check_breadth_depth(` 5곳/5파일, `suggest_wording_clarification(` 6곳/5파일(`rg -c`).
- e2e에서 세 엔드포인트의 **응답 본문**을 읽는 곳(옮길 대상): `support.ts` `runBreadthDepthCheck` `:2786-2803`(`response.json()`), `submitForm` `:1625-1680`(`response.text()`·`json()` — `endpointCommit("generate_sharing_summary")` 쓰는 `assistance-panel.spec.ts:468`, `sharing.spec.ts:147`, `sharing-defaults.spec.ts:435`), `breadth-depth.spec.ts` `runCheck` `:333-339`(`json()`)·`replay` `:181-185`(`"not found"` 문장, 두 응답 동일), `expert-and-checks.spec.ts:420-425`·`:533-543`(`loseNextResponse` 뒤 `JSON.parse(lost().text)` — `route.fetch` 본문은 읽힘, 디코드만 바꿈)·`:556-563`(`recovered.response.text()`·`json()`), `wording-clarification.spec.ts:75-90`(`confirmation.text()`·`json()`)·`:164-165`·`:175-177`(`replay` → `ok` false·`"request conflicts with current state"`)·`:181-182`·`:200-201`(`ok()` false·`"request denied"`)·`:210-211`·`:222-226`(`replay` 문장·동일성), `withdrawal.spec.ts:196-204`(`route.continue` 위조 + `response.text()` `"request denied"`), `individualized-questions.spec.ts:534`·`epic-facilitation-depth.spec.ts:278,:428`(`runBreadthDepthCheck` 경유). `ok()`만 보는 곳(그대로 통과 예상, narrow로 확인): `ai-stale.spec.ts:214-220`, `invariant-impact.spec.ts:285-287`, `epic-officialization.spec.ts:505-506`, `wording-clarification.spec.ts:64-68`(`route.fetch`).
- 14.1 helper(`support.ts:2030-2215`) 사용: `decodeAskFrames` 2파일 3곳, `askDirectly` 3파일 4곳, `askLayout` 2파일 5곳, `progressLine`·`progressLog` 2파일(`assistance-panel`, `objection-ai`, `progress-tracer`, `support`). `privateSession`은 질문 주소의 이름을 바꿔 `load_topic_ai_reflected` 주소를 만든다(`:2088-2103`) — 같은 `routes` 모듈이라 해시가 같기 때문이고, `sharing`·`wording_clarification` 모듈의 함수에서는 이 방법이 통하지 않는다(Dioxus 주소 해시는 모듈 경로, 14.1 K4 Notes).
- 등록·수치: `playwright.config.ts:5` `testMatch`(맨 앞 `overview-decision-usability.spec.ts`), README `:1321`(85 spec files, 267 tests), "AI session configuration and e2e" `:744`, 스트림 단락 `:819`, `progress-tracer.spec.ts` 설명 `:1390`.
- 문서: CONVENTIONS 패널 규약 `:405-430`(`:418-419` "`beside_submit`, the private question's only" — 이 엔트리가 거짓으로 만듦), 경험 게이트 보고 접두사 `:171-182`(`budget-`·`same-named-`·`task-`·`screen-measure-`; progress-tracer의 `layout-…`은 보고 접두사 아님). EXPERIENCE `:196` "AI 작업 진행"의 단계 예시는 14.1 (b) 그대로 정정 전이다(오케스트레이터 몫).

**바꾸지 않는 곳(읽기만).** `ModelPort`, `decide_*`, `CommitPort`, SSE(`server/src/sse/`), `MessageCodeWire`, `ai_session_failure`(비스트림 서버 함수들이 계속 씀), 12.24 패널 순서, 12.25 결정 영역 순서, `AppState`.

## Tasks & Acceptance

**Execution:** (소유 = 그 배치의 파일만; 한 checkout에 cargo·compose 하나; 다른 배치의 파일·시험을 고치지 않음 — 고칠 것이 보이면 멈추고 오케스트레이터에. 역할과 모델(S10): 빌더 A·B·C와 e2e 작업자 D는 구현 모델(coder/opus 계열), 리뷰 R은 구현자와 **다른** 모델 — 실제 배정은 오케스트레이터; 13.13 선례 "R은 구현자와 다른 모델".)

- [ ] **K1 — 등록 확장과 application 단계** (소유: 빌더 A) `crates/wire/src/progress.rs`(`JobKindWire`에 `ShareSummary`·`BreadthDepthCheck`·`WordingClarification`, `stages_of` 셋 모두 세 단계, `JobFailureWire`에 `EvidenceChanged`·`NotRelated`·`NoWording`(S4), 모듈 문서의 단계 표를 작업 일반 뜻 + 작업별 한 줄로, `Answered` 문서를 "기록된 결과"로; 시험 갱신), `crates/application/src/ports/progress.rs`(`StageHook::after_stage(job, stage, probe)` — S8), `crates/application/src/services/{ai_session.rs, breadth_depth.rs, wording_clarification.rs}`(`compose_summary_with_progress`·`check_breadth_depth_with_progress`·`suggest_wording_clarification_with_progress` + 원래 함수는 `&NoProgress` 위임; Design Notes "단계 진입점"), `crates/application/src/lib.rs`(re-export), 시험 `crates/application/tests/{ai_session.rs, breadth_depth.rs, wording_clarification.rs}`(Design Notes "시험 K1"). -- 계약 한 곳, 단계 위치.
  - 받아들임: `cargo fmt --check`; `cargo test -p ideapot-wire progress`; `cargo test -p ideapot-application --test ai_session --test breadth_depth --test wording_clarification --test individualized_questions`; `cargo clippy -p ideapot-wire -p ideapot-application --all-targets -- -D warnings`; `cargo clippy -p ideapot-web --features server --all-targets -- -D warnings`(StageHook 서명 변경이 web·server에 닿으므로 — 이 배치가 web `ask_progress.rs`의 hook 호출 한 줄과 server `test_model.rs`·`ask_progress_access.rs`의 hook impl 서명만 기계적으로 맞춘다); `cargo clippy -p ideapot-server --all-targets --features test-kit -- -D warnings`; wasm32 clippy; `cargo xtask experience-check`·`--self-test`. 새 시험 이름이 `running` 목록에 있다. 가드 G2·G4·G5·G12 관찰.
- [ ] **K2 — 서버 스트림·공유 모듈·test-kit** (소유: 빌더 B) `crates/web/src/ask_progress.rs` → `crates/web/src/job_progress.rs`(S2: 이름 바꿈과 일반화, 옛 이름 없음), `crates/web/src/lib.rs`(모듈), `crates/web/src/routes.rs`(`ask_topic_ai`·`check_topic_breadth_depth`의 응답), `crates/web/src/sharing.rs`(`generate_sharing_summary` 응답), `crates/web/src/wording_clarification.rs`(응답), `crates/web/src/machine_text.rs`(`EVIDENCE_CHANGED` 등 S4의 문장 상수 — 같은 바이트), 소비자 `send`만(`assistant_forms.rs` `SummaryRequest::send`·질문 `send_reporting`의 함수 이름, `breadth_depth.rs` `send`, `wording_suggestions.rs` spawn 안의 호출: 스트림을 끝까지 읽어 지금과 같은 결과 — 진행 보고는 K3), `crates/server/src/test_model.rs`(S8 probe·요청자 칸), `crates/server/tests/support/ask.rs` → `support/job.rs`(이름 바꿈, 쓰는 곳 모두), 새 `crates/server/tests/ai_jobs_progress_access.rs`(Design Notes "시험 K2"), 옮길 서버 시험 넷(`breadth_depth_access.rs`, `individualized_questions_access.rs`, `sharing_access.rs`, `wording_clarification_access.rs`, 그리고 helper 이름이 바뀐 `ask_progress_access.rs`와 14.1이 옮긴 다섯 파일의 import). -- 전달과 서버 소유 작업.
  - 받아들임: `cargo fmt --check`; `cargo test -p ideapot-server --test ai_jobs_progress_access --test ask_progress_access --test breadth_depth_access --test individualized_questions_access --test sharing_access --test wording_clarification_access --test attention_access --test expert_request_access`; `cargo test -p ideapot-server --features test-kit --bin ideapot-server test_model`; `cargo test -p ideapot-web --features server --lib job_progress`; 세 clippy(web server·wasm32·server test-kit); `cargo xtask experience-check`·`--self-test`. 찾기: `rg -n 'ask_progress|read_ask_stream|support::ask' crates` 0; `rg -n 'JsonStream|Streaming::spawn|spawn_pinned' crates` 0; `rg -n 'ip-test:' crates --glob '!crates/server/src/test_model.rs'` 0. 가드 G1·G3·G9·G11 관찰.
- [ ] **K3 — 진행 줄과 새 카탈로그 키** (소유: 빌더 C) `crates/web/src/job_progress.rs`(`stage_text`의 완전한 `match`에 세 작업; 공유 표시 컴포넌트 `ProgressLine`과 `use_waited`를 `assistant_forms.rs`에서 옮김 — Design Notes "표시"), `crates/web/src/assistant_forms.rs`(질문 줄을 `ProgressLine`으로 — 마크업 바이트 동일, `SummaryRequest::send_reporting`, `SummaryFormView`의 `beside_submit`·바쁨 라벨 `AskWorking`), `crates/web/src/breadth_depth.rs`(`send_reporting`, `BreadthFormView`의 `beside_submit`·바쁨 라벨 `AskWorking`), `crates/web/src/wording_suggestions.rs`(`ClarificationRequestState.progress`, 보고, `settle`·`reset`에서 비움, 요청·재확인 행의 줄과 `action-row--beside`, 두 바쁨 라벨 `AskWorking`, tick은 프레임 상태 쪽), `crates/web/src/form.rs`(필요할 때만: 다른 폼 렌더는 그대로), `crates/web/src/i18n.rs`·`i18n/en.rs`·`i18n/ko.rs`(S6: `ProgressAskContext`/`ProgressAskModel` → `ProgressContext`/`ProgressModel` 이름 바꿈, 새 키 2121–2123 — 세 바쁨 키는 이 배치에서 **지우지 않는다**(쓰는 곳만 없앰), 삭제·번호 당김은 K3r), `crates/web/src/locale_ssr_tests.rs`, `crates/web/src/controls.rs` 시험(CSS 규칙 쓰는 곳), `style/tailwind.css`(바꿀 것이 없을 것으로 봄 — 바꾸면 Notes에 근거). -- 화면.
  - 받아들임: `cargo fmt --check`; `cargo test -p ideapot-web --features server --lib -- job_progress assistant_forms breadth_depth wording_suggestions form controls i18n locale_ssr`, 그다음 `cargo test -p ideapot-web --features server --lib` 전체(수치를 Notes에); 두 clippy; `cargo xtask experience-check`·`--self-test`; `rg -n 'Msg::(CheckingBreadth|WordingRequesting|WordingRecovering)\b' crates/web/src --glob '!crates/web/src/i18n*'` 0(쓰는 곳 없음 — K3r의 전제). 가드 G6·G7·G8·G10 관찰.
- [ ] **K3r — 카탈로그 삭제와 번호 당김(기계적, 동작 변경 없음)** (소유: 빌더 C, K3 뒤 별도 커밋 단위로; `crates/web/src/i18n.rs`·`i18n/en.rs`·`i18n/ko.rs`만) 세 키 `CheckingBreadth`(1015)·`WordingRequesting`(1076)·`WordingRecovering`(1081)를 enum·`EXAMPLES`·`example_index`·en·ko·영어 고정 표(있으면)에서 지우고, `example_index`의 뒤 번호를 당긴다(1016–1075 −1, 1077–1080 −2, 1082–2123 −3 → 새 키 2118–2120, 끝 2120). 다른 줄은 건드리지 않는다. 작업 전 `i18n.rs`·`en.rs`·`ko.rs` 백업과 sha256. -- S5 삭제를 동작 변경과 분리.
  - 받아들임(빈틈 없음 검사 포함): `cargo fmt --check`; `cargo test -p ideapot-web --features server --lib i18n`(특히 `examples_cover_every_variant_exactly_once` — 0..N 연속·`EXAMPLES` 순서), 그다음 `--lib` 전체(수치가 K3와 같음 — 지운 키에 딸린 시험 행이 없으므로); 저장소 밖 검사 스크립트 `/tmp/ideapot-142-k3r/gapfree.sh`: (1) `example_index`의 `=> N,` 값을 정렬하면 정확히 `0..=2120`이고 중복·빈틈 0, 개수 = `EXAMPLES` 항목 수; (2) 백업과 새 파일에서 `example_index`의 변형 이름 순서 목록을 뽑아 비교하면 세 이름이 빠진 것 말고 같음; (3) `git diff --word-diff=porcelain -- crates/web/src/i18n.rs`의 바뀐 낱말이 지운 세 키의 줄과 `=> N` 숫자뿐, `en.rs`·`ko.rs` diff는 지운 세 줄뿐; `rg -n 'CheckingBreadth|WordingRequesting|WordingRecovering' crates` 0; 두 clippy; `cargo xtask experience-check`·`--self-test`. 실패하면 백업으로 되돌리고 멈춤(B4).
- [ ] **K3b — 이른 실제 브라우저 확인** (소유: e2e 작업자 D) `e2e/progress-all-jobs.spec.ts`(새: 시험 1–3 "배치"만 먼저), `e2e/support.ts`(S9의 helper 일반화 중 배치 측정에 필요한 몫: `progressLine`·`progressStatus`·`progressElapsed`·`progressLog`에 `base` 인자, `askLayout` → `progressLayout`과 그 호출 이전), `e2e/playwright.config.ts`(`testMatch` 맨 앞), `README.md`(스펙 목록 한 줄·수치 — 등록 몫만). **K3r 직후, 다른 e2e보다 먼저** `df -h /mnt/build` 뒤 `/tmp/ideapot-e2e-narrow.sh pg "progress-all-jobs.spec.ts"`를 돌려 세 컨트롤 × 1280×900·390×844·320×568 × 영어·한국어 측정표를 Notes에 적는다. 실패하면 K4로 가지 않고 K3 소유자에게(B3). -- 12.24·14.1 교훈(단위·CSS 시험이 배치 결함을 놓침).
  - 받아들임: `npm --prefix e2e run check:helpers`·`check:helpers:self-test`·`report:self-test`; 바꾼 TS `tsc --noEmit`(12.25 설정 `--target ES2024 --lib ES2024,DOM,DOM.Iterable --module nodenext --strict --skipLibCheck`) 0; `rg -c '"progress-all-jobs.spec.ts"' e2e/playwright.config.ts` = 1; 접두사 검사: `rg -n '\.attach\(' e2e`의 모든 attachment 이름 접두사 집합에서 `jobs-layout-`이 다른 어느 접두사로도 시작하지 않고 다른 어느 접두사도 `jobs-layout-`으로 시작하지 않음(확인(HEAD) 집합: `layout-`·`budget-`·`same-named-`·`task-`·`screen-measure-`), 그리고 `report:self-test` 통과; narrow PG `exit=0`과 측정표; 그다음 같은 스펙 Turso narrow `exit=0`.
- [ ] **K4 — e2e 나머지·이전·문서** (소유: e2e 작업자 D — 새 스펙 시험 4–7, `e2e/support.ts`, 옮길 스펙(Code Map 목록); 빌더 C — `README.md` 단락·스펙 설명, `CONVENTIONS.md`, `deferred-work.md` 새 절) Design Notes "새 스펙"·"e2e 이전"·"문서". -- 두 사용자 증명과 이전.
  - 받아들임: 정적 검사(K3b와 같음, 접두사 검사 포함); dummy env `--list`가 `Total: 274 tests in 86 files`(267 + 7, 85 + 1 — 실제 값으로 다시 계산)이고 K3b 목록과의 diff가 새 이름뿐; README 수치 같은 값; e2e 작업 전 `df -h /mnt/build`; narrow는 Verification "narrow" 목록대로 스펙 하나씩, **PG와 Turso 둘 다**(목록의 PG만 표시 제외). 15초 시간 초과 하나는 같은 백엔드 단독 1회 재실행으로 분류한다(통과 = 부하, 실패 = 결함 → 멈춤 B10).
- [ ] **O1 — EXPERIENCE 정정(오케스트레이터 작업, S11)** `_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md:196` "AI 작업 진행" 행의 단계 예시(맥락 조립, 전송, 응답 수신, 누락 관점 확인)를 구현한 세 단계(맥락 조립, 모델 대기, 확인과 저장)와 이 엔트리의 작업 범위(답변·요약·문구 제안·폭과 깊이 점검)로 고친다(14.1 deferred-work (b)). 빌더·e2e 작업자의 소유가 아니다. K4 뒤, R 전에.
- [ ] **R — 리뷰(구현자와 다른 모델, 세 렌즈: intent·security/privacy·UX/a11y)** (소유: 오케스트레이터 배정) 14.1 R141과 같은 범위: 결과 불명·이중 차감 경로, 단계와 마지막 재확인 사이 I/O, 진행 신호의 내용 부재, 거절 분류 바이트 동일, 배치·접근성. 수정은 해당 배치 소유자가, 가드와 함께. 결과는 Review Triage Log.
- [ ] **K5 — 전체 게이트** (소유: 메인 검증자) Verification "전체 게이트"·"가드"·"Manual". -- 완료 판정.
- [ ] 각 배치 — Implementation Notes(한국어)에 A8 preflight, 바꾼 파일, HEAD 이름과 다른 점, 계획 밖 결정, 가드 결과(백업 sha256), 명령·종료 코드·시간·로그 경로(`/tmp/ideapot-142-<batch>/`)를 적는다.

**Acceptance Criteria:**

- Given 가짜 모델과 세 작업 각각의 지연 표지, when 요청자가 `Run check`·`Generate summary`·`Suggest clearer wording …`을 누르면, then 그 컨트롤 옆 같은 행의 상태 줄이 그 작업의 단계 문구를 `ContextAssembly → ModelWait → Recording` 순서로만 보이고(기록된 변화가 이 순서의 부분열이고 끝이 `""`), 결과가 보인 뒤 줄이 비며, 포커스는 진행 줄로 가지 않는다.
- Given 세 작업의 응답을 `jobDirectly`로 받아 wire framing으로 읽으면, then 각 `Progress`의 키가 정확히 `elapsed_s, frame, job, schema_version, stage`, `job`이 그 작업의 종류이며 영역 이름·질문·문구·UUID 꼴이 없고, `Completed`가 정확히 한 번 마지막이다.
- Given 같은 사안(문구는 같은 결정 화면)을 연 다른 구성원, when 요청자가 세 작업을 하는 동안과 뒤에, then 그 구성원의 페이지 소스·접근성 트리·제목에 단계 문구·코드가 없고 세 서버 함수 POST가 0이다.
- Given 1280×900·390×844·320×568, 영어·한국어, when 진행 줄이 보이는 동안, then 시작한 컨트롤의 위·아래 끝이 누르기 전과 ±1px 안이고, 행이 감기지 않으며(`flex-wrap: nowrap`), 줄이 최대 두 줄로 컨트롤 높이 안이고, 패널 안 폼은 패널의 보이는 상자와 창 안, 문구 줄은 창 안이다.
- Given 각 작업의 `[ip-test:model-timeout]`, when 시작하면, then 진행 줄이 사라진 뒤 그 작업의 지금 실패 문장이 `role=alert`로 보이고, 입력·선택이 그대로이며, `Remaining questions`가 그대로이고, 표지를 지운 다음 요청은 결과를 받는다.
- Given 진행 중인 점검, when 요청자가 페이지를 다시 읽으면, then 다시 연 패널에 그 점검이 하나만 있고 잔여가 정확히 1 줄었으며 다시 읽은 뒤 `check_topic_breadth_depth` POST가 없다.
- Given 서버 시험, when 세 작업을 진행 스트림으로 실행하면, then ledger 증가가 진행 없는 같은 작업과 같고 `durable_doorbell` 울림이 늘지 않으며, 모든 모델 호출이 `ModelWait` 안에서 일어난다(`every_model_call_runs_under_model_wait`).
- Given 이의를 고른 질문, when `Ask privately`를 누르면, then `Ask privately` 옆에 질문의 세 단계가 보이고 `Selected objection: …` 줄은 그대로다.
- Given 전체 게이트, when 실행하면, then 모두 통과·경고 0이고, PG·Turso compose e2e 전체가 스택마다 `--list` 수만큼 통과한다.

## Implementation Notes

## Plan Change Log

- 2026-11-25 (계획 작성, 상태 `draft`): `tickets.py find 14.2`의 기본 경로 대신 epic 폴더의 이름 규칙(`story-progress-tracer-plan.md`)을 따라 `story-progress-all-ai-jobs-plan.md`로 썼고 frontmatter `ticket: '2'`로 엔트리 2와 잇는다. 호출 지점 넷을 HEAD `dbd810a`에서 다시 셌다(epic Notes와 일치). 계획 STOP S1–S11 열림. 계획 중 발견: (1) `Invalid(문장)`으로만 구분되는 거절(요약의 낡은 증거, 문구의 관련 아님·문구 없음)은 14.1의 `InvalidRequest` 대응으로는 화면 문장이 바뀐다 → S4. (2) 점검·문구의 바쁨 라벨(`Checking breadth and depth…` 27자, `Requesting an AI suggestion…` 28자, `Confirming your suggestion request…` 35자)은 14.1 측정의 320px 행 폭(약 225px, 14.1 Notes R141 표)에서 진행 줄이 들어갈 자리를 남기지 않는다 [INFERENCE: 글자 폭은 `Ask privately` 110.63px/13자에서 추정, 브라우저로 재지 않음] → S5. (3) `sharing`·`wording_clarification` 모듈의 서버 함수 주소는 `privateSession`의 이름 바꾸기로 만들 수 없다 → S9.
- 2026-11-25 (사용자 결정): 계획 STOP S1–S11을 모두 권장 기본값으로 확정했다 — S1 네 호출 지점(①은 e2e 확인만), S2 `ask_progress.rs` → `job_progress.rs` 일반화·alias 없음, S3·S4 작업 종류 셋과 거절 코드 셋(`EvidenceChanged`·`NotRelated`·`NoWording`)·새 단계 없음·framing·golden 무변경, S5 시작한 컨트롤 옆·바쁨 라벨 `Working…`·쓰이지 않는 세 키 삭제와 번호 당김(12.20 선례), S6 공유 두 문구 + 작업별 저장 문구 셋·`N s` 유지, S7 14.1과 같음, S8 hook에 작업 종류와 요청자 글·문구는 hook이 있을 때만 사안 제목·시간 초과 표지는 요청자 쪽 칸에서만, S9 새 스펙 하나 시험 일곱·접두사 `jobs-layout-`(모든 기존 접두사와 겹침 검사)·helper 이름 바꿈·본문 읽기 같은 강도 이전, S10 빌더 coder/opus·리뷰는 다른 모델 세 렌즈, S11 문서 + EXPERIENCE `:196`은 오케스트레이터. 결정을 frozen 블록 "사용자 결정"에 적고, STOP 절의 대안을 지우고 계획 단계 STOP을 닫았다(빌드 중 STOP B1–B10은 남김). 오케스트레이터 지시로 카탈로그 삭제·번호 당김을 별도 기계적 배치 **K3r**(빈틈 없음 검사 포함)로 떼어 K3 뒤·K3b 앞에 두었고(K3는 새 키를 2121–2123에 더하고 세 키의 쓰는 곳만 없앰), EXPERIENCE 정정을 오케스트레이터 작업 **O1**로 Tasks에 넣었다. 접두사 `jobs-layout-`이 기존 다섯 접두사와 겹치지 않음을 `rg -n '\.attach\(' e2e`(일곱 자리)로 확인했다. 상태를 `ready-for-dev`로 바꿨다. 배치 순서: K1 → K2 → K3 → K3r → K3b → K4 → O1 → R → K5.

## Review Triage Log

## Design Notes

**공유 모듈(S2, plan-only 이름).** `crates/web/src/job_progress.rs` 하나가 14.1 `ask_progress.rs`의 전부를 받아 작업 일반으로 넓힌다. 공유(작업이 모르는 것): 클라이언트 `read_job_stream(stream, on_progress) -> Result<AiSessionWire, ServerFnError>`(= `read_ask_stream`), `refusal_error`(S4 코드 셋 추가), `outcome_unknown`, `stage_text(job, stage)`; 서버 `job_stream(prepare) -> ByteStream`(magic → 사전 판정 거절은 `Completed(Refused)` 하나 또는 결과 불명 닫힘 → 아니면 `tokio::spawn(with_request_principal(…))`), `JobSink`(= `AskSink`: 프레임마다 `still_allowed`, 단조 `elapsed_s`, hook, `finish`), `read_back`, `served_failure`, `failure_code`(S4), `model_ports`. 작업별(서버 함수 옆이나 같은 모듈의 작은 impl): 사전 판정(지금 순서·지금 문장 → `served_failure`로 코드, 요약의 `"unavailable"`은 결과 불명), probe(S8), application `_with_progress` 호출. 모양은 빌더 B가 고르되 trait 하나(예: `JobRun { kind(), probe(), run(&self, &ports, &principal, &dyn JobProgress) }`)를 넘지 않는다 — 새 추상화 층이나 매크로를 만들지 않는다. 클라이언트 쪽 `JobKindWire` 대응은 `stage_text`의 완전한 `match` 한 곳이다(새 작업은 컴파일 오류로 강제).

**단계 진입점(K1, 확인(HEAD) 줄 — 빌더가 이름으로 확인).**

| 작업 | `ContextAssembly` | `ModelWait` | `Recording` | 그 앞에서 `Progress` 0으로 끝나는 거절 |
|---|---|---|---|---|
| 요약 `compose_summary` | 자료 가시성·제외 판정 루프(`ai_session.rs:1047-1068`) 뒤, `topic_content` 읽기(`:1069`) 전 | `ContextAssembler::share_summary`(`:1144-1153`) 직후, 재확인 스냅샷(`:1154`) 전 | `model.answer`(`:1179-1190`) 성공 직후 | 재생, 빈 선택 `Denied`, 예산, 세션·접근 `NotFound`, 낡은 차례 `Invalid`(`:1020`), 한도·정지, 승인, 자료 `NotFound`/`Denied` |
| 점검 `check_breadth_depth` | 정지 판정(`breadth_depth.rs:289-291`) 뒤, 내용 id 생성(`:292`) 전(14.1 질문과 같은 자리) | `breadth_depth_check` 조립(`:499-516`) 직후, 재확인(`:518`) 전 | `model.answer`(`:556-564`) 성공 직후 | 영역 검증 `Invalid`, 재생, 예산, 세션·접근, 한도, 승인, 정지 |
| 문구 `suggest_wording_clarification` | s1 버전·문구 판정(`wording_clarification.rs:289-298`) 뒤, 내용 읽기 전 | `ContextAssembler::wording_clarification`(`:403-416`) 직후, 재확인(`:418`) 전 | `model.answer`(`:453-461`) 성공 직후 | 사람 아님, 문구 없음, 세션·접근, 관련 아님, 재생, 예산, 한도, 승인, 정지, 낡은 버전 `Conflict`, 문구 없음 |

`entered`는 `JobKindWire`를 그 작업의 것으로 넘긴다. 위 자리 밖에서 `entered`를 부르지 않는다(가드 G2·G5·G12).

**거절 코드(S4).** `failure_code(AiSessionCommandError)`는 14.1 표 그대로이고 `Invalid(reason)`만 나눈다: 요약의 낡은 증거 문장 → `EvidenceChanged`, `NOT_RELATED` → `NotRelated`, `NO_WORDING` → `NoWording`, 그 밖 → `InvalidRequest`(점검의 영역 문장·`NOT_A_PERSON`·질문의 `unknown facilitation mode` — 화면 분류가 지금과 같음: 점검 `CheckNotRun`, 문구의 모르는 문장 → `WordingUnknown`, 질문 14.1 그대로). 서버 쪽 대응은 application의 문장 상수를 `machine_text`의 같은 바이트 상수와 비교하는 다리다(14.1 `served_failure`와 같은 종류, epic-locale-completion이 타입 분류로 없앤다 — deferred-work). 클라이언트 `refusal_error`는 새 코드를 지금 문장(`machine_text` 상수)으로 되돌린다. 단위 시험이 모든 `AiSessionCommandError` 변형 × 세 작업에서 "스트림 경로의 화면 분류 = 지금의 `ai_session_failure` 경로 분류"를 확인한다(14.1 `every_refusal_code_says_what_its_sentence_said` 확장).

**표시(S5, K3).** 공유 컴포넌트 `ProgressLine { base, progress: Option<ProgressShown>, waited: u32 }`가 14.1 마크업(`p#{base}-progress-line.form-progress > span#{base}-progress[role=status]{단계} + span.form-progress__elapsed{N s}`)을 그린다 — 질문(`base = "ask-ai"`)은 바이트 동일(기존 SSR 시험이 지킴). 점검(`breadth-depth`)·요약(`sharing-summary`)은 `FormShell`의 `beside_submit`, 문구(`wording-clarification`)는 요청 행(`:438`)에, 재확인 행이 보이는 동안(`unknown && retry`)은 재확인 행(`:464`)에 넣고 그 행에 `action-row--beside`를 준다. 상태 `span`은 진행이 없을 때도 비어 있게 있고(라이브 영역은 바뀌기 전부터 있어야 읽힘), 예산 정지 중에는 그리지 않는다(14.1). 바쁨 라벨은 진행을 보고하는 네 컨트롤 모두 `AskWorking`(S5). 경과 = 마지막 프레임 `elapsed_s` + 그 프레임 뒤 1초 tick(시계를 읽지 않음). tick은 작업 상태의 주인 쪽에서 돈다: 패널 폼은 패널이 숨겨질 뿐 내려가지 않으므로 폼 컴포넌트 [INFERENCE: `More private tools` 접기가 내용을 내리지 않는지 K3가 확인 — 내리면 tick을 `AssistantState` 쪽으로; 결정 지점, 사용자 질문 아님], 문구는 사안 프레임의 `use_suggestion_state`. 규칙: 화면에 있는 동안 경과는 줄지 않고 실제보다 크지 않다. 끝나면(`settle`·`reset`·generation 바뀜) 진행을 비운다.

**카탈로그(S6, plan-only 키).**

| 키 | index | 영어 | 한국어 |
|---|---|---|---|
| `ProgressContext`(옛 `ProgressAskContext`, 이름만 바꿈) | 2111 | `Gathering the topic context`(그대로) | `사안 맥락을 모으는 중`(그대로) |
| `ProgressModel`(옛 `ProgressAskModel`, 이름만 바꿈) | 2112 | `Waiting for the AI model`(그대로) | `AI 모델의 답을 기다리는 중`(그대로) |
| `ProgressSummarySaving` | 2121 → K3r 뒤 2118 | `Checking and saving the summary` | `요약을 확인하고 저장하는 중` |
| `ProgressCheckSaving` | 2122 → K3r 뒤 2119 | `Checking and saving the check` | `점검 결과를 확인하고 저장하는 중` |
| `ProgressWordingSaving` | 2123 → K3r 뒤 2120 | `Checking and saving the suggestion` | `제안을 확인하고 저장하는 중` |

`ProgressAskSaving`(2113)·`ProgressElapsed`(2114, `{seconds} s`/`{seconds}초` — 14.1 A4의 단위 풀어 쓰기는 하지 않음, S6)는 그대로다(K3r 뒤 둘 다 −3). K3는 새 키를 2121–2123에 더하고 `EXAMPLES`·`example_index`·en·ko·`assistance_english_equals_the_contract_sentences`를 함께 고친다. K3r는 S5대로 `CheckingBreadth`(1015)·`WordingRequesting`(1076)·`WordingRecovering`(1081)을 지우고 12.20 선례(`AttentionRetry` 삭제와 뒤 번호 당김, 커밋 `04c4971`, `i18n.rs` 약 1,500줄의 번호만 바뀐 diff)대로 당긴다. 표 밖 문장이 필요하면 B4.

**test-kit(S8, K1 서명 + K2 구현).** `StageHook::after_stage(&self, job: JobKindWire, stage: ProgressStageWire, probe: &str)`. probe는 그 작업의 **요청자 자신의 글**: 질문 = 질문 문장(14.1 그대로), 점검 = 요청 영역 이름들(줄바꿈으로 이음), 요약 = 고른 Q&A의 질문들(사전 판정에서 이미 읽은 세션 view의 차례에서 — 새 읽기 없음), 문구 = 요청자 글이 없으므로 hook이 있을 때만(`ai_stage_hook.is_some()`, 운영은 `None`이라 비용 0) 사안 **제목**을 읽어 넘긴다(요청자는 그 사안 구성원 — 사전 판정 통과 뒤). `[ip-test:slow-stages]`가 probe에 있으면 단계마다 1.2초. `[ip-test:model-timeout]`은 `purpose`마다의 요청자 칸에서만 찾는다(14.1 R141 F7 규칙): 질문 = `asked_question`(그대로), 점검 = 조립기의 영역 칸, 요약 = `Question: …` 줄들(답 줄은 아님), 문구 = 결정 문구 칸(요청자 글이 아니라 문구 작성자 글 — 고정물 전용이라 받아들이고 함수 문서·deferred-work에 적음). 칸 추출은 `context_assembler.rs`의 prompt 모양(예: 점검 머리 `:1071`, 요약 `:491`)을 읽어 정하고 시험으로 고정한다. 운영 조립은 hook `None`, OpenAI 어댑터는 표지를 모른다.

**시험 K1(application, 기록 sink + 고정 시계, 작업마다).** `<job>_passes_three_stages_in_order`, `<job>_refusals_before_authorization_enter_no_stage`(위 표의 거절 각각 → 기록 0), `<job>_replayed_command_enters_no_stage`, `<job>_model_failure_stops_after_model_wait`, `<job>_last_checks_before_the_model_call_follow_the_model_wait_report`(14.1 R2 가드의 일반화: 승인 철회를 sink 보고 중에 넣어 모델이 불리지 않음), `<job>_progress_adds_no_ledger_event`, 그리고 하나: `every_model_call_runs_under_model_wait`(네 서비스 각각, 모델 대역이 `answer` 안에서 sink의 마지막 단계가 `ModelWait`임을 단언 — 엔트리 2 "표시 없는 모델 호출이 없음"의 실행 증거). wire: `every_job_lists_its_stages_in_order`(완전한 `match`), `frames_have_the_exact_wire_shape`(새 종류·코드 포함).

**시험 K2(서버, `ai_jobs_progress_access.rs`, 시험 hook·고정 시계, 세 작업 매개).** 14.1 `ask_progress_access.rs`의 열 개를 세 작업으로: 요청자에게만 순서대로, 없는·남의 세션 바이트 동일, 예산·승인 거절 `Progress` 0, 실행 중 권한 상실, 판정 저장소 오류 → 결과 불명, 스트림을 버려도 commit, 모델 실패 → `AiUnavailable` 기록 0, ledger·doorbell 무증가, 숨은 자료만 다를 때 프레임 동일, 기록 뒤 다시 읽기 실패 → 결과 불명. 작업 고유: 문구 `NotRelated`·`NoWording`, 요약 `EvidenceChanged`, 요약 포트 없음 → `Completed` 없음. `job_progress.rs` 단위: 모든 오류 × 작업의 분류 동일, 조각 분할 읽기, 다른 버전 → `Unknown` 단계.

**시험 K3(web).** 작업마다: `<form>_progress_line_sits_beside_<control>`(SSR: 줄이 그 버튼과 같은 `.action-row.action-row--beside` 안, 버튼 뒤), `only_the_stage_is_announced`(공유 컴포넌트), `each_stage_says_its_catalog_sentence_in_both_locales`(작업 × 단계 + `Unknown`), `the_busy_label_is_working`(S5: 네 컨트롤 모두 `Working…`/`처리 중…`), `a_stream_without_completed_is_an_unknown_outcome`(점검·요약 `FormStatus::Unknown` 같은 command, 문구 `WordingUnknown` + retry 유지), `wording_progress_is_cleared_on_settle_and_reset`(generation 바뀐 뒤의 보고 무시), `the_question_line_renders_as_before`(질문 줄 바이트 비교), `locale_ssr_tests` 한국어 행.

**새 스펙 `e2e/progress-all-jobs.spec.ts`(S9, 영어, 가짜 모델, `tracer_owner`·`tracer_observer`, 시험 일곱).**
1. `the breadth and depth check shows its stages beside Run check without moving it, in English and Korean at 1280×900, 390×844 and 320×568` — 영역 이름에 `[ip-test:slow-stages]`. 14.1 시험 1의 단언 전부(`progressLayout` 한 프레임 측정, `expect.poll` 50ms, 고정 대기 없음).
2. `the summary shows its stages beside Generate summary …` — 표지 질문을 먼저 묻고(그 질문도 느림) 그 Q&A를 골라 요약.
3. `the wording suggestion shows its stages beside its request …` — 사안 제목에 표지(고정물), 결정 화면. 문구 줄은 창 안(패널 상자 단언 없음).
4. `another member sees no stage of any job` — 관찰자가 같은 사안의 패널과 결정 화면을 열고 `progressLog`(세 base) 기록 `[]`, `content()`·`ariaSnapshot()`·`title()`에 문구·코드(`ShareSummary`·`BreadthDepthCheck`·`WordingClarification`·`ContextAssembly`·`ModelWait`·`"Recording"`·`elapsed_s`) 없음, 관찰자 세 POST 0; 요청자 쪽은 `jobDirectly`로 세 작업의 프레임 키·종류 단언.
5. `a model timeout ends each job's progress as that job's own error with the input kept, and trying again works` — 세 작업 차례로.
6. `leaving during a check's progress does not cancel it` — `ModelWait`에서 `page.reload()`, `privateSession` poll로 점검 하나·잔여 −1, 다시 읽은 뒤 POST 0.
7. `an objection question shows the question's stages beside Ask privately` — `Ask AI about this objection` → 표지 질문 → 세 단계, `Selected objection` 줄 그대로.
측정 attachment 접두사는 `jobs-layout-`(확인(HEAD) 기존 접두사 `layout-`(`progress-tracer.spec.ts:172,185,210`)·`budget-`(`support.ts:816`)·`same-named-`(`:949`)·`task-`(`:2011`)·`screen-measure-`(`:2025`) 어느 것으로도 시작하지 않고 어느 것도 이것으로 시작하지 않음; 보고 접두사 규칙 CONVENTIONS :171-182). 새 `task-`·`screen-measure-` 보고 줄은 없다(S9). 질문 한도 전제: 시험마다 자기 사안, compose 기본 한도 10 안에서 차감 수를 센다.

**e2e 이전(같은 강도, K4).** helper(S9): `decodeAskFrames` → `decodeJobFrames`, `AskFrame` → `JobFrame`, `askDirectly` → `jobDirectly`(본문 그대로), 새 `jobRefusal(page, request, body)`(직접 POST → `Completed(Refused(code))` 코드), `askLayout` → `progressLayout(page, scope, base)`, `progressLine/Status/Elapsed/Log`에 `base`(기본 `"ask-ai"`), `privateSession`은 질문 요청 대신 페이지가 이미 보낸 `load_topic_ai_reflected` 요청 주소를 쓰는 모양으로(요약·문구 요청에서 주소를 못 만들기 때문; 페이지가 사안을 열 때 그 읽기를 보낸다는 것은 [INFERENCE] — K4가 확인, 안 되면 B5), 새 `jobSession(page, response, landing)`(화면 landing 뒤 `privateSession`), `submitForm`에 스트림 엔드포인트용 대기(`jobCommit(endpoint)`: 본문을 읽지 않고 결과를 `privateSession`으로). 옛 이름은 남기지 않고 모든 호출을 옮긴다. 자리별: `runBreadthDepthCheck`·`runCheck` → `jobSession`; `replay`로 문장·`ok` false를 보던 곳 → `jobRefusal`의 코드(`NotFound`·`Conflict`·`Denied`·`NotRelated`)와 두 응답 바이트 동일, 화면 문장 단언은 그대로; `JSON.parse(lost().text)` → `answeredSession(decodeJobFrames(lost().bytes))`; `confirmation.json()`·`recovered.response.json()` → 같은 command를 `jobDirectly`로 다시 보내 `Progress` 0 + `answeredSession`(차감 없음 — 재생); `withdrawal` 위조 → 위조 본문을 `jobDirectly`로 보내 `Refused(Denied)` + 기존 alert 단언. 목록 밖 자리가 나오면 같은 강도로 옮기고 Notes에(B5).

**문서(S11).** README: "AI session configuration and e2e"(`:744`)의 진행 단락(`:819` 근처)을 네 작업으로 — 컨트롤별 줄 자리, 바쁨 `Working…`, 세 서버 함수도 같은 스트림(거절은 `Completed`), 새 코드 셋, test-kit probe·표지 칸; 스펙 목록에 `progress-all-jobs.spec.ts` 설명과 수치(`:1321`). CONVENTIONS: `:418-419`의 "the private question's only"를 "every AI job's control: the question's `Ask privately`, the check's `Run check`, the summary's `Generate summary`, and the wording suggestion's request or confirmation"으로, 결정 화면 규약에 문구 줄 한 문장. deferred-work 새 절 「Deferred from: epic-facilitation-initiative 2 progress for all AI jobs」: 바뀐 것, S4 다리(epic-locale-completion), 문구 표지 칸의 한계, 버전 어긋남·리버스 프록시 사실이 세 엔드포인트로 넓어짐(파일럿 준비 2·11), 연결 예산(스트림 POST가 작업 동안 연결 하나를 잡음 — 패널 하나 + 문구 하나 + SSE + live 읽기, 13.13 6연결 교훈), 관측(전부 HTTP 200) epic-observability, 14.5 AD-10(세 작업도 성공 뒤 차감), A4 유지, EXPERIENCE `:196` 정정(오케스트레이터). 세션 가이드(`internal-use-1/session-guide.md`)는 바뀐 컨트롤 이름이 없어 바꾸지 않는다(확인: `rg 'Run check|Generate summary|Working…|AI suggestion'` 0건) — 바쁨 라벨이 바뀌어도 가이드는 그 라벨을 쓰지 않는다.

**규모.** `oversized` — wire 약 40줄(+시험 60), application 약 30줄 + 시험 약 600줄, web 공유 모듈 일반화 약 300줄 변경·작업별 약 3×80줄·표시 약 150줄·카탈로그 약 40줄 + 시험 약 500줄, K3r 번호 당김 약 1,500줄(기계적), server test-kit 약 120줄 + 시험 약 700줄, e2e 새 스펙 약 600줄 + helper 약 150줄 + 이전 약 12파일. 14.1보다 줄 수가 크지만 새 계약이 없다.

## Verification

메인 검증자가 배치 끝마다 실행한다. A8 preflight(`RUST_LOG=debug` → `env -u RUST_LOG`, `RUST_BACKTRACE`, `RUSTFLAGS`, `CARGO_TARGET_DIR=/mnt/build/cargo-magicpot` 상속, `IDEAPOT_*` 없음, `df -h /mnt/build`, `pgrep -a 'cargo|rustc'`·`docker ps`로 다른 실행 없음, `docker ps --filter name=ideapot-32-pg186`, `test ! -e target`)를 Notes에 적고, 첫 코드 변경 전 `git rev-parse HEAD`를 `baseline_revision`에 적는다. 로그 `/tmp/ideapot-142-<batch>/`, 파이프에는 `set -o pipefail`, 원래 명령의 종료 코드를 적는다. 모든 cargo는 `env -u RUST_LOG CARGO_TARGET_DIR=/mnt/build/cargo-magicpot`이고 한 번에 하나다.

**Commands:**

- 모든 배치 공통: `cargo fmt --check`; `cargo clippy -p ideapot-web --features server --all-targets -- -D warnings`; `cargo clippy -p ideapot-web --features web --target wasm32-unknown-unknown -- -D warnings`; `cargo xtask experience-check` -- `0 violations`; `cargo xtask experience-check --self-test` -- `19 rules each found …`.
- K1·K2·K3·K3r·K3b·K4: Tasks의 "받아들임"(K3r의 빈틈 없음 검사 포함).
- 호출 지점 대조(시작·끝): `rg -n '\.answer\(ModelRequest' crates/application/src` -- 정확히 4줄, 각 줄이 `*_with_progress` 함수 안(끝: `ask_question_with_progress`, `compose_summary_with_progress`, `check_breadth_depth_with_progress`, `suggest_wording_clarification_with_progress`); `rg -n 'impl ModelPort for' crates/*/src` -- `OpenAiModel`·`TestModel` 둘; 세 서버 함수가 `ByteStream`을 돌려줌(`rg -n 'ByteStream' crates/web/src/routes.rs crates/web/src/sharing.rs crates/web/src/wording_clarification.rs`).
- 찾기(끝): `rg -n 'JsonStream|Streaming::spawn|spawn_pinned' crates` 0; `rg -n 'progress|ProgressFrame|JobKind' crates/server/src/sse` 0; `rg -n 'ip-test:' crates --glob '!crates/server/src/test_model.rs'` 0; `rg -n 'serde_json::Value|#\[allow' $(git diff --name-only <baseline_revision> -- crates)`의 새 줄 0.
- **이른 실제 브라우저(K3b, 다른 e2e보다 먼저):** `df -h /mnt/build`; `/tmp/ideapot-e2e-narrow.sh pg "progress-all-jobs.spec.ts"` -- 시험 1–3 통과, 측정표(컨트롤 위·아래 전후, 행 wrap, 줄 상자·줄 수, 패널 상자, 창)를 Notes에. 실패하면 멈추고 K3로(B3). 통과하면 Turso 같은 명령.
- **narrow(K4, 스펙 하나씩, 인자 하나 = 그 파일, PG와 Turso 둘 다 — `(PG)` 표시는 PG만):** `progress-all-jobs.spec.ts`, `progress-tracer.spec.ts`, `private-panel-usability.spec.ts`, `objection-ai.spec.ts`, `breadth-depth.spec.ts`, `individualized-questions.spec.ts`, `epic-facilitation-depth.spec.ts`, `expert-and-checks.spec.ts`, `wording-clarification.spec.ts`, `withdrawal.spec.ts`, `assistance-panel.spec.ts`, `sharing.spec.ts`(셋째 인자 `with-sharing` → `sharing-defaults`), `epic-officialization.spec.ts`, `experience-gate.spec.ts`, `work-mode.spec.ts`(문구 요청의 held 상태), 그리고 (PG) `ai-stale`, `invariant-impact`, `answer-reuse`, `expert-response`, `attachments`, `objection`, `offline-records`, `online-material`, `access-boundary`, `facilitation-mode`, `kf2-demo`, `partial-perspective`, `expert-request`(세 엔드포인트나 질문을 쓰는 스펙, `rg -l` 목록). 각 로그 `exit=0`. 한 번 난 15초 시간 초과는 같은 백엔드 단독 1회 재실행으로 분류(통과 = 부하 아티팩트로 Notes에, 실패 = B10).
- 정적: `npm --prefix e2e run check:helpers`(`0 violations in 86 spec files`)·`check:helpers:self-test`·`report:self-test`; `tsc --noEmit`(12.25 설정, 바꾼 TS); `rg -c '"progress-all-jobs.spec.ts"' e2e/playwright.config.ts` = 1, `rg -c 'progress-all-jobs.spec.ts' README.md` ≥ 1; dummy env `--list` = README 수치.
- 전체 게이트(K5): `df -h /mnt/build` 뒤 `LOG_DIR=/tmp/ideapot-142-gates STAGES="fmt clippy workspace_test pg_ignored conformance xtask_verify wasm_build wasm_clippy license" /tmp/ideapot-32-gates.sh` -- `summary.tsv` 모두 0; 추가로 `cargo clippy --workspace --all-targets --features ideapot-adapters/pg,ideapot-adapters/turso -- -D warnings`, `cargo test -p ideapot-server --features test-kit --bin ideapot-server test_model`, `cargo xtask experience-check`·`--self-test`; 그다음 `df -h /mnt/build`(필요하면 `docker builder prune -af`) 뒤 `LOG_DIR=/tmp/ideapot-142-e2e STAGES="e2e_pg e2e_turso" /tmp/ideapot-32-gates.sh` -- 스택마다 `--list` 수만큼 통과(전체 약 30분 PG·25분 Turso, 13.13 측정; 짧은 마감 없음).
- 끝: `test ! -e target`; `git diff --name-only <baseline_revision>`와 새 추적 안 된 파일이 Tasks 소유 목록 + 이 계획뿐(`docs/devcontainer-host-browser.md`는 손대지 않음); `git diff --name-only <baseline_revision> -- crates/domain crates/adapters crates/kernel migrations` 빈 출력; `.hex`·`wire_envelope.json` 변경 0; `docker compose ls -a`에 남은 e2e 프로젝트 없음, `ideapot-32-pg186` Up.
- **가드**(하나씩 바꾸고 이름 붙인 시험의 실패를 관찰한 뒤 백업으로 복원, `sha256sum -c`로 바이트 확인, 실패 시험 이름·로그를 Notes에; 변형은 edit 도구로):
  - **G1** `JobSink`의 `still_allowed`를 `true`로 → `ai_jobs_progress_access`의 세 작업 `access_lost_mid_run_stops_further_stages` 실패.
  - **G2** 한 작업(예: 요약)의 `ContextAssembly`를 승인 판정 앞으로 → 그 작업의 `refusals_before_authorization_enter_no_stage`와 서버 `budget_and_approval_refusals_send_no_progress` 실패.
  - **G3** spawn한 작업을 수신자가 닫히면 `abort`(14.1 G3과 같은 변형) → `dropping_the_stream_does_not_cancel_the_commit`(세 작업) 실패.
  - **G4** 한 작업의 `ModelWait` 보고 제거 → `every_model_call_runs_under_model_wait`와 그 작업의 단계 순서 시험 실패.
  - **G5** 한 작업의 `Recording`을 `ModelWait` 앞에서 → 단계 순서 시험 실패.
  - **G6** 점검의 진행 줄을 `beside_submit` 대신 폼 children 끝으로 → `breadth_progress_line_sits_beside_run_check` + e2e 시험 1 실패.
  - **G7** 공유 `ProgressLine`에서 경과를 `role=status` 안으로 → `only_the_stage_is_announced` + e2e 시험 1–3 실패.
  - **G8** 문구 `settle`에서 진행을 비우지 않음 → `wording_progress_is_cleared_on_settle_and_reset` + e2e 시험 3 실패.
  - **G9** `failure_code`에서 `NOT_RELATED`를 `InvalidRequest`로 → 단위 분류 시험 + `wording_clarification_access`의 관련 아님 시험 + `wording-clarification.spec.ts`의 관련 아님 단언 실패.
  - **G10** `read_job_stream`에서 `Completed` 없는 끝을 성공으로 → `a_stream_without_completed_is_an_unknown_outcome` 실패.
  - **G11** 시간 초과 표지를 점검 prompt 전체에서 찾음 → `only_the_requesters_own_text_carries_the_timeout_marker`(작업별) 실패.
  - **G12** 한 작업의 `ModelWait` 보고를 승인 재확인 뒤(모델 직전)로 → 그 작업의 `last_checks_before_the_model_call_follow_the_model_wait_report` 실패.
  - e2e 가드는 G6·G7·G8을 PG에서 새 스펙 이름으로 돌린다(G1·G3·G9의 서버 쪽은 서버 시험으로 관찰).

**Manual checks:**

- PG compose 앱에서 1280×900·390×844·320×568·한국어로 세 작업을 표지와 함께 실행하고, 줄이 각 컨트롤 옆에 있고 컨트롤이 움직이지 않으며 경과가 1초마다 오르고, Chrome 접근성 창에서 각 `#{base}-progress`가 `status`(polite)이고 경과는 그 밖임을 확인한다(측정은 저장소 밖). 결과를 Notes에.

## STOP 항목

**계획 단계: 닫힘**(사용자 결정 2026-11-25, Plan Change Log). S1–S11의 내용은 frozen 블록 "사용자 결정". 열린 사용자 질문은 없다. 남은 불확실성은 빌드 중 결정 지점이다: `More private tools` 접기가 폼을 내리는지(K3 — tick 자리), 페이지가 사안을 열 때 `load_topic_ai_reflected`를 보내는지(K4 — `privateSession` 주소, 안 되면 B5), Dioxus가 위치 인자 넷의 서버 함수에서 `ByteStream`을 돌려주는지(K2 — B2), 실제 줄 폭(K3b — B3), test-kit 요청자 칸 추출(K2 — 시험으로 고정).

**빌드 중 발견하면 멈추고 보고(괄호 안이 기본값):**

- **B1 — 경계 밖 변경이 필요해진다**(`domain`·`adapters`·이벤트·ledger·권한 판정·마이그레이션, `MessageCodeWire`·`ModelPort`·`ModelError`, `AppState` 모양, framing·golden). (멈춤.)
- **B2 — Dioxus가 세 서버 함수의 `Result<ByteStream, ServerFnError>`를 받지 않거나**(특히 위치 인자 넷의 `generate_sharing_summary`), 응답이 모여 한 번에 오거나, 오류가 상태 코드로 나간다 [INFERENCE: 14.1 `ask_topic_ai`와 같은 매크로 경로라 될 것으로 봄]. (멈춤, 증거와 함께.)
- **B3 — 진행 줄이 컨트롤 옆에서 두 줄 안에 들지 않거나 컨트롤이 움직이거나 행이 감긴다**(어느 창·언어든). (멈춤, 측정과 함께 — S5 재결정.)
- **B4 — 카탈로그 표 밖의 문장이 필요하다.** (멈춤; 승인 뒤 다음 번호.)
- **B5 — 옮길 e2e가 목록 밖에 있거나 같은 강도로 옮길 수 없다**(옛 JSON 본문 자체를 단언, `privateSession` 주소를 얻을 수 없음). (a) 같은 강도로 옮기고 Notes에 — 기본; (b) 뜻이 옛 동작을 요구하면 멈춤.
- **B6 — 어떤 거절의 화면 분류나 문장이 지금과 달라진다**(S4 표 밖의 `Invalid` 문장 발견 포함). (멈춤.)
- **B7 — 등록·수치 불일치**(`--list`에 새 이름 없음, 수치가 README와 다름). (고치고 다시 확인, 원인을 Notes에.)
- **B8 — `experience-check`가 새 요소(진행 줄, 빈 상태 영역)를 위반으로 본다.** (멈춤.)
- **B9 — 실행 규칙을 지킬 수 없다**(`/mnt/build` 부족이 prune 뒤에도, compose 프로젝트 겹침, `ideapot-32-pg186` 꺼짐). (멈춤; 디스크는 `mnt-build-maintenance`.)
- **B10 — 단독 재실행에서도 실패하는 시간 초과, 또는 수정이 단언 약화·한도 증가 없이 안 됨.** (멈춤.)

**위험.**
1. 거절 분류 회귀: 세 서버 함수의 오류가 문장에서 코드로 바뀐다. S4와 "모든 오류 × 작업" 단위 시험, B6로 지킨다.
2. e2e 이전 범위가 넓다(약 12스펙 + helper 이름 바꾸기, `submitForm`·`replay` 같은 공용 helper 경로). 같은 강도 원칙과 자리별 목록, PG·Turso narrow 둘 다로 막는다. 공용 helper를 바꾸므로 목록 밖 스펙도 PG narrow 대상이다.
3. 좁은 창 배치: 바쁨 라벨을 `Working…`로 바꾼 것(S5)이 전제다. K3b가 다음 배치의 문이다.
4. 연결 예산: 스트림 POST는 작업 동안 연결 하나를 잡는다(최장 약 60초). 한 페이지에 패널 작업 하나 + 문구 하나 + SSE + live 읽기 — 13.13의 6연결 교훈에 닿을 수 있다 [INFERENCE: HTTP/1.1 기준, 측정하지 않음]. 새 동시 작업을 허용하지 않고(패널 `pending`), deferred-work에 적는다.
5. 버전 어긋남·리버스 프록시(14.1 R141 F5)가 세 엔드포인트로 넓어진다 — 캐시된 옛 클라이언트는 결과 불명을 보고, 그 사이 서버는 commit·차감한다. 파일럿 준비 2·11의 점검 대상에 더한다.
6. 문구 test-kit 표지가 요청자 글이 아니라 사안 제목·결정 문구에 있다 — 고정물 전용, 운영 hook `None`. `rg` 확인과 `main.rs` cfg로 지킨다.
7. 카탈로그 번호 당김(K3r)은 약 1,500줄 기계적 diff다 — K3r의 빈틈 없음 검사와 word-diff 검사, 리뷰가 번호 외 변경이 없는지 본다.
8. 시간: 전체 e2e PG 약 30분·Turso 약 25분, narrow 약 30회(스펙당 빌드 포함 5–10분) — 한 checkout 직렬.

**의존 이름(모두 확인(HEAD) `dbd810a`; plan-only는 표시).**
- application: `ask_question_with_progress` `ai_session.rs:321`, `compose_summary` `:938`, `check_breadth_depth` `breadth_depth.rs:186`, `suggest_wording_clarification` `wording_clarification.rs:187`, `AiSessionModelPorts`, `AiSessionCommandError`, `ports::progress::{JobProgress, NoProgress, StageHook}` `ports/progress.rs`, `BREADTH_DEPTH_CHECK_PURPOSE`, `BREADTH_DEPTH_PROMPT_PREFIX` `context_assembler.rs:13`.
- wire: `progress::{PROGRESS_MAGIC, MAX_FRAME_BYTES, MAX_UNFRAMED_BYTES, JobKindWire, ProgressStageWire, stages_of, JobFailureWire, JobOutcomeWire, ProgressFrameWire, encode_frame, ProgressDecoder}` `progress.rs`, `BreadthDepthCheckRequestWire`, `WordingClarificationRequestWire`, `AiSessionWire`.
- web: `ask_progress::{refusal_error :34, stage_text :79, read_ask_stream :99, ask_stream :235, served_failure :183, failure_code :199, read_back :390, model_ports :400, AskSink :418}`, `routes::{ai_session_failure :97, owned_ai_session, session_payload, ask_topic_ai :671, check_topic_breadth_depth :680}`, `sharing::generate_sharing_summary :193`, `wording_clarification::suggest_wording_clarification :19`, `form::{FormShell :1634, FormRequest :1759, FormModel :1932, settle :2218, drive :2417, ProgressShown :1751}`, `assistant_forms::{use_waited :147, AskFormView :353, AskForm :485, SummaryFormView :1004, SummaryForm :1089}`, `breadth_depth::{BreadthFormView :311}`, `wording_suggestions::{clarification_failure :31, ClarificationRequestState :79, settle :117, use_suggestion_state :177, WordingClarifications :369}`, `private_facilitator::AssistantState :121`, `command::failure :39`, `workbench::AskAiAboutObjection :422`.
- server: `test_model::{SLOW_STAGES, MODEL_TIMEOUT, asked_question :43, PacedStages :62, stage_hook :74}`, `main.rs:223-226`, `tests/support/ask.rs`, `tests/ask_progress_access.rs`.
- e2e: `support.ts` `submitForm :1625`, `endpointCommit :1735`, `replay :1879`, `decodeAskFrames :2039`, `answeredSession :2063`, `askDirectly :2074`, `privateSession :2088`, `askSession :2107`, `askRefusal :2121`, `progressLine`, `progressLog :2158`, `askLayout :2189`, `responseText :2218`, `readyResponse :2236`, `runBreadthDepthCheck :2789`, `suggestWording :3517`, `recoverWordingSuggestion :3508`, `countPosts :4116`, `loseNextResponse :4302`; `playwright.config.ts:5`.
- 저장소 밖: `/tmp/ideapot-e2e-narrow.sh`, `/tmp/ideapot-32-gates.sh`.
- plan-only: `web::job_progress::{read_job_stream, job_stream, JobSink, ProgressLine}`, `JobKindWire::{ShareSummary, BreadthDepthCheck, WordingClarification}`, `JobFailureWire::{EvidenceChanged, NotRelated, NoWording}`, `compose_summary_with_progress`, `check_breadth_depth_with_progress`, `suggest_wording_clarification_with_progress`, `StageHook::after_stage(job, stage, probe)`, `Msg::{ProgressContext, ProgressModel, ProgressSummarySaving, ProgressCheckSaving, ProgressWordingSaving}`, `ClarificationRequestState.progress`, `#breadth-depth-progress-line`, `#sharing-summary-progress-line`, `#wording-clarification-progress-line`, `server/tests/{ai_jobs_progress_access.rs, support/job.rs}`, `e2e/progress-all-jobs.spec.ts`, support `decodeJobFrames`·`JobFrame`·`jobDirectly`·`jobRefusal`·`jobSession`·`jobCommit`·`progressLayout`, attachment `jobs-layout-…`.
