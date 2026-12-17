---
title: '8.6 첨부의 모든 버전에서 blob 바이트가 사라졌는지 확인한다'
type: 'feature'
ticket: '6'
created: '2026-12-17'
status: 'done'
baseline_revision: 'e0bf1a580b9702b5dc7eb36c1b05589d4c9c4df8'
route: 'full'
route_source: 'auto'
risk: 'high'
review: 'thorough'
review_source: 'pinned'
lenses_ran: ['blind-hunter','edge-case-hunter','verification-gap','intent-alignment']
review_loop_iteration: 0
followup_review_recommended: true
context:
  - '{project-root}/CONVENTIONS.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-audit-and-deletion/story-untitled-5-plan.md'
warnings: ['oversized']
deferred: []
---

<intent-contract>

## Intent

**Problem:** 8.5는 파일 원본의 텍스트만 지우고 blob 바이트는 `TargetErasure::blob`으로 "아직 남음"이라 보고만 한다. 자료 개정마다 다른 key로 올라간 첨부 바이트는 그대로이며, 현재 key의 읽기 실패나 만료 예약 회수는 참조된 첨부 전체의 실삭제를 증명하지 않는다. 버전 보관·잠금이 켜진 bucket에서는 key를 지워도 바이트가 객체 버전으로 남는다.

**Approach:** `RemovalTargets`의 모든 `OriginalBlob` 대상(개정마다 하나, 각자의 `BlobRef`)을 `BlobEraserPort`(`BlobStorePort` 확장: 무버전·무잠금 재확인 `confirm_unretained`)로 key별 멱등 삭제하고, 저장소를 다시 읽어 `Missing`을 확인한 뒤 보관 설정을 다시 확인한 경우에만 `Removed`로 보고한다. 삭제·읽기·보관 확인 어느 하나라도 실패하면 닫힌 사유의 `Unconfirmed`로 남고 재시도가 같은 결과에 이른다. 무관한 첨부는 건드리지 않는다.

## Boundaries & Constraints

**Always:**

- **삭제 대상은 목록의 key만:** `RemovalTargets::targets()`에서 `blob`이 있는 대상의 key만 지운다. 다른 자료의 첨부·예약·만료 회수 대상은 그대로다. 삭제 권한·요청 조건은 바꾸지 않는다(8.1).
- **확인은 다시 읽어서:** `Removed`는 그 key의 `delete`가 성공하고 이어진 `get`이 `Missing`이며, 그 pass 안에서 `confirm_unretained`가 성공한 경우뿐이다. 보관 설정을 읽을 수 없거나 버전 보관·잠금·기본 보존이면 최신 key가 이미 없어도 `Removed`가 아니다. 호출 성공만으로 보고하지 않는다. 이유는 닫힌 enum이며 저장소 메시지·바이트·key 밖의 값을 담지 않는다.
- **일부만 실패해도 나머지는 계속:** key 하나의 삭제 실패는 그 대상만 `Unconfirmed`로 두고 다른 key는 시도·확인한다. 재시도는 `RemovalTargets::trace`를 다시 도출해 같은 최종 상태에 이른다(삭제된 key를 다시 지우는 것은 성공).
- **`material_attachment` 행(key·digest·크기)은 지우지 않는다:** 이 행이 재시도가 key를 찾는 유일한 경로다(8.5 인계). blob 바이트만 이 이야기가 지운다.
- 버전 읽기·업로드 예약(`persistence.rs`), key 멱등 삭제(`BlobStorePort::delete`), 버전 보관·잠금 bucket 거부(`s3_blob.rs::inspect_bucket`)는 재사용한다.

**Never:** 삭제 완료·"삭제됨" 판정이나 표시(8.8·8.9), 백업·복구 기록(8.7), 삭제 권한·역할 확장, 새 ledger 이벤트·필드·golden 변경, `material_attachment` 행·예약 행 삭제, 만료 예약 회수 경로 변경, `erase_requested`(8.5)의 동작 변경, 스케줄러·daemon 추가, 제품 코드에서의 호출 추가, `BlobStorePort`에 필수 메서드를 더해 기존 구현·test double을 넓히는 것.

