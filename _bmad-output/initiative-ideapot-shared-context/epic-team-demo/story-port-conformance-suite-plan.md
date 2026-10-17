---
title: '영속화 port 계약과 conformance suite'
type: 'feature'
ticket: '4'
created: '2026-10-16'
status: done
baseline_revision: '994a539766361103cc470edcfd02d29ea924a955'
route: 'full'
route_source: 'auto'
risk: 'medium'
review: 'quick'
review_source: 'pinned'
lenses_ran: [quick]
review_loop_iteration: 2
context:
  - '{project-root}/CONVENTIONS.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/architecture-ideapot-shared-context/architecture-ideapot-shared-context.md'
---

<frozen-after-approval reason="human-owned intent — do not modify unless human renegotiates">

## Intent

**Problem:** AD-12의 영속화 port는 PostgreSQL adapter와 메모리 fake가 따로 자랐고, 둘이 같은 의미임을 보이는 공통 suite와 `ProjectionStorePort`가 없다. 이미 어긋난다: 메모리 fake는 중복 expected-stream 항목을 받아들이고 batch 안 중복 content 참조를 덮어쓰지만 PostgreSQL은 거부하거나 `Storage` 오류를 낸다. 메모리 fake는 stream·전역 읽기도 구현하지 않는다.

**Approach:** `application` test-kit에 backend 중립 persistence conformance suite를 두고, 계약의 빈 곳(`ProjectionStorePort`, 메모리 reader·content 읽기, parity 결함)을 채워 메모리 fake와 PostgreSQL adapter가 같은 시나리오를 통과하게 한다. `cargo xtask conformance`는 두 backend를 실행해 둘 다 통과하고 정규화 결과가 같을 때만 성공한다.

## Boundaries & Constraints

**Always:**
- 계약(clean cutover, 별칭 없음): 신규 `ports/persistence.rs`에 `PortError { Conflict, NotFound, Unavailable(String), Denied }`(Consistency Conventions의 오류 계열 그대로), `ports/topic.rs`에서 옮긴 `CommitPort`·`ContentStorePort`와 batch 타입, 신규 `ProjectionStorePort`를 둔다. `LedgerReaderPort`는 stream 버전 순 읽기와 전역 위치 순 읽기(`load_events_after_global`, `RealtimeEventReaderPort`에서 이동)를 모두 갖고 `PortError`를 돌려준다. `TopicCommitError`·`LedgerReadError`·`RealtimeReadError`·`RealtimeEventReaderPort`는 삭제하고 모든 호출자·구현자를 옮긴다. 이 정리는 오류 이름·trait 위치·위치 타입만 바꾼다. 동작 변화는 아래 `PortError` 사용 규칙이 정한 오류 mapping뿐이다.
- `PortError` 사용 규칙: `Conflict` = 기대 버전·checkpoint 불일치, 같은 key 다른 digest, 이미 있는 content 버전(실제 동시 쓰기에서 생김). `Unavailable` = 저장소가 요청을 처리하지 못함. handler 버그인 잘못된 batch(같은 stream expected 두 번, expected 없는 stream의 이벤트, batch 안 같은 content 참조 두 번)도 여기다. 사용자에게 "현재 상태와 충돌"로 보이면 EXPERIENCE Error 상태(원인·실패 범위를 구체화)와 동시 편집 규칙(버전 차이를 비교해 해결)을 어긴다. `Denied` = backend가 권한으로 거부(PG SQLSTATE `42501`). AD-8 판정을 대신하지 않는다. `NotFound` = 존재해야 하는 대상을 가리킨 연산의 부재다. 네 port는 부재를 `Option`·빈 결과·버전 0으로 표현하므로 이 스토리에서 내는 곳은 없다. 호출자는 네 variant를 모두 명시적으로 mapping하고 wildcard로 삼키지 않는다.
- ledger 위치는 `kernel`의 `LedgerPosition`(u64 newtype, 0 = 첫 이벤트 전) 하나로 표현한다(아키텍처 계층표: ledger 위치는 kernel primitive). 같은 개념이 지금 `i64`(receipt·권한 판정 위치)와 `u64`(전역 읽기 cursor)로 갈라져 있다. 대상: `CommitReceipt` 위치, `SequencedEvent`·`ReplayBatch`, `ProjectionStorePort` checkpoint, `TopicAccessSnapshot`·`AiSessionView`의 `authorization_position`, `current_data_processing`의 위치. DB 컬럼은 BIGINT 그대로이며 adapter가 검사하는 변환을 한다(음수·overflow → `Unavailable`). 이미 저장된 receipt도 그대로 읽힌다. legacy `AppendResult`·change-feed·delivery-fault cursor는 경계에서 변환만 한다.
- 시나리오는 위치·cursor token·UUID의 실제 값이 아니라 결과 종류와 순서 관계만 단언한다. 전역 위치의 빈 번호는 허용한다. 각 backend 실행은 정규화 transcript를 내고 두 transcript는 바이트 동일해야 한다.
- `ProjectionStorePort`(AD-5): 버전은 `(generation, checkpoint)`이고 게시 이력이 없으면 `(0, 0)`이다. 읽기는 버전과 요청한 key의 상태를 한 snapshot으로 준다. 게시는 기대 버전과 저장 버전이 같을 때만 원자적으로 적용된다. 증분 게시는 같은 generation을 유지하고 checkpoint가 엄격히 커야 하며(같으면 `Conflict`), key별 `Put`·`Remove`를 적용한다. 재생성 게시는 generation + 1, checkpoint는 같거나 크고, 상태 전체를 교체한다. 새 ledger 입력 없이 상태를 바꾸려면 재생성 게시를 쓴다. 그래서 성공한 게시는 언제나 버전을 바꾸고, 같은 기대 버전의 동시 게시는 정확히 하나만 성공한다. 그 밖의 경우는 `Conflict`이며 아무것도 쓰지 않고, 낡은 checkpoint가 새것을 덮지 않는다. 재생성 결과의 입력·권한 판정 위치 기록(AD-5)은 상태 내용으로 소유 모듈이 담는다. Turso adapter(epic 2)가 이 계약을 그대로 구현하므로 나중에 시그니처를 바꾸지 않게 지금 고정한다.
- PostgreSQL 장애 주입은 테스트 harness가 DB 안(트리거 등)에서 한다. 운영 코드·composition root에 장애 hook이나 테스트 설정을 넣지 않는다.
- 보존: `PgTopicStore`의 READ COMMITTED + 전역 advisory barrier, scoped idempotency·command guard, 1.2/1.3 projection 갱신과 AccessService 경로, 기존 테스트 결과.
- 새 스키마는 `migrations/0011_*.sql`이다.
- PG suite는 AD Stack 핀인 PostgreSQL 18.6에서만 돈다: testcontainers는 `postgres:18.6-alpine`을 명시하고(`testcontainers-modules 0.11.6` 기본 tag는 `11-alpine`), `DATABASE_URL` 서버도 `server_version`이 18.6이 아니면 시나리오 전에 실패한다.
- 이벤트 식별은 `(stream_id, stream_version)`과 전역 위치로만 한다. `event_id`(`kernel::hashchain::EventId = u64`, 프로세스마다 0부터 세는 값, deferred-work 첫 항목)는 suite 단언·정규화에 쓰지 않는다.
- 모든 `events` 쓰기와 전역 읽기는 같은 순서 장벽을 공유한다(PG: `ledger.rs:157,430`, `topic_store.rs:158,700`). 새 쓰기 경로도 따라야 하며, suite의 전역 읽기 단조성 시나리오가 이를 고정한다(AD-15 cursor가 의존).
- `Unavailable`은 재시도 신호가 아니다. 오류 이전 뒤에도 새 재시도 loop를 만들지 않는다.

