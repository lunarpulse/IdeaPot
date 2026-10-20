---
title: 'S-04 공유 미리보기와 파생 경계: 선택 공유, 수신자 권한 미리보기, 여러 소유자 파생물 차단, 공유 중단'
type: 'feature'
ticket: '7'
created: '2026-10-20'
status: 'built'
baseline_revision: 'cd8c40e945a086fd031a9d776e322a4499e2014f'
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

**Problem:** 전문가–AI 대화와 그 파생물은 지금 세션 소유자에게만 보이며, 고른 내용만 다른 구성원에게 공개하는 경로가 없다. 자료의 공개 범위도 "Topic members"와 "Only me" 둘뿐이라 특정 구성원 한 명에게만 공유할 수 없다. 여러 소유자의 입력을 합친 파생물의 공개 범위(D39/D45)를 판정하는 정책도 없다. 그래서 CAP-14와 CAP-16을 충족하지 못한다.

**Approach:** ledger를 정본으로 하는 `sharing` 모듈을 두고, `AccessService`에 공유와 파생물 판정을 더한다. 준호는 S-03에서 공유할 내용을 고른다. S-04 미리보기에서 실제 공개 내용, 제외 항목, 수신자·범위·권한, 파생물 입력의 판정 결과를 확인한 뒤 명시적으로 공유한다. 나중에 공유를 중단할 수도 있다. 수신자가 파생물의 입력을 모두 볼 수 없으면 공유를 막는다. `e2e/sharing.spec.ts`로 검증한다.

## Boundaries & Constraints

**Always:**
- 판정은 `domain::access` 정책 함수와 `AccessService`에서만 한다(AD-8). 공유와 공유 중단은 명령 → handler → `decide` → `CommitPort::commit` 한 경로로 ledger 이벤트가 된다(AD-2, AD-4). 이벤트에는 본문을 넣지 않고 `ContentRef`만 담는다.
- 비공개 기본(FR-15, AD-8): 공유 선택을 거치지 않은 대화와 파생물은 세션 소유자만 본다. 선택하지 않은 문답은 선택한 내용과 함께 공개되지 않는다(CAP-14).
- 공유는 수신자의 시스템 권한을 넘지 않는다. 수신자는 현재 사안 구성원이어야 한다. 구성원이 아니게 되면 공유된 내용도 보이지 않는다.
- 파생물은 그 입력을 모두 볼 수 있는 사람만 본다(D39). 미리보기와 공유 명령은 모두 수신자마다 모든 입력을 판정한다. 하나라도 거부되면 공유를 commit하지 않는다. 이 판정은 공유 시점에 한 번으로 끝나지 않고, 수신자가 새로 조회할 때마다 다시 한다. 입력의 공유가 중단되면 파생물의 공개 범위를 다시 계산한다(CAP-16).
- 미리보기에는 다음을 보인다:
  - 공유될 실제 내용(본문)과 제외 항목
  - 수신자, 범위("This topic"), 권한("Read")
  - 파생물의 입력 목록(공유자가 볼 수 있는 것만)과 판정 결과

  차단 상태에서는 Share 버튼에 `aria-disabled="true"`를 두고 `aria-describedby`로 이유에 잇는다. `role="status"` 피드백과 다음 행동("Back to edit", 수신자 제외)도 둔다. 취소와 Escape는 저장된 선택을 버리지 않는다.
- "일부 관점이 빠짐" 표시는 공유 뒤에도 유지된다. 수신자에게 보이는 빠짐 정보에는 수신자가 볼 수 있는 기록만 들어간다(D46, AD-8).
- 무누설: 수신자가 볼 수 없는 입력이나 공유는 이름·ID·존재·개수가 DOM, 접근성 트리, 페이지 제목에 나타나지 않는다. 공유를 중단해도 이미 읽은 내용을 회수한다고 약속하지 않으며, 미리보기에 그 점을 적는다.
- UI 문구는 영어다(1.1–1.6 관례). 이름은 `CONVENTIONS.md`를 따르고, 금지 동사(Create/Update/Change/Delete/Post/Fetch/Load/Do)는 쓰지 않는다.

**Never:** 다음은 이 스토리에서 하지 않는다.
- 기본 공유 설정 관리 화면과 OQ-1(CAP-15 관리)
- S-05·S-09·S-12 화면
- 외부 전달(AD-14)
- SSE 수신자별 알림(entry 8)
- 공식화
- 기존 이벤트 바이트, golden, 마이그레이션 `0001`–`0012` 변경
- S-02 주장(`ClaimRecorded`)의 공개 범위 재해석
- 클라이언트가 보낸 수신자 권한이나 입력 목록 신뢰
- 로그에 본문 남기기
- `crates/positive-controls/*`와 레거시 경로 변경

**Decisions (사용자, 2026-10-20):** 권장안 (a)를 모두 받아들였다.
- D1 통찰: 준호가 S-03 비공개 세션에 직접 쓰는 비공개 통찰 기록이다. 여러 개를 쓸 수 있고, 그중 고른 것만 공유한다. S-02의 `ContributionForm::Insight` 주장은 이미 모든 구성원에게 보이므로 쓰지 않는다.
- D2 요약: 준호가 고른 문답만으로 새 AI 요약을 만든다. 모델을 한 번 호출하고 세션 질문 한도에서 차감한다. 새 조립 규칙 버전을 두고 입력 lineage를 기록한다.
- D3 요약의 자료 입력: 요약을 요청할 때 준호가 읽을 수 있는 자료를 직접 골라 붙인다. AD-8과 데이터 처리 범위를 확인한 뒤 본문을 넣는다. `private-question-v2`의 질문 조립은 바꾸지 않는다.
- D4 자료의 제한 공유: 등록자가 기존 자료를 특정 구성원에게 공유하거나 공유를 중단한다. 같은 `sharing` 명령을 쓰며, S-02 자료 기록에 "Share"를 둔다.
- D5 수신자와 표시: 수신자는 공유자를 뺀 현재 사안 구성원을 체크박스로 고르며, 미리 선택된 항목은 없다. 수신자 쪽 표시는 S-02 작업면의 새 "Shared with you" 영역이다. 작성자, 종류, 본문을 보이고, 요약에는 빠짐 표시를 붙인다.
- D6 여러 소유자 파생물: 이 스토리는 교집합 판정과 차단만 한다. 입력 소유자 전원이 파생물 공유를 승인하는 흐름은 뒤로 미룬다.
- D7 공유 중단: S-03 패널의 "Your shares" 목록에서 공유마다 "Stop sharing"을 둔다. 영향받는 수신자를 확인한 뒤 commit한다.
- D8 원문: 문답 한 쌍(질문과 답)을 통째로 고르는 것도 허용하고, 같은 파생물 판정을 적용한다.

## I/O & Edge-Case Matrix

