---
type: epic
title: "Turso와 PostgreSQL backend 동등성"
parent: initiative-ideapot-shared-context
covers: []
after: []
assignee: ""
risk: medium
status: done
---

# Turso와 PostgreSQL backend 동등성

## Description

개발 backend인 Turso adapter를 붙여, PostgreSQL과 같은 영속화 port 계약을 같은 conformance suite로 지키게 한다. 데모 기간에 미룬 D42의 개발 backend를 되돌려 놓는 플랫폼 epic이다.

## Outcome

개발자가 Turso로 로컬 개발을 하고, CI가 두 backend에서 같은 결과를 확인한다.

## Done when

1. Turso adapter가 `CommitPort`·`LedgerReaderPort`·`ContentStorePort`·`ProjectionStorePort` conformance suite를 통과한다.
2. CI가 고정한 Turso·PostgreSQL 버전 모두에서 suite를 실행한다.
3. 같은 동시 이력에서 두 adapter가 같은 순서·충돌·snapshot 결과를 낸다.
4. 개발 실행이 Turso로 데모 흐름 e2e를 통과한다.

## Boundaries

영속화 adapter, migration, CI다. 제품 기능은 바꾸지 않는다.

## References

- constraint — _bmad-output/initiative-ideapot-shared-context/architecture-ideapot-shared-context/architecture-ideapot-shared-context.md, AD-12와 Deferred "Turso adapter 착수"
- spec — _bmad-output/initiative-ideapot-shared-context/spec-ideapot-shared-context/spec-ideapot-shared-context.md, Constraints(영속화)
- decisions — _bmad-output/initiative-ideapot-shared-context/forge-ideapot-shared-context/decisions.md, D42·D52

## Notes

- Waits on epic-team-demo because: PostgreSQL adapter와 메모리 fake로 통과한 port 계약과 suite가 기준이다.
- Unknown: Turso 0.8.x는 1.0 전이며 일부 기능이 실험 단계다. 동시 commit과 snapshot 동작이 suite를 통과하는지는 이 epic의 첫 스토리에서 확인한다.
- Decision: 첫 엔트리는 스파이크형 트레이서다 — turso feature·TursoCommit·TursoLedger의 1-stream commit+읽기+idempotency 재생이라는 가장 얇은 실행 경로가 0.8.3 동시성·snapshot 검증을 겸한다. no-go면 이탈 사유와 재분할을 사용자와 정한다 (사용자 결정, 2026-10-24).
- Decision: 이월 5항목(UUID 정규 text·SQLx 0.9·durable event identity+AD-7·topic-scoped commit guard·ProjectionStorePort 통합)을 이 에픽이 흡수한다. S-07 무효화 사유 표시는 이월 유지 (사용자 결정, 2026-10-24).
- Decision: 회고 액션 3(투영 리플레이 무결성)은 ProjectionStorePort 통합 스토리에, 액션 4(CI pg_workbench 실행)는 CI 스토리에 편성한다. 액션 1–2(세션·승인)는 별도 epic-platform-hardening으로 분리하고 액션 5–6은 deferred-work에 유지한다 (사용자 결정, 2026-10-24).
- Decision: 무인 빌드(bmad-build-auto)로 진행하고 plan_checkpoint는 트레이서와 durable-identity 스토리에 둔다 (사용자 결정, 2026-10-24).
- Decision: PG 레인(identity→SQLx/UUID→commit guard→투영 통합)은 엄격 직렬, Turso 레인은 트레이서→commit/ledger→content→projection 순서다. 플랫폼 baseline은 epic 1이 이미 열었으므로 이 트리의 열림 에픽 규칙에 대한 역사적 예외로 둔다(D52, 2026-10-14) (기록, 2026-10-24).
- Decision: **go — 2.1 Turso 0.8.3 트레이서** (2026-10-24). `cargo test -p ideapot-adapters --features turso --test turso_tracer`의 5개 테스트가 로컬 임시 파일 DB에서 통과했다. 1-stream commit·순서 보존 읽기·원문 result/content·동일 key+digest receipt 재생·다른 digest/expected-version Conflict·실패 batch 무부분행(이벤트 INSERT 오류 뒤 content rollback 포함)을 확인했다. K=8 동시 commit은 정확히 1성공/7 Conflict, concurrent replay는 이전 4건 또는 완전한 104건만 관찰했고 gap-free였다. 양수 오름 sequence·고유 비빈 `turso:{position}` cursor, 256건 페이지 경계와 scoped/empty replay도 통과했다. 이는 최소 개발 backend 경로의 go이며 전체 backend conformance나 제품 composition 완료를 뜻하지 않는다.
- Evidence (2.1 engine probes): WAL writer 경합은 정확히 `Busy("database is locked")`, stale snapshot 쓰기 승격은 `BusySnapshot("database snapshot is stale, rollback and retry the transaction")`였다. WAL reader는 writer commit 전후 같은 transaction에서 0을 유지하고 종료 후 1을 읽었다. MVCC opt-in 뒤 비겹침 `BEGIN CONCURRENT` 쓰기 둘은 모두 commit, 겹침 쓰기는 `Error("Write-write conflict")`였고 해당 transaction은 자동 abort(`is_autocommit=true`)됐다. MVCC snapshot reader도 writer commit 전후 3을 유지하고 종료 후 5를 읽었다. Concurrent transaction 안 DDL은 `Error("Transaction error: DDL statements require an exclusive transaction (use BEGIN instead of BEGIN CONCURRENT)")`로 거부됐다. 검증 로그에도 같은 변종·관찰을 출력한다.
- Constraints (2.1): 단일 프로세스 개발 backend만 지원한다. DB마다 하나의 `TursoCommit`을 만들고 clone 및 그 adapter의 `ledger()`/`TursoLedger::new(&commit)`로 barrier를 공유해야 한다. commit/replay는 in-process Tokio mutex로 직렬화하며 multiprocess 안전성을 주장하지 않는다; MVCC multiprocess는 채택하지 않는다. Adapter는 기본 WAL·Immediate transaction을 쓰고 MVCC는 engine probe에만 쓴다. Write-write conflict는 전용 error variant 없이 문자열 매칭이 필요하다. Migration DDL은 transaction 밖 `execute_batch`로 실행한다. `turso = "=0.8.3"`은 실제 probe한 사전-1.0 버전을 재현하기 위한 정확 핀이며 churn과 docs.rs 빌드 실패(계획의 tag-source 근거) 때문에 tag/package 소스를 API 정본으로 삼는다. `default-features = false`로 빌드·테스트가 성공하여 fts·mimalloc 기본 기능/전역 할당자를 켜는 fallback은 필요 없었다. 엔진 `Value` 경계는 `turso/commit.rs` 한 곳에 격리했다. cursor는 spike의 위치 token이며 서버 ChaCha token을 대체하지 않는다.

