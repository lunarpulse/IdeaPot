---
title: 'AI 파생물 stale 표시와 재생성 전 사용 차단(AD-5/AD-10)'
type: 'feature'
ticket: '10'
created: '2026-10-29'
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
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-inputs-and-change/story-untitled-8-plan.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-inputs-and-change/story-only-me-plan.md'
warnings: ['oversized']
deferred: []
---

<intent-contract>

## Intent

**Problem:** AI 답변·공유 요약이 쓴 근거(자료·주장)가 개정·철회·접근 상실돼도 그 파생물은 그대로 현재 것처럼 반환되고, 다음 질문의 맥락이나 요약·공유 선택에 다시 쓰인다. 파생물이 어떤 근거를 썼는지는 ledger의 `EvidenceUsed`와 `SummaryComposed`에 있지만 세션 읽기 모델이 버려서 영향을 찾을 수 없다. 3.11의 근거 정정이 쓸 진입점도 없다.

**Approach:** 새 이벤트·필드·바이트 없이 기존 사실에서 읽을 때 stale을 계산한다(AD-5/AD-10). 파생물의 근거 사용 기록(`EvidenceUsed.used_event_ids`·`used_content`, 요약의 `materials` 고정 버전, 선택한 답변 참조)을 세션 읽기 모델로 올리고, 응용 계층의 보는 사람별 영향 평가기가 "그 파생물이 모르는 자료 변경(개정·철회·접근 상실)"과 파생물 사이의 의존을 따라 stale을 정한다. stale 파생물은 반환 때 표시하고 다음 맥락·요약 선택·공유에서 막으며, 재생성은 현재 입력 권한과 처리 승인을 다시 확인하는 새 명령이다. 3.11이 같은 경로를 쓰도록 평가기에 변경 대상(자료·주장) 진입점을 노출한다.

## Boundaries & Constraints

**Always:**

- 영향 판정은 보는 사람이 볼 수 있는 사실만 쓴다(AD-8·3.9). 등록자 전용 자료의 개정·철회·접근 상실이 만든 stale은 그 자료를 볼 수 있는 사람(등록자, 활성 직접 공유 수신자)의 화면에서만 계산된다. 다른 사람이 받은 공유 요약의 표현·바이트·알림·count는 그 원인만으로 바뀌지 않는다.
- 파생물 D가 stale인 조건: D의 의존 자료 M(요약에 붙인 자료의 고정 버전, 또는 D가 쓴 주장 이벤트의 그 시점 인용)에 대해 보는 사람에게 보이는 자료 변경 이벤트 E(개정으로 현재 버전 > 고정 버전, 철회, 접근 상실)가 있고 E가 D의 lineage(`used_event_ids`)에 없을 때, 또는 D가 쓴 선택 답변·이전 대화가 stale일 때(전이)다. 다른 topic과 무관한 자료는 영향이 없다. topic 맥락의 단순 전진만으로는 stale이 아니다.
- 이 규칙이 닫히도록 AI 맥락 조립(3.8의 철회·접근 상실 claim 표지)을 개정으로 넓힌다. 인용한 자료 버전이 현재가 아닌 주장은 "cited evidence revised; review needed" 표지와 함께 맥락에 들어가고 그 개정 source 이벤트 id가 lineage에 남는다(viewer가 그 자료를 볼 수 있을 때만). 그래서 변경 뒤 재생성한 파생물은 표지를 담은 채 최신이고, 주장을 다시 검토하지 않았다는 사실이 숨지 않는다. assembly version을 올린다(`private-question-v4`, `share-summary-v3`).
- 막는 곳(서버에서): 이후 질문의 이전 대화 맥락에서 stale 답변 제외, 요약에 stale 답변 선택 거부, 공유 선택(Q&A·요약)의 preview와 commit 거부, 같은 command의 replay가 돌려주는 답변에도 현재 stale 상태 적용(재실행 없음). UI는 같은 상태로 체크박스를 끄고 이유를 보인다.
- 표시: stale 파생물에는 "Evidence changed — regenerate before use"(개정), "Source withdrawn"/"Original location unavailable"(철회·접근 상실), "Depends on a stale answer"(전이) 중 보는 사람이 볼 수 있는 원인 종류만 보인다. 자료 제목·id·존재를 새로 드러내지 않는다. 소유자는 본문을 "Historical — evidence changed" 라벨 아래 펼칠 수 있지만 맥락·선택·공유에는 쓰이지 않는다. stale은 반박이 아니며 claim 상태·합의는 바뀌지 않는다.
- 재생성은 새 명령(새 command id)이다. 현재 입력 권한과 처리 승인(`DataProcessingApproved`)을 다시 확인하고 질문 한도를 다시 쓴다. 새 인간 승인 이벤트는 만들지 않는다. 옛 파생물은 기록으로 남는다.
- 3.11 진입점: application에 `impacted_derivatives(viewer, target) -> 영향받는 출력 id 집합`을 둔다. `target`은 `ChangeTarget`(`Material`, `Claim`)이며 같은 계산(자료 변경 이벤트 또는 주장 이벤트가 lineage에 없는 출력)을 쓴다. 새 cause kind는 만들지 않고, 이 스토리의 호출처는 세션 읽기·선택·맥락 조립뿐이다.
- 세션 읽기 모델의 provenance 노출은 PG·Turso·memory 세 어댑터에서 같은 결과를 낸다. 기록이 없는 옛 출력(`EvidenceUsed` 없음)은 의존이 알려지지 않았다고 보고 stale로 만들지 않으며 그 한계를 Design Notes에 적는다.

