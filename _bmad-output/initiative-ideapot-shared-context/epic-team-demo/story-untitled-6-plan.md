---
title: '맥락 조립과 일부 관점이 빠짐: 입력 예산 안의 이견·조건·불확실성 범위 표시'
type: 'feature'
ticket: '6'
created: '2026-10-19'
status: 'built'
baseline_revision: '6c1d450e379869a0696704fa3ffb14a84f941e3a'
route: 'full'
route_source: 'auto'
risk: 'high'
review: 'quick'
review_source: 'pinned'
lenses_ran: [quick]
review_loop_iteration: 0
followup_review_recommended: false
context:
  - '{project-root}/CONVENTIONS.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/architecture-ideapot-shared-context/architecture-ideapot-shared-context.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md'
warnings: [oversized]
deferred: []
---

<intent-contract>

## Intent

**Problem:** S-03 질문의 모델 입력은 사안 제목·목적·질문·이전 대화뿐인 얇은 조립(`ai-thin-v1`)이다. 사안의 이견·조건·불확실성 기록(1.5)을 모델에 넣지 않고, 입력 예산이 없어 무엇이 빠졌는지도 알리지 않는다. 그래서 AI 답이 전체 분석처럼 보인다(AD-9, D46, CAP-9 위반).

**Approach:** `ContextAssembler`에 버전 있는 private-question 조립 규칙을 둔다. 이 규칙은 작업면 snapshot에서 수신자가 볼 수 있는 미해결 이견·조건·불확실성 기록을 후보로 모으고 AD-8로 다시 확인한다. 각 후보가 데이터 처리 범위 안인지 확인한 뒤 배포 설정의 입력 예산 안에서 조립한다. 다 담지 못하면 AI 출력에 빠진 기록의 종류·개수·상세 경로를 저장하고, S-03 답 첫머리에 "Some perspectives are missing."을 표시한다. `e2e/partial-perspective.spec.ts`로 검증한다.

## Boundaries & Constraints

**Always:**
- 모델 입력은 `ContextAssembler`만 만든다. 후보는 같은 사안의 작업면 snapshot에서 읽는다. 판정은 `AccessService::filter_evidence_snapshot`으로만 한다. 거부된 후보는 본문을 읽지 않고, 프롬프트·개수·저장 메타데이터·DOM 어디에도 넣지 않는다. 판정을 통과한 ref의 본문만 `ContentStorePort`에서 읽는다. 제공자 호출 전 기존 사안 재판정과 version 비교를 유지한다.
- 관점 기록의 정의는 S-02 요약 분류를 따른다. 미해결 이견은 두 끝 주장을 모두 볼 수 있는 `Disputes` 관계 하나하나다. 조건은 현재 상태가 조건부 가정·if 전제인 주장과 모든 Proposed 불변 조건이다. 불확실성은 현재 상태가 불확실성인 주장이다. 각 기록은 현재 version(마지막 검토 상태·현재 조건, 불변 조건의 마지막 수정)으로 조립한다.
- 입력 예산은 배포 설정 `IDEAPOT_CONTEXT_INPUT_BUDGET`이다. 단위는 문자(Unicode scalar value)이고 양의 정수여야 하며, 코드에 기본값을 두지 않는다. 사안 제목·현재 목적·현재 질문은 항상 넣고 예산에 세지 않는다. 예산은 그 밖의 블록(관점 기록, 이전 대화)에만 쓴다. 출력마다 적용한 예산 값을 함께 저장한다.
- 데이터 처리 범위: 보낼 모든 후보의 사안 ID가 현재 승인(`permits("openai", model_id, "demo", topic_id)`) 안이어야 한다. 하나라도 범위 밖이거나 알 수 없으면 모델을 부르지 않고 commit도 하지 않는다(`Denied`).
- 빠진 관점 정보(종류, 상세 경로 대상 ID, 예산)는 AI 출력 본문(answer JSON)에 application이 덮어써서 저장한다. 그래서 새로고침·재시도 receipt에도 남는다. 모델이 준 값은 믿지 않는다. 접근 불가 근거 개수(`inaccessible_evidence_count`, `EvidenceUsed.excluded_count`)와 섞지 않는다.
- `EvidenceUsed`는 새 규칙 버전 `private-question-v2`(이름 붙은 상수)를 기록하고, 실제로 넣은 ref와 이벤트 ID만 담는다. 모델 프롬프트도 빠진 종류·개수를 밝히고, 전체 분석처럼 답하지 말라고 지시한다.
- S-03 문구는 영어다. 표시는 기호 `◐`(aria-hidden)와 텍스트로 한다. 개수가 0인 종류는 쓰지 않고, 단수·복수를 맞춘다. 빠진 기록마다 S-02 앵커로 가는 링크를 둔다.

**Never:** 범위 분할 다중 호출, 관점 기록의 비공개화나 새 공개 범위, 자료(Material) 본문·검증된 사실·`DependsOn`을 새로 조립에 넣기, 진행 중·부분완료 상태, S-04/S-08/S-10 표시(entry 7·10·12 이후), 새 이벤트 유형이나 기존 이벤트 필드·canonical 바이트·golden 변경, 마이그레이션 추가, seed fixture schema 변경, OpenAI adapter의 structured-output schema 변경, 클라이언트가 보낸 예산·범위·개수 신뢰, 로그에 프롬프트·본문 남기기를 하지 않는다. `crates/positive-controls/*`와 레거시 경로는 바꾸지 않는다.

## I/O & Edge-Case Matrix

