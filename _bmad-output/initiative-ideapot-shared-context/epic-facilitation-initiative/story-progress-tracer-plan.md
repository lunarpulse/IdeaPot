---
title: '진행 상태 tracer: 비공개 질문 하나에 단계와 경과 표시'
type: 'feature'
ticket: '1'
created: '2026-11-23'
status: done
baseline_revision: '59d6e79de15efa688397cc569b1002425c8dd4a2'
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

- [x] **K1 — wire 계약과 application 단계** (소유: 빌더 A) `crates/wire/src/progress.rs`(새: `ProgressFrameWire`, `ProgressStageWire`, `JobKindWire`, `JobFailureWire`, `JobOutcomeWire`, `stages_of`, `PROGRESS_MAGIC`, `MAX_FRAME_BYTES`, `encode_frame`, `ProgressDecoder`), `crates/wire/src/lib.rs`(모듈·re-export), `crates/application/src/ports/progress.rs`(새: `JobProgress`, `StageHook`, `NoProgress`), `crates/application/src/ports/mod.rs`, `crates/application/src/services/ai_session.rs`(`ask_question_with_progress` + 세 호출, `ask_question`은 `NoProgress`로 위임), `crates/application/src/lib.rs`(re-export), `crates/application/tests/ai_session.rs`(새 시험). Design Notes "registry"·"프레임"·"application 단계"·"시험 K1"을 따른다. -- 계약 한 곳, 단계 위치.
  - 받아들임: `env -u RUST_LOG cargo fmt --check`; `env -u RUST_LOG cargo test -p ideapot-wire progress`; `env -u RUST_LOG cargo test -p ideapot-application --test ai_session`; `env -u RUST_LOG cargo clippy -p ideapot-web --features server --all-targets -- -D warnings`; `env -u RUST_LOG cargo clippy -p ideapot-web --features web --target wasm32-unknown-unknown -- -D warnings`(wire가 wasm에 들어감). 새 시험 이름이 `running` 목록에 있다. 가드 G2·G4·G5·G9를 관찰한다.
- [x] **K2 — 서버 작업·스트림·test-kit** (소유: 빌더 B) `crates/web/src/ask_progress.rs`(새. server cfg: 작업 spawn·`AskSink`·실패 코드 매핑. 모든 cfg: 클라이언트 소비자 `read_ask_stream`), `crates/web/src/routes.rs`(`ask_topic_ai` 서명·본문), `crates/web/src/assistant_forms.rs`(`send`만: 스트림을 끝까지 읽어 같은 receipt — 진행 보고는 K3), `crates/web/src/lib.rs`(모듈), `crates/web/src/app_state.rs`(`ai_stage_hook`), `crates/web/Cargo.toml`(server feature에 `tokio`(rt)·`futures-channel`), `crates/server/src/main.rs`(test-kit이면 `test_model::stage_hook()`, 아니면 `None`), `crates/server/src/test_model.rs`(표지 둘, `StageHook` 구현, 시험), 서버 시험 38파일의 `AppState { … }`(`ai_stage_hook: None,` — 목록은 `rg -l 'AppState \{' crates/server/tests`로 만들어 Notes에 적는다), `crates/server/tests/support/ask.rs`(새: 스트림 수집 helper)와 그것을 쓰는 서버 시험 5파일, `crates/server/tests/ask_progress_access.rs`(새). Design Notes "서버 작업"·"실패 코드"·"test-kit"·"시험 K2". -- 전송, AD-8 프레임마다, 끊김 내성.
  - 받아들임: `cargo fmt --check`; `env -u RUST_LOG cargo test -p ideapot-server --test ask_progress_access --test attention_access --test breadth_depth_access --test expert_request_access --test sharing_access --test wording_clarification_access`; `env -u RUST_LOG cargo test -p ideapot-server --features test-kit --bin ideapot-server test_model`; 두 clippy(K1과 같은 명령) + `env -u RUST_LOG cargo clippy -p ideapot-server --all-targets --features test-kit -- -D warnings`. 가드 G1·G3을 관찰한다.
- [x] **K3 — 웹 진행 줄** (소유: 빌더 C) `crates/web/src/form.rs`(`FormRequest::send_reporting` 기본 메서드, `FormModel.progress`·`progressed`·`settle`/`reset`에서 비움, `drive`가 보고 closure를 넘김, `FormShell`의 선택 prop `beside_submit`), `crates/web/src/assistant_forms.rs`(`send_reporting` 구현, `AskFormView`의 진행 줄, `AskForm`의 1초 tick — `web` cfg만), `crates/web/src/ask_progress.rs`(단계 → `Msg` 대응), `crates/web/src/i18n.rs`·`i18n/en.rs`·`i18n/ko.rs`(2111–2114), `crates/web/src/locale_ssr_tests.rs`, `style/tailwind.css`(`.form-progress`), `crates/web/src/controls.rs` 시험(CSS 규칙). Design Notes "표시"·"카탈로그"·"시험 K3". -- S-03 표시.
  - 받아들임: `cargo fmt --check`; `env -u RUST_LOG cargo test -p ideapot-web --features server --lib -- assistant_forms form private_facilitator controls i18n locale_ssr ask_progress`, 그다음 `cargo test -p ideapot-web --features server --lib` 전체(수치를 Notes에); 두 clippy; `env -u RUST_LOG cargo xtask experience-check`와 `--self-test`. 가드 G6·G7·G8·G10을 관찰한다.
- [x] **K3b — 이른 실제 브라우저 확인** (소유: e2e 작업자 D) `e2e/progress-tracer.spec.ts`(새: 시험 1 "배치"만 먼저), `e2e/support.ts`(`decodeAskFrames`·`askSession`·`askRefusal`·`progressLine`·`progressLog` helper, 그리고 `ask()`가 프레임에서 세션을 읽게), `e2e/playwright.config.ts`(`testMatch` 맨 앞), `README.md`(스펙 목록에 한 줄 — 등록 몫만). **K3 직후, 다른 e2e보다 먼저** 실제 Chromium·PG 스택에서 `/tmp/ideapot-e2e-narrow.sh pg "progress-tracer.spec"`를 돌려 1280×900·390×844 측정값을 Notes에 적는다. 실패하면 K4로 가지 않고 K3 소유자에게 돌린다(B5). -- 12.24 교훈 1(단위·CSS 문자열 시험이 배치 결함 둘을 놓쳤다). (K3b 결과: B3 때문에 helper는 `progressLine`류와 `askLayout`만 두고 본문 helper·`ask()` 이전은 K4로 — Notes "K3b".)
  - 받아들임: `npm --prefix e2e run check:helpers`·`check:helpers:self-test`; 바꾼 TS `tsc --noEmit`(12.24와 같은 설정) 오류 0; `rg -c '"progress-tracer.spec.ts"' e2e/playwright.config.ts` = 1; narrow PG `exit=0`과 측정표.
- [x] **K4 — e2e 나머지·이전·문서** (소유: e2e 작업자 D — `e2e/progress-tracer.spec.ts` 시험 2–4, `e2e/support.ts`, 옮길 스펙 8파일. 빌더 C — `README.md`("AI session configuration and e2e" 단락·수치·스펙 설명), `CONVENTIONS.md`(패널 규약에 진행 줄), `_bmad-output/initiative-ideapot-shared-context/deferred-work.md`(새 절)). Design Notes "새 스펙"·"e2e 이전"·"문서". -- 두 사용자 증명과 이전.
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

### K1 (빌더 A, 2026-11-23)

**A8 preflight.** `RUST_LOG=debug`(모든 cargo는 `env -u RUST_LOG`로 실행), `RUST_BACKTRACE=1`, `RUSTFLAGS` 없음, `CARGO_TARGET_DIR=/mnt/build/cargo-magicpot`(상속), `IDEAPOT_*` 없음, `/mnt/build` 여유 222G(76% 사용). 로그 `LOG_DIR=/tmp/ideapot-141-k1`(`preflight.txt`, `final-*.log`, `guard-G*.log`). cargo는 한 번에 하나만 돌렸다.

**바꾼 파일.** 새 `crates/wire/src/progress.rs`, `crates/application/src/ports/progress.rs`. 수정 `crates/wire/src/lib.rs`(`pub mod progress; pub use progress::*;`), `crates/application/src/ports/mod.rs`(모듈·`pub use progress::{JobProgress, NoProgress, StageHook}`), `crates/application/src/lib.rs`(같은 re-export + `ask_question_with_progress`), `crates/application/src/services/ai_session.rs`, `crates/application/tests/ai_session.rs`(새 시험 7개와 helper). golden `.hex`·`wire_envelope.json`·`MessageCodeWire`·`ModelPort`/`ModelError`·domain·adapters·kernel·migrations 변경 0(`git diff --name-only 59d6e79 -- crates/domain crates/adapters crates/kernel migrations` 빈 출력). `rg -n 'serde_json::Value|#\[allow' crates/wire/src/progress.rs crates/application/src/ports/progress.rs` 0건.

**계약(K2가 쓰는 이름).**
- `ideapot_wire::{PROGRESS_MAGIC: [u8; 4] = *b"IPF1", MAX_FRAME_BYTES: usize = 16 MiB, JobKindWire { PrivateQuestion }, ProgressStageWire { ContextAssembly, ModelWait, Recording, #[serde(other)] Unknown }, stages_of(JobKindWire) -> &'static [ProgressStageWire], JobFailureWire { NotFound, Unauthenticated, Denied, BudgetExhausted, Conflict, AiUnavailable, InvalidRequest, Unavailable, #[serde(other)] Unknown }, JobOutcomeWire { Answered { session: AiSessionWire }, Refused(JobFailureWire) }, ProgressFrameWire(#[serde(tag = "frame")] { Progress { schema_version, job, stage, elapsed_s: u32 }, Completed { schema_version, outcome }, #[serde(other)] Unknown }), encode_frame(&ProgressFrameWire) -> Result<Vec<u8>, EncodeError>, EncodeError { Serialize, Oversized }, ProgressDecoder::{new(), push(&mut self, &[u8]) -> Result<Vec<ProgressFrameWire>, DecodeError>, into_unframed_body(self) -> Option<Vec<u8>>}, DecodeError { NotProgressStream, Malformed }}`. `schema_version`에는 `WIRE_SCHEMA_VERSION`을 넣는다. 스트림은 `PROGRESS_MAGIC`을 먼저 보내고 프레임마다 `encode_frame`의 바이트를 보낸다.
- `ideapot_application::{JobProgress (async fn entered(&self, job: JobKindWire, stage: ProgressStageWire)), NoProgress, StageHook (async fn after_stage(&self, stage: ProgressStageWire, question: &str)), ask_question_with_progress(ports: &AiSessionModelPorts<'_>, principal: &Principal, request: AskQuestionRequest<'_>, progress: &dyn JobProgress) -> Result<AiSessionResult, AiSessionCommandError>}`. `ask_question` 서명은 그대로이고 `&NoProgress`로 위임한다. 단계 호출 자리: `ContextAssembly`는 소진 판정(`exhausted && !resumed`) 뒤·내용 id 생성 전, `ModelWait`는 승인 재판정 뒤 `model.answer` 직전(**R141에서 바뀜**: 이제 조립 직후, 호출 직전 접근·맥락·승인 재확인 **앞** — 아래 "리뷰 수정(R141)" 2), `Recording`은 모델 성공 직후(호출 뒤 맥락 재확인 전). `StageHook`은 application에서 부르지 않는다(K2의 `AskSink`가 단계 보고 뒤 부른다).

**HEAD 이름·계획과 다른 점(계획 밖 결정).**
- `encode_frame`의 반환을 계획에 없던 `EncodeError { Serialize, Oversized }`로 했다. 직렬화 실패와 `MAX_FRAME_BYTES` 초과를 서버가 보내기 전에 알도록(디코더가 거절할 프레임을 만들지 않음). K2는 이 오류를 `Completed(Refused(Unavailable))` 등으로 다룬다.
- `ProgressDecoder`에 `new()`와 `into_unframed_body(self) -> Option<Vec<u8>>`를 더했다. magic이 아니면 디코더가 받은 바이트를 그대로 들고 있고(이후 `push`도 계속 모으며 `NotProgressStream`), 소비자가 본문 전체를 오류 payload로 읽을 때 쓴다. `Malformed` 뒤는 계속 `Malformed`(버퍼 비움)다.
- `JobKindWire`·`JobOutcomeWire`에는 계획 모양대로 `Unknown`이 없다(모르는 종류·결과 → `Malformed` → 결과 불명).
- 시험 고정물: `hidden_materials_do_not_change_the_stages`는 `ReadFixture` 대신 저장소 기반(`summary_material_fixture` + `approve_data_processing` + `open_ai_session`)으로 돌린다. 숨은 쪽은 구성원 31의 `Registrant` 자료 하나와 그것을 인용한 주장 하나를 더하고, 두 쪽 모두 답을 받으며 숨은 쪽 사건 수가 더 많음을 확인한다. `a_late_conflict_stops_after_recording`는 모델 답 중에 요청자를 사안에서 빼는 가짜 모델(`RemovingModel`)을 쓴다. [INFERENCE] 고정물의 workbench 스냅샷이 고정이라 `Conflict`는 `:642-655` 재확인이 아니라 commit 쪽 판정에서 나지만, 단계열(`ContextAssembly, ModelWait, Recording`)과 결과(`Conflict`, 기록은 제거 사건 1개뿐)는 매트릭스 행과 같다.
- 계획 밖 추가 확인: `cargo clippy -p ideapot-wire -p ideapot-application --all-targets -- -D warnings`(K1 시험 코드까지). 처음에 `clippy::single_element_loop` 하나(wire 시험의 `for job in [JobKindWire::PrivateQuestion]`)가 나와 시험 모듈 상수 `JOBS`로 고쳤다.

