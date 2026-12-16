---
title: '운영자가 DB 밖에 서명된 stream checkpoint를 보관한다'
type: 'feature'
ticket: '2'
created: '2026-12-16'
status: 'done'
baseline_revision: 'adc373608088b8697b52aea9192051d8e292971b'
route: 'full'
route_source: 'pinned'
risk: 'high'
review: 'quick'
review_source: 'pinned'
lenses_ran: ['quick']
review_loop_iteration: 1
followup_review_recommended: false
context:
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-audit-and-deletion/tickets.toml'
  - '{project-root}/CONVENTIONS.md'
  - '{project-root}/docs/pilot-operations.md'
warnings: ['oversized']
deferred: []
---

<intent-contract>

## Intent

**Problem:** 같은 DB 안에만 있는 `event_hash`와 이력은 함께 바뀔 수 있다. 복구용 기록(13.18)은 제한 효과를 재생하는 자료이지, 전체 stream 집합을 증언하는 자료가 아니다.

**Approach:** 2.5의 실제 PG·Turso 원장에서 한 commit 경계까지 존재한 stream마다 마지막 **저장 행** 하나를 읽는다. 운영자가 그 목록을 오프라인에서 서명하고 별도 비공개 GitHub 저장소에 발행한다. 독립된 신뢰 공개키로 원격에서 다시 받은 파일을 확인한 뒤에만 성공을 기록한다(D57, AD-2·4·12).

## Boundaries & Constraints

**Always:** 운영자가 오프라인 개인키와 별도 경로로 배포한 신뢰 공개키 목록을 관리한다. 일 1회, 파일럿 호스트 밖의 별도 GitHub 비공개 저장소, 발행마다 검증, 보존 365일. 키 교체는 운영자가 시작하고 기존 공개키는 마지막 해당 발행의 보존 만료 전에는 제거하지 않는다(2026-12-16 결정과 가정은 Change Log). DB 접근 권한, 서명 권한, GitHub 게시 권한은 서로 대체하지 못한다. 실패 시 성공 출력·기록 없음. 비밀을 인자 값·환경 변수 값·로그·저장소에 넣지 않는다.

**Never:** 본문·본문 digest·payload·metadata·제목·actor·ContentRef를 읽어 checkpoint에 싣거나 새 내용 해시를 만들지 않는다(AD-4/D57/D82). 기존 stream UUID와 체인의 끝 해시는 필수 예외이지 본문 검사용 digest가 아니다. 단, 그 끝 해시는 canonical 이벤트 payload(일부 이벤트는 본문 텍스트나 내용 해시를 인코딩한다)에 대한 약속이므로, 다른 이벤트 필드와 직전 해시를 이미 아는 사람은 후보 본문을 게시된 tail과 대조해 볼 수 있다. 이는 8.2가 없앨 수 없는 잔여 한계이며 저장소를 비공개로 두는 이유 중 하나다. 앱/daemon/Actions에 서명 키를 두지 않는다. 사용자 화면, 온라인 서명 서비스, projection, ledger 이벤트, migration, 복구 gate 변경 없음. 서명과 파일 형식 검증만 8.2다. 8.10의 실제 DB 대조·체인 재계산·첫 변조 위치·서명 이후 구간 진단 UX를 만들지 않는다.

## I/O & Edge-Case Matrix

