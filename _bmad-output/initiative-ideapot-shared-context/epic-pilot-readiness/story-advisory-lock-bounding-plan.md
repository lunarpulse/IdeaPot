---
title: 'advisory-lock guard 연결 bounding'
type: 'refactor'
ticket: '6'
created: '2026-11-12'
status: 'built'
baseline_revision: 'fc4ae358303a70de7a893a886f73252150890536'
route: 'full'
route_source: 'auto'
risk: 'medium'
review: 'quick'
review_source: 'pinned'
lenses_ran: []
review_loop_iteration: 0
followup_review_recommended: false
context:
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-pilot-readiness/epic-pilot-readiness.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-pilot-readiness/tickets.toml'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/deferred-work.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/architecture-ideapot-shared-context/architecture-ideapot-shared-context.md'
warnings: ['oversized']
deferred: []
---

표기: Code Map의 "확인"은 HEAD `fe73058` working tree와 `~/.cargo/registry/src/*/sqlx-core-0.9.0`·`sqlx-postgres-0.9.0`(Cargo.lock의 sqlx 0.9.0)에서 읽어 확인한 이름·줄이다. `[INFERENCE]`는 읽은 코드에서 추론했고 이 엔트리의 PG 테스트가 확정할 사항이다. 구현은 Main이 정한 별도 git worktree와 그 worktree의 cargo target에서 하며, 그 밖의 규칙은 `local://impl-rules.md`를 따른다(`crates/web/**`·`e2e/**` 수정 없음, `Cargo.lock` 변경 없음 — 새 의존성이 없다).

<intent-contract>

## Intent

**Problem:** `PgTopicStore::acquire_command_guard`는 main pool에서 연결을 받아 곧바로 `.detach()`하고 그 세션에서 session-level `pg_advisory_lock`을 잡는다. sqlx 문서대로 detach는 pool 계수에서 빠지므로 main pool이 대체 연결을 열 수 있고, 진행 중인 guard 명령 수(모델 I/O를 기다리는 질문 포함)와 취소된 잠금 대기의 고아 backend 수만큼 PostgreSQL 연결이 한도 없이 늘어난다(retro action 6, deferred-work "epic-team-demo retrospective (2026-10-24)").

**Approach:** adapter가 소유하는 전용 guard pool(크기 = 설정 한도, 기본 main pool `max_connections`×4)을 `PgTopicStore`에 두고, guard 세션을 그 pool에서 받아 `close_on_drop()`으로 닫히게 해 열린 guard 세션 수가 한도를 넘지 못하게 한다. 한도가 차면 main pool의 `acquire_timeout`만큼 FIFO로 기다린 뒤 기존 `PortError::Unavailable` 경로로 닫힌 거절을 하며, 잠금의 key·범위·재진입·해제 의미는 바꾸지 않는다.

## Boundaries & Constraints

**Always:**

- **잠금 의미 불변.** 잠금 SQL(`pg_advisory_lock(hashtextextended(jsonb_build_array('ideapot:command-execution', principal, command_type, scope_marker, key)::text, 0))`), session-level 범위, key 5요소, "guard drop = 세션 종료 = 잠금 해제"(취소 포함), 같은 key 대기·다른 key 독립은 그대로다. `CommandExecutionGuard`·`CommitPort` trait, 모든 application 호출처, `commit()`·`lookup_idempotent()`·ledger barrier(`pg_advisory_xact_lock(PG_ADVISORY_LEDGER_NS, PG_ADVISORY_LEDGER_BARRIER)`)는 바꾸지 않는다.
- **guard 세션은 pool로 돌아가지 않는다.** `acquire()` 직후, 잠금 query보다 먼저 `close_on_drop()`을 건다. PostgreSQL advisory lock은 세션 안에서 재진입되므로 잠금을 쥔(또는 대기 query가 진행 중인) 세션이 pool에 돌아가 다른 명령에 재사용되면 같은 key의 두 명령이 동시에 통과한다 — 이것이 금지 사유다. `detach()`·`leak()`은 쓰지 않는다(detach는 한도를 없앤다).
- **한도 = adapter가 연 guard 세션 수.** guard pool `max_connections(limit)`, `min_connections(0)`, `idle_timeout(None)`, `max_lifetime(None)`, `acquire_timeout` = main pool의 `get_acquire_timeout()`, 연결 옵션 = main pool `connect_options()` 복제 + `application_name = "ideapot-command-guard"` + 시작 옵션 `client_connection_check_interval=1000`. `connect_lazy_with`로 만들어 생성자가 동기이고 tokio 런타임 밖(`compose_pg`)에서도 task를 spawn하지 않는다.
- **취소된 대기는 서버에서도 끝난다.** 잠금을 기다리던 future가 취소되면 세션이 닫히고, `client_connection_check_interval` 때문에 대기 중이던 backend가 1초 안에 끝나 잠금을 얻지 않고 사라진다. 이로써 서버 쪽 guard backend 수도 한도에 묶인다.
- **닫힌 거절, 새 oracle 없음.** pool 대기 초과(`sqlx::Error::PoolTimedOut`)는 기존 `database_error` → `PortError::Unavailable(_)`이고 서비스는 기존 매핑(`Storage`/`Unavailable`)을 쓴다. guard는 모든 호출처에서 인가·존재 판정과 replay보다 먼저 잡히고(예: `member_snapshot`, `ai_session` AskQuestion, agreement) 대기 시간은 전체 부하에만 의존하므로 대상의 존재·권한과 무관하게 같은 응답이다. 거절은 쓰기 0이며 같은 command id 재시도는 기존 idempotency로 안전하다.
- **설정.** 환경 변수 `IDEAPOT_PG_COMMAND_GUARD_CONNECTIONS`(서버·daemon·CLI 공통, `PgTopicStore::from_env`가 읽음). 없음·빈 문자열 → 기본 `min(1000, max(1, main max_connections × 4))`. 그 밖의 값은 1..=1000 정수여야 하고, 아니면 시작 실패 `IDEAPOT_PG_COMMAND_GUARD_CONNECTIONS must be an integer from 1 to 1000`. `CURSOR_KEY` 오류는 고정 문장 `CURSOR_KEY must be a 32-byte hexadecimal secret`로 바꿔 서버 시작 메시지가 지금과 같게 한다.
- **계측.** `from_env`가 시작 시 `tracing::info!(command_guard_connections = limit, ...)` 한 줄; 대기 초과 때 `tracing::warn!(limit, "command guard pool exhausted")`(key·principal·topic 필드 추가 없음); `acquire_command_guard` span에 `guard_wait_ms` 필드. sqlx의 기본 slow-acquire 경고(2초)는 그대로 둔다.
- Turso(`TursoCommit` process-local·file lock)와 memory(`MemoryCommitPort`) guard, 공용 conformance 시나리오와 transcript, 기존 PG 테스트는 바꾸지 않는다.

