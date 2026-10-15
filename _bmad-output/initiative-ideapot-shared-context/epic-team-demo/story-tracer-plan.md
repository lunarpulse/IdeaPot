---
title: '플랫폼 tracer: 로그인에서 사안 생성까지'
type: 'feature'
ticket: '1'
created: '2026-10-14'
status: 'built'
baseline_revision: 'dc347574aa96cf5a53cd552cb77b467404145e50'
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

**Problem:** 저장소에는 레거시 artifact/comment 플랫폼만 있다. 계정·세션 로그인, 사안(topic) 생성 명령, AD-2 원자 commit, S-01 목록, 앱 이미지, 시드 규약, Playwright e2e profile이 없고 서버는 고정 사용자(`DevStubIdentity`, `AllowAllAuthorizationFilter`)로 돈다. 이후 모든 스토리(2–14)가 이 토대 위에 선다. ledger는 추가 전용이라 첫 이벤트의 모양을 나중에 고칠 수 없다.

**Approach:** 가장 얇은 수직 한 줄을 실제 구현으로 잇는다: 관리자 CLI 계정 → 쿠키 세션 로그인 → `OpenTopic` 명령(AD-2) → S-01 목록. 이미지 하나와 compose(`app`+`postgres`, profile `e2e`)에서 `cli seed --fixture <파일> --json`로 시드하고 `e2e/tracer.spec.ts`로 검증한다.

## Boundaries & Constraints

**Always:**
- 상태 변경은 명령 → application handler → `domain::decide` → `CommitPort::commit`만 거친다(시드 포함). 요청 주체는 서버 세션에서만 얻는다.
- `TopicOpened`(schema_version 1)는 본문을 담지 않는다(AD-4). `title`·`purpose`는 `ContentRef`이고 본문은 최소 `ContentStorePort`(버전 있는 put/get)가 같은 트랜잭션에서 저장한다. 소유자는 계정 UUID이며 핸들이 아니다. 이벤트 envelope는 AD-7의 행위자·`recorded_at`·`causation_id`·`correlation_id`를 갖는다.
- 생성 명령의 idempotency는 `(principal, command type, 클라이언트 `command_id`)`로 **id 발급 전에** 조회한다. 적중하면 저장된 결과를 반환하고 새 stream을 만들지 않는다. 같은 key·다른 요청 digest는 `Conflict`다.
- S-01은 요청 주체가 구성원인 사안만 돌려준다(deny-by-default). 1.1의 구성원은 소유자 한 명이다. 목록은 ledger 전역 위치 checkpoint를 가진 projection이며 조회 때 checkpoint에서 head까지 따라잡은 뒤 읽는다.
- 시각은 UTC epoch µs `i64`(`ClockPort::now_micros`, 신규), ID는 UUIDv7(`IdPort::next_uuid`의 운영 adapter). 클라이언트에는 전역 위치 대신 서버가 인증한 불투명 cursor token(AEAD)만 준다.
- 비밀번호는 계정별 salt의 Argon2id, 세션은 HttpOnly·SameSite=Strict 쿠키이며 만료·서버 측 폐기를 둔다. 모든 쓰기(서버 함수·`/api/presence` 포함)는 Origin이 요청 Host와 일치해야 한다. 없는 계정도 같은 비용의 해시 검증을 거친다. 비밀번호·세션 값은 로그에 남기지 않는다.
- 비밀(DB 비밀번호, cursor 키, 데모 계정 비밀번호)은 커밋하지 않는 env 파일로 주입한다. fixture는 비밀번호 값이 아니라 `password_env` 이름만 갖는다.
- 이미지는 하나(`/app/server`, `/app/daemon`, `/app/cli`, ENTRYPOINT 없음, 기본 CMD `/app/server`). 이름은 CONVENTIONS의 Naming Lexicon을 따른다(명령 `OpenTopic`, 이벤트 `TopicOpened`; Create 금지).
- 시드 fixture/JSON 결과 스키마는 버전 필드를 갖고 사람·사안·content handle·결과 버전·cursor token을 담는다. 시드의 명령 key는 fixture가 정하는 안정 값이라 재실행하면 같은 결과가 나온다. 이미 있는 계정은 바꾸지 않고 `existing`으로 보고한다.

**Never:** AI/ModelPort, 접근 정책 확장(entry 3), 영속화 conformance suite·`ContentStorePort` 확장(entry 4), SSE 갱신 구현(entry 8), Turso/RustFS/OIDC, MD 입력, HTTPS를 하지 않는다. 비밀번호 로그인 우회, 클라이언트가 보낸 사용자 ID 신뢰, 시드의 직접 DB 쓰기를 하지 않는다. 운영 composition root는 테스트 전용 시나리오 설정을 켜지 않는다. 레거시 artifact/comment 경로가 새 계약을 충족한다고 주장하지 않는다. Rust·SQLx 버전 핀은 바꾸지 않는다(uuid `v7` feature 활성화는 허용). 레거시 `ClockPort::now_millis`와 기존 호출자는 바꾸지 않는다.

