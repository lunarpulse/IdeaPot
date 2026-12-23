---
title: 'AI가 전문가 요청 수신자 후보를 추천한다'
type: 'feature'
ticket: '13'
created: '2026-12-22'
status: done
risk: 'high'
---

## Intent

작성자가 질문을 쓴 뒤 명시적으로 요청하면 모델이 자격 있는 후보(현재 관련 구성원, 본인 제외) 안에서만 순서와 짧은 이유를 제안한다. 사용자 결정(2026-12-22)이 4.5의 "결정적 목록만" 결정을 대체한다. 아무도 미리 선택되지 않고 사람이 고른다.

## Invariant

- 호출은 기존 모델 승인 경로(`call_model`)만 쓴다: 처리 승인(AD-11) 확인, 세션 한도 1 차감(D78), dispatch gate. 자동 호출은 없다.
- 승인 없음·한도 소진은 provider 호출 0과 차감 0. 호출 뒤 어떤 실패·무효 출력도 차감은 유지하고 결정적 목록만 남으며 정직한 문구가 보인다.
- 후보 집합 밖 ID, 중복, 쓸 수 없는 이유는 버린다. 호출 뒤 현재 자격을 다시 판정해 더는 받을 수 없는 구성원은 뺀다.
- provider 입력: 사안 제목·목적, 요청자 질문, 후보의 handle·관련 이유뿐. 다른 구성원의 비공개 세션 내용은 없다.
- 결과는 요청자에게만 반환되고 저장되지 않는다. 같은 command id의 재시도는 `CallInterrupted`로 거절되어 provider 호출·차감이 다시 일어나지 않는다.
- 4.12 earlier-answer 조회 gate와 미리 선택 없음은 그대로다.

## Files

- domain: `ModelCallKind::ExpertSuggestion`, `EXPERT_SUGGESTION_PURPOSE` (새 이벤트 없음, migration 없음; 기존 `ModelCallAdmitted`의 kind 값만 추가).
- application: `services/expert_suggestion.rs`(`suggest_expert_recipients`), `ModelAnswer.expert_suggestion`, `ExpertRequestDelivery::candidates_in`.
- adapters: `llm.rs` 스키마. server: `test_model.rs`. wire: 요청·응답 DTO. web: `expert_request.rs` 서버 함수, `expert_suggestion.rs` 컴포넌트, i18n `// <4.13>` 블록.
- `ModelAnswer` 리터럴을 쓰는 모든 테스트 fake에 `expert_suggestion: None`.

## Tests

- `crates/application/tests/expert_suggestion.rs`: 후보 밖 ID 제거·순서·이유, 비공개 내용 비노출, 승인 없음·한도 0에서 호출 0, 성공 1회 차감, 재시도 무중복, 실패·무효 출력의 1회 차감과 결정적 목록 불변, 비소유자 NotFound. 현재 코드에는 함수·kind가 없어 컴파일부터 실패한다.
- `crates/adapters/tests/llm_mock.rs`: 이 목적에서만 `expert_suggestion` 스키마를 요청·파싱.
- `e2e/expert-request.spec.ts` 새 사례: 제안 표시, 라디오 미선택, 선택 없이는 미리보기 거절·쓰기 0.
- 실행: `cargo test -p ideapot-domain -p ideapot-application --test expert_suggestion`, `cargo test -p ideapot-adapters --test llm_mock`.

## Residual risk

성공한 호출의 결과는 저장하지 않으므로 응답이 유실되면 같은 ask를 다시 보낼 수 없고(차감 유지) 새 ask가 새 차감이다. 후보가 많아져 입력 예산을 넘으면 호출 전에 거절된다.

## Review Triage Log

### 2026-12-22 — Review pass
- verdicts: 2 findings — patch 2
- findings:
  - `[P2]` `[patch]` A recommendation survived a changed eligibility reason; candidates are compared whole.
  - `[P2]` `[patch]` The privacy test did not seed another member's private session; it does now.

## Auto Run Result

**Summary.** On request the model orders the eligible recipients; one debit, nothing preselected.

**Verification.** clippy (pg features and wasm), workspace tests, memory/Turso/PostgreSQL conformance, xtask verify and the Turso compose e2e (381/381) passed at 492c0be; on PostgreSQL every spec that failed in the full run passed in the reruns.
