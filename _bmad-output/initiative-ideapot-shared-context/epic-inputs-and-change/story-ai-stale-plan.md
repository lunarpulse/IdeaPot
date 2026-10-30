---
title: 'AI 파생물 stale 표시와 재생성 전 사용 차단(AD-5/AD-10)'
type: 'feature'
ticket: '10'
created: '2026-10-29'
status: 'built'
baseline_revision: '73502957809267565f14e79603b45dee2771e606'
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

- [x] adapters·port -- 세션 읽기 모델 provenance 노출과 세 backend 일치 테스트
- [x] application -- 영향 평가기와 진입점, 맥락·요약·replay·공유 enforcement, 개정 claim 표지와 lineage, 짝지은 세계 단위 테스트(등록자 전용 원인), 경합 테스트
- [x] wire·web -- stale 표시·선택 비활성·Historical 라벨·재생성
- [x] e2e·README -- 개정·철회·접근 상실 뒤 stale 표시, 선택·공유 차단, 재생성, 등록자 전용 원인의 수신자 무변화

**Acceptance Criteria:**

- Given 자료를 쓴 AI 답변·공유 요약, when 그 자료를 개정·철회하거나 접근 상실을 기록하면, then 보는 사람이 볼 수 있는 원인에 대해서만 해당 파생물이 stale로 보이고 이후 맥락·요약 선택·공유에 쓰이지 않는다.
- Given stale 파생물, when 새 질문·요약을 만들면, then 새 파생물은 변경 표지를 담아 stale이 아니며 옛 파생물은 기록으로 남는다.
- Given 등록자 전용 자료의 변경, when 다른 구성원이 받은 요약을 보면, then 표현·바이트·알림이 그대로다.
- Given 기존 golden과 ledger 바이트, when 테스트를 돌리면, then 그대로 encode·decode된다.
- Given PG·Turso compose, when 등록된 e2e 전체를 돌리면, then 모두 통과한다.

## Implementation Notes