**명령과 결과(최종, 모두 `env -u RUST_LOG`).**
- `cargo fmt --check` exit 0(3s, `final-fmt.log`).
- `cargo test -p ideapot-wire progress` exit 0(10s, `final-wire.log`): `progress::tests::` 7 passed — `frames_have_the_exact_wire_shape`, `progress_frames_carry_no_text_or_ids`, `a_stream_split_at_every_byte_decodes_the_same`, `an_unframed_body_is_not_a_progress_stream`, `oversized_or_broken_frames_are_malformed`, `unknown_stage_and_frame_decode_as_unknown`, `every_job_lists_its_stages_in_order`(나머지 바이너리는 필터로 0).
- `cargo test -p ideapot-application --test ai_session` exit 0(16s, `final-app.log`): 38 passed(기존 31 + 새 7 — `the_question_passes_three_stages_in_order`, `refusals_before_authorization_enter_no_stage`(없는 세션·남의 세션·한도 소진·세션 소진·승인 없음·다른 사안 승인·입력 예산 없음), `a_replayed_command_enters_no_stage`, `a_model_failure_stops_after_model_wait`, `a_late_conflict_stops_after_recording`, `hidden_materials_do_not_change_the_stages`, `progress_adds_no_ledger_event`(진행 판·비진행 판의 결과와 `events()` 전체가 같음)).
- `cargo clippy -p ideapot-web --features server --all-targets -- -D warnings` exit 0(44s, 경고 0, `final-clippy-server.log`).
- `cargo clippy -p ideapot-web --features web --target wasm32-unknown-unknown -- -D warnings` exit 0(20s, 경고 0, wire 포함, `final-clippy-wasm.log`).
- `cargo clippy -p ideapot-wire -p ideapot-application --all-targets -- -D warnings` exit 0(23s, `final-clippy-k1.log`).
- 끝: `ls target` → 없음(exit 2).

**가드(백업 `/tmp/ideapot-141-k1/{ai_session.rs,progress.rs}.bak`, `guard.sha256`, 복원 뒤 매번 `sha256sum -c` 둘 다 OK).**
- G2(`ContextAssembly` 호출을 입력 예산 판정 앞으로) → `refusals_before_authorization_enter_no_stage` FAILED, 37 passed 1 failed(`guard-G2.log`). `budget_and_approval_refusals_send_no_progress`는 K2 시험이라 K2에서 관찰한다.
- G4(`Progress`에 `question: String`을 더하고 시험의 생성 자리 세 곳에 값을 채움) → `frames_have_the_exact_wire_shape`·`progress_frames_carry_no_text_or_ids`·`unknown_stage_and_frame_decode_as_unknown` FAILED(`guard-G4.log`). 서버·e2e 쪽 G4는 K2·K3b 몫.
- G5(디코더 끝의 `self.buffer.drain(..start)`를 `self.buffer.clear()`로) → `a_stream_split_at_every_byte_decodes_the_same` FAILED, 6 passed 1 failed(`guard-G5.log`).
- G9(`Recording` 호출을 `ModelWait` 앞으로) → `the_question_passes_three_stages_in_order`와 단계열을 단언하는 나머지 5개 FAILED, 32 passed 6 failed(`guard-G9.log`).

**다음 배치에 남는 것.** K1 밖의 시험 묶음은 돌리지 않았다. `ask_question` 서명이 그대로이고 web(server `--all-targets`·wasm) clippy가 컴파일되므로 K1 때문에 옮겨야 할 기존 시험은 없다고 본다 [INFERENCE: 다른 crate의 시험 실행으로 확인하지 않음 — K5 전체 게이트가 확인]. 빌드 중 STOP B1–B10 해당 없음.

### K2 (빌더 B, 2026-11-23)

**A8 preflight.** `RUST_LOG=debug`(모든 cargo는 `env -u RUST_LOG`), `RUST_BACKTRACE=1`, `RUSTFLAGS` 없음, `CARGO_TARGET_DIR=/mnt/build/cargo-magicpot`(상속), `IDEAPOT_*` 없음, `/mnt/build` 여유 221G(76% 사용), 시작 때 `target` 없음, 돌던 cargo 없음. 로그 `LOG_DIR=/tmp/ideapot-141-k2`(`preflight.txt`, `dev-*.log`, `final-*.log`, `guard-G*.log`). cargo는 한 번에 하나만 돌렸다.

**바꾼 파일.** 새 `crates/web/src/ask_progress.rs`, `crates/server/tests/support/ask.rs`, `crates/server/tests/ask_progress_access.rs`. 수정 `crates/web/src/routes.rs`(`ask_topic_ai` 서명·본문만), `crates/web/src/assistant_forms.rs`(`send`만), `crates/web/src/lib.rs`(`pub(crate) mod ask_progress;`), `crates/web/src/app_state.rs`(`ai_stage_hook`), `crates/web/Cargo.toml`(server feature에 `dep:tokio`(rt)·`dep:futures-channel`), `Cargo.lock`(`ideapot-web` 의존 목록에 `futures-channel` 한 줄 — Cargo.toml의 기계적 결과), `crates/server/src/main.rs`, `crates/server/src/test_model.rs`, 서버 시험 38파일의 `AppState { … }`에 `ai_stage_hook: None,` 한 줄(목록, `rg -l 'ai_stage_hook: None,' crates/server/tests` = 38: ai_input_budget_config, artifact_access, artifact_attention_access, attachment_access, attention_access, breadth_depth_access, client_relay_access, client_relay_attention_access, client_relay_context_access, client_relay_correction_access, client_relay_interpretation_access, client_relay_record_access, client_relay_result_review_access, client_relay_review_access, concept_access, concept_correction_access, connector_credential_access, execution_access, execution_freeze_access, expert_request_access, handoff_access, impact_review_access, individualized_questions_access, officialization_access, online_material_access, premise_links_access, reconsideration_access, scope_objection_access, sharing_access, topic_agreement_access, topic_context_change_access, topic_detail_access, topic_list_access, topic_understanding_access, topic_workbench_access, wording_clarification_access, wording_refinement_access, work_mode_access). `rg -l 'AppState \{' crates/server/tests`는 이제 39(새 `ask_progress_access.rs`가 hook을 `Some`으로 둔다). 옮긴 5파일(`attention_access`, `breadth_depth_access`, `expert_request_access`, `sharing_access` 두 곳, `wording_clarification_access`)은 `mod support { pub mod ask; }` + `support::ask::answered(stream).await`로 같은 단언을 유지한다. domain·adapters·kernel·migrations·golden·`MessageCodeWire`·`ModelPort`/`ModelError`·이벤트·권한 판정 변경 0.

**K3가 쓰는 이름(`crates/web/src/ask_progress.rs`).**
- 클라이언트(모든 cfg): `pub(crate) async fn read_ask_stream(stream: dioxus::fullstack::ByteStream, on_progress: impl FnMut(JobKindWire, ProgressStageWire, u32)) -> Result<AiSessionWire, ServerFnError>`. `Progress`마다 `on_progress(job, stage, elapsed_s)`를 부른다(다른 `schema_version`의 `Progress`는 `stage = ProgressStageWire::Unknown`으로 넘겨 K3가 `AskWorking`을 고르게 함). `Completed(Answered)` → `Ok(session)`, `Completed(Refused(c))` → `Err(refusal_error(c))`, 다른 버전의 `Completed`·`Malformed`·조각 오류·`Completed` 없는 끝 → `Err(ServerFnError::Request(RequestError::Decode(..)))`(→ `FormStatus::Unknown`). magic이 없는 본문은 끝까지 모아 `{message, code}`로 읽어 `ServerFnError::ServerError { message, code, details: None }`(읽지 못하면 `Unknown`)이고, 그래서 미들웨어 401은 지금처럼 `FormStatus::TopicUnavailable`이다. 첫 `Completed` 뒤 조각은 읽지 않는다.
- `pub(crate) fn refusal_error(JobFailureWire) -> ServerFnError`: `NotFound`→`machine_text::NOT_FOUND`, `Unauthenticated`→`UNAUTHENTICATED_MESSAGE`, `Denied`→`REQUEST_DENIED`, `BudgetExhausted`→`BUDGET_EXHAUSTED`, `Conflict`→`REQUEST_CONFLICT`, `AiUnavailable`→`AI_UNAVAILABLE`, `InvalidRequest`→`"invalid request"`, `Unavailable`·`Unknown`→`"session unavailable"`(→ `AskNotAnswered`). 두 리터럴은 모듈 상수(`SESSION_UNAVAILABLE`, `INVALID_REQUEST`)다.
- K2의 `AskTopicAiRequestWire::send`는 `read_ask_stream(stream, |_, _, _| {})`로 진행을 버린다. K3의 `send_reporting`은 같은 함수에 보고 closure를 넘기면 된다(`ProgressShown`은 K3가 정의 — K2가 만들면 읽히지 않는 필드로 dead_code 경고가 나서 두지 않았다). 단계 → `Msg` 대응(`stage_text`)도 K3 몫이다.
- 서버(server cfg): `pub(crate) async fn ask_stream(AskTopicAiRequestWire) -> ByteStream`(routes의 `ask_topic_ai`가 `Ok(..)`로 감싼다), 내부 `AskJob`, `AskSink`, `failure_code(AiSessionCommandError) -> JobFailureWire`(Design Notes 표 그대로), `served_failure(&ServerFnError) -> Option<JobFailureWire>`.
- test-kit 표지(`crates/server/src/test_model.rs`만): `[ip-test:slow-stages]`가 질문에 있으면 `stage_hook()`이 단계 보고 뒤마다 1200ms 쉰다(단, 요청자 스트림이 닫힌 뒤의 단계에서는 hook을 부르지 않는다 — 아래). `[ip-test:model-timeout]`이 prompt에 있으면 `FixedAnswer`가 3000ms 뒤 `ModelError::Unavailable` → 스트림은 `ContextAssembly`, `ModelWait`, `Completed(Refused(AiUnavailable))` → 화면 `AskFailUnavailable`. `AI_TEST_SCENARIO=fixed-answer`가 필요하다(`failure`는 표지와 무관하게 바로 실패). 운영 조립(`main.rs` test-kit 아님)은 `ai_stage_hook = None`이다.

**서버 작업 모양(계획과 다른 점·계획 밖 결정).**
- 사전 판정(`owned_ai_session` → 주체 → 모델 id → 한도·입력 예산 → id 파싱)은 `ask_progress::prepare`가 지금 순서대로 하고, 거절은 magic + `Completed(Refused(code))` 하나다. `owned_ai_session`·`session_payload`가 돌려주는 `ServerFnError` 문장을 `served_failure`가 코드로 바꾼다(`"not found"`→`NotFound`, `"unauthenticated"`→`Unauthenticated`, `"request denied"`→`Denied`, `"AI response unavailable"`→`AiUnavailable`, 그 밖→`Unavailable`). 단 `command::failure`가 결과 불명으로 읽는 `"unavailable"`·`"Topic workbench unavailable"`은 코드가 없으므로 `Completed` 없이 스트림을 닫는다(→ `FormStatus::Unknown`, 같은 command 재전송이 재생). 이유: 커밋 뒤 세션 읽기 실패를 `Refused`로 보내면 폼이 "기록 안 됨"으로 보고 새 command를 만들어 이중 차감이 될 수 있다. 계획 "실패 코드"의 서버 쪽 매핑(`AiSessionCommandError` → 코드)은 표 그대로다.
- 받은 시각 `started`는 사전 판정 **전**(`prepare` 첫 줄, 서버가 요청을 받은 시점)에 잡는다. 경과 = `max(이전, (now − started).max(0) / 1000)`(`AtomicU32::fetch_max`).
- `AskSink::entered`: 닫혔으면(`UnboundedSender::is_closed`, 수신자가 끊겼거나 이미 `Completed`) 아무것도 안 함(hook도 부르지 않음) → `session_access`가 허용이 아니면 `Completed(Refused(NotFound))` 후 닫음 → `Progress` 전송 → hook. 마지막 `Completed`도 보내기 직전에 `session_access`를 다시 판정한다(권한을 잃었으면 `Refused(NotFound)`). 프레임 인코딩 실패(`EncodeError`)는 그 프레임 없이 채널을 닫는다(결과 불명) — 빌더 A가 예상한 `Refused(Unavailable)` 대신, 같은 이유(기록됐을 수 있음).
- `JobProgress`를 `async_trait` 없이 그 확장 서명(`fn entered<'life0, 'async_trait>(…) -> Pin<Box<dyn Future<Output = ()> + Send + 'async_trait>>`)으로 직접 구현했다. web에 `async-trait` 의존을 더하지 않으려고(계획의 Cargo 목록은 `tokio`·`futures-channel`뿐).
- 계획의 "시험을 위해 handle을 돌려주는 내부 함수"는 두지 않았다. 끊김 시험은 상한 있는 반복 읽기로 충분하고, 쓰지 않는 함수는 dead_code다.
- `tokio::spawn`된 작업 future가 `Send + 'static`으로 컴파일됐다(B8 해당 없음). `Streaming::spawn`·`JsonStream` 0건.
- `test_model.rs` 시험은 `tokio::time::pause` 대신 실제 시간을 쓴다(`timeout(지연 − 200ms)`가 끝나지 않음 → 끝까지 기다려 결과 확인, 표지 없는 쪽은 `timeout(Duration::ZERO)`). `pause`는 tokio `test-util` feature가 필요하고 서버 Cargo.toml은 K2 소유 목록 밖이라서다. 두 시험이 약 4.2초 걸린다.
- `ask_progress_access.rs`: 바이너리마다 `AppState`가 하나(`OnceLock`)라 여덟 시험이 `tokio::sync::OnceCell` 세계 하나를 공유하고 `tokio::sync::Mutex` 하나로 차례로 돈다. 시험마다 자기 사안을 연다. hook은 질문 문장별 동작(시계 전진, 첫 단계 뒤 요청자 제거, 첫 단계 뒤 대기)을 가진다. "다른 구성원에게 아무것도 없음"은 서버 시험에서 `durable_doorbell` 울림 수가 그대로임(변경 알림 0)과 `Progress` JSON의 키 집합(`deny_unknown_fields`)·질문 문장·UUID 꼴 0으로 확인한다. 관찰자 화면 쪽은 e2e(K3b·K4) 몫이다.
- 시험 K2 이름 여덟 개는 계획 그대로다. 추가로 `ask_progress.rs` 단위 시험 둘: `every_refusal_code_says_what_its_sentence_said`(모든 `AiSessionCommandError`에서 스트림 경로의 폼 분류 = 지금의 `ai_session_failure` 분류, 모든 `JobFailureWire`의 `Msg`), `the_reader_reports_stages_and_ends_at_the_outcome`(조각 분할, 다른 버전 → `Unknown` 단계, `Completed` 뒤 조각 안 읽음, `Completed` 없는 끝 → `Unknown`, magic 없는 401 JSON → 지금과 같은 `ServerError{401}`·`TopicUnavailable`, 읽을 수 없는 본문 → `Unknown`). K3의 `a_stream_without_completed_is_an_unknown_outcome`(G10)과 이름이 겹치지 않는다.