| Scenario | Input / State | Expected Output / Behavior | Error Handling |
|----------|--------------|---------------------------|----------------|
| 모두 들어감 | 관점 기록과 대화가 예산 안 | 프롬프트에 모든 관점 기록, 답에 표시 없음, 빠진 목록 빈 값 | — |
| 예산 초과 | 일부 관점 기록이 남은 예산보다 큼 | 들어가지 않는 기록은 건너뛰고 다음 기록을 계속 시도(first-fit). 빠진 기록은 종류별로 세고 답 첫머리에 표시와 링크. 프롬프트에도 빠진 개수 | — |
| 예산보다 큰 단일 기록 | 기록 하나가 예산 전체보다 큼 | 빠짐으로 셈 | — |
| 볼 수 없는 기록 | 다른 사안의 이견, 남의 "Only me" 자료, 남의 비공개 세션, 판정 거부 후보 | 넣지도 세지도 않음. 이름·ID가 답·DOM에 없음. 판정 거부는 기존 접근 불가 근거 개수에만 반영 | — |
| 이전 대화 | 관점 기록 뒤 남은 예산 | 최신 turn부터 연속으로 들어가는 만큼 넣고 시간순으로 씀. 빠진 turn은 관점 개수에 들지 않음 | — |
| 예산 미설정·0·숫자 아님 | `IDEAPOT_CONTEXT_INPUT_BUDGET` 없음 | 세션 열기·질문 거부, 모델 호출·commit 없음 | 질문 한도 미설정과 같은 `request denied` |
| 범위 밖 후보 | 승인이 사안을 포함하지 않거나 provider·모델 불일치 | 모델 호출·commit·차감 없음, 입력 보존 | `Denied` |
| 재시도 | 같은 command ID·같은 질문 | 원래 답(빠진 관점 정보 포함), 모델 재호출 없음 | — |
| 조립 중 변경 | snapshot 사이에 사안 version·권한이 바뀜 | 호출·commit 없음 | `Conflict` |
| 이전 답 | 이 스토리 전에 저장된 답(필드 없음) | 표시 없이 그대로 렌더링 | — |

</intent-contract>

## Code Map

- `crates/application/src/services/context_assembler.rs:1-73` -- 지금의 `ContextAssembler::private_question`(후보 → prompt, 중복 없는 `used_event_ids`, 이력은 질문·답 ref가 둘 다 허용될 때만 들어감, 한국어 label prompt)과 `AssembledContext`, 단위 테스트 `:75-214`. 이것을 v2 규칙으로 바꾼다(예산, 관점 후보, 빠짐 계산, 범위 확인). 이력 답은 저장된 raw JSON이 아니라 파싱한 답 필드로 쓴다.
- `crates/application/src/services/ai_session.rs:233-510` -- `ask_question`. 순서: guard·idempotency `:246-269`, 세션 판정 `:270-292`, 한도·승인·`permits` `:293-306`, ref·event ID 예약 `:307-315`, 현재 제목·목적 `:319-323`, 후보 생성·`filter_evidence_snapshot` `:324-361`, 본문 읽기 `:362-387`, 조립 `:388-390`, 재판정 `:391-405`, 모델 `:406-420`, `inaccessible_evidence_count` 덮어쓰기 `:421`, `assembly_version: "ai-thin-v1"` 리터럴 `:432`, batch `:475-505`. 여기에 `workbench: &dyn WorkbenchReadPort`와 `input_budget: Option<u32>`를 더한다(`open_ai_session`의 `question_limit: Option<u32>` 선례 `:110-132`). 작업면 snapshot의 `access.facts.version`이 `topic_snapshot`과 다르면 `Conflict`다.
- `crates/application/src/services/workbench.rs:48-200` -- 비공개 `Fold`(`claims: BTreeMap<Uuid, ClaimRefs{current: ClaimRecorded, version, reviews}>`, `relations: Vec<ClaimRelated>`, `invariants: BTreeMap<Uuid, InvariantRefs>`, `from_snapshot`). 현재 상태·조건 해석을 하나로 유지하려고 이것을 `pub(crate)`로 열어 재사용한다. 요약 분류 기준은 `summarize` `:519-689`. 요약 문자열을 파싱해 개수를 만들지 않는다.
- `crates/application/src/ports/workbench.rs:7-22`(`WorkbenchSnapshot{access, events, handles}`, `workbench_snapshot`), `ports/ai_session.rs:11-81`(`ModelRequest`, `ModelAnswer`(`inaccessible_evidence_count`는 `#[serde(default)]`), `AiSessionView`, `SessionTurn`). 빠진 관점 타입은 `ModelAnswer` 옆에 `#[serde(default)]`로 둔다.
- `crates/application/src/services/access.rs:10-30,118-170` -- `EvidenceCandidate{reference, topic_id, private_owner, event_id}`, `filter_evidence_snapshot`(거부 개수와 이유). `crates/domain/src/claim.rs:9-48,75-171`(`EpistemicState`, `RelationKind::Disputes`, `ClaimRecorded.condition/scope: Option<ContentRef>`). `crates/domain/src/ai_session.rs:49-92` `EvidenceUsed`는 바꾸지 않는다(문자열 필드 값만 새 규칙 버전).
- `crates/application/tests/ai_session.rs`(호출 `:339-1068`, `ReadFixture` `:31`; memory 쪽 workbench snapshot이 없으면 같은 access snapshot을 주는 fixture 필요), `tests/workbench.rs:976-1040`(`CaptureModel`로 prompt 단언, 실제 작업면 흐름이 있는 통합 테스트 자리, `AiReader` `:867`), `crates/adapters/tests/pg_ai_session.rs:230-340`, `pg_workbench.rs:482` -- `ask_question` 호출부 전부.
- `crates/application/src/testkit/commit_memory.rs:475-531`, `crates/adapters/src/pg/topic_store.rs:1031-1095` -- 두 backend의 `WorkbenchReadPort`. 그대로 쓴다.
- `crates/wire/src/lib.rs:542-555` -- `AiAnswerWire`. 빠진 관점 목록(종류 + 앵커 대상)을 더한다. AD-8을 통과한 ID만 담는다.
- `crates/web/src/routes.rs:178-216`(`session_payload`가 저장 JSON → wire), `:290-377`(`open_topic_ai_session`·`ask_topic_ai`의 설정 확인과 호출; `state.workbench_read` 사용), `:1179-1212`(S-03 답 article: "Private AI response" h3 뒤에 표시를 맨 처음 둔다. 기존 접근 불가 문장 `:1184-1188`과 따로 둔다).
- `crates/web/src/workbench.rs:178-191,228-239` -- 불변 조건 article에 `id="invariant-{id}"`, Disputes 관계 줄에 `id="relation-disputes-{from}-{to}"`를 더한다(주장은 이미 `claim-{id}` `:203`).
- `crates/web/src/app_state.rs:34-38`, `crates/server/src/main.rs:94-100,145-149`, `crates/server/tests/{topic_detail_access.rs:196,topic_workbench_access.rs:171}` -- `ai_context_input_budget: Option<u32>`(양수만). `IDEAPOT_QUESTION_LIMIT` 읽기와 같은 방식이다.
- `crates/server/src/test_model.rs:32-56` -- 가짜 모델은 prompt hash를 표식으로 넣는다. 바꾸지 않는다.
- `.env.example:20-29`, `docker-compose.yml:24-36,50-61,97-108`, `README.md:228-288` -- 설정 문서. e2e profile은 app-e2e와 playwright에 같은 작은 예산을 준다.
- `e2e/playwright.config.ts:3-14`(`testMatch` 명시 목록), `e2e/topic-workbench.spec.ts:24-33,366-396`(fixture 복제·두 사안 seed, `signIn`/`ready`/`form`/`commit` 도우미; 공유 모듈은 없으므로 새 spec에 필요한 것만 복사), `e2e/ai-session.spec.ts:57-80`(세션 열기·질문·답 article 선택자).
- 지킬 것: `domain`의 순수성(xtask), `adapters`는 `domain`에 직접 의존하지 않음, web은 wasm-clean(`xtask/src/main.rs:438-548`). 이름은 `CONVENTIONS.md` 규칙을 따르고 금지 동사(Create/Update/Change/Delete/Post/Fetch/Load/Do)는 쓰지 않는다.

