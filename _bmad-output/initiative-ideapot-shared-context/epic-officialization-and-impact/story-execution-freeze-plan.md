---
title: '재논의 중 영향받은 비가역 실행 정지와 판단 요청'
type: 'feature'
ticket: '9'
created: '2026-11-02'
status: 'built'
baseline_revision: 'efeca72eded68729a92f6846bd87e609bc9262d5'
route: 'full'
route_source: 'auto'
risk: 'high'
review: 'quick'
review_source: 'pinned'
lenses_ran: []
review_loop_iteration: 0
followup_review_recommended: false
context:
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-officialization-and-impact/epic-officialization-and-impact.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-officialization-and-impact/tickets.toml'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-officialization-and-impact/story-execution-records-plan.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-officialization-and-impact/story-reconsideration-plan.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-officialization-and-impact/story-impact-review-plan.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-officialization-and-impact/story-officialization-tracer-plan.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/architecture-ideapot-shared-context/architecture-ideapot-shared-context.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/spec-ideapot-shared-context/open-decisions.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-facilitation-depth/story-attention-list-plan.md'
warnings: ['oversized']
deferred: []
---

<intent-contract>

## Intent

**Problem:** 5.3이 실행 항목·진행·완료·공동 판단(회차·`ExecutionJudgmentHeld`·`Stopped`의 진행 거부)을 기록하고 5.8이 원인 있는 영향과 같은 batch에서 재논의(`ReconsiderationOpened`, 공식 stream)를 열지만, 재논의가 열려도 그 공식 버전에 연결된 실행은 아무 상태도 바뀌지 않는다. 그래서 CAP-24·AD-6 파일럿 정책("영향받는 되돌릴 수 없는 실행은 판단이 기록될 때까지 정지, 무관한 실행은 계속, 되돌릴 수 있는 실행은 위험과 유지 조건을 명시해 판단"), AD-3 교차 모듈 반응 표("합의 재논의(agreement) → 영향 실행 판단 요청과 되돌릴 수 없는 실행 정지(execution)"), KF-3 5단계, OQ-2("미확정은 판단 대기, UI가 자동 유지·재개를 승인하지 않음")가 구현되지 않았고, 판단자에게 판단을 요청할 길도 없다.

**Approach:** execution 모듈이 5.3 실행 stream에 nested arm `ExecutionJudgmentRequested`(효과 `Halted` | `JudgmentNeeded`)를 더하고, 5.8 helper `reconsideration::react`가 재논의를 여는 바로 그 batch에서 열린 공식 버전에 연결된 미완료 실행마다 이 이벤트를 붙이며 실행 stream expected를 선언한다(호출 지점은 5.8의 반응 블록과 5.10 수용 batch 그대로). 이 이벤트는 그 실행의 현재 판단 회차를 닫고, 비가역·미분류 실행은 새 상태 `Halted`(정지·판단 대기)가 되어 5.3의 진행 거부 단일 지점 `progress_allowed`가 진행·완료를 거부하며, 가역 실행은 상태를 그대로 둔 채 "판단 필요"가 된다. 정지는 요청 뒤 회차에서 필요한 판단자 전원의 같은 판단(5.3 `Held`, `Stop` 또는 `Resume`)으로만 바뀌고, 재논의가 닫혀도 자동으로 풀리지 않는다. 판단 요청은 필요한 판단자(5.3 `required_judges`)에게 내용 없는 attention 항목으로 가고, S-02 "Executions"·S-09 실행 행이 정지·판단 필요를 합의·공식 문구와 다른 줄로 보인다.

## Boundaries & Constraints

**Always:**

- 사용자 결정(2026-11-01, 그대로 구현): 미분류 실행은 비가역으로 본다(5.3 `treated_as_irreversible`). 정지는 재논의가 열릴 때(5.8이 원인과 같은 batch에서 자동으로 연다) **같은 batch에서** 시작한다. 판단(유지·제한·중단·재개)은 제품 오너(사안 소유자)와 영향받은 관련 구성원 **전원의 같은** 판단일 때만 성립하고 그 밖은 '판단 대기'다(5.3 규칙 그대로). 재개에도 같은 공동 판단이 필요하다. '정지'는 기록된 상태와 진행·완료 기록 거부이며 실행기 연동은 없다. 사안당 결정 하나. 5.1·5.3·5.7·5.8의 이름(`official_stream_id`, `OfficialState`(`version` 포함), `execution` 모듈·`ExecutionEvent`·`execution_stream_id`·`ExecutionsState`·`ExecutionRecord`(`round`)·`evolve`·`fold_executions`·`topic_owner`·`required_judges`·`round_status`·`operating_state`·`treated_as_irreversible`·`progress_allowed`·`decide_state_judgment`·`register_execution`·`ExecutionService`·`ExecutionsWire`·`ExecutionWire`·`ExecutionStateWire`·`#execution-{n}`, `ReconsiderationEvent`·`ReconsiderationOpened`·`fold_reconsiderations`·`ReconsiderationState::open()`·`react`·`ReconsiderationReactionInput`·`ReconsiderationReaction`, `ImpactReviewService`·`ImpactExecutionWire`·`impact::change_anchor`·`#impact-change-v{t}-execution-{n}`, `AttentionLinkWire.screen`)은 계약이다. 구현된 이름이 계획과 다르면 구현된 이름을 쓰고 Implementation Notes에 적는다.
- 핵심 설계(결정 1, 기본값 (a) — 명시 이벤트): 정지·판단 필요는 **실행 stream의 이벤트로 기록**한다. 읽을 때 "재논의가 열려 있으면 정지"로 계산하지 않는다(Design Notes 비교). 그래서 진행·완료·판단 명령의 판정과 경합 직렬화는 5.3이 이미 선언하는 실행 stream 하나로 끝나고, 그 명령들이 공식 stream을 새로 선언하지 않는다.
- 저장(AD-2·AD-3·AD-4·AD-6·AD-7) — 새 stream·`DomainEvent` 변형·ledger `event_type`·migration·projection 열·port 메서드 없음:
  - 5.3 `ExecutionEvent`에 arm `JudgmentRequested(ExecutionJudgmentRequested)` 추가(serde externally tagged, ledger `event_type`은 5.3의 `"Execution"` 그대로, header `schema_version: 1`, payload `schema_version` 없음):
    - `ExecutionJudgmentRequested { execution_id: Uuid, topic_id: Uuid, topic_version: u64, round: u64, reconsideration: u64, official_version: u64, effect: JudgmentRequestEffect }` — canonical 키 순서 `effect, event_type, execution_id, official_version, reconsideration, round, topic_id, topic_version`.
    - `JudgmentRequestEffect { Halted, JudgmentNeeded }`: `encode_enum_tag`(5.3 `Reversibility`와 같은 방식).
  - 의미: `round` = 이 이벤트가 닫는 회차(= 그 시점 `record.round()`). `reconsideration`·`official_version` = 그 재논의의 번호와 재논의 대상 공식 버전(`ReconsiderationOpened`의 같은 이름 필드). `topic_version` = 그 batch commit 뒤 사안 버전(재논의 열림 batch는 `ReconsiderationOpened.topic_version`, 등록 batch는 s1 `facts.version`). `effect` = 등록 때 고정된 가역성으로 결정: `treated_as_irreversible(reversibility)`이면 `Halted`, 아니면 `JudgmentNeeded`(AD-6 "포함한 항목"으로 판정 결과를 기록).
  - `ExecutionEvent::{execution_id, topic_id}` 접근자에 arm 추가 → `workbench_topic_of`·memory `belongs`·`notification_topic`(5.3, 접근자 경유)은 코드 변경 없이 새 arm을 포함한다.
- 영향받는 실행(결정 3): 재논의 r(공식 버전 n)이 열릴 때 `registered.official_version == n` ∧ 미완료(`completed.is_none()`)인 실행 전부. 다른 공식 버전에 연결된 실행·완료된 실행·다른 사안의 실행은 이벤트를 받지 않는다("무관한 실행은 그대로").
- 판단 규칙(domain 순수, 5.3 `crates/domain/src/execution.rs` 확장):
  - `ExecutionRecord`에 `requests: Vec<(Uuid /*event id*/, ExecutionJudgmentRequested)>`. `round() = 1 + held.len() + requests.len()`(5.3 계약 "5.9의 정지 이벤트도 회차를 닫게 이 함수에 더한다"). 회차를 닫는 이벤트(`Held`·`JudgmentRequested`)의 `round`는 서로 겹치지 않으므로 "마지막으로 닫힌 회차"가 순서를 정한다.
  - `evolve` arm: 모르는 실행·완료된 실행·`round != record.round()` → `ExecutionError::OutOfOrder`; 통과하면 `requests` push, `record.version += 1`, 실행 stream `version += 1`.
  - `pub fn open_request(record: &ExecutionRecord) -> Option<&(Uuid, ExecutionJudgmentRequested)>` = 마지막 요청의 `round`가 모든 `held`의 `round`보다 크면 그 요청, 아니면 `None`(그 뒤 성립이 요청을 닫는다).
  - `operating_state`: 마지막으로 닫힌 회차가 `effect == Halted`인 요청이면 새 `ExecutionState::Halted`; 그 밖은 5.3대로 마지막 `held`의 판단(없으면 `NotJudged`) — `JudgmentNeeded` 요청은 상태를 바꾸지 않는다.
  - `progress_allowed`: 5.3 순서(완료 → `Completed`, `Stopped` → `Stopped`) 뒤에 `Halted` → 새 `ExecutionError::Halted`. 진행·완료 명령(`decide_record_progress`)은 이 함수만 거치므로 다른 변경 없음.
  - `decide_state_judgment`(5.3 순서 유지, 두 줄만 바뀜): `Resume`은 상태가 `Stopped` 또는 `Halted`일 때만(그 밖 5.3 `ResumeNotStopped`); 상태 `Halted`에서 `Maintain`·`Restrict` → 새 `ExecutionError::HaltedNeedsJudgment`(5.3 `Stopped`의 `StoppedNeedsResume`과 같은 자리). 성립 규칙(`owner_is_member ∧ judges ≥ 2 ∧ 현재 회차 전원 같은 판단`)·`Held` 기록·조건 필수 규칙은 5.3 그대로. `Halted`에서 `Held(Stop)` → `Stopped`(계속 거부, 이후 `Resume` 성립 필요), `Held(Resume)` → `Resumed`(진행 허용).
  - 반응 결정: `pub struct RequestJudgments { topic_id: Uuid, topic_version: u64, reconsideration: u64, official_version: u64 }`, `pub fn judgment_request(record: &ExecutionRecord, command: &RequestJudgments) -> ExecutionJudgmentRequested`(round = `record.round()`, effect = 가역성), `pub fn decide_request_judgments(state: &ExecutionsState, command: &RequestJudgments) -> Vec<ExecutionEvent>`(위 "영향받는 실행"을 `number` 순으로; 없으면 빈 Vec). 이미 열린 요청이 있는 실행도 새 재논의면 새 요청을 받는다(회차를 다시 닫음, 결정 9).
  - `ExecutionError`에 `Halted`·`HaltedNeedsJudgment`, Display: `Halted` `This execution is halted pending a joint judgment. Progress and completion are recorded again only after every required judge states Resume.`, `HaltedNeedsJudgment` `A halted execution can only be stopped or resumed.`(application은 둘 다 Display 그대로 `Invalid`).
