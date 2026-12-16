---
title: '운영자가 검증 명령으로 변조 위치와 검증 범위를 확인한다'
type: 'feature'
ticket: '10'
created: '2026-12-16'
status: 'done'
baseline_revision: '20a00f45f9410cdeda4d1a22f486ed4aa8af4944'
route: 'full'
route_source: 'pinned'
risk: 'high'
review: 'quick'
review_source: 'pinned'
lenses_ran: ['quick']
review_loop_iteration: 1
followup_review_recommended: false
context: ['{project-root}/CONVENTIONS.md']
warnings: ['oversized']
deferred: []
---

<intent-contract>

## Intent

**Problem:** 8.2 proves who signed a list of stream tails, not that today's ledger still contains the history those tails commit to. A database can contain an internally consistent replacement chain.

**Approach:** `ideapot-cli checkpoint verify-ledger --input FILE --ledger-id UUID --trust-dir DIR [--previous FILE]` authenticates the externally retained v1 file, then verifies one read-only ledger snapshot against it. Keep `checkpoint verify` offline and unchanged. D57 supplies the trust boundary; AD-12 requires one observable contract across PostgreSQL and Turso.

## Boundaries & Constraints

**Always:** Expected ledger ID and public-key trust directory come from the operator, not the DB/file. Authenticate before connecting, using 8.2's strict decoding, Ed25519 verification and key-day windows. “Last signature” means the supplied authenticated file, not a claim that no newer publication exists. If `--previous` is supplied, authenticate it independently against the same ledger and trust rules; require an earlier publication day and nondecreasing cutoff (equal cutoff allowed). Use the independently retained preceding day's file in routine operation; without it no rollback/freshness check is possible. This closes the cutoff-regression handoff without online discovery.

**Never:** Change canonical bytes, v1 format, writers, signing, store, receipt or retention policy. No new content hash, content/blob/projection reads, private key, repair, migrations, publishing or network fetch of checkpoints. AD-4/D57: output only allowlisted fields; no event bytes, metadata, actors, IDs other than the diagnostic stream UUID, hashes (including tails/fingerprints), paths, SQL, URLs or underlying error text, even on malformed rows. No UI or deletion assertion: 8.5 storage erasure, 8.6 blob versions, 8.7 restore/recovery durability and 8.8 completion remain separate. Not a restore gate, proof of pre-migration authenticity, global ordering signature or attestation of an unsigned suffix.

## I/O & Edge-Case Matrix

`C` = signed global cutoff; `H` = snapshot maximum global sequence (zero when empty). A success emits exactly one ASCII stdout line, `checkpoint verify-ledger: ok signed_through=C observed_through=H unattested_after=C unattested_through=H previous=checked|not_supplied` (substitute decimal values and one enum); stderr empty. `(C,H]` denotes observed positions strictly after C through H inclusive across **all** streams, not a count: sequence gaps are legal. `C=H` denotes an empty range. Suffix rows receive local integrity checks, never signature credit.

| State | Result |
|---|---|
| Empty signed set at 0 and empty DB / later new streams only | 0; `(0,0]` / `(0,H]`, respectively |
| Stream absent from file with a row at or before C / first row after C | Prefix mismatch at version 1 / allowed, wholly unattested |
| Signed stream absent, shortened, or crosses C before signed version | First missing expected version (1 for absent), even when H<C |
| Extra prefix row on a signed stream, gap, bad payload/link, inconsistent local suffix | First detectable version, not an inferred global sequence of a missing event |
| All rows locally valid; signed tail differs | Mismatch at signed stream version, **not** a guess at the originally edited event |
| Bad file/signature, wrong ledger, unknown/out-of-window key; unreadable DB | No location/range from untrusted or incomplete data; fail closed |

Failures emit no stdout; exactly one stderr line `checkpoint verify-ledger: FAIL invalid: reason=R` (exit 1), optionally followed **on that line** by ` stream=UUID version=N` only for a located mismatch. Stable reasons: `signature` (bad signature/untrusted or inactive key), `input` (invalid file/trust config/ledger binding), `regression` (previous day/order constraint), `ledger` (access/unlocatable malformed row), `boundary` (C not a commit boundary), `payload`, `chain`, `missing`, `unexpected`, `tail`. Usage errors use `checkpoint verify-ledger: FAIL usage: reason=usage`, exit 2. Do not echo rejected flags. Codes 3/4 remain publication-specific. No partial success or speculative range on failure.