## I/O & Edge-Case Matrix

| 상태 | 동작 | 기대 결과 |
|---|---|---|
| 서로 다른 key의 두 개정(v1·v2), 무관 자료 U의 첨부 | `erase_blobs` | 두 key 모두 `get`이 `Missing`, 두 대상 `Removed`. U의 바이트는 그대로 읽힌다. 보관 확인은 한 pass에 한 번 |
| 두 key가 모두 사라졌는데 `confirm_unretained`가 실패 | pass | 두 대상 모두 `Unconfirmed(RetentionUnverified)`, 보고는 `blobs_removed() == false`. 확인이 풀린 뒤의 재시도는 모두 `Removed` |
| 한 key의 `delete`가 실패 | pass | 그 대상만 `Unconfirmed(DeleteFailed)`, 다른 key는 `Removed`(최신 key가 없어도 전체는 완료가 아니다). 장애 해소 뒤 재시도와 그 반복은 같은 `Removed` 보고, U는 그대로 |
| `delete`가 성공을 답하고 지우지 않음 / 확인 `get`이 저장소 오류 | pass | 각각 `StillStored` / `Unreadable`이고 `Removed`가 아니다. digest가 맞지 않는 바이트가 남은 `Integrity`도 `StillStored` |
| 파일 대상이 없는 자료(텍스트·오프라인·connector) | pass | 빈 보고, `blobs_removed() == true`, `confirm_unretained`를 부르지 않는다 |
| 라이브 RustFS(무버전 bucket)에서 두 key를 지움 | S3 `BlobEraserPort` | 두 key 부재, 객체 버전 목록에도 없음, `confirm_unretained` 성공. 이후 bucket에 versioning을 켜면 `confirm_unretained`가 실패 |

</intent-contract>

## Code Map

기준은 baseline `e0bf1a5`이다.