**Never:** 잠금 의미·key·범위 변경(transaction-level로 바꾸기, 같은 key 대기를 즉시 거절로 바꾸기 포함), `pg_advisory_unlock`을 비동기 drop에서 보내고 세션을 재사용하는 설계, guard를 main pool에서 받는 설계(Design Notes의 교착), 즉시 거절(fail-fast) 정책, 구성원별 공정성·rate limit, 새 `PortError` variant나 새 사용자 문장, 새 metric·의존성, `pg_cancel_backend` 같은 별도 정리 장치, migration, `serde_json::Value`, 새 `#[allow(clippy::...)]`, 기존 golden `.hex` 수정, 누가 어떤 알림을 받는지의 변화, `crates/web/**`·`e2e/**` 수정.

## I/O & Edge-Case Matrix

| 상황 | 입력 / 상태 | 결과 |
|---|---|---|
| 한도 안 | 동시 guard 명령 ≤ 한도 | 지금과 같은 결과·이벤트·receipt; guard 세션은 명령마다 새로 열고 끝나면 닫힘 |
| 포화 | 동시 guard 명령 K > 한도 G | 서버 `pg_stat_activity`의 `ideapot-command-guard` 세션 ≤ G; 나머지는 FIFO 대기 후 진행; K개 모두 정상 완료 |
| 대기 초과 | G개가 timeout보다 오래 보유 | 대기한 명령은 timeout 뒤 `PortError::Unavailable` → 서비스 기존 `Storage`/`Unavailable`; 쓰기 0; 대상 존재·권한과 무관하게 같음; 재시도는 같은 command id로 정상 처리 |
| 같은 key 동시 | 같은 (principal, command_type, scope, key) 여러 개 | 지금처럼 직렬화; 이벤트 1개, 나머지 replay로 같은 결과 |
| 대기 중 취소 | 같은 key 보유 중 대기 future drop | 세션 닫힘, 서버 backend 1초 안에 사라짐, 잠금 미획득, 슬롯 반납 |
| 보유 중 취소·오류 | guard 보유 task가 drop·panic | 세션 종료로 잠금 해제(지금과 같음) |
| DB 불가 | guard 세션 열기 실패 | `PortError::Unavailable`(지금과 같음) |
| 설정 | 없음·빈 값 / `0`·`abc`·`1001` | 기본값(main×4) / 시작 실패 고정 문장 |
| 런타임 밖 생성 | `compose_pg`처럼 `block_on` 밖에서 `PgTopicStore` 생성 | panic 없음(task spawn 없음) |
| Turso·memory | 모든 명령 | 변화 없음 |

</intent-contract>

## Code Map

