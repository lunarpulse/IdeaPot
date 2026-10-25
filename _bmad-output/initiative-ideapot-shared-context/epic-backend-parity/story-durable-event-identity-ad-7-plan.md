---
title: "durable event identity와 AD-7 인과 봉투"
type: 'feature'
ticket: '2'
created: '2026-10-25'
status: 'in-progress'
baseline_revision: '24a3fa50813d86cbf98d1ae674a5c4d217568ad1'
route: 'full'
route_source: 'auto'
risk: 'high'
review: 'quick'
review_source: 'pinned'
review_loop_iteration: 0
lenses_ran: []
context:
  - /home/lunarpulse/dev_ws/IdeaPot/_bmad-output/initiative-ideopot-shared-context/epic-backend-parity/epic-backend-parity.md
  - /home/lunarpulse/dev_ws/IdeaPot/_bmad-output/initiative-ideapot-shared-context/architecture-ideapot-shared-context/architecture-ideopot-shared-context.md
  - /home/lunarpulse/dev_ws/IdeaPot/_bmad-output/initiative-ideapot-shared-context/forge-ideapot-shared-context/decisions.md
---

<intent-contract>

## Intent

**Problem:** event id가 `EventId = u64`(kernel/hashchain.rs:17)로, 프로세스-로컬 카운터(`UuidV7Id::next_event_id`의 `AtomicU64`, adapters/determinism.rs:56-63)에서 발급된다. 프로세스 재시작마다 카운터가 0으로 돌아가 새 이벤트가 과거 행의 id를 재발급한다 — id가 내구적(durable)이지 않고 두 backend·재생·lineage(`AiSessionEvent::EvidenceUsed.used_event_ids`, ai_session.rs:47)에서 안심하고 참조할 수 없다. AD-7이 요구하는 `causation_id`/`correlation_id`는 PG·Turso metadata JSON에 idempotency key를 양쪽에 복사해 둔 자리표시자(pg/topic_store.rs:273-274, turso/commit.rs:285)뿐이고, append 경로(pg/ledger.rs `build_metadata`)에는 아예 없다. 저장 해시(`kernel::hashchain::event_hash`)는 header의 `event_id`를 포함하므로 표현을 바꾸면 모든 해시·golden이 함께 이전되어야 한다.

**Approach:** `EventId`를 `Uuid`(UUIDv7, edge의 `IdPort`에서만 발급)로 바꾸고, canonical 부호화는 ID 규약(architecture "모든 엔티티·이벤트 ID는 UUIDv7, 두 backend 모두 소문자 하이픈 표기 텍스트")대로 소문자 하이픈 텍스트로 정한다. `EventHeader`에 `causation_id: Uuid`·`correlation_id: Uuid`를 추가해 AD-7 인과 봉투를 해시 대상인 header의 일등 필드로 만든다. PG는 `events`에 `event_id`·`causation_id`·`correlation_id` TEXT 열을 추가(신규 migration 0013)하고, `pg::migrate()` 안에서 기존 행의 id를 결정적으로 매핑·봉투를 채우고 stream별 hash chain을 새 부호화로 재계산하는 1회 데이터 이전을 advisory lock 아래 수행한다. 공유 conformance suite에 durable-identity 시나리오를 추가해 PG·메모리 fake 리포트가 계속 동일하게 나오게 하고, golden vector는 참조 fixture의 고정 UUID로 `cargo xtask regen-golden`을 확장해 재생성한다. Turso adapter는 새 header를 metadata JSON으로 역왕복하는 최소 기계적 수정만으로 빌드·트레이서를 유지한다(계약 상속은 entry 5).

## Boundaries & Constraints