- provenance는 새 ledger 필드 없이 `EvidenceUsed`와 정확한 `ContentRef`(id·version)를 조인한다. 같은 본문의 서로 다른 출력 replay를 구별하려고 기존 envelope `causation_id`를 읽기 전용 `command_id`로 노출했다. 기록 없는 옛 출력은 의존 미상으로 두고 stale을 추측하지 않는다.
- 영향 평가기는 현재 claim fold 대신 실제 사용한 `ClaimRecorded`·`ClaimReviewed`의 과거 인용, 요약 고정 자료·선택 답변, 이전 대화 참조를 따라 전이 폐쇄를 계산한다. `AiImpact::impacted_derivatives`와 응용 함수가 3.11용 Material·Claim 진입점이며 미래 cause kind는 추가하지 않았다.
- 과거 답변을 쓴 뒤 claim 인용이 바뀌어도 원래 자료 변경을 경합에서 놓치지 않도록, 질문·요약의 기존 viewer별 stream guard에 선택된 출력의 과거 자료 의존을 합쳤다. 숨은 자료는 이 집합과 stale 원인에서 제외한다.
- replay는 저장된 결과를 재실행하지 않고 현재 소유권·topic 권한을 다시 확인한 뒤 해당 command 출력의 stale만 덧입힌다. 새 생성은 기존 입력 권한·처리 승인·질문 한도 경로를 그대로 쓰며 모델이 보낸 stale 필드는 지워 서버가 결정한다.
- 개정된 옛 인용도 검토 표지와 모든 관련 개정 source event를 lineage에 넣는다(`private-question-v4`, `share-summary-v3`). 기존 3.9 요약 테스트는 새 표지·lineage 계약과 일치하도록 개정 뒤 새 질문을 만든 뒤 요약하며, 현재 본문 사용 단정은 유지한다.
- wire 상태는 원인 종류만 담는 생략 가능한 목록이다. Historical 본문은 펼쳐 볼 수 있지만 체크박스·맥락·선택·공유 입력에서 제외한다. UI 재생성은 기존 Ask privately·Generate summary의 새 command를 쓴다.
- 새 `ai-stale.spec.ts`를 등록하고 README 목록을 갱신했다. 공개 개정·철회·접근 상실, 재생성, Only-me 수신자 불간섭, 다른 topic 격리를 다룬다. 전체 PG·Turso browser gate와 독립 리뷰는 orchestrator가 수행한다. front matter·intent-contract·golden은 변경하지 않았다.
- e2e의 기존 test-kit 고정 응답은 실제 provider 입력에 있는 검토 표지만 되돌리도록 확장했다. 새 답변·요약의 표지 단정은 claim 배지만 확인하는 대신 실제 재생성 맥락을 검증하며 production 모델 경로는 바꾸지 않는다.
- 공유 preview/commit은 actor가 볼 수 없는 자료 stream을 버전 약속에서 제외하되 기존 수신자 권한 share-stream guard는 유지한다. 받은 사본은 마지막 권한 snapshot에서 실제 viewer의 원인을 다시 평가한다.
- 지정 검증 통과: application 128개, wire 2개, web(server) 48개, server 접근 2개, memory·PG·Turso 공용 provenance conformance(PG 1개·Turso 7개), PG AI 1개. 변경된 5개 crate의 all-targets clippy(`-D warnings`), web wasm check, formatter도 통과했다. 로그: `/tmp/ideapot-ai-stale-310-aiiuzq1o/`. 초기 컴파일의 Invariant match·test layout 필드 누락, wire test의 금지된 Value 사용은 수정 후 재검증했다. 전체 workspace·golden·PG/Turso browser gate는 아직 실행하지 않았다.
- 리뷰 보정(공유 경합): 기존 비영속 `TopicSnapshotGuard`에 범위(`All`·`MaterialGrants`)를 두었다. 공유 commit은 선택한 출력의 과거·전이 자료 id와 viewer만 내부 guard에 담아 마지막 snapshot 뒤 새 직접 공유가 원인을 드러내면 원자적으로 Conflict를 낸다. 숨은 자료 version·수량은 preview token에 넣지 않으며 숨은 개정만으로는 충돌하지 않는다. 기존 전체-topic guard는 생성자만 옮겨 의미를 유지했다. PG ledger barrier·READ COMMITTED, Turso Immediate transaction, memory atomic mutex 안에서 같은 조건을 검사한다.
- 리뷰 보정(e2e): whole-main 비교에서 workbench·understanding·agreement의 모든 `Read at YYYY-MM-DD HH:MM:SS UTC`만 정규화한다. topic version·count·본문·저장된 다른 시각은 남긴다. 수신자 DTO 비교는 기존처럼 `read_at_micros`만 제외하며 다른 비교에는 추가 가변 read 값이 없다.
- 리뷰 재검증: application 지정 105개(공유 13개 포함), memory·PG·Turso 공용 guard conformance(PG 1개·Turso 7개), application/adapters all-targets clippy(`-D warnings`), fmt 통과. 새 테스트는 최종 snapshot 후 commit 직전 grant/숨은 개정 interleaving의 Q&A·전이 요약과, 공용 backend의 무관 자료·다른 viewer·다른 topic grant·rollback/idempotency를 검증한다. 로그: `/tmp/ideapot-ai-stale-310-review-egtimjhv/`. browser는 재실행하지 않았다.
- browser gate 보정: 공개 자료의 claim 단정은 실제 카드 문구 `Public evidence v1 (now v2)`·`Not current: cited evidence changed … Review needed.`를 쓴다. 등록자 전용 개정 문구와 구분하며 나머지 stale·재생성·다른 topic·Only-me 단정은 유지했다.
- 철회·접근 상실 뒤 재생성 요약 실패의 원인은 서버 lineage가 아니라 이전 요약에서 선택한 `summary_materials`가 UI에서 숨겨진 뒤에도 남아 있던 것이다. 앱 계층의 새 회귀 테스트는 공개 개정·철회·접근 상실 모두에서 표지 있는 새 답변과 자료 없는 요약이 UI 수정 전부터 fresh임을 확인하고, 철회/상실 자료를 다시 붙이는 요청만 `Denied`임을 확인했다. 서버 제외 정책은 약화하지 않았다. UI는 최신 citable 자료 집합으로 선택 상태를 정리하고 submit 때도 다시 교차 확인하며, 여전히 citable인 개정 자료의 명시적 선택은 유지한다.
- browser 보정 재검증: application 102개(ai_session 30·sharing 13·workbench 59), web(server) 49개, web wasm check, application/web all-targets clippy(`-D warnings`), fmt 통과. 새 web 테스트는 제외·접근 상실 자료 id 제거와 개정 자료 유지, 앱 테스트는 재생성 표지·lineage·fresh 요약·예산을 검증한다. 로그: `/tmp/ideapot-ai-stale-310-browser-fix-ijiyq8r9/`. guard/port/backend는 바꾸지 않았고 browser는 실행하지 않았다.

