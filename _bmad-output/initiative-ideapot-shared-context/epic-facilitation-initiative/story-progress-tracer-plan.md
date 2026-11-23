---
title: '진행 상태 tracer: 비공개 질문 하나에 단계와 경과 표시'
type: 'feature'
ticket: '1'
created: '2026-11-23'
status: 'ready-for-dev'
baseline_revision: ''
route: 'full'
route_source: 'auto'
risk: 'high'
review: ''
review_source: ''
lenses_ran: []
review_loop_iteration: 0
followup_review_recommended: false
context:
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-facilitation-initiative/epic-facilitation-initiative.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-facilitation-initiative/tickets.toml'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/architecture-ideapot-shared-context/architecture-ideapot-shared-context.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/DESIGN.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/deferred-work.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-experience-conformance/story-private-panel-usability-plan.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-experience-conformance/story-correctness-fixes-plan.md'
warnings: ['oversized']
deferred: []
---

표기: **"확인(HEAD)"**는 커밋 `5257b68187a99803da1d09ae0fbccaeaf9580e4d`(브랜치 `feat/epic3-inputs-and-change`, 12.24 닫힘)에서 `rg`·읽기로 확인한 이름과 줄이다. **"crate 소스"**는 cargo registry의 `dioxus-fullstack-0.7.9`·`dioxus-fullstack-macro-0.7.9`·`tokio-util-0.7.18`(Cargo.lock의 `dioxus*` 0.7.9 확인)를 읽은 것이다. **"plan-only"**는 이 엔트리가 새로 만드는 이름이다. 줄 번호는 길잡이이고 찾을 때는 이름으로 찾는다. 선행 `after = ["12.9", "12.12", "12.13", "12.24"]`는 모두 `done`이다(`tickets.py find`). `tickets.py find 14.1`은 이 파일을 가리킨다(frontmatter `ticket: '1'`, `join_plans` `tickets.py:408-422`, 12.23·12.24와 같은 방식). 계획 STOP D1–D10은 사용자 결정(2026-11-23, 모두 권장 기본값)으로 닫혔다 — intent-contract "사용자 결정". 저장소 밖 근거는 없다.

<intent-contract>

## Intent

**Problem:** 비공개 AI 질문(`Ask privately`)은 요청 하나가 맥락 조립·모델 호출(OpenAI 어댑터 시간 제한 60초, `adapters/src/llm.rs:34`)·검증과 저장을 다 끝낼 때까지 아무것도 보이지 않는다. 버튼만 `Working…`(`en.rs:901`)이 된다. E1(`epic-facilitation-initiative.md:23`)과 아키텍처 "진행 상태" 행(`architecture-…md:170`), EXPERIENCE "AI 작업 진행"(`EXPERIENCE.md:196`)은 요청자에게만, 그 요청의 응답 스트림으로, 서버가 실제로 지난 단계의 닫힌 코드와 경과를 텍스트로 알리라고 한다. 이 저장소는 Dioxus fullstack 0.7.9의 스트림 응답을 아직 쓰지 않는다(`rg 'JsonStream|TextStream|ByteStream|Streaming' crates` 0건).

**Approach:** `wire`에 버전 있는 프레임 union 하나(`Progress` 여러 번 + 정확히 한 번의 `Completed`)와 단계 registry를 둔다. `application`의 `ask_question`은 실제 단계 경계 세 곳에서 진행 port를 부르고, 나머지 동작(차감 시점 포함)은 바꾸지 않는다. `ask_topic_ai` 서버 함수는 같은 이름과 같은 요청으로 프레임 스트림을 돌려준다. 실제 작업은 응답 소비와 따로 서버 런타임에 spawn되고, 프레임마다 AD-8을 다시 판정한다. `web`은 프레임을 읽어 `Ask privately` 옆에 카탈로그 단계 문구(`role="status"`)와 경과를 보이고, 끝나면 지금의 성공·실패·결과 불명 경로로 넘긴다. test-kit 가짜 모델에 단계 지연·시간 초과 표지와 단계 hook을 더하고, 서버 시험과 두 사용자 e2e로 확인한다. 구체 모양은 아래 "사용자 결정" D1–D10이다.

## Boundaries & Constraints

**Always:**

- **경계(epic Boundaries `epic-facilitation-initiative.md:40-44` "AI 세션과 모델 호출 경로, S-03의 해당 표시").** 바꾸는 곳은 `crates/wire`(새 모듈 `progress` 하나), `crates/application`(`ai_session` 서비스의 단계 호출과 새 진행 port), `crates/web`(`ask_topic_ai`의 응답, 질문 폼의 진행 줄, 폼 틀의 선택 slot·진행 상태, 카탈로그, CSS), `crates/server`(test-kit 가짜 모델·hook 연결, 시험), `e2e/`, 문서(`README.md`, `CONVENTIONS.md`, `deferred-work.md`)뿐이다. `AppState` 새 필드 때문에 생기는 생성 자리 39곳(`server/src/main.rs` 하나 + `server/tests` 38파일)의 한 줄 추가는 기계적 변경으로 포함한다(D9). 이 밖이 필요하면 STOP B1.
- **진행 신호(아키텍처 `:170`).** `Progress` 프레임에는 `schema_version`·작업 종류·닫힌 단계 코드·경과(정수 초)만 있다. 질문·답·문장·기록 식별자·대기 이유·후보별 단계·반복은 없다. 단계 문구는 `web` 카탈로그가 고른다(영어·한국어). 진행 신호는 ledger·`ContentStorePort`·SSE(AD-15)·로그 본문에 가지 않고 요청자의 응답에만 간다.
- **AD-8 프레임마다.** 첫 `Progress`는 `ask_question`의 최초 인가·한도·승인 판정을 지난 뒤에만 나간다(`ai_session.rs:379-418`). 없는 세션과 남의 세션은 같은 거절(`Completed(NotFound)`, `Progress` 0)이다. 프레임을 보내기 직전마다 `AccessService::session_access`로 다시 판정하고, 권한을 잃으면 그 뒤 단계를 보내지 않고 식별자 없는 `Completed(NotFound)` 하나로 닫는다. `Completed`의 세션 내용은 기존 `session_payload`의 AD-8 재판정(`routes.rs:271-279`)을 거친다.
- **서버 소유 작업.** 작업은 응답 소비와 독립된 `tokio::spawn`(서버 런타임)이다. 수신자가 끊겨도 commit 경로는 취소되지 않는다. `Completed` 없이 끊기면 화면은 지금의 결과 불명(`FormStatus::Unknown`, `en.rs:308` "Outcome unknown … the same request is reused")으로 보이고, 같은 command 재전송이 idempotency로 결과를 돌려받는다(`ai_session.rs:364-378`).
- **차감은 그대로(D78, 14.5가 정함).** 성공 뒤 차감(`decide_ask` `ai_session.rs:692-693`, commit `:738-772`)과 command 정체성은 바꾸지 않는다. `AskFail*`의 "No question was used"는 계속 참이다(deferred-work 12.24 절 "14.5용 AD-10 조정 기록").
- **12.24 패널 틀.** 1280×900에서 보이는 패널 452px(패널 y 424–876, `Ask privately` y 814–860, 12.24 계획 Fix24Layout 측정 표)과 `Ask privately`가 그 상자·창 안에 있다는 단언(`private-panel-usability.spec.ts:106`·`:319`·`:416-430`, `controls.rs:1483` `the_panel_keeps_its_ask_within_a_laptop_window`)을 진행 중에도 지킨다. 진행 줄은 `Ask privately`를 밀지 않는다(D3). 포커스를 옮기지 않는다.
- **카탈로그.** 새 사용자 문장은 모두 `Msg`(영어·한국어)다. 새 index는 **2111부터 연속**이다(확인(HEAD): 마지막 `Msg::ModeHelp => 2110`, `i18n.rs:9305`, `// <12.24>` 묶음, `=> 2111` 없음). 기존 문장은 바꾸지 않는다.
- **e2e.** 영어로 쓴다. 구조 선택자는 `e2e/support.ts` helper만 쓴다. 고정 시간 대기와 한 번만 거는 `page.route`로 타이밍을 맞추지 않는다(live-updates 플레이크의 원인, deferred-work 12.24 절 "플레이크 원인 규명"). 지연은 서버 쪽 test-kit 표지로만 만든다. 새 스펙은 `e2e/playwright.config.ts` `testMatch`(목록 맨 앞)와 README 스펙 목록·수치에 등록하고 이름으로 돌린다.
- **cargo·e2e.** 컨테이너의 `CARGO_TARGET_DIR`(`/mnt/build/cargo-magicpot`)를 상속하고(AGENTS.md, `/tmp/ideapot-32-gates.sh:7-8`) 한 번에 하나만 돌린다. `env -u RUST_LOG`로 실행한다. bare `cargo clean`은 금지다. 배치 순서는 K1 → K2 → K3 → K3b(이른 실제 브라우저 확인) → K4 → K5다. 배치마다 끝 명령이 통과해야 다음으로 간다.

**Never:** 도메인·이벤트·ledger·projection·마이그레이션·권한 판정 규칙 변경. golden `.hex`(`crates/domain/tests/golden/` 151개)와 `crates/wire/tests/golden/wire_envelope.json` 변경. `MessageCodeWire` 변형(D6). `ModelPort` 서명·`ModelError` 변형(D7). `JsonStream`·`Streaming::spawn`(D1). 차감 시점·방식. 다른 세 모델 호출(요약, 폭과 깊이 점검, 문구 명료화, `epic-…md:68`)의 진행 표시(14.2). 서버가 만든 기존 거절 문장의 코드 전달(epic-locale-completion). SSE·폴링·별도 진행 endpoint·WebSocket. 비스트림 `ask_topic_ai`를 남기거나 새 이름의 질문 서버 함수를 더하기(D5). `ConnectorImport` 등 쓰는 곳 없는 작업 종류(D10). `serde_json::Value`. 새 `#[allow(...)]`. `std::time::Instant`(clippy 금지 목록 `clippy.toml`, 경과는 `ClockPort`로 잰다). 시험 약화(부분 일치로 풀기, 단언 삭제). `docs/devcontainer-host-browser.md`(사용자의 커밋 안 된 변경이 있음).

