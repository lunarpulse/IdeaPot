---
title: '자기 질문·하위 호출의 한도 합산과 다음 확인 대상'
type: 'feature'
ticket: '9'
created: '2026-12-05'
status: 'built'
baseline_revision: 'c3347d0f2a47ebd3219b91073257b4a0584491f9'
route: 'full'
route_source: 'auto'
risk: 'high'
review: 'quick'
review_source: 'pinned'
lenses_ran: ['quick']
review_loop_iteration: 1
followup_review_recommended: false
context: ['/mnt/build/wt-ideapot-epic14/CONVENTIONS.md']
warnings: ['oversized']
deferred: []
---

<intent-contract>

## Intent

14.5가 만든, 구성원이 명시적으로 시작한 자동 질문 run 안에서 서버가 차례로 실행하는 자기 질문(답 검토)과 하위 호출(범위 확인)을 둔다. 각 호출은 14.5와 같은 입장 경로로 같은 세션 한도에서 호출마다 원자적으로 1 차감된다. 한도가 부족하면 다음 확인 대상을 run에 기록하고 미해결로 멈춘다. 자동 진행 밖의 요청은 모델 호출 1회 그대로다. 한도 상향 뒤 소유자의 명시 재개는 자동 진행을 스스로 잇지 않는다. 새 명시 시작은 끝난 run이 남긴 다음 확인 대상이 아직 유효하면 그 단계부터 이어가고, 아니면 처음(다음 질문)부터 시작한다.

**사용자 승인(2026-12-05, 체크포인트 응답 `pipeline=review-scope-next`, `notes=target-counts`, `restart=continue-target`):** 단계마다 고정된 순서 — (1) 답 검토, (2) 검토가 연 범위가 있을 때만 범위 확인 1회, (3) 다음 질문. 실행된 호출의 합계가 한도를 넘지 않는다. 화면에는 다음 확인 대상 줄과 질문별 실행 단계 수만 보이고 단계 출력 본문은 소유자만 읽는 비공개 기록으로 남는다. 새 명시 시작은 다음 확인 대상부터 이어간다.

## Boundaries & Constraints

- D78·D79(2026-11-12), AD-2·AD-10, spec CAP-10 success·NFR-6, EXPERIENCE Interaction Primitives "자동 질문" 항목, 14.5 계획 `story-ai-5-plan.md`과 그 구현(커밋 `aa615a9`).
- 모든 실제 모델 호출은 `crates/application/src/services/model_admission.rs`의 `call_model` 하나로 들어가고 고유 호출 ID로 시작 전 1회 차감한다. 시작한 호출의 실패는 차감을 유지하고, 입장 전 거절은 무료이며, 불명 결과만 같은 명령·같은 단계로 재확인한다.
- 서버가 단계를 고정된 순서로 실행한다. 모델 출력이 호출 수나 순서를 정하지 않는다. 별도 역할의 하위 에이전트, 새 알림, 스케줄러, 재접속·새로고침·재개에 의한 재발송은 없다.
- 수동 5작업(개인 질문·요약·점검·문구·초안)은 모델 호출 1회를 유지한다. 한도 값과 S-12 표시는 14.6, 통합 브라우저 여정은 14.8, 실사용 확인은 14.10의 몫이다. 호스티드 CI는 돌리지 않는다.
- 각 단계의 출력은 14.5처럼 소유자만 읽는 파생물로 저장하고 `EvidenceUsed`를 남긴다. 사람의 이해 확인·이해 정렬·입장·동의 기록은 쓰지 않는다. 기존 이벤트의 정본 인코딩은 바꾸지 않는다(새 이벤트만 더한다).

## I/O & Edge-Case Matrix

| 입력 또는 상태 | 기대 동작 |
|---|---|
| 답이 기록된 활성 run, 한도 충분 | 답 검토 → (연 범위가 있으면) 범위 확인 → 다음 질문이 차례로 실행되고 호출마다 1 차감, 단계마다 자체 입장 영수증과 출력 기록 |
| 다음 단계에 쓸 한도가 없음 | 그 단계는 공급자를 부르지 않고 run이 `Exhausted`로 끝나며 건너뛴 단계가 다음 확인 대상으로 기록되고 이미 기록된 답·검토는 남는다 |
| 같은 루트 명령의 정확한 재전송(불명 결과) | 끝난 단계는 다시 부르지 않고 첫 미완료 단계부터 이어가며 새 차감이 없다 |
| 남은 한도 1에서 서로 다른 두 명령(수동·자동) | 하나만 입장되고 다른 하나는 공급자 없이 거절되며 차감도 없다 |
| 한도 상향 뒤 소유자 명시 재개 | 끝난 run은 그대로이고 호출이 없다. 자동 진행은 새 명시 시작으로만 다시 시작된다 |
| 소진 뒤 새 명시 시작, 다음 확인 대상이 아직 유효 | 새 run이 그 단계부터 이어가고(앞선 질문과 답을 참조), 끝난 run과 그 기록은 그대로다 |
| 소진 뒤 새 명시 시작, 대상 질문의 답을 더 이상 현재로 읽을 수 없음 | 새 run은 처음(다음 질문)부터 시작한다 |
| 정지·중단 분기 | 뒤의 단계를 실행하지 않는다. 이미 입장한 호출의 차감은 유지된다 |
| 자동 진행 밖 요청 | 모델 호출 1회, 동작 변화 없음 |

</intent-contract>

## Code Map

