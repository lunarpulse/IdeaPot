---
title: '13.10 Refactor sweep'
type: 'chore'
ticket: '10'
created: '2026-12-24'
status: 'built'
baseline_revision: 'a8d1b07073851172d65eaad3bd8c44b8a40ce4cf'
route: 'full'
route_source: 'auto'
risk: 'low'
review: 'quick'
review_source: 'pinned'
lenses_ran: ['quick']
review_loop_iteration: 0
context: []
---

<frozen-after-approval reason="human-owned intent; do not modify unless human renegotiates">

## Intent

**Problem:** Two instructions for operators still need correction. The demo smoke guide disagrees with the internal runbook. The pilot runbook describes span redaction but does not say which transport diagnostics to keep off stdout. Neither problem requires a runtime change.

**Approach:** Correct those instructions in two independent units. Leave the application, server, adapters, deployment settings and tests alone. The proposed SSE session-read cleanup already exists.

## Boundaries & Constraints

**Always:** Use the recorded scope in `tickets.toml:283-292`. Preserve all command, API, event, storage, authorization, UI and test contracts. Run machine verification on synthetic fixtures. Entries 13.8, 13.15, 13.16, 13.17 and 13.20 concern records, not a code precondition for this sweep. Leave their states, inputs and signatures alone.

**Never:** No code, dependencies, migrations, configuration, new runner, cache tuning, wider logging, real credentials, signed evidence, connector files or ticket edits. Do not broaden a recorded problem into a search for adjacent improvements.

## I/O & Edge-Case Matrix

| Scenario | Input / State | Expected Output / Behavior | Error Handling |
|----------|--------------|---------------------------|----------------|
| Operator runs the demo smoke | Demo fixture, owner's password, LAN URL | One existing test signs in and checks the seeded material titles; no real CLI or tracer credentials required | Missing demo password still fails at module load |
| Operator reads the telemetry guide | OTLP on or off | Guide distinguishes exported spans from stdout; advises against transport TRACE | Do not enable TRACE to demonstrate the risk |
| Session events in one notification page | Repeated session, dispatch or other event | Same session facts, recipient, decision and error behavior as before | No new cache lifetime or new fallback |
| A review finding needs different product behavior or a person | Any excluded row below | No change in this ticket | Keep the original decision or owner; do not mark evidence complete |

</frozen-after-approval>

## Code Map

- **Unit A, demo smoke:** `README.md:206-223` gives the standalone command. `docs/internal-use.md:217-230` gives the working-directory, environment and output conventions. `e2e/smoke.spec.ts:4-31` is the existing single browser test. `e2e/playwright.config.ts:7-24` configures collection and projects; `e2e/access-boundary.spec.ts:18` and `e2e/residual-cleanup.spec.ts:10` have load-time environment checks. `e2e/package.json:7` is a different, multi-spec smoke set. Do not change it.
- **Unit B, operator logging:** `docs/pilot-operations.md:196-217` documents export and redaction. `crates/server/src/otel.rs:63-90,310-321,344-354` separates span filtering, the OTLP log filter and stdout. The existing test `exported_spans_keep_only_allowed_attributes` exercises exported spans, events and links (`crates/server/src/otel.rs:530-568`). It is not a stdout test.
- **Read-only scope ledger:** Anchors below were inspected at `a8d1b070`. Plan names resolve in this folder; `D` means `../deferred-work.md`. Each row groups findings only where they have the same disposition. A review's completed patches are not a new work unit.

