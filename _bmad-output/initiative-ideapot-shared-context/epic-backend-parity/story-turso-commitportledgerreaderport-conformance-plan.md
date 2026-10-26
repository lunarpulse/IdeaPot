---
title: "Turso CommitPort·LedgerReaderPort conformance"
type: 'feature'
ticket: '5'
created: '2026-10-26'
status: built
route: 'full'
route_source: 'auto'
risk: 'high'
context:
  - /home/lunarpulse/dev_ws/IdeaPot/_bmad-output/initiative-ideapot-shared-context/epic-backend-parity/epic-backend-parity.md
warnings: []
deferred: []
---

<intent-contract>

## Intent

**Problem:** Turso adapter는 최소 경로(1-stream commit·읽기·idempotency 재생)만 갖춘 상태다. `topic_guard`를 받고 무시하고, 공유 persistence 계약 suite(동시성·충돌·snapshot·cursor fault 복구·durable identity 봉투·topic-scoped guard)는 한 번도 돌지 않았다. xtask conformance도 memory·PG 두 backend만 비교한다.

**Approach:** TursoCommit의 commit 절차에 PG와 동일 순서로 AD-2 topic-scoped guard를 넣는다(expected-version 검증 뒤, 쓰기 전). 사안 소속 매핑은 PG `topic_workbench_stream_projection`과 동일 규칙(공유 helper `workbench_topic_of`, 최초 attribution 승리)으로 `migrations-turso/0002` 테이블에 commit 안에 기록한다. 새 `turso_persistence_conformance` harness가 공유 `persistence::run` suite 전체를 실제 파일 DB에서 돌고, fault는 DB trigger(실제 adapter 문장 실패 → rollback), hold는 wrapper 수준 사전 정지(메모리 fake와 동일 의미)로 주입한다. `cargo xtask conformance`에 turso backend를 추가해 세 리포트가 byte 단위로 동일함을 요구한다.

## Topology finding (조사 결과)

- 공유 suite(`testkit/conformance/persistence.rs`)는 fault 5단계(ContentWrite·AfterFirstEvent·ProjectionUpdate·IdempotencyRecord·TransactionCommit), hold 1단계, projections 시나리오를 포함한다. PG harness는 DB trigger/ advisory lock으로, 메모리 fake는 adapter 내 hook으로 이를 제어한다 — 메모리 fake의 hold는 "state mutex를 잡기 전" 정지이고 stage를 무시한다.
- turso 0.8.3 엔진 제약: trigger(BEFORE/AFTER INSERT, RAISE(ABORT), 본문 subquery)는 사용 가능(tracer가 이미 BEFORE INSERT RAISE를 검증). 반면 UDF 등록·advisory lock·deferred trigger는 불가능하다 — 그래서 mid-transaction **blocking** hold는 엔진 차원에서 불가능하고, **COMMIT 문 자체**의 실패 주입도 불가능하다.
- PG는 envelope(event_id·causation_id·correlation_id)를 0013 migration으로 칼럼화했다. turso는 metadata JSON으로 이미 진짜 round-trip하며 `ledger_codec`이 그 JSON을 공유한다.
- `PersistenceHarness.projections`는 suite가 요구하는 포트다. turso ProjectionStorePort는 entry 8 소관(계약도 entry 7이 재정립 예정).

## Boundaries & Constraints

**Always:** guard 검사 순서는 PG·메모리 fake와 동일(expected-version 뒤, 쓰기 전); guard 위반·digest 불일치·expected-version 불일치는 `PortError::Conflict`로 부분 행 없이; attribution은 최초 승리(PG `ON CONFLICT DO UPDATE`가 topic_id를 안 바꾸는 것과 동일); fault 주입은 실제 adapter 문장이 실제 transaction 안에서 실패하게 하는 DB trigger; conformance transcript는 backend 무관 식별자만.

**Never:** 제품 기능·도메인 이벤트 변경 금지; turso ProjectionStorePort/ContentStorePort 신계약 구현 금지(entry 6·8 소관); envelope을 칼럼으로 이전하지 않는다 — metadata JSON 유지(durable-identity 시나리오가 진짜 round-trip이면 충분하고, 계약 비교는 transcript 결과만 본다); 기존 시나리오 순서·문구 불변.

- 기록(제약 매핑): turso는 projection 쓰기가 없으므로 fault 단계 `ProjectionUpdate`는 이 adapter의 유일한 소속 투영 쓰기인 `topic_workbench_stream_projection` INSERT에 매핑하고, `TransactionCommit`은 deferred trigger가 없어 "마지막 쓰기 직후"(command_idempotency AFTER INSERT)에 매핑한다. hold는 메모리 fake(기준 리포트)와 동일하게 adapter 시작 전 정지로 구현한다.
- 기록(임시 조치): `PersistencePorts.projections`는 entry 8이 turso 투영 계약을 정립할 때까지 harness가 `MemoryCommitPort`로 제공한다. commit·content·reader는 전부 실제 turso adapter다. transcript의 projection 라인들은 이 임시 공급원으로 나온다(편차로 기록).

