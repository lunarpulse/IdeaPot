---
title: '8.5 원문과 의존 본문의 실삭제를 저장소별로 확인한다'
type: 'feature'
ticket: '5'
created: '2026-12-17'
status: 'done'
baseline_revision: 'bf4d1707420f41809a0db032b2b8058df3701264'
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
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-audit-and-deletion/tickets.toml'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-audit-and-deletion/story-untitled-plan.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-audit-and-deletion/story-gitslack-plan.md'
warnings: ['oversized']
deferred: []
---

<intent-contract>

## Intent

**Problem:** 8.3·8.4는 삭제 요청 뒤 원문 모든 버전과 파생 본문을 `RemovalTargets`로 나열하고 읽기·재사용을 막았을 뿐, 저장소에서 본문을 지우지 않는다. `ContentStorePort`에는 삭제 동작이 없어 `topic_content`의 원문·AI 출력 본문이 그대로 남고, 어떤 저장소(메모리·PG·Turso)에서도 "지워졌다"를 확인할 수 없다. 지우는 도중 실패하면 어디까지 지웠는지 알 수 없고, 지운 본문을 읽는 경로(AI 세션 읽기, 공유 읽기)는 본문 부재를 오류로 처리해 세션 전체가 열리지 않을 수 있다.

**Approach:** 제거 대상 목록(8.3·8.4)의 모든 본문 참조를 `ContentEraserPort::erase`(한 트랜잭션, 멱등)로 저장소에서 지우고 ID만 가진 삭제 기록(`content_erasure`: 참조와 요청 원인 ID)을 남긴다. 서비스 `erase_requested`는 대상마다 지운 뒤 저장소를 다시 읽어 본문 부재와 삭제 기록을 확인한 경우에만 `Removed`로 보고하고, 실패·미삭제·읽기 불가는 닫힌 사유의 `Unconfirmed`로 남겨 재시도가 같은 결과에 이르게 한다. 삭제 기록이 있는 참조는 다시 쓰지 못하고(commit은 `Conflict`), AI 세션·공유 읽기는 지워진 답변을 이미 쓰는 "withheld" 본문으로 대체해 계속 읽힌다. AD-12 공용 삭제 conformance(메모리·PG·Turso 같은 transcript)와 저장소별 직접 검증이 장애 후 재시도와 ID 전용 감사 이력 보존을 고정한다. 선행: 8.3, 8.4, 2.6.

## Boundaries & Constraints

**Always:**

- **삭제 대상은 목록의 것만:** `RemovalTargets`가 낸 본문 참조(원문 각 버전의 제목·본문·위치·표지·참여 맥락·관찰 본문, 의존 AI 출력 본문)만 지운다. 무관한 자료·구성원이 쓴 질문·주장·인용 파생물·개정 사유·토픽 제목은 그대로다. 삭제 권한·요청 조건은 바꾸지 않는다(8.1).
- **확인은 저장소를 다시 읽어서:** `Removed`는 `get`이 없음을 답하고 `erased`가 그 참조를 이 요청 ID로 돌려줄 때만이다. 호출이 성공했다는 사실만으로 보고하지 않는다. 실패 사유는 닫힌 enum이며 본문·저장소 메시지를 담지 않는다.
- **멱등·재개:** 한 번에 한 대상(한 트랜잭션)씩 지운다. 중간 실패는 앞선 대상을 지운 채 뒤 대상을 `Unconfirmed`로 남기고, 재시도는 요청 이벤트에서 목록을 다시 도출해 같은 최종 상태에 이른다. 이미 지운 참조를 다시 지워도 첫 삭제 기록의 원인 ID가 남는다.
- **감사는 ID뿐:** ledger는 고치지 않는다(이벤트·해시 체인 불변). 삭제 기록은 참조와 원인 이벤트 ID만 담는다. 파일 첨부 메타데이터(`material_attachment`)와 blob 바이트는 이 이야기가 지우지 않고 `blob`으로 보고만 한다(8.6).
- **읽기는 계속된다:** 삭제 기록이 있는 turn 답변은 `ModelAnswer::withheld()` 본문으로, 질문은 빈 문자열로 세션 읽기에 실린다. 삭제 기록 없이 본문이 없으면 여전히 오류다. 공유·세션 요약 읽기는 withheld 출력의 본문을 읽지 않는다.
- **되살림 금지:** 삭제 기록이 있는 참조를 쓰는 commit은 `Conflict`이고 ledger는 변하지 않는다.

