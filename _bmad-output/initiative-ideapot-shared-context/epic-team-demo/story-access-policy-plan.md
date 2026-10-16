---
title: '권한 판정과 비공개 기본: 사안 구성원 범위와 무누설 접근 불가'
type: 'feature'
ticket: '3'
created: '2026-10-15'
status: 'built'
baseline_revision: '51584390a316aa87b00d4fe8cc9a27438598f554'
route: 'full'
route_source: 'auto'
risk: 'high'
review: 'quick'
review_source: 'pinned'
lenses_ran: [quick]
review_loop_iteration: 0
context:
  - '{project-root}/CONVENTIONS.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/architecture-ideapot-shared-context/architecture-ideapot-shared-context.md'
---

<frozen-after-approval reason="human-owned intent — do not modify unless human renegotiates">

## Intent

**Problem:** 권한은 지금 소유자 비교(`owner_id = principal`)로만 정해지고, 이 비교가 pg 조회·SSE 범위·AI handler·web 서버 함수에 따로따로 들어 있다. 사안 구성원이라는 개념이 없고 AD-8의 단일 판정 지점도 없다. 그래서 이후 스토리(5 자료, 6 조립, 7 공유, 8 SSE)가 기댈 판정 지점이 없다.

**Approach:** `domain`에 순수 정책 함수를, `application`에 `AccessService`를 하나씩 둔다. 사안 구성원(공개 범위)과 관련 구성원(참여 범위이며 권한이 아님)은 topic stream의 ledger 사실로 계산한다. 지금 있는 모든 사안·세션 조회, SSE 사안 범위, AI 세션 명령과 맥락 조립이 반환·전송·저장 직전에 이 판정을 거친다. `e2e/access-boundary.spec.ts`로 검증한다.

## Boundaries & Constraints

**Always:**
- 판정은 `domain` 정책 함수 하나와 `AccessService` 하나에서만 한다. adapter·handler·서버 함수에 소유자나 구성원을 비교하는 로직을 남기지 않는다. projection 행은 후보일 뿐이며, 하나씩 정책 함수로 판정한다.
- 판정에 쓰는 사실과 권한 판정 ledger 위치는 한 읽기 snapshot에서 얻는다. 판정 근거가 되는 projection은 commit 트랜잭션 안에서 갱신된다. AI 질문 commit batch는 판정 때 본 topic stream version을 기대 version으로 담는다. 그사이 구성원이 바뀌면 답 저장도 한도 차감도 하지 않는다.
- 비공개 기본: 사안을 열면 연 사람만 구성원이다. AI 세션과 그 질문·답·근거 사용 기록은 세션 소유자가 현재 구성원일 때만 그 소유자에게 보인다. 구성원이 아니게 되면 세션은 남지만 보이지 않는다.
- 관련성은 권한이 아니다. 관련 구성원으로 지정됐는지는 열람 판정 결과를 바꾸지 않으며, 구성원만 관련 구성원으로 지정할 수 있다.
- 무누설: 존재하지 않는 사안·세션과 권한 없는 사안·세션의 응답은 서버 함수 오류, 화면 문구, 접근성 트리, 페이지 제목에서 같다. 거부된 후보는 ID·제목·개수까지 지운다. 접근 불가 화면은 일반 안내와 권한 요청 경로만 보이며 빈 상태와 구별된다.
- 접근할 수 없는 근거는 제목·소유자·링크 없이 개수로만 보인다. 그 개수와 이유는 `EvidenceUsed`에 남긴다. 다른 사람의 비공개 세션은 근거 후보에 넣지 않는다. 그래야 존재와 소비량이 개수로 새지 않는다.
- 이벤트·명령 이름은 Naming Lexicon을 따르고 금지 동사를 쓰지 않는다. 구성원 변경은 명령 → handler → `decide` → `CommitPort::commit` 경로로만 일어난다. 요청 주체는 서버 세션에서만 얻는다.

