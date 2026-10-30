---
title: '이의에 대한 AI 퍼실리테이터 응답(요청 시, 비난·판정 없음)'
type: 'feature'
ticket: '12'
created: '2026-10-30'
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
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-inputs-and-change/epic-inputs-and-change.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/architecture-ideapot-shared-context/architecture-ideapot-shared-context.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-inputs-and-change/story-objection-plan.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-inputs-and-change/story-ai-stale-plan.md'
warnings: []
deferred: []
---

<intent-contract>

## Intent

**Problem:** 3.11이 이의를 기록하지만 AI 퍼실리테이터는 그 이의를 모른다. 맥락 조립의 `Disputes` 관점은 주장 사이의 관계일 뿐 한 주장에 대한 이의의 상태·사유·입장을 담지 못한다. 구성원이 이의를 두고 근거를 찾거나 다음 질문을 정리하려 해도 AI가 그 기록을 쓰게 할 방법이 없다.

**Approach:** 기존 비공개 질문 경로(`ask_topic_ai` → `ask_question`)에 선택적 이의 id를 더한다. 구성원이 이의 카드의 "Ask AI about this objection"으로 질문 폼에 이의를 선택할 때만 시작하고 자동 시작은 없다. 서버가 이의를 현재 topic·보는 사람 권한으로 확인해 이의 전용 관점(상태·기록된 사유·입장 유지와 알려진 이유·해소와 알려진 이유·수용된 정정)을 같은 snapshot에서 조립한다. 기존 AD-11 처리 승인, AD-10 질문 한도, `EvidenceUsed` 근거 사용 기록 경로를 그대로 쓰고, 응답은 근거를 제시하거나 후속 질문을 제안하는 형태이며 사실을 판정하지 않는다.

## Boundaries & Constraints

**Always:**

- 시작은 구성원의 명시적 제출뿐이다. 이의 카드 동작은 질문 폼에 이의를 선택하고 포커스를 옮길 뿐 세션을 열거나 제출하거나 모델을 부르지 않는다. 한 번의 제출이 질문 한도 한 번을 쓰고, 처리 승인(`DataProcessingApproved::permits`)이 없으면 모델 전송과 새 출력 commit 없이 기존 거부를 돌려준다. 한도 소진·세션 중지도 기존 동작 그대로다.
- 요청에 선택적 `objection_id`를 더하고(`serde default`, 없으면 기존 질문과 같다) 서버가 그 이의가 세션의 현재 topic에 있고 보는 사람이 볼 수 있는지 확인한다. 다른 topic·볼 수 없는 이의는 존재를 드러내지 않고 거부한다. 클라이언트가 보낸 상태·사유 문구는 믿지 않는다. 이의 id는 멱등 digest에 들어가 같은 command id에 다른 선택이 replay되지 않는다.
- 이의 관점은 3.11의 보는 사람별 이의 읽기 모델과 같은 snapshot에서 만든다. 담는 사실: 대상 주장(현재 상태·본문), 이의 상태, 제기 사유, 입장을 유지한 사실과 알려진 이유(없으면 "No reason recorded"), 해소와 알려진 이유, 수용이면 기록된 정정(이전 상태 → 새 상태, 검토 결과). 사람을 이름으로 비난하지 않고 역할("The person who raised the objection")과 기록된 사실만 쓰며 동기·이유를 추정하거나 지어내지 않는다. 보이지 않는 인용 자료의 id·제목·본문·source 이벤트 id는 넣지 않고 접근 한계(개수)만 쓴다. 이의와 사유 본문은 topic 구성원에게 보이므로 인용 접근 불가가 이의 전체를 가리지 않는다(3.8·3.9·3.10의 보는 사람별 규칙).
- 선택한 이의 관점은 기존 예산 안에서 우선한다. 예산 때문에 빠지면 `partial_perspective`에 정직하게 빠졌다고 보이고 전체를 고려한 것처럼 말하지 않는다. 전체 관점의 `Disputes`(주장 관계) 의미는 바뀌지 않는다.
- 근거 사용 기록: 실제로 prompt에 들어간 이의 사유·알려진 이유의 `ContentRef`를 `used_content`에, 쓰인 이의 제기·입장 유지·해소·수용 검토 이벤트 id와 대상 주장의 현재 이벤트 id를 `used_event_ids`에 기록한다. 빠진 내용은 기록하지 않는다. 이의 stream과 대상 주장 stream을 맥락 stream 버전 guard(추론 전후·commit)에 더하고 숨은 변경이 guard나 결과를 바꾸지 않는다. assembly version을 올린다(`private-question-v5`). 공유 요약은 이의 관점을 쓰지 않고 `share-summary-v3`을 유지한다.
- stale: 이의 제기·유지·기각·미해결 이벤트는 기존 답변을 stale로 만들지 않는다(감사 lineage로만 남는다). 수용된 정정은 3.11 규칙이 그대로 처리한다.
- 응답 형태: 기존 `ModelAnswer`의 후속 질문(`follow_up`)을 `#[serde(default)]`로 명시하고 이전 답변·idempotency receipt JSON(필드 없음)이 그대로 읽히게 한다. 이의 요청에서는 근거(evidence)가 비어도 비지 않은 후속 질문이 있으면 유효한 응답이다. 후속 질문은 화면에 제안으로만 보이고 자동 제출·자동 세션 시작·추가 한도 사용이 없다. 근거는 기존처럼 자유 문장이며 입력 lineage를 근거 검증으로 표현하지 않는다.
- 프롬프트 계약: 기록된 근거·가설·미확인을 구분하고, 누가 옳은지 판정하거나 사실을 확정하거나 해소를 기록하거나 동의를 암시하지 않으며, 근거를 제시하거나 이유가 있는 후속 질문을 제안한다. 스키마에 판정 필드를 두지 않는다.
- test-kit 가짜 모델은 prompt에 이의 블록이 있을 때만 그 사실(상태·이의 사유 표지)을 응답에 되돌려 e2e가 이의가 실제 prompt에 도달했음을 확인하게 한다(production 경로에는 영향이 없다).