**Never:** content 삭제와 AD-12 삭제 시나리오(roadmap epic 8 `epic-audit-and-deletion`), `ContentStorePort` 첨부 업로드 예약과 `BlobStorePort`(epic 3 `epic-inputs-and-change`), Turso adapter와 PG UUID 컬럼의 text 표기 전환(epic 2 `epic-backend-parity`), 지속적 UUIDv7 event identity와 AD-7 causation/correlation envelope(이벤트 hash 원상과 golden을 바꾸므로 entry 11 이전의 별도 ticket). 이것들은 이 스토리에서 하지 않는다. 기존 topic·access·AI projection을 `ProjectionStorePort`로 옮기지 않고, daemon 재생성 job을 만들지 않는다. legacy `LedgerWriterPort`·`LedgerWriteError`·`AppendResult`·legacy comment projection port, artifact/comment 경로의 동작, migration 0001–0010, `crates/positive-controls/*`, 저장된 이벤트 바이트·golden, Rust·SQLx 버전 핀은 바꾸지 않는다.

**Decisions (사용자, 2026-10-16):** (1) 계획이 1600 토큰을 넘어도 한 계획으로 유지한다(Keep). (2) `ProjectionStorePort`는 범용 keyed 상태 + 버전 CAS 저장소이며 지금 소비자는 suite뿐이다. 기존 projection 통합은 entry 8 대상으로 deferred-work에 남긴다. (3) 오류·port 이름은 이 스토리에서 전체 정리한다(위 계약 항목). (4) 로컬 증거는 `DATABASE_URL`(devcontainer PostgreSQL 18.6)로 같은 `cargo xtask conformance`를 돌린다. testcontainers 경로는 새 CI job에서만 돌며 로컬 미검증으로 보고한다. (5) 기술 결정의 기준은 장기 정확성이다: PRD·spec을 엄격히 따르고, 아키텍처 drift를 바로잡고, 기존 계약을 지키고, 요구 공백은 roadmap 의도에 맞춰 채운다. 이 기준에 따른 preflight 합의가 위의 `PortError` 네 variant와 사용 규칙, `LedgerPosition`, `ProjectionStorePort` 버전 CAS와 key 제거, Never의 roadmap 배정이다. (6) 리뷰 intent gap 해소: 증분 게시는 checkpoint를 엄격히 전진시켜야 한다. 같은 checkpoint에서의 상태 변경은 재생성 게시로만 한다. 같은 버전으로 남는 게시를 허용하면 동시 게시가 서로를 덮어쓰기 때문이다.

## I/O & Edge-Case Matrix

| Scenario | Input / State | Expected Output / Behavior | Error Handling |
|----------|--------------|---------------------------|----------------|
| 다중 stream commit | A·B 이벤트 + 읽기 전용 C, expected version 모두 일치 | 한 batch commit, batch 안 위치 엄격 증가, 반환 직후 stream·전역·content 읽기에 반영 | — |
| 버전 하나 불일치 | 위와 같되 C가 낡음 | 아무것도 commit 안 됨 | `Conflict` |
| 잘못된 batch | 같은 stream expected 두 번 / expected 없는 stream 이벤트 / batch 안 같은 content 참조 두 번 | 아무것도 commit 안 됨 | 두 backend 모두 `Unavailable` |
| 이미 있는 content 버전 | 다른 batch가 먼저 쓴 `(content_id, version)`을 다시 씀 | 아무것도 commit 안 됨 | `Conflict` |
| 같은 버전 동시 commit | N개가 같은 expected version으로 동시 commit | 정확히 하나 성공 | 나머지 `Conflict` |
| 다른 stream 동시 commit | N개 batch 동시 | 모두 성공, batch끼리 위치가 섞이지 않고 전역 순서와 stream 버전 순서가 일치 | — |
| 응답 유실 후 재시도 | commit 후 receipt를 버리고, 다른 batch가 같은 stream을 전진시킨 뒤 같은 key·digest로 다시 commit | 원래 receipt(receipt 조회가 버전 검사보다 먼저), 이벤트 수 불변 | — |
| 같은 key 다른 digest | 재commit | 상태 불변 | `Conflict` |
| 동시 중복 제출 | 같은 key·digest N개 동시 | batch 하나, 모든 호출이 같은 receipt | — |
| 단계별 장애 | content 쓰기 / 첫 이벤트 뒤 / projection 갱신 / idempotency 기록 / transaction commit 시점 실패 | 어떤 읽기에도 batch 흔적 없음, 이후 같은 batch 정상 commit | `Unavailable` |
| 읽기 snapshot | commit과 동시에 전역·stream 읽기 반복 | 모든 읽기가 batch 전부 또는 전무, `validate_gap_free` 통과 | — |
| 전역 읽기 단조성 | 동시 commit 중 cursor를 이어 가며 전역 읽기 반복 | watermark W를 본 뒤 W 이하 위치의 새 이벤트가 나타나지 않음(빈 번호는 계속 빔) | — |
| head 너머 cursor | `after_cursor` > head | 이벤트 없음, watermark = head(두 backend 동일) | — |
| projection 증분 게시 | 기대 버전 일치 / 불일치 / 같거나 낮은 checkpoint / 같은 기대값 동시 게시(첫 게시 포함) | 기대 버전이 맞고 checkpoint가 커질 때만 `Put`·`Remove`와 버전을 함께 적용, 동시 게시는 정확히 하나, 같은 snapshot으로 읽힘 | `Conflict`, 상태 불변 |
| projection 재생성 게시 | 기대 `(g, c)`에 `(g+1, c' ≥ c)`로 전체 상태 / 낡은 generation 기대로 게시 / `c' < c` | 첫째만 상태 전체 교체, 이전 key는 사라짐 | 나머지 `Conflict`, 상태 불변 |
| 게시 이력 없는 projection 읽기 | 처음 보는 이름 | 버전 `(0, 0)`, 상태 없음 | — |
| command guard | 같은 key 두 guard / 다른 key | 같은 key는 첫 guard drop까지 대기, 다른 key는 즉시 | — |