## I/O & Edge-Case Matrix

| Scenario | Input / State | Expected Output / Behavior | Error Handling |
|---|---|---|---|
| guard 없음 | `topic_guard: None` | 기존 동작 그대로 | 없음 |
| stale guard | T 소속 이벤트가 P 이후 존재, expected-version은 모두 일치 | `Conflict`, 어떤 행도 쓰지 않음 | Conflict |
| current guard | P = 현재 head | commit 성공, head+1 위치 | 없음 |
| 타 사안 guard | guard {T2, P}, T에는 P 이후 이벤트 | 성공(사안 범위) | 없음 |
| 동시 이력 | 8개 병렬 commit, 각자 새 stream, 같은 guard {T, head} | 정확히 1 성공 / 7 `Conflict`(barrier 직렬화) | Conflict |
| 최초 attribution | 한 stream이 A→B 순으로 사안 이벤트 | 소속은 A 유지, guard(A)만 trip | Conflict |
| fault 5단계 | 각 단계 trigger 주입 | `Unavailable`, 무부분행, 동일 batch 재시도 성공 | Unavailable |
| in-flight hold | writer 정지 중 읽기 | 부분 상태 관찰 없음, 해제 후 전부 반영 | 없음 |
| durable identity | UUIDv7 event_id·causation·correlation | 저장 후 읽기가 정확히 동일 id | 없음 |

## Verify (ticket)

`cargo xtask conformance`가 memory·postgres·turso 세 backend를 모두 돌리고 세 리포트가 동일하다.

</intent-contract>

## Code Map

- `migrations-turso/0002_topic_workbench.sql` — `topic_workbench_stream_projection(stream_id PK, topic_id, ledger_position)` 신규.
- `crates/adapters/src/turso/mod.rs` — migrate가 0002까지 적용.
- `crates/adapters/src/turso/commit.rs` — commit_batch에 guard SELECT(expected-version 뒤)와 attribution upsert(각 event INSERT 뒤) 추가.
- `crates/adapters/tests/turso_persistence_conformance.rs` — 신규 conformance harness(파일 DB per fresh, fault trigger, wrapper hold·clear, 임시 memory projections).
- `crates/adapters/tests/turso_tracer.rs` — guard·attribution adapter 검증 추가, 기존 7개 유지.
- `crates/adapters/Cargo.toml` — turso_persistence_conformance test 등록.
- `xtask/src/main.rs` — cmd_conformance에 turso backend 추가, 리포트 비교 일반화.

## Notes

- turso cursor token은 `turso:{position}`을 유지한다(문자열 자체는 transcript에 없음).
- fault trigger는 harness 소유 connection의 autocommit DDL로 설치(엔진 제약: DDL는 transaction 밖).

## Review Triage Log

### Pass 1 (tmp/review-2.5.md) — 1 high + 1 medium, accepted + patched

- **[High] Backfill attribution before the topic guard relies on it** — accepted, patched. 0002 created the projection table empty on populated databases, so stale guards succeeded wrongly and later events could steal first attribution. Patch: Rust backfill in `turso::migrate()` after the DDL (`backfill_topic_attribution`): replays `events` in ledger order through `ledger_codec::reconstruct_event` + `workbench_topic_of` and applies the same first-wins/MAX-position upsert as the commit path. Done in Rust, not SQL, because the membership rule is a typed match over 20+ event variants with topic ids inside stored JSON payloads — not fully expressible in portable SQL (reason documented on the function). Idempotent on rerun (derived purely from `events`). Evidence: new regression `populated_database_upgrade_backfills_topic_attribution` (commit events, drop table to simulate pre-0002, re-migrate, assert backfilled row + stale-guard Conflict + first-attribution preserved across a topic-B event and a re-run) — passed.
- **[Medium] Fault harness never observes attribution rollback** — accepted, patched. `HarnessCommitPort::commit` now asserts, on every armed-fault error before clearing the trigger and before the shared retry, that `topic_workbench_stream_projection` has zero rows for the batch's streams. Evidence: `turso_persistence_conformance` green with the assertion active across all five fault stages.

## Sweep reconciliation (2.11, 2026-10-26)

- The frozen entry-5 intent records its temporary memory projection provider.
  Entry 8 replaced that provider with the real `TursoProjectionStore`; all
  three backend transcripts now exercise the real backend projection ports.
- The omitted xtask change was committed in `5355541`; three-backend
  comparison no longer depends on uncommitted worktree changes.
- Entry 10 adds the explicit experimental multiprocess development runtime
  and shared encoded receipt cursors. The entry-5 conformance composition
  deliberately retains its single-process barrier and `turso:{position}` tokens.
