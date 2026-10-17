---
title: 'S-02 사안 작업면: 목적·불변 조건, MD 자료, 네 상태 주장과 관계, 탐색·공식 뷰, 핵심 요약'
type: 'feature'
ticket: '5'
created: '2026-10-17'
status: 'built'
baseline_revision: '6d0d39b542538b6cdf80152bd0eed4fe3991512d'
route: 'full'
route_source: 'auto'
risk: 'high'
review: 'quick'
review_source: 'pinned'
lenses_ran: [quick]
review_loop_iteration: 1
followup_review_recommended: true
context:
  - '{project-root}/CONVENTIONS.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/architecture-ideapot-shared-context/architecture-ideapot-shared-context.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md'
warnings: [multiple-goals, oversized]
deferred: []
---

<intent-contract>

## Intent

**Problem:** `/topic/:id`는 제목·목적과 S-03 비공개 AI 패널만 보인다. 목적 갱신, 불변 조건, 관련 구성원 표시, MD 자료와 출처, 주장의 검증 상태·근거·조건·관계, 탐색·공식 뷰, 핵심 요약이 없고 이를 소유할 `source`·`claim` 모듈도 없다. 그래서 KF-2 축약 흐름의 S-02 단계와 entry 6·7·9·11이 기댈 기록이 없고, 1.3이 미룬 브라우저의 "접근할 수 없는 근거 N>0" 확인도 할 수 없다.

**Approach:** 아키텍처 Capability Map대로 `topic`(목적 갱신·불변 조건), 새 `source`(MD 자료 등록), 새 `claim`(주장 기록·검토·관계) 모듈의 명령·이벤트를 AD-2 경로로 더한다. 작업면 read model과 결정적 핵심 요약은 `AccessService` 판정을 통과한 내용으로만 조립해 `/topic/:id`를 S-02로 만든다. `e2e/topic-workbench.spec.ts`로 검증한다.

## Boundaries & Constraints

**Always:**
- 쓰기는 명령 → application handler → domain `decide` → `CommitPort::commit` 한 batch뿐이다. batch는 판단에 읽은 모든 stream(사안 stream의 접근 사실, 인용한 자료 stream, 관계 대상 주장 stream)과 쓰는 stream의 expected version을 담는다. 모든 쓰기는 현재 사안 구성원만 하고, 요청 주체는 서버 세션에서만 얻는다. command ID idempotency를 지킨다(같은 key·digest 재시도는 원래 결과).
- 본문은 `ContentStorePort`에 두고 이벤트에는 `ContentRef`만 담는다. 대상은 목적, 이유, 불변 조건 문구·출처·적용 범위, 자료 제목·본문·원본 위치·원본 버전 표기, 주장 본문·조건·유효 범위·검토 결과다. 목적 갱신은 같은 content ID의 다음 version이다.
- 주장 검증 상태는 정확히 넷이다: 검증된 사실, 조건부 가정, if 전제, 불확실성. 기여 형태(주장·의견·통찰)와 기여자는 상태와 따로 기록하고 표시한다. 검증된 사실에는 기록자가 읽을 수 있는 근거 1개 이상과 검토 결과가 있어야 한다. 조건부 가정에는 확인 조건이 있어야 한다. if 전제는 "참으로 채택하지 않음"으로 보이고 검증된 사실로 바로 바뀌지 않는다. 상태 변경은 새 검토 이벤트로 남는다. 이전 상태·검토자·검토 시점(이벤트 `recorded_at`)·결과가 이력으로 보인다.
- 관계는 방향이 있는 두 종류다: "A는 B에 의존한다", "A는 B에 반론한다". 같은 사안의 서로 다른 주장 사이에서만 만든다. 반론은 이 스토리의 이견 기록이며 모두 미해결로 보인다. 주장은 사안 구성원 모두에게 보이고, 입력 폼은 제출 전에 이 공개 범위를 밝힌다.
- 자료 등록은 S-02에서 `.md` 파일을 고르고 제출 전에 원문을 미리 본다. 공개 범위("Topic members" 또는 "Only me")는 사용자가 명시적으로 골라야 제출된다(미리 선택 없음). 기여자·등록 시점·content version을 기록한다. 원본 위치·원본 버전 표기·알려진 작성 시점은 선택 입력이며 없으면 "Unknown"으로 보인다.
- 판정은 `domain::access::decide_access`와 `AccessService`에서만 한다. "Only me" 자료는 `AccessTarget::Evidence { private_owner: Some(등록자) }`다. 다른 사람이 볼 수 없는 자료는 목록·상세·DOM·접근성 트리·페이지 제목에 이름·ID·존재가 없다. 보이는 주장이 인용한 경우에만 그 주장과 요약에 "N evidence item(s) you cannot access"로 개수만 보인다. 인용되지 않은 비공개 자료는 개수에도 들지 않는다. 본문은 판정 뒤에만 읽고, 반환 직전에 사안 판정을 다시 한다. 비구성원·없는 사안·없는 대상에 대한 읽기와 모든 쓰기 server function의 응답은 같다.
- 핵심 요약은 판정을 통과한 작업면에서 요청마다 결정적으로 만든다(AI 아님). 순서는 현재 목적 → 현재 판단(의존 관계의 출발 주장과 각 전제의 상태·조건·링크) → 핵심 근거(검증된 사실) → 조건(조건부 가정·if 전제·Proposed 불변 조건) → 이견·한계(모든 미해결 반론, 불확실성, 접근할 수 없는 근거 개수) → 다음 행동이다. 조건부 가정·if 전제에 의존하는 판단을 무조건적 사실로 쓰지 않고, 미해결 반론을 빼거나 줄이지 않는다.
- 탐색 뷰(기본)는 모든 주장·관계·자료를 보인다. 공식 뷰는 공식화 기록이 아직 없으므로 "No official content yet"과 그 이유(공식화는 S-08의 결정 동의를 거친다)를 보인다. 뷰 전환은 아무것도 commit하지 않는다.
- 불변 조건은 문구·출처·적용 범위와 상태 "Proposed"를 가진다. 수정에는 변경 이유가 필수다. 목적 갱신에도 이유가 필수다. 관련 구성원은 handle과 참여 이유로 보인다(관리는 기존 CLI).
- 사안 stream에 새 이벤트가 생긴다. 그래서 접근 snapshot의 `facts.version`은 모든 backend에서 사안 stream의 실제 head와 같아야 한다(1.2 AI 질문과 1.3 구성원 명령의 expected version). S-03 질문은 갱신된 현재 목적을 쓴다.
- UI 문구는 영어다(1.1–1.3 관례). 상태는 색이 아니라 텍스트로 구분한다. 로딩·빈 상태("None yet")·오류·접근 불가를 서로 구별한다. 실패한 쓰기는 완료로 보이지 않고 입력이 남는다. 선택자는 역할과 접근 가능한 이름을 먼저 쓴다.