## 사용자 결정(2026-11-23, 계획 STOP D1–D10, 모두 권장 기본값)

- **D1 전송.** `#[server] ask_topic_ai(request) -> Result<ByteStream, ServerFnError>`(Dioxus `Streaming<Bytes>`)이다. `wire`가 framing(시작 magic + 프레임마다 4바이트 길이 + JSON)을 소유하고, 조각 경계를 넘어 버퍼하는 디코더도 `wire`에 둔다. `JsonStream`은 쓰지 않는다(근거는 Design Notes "전송 근거"). 작업은 `tokio::spawn`으로 서버 런타임에서 돈다.
- **D2 단계.** 닫힌 코드 셋이다. `ContextAssembly`(인가 뒤 조립과 호출 직전 재확인, `ai_session.rs:419-629`), `ModelWait`(`:630-641`), `Recording`(호출 뒤 재확인·검증·차감·commit, `:642-772`). EXPERIENCE `:196`의 예시 단계("전송, 응답 수신", "누락 관점 확인")와의 차이는 deferred-work에 적고, 문서 정정은 오케스트레이터가 한다.
- **D3 자리.** 폼 틀 `FormShell`의 `.action-row` 안, `Ask privately` 바로 옆이다(새 선택 prop `beside_submit`, 다른 폼은 그대로). 문구는 최대 두 줄로 감기고 행은 줄바꿈하지 않는다. `Ask privately`의 위·아래 위치는 그대로다(1280×900에서 행 y 814–860, 보이는 상자 아래끝 876).
- **D4 경과.** 서버는 단계가 바뀔 때만 프레임을 보내며 경과 기준값(서버가 요청을 받은 시점부터 정수 초, 단조 비감소)을 싣는다. 화면은 그 값에 1초마다 더해 `N s`로 보인다. 경과는 `role=status` 밖의 형제 요소다.
- **D5 wire·서버 함수.** 새 모듈 `crates/wire/src/progress.rs` 하나를 둔다. `ask_topic_ai`는 이름과 요청을 그대로 두고 응답만 스트림으로 바꾼다. 비스트림 판은 남기지 않는다. `AiSessionWire`·`AskTopicAiRequestWire`와 golden은 무변경이다. 경계 해석: `wire` union은 "모델 호출 경로"의 전달이고, `form.rs`의 선택 slot·진행 상태는 S-03 표시를 위한 확장이다(다른 폼의 렌더는 그대로).
- **D6 `Completed`.** 성공은 `Answered { session: AiSessionWire }`다(오늘 응답 본문과 같고, 프레임 시점에 AD-8을 다시 판정한다). 실패는 `wire::progress`의 작업 지역 닫힌 코드 `JobFailureWire`(`#[serde(other)] Unknown` 포함)다. `web`이 한 함수로 지금의 오류 분류(`command::failure` `command.rs:39-52` → `ask_failure` `assistant_forms.rs:226-234`)에 잇는다. 공통 envelope 이전은 epic-locale-completion이 한다(deferred-work).
- **D7 시간 초과.** 별도 코드를 두지 않는다. 가짜 모델의 시간 초과는 지연 뒤 `ModelError::Unavailable`이고(실제 어댑터도 `llm.rs:246-247`에서 같다), 화면은 기존 `AskFailUnavailable`이다.
- **D8 시험 지연.** test-kit 전용 질문 문장 표지 둘이다. `[ip-test:slow-stages]`이면 단계 hook이 단계마다 1.2초 쉬고, `[ip-test:model-timeout]`이면 가짜 모델이 3초 뒤 `Unavailable`을 낸다. 운영 조립은 hook이 `None`이고 OpenAI 어댑터는 표지를 모른다.
- **D9 hook 자리.** `AppState.ai_stage_hook: Option<Arc<dyn StageHook>>`다(`app_state.rs:20-45`). 운영은 `None`, test-kit은 `test_model::stage_hook()`이다. 생성 자리 39곳(`server/src/main.rs` + 서버 시험 38파일)에 한 줄씩 들어간다.
- **D10 확장.** 계약은 작업 일반이다(`JobKindWire`, `ProgressStageWire`, `JobProgress` port, 폼 틀의 진행 slot). 이번에는 `JobKindWire::PrivateQuestion`만 둔다. 11.6이 `ConnectorImport`와 그 단계를 registry 한 곳에 더한다(확장 규칙은 모듈 문서와 시험으로 고정).

## I/O & Edge-Case Matrix

사용자 결정 D1–D10 기준이다. "프레임"은 `ask_topic_ai` 응답 본문을 wire framing으로 읽은 결과다.

| 상황 | 입력 / 상태 | 결과 | 오류 처리 |
|---|---|---|---|
| 정상 | 세션 있음, 한도 남음, 승인 있음 | 프레임 `Progress(ContextAssembly, e0)` → `Progress(ModelWait, e1)` → `Progress(Recording, e2)` → `Completed(Answered{session})`(e0≤e1≤e2, 정수 초). 패널: `Ask privately` 옆 상태 줄이 단계 문구를 차례로 보이고 경과 `N s`가 1초마다 오르며, 끝나면 줄이 비고 새 차례로 포커스(지금의 landing), `Remaining questions` −1 | — |
| 세션 없는 첫 질문 | 12.24 흐름(세션 열고 묻기) | `open_topic_ai_session` 1 → 위 스트림 1 | 열기 실패는 지금처럼 `SessionUnavailable`, 스트림 0 |
| 없는 세션 / 남의 세션 | 무작위 id / 다른 구성원의 session id | 두 응답이 바이트 단위로 같다: magic + `Completed(Refused(NotFound))`, `Progress` 0 | 화면은 지금과 같은 `AskNotAnswered` |
| 한도 소진 | `questions_used >= question_limit` | `Completed(Refused(BudgetExhausted))`, `Progress` 0 | 기존 `BudgetExhausted` 문장, 입력 그대로 |
| 승인 없음 | 데이터 처리 승인 없음·불일치 | `Completed(Refused(Denied))`, `Progress` 0 | 기존 `AskFailDenied` |
| 모델 실패·시간 초과 | 가짜 모델 `failure` 또는 표지 `[ip-test:model-timeout]` | `ContextAssembly`, `ModelWait`, 그다음 `Completed(Refused(AiUnavailable))`. 진행 줄이 비고 `role=alert` `AskFailUnavailable` | 질문·모드 입력 그대로, `Ask privately` 사용 가능, 잔여 그대로, ledger 이벤트 0 |
| 모델 뒤 사안 변경 | 응답 뒤 맥락 버전 다름(`ai_session.rs:642-655`) | `…, Recording`, `Completed(Refused(Conflict))` | `AskFailConflict` |
| 실행 중 권한 상실 | 첫 단계 뒤 요청자가 사안 구성원에서 빠짐 | 그 뒤 `Progress` 없음, `Completed(Refused(NotFound))` 하나로 닫힘. 작업은 자기 재확인(`:587-601`)으로 `Conflict`가 되어 commit 없음 | — |
| 수신자 끊김 | 단계 중 새로고침·탭 닫기 | 작업은 끝까지 가고 commit된다(잔여 −1, 차례 1). 다시 열면 일반 읽기로 그 차례가 보이고 질문 POST는 늘지 않는다 | — |
| `Completed` 없는 끝 | 연결 끊김·디코드 실패 | 화면 `FormStatus::Unknown`(`FormUnknown`), 입력·command 그대로. 같은 입력으로 다시 보내면 같은 command가 결과를 돌려받는다(`Progress` 0, `Completed(Answered)`) | — |
| 같은 command 재전송 | 이미 commit된 command | `Progress` 0, 같은 차례의 `Completed(Answered)`(`ai_session.rs:368-378`) | — |
| 미들웨어 거절 | 세션 쿠키 만료(인증 계층 401 JSON) | 본문이 magic으로 시작하지 않음 → 본문 전체를 오류 payload로 읽어 지금과 같은 분류 | 파싱 실패면 `Unknown` |
| 모르는 단계·버전 | `stage` 모르는 코드, 다른 `schema_version` | 진행 줄은 일반 문구 `Working…`(기존 `AskWorking`)와 경과 | 다른 버전의 `Completed` → 결과 불명 |
| 다른 구성원 | 같은 사안을 연 관찰자 | 관찰자 페이지 소스·접근성 트리·네트워크에 단계 문구·코드 없음, `ask_topic_ai` 요청 0 | — |
| 한국어 | `ip_locale=ko` | 단계 문구·경과 단위가 한국어(카탈로그) | — |
| 숨은 자료만 다름 | 허용 자료 같고 남의 `Only me` 자료·비공개 주장만 다름 | `Progress` 프레임열(단계·종류·개수, 고정 시계에서 경과까지) 동일 | — |

</intent-contract>

## Code Map

**확인(HEAD) — 질문 경로와 실제 단계.**