**가드(백업 `/tmp/ideapot-141-k2/{ask_progress.rs,ai_session.rs,progress.rs}.bak`, `guard.sha256`, 복원 뒤 매번 `sha256sum -c` 세 파일 OK). 모두 `cargo test -p ideapot-server --test ask_progress_access`.**
- G1(`AskSink::allowed`의 본문을 `true`로 — `session_access` 판정 제거) → `access_lost_mid_run_stops_further_stages` FAILED(`left: Refused(Conflict)`, `right: Refused(NotFound)`), 7 passed 1 failed(`guard-G1.log`).
- G3(spawn한 작업을 수신자가 닫히면 `abort`하는 감시 task를 붙임 — 작업 수명을 응답 소비에 묶는 효과. web 의존에 Stream 결합자가 없어 "스트림 안에서 실행"을 문자 그대로 쓰는 대신 같은 효과의 변형을 썼다) → `dropping_the_stream_does_not_cancel_the_commit` FAILED(`the question committed`, left 0 right 1, 상한 5초 뒤), 7 passed 1 failed(`guard-G3.log`).
- G2 서버 쪽(빌더 A 파일 `ai_session.rs`에서 `ContextAssembly` 호출을 입력 예산 판정 앞으로 임시 이동) → `budget_and_approval_refusals_send_no_progress` FAILED(소진 거절 앞에 `Progress(ContextAssembly)`), 7 passed 1 failed(`guard-G2.log`).
- G4 서버 쪽(`wire/src/progress.rs`의 `Progress`에 `question: String`, sink가 질문을 채움, 소비자 패턴에 `..`) → `stages_reach_only_the_requester_in_order` FAILED(프레임 JSON에 `"question":"Stage order sentinel"`), 7 passed 1 failed(`guard-G4.log`). e2e 쪽 G4는 K3b·K4 몫.

**명령과 결과(최종, 가드 복원 뒤, 모두 `env -u RUST_LOG`, 차례로 하나씩, 로그 `final-*.log`, 경고 0).**
- `cargo fmt --check` exit 0(2s). 개발 중 `cargo fmt`를 두 번 돌렸고 바뀐 파일은 K2 새 파일 셋뿐이었다(첫 번째 전후 `git status` 파일 집합 동일).
- `cargo test -p ideapot-server --test ask_progress_access --test attention_access --test breadth_depth_access --test expert_request_access --test sharing_access --test wording_clarification_access` exit 0(400s, 대부분 빌드): `ask_progress_access` 8 passed(`stages_reach_only_the_requester_in_order`, `missing_and_foreign_sessions_get_the_same_refusal_before_any_stage`, `budget_and_approval_refusals_send_no_progress`, `access_lost_mid_run_stops_further_stages`, `dropping_the_stream_does_not_cancel_the_commit`, `a_model_failure_completes_as_ai_unavailable_with_nothing_recorded`, `progress_adds_no_ledger_event_and_no_sse_notice`, `hidden_materials_do_not_change_the_progress_frames`), 옮긴 다섯 바이너리 각 1 passed.
- `cargo test -p ideapot-server --features test-kit --bin ideapot-server test_model` exit 0(10s): 13 passed(기존 11 + `the_timeout_marker_fails_as_unavailable_after_a_delay`, `the_stage_hook_waits_only_for_marked_questions`, 3.00s).
- 계획 밖 추가: `cargo test -p ideapot-web --features server --lib ask_progress` exit 0(102s): 2 passed(위 단위 시험 둘), 1272 filtered.
- `cargo clippy -p ideapot-web --features server --all-targets -- -D warnings` exit 0(41s).
- `cargo clippy -p ideapot-web --features web --target wasm32-unknown-unknown -- -D warnings` exit 0(21s).
- `cargo clippy -p ideapot-server --all-targets --features test-kit -- -D warnings` exit 0(35s).
- 찾기: `rg -n 'JsonStream|Streaming::spawn|spawn_pinned' crates` 0건; `rg -n 'serde_json::Value|#\[allow' crates/wire/src/progress.rs crates/web/src/ask_progress.rs crates/application/src/ports/progress.rs crates/server/tests/ask_progress_access.rs crates/server/tests/support/ask.rs` 0건; `rg -n 'progress|ProgressFrame' crates/server/src/sse` 0건(계획의 `crates/application/src/services/notification*` 경로는 이 저장소에 없음); `rg -n 'ip-test:' crates --glob '!crates/server/src/test_model.rs'` 0건; `rg -n 'ask_topic_ai' crates` = 서버 함수 하나(`routes.rs`), web 소비자(`assistant_forms.rs` `send`), 서버 시험 import·호출과 문서 주석뿐; `git diff --name-only 59d6e79 -- crates/domain crates/adapters crates/kernel migrations` 빈 출력.
- 끝: `ls target` → 없음(exit 2).

**다음 배치에 남는 것.** K3: `send_reporting`·`ProgressShown`·`stage_text`·진행 줄·카탈로그 2111–2114(위 "K3가 쓰는 이름"). K3b·K4: e2e의 `decodeAskFrames` 등은 위 framing 그대로(magic `IPF1` + `u32` BE 길이 + JSON)이고 거절도 상태 200의 스트림이다. 전체 서버 시험(`cargo test --workspace`)·PG·Turso·라이선스(`NOTICE`, 새 직접 의존 `tokio`·`futures-channel`은 이미 의존 그래프에 있음 [INFERENCE: cargo-about를 돌리지 않음])는 K5. 빌드 중 STOP B1–B10 해당 없음.

### K3 (빌더 C, 2026-11-23)

**A8 preflight.** `RUST_LOG=debug`(모든 cargo는 `env -u RUST_LOG`), `RUST_BACKTRACE=1`, `RUSTFLAGS` 없음, `CARGO_TARGET_DIR=/mnt/build/cargo-magicpot`(상속), `IDEAPOT_*` 없음, `/mnt/build` 여유 217G(77% 사용), 시작 때 `target` 없음, 돌던 cargo 없음, HEAD `59d6e79de1`. 로그 `LOG_DIR=/tmp/ideapot-141-k3`(`preflight.txt`, `dev-*.log`, `guard-G*.log`, `final-*.log`, `final-summary.txt`). cargo는 한 번에 하나만 돌렸다. K1·K2의 커밋 안 된 작업은 되돌리거나 다시 포맷하지 않았다(아래 K2 결함 수정 한 건은 오케스트레이터 승인).

**바꾼 파일.** `crates/web/src/form.rs`, `crates/web/src/assistant_forms.rs`, `crates/web/src/ask_progress.rs`, `crates/web/src/machine_text.rs`(계획 밖, 아래), `crates/web/src/i18n.rs`, `crates/web/src/i18n/en.rs`, `crates/web/src/i18n/ko.rs`, `crates/web/src/locale_ssr_tests.rs`, `crates/web/src/controls.rs`(시험만), `style/tailwind.css`. wire·application·server·e2e·문서 변경 0. `cargo fmt`는 한 번 돌렸고 바뀐 파일은 K3의 `assistant_forms.rs`·`controls.rs`뿐이었다(전후 md5 비교).

**구현(이름).**
- `form.rs`: `ProgressShown { job: JobKindWire, stage: ProgressStageWire, elapsed_s: u32 }`(Copy). `FormRequest::send_reporting(self, report: impl FnMut(ProgressShown) + 'static)` 기본 메서드(`self.send()`). `FormModel.progress: Option<ProgressShown>`, `FormModel::progressed(generation, shown)`(같은 generation이고 `retry.pending`일 때만 적용), `settle`이 generation 확인 직후 어떤 결과든 `progress = None`, `reset`은 `Default`로 비움. `drive`의 `Send`는 `send_reporting`에 그 slot의 `model.write().progressed(generation, shown)` closure를 넘긴다. `FormHandle::progress()`. `FormShell`의 선택 prop `beside_submit: Option<Element>` — 있으면 행 class가 `action-row action-row--beside`이고 내용이 제출 버튼 뒤 같은 행에 들어간다. 없으면 마크업이 전과 같다(`a_form_without_progress_renders_as_before`가 기존 `shell(…)` 렌더와 바이트 비교).
- `assistant_forms.rs`: `send`는 `send_reporting(|_| {})`로 위임하고, `send_reporting`은 `routes::ask_topic_ai` 뒤 새 `asked_turn(stream, question, report)`(= `read_ask_stream` + `recorded_turn`, 시험이 서버 없이 이 경로를 돈다). `AskFormView` 새 prop `progress: Option<ProgressShown>`, `waited: u32`(둘 다 default). 예산 정지(`blocked_reason`)가 없을 때만 `beside_submit`에 `p#ask-ai-progress-line.form-progress > span#ask-ai-progress[role=status]{단계 문구} + span.form-progress__elapsed{경과}`를 넘긴다. 상태 `span`은 진행이 없을 때도 비어 있게 있고, 경과 `span`은 진행이 있을 때만 그린다. 경과 = `elapsed_s + waited`(`Msg::ProgressElapsed`). `AskForm`은 `form.progress()`와 `use_waited(progress)`를 넘긴다. `use_waited`: `web` cfg에서만 `use_resource(use_reactive!(|progress| …))`가 단계가 바뀔 때마다 `(progress, 0)`로 다시 시작해 `gloo_timers::future::TimeoutFuture::new(1000)` 반복으로 초를 센다(시계를 읽지 않음). `waited_since(progress, ticks)`는 센 값이 화면의 단계 것일 때만 쓰므로 새 단계가 온 첫 렌더에도 이전 초가 섞이지 않는다.
- `ask_progress.rs`: `stage_text(JobKindWire, ProgressStageWire) -> Msg`(`(PrivateQuestion, ContextAssembly|ModelWait|Recording)` → 2111–2113, `(_, Unknown)` → 기존 `AskWorking`; 새 작업 종류는 이 `match`가 컴파일 오류로 강제).
- 카탈로그 `// <14.1>`: `ProgressAskContext` 2111, `ProgressAskModel` 2112, `ProgressAskSaving` 2113, `ProgressElapsed { seconds: u32 }` 2114 — 영어·한국어 문장은 Design Notes 표 그대로. `EXAMPLES`·`example_index`·`assistance_english_equals_the_contract_sentences`(넷 추가)를 함께 고쳤다. 다음 빈 index 2115.
- CSS(`@design-components` 안, 토큰만): `.action-row--beside { flex-wrap: nowrap; align-items: flex-start; }`(`.action-row` 바로 뒤), `.form-progress { flex: 1 1 0; min-width: 0; align-self: center; margin: 0; color: ink-secondary; meta family/size/weight/line-height }`, `.form-progress__elapsed { margin-inline-start: var(--ds-space-2); white-space: nowrap; }`(`.form-note` 뒤).

**계획과 다른 점·계획 밖 결정.**
- 행 modifier `.action-row--beside`(계획은 `.form-progress`만): 문구가 (확대·좁은 폭에서) 버튼보다 높아져도 `align-items: center`인 행에서 버튼이 다시 가운데로 내려가지 않도록, slot이 있는 행만 버튼을 위에 고정하고 진행 줄을 `align-self: center`로 둔다. 문구는 잘리지 않고 감긴다(DESIGN :253 "확대 시 잘리지 않고 줄바꿈", line-clamp·overflow 없음). 다른 폼의 행은 그대로.
- 진행 줄은 예산 정지 중(`blocked_reason` 있음)에는 그리지 않는다: 그때는 질문이 진행될 수 없고, 빈 flex 항목이 `action-reason` 문장의 줄바꿈 위치를 gap 12px만큼 바꿀 수 있어서다. 정지가 풀린 렌더에서 상태 요소가 질문 전에 이미 있다.
- `use_future` 대신 `use_resource(use_reactive!(…))`: 단계가 바뀔 때 tick을 취소·재시작해야 해서(계획의 "프레임이 바뀌면 0으로").
- **K2 결함(K3의 experience-check가 발견, K2 배치 명령에 experience-check가 없었음) — 오케스트레이터 승인 2026-11-23으로 수정.** `cargo xtask experience-check`가 K2의 `ask_progress.rs`에서 8건(`:30 M2` `use crate::machine_text as text;`, T3 `"session unavailable"`·`"invalid request"`·`outcome_unknown`의 문장 다섯)을 냈다. 수정: (1) `use … as text` 제거, 모든 자리(서버 `served_failure`, 시험 포함)를 `crate::machine_text::X` 경로로; (2) 두 상수를 `crates/web/src/machine_text.rs`로 옮김(`SESSION_UNAVAILABLE = "session unavailable"`, `INVALID_REQUEST = "invalid request"`, 같은 바이트); (3) 디버그 전용 Decode 사유를 식별자 꼴 토큰으로(`unframed_body_unreadable`, `progress_stream_broke`, `progress_stream_malformed`, `outcome_schema_version_unknown`, `progress_stream_ended_without_outcome`; 분류는 계속 `FormStatus::Unknown`). 동작·surface 변경 없음. 같은 과정에서 내 `form.rs`의 T3 1건(`let`에 담은 class 문자열)은 rsx 안 `class: if beside { … } else { … }`로 고쳤다. 이 수정 뒤 K2 시험 `cargo test -p ideapot-server --test ask_progress_access` 8 passed, `cargo test -p ideapot-web --features server --lib ask_progress` 2 passed(아래).