**Never:**

- 이의를 AI가 해소·수용·기각하게 하거나 사실 판정을 대신하게 하지 않는다. 자동 호출(이의 제기·해소 때 AI 실행)을 만들지 않는다. 새 persisted 이벤트·필드·migration·`ChangeKind`를 만들지 않고 기존 golden hex를 바꾸지 않는다.
- 기계 검증되는 출처 인용 스키마(근거 id 구조화)를 만들지 않는다. 별도 결정이 필요한 후속이다.
- 불변 조건 영향(13), S-07 사유 표시(14), CAP-15(15)를 구현하지 않는다.

## I/O & Edge-Case Matrix

| Scenario | Input / State | Expected Output / Behavior | Error Handling |
|----------|--------------|---------------------------|----------------|
| 요청 | 구성원이 이의를 선택하고 제출 | 이의 관점을 담은 질문 1회, 답변과 `EvidenceUsed`(이의 사유·이벤트 id 포함), 한도 1회 사용 | 없음 |
| 카드 동작 | "Ask AI about this objection" 클릭 | 질문 폼에 선택·포커스만, 세션·제출·모델 호출 없음 | 없음 |
| 승인 없음 | 처리 승인 없음·범위 밖·철회 | 모델 전송과 새 출력 commit 없음 | 기존 Denied |
| 한도·중지 | 질문 한도 소진·세션 중지 | 모델 호출 없음 | 기존 오류 |
| 숨은 인용 | 두 번째 구성원이 대상 자료를 못 봄 | 이의·사유는 prompt에 있고 자료 id·제목·본문·이벤트 id는 없으며 접근 한계만 있음 | 없음 |
| 수용된 이의 | 정정 기록 있음 | prompt에 상태·정정(이전→새 상태, 검토 결과)이 기록 사실로 들어감; 판정 아님 | 없음 |
| 기각·미해결·검토 중 | 각 상태 | 상태와 기록된 사유만, 동기 추정 없음, "No reason recorded" | 없음 |
| 이의 없는 질문 | `objection_id` 없음 | 기존 비공개 질문과 동일 | 없음 |
| 다른 topic·볼 수 없음 | 다른 topic의 이의 id | 거부, 존재 비노출 | NotFound/Denied |
| 예산 초과 | 이의 관점이 못 들어감 | `partial_perspective`에 빠짐 표시 | 없음 |
| 경합 | 추론 중 이의·주장이 바뀜 | 기존 guard로 Conflict | Conflict |
| 재시도 | 같은 command·같은 선택 / 같은 command·다른 선택 | 첫 결과 replay(모델 호출·한도 재사용 없음) / digest 충돌 | Conflict |
| 후속 질문만 | 근거 비고 후속 질문 있음 | 유효, 화면에 제안만 | 없음 |
| 옛 JSON | `follow_up` 없는 답변·receipt | 그대로 읽힘 | 없음 |
| stale | 이의 기각·유지 이벤트 추가 | 기존 답변 stale 아님; 수용 정정은 3.11 규칙 | 없음 |
| 무관 topic | 다른 topic | 변화 없음 | 없음 |

</intent-contract>

## Code Map

