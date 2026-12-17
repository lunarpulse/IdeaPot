---
title: '8.8 남은 사본과 외부 전달 기록으로 삭제 완료 여부를 판정한다'
type: 'feature'
ticket: '8'
created: '2026-12-17'
status: 'done'
baseline_revision: 'f1347a51b92e7b977302c93378231e6bd03f8df5'
route: 'full'
route_source: 'auto'
risk: 'high'
review: 'thorough'
review_source: 'pinned'
lenses_ran: ['blind-hunter','edge-case-hunter','verification-gap','intent-alignment']
review_loop_iteration: 0
followup_review_recommended: false
context:
  - '{project-root}/CONVENTIONS.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-audit-and-deletion/epic-audit-and-deletion.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-audit-and-deletion/story-untitled-7-plan.md'
warnings: ['oversized']
deferred: []
---

<intent-contract>

## Intent

**Problem:** 8.5·8.6·8.7은 본문·blob의 제거를 읽어서 확인하는 조각(`ErasureReport`, `BlobErasureReport`, `RestoredErasure`, `confirm_deletions`)만 만들었고 "삭제됨"을 판정하는 곳이 없다. 즉시 지울 수 없는 백업·provider 사본의 상태와 남은 보존 기간을 추적하는 곳도, 출처 불명 출력(`TraceStatus::Incomplete`)과 복구용 기록의 내구 반영을 합산하는 곳도 없으며, 이미 밖으로 나간 내보내기·전달은 삭제 요청과 무관하게 전달 기록에 남아 회수를 암시할 수 있다.

**Approach:** 요청 하나의 완료 여부를 읽기만으로 도출하는 판정 `assess`를 더한다. 본문·blob 제거의 읽기 확인, 출처 추적 완전성, 복구용 기록의 내구 반영, 요청별로 추적한 백업·provider 사본(`RetentionTrackerPort`: 등록·소멸 확인·목록 점검 진술)을 합산하고, 하나라도 빠지면 닫힌 사유의 미완료다. 이미 나간 내보내기·전달은 사본을 회수하지 않은 외부 전달로 따로 표시하되 완료를 막지도, 기록을 바꾸지도, 통지를 보내지도 않는다.

## Boundaries & Constraints

**Always:**

- **완료는 파생이다:** 저장하지 않는 읽기 판정이다. `Complete`는 같은 호출 안에서 (1) 모든 본문이 저장소에서 부재이고 삭제 기록이 있으며, (2) 모든 blob key가 `Missing`이고 보관 설정이 확인되며(없으면 확인 못 함), (3) `TraceStatus::Complete`(출처 불명 출력이 없음), (4) 검증된 복구용 기록이 이 요청의 삭제 효과를 담고 복구 원장이 그것을 반영하며(`Reflected`가 `Original`/`Replayed`/`ByOtherRequest`), (5) 추적된 모든 사본이 소멸 확인(`gone`)이고 두 종류(백업·provider)의 목록 점검 진술이 모든 등록보다 늦게 있을 때만이다. 하나라도 어긋나거나 읽을 수 없으면 `Incomplete`이며 어느 사유가 남았는지 닫힌 enum으로 낸다. 확인을 읽지 못한 것은 완료가 아니다.
- **추적하는 사본:** `CopyKind::{Backup, Provider}`, 요청(`request_event_id`)·종류·불투명 label 단위(label은 `[A-Za-z0-9._:-]`, 1–80자, 본문·제목 아님). 등록 시각, 알려진 보존 종료 시각(`retain_until`, 모르면 없음), 소멸 확인(시각·근거 `RetentionElapsed`/`RemovedByOperator`). 남은 기간은 `Until(남은 µs)`, `Elapsed`(종료 시각이 지났으나 소멸 확인 전), `Unknown`(종료 시각을 모름)이다. `RetentionElapsed` 근거의 소멸 확인은 종료 시각을 알고 지금이 그 이후일 때만 허용되고, 아니면 거절한다. `RemovedByOperator`는 운영자의 진술로 기록되며 제품이 확인했다고 말하지 않는다.
- **목록 점검 진술:** `attest`는 그 종류의 사본이 모두 등록됐다는 운영자의 진술이며 본문·blob이 이미 읽기로 제거 확인된 호출에서만 받는다(그 뒤에 만들어진 백업은 본문을 갖지 않는다). 진술은 해당 종류의 모든 등록보다 늦어야 유효하다. 새 사본을 등록하면 이전 진술은 무효가 된다. 진술이 없으면 사본이 0개여도 `InventoryUnattested`로 미완료다(닫힌 세계가 아니다: 제품은 백업·provider 사본을 스스로 찾지 못한다).
- **외부 전달은 따로 표시하고 회수를 말하지 않는다:** 요청 자료의 이벤트가 기록된 입력(`ExportInput.event_id`)이거나 그 입력의 `ContentRef`가 제거 목록에 있는 내보내기(`HandoffExported`)와 그 전달 진술을 `OutsideCopy { export, delivery }`로 낸다. 읽기만이다: 전달 stream·알림·통지·전송 기록에 아무것도 쓰지 않고 `DeliveryState::version`·`delivered_count`가 그대로이며, `회수됨` 류의 상태 값은 없다. 이 표시는 완료를 막지 않는다(D82: 회수·자동 갱신 통지를 약속하지 않는다).
- **읽기 확인은 8.5·8.6 그대로:** 본문은 `get`=없음 + 삭제 기록, blob은 `get`=`Missing` + `confirm_unretained`. 8.7 `recovery_erasure`의 읽기 확인을 본문·blob으로 나눠 재사용하고 그 동작은 바꾸지 않는다.
- 추적 저장은 PG·Turso·메모리가 같은 의미다: 같은 (요청, 종류, label)의 두 번째 등록은 처음 값을 그대로 두고 처음 행을 돌려준다, 소멸 확인은 처음 것이 남는다, 진술은 가장 늦은 시각이 남는다, 다른 요청의 행은 읽히지 않는다.

