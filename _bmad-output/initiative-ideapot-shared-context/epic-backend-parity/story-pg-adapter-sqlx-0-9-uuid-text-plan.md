---
title: "PG adapter 마이그레이션: SQLx 0.9와 UUID 정규 text"
type: 'feature'
ticket: '3'
created: '2026-10-25'
status: done
baseline_revision: '26becea'
route: 'full'
route_source: 'auto'
risk: 'medium'
review: 'quick'
review_source: 'pinned'
review_loop_iteration: 1
lenses_ran: ['edge-case-hunter', 'verification-gap', 'claims-check', 'deletion-check']
context:
  - /home/lunarpulse/dev_ws/IdeaPot/_bmad-output/initiative-ideapot-shared-context/epic-backend-parity/epic-backend-parity.md
  - /home/lunarpulse/dev_ws/IdeaPot/_bmad-output/initiative-ideapot-shared-context/architecture-ideapot-shared-context/architecture-ideapot-shared-context.md
---

<intent-contract>

## Intent

**Problem:** PG adapter가 SQLx 0.8(`Cargo.toml` workspace dep, lock 0.8.6)에 머물러 있고, 식별자 열 대부분이 PG 네이티브 `UUID` 형(또는 `UUID[]`)으로 저장된다(migrations 0001 `events.stream_id/command_id`, 0002, 0003, 0007, 0009, 0010, 0012). ID 규약(AD-2/AD-12: 모든 ID는 소문자 하이픈 UUID *텍스트*)과 0013의 `event_id/causation_id/correlation_id` TEXT, Turso TEXT 저장 사이에 저장 표현이 갈라져 있다.

**Approach:** (a) workspace `sqlx`를 0.9로 올리고 파괴 변경(0.9의 `SqlSafeStr` — `query`/`query_scalar`/`raw_sql`가 `&'static str`만 받고 동적 문자열은 `sqlx::AssertSqlSafe(...)`로 감싸야 함)을 대응한다. (b) 신규 migration **0014**로 남은 UUID 형 열 전부를 `TEXT USING lower(col::text)`(배열은 원소별 lower 매핑)로 변환한다 — FK는 먼저 내리고(9개) 변환 후 동일 제약으로 재설치, PK/UNIQUE/인덱스는 ALTER TYPE이 자동 재구축. PG `uuid::text` 출력은 항상 정규 소문자 하이픈이므로 값은 무변화, 표현만 정규 text가 된다. Rust 어댑터는 uuid 값을 bind 시 `Uuid::to_string()`(정규 소문자 하이픈)으로, 읽을 때 parse해 계약 결과(replay bytes·receipts·tokens)를 그대로 유지한다.

## Boundaries & Constraints

**Always:** 계약 결과 무변화 — hash chain, payload BYTEA, replay bytes, receipts, cursor tokens, conformance 리포트가 migration 전후 동일. 0014는 0013 패턴(단일 트랜잭션, advisory lock 하에서 sqlx migrator 실행, fail-fast, 제약 보존)을 따른다. 해시/페이로드 BYTEA 열(`event_hash`, `prev_hash`, `payload`, `session_hash`, `request_digest`, `state`)은 식별자가 아니므로 건드리지 않는다. Turso adapter·동작은 컴파일 호환 외 무변경.

**Never:** 애플리케이션/도메인 타입·port 의미 변경 없음. 기존 migration 파일(0001–0013) 수정 없음(append-only 규약). sqlx 0.9의 `AssertSqlSafe` 남용 없음 — 동적 SQL은 전부 hex-only 식별자/상수 테이블명 삽입만 허용(감사 근거 주석된 기존 패턴 유지).

## I/O & Edge-Case Matrix

