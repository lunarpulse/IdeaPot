---
title: '자동 질문 경로: 명시적 시작과 AI가 구성원에게 내는 관점별 질문'
type: 'feature'
ticket: '5'
created: '2026-12-05'
status: 'built'
baseline_revision: '1ee7718fb232d75a170a5f339decfd30c5b24585'
route: 'full'
route_source: 'auto'
risk: 'high'
review: 'quick'
review_source: 'pinned'
lenses_ran: ['quick']
review_loop_iteration: 0
followup_review_recommended: false
context: ['/mnt/build/wt-ideapot-epic14/CONVENTIONS.md']
warnings: []
deferred: []
---

<intent-contract>

## Intent

예산이 설정된 소유자 전용 AI 세션에서만 사람이 자동 질문을 명시적으로 시작한다. AI가 요청자의 관점과 전문성에 맞는 다음 질문을 하나씩 제안한다. 현재 권한의 답으로 해결할 수 있는 질문은 재사용 판단으로 먼저 검토하고 다시 보내지 않는다. 시작, 열린 질문, 응답, 소진·중단은 비공개이며 사람이 명시적으로 별도 채택하기 전에는 이해 확인 질문 집합, 이해 정렬, 입장 또는 동의와 무관하다.

## Boundaries & Constraints

- `tickets.toml:50–60`, E4/E5, CAP-9/10, AD-8/9/10, D78–79. 서버가 확인한 세션 소유자, 현재 사안 접근·데이터 처리 승인, 양수 한도가 필요하다. 재생한 클라이언트 요청·복구·브라우저 연결 해제는 새 시작이 아니다. 헤더/구독/저장 없는 진행 신호에 단계·경과 외의 내용/식별자가 없다.
- **사용자 승인 (2026-12-05, 체크포인트 응답 `budget=ad10`): AD-10 적용.** 자동 및 수동으로 요청한 모든 실제 모델 호출은 같은 유한 세션 한도에서 고유 호출 ID마다 시작 직전 1회 원자 차감한다. 호출이 시작된 뒤 제공자가 실패하거나 결과를 기록하지 못해도 차감은 유지한다. 인가·한도·입력 오류 등 호출 전 거절은 차감하지 않는다. 12.x 회고 A11의 수동 성공 시 차감 권고를 채택하지 않는다. 먼저 14.4를 검증하고 닫는다.
- 자동 진행의 대기와 진행, 종료/소진을 오해하지 않게 닫힌 코드와 카탈로그로 처리한다. 모델이 내는 질문의 대상은 인증된 소유자 한 명으로 고정하고 언급된 관련 구성원은 맥락 권한을 넘지 않는다. 질문·답·개인 한도는 다른 구성원, 알림, 공용 projection에 제공하지 않는다.
- 후속 엔트리 경계: 14.9가 자기 질문·하위 호출·소진 시 다음 확인 대상과 새 명시 시작 규칙 검증. 14.6이 버전 있는 정책 / S-12와 S-03 일치. 여기서 별도 역할의 하위 에이전트나 자동 재개, 파일럿 한도 숫자는 만들지 않는다.

## I/O & Edge-Case Matrix

| 입력 또는 상태 | 기대 동작 |
|---|---|
| 소유자의 명시 시작, 현재 권한·유한 예산 | durable `run_id`, 사람에게 기다리는 이유와 수신 범위, 모델 진입 전에 해당 policy admission 완료 |
| 타인·권한 철회·정책 없음·한도 소진 | 내용/예산을 유출하지 않는 닫힌 거절 또는 미해결 중단; 새 provider 호출 없음 |
| 마지막 한 회를 경쟁하는 서로 다른 명령 | 기대 세션 버전의 단일 원자 debit/admission; 쟁탈 실패 명령은 provider에 들어가지 않음 |
| 동일 명령·응답 불명 | 기존 run/result 재확인, 새 provider 호출/비용 없음. 이미 전달됐을 수 있는 호출은 실패·불명으로 남기고 자동 재발송 금지 |
| 재사용 가능 답 | 기존 4.3 범위·출처·현재성 재확인; 질문을 반복하지 않으며 사람 이해를 추론하지 않음 |
| 모델이 질문을 반환, 응답 없음 | 1개 비공개 질문과 실제 이유·범위, 미해결. 사람의 질문 집합·이해·입장·동의에 기록 없음 |

