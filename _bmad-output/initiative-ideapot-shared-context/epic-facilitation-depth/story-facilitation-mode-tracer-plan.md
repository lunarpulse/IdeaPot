---
title: '퍼실리테이션 방식 tracer: 명료화 방식 선택'
type: 'feature'
ticket: '1'
created: '2026-10-31'
status: 'built'
baseline_revision: '796afb995966b64d1a2b864191ee1748920c5251'
route: 'full'
route_source: 'auto'
risk: 'high'
review: 'quick'
review_source: 'pinned'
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

- `facilitation_mode`는 선택적 문자열로 유지하고 application에서 `clarification`만 허용한다. 미선택 canonical·JSON·digest는 필드를 생략하며, 선택값은 `0xfe` 구분 뒤 digest에 추가한다.
- 방식은 `EvidenceUsed` → memory·PG·Turso의 `SessionProvenance` → 소유자 turn으로 전달하고 receipt에도 남긴다. 공유 답변 JSON과 stale·lineage·context guard에는 넣지 않는다.
- assembler 버전은 미선택을 포함하여 `private-question-v6`로 올린다. 방식 지침은 사용자 필드 앞, 선택 이의의 길이 frame 뒤에 둔다. 가짜 모델은 이 위치의 정확한 assembler 줄만 반사한다.
- S-03은 공유 `Choice` 대신 id로 연결한 label/select를 사용한다. 질문 성공 후 선택을 초기화하고 재시도 식별에는 방식을 포함한다. 생성 표지는 공통 `AnswerBody`, 방식 표시는 비공개 turn에만 둔다.
- 기존 golden hex는 수정하지 않고 방식이 있는 `EvidenceUsed` golden만 추가한다. 전체 compose·Playwright·workspace gate는 이 구현 실행에서 돌리지 않으며 targeted 검증 결과는 인계 보고에 기록한다.
- 통합 e2e에서 확인한 기존 partial-perspective의 heading 인접 계약을 보존하도록 생성 표지를 partial notice·접근 불가 근거 개수 뒤, Evidence 제목 앞에 둔다. SSR 회귀 테스트는 이 순서를 직접 단정한다.
- 리뷰 보강: 전송 중단 후 같은 방식 재시도는 command id 유지, 방식 변경 재시도는 새 id·새 방식 전송을 e2e로 확인한다. 수동 follow-up 클릭과 구조상 자명한 부재 단정은 제거하고 Node 호환성을 위해 일반 Promise deferred를 쓴다.

## Plan Change Log

- 2026-10-31 (리뷰 후): intent-contract는 바꾸지 않고 해석을 명확히 한다. "받는 사람에게 방식이 보이지 않는다"는 소유자 쪽 방식 라벨과 근거 사용 기록(provenance) 필드에 대한 약속이다. test-kit 가짜 모델이 답변 근거 문장에 쓰는 "Facilitation mode: clarification"은 공유되는 답변 내용의 일부이며 production 모델의 출력 문구가 아니다.

## Review Triage Log

### 2026-10-31 - Review pass (gpt-6.1-terra high)
- verdicts: 4 findings - high 0, medium 0, low 4, false 0, maybe-false 0
- findings:
  - `[low]` `[patch]` 재시도 규칙(방식이 바뀌면 새 command id)을 덮는 테스트가 없다. patch: e2e에서 첫 `ask_topic_ai`를 한 번 중단하고 같은 방식 재제출은 같은 command id, 방식 변경 재제출은 다른 id와 `facilitation_mode`를 단정한다.
  - `[low]` `[bad_spec]` 가짜 모델 근거 문구가 공유 답변에 실려 수신자에게 보인다. 계약 해석을 위 Plan Change Log로 명확히 했고 코드는 바꾸지 않는다.
  - `[low]` `[patch]` `sharing.rs` 단위 테스트와 수신자 e2e의 "방식 라벨 없음" 단정이 구조상 실패할 수 없다. patch: 지우거나 소유자 turn(`Some`)에는 라벨이 있고 같은 답변으로 만든 공유 화면에는 없음을 보는 단정으로 바꾼다.
  - `[low]` `[patch]` follow-up 클릭 단계는 follow-up이 수동 텍스트라 아무것도 검증하지 못한다. patch: 지우거나 "수동 follow-up이 제출·방식 변경을 하지 않음" 단정으로 바꾼다.
- 확인 요청: e2e의 `Promise.withResolvers`가 Playwright 이미지의 Node에서 지원되는지 확인하고, 불확실하면 쓰지 않는다.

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

## Auto Run Result

- status: built (2026-10-31)
- gate(`/tmp/ideapot-41-gates-run1`, 리뷰·e2e 수정 뒤 `run2`~`run6`): fmt·workspace clippy(pg)·clippy(s3)·clippy(extract) 0, `cargo test --workspace` 886 passed / 0 failed, extraction 0, local blob·RustFS s3 blob 0, PG 18.6 ignored suite 0, `cargo xtask conformance`(세 backend) 0, `cargo xtask verify` 0, wasm build 0, wasm32 clippy 0, 라이선스 deny·NOTICE diff 0, Turso compose e2e 47 passed, PG compose e2e 47 passed(`run6`; 새 `facilitation-mode.spec.ts` 포함). 기존 golden hex 무변경, 새 golden 1개만 추가.
- 리뷰는 gpt-6.1-terra high(`reviewer`)로 수행했다. 지적 4건(low)을 patch 3건·계약 해석 명확화 1건으로 닫았다.
- gate 중 고친 것: (1) 생성 표지를 partial 표지 앞에 두어 기존 `partial-perspective` e2e의 DOM 인접 단정이 깨졌다 — 표지를 partial·접근 불가 개수 뒤, Evidence 앞으로 옮기고 순서 회귀 테스트를 더했다. 리뷰는 다른 spec이 영향받지 않는다고 보고했으나 놓친 것이다. (2) `private-revision.spec.ts`가 "Reading shared content…" 비동기 상태를 비교하던 것을 settle 뒤 비교하도록 고쳤다.
- PG e2e 불안정: 5번의 PG 실행 중 `invariant-impact`(2회)·`withdrawal`(1회)이 다중 사용자 합의 단계에서 한 번씩 실패했고 같은 코드의 수동 전체 실행 3회와 `run6`은 통과했다. 4.1 변경과 연결되는 위치가 아니고(3.7·3.9·3.13·3.15 gate에서도 같은 종류가 있었다) deferred-work에 패턴을 기록했다.
- 남은 위험: 가짜 모델의 방식 표지는 공유 답변 내용으로 보인다(test-kit 전용). 방식은 `clarification` 하나뿐이다(4.2).