| 상황 | 입력 | 외부 결과 / 실패 처리 |
|---|---|---|
| 과거 경계 | A1,B1,A2 이후 B2,C1 추가; cutoff=A2 위치 | A2·B1만, 각 행에서 읽은 해시; B2 해시·C 없음 |
| 빈 이력·갭 | cutoff=0 / rollback으로 건너뛴 번호 / 미래 번호 | 0은 빈 집합; 지정한 양수는 실제 경계여야 함. 보간·현재값 대체 없이 거절 |
| 동시 batch | 별도 연결에서 두 stream 변경 중 prepare latest | 원자 commit 전 또는 후의 두 값만; batch 내부 cutoff 거절 |
| 훼손된 행·파일 | 해시 길이·UUID·버전 오류, 중복·역순 stream, 알 수 없는 schema/키, 잘린 서명 | 비정상 종료, 행/파일 원문은 오류로 출력하지 않음 |
| 같은 날 재실행 | 동일 파일 / 다른 cutoff·키·파일 | 같은 원격 파일 확인은 같은 발행, 두 번째 성공 레코드 없음 / 충돌, 덮어쓰기 금지 |
| 실패 후 재개 | push 실패, 응답 소실, 원격 재읽기 불가, 기록 쓰기 실패 | 실패 또는 미확인; 같은 서명 파일로 원격을 다시 확인. 로컬 commit이나 캐시가 성공 증거가 아님 |
| 날짜·키 | 무변경 다음 날, 교체 직전과 직후, 보존 경계 | 같은 행도 다음 날 새 슬롯 서명 가능. 새 키로만 신규 서명, 구키 파일은 이전 공개키로 독립 검증. 365×24h 미만 제거 금지 |

</intent-contract>

## Code Map

다음은 기준 revision에서 확인한 재사용점이다. 아래 작업의 **신규** 경로·명령은 제안 계약이지 이미 구현된 기능이 아니다.

- 근거: `epic-audit-and-deletion/epic-audit-and-deletion.md` 및 같은 폴더 `tickets.toml` 2·10, `epic-backend-parity/tickets.toml` 5와 `story-turso-commitportledgerreaderport-conformance-plan.md`(이 경로들은 initiative 아래). `forge-ideapot-shared-context/decisions.md` D57은 기존 체인 재사용·삭제할 원문의 내용 해시 배제를 함께 요구한다. `architecture-ideapot-shared-context/architecture-ideapot-shared-context.md` AD-2(원자 batch), AD-4(원문 분리), AD-12(backend parity), `spec-ideapot-shared-context/open-decisions.md` OQ-7. 8.1 선행 불필요.
- `crates/kernel/src/hashchain.rs`의 `event_hash(prev_hash, header)`는 도메인 분리된 SHA-256, `genesis_prev_hash()`는 0이다. `crates/adapters/src/ledger_codec.rs`는 저장 payload 재구성, `crates/adapters/src/pg/ledger.rs::decode_rebuild_row`는 행·이전 링크 검사다. 그 검사를 checkpoint의 증명인 양 부르거나 새로 구현하지 않는다. 빈 원장의 stream에 genesis 항목을 만들어 넣지 않는다.
- `crates/application/src/ports/{ledger,persistence}.rs`: `LedgerReaderPort`의 전역 읽기는 `ReplayBatch`(scope·페이지 제한·이벤트), `CommitPort`는 expected version·receipt의 쓰기 경계다. 어느 쪽도 cutoff별 저장 tail을 반환하지 않는다. 기존 trait의 모든 소비자와 쓰기 경로를 바꾸지 말고, 같은 ledger port 모듈에 좁은 읽기 trait 추가.
- PG: `crates/adapters/src/pg/ledger.rs`의 `PgLedgerReader`, `load_events_after_global`, `PG_ADVISORY_LEDGER_NS/BARRIER`; 같은 파일의 writer와 `pg/topic_store.rs` batch가 이 lock을 쓰고 `events`에 `command_id`, `sequence_number`, `stream_id`, `stream_version`, `event_hash`를 쓴다. Turso: `crates/adapters/src/turso/{ledger,commit,ledger_writer,mod}.rs`, `TursoLedger`, `open_dev_database`(multiprocess WAL; 없는 경로를 생성할 수 있음), `migrations-turso/0001_commit_ledger.sql`. 레거시 append 및 batch 모두 한 트랜잭션 내 event들에 같은 command_id를 쓴다. Turso의 `Arc<Mutex<()>>`는 프로세스 간 snapshot이 아니다.
- `crates/kernel/src/canonical.rs`: `CanonicalEncoder` map 정렬·array 순서·형식 버전과 `CanonicalBytes`; `crates/application/src/ports/signing_key.rs`: `SigningKeyPort::{verifying_key,sign}`, 32/64바이트 타입. `crates/adapters/src/signing_key.rs`: `DeterministicSigningKey::from_seed`, `verify_genesis_signature_bytes` 안의 dalek `verify_strict`. genesis 전용 명칭을 checkpoint에 노출하지 않고 공통 엄격 검증으로 추출. 키/도메인은 genesis와 분리.
- `crates/cli/src/main.rs`: top-level dispatch, `database_pool`, `turso_backend`; `Backend::open`은 recovery/쓰기 서비스를 구성하므로 사용하지 않는다. `crates/daemon/src/main.rs`의 주기는 첨부 회수, `xtask/src/main.rs`는 개발 gate이지 운영 entrypoint가 아니다(D58). `docs/pilot-operations.md`의 Backups/Recovery record/Secrets, `docs/pilot-records.md` 13.17은 실측만 적고 고정 필드·heading을 추가하지 못한다. 별도 운영 기록 사용.
- `Cargo.toml`, `Cargo.lock`, `crates/{adapters,cli}/Cargo.toml`: workspace `ed25519-dalek` 2.2.0, adapter optional feature의 **실제 이름 `signing_key`**(현재 CLI에는 없음). `NOTICE`에 dalek BSD-3-Clause 및 sha2 등록, `deny.toml` 허용; `.github/workflows/determinism.yml`의 `cargo deny check licenses` 및 cargo-about NOTICE drift를 그대로 적용. 새 암호 crate·Git SDK 없음.