**Always:** id는 오직 edge의 `IdPort::next_event_id()`(composition root에서 UUIDv7)에서 발급되고 domain은 id를 스스로 만들지 않는다(D31). `EventId = Uuid`의 canonical 부호화는 소문자 하이픈 텍스트(kernel `CanonicalEncode for Uuid`)이고 저장도 같은 표기다. `causation_id`·`correlation_id`는 해시되는 `EventHeader`의 필수 필드고, 현재 유일한 발행자인 명령 처리에서는 둘 다 그 명령의 id(= idempotency key의 `key`, = `command_id`)로 채운다 — 단일 명령 요청에서는 연쇄가 곧 그 명령이므로 이는 참값이지 가짜 값이 아니다(AD-3 사건-원인 반응 기록자가 생기면 원인 사건의 `EventId`를 `causation_id`로 넣는다, 타입이 이미 지원). PG 데이터 이전은 `MIGRATION_LOCK` advisory lock 안에서 1회·멱등으로 돌고 기존 u64 id는 결정적 v5 매핑(`Uuid::new_v5(전용 namespace, "{stream_id}:{legacy}")`)으로 바꾼다. golden 재생성은 `cargo xtask regen-golden`이 recorded-event family 전부를 다시 쓰도록 확장해 수행한다. conformance suite 추가는 공유 `testkit::conformance`에만 하여 두 harness의 transcript가 자동 동일해진다. Turso는 header 왕복을 metadata JSON으로 유지해 빌드·`turso_tracer`가 green인 최소 상태만 유지한다. story 9.1(SSE/observe lane)이 같은 server·application·web 파일을 수정 중이므로 구현은 9.1 커밋 이후에 착수한다.

**Never:** Turso에 이 계약을 상속시키지 않는다 — conformance 참가·전용 열·cursor/스키마 정규화는 entry 5. SQLx 0.9 전환·기존 UUID 열의 정규 text 저장 전환(entry 3), topic-scoped commit guard(entry 4), ProjectionStorePort 통합(entry 7)을 건드리지 않는다. AD-7의 나머지 축(source_time, 사안·범위 ID, 행위자 상세, 맥락 버전, 유효 구간)을 이번에 추가하지 않는다 — 인과 봉투(causation/correlation)만. 도메인 엔티티 id(`comment_id`, `insight_id` 등의 u64)·제품 동작·port 계약의 의미(순서·충돌·idempotency·cursor)를 바꾸지 않는다. wire envelope의 schema_version을 올리거나 이중 직렬화를 두지 않는다(숫자→문자열 변경을 in-repo 소비자 전부와 한 번에 반영). 해시 재계산·id 매핑을 읽기 경로의 런타임 fallback으로 만들지 않는다 — 이전은 migration이 1회 완료하고 읽기는 열을 정본으로 삼는다.

## I/O & Edge-Case Matrix

| Scenario | Input / State | Expected Output / Behavior | Error Handling |
|---|---|---|---|
| UUIDv7 발급 | 서버 기동 후 연속 `next_event_id()` | 서로 다른 UUIDv7(v7 버전 비트), 유일 | 재시작 후에도 기존 id와 충돌 없음(now_v7 시각+랜덤) |
| FakeId 결정성 | `FakeId::new(start, seed)` 같은 시드 2회 | 같은 수열, 사전식 단조 증가(v7 레이아웃: 고정 48bit 시각 + counter) | 단조성 테스트 유지 |
| header 해시 | 같은 header에 event_id만 다른 두 이벤트 | `event_hash` 상이(기존 kernel 테스트가 새 타입으로 계속 통과) | - |
| PG 신규 DB | migration 0013 → backfill 0행 | 열 NOT NULL + `event_id` UNIQUE, 이후 commit은 열에 UUID text 저장 | - |
| PG 기존 DB | u64 `metadata.event_id`(없으면 stream_version 폴백) 행 | v5 매핑 UUID로 `event_id` 채움, `causation_id`/`correlation_id`=`command_id`, stream 처음부터 hash chain 재계산·`metadata.event_id`를 text로 갱신 | `metadata.event_id`이 숫자가 아니면 migration 실패(`Unavailable`로 큰 소리로) |
| migration 재실행 | 열이 이미 채워진 DB | backfill/재계산 스킵(멱등 guard) | - |
| migration 중 쓰기 | 다른 프로세스의 commit 시도 | `MIGRATION_LOCK` advisory lock이 직렬화 | 대기 후 정상 수행 |
| 읽기 왕복 | commit 후 `load_events`/`load_events_after_global` | header의 `event_id`·`causation_id`·`correlation_id`가 commit 때 값과 동일(PG는 열, 메모리 fake는 header 그대로) | 열 누락·파싱 불가는 `Unavailable`(실제 손상) |
| conformance 리포트 | `cargo xtask conformance` | 두 backend transcript 바이트 동일, `durable_identity:` 시나리오 줄 포함 | 차이 시 첫 diff 줄 리포트 |
| golden 재생성 | `cargo xtask regen-golden` | recorded-event family(7개 event_hash + 대응 canonical/sha256) 갱신, payload-only golden은 무변경 | - |
| Turso 빌드/트레이서 | `--features turso` | 컴파일 + 트레이서 green(header를 metadata JSON으로 왕복, 해시는 자동으로 새 부호화 반영) | - |
| wire 직렬화 | `RecordedEventWire`/`ProvenanceCausation` | `event_id`·`cause_event_ids`가 UUID 문자열로 직렬화, 왕복 동일 | - |
| legacy 읽기 폴백 제거 | metadata에 event_id 없는 행 | (migration이 채웠으므로) 열 기준 읽기; 열이 비었으면 `Unavailable` | 기존 2개 ignored legacy 테스트를 migration 시나리오로 대체 |