| 사실 | 근거(파일:줄) |
|---|---|
| 서버 함수는 `web` crate에 있다. `ask_topic_ai(request: AskTopicAiRequestWire) -> Result<AiSessionWire, ServerFnError>`. `ask_topic_ai_reflected`라는 함수는 없다(읽기는 `load_topic_ai_reflected` `:548-558`) | `crates/web/src/routes.rs:666-739` |
| 서버 함수의 사전 판정: `owned_ai_session`(없는 세션·남의 세션 모두 `"not found"`), 모델 id 없음 → `"AI response unavailable"`, 한도·입력 예산 미설정 → `"request denied"`, id 파싱 | `routes.rs:677-698`, `owned_ai_session` `:133-186` |
| 오류 문장 매핑(영어 서버 문장, epic-locale-completion 대상) | `routes.rs:98-114` `ai_session_failure` |
| 응답 조립 `session_payload(view)`는 `request_principal`과 `sharing::session_sharing_content`(`principal()` `sharing.rs:26-30`, `:255-263`)로 요청 범위 주체를 읽고 AD-8을 다시 판정한다 | `routes.rs:253-303` |
| 요청 주체는 task-local이다: 인증 계층이 `with_request_principal(principal, next.run(request))`로 감싸고, `RequestIdentity`가 그 값을 읽는다. spawn된 작업에는 없으므로 작업 future를 같은 함수로 다시 감싼다 | `server/src/auth.rs:171`, `application/src/ports/identity.rs:20-35`, `server/src/main.rs:272` |
| `ask_question` 흐름: 명령 guard `:364-367` → idempotent 재생 `:368-378` → 입력 예산 `Denied` `:379-381` → 세션·접근 `NotFound` `:382-399` → 한도 `:405-407` → 승인 `Denied` `:408-415` → 소진 `:416-418` → **조립** `:419-586`(`ContextAssembler::private_question` `:568-586`) → 호출 직전 접근·맥락·승인 재확인 `:587-629` → **모델 호출** `:630-641` → 호출 뒤 맥락 재확인 `:642-655` → 응답 검증 `:656-666` → `decide_ask`(차감) `:692-693` → commit `:738-772` → `present_result` `:773-777` | `crates/application/src/services/ai_session.rs` |
| 오류 enum(`Unauthenticated, NotFound, Denied, BudgetExhausted, Conflict, Storage, ModelUnavailable, InvalidModelResponse, Invalid(String)`) | `ai_session.rs:33-43` |
| `ask_question` 호출은 63곳(application·adapters 시험 대부분)이고 `AiSessionModelPorts { … }` 생성은 93곳이다. 그래서 서명을 바꾸지 않고 진행 판을 따로 둔다 | `rg -c 'ask_question\('`, `rg -c 'AiSessionModelPorts \{'` |
| `ModelPort::answer` 한 번의 await, `ModelError { Unavailable, InvalidResponse }` | `application/src/ports/ai_session.rs:206-213` |
| application은 이미 `wire`를 쓴다(registry를 `wire`에 두고 application이 코드를 직접 내도 새 의존이 아니다) | `ports/ai_session.rs:34` `ideapot_wire::AiStaleReasonWire`, `application/Cargo.toml` |
| 가짜 모델: `AI_TEST_SCENARIO` `fixed-answer`/`failure`, test-kit 전용 | `server/src/test_model.rs:16-29`, `:237-304`; `main.rs:32-33`, `:215-220`; `docker-compose.yml:201,265,317,354` |
| 시계: `ClockPort::now_millis()`. `std::time::Instant`는 clippy로 막혀 있다 | `ports/determinism.rs:51-59`, `clippy.toml` |
| `AppState`(조립 뿌리, `OnceLock`)와 생성 자리 39곳(`server/src/main.rs` 1 + `server/tests` 38; 나머지 한 매치는 정의) | `crates/web/src/app_state.rs:20-45`, `:59-63`; `rg -l 'AppState \{' crates` |
| `web` 의존에 `tokio`·`futures`가 없다(서버 쪽 spawn·채널에 직접 의존을 더해야 한다. 둘 다 Cargo.lock에 이미 있다) | `crates/web/Cargo.toml` `[dependencies]`; Cargo.lock `futures-channel 0.3.32` |

**확인(HEAD) — 웹 질문 폼과 패널.**

| 사실 | 근거 |
|---|---|
| 질문 요청: `impl FormRequest for AskTopicAiRequestWire { send → routes::ask_topic_ai → recorded_turn }` | `crates/web/src/assistant_forms.rs:99-111`, `recorded_turn` `:41-49` |
| `FormRequest` 트레이트(`send`, `landing`), `drive`의 호출 한 곳 | `crates/web/src/form.rs:1649-1658`, `:2283-2346`(`send` `:2340`) |
| `FormModel`(신호 없는 규칙 모음), `settle`, `FormStatus`, `classify` | `form.rs:1812-1832`, `:2086-2137`, `:109-128`, `:157-166` |
| `FormShell`: `fieldset` → 제출 노트 → `.action-row`(`ActionControl`) → 상태 줄 `{base}-status` → `after_submit` | `form.rs:1543-1645`(행 `:1624-1638`, 상태 줄 `:1639`, `after_submit` `:1640-1642`) |
| `AskFormView`: 질문·표지 → 거절 `FeedbackMessage`(Error, `role=alert`) → 제공자 문장 `p#ask-ai-provider` → `FormShell` 제출 → `after_ask`·고급 접기 | `assistant_forms.rs:284-379`(거절 `:369-375`, 제공자 `:376`) |
| `AskForm`(세션 없으면 열고 묻기), 패널의 자리 | `assistant_forms.rs:387-490`; `private_facilitator.rs:408-414` |
| 실패 분류: `failure()`가 서버 문장으로 `Unknown`/`Conflict`/`Rejected`를 고르고, `ask_failure`가 넷을 나눈다 | `command.rs:39-52`; `assistant_forms.rs:226-234`; `machine_text.rs:921,923,947-953,1128-1129` |
| `ActionControl busy` → `disabled` + `aria-busy` + 라벨 `AskWorking` "Working…" | `controls.rs:30`, `:86-87`; `en.rs:901` |
| `FeedbackMessage`: Success·Info → `role=status`, Warning·Error → `role=alert` | `controls.rs:457-484`(`:464-467`) |
| `.action-row { display: flex; flex-wrap: wrap; align-items: center; gap: space-3 }` | `style/tailwind.css:193-198` |
| 패널 높이 상한 `100cqb`와 쌓일 때 상한 없음 | `tailwind.css:1331-1351`(`:1340`), `:1360-1365` |
| 시계 반복 선례 `gloo_timers::future::TimeoutFuture` | `answer_reuse.rs:157`, `live_updates.rs:113` |
| 카탈로그: `EXAMPLES` `:3779`, `example_index` `:7167`, 12.24 묶음 `:9297-9306`, `same_in_both` `:9316`, `examples_cover_every_variant_exactly_once` `:9365`, `assistance_english_equals_the_contract_sentences` `:10491` | `crates/web/src/i18n.rs` |

**확인(HEAD) — 시험·e2e 의존.**

- 서버 시험이 `ask_topic_ai`를 직접 부르고 `AiSessionWire`를 쓰는 곳은 다섯 파일 여섯 곳이다(모두 성공 경로). `attention_access.rs:317-327`, `breadth_depth_access.rs:301-311`, `expert_request_access.rs:236-246`, `sharing_access.rs:496-519`(둘), `wording_clarification_access.rs:424-434`. 모두 `with_request_principal(Some(actor(..)), ask_topic_ai(..))` 모양이다.
- 고정물 저장소의 `event_count()`로 ledger 증가를 셀 수 있다(`server/tests/handoff_access.rs:1612`). 구성원 제거 사건 `TopicMemberRemoved`(`domain/src/topic.rs:78`)는 같은 파일이 "removed member"를 만드는 방법으로 쓴다(`handoff_access.rs:535`) [INFERENCE: 그 helper 본문은 읽지 않음 — 빌더가 이름으로 찾음].
- e2e에서 질문 응답 **본문**을 JSON으로 읽는 곳(옮길 대상): `support.ts` `ask()` `:1986-1999`(`response.text()` `:1993`, `response.json()` `:1994`), `access-boundary.spec.ts:139-143`, `answer-reuse.spec.ts:323-330`, `assistance-panel.spec.ts:520-528`, `breadth-depth.spec.ts:320-324`, `expert-request.spec.ts:372-379`, `facilitation-mode.spec.ts:149-150`·`:352-354`(`text()`에 `"request denied"`)·`:399-403`, `kf2-demo.spec.ts:112-116`. 본문을 가로채는 곳(그대로 통과 예상, narrow로 확인): `ai-session.spec.ts:76-80`(`route.fetch` + `fulfill`), `support.ts` `loseNextResponse` `:3901-3907`(`assistance-panel.spec.ts:496`), `facilitation-mode.spec.ts:136`(gate + `continue`), `:192-194`(`abort`).
- `ask_topic_ai`·`ask(`를 쓰는 스펙은 22파일이다(`rg -l 'ask_topic_ai|\bask\(' e2e/*.spec.ts`). 모두 narrow 대상이다.
- `playwright.config.ts` `testMatch` `:5`(맨 앞 `private-panel-usability.spec.ts`), `expect.timeout` 15_000, `workers: 1`. README 수치 `:1269`(83 spec files, 256 tests), "AI session configuration and e2e" `:739`, `private-panel-usability` 설명 `:1337`.

**바꾸지 않는 곳(읽기만).** `ai_session_failure`(`routes.rs:98-114`, 비스트림 서버 함수들이 계속 쓴다), `ModelPort`, `decide_ask`, `CommitPort`, SSE(`server/src/sse/`), `MessageCodeWire`, 12.24 패널 순서(`private_facilitator.rs:359-462`).

## Tasks & Acceptance

**Execution:**