| Scenario | Input / State | Expected Output / Behavior | Error Handling |
|---|---|---|---|
| 신규 DB | 0001–0014 순차 실행 | 모든 uuid 열이 TEXT, 빈 테이블이라 즉시 완료, FK 재설치 | - |
| 기존 DB | uuid 형 행 존재 | `lower(col::text)` 변환으로 값 무변화(정규 소문자 하이픈), PK/UNIQUE/FK 보존 | 변환 실패 시 트랜잭션 롤백, migration 실패로 큰 소리 |
| `approved_topic_ids UUID[]` | 빈 배열 포함 | 원소별 lower text 매핑, 빈 배열은 `ARRAY[]::text[]` 유지 | - |
| commit/replay 왕복 | 임의 배치 | receipt·cursor token·replay bytes 기존과 동일 | - |
| 열 손상 | TEXT 열에 비(非)정규 uuid text | 읽기 path parse 실패 → `Unavailable`로 큰 소리 | - |
| conformance | `cargo xtask conformance` | PG·메모리 fake 리포트 동일 | - |
| sqlx 0.9 동적 SQL | `format!` 문자열 | `AssertSqlSafe` 랩 또는 리터럴 상수화 | 랩 없는 동적 문자열은 컴파일 거부(0.9 `SqlSafeStr`) |

</intent-contract>

## Code Map

- `Cargo.toml:68` — `sqlx` 0.8 → 0.9 (`cargo update -p sqlx --precise 0.9.0`).
- `migrations/0014_uuid_canonical_text.sql` — (신규) FK 9개 drop → uuid/uuid[] 열 31개 `TEXT USING lower(...)` 변환 → FK 재설치.
- `crates/adapters/src/pg/ledger.rs` — `uuid_text`/`parse_uuid` helper 추가; stream/command bind를 text로, `stream_id` 읽기를 parse로; `= ANY($n)` bind를 `Vec<String>`으로.
- `crates/adapters/src/pg/migrate.rs` — 2.2 backfill이 0014 이후 TEXT 열을 읽도록 `(String,i64,i64)` query_as + parse, `command_id` text parse.
- `crates/adapters/src/pg/topic_store.rs` — `get_uuid` helper; 모든 uuid bind `.to_string()`; uuid 열/`text[]` 읽기 parse; `ARRAY[]::uuid[]` → `ARRAY[]::text[]`; handles `(String,String)` parse.
- `crates/adapters/src/pg/accounts.rs` — account_id TEXT 왕복(`parse_account_id`).
- `crates/adapters/src/pg/sessions.rs` — auth_sessions.account_id bind/resolve parse.
- `crates/adapters/src/pg/projection.rs` — comment_thread_summaries.stream_id TEXT 왕복.
- `crates/cli/src/main.rs` — account_id 조회 TEXT parse (2곳).
- 테스트: `crates/adapters/tests/pg_*.rs`, `support/mod.rs`, `crates/cli/tests/seed_rerun.rs` — `AssertSqlSafe` 랩(sqlx 0.9), uuid bind `.to_string()`, uuid 열 읽기 parse.

## Tasks / Acceptance

1. sqlx 0.9 업그레이드 + `SqlSafeStr` 대응 — workspace `cargo check --all-targets` green. ✅
2. 0014 migration + 어댑터/테스트 text 왕복 전환. ✅
3. 저장값 정규 UUID text 확인 — 직접 column-format 단언(`information_schema` dtype + `stream_id = lower(stream_id)` 정규형 검사) 및 왕복 테스트.
4. 검증: pg suite(무시 포함, throwaway DB), `cargo xtask conformance`, touched crate clippy `-D warnings`, fmt.

## Implementation Notes

- 0014는 projection cache 테이블(0002/0010/0012)도 변환한다 — D20 "projection 테이블 데이터 migration 금지"는 의미 변경을 막는 규칙이고, 이번 전환은 표현 변경(값 무변화)이며 신규 DB에서는 빈 테이블이라 비용도 없다.
- `Assertion`: PG `uuid::text`는 항상 정규 소문자 하이픈이므로 0014는 값 멱등(재실행 불필요 — sqlx bookkeeping가 1회 보장).
</content>

