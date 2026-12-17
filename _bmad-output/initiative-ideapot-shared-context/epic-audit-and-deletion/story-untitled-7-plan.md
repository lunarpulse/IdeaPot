---
title: '8.7 삭제 효과를 백업 복구에 재적용하고 내구 반영 위치를 확인한다'
type: 'feature'
ticket: '7'
created: '2026-12-17'
status: 'done'
baseline_revision: 'ad8e882d41ea3d49d1404a372176a8924cda7c1a'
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
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-audit-and-deletion/story-tracer-s-05-plan.md'
warnings: ['oversized']
deferred: []
---

<intent-contract>

## Intent

**Problem:** 8.1은 삭제 요청의 복구 효과(tag 10)를 요청 batch와 같은 AD-2 batch로 외부 기록에 남기지만, 복구 재생은 그 효과를 쓰지 않고 "원장에 요청 이벤트가 있을 때만 건너뜀"으로 fail-closed 한다. 그래서 삭제 전 백업으로 되돌린 DB는 `recovery-apply`가 실패해 열 수 없거나, 억지로 열면 삭제를 요청한 본문·첨부가 그대로 읽힌다. 8.5·8.6의 실삭제 기록(`content_erasure`)과 blob 삭제는 DB·bucket과 함께 되돌려져 복구본에는 삭제 전 바이트가 있다. 또 삭제 효과가 외부 기록의 어느 위치에 내구 반영됐는지 운영자가 확인할 수단이 없다.

**Approach:** 13.18의 codec·gate·replay 위에서 (1) 재생이 `MaterialDeletionRequested` 효과를 기록된 요청자의 같은 종류 새 이벤트로 undecorated commit port에 다시 쓰고(권한을 새로 판정하거나 부여하지 않는다), (2) 재생 뒤 복구된 원장의 요청 이벤트마다 8.5·8.6의 `erase_requested`·`erase_blobs`를 다시 돌려 확인된 경우에만 `recovery-apply`가 성공하고 `recovery-check --with-db --require-applied`가 pending 0을 말하게 하며, (3) 외부 기록에서 삭제 효과가 든 가장 새 segment의 위치(`seq:digest`, `--expected-head`로 그대로 쓸 수 있는 head)와 원장에서 그 요청이 반영된 위치(원래/재생/다른 요청/대상 없음/미반영)를 보고한다. 기록 누락·손상·불연속·낡은 cutoff는 기존 gate 종료 코드로 읽기를 막는다.

## Boundaries & Constraints

**Always:**

- **재생은 제한만 적용한다:** 효과의 자료가 복구본에 없으면 noop(아무것도 만들지 않음), 원장에 그 cause의 요청 이벤트가 있거나(원래) 이전 재생이 같은 idempotency key로 남았으면 skipped, 이미 다른 요청이 같은 자료에 있으면 noop, 그 밖에는 `decide_request_deletion`으로 새 `MaterialDeletionRequested`(요청자 = 효과의 `actor_id`, header actor = 시스템, causation·correlation = cause)를 undecorated port로 쓴다. 두 번 돌려도 같은 결과(결정적 idempotency key). 기록에는 다시 쓰지 않는다.
- **열기 전 확인:** `recovery-apply`는 재생 뒤 삭제 요청마다 본문 삭제(`erase_requested`)와 첨부 삭제(`erase_blobs`)가 `Removed`로 확인될 때만 성공한다. 확인 못 하면 종료 코드 17(`replay-failed`)이고 복구 marker는 그대로다. `recovery-check --with-db`의 `pending`은 재생 대기 + 아직 삭제 확인이 안 된 요청 수이며 `--require-applied`는 0이 아니면 16이다. 확인은 읽기만 한다(본문 `get`=없음 + 삭제 기록, blob `get`=`Missing` + `confirm_unretained`).
- **새 종료 코드·분류 없음:** 기존 10–18만 쓴다. 보고는 ok 줄의 추가 필드뿐이다: `deletions=<n> deletion_head=<seq>:<hex64>|none`(check·apply), apply는 `erased=<n>`도.
- **삭제 효과의 내구 위치:** `deletion_head`는 삭제 효과를 담은 가장 새 segment의 `RecordHead`이며 `--expected-head`에 그대로 넣으면 그 효과까지 든 기록만 통과한다. 삭제별 위치(`DeletionPosition`: cause, 자료, 토픽, segment sequence·digest)와 원장 반영 위치(`Reflected`와 자료 stream version)를 application API로 낸다.
- 기존 canonical 체인·ledger codec·recovery codec(tag 1–10)·golden은 바꾸지 않는다. 기존 13.18 시나리오와 효과 수 단언은 그대로 둔다.