**Never:** 새 ledger 이벤트·필드·golden 변경, 완료·"삭제됨" 판정이나 표시(8.8·8.9), blob 바이트·첨부 메타데이터 삭제(8.6), 백업·복구 기록 재적용(8.7), 삭제 요청 권한·역할 확장, 서명 checkpoint·`verify-ledger`에 삭제 증거를 얹는 것, 본문을 대신하는 자리표시 행(삭제는 행 제거), 주장·반론·인용 파생물 삭제, 삭제 실행 시기를 정하는 스케줄러·daemon 추가(8.8·8.9가 정한다).

## I/O & Edge-Case Matrix

| 상태 | 동작 | 기대 결과 |
|---|---|---|
| 요청된 자료 M(두 버전), M으로 만든 답변·요약·Only-me 답변, 무관 자료 U와 그 출력, M을 인용한 주장 | `erase_requested` | 목록의 모든 본문이 저장소에서 사라지고 각 참조에 요청 ID의 삭제 기록. U·주장·질문·토픽 본문은 그대로 |
| 대상 둘을 지운 뒤 저장소가 실패 | 같은 요청의 한 번의 pass | 앞의 둘만 `Removed`, 나머지는 `Unconfirmed(EraseFailed)`이고 본문이 아직 저장소에 있다 |
| 저장소가 성공을 답하고 지우지 않음 / 삭제 기록을 못 읽음 / 확인 읽기가 실패 | pass | 각각 `StillStored` / `NoErasureRecord` / `Unreadable`, 어느 것도 `Removed`가 아니다 |
| 실패 뒤 재시도, 그리고 한 번 더 | pass | 첫 pass와 같은 대상 목록이 모두 `Removed`, 세 번째도 같은 보고 |
| 삭제 뒤 소유자·수신자·제3자 읽기 | 세션 읽기, 받은 공유, 작업대 읽기, 자료 읽기 | 바이트까지 삭제 전과 같고(withheld 답변·진행 상태), 무관 출력은 그대로 읽힌다 |
| 삭제된 참조를 쓰는 commit | commit | `Conflict`, ledger 불변 |
| 연결 자료(웹) 두 버전과 미채택 관찰 둘 | pass | 정규화 본문·표지·관찰 본문 모두 삭제 기록과 함께 사라지고, 인용 주장은 그대로이며 무관한 연결 자료는 읽힌다 |
| 트랜잭션 중간 DB 실패 (PG·Turso) | `erase` | 아무것도 지우지 않고 기록하지 않으며(롤백), 장애 해소 뒤 재시도는 같은 행 상태에 이른다 |

</intent-contract>

## Code Map

기준은 baseline `bf4d170`이다.

- `crates/application/src/ports/persistence.rs` -- `ContentStorePort`(읽기)는 그대로 두고 확장 trait `ContentEraserPort: ContentStorePort`(`erase(cause, refs)`, `erased(refs)`)와 `ErasedContent`를 더한다. 삭제 역할만 가진다.
- `crates/application/src/services/content_erasure.rs`(새) -- `erase_requested(store, &RemovalTargets) -> ErasureReport`. 대상별 `TargetState::{Removed, Unconfirmed(Unconfirmed)}`, 파일 blob은 `blob`으로 보고만 한다.
- `crates/application/src/ports/ai_session.rs` -- `TurnSlot`, `erased_turn_text`: 삭제 기록이 있는 turn 질문(빈 문자열)·답변(`ModelAnswer::withheld()` JSON)의 읽기 본문.
- `crates/application/src/testkit/commit_memory.rs`, `crates/adapters/src/{pg/topic_store.rs,turso/commit.rs,turso/topic_store.rs,turso/mod.rs}`, `migrations/0020_content_erasure.sql`, `migrations-turso/0009_content_erasure.sql` -- 세 저장소의 `erase`·`erased`, commit의 삭제 참조 거절, 세션 읽기의 삭제 기록 확인.
- `crates/application/src/services/sharing.rs` `content()` -- withheld 출력의 답변 본문을 읽지 않는다. `crates/web/src/sharing.rs` `session_sharing_content` -- withheld 요약의 본문·입력 제목을 읽지 않는다.
- `crates/application/src/testkit/conformance/persistence.rs`(`PersistenceHarness::content_eraser`), `.../persistence/material_deletion.rs`와 새 `material_deletion/erasure.rs` -- 실패 주입 저장소 `Faulty`, 의존 사본 시나리오와 연결 자료 시나리오 뒤의 삭제 pass(transcript가 세 backend에서 같다).
- 테스트: `crates/adapters/tests/{pg,turso}_persistence_conformance.rs`(저장소 직접 행 검증·트랜잭션 롤백), `crates/server/tests/material_deletion_access.rs`(삭제 뒤 세션·공유 읽기 바이트 불변).
- 건드리지 않는다: `RemovalTargets` 판정, `AiImpact`, ledger 코덱, 복구 기록 codec, `material_attachment`·`BlobStorePort`.