**Never:** 공유·철회·S-04(entry 7), 자료·주장과 S-02 관련 구성원 화면(5), 전체 `ContextAssembler`와 "일부 관점이 빠짐"(6), SSE 수신자별 판정과 재확인 신호(8), S-12 권한 화면은 하지 않는다. 레거시 artifact·comment·`/session/:id` 경로, `crates/positive-controls/*`, 마이그레이션 `0001`–`0009`, 1.1·1.2 이벤트 바이트와 golden은 바꾸지 않는다. 클라이언트가 보낸 사용자 ID·구성원 목록은 믿지 않는다. 제품 오너나 사안을 연 사람을 자동 관리자로 두지 않는다.

**Decisions (사용자, 2026-10-15):** (1) 근거는 판정 경로까지만 만든다. `AccessService`가 근거 후보를 거르고 개수를 낸다. 조립기는 그 값과 이유를 `EvidenceUsed`에 남기며, S-03 답은 N>0일 때 개수만 보인다. 1.3의 실제 근거는 사안 제목·목적과 소유자 자신의 대화뿐이다. 그래서 N>0은 정책·application 테스트로 증명하고, 브라우저 N>0 확인은 제한된 근거가 처음 생기는 entry 5·7에서 한다. (2) 구성원 관리는 관리자 CLI(`admin topic-member admit|remove|relate`)와 seed fixture schema v3로만 한다. 화면은 없고 OQ-1은 정하지 않는다. (3) 관련 구성원은 ledger 사실과 CLI·seed까지만 다룬다. 지정에는 참여 이유(`ContentRef`)가 붙는다. 화면 표시는 entry 5(S-02), 참여 사용은 entry 10(S-08)이 맡는다. (4) 계획 크기(약 4,100 token)를 알고도 한 계획으로 유지한다(Keep).

## I/O & Edge-Case Matrix

| Scenario | Input / State | Expected Output / Behavior | Error Handling |
|----------|--------------|---------------------------|----------------|
| 새 사안 | 준호가 사안을 연다 | 준호만 구성원이고 다른 계정의 S-01에는 없다 | — |
| 구성원 열람 | 지민이 사안 A의 구성원 | A의 제목·목적은 보인다. 준호 세션의 존재·질문·답·한도는 보이지 않는다. 지민은 자기 세션을 따로 연다 | — |
| 비구성원 목록·직접 접근 | 지민이 사안 B의 구성원이 아님 | S-01·SSE 범위에 B가 없다. B의 URL과 서버 함수 응답은 없는 UUID와 같다 | 같은 `not found` |
| 관련 지정 없음 | 구성원이지만 관련 구성원이 아님 | 열람 결과가 관련 구성원과 같다 | — |
| 비구성원을 관련 지정 | 구성원이 아닌 계정 | 거부한다 | commit 없음 |
| 구성원 제거 | 지민을 A에서 뺀다 | A의 목록·상세·지민 자기 세션·질문이 모두 접근 불가 응답이 된다. 다시 넣으면 자기 세션이 돌아온다 | — |
| 판정 뒤 제거 | 모델 호출 중 제거 | 답 저장·차감 없음 | `Conflict` 뒤 접근 불가 |
| 접근 불가 근거 | 조립 후보 중 수신자가 볼 수 없는 것 | 후보에서 빼고 `EvidenceUsed`에 개수·이유를 남긴다. 답에는 개수만 보인다 | — |

</frozen-after-approval>

## Code Map