## Tasks & Acceptance

**Execution:**
- [x] `crates/application/src/ports/ai_session.rs` -- `ModelAnswer`에 `#[serde(default)]` 빠진 관점 정보(적용 예산, 빠진 기록 목록: 종류 + 대상)와 그 타입을 더한다 -- 출력에 붙어 이동하는 표시
- [x] `crates/application/src/services/{workbench.rs,context_assembler.rs}` -- `Fold` 재사용을 열고, v2 규칙(상수, 관점 후보 정렬, 예산 first-fit, 이력 채우기, 범위 확인, 빠진 정보, 프롬프트 표시)과 단위 테스트를 만든다 -- AD-9·AD-11
- [x] `crates/application/src/services/ai_session.rs` -- `ask_question`에 작업면 snapshot, 후보 판정, 허용 본문 읽기, version 비교, 예산 미설정 거부, 빠진 정보 덮어쓰기, 규칙 버전 상수를 더한다 -- 단일 경로
- [x] `crates/application/tests/{ai_session.rs,workbench.rs}` -- 호출부를 갱신하고 I/O 매트릭스 전 행을 테스트한다(memory 작업면 흐름 + `CaptureModel`로 prompt·`EvidenceUsed.used_content`·저장 답 단언) -- 회귀
- [x] `crates/adapters/tests/{pg_ai_session.rs,pg_workbench.rs}` -- 호출부를 갱신하고, PG에서 예산 초과 답의 빠진 정보가 저장·재조회되는지 단언한다 -- backend 동등
- [x] `crates/wire/src/lib.rs`, `crates/web/src/{routes.rs,app_state.rs,workbench.rs}`, `crates/server/src/main.rs`, `crates/server/tests/*` -- wire 필드, 설정 주입·확인, S-03 표시와 링크, S-02 앵커 -- UI
- [x] `.env.example`, `docker-compose.yml`, `README.md` -- 설정 변수, 운영 기본값(`.env.example`, compose app은 `12000`), e2e profile의 작은 값(`${IDEAPOT_E2E_CONTEXT_INPUT_BUDGET:-1500}`를 app-e2e와 playwright의 `IDEAPOT_CONTEXT_INPUT_BUDGET`으로), native e2e 명령 -- 배포
- [x] `e2e/partial-perspective.spec.ts`, `e2e/playwright.config.ts` -- verify 흐름(아래 AC)과 `testMatch` 등록 -- verify