## Tasks & Acceptance

**구현 에이전트는 파일을 편집만 한다(CONVENTIONS `Delegated edits`): cargo·컴파일러·포매터·테스트를 실행하지 않는다.**

1. [x] **포트와 세 저장소.** `ContentEraserPort`, 메모리·PG·Turso `erase`/`erased`와 migration, commit의 삭제 참조 `Conflict`, 세션 읽기의 삭제 기록 대체. **Gate:** application·adapters 컴파일, clippy.
2. [x] **삭제 서비스.** `content_erasure.rs`의 `erase_requested`와 보고. **Gate:** application 컴파일.
3. [x] **읽기 경로.** 공유 `content()`와 web 세션 요약 읽기가 withheld 출력의 본문을 읽지 않는다. **Gate:** server 테스트(삭제 전 변경을 되돌리면 실패함을 확인).
4. [x] **공용 conformance와 저장소 직접 검증.** `material_deletion/erasure.rs`(실패 주입·재시도·감사·읽기·되살림 금지), PG·Turso 행 검증과 롤백, server 테스트 확장. **Gate:** 세 backend의 `material_deletion` 케이스(skip은 증거 아님), server 테스트.
5. [x] **기록.** `deferred-work.md`에 8.6·8.7·8.8·8.9·8.12 인계를 더한다.

**Acceptance Criteria:**

- **AC1 (저장소에서 사라짐): Given** 요청된 자료 M과 M으로 만든 AI 출력, 무관 자료 U. **When** 메모리·PG·Turso에서 `erase_requested`를 실행한다. **Then** 목록의 모든 본문 참조에서 `get`이 없음을 답하고 각각 요청 ID의 삭제 기록이 있으며, U와 구성원 본문은 그대로다(PG·Turso는 행 수로도 확인).
- **AC2 (미확인→재시도): Given** 중간 실패·무동작 삭제·기록 읽기 불가·확인 읽기 실패. **When** pass를 실행한다. **Then** 해당 대상은 `Unconfirmed`이고 본문은 그대로이며, 재시도와 그 반복은 모두 `Removed`로 같은 보고에 이른다.
- **AC3 (ID 전용 감사): Given** 삭제가 끝났다. **When** ledger와 요청 이벤트를 읽는다. **Then** 이벤트 열과 요청 원인 ID가 삭제 전과 같고 삭제 기록은 참조와 원인 ID만 가진다.
- **AC4 (읽기 지속·되살림 금지): Given** 삭제가 끝났다. **When** 소유자·수신자·제3자가 세션·공유·작업대·자료를 읽거나 삭제된 참조를 쓰려 한다. **Then** 읽기는 삭제 전과 같은 바이트이고 쓰기는 `Conflict`다.

## Implementation Notes