- `crates/domain/src/topic.rs:24-64`, `lib.rs:109-150` -- `TopicOpened`(owner·title·purpose)뿐이다. 구성원 사실이 없다. 여기에 구성원 입장·제거·관련 지정 이벤트를 넣고 topic fold를 추가한다. 새 `access` 모듈에 정책 함수를 둔다. `domain`은 `kernel`에만 의존한다.
- `crates/adapters/src/event_wire.rs:32-59`, `pg/ledger.rs:955-1003`, `crates/domain/tests/*_golden.rs`, `crates/application/src/{projections,services/anchoring,services/round_opening}.rs` -- 닫힌 `DomainEvent`를 exhaustive match하는 곳이다. 새 golden `.canonical.hex`를 `crates/domain/tests/golden/`에 추가한다.
- `crates/application/src/ports/topic.rs:32-36` `TopicListPort::list_owned`, `ports/ai_session.rs:62-89` `owned_session`·`session_for_topic`·`owned_topic`, `ports/topic.rs:59-64` `CommitBatch.expected_versions` -- 소유자 전용 port다. 이것을 판정 사실(구성원·관련·topic version·판정 위치를 한 snapshot에서)을 읽는 port와 판정 뒤 본문 읽기로 바꾼다. 다중 stream 기대 version은 이미 있다.
- `crates/application/src/services/ai_session.rs:123-151,217-315,385-414,455-478` -- open·ask·resume의 소유자 확인과 `EvidenceUsed.authorization_position`이 있다. `AccessService`로 옮긴다. idempotent 반환이 읽기보다 먼저 오는 순서와 1.2 in-flight guard는 유지한다.
- `crates/application/src/services/context_assembler.rs:18-56` -- `excluded_count: 0`, `"none"`이 하드코딩돼 있다. `AccessService`가 거른 결과로 바꾼다.
- `crates/application/src/services/topic_opening.rs:47-88` -- 사안을 연 사람이 첫 구성원이다(`TopicOpened` fold).
- `crates/application/src/testkit/{commit_memory,fakes}.rs`, `tests/ai_session.rs:25-79` -- 메모리 fake와 소유자 필터 `ReadFixture`. 구성원 사실 fake로 바꾼다.
- `crates/adapters/src/pg/topic_store.rs:408-542,560-581,630-723` -- `owned_session`·`session_for_topic`·`owned_topic`·`list_owned`의 owner SQL 필터, catch-up, `MAX(events.sequence_number)` 판정 위치. 구성원 projection을 commit 트랜잭션과 catch-up 안에서 갱신한다. 본문은 판정 뒤에만 가져온다.
- `crates/adapters/src/pg/topic_authorization.rs:27-44`, `crates/server/src/main.rs:104` -- SSE 범위가 `topic_list_projection.owner_id`로 정해진다. `AccessService`가 보이는 사안 ID로 바꾼다. `AllowAllAuthorizationFilter`는 테스트 전용이므로 그대로 둔다.
- `migrations/0007_tracer.sql:35-45`, `0009_ai_session.sql` -- 최신은 0009다. `0010_topic_access.sql`에 구성원·관련 projection을 두고 기존 owner로 backfill한다.
- `crates/web/src/routes.rs:110-210,355-417,1229-1239`, `app.rs:6-10`, `crates/wire/src/lib.rs:154-203` -- 서버 함수는 foreign과 missing에 모두 `not found`를 돌려준다. 접근 불가 화면 "Topic unavailable"과 고정 제목 "IdeaPot"이 있다. UI 문구는 영어다(1.1·1.2 관례). 권한 요청 안내 한 줄과 답의 `inaccessible_evidence_count`를 더한다.
- `crates/cli/src/main.rs:15-155,203-444`, `tests/seed_rerun.rs` -- 수작업 dispatch, 엄격한 seed v2(`accounts`·`topics`·`data_processing`), `stable_command_id`. seed와 admin 명령을 여기에 추가한다.
- `e2e/{playwright.config.ts:3-13,ai-session.spec.ts:26-137,tracer.spec.ts:107-152,fixtures/tracer.json}` -- `testMatch` 목록, 임시 fixture와 CLI seed, `signIn`, `ariaSnapshot`·`title()` 동등 비교. 지금 DOM 검사는 `innerText`만 본다.
- 변경 금지: `crates/positive-controls/*`, 레거시 artifact·comment 경로, `0001`–`0009`, 기존 golden.

## Tasks & Acceptance

**Execution:**
- [x] `migrations/0010_topic_access.sql` -- 구성원·관련 projection과 owner backfill -- 판정 사실 저장
- [x] `crates/domain/src/{topic,access,lib}.rs`, `crates/domain/tests/` -- 구성원 명령·이벤트·fold·`decide`, 정책 함수(사안·세션·근거 후보), canonical golden -- AD-3·AD-8
- [x] `crates/application/` -- 판정 사실 port, `AccessService`(보이는 사안, 사안·세션 판정, 근거 후보 거르기), 구성원 handler, ai_session·조립기 이관, testkit fake -- 단일 판정
- [x] `crates/adapters/` -- pg 판정 사실 읽기, projection 갱신, owner 필터 제거, SSE 범위 -- 영속화
- [x] `crates/wire/`, `crates/web/`, `crates/server/` -- 서버 함수 이관, 무누설 접근 불가 화면과 권한 요청 안내, 답의 접근 불가 근거 개수, composition -- UI
- [x] `crates/cli/` -- `admin topic-member admit|remove|relate`(`relate`는 `--reason` 본문을 ContentStore에 쓴다), seed fixture·결과 schema v3(사안별 `members`·`related[{handle,reason}]`, 결과에 구성원 ID), v2 거부, 재실행 동일성 유지 -- 시드 규약
- [x] `e2e/access-boundary.spec.ts`, `e2e/fixtures/`, `playwright.config.ts` -- 지민 기준 경계 검증, `testMatch` 등록, 기존 fixture 이전 -- verify
- [x] 테스트 -- I/O 매트릭스 정책·application·pg 경로 검증
- [x] `README.md` -- 구성원 명령과 e2e 실행