**시험(새 이름).** `assistant_forms::tests::{the_progress_line_sits_beside_ask_privately, only_the_stage_is_announced, each_stage_says_its_catalog_sentence_in_both_locales, the_seconds_waited_count_from_the_stage_on_screen, a_stream_without_completed_is_an_unknown_outcome}`(마지막은 `#[tokio::test]`, `asked_turn` + `FormModel::<AskSpec>` settle — Progress만 → `Unknown`·`retry.unknown`·진행 비움·같은 command, `Completed(Answered)` → 그 차례 id, magic 없는 401 JSON → 이전과 같은 분류, `Completed(Refused(c))` 아홉 코드 → 지금 문장의 `Msg`), `form::tests::{progress_is_cleared_when_the_request_settles, a_form_without_progress_renders_as_before}`, `controls::tests::the_progress_line_shrinks_beside_the_ask_instead_of_wrapping`, `locale_ssr_tests::the_question_under_way_renders_korean`(새 `AssistantCase::Progressing`: 실제 `pin`·`edit`·`submit`·`progressed(ModelWait, 7)` 경로). 기존 `the_question_form_comes_right_after_the_panel_head`·`on_open_the_panel_shows_five_controls_for_a_new_member`·`the_panel_keeps_its_ask_within_a_laptop_window`·`the_provider_notice_describes_the_question_in_both_locales`는 그대로 통과.

**가드(백업 `/tmp/ideapot-141-k3/{assistant_forms.rs,form.rs}.bak`, `guard.sha256`, 복원 뒤 매번 `sha256sum -c` 두 파일 OK — `guard-restore.txt`). 모두 `cargo test -p ideapot-web --features server --lib -- <시험>`, exit 101.**
- G6(진행 줄을 `beside_submit` 대신 children의 제공자 문장 앞으로) → `the_progress_line_sits_beside_ask_privately` FAILED(`:1734` 행 modifier 없음, `guard-G6.log`). 변형 G6b(`beside_submit: rsx! {}`로 행은 두고 줄만 제공자 위로) → 같은 시험 FAILED(`:1740` `row < submit && submit < line` 순서 단언, `guard-G6b.log`).
- G7(경과 `span`을 `role=status` `span` 안으로) → `only_the_stage_is_announced` FAILED(`:1762` 정확한 마크업, `guard-G7.log`).
- G8(`settle`의 `self.progress = None;` 제거) → `progress_is_cleared_when_the_request_settles` FAILED(`left: Some(… Recording, 4)`, `right: None`)와 `a_stream_without_completed_is_an_unknown_outcome` FAILED(`left: Some(… ModelWait, 1)`), 0 passed 2 failed(`guard-G8.log`).
- G10(`asked_turn`에서 `Err(ServerFnError::Request(_))`를 `Ok(Uuid::nil())`로 — `Completed` 없는 끝을 성공으로) → `a_stream_without_completed_is_an_unknown_outcome` FAILED(`left: Ok(00000000-…)`, `right: Err(Unknown)`, `guard-G10.log`).
- e2e 쪽 G6·G7·G8은 K3b·K4 몫.

**명령과 결과(최종, 가드 복원 뒤, 모두 `env -u RUST_LOG`, 차례로 하나씩, `final-summary.txt`, 경고 0).**
- 개발 중 좁힌 묶음 `cargo test -p ideapot-web --features server --lib -- assistant_forms form private_facilitator controls i18n locale_ssr ask_progress` exit 0: 589 passed, 694 filtered(`dev-narrow-2.log`, K2 결함 수정 전).
- `cargo fmt --check` exit 0(2s).
- `cargo test -p ideapot-web --features server --lib` exit 0(97s): **1283 passed**, 0 failed, 0 filtered(K2 끝의 1274 = 1272 + 2에서 K3 새 시험 9개).
- `cargo clippy -p ideapot-web --features server --all-targets -- -D warnings` exit 0(50s).
- `cargo clippy -p ideapot-web --features web --target wasm32-unknown-unknown -- -D warnings` exit 0(17s, `use_waited`의 `web` cfg 경로 포함).
- `cargo xtask experience-check` exit 0: `0 violations in 2384 scoped items`. `--self-test` exit 0: `19 rules each found at their planted line, negative fixtures clean`.
- `cargo test -p ideapot-server --test ask_progress_access` exit 0(58s): 8 passed. `cargo test -p ideapot-web --features server --lib ask_progress` exit 0: 2 passed, 1281 filtered.
- 찾기: `rg -n 'serde_json::Value|#\[allow'`(K3 파일 + `machine_text.rs`) 0건; `rg -n 'JsonStream|Streaming::spawn|spawn_pinned' crates` 0건. 끝: `ls target` → 없음(exit 2).

**K3b가 쓸 것(실제 브라우저 확인 전제, 측정은 K3b 몫).**
- 선택자: 행 `.action-row.action-row--beside`(그 안 `#ask-ai-submit` 다음 형제 `#ask-ai-progress-line`), 진행 줄 `p#ask-ai-progress-line.form-progress`, 상태 `span#ask-ai-progress[role=status]`(단계 문구만, 진행 없음 = 빈 문자열), 경과 `#ask-ai-progress-line .form-progress__elapsed`(상태 밖 형제, 영어 `/^\d+ s$/`, 한국어 `/^\d+초$/`, 진행 없음 = 요소 없음). 문구: `Gathering the topic context` / `Waiting for the AI model` / `Checking and saving the answer`(한국어 `사안 맥락을 모으는 중` / `AI 모델의 답을 기다리는 중` / `답을 확인하고 저장하는 중`), 모르는 단계 `Working…`. 진행 중 버튼 라벨은 지금처럼 `Working…`(`aria-busy=true`, `disabled`). 예산 정지 중에는 진행 줄이 없다. 포커스는 진행 줄로 가지 않는다(`tabindex` 없음).
- 지연: 서버 `AI_TEST_SCENARIO=fixed-answer` + 질문 문장에 `[ip-test:slow-stages]`(단계마다 보고 뒤 1.2초 → `Waiting for the AI model`이 1.2초 이상 보임), `[ip-test:model-timeout]`(ContextAssembly, ModelWait, 3초 뒤 `role=alert` `AskFailUnavailable`, 진행 줄 비움).
- 기대 배치 [INFERENCE: 브라우저로 재지 않음 — CSS와 12.24 측정에서 추론]: 1280×900에서 `Ask privately` y 814–860(12.24 Fix24Layout)이 누르기 전과 ±1px 같고, 진행 줄 상자는 버튼 오른쪽(가로 gap 12px)부터 폼 내용 오른쪽 끝까지, 높이 ≤ 버튼 46px(meta 13px × 1.45 = 약 18.9px 줄, 최대 두 줄 ≈ 37.7px)이며 버튼 세로 가운데라 위·아래가 814–860 안, 패널 상자 424–876 안. 390×844에서도 행은 한 줄이고 버튼 위·아래는 전후 같다(문구가 세 줄이 되어도 `align-items: flex-start`라 버튼은 안 움직이고 행만 아래로 자람). 측정할 값: 버튼 위·아래 전후, `#ask-ai-progress-line` 상자, 줄 수(`height / 18.85`), 패널 보이는 상자.

**다음 배치에 남는 것.** K3b(실제 브라우저 배치 측정, 실패 시 K3로), K4(e2e 나머지·이전·문서 — deferred-work에 위 K2 결함 수정 사실은 적을 필요 없음, 계획의 (a)–(f)대로). 빌드 중 STOP B1–B10 해당 없음(B10: 새 요소는 experience-check 위반 0).

### K3b (e2e 작업자 D, 2026-11-23)

**preflight.** cargo는 돌리지 않았다(필요 없음). 로그 `LOG_DIR=/tmp/ideapot-141-k3b`(`pg-1.log`, `pg-2.log`, `turso-1.log`, `list.txt`). e2e는 한 번에 하나만, 스크립트 끝의 `docker compose --profile <e2e|turso-e2e> down -v`로 그 프로젝트만 내렸다. 실행 뒤 남은 컨테이너는 `ideapot-32-pg186`(계속 Up)과 원래 멈춰 있던 둘뿐이다. 표지가 실제로 닿는지 먼저 확인했다: `docker-compose.yml` `app-e2e`·`app-e2e-turso`·`playwright*`의 `AI_TEST_SCENARIO: ${AI_TEST_SCENARIO:-fixed-answer}`(`.env`도 `fixed-answer`), `/tmp/Dockerfile.e2e`의 `test-kit-runtime`(`--features test-kit`), `main.rs:225-226` `Some(test_model::stage_hook())`, `test_model.rs:36-38`(질문에 `[ip-test:slow-stages]`이면 1200ms).

**바꾼 파일.** 새 `e2e/progress-tracer.spec.ts`(시험 1만). `e2e/support.ts`(새 `progressLine`·`progressStatus`·`progressElapsed` 선택자 helper, 한 프레임에 행을 재는 `askLayout`과 `AskLayout` 타입 — `ask()` 바로 뒤). `e2e/playwright.config.ts`(`testMatch` 맨 앞 `"progress-tracer.spec.ts"`). `README.md`(수치 `84 spec files and 257 tests … (257 tests in 84 spec files)`와 스펙 목록의 `private-panel-usability` 다음 한 줄). 제품 코드 변경 0.

**시험 1 모양.** 새 사안(`tracer_owner` 소유, `tracer_observer` 구성원), 소유자가 세션 없이 1280×900에서 패널을 열고 `[ip-test:slow-stages]` 질문을 `Ask privately`로 묻는다(첫 질문이 세션을 열고 묻는 12.24 흐름). 누르기 전 `askLayout`으로 재고, 누른 뒤 50ms 간격 `expect.poll`로 한 프레임 측정(`askLayout`)을 모아 세 단계 문구가 그 순서로 다 보일 때까지 기다린다(고정 대기 없음). 단계마다: 상태 텍스트 = 단계 문구, 경과 `/^\d+ s$/`이고 상태 밖, 포커스가 진행 줄 밖, 버튼 텍스트 `Working…`·`aria-busy=true`, 버튼 위·아래 누르기 전과 ±1px, 행 `flex-wrap: nowrap`, 진행 줄이 버튼 오른쪽, 줄 수 ≤ 2, 진행 줄 위·아래가 버튼 위·아래 안(±0.5), 버튼과 진행 줄이 패널 상자와 창 안(±0.5). 끝: 응답 `ok()`, 그 질문의 차례가 보이고 `Remaining questions: {한도−1}`, 상태 빈 값, 경과 요소 없음. 그다음 `setViewportSize(390, 844)`에서 같은 절차(한도−2). 측정은 `layout-1280x900`·`layout-390x844`(·`-after`) attachment와 `[layout]` 로그 줄로 남긴다.

**측정(PG와 Turso 값이 소수점까지 같음, px, 창 기준).** 진행 줄 글꼴 13px, 줄 높이 18.85px. 행은 `nowrap`·`flex-start`.

| 창 | 시점 | 패널 상자 y(높이) | `Ask privately` x, y–아래(너비×높이) | 진행 줄 x, y–아래(너비×높이) | 줄 수 | 경과 |
|---|---|---|---|---|---|---|
| 1280×900 | 누르기 전 | 423.64–876.00(452.36) | 921, 813.86–859.45(110.63×45.59) | 1043.63, 836.66(190.38×0, 빈 줄) | 0 | 없음 |
| 1280×900 | Gathering the topic context | 같음 | 921, 813.86–859.45(96.39×45.59, `Working…`) | 1029.39, 827.23–846.08(204.61×18.84) | 1.00 | `0 s` |
| 1280×900 | Waiting for the AI model | 같음 | 같음 | 같음 | 1.00 | `1 s` |
| 1280×900 | Checking and saving the answer | 같음 | 같음 | 1029.39, 817.81–855.50(204.61×37.69) | 2.00 | `2 s` |
| 1280×900 | 답 뒤 | 423.64–876.00 | 921, 81.86–127.45 | 1043.63(빈 줄) | 0 | 없음 |
| 390×844 | 누르기 전 | 303.23–2025.30(1722.06, 쌓임) | 49, 693.45–739.05(110.63×45.59) | 171.63, 716.25(172.38×0) | 0 | 없음 |
| 390×844 | Gathering the topic context | 같음 | 49, 693.45–739.05(96.39×45.59) | 157.39, 706.83–725.67(186.61×18.84) | 1.00 | `0 s` |
| 390×844 | Waiting for the AI model | 같음 | 같음 | 같음 | 1.00 | `1 s` |
| 390×844 | Checking and saving the answer | 같음 | 같음 | 157.39, 697.41–735.09(186.61×37.69) | 2.00 | `2 s` |
| 390×844 | 답 뒤 | −956.77(2436.81) | 49, −566.55 | 171.63(빈 줄) | 0 | 없음 |