## Tasks & Acceptance

**Execution:** 다음 배치는 앞 배치 gate 통과 후 진행한다.

- [ ] **1 — 파일·신뢰 계약(D57/AD-4).** `crates/application/src/checkpoint.rs`(신규), `crates/application/src/lib.rs`, `crates/adapters/src/signing_key.rs`, `crates/cli/Cargo.toml`: 아래 v1 타입·검증·canonical encoding, 기존 Ed25519 어댑터 공용 검증부, CLI feature를 연결한다. `crates/application/tests/checkpoint.rs`(신규)에 고정 공개 시험키·2-stream golden preimage/서명·반대 순 입력 정규화, 서명 후 필드별 변조 및 잘못된 키에 대한 실제 실패. `xtask/src/gates/mod.rs`에 epic 8 `StreamCheckpointSignature` Implemented Port와 이 테스트의 default-on `#[test] fn checkpoint_signature_two_pole_rejects_changed_tail()` 연결(CONVENTIONS/D29). Gate: golden·음성 대조 및 기존 genesis 서명 시험; 라이선스 두 gate.
- [ ] **2 — commit-safe 추출(AD-2·12/2.5).** `crates/application/src/ports/ledger.rs`에 `StreamCheckpointReadPort`(optional cutoff → actual position와 typed tails) 추가, `crates/adapters/src/{pg,turso}/ledger.rs` 구현. PG는 기존 writer의 xact lock 획득 **후** READ COMMITTED에서 최신 watermark·경계·행을 같은 tx로 읽는다. Turso는 같은 multiprocess WAL DB의 한 connection, 명시적 read transaction의 첫 SELECT부터 끝까지 같은 snapshot. mutex만 걸고 autocommit SELECT들을 나누지 않는다. latest=COALESCE(MAX(sequence_number),0); SQL에서 `sequence_number <= cutoff`를 적용한 뒤 stream별 마지막 실제 행의 version·hash를 함께 선택(PG DISTINCT ON, Turso 그룹별 최대 sequence와 원행 join). 별개의 MAX(hash)나 현재 stream head 금지. cutoff 경계는 Design Notes. 정규화 후 DB lock 해제; 파일 I/O·서명 중 보유 금지. `crates/adapters/tests/{pg,turso}_persistence_conformance.rs`에 같은 고정 시각·ID·canonical bytes의 fixture/기대 tail을 공용 helper로 넣고 두 연결 동시 commit, rollback gap, 중간 cutoff 및 빈 이력 시험. Gate: 각 실제 backend에서 같은 기대값, 오류 시 미완성 파일 없음.
- [ ] **3 — 운영 CLI와 발행(D57/D58).** `crates/cli/src/{main,checkpoint}.rs`(후자 신규)에 `ideapot-cli checkpoint prepare|sign|publish|verify` 및 좁은 `CheckpointPublishPort`(날짜 슬롯에 create-only write, 원격 read-back), 신규 `crates/cli/src/checkpoint_store.rs`에 Git 프로세스 adapter와 시험용 실제 디렉터리 adapter 구현. 엄격한 인자 검사. prepare 외 명령은 DB·서버 초기화 전에 분기. prepare는 기존 DB만(명시적 backend 값 오류, 없는 Turso 파일·미적용 schema는 실패, migrate/seed 금지); 로컬 출력은 private 임시파일→완료 시 원자 생성, 기존 다른 바이트 덮어쓰기 금지. `crates/cli/tests/checkpoint.rs`(신규): CLI 프로세스와 합성 키·격리 FS·임시 bare Git remote를 써서 아래 AC, 원격 거절/응답 유실/동시 생성/기록 실패를 재현한다. Gate: DB 없는 환경에서 verify·sign, push/read-back/retry 전 구간; 파일·stdout/stderr 누출 없음.
- [ ] **4 — 운영 인수(D57/D82).** `docs/pilot-operations.md`에 일일 절차, 별도 운영자 기록 양식·expiry/prune 절차·실패 경보 추가(13.17의 `docs/pilot-records.md`는 변경 금지). `crates/cli/src/checkpoint_store.rs`와 `crates/cli/tests/checkpoint.rs`에 `checkpoint prune`의 dry-run 기본·명시적 `--apply`, 파일/기록/공개키 보존 경계 및 타 ref 보전 검증. 운영자가 직접 확인할 것은 비공개 저장소 설정, offline custody, 첫 실측 일자·immutable remote ref·verify 결과다. 합성 재현을 실제 파일럿 발행이라 기록하지 않는다. Gate: 독립 작업 디렉터리에서 파일럿 없이 runbook 1회와 실패·회복·교체·만료 재현.