- `crates/adapters/src/pg/topic_store.rs` — 확인: `PgTopicStore { pool, cursor }`(:40–44), `new`(:47–52), `from_env`(:54–61, `CURSOR_KEY` 오류가 `?`로 그대로 나감), `PgCommandExecutionGuard { _connection: PgConnection }`(:101–105), `acquire_command_guard`(:109–133: `self.pool.acquire().await…detach()` :117, session `pg_advisory_lock` :118–129), `lookup_idempotent`(:134–153, main pool), `commit`(:163–, `self.pool.begin()` :171, ledger barrier :178–183), `storage_error`(:1737–1739), `database_error`(:1844–1855, 42501만 `Denied`, 나머지 `Unavailable`). `#[cfg(test)]` 모듈 없음.
- `crates/adapters/src/pg/ledger.rs` — 확인: `PG_ADVISORY_LEDGER_NS`/`_BARRIER`(:101–102), writer barrier(:169–182), replay barrier(:438–450). 모두 main pool transaction 안의 `xact` 잠금 — 이 엔트리와 무관하고 불변.
- `crates/adapters/src/pg/migrate.rs` — 확인: `MIGRATION_LOCK` session 잠금(:24–50)은 pooled 연결에서 명시적 unlock — 범위 밖, 불변.
- `crates/application/src/ports/persistence.rs` — 확인: `CommandExecutionGuard`(:189–190, "dropping it releases the scoped command identity lock"), `CommitPort`(:193–207). 불변.
- guard 호출 순서(인가 전 획득) — 확인: `services/topic_command.rs` `member_snapshot`(:100–117, guard :107 → snapshot → 접근 판정), `services/ai_session.rs`(:362–367 guard → :368 replay → :382 접근), `map_commit`(:1500–1507 `Unavailable(_) => Storage`), `services/agreement.rs`(:713 guard → :714 접근), `services/attention/settings.rs` `set_notification_settings`(:88–141, guard :104). services 50개 guard 함수 heuristic 검사에서 guard를 쥔 채 다른 guard 함수를 부르는 곳 없음(중첩 획득 없음).
- 다른 backend — 확인: `crates/adapters/src/turso/commit.rs` `acquire_command_guard`(:214–), `crates/application/src/testkit/commit_memory.rs`(:137). 불변.
- 생성처 — 확인: `crates/server/src/main.rs` `compose_pg`(:73–79 `from_env(...).expect("CURSOR_KEY must be …")`), main pool `max_connections(5).connect_lazy`(:183–188, `block_on` 안), `compose_pg(pool)`(:192, 런타임 밖); `crates/daemon/src/main.rs`(:73–78, max 2, async 안); `crates/cli/src/main.rs`(:144 `from_env`, `database_pool` :1025–1031 max 2). 테스트는 `PgTopicStore::new(pool, key)`(pg_* 다수, conformance :198).
- sqlx 0.9 — 확인: `PoolConnection::close_on_drop`(sqlx-core `pool/connection.rs:97`, drop 시 `take_and_close`가 permit을 쥔 채 닫음 :157–176·:199–204), `detach` 문서 "effectively lets the application exceed the max_connections"(:101–116), `PoolOptions::new()` 기본값(`options.rs:143–166`: max 10, acquire_timeout 30s, idle 10분, lifetime 30분, `fair: true`, slow-acquire Warn 2s), `connect_lazy_with`(:579), `spawn_maintenance_tasks`(`inner.rs:507–528`, idle/lifetime 설정 시 `rt::spawn`), `Pool::connect_options`(`mod.rs:545`)·`options`(:567)·`size`(:535), `get_max_connections`/`get_acquire_timeout`(`options.rs:179`/`:267`); sqlx-postgres `PgConnectOptions::application_name`(`options/mod.rs:366`)·`options`(:436), `PgConnection::close`(`connection/mod.rs:162–172`, Terminate 후 shutdown).
- 테스트 기반 — 확인: `crates/adapters/tests/support/mod.rs` `start_pg_and_migrate`(:66–101, `DATABASE_URL` 있으면 throwaway DB, main pool max 5); `crates/adapters/tests/pg_persistence_conformance.rs` `fresh`(:134–211, 이전 main pool `close()`, pool 16, `PgTopicStore::new` :198, account seed :178–192), 테스트 전용 hold 세션 `.detach()`(:289, adapter 아님·불변); `crates/application/src/testkit/conformance/persistence.rs` command_guard 시나리오(:1084–1135, 동시 guard 최대 3); `crates/adapters/tests/pg_ledger.rs` 미허가 advisory waiter 조회(:1331–1346); `crates/adapters/Cargo.toml` `[[test]] required-features = ["pg"]`(:102–170).
- 실행·문서 — 확인: `xtask/src/main.rs` `cmd_conformance` PG 단계(:84–98); `.github/workflows/ci.yml` ignored PG 단계(:131–139); `README.md` conformance·PG 테스트 절(:333–399), Demo deployment(:99–123); `.env.example`(:13–42); `docker-compose.yml` `&app-env`(:40–61, daemon이 공유 :82); `deferred-work.md`(:96–97).

## Tasks & Acceptance

**Execution:**

- [ ] `crates/adapters/src/pg/topic_store.rs` —
  - `pub const PG_COMMAND_GUARD_APPLICATION_NAME: &str = "ideapot-command-guard";`, `pub const PG_COMMAND_GUARD_CONNECTIONS_ENV: &str = "IDEAPOT_PG_COMMAND_GUARD_CONNECTIONS";`.
  - `PgTopicStore`에 `command_guards: PgPool` 필드. `new(pool, cursor_key)`는 기본 한도로 `with_command_guard_limit(pool, cursor_key, limit: NonZeroU32)`를 부른다. guard pool 구성은 Boundaries 그대로(Design Notes 예시).
  - 순수 함수 `fn command_guard_limit(raw: Option<&str>, main_max_connections: u32) -> Result<NonZeroU32, &'static str>`(없음·빈 값 → 기본, 1..=1000 밖·비정수 → 고정 문장).
  - `from_env`: `CURSOR_KEY` 실패를 고정 문장으로, guard 한도 파싱, 시작 info 로그.
  - `pub fn command_guard_limit_value(&self) -> u32`(guard pool `options().get_max_connections()`; 테스트·로그용).
  - `PgCommandExecutionGuard { _connection: PoolConnection<Postgres> }`; `acquire_command_guard`는 guard pool `acquire` → `close_on_drop()` → 같은 잠금 SQL을 `&mut *connection`에 실행. `PoolTimedOut`이면 warn 후 `database_error`, span `guard_wait_ms` 기록. 주석(:114–116)을 새 소유 규칙으로 고친다.
  - `#[cfg(test)] mod tests`: 한도 파싱 표(없음, `""`, `"1"`, `"1000"`, `"0"`, `"1001"`, `"-1"`, `"abc"`, main 0·1·5·300 기본값 → 4·4·20·1000); 런타임 밖 생성 — 테스트 런타임의 `block_on` 안에서 `connect_lazy("postgres://u@127.0.0.1:1/x")` main pool을 만들고 그 밖에서 `PgTopicStore::new`가 panic 없이 한도 20을 가짐.
