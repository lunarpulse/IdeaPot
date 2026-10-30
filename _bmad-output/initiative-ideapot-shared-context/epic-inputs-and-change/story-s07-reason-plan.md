---
title: 'S-07 무효화 사유 표시(원인 유형별, read-side)'
type: 'feature'
ticket: '14'
created: '2026-10-31'
status: 'ready-for-dev'
baseline_revision: ''
route: 'full'
route_source: 'auto'
risk: 'low'
review: ''
review_source: ''
lenses_ran: []
review_loop_iteration: 0
followup_review_recommended: false
context:
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-inputs-and-change/epic-inputs-and-change.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-inputs-and-change/story-untitled-8-plan.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-inputs-and-change/story-objection-plan.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-inputs-and-change/story-invariant-impact-plan.md'
warnings: []
deferred: []
---

<intent-contract>

## Intent

**Problem:** S-07은 무효화된 이해 확인에 원인 유형별 사유를 보이지 않는다. 자료 개정·철회·접근 상실의 `AlignmentInvalidated` cause는 `invalidation`에 material 문구로만 쓰이고, 3.11(주장 정정)과 3.13(불변 조건 개정) cause는 일반 "Topic context changed — review your understanding again."로만 보인다. 구성원은 왜 다시 확인해야 하는지 알 수 없다.

**Approach:** read-side만 바꾼다. S-07의 무효화된 확인이 `AlignmentInvalidated`(또는 확인 시점 버전과 현재 사이의 `TopicContextAdvanced`)의 cause를 읽어 원인 유형마다 해당 사유 문구를 보이고, cause가 없는 이전 이벤트는 기존 문구 그대로 둔다. 새 이벤트·필드(영속)·migration은 없고 wire에는 선택적 사유 필드만 더한다.

## Boundaries & Constraints

**Always:**

- 사유 유형과 문구(보는 사람이 볼 수 있는 사실만 쓴다): `MaterialRevised` — 기존 "“<title>” changed from vN to vM" 유지; `MaterialWithdrawn` — "“<title>” was withdrawn"(기존); `MaterialAccessLost` — "“<title>” original location unavailable"(기존); `ClaimCorrected` — "A claim was corrected after an objection: “<claim 본문 발췌>” <이전 상태> → <새 상태>"; `InvariantRevised` — "Invariant “<statement 발췌>” was revised to v<N>". cause가 없는 이전 `TopicContextAdvanced`·`AlignmentInvalidated`는 지금과 같은 문구다. 문구는 3.8·3.11·3.13이 이미 쓰는 용어와 맞춘다.
- 사유 원천은 cause의 `event_id`가 가리키는 source 이벤트를 현재 topic snapshot에서 확인해 읽는다(자료는 보는 사람이 볼 수 있을 때만 제목을 쓰고 그렇지 않으면 제목 없는 일반 문구, 등록자 전용 자료의 존재를 새로 드러내지 않는다). source를 찾을 수 없거나 검증이 안 되면 일반 "Topic context changed — review your understanding again."로 안전하게 떨어진다(조용히 버리지 않는다).
- 한 무효화에 cause가 여러 개면(여러 번의 변경) 모두 순서대로 보이고 같은 이벤트의 중복은 한 번만 보인다. S-08(합의)의 맥락 변경 설명도 같은 사유 해석기를 재사용해 같은 문구를 쓴다(이미 있는 material 문구와 일치).
- 보는 사람 권한: 이해 확인은 소유자만 본다. 사유는 claim 본문·불변 조건 문구처럼 topic 구성원에게 이미 보이는 사실만 쓰며, 숨은 인용 자료·등록자 전용 자료 정보는 쓰지 않는다.
- 새 wire 필드는 `#[serde(default)]`, 비면 생략한다. 기존 JSON·golden·ledger 바이트는 그대로다.

**Never:**

- 새 persisted 이벤트·필드·migration·`ChangeKind`를 만들지 않는다. cause를 만드는 쪽(3.8·3.11·3.13)의 동작을 바꾸지 않는다.
- 사유로 확인을 자동 갱신하거나 합의를 바꾸지 않는다. S-07의 확인·입장 입력 흐름은 바꾸지 않는다.

## I/O & Edge-Case Matrix