- 반응(application, 5.8 `crates/application/src/services/reconsideration.rs`의 `react`):
  - `ReconsiderationReaction.expected`를 `Vec<ExpectedStreamVersion>`으로 한다(5.8이 단일 값으로 구현했으면 Vec으로 바꾸고 호출부의 넣는 한 줄을 `extend`로 바꾼다 — 5.8 "호출부 무변경" 계약의 유일한 예외, Plan Change Log). 공식 stream expected(5.8)는 그대로 언제나 포함한다.
  - `opened`가 `Some`이면 같은 함수 안에서: `let executions = execution::fold_executions(input.snapshot)?`(같은 s1, 추가 port 읽기 0) → expected에 `(execution_stream_id(topic_id), executions.version)`을 **영향받는 실행이 0개여도 언제나** 더함 → `decide_request_judgments(&executions, &RequestJudgments { topic_id, topic_version: opened.topic_version, reconsideration: opened.reconsideration, official_version: opened.official_version })`의 이벤트를 `ReconsiderationOpened` **뒤에** `events`로 더함(stream = 실행 stream). `opened`가 `None`(공식 기록 없음·이미 열림)이면 실행 stream을 선언하지도 쓰지도 않는다.
  - header는 호출부 규칙 그대로: `causation_id` = 원천 이벤트 id(기존 반응 관례), `correlation_id` = command id, actor = principal. `topic_guard`·기존 expected·receipt·`target_id`·원천 이벤트 바이트는 그대로. batch 이벤트 순서 = 원천 → 사안 전진(들) → 정렬 무효화 → 산출물 영향 → `ReconsiderationOpened` → 실행 요청들(번호 순).
  - 5.10 수용 batch는 같은 `react`를 부르므로 이 반응을 자동으로 받는다(추가 코드 없음; 2026-11-02 Plan510Scope에 통지함).
- 재논의 중 등록(결정 8, 5.3 `register_execution` 확장): s1에서 `fold_reconsiderations`(5.8, 같은 snapshot)로 열린 재논의 r이 있고 그 `official_version == command.official_version`이면, `ExecutionRegistered` 뒤 같은 batch에 `judgment_request(새 record, RequestJudgments { topic_version: s1 facts.version, reconsideration: r, official_version })`(round 1)을 붙인다. expected는 5.3 그대로(사안·공식(`official.version`)·실행 stream)라 열림·닫힘과 직렬화된다. 등록 receipt·digest·`number`는 5.3 그대로(`held: None`).
- 해제(결정 4): 요청은 그 뒤 회차의 `Held`로만 닫힌다(5.3 성립 규칙). 재논의가 재공식화나 "변경 없음"으로 닫혀도 `Halted`·판단 필요는 그대로다(자동 유지·재개 없음, OQ-2). 열린 재논의 중 추가 원인(5.8 "Added while open")은 새 요청을 만들지 않는다; 닫힌 뒤 새 재논의가 열리면 그 공식 버전의 미완료 실행이 다시 요청을 받는다(결정 9).
- 명령 batch 불변: 5.3 진행·완료·판단 명령은 사안·실행 stream expected 그대로(공식 stream 선언 추가 없음). 그 판정에 필요한 정지 사실이 실행 stream 안에 있다.
- 읽기(5.3 `ExecutionService::executions`, 같은 s1, 추가 snapshot 0): 실행마다 application `ExecutionView.request: Option<JudgmentRequestView { reconsideration, official_version, effect, topic_version, requested_at_micros, reconsideration_open: bool }>` = `open_request(record)`가 있고 실행이 미완료일 때(`reconsideration_open` = `fold_reconsiderations(&s1)`에서 그 번호의 재논의가 닫히지 않음; `requested_at_micros` = 요청 이벤트 header 시각). `allowed_judgments`(5.3 서버 판정)는 `Halted`면 `[Stop, Resume]`. 가시성·이름 규칙·두 번째 확인은 5.3 그대로(현재 구성원 전원 같은 내용).
- S-09(5.7 `ImpactReviewService`, 같은 snapshot): `ImpactExecutionWire`에 `#[serde(default, skip_serializing_if = "Option::is_none")] judgment_request: Option<ExecutionJudgmentRequestWire>`(위 view와 같은 값), `state`는 5.3 enum이라 `Halted`가 컴파일로 강제된다.
- wire(5.3 `crates/wire/src/execution.rs`; 기존 키 집합 보존):
  - `ExecutionStateWire`에 `Halted`(snake `halted`), 새 `JudgmentRequestEffectWire { Halted, JudgmentNeeded }`(snake `halted`·`judgment_needed`), 새 `ExecutionJudgmentRequestWire { reconsideration: u64, official_version: u64, effect: JudgmentRequestEffectWire, topic_version: u64, requested_at_micros: i64, reconsideration_open: bool }`(키 항상 전부).
  - `ExecutionWire`에 `#[serde(default, skip_serializing_if = "Option::is_none")] judgment_request: Option<ExecutionJudgmentRequestWire>`(결정 13: 요청이 없으면 키가 없어 5.3·5.7의 키 집합 단정이 그대로다).
- attention(4.7, `attention/items.rs` 새 `execution_request_items(read: &TopicRead<'_>)`, 이미 읽은 s0만 사용 — 추가 snapshot·본문 0; `mod.rs`의 `items.extend` 목록 끝에 추가): s0에서 `fold_executions`·`topic_owner`·`required_judges(owner, &s0.access.facts)`·`fold_reconsiderations`로, 실행마다 `open_request`가 있고 ∧ 미완료 ∧ 보는 사람이 `judges`에 있음 ∧ 보는 사람의 현재 회차 표명이 없음이면 항목 1개(결정 10):
  - kind `execution_judgment_requested`, `AttentionCategory::ChangesAffectingMe`, subject = `execution_id`, revision = 요청 이벤트 id, since = 그 이벤트 시각.
  - reason: `Execution {n} is halted pending a joint judgment after reconsideration {r} of official version {v} opened.` / `Execution {n} needs a joint judgment after reconsideration {r} of official version {v} opened.`
  - impact: `It is treated as irreversible, so its progress and completion are refused until every required judge states the same judgment. Silence is not a judgment.` / `It is reversible and may continue, but it needs a judgment with its risk and conditions from every required judge. Silence is not a judgment.`
  - action: `State your judgment on Execution {n}.`
  - links: `Open execution`(anchor `execution-{n}`, 기본 screen) + 재논의 r의 첫 원인 event id로 5.7 `impact::change_anchor(viewer, s0, ..)`가 `Some`이면 `Review the impact (S-09)`(screen `Impact`).
  - 기존 항목·key·문구는 그대로. 담당이 판단자가 아니면 항목이 없다(실행 절에서 상태를 본다).
- 알림·실시간(AD-15, 새 `ChangeKind`·분기 없음): 요청 이벤트는 5.3 `NotificationDecision::Execution` → 현재 구성원 `execution`(내용 없음); 열림 batch는 이제 `topic`·`agreement`·`execution`을 낸다. web `attention.rs` `ATTENTION_KINDS`에 `ChangeKind::Execution`을 더한다(판단 표명이 항목을 없애므로; 기존 300 ms debounce). 5.3 `Executions`(`Execution`·`Topic`·`Agreement`)와 5.7 S-09(`Execution` 포함) live 목록은 그대로다(재논의 닫힘 = `Agreement`가 이미 있음).
- UI(5.3 `crates/web/src/execution.rs`; 목록 `ol/ul/li`, `article` 금지; 새 `role="status"`·`role="alert"` 없음):
  - li에 `data-execution-state="halted"`(새 값), 열린 요청이 있으면 `data-judgment-request="halted|judgment_needed"`.
  - `p#execution-{n}-state` `Halted`: `Execution state: Halted pending judgment. Progress and completion are refused until every required judge states the same judgment: Stop or Resume.`
  - `p#execution-{n}-request`(`#execution-{n}-reversibility` 뒤, 열린 요청이 있을 때만; `{t}` = 요청 `topic_version`, `{v}`·`{r}` = 공식 버전·재논의 번호):
    - Halted·열림: `Judgment requested at Topic v{t}: official version {v} is under reconsideration (reconsideration {r}). This execution is treated as irreversible, so it is halted until every required judge states the same judgment.`
    - Halted·닫힘: `Judgment requested at Topic v{t} for reconsideration {r} of official version {v}. The reconsideration is closed, but this execution stays halted until every required judge states the same judgment.`
    - JudgmentNeeded·열림: `Judgment needed since Topic v{t}: official version {v} is under reconsideration (reconsideration {r}). This execution is reversible, so it may continue while every required judge states a judgment with its risk and conditions.`
    - JudgmentNeeded·닫힘: `Judgment needed since Topic v{t} for reconsideration {r} of official version {v}. The reconsideration is closed; the judgment is still needed.`
  - `Halted`면 5.3 `Stopped`와 같이 `Record progress`·`Record completion` 폼 대신 상태 줄만; `State judgment` radio는 서버의 `allowed_judgments`(`Stop`·`Resume`)만. 결과·오류 줄은 5.3 문구 그대로(서버 Display 문구 그대로 표시).
  - S-09(5.7 `crates/web/src/impact.rs`): 실행 li에 `p#impact-change-v{t}-execution-{n}-request` `Halted pending judgment since reconsideration {r} of official version {v}.` / `Judgment needed since reconsideration {r} of official version {v}; reversible, so it may continue.`(열린 요청일 때만), 상태 줄은 5.3 상태 문구 함수(새 `Halted` 문구 포함).
  - S-08·공식 뷰·5.8 `ReconsiderationRecords`에는 실행 문구를 두지 않는다(5.3 Never 그대로).
