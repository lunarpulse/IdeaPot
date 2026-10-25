---
title: "Turso 트레이서 스파이크: 0.8.3 검증과 최소 commit·읽기 경로"
type: 'feature'
ticket: '1'
created: '2026-10-24'
status: 'built'
baseline_revision: '1199cd17f9a2a68319e9c6358c2759f61ecb6fd2'
route: 'full'
route_source: 'auto'
risk: 'high'
review: 'quick'
review_source: 'pinned'
review_loop_iteration: 1
lenses_ran: ['quick', 'followup-2026-10-25']
followup_review_recommended: false
context:
  - /home/lunarpulse/dev_ws/IdeaPot/_bmad-output/initiative-ideapot-shared-context/epic-backend-parity/epic-backend-parity.md
warnings: ['oversized']
deferred: []
---

<intent-contract>

## Intent

**Problem:** AD-12/D42가 정한 개발 backend Turso의 adapter가 없어, `turso` 0.8.3(1.0 이전)의 동시 commit·expected-version 충돌·snapshot 읽기·cursor 동작이 이 계약에서 버티는지 아무도 모른다.

**Approach:** `turso` feature로 `TursoCommit`(CommitPort·ContentStorePort 읽기)·`TursoLedger`(LedgerReaderPort)의 1-stream 최소 경로를 만들고, 로컬 파일 DB에서 최소 conformance 조각(커밋 1건·stream 읽기·idempotency 재생)과 엔진 검증 시나리오(동시성·snapshot·cursor)를 통과시켜 go/no-go와 제약을 에픽 Notes에 기록한다.

## Boundaries & Constraints

**Always:** AD-2/AD-12 계약 그대로 — batch는 전부 commit하거나 아무것도(commit·content·idempotency 동시 성공/실패), 버전 불일치는 `PortError::Conflict`로 덮어쓰지 않음; 오류는 `PortError` 계열로 mapping; ID는 소문자 하이픈 TEXT, `recorded_at`은 epoch micros i64, canonical payload 바이트는 수정 없이 저장; commit 순서는 `TursoCommit` 안 in-process `tokio::sync::Mutex` barrier로 직렬화(PG advisory barrier 대응); turso 크레이트 타입(`Value` 등)은 adapter 내 한 지점에서만 다룬다; 로그에는 ID·위치만(본문 금지).

**Never:** 제품 기능·도메인·기존 port 변경 금지(pg는 decode helper 이동만); `ProjectionStorePort`·첨부·BlobStore 금지(entry 5·6·8); `cargo xtask conformance`·CI 연결 금지(entry 5·9); server·cli·daemon composition 연결 금지; SQLx 0.9·PG UUID text 전환 금지(entry 3); multiprocess 주장 금지(MVCC는 거부함 — 단일 프로세스 개발 backend).

## I/O & Edge-Case Matrix

| Scenario | Input / State | Expected Output / Behavior | Error Handling |
|---|---|---|---|
| 최소 경로 | 1-stream batch v0 → commit | receipt: 양수 오름 sequence, event마다 비어있지 않은 고유 cursor token, result_bytes 원문 | 없음 |
| stream 읽기 | commit 후 `load_events`/`load_events_from` | 커밋한 이벤트 순서 그대로 | 없음 |
| 전역 재생 | `load_events_after_global(ZERO, All)` | `validate_gap_free()` 통과, watermark ≥ 마지막 위치 | 없음 |
| idempotency 재생 | 같은 key+digest로 `lookup_idempotent`·재 commit | 원래 receipt 반환, event 수 불변 | 없음 |
| digest 불일치 | 같은 key, 다른 digest | `PortError::Conflict` | Conflict |
| 버전 충돌 | expected ≠ actual | `Conflict`, events·content·idempotency 어느 행도 없음 | Conflict |
| 동시 commit | K개 병렬 `commit`, 같은 stream·같은 expected | 정확히 1개 성공, 나머지 `Conflict`, ledger gap-free | Conflict |
| 재생 중 읽기 | commit 진행 중 전역 재생 | 이전 상태 또는 완전 상태, 부분 관찰 없음 | 없음 |