</intent-contract>

## Code Map

- `domain/src/ai_session.rs`, `application/src/ports/persistence.rs`: call ID/idempotency, budget CAS, run state와 output build. 기존 이벤트/정본 타입 가중과 역사 재생 검증.
- `application/src/services/{ai_session,breadth_depth,wording_clarification,claim_drafts}.rs`: 현재 provider 진입점 5개, 승인 전후 guarding, 에러와 차감 원인. 기존 전문가 요청은 이 세션 한도를 포함해야 한다.
- `application/src/services/reuse_candidates.rs`: 현재 접근 가능하고 stale하지 않은 기존 답만 후보로 판단; 의미를 추정해 질문을 해결했다고 하지 않는다.
- `wire/src/progress.rs`, `web/src/{job_progress,private_facilitator}.rs`, 양쪽 카탈로그: 닫힌 진행/실패와 owner projection; 새 run의 진행과 human workflow는 별개.

## Tasks & Acceptance

- [ ] Domain call lifecycle: independent server `call_id` linked to root command and optional run. Admission emits one explicit budget event and existing exhaustion as needed; output commits link to admission without debiting again, including last slot. Keep legacy decoders/canonical history and expert dispatch cost.
- [ ] Transaction admission: shared `CommitPort` expected session/context versions and scoped current approval position, durable separate admission and result receipts. Replicate the narrow approval check under the existing memory/PG/Turso write barriers. Fail closed when the admission or dispatch outcome is uncertain. No global event fence for irrelevant activity.
- [ ] Move five existing model entry points to the same admission path. Recheck authorized inputs and applicable approval before entry and before visible result; no second provider dispatch to repair storage. Distinguish post-start conflicts/failures and unknown outcomes in both catalogs.
- [ ] Implement explicit private run start, owner answer, read and stop. One unresolved question per run; a durable answer may permit the next question in an active run, but must not restart an exhausted/ended run. Reuse only fresh/authorized 4.3 exact-question eligible sources; changed context does not count as an answer. Model does not record human states.
- [ ] Reuse the 14.2 stage framing and owner-only result read with private reason, recipient, scope and unresolved/exhausted indicators. Share, expert or ordinary prompt history must not consume these run outputs. UI reset must drop protected private state if access is lost.
- [ ] Add deterministic acceptance in app/domain + common ledger conformance for all three adapters, and two-member local PG/Turso browser evidence. Verify one actual provider entry with one unit under distinct command IDs, exact replay/restart, no write before valid authorization, failure retains debit, no others' progress or human-state writes.

## Implementation Notes