- AI(AD-5·AD-10): 요청·정지는 `ContextAssembler` 입력·`EvidenceUsed`·S-04 항목이 아니다. AI 주체는 판단·진행을 못 한다(5.3 사람 판정 그대로). UI는 자동 유지·재개를 하지 않는다.
- 세 backend(memory·PG·Turso)는 열림 batch의 요청 이벤트·expected·경합·rollback·읽기에서 같은 결과를 내며 공용 conformance로 고정한다. README S-02 실행 문단·S-09 문단·e2e 목록·수를 갱신한다.

**Never:**

- 읽을 때 "재논의가 열려 있으면 정지"로 계산해 저장된 상태를 대신하거나, 정지·판단 필요를 재논의 열림과 다른 commit으로 미루지 않는다(열림 batch에 영향받는 실행이 있으면 요청은 언제나 같은 batch에 있다).
- 재논의 닫힘(재공식화·"변경 없음")·구성원 변화·침묵·시간 경과로 정지를 풀거나 실행 상태를 바꾸지 않는다. 소유자 단독·관련 구성원 단독·다수결 해제를 만들지 않는다. UI·서버가 판단을 대신 기록하지 않는다.
- 다른 공식 버전에 연결된 실행·완료된 실행·다른 사안의 실행에 요청을 쓰거나 상태를 바꾸지 않는다. 가역 실행을 정지시키지 않는다.
- agreement·사안·decision·표명 stream에 실행 사실을 쓰거나, 실행 이벤트로 재논의를 열거나 닫지 않는다. 진행·완료·판단 명령에 공식 stream 선언·사안 전체 guard를 더하지 않는다.
- 새 `DomainEvent` 변형·stream·migration·projection 열·port 메서드·`ChangeKind`·CLI 명령·서버 함수를 만들지 않는다. `#[allow(clippy::...)]`를 새로 붙이지 않는다.
- 요청·정지 DTO·DOM·접근성 이름·SSE·attention·오류 문구에 구성원·실행·이벤트·재논의·content UUID를 담지 않는다(요청의 `command_id`·`topic_id`만). 실행 상태를 `Agreed`·`Consensus`·`Official` 어휘로 쓰지 않는다.
- 기존 golden hex·이벤트 바이트·5.3 멱등 digest·5.3 성립 규칙·5.8 열림 규칙·S-08·공식 뷰 문구를 바꾸지 않는다.
- 이 엔트리 밖: 참여 범위 이의(5.10), 리팩터 sweep(5.11), KF-3 통합 e2e(5.12), 가역성 재분류·분류 이견(OQ-2 잔여, 결정 14), 실행별 영향 범위 지정(5.3 결정 6), 사안 안 여러 결정(deferred), 실행기 연동.

## I/O & Edge-Case Matrix

| Scenario | Input / State | Expected Output / Behavior | Error Handling |
|----------|--------------|---------------------------|----------------|
| 열림·비가역 | 공식 v1, 실행 1(Irreversible), Topic members 자료 개정 | 같은 batch: 원천…`ReconsiderationOpened{1}`·`ExecutionJudgmentRequested{exec 1, round 1, r 1, official 1, Halted}`, expected에 공식·실행 stream; 실행 1 `halted`, 요청 줄, 판단자 attention | 없음 |
| 미분류 | 실행 2(Unclassified) | `Halted`, 같은 문구 | 없음 |
| 가역 | 실행 3(Reversible), 이전 상태 Maintained | `JudgmentNeeded`, 상태 `Maintained` 그대로, 진행 허용, 판단 필요 줄 | 없음 |
| 완료 | 실행 4 완료 | 요청 없음, 화면 그대로 | 없음 |
| 다른 버전 | 실행 5가 공식 v1, 재논의 대상 v2 | 요청 없음(무관) | 없음 |
| 실행 없음 | 공식 v1, 실행 0 | 요청 0, 실행 stream expected 0 선언 | 없음 |
| 공식 없음·이미 열림 | `opened == None` | 실행 stream 선언·쓰기 0 | 없음 |
| 원인 6종 | 자료 개정·철회·접근 상실, Accepted 정정, 불변 조건 개정, 5.4 전제 검토 | 각각 같은 batch 요청 | 없음 |
| 정지 진행 | `Halted`에 진행·완료 | 쓰기 0 | Invalid(Halted 문구) |
| 이전 표명 | 열림 전 소유자 Maintain(회차 1) | 회차 1 닫힘, 새 회차 `not stated in this round` | 없음 |
| 정지 판단 | `Halted`에 Maintain/Restrict | 쓰기 0 | Invalid("A halted execution can only be stopped or resumed.") |
| 재개 대기 | 소유자 Resume만 | pending, `Halted` 유지, 진행 거부 | 없음 |
| 재개 성립 | 판단자 전원 Resume | `Held(Resume)`, `Resumed`, 요청 닫힘, 진행 허용, attention 사라짐 | 없음 |
| 중단 성립 | 전원 Stop | `Stopped`(5.3 문구), 진행 거부, 이후 Resume 성립 필요 | 없음 |
| 엇갈림 | Stop vs Resume | `Differ`, `Halted` 유지 | 없음 |
| 닫힘 뒤 | "변경 없음" 닫힘·재공식화 | `Halted` 그대로, 요청 줄 닫힘 문구 | 없음 |
| 열린 중 등록 | 재논의 1 열림, Irreversible 등록 | 같은 batch `Registered`+`JudgmentRequested{round 1, Halted}` | 없음 |
| 추가 원인 | 열린 재논의에 새 원인 | 새 요청 0 | 없음 |
| 새 재논의 | 닫힌 뒤 재논의 2(같은 공식 버전) | 미완료 실행마다 새 요청(회차 다시 닫힘) | 없음 |
| 경합·실행 쓰기 | 원인 s1 뒤 실행 쓰기 commit | 원인 commit 없음 | Conflict(재시도에서 포함) |
| 경합·진행 | 진행 s1 뒤 열림 commit | 진행 commit 없음 | Conflict(재시도 Halted 거부) |
| 경합·등록 | 등록 s1 뒤 열림 commit | 등록 commit 없음 | Conflict(재시도 등록+요청) |
| 낡은 화면 | 열림 전 화면 version으로 판단 | 쓰기 0 | Conflict |
| 판단자 변화 | 열린 요청 중 관련 추가·제거 | 5.3 규칙(대기 사유 재계산), 요청 유지 | 없음 |
| attention | 소유자·관련 판단자 / 비관련·비판단자 담당 | 판단자에게만 항목, 표명 뒤 사라짐 | 없음 |
| 비구성원 | 비구성원·없는 사안 | 5.3 그대로 같은 `not found` | NotFound |
| 다른 사안 | 사안 A 열림 | 사안 B 실행·attention 무변화 | 없음 |
| 옛 데이터 | 5.9 이전 ledger | 그대로 decode, 소급 요청 없음, wire 키 그대로 | 없음 |

</intent-contract>

## Code Map

- `crates/domain/src/execution.rs`(5.3) -- `ExecutionEvent::JudgmentRequested` arm·canonical·접근자, `ExecutionJudgmentRequested`·`JudgmentRequestEffect`, `ExecutionRecord.requests`·`round`, `evolve` arm, `open_request`, `ExecutionState::Halted`·`operating_state`, `progress_allowed`, `decide_state_judgment` 두 규칙, `RequestJudgments`·`judgment_request`·`decide_request_judgments`, `ExecutionError::{Halted, HaltedNeedsJudgment}`·Display
- `crates/domain/tests/execution_freeze.rs`(새), `crates/domain/tests/execution_golden.rs`(5.3, 테스트 1개 추가) + `golden/execution_judgment_requested.canonical.hex`(새 1개)
- `crates/application/src/services/reconsideration.rs`(5.8) -- `react`의 실행 반응·expected Vec
- `crates/application/src/services/workbench.rs` -- 반응 블록의 expected 반영(`extend`, 5.8 구현이 단일 값일 때만)
- `crates/application/src/services/execution.rs`(5.3) -- 등록 중 요청, `ExecutionView.request`·`JudgmentRequestView`, `allowed_judgments`, wire 사상, 오류 사상
- `crates/application/src/services/impact.rs`(5.7) -- `ImpactExecutionWire.judgment_request`
- `crates/application/src/services/attention/{items.rs, mod.rs}` -- `execution_request_items`, 호출 추가
- `crates/application/src/lib.rs` -- re-export(`ExecutionJudgmentRequested`, `JudgmentRequestEffect`, `JudgmentRequestView`)
- `crates/application/src/testkit/conformance/persistence.rs` -- 새 시나리오 `execution_freeze`(`decision_reconsideration` 뒤)
- `crates/adapters/src/{event_wire.rs, ledger_codec.rs}` -- nested serde라 변경 없음 예상(확인), `legacy_identity.rs` 점검만; `crates/adapters/tests/event_wire.rs` -- 새 arm round-trip·payload 키
- `crates/wire/src/execution.rs`(5.3), `crates/wire/src/impact.rs`(5.7), `crates/wire/tests/envelope_round_trip.rs` -- enum 값·새 struct·생략 키
- `crates/web/src/execution.rs`(5.3) -- 상태·요청 줄, 폼 숨김, 렌더 테스트; `crates/web/src/impact.rs`(5.7) -- 요청 줄; `crates/web/src/attention.rs` -- `ATTENTION_KINDS`
- 테스트 -- `crates/application/tests/execution_freeze.rs`(새), 영향 갱신 `crates/application/tests/{execution*.rs, impact_review.rs, reconsideration.rs, attention.rs, notifications.rs}`, `crates/server/tests/execution_freeze_access.rs`(새), `crates/server/src/sse/tests.rs`
- `e2e/execution-freeze.spec.ts`(새), `e2e/support.ts`(helper), `e2e/playwright.config.ts` testMatch(`existing`), 영향받는 기존 spec(`impact-review.spec.ts` 등, 아래), `README.md`