**Acceptance Criteria:**
- Given e2e 서버가 작은 입력 예산 B(`IDEAPOT_CONTEXT_INPUT_BUDGET`, spec도 같은 값을 읽음)로 떠 있음. 사안 A는 준호(tracer_owner) 소유이고 지민(tracer_observer)은 구성원이다. 사안 B는 지민 소유이고 준호는 구성원이 아니다. 둘 다 처리 승인됨. 지민이 A에 "Only me" 자료와 그것을 인용한 짧은 조건부 가정을 기록하고, A에서 비공개 AI 질문을 하고, B에 불확실성 주장과 Disputes 관계를 기록한다. when 준호가 A에 짧은 if 전제를 기록하고 질문하면, then 그 답에는 "Some perspectives are missing."이 없다. when 준호가 다시 길이가 B보다 긴 불확실성 주장 하나와 조건부 가정 하나, 그리고 그 조건부 가정이 if 전제에 반론하는 관계를 기록하고 질문하면, then 새 답 첫머리에 "Some perspectives are missing."과 "Records not reflected in this answer: 1 unresolved dissent, 1 condition, 1 uncertainty."가 보인다. 세 링크는 각각 그 기록의 S-02 앵커로 가고, 문구에는 접근 불가 근거가 섞이지 않는다. 페이지를 새로고침해도 표시가 남는다. 지민의 자료 제목·비공개 질문과 사안 B의 주장 문구는 준호의 DOM·접근성 트리·페이지 제목에 없다.
- Given e2e 예산 설정, when `tracer`·`ai-session`·`access-boundary`·`topic-workbench` spec과 `seed_rerun`을 실행하면, then 1.1–1.5 동작이 그대로 통과한다.

## Implementation Notes

- 구현 형태: `ContextAssembler::perspectives`(`services/context_assembler.rs`)는 `pub(crate)`로 연 `workbench::Fold`에서 현재 상태를 읽고, 기록을 만든 이벤트의 snapshot 순서로 `PerspectiveRecord`(빠짐 정보 + AD-8 후보 ref)를 만든다. `ask_question`은 이 후보를 기존 `filter_evidence_snapshot` 호출에 같이 넣는다. ref가 하나라도 거부된 기록은 건너뛰고, 허용된 기록만 데이터 처리 범위를 확인한 뒤 본문을 읽는다. 작업면 snapshot의 사안 version이 접근 snapshot과 다르면 `Conflict`다. `private_question`은 허용된 모든 후보의 범위를 다시 확인하고, 관점 → 최신 대화 순서로 first-fit을 한다. 이력 답은 JSON이 아니라 답 필드로 렌더링하고, 항목마다 근거·가설·미확인·후속 질문 라벨을 붙인다. 빠짐 정보는 `ModelAnswer.partial_perspective{input_budget, missing[{kind, target}]}`에 application이 덮어쓴다. 규칙 버전은 상수 `PRIVATE_QUESTION_ASSEMBLY_VERSION = "private-question-v2"`다. `ask_question`의 새 인자는 `workbench: &dyn WorkbenchReadPort`(reader 다음)와 `input_budget: Option<u32>`(마지막)다.
- UI: `routes.rs`의 `PartialPerspectiveNotice`가 "Private AI response" 바로 뒤, 접근 불가 문장 앞에 표시한다. 링크 순서는 빠진 목록 순서(ledger 순)이고, 개수 문장은 이견 → 조건 → 불확실성 순서다. `workbench.rs`는 불변 조건 article에 `invariant-{id}`, Disputes 관계 줄에 `relation-disputes-{from}-{to}` id를 단다.
- 구현 subagent 뒤 메인 세션이 더한 것: (1) `application/tests/workbench.rs`의 `access_denied_perspective_records_are_skipped_and_only_counted_as_inaccessible_evidence`. 다른 사안 주장을 snapshot에 끼워 넣은 `ForeignRecordWorkbench`로, 거부된 관점 후보가 prompt·빠짐 목록·`used_content`에 들어가지 않고 접근 불가 개수(2)에만 반영됨을 단언한다. 매트릭스 "볼 수 없는 기록"의 판정 거부 경로를 덮는다. (2) `crates/server/tests/ai_input_budget_config.rs`. 예산이 없는 서버의 `open_topic_ai_session`이 commit·모델 호출 없이 `request denied`를 냄을 단언한다(매트릭스 "예산 미설정"의 세션 열기 부분). (3) `history_uses_remaining_budget…` 테스트가 await를 넘겨 `MutexGuard`를 쥐던 것을 고쳤다.
- 검증(메인 세션, `. "$HOME/.cargo/env"`, `CARGO_TARGET_DIR=/mnt/build/cargo`): `cargo test --workspace` 434 passed, 0 failed, 22 ignored. `cargo clippy --workspace -- -D warnings`, `cargo fmt --check`, `check-license-headers`(PASS), `xtask verify`(ALL GUARDS PASSED) 통과. `--all-targets` clippy는 이 스토리가 손대지 않은 파일(`application/tests/persistence_conformance.rs`, `application/src/services/access.rs`, `server/tests/runtime_features.rs`, domain lib test)에서 기존 오류가 난다. PG `pg_ai_session`·`pg_workbench`·`pg_tracer`·`pg_access_upgrade`·`seed_rerun` 각 1 passed. `cargo xtask conformance`: 두 backend 통과, transcript 동일. `dx bundle`, test-kit 서버(bundle의 `server`를 test-kit 빌드로 교체), 새 임시 DB `ideapot_e2e_16`, `IDEAPOT_CONTEXT_INPUT_BUDGET=1500`로 native Playwright 전체 suite 8 passed. `partial-perspective --repeat-each=2`도 2 passed. 실제 S-03 화면을 스크린샷으로 확인했다(답 첫머리의 ◐ 표시, 개수 문장, 세 링크). 서버를 멈추고 임시 DB와 산출물을 지웠다.
- 한계: Docker가 없어 compose e2e profile은 실행하지 않았다. 실제 OpenAI 호출은 하지 않았다(adapter schema는 바뀌지 않음).

## Plan Change Log

## Review Triage Log

