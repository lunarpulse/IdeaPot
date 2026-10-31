---
title: '퍼실리테이션 방식 tracer: 명료화 방식 선택'
type: 'feature'
ticket: '1'
created: '2026-10-31'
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
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-facilitation-depth/epic-facilitation-depth.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/architecture-ideapot-shared-context/architecture-ideapot-shared-context.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-inputs-and-change/story-objection-ai-plan.md'
warnings: []
deferred: []
---

<intent-contract>

## Intent

**Problem:** S-03의 비공개 질문에는 퍼실리테이션 방식이 없다. 구성원이 질문의 성격(명료화 등)을 AI에 알릴 수 없고, 답변이 어떤 방식으로 만들어졌는지 기록되지 않으며, AI가 만든 근거·가설·미확인이 자료의 주장·검증된 사실과 같은 무게로 읽힐 수 있다.

**Approach:** 질문마다 사람이 고르는 선택적 방식(이 스토리는 `clarification`만)을 wire → application → ContextAssembler → provider → 저장된 비공개 답변 → UI 한 줄로 더한다. 방식은 답변의 근거 사용 기록(`EvidenceUsed`)에 선택적 필드로 남기고 `ModelAnswer`·`AiAnswerWire`는 바꾸지 않는다. 방식이 없으면 질문은 지금과 같고 이전 답변은 그대로 읽힌다. 답변 본문에는 "생성된 내용(검증 아님)" 표지를 붙여 AI 생성 내용을 주장·검증된 사실과 구분한다.

## Boundaries & Constraints

**Always:**

- 방식은 미선택으로 시작한다(사용자 결정). 고르지 않으면 prompt·멱등 digest·`EvidenceUsed` 바이트·표시가 오늘과 같다. 질문마다 사람이 고르며 자동으로 바뀌지 않는다. 질문 한 건이 끝나면 선택은 "Choose explicitly"로 돌아간다(이전 선택이 다음 질문에 남지 않는다).
- 허용 값은 닫힌 집합 `clarification` 하나다. 다른 문자열은 application 경계에서 Invalid로 거부한다(모델·저장 전).
- `EvidenceUsed`와 `AskQuestion`에 `facilitation_mode: Option<String>`을 더한다(`serde default`, `None`이면 직렬화·canonical에서 생략). 새 값이 있는 이벤트만 바이트가 바뀌고 기존 이벤트·기존 golden은 그대로 decode된다. 요약 생성 경로(`share-summary`)는 항상 `None`이다.
- 읽기 모델: `SessionProvenance`와 `AiSessionResult`(receipt)에 `facilitation_mode: Option<String>`(`serde default`, 생략)을 더하고 PG·Turso·memory가 `EvidenceUsed`에서 같은 값을 채운다. `AiSessionTurnWire`에 선택적 필드를 더해 소유자의 S-03 화면이 방식을 보인다. 같은 command의 replay는 receipt에서 방식을 돌려준다. 이전 receipt(필드 없음)는 `None`이다.
- 멱등 digest: 방식이 있을 때만 digest에 구분 byte `0xfe`와 UTF-8 값을 덧붙인다(방식 없음의 digest는 그대로). 같은 command id에 방식이 다르면 Conflict다. UI의 재시도 상태에 방식을 넣어 방식을 바꾸면 새 command id를 쓴다.
- prompt: 방식이 있으면 ContextAssembler가 소유한 한 줄(방식 표지와 중립적 명료화 지침: 기록된 근거·가설·미확인을 구분하고 판정하지 않는다)을 만든다. 이 줄은 사용자 입력(제목·목적·질문)보다 앞에 두고 이의 frame(3.12)이 있으면 그 뒤에 둔다. 응답 JSON 스키마는 바뀌지 않는다. `PRIVATE_QUESTION_ASSEMBLY_VERSION`을 `private-question-v6`로 올린다(`share-summary-v3`은 그대로). v5 단정은 같은 변경에서 v6로 바꾼다.
- 보는 사람별 규칙(AD-8·AD-9): 방식은 `used_content`·`used_event_ids`·context stream guard·stale 평가에 들어가지 않는다. 방식은 소유자의 비공개 세션 기록에만 있고 공유(S-04)된 답변·받는 사람에게는 보이지 않는다(`AiAnswerWire` 불변).
- 표시: S-03 질문 폼에 라벨이 있는 선택 상자(id로 연결, 첫 option "Choose explicitly", 둘째 `Clarification`)를 더한다. 선택 상자는 기존 질문 입력의 비활성 상태(소진·중지·진행 중)를 따른다. 답변 본문(`AnswerBody`)에 "생성된 내용(검증 아님)" 표지(`data-component="ai-generated-notice"`)를 더하고, 방식이 있는 답변에는 "Facilitation mode: Clarification"을 보인다. 기존 "Evidence"·"Hypotheses"·"Unknowns"·"Follow-up question" 제목은 바꾸지 않는다. 이의 선택과 후속 질문 채우기 뒤에도 방식 선택은 질문 제출 전까지 사용자가 명시한 값만 쓴다.
- test-kit 가짜 모델은 prompt에 assembler가 소유한 방식 줄이 있을 때만 응답 근거에 "Facilitation mode: clarification" 표지를 되돌린다(사용자가 쓴 텍스트로 위조 불가, production 영향 없음).

