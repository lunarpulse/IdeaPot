---
title: '8.24 AI 명령 영수증에 답변과 요약 본문을 남기지 않는다'
type: 'bugfix'
ticket: '24'
created: '2026-12-18'
status: 'done'
baseline_revision: '48883bd9faef00c7aa52e4fcc75501b575e02bca'
route: 'full'
route_source: 'auto'
risk: 'high'
review: 'thorough'
review_source: 'pinned'
lenses_ran: ['blind-hunter', 'edge-case-hunter', 'verification-gap', 'intent-alignment']
review_loop_iteration: 0
followup_review_recommended: true
context:
  - '{project-root}/CONVENTIONS.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-audit-and-deletion/story-untitled-15-plan.md'
warnings: []
deferred:
  - summary: >-
      A non-withheld output whose content body is missing or not valid JSON makes a replay fail with Storage (CallInterrupted after the commit); no test drives that branch.
    evidence: |-
      present_result in crates/application/src/services/ai_session.rs maps content.get(..) == None and a parse error to AiSessionCommandError::Storage. The ai_session.rs Content test double always returns a valid body and the ai_receipt scenario only removes bodies of withheld outputs, so neither reaches the branch. A test needs a content store that answers None for a non-withheld output.
    location: >-
      crates/application/src/services/ai_session.rs:present_result
    severity: low
---

<intent-contract>

## Intent

**Problem:** 개인 질문(`AskQuestion`)과 공유 요약(`ComposeSummary`)은 모델의 답변 전체를 두 번 저장한다. 한 번은 `topic_content`의 본문 행이고, 한 번은 멱등 영수증 `command_idempotency.result_bytes` 안의 `AiSessionResult.answer`다. 삭제는 본문 행만 지우고 확인하므로 요청이 `confirmed`가 된 뒤에도 영수증 바이트와 그 뒤의 DB 백업에 답변 평문이 남는다(DEL-01/S1/A1, `deferred-work.md` 8.11 절의 "어떤 서비스도 영수증에 답을 쓰지 않는다"는 기록도 틀리다).

**Approach:** 새 영수증은 출력 참조(`ContentRef`)만 담고 답변은 명령을 다시 보낼 때 현재 독자의 권한으로 본문을 읽어 복원한다. 이미 저장된 본문 포함 영수증은 시작할 때(PG 마이그레이션, Turso 마이그레이션) 같은 형태로 바꾸고, 본문 삭제(`erase`)도 해당 출력의 본문 포함 영수증을 같은 트랜잭션에서 바꾸며, 읽기 확인(`read_back`)은 본문 포함 영수증이 남았거나 읽지 못하면 제거로 인정하지 않는다.

## Boundaries & Constraints

**Always:**
- 같은 명령 재전송은 전환 전·후 모두 같은 `session_id`·`topic_id`·`remaining`·`facilitation_mode`·커서와, 허용된 독자에게는 원래 답변을, 삭제가 요청된 출력에는 가려진 답변(`ModelAnswer::withheld()` + 현재 독자가 볼 사유)을 돌려주고, 모델 호출·이벤트·본문 행을 늘리지 않는다.
- 새 영수증 바이트에 `answer` 키가 없고 `output`(content_id, version)이 있다. 다른 AI 명령(breadth/depth·wording·claim draft·automatic·open·insight·limit·resume)의 영수증 형식은 바꾸지 않는다.
- 전환은 영수증의 `session_id`·`topic_id`·`remaining`·`facilitation_mode`·`cursor`를 보존하고 `answer`만 `output`으로 바꾼다. 출력 참조는 그 영수증이 커밋한 이벤트(`QuestionAnswered.answer` 또는 `SummaryComposed.output`, 정확히 하나)에서 읽는다. 하나로 정해지지 않는 본문 포함 영수증은 추측하지 않고 마이그레이션·`erase`·확인을 실패시킨다.
- 삭제 전에 본문 행을 지울 때(`erase`)는 같은 참조를 가리키는 본문 포함 영수증만 바꾼다. 무관한 영수증의 바이트는 그대로다.
- 동작 변경은 AskQuestion·ComposeSummary 영수증과 그 삭제 확인에 한정한다. 이벤트·본문 행·`AiSessionResult` 공개 모양은 바꾸지 않는다.

**Never:**
- 영수증을 통째로 지우거나 `result_bytes`를 비우지 않는다(멱등·커서·같은 식별자를 잃는다).
- 본문 포함 영수증을 새 코드가 계속 쓰지 않는다: 새 쓰기는 항상 참조만 쓴다. (이전 형식의 읽기는 아직 전환되지 않은 DB를 위한 것이며, 전환 뒤에는 도달하지 않는다.)
- 다른 티켓(8.25~8.34)의 일을 하지 않는다. 문서·deferred-work는 틀린 주장만 고친다.