</frozen-after-approval>

## Code Map

- `crates/application/src/ports/topic.rs:9-125` -- `ContentWrite`, `ExpectedStreamVersion`, `IdempotencyKey/Record`, `CommitBatch`, `CommitReceipt{sequence_numbers: Vec<i64>, cursor_tokens}`, `TopicCommitError{Conflict, Storage}`, `CommandExecutionGuard`, `CommitPort`, `ContentStorePort::get` → `ports/persistence.rs`로 이동(`Storage` → `Unavailable`). `TopicListItem`·`TopicListPort`·`TopicOpenResult`는 남는다. 재export는 `ports/mod.rs:56-60`, `lib.rs:101-105`뿐(`ports::topic::` 경로 사용처 없음).
- `crates/application/src/ports/ledger.rs:30-85,138-152`, `ports/realtime.rs:173-195` -- `LedgerReadError`·`RealtimeReadError`(둘 다 `Storage(String)`만)와 두 reader trait. `EventScope`·`SequencedEvent`·`ReplayBatch`·`validate_gap_free`는 `realtime.rs`에 그대로(SSE가 `ports::realtime::` 경로로 import). `LedgerWriterPort`·`LedgerWriteError`는 그대로.
- 위치 타입 이전 대상(`LedgerPosition`): `kernel/src/lib.rs`(신규 primitive), `ports/{topic,realtime,access,ai_session}.rs`의 위치 필드(`topic.rs:71`, `realtime.rs:25,32-33`, `access.rs:13`, `ai_session.rs:60,84`), 그 값을 쓰는 `services/{access,ai_session,context_assembler}.rs`, `server/src/sse/mod.rs`, `adapters/src/pg/{ledger,topic_store}.rs`(BIGINT·`BIGINT[]` receipt 변환), 관련 테스트(`adapters/tests/{changefeed,pg_access_upgrade,pg_ai_session,pg_ledger,pg_tracer}.rs` 등; `git grep -l -E 'authorization_position|sequence_numbers|after_cursor|SequencedEvent'`). legacy `ports/ledger.rs:22` `AppendResult.sequence_numbers`와 `change_feed.rs:5`·`delivery_fault.rs:4` cursor는 바꾸지 않는다.
- 오류 이전 대상(`TopicCommitError`): `ports/{access,ai_session,mod}.rs`, `lib.rs`, `services/{access,ai_session,topic_membership,topic_opening}.rs`, `testkit/commit_memory.rs`, `tests/{ai_session,topic_opening}.rs`, `adapters/src/pg/topic_store.rs`, `server/tests/topic_detail_access.rs`.
- reader 통합 대상: `adapters/src/pg/ledger.rs:389,407`(`PgLedgerReader` 두 impl 병합), `testkit/fakes.rs:243,292`(`InMemoryLedgerReader` 병합), `testkit/realtime_reader_stub.rs:53`(`ScriptedRealtimeEventReader`가 stream 읽기도 구현), `services/{artifact_handler,command_handler,comment_handler,round_opening}.rs`(`LedgerReadError` mapping), `server/src/sse/mod.rs:13,96-339`(`dyn RealtimeEventReaderPort` → `dyn LedgerReaderPort`)와 server composition, `tests/realtime_event_reader.rs`, `adapters/tests/pg_ledger.rs`. 오류 match만 영향: `web/src/app_state.rs:10,22`, `xtask/src/main.rs:1131`, `xtask/tests/{determinism,projection}_two_pole.rs`.
- `crates/application/src/ports/projection.rs` -- legacy comment projection port; 재사용·변경 금지. 신규 port는 별도 모듈.
- `crates/application/src/testkit/commit_memory.rs:22-160` -- "메모리 fake" `MemoryCommitPort`. 결함: 중복 expected 허용(106-116), batch 안 중복 content 덮어쓰기(125-149), reader·content·projection 미구현, 장애 단계 없음. 여기에 확장; `events()/content()/event_count()`와 `AccessReadPort` 구현(1.2/1.3 테스트 사용)은 유지.
- `crates/application/src/testkit/conformance/{mod.rs,ledger.rs:66-76}` -- suite 배치 패턴. testkit은 `lib.rs:6-12`에서 무조건 공개.
- `crates/adapters/src/pg/topic_store.rs:140-471` -- PG commit: barrier(149-161), receipt 조회(163-179), expected 검사(181-233; 중복 expected·미선언 stream은 지금 `Conflict` → `Unavailable`), `topic_content` insert(234-242), events insert + in-tx projection 갱신(244-441), receipt insert(~447-471). `storage_error`(993-995)가 모든 오류를 `Storage`로 바꾼다 → 다른 batch가 먼저 쓴 content 버전의 unique 위반(23505)은 `Conflict`, batch 안 중복 content는 insert 전에 `Unavailable`, `42501`은 `Denied`.
- `crates/adapters/src/pg/ledger.rs:56-70` -- `PgLedgerReader::new(pool)`(전역 읽기는 barrier 보호 watermark). 같은 pool로 `PgTopicStore::new(pool, key)`와 조합.
- `crates/adapters/src/pg/projection.rs:27` -- legacy `PgProjectionStore` 이름 점유 → 신규는 `pg/projection_state.rs`의 `PgProjectionStateStore`.
- FK: topic·AI·membership·approval projection이 `accounts`를 참조(`0007:37`, `0009:5,26`, `0010:3-21`). 그 이벤트로 batch를 만들면 PG harness가 suite fixture 계정을 먼저 넣는다(`pg/accounts.rs`); suite는 fixture principal ID를 노출.
- `crates/adapters/tests/pg_tracer.rs:38-99` -- `DATABASE_URL` 또는 testcontainers `Postgres::default()`, 임시 DB, `finish`에서 drop. dev-dep `testcontainers 0.23.3`/`-modules 0.11.6` 기존(`adapters/Cargo.toml:46-53`). 새 `[[test]]`는 `required-features = ["pg"]` + `#[ignore]`(workspace 빌드에서 `pg`가 켜짐).
- `xtask/src/main.rs:14-35,40-56` -- dispatch와 `cargo()`/`assert_status()`; `.cargo/config.toml` alias 기존. `354-389` guard: adapters는 dev 포함 `ideapot-domain` 직접 의존 금지 → domain 타입은 `ideapot_application` 재export로.
- `.github/workflows/ci.yml:71-80` -- job 패턴. `README.md:93-102,232-241` -- 테스트 문서.

## Tasks & Acceptance