**Never:** 삭제 권한·역할 확장(8.1), 새 ledger 이벤트·필드·tag·golden, 복구 기록에 본문·제목·digest 추가, `ScopeReduced` 처리 변경, 복구 기록을 DB commit과 같은 트랜잭션으로 묶기, 삭제 완료·"삭제됨" 표시나 판정(8.8·8.9), 스케줄러·daemon·제품 호출자 추가, `pilot-backup.sh`의 게이트 순서·종료 코드 표 변경, 요청 효과 없이 본문을 지우는 경로, 실삭제 완료를 외부 서명 checkpoint 검증(8.10)과 섞는 것.

## I/O & Edge-Case Matrix

| 상태 | 동작 | 기대 결과 |
|---|---|---|
| 삭제 전 백업(자료 D·무관 자료 U) + 삭제 효과가 든 온전한 기록 | `replay` → `erase_restored` | D에 새 `MaterialDeletionRequested`(원인=기록의 cause), 두 번째 실행은 0건 적용. D의 제목·본문 저장 텍스트는 없고 삭제 기록이 있으며 U는 읽히고 텍스트가 남는다. `confirm_deletions`는 D를 `Replayed`로 보고 |
| 백업이 이미 그 요청을 가진 경우(원래 cause가 원장에) | `replay` | skipped, 새 이벤트 0, 삭제 확인은 `Original` |
| 효과의 자료가 백업에 아직 없다 | `replay` | noop, 아무것도 만들지 않는다, `TargetAbsent`로 삭제 확인에서 제외 |
| 같은 자료에 다른 cause의 요청이 이미 있다 | `replay` | noop(제한이 이미 있다), `ByOtherRequest` |
| 파일 자료(개정 두 번의 blob) | `erase_restored` | 두 blob 모두 사라지고 무관 자료의 blob은 그대로. blob 저장소가 없거나 삭제·보관 확인이 실패하면 `Unconfirmed`이고 `count_unerased`>0 |
| commit 직후 내보내기 중단(삭제 segment가 빠진 복사본) / 기록 누락(중간 segment) / 손상(digest) / 낡은 cutoff(더 오래된 export) | gate(`deletion_head`를 expected head로) | 각각 Stale(14) / Discontinuous(13) / Corrupt(12) / Stale(14)이고 재생·열기 전에 멈춘다 |
| 효과는 기록에 있는데 DB commit이 없었던 고아 요청(실패한 요청) | `replay` | 자료가 있으면 같은 종류 요청이 적용된다(과잉 제한 방향, 8.1 설계 노트). 잔여 위험으로 문서화 |
| 삭제 효과와 철회·구성원 제거가 섞인 기록 | `replay` | 효과마다 독립 판단, 순서는 기록 순서, 같은 결과 |
| 삭제 확인 중 한 저장소 오류 | `erase_restored` / `recovery-apply` | `Unconfirmed`, apply는 17, 재시도는 같은 최종 상태 |

</intent-contract>

## Code Map

기준은 baseline `ad8e882`.

