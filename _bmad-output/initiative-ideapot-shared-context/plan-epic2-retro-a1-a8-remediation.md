---
title: 'Epic 2 회고 A1–A8 교정'
type: 'bugfix'
ticket: ''
created: '2026-10-27'
status: 'built'
baseline_revision: '3aa9e26b4b914c8f293905c351a69f466c08761b'
route: 'full'
route_source: 'pinned'
risk: 'high'
review: 'thorough'
review_source: 'pinned'
lenses_ran: ['blind-hunter', 'edge-case-hunter', 'verification-gap', 'intent-alignment']
review_loop_iteration: 0
context:
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-backend-parity/epic-backend-parity-retrospective.md'
---

<frozen-after-approval reason="human-owned intent — do not modify unless human renegotiates">

## Intent

**Problem:** 에픽 2 회고(`rejected`)의 결함은 세 가지다. legacy PG 근거 참조가 다른 UUID로 이관되고(F1), TopicMember 영수증에 숫자 `event_id`가 남아 replay가 실패한다(F2). 초기 Turso 파일에는 upgrade 경로가 없다(F3). 또한 Turso 변조·만료 회귀(F4/F5), ignored migration CI(F6), 빌드 절차(F8–F11)에 검증 공백이 있다.

**Approach:** PG와 Turso가 공유하는 legacy identity 계획기로 원본 event identity를 보존한다. 이를 근거로 참조·영수증·Turso 구형 파일을 원자적으로 이관하고, 빠진 회귀·CI·빌드 gate를 추가한다.

## Boundaries & Constraints

**Always:**
- 사용자 결정(2026-10-27): A1–A8을 모두 이번에 진행한다. 초기 Turso 파일은 보존·이관을 지원한다.
- pre-2.2 PostgreSQL 데이터에는 보존 대상이 없다. 기이관 DB의 참조 복구는 범위 밖이며, 합성 legacy DB로 검증한다.
- `legacy_event_uuid*` 공식과 namespace는 바이트 단위로 유지한다.
- 판별할 수 없는 참조는 거부하고 transaction 전체를 rollback한다. 각 backend의 기존 직렬화 lock이나 transaction 안에서 수행한다.
- 영수증은 현재 `MembershipResult` 직렬화와 같은 바이트로 다시 쓴다. 재실행은 no-op이다.

**Never:**
- 임의 UUID로 대체하지 않는다.
- DB 파일이나 행을 자동으로 삭제·reset하지 않는다.
- reader의 엄격한 UUID 검증과 hash/link 검증을 완화하지 않는다.
- 저장된 cursor token은 재부호화하지 않는다. runtime key를 migration이 알지 못하기 때문이다.
- 기존 SQL migration 파일은 수정하지 않는다.
- 제품 기능은 바꾸지 않는다.

## I/O & Edge-Case Matrix

| Scenario | Input / State | Expected Output / Behavior | Error Handling |
|----------|--------------|---------------------------|----------------|
| cross-stream 참조 | session의 `EvidenceUsed`가 topic event의 legacy id 5를 참조 | 참조가 topic row의 실제 이관 `event_id`가 됨 | 오류 없음 |
| 같은 batch 참조 | 참조 대상이 같은 `command_id`의 더 뒤 sequence | 그 row의 `event_id`로 해석 | 오류 없음 |
| 이후 batch 동일 id | 같은 legacy id가 참조 row보다 뒤의 다른 batch에도 있음 | 뒤 row는 후보에서 제외되고 유일하게 해석 | 오류 없음 |
| 모호한 참조 | 앞선 후보가 2개 이상 | 이관 실패, DB 불변 | stream·sequence·값·후보 sequence를 담은 오류 |
| 해석 불가 참조 | 후보 0개 | 이관 실패, DB 불변 | 명확한 오류 |
| legacy 영수증 | TopicMember receipt의 `event_id`가 숫자 | UUID로 재기록, 같은 key/digest replay 성공 | event가 1개가 아니거나 id가 불일치하면 실패 |
| 기이관 PG의 숫자 영수증 | event는 UUID, receipt는 숫자 | `legacy_event_uuid*` 일치를 검증한 뒤 재기록 | 불일치 시 실패 |
| 초기 Turso 파일 | `metadata.event_id`가 숫자, 구 payload·hash | `migrate`가 identity·payload·hash·영수증을 이관하고 reader·topic store가 정상 동작 | 실패 시 rollback, 원본 유지 |
| 현재 형식 재실행 | legacy row 없음 | 변경 없음 | 오류 없음 |

</frozen-after-approval>

## Code Map