### 2026-10-19 — Review pass
- verdicts: 1 findings — high 0, medium 0, low 1, false 0, maybe-false 0
- findings:
  - `[low]` `[reject]` Quick: `crates/application/src/services/ai_session.rs`의 관점 snapshot을 사안 stream version으로만 보호한다는 지적. 주장 기록·검토·관계는 주장 stream에만 쓰므로, 모델 호출 중에 생긴 기록은 답에도 빠짐 표시에도 없다 — 실제로 일어난다. 그러나 해가 없는 수준이다. 답은 질문 시점의 일관된 snapshot을 반영한다. 권한 변경은 사안 version 재비교와 commit의 expected version이 막는다(AD-8). `EvidenceUsed`에는 실제로 쓴 ref·이벤트 ID가 남으므로, 이후의 변경은 lineage로 찾을 수 있다(AD-10, entry 11 stale 전파). 그 기록은 질문하던 사용자의 화면에도 아직 없었다. 고치려면 주장 stream이나 새 작업면 색인 version을 guard하는 새 port 의미가 필요하다. 그것도 새로 생긴 주장 stream은 막지 못한다. 직접 수정이 아니라 guard와 복잡도를 더하는 일이므로 낮은 등급으로 거절했다.

## Design Notes

조립 순서(결정적): 고정부(제목·현재 목적·질문) → 관점 기록 → 이전 대화. 관점 기록은 그 기록을 만든 이벤트(`ClaimRecorded`·`TopicInvariantProposed`·`ClaimRelated`)의 snapshot 순서로 정렬한다. 블록마다 렌더링한 문자 수를 남은 예산과 비교해 들어가면 넣고, 아니면 빠짐으로 기록한 뒤 다음 블록으로 간다. 관점을 대화보다 앞에 두므로 개수가 대화 길이에 흔들리지 않는다. 이력은 남은 예산에 최신 turn부터 연속으로 넣는다.

```text
[미해결 이견] "<A 본문>" (<A 상태>[ / 확인 조건: <조건>][ / 유효 범위: <범위>]) 이(가) "<B 본문>" (<B 상태>[ / 확인 조건: <조건>][ / 유효 범위: <범위>]) 에 반론한다 (미해결)
[조건 · 조건부 가정] <본문> / 확인 조건: <조건> / 유효 범위: <범위>
[조건 · if 전제, 참으로 채택하지 않음] <본문>
[조건 · 제안된 불변 조건] <문구> / 출처: <출처> / 적용 범위: <범위>
[불확실성] <본문>
일부 관점이 빠짐: 입력 예산 때문에 미해결 이견 1개, 조건 1개, 불확실성 1개를 넣지 못했다. 전체 분석처럼 답하지 말 것.
질문: <이전 질문>
답변:
[근거] <항목>
[가설] <항목>
[미확인] <항목>
[후속 질문] <질문> (<이유>)
```

후보 ref는 주장 본문·현재 조건·범위, 불변 조건 문구·출처·적용 범위다. 후보의 `event_id`는 현재 상태를 만든 이벤트다. 이견 블록은 두 주장의 본문·현재 조건·범위 ref를 쓰고 `ClaimRelated` 이벤트 ID를 쓴다. 두 주장의 현재 상태(검증된 사실·조건부 가정·if 전제·불확실성)를 함께 쓰므로, 그 상태를 만든 이벤트 ID도 블록이 들어가면 lineage에 넣는다. 블록 안 ref 하나라도 거부되면 블록 전체를 버린다(세지 않음). 빠진 기록의 링크 대상은 다음과 같다. 주장은 `claim-{id}`, 불변 조건은 `invariant-{id}`, 이견은 `relation-disputes-{from}-{to}`다. 링크 이름은 "View unresolved dissent 1", "View condition 1", "View uncertainty 1"처럼 종류별 번호를 쓴다.

S-03 표시(답 article 맨 앞, `data-component="partial-perspective"`, 테두리 있는 블록):

```text
◐ Some perspectives are missing.
Records not reflected in this answer: 1 unresolved dissent, 2 conditions, 1 uncertainty.
[View unresolved dissent 1] [View condition 1] [View condition 2] [View uncertainty 1]
```

## Verification

**Commands:** (모두 `. "$HOME/.cargo/env"` 뒤에 실행. `CARGO_TARGET_DIR=/mnt/build/cargo`)
- `cargo test --workspace` -- expected: 통과(PG 테스트 ignored)
- `cargo clippy --workspace -- -D warnings && cargo fmt --check && cargo xtask check-license-headers && cargo xtask verify` -- expected: 통과
- `DATABASE_URL=postgres://ideapot:ideapot@127.0.0.1:5432/ideapot cargo test -p ideapot-adapters --features pg --test pg_ai_session --test pg_workbench --test pg_tracer --test pg_access_upgrade -- --ignored`와 같은 `DATABASE_URL`로 `cargo test -p ideapot-cli --test seed_rerun -- --ignored` -- expected: 통과
- `DATABASE_URL=postgres://ideapot:ideapot@127.0.0.1:5432/ideapot cargo xtask conformance` -- expected: 두 backend 통과, transcript 동일
- `dx bundle --platform web --package ideapot-server --features web --out-dir <dist>`, `cargo build -p ideapot-server --features test-kit`, `cargo build -p ideapot-cli`를 실행한다. 새 임시 DB를 그 CLI로 `migrate`한다. `<dist>`에서 test-kit 서버를 띄운다(`DATABASE_URL`·`PG*`·`CURSOR_KEY`·`IDEAPOT_QUESTION_LIMIT=10`·`IDEAPOT_CONTEXT_INPUT_BUDGET=1500`·`OPENAI_MODEL=gpt-6-luna`·`AI_TEST_SCENARIO=fixed-answer`). 같은 DB·`CURSOR_KEY`·`IDEAPOT_CONTEXT_INPUT_BUDGET=1500`·두 TRACER 비밀번호로 `PLAYWRIGHT_BASE_URL=http://127.0.0.1:8080 IDEAPOT_CLI=/mnt/build/cargo/debug/ideapot-cli npx --prefix e2e playwright test --config=e2e/playwright.config.ts`를 실행한다 -- expected: 다섯 spec 모두 통과. `partial-perspective`는 `--repeat-each=2`로도 통과