**Never:** 새 ledger 이벤트·필드·tag·golden 변경, 복구 기록 codec 변경, 삭제 권한·역할 확장(8.1), 전달 stream·알림에 쓰기, 외부 전달 회수·갱신 통지·재전송, 외부 서명 checkpoint(`verify-ledger`) 통과를 입력으로 삼는 것(8.10 인계), 인용 파생물(8.4)을 남은 사본으로 세는 것, 완료 화면·문구·wire(8.9), 스케줄러·daemon, 요청 효과 없이 본문을 지우는 경로, 판정 결과를 저장·캐시하는 것, 본문·제목·digest를 추적 행이나 출력에 싣는 것.

## I/O & Edge-Case Matrix

| 상태 | 동작 | 기대 결과 |
|---|---|---|
| 본문·blob 제거 확인, 기록 반영, 사본 0개, 두 종류 진술 있음, 출처 추적 완전 | `assess` | `Complete`, 사유 없음 |
| 본문·blob은 제거됐지만 등록된 백업이 소멸 확인 전(종료 시각 미래 / 지났음 / 모름) | `assess` | `Incomplete` + `CopyRetained(Backup, Until/Elapsed/Unknown)`. 소멸 확인 뒤에만 `Complete`로 바뀐다 |
| `RetentionElapsed`로 소멸 확인을 시도했으나 종료 시각 전 또는 모름 | `confirm_copy_gone` | 거절, 행 불변, 판정 불변 |
| 사본 등록 없이 진술도 없음 | `assess` | `InventoryUnattested(Backup)`, `InventoryUnattested(Provider)` |
| 진술 뒤 새 백업 등록 | `assess` | 그 종류 `InventoryUnattested`로 되돌아간다 |
| 본문·blob이 아직 남은 상태에서 `attest` | `attest_inventory` | 거절(`NotRemoved`), 진술 없음 |
| 출처 불명 AI 출력이 있음(`Incomplete{untraced}`) | `assess` | `TraceIncomplete{untraced}`로 미완료 |
| 복구용 기록이 없음/요청의 삭제 효과가 기록에 없음/복구 원장이 반영하지 않음(`Missing`) | `assess` | `RecordNotDurable`로 미완료. 기록은 있고 `Replayed`/`Original`이면 통과 |
| 자료가 내보내기 입력이고 전달 진술까지 있음 | `assess` | `outside_copies`에 `{export, delivery: Some(n)}`, 완료 여부는 다른 조건만으로 결정, 전달 stream 버전·`delivered_count`·알림 호출 수가 `assess` 전후 같다 |
| 관련 없는 자료의 내보내기 | `assess` | 표시 없음 |
| blob 저장소 없음 / 삭제된 key가 다시 읽힘 / 보관 설정 확인 불가 | `assess` | 각각 `BlobsNotRemoved`, 미완료 |
| 같은 시나리오를 메모리·Turso·PG에서 실행 | 추적 저장 conformance | 같은 transcript(첫 등록 우선, 첫 소멸 우선, 최대 진술, 요청별 분리) |