</intent-contract>

## Code Map

- `crates/kernel/src/hashchain.rs:17` — `pub type EventId = u64` → `Uuid`. `EventHeader`(:33-40)에 `causation_id: Uuid`·`correlation_id: Uuid` 추가. `CanonicalEncode for EventHeader`(:94-105)에 두 필드(`causation_id`, `correlation_id` — map은 이름순) 반영. 문서 주석(:49-58)의 preimage 서술 갱신.
- `crates/kernel/src/canonical.rs:319-361` — `impl CanonicalEncode for Uuid` 추가: 소문자 하이픈 36자 텍스트(`str` 부호화 재사용). 기존 `u64` impl은 도메인 엔티티 id용으로 유지.
- `crates/kernel/src/lib.rs` — `Uuid` re-export 확인(hashchain이 `uuid::Uuid`를 그대로 노출).
- `crates/application/src/ports/determinism.rs:127-137` — `IdPort::next_event_id` 문서 갱신(단조 카운터 → UUIDv7, "event_id_start" 문장 제거).
- `crates/adapters/src/determinism.rs:53-68` — `UuidV7Id`: `next_event: AtomicU64` 필드 제거, `next_event_id()` = `Uuid::now_v7()`.
- `crates/application/src/testkit/determinism_fakes.rs:160-176` — `FakeId`: counter → 결정적 v7-레이아웃 UUID(고정 48bit ms + BE counter 74bit, `uuid::Builder`). 단조성·결정성 테스트가 그대로 통과.
- `crates/application/src/services/command_handler.rs:28-36,60-64` — `CommandInput.event_id_start` → `event_id: EventId`(단일 이벤트 불변식 그대로), `CommandError::EventIdOverflow` 변형 제거(덧셈 산술 소멸). `comment_handler.rs:52,82-84,223-285` 동일(`cause_event_id`는 `ProvenanceCausation.cause_event_ids`로 유지).
- `crates/application/src/services/*.rs` (header 조립 8곳: topic_opening:92, topic_membership:132, sharing:782, agreement:632, understanding:449, workbench:1400, ai_session:320,1219 외) — header 리터럴에 `causation_id`/`correlation_id`(= 그 명령의 command_id/key) 추가.
- `crates/application/src/ports/persistence.rs:59-66` — `CommitBatch` 무변경(봉투는 header에 있음; 검토 확정).
- `crates/application/src/ports/ledger.rs:100-119` — `LedgerWriterPort::append` 서명 무변경(command_id 이미 인자).
- `crates/application/src/ports/ai_session.rs:82-88` — `SessionTurn.event_id: EventId`(타입만 따라감). `EvidenceCandidate.event_id: Option<EventId>`(ai_session.rs 서비스 내) 동일.
- `crates/domain/src/ai_session.rs:47,104,191,411,427` — `EvidenceUsed.used_event_ids: Vec<EventId>` 타입 따라감(payload canonical이 Vec<UUID text>로 바뀜 → `ai_evidence_used.canonical.hex` golden 갱신 대상).
- `crates/domain/src/lib.rs:283-561` — 참조 fixture 5곳 header(`event_id: 1_000_001` 등)를 고정 UUID 리터럴(36자, v7 형상)로; 봉투 필드에 고정 UUID 추가. golden 재생성의 원본.
- `crates/application/src/testkit/commit_memory.rs:162-260` — commit 무변경(header가 봉투를 이미 담음; 메모리 fake는 해시 없음 — 그대로). 읽기(271-357) header clone 그대로 왕복.
- `crates/application/src/testkit/conformance/persistence.rs:52-107,150+` — `batch()`의 header에 결정적 envelope(예: `Uuid::from_u128(identity)` 파생) 추가; `run()`에 durable-identity 시나리오(읽은 header의 세 id가 batch 값과 동일 + transcript에 `durable_identity: uuidv7_envelope_round_trip` 줄) 추가 — 두 backend가 같은 공유 suite를 돌므로 transcript 동일성 자동.
- `crates/application/src/testkit/conformance/ledger.rs:32-58,79-114` — `make_event` envelope 추가, scenario 1에 envelope 왕복 assert.
- `crates/adapters/src/pg/topic_store.rs:256-302` — commit INSERT에 새 3열 bind; metadata(:269-276)의 `causation_id`/`correlation_id`를 header 값에서, `event_id`를 UUID text로. `:573`(`SessionTurn.event_id` 재구성)·`:792`(`AiSessionEventMetadata`) 타입 따라감.
- `crates/adapters/src/pg/ledger.rs:116-349` — append INSERT에 새 3열 bind, `build_metadata`(:716-734)에 봉투 반영; `decode_recorded_row`(:630-688)은 새 열에서 세 id를 읽고 legacy 폴백(:650-668) 제거(열이 정본). decode 허용 범위 조정(`pub(crate)`) — 데이터 이전이 재사용.
- `crates/adapters/src/pg/migrate.rs:6-28` — `MIGRATOR.run` 후 `migrate_durable_identity(&pool)` 호출: NULL 열 조사(멱등 guard) → stream 순 row 읽기(decode) → v5 id 매핑·봉투=command_id → `event_hash`/`prev_hash` 재계산·UPDATE(열+metadata 갱신) → `SET NOT NULL`×3 + `CREATE UNIQUE INDEX idx_events_event_id`. 전부 advisory lock 안.
- `migrations/0013_durable_event_identity.sql` (신규) — `ALTER TABLE events ADD COLUMN IF NOT EXISTS event_id/causation_id/correlation_id TEXT`(nullable; NOT NULL은 Rust 이전 후).
- `crates/adapters/src/turso/commit.rs:276-296` — metadata JSON에 header의 세 id를 text로 추가(기계적 왕복). `crates/adapters/src/turso/ledger.rs:37-69` — decode에서 `event_id`를 `as_str().parse()`로, `causation_id`/`correlation_id`를 metadata에서 복원. 스키마(`migrations-turso/0001`) 무변경.
- `crates/adapters/src/event_wire.rs:14-30` — `RecordedEventWire` 매핑 타입 따라감.
- `crates/wire/src/lib.rs:87-113` — `ProvenanceCausation.cause_event_ids: Vec<Uuid>`(+`try_new` 서명). `:350-359` — `RecordedEventWire.event_id: Uuid`.
- `crates/wire/tests/golden/durable_frame.json`·`wire_envelope.json` — 새 직렬화(UUID 문자열)로 갱신. `crates/server/tests/golden/realtime_truth.json` — 무변경(확인용).
- `crates/server/src/realtime_truth.rs:293` — fixture `event_id: cursor + 100` → 결정적 UUID 매핑. `crates/web/src/routes.rs:750,822` — `event_id_start` → `event_id: next_event_id()`.
- `xtask/src/main.rs:342-365` — `regen_golden()`을 recorded-event reference fixture 전부(comment_added, comment_anchored, artifact_imported, artifact_version_created, constitution_genesis/amended, round_opened)로 확장. `:63-142` conformance 무변경(공유 suite가 줄 추가).
- 테스트 기계적 파생(타입 따라감, `EventHeader {` 55곳/38파일): `crates/adapters/tests/{pg_ledger,pg_projection,pg_sharing,pg_access_upgrade,pg_workbench,pg_understanding,pg_agreement,pg_context_change,pg_ai_session,pg_tracer,pg_persistence_conformance,changefeed,event_wire,turso_tracer}.rs`, `crates/application/tests/*.rs`, `crates/application/src/testkit/*`, `crates/application/src/projections/{artifact,comment}.rs`, `crates/server/src/sse/tests.rs`, `crates/server/tests/topic_agreement_access.rs`, `crates/domain/tests/*_golden*.rs`, `crates/wire/tests/envelope_round_trip.rs`·`comment_wire.rs`. `pg_ledger.rs:278-282`의 리터럴 `vec![1_002, 1_003]` 비교는 fixture 발급값 재유도로; `pg_ledger.rs:350-398` legacy 2 테스트는 migration 시나리오로 대체.