| Scenario | Input / State | Expected Output / Behavior | Error Handling |
|----------|--------------|---------------------------|----------------|
| 고른 통찰 공유 | 준호가 통찰 2개 중 1개와 지민을 고르고 공유 | 지민은 고른 1개만 본다. 다른 통찰·문답·세션의 존재는 지민의 DOM·접근성 트리·제목에 없다 | — |
| 입력 불일치 차단 | 민서가 준호에게만 공유한 메모를 입력으로 쓴 요약을 지민에게 공유하려 함 | 미리보기에 차단 이유가 보이고 Share는 비활성이다. commit 없음. 지민 화면에 요약·메모의 흔적이 없다 | 명령도 `Denied`(클라이언트 우회 방지) |
| 수신자 제외 | 차단 상태에서 지민을 수신자에서 뺌 | 남은 수신자가 모든 입력을 볼 수 있으면 Share가 가능하다 | — |
| 공유 중단 | 준호가 통찰 공유를 중단 | 지민의 새 조회에 나오지 않는다. 이미 읽은 화면의 회수는 약속하지 않는다 | — |
| 입력 공유 중단 | 민서가 메모 공유를 중단(D4) | 그 메모를 입력으로 쓴 파생물은 준호도 새로 공유할 수 없다. 이미 공유된 파생물은 입력을 볼 수 없게 된 수신자의 새 조회에서 사라진다 | — |
| 구성원 제거 | 지민을 사안에서 뺌 | 공유된 내용도 접근 불가 응답이 된다 | 같은 `not found` |
| 취소 | 미리보기에서 Cancel 또는 Escape | commit 없음, 선택 유지 | — |
| 재시도 | 같은 command ID | 이벤트 추가 없이 원래 결과를 돌려준다 | — |
| 판정 중 변경 | 미리보기와 공유 사이에 권한이나 입력 공유가 바뀜 | commit 없음 | `Conflict` 뒤 미리보기를 다시 연다 |

</intent-contract>

## Code Map

- `crates/domain/src/access.rs:8-60` -- `TopicAccessFacts`, `AccessTarget::{Topic, Session, Evidence{private_owner}}`, `decide_access`. 공유 수신자나 파생물 입력 교집합을 다루는 판정 대상은 아직 없다. Design Notes의 규칙을 여기에 더하고, 함수는 순수하게 유지한다.
- `crates/domain/src/lib.rs:13-24,140-161,203-229` -- 모듈 목록(`sharing` 없음), 닫힌 `DomainEvent`, canonical encode. 새 최상위 이벤트(`ItemShared`, `ShareStopped`)를 더하면 아래 exhaustive match 지점마다 명시적인 arm이 필요하다(wildcard 금지).
  - `artifact/mod.rs:488-529`, `comment.rs:146-175`, `constitution/mod.rs:225-267`, `substrate/mod.rs:114-142`
  - `application/src/projections/{artifact.rs:52-92,comment.rs:95-129,comment_thread.rs:43-75}`, `services/anchoring.rs:22-57`, `services/round_opening.rs:161-183,233-263`
  - `domain/tests/round_opened_golden.rs:79-105`
  - `adapters/src/event_wire.rs:32-82`, `adapters/src/pg/ledger.rs:961-1062`(문자열 → 이벤트)
  - `adapters/src/pg/topic_store.rs:333-470`(commit 시 projection), `:747-917`(catch-up allowlist와 dispatch), `:1088-1134` `project_workbench_event`(stream → 사안 색인)
  - `application/src/testkit/commit_memory.rs:502-513`: wildcard라서 새 stream이 조용히 빠진다. `ItemShared`·`ShareStopped`의 `topic_id`로 고르는 arm을 더한다.
- `crates/domain/src/ai_session.rs:49-92,115-254` -- `AiSessionEvent`(payload에 `schema_version` 없음, 세션 stream = `session_id`)와 decide 함수들. 여기에 `InsightRecorded`, `SummaryComposed` 변형과 그 decide를 더한다. event type이 같은 `AiSession`이라 PG `session_content`(`topic_store.rs:537`)가 그대로 읽는다.
- `crates/domain/src/source.rs:8-35` -- `MaterialAudience::{TopicMembers, Registrant}`, 불변인 `MaterialRegistered`. 바이트는 그대로 두고, 자료의 제한 공유는 `ItemShared{item: Material}`로 표현한다.
- `crates/domain/src/claim.rs:28-42,74-87` -- `ContributionForm::Insight` 주장은 모든 구성원에게 보인다(`application/tests/workbench.rs:201-280`이 고정). 바꾸지 않는다.
- 새 이벤트 본보기: `source.rs:54-129`, `ai_session.rs:115-254`. golden: `domain/tests/{workbench_golden.rs:25-138,ai_session_golden.rs:22-132}`, `tests/golden/*.canonical.hex`. `cargo xtask regen-golden`은 reference vector만 다시 만들므로, 새 vector는 기존 테스트 패턴대로 직접 고정한다.
- `crates/application/src/services/access.rs:11-221` -- `AccessService`(`topic_access`, `session_access`, `evidence_access`, `filter_evidence`, `filter_evidence_snapshot`), `EvidenceCandidate{reference, topic_id, private_owner, event_id}`. 후보에 공유받은 사람 집합을 더하고, 자료·공유 항목 판정을 여기에 둔다. `resolve_scope`(`:336-376`, SSE 사안 범위)는 바꾸지 않는다.
- `crates/application/src/services/ai_session.rs:110-550` -- `open_ai_session`, `ask_question`(guard·idempotency → 세션 판정 → 한도·승인·`permits` → 작업면 snapshot → 후보 판정 → 본문 → 조립 → 재판정 → 모델 → 덮어쓰기 → batch). `record_insight`와 `compose_summary`는 이 순서와 오류 mapping을 그대로 따른다. turn ID는 `answer_ref.content_id`(`ids.next_uuid()`, `:312-319`)다. `EventId`는 프로세스마다 0부터 세므로 ID로 쓰지 않는다(deferred-work).
- `crates/application/src/services/context_assembler.rs:10,107-380` -- `PRIVATE_QUESTION_ASSEMBLY_VERSION`, `pub(crate) fn perspectives(&WorkbenchSnapshot)`(`:157`), first-fit 예산과 빠짐 계산. 요약 조립 `share-summary-v1`은 이 관점 처리를 재사용한다. `private-question-v2`는 바꾸지 않는다(`tests/workbench.rs:1494-1570`이 자료 제외를 고정).
- `crates/application/src/ports/ai_session.rs:11-97` -- `ModelAnswer`(`partial_perspective`, `inaccessible_evidence_count`), `SessionTurn`, `AiSessionView{state, version, authorization_position, turns}`. view에 통찰과 요약 목록을 더한다.
- `crates/application/src/services/workbench.rs:87-260,263-500,782-839,1115-1144` -- 공유 handler와 받은 공유 읽기의 본보기다.
  - `Fold`와 자료 → `EvidenceCandidate` 변환(`:230-260`)
  - `TopicWorkbenchService::{read, material}`: 판정 → 본문 → 재판정
  - `handle_workbench` 명령 패턴: principal, `IdempotencyKey`, guard, receipt 먼저 확인, snapshot fold, decide, `CommitBatch`
  - 관련 port: `ports/persistence.rs:11-100`(`CommitBatch`, `PortError`), `ports/workbench.rs:7-23`(`WorkbenchSnapshot{access, events, handles}`)