**Acceptance Criteria:**

1. **Given** 합성 본문/그 digest를 별도 content에 둔 동일한 다중 stream 이력을 양 backend에 쓰고 동일한 과거 commit 경계 뒤에 새 stream과 개정을 더한 상태, **When** 같은 ledger ID·날짜·시험키로 각각 `prepare --cutoff N`, `sign`, `publish` 후 원격 파일을 다른 시스템에서 `verify`하면, **Then** 두 파일의 cutoff·정렬된 stream UUID·버전·tail과 서명이 같고 기대 A2·B1과 일치한다. allowlist 외 필드나 본문·digest가 파일·로그·기록에 없다.
2. **Given** 한 원자 batch의 두 stream, **When** concurrent `prepare` 또는 중간·미래·gap 위치를 지정하면, **Then** latest 파일은 전/후 중 하나이고 절반은 없으며 부적합한 명시 위치는 nonzero·출력 파일 없음. 빈 원장 `0`은 검증 가능한 빈 목록이다.
3. **Given** DB URL·서버·GitHub 인증 없는 컴퓨터에 원격 파일과 별도 신뢰 공개키만 있을 때, **When** `verify` 후 각각 tail 한 비트·날짜·키 ID·schema·서명을 바꾸거나 다른 ledger ID를 지정하면, **Then** 정상만 exit 0, 나머지는 nonzero이며 이벤트나 본문은 출력하지 않는다. 파일이 제공한 공개키로는 신뢰를 만들 수 없다.
4. **Given** 거절된 push 또는 원격 읽기/검증/receipt 쓰기 실패, **When** 게시하고 같은 파일로 재개하면, **Then** 처음에는 발행 성공 표식이 없고, 원격에 정확한 파일이 있는 경우만 성공 1건으로 수렴한다. 같은 날 다른 파일은 기존 ref/receipt를 바꾸지 못한다.
5. **Given** 하루 간격 발행, 키 교체와 만료 직전/정각인 원격 파일, **When** 새/옛 공개키로 보관 파일을 확인하고 `prune` dry-run과 apply를 하면, **Then** 확인된 발행 시각부터 365일이 찬 슬롯만 제거되고 그 이전 파일은 여전히 원격에서 받아 독립 검증된다. dry-run·미확인/불일치 receipt는 ref를 지우지 않는다.

## Implementation Notes