</intent-contract>

## Code Map

- `crates/application/src/ports/persistence.rs` -- `CommitPort`(acquire_command_guard/lookup_idempotent/commit), `CommitBatch`, `CommitReceipt`, `ContentStorePort`, `PortError`. 계약 원문.
- `crates/application/src/ports/ledger.rs` -- `LedgerReaderPort`(load_events/load_events_from/load_events_after_global→`ReplayBatch`).
- `crates/application/src/ports/realtime.rs` -- `ReplayBatch`·`SequencedEvent`·`validate_gap_free`·`REPLAY_PAGE_LIMIT=256`·`EventScope`.
- `crates/application/src/testkit/commit_memory.rs` -- `MemoryCommitPort`: 검증 순서·오류 매핑의 기준(dup key→receipt/Conflict, 버전→Conflict, 중복 content 참조→Unavailable, tokens `memory:{position}`).
- `crates/adapters/src/pg/topic_store.rs:89-506` -- PG `CommitPort` 구현: advisory barrier → in-tx idempotency 조회 → batch 검증 → `MAX(stream_version)` 대조 → tail hash → content/event INSERT(hash chain `kernel::hashchain::event_hash`) → receipt. 복제할 절차의 원본.
- `crates/adapters/src/pg/ledger.rs:387-580` -- PG reader: barrier 아래 watermark=MAX(sequence_number), 페이지 256, scope 필터, `stream_versions_before/at_watermark`; `:635` `decode_recorded_row`, `:713-1127` event 복원 helpers(이번에 `ledger_codec`으로 이동).
- `crates/adapters/src/pg/cursor.rs` -- `ChaChaCursorToken`(서버 층 토큰; 스파이크에서 안 씀, 참고만).
- `migrations/0001_events.sql`, `migrations/0007_tracer.sql` -- 논리 스키마 원본(events, topic_content, command_idempotency).
- `crates/adapters/Cargo.toml` -- feature·`[[test]] required-features` 패턴(pg 그대로).
- `_bmad-output/initiative-ideapot-shared-context/epic-backend-parity/epic-backend-parity.md` -- Notes에 go/no-go Decision 추가.

## Tasks & Acceptance