**Decisions (사용자, 2026-10-14):** (1) 검증은 이 devcontainer(Debian trixie) 안에서만 한다. 툴체인·PostgreSQL·Playwright는 이 컨테이너에 설치해도 되고 컨테이너 밖(호스트 Arch)은 바꾸지 않는다. (2) 1.1의 `CommitPort`는 PostgreSQL 구현과 `application` 단위 테스트용 최소 인메모리 구현만 둔다. 계약 확장·conformance suite는 entry 4가 한다. (3) `OpenTopic` 필드는 제목·목적·제품 오너(요청자)만 둔다. 나머지 I7 필드는 후속 스토리가 한다. (4) 범위가 커도 한 계획으로 유지한다(Keep). (5) preflight(party mode) 해소안을 위 Always/Never에 반영한다.

## I/O & Edge-Case Matrix

| Scenario | Input / State | Expected Output / Behavior | Error Handling |
|----------|--------------|---------------------------|----------------|
| 로그인 후 사안 생성 | 시드 계정 + 올바른 비밀번호, `OpenTopic` | 세션 쿠키 발급, 사안 1건 commit, S-01에 목록 표시 | — |
| 잘못된 비밀번호/없는 계정 | 로그인 폼 | 동일한 일반 오류, 세션 없음 | 계정 존재 여부를 구분해 노출하지 않음 |
| 미인증 접근 | 쿠키 없음/만료/폐기 (화면·서버 함수·presence·SSE) | 로그인 화면 또는 401, 보호 DTO 미반환 | 쓰기는 거부 |
| Origin 불일치 쓰기 | 쿠키 있으나 Origin이 Host와 다르거나 없음 | 거부, commit 없음 | 오류 봉투 `Denied` |
| 더블 제출 | 같은 `command_id`로 `OpenTopic` 두 번 | 같은 결과, 사안 1건 | 다른 digest면 `Conflict` |
| expected version 불일치 | 동시 commit | 아무것도 commit 안 됨, `Conflict` | 화면에 실패 표시, 입력 보존 |
| 다른 계정의 S-01 | 계정 B가 A의 사안이 있는 DB에서 로그인 | B의 목록에 A의 사안·제목이 없음 | 빈 상태 표시 |
| 빈 목록 | 사안 없음 | S-01 "아직 없음"과 시작 행동 | — |
| 쓰기 직후 읽기 | commit 직후 S-01 조회 | projection이 따라잡아 새 사안을 포함 | 따라잡기 실패는 오류 상태 |
| 시드 재실행 | 동일 fixture | 같은 JSON 결과, 중복 없음 | 입력 오류는 non-zero 종료 |

</frozen-after-approval>

## Code Map

- `crates/server/src/main.rs:30-106` -- composition root; `DATABASE_URL`, lazy pg pool, 마이그레이션 미실행. `FakeId`·고정 `"member"` 두 identity·`AllowAllAuthorizationFilter` 제거 대상.
- `crates/server/src/lib.rs:24-35` -- `app_router_with_state`; 로그인/로그아웃 라우트, 세션 해석·Origin 검사 미들웨어를 여기에 합성.
- `crates/server/src/sse/mod.rs:272-281,369-391`, `crates/web/src/routes.rs:148,218` -- `current_principal()` 호출자 전부(테스트 `application/tests/identity_port.rs`·`authorization_filter.rs` 포함). 요청 컨텍스트 없는 `current_principal()`을 세션 자격을 받는 `authenticate`로 교체하고 호출자를 모두 옮긴다.
- `crates/application/src/ports/identity.rs:20-33` -- `IdentityPort`/`Principal{actor}`. `Actor`는 `ideapot_kernel::hashchain::Actor`; 계정 UUID를 `actor_id`에 넣는다.
- `crates/application/src/ports/determinism.rs:51-129` -- `ClockPort::now_millis`만 있음(AD는 µs) → `now_micros` 추가(`adapters/src/determinism.rs` `SystemClock`, `testkit/determinism_fakes.rs` `FakeClock` 구현). `IdPort::next_uuid`는 운영 adapter 없음 → UUIDv7 구현 추가.
- `crates/web/src/app_state.rs:20-59` -- `AppState`/`OnceLock` 주입; 주체는 요청별로 해석.
- `crates/web/src/routes.rs:92-327,431-575` -- 서버 함수 패턴(`import_artifact:144-183`); `Route::Home`/`Session`. Home을 S-01로 교체, 로그인 라우트 추가.
- `crates/web/src/components/session_list_home.rs` -- 정적 placeholder 목록(S-01 아님); 새 S-01 컴포넌트로 대체.
- `crates/application/src/services/command_handler.rs:29-35,105-230` -- load→fold→decide→append 패턴 참고(재사용 아님: AD-2 미충족).
- `crates/application/src/lib.rs:47-50` -- `EventWithMeta{recorded, provenance}`; causation/correlation 운반 경로 확인 후 재사용.
- `crates/application/src/ports/ledger.rs:111-163`, `crates/adapters/src/pg/ledger.rs` -- 단일 stream append; `CommitPort`는 같은 `events` 테이블·해시 체인·전역 advisory 순서 장벽을 쓰면서 다중 stream을 한 트랜잭션에 처리. `load_events_from(position)`이 projection 따라잡기에 쓰인다.
- `migrations/0001_events.sql` -- `stream_id UUID`, `recorded_at TIMESTAMPTZ`(µs 정밀), `command_id UUID`, `metadata JSONB`. 컬럼은 바꾸지 않는다. `0003_processed_commands`는 principal·type·digest·결과가 없어 레거시 경로 전용으로 두고 새 idempotency 테이블을 쓴다.
- `crates/domain/src/lib.rs:134-198` -- 닫힌 `DomainEvent`와 canonical encoder; `topic` 모듈·`TopicOpened` 추가. `domain`은 `kernel`만 의존(rand·tokio·serde_json 금지).
- `crates/application/src/projections/artifact.rs`, `ports/projection.rs`, `adapters/src/pg/projection.rs` -- projection은 comment 전용; topic 목록용 좁은 port(+checkpoint)를 새로 둔다(entry 4가 `ProjectionStorePort`로 통합).
- `crates/application/src/testkit/fakes.rs`, `crates/adapters/tests/pg_ledger.rs` -- fake/testcontainers 패턴 재사용.
- `crates/cli/src/main.rs:1-20` -- 자리표시자; `admin account create|reset`, `seed`, `migrate` 추가. `crates/cli/Cargo.toml`에 `pg` 연결. 마이그레이션은 `ideapot_adapters` 한 함수를 CLI·서버 기동이 공유(sqlx advisory lock).
- `crates/daemon/` -- 이미지에 실행 파일만 포함, 동작 확장 금지.
- 신규 의존성: `argon2`, AEAD(`chacha20poly1305`), uuid `v7` feature — `adapters`에만 둔다. `deny.toml` 라이선스 통과 확인.
- `docker-compose.yml` -- postgres만 있음(`postgres:18` 비고정, 커밋된 자격 증명); `app`·`seed`(일회성, 앱 이미지의 `/app/cli`)·`playwright` 서비스와 profile `e2e` 추가, 자격 증명은 `.env`.
- 신규: `Dockerfile`(`dx bundle` 산출물 복사; WASM·Tailwind CSS 포함), `e2e/{package.json,playwright.config.ts,tracer.spec.ts,fixtures/tracer.json}`.
- `xtask/src/main.rs:77-121,358-513` -- 의존 방향·daemon-not-pg 게이트; 새 의존이 위반하지 않는지 확인.
- 변경 금지: `crates/positive-controls/*`, 레거시 스키마·이벤트(`0001`–`0006`).
- 화면: S-01은 spine-only(`ux-…/EXPERIENCE.md:59,146-151`) — 빈/로딩/오류 상태. 루트에 hydration 표지, 목록에 반영된 cursor 표지(`data-` 속성), 선택자는 역할+접근 가능한 이름.