- Batch 1: `ContentEraserPort` is a separate trait, not a widening of `ContentStorePort`: ~40 test doubles implement the read trait and only the deleting role needs `erase`. `erased` lives on the eraser too, so the services that only read (`sharing`, web) never ask the store whether a body was erased; they never read a withheld output's body instead. `erase` deletes the rows and inserts the erasure record in one transaction (PG `DELETE` + `INSERT … ON CONFLICT DO NOTHING`; Turso `BEGIN IMMEDIATE` under the commit barrier). A commit that writes a recorded reference is a `Conflict` (PG checks inside its transaction, Turso inside the IMMEDIATE commit transaction, memory under the state lock). The AI session read substitutes `erased_turn_text` only for a turn's question and answer, for a reference that has a record.
- Batch 2: `erase_requested` takes the already derived `RemovalTargets`, so a retry runs `RemovalTargets::trace` again from the ledger and sessions, which still list the same targets after the bodies are gone (the trace reads ids only). The report is per target; a file's `blob` is reported as held, never touched.
- Batch 3: sharing `content()` now builds the session `source` before rendering and skips reading a withheld Turn/Summary answer; the web summary read does the same with an early `AiImpact`. Without these the summary read answered `unavailable` for any session with an erased summary (verified by reverting the web change: the server test fails with a 500).
- Batch 4: conformance `erasure.rs` is chained at the end of `dependent_copies` and `online_copies` so it reuses their fixtures; its transcript lines are compared across backends by `cargo xtask conformance`. PG and Turso get direct row tests (trigger on `BEFORE DELETE`) inside the existing `material_deletion` test functions.
- Batch 5 (review patches): the output bodies of a breadth/depth check, a claim draft and a wording suggestion are not `ModelAnswer` JSON, so their presenters failed with `Storage` on the substitute text. They now judge `impact.withholds` first (claim drafts, and the adoption check, before parsing; breadth/depth and wording fall back to an empty output only when the output is withheld and its body does not parse). The residual-copy scans (`pg_no_residual_copies`, `turso_no_residual_copies`) read every text, JSON and byte column of every table for the erased text. The implementation and the verification ran in the main session: no implementing subagent was launched (the review lenses ran as four read-only `omp -p` child processes).
- The erasure record names the first request that erased a reference. `Removed` accepts a record of any request: a reference shared by two requests' lists (an output made from two requested originals) would otherwise stay unconfirmed for the second one.
- Known limits: nothing in the product calls `erase_requested` yet; when it runs (daemon pass, retry control) is 8.8/8.9. `material_attachment` rows (blob key, digest, size) and blob bytes stay for 8.6. Ledger events keep ids, the attachment digest and a connector body digest (`body_sha256`); they are part of the hash chain and are not rewritten. Dead tuples and WAL in PG, and backups, are 8.7/8.8's. The topic-level erasure of a content id whose other versions are unlisted is not done: only listed references are removed.

## Plan Change Log

## Review Triage Log