**Execution:**
- [ ] `Cargo.toml` -- workspace `[workspace.dependencies]` Database 절에 `turso = { version = "=0.8.3", default-features = false }` 추가(정확 핀, mimalloc 전역 할당자·fts off) -- Stack 고정 버전
- [ ] `crates/adapters/Cargo.toml` -- feature `turso = ["dep:turso", "dep:tokio", "dep:tracing"]`, optional dep 선언, `[[test]] name = "turso_tracer" required-features = ["turso"]` -- pg 패턴
- [ ] `crates/adapters/src/lib.rs` -- `#[cfg(feature = "turso")] pub mod turso;`와 무조건 `pub mod ledger_codec;`(또는 `pub(crate)`) 노출 -- 모듈 게이트
- [ ] `crates/adapters/src/ledger_codec.rs` -- `pg/ledger.rs`의 event 복원부(`reconstruct_event`와 `*_from_json` helpers)를 이동해 pg·turso 공용으로 -- 재사용, pg 동작 무변화
- [ ] `migrations-turso/0001_commit_ledger.sql` -- `events`(sequence_number INTEGER PRIMARY KEY AUTOINCREMENT, stream_id/actor TEXT, payload BLOB, metadata TEXT, event_hash/prev_hash BLOB, recorded_at INTEGER micros, UNIQUE(stream_id,stream_version)), `topic_content`, `command_idempotency`(request_digest BLOB CHECK len=32, sequence_numbers/cursor_tokens JSON TEXT, 4열 PK) -- 논리 스키마는 PG와 동일, 표기는 ID 규약 TEXT
- [ ] `crates/adapters/src/turso/mod.rs` -- 모듈 공개 + `migrate()`(트랜잭션 밖 `execute_batch` DDL — BEGIN CONCURRENT 안에서 DDL 거부됨)와 `busy_timeout` 설정 -- 스키마 적용
- [ ] `crates/adapters/src/turso/commit.rs` -- `TursoCommit`: `tokio::sync::Mutex` commit barrier, `lookup_idempotent`, `commit`(MemoryCommitPort 검증 순서 + PG 절차: hash chain, `INSERT … RETURNING sequence_number`로 위치, tokens `turso:{position}`), `impl ContentStorePort get` -- 최소 쓰기 경로
- [ ] `crates/adapters/src/turso/ledger.rs` -- `TursoLedger`: 세 읽기(전역 재생은 barrier 아래 watermark·페이지 256·`validate_gap_free` 충족 구성, 복원은 `ledger_codec`) -- 최소 읽기 경로
- [ ] `crates/adapters/tests/turso_tracer.rs` -- 임시 파일 DB(`std::env::temp_dir`+UUID, 종료 삭제)에서: 최소 경로·idempotency 재생·digest 불일치·버전 충돌(부분 행 무 검증 포함)·K동시 commit 1성공·재생 중 읽기 무결성, 그리고 엔진 검증 probe(WAL 경합 오류 변종, MVCC opt-in `pragma_update("journal_mode","'mvcc'")` 후 `BEGIN CONCURRENT` 비겹침 성공/겹침 오류 변종, 읽기 snapshot 일관성) — 관찰된 정확 오류 변종을 검증 로그로 출력 -- 티켓 verify
- [ ] `_bmad-output/initiative-ideapot-shared-context/epic-backend-parity/epic-backend-parity.md` -- Notes에 go/no-go `Decision:`(동시 commit·충돌·snapshot·cursor 결과와 제약: 단일 프로세스, MVCC multiprocess 불가, write-write conflict가 문자열 매칭, DDL 제약, docs.rs 빌드 실패·사전-1.0 churn, 핀 근거) 기록. 계약 불달성 발견 시 no-go로 기록하고 거기서 멈춘다(재분할은 사용자 결정) -- 티켓 verify

**Acceptance Criteria:**
- Given 새 로컬 Turso 파일 DB, when 최소 harness가 1-stream batch 1건을 commit하면, then receipt의 sequence_numbers는 양수 오름차순·event마다 고유 비빈 token이고 `load_events`가 커밋한 이벤트와 순서까지 같다.
- Given 커밋된 batch, when `load_events_after_global(LedgerPosition::ZERO, EventScope::All)`로 재생하면, then `validate_gap_free()`가 통과하고 watermark가 마지막 위치 이상이다.
- Given 커밋된 batch, when 같은 key+digest로 `lookup_idempotent`와 재 commit를 하면, then 원래 receipt가 돌아오고 ledger 이벤트 수가 늘지 않는다; 다른 digest면 `PortError::Conflict`다.
- Given stream 버전 N, when expected N이 아닌 batch를 commit하면, then `PortError::Conflict`이고 events·topic_content·command_idempotency에 그 batch의 행이 하나도 없다.
- Given 같은 stream·같은 expected version의 K개 병렬 commit, when 전부 완료되면, then 정확히 1개만 성공하고 나머지는 `Conflict`이며 재생은 gap-free다.
- Given commit 진행 중의 전역 재생, when 읽으면, then 부분 batch를 관찰하지 않는다(이전 또는 완전 상태).
- Given 엔진 probe 들, when WAL 경합·MVCC 겹침 쓰기·snapshot 읽기를 실행하면, then 관찰된 정확 오류 변종·동작이 테스트 출력과 에픽 Notes Decision에 기록된다.
- Given 전 시나리오, when 스파이크가 끝나면, then 에픽 Notes에 go/no-go Decision과 제약이 남는다.

