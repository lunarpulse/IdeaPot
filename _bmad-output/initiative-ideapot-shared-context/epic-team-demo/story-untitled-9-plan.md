---
title: '이해 확인과 입장: 핵심 질문, 버전 고정 이해 정렬과 보류, 독립된 개인 입장(최소 S-07)'
type: 'feature'
ticket: '9'
created: '2026-10-21'
status: 'built'
baseline_revision: 'd2c3d74a72b5f72caf45e723ef42b75a9bb68e4b'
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
warnings: [multiple-goals, oversized]
deferred: []
---

<intent-contract>

## Intent

**Problem:** `/topic/:id`에는 S-02 작업면, S-03, S-04가 있다. 하지만 구성원이 사안의 핵심 질문에 답해 버전이 고정된 이해 정렬을 기록할 곳이 없다(필수 질문이 미해결이면 보류). 정렬과 독립된 개인 입장·이유·공개 범위를 남길 곳도 없다. 그래서 KF-2 6단계와 entry 10(S-08 결정 표명)·entry 11(재정렬)이 기댈 기록이 없다.

**Approach:** 핵심 질문은 사안별 이해 기준(OQ-9)이므로 `topic` 모듈이 사안 stream에 남긴다. 새 `alignment` 모듈과 `stance` 모듈은 기록마다 자기 stream을 갖는다. 읽기는 기존 작업면 snapshot(사안 stream과 색인된 하위 stream)을 쓴다. `AccessService`를 거친 `TopicUnderstandingService`와 server function으로 `/topic/:id`에 최소 S-07 구역을 붙이고, `e2e/alignment-stance.spec.ts`로 검증한다.

## Boundaries & Constraints

**Always:**
- 쓰기는 명령 → application handler → domain `decide` → `CommitPort::commit` 한 batch다. 핵심 질문의 expected version은 사안 stream이다. 정렬은 사안 stream과 새 정렬 stream(0), 입장은 사안 stream과 새 입장 stream(0)이다. 쓰기는 현재 사안 구성원만 할 수 있고, 주체는 서버 세션에서만 얻는다. command ID idempotency를 지킨다.
- 핵심 질문·답·정렬 이유·입장 이유 본문은 `ContentStorePort`에 둔다. 이벤트에는 `ContentRef`만 담는다.
- 맥락 버전은 사안 버전, 곧 사안 stream head다(S-02 머리글의 "Topic vN"). 핵심 질문이 사안 stream에 있으므로 이 값 하나로 질문 집합·목적·불변 조건·구성원이 고정된다. 정렬·입장 명령은 사용자가 본 `topic_version`을 함께 보낸다. snapshot과 값이 다르면 아무것도 쓰지 않고 `Conflict`를 내며 입력은 남긴다. 기록에는 그 version을 담는다.
- 정렬 결과는 domain `decide`가 정하고, 클라이언트는 고르지 않는다. 현재 핵심 질문이 1개 이상이고, 모든 질문에 비어 있지 않은 답이 있고, "meaning still unclear"로 표시된 질문이 없을 때만 `Aligned`다. 그 밖에는 `Held`다. 기록에는 현재 질문 전부가 사안의 질문 순서대로 들어가며, 보내지 않은 답은 미답으로 남는다. 핵심 질문이 없으면 기록을 거절하고, 이유는 필수다. 읽음, 문답 수, 다른 사람의 답·입장, 주장의 불확실성은 결과에 들어가지 않는다. 모든 핵심 질문은 필수 질문이다.
- 정렬 기록(결과·답·이유)은 기록한 본인만 볼 수 있다(현재 구성원일 때만). 다른 사람에게는 이름·ID·존재·개수도 드러나지 않는다.
- 입장 position은 정확히 셋이다: `Support`, `Oppose`, `Undecided`. 이유는 필수다. 공개 범위는 "Only me"와 "Topic members" 중 하나를 사용자가 명시적으로 골라야 제출된다(미리 선택 없음). 공개 범위는 position과 이유에 함께 적용된다. 새 입장은 새 기록이며 이전 기록은 이력으로 남는다. 입장은 정렬 결과와 상관없이 언제든 기록할 수 있다. 입장 기록은 정렬을 바꾸지 않고, 정렬 기록도 입장을 바꾸지 않는다.
- 판정은 `domain::access::decide_access`와 `AccessService`에서만 한다. 새 `AccessTarget::PersonalRecord { topic, owner, members_can_read }`는 현재 구성원이고, `members_can_read`가 아니면 본인이어야 허용한다. 정렬은 `members_can_read = false`다. 본문은 판정 뒤에만 읽고, 반환 직전에 사안 판정을 다시 한다. 비구성원·없는 사안·없는 대상에 대한 읽기와 쓰기 응답은 같다.
- AD-15 알림: 핵심 질문은 기존 `Topic`으로 알린다. 정렬은 본인에게만, 입장은 `PersonalRecord` 판정을 통과한 사람에게만 새 종류 `Understanding`으로 알린다. S-07 읽기는 기존 reflected-read 경로와 최소 반영 위치를 쓴다.
- UI 문구는 영어다. 상태는 색이 아니라 텍스트로 구별한다. 로딩, "None yet", 오류, 접근 불가를 서로 구별한다. 실패한 쓰기는 완료로 보이지 않고 입력이 남는다. "Outcome unknown"이면 같은 요청을 다시 쓴다. 선택자는 역할과 접근 가능한 이름을 먼저 쓴다. 화면에는 정렬이 결정 동의가 아니라는 것과 입장이 정렬과 따로 기록된다는 것을 적는다.