## Tasks & Acceptance

**Execution:**
- [ ] kernel — `EventId = Uuid`, `EventHeader` + `causation_id`/`correlation_id`, `CanonicalEncode for Uuid`(하이픈 텍스트), header encode·hashchain 테스트 갱신
- [ ] application — `IdPort` 문서, 서비스 header 조립 8곳에 봉투(명령 id), `CommandInput.event_id`(Overflow 변형 제거), `FakeId` 결정적 v7, `SessionTurn`/`EvidenceCandidate`/`EvidenceUsed` 타입 따라감
- [ ] domain — 참조 fixture 고정 UUID·봉투; payload golden 대상(`ai_evidence_used`) 확인
- [ ] wire — `RecordedEventWire.event_id`·`cause_event_ids` Uuid화, goldens 2건·round-trip 테스트 갱신
- [ ] adapters 공통 — `UuidV7Id`, `event_wire`, 테스트 fixture 기계적 파생
- [ ] PG — migration 0013, `migrate.rs` 데이터 이전(id 매핑·봉투·chain 재계산·NOT NULL/UNIQUE), commit/append INSERT·decode 열 기반 전환, topic_store metadata
- [ ] 메모리 fake/conformance — 공유 suite에 durable-identity 시나리오 + batch() envelope, ledger suite scenario 1 확장
- [ ] Turso 최소 유지 — metadata JSON 왕복, decode 파싱, 트레이서 fixture
- [ ] xtask — `regen-golden` recorded-event family 확장, golden 재생성 실행·커밋
- [ ] 서버/웹 — `realtime_truth`·web routes의 event id 발급처 갱신, SSE 관련 테스트 파생(9.1 커밋 이후)
- [ ] 이 plan 상태 갱신 및 Implementation Notes 기록