## Implementation Notes

- Implemented the pinned, feature-gated WAL commit/read path and shared public `ledger_codec`; no application ports, projections, product composition, conformance runner, or CI were changed.
- `default-features = false` compiled and the five tracer tests passed, so no fts/mimalloc fallback was needed. Actual 0.8.3 API details: `BusySnapshot` carries a string; MVCC write-write conflict automatically aborts the losing transaction (`is_autocommit() == true`), so probes must not issue a second rollback after that abort.
- Empty replay scopes skip event/head SQL as the PG reader does. A constant-false SQL predicate otherwise lets this engine eliminate bound parameters (`bind index 2 is out of bounds`); no engine error is suppressed.
- Engine evidence and the go decision are recorded in [epic Notes](epic-backend-parity.md#notes). Tracer verification printed the exact Busy, BusySnapshot, write-write conflict, and DDL error variants plus WAL/MVCC snapshot observations.
- Required verification completed: tracer 5/5 passed; `cargo check -p ideapot-adapters --features pg --tests` passed; `cargo check --workspace --all-targets` passed; `cargo xtask verify` ended `ALL GUARDS PASSED` (its panic traces are expected positive controls). Evidence: tracer `artifact://70`, PG check `artifact://72`, workspace check `artifact://74`, gates `artifact://75`. After the gate command began, the shared codec's two entry points and module were made public (the plan's allowed public-module form) to avoid unused-code warnings in featureless adapter builds; no behavior changed, and no extra formatter/build command was run.


## Plan Change Log

## Review Triage Log

### 2026-10-24 — Review pass
- verdicts: 1 findings — high 0, medium 0, low 1, false 0, maybe-false 0
- findings:
  - `[low]` `[patch]` `FileDb::drop` cleaned only `""`/`-wal`/`-shm` suffixes, leaking the MVCC `-log` sidecar in `/tmp` (three leftover `ideapot-turso-*.db-log` files verified on disk) — verified real; fix applied by re-engaged ImplementSpike21: `"-log"` added to the suffix list in `crates/adapters/tests/turso_tracer.rs`, tracer 5/5 after, post-run `/tmp` leak check 0.


### 2026-10-25 — Follow-up review pass (user-ordered; gpt-6.1-sol reviewer)
- verdicts: 3 findings — high 0, medium 3, low 0; all accepted and patched by PatchSpike21 (test-only; product code byte-identical)
- findings:
  - `[medium]` hash-chain rows never asserted — patched: new test recomputes `kernel::hashchain::event_hash` over batch headers and asserts stored `event_hash`/`prev_hash` for genesis, within-batch links, and cross-commit continuation (`stored_hash_chain_links_genesis_within_batch_and_across_commits`).
  - `[medium]` cursor token uniqueness only checked within one receipt — patched: new test pins `turso:{position}` correspondence and disjoint token sets across two commits (`cursor_tokens_are_global_positions_disjoint_across_commits`).
  - `[medium]` in-flight replay check could be vacuous — patched: deterministic overlap via test-held `BEGIN EXCLUSIVE` before spawning the writer; gap-free 4|104 completions, proven-overlap timeouts, final state asserted through `load_events_after_global` (104 events).
- evidence: tracer suite 7/7 passed (5→7 tests), concurrency test 5 repeat runs stable; workspace clippy gate green again after the allow-restoration fix (commit 13f1aa6).

## Design Notes