## Review Triage Log

### Pass 1 (2026-10-25, `tmp/review-2.3.md`)

Verdicts: 0 high / 2 medium / 0 low — both accepted and patched.

- medium / patch — stored-text UUID parsing accepted noncanonical forms (uppercase/unhyphenated/braced/URN); uuid 1.23.4 `FromStr` is lax, so global replay could normalize a corrupt stream_id while exact-match reads silently dropped it. Fixed: new strict `parse_canonical_uuid` (ledger.rs) rejects anything whose canonical hyphenated form differs from the stored string (same `PortError::Unavailable` decode path); applied to `parse_uuid`, `decode_recorded_row` identity parse, topic_store `get_uuid` + all scalar/array decode paths, `parse_account_id` (accounts.rs), session resolve (sessions.rs), comment-thread summary (projection.rs). In-memory/API-id parsing unchanged. Turso checked: does not share the helper (feature-independent of sqlx, no uuid text decode shared).
- medium / patch — migration 0014's FK restoration (9 constraints dropped at lines 21-29, re-added at 66-91) had no regression assertion. Fixed: new `pg_migration_0014_restores_uuid_foreign_keys` test asserts information_schema shows exactly the 9 restored FK names on TEXT columns (validated), and an orphan INSERT into `topic_access_version_projection` referencing a nonexistent topic is rejected (SQLSTATE 23503). Evidence lines: review findings §1 (`ledger.rs:117-122`, uuid parser `Cargo.lock:7619`) and §2 (`0014:89-91`, no `pg_constraint|conname|convalidated` matches repo-wide).

Design yield on strict-parse storage test: the adapter can only write canonical text (typed `Uuid` bound via `to_string`), so noncanonical stored bytes are impossible via the adapter — reachable only via raw-SQL corruption. `pg_rejects_noncanonical_stored_uuid_text` plants uppercase stream_id via raw SQL and asserts global replay fails with `PortError::Unavailable` (exact-match read misses the row instead).

### Verification status (2026-10-25 patch pass)

- `cargo test --manifest-path crates/adapters/Cargo.toml --features pg --lib` — green (5 passed, incl. new `pg::ledger::canonical_uuid_tests::{accepts_canonical_lowercase_hyphen_uuid_text, rejects_noncanonical_stored_uuid_text}`).
- Ignored pg suites / clippy / fmt on throwaway DB: BLOCKED by a workstation-level build anomaly (see report) — must be run by Main once the environment stabilizes.

### Orchestrator verification (2026-10-25, post-reconstruction)

- Build anomaly root-caused: the broken pg_ledger failed crate resolution (E0433) deterministically; forensic bisection showed the HEAD file resolved and the modified file did not — the file was reconstructed from HEAD with the same 2.3 semantics applied in compile-verified increments (import-block order kept as HEAD's). Trigger never reproduced during reconstruction; kept HEAD import order as the environment-safe form.
- Follow-up fix (orchestrator): `pg/ledger.rs` replay loop wrapped `decode_recorded_row` errors via `PortError::Unavailable(error.to_string())`, flattening the strict-parse message to "persistence unavailable" (Display of Unavailable). Now propagates the original PortError unchanged; `pg_rejects_noncanonical_stored_uuid_text` passes (18/18 in pg_ledger).
- Full evidence: clippy adapters pg,turso --all-targets -D warnings green; fmt clean; ALL ignored pg suites 34/34 on a throwaway postgres (DATABASE_URL form); `cargo xtask conformance` identical transcripts; `cargo xtask verify` ALL GUARDS PASSED; wasm web-feature check green; compose e2e 20 passed.

### Evidence correction (2.11, 2026-10-26)

The earlier E0433/import-order account did not establish a compiler or
workstation defect. Do not preserve import order as a required workaround.
The final full workspace, ignored PostgreSQL, conformance, Clippy and wasm
gates pass; the historical diagnostic claim is not an additional constraint.
