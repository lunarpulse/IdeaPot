---
title: '이의에 대한 AI 퍼실리테이터 응답(요청 시, 비난·판정 없음)'
type: 'feature'
ticket: '12'
created: '2026-10-30'
status: 'built'
baseline_revision: '57f6477932b7f9233f73d850949c0da06ffd1b84'
route: 'full'
route_source: 'auto'
risk: 'medium'
review: 'quick'
review_source: 'pinned'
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

- [x] application -- 선택 이의 검증, 이의 관점 조립·우선·예산·lineage·guard, 후속 질문만 있는 응답, 멱등 digest, assembly version, 단위 테스트
- [x] adapters·test-kit -- 프롬프트 계약, 가짜 모델 반사
- [x] wire·web -- 요청 필드, 카드 "Ask AI about this objection" 선택, 후속 질문 제안 표시
- [x] e2e·README -- 이의 선택 후 제출, 승인·한도, 숨은 인용 두 번째 구성원, 수용·기각 문구, 자동 시작 없음

**Acceptance Criteria:**

- Given 이의가 있는 주장, when 구성원이 이의를 선택해 질문을 제출하면, then 답변이 근거 또는 후속 질문 형태로 오고 이의 사유·이벤트가 근거 사용 기록에 남으며 사실 판정이 없다.
- Given 처리 승인이 없거나 한도가 소진된 상태, when 제출하면, then 모델 전송과 새 출력이 없다.
- Given 보이지 않는 인용을 가진 이의, when 두 번째 구성원이 질문하면, then prompt와 기록에 그 자료의 id·제목·본문이 없다.
- Given `follow_up` 없는 이전 답변·receipt JSON, when 읽으면, then 그대로 읽힌다.
- Given 기존 golden과 ledger 바이트, when 테스트를 돌리면, then 그대로다.
- Given PG·Turso compose, when 등록된 e2e 전체를 돌리면, then 모두 통과한다.

## Implementation Notes