## Tasks & Acceptance

**Execution:**
- [ ] `migrations/0007_*.sql` -- account·auth_session·content·command_idempotency·topic 목록 projection+checkpoint -- 토대
- [ ] `crates/domain/src/topic/` -- `OpenTopic`·`TopicOpened`(`ContentRef`)·`decide` -- AD-3·AD-4
- [ ] `crates/application/` -- `CommitPort`·최소 `ContentStorePort`·`OpenTopic` handler(idempotency 선조회)·`authenticate`·topic 목록 query(catch-up) -- AD-2
- [ ] `crates/application` + `adapters` -- `ClockPort::now_micros`, UUIDv7 `IdPort`, cursor token(AEAD) -- 단위·ID 규약
- [ ] `crates/adapters/` -- pg `CommitPort`·content·Argon2id 계정·세션·projection 저장, 공유 `migrate` -- 영속화
- [ ] `crates/wire/` -- 사안·로그인 DTO, 오류 봉투 -- 전송 계약
- [ ] `crates/server/`, `crates/web/` -- 세션 identity 전환(서버 함수·SSE·presence), 로그인/로그아웃, Origin 검사, 로그인·S-01·사안 열기 화면 -- UI 한 줄
- [ ] `crates/cli/` -- `admin account`, `migrate`, `seed --fixture --json` -- 시드 규약
- [ ] `Dockerfile`, `docker-compose.yml`, `.env.example` -- 단일 이미지, `app`+`postgres`, profile `e2e` -- 컨테이너
- [ ] `e2e/` -- Playwright 틀, `tracer.spec.ts`(test identity = 제목 접미사로 분리, 다른 계정 부재 단언) -- verify
- [ ] 테스트 -- I/O 매트릭스 전 행(잘못된 비밀번호, 만료, Origin, 더블 제출, conflict, 타 계정 부재, 따라잡기)
- [ ] `README.md` -- 실행·시드·e2e 문서

**Acceptance Criteria:**
- Given compose e2e profile, when `e2e/tracer.spec.ts`를 실행하면, then 시드 계정으로 로그인해 만든 사안이 S-01에 보이고 다른 시드 계정의 S-01에는 없으며 테스트가 통과한다.
- Given 쿠키가 없거나 만료·폐기됐을 때, when 보호 화면·서버 함수·presence·SSE·`OpenTopic`을 요청하면, then 거부되고 commit이 없다.
- Given `cli seed --fixture f --json`을 두 번 실행하면, then AD-2로 commit되고 두 번째는 같은 JSON(스키마 버전·사람·사안·content handle·결과 버전·cursor token)이며 사안이 늘지 않는다.
- Given 운영 composition, when 서버가 기동하면, then 테스트 시나리오 설정과 가짜 adapter가 꺼져 있다.
- Given `TopicOpened` 저장 바이트, when 검사하면, then 제목·목적 본문이 없고 `ContentRef`만 있다.