- `crates/application/src/recovery_replay.rs` -- (a) `plan`의 `MaterialDeletionRequested` 팔을 위 Always대로 바꾼다(`has_cause`+요청 종류 일치→Skipped, `already_replayed`→Skipped, 자료가 그 토픽에 없음→Noop, `state.deletion_requested.is_some()`→Noop, 그 밖에는 `source::decide_request_deletion`(`RequestMaterialDeletion { material_id, topic_id, requested_by: actor }`)로 `Planned { target: Stream{material_id, version: events.len()}, event: DomainEvent::MaterialDeletionRequested(..), writes_reason: false }`). (b) `prove_deletions`와 두 호출(`replay`, `count_pending`)을 지운다(이제 불필요). (c) 모듈 문서의 "A `MaterialDeletionRequested` effect is applied by no replay" 문단을 새 동작으로 고친다. (d) `VerifiedRecord::deletion_positions()`, `deletion_head()`, `struct DeletionPosition { cause_event_id, material_id, topic_id, sequence, segment_digest }`와 `fn head(&self) -> RecordHead`. (e) `enum Reflected { Original, Replayed, ByOtherRequest, TargetAbsent, Missing }`, `struct DeletionConfirmation { cause_event_id, material_id, topic_id, request_event_id: Option<Uuid>, stream_version: Option<u64>, reflected }`, `pub async fn confirm_deletions(ports: ReplayPorts<'_>, effects: &[RecoveryEffect]) -> Result<Vec<DeletionConfirmation>, ReplayError>`(자료 stream을 읽어 `Missing` 포함 판정, 쓰지 않는다). `Reflected::is_durable()`는 `Missing`만 false. 기존 `replay` 보고(`ReplayReport`)는 그대로.
- `crates/application/src/recovery_erasure.rs`(새, `lib.rs`에 `recovery_replay` 옆에 `pub mod`) -- `struct RestoredErasurePorts<'a> { replay: ReplayPorts<'a>(`confirm_deletions`용), workbench: &dyn WorkbenchReadPort, sessions: &dyn AiSessionReadPort, text: &dyn ContentEraserPort, blobs: Option<&dyn BlobEraserPort> }`를 받는 `erase_restored(ports, effects) -> Result<Vec<RestoredErasure>, ReplayError>`: `confirm_deletions`로 반영된 요청(`Missing`·`TargetAbsent` 제외 — `Missing`이면 `ReplayError::Inconsistent`)의 요청 이벤트 id로 `RemovalTargets::trace`(토픽 snapshot은 `workbench_snapshot(topic_id)`)한 뒤 `erase_requested`, blob 대상이 있으면 `erase_blobs`(blob 저장소가 `None`이면 그 blob들은 `Unconfirmed`로 센다). `RestoredErasure { cause_event_id, request_event_id, material_id, texts_removed, blobs_removed, trace: TraceStatus }`와 `confirmed()`. `count_unerased(ports, effects) -> Result<usize, ReplayError>`: 같은 대상에 대해 읽기만으로(본문 `get`=None이고 `erased()`가 모든 참조를 포함, blob `get`=`Missing`이고 blob 저장소가 있어 `confirm_unretained` 성공) 확인되지 않은 요청 수. 새 저장소 입출력은 만들지 않고 8.5·8.6의 서비스와 `RemovalTargets`를 재사용한다(건드리지 않는다).
- `crates/adapters/src/blob_backend.rs` -- `blob_eraser_from_env() -> Result<Arc<dyn BlobEraserPort>, String>`: `blob_store_from_env`와 같은 선택(local/s3)이되 `BlobEraserPort`를 낸다. `blob_store_from_env`는 그대로.
- `crates/cli/src/main.rs` -- `Backend`에 `eraser: Arc<dyn ContentEraserPort>`를 더한다(PG: `store`, Turso: `Arc::new(commit.clone())`; 둘 다 이미 `ContentEraserPort` 구현). 다른 호출자는 영향 없음.
- `crates/cli/src/recovery.rs` -- `apply`: 재생 → (기록에 삭제 효과가 있으면) blob 저장소를 `blob_eraser_from_env`로 시도(실패하면 `None`) → `erase_restored` → 확인 안 된 요청이 있으면 17 `replay-failed`(상세: 요청 수만, 저장소 메시지·키 없음) → 기존 재계산. ok 줄에 `deletions= erased= deletion_head=`. `pending_of`는 `count_pending + count_unerased`. `check` ok 줄에 `deletions= deletion_head=`. 사용 안 된 import 정리.
- `crates/application/src/testkit/recovery_replay_scenario.rs` -- 기존 `recovery_replay_scenario`는 그대로 두고 같은 `Script`·`Replayer`·`full_run` 패턴으로 `recovery_deletion_scenario(fresh)`를 더한다. `fresh`는 `(PersistencePorts, Arc<dyn ContentEraserPort>)`를 낸다. 이력: stage A(자료 `SHARED_MATERIAL`, `WITHDRAWN_MATERIAL`) = 백업, 이후 `RecordingCommitPort`로 감싼 진짜 `RequestMaterialDeletion` 명령(OWNER, 자료 `WITHDRAWN_MATERIAL`)을 보낸다. 옛 백업에 기록을 재생해 위 매트릭스(Replayed, 멱등, D 텍스트 사라짐, U 읽힘·텍스트 보존, 기록 불변, `count_unerased`=0)를 단언한다.
- `crates/application/tests/recovery_deletion.rs`(새) -- 메모리: 위 시나리오 실행, 파일 자료 두 개정+blob(`deletion_blobs.rs`의 `World`·`Faulty` 패턴을 복사, 파일 자료는 개정마다 다른 key), blob 저장소 없음/삭제 실패/보관 확인 실패, 이미 요청 있음(Original)/자료 없음/다른 요청, 섞인 기록, `deletion_head`를 expected head로 한 gate의 네 실패 종류(삭제 segment가 빠진 export=14, 중간 segment 누락=13, digest 손상=12, 낡은 export=14)와 온전한 기록 통과, 고아 요청의 적용, `confirm_deletions` 위치 값.
- `crates/application/src/testkit/conformance/persistence/material_deletion.rs`(795–820행 부근) -- "unproven_fails/mixed_preflight" 단언은 새 동작으로 바꾼다: 고아 효과(원장에 요청이 있는 자료의 다른 cause)는 이제 noop이며 `ReplayError::Unsupported`가 아니다. 효과가 섞여도 쓰기 전 preflight는 없으므로 그 줄의 transcript도 새 의미(`orphan_noop`)로 고친다. 이 transcript 문자열은 세 backend가 같아야 하므로 그대로 공유 코드 한 곳에서만 바꾼다.
- `crates/adapters/tests/turso_recovery_replay.rs`, `crates/adapters/tests/pg_recovery_replay.rs` -- 새 시나리오를 각 backend에서 실행하는 테스트를 더한다(`recovery_deletion_scenario`, eraser는 `TursoCommit`/`PgTopicStore`). `crates/application/tests/recovery_replay.rs`에는 메모리 backend 실행 한 건.
- `docs/pilot-operations.md` -- Restore with replay 절에 삭제 효과의 재생·삭제 재확인, ok 줄의 새 필드, `deletion_head`를 expected head로 쓰는 법과 한계(고아 요청 과잉 제한·삭제 효과는 기록이 가진 만큼만)를 더한다. `scripts/`는 바꾸지 않는다(필드 추가는 기존 파서와 호환).
- `_bmad-output/initiative-ideapot-shared-context/deferred-work.md` -- 8.7 절: 8.5·8.6·8.1이 8.7에 넘긴 항목(복구 뒤 재확인, `erase_blobs` 재실행, `--require-applied` fail-closed)의 해소를 적고 남는 것(8.8·8.9)과 위험(고아 요청 삭제, 자동 질문·단계 출력 fixture 부재, `confirm_unretained` bucket 수준)을 적는다.
- 건드리지 않는다: `domain/src/recovery.rs`(codec·tag), `ledger_codec`·`event_wire`, `RemovalTargets` 판정, `content_erasure.rs`·`blob_erasure.rs`, `inspect_bucket`, `material_deletion.rs`(요청 서비스), `scripts/*`.