## Tasks & Acceptance

**Execution:**

- [ ] domain -- 위 확장 전부; 결정 표 테스트(`crates/domain/tests/execution_freeze.rs`): `decide_request_judgments`(연결·미완료만, 번호 순, 효과 3종 가역성 매핑, 완료·다른 버전·빈 상태 제외, round = 현재 회차), `evolve`(요청 뒤 `round()` +1·`version` +1, 완료 실행·회차 불일치·모르는 실행 → `OutOfOrder`), `open_request`(요청 뒤 성립이 닫음, 성립 뒤 새 요청이 다시 엶), `operating_state`(Halted, `JudgmentNeeded`는 상태 불변, Stop 성립 뒤 Halted 요청 → Halted, Halted 뒤 Stop 성립 → Stopped, Resume 성립 → Resumed), `progress_allowed` Halted, `decide_state_judgment`(Halted에서 Maintain/Restrict → `HaltedNeedsJudgment`, Resume 허용, 회차 1 표명이 요청 뒤 회차에 불산입, 요청 뒤 전원 같은 판단만 `Held`), 등록 직후 요청(round 1); golden 1개(`Halted`)와 `JudgmentNeeded` 바이트가 다름을 단정, 기존 golden 무변경
- [ ] application·persistence -- `react` 반응, 등록 중 요청, 읽기·S-09·attention, re-export; conformance `execution_freeze`(owner·`second_principal`, PG 계정 FK: 사안·구성원·관련 2명·Topic members 자료 M·결정·두 Agree·`DecisionOfficialized`를 raw batch → `register_execution` ×4(Irreversible·Unclassified·Reversible·Irreversible) → 4번 진행·완료 → `handle_workbench` M 개정 → 공식 stream [Officialized, Opened], 실행 stream 끝 3개 = 요청(1·2 Halted, 3 JudgmentNeeded, 4 없음)·`causation_id` = 원천 id·같은 batch, batch에 실행 stream expected → 1번 진행 `Halted` 거부 → 3번 진행 성공 → 1번 두 판단자 Resume(두 번째 batch `Held`) → 1번 진행 성공 → 같은 원인 command replay(이벤트 수 불변) → s1 고정 wrapping reader로 원인 판단 뒤 3번 진행 commit → 원인 `Conflict`·이벤트 0 → `fail_next_commit_at` 각 단계 rollback(요청·열림·원천 모두 0); transcript `execution_freeze: opened_with_requests halted_refused reversible_continues completed_untouched resumed replay race_conflict rollback`이 세 backend 같음)
- [ ] tests(application `execution_freeze.rs`, memory) -- I/O 표 전 행; batch 고정(열림 batch 이벤트 순서·expected = 기존 + 공식 + 실행 stream, `topic_guard` 기존값, 실행 0개여도 실행 stream expected 0; `opened == None`이면 실행 stream 없음; 진행·판단 batch는 5.3 그대로); 원인 6종 각각 요청; "공식 기록이 있는 열림 batch는 그 공식 버전의 미완료 실행마다 요청을 담는다"를 memory 저장소 전체 이벤트로 검사하는 helper를 각 테스트 끝에 적용(5.8 helper 옆); 동시성(`hold_next_commit_at`: 원인 vs 진행·등록·표명·다른 실행 쓰기, 진행 vs 열림, 등록 vs 열림); 해제 규칙(닫힘 2종 뒤 `Halted` 유지, 새 재논의의 재요청, 추가 원인 요청 0); 등록 중 요청; 읽기(`request` 4문구 조합 값·`reconsideration_open`, 완료면 `None`, `allowed_judgments` Halted = Stop·Resume, UUID 문자열 없음); attention(판단자 두 명 항목·비관련·비판단자 담당 없음·표명 뒤 사라짐·성립 뒤 없음·완료 뒤 없음·S-09 링크 anchor, 기존 항목 불변); `notifications.rs`(열림 batch → 구성원 `execution`·`agreement`·`topic`, 제거된 사람 없음); 기존 `impact_review.rs`·`reconsideration.rs`·`execution*.rs` 테스트 중 공식 뒤 원인과 실행이 함께 있는 것의 기대 상태를 이 엔트리 규칙으로 갱신(Change Log)
- [ ] adapters·server -- `event_wire.rs` 새 arm round-trip·payload 키(위 canonical 순서와 같은 집합); `sse/tests.rs` `execution_freeze_replays_to_current_members_only`(열림 batch → 구성원 둘 `execution` 포함, 한 명 제거 뒤 replay에 없음, 다른 topic sentinel); `execution_freeze_access.rs`(관련 A=소유자·관련 B·비관련 C·비구성원 D, 실행 2개(비가역·가역)와 열림: 미인증 `not found`; D 읽기 == 무작위 사안 응답; A·B·C 실행 읽기 JSON이 `read_at_micros`·5.3 보는 사람 플래그 외 같음, `judgment_request` 키 집합 고정, 가역 실행 `effect == "judgment_needed"`; C의 Halted 진행 거부 문구는 권한 문구(5.3 `NotRecorder`)이고 B는 Halted 문구; attention 항목이 A·B에만, C·D 없음; UUID 정규식 결과 ⊆ {topic id})
- [ ] wire·web -- enum 값·`ExecutionJudgmentRequestWire`·생략 필드; `Executions` 상태·요청 줄 4종·`data-judgment-request`·Halted 폼 숨김·radio, S-09 요청 줄, `ATTENTION_KINDS`; 렌더 테스트: Halted·요청 4종·완료면 요청 줄 없음·요청 없는 실행은 5.3 렌더 그대로, `article` 없음, status/alert 기본 부재, 상태·요청 줄에 `Agree`·`Consensus`·`Official content`·`Officialized` 없음(`official version {v}`만)
- [ ] e2e·README -- 아래 Verification spec 3개, 영향받는 기존 spec 갱신(먼저 `e2e/`에서 `registerExecution` 뒤 공식 사안에 원인 CLI를 쓰는 spec을 grep; 예상 `impact-review.spec.ts` 시나리오 1(비가역 실행 → `halted`·요청 줄)·3(가역 실행 → 요청 줄); 행동·fence는 그대로 두고 상태·문구 단정만 이 엔트리 것으로, Change Log에 파일·시나리오별 기록), `e2e/support.ts` helper(`executionRequest(page, n)` = `#execution-{n}-request`, `haltedReplay` 같은 중복 helper는 만들지 않고 5.3 `executionsRead`·`replay` 재사용), config 등록, README(S-02 실행 문단에 정지·판단 필요·해제 규칙, S-09 문단, spec 수·목록)

**Acceptance Criteria:**

- Given 공식 버전 1에 비가역·미분류·가역·완료 실행이 연결된 사안, when 원인 있는 변경으로 재논의 1이 열리면, then 같은 commit에서 비가역·미분류 실행은 `Halted pending judgment`이고 진행·완료가 거부되며, 가역 실행은 상태가 그대로인 채 `Judgment needed`로 진행할 수 있고, 완료된 실행·다른 공식 버전의 실행·다른 사안의 실행은 그대로이며, 소유자와 관련 구성원(판단자)에게만 판단 요청 attention 항목이 간다.
- Given 정지된 실행, when 판단자 한 명만 표명하거나 판단이 엇갈리거나 재논의가 "변경 없음"·재공식화로 닫히면, then 정지가 유지되고, 요청 뒤 회차에서 전원이 같은 `Resume`을 표명한 commit에서만 `Resumed`가 되어 진행이 기록된다(전원 `Stop`이면 `Stopped`).
- Given 재논의 전의 판단 표명, when 재논의가 열리면, then 그 표명은 새 회차에서 세지 않는다.
- Given 열린 재논의, when 그 공식 버전에 비가역 실행을 등록하면, then 같은 commit에서 정지(판단 대기)로 등록된다.
- Given memory·PG·Turso, when conformance를 돌리면, then `execution_freeze`가 같은 transcript다.
- Given 기존 golden·ledger 바이트, when 테스트를 돌리면, then 그대로이고 새 golden 1개만 더해지며, 요청이 없는 실행의 wire 키·화면은 5.3 그대로이고 기존 e2e(`execution-records`·`reconsideration`·`officialization`·`consensus`·`attention-list`·`live-updates`)가 단정 변경 없이, 공식 뒤 원인과 실행이 함께 있는 spec(`impact-review` 등)은 이 엔트리의 상태·문구로 갱신되어 통과한다.
- Given PG·Turso compose, when 등록된 e2e 전체를 돌리면, then 모두 통과한다(5.8 반영 뒤 수 +1 spec·+3 test).

## Implementation Notes