</intent-contract>

## Code Map

- Initiative `epic-audit-and-deletion/{epic-audit-and-deletion.md,tickets.toml}`: 10 depends only on 2. `forge-ideapot-shared-context/decisions.md` D57/D58; `architecture-ideapot-shared-context/architecture-ideapot-shared-context.md` AD-2 atomic batch, AD-4 content separation, AD-12 adapter parity. Initiative `deferred-work.md`, “8.2 stream checkpoint”: share trust logic, compare actual chains and check cutoff regression. Do not conflate deletion handoffs with integrity evidence.
- `crates/application/src/checkpoint.rs`: `StreamCheckpoint` sorted UUID/version/tail rows and signed global cutoff; `SignedStreamCheckpoint::decode`, `signing_bytes`. `crates/adapters/src/signing_key.rs::verify_stream_checkpoint` binds expected ledger and trusted key before strict signature verification. `crates/cli/src/checkpoint.rs::Trust::{load,verify}` adds fingerprint filename and day-window checks. Share that implementation, not the display string of `Fail`. `crates/cli/src/checkpoint_store.rs` manages independent slots; not a ledger verifier.
- `crates/application/src/ports/ledger.rs::StreamCheckpointReadPort::read_stream_tails` only returns last stored rows. `LedgerReaderPort` decoded replay lacks stored chain evidence; neither is a verification oracle. `crates/adapters/src/ledger_codec.rs::{reconstruct_event,verify_reconstructed_event_payload}` re-derive canonical payload from typed stored metadata. `crates/kernel/src/hashchain.rs::{event_hash,genesis_prev_hash}` bind as-written header and payload, not upcast projections.
- `crates/adapters/src/pg/ledger.rs::{decode_recorded_row,decode_rebuild_row,ProjectionRebuildChain}`: authoritative identity columns, timestamp alias/precision and rebuild predecessor checks. `crates/adapters/src/turso/ledger.rs::{decode,checkpoint_rows}`: metadata identity, stored timestamp, canonical stream UUID, explicit read transaction. Preserve each backend's writer-compatible header reconstruction and reject invalid actor kinds rather than normalizing corrupted input to Human. Both tail readers implement cutoff/successor command-boundary semantics.
- `crates/cli/src/main.rs`: checkpoint dispatch before normal backend setup, `database_pool` reads `DATABASE_URL`. `checkpoint.rs::read_tails`: absent/`postgres` selects PG; `turso` requires `IDEAPOT_TURSO_DB_PATH` pointing to an existing migrated file; unknown `IDEAPOT_BACKEND` is usage. Share read-only backend selection, not write-oriented app startup. `docs/pilot-operations.md` Stream checkpoints distinguishes file verification from database comparison.

## Tasks & Acceptance

**Execution:** Finish each batch's gate before starting the next.