- Batch 1: 형식·정규 인코딩·서명은 `crates/application/src/checkpoint.rs`, 공용 strict 검증과 `verify_stream_checkpoint`(신뢰키 목록, 키 활성 구간은 호출자 몫)는 `crates/adapters/src/signing_key.rs`에 두었다. 이탈: 검증 함수가 어댑터에 있다(application에 dalek 없음); 골든 `crates/application/tests/golden/stream_checkpoint_v1.txt`는 `IDEAPOT_UPDATE_GOLDEN=1`로 오케스트레이터가 생성해야 한다.
- Batch 2: `StreamCheckpointReadPort::read_stream_tails(Option<u64>)`(`ports/ledger.rs`, 오류 `NotACommitBoundary`)를 `PgLedgerReader`·`TursoLedger`가 구현한다. 공용 시나리오는 `testkit/conformance/stream_checkpoint.rs`(기대 tail은 시나리오가 직접 `event_hash`로 이어 계산한 오라클), `PersistenceHarness::stream_checkpoint_reader()`(기본 `None`, 메모리 backend 대상 아님)로 연결하며 `{pg,turso}_persistence_conformance.rs`의 `*_stream_checkpoint_conformance`가 실행한다.
- Batch 3: `ideapot-cli checkpoint prepare|sign|public-key|verify|publish` (`crates/cli/src/checkpoint.rs`), `CheckpointPublishPort` with directory and Git adapters (`checkpoint_store.rs`); only `prepare` opens a database. 키 활성 구간은 trust-dir의 선택 파일 `<key_id>.window`(`from=`/`to=`), store config는 `kind=directory|git`·`ledger_id`·`path|remote` 키만 허용. 종료 코드: 0 성공, 1 무효 입력/검증 실패, 2 사용법, 3 원격 미확인(기록 없음), 4 같은 슬롯의 충돌·기록 불일치(운영 사고). `prune`은 batch 4.
- Batch 4: `checkpoint prune` (dry-run default, `--apply`, `--as-of` for rehearsal; `<day>.expired.json` observation, receipts/keys/other refs kept, `key … keep-until` lines) with `CheckpointPublishPort::remove` (directory unlink; Git conditional tag delete); `.window` rotation tests; `scripts/pilot-checkpoint.sh prepare|publish|status|expire|--self-test`; the Stream checkpoints runbook in `docs/pilot-operations.md`, a README entry and the 8.2 section of `deferred-work.md` (8.10 hand-off). `scripts/pilot-checkpoint.sh --self-test` is not wired into `cargo xtask verify`.

## Plan Change Log

2026-12-16 — 기존 epic의 키·주기·보관소 질문을 아래 사용자 결정으로 닫는다. 원문:

> 8.2: signed stream checkpoints: the trust key is held offline by the operator; checkpoints are published once a day to a store independent of the pilot host (a separate private GitHub repository); retention 365 days; verification once per publication; key rotation is operator-initiated and old-key checkpoints stay verifiable for the retention period (assumption).

## Review Triage Log

Lens82Crypto (integrity, consistency) and Lens82Ops (publication safety, operability, tests, docs): 25 findings, all accepted after de-duplication (the two lenses overlapped on 7), patched in one round, none declined.