- `crates/domain/src/automatic_questions.rs` -- run 이벤트·접기·결정(`AutomaticRunEvent`, `AutomaticRunsState::check`/`apply`, `decide_end`). 여기에 단계 종류와 새 이벤트를 더한다.
- `crates/domain/src/ai_session.rs` -- `ModelCallKind`, `decide_admit_model_call`, `decide_admitted_output`(비공개, `decide_session_output` 뒤), `decide_automatic_question_output`, `AUTOMATIC_QUESTION_PURPOSE`. 새 호출 종류·목적과 출력 결정을 더한다.
- `crates/application/src/services/model_admission.rs` -- `call_model`, `ModelCallSlot`, `charged`, `ensure_not_admitted`. 그대로 재사용한다(단계마다 한 번).
- `crates/application/src/services/automatic_questions.rs` -- `answer_automatic_question_with_progress`, `generate`/`generate_step`/`settles_run`, `interrupt_run`, 재사용 판단, `present_automatic_runs`, `revoked_questions`, `earlier_answers`. 순차 파이프라인이 들어가는 곳이다.
- `crates/application/src/services/context_assembler.rs` -- `ContextAssembler::automatic_question`, `AUTOMATIC_QUESTION_TOPIC_PREFIX`(바이트 길이가 붙은 조립자 소유 프레임). 검토·범위 확인 프롬프트를 더한다.
- `crates/application/src/ports/automatic_questions.rs` -- 세 저장소가 공유하는 `AutomaticRunsFold`, `recorded_answer_refs`, `into_views`.
- `crates/application/src/ports/ai_session.rs` -- `split_automatic_question_outputs`, `split_purpose`. 새 목적의 split을 더해 어느 turn 소비자도 단계 출력을 보지 않게 한다.
- `crates/application/src/services/ai_session.rs` -- `raise_question_limit`, `resume_ai_session`(읽기 전용: 재개는 `AiSessionResumed`만 쓴다).
- `crates/adapters/src/llm.rs`, `crates/adapters/tests/llm_mock.rs` -- 목적별 응답 스키마와 기대 본문.
- `crates/adapters/src/{pg,turso}/topic_store.rs` -- 세션 읽기. run 논리는 공유 fold에만 둔다.
- `crates/application/src/testkit/conformance/persistence/model_admission_guard.rs` -- `model_admission_guard`, `automatic_run_read`.
- `crates/wire/src/lib.rs`, `crates/wire/src/progress.rs` -- `AutomaticRunWire`, `AutomaticQuestionWire`, `JobKindWire`, `stages_of`, `JobFailureWire`.
- `crates/server/src/test_model.rs` -- `Scenario`, 목적별 합성 출력(`automatic_question_frame`).
- `crates/web/src/automatic_questions.rs`, `job_progress.rs`(`stage_text`, `JobWork`), `routes.rs`(`automatic_questions_job`), `machine_text.rs`, `i18n.rs`, `i18n/en.rs`, `i18n/ko.rs` -- 패널, 단계 문장, 카탈로그(번호는 뒤에만 더한다).
- `e2e/automatic-questions.spec.ts`, `e2e/support.ts`, `README.md` -- 브라우저 시험과 e2e 목록.
- 바꾸지 않는 것: 재개·상향의 뜻, 수동 작업의 호출 수, `call_model`의 단일 발송 규칙, 기존 이벤트의 정본 인코딩, `CONVENTIONS.md`의 차감 규칙(문장만 보강).

## Tasks & Acceptance

- [x] `crates/domain/src/automatic_questions.rs`, `crates/domain/src/ai_session.rs` -- 이름 계약(Design Notes)의 도메인 부분: `CheckStep`, 이벤트 `StepRecorded`·`CheckTargetRecorded`·`Continued`, 질문별 끝난 단계와 run의 `next_check`·`continued`, `ModelCallKind` 두 종류, 두 목적과 출력 결정 -- 기존 이벤트의 정본 인코딩은 바꾸지 않고, 한 번의 차감과 한 번의 기록을 저장소가 증명하게 한다.
- [x] `crates/wire/src/lib.rs`, `crates/wire/src/progress.rs` -- `JobKindWire`에 두 단계 작업을 등록하고(`stages_of`·`stage_text`), `AutomaticRunWire`에 닫힌 코드의 다음 확인 대상과 이어받은 단계, 질문별 실행 단계 수를 더한다 -- 지연·소진을 단계 이름으로 구분해 알린다(E1).
- [x] `crates/application/src/services/context_assembler.rs`, `crates/application/src/services/automatic_questions.rs` -- 검토와 범위 확인 프롬프트: 조립자 소유 바이트 길이 프레임과 지시 다음에 설계 노트의 단계 프롬프트 계약대로 앞선 질문, (범위 확인의) 소유자의 답과 검토의 정리 항목, 사안 제목·목적, 질문이 의존한 허가된 관점 기록이 하나의 남은 예산 안에 차례로 들어간다 -- 모델이 참조와 지시를 구분하고 범위 확인이 열린 항목을 비교할 기록을 실제로 받는다. 조립자 단위 시험(블록 순서, 예산에 맞지 않는 블록과 그 뒤가 통째로 빠짐, 빠진 관점 통지)과 application 시험(이어받은 범위 확인의 프롬프트에 앞선 질문·답·정리 항목·관점 기록이 있다)이 이를 고정한다.
- [x] `crates/application/src/services/automatic_questions.rs`, `crates/application/src/ports/automatic_questions.rs`, `crates/application/src/ports/ai_session.rs` -- 순차 파이프라인: 단계마다 입장 키 `(루트 명령, 단계)`, 끝난 단계 건너뛰기, 출력 기록, 무료 한도 거절 시 다음 확인 대상 기록과 `Exhausted` 종료, 차감된 실패의 중단(14.5 규칙 유지), 새 명시 시작의 이어받기 판단, 제시자의 다음 확인 대상·이어받은 단계·단계 수 -- 행렬의 모든 행을 application 시험으로 덮는다. 빈 `findings`의 범위 확인을 기록하고 다음 질문으로 가는 시험, 다음 질문의 `used_content`가 메모로 쓴 단계 출력의 참조를 품고 단계 출력이 현재가 아니면 다음 질문도 현재가 아닌 시험도 있다.
- [x] `crates/adapters/src/llm.rs`, `crates/adapters/tests/llm_mock.rs`, `crates/adapters/src/{pg,turso}/topic_store.rs` -- 두 목적의 응답 스키마와 읽기 분리 -- 세 저장소가 같은 run 열람을 낸다.
- [x] `crates/application/src/testkit/conformance/persistence/model_admission_guard.rs` -- 다단계 시나리오(남은 1에서 수동·자동 경쟁, 단계 영수증 재생, 상향·재개 뒤 run 종료 유지, 이어받은 새 run의 `Started { from }`) -- 메모리·PG·Turso가 같은 사본을 내게 한다.
- [x] `crates/server/src/test_model.rs`, `crates/server/tests/`, `crates/web/src/job_progress.rs`, `crates/web/src/routes.rs` -- 표지로 열린 범위를 정하는 합성 모델, 단계 훅, 작업 등록 -- 시환이 결정적이게 한다.
- [x] `crates/web/src/automatic_questions.rs`, `crates/web/src/i18n.rs`, `crates/web/src/i18n/en.rs`, `crates/web/src/i18n/ko.rs`, `e2e/automatic-questions.spec.ts`, `e2e/support.ts`, `README.md`, `CONVENTIONS.md` -- 다음 확인 대상 줄, 이어받은 단계 줄, 질문별 단계 수, 카탈로그 문장, 새 호출 수에 맞춘 브라우저 시험(한도 중간 소진, 재개 무진행, 새 시작의 이어받기 포함) -- 소유자가 멈춘 곳과 이어가는 곳을 안다.
- [x] 행렬 행마다 그 행을 확인하는 시험이 등록되어 실행되게 한다.