- `crates/adapters/src/pg/migrate.rs:19-108,135-357`
  - 현재 namespace·mapping 함수가 있다.
  - 결함: 참조를 포함 stream 기준으로 매핑한다(`:86-108`, 호출 `:294-297`).
  - per-stream 재부호화·hash loop와 barrier lock(`:148-153`)이 있다.
  - NOT NULL/UNIQUE finalization(`:359-372`)은 보존한다.
- legacy id 의미
  - 프로세스 지역 `AtomicU64` 카운터라 재시작하면 다시 0부터 센다. 그래서 stream 간이나 stream 안에서도 중복될 수 있다.
  - metadata에 `event_id`가 없으면 `stream_version`으로 fallback한다.
  - 참조 생산자: `context_assembler.rs:185-199,340-385`.
  - 현재 질문 id는 같은 batch의 `QuestionAnswered`를 가리킨다(24a3fa50 `ai_session.rs:320-374,505-521`).
  - `used_event_ids`는 `EvidenceUsed`와 중첩 `generation` 안에만 있다.
- `crates/application/src/services/topic_membership.rs:36-41,84-91`
  - `MembershipResult{topic_id, member_id, event_id}`는 receipt를 바로 역직렬화한다.
  - event 1개 batch이며 `command_type="TopicMember"`, `scope_marker=topic_id`다.
  - event id를 가진 유일한 저장 result다.
  - CLI seed는 고정 `command_id`로 replay한다(`crates/cli/src/main.rs:638-690`).
- `command_idempotency`
  - PG: `sequence_numbers BIGINT[]`, `result_bytes BYTEA` (`migrations/0008`).
  - Turso: `sequence_numbers` JSON text, `result_bytes BLOB` (`migrations-turso/0001`).
- Turso 초기 형식(f003219 `turso/commit.rs:138-146`)
  - metadata: `{event, event_id:<u64>, causation_id/correlation_id:<key>, recorded_at_micros:true}`.
  - payload는 구 canonical, hash는 구 header 기준이다. Turso에는 identity 컬럼이 없다.
- Turso 현재 경로
  - `turso/mod.rs:28-55`의 `migrate`는 DDL과 attribution backfill만 한다. upgrade는 backfill 전에 넣는다.
  - `turso/ledger.rs:36-82`의 `decode`는 UUID 문자열과 payload 재정규화 일치를 요구한다.
  - `turso/ledger_writer.rs:80-101,143,172`: metadata·hash 생성 방식.
  - `turso/commit.rs:182-197,444-454`: receipt 저장 형식.
- 테스트 helper
  - `tests/support/mod.rs:66-135`: `start_pg_and_migrate`.
  - `tests/pg_ledger.rs`
    - helper: `regress_to_legacy_row` `:550-570`, `legacy_canonical` `:798`, `insert_legacy_row` `:~880`.
    - 잘못된 oracle `:943-1057`: session 기준 기대값이며, 6은 source가 없다.
  - Turso helper
    - `tests/turso_tracer.rs`: `FileDb` `:13-48`, `scalar` `:104-123`.
    - `tests/turso_persistence_conformance.rs`: `UpgradeDb` `:310-337`.
- Turso 변조·만료
  - `TursoTopicStore::topic_access_snapshot` `:805-832` → catch-up `:59-86` → `decode_rebuild_row` `:558-600`.
  - checkpoint 위치: `projection_state_versions('topic_projection')`.
  - PG 기준: `tests/pg_workbench.rs:684-1147`.
  - `TursoSessions::issue/resolve(now_micros)`, 조건 `expires_at > ?` (`turso/accounts.rs:157-241`).
- CI·문서
  - `.github/workflows/ci.yml:84-114`의 conformance job에 PG 18.6 service가 있다.
  - `pg_ledger`는 테스트별 DB를, `pg_access_upgrade`는 테스트별 schema를 쓴다.
  - 관련 문서: `README.md:815-830`.
  - `cargo test --workspace`는 CLI feature 통합으로 Turso 테스트를 실행한다.
- 빌드 절차
  - project override 위치: `_bmad/custom/bmad-build.toml`, `_bmad/custom/bmad-build-auto.toml`.
  - 사용할 key: `[workflow] persistent_facts`, `activation_steps_append`, `on_complete`(oneshot 제외).
  - 생성 render나 skill 원본은 수정하지 않는다.

## Tasks & Acceptance

