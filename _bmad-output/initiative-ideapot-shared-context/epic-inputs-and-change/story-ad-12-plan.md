---
title: '첨부 업로드 예약과 수명주기(AD-12)'
type: 'feature'
ticket: '3'
created: '2026-10-28'
status: 'built'
baseline_revision: '86483fcda30a0a822ccb6c1134b39da2f0939756'
route: 'full'
route_source: 'auto'
risk: 'high'
review: 'quick'
review_source: 'pinned'
lenses_ran: ['quick']
review_loop_iteration: 0
followup_review_recommended: false
context:
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-inputs-and-change/epic-inputs-and-change.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-inputs-and-change/story-pdf-tracer-blobstoreport-s-05-plan.md'
warnings: ['oversized']
deferred: []
---

<intent-contract>

## Intent

**Problem:** 3.2 업로드는 예약 없이 `BlobStorePort::put`만 한다. 그래서 등록되지 않은 원본(재시도·포기·충돌)이 영구히 남는다. commit과 정리 사이의 경합 규칙도 없다. AD-12는 단일 예약 수명주기와 daemon 정리를 요구한다.

**Approach:**

- 업로드 전에 `ContentStorePort`에 만료가 있는 예약을 남긴다. 예약에는 principal·topic이 묶인다.
- 최종 commit은 같은 transaction에서 유효한 예약을 committed로 바꾼다. 만료·회수 중·없음·불일치 예약은 `Conflict`다.
- daemon은 만료된 미참조 예약을 먼저 transaction으로 reclaiming 표시하고, 그 뒤 blob을 지우고, reclaimed로 마감한다.
- 예약 table을 PG·Turso migration으로 추가한다.
- 첨부 수명 suite를 세 영속 backend와 메모리·로컬 파일 blob 구현에서 같은 transcript로 통과시킨다. 엔트리 4가 이 suite를 S3에서 재사용한다.

## Boundaries & Constraints

**Always:**

- 상태는 reserved → committed 또는 reserved → reclaiming → reclaimed다. committed·reclaimed 행은 남긴다(감사와 재실행 판단에 쓴다).
- committed이거나 아직 만료되지 않은 reserved 예약의 blob은 절대 지우지 않는다.
- 정리 claim은 조건부 갱신(`state='reserved' AND expires_at <= now`)으로 한다. 같은 행에 대한 commit 전환(`state='reserved' AND expires_at > now`, principal·topic 일치)과 상호 배제된다.
- blob 삭제는 reclaiming이 durable해진 뒤에만 한다. 삭제는 idempotent하며, 중단되면 reclaiming 행부터 다시 한다.
- 시간은 `ClockPort`에서 오며 commit은 batch에 담긴 시각으로 만료를 판정한다.
- TTL과 정리 주기는 versioned config(`config/attachment-lifecycle.json`, version 1)에 둔다.
- AD-2에 따라 첨부 등록의 idempotency digest는 blob key를 빼고 파일 digest·크기를 넣는다. 같은 파일을 다른 key로 재시도하면 원래 결과와 `BlobRef`를 재생하고, 남은 blob은 정리 대상이 된다.
- 첨부 바이트 저장은 server route와 CLI가 공유하는 하나의 application 경로(예약 → put)를 통해서만 한다.
- 장애 주입 hook은 test harness에만 두고 production 코드에는 넣지 않는다.

**Never:**

- S3/RustFS adapter와 bucket 설정 검사는 넣지 않는다(엔트리 4).
- content-hash 중복 제거를 하지 않는다.
- 예약 없이 남은 3.2 시절 blob을 열거·삭제하지 않는다. blob port에 list가 없고 dev 데이터뿐이다.
- 원문 삭제 완료 판정(AD-4, epic 8)은 하지 않는다.
- presigned URL을 쓰지 않는다.

## I/O & Edge-Case Matrix