**Manual checks (if no CLI):**
- 이 환경에는 Docker가 없다. compose e2e profile은 실행하지 않았다고 보고한다.

## Auto Run Result

**Summary:** S-03 private questions now use the `private-question-v2` assembly rule. The rule collects the topic's recipient-visible unresolved dissents (Disputes relations), conditions (conditional assumptions, if-premises and Proposed invariants) and uncertainties from the S-02 workbench snapshot. Each candidate is re-checked through `AccessService` before its body is read and checked against the data-processing approval. The rule then assembles the prompt within `IDEAPOT_CONTEXT_INPUT_BUDGET`. The budget counts Unicode scalar values and covers perspective records first (first-fit in creation order), then the latest contiguous conversation turns. The title, current purpose and question are always included. When records do not fit, the prompt tells the model what was left out. The stored answer carries `partial_perspective` (the applied budget plus each missing record's kind and target), and S-03 shows "◐ Some perspectives are missing." at the top of the answer. The notice lists per-kind counts and links to the S-02 anchors, and is kept separate from the inaccessible-evidence count. A missing, zero or invalid budget denies both session opening and questions.

**Files changed:**
- `crates/application/src/services/context_assembler.rs`: v2 rule with perspective records from the workbench fold, budgeting, scope check, prompt omission line and unit tests.
- `crates/application/src/services/ai_session.rs`: `ask_question` takes the workbench port and input budget, filters perspective candidates, compares snapshot versions, records the rule-version constant and overwrites `partial_perspective`.
- `crates/application/src/services/workbench.rs`: exposes `Fold` with its claim and invariant references as `pub(crate)`.
- `crates/application/src/ports/{ai_session.rs,mod.rs}`, `crates/application/src/lib.rs`: `PartialPerspective`, `MissingPerspective`, `PerspectiveKind`, `PerspectiveTarget` (serde-defaulted on `ModelAnswer`).
- `crates/application/tests/{ai_session.rs,workbench.rs}`: updated callers, plus matrix tests (first-fit, ample budget, history, missing/zero budget, stale snapshot, other topics/owners, denied candidates, legacy answers, retry receipt).
- `crates/adapters/tests/{pg_ai_session.rs,pg_workbench.rs}`: updated callers; PostgreSQL persistence, reload and retry of the missing-perspective metadata.
- `crates/wire/src/lib.rs`: `PartialPerspectiveWire` and its kind and target wires on `AiAnswerWire`.
- `crates/web/src/routes.rs`: `PartialPerspectiveNotice` and its wire mapping; budget checks in open/ask; workbench port passed to ask.
- `crates/web/src/{app_state.rs,workbench.rs}`: `ai_context_input_budget`; `invariant-{id}` and `relation-disputes-{from}-{to}` anchors.
- `crates/server/src/{main.rs,test_model.rs}`, `crates/server/tests/{topic_detail_access.rs,topic_workbench_access.rs,ai_input_budget_config.rs}`: budget configuration, adjusted fixtures, and a test that opening is denied when the budget is unset.
- `.env.example`, `docker-compose.yml`, `README.md`: the new setting, the production default 12000, and the e2e value 1500 (`IDEAPOT_E2E_CONTEXT_INPUT_BUDGET`) passed to app-e2e and Playwright, plus run documentation.
- `e2e/partial-perspective.spec.ts`, `e2e/playwright.config.ts`: acceptance spec and registration.

**Review findings:** one quick-lens pass. 0 patches applied, 0 deferred, 1 rejected. The rejected finding (`low`): the perspective snapshot is guarded only by the topic version, so records added while the model is answering are neither included nor flagged. It was rejected because the answer reflects a consistent question-time snapshot, `EvidenceUsed` lineage stays exact for later stale handling, and a fix needs new guard semantics.

**Follow-up review recommendation:** `false`. No patches were applied (high 0, medium 0, low 0).

**Verification:**
- `cargo test --workspace`: 434 passed, 0 failed, 22 ignored.
- `cargo clippy --workspace -- -D warnings`, `cargo fmt --check`, `cargo xtask check-license-headers` and `cargo xtask verify`: all passed.
- PostgreSQL: `pg_ai_session`, `pg_workbench`, `pg_tracer`, `pg_access_upgrade` and `seed_rerun` each passed. `cargo xtask conformance`: both backends passed with identical transcripts.
- Native e2e (bundled web, test-kit server, fresh throwaway DB, budget 1500): all 8 Playwright tests across the 5 specs passed. `partial-perspective --repeat-each=2` passed twice. A screenshot of the live S-03 answer confirmed the notice, counts and links.

**Residual risks:**
- The compose e2e profile was not run (no Docker here).
- No real OpenAI call was exercised.
- Records added during a model call are not reflected or flagged (see the rejected finding).
- `--all-targets` clippy still fails on files this story did not touch.
- The demo budget values (12000 production, 1500 e2e) are deployment settings, pending the OQ-5 decision on real values.

## Code Review

### 2026-10-19

**Code review complete.** 2 `decision-needed` (resolved: 1 → patch, 1 → defer), 6 `patch`, 1 `defer`, 10 rejected. Lenses: blind-hunter, edge-case-hunter, verification-gap, intent-alignment. Failed layer: Edge Case Hunter (returned an empty list).