</intent-contract>

## Code Map

기준은 baseline `f1347a5`.

- `crates/application/src/ports/retention.rs`(새; `ports/mod.rs`, `lib.rs`에 내보냄) -- `CopyKind`(`ALL`, `as_str`, `parse`: `backup`/`provider`), `GoneEvidence`(`RetentionElapsed`, `RemovedByOperator`; `as_str`/`parse`: `retention_elapsed`/`removed_by_operator`), `Gone { at_micros, evidence }`, `RetainedCopy { request_event_id, kind, label, registered_at_micros, retain_until_micros: Option<i64>, gone: Option<Gone> }`, `Attestation { request_event_id, kind, attested_at_micros }`, `RetentionRecords { copies, attestations }`, 그리고 `#[async_trait] trait RetentionTrackerPort: Send + Sync { register(copy) -> Result<RetainedCopy, PortError>` (idempotent, 첫 행 우선, 저장된 행 반환)`; mark_gone(request, kind, label, at_micros, evidence) -> Result<Option<RetainedCopy>, PortError>` (없으면 `None`, 있으면 첫 소멸 우선, 저장된 행 반환)`; attest(request, kind, at_micros) -> Result<(), PortError>` (더 늦은 시각만 갱신)`; load(request) -> Result<RetentionRecords, PortError>` (copies는 (kind, label) 순) `}`. `validate_label(&str) -> bool`.
- `crates/application/src/services/deletion_completion.rs`(새; `services/mod.rs`, `lib.rs`) -- (a) `Remaining`(`Until{micros_left: i64}`, `Elapsed`, `Unknown`), `Blocker`(닫힌 enum: `TextsNotRemoved`, `BlobsNotRemoved`, `TraceIncomplete{untraced: usize}`, `RecordNotDurable`, `CopyRetained{kind, label, remaining}`, `InventoryUnattested{kind}`), `CopyStatus`, `OutsideCopy{export: u64, delivery: Option<u64>}`, `DeletionStatus { request_event_id, material_id, topic_id, texts_removed, blobs_removed, trace: TraceStatus, record: RecordState(Durable{sequence}/NotInRecord/NotChecked/NotReflected), copies: Vec<CopyStatus>, outside_copies, blockers }`와 `complete(&self) -> bool`(= blockers 비어 있음). (b) `assess(erasure: RestoredErasurePorts, tracker: &dyn RetentionTrackerPort, record: Option<&VerifiedRecord>, topic_id, request_event_id) -> Result<DeletionStatus, AssessError>`: `workbench_snapshot` → `RemovalTargets::trace`(없으면 `AssessError::NoSuchRequest`) → 읽기 확인(아래 `recovery_erasure`의 두 함수) → 기록 내구 반영(`confirm_deletions(erasure.replay, &record.effects())`에서 `request_event_id`가 같고 `reflected.is_durable()`이며 `TargetAbsent`가 아닌 항목 + `record.deletion_positions()`에서 그 `cause_event_id`의 segment) → 추적 읽기(`erasure.replay.clock.now_micros()`)와 진술 유효성 → 외부 전달(아래) → 사유를 위 순서로 모은다. (c) `register_copy`, `confirm_copy_gone`(위 근거 규칙, `CopyError::{BadLabel, NoSuchCopy, NotElapsed{...}, UnknownRetention}`), `attest_inventory`(읽기 확인이 `Removed`일 때만, 아니면 `CopyError::NotRemoved`). (d) 외부 전달: `fold_delivery(&snapshot)`(`services/delivery`의 기존 fold)로 각 `ExportRecord`를 보고, `exported.inputs`의 `event_id`가 스냅샷 이벤트 중 이 자료의 `MaterialRegistered`/`MaterialRevised`(`material_id`가 같음)이거나 입력의 `content`가 제거 목록(`targets.targets()[*].content`)에 있으면 `OutsideCopy`. concept·relation 항목이 이 자료를 출처로 든 경우(`ConceptSource::Material`)도 표시하되 기존 fold(`ConceptState`)를 읽기만 한다. 아무것도 쓰지 않는다.
- `crates/application/src/recovery_erasure.rs` -- `removed_by_reading`을 `texts_read_removed`와 `blobs_read_removed`(둘 다 `pub(crate)`)로 나누고 `removed_by_reading`은 둘의 합(동작 동일)으로 둔다. 다른 것은 바꾸지 않는다.
- `crates/application/src/testkit/retention_memory.rs`(새; `testkit/mod.rs`) -- `MemoryRetention`: 위 의미의 메모리 구현. `PersistenceHarness::retention_tracker()`의 메모리 구현.
- `crates/application/src/testkit/conformance/persistence.rs`, `.../material_deletion.rs`(또는 새 형제 파일 `deletion_retention.rs`) -- `PersistenceHarness`(`conformance/persistence.rs`)에 `async fn retention_tracker(&self) -> Arc<dyn RetentionTrackerPort>`(마지막 `fresh()`의 DB, `content_eraser`와 같은 규칙)를 더하고 추적 저장 시나리오 `retention_tracking`(첫 등록 우선·첫 소멸 우선·`None` 소멸·최대 진술·요청별 분리·label 순서·`load` 반복 동일)을 세 backend가 같은 transcript로 낸다. 기존 harness 구현자(메모리: `commit_memory.rs`, PG: `pg_persistence_conformance.rs`, Turso: `turso_persistence_conformance.rs`)를 함께 고친다.
- `crates/application/tests/deletion_completion.rs`(새) -- 위 매트릭스 전 행(메모리 backend): `World`·`Faulty` 패턴은 `deletion_blobs.rs`·`recovery_deletion.rs`를 따른다. 복구용 기록은 `testkit/recovery_memory.rs`와 `recovery_replay_scenario.rs`의 `Script`·`Replayer`를 쓴다.
- `migrations/0021_deletion_retention.sql`, `migrations-turso/0010_deletion_retention.sql`(새), `crates/adapters/src/turso/mod.rs`(마이그레이션 목록에 한 줄), `crates/adapters/src/pg/topic_store.rs`(`PgTopicStore`), `crates/adapters/src/turso/commit.rs`(`TursoCommit`) -- 두 테이블 `deletion_retained_copy(request_event_id, kind, label, registered_at, retain_until NULL, gone_at NULL, gone_evidence NULL, PK(request_event_id, kind, label))`와 `deletion_inventory_attestation(request_event_id, kind, attested_at, PK(request_event_id, kind))`(kind CHECK in ('backup','provider'), 식별자는 PG 0014처럼 canonical 텍스트)과 `RetentionTrackerPort` 구현. 첫 행 우선은 `ON CONFLICT DO NOTHING` 뒤 SELECT, 진술은 `ON CONFLICT DO UPDATE SET attested_at = MAX/GREATEST(...)`.
- `crates/cli/src/main.rs`, `crates/cli/src/deletion.rs`(새) -- `Backend`에 `retention: Arc<dyn RetentionTrackerPort>`(PG `store`, Turso `Arc::new(commit.clone())`)를 더하고 명령 두 묶음: `deletion-status --topic <uuid> --request <uuid> [--expected-head <seq>:<hex64>]`와 `deletion-copy register|gone|attest ...`. 형식은 `recovery.rs`와 같다(성공 `<cmd>: ok ...` stdout, 실패 `<cmd>: FAIL <class>: <detail>` stderr). `deletion-status`: 복구용 기록이 설정돼 있고 읽히면 `gate`로 검증한 기록을 `record`로 넘기고, 없으면 `record=unchecked`로 미완료를 낸다. 완료면 `ok complete=true ...` 종료 0, 미완료면 stdout `incomplete ...`와 닫힌 사유 목록, 종료 19. 출력에는 id·수·닫힌 코드만 싣고 label·본문·저장소 메시지는 싣지 않는다. 사용 오류 2, 읽기 실패 15, 요청 없음 11. `deletion-copy`: `register --request --kind backup|provider --label <label> [--retain-until YYYY-MM-DD|unknown]`, `gone --request --kind --label --evidence retention-elapsed|operator-removed`, `attest --topic --request --kind`(읽기 확인 뒤에만). main.rs의 `Available:` 두 문구와 명령 분기를 고친다.
- `docs/pilot-operations.md`(삭제 상태 판정 절), `_bmad-output/initiative-ideapot-shared-context/deferred-work.md`(8.8 절) -- 사본 등록·소멸 확인·목록 점검 운영 절차와 한계(제품이 백업·provider 사본을 스스로 찾지 못한다, 운영자 진술은 제품이 확인하지 않는다, 내보낸 파일의 외부 사본은 추적하지 않고 표시만, 인용 파생물은 사본으로 세지 않는다)와 8.9·8.12 인계.
- 건드리지 않는다: `domain`의 ledger 이벤트·recovery codec, `content_erasure.rs`, `blob_erasure.rs`, `deletion_targets.rs`(읽기만), `delivery` 쓰기 경로, `scripts/*`, wire·web.