| Scenario | Input / State | Expected Output / Behavior | Error Handling |
|----------|--------------|---------------------------|----------------|
| 정상 등록 | 유효 예약 + put된 blob + 만료 전 commit | 자료 등록, 예약 committed, 정리가 건드리지 않음 | 오류 없음 |
| 만료 예약 commit | 만료 후 commit | 등록 실패, 부분 기록 없음 | `Conflict`, 새 업로드 필요 |
| 회수 중 예약 commit | 정리가 claim한 뒤 commit | 등록 실패 | `Conflict` |
| 예약 없음·불일치 | 예약 없는 key, 또는 다른 principal·topic의 예약 | 등록 실패 | `Conflict` |
| commit·정리 경합 | 만료 경계에서 commit과 claim 동시 | 정확히 하나만 성공. commit이 이기면 blob 유지, 정리가 이기면 commit `Conflict` 뒤 blob 삭제 | 둘 다 성공하지 않음 |
| 같은 파일 다른 key 재시도 | 같은 command·파일, 새 업로드 key | 원래 receipt와 `BlobRef` 재생, 새 예약은 미사용 상태로 만료돼 정리 | 오류 없음 |
| 예약 후 crash | put 전 중단 | 만료 뒤 정리가 없는 blob 삭제를 성공으로 보고 reclaimed | 오류 없음 |
| claim 후 crash | reclaiming, 삭제 전 중단 | 다음 정리가 삭제 후 reclaimed | 오류 없음 |
| 삭제 후 crash | 삭제됐으나 reclaimed 전 | 다음 정리가 idempotent 삭제 후 reclaimed | 오류 없음 |
| commit 단계 장애 | 각 `CommitStage`에서 실패 | 예약은 reserved 유지, 부분 commit 없음, 재시도 성공 | `Unavailable` |
| 만료 전 미사용 | 만료 전 정리 실행 | 아무것도 삭제하지 않음 | 오류 없음 |

</intent-contract>

## Code Map

- **port**
  - `crates/application/src/ports/persistence.rs:10-15,41-46,78-88,119-125`
    - `PortError`(`Conflict|NotFound|Unavailable|Denied`), `AttachmentWrite`, `CommitBatch.attachment_writes`, `ContentStorePort{get,attachment}`
    - re-export 위치: `ports/mod.rs:50-54`, `lib.rs:114-118`
  - `ContentStorePort` 구현자: `crates/application/tests/agreement.rs:620`의 `ContentSpy`도 있다.
- **메모리 fake** — `crates/application/src/testkit/commit_memory.rs`
  - 상태 `attachments`(:29), 중복 검사(:200-207, :236-240), 쓰기(:293-297), 전체 `parking_lot::Mutex`(:173)
  - fault·hold hook: `fail_next_commit_at`, `hold_next_commit_at`
- **PG** — `crates/adapters/src/pg/topic_store.rs`
  - commit은 :~150에서 READ COMMITTED와 `pg_advisory_xact_lock(PG_ADVISORY_LEDGER_NS, PG_ADVISORY_LEDGER_BARRIER)`로 시작한다.
  - 첨부 insert :284-302, `content_insert_error`(23505 → Conflict, :1359), `attachment()` :405, helper :~1317
  - migration은 `migrations/0017_attachment_reservation.sql`이다(형식은 0016, `sqlx::migrate!` 자동).
- **Turso**
  - `crates/adapters/src/turso/commit.rs`: commit은 :~232에서 process barrier 다음 `Immediate` transaction으로 진행한다. 기존 첨부 Conflict :397-408, insert :421-437, `attachment()` :517
  - migration은 `migrations-turso/0006_attachment_reservation.sql`이다. `turso/mod.rs:54-68`의 0005 블록 다음, `legacy_upgrade` 전에 연결한다.
  - dev 다중 프로세스: `open_dev_database`, `TursoCommit::new_dev`는 server·CLI·daemon이 같은 lock 디렉터리를 쓴다. `Busy`/`BusySnapshot`은 `Unavailable`로 처리하고 루프가 견딘다.
- **업로드·등록**
  - `crates/server/src/attachments.rs:59-124`: upload에 principal·topic 검사, `clock_port`, `id_port`가 있다. 지금은 `blobs.put`만 한다.
  - `crates/application/src/services/workbench.rs`: `verified_pdf`, RegisterMaterial PDF 분기 :~1200-1260, `handle_workbench`의 `Sha256(serde_json(request))` digest
  - `crates/cli/src/main.rs`: seed와 admin workbench가 PDF 원본을 `put`하는지 확인한다. 하나의 경로로 통일한다.