**Never:**

- 새 persisted 이벤트·필드·migration·`ChangeKind`를 만들지 않고 기존 golden hex·canonical 바이트를 바꾸지 않는다. 새 stale 상태는 wire의 optional 필드(`serde default`, 비어 있으면 생략)로만 나간다.
- 근거 이의·정정 이벤트(11)·불변 조건 영향(13)·S-07 사유 정식화(14)·CAP-15(15)를 구현하지 않는다. 사용자 작성 insight(`InsightRecorded`)는 AI 파생물이 아니라 대상이 아니다.
- 파생물이나 claim 상태를 자동 수정·삭제하지 않는다. 숨은 원인을 가진 stale 표시·count·알림을 다른 구성원에게 만들지 않는다.
- topic 전체 stale(맥락 전진만으로 모두 stale), 공유 수신자에게의 소급 회수를 만들지 않는다(이미 읽은 내용은 회수하지 않는다).

## I/O & Edge-Case Matrix

| Scenario | Input / State | Expected Output / Behavior | Error Handling |
|----------|--------------|---------------------------|----------------|
| 주장 매개 개정 | 답변 A가 쓴 주장 C의 그 시점 인용이 자료 M v1, M가 v2로 개정 | 소유자 화면에서 A stale(개정 원인); 관련 없는 답변은 그대로 | 없음 |
| 요약 직접 자료 | 요약 S가 붙인 자료 M v1, M 철회·접근 상실·개정 | S stale; 요약 선택·공유 preview/commit 거부 | Invalid(stale) |
| 전이 | 요약 S가 stale 답변 A를 선택 | S stale("Depends on a stale answer"); A를 새 요약·질문 맥락에 못 씀 | 선택 거부 |
| 재생성 | stale 답변·요약 뒤 새 질문·새 요약 | 새 출력은 변경 표지를 담고 lineage에 변경 이벤트가 있어 stale 아님 | 한도·처리 승인 재확인 |
| 등록자 전용 개정 | 등록자 전용 M 개정, 그 M을 인용한 주장으로 만든 공유 요약을 받은 사람 | 등록자 화면만 stale; 수신자 표현·바이트·알림 무변화 | 없음 |
| 원인 접근 불가 | 보는 사람이 자료 변경 원인을 볼 수 없음 | stale 표시·count·원인 없음 | 없음 |
| 무관 사안 | 다른 topic·무관 자료 | 변화 없음 | 없음 |
| 재시도 | stale이 된 뒤 같은 ask/compose command 재전송 | 모델 호출 없이 첫 결과 replay, 반환에 현재 stale 표시 | 없음 |
| 위조 선택 | UI가 막은 stale 답변·요약 id를 직접 전송 | 서버가 거부 | Invalid(stale) |
| 읽기·추론·commit 중 변경 | 요청 중 자료 개정 | 현재 보이는 의존을 다시 확인해 Conflict 또는 stale 반영 | Conflict |
| 옛 출력 | `EvidenceUsed` 없는 출력 | stale 아님, 기존 동작 | 없음 |
| 3.11 진입점 | `Claim` 대상 호출 | 그 주장 이벤트를 lineage에 가진 출력 id 반환(보는 사람 기준) | 없음 |

</intent-contract>

## Code Map

- `crates/application/src/ports/ai_session.rs`, `crates/adapters/src/{pg,turso}/topic_store.rs`, `crates/application/src/testkit/commit_memory.rs` -- 세션 읽기 모델에 출력별 provenance(`used_event_ids`, `used_content`, 요약 `materials`, 선택 답변 참조, `output_id`) 노출, 세 backend 일치
- `crates/application/src/services/ai_impact.rs`(새) -- 영향 평가기, `impacted_derivatives`, 전이, 보는 사람별 필터
- `crates/application/src/services/{context_assembler.rs,ai_session.rs}` -- 이전 대화 stale 제외, 개정 claim 표지·lineage, 요약 선택 거부, replay 시 stale, assembly version
- `crates/application/src/services/sharing.rs`, `crates/domain/src/access.rs` -- Q&A·요약 선택 preview/commit 거부, 받은·보낸 공유 읽기에서 보는 사람별 stale
- `crates/wire/src/{lib.rs,sharing.rs}`, `crates/web/src/{routes.rs,sharing.rs}` -- stale 상태 필드(default), 표시, 선택 비활성, 재생성 안내, Historical 라벨
- `crates/application/tests/{ai_session.rs,sharing.rs,workbench.rs}`, `crates/adapters/tests/pg_ai_session.rs` 등 -- 짝지은 세계·전이·replay·경합·진입점 테스트
- `e2e/ai-stale.spec.ts`(새), `e2e/playwright.config.ts` testMatch, README spec 목록