| Recorded source | Item | Verdict and present evidence |
|---|---|---|
| D:642 | Demo smoke instructions; suggestion for a smoke-only config | **Take A**, instructions only. The conflicting text is in `README.md:206-223` and `docs/internal-use.md:219-230`. A new config would change collection; no config is needed to document the existing path. |
| D:422-423,442; `story-ops-envelope-plan.md:89` | Deny four span keys; exclude transport diagnostics from deployment logs | **Take B**, runbook warning only. Span, event and link redaction already exists (`crates/server/src/otel.rs:63-90`). The log bridge's target exclusions do not apply to the separate stdout layer (`crates/server/src/otel.rs:310-321,348-354`). Do not change filters. |
| `story-untitled-plan.md:1-5`; `epic-pilot-readiness.md:65-75`; D:103 | OIDC, search provider, connector AI inputs, hidden-character policy, typed errors | **Leave.** Policy decisions and other owners, not unfinished refactors. No change to the model boundary at `crates/adapters/src/llm.rs:326-332`. |
| `story-tracer-https-secure-plan.md:82-92,108` | Private bind, fail-fast checks, owned scratch dirs, renewal/probe, connector-free stack, trace and HTTP controls, negative cert controls, image order, logout replay and key handling | **Already addressed** in the tracer review. Current private bind and mount: `docker-compose.pilot.yml:83-88`; checks: `scripts/verify-pilot.sh:132-161,179-189`; pilot artifacts off: `e2e/playwright.config.ts:13-20`. No new profile. |
| `story-tracer-https-secure-plan.md:108`; `story-host-certificate-plan.md:40-45,57` | Trust, SAN, private key, renewal, HTTP/3 off, Caddy license/update policy, prior full-suite omission and wasm-opt failure | **Leave.** Real trust is a signed host observation (`docs/pilot-host-certificate.md:19,110`); permission and refusal wording already patched. HTTP/3 is deliberately off (`config/pilot/Caddyfile:9`); image distribution policy and compiler diagnostics are not cleanup. Use current gates, not a claim about a past build. |
| `story-ops-envelope-plan.md:81-90,115` | Image identity, preflight, release lock, legacy diagnostic, config snapshot, absent scrape target, scoped rehearsal, renewal, typo before stop | **Already addressed or deliberately kept.** Immutable release and prechecks: `scripts/pilot-release.sh:23,283,299-328,475`; missing scrape: `config/pilot/alerts.rules.yml:48`. Do not turn a bad tag into downtime. |
| `story-ops-envelope-plan.md:115`; `story-envelope-alert-plan.md:45-56,68` | Legacy compatibility assertion, schema ceiling, Caddyfile outside snapshot, real limits/endpoint, promotion/rollback/alert evidence; sample mounts, percentiles, blank form | **Leave.** Changing rollback coverage changes what can start (`docs/pilot-operations.md:86,132,171,414`; `docker-compose.pilot.yml:88`). Sample shape and host outcomes are 13.16. Guard/refusal wording, final budget, backup order, temporary directory, path leaks and file checks were patched; keep the accepted measurement rules (`scripts/measure-pilot-sample.sh:16,75-93`; `docs/pilot-envelope-run.md:222`). Cache addressed separately below. |
| `story-backup-restore-plan.md:79-83,103` | Backup/restore and rotation locking, partial restore, staged password, paths, old-password probe, image/manifest checks, empty target, TCP checks, listing and evidence audit; durable record handoff | **Already addressed.** Keep the reviewed checks. Independent record and refusal moved to 13.18 (`scripts/pilot-release.sh:299-328`; `scripts/pilot-backup.sh:636-649`). Same-host overrides and pinned rclone are documented (`docs/pilot-operations.md:353-355,467`). |
| `story-backup-restore-plan.md:103`; `story-operator-records-plan.md:60-70` | Real S3/model/TLS rotations, cursor key migration, rclone image license; canaries, typed rotation evidence, fork/attachment checks, placeholders, headings, guard cwd, identifier secret heuristic | **Leave.** Real rotations and cursor strategy are operations decisions (`docs/pilot-operations.md:1033-1035`); rclone is not a Rust crate. Form fixes already landed (`scripts/check-pilot-records.sh:31-36,81-91,235-237,281-285,475-482`). Broadening the heuristic at `:125` would reject more valid labels. |
| `story-recovery-record-plan.md:87-100,122`; D:892,939 | Import cutoff, rollback floor, approval replacement, allowlist and lock, bucket identity, chain, blank endpoint, replayed head, actor and gap code; unproven tail, conservative effects, retry in fresh project, precheck masks schema refusal, store outage, reserved scope reduction; deletion replay and synthetic drill limits | **Leave.** Reviewed patches are not new work. The refusal and explicit cutoff acceptance remain (`scripts/pilot-backup.sh:636-649`); floor precheck has controls (`scripts/pilot-release.sh:595-606`). `ScopeReduced` is intentionally unsupported and replacement replay revokes (`crates/application/src/recovery_replay.rs:36,799,1013`). A resume command, new event or stronger external proof is a feature. Backup deletion settlement is separate (`docs/pilot-operations.md:296-322`); do not equate a synthetic drill, copy attestation, checkpoint conformance or scratch tamper probe with a real restore. |
| `story-untitled-4-plan.md:151-156,195`; D:667-669 | Seed replay, membership-read window, cross-admin refresh, unknown-outcome Back/Cancel, retained id after navigation, missing legacy approval time, excessive test timeouts | **Leave.** Back/Cancel and timeout fixes are already in (`crates/web/src/data_processing_forms.rs:547-561`; `e2e/data-processing-approval.spec.ts:38,177`). Keep expected-version writes and optional approval time (`crates/web/src/data_processing_policy.rs:137,267-277,413`). A second authorization transaction, pushed panel refresh or historical backfill changes behavior. The seed rerun contract is documented at `docs/internal-use.md:215`. |
| D:667-669 | Provider literal, member scope, Ask versus Summary details, prior questions, omitted title/purpose and attachment wording, disabled-provider notice, generic denial | **Leave.** Scope is already visible (`e2e/data-processing-approval.spec.ts:177`). Summary explicitly lists inputs; Ask deliberately uses the shorter wording (`crates/web/src/i18n/en.rs:2278-2279`). Adding text, changing layout, exposing an availability flag or accepting additional material changes UI, wire or model inputs. |
| `story-untitled-5-plan.md:105,137`; `bug-ai-answers-ignore-the-screen-language-plan.md:78-82`; `bug-ai-marker-in-korean-on-english-screens-plan.md:24-28` | Empty included premises, split prompt, real-model evidence, screen language precedence and cookie flow, both replay orders, retry after crash in another language, generated-content label | **Already addressed**, except crash-time language persistence and real observation. See `crates/server/src/test_model.rs:377,1110-1134`, `crates/adapters/src/llm.rs:326-332`, `crates/web/src/i18n.rs:8615-8618`, `crates/web/src/i18n/en.rs:718`. Persisting a language in receipts is a storage change. Only the user closes the observed checklist (`docs/pilot-evaluation.md:209,225`). |
| `story-advisory-lock-bounding-plan.md:114-117,136-138`; D:103-104 | Pool limit, backend termination, cancellation while connecting, PID/time bounds, CLI validation and lint suppression | **Leave.** Bounded pool and semaphore are in `crates/adapters/src/pg/topic_store.rs:147-155,366-368,579`. The cancellation/replacement case has tests (`crates/adapters/tests/pg_command_guard.rs:421,488,521`). An earlier cancellation during connection setup is a recorded inference, not evidence of dead code. Changing permit release timing changes admission. |
| `story-sse-policy-snapshot-plan.md:134,147-150,202`; D:106-107,470-472 | Session-facts and expert-recipient lookup on a page; failure/reconnect test, attribution oracle and feature flags; final authorization before enqueue | **Already gone** as a cache candidate: facts for every AI session event are cached once per session per call, not only for dispatch. Only dispatch looks up a recipient, once per `(session, request)` (`crates/application/src/services/access.rs:62-98,114-117`). Candidate recheck is a separate call (`crates/server/src/sse/mod.rs:313,414`). **Leave** the final enqueue window; closing it changes delivery. Current controls: `crates/server/src/sse/tests.rs:4811`, `crates/application/src/testkit/conformance/persistence/notification_policy.rs:418`. |
| `story-legacy-plan.md:39-41,61` | Five client stubs and external callers getting the unknown-path response | **Leave.** Client branches remain at `crates/web/src/routes.rs:1446,1506,1573,1660,1707`; preserved shell tests explain why (`crates/web/src/legacy_shell_tests.rs:1-5`). Removing stubs or restoring endpoints is outside the contract. |
| `story-e2e-timeout-flakes-plan.md:258,293-304,440,446`; D:724,732,736-743,777-782,787 | Repeated home reads, test response re-read, attention announcement, first frame, blocked home request; PG fast path, other live reads and timeout | **Already handled** for the named reads, not a general hook migration. `crates/web/src/home.rs:132`, `crates/web/src/topic_frame.rs:627`, `crates/web/src/attention.rs:123,1397-1409`, `crates/adapters/src/pg/migrate.rs:91`; D:782 explicitly closes (i)-(iii). Keep the first-frame fallback. Do not change request ordering or the deadline. |
| `story-home-read-cost-plan.md:367,429-439,452-469,480-486,492-503`; D:774-782 | Pool size, index, bulk reads (K1b), exclusive replay, nav/topic/workbench restarts, possible latch starvation, actual DB return time; stale epoch, superseded Pending, repeated refusal, tracer expectation | **Leave.** The review fixed the scoped hooks. Threshold did not call for batching; changing pool size, indexes, replay barriers or recovery semantics is not mechanical. `crates/server/src/main.rs:228`, `crates/web/src/topic_frame.rs:925-949`, `crates/web/src/workbench.rs:492`. The 20 s deadline (`crates/web/src/attention.rs:123`) is not a promise that a PG session returns within one second. |
| D:743-748,764,1208-1214; `story-ops-envelope-plan.md:115`; `story-untitled-4-plan.md:195`; `story-untitled-5-plan.md:137` | First-frame delay, wasm teardown panic, full-run relation-list/ai-stale and individualized-questions observations, HTTP connection budget, builder disk pressure, other target dirs, reporter prefix, hosted time/traces and cold image builds | **Leave.** No reproduced code fault to refactor. Reporter already namespaces attachments (`e2e/experience-report.mjs:15-45`); trace and runner limits exist (`e2e/playwright.config.ts:37`; `.github/workflows/ci.yml:174,201,228`). Keep failures visible (`README.md:1712`; `e2e/ai-stale.spec.ts:22`). Cache is separate build work. Never prune another project's target. |
| `story-hosted-ci-plan.md:52-58`; D:95-100 | Old missing/failed hosted runs, later green workflows, pending signature | **Leave.** D:100 supersedes the earlier status. Hosted evidence is not local full-Turso evidence (`.github/workflows/ci.yml:183,210,237`). Only the user signs `docs/hosted-ci-evidence.md:154`. |
| `story-pilot-evaluation-procedure-real-model-checklist-and-record-f-plan.md:76-95,132,140`; `story-real-model-checklist-run-recorded-operator-user-plan.md:26-39,51` | Standalone vs whole form, stray/duplicate fields, stop prose, fence delimiter, retention, SM-1/C1 privacy, old filled-mode issues; actual labels, seeded handles and note length, role/pseudonym, outcomes, Korean copy, backend, incident and summary rules | **Leave.** The two checker modes now serve different inputs (`scripts/check-pilot-evaluation.sh:72-99,160-184,218-240,361-368`). Not a prose validator, identity verifier or complete leak detector. Forcing all non-passes to lack a confirmer, refusing real cases or adding a Markdown parser changes accepted records. Historical connector-guard concern belongs elsewhere. |
| `story-runbooks-accept-an-agent-run-record-signed-by-the-user-plan.md:79-92,102`; `story-real-model-checklist-run-recorded-operator-user-plan.md:46-51` | User canary before teardown; two person-only items; real case operator; CA leaf not signing key; provider-side access; sample before budget; approved push; hidden placeholders; signer and incident owner | **Already recorded.** No fabricated proof or signature. See `docs/pilot-records.md:15`, `docs/pilot-evaluation.md:113,209,225`, `docs/pilot-host-certificate.md:19`, `docs/pilot-envelope-run.md:21`, `docs/hosted-ci-evidence.md:17`, `scripts/check-pilot-records.sh:439-445`. Actual runs stay with their tickets. |
| `bug-deletion-progress-reads-once-plan.md:78-81`; `bug-deletion-row-record-lag-plan.md:32-35`; D:1200-1206 | Bounded automatic reads, manual race, seventh-read negative control, lag before recovery record, README count; focused button disappears on automatic confirmation | **Already handled** except automatic focus transfer. Auto reads only update the view; manual checks move focus (`crates/web/src/materials.rs:1758-1785,1789-1823`). Moving keyboard focus on a background read is an interaction change, not cleanup. |