**Acceptance Criteria:**
- Given `UuidV7Id`, when 프로세스를 재시작하고 이벤트를 발행하면, then 새 `event_id`가 기존 행의 id와 절대 충돌하지 않는다(UUIDv7 유일성).
- Given 같은 시드의 `FakeId` 2회, when 수열을 뽑으면, then 두 수열이 동일하고 사전식 단조 증가한다(결정성 테스트 통과).
- Given `EventHeader`에서 `event_id`(또는 `causation_id`)만 바꾸면, then `event_hash`가 달라진다(kernel 해시 테스트가 새 타입으로 통과).
- Given 기존 u64 id가 담긴 PG DB, when `migrate()`가 실행되면, then 모든 행에 하이픈 UUID text `event_id`(v5 결정 매핑)·`causation_id`=`correlation_id`=command_id가 채워지고 각 stream의 `event_hash`/`prev_hash`가 새 부호화로 처음부터 재계산되며, 재실행 시 아무 것도 바꾸지 않는다.
- Given commit된 batch, when PG와 메모리 fake로 `load_events`/`load_events_after_global`을 읽으면, then 돌려받은 header의 `event_id`·`causation_id`·`correlation_id`가 batch 조립값과 동일하다.
- Given `cargo xtask conformance`, when 실행하면, then 두 backend가 모두 통과하고 normalized transcript가 바이트 단위로 동일하며 `durable_identity:` 줄을 포함한다(티켓 verify).
- Given `cargo xtask regen-golden`, when 실행하면, then recorded-event family golden(7 event_hash + 대응 canonical/sha256, `ai_evidence_used` canonical 포함)이 재생성되고 payload-only golden은 바이트 무변경이다(티켓 verify "golden 재생성 완료").
- Given `--features turso`, when 빌드·`turso_tracer`를 실행하면, then 컴파일되고 트레이서가 green이다(계약 상속 없이).
- Given 전 작업, when `cargo xtask verify`를 돌리면, then 기존 gates가 모두 통과한다(golden mutant positive control 포함).

## Implementation Notes


### 완료 시점 기록 (2026-10-25)

