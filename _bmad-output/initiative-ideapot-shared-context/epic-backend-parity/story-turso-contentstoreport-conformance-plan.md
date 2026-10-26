---
title: "Turso ContentStorePort conformance"
type: 'feature'
ticket: 6
created: '2026-10-26'
status: built
route: 'full'
route_source: 'auto'
risk: 'medium'
context:
  - /home/lunarpulse/dev_ws/IdeaPot/_bmad-output/initiative-ideapot-shared-context/epic-backend-parity/epic-backend-parity.md
warnings: []
deferred: []
---

<intent-contract>

## Intent

**Problem:** `ContentStorePort`의 기존 계약 범위(버전 있는 저장·조회)가 Turso adapter에서 conformance suite를 통과함을 증명해야 한다. 첨부 업로드 예약 계약은 epic 3 소관, 삭제 완료 의미는 epic 8 소관이므로 이 story에서 새로 만들지 않는다.

**Approach:** 조사 결과 기존 계약의 전 범위가 이미 구현·연결돼 있다: (1) 저장은 `CommitPort::commit`의 `content_writes`가 `topic_content(content_id, version, body)` PK 삽입으로 수행하며, 같은 (content_id, version)의 duplicate 쓰기와 기존 버전 충돌은 `Conflict`, 나머지 batch 쓰기와 원자적으로 함께 rollback된다. (2) 조회는 `ContentStorePort for TursoCommit::get`이 정확한 (content_id, version)으로 body를 읽고 없으면 `None`. (3) 삭제는 현재 코드 계약에 존재하지 않는다(AD-4는 삭제를 `ContentStorePort`의 삭제로 규정하지만 port method는 아직 없고, 삭제 완료 의미는 epic 8 소관) — 그래서 이 story는 삭제 계약을 만들지 않는다. ContentStorePort 시나리오는 공유 persistence suite(`testkit/conformance/persistence.rs::run`)의 일부로 이미 turso conformance harness가 실제 adapter로 실행하며(2.5가 연결), 이 story는 그 통과·리포트 동일성을 검증하고 계약 밖 범위를 만들지 않았음을 확정한다.

## Topology finding (조사 결과)

- 공유 persistence suite의 content 시나리오: `partial content`(fault 뒤 무부분행), `immediate content`(commit 직후 읽기), `content_versions`(역사 버전 본문 유지·distinct, 없는 버전 `None`), `duplicate_content`/`existing_content`(Conflict + 원자성), `snapshot_read`(hold 중인 쓰기 content 불가시), fault 단계 `CommitStage::ContentWrite`(topic_content INSERT trigger). 전부 이미 turso harness에서 실제 adapter로 실행된다.
- Turso 저장 메커니즘: `commit_batch`가 expected-version 검증·AD-2 guard 뒤에 content 존재 검사(`Conflict`)와 INSERT를 수행한다 — PG `topic_content`와 동일한 (content_id, version) PK 의미.
- 메모리 fake(`MemoryCommitPort`)가 동일 시나리오로 기준 리포트를 만든다; `xtask conformance`(entry 5가 구성한 N-backend 비교)가 memory·postgres·turso 리포트의 byte 동일성을 검증한다.

## Boundaries & Constraints

**Always:** 기존 suite의 시나리오 순서·문구 불변; Turso 리포트가 메모리 fake와 동일; adapter는 실제 파일 DB로 실행.

**Never:** 첨부 업로드 예약 계약(epic 3), 삭제 완료 의미·파생물 무효화(epic 8), `ContentStorePort` 신규 method(저장·삭제 port method화) — 현재 계약은 쓰기가 `CommitPort` transaction을 공유한다(`ports/persistence.rs`: "Version-aware content reads; writes share the CommitPort transaction"). Turso ProjectionStorePort는 entry 8 소관.

## Verify (ticket)

`cargo xtask conformance`의 memory·postgres·turso 세 리포트가 동일하다(ContentStorePort 시나리오 포함). `turso_tracer`·`turso_persistence_conformance` green.
</intent-contract>

## Code Map

- 코드 변경 없음(계약상 필요한 구현이 2.1·2.5에 이미 존재). 이 story는 검증·기록 소유:
  - `crates/adapters/src/turso/commit.rs` — `commit_batch`의 content_writes 검증·INSERT, `impl ContentStorePort for TursoCommit::get`(변경 없음).
  - `crates/adapters/tests/turso_persistence_conformance.rs` — 공유 suite 실행(변경 없음).
  - `crates/adapters/tests/turso_tracer.rs` — content 원문 round-trip·rollback 회귀(변경 없음).
  - `xtask/src/main.rs` — entry 5의 N-backend 리포트 비교(turso 포함); 누락됐던 변경은 `5355541`에 반영됐다.

## Notes

- Historical omission resolved: entry 5 commit `c323919`에 빠졌던 `xtask/src/main.rs` 변경은 `5355541`로 커밋됐다. 현재 memory·postgres·turso 비교는 worktree 잔여 변경에 의존하지 않으며 최종 conformance 게이트가 통과한다.
- 삭제(deletion)는 현재 `ContentStorePort` 계약에 method가 없으므로 구현·시나리오 대상이 아니다(AD-4 원문 삭제는 후속 epic이 계약을 정립한다).

## Sweep reconciliation (2.11, 2026-10-26)

Entry 6 required no additional product implementation; its existing versioned
write/read contract is covered by the final three-backend conformance run.
The omitted-xtask integration note above is resolved, not outstanding work.