**Never:** 다음은 하지 않는다. AI의 질문 생성·정렬 대행(epic 4). 핵심 질문의 수정·삭제와 선택적 필수 표시. 정렬 기록을 다른 사람에게 보이는 것과 S-04 공유(`SharedItem` 변경). 사안 일부만 정렬 범위로 지정하는 것. stale 전파와 무효화 이벤트(entry 11). 결정 표명·합의(entry 10). 입장의 근거 인용. 입장 공개 범위의 사후 변경. CLI·seed schema 변경. `ContextAssembler` 변경. 간단보기. 새 마이그레이션. 다음은 바꾸지 않는다: 마이그레이션 `0001`–`0012`, 기존 이벤트 바이트와 golden, 기존 `NotificationDecision`·`ChangeKind` 값의 의미, S-02·S-03·S-04 동작. 클라이언트가 보낸 사용자 ID, 정렬 결과, 판정 결과는 믿지 않는다.

## I/O & Edge-Case Matrix

| Scenario | Input / State | Expected Output / Behavior | Error Handling |
|----------|--------------|---------------------------|----------------|
| 질문 추가 | 구성원이 "Key question" 제출 | 모든 구성원의 목록에 질문과 작성자 handle이 보이고 Topic version이 1 오른다 | — |
| 정렬 보류 | 질문 2개 중 1개만 답 | "Alignment held at Topic vN"과 미해결 질문이 보이고, Aligned는 보이지 않는다 | — |
| 의미 불명 | 답은 있지만 "meaning still unclear" 표시 | Held | — |
| 정렬 | 모든 질문에 답, 불명 표시 없음, 이유 있음 | "Aligned at Topic vN" | — |
| 질문 없음·이유 없음·빈 질문 | 질문 0개 / 정렬·입장 이유 공백 / 공백 질문 | commit 없음, 입력 유지, 인접한 원인 문구 | 검증·domain 오류 |
| 조작된 답 | 모르는 질문 ID, 중복 질문 ID | commit 없음 | 같은 일반 오류 |
| 낡은 화면 | Topic v5를 보고 있는 동안 다른 사람이 질문을 더해 v6이 됨 | commit 없음, 입력 유지, "Context changed since you loaded it; reload to compare" | `Conflict` |
| 버전이 지난 정렬 | 정렬 뒤 질문이 추가됨 | 최신 정렬에 "Recorded for Topic v5; the topic is now at v6."가 붙고, 현재 버전의 정렬로 보이지 않는다 | — |
| 정렬 뒤 반대 | Aligned 상태에서 Oppose 입장 기록 | 현재 입장은 Oppose이고 정렬은 Aligned 그대로다 | — |
| 범위 미선택 | position이나 공개 범위를 고르지 않음 | commit 없음, 입력 유지 | 검증 오류 |
| Only me 입장 | 준호가 Undecided를 "Only me"로 기록 | 지민의 HTML·접근성 트리·title·DTO·알림에 그 position·이유·ID가 없다 | — |
| 공유 입장 | 준호가 Oppose를 "Topic members"로 기록 | 지민에게 준호 handle, Oppose, 이유, 시각, Topic vN이 보인다 | — |
| 정렬 무누설 | 지민이 S-07을 연다 | 준호의 정렬 결과·답·이유·개수가 없다 | — |
| 비구성원·없는 사안 | 읽기·쓰기 | 화면과 server function 응답이 같다("Topic unavailable") | 같은 `not found` |
| 재시도·동시 변경 | 같은 command ID와 요청 / 판정 뒤 commit 전에 사안 stream이 바뀜 | 원래 결과와 같은 이벤트 수 / commit 없음 | — / `Conflict` |

</intent-contract>

## Code Map