**Execution:**
- [ ] `crates/kernel/src/lib.rs` -- `LedgerPosition`(u64 newtype, `Ord`, 0 = 시작 전, 검사하는 i64 변환) -- 위치 primitive
- [ ] `crates/application/src/ports/{persistence.rs,topic.rs,ledger.rs,realtime.rs,mod.rs}`, `src/lib.rs` -- 네 variant `PortError`, 이동한 `CommitPort`·`ContentStorePort`, 신규 `ProjectionStorePort`(버전 `(generation, checkpoint)`, 읽기 snapshot, 증분·재생성 CAS 게시, `Put`/`Remove`), `LedgerReaderPort`에 `load_events_after_global`; 옛 오류·trait 삭제 -- 계약
- [ ] Code Map의 오류 이전·reader 통합·위치 타입 이전 대상 전부 -- 새 이름·오류·`LedgerPosition`으로 옮김; 호출자는 네 variant를 명시적으로 mapping -- clean cutover
- [ ] `crates/application/src/testkit/commit_memory.rs` -- parity 결함 수정, `ContentStorePort`·`LedgerReaderPort`·`ProjectionStorePort` 구현, 단계별 장애 주입(원자적으로 적용) -- 메모리 fake
- [ ] `crates/application/src/testkit/conformance/persistence.rs` (+`mod.rs`) -- harness trait 위 suite, 정규화 transcript 반환 -- 공통 계약
- [ ] `crates/application/tests/persistence_conformance.rs` -- 메모리 실행(multi-thread runtime), `IDEAPOT_CONFORMANCE_REPORT`가 있으면 transcript 기록 -- 메모리 backend
- [ ] `migrations/0011_projection_state.sql`, `crates/adapters/src/pg/projection_state.rs` (+mod) -- PG `ProjectionStorePort` -- PG backend
- [ ] `crates/adapters/src/pg/topic_store.rs` -- `PortError` 사용 규칙대로 오류 mapping(잘못된 batch → `Unavailable`, 기존 content 버전 → `Conflict`, `42501` → `Denied`); suite가 드러낸 parity 결함만 수정 -- parity
- [ ] `crates/adapters/tests/pg_persistence_conformance.rs`, `crates/adapters/Cargo.toml` -- PG harness(트리거 장애 주입, fixture 계정), `#[ignore]` -- PG backend
- [ ] `xtask/src/main.rs` -- `conformance`: 두 실행, 둘 다 통과·transcript 동일해야 0, 다르면 첫 차이 시나리오 출력 -- 실행 명령
- [ ] `.github/workflows/ci.yml` -- `conformance` job(`cargo xtask conformance`, testcontainers) -- AD-12 CI
- [ ] `README.md`, `_bmad-output/initiative-ideapot-shared-context/deferred-work.md` -- 명령 문서; 새 항목(대상 명시): AD-12 삭제 시나리오 → epic 8; 첨부 업로드 예약 → epic 3; PG UUID 컬럼 text 표기 → epic 2; 기존 projection의 `ProjectionStorePort` 통합과 전역 replay의 무제한 `fetch_all`(`pg/ledger.rs:464-498`) → entry 8; 지속 event identity + AD-7 envelope → entry 11 이전 새 ticket(첫 deferred 항목의 "entry 4 suite가 필요" 주장을 1.4는 의존하지 않음으로 바로잡음) -- 기록

**Acceptance Criteria:**
- Given PostgreSQL에 닿을 수 있을 때, when `cargo xtask conformance`, then 두 backend가 모든 시나리오를 통과하고 transcript가 같으며 종료 코드 0이다.
- Given 한쪽 구현만 계약을 어기도록 바꾼 상태(예: 메모리 fake가 중복 expected를 허용), when `cargo xtask conformance`, then 0이 아닌 종료 코드와 어긋난 시나리오 이름이 나온다.
- Given Docker와 `DATABASE_URL`이 없을 때, when `cargo test --workspace`, then PG suite는 ignored이고 메모리 suite를 포함한 workspace가 통과한다.

## Implementation Notes

- 환경(이 devcontainer, Debian trixie): `cargo`는 PATH에 없으므로 `. $HOME/.cargo/env` 뒤에 쓴다(Rust 1.96.0). PostgreSQL 18.6이 `127.0.0.1:5432`에서 실행 중이다(`DATABASE_URL=postgres://ideapot:ideapot@127.0.0.1:5432/ideapot`, superuser라 임시 DB를 만들 수 있다). Docker는 없어서 testcontainers 경로는 실행할 수 없다(Decision 4).