## Tasks & Acceptance

**구현 에이전트는 파일을 편집만 한다(CONVENTIONS `Delegated edits`): cargo·컴파일러·포매터·테스트를 실행하지 않는다.**

1. [x] **저장 계약.** `ports/retention.rs`, `ports/mod.rs`, `lib.rs`, `testkit/retention_memory.rs`, `testkit/mod.rs`, 마이그레이션 두 개와 두 adapter 구현. **Gate:** application·adapters(pg, turso) 컴파일.
2. [x] **판정.** `services/deletion_completion.rs`, `recovery_erasure.rs` 분리. **Gate:** application 컴파일.
3. [x] **CLI.** `deletion.rs`, `main.rs`. **Gate:** cli 컴파일(pg, turso, s3 feature), clippy.
4. [x] **테스트.** `tests/deletion_completion.rs`, conformance `retention_tracking` + 세 harness. **Gate:** 메모리·Turso·PG 같은 transcript, 판정 규칙을 되돌리면 실패.
5. [x] **기록.** `docs/pilot-operations.md`, `deferred-work.md`.

**Acceptance Criteria:**

- **AC1 (합산): Given** 본문·blob이 제거 확인되고 기록이 반영된 요청. **When** 등록된 백업이 소멸 확인 전이거나 목록 점검이 없거나 출처 불명 출력이 있다. **Then** `Incomplete`이고 사유가 정확히 그 항목들이며, 마지막 필수 확인(소멸 확인·진술) 뒤의 `assess`만 `Complete`다.
- **AC2 (보존 기간): Given** 종료 시각이 미래·과거·미상인 사본. **When** `assess`와 `RetentionElapsed` 소멸 확인을 한다. **Then** 남은 기간이 `Until`/`Elapsed`/`Unknown`로 나오고 종료 시각 전이거나 모르는 사본의 `RetentionElapsed` 소멸 확인은 거절된다.
- **AC3 (외부 전달): Given** 요청 자료가 기록된 입력인 내보내기와 전달 진술. **When** `assess`를 반복한다. **Then** `outside_copies`에 그 내보내기·전달 번호가 나오고, 전달 stream 버전·`delivered_count`와 알림 호출 수는 그대로이며 완료 여부는 외부 전달에 달리지 않는다.
- **AC4 (읽기 순서): Given** 아직 본문이 남은 요청. **When** `attest`를 시도한다. **Then** 거절되고 이전에 없던 진술이 생기지 않는다.
- **AC5 (세 backend): Given** 같은 추적 시나리오. **When** 메모리·Turso·PostgreSQL에서 실행한다. **Then** transcript가 같다.
- **AC6 (CLI): Given** 미완료 요청. **When** `deletion-status`를 실행한다. **Then** 종료 19와 닫힌 사유 코드이며 label·본문이 출력에 없고, 완료 요청은 종료 0이다.