- **conformance**
  - `crates/application/src/testkit/conformance/persistence.rs`
    - `CommitStage`(:23-29), `PersistenceHarness`(:38-45), `PersistencePorts`(:30-35)
    - `run()`(:164), 첨부 시나리오 :1102-1313
    - transcript 줄은 backend와 무관한 고정 문자열이다.
  - 실행기
    - `crates/application/tests/persistence_conformance.rs`
    - `crates/adapters/tests/pg_persistence_conformance.rs`(trigger fault :262-353, `PgCommitHold` :227-316)
    - `crates/adapters/tests/turso_persistence_conformance.rs`(`FAULT_TRIGGER` :36, trigger :127-181, hold stub :183)
    - `xtask/src/main.rs:63-168` `cmd_conformance`
  - blob suite 형식: `testkit/conformance/blob_store.rs`. 로컬 파일 실행기는 `crates/adapters/tests/local_blob_store.rs`(`local_fs`)다.
- **daemon**
  - `crates/daemon/src/main.rs`는 stub이다. Cargo features는 `llm, acquisition, sandbox`다.
  - `xtask/src/main.rs:616-664` AC4 guard는 daemon의 `pg`를 금지한다.
  - composition 선례: `crates/server/src/main.rs:73-201`(`compose_pg`, `compose_turso`, `LocalBlobStore::from_env`, `SystemClock`, `UuidV7Id`), `crates/cli/src/main.rs:55-115,389`(`Backend::open`)
  - Dockerfile:10은 daemon을 빌드하고 `runtime`이 `/app/daemon`을 복사한다(:34). `test-kit-runtime`은 복사하지 않는다.
- **런타임 문서**
  - `docker-compose.yml`에는 daemon 서비스가 없다. volume은 `blobs`·`blobs-e2e`·`turso-e2e-data`다.
  - `.env.example`
  - `README.md:116-118,316-318,354-356,434-440,491-518`
  - `deferred-work.md:19-20`
- **수정 금지**
  - 기존 migration(PG 0001–0016, Turso 0001–0005)
  - `persistence_conformance`의 기존 transcript 줄
  - auth layer 순서
  - `COMPLETED_THROUGH_EPIC`

## Tasks & Acceptance

**Execution:**
- [x] `config/attachment-lifecycle.json`, `crates/application/src/attachment_lifecycle.rs`, `crates/application/src/lib.rs` -- versioned 수명 config를 만든다. version 1에 `reservation_ttl_seconds`, `cleanup_interval_seconds`, `cleanup_batch_size`를 두고, 기본은 `include_str!`로 저장소 파일을 읽으며, 같은 형식의 파일 경로를 `IDEAPOT_ATTACHMENT_LIFECYCLE_PATH`로 덮어쓸 수 있게 한다(server·CLI·daemon 공통 로더, smoke용 짧은 TTL). 파싱·검증 테스트를 둔다. 수치를 한곳에 둔다.
- [x] `crates/application/src/ports/persistence.rs`, `ports/mod.rs`, `lib.rs`, `crates/application/tests/agreement.rs` -- 예약 계약을 정의한다.
  - `AttachmentReservation{key, principal_id, topic_id, state, expires_at_micros}`, `ReservationState`
  - `ContentStorePort`에 `reserve_attachment`, `claim_expired_reservations(now, limit)`, `finish_reclaim(key)`, `reservation(key)`를 둔다.
  - `CommitBatch`에 예약 판정 시각을 둔다.
  - `ContentSpy`를 갱신한다.
  - 이것이 수명 계약이다.
- [x] `crates/application/src/testkit/commit_memory.rs` -- 메모리에서 예약 상태를 구현한다.
  - commit은 첨부 key마다 예약을 reserved→committed로 바꾸며, 실패하면 Conflict다.
  - claim·finish는 같은 mutex 안에서 처리한다.
  - 장애 시 상태가 그대로 남는다.
- [x] `migrations/0017_attachment_reservation.sql`, `crates/adapters/src/pg/topic_store.rs` -- PG에 예약 table을 만든다.
  - commit 안에서 조건부 UPDATE로 전환하고 영향받은 행이 0이면 Conflict다.
  - claim은 조건부 UPDATE … RETURNING으로 한다. reserve와 finish도 구현한다.
  - commit과 같은 ledger barrier 또는 행 조건으로 경합을 배제한다.