- **payload-golden 바이트 변경 (계획 대비 이탈):** 계획은 "payload-only golden 무변경"이라 했으나 실제로는 `EvidenceUsed.used_event_ids`(Vec<Uuid text>)와 content id의 u64→UUID 전환으로 `ai_evidence_used`, `material_revised`, `topic_context_advanced`, `alignment_invalidated` 등 payload canonical golden도 바이트가 바뀌었다. payload에 event/content id가 문자열로 들어가는 이상 부호화 변경의 직접 파급이며, golden 전체가 새 부호화 기준으로 재생성되었다(모든 replay 테스트 green).
- **constitution golden은 test-local 재생성 유지:** `cargo xtask regen-golden`이 recorded-event family만 다루므로 `constitution_event_golden.rs`의 `IDEAPOT_REGEN_GOLDEN` env hook을 test-local 재생성 기제로 남기고 `#[allow(clippy::disallowed_methods)]`(fs::write)를 명시 허용했다. 나머지 6개 golden 테스트 파일의 임시 hook은 제거했다(항상 assert).
- **ai_session open-session envelope은 key.key:** `ai_session` 서비스의 open-session 경로는 명령 id로 `IdempotencyKey`의 `key` 값을 그대로 `causation_id`/`correlation_id`로 넣는다(command_id == key 규약).
- **xtask golden_dir 수정:** 기존 구현이 xtask 바이너리 위치에서 고정 3회 상향 탐색해, target dir이 repo 밖(/mnt/build/cargo)으로 재배치된 환경에서 `/mnt/crates/...` 에 쓰려 실패했다. `env!("CARGO_MANIFEST_DIR")` 기준으로 수정(재배치 불문 동작).
- **pg_access_upgrade 0010 시나리오:** 현재 commit adapter가 event_id/causation_id/correlation_id 열을 bind하므로 pre-0013 스키마에서 append가 실패한다. 시나리오 시작점(마이그레이션 9까지 적용 후)에서 0013과 동일한 `ADD COLUMN IF NOT EXISTS`(nullable) 3열을 사전 적용해 해결했다 — 이후 0013은 no-op.
- **매핑 계약 변경 (F5 패치, plan 본문 갱신):** 본래 계약은 v5 입력 `'{stream_id}:{legacy}'` 단일 형식이었으나, pre-patch 스키마가 (stream_id, stream_version)만 유일 강제해 같은 stream 내 legacy id 재사용이 실재 가능하다. 따라서 **모호한(같은 stream에서 반복되는) legacy id에 한해** v5 입력이 `'{stream_id}:{legacy}:{stream_version}'`로 확장된다(`legacy_event_uuid_at_position`). 비모호 id는 기존 `'{stream_id}:{legacy}'` 그대로 — 재실행 결정성 유지.
- **wire `durable_frame.json` golden:** 참조 코드가 없는(orphan) 파일이지만 새 직렬화(UUID 문자열)로 갱신해 두었다.
- **검증:** `cargo xtask regen-golden` 성공, `cargo xtask conformance` → "both backends passed; normalized transcripts identical", k3d PG(ideapot_test role, throwaway DB ideapot_smoke_22)에서 `cargo test -p ideapot-adapters --features pg -- --ignored` 전부 통과(신규 migration 시나리오 2건 포함, DB는 삭제), turso tracer 7/7, kernel/domain/application/wire/server/web/xtask 테스트·clippy -D warnings·fmt 전부 green. `cargo xtask verify`·compose e2e는 orchestrator 소관.

### Review patch pass 기록 (2026-10-25, reviewer gpt-6.1-sol — 5 high + 1 medium, 전부 수용·패치)