- [ ] **K1 — wire 계약과 application 단계** (소유: 빌더 A) `crates/wire/src/progress.rs`(새: `ProgressFrameWire`, `ProgressStageWire`, `JobKindWire`, `JobFailureWire`, `JobOutcomeWire`, `stages_of`, `PROGRESS_MAGIC`, `MAX_FRAME_BYTES`, `encode_frame`, `ProgressDecoder`), `crates/wire/src/lib.rs`(모듈·re-export), `crates/application/src/ports/progress.rs`(새: `JobProgress`, `StageHook`, `NoProgress`), `crates/application/src/ports/mod.rs`, `crates/application/src/services/ai_session.rs`(`ask_question_with_progress` + 세 호출, `ask_question`은 `NoProgress`로 위임), `crates/application/src/lib.rs`(re-export), `crates/application/tests/ai_session.rs`(새 시험). Design Notes "registry"·"프레임"·"application 단계"·"시험 K1"을 따른다. -- 계약 한 곳, 단계 위치.
  - 받아들임: `env -u RUST_LOG cargo fmt --check`; `env -u RUST_LOG cargo test -p ideapot-wire progress`; `env -u RUST_LOG cargo test -p ideapot-application --test ai_session`; `env -u RUST_LOG cargo clippy -p ideapot-web --features server --all-targets -- -D warnings`; `env -u RUST_LOG cargo clippy -p ideapot-web --features web --target wasm32-unknown-unknown -- -D warnings`(wire가 wasm에 들어감). 새 시험 이름이 `running` 목록에 있다. 가드 G2·G4·G5·G9를 관찰한다.
- [ ] **K2 — 서버 작업·스트림·test-kit** (소유: 빌더 B) `crates/web/src/ask_progress.rs`(새. server cfg: 작업 spawn·`AskSink`·실패 코드 매핑. 모든 cfg: 클라이언트 소비자 `read_ask_stream`), `crates/web/src/routes.rs`(`ask_topic_ai` 서명·본문), `crates/web/src/assistant_forms.rs`(`send`만: 스트림을 끝까지 읽어 같은 receipt — 진행 보고는 K3), `crates/web/src/lib.rs`(모듈), `crates/web/src/app_state.rs`(`ai_stage_hook`), `crates/web/Cargo.toml`(server feature에 `tokio`(rt)·`futures-channel`), `crates/server/src/main.rs`(test-kit이면 `test_model::stage_hook()`, 아니면 `None`), `crates/server/src/test_model.rs`(표지 둘, `StageHook` 구현, 시험), 서버 시험 38파일의 `AppState { … }`(`ai_stage_hook: None,` — 목록은 `rg -l 'AppState \{' crates/server/tests`로 만들어 Notes에 적는다), `crates/server/tests/support/ask.rs`(새: 스트림 수집 helper)와 그것을 쓰는 서버 시험 5파일, `crates/server/tests/ask_progress_access.rs`(새). Design Notes "서버 작업"·"실패 코드"·"test-kit"·"시험 K2". -- 전송, AD-8 프레임마다, 끊김 내성.
  - 받아들임: `cargo fmt --check`; `env -u RUST_LOG cargo test -p ideapot-server --test ask_progress_access --test attention_access --test breadth_depth_access --test expert_request_access --test sharing_access --test wording_clarification_access`; `env -u RUST_LOG cargo test -p ideapot-server --features test-kit --bin ideapot-server test_model`; 두 clippy(K1과 같은 명령) + `env -u RUST_LOG cargo clippy -p ideapot-server --all-targets --features test-kit -- -D warnings`. 가드 G1·G3을 관찰한다.
- [ ] **K3 — 웹 진행 줄** (소유: 빌더 C) `crates/web/src/form.rs`(`FormRequest::send_reporting` 기본 메서드, `FormModel.progress`·`progressed`·`settle`/`reset`에서 비움, `drive`가 보고 closure를 넘김, `FormShell`의 선택 prop `beside_submit`), `crates/web/src/assistant_forms.rs`(`send_reporting` 구현, `AskFormView`의 진행 줄, `AskForm`의 1초 tick — `web` cfg만), `crates/web/src/ask_progress.rs`(단계 → `Msg` 대응), `crates/web/src/i18n.rs`·`i18n/en.rs`·`i18n/ko.rs`(2111–2114), `crates/web/src/locale_ssr_tests.rs`, `style/tailwind.css`(`.form-progress`), `crates/web/src/controls.rs` 시험(CSS 규칙). Design Notes "표시"·"카탈로그"·"시험 K3". -- S-03 표시.
  - 받아들임: `cargo fmt --check`; `env -u RUST_LOG cargo test -p ideapot-web --features server --lib -- assistant_forms form private_facilitator controls i18n locale_ssr ask_progress`, 그다음 `cargo test -p ideapot-web --features server --lib` 전체(수치를 Notes에); 두 clippy; `env -u RUST_LOG cargo xtask experience-check`와 `--self-test`. 가드 G6·G7·G8·G10을 관찰한다.
- [ ] **K3b — 이른 실제 브라우저 확인** (소유: e2e 작업자 D) `e2e/progress-tracer.spec.ts`(새: 시험 1 "배치"만 먼저), `e2e/support.ts`(`decodeAskFrames`·`askSession`·`askRefusal`·`progressLine`·`progressLog` helper, 그리고 `ask()`가 프레임에서 세션을 읽게), `e2e/playwright.config.ts`(`testMatch` 맨 앞), `README.md`(스펙 목록에 한 줄 — 등록 몫만). **K3 직후, 다른 e2e보다 먼저** 실제 Chromium·PG 스택에서 `/tmp/ideapot-e2e-narrow.sh pg "progress-tracer.spec"`를 돌려 1280×900·390×844 측정값을 Notes에 적는다. 실패하면 K4로 가지 않고 K3 소유자에게 돌린다(B5). -- 12.24 교훈 1(단위·CSS 문자열 시험이 배치 결함 둘을 놓쳤다).
  - 받아들임: `npm --prefix e2e run check:helpers`·`check:helpers:self-test`; 바꾼 TS `tsc --noEmit`(12.24와 같은 설정) 오류 0; `rg -c '"progress-tracer.spec.ts"' e2e/playwright.config.ts` = 1; narrow PG `exit=0`과 측정표.
- [ ] **K4 — e2e 나머지·이전·문서** (소유: e2e 작업자 D — `e2e/progress-tracer.spec.ts` 시험 2–4, `e2e/support.ts`, 옮길 스펙 8파일. 빌더 C — `README.md`("AI session configuration and e2e" 단락·수치·스펙 설명), `CONVENTIONS.md`(패널 규약에 진행 줄), `_bmad-output/initiative-ideapot-shared-context/deferred-work.md`(새 절)). Design Notes "새 스펙"·"e2e 이전"·"문서". -- 두 사용자 증명과 이전.
  - 받아들임: 정적 검사(K3b와 같음) + `report:self-test`; 12.2의 dummy env `--list`가 `Total: 260 tests in 84 files`(256 + 4, 83 + 1. 실제 값으로 다시 계산)이고 새 이름 넷이 목록에 있다; narrow **PG와 Turso 둘 다**, 스펙 하나씩: 새 스펙 + ask를 쓰는 22파일(Verification 목록). 그다음에만 K5.
- [ ] **K5 — 전체 게이트** (소유: 메인 검증자) Verification "전체 게이트"·"가드"·"Manual". -- 완료 판정.
- [ ] 각 배치 — Implementation Notes(한국어)에 바꾼 파일, HEAD 이름과 다른 점, 계획 밖 결정, 가드 결과, 명령·종료 코드·시간·로그 경로를 적는다(A8 preflight 포함).

**Acceptance Criteria:**

- Given 가짜 모델과 `[ip-test:slow-stages]` 질문, when 요청자가 `Ask privately`를 누르면, then 패널의 상태 줄이 `Gathering the topic context` → `Waiting for the AI model` → `Checking and saving the answer` 순서로만 바뀌고, 답 차례가 보인 뒤 상태 줄이 비며, 포커스는 진행 줄로 가지 않는다.
- Given 같은 실행, when 응답 본문을 wire framing으로 읽으면, then `Progress` 셋이 그 순서이고 각 프레임의 키가 정확히 `schema_version, frame, job, stage, elapsed_s`이며 질문 문장·UUID 꼴이 없고, `Completed`가 정확히 한 번 마지막에 있다.
- Given 같은 사안을 연 다른 구성원, when 요청자가 묻는 동안과 뒤에, then 그 구성원의 페이지 소스·접근성 트리·제목에 단계 문구가 없고, 상태 줄 기록이 비어 있으며, 그 페이지에서 `ask_topic_ai` 요청이 0이다.
- Given 1280×900과 390×844, when 진행 줄이 보이는 동안, then `Ask privately`의 위·아래 끝이 누르기 전과 ±1px 안에서 같고, 패널의 보이는 상자와 창 안에 있으며, 진행 줄 상자도 그 안에 있다.
- Given `[ip-test:model-timeout]` 질문, when 묻으면, then 진행 줄이 사라진 뒤 `role=alert`로 `AskFailUnavailable`이 보이고, 질문 입력이 그대로이며, `Remaining questions`가 그대로이고, 표지를 지운 같은 폼의 다음 질문은 답을 받는다.
- Given 진행 중인 질문, when 요청자가 페이지를 다시 읽으면, then 패널을 다시 열었을 때 그 질문의 차례가 하나만 있고 잔여가 정확히 1 줄었으며, 다시 읽은 뒤 `ask_topic_ai` POST가 없다.
- Given 서버 시험, when 질문 하나를 진행 스트림으로 실행하면, then ledger 증가가 진행 없는 같은 질문과 같고(질문 자체의 이벤트만), SSE hub에 진행 신호가 없다.
- Given 전체 게이트(fmt, clippy PG·Turso·wasm, `cargo test --workspace`, test-kit 시험, PG 무시 시험, conformance, `cargo xtask verify`, `experience-check`·`--self-test`, 라이선스), when 실행하면, then 모두 통과하고 경고 0이며, PG·Turso compose e2e 전체가 스택마다 `--list` 수만큼 통과한다.

## Implementation Notes

## Plan Change Log