## I/O & Edge-Case Matrix

| Scenario | Input / State | Expected Output / Behavior | Error Handling |
|----------|--------------|---------------------------|----------------|
| 새 질문 영수증 | 실제 `ask_question`, 표식 M1이 든 모델 답 | 영수증 바이트에 M1 없음, `output`=답변 ref; 첫 호출과 같은 재전송은 M1이 든 같은 결과 | 저장 오류는 기존대로 `Storage`/`CallInterrupted` |
| 새 요약 영수증 | 실제 `compose_summary`, 표식 M2 | 영수증에 M2 없음, 재전송 같은 결과 | 위와 같음 |
| 이전 형식 영수증 | `answer` 본문을 담은 AskQuestion·ComposeSummary 영수증 | 전환 전 재전송도 같은 결과; 시작 전환 뒤 바이트에 본문 없음·재전송 같은 결과 | 출력 참조를 정할 수 없으면 전환 실패 |
| 삭제 요청 뒤 재전송 | 원본 삭제 요청 후 같은 명령 | 가려진 답변, 모델·이벤트 불변 | — |
| 삭제 후 | 요청 → `erase` | 본문 행과 영수증 바이트 어느 쪽에도 M1·M2 없음(전체 열 검색) | — |
| 남은 구형 영수증 | 삭제 뒤 본문 포함 영수증이 되살아남(구 바이너리) | 읽기 확인이 `StillStored`/`TextsNotRemoved`, 재시도 `erase`가 바꾼 뒤 완료 | 속성을 못 정하면 `Unreadable` |
| 무관한 영수증 | 다른 토픽·다른 출력의 영수증 | 바이트 그대로, 재전송 같은 결과 | — |

</intent-contract>

## Code Map

- `crates/application/src/services/ai_session.rs` -- `ask_question_with_progress`(영수증 쓰기 ~778-815, 재생 ~340-350, 커밋 뒤 ~823), `compose_summary_with_progress`(~1405-1460, 재생 ~1015-1025), `decode_result`, `present_result`(현재 독자의 `AiImpact`로 본문 가림). 영수증 쓰기를 참조만으로 바꾸고, 읽기(`present_result`)가 `ContentStorePort`로 본문을 복원한다.
- `crates/application/src/services/answer_receipt.rs` (새) -- 저장 영수증 형태 `AnswerReceipt`(`answer`는 이전 형식 읽기 전용, `output`), `holds_answer_body`, `into_reference`, 커밋된 이벤트에서 출력 참조를 찾는 순수 함수. `lib.rs`가 어댑터·testkit이 쓰도록 내보낸다.
- `crates/application/src/ports/persistence.rs` -- `ContentEraserPort`: `erase`가 해당 영수증도 바꾼다는 계약, 새 `answer_receipt_bodies(&[ContentRef]) -> Result<Vec<ContentRef>, PortError>`.
- `crates/application/src/services/content_erasure.rs` -- `read_back`이 `answer_receipt_bodies`를 확인(남았으면 `StillStored`, 오류면 `Unreadable`); `recovery_erasure.rs`·`deletion_completion.rs`는 `read_back`을 그대로 쓴다.
- `crates/application/src/testkit/commit_memory.rs` -- 메모리 `ContentEraserPort` 구현과 전환 함수.
- `crates/adapters/src/pg/topic_store.rs`(`erase` ~810), `crates/adapters/src/pg/migrate.rs`(`migrate`·`migrate_membership_receipts` 패턴) -- PG 전환·`erase`·확인.
- `crates/adapters/src/turso/commit.rs`(`erase` ~687), `crates/adapters/src/turso/mod.rs`(`migrate` 끝, `legacy_upgrade::upgrade` 뒤) -- Turso 전환·`erase`·확인.
- 이벤트 해독: PG `pg/ledger.rs::decode_recorded_row`, Turso `turso/ledger.rs::decode`. 영수증의 `sequence_numbers`(PG `bigint[]`, Turso JSON 텍스트)로 이벤트 행을 읽는다.
- `crates/application/src/testkit/conformance/persistence.rs`(`PersistenceHarness`, `run_material_deletion`), `.../material_deletion/erasure.rs`(`pass`, `Faulty`) -- 공용 시험 장치. 새 공용 시나리오 `ai_receipt`는 `testkit/conformance/persistence/ai_receipt.rs`.
- 시험 실행기: `crates/adapters/tests/pg_persistence_conformance.rs`, `crates/adapters/tests/turso_persistence_conformance.rs`, `crates/application/tests/persistence_conformance.rs`(메모리). 새 시험 이름은 `ai_receipt...`.
- 건드리지 않음: 다른 AI 명령 서비스, `AiSessionResult` 공개 모양, wire.