- Implementation decisions: `ProjectionStorePort` exposes keyed snapshot reads and separate incremental/rebuild publication methods; all accept the exact `(generation, checkpoint)` expected and next versions. Existing topic/access/AI projections remain on their original paths.
- Integration surprises fixed before verification: restored the `ContentRef` import after moving persistence types, exported the unified reader at the application root for delivery callers, corrected numeric-conversion error mapping in AI projection updates, and migrated the remaining SSE fixture cursor. Persistence now accepts an empty beyond-head replay, so SSE explicitly retains its existing terminal 204 reset at the delivery boundary instead of depending on persistence rejecting that cursor.
- Verification setup: every command below is run after `. $HOME/.cargo/env`. Initial `cargo check --workspace --all-targets --features ideapot-adapters/pg` failed on the integration issues above; after those fixes it passed. Initial `cargo test --workspace` reached the SSE stale-resume regression and failed (22 server unit tests passed, 1 failed); the delivery-boundary fix above preserves the pre-existing expectation without weakening the test.
- Final `cargo test --workspace` — PASS, exit 0: **398 passed, 0 failed, 21 ignored**, across 93 binary/doc-test result summaries. The memory persistence suite ran and passed; the PostgreSQL persistence suite was ignored in this command.
- `cargo clippy --workspace -- -D warnings && cargo fmt --check && cargo xtask check-license-headers && cargo xtask verify` — PASS, exit 0. Output included `license-header-check: PASS` and `ALL GUARDS PASSED`; expected caught panics from positive-control guards did not fail verification.
- `DATABASE_URL=postgres://ideapot:ideapot@127.0.0.1:5432/ideapot cargo xtask conformance` — PASS, exit 0, both before and after mutation testing: memory **1 passed**, PostgreSQL **1 passed**, and **25 normalized scenario transcript lines** matched byte-for-byte. Final output: `conformance: both backends passed; normalized transcripts identical`.
- `DATABASE_URL=postgres://ideapot:ideapot@127.0.0.1:5432/ideapot cargo test -p ideapot-adapters --features pg --test pg_tracer --test pg_ai_session --test pg_access_upgrade -- --ignored` — PASS, exit 0: **3 passed, 0 failed**, one test in each named target.
- Temporary mutation: replaced duplicate-expected rejection in `MemoryCommitPort::commit` with unconditional insertion, then ran `DATABASE_URL=postgres://ideapot:ideapot@127.0.0.1:5432/ideapot cargo xtask conformance` — expected FAIL, exit **1**, with scenario **`duplicate_expected`** in the panic/command output (memory **0 passed, 1 failed**). Restored the exact validation immediately afterward; no mutation remains.
- Final restored-state compilation/formatting coverage: `cargo check --workspace --all-targets` — PASS; `cargo check --workspace --all-targets --features ideapot-adapters/pg` — PASS (including ignored PG target compilation); `cargo fmt --check` — PASS. These were followed by the final successful two-backend conformance run recorded above.
- Remaining evidence limit: Docker/testcontainers was not executed locally, as agreed in Decision 4. The CI job exercises `postgres:18.6-alpine`; local evidence used the PostgreSQL 18.6 `DATABASE_URL` path. No other implementation or verification item remains incomplete.
- Loop 1 (2026-10-16): the loop-0 notes above describe an implementation that review set aside as an intent gap (Decision 6). That implementation is preserved in the git stash with message `1.4 loop-0 implementation (intent_gap: projection equal-checkpoint CAS)` and in `/tmp/ideapot-1.4-loop0-implementation.patch`. It is not in the working tree. Re-derivation may start from it. Beyond that, it must apply Decision 6 to both backends and the suite, and must resolve the two `patch` rows in the Review Triage Log. Every Verification command then runs again.
- Loop 1 implementation: restored the preserved implementation, then applied Decision 6 to both memory and PostgreSQL: incremental checkpoint must be strictly greater than expected. The port documentation and README now state that unchanged-input state replacement requires a generation-incrementing rebuild. The common suite rejects equal-checkpoint incremental writes on both unpublished and existing projections without changing their snapshots; advancing first/existing publication races still require exactly one winner.
- Loop 1 triage patches: `stale_read_only_stream` now commits C at version 1 before submitting expected version 0 and checks that C remains intact while candidate events, content, and receipt remain absent. Command guard contention now requires a bounded acquisition wait to time out while the first guard is held, followed by successful acquisition after dropping it.
- Loop 1 verification commands all ran after `. "$HOME/.cargo/env"` (the initial unprefixed `cargo test --workspace` returned command-not-found, exit 127). `cargo test --workspace` — PASS, exit 0; memory persistence conformance passed and PostgreSQL persistence conformance remained ignored.
- Loop 1 `cargo clippy --workspace -- -D warnings && cargo fmt --check && cargo xtask check-license-headers && cargo xtask verify` — PASS, exit 0, including `license-header-check: PASS` and `ALL GUARDS PASSED`. The first attempt passed clippy but stopped at fmt for one multiline assertion; formatted that assertion and reran the complete command successfully. Expected caught positive-control panics did not fail the guards.
- Loop 1 `DATABASE_URL=postgres://ideapot:ideapot@127.0.0.1:5432/ideapot cargo xtask conformance` — PASS, exit 0 both before mutation and after restoring it: memory 1 passed, PostgreSQL 1 passed, all 25 normalized scenario transcript lines identical, including `projection_incremental: put_remove strictly_advancing equal_checkpoint_rejected stale_rejected`.
- Loop 1 `DATABASE_URL=postgres://ideapot:ideapot@127.0.0.1:5432/ideapot cargo test -p ideapot-adapters --features pg --test pg_tracer --test pg_ai_session --test pg_access_upgrade -- --ignored` — PASS, exit 0; 3 passed, 0 failed, one per named test target.
- Loop 1 temporary mutation: replaced memory duplicate-expected validation with unconditional insertion and ran `DATABASE_URL=postgres://ideapot:ideapot@127.0.0.1:5432/ideapot cargo xtask conformance` — expected FAIL, exit 1, naming `duplicate_expected` (memory 0 passed, 1 failed). Restored the exact validation immediately afterward; the final successful conformance run above exercised the restored implementation.
- Loop 1 remaining evidence limit: local verification used PostgreSQL 18.6 via `DATABASE_URL`; Docker/testcontainers was not exercised locally, as agreed in Decision 4. The pinned `postgres:18.6-alpine` path remains covered by the CI job configuration. No implementation item remains incomplete.
- Loop 2 (2026-10-16): review set the loop-1 implementation aside as `bad_plan` (Plan Change Log, iteration 2). It is preserved in the git stash with message `1.4 loop-1 implementation (bad_plan: in-flight commit hold)` and in `/tmp/ideapot-1.4-loop1-implementation.patch`. It is not in the working tree. Re-derivation restores it per the Change Log KEEP list. It then adds only the commit-hold harness seam, the in-flight monotonicity/snapshot scenario, and concurrent rebuild coverage (Design Notes). Every Verification command runs again.
- Loop 2 implementation: restored the loop-1 stash as required by KEEP. Added `PersistenceHarness::hold_next_commit_at` and `CommitHold`; memory pauses before the atomic mutex/position assignment, while PostgreSQL pauses in a database trigger behind a separate session's advisory lock and confirms the waiter through `pg_locks`. No production PostgreSQL hook or composition setting was added.
- Loop 2 suite: a held X batch remains invisible to stream reads while Y and global replay R are started; after release, the suite compares all events at or below R's watermark with R's observed prefix and verifies cursor continuation loses nothing. Rebuild publication now races eight distinct full replacement states/next versions from the same expected version, requires one winner/seven conflicts, and checks the winner's entire snapshot. README records both strengthened checks.
- Loop 2 verification (all after `. "$HOME/.cargo/env"`): `cargo test --workspace` — PASS, exit 0, including memory conformance with PostgreSQL conformance ignored. `cargo clippy --workspace -- -D warnings && cargo fmt --check && cargo xtask check-license-headers && cargo xtask verify` — PASS, exit 0, `license-header-check: PASS`, `ALL GUARDS PASSED`; initial fmt-only differences were formatted before rerunning the complete quality command.
- Loop 2 PostgreSQL evidence: `DATABASE_URL=postgres://ideapot:ideapot@127.0.0.1:5432/ideapot cargo xtask conformance` — PASS both before and after mutation testing, each backend 1 passed, all 25 normalized transcript lines byte-identical. The final restored run completed with `conformance: both backends passed; normalized transcripts identical`. The existing `pg_tracer`, `pg_ai_session`, and `pg_access_upgrade` ignored targets were explicitly run with the same DATABASE_URL — PASS, 3 passed, 0 failed.
- Loop 2 mutations: allowing duplicate expected streams made `cargo xtask conformance` fail with exit 1 and `duplicate_expected`. Reserving memory positions before the hold (with committed events retained in position order) made it fail with exit 1 and `global_monotonicity: late event below observed watermark`: R observed Y at positions 4–6 before X at 1–3 committed. Both mutations were fully reverted before the final passing conformance/quality runs.
- Loop 2 evidence limit: Docker/testcontainers was not run locally, per Decision 4; PostgreSQL 18.6 DATABASE_URL was exercised and the CI image remains pinned to `postgres:18.6-alpine`. No implementation item remains incomplete.
- Loop 2 review patch (orchestrator verification, 2026-10-17): the scenario-labeled `expect`s and the `replay(label)` patch to `testkit/conformance/persistence.rs` were re-verified with every Verification command. `cargo test --workspace`: 398 passed, 0 failed, 21 ignored. The clippy/fmt/license/`xtask verify` chain: PASS (`ALL GUARDS PASSED`). `cargo xtask conformance` with the 18.6 `DATABASE_URL`: both backends passed with identical transcripts. `pg_tracer`/`pg_ai_session`/`pg_access_upgrade`: 3 passed. Duplicate-expected mutation: exit 1, `duplicate_expected: CommitReceipt …`. Early-position mutation (memory reserves its position before the hold): exit 1, `snapshot_read: completed gap free: CursorOutOfBounds { previous: 3, cursor: 1 }`; the in-flight scenario fails on the late lower position before reaching its `global_monotonicity` assertion. Both mutations were reverted; the restored tree passes conformance and `cargo fmt --check`.