- [ ] `crates/server/src/main.rs` — `compose_pg`의 `.expect("CURSOR_KEY must …")`를 오류 문장을 그대로 내는 `unwrap_or_else(|error| panic!("{error}"))`로 바꾼다(문장은 adapter가 고정). 그 밖은 건드리지 않는다. daemon·CLI는 이미 `?`라 변경 없음.
- [ ] `crates/adapters/tests/pg_command_guard.rs`(새, `#[ignore = "requires DATABASE_URL or Docker when run explicitly"]`, `mod support;`) + `crates/adapters/Cargo.toml` `[[test]] name = "pg_command_guard" required-features = ["pg"]` — 세 테스트(Design Notes "테스트 설계"):
  1. `pg_command_guard_connections_stay_within_limit` — G=3, 서로 다른 principal 12개의 `set_notification_settings`(DailySummary/Immediate)를 gate decorator로 동시에; 포화 구간 서버측 수 == 3 연속, 진입 수 최대 == 3, 12개 모두 `Ok`·principal마다 이벤트 1·설정 반영; 끝난 뒤 5초 안에 서버측 0. 이어서 같은 (principal, command id) 4개 동시 → 모두 같은 `Ok`, 이벤트 1.
  2. `pg_cancelled_guard_wait_leaves_no_server_session` — G=2, key A 보유 중 같은 key 대기 task를 abort → 5초 안에 서버측 1·미허가 advisory waiter 0; 다른 key 즉시 획득; A drop 후 서버측 0.
  3. `pg_exhausted_guard_pool_refuses_closed` — main pool `acquire_timeout(500ms)`, G=1; 보유 중 다른 key `acquire_command_guard` → `Err(PortError::Unavailable(_))`(400ms 이상 5초 미만), 같은 상황의 `set_notification_settings` → `Err(AttentionError::Storage)`·그 principal 이벤트 0; 보유 해제 뒤 같은 command id 재시도 → `Ok`·이벤트 1.
- [ ] `.github/workflows/ci.yml` — conformance job에 `cargo test -p ideapot-adapters --features pg --test pg_command_guard -- --ignored --nocapture` 단계 추가(기존 단계 불변).
- [ ] `README.md` — Demo deployment 절(:121–123 daemon 문단 뒤)에 설정 문단: 키 이름, 기본(main pool×4: server 20, daemon·CLI 8), 범위 1–1000, 대기 초과 시 기존 저장소 오류, 한도는 프로세스(store)별이라 server+daemon+CLI의 main+guard 합이 PostgreSQL `max_connections`에 맞아야 함. PG 테스트 목록(:392–399)과 ignored 실행 예(:380–386)에 `pg_command_guard` 추가.
- [ ] `.env.example` — 주석 한 줄과 빈 `IDEAPOT_PG_COMMAND_GUARD_CONNECTIONS=`(빈 값 = 기본).
- [ ] `docker-compose.yml` — `&app-env`에 `IDEAPOT_PG_COMMAND_GUARD_CONNECTIONS: ${IDEAPOT_PG_COMMAND_GUARD_CONNECTIONS:-}` 한 줄(app·daemon 공유). e2e 프로필 서비스는 기본값 그대로.
- [ ] `_bmad-output/initiative-ideapot-shared-context/deferred-work.md` — :97 아래에 retro action 6 해소(13.6) 한 줄.
- [ ] 변이 확인(코드에 남기지 않음): ① `close_on_drop()` 대신 `.detach()`(한도 제거) → 테스트 1 실패, ② `client_connection_check_interval` 옵션 제거 → 테스트 2 실패. 관찰한 실패 메시지를 Implementation Notes에 적고 원복한다.

**Acceptance Criteria:**

- Given 한도 G의 store, when guard 명령을 G보다 많이 동시에 보내면, then 서버 `pg_stat_activity`의 `ideapot-command-guard` 세션은 포화 구간 내내 정확히 G이고 G를 넘지 않으며 모든 명령이 정상 결과·정확한 이벤트 수로 끝난다; 한도를 없앤 변이에서는 같은 테스트가 실패한다.
- Given 변경 전과 같은 입력, when PG·Turso·memory conformance(`cargo xtask conformance`)를 돌리면, then transcript가 byte-identical이고 command_guard 시나리오(같은 key 대기, 다른 key·각 차원 독립, drop 해제)가 그대로 통과한다.
- Given 기존 ignored PG 테스트(`pg_ai_session`의 동시 질문 포함), when 수정 없이 돌리면, then 모두 통과한다(테스트 코드 변경 0).
- Given 설정이 없거나 비어 있으면 기본 한도, 잘못되면 서버·daemon·CLI가 고정 문장으로 시작을 거부한다.

## Implementation Notes