## Tasks & Acceptance

**Execution:**
- [x] `crates/application/src/testkit/conformance/persistence.rs`, `.../persistence/ai_receipt.rs`(새), 세 실행기 -- 먼저 실패하는 공용 시나리오 `ai_receipt` 작성 -- 아래 AC를 PG·Turso·메모리에서 현재 코드로 실패시킨다. 실제 `ask_question`/`compose_summary`(표식이 서로 다른 모델 답), 영수증 바이트·전체 열 검색 장치는 `PersistenceHarness`의 기본값이 panic하는 훅(영수증 읽기·덮어쓰기, 표식 보유 열 찾기, 저장 데이터 시작 전환)으로 백엔드별로 구현한다.
- [x] `crates/application/src/services/answer_receipt.rs`(새), `lib.rs`, `services/mod.rs` -- 저장 영수증 형태와 순수 변환 -- 단위 시험 포함(이전 형식 파싱, `into_reference` 보존, 출력 참조 선택 규칙).
- [x] `crates/application/src/services/ai_session.rs` -- 영수증은 참조만 쓰고, 재전송·커밋 뒤 결과는 `present_result`가 본문을 읽어 복원 -- 삭제 요청된 출력은 본문을 읽지 않고 가린다.
- [x] `crates/application/src/ports/persistence.rs`, `services/content_erasure.rs`, 모든 `ContentEraserPort` 구현·시험 대역(`Faulty`, `FlakyText`, `BlindUploads`, `deletion_progress.rs`의 `Faulty`) -- `answer_receipt_bodies` 추가, `erase`의 영수증 전환, `read_back` 확인.
- [x] `crates/adapters/src/pg/topic_store.rs`, `pg/migrate.rs` -- PG 전환·`erase`·확인.
- [x] `crates/adapters/src/turso/commit.rs`, `turso/mod.rs` -- Turso 전환·`erase`·확인.
- [x] `crates/application/src/testkit/commit_memory.rs` -- 메모리 전환·`erase`·확인.
- [x] `_bmad-output/initiative-ideapot-shared-context/deferred-work.md` -- 8.11 절의 틀린 문장을 고치고 8.24 절을 기록한다.

**Acceptance Criteria:**
- Given 실제 질문 명령이 표식 M1을, 요약 명령이 표식 M2를 답에 담아 커밋됐을 때, when 두 영수증의 저장 바이트를 읽으면, then 둘 다 M1·M2를 담지 않고 출력 참조만 담는다.
- Given 같은 두 명령, when 같은 명령 id로 다시 보내면, then 같은 session_id·cursor와 원래 답(M1/M2)을 받고 모델 호출 수·이벤트 수·본문 행 수가 그대로다.
- Given 이전 형식(본문 포함) 두 영수증, when 전환 전에 재전송하면 같은 결과를 받고 시작 전환 뒤에는 바이트에 본문이 없으며 재전송 결과가 전환 전과 같다.
- Given 원본 삭제 요청, when 같은 명령을 재전송하면, then 가려진 답변을 받고 모델·이벤트·본문이 늘지 않는다.
- Given 삭제 요청 뒤 `erase`, when DB의 모든 텍스트·바이트 열을 검색하면, then M1·M2가 어디에도 없고 무관한 출력의 영수증 바이트는 그대로다.
- Given 삭제 뒤 구형 영수증이 다시 있을 때, when 완료를 평가하면, then `texts-not-removed`이고 같은 `erase`를 다시 돌리면 영수증이 전환돼 완료 평가가 그 사유를 내지 않는다. 읽기 확인 자체가 실패하면 완료가 아니다.
- Given 두 DB 모두에서 `cargo test -p ideapot-adapters --features pg --test pg_persistence_conformance ai_receipt -- --include-ignored`와 `cargo test -p ideapot-adapters --features turso --test turso_persistence_conformance ai_receipt`, when 실행하면, then 통과한다.

## Implementation Notes