## Plan Change Log

## Review Triage Log

### 2026-10-29 - Review pass
- verdicts: 2 findings - high 0, medium 2, low 0, false 0, maybe-false 0
- findings:
  - `[medium]` `[patch]` 공유 commit이 선택한 출력의 과거 근거를 새로 보이게 하는 grant(예: 숨은 Only-me 자료를 sharer에게 직접 공유)가 최종 snapshot과 commit 사이에 생기는 경합을 막지 못해 stale이 된 출력이 게시될 수 있었다. patch: 비영속 `TopicSnapshotGuardScope::{All, MaterialGrants}`로, 선택 출력의 과거·전이 자료 의존에 대한 보는 사람 직접 grant만 원자적으로 Conflict시키고 숨은 개정은 충돌시키지 않는다. PG·Turso·memory가 같은 쓰기 barrier 안에서 확인하고 Q&A·요약 commit interleave 테스트와 공용 backend 테스트를 더했다.
  - `[medium]` `[patch]` `e2e/ai-stale.spec.ts`의 다른 topic 비교가 `main` 전체를 비교하면서 workbench header 외 understanding·agreement 패널의 `Read at …`도 포함해 읽은 초가 다르면 실패했다. patch: 모든 `Read at YYYY-MM-DD HH:MM:SS UTC` 라벨을 정규화하고 나머지 내용·버전·count 단정은 유지.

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

## Auto Run Result

- status: built (2026-10-30)
- gate(리뷰 patch 전 `/tmp/ideapot-310-gates-run1`, e2e 수정 뒤 `run2`~`run4`): fmt·workspace clippy(pg)·clippy(s3)·clippy(extract) 0, `cargo test --workspace` 734 passed(`run1`; 그 뒤 web 단위 테스트·clippy·wasm build는 `run2`와 agent 대상 실행으로 다시 0), extraction 0, local blob·RustFS s3 blob 0, PG 18.6 ignored suite 0, `cargo xtask conformance`(세 backend) 0, `cargo xtask verify` 0, wasm build 0, 라이선스 deny·NOTICE diff 0, PG compose e2e 30 passed(`run3`), Turso compose e2e 30 passed(`run4`; 새 `ai-stale.spec.ts` 세 변형과 Only-me 변형 포함). golden hex 무변경.
- gate 중 고친 것: (1) e2e가 공개 자료 개정의 claim 카드에 3.9의 등록자 전용 문구를 기대해 실제 공개 문구로 고쳤다. (2) 요약을 한 번 만든 뒤 자료가 철회·접근 상실되면 UI가 숨은 `summary_materials` 선택을 계속 보내 서버가 정당하게 거부하던 클라이언트 결함을 고쳤다(메타데이터 갱신 때 제외·접근 불가 선택을 지우고 제출 때 한 번 더 거른다). 서버 규칙은 그대로다. (3) 다른 topic 비교가 "Reading shared content…" 비동기 상태를 비교하던 것을 안정된 화면만 비교하도록 고쳤다.
- e2e 안정성: 머신 부하(load average 30~114)에서 PG·Turso에 걸쳐 서로 다른 무관한 spec(topic-workbench, partial-perspective, withdrawal)이 5초 expect·30초 test timeout으로 번갈아 실패했다. `e2e/playwright.config.ts`에 `timeout: 90_000`, `expect.timeout: 15_000`을 두어 부하 flake를 줄였다(실제 hang은 여전히 잡힌다). 변경된 코드 경로와 연결되는 실패 위치는 없었고 최종 실행은 두 backend 모두 30/30이다.
- 실패로 남은 것: wasm32 clippy(`crates/web/src/live_updates.rs:160` `clone_on_copy`)는 3.2 이전부터 있는 실패로 deferred-work에 있다.
- 남은 위험: `present_result()`가 ask 성공 뒤 읽기를 네 번 더해 질문 지연이 늘었다. `EvidenceUsed`가 없는 옛 출력과 prompt 예산으로 빠진 주장은 stale로 만들지 않는다.
