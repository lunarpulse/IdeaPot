---
title: "ProjectionStorePort 통합(PG)과 투영 리플레이 무결성"
ticket: 7
status: built
---

# Goal

기존 topic·access·AI 투영(topic_list / topic_member / topic_related /
topic_access_version / topic_workbench_stream / ai_session_projection /
data_processing_approval)을 `ProjectionStorePort`의 통합 버전·checkpoint 계약
뒤로 옮기고(Q1=C, 저장소 재작성 아님 — 계약 재구성), 투영 리플레이(재구성)를
해시-검증된 recorded row 기반으로만 재구성해 metadata/payload 불일치와 변조
event_hash/prev_hash row를 큰 소리로 거부한다(회고 액션 3, 심#5:
`pg/topic_store.rs` 리플레이가 metadata만으로 권한 사실을 재구성).

# Changes

1. **계약(application)** — `ports/persistence.rs`에 예약 투영 이름
   `TOPIC_PROJECTION_NAME = "topic_projection"` 추가. `ProjectionStorePort`의
   버전(generation, checkpoint) CAS 의미가 topic·access·AI 투영 가족의
   유일한 checkpoint로 쓰인다(Q1=C 통합 형태 — entry 8 Turso 계약 기준).
2. **PG checkpoint 이관** — `topic_projection_checkpoint` 싱글턴(0007) 폐지,
   `projection_state_versions`(0011)의 `topic_projection` 행으로 이관
   (migration 0015가 기존 값을 이식 후 DROP). catch-up은 포트와 동일한
   CAS SQL(`projection_state.rs` 헬퍼로 공유)로 버전을 읽고 전진한다.
3. **검증된 리플레이 재구성** — `begin_topic_projection_read`의 catch-up이
   이벤트 전체 열(payload, event_hash, prev_hash 포함)을 읽고
   `decode_recorded_row`(metadata↔payload 정준 바이트 검증) + 새
   `decode_rebuild_row`(행 자체 hash-chain 자기검증 + 창 내 stream 연결 검증)를
   통해서만 폴드한다. metadata JSON 직접 재구성 경로(`TopicEventMetadata`,
   `AiSessionEventMetadata` 메타데이터 전용 파싱) 제거.
4. **단일 폴드 경로** — commit 경로와 재구성 경로가 같은
   `apply_topic_projection`(형식화된 DomainEvent 입력)를 공유해 두 경로가
   다른 투영 상태를 만들 수 없게 한다. catch-up이 AI 세션·데이터처리 승인
   이벤트도 폴드(멱등 upsert)해 AI 투영도 삭제 후 재구성 대상이 된다.
5. **AI 읽기 경로** — `session_content`가 metadata 전용 스캔 대신
   `decode_recorded_row`(payload 검증 포함)로 재구성한다.

# Evidence (2026-10-26)

- `cargo test -p ideapot-application`: 30 suites ok (rustc gremlin 회피를 위해 crate
  dir에서 실행).
- `cargo test -p ideopot-adapters --features pg` (비-ignored): 18 suites ok;
  `--features turso`: 6 suites ok.
- throwaway postgres:18 (docker, port 35432) + `DATABASE_URL`로 `--features pg
   -- --ignored` 전체: 35 tests / 18 suites ok — 기존 재구성 시나리오
  (`pg_workbench_rebuild_preserves_privacy_...`, pg_tracer/pg_agreement/
  pg_context_change/pg_sharing/pg_understanding reset 경로, pg_access_upgrade
  0010/0014 업그레이드 경로 포함).
- 신규 `pg_workbench_rebuild_rejects_tampered_ledger_rows`: payload 바이트 변조·
  metadata 스왑(`{event,reason,version}`→999)·event_hash 변조 각각
  `PortError::Unavailable("event payload integrity …" / "event hash chain
  integrity …")`로 거부, 복구 후 baseline과 byte-identical 재구성 확인.