**Acceptance Criteria:**
- Given 한도 N과 답이 기록된 질문, when 파이프라인이 실행되면, then 실행된 각 단계가 정확히 1을 차감하고 `questions_used`가 입장된 호출 수와 같으며 한도를 넘지 않는다.
- Given 남은 한도 1과 서로 다른 두 명령, when 둘이 동시에 실행되면, then 하나만 입장되고 다른 하나는 공급자 호출과 차감 없이 거절된다.
- Given 단계 앞의 소진, when run을 읽으면, then `Exhausted`이고 건너뛴 단계가 다음 확인 대상이며 기록된 답이 남아 있다.
- Given 소진 뒤 한도 상향과 소유자 명시 재개, when 다른 행동이 없으면, then 공급자 호출이 없고 run은 끝난 채로 있으며 새 명시 시작만 새 run을 만든다.
- Given 한 단계의 불명 결과, when 같은 명령을 다시 보내면, then 끝난 단계는 재발송되지 않고 추가 차감이 없다.
- Given 자동 진행 밖의 수동 작업, when 실행되면, then 모델 호출은 정확히 1회이다.
- Given 소진으로 끝난 run과 아직 유효한 다음 확인 대상, when 소유자가 명시적으로 새로 시작하면, then 새 run의 첫 입장 호출이 그 단계이고 앞선 질문과 답을 참조하며 끝난 run은 그대로이다.
- Given 대상 질문의 답을 더 이상 현재로 읽을 수 없음, when 소유자가 명시적으로 새로 시작하면, then 새 run은 다음 질문 단계부터 시작한다.

## Implementation Notes

- **나눈 방식**: 도메인·와이어 계약을 먼저 편집 전용 하위 에이전트가 쓰고 컴파일과 시험을 확인한 뒤, 다섯 조각(포트·조립자·계보, 파이프라인 서비스, 어댑터·conformance, 가짜 모델·작업 등록·서버 시험, 패널·카탈로그·e2e·문서)을 병렬로 편집하게 했다. 기계적인 픽스처 기본값은 오케스트레이터가 한 패턴으로 넣었다.
- **통합에서 고친 것**: 단계 출력이 두 목적을 하나로 묶어 정본 순서대로 나오도록 `split_automatic_step_outputs`를 고쳤다(conformance가 정본 순서를 기대한다). 두 목적 상수를 `ideapot_application` 루트에서 다시 내보내 가짜 모델과 어댑터가 한 source를 쓰게 했다. `Stepped::Finished`를 박싱해 `clippy::large_enum_variant`를 지켰다.
- **남은 한도 1의 경쟁에서 지켜야 할 사실**: 수동 호출이 공급자 안에 있을 때 자동 명령이 소유자의 답을 기록하면, 세션 스트림이 입장과 기록 사이에 바뀌었으므로 그 수동 호출은 `CallConflict`로 끝나고 차감은 남는다(시작한 호출의 14.5 규칙). 자동 쪽은 입장도 차감도 없이 거절되고 run은 다음 확인 대상과 함께 소진된다. 같은 패널에서는 한 번에 한 명령만 진행되므로 두 탭 이상에서만 일어난다.

## Plan Change Log

### 2026-12-06 — 검토 1회차 보강(bad_plan)

- **계기**: Quick 렌즈 결과 1(높음). 단계 프롬프트 조립이 허가된 참조를 `used_content`에만 남기고, 검토 프롬프트에는 답과 질문, 범위 확인 프롬프트에는 열린 항목만 넣었다. 범위 확인 지시문은 열린 항목을 "이 프롬프트에 제공된 기록"과 비교하라고 하면서 비교할 기록은 없었다.
- **원인**: 작업 3과 설계 노트의 조립자 항목이 "허가된 근거가 하나의 입력 예산 안에 온다"고만 적어, 무엇을 프롬프트에 넣고 무엇을 계보에만 남기는지 정하지 않았다.
- **고친 것**(의도 계약 밖): 설계 노트에 **단계 프롬프트 계약**, **빈 범위 확인**, **다음 질문의 메모 계보** 항목을 더했고, 작업 3과 작업 4에 그 시험 요구를 더했다. 뒤의 둘은 같은 회차의 결과 4(높음)와 2(중간)를 재유도에 묶기 위한 것이다.
- **피한 상태**: 실제 모델이 범위 확인에서 비교할 기록이 없어 `findings: []`를 돌려주고, 그 정당한 응답이 `InvalidModelResponse`가 되어 차감은 남긴 채 run이 중단되는 상태. 앞선 질문답 블록이 예산 때문에 빠진 다음 질문이 메모의 원천이 사라진 뒤에도 현재로 남는 상태.
- **KEEP(재유도에서 반드시 살아남는 것)**:
  1. 이름 계약 전부와 정본 인코딩. 기존 이벤트의 인코딩은 그대로, 새 이벤트는 `AutomaticStepRecorded`·`AutomaticCheckTargetRecorded`·`AutomaticRunContinued` 세 개뿐이다.
  2. 파이프라인 제어 흐름: 고정 순서, 단계별 입장 키와 영수증 키, 끝난 단계 건너뛰기, 무료 한도 거절의 다음 확인 대상 기록과 `Exhausted` 종료, 차감된 실패의 중단, 이어받기 판단, 남은 한도 1의 경쟁 규칙과 그 시험.
  3. 행렬을 덮는 application 시험과 conformance 시나리오 사본(`automatic_run_steps: debit_equals_admitted one_winner_last_unit target_kept_after_resume continued gap_free`).
  4. 어댑터 응답 스키마, 가짜 모델의 표지 동작, 작업 등록과 진행 프레임, 패널의 `data-component`, i18n 2223–2230과 카탈로그 문장, `e2e/automatic-questions.spec.ts`와 `e2e/support.ts`, README·CONVENTIONS 문장.
  5. 통합 수정: 두 목적을 정본 순서로 묶는 `split_automatic_step_outputs`, `ideapot_application` 루트의 목적 상수 재내보내기, `Stepped::Finished`의 박싱.