- `crates/domain/src/lib.rs:13-25,141-165,206-236` -- 모듈 선언, `DomainEvent` 23개 변형, canonical 바깥 이름(= 변형 이름). 새 모듈 `alignment`·`stance`와 변형 `TopicKeyQuestionPosed`·`AlignmentRecorded`·`StanceRecorded`를 더한다. `domain`은 `kernel`만 의존하고 unwrap·expect·panic·`serde_json`·f32/f64를 쓰지 않는다(`lib.rs:6-11`, `clippy.toml:5-32`, `xtask/src/main.rs:525-546,603-654`).
- `crates/domain/src/topic.rs:8-22,218-285,328-473` -- `ContentRef`, `TopicWorkbenchState`, 목적·불변 조건 명령/이벤트, `TopicWorkbenchError`, `decide_propose_invariant`(추가만 하는 사안 stream 명령의 템플릿), `evolve_workbench`. 핵심 질문은 여기에 둔다(상태에 순서 있는 질문 ID 목록 추가).
- `crates/domain/src/claim.rs`, `source.rs:9-126` -- 기록별 UUID stream을 소유하는 모듈의 템플릿(명령, `schema_version: 1` 이벤트, `CanonicalEncode`, 오류 enum, 순수 `decide`, `evolve`). 레거시 `artifact`·`comment`·`constitution`·`kernel::epistemic`·`web/components/consensus_rail.rs`는 템플릿이 아니며 바꾸지 않는다. 코드의 "Story 1.9" 주석은 레거시 댓글 기능이다.
- `crates/domain/src/access.rs:18-75,165-315,319-353` -- `AccessTarget`·`decide_access`, `NotificationDecision`, `notification_topic`(181), `notification_decision`(221), `evolve_topic_access`(새 사안 이벤트도 `facts.version`을 올린다).
- 와일드카드 없는 `DomainEvent` match 18곳(새 arm 필수): `domain/src/{lib.rs:209, artifact/mod.rs:489, comment.rs:147, constitution/mod.rs:226, substrate/mod.rs:115, access.rs:181,221}`, `application/src/projections/{artifact.rs:52, comment.rs:95, comment_thread.rs:47}`, `application/src/services/{anchoring.rs:34, round_opening.rs:161,241}`, `adapters/src/event_wire.rs:33,61`, `adapters/src/pg/topic_store.rs:323,1150`, `domain/tests/round_opened_golden.rs:80`. 문자열 dispatch인 `adapters/src/pg/ledger.rs:970-1082` `reconstruct_event`도 바꾼다(재구성 payload가 저장된 canonical 바이트와 같아야 한다, `1085-1098`).
- `crates/domain/tests/workbench_golden.rs:5-138`, `tests/golden/` -- golden 템플릿. 새 이벤트마다 `.canonical.hex`를 더한다.
- `crates/application/src/services/workbench.rs:21-46,825-1201` -- `WorkbenchError`(Display 문구는 web의 충돌·결과 모름 판별이 쓴다) 와 handler 순서(digest → `IdempotencyKey{principal, command_type, topic, command_id}` → guard → receipt 먼저 → snapshot → `topic_decision` → expected → 본 version 비교 → content → `RecordedDomainEvent` → 한 `CommitBatch` → receipt 결과·cursor). `required`·`content`·`domain_error` 같은 helper는 `pub(crate)`로 열어 재사용하고 복사하지 않는다. 읽기 service의 판정 → 본문 → 재판정은 `275-306,523-546`.
- `crates/application/src/services/access.rs:15-90,109-275` -- `AccessService`(`topic_decision`, `notifications`, `AccessResult`). `PersonalRecord` 판정 helper를 여기에 더한다.
- `crates/application/src/ports/workbench.rs:7-24`, `testkit/commit_memory.rs:472-555` -- `WorkbenchSnapshot`과 메모리 구현. 메모리 `workbench_snapshot`은 하위 stream 이벤트를 `topic_id`로 명시적으로 고르므로 정렬·입장 이벤트를 더하지 않으면 조용히 빠진다.
- `crates/application/src/{lib.rs:11-45,125-146, services/mod.rs:4-17}` -- adapter용 이벤트 타입 재export와 service 등록. adapter는 domain에 직접 의존하지 않는다(`xtask/src/main.rs:443-470`).
- `crates/application/tests/workbench.rs:16-163,201-397,795-845,1190-1247` -- 메모리 fixture, `ContentSpy` 무누설, 거부·없음 동일, `hold_next_commit_at` 동시성, 재시도·낡은 version 테스트 패턴.
- `crates/adapters/src/pg/topic_store.rs` -- commit의 이벤트별 match(`295-438`, 하위 stream 이벤트는 no-op), `topic_access_version_projection`은 사안 stream 이벤트만(`439-463`), catch-up SQL 이벤트 유형 whitelist(`804-825`)와 문자열 match(`925-945`), `project_workbench_event`(`1142-1189`, stream → 사안 색인; commit `293`과 catch-up `825`에서 호출), `workbench_snapshot`(`1084-1140`, 색인만 되면 SQL은 그대로 쓴다; handle은 이벤트 actor로 읽는다).
- `crates/adapters/tests/pg_workbench.rs:450-481`, `crates/adapters/Cargo.toml:60-98` -- projection을 비운 뒤 rebuild하는 회귀 템플릿, `#[ignore]`와 `required-features = ["pg"]` test 등록.
- `crates/wire/src/{lib.rs:24-28,429-450, workbench.rs:6-94}` -- 모듈 선언, `ChangeKind`(snake_case, `#[serde(other)] Unknown`), DTO 관례(`NounWire`, `schema_version`, `command_id`, 명시 version, `WorkbenchResultWire{target_id, cursor}`).
- `crates/server/src/sse/mod.rs:217-225` -- `NotificationDecision` → `ChangeKind` 매핑. `crates/server/tests/topic_workbench_access.rs:37-51,89-232,277-328,492-601` -- AppState 초기화, pending·cursor, 직렬화 DTO 무누설, 거부와 없음 동일, 재시도, 판정 뒤 제거 경합 템플릿.
- `crates/web/src/workbench.rs:9-122,425-458,460-478,496-615` -- service 생성, `principal()`, reflected server function, `submit_workbench`, `TextField`·`Choice`(“Choose explicitly”), `submission_failure`, `WorkbenchForm`의 dirty·`draft_version`·`retry`·conflict reload 의미. S-07 폼은 같은 의미를 따르고 helper는 `pub(crate)`로 연다.
- `crates/web/src/live_updates.rs:15-71,114-131,195-220` -- `use_minimum`, `reflected`, 알림 분류와 그 테스트(종류 목록에 `Understanding` 추가). `crates/web/src/routes.rs:1458-1483` -- `Topic`이 `TopicWorkbench`를 붙이는 자리. S-07은 그 바로 뒤, S-03 패널 앞의 형제 component다. `crates/web/src/lib.rs:5-7` -- 모듈 export.
- `e2e/playwright.config.ts:5`, `e2e/topic-workbench.spec.ts:9-39,368-397`, `e2e/sharing.spec.ts:268-312` -- `testMatch`, 임시 fixture와 CLI seed v3(`crates/cli/src/main.rs:279-380`; 계정 `tracer_owner`=준호, `tracer_observer`=지민), `signIn`·`ready`·`form`·`commit` helper, `page.content()`·ariaSnapshot·title 무누설 비교.
- `README.md:345-405,520-564` -- S-02·live-updates 설명과 spec 개수 문구("seventh configured")를 갱신한다.

## Tasks & Acceptance

