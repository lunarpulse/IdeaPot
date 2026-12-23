---
title: '고객 답의 첫 인용과 답 정정의 경합을 막는다'
type: 'bugfix'
ticket: '12'
created: '2026-12-22'
status: done
risk: 'high'
---

## Intent

무표시 고객 답을 처음 인용하는 claim commit이 정정(또는 대체) snapshot과 commit 사이에 들어가도 정정은 충돌 없이 commit되어, 인용 주장의 재검토(맥락 전진·재논의·실행 정지)가 빠졌다. 인용 claim은 relay stream을 쓰지 않고 버전만 선언하므로 stream 버전으로는 충돌하지 않았다.

## Invariant

정정·대체 commit은 자기 snapshot 뒤에 그 진술을 인용하는 claim 기록·검토가 commit되어 있으면 `Conflict`다(재시도는 인용 claim을 보고 재검토를 포함한다). 반대 순서(정정이 먼저)는 인용 쪽이 relay stream 버전 선언으로 이미 `Conflict`다. 전체 topic 잠금은 쓰지 않는다.

## Files changed

- `ports/persistence.rs`: `TopicSnapshotGuard`에 `citation_position`/`cited_statements`, `statement_citations`, `matches_statement_citation`.
- `testkit/commit_memory.rs`, `adapters/src/pg/topic_store.rs`, `adapters/src/turso/commit.rs`: 같은 조건을 commit 장벽 안에서 검사.
- `services/client_relay.rs`, `client_relay/commands/statements.rs`: 정정·대체가 `commit_fenced`로 guard를 제출.
- `testkit/conformance/persistence/client_relay_correction.rs`: 두 순서 시나리오(`citation_first`, `correction_first`)와 guard 단언. memory·PG·Turso에서 실행된다.

## Tests

`cargo test -p ideapot-application` (memory conformance)와 PG·Turso persistence conformance 스위트의 `client_relay_correction` 시나리오. guard가 없으면 `citation_first`에서 낡은 정정이 충돌 없이 commit된다.

## Residual risk

guard는 snapshot 이후 같은 topic의 모든 Claim 이벤트를 디코드해 비교한다(deletion guard와 같은 비용 모델).

## Review Triage Log

### 2026-12-22 — Review pass
- verdicts: 0 findings
- findings:
  - none: the adversarial review found no defect in the citation guard.

## Auto Run Result

**Summary.** A correction or later statement conflicts with a first citation committed after its snapshot.

**Verification.** clippy (pg features and wasm), workspace tests, memory/Turso/PostgreSQL conformance, xtask verify and the Turso compose e2e (381/381) passed at 492c0be; on PostgreSQL every spec that failed in the full run passed in the reruns.