- 선택한 이의만 기존 snapshot의 보는 사람별 projection으로 조립하고 첫 관점으로 예산을 배정한다. 해소된 이의를 미해결로 세지 않도록 비영속 `Objection` 관점 kind/target을 추가했다. 공유 요약의 관점 수집·버전(`share-summary-v3`)은 그대로다.
- 기존 이의 읽기 모델의 snapshot fold를 재사용하도록 내부 함수를 노출했다. 현재 주장 본문·상태와 기록된 사유·알려진 이유·수용 검토 결과를 블록 단위로 넣고, 실제 포함된 본문·이벤트만 lineage에 남긴다. 이의 stream과 보이는 대상 인용의 stream/share guard를 비공개 질문에만 더했다. 숨은 인용은 접근 한계 개수만 넣는다.
- `follow_up`만 있는 응답은 이의 선택 요청에서 질문·제안 이유가 모두 비지 않았을 때 허용한다. 기존 제안 UI는 그대로 수동 표시만 한다. 과거 답변·receipt JSON은 필드 자체가 없는 fixture로 검사한다.
- Dioxus 0.7의 server 함수 인자 attribute는 컴파일되지 않아 `AskTopicAiRequestWire` 요청 DTO에 명시적 `#[serde(default)]`를 뒀다. endpoint와 모든 내부 호출자를 이 DTO로 전환했으며 임시 호환 경로는 만들지 않았다. 일반 질문은 선택 없음으로 동작한다.
- 테스트 fixture 중복을 피하려고 새 application 행동 테스트는 별도 `objection_ai.rs` 대신 기존 `objection_impact.rs`에 추가했다. test-kit 고정 모델은 현재 prompt의 완전한 이의 블록만 반사하고 이전 대화 속 이의는 반사하지 않는다. production 프롬프트 계약에는 판정·비난·동기 추정·자동 해소 금지를 명시했다.
- 새 e2e를 등록하고 README 목록을 갱신했다. 카드 선택/포커스는 세션 없이도 가능하되 제출은 명시적으로 연 세션에서만 가능하다. 선택은 topic 전환·접근 상실·이의 제거 때 정리하고 재시도 식별에 포함한다. browser·compose 및 전체 gate는 orchestrator에게 남긴다. front matter와 intent-contract는 바꾸지 않았다.
- 지정 검증 통과: application lib·AI session·workbench·objection impact 131개, sharing 13개, web(server) 60개, wire 39개, server test-kit 모델 1개. 변경된 5개 crate all-targets clippy(`test-kit`, `-D warnings`), web wasm check, `cargo fmt --all`·`cargo fmt --check`도 exit 0이다. 로그는 `/tmp/ideapot-objection-ai-312-uePmtl/`에 있다. 초기 컴파일의 누락된 sharing target match·기존 endpoint 테스트 호출·Dioxus 인자 attribute를 보정했으며 옛 일반 질문의 누락 안내 문구는 불필요하게 바꾸지 않도록 유지했다. 기존 golden·ledger schema는 수정하지 않았다.
- 리뷰 보정(경합): 이의의 원래 인용과 대상 주장의 현재 인용 id는 내부 잠재 의존 집합으로만 보존하고 `TopicSnapshotGuard::material_grants`를 질문 commit에 적용했다. 마지막 snapshot 뒤 해당 viewer에게 생긴 일치 grant만 원자적으로 Conflict이며 숨은 개정·무관 grant는 충돌하지 않는다. PG의 ledger barrier/READ COMMITTED, Turso의 immediate transaction, memory mutex가 같은 공용 grant 판정을 쓰는 것을 확인하고 세 backend의 기존 공용 conformance를 통과했다.
- 리뷰 보정(기록·프레이밍): 숨은 이의 인용을 제외 개수에 더할 때 `private_owner` 사유를 기존 `topic_access`와 합쳐 보존한다. 이의 prompt는 assembler가 맨 앞에 쓴 UTF-8 byte-length frame으로 경계를 정하며 test-kit은 이 프레임만 읽는다. 제목·목적·질문·이전 대화·이의 사유의 delimiter 문구로 반사를 위조·억제·절단할 수 없다. production prompt의 선택 이의 배치·프레이밍은 바뀌었으나 스키마와 `private-question-v5`는 유지한다.
- 리뷰 보정(e2e): 해소 select의 option 문구가 아닌 실제 `"Accepted/Rejected · Resolved by …"` 문단을 기다린 뒤 질문한다. spec의 다른 단정도 option이나 제출 전 상태로 통과하지 않는지 대조했다. application 147개·server fake 2개, memory conformance 1개·PG conformance 1개·Turso suite 7개와 application/server all-targets clippy(`test-kit`, `-D warnings`)가 exit 0이다. 로그는 같은 폴더의 `review-*.log`에 있으며 browser는 실행하지 않았다.
- browser gate 보정: `ai-stale`의 command id 추출은 실제 두 endpoint 형태(ask의 `request.command_id`, summary의 최상위 `command_id`)로 구분하고 존재하지 않는 URL-encoded fallback은 제거했다. `generate_sharing_summary`는 기존 positional/flat JSON이므로 withdrawal의 위조 선택 route는 변경하지 않았다. CLI와 다른 crate에 옛 ask payload 소비자는 없었다.
- 질문 폼을 세션 밖으로 옮길 때 textarea의 한도 소진·중지 disabled 조건을 빠뜨린 실제 UI 회귀를 고쳤다. 세션 전 이의 선택/질문 draft는 허용하되 소진·중지·전송 중에는 입력을 잠그고 submit handler도 같은 정책을 쓴다. 상태 전이 단위 테스트를 추가했다. 기존 9개 spec의 세션 준비 대기는 이제 세션 전에도 활성인 textarea가 아니라 `Ask privately` 활성화를 기다린다. partial-perspective는 실제 ask 응답 성공도 확인해 서버 거부를 단순 표시 timeout으로 숨기지 않는다.
- gate의 PG withdrawal 실패는 최초 AI 호출보다 앞선 topic 탐색(`:63`→`ready`)이어서 ask/summary payload와 무관하다. partial-perspective에는 payload 검사·변조가 없고 새 준비 조건을 적용했으나, 두 PG-only 실패를 load flake로 확정할 추가 브라우저 진단은 없다. 재검증은 web(server) 61개·web all-targets clippy·wasm check exit 0, 변경한 TS 9개 Bun transpile 통과다(`gate-fix-*.log`). browser 재실행은 orchestrator에게 남긴다.

## Plan Change Log

## Review Triage Log