- 2026-11-03 구현은 승인된 14개 기본값을 기준으로 한다. `<intent-contract>`, `status: in-progress`, 기준 revision은 그대로 보존한다.
- 5.8의 실제 `ReconsiderationReaction.expected`는 이미 `Vec<ExpectedStreamVersion>`이고, `react(ReconsiderationReactionInput)` 호출부는 반환된 expected·events 전부를 합치고 있다. 따라서 호출부를 바꾸지 않고 `react` 안에서 열림 이벤트 뒤에 번호순 실행 요청과 실행 stream expected를 붙인다. 실행이 없어도 expected를 선언하며, 열리지 않으면 실행 stream을 선언하지 않는다. 5.10의 두 번째 호출자 계약도 그대로 유지한다.
- 등록 시에는 같은 snapshot의 재논의를 접어 등록한 공식 버전과 열린 재논의가 일치할 때 `Registered`와 첫 회차 요청을 한 batch로 기록한다. 기존 digest·번호·`held: None`을 유지하며 receipt의 `version`은 실제 기록 후 실행 버전(요청이 붙으면 2)이다.
- 실행 읽기와 S-09의 요청 사상은 기존 snapshot 안의 이벤트 시각과 재논의 상태를 사용한다. 추가 port 읽기·snapshot·원인 batch 읽기는 없다. attention은 같은 `s0`에서 필요한 판단자와 현재 회차 미표명을 판정하며, 기존 재논의 항목과 한 번 접은 재논의 상태를 공유한다.
- 요청은 `open_request`로 판단하며 완료된 실행에는 wire 요청·attention을 내보내지 않는다. 판단 종류 제한은 실제 5.3의 domain `allowed_judgments`를 확장하여 웹에 그대로 전달한다. 기존 `DomainEvent::Execution` 경계의 ledger·projection·memory·notification·SSE 사상은 nested 이벤트와 topic 접근자를 이미 사용하므로 새 event family·migration이 필요하지 않다.
- 결정 14의 승인 근거로 [deferred-work](../deferred-work.md)에 실행 가역성 재분류·분류 이견의 공동 판단을 추가했다.
- 웹의 기존 안정적인 진행·판단 controller는 폼이 사라지거나 live 갱신·Reload가 일어나도 확인되지 않은 요청을 소유한다. 새 브라우저 시나리오 2는 최종 Resume 응답을 유실시킨 뒤 같은 본문 재전송·멱등 receipt·버전 불변을 검증한다. `settledTopicText`는 이미 Executions 제목과 `Loading executions…` 소멸을 기다리므로 새 페이지 절·추가 load가 없는 이 구현에서는 기존 대기를 그대로 재사용한다.
- 최종 검증 로그 루트는 `/tmp/ideapot-freeze-59-6atpw92x/`이며 `commands.json`에 실제 명령·exit code·소요 초·전체 로그 경로를 기록했다. Cargo 환경은 상속된 `/mnt/build/cargo-magicpot`·sccache를 사용하고 `RUST_LOG`를 해제했다. 이미 알려진 repo `target/`은 담당자가 사용자 승인으로 제거했으며, 이후 모든 검증에서 재생성되지 않았다.

| 최종 실행 | 결과 | 전체 소요 |
|---|---|---|
| `cargo check --workspace --all-targets --features ideapot-adapters/pg,ideapot-adapters/turso` | exit 0 | 24.50초 |
| `cargo test -p ideapot-domain` / `-p ideapot-wire` / `-p ideapot-application` | 각각 376 / 95 / 665 통과, 실패·무시 0 | 4.85 / 4.06 / 19.01초 |
| `cargo test -p ideapot-adapters --test event_wire` | 15 통과 | 9.94초 |
| `cargo test -p ideapot-web --features server` | 렌더·controller 포함 223 통과 | 26.72초 |
| server `--features test-kit --test execution_freeze_access --test execution_access --test impact_review_access --test reconsideration_access --test attention_access` / `--lib sse::tests` | 5 / 26 통과 | 21.10 / 7.31초 |
| PG `--features pg --test pg_persistence_conformance -- --ignored` / Turso `--features turso --test turso_persistence_conformance` | 1 / 7 통과; memory와 같은 `execution_freeze` 공용 시나리오 실행 | 120.99 / 76.34초 |
| `cargo fmt --all && cargo fmt --check` | exit 0 | 2.25초 |
| workspace clippy `--all-targets --features ideapot-adapters/pg,ideapot-adapters/turso -- -D warnings` / web wasm clippy `--features web --target wasm32-unknown-unknown -- -D warnings` | 둘 다 exit 0 | 최종 1.95 / 9.39초 |

- PG compose 이미지를 한 번 빌드했다(394.76초). 그 이미지로 새 `execution-freeze`와 지정된 기존 11개 spec을 **각기 별도 invocation**으로 실행해 총 31개 테스트가 통과했다. 새 spec 3개 브라우저 실행은 38.5초(전체 invocation 41.74초)이며, 기존 spec 결과는 `execution-records` 3, `reconsideration` 3, `impact-review` 3, `officialization` 3, `premise-links` 3, `attention-list` 3, `consensus` 3, `topic-workbench` 1, `private-revision` 1, `invariant-impact` 1, `ai-stale` 4다. 각 로그에 Playwright 실행 시간과 compose/npm 준비가 포함된 전체 시간을 분리 기록했다. 전후 `docker compose --profile e2e down -v`도 exit 0이다.
- 최초 검증에서 드러난 테스트 전제 오류를 수정했다: 기존 conformance의 빈 실행 stream expected, 판단 요청 key의 사용자 간 안정성, SSE fixture의 stream별 버전 순번, 기존 server S-09의 새 요청 키·상태 단정이다. 새 e2e 시나리오 1은 진행 직후 완료를 바로 제출하던 경합을 실제 `Progress: In progress` 렌더 대기로 고친 뒤 3개 모두 통과했다. 제품 오류를 숨기는 fallback·재시도는 추가하지 않았다.
- 기존 golden `.hex` 변경은 없고 새 요청 golden 하나만 추가했다. 새 의존성은 없으며 전체 97개/stack compose와 Turso compose 브라우저 실행·license deny/NOTICE 게이트는 이번 지정 검증 범위에서 실행하지 않았다.



## Plan Change Log

- 2026-11-03: 5.8 이후 코드를 대조해 expected Vec 전환·호출부 수정이 이미 완료되어 있음을 확인했다. 해당 계획 작업은 중복 변경하지 않았다.
- 2026-11-03: 열린 재논의 중 등록의 receipt는 모양·멱등 identity를 유지하되, 문서화된 “commit 후 실행 버전” 계약에 맞추어 두 이벤트를 기록할 때 `version: 2`를 반환한다. 고정값 1을 유지하면 즉시 낡은 버전을 돌려주는 결함이 되므로 이 의미로 보수적으로 해석했다.
- 2026-11-03: `e2e/impact-review.spec.ts` 시나리오 1의 비가역 실행 단정을 `halted`·전체 요청 값·S-09 정지 요청 줄로 갱신했다. 시나리오 3의 가역 실행에는 `judgment_needed`와 요청 줄을 추가하고, 겹치는 원인의 행은 재논의 1의 최초 요청을 그대로 유지하는지 단정한다. 행동·fence는 유지하고 `expectShape`에 선택적 요청 키 집합 검사만 추가했다.
- 2026-11-03: 기존 application 테스트는 5.9로 달라진 사실만 갱신했다. `execution.rs`의 원인 뒤 낡은 판단은 Conflict·새 버전 판단 성공으로, `reconsideration.rs`의 열림은 빈 실행 stream expected 0·열린 중 등록은 두 이벤트로, `impact_review.rs`는 비가역 Halted·가역 판단 필요·완료 요청 없음으로 바꿨다. 공용 `decision_reconsideration` conformance의 첫 열림·재열림 expected에도 빈 실행 stream 0을 추가했다. `notifications.rs`에는 현재 구성원에게 topic·agreement·execution을 보내는 회귀를 추가했다.
- 2026-11-03: `crates/server/tests/impact_review_access.rs`의 공식화 뒤 비가역 실행 행에는 계획대로 요청이 생기므로, 해당 키 집합에 `judgment_request`를 추가하고 여섯 요청 키·Halted·재논의 번호·공식 버전·Topic 버전을 명시적으로 단정했다. 요청이 없는 행의 생략 계약은 wire 테스트로 유지한다.


## Review Triage Log

## Design Notes

- **핵심 설계 질문 — 정지를 어디에 두나(결정 1):** (a) `react`가 열림 batch에 실행 stream 요청 이벤트를 붙인다 vs (b) 이벤트 없이 "열린 재논의가 있으면 그 공식 버전의 비가역 실행은 정지"를 읽기·명령 때 공식 stream 상태로 계산한다.
  - 원자성: 둘 다 열림과 원자적이다((a)는 같은 batch, (b)는 열림 이벤트 자체가 근거).
  - 거부 지점의 직렬화: (a)는 정지 사실이 실행 stream에 있어 5.3 진행·완료·판단 명령이 이미 선언하는 실행 stream expected만으로 열림과 직렬화된다(진행 s1 → 열림 commit → 진행은 실행 stream 불일치로 `Conflict` → 재시도에서 `Halted`). (b)는 모든 진행·완료·판단 명령이 공식 stream을 새로 선언해야 하므로 공식화·"변경 없음" 확인·다른 재논의 반응과 무관한 진행 기록이 경합한다.
  - 원인 batch 비용: (a)는 **열림이 일어나는 batch에만** 실행 stream expected 1개와 영향 실행 수만큼 이벤트를 더한다(재논의 하나에 한 번). 그 창(수 ms)에 같은 사안의 실행 쓰기가 끼면 원인 명령이 재시도 가능한 `Conflict`를 받는다. Topic members `MaterialRevised`는 `topic_guard: None`이라 이 선언이 실제로 경합을 잡는 유일한 수단이고, guard가 있는 원인(정정·불변 조건·철회·접근 상실)은 이미 사안 귀속 stream 전체로 막혀 추가 경합이 없다. (b)는 원인 batch가 그대로다.
  - 5.3 계약: 5.3은 "5.9는 정지(판단 대기) 이벤트로 회차를 닫아 재논의 전의 표명을 무효로 만들고", "`round()`에 5.9의 정지 이벤트를 더한다", "재논의 batch에서 실행 stream 버전 하나로 판단 snapshot 이후의 모든 실행 변화를 잡는다"를 정했다. (b)는 회차 경계를 다른 stream의 ledger 위치로 계산해야 해 표명 이벤트의 `round` 필드와 어긋난다(같은 `round` 번호의 표명이 정지 전후에 섞인다).
  - 해제 의미: "재논의가 닫혀도 공동 판단 전까지 정지"를 (b)로 하려면 "요청 이후 성립이 없음"을 다른 stream 위치와 비교해야 하고, 등록 시점과 열림 시점의 선후도 계산해야 한다. (a)는 실행 record 안의 회차 비교 하나다.
  - AD-3·AD-6·엔트리 문구: AD-3은 "영향받는 소유 모듈이 그 사실을 소비해 자기 명령·이벤트로 반응한다", 교차 모듈 반응 표는 execution이 "판단 요청과 정지"를 발행한다고 정한다. 엔트리는 "같은 batch에서 소비해 … '정지(판단 대기)'로, … '판단 필요'로 **기록**"이다. 5.8 결정 1(열림을 저장)과 같은 이유로 판정을 한 번 기록해 모두가 같은 기록을 본다.
  - PG advisory lock: 둘 다 추가 snapshot 0(`fold_executions`는 원인 명령이 이미 읽은 s1 위의 순수 fold). (b)는 진행 명령마다 공식 stream fold가 늘 뿐이다.
  - 결론: (a). 대가(열림 batch의 실행 stream 경합)는 재논의당 한 번의 짧은 창이다.