## Tasks & Acceptance

**Execution:**
- [x] **A. Demo smoke instructions** (`README.md`, `docs/internal-use.md` only). Keep the LAN address and demo-owner password prompt. In the README command, scope the three `TRACER_*_PASSWORD` smoke-only placeholders and `IDEAPOT_CLI=/bin/true` to the test invocation or a subshell. Use the existing list reporter and a fresh operator-owned output directory. Explain that these are collection inputs, not credentials used for sign-in. In the internal runbook remove the claim that the README is stale; retain its `iu_env`, host and output precautions. Do not suggest copying a production `.env` to a LAN client. Preserve the original smoke spec, project config and default suite. Existing coverage: `e2e/smoke.spec.ts:14-31`. No automated test asserts Markdown wording.
- [x] **B. Transport logging warning** (`docs/pilot-operations.md` only). Immediately after the span-redaction bullet at lines 214-216, say not to enable `hyper_util` or `reqwest` TRACE on a pilot host: transport diagnostics can put destination hosts and ports in stdout. The OTLP log bridge filter does not protect stdout, even when export is off. Do not alter `RUST_LOG`, filters, alert thresholds, configuration or examples to emit diagnostics. Existing coverage: `crates/server/src/otel.rs:530-568` tests the related span guarantee; manual comparison with `:310-321,348-354` checks the warning. No new stdout test.
- [x] Integrator: A and B can land in either order. Check the combined change contains only the three named documents, no changed contract and no substituted human evidence. Run the ticket gates below once after integration.