**Never:** 다음은 하지 않는다: 자료 새 버전 등록·철회·삭제(CAP-3은 데모 범위 밖; entry 8·11, epic 8), MD 외 입력, 다른 사안 자료 인용, 특정 수신자 공유와 공유 미리보기(entry 7), `ContextAssembler` 변경과 "일부 관점이 빠짐"(entry 6), SSE 수신자별 알림(entry 8), 입장·이해 정렬(entry 9), 결정 표명·합의·공식화 명령(entry 10), stale 전파(entry 11), AI 요약, 간단보기/전체작업 전환과 390px 화면, 요구·제약·원하는 산출물·제품 오너 필드, S-02의 관련 구성원 편집 화면, 반론 해소 명령, seed fixture schema 변경. 다음은 바꾸지 않는다: 마이그레이션 `0001`–`0011`, 기존 이벤트 바이트와 golden, `crates/positive-controls/*`, 레거시 artifact·comment·`/session/:id` 경로와 `import_artifact`, S-03 패널 동작, `ProjectionStorePort` 계약. 클라이언트가 보낸 사용자 ID·구성원 목록·판정 결과를 믿지 않는다.

## I/O & Edge-Case Matrix

| Scenario | Input / State | Expected Output / Behavior | Error Handling |
|----------|--------------|---------------------------|----------------|
| 공유 MD 등록 | 준호가 `memo.md`를 "Topic members"로 등록 | 준호·지민 자료 목록에 제목·기여자·v1·등록 시각. 비운 원본 값은 "Unknown" | — |
| 비공개 MD 인용 | 준호의 "Only me" 자료를 근거로 한 조건부 가정 | 준호는 자료 링크를 본다. 지민은 그 주장과 요약에서 "1 evidence item you cannot access"만 보고, 제목·본문·ID는 HTML·접근성 트리·제목에 없다 | — |
| 범위 미선택·잘못된 파일 | 범위 없음 / `.txt` / 빈 파일 / UTF-8 아님 | commit 없음, 입력 유지, 인접한 원인 문구 | 검증 오류 |
| 검증 요건 미충족 | 근거나 검토 결과 없는 검증된 사실 / 확인 조건 없는 조건부 가정 / if 전제 → 검증된 사실 | commit 없음 | domain 오류 → 원인 문구 |
| 상태 검토 | 조건부 가정 → 검증된 사실(근거·결과 있음) | 현재 상태 갱신, 이력에 이전 상태·검토자·시점·결과 | — |
| 볼 수 없는 대상 | 남의 비공개 자료·없는 자료 인용, 다른 사안 주장과 관계 | commit 없음, 응답 동일 | 같은 일반 오류 |
| 잘못된 관계 | 자기 자신 / 같은 종류 중복 | commit 없음 | domain 오류 |
| 조건 의존 판단 | 주장이 미검증 조건부 가정·if 전제에 의존 | 요약 판단에 전제 상태·조건·링크가 붙고, 무조건 문장으로 쓰이지 않음 | — |
| 반론 | B가 A에 반론 | 요약 이견·한계에 모든 반론이 "unresolved"로 보임 | — |
| 공식 뷰 | 공식 뷰 선택 | "No official content yet"과 이유, commit 없음 | — |
| 목적 갱신 뒤 기존 명령 | 목적 v2(이유) 뒤 AI 질문, 구성원 admit | 둘 다 성공(PG·메모리). S-03은 v2 목적을 씀 | — |
| 비구성원·없는 사안 | 지민이 B나 없는 UUID에 읽기·쓰기 | 화면과 server function 응답이 같음("Topic unavailable") | 같은 `not found` |
| 동시 변경 | 판정 뒤 commit 전에 사안·대상 stream이 바뀜 | commit 없음, 다시 불러오라는 문구 | `Conflict` |
| 재시도 | 같은 command ID·같은 요청 | 원래 결과, 이벤트 수 불변 | — |

</intent-contract>

## Code Map