- **호출 입장(`call_model`)**: 다섯 수동 작업(개인 질문, 요약, 깊이·폭 점검, 표현 제안, 주장 초안)과 자동 질문이 `crates/application/src/services/model_admission.rs` 한 경로로 들어간다. 입장 커밋(`ModelCallAdmitted`, 마지막 한 회면 `QuestionBudgetExhausted`까지)이 성공한 뒤에만 공급자를 한 번 부르고, 입장 뒤의 오류는 모두 차감된 변형(`CallInterrupted`·`CallConflict`·`CallDenied`·`CallUnavailable`)이다. 같은 입장 키가 이미 있으면 다시 보내지 않는다.
- **승인 위치 두 개**: `EvidenceUsed.authorization_position`은 호출이 시작될 때의 승인 위치로 남고, 결과 커밋의 `TopicSnapshotGuard::approval_only`는 직전 재판독 위치(`result_approval_position`)로 지킨다. PG·Turso 커밋은 `DataProcessingApproved` 이벤트 유형만 대상으로 가드한다.
- **자동 질문 기록**: 질문 본문은 질문 콘텐츠, 이유는 답 콘텐츠이고 `EvidenceUsed.purpose`가 `automatic-question`이라 `split_automatic_question_outputs`가 `turns`에서 분리한다. 열람은 세 저장소가 같은 `AutomaticRunsFold`로 접고, `present_automatic_runs`가 소유자에게만 내보낸다. 출처가 철회·상실된 질문은 본문·이유·답을 비우고(재귀 계보 포함) 답할 수 없다.
- **Conformance 분리**: 입장·자동 실행 계약은 `run_model_admission`의 자체 시험(`model_admission_conformance`, 메모리·PG·Turso)이고 `cargo xtask conformance`가 `<backend>.model-admission.txt`도 바이트 단위로 비교한다. 기존 스위트 미래가 Turso 시험 스레드 스택 여유를 넘어 `persistence::run`이 호출자 스택 밖에서 박싱한다.
- **CI 동등 검증에서 찾아 고친 것**(범위가 좁은 게이트가 빠뜨린 것): `clippy --workspace --all-targets -D warnings`의 `large_enum_variant`(`JobOutcomeWire`·`ProgressFrameWire`, 이유를 적은 국소 allow)와 도메인 시험의 `expect`; 14.3·14.4 잔재인 `write!` 개행, 불필요한 `vec!`, `crates/application/tests/notifications.rs`의 `proposal_origin`, `crates/server/tests/topic_detail_access.rs`의 실행 필드, `crates/server/tests/sharing_access.rs`의 새 이벤트 arm.
- **브라우저 시험**: 새 스펙의 동기화 세 곳(소진 상태에서 `openSession`의 활성 버튼 전제, 마지막 답의 도착 대기, 새로고침 뒤 독립 스트림 재무장)을 고쳤다. 호스티드 CI는 건드리지 않았다.
- **문서**: `CONVENTIONS.md`의 차감 규칙("성공한 뒤에만 차감")을 승인된 AD-10(입장 시 차감, 시작한 호출은 유지)으로 고치고, 차감된 실패가 명령 ID를 비운다는 규칙을 덧붙였다. `README.md`의 e2e 목록에 새 스펙이 있다.
- **브라우저 게이트가 찾은 단순 보기 위반**: `work-mode.spec.ts:94`가 단순 보기에서 쓰기 컨트롤을 찾았다. 14.4 런타임 이미지에서 같은 실패를 재현해 14.4 잔재임을 확인했다. 주장 초안의 출처 선택(`crates/web/src/claim_drafts.rs`)이 `WriteRegion` 밖에 있었다. 같은 규칙이 14.5의 답 입력(`crates/web/src/automatic_questions.rs`)에도 빠져 있어 둘 다 `WriteRegion`로 감쌌다(숨겨지되 마운트는 유지, 초안은 보존).

## Plan Change Log

## Review Triage Log

### 2026-12-05 — Review pass
- verdicts: 4 findings — high 0, medium 1, low 3, false 0, maybe-false 0
- findings:
  - `[medium]` `[patch]` 계속되는 run이 입장 전 확정 거절 뒤에도 `Generating`으로 남음(`crates/application/src/services/automatic_questions.rs`의 `generate`) — 확인: 입장 전 거절 가운데 주제 버전 변경만 run을 끝내고, 웹은 확정 거절(`REQUEST_DENIED`·`REQUEST_CONFLICT` 등)의 명령을 버려 이어갈 수단이 없다. 고침: `generate`가 계속 run의 확정 거절(`NotFound`·`Unauthenticated`·`Denied`·`BudgetExhausted`·`Conflict`·`Invalid`)에 run을 `Interrupted`로 닫고, 회귀 시험 `a_refusal_for_good_before_the_next_call_ends_the_continuing_run_as_interrupted`을 더했다.
  - `[low]` `[reject]` 재사용 답 판단 뒤의 커밋이 그 출처의 스트림을 고정하지 않음 — 사실이지만 판단과 커밋 사이의 수 밀리초 경쟁이고, run은 "이미 있는 답으로 해결됨" 깃발만 달아 본문도 사람 기록도 남기지 않는다. 일상에서 만나기 어렵고 출처 스트림을 커밋 고정에 묶는 일은 직접 수정 범위를 넘어서 기각하고 잔여 위험으로 적었다.
  - `[low]` `[patch]` 답 작업이 모델·질문 한도·입력 예산을 미리 요구해 handler의 "호출 없는 답 기록" 경로를 막음(`crates/web/src/routes.rs`) — 고침: 시작 작업만 세 가지를 요구하고, 답은 호출이 필요할 때 handler가 거절한다.
  - `[low]` `[patch]` 재사용된 질문을 미답변으로 그림(`crates/web/src/automatic_questions.rs`) — 고침: `reused`를 답변됨으로 세어 상태 표시와 "답을 기록할 수 있다" 문구를 내지 않는다.