## Implementation Notes

- 환경(오케스트레이터가 devcontainer에 준비): `. $HOME/.cargo/env`로 Rust 1.96.0(+wasm32), PostgreSQL 18.6이 `127.0.0.1:5432`에서 실행 중(role/db `ideapot`/`ideapot`, `DATABASE_URL=postgres://ideapot:ideapot@127.0.0.1:5432/ideapot`). dioxus-cli 0.7.10은 `/tmp/dx-install.log`에 설치 중이며 끝나면 `dx`가 PATH에 있다. Node 20 사용 가능; Playwright·브라우저는 구현자가 `sudo`로 설치한다. Docker는 없다.

- Generic `CommitPort::commit` now accepts one batch with expected versions for every involved stream, multiple ledger events, content writes, and idempotency keyed by principal/command type/scope marker/key. The PostgreSQL adapter validates all expected versions under the ledger ordering barrier before writes; the application testkit provides a lock-atomic in-memory implementation.
- `ClockPort::now_micros` has a default implementation derived from `now_millis * 1_000` to preserve existing adapters; the PostgreSQL runtime clock overrides it for microsecond precision.
- Dioxus server functions execute in request tasks that do not inherit the Tokio task-local `RequestIdentity`; authentication middleware therefore adds the resolved `Principal` as a request extension, and server functions read it from `FullstackContext` after trying `IdentityPort::current_principal()`. This retains `current_principal()` compatibility for existing SSE/legacy consumers while obtaining the authenticated session identity for Dioxus handlers.
- Legacy SSE numeric cursor handling and legacy artifact ownership checks remain out of scope for this tracer story; the new topic list cursor remains opaque and the topic list is owner-filtered.
- The PostgreSQL commit and catch-up transactions use READ COMMITTED around the shared advisory barrier so statements after a wait see committed receipts and projection checkpoints.
- New event rows carry a metadata timestamp-unit marker; ledger readers reconstruct those timestamps in µs and retain legacy rows' ms interpretation. Authentication middleware redirects protected pages to `/login` and rejects protected server-function, SSE, and presence paths before handlers run.
- Production composition keeps `SharedRenderer` and uses a private fail-closed acquisition adapter because legacy imports accept caller-supplied filesystem paths; server-side filesystem acquisition is disabled until scoped. The retained multi-thread Tokio startup runtime keeps SQLx pool-maintenance tasks running. The Docker image places bundle assets beside `/app/server` under `/app/public`.

### I/O matrix verification