- **이벤트 모양(결정 2):** 실행마다 한 이벤트다. 5.3 `ExecutionEvent::execution_id()` 접근자·`ExecutionRecord.version`(실행별 낙관적 버전)·`evolve`가 실행 단위라 사안 수준 이벤트 하나("번호 목록")는 그 계약을 깨거나 특수 처리를 요구한다. 정지와 판단 필요를 두 이벤트 유형으로 나누지 않고 `effect` 하나로 둔다: 둘 다 "판단 요청"이고 회차를 닫는 같은 사실이며, golden·exhaustive arm이 하나로 끝난다.
- **guard·expected 분석(AD-2 부록, 4.9·5.1·5.3·5.8 교훈):** 사안 전체 guard를 더하지 않는다. 열림 batch가 실행 stream을 "영향 실행이 0개여도" 선언하는 이유: 원인 s1에 연결 실행이 없고 판단과 commit 사이에 등록이 commit되면 등록은 사안·공식 stream을 쓰지 않으므로 원인 batch의 기존 expected로는 잡히지 않아 새 실행이 요청 없이 남는다. 실행 stream을 s1 버전으로 선언하면 이 경합은 `Conflict` → 재시도에서 요청으로 끝난다. 반대 방향(등록 s1 → 열림 commit → 등록)은 5.3 등록이 공식 stream(`official.version`)을 선언하므로 `Conflict` → 재시도에서 열린 재논의를 보고 등록+요청이 된다. 진행·완료·판단의 경합은 실행 stream으로 잡힌다. 남는 경합은 모두 재시도 가능한 `Conflict`(내용·주체 비노출)다.
- **해제 규칙(결정 4):** 사용자 결정 "정지는 재논의가 열릴 때 시작하고, 재개에도 같은 공동 판단"과 엔트리 "공동 판단이 성립하기 전에는 … 거부", OQ-2 "UI가 자동 유지·재개를 승인하지 않음"을 따라 재논의가 닫혀도 정지는 그대로다. 재논의 닫힘은 공식 내용에 대한 결론이지 실행에 대한 판단이 아니다(AD-6: 서로 추론하지 않는 상태 유형). 닫힘 뒤에도 화면 요청 줄이 "The reconsideration is closed, but …"로 다음 행동을 말한다.
- **정지에서 가능한 판단(결정 5):** `Halted`는 5.3 `Stopped`와 같이 `Stop`·`Resume`만 받는다. 엔트리 "재개는 정지 판단과 같은 공동 판단"을 그대로 읽은 것이며, `Resume`은 위험·조건이 필수라(5.3) "조건을 붙인 재개"가 제한 유지의 역할을 한다. 재개 뒤 회차에서 `Restrict`를 공동으로 판단할 수 있다(5.3 규칙). `Held(Stop)`은 "팀이 정지를 판단함"(`Stopped`)으로 정지(판단 대기)와 구별된다.
- **회차를 닫는 이유(결정 7):** 재논의 전의 표명은 바뀌기 전 맥락의 판단이다. 요청이 회차를 닫아 그 표명을 세지 않으므로, 재논의 직전 반쯤 모인 `Maintain`이 재논의 뒤 한 사람의 추가 표명으로 성립하는 경로가 없다. 가역 실행도 같다(판단 필요는 새 판단을 요구한다). 요청 이벤트가 실행 `version`을 올려 열림 전 화면의 표명·진행은 `Conflict`로 다시 읽기를 강제한다.
- **가역 실행(결정 6):** CAP-24 "되돌릴 수 있는 실행도 위험과 유지 조건을 명시해 판단"·EXPERIENCE "가역 실행도 공동 판단·위험·유지/재검토 조건을 기록해야 유지로 표시"를 따라 판단 필요를 기록하고 상태(예: `Maintained`)와 진행은 그대로 둔다. 판단 줄은 5.3대로 새 회차의 대기를 보인다.
- **재논의 중 등록(결정 8):** 거부하면 팀이 하고 있는 일을 기록하지 못하고, 그냥 허용하면 열린 재논의의 공식 버전에 연결된 비가역 실행이 정지 없이 진행된다. 등록 batch에 요청을 붙이면 "열린 재논의 공식 버전의 미완료 실행에는 열린 요청이 있다"는 불변식이 유지되고 코드 경로는 같은 `judgment_request` 하나다.
- **누가 무엇을 보나(존재·개수·타이밍 oracle 점검):** 요청·정지는 실행 상태라 5.3 가시성 그대로 현재 구성원 전원이 같은 내용을 본다. 재논의 번호·공식 버전·열림 시각은 5.8이 이미 모든 구성원에게 보이는 사실이다. attention 항목은 판단자에게만 가지만 정지 자체가 모두에게 보이므로 항목 유무가 새 사실을 드러내지 않는다. 요청 이벤트는 사람 id를 담지 않는다. 비구성원은 5.3·5.7 경로 그대로 `not found`.
- **attention 분류(결정 10):** `ChangesAffectingMe`다. 항목은 전달 설정과 무관하게 목록에 항상 있고 설정은 즉시 알림 여부만 바꾼다(`mod.rs` `announce`); 정지 자체는 서버 거부로 강제되므로 알림 설정이 안전을 바꾸지 않는다. "Dissent and conditional premises" 제목 아래 두면 이견·전제가 아닌 것을 그 이름으로 부르게 된다. 표명하면 사라지는 이유: 그 사람의 행동이 끝났고, 남은 대기는 실행 절의 판단 줄이 보인다.
- **exhaustive-match·새 arm 체크리스트(`ExecutionEvent::JudgmentRequested`):** domain canonical arm + golden **새 파일 1개만**(기존 hex 재생성 금지, `regen_or_assert`는 새 파일에만); `ExecutionEvent` 접근자·`evolve`·5.3 application fold·view·5.7 S-09 수집·attention의 `ExecutionEvent` match(특히 `_ =>` fallback — `grep -n "ExecutionEvent::" crates/`로 전부 확인, 컴파일러가 잡지 않는 곳에서 요청을 놓치면 회차가 어긋남); `DomainEvent::Execution(_)` 단위의 `workbench_topic_of`·memory `belongs`·PG/Turso projection no-op·`notification_topic`·`notification_decision`·SSE 매핑은 접근자 경유라 무변경(확인); `event_wire.rs`·`ledger_codec.rs` nested serde 무변경(확인, round-trip 테스트 추가); `legacy_identity.rs` 점검만; conformance `execution_freeze`; wire `ExecutionStateWire::Halted`의 web·5.7 match arm. struct literal(`ExecutionWire`·`ImpactExecutionWire`·`ExecutionRecord`·`ExecutionView`)은 `cargo check --workspace --all-targets --features ideapot-adapters/pg,ideapot-adapters/turso`로 찾는다.
- **e2e 주의(이전 리뷰 교훈):** 문구는 컴포넌트와 1:1 대조, 버튼은 `exact` 접근 이름. 폼은 닫힌 `<details>`라 `form(executionItem(page, n), "State judgment")`. CLI 원인 뒤에는 각 패널 `expectTopicVersionOf`를 기다리고, 정지 단정은 `executionsRead`(accept: 해당 실행 `state == "halted"`) 응답 뒤에 한다. attention은 `attentionRead`로 settled 읽기를 기다린다. "없음" 단정(요청 줄·attention 항목·진행 disclosure)은 같은 화면 양성 대조 뒤. 거부 확인은 잡아 둔 5.3 진행 요청 본문의 `version`을 최신 읽기 값으로, `command_id`를 새 값으로 바꾼 `replay`로 한다(폼이 숨으므로). `article` 금지, 응답 처리기 `response.json().catch(() => null)`, 모든 page `page.setDefaultTimeout(15_000)`. 누출 검사는 자기 입력을 찾지 않는다.
- **프라이버시 리뷰 체크리스트:** (1) 요청 이벤트·`ExecutionJudgmentRequestWire`·DOM·attention·SSE에 topic id 외 UUID가 없는가 (2) 요청·정지가 현재 구성원 전원에게 같은 내용인가(보는 사람 플래그 외 JSON 동일) (3) attention이 판단자에게만, 내용 없는 고정 문장·번호로만 가는가, key가 digest인가 (4) 비구성원·없는 사안이 같은 `not found`인가 (5) 사람 판정·권한 판정·replay 순서가 5.3 그대로인가 (6) 알림이 현재 구성원에게만, replay 때 재판정되는가 (7) `Conflict` 문구가 원인 주체·종류를 말하지 않는가 (8) 실행·요청이 AI 입력·`EvidenceUsed`·S-04에 없는가 (9) S-08·공식 뷰에 실행 문구가 없는가 (10) e2e 누출 검사가 자기 입력을 찾지 않는가.
- **성능(PG advisory lock: projection 읽기마다 전역 lock):** 원인 명령 = 기존 snapshot 1회 + 순수 fold 2개(재논의·실행) + 열림일 때만 expected 1개·이벤트 N개(읽기 증가 0). 등록 = 5.3 그대로 snapshot 1회(+ 순수 fold). 진행·판단 = 5.3 그대로. 실행 읽기·S-09 = 추가 snapshot 0(같은 s1의 `fold_reconsiderations`). attention = 추가 snapshot·본문 0(s0 fold). 페이지 첫 로드 요청 수 +0. 유일한 새 재읽기 원인은 `ATTENTION_KINDS`의 `Execution`(실행 이벤트 1건 → 열린 attention 화면마다 300 ms 묶음 1회); 실행 쓰기는 사람 명령이라 드물다.
- **다른 엔트리와의 계약:** 5.3 — 위 이름 그대로; `round()`·`operating_state`·`progress_allowed`·`decide_state_judgment`·`register_execution`을 확장하고 5.3 문구·digest·batch는 그대로. 5.7 — `ImpactExecutionWire`에 생략 가능 필드 하나, 실행 li 줄 하나; 5.3 enum의 `Halted`가 S-09 사상을 강제. 5.8 — `react`의 `expected`를 Vec으로, `opened`를 같은 함수에서 소비(호출부는 extend 한 줄만); 5.8 열림·닫힘 규칙·문구 불변; `ReconsiderationRecords`에 실행 문구 없음. 5.10 — 수용 batch(원인 `ChangeCauseKind::ParticipationScopeAccepted`, `TopicMemberRelated` 뒤 원인 있는 `TopicContextAdvanced`, `react` 입력 `topic_version` = s1+2)가 `react`를 부르고 반환된 expected 전부를 extend·이벤트 전부를 자기 이벤트 뒤에 붙이므로 같은 반응을 받는다(요청 `topic_version` = s1+2); 새 관련 구성원은 `required_judges`로 판단자가 된다(추가 처리 없음, 2026-11-02 Plan510Scope와 합의). 5.12 — KF-3 "비가역 실행 정지·공동 판단"을 아래 helper·문구로 잇는다. epic 7 — 요청·정지는 산출물 입력이 아니다.
- **이 엔트리에 없는 것:** 가역성 재분류·분류 이견 기록(결정 14), 실행별 영향 범위 지정, 판단 요청의 개별 알림 채널(이메일 등), 정지 해제 기한·자동 해제, 실행 편집·삭제, 과거 공식 버전 실행의 재연결, 재논의 원인별 실행 영향 판정(사안 전체 기준, 5.8 결정 2), CLI 판단 명령, 실행의 AI 맥락 조립, 5.9 이전 ledger의 소급 정지.
- **남는 위험:** 재논의가 사안 전체 기준이라(5.8 T) 결정과 무관한 Topic members 자료 개정도 연결된 비가역 실행을 모두 멈춘다(의도된 보수성; 공동 `Resume`이 해제 길). 정지는 재논의가 닫혀도 공동 판단 전까지 남아 판단자가 많으면 해제가 늦다(5.3 결정 6). 열림 batch의 실행 stream 경합이 원인 명령에 재시도 가능한 `Conflict`를 만든다. 과거 공식 버전에 연결된 진행 중 실행은 새 공식 버전의 재논의로 멈추지 않는다(결정 3). 소유자가 구성원이 아니면 어떤 해제도 성립하지 않는다(5.3 `OwnerNotMember`).