**Acceptance Criteria:**
- Given 준호 소유 사안 A(지민 구성원)·B(비공개)와 준호의 AI 답, when `e2e/access-boundary.spec.ts`를 실행하면, then 지민의 전체 HTML(`page.content()`)·접근성 트리·페이지 제목에 B의 제목·ID와 준호 세션의 질문·답·존재가 없다. B와 없는 UUID의 화면은 같고, 지민을 A에서 빼면 A도 같은 화면이 된다.
- Given 준호가 A에서 받은 AI 답, when ledger와 content store를 검사하면, then 그 답의 `EvidenceUsed`에 판정 snapshot의 ledger 위치와 `AccessService`가 낸 접근 불가 개수·이유가 있고, 이벤트에는 본문 없이 `ContentRef`만 있다.
- Given `ai-session`·`tracer` spec과 seed 재실행 테스트, when 새 fixture schema로 실행하면, then 1.1·1.2 동작이 그대로 통과한다.

## Implementation Notes
구현 기록: 단일 domain 정책과 application `AccessService`를 적용했다. topic membership ledger fold, 내부 거부 사유가 포함된 판정, principal별 후보 projection 조회, topic ID 단건 snapshot 조회, memory fake의 ledger fold, 관리자 CLI의 고유 command ID를 반영했다. `EvidenceUsed.authorization_position`은 topic 판정과 data-processing approval 위치 중 뒤의 ledger 위치를 기록한다. 정책·application 테스트는 relatedness 비권한, 비공개 evidence 제외, SSE scope, evidence 조립 제외, 모델 호출 도중 멤버십 version 충돌, 구성원 아닌 관리자 admit 성공 및 비구성원 relate의 무커밋을 검증한다. e2e 경계는 멤버 자신의 세션, 타인 세션 비노출, 제거 후 목록·상세 접근 불가, 재입장 후 자신의 세션 복귀까지 확인한다.

검증 결과: `cargo test --offline --workspace` 통과; `cargo clippy --offline --workspace -- -D warnings`, `cargo fmt --check`, `cargo xtask check-license-headers` 통과. PostgreSQL throwaway DB에서 `pg_ai_session`, `pg_tracer`, CLI `seed_rerun` 각 1개 통과. `cargo build --offline -p ideapot-server --features test-kit` 및 CLI build 통과. `dx bundle --platform web --package ideapot-server --features web` 성공(설치된 dx 0.7.10 / Dioxus 0.7.9 호환성 경고). test-kit 서버, 번들 자산, throwaway PostgreSQL로 native Playwright 실행: 6 passed(access-boundary 1, ai-session 1, tracer 4).

제약: `DATABASE_URL=… cargo test --offline -p ideapot-adapters --features pg -- --ignored` 시도는 `changefeed::pg_trigger_notifies_only_the_inserted_sequence_number`의 Testcontainers 초기화에서 `/var/run/docker.sock` 부재로 실패했다. DB URL을 받는 `pg_ai_session`·`pg_tracer`와 `seed_rerun`은 별도 native 실행으로 통과했다. Playwright는 Docker compose 대신 test-kit 서버와 로컬 PostgreSQL로 실행했다.