- `crates/domain/src/topic.rs:10-21,68-214`, `lib.rs:138-152,194-214` -- `ContentRef`, membership 이벤트와 `decide_member` 템플릿, `DomainEvent`와 canonical 바깥 이름. 목적 갱신과 불변 조건 제안·수정은 여기에 둔다. 새 `source.rs`·`claim.rs`는 자기 stream만 발행한다(AD-3). `domain`은 `kernel`만 의존하고 unwrap·panic·`serde_json`·f32/f64를 쓰지 않는다(`lib.rs:6-11`, `xtask/src/main.rs:443-465,525-545,616-633`).
- `crates/domain/src/access.rs:44-89` -- `decide_access`(Evidence `private_owner`)와 `evolve_topic_access`. 새 사안 이벤트도 `facts.version`을 올린다.
- 닫힌 `DomainEvent` exhaustive match(새 arm 필수): `domain/src/lib.rs:197`, `artifact/mod.rs:489`, `comment.rs:147`, `constitution/mod.rs:226`, `substrate/mod.rs:115`, `application/src/projections/{artifact.rs:52,comment.rs:95,comment_thread.rs:47}`, `services/anchoring.rs:34`, `services/round_opening.rs:160,232`, `adapters/src/event_wire.rs:33,52`, `domain/tests/round_opened_golden.rs:80`. 문자열 기반 `adapters/src/pg/ledger.rs:955-1037` `reconstruct_event`도 바꾼다(canonical 바이트 재현).
- `crates/domain/tests/ai_session_golden.rs:136-184`, `tests/golden/topic_member_*.canonical.hex` -- 감싼 `DomainEvent` golden 템플릿. 새 이벤트마다 `.canonical.hex`를 더한다.
- `crates/application/src/services/topic_membership.rs:62-167` -- handler 템플릿(digest, `IdempotencyKey`, receipt 조회 먼저, snapshot, content 쓰기, `RecordedDomainEvent`, `CommitBatch`). 이 handler에는 호출자 판정과 command guard가 없으니 그대로 베끼지 않는다. `services/ai_session.rs:206-213,249-265`의 판정·guard·expected version 방식을 따른다. 등록은 `services/mod.rs:4-16`, 재export는 `lib.rs:11-40`.
- `crates/application/src/services/access.rs:42-219`, `ports/access.rs` -- `AccessService`(`topic_access`, `filter_evidence_snapshot`, 제외 개수·이유)와 `AccessReadPort`. 작업면 판정은 이것만 쓴다. SSE 범위(`access.rs:347-376`)는 사안 stream ID뿐이라 자료·주장 stream 이벤트는 지금 전달되지 않는다. 그대로 둔다(entry 8).
- `crates/application/src/ports/persistence.rs:33-99` -- `CommitBatch`, `ContentWrite`, `ExpectedStreamVersion`, `PortError` 네 variant. wildcard로 삼키지 않는다.
- `crates/application/src/testkit/commit_memory.rs:158-258,444-482` -- 메모리 fake commit과 접근 snapshot fold(이미 stream head를 version으로 씀). 새 작업면 read port를 한 lock 안의 fold로 구현한다. handle은 테스트가 넣는다.
- `crates/adapters/src/pg/topic_store.rs` -- commit `145-484`(barrier `154-166`, receipt `168-184`, expected `186-245`, content `246-254`, 이벤트별 projection `304-454`, 접근 version `433-453`), `topic_content` `566-590`(현재 목적 version을 읽어야 함), catch-up `704-874`(이벤트 유형 whitelist `730-733`, replay match `745-865`), 접근 snapshot `920-981`. 새 projection은 commit 트랜잭션과 catch-up 둘 다에서 멱등하게 갱신한다. `topic_access_version_projection`은 모든 사안 stream 이벤트로 갱신한다. handle은 `accounts` join으로 읽는다.
- `migrations/0007_tracer.sql:19-55`, `0010_topic_access.sql` -- `topic_content`, `topic_list_projection(purpose_version)`, 구성원·관련(`reason_content_id`)·접근 version projection. 새 스키마는 `0012_topic_workbench.sql`.
- `crates/adapters/tests/pg_tracer.rs:38-100,298-361`, `pg/accounts.rs:29-79` -- 임시 DB harness(`DATABASE_URL`, `#[ignore]`, `adapters/Cargo.toml:60-98`의 `required-features = ["pg"]`), fixture 계정, projection을 비운 뒤 rebuild하는 회귀 패턴.
- `crates/web/src/routes.rs:123-175,220-291,422-429,1141-1339` -- `owned_ai_session`·`load_topic_ai`의 판정 → 본문 → 재판정, `request_principal`, `Topic` 컴포넌트(S-03 패널, 재시도 command ID, "Topic unavailable" `1328-1333`), S-01 hydration 표식 `1001-1007`. S-02는 새 `crates/web/src/workbench.rs`(server function과 컴포넌트)로 만들고 `Topic`의 S-03 패널 위에 둔다. `app.rs:8-10` 고정 제목 "IdeaPot".
- `crates/web/src/app_state.rs:20-40`, `crates/server/src/main.rs:88-167`, `crates/server/tests/topic_detail_access.rs:108-241` -- 새 read port 주입(PG는 `PgTopicStore`), 테스트 생성자 갱신, 무누설 server 테스트 패턴.
- `crates/wire/src/lib.rs:154-189,523-552` -- DTO 관례(`NounWire`, `schema_version`, `command_id`). AD-8을 통과한 값만 담는다.
- `e2e/playwright.config.ts:3-14`, `e2e/access-boundary.spec.ts:158-181`, `e2e/ai-session.spec.ts:26-49,127-133` -- `testMatch` 등록, 임시 fixture와 CLI seed v3, `signIn`, `page.content()`·ariaSnapshot·title 무누설 비교.
- 변경 금지: `import_artifact`·`DisabledAcquisition`(`routes.rs:572-608`, `server/src/main.rs:34-48`), 레거시 `kernel::epistemic::EpistemicTier`(새 상태 enum과 별개), `style/tailwind.css` 토큰 체계(기존 클래스만 쓴다).

## Tasks & Acceptance