- `crates/adapters/src/pg/topic_store.rs:520-570,1031-1086` -- `session_content`(세션 stream의 `AiSession` 이벤트를 fold하며 판정하지 않음)와 `workbench_snapshot`(사안 stream과 `topic_workbench_stream_projection`의 stream 이벤트를 한 트랜잭션에서 읽음). share stream을 이 색인에 넣으면 snapshot에 그대로 들어온다. 새 테이블이 필요 없으므로 마이그레이션은 더하지 않는다.
- `crates/application/src/testkit/commit_memory.rs:162-260,452-523` -- 메모리 backend(`AiSessionReadPort` 없음). 테스트는 `application/tests/workbench.rs:848-984`의 `AiReader`를 쓰며, 이것도 새 세션 이벤트를 fold해야 한다.
- `crates/wire/src/lib.rs:525-583`, `crates/wire/src/workbench.rs:7-172` -- `AiSessionWire`, `AiSessionTurnWire{question, answer}`, `AiAnswerWire`, `PartialPerspectiveWire`, `TopicWorkbenchWire`, `MaterialWire`(audience는 문자열). 공유 미리보기와 공유 항목은 새 `crates/wire/src/sharing.rs`에 두고 `AiSessionWire`를 재사용하지 않는다. 그래야 고르지 않은 문답이 섞이지 않는다.
- `crates/web/src/routes.rs:97-234,322-533,1254-1440`, `crates/web/src/workbench.rs:9-89,129-310,378-598`, `crates/web/src/app_state.rs:20-64` -- 웹 쪽 패턴.
  - S-03 패널(`Topic`)과 서버 함수 `load_topic_ai`, `owned_ai_session`(판정 → 본문 → 재판정)
  - `PartialPerspectiveNotice`(`routes.rs:179-234`, 재사용)와 오류 문구 mapping(`routes.rs:97-123`)
  - 작업면 폼 패턴: `<details>` 안의 폼, command ID 재사용, "Committed."(`role="status"`), 오류(`role="alert"`)
  - 준비 표식 `[data-component="topic-workbench"][data-hydrated="true"]`
- `crates/server/tests/topic_workbench_access.rs:63-549`, `topic_detail_access.rs:108-248` -- 서버 함수 테스트 본보기. 직렬화 wire 무누설, 같은 command 재시도, `Notify`로 판정 중 권한 변경을 다룬다.
- `crates/cli/src/main.rs:247-493` -- seed schema v3는 계정 수 제한이 없다. CLI는 바꾸지 않는다.
- e2e와 배포 설정:
  - `e2e/playwright.config.ts:3-13`(`testMatch` 명시 목록), `e2e/fixtures/tracer.json`(계정 둘, 바꾸지 않음)
  - `e2e/partial-perspective.spec.ts:21-105,259-294`: fixture 복제와 seed, "Only me" 자료 등록, 세션 열기와 질문, `page.content()`·`ariaSnapshot()`·`title()` 무누설 도우미
  - `e2e/topic-workbench.spec.ts:366-395`: `signIn`, `ready`, `form`, `commit`. 공유 모듈이 없으므로 필요한 것만 복사한다.
  - `docker-compose.yml:93-120`(playwright env), `.env.example:15-31`, `README.md:197-355`
- 지킬 것: `domain`의 순수성, `adapters`가 `domain`에 직접 의존하지 않는 것(application re-export 사용), web의 wasm-clean(`xtask/src/main.rs:438-615`).

## Tasks & Acceptance

**Execution:**
- [ ] `crates/domain/src/{sharing.rs,access.rs,ai_session.rs,lib.rs}`와 exhaustive match 지점 -- `sharing` 모듈(`ShareItems`·`StopSharing` 명령, `ItemShared`·`ShareStopped` 이벤트, `SharedItem`, share fold와 decide), `AiSessionEvent::{InsightRecorded, SummaryComposed}`와 decide, Design Notes의 판정 규칙 -- AD-2·AD-3·AD-8 단일 경로
- [ ] `crates/domain/tests/` -- 정책 단위 테스트(교집합, 소유자 공유 예외, 공유자·수신자 구성원 조건, 중단된 공유)와 새 이벤트 넷의 canonical golden(`.canonical.hex`) -- 바이트 고정
- [ ] `crates/application/src/services/{access.rs,sharing.rs,workbench.rs,ai_session.rs,context_assembler.rs}`, `ports/ai_session.rs`, `lib.rs` -- 판정과 쓰기를 한 곳에서만 한다.
  - `AccessService`의 자료·공유 항목 판정
  - `SharingService`: 수신자 후보, 미리보기, `handle_share_items`, `handle_stop_sharing`, 내 공유 목록, 받은 공유 읽기와 반환 직전 재판정
  - 작업면의 공유받은 자료와 "Shared with you", 세션 view의 통찰·요약
  - `record_insight`, `compose_summary`(`share-summary-v1`)
- [ ] `crates/application/src/testkit/commit_memory.rs`, `crates/application/tests/workbench.rs`의 `AiReader` -- share stream을 snapshot에 넣고 새 세션 이벤트를 fold한다 -- 메모리 backend 동등
- [ ] `crates/adapters/src/{event_wire.rs,pg/ledger.rs,pg/topic_store.rs}` -- 이벤트 이름과 재구성, commit 시와 catch-up 때의 share stream 색인, `session_content`의 통찰·요약 fold -- PG 영속화(마이그레이션 없음)
- [ ] `crates/application/tests/{sharing.rs,ai_session.rs,workbench.rs}` -- 회귀. 다음을 테스트한다.
  - I/O 매트릭스 전 행
  - Design Notes의 요약 규칙: 고른 문답과 붙인 자료만 prompt에 들어감, 거부 자료는 `NotFound`, `EvidenceUsed`의 purpose·version·lineage, 한도 차감과 소진, 재시도
  - 공유자 제거, 자기 요약의 입력 접근 상실
- [ ] `crates/adapters/tests/pg_sharing.rs` -- PG에서 공유·중단·재조회, catch-up 재구성 뒤 같은 결과, 요약 저장과 재조회 -- backend 동등
- [ ] `crates/wire/src/{sharing.rs,lib.rs}` -- 미리보기, 공유 항목, 공유 명령, 내 공유, 통찰·요약 wire와 `AiSessionTurnWire.turn_id` -- AD-13
- [ ] `crates/web/src/{sharing.rs,routes.rs,workbench.rs,lib.rs}` -- 서버 함수와 UI -- Design Notes의 UI
  - S-03: 통찰, 요약, 공유 선택
  - 토픽 페이지에 하나뿐인 nonmodal S-04 영역과 "Your shares"
  - S-02: 자료 "Share", "Shared with you", 공유받은 자료 표시
- [ ] `crates/server/tests/sharing_access.rs` -- AD-8. 다음을 다룬다.
  - 수신자 서버 함수 응답의 직렬화 무누설
  - 같은 command 재시도
  - 읽는 중 공유가 중단되면 반환하지 않음
  - 클라이언트가 우회한 공유는 `Denied`
- [ ] `e2e/sharing.spec.ts`, `e2e/playwright.config.ts`, `docker-compose.yml`, `.env.example`, `README.md` -- verify
  - 아래 AC의 흐름과 `testMatch` 등록
  - 세 번째 계정 `tracer_consultant`의 `TRACER_CONSULTANT_PASSWORD`: playwright 서비스, `.env.example`, native 실행 문서
  - 공유 동작 문서

**Acceptance Criteria:**
- Given 사안 A의 소유자가 준호(`tracer_owner`)이고, 지민(`tracer_observer`)과 민서(`tracer_consultant`)가 구성원이며, A가 처리 승인됨. 민서는 "Only me" 메모를 등록하고 S-02의 "Share"로 준호에게만 공유함. 준호는 비공개 질문 둘과 통찰 둘을 기록하고, 질문 하나와 민서의 메모로 요약을 만듦. when 준호가 통찰 하나만 골라 미리보기에서 지민을 고르고 Share하면, then 다음이 성립한다.
  - 미리보기에 그 통찰 본문, "Not shared" 안내, 수신자 `tracer_observer`, "This topic", "Read"가 보인다.
  - 지민의 S-02 "Shared with you"에는 그 통찰만 보인다.
  - 다른 통찰, 질문과 답, 요약, 메모의 제목과 본문, 세션 ID는 지민의 `page.content()`, 접근성 트리, 페이지 제목에 없다.