| Matrix row | Test(s) | Command | Result |
|---|---|---|---|
| Login and open a topic | `a topic opened by one account is visible only to its owner`; `pg_password_failures_do_not_disclose_account_existence_and_topic_commit_is_atomic_and_catchup_is_owner_scoped` | `PLAYWRIGHT_BASE_URL=http://127.0.0.1:8081 TRACER_OWNER_PASSWORD=seed-rerun-owner-password TRACER_OBSERVER_PASSWORD=seed-rerun-observer-password npx --prefix e2e playwright test --config=e2e/playwright.config.ts e2e/tracer.spec.ts`; `DATABASE_URL=postgres://ideapot:ideapot@127.0.0.1:5432/ideapot cargo test -p ideapot-adapters --features pg --test pg_tracer -- --ignored` | Passed |
| Wrong password and unknown account return the same generic login error | `unauthenticated clients cannot open topics, post presence, or subscribe`; `pg_password_failures_do_not_disclose_account_existence_and_topic_commit_is_atomic_and_catchup_is_owner_scoped` | `PLAYWRIGHT_BASE_URL=http://127.0.0.1:8081 TRACER_OWNER_PASSWORD=seed-rerun-owner-password TRACER_OBSERVER_PASSWORD=seed-rerun-observer-password npx --prefix e2e playwright test --config=e2e/playwright.config.ts e2e/tracer.spec.ts`; `DATABASE_URL=postgres://ideapot:ideapot@127.0.0.1:5432/ideapot cargo test -p ideapot-adapters --features pg --test pg_tracer -- --ignored` | Passed |
| Unauthenticated screen, server function, presence, and SSE | `unauthenticated clients cannot open topics, post presence, or subscribe` | `PLAYWRIGHT_BASE_URL=http://127.0.0.1:8081 TRACER_OWNER_PASSWORD=seed-rerun-owner-password TRACER_OBSERVER_PASSWORD=seed-rerun-observer-password npx --prefix e2e playwright test --config=e2e/playwright.config.ts e2e/tracer.spec.ts` | Passed |
| Origin mismatch rejects a write without running it | `mismatched_or_missing_origin_returns_denied_without_running_write` | `cargo test -p ideapot-server --lib mismatched_or_missing_origin_returns_denied_without_running_write` | Passed |
| Concurrent double submission commits one topic | `concurrent_double_submit_commits_one_topic_and_returns_one_result` | `cargo test -p ideapot-application --test topic_opening concurrent_double_submit_commits_one_topic_and_returns_one_result` | Passed |
| Expected-version mismatch in a multi-stream batch commits nothing | `version_mismatch_rejects_multi_stream_batch_without_partial_commit` | `cargo test -p ideapot-application --test topic_opening version_mismatch_rejects_multi_stream_batch_without_partial_commit` | Passed |
| Another account cannot see the owner’s topic | `a topic opened by one account is visible only to its owner`; `pg_password_failures_do_not_disclose_account_existence_and_topic_commit_is_atomic_and_catchup_is_owner_scoped` | `PLAYWRIGHT_BASE_URL=http://127.0.0.1:8081 TRACER_OWNER_PASSWORD=seed-rerun-owner-password TRACER_OBSERVER_PASSWORD=seed-rerun-observer-password npx --prefix e2e playwright test --config=e2e/playwright.config.ts e2e/tracer.spec.ts`; `DATABASE_URL=postgres://ideapot:ideapot@127.0.0.1:5432/ideapot cargo test -p ideapot-adapters --features pg --test pg_tracer -- --ignored` | Passed |
| Empty topic list | `a topic opened by one account is visible only to its owner`; `pg_password_failures_do_not_disclose_account_existence_and_topic_commit_is_atomic_and_catchup_is_owner_scoped` | `PLAYWRIGHT_BASE_URL=http://127.0.0.1:8081 TRACER_OWNER_PASSWORD=seed-rerun-owner-password TRACER_OBSERVER_PASSWORD=seed-rerun-observer-password npx --prefix e2e playwright test --config=e2e/playwright.config.ts e2e/tracer.spec.ts`; `DATABASE_URL=postgres://ideapot:ideapot@127.0.0.1:5432/ideapot cargo test -p ideapot-adapters --features pg --test pg_tracer -- --ignored` | Passed |
| Read-after-write projection catch-up | `pg_password_failures_do_not_disclose_account_existence_and_topic_commit_is_atomic_and_catchup_is_owner_scoped`; `a topic opened by one account is visible only to its owner` | `DATABASE_URL=postgres://ideapot:ideapot@127.0.0.1:5432/ideapot cargo test -p ideapot-adapters --features pg --test pg_tracer -- --ignored`; Playwright command above | Passed |
| Seed rerun produces the same JSON and no duplicate topic | `seed_rerun_emits_identical_json_and_preserves_existing_accounts` | `DATABASE_URL=postgres://ideapot:ideapot@127.0.0.1:5432/ideapot cargo test -p ideapot-cli --test seed_rerun -- --ignored` | Passed |
- Post-review native release run: `PLAYWRIGHT_BASE_URL=http://127.0.0.1:8083 TRACER_OWNER_PASSWORD=seed-rerun-owner-password TRACER_OBSERVER_PASSWORD=seed-rerun-observer-password npx --prefix e2e playwright test --config=e2e/playwright.config.ts e2e/tracer.spec.ts` — 2/2 passed against the newly bundled release server, including root redirect, protected open-topic API, owner-only listing, and hydration.
- `dx bundle --platform web -p ideapot-server --release --out-dir /tmp/ideapot-release-reviewed` completed and emitted `/tmp/ideapot-release-reviewed/server` and `/public`; dx/Dioxus version mismatch and wasm-opt DWARF warnings were nonfatal. Docker image/compose execution remains unavailable because Docker is absent.

## Plan Change Log

## Review Triage Log

- high / patch — `Dockerfile:20` copied the bundle outside Dioxus's executable-adjacent `/app/public` path, so SSR output could not hydrate; the copy now installs `/app/dist/public` at `/app/public`, matching the executable-relative asset lookup.
- high / patch — `crates/adapters/src/pg/topic_store.rs:113-140,327-345` acquired the advisory barrier after establishing a SERIALIZABLE snapshot, so a waiter could miss the earlier idempotency receipt or checkpoint; READ COMMITTED now gives post-barrier statements fresh snapshots while the barrier serializes writers.
- high / patch — `crates/adapters/src/pg/topic_store.rs:219-248` stored µs values but `crates/adapters/src/pg/ledger.rs:466-613,671-679` reconstructed them as ms, changing event hashes; new generic commit metadata marks µs rows and the reader restores their stored µs while preserving legacy ms rows.
- high / patch — `crates/server/src/auth.rs:118-141` dispatched unauthenticated root/session and `/api/*` requests; protected pages now redirect to login and protected API/SSE/presence requests return 401, while login/logout and public assets remain reachable.
- medium / patch — `crates/server/src/main.rs:11-13,50-52` installed test-only acquisition/rendering stubs despite production composition forbidding fakes; composition now uses `SharedRenderer` and a private fail-closed acquisition adapter, with direct filesystem access disabled.
- medium / patch — `crates/server/src/main.rs:31-52` drove SQLx pool migration on a current-thread runtime that stopped being polled after startup; the retained multi-thread runtime keeps pool-maintenance and cleanup work progressing for the process lifetime.
- Quick lens (orchestrator review, loop 0):
- high / patch — `crates/server/src/main.rs:51-52`: `LocalFileAdapter` in the composition let any authenticated account read arbitrary server files through legacy `import_artifact(file_path)` (verified: its acquire implementation called `tokio::fs::read(PathBuf::from(uri))` without restriction); fixed with a private fail-closed `AcquisitionPort` returning `AcquisitionError` for all requests.
- medium / patch — `docker-compose.yml:42` + `README.md:151-152`: `--abort-on-container-exit` stops the stack when the one-shot `seed` exits 0, before `playwright` runs; fix: `docker compose --profile e2e run --rm --build playwright` then `down -v`. Unexercised here (no Docker).
- low / defer — `crates/adapters/src/determinism.rs:55-62`: `UuidV7Id::next_event_id` is a process-local counter from 0, so `metadata.event_id` repeats across processes; pre-existing contract (`IdPort::next_event_id` is session-local; the baseline composition used `FakeId::new(1,1)`), no DB constraint depends on it. Recorded in deferred-work.
- low / rejected — `crates/web/src/routes.rs:151-152`: reused `command_id` with a different digest surfaces as a generic server-function error (HTTP 500) instead of the `Conflict` envelope; real but reachable only by a client bug, the UI still shows the failure and keeps the input, and a typed server-function error is more than a direct correction.
## Design Notes

