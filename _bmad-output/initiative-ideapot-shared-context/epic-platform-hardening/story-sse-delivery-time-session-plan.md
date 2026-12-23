---
title: 'SSE 프레임 전달 시점의 세션 재검증'
type: 'fix'
ticket: '2'
created: '2026-12-22'
status: done
risk: 'high'
---

## Intent
로그아웃·만료·폐기된 세션이 리플레이 페이지 조회 또는 프레임 큐 대기 중에 있어도, 이후 프레임(topic ID/알림)이 클라이언트에 도달하지 않게 한다.

## Invariant
모든 프레임은 큐에서 꺼내 클라이언트에 넘기는 시점에 `SessionLifetimePort::session_active`로 재검증된다. 비활성이면 프레임을 버리고 스트림을 종료하며(수신 측 close로 전달 태스크도 종료) 이후 어떤 프레임도 전달되지 않는다.

## Files changed
- `crates/server/src/sse/mod.rs`: `ReceiverStream` 대신 `SessionBoundStream`(dequeue 후 세션 확인 → 전달/종료).
- `crates/server/src/sse/tests.rs`: 큐에 쌓인 뒤 폐기되는 프레임 테스트 2건.

## Tests
`cargo test -p ideapot-server --features ssr frame_queued_before_revocation initial_frame_queued_before_revocation` (feature 이름은 기존 sse 테스트 실행과 동일하게). 수정 전에는 큐에 쌓인 프레임이 폐기 후에도 `Some`으로 전달되어 실패한다.

## Residual risk
요청당 프레임마다 세션 조회 1회 추가(세션 저장소 읽기). 확인 중 저장소 오류는 폐기로 취급(기존 포트 계약).

## Review follow-up
- `SessionStore::live_until`(pg, turso, 테스트 fake)가 만료 시각을 반환하고, `AuthState::session_active`는 읽기 완료 후의 시계와 비교한다(대기 중 만료 차단).
- 전달 시점 세션 확인에 5초 데드라인(`SESSION_CHECK_DEADLINE`): 초과 시 스트림 종료(fail closed).
- 테스트는 sleep 대신 `ReadProbe`(후속 페이지 읽기 = enqueue 이후)로 동기화. 추가: `session_that_expires_while_the_store_read_waits_is_not_active`, `stalled_session_check_ends_the_stream`.

## Review Triage Log

### 2026-12-22 — Review pass
- verdicts: 3 findings — patch 3
- findings:
  - `[P1]` `[patch]` Expiry was compared with a clock sampled before the session read; `live_until` now returns the expiry and it is compared after the read.
  - `[P2]` `[patch]` A stalled session check left the body open; the check has a deadline and fails closed.
  - `[P2]` `[patch]` The queued-frame test relied on a sleep; it now waits for the post-enqueue read.

## Auto Run Result

**Summary.** Every SSE frame is released only while its session is live at delivery time.

**Verification.** clippy (pg features and wasm), workspace tests, memory/Turso/PostgreSQL conformance, xtask verify and the Turso compose e2e (381/381) passed at 492c0be; on PostgreSQL every spec that failed in the full run passed in the reruns.