- 구현은 `fc4ae35` 기준으로 Code Map의 이름·줄을 다시 확인한 뒤 진행했다(계획의 `fe73058`과 이름은 같다). 새 의존성·`Cargo.lock` 변경·`crates/web/**`·`e2e/**` 수정은 없다.
- 어댑터: `PgTopicStore`는 전용 lazy pool(`command_guards`, 크기 G, `idle_timeout(None)`·`max_lifetime(None)`·`min_connections(0)`, `application_name=ideapot-command-guard`, 시작 옵션 `client_connection_check_interval=1000`)을 연결 공급원으로 두고, 그 위에 `tokio::sync::Semaphore(G)`(`guard_slots`)를 **권위 있는 한도**로 둔다. `acquire_command_guard`: ① main pool `acquire_timeout` 안에서 슬롯(permit) 대기(FIFO, 초과 시 `warn!(limit)` + 기존 `database_error(PoolTimedOut)` → `Unavailable`), ② guard pool `acquire()` 직후 잠금 query보다 먼저 `close_on_drop()`, ③ `GuardSession`(연결+permit+backend pid)이 즉시 permit을 소유, ④ `SELECT pg_backend_pid()` 후 같은 잠금 SQL. span `guard_wait_ms`는 슬롯+pool 대기 시간(ms).
- `GuardSession::drop`(정상 종료·오류·대기 취소 모두): 런타임이 있으면 정리 task를 spawn — 연결을 닫고(`close_on_drop`) main pool로 `SELECT EXISTS (SELECT 1 FROM pg_stat_activity WHERE pid = $1)`를 20ms 간격으로 조회해 backend가 사라진 것을 **확인한 뒤에야** permit을 반환한다(상한 5초, 초과 시 `warn!(limit)` 후 반환). 런타임이 없으면(`Handle::try_current()` 실패) 즉시 닫고 반환. pid가 아직 없던 시점(pid query 중 취소)에는 정리 task가 그 연결로 pid를 묻고(2초 제한), 실패하면 2초 대기 후 반환한다. pid만으로 매칭한다(다른 role의 `application_name`이 가려져도 영향 없음; pid 재사용은 대기만 길게 할 뿐).
- 정상 종료도 확인 조회를 거친다: Terminate를 보낸 뒤 backend 종료는 비동기라 확인 없이 슬롯을 돌려주면 대체 연결과 겹칠 수 있고, 확인 비용은 main pool 조회 1~2회(보통 첫 조회에서 종료)이다. `command_guard_slots_available()`을 추가해 테스트가 "모든 슬롯 반환" 시점을 기다릴 수 있게 했다.
- 잔여 위험: guard pool `acquire()`가 연결 수립 중에 취소되면(권한 슬롯만 쥔 상태) 수립 중이던 backend는 확인하지 않고 슬롯이 반환된다. 그 backend는 잠금 대기 없이 시작 단계라 소켓이 닫히면 바로 끝난다(`[INFERENCE]`, 테스트 없음).
- 테스트(전부 통과): lib 단위 2개(`pg::topic_store`), CLI 테스트 2개(`guard_connections_env`), ignored PG 5개(`pg_command_guard`: 한도 안 포화·취소 대기 정리·취소 직후 대체 연결(a)·20회 반복 취소(b)·고갈 시 닫힌 거절), 기존 PG ignored `pg_workbench`(2)·`pg_ledger`(22)·`pg_context_change`(1)·`pg_sharing`(1)·`pg_access_upgrade`(4)·`pg_ai_session`(1)·`pg_understanding`(1)·`pg_agreement`(1)·`pg_tracer`(1), `cargo xtask conformance`(memory·Turso·PostgreSQL transcript 동일), Turso `turso_tracer`(7)·`turso_persistence_conformance`(13, 1 ignored), `cargo fmt --check`, workspace clippy `-D warnings`(pg, pg+turso) 경고 0.
- 테스트 (a)/(b)의 측정: 별도 연결이 3ms 간격으로 `pg_stat_activity`의 `ideapot-command-guard` backend 수를 계속 표본해 최댓값이 G를 넘지 않음을 단언한다(최댓값 == G로 표본이 실제로 가득 찬 상태를 봤음도 단언). 테스트 끝에서는 `settled`(모든 슬롯 반환 + 서버측 0)를 기다린다: 정리 task가 아직 새 연결을 열고 있는 채로 하네스의 `DROP DATABASE`가 런타임 스레드를 막으면, 시작 단계 backend가 `ProcSignalBarrier`를 못 받아 `authentication_timeout`(60초)만큼 멈추는 것을 관찰했다.
- 변이(각각 원복): ① `close_on_drop()` 제거 → 5개 모두 실패(예: `acquire timed out`, `timed out waiting for guard sessions to close`, 고갈 테스트의 `left: Err(Storage)`). ② `client_connection_check_interval` 제거 → 취소 대기 테스트가 `timed out waiting for the cancelled waiter's session to end`로, (a)가 `left: 3 / right: 2`로, (b)도 실패 → 옵션이 PG 18.6에서 실제로 효과가 있음이 확정. ③ 종료 확인 대기 제거(`confirm_backend_exit`가 닫은 직후 반환) → (a) `left: 3 / right: 2`, (b) 실패(리뷰의 P1이 실제 재현됨). ④ CLI의 `validate_command_guard_connections_env()` 호출 제거 → `migrate_refuses_an_invalid_guard_connection_setting` 실패.
- 테스트 1의 포화 구간은 진입 수(`entered`)와 서버측 수를 10회 표본으로 단언하고, 전환 구간의 서버측 수는 (a)/(b)의 연속 표본이 맡는다.
- 테스트 파일에는 `#[allow(clippy::...)]`가 없다(`Result` 반환 테스트와 `?`).
- CLI: `database_pool()`(migrate·seed·workbench 등 모든 PG CLI 경로)이 연결 전에 `validate_command_guard_connections_env()`(어댑터의 같은 순수 파서)를 호출한다. 서버·daemon은 `PgTopicStore::from_env`를 이미 거친다.

## Plan Change Log