- Given 위 상태, when 준호가 요약을 골라 지민을 수신자로 고르면, then 다음이 성립한다.
  - "Sharing blocked"와 메모 제목을 담은 이유가 보인다.
  - Share는 `aria-disabled="true"`이고, 눌러도 아무것도 commit되지 않는다.
  - "Remove tracer_observer from recipients"를 누르면 차단 안내가 사라진다.
  - 지민의 화면에는 요약도 메모도 없다.
- Given 지민이 공유받은 통찰을 본 상태, when 준호가 "Your shares"에서 "Stop sharing"을 확인하면, then 지민이 새로고침했을 때 통찰이 없고, 준호의 "Your shares"에서도 사라진다.
- Given 민서가 메모를 준호와 지민 모두에게 공유했고, 준호가 그 메모로 만든 요약을 지민에게 공유해 지민이 그것을 본 상태, when 민서가 지민에 대한 메모 공유를 중단하면, then 지민이 새로고침했을 때 요약이 없다.
- Given e2e 설정과 세 계정 비밀번호, when 기존 다섯 spec과 `seed_rerun`을 실행하면, then 1.1–1.6 동작이 그대로 통과한다.

## Implementation Notes

- Preview concurrency dependencies stay server-side. The wire carries two fixed-size SHA-256 commitments (workbench snapshot and complete selection dependencies), not stream identifiers or dependency counts; sharing reconstructs and compares them before committing the authoritative expected versions. This avoids disclosing unrelated private share streams through preview metadata.
- Received content and restricted material reads use a fresh ledger snapshot after reading bodies. Revoked items are removed rather than relying only on topic-stream version checks.
- Initial implementation workers did not run verification. The integrating agent subsequently authorized this worker to execute the complete verification sequence and repair failures.

### Verification execution (2026-10-20)

All Cargo commands below ran after `. "$HOME/.cargo/env"` with `CARGO_TARGET_DIR=/mnt/build/cargo`.

1. `cargo test --workspace` — initial attempts exposed invalid canonical string references, ambiguous test imports, private fold fields, an unclosed UI component, and a moved topic identifier. These were repaired without weakening test expectations. Final execution: **460 passed, 0 failed, 23 ignored** across 104 test-result summaries (PG suites are explicitly exercised below).
2. `cargo clippy --workspace -- -D warnings && cargo fmt --check && cargo xtask check-license-headers && cargo xtask verify` — initial attempts found a collapsible conditional and formatting differences. After fixing the conditional and running `cargo fmt` twice to stabilize formatting, all four commands **passed**; `xtask verify` reported **ALL GUARDS PASSED** (its caught positive-control panics are expected).
3. `DATABASE_URL=postgres://ideapot:ideapot@127.0.0.1:5432/ideapot cargo test -p ideapot-adapters --features pg --test pg_sharing --test pg_ai_session --test pg_workbench --test pg_tracer --test pg_access_upgrade -- --ignored` — **5 passed, 0 failed, 0 ignored**.
4. `DATABASE_URL=postgres://ideapot:ideapot@127.0.0.1:5432/ideapot cargo test -p ideapot-cli --test seed_rerun -- --ignored` — **1 passed, 0 failed, 0 ignored**.
5. `DATABASE_URL=postgres://ideapot:ideapot@127.0.0.1:5432/ideapot cargo xtask conformance` — memory and PostgreSQL suites **both passed**, **2 test functions passed**, normalized transcripts identical.
6. `dx bundle --platform web --package ideapot-server --features web --out-dir /tmp/ideapot-s04-native-dist && cargo build -p ideapot-server --features test-kit && cargo build -p ideapot-cli` — **all three commands passed**. `dx` emitted its installed CLI/library version warning (`0.7.10` versus `0.7.9`) but produced both bundles successfully.
7. `PGPASSWORD=<local PostgreSQL password> psql -h 127.0.0.1 -U ideapot -d postgres -c 'CREATE DATABASE ideapot_s04_native_implementation_20261020'` and `DATABASE_URL=postgres://ideapot:ideapot@127.0.0.1:5432/ideapot_s04_native_implementation_20261020 /mnt/build/cargo/debug/ideapot-cli migrate` — **both passed**. Credential assignments are intentionally not recorded.
8. Native server startup from `/mnt/build/cargo/debug/ideapot-server` initially failed because Dioxus resolves `public/` beside the executable rather than the working directory. `cp /mnt/build/cargo/debug/ideapot-server /tmp/ideapot-s04-native-dist/test-server` placed the executable beside bundled assets; the corrected server startup **passed readiness on 127.0.0.1:8080**. Runtime configuration used the isolated database above, matching `PG*`, `CURSOR_KEY`, `IDEAPOT_QUESTION_LIMIT=10`, `IDEAPOT_CONTEXT_INPUT_BUDGET=1500`, `OPENAI_MODEL=gpt-6-luna`, `AI_TEST_SCENARIO=fixed-answer`, `IP=127.0.0.1`, and `PORT=8080`.
9. With the same isolated `DATABASE_URL`, matching `PG*` and `CURSOR_KEY`, all three demo `TRACER_*_PASSWORD` variables, `CARGO_TARGET_DIR=/mnt/build/cargo`, and `IDEAPOT_QUESTION_LIMIT=10` in the environment, the exact browser invocation was:

   ```bash
   . "$HOME/.cargo/env" &&
   IDEAPOT_CONTEXT_INPUT_BUDGET=1500 \
   PLAYWRIGHT_BASE_URL=http://127.0.0.1:8080 \
   IDEAPOT_CLI=/mnt/build/cargo/debug/ideapot-cli \
   npx --prefix e2e playwright test --config=e2e/playwright.config.ts
   ```

   First execution: **9 passed, 1 timed out**. The blocked-button test used ordinary `click()`, which Playwright waits to make actionable even for `aria-disabled`; it now uses `click({ force: true })` to exercise the existing handler guard while retaining both disabled-attribute assertions and the assertion that **zero share requests** are sent. No behavioral expectation was removed or weakened. Final execution: **10 passed, 0 failed**, all six specs, **59.7 seconds**.
10. Under that same environment:

    ```bash
    . "$HOME/.cargo/env" &&
    IDEAPOT_CONTEXT_INPUT_BUDGET=1500 \
    PLAYWRIGHT_BASE_URL=http://127.0.0.1:8080 \
    IDEAPOT_CLI=/mnt/build/cargo/debug/ideapot-cli \
    npx --prefix e2e playwright test --config=e2e/playwright.config.ts sharing.spec.ts --repeat-each=2
    ```

    Result: **2 passed, 0 failed**, **24.3 seconds**.

The native browser checks used a fresh CLI-migrated database and the deterministic test-kit model, not a production provider. Docker is not installed, so the optional Compose e2e profile was **not run**; its native equivalent above passed. Runtime credential values are omitted deliberately.

After verification, the native test server was stopped and the worker-created isolated database was dropped successfully. The bundled verification assets remain at `/tmp/ideapot-s04-native-dist`.

### Main-session verification and matrix audit (2026-10-20)