- 이전 유도는 이 계획 옆 `story-untitled-9-plan.patch`에 통째로 저장했다. 재유도는 그 패치를 먼저 적용한 뒤, KEEP에 들지 않는 부분(단계 프롬프트 조립과 그 시험, 빈 `findings` 처리, 다음 질문의 메모 계보)만 이 계획대로 새로 쓴다.
- **재유도 중에 분명해진 것**: 관점 기록에 미해결 반론이 있으면 `take_perspectives`가 14.5의 다른 프롬프트처럼 반론 프레임을 0바이트에 둔다. 단계 프롬프트도 같은 규칙을 따른다. 가짜 모델 환경에서는 반론에 기댄 자동 질문이 애초에 만들어지지 않으므로 브라우저 시험 시황은 바뀌지 않는다.

## Review Triage Log

### 2026-12-06 — Review pass
- verdicts: 5 findings — high 2, medium 1, low 1, false 1, maybe-false 0
- findings:
  - `[high]` `[bad_plan]` 범위 확인 프롬프트에 검토의 열린 항목과 지시만 들어가고 비교할 기록이 없다(`crates/application/src/services/context_assembler.rs`의 `automatic_step_context`) — 확인: 프레임·지시·(검토의 경우 질문 블록)만 만들고 `fixed` 참조는 `used_content`에만 남긴다. 지시문은 열린 항목을 "이 프롬프트에 제공된 기록"과 비교하라고 하지만 범위 확인 프롬프트에는 그런 기록이 없고, 이어받은 범위 확인도 앞선 질문과 답을 프롬프트에서 빠뜨린다. 작업 3과 설계 노트가 무엇을 프롬프트에 넣는지 정하지 않은 것이 원인이라 설계 노트에 단계 프롬프트 계약을, 작업 3·4에 그 시험을 더했다(변경 로그 2026-12-06).
  - `[medium]` `[patch]` 다음 질문의 프롬프트에 검토·범위 확인 메모가 들어가도 그 출력의 참조가 `used_content`에 없다(`automatic_question`, `step_notes`) — 확인: 조립자는 메모의 텍스트만 넣고 참조는 기록하지 않으며, `AiImpact`는 `used_content`에 단계 출력 참조가 있을 때만 의존 선을 만든다(`crates/application/src/services/ai_impact.rs`). 앞선 질문답 블록이 예산 때문에 빠진 다음 질문은 메모의 원천이 현재가 아니어도 현재로 남는다. bad_plan 재유도에 묶어가도록 설계 노트에 더했다(변경 로그 2026-12-06).
  - `[false]` `[reject]` 답·열린 항목 본문이 `input_budget`에 계산되지 않아 하나의 입력 예산을 넘을 수 있다 — 계획은 예산을 프레임 "그 뒤"의 지시와 근거에 두고, 14.5의 다음 질문도 제목·목적 프레임을 예산 밖에 넣는다(`automatic_question`). 본문은 입력 한도로 묶여 있고 예산은 프롬프트 뒤쪽의 맥락에만 적용되는 규칙이라 주장한 나쁜 결과는 일어나지 않는다. 다만 계약을 더하면서 뒤의 블록들이 하나의 남은 예산을 공유하도록 적었다.
  - `[high]` `[patch]` 범위 확인의 `findings`가 비어 있으면 정당한 응답이 `InvalidModelResponse`가 된다(`clean_check`) — 확인: 정리된 항목이 없으면 `None`을 돌려 서비스가 `InvalidModelResponse`로 바꾸고, 시작한 호출이라 차감은 남은 채 run이 중단된다. 스키마는 빈 배열을 허용하고 지시문은 "제공된 기록이 관련된 열린 항목마다"만 항목을 요구하므로 빈 결과는 정상이다. bad_plan 재유도에 묶어가도록 설계 노트에 더했다(변경 로그 2026-12-06).
  - `[low]` `[reject]` 이어받은 질문이 새 run에서 실행한 단계가 질문별 단계 표시에 나오지 않는다(`into_views`) — 이름 계약대로 `continued`는 이어받은 단계 하나만 옮기고 이어받은 질문은 새 run의 질문 목록에 없다. 앞 run의 질문 행과 이어받은 단계 줄이 멈춘 곳과 이어간 곳을 이미 알리고, 고치려면 와이어·패널·카탈로그·e2e를 함께 바꿔야 하므로 직접 수정보다 커서 기각했다.