full 경로. 구현은 하위 `omp -p` 에이전트(편집 전용)가 두 단계로 했다: 1단계 실패 시험(공용 시나리오 `ai_receipt`와 세 실행기, 하네스 훅 `answer_receipts`·`overwrite_receipt`·`holders_of`·`upgrade_stored_receipts`)을 현재 코드에 대해 먼저 돌려 세 백엔드 모두 단언 (1)에서 실패함을 확인한 뒤, 2단계로 수정을 했다. 컴파일·서식·시험은 오케스트레이터가 실행했다.

- 결정: 저장 영수증 모양 `AnswerReceipt`는 새 쓰기에 `output`만 쓰고 `answer`는 아직 전환되지 않은 DB의 이전 형식 읽기용이다(전환 뒤에는 도달하지 않음). 복원은 `present_result`가 현재 독자의 `AiImpact`로 한다: 가려진 출력은 본문을 읽지 않고 `ModelAnswer::withheld()`, 아니면 `ContentStorePort::get`.
- 결정: 본문 포함 영수증의 출력 참조는 영수증의 `sequence_numbers`로 읽은 이벤트에서 `QuestionAnswered.answer` 또는 `SummaryComposed.output` 정확히 하나로 정한다(`committed_output`). 정하지 못하면 PG·Turso 마이그레이션, `erase`, `answer_receipt_bodies`가 실패한다(추측하지 않음).
- 결정: PG는 `migrate()`의 내구 식별자 보강 뒤 한 트랜잭션에서, Turso는 `migrate`의 `legacy_upgrade::upgrade` 뒤에서 모든 본문 포함 영수증을 전환한다. `erase`는 같은 트랜잭션에서 지우는 참조의 영수증만 전환하고, `read_back`은 `answer_receipt_bodies`가 남은 영수증을 보이면 `StillStored`, 읽거나 정하지 못하면 `Unreadable`로 본다.
- 건드린 기존 시험: `objection_impact.rs`(저장 영수증이 `answer`를 갖지 않고 `output`이 그 턴의 답변 참조임을 확인), `ai_session.rs`의 `Content` 대역(이제 답변 본문을 읽으므로 유효한 `ModelAnswer` JSON을 돌려준다).
- 놀람: PG `migrate()`의 future는 `async_trait` 경계에서 `Send`임을 증명하지 못해(`implementation of Send is not general enough`) PG 하네스 훅은 별도 스레드·런타임·풀에서 `migrate`를 돌린다(풀은 연 런타임에 묶인다).
- 증거(1단계 실패): 메모리·Turso·PG 모두 `ai_receipt: (1) the AskQuestion receipt holds the answer text receipt-marker-m1-4f1c7d2a`로 실패했다. 변이 확인(임시, 되돌림): `read_back`의 영수증 확인을 빼면 단계 (6)이, 재생에서 `withholds` 판정을 끄면 단계 (5)가 실패했다.
- 검토 뒤 보강: 접두 SQL 필터를 `"answer"` 키 포함으로 넓혔고(공백이 다른 형식도 선택), 단계 (6b)(무관한 구형 영수증이 `erase`에 그대로 남음)와 (7)(출력을 정할 수 없는 영수증은 `erase`·확인을 실패시키고 아무것도 바꾸지 않음), `Fault::FailReceiptScan`(영수증 확인만 실패하면 `Unreadable`)을 더했다.

## Plan Change Log

## Review Triage Log