## Verification

**Commands:** (`set -o pipefail`, run-owned 로그, `unset RUST_LOG`, `RUST_BACKTRACE=1`, 컨테이너에서 물려받은 `CARGO_TARGET_DIR`·`RUSTC_WRAPPER`·`SCCACHE_DIR`, cargo는 한 번에 하나)
- `cargo check --workspace --all-targets --features ideapot-adapters/pg,ideapot-adapters/turso` -- expected: exit 0(match·literal 누락 없음)
- `cargo fmt --check`; `cargo clippy --workspace --all-targets --features ideapot-adapters/pg,ideapot-adapters/turso -- -D warnings` -- expected: exit 0, 새 `#[allow(clippy::...)]` 0건
- `cargo test -p ideapot-domain`, `-p ideapot-wire`, `-p ideapot-application`, `-p ideapot-adapters --test event_wire`, `-p ideapot-web --features server`, `-p ideapot-server --features test-kit --test execution_freeze_access --test execution_access --test impact_review_access --test reconsideration_access` + SSE 테스트 -- expected: exit 0(기존 golden 무변경, 새 golden 1개 통과)
- PG conformance(`DATABASE_URL=… cargo test -p ideapot-adapters --features pg --test pg_persistence_conformance -- --ignored`)·Turso conformance -- expected: exit 0(`execution_freeze` 세 backend 같은 transcript, `execution_records`·`decision_reconsideration` 그대로)
- `cargo clippy -p ideapot-web --features web --target wasm32-unknown-unknown -- -D warnings` -- expected: exit 0
- RustFS가 있는 PG·Turso compose e2e -- expected: 등록된 전체 통과. 수는 조건부다: 5.8이 끝난 수에 새 spec 1개·test 3개(5.3–5.8이 각 +1 spec·+3 test로 끝나 5.8 뒤 37 spec·`existing` 36·stack당 94 test이면 38 spec·`existing` 37·stack당 97 test). README의 spec 수·`existing` 수·목록을 실제 수에 맞춘다. 새 `e2e/execution-freeze.spec.ts`(계정 `tracer_owner` 사안 소유자·관련, `tracer_observer` 관련, `tracer_consultant` 구성원·비관련; `TRACER_CONSULTANT_PASSWORD` 필요; 각 시나리오 자체 사안·`test.setTimeout(240_000)`; 공식 v1까지 5.3 `officialTopic`, 실행은 5.3 `registerExecution`·`recordProgress`·`stateJudgment`·`executionsRead`·`executionItem`, 원인은 5.8 spec의 CLI 자료 개정·접근 상실 방식, 확인은 5.8 `confirmNoChange`, S-09는 5.7 `openImpactReview`·`impactChange` — 실제 이름이 다르면 그 이름):
  1. 열림과 같은 commit의 정지·판단 필요·무관 실행: 사안 A `officialTopic` → 관찰자 등록 E1 `Irreversible`(담당 `tracer_observer`)·E2 `Unclassified`(담당 `tracer_owner`)·E3 `Reversible`(담당 `tracer_observer`)·E4 `Irreversible` → E4 진행·완료(`Progress: Completed`) → 관찰자 E1 `Record progress` 1건(요청 본문 잡아 둠) → 사안 B `officialTopic` + B의 E1 `Irreversible` → 컨설턴트 SSE probe → CLI A `ReviseMaterial` → 세 화면 `expectTopicVersionOf`·`executionsRead`(E1 `halted`) → 세 화면: `#execution-1` `data-execution-state="halted"`·`data-judgment-request="halted"`, `#execution-1-state` `Execution state: Halted pending judgment. Progress and completion are refused until every required judge states the same judgment: Stop or Resume.`, `#execution-1-request` `Judgment requested at Topic v{t}: official version 1 is under reconsideration (reconsideration 1). This execution is treated as irreversible, so it is halted until every required judge states the same judgment.`; E2 같은 상태(가역성 `Unclassified — treated as irreversible`); E3 `data-execution-state="not_judged"`·`data-judgment-request="judgment_needed"`·`Judgment needed since Topic v{t}: …`; E4 `Progress: Completed`이고 `data-judgment-request` 없음·`#execution-4-request` 0(양성: `#execution-4` 보임); 판단자 li 둘 다 `— not stated in this round`; 소유자 E1 `State judgment` radio = `Stop`·`Resume`만, E3 radio에 `Maintain` 있음; E1·E2 li에 `Record progress` disclosure 0, E3에는 있음 → 읽기 JSON: E1 `judgment_request` 키 정확히 `effect, official_version, reconsideration, reconsideration_open, requested_at_micros, topic_version`, 값 `halted`·1·1·true·{t}, E3 `judgment_needed`, E4 키 `judgment_request` 없음, 응답 UUID 정규식 0 → 잡아 둔 E1 진행 본문을 최신 `version`·새 `command_id`로 관찰자 page `replay` → 실패 텍스트 `This execution is halted pending a joint judgment. Progress and completion are recorded again only after every required judge states Resume.` → 관찰자 E3 `Record progress` → `Progress recorded.` → `attentionRead`(사안 A): 소유자·관찰자 각각 reason `Execution 1 is halted pending a joint judgment after reconsideration 1 of official version 1 opened.`·`Execution 2 is halted …`·`Execution 3 needs a joint judgment after reconsideration 1 of official version 1 opened.` 3개, links `Open execution`; 컨설턴트 읽기에 이 reason 0(양성: 컨설턴트 화면 E1 `halted` 보임) → 컨설턴트 probe에 사안 A `execution`·`agreement`·`topic` → 소유자 S-09 `openImpactReview(A)` → `#impact-change-v{t}-execution-1` `data-execution-state="halted"`·`Halted pending judgment since reconsideration 1 of official version 1.`, `-execution-3-request` `Judgment needed since reconsideration 1 of official version 1; reversible, so it may continue.` → 소유자 사안 B 화면: B E1 `Execution state: Not judged`·`data-judgment-request` 없음(양성: B E1 보임), 관찰자 B E1 진행 성공 → 사안 A S-08·공식 뷰 영역에 `Execution` 텍스트 0(양성: `Reconsideration 1 is open for official version 1`).
  2. 공동 판단으로만 재개, 닫혀도 정지 유지: `officialTopic` → 관찰자 E1 `Irreversible` 등록, 진행 1건(본문 잡아 둠) → 소유자 `Maintain`(조건·재검토; 요청 본문 잡아 둠) → `Judgment pending: 1 of 2 …` → CLI `ReportMaterialAccessLost` → E1 `halted`, 판단자 li 둘 다 `not stated in this round`(소유자의 Maintain 불산입), `#execution-1-judgment` `No judgment recorded.` → 잡아 둔 Maintain 본문을 새 `command_id`로 소유자 page `replay` → `Context changed since you loaded it; reload to compare` → 소유자 화면 `Maintain` radio 0 → 소유자 `Resume`(조건·재검토) → `Judgment pending: 1 of 2 …`, 여전히 `halted`, 진행 replay(최신 `version`) 거부 → 소유자·관찰자 `confirmNoChange`(5.8) → 재논의 닫힘(S-08 `No change needed recorded. Reconsideration 1 is closed: …`) → E1 여전히 `halted`, `#execution-1-request` `Judgment requested at Topic v{t} for reconsideration 1 of official version 1. The reconsideration is closed, but this execution stays halted until every required judge states the same judgment.`, `reconsideration_open == false`, 진행 replay 다시 거부 → 관찰자 attention에 E1 항목 있음·소유자에는 없음(소유자는 표명함; 양성: 관찰자 항목) → 관찰자 `Stop` → `Judgment pending: the required judges stated different judgments. …` → 관찰자 `Resume`(조건) → 응답 `held == "resume"`, 두 화면 `Judgment holds: Resume. Every required judge stated Resume in round 2 at Topic v{…}.`, `data-execution-state="resumed"`, `#execution-1-request` 0 → 관찰자 진행 기록 성공 → 두 사람 attention에 E1 항목 0(양성: 같은 읽기 settled).
  3. 열린 재논의 중 등록, 새 재논의, 지난 공식 버전 실행: `officialTopic`(공식 1) → 관찰자 E1 `Reversible`(담당 `tracer_owner`) → CLI `ReviseMaterial` → 재논의 1, E1 `judgment_needed` → 소유자·관찰자 `Maintain`(조건) → `Judgment holds: Maintain…`, `Execution state: Maintained`, `#execution-1-request` 0 → 관찰자 E2 `Irreversible` 등록(재논의 1 열림 중) → 응답 `number == 2`·`held == null`, E2 즉시 `halted`·`Judgment requested at Topic v{…}: official version 1 is under reconsideration (reconsideration 1). …` → 두 사람 `checkUnderstanding`·`Agree`·소유자 공식화(5.8 재공식화 경로) → 공식 2, 재논의 1 `reofficialized` → E2 여전히 `halted`·요청 줄 닫힘 문구, E1·E2 `Linked to official version 1. The current official version is 2.` → 관찰자 E3 `Unclassified` 등록(공식 2, 열린 재논의 없음) → `not_judged`·요청 줄 없음 → CLI 두 번째 `ReviseMaterial` → 재논의 2 → E3 `halted`·`(reconsideration 2)`; E1 `Maintained` 그대로·요청 줄 0; E2 요청 JSON `reconsideration == 1` 그대로·E3 `== 2` → 소유자·관찰자 E2 `Stop` → `Judgment holds: Stop…`, `Execution state: Stopped. …`(5.3 문구), 요청 줄 0, 진행 replay → 5.3 `This execution is stopped. …`.