### 2026-12-17 — Review pass
- verdicts: 20 findings — high 1, medium 1, low 13, false 5, maybe-false 0 (intent-alignment lens: descriptive, not counted; its one divergence was acted on, see the last row)
- findings:
  - `[low]` `[reject]` PG commit checks `content_erasure` then inserts, so a concurrent erase could slip a body back (blind) — a listed reference is one whose content a committed event already holds, so no commit writes it again while an erase of it runs; the stored-body insert of an existing reference is already a unique-key `Conflict`. A lock or trigger would add machinery for a state that cannot occur.
  - `[low]` `[reject]` `content_erasure` is not append-only protected (blind) — `topic_content` and every other table are equally unprotected by the adapter; protection is the database's privileges.
  - `[low]` `[reject]` The record has no timestamp (blind) — the request event in the ledger carries the time; the record is deliberately ids only.
  - `[low]` `[reject]` `erased()` and the confirming `get` are one query per reference (blind) — a rare operation over a few dozen references; a batched query would add per-backend SQL for no visible benefit.
  - `[false]` `[reject]` `erased_turn_text` swallows an encoding error with `unwrap_or_default` (blind) — `ModelAnswer` is strings, numbers and lists, which always encode; the empty string is unreachable.
  - `[false]` `[reject]` A withheld summary reads inputs in `sharing.rs` and is indistinguishable from an unavailable one in the web path (blind) — the loop only reads titles of materials without a request (`!deletion_requested`), and the web final pass sets `answer = Some(withheld)` with the reason for a withheld summary; `answer: None` happens only for an unavailable one.
  - `[low]` `[reject]` An erased reference and a duplicate content write are the same `Conflict` (blind) — both are refusals of a write that cannot succeed; no command writes a reference it did not just create.
  - `[false]` `[reject]` The `kept` list hard-codes ids and could silently stop covering what it claims (blind) — the scenario asserts every kept and removed reference is stored before the pass (`assert_all` before the first pass) and the control text is found by the residual scans.
  - `[low]` `[reject]` The server test is memory-only and ends on a negative assertion (blind) — it also asserts the byte equality of owner, shares and administrator reads before and after, and the Turso/PG session read path is the shared conformance's.
  - `[low]` `[patch]` The deferred-work note omits the listed-references-only limit and the unvalidated cause id; the plan frontmatter showed no lenses (blind) — both limits and the projection survey are now in `deferred-work.md`; the frontmatter is filled at finalization.
  - `[low]` `[reject]` `Removed` does not compare the record's cause with the request's (edge) — comparing would leave a reference shared by two requests' lists unconfirmed for the later one forever (the record keeps the first cause); recorded in Implementation Notes and `deferred-work.md`.
  - `[false]` `[reject]` A target with no references is `Removed` without a read (edge) — nothing is listed to confirm; a file's only stored text is its registration text, and its bytes are reported through `blob`.
  - `[low]` `[reject]` PG commit and erase can race (edge) — same as the first blind row.
  - `[low]` `[reject]` Two concurrent erases with overlapping references could deadlock (edge) — the references of a target come from one deterministic trace in one order, and a deadlock would end as `EraseFailed` and recover on retry.
  - `[low]` `[reject]` A shared Turn/Summary whose session no longer matches reads the body (edge) — the state is a corrupt share (its recorded session cannot be found), which fails closed with `Unavailable`.
  - `[medium]` `[patch]` Other readers of an erased body get an error, among them the claim-draft and wording readers (edge) — same root cause as the verification-gap finding below: patched there.
  - `[low]` `[reject]` The doc claim "this request's ID" in `erase_requested` does not match the code (edge) — same as the cause row above.
  - `[false]` `[reject]` A Turn's question is still read for a withheld share (edge) — the question is the member's own text; only an automatic question's question ref is erased, and those turns are not shareable.
  - `[high]` `[patch]` Erased outputs of a breadth/depth check, claim draft or wording suggestion fail their presenters with `Storage`, so an owner's session fails to open after an erasure (verification-gap) — patched: claim drafts and the adoption check judge `withholds` before parsing, breadth/depth and wording fall back only when withheld and unparseable; new `erased_outputs_of_every_purpose_still_read_as_withheld` (verified to fail with `Storage` on the unpatched code) reads the three presenters and the adoption refusal after `erase_requested`.
  - `[low]` `[reject]` The PG-specific checks are `#[ignore]` without Docker or `DATABASE_URL` (verification-gap, noted only) — the same pattern as every PG conformance test; the run command with `-- --ignored` is in the plan and was run.
- Intent-alignment lens: descriptive. It named the divergence that the diff shows no proof that projections, indexes and caches hold no copy: acted on with the survey in `deferred-work.md` and the `pg_no_residual_copies` / `turso_no_residual_copies` scans (every text, JSON and byte column of every table), which also fail if a later projection copies a body. The other divergences are by design and recorded: file bytes and attachment metadata (8.6), backups (8.7), completion judgment and a caller (8.8, 8.9), ledger digests.

## Auto Run Result