세션: 256비트 난수 토큰을 쿠키로 주고 서버에는 SHA-256만 저장, 절대 만료(기본 12h)와 `revoked_at`. 생성 명령의 대상 stream은 "새 stream" 표지 하나로 idempotency 범위를 잡는다(stream id는 key 적중 확인 뒤 발급). e2e는 DB 하나를 공유하고 test identity(제목 접미사)로 분리한다 — 사안이 구성원 범위로만 보이므로 서로 간섭하지 않는다. 포트 8080(`IP`/`PORT` env). 계정 잠금·속도 제한은 1.1 밖이며 사설망 데모의 알려진 한계다. Rust 1.96·SQLx 0.8은 AD 핀(1.99/0.9)과 어긋나 있으며 별도 정리 대상이다.

후속 범위: `CommitPort` 계약 확장·memory fake·conformance는 entry 4. `OpenTopic`의 요구·제약·불변 조건·원하는 산출물·관련 구성원과 갱신은 entry 5가 I7을 덮지만 그 description·verify는 목적·불변 조건·관련 구성원만 적는다. 요구·제약·원하는 산출물과 제품 오너 갱신은 어떤 entry에도 명시돼 있지 않다.

## Verification

**Commands:**
- `cargo test --workspace` -- expected: 통과
- `cargo clippy --workspace -- -D warnings && cargo fmt --check && cargo xtask check-license-headers` -- expected: 통과 (xtask 의존 방향 게이트도 포함)
- `cargo test -p ideapot-adapters --features pg -- --ignored` -- expected: pg 통합 통과
- 컨테이너 안에서 PostgreSQL 18을 띄우고 이미지가 복사할 `dx bundle` 산출물과 같은 것으로 `/app/cli migrate`·`seed --fixture e2e/fixtures/tracer.json --json`·서버를 실행한 뒤 `PLAYWRIGHT_BASE_URL=http://127.0.0.1:8080 npx playwright test e2e/tracer.spec.ts` -- expected: 통과 (같은 spec, compose 없이)

**Manual checks (if no CLI):**
- 이미지 빌드·compose 실행은 이 devcontainer에서 불가(Docker daemon 없음, user namespace·권한 없음). Docker 가능한 환경에서 `docker compose --profile e2e run --rm --build playwright`로 실행하고 이후 `docker compose --profile e2e down -v`로 정리한다. 이 실행에서는 미검증으로 보고한다.
- 브라우저로 로그인 → 사안 열기 → S-01 목록 확인.

## Code Review

### 2026-10-15

**Code review complete.** 0 `decision-needed`, 14 `patch`, 1 `defer`, 4 rejected.

All four lenses completed: `blind-hunter`, `edge-case-hunter`, `verification-gap`, and `intent-alignment`. Review snapshot: baseline `dc347574aa96cf5a53cd552cb77b467404145e50` through the working tree, including untracked files (69 files, +4509/-475). The user approved all 14 patches; they are now applied and verified. Ticket status remains `built`.

Triage assigned raw findings 1–10 to blind-hunter, 11–15 to edge-case-hunter, 16–18 to verification-gap, and observations 19–23 to intent-alignment. Each raw finding received its own verdict before grouping; duplicate members below retain their individual verdicts and shared evidence.