## Verification

- 유한 한도 미설정, 동일/다른 call ID, 동시 마지막 한도, 답 없음, reuse 안전성, provider 실패 및 정착된 차감 여부를 application과 메모리·PG·Turso 공통 conformance로 검증.
- fake 단계 모델로 2인 로컬 PG/Turso Compose: 시작 전 상태와 사람 명시 시작, 한 번씩의 질문·이유·공개 범위, 소진, 무응답 미해결, 타인에 텍스트/잔여/알림 무노출, 사람 기록 부재. hosted CI 없음.

## Auto Run Result

Status: built

### 구현 요약

- 소유자가 개인 AI 패널에서 명시적으로 시작하는 자동 질문 run(도메인 `crates/domain/src/automatic_questions.rs`, 서비스 `crates/application/src/services/automatic_questions.rs`, 웹 `crates/web/src/automatic_questions.rs`, e2e `e2e/automatic-questions.spec.ts`). 시작·질문·답·소진·중단은 세션 비공개이고, 사람의 이해 확인 질문 집합·이해 정렬·입장·동의에는 어떤 기록도 남기지 않는다.
- 승인된 AD-10에 따라 모든 실제 모델 호출(수동 5종과 자동 질문)이 `crates/application/src/services/model_admission.rs`의 `call_model` 한 경로로 들어가고, 고유 호출 ID마다 시작 직전 세션 한도에서 1회 원자 차감된다. 시작한 호출의 실패는 차감을 유지하고(`CallUnavailable`·`CallConflict`·`CallDenied`), 불명 결과(`CallInterrupted`)만 같은 명령으로 재확인한다. 입장 전 거절은 무료다.
- 결과 커밋은 직전에 다시 읽은 데이터 처리 승인 위치를 커밋 가드(`TopicSnapshotGuard::approval_only`)로 지키고, PG·Turso 어댑터가 같은 좁은 검사를 쓰기 장벽 안에서 재현한다.
- 메모리·PG·Turso가 같은 run 접기(`AutomaticRunsFold`)와 입장 계약 conformance(`model_admission_conformance`, `cargo xtask conformance`가 두 사본을 바이트 단위로 비교)를 공유한다.

### 변경 파일

- 도메인: `crates/domain/src/ai_session.rs`(`ModelCallAdmitted`·`ModelCallOutputRecorded`, 호출 종류, 입장 결정과 출력 연결), `crates/domain/src/automatic_questions.rs`(run 이벤트·상태·결정), 시험 `crates/domain/tests/{ai_session,ai_session_golden,automatic_questions}.rs`, `crates/domain/src/lib.rs`.
- 애플리케이션: `crates/application/src/services/model_admission.rs`(입장 관문), `crates/application/src/services/automatic_questions.rs`(시작·답·정지·생성·재사용·제시), `crates/application/src/services/{ai_session,breadth_depth,wording_clarification,claim_drafts}.rs`(같은 입장 경로로 이동), `crates/application/src/services/{ai_impact,reuse_candidates,context_assembler,expert_request,mod}.rs`, `crates/application/src/ports/{ai_session,automatic_questions,persistence,mod}.rs`, `crates/application/src/lib.rs`, testkit(`crates/application/src/testkit/conformance/persistence.rs`, `…/persistence/model_admission_guard.rs`, `crates/application/src/testkit/commit_memory.rs`), 애플리케이션 시험 열여덯 파일(`crates/application/tests/automatic_questions.rs` 포함).
- 어댑터: `crates/adapters/src/pg/topic_store.rs`, `crates/adapters/src/turso/{commit,topic_store}.rs`(승인 가드, run 접기, 입장 투영), `crates/adapters/src/llm.rs`(자동 질문 응답 스키마), 시험 `crates/adapters/tests/{llm_mock,pg_ai_session,pg_persistence_conformance,pg_understanding,pg_workbench,turso_persistence_conformance}.rs`.
- 와이어·서버: `crates/wire/src/{lib,progress}.rs`, `crates/wire/tests/envelope_round_trip.rs`, `crates/server/src/test_model.rs`, 서버 시험 `crates/server/tests/{ai_jobs_progress_access,ask_progress_access,attention_access,breadth_depth_access,expert_request_access,individualized_questions_access,sharing_access,topic_detail_access,wording_clarification_access}.rs`.
- 웹: `crates/web/src/automatic_questions.rs`(새), `crates/web/src/{routes,job_progress,private_facilitator,assistant_forms,form,machine_text,breadth_depth,claim_drafts,wording_suggestions,lib}.rs`, `crates/web/src/i18n.rs`, `crates/web/src/i18n/{en,ko}.rs`.
- e2e·문서·도구: `e2e/automatic-questions.spec.ts`(새), `e2e/support.ts`, `e2e/progress-{all-jobs,tracer}.spec.ts`, `e2e/playwright.config.ts`, `README.md`, `CONVENTIONS.md`, `xtask/src/main.rs`, 이 계획 파일.