- [x] `migrations-turso/0006_attachment_reservation.sql`, `crates/adapters/src/turso/{mod.rs,commit.rs}` -- Turso에 같은 table을 만들고 `Immediate` transaction에서 같은 의미로 구현한다. Busy는 Unavailable이다.
- [x] `crates/application/src/services/attachments.rs`(신규), `crates/application/src/services/mod.rs`, `crates/application/src/services/workbench.rs` -- 공유 첨부 저장 경로와 commit 연결을 만든다.
  - `store_attachment(content, blobs, ids, clock, principal, topic, bytes)`는 예약한 뒤 put한다.
  - RegisterMaterial은 예약 판정 시각을 batch에 넣는다.
  - 첨부 등록의 idempotency digest는 blob key를 빼고 digest·크기를 쓴다.
  - `reclaim_expired(content, blobs, clock, config)`는 claim → delete → finish 순서다. 삭제가 실패하면 reclaiming으로 남기고 오류를 보고한다.
- [x] `crates/server/src/attachments.rs`, `crates/cli/src/main.rs` -- upload route와 CLI PDF 경로를 `store_attachment`로 바꾼다. 직접 `put`하지 않는다.
- [x] `crates/daemon/Cargo.toml`, `crates/daemon/src/main.rs`, `xtask/src/main.rs`(AC4) -- daemon composition을 만든다.
  - `IDEAPOT_BACKEND`에 따라 PG 또는 Turso dev를 쓰고, 로컬 blob을 붙인다. Turso는 `new_dev`를 쓰며 migrate는 하지 않는다.
  - config 주기마다 `reclaim_expired`를 돌린다. `--once`는 1회 실행하고 결과 요약을 출력한다.
  - AC4는 `llm, acquisition, sandbox` 요구를 유지하고 `pg, turso, local_fs`를 허용하도록 바꾼다(AD-12 daemon 정리).
- [x] `crates/application/src/testkit/conformance/attachment_lifecycle.rs`, `conformance/mod.rs`, `conformance/persistence.rs`, `crates/application/tests/persistence_conformance.rs`, `crates/adapters/tests/{pg_persistence_conformance.rs,turso_persistence_conformance.rs,local_blob_store.rs}` -- 첨부 수명 suite를 만든다.
  - 대상 행: I/O matrix 각 행. 경합은 hold 또는 결정적 순서로, 시계는 testkit 고정 clock으로, 단계별 crash는 harness fault로 다룬다.
  - persistence `run()`에서 메모리 blob으로 호출해 세 backend transcript에 포함한다.
  - 로컬 파일 blob 실행기도 같은 suite를 돌린다.
  - Turso hold stub이 경합 시나리오를 막으면 결정적 interleaving으로 대체한다.
- [x] `docker-compose.yml`, `Dockerfile`, `.env.example`, `README.md`, `_bmad-output/initiative-ideapot-shared-context/deferred-work.md` -- 런타임과 문서를 맞춘다.
  - 기본 프로필에 `daemon` 서비스(app과 같은 env와 `blobs` volume)를 둔다.
  - `test-kit-runtime`이 필요하면 daemon을 복사한다.
  - 수명주기·daemon 문서를 쓴다.
  - deferred 항목을 Resolved로 표시한다.

**Acceptance Criteria:**
- Given 메모리·PG 18.6·Turso 영속 backend와 메모리 blob, when `cargo xtask conformance`를 돌리면, then 첨부 수명 시나리오를 포함한 transcript가 동일하다.
- Given 로컬 파일 blob 구현, when 같은 수명 suite를 돌리면, then 통과한다.
- Given PG compose 프로필에서 업로드만 하고 등록하지 않은 PDF, when TTL이 지난 뒤 `ideapot-daemon --once`를 실행하면, then 그 blob 파일이 사라지고 예약이 reclaimed가 된다. 등록된 PDF의 원본은 계속 열린다.
- Given 기존 PDF·MD e2e, when PG·Turso compose e2e를 돌리면, then 회귀 없이 통과한다.
- Given AC4 guard, when `cargo xtask verify`를 돌리면, then daemon feature 검사가 통과한다.

## Implementation Notes