**Execution:**
- [x] `crates/adapters/src/legacy_identity.rs`, `src/lib.rs` -- namespace와 두 mapping 함수를 그대로 옮긴다. 공유 계획기와 영수증 변환을 추가하고, 정확한 계약은 Design Notes를 따른다 -- 두 backend가 같은 판정을 쓰게 한다.
- [x] `crates/adapters/src/pg/migrate.rs` -- 두 pass로 바꾼다. 모든 pending row로 계획을 세우고 stream별로 재부호화·hash한 뒤, 같은 tx에서 영수증 pass를 매번 실행한다 -- A1/A2.
- [x] `crates/adapters/tests/pg_ledger.rs` -- oracle을 원본 stream 기준으로 고친다. cross-stream, 같은 batch, 이후 batch, 모호·해석 불가 rollback, 영수증 변환·replay, 기이관 receipt, 재실행 바이트 불변 테스트를 추가한다. import 경로도 바꾼다 -- A1/A2 회귀.
- [x] `crates/adapters/src/turso/mod.rs` (+ 필요하면 `turso/legacy_upgrade.rs`) -- `migrate` 안에서 DDL 뒤, attribution 전에 단일 `BEGIN IMMEDIATE` upgrade를 수행한다 -- A3.
- [x] `crates/adapters/tests/turso_persistence_conformance.rs` -- f003219 형식 fixture를 만든다. migrate 후 decode·topic read·replay, rollback, 재실행 불변을 검증한다 -- A3.
- [x] `crates/adapters/tests/turso_tracer.rs` -- checkpoint를 늦춘 상태의 hash·link·payload 변조를 거부하는지 검증한다. 실패 시 projection row·version 보존과 복구 후 baseline 일치도 본다. `TursoSessions`는 E−1 유효, E/E+1 무효다 -- A4/A5.
- [x] `.github/workflows/ci.yml`, `README.md` -- conformance job에 `pg_ledger`·`pg_access_upgrade` ignored 실행을 추가하고 문서를 맞춘다 -- A6.
- [x] `_bmad/custom/bmad-build.toml`, `_bmad/custom/bmad-build-auto.toml` -- 다음을 사실과 단계로 넣는다: 정규 40자 baseline, 검토 파일의 commit 완결성 gate, `cargo metadata` 식별자, 원 exit 보존, 단계별 상태·경과·로그 분리, ambient debug·asset·소유 임시 target 사전 점검 -- A7/A8.

**Acceptance Criteria:**
- Given 수정 전 코드, when 새 A1/A2 PG 테스트를 실행하면, then 실패해야 한다. 수정 후에는 모두 통과한다.
- Given legacy PG DB의 seed TopicMember receipt, when migrate한 뒤 실제 CLI seed를 다시 실행하면, then 성공하고 기록이 늘지 않는다.
- Given f003219 형식 Turso 파일, when 실제 CLI `migrate`를 실행하면, then 원본 이벤트를 현재 reader로 읽고 topic 화면 데이터를 조회할 수 있다.
- Given 수정된 CI 명령, when 로컬 PG 18.6에서 실행하면, then exit 0이다. hosted 실행 증거는 원격 지정 후 확보한다.
- Given override, when `resolve_customization.py`를 실행하면, then 두 skill에 A7/A8 항목이 나타난다.

## Implementation Notes

- A1–A6은 implementer가, A7/A8 override는 별도 agent가 작성했다. 두 skill 모두 `resolve_customization.py`에서 persistent_facts 7개, activation append 1개, `on_complete`가 해석됐다.
- `_bmad/`은 루트 `.gitignore:32`("AI frameworks not tracked")에 따라 추적하지 않는다. 그래서 A7/A8 override는 이 checkout의 BMad 설치와 같은 수명을 가진 로컬 설정이며 commit 대상이 아니다.
- 셸 환경에 `RUST_LOG=debug`, `CARGO_TARGET_DIR=/tmp/gate28`가 남아 있었다. orchestrator gate는 `RUST_LOG`를 해제한 run-owned 로그(`/tmp/ideapot-retro-gates-run*`)로 실행했다.
- 첫 PG gate 실패(`PoolTimedOut`)는 implementer 소유 컨테이너가 종료된 탓이었다. 새 run-owned `postgres:18.6` 컨테이너에서 재실행했다.
- Pass 1 patch 11건을 반영한 뒤 orchestrator gate(`/tmp/ideapot-retro-gates-run3`, `pipefail`)를 실행했다.
  - `fmt` 0 (1s), `clippy` 0 (19s), `cargo test --workspace` 0 (391s).
  - PG 18.6 ignored `pg_ledger` 22·`pg_access_upgrade` 3·`pg_workbench` 2, exit 0 (20s).
  - `cargo xtask conformance` 0 (86s): 세 backend의 정규화 transcript가 동일하다.
  - legacy_identity 단위 테스트 8개와 A3/A4/A5 Turso 테스트 4개가 실행·통과했다. I/O matrix의 모든 행에 실행된 테스트가 대응한다.