- 2026-11-23 (계획 작성): `tickets.py find 14.1`의 기본 `plan` 경로(`story-tracer-plan.md`) 대신 오케스트레이터가 지시한 `story-progress-tracer-plan.md`로 썼고, frontmatter `ticket: '1'`로 엔트리 1과 잇는다. 계획 STOP D1–D10 미결, 상태 `draft`. 12.24 계획이 예상한 "진행 줄 = 폼 상태 줄 자리"는 Fix24Layout 측정(아래 여유 16px) 때문에 D3 (a)로 권한다.
- 2026-11-23 (사용자 결정): 계획 STOP D1–D10을 모두 권장 기본값으로 확정했다 — D1 `ByteStream` + `wire` 소유 framing과 조각 사이 버퍼 디코더(`JsonStream` 아님), D2 단계 셋 `ContextAssembly`·`ModelWait`·`Recording`, D3 진행 줄은 `Ask privately` 옆 action row(최대 두 줄, 버튼 위치 그대로), D4 단계가 바뀔 때의 경과 기준값 + `role=status` 밖의 클라이언트 1초 tick, D5 새 `wire::progress` 모듈·`ask_topic_ai` 이름과 요청 그대로·응답만 변경·비스트림 판 없음, D6 성공 `Completed`는 `AiSessionWire` 전체·실패는 작업 지역 `JobFailureWire`를 지금의 오류 분류에 연결, D7 시간 초과 = 기존 `AskFailUnavailable`(새 코드 없음), D8 test-kit 전용 질문 표지 `[ip-test:slow-stages]`·`[ip-test:model-timeout]`, D9 `AppState.ai_stage_hook`(생성 자리 39곳에 한 줄), D10 작업 일반 계약에 `PrivateQuestion`만. 결정을 intent-contract "사용자 결정"에 적고 Open Questions와 고르지 않은 대안을 지웠다. 계획 단계 STOP을 닫고(빌드 중 STOP B1–B10은 남김) 상태를 `ready-for-dev`로 바꿨다. 배치 K1 → K2 → K3 → K3b → K4 → K5와 소유는 그대로다.

## Review Triage Log

## Design Notes

**전송 근거(D1, crate 소스).** `#[server]`는 `FromResponse + IntoResponse` 반환을 받는다(`magic.rs:612-619`, `compile-test.rs:65-73`). 클라이언트는 이런 반환에서 HTTP 상태를 보지 않고 본문을 그대로 스트림에 넘긴다(`magic.rs:235-246`; 직렬화 타입만 상태를 본다 `:265-274`, 매크로 `lib.rs:514-521`). 그래서 모든 거절은 스트림 안의 `Completed`이고, 미들웨어 오류 본문은 magic으로 가린다. wasm 클라이언트는 `ReadableStream`으로 실제로 흘려 읽는다(`client.rs:656-680`). Dioxus `JsonStream`의 클라이언트 디코더는 받은 조각 하나 안에서만 프레임을 자르고 조각 사이 버퍼가 없다(`stream.rs:491-535`, 부분 프레임은 `:626`에서 `Err(Decoding)`, 그 뒤 같은 오류가 되풀이됨 `:516-522`). 그래서 framing과 버퍼는 `wire`가 소유한다. `Streaming::spawn`은 별도 current-thread 런타임 풀에서 돈다(`spawn.rs:4-25`, `tokio-util spawn_pinned.rs:382-390`). 그래서 작업은 `tokio::spawn`으로 서버 런타임에 둔다.

**registry(D2·D10, `crates/wire/src/progress.rs`, plan-only).** 한 곳이 소유한다. `JobKindWire { PrivateQuestion }`, `ProgressStageWire { ContextAssembly, ModelWait, Recording, #[serde(other)] Unknown }`, `fn stages_of(JobKindWire) -> &'static [ProgressStageWire]`(작업마다 지나는 순서. 시험이 완전한 `match`로 새 작업 종류의 분류를 강제한다). 모듈 문서에 단계의 뜻(아래 표), 경과 규칙(단위 정수 초, 기준점 = 서버가 요청을 받은 시점, 단조 비감소), 확장 규칙(새 작업은 종류와 단계를 여기에만 더하고 별도 숫자 의미나 시계를 만들지 않는다 — 11.6)을 적는다.

| 코드 | 뜻(질문의 경우) | 들어가는 곳 | 카탈로그 |
|---|---|---|---|
| `ContextAssembly` | 인가가 끝나고, 요청자가 볼 수 있는 맥락을 모아 조립하고, 호출 직전 다시 확인함 | `ai_session.rs:418` 뒤(소진 판정 뒤, 내용 id를 만들기 전) | 2111 |
| `ModelWait` | 모델의 답을 기다림 | `:629` 뒤 `model.answer` 직전 | 2112 |
| `Recording` | 답을 검증하고 차감과 함께 기록함 | `:641` 뒤(모델 성공 직후) | 2113 |

**프레임(D1·D6, plan-only 모양).** `#[serde(tag = "frame")] enum ProgressFrameWire { Progress { schema_version: u32, job: JobKindWire, stage: ProgressStageWire, elapsed_s: u32 }, Completed { schema_version: u32, outcome: JobOutcomeWire }, #[serde(other)] Unknown }`. `JobOutcomeWire { Answered { session: AiSessionWire }, Refused(JobFailureWire) }`. `JobFailureWire { NotFound, Unauthenticated, Denied, BudgetExhausted, Conflict, AiUnavailable, InvalidRequest, Unavailable, #[serde(other)] Unknown }`. `schema_version`은 기존 `WIRE_SCHEMA_VERSION`(`wire/src/lib.rs:70`, `RefusalWire`와 같은 방식 `message.rs:19-23`)이다. framing: 스트림 첫 4바이트 `PROGRESS_MAGIC = *b"IPF1"`, 그다음 프레임마다 `u32` big-endian 길이 + 그 길이의 UTF-8 JSON(`MAX_FRAME_BYTES` 16 MiB 초과는 형식 오류). `ProgressDecoder::push(&mut self, &[u8]) -> Result<Vec<ProgressFrameWire>, DecodeError>`는 조각 사이 남은 바이트를 들고 있다. `DecodeError::NotProgressStream`(magic 아님 — 호출자가 본문 전체를 오류 payload로 읽음)과 `Malformed`가 있다. `serde_json::Value`는 쓰지 않는다. 시험의 정확 모양 예:

```json
{"frame":"Progress","schema_version":1,"job":"PrivateQuestion","stage":"ModelWait","elapsed_s":3}
{"frame":"Completed","schema_version":1,"outcome":{"Refused":"AiUnavailable"}}
```

**application 단계(K1).** `ports/progress.rs`: `#[async_trait] pub trait JobProgress: Send + Sync { async fn entered(&self, job: JobKindWire, stage: ProgressStageWire); }`, `pub struct NoProgress;`(빈 구현), `#[async_trait] pub trait StageHook: Send + Sync { async fn after_stage(&self, stage: ProgressStageWire, question: &str); }`. `ask_question_with_progress(ports, principal, request, progress: &dyn JobProgress)`가 지금의 본문이고, 위 표의 세 곳에서 `progress.entered(JobKindWire::PrivateQuestion, …).await`를 부른다. `ask_question(ports, principal, request)`는 `&NoProgress`로 위임한다(호출 63곳의 서명이 그대로다). sink는 실패를 돌려주지 않는다. 권한 상실·수신자 끊김은 delivery의 일이고 작업은 자기 재확인대로 간다.

**서버 작업(K2, `ask_progress.rs` server cfg).** `ask_topic_ai`는 항상 `Ok(ByteStream)`이다(D1 근거: 클라이언트가 상태를 보지 않음). 순서:
1. 요청 범위에서 주체(`request_principal`, 없으면 `Unauthenticated`), `owned_ai_session`(`NotFound`/`Unavailable`), 모델 id·한도·입력 예산(`AiUnavailable`/`Denied`), id 파싱(`NotFound`/`InvalidRequest`)을 지금 순서 그대로 판정한다(`routes.rs:677-698`). 각 거절은 magic + `Completed(Refused(code))` 하나다.
2. 받은 시각 `started = clock_port.now_millis()`를 잡는다. `futures_channel::mpsc::unbounded::<Bytes>()`에 magic을 먼저 넣는다.
3. `tokio::spawn(with_request_principal(Some(principal.clone()), job))`. 작업은 `ask_question_with_progress(… , &sink)`를 돌리고, 성공이면 `owned_ai_session`·`session_payload`로 세션을 만들어 `Completed(Answered)`를, 실패면 매핑한 코드로 `Completed(Refused)`를 보낸다. 단 sink가 이미 닫혔으면 보내지 않는다.
4. `Ok(ByteStream::new(receiver))`를 돌려준다.

`AskSink::entered`: 닫혔으면 아무것도 안 함 → `AccessService::session_access(owner, topic_id, session_owner)`(`routes.rs:158-171`과 같은 판정)가 허용이 아니면 `Completed(Refused(NotFound))`를 보내고 닫음 → `elapsed_s = max(이전, (now − started) / 1000)` → `Progress` 전송(실패하면 닫힘으로 표시하고 작업은 계속) → `ai_stage_hook`이 있으면 `after_stage(stage, &question).await`. 작업은 `JoinHandle`을 기다리지 않는다(응답 소비와 독립). 시험을 위해 같은 모듈에 handle을 돌려주는 내부 함수를 둔다.

