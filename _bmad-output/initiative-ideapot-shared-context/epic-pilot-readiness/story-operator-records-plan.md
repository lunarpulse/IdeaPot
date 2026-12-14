---
title: '13.19 (for 13.17) Pilot backup, restore and secret rotation: record sheets and checker for the operator'
type: 'feature'
ticket: '19'
created: '2026-12-14'
status: done
baseline_revision: '4fb5075'
route: 'full'
route_source: 'auto'
risk: 'medium'
review: 'quick'
review_source: 'pinned'
lenses_ran: ['quick']
review_loop_iteration: 1
followup_review_recommended: false
context: ['{project-root}/CONVENTIONS.md', '{project-root}/docs/pilot-operations.md', '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-pilot-readiness/epic-pilot-readiness.md']
warnings: ['13.17 waits for 13.16 (and through it 13.15, the real host and certificate); the operator steps cannot run before them']
deferred: []
---

<intent-contract>

## Intent

**Problem:** 13.17 is the operator's run of the backup, restore and secret rotation procedures on the pilot host. Its acceptance is a record in the operating documentation: a restore that keeps a withdrawn share and a removed member denied, and a rotation that shows the old value rejected. The procedures exist (13.3, 13.18) but there is no record sheet, so "recorded" has no defined content and nothing can tell a complete record from a partial one.

**Approach (approved 2026-12-14, all three recommendations as proposed):** the agent prepares what the operator fills and a checker; the operator's steps stay with the operator.

## Decisions

- **D1 Shape.** Re-slice: the agent preparation becomes a new non-hitl entry 13.19 (done by this plan); entry 13.17 stays the operator's run (hitl) and waits for 13.19 as well as 13.3, 13.16, 13.18. Same pattern as 13.2, 13.11 and 13.3.
- **D2 Where the records live.** A new `docs/pilot-records.md`, linked from the "What the operator does (13.17)" section of `docs/pilot-operations.md`, which states that the file is part of the operating documentation. One dated heading per step; each field a `- name: value` line; unfilled fields hold `<operator>`; no secret values, only where a secret is kept and how its old value was rejected (status code or exit class).
- **D3 The record sheet covers:** the protected backup destination and the weekly schedule; one `backup`, `verify`, `prune` dry run; the separate backup of the secrets (including `CURSOR_KEY`) and where; the recovery record (`recovery-init` date, its bucket and key, where the independent head and the retention decision are kept); one real restore with the canary check below, the backup's `recovery_head`, the head the replay ended at, event and object counts, the session revocation; each rotation (PostgreSQL password, S3 key, recovery record key, OpenAI key, TLS key and certificate) with its date and the observed rejection of the old value; the session revocation of one account; the `CURSOR_KEY` decision.
- **D4 Canary.** A written procedure (existing CLI admin commands, real accounts) so the restore proves the replay: before the backup make a canary topic with two members and one shared item; after the backup withdraw the share and remove the member; restore into a fresh isolated project; serve that project on its own port; the operator opens the canary with the two real accounts and records that the share and the access are denied. Manual by design: the product API is server functions, so a script cannot prove what a person sees.
- **D5 Checker.** `scripts/check-pilot-records.sh` (`--self-test`, `--template`, default): the default fails with the list of unfilled or invalid fields (ISO dates not in the future, `<seq>:<64 hex>` heads, integers, HTTP status or exit class for rejections, the replay head not older than the backup head, all five rotations present, the `CURSOR_KEY` decision present) and rejects secret-looking values (`sk-`, PEM blocks, 32+ character base64 or hex that is not a head). `--template` checks that the committed sheet has every field the procedures name, run as a guard in `cargo xtask verify` so the sheet cannot drift from the documents. 13.17 is done when the default check passes on the filled sheet.
- **D6 Out of scope for the agent:** the secrets backup tool and destination (operator's choice, recorded), the real rotation, the real restore.

## Boundaries & Constraints

**Always:** no real secret, host key or password enters the repository; the sheet and checker work offline; the template check passes with every field unfilled and the default check fails on it.

**Never:** claim the operator's steps are done; add product code.

## Tasks & Acceptance

- [x] `docs/pilot-records.md` sheet and canary procedure; links from `docs/pilot-operations.md` and README
- [x] `scripts/check-pilot-records.sh` with self-test; `--template` guard in `cargo xtask verify`
- [x] Re-slice: entry 13.19 (this work), entry 13.17 after 13.19

## Implementation Notes

## Plan Change Log

## Review Triage Log

QuickLens1317 (9 findings, all accepted and patched in one round):

| # | Finding | Decision |
|---|---|---|
| H1 | The canary used one member for both the share withdrawal and the removal, so removal could mask a failed share stop | Patched: private item shared with A and B; A is removed (member-denied), B stays a member and only loses the share (share-denied) |
| H2 | The PostgreSQL rejection evidence could not record `verify-old-password` success (exit 0) | Patched: evidence is typed per rotation from the Secrets table (postgres exit 0, S3 and recovery 401/403, OpenAI 401, TLS fingerprint plus trust removal) |
| M3 | Equal sequence with a different digest passed | Patched: equal sequence needs an equal digest; ancestry stays the restore gate's proof |
| M4 | No attachment confirmation | Patched: `attachment-check` and `attachment-label` |
| M5 | The secret scan rejected legitimate long identifiers and trailing-space heads | Patched: one normalisation step; `ident` field type |
| M6 | `<operator >`, `<Operator>` and `<>` passed as filled | Patched: any placeholder-shaped value is unfilled |
| M7 | Sub-headings did not end a step | Patched: every heading ends the step; unknown headings are errors |
| M8 | The xtask guard depended on the working directory | Patched: absolute script path and repo root as cwd |
| M9 | The template mode skipped the secret scan | Patched: field values scanned in both modes, prose for PEM and `sk-` |

Known limit: in `ident` fields a token containing `.`, `-` or `_` is never flagged as a long secret run.

## Verification

- Checker self-test, template check, `cargo xtask verify`, README and docs consistency.

## Auto Run Result

**Built.** `docs/pilot-records.md` (rules, the canary procedure with three real accounts, and thirteen dated steps: backup destination, dry run, secrets backup, recovery record, one real restore with an attachment check, the canary check, five rotations with typed old-value evidence, session revocation, the `CURSOR_KEY` decision); `scripts/check-pilot-records.sh` (default check, `--template`, `--self-test` with a mutation per rule); the `Pilot records sheet` guard in `cargo xtask verify`; links from `docs/pilot-operations.md` and README. Re-slice: entry 13.19 (this work, non-hitl) and entry 13.17 now waits for it.

**Verification (after the last edit):** `check-pilot-records.sh --self-test` (97 checks), `--template` (complete and unfilled), the default check on the committed sheet exits 1 with only `unfilled` lines; `cargo fmt --check`; xtask clippy; `cargo xtask verify` including the new guard.

**Not done by design.** The operator's steps (13.17) and the host-dependent 13.15 and 13.16 are untouched; 13.17 is complete only when the filled sheet passes the default check.