### 2026-12-06 — Review pass (재유도 뒤 2회차)
- verdicts: 4 findings — high 0, medium 1, low 2, false 1, maybe-false 0
- findings:
  - `[low]` `[reject]` 입장 경쟁에서 수동 호출이 마지막 한도를 먼저 가져가면 자동 단계가 `Conflict`로 끝나 다음 확인 대상 없이 `Interrupted`가 된다(`run_step`의 입장 오류 처리) — 확인: 입장 오류 가운데 `BudgetExhausted`만 대상을 기록하고 `Conflict`는 그대로 돌아가 `generate`가 run을 `Interrupted`로 닫는다. 세션을 읽은 뒤 입장이 커밋되기 전의 몇 밀리초에 다른 탭의 수동 호출이 끼어드는 경우이고, 거절은 무료이고 답은 남으며 명시 재시작으로 이어간다. 중단된 run이 대상을 남기지 않는다는 계획 규칙과 14.5의 확정 거절 규칙에 맞다. 고치려면 입장 오류를 다시 분류하는 분기가 더 필요하므로 기각하고 잔여 위험으로 적었다.
  - `[medium]` `[patch]` 이어받은 run에서 다음 질문이 이어받은 질문과 같으면 이미 있는 답으로 해결되지 않고 미답변 질문으로 보인다(`NextQuestion` 기록의 `covered_in_run`) — 확인: 중복 판단이 `earlier_answers`만 읽어 run 자체 질문만 보고, 예비 검색은 일반 `turns`만 본다. 고침: 판단이 다음 질문 프롬프트가 읽는 것과 같은 목록(`run_exchanges`, 이어받은 질문답 포함)을 읽게 했고, 회귀 시험 `a_continued_run_reuses_the_carried_question_when_the_next_one_repeats_it`을 더했다. 패치 뒤 브라우저 시험(`automatic-questions.spec.ts:258`)이 run을 `completed`로 보였다: 이어받은 run의 다음 질문 순번이 1로 돌아가 가짜 모델이 이어받은 질문을 그대로 되풀이했고 새 중복 규칙이 그것을 재사용한 것이다. 순번이 이어받은 질문을 세게 고쳤고(`run_now.questions.len()`에 이어받은 질문 하나를 더한다) `a_new_start_continues_at_the_scope_check_and_then_asks_the_next_question`이 순번 2를 고정한다.
  - `[false]` `[reject]` 관점 기록 하나가 예산에 맞지 않을 때 뒤의 작은 기록이 들어가는 것이 계약의 "그 뒤가 통째로 빠짐"에 어긋난다(`automatic_step_context`) — 설계 노트의 단계 프롬프트 계약 5번은 관점 기록의 예산을 "14.5 다음 질문의 관점 블록과 같은 꼴"로 맡기고 그 규칙은 건너뛰고 계속 넣기다(`missing`에 남긴다). "그 뒤가 통째로 빠짐"은 단계 블록 1–4에 적용되고 거기에서는 코드가 맞지 않는 블록에서 멈춘다.
  - `[low]` `[reject]` 한도를 올린 뒤 재개 전에 답하면 일시정지 상태인데도 run이 다음 확인 대상과 함께 `Exhausted`로 끝난다(답 기록의 종료 판단) — 확인: `budget_block`이 `QuestionLimit`과 `SessionPaused`를 같은 종류로 세고, 14.5부터 일시정지 세션의 run은 `Exhausted`로 끝났다. 대상 덕분에 재개 뒤 새 시작이 그 단계에서 이어가고 거절은 무료다. "한도가 부족했다"는 표현만 어긋나는 드문 상태라 기각하고 잔여 위험으로 적었다.

## Design Notes