**실패 코드(D6).** 서버: `AiSessionCommandError` → `JobFailureWire`. `Unauthenticated`→`Unauthenticated`, `NotFound`→`NotFound`, `Denied`→`Denied`, `BudgetExhausted`→`BudgetExhausted`, `Conflict`→`Conflict`, `Storage`→`Unavailable`, `ModelUnavailable|InvalidModelResponse`→`AiUnavailable`, `Invalid(_)`→`InvalidRequest`. 클라이언트(한 함수 `refusal_error(JobFailureWire) -> ServerFnError`)는 오늘 그 거절이 만들던 `ServerFnError` 문장(`routes.rs:102-113`의 출력과 같은 `machine_text` 상수, 없으면 같은 리터럴)으로 바꾼다. 그러면 `failure`·`classify`·`ask_failure`·재시도 규칙이 바이트 그대로 같다. `Unknown`은 일반 거절 문장(→ `AskNotAnswered`)이다. 시험이 모든 변형을 완전한 `match`로 확인한다. 이 문장 대응은 epic-locale-completion이 타입 분류로 바꿀 때 함께 없앤다(deferred-work).

**클라이언트 소비자(K2 코어 + K3 보고).** `read_ask_stream(stream, mut on_progress) -> Result<AiSessionWire, ServerFnError>`: `Streaming::next()`(`stream.rs` 고유 메서드)로 조각을 받아 `ProgressDecoder`에 넣는다. `Progress`는 `on_progress`로, `Completed(Answered)`는 `Ok(session)`, `Completed(Refused)`는 `Err(refusal_error)`, 다른 버전의 `Completed`·`Malformed`·조각 오류·`Completed` 없는 끝은 `Err(ServerFnError::Request(..))`(→ `failure()`가 `Unknown`, `command.rs:50`)다. `NotProgressStream`이면 남은 본문까지 모아 `{message, code}`만 가진 지역 struct로 읽어 `ServerFnError::ServerError`를 만든다(읽지 못하면 `Unknown`). 첫 `Completed` 뒤는 읽지 않는다. `FormRequest`에 기본 메서드 `send_reporting(self, report: impl FnMut(ProgressShown) + 'static)`(기본은 `self.send()`)를 더한다. 질문만 이것을 구현한다. `drive`(`form.rs:2340`)는 그 폼 slot의 `model.write().progressed(generation, shown)`을 부르는 closure를 넘긴다. 오래된 generation은 무시하고, `settle`·`reset`이 `progress`를 비운다. `ProgressShown { job, stage, elapsed_s }`(plan-only).

**표시(D3·D4).** `AskFormView`가 `FormShell`의 `beside_submit`에 `p.form-progress#ask-ai-progress-line > span#ask-ai-progress[role=status] + span.form-progress__elapsed`를 넘긴다. 상태 `span`은 진행이 없을 때도 늘 있고 비어 있다(라이브 영역은 내용이 바뀌기 전부터 있어야 읽힌다). 안에는 단계 문구만 있다. 경과는 상태 밖의 형제이고 `aria-hidden`이 아니다(찾아 읽을 수 있지만 자동으로 읽히지 않는다). 진행이 없으면 경과 `span`은 그리지 않는다. 문구는 `stage_text(job, stage) -> Msg`(모르는 단계·다른 버전 → 기존 `AskWorking`)로 고른다. 경과 = 마지막 프레임의 `elapsed_s` + 그 프레임 뒤 지난 초다. `AskForm`의 `use_future`가 `TimeoutFuture::new(1000)` 반복으로 지역 신호를 올리고(`web` cfg, 프레임이 바뀌면 0으로), 시계를 읽지 않는다. CSS `.form-progress { flex: 1 1 0; min-width: 0; }` + 문단 `type-meta` 크기이고, 새 토큰·수치는 없다. 행이 줄바꿈하지 않고 문구가 최대 두 줄로 감겨 버튼의 세로 위치가 그대로다(B5에서 측정). 실패·시간 초과·한도는 지금처럼 진행 줄이 비고 기존 문장이 나온다(거절은 `role=alert` `FeedbackMessage`, 결과 불명은 상태 줄 `FormUnknown`). 진행은 성공을 뜻하지 않으므로 "완료" 같은 말을 쓰지 않는다. 포커스는 그대로 두고, 성공 landing(새 차례)만 지금처럼 옮긴다.

**카탈로그(`// <14.1>`, plan-only 키).**

| 키 | index | 영어 | 한국어 |
|---|---|---|---|
| `ProgressAskContext` | 2111 | `Gathering the topic context` | `사안 맥락을 모으는 중` |
| `ProgressAskModel` | 2112 | `Waiting for the AI model` | `AI 모델의 답을 기다리는 중` |
| `ProgressAskSaving` | 2113 | `Checking and saving the answer` | `답을 확인하고 저장하는 중` |
| `ProgressElapsed { seconds }` | 2114 | `{seconds} s` | `{seconds}초` |

`EXAMPLES`·`example_index`·en·ko·영어 고정 표(`assistance_english_equals_the_contract_sentences`)를 함께 고친다. 다음 빈 index는 2115다.

**test-kit(D8·D9, K2).** `test_model.rs`: 상수 `SLOW_STAGES = "[ip-test:slow-stages]"`, `MODEL_TIMEOUT = "[ip-test:model-timeout]"`, `STAGE_DELAY_MS = 1200`, `TIMEOUT_DELAY_MS = 3000`. `TestModel::answer`는 `FixedAnswer`에서 prompt에 `MODEL_TIMEOUT`이 있으면 `tokio::time::sleep` 뒤 `Err(ModelError::Unavailable)`을 낸다. `pub fn stage_hook() -> Arc<dyn StageHook>`는 `question`에 `SLOW_STAGES`가 있을 때만 단계마다 쉰다. `main.rs`는 test-kit이면 `Some(test_model::stage_hook())`, 아니면 `None`이다. 기존 시험(어셈블러 줄만 읽는 echo 규칙, `:311-920`)은 그대로 통과해야 한다. 표지는 echo에 쓰이지 않는다.

**시험 K1.** wire(`progress.rs` 안): `frames_have_the_exact_wire_shape`(위 두 줄 + `Answered` 하나, 키 집합 정확 일치), `progress_frames_carry_no_text_or_ids`(타입 수준: `Progress` 필드 넷뿐 — 직렬화 키 비교), `a_stream_split_at_every_byte_decodes_the_same`(magic + 프레임 넷을 모든 위치에서 둘로·셋으로 나눠 넣어도 같은 결과), `an_unframed_body_is_not_a_progress_stream`(`{"message":…}` → `NotProgressStream`), `oversized_or_broken_frames_are_malformed`, `unknown_stage_and_frame_decode_as_unknown`, `every_job_lists_its_stages_in_order`(완전한 `match`). application(`tests/ai_session.rs`, 기록 sink + 고정 시계): `the_question_passes_three_stages_in_order`, `refusals_before_authorization_enter_no_stage`(없는 세션, 남의 세션, 한도 소진, 승인 없음, 입력 예산 없음 → 기록 0), `a_replayed_command_enters_no_stage`, `a_model_failure_stops_after_model_wait`(기록 둘, ledger 증가 0, 잔여 그대로), `a_late_conflict_stops_after_recording`, `hidden_materials_do_not_change_the_stages`(허용 자료 같고 남의 `Only me` 자료·비공개 주장만 다른 두 사안 → 기록 같음), `progress_adds_no_ledger_event`(같은 질문의 진행 판·비진행 판의 이벤트 증가와 종류가 같음).

**시험 K2(`server/tests/ask_progress_access.rs`, 시험용 `StageHook`·고정 시계).** `stages_reach_only_the_requester_in_order`(magic, Progress 셋, Completed 하나 마지막, Progress에 질문 문장·UUID 정규식 0), `missing_and_foreign_sessions_get_the_same_refusal_before_any_stage`(두 응답 바이트 동일), `budget_and_approval_refusals_send_no_progress`, `access_lost_mid_run_stops_further_stages`(hook이 첫 단계 뒤 요청자를 사안에서 뺌 → `[Progress(ContextAssembly), Completed(Refused(NotFound))]`, commit 없음), `dropping_the_stream_does_not_cancel_the_commit`(첫 프레임 뒤 수신자를 버림 → 상한 있는 반복 읽기로 차례 1·잔여 −1 확인, 같은 command 재전송 → Progress 0, Completed(Answered) 같은 차례), `a_model_failure_completes_as_ai_unavailable_with_nothing_recorded`, `progress_adds_no_ledger_event_and_no_sse_notice`(`event_count` 증가가 비진행 질문과 같음. SSE 쪽은 진행 모듈이 hub를 참조하지 않음을 `rg`로 확인 — Verification), `hidden_materials_do_not_change_the_progress_frames`. 이전한 5파일은 `support::ask::answered(stream).await`로 같은 단언을 유지한다. `test_model.rs` 시험: `the_timeout_marker_fails_as_unavailable_after_a_delay`(`tokio::time::pause`), `the_stage_hook_waits_only_for_marked_questions`.

**시험 K3.** `assistant_forms`: `the_progress_line_sits_beside_ask_privately`(SSR: `#ask-ai-progress-line`가 `#ask-ai-submit`와 같은 `.action-row` 안, 제공자 문장 뒤. 질문·제공자·Ask의 DOM 순서는 12.24 그대로), `only_the_stage_is_announced`(`role=status` 안에 단계 문구만, 경과는 그 밖, 진행 없음 → 빈 상태 `span`·경과 없음), `each_stage_says_its_catalog_sentence_in_both_locales`(셋 + 모르는 단계 → `Working…`, 한국어 행), `a_stream_without_completed_is_an_unknown_outcome`(디코더·소비자 순수 시험: Progress만 → `Unknown`, magic 없는 JSON 오류 → 지금과 같은 분류, `Completed(Refused(c))` 모든 `c` → 지금 문장의 `Msg`). `form`: `progress_is_cleared_when_the_request_settles`(성공·거절·결과 불명·reset·오래된 generation), `a_form_without_progress_renders_as_before`(다른 폼의 `FormShell` 마크업 무변경 — 기존 SSR 시험 + 양성 대조). `controls`: `the_progress_line_shrinks_beside_the_ask_instead_of_wrapping`(CSS 규칙 문자열 — 보조. 판정은 K3b 브라우저 측정). `locale_ssr_tests`에 진행 중 한국어 행. 기존 `the_question_form_comes_right_after_the_panel_head`(`private_facilitator.rs:1195`), `on_open_the_panel_shows_five_controls_for_a_new_member`(`:1331`), `the_panel_keeps_its_ask_within_a_laptop_window`(`controls.rs:1483`)는 그대로 통과한다.