## Implementation Notes

- Batch 1-5 (the orchestrator compiled and ran the application, Turso, PostgreSQL and CLI tests after the implementation and the review patches): `RetentionTrackerPort` and `MemoryRetention`, PG `0021` and Turso `0010` tables with both adapter implementations, `assess`/`register_copy`/`confirm_copy_gone`/`attest_inventory` in `services/deletion_completion.rs` (`texts_read_removed`/`blobs_read_removed` split out of `recovery_erasure`), the `deletion-status` and `deletion-copy` commands, `tests/deletion_completion.rs`, the `retention_tracking` conformance scenario with its own sibling transcript (`.retention-tracking`, added to `cargo xtask conformance`), `docs/pilot-operations.md` and `deferred-work.md`.
- Choices the plan left open: `--retain-until YYYY-MM-DD` names the last day of retention, so the stored end is the start of the next UTC day; new exit codes of `deletion-copy` are 20 (retention-elapsed refused) and 21 (inventory refused); a configured recovery record that fails the gate stops `deletion-status` with the gate's exit code, only an unconfigured record is `record=unchecked`; `RetentionTrackerPort::register` takes the whole `RetainedCopy` and ignores its `gone`; an attestation is valid only when later than every registration of its kind (strictly).

## Plan Change Log

## Review Triage Log