**Execution:**
- [x] `crates/domain/src/{topic,source,claim,access,lib}.rs` -- 명령·이벤트·`decide`(I/O 매트릭스 규칙), fold, `evolve_topic_access` version 갱신, 단위 테스트 -- AD-2·AD-3·AD-6
- [x] `crates/domain/tests/workbench_golden.rs`, `tests/golden/*.canonical.hex`, Code Map의 exhaustive match 전부 -- 새 이벤트 canonical 고정
- [x] `crates/application/src/{ports,services,testkit}/` -- 작업면 read port, handler(목적·불변 조건·자료·주장·검토·관계), `TopicWorkbenchService`(판정, 근거 거르기, 요약), 메모리 fake 구현, I/O 매트릭스 테스트 -- 단일 판정과 결정적 요약
- [x] `migrations/0012_topic_workbench.sql`, `crates/adapters/src/{event_wire.rs,pg/topic_store.rs,pg/ledger.rs}` -- 이벤트 wire, projection(commit·catch-up), 한 snapshot 작업면 읽기, 사안 version, 현재 목적 -- PG backend
- [x] `crates/adapters/tests/pg_workbench.rs`, `crates/adapters/Cargo.toml` -- commit 뒤 읽기, projection을 비운 뒤 rebuild, 목적 갱신 뒤 AI 질문·구성원 명령 성공, 비공개 자료 판정 -- PG 회귀
- [x] `crates/wire/src/lib.rs`, `crates/web/src/{workbench.rs,routes.rs,app_state.rs,lib.rs}`, `crates/server/src/main.rs`, `crates/server/tests/topic_workbench_access.rs` -- DTO, server function(작업면 읽기, 쓰기, 자료 본문 상세), S-02 화면(헤더, 뷰 전환, 요약, 주장, 관계, 자료, 불변 조건, 폼), hydration 표식, composition, 무누설 server 테스트 -- UI
- [x] `e2e/topic-workbench.spec.ts`, `e2e/playwright.config.ts` -- 준호·지민 두 context로 verify 흐름과 무누설 단언, `testMatch` 등록 -- verify
- [x] `README.md` -- S-02 기능과 e2e 실행 -- 문서

**Acceptance Criteria:**
- Given seed로 만든 사안 A(준호 소유, 지민은 구성원이자 관련 구성원), when `e2e/topic-workbench.spec.ts`가 준호로 목적을 갱신하고, 불변 조건을 제안하고, 공유·비공개 MD를 등록하고, 네 상태 주장과 의존·반론 관계를 만든 뒤 지민으로 S-02를 열면, then 지민의 요약에 이견(반론), 조건(조건부 가정·if 전제와 그에 의존한 판단의 전제 상태), 접근 한계("1 evidence item you cannot access")가 남는다. 비공개 자료의 제목·본문·ID는 지민의 `page.content()`·접근성 트리·페이지 제목에 없다.
- Given 같은 흐름, when 공식 뷰로 바꾸면, then 빈 공식 상태와 그 이유가 보이고 탐색 내용은 바뀌지 않는다.
- Given `tracer`·`ai-session`·`access-boundary` spec과 `seed_rerun`, when 실행하면, then 1.1–1.3 동작이 그대로 통과한다.

## Implementation Notes

- 구현 형태: 작업면 read model은 전용 표가 아니라 `topic_workbench_stream_projection`(자료·주장 stream → 사안 색인, commit 트랜잭션과 catch-up 둘 다에서 갱신)과 ledger 이벤트 fold다. PG `workbench_snapshot`은 `begin_topic_projection_read`의 장벽 아래 한 트랜잭션에서 접근 사실·판정 위치·사안/색인 stream 이벤트·handle을 읽는다. 메모리 fake는 한 lock 안에서 같은 이벤트 집합을 준다. 접근 snapshot의 사안 version은 PG에서 `events`의 사안 stream `MAX(stream_version)`을 직접 읽는다. `topic_content`는 catch-up 트랜잭션 안에서 현재 목적 version을 읽는다.
- 구현 subagent는 빌드·테스트를 돌리지 않고 끝냈다. 이후 고친 것: Dioxus prop 기본값 문법과 rsx 포맷 문자열 컴파일 오류(`crates/web/src/workbench.rs`). 손으로 쓴 golden hex가 실제 canonical 바이트와 달라 구현에서 처음 고정했고, 위치를 저장소 루트 `tests/golden/`에서 `crates/domain/tests/golden/`으로 옮겼다. clippy가 막은 것은 `claim::evolve`의 접히는 if와 topic_store catch-up의 `serde_json::Value`다. 후자는 `pg/ledger.rs::reconstruct_row_event`로 옮겼다. S-03 `ask_question`이 세션을 열 때의 목적 snapshot을 쓰던 것을 `topic_content`의 현재 제목·목적 ref로 바꿨다(본문은 계속 `ContentStorePort`에서 읽어 1.3의 판정 뒤 제거 회귀가 그대로 성립). `0012`의 불필요한 checkpoint 0 초기화를 뺐다(새 stream 유형이라 backfill할 것이 없다). `pg_access_upgrade`는 0010 단언 뒤 명령 전에 `migrate_through(pool, 12)`를 한다(현재 commit 경로가 0012 색인을 쓴다). e2e 도우미 `form()`은 닫힌 `<details>` 안의 form을 role로 찾다가 멈췄으므로 summary로 disclosure를 찾게 고쳤다. 작성 시점 입력은 Unix 마이크로초 대신 UTC 날짜 입력으로 바꾸고 round-trip 단위 테스트를 더했다. 요약의 주장 링크는 "View claim: <본문>"으로 이름을 붙이고 간격을 뒀다.
- 검증(모두 `. "$HOME/.cargo/env"` 뒤, `CARGO_TARGET_DIR=/mnt/build/cargo`이므로 저장소 `target/`은 낡은 산출물이다): `cargo test --workspace` 통과(415 passed, 0 failed, 22 ignored). `cargo clippy --workspace -- -D warnings && cargo fmt --check && cargo xtask check-license-headers && cargo xtask verify` 통과(`license-header-check: PASS`, `ALL GUARDS PASSED`). `DATABASE_URL=postgres://ideapot:ideapot@127.0.0.1:5432/ideapot`로 `pg_workbench`·`pg_tracer`·`pg_ai_session`·`pg_access_upgrade` 각 1 passed, `seed_rerun` 1 passed, `cargo xtask conformance`는 `both backends passed; normalized transcripts identical`. `dx bundle --platform web --package ideapot-server --features web`와 test-kit 서버를 임시 DB `ideapot_e2e_s02`(0012까지 마이그레이션)에 붙여 native Playwright 전체 suite를 실행했다. DB 초기화 없이 연속 실행해 매번 7 passed였다(`topic-workbench` 1, `access-boundary` 1, `ai-session` 1, `tracer` 4). 지민으로 S-02를 열어 화면도 확인했다(요약 섹션, 주장, 관계, 폼, 아래의 S-03 패널).
- 한계: Docker가 없어 compose e2e profile과 testcontainers 경로는 실행하지 않았다.
- Loop 1 (2026-10-17): review가 loop-0 구현을 `bad_plan`으로 돌려보냈다(Plan Change Log iteration 1). 그 구현은 git stash `1.5 loop-0 implementation (bad_plan: stale-edit versions, review condition)`와 `/tmp/ideapot-1.5-loop0-implementation.patch`(baseline 위에 `git apply`로 깨끗이 적용됨, 계획 파일 제외)에 있고 작업 트리에는 없다. 재도출은 KEEP 목록대로 그것을 되살린 뒤 Change Log의 수정만 더하고, Verification 명령을 모두 다시 돌린다.
- Loop 1 구현: 재도출 subagent가 loop-0 patch를 되살리고 Change Log의 세 수정을 더했다. 덮어쓰는 편집 wire에 본 version(`RevisePurpose.purpose_version`, `ReviseInvariant.version`, `ReviewClaim.version`)과 `InvariantWire.version`·`ClaimWire.version`(관계는 올리지 않음)을 두고, handler가 다르면 쓰기 없이 `Conflict`를 낸다. `ClaimReviewed.condition`과 `ReviewClaim.condition`을 더하고(`decide_review`는 새 조건이나 기존 조건을 요구, fold와 검토 이력에 조건 기록), 검토 폼에 확인 조건 입력을 보였다. 탐색 영역은 공식 뷰에서 `hidden`으로만 숨긴다. subagent는 이번에도 빌드·테스트를 돌리지 않았다. 이후 고친 것: `pg_workbench.rs`의 `WorkbenchError` import 누락, e2e의 모호한 locator 세 곳(현재 조건과 접힌 검토 이력의 같은 문구, 헤더와 요약의 같은 목적 문구)을 주장 직속 `p`·검토 이력 `details`·헤더로 범위를 좁힘. 바뀐 `workbench_claim_reviewed` golden은 subagent가 계산한 값이 구현 바이트와 일치해 테스트를 통과했다.
- Loop 1 검증(같은 환경): `cargo test --workspace` 419 passed, 0 failed, 22 ignored. clippy `-D warnings`·`fmt --check`·license(`PASS`)·`xtask verify`(`ALL GUARDS PASSED`) 통과. PG `pg_workbench`(낡은 목적·검토 `Conflict` 포함)·`pg_tracer`·`pg_ai_session`·`pg_access_upgrade` 각 1 passed, `seed_rerun` 1 passed, `cargo xtask conformance` 두 backend 통과·transcript 동일. 이벤트 모양이 바뀌었으므로 e2e DB `ideapot_e2e_s02`를 새로 만들어 0012까지 마이그레이션했고, 새 bundle·test-kit 서버로 Playwright 전체 suite를 DB 초기화 없이 두 번 연속 실행해 두 번 모두 7 passed였다. `topic-workbench`만 `--repeat-each=3`으로도 3 passed. 새 단언: 공식 뷰 왕복 뒤 작성 중 주장·근거 선택·파일 미리보기·공개 범위·재시도 입력 유지, 조건 없는 불확실성의 조건부 가정 검토(조건 없으면 오류, 주면 성공과 이력), 지민의 낡은 검토·목적·불변 조건 수정이 입력을 유지한 채 "changed since you loaded it; reload to compare"로 거절.