- 한 루트 명령(시작 또는 답)의 단계는 고정된 목록이다. 처음 시작: `[NextQuestion]`. 답 뒤: `[AnswerReview, ContextCheck?, NextQuestion]`. `ContextCheck`는 검토 출력의 `open`이 비어 있지 않을 때만 목록에 있다(모델이 호출 수를 넉넉히 정하지 않게 상한은 1). 이어받은 시작: 대상 단계부터 위 목록의 끝까지(`AnswerReview`면 `[AnswerReview, ContextCheck?, NextQuestion]`, `ContextCheck`면 `[ContextCheck, NextQuestion]`, `NextQuestion`면 `[NextQuestion]`).
- 다음 확인 대상은 예산 때문에 입장이 거절된 단계만 뜻하고 `Exhausted`로 끝날 때만 기록한다. 중단(`Interrupted`)·정지·완료된 run은 대상을 남기지 않는다. 이어받기는 같은 세션의 가장 최근 `Exhausted` run을 대상으로 하고, 그 질문의 기록된 답이 14.5의 `earlier_answers` 규칙(읽을 수 있고 현재)으로 현재일 때만 성립한다. 그렇지 않으면 서비스가 `from` 없이 시작한다.
- 새 run은 이어받은 질문을 자기 질문 목록에 넣지 않고 참조만 가진다. 이어받은 단계의 출력은 새 run의 이벤트로 기록되되 `question_id`는 이전 run의 질문이고, `used_content`에 그 질문과 답의 참조를 남겨 계보와 상실 전파가 이어지게 한다.
- 각 단계는 (a) 그 질문에 이미 `StepRecorded`면 건너뛰고, (b) `call_model`에 자체 키로 입장하며, (c) 출력을 비공개 콘텐츠·`EvidenceUsed`·`ModelCallOutputRecorded`·`StepRecorded` 한 커밋으로 기록한다.
- **이름 계약(모든 조각이 같은 이름을 쓴다).**
  - 도메인: `CheckStep { AnswerReview, ContextCheck, NextQuestion }`. `AutomaticRunEvent::StepRecorded { session_id, run_id, question_id, step, call_id, output }`(정본 `event_type` `AutomaticStepRecorded`; `step`은 `AnswerReview`·`ContextCheck`만, `NextQuestion`은 `QuestionProposed`가 대신 기록한다), `AutomaticRunEvent::CheckTargetRecorded { session_id, run_id, question_id, step }`(`AutomaticCheckTargetRecorded`), `AutomaticRunEvent::Continued { session_id, run_id, previous_run_id, question_id, step }`(`AutomaticRunContinued`; `Started` 바로 뒤 같은 커밋에만 올 수 있다). `AutomaticRunState.next_check: Option<CheckTarget { question_id, step }>`, `AutomaticRunState.continued: Option<Continued { previous_run_id, question_id, question: ContentRef, answer: ContentRef, step }>`(`step`은 남은 첫 단계), `AutomaticQuestionState.steps: Vec<CheckStep>`(끝난 순서). `ModelCallKind::{AutomaticAnswerReview, AutomaticContextCheck}`, `AUTOMATIC_ANSWER_REVIEW_PURPOSE = "automatic-answer-review"`, `AUTOMATIC_CONTEXT_CHECK_PURPOSE = "automatic-context-check"`, `decide_automatic_answer_review_output`, `decide_automatic_context_check_output`, `decide_record_step`, `decide_record_check_target`, `decide_continue`.
  - 모델 응답(`crates/application/src/ports/ai_session.rs`의 `ModelAnswer`): `automatic_review: Option<AutomaticAnswerReview { settled: Vec<String>, open: Vec<String> }>`, `automatic_context_check: Option<AutomaticContextCheck { findings: Vec<String> }>` -- 다른 경로에서는 `None`.
  - 조립자 프레임 접두: `AUTOMATIC_ANSWER_REVIEW_PREFIX = "Automatic answer review ("`, `AUTOMATIC_CONTEXT_CHECK_PREFIX = "Automatic context check ("`(14.5의 `AUTOMATIC_QUESTION_TOPIC_PREFIX`와 같은 바이트 길이 프레임).
  - 와이어: `CheckStepWire`(snake_case), `AutomaticRunWire { next_check: Option<CheckStepWire>, continued: Option<CheckStepWire> }`(`None`일 때 생략), `AutomaticQuestionWire.steps: Vec<CheckStepWire>`(비었을 때 생략), `JobKindWire::{AutomaticAnswerReview, AutomaticContextCheck}`(단계는 기존 셋 그대로).
  - 포트(`crates/application/src/ports/ai_session.rs`): `AutomaticAnswerReview { settled: Vec<String>, open: Vec<String> }`, `AutomaticContextCheck { findings: Vec<String> }`, `ModelAnswer.automatic_review`·`.automatic_context_check`(`None`일 때 직렬화 생략), `AiSessionView.automatic_step_outputs: Vec<SessionTurn>`(두 단계 목적의 출력, `turns`에서 분리), `split_automatic_step_outputs(&mut Vec<SessionTurn>) -> Vec<SessionTurn>`, `AUTOMATIC_ANSWER_REVIEW_PREFIX = "Automatic answer review ("`, `AUTOMATIC_CONTEXT_CHECK_PREFIX = "Automatic context check ("`.
  - 조립자(`crates/application/src/services/context_assembler.rs`): `ContextAssembler::automatic_answer_review(AutomaticAnswerReviewInput)`와 `automatic_context_check(AutomaticContextCheckInput)`. 프롬프트의 0바이트는 `{접두}{n} bytes):\n{본문}\n`이고 `n`은 본문의 UTF-8 바이트 수다. 검토의 본문은 소유자의 답 텍스트 그대로, 범위 확인의 본문은 `open` 항목을 `\n`으로 이은 것이다. 그 뒤에 조립자 소유 지시가 오고, 아래 **단계 프롬프트 계약**의 블록들이 하나의 남은 예산 안에 온다.
  - 응답 스키마(`crates/adapters/src/llm.rs`): 목적 `automatic-answer-review`는 필수 `automatic_review { settled: [string], open: [string] }`, `automatic-context-check`는 필수 `automatic_context_check { findings: [string] }`(`additionalProperties: false`).
  - 가짜 모델: 검토는 프레임에서 답 텍스트를 읽어 답에 `[ip-test:open-scope]`가 있으면 `open` 한 항목, 없으면 비어 두고 `settled`에 합성 항목 하나를 둔다. 범위 확인은 `findings`에 합성 항목 하나를 둔다. 둘 다 `follow_up`은 `None`이다.
  - 진행 스트림: 시작·답 작업 하나의 스트림에서 단계마다 프레임의 `job`이 그 단계의 종류(`AutomaticAnswerReview`·`AutomaticContextCheck`·`AutomaticQuestions`)다. 웹은 한 스트림 안에서 종류가 바뀌는 프레임을 받아들이고 두 새 종류의 저장 문장을 카탈로그에서 고른다.
  - 제시(`present_automatic_runs`): `next_check`와 `continued`는 `CheckStepWire`로, 질문의 `steps`는 끝난 순서 그대로 `CheckStepWire` 목록으로 옮긴다.
  - 가짜 모델: 답 텍스트의 표지 `[ip-test:open-scope]`가 검토의 `open`을 비어 있지 않게 만들어 범위 확인을 일으킨다.
- **단계 프롬프트 계약(검토·범위 확인).** 프레임과 조립자 소유 지시 다음에 아래 블록이 하나의 남은 예산 안에 차례로 들어간다. 남은 예산은 `input_budget`에서 먼저 들어간 블록의 글자 수를 뺀 것이고, 블록은 통째로 들어가거나 통째로 빠진다.
  1. `\nThe question the member answered: {질문}\n` -- 검토와 범위 확인 공통.
  2. `\nThe member's answer: {답}\n` -- 범위 확인만(검토는 답이 본문이다).
  3. `\nWhat the review settled: {검토의 settled 항목을 "; "로 이은 것}\n` -- 범위 확인만. `settled`가 비어 있으면 이 블록은 없다.
  4. `\n사안: {제목}\n사안 목적: {목적}\n` -- 제목·목적 참조가 허가된 때만.
  5. `\n관점 기록:\n`과 질문이 의존한 허가된 관점 기록 -- 14.5 다음 질문의 관점 블록과 같은 꼴. 예산 때문에 빠진 관점은 `partial_perspective.missing`에 남고 14.5와 같은 `일부 관점이 빠짐` 문장이 프롬프트 끝에 온다. 미해결 반론 기록이 들어가면 14.5의 다른 프롬프트와 같이 그 반론 프레임이 0바이트에 오고 단계 프레임은 바로 뒤를 잇는다.
  - 근거 후보와 `used_content` 규칙은 그대로다. 후보는 주제(질문·답, 범위 확인은 검토 출력도)와 질문이 의존한 참조 가운데 접근 서비스가 허가하는 것이고, 허가된 후보를 모두 `used_content`에 남긴다.