| # | Finding | Decision |
|---|---|---|
| 1 | `publish` could create a past or future slot, hiding a missed day | Patched: only the current UTC day is created; a past day is only reconciled when the exact file is already present; future days refused |
| 2 | `prune --apply` with a rehearsal clock could delete a fresh checkpoint | Patched: `--as-of` is dry-run only; apply uses the real clock; tests place the clock through a debug-build-only variable |
| 3 | A receipt could authorize deletion without matching day, ref, key id, cutoff | Patched: one whole-receipt validator, compared with the fetched checkpoint, shared by publish and prune; publish reports the persisted receipt |
| 4 | A missing directory store looked like confirmed absence | Patched: an unprovisioned root is an unreachable store (exit 3), never an absent slot |
| 5 | Directory removal was not conditional on the object removed | Patched: tombstone rename, OID check, restore on mismatch |
| 6 | Git inherited repository variables, hooks, helper transports | Patched: repository-selection variables cleared, hooks and system config off, protocol allowlist ssh and file, explicit remote parsing, helper forms rejected |
| 7 | A recorded slot missing from the store was reported as an outage | Patched: exit 4 (record and store conflict) |
| 8 | Receipt directories were not durable before success | Patched: record root must be provisioned; the ledger directory entry is synced |
| 9 | Prune recounted old expirations | Patched: completed observations validated and skipped; removed, absent and already are reported separately |
| 10 | Unmatched or inverted key-window files were accepted | Patched: every window must belong to an installed key; inverted ranges refused |
| 11 | Signing key path checked and read separately | Patched: read through a descriptor whose device and inode equal the checked entry; mode from the descriptor |
| 12 | Stream rows accepted in positional array form | Patched: object form only |
| 13 | Turso accepted non-canonical stored stream ids | Patched: reported as row corruption |
| 14 | Seed creation instructions could expose or overwrite the key | Patched: private directory, umask, exclusive creation |
| 15 | Cron example did not export its environment | Patched |
| 16 | The checkpoint's content-privacy claim was too strong | Patched: honest residual limit (the tail commits to canonical event payloads; a known-plaintext test of a candidate body is possible) in docs and Boundaries |
| 17 | Plan verification omitted `-- --ignored` for the PG test | Patched |

Declined: none. Residual: a descriptor-identity check replaces `O_NOFOLLOW` (no libc dependency); the debug-only clock variable exists in debug builds.

## Design Notes

**경계(AD-2/12).** 명시 cutoff는 0 또는 실제 committed event 위치. 같은 snapshot에서 다음 **존재하는** 행을 찾는다(번호+1이 아님). 마지막 행이면 경계, 다음 행과 command_id가 다르면 유효 경계다(모든 writer가 한 batch에 같은 키를 쓰며 직렬화됨). 같으면 과거의 두 별도 명령에서 키를 재사용했을 가능성도 있지만 한 batch와 구분할 수 없으므로 과거 경계임을 입증하지 못한 위치로 거절한다. 이 모호성에서도 일일 latest는 항상 가능하다. 글로벌 번호가 연속이라고 가정하지 않으며 서로 다른 DB의 임의 운영 cursor가 같다는 주장도 하지 않는다. version>0, hash 정확히 32B, canonical UUID, 중복 stream 없음; 일관된 위치에서 얻은 저장 사실을 증언할 뿐 과거의 정당성을 보증하지 않는다.

**파일 계약(D57/AD-4).** `prepare --ledger-id UUID --day YYYY-MM-DD [--cutoff N] --out FILE` → 엄격한 UTF-8 JSON 객체 `{format,ledger_id,day,cutoff,streams}`; `format` 리터럴 `ideapot.stream-checkpoint.v1`, ledger ID는 운영자가 DB 밖에 할당·고정한 배포 UUID, day는 UTC 발행 슬롯. stream 행은 `{id,version,tail}`. 정규 소문자 하이픈 UUID, tail은 64자 lowercase hex, 수는 음이 아닌 정수(실제 DB 위치의 i64 범위). stream은 UUID raw bytes 오름차순. `sign --input FILE --key-file PATH --out FILE` → 이 객체에 `{key_id,signature}` 두 필드만 추가한 JSON(서명 128 lowercase hex). 출력은 위 필드 순 compact JSON+LF; 검증은 JSON 공백에 의존하지 않는다. 미지/중복 필드, 다른 형식/날짜, 잘못된 길이·범위·순서 거절. 날짜별 기대 ledger ID는 명령이 외부 설정으로 받는다.