## Plan Change Log

- Iteration 1 (loop 0 review → bad_plan). Trigger: (a) `crates/application/src/services/workbench.rs` `handle_workbench`가 새로 읽은 snapshot의 version을 기대값으로 쓰므로, 목적 v1을 본 사람이 다른 사람의 v2 뒤에 제출하면 비교 없이 v3로 덮어쓴다. 불변 조건 수정과 주장 검토도 같다(EXPERIENCE "충돌이 보이면 버전 차이를 비교해 명시적으로 해결하기 전 덮어쓰지 않는다" 위반). (b) `ClaimReviewed`와 검토 폼에 확인 조건이 없어, 조건 없이 기록된 주장(불확실성·if 전제 등)은 조건부 가정으로 검토할 수 없다(`decide_review`가 원래 조건만 검사). 둘 다 wire·이벤트 모양을 바꿔야 하는데 Design Notes가 그 모양을 정해 두었다. Amended: Design Notes의 `ClaimReviewed`에 `condition: Option<_>`을 더하고, 덮어쓰는 편집(목적·불변 조건 수정·주장 검토)이 본 version을 담아 다르면 `Conflict`인 규칙, 검토의 새 확인 조건 규칙, 뷰 전환이 탐색 폼을 언마운트하지 않는 규칙(같은 리뷰의 patch 항목을 재도출에 포함)을 추가했다. Verification의 e2e 명령에 실제 빌드 산출물 위치와 환경 변수를 적었다. Known-bad state avoided: 낡은 화면이 팀원의 목적·불변 조건·검토를 말없이 대체하는 상태, 제시된 상태 선택이 늘 실패하는 검토 폼, 공식 뷰를 한 번 보면 작성 중 입력과 재시도 ID가 사라지는 상태. KEEP: loop-0 구현 전체(`/tmp/ideapot-1.5-loop0-implementation.patch`, 또는 stash)를 먼저 그대로 되살린다. 특히 유지할 것: stream 색인 `topic_workbench_stream_projection` + ledger fold 읽기 모델과 한 트랜잭션 PG snapshot, 접근 snapshot의 사안 version = `events`의 실제 stream head, `ask_question`의 현재 목적 사용(본문은 `ContentStorePort`), `reconstruct_row_event`, checkpoint 초기화 없는 `0012`, `pg_access_upgrade`의 `migrate_through(pool, 12)`, 구현에서 처음 고정한 `crates/domain/tests/golden/workbench_*.canonical.hex`(이벤트 모양이 바뀌는 `workbench_claim_reviewed`만 새로 고정), e2e의 `form()` 도우미와 UTC 날짜 입력, "View claim: <본문>" 요약 링크, 그리고 모든 기존 테스트. 그 위에 이번 수정만 더하고 수정마다 테스트를 더한다.