### 2026-10-30 - Review pass
- verdicts: 4 findings - high 0, medium 4, low 0, false 0, maybe-false 0
- findings:
  - `[medium]` `[patch]` 최종 snapshot 뒤 commit 전에 숨은 자료가 보는 사람에게 직접 공유되는 grant 경합을 막지 못해, 숨은 개정 표지 없이 만든 답변이 commit·질문 한도 차감 뒤 곧바로 stale이 될 수 있었다. patch: 이의 대상과 대상 주장의 인용 자료 id를 내부로만 보존하고 commit에 `TopicSnapshotGuard::material_grants`를 써 일치하는 grant만 원자적으로 충돌시킨다(무관한 grant·숨은 개정은 충돌 없음). 테스트: grant-after-final-snapshot 두 의존, 무관 grant, 숨은 개정.
  - `[medium]` `[patch]` 선택한 이의의 보이지 않는 인용이 `excluded_count`만 올리고 `excluded_reason`을 바꾸지 않아 `EvidenceUsed`가 `1, "none"`으로 기록됐다(AD-10 개수·사유 계약 위반). patch: 기존 사유와 `private_owner`를 합친다. 테스트: 영속 `EvidenceUsed`의 개수·사유 단정.
  - `[medium]` `[patch]` 가짜 모델이 prompt 앞부분 전체에서 이의 구분자를 찾아 사용자가 쓴 제목·목적·질문·이력의 구분자 문구가 진짜 이의처럼 반사되거나 진짜 블록을 가리거나 자를 수 있었다(test-kit 전용). patch: assembler가 소유한 선두 UTF-8 byte-length 프레임으로 바꿔 각 필드의 구분자 문구가 위조·억제·절단하지 못한다. 선택한 이의의 production prompt 틀이 바뀌었고 스키마와 `private-question-v5`는 그대로다.
  - `[medium]` `[patch]` `e2e/objection-ai.spec.ts`가 해소 select의 option 문구("Accepted"/"Rejected")로 통과해 해소 요청이 끝나기 전에 질문해 `Reviewing` 사실을 조립하거나 충돌할 수 있었다. patch: 갱신된 카드의 `Accepted/Rejected · Resolved by …` 문단을 기다린다.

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

## Auto Run Result

- status: built (2026-10-30)
- gate(리뷰 patch 뒤 `/tmp/ideapot-312-gates-run1`, e2e 수정 뒤 `run2`): fmt·workspace clippy(pg)·clippy(s3)·clippy(extract) 0, `cargo test --workspace` 784 passed(`run1`, web 단위 테스트는 e2e 수정 뒤 agent 대상 실행과 `run2` clippy·wasm build로 다시 확인), extraction 0, local blob·RustFS s3 blob 0, PG 18.6 ignored suite 0, `cargo xtask conformance`(세 backend) 0, `cargo xtask verify` 0, wasm build 0, 라이선스 deny·NOTICE diff 0, Turso compose e2e 36 passed, PG compose e2e 36 passed(새 `objection-ai.spec.ts` 포함). golden hex 무변경.
- gate 중 고친 것: 새 타입 요청(`AskTopicAiRequestWire`) 이후 (1) `ai-stale.spec.ts`의 `command_id` 읽기가 옛 평면 payload를 가정했다(ask는 `payload.request.command_id`, summary는 `payload.command_id`). (2) 질문 폼을 세션 조건 밖으로 옮기면서 질문 입력이 소진·중지·진행 중에 비활성화되지 않던 실제 회귀를 `routes.rs`에서 고치고 상태 전이 단위 테스트를 더했다. (3) 세션 준비 확인이 세션 생성 전에도 켜져 있는 textarea를 기다리던 아홉 개 기존 spec을 "Ask privately" 활성화 대기로 바꿨다. (4) partial-perspective의 ask helper가 POST 응답 성공을 먼저 확인한다.
- 실패로 남은 것: wasm32 clippy(`crates/web/src/live_updates.rs:160` `clone_on_copy`)는 3.2 이전부터 있는 실패로 deferred-work에 있다.
- 남은 위험: 이의 관점은 선택한 이의 하나뿐이다(전체 이의 목록 관점은 없다). 근거는 자유 문장이며 기계 검증 인용은 후속 결정이다. 선택한 이의의 production prompt 틀이 byte-length 프레임으로 바뀌었다.