- 한도 기본값: Boundaries 문장(`max(1, main×4)`)은 main 0에서 1이고 Tasks 표는 0→4라 서로 어긋난다. 보수적인(더 큰) 쪽으로 `max(main,1)×4` 후 상한 1000을 택했다(0→4, 1→4, 5→20, 300→1000). 실제 pool은 `max_connections` 0이 되지 않으므로 운영 영향 없음.
- `from_env`의 `CURSOR_KEY` 오류는 계획대로 고정 문장이며, 환경 변수 미설정·hex 오류·길이 오류 모두 같은 문장이다. `IDEAPOT_PG_COMMAND_GUARD_CONNECTIONS`가 유니코드가 아니어도 고정 한도 문장으로 시작 실패한다.
- `guard_wait_ms` 계측은 `std::time::Instant`가 workspace `clippy.toml`에서 금지라 `tokio::time::Instant`를 쓴다(테스트도 동일). `ClockPort`는 어댑터 pool 대기 측정에 맞지 않아 쓰지 않았다.
- (리뷰 R1) 한도의 권위를 pool `max_connections`에서 슬롯 세마포어로 옮겼다. sqlx의 `close_on_drop`은 클라이언트가 Terminate를 보내고 소켓을 닫으면 pool permit을 반환하는데, 잠금을 기다리던 backend는 `client_connection_check_interval`(1초)까지 남을 수 있어 대체 연결이 겹쳐 서버측 guard backend가 G를 넘을 수 있었다. 슬롯은 backend 종료를 `pg_stat_activity`로 확인한 뒤에만 반환한다(Boundaries의 "취소된 대기는 서버에서도 끝난다"·"한도 = 서버측 guard 세션 수"를 지키는 구현 변경; intent 문장은 그대로). Boundaries의 "guard pool `max_connections(limit)`…" 구성은 연결 공급원으로 유지한다. 새 의존성은 없고 `ideapot-adapters`의 `pg` feature에 `tokio/sync`·`tokio/time`·`tokio/rt`를 명시했다(`Cargo.lock` 불변).
- 공개 API 추가: `PgTopicStore::command_guard_slots_available()`(테스트·진단용), `validate_command_guard_connections_env()`(CLI 시작 검증용). 로깅은 계획대로 고갈 시 `warn!(limit)`이고, 종료 미확인(5초 초과) 때도 `warn!(limit)` 한 줄이다(key·principal 없음).
- 테스트 3개 → 5개(취소 직후 대체 연결, 반복 취소 추가); 변이 ①은 `detach()`가 더는 타입상 불가능한 구조라 `close_on_drop()` 제거로 바꿨다.

## Review Triage Log

- R1 [P1, gpt-6.1-sol·terra] **수락·재현.** 변이 ③(확인 대기 제거)에서 취소 직후 대체 연결 테스트가 `left: 3, right: 2`로 실패해 서버측 backend가 한도를 넘음을 확인했다. 위 구현(세마포어 슬롯 + 종료 확인)으로 해결, (a)·(b) 통과.
- R2 [P2, terra] **수락.** `cli migrate`는 `PgTopicStore`를 만들지 않아 잘못된 값을 받았다. `database_pool()`이 `validate_command_guard_connections_env()`를 호출하도록 하고 CLI 테스트(`crates/cli/tests/guard_connections_env.rs`, 잘못된 값 4개 거절·유효한 값 3개 통과; 검증은 `DATABASE_URL`보다 먼저)를 추가했다.
- R3 [P3, terra] **수락.** `crates/adapters/tests/pg_command_guard.rs`의 `#[allow(clippy::unwrap_used, clippy::expect_used)]`를 없애고 `Result` 반환 테스트·헬퍼로 재구성했다. 해당 lint는 기본 설정에서 켜져 있지 않았지만 새 allow 금지 제약에 따른다.

## Design Notes

**지금의 대기 방식.** guard는 main pool 대기(최대 `acquire_timeout`) 뒤 detach하고 서버에서 `pg_advisory_lock`으로 기다린다. 서로 다른 key 사이에는 클라이언트 쪽 대기열이 없어 서버 세션 수 = 진행 중인 guard 명령 수 + 고아 대기 backend 수이고, detach마다 main pool의 데워진 연결 하나가 사라져 대체 연결을 연다. guard는 질문 명령에서 모델 I/O 내내 쥐어진다(`ai_session.rs:362–367`).

**왜 별도 pool인가(교착 분석).** 자원은 guard 슬롯(G), main 슬롯(M), key별 session 잠금, ledger barrier(main 슬롯 안의 xact 잠금)다. guard를 main pool에서 detach 없이 받으면 M개의 guard 보유자가 main 슬롯을 모두 쥔 채 각자 읽기·commit용 main 슬롯을 기다리는 순환이 생긴다(지금 detach가 피하던 것). 별도 pool에서의 대기 그래프: guard 슬롯 보유자 → (main 슬롯, key 잠금) 대기; key 잠금 보유자 → main 슬롯 대기; main 슬롯 보유자 → ledger barrier 대기 → barrier 보유자는 main 슬롯 보유자이고 guard를 기다리지 않는다. guard 슬롯을 기다리는 것은 아무것도 쥐지 않은 새 명령뿐이다(`commit`·`lookup_idempotent`는 main pool만 쓰고, 중첩 guard 획득 없음). 따라서 순환이 없다. 같은 key 대기자는 guard 슬롯을 쥐고 서버에서 기다리지만 보유자도 슬롯 하나를 쥔 채 진행하므로 G개가 같은 key로 차도 보유자는 끝난다 — 그동안 다른 명령은 bounded wait 뒤 거절될 수 있다. 미래에 중첩 획득이 생겨도 무한 정지가 아니라 timeout 거절이 된다.