**Execution:**
- [x] `crates/domain/src/{topic,alignment,stance,access,lib}.rs`와 Code Map의 exhaustive match 전부 -- 명령·이벤트·`decide`·fold, `PersonalRecord`, `NotificationDecision::Understanding`과 알림 arm, `evolve_topic_access` 갱신, 단위 테스트(결과 계산, 질문 순서 정규화, 오류) -- AD-3·AD-6·AD-8
- [x] `crates/domain/tests/understanding_golden.rs`, `crates/domain/tests/golden/understanding_*.canonical.hex` -- 새 이벤트 세 개의 canonical 바이트 고정
- [x] `crates/wire/src/{understanding.rs,lib.rs}` -- 명령·결과·읽기 DTO, `ChangeKind::Understanding` -- application·web이 쓰는 경계 타입
- [x] `crates/application/src/{services/understanding.rs,services/workbench.rs,services/access.rs,services/mod.rs,ports/workbench.rs,testkit/commit_memory.rs,lib.rs}` -- `handle_understanding`, `TopicUnderstandingService`(read, read_reflected), 판정 helper, 메모리 snapshot 경로, 재export -- 단일 판정과 버전 고정
- [x] `crates/application/tests/understanding.rs` -- I/O 매트릭스 전체, `ContentSpy`로 남의 정렬·Only me 입장 본문을 읽지 않음, `notifications`의 수신자별 결정 -- 회귀
- [x] `crates/adapters/src/{event_wire.rs,pg/ledger.rs,pg/topic_store.rs}`, `crates/adapters/tests/pg_understanding.rs`, `crates/adapters/Cargo.toml` -- wire·재구성·색인·catch-up; commit 뒤 읽기, projection을 비운 뒤 rebuild해도 같은 view, 질문 추가 뒤 AI 질문·구성원 명령 성공 -- PG
- [x] `crates/server/src/sse/mod.rs`, `crates/server/tests/topic_understanding_access.rs` -- `Understanding` 매핑, 직렬화 DTO 무누설·거부/없음 동일·재시도·pending 테스트 -- 경계
- [x] `crates/web/src/{understanding.rs,workbench.rs,live_updates.rs,routes.rs,lib.rs}` -- server function, S-07 component(질문, 정렬 폼과 이력, 입장 폼과 이력, 공유된 입장), helper 공개, 알림 구독(`Topic`·`Understanding`), mount, hydration·cursor 표식 -- UI
- [x] `e2e/alignment-stance.spec.ts`, `e2e/playwright.config.ts` -- verify 흐름과 무누설, `testMatch` 등록 -- verify
- [x] `README.md` -- S-07 기능, spec 목록과 개수 -- 문서

**Acceptance Criteria:**
- Given seed로 만든 사안(`tracer_owner` 소유, `tracer_observer` 구성원), when `e2e/alignment-stance.spec.ts`에서 준호가 핵심 질문 두 개를 더하고, 하나만 답해 기록하고, 둘 다 답해 다시 기록하고, "Topic members" Oppose와 "Only me" Undecided 입장을 기록하면, then 준호의 화면에는 처음 기록이 "Alignment held"이고 다음 기록이 "Aligned at Topic vN"으로 보인다. 두 입장 뒤에도 정렬은 Aligned 그대로이고, 현재 입장은 Undecided이며 Oppose는 이력에 남는다.
- Given 같은 흐름에서 지민의 context가 S-07을 열어 두었을 때, when 준호가 "Topic members" 입장을 기록하면, then 지민의 화면에는 새로고침 없이 준호의 Oppose와 그 이유가 보인다. 준호의 정렬 결과·답·이유와 "Only me" 입장의 position·이유는 지민의 `page.content()`, 접근성 트리, 페이지 제목에 없다.
- Given 기존 spec 7개(`tracer`, `ai-session`, `access-boundary`, `topic-workbench`, `partial-perspective`, `sharing`, `live-updates`)와 `seed_rerun`, when 실행하면, then 모두 그대로 통과한다.

## Implementation Notes