- `cargo xtask conformance`: "all 3 backends passed; normalized transcripts
  identical" — `PersistencePorts.projections` 형태 무변경, harness 3종 무수정.
- clippy(양 crate, --all-targets, -D warnings)·fmt clean.
- 수정 중 발견: 0015 초안이 fresh DB에도 'topic_projection' 행을 넣어 PG 하네스의
  `pg_denied_projection` 롤백 단정(COUNT=0)을 오염 — `ledger_position > 0` 조건으로
  실제 진행 checkpoint만 이식하도록 수정(신규 DB는 (0,0) 미발행 상태로 시작).

# Verify

- 기존 재구성 시나리오(`pg_workbench_rebuild_preserves_privacy_and_revised_purpose_supports_ai_and_membership`,
  pg_tracer/pg_agreement/pg_context_change/pg_sharing/pg_understanding의
  checkpoint reset 경로)가 무변화 의미로 통과 — reset SQL만 새 checkpoint 저장소로 이동.
- 신규 변조 거부 시나리오: payload 바이트 변조 / metadata 스왑 / event_hash 변조
  각각에 대해 재구성 읽기가 `PortError::Unavailable`(무결성 메시지)로 실패하고
  복구 후 원본 뷰와 byte-identical하게 재구성된다.
- application/adapters(포함 PG --ignored, turso) 테스트, `cargo xtask conformance`
  (리포트 무변경), clippy -D warnings, fmt.

# Notes

- `decode_recorded_row` 전체에 hash-chain 검증을 넣지 않는다: 0013 마이그레이션
  이전 legacy placeholder hash([0;32]) 행은 업그레이드 경로(pg_access_upgrade)에서
  합법적으로 읽혀야 한다. 강한 검증은 재구성(rebuild) 경로에만 적용.
- `PersistencePorts.projections` 형태는 불변 → conformance harness 3종 무수정.

## Review Triage Log

### Pass 1 (tmp/review-2.7.md) — 1 high + 2 medium, accepted + patched

- **[High] Anchor each stream at the first row of a replay window** — accepted, patched. `decode_rebuild_row`'s link check only fired when the stream already had an in-window predecessor, so a stream's FIRST in-window row could be rewritten with a self-consistent `prev_hash` + `event_hash` pair and still fold. Patch: `ProjectionRebuildChain::anchor` (ledger.rs) plus an anchoring pass in `begin_topic_projection_read` (topic_store.rs) that, per stream's first in-window row, seeds version 1 against `genesis_prev_hash()` and any later version against the ACTUAL stored predecessor's `event_hash` (one indexed query per anchored stream, never per row; version 0 / missing predecessor / non-32-byte predecessor hash rejected). Test: `pg_workbench_rebuild_rejects_tampered_ledger_rows` extended with (4) a genesis-row rewrite onto a forged nonzero prev_hash and (5) a post-checkpoint terminal row whose predecessor precedes the window — both rejected with "prev_hash does not link the preceding event of the stream", then fold cleanly once restored.
- **[Medium] Assert rollback state before repairing a rejected rebuild** — accepted, patched. The old test's recovery refold could mask surviving partial writes. Patch: `assert_projection_state_locked` helper asserts the five projection tables are still empty and the unified version still (0, 0) immediately after EACH rejection and BEFORE the row is repaired (all four checkpoint-0 attacks); the boundary attack snapshots table counts + version and asserts them unchanged at failure time.
- **[Medium] Exercise migration 0015 with a published legacy checkpoint** — accepted, patched. The old upgrade test bypassed 0015 by writing the destination row directly. Patch: new `pg_0015_carries_published_legacy_checkpoint` migrates through 0014, publishes the legacy singleton at ledger_position 7, runs 0015 for real, asserts ('topic_projection', 0, 7) carried, the legacy table dropped, and rerun stable; plus `pg_0015_leaves_zero_checkpoint_unseeded` pins the zero-source no-seed branch.