- 구현은 Opus subagent가 했다. 계획과 다른 점과 결정은 다음과 같다.
  - `store_attachment`가 `&AttachmentLifecycle`을 인자로 받는다(테스트 TTL). `AttachmentReservation`에 `reserved_at_micros`를 더했다.
  - CLI에는 직접 PDF `put` 경로가 없어 바꿀 곳이 없었다. 수명 config는 server·daemon만 읽는다.
  - Dockerfile은 바꾸지 않았다(`runtime`이 이미 daemon을 포함하고 e2e 프로필에는 daemon이 필요 없다).
  - `claim_expired_reservations`는 이미 reclaiming인 행을 먼저 돌려 중단된 정리를 이어 받는다.
  - 메모리 harness를 testkit의 `MemoryPersistenceHarness`로 옮겨 로컬 파일 실행기가 재사용한다.
  - config override 파일 읽기는 application crate 안에서 범위를 좁힌 `#[allow(clippy::disallowed_methods)]`로 한다.
  - production `app` 서비스도 `./config`를 read-only로 mount한다.
- 리뷰 patch 뒤 `handle_workbench`는 `content_store: &dyn ContentStorePort`를 더 받는다. PDF 등록은 commit 전에 예약을 확인한다. 만료·회수 중·없음·다른 principal·topic이면 "The uploaded original expired; upload the file again"을 돌려 web 폼이 업로드를 다시 하게 한다. commit 시점 조건부 UPDATE는 정리와의 경합 guard로 남아 그때만 `Conflict`다.

## Plan Change Log

## Review Triage Log

### 2026-10-28 — Review pass
- verdicts: 3 findings — high 0, medium 1, low 2, false 0, maybe-false 0
- findings:
  - `[medium]` `[patch]` 만료·회수 중·없음·불일치 예약이 commit에서 일반 `Conflict`("Context changed…")가 되어, web 폼이 만료된 `BlobRef`를 계속 재전송하고 daemon이 없는 Turso compose에서는 복구되지 않음 — commit 전에 예약을 확인해 "…upload the file again"으로 돌려 폼이 업로드를 지우게 함, `SERVER_FIELD_ERRORS`에 추가, 테스트 `pdf_registration_with_a_stale_upload_asks_for_a_new_upload`(만료·타인·없음·reclaiming)를 둠. 검증: workspace test 통과.
  - `[low]` `[patch]` README와 `attachment_lifecycle.rs` 문서가 CLI도 수명 config를 읽는다고 함 — server·daemon만 읽는다고 정정.
  - `[low]` `[patch]` README 재시도 문장의 목적어 누락 — "원래 receipt와 `BlobRef`를 재생"으로 정정.

## Design Notes

- **예약 table:** key, principal, topic, state, 만료와 생성 시각, 연결 material을 둔다. committed·reclaimed 행을 남기므로 재실행이 같은 결론을 낸다. 3.2의 `material_attachment`는 그대로 두며, committed 전환과 같은 transaction에서 기록된다.
- **경합:** 두 조건부 UPDATE가 같은 행을 두고 경쟁하므로 둘 중 하나만 1행을 바꾼다. PG는 READ COMMITTED에서도 행 잠금 후 조건을 다시 평가하고, Turso는 `Immediate`로 직렬화된다.
- **orphan:** 이전 blob은 다루지 않는다. 3.2 이전 업로드는 예약이 없어 정리 대상에서 빠진다. blob port에 열거가 없고, 남는 것은 dev volume뿐이다.
- **daemon:** AD-12가 정리 주체를 daemon으로 정한다. AC4의 pg 금지는 초기의 per-binary 최소 이미지 규칙이다. 이 엔트리에서 daemon이 두 backend를 쓰도록 바꾼다.

## Verification