- [ ] **1 — Comparison contract (D57, AD-12).** In `crates/application/src/{checkpoint.rs,ports/ledger.rs}` introduce a narrow verification read port taking authenticated checkpoint data; return only typed positions or a classified mismatch. Implement a pure ordered fold shared by both adapters. Merge the sorted signed inventory with actual streams in UUID-byte order, rows in ascending global sequence within stream. Start each stream at version 1 and genesis; expect each next version exactly once. Compare the full membership and version of the prefix at `seq<=C` and its recomputed tail at the signed version, before processing any suffix. Report earliest **detectable** mismatch in this order: first missing expected version for a gap, offending version for a bad row, signed version for a locally consistent divergent prefix. Compare signed streams absent from rows even at EOF; never accept `H<C`. If no earlier located failure explains an invalid C, report `boundary`. Gate: in `crates/application/tests/checkpoint.rs`, cover merge extremes, zero, a multi-fault ordering fixture and two-pole `ledger_verification_two_pole_rejects_recomputed_prefix` (same signed input, clean vs locally valid different tail). Register that default-on test as new epic-8 Implemented Port evidence in `xtask/src/gates/mod.rs`; retain 8.2 signature evidence.
- [ ] **2 — Verified snapshot readers (AD-2, AD-12, D57).** In `crates/adapters/src/{ledger_codec.rs,pg/ledger.rs,turso/ledger.rs}` extract the row/link predicate used by PG rebuild; reuse it with both backends' actual decoded rows. Validate canonical payload, positive sequential version, 32-byte hashes, stored predecessor == preceding recomputed hash, stored hash == `event_hash(predecessor, as_written_header)`; advance only after equality. Identify row coordinates before content decoding; use fallible typed reads and sanitize errors. One snapshot for H, C boundary and ordered rows: PG read-only REPEATABLE READ before first SELECT; Turso one deferred read transaction on one connection. Reuse the 8.2 boundary predicate (zero or existing row whose next command differs/does not exist); defer generic boundary failure until localized prefix checks finish. No independent latest/tail call between pages. Cursor or bounded keyset pages on `(stream_id,sequence_number)`, no full-stream Vec, per-stream query loop, OFFSET or repeated scan from genesis. Bound process memory to checkpoint/trust input plus one fixed row page (or cursor row) and current predecessor, independent of event count. Release snapshot on all exits. Gate: same clean/mutated rows through both adapters, first/last row across page boundaries, pre/post concurrent batch snapshot never mixed; PG rebuild's existing integrity behavior retained.
- [ ] **3 — Operator process (D57/D58).** `crates/cli/src/{checkpoint.rs,main.rs}` add strict dispatch/usage and output above. Factor `Trust` for all consumers; carry classified failures rather than matching English messages. Open DB only after authenticating all supplied files; missing database/schema cannot be created/seeded. `crates/cli/tests/checkpoint.rs`: reuse `Sandbox`, `cli`, `batch`, trust/sign fixtures; add same subprocess matrix for real file-backed Turso and isolated migrated PG with testcontainers (explicit ignored Docker test), same expected output across both. Use separate synthetic DB copies, operator-held files unchanged, capture both channels and process status. Gate: all ACs below, including absence of sentinel payload/digests and no creation on missing Turso path; old offline `verify` still works without a DB.
- [ ] **4 — Operator handoff (D57, AD-4).** In `docs/pilot-operations.md` replace future-tense 8.10 text with a rehearsal for each backend: independently obtain signed file from expected external slot, pin ledger ID and trust directory, supply previous publication when available, run command and interpret fields, exits and limitations. On failure retain independent originals, investigate on a copy; do not re-sign the suspect DB as a fix. Gate: reproduce signed prefix, append, first localized failure and signature failure from documented invocation; no pilot evidence claimed from synthetic runs.

**Acceptance criteria** (same binary invocation on both DBs):

1. **Given** two signed streams at C, **when** the operator runs `verify-ledger` before and after appending to one stream and adding a new stream, **then** both exit 0, unchanged `signed_through`, initially empty and then exact `(C,H]` range. Given a valid empty checkpoint and empty ledger, when invoked, then all four numbers are zero.
2. **Given** one stored row with changed canonical payload but original reconstruction, **when** verified, **then** exit 1, `reason=payload` at its UUID/version. Given two broken streams, when verified, then only the first in the specified order appears.
3. **Given** a stream signed through v3 truncated after v1, **when** verified, **then** exit 1 `missing` at v2, not “unsigned append”, including if the cutoff row itself disappeared. Removing the whole stream reports v1; inserting a wholly extra stream before C reports `unexpected` v1.
4. **Given** a synthetic replacement prefix with mutually consistent metadata, canonical payload and links through v3, **when** verified against the *original* external signature for v3, **then** exit 1 `tail` at v3. Positive control: same replacement DB against an independently test-signed matching checkpoint exits 0; this distinguishes external evidence from a local decode failure.
5. **Given** forged signature bytes and even an unavailable DB, **when** verified, **then** exit 1 `signature`, no DB diagnostic, UUID or range. Given trusted signatures with previous cutoff greater than current, when both are supplied, then exit 1 `regression`; equal cutoff on a later day succeeds on matching DB. Given invalid flags, when invoked, then exit 2.
6. **Given** rows spanning more than one reader page and an unsigned suffix with a broken predecessor at its first row, **when** verified, **then** exit 1 `chain` at that version. Across all cases output matches the allowlist exactly, including empty opposite channel; no content, hashes or success text on failure.

## Implementation Notes

