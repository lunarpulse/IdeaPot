---
title: "Turso 개발 실행 데모 e2e"
ticket: 10
status: built
baseline_revision: '7398fe4ea6ad87f74cc51593dc9f762e3751bb5b'
route: full
risk: high
review: quick
review_source: pinned
review_loop_iteration: 2
lenses_ran: [storage-auth-audit, quick]
followup_review_recommended: false
deferred: []
---

# Plan / findings — Story 2.10

## Outcome
`IDEAPOT_BACKEND=turso`(기본 `pg`)로 서버·CLI를 구성하면 등록된 Playwright
suite(20 테스트·12 spec)가 Turso 파일 DB에서 통과한다. PG 경로는 무변경
(동작 동일, 구성만 trait化). 스펙 파일은 하나도 바꾸지 않는다.

## Gap analysis (조사 결과)
- 서버(`crates/server/src/main.rs`)는 PgTopicStore(commit+content+읽기 port 전부),
  PgLedger(writer/reader), PgAccounts/PgSessions(AuthState가 PgPool을 직접 보유),
  LISTEN/NOTIFY changefeed forwarder로 구성된다. 읽기 port(TopicList·Access·
  Workbench·AiSession)는 PG 투영 테이블(topic_list/member/related/
  ai_session/data_processing_approval/topic_access_version projection) SQL로
  구현되고, 커밋 경로 안에서 `apply_topic_projection`이 같은 트랜잭션으로 접고,
  읽기 경로 `begin_topic_projection_read`가 `topic_projection` checkpoint
  (ProjectionStorePort)를 hash-검증 replay로 따라잡는다(story 2.7).
- Turso 측에는 CommitPort/ContentStorePort(TursoCommit), LedgerReaderPort
  (TursoLedger), ProjectionStorePort(TursoProjectionStateStore, ensure/read/
  advance helper 포함 — 2.8이 이 스토리용으로 남겨둠)만 있다. 읽기 port·계정·
  세션·투영 테이블·LedgerWriterPort(artifact/comment 경로)가 없다.
- 등록 suite는 실행 중 CLI(`execFileSync(ideapot-cli seed/admin …)`)로 서버와
  **동시에** 커밋한다(live-updates.spec.ts의 "cross-process notifications").
  turso 0.8.3 기본 WAL은 두 번째 프로세스의 open 자체를 거부한다(실험 확인:
  "File is locked by another process"). 엔진의 opt-in
  `experimental_multiprocess_wal`(shm 협조, 네트워크 FS 제외, upstream
  multiprocess_tests로 검증)을 켜면 reader가 타 프로세스 commit을 즉시 보고
  writer가 busy_timeout으로 직렬화됨을 실험 확인했다(혼합 모드는 stale 읽기
  위험 — 모든 open이 같은 모드여야 함도 확인).

## Design
1. **Backend 선택**: `IDEAPOT_BACKEND`(`turso`|`` 기본 pg). server/cli 모두
   adapters에 `pg`+`turso` feature를 함께 켜고(컴파일), 런타임에 env로 고른다.
   PG 분기는 현 코드를 그대로 함수로 옮긴 것(동작 무변경).
2. **Turso 개발 DB 열기**: `ideapot_adapters::turso::open_dev_database(path)`
   — `Builder::new_local(path).experimental_multiprocess_wal(true)`. 서버·CLI
   구성이 이 생성자만 쓴다(모드 혼합 방지). 경로는 `IDEAPOT_TURSO_DB_PATH`.
   단일 프로세스 사용(conformance·tracer)은 기존 Builder 그대로.
   2.1 제약(단일 프로세스만 지원)의 runtime-composition 확장으로 에픽 Notes에
   Decision으로 기록한다. migration·시드 순차 실행(cli migrate → cli seed →
   server)은 동시성 없이 안전하다.
3. **Turso 투영/읽기**: `migrations-turso/0004_dev_runtime.sql`(accounts,
   auth_sessions, topic_list/member/related/access_version projection,
   ai_session_projection, data_processing_approval, processed_commands — PG
   0007/0009/0010 상응, SQLite 방언). `turso/topic_store.rs`의
   `TursoTopicStore`(TursoCommit clone + ChaChaCursorToken 공유):
   - 커밋 경로: `commit_batch` 안에서 PG와 같은 fold(`apply_topic_projection`
     port — topic_list/member/related, ai_session, data_processing_approval,
     topic_access_version, workbench stream attribution).
   - 읽기 경로: barrier + `BEGIN IMMEDIATE` 안에서 checkpoint ensure/read →
     head까지 hash-검증 replay(투영 chain anchor 포함, PG 2.7 패치와 동일
     규칙) → fold → advance. 읽기 cursor는 PG처럼 ChaCha token
     (`turso:{position}` 수신 token은 2.1~2.8 conformance 계약 그대로 유지).
   - TopicListPort/AccessReadPort/WorkbenchReadPort/AiSessionReadPort 구현
     (SQLite SQL; members/related는 개별 질의 + ORDER BY로 결정적).