## Review Triage Log

### 2026-10-17 — Review pass
- verdicts: 3 findings — high 0, medium 3, low 0, false 0, maybe-false 0
- findings:
  - `[medium]` `[patch]` `crates/web/src/workbench.rs` 공식 뷰로 바꾸면 탐색 쪽 `WorkbenchForm`이 모두 언마운트되어 작성 중 입력·선택한 근거·파일 미리보기·재시도 command ID가 사라지고, 응답 유실 뒤의 같은 요청 재시도가 불가능해진다 — `TopicWorkbench`의 `if official() { … } else { …forms… }` 분기에서 확인. 같은 pass의 bad_plan으로 코드가 재도출되므로 이 patch는 따로 적용하지 않고 Design Notes(뷰 전환 규칙)에 넣어 재도출에서 고친다.
  - `[medium]` `[bad_plan]` `crates/application/src/services/workbench.rs` `handle_workbench`, `crates/wire/src/workbench.rs` 덮어쓰는 편집이 사용자가 본 version을 담지 않아 낡은 화면의 목적 갱신·불변 조건 수정·주장 검토가 그 사이의 팀원 편집을 비교 없이 대체한다 — handler가 새 snapshot의 `previous.version + 1`과 현재 stream version으로 commit하는 것을 확인했고, EXPERIENCE Interaction Primitives의 덮어쓰기 금지 규칙과 어긋난다. Amendment: Design Notes에 본 version 비교와 `Conflict` 규칙(`purpose_version`, `InvariantWire.version`, `ClaimWire.version`)을 추가.
  - `[medium]` `[bad_plan]` `crates/domain/src/claim.rs` `decide_review`, `crates/wire/src/workbench.rs` `ReviewClaim`, `crates/web/src/workbench.rs` 검토 폼 — 조건 없이 기록된 주장은 조건부 가정으로 검토될 수 없는데 폼은 그 상태를 제시한다 — `validate`가 원래 `claim.condition`만 보고 검토 DTO·이벤트에 조건이 없음을 확인. Amendment: `ClaimReviewed.condition`과 검토의 새 확인 조건 규칙을 Design Notes에 추가.

### 2026-10-17 — Review pass
- verdicts: 3 findings — high 0, medium 2, low 1, false 0, maybe-false 0
- findings:
  - `[medium]` `[patch]` `crates/web/src/workbench.rs` `WorkbenchForm` — 덮어쓰는 명령이 제출 시점의 최신 `viewed_version` prop을 읽어, v1에서 쓰기 시작한 초안이 다른 폼의 commit 뒤 새로고침으로 v2를 받아 팀원의 변경을 비교 없이 덮어쓴다. 응답 유실 뒤 새로고침하면 재구성한 action의 version이 바뀌어 `retry` 비교가 빗나가고 새 command ID로 중복 갱신이 생긴다 — 모든 폼의 `oncommitted`가 `resource.restart()`를 부르고 `fields`·`retry`는 폼 상태로 남는 것을 확인. 적용한 수정: 초안 기준 version을 폼 상태(`draft_version`)에 고정한다. 첫 `oninput`/`onchange`나 제출 때 고정하고, 성공·서버 `Conflict` 뒤에만 비우며, 그 밖의 실패에서는 유지해 같은 요청·command ID로 재시도한다.
  - `[low]` `[reject]` `crates/web/src/workbench.rs` `TopicWorkbench` — 새로고침이 실패해 `Some(Err)`가 되면 모든 폼이 언마운트되어 초안이 사라진다 — 일시적 읽기 실패에서만 생기고, 권한 상실로 인한 실패에서는 보호 상태를 지우는 것이 맞다(EXPERIENCE Access denied). 마지막 성공 데이터를 따로 보관하는 상태와 분기가 필요하고 일상 사용에서 만나기 어려워 받아들이지 않는다.
  - `[medium]` `[patch]` `crates/web/src/workbench.rs` 제출 오류 처리 — 응답 유실 같은 전송 실패에서도 "Not committed"를 보여, 실제로 commit된 쓰기를 실패로 알린다(e2e 응답 유실 경로가 이 경우) — 오류 분기가 모든 `ServerFnError`를 같은 문구로 다루는 것을 확인. 적용한 수정: `ServerFnError::ServerError`만 확정된 거절로 다루고("not found"는 "Topic unavailable", 그 밖은 "Not committed: …"), 나머지 variant는 "Outcome unknown: … submit again to confirm (the same request is reused)."로 알린다. 문자열 포함 검사로 하던 conflict 분기는 없앴다. 재검증: workspace test 420 passed, clippy·fmt·license·`xtask verify` 통과, PG 4개·`seed_rerun` 통과, conformance 동일, 새 bundle·test-kit 서버로 Playwright 전체 suite 두 번 연속 7 passed.

## Design Notes

이벤트(모두 `schema_version: 1`, 본문은 `ContentRef`):

```rust
// topic stream
TopicPurposeRevised { topic_id, purpose /* same id, next version */, reason, revised_by }
TopicInvariantProposed { topic_id, invariant_id, statement, source, applicability, proposed_by }
TopicInvariantRevised { topic_id, invariant_id, statement, source, applicability, reason, revised_by }
// material stream (stream id = material_id)
MaterialRegistered { material_id, topic_id, title, body, original_location: Option<_>, source_revision: Option<_>,
    authored_at_micros: Option<i64>, audience: MaterialAudience /* TopicMembers | Registrant */, registered_by }
// claim stream (stream id = claim_id)
ClaimRecorded { claim_id, topic_id, body, form /* Claim | Opinion | Insight */, state: EpistemicState,
    evidence: Vec<MaterialCitation { material_id, version }>, condition: Option<_>, scope: Option<_>, review_result: Option<_>, contributor }
ClaimReviewed { claim_id, topic_id, state, evidence, condition: Option<_> /* new confirmation condition, if given */, result, reviewer }
ClaimRelated { claim_id /* from */, topic_id, related_claim_id /* to */, kind /* DependsOn | Disputes */, recorded_by }
```