### 2026-12-18 — Review pass
- verdicts: 39 findings (blind 12, edge 12, verification-gap 3 + other 2, intent-alignment 10) — high 0, medium 4, low 22, false 13, maybe-false 0 — 아래 행 중 중복(같은 원인)은 첫 행에 설명하고 나머지는 `dup`으로 표시했다.
- reviewer note: 네 렌즈 모두 `omp -p` 하위 프로세스(읽기 전용 도구 read/grep/glob, 문맥 없음)로 한 번에 띄워 끝까지 기다렸다.
- findings:
  - `[low]` `[patch]` blind 1: SQL 접두 필터가 정확한 바이트 `"answer":{`만 선택 — 공백이 다른 JSON의 이전 영수증은 전환·삭제·확인에서 빠진다. 같은 모양은 항상 `serde_json::to_vec`(압축형)이 썼지만 직접적 교정이라 PG·Turso 필터를 `"answer"` 키 포함으로 넓혔다(`holds_answer_body`가 최종 판정).
  - `[false]` `[reject]` blind 2: `into_reference`가 `AnswerReceipt`로 왕복해 이전 `answer`가 오늘의 `ModelAnswer`가 아니거나 모르는 필드가 있으면 실패·유실 — 이전 형식의 재생이 이미 같은 `ModelAnswer` 파싱을 하고(`decode_result`), 영수증을 쓴 `AiSessionResult`에는 모르는 필드가 없었다.
  - `[low]` `[patch]` blind 3: 출력을 정할 수 없는 영수증 하나가 무관한 `erase`·확인·마이그레이션을 막는다 — 닫힌 실패는 계획의 계약이고(추측 금지), 정상 경로는 영수증마다 이벤트가 정확히 하나라 도달하지 않는다. 그 안전 성질이 시험되지 않았으므로 시나리오 단계 (7)로 고정했다.
  - `[low]` `[reject]` blind 4: 본문이 없는데 `withholds`가 아니면 재생이 `Storage` — 지워진 본문은 모두 삭제 요청에서 파생한 출력이라 `withholds`다(경쟁이 이긴 한 번의 재생만 일시적 `Storage`, 다음 재생이 가림). 보호 가드는 복잡성만 더한다.
  - `[low]` `[reject]` blind 5: `ai_session.rs` 시험의 `Content` 대역이 모든 참조에 같은 답을 준다 — 왕복 충실도는 새 공용 시나리오가 실제 저장소로 확인한다.
  - `[low]` `[patch]` blind 6: `UPDATE`는 오래된 튜플·WAL·백업을 지우지 않는다 — 본문 행 삭제와 같은 성질이고 이 티켓 밖(8.7 백업 제거)이다. `deferred-work.md` 8.24 절에 한 문장으로 적었다.
  - `[false]` `[reject]` blind 7: 재작성 `UPDATE`가 동시 변경을 덮어쓴다 — 영수증은 삽입 뒤 수정되지 않고, 유일한 다른 쓰기는 같은 결과를 내는 같은 전환이다.
  - `[low]` `[reject]` blind 8: 모든 `erase`·확인이 전체 훑기이며 후보마다 이벤트 질의 — 명령 유형과 `"answer"` 키로 줄인 뒤 전환이 끝난 DB에는 후보가 없어 한 번의 읽기다. 파일럿 규모에서 다른 읽기와 같은 비용이며 인덱스·표식은 복잡성만 더한다.
  - `[false]` `[reject]` blind 9: 이벤트 종류·세션이 영수증과 맞는지 확인하지 않는다 — 이벤트는 그 영수증 자신의 `sequence_numbers`에서 읽으므로 항상 그 커밋의 것이다.
  - `[low]` `[reject]` blind 10: 백엔드 간 중복 코드 — SQL·트랜잭션 방언이 달라 공통 부분(`answer_receipt.rs`)만 공유하고 나머지는 기존 PG·Turso 중복 구조와 같다.
  - `[low]` `[patch]` blind 11: 시험 공백(출력을 정할 수 없는 경우, 요약 영수증 재심기, 면제 모드) — 정할 수 없는 경우는 단계 (7), 무관한 구형 영수증 유지는 (6b)로 고정했다. 요약 재심기는 같은 코드 경로, 모드는 `into_reference` 단위 시험이 보존을 확인한다; 나머지(다른 명령 영수증에 답이 없음)는 `answer: None` 리터럴이 구조적으로 고정한다.
  - `[false]` `[reject]` blind 12: 계획 기록이 미완이고 이전 형식 분기가 남는다 — 검토 중 `in-review` 상태의 빈 절은 의도된 중간 상태이며 종료 때 채웠다. 이전 형식 읽기 분기는 전환 전 DB와 기존 시험(`old_receipt_without_follow_up_...`)이 요구한다.
  - `[low]` `[reject]` edge 1: 출처 정보가 없으면 이전 경로는 `stale`을 비우고 새 경로는 채운다 — 커밋된 영수증은 항상 출처가 있어 도달하지 않는다.
  - `[low]` `[reject]` edge 2: 영향 판정과 본문 읽기 사이 삭제 경쟁이 `Storage`를 준다 — blind 4와 같다(`dup`).
  - `[low]` `[reject]` edge 3: 지워졌지만 `withholds`가 아닌 출력 — blind 4와 같다(`dup`); 추적되지 않은 출력은 제거 대상이 아니라 지워지지 않는다.
  - `[low]` `[patch]` edge 4: 무관한 정할 수 없는 영수증이 모든 `erase`를 막는다 — blind 3과 같다(`dup`, 단계 (7)).
  - `[low]` `[reject]` edge 5: 하나의 나쁜 이전 영수증이 시작 마이그레이션을 중단 — 의도된 닫힌 실패(멤버십 영수증 전환과 같은 방식), 정상 경로로는 만들어지지 않는다.
  - `[false]` `[reject]` edge 6: 재작성이 0행을 갱신하거나 오래된 행을 덮어쓴다 — 같은 트랜잭션에서 방금 읽은 행이고 영수증은 지워지지 않는다(blind 7).
  - `[low]` `[patch]` edge 7: `"answer":{` 접두 필터 — blind 1과 같다(`dup`).
  - `[false]` `[reject]` edge 8: `answer` 객체와 `output`이 함께 있는 영수증을 깨끗하다고 본다 — 어떤 코드도 그 모양을 쓰지 않는다(새 쓰기는 `answer`가 없다).
  - `[false]` `[reject]` edge 9: 모르는 필드 유실 — blind 2와 같다(`dup`).
  - `[low]` `[reject]` edge 10: 새 분기가 출처를 무시하고 `impact.present`를 부른다 — edge 1과 같다(`dup`); 전환 전·후 재생 동일은 단계 (3)이 확인한다.
  - `[false]` `[reject]` edge 11: 계획의 "무관한 영수증은 그대로"와 달리 정할 수 없는 영수증이 `erase`를 실패시킨다 — 바이트는 그대로이며(실패는 변경이 없음) 이를 단계 (7)이 고정한다.
  - `[false]` `[reject]` edge 12: 재생이 이제 내용 저장소에 의존한다 — 의도다("현재 독자의 권한으로 출력을 읽는다").
  - `[medium]` `[patch]` verification-gap 1: `read_back`의 `answer_receipt_bodies` 오류가 `Unreadable`이라는 분류를 시험하는 것이 없다(`FailReads`는 `get`에서 먼저 실패) — `Fault::FailReceiptScan`과 `material_deletion`의 단언을 더했다.
  - `[medium]` `[patch]` verification-gap 2: 출력을 정할 수 없는 영수증이 `erase`·확인·전환을 닫힌 채로 실패시키고 아무것도 바꾸지 않는다는 성질이 시험되지 않는다 — 단계 (7)을 더했다(`erase` 실패, 본문·삭제 기록·영수증 바이트 불변, `answer_receipt_bodies` 오류). 전환 마이그레이션의 같은 실패는 하네스 훅이 `expect`라 확인하지 않는다(경로는 `erase`와 같은 함수).
  - `[low]` `[defer]` verification-gap 3: 가려지지 않은 출력의 본문이 없거나 깨진 경우 `Storage`/`CallInterrupted` — 평범한 오류 변환이라 위험이 낮고, 이를 고르는 대역은 `ai_session.rs` 시험 하네스를 더 고쳐야 한다. `deferred`에 기록했다.
  - `[low]` `[patch]` verification-gap other 1: 정할 수 없는 영수증 하나의 폭발 반경이 전역 — blind 3과 같다(`dup`).
  - `[medium]` `[patch]` verification-gap other 2: 시험 대역이 `FailReads`로만 `Unreadable`을 증명한다 — gap 1과 같다(`dup`).
  - `[false]` `[reject]` intent 1: 다른 AI 명령 영수증은 답을 담지 않는다는 주장이 시험되지 않는다 — breadth/depth·wording·claim draft·automatic 서비스의 `AiSessionResult`는 모두 `answer: None` 리터럴로 영수증을 쓴다(`grep`으로 확인).
  - `[false]` `[reject]` intent 2: 허용·차단된 두 독자가 같은 영수증을 동시에 읽는 시험이 없다 — 재생은 세션 소유자만 가능하고(`session_decision`) 허용·차단은 삭제 요청 전·후의 같은 독자 상태다(단계 (2)·(4)).
  - `[low]` `[reject]` intent 3: 이전 형식 영수증을 지금 코드로 합성했다 — 이전 형식은 같은 `AiSessionResult`의 `serde_json` 출력이고 단위 시험 `a_legacy_receipt_parses_...`와 기존 `old_receipt_without_follow_up_...` 시험이 이전 모양을 직접 고정한다.
  - `[low]` `[reject]` intent 4: PG의 열 검색이 text/json/bytea만 본다 — 기존 `pg_no_residual_copies`와 같은 장치이고 다른 열 형식은 본문을 담지 않는다.
  - `[low]` `[reject]` intent 5: 제거 구동이 CLI·웹·복구 경로가 아니다 — CLI·웹·복구가 모두 쓰는 `erase_requested`/`read_back`/`assess`를 직접 실행했다(호출 그래프로 확인).
  - `[medium]` `[patch]` intent 6: "확인 실패"가 시험되지 않는다 — 단계 (7)과 `FailReceiptScan`(gap 1·2와 같다, `dup`).
  - `[low]` `[patch]` intent 7: 무관한 이전 형식 영수증이 `erase`에서 그대로임을 확인하지 않는다 — 단계 (6b)를 더했다.
  - `[false]` `[reject]` intent 8: 실패 시험을 먼저 썼다는 흔적이 diff에 없다 — 1단계 실패 실행(세 백엔드, 단언 (1))을 Auto Run Result에 기록했다.
  - `[low]` `[reject]` intent 9: 문서 편집이 잘려 보인다 — 읽기 쪽의 표시 한계이며 8.11 정정과 8.24 절을 직접 확인했다.
  - `[false]` `[reject]` intent 10: 읽는 면(`AiSessionResult`, 세션 읽기)은 바뀌지 않았다 — 의도다(공개 모양 불변).