**Commands:** (`set -o pipefail`, run-owned 로그, `RUST_LOG` 해제)
- `cargo fmt --check`; `cargo clippy --workspace --all-targets --features ideapot-adapters/pg -- -D warnings` -- expected: exit 0
- `cargo test --workspace` -- expected: exit 0
- `cargo test -p ideapot-adapters --features local_fs --test local_blob_store` -- expected: exit 0
- `DATABASE_URL=… cargo xtask conformance` -- expected: exit 0, transcript 동일
- `cargo xtask verify` -- expected: exit 0(AC4 포함)
- `DATABASE_URL=… cargo test -p ideapot-adapters --features pg --test pg_workbench --test pg_ledger -- --ignored` -- expected: exit 0
- `docker compose --profile e2e run --rm --build playwright`, `docker compose --profile turso-e2e down -v && docker compose --profile turso-e2e run --rm --build playwright-turso` -- expected: 전체 spec 통과
- 수동 smoke: compose에서 업로드만 한 PDF가 TTL(테스트 config) 뒤 `ideapot-daemon --once`로 삭제되고, 등록된 PDF 원본은 유지됨을 확인한다.
- 라이선스 deny와 NOTICE diff -- expected: exit 0

## Auto Run Result

- **요약:** AD-12 첨부 수명주기를 구현했다.
  - 업로드 전 만료 있는 예약(principal·topic)을 둔다.
  - commit이 같은 transaction에서 예약을 조건부로 committed로 바꾸며, 만료·회수 중·불일치 예약은 commit 전 재업로드 안내로 막고 경합에서 진 commit은 `Conflict`다.
  - daemon 정리는 claim(reclaiming) → blob 삭제 → reclaimed 순서이며 중단돼도 다시 돌리면 끝난다.
  - 메모리·PG(0017)·Turso(0006)에서 같은 의미이며, versioned `config/attachment-lifecycle.json`(TTL 3600s, 주기 300s, batch 100)을 쓴다.
  - daemon을 처음 실제 composition으로 만들었고 AC4 guard는 `pg`·`turso`·`local_fs`를 허용한다.
- **변경 파일:** config·`attachment_lifecycle.rs`, persistence port·memory fake, PG·Turso commit과 migration, `services/attachments.rs`·workbench, server upload route, daemon, xtask AC4, 수명 suite와 세 backend·로컬 파일 실행기, 기존 `CommitBatch`·`ContentStorePort` 호출자, compose·`.env.example`·README·deferred-work.
- **리뷰:** quick lens 3건. patch 3건(medium 1, low 2)이며 deferred·기각은 없다. 이번 패스에서 patch한 항목은 high 0, medium 1, low 2다.
- **follow-up 리뷰 권장:** false. high patch가 없고 medium patch는 1건뿐이다.
- **검증(orchestrator, run-owned 로그 `/tmp/ideapot-33-gates-run2`·`run3`):**
  - fmt 0, clippy 0, workspace test 0(4489s, 공유 build 디렉터리 부하), `local_blob_store` 0
  - PG 18.6 ignored suite 0, `xtask conformance` 0(세 transcript 동일, 수명 9줄 포함), `xtask verify` 0(AC4 포함)
  - wasm build 0. wasm clippy는 baseline부터의 deferred 실패(`live_updates.rs:160`)다.
  - 라이선스 deny와 NOTICE diff 0
  - Turso compose e2e 21 passed
  - PG compose e2e: 첫 실행은 host load average 약 110에서 hydration·가시성 timeout 3건(consensus, topic-workbench, tracer)으로 실패했다. 부하가 내려간 뒤 같은 트리로 다시 실행해 21 passed였다.
- **수동 smoke(orchestrator):** PG 18.6에 실제 `ideapot-cli migrate`와 `ideapot-daemon --once`를 돌렸다.
  - 만료 reserved 1건, 미만료 reserved 1건, committed 1건과 각 blob 파일을 두었다.
  - 1회차: 만료 건만 reclaimed가 되고 파일이 삭제됐다(`reclaimed=1`). 미만료·committed 건은 행과 파일이 그대로였다.
  - 2회차: `reclaimed=0`으로 아무것도 바꾸지 않았다.
  - compose 프로필 smoke(업로드만 한 PDF 삭제, 등록 PDF 원본 200)는 구현 subagent가 리뷰 patch 전에 실행했다. patch는 daemon·정리 경로를 바꾸지 않았다.
- **잔여 위험:**
  - PG compose e2e가 host 부하가 높을 때 hydration timeout으로 흔들릴 수 있다(5s 기본 timeout).
  - Turso compose 프로필에는 daemon이 없어 그 프로필에서는 만료 blob이 정리되지 않는다(e2e volume은 `down -v`로 지운다).
  - 3.2 시절 예약 없는 blob은 정리 대상이 아니다.