- Batch 1: pure ordered fold `LedgerRowComparison`/`compare_ledger_rows` with `LedgerRowFacts`, `LedgerSnapshotFacts`, `LedgerMismatch{,Reason,At}`, `LedgerVerified` in `crates/application/src/checkpoint.rs`; port `LedgerVerificationReadPort`/`LedgerVerifyError` in `ports/ledger.rs`; gate `LedgerVerificationPrefix` registered with `ledger_verification_two_pole_rejects_recomputed_prefix`. A prefix mismatch ends the walk at once, a suffix one is held so a later stream's prefix mismatch wins; located mismatches precede `boundary`.
- Batch 2: `LedgerVerificationReadPort` implemented by `PgLedgerReader` (REPEATABLE READ, READ ONLY, keyset pages on `(stream_id::text COLLATE "C", sequence_number)`) and `TursoLedger` (one deferred read transaction, same keyset); shared row coordinates, row facts and `VERIFY_PAGE_ROWS` (256) in `crates/adapters/src/ledger_codec.rs`. Rows that cannot be located (non-canonical stream text, non-positive sequence/version) are `Unreadable`; content that does not reconstruct its payload, including an unknown actor kind, is `payload` at its coordinates. Conformance: `testkit/conformance/ledger_verification.rs` (7 scenarios; replacement and shortened ledgers come from a second fresh database, the changed event from `PersistenceHarness::change_stored_payload`), run by `turso_ledger_verification_conformance` and the ignored `pg_ledger_verification_conformance`. PG rebuild decode is unchanged.
- Batch 3: `checkpoint verify-ledger` in `crates/cli/src/checkpoint.rs` (usage text also in `main.rs`). `Trust::check` returns a classified `Rejection` (`Trust::verify` keeps the 8.2 `Fail` text); database opening is shared with `prepare` as `OpenLedger`. Order: flags, trust dir, current file, `--previous` file, regression check, only then the database. Previous must be on an earlier day with cutoff not above the current one. Failure lines are produced outside `Fail`, so 8.2 output is unchanged. Tests `verify_ledger_*` in `crates/cli/tests/checkpoint.rs` run against file-backed Turso.
- Batch 3 (PostgreSQL): `verify_ledger_matches_the_turso_matrix_on_postgres` runs the same cases (signed prefix and append, previous and regression, empty ledger, changed event, consistent replacement with positive control, truncated/absent/extra streams, forged signature before any connection, unreachable server, unknown backend) through the same binary with `IDEAPOT_BACKEND=postgres` on throwaway databases of one server, dropped even after a failure. It is `#[ignore]`; run `cargo test -p ideapot-cli --test checkpoint verify_ledger_ -- --ignored` with Docker or `DATABASE_URL` (a Turso-only run executes the non-ignored `verify_ledger_*` tests; require a nonzero executed count for the ignored run).
- Batch 4: `docs/pilot-operations.md` (Stream checkpoints: command table row, `verify-ledger` runbook with independent retrieval, `--previous`, output line, exit codes, reason table, residual risks; "What the operator does (8.10)"), `README.md` checkpoint paragraph, and an "8.10 verify-ledger" section in the initiative `deferred-work.md` (8.5/8.6/8.7/8.8/8.12 hand-offs). No pilot evidence is claimed.
- Review patch round (supersedes the Batch 2/3 details it names): the PostgreSQL reader walks one `DECLARE … CURSOR` ordered by `stream_id::text COLLATE "C", sequence_number` in 256-row `FETCH`es inside the snapshot (no per-page rescan, no lower bound); the Turso reader's first page has no bound and the keyset predicate applies only after a real row. A hash value that is not a 32-byte blob and metadata JSON too deep to decode are located `chain`/`payload` mismatches, never a panic or `ledger`. The CLI opens Turso through `open_existing_database_read_only` (no create flag) and treats a non-UTF-8 `IDEAPOT_BACKEND` as usage. New coverage: conformance scenarios `undecodable_metadata` and `broken_link_after_page_boundary` (9 scenarios now), CLI tests for a broken link on the first unsigned row of a later page, too-deep metadata, cutoff regression with an earlier-day previous file, and an existing-only open, on Turso and in the ignored PostgreSQL matrix. Not added: a hook that pauses a verification between its head read and row walk, so the in-flight-batch scenario still accepts either the pre-commit or post-commit result and cannot show a mixed read.

## Plan Change Log

## Review Triage Log

Lens810Integrity (detection correctness, snapshot consistency, adversarial cases) and Lens810Surface (CLI contract, tests, docs): 14 findings, 13 patched in one round, 1 accepted as a documented residual.