| Scenario | Input / State | Expected Output / Behavior | Error Handling |
|----------|--------------|---------------------------|----------------|
| 자료 개정 | `AlignmentInvalidated{MaterialRevised}` | 기존 "changed from vN to vM" 문구 | 없음 |
| 철회·접근 상실 | 해당 cause | 기존 문구 | 없음 |
| 주장 정정 | `ClaimCorrected` cause | "A claim was corrected after an objection: …" 이전→새 상태 | 없음 |
| 불변 조건 개정 | `InvariantRevised` cause | "Invariant “…” was revised to v<N>" | 없음 |
| cause 없음 | 이전 이벤트 | 기존 문구 그대로 | 없음 |
| source 불명 | source 이벤트를 못 찾음·topic 불일치 | 일반 "Topic context changed" | 없음 |
| 숨은 자료 | 보는 사람이 못 보는 자료 cause | 제목 없는 일반 문구, 존재 비노출 | 없음 |
| 여러 cause | 연속 변경 | 모두 순서대로, 중복 없음 | 없음 |
| 다른 topic | 다른 topic | 사유 없음 | 없음 |
| S-08 | 합의 맥락 변경 설명 | S-07과 같은 사유 문구 | 없음 |

</intent-contract>

## Code Map

- `crates/application/src/services/{understanding.rs,agreement.rs}` -- cause→사유 해석기(공유), 안전한 fallback
- `crates/wire/src/understanding.rs`(필요 시 `agreement.rs`) -- 선택적 사유 필드
- `crates/web/src/{understanding.rs,agreement.rs}` -- 원인별 문구 표시, 기존 문구 유지
- `crates/application/tests/{understanding,agreement,context_change,objection_impact,...}.rs` -- 유형별·fallback·숨은 자료·중복·S-08 일치 테스트, 기존 단정 보존
- `e2e/s07-reasons.spec.ts`(새) 또는 기존 spec 확장, `e2e/playwright.config.ts` testMatch, README spec 목록

## Tasks & Acceptance

**Execution:**

- [ ] application -- 사유 해석기와 S-07·S-08 연결, 테스트
- [ ] wire·web -- 선택적 사유 필드와 문구 렌더링, web 테스트
- [ ] e2e·README -- 원인 유형(자료 개정·주장 정정·불변 조건 개정)마다 무효화된 확인의 사유와 cause 없는 기존 문구

**Acceptance Criteria:**

- Given 자료 개정·주장 정정·불변 조건 개정 각각으로 무효화된 이해 확인, when S-07을 열면, then 원인 유형에 맞는 사유가 보인다.
- Given cause 없는 이전 이벤트로 무효화된 확인, when 열면, then 기존 문구가 그대로 보인다.
- Given 보이지 않는 자료나 찾을 수 없는 source, when 열면, then 존재를 새로 드러내지 않는 일반 문구가 보인다.
- Given 기존 golden과 ledger 바이트, when 테스트를 돌리면, then 그대로다.
- Given PG·Turso compose, when 등록된 e2e 전체를 돌리면, then 모두 통과한다.

## Implementation Notes

## Plan Change Log

## Review Triage Log

## Design Notes

- **read-side만인 이유:** 원인은 이미 3.8·3.11·3.13이 cause로 기록한다. 표시에 새 사실이 필요 없다.
- **source를 다시 확인해 읽는 이유:** cause는 종류·대상·이벤트 id만 담는다. 제목·상태·문구는 보는 사람의 현재 권한으로 source에서 읽어야 숨은 자료가 새지 않는다.
- **S-08과 해석기를 공유하는 이유:** 같은 변경이 두 화면에서 다른 말로 보이면 혼란스럽다.

## Verification

**Commands:** (`set -o pipefail`, run-owned 로그, `RUST_LOG` 해제, 컨테이너에서 물려받은 `CARGO_TARGET_DIR`)
- `cargo fmt --check`; `cargo clippy --workspace --all-targets --features ideapot-adapters/pg -- -D warnings` -- expected: exit 0
- `cargo test --workspace` -- expected: exit 0(기존 golden 파일 무변경 포함)
- `DATABASE_URL=… cargo xtask conformance`; PG ignored suite -- expected: exit 0
- RustFS가 있는 PG·Turso compose e2e -- expected: 전체 spec 통과
- 라이선스 deny와 NOTICE diff -- expected: exit 0
- `git diff --stat <baseline> -- crates/domain/tests/golden/` -- expected: 변경 없음
