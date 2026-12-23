---
title: '승인 철회와 모델 dispatch의 순서 보장'
type: 'fix'
ticket: '3'
created: '2026-12-22'
status: done
risk: 'high'
---

## 의도

admission commit 뒤 dispatch 전에 같은 키의 승인 철회가 완료돼도 provider가 호출되던 결함을 닫는다. story-untitled-4의 "철회 후 provider 호출 0"을 `ModelPort`를 쓰는 모든 경로(private question, summary, automatic questions/review/context check, breadth-depth, claim draft, wording clarification)에 적용한다. 모든 호출이 `model_admission::call_model` 한 곳을 지난다.

## 불변식

철회가 성공한 뒤에는 그 키의 아직 provider에 진입하지 않은 요청이 provider를 호출하지 않는다. 철회는 느린 provider 응답을 기다리지 않는다.

- dispatch gate = `CommitPort::acquire_dispatch_gate`(`ModelDispatchGate`, `provider/purpose`; topic 단위가 아님 — 한 번의 운영자 승인이 여러 topic을 덮어도 gate는 하나). 기본 구현은 command guard이고, PG는 호출자가 이미 command guard 슬롯을 쥐고 있어 같은 풀에서 또 꺼내면 슬롯 1개 설정에서 자기 자신을 기다리므로 크기가 같은 별도 풀·세마포어(`dispatch_gates`)에서 꺼낸다(교차 프로세스 advisory lock은 동일). 철회와 교체(`revoke_data_processing`, `revoke_data_processing_approval`, 웹 Set, 운영자 `approve_data_processing`)는 commit까지 gate를 잡고, dispatch는 admission commit 뒤 gate 아래에서 승인을 다시 읽고(`current_data_processing` + `permits`) provider future를 한 번 poll(진입)한 뒤 gate를 놓고 응답을 기다린다.
- 승인이 없으면 `CallDenied`: provider 0회, admission 차감은 기존 실패 호출 규칙대로 유지(재시도는 재전송 없음).
- 다중 프로세스 보장: gate 범위는 command guard와 같다. PG는 advisory lock이라 같은 DB를 쓰는 모든 인스턴스, Turso는 공유 guard 디렉터리를 쓰는 모든 프로세스, 프로세스 로컬 모드와 메모리는 한 프로세스. 철회와 "이미 진입한" 요청의 경합(철회가 진입 직후 완료)은 막지 않으며, 그 결과 commit은 기존 approval guard가 거절한다.

## 변경 파일

- `crates/application/src/ports/persistence.rs`, `crates/adapters/src/pg/topic_store.rs`: `acquire_dispatch_gate`(PG는 별도 풀).
- `crates/application/src/services/model_admission.rs`: `acquire_dispatch_gate`, dispatch 전 재확인과 1회 poll.
- `crates/application/src/services/data_processing.rs`: 두 철회 경로가 gate를 잡는다.
- `crates/application/tests/ai_session.rs`: 테스트 4개.

## 테스트

- `withdrawal_between_admission_and_dispatch_calls_no_provider_and_stays_charged`: 변경 전에는 provider가 1회 호출되어 실패한다.
- `without_a_withdrawal_the_admitted_call_reaches_the_provider_once`.
- `withdrawal_completes_while_a_dispatched_provider_call_is_pending`: gate가 응답 대기 동안 유지되면 5초 timeout으로 실패한다.
- `withdrawal_cannot_complete_between_the_approval_read_and_provider_entry`: dispatch가 승인을 읽고 반환하기 전에 시작한 철회는 dispatch가 경계를 넘을 때까지 완료되지 않는다(gate 없으면 즉시 완료되어 실패).

`cargo test -p ideapot-application --test ai_session`

## 잔여 위험

- "진입"은 provider future의 첫 poll이다. 어댑터가 그 poll 안에서 요청을 보내므로 그 뒤의 철회는 이미 dispatch된 호출로 본다.
- dispatch는 provider adapter 진입(future 첫 poll)에서 선형화된다. 첫 poll 이후 TLS 설정 등으로 바이트가 아직 나가기 전에 철회가 완료될 수 있으나 그 호출은 이미 dispatch된 것으로 본다. 응답 헤더까지 gate를 잡는 안은 철회가 생성 한 번 전체를 기다리게 하므로 기각했다.
- gate 획득/재확인 읽기 실패는 `CallInterrupted`(provider 0회, 차감 유지).

## Review Triage Log

### 2026-12-22 — Review pass
- verdicts: 5 findings — patch 4, reject 1
- findings:
  - `[P1]` `[reject]` The first poll can precede bytes on the wire during TLS setup: dispatch is linearized at entry into the adapter; holding the gate to response headers would block a withdrawal for a whole generation.
  - `[P1]` `[patch]` The gate took a second slot from the command-guard pool; it has its own pool, documented in the README budget.
  - `[P1]` `[patch]` Replacement approvals skipped the gate; all four writers take it.
  - `[P2]` `[patch]` The test did not interleave with the approval read; added.
  - `[P1]` `[patch]` Found by the Turso browser suite on 2026-12-23: the gate shared the 256 `cmd-XX.lock` files with command guards, so a call whose two keys met on one file waited on itself forever. The gate has its own `dispatch-XX.lock` files (`dev_runtime_dispatch_gate_never_waits_on_the_callers_own_command_guard`).

## Auto Run Result

**Summary.** A withdrawal or replacement of an approval is ordered against provider dispatch.

**Verification.** clippy (pg features and wasm), workspace tests, memory/Turso/PostgreSQL conformance, xtask verify and the Turso compose e2e (381/381) passed at 492c0be; on PostgreSQL every spec that failed in the full run passed in the reruns.