| # | Finding | Decision |
|---|---|---|
| 1 | The Turso first page used a synthetic lower bound and could skip a malformed row | Patched: first page unbounded, keyset only after a real row; the PG reader streams one ordered query |
| 2 | PG header decoding could panic on deeply nested JSONB | Patched: fallible reads, a located `payload` mismatch; conformance and process tests with a deep row |
| 3 | PG paged by re-scanning the table for each page | Patched: one cursor ordered once inside the snapshot, 256-row fetches |
| 4 | The CLI opened Turso with create permission after a metadata check | Patched: existing-only read-only open; a missing path leaves no file |
| 5 | A non-UTF-8 `IDEAPOT_BACKEND` selected the default | Patched: fixed usage error |
| 6 | A malformed stored hash lost its location | Patched: passed to the fold as chain evidence on both backends |
| 7 | A broken predecessor on a later page was untested | Patched: conformance scenario and both process runs |
| 8 | The in-flight batch test accepted mixed reads | Accepted as residual: distinguishing needs a hook inside the adapter between the head read and the row walk; the scenario accepts either consistent result and the plan records the limit |
| 9 | Cutoff regression was only tested together with day regression | Patched |
| 10 | The unsigned range was described by signing time | Patched: described by position after the signed cutoff |
| 11 | Rehearsal credentials were mixed with the read-only verifier role | Patched |

Declined: none. Residual: the mixed-read snapshot distinction (item 8); a rewritten signed prefix localizes only to its signed tail; a consistent unsigned rewrite is undetected; a valid signature does not establish freshness.

## Design Notes

A signature over one terminal hash per stream cannot identify the first historical edit inside a wholly rewritten prefix. It can identify the first **observable disagreement**: the signed tail. Similarly an internally consistent rewrite or removal entirely after the last signature may be undetectable. Per-stream attestation does not bind every intermediate global sequence number. An old valid file is not proof it is latest; `--previous` detects regression relative only to the other authenticated file supplied. The command proves no fact about unobserved commits after its snapshot.

## Verification

Implementation owner runs scoped checks in the assigned build environment; keep exit status and logs for each. New subprocess test names start `verify_ledger_`; environmental PG tests are not counted as passing when skipped.

- `cargo test -p ideapot-application --test checkpoint` — signature regressions and comparison two-pole.
- `cargo test -p ideapot-cli --test checkpoint verify_ledger_` — real Turso CLI matrix.
- `cargo test -p ideapot-cli --test checkpoint verify_ledger_ -- --ignored` — isolated real PostgreSQL matrix with Docker available; require nonzero executed test count.
- `cargo test -p ideapot-cli --test checkpoint verify_rejects_changed_files_other_ledgers_and_untrusted_keys` — unchanged offline verifier. Rehearse both runbook invocations on synthetic ledgers, not live pilot data.

## Auto Run Result

- status: built. 기준 revision `20a00f45`.
- 명령: `ideapot-cli checkpoint verify-ledger --input FILE --ledger-id UUID --trust-dir DIR [--previous FILE]`. 성공은 stdout 한 줄 `signed_through= observed_through= unattested_after= unattested_through= previous=checked|not_supplied`, 실패는 stderr 한 줄 `FAIL invalid: reason=R [stream=UUID version=N]`(종료 1), 사용법 오류는 종료 2.
- 새 event·golden·migration·의존성 없음. 검증은 읽기 전용 snapshot 하나로 하며 쓰기·생성·이주를 하지 않는다.
- 게이트: 적용 계층 비교 테스트와 두 극 테스트(`ledger_verification_two_pole_rejects_recomputed_prefix`), PG·Turso conformance, CLI 프로세스 테스트(Turso 기본, PG는 `-- --ignored`), `xtask verify`.
- 운영자 단계(구현 완료로 기록하지 않음): 외부 저장소에서 서명 파일과 전날 파일을 별도 기기로 받아 실제 원장에 `verify-ledger`를 실행하고 날짜·출력 줄·종료 코드를 기록한다. 이어서 다음 날 `--previous`로 한 번 더 실행한다. 원장 사본에서 변경 이벤트·제거 stream·위조 서명 실패 경로를 리허설한다. 실패한 DB에서 새 checkpoint를 서명하지 않는다.
- 한계: 다시 쓴 prefix는 서명된 tail 위치로만 국소화되고, 마지막 서명 이후의 일관된 재작성은 탐지되지 않으며, 유효한 서명은 최신성을 증명하지 않는다. 삭제 완료(8.5–8.8)는 주장하지 않는다.
- 이월: 8.5·8.6·8.7·8.8·8.12 인계는 `deferred-work.md`의 "8.10 verify-ledger 이월".