- expected version: 사안 쓰기는 사안 stream이다. 자료 등록은 사안 stream(읽기)과 새 자료 stream(0)이다. 주장 기록·검토는 사안 stream, 주장 stream, 인용한 자료 stream 각각이다. 관계는 사안 stream과 두 주장 stream이다. 판정 뒤 구성원이나 대상이 바뀌면 `Conflict`다.
- 인용: 기록자에 대한 `AccessService` Evidence 판정이 Allow인 같은 사안 자료만 인용한다. 거부·없음·다른 사안은 같은 오류다. 자기 자신이 아닌 의존 순환은 막지 않는다(EXPERIENCE relation-list는 그래프 모양을 요구하지 않는다). entry 11의 전파는 방문 집합을 쓴다.
- 작업면 읽기: port는 한 읽기 snapshot에서 사안 접근 사실, 판정 위치, 자료·주장·관계·불변 조건·관련 구성원 후보를 준다(본문 없이 ref·소유자·공개 범위). service는 사안 판정 → 자료별 Evidence 판정(거부 자료는 버림) → 주장 인용을 허용 목록과 거부 개수로 나눔 → 허용된 ref의 본문만 읽음 → 사안 재판정 → 요약 조립 순서로 만든다. 요약의 접근 한계는 보이는 주장들이 인용한 거부 자료의 고유 개수다.
- 요약의 현재 판단은 의존 관계의 출발 주장이다. 전제가 조건부 가정이면 "depends on an unverified conditional assumption", if 전제면 "depends on an if-premise (not adopted as true)"를 전제 링크와 함께 붙인다. 다음 행동은 실제로 있는 행동만 보인다(근거 등록, 주장 기록, AI에게 비공개로 묻기, 확인 조건이 남은 조건부 가정 검토).
- 헤더: 제목, 목적과 목적 version, 사안 version(사안 stream head), 관련 구성원 handle과 이유, 읽은 시각(UTC, `ClockPort`). 전역 ledger 위치는 노출하지 않는다(AD-15).
- 낡은 화면에서의 덮어쓰기 금지(EXPERIENCE Interaction Primitives: 충돌이 보이면 버전 차이를 비교해 명시적으로 해결하기 전 덮어쓰지 않는다): 기존 값을 대체하는 편집 명령은 사용자가 본 version을 wire 요청에 담고, handler는 snapshot의 현재 값과 다르면 아무것도 쓰지 않고 `Conflict`를 낸다. 목적 갱신은 본 `purpose_version`, 불변 조건 수정은 그 불변 조건의 version(제안 1, 수정마다 +1; `InvariantWire.version`), 주장 검토는 그 주장의 검토 version(기록 1, 검토마다 +1; `ClaimWire.version`; 관계 추가는 올리지 않는다)이다. 화면은 본 version을 보내고, `Conflict`이면 입력을 유지한 채 "changed since you loaded it; reload to compare"를 보인다. 추가만 하는 명령(자료 등록, 불변 조건 제안, 주장 기록, 관계)은 이 version이 없다.
- 주장 검토는 새 확인 조건을 함께 받을 수 있다. 검토 결과 상태가 조건부 가정이면 이번에 준 조건이나 이미 있는 조건 중 하나가 있어야 한다. 조건을 주면 그 주장의 현재 조건이 된다(이전 조건은 이력에 남는다). 검토 폼은 확인 조건 입력을 보인다.
- 뷰 전환은 탐색 내용을 지우지 않는다: 공식 뷰를 고르면 탐색 영역을 숨기기만(`hidden`) 하고 폼·입력·선택한 근거·재시도 command ID는 그대로 유지한다.

## Verification

**Commands:** (모두 `. "$HOME/.cargo/env"` 뒤에 실행)
- `cargo test --workspace` -- expected: 통과(PG 테스트 ignored)
- `cargo clippy --workspace -- -D warnings && cargo fmt --check && cargo xtask check-license-headers && cargo xtask verify` -- expected: 통과
- `DATABASE_URL=postgres://ideapot:ideapot@127.0.0.1:5432/ideapot cargo test -p ideapot-adapters --features pg --test pg_workbench --test pg_tracer --test pg_ai_session --test pg_access_upgrade -- --ignored`와 같은 `DATABASE_URL`로 `cargo test -p ideapot-cli --test seed_rerun -- --ignored` -- expected: 통과
- `DATABASE_URL=postgres://ideapot:ideapot@127.0.0.1:5432/ideapot cargo xtask conformance` -- expected: 두 backend 통과, transcript 동일
- `dx bundle --platform web --package ideapot-server --features web --out-dir <dist>`, `cargo build -p ideapot-server --features test-kit`과 `cargo build -p ideapot-cli`(산출물은 `${CARGO_TARGET_DIR:-target}/debug/`), 임시 DB를 그 CLI로 `migrate`한 뒤 `<dist>`에서 test-kit 서버를 실행(`DATABASE_URL`·`PG*`·`CURSOR_KEY`·`IDEAPOT_QUESTION_LIMIT`·`OPENAI_MODEL=gpt-6-luna`·`AI_TEST_SCENARIO=fixed-answer`)하고 같은 DB·`CURSOR_KEY`·`TRACER_OWNER_PASSWORD`·`TRACER_OBSERVER_PASSWORD`로 `PLAYWRIGHT_BASE_URL=http://127.0.0.1:8080 IDEAPOT_CLI="${CARGO_TARGET_DIR:-$PWD/target}/debug/ideapot-cli" npx --prefix e2e playwright test --config=e2e/playwright.config.ts` -- expected: `topic-workbench`·`access-boundary`·`ai-session`·`tracer` 통과