- **F1(high) legacy payload 재부호화:** migration이 metadata.event에서 이벤트를 재구성·upcast하고, 내장 event-id 참조(`used_event_ids` JSON 숫자 → v5 UUID 문자열, `migrate_legacy_event_refs`)를 이관한 뒤 canonical payload·metadata를 재생성해 chain을 재계산한다. 진짜 pre-patch 형상(수치 canonical UUID 부호화 payload + 숫자 used_event_ids)을 직접 INSERT하는 `pg_durable_identity_migration_reencodes_genuine_legacy_payloads` 추가(TopicOpened + EvidenceUsed).
- **F2(high) 제약 조건 항상 적용:** `pending == 0`이면 backfill 루프만 건너뛰고 SET NOT NULL 3열 + `idx_events_event_id` UNIQUE는 항상 실행. 신규 DB(빈 테이블)에서 3개 NOT NULL·unique index·중복 event_id 거부를 검증하는 `pg_durable_identity_migration_finalizes_constraints_on_fresh_database` 추가.
- **F3(high) 원자적 backfill:** backfill + 제약 설치가 단일 트랜잭션에서 실행(실패 시 전부 rollback, 재시작 시 재선택·성공). 2행 시나리오로 중간 실패 → 1행도 반영 안 됨 → 데이터 수리 후 재실행 성공을 검증하는 `pg_durable_identity_migration_is_atomic_across_failure_and_restart` 추가.
- **F4(high) ledger barrier:** backfill 트랜잭션이 stream 선택·tail 읽기 전에 `PG_ADVISORY_LEDGER_NS/BARRIER`(xact-scoped, 작성자와 동일 키)를 획득하고 commit까지 유지. migration-vs-append 완전 interleave는 비결정적이라 `pg_durable_identity_migration_waits_for_the_ledger_barrier`(barrier 보유 중 migrate 정지, 해제 후 완료)로 순서 속성을 고정.
- **F5(high) 중복 legacy id 사전 해소:** (stream_id, legacy_id) 반복을 SQL preflight로 먼저 찾고, 모호한 id는 `legacy_event_uuid_at_position(stream_id, legacy, stream_version)`(v5 입력에 stream position 포함)으로 충돌 없이 매핑 — unique index 생성에서 처음 발견되지 않는다. 재시작형 반복 id fixture `pg_durable_identity_migration_disambiguates_repeated_legacy_ids` 추가.
- **F6(medium) atdd_red:** ideapot-application의 atdd_red scaffold 4종 + feature는 green-phase 잔여물(항상-켜짐 영구 suite이 동일 시나리오를 커버, CI/xtask가 feature를 켠 적 없음, repo 관례상 green 후 삭제)로 판정해 **삭제**. `cargo check`(`--all-targets`) green.

## Plan Change Log

## Review Triage Log

## Design Notes