- Resolution (2026-10-26, entries 2–10): 흡수한 다섯 항목(UUID 정규 text, SQLx 0.9, durable event identity·인과 봉투, topic-scoped commit guard, 투영 통합)을 구현했고 메모리·PG 18.6·Turso 0.8.3 conformance가 동일하다. S-07 무효화 사유 UI는 이월 유지다.
- Decision / boundary update (2026-10-26, entry 10): 위 2.1 제약은 트레이서 당시의 경계다. 개발 server/CLI는 `open_dev_database`로 명시적으로 실험 multiprocess WAL을 켜고, DB 파일을 canonicalize한 뒤 같은 sidecar 경로를 쓰며 `TursoCommit::new_dev`의 process-shared 명령 guard를 사용한다. MVCC multiprocess나 production 안전성을 주장하지 않는다. 기본 `TursoCommit::new`는 단일 프로세스 conformance 구성을 유지한다. Runtime receipt는 공유 ChaCha codec으로 한 번 부호화해 그대로 저장·재생하고, conformance token만 `turso:{position}`을 유지한다.
- Evidence (2026-10-26, entries 10–11): native Turso와 Turso/PG Compose의 등록 suite가 각각 20/20 통과했다. CI의 세 backend 비교와 ignored pg_workbench 명령은 로컬에서 통과했으나 remote가 없어 hosted GitHub Actions 로그는 아직 없다. 구현 완료 상태는 `built`이며 사용자 수락 전 에픽 종료나 `done`을 자동 기록하지 않는다.
- Resolution (2026-10-27, 회고 A1–A8): legacy 근거 참조·TopicMember 영수증 이관, 초기 Turso 파일 제자리 이관, Turso 변조·만료 회귀, CI의 ignored migration 회귀를 커밋 `698f6f5`로 적용·검증했다. 근거: `epic-backend-parity-retrospective.md`의 Remediation follow-up.
- Decision: Done when 2의 hosted CI 실행 증거는 git remote가 생길 때까지 미루고, 이 하나를 열린 항목으로 두고 에픽을 수락한다. 2.4–2.11은 done이다. remote가 생기면 conformance job을 실행해 로그를 회고에 추가한다 (사용자 결정, 2026-10-28).