**turso 0.8.3 API(출처: GitHub tag v0.8.3 = crates.io 패키지, commit 607bff9fd0e547a25a97b3bf06e83bcc5d99d53c; docs.rs는 빌드 실패로 태그 소스가 정본):**
- 열기: `turso::Builder::new_local(path).build().await?` → `Database`; 연결은 동기 `db.connect()?`. 연결마다 `connect()`(clone은 같은 연결 공유 — 병렬 트랜잭션 금지). SQL은 전부 async.
- 실행: `conn.execute(sql, params)`, `conn.prepare`+`stmt.query(params)`+`rows.next().await`; BLOB/동값은 `row.get_value(i)` → `turso::Value::{Integer(i64), Text(String), Blob(Vec<u8>)}`(`row.get::<Vec<u8>>`는 불가). `execute_batch`로 DDL. `INSERT … RETURNING`은 query 계열로.
- 트랜잭션: `conn.transaction_with_behavior(turso::transaction::TransactionBehavior::{Immediate, Concurrent})` → `tx.commit()/rollback()`(self 소비; drop은 즉시 롤백 아님 — 반드시 명시). 새 파일 DB 기본 journal은 WAL; MVCC는 트랜잭션 밖 `conn.pragma_update("journal_mode", "'mvcc'")`로 opt-in(파일 헤더에 저장); `BEGIN CONCURRENT`은 MVCC 필요, 안에서 DDL 거부.
- 동시성(소스 확인, 미실행): WAL은 단일 writer — 경합 `Error::Busy("database is locked")`, 오래된 snapshot 쓰기 승격 `Error::BusySnapshot`; `conn.busy_timeout(Duration)` 재시도. MVCC `BEGIN CONCURRENT`는 낙관적 병행 — 겹침 쓰기 충돌은 전용 변종 없이 `Error::Error("Write-write conflict")`(문자열 매칭 필요). 태그 예시 `concurrent_writes.rs`의 재시도 조건: `Busy | BusySnapshot | Error(msg) if msg.contains("conflict")`.
- MSRV 미표기(레포 개발 핀 1.88; 이 workspace 1.96에서 컴파일 확인이 이번 검증의 일부). 사전-1.0 churn — `Value` 경계를 `turso/commit.rs` 한 지점에 고립.

**설계 결정:** commit barrier는 in-process `tokio::sync::Mutex`(PG advisory barrier 대응) — 프로세스 내 경합을 계약 충돌로 확정적 해소, 엔진 동시성은 probe가 별도 검증. cursor token은 메모리 fake 선례(`memory:{position}`)를 따른 `turso:{position}` — ChaChaCursorToken은 서버 층 유지. Turso 스키마의 UUID는 TEXT(아키텍처 ID 규약; PG의 UUID列 전환은 entry 3), 배열 BIGINT[]/TEXT[]는 JSON TEXT로. migration 번호는 Turso独自 0001부터(전체 순번 정렬은 entry 5).

**주의:** `default-features = false`에서 빌드가 깨지면(fts/mimalloc 의존) Implementation Notes에 근거를 남기고 default features로 되돌린 뒤 전역 할당자 영향을 제약에 기록한다.

## Verification

**Commands:**
- `cargo test --manifest-path crates/adapters/Cargo.toml --features turso --test turso_tracer -- --nocapture` -- expected: 전 시나리오·probe 통과, 오류 변종 관찰 로그 포함 (`-p ideopot-adapters --features` 조합은 cargo 1.99가 workspace 밖 패키지로 오해해 실행 불가)
- `cargo check --manifest-path crates/adapters/Cargo.toml --features pg --tests` -- expected: ledger_codec 이동 후 pg 무변화 컴파일
- `cargo check --workspace --all-targets` -- expected: 성공
- `cargo xtask verify` -- expected: gates 통과(license·레이어링·positive controls)

**Manual checks (if no CLI):**
- `_bmad-output/initiative-ideapot-shared-context/epic-backend-parity/epic-backend-parity.md` Notes에 go/no-go Decision·제약이 실제로 기록됐는지.

## Auto Run Result