## Auto Run Result

**변경 요약.** `AskQuestion`·`ComposeSummary` 영수증은 이제 답변 본문 없이 출력 참조(`output`)만 저장한다. 같은 명령 재전송은 `present_result`가 현재 독자의 권한(`AiImpact::evaluate_for_reader`)으로 본문을 읽어 복원하고, 삭제 요청된 출력은 본문을 읽지 않고 가려진 답을 준다. 본문을 담은 이전 형식 영수증은 PG `migrate()`·Turso `migrate`의 시작 전환이 출력 참조로 바꾸고, `ContentEraserPort::erase`는 같은 트랜잭션에서 지우는 참조의 영수증을 바꾸며, `read_back`은 본문 포함 영수증이 남았거나(`StillStored`) 읽거나 정할 수 없으면(`Unreadable`) 제거로 인정하지 않는다.

**변경 파일.**
- `crates/application/src/services/answer_receipt.rs`(새) — 저장 영수증 모양과 순수 변환(`holds_answer_body`·`into_reference`·`committed_output`), 단위 시험 4개.
- `crates/application/src/services/ai_session.rs` — 영수증은 참조만 쓰고 재생·커밋 뒤 결과를 `present_result`가 복원.
- `crates/application/src/ports/persistence.rs`, `services/content_erasure.rs`, `lib.rs`, `services/mod.rs` — `ContentEraserPort::answer_receipt_bodies`와 `erase` 계약, `read_back` 확인.
- `crates/application/src/testkit/commit_memory.rs` — 메모리 전환·`erase`·확인과 하네스 훅.
- `crates/adapters/src/pg/answer_receipts.rs`(새), `pg/topic_store.rs`, `pg/migrate.rs`, `pg/mod.rs` — PG 전환·`erase`·확인.
- `crates/adapters/src/turso/answer_receipts.rs`(새), `turso/commit.rs`, `turso/mod.rs` — Turso 전환·`erase`·확인.
- 시험: `testkit/conformance/persistence/ai_receipt.rs`(새, 단계 1~7), `persistence.rs`(훅), `material_deletion.rs`(가시성), `material_deletion/erasure.rs`(`Fault::FailReceiptScan`, 대역), 세 실행기(`persistence_conformance.rs`, `pg_persistence_conformance.rs`, `turso_persistence_conformance.rs`), 기존 시험 대역(`deletion_progress.rs`, `recovery_deletion.rs`), 고친 기존 단언(`objection_impact.rs`, `ai_session.rs`).
- `_bmad-output/initiative-ideapot-shared-context/deferred-work.md` — 8.11 절의 틀린 문장 정정, 8.24 절 추가.