## Tasks & Acceptance

**구현 에이전트는 파일을 편집만 한다(CONVENTIONS `Delegated edits`): cargo·컴파일러·포매터·테스트를 실행하지 않는다.**

1. [x] **재생이 삭제를 적용한다 + 위치.** `recovery_replay.rs` (a)–(e). **Gate:** application 컴파일.
2. [x] **복구 뒤 삭제 재확인.** `recovery_erasure.rs`, `lib.rs`. **Gate:** application 컴파일.
3. [x] **CLI와 blob eraser 선택.** `blob_backend.rs`, `cli/src/main.rs`, `cli/src/recovery.rs`. **Gate:** cli 컴파일(pg, turso, s3 feature), clippy.
4. [x] **시나리오·테스트·기존 단언 갱신.** 위 Code Map의 testkit·tests·conformance·backend 테스트. **Gate:** 메모리·Turso·PG에서 같은 transcript로 통과, 이전 동작으로 되돌리면 실패.
5. [x] **기록.** `docs/pilot-operations.md`, `deferred-work.md`.

**Acceptance Criteria:**

- **AC1 (재적용): Given** 삭제 전 백업(D·U)과 D의 삭제 효과가 든 온전한 기록. **When** `replay`와 `erase_restored`를 실행한다. **Then** D에 같은 종류의 요청 이벤트가 새로 쓰이고(요청자·cause 보존), D의 저장 텍스트는 없고 U는 읽히며 텍스트가 남고, 두 번째 실행은 0건을 적용하고 기록은 바뀌지 않는다.
- **AC2 (첨부): Given** 파일 자료 D의 개정 두 번과 무관 자료 U의 첨부. **When** 복구본에서 `erase_restored`를 실행한다. **Then** D의 모든 key가 `Missing`이고 U의 바이트는 남으며, blob 저장소 없음·삭제 실패·보관 확인 실패는 `Unconfirmed`로 남고 `recovery-apply`는 17, `recovery-check --require-applied`는 16이다.
- **AC3 (읽기 차단): Given** commit 직후 내보내기 중단(삭제 segment가 빠짐)·기록 누락·손상·낡은 cutoff. **When** `deletion_head`를 expected head로 gate를 통과시킨다. **Then** 각각 14·13·12·14로 거절되고 재생·삭제 재확인이 시작되지 않으며, 온전한 기록만 통과한다.
- **AC4 (내구 위치): Given** 삭제 효과가 든 기록과 재생된 복구본. **When** `deletion_positions`·`confirm_deletions`를 읽는다. **Then** 삭제마다 기록의 segment(sequence·digest)와 원장 반영(`Original`/`Replayed`/`ByOtherRequest`/`TargetAbsent`, 자료 stream version)이 사실대로 나오고 미반영은 `Missing`이며 CLI ok 줄이 같은 head를 낸다.
- **AC5 (세 backend): Given** 같은 시나리오. **When** 메모리·Turso·PostgreSQL에서 실행한다. **Then** 재생 보고·삭제 확인·텍스트 보존 transcript가 같다.