**Acceptance Criteria:**
- Given the demo guide, an operator can distinguish the one real demo password from collection-only placeholders, run the same single smoke case, and need neither real tracer passwords nor access to a database or CLI.
- Given the pilot logging guide, an operator can tell which values are removed from exported spans and why that does not make transport TRACE safe on stdout.
- Given the two document changes, all ticket gates pass with their existing settings. A missing signature does not block the cleanup or become a pass for a human ticket.

## Implementation Notes

## Plan Change Log

- 2026-12-24: unit A does not use placeholder values. Running the planned command showed that three `TRACER_*` placeholders and `IDEAPOT_CLI` are not enough: seven other specs still refuse to load, and the block in `docs/internal-use.md` failed for the same reason. `--no-deps` keeps Playwright from loading the other specs, so the one demo password is enough, as the README said before.
- 2026-12-24: the ticket no longer waits for 13.8, 13.15, 13.16, 13.17 and 13.20 (see the epic's Notes).

## Review Triage Log

Pass 1 (quick, 2026-12-24): the documented command was run as written instead of being read.

| Verdict | Route | Finding | Fix or reason |
|---|---|---|---|
| high | patch | the planned smoke command could not start | `--no-deps`; both documents corrected |

## Auto Run Result

**Verification (2026-12-24).** Smoke command with only the demo password and the address set: one test collected and started, stopping at the made-up address; the same test passes in the full PostgreSQL run against a seeded server. Without `--no-deps`: 0 tests, load errors. Format, clippy (workspace and wasm), 5,324 workspace tests, conformance, license headers and policy, experience check with its self-test, `cargo xtask verify`: exit 0. Full browser suites in 4 shards: 389 passed on PostgreSQL and 389 on Turso.

## Design Notes

A separate Playwright config would add another execution path. The instructions can agree without one. A session cache shared beyond an authorization call would risk reusing old facts across a fresh check. Neither change earns its cost here. No owner choice remains for the sweep.

## Verification

**Commands:** Run in the owning build environment with the checkout's inherited target, one cargo process at a time (`AGENTS.md:28`). These are implementation gates, not runs claimed by this plan.
- On a synthetic seeded demo, run the documented standalone command with the real tracer variables, CLI path and DB URL absent outside the command. Expect **one** passing demo-owner smoke case, not the Turso smoke set. Inspect the runbook warning against the stdout subscriber; do not generate sensitive logs.
- `cargo fmt --all -- --check`; `cargo clippy --workspace --all-targets --features ideapot-adapters/pg -- -D warnings`; `cargo clippy -p ideapot-web --features web --target wasm32-unknown-unknown -- -D warnings`; `cargo test --workspace`; `cargo xtask conformance`. Expect exit 0 and matching memory, PostgreSQL and Turso transcripts (`README.md:403-418`).
- `cargo xtask check-license-headers`; `cargo deny check licenses`; `cargo about generate --workspace about.hbs > "$evidence/NOTICE.generated" && diff -u NOTICE "$evidence/NOTICE.generated"` with `evidence` set to an owned directory. Expect no header, policy or NOTICE failure (`.github/workflows/determinism.yml:82-92`).
- `cargo xtask experience-check`; `cargo xtask experience-check --self-test`; `cargo xtask verify`. Expect no violations and all guards passed (`README.md:413-423`).
- `scripts/verify-browser.sh . "$evidence/browser" both` using a fresh evidence location. Expect full PG and full Turso suites to pass, no smoke substitution, no reduced assertions and no increased timeouts (`README.md:1719-1724`). Record actual failures as failures, not signed pilot evidence.