4. **계정·세션**: adapters 루트 `auth.rs`에 `AccountStore`/`SessionStore` trait
   (+`AccountRecord`, Argon2/SHA-256 helper 이동). `PgAccounts`/`PgSessions`가
   그대로 구현(동작 무변경), `TursoAccounts`/`TursoSessions` 추가.
   `AuthState`는 pool 대신 `Arc<dyn AccountStore>`+`Arc<dyn SessionStore>`.
5. **LedgerWriterPort**: `TursoLedgerWriter`(append/lookup_idempotent,
   processed_commands + metadata는 ledger_codec 호환 JSON). artifact/comment
   경로용 — e2e는 사용하지 않지만 AppState가 요구한다.
6. **SSE**: turso 분기는 changefeed forwarder 없이(AD-14: DB 고유 알림은
   최적화일 뿐) 250ms reconcile polling + in-process doorbell로 전달.
   CLI(타 프로세스) commit은 TursoLedger polling이 잡는다(실험 확인).
7. **CLI**: migrate/seed/admin이 Backend 번들(accounts + commit/access/
   workbench/content/ai_session port)로 동작. seed는 이미 port 기반이라
   구성만 교체. handle 조회는 `AccountStore::account_id`로.
8. **격리·compose**: `turso-e2e` profile — `app-e2e-turso`(test-kit-runtime,
   volume `turso-e2e-data:/data`, `cli migrate && cli seed demo+tracer(이중
   실행 동일성 검증 포함) && exec server`)와 `playwright-turso`(같은 volume
   마운트, `PLAYWRIGHT_BASE_URL=http://app-e2e-turso:8080`, CLI가 같은 DB
   파일 사용). 실행 커맨드는 `docker compose --profile turso-e2e down -v &&
   docker compose --profile turso-e2e run --rm --build playwright-turso` —
   `down -v`로 run마다 fresh DB. 네이티브 검증(이 스토리가 실행)은
   README의 네이티브 e2e 절차를 turso env로 치환해 문서화.

## Verification plan
- 네이티브 turso 서버(dx bundle + `--features test-kit` 서버 빌드)로 등록
  suite 전체(20) 통과 — 인용된 출력과 함께 기록.
- `cargo test -p ideapot-server -p ideapot-cli -p ideapot-application`
  (server는 `--features test-kit` 포함), `-p ideopot-adapters --features pg`
  전 suite, `--features turso` 전 suite, `cargo xtask conformance`(3-backend
  동일성 — PG 회귀 확인), clippy(해당 crate --all-targets -D warnings), fmt.

## Files changed
- `crates/adapters/src/auth.rs` (new): `AccountStore`/`SessionStore` traits,
  `AccountRecord`, Argon2/SHA-256 helpers moved from the server crate.
- `crates/adapters/src/cursor.rs` (moved from `pg/cursor.rs`): shared
  ChaCha cursor token (backend-agnostic).
- `crates/adapters/src/turso/accounts.rs` (new): `TursoAccounts`.
- `crates/adapters/src/turso/ledger_writer.rs` (new): `TursoLedgerWriter`
  (append/idempotent lookup, `processed_commands` + ledger_codec metadata).
- `crates/adapters/src/turso/topic_store.rs` (new): `TursoTopicStore` —
  commit-path projection fold, `BEGIN IMMEDIATE` catch-up replay with
  hash-verified checkpoint, TopicList/Access/Workbench/AiSession read ports.
- `crates/adapters/src/turso/{mod,commit,ledger}.rs`: `open_dev_database`
  (multiprocess WAL), projection fold hook, shared row decode.
- `crates/adapters/src/pg/{accounts,sessions,topic_store,mod}.rs`: implement
  the moved traits (behavior unchanged).
- `crates/server/src/main.rs`, `crates/server/src/auth.rs`: `IDEAPOT_BACKEND`
  runtime selection; `AuthState` over `Arc<dyn AccountStore>`+
  `Arc<dyn SessionStore>`; turso branch skips the changefeed forwarder and
  uses the default 250ms SSE reconcile poll + the in-process durable doorbell.
- `crates/server/Cargo.toml`, `crates/cli/Cargo.toml`: adapters `pg`+`turso`
  features compiled together.
- `crates/cli/src/main.rs`: backend-selected Backend bundle for
  migrate/seed/admin; handle lookup via `AccountStore::account_id`.
- `crates/server/tests/*`, `crates/server/src/sse/tests.rs`,
  `crates/cli/tests/seed_rerun.rs`: test composition over the trait stores.