읽기: 세 단계 동안 버튼 위·아래 변화 0px(두 창 모두). 행 높이는 버튼 높이 45.59 그대로(행이 감기지 않음). 가장 긴 문구 `Checking and saving the answer 2 s`만 두 줄이고 그 상자(37.69)는 버튼 안에서 세로 가운데다(위 여유 3.95, 아래 3.95). 빌더 C의 기대(814–860, ≤ 37.7px, 패널 424–876 안)와 맞다. 버튼 너비가 `Working…`으로 110.63 → 96.39로 줄어 진행 줄이 14.23px 왼쪽에서 시작한다(위·아래 위치와 무관). "답 뒤"의 버튼 위치 변화는 진행 줄 때문이 아니라 지금의 landing(새 Q&A 차례로 포커스 → 1280에서는 패널 자체 스크롤 732px, 390에서는 창 스크롤)이다 — 시험은 답 뒤 위치를 단언하지 않고 기록만 한다. 한국어는 계획의 시험 1에 없어 재지 않았다(Manual checks 몫).

**B3 관찰 — 오케스트레이터 결정으로 해소(2026-11-23).** 첫 PG 실행(`pg-1.log`, exit=1)에서 1280×900 배치 단언은 모두 통과한 뒤, 응답 본문을 읽던 `askSession(response)`의 `response.body()`가 `Protocol error (Network.getResponseBody): No data found for resource with given identifier`로 실패했다(이동 없음). Chromium은 페이지가 스트림으로 읽는 fetch 응답의 본문을 DevTools에 남기지 않는다. 그래서 시험 1은 응답 본문을 읽지 않게 했고(계획의 시험 1에 본문 단언은 없음 — 응답 `ok()`와 화면의 차례·잔여로 끝을 확인), 그 helper(`AskFrame`, `decodeAskFrames(body: Buffer)`, `askSession(response)`)는 K3b에서 쓰지 않으므로 지웠다(구현 사본 `/tmp/ideapot-141-k3b/decode-helpers.ts.txt`, framing 해석은 그대로 재사용 가능). 결정(K4에 적용): 페이지의 fetch를 감싸지 않는다. (a) 질문 뒤 세션·차례가 필요한 스펙은 `askSession(page, …)`가 `ask_topic_ai` 응답이 끝난 뒤(`response.finished()`/화면의 답 landing) 앱이 쓰는 같은 읽기 서버 함수(차감 없는 읽기 — `routes.rs` `load_topic_ai_reflected(topic_id, minimum)`, 값 `(topic_id, title, purpose, Option<AiSessionWire>)`)를 그 구성원의 쿠키로 `page.request`로 불러 읽는다. 질문 응답에는 어디서도 `response.body()`/`response.json()`/`response.text()`를 쓰지 않는다. (b) wire 내용 시험(단계 순서·코드만·식별자 없음·관찰자 0)은 앱과 같은 요청 모양·쿠키로 `page.request.post`로 질문 서버 함수를 직접 불러 끝난 뒤의 본문 전체를 `decodeAskFrames`로 읽고, 자기 질문을 써서 차감을 계산에 넣는다. 사용자가 보는 단계 순서·시간은 `[ip-test:slow-stages]`로 화면에서 단언한다.

**K4가 옮길 질문 응답 본문 읽기(이름으로 다시 찾음, HEAD+K3b 줄).** `response.json()`: `e2e/support.ts:1994`(`ask()`), `access-boundary.spec.ts:143`, `answer-reuse.spec.ts:330`, `assistance-panel.spec.ts:528`, `breadth-depth.spec.ts:324`, `expert-request.spec.ts:379`, `facilitation-mode.spec.ts:150`·`:403`, `kf2-demo.spec.ts:116`, 그리고 계획 목록 밖 둘 `private-panel-usability.spec.ts:124`, `sharing.spec.ts:111`(B7 (a)). `response.text()`(단언 메시지로 먼저 평가되어 같은 오류가 남): `support.ts:1993`, `assistance-panel.spec.ts:523`, `private-panel-usability.spec.ts:123`, `partial-perspective.spec.ts:275`(목록 밖), 그리고 `facilitation-mode.spec.ts:354`(`"request denied"` 단언 → `askRefusal`은 (b)처럼 직접 호출이나 화면의 `role=alert`로). `route.fetch()`로 본문을 받는 `support.ts` `loseNextResponse`(`:3951-3952`, `APIResponse.text()`)와 `ai-session.spec.ts:76-80`(`route.fetch` + `fulfill`)은 CDP 본문 읽기가 아니라 영향 밖으로 본다 [INFERENCE: K4 narrow로 확인].

**명령과 결과.**
- `/tmp/ideapot-e2e-narrow.sh pg "progress-tracer.spec"` 1차 exit=1(07:00–07:11, `pg-1.log`, 위 B3), 2차 exit=0(07:12–07:22, `pg-2.log`, `1 passed (12.5s)`, 시험 9.5s).
- `/tmp/ideapot-e2e-narrow.sh turso "progress-tracer.spec"` exit=0(07:22–07:29, `turso-1.log`, `1 passed (11.3s)`, 시험 8.3s).
- `npm --prefix e2e run check:helpers` → `0 violations in 84 spec files`; `check:helpers:self-test` → `self-test ok: R1-R8 …`; `report:self-test` → `self-test ok`.
- dummy env `--list`(`--output=/tmp/ideapot-141-k3b/pw-list`) exit 0: `Total: 257 tests in 84 files`, `[existing] › progress-tracer.spec.ts:124:5 › the private ask shows its stages beside Ask privately without moving it, at 1280×900 and 390×844`. K4의 260/84는 시험 2–4를 더한 뒤다.
- `rg -c '"progress-tracer.spec.ts"' e2e/playwright.config.ts` = 1, `rg -c 'progress-tracer.spec.ts' README.md` = 1.
- `tsc --noEmit`(12.24 설정, `progress-tracer.spec.ts support.ts playwright.config.ts`) exit 0.
- 끝: `ls target` → 없음(exit 2).

**K4에 남는 것.** 시험 2–4, helper `decodeAskFrames`·`askSession`·`askRefusal`·`progressLog`(위 결정 (a)·(b) 모양), `ask()` 이전과 위 목록의 이전, e2e 가드 G4·G6·G7·G8(G6·G7은 시험 1이 잡는다고 본다 — 진행 줄이 행 밖이면 "line beside Ask"·`rowWrap`·버튼 안 단언, 경과가 상태 안이면 상태 텍스트·`elapsedInStatus` 단언이 실패 [INFERENCE: 가드는 돌리지 않음]). README 진행 단락·스펙 설명·수치 갱신(260/84).

### K4 1부 — e2e (e2e 작업자 D2, 2026-11-23)

**preflight.** cargo는 돌리지 않았다(필요 없음). 로그 `LOG_DIR=/tmp/ideapot-141-k4`(`pg-progress-tracer-{1,2}.log`, 스펙별 `<pg|turso>-<spec>-<시각>.log`, 요약 `summary.tsv`, `list.txt`·`list-final.txt`, 차례 실행기 `run-batch.sh`·`batch-*.txt`). e2e는 한 번에 하나, 스펙 하나씩(`/tmp/ideapot-e2e-narrow.sh <pg|turso> "<spec>"`, 인자 하나), 스크립트 끝의 `docker compose --profile <e2e|turso-e2e> down -v`로 그 프로젝트만 내렸다. 끝에 남은 컨테이너는 `ideapot-32-pg186`(Up)과 원래 멈춰 있던 둘뿐이다. 제품 코드·문서 변경 0(README는 수치 한 줄만).

**바꾼 파일.** `e2e/progress-tracer.spec.ts`(시험 2–4, 시험 1은 그대로), `e2e/support.ts`, 옮긴 스펙 11개(`access-boundary`, `answer-reuse`, `assistance-panel`, `breadth-depth`, `expert-request`, `facilitation-mode`, `kf2-demo`, `private-panel-usability`, `sharing`, `partial-perspective`, `objection-ai`), `README.md`(수치 `84 spec files and 260 tests … (260 tests in 84 spec files)` 한 줄).

**helper(`e2e/support.ts`, `ask()` 앞).** `AskFrame`(타입), `decodeAskFrames(body: Buffer)`(magic `IPF1` + 프레임마다 u32 BE 길이 + JSON, 어긋나면 throw — D1 사본 그대로), 내부 `completedOf`(`Completed` 정확히 하나·마지막), `answeredSession<S>(frames)`(그 `Completed`가 `Answered` → session), `askDirectly(page, request, body)`((b): 앱이 보낸 `request`의 주소·content type, 페이지 쿠키·Origin으로 `page.request.post` → 상태 200 → 본문 전체 디코드), `privateSession<S>(page, askRequest)`((a): 같은 `routes` 모듈의 `load_topic_ai_reflected`를 질문 주소의 이름만 바꾼 주소로 `{topic_id, minimum: null}` POST — 사안 id는 페이지 주소에서 읽고, `ready` 읽기 값의 네 번째(그 구성원의 세션, 없으면 `null`)를 돌려줌), `askSession<S>(page, response)`(응답 `ok()` → 그 질문의 Q&A 차례가 패널에 보임 → `privateSession` → `session_id`가 요청의 것과 같고 차례에 그 질문이 있음), `askRefusal(page, response)`(패널 `role=alert`가 보인 뒤 같은 요청(같은 command — 거절은 기록되지 않음)을 `askDirectly`로 다시 보내 `Refused` 코드), `progressLog(page)`(`#ask-ai-progress` 텍스트가 바뀔 때마다 기록하는 `MutationObserver`, 지금 값은 넣지 않음). `ask()`는 `response.text()`·`response.json()` 대신 `askSession`. `LostResponse`에 `bytes: Buffer`를 더했다(`loseNextResponse`의 `route.fetch()` 본문, `text`는 같은 바이트의 UTF-8).

**B3 자리별 이전(이름으로 다시 찾음).** `response.json()` → `askSession`: `support.ts` `ask()`, `access-boundary` `askPrivately`, `answer-reuse` `ask`, `assistance-panel` 확인 재전송, `breadth-depth` `ask`, `expert-request` `ask`, `facilitation-mode` 시험 2의 응답과 `ask`, `kf2-demo`, `private-panel-usability` 첫 질문, `sharing` 질문 반복. `response.text()`: `support.ts` `ask()`·`assistance-panel` 확인·`private-panel-usability`·`partial-perspective`는 단언 메시지였으므로 `expect(response.ok()).toBe(true)`/`askSession`으로(단언 자체는 그대로). `facilitation-mode` 승인 없음의 `toContain("request denied")` → `expect(await askRefusal(page, response)).toBe("Denied")`(뒤의 `AskFailDenied` `role=alert` 단언은 그대로). D1 목록 밖 둘: `assistance-panel`의 `JSON.parse(lost().text)` → `answeredSession(decodeAskFrames(lost().bytes))`(잃은 응답의 본문은 이제 프레임이라 JSON이 아님), `objection-ai`의 `await response.text()`(비밀 문자열 부재 단언의 표면) → `JSON.stringify(await askSession(member, response))`(같은 `session_payload`를 거친 `AiSessionWire`). `access-boundary`·`kf2-demo`는 세션이 타입을 갖게 되어 `find(...)!` 둘을 붙였다(바로 뒤 `toBeDefined()` 단언은 그대로). `route.fetch()` 쪽(`loseNextResponse`, `ai-session.spec.ts` 76–80)과 `facilitation-mode`의 `route.continue`·`abort`는 바꾸지 않고 narrow로 통과를 확인했다. 끝의 `rg -n "ask_topic_ai" e2e`에서 질문 응답 본문을 읽는 곳 0.

**새 시험(`progress-tracer.spec.ts`).**
- 2 `the requester sees the stages in order and another member gets nothing`: 소유자·관찰자 두 페이지(1280×900), 관찰자는 패널만 열고 `countPosts(observer, "ask_topic_ai")`. 둘 다 `progressLog`를 건 뒤 소유자가 `[ip-test:slow-stages]` 질문. 소유자 상태가 `Waiting for the AI model`인 동안과 답 뒤에 관찰자의 `content()`·`body` `ariaSnapshot()`·`title()`에 질문·세 문구·코드(`ContextAssembly`, `ModelWait`, `"Recording"`, `PrivateQuestion`, `elapsed_s` — `Recording…`은 일반 바쁨 라벨이라 따옴표로)가 없고 관찰자 상태 빈 값·경과 없음. 소유자 기록 = 세 문구 + `""`, 관찰자 기록 `[]`, 관찰자 질문 POST 0, 잔여 −1(`askSession`으로도). wire((b)): 같은 요청 모양에 새 command·새 질문(`[ip-test:slow-stages]`)으로 `askDirectly` → 프레임 넷, `Progress` 셋이 `ContextAssembly, ModelWait, Recording`, 각 키가 정확히 `elapsed_s, frame, job, schema_version, stage`, `schema_version` 1·`job` `PrivateQuestion`, 정수 경과 `e0 ≥ 0`, `e1 ≥ max(e0, 1)`, `e2 ≥ max(e1, 2)`(단계마다 1.2초), 질문 둘·문구·session id·command id·UUID 꼴 없음; 넷째가 키 `frame, outcome, schema_version`의 `Completed`이고 그 세션이 같은 session id·차례 `[UI 질문, wire 질문]`·잔여 −2. 그 뒤 두 페이지 모두 변화 없음.
- 3 `a model timeout ends the progress as an error with the question kept, and asking again works`: `[ip-test:model-timeout]` 질문 → 상태 `Waiting for the AI model` → 패널 `role=alert` = `AskFailUnavailable` 문장, 그때 상태 빈 값·경과 없음·진행 줄 안에 alert 없음, 기록은 `[문맥, 모델, ""]` 또는 `[모델, ""]`(저장 단계·거절 문장 없음), 응답 200, 입력 그대로, `Ask privately` 사용 가능, 잔여 그대로, 차례 0. 같은 폼에서 표지만 지운 질문 → 답, alert 사라짐, 잔여 −1, 세션 차례가 그 질문 하나.
- 4 `leaving during progress does not cancel the question`: `[ip-test:slow-stages]` 질문, 상태가 `Waiting for the AI model`이고 그 차례가 아직 없을 때(결과가 페이지에 오지 않음) `page.reload()`. 새 페이지는 그 질문을 모른다(입력 빈 값, alert 없음). `privateSession`을 `expect.poll`로 읽어 그 질문의 차례가 정확히 1이 되고 잔여 −1. 다시 읽고 패널을 열면 그 차례 1개·차례 전체 1개·`Remaining questions: 한도−1`·진행 줄 빈 값, 두 번의 다시 읽기 뒤 질문 POST 0. 고정 대기 없음.