- [x] [Review][Patch] Render endpoint qualifiers in dissent records (resolved from decision: user chose to render them) — each `Disputes` block carries both endpoints' current state label, confirmation condition and validity scope; their refs pass AD-8 with the record and count toward its budget; the Design Notes template needs to change with the code. Today a conditional endpoint can reach the model unqualified while its own condition record is listed as missing (blind-hunter + intent-alignment) [crates/application/src/services/context_assembler.rs:154]
- [x] [Review][Defer] Contributed record text is interpolated unescaped into the instruction-bearing prompt (one user message, no system/developer message, `crates/adapters/src/llm.rs:80`); any member's record text can steer another member's private answer; title and purpose already did this in `ai-thin-v1` (blind-hunter) [crates/application/src/services/context_assembler.rs:20] — deferred: Cross-cutting: needs ModelPort instruction/data split covering title, purpose, history
- [x] [Review][Patch] Label epistemic categories in rendered history answers — v2 joins `evidence`, `hypotheses`, `unknowns` and `follow_up` into one unlabeled list, so prior hypotheses and unknowns read as evidence; the `ai-thin-v1` raw JSON kept the keys [crates/application/src/services/context_assembler.rs:263]
- [x] [Review][Patch] Test that a reviewed claim's current state and condition reach the model input — re-review a claim (condition changed; state changed, including to VerifiedFact), ask, and assert the prompt carries only the latest condition, the obsolete classification disappears, missing counts follow, and `EvidenceUsed` records the review event [crates/application/tests/workbench.rs:1493]
- [x] [Review][Patch] Test `PartialPerspectiveNotice` variants via `dioxus_ssr` — plural wording, zero-count kinds omitted, `#invariant-` href, same-kind numbering ("View condition 2") [crates/web/src/routes.rs:179]
- [x] [Review][Patch] Test included dissent direction — a fitting A→B `Disputes` relation renders A as the disputing claim in the captured prompt [crates/application/src/services/context_assembler.rs:22]
- [x] [Review][Patch] Test perspective-first allocation under contention — one perspective and one prior turn each fit alone but not together: the perspective is included and not reported missing, and the turn is dropped [crates/application/src/services/context_assembler.rs:236]

Patches applied 2026-10-19. Dissent blocks now carry each endpoint's current state, condition and scope, and the endpoints' current-state event IDs are added to lineage. History answers are labelled 근거/가설/미확인/후속 질문. The Design Notes template was updated to match. New tests: `perspectives_take_the_budget_before_history_turns` and `history_answers_keep_their_epistemic_categories` (assembler unit tests); `reviewed_claims_reach_the_model_with_their_current_state_and_condition` and `included_dissent_keeps_its_direction_and_endpoint_qualifiers` (`application/tests/workbench.rs`); three `partial_perspective_tests` SSR tests (`web/src/routes.rs`). Verification: `cargo test --workspace` 441 passed, 0 failed, 22 ignored. `cargo fmt --check`, `cargo clippy --workspace -- -D warnings`, `check-license-headers` and `xtask verify` all passed. PostgreSQL `pg_ai_session`, `pg_workbench`, `pg_tracer`, `pg_access_upgrade` and `seed_rerun` passed. The native Playwright suite (bundled web, test-kit server, fresh throwaway DB, budget 1500) passed all 8 tests.

**Rejected:**
- `low` Claim-stream changes between the workbench snapshot and the model call are not guarded (blind-hunter) — the prompt is consistent with the question-time snapshot and lineage is exact; same as the earlier rejected finding; a fix needs new guard semantics.
- `low` O(records × events) reverse scans for current event IDs (blind-hunter) — demo-scale topics; `Fold` carries no event IDs, so the fix adds fold fields.
- `low` Repeated `ContentStorePort::get` per candidate occurrence, unbounded by the budget (blind-hunter) — no user-visible effect at demo scale; the fix adds a per-assembly cache.
- `low` `open_ai_session` does not enforce the context budget (blind-hunter) — the only production caller (`open_topic_ai_session`, `crates/web/src/routes.rs:394`) denies, and `ask_question` denies None/0 at the application layer, so a session opened elsewhere cannot be asked; the fix adds a parameter across callers.
- `low` Session-opening denial lives at the web entry point only (intent-alignment B) — same evidence as the previous line.
- `low` Malformed, negative or overflowing budget values are untested (blind-hunter) — `parse::<u32>().ok().filter(>0)` (`crates/server/src/main.rs:101-104`) maps all of them to None, which both routes and `ask_question` deny; testing needs env parsing lifted out of `main`.
- `low` Section headings and the omission instruction sit outside the budget (intent-alignment A) — bounded constant overhead; the plan defines per-block accounting.
- `low` "Denied body is never read" is not asserted directly (intent-alignment D) — records with any denied candidate are skipped before `content.get` (`crates/application/src/services/ai_session.rs:407-414`); prompt assertions already cover non-inclusion; the fix needs an instrumented content store.
- `false` Verified-fact dissent endpoints violate "never newly include verified facts" (intent-alignment C) — the intent defines a dissent as every visible `Disputes` relation; standalone VerifiedFact records are excluded (`context_assembler.rs:75`).
- `false` Matrix rows are covered only below the browser (intent-alignment E) — policy mismatch, conflict, retry and legacy defaults have application/PG tests; question input preservation on error is pre-existing UI behavior (`crates/web/src/routes.rs:1383`) that this diff does not change.

### 2026-10-19 — Follow-up review