- **빈 범위 확인.** 범위 확인 응답의 `findings`가 비어 있으면(제공된 기록이 어느 열린 항목도 지지하지 않음) 그대로 유효한 출력이다: `findings: []`로 단계를 기록하고 다음 질문으로 간다. `automatic_context_check` 필드가 아예 없을 때만 `InvalidModelResponse`다. 검토는 정리된 `settled`와 `open`이 모두 비어 있으면 그대로 `InvalidModelResponse`다.
- **다음 질문의 메모 계보.** 다음 질문의 프롬프트에 검토·범위 확인 메모 블록이 들어가면 그 단계 출력의 참조도 그 질문의 `used_content`에 남긴다(접근 서비스가 허가한 것만, 블록이 예산에 들어간 것만). 그래서 단계 출력이 현재가 아니면 그 다음 질문도 현재가 아니다.
- 입장이 한도 때문에 거절되면(무료) `CheckTargetRecorded { step }`과 `Ended(Exhausted)`를 한 커밋으로 남기고 저장된 상태로 정상 결과를 돌린다. 답은 이미 기록되어 있다.
- 예(의사 코드):
  ```
  for step in steps(run, question):
      if recorded(question, step) { continue }
      match call_model(step_key(root, step), …) {
          Err(BudgetExhausted) => { record(CheckTargetRecorded{step}, Ended(Exhausted)); return saved }
          Err(e) if settles(e) => { interrupt_run(); return e }
          Err(e) => return e.charged()
          Ok(answer) => record_step(question, step, answer)?
      }
  ```
- 입장 키는 `IdempotencyKey { command_type: "AutomaticQuestion{Step}ModelCall", scope_marker: session_id, key: root_command_id }`로 루트 명령마다 단계가 다르다.
- 가짜 모델은 답 텍스트의 표지(`[ip-test:open-scope]`)로 `open`을 정해 두 가지를 결정적으로 만든다.

## Verification

- `cargo test --locked -p ideapot-application --test automatic_questions --test ai_session --test persistence_conformance` -- expected: 행렬의 모든 행이 통과한다.
- `cargo test --locked -p ideapot-adapters --features llm,pg,turso --test llm_mock --test turso_persistence_conformance` -- expected: 스키마와 Turso conformance가 통과한다.
- `cargo xtask conformance`(PG 18.6 컨테이너) -- expected: 메모리·PG·Turso 사본이 바이트 단위로 같다.
- `cargo clippy --locked --workspace --all-targets --features ideapot-adapters/pg -- -D warnings`, `cargo test --locked --workspace`, `cargo fmt --all --check`, `cargo xtask experience-check` -- expected: 모두 통과.
- `e2e/automatic-questions.spec.ts`를 로컬 PG·Turso Compose에서 -- expected: 새 호출 수, 중간 소진의 다음 확인 대상, 재개 뒤 무진행이 통과한다.

## Auto Run Result

Status: built

### 구현 요약

- 답이 기록된 활성 run마다 서버가 고정된 순서로 답 검토 → (검토가 연 범위가 있을 때만) 범위 확인 1회 → 다음 질문을 실행한다. 각 단계는 14.5의 `call_model` 하나로 자체 입장 키를 얻어 들어가고 호출마다 원자적으로 1 차감된다(도메인 `crates/domain/src/automatic_questions.rs`·`crates/domain/src/ai_session.rs`, 서비스 `crates/application/src/services/automatic_questions.rs`).
- 한도가 부족한 단계는 공급자 없이 거절되고(무료) 그 단계가 run의 다음 확인 대상으로 기록된 뒤 run이 `Exhausted`로 끝난다. 재개만으로는 아무것도 이어가지 않고, 새 명시 시작이 가장 최근 `Exhausted` run의 대상 질문답이 아직 현재일 때만 그 단계부터 이어간다(`Continued`).
- 단계 프롬프트는 설계 노트의 단계 프롬프트 계약대로 앞선 질문, (범위 확인의) 소유자의 답과 검토의 정리 항목, 사안 제목·목적, 질문이 의존한 허가된 관점 기록을 하나의 남은 예산 안에 넣는다(`crates/application/src/services/context_assembler.rs`). 범위 확인의 `findings`가 비어 있어도 유효한 출력이고, 다음 질문의 프롬프트에 단계 메모가 들어가면 그 출력의 참조가 `used_content`에 남아 상실 전파가 이어진다.
- 화면은 다음 확인 대상 줄, 이어받은 단계 줄, 질문별 단계 수만 보이고 단계 출력 본문은 소유자만 읽는 비공개 기록이다. 기존 이벤트의 정본 인코딩은 바꾸지 않았고 새 이벤트는 `AutomaticStepRecorded`·`AutomaticCheckTargetRecorded`·`AutomaticRunContinued` 세 개다.
- 메모리·PG·Turso가 같은 run 접기와 입장 계약 conformance(`automatic_run_steps` 시나리오)를 공유한다.

### 변경 파일