**계획·결정과 다른 점(계획 밖 결정).**
- B3 (a)의 "`response.finished()`/화면의 답 landing" 가운데 **화면 landing**을 썼다. 첫 PG 실행(`pg-progress-tracer-1.log`, exit=1)에서 시험 2–4가 모두 시험 시간 초과였다: 답·잔여가 화면에 다 나온 뒤 `await response.finished()`가 끝나지 않았고(시험 2·3), 시험 4에서는 새로고침으로 끊긴 질문 요청에 `requestfinished`도 `requestfailed`도 오지 않았다. Playwright(Chromium)가 페이지가 스트림으로 읽는 이 fetch의 끝을 보고하지 않는다 [INFERENCE: 원인은 `read_ask_stream`이 첫 `Completed`에서 읽기를 멈추고 EOF까지 읽거나 취소하지 않는 것(`crates/web/src/ask_progress.rs:127-139`, 계획 "첫 Completed 뒤는 읽지 않는다" 그대로)으로 보이나 브라우저 내부는 확인하지 않음 — 사용자에게 보이는 결함은 관찰되지 않음]. 그래서 `askSession`은 그 질문의 Q&A 차례가 보인 뒤, `askRefusal`은 패널 `role=alert`가 보인 뒤 읽고, 시험 4는 "결과가 페이지에 오지 않았음"을 요청 이벤트 대신 새로고침 직전의 화면(단계 문구 그대로·차례 없음)으로 단언한다. 두 번째 실행부터 통과.
- `askRefusal(page, response)`는 계획의 `askRefusal(response)`(본문 읽기) 대신 같은 요청을 직접 다시 보내 그 거절 코드를 읽는다(결정 (b)). 거절된 command는 기록되지 않으므로 다시 보내도 차감·기록이 없다.
- `privateSession`의 주소는 질문 응답 주소에서 이름만 바꾼다: Dioxus `#[server]` 주소는 `/api/<이름>` 뒤에 모듈 경로 해시가 붙는데(`dioxus-fullstack-macro-0.7.9` `lib.rs:366-406`) 두 함수가 같은 `routes` 모듈이라 해시가 같다. 쓰기 POST라 `Origin` 헤더가 필요하다(`server/src/auth.rs:111-121`, `attachments.spec.ts` `postAttachment`와 같은 방식).
- narrow 대상: 계획의 22파일에 계획 목록 밖이지만 support `ask()`를 쓰거나 실제로 묻는 스펙 일곱(`attachments`, `offline-records`, `withdrawal`, `attention-list`, `epic-artifacts-handoff`, `epic-facilitation-depth`, `expert-and-checks`, 모두 PG만)을 더했다. 오케스트레이터 지시대로 새 스펙과 옮긴 11스펙은 PG·Turso 둘 다, 나머지는 PG만.

**narrow 결과(`summary.tsv`, 모두 스펙 하나씩).**

| 스펙 | PG | Turso |
|---|---|---|
| progress-tracer | 1차 exit=1(위 `finished()`, 시험 쪽 수정), 2차 exit=0 4 passed | exit=0 4 passed |
| access-boundary | 0, 1 passed | 0, 1 passed |
| answer-reuse | 0, 4 passed | 0, 4 passed |
| assistance-panel | 0, 4 passed | 0, 4 passed |
| breadth-depth | 0, 3 passed | 0, 3 passed |
| expert-request | 1차 exit=1(시험 3 `sendExpertRequest`의 `toBeInViewport`, viewport ratio 0 — 착지 요소는 포커스됨), 단독 재실행 exit=0 3 passed → 플레이크 | 0, 3 passed |
| facilitation-mode | 0, 10 passed | 0, 10 passed |
| kf2-demo | 0, 1 passed | 0, 1 passed |
| private-panel-usability | 0, 5 passed | 0, 5 passed |
| sharing (+ sharing-defaults `--no-deps`) | 0 + 0, 1 + 2 passed | 0 + 0, 1 + 2 passed |
| partial-perspective | 0, 2 passed | 0, 2 passed |
| objection-ai | 0, 3 passed | 0, 3 passed |
| PG만: ai-session 1, ai-stale 4, artifact-prd 3, client-relay-settings 5, experience-gate 6, expert-response 3, invariant-impact 1, objection 6, wording-clarification 3, work-mode 5, attachments 3, offline-records 1, withdrawal 1, attention-list 3, epic-artifacts-handoff 3, epic-facilitation-depth 3, expert-and-checks 4 | 모두 exit=0, 괄호 수만큼 passed | — |

**정적.** `npm --prefix e2e run check:helpers` → `0 violations in 84 spec files`; `check:helpers:self-test` → `self-test ok: R1-R8 …`; `report:self-test` → `self-test ok`; `tsc --noEmit`(12.24 설정, `progress-tracer.spec.ts support.ts` + 옮긴 11스펙 + `playwright.config.ts`) exit 0; dummy env `--list` exit 0 `Total: 260 tests in 84 files`, K3b 목록과의 diff는 새 이름 셋뿐(`progress-tracer.spec.ts:137/165/241/286`); `rg -c '"progress-tracer.spec.ts"' e2e/playwright.config.ts` = 1, `rg -c 'progress-tracer.spec.ts' README.md` = 1. 끝: `ls target` → 없음(exit 2).

**K4 2부(문서·가드)에 남는 것.** README "AI session configuration and e2e" 진행 단락과 `progress-tracer.spec.ts` 스펙 설명(수치는 이번에 260/84로 고침), CONVENTIONS 패널 규약 한 문장, deferred-work 새 절 (a)–(f)(그리고 위 `finished()` 관찰을 e2e 제약으로 적을지 오케스트레이터 판단). e2e 가드 G4·G6·G7·G8(PG, 새 스펙 이름으로 — G4는 시험 2의 wire 키·문장 단언, G8은 시험 2의 기록 끝 `""`가 잡을 것으로 봄 [INFERENCE: 가드는 돌리지 않음, 제품 코드 변경이 필요해 이번 범위 밖]). 그다음 K5.

### K4 2부 — 문서·e2e 가드 (빌더 C2, 2026-11-23)

**preflight.** cargo는 `cargo fmt --check` 한 번뿐(`env -u RUST_LOG CARGO_TARGET_DIR=/mnt/build/cargo-magicpot`). 로그 `LOG_DIR=/tmp/ideapot-141-k4b`(`guard-G{4,6,7,8}.log`, `restore-G*.txt`, `final-{pg,turso}.log`, `static-*.log`, 백업 `crates_*.bak`·`guard.sha256`). 문서 편집을 먼저 모두 끝낸 뒤 e2e를 돌렸다(README가 앱 다시 빌드를 부르므로). e2e는 한 번에 하나, 인자 하나(`/tmp/ideapot-e2e-narrow.sh <pg|turso> "progress-tracer.spec"`), 스크립트 끝의 `down -v`로 그 프로젝트만 내렸고 매 실행 뒤 남은 컨테이너는 `ideapot-32-pg186`뿐이었다. 모든 Docker 빌드가 `wasm-opt … SIGABRT`를 찍고 계속했다(알려진 현상).

**바꾼 파일(문서만).**
- `README.md`: "AI session configuration and e2e"의 패널 단락 뒤에 진행 단락 하나(요청자만 보는 세 단계 문구 — 영어·한국어 — 가 `Ask privately` 옆 같은 행, 버튼 `Working…`·위치 그대로·최대 두 줄·포커스 안 옮김, 단계만 `role="status"`이고 `N s` 경과는 라이브 영역 밖에서 1초마다, 모르는 단계 `Working…`, 답이면 비고 새 차례로 landing, 거절은 지금의 alert, 예산 정지 중에는 진행 줄 없음, `ask_topic_ai` 응답 = `IPF1` + 길이 접두 JSON 프레임 스트림(`Progress`는 코드·정수 초만, `Completed` 정확히 하나 마지막), 거절은 상태 200의 `Completed`, 없는·남의 세션은 같은 `Completed`, 프레임마다 접근 재판정, 다른 구성원·ledger·SSE·로그에는 없음, 떠나도 작업은 끝나 차감되고 다시 열면 보임, `Completed` 없는 끝은 결과 불명·같은 요청 재사용, test-kit 표지 둘은 test-kit 가짜 모델(`--features test-kit` + `AI_TEST_SCENARIO=fixed-answer`)에서만, 운영은 `ai_stage_hook: None`·어댑터는 표지를 모름). 스펙 목록의 `progress-tracer.spec.ts` 설명을 시험 넷으로 고쳤다. 수치 `84 spec files and 260 tests … (260 tests in 84 spec files)`는 K4 1부 값 그대로 맞다 — `/tmp/ideapot-141-k4/list-final.txt` 끝줄 `Total: 260 tests in 84 files`이고 그 뒤 바뀐 `e2e/*.ts` 없음(`find e2e -newer list-final.txt -name '*.ts'` 빈 출력).
- `CONVENTIONS.md`: 비공개 AI 패널 규약(“Inside the panel the question form …” 문단)의 예산 정지 문장 뒤에 한 문장 — 진행 줄은 `Ask privately`의 행 안(`FormShell`의 `beside_submit`, 질문 폼만; 행은 한 줄이라 버튼이 움직이지 않고 포커스는 줄로 가지 않음), 단계 문구만 `role="status"`, 경과는 그 밖, slot 없는 폼은 바이트 그대로, 진행 프레임은 닫힌 코드와 정수 초뿐(문장·질문·식별자 없음), 질문 응답은 거절이 `Completed` 프레임인 스트림 하나.
- `deferred-work.md`: 새 절 「Deferred from: epic-facilitation-initiative 1 progress tracer (2026-11-23)」 — 바뀐 것 요약, (a) 실패 코드의 문장 대응(`served_failure`·`refusal_error`)을 epic-locale-completion이 없앨 것, (b) EXPERIENCE 「AI 작업 진행」 행 예시 단계와 세 단계의 차이(정정은 오케스트레이터), (c) 시간 초과가 `AskFailUnavailable`로 접힘, (d) `JsonStream` 대신 자체 디코더와 그 이유 — epic Notes Requirement의 `JsonStream`을 Decision D1이 대체, (e) 14.2, (f) 11.6(작업 일반 계약, `PrivateQuestion`만), 그리고 12.24의 "상태 줄 자리" 예상이 옆 행으로 바뀐 이유(버튼 아래 16px), Playwright 사실 둘(스트림 fetch 본문 읽기 불가 → `askSession`/`askDirectly`; `response.finished()` 미해결, `ask_progress.rs` ~127-139, [INFERENCE]·사용자 결함 미관찰), K2 배치 명령에 experience-check가 없던 교훈, 14.5용 AD-10 재확인(진행은 차감에 대해 말하지 않음), 떠나도 작업은 끝나고 차감됨, test-kit 표지 주의(운영 hook `None`).
- 제품·e2e 코드: 가드 동안의 임시 변경뿐이고 모두 백업으로 되돌렸다(아래, `sha256sum -c` 네 파일 OK).

**e2e 가드(PG, 백업 `/tmp/ideapot-141-k4b/crates_{wire_src_progress,web_src_ask_progress,web_src_assistant_forms,web_src_form}.rs.bak`, `guard.sha256`; 변형은 edit 도구로, 매번 복원 뒤 `sha256sum -c` 네 파일 OK — `restore-G*.txt`).**