- `migrations-turso/0004_dev_runtime.sql` (new): accounts, auth_sessions,
  topic_list/member/related/access_version, ai_session, data_processing_
  approval, processed_commands (PG 0007/0009/0010 equivalents, SQLite).
- `docker-compose.yml`: `turso-e2e` profile (`app-e2e-turso` migrate+seed+
  server on a shared volume, `playwright-turso` against it).
- `README.md`: native Turso dev-backend run procedure (migrate → seed →
  server → registered suite) and the profile command.
- `Cargo.lock`.
- `crates/adapters/tests/pg_tracer.rs`: import the moved `SessionStore`
  trait (post-trait-move compile fix).
- `crates/adapters/src/turso/{topic_store,ledger_writer}.rs`: clippy
  `-D warnings` fixes (redundant closures, needless `Ok(…?)`,
  `i64::from` for u32→i64).

## Deviations / findings
- Native Turso e2e (documented README procedure, dx web bundle in
  `/tmp/ideapot-dist`, `test-kit` release server+CLI): **20/20 passed**
  (`npx --prefix e2e playwright test --config=e2e/playwright.config.ts`)
  three times on a fresh DB — 47.1s and 46.3s after the flake diagnosis,
  and 47.0s on the final binary after the clippy/fmt pass.
- Earlier 17/20–19/20 runs (live-updates/stale/partial-perspective/
  topic-workbench, varying per run) had ambient `RUST_LOG=debug`.
  Turso engine debug logging produced approximately 5.6 GB in ten minutes.
  Unsetting it (default `info`) yielded the three consecutive passing runs
  above; `read_notification_page` errors were absent. This establishes the
  successful run configuration, not a single proven cause for every
  earlier failure. Story 2.11 separately demonstrates a navigation-read
  completion race in the partial-perspective test without debug logging.
- No spec file was edited; `e2e/diag-tmp.mjs` was diagnostic scaffolding and
  has been deleted after the proof.

## Review patch (AuditTwoTenStorage findings)
All four findings reproduced deterministically, then fixed:

1. **pg_tracer SessionStore import** — reproduced as a compile failure of the
   `pg` feature test target; fixed by importing the moved trait.
2. **Cross-process command guard** — reproduced with a two-process spike on
   one dev database: process B committed the same idempotency key `Ok(...)`
   while process A held `acquire_command_guard` (guard was a process-local
   mutex map). Fix: `TursoCommit::new_dev(database, path)` serializes the
   guard with OS locks beside the canonical database path (SHA-256 of the
   idempotency key, first digest byte → one of 256 persistent lock files,
   so unrelated keys can serialize without unbounded per-command files).
   The initial blocking-pool implementation was replaced by standard
   `File::try_lock` with asynchronous contention waits: cancellation drops
   the waiting file immediately, with no detached lock-acquisition task.
   A held guard releases on drop/process exit. The guard holds no database
   transaction, avoiding deadlock with the commit's `BEGIN IMMEDIATE`.
   `new` keeps the process-local map for single-process conformance.
   Regression evidence: a real child-process `RevisePurpose` duplicate
   returns the original result and persisted cursor after the first holder
   releases; cancellation closes the waiting descriptor; reopen/replay
   returns the original full receipt even with a different encoder key.
3. **Runtime receipt cursors** — reproduced: the runtime composition
   returned receipts with literal `turso:{position}` tokens, which the
   runtime codec rejects (`decode → Err(Denied)`), so a reflected-read
   minimum built from a receipt would 500 and an SSE `Last-Event-ID` would
   silently resume at head. Fix: `TursoCommit::with_cursor_codec` encodes
   receipt cursors with the shared `ChaChaCursorToken` (CURSOR_KEY) and
   persists the exact encoded tokens, so idempotent replay returns the
   byte-identical receipt; `new` keeps the conformance `turso:{position}`
   token. The server's `compose_turso` and the CLI's turso branch both use
   it (the CLI already required CURSOR_KEY for `TursoTopicStore`).
   Regression: `runtime_receipt_cursors_use_the_shared_codec_and_replay_exact_tokens`.
4. **Account admin requires cursor secret** — reproduced: with a reachable
   pool shape and no `CURSOR_KEY`, `PgTopicStore::from_env` fails while
   `PgAccounts::new` composes fine, so `admin account create|reset` failed
   before reaching the account store. Fix: `admin_account` composes the new
   account-only `AccountBackend` (accounts + pool close) on both backends;
   verified end-to-end on the turso branch (`created account …`, exit 0).