- 구현 형태: 핵심 질문은 `topic::decide_pose_key_question`이 사안 stream에 `TopicKeyQuestionPosed`로 쓰고, `TopicWorkbenchState.key_questions`가 질문 순서를 fold한다. `evolve_topic_access`와 PG `topic_access_version_projection`(commit과 catch-up)이 이 이벤트로 사안 version을 올린다. 정렬과 입장은 기록마다 새 UUID stream(expected 0)에 쓰고, PG `project_workbench_event`와 메모리 `workbench_snapshot`이 그 stream을 사안에 색인한다. 새 마이그레이션은 없다. 읽기와 쓰기는 `application/src/services/understanding.rs` 하나에 있고, `WorkbenchError`와 workbench helper(`required`, `content`, `domain_error`, `handle`)를 `pub(crate)`로 열어 재사용한다. 판정은 `AccessTarget::PersonalRecord`와 `AccessService::personal_record_visible`만 쓴다. 알림은 정렬을 본인에게만, 입장을 공개 범위대로 `Understanding` 종류로 보낸다. S-07은 `crates/web/src/understanding.rs`의 `TopicUnderstanding`이며, `Topic`에서 S-02 작업면 바로 뒤에 붙는다.
- 폼 의미: 첫 입력 때 본 `topic_version`을 고정한다(S-02 `draft_version`과 같다). `Conflict`가 난 뒤 "Reload understanding"을 누르면 고정과 재시도 요청만 풀고 입력은 남긴다. 그래서 질문이 생기기 전에 입력을 시작한 정렬 초안은 질문을 더한 뒤 처음 제출할 때 `Conflict`가 나고, 다시 불러온 뒤에야 제출된다.
- 구현 subagent는 domain·application·adapters·wire·server·web·e2e를 나눠 구현했다. 통합 뒤 `cargo test --workspace`와 clippy·fmt·license·`xtask verify`를 한 번 돌렸고, 그 과정에서 access 테스트의 exhaustive match와 알림 테스트 fixture의 컴파일 오류를 고쳤다.
- 검증에서 고친 것(`e2e/alignment-stance.spec.ts`만): (a) 질문 문구가 목록과 접힌 정렬 폼의 label에 둘 다 있어서 지민 쪽 단언을 `article` 안으로 좁혔다. (b) 두 번째 보류 기록 뒤에는 이전 보류 기록이 접힌 이력에도 있으므로 최신 기록(먼저 렌더링됨)을 `.first()`로 단언한다. 최신 기록이 보류가 아니면 첫 일치가 숨은 이력이 되어 실패한다. (c) 질문 0개 거절 단계가 준호의 정렬 초안을 질문 전 version에 고정해 뒤의 정상 제출이 `Conflict`로 끝났다(위 폼 의미대로의 동작). 그래서 이 단계를 지민 context로 옮겼다. (d) select의 접근 가능한 이름에는 선택된 option 문구가 붙으므로, S-02 spec처럼 "Position"·"Visibility"를 exact 없이 찾는다.
- 검증(`. "$HOME/.cargo/env"`, `CARGO_TARGET_DIR=/mnt/build/cargo`; PG는 k3d `k3d-dev-server-0:31433`, PostgreSQL 18.6, 테스트 role `ideapot_test`): `cargo test --workspace` 477 passed, 0 failed, 25 ignored. `cargo clippy --workspace -- -D warnings`, `cargo fmt --check`, `license-header-check: PASS`, `ALL GUARDS PASSED`. `pg_understanding`·`pg_workbench`·`pg_tracer`·`pg_ai_session`는 `PGDATABASE=postgres`에서 각 1 passed다. `pg_access_upgrade`는 `postgres` DB에 schema를 만들 권한이 없어 처음에 실패했으므로(SQLSTATE 42501, 테스트 role의 권한 문제이고 코드 문제가 아니다) 그 role이 소유한 임시 DB `ideapot_scratch_19`에서 다시 돌려 1 passed를 얻었고, 그 DB는 지웠다. `seed_rerun` 1 passed. `cargo xtask conformance`: `both backends passed; normalized transcripts identical`. Native e2e: `dx bundle`(`/tmp/ideapot-dist-1.9`), test-kit 서버, CLI로 0001–0012까지 마이그레이션한 새 DB `ideapot_e2e_19`, 합성 `CURSOR_KEY`·TRACER 비밀번호 세 개를 썼다. spec 수정 뒤 전체 suite는 12 passed(spec 8개)였고, `alignment-stance --repeat-each=3`은 3 passed였다. 수정 전 첫 전체 실행에서는 기존 spec 11개 test가 모두 통과하고 새 spec만 (a)로 실패했다.
- 행렬 감사: 질문 추가 `questions_are_ordered_shared_content_references_and_advance_the_topic_head`·e2e. 보류·의미 불명·정렬 `alignment::tests::{complete_answers_align_and_normalize_to_posed_order, missing_empty_or_unclear_answers_hold}`·`outcomes_normalize_all_questions_and_keep_stance_and_alignment_independent`·e2e. 질문 없음·이유 없음·빈 질문·범위 미선택 `empty_input_missing_choices_and_no_questions_are_rejected_without_commits`·e2e. 조작된 답 `unknown_duplicate_and_foreign_question_answers_share_one_generic_error`. 낡은 화면·버전이 지난 정렬 `stale_submissions_commit_nothing_and_old_alignment_keeps_its_recorded_version`·e2e. 정렬 뒤 반대 `outcomes_normalize_…`·e2e. Only me·공유 입장·정렬 무누설 `private_checks_and_stances_are_filtered_before_content_reads_or_metadata_serialization`·`notifications_follow_each_records_audience_and_current_membership`·server `understanding_delivery_preserves_serialized_privacy_identity_pending_retry_and_revocation`·e2e. 비구성원·없는 사안 `missing_denied_and_removed_topics_have_identical_errors_without_content_reads`·server test. 재시도·동시 변경 `retries_preserve_receipts_and_each_command_appends_only_one_event`·`concurrent_context_or_membership_changes_reject_the_entire_command_batch`·`concurrent_identical_commands_share_the_receipt_and_append_once`. 모두 위 실행에서 돌았고 통과했다.

## Plan Change Log

## Review Triage Log

### 2026-10-21 — Review pass
- verdicts: 1 findings — high 0, medium 1, low 0, false 0, maybe-false 0
- findings:
  - `[medium]` `[patch]` `crates/web/src/understanding.rs` "Check understanding" 재시도는 action을 live refresh로 바뀐 `questions` prop에서 다시 만든다. 그래서 "Outcome unknown" 뒤 다른 사람이 질문을 더하면 `answers`가 달라지고, `retry().filter(|request| request.action == action)`가 저장된 요청을 버리고 새 command ID를 만든다. 새 요청은 고정된 topic version 검사에서 "Not committed"로 끝나는데, 원래 요청은 이미 commit됐을 수 있다. 다시 불러와 제출하면 같은 정렬이 한 번 더 기록된다. 이는 계획의 "같은 요청을 다시 쓴다" 규칙 위반이다. 확인: 원래 코드가 `questions.iter().map(...)`으로 모든 현재 질문을 담았고, receipt 조회는 command ID 기준이다(`application/src/services/understanding.rs`의 `lookup_idempotent`). 적용: 새 `alignment_answers`는 답이 비어 있지 않거나 "Meaning still unclear"가 체크된 질문만 보낸다. 빠진 질문은 domain이 미답으로 기록하므로 결과는 같고, 손대지 않은 재시도는 같은 요청과 command ID를 다시 쓴다. web 단위 테스트 `alignment_retry_ignores_untouched_questions_added_by_live_refresh`와 `alignment_answers_omit_blanks_but_keep_unclear_questions`를 더했다. 재검증에서 Verification 명령을 모두 다시 실행했고 통과했다.

## Design Notes

이벤트(모두 `schema_version: 1`, 본문은 `ContentRef`):

```rust
// topic stream (topic module)
TopicKeyQuestionPosed { topic_id, question_id, question, posed_by }
// alignment stream, stream id = alignment_id (alignment module)
AlignmentRecorded { alignment_id, topic_id, member, topic_version: u64,
    answers: Vec<KeyQuestionAnswer { question_id, answer: Option<ContentRef>, meaning_unclear: bool }>,
    reason, outcome: AlignmentOutcome /* Aligned | Held */ }
// stance stream, stream id = stance_id (stance module)
StanceRecorded { stance_id, topic_id, member, topic_version: u64,
    position: StancePosition /* Support | Oppose | Undecided */, reason, audience: StanceAudience /* TopicMembers | Holder */ }
```