- 영향받는 기존 spec -- expected: `impact-review.spec.ts`(5.7) 공식 뒤 원인과 실행이 함께 있는 시나리오의 실행 상태·문구 단정을 이 엔트리 것으로(비가역 → `halted`·요청 줄, 가역 → 요청 줄) 갱신하고 나머지 단정·fence는 그대로; 그 밖 grep 결과도 같은 원칙. `execution-records`·`reconsideration`·`officialization`·`consensus`·`attention-list`·`live-updates` -- expected: 단정 변경 없이 통과.
- 라이선스 deny와 NOTICE diff -- expected: exit 0(새 의존성 없음)
- `git diff --stat <baseline> -- crates/domain/tests/golden/` -- expected: 새 파일 1개만, 수정 없음

**Manual checks (if no CLI):**
- 원인 명령 batch를 테스트 출력으로 열어 이벤트 순서(원천 → 사안 전진 → 정렬 무효화 → 산출물 영향 → `ReconsiderationOpened` → `ExecutionJudgmentRequested` 번호 순), expected 목록 = 기존 + 공식 stream + 실행 stream, `topic_guard`가 기존값인지 확인한다.
- 요청 없는 실행의 `ExecutionsWire` JSON과 S-02 실행 절 DOM이 5.3과 같은 키·문구인지 확인한다.

## Plan Checkpoint — 설계 요약과 사용자 승인이 필요한 결정

**설계 요약:** execution 모듈이 5.3 실행 stream에 nested arm `ExecutionJudgmentRequested`(`effect`: `Halted` | `JudgmentNeeded`)를 더한다. 5.8 `reconsideration::react`가 재논의를 여는 batch에서 열린 공식 버전에 연결된 미완료 실행마다 이 이벤트를 같은 batch에 붙이고 실행 stream expected를 언제나 선언한다(5.10 수용 batch도 같은 helper라 자동). 이벤트는 그 실행의 판단 회차를 닫아 재논의 전 표명을 무효로 하고, 비가역·미분류 실행은 `Halted`(정지·판단 대기)가 되어 5.3 `progress_allowed`가 진행·완료를 거부하며 `Stop`·`Resume`만 받는다; 가역 실행은 상태·진행이 그대로인 채 판단 필요가 된다. 정지는 요청 뒤 회차에서 필요한 판단자(소유자 + 현재 관련 구성원) 전원의 같은 판단(`Held`)으로만 바뀌고, 재논의 닫힘으로는 풀리지 않는다. 열린 재논의 중 등록은 등록과 같은 batch에서 요청을 받는다. 판단자 중 이번 회차에 표명하지 않은 사람에게 내용 없는 attention 항목이 가고, S-02 "Executions"와 S-09 실행 행이 정지·판단 필요 줄을 합의·공식 문구와 다른 문장으로 보인다. 새 snapshot·`DomainEvent` 변형·ChangeKind·migration·사안 guard는 없고, 진행·완료·판단 명령의 batch는 5.3 그대로다.

**사용자 승인이 필요한 결정** (기본값 먼저; 승인 없으면 기본값으로 진행):

1. 정지 기록 방식 — 기본값: (a) 열림 batch에 실행 stream 요청 이벤트를 명시 기록(`react` 안, 열림 batch만 실행 stream expected 추가). 대안: (b) 읽기·명령 때 "열린 재논의 → 정지"를 계산(이벤트 0, 대신 모든 진행·완료·판단 명령이 공식 stream을 선언하고, 회차 경계·해제를 다른 stream 위치로 계산; AD-3 반응 표·5.3 회차 계약과 어긋남).
2. 이벤트 모양 — 기본값: 5.3 `ExecutionEvent`의 새 arm 하나, 영향 실행마다 1개, `effect`로 정지/판단 필요 구분(golden 1개). 대안: 사안 수준 이벤트 하나에 번호 목록 / 정지·판단 필요를 두 이벤트 유형으로.
3. 영향 범위 — 기본값: 재논의 대상 공식 버전에 연결된 미완료 실행만(엔트리 "그 공식 버전에 연결된"). 대안: 사안의 모든 미완료 실행(과거 공식 버전 연결 포함).
4. 해제 — 기본값: 요청 뒤 회차의 공동 판단 성립으로만(`Resume` → 진행 허용, `Stop` → `Stopped` 유지); 재논의 닫힘(재공식화·"변경 없음")은 풀지 않음. 대안: "변경 없음" 닫힘이면 요청 전 상태로 자동 복귀.
5. 정지 중 판단 종류 — 기본값: `Stop`·`Resume`만(5.3 `Stopped`과 같음; `Resume`은 위험·조건 필수). 대안: `Maintain`·`Restrict`도 허용.
6. 가역 실행 — 기본값: 정지하지 않고 `JudgmentNeeded` 요청을 기록(회차 닫음), 상태·진행 그대로, 판단 종류는 5.3 규칙. 대안: 요청 기록 없이 표시만 / 가역도 정지.
7. 회차 — 기본값: 요청이 현재 회차를 닫아 재논의 전 표명을 세지 않음(5.3 계약). 대안: 재논의 전 표명 유지.
8. 열린 재논의 중 등록 — 기본값: 허용, 같은 batch에서 요청(비가역은 정지로 시작). 대안: 재논의가 닫힐 때까지 등록 거부.
9. 추가 원인·새 재논의 — 기본값: 열린 중 추가 원인은 새 요청 없음; 닫힌 뒤 새 재논의는 연결된 미완료 실행에 다시 요청(이미 정지된 실행도 회차 다시 닫음). 대안: 추가 원인마다 재요청 / 열린 요청이 있으면 재요청 안 함.
10. 판단 요청 attention — 기본값: 실행마다 항목 1개, 대상 = 필요한 판단자 중 현재 회차 미표명자, `ChangesAffectingMe`(목록에 항상 있음, 즉시 알림은 설정을 따름), links `Open execution` + S-09; 담당(비판단자)은 항목 없음. 대안: `DissentAndPremises`(High, 항상 즉시) / 재논의당 묶음 항목 / 담당 포함 / 엇갈림(`Differ`)에도 유지.
11. 표시 위치 — 기본값: S-02 Executions(상태 줄·요청 줄·`data-judgment-request`)와 S-09 실행 li 요청 줄; S-08·공식 뷰·재논의 기록에는 실행 문구 없음(5.3 규칙). 대안: 재논의 기록(S-08·공식 뷰 공용)에 "정지된 실행 n개" 줄.
12. 실시간 — 기본값: `ATTENTION_KINDS`에 `Execution` 추가(300 ms 묶음), 다른 live 목록 불변. 대안: 추가하지 않음(표명 뒤 항목이 다음 사안·합의 변경까지 남음).
13. wire 호환 — 기본값: 새 필드 `judgment_request`는 없으면 생략(5.3·5.7 키 집합 단정 불변), 새 struct는 키 항상 전부. 대안: 언제나 `null`로 직렬화하고 5.3·5.7 키 단정 갱신.
14. 가역성 재분류·분류 이견(OQ-2 잔여) — 기본값: 이 엔트리 밖(엔트리 9 문구에 없고 10–12도 소유하지 않음). 승인되면 deferred-work에 "실행 가역성 재분류와 분류 이견의 공동 판단(OQ-2 잔여)" 항목을 이 결정 근거로 더한다(승인 전에는 더하지 않는다). 대안: 지금 공동 판단으로 가역성 재분류 명령 추가.

## Auto Run Result

- 결과: built. 2026-11-03.
- 게이트(전부 통과): fmt, clippy(+s3/extract), workspace_test 1604 passed, local_blob, s3_blob, extraction, pg_ignored, conformance(memory/PG/Turso), xtask_verify, wasm_build, wasm_clippy, license, e2e_pg 97 passed, e2e_turso 97 passed.
- 리뷰: gpt-6.1-sol 리뷰어 1회, low 1건(wire 테스트에서 'Stop' 대문자 거부 assertion이 빠짐)을 복원. 나머지 결함 없음.
- 새 이벤트 `ExecutionJudgmentRequested`와 golden 1개(기존 golden 변경 없음), 마이그레이션·의존성 없음. 등록 영수증의 `version`은 재논의 중 등록처럼 이벤트가 둘이면 실제 실행 stream 버전(2)이다.