**서명 대상(D57).** `CanonicalEncoder` v1의 map에 `format,ledger_id,day,cutoff,streams,key_id`를 넣는다. format/UUID/day/key_id/tail은 위의 엄격한 문자열, cutoff와 version은 `encode_u64`, streams는 정렬된 map `{id,version,tail}`들의 array. `signature`만 제외; JSON 바이트나 SQL 정렬규칙을 서명하지 않는다. 버전 변경은 새 format·별도 decoder; 미지 버전 downgrade 없음. `key_id`는 raw 32B Ed25519 공개키의 SHA-256을 lowercase hex로 표현(자료 내용과 무관). dalek pure Ed25519로 canonical bytes 자체에 서명; DB 밖에서 `verify --input FILE --ledger-id UUID --trust-dir DIR`가 key_id에 해당하는 고정 공개키를 선택하고 fingerprint 재계산·`verify_strict` 후 format/day/cutoff/count/key_id만 요약. trust-dir은 파일이 지시하는 경로나 GitHub에서 자동 취득하지 않는다. 검증은 **그 키가 그 ledger ID·날짜·위치·stream 목록에 서명했다**는 사실만 증명한다. 작성자가 정직했는지, DB의 현재/이후 이력, ID 이행 전 진위, 최신 발행 여부, 삭제 완료는 증명하지 않는다.

**오프라인 인계·회전(D57).** 일일 UTC slot에 운영자 cron/systemd timer가 prepare와 대기 알림을 낸다. 운영자가 unsigned 파일을 격리된 서명 기기로 옮겨 고정 ledger ID·오늘 날짜·이전 cutoff 대비 역행 없음을 확인한 뒤 sign. 개인키는 OS CSPRNG로 생성한 별도 32B seed, 운영자 전용 0600 regular file(링크·공유 권한 거부), 암호화한 오프라인 매체/별도 오프라인 백업에만. 최초 공개키는 격리 기기에서 파생하고 fingerprint를 별도 채널에서 확인해 verifier trust-dir에 `<key_id>.pub`(raw 32B)로 설치한다(`checkpoint public-key --key-file PATH --out FILE`를 같은 offline CLI에 포함). 온라인 호스트로 옮기는 것은 서명 파일뿐이다. Git 배포키·recovery 자격증명과 분리. 회전 시 새 공개키를 먼저 신뢰 배포하고 UTC 날짜 기준 활성 시작/종료일을 외부 trust-dir의 운영자 관리 목록에 둔다. `verify`는 서명 날짜가 키 허용 구간인지 확인; 구 개인키는 서명에서 퇴역시키고 공개키/구간은 보존한다. 개인키 유출은 단순 정상 회전과 다르므로 신규 발행 중단·영향 기간 별도 운영 기록, 과거 신뢰를 자동 복구했다고 하지 않는다. 오프라인 사람이 누락되면 그날 미발행으로 경보, 온라인 대체키나 과거 날짜 소급 성공 없음.

**원격 발행·보존(D57/D58).** `publish --input FILE --ledger-id UUID --trust-dir DIR --store-config FILE --record-dir DIR`: 운영자 장비에서 별도 GitHub private repository(제품/CI repo 아님), 등록해 둔 SSH remote와 host key/최소권한 deploy key 사용. config는 고정 목적지·ledger만, 토큰 URL·임의 refspec 금지. 파일럿 호스트가 키·원격 쓰기 권한·receipt를 함께 소유하지 않는다. 실제 운영 파일명 `checkpoint.json`; 날짜당 별도 parent 없는 commit 하나와 `refs/tags/checkpoint-v1/<ledger_uuid>/<UTC-day>` 하나만 만든다. 기본 branch에 파일 이력을 쌓으면 prune 후에도 모든 blob이 reachable이어서 채택하지 않는다. 해당 ref가 없을 때만 생성(경합 시 compare-and-create, 일반 발행의 force/삭제 금지); GitHub ruleset으로 변경/삭제 제한, 만료 전용 역할만 삭제. GitHub 자격·실제 repo URL은 제품 tree에 두지 않는다. FS adapter는 같은 슬롯의 원자적 create-if-absent와 재읽기 계약을 실제 파일로 만족한다.