- 명령 이름은 `PoseKeyQuestion`, `RecordAlignment`, `RecordStance`다(금지 동사 Create·Delete·Update·Change·Post·Fetch·Load·Do를 쓰지 않는다). `decide_record_alignment(questions_in_posed_order, state, command)`의 오류는 `NoKeyQuestions`, `UnknownQuestion`, `DuplicateAnswer`, `AlreadyRecorded`, `InvalidContentReference`다. 빈 답 문자열은 `answer: None`이다.
- 핵심 질문을 사안 stream에 두는 이유: 정렬 batch가 사안 stream expected version 하나로 "그 사이 질문이 늘지 않았다"를 보장하고, 사안 버전이 곧 질문 집합의 버전이 된다. 질문을 별도 stream에 두면 새 stream 생성은 기존 expected version으로 감지되지 않는다. 정렬 기록과 입장 기록은 AD-3대로 각자 소유 모듈의 stream에 둔다.
- Wire: `UnderstandingCommandWire { command_id, topic_id, action }`. `action`은 `PoseKeyQuestion { question }`, `RecordAlignment { topic_version, answers: Vec<{ question_id, answer: String, meaning_unclear: bool }>, reason }`, `RecordStance { topic_version, position, reason, audience }`이고, 결과는 `WorkbenchResultWire`다. 오류는 `WorkbenchError`와 그 Display 문구를 그대로 써서 web의 충돌·결과 모름 분류가 바뀌지 않게 한다. 읽기는 `TopicUnderstandingWire { schema_version, topic_id, topic_version, read_at_micros, key_questions, my_checks /* newest first */, my_stances /* newest first */, shared_stances /* 다른 구성원의 Topic members 입장, newest first */ }`다.
- 화면(`data-component="alignment-record"`, 제목 "Understanding and stance"): "Key questions" 목록과 "Add key question" 폼("Visible to all topic members. Every key question must be answered for alignment."). "Your understanding"에는 "Only you can see your understanding checks."와 "An understanding check is not agreement with any decision."을 적는다. "Check understanding" 폼에는 질문마다 질문 문구로 이름 붙인 답 입력과 "Meaning still unclear" 체크, 그리고 "Reason"이 있다. 결과는 "Aligned at Topic vN." 또는 "Alignment held at Topic vN: K key question(s) unanswered or unclear."와 그 질문 목록이고, 이전 기록은 접힌 이력이다. "Your stance"에는 "Record stance" 폼("Position", "Reason", "Visibility"; 모두 "Choose explicitly"에서 시작)과 "Recorded separately from your understanding check; not agreement with a decision."을 두고, 현재 입장과 이력을 보인다. "Stances shared by other members"는 handle·position·이유·시각(UTC)·Topic vN을 보이며, 다른 사람의 기록에는 "current"라고 붙이지 않는다. 비어 있으면 "None yet"이다.
- 사안 버전이 지난 최신 정렬은 "Recorded for Topic vN; the topic is now at vM."으로 표시만 한다. 무효화 이벤트는 entry 11이 한다.

## Verification

**Commands:** (모두 `. "$HOME/.cargo/env"` 뒤에 실행한다. `CARGO_TARGET_DIR=/mnt/build/cargo`이면 산출물은 그 아래에 생긴다. PG 접속은 README의 로컬 또는 k3d 방식을 쓴다: `set -a; . ./.env; . ./.env.k3d; set +a`, 테스트 role은 `IDEAPOT_TEST_PGUSER`.)
- `cargo test --workspace` -- expected: 통과(PG 테스트 ignored)
- `cargo clippy --workspace -- -D warnings && cargo fmt --check && cargo xtask check-license-headers && cargo xtask verify` -- expected: 통과
- `cargo test -p ideapot-adapters --features pg --test pg_understanding --test pg_workbench --test pg_tracer --test pg_ai_session --test pg_access_upgrade -- --ignored`와 `cargo test -p ideapot-cli --test seed_rerun -- --ignored`(같은 PG 설정) -- expected: 통과
- `cargo xtask conformance` -- expected: 두 backend 통과, transcript 동일
- `dx bundle --platform web --package ideapot-server --features web --out-dir /tmp/ideapot-dist-1.9`, `cargo build -p ideapot-server --features test-kit`, `cargo build -p ideapot-cli`. 새 임시 DB를 `${CARGO_TARGET_DIR:-target}/debug/ideapot-cli migrate`로 마이그레이션한다. test-kit 서버 실행 파일을 bundle의 public 자산 옆에 두고 그 디렉터리에서 실행한다(`DATABASE_URL`·`PG*`·`CURSOR_KEY`·`IDEAPOT_QUESTION_LIMIT=10`·`IDEAPOT_CONTEXT_INPUT_BUDGET=1500`·`OPENAI_MODEL=gpt-6-luna`·`AI_TEST_SCENARIO=fixed-answer`, 서버와 CLI 모두 그 임시 DB를 가리킨다). 같은 DB·`CURSOR_KEY`·`TRACER_OWNER_PASSWORD`·`TRACER_OBSERVER_PASSWORD`·`TRACER_CONSULTANT_PASSWORD`로 `PLAYWRIGHT_BASE_URL=http://127.0.0.1:8080 IDEAPOT_CLI="${CARGO_TARGET_DIR:-$PWD/target}/debug/ideapot-cli" npx --prefix e2e playwright test --config=e2e/playwright.config.ts`를 실행하고, 이어서 같은 명령에 `e2e/alignment-stance.spec.ts --repeat-each=3`을 붙여 실행한다 -- expected: spec 8개 모두 통과, 반복 3회 통과

**Manual checks (if no CLI):**
- Docker가 없으면 compose e2e profile과 testcontainers 경로는 실행하지 않았다고 보고한다.

## Auto Run Result