**Manual checks (if no CLI):**
- Docker가 없으면 compose e2e profile은 검증하지 않았다고 보고한다.

## Auto Run Result

**Summary:** `/topic/:id` is now the S-02 topic workbench. Members can revise the purpose (with a reason) and propose or revise invariants (source, applicability, change reason; status Proposed). They can register `.md` materials with an explicit **Topic members**/**Only me** audience and optional provenance. They can record claims in the four verification states, review them with history and an optional new confirmation condition, and connect claims with directed depends-on/disputes relations. The page offers an exploration view and an honest empty official view. A deterministic core summary keeps conditional premises, unresolved disputes, uncertainty, and inaccessible-evidence counts. Every read is judged by `AccessService`. Other members' private materials leak neither metadata nor IDs. Replacing edits carry the version the draft was based on and fail with `Conflict` when stale. S-03 asks use the current purpose. The `topic`, new `source`, and new `claim` domain modules emit seven new canonical events through the AD-2 commit path.

**Files changed:**
- `crates/domain/src/{topic,source,claim,access,lib}.rs`: purpose and invariant events, material registration, claim record/review/relate decisions and folds, topic-version folding for the new topic events.
- `crates/domain/src/{artifact/mod,comment,constitution/mod,substrate/mod}.rs`, `crates/application/src/{projections/*,services/anchoring,services/round_opening}.rs`, `crates/domain/tests/round_opened_golden.rs`: explicit arms for the new `DomainEvent` variants.
- `crates/domain/tests/{workbench,workbench_golden}.rs`, `crates/domain/tests/golden/workbench_*.canonical.hex`: decision tests and frozen canonical bytes.
- `crates/application/src/ports/{workbench,mod}.rs`, `src/services/{workbench,mod}.rs`, `src/lib.rs`: `WorkbenchReadPort` snapshot, command handler, authorized read service, deterministic summary.
- `crates/application/src/services/ai_session.rs`: S-03 questions use the current topic title and purpose refs.
- `crates/application/src/testkit/commit_memory.rs`: memory `WorkbenchReadPort` and account handles.
- `crates/application/tests/workbench.rs`: I/O matrix, summary, stale-version, review-condition, and AI-after-revision scenarios.
- `migrations/0012_topic_workbench.sql`: material/claim stream → topic index.
- `crates/adapters/src/{event_wire.rs,pg/ledger.rs,pg/topic_store.rs}`, `crates/adapters/Cargo.toml`: event wire and reconstruction, index maintenance in commit and catch-up, one-transaction workbench snapshot, real topic stream head as access version, current-purpose `topic_content`.
- `crates/adapters/tests/{pg_workbench,pg_access_upgrade}.rs`: PG regression (rebuild, privacy, idempotency, stale conflicts, AI and membership after a purpose revision), upgrade test applies migrations through 0012 before its command.
- `crates/wire/src/{workbench,lib}.rs`: workbench DTOs carrying only authorized values.
- `crates/web/src/{workbench,routes,app_state,lib}.rs`, `crates/server/src/main.rs`: S-02 UI and server functions above the unchanged S-03 panel, composition.
- `crates/server/tests/{topic_workbench_access,topic_detail_access}.rs`: server-function no-leak, validation, retry regression, constructor update.
- `e2e/topic-workbench.spec.ts`, `e2e/playwright.config.ts`: two-account browser verification registered in `testMatch`.
- `README.md`: S-02 behavior and e2e instructions.

**Review findings:** Loop 0 quick review returned 3 medium findings. Two routed to bad_plan (stale replacing edits, review condition), so the plan was amended and the code re-derived. The third (official view unmounting drafts) was carried into that amendment. Loop 1 quick review returned 2 medium findings, both patched: draft-based version pinning, and confirmed-rejection vs unknown-outcome feedback. It returned 1 low finding, rejected: a refresh failure unmounts drafts; this is rare and transient, revocation must clear protected state anyway, and the fix needs new state and branches. Deferred: none. Patched this pass: high 0, medium 2, low 0.

**Follow-up review recommendation:** `true`. This first pass patched two medium entries. Named unverified risk: no automated test covers the client-side `draft_version` pin across a refresh. Two paths are untested: a draft started on v1, then an unrelated commit refreshes the page, and the submit must return Conflict; and a lost response followed by a refresh, where the retry must reuse the same command ID. Server-side stale checks and the unknown-outcome message mapping are covered.

**Verification (final tree, after `. "$HOME/.cargo/env"`; `CARGO_TARGET_DIR=/mnt/build/cargo`):**
- `cargo test --workspace`: 420 passed, 0 failed, 22 ignored.
- `cargo clippy --workspace -- -D warnings && cargo fmt --check && cargo xtask check-license-headers && cargo xtask verify`: passed (`license-header-check: PASS`, `ALL GUARDS PASSED`).
- `DATABASE_URL=postgres://ideapot:ideapot@127.0.0.1:5432/ideapot`: `pg_workbench`, `pg_tracer`, `pg_ai_session`, `pg_access_upgrade`, and `seed_rerun` each 1 passed. `cargo xtask conformance` passed on both backends with identical transcripts.
- Native e2e: `dx bundle`, test-kit server, and fresh temporary DB `ideapot_e2e_s02` migrated through 0012. The full Playwright suite ran twice in a row with 7 passed each time (`topic-workbench`, `access-boundary`, `ai-session`, `tracer` ×4). `topic-workbench` also passed with `--repeat-each=3`. I inspected the member's S-02 visually in Chromium: summary sections, named claim links, claims, relations, forms, and the S-03 panel below.

**Residual risks:** Docker was unavailable, so the compose e2e profile and testcontainers were not run. The draft-version pin noted above is unverified by tests. The workbench read rebuilds from ledger events on every request, which is fine at demo scale and unmeasured beyond it. A transient refresh failure discards unsaved drafts (rejected low finding). The loop-0 implementation remains in `git stash` (`1.5 loop-0 implementation …`) and `/tmp/ideapot-1.5-loop0-implementation.patch` for audit.