| 가드 | 임시 변형 | 결과(`exit=1`) | 복원 |
|---|---|---|---|
| G4 | `wire/src/progress.rs` `Progress`에 `question: String`, `ask_progress.rs` sink가 `question: self.question.to_owned()`로 채움, 소비자 패턴에 `..` | 시험 2 `the requester sees the stages in order and another member gets nothing`만 FAILED(`:211` 키 집합에 `"question"`), 1·3·4 passed(`guard-G4.log`) | OK |
| G6 | `AskFormView`에서 `beside_submit: None`, 같은 진행 줄을 children의 제공자 문장 바로 위로 | 시험 1만 FAILED(`:111` `1280x900 Gathering the topic context: Ask top moved`, 18.84px), 2·3·4 passed(`guard-G6.log`) | OK |
| G7 | 경과 `span.form-progress__elapsed`를 `role=status` `span` 안으로 | 시험 1 FAILED(`:97` 단계 기록이 `"Gathering the topic context0 s"` 등). 시험 2·3·4도 FAILED — 상태 텍스트를 정확히 `Waiting for the AI model`로 기다리는 단언(`toHaveText`)이 `"Waiting for the AI model1 s"`를 보고 시간 초과(`guard-G7.log`) | OK |
| G8 | `form.rs` `settle`의 `self.progress = None;`(와 그 주석) 제거 | 시험 1 FAILED(`:130` 답 뒤 상태가 `Checking and saving the answer`), 시험 2 FAILED(`:187` 같은 이유, 기록 끝 `""` 단언 `:191`에 닿기 전), 시험 3 FAILED(`:257` 거절 뒤 상태가 `Waiting for the AI model`), 시험 4 passed(새로고침 뒤 새 폼이라 해당 없음)(`guard-G8.log`) | OK |

읽기: 네 가드 모두 계획이 이름 붙인 시험이 실패했다(G4 → 시험 2 wire 키, G6·G7 → 시험 1, G8 → 끝의 빈 상태). G7·G8은 다른 시험도 함께 실패했는데 그 시험들도 같은 계약(상태엔 단계 문구만, 끝나면 빔)을 단언하기 때문이고 결함이 아니다. G8을 시험 2가 잡는 자리는 계획의 예상(`:191` 기록 끝 `""`)보다 앞의 `:187`(상태 빈 값 대기)이다.

**명령과 결과(복원 뒤).**
- `/tmp/ideapot-e2e-narrow.sh pg "progress-tracer.spec"` `exit=0`, 4 passed(30.2s, `final-pg.log`, 벽시계 546s).
- `/tmp/ideapot-e2e-narrow.sh turso "progress-tracer.spec"` `exit=0`, 4 passed(28.8s, `final-turso.log`, 벽시계 455s).
- `npm --prefix e2e run check:helpers` exit 0 `0 violations in 84 spec files`; `check:helpers:self-test` exit 0 `self-test ok: R1-R8 …`; `report:self-test` exit 0 `self-test ok`.
- `env -u RUST_LOG CARGO_TARGET_DIR=/mnt/build/cargo-magicpot cargo fmt --check` exit 0. `sha256sum -c /tmp/ideapot-141-k4b/guard.sha256` 네 파일 OK.
- `ls target` → 없음(exit 2). 커밋 없음.

**K5에 남는 것.** 전체 게이트·가드(cargo 쪽 G1–G10은 K1–K3에서 관찰됨)·Manual(한국어·접근성 창), 그리고 deferred-work (b)의 EXPERIENCE 정정(오케스트레이터).

### 리뷰 수정(R141) (수정 작업자 Fix141Review, 2026-11-23)

**preflight.** `RUST_LOG=debug`(모든 cargo는 `env -u RUST_LOG`), `RUST_BACKTRACE=1`, `RUSTFLAGS` 없음, `CARGO_TARGET_DIR=/mnt/build/cargo-magicpot`(상속), `IDEAPOT_*` 없음, `/mnt/build` 여유 182G(81% 사용), 시작 때 `target` 없음, 돌던 cargo·e2e 없음, HEAD `59d6e79`. 로그 `LOG_DIR=/tmp/ideapot-141-fix`(cargo 단계 `summary.tsv`·`<단계>.log`, 가드 `guard-*.log`·`restore-*.txt`, e2e `e2e-summary.tsv`·`<pg|turso>-<spec>-<시각>.log`·`pg-progress-tracer-1.log`, 측정 `pg-layout.txt`, 목록 `list.txt`). 백업 `/tmp/ideapot-141-fix/bak/*.bak` + `guard.sha256`. 제품·시험·e2e·문서 편집을 모두 끝낸 뒤 검증했다(아래 clippy 한 건은 검증 중 고친 시험 코드). cargo·e2e는 한 번에 하나. K1–K4의 작업은 되돌리거나 다시 포맷하지 않았다(`cargo fmt`가 바꾼 곳은 이번 편집 줄뿐 — 실행 전 `fmt --check`의 Diff 6곳이 모두 이번 편집).

**항목별(파일:줄은 수정 뒤).**
1. (Intent F1·Security F1) `crates/web/src/ask_progress.rs` `AskSink::still_allowed`(~431-453, 이전 `allowed`)가 세 갈래다: 허용이면 계속, `Ok(Some(_))`·`Ok(None)`(실제 접근 상실)이면 지금처럼 `Completed(Refused(NotFound))`로 닫고, `Err(_)`(저장소 오류)이면 `Completed` 없이 `close_channel()` — 화면은 `FormStatus::Unknown`, 같은 command 재전송이 재생한다. `report`(~466-475)·`finish`(~490-503)가 같은 함수를 쓴다. 시험 `crates/server/tests/ask_progress_access.rs` `an_access_check_that_fails_mid_run_leaves_the_outcome_unknown`: 세계의 `AppState.topic_access`를 `FlakyAccess`(저장소에 위임, `fail_next()` 뒤 다음 판정 한 번만 `PortError::Unavailable`)로 두고 hook pace `FailAccessAfter(ContextAssembly)`로 판정 하나를 실패시킨다 → 프레임 `[Progress(ContextAssembly, 0)]`·`Completed` 없음, 작업은 계속 commit(차례 1·잔여 −1), 같은 command 재전송은 `Progress` 0·`Completed(Answered)` 같은 차례, 그 뒤 차례·잔여가 정확히 한 번(공통 helper `unknown_then_replayed`).
2. (Security F2) `crates/application/src/services/ai_session.rs` `ask_question_with_progress`: `entered(ModelWait)`를 `ContextAssembler::private_question(..)?` 바로 뒤(~609-615), 호출 직전 접근 스냅샷·맥락 버전·승인 재확인 **앞**으로 옮겼다. 주석(~609-612, ~646-650)과 함수 문서(~315-320): 보고는 자기 I/O(서버 sink의 접근 판정)를 기다릴 수 있으므로 재확인과 호출 사이에 두지 않고, 재확인이 `model.answer` 전의 마지막 await다. 단계 순서(`ContextAssembly → ModelWait → Recording`)는 그대로이고 K1 시험 중 옛 자리를 고정한 것은 없어 고친 시험이 없다. **D2/K1 갱신:** `ContextAssembly`는 조립까지, `ModelWait`는 이제 마지막 접근·맥락·승인 재확인 시간을 포함한 뒤 모델을 기다린다(위 K1 계약 줄에 표시, wire registry 표 `crates/wire/src/progress.rs:12-13`과 README 단계 설명도 같은 뜻으로 고침). 서버 쪽 결과는 같다: `access_lost_mid_run_stops_further_stages`의 `[ContextAssembly, Completed(Refused(NotFound))]`는 이제 sink의 `ModelWait` 판정에서 난다. 새 시험 `crates/application/tests/ai_session.rs` `the_last_checks_before_the_model_call_follow_the_model_wait_report`(저장소 고정물): 진행 가짜 `RevokingProgress`가 `entered(ModelWait)`를 받는 동안 승인에서 사안을 뺀다 → `Err(Denied)`, 단계 `[ContextAssembly, ModelWait]`, 모델 호출 0, 기록은 그 철회 하나.
3. (UX A1·A2) `e2e/progress-tracer.spec.ts` 시험 1을 넓혔다(제목도 `… in English and Korean at 1280×900, 390×844 and 320×568, three-digit seconds included`). 영어 1280×900·390×844는 그대로(같은 단언을 `rowHolds`로 묶음), 그다음 320×568에서 넓은 경과 하나, 같은 구성원의 둘째 페이지에서 내비게이션의 `한국어로 보기`로 바꾼 뒤 한국어 세 문구를 1280×900·390×844·320×568에서, 마지막으로 한국어 320×568 넓은 경과. 넓은 경과는 페이지 DOM을 건드리지 않는다: 두 페이지는 첫 로드 전에 `page.clock.install()`(실제 시간대로 흐름)을 하고, 질문에 두 표지(`[ip-test:slow-stages]` + `[ip-test:model-timeout]`)를 넣어 `ModelWait`가 약 4.2초 머무는 동안 `page.clock.runFor(120_000)`으로 페이지 타이머를 2분 돌린다 → 진행 줄 자신의 1초 tick이 실제로 `121 s`/`121초`를 그린다. 그 읽기에 영어와 같은 단언(버튼 위·아래 ±1px, 행 `nowrap`, 줄 ≤ 2·버튼 높이 안, 패널 상자·창 안, 경과는 상태 밖, 포커스 밖)과 `/^\d{3} s$/`·`/^\d{3}초$/`, 그 뒤 `AskFailUnavailable` alert·질문 그대로·잔여 그대로. CSS 수정은 필요 없었다(아래 측정, 모두 통과). support: `progressLine`·`progressStatus`·`progressElapsed`에 선택 범위 인자, `askLayout`에 선택 패널 인자(기본값은 전과 같음).
4. (Security F3) `ask_progress.rs` `answer()`가 성공한 질문의 세션 다시 읽기를 새 `read_back`(~383-397)에 넘긴다: `Ok` → `Answered`, `served_failure == Some(NotFound)`만 `Refused(NotFound)`, 나머지 오류(저장소 `"session access unavailable"`·`unauthenticated`·`request denied`·`AI response unavailable`·`unavailable`·문장 없는 오류)는 `None`(결과 불명, `Completed` 없음). 시험: 서버 `a_recorded_question_whose_session_cannot_be_read_back_is_an_unknown_outcome`(pace `FailAccessAfter(Recording)` → 다시 읽기의 `owned_ai_session` 접근 판정이 실패 → `[ContextAssembly, ModelWait, Recording]`·`Completed` 없음, 기록·차감 한 번, 재전송 재생), 단위 `a_recorded_question_is_refused_only_when_its_session_is_out_of_sight`.
5. (Security F4) `crates/wire/src/progress.rs`: `pub const MAX_UNFRAMED_BYTES = 64 * 1024`, magic 아닌 본문은 `keep_unframed`로 그 한도까지 모으고 넘으면 `fail()` → `Malformed`(버퍼 비움, 뒤도 `Malformed`, `into_unframed_body` → `None`). `push`·`into_unframed_body`·모듈 framing 문서, 클라이언트 `read_ask_stream` 문서 갱신. 시험 `an_unframed_body_beyond_its_cap_is_malformed`(정확히 한도 = 보관, 한 바이트 더 = `Malformed`, 첫 조각이 한도 초과 = `Malformed`).
6. (Intent F3) 단위 시험 `served_sentences_become_codes_the_form_reads_the_same_way`(`said` helper): `NOT_FOUND`·`UNAUTHENTICATED_MESSAGE`·`REQUEST_DENIED`·`AI_UNAVAILABLE` → 각 코드, 그 밖 문장(`persistence_failure(Unavailable, "session")`의 `session unavailable`) → `Unavailable`, 그리고 코드의 폼 분류 = 문장의 폼 분류. `SERVICE_UNAVAILABLE`·`TOPIC_WORKBENCH_UNAVAILABLE` → `None`(의도 주석: `command::failure`가 결과 불명으로 읽는 문장이라 `Completed` 없이 닫음, 폼은 `Unknown`), `ServerError`가 아닌 오류 → `None`. 이를 위해 `served_failure`를 `pub(super)`로.
7. (Intent F4) 둘째 방법을 택했다: 새 `a_topic_change_during_the_model_call_stops_after_recording`(저장소 고정물, 모델 `ClaimingModel`이 답하는 동안 구성원 31이 공개 자료 90을 인용한 주장을 기록) → `Err(Conflict)`, 단계 셋, 모델 1회, 그 뒤 기록에 `ClaimRecorded`는 있고 `AiSession` 사건은 없음. 기존 `a_late_conflict_stops_after_recording`은 이름을 두고 doc 주석으로 "고정 스냅샷이라 commit 쪽 판정"임을 적었다. 관찰(가드 아님): 모델 뒤 맥락 재확인을 `&& false`로 끄면 새 시험만 실패(`left: Ok(..)`, 39 passed 1 failed, `observe-R7.log`) — commit은 이 변경을 잡지 않으므로 새 시험이 매트릭스 행 "모델 뒤 사안 변경"의 재확인(`ai_session.rs` ~675-688)을 고정한다.
8. (Intent F2) `e2e/objection-ai.spec.ts:138-143`: 질문 응답 자신의 세션을 `askDirectly(member, response.request(), response.request().postDataJSON())`(같은 command 재전송 — `Progress` 0을 단언, 차감 없음)로 다시 받아 `JSON.stringify(answeredSession(..))`에도 같은 비밀 셋 검사(기존 `askSession`·화면·`content()` 검사는 그대로). 다른 이전 스펙: `git diff 59d6e79 -- e2e/*.spec.ts`에서 지운 `response.text()`/`json()`/`JSON.parse(lost().text)` 열한 곳을 하나씩 확인했다 — 질문 본문 자체를 비밀 검사의 대상(surface)으로 쓴 곳은 objection-ai뿐이고, 나머지는 단언 메시지(`expect(ok(), await text())`)이거나 세션 값(답 표지·차례 id·잔여)을 읽어 다른 페이지·다른 응답의 검사에 쓰는 곳이라(값은 `askSession`이 같은 세션에서 읽음) 되살릴 검사가 없다.
9. (Security F7) `crates/server/src/test_model.rs` `asked_question`(~32-57): `[ip-test:model-timeout]`은 `purpose == "private-question"`인 prompt의 요청자 질문 칸(`\n\n사용자 질문: `과 다음 `\n\n관점 기록:\n` 사이, 앞의 선택 이의 블록은 바이트 길이 framing으로 건너뜀)에서만 찾는다. 모듈·상수 문서 갱신. 남는 틈(제목·목적에 framing 없음)은 함수 문서와 deferred-work에 정확히 적었다. 시험: 새 `only_the_askers_own_question_carries_the_timeout_marker`(구성원 기록·질문 줄을 흉내 낸 이의 사유·다른 호출의 표지는 즉시 답, 이의 뒤 요청자 표지는 대기), 기존 `the_timeout_marker_fails_as_unavailable_after_a_delay`는 실제 prompt 모양(`private_prompt`)으로. `[ip-test:slow-stages]`는 원래 hook이 받는 질문 문장만 본다.
10. (Security F9) `progress_adds_no_ledger_event_and_no_sse_notice` → `progress_adds_no_ledger_event_and_rings_no_doorbell`(doc 주석: `durable_doorbell` 호출을 sink에 더하는 회귀를 막는 가드이고 SSE 관찰이 아님), `stages_reach_only_the_requester_in_order`의 같은 단언 주석·메시지도 그렇게.
11. 문서: `deferred-work.md` 14.1 절에 여섯 줄(표지 범위 F7, 리버스 프록시·전송 F5 — octet-stream·`X-Accel-Buffering`/`no-transform` 없음·heartbeat 없음·최장 침묵 60초 = nginx 기본 읽기 시간 제한·끊기면 결과 불명인데 commit·차감 → 파일럿 준비 엔트리 2·11, 버전 어긋남 F5 → 엔트리 11 롤백 점검, 받아들인 것 F6 + F1·F3 결과 불명 규칙, 관측 F8 — 모두 HTTP 200·작업이 요청 span 밖·비용 증폭은 기존 성질·세션별 동시 상한은 14.5, 접근성 A3·A4). F8의 `.instrument(Span::current())`는 `web`에 `tracing` 직접 의존(새 의존, 라이선스 게이트 대상)이 필요해 하지 않고 적었다. README: 단계 설명(`ContextAssembly`는 조립, `ModelWait`는 마지막 재확인 뒤 대기 — 옮긴 자리 때문에 "assembled and checked again"이 거짓이 됨)과 `progress-tracer.spec.ts` 설명(한국어·320×568·세 자리 경과). CONVENTIONS는 거짓이 된 문장이 없어 그대로다.