**Never:**

- `ModelAnswer`·`AiAnswerWire`·응답 JSON 스키마를 바꾸거나 나머지 네 방식(상충 탐지·소수 관점·통찰 생성·소크라테스식, 4.2)을 만들지 않는다. 방식을 자동 선택·추정하지 않는다. AI 생성 내용을 claim으로 자동 생성하지 않는다.
- migration, 새 `ChangeKind`, 기존 golden hex 수정, 방식을 질문 동등성 판정(4.3)에 쓰는 것을 만들지 않는다.

## I/O & Edge-Case Matrix

| Scenario | Input / State | Expected Output / Behavior | Error Handling |
|----------|--------------|---------------------------|----------------|
| 미선택 | 방식 없음 | prompt·digest·`EvidenceUsed` 바이트·표시가 오늘과 같음(표지 "생성된 내용(검증 아님)"만 추가) | 없음 |
| 명료화 선택 | `clarification` | prompt에 방식 줄, `EvidenceUsed.facilitation_mode=Some`, receipt와 S-03에 방식 표시 | 없음 |
| 알 수 없는 값 | 다른 문자열 | 모델 호출·commit 없음 | Invalid |
| 같은 command, 같은 방식 | replay | 첫 결과(방식 포함), 모델 호출·한도 재사용 없음 | 없음 |
| 같은 command, 다른 방식 | 방식 변경 | commit 없음 | Conflict |
| 이의 선택 + 방식 | 둘 다 | 이의 frame → 방식 줄 → 본문, digest에 둘 다 | 없음 |
| 옛 데이터 | 필드 없는 `EvidenceUsed`·receipt·turn | `None`, 방식 표시 없음 | 없음 |
| 요약 | share-summary | `facilitation_mode=None` | 없음 |
| 공유된 답변 | 받는 사람 | 답변과 생성 표지는 보이고 방식은 안 보임 | 없음 |
| 승인 없음·한도 소진 | 방식 선택 | 기존 거부·상태 그대로 | 기존 오류 |
| stale 답변 | 방식 있음 | stale 표시·규칙은 방식과 무관 | 없음 |
| 다른 구성원 | 비소유자 | 비공개 turn·방식 보이지 않음 | 없음 |

</intent-contract>

## Code Map