- Re-ran the plan's Verification on the final tree:
  - `cargo test --workspace`: 460 passed, 0 failed, 23 ignored.
  - clippy `-D warnings`, `fmt --check`, license headers (`PASS`) and `xtask verify` (`ALL GUARDS PASSED`) all passed.
  - PostgreSQL: `pg_sharing`, `pg_ai_session`, `pg_workbench`, `pg_tracer`, `pg_access_upgrade` and `seed_rerun` each passed 1/1. `cargo xtask conformance`: both backends passed, normalized transcripts identical.
  - Native browser run: fresh `dx bundle` to `/tmp/ideapot-s04-review-dist`, test-kit server copied beside the bundle as `test-server`, fresh database `ideapot_s04_review`, budget 1500. Full Playwright suite: 10 passed (6 specs). `sharing.spec.ts --repeat-each=2`: 2 passed.
- The matrix audit found two rows without a test proving their stated behavior. Coverage was added without changing any existing expectation, and both additions pass:
  - "수신자 제외": `e2e/sharing.spec.ts` now picks both `tracer_observer` and `tracer_consultant` for the blocked summary. After "Remove tracer_observer from recipients", it asserts that the consultant stays selected, that "All recipients can access every input of the selected content." appears, and that Share has `aria-disabled="false"`. Zero share requests were still sent.
  - "판정 중 변경": `application/tests/sharing.rs::selected_material_publication_retry_and_stop_apply_to_new_reads` now commits a real membership admission between preview and share. It asserts that the untampered preview tokens yield `Conflict` and that no event is added.
  - Results: `cargo test -p ideapot-application --features test-kit --test sharing`: 2 passed. `sharing --repeat-each=2`: 2 passed.


### Review repair: live summary material picker

- `Topic` now shares a revision signal between `TopicWorkbench` and `SharingWorkspace`. Every successful workbench read advances it (including form commits, explicit reloads, and perspective-detail refreshes), and the existing picker resource subscribes to it. No server function was added.
- Extended the sharing browser regression to register a private material on the mounted page and observe the new attachment option, then register a topic material from another member and observe it after **Reload workbench** without a page reload. Both options remain unchecked, and the private material is included in recipient non-disclosure assertions.
- Targeted verification only: `CARGO_TARGET_DIR=/mnt/build/cargo cargo test -p ideapot-web workbench::tests` — **3 passed**. After rebuilding the native browser assets/test-kit server, `npx --prefix e2e playwright test --config=e2e/playwright.config.ts sharing.spec.ts` with the isolated picker database and `PLAYWRIGHT_BASE_URL=http://127.0.0.1:8082` — **1 passed (12.9 seconds)**. Full verification remains with the integrating agent.

## Plan Change Log

## Review Triage Log

### 2026-10-20 — Review pass
- verdicts: 2 findings — high 0, medium 1, low 1, false 0, maybe-false 0
- findings:
  - `[medium]` `[patch]` Quick: the "Attach material" picker in `crates/web/src/sharing.rs:486-488` read the topic workbench once, when `SharingWorkspace` mounted, and never re-read it. A material registered on the page, or shared to the user while the page was open, could not be attached to a summary without a full reload. Verified: the `use_resource` closure had no reactive dependency, and `TopicWorkbench` restarted only its own resource. Fix applied by the implementer: `Topic` holds a `workbench_revision` signal. `TopicWorkbench` advances it after every successful read, using `peek()` inside the resource future, and the picker resource subscribes to it. No server function was added. The sharing e2e now registers a material on the mounted page and sees it, and sees another member's material after "Reload workbench".
  - `[low]` `[reject]` Quick: the final re-check in `SharingService::received` (`crates/application/src/services/sharing.rs:583-595`) re-authorizes each shared item but not its input titles. If a recipient's direct share of a material is stopped during an in-flight read, a summary authored by that material's owner stays authorized under the owner exception. It is then returned with the material title the recipient could read when the read began. Real, but it needs a concurrent input-share stop during a single read, and the recipient was authorized at read start. The fix would add material-ID plumbing through `SharingContentWire` assembly plus a refilter branch, so it was rejected under the low-severity rule.

## Design Notes

**이벤트(stream과 소유 모듈):**

```text
sharing (share stream = share_id, 사안 색인에 넣음)
  ItemShared { schema_version: 1, share_id, topic_id, sharer, recipients (정렬·중복 없음, 1명 이상), item }
  ShareStopped { schema_version: 1, share_id, topic_id, stopped_by }
  SharedItem = Material { material_id }
             | Insight { session_id, insight_id, body: ContentRef }
             | Turn { session_id, question: ContentRef, answer: ContentRef }
             | Summary { session_id, summary_id, output: ContentRef, inputs: Vec<DerivativeInput> }
  DerivativeInput = Turn { answer: ContentRef } | Material { material_id, version }
ai_session (세션 stream)
  InsightRecorded { session_id, owner_id, insight_id, body: ContentRef }
  SummaryComposed { session_id, owner_id, summary_id, turns: Vec<ContentRef>(answer), materials: Vec<MaterialCitation>, output: ContentRef }
```

`ItemShared`의 ref와 `inputs`는 handler가 서버의 세션 stream에서 복사한다(요약 입력은 바뀌지 않는다). 그래서 수신자 읽기는 작업면 snapshot 하나와 본문 읽기만으로 끝난다. 공유 권한은 다음과 같다.
- 자료 공유는 그 자료의 등록자만, `Registrant` 자료에만 할 수 있다.
- 세션 항목 공유는 세션 소유자만 할 수 있다.
- 중단은 공유자만 한다. 이미 중단된 공유를 다시 중단하면 domain 오류다.

**판정 규칙(domain 순수 함수, `AccessService`만 호출):**

```text
material_visible(P, m) = member(P) ∧ (m.audience = TopicMembers ∨ P = m.registrant
                         ∨ (member(m.registrant) ∧ P ∈ 활성 공유(item=m)의 recipients))
shared_visible(P, s)   = member(P) ∧ member(s.sharer) ∧ s 활성 ∧ (P = s.sharer ∨ P ∈ s.recipients)
                         ∧ ∀ i ∈ inputs(s.item): owner(i) = s.sharer ∨ material_visible(P, i)
```

- Turn 입력의 owner는 세션 소유자, 곧 공유자다. 그래서 소유자 공유 예외(D39)로 통과한다. 지금 `private-question-v2` 답의 입력은 모두 소유자의 것이거나 사안 기록이므로, turn의 lineage는 재귀로 따라가지 않는다. 나중에 제한된 입력을 넣는 조립이 생기면 재귀가 필요하다.
- 미리보기와 `handle_share_items`는 후보 수신자 R마다, recipients가 {R}인 가상 공유로 `shared_visible`을 계산한다. 하나라도 거부되면 미리보기는 차단 상태가 되고, 명령은 `Denied`이며 commit하지 않는다.
- 공유자 자신이 입력을 읽을 수 없게 된 요약은 고를 수 없다. 세션 목록에는 "This summary is unavailable because you can no longer access one of its inputs."로만 보인다.
- 공유 batch의 expected version은 다음 stream들이다. 판정과 commit 사이에 하나라도 바뀌면 `Conflict`다.
  - 사안 stream
  - 새 share stream(0)
  - 항목 stream(세션 또는 자료)
  - 입력 자료 stream과, 그 자료를 공유한 활성 share stream
- 중단 batch의 expected version은 사안 stream과 그 share stream이다.
- 받은 공유 읽기(`TopicWorkbenchService::read`)의 순서는 snapshot → 판정 → 허용된 ref의 본문 읽기 → 새 snapshot으로 재판정이다. 두 번 모두 허용된 항목만 반환한다. 사안 version만 비교하면 공유 중단을 놓친다.