- `crates/application/src/ports/blob_store.rs` -- `BlobStorePort`는 그대로. 확장 trait `BlobEraserPort: BlobStorePort`와 메서드 `confirm_unretained(&self) -> Result<(), BlobStoreError>`를 더한다(8.5의 `ContentEraserPort`와 같은 패턴: 삭제 역할만 가진다). `ports/mod.rs`, `lib.rs`가 `BlobStorePort`를 내보내는 자리에 함께 내보낸다.
- `crates/application/src/services/blob_erasure.rs`(새, `services/mod.rs`·`lib.rs`에 `content_erasure`와 같은 방식으로 등록) -- `erase_blobs(blobs: &dyn BlobEraserPort, targets: &RemovalTargets) -> BlobErasureReport`. `BlobUnconfirmed::{DeleteFailed, StillStored, Unreadable, RetentionUnverified}`, `BlobState::{Removed, Unconfirmed(BlobUnconfirmed)}`, 대상별 `BlobErasure { material_id, material_version, blob: BlobRef, state }`, 보고 `BlobErasureReport { cause_event_id, material_id, blobs }`와 `blobs_removed()`, `unconfirmed()`.
- `crates/application/src/services/content_erasure.rs` -- 문서 주석의 "until the blob story removes them"을 `blob_erasure::erase_blobs`가 지운다는 말로 고친다. 동작은 바꾸지 않는다.
- `crates/application/src/testkit/blob_memory.rs` -- `MemoryBlobStore`가 `BlobEraserPort`를 구현(항상 성공).
- `crates/adapters/src/local_blob.rs` -- `LocalBlobStore`가 `BlobEraserPort`를 구현(파일 삭제는 모든 바이트를 지우므로 항상 성공). `crates/adapters/src/s3_blob.rs` -- `S3BlobStore::confirm_unretained`는 `inspect_bucket(&self.settings)`를 다시 실행하고 실패 문자열을 `BlobStoreError::Storage`로 낸다(자격 증명은 `inspect_bucket`이 이미 싣지 않는다). `inspect_bucket`·`S3BlobStore::connect`는 바꾸지 않는다.
- `crates/application/src/testkit/conformance/blob_store.rs` -- `blob_eraser_conformance_suite<S: BlobEraserPort + ?Sized>(store, seed)`: 키 셋 put, 두 key와 무관 key 중 두 개를 지우고 `get`이 `Missing`, 무관 key 보존, 재삭제 성공, `confirm_unretained` 성공.
- 테스트: `crates/application/tests/blob_store_port.rs`(메모리), `crates/adapters/tests/local_blob_store.rs`(로컬), `crates/adapters/tests/s3_blob_store.rs`(RustFS, `#[ignore]`: 계약 + 두 key 삭제 후 `GET ?versions`에 key가 없음 + 연결 뒤 versioning을 켜면 `confirm_unretained`가 실패. RustFS가 `?versions`를 지원하지 않으면 그 한 검사만 `ListObjectsV2`로 바꾸고 이유를 보고한다), 새 `crates/application/tests/deletion_blobs.rs`(위 매트릭스. `deletion_dependents.rs`의 `World`·`register_stored`·`append`·`send`·`request_event` 패턴을 복사해 파일 자료를 개정 두 번까지 저장 이벤트로 등록(`MaterialRevised`에 `attachment: Some`)하고 `RequestMaterialDeletion`을 보낸 뒤 `RemovalTargets::trace`로 목록을 얻는다. 실패 주입 `Faulty` 블롭 저장소: key별 delete 실패, delete 무동작, get 저장소 오류, `confirm_unretained` 실패·호출 횟수).
- 건드리지 않는다: `RemovalTargets` 판정, `ContentEraserPort`, `inspect_bucket` 판정 규칙, 예약 회수(`attachments.rs`), `material_attachment` 저장소 행, ledger.
- `_bmad-output/initiative-ideapot-shared-context/deferred-work.md` -- 8.6 절을 더해 8.5의 8.6 인계를 해소 기록으로 남기고 8.7·8.8·8.9 인계(남는 것: `material_attachment` 행의 key·digest, 백업·스냅샷, 제품 호출자 없음)와 한계를 적는다.

## Tasks & Acceptance

**구현 에이전트는 파일을 편집만 한다(CONVENTIONS `Delegated edits`): cargo·컴파일러·포매터·테스트를 실행하지 않는다.**

1. [x] **포트와 세 저장소.** `BlobEraserPort`와 메모리·로컬·S3 구현. **Gate:** application·adapters(`s3`) 컴파일, clippy.
2. [x] **삭제 서비스.** `blob_erasure.rs`의 `erase_blobs`와 보고. **Gate:** application 컴파일.
3. [x] **공용 conformance.** `blob_eraser_conformance_suite`를 메모리·로컬·S3 테스트에서 실행. **Gate:** 세 저장소 통과(S3는 라이브 RustFS).
4. [x] **서비스 테스트.** `deletion_blobs.rs` 매트릭스 전 행. **Gate:** 통과, 변경을 되돌리면 실패.
5. [x] **기록.** `deferred-work.md`.

**Acceptance Criteria:**

- **AC1 (모든 개정의 key): Given** 서로 다른 key의 두 개정과 무관 자료의 첨부. **When** `erase_blobs`를 실행한다. **Then** 두 key가 저장소에서 `Missing`이고 두 대상이 `Removed`이며 무관 첨부 바이트는 그대로다.
- **AC2 (보관 확인 실패는 미완료): Given** 보관 설정을 다시 읽을 수 없거나 버전 보관·잠금이 있다. **When** pass를 실행한다. **Then** 모든 key가 이미 없어도 대상은 `Unconfirmed(RetentionUnverified)`이고, 확인이 풀린 재시도는 `Removed`다.
- **AC3 (한 key 실패는 미완료·재시도): Given** 한 key의 삭제 실패(또는 무동작·읽기 불가). **When** pass를 실행한다. **Then** 그 대상만 `Unconfirmed`, 최신 key가 없어도 `blobs_removed()`는 false이고 재시도와 반복은 같은 `Removed`에 이르며 무관 첨부는 남는다.
- **AC4 (라이브 RustFS): Given** 무버전·무잠금 bucket의 RustFS. **When** 두 key를 지운다. **Then** 바이트와 객체 버전 목록에서 key가 없고, versioning을 켠 뒤의 `confirm_unretained`는 실패한다.

