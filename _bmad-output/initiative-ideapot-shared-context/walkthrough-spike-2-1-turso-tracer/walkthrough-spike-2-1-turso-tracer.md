# Walkthrough — Story 2.1: Turso 0.8.3 트레이서 스파이크

Target: commit `f003219` on `feat/2.1` (13 files, +2121/−511) · 계획: [spike-turso-0-8-3-commit-plan.md](../epic-backend-parity/spike-turso-0-8-3-commit-plan.md) · 리뷰 상태: 진행 중 · 현재 블록: 6

- [x] 1. Intent
- [x] 2. Broad strokes
- [x] 3. Slice — 커밋 경로: 원자성과 충돌
- [x] 4. Slice — 엔진 경계·연결·마이그레이션
- [x] 5. Slice — 읽기 경로와 재생
- [ ] 6. Slice — 공용 ledger_codec 이동
- [ ] 7. Slice — 엔진 probe와 go 결정
- [ ] 8. Periphery — 배선·핀·기록

## 1. Intent

계획의 `<intent-contract>`에서 원문 그대로 (2026-10-24 plan checkpoint에서 사용자 승인):

> **Problem:** AD-12/D42가 정한 개발 backend Turso의 adapter가 없어, `turso` 0.8.3(1.0 이전)의 동시 commit·expected-version 충돌·snapshot 읽기·cursor 동작이 이 계약에서 버티는지 아무도 모른다.
>
> **Approach:** `turso` feature로 `TursoCommit`(CommitPort·ContentStorePort 읽기)·`TursoLedger`(LedgerReaderPort)의 1-stream 최소 경로를 만들고, 로컬 파일 DB에서 최소 conformance 조각(커밋 1건·stream 읽기·idempotency 재생)과 엔진 검증 시나리오(동시성·snapshot·cursor)를 통과시켜 go/no-go와 제약을 에픽 Notes에 기록한다.

경계(같은 블록에서): **Always** — batch 전부 또는 아무것도, 버전 불일치는 `PortError::Conflict`, ID 소문자 하이픈 TEXT, `recorded_at` epoch micros, canonical payload 무수정 저장, 커밋은 in-process `tokio::sync::Mutex` barrier로 직렬화, `turso::Value`는 adapter 한 지점에 고립, 로그에 본문 금지. **Never** — 제품 기능·기존 port 변경, ProjectionStore/xtask/CI/composition 연결, SQLx 0.9·UUID text 전환(entry 3), multiprocess 주장.

I/O·엣지 매트릭스 8행(최소 경로·stream 읽기·전역 재생·idempotency 재생·digest 불일치·버전 충돌·동시 commit·재생 중 읽기)은 계획 파일에 있고, 블록 3·5·7의 테스트가 행별로 대응한다.

## 2. Broad strokes

이 변경은 `adapters` 크레이트에 `turso` feature로 개발 backend 최소 경로를 더한다. 읽는 순서:

1. [turso/mod.rs](../../../crates/adapters/src/turso/mod.rs) — 모듈 문: `connect()`(연결마다 `busy_timeout` 5s), `migrate()`(트랜잭션 밖 DDL).
2. [turso/commit.rs](../../../crates/adapters/src/turso/commit.rs) — `TursoCommit`: barrier 직렬화 `BEGIN IMMEDIATE` 커밋과 `turso::Value` 격리 경계.
3. [turso/ledger.rs](../../../crates/adapters/src/turso/ledger.rs) — `TursoLedger`: 세 읽기, 전역 재생의 watermark·페이지·scope.
4. [tests/turso_tracer.rs](../../../crates/adapters/tests/turso_tracer.rs) — 증명: 계약 5종 + 엔진 probe.
5. [epic-backend-parity.md](../epic-backend-parity/epic-backend-parity.md) Notes — go Decision·Evidence·Constraints.

이 다섯을 순서대로 열면 나머지 없이 메커니즘을 이해할 수 있다.

## 3. Slice — 커밋 경로: 원자성과 충돌

한 커밋은 barrier(`tokio::sync::Mutex`)를 잡고 `BEGIN IMMEDIATE`로 열며, 실패하면 `rollback()`, 성공하면 `commit()` — 부분 커밋 경로가 없다. 검증 순서는 메모리 fake와 같다: in-tx idempotency 조회(같은 key+digest → 원 receipt 그대로 반환, 다른 digest → `Conflict`) → batch 형태 검증(중복 expected stream·버전 없는 event·중복 content 참조 → `Unavailable`) → stream 마지막 행 대조로 expected-version(불일치 → `Conflict`) → content 존재 검사(`Conflict`) → hash chain이 걸린 event INSERT(`RETURNING sequence_number`) → idempotency INSERT.

- [commit.rs:74](../../../crates/adapters/src/turso/commit.rs) — `commit()` barrier·트랜잭션 뼈대
- [commit.rs:85](../../../crates/adapters/src/turso/commit.rs) — `commit_batch()` 전체 절차
- [tests/turso_tracer.rs:35](../../../crates/adapters/tests/turso_tracer.rs) — receipt·재생·Conflict·트리거 주입 롤백 검증