**요약 조립 `share-summary-v1`(상수 `SHARE_SUMMARY_ASSEMBLY_VERSION`):**
- 입력과 예산:
  - 고정부는 제목, 현재 목적, 요약 지시, 고른 문답(질문·답 라벨), 붙인 자료(제목·본문)다. 고정부는 예산에 세지 않는다(질문과 같은 자리).
  - 예산은 `perspectives()`의 관점 기록에만 first-fit으로 쓴다. 빠진 기록은 v2처럼 application이 `partial_perspective`에 덮어쓴다.
  - 고르지 않은 문답은 prompt에 들어가지 않는다.
- 출력은 기존 `ModelAnswer` schema 그대로다(OpenAI adapter schema 변경 없음).
- `EvidenceUsed`:
  - purpose는 `"share-summary"`, 수신자는 세션 소유자다.
  - `used_content`는 고른 질문·답 ref, 자료의 제목·본문 ref, 넣은 관점 ref다.
  - `used_event_ids`는 넣은 관점의 이벤트 ID다.
- 요약 하나가 `QuestionBudgetDebited`로 한도 1을 쓰고, 한도에 닿으면 `QuestionBudgetExhausted`를 낸다.
- 붙인 자료는 소유자 기준 `material_visible`과 `permits`를 통과해야 한다. 통과하지 못하면 모델 호출도 commit도 없이 `NotFound`다.

**UI(영어, 토픽 페이지에 nonmodal S-04 영역 하나):**

```text
S-03  "Private insights": textarea "Insight" + "Save insight"; 목록 "Insight N" + checkbox "Select insight N for sharing"
      각 turn: checkbox "Select Q&A N for sharing"
      "Summaries for sharing": checkbox "Include Q&A N", "Attach material: <title>", 버튼 "Generate summary"
        → "AI summary N"(Evidence/Hypotheses/Unknowns, PartialPerspectiveNotice, "Inputs used") + "Select summary N for sharing"
      "Review sharing"(선택 없음이면 aria-disabled, 이유 "Select at least one item to share.")
S-04  section data-component="sharing-preview", h2 "Review before sharing"
      h3 "Selected content": "Insight · by <handle>" / "AI summary · derived" / "Q&A · original" / "Material" + 본문
      "Not shared: N private Q&A turns, M insights and K summaries you did not select."(0인 종류는 생략)
      data-component="permission-panel" h3 "Recipients, scope and permission":
            fieldset "Recipients"(공유자를 뺀 구성원, 미리 선택 없음), Scope "This topic", Permission "Read"
      허용: "All recipients can access every input of the selected content."
      차단: data-component="feedback-message" role="status" "✕ Sharing blocked — a recipient cannot access an input"(✕ aria-hidden)
            "<handle> cannot access “<input title>”, an input of AI summary N. Widening a derived item requires a share from every input owner."
            버튼 "Remove <handle> from recipients"
      "If you stop sharing later, new reads use the current permissions. Content already read is not recalled."
      버튼 "Share"(차단이거나 수신자가 없으면 aria-disabled + aria-describedby 이유) / "Back to edit" / "Cancel"
      Escape = Cancel(선택 유지, 여는 버튼으로 focus 복귀); 성공하면 "Shared."(role="status")
"Your shares"(S-03 옆, 세션 유무와 무관하게 보임): "<kind>: <발췌> — shared with <handles>" + "Stop sharing"
      → "Stop sharing with <handles>? New reads use the current permissions. Content already read is not recalled."
        "Confirm stop sharing" / "Keep sharing" → "Sharing stopped."
S-02  자기 "Only me" 자료에 "Share"(그 자료로 S-04를 연다)
      공유받은 자료의 audience "Shared with you by <handle>"; 등록자 쪽 "Only me · shared with <handles>"
      "Shared with you" 영역: "<Kind> shared by <handle>" + 본문(요약은 섹션과 PartialPerspectiveNotice)
      비면 "Nothing has been shared with you in this topic."
```

오류 문구는 기존 mapping을 따르고 입력은 유지한다.
- `Denied`: "Not shared: a recipient cannot access every input. Review the preview again."
- `Conflict`: "Sharing changed since the preview; review again."

## Verification

**Commands:** (모두 `. "$HOME/.cargo/env"` 뒤에 `CARGO_TARGET_DIR=/mnt/build/cargo`로 실행한다)
- `cargo test --workspace` -- expected: 통과(PG 테스트는 ignored)
- `cargo clippy --workspace -- -D warnings && cargo fmt --check && cargo xtask check-license-headers && cargo xtask verify` -- expected: 통과
- `DATABASE_URL=postgres://ideapot:ideapot@127.0.0.1:5432/ideapot cargo test -p ideapot-adapters --features pg --test pg_sharing --test pg_ai_session --test pg_workbench --test pg_tracer --test pg_access_upgrade -- --ignored`, 같은 `DATABASE_URL`로 `cargo test -p ideapot-cli --test seed_rerun -- --ignored` -- expected: 통과
- `DATABASE_URL=postgres://ideapot:ideapot@127.0.0.1:5432/ideapot cargo xtask conformance` -- expected: 두 backend 통과, transcript 동일
- native e2e -- expected: 여섯 spec 모두 통과, `sharing`은 `--repeat-each=2`로도 통과
  1. `dx bundle --platform web --package ideapot-server --features web --out-dir <dist>`, `cargo build -p ideapot-server --features test-kit`, `cargo build -p ideapot-cli`
  2. 새 임시 DB를 CLI로 `migrate`한다.
  3. `<dist>`에서 test-kit 서버를 띄운다: `DATABASE_URL`·`PG*`·`CURSOR_KEY`·`IDEAPOT_QUESTION_LIMIT=10`·`IDEAPOT_CONTEXT_INPUT_BUDGET=1500`·`OPENAI_MODEL=gpt-6-luna`·`AI_TEST_SCENARIO=fixed-answer`
  4. 같은 DB·`CURSOR_KEY`·예산과 세 TRACER 비밀번호로 `PLAYWRIGHT_BASE_URL=http://127.0.0.1:8080 IDEAPOT_CLI=/mnt/build/cargo/debug/ideapot-cli npx --prefix e2e playwright test --config=e2e/playwright.config.ts`

**Manual checks (if no CLI):**
- Docker가 없으면 compose e2e profile은 실행하지 않았다고 보고한다.

## Auto Run Result

**Summary:** S-04 selective sharing now runs on a ledger-backed `sharing` module with a domain-owned access policy.
- **S-03 private session:** the owner can save private insights and generate an AI summary (`share-summary-v1`). A summary uses only the checked Q&A turns and attached readable materials. It consumes one question from the session limit and records its lineage and missing perspectives.
- **Selection and preview:** the owner selects insights, Q&A turns or summaries for sharing. Registrants can share their own "Only me" materials from S-02.
  - One nonmodal S-04 preview shows the exact selected content, counts of unselected private items, and the recipients (current topic members, none preselected). It also shows "This topic", "Read" and the boundary text about stopping a share.
  - The derivative check is an intersection rule: every recipient must be able to read every input the sharer does not own. Otherwise the preview is blocked with `aria-disabled` Share, the reason and a "Remove <handle> from recipients" action, and the command is `Denied`.
  - Preview tokens are opaque SHA-256 commitments. Any change between preview and share yields `Conflict`.
- **Recipients:** they read items in a new S-02 "Shared with you" region and see granted materials in Materials. Every read re-judges membership, active shares and input visibility, and re-checks before returning.
- **Stopping a share:** "Your shares" lists active shares, and "Stop sharing" commits after confirmation. A summary whose input the owner can no longer read becomes unavailable to the owner too.