**새 스펙 `e2e/progress-tracer.spec.ts`(영어, 시험 넷, 가짜 모델, `tracer_owner`·`tracer_observer`).**
1. `the private ask shows its stages beside Ask privately without moving it, at 1280×900 and 390×844` — K3b. 누르기 전 `Ask privately` 상자를 재고, `[ip-test:slow-stages]` 질문을 묻고, 상태 줄이 `Waiting for the AI model`일 때 `Ask privately` 위·아래 ±1px, 패널 보이는 상자·창 안, 진행 줄 상자가 그 안, `toBeInViewport`, 상태 텍스트가 단계 문구와 정확히 같음, 경과가 `/^\d+ s$/`이고 상태 밖, `document.activeElement`가 진행 줄 안이 아님을 단언한다. 390×844에서 다시 한다. 측정값은 attachment로 남긴다.
2. `the requester sees the stages in order and another member gets nothing` — 관찰자 페이지를 같은 사안에 열고 둘 다 `MutationObserver` 기록(support helper `progressLog`)을 건 뒤 소유자가 묻는다. 소유자 기록 = 세 문구 순서 그대로 + 끝에 빈 값, 관찰자 기록 빈 값. 관찰자의 `content()`·`ariaSnapshot()`·`title()`에 세 문구·단계 코드가 없고 관찰자 `ask_topic_ai` 요청이 0이다. 소유자 응답 본문을 `decodeAskFrames`로 읽어 AC 2와 같이 단언하고, 잔여 −1을 본다.
3. `a model timeout ends the progress as an error with the question kept, and asking again works` — `[ip-test:model-timeout]`.
4. `leaving during progress does not cancel the question` — `[ip-test:slow-stages]`, `ModelWait`에서 `page.reload()`. 다시 연 패널에 그 질문의 차례가 하나이고 잔여가 정확히 −1이며, 다시 읽은 뒤 `ask_topic_ai` POST가 0이다(`expect.poll`, 고정 대기 없음).

**e2e 이전(같은 강도).** `support.ts`: `decodeAskFrames(body: Buffer)`(wire framing을 TS로, magic 확인), `askSession(response)`(마지막 `Completed.Answered.session`, 없으면 실패), `askRefusal(response)`(코드 문자열). `ask()`는 `response.body()` → `askSession`으로 같은 반환을 낸다. 스펙: 응답 `json()` → `askSession(response)`(`access-boundary:143`, `answer-reuse:330`, `assistance-panel:528`, `breadth-depth:324`, `expert-request:379`, `facilitation-mode:150`·`:403`, `kf2-demo:116`), `facilitation-mode:354` `text()`에 `"request denied"` → `expect(await askRefusal(response)).toBe("Denied")`, `assistance-panel:523` `ok()`·`text()`는 그대로(상태 200). `ai-session:76-80`·`loseNextResponse`·`facilitation-mode:136,192-194`는 바꾸지 않고 narrow로 확인한다. 줄은 이름으로 다시 찾고 목록을 Notes에 적는다.

**문서.** README: "AI session configuration and e2e"(`:739`)에 진행 단락 하나(요청 응답 스트림, 단계 셋과 뜻, 경과, 요청자만, 끊겨도 작업 계속, 결과 불명과 같은 command, test-kit 표지 둘). 스펙 설명(`progress-tracer.spec.ts`)과 수치 `:1269`는 `--list` 값으로 고친다. CONVENTIONS의 패널 규약에 "진행 줄은 `Ask privately` 옆, 단계만 `role=status`, 경과는 그 밖"을 한 문장으로 넣는다. deferred-work 새 절 "Deferred from: epic-facilitation-initiative 1 progress tracer"에 넣을 것: (a) 실패 코드의 문장 대응을 epic-locale-completion이 타입 분류로 바꿀 것, (b) EXPERIENCE `:196` 단계 예시와 D2의 차이(문서 정정은 오케스트레이터), (c) 시간 초과가 `AskFailUnavailable`로 접힘(D7), (d) Dioxus `JsonStream` 디코더의 조각 경계 한계(D1 근거) — upstream 개선 시 재검토, (e) 14.2가 나머지 세 호출에 같은 `JobProgress`·`send_reporting`을 쓸 것, (f) 11.6이 `JobKindWire`를 확장할 것.

**규모.** `oversized` — 다섯 배치에 걸친 web·wire·application·server·e2e다. 예상: wire 약 250줄(+시험 200), application 약 40줄(+시험 250), web 서버 약 250줄·클라이언트 약 250줄·폼 틀 약 80줄·CSS 약 15줄·카탈로그 약 40줄(+시험 300), server 약 80줄 + 고정물 39줄 + 시험 약 450줄, e2e 새 스펙 약 350줄 + helper 약 100줄 + 이전 약 30줄, 문서. 계획 본문도 1600 토큰을 넘는다(12.23·12.24와 같은 이유: 결정 열, 첫 스트림 사용의 근거, 이전 목록).

## Verification

메인 검증자가 배치 끝마다 실행한다. A8 preflight(`RUST_LOG`·`RUST_BACKTRACE`·`RUSTFLAGS`·`CARGO_TARGET_DIR`·`IDEAPOT_*`, `/mnt/build` 여유, 로그 디렉터리)를 Notes에 적는다. cargo는 `env -u RUST_LOG`로 한 번에 하나, `CARGO_TARGET_DIR`는 상속한다. 로그는 `LOG_DIR=/tmp/ideapot-141-<stage>`. 파이프에는 `set -o pipefail`을 쓰고 원래 명령의 종료 코드를 적는다. **모든 배치**는 `cargo fmt --check`, `cargo clippy -p ideapot-web --features server --all-targets -- -D warnings`, `cargo clippy -p ideapot-web --features web --target wasm32-unknown-unknown -- -D warnings`를 돌린다(12.24 교훈 2).

**Commands:**
- 찾기(시작·끝): `rg -n 'ask_topic_ai' crates e2e`(끝: 서버 함수 하나, web 소비자, 시험 helper뿐); `rg -n 'JsonStream|Streaming::spawn|spawn_pinned' crates`(끝 0, D1); `rg -n 'serde_json::Value|#\[allow' crates/wire/src/progress.rs crates/web/src/ask_progress.rs crates/application/src/ports/progress.rs`(0); `rg -n 'progress|ProgressFrame' crates/server/src/sse crates/application/src/services/notification*`(0 — 진행이 SSE에 닿지 않음); `rg -n 'ip-test:' crates --glob '!crates/server/src/test_model.rs'`(0 — 표지는 test-kit에만).
- K1·K2·K3·K3b·K4: Tasks의 "받아들임" 명령.
- **이른 실제 브라우저 확인(K3b, 다른 e2e보다 먼저):** `/tmp/ideapot-e2e-narrow.sh pg "progress-tracer.spec"` — 시험 1이 1280×900과 390×844에서 통과하고 측정표(`Ask privately` 위·아래 전후, 패널 보이는 상자, 진행 줄 상자, 줄 수)를 Notes에 적는다. 실패하면 멈추고 K3로 돌린다.
- narrow(**PG와 Turso 둘 다**, 스펙 하나씩, 인자 하나 = 그 파일. 전체 게이트보다 먼저): `/tmp/ideapot-e2e-narrow.sh <pg|turso> "<spec>"`로 `progress-tracer.spec`, `private-panel-usability.spec`, `assistance-panel.spec`, `ai-session.spec`, `facilitation-mode.spec`, `answer-reuse.spec`, `access-boundary.spec`, `ai-stale.spec`, `breadth-depth.spec`, `expert-request.spec`, `expert-response.spec`, `kf2-demo.spec`, `invariant-impact.spec`, `objection-ai.spec`, `objection.spec`, `partial-perspective.spec`, `artifact-prd.spec`, `client-relay-settings.spec`, `experience-gate.spec`, `wording-clarification.spec`, `work-mode.spec`, `sharing.spec`(셋째 인자 `with-sharing`, `sharing-defaults`가 이어짐)를 돌린다. 각 로그 `exit=0`. 한 번만 난 15초 시간 초과(`expect.timeout` 15_000)는 같은 백엔드에서 그 스펙만 다시 돌려 분류한다(통과 = 부하 아티팩트, 실패 = 결함). 분류와 로그는 Notes에 적는다.
- 정적: `npm --prefix e2e run check:helpers`·`check:helpers:self-test`·`report:self-test`; 등록 `rg -c '"progress-tracer.spec.ts"' e2e/playwright.config.ts` = 1, `rg -c 'progress-tracer.spec.ts' README.md` ≥ 1; dummy env `--list`가 `Total: 260 tests in 84 files`(다시 계산)이고 새 이름 넷이 있으며 그 밖 목록 diff는 0이다.
- 전체 게이트: `LOG_DIR=/tmp/ideapot-141-gates STAGES="fmt clippy workspace_test pg_ignored conformance xtask_verify wasm_build wasm_clippy license" /tmp/ideapot-32-gates.sh` — `summary.tsv` 모든 단계 0. 추가로 `env -u RUST_LOG cargo clippy --workspace --all-targets --features ideapot-adapters/pg,ideapot-adapters/turso -- -D warnings`, `env -u RUST_LOG cargo test -p ideapot-server --features test-kit --bin ideapot-server test_model`(workspace_test에 test-kit이 없음), `env -u RUST_LOG cargo xtask experience-check`와 `--self-test`. 그다음 `LOG_DIR=/tmp/ideapot-141-e2e STAGES="e2e_pg e2e_turso" /tmp/ideapot-32-gates.sh` — 스택마다 `--list` 수만큼 통과한다.
- 끝: `test ! -e target`; `git diff --name-only <baseline_revision>`와 새 추적 안 된 파일이 Tasks 소유 목록 + 이 계획 파일뿐이다(`docs/devcontainer-host-browser.md`는 손대지 않음); `git diff --name-only <baseline_revision> -- crates/domain crates/adapters crates/kernel migrations` 빈 출력; `.hex`·`wire_envelope.json` 변경 0.
- **가드**(하나씩 바꾸고 실패를 관찰한 뒤 백업으로 복원, `sha256sum -c`로 바이트 확인, 실패한 시험 이름·로그를 Notes에):
  - **G1** sink의 `session_access` 판정 제거 → `access_lost_mid_run_stops_further_stages` 실패.
  - **G2** `ContextAssembly` 호출을 `:379` 앞(인가 전)으로 옮김 → `refusals_before_authorization_enter_no_stage`와 `budget_and_approval_refusals_send_no_progress` 실패.
  - **G3** spawn을 없애고 작업을 스트림 안에서 바로 실행 → `dropping_the_stream_does_not_cancel_the_commit` 실패.
  - **G4** `Progress`에 질문 문장 필드를 더함 → `frames_have_the_exact_wire_shape`·`stages_reach_only_the_requester_in_order` + e2e 시험 2 실패.
  - **G5** 디코더의 조각 사이 버퍼 제거 → `a_stream_split_at_every_byte_decodes_the_same` 실패.
  - **G6** 진행 줄을 제공자 문장 위로 옮김 → `the_progress_line_sits_beside_ask_privately` + e2e 시험 1 실패.
  - **G7** 경과를 `role=status` 안으로 옮김 → `only_the_stage_is_announced` + e2e 시험 1 실패.
  - **G8** `settle`에서 진행을 비우지 않음 → `progress_is_cleared_when_the_request_settles` + e2e 시험 2(끝의 빈 값) 실패.
  - **G9** `Recording`을 `ModelWait` 앞에서 부름 → `the_question_passes_three_stages_in_order` 실패.
  - **G10** `Completed` 없는 끝을 성공으로 처리 → `a_stream_without_completed_is_an_unknown_outcome` 실패.
  - e2e 가드는 G4·G6·G7·G8만 PG에서 새 스펙을 이름으로 돌린다(G1의 권한 상실은 서버 시험으로만 확인한다).