**Summary:** `/topic/:id` now has a minimal S-07 **Understanding and stance** section after the S-02 workbench. Members add key questions. Each question is stored on the topic stream (`TopicKeyQuestionPosed`), visible to every member, required for alignment, and advances the topic version. An understanding check (`AlignmentRecorded`, its own stream) pins the viewed **Topic vN**, records every current question in posed order with its answer and "Meaning still unclear" flag, and requires a reason. The domain decides the outcome: **Aligned** only when every question has a non-blank answer that is not marked unclear, otherwise **Alignment held** with the unresolved questions. Checks are visible only to their author while that author is a member. A stance (`StanceRecorded`, its own stream) is Support, Oppose, or Undecided, with a required reason and an explicitly chosen **Only me** or **Topic members** visibility. Stances never change alignment, and alignment never changes stances. Other members see shared stances, but never as that member's current stance. Stale views get `Conflict` with inputs retained. "Outcome unknown" retries reuse the same request. An old check names its recorded topic version and the current one. Reads go through `AccessService` with the new `AccessTarget::PersonalRecord`. Notifications use a new `Understanding` change kind, delivered only to readers of the record.

**Files changed:**
- `crates/domain/src/{topic,alignment,stance,access,lib}.rs` plus the no-wildcard `DomainEvent` match sites (`artifact`, `comment`, `constitution`, `substrate`, application projections, `anchoring`, `round_opening`, `round_opened_golden`): key question command/event, alignment and stance modules, personal-record policy, notification decisions, topic-version fold.
- `crates/domain/tests/understanding_golden.rs`, `crates/domain/tests/golden/understanding_*.canonical.hex`: frozen canonical bytes and enum tags for the three events.
- `crates/wire/src/{understanding,lib}.rs`: S-07 command/read DTOs and `ChangeKind::Understanding`.
- `crates/application/src/{services/understanding.rs,services/access.rs,services/workbench.rs,services/mod.rs,ports/workbench.rs,testkit/commit_memory.rs,lib.rs}`: command handler, authorized read service, `personal_record_visible`, shared workbench helpers, memory snapshot routing, re-exports.
- `crates/application/tests/understanding.rs`: I/O-matrix, privacy, notification, retry, atomicity and concurrency regressions.
- `crates/adapters/src/{event_wire.rs,pg/ledger.rs,pg/topic_store.rs}`, `crates/adapters/tests/pg_understanding.rs`, `crates/adapters/Cargo.toml`: PostgreSQL event names, reconstruction, stream indexing, catch-up and topic-version projection, rebuild regression.
- `crates/server/src/sse/mod.rs`, `crates/server/tests/topic_understanding_access.rs`: notification kind mapping and server-boundary privacy/retry/pending/revocation test.
- `crates/web/src/{understanding,workbench,live_updates,routes,lib}.rs`: S-07 server functions and component, shared form helpers, notification kind test, mount.
- `e2e/alignment-stance.spec.ts`, `e2e/playwright.config.ts`, `README.md`: two-account browser verification (eighth configured spec) and documentation.

**Review findings:**
- Quick pass: 1 finding. Patched 1 `medium`: an unedited "Check understanding" retry after a live-refresh question addition dropped the saved request. Alignment submissions now carry only touched questions, so the retry reuses its command ID. Two web unit tests were added.
- Deferred: none. Rejected: none.

**Follow-up review recommendation:** `false`. This was the first pass, and it patched 0 `high` and 1 `medium` entries, below the threshold of two `medium` entries.

**Verification (final tree, after `. "$HOME/.cargo/env"`; `CARGO_TARGET_DIR=/mnt/build/cargo`; k3d PostgreSQL 18.6 at `k3d-dev-server-0:31433`, test role `ideapot_test`):**
- `cargo test --workspace`: 479 passed, 0 failed, 25 ignored.
- `cargo clippy --workspace -- -D warnings`, `cargo fmt --check`, `cargo xtask check-license-headers` (`PASS`), `cargo xtask verify` (`ALL GUARDS PASSED`): passed.
- `pg_understanding`, `pg_workbench`, `pg_tracer`, `pg_ai_session` and `seed_rerun`: 1/1 each. `pg_access_upgrade`: 1/1 in a role-owned scratch database, which was then dropped. The test role cannot create schemas in `postgres`; this is a harness/role constraint, not a code defect.
- `cargo xtask conformance`: `both backends passed; normalized transcripts identical`.
- Native e2e on the patched tree: fresh `dx bundle` and test-kit server, a fresh CLI-migrated database (0001–0012), and a synthetic `CURSOR_KEY` and tracer passwords. The full Playwright suite (8 specs) passed 12/12, and `alignment-stance --repeat-each=3` passed 3/3. Verification-time fixes were all in the spec (locator scoping and a draft-pin-aware ordering), as recorded in Implementation Notes. The server was stopped, the e2e database dropped, and the bundle, env file and Playwright results removed.

**Residual risks:**
- Each question's "Meaning still unclear" checkbox has the same accessible name; it is distinguished only by its position under the question's answer field.
- If a user starts an alignment draft before any key question exists, the draft is pinned to that topic version. The first submit after questions are added gets `Conflict` and needs "Reload understanding". This follows the S-02 stale-draft rule.
- Material and claim changes do not mark alignments stale yet (entry 11). S-07 only compares topic versions.
- Every read folds all topic events, including other members' private alignment and stance events, which are filtered before content is read. This is fine at demo scale and was not measured beyond it.
- Docker is unavailable in this devcontainer, so the compose e2e profile and the testcontainers paths were not run for this story.

## Code Review

### 2026-10-21

**Code review complete.** 0 `decision-needed`, 5 `patch`, 0 `defer`, 3 rejected.

Scope: baseline `d2c3d74a72b5f72caf45e723ef42b75a9bb68e4b` through the working tree; 45 files, 4,711 additions, 16 deletions. Review mode: `full`. Lenses: `blind-hunter`, `edge-case-hunter`, `verification-gap`, `intent-alignment`; no failed lenses. Edge-case hunter reported no findings.