### 리뷰 결과

- Quick 렌즈가 보고한 4건: 패치 3건(medium 1건 — 계속되는 run이 입장 전 확정 거절 뒤에도 `Generating`으로 남음, 회귀 시험 추가; low 2건 — 답 작업의 과도한 사전 점검, 재사용된 질문의 미답변 표시), 기각 1건(low — 재사용 출처 스트림의 커밋 고정 누락, 이유는 Review Triage Log). 패치한 등급별 건수: medium 1, low 2.
- 연기한 항목: 없음(`deferred: []`).
- 렌즈 밖에서 게이트가 찾아 고친 것: 단순 보기에서 주장 초안 출처 선택(14.4 잔재)과 14.5 답 입력이 보이던 것(둘 다 `WriteRegion`로 감쌈).

### 후속 리뷰 권고

false — 이번 패스에서 패치한 항목은 high 없이 medium 1건, low 2건이다.

### 수행한 검증

- 패치 뒤 나무에서 `clippy --workspace --all-targets --features ideapot-adapters/pg -- -D warnings`, wasm clippy, `cargo test --workspace`(Turso conformance 포함), application·application-callers·server-jobs·fake-model·web 게이트, `cargo fmt --check` 통과. 기록은 `/mnt/build/ideapot-epic14.5-evidence.fO9AbzAE/scoped-summary.tsv`(`-review`, `-final` 행).
- 입장 계약과 run 열람이 메모리·PostgreSQL·Turso에서 같은 사본을 냈다(`memory-model`·`pg-model`·`turso-model`, `cargo xtask conformance`).
- `cargo xtask verify`(ALL GUARDS PASSED), `cargo xtask check-license-headers`(PASS).
- 브라우저(패치를 반영해 다시 빌드한 런타임, 로컬 Compose, 개인 세션 42개 스펙): PostgreSQL 141통과·0실패, Turso 141통과·0실패. `e2e/automatic-questions.spec.ts`와 단순 보기의 `e2e/work-mode.spec.ts`가 두 저장소에서 모두 통과한다. 기록은 `/mnt/build/ideapot-epic14.5-evidence.fO9AbzAE/full/`(`browser-summary.tsv`, `pg.log`, `turso.log`).

### 잔여 위험

- 재사용 출처의 신선도는 판단 시점에만 확인되고 출력 커밋의 스트림 고정에는 들어가지 않는다(수 밀리초 경쟁, 표시 전용 깃발, 사람 기록 없음).
- 호스티드 CI(GitHub)는 돌리지 않았다. 로컬 검증이 CI와 같은 명령을 따랐을 뿐이다.
- 자동 질문의 실제 사용(두 명 이상의 실제 구성원, SM-C1)은 14.10의 HITL 몫이다.