리뷰 patch 뒤 재검증(2026-10-15). catch-up은 접근 이벤트 4종을 모두 replay한다. web detail 반환 직전과 모델 호출 직전에 다시 판정한다. e2e는 owner 세션 ID 비노출과 제거 뒤 화면 동일성을 확인한다. catch-up의 `serde_json::Value` decode는 clippy `disallowed_types`에 걸려 typed `TopicEventMetadata<T>`로 바꿨다. 결과는 다음과 같다. `cargo test --offline --workspace` 통과. workspace clippy `-D warnings`와 `-p ideapot-adapters --features pg,llm --all-targets` clippy 통과. fmt와 license-header 통과. `DATABASE_URL=postgres://ideapot:ideapot@127.0.0.1:5432/ideapot`에서 `pg_tracer`(제거된 opener가 rebuild 뒤에도 제외되고 admit된 구성원은 유지됨), `pg_ai_session`, `seed_rerun`이 각 1개 통과했다. throwaway DB `ideapot_e2e_t13`, test-kit 서버, `dx bundle` 자산으로 native Playwright 전체 suite를 DB 초기화 없이 두 번 연속 돌려 두 번 모두 6 passed였다.

## Plan Change Log

## Review Triage Log

- Quick lens (loop 0): 6 findings. 1 high, 3 medium, 1 low, 1 false. 4 route to patch; 1 low rejected; 1 false rejected.
- high / patch — `crates/adapters/src/pg/topic_store.rs:711-762`: list catch-up replays only `TopicOpened` and re-inserts its owner into `topic_member_projection`. The commit path never advances `topic_projection_checkpoint` (only the catch-up at :765 does). Sequence: open, remove the opener, list. The removed opener comes back as a member, and admissions and related members are lost on rebuild. Verified by reading the commit path and the catch-up.
- medium / patch — `crates/web/src/routes.rs` `load_topic_ai`/`owned_ai_session`: access is judged, then title/purpose/session are awaited and returned with no second check. A removal committed between the two reads still returns the content. This breaks AD-8's re-check before return; `list_topics` already re-checks. Verified in the diff.
- medium / patch — `crates/application/src/services/ai_session.rs:275-389`: the topic snapshot is taken before the session, approval and content reads, and `model.answer` is called with no re-check. A removal in that window still sends the prompt to the provider. The expected version at commit blocks only the save. AD-8/AD-11 require a check right before transmission. Verified by the await order.
- false — `ai_session.rs:296-300,410` `authorization_position = max(topic, approval)`: the ask batch carries the topic stream version from judgement time as its expected version, so a membership change before commit makes the whole batch fail. Every recorded `EvidenceUsed` therefore has membership facts at the max position identical to the ones used for the decision, and the approval was read at that position. The position reconstructs both decision inputs.
- low / rejected — `crates/web/src/routes.rs:1241-1252`: after a removal-induced `Conflict`, the UI keeps the topic and session it already displayed and shows only a retry message. Any further request returns the server's unavailable response. Clearing stale protected state immediately is entry 8's re-check signal. The trigger (removal during a model call) is rare and the fix adds a new branch, so it is rejected.
- medium / patch — `e2e/access-boundary.spec.ts`: the first AC is not fully asserted. The owner's session ID is never checked against the member's HTML, accessibility tree and page title. After removal, only body text is checked, with no unavailable-screen equivalence against the missing UUID. The owner's answer body cannot be distinguished, because the fixed fake model gives the member the same answer. Verified in the spec.

## Design Notes

정책 함수는 순수 함수이며 거부 이유를 클라이언트에 내보내지 않는다:

```rust
pub fn decide_access(principal: Uuid, target: AccessTarget<'_>) -> AccessDecision;
// AccessTarget::Topic(&TopicAccessFacts) — members.contains(principal)
// AccessTarget::Session { topic, owner } — principal == owner && topic 허용
// AccessTarget::Evidence { scope, topic } — 후보 단위, 거부는 개수로만 집계
```

`TopicAccessFacts`(구성원·관련·topic version)는 topic stream fold이며, pg는 commit 트랜잭션 안에서 갱신하는 projection과 `MAX(sequence_number)`를 한 문장으로 읽는다. 판정 위치는 `EvidenceUsed.authorization_position`에 기록한다. 판정 후 commit까지의 변경은 topic stream 기대 version으로 막는다. 관련 구성원은 판정 입력이지만 열람 결과에 쓰지 않는다. 판정 입력에 있는 이유는 정책 테스트가 "관련성 ≠ 권한"을 단언할 수 있게 하기 위해서다.