**Files changed:**
- `crates/domain/src/{sharing.rs,access.rs,ai_session.rs,lib.rs}`: `ItemShared`/`ShareStopped` with share and stop decisions; `material_visible`, `shared_visible` and `derivative_inputs_visible`; `InsightRecorded`/`SummaryComposed` with their decisions; explicit arms at the exhaustive match sites (`artifact`, `comment`, `constitution`, `substrate`).
- `crates/domain/tests/{sharing.rs,sharing_golden.rs,ai_session_golden.rs,round_opened_golden.rs}`, `tests/golden/{sharing_item_shared,sharing_share_stopped,ai_insight_recorded,ai_summary_composed}.canonical.hex`: policy tests and canonical goldens for the four new events.
- `crates/application/src/services/sharing.rs`: `SharingService` (preview, received, own shares), `handle_share_items`, `handle_stop_sharing`.
- `crates/application/src/services/{access.rs,ai_session.rs,context_assembler.rs,workbench.rs}`, `ports/ai_session.rs`, `lib.rs`: grant-aware evidence decisions; `record_insight`; `compose_summary` with `SHARE_SUMMARY_ASSEMBLY_VERSION`; share-aware material visibility and audience labels with a return-time re-check; session view insights and summaries.
- `crates/application/src/{projections/*,services/anchoring.rs,services/round_opening.rs,testkit/commit_memory.rs}`: new-event arms; the memory snapshot includes share streams.
- `crates/application/tests/{sharing.rs,ai_session.rs,workbench.rs}`: publication, retry, stop, derivative intersection, source-stop recalculation, membership removal, real-change `Conflict`, summary composition.
- `crates/adapters/src/{event_wire.rs,pg/ledger.rs,pg/topic_store.rs}`, `Cargo.toml`, `tests/pg_sharing.rs`: event names and reconstruction, commit-time and catch-up share-stream indexing, insight/summary fold in `session_content`, and a PG rebuild test. No migration.
- `crates/wire/src/{sharing.rs,lib.rs,workbench.rs}`: sharing DTOs, `AiSessionTurnWire.turn_id`, insight and summary wires, `MaterialWire.can_share`.
- `crates/web/src/{sharing.rs,routes.rs,workbench.rs,lib.rs}`: sharing server functions, the S-03 insight/summary/selection UI, the S-04 preview, "Your shares", "Shared with you", material "Share", and the workbench revision signal for the picker.
- `crates/server/tests/{sharing_access.rs,topic_detail_access.rs}`: no-leak serialization, idempotent retry, forged-share `Denied`, stop-during-read races, removed-member equivalence.
- `e2e/sharing.spec.ts`, `e2e/playwright.config.ts`, `docker-compose.yml`, `.env.example`, `README.md`: the three-account acceptance flow, its registration, `TRACER_CONSULTANT_PASSWORD`, and the "Selective sharing" docs.

**Review findings:** one quick-lens pass found 2 findings.
- 1 patch (`medium`): the summary material picker never refreshed. It now follows a workbench revision signal.
- 0 deferred.
- 1 rejected (`low`): a stop during an in-flight `received` read can return a now-revoked material title inside an owner-authored summary's input list. It needs a concurrent stop within one read, the recipient was authorized at read start, and the fix adds ID plumbing and a refilter branch.

**Follow-up review recommendation:** `false`. Patched entries in this first pass: high 0, medium 1, low 0.

**Verification (final tree, main session):**
- `cargo test --workspace`: 460 passed, 0 failed, 23 ignored.
- clippy `-D warnings`, `fmt --check`, license headers (`PASS`) and `xtask verify` (`ALL GUARDS PASSED`) all passed.
- PostgreSQL (`pg_sharing`, `pg_ai_session`, `pg_workbench`, `pg_tracer`, `pg_access_upgrade`): 5/5 passed. `seed_rerun` passed. `cargo xtask conformance`: both backends passed with identical transcripts.
- Native e2e (fresh `dx bundle`, test-kit server, fresh database, budget 1500): 10/10 passed across 6 specs. `sharing --repeat-each=2`: 2/2 passed.
- Matrix audit: every I/O matrix row has a passing covering test. Two rows needed added coverage, recorded in Implementation Notes.

**Residual risks:**
- The compose e2e profile was not run (no Docker here). No real OpenAI call was exercised; the summary path reuses the existing `ModelAnswer` schema.
- Preview tokens commit to every stream in the topic snapshot. Any unrelated workbench write between preview and Share yields `Conflict` and asks for a new review. This is safe but adds friction.
- `DerivativeInput::Material.version` takes `MaterialCitation.version`, which is the material stream version. `derivative_inputs_visible` compares it with `material.body.version`. Both are 1 today because materials are single-event, immutable streams with v1 bodies. A future material revision event would make them diverge and hide summaries.
- The rejected low finding above.
- Commits were made on the existing `feat/1.6` branch, which the step-1 check accepted for epic 1. No push.

## Code Review

### 2026-10-20 — Independent four-lens review

**Code review complete.** 0 `decision-needed`, 12 `patch`, 0 `defer`, 0 rejected.

Scope: baseline `cd8c40e945a086fd031a9d776e322a4499e2014f` through the working tree; 54 files, 6,174 additions and 87 deletions. Full plan-context review. All four lenses returned substantive results; the blind hunter returned eight supported findings rather than inventing findings to meet its requested floor of ten. No build, test, or browser execution was performed in this review; findings below are source-verified defects or explicitly identified regression gaps, not newly reproduced runtime failures.

#### Resolved decision

- User decision (2026-10-20, option 1): expand the material-sharing preview to include original location, source revision and authored timestamp. Preserve existing recipient material-access semantics. Reclassified finding 2 as a patch below. The user subsequently approved applying all 12 patches; implementation and verification are complete.

#### Patch findings

- [x] [Review][Patch] Include all disclosed material metadata in the sharing preview [crates/application/src/services/sharing.rs:319-324]
  - **medium; blind-hunter, finding 2.** `SharingService::content` previews material title/body only, but the grant also unlocks original location, source revision and authored timestamp through `TopicWorkbenchService::material_metadata` (`crates/application/src/services/workbench.rs:342-350`). A confidential source URL can become readable without appearing in the exact-content preview. Per the user's option 1 decision, extend the preview DTO and rendering to show those fields; preserve existing recipient access semantics.

- [x] [Review][Patch] Bind the completed preview to its exact selection and recipients [crates/web/src/sharing.rs:611-615]
  - **medium; blind-hunter finding 1 + edge-case-hunter finding 9.** Each finding independently verifies the same stale-preview disclosure defect. The handler combines old rendered preview tokens with live selections/recipients; Dioxus 0.7.9 `use_resource` retains its previous value while pending. The server hashes only stream/version maps (`crates/application/src/services/sharing.rs:79-101,692-714`), so adding another insight from the same unchanged session does not invalidate the tokens. Content not displayed in the completed preview can be published. Bind tokens to the disclosure request and prevent submission while the current request differs from the completed preview.
- [x] [Review][Patch] Reauthorize summary input titles at the final received-share check [crates/application/src/services/sharing.rs:583-595]
  - **medium; blind-hunter, finding 3.** Input titles are copied under the first snapshot at lines 352-360. The final pass checks only the enclosing share. The domain owner exception (`crates/domain/src/access.rs:158-160`) leaves an owner-authored summary accessible after its recipient's separate input-material grant is stopped, so a concurrent stop can leave the now-denied title in the response. This is the previously rejected race, now retained because AD-8 explicitly covers return-time metadata authorization; initial authorization does not satisfy that contract.