- **봉투의 위치 — 해시되는 `EventHeader` vs metadata JSON:** AD-7의 인과 봉투를 header의 필수 필드로 넣었다. 이유: (1) "모든 이벤트는 causation_id·correlation_id를 가진다"는 강제 형식이 struct 필수 필드로만 기계적으로 보장된다(metadata JSON은 깜빡할 수 있고 현재가 그 상태); (2) 내구 정체성(event_id)과 인과가 같은 해시 단위에 들어가 변조 증거가 된다(hash-once 규율); (3) 정의점이 kernel 한 곳이라 PG·메모리 fake·(미래) Turso가 같은 계약을 타입으로 공유한다. header 필드 추가는 이번 hash 이전과 같은 파동 안에서 일어나므로 추가 비용이 0이다. metadata JSON에는 재구성·디버깅용 사본을 유지한다(기존 패턴).
- **`causation_id`/`correlation_id`의 오늘 값:** 현재 유일한 발행자는 사용자/시스템 명령이고, append·commit 두 경로 모두 명령 id(`command_id` = `IdempotencyKey.key`)를 이미 보유한다. 그래서 두 필드에 명령 id를 넣는다 — 지금의 metadata 자리표시자와 같은 값이지만 해시되고 열에 내려오는 정본이 된다. 사건-원인(AD-3 반응)은 아직 기록자가 없고, 타입이 `Uuid`라 원인 사건 id도 그대로 담을 수 있다(종류 태그 없음 — AD-7이 단일 id "직접 원인이 된 이벤트·명령"으로 규정; 디버깅 용도의 종류 구분은 `command_id` 열과 `ProvenanceCausation.cause_event_ids`가 이미 담당). 사건-원인 첫 기록자가 생길 때 값 규칙을 그 스토리가 정한다.
- **기존 행 이전 — 읽기 폴백이 아니라 1회 재계산:** u64 id를 읽을 때 즉석 매핑하는 방식은 stored hash와 재계산 hash가 영구히 어긋나는 지뢰를 남기고, entry 7(해시-검증 리플레이)가 그 지뢰를 밟는다. 대신 migration이 (검증된 decode로 재구성한 header) × (결정적 v5 id)로 stream 전체 chain을 다시 계산해 덮어쓴다. sqlx migrator는 SQL-only이므로 Rust 단계는 이미 advisory lock을 잡는 `pg::migrate()` 안에 둔다(NOT NULL/UNIQUE도 backfill 후 Rust가 적용 — SQL 파일 사이에 Rust를 끼워 넣을 수 없다). legacy 폴백 decode 가지와 그 2개 ignored 테스트는 이 전환으로 삭제한다.
- **canonical UUID 부호화 — 텍스트(하이픈) 36자:** 16바이트 이진 대신 텍스트를 택한 이유: ID 규약이 저장 표기를 소문자 하이픈 text로 정하고 있어 저장·canonical·wire가 한 표기로 일치하면 감사·golden 해독이 쉬워진다. 이진 형태는 22바이트를 절약할 뿐 실제 열은 어차피 TEXT다.
- **`FakeId` 결정적 v7:** uuid crate의 `now_v7`는 시각 의존이라 결정성 테스트가 깨진다. 고정 48bit 밀리초 + counter를 남은 74bit에 big-endian으로 넣은 v7-형상 UUID를 `Builder`로 만든다 — 사전식 순서 = counter 순서라 기존 단조성 assert가 그대로 통과한다. 운영 `UuidV7Id`는 `now_v7`(유일성만 요구).
- **Turso 경계:** `EventHeader` 리터럴이 compile 오류를 내므로 turso decode는 새 필드를 metadata JSON에서 역직렬화해 채운다. 이는 타입 따라가기이지 계약 상속이 아니다 — conformance 참가·전용 열·정규화는 entry 5. turso의 `event_hash`는 `event_hash(&prev, &event.header)` 공용 함수라 새 부호화가 자동 반영된다.
- **wire 파급:** `RecordedEventWire.event_id`와 `cause_event_ids`가 JSON 숫자→문자열로 바뀐다. in-repo 소비자(server SSE·web)를 같은 변경으로 일괄 갱신하고 `WIRE_SCHEMA_VERSION`은 그대로 둔다(파일럿 전 단일 배포, 이중 형식 유지 비용이 더 큼).
- **9.1 레인과의 순서:** story 9.1이 같은 파일(crates/server·web·application services/tests)에 커밋 전 변경을 두고 있다. 구현 착수는 9.1의 커밋 이후로 제한하고, 충돌 시 9.1 본문을 정본으로 재배치한다.

## Verification

**Commands:**
- `cargo xtask regen-golden` -- expected: recorded-event family golden이 새 UUID/봉투로 재작성; `git diff`에서 payload-only golden(.input 포함) 무변경 확인
- `cargo test -p ideapot-kernel -p ideapot-domain` -- expected: canonical·hashchain·golden replay 전부 통과(새 벡터 기준)
- `cargo test -p ideapot-application` -- expected: 메모리 conformance(새 시나리오 포함)·determinism ports·FakeId 단조성 통과
- `cargo test -p ideapot-adapters --features pg --test pg_persistence_conformance -- --ignored --nocapture` (DATABASE_URL 또는 Docker) -- expected: 통과 + durable-identity 왕복, 데이터 이전 시나리오(legacy 행 seed → migrate → chain 재계산 일치) 포함
- `cargo test -p ideapot-adapters --features turso --test turso_tracer` -- expected: green(계약 상속 없음)
- `cargo xtask conformance` -- expected: `conformance: both backends passed; normalized transcripts identical` (티켓 verify)
- `cargo test -p ideapot-wire -p ideapot-server` / `cargo check --workspace --all-targets` -- expected: 통과·컴파일
- `cargo xtask verify` -- expected: ALL GUARDS PASSED(golden mutant positive control 포함)

**Manual checks (orchestrator가 implement 후 실행):**
- 기존(구 인코딩) 데이터가 있는 개발 DB에서 서버 기동 → `migrate()` 로그로 backfill 행 수·chain 재계열 stream 수 확인 → 앱 정상 동작(토픽 열기·댓글·AI 질문 1건)
- 재기동 후 같은 시나리오 반복 → 새 event_id가 기존과 충돌하지 않는 것을 `events` 테이블에서 확인