- `crates/domain/src/ai_session.rs` -- `AskQuestion`·`EvidenceUsed` 필드, `decide_ask`, canonical encoding, golden(방식 있음 새 golden)
- `crates/application/src/ports/ai_session.rs`, `services/{ai_session.rs,context_assembler.rs}` -- 요청·검증·digest·방식 줄·assembly version·receipt·`present_result`
- `crates/application/src/testkit/{commit_memory.rs,conformance/persistence.rs}`, `crates/adapters/src/{pg,turso}/topic_store.rs` -- `SessionProvenance` 채움, 세 backend 시나리오
- `crates/wire/src/lib.rs`, `crates/web/src/{routes.rs,sharing.rs}` -- 요청·turn 필드, 선택 상자, 재시도 상태, 생성 표지·방식 표시
- `crates/server/src/test_model.rs` -- 방식 줄 반사
- 컴파일 영향 literal(`ai_session_golden.rs`, pg/turso 테스트, `objection_impact.rs`, `sharing_access.rs` 등)과 v5→v6 단정(`tests/workbench.rs`)
- `e2e/facilitation-mode.spec.ts`(새), `e2e/playwright.config.ts` testMatch, README spec 목록

## Tasks & Acceptance

**Execution:**

- [ ] domain -- 필드·canonical·새 golden, 옛 바이트 decode 테스트
- [ ] application·persistence -- 검증·digest·prompt 줄·v6·receipt·`SessionProvenance` 세 backend 일치, 단위·conformance 테스트
- [ ] wire·web·test-kit -- 선택 상자·재시도 상태·생성 표지·방식 표시·가짜 모델 반사
- [ ] e2e·README -- 미선택 질문 불변, 명료화 선택 질문(방식·표지·재열기), 공유 답변에 방식 비노출, 한도·승인 거부

**Acceptance Criteria:**

- Given 구성원이 방식을 고르지 않고 질문, when 제출하면, then 지금과 같이 동작하고 이전 답변이 그대로 읽힌다.
- Given 명료화 방식으로 질문, when 제출하고 다시 열면, then 방식과 "생성된 내용(검증 아님)" 표지가 보이고 방식이 근거 사용 기록에 남으며 다른 구성원은 그 turn을 볼 수 없다.
- Given 같은 command id에 다른 방식, when 제출하면, then Conflict다.
- Given 기존 golden과 ledger 바이트, when 테스트를 돌리면, then 그대로이고 새 값은 새 golden만 더한다.
- Given PG·Turso compose, when 등록된 e2e 전체를 돌리면, then 모두 통과한다.

## Implementation Notes

## Plan Change Log

## Review Triage Log

## Design Notes

- **`EvidenceUsed`에 두는 이유:** 방식이 "근거 사용 기록"이라는 에픽 요구와 맞고, 저장된 답변 JSON(`ModelAnswer`)을 바꾸면 약 15개 literal과 공유 답변 모양이 흔들린다. 선택 필드는 `None`이면 바이트가 같아 기존 golden·이벤트가 유지된다.
- **assembly version을 올리는 이유:** assembler 코드가 바뀌므로 버전이 그 코드를 가리킨다. 미선택 prompt 본문은 같지만 버전 문자열은 v6다.
- **방식을 받는 사람에게 숨기는 이유:** 방식은 질문자의 의도이고 공유되는 것은 선택된 답변 내용이다. 공유 모델(`AiAnswerWire`)을 바꾸지 않아 S-04 경계가 그대로다.
- **제목을 바꾸지 않고 표지를 더하는 이유:** 기존 e2e가 제목 문구에 의존하고, 표지가 같은 구획 전체를 "생성된 내용"으로 규정한다. 이의 반사 줄처럼 사람이 쓴 항목이 섞이는 경우도 같은 표지 아래 둔다(항목별 구분은 후속).

## Verification

**Commands:** (`set -o pipefail`, run-owned 로그, `RUST_LOG` 해제, 컨테이너에서 물려받은 `CARGO_TARGET_DIR`)
- `cargo fmt --check`; `cargo clippy --workspace --all-targets --features ideapot-adapters/pg -- -D warnings` -- expected: exit 0
- `cargo test --workspace` -- expected: exit 0(기존 golden 무변경)
- `DATABASE_URL=… cargo xtask conformance`; PG ignored suite -- expected: exit 0
- RustFS가 있는 PG·Turso compose e2e -- expected: 전체 spec 통과
- 라이선스 deny와 NOTICE diff -- expected: exit 0
- `git diff --stat <baseline> -- crates/domain/tests/golden/` -- expected: 새 파일만, 수정 없음