**검토 결과.** 패치 12행(medium 4행은 두 원인: 영수증 확인 오류 분류 시험, 출력을 정할 수 없는 영수증의 닫힌 실패 시험; low 8행은 접두 필터 확장, 정할 수 없는 영수증의 폭발 반경 시험, 백업·WAL 문장, 무관한 구형 영수증 유지 시험의 원인 넷과 그 중복), 이월 1(가려지지 않은 출력의 본문이 없거나 깨진 경우의 시험, `deferred`), 기각은 나머지 모두(위 Review Triage Log에 행마다 이유 기록). 같은 원인의 중복 행은 `dup`으로 표시했다.

**후속 검토 권장: true.** 한 번째 패스에서 medium 원인 2개를 패치했고 그 패치(단계 6b·7과 `FailReceiptScan`)는 컴파일 뒤 각 백엔드에서 한 번씩만 돌았다. 이름 붙인 미검증 위험: 출력을 정할 수 없는 영수증이 시작 마이그레이션(PG `migrate_answer_receipts`, Turso `convert`)을 닫힌 채 실패시키는 경로는 하네스 훅이 `expect`라 시험이 확인하지 않는다(같은 속성 함수는 `erase`에서 확인된다).

**검증(오케스트레이터가 실행, 로그는 `/tmp/amelia-824/logs`).**
- 실패 먼저: 메모리·Turso·PG의 `ai_receipt` 시험이 현재 코드에서 단언 (1)로 실패했다(각각 exit 101: `cargo test -p ideapot-application --test persistence_conformance ai_receipt`, `cargo test -p ideapot-adapters --features turso --test turso_persistence_conformance ai_receipt`, `cargo test -p ideapot-adapters --features pg --test pg_persistence_conformance ai_receipt -- --include-ignored`).
- 수정 뒤 마지막 실행(모두 exit 0): `cargo fmt --all --check`; `cargo test -p ideapot-application`(1889 통과, 0 실패); `cargo test -p ideapot-adapters --features turso --test turso_persistence_conformance`(전체)와 `... ai_receipt`; `cargo test -p ideapot-adapters --features pg --test pg_persistence_conformance -- --include-ignored`(전체)와 `... ai_receipt -- --include-ignored`; `cargo clippy --workspace --all-targets -- -D warnings`; `cargo clippy -p ideapot-application -p ideapot-adapters --all-targets --features ideapot-adapters/pg,ideapot-adapters/turso -- -D warnings`; `cargo xtask verify`(`ALL GUARDS PASSED`, Plan record hygiene PASS); `tickets.py status epic-audit-and-deletion`(`problems: null`).
- 변이 확인(임시, 되돌림): `read_back`이 영수증 확인을 건너뛰면 단계 (6), 재생이 `withholds` 판정을 건너뛰면 단계 (5)가 실패했다.