## Implementation Notes

- Batch 1: the deletion arm of `plan` in `recovery_replay.rs` folds the material stream once (`MaterialLedger`): `Original`/`Replayed` (an earlier replay) skip, `TargetAbsent`/`ByOtherRequest` are noops, `Missing` appends a new `MaterialDeletionRequested` for the recorded person (system header actor, cause as causation and correlation). `prove_deletions` and its two calls are gone; `ReplayError::Unsupported` now means only the reserved `ScopeReduced`. `VerifiedRecord::deletion_positions()`/`deletion_head()` and `confirm_deletions` (`Reflected::{Original, Replayed, ByOtherRequest, TargetAbsent, Missing}`, with the material stream version after the request) are read only.
- Batch 2: `recovery_erasure.rs` carries out each restored request again through `RemovalTargets::trace`, `erase_requested` and `erase_blobs` (`erase_restored`), counts unconfirmed requests by reading only (`count_unerased`, `pending_total`), and `restore_apply` is the one entry the CLI calls (replay, removal, recount; any unconfirmed or pending state is a `ReplayError`, exit 17). Review moved these rules out of the CLI so tests can fail them.
- Batch 3: `blob_eraser_from_env` is the single local/s3 selection (`blob_store_from_env` upcasts it); `Backend.eraser` in the CLI; `recovery-apply` and `recovery-check` print `deletions=`, `deletion_head=` (and `erased=`); a fixed hint is appended when the blob store was needed and could not be opened. No new exit code or class.
- Batch 4: `recovery_deletion_scenario` (shared `Script`/`Replayer` fixtures of 13.18: real `RequestMaterialDeletion` through a recording commit, restored backup, replay, removal pass, read path through `TopicWorkbenchService`) runs on memory, Turso and live PostgreSQL; `tests/recovery_deletion.rs` covers files with two revisions, no/failing blob stores, failing text store, Original/ByOtherRequest/TargetAbsent, mixed and orphan records, the four gate failures with `deletion_head` as the cutoff, and positions. The shared `material_deletion` conformance no longer expects an unproven request to fail the replay (an orphan with the material already requested is a noop; transcript line `orphan_noop target_absent_noop writes=0`).
- The implementation and the review patches ran in child `omp -p` processes with edit-only tools; the main session ran every compiler, formatter and test. Mutations checked after the last edit: dropping the unconfirmed-removal refusal fails 5 of 17 tests in `recovery_deletion`; making the deletion replay a noop fails 12 of the `recovery_deletion` and `recovery_replay` tests; both restored.
- Out of this ticket's acceptance criteria, recorded for the next tickets: erased automatic-question and automatic-step outputs (8.5 follow-up) still have no fixture (the restore scenario traces them through the same `RemovalTargets` but exercises no AI output), and `confirm_unretained` still reads bucket-level settings only (8.6 follow-up); a per-object retention or legal hold on a store without object lock is not detected on restore either.