## Plan Change Log

- Iteration 2 (loop 1 review → bad_plan). Trigger: in `crates/application/src/testkit/conformance/persistence.rs:533-560`, `concurrent_reads` can finish every writer before its first read; memory commits never await. So `snapshot_read` and `global_monotonicity` may never overlap an in-flight commit. The harness design had no way to hold a commit in flight. Amended: Design Notes give the harness `hold_next_commit_at` / `CommitHold`, define the in-flight scenario, and require concurrent rebuild races (patch row). Verification adds a mutation proving the scenario has teeth. Known-bad state avoided: a suite that reports `global_monotonicity: no_late_events` without ever observing an in-flight commit, which would let an adapter without an ordering barrier (epic 2 Turso) pass. KEEP: everything in the loop-1 implementation, i.e. the persistence contract and `PortError` rules, the `LedgerPosition` cutover, the reader/error consolidation, memory fake atomic staging and fault stages, PG `projection_state` CAS with strictly advancing incremental checkpoints, migration 0011, the PG harness (18.6 pin, throwaway databases, trigger faults, fixture accounts), `cargo xtask conformance` with transcript comparison, the CI job, README, deferred-work entries, and the loop-1 suite fixes (seeded stale read-only stream, bounded guard wait, equal-checkpoint rejection). Restore it from the loop-1 stash or patch rather than rewriting it.

## Review Triage Log

- Quick lens (loop 0): 0 high, 3 medium, 0 low, 0 false, 0 maybe-false.
- medium / intent_gap — `crates/adapters/src/pg/projection_state.rs:44-56`, `crates/application/src/testkit/commit_memory.rs:324-340`: an incremental publish with `next == expected` leaves the stored version unchanged, so every concurrent publisher with that expected version succeeds and overwrites the previous one. PG's `UPDATE … WHERE generation = $4 AND checkpoint = $5` still matches after the row-lock wait, and memory still compares equal. The frozen block allows an equal checkpoint and also requires exactly one winner among concurrent publishes, using a `(generation, checkpoint)` version; both cannot hold. The suite only races advancing checkpoints. Escalated to the human; the code was moved to a stash for re-derivation.
- medium / patch — `crates/application/src/testkit/conformance/persistence.rs:236-246`: `stale_read_only_stream` sets C's expected version to 1 on an empty stream, which is a future version, not a stale one. An adapter that accepts stale read-only versions would pass. Smallest fix: commit one event to C first, keep the candidate's expected 0, and assert `Conflict` with C's event preserved and no candidate writes.
- medium / patch — `crates/application/src/testkit/conformance/persistence.rs:446-453`: `started_tx` fires before the second `acquire_command_guard` call, and one `yield_now` plus `!is_finished()` does not prove contention, so a non-exclusive adapter can pass `same_key_waits`. Smallest fix: a bounded wait on the second acquisition must time out while the first guard is held, then the acquisition must complete after the drop.
- Quick lens (loop 1): 0 high, 2 medium, 0 low, 0 false, 0 maybe-false.
- medium / bad_plan — `crates/application/src/testkit/conformance/persistence.rs:533-560`: the eight writers can all finish before the first read; `MemoryCommitPort::commit` runs under one mutex with no await. The loop then reads the completed ledger once and exits on `tasks.iter().all(is_finished)`, still reporting `snapshot_read` and `global_monotonicity`. No commit is guaranteed in flight during a read, so a later-committing lower position is never exercised. The fix needs a new harness capability to hold a commit in flight, which the plan's harness design lacked. Routed to plan amendment and re-derivation.
- medium / patch — `crates/application/src/testkit/conformance/persistence.rs:778-816`: every `publish_rebuild` call is awaited sequentially, so a rebuild that checks the version and then replaces state non-atomically would pass, although the frozen contract requires exactly one winner among same-expected publishes. Today both backends use the atomic CAS (PG `compare_and_swap` row update, memory mutex). Smallest fix: race rebuilds with distinct replacement states, assert one success and `Conflict` for the rest, and check that the final version and full state belong to the winner.
- Quick lens (loop 2): 0 high, 0 medium, 1 low, 0 false, 0 maybe-false.
- low / patch — `crates/application/src/testkit/conformance/persistence.rs:105-110,217-222` and 25 bare `.unwrap()` calls in that file: when an adapter returns an unexpected `Err`, the panic shows only a generic unwrap or the `global read` text plus file and line. The first AC requires the failing scenario's name. Assertion failures already carry it; error returns do not. Direct correction: label each fallible call with its scenario and pass the label into `replay`.

## Design Notes

harness는 시나리오마다 빈 저장소의 port 묶음을 준다(PG는 임시 DB):

```rust
pub struct PersistencePorts { pub commit: Arc<dyn CommitPort>, pub content: Arc<dyn ContentStorePort>,
    pub reader: Arc<dyn LedgerReaderPort>, pub projections: Arc<dyn ProjectionStorePort> }
pub enum CommitStage { ContentWrite, AfterFirstEvent, ProjectionUpdate, IdempotencyRecord, TransactionCommit }
pub struct ProjectionVersion { pub generation: u64, pub checkpoint: LedgerPosition }
pub enum ProjectionWrite { Put { key: String, state: Vec<u8> }, Remove { key: String } }
#[async_trait] pub trait PersistenceHarness { async fn fresh(&self) -> PersistencePorts;
    async fn fail_next_commit_at(&self, stage: CommitStage); fn fixture_principals(&self) -> Vec<Uuid>;
    async fn hold_next_commit_at(&self, stage: CommitStage) -> Box<dyn CommitHold>; }
#[async_trait] pub trait CommitHold: Send { async fn wait_held(&self); fn release(self: Box<Self>); }
```

PG 단계 장애는 해당 테이블의 `BEFORE INSERT` 트리거(`RAISE EXCEPTION`), commit 시점은 `DEFERRABLE INITIALLY DEFERRED` constraint trigger로 낸다. `AfterFirstEvent`는 transaction 밖에서도 값이 남는 sequence 카운터로 두 번째 `events` insert에서 실패시킨다. harness는 한 번 실패시킨 뒤 트리거를 지운다. PG commit 안의 projection 쓰기는 `TopicOpened`·membership·AI 이벤트에서만 일어나므로(`topic_store.rs:291-441`) `ProjectionUpdate` 단계 batch는 `TopicOpened`를 담아야 한다. 그렇지 않으면 PG에서 트리거가 발화하지 않아 transcript가 갈라진다. 메모리 fake의 단계는 같은 순서로 흉내 낸다. transcript 한 줄 예: `concurrent_same_version: ok=1 conflict=N-1`.