## Verification

**Commands:**
- `cargo test --offline --workspace` -- expected: 통과
- `cargo clippy --offline --workspace -- -D warnings && cargo fmt --check && cargo xtask check-license-headers` -- expected: 통과
- `DATABASE_URL=… cargo test --offline -p ideapot-adapters --features pg -- --ignored` 및 `-p ideapot-cli --test seed_rerun -- --ignored` -- expected: 통과
- `test-kit` 서버와 마이그레이션·seed 뒤 `PLAYWRIGHT_BASE_URL=http://127.0.0.1:8080 IDEAPOT_CLI="$PWD/target/debug/ideapot-cli" npx --prefix e2e playwright test --config=e2e/playwright.config.ts` -- expected: `access-boundary`·`ai-session`·`tracer` 모두 통과

**Manual checks (if no CLI):**
- Docker가 없으면 compose e2e profile은 검증하지 않았다고 보고한다.

## Code Review

### 2026-10-15

**Code review complete.** 0 `decision-needed`, 5 `patch`, 0 `defer`, 0 rejected.

Scope: baseline `51584390a316aa87b00d4fe8cc9a27438598f554` through the working tree, including untracked files; 50 files, 2,867 insertions, 320 deletions. Full plan-context review with blind-hunter, edge-case-hunter, verification-gap, and intent-alignment; all four lenses returned results. Findings below are grouped only after assigning each original finding a verdict.

- [x] [Review][Patch] Catch up authorization projections before selecting visible topic IDs [crates/web/src/routes.rs:433]
  - **Verdict: medium.** Original findings F1 (`blind-hunter`), F3 (`edge-case-hunter`), and F7 (`verification-gap`, Other findings) each receive `medium`: `visible_topic_ids` reads empty/stale projections before `list_topics` catches them up. The body query still uses the old ID list, and the final authorization read can only remove rows, not recover omitted ones. The first home-page read after projection recovery therefore shows an empty state. `pg_tracer.rs:315` masks the defect by explicitly warming the projection with a known topic ID before exercising principal-scoped listing.
  - **Runtime evidence:** a throwaway Rust executable used the current application/pg adapter code and a uniquely named PostgreSQL schema. A normal list returned the topic; after resetting topic projections/checkpoint, the route's exact authorization/read/filter ordering returned 0 topics on the first read and 1 on the second. The sandbox schema was removed afterward. Catch up before candidate selection and cover the first principal-scoped recovery read without privileged priming.
- [x] [Review][Patch] Verify that an owner-specific AI answer stays private [e2e/access-boundary.spec.ts:90]
  - **Verdict: medium.** Original finding F2 (`blind-hunter`), corroborated by the intent-alignment audit. The secret-absence assertions cover topic title/ID, owner question, and owner session ID, but not a distinguishable owner answer. `crates/server/src/test_model.rs:30-40` ignores the request and returns identical answer text to both users, so an unauthorized copy of the owner's answer cannot be distinguished from the member's legitimate answer. This leaves the explicit answer non-disclosure acceptance criterion unverified. Supply distinct synthetic answer markers, wait for the owner's completed answer, and assert its absence from member HTML, accessibility snapshot, and page title.
- [x] [Review][Patch] Cover membership removal during an in-flight detail read [crates/web/src/routes.rs:261]
  - **Verdict: medium.** Original finding F6 (`verification-gap`); its filed test/search evidence is accepted. The browser test removes membership before navigating, so the initial authorization check already rejects access. No cited test removes membership between the initial check and awaited content completion. Removing the final authorization check would therefore leave the existing denial cases green while exposing an in-flight title/purpose/session response. Add a deterministic server-function scenario with a controlled content-read barrier and require `not found` without a protected payload after removal.
- [x] [Review][Patch] Verify migration 0010 against populated pre-upgrade data [migrations/0010_topic_access.sql:26]
  - **Verdict: medium.** Original finding F5 (`verification-gap`); its filed test/search evidence is accepted. The PostgreSQL and seed tests migrate an empty database before opening topics, so neither owner-membership nor access-version backfill is exercised against existing rows. Removing either backfill would leave fresh-install tests green but hide existing topics/sessions or make subsequent commands conflict after upgrade. Cover an existing topic/session with a caught-up pre-0010 checkpoint, then assert retained owner access, nonowner denial, and a successful post-upgrade command.