- `crates/application/src/ports/ai_session.rs` -- `ModelAnswer.follow_up` default, 질문 요청의 `objection_id`, 이의 perspective 타입
- `crates/application/src/services/{ai_session.rs,context_assembler.rs,workbench.rs}` -- 이의 검증·관점 조립(같은 snapshot), lineage·`used_content`, stream guard, digest, 후속 질문만 있는 응답 허용, assembly version
- `crates/adapters/src/llm.rs` -- 프롬프트 계약·스키마 확인(판정 필드 없음)
- `crates/server/src/test_model.rs` -- 가짜 모델의 이의 블록 반사
- `crates/wire/src/lib.rs`, `crates/web/src/{routes.rs,workbench.rs,sharing.rs}` -- 요청 필드, 이의 카드 동작·선택 표시, 후속 질문 제안 표시
- `crates/application/tests/{ai_session.rs,workbench.rs,objection_ai.rs}` -- 승인·한도·숨은 인용·상태별·replay·예산·옛 JSON·guard 테스트
- `e2e/objection-ai.spec.ts`(새), `e2e/playwright.config.ts` testMatch, README spec 목록

## Tasks & Acceptance

**Execution:**

- [ ] application -- 선택 이의 검증, 이의 관점 조립·우선·예산·lineage·guard, 후속 질문만 있는 응답, 멱등 digest, assembly version, 단위 테스트
- [ ] adapters·test-kit -- 프롬프트 계약, 가짜 모델 반사
- [ ] wire·web -- 요청 필드, 카드 "Ask AI about this objection" 선택, 후속 질문 제안 표시
- [ ] e2e·README -- 이의 선택 후 제출, 승인·한도, 숨은 인용 두 번째 구성원, 수용·기각 문구, 자동 시작 없음

**Acceptance Criteria:**

- Given 이의가 있는 주장, when 구성원이 이의를 선택해 질문을 제출하면, then 답변이 근거 또는 후속 질문 형태로 오고 이의 사유·이벤트가 근거 사용 기록에 남으며 사실 판정이 없다.
- Given 처리 승인이 없거나 한도가 소진된 상태, when 제출하면, then 모델 전송과 새 출력이 없다.
- Given 보이지 않는 인용을 가진 이의, when 두 번째 구성원이 질문하면, then prompt와 기록에 그 자료의 id·제목·본문이 없다.
- Given `follow_up` 없는 이전 답변·receipt JSON, when 읽으면, then 그대로 읽힌다.
- Given 기존 golden과 ledger 바이트, when 테스트를 돌리면, then 그대로다.
- Given PG·Turso compose, when 등록된 e2e 전체를 돌리면, then 모두 통과한다.

## Implementation Notes

## Plan Change Log

## Review Triage Log

## Design Notes

- **기존 질문 경로 재사용:** 승인·한도·`EvidenceUsed`·replay·stale가 이미 이 경로에 있다. 새 명령을 만들면 같은 보호를 다시 만들어야 한다. 이의 id는 선택 입력일 뿐이다.
- **별도 이의 관점인 이유:** 기존 `Disputes`는 두 주장 사이 관계다. 이의는 한 주장에 대한 기록이고 상태·사유·입장이 있다. 3.11도 둘을 분리했다.
- **자동 시작 금지:** 이의 제기·해소 때 AI를 부르면 한도와 처리 승인을 구성원이 모르게 쓴다(AD-10). 카드 동작은 선택만 한다.
- **근거는 자유 문장:** 현재 `evidence`는 문자열이고 입력 lineage는 검증된 출처 인용이 아니다. 기계 검증 인용은 답변 스키마 변경이라 별도 결정이다.
- **비판정은 계약과 테스트로:** 스키마에 판정 필드가 없다는 것과 prompt 계약, 가짜 모델 테스트로 보인다. 실제 모델의 모든 문장을 보증할 수는 없다.

## Verification

**Commands:** (`set -o pipefail`, run-owned 로그, `RUST_LOG` 해제, 공유 `CARGO_TARGET_DIR=/mnt/build/cargo`)
- `cargo fmt --check`; `cargo clippy --workspace --all-targets --features ideapot-adapters/pg -- -D warnings` -- expected: exit 0
- `cargo test --workspace` -- expected: exit 0(기존 golden 파일 무변경 포함)
- `DATABASE_URL=… cargo xtask conformance`; PG ignored suite -- expected: exit 0
- RustFS가 있는 PG·Turso compose e2e -- expected: 전체 spec 통과
- 라이선스 deny와 NOTICE diff -- expected: exit 0
- `git diff --stat <baseline> -- crates/domain/tests/golden/` -- expected: 변경 없음