## Plan Change Log

## Review Triage Log

### 2026-12-17 — Review pass
- verdicts: 27 findings — high 0, medium 1, low 20, false 6, maybe-false 0 (intent-alignment lens: descriptive, not counted; its divergences are in the last row)
- findings:
  - `[low]` `[reject]` Orphaned requests (effect recorded, commit failed) are applied and their text erased irreversibly on restore (blind) — the epic's recovery Decision makes the record the durable request and 8.1 accepted the over-restricting direction; the case needs a failed commit after a confirmed append and a restore before the requester retries (same cause); a confirmation flag would add a state the record cannot carry. Documented in the plan's Design Notes, `docs/pilot-operations.md` and `deferred-work.md`.
  - `[low]` `[reject]` A person re-asking after a restore gets a retryable `Unavailable` because the replayed request has the system as header actor, so `first_receipt` finds no receipt (blind) — the button is not offered once a request is pending (`can_request_deletion`), only a direct command reaches it, and the fix changes the request service outside this ticket; recorded in `deferred-work.md`.
  - `[low]` `[patch]` `recovery-check --with-db` raises `pending` with no reason when the blob store cannot be opened (blind) — a fixed hint (no error text, key, path or endpoint) is appended to the exit-17 and exit-16 messages when the blob store was needed and did not open.
  - `[low]` `[patch]` `recovery-check` may no longer be a pure database read (blind, edge) — the local store's `from_env` does no I/O and the S3 open only reads the bucket's retention settings; the operations doc now says so.
  - `[false]` `[reject]` `need(actor)` runs before the Skipped/Noop decision (blind, edge) — the codec shape for this kind requires an actor and decoding rejects any other shape, so a decoded effect always has one; the hand-built case is pinned by `an_effect_without_an_actor_is_inconsistent_not_ignored`.
  - `[false]` `[reject]` `MaterialLedger::fold` keeps only the first request of a stream (blind) — `decide_request_deletion` refuses a second one (`DeletionAlreadyRequested`), so a stream holds at most one.
  - `[low]` `[patch]` `deletion_positions()` drops effects without ids while `deletion_head()` selects by kind (blind, edge) — `deletion_head()` is now defined from `deletion_positions()`.
  - `[low]` `[reject]` `requests()` handles several effects of one material once and keeps the first cause (blind) — a retried request keeps its cause and `erased=` counts requests, which the module docs say; no information is lost from the removal.
  - `[low]` `[patch]` `blob_eraser_from_env` copies the backend selection (blind) — `blob_store_from_env` now calls it and upcasts.
  - `[low]` `[patch]` The exit-17 message loses the cause (blind, edge) — covered by the blob-store hint above; a per-cause enum in `RestoredErasure` was rejected as more surface for the same operator action (see the two rows below for the rest).
  - `[low]` `[patch]` The shared scenario's `is_err()` is weak (blind) — now `Err(ReplayError::Inconsistent(_))`; its text-only blobs (`blobs: None`) are rejected: blob stores are independent of the database backend and `recovery_deletion.rs` covers files, failures and retries on memory.
  - `[low]` `[patch]` `deferred-work.md` says nothing was compiled or tested (blind, gap) — the sentence now states that the orchestrator ran the application, Turso, PostgreSQL and CLI tests.
  - `[false]` `[reject]` The plan record is unfinished and boxes unchecked (blind) — the record is written at finalization; boxes are ticked and the sections filled in this pass.
  - `[low]` `[patch]` No operator guidance after exit 17 or for keeping `deletion_head` (blind) — added to `docs/pilot-operations.md`.
  - `[low]` `[reject]` A file uploaded after the backup is `TargetAbsent`, so its bucket object survives (blind) — a restore brings the bucket back from the backup set, which does not hold objects written later; recorded as a limit in `deferred-work.md`.
  - `[false]` `[reject]` `decide_request_deletion` errors can abort mid-record (edge) — its only errors, `NotRegistered` and `DeletionAlreadyRequested`, are decided earlier by `Reflected::TargetAbsent` and `ByOtherRequest`, so the `Missing` path cannot reach them.
  - `[low]` `[reject]` `count_pending` counts two effects of one material twice before the replay (edge) — informational before the replay and 0 after either way; `--require-applied` fails on both.
  - `[low]` `[patch]` Failing and missing blob stores are indistinguishable (edge) — same hint as above.
  - `[low]` `[reject]` A `Missing` request aborts `erase_restored` before other requests are erased (edge) — after a replay it means the ledger and the replay disagree, which must stop the restore; a retry resumes.
  - `[low]` `[reject]` `RestoredErasure` should carry the failure class (edge) — see the cause row above.
  - `[low]` `[reject]` The removed preflight no longer makes a mixed record fail before any write (edge, deletion check) — intentional: the deletion arm has no failing case left to preflight (`ScopeReduced` is still rejected first).
  - `[false]` `[reject]` The replay judges state and can abort on an ineligible material (edge, claim) — the only judgments left are the noop and skip cases above; the claim "never grants" holds.
  - `[medium]` `[patch]` The CLI-level rules (exit 17 when removal is unconfirmed, `pending` including unerased requests, the blob-store-not-opened case) are untested (gap) — moved into `restore_apply` and `pending_total` in the application crate and covered by six tests (no blob store, failing delete, unreadable retention, failing text store, recount-only failure, record without deletions); mutations of the refusal and the recount fail them.
  - `[low]` `[patch]` The new tests and the `orphan_noop` transcript were unobserved (gap, other) — run on memory, Turso and live PostgreSQL after the patches (commands in the Auto Run Result).
  - `[low]` `[reject]` The PG scenario is `#[ignore]` (gap, other) — the same attribute as the 13.18 PG scenario; both PG scenarios and the PG `material_deletion` conformance were run with `--include-ignored` against PostgreSQL 18.6.