- [x] [Review][Patch] Refresh material audience labels after sharing and stopping [crates/web/src/sharing.rs:619-620]
  - **medium; blind-hunter, finding 4.** Both success paths restart only `own` (also lines 660-661). Neither refreshes the independent workbench resource. The sender can continue seeing `Only me` after a successful grant, or a removed recipient after stopping. Refresh the authoritative workbench view on these successful mutations.
- [x] [Review][Patch] Refresh received and own shares on explicit workbench reload [crates/web/src/sharing.rs:682-683]
  - **medium; blind-hunter, finding 5.** `ReceivedShares` has no reactive revision dependency; `own` at line 486 has the same omission. `Reload workbench` restarts only the parent resource (`crates/web/src/workbench.rs:189`), whose successful read advances `workbench_revision`, but only the material picker subscribes to that signal. Newly shared content stays absent and stopped content stays displayed despite the explicit refresh.
- [x] [Review][Patch] Preserve insight edits made during a pending save [crates/web/src/sharing.rs:512-521]
  - **medium; blind-hunter, finding 6.** The textarea remains editable, while success unconditionally clears its current signal even though only the captured earlier body was saved. Disable editing during submission or clear only an unchanged submitted draft.
- [x] [Review][Patch] Respect the paused-session guard for summary generation [crates/web/src/sharing.rs:544-548]
  - **medium; blind-hunter, finding 7.** The button considers remaining allowance but not `exhausted && !resumed`; after a limit increase it enables an operation that `compose_summary` necessarily rejects (`crates/application/src/services/ai_session.rs:763-766`). Apply the existing private-question paused-session condition to the button and handler.
- [x] [Review][Patch] Count newly revoked evidence in the core summary warning [crates/application/src/services/workbench.rs:505-516]
  - **medium; blind-hunter, finding 8.** Final reauthorization removes citations and increases claim-level inaccessible counts, but leaves the distinct `denied` set unchanged. `summarize(&view, denied.len())` therefore omits or undercounts its inaccessible-evidence warning when a share stops during the read. Include the newly denied material IDs before building the summary.
- [x] [Review][Patch] Verify selected attachment text at the model boundary [crates/application/tests/ai_session.rs:428-446]
  - **medium regression gap; verification-gap, finding 10.** The selected-turn test supplies no materials; integration models do not assert attached text. Assert that selected material title/body reach `ModelPort` and unselected material text does not. Existing lineage and sharing assertions would not detect omitted attachment prompt text.
- [x] [Review][Patch] Verify rejection of an existing inaccessible summary attachment [crates/application/tests/ai_session.rs:472-507]
  - **medium regression gap; verification-gap, finding 11.** The negative test uses an unknown ID and exits before the authorization branch. Supply another member's existing unshared material and assert `NotFound`, no protected-body read, no model call and no budget/summary commit. This records a missing regression boundary, not evidence that the current implementation permits that input.
- [x] [Review][Patch] Verify grant revocation during summary assembly before inference [crates/application/src/services/ai_session.rs:878-893]
  - **medium regression gap; verification-gap, finding 12.** Existing controlled revocation races exercise received-share reads, not summary generation. Pause a selected input body read, stop its grant, resume, and assert zero inference calls and no summary commit. A post-inference rejection alone cannot undo transmission to the provider.
- [x] [Review][Patch] Verify original-Q&A publication delivers only the selected turn [crates/application/src/services/sharing.rs:238-251]
  - **medium regression gap; verification-gap, finding 13.** No application/server sharing test selects a `Turn`; browser Q&A selection is for summary input, not direct publication. Select a non-first turn from distinct private exchanges and assert exact preview/recipient content plus absence of the other exchange and private session identifiers.

#### Intent alignment

The intent-alignment lens established no additional defect. The implementation follows the documented D39 owner exception and this story's S-03/S-04 scope, not unconditional recipient access to every owned input or a universal recursive derivative policy. Whole-item selection, standalone handwritten insights, and topic-perspective context in summaries are explicit plan decisions.

#### Rejected

None. Each of the 13 normalized findings retains its verdict and evidence above; findings 1 and 9 were grouped only after independent verification because they describe the same stale-preview defect.

#### Applied patches and verification — 2026-10-20

All 12 approved patches are implemented. References above retain the reviewed pre-fix locations. The plan status remains `built`; no ticket status or commit was created.

- `SharingContentWire.material_metadata` carries original location, source revision and authored timestamp. Material preview and recipient rendering use the same authorized values.
- Preview commitments now include topic, selections and recipients as well as authorization versions. UI responses retain their request, and submission is disabled/guarded while pending or mismatched.
- Final received-share authorization refilters input titles without exposing material identifiers. Workbench revocation updates the distinct denied-evidence set before building its core summary.
- One event-driven workbench revision refreshes materials, the attachment picker, own shares and received shares after successful mutations or explicit reload, without a resource-completion refresh loop.
- Pending insight saves disable draft editing. Paused-session conditions guard summary generation.
- Added/expanded application, server and browser regressions for all recorded privacy boundaries and stale-preview interactions. README documents the changed behavior.

Observed verification:

1. **Failing-before evidence:** the expanded sharing browser scenario against the unchanged baseline bundle failed at the absent material metadata preview. The new `revoked_evidence_during_read_updates_distinct_core_summary_limit` regression failed before the workbench filter fix, at the missing distinct inaccessible-evidence summary warning.
2. `cargo test --workspace`: **464 passed, 0 failed, 23 ignored**, across 104 result summaries. This includes all new summary-boundary tests, sharing/server assertions and the now-passing workbench regression.
3. `cargo clippy --workspace -- -D warnings`, `cargo fmt --check`, `cargo xtask check-license-headers`, `cargo xtask verify`: **passed**; license check `PASS`, architectural verification `ALL GUARDS PASSED`. Positive-control caught panics are expected.
4. PostgreSQL explicit suites (`pg_sharing`, `pg_ai_session`, `pg_workbench`, `pg_tracer`, `pg_access_upgrade`): **5/5 passed**. CLI `seed_rerun`: **1/1 passed**. `cargo xtask conformance`: both backends passed with identical normalized transcripts.
5. Rebuilt native web/server bundle, test-kit server and CLI. Dioxus CLI 0.7.10 reports its existing mismatch with library 0.7.9 but completed both bundles successfully.
6. Native Playwright on `127.0.0.1:8083`, isolated CLI-migrated database, deterministic test-kit model and input budget 1500: full suite **10/10 passed** across six specs (54.6s). Expanded `sharing.spec.ts --repeat-each=2`: **2/2 passed** (27.4s). It exercises displayed metadata, delayed-preview selection/recipient races with zero commits, pending insight protection, audience updates and received-share reloads.
7. Standalone browser smoke exhausted a session, raised its allowance to 12 through the real admin CLI, observed two remaining questions with summary generation disabled, then explicitly resumed and observed generation enabled. Screenshot inspected at `/tmp/ideapot-patch-runtime-lla27jms/paused-summary.png`. The first smoke attempt used a topic excluded by later test-fixture processing approvals; a fresh isolated fixture with current approval resolved that setup failure.

Runtime limits and cleanup: managed browser/service tools failed daemon-broker startup, so verification used standalone Playwright and an explicitly managed native process. No production provider or Docker Compose execution was performed. The native server was stopped, the worker-created database dropped, and temporary credential, fixture and smoke-script files removed. No credentials are recorded here.