## Implementation Notes

- Batch 1: `BlobEraserPort: BlobStorePort` is a separate trait with one method, `confirm_unretained`, like 8.5's `ContentEraserPort`: the memory and local stores confirm unconditionally (a deleted file or map entry keeps no bytes), the S3 store re-runs `inspect_bucket` (versioning Enabled or Suspended, object lock, default retention, unreadable configuration). `BlobStorePort` and the startup check are unchanged.
- Batch 2: `erase_blobs` walks the `OriginalBlob` targets (one per revision, each its own `BlobRef`), deletes and reads each key again (`Missing` is the only absent answer), and asks `confirm_unretained` once after all deletes, only when some key read as absent; a failed check turns just those keys into `RetentionUnverified` and leaves a key's own failure reason alone. A target list without a file returns an empty report and asks the store nothing.
- Batch 3: conformance `blob_eraser_conformance_suite` (memory, local, live RustFS), `deletion_blobs.rs` (matrix rows plus the review's mixed-failure and ordering cases), an S3 test that lists `?versions` with a positive control before the delete and then enables versioning and expects `confirm_unretained` to fail.
- The implementation ran in a child `omp -p` process with edit-only instructions; the main session ran every compiler, formatter and test. The child also created `deletion_blobs.rs` committing events without the recovery recorder, which the request refuses (`Unavailable`); the fixture now uses `RecordingCommitPort` like `deletion_dependents.rs`.
- RustFS for the live run: `rustfs/rustfs:1.0.4@sha256:ed9210d6…` on loopback port 9086, removed afterwards.
- Known limits: nothing in the product calls `erase_blobs` yet (8.8, 8.9). `material_attachment` rows and reservation rows stay. Bucket-level settings are what is re-read: per-object retention or legal hold on a store without object lock is not detected, and there is no per-key version listing in production code (the epic reuses the bucket rejection).

## Plan Change Log

## Review Triage Log

### 2026-12-17 — Review pass
- verdicts: 20 findings — high 0, medium 3, low 14, false 3, maybe-false 0 (intent-alignment lens: descriptive, not counted; its divergences are in the last row)
- findings:
  - `[false]` `[reject]` Suspended versioning is not covered by `confirm_unretained` (blind) — `inspect_bucket` refuses `Enabled` and `Suspended` (`s3_blob.rs`), and the live suite already pins both refusals.
  - `[low]` `[patch]` The S3 `?versions` absence check may check nothing (blind, gap) — a plain bucket cannot hold versions and nothing showed the listing names a stored key; the test now lists before the delete and asserts both keys appear (positive control), then asserts they are gone; run live, passes.
  - `[low]` `[reject]` The shared eraser suite cannot fail on the retention contract and has no delete-no-op mutant (blind) — the negative retention path is the live S3 test (versioning enabled after connect), the service tests inject a no-op delete (`StillStored`), and the suite's `Missing` check after a delete is the base suite's contract.
  - `[low]` `[reject]` The 8.5 section was not edited (blind) — the 8.5 text is a dated record; the new 8.6 section opens with the resolution of its hand-off.
  - `[low]` `[reject]` Blob and text reports are not combined (blind) — the combination is the completion judgment (8.8) and is stated there as a hand-off.
  - `[low]` `[patch]` No mixed-failure, shared-key or cleared-retention test (blind) — the mixed case is patched with the gap lens's finding below; a shared key cannot occur (a reservation key is committed once), and a retry after a cleared check is in the existing retention and delete tests.
  - `[low]` `[reject]` Failure causes are dropped without a diagnostic (blind) — a closed enum is the report contract (no store text in a report); logging belongs to the caller.
  - `[low]` `[reject]` No concurrency or timeout control (blind) — the S3 client has request timeouts and retries (`s3_blob.rs`); a pass is a rare operation over a few files.
  - `[false]` `[reject]` The plan artifact is unfinished (blind) — the record is written at finalization.
  - `[low]` `[patch]` The same-pass guarantee is weaker than worded (blind) — the check follows all deletes once, not per key; stated in `deferred-work.md`.
  - `[low]` `[reject]` The same key twice would be deleted twice and could diverge (edge) — a blob key is a one-use reservation, and `delete` is idempotent.
  - `[false]` `[reject]` `Missing(k)` of another key counts as absent (edge) — a store answering about a different key violates the port contract; no store does.
  - `[low]` `[reject]` A concurrent re-put after the read (edge) — the key's reservation is `Committed`, so no upload can put it again; the next pass would re-read anyway.
  - `[low]` `[reject]` A versioned or locked bucket reads like a transient failure (edge) — both are `Unconfirmed`, and a retry re-reads the configuration; a closed split would add enum surface for the same caller action.
  - `[low]` `[reject]` Per-key version listing in production code (edge) — the epic's Assumption reuses the bucket-level rejection; recorded as a limit.
  - `[low]` `[reject]` Offline and connector materials are not exercised (edge) — their listing without a blob is pinned by `deletion_dependents` (`a_file_an_image_and_an_offline_record…`), and `erase_blobs` only reads `target.blob`.
  - `[medium]` `[patch]` A failed delete would lose its reason if the retention downgrade touched every target (edge, gap) — new `a_failed_delete_keeps_its_own_reason_when_the_retention_check_fails_too`; verified the downgrade is limited to absent keys.
  - `[medium]` `[patch]` The retention check's place in the pass is unpinned: a check before the deletes passes every test (gap) — `Faulty` records the watched keys still stored when the check runs and the main test asserts none; a mutant that checks first fails three tests, restored afterwards.
  - `[medium]` `[patch]` Same as the row above for the mixed failure (gap) — covered by the mixed-failure test (grouped with the edge row).
  - `[low]` `[patch]` The `?versions` listing in a plain bucket cannot fail (gap, other) — same fix as the positive-control row.
- Intent-alignment lens: descriptive. It named that "all object versions absent" is inferred from the bucket check plus `Missing` instead of a per-key version listing, that the local and memory stores confirm trivially, that the live test is `#[ignore]`, and that no product code calls the pass. All four are recorded as limits in `deferred-work.md` and Implementation Notes; none contradicts the epic's reuse decision.

## Auto Run Result

**Done.**
- **Scope:** the stored bytes of every revision of a requested file original are removed from the blob store by key and confirmed absent, and a pass counts as complete only when the store's no-versioning/no-lock settings were re-read in that same pass.
- **Mechanism:** `BlobEraserPort::confirm_unretained` (memory, local; S3 re-runs `inspect_bucket`); `erase_blobs(&dyn BlobEraserPort, &RemovalTargets) -> BlobErasureReport` deletes each listed key, reads it again (`Missing`), then confirms retention once; per-key `Removed` or closed `Unconfirmed(DeleteFailed | StillStored | Unreadable | RetentionUnverified)`; one key's failure does not stop the others and a retry derives the list again and reaches the same result; unrelated attachments, attachment rows and reservations are untouched.
- **Files changed:** application `ports/{blob_store,mod}.rs`, `services/{blob_erasure(new),content_erasure,mod}.rs`, `lib.rs`, `testkit/{blob_memory,conformance/blob_store}.rs`, tests `blob_store_port.rs`, `deletion_blobs.rs`(new); adapters `local_blob.rs`, `s3_blob.rs`, tests `local_blob_store.rs`, `s3_blob_store.rs`; `deferred-work.md`; this plan.
- **Review breakdown:** patches 5 rows (3 medium rows in 2 root causes, 2 low), deferred 0, rejected 15 rows with reasons in the log.
- **Follow-up review recommended:** true. Two medium root causes were patched (ordering of the retention check, the reason kept for a failed delete). The unverified risk: `confirm_unretained` reads bucket-level settings only, so a per-object retention or legal hold on a store without object lock, and the S3 path of the pass itself (the service tests run against an in-memory double; the live RustFS test covers the port, not `erase_blobs`), have no end-to-end proof.
- **Verification (after the last edit, `RUST_LOG=warn`, logs under `/tmp/b86`):** `cargo fmt --all -- --check` exit 0; `cargo clippy -p ideapot-application -p ideapot-adapters -p ideapot-domain -p ideapot-wire -p ideapot-web -p ideapot-server --features ideapot-adapters/pg,ideapot-adapters/turso,ideapot-adapters/s3,ideapot-adapters/local_fs,ideapot-web/server,ideapot-server/server --all-targets -- -D warnings` exit 0; `cargo test -p ideapot-application --test deletion_blobs --test blob_store_port` exit 0 (7 + 5 passed; a mutant that confirms retention before the deletes fails 3 of the 7, restored); `cargo test -p ideapot-adapters --features s3,local_fs --test local_blob_store` exit 0 (4 passed); live RustFS 1.0.4 `IDEAPOT_S3_TEST_ENDPOINT=http://127.0.0.1:9086 … cargo test -p ideapot-adapters --features s3 --test s3_blob_store -- --ignored` exit 0 (10 passed, including the eraser contract and the versions test); `cargo test -p ideapot-application -p ideapot-domain -p ideapot-wire --no-fail-fast` exit 0 (2794 passed, 0 failed); `tickets.py status epic-audit-and-deletion` problems empty; `cargo xtask verify` exit 0 (ALL GUARDS PASSED, 129 s). PG and Turso persistence conformance were not rerun: no persistence-store code changed.
- **Residual risks:** nothing in the product calls `erase_blobs` yet (8.8, 8.9); `material_attachment` rows (key, digest, size), reservation rows, backups, snapshots and the digests in ledger events remain; per-object retention without object lock is not detected; the review lenses ran as `omp -p` children and the implementation ran in one edit-only child.

## Design Notes

**보관 확인은 지운 뒤에 한 pass에 한 번.** 설정은 시간에 따라 바뀔 수 있어 "지금 이 key에는 바이트가 없고 지금 bucket은 버전을 보관하지 않는다"가 한 pass 안에서 함께 참일 때만 완료로 읽는다. 지우기 전의 확인은 결과를 보증하지 못한다. 설정을 읽지 못한 pass도 delete는 시도한다: 확인되지 않은 채로 남을 뿐 바이트가 더 오래 남을 이유가 없다.

**`get`이 `Missing`이면 모든 객체 버전의 부재다** — 무버전·무잠금이 같은 pass에서 확인된 bucket에서만. 그 전제가 `confirm_unretained`이고, 그래서 둘은 `Removed`의 필요조건이다.

## Verification

A8에 따라 원래 종료 코드·run-owned 로그(`/tmp/b86`)를 남긴다.

- `cargo test -p ideapot-application --test blob_store_port --test deletion_blobs`; `cargo test -p ideapot-adapters --features s3 --test local_blob_store`; RustFS(`IDEAPOT_S3_TEST_ENDPOINT` 등) `cargo test -p ideapot-adapters --features s3 --test s3_blob_store -- --ignored`.
- `cargo test -p ideapot-application -p ideapot-domain -p ideapot-wire --no-fail-fast`; PG·Turso 영속 conformance(`material_deletion`)는 회귀 확인.
- `cargo fmt --all -- --check`; clippy(`-D warnings`); 끝으로 `cargo xtask verify`.