## 4. Slice — 엔진 경계·연결·마이그레이션

`turso::Value`/`Row`는 `Cell`/`Row` 래퍼 뒤로 격리되고(`row.get::<Vec<u8>>` 불가 → `get_value` 매칭), SQL 실행은 `query`/`execute` 두 helper로만 지난다 — 0.8.3 사전-1.0 churn이 한 파일에 갇힌다. 연결은 호출마다 `db.connect()`(clone은 트랜잭션 상태 공유) + `busy_timeout`. DDL은 `BEGIN CONCURRENT`가 거부하므로 `migrate()`는 트랜잭션 밖 `execute_batch`이고 `IF NOT EXISTS`로 재실행 안전하다.

- [commit.rs:18](../../../crates/adapters/src/turso/commit.rs) — `Cell`/`Row`/`query`/`execute` 경계
- [mod.rs:16](../../../crates/adapters/src/turso/mod.rs) — `connect`·`migrate`
- [migrations-turso/0001_commit_ledger.sql](../../../migrations-turso/0001_commit_ledger.sql) — PG와 같은 논리 스키마(TEXT UUID, micros, JSON TEXT 배열)

## 5. Slice — 읽기 경로와 재생

`load_events`/`load_events_from`은 stream_version 순 단순 읽기. `load_events_after_global`은 커밋 barrier를 공유해 watermark(`MAX(sequence_number)`)·페이지(256)·stream head를 한 스냅샷에서 읽어 `validate_gap_free`를 충족하는 `ReplayBatch`를 만든다. 복원은 저장된 metadata JSON로 이벤트를 재구성하고 canonical payload와 대조 검증한다(PG와 같은 규율).

- [ledger.rs:34](../../../crates/adapters/src/turso/ledger.rs) — `decode`(재구성+payload 검증)
- [ledger.rs:60](../../../crates/adapters/src/turso/ledger.rs) — `load_events_after_global`(barrier·watermark·scope)
- [tests/turso_tracer.rs:111](../../../crates/adapters/tests/turso_tracer.rs) — 페이지 경계·scope·빈 scope 검증

## 6. Slice — 공용 ledger_codec 이동

PG `pg/ledger.rs`의 이벤트 복원부(`reconstruct_event`·`*_from_json` helpers·단위 테스트 2개)를 [ledger_codec.rs](../../../crates/adapters/src/ledger_codec.rs)로 **무변경 이동**했고, pg는 `use crate::ledger_codec::…`로 가져온다. turso가 PG와 같은 복원 코드를 쓰므로 backend별 해석 분기가 없다(AD-12 방지 사안).

- [ledger_codec.rs](../../../crates/adapters/src/ledger_codec.rs) — 이동된 복원부(+bounded hex 테스트)
- [pg/ledger.rs:20](../../../crates/adapters/src/pg/ledger.rs) — pg 쪽 import 전환

## 7. Slice — 엔진 probe와 go 결정

계약 테스트와 별개로, 엔진 그 자체를 검증한 결과가 go 결정의 근거다: WAL writer 경합은 정확히 `Busy("database is locked")`, stale snapshot 쓰기 승격은 `BusySnapshot(...)`, MVCC `BEGIN CONCURRENT` 비겹침 쓰기 둘 다 커밋·겹침 쓰기는 `Error("Write-write conflict")`(패배 tx 자동 abort), 트랜잭션 내 DDL 거부. WAL·MVCC reader 모두 writer 커밋 전후 스냅샷을 유지했다. 제약(단일 프로세스, DB당 `TursoCommit` 하나·reader는 barrier 공유, 문자열 매칭, `=0.8.3` 핀 근거)이 에픽 Notes에 기록됐다.

- [tests/turso_tracer.rs:128](../../../crates/adapters/tests/turso_tracer.rs) — WAL probe
- [tests/turso_tracer.rs:147](../../../crates/adapters/tests/turso_tracer.rs) — MVCC probe
- [epic-backend-parity.md](../epic-backend-parity/epic-backend-parity.md) — Notes의 Decision·Evidence·Constraints

## 8. Periphery

- [Cargo.toml](../../../Cargo.toml) — workspace에 `turso = "=0.8.3"` (default-features off)
- [adapters/Cargo.toml](../../../crates/adapters/Cargo.toml) — feature `turso`, optional dep, `[[test]] turso_tracer`
- [adapters/lib.rs](../../../crates/adapters/src/lib.rs) — `ledger_codec`·`turso` 모듈 게이트
- [spike-turso-0-8-3-commit-plan.md](../epic-backend-parity/spike-turso-0-8-3-commit-plan.md) — Implementation Notes·Review Triage Log(low 1건 patch)·Auto Run Result
- `Cargo.lock` — turso 0.8.3 트리 확정