## Tasks & Acceptance

**Execution:**

- [ ] adapters·port -- 세션 읽기 모델 provenance 노출과 세 backend 일치 테스트
- [ ] application -- 영향 평가기와 진입점, 맥락·요약·replay·공유 enforcement, 개정 claim 표지와 lineage, 짝지은 세계 단위 테스트(등록자 전용 원인), 경합 테스트
- [ ] wire·web -- stale 표시·선택 비활성·Historical 라벨·재생성
- [ ] e2e·README -- 개정·철회·접근 상실 뒤 stale 표시, 선택·공유 차단, 재생성, 등록자 전용 원인의 수신자 무변화

**Acceptance Criteria:**

- Given 자료를 쓴 AI 답변·공유 요약, when 그 자료를 개정·철회하거나 접근 상실을 기록하면, then 보는 사람이 볼 수 있는 원인에 대해서만 해당 파생물이 stale로 보이고 이후 맥락·요약 선택·공유에 쓰이지 않는다.
- Given stale 파생물, when 새 질문·요약을 만들면, then 새 파생물은 변경 표지를 담아 stale이 아니며 옛 파생물은 기록으로 남는다.
- Given 등록자 전용 자료의 변경, when 다른 구성원이 받은 요약을 보면, then 표현·바이트·알림이 그대로다.
- Given 기존 golden과 ledger 바이트, when 테스트를 돌리면, then 그대로 encode·decode된다.
- Given PG·Turso compose, when 등록된 e2e 전체를 돌리면, then 모두 통과한다.

## Implementation Notes

## Plan Change Log

## Review Triage Log

## Design Notes

- **읽을 때 계산(A안)인 이유:** 필요한 사실(`EvidenceUsed`, 요약의 자료 고정 버전, 주장 이벤트의 시점 인용, 자료 변경 이벤트)이 이미 ledger에 있다. 영향은 보는 사람의 권한에 따라 달라 한 번 저장한 stale 표시는 숨은 원인을 전역으로 새게 한다. 별도 stale·재생성 승인 이벤트는 이 스토리가 요구하는 것이 아니다(AD-5는 입력 재승인이지 새 인간 승인 기록이 아니다).
- **개정 표지로 닫는 이유:** 재생성만으로는 옛 인용 버전을 인용한 주장이 그대로 "현재 근거"처럼 맥락에 들어간다. 3.8의 철회 표지처럼 개정된 인용을 표지와 함께 넣고 그 이벤트 id를 lineage에 남기면, 새 파생물은 모르는 변경이 없어 stale이 아니고 검토되지 않은 상태도 숨지 않는다.
- **주장 매개 의존:** 주장은 나중에 재검토로 인용이 바뀐다. 현재 fold가 아니라 파생물이 쓴 주장 이벤트(`ClaimRecorded`/`ClaimReviewed`)의 인용을 쓴다.
- **남는 위험:** `EvidenceUsed`가 없는 옛 출력과 prompt 예산으로 빠진 주장은 의존을 알 수 없어 stale로 만들지 않는다. 사용자 작성 insight는 대상이 아니다. 공유 수신자 쪽 stale은 수신자가 볼 수 있는 원인에 한한다.

## Verification

**Commands:** (`set -o pipefail`, run-owned 로그, `RUST_LOG` 해제, 공유 `CARGO_TARGET_DIR=/mnt/build/cargo`)
- `cargo fmt --check`; `cargo clippy --workspace --all-targets --features ideapot-adapters/pg -- -D warnings` -- expected: exit 0
- `cargo test --workspace` -- expected: exit 0(기존 golden 파일 무변경 포함)
- `DATABASE_URL=… cargo xtask conformance`; PG ignored suite(`pg_workbench`, `pg_ledger`, `pg_context_change`, `pg_sharing`, `pg_access_upgrade`, AI 세션 PG 테스트) -- expected: exit 0
- RustFS가 있는 PG·Turso compose e2e -- expected: 전체 spec 통과
- 라이선스 deny와 NOTICE diff -- expected: exit 0
- `git diff --stat <baseline> -- crates/domain/tests/golden/` -- expected: 변경 없음