- [x] [Review][Patch] Compile and package the application stylesheet [Dockerfile:9] — **medium; #1, blind-hunter.** `App` links `/style/tailwind.css`, but the image build neither compiles `style/tailwind.css` nor installs that URL; `Dioxus.toml` supplies no Tailwind input/output configuration. The available bundle has no stylesheet at that URL; the runtime probe returned 404. Configure stylesheet generation and package the output.
- [x] [Review][Patch] Reuse the command ID for unresolved topic submissions [crates/web/src/routes.rs:692] — **medium; #2, blind-hunter.** Each click mints a new UUID. If commit succeeds but its response is lost, retrying the retained inputs commits a second topic instead of retrieving the first result. Retain the submitted command ID and payload until the logical submission is resolved.
- [x] [Review][Patch] Preserve edits made during topic submission [crates/web/src/routes.rs:704] — **medium; #3, blind-hunter.** The inputs remain editable while the request is pending, but success unconditionally clears both signals, discarding newer unsaved edits. Disable editing during submission or clear only unchanged submitted values.
- [x] [Review][Patch] Reject superseded topic-list responses [crates/web/src/routes.rs:653] — **medium for each of #4 and #12; blind-hunter+edge-case-hunter.** Mount-time loading and the post-command refresh independently assign the same signal. A delayed pre-command response can overwrite the newer list and hide a committed topic until reload. Sequence requests or discard superseded responses.
- [x] [Review][Patch] Return invalid credentials to a usable login surface [crates/server/src/auth.rs:43] — **medium for each of #5 and #13; blind-hunter+edge-case-hunter.** The normal HTML form navigates directly to `/api/login`; failed verification returns an empty 401 rather than the form with a generic error. Actual Chromium submission displayed its HTTP 401 error page with no application retry controls. Preserve a generic error and a retryable form for both unknown accounts and wrong passwords.
- [x] [Review][Patch] Run Argon2 work outside asynchronous request workers [crates/adapters/src/pg/accounts.rs:116] — **medium; #6, blind-hunter.** The HTTP handler directly awaits an adapter that performs memory-hard synchronous verification on its Tokio worker. Concurrent logins can occupy serving workers and delay unrelated requests and timers. Move owned hashing/verification work to blocking workers; this does not require the separately deferred rate-limiting feature.
- [x] [Review][Patch] Encode PostgreSQL credentials in generated connection URLs [docker-compose.yml:24] — **medium for each of #7 and #11; blind-hunter+edge-case-hunter.** PostgreSQL receives the raw password, while app, seed, and the host example interpolate it into URI userinfo without encoding. Delimiters or percent sequences change URI parsing or the password SQLx receives, so a healthy database can be unreachable. Preserve the raw database secret and correctly encode connection credentials.
- [x] [Review][Patch] Honor POSTGRES_USER in the host connection example [.env.example:3] — **medium; #8, blind-hunter.** Compose creates the configurable `POSTGRES_USER`, but the shell-sourced host `DATABASE_URL` hardcodes `ideapot`; changing the supported username breaks the documented native CLI/server setup. Derive the host URL username from the same setting.
- [x] [Review][Patch] Load the e2e configuration in the documented native command [README.md:148] — **medium; #9, blind-hunter.** `npx --prefix e2e` selects the executable but does not change the working directory. The root invocation omits `--config=e2e/playwright.config.ts`, so `use.baseURL` is not configured and relative page navigation cannot use `PLAYWRIGHT_BASE_URL`. Pass the configuration explicitly or run from `e2e`.
- [x] [Review][Patch] Wait for application HTTP readiness before Playwright [docker-compose.yml:65] — **medium for each of #10 and #14; blind-hunter+edge-case-hunter.** `service_started` does not establish that migrations and HTTP binding have completed. Seed completion is independent of app readiness, and neither the Playwright configuration nor its initial navigations waits for the listener. Gate browser execution on actual readiness. The missing gate is verified statically; Compose execution itself remains unverified.
- [x] [Review][Patch] Equalize cold-start verification for missing accounts [crates/adapters/src/pg/accounts.rs:112] — **medium; #15, edge-case-hunter.** Only a missing account initializes the lazy dummy hash, adding a full Argon2 hash before verification. Against the current server, known-wrong / first-unknown / warm-unknown requests took 299 / 588 / 298 ms respectively, all returning empty 401 responses. Initialize the dummy hash before accepting requests or unconditionally before selecting the verification hash.
- [x] [Review][Patch] Exercise the registered OpenTopic HTTP endpoint in rejection coverage [e2e/tracer.spec.ts:53] — **medium; #16, verification-gap.** The test uses `/api/open_topic`, but the current server registers `/api/open_topic10125255777279059125`. Middleware returns anonymous 401 for both; authenticated probes returned 405 for the test URL and a deserialization error from the real handler. Capture/replay the actual browser request or explicitly register a stable endpoint, then assert rejection and absence after the list has loaded.
- [x] [Review][Patch] Assert authentication failure after session revocation [crates/adapters/tests/pg_tracer.rs:152] — **medium; #17, verification-gap.** Existing coverage resolves the token before revocation and only checks that revocation updated a row. Removing `revoked_at IS NULL` from resolution would leave that test green while allowing retained cookies after logout. Assert resolution rejects the revoked token and replay the original cookie against a protected endpoint after logout.
- [x] [Review][Patch] Verify authenticated opaque cursor behavior [crates/adapters/src/pg/topic_store.rs:39] — **medium; #18, verification-gap.** Coverage checks nonempty tokens and retry equality, not the AEAD contract. Returning plaintext ledger positions would pass those assertions. With a known test key, authenticate/decrypt command and list cursors to the correct committed positions and reject a modified token.
- [x] [Review][Defer] Establish exact image/Compose acceptance evidence [Dockerfile:9] — **maybe-false, medium if broken; #19, intent-alignment.** Deferred: native execution does not establish the image/Compose acceptance criterion, and Docker is unavailable in this container. Whether the exact packaged flow succeeds is unverified. Settle it with a clean image build and `docker compose --profile e2e run --rm --build playwright` in a Docker-capable environment, covering the seed rerun comparison and browser flow.