**성공 기준.** 로컬 commit·push exit 0·로컬 tracking ref 중 어느 것도 단독 성공 증거가 아니다. 원격 ref에서 새 격리 임시 디렉터리로 fetch, 예상 파일 바이트·ledger/day 확인, 독립 신뢰키로 매 발행 검증 **후** 운영 장비에 create-only 원자 receipt `{ledger_id,day,cutoff,key_id,ref,remote_oid,verified_at_utc}`를 내구 기록(파일과 디렉터리 sync)하고서만 exit 0/`published`. 같은 파일·ref·receipt는 멱등; 성공 시각을 갱신하지 않는다. push 결과 미확인·receipt 유실은 동일 파일을 원격과 대조하고 늦게라도 실제 확인 시각으로 기록(수명 단축 금지). 같은 ref의 다른 바이트/다른 OID, 손상/교체된 receipt는 운영 사고로 중단. ref 생성 전에는 잘못된 슬롯·키·형식을 현지 검사하고, 원격 확인 실패는 `unverified`로만 보고한다. 날짜가 지난 미확인 슬롯의 재조정은 기존 원격 파일 확인에만 허용(새 소급 발행 없음). 성공/실패 진단에 원격 출력·payload·경로상의 비밀을 그대로 전파하지 않는다.

**만료.** 운영자 일일 절차에서 receipt의 최초 성공 UTC 시각 기준 `now >= verified_at + 365×24h`인 자기 namespace만 대상. `prune`은 dry-run 기본, apply 때 원격 OID와 receipt 일치 및 lease로 정확한 태그만 제거, 재읽기로 부재 확인 후 별도 만료 관측 기록. receipt/시계 불확실·원격 장애는 삭제하지 않는다. 그때까지 원격에서 검증 파일을 받을 수 있어야 하며 구 공개키 보존기간은 마지막 해당 발행에서 센다. GitHub의 unreachable object GC·캐시·기존 clone 물리 소거를 기한 내 보증하지 않는다. 그래서 애초에 삭제할 내용을 파일에 싣지 않는다. 운영자는 기간 내 ref 소실·교체, 미발행, cutoff 역행을 incident로 기록한다. 보관소 관리자와 서명자가 함께 악의적이면 가용성·완전성을 보장하지 못한다.

## Verification

구현 후 오케스트레이터의 배치별 확인(계획 작성 중 실행하지 않음):

- `cargo test -p ideapot-application --test checkpoint --test signing_key_port` — 고정 벡터와 변조 대조, genesis 회귀. `cargo deny check licenses`와 CI의 `cargo about generate --workspace about.hbs` 대 `NOTICE` 비교 — 통과, 새 라이선스 예외 없음.
- `cargo test -p ideapot-adapters --features pg --test pg_persistence_conformance checkpoint -- --ignored` 및 `cargo test -p ideapot-adapters --features turso --test turso_persistence_conformance checkpoint` — 각자 실제 실행한 checkpoint 시나리오 수가 0이 아니고 같은 fixture 통과. PG 시험은 `#[ignore]`이므로 `-- --ignored`가 없으면 실행되지 않는다.
- `cargo test -p ideapot-cli --test checkpoint` — 실제 프로세스·내보낸 파일·완전한 원격 재취득·보존 경계 확인. 운영 검증은 DB와 파일럿을 끈 별도 컴퓨터에서 runbook대로 실행해 remote OID/UTC/판정만 운영자가 기록한다. 테스트용 bare remote가 실제 GitHub 권한·보존의 관측을 대체하지 않는다.

## Auto Run Result

Batches 1–4 and the review patch round are implemented; the plan's own status stays with the orchestrator's review. Draft: the code, the CLI process tests (real Turso ledger file, directory store, temporary bare Git remote), the runbook (`docs/pilot-operations.md`, Stream checkpoints) and the daily wrapper `scripts/pilot-checkpoint.sh` are delivered. Publication creates only the current UTC day's slot (a missed day is never created late and only reconciled when the exact file is already there), `prune --apply` always uses the real clock, and a publication record is trusted only after it validates as a whole. The first real publication, the offline key custody and its backup, the separate private repository with its deploy key and ruleset, the daily timer and alert, and the first operator record entry are the operator's steps and are **not** claimed as done; a synthetic test publication is not a pilot publication. Residual limit: the published chain-end tail commits to canonical event payloads, so someone who already knows an event's other fields and the previous hash could test a candidate body against it; the checkpoint carries no standalone body or body digest, and that is the whole claim. 8.10 (DB comparison, first changed stream, range after the last signature) is not started; its hand-off is in `deferred-work.md` (8.2 stream checkpoint 이월).
