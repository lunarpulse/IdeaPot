---
title: '기존 자료와 본인의 현재 이해 확인으로 답이 되는 자동 질문은 묻지 않고 근거를 보인다'
type: 'feature'
ticket: '14'
created: '2026-12-22'
status: done
risk: 'high'
---

## Intent

자동 질문을 기록하기 전에, 질문자가 지금 읽을 수 있는 자료와 질문자 본인의 현재 이해 확인이 그 질문의 답이 되는지 모델이 판단한다. 판단은 질문을 제안하는 기존 모델 호출이 함께 실어 온다(`automatic_question.sufficient_evidence`): 프롬프트가 제시한 근거의 핸들을 이름으로 지목할 때만 생략하고, 별도 호출·추가 차감은 없다(이미 입장된 그 호출이 그대로 차감). 생략된 질문은 기록되되 묻지 않으며(run은 Completed), 근거를 질문 아래에 보이고, 사용자는 "Ask me this question anyway"로 답 입력을 열어 그래도 답할 수 있다(사용자 결정).

## Invariant

- 근거는 두 종류뿐이다: 질문자가 읽을 수 있고 현재 버전이며 회수·접근 상실·삭제·미확인이 아닌 자료(`judge_source`와 같은 규칙), 그리고 질문자 본인이 현재 사안 버전에서 기록했고 무효화되지 않은 이해 확인. 다른 구성원의 이해 확인, 옛 사안 버전의 확인, 회수·삭제된 자료, 옛 자료 버전은 근거가 아니다.
- "실제로 제시됨"은 프롬프트에 실려 공급자에게 간 것(`used_content`)만이다. 모델이 지목한 핸들이 하나라도 제시되지 않았거나 기록 직전 새 snapshot에서 검증에 실패하면 판단 전체를 무시하고 질문을 정상으로 묻는다. 근거가 있다는 사실만으로는 충분하지 않다: 모델이 지목하지 않으면 묻는다.
- 기존 4.3 정확 일치 재사용이 있으면 그것이 먼저다(변경 없음).
- 생략 기록은 새 이벤트 `AutomaticQuestionCovered`(근거의 신원만)이고, 보일 때마다 같은 검증을 다시 거친다. 지금 검증을 통과하지 못하는 근거는 보이지 않는다.

## Files

- `crates/domain/src/automatic_questions.rs`: `CoveringEvidence`, `QuestionCovered`, `decide_cover_question`, `pending()`는 생략된 질문을 기다림으로 세지 않음, Completed run에서 생략된 질문의 답 기록 허용.
- `crates/application/src/services/existing_evidence.rs`(새): 제시 후보·핸들·검증. `automatic_questions.rs`(제시·검증·기록·표시), `context_assembler.rs`(`Existing evidence:` 블록과 지시문, 근거 없으면 프롬프트 불변), `ports/ai_session.rs`.
- `crates/wire/src/lib.rs`(`covered_by`), `crates/adapters/src/llm.rs`(스키마), `crates/web/src/automatic_questions.rs`와 i18n(`4.14` 블록), `crates/server/src/test_model.rs`(제목 표지 `[ip-test:covered-by-evidence]`로 제시된 핸들 전부 지목).
- 스키마·migration 변경 없음(이벤트는 직렬화 JSON).

## Tests

- application `tests/automatic_questions.rs`: 같은 모델 제안으로 자료만 일치, 본인의 현재 이해 확인만 일치(둘 다 생략과 근거 표시, 답 가능, 추가 호출·차감 없음), 회수된 자료, 옛 버전 확인(질문이 나옴), 다른 구성원의 확인, 제시되지 않은 핸들(제시된 것과 섞여도 무시), 단순 존재(지목 없음 → 질문). 이 변경 전에는 `sufficient_evidence`·근거 제시·`QuestionCovered`가 없어 앞의 둘이 컴파일조차 되지 않는다.
- domain `tests/automatic_questions.rs`: 생략 기록의 폴드와 Completed 이후 답 허용.
- e2e `automatic-questions.spec.ts`: 자료 근거로 생략, 근거 표시, "Ask me this question anyway" 뒤 답 기록, 잔여 한도 불변.

## Residual risk

- 제시된 자료·확인이 프롬프트에 들어가 질문의 `used_content`가 되므로 이후 자료 개정·회수는 그 질문을 낡게 만든다(의도된 의존).
- 생략 판단의 질은 모델에 달려 있고 서버는 지목의 정당성(제시·가시·현재)만 보증한다.
- 자료 본문 길이는 입력 예산 안에서 통째로 들어가거나 빠진다.

## Review Triage Log

### 2026-12-22 — Review pass
- verdicts: 6 findings — patch 5, defer 1
- findings:
  - `[P1]` `[defer]` Shared material is not rechecked at dispatch; see deferred-work.md and ticket 8.41.
  - `[P1]` `[patch]` Offered material did not bind the generated question; it does.
  - `[P2]` `[patch]` A covered question hid a waiting question's form.
  - `[P2]` `[patch]` Omitted material and budget-excluded history guarded the call (two findings).
  - `[P2]` `[patch]` Personal check answers were missing from the evidence.

## Auto Run Result

**Summary.** A question the model judges covered by named current evidence is shown with it instead of asked.

**Verification.** clippy (pg features and wasm), workspace tests, memory/Turso/PostgreSQL conformance, xtask verify and the Turso compose e2e (381/381) passed at 492c0be; on PostgreSQL every spec that failed in the full run passed in the reruns.