**발견별 판정.** DEL-01/S1/A1: 확인됨(실패 시험이 세 백엔드에서 재현) 후 수정됨.

**남는 위험.** (1) 구 바이너리가 전환 뒤 본문 포함 영수증을 다시 쓰면 다음 `erase`/확인이 잡지만 그 사이 백업에는 남는다. (2) 이미 찍힌 백업·WAL·정리되지 않은 행 버전의 이전 본문은 8.7 복원 제거 경로의 몫이다. (3) 출력을 정할 수 없는 영수증 하나가 있으면 PG·Turso 시작과 모든 `erase`·확인이 닫힌 채 실패한다(정상 경로로는 만들어지지 않음). (4) 가려지지 않은 출력의 본문이 없으면 재생이 `Storage`로 실패한다(시험은 이월).

**참고.** 임시 변이 확인 한 번을 일회용 python 한 줄로 했다(수정 대상 `content_erasure.rs`를 바로 `cmp`로 복원 확인했다); 이후 변이는 `edit` 도구로 했다.

## Design Notes

저장 영수증 JSON은 `{"session_id","topic_id","remaining","output":{"content_id","version"},"facilitation_mode"?,"cursor":""}`이고 `answer` 키가 없다(이전 형식은 `answer` 객체가 있고 `output`이 없다). 복원은 `present_result`가 이미 하던 판단(현재 독자의 접근 결정, `AiImpact::evaluate_for_reader`)을 그대로 쓰되, 출력이 `withholds`이면 본문을 읽지 않고 `ModelAnswer::withheld()`를 쓴다. 가려지지 않는 출력의 본문이 없으면 `Storage`(커밋 뒤에는 `CallInterrupted`)다. 저장된 본문은 영수증의 이전 `answer`와 같은 JSON이다(질문은 `output = to_string(&answer)`, 요약은 `to_string(&answer)`).

PG·Turso 전환은 `command_type IN ('AskQuestion','ComposeSummary')`이고 바이트에 `"answer":{`가 있는 행만 읽고, 영수증의 `sequence_numbers`로 읽은 이벤트에서 출력 참조를 정한다. `erase`는 전환 대상을 지울 참조로 좁힌 같은 함수를 쓴다. `answer_receipt_bodies`도 같은 목록 함수를 읽기만 한다.

## Verification

**Commands:**
- `cargo test -p ideapot-application --lib answer_receipt` -- expected: 단위 시험 통과
- `cargo test -p ideapot-application --test persistence_conformance ai_receipt` -- expected: 메모리 통과
- `cargo test -p ideapot-adapters --features pg --test pg_persistence_conformance ai_receipt -- --include-ignored` -- expected: 통과
- `cargo test -p ideapot-adapters --features turso --test turso_persistence_conformance ai_receipt` -- expected: 통과
- `cargo test -p ideapot-application --test deletion_dependents --test ai_session --test objection_impact --test deletion_completion --test deletion_progress --test recovery_deletion` -- expected: 기존 시험 통과
- `cargo xtask verify` -- expected: 종료 0