suite 강도(리뷰에서 나온 요구): `stale_read_only_stream`은 C에 이벤트를 먼저 commit한 뒤 낡은 expected 0으로 commit해야 한다. 빈 stream에 미래 버전을 주는 것은 낡음이 아니다. command guard 대기는 첫 guard를 쥔 동안 두 번째 획득의 bounded timeout이 만료되는 것으로 증명하고, drop 뒤에 완료됨을 확인한다. projection은 같은 checkpoint의 증분 게시가 `Conflict`이고 상태가 그대로임을 단언한다.

진행 중 commit과 겹치는 읽기(리뷰 loop 1): `snapshot_read`와 `global_monotonicity`는 다음과 같이 실제 진행 중인 commit과 겹쳐야 한다.
- 다음 commit은 hold된 단계에서 멈추고, `CommitHold::wait_held()`는 멈춤이 확인될 때까지 기다리며, `release()`가 풀어 준다.
- PG: 해당 단계 트리거가 harness가 별도 세션에서 쥔 advisory lock을 기다리게 한다. `AfterFirstEvent`에서 멈추면 이미 위치를 받은 transaction이 진행 중으로 남는다. `wait_held`는 `pg_locks`에서 그 lock의 대기자를 확인한다.
- 메모리 fake: 원자 구간에 들어가기 전에 멈춘다. 위치는 원자 구간 안에서 배정되므로 단조성은 구성상 지켜진다.
- 시나리오: stream X의 commit을 `AfterFirstEvent`에서 hold한다. hold 중에 다른 stream Y의 commit과 전역 읽기 R을 시작한 뒤 release한다. 모두 끝나면 R의 watermark에서 cursor를 이어 읽는다. R이 본 watermark 이하 위치의 이벤트가 나중에 새로 나타나지 않아야 하고, 모든 batch는 전부 또는 전무로 보여야 한다.

projection 재생성 게시도 같은 기대 버전으로 서로 다른 상태를 동시에 게시하면 정확히 하나만 성공하고, 최종 버전과 상태 전체가 같은 승자의 것이어야 한다.

legacy gate registry의 `LedgerPortConformance`(`xtask/src/gates/mod.rs:61,82,128`, legacy epic 3 대기)는 건드리지 않는다. CONVENTIONS gate registry는 legacy 참고(D32)이며 이 suite가 그 gate를 대신한다고 주장하지 않는다.

## Verification

**Commands:**
- `cargo test --workspace` -- expected: 통과(PG suite ignored)
- `cargo clippy --workspace -- -D warnings && cargo fmt --check && cargo xtask check-license-headers && cargo xtask verify` -- expected: 통과
- `DATABASE_URL=postgres://ideapot:ideapot@127.0.0.1:5432/ideapot cargo xtask conformance` -- expected: 두 backend 통과, transcript 동일
- `DATABASE_URL=… cargo test -p ideapot-adapters --features pg --test pg_tracer --test pg_ai_session --test pg_access_upgrade -- --ignored` -- expected: 기존 PG 테스트 통과
- 임시 변이(메모리 fake 중복 expected 허용) 후 `cargo xtask conformance` -- expected: 실패와 시나리오 이름; 변이는 되돌린다
- 임시 변이(메모리 fake가 hold 지점 전에 위치를 먼저 배정) 후 `cargo xtask conformance` -- expected: `global_monotonicity` 실패; 변이는 되돌린다

## Code Review

### 2026-10-17

**Code review complete.** 0 `decision-needed`, 11 `patch`, 0 `defer`, 0 rejected.

All four lenses completed: blind-hunter, edge-case-hunter, verification-gap, intent-alignment. The 14 raw findings each received a `medium` verdict before grouping; three duplicate pairs share a root cause, leaving 11 action items. These are conformance-verification defects, not observed failures of the current backend implementations. Verification-gap evidence is accepted as filed under the review workflow.

- [x] [Review][Patch] Assert scoped replay identities and scoped head maps [crates/application/src/testkit/conformance/persistence.rs:214]
  - **medium; raw #1 (blind-hunter), #11 (verification-gap).** A and B each contain two events, but the A-scoped read checks only count and internal gap coherence. Returning B with B's coherent head maps passes and produces the same transcript. Compare the requested stream's ordered event identities and ensure both version maps exclude other streams.
- [x] [Review][Patch] Exercise historical content versions with distinct bodies [crates/application/src/testkit/conformance/persistence.rs:86]
  - **medium; raw #2 (blind-hunter).** The fixture always writes version 1 and body `body`; reads never distinguish two versions of one content ID. A reader returning the latest body regardless of requested version can pass. Commit distinct bodies at versions 1 and 2 of the same ID, then assert both historical reads and an absent version.
- [x] [Review][Patch] Exercise every field of scoped idempotency and command-guard identity [crates/application/src/testkit/conformance/persistence.rs:94]
  - **medium; raw #3 (blind-hunter).** Every batch uses one principal, command type and scope marker; independent guards vary only the UUID at line 528. A backend keying only by UUID passes while conflating unrelated principals/commands/scopes. Reuse a UUID while independently varying each scope field, and verify distinct receipts/effects and independent guard acquisition.
- [x] [Review][Patch] Verify receipt payload and per-event cursor completeness [crates/application/src/testkit/conformance/persistence.rs:155]
  - **medium; raw #4 (blind-hunter).** The initial receipt checks only position count/order; retry assertions compare one backend-generated receipt to another. Consistently empty result bytes or missing cursor entries pass although topic and AI handlers consume them. Assert the submitted result bytes and the per-event cursor correspondence without pinning opaque token values.
- [x] [Review][Patch] Exercise multistream atomicity during faults and overlapping reads [crates/application/src/testkit/conformance/persistence.rs:477]
  - **medium; raw #5 (blind-hunter).** The successful multistream batch is read after completion; injected storage failures and held commits write only one stream. Malformed/stale multistream candidates fail validation before normal publication, so they do not cover a backend that validates upfront but publishes streams separately. Use a valid multistream batch in fault and held-read scenarios and assert no partial batch across global/stream reads.
- [x] [Review][Patch] Exercise requested-key projection filtering [crates/application/src/testkit/conformance/persistence.rs:754]
  - **medium; raw #6 (blind-hunter), #12 (verification-gap).** All reads request `a,b,c`, encompassing every stored key. Returning the entire projection regardless of requested keys passes. With multiple keys stored, assert exact subset, absent-only and empty-key snapshots while preserving the published version.