#### Exercised verification

- Built the current server and CLI: `/home/lunarpulse/.cargo/bin/cargo build --offline --target-dir /tmp/tracer-bisect-target -p ideapot-server -p ideapot-cli` — passed.
- Created an isolated PostgreSQL database, ran the current CLI migrations and account creation, and launched the newly built server alongside a copy of an existing public bundle. This is native server evidence, not a clean image build or a fresh client bundle.
- Chromium wrong-password submission reproduced the unusable HTTP 401 page. HTTP probes confirmed valid login issues a session, both real and nonexistent topic URLs receive anonymous 401, and only the hashed URL dispatches the topic handler.
- The real OpenTopic endpoint returned 200 twice for one command ID with identical results and one topic ID; the real S-01 endpoint returned that topic at version 1.
- Measured the cold dummy-hash path and observed the stylesheet 404 as described above. No full test suite, fresh bundle build, or Compose run was performed.
- Closed the browser, stopped the server, and removed the isolated database and copied runtime directory.

#### Applied patch verification

All 14 patches were applied following the user's approval. Original findings above describe the pre-patch state.

- Dioxus now compiles `../../style/tailwind.css` relative to the selected `crates/server` package and emits `public/style/tailwind.css` into the bundle. The generated source-tree output is ignored. The final release server served 23,292 bytes of compiled CSS with HTTP 200 and no unprocessed `@import "tailwindcss"`, `@source`, or `@theme` directives.
- Topic form state retains the unresolved request for identical retries, replaces it for changed input, locks both inputs during submission, and uses a list-request generation guard. Baseline Chromium reproductions showed two topics after a lost response, a newly committed topic disappearing after stale delivery, and newer input erased during a pending request. Patched Chromium smoke showed one command ID/one visible topic, disabled pending inputs, and the new topic retained after stale delivery.
- Rejected logins redirect to `/login?error=invalid` with the same generic, retryable form and no session. Chromium verified the alert and subsequent successful sign-in. Argon2 creation/reset/verification run on blocking workers; both known and unknown verification initialize the same cached dummy hash before selecting their verification hash.
- Connection configuration uses credential-free URLs plus SQLx `PGUSER`/`PGPASSWORD`/`PGDATABASE`, avoiding URI escaping entirely. Native shell-sourced configuration, CLI migration, stable seed reruns, and the release server worked with a custom username and a password containing URI-significant characters. The README command now explicitly loads `e2e/playwright.config.ts`.
- Executed the exact Compose readiness Node program natively: a 503 followed by 200 retried successfully; a silent TCP listener caused exit 1 with the readiness timeout message after 60.3 seconds. This verifies the bounded readiness program, not Docker orchestration.
- `cargo test --offline --workspace` — 369 passed, 17 ignored.
- `cargo test --offline -p ideapot-adapters --features pg --test pg_tracer -- --ignored` — 1 passed, including revoked-token rejection and authenticated command/list cursors with tamper rejection.
- `cargo test --offline -p ideapot-cli --test seed_rerun -- --ignored` — 1 passed.
- `cargo clippy --offline --workspace -- -D warnings`, `cargo fmt --check`, and `cargo xtask check-license-headers` — passed.
- `dx bundle --platform web --package ideapot-server --release --out-dir /tmp/ideapot-patches-final` — completed. Existing dx 0.7.10/Dioxus 0.7.9 mismatch diagnostics and wasm-opt's DWARF failure remain nonfatal; no toolchain pins changed.
- Against that final bundle, `PLAYWRIGHT_BASE_URL=http://127.0.0.1:8097 npx --prefix e2e playwright test --config=e2e/playwright.config.ts e2e/tracer.spec.ts` — 4/4 passed with synthetic account passwords supplied only through environment variables. Coverage includes delayed initial-list delivery, lost-response retry/new submissions/pending fields, two-account isolation, original-cookie replay after logout, generic login failure, and anonymous replay of the captured real OpenTopic request followed by a loaded owner-list absence check.
- Exact image/Compose execution remains deferred and unverified because Docker is unavailable. No deferred or rejected item was changed, no commit was created, and the ticket remains `built`.

#### Rejected

- **false; #20, intent-alignment:** Requiring one browser test to start with `admin account create` exceeds the acceptance criteria. The specified browser flow uses seeded accounts, and the CLI and browser slices overlap through the real account adapter; the observation does not establish a defect.
- **false; #21, intent-alignment:** Treating missing general PostgreSQL multi-stream/failure-injection conformance as unfinished 1.1 conflicts with the explicit decision to leave the conformance suite to entry 4. The narrower production topic transaction exists.
- **false; #22, intent-alignment:** Treating process-local event IDs as a new tracer regression is refuted by the pre-existing `IdPort::next_event_id` contract and baseline counter implementation. This already has a deferred-work entry; no duplicate is added.
- **false; #23, intent-alignment:** Requiring a complete legacy artifact/comment/SSE ownership cutover contradicts the explicit topic-tracer boundary and documented legacy exclusions. The new authenticated topic slice is implemented; the broader interpretation is not an acceptance criterion.
