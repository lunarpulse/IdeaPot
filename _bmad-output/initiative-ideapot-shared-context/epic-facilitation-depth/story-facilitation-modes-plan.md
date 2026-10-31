---
title: '나머지 퍼실리테이션 방식과 직접 기여 구분'
type: 'feature'
ticket: '2'
created: '2026-10-31'
status: 'built'
baseline_revision: '31f0335dd6a81a7a741e9cd045c3c0b6089f71f1'
route: 'full'
route_source: 'auto'
risk: 'medium'
review: 'quick'
review_source: 'pinned'
lenses_ran: []
review_loop_iteration: 0
followup_review_recommended: false
context:
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-facilitation-depth/epic-facilitation-depth.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-facilitation-depth/story-facilitation-mode-tracer-plan.md'
warnings: []
deferred: []
---

<intent-contract>

## Intent

**Problem:** 4.1은 명료화 방식 하나만 고를 수 있다. CAP-8은 명료화·상충 탐지·소수 관점 수집·통찰 생성·소크라테스식 질문 다섯 방식을 요구한다.

**Approach:** 4.1의 선택·검증·기록·표시 계약을 그대로 두고 허용 값을 다섯으로 넓힌다. 방식마다 assembler가 소유한 한 문단의 중립 지침을 prompt에 더한다. 응답 JSON 스키마와 "판정하지 않는다" 규칙은 모든 방식에서 같다. AI 생성 통찰·가설은 계속 "생성된 내용(검증 아님)"이고 claim으로 자동 생성되지 않으며 AI 없이 직접 기여하는 길이 그대로 열려 있다.

## Boundaries & Constraints

**Always:**

- 허용 값(닫힌 집합, 소문자): `clarification`, `conflict_detection`, `minority_views`, `insight_generation`, `socratic`. 그 밖의 문자열(빈 문자열·공백·대소문자 변형 포함)은 4.1처럼 모델 호출·commit 전에 Invalid다. 방식은 질문마다 사람이 고르고 미선택으로 시작하며 질문 한 건이 끝나면 선택이 "Choose explicitly"로 돌아간다.
- 지침(방식당 한 문단, 영어 prompt 문구는 구현이 정한다): 명료화 = 모호한 용어·전제를 짚고 기록된 근거·가설·미확인을 구분한다. 상충 탐지 = 기록된 claim·opinion·조건 사이의 충돌을 양쪽 모두 기록대로 중립적으로 보이되 누가 옳은지 판정하지 않는다. 소수 관점 수집 = 기록된 것 중 소수이거나 아직 다뤄지지 않은 관점을 드러내되 수나 발언량을 권위로 보지 않는다. 통찰 생성 = 기록에서 가설·통찰을 제안하되 검증되지 않은 가설로 표시한다. 소크라테스식 = 결론을 단정하지 않고 질문을 통해 이해를 돕는다(질문은 미확인과 후속 질문 필드에 담는다). 모든 방식에서 응답 스키마는 같고 기록된 진술을 확정된 사실로 말하지 않는다.
- 4.1의 모든 계약을 방식 다섯에 똑같이 적용한다: `EvidenceUsed`·receipt·turn에 방식 문자열 기록(값만 넓어짐, 바이트 형식 불변), 멱등 digest(`0xfe`+값, 방식이 바뀌면 Conflict), 방식 줄 위치(이의 frame 뒤·사용자 입력 앞), 소유자에게만 방식 표시(공유 답변에는 안 보임), 가짜 모델의 위조 불가 반사.
- `PRIVATE_QUESTION_ASSEMBLY_VERSION`을 `private-question-v7`로 올린다(v6 답변은 명료화만 있었다). v6 단정은 같은 변경에서 v7로 바꾼다. `share-summary-v3`은 그대로다.
- S-03 선택 상자에 다섯 option을 더한다(표시 이름: Clarification, Conflict detection, Minority views, Insight generation, Socratic questioning). 답변의 방식 표시는 "Facilitation mode: <표시 이름>"이다.
- 이의 질문(3.12)에서 방식과 이의를 함께 쓸 수 있다(4.1과 같은 순서). 응답 검증(근거·가설·미확인이 모두 비면 거부, 후속 질문만 있는 응답은 이의 질문에서만 유효)은 바꾸지 않는다.
- 직접 기여: AI 방식 선택·답변은 claim·opinion·insight를 자동 생성하지 않는다. AI 없이 workbench에서 직접 기여하는 길과 그 폼은 그대로다.

