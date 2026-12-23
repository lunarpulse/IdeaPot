---
title: '8.40 writer가 죽어 PUT 결과를 알 수 없는 업로드는 삭제를 완료로 만들지 않는다'
type: 'bugfix'
ticket: '40'
created: '2026-12-22'
status: done
risk: 'high'
---

## Intent

Revision 업로드 writer가 PUT을 보낸 채 죽으면 스토어가 삭제 확인 뒤에 객체를 게시할 수 있다. 제품 안의 어떤 검사도 이를 볼 수 없다.
사용자 결정: 결과를 모르는 업로드는 삭제를 미완료로 남긴다. 운영자 우회 없음.

스토리지 수준 fence(예: 키를 점유하는 sentinel 객체, 조건부 PUT)는 코드에서 RustFS/S3가 강제함을 증명할 수 없고
(`PutMode::Create`는 키가 비어 있으면 늦은 PUT도 성공한다; 키를 점유하면 "객체 없음" 증명과 충돌한다) 채택하지 않았다.

## Invariant

PUT이 시작됐고 writer가 결과를 기록하지 않은 업로드 키는 `Removed`가 되지 않는다. 키가 absent로 읽혀도, 예약이 만료·reclaimed여도 마찬가지다.
`blobs_removed()`가 거짓이므로 삭제 완료/`blobs-not-removed`가 유지되고, 매 실행이 늦게 나타난 객체를 지운다.

## Mechanism

- 새 테이블 `attachment_put_unsettled(blob_key)` (PG `0024`, Turso `0013`, `reservation_target`처럼 mod.rs에 등록).
- `ContentStorePort::begin_upload_put` / `settle_upload_put`: writer(`publish_revision_upload`)가 PUT 전에 기록, PUT이 `Ok` 또는 `Integrity`로 끝나면 제거. Storage 오류(타임아웃 가능)는 미결로 남는다.
- `ContentEraserPort::unsettled_uploads(material)` → `ReservedUpload::outcome_unknown` → `BlobUnconfirmed::UploadOutcomeUnknown` (`erase_blobs`), `upload_read_removed`(recovery)는 false.
- 기본 메서드(no-op/빈 목록)는 테스트 더블용; memory·PG·Turso(+Offloaded)는 모두 구현.

## Files

application: `ports/persistence.rs`, `services/{attachments,deletion_targets,blob_erasure}.rs`, `testkit/commit_memory.rs`, `testkit/conformance/attachment_lifecycle.rs`.
adapters: `pg/topic_store.rs`, `turso/{commit,offloaded,mod}.rs`. migrations `0024`, turso `0013`. docs `pilot-operations.md`.

## Tests

- `crates/application/tests/deletion_blobs.rs::outstanding_put_of_a_writer_that_is_gone_keeps_the_deletion_incomplete_whatever_the_store_does_later` (이전 테스트는 죽은 writer의 업로드를 `Removed`로 확인했다 = 결함; 현재는 늦은 PUT 완료 fake를 모델링).
- conformance `attachment_lifecycle_unsettled_put` (memory/PG/Turso 동일 transcript).

## Residual risk

실패한 업로드(스토리지 오류)도 해당 자료의 삭제를 영구 미완료로 남길 수 있다(결정대로 우회 없음). 새 필드/메서드의 기본 구현은 테스트 더블에만 해당한다.

## Review Triage Log

### 2026-12-22 — Review pass
- verdicts: 5 findings — patch 3, reject 2
- findings:
  - `[P1]` `[patch]` Markers were read before the write-guard probe; they are read after it.
  - `[P1]` `[patch]` Uploads in flight at upgrade had no marker; the migration backfills them once.
  - `[P2]` `[patch]` `store_attachment` accepted a target material and put without a marker; it now reserves untargeted only.
  - `[P1]` `[reject]` Editing migration 0024 breaks a database that applied it: 0024 was never pushed or deployed when edited (two findings, PostgreSQL and Turso).

## Auto Run Result

**Summary.** An upload whose put has no recorded outcome keeps the deletion incomplete.

**Verification.** clippy (pg features and wasm), workspace tests, memory/Turso/PostgreSQL conformance, xtask verify and the Turso compose e2e (381/381) passed at 492c0be; on PostgreSQL every spec that failed in the full run passed in the reruns.