### 2026-12-17 — Review pass
- verdicts: 27 findings reported (blind 10, edge 13, gap 4 incl. other); findings that are the same defect share one row below, 21 rows — high 0, medium 1, low 17, false 3, maybe-false 0 (intent-alignment lens: descriptive, not counted; its divergences are in the last row)
- findings:
  - `[low]` `[reject]` `deletion-status` prints no copy label, so the operator cannot see which copy is still retained (blind) — the label is the operator's own input and was kept out of output on purpose (AC6); a list view is a new public surface for a problem the operator who registered the label does not have. Recorded in `deferred-work.md`.
  - `[low]` `[patch]` A wrongly registered copy cannot be corrected because the first registration wins (blind) — kept (the stored row must not move under a judgment); `docs/pilot-operations.md` now says register the right one under a new label and close the wrong one with `--evidence operator-removed`.
  - `[medium]` `[patch]` `deletion-copy register`/`gone` accept a mistyped or foreign request id and create orphan rows that `deletion-status` never reads (blind, edge, gap) — both commands now take `--topic` and call `ensure_request` first (`NoSuchRequest`, exit 11); tests `ensure_request_finds_the_request_and_refuses_an_unknown_id`, `assessing_an_unknown_request_is_no_such_request`.
  - `[false]` `[reject]` `record_state` goes `Durable` for any deletion effect of the same material, so another request's effect passes (blind, edge x2, claim) — `confirm_deletions` must report `request_event_id == the assessed request` and a durable reflection, and `decide_request_deletion` allows one request per material stream, so there is no "other" request to confuse; a `ByOtherRequest` effect whose restricting request is the assessed one is the intended pass (the matrix test pins `Original`, `Replayed`, `ByOtherRequest`, `Missing`).
  - `[low]` `[patch]` `deletion-status` cannot complete without an S3 recovery record and the docs do not say it (blind) — stated in `docs/pilot-operations.md`.
  - `[low]` `[patch]` `load` reads copies and attestations in two queries, so a registration and a fresh attestation landing between them can pair a new attestation with a stale copy list (blind, edge) — attestations are now read before copies in PG and Turso (a copy registered after the attestation read has a later `registered_at` and voids it); the memory store reads under one lock.
  - `[low]` `[patch]` Turso and memory accept labels PG rejects (blind, edge, gap) — `validate_label` guards `register`/`mark_gone` in all three stores and the shared `retention_tracking` scenario fails a bad label on every backend; `a_label_outside_the_allowed_set_is_refused_and_leaves_no_row` covers `register_copy`.
  - `[low]` `[patch]` Untested paths: assess errors, CLI exit mapping, `status_line` label leak, repeated confirmation, leap-day dates (blind, gap) — tests added in `tests/deletion_completion.rs` and `cli/src/deletion.rs` (`copy_refusals_map_to_their_exit_codes`, `a_complete_status_exits_0_and_an_incomplete_one_19`, `the_status_line_names_the_blocker_code_and_never_the_label`, `the_epoch_and_a_leap_day_are_dates_...`).
  - `[low]` `[reject]` Hand-rolled calendar arithmetic in the CLI (blind) — a thirty-line pure function with round-trip validation and, now, the epoch and leap-day tests; a date crate would add a dependency to the CLI for one flag.
  - `[false]` `[reject]` The plan is unfinished and nothing was run (blind) — the record is filled at finalization; the orchestrator's runs are in the Auto Run Result.
  - `[low]` `[reject]` The `Available:` usage string is duplicated in `main.rs` (blind) — pre-existing duplication that this change only extended with the new command names.
  - `[low]` `[reject]` A failing delivery or concept fold makes `assess` `Unavailable` although outside copies never block completion (edge) — a delivery stream that does not fold is a storage fault of the whole snapshot read (as in the records list); a verdict that dropped the section would read as "no outside copy", which is the opposite of fail-closed.
  - `[low]` `[reject]` A registering clock behind the attesting clock keeps an old attestation valid (edge) — needs a backwards wall-clock step on the single pilot host between two operator commands; a store-assigned sequence would add a column and ordering rule to every backend for it.
  - `[low]` `[patch]` Repeating a confirmation of an already-gone copy as `RetentionElapsed` before the end fails with exit 20 instead of returning the first confirmation (edge) — `confirm_copy_gone` returns the stored copy when it is already gone; `confirming_a_copy_that_is_already_gone_returns_it_unchanged`.
  - `[low]` `[patch]` The CLI docs say no store message is ever printed, but gate and config failures print the recovery commands' redacted detail (edge claim x2) — module docs and `docs/pilot-operations.md` now say the gate failures use the recovery commands' own redacted detail.
  - `[low]` `[patch]` Exit 11 means both a missing recovery record and no such request/copy (edge) — documented: the `class` field (`missing` against `no-such-request`/`no-such-copy`) tells them apart.
  - `[low]` `[reject]` Exports built from other events of the material are not marked (edge) — an export's recorded input list names the event a carried text comes from (registration or revision); other material events (withdrawal, access change, sharing) carry no text.
  - `[low]` `[reject]` Unreadable snapshot or tracker returns `Err(Unavailable)` rather than an incomplete status (edge claim) — an unread store is not a verdict; `AssessError` says so and the CLI exits 15. Unreadable confirmations (text, blob, retention settings) are `Incomplete`.
  - `[low]` `[patch]` `deletion-status` and `deletion-copy` exit codes and line contents were untested (gap) — see the test row above; `Done::exit_code` is separable and tested.
  - `[low]` `[patch]` `register_copy` label validation was untested (gap) — see above.
  - `[low]` `[reject]` The PG scenarios are `#[ignore]` and the deferred-work note says nothing was run (gap, other) — the same attribute as the 13.18/8.7 PG scenarios; both PG test files and the retention conformance ran with `--include-ignored` against PostgreSQL 18.6, and the note now says the orchestrator ran them.
  - `[false]` `[reject]` The remaining blind-hunter and edge-case rows are the same defects as the rows above (record check, orphan rows, label, snapshot) — each is judged in its row; the false ones were refuted there.