- 도메인: `crates/domain/src/automatic_questions.rs`(`CheckStep`, 이벤트 `StepRecorded`·`CheckTargetRecorded`·`Continued`, `next_check`·`continued`·질문별 `steps`, 결정들), `crates/domain/src/ai_session.rs`(호출 종류 둘, 목적 둘, 출력 결정), 시험 `crates/domain/tests/{ai_session,ai_session_golden,automatic_questions}.rs`.
- 애플리케이션: `crates/application/src/services/automatic_questions.rs`(순차 파이프라인, 다음 확인 대상, 이어받기, 빈 `findings`, 메모 계보, 이어받은 질문의 순번과 중복 판단), `crates/application/src/services/context_assembler.rs`(단계 프롬프트 계약, 메모 참조), `crates/application/src/services/ai_impact.rs`(단계 출력 의존 선), `crates/application/src/ports/{ai_session,automatic_questions,mod}.rs`, `crates/application/src/lib.rs`, `crates/application/src/testkit/{commit_memory.rs,conformance/persistence/model_admission_guard.rs}`, 시험 `crates/application/tests/*.rs`(16 application 시험 픽스처의 단계 기본값과 `automatic_questions.rs`의 행렬 시험).
- 어댑터: `crates/adapters/src/llm.rs`(두 목적의 응답 스키마), `crates/adapters/src/{pg,turso}/topic_store.rs`(단계 출력 읽기 분리), 시험 `crates/adapters/tests/{llm_mock,pg_ai_session,pg_understanding,pg_workbench}.rs`.
- 와이어·서버: `crates/wire/src/{lib,progress}.rs`, `crates/wire/tests/envelope_round_trip.rs`, `crates/server/src/test_model.rs`(표지로 열린 범위를 정하는 합성 모델), 서버 시험 `crates/server/tests/*.rs`.
- 웹: `crates/web/src/automatic_questions.rs`(다음 확인 대상 줄, 이어받은 단계 줄, 질문별 단계 수), `crates/web/src/job_progress.rs`(두 새 작업 종류), `crates/web/src/i18n.rs`, `crates/web/src/i18n/{en,ko}.rs`(2223–2230).
- e2e·문서: `e2e/automatic-questions.spec.ts`(중간 소진, 재개 무진행, 새 시작의 이어받기), `e2e/support.ts`, `README.md`, `CONVENTIONS.md`, 이 계획 파일.

### 리뷰 결과

- 1회차 Quick 렌즈 5건: 높음 2, 중간 1, 낮음 1, 거짓 1. 높음 1건(단계 프롬프트에 비교할 기록 없음)은 `bad_plan`이라 계획을 보강하고(변경 로그 2026-12-06) 코드를 재유도했다. 높음 1건(빈 `findings` 거절)과 중간 1건(메모 계보)은 그 재유도에 묶어 고쳤다. 기각 2건(예산 주장은 거짓, 이어받은 질문의 새 run 단계 표시는 낮음).
- 2회차 Quick 렌즈 4건: 중간 1, 낮음 2, 거짓 1. 패치 1건(중간 — 이어받은 질문과 같은 다음 질문의 중복 판단; 패치 뒤 브라우저 시험이 잡아낸 순번 문제까지 고쳤다). 기각 3건(입장 경쟁의 `Conflict`, 일시정지 상태의 `Exhausted`, 관점 예산 문구). 패치한 등급별 건수: medium 1.
- 연기한 항목: 없음(`deferred: []`).

### 후속 리뷰 권고

false — 2회차에서 패치한 항목은 medium 1건이다. 1회차의 높음 2건은 계획 보강 뒤 재유도로 고쳤고 2회차 렌즈가 그 나무를 다시 보았다.

### 수행한 검증

- 최종 나무에서 `clippy --workspace --all-targets --features ideapot-adapters/pg -- -D warnings`, wasm clippy, `cargo test --workspace`, application·application-callers·server-jobs·fake-model·web·i18n·experience·helper 게이트, `cargo fmt --check` 통과. 기록은 `/mnt/build/ideapot-epic14.9-evidence.6MCyZ7/scoped-summary.tsv`(`-final2` 행).
- 입장 계약과 run 열람이 메모리·PostgreSQL·Turso에서 같은 사본을 냈다(`memory-model`·`pg-model`·`turso-model`, `cargo xtask conformance`): `automatic_run_steps: debit_equals_admitted one_winner_last_unit target_kept_after_resume continued gap_free`.
- `cargo xtask verify`(ALL GUARDS PASSED), `cargo xtask check-license-headers`(PASS).
- 행렬 16개 시험이 모두 실행되어 통과했다(`application-final2.log`, `automatic_questions` 36개).
- 브라우저(최종 나무에서 다시 빌드한 런타임, 로컬 Compose, 개인 세션 42개 스펙): Turso 142통과·0실패(`final2-full-turso/`). PostgreSQL은 전체 실행에서 141통과·1실패(`final2-full/`)였고, 실패한 `attention-list.spec.ts:330`(홈 목록의 통신 횟수 시험으로 자동 질문과 무관하다)는 홀로 다시 실행하면 두 저장소에서 모두 통과한다(`final2-rerun/`). `e2e/automatic-questions.spec.ts`는 두 저장소의 전체 실행에서 모두 통과한다. 이 사양의 도우미 조건 하나가 run이 끝나기 전에 잔여 0을 보고 세션을 읽는 경쟁이 있어(Turso, 부하 중) 종료 상태를 기다리게 고쳤다. 기록은 `/mnt/build/ideapot-epic14.9-evidence.6MCyZ7/`의 `final2-full/`·`final2-full-turso/`·`final2-rerun/`(`browser-summary.tsv`, `pg.log`, `turso.log`).

### 잔여 위험

- 실제 모델로 확인하지 않았다(14.10의 HITL 몫). 단계 프롬프트 계약, 빈 `findings`, 메모 계보는 가짜 모델과 조립자·application 시험으로만 검증했다.
- 입장 경쟁: 수동 호출이 마지막 한도를 먼저 가져가고 자동 단계의 입장 앞에서 커밋되면 자동 run은 다음 확인 대상 없이 `Interrupted`로 끝난다(다른 탭의 몇 밀리초; 거절은 무료이고 답은 남는다).
- 한도를 올린 뒤 재개 전에 답하면 run이 `Exhausted`로 표시된다(14.5부터 있던 분류; 대상 덕분에 재개 뒤 새 시작이 이어간다).
- 이어받은 질문이 새 run에서 실행한 단계는 질문별 단계 표시에 없다. 이어받은 단계 줄과 앞 run의 행이 멈춘 곳과 이어간 곳을 대신 알린다.
- 단계 프롬프트에 미해결 반론 기록이 들어가면 반론 프레임이 0바이트에 온다(14.5의 다른 프롬프트와 같다; 가짜 모델 환경에서는 일어나지 않는다).
- 호스티드 CI는 돌리지 않았다. 로컬 검증이 CI와 같은 명령을 따랐을 뿐이다.