**Never:**

- 응답 JSON 스키마·`ModelAnswer`·`AiAnswerWire` 변경, 방식을 질문 동등성 판정에 쓰는 것(4.3), 방식 자동 선택·추정, 새 이벤트·migration·`ChangeKind`, 기존 golden hex 수정.
- 방식 문구에서 사실 판정·합의 암시·사람 비난을 요구하지 않는다.

## I/O & Edge-Case Matrix

| Scenario | Input / State | Expected Output / Behavior | Error Handling |
|----------|--------------|---------------------------|----------------|
| 다섯 방식 | 각 값 선택 | prompt에 그 방식의 지침, `EvidenceUsed`·receipt·turn·표시에 그 방식 | 없음 |
| 미선택 | 방식 없음 | 4.1과 같음(바이트·digest·표시 불변) | 없음 |
| 알 수 없는 값 | `Socratic`·`conflict-detection`·빈 문자열 등 | 모델 호출·commit 없음 | Invalid |
| 같은 command, 다른 방식 | 방식 변경 | commit 없음 | Conflict |
| 이의 + 방식 | 둘 다 | 이의 frame → 방식 줄 → 본문 | 없음 |
| v6 이전 답변 | 명료화 또는 방식 없음 | 그대로 읽힘 | 없음 |
| AI 생성 통찰 | 통찰 생성 방식 답변 | "생성된 내용(검증 아님)", claim 수 불변 | 없음 |
| 직접 기여 | AI 없이 claim 기록 | 기존과 같이 가능 | 없음 |
| 공유된 답변 | 받는 사람 | 방식 라벨 없음 | 없음 |
| 승인 없음·한도 소진 | 방식 선택 | 기존 거부·상태 | 기존 오류 |
| 요약 | share-summary | 방식 없음 | 없음 |

</intent-contract>

## Code Map

- `crates/application/src/services/{ai_session.rs,context_assembler.rs}` -- 허용 집합 검증, 방식별 지침, `private-question-v7`
- `crates/web/src/{routes.rs,sharing.rs}` -- 선택 option 다섯, 표시 이름
- `crates/server/src/test_model.rs` -- 다섯 방식의 위조 불가 반사
- `crates/application/tests/*.rs`(v6→v7 단정, 방식별 prompt), `crates/wire/tests/facilitation_mode.rs`
- `e2e/facilitation-mode.spec.ts`(확장) 또는 새 spec, README

## Tasks & Acceptance

**Execution:**

- [ ] application -- 닫힌 집합 확장과 방식별 지침, v7, 단위 테스트(다섯 방식 prompt 도달, 순서, 거부, replay·Conflict, 요약 None)
- [ ] web·test-kit -- 선택 option·표시 이름, 가짜 모델 반사
- [ ] e2e·README -- 다섯 방식 선택·표시·재열기, AI 생성 내용이 claim으로 생기지 않음, 직접 기여 가능, 공유 답변에 방식 비노출

**Acceptance Criteria:**

- Given 다섯 방식 각각, when 질문하면, then 그 방식의 지침이 prompt에 도달하고 비공개 답변에 방식과 생성 표지가 보인다.
- Given 통찰 생성 방식의 답변, when 확인하면, then claim이 자동 생성되지 않고 직접 기여는 가능하다.
- Given 허용 집합 밖의 값, when 제출하면, then 모델 호출 없이 거부된다.
- Given 기존 golden과 ledger 바이트, when 테스트를 돌리면, then 그대로다.
- Given PG·Turso compose, when 등록된 e2e 전체를 돌리면, then 모두 통과한다.

## Implementation Notes

- application 허용 집합을 소문자 다섯 값으로 넓혔다. assembler는 방식마다 소유한 중립 지침 문단을 이의 frame 뒤·사용자 입력 앞에 넣고 `private-question-v7`을 기록한다. 요약 버전·응답 스키마·기존 golden·저장 형식은 그대로다.
- S-03 선택 option과 소유자 답변의 표시 이름을 다섯 방식으로 확장했다. 미선택·질문 후 초기화·재시도 식별·공유 답변 경계는 기존 4.1 경로를 유지한다.
- test-kit은 선택한 방식의 정확한 assembler 문단만 반사한다. 다섯 방식의 사용자 필드 위조·이의 병용, prompt 도달·다른 문단 배제·순서, 저장·replay·방식 변경 Conflict, 닫힌 집합 거부, wire 왕복을 회귀 테스트로 덮는다.
- 등록된 기존 e2e spec을 확장하여 네 새 방식의 선택·표시·재열기와 claim 수 불변, 통찰 생성 후 직접 claim 기록을 확인한다. compose·Playwright·workspace gate는 이 실행 범위 밖이며 targeted 결과와 미검증 항목은 구현 인계에 기록한다.
- 리뷰 보완: 직접 claim 기록 e2e는 공유 `form` helper로 닫힌 disclosure를 연 뒤 `commit` helper로 제출 응답·`Committed.`·workbench 재읽기를 기다린다. 통찰 생성 지침에도 기록된 진술을 확정 사실로 취급하지 않는다는 금지 문구를 명시했다.