- [x] [Review][Patch] Exercise schema-v3 seed reruns with populated membership and relatedness [crates/cli/tests/seed_rerun.rs:54]
  - **Verdict: medium.** Original finding F4 (`verification-gap`); its filed test/search evidence is accepted. The rerun fixture has empty `members` and `related` arrays, whereas the browser's populated membership fixture is seeded only once. Replacing a membership seed command's stable ID with a fresh UUID would evade both checks and make a populated rerun fail with an already-member/already-related decision. Repeat a fixture with both fields populated and assert identical JSON, unchanged membership-event counts, and retained relatedness/reason content.

The descriptive intent audit added no independently actionable defect beyond these findings. Subscription-time SSE scope, trusted administrative commands, and positive evidence-exclusion browser scenarios remain subject to the frozen plan's explicit boundaries; they were not silently expanded into this review's patch scope.

Verification limits: the projection-recovery smoke exercised application/adapter code against PostgreSQL, not the browser/server-function transport. No workspace test suite, browser suite, linter, or formatter was rerun in this review. No production source was changed.

#### Rejected

None.

### Applied patches — 2026-10-15

All five patch findings were applied with user approval. The plan remains `built`; the frozen intent and ticket state are unchanged.

- `crates/adapters/src/pg/topic_store.rs`: list and authorization snapshot reads reuse the private ledger-barrier/catch-up transaction. Membership facts and authorization position are read before that transaction releases its barrier. `pg_tracer` now tests the first principal-scoped list and first detail decision after separate resets without a known-ID warm-up.
- `crates/server/src/test_model.rs`, `e2e/access-boundary.spec.ts`: the test-kit fixed-answer model adds a deterministic prompt-derived answer marker while retaining its existing response text. The browser waits for completed owner/member responses, proves their markers differ independently of their questions, and checks owner-marker absence from member HTML, accessibility snapshot, and page title.
- `crates/server/tests/topic_detail_access.rs`: a controlled content-read barrier allows a real membership-removal command to commit after the initial authorization decision. The actual `load_topic_ai` server function discards its response and matches the missing-topic error; the same fixture first proves authorized title, purpose, and private-answer visibility.
- `crates/adapters/tests/pg_access_upgrade.rs`: an isolated schema contains historical pre-0010 topic/session ledger and projection data with a caught-up checkpoint. After 0010, owner access survives, nonmember access remains denied, the backfilled stream version is retained, and a membership command succeeds. Migration files were not changed.
- `crates/cli/tests/seed_rerun.rs`: a populated schema-v3 fixture is seeded twice. The test checks identical JSON, exact admitted/related membership, one event per action, retained reason content, and password-hash stability. Fixture/output records are typed; temporary fixture I/O uses Tokio and uniqueness uses UUIDv7.
- `README.md`: documents the full browser suite, test-only answer markers, first-request projection recovery, and targeted regression commands/database privileges.

Verification:

- `cargo test --offline --workspace` passed.
- PostgreSQL `pg_tracer`, `pg_access_upgrade`, `pg_ai_session`, and CLI `seed_rerun` passed with an isolated temporary database role. `seed_rerun` was rerun successfully after its typed-fixture/lint repair.
- `cargo test --offline -p ideapot-server --test topic_detail_access` passed as part of targeted and workspace verification.
- Workspace Clippy `-D warnings`, adapter `pg,llm --all-targets` Clippy, and targeted server/CLI regression-test Clippy passed.
- `cargo fmt --check` and `cargo xtask check-license-headers` passed.
- Rebuilt test-kit server/native CLI with existing hydrated web assets: native Playwright full suite passed, 6/6. A separate authenticated HTTP/browser smoke reset the projections and confirmed that the first server-function list response included the expected topic; a request-specific answer marker rendered visibly and was captured in a screenshot.

Runtime limits: the managed browser/service broker was unavailable, so verification used a locally tracked native server subprocess and native Playwright. Docker Compose was not exercised. The screenshot's Korean glyph rendering was limited by the local browser fonts; English content and the answer marker were visible.

Cleanup: the native server was stopped; both owned temporary databases, the temporary login role, and temporary environment/fixture files were removed. No commit was made.