**왜 bounded wait인가.** 명령은 command id로 idempotent하고 사용자가 시작한다. 즉시 거절은 평범한 몰림(동시 클릭, 여러 구성원의 동시 질문)을 오류로 바꿔 재시도를 강요한다. sqlx pool은 `fair: true`(FIFO)라 굶주림이 없고, 최대 대기는 호출자가 이미 main pool에서 받아들이는 `acquire_timeout`(서버 기본 30s)과 같다. 거절은 main pool timeout과 같은 `Unavailable` 경로라 새 오류 종류·문장이 없다. 구성원별 공정성은 없다: 한 구성원이 서로 다른 명령으로 여러 슬롯을 쓸 수 있다(USER-DECISION 7).

**왜 세션을 재사용하지 않나.** `Drop`은 동기라 `pg_advisory_unlock`을 기다릴 수 없고, 대기 query가 진행 중인 채 취소된 세션은 프로토콜 상태가 남는다. advisory lock은 세션 안에서 재진입되므로 잠금이 남은 세션을 재사용하면 같은 key 직렬화가 깨진다. 그래서 명령마다 새 세션을 열고 닫는다 — 지금도 detach 때문에 명령마다 연결 하나를 소모하므로 비용은 같다. `close_on_drop`은 닫기가 끝날 때까지 pool permit을 쥐므로(sqlx `take_and_close`) 열린 guard 세션 수 ≤ G가 클라이언트 쪽에서 엄격하다.

**취소된 대기와 서버 쪽 수.** 클라이언트가 세션을 닫아도 잠금 대기 중인 backend는 소켓을 읽지 않아 잠금을 얻을 때까지 남는다(지금도 같음). 취소가 반복되면 pool 한도와 무관하게 고아 backend가 쌓인다. guard 세션에만 `client_connection_check_interval=1000`(PG 14+, 사용자 설정 가능한 GUC `[INFERENCE]`, 테스트 2가 확정)을 시작 옵션으로 걸어 backend가 1초 안에 끊긴 연결을 보고 대기를 중단하게 한다. 살아 있는 호출자의 잠금 획득 순서·의미는 바뀌지 않고, 호출자가 사라진 대기가 잠금을 잠깐 쥐었다 놓는 부수 동작만 없어진다.

**구성 예(형태만, 이름은 Tasks 기준).**

```rust
let options = (*pool.connect_options()).clone()
    .application_name(PG_COMMAND_GUARD_APPLICATION_NAME)
    .options([("client_connection_check_interval", "1000")]);
let command_guards = PgPoolOptions::new()
    .max_connections(limit.get()).min_connections(0)
    .idle_timeout(None).max_lifetime(None) // no maintenance task: safe outside a runtime
    .acquire_timeout(pool.options().get_acquire_timeout())
    .connect_lazy_with(options);
// acquire_command_guard: let mut c = self.command_guards.acquire().await…; c.close_on_drop(); lock on &mut *c
```

**기본 크기 근거.** guard 보유 시간 대부분은 모델 I/O나 같은 key 대기라 DB 연결을 거의 쓰지 않는다. M×4는 파일럿 규모(단일 호스트, 소수 구성원)의 동시 질문을 대기 없이 받고, 프로세스당 PostgreSQL 연결을 main+guard ≤ 5M(server 25, daemon·CLI 10)으로 묶는다. 1000 상한은 오타로 사실상 무제한이 되는 것을 막는다. 한도는 `PgTopicStore` 인스턴스별이고 운영 프로세스마다 하나다(`compose_pg`는 `Arc` 하나를 복제). 테스트처럼 store를 둘 만들면 pool도 둘이다.

**테스트 설계.** 서버측 측정은 별도 관찰 연결(같은 DB, 다른 `application_name`)로 `SELECT count(*) FROM pg_stat_activity WHERE datname = current_database() AND application_name = $1`. gate decorator는 `CommitPort`를 구현해 `lookup_idempotent`·`commit`은 위임하고, `acquire_command_guard`는 inner guard를 받은 뒤 진입 수를 올리고(최대값 기록) `watch` gate가 열릴 때까지 기다리며, 반환 guard를 감싸 drop 때 진입 수를 내린다. gate가 닫힌 동안은 연결 생성·종료가 없으므로 서버측 수가 결정적으로 G다. gate를 연 뒤의 전환 구간은 서버측으로 연속 측정하지 않는다: sqlx `close()`는 Terminate를 보내고 소켓을 닫을 뿐 backend 종료를 기다리지 않으므로(`connection/mod.rs:162–172`) 닫히는 backend와 새 backend가 서버 목록에 잠깐 함께 보일 수 있다 `[INFERENCE]`. 연속 불변식은 진입 수(≤ 꺼낸 guard 세션 수 ≤ G)로 단언하고, 이 수치는 detach 변이에서 K까지 올라가 실패한다. principal별 `accounts` 행은 conformance harness(:178–192)처럼 seed한다. `IdPort`·`ClockPort`는 기존 pg 테스트(`pg_agreement.rs` 등)의 작은 구현을 따른다.

## Verification

메인 검증자가 별도 worktree에서 직렬로 실행한다. PG는 문서화된 18.6 컨테이너(`docker start ideapot-32-pg186`가 필요하면)를 쓴다.

**Commands:**