- [x] [Review][Patch] Verify isolation between projection names [crates/application/src/testkit/conformance/persistence.rs:787]
  - **medium; raw #7 (blind-hunter).** Every projection operation uses `view`; a single shared version/state slot passes while conflating independent projections. Publish two names with overlapping keys and different versions, then verify mutations/rebuilds on one leave the other unchanged.
- [x] [Review][Patch] Verify incremental publication preserves untouched keys [crates/application/src/testkit/conformance/persistence.rs:863]
  - **medium; raw #8 (blind-hunter).** Races overwrite the only key `a`, then the next update removes `a` and adds `b`. Clearing all existing state before every incremental write passes these assertions. Retain an untouched sentinel key through Put/Remove operations and assert its state remains intact.
- [x] [Review][Patch] Match incremental race state to the successful publisher [crates/application/src/testkit/conformance/persistence.rs:843]
  - **medium; raw #9 (blind-hunter), #13 (verification-gap).** Contenders write `[checkpoint,index]`, but collection discards the contender index and final checks inspect only version/count. A rejected contender overwriting the winner's bytes can pass. Retain each contender's identity/result and compare the entire final snapshot to the successful publisher, as the rebuild race already does.
- [x] [Review][Patch] Resume incremental publication after rebuilding [crates/application/src/testkit/conformance/persistence.rs:916]
  - **medium; raw #10 (blind-hunter).** Every successful incremental publication uses generation 0; after rebuilding, only rebuild operations run. Rejecting every incremental update at nonzero generation therefore passes. Publish an advancing incremental update at the rebuilt generation, assert changed and retained state, and reject a stale pre-rebuild generation.
- [x] [Review][Patch] Exercise PostgreSQL permission-denial classification [crates/adapters/src/pg/ledger.rs:573]
  - **medium; raw #14 (verification-gap).** New SQLSTATE `42501` mappings in the ledger, topic and projection adapters have no exercising fixture; injected faults raise `P0001` and expect `Unavailable`. Misclassification can silently turn SSE permission failures from 403 into 500. Add PostgreSQL-specific operations receiving `42501`, assert `Denied`, and verify rollback for failing commits.

#### Verification observed in this review

- `. "$HOME/.cargo/env" && cargo xtask conformance`: memory suite passed, 25 scenario lines; PostgreSQL setup failed because `/var/run/docker.sock` is unavailable. This is an environment limitation, not a backend finding.
- The same command with the plan's local PostgreSQL `DATABASE_URL`: both suites passed (one test each); final output `conformance: both backends passed; normalized transcripts identical`. The PG harness enforces PostgreSQL 18.6 before scenarios.
- No implementation files were changed, no mutations were run, and no additional workspace/lint checks were run in this review.

#### Intent alignment

The implemented surface is the shared port-level contract. Existing projection integration, deletion and upload lifecycle work are explicitly deferred by the approved plan; these are not new findings. Transcript equality records shared assertion outcomes rather than independently normalized observations, so it does not establish behavior outside those assertions. Checked PostgreSQL BIGINT conversion failures are also explicit in the approved plan.

#### Rejected

None.

### Patch completion — 2026-10-17

Applied all 11 approved patches without changing production APIs or backend implementations. The locations above preserve the original review references.

- `crates/application/src/testkit/conformance/persistence.rs`: exact scoped identities/head maps; historical content versions; independently scoped idempotency and guards; complete receipts; multistream fault and held-read batches; keyed/named projection isolation; untouched-state preservation; incremental winner ownership; incremental updates after rebuild.
- `crates/adapters/tests/pg_persistence_conformance.rs`: database-local SQLSTATE `42501` faults exercise content/commit, global ledger read and projection publication through the real adapters. Failed writes leave no partial content, events, receipt or projection version/state; removing each fault permits recovery. These PG-only checks stay outside the shared transcript and inside the existing panic-safe temporary-database cleanup.
- `README.md`: documented the strengthened scenarios and PG-specific permission checks.

#### Final verification

All commands ran after `. "$HOME/.cargo/env"`; PostgreSQL commands used the local `DATABASE_URL` documented in this plan.

- `cargo test --workspace` — PASS; memory persistence conformance runs, PG conformance remains ignored without an explicit invocation.
- `cargo clippy --workspace -- -D warnings && cargo fmt --check && cargo xtask check-license-headers && cargo xtask verify` — PASS; `license-header-check: PASS` and `ALL GUARDS PASSED`. Expected caught positive-control panics did not fail verification.
- `cargo xtask conformance` with PostgreSQL 18.6 — PASS in the final restored state: memory 1 passed, PostgreSQL 1 passed, **30 normalized transcript lines identical**. PG-specific permission/rollback scenarios also ran in that PG test.
- `cargo test -p ideapot-adapters --features pg --test pg_tracer --test pg_ai_session --test pg_access_upgrade -- --ignored` with the same database — PASS; 3 passed, 0 failed.
- Docker/testcontainers remains unverified locally because the Docker socket is unavailable; no new attempt was made after the previously recorded environment failure.

#### Temporary regression proofs

Each mutation below was run separately and then reverted. The ten shared-suite-area mutations failed the memory target with exit 101; the two plan-required mutations failed `cargo xtask conformance` with exit 1; each PostgreSQL mapper mutation failed the PG target with exit 101.

| Temporary nonconforming behavior | Observed failure label |
| --- | --- |
| Return the complement of a requested stream scope | `scoped_read: ordered identities` |
| Read content version 1 regardless of requested version | `content_versions: historical body` |
| Discard scoped identity fields when committing | `idempotency_scope: separate result` |
| Return empty result bytes in receipts | `multi_stream_commit: result bytes` |
| Expose the first stream's event after a multistream failure | `fault_AfterFirstEvent: partial global events` |
| Return all projection keys regardless of requested keys | `projection_keyed: exact subset and shared version` |
| Route every incremental publication to `view` | `projection_names: secondary incremental` |
| Clear all state before incremental writes | `projection_snapshot: state/version split` |
| Let rejected incremental contenders overwrite state | `projection_concurrent: entire snapshot belongs to winner` |
| Reject incremental publications at nonzero generation | `projection_post_rebuild: incremental` |
| Accept duplicate expected streams | `duplicate_expected` |
| Reserve unique positions before the commit hold | `global_monotonicity: late event below observed watermark` |
| Map ledger SQLSTATE `42501` to `Unavailable` | `pg_denied_global_read` |
| Map topic/content SQLSTATE `42501` to `Unavailable` | `pg_denied_content` |
| Map projection SQLSTATE `42501` to `Unavailable` | `pg_denied_projection` |

The namespace mutation initially escaped because only `view` received incremental publications. Added an incremental Put/Remove on `other_view`, verified its exact snapshot and the primary projection's unchanged snapshot, then confirmed the same mutation fails. All temporary mutations were removed; SHA-256 fingerprints of `commit_memory.rs`, `pg/ledger.rs`, `pg/topic_store.rs` and `pg/projection_state.rs` matched their pre-mutation values before final verification. No throwaway source files or production fault hooks remain.