**계획·지시와 다른 점.** (a) 지시의 "`fastForward` the tick" 대신 `page.clock.runFor`를 썼다: Playwright `fastForward`는 지난 타이머를 한 번씩만 부르므로(`playwright-core` `_innerFastForwardTo`가 만기를 끝 시각으로 모은 뒤 `_runTo`) 1초마다 다시 거는 tick은 1초만 오른다; `runFor`는 그 사이 타이머를 차례로 모두 부르고 타이머마다 실제 `setTimeout`으로 양보해(`_callFirstTimer`) wasm future가 다음 tick을 건다. 앱에서 rAF를 계속 거는 곳은 없다(`dioxus-web` history의 한 곳뿐). (b) e2e 질문 한도 전제를 `≥ 3`에서 `≥ 5`로(시험 1이 다섯 번 차감, compose 기본 10). (c) `FlakyAccess`는 `AtomicBool::swap` — 처음 쓴 `AtomicUsize::fetch_update`가 이 툴체인에서 deprecated(`try_update`로 개명)라 `clippy -D warnings`가 막았다(검증 중 고친 시험 코드). (d) e2e helper `readyToAsk`는 `check:helpers` R5(`ready\w*` 예약 이름)에 걸려 `fillAndMeasure`로.

**가드(제품 수정마다; 변형은 edit 도구, 복원은 백업 복사 뒤 매번 `sha256sum -c` 네 파일 OK — `restore-*.txt`).**

| 가드 | 임시 변형 | 결과 |
|---|---|---|
| R1 | `still_allowed`의 `Err(_)`를 `Ok(_)`처럼 `Completed(Refused(NotFound))`로 | `ask_progress_access` `an_access_check_that_fails_mid_run_leaves_the_outcome_unknown` FAILED(`no outcome: [Progress(ContextAssembly), Completed(Refused(NotFound))]`), 9 passed 1 failed(`guard-R1.log`) |
| R4 | `read_back`의 `Err`를 옛 `served_failure(&error).map(Refused)`로 | 서버 `a_recorded_question_whose_session_cannot_be_read_back_is_an_unknown_outcome` FAILED(`… Recording, Completed(Refused(Unavailable))`, 9 passed 1 failed, `guard-R4-server.log`), 단위 `a_recorded_question_is_refused_only_when_its_session_is_out_of_sight` FAILED(`left: Some(Refused(Unavailable))`, `right: None`, `guard-R4-web.log`) |
| R1+R4 다시(최종 시험 파일) | 위 둘을 함께 | 두 서버 시험만 FAILED, 8 passed 2 failed(`guard-R1R4-final.log`) |
| R2 | `entered(ModelWait)`를 승인 재확인 뒤(옛 자리)로 | `the_last_checks_before_the_model_call_follow_the_model_wait_report` FAILED(`left: Ok(AiSessionResult { remaining: 9, … })`, `right: Err(Denied)` — 옛 자리에서는 철회된 승인으로 모델이 불리고 기록됨), 39 passed 1 failed(`guard-R2.log`) |
| R9 | 표지를 옛처럼 prompt 전체에서 찾음 | `only_the_askers_own_question_carries_the_timeout_marker` FAILED(`a member's record: answers at once`), 13 passed 1 failed(`guard-R9.log`) |
| R5 | `keep_unframed`의 한도를 사실상 없앰 | `an_unframed_body_beyond_its_cap_is_malformed` FAILED(`left: Err(NotProgressStream)`, `right: Err(Malformed)`), 7 passed 1 failed(`guard-R5.log`) |

CSS는 바꾸지 않았으므로 CSS 가드는 없다.

**측정(시험 1, PG `pg-layout.txt`, px, 창 기준; Turso는 320×568의 스크롤 위치만 1px 미만 다르고 크기·줄 수·간격은 같음 — `turso-layout.txt`).** 진행 줄 글꼴 13px, 줄 높이 18.85px, 행 `nowrap`. 영어 1280×900·390×844 값은 K3b 표와 소수점까지 같다(CSS 무변경).

| 창 | 단계(경과) | 패널 y | `Ask privately` x, y–아래(너비) | 진행 줄 x, y–아래(너비×높이) | 줄 수 |
|---|---|---|---|---|---|
| 1280×900 | 셋(0·1·2 s) | 423.64–876.00 | 921, 813.86–859.45(누르기 전 110.63 → 96.39) | 1029.39, 827.23–846.08(204.61×18.84), 저장 단계만 817.81–855.50(×37.69) | 1·1·2 |
| 390×844 | 셋(0·1·2 s) | 303.23–2025.30 | 49, 693.45–739.05(110.63 → 96.39) | 157.39, 706.83–725.67(186.61×18.84), 저장 단계 697.41–735.09(×37.69) | 1·1·2 |
| 320×568 넓은 경과 | Waiting for the AI model(`121 s`) | 55.23–2849.38 | 49, 521.58–567.17(110.63 → 96.39) | 157.39, 525.53–563.22(116.61×37.69) | 2 |
| ko 1280×900 | 셋(0·1·2초) | 423.64–876.00 | 921, 813.86–859.45(150.20 → 94.20, `처리 중…`) | 1027.20, 827.23–846.08(206.80×18.84) | 1·1·1 |
| ko 390×844 | 셋(0·1·2초) | 407.80–3565.31 | 49, 798.02–843.61(150.20 → 94.20) | 155.20, 811.39–830.23(188.80×18.84) | 1·1·1 |
| ko 320×568 | 셋(0·1·2초) | 80.86–4497.13 | 49, 521.11–566.70(150.20 → 94.20) | 155.20, 525.06–562.75(118.80×37.69) | 2·2·2 |
| ko 320×568 넓은 경과 | AI 모델의 답을 기다리는 중(`121초`) | 80.86–5330.66 | 49, 521.11–566.70(150.20 → 94.20) | 155.20, 525.06–562.75(118.80×37.69) | 2 |

읽기: 모든 창·언어·단계에서 버튼 위·아래 변화 0px, 행은 감기지 않고 진행 줄은 최대 두 줄(37.69px)로 버튼 높이 45.59px 안이며(두 줄일 때 위·아래 여유 3.95px로 세로 가운데) 패널 상자와 창 안이다. 320×568에서 진행 줄 너비는 116.61(영어)·118.80(한국어)px이고 가장 긴 줄(`Waiting for the AI model 121 s`, `AI 모델의 답을 기다리는 중 121초`, 한국어 세 문구)도 두 줄이다. 그래서 `style/tailwind.css`를 바꾸지 않았다(전·후 측정이 같음). 패널 y가 창마다 다른 것은 쌓인 패널의 스크롤 위치와 차례 수 때문이고 단언은 상대 위치로만 한다.

**명령과 결과(최종, 가드 복원 뒤, 모두 `env -u RUST_LOG CARGO_TARGET_DIR=/mnt/build/cargo-magicpot`, 차례로 하나씩, `summary.tsv`, 경고 0).**
- `cargo fmt --check` exit 0(편집 뒤 `cargo fmt` 한 번, 바뀐 곳은 이번 편집 줄뿐; 시험 수정 뒤 다시 exit 0).
- `cargo test -p ideapot-wire progress` exit 0: `progress::tests::` 8 passed(7 + `an_unframed_body_beyond_its_cap_is_malformed`).
- `cargo test -p ideapot-application --test ai_session` exit 0: 40 passed(38 + `the_last_checks_before_the_model_call_follow_the_model_wait_report`, `a_topic_change_during_the_model_call_stops_after_recording`).
- `cargo test -p ideapot-server --features test-kit --bin ideapot-server test_model` exit 0: 14 passed(13 + `only_the_askers_own_question_carries_the_timeout_marker`).
- `cargo test -p ideapot-server --test ask_progress_access --test attention_access --test breadth_depth_access --test expert_request_access --test sharing_access --test wording_clarification_access` exit 0(최종 시험 파일로 다시, 240s): `ask_progress_access` 10 passed(8 + `an_access_check_that_fails_mid_run_leaves_the_outcome_unknown`, `a_recorded_question_whose_session_cannot_be_read_back_is_an_unknown_outcome`; 이름 바뀐 `progress_adds_no_ledger_event_and_rings_no_doorbell` 포함), 옮긴 다섯 바이너리 각 1 passed.
- `cargo test -p ideapot-web --features server --lib` exit 0: 1285 passed(1283 + `served_sentences_become_codes_the_form_reads_the_same_way`, `a_recorded_question_is_refused_only_when_its_session_is_out_of_sight`).
- `cargo clippy -p ideapot-web --features server --all-targets -- -D warnings` exit 0; `cargo clippy -p ideapot-server --all-targets --features test-kit -- -D warnings` 처음 exit 101(시험의 deprecated `fetch_update`, 위 (c)) → 고친 뒤 exit 0; `cargo clippy -p ideapot-web --features web --target wasm32-unknown-unknown -- -D warnings` exit 0; `cargo clippy -p ideapot-wire -p ideapot-application --all-targets -- -D warnings` exit 0.
- `cargo xtask experience-check` exit 0 `0 violations in 2385 scoped items`; `--self-test` exit 0 `19 rules each found at their planted line, negative fixtures clean`.
- e2e 정적: `npm --prefix e2e run check:helpers` 처음 1건(R5, 위 (d)) → 고친 뒤 `0 violations in 84 spec files`; `check:helpers:self-test` `self-test ok: R1-R8 …`; `report:self-test` `self-test ok`; `tsc --noEmit`(12.24 설정: `--target ES2024 --lib ES2024,DOM,DOM.Iterable --module nodenext --strict --skipLibCheck`, `support.ts progress-tracer.spec.ts objection-ai.spec.ts playwright.config.ts`) exit 0; dummy env `--list` exit 0 `Total: 260 tests in 84 files`(시험 수 그대로, K4 목록과의 diff는 시험 1의 바뀐 제목 한 줄뿐, README 수치 변경 없음).
- 찾기: `rg -c 'serde_json::Value|#\[allow'`(바꾼 Rust 파일) 0건; `rg -n 'ip-test:' crates --glob '!crates/server/src/test_model.rs'` 0건; golden·domain·adapters·kernel·migrations·`style/tailwind.css`·`CONVENTIONS.md`·`docs/devcontainer-host-browser.md`는 이번에 건드리지 않음. `sha256sum -c /tmp/ideapot-141-fix/bak/guard.sha256` 네 파일 OK.

**narrow e2e(스펙 하나씩, `/tmp/ideapot-e2e-narrow.sh <pg|turso> "<spec>"`, 스크립트 끝 `down -v`로 그 프로젝트만 내림, Docker 빌드마다 `wasm-opt … SIGABRT` 뒤 계속).**

| 스펙 | PG | Turso |
|---|---|---|
| progress-tracer | exit=0, 4 passed(55.5s, 벽시계 587s, `pg-progress-tracer-1.log`) | exit=0, 4 passed(52.0s, 486s) |
| objection-ai | exit=0, 3 passed(13.6s, 529s) | exit=0, 3 passed(9.2s, 29s) |

실패·재실행 없음. 끝에 남은 컨테이너는 `ideapot-32-pg186`(Up)과 원래 멈춰 있던 둘뿐. 끝: `ls target` → 없음(exit 2). 커밋 없음.

**남는 것.** K5(전체 게이트·Manual). 이번 수정으로 생긴 STOP 없음(카탈로그 문장 추가 없음, CSS 수정 불필요).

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