- Intent-alignment lens: descriptive. It named that the checks sit at the application and port surface (real `recovery-export`/`import`, a real crash between commit and export, `pilot-backup.sh` are not driven), that blob removal is memory-only and the Turso/PG scenarios are text-only, that the read-service surface was asserted only at storage level (patched: `material_readable` before and after the replay and the removal pass), that the CLI wiring had no test (patched as above), that "missing record" is covered as a missing segment and not as an effect that was never written (the record is written before the commit, so a commit with no effect cannot occur; direct SQL is outside the record), and that the durable position is the verified record's own position, not an external anchor (8.10 is a separate ticket). None contradicts the ticket's verify line at its application surface; the process-level restore script (`verify-pilot-backup.sh`) was not extended or run.

## Auto Run Result

**Done.**
- **Scope:** a backup taken before a deletion request, restored and replayed against the recovery record, now gets the request back in its ledger and has the stored text and file bytes removed and confirmed again before the restore may be opened; the record's position of every deletion effect and its reflection in the restored ledger are reported.
- **Mechanism:** the replay appends a new `MaterialDeletionRequested` for the recorded person (cause kept as causation) through the undecorated port, or skips (cause already in the ledger or an earlier replay) or does nothing (material absent, another request already restricts it); `restore_apply` then runs `erase_requested` and `erase_blobs` for each restored request, requires every one confirmed and recounts (`pending` = replay-pending + unerased), exit 17 otherwise; `recovery-check --with-db --require-applied` exits 16 while any request is unconfirmed; `deletion_head` (the head of the newest segment holding a deletion effect) given to `--expected-head` makes a record that lacks the effect fail as stale (14), a missing middle segment as discontinuous (13), a flipped digest as corrupt (12). No new exit code, tag, event or golden.
- **Files changed:** application `recovery_replay.rs`, `recovery_erasure.rs` (new), `lib.rs`, `testkit/recovery_replay_scenario.rs`, `testkit/conformance/persistence/material_deletion.rs`, tests `recovery_deletion.rs` (new), `recovery_replay.rs`; adapters `blob_backend.rs`, tests `turso_recovery_replay.rs`, `pg_recovery_replay.rs`; cli `main.rs`, `recovery.rs`; `docs/pilot-operations.md`; `deferred-work.md`; this plan.
- **Review breakdown:** patches 12 rows (1 medium, 11 low; none high), deferred 0, rejected 15 rows (6 false, 9 low) with reasons in the log.
- **Follow-up review recommended:** false. Only one medium was patched (the CLI-level rules had no test; now `restore_apply`/`pending_total` in the application crate with six tests and checked mutations).
- **Verification (after the last edit, `RUST_LOG=warn`, logs under `/tmp/b87`):** `cargo fmt --all` then `cargo clippy -p ideapot-application -p ideapot-adapters -p ideapot-domain -p ideapot-wire -p ideapot-web -p ideapot-server -p ideapot-cli --features ideapot-adapters/pg,ideapot-adapters/turso,ideapot-adapters/s3,ideapot-adapters/local_fs,ideapot-web/server,ideapot-server/server --all-targets -- -D warnings` exit 0; `cargo test -p ideapot-application --test recovery_deletion --test recovery_replay --test material_deletion --test deletion_blobs --test deletion_dependents --test persistence_conformance` exit 0 (every target passed, no failures); `cargo test -p ideapot-adapters --features turso --test turso_recovery_replay` exit 0 (2 passed) and, before the patches, `--test turso_persistence_conformance` exit 0 (14 passed); `cargo test -p ideapot-adapters --features pg --test pg_recovery_replay -- --include-ignored` exit 0 (2 passed, PostgreSQL 18.6 container) and `--test pg_persistence_conformance -- --include-ignored material_deletion` exit 0 (1 passed); `cargo test -p ideapot-domain --test recovery_golden` and `cargo test -p ideapot-cli` exit 0; `cargo fmt --all -- --check` exit 0; `tickets.py status epic-audit-and-deletion` problems empty; `cargo xtask verify` exit 0 (ALL GUARDS PASSED, 125 s, log `/tmp/b87/verify.log`).
- **Residual risks:** a request whose commit failed after its effect was recorded is applied and its text erased on a restore (the record is the durable request); a re-request of a replayed request after a restore answers a retryable `Unavailable`; files uploaded after the backup are not in the restored ledger and are not removed; `confirm_unretained` still reads bucket-level settings only; erased automatic-question and step outputs still have no fixture; the process-level restore scripts (`pilot-backup.sh`, `verify-pilot-backup.sh`) were not extended or run, so the CLI ok-line fields and a real export/import around a deletion are covered only through the application tests; the review lenses and the implementation ran as `omp -p` children.