- `cargo check --workspace --all-targets --features ideapot-adapters/pg,ideapot-adapters/turso` — expected: 통과.
- `cargo test -p ideapot-adapters --features pg --lib pg::topic_store` — expected: 한도 파싱·런타임 밖 생성 테스트 통과.
- `DATABASE_URL=postgres://postgres:postgres@127.0.0.1:55434/postgres cargo test -p ideapot-adapters --features pg --test pg_command_guard -- --ignored --nocapture` — expected: 3 passed.
- `DATABASE_URL=postgres://postgres:postgres@127.0.0.1:55434/postgres cargo xtask conformance` — expected: memory·PostgreSQL·Turso transcript byte-identical(command_guard 줄 포함).
- `DATABASE_URL=postgres://postgres:postgres@127.0.0.1:55434/postgres cargo test -p ideapot-adapters --features pg --test pg_ai_session --test pg_workbench --test pg_sharing --test pg_understanding --test pg_agreement --test pg_context_change --test pg_tracer --test pg_ledger --test pg_access_upgrade -- --ignored` — expected: 모두 통과, 테스트 코드 변경 없음.
- `cargo test -p ideapot-adapters --features turso --test turso_tracer --test turso_persistence_conformance` — expected: 통과(Turso guard 불변).
- `cargo fmt --all` 후 `cargo fmt --check`; `cargo clippy -p ideapot-adapters -p ideapot-server -p ideapot-daemon -p ideapot-cli --all-targets --features ideapot-adapters/pg -- -D warnings` — expected: 경고 0.

**Manual checks (if no CLI):**

- 변이 ①·② 각각에서 해당 테스트가 실패하고 원복 뒤 통과함을 Implementation Notes에 기록.
- `git diff --stat`에 `crates/web/**`, `e2e/**`, `Cargo.lock`, golden `.hex`가 없음.

## USER-DECISION DEFAULTS

1. guard 연결은 adapter가 소유하는 전용 pool에 두고 크기 기본은 main pool `max_connections`×4(server 20, daemon·CLI 8), `IDEAPOT_PG_COMMAND_GUARD_CONNECTIONS`로 1–1000 사이에서 바꾼다. 없음·빈 값은 기본, 잘못된 값은 시작 실패.
2. 한도가 차면 즉시 거절하지 않고 FIFO로 기다린다. 대기 상한은 main pool의 `acquire_timeout`을 그대로 쓰고(server 30초) 별도 설정을 두지 않는다. 초과하면 기존 저장소 오류(`Unavailable`→`Storage`/`Unavailable`)이며 새 문장은 없다.
3. guard 세션은 재사용하지 않고 명령이 끝나면 닫는다(지금과 같은 연결 비용).
4. guard 세션에만 `client_connection_check_interval=1000`을 걸어 취소된 대기의 서버 backend를 1초 안에 끝낸다. PG 테스트가 효과 없음을 보이면 이 옵션과 테스트 2를 빼고 잔여(취소된 대기 backend는 잠금 획득까지 남음)를 README와 deferred-work에 적는다. 다른 정리 장치는 더하지 않는다.
5. 한도는 프로세스(store)별이다. server·daemon·CLI의 main+guard 합을 PostgreSQL `max_connections` 안에 맞추는 것은 운영자 책임으로 README에 적는다.
6. 계측은 시작 info 로그, 고갈 warn(한도 값만), span `guard_wait_ms`까지다. 새 metric은 없다.
7. 구성원별 공정성·rate limit은 두지 않는다.
8. compose는 `&app-env`에 빈 기본 passthrough 한 줄만 더하고, 파일럿 프로필의 값은 엔트리 2·11이 정한다.
9. 새 ignored PG 테스트를 hosted CI의 conformance job에 더한다(엔트리 8의 통과 기록 대상).
10. 한도 증명은 포화 구간의 서버측 `pg_stat_activity` 수(== G)와 테스트 decorator의 연속 진입 수(≤ G)로 한다. 전환 구간의 서버측 연속 샘플링은 backend 종료·등록 겹침 때문에 단언하지 않는다.

## Auto Run Result

- status: built. 기준 revision `fc4ae35`.
- 게이트(워크트리, 자체 target): fmt, clippy(workspace, s3, extract), workspace test 3018 passed, local/s3 blob, extraction, pg_ignored, conformance(memory/Turso/PG 같은 transcript), xtask verify, wasm build/clippy, license 통과. 이 엔트리는 compose e2e 대상이 아니다(어댑터 내부 한도, verify는 PG 테스트).
- 새 PG ignored 테스트 `pg_command_guard` 5개와 CLI 테스트 2개, 단위 2개. 변이 확인: `close_on_drop`, 연결 확인 간격, 종료 확인 대기, CLI 검증을 각각 제거해 해당 테스트가 실패함을 보였다.
- 리뷰: gpt-6.1-sol(edge), gpt-6.1-terra(감사); 구현자 sonnet-5.5와 다름. P1(취소된 대기자의 backend가 종료되기 전 슬롯이 반납되어 서버측 연결이 한도를 넘을 수 있음)을 semaphore + backend 종료 확인으로 고쳤고, P2(CLI migrate의 한도 검증)·P3(clippy allow 제거)도 반영했다.
- 사용자 WIP 없음(관측 작업은 이미 커밋됨).
- 2026-11-12 병합 게이트: 13.12와 함께 `5a4ee4c` 위로 옮겨 전체 게이트를 다시 돌렸다(workspace test 3074, conformance 3 backend 동일, Turso e2e 180 passed, PG e2e는 부하 flake 2건을 표적 재실행으로 통과). 처음 게이트에서 빠졌던 compose e2e가 이것으로 채워졌다.