- 실패-before: baseline worktree에서 새 A1/A2 PG 테스트 5개와 A3 Turso upgrade 테스트 1개를 실행했다. import만 baseline 경로로 바꿨고, 모두 행위 단정 실패(exit 101)였다.
  - 잘못된 참조 UUID, 숫자 receipt 미재기록, 모호·해석 불가 참조 미거부, Turso reader의 정수 id 거부가 확인됐다.
- 실제 CLI smoke(PG 18.6): seed 후 events/receipt를 pre-2.2 형태로 되돌렸다.
  - 재seed는 `topic membership unavailable`(F2 재현)으로 실패했다.
  - `migrate` 후 NULL id·숫자 receipt가 0이 됐다.
  - 재seed는 exit 0, event 3개 불변이며 seed JSON 출력이 첫 seed와 동일했다.
- 실제 CLI smoke(Turso): f003219 형식 파일(event 5개 int id, 숫자 receipt)에 CLI `migrate`를 실행했다.
  - 실행 후 모두 UUID 문자열이 됐다.
  - 두 upgraded topic stream에서 `admin topic-member admit`(hash 검증 catch-up과 commit) 모두 exit 0이었다.
  - 재`migrate`는 exit 0이었다.
  - 파일 생성용 임시 테스트는 smoke 후 제거했다.

## Plan Change Log

## Review Triage Log

### Pass 1 (lenses: blind-hunter, edge-case-hunter, verification-gap, intent-alignment + 보조 Sonnet docs/CI)

Counts: high 0 · medium 3 · low 12 · false 2 · maybe-false 0 · out-of-scope reject 3.

| Finding | Verdict | Route | Evidence |
| --- | --- | --- | --- |
| E1 참조 row 자신이 후보(같은 `command_id`) | medium | patch | 카운터 재시작으로 자기 legacy id가 참조값과 같으면 정상 데이터가 거짓 모호성으로 거부된다. 자기 index를 제외한다. |
| VG1 다중 stream hash chain 미검증(PG·Turso) | medium | patch | Turso fixture는 단일 stream이고, PG 다중 stream 테스트는 `load_events`(hash 미검증)만 쓴다. reset 제거 회귀가 통과된다. |
| I4 A4 보존 단정이 빈 projection 기준 | medium | patch | count 0을 그대로 확인하므로 실패 시 row 삭제 회귀를 놓친다. lag checkpoint와 비어 있지 않은 row로 바꾼다. |
| B7 Turso 경로의 cross-stream·기이관 receipt 미검증 | low | patch | VG1 fixture 확장에 cross-stream 참조를 포함한다. 판정 로직은 공유 planner 단위 테스트가 검증한다. |
| B6 receipt `_at_position`·0개·malformed 분기 미검증 | low | patch | 분기가 실재하고 테스트가 없다. 단위 테스트를 추가한다. |
| B11/I3 Turso doc comment가 "파일 불변"이라고 과장 | low | patch | DDL은 upgrade 전에 별도로 적용된다. README의 "rows unchanged"가 정확하다. |
| B10 Turso parse 오류에 column·sequence 없음 | low | patch | `legacy_upgrade.rs:76,78,184`. 직접 정정 가능하다. |
| L1/B9 CI·README가 `pg_access_upgrade`를 0015로만 설명 | low | patch | 0010 테스트도 실행한다. |
| L3 README 예시에 `DATABASE_URL` 누락 | low | patch | 없으면 `pg_access_upgrade`가 panic한다. |
| L4 override 주석 "oneshot에서 on_complete 생략" 부정확 | low | patch | bmad-build oneshot step이 `on_complete`를 render한다. |
| B3 A8 feature 사실 불완전(anchoring/render/llm) | low | patch | `crates/adapters/Cargo.toml` `required-features`. |
| B8 Turso upgrade가 legacy payload와 metadata 일치를 검증하지 않음 | low | reject | 불일치 spike 파일은 가설일 뿐이다(f003219 tracer는 임시 파일). PG 2.2 backfill과 같은 승인된 설계다. 수정하려면 legacy canonical 비교기를 새로 만들어야 한다. 최종 보고에 한계로 명시한다. |
| B5 매 migrate 전체 receipt/event 재스캔·IMMEDIATE lock | low | reject | dev 파일 규모에서 무시 가능하다. attribution backfill도 이미 전체 스캔한다. 수정에는 분기 추가가 필요하다. |
| B13 테스트의 `set_var("CURSOR_KEY")` | low | reject | edition 2021이며 같은 값을 설정한다. server 테스트에 기존 동일 패턴이 있다. 수정에는 공개 생성자 추가가 필요하다. |
| B12 legacy canonical fixture 중복 | low | reject | 테스트 helper 중복이며 공유 모듈은 직접 정정을 넘는다. |
| B4 두 override 사실 중복 | low | reject | drift 위험은 낮고, `file:` 분리는 구조 변경이다. |
| B1/I6 override가 gitignore됨 | low | reject | 저장소 정책(`.gitignore:32`)상 BMad 설치 자체가 로컬이다. 이후 세션은 같은 설치에서 override를 읽는다. |
| I2 PG replay가 handler 대신 `lookup_idempotent`+역직렬화 | low | reject | handler replay는 같은 바이트의 역직렬화다. 실제 CLI seed 재실행은 orchestrator smoke로 검증한다. |
| B2 전체 clean worktree gate가 deadlock | false | reject | step-01이 시작 시 dirty tree에서 HALT한다. build-auto skill 자체 finalization도 clean working copy를 요구한다. |
| I6b bmad-build gate의 조건부 commit | false | reject | AGENTS.md "commit only when explicitly requested"와 일치하며, 미commit 파일 목록 보고와 `done` 금지를 강제한다. |
| E2/I1 기이관 PG 참조 미복구 | — | reject (out of scope) | frozen Boundaries: "기이관 DB의 참조 복구는 범위 밖". |
| I5 hosted CI 증거 없음 | — | reject (out of scope) | intent 목록 밖(F7). 별도 수락 단계로 추적한다. |
| L2 README `PGDATABASE` 문장 부정확 | low | defer | 이번 변경 이전부터 있던 문장이다. |