**Code review complete.** 0 `decision-needed`, 5 `patch`, 0 `defer`, 2 rejected. Verdicts: 3 medium, 2 low, 2 false. Lenses: blind-hunter, edge-case-hunter, verification-gap, intent-alignment. Empty-result layer: Edge Case Hunter (reported no findings; recorded under the workflow's empty-result rule). Initial reviewer-launch failures were recovered by launching all four lenses with unique names.

- [x] [Review][Patch] Reveal Exploration view when following a missing-perspective link — `medium`, blind-hunter. The notice remains visible in Official view, but its fragment targets are descendants of `div { hidden: official() }`. Browser reproduction: clicking "View uncertainty 1" changed the fragment while Official view remained selected; the existing target had a hidden ancestor and zero layout rectangles. Activate Exploration view before navigating to the target. [crates/web/src/routes.rs:193-220; crates/web/src/workbench.rs:152-164]
- [x] [Review][Patch] Resolve missing-perspective links against a refreshed workbench — `medium`, blind-hunter. `ask_question` reads a fresh workbench snapshot, but successful questions only replace the private session; they do not refresh the separately owned workbench resource. Browser reproduction: load a topic in one tab, record an oversized uncertainty in a second tab, then ask from the first; the notice contains its claim href but that target does not exist in the first tab's DOM. Refresh/resolve the workbench target when following the notice link. [crates/web/src/routes.rs:193-220,1374-1382]
- [x] [Review][Patch] Retain prior answers' missing-perspective qualifications in model history — `medium`, blind-hunter. The renderer deserializes each saved `ModelAnswer` but forwards only evidence, hypotheses, unknowns and follow-up; `partial_perspective` is discarded. A later question about that earlier answer therefore receives its assertions without its recorded limitations. The current assembly's warning describes current omissions, not omissions from that historical answer. Render a budget-counted historical qualification when its missing list is nonempty. [crates/application/src/services/context_assembler.rs:337-359]
- [x] [Review][Patch] Restore fixed-title coverage under optional-context budget exhaustion — `low`, verification-gap. The replacement assembler tests removed the prior explicit title assertion; captured-model integration assertions cover current purpose, question and perspective bodies, but not the topic title. Extend an existing small-budget captured-model scenario to assert its distinct title remains in the prompt even when optional blocks are omitted. This is a direct assertion in an existing behavioral boundary test, not a new forwarding-only test. [crates/application/tests/workbench.rs:1473-1478; crates/application/src/services/context_assembler.rs:279]
- [x] [Review][Patch] Exercise an omitted invariant's actual detail destination — `low`, verification-gap. SSR coverage checks the notice's invariant href in isolation, while browser navigation covers claim and dispute targets only. It does not connect an omitted invariant delivered through the application to its rendered article. Extend the existing omission/navigation scenario with an oversized proposed invariant and verify its persisted notice link reaches the matching article. [crates/web/src/workbench.rs:182; e2e/partial-perspective.spec.ts:126-148]

**Verification in this review:** `cargo test -p ideapot-application --features test-kit --test workbench`: 22 passed. `cargo test -p ideapot-application --features test-kit --lib services::context_assembler`: 7 passed. Native browser smoke used the existing `/tmp/ideapot-story16-dist` test-kit bundle, the native CLI and a fresh temporary PostgreSQL database with input budget 1500: an oversized uncertainty produced the exact one-uncertainty notice and an existing anchor; the notice survived reload. Separate browser scenarios reproduced both navigation defects above. The bundle was not rebuilt in this review; the focused Rust tests compiled current source. No real OpenAI call, Docker profile, full browser suite or full workspace suite was run. Browser tabs, temporary database and review servers were removed/stopped. No implementation patches have been applied.

**Rejected:**
- `false` A whole-request budget is required (intent-alignment, reading 2) — the plan's explicit constraints exempt title, purpose and current question and define a supplementary-block Unicode-scalar budget; README documents that same contract. The narrower interpretation is intentional, not an implementation defect.
- `false` This story must prove real-model analytical behavior (intent-alignment, reading 3) — the explicit acceptance contract requires application-owned disclosure and a model instruction, exercised with a deterministic test model. Real-provider response quality was not established or claimed; its absence does not violate this story's stated acceptance criteria.

**All five patches applied after user approval.** Notice links retain their fragment hrefs and request a fresh workbench snapshot through a shared target signal. The workbench reveals Exploration view and scrolls after the requested snapshot renders, without remounting the workbench. Historical answer blocks include their own omission kind/count qualification before whole-turn budget accounting. The existing small-budget captured-model test now asserts title inclusion. Browser coverage includes proposed-invariant omission and persisted destination, Official-view navigation for every target kind, and a second-page mutation against a stale workbench. README documents the navigation and history behavior.

**Post-patch verification:** `cargo test --workspace --quiet`, `cargo clippy --workspace -- -D warnings`, `cargo fmt --check`, `cargo xtask check-license-headers` and `cargo xtask verify` passed. PostgreSQL `pg_ai_session`, `pg_workbench`, `pg_tracer`, `pg_access_upgrade` and `seed_rerun` each passed; `cargo xtask conformance` passed both backends with identical normalized transcripts. A fresh `dx bundle` plus freshly built test-kit server passed all 9 native Playwright tests. Manual browser smoke additionally confirmed a newly omitted invariant absent from the stale DOM becomes visible and in-viewport when linked from Official view, and following the same link again also reveals it. The shared manual browser initially cached the old WASM; a cache-disabled reload loaded the patched client before the successful check. The bundle emitted a pre-existing tooling-version warning (`dx 0.7.10` versus Dioxus `0.7.9`) but completed successfully. No real OpenAI call or Docker profile was exercised. No commit was requested or created; plan status remains `built`. The earlier prompt-injection deferral remains unchanged.