**Done.**
- **Scope:** the stored text of every listed removal target (an original's versions, a connector import's versions and observations, the AI outputs made from them) is now removed from the store itself, per backend, and confirmed by reading the store again.
- **Mechanism:** `ContentEraserPort::{erase, erased}` (memory, PG, Turso; PG migration 0020, Turso 0009) deletes the rows and writes a `content_erasure` record (reference, request id) in one transaction; commit refuses an erased reference; `erase_requested` reports per target `Removed` or a closed `Unconfirmed` reason and a retry reaches the same state; session and share reads show an erased answer as withheld.
- **Files changed:** application `ports/{persistence,ai_session,mod}.rs`, `services/{content_erasure(new),sharing,breadth_depth,claim_drafts,wording_clarification,mod}.rs`, `lib.rs`, `testkit/{commit_memory,conformance/persistence,conformance/persistence/material_deletion,.../material_deletion/erasure(new)}.rs`; adapters `pg/topic_store.rs`, `turso/{commit,topic_store,mod}.rs`; web `sharing.rs`; migrations `0020`/`0009`; tests `deletion_dependents.rs`, `material_deletion_access.rs`, `{pg,turso}_persistence_conformance.rs`; `deferred-work.md`.
- **Review breakdown:** patches 3 (1 high, 1 medium grouped with it, 1 low) plus the intent-alignment action; deferred 0; rejected 17 rows with reasons in the log.
- **Follow-up review recommended:** true. The high patch fixed three presenters and is pinned by a test that fails without it; the unverified risk is that automatic question and step outputs, whose readers use `.ok()` and the `revoked` guard, have no erasure fixture of their own.
- **Verification (after the last edit, `RUST_LOG=warn`, logs under `/tmp/b85`):** `cargo fmt --all -- --check` exit 0; `cargo clippy -p ideapot-application -p ideapot-adapters -p ideapot-domain -p ideapot-wire -p ideapot-web -p ideapot-server --features ideapot-adapters/pg,ideapot-adapters/turso,ideapot-web/server,ideapot-server/server --all-targets -- -D warnings` exit 0; `cargo test -p ideapot-application -p ideapot-domain -p ideapot-wire --no-fail-fast` exit 0 (2786 passed, 0 failed); `cargo test -p ideapot-web --features server` exit 0 (1566 passed); `cargo test -p ideapot-adapters --features turso,pg --test turso_persistence_conformance --test pg_persistence_conformance -- --include-ignored` exit 0 (turso 14, pg 5 passed, including the material-deletion erasure scenarios, the row and rollback tests and the residual-copy scans on PostgreSQL 18.6); `cargo test -p ideapot-server --features server --no-fail-fast` exit 0 (172 passed); the `material_deletion` transcripts of the three backends (`IDEAPOT_CONFORMANCE_REPORT`) are byte-identical (sha256 `7032287b…20f5f`, 11 `material_erasure_*` lines); `cargo xtask verify` exit 0 (ALL GUARDS PASSED).
- **Residual risks:** nothing in the product calls `erase_requested` yet (8.8, 8.9); file bytes, `material_attachment` rows, backups, PG dead tuples and WAL, and the digests held by ledger events remain; the presenters' fallback gives zero numbers for an erased wording suggestion; no e2e or browser run; the review lenses were `omp -p` children, and the implementation ran in the main session without an implementing subagent.

## Design Notes

**삭제 기록은 되살림 금지와 읽기 구분을 위한 최소 ID 행이다.** 본문을 자리표시 문자열로 덮어쓰면 "지워졌다"를 행 부재로 확인할 수 없고, 기록 없이 본문이 없는 경우(손상)와 지운 경우를 읽기가 구분할 수 없다. 그래서 행은 지우고 `content_erasure`(참조, 원인 ID)만 남긴다. 세션 읽기는 기록이 있을 때만 대체 본문을 쓰고, 기록이 없으면 이전처럼 오류다.

**지운 답변이 읽힐 때의 본문.** 모든 소비자(`routes.rs`, `reuse_candidates`, `claim_drafts` 등)는 저장된 답변을 `ModelAnswer` JSON으로 읽는다. 그래서 삭제된 답변의 읽기 본문은 withheld 판정이 이미 쓰는 `ModelAnswer::withheld()`이고, 소비자의 변경 없이 withheld 판정이 보이는 내용을 정한다.

## Verification

A8에 따라 원래 종료 코드·run-owned 로그(`/tmp/b85`)를 남긴다.

- `cargo test -p ideapot-application --test persistence_conformance material_deletion`; `cargo test -p ideapot-adapters --features turso --test turso_persistence_conformance material_deletion content_erasure`; `cargo test -p ideapot-adapters --features pg --test pg_persistence_conformance material_deletion -- --ignored`; `cargo test -p ideapot-server --features server --test material_deletion_access`.
- `cargo test -p ideapot-application -p ideapot-domain -p ideapot-wire --no-fail-fast`; `cargo test -p ideapot-web --features server`.
- `cargo fmt --all -- --check`; clippy(`-D warnings`, adapters `pg,turso`, web·server `server`); 끝으로 `cargo xtask verify`.