## Design Notes

공유 계약(`pub(crate)`, 오류는 `String`):

```rust
struct LegacyEventRow { sequence_number: i64, stream_id: Uuid, stream_version: u64,
  command_id: Uuid, metadata: Value, event_id: Option<Uuid>,
  causation_id: Option<Uuid>, correlation_id: Option<Uuid> }
fn plan_legacy_identity(rows: Vec<LegacyEventRow>) -> Result<Vec<PlannedEvent>, String>;
struct PlannedEvent { sequence_number: i64, event_id: Uuid, causation_id: Uuid,
  correlation_id: Uuid, metadata: Value /* ids+참조 반영 */, legacy_id: Option<u64> }
fn migrate_membership_receipt(bytes: &[u8], committed: &[ReceiptEvent]) -> Result<Option<Vec<u8>>, String>;
struct ReceiptEvent { event_id: Uuid, stream_id: Uuid, stream_version: u64, legacy_id: Option<u64> }
```

- pending row는 `event_id`가 `None`인 row다.
- `legacy_id`는 숫자 `metadata.event_id`, 그것이 없거나 null이면 `stream_version`이다. 다른 값이면 오류다.
- stream 안에서 반복되는 id는 `_at_position`으로 매핑한다.
- causation/correlation 우선순위: 컬럼 → metadata의 UUID 문자열 → `command_id`.
- 참조 n의 후보는 같은 `legacy_id`를 가진 pending row다. 그중 `sequence_number < r`이거나 `command_id`가 같은 row만 남긴다. 정확히 1개일 때만 매핑한다.
- 영수증은 committed event가 정확히 1개여야 한다.
  - `legacy_id`가 있으면 그 값과 같아야 한다.
  - 없으면 `event_id`가 `legacy_event_uuid(stream,n)` 또는 `legacy_event_uuid_at_position(stream,n,version)` 중 하나와 같아야 한다.
  - 이미 UUID인 영수증은 `None`(변경 없음)이다.

## Verification

**Commands:** (exit는 `pipefail`로 원 명령 기준. 경과·상태·log 경로를 단계별로 기록)
- `cargo fmt --check` -- exit 0
- `cargo clippy --workspace --all-targets --features ideapot-adapters/pg -- -D warnings` -- exit 0
- `cargo test --workspace` -- exit 0. 새 Turso 테스트를 포함한다.
- `DATABASE_URL=… cargo test -p ideapot-adapters --features pg --test pg_ledger --test pg_access_upgrade --test pg_workbench -- --ignored` -- exit 0. PG 18.6 기준이다.
- `cargo xtask conformance` -- exit 0

**Manual checks:**
- legacy PG DB에서 실제 CLI로 migrate한 뒤 seed를 재실행한다.
- f003219 형식 Turso 파일에서 실제 CLI로 migrate한 뒤 실제 read를 수행한다.