**Manual checks:**
- PG compose 앱에서 1280×900·390×844·한국어(`ip_locale=ko`)로 `[ip-test:slow-stages]` 질문을 묻는다. 단계가 `Ask privately` 옆에 보이고 버튼이 움직이지 않으며, 경과가 1초마다 오르고, Chrome 접근성 창에서 `#ask-ai-progress`가 `status`(polite)이고 경과는 그 밖임을 확인한다. 결과는 Notes에 적는다.

## STOP 항목

**계획 단계: 닫힘(사용자 결정 2026-11-23, Plan Change Log).** D1–D10의 내용은 intent-contract "사용자 결정".

**빌드 중 발견하면 멈추고 보고(괄호 안이 기본값):**

- **B1 — 경계 밖 변경이 필요해진다**(`domain`·`adapters`·이벤트·ledger·권한 판정·마이그레이션, `MessageCodeWire`(D6), `ModelPort`/`ModelError`(D7), D9 밖의 `AppState` 모양). (멈춤.)
- **B2 — Dioxus 동작이 crate 소스 읽기와 다르다**: 매크로가 `Result<ByteStream, ServerFnError>`를 받지 않거나, 계층이 본문을 모아 보내 브라우저가 끝에 한 번에 받거나(e2e 시험 1에서 단계가 하나도 안 보임), 오류가 상태 코드로 나간다. (멈춤, 증거와 함께.)
- **B3 — Playwright `response.body()`가 흘려 보낸 응답 본문을 못 읽는다** [INFERENCE: Chromium fetch에서 읽힌다고 보지만 확인하지 않음]. (멈춤. 대안 — 새 스펙만 `route.fetch()`로 본문을 받고 지연이 필요 없는 단언으로 나눔 — 을 보고.)
- **B4 — 새 직접 의존(`tokio`·`futures-channel`, web server feature)이 라이선스 게이트(`NOTICE` diff)나 wasm 빌드를 바꾼다.** (멈춤.)
- **B5 — 진행 줄이 `Ask privately` 옆에서 두 줄 안에 들지 않거나 버튼이 움직인다**(1280×900·390×844·한국어). (멈춤, 측정과 함께 — D3 재결정.)
- **B6 — 카탈로그 표 밖의 문장이 필요하다.** (멈춤. 승인 뒤 2115부터.)
- **B7 — 옮길 e2e가 목록 밖에 있거나, 같은 강도로 옮길 수 없다**(옛 응답 JSON 자체를 단언). (a) 같은 강도로 옮기고 Notes에 적음 — 기본; (b) 뜻이 옛 동작을 요구하면 멈춤.
- **B8 — spawn된 작업 future가 `Send`가 아니거나 런타임 문제가 난다**(어댑터가 요청 범위 값에 기댐). (멈춤.)
- **B9 — 등록·수치 불일치**(`--list`에 새 이름 없음, 260/84가 아님). (고치고 다시 확인, 원인을 Notes에.)
- **B10 — `experience-check`가 새 요소(진행 줄, 빈 상태 영역)를 위반으로 본다.** (멈춤.)

**위험.**
1. 이 저장소의 첫 스트림 응답이다. 상태를 보지 않는 클라이언트(`magic.rs:244`), 조각 경계에 약한 `JsonStream`(`stream.rs:516-530`, `:626`), 다른 런타임의 `Streaming::spawn` — 이 셋을 D1(wire framing·버퍼 디코더, `tokio::spawn`)로 피하고 B2로 지킨다.
2. 응답 모양 변경의 범위가 넓다: 서버 시험 5파일, e2e 22파일(본문을 읽는 9곳). 약화 위험이 있어 같은 강도 원칙과 파일별 줄 목록으로 막는다.
3. 452px 패널 배치다. 단위 시험이 못 보는 결함이 12.24에 둘 있었다. K3b 실제 브라우저 확인이 먼저다.
4. 끊겨도 작업이 끝까지 간다: 아무도 보지 않은 답에도 차감된다(아키텍처가 정한 동작, 다시 열면 보임). 같은 command 재전송은 command guard(`ai_session.rs:364-367`)로 기다렸다가 재생한다.
5. test-kit 표지가 사용자 글에 있다. 운영에서는 hook이 `None`이고 어댑터는 표지를 모른다. `rg` 확인과 `main.rs` cfg로 지킨다.
6. `form.rs`는 모든 폼의 틀이다. 기본값(진행 없음, slot 없음)에서 마크업이 같음을 기존 SSR 시험과 새 대조 시험으로 지킨다.
7. 12.25 후보(머리글 높이 정리, deferred-work 12.24 절)가 측정값을 바꿀 수 있다 — 새 e2e 단언은 상대 위치(전후 같음, 상자 포함)로 쓴다.
8. 14.2가 같은 경로를 바로 넓힌다 — 계약은 작업 일반으로 둔다(D10).

**의존 이름(모두 확인(HEAD); plan-only는 표시).**
- application: `ask_question` `ai_session.rs:306`, `AiSessionModelPorts` `:63-71`, `AiSessionCommandError` `:33-43`, `ports::ai_session::{ModelPort :211, ModelError :206}`, `ports::determinism::ClockPort :51`, `ports::identity::{with_request_principal :20, RequestIdentity :29}`, `AccessService::session_access`(사용 `routes.rs:164-168`).
- web: `routes::{ai_session_failure :98, owned_ai_session :133, session_payload :253, open_topic_ai_session :627, ask_topic_ai :667, request_principal :1075, load_topic_ai_reflected :549}`, `app_state::{AppState :20, app_state :59}`, `form::{FormStatus :109, classify :157, FormShell :1544, FormRequest :1649, FormModel :1812, settle :2086, drive :2283}`, `command::failure :39`, `assistant_forms::{recorded_turn :41, AskSpec :145, ask_failure :226, AskFormView :285, AskForm :388}`, `controls::{ActionControl, FeedbackMessage :458}`, `machine_text` `:921,923,947-953`.
- wire: `WIRE_SCHEMA_VERSION` `lib.rs:70`, `AskTopicAiRequestWire :527`, `AiSessionWire :539`, `message::RefusalWire :20`.
- server: `test_model::{Scenario :17, from_env :22, TestModel :235}`, `main.rs:215-220,272`.
- plan-only: `wire::progress::{ProgressFrameWire, ProgressStageWire, JobKindWire, JobFailureWire, JobOutcomeWire, stages_of, PROGRESS_MAGIC, MAX_FRAME_BYTES, encode_frame, ProgressDecoder, DecodeError}`, `application::ports::progress::{JobProgress, StageHook, NoProgress}`, `ask_question_with_progress`, `web::ask_progress::{read_ask_stream, refusal_error, stage_text, AskSink}`, `FormRequest::send_reporting`, `FormModel::{progress, progressed}`, `ProgressShown`, `FormShell.beside_submit`, `AppState.ai_stage_hook`, `#ask-ai-progress`, `#ask-ai-progress-line`, `.form-progress`, `Msg::{ProgressAskContext, ProgressAskModel, ProgressAskSaving, ProgressElapsed}`, `test_model::{stage_hook, SLOW_STAGES, MODEL_TIMEOUT}`, `server/tests/{ask_progress_access.rs, support/ask.rs}`, `e2e/progress-tracer.spec.ts`, support `decodeAskFrames`·`askSession`·`askRefusal`·`progressLine`·`progressLog`.