- Status: blocked (2026-10-24, bmad-build-auto).
- Blocking condition: version-control branch mismatch at step 1 (clarify and route). The working tree is clean (`git add --refresh -- .` produced no change; HEAD `a68677d74150f412e54a939881e2e4cc347d1745`) and repository metadata is writable, but the checked-out branch `feat/1.14` is the epic 1 (`epic-team-demo`) story lane and does not fit this ticket's epic (`epic-backend-parity`, ref 2.1). Judged against the epic per the step-1 rule; same-epic reuse was accepted in past runs (e.g. `feat/1.6` for epic 1 work in story-s-04-plan.md), cross-epic is a mismatch.
- Repo state observed: `main` is stale (tip `b4dd38e`, old initiative); all 49 current-initiative commits, including the epic-2 inception commit `a68677d`, sit on `feat/1.14` unmerged.
- Unblock: create the epic-2 story branch at current HEAD (e.g. `git switch -c feat/2.1` from `a68677d`) and re-dispatch ticket 2.1 through bmad-build-auto.
- Work performed before halt: ticket 2.1 resolved via `tickets.py find` (spike, risk high, plan_checkpoint true, after 1.4); intent loaded from the ticket entry, `epic-backend-parity.md`, and its References (architecture AD-12 + Deferred "Turso adapter 착수", spec Constraints 영속화, decisions D42·D52). No code, plan content, or epic Notes were modified; only this plan file was created by `tickets.py mark` and this result appended.
- Cleared 2026-10-24: `feat/2.1` cut at `1199cd1`, status returned to draft (commit `1199cd17f9a2a68319e9c6358c2759f61ecb6fd2`), re-dispatched.

- Built (2026-10-24, first pass): minimal `turso`-feature path — `TursoCommit` (CommitPort + `ContentStorePort::get`; barrier-serialized `BEGIN IMMEDIATE` commit with in-tx idempotency lookup, expected-version conflict, content existence check, hash-chained event inserts via `RETURNING`, `turso:{position}` cursor tokens) and `TursoLedger` (three reads; global replay under the shared barrier with watermark, 256-event page, scope filter, gap-free `ReplayBatch`); shared `ledger_codec` moved verbatim from `pg/ledger.rs` with its two unit tests; `migrations-turso/0001_commit_ledger.sql`; five-test tracer suite incl. WAL/MVCC engine probes; go Decision + Evidence + Constraints recorded in epic Notes.
- Files changed: `Cargo.toml` (workspace `turso = "=0.8.3"` default-features off); `crates/adapters/Cargo.toml` (feature, optional dep, `[[test]]`); `crates/adapters/src/lib.rs` (module gates); `crates/adapters/src/ledger_codec.rs` (new, moved); `crates/adapters/src/pg/ledger.rs` (moved-out helpers, imports); `crates/adapters/src/turso/mod.rs`·`commit.rs`·`ledger.rs` (new); `crates/adapters/tests/turso_tracer.rs` (new); `migrations-turso/0001_commit_ledger.sql` (new); `epic-backend-parity.md` (Notes); this plan; `Cargo.lock`.
- Review findings breakdown: quick lens 1 finding — 1 low patched (`-log` sidecar cleanup; ImplementSpike21 re-engaged, suffix added, tracer 5/5); 0 deferred; 0 rejected.
- Follow-up review recommendation: false — first pass patched 1 low; the threshold (a high, or two or more medium) was not met.
- Verification performed: `cargo test --manifest-path crates/adapters/Cargo.toml --features turso --test turso_tracer -- --nocapture` — 5/5 passed before and after the patch, engine error variants logged (`Busy("database is locked")`, `BusySnapshot(...)`, `Error("Write-write conflict")`, DDL-in-`BEGIN CONCURRENT` rejection); `cargo check --manifest-path crates/adapters/Cargo.toml --features pg --tests` — Finished; `cargo check --workspace --all-targets` — Finished; `cargo xtask verify` — ALL GUARDS PASSED; post-run `/tmp` leak check — 0 files.
- Residual risks: single-process backend only (no multiprocess claim); one `TursoCommit` per database with readers sharing its barrier is a recorded epic-Notes constraint; write-write conflict detection requires string matching in 0.8.3; pre-1.0 churn mitigated by the exact pin and the `turso::Value` boundary confined to `turso/commit.rs`.