## Plan Change Log

## Review Triage Log

### 2026-10-31 - Review pass (gpt-6.1-terra high)
- verdicts: 2 findings - high 1, medium 0, low 1, false 0, maybe-false 0
  - `[high]` `[patch]` 새 e2e의 직접 claim 단계가 닫힌 `<details>` 안의 "Record claim" 폼을 role 질의로 바로 찾아 항상 시간 초과였다. patch: 공용 `form`·`commit` helper로 폼을 열고 commit 완료를 기다린다.
  - `[low]` `[patch]` `insight_generation` 지침에만 "기록된 진술을 확정된 사실로 다루지 않는다" 문구가 없었다. patch: 추가(방식 표지 접두는 그대로).

## Design Notes

- **값 집합만 넓히는 이유:** 4.1이 기록·digest·표시 계약을 이미 방식 문자열로 일반화했다. 새 방식은 허용 값과 지침 문단과 UI option만 더한다.
- **v7로 올리는 이유:** assembler가 만드는 prompt의 종류가 늘어났고 버전은 assembler를 가리킨다.
- **스키마를 바꾸지 않는 이유:** 방식마다 출력 형태를 달리하면 파싱·검증·공유 모델이 갈라진다. 소크라테스식도 같은 필드(미확인·후속 질문)를 쓴다.

## Verification

**Commands:** (`set -o pipefail`, run-owned 로그, `RUST_LOG` 해제, 컨테이너에서 물려받은 `CARGO_TARGET_DIR`)
- `cargo fmt --check`; `cargo clippy --workspace --all-targets --features ideapot-adapters/pg -- -D warnings` -- expected: exit 0
- `cargo test --workspace` -- expected: exit 0(기존 golden 무변경)
- `DATABASE_URL=… cargo xtask conformance`; PG ignored suite -- expected: exit 0
- RustFS가 있는 PG·Turso compose e2e -- expected: 전체 spec 통과
- 라이선스 deny와 NOTICE diff -- expected: exit 0
- `git diff --stat <baseline> -- crates/domain/tests/golden/` -- expected: 변경 없음

## Auto Run Result

- status: built (2026-10-31)
- gate(리뷰 patch 뒤 `/tmp/ideapot-42-gates-run2`, e2e 수정 뒤 `run3`): fmt·workspace clippy(pg)·clippy(s3)·clippy(extract) 0, `cargo test --workspace` 889 passed / 0 failed, extraction 0, local blob·RustFS s3 blob 0, PG 18.6 ignored suite 0, `cargo xtask conformance` 0, `cargo xtask verify` 0, wasm build 0, wasm32 clippy 0, 라이선스 deny·NOTICE diff 0, Turso compose e2e 51 passed, PG compose e2e 51 passed. golden hex 무변경.
- 리뷰는 gpt-6.1-terra high로 수행했다. 지적 2건(high 1, low 1)을 patch로 닫았다.
- gate 중 고친 것: 새 e2e의 직접 claim 단계가 공용 `Choice` select에 `getByLabel(…, { exact: true })`를 써 시간 초과였다(select의 option 문구가 label 안에 있어서). exact 없이 부분 일치로 바꿨다. 같은 함정은 4.1 지시에 있었지만 구현이 놓쳤다.
- 운영: 리뷰 도중 게이트를 중단하면서 고아 `cargo test --workspace` 프로세스가 남아 구현자의 cargo와 겹쳤다. 바로 종료했고 결과에는 영향이 없다(게이트를 처음부터 다시 돌렸다).
- 남은 위험: 방식 지침은 영어 한 문단씩이며 실제 모델의 준수는 가짜 모델 테스트로 보증되지 않는다. 방식은 질문 동등성(4.3)에 아직 쓰이지 않는다.