- Intent-alignment lens: descriptive. It named that the outside-copy mark is a field of `DeletionStatus` and not of the shared delivery records, that nothing stores or emits a completion transition, that deletion is driven through test helpers and the CLI wrapper and not a product trigger, and that backup/provider evidence is operator-stated. All are by design and recorded: the shared delivery records are identical for every member, so a mark there would tell members who may not know that a deletion was requested (the visibility rules are 8.9's); completion is derived on every read (AD-5); no scheduler or UI exists yet (8.9, 8.12); the product cannot find backups or provider logs, so the inventory statement is required and the operator's statements are labelled as such.

## Auto Run Result

**Done.**
- **Scope:** a deletion request is now judged complete or not by reading: stored text and file keys removed in the stores, no AI output of unknown provenance, the recovery record holding the request's effect and the ledger reflecting it, every tracked backup or provider copy confirmed gone, and an operator inventory statement for each copy kind later than every registration. Anything missing is a closed blocker and the only complete state is the empty blocker list. Exports that already left the product are named as outside copies of the request (never recalled, never a blocker, nothing written to the delivery stream and no notification).
- **Mechanism:** `RetentionTrackerPort` (memory, PG `0021`, Turso `0010`) stores the operator's copy registrations (kind, opaque label, retention end), gone confirmations (`RetentionElapsed` only when the known end has passed; `RemovedByOperator` as an unchecked statement) and inventory statements (accepted only after reading shows the texts and files removed; voided by a later registration). `assess` derives the verdict on each call; the CLI has `deletion-status` (exit 0 complete, 19 incomplete) and `deletion-copy register|gone|attest`.
- **Files changed:** application `ports/retention.rs`, `services/deletion_completion.rs`, `recovery_erasure.rs`, `lib.rs`, `ports/mod.rs`, `services/mod.rs`, `testkit/retention_memory.rs`, `testkit/commit_memory.rs`, `testkit/mod.rs`, `testkit/conformance/persistence.rs`, `.../persistence/deletion_retention.rs`, tests `deletion_completion.rs`, `persistence_conformance.rs`; adapters `pg/topic_store.rs`, `turso/commit.rs`, `turso/mod.rs`, tests `pg_persistence_conformance.rs`, `turso_persistence_conformance.rs`; migrations `0021_deletion_retention.sql`, `0010_deletion_retention.sql`; cli `deletion.rs`, `main.rs`, `recovery.rs`; `xtask/src/main.rs` (the conformance transcript comparison); `docs/pilot-operations.md`; `deferred-work.md`; this plan.
- **Review breakdown:** patches 11 rows (1 medium, 10 low; none high), deferred 0, rejected 10 rows (3 false, 7 low) with reasons in the log.
- **Follow-up review recommended:** false. One medium was patched (orphan rows from an unchecked request id) and no high.
- **Verification (after the last edit, `RUST_LOG=warn`, logs under `/tmp/b88`):** `cargo fmt --all` then clippy over application, adapters, domain, wire, web, server, cli with the pg, turso, s3, local_fs, web/server, server/server features `--all-targets -- -D warnings` exit 0; `cargo test -p ideapot-application --test deletion_completion --test recovery_deletion --test recovery_replay --test material_deletion --test deletion_blobs --test persistence_conformance` exit 0 (7, 13, 9, 4, 17, 25 passed per target); `cargo test -p ideapot-adapters --features turso --test turso_persistence_conformance --test turso_recovery_replay` exit 0 (15 and 2 passed, including `retention_tracking_conformance`); `cargo test -p ideapot-adapters --features pg --test pg_persistence_conformance --test pg_recovery_replay -- --include-ignored` exit 0 (6 and 2 passed against PostgreSQL 18.6 in a container, including `retention_tracking_conformance`); `cargo test -p ideapot-cli` exit 0. Mutations after the last edit: dropping the copy-retained blocker fails 3 of 13 `deletion_completion` tests, and accepting any attestation fails 1; both restored.
- **Residual risks:** the product does not find backups or provider logs, so completion rests on the operator's registrations and inventory statements, which it does not check (`RemovedByOperator`, the statement itself); a trace with outputs of unknown provenance keeps a request incomplete until they are traced; outside copies are detected from recorded export inputs and concept/relation sources only, not a file a member passed on by hand, and are not shown on the shared delivery records or any screen (8.9); nothing calls `assess` automatically (no scheduler, UI or wire); the review lenses and the implementation ran as `omp -p` children.

## Design Notes

**왜 파생 판정인가:** AD-5(파생물은 저장하지 않는다)와 8.5–8.7의 "매번 새로 도출" 계약을 따른다. 판정 결과를 저장하면 복구·재시도에서 낡은 "완료"가 남는다. 저장하는 것은 사람의 사실 두 가지뿐이다: 어떤 사본이 있고 언제까지 보존되는지, 그리고 목록이 빠짐없다는 진술.

**왜 진술이 필요한가:** 제품은 `pilot-backup.sh`의 백업 세트나 provider 쪽 로그를 스스로 열거하지 못한다. 등록된 사본이 0개라는 사실만으로 "없다"를 말하면 fail-open이다. 진술을 요구하고, 진술은 본문·blob의 읽기 제거 확인 뒤에만 받아(그 뒤에 만들어진 백업은 본문을 갖지 않는다) 등록보다 늦어야 유효하게 한다.

**외부 전달:** D82는 외부로 나간 사본의 회수와 자동 갱신 통지를 약속하지 않는다. 그래서 표시는 읽기 파생이고 완료를 막지 않는다. 기록된 입력(AD-5의 정확한 입력 기록)이 근거이며, 입력 기록에 오르지 않은 경로(구성원이 파일을 열어 손으로 옮긴 것)는 알 수 없다.

## Verification

A8에 따라 원래 종료 코드·run-owned 로그(`/tmp/b88`)를 남긴다. `RUST_LOG=warn`.

- `cargo test -p ideapot-application --test deletion_completion --test recovery_deletion --test recovery_replay --test material_deletion --test deletion_blobs --test persistence_conformance`
- `cargo test -p ideapot-adapters --features turso --test turso_persistence_conformance --test turso_recovery_replay`; PG: `cargo test -p ideapot-adapters --features pg --test pg_persistence_conformance --test pg_recovery_replay -- --include-ignored`(deletion/retention 시나리오)
- `cargo test -p ideapot-cli`; `cargo fmt --all -- --check`; clippy(`-D warnings`, 전 feature); 끝으로 `cargo xtask verify`.