Also in this pass: removed the speculative 20ms SSE reconcile override from
the timing diagnosis (default 250ms + in-process doorbell restored; the
suite passes without it — see the run log below), and rewrote the README
native procedure to be executable as written: binaries resolved via
`cargo metadata` (works with any target-dir configuration), `public/`
copied beside the server executable (Dioxus serves exe-relative assets),
migrate/seed before the server starts, `mktemp -d` fresh database, server
PID owned with a trap, split build commands (`--features test-kit` applies
per package), and an explicit "unset RUST_LOG" note.

## Final path-alias regression

The final independent review identified that file-symlink aliases could
derive different Turso WAL/shared-memory sidecars across processes even
though the command lock used a canonical database path. An initial
same-process probe passed because Turso's process-local inode registry
reused the existing database; it did not disprove the cross-process issue.

The existing child-process duplicate-command regression was strengthened:
the original process uses the real path, while the duplicate uses a file
symlink. Before the fix it failed with `Unavailable` in the duplicate
process (exit 101). `open_dev_database` now resolves the database file
before constructing Turso, creating a missing file without truncation
before resolving it. The same regression then passed, including fresh
database creation and replay of the original command receipt.

## Review Triage Log

### 2026-10-26 — Review passes and final recheck

- verdicts: 5 findings — high 2, medium 3, low 0, false 0, maybe-false 0.
- findings:
  - `[medium]` `[patch]` Missing `SessionStore` import in PG tracer — import migrated; full workspace and ignored PG suites pass.
  - `[high]` `[patch]` Process-local guard cannot serialize server/CLI duplicates — bounded OS-lock buckets cover lookup through commit; real child-process duplicate and cancellation regressions pass.
  - `[medium]` `[patch]` Runtime receipt cursor rejected by shared codec — encode once and persist exact receipt tokens; replay after reopen with a different encoder key returns the original receipt.
  - `[medium]` `[patch]` Account administration unnecessarily requires `CURSOR_KEY` — account-only composition on both backends; four real CLI create/reset commands pass.
  - `[high]` `[patch]` Database file aliases derive separate multiprocess sidecars — accepted after separate-process reproduction; canonicalize before Turso construction; strengthened regression fails before and passes after.

All five findings were patched; none deferred or dismissed. The final
independent Sol review reported no remaining actionable finding in the
opener fix or strengthened regression. Cancellation uses nonblocking
`File::try_lock`, not a detached blocking acquisition task.

## Final regression gates

On the final runtime source, all of the following exited successfully:

- Full workspace/all-target tests with server test-kit and PG + Turso.
- Ignored PostgreSQL adapter suite against PostgreSQL 18.6.
- Ignored CLI seed-rerun regressions against the same isolated PostgreSQL.
- `cargo xtask conformance`: memory, PostgreSQL and Turso.
- Full-workspace Clippy with `-D warnings`, formatting check, web wasm
  check, and `cargo xtask verify`.

The initial final-gate attempt stopped at formatting of the new tests;
formatting was applied, and the complete gate sequence then passed.
The release server build still emits the pre-existing server-only
`epoch` unused-variable warning in `crates/web/src/routes.rs`; the combined
workspace Clippy and web wasm gates pass. Native login and the rendered
private-topic workbench were also exercised directly in Chromium.

## Final runtime smoke

- Fresh native Turso database: full registered suite **20/20**, 55.5s.
- Fresh Compose `turso-e2e` profile, built from source: **20/20**, 51.9s.
  The Docker build and runner both exited 0.
- Direct Chromium login as the tracer owner and navigation to its private
  workbench rendered the expected title, purpose and workbench controls.
- Real CLI account smoke on both PostgreSQL and Turso: create with
  `CURSOR_KEY` absent, then reset with a deliberately malformed key; all
  four commands exited 0 and returned the same account ID per backend.

The parent final browser runs include the separately scoped story 2.11
navigation-completion wait. Registration and behavior assertions are
unchanged; this story's commit excludes that spec change. The original
unmodified suite passed three times as recorded above.
- PostgreSQL Compose regression profile: full registered suite **20/20**,
  1.1m; build and runner exited 0.

## Auto Run Result

- Status: **built**, not user-accepted `done`.
- Implemented native Turso development composition, shared authentication
  stores/cursor codec, durable runtime projections, migration/seed/admin
  paths, and an isolated Compose e2e profile. File-level descriptions are
  recorded under **Files changed**.
- Review: five verified findings patched (2 high, 3 medium); no deferred
  or rejected findings. Final independent recheck: no actionable finding.
  Follow-up review recommendation: **false**; no unverified risk remains
  from those patched findings.
- Verification: all final regression gates and the three complete browser
  runs recorded above passed. The separate-process alias regression failed
  before and passed after the opener fix.
- Boundaries: Turso 0.8.3 multiprocess WAL is explicitly experimental and
  development-only; this is not a production deployment guarantee. Hosted
  GitHub Actions has not run (this checkout has no remote). The pre-existing
  server-only release warning remains as documented above.