- [x] [Review][Patch] Reauthorize cached understanding-command results after membership removal [crates/application/src/services/understanding.rs:205] — ID 1; `medium`; source: `blind-hunter`. The idempotency-hit branch returned the private record ID and cursor before checking current topic membership. A disposable harness exercised the actual application handler: after removing the submitting member, both a read and a fresh command returned `NotFound`, but replaying the committed private-stance request returned its original ID and cursor. Resolved: current access is checked before receipt recovery, independently of the submitted topic version; removed-member regressions and an actual PostgreSQL/browser replay confirm denial without exposing the ID or cursor.
- [x] [Review][Patch] Keep a version conflict latched until explicit recovery [crates/web/src/understanding.rs:271] — ID 2; `medium`; source: `blind-hunter`. `conflicted.set(conflict)` cleared an existing conflict on a subsequent non-conflict failure. The reload effect then skipped resetting the stale pinned version. A disposable Dioxus-signal harness observed `conflicted=false` and `draft_version=Some(5)` after conflict, transient error, and explicit reload. Resolved: errors only set the flag when a conflict occurs; success and explicit recovery clear it. Browser coverage and a separate actual-surface smoke confirmed successful submission after conflict, transport failure, and reload.
- [x] [Review][Patch] Exercise unknown-outcome retries through the actual S-07 form [e2e/alignment-stance.spec.ts:104] — ID 3; `medium`; source: `verification-gap`. The helper test reconstructed request selection and the server test manually resubmitted a saved request, bypassing browser retention. Resolved: the browser now loses a committed response, receives another member's new question, preserves the draft across read failure/recovery, and retries with an identical complete body and command ID. It verifies the recovered result and exactly one added understanding record. The copied request-selection unit test was removed; the answer-normalization boundary test remains.
- [x] [Review][Patch] Verify successful submission after reloading a conflicted draft [e2e/alignment-stance.spec.ts:181] — ID 4; `medium`; source: `verification-gap`. The prior stale-draft scenario ended after reload and input-retention assertions. Resolved: it now covers conflict, a subsequent aborted submission, explicit reload, and successful commitment at the refreshed topic version, preserving position, visibility, and reason.
- [x] [Review][Patch] Verify S-07 draft retention when its own reflected read fails [e2e/alignment-stance.spec.ts:146] — ID 5; `medium`; source: `verification-gap`. Existing read-failure coverage targeted another surface. Resolved: the new browser path fails the understanding reflected read and verifies the prior display, answers, unclear flag, reason, and saved uncertain-outcome request through failure and recovery. Reload synchronization matches observed responses to the cursor actually rendered, without assuming the first response wins.

Verification for this review: an offline disposable Cargo harness ran the actual application commands against `MemoryCommitPort`, plus the extracted form error/reload handlers using Dioxus signals. Both reported defects reproduced. No browser run, full test suite, PostgreSQL integration run, or production-code mutation was performed during this review. Verification-gap findings retain their lens's filed test/search evidence; they are not claims that those failures were observed in the browser.

#### Rejected

- ID 6; `false`; source: `intent-alignment` — Semantic or mutually assessed understanding is a broader reading, not a defect against this plan: the intent contract explicitly defines `Aligned` from nonblank answers and no unclear flags, and excludes AI assessment.
- ID 7; `false`; source: `intent-alignment` — Full-workbench context/dependency pinning is outside this increment: the contract explicitly pins the topic stream head and leaves dependency invalidation to entry 11.
- ID 8; `false`; source: `intent-alignment` — Separate breadth/depth or partial-topic alignment scope is not missing from the bounded contract: it explicitly makes every topic key question required and excludes partial-topic alignment. The auditor's disclosure and downstream-consumer observations describe implemented or explicitly deferred scope, not additional defects.

#### Approved patch completion — 2026-10-21

All five patch items were applied after the user selected **Apply every patch**. No decision-needed or deferred items were changed. The plan status remains `built`; no commit was made. README now documents current-membership receipt recovery, latched conflicts, transient-read draft retention, and the browser recovery coverage.

Verification:
- `cargo test -p ideapot-application --test understanding`: 12 passed.
- `cargo test -p ideapot-web --lib understanding`: 1 passed.
- `cargo test -p ideapot-server --test topic_understanding_access`: 1 passed.
- `cargo fmt --check`, `cargo clippy --workspace -- -D warnings`, `cargo xtask check-license-headers`, `cargo xtask verify`: passed; license headers `PASS`, `ALL GUARDS PASSED`.
- Fresh hydrated native bundle and CLI-migrated isolated PostgreSQL database: `alignment-stance.spec.ts --repeat-each=3` passed 3/3; the complete configured Playwright suite passed 12/12 with the explicit `test-kit` server.
- Separate browser smoke: stale Oppose/Only me draft retained its choices and reason after conflict and an aborted request, then committed at Topic v4 after reload. A member's committed private-stance request was captured, membership removed through the CLI, and the exact request replayed with the still-authenticated browser session: `not found`, without the original record ID or cursor; protected topic UI was removed.

Verification-time corrections were limited to harness/test setup: one Rust assertion needed formatting; the new checkbox locator initially matched nothing; the reload helper initially selected a response whose randomized cursor was superseded by another read. The first native bundle executable included web-only hooks and could not serve SSR, so verification used the server-only executable beside its public assets. Rust test compilation subsequently replaced the shared native executable with a non-test-kit build, causing five AI-dependent browser failures; rebuilding the explicit test-kit executable after Rust checks restored the full 12/12 suite. The Dioxus CLI emitted a 0.7.10/0.7.9 version warning, but bundling completed and browser verification passed.

Cleanup: the managed smoke browser and verification server were closed, the isolated database was dropped, and the generated bundle, temporary credentials, browser results, and failed-run fixture directories were removed.