## Design Notes

**복구본 열기의 순서:** gate(연속성·cutoff) → replay(제한을 원장에 다시 씀) → erase_restored(본문·첨부 실제 제거, 읽기로 확인) → check(`pending=0`). 앞 단계가 실패하면 뒤 단계로 가지 않고 복구 marker가 남는다. 재생만으로도 읽기는 막히지만(요청 이벤트가 정본) 8.5·8.6의 지움은 DB·bucket과 함께 되돌려지므로 복구본에서 다시 확인해야 완료다.

**고아 요청:** 기록은 commit 전에 써지므로 commit이 실패한 요청의 효과가 기록에만 있을 수 있다. 8.1은 이를 "과잉 제한 방향"으로 받아들였다. 이제 복구 때 그 요청이 적용되고 본문도 지워진다. 복구는 삭제 요청의 의도가 기록에 확정됐다는 사실만 보고 권한을 다시 판정하지 않는다. 요청자는 실패 응답을 받았으므로 재시도하는 것이 정상 경로이며, 재시도는 같은 cause를 쓴다.
 
## Verification

A8에 따라 원래 종료 코드·run-owned 로그(`/tmp/b87`)를 남긴다. `RUST_LOG=warn`.

- `cargo test -p ideapot-application --test recovery_deletion --test recovery_replay --test material_deletion --test deletion_blobs`; `cargo test -p ideapot-domain --test recovery_golden`.
- `cargo test -p ideapot-adapters --features turso --test turso_recovery_replay --test turso_persistence_conformance`; PG: `cargo test -p ideapot-adapters --features pg --test pg_recovery_replay --test pg_persistence_conformance material_deletion`.
- `cargo test -p ideapot-cli`; `cargo fmt --all -- --check`; clippy(`-D warnings`, 전 feature); 끝으로 `cargo xtask verify`.
