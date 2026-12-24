---
title: '11.12 Refactor sweep'
type: 'chore'
ticket: '12'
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

<frozen-after-approval reason="human-owned intent: do not modify unless human renegotiates">

## Intent

**Problem:** A connector test follows an allowed redirect and checks the server's final address, but not what the member sees. The epic recorded this gap in `../deferred-work.md:409`. The existing positive case already makes the right request (`e2e/connector-scope.spec.ts:199-209`).

**Approach:** Finish that test in place. Check the two addresses in the visible preview. Take no production refactor. The other candidates below would change a contract, duplicate a check, or do work reserved for the live check.

## Boundaries & Constraints

**Always:** Use the existing fake, accounts, paths, response and preview. Preserve every existing assertion. Plan the offline unit independently of live credentials. Keep the register's dependency on 11.14 for formal completion (`tickets.toml:175-191`, `epic-connector-inputs.md:79-80`).

**Never:** No product, adapter, fake, helper, catalogue, counter, configuration, golden, dependency, script, runbook or ticket change. No new test flow, permission, provider call or compatibility claim. Do not use tokens or edit pilot-readiness files.

## I/O & Edge-Case Matrix

| Scenario | Input / State | Expected Output / Behavior | Error Handling |
|----------|--------------|---------------------------|----------------|
| Allowed redirect | The scoped `bounce` path redirects to the distinct scoped `final` path | Preview shows `Address: <bounce URL>` and `Fetched from: <final URL>` as two exact visible lines | Missing, swapped or stale text fails the test even when JSON is correct |
| No redirect | Existing direct document preview | No `Fetched from:` line | Keep the negative control unchanged |
| Redirect outside the grant | Existing allowed hop points outside the prefix | Refusal, one hop hit, no target hit | No retry or added request |
| No allowed source | Topic has no grant | Existing topic-specific message | Do not restore the obsolete deployment-wide message |

</frozen-after-approval>

## Code Map

- **U1, sole writable file:** `e2e/connector-scope.spec.ts:149-167,199-214`. The same test serves the two different redirect targets. Its good preview is immediately replaced by the preview used for a forged registration. Assert before that replacement.
- `e2e/support.ts:6427-6435` returns the `preview` locator on the exchange. `crates/application/src/services/connector.rs:487-493` supplies the optional final address. `crates/web/src/online_material.rs:784-795` renders requested and final addresses separately. `crates/web/src/i18n/en.rs:606` supplies the final-address label. None changes.
- Existing controls: `e2e/online-material.spec.ts:118-135` checks the direct request, visible address and absent final line. `e2e/connector-scope.spec.ts:85,199-209` checks the empty list, denied hop, allowed final address and target hit. `crates/application/tests/online_material.rs:466` and `crates/adapters/tests/connector_web.rs:189-214,219` cover the underlying preview and fetch. No second unit needs these files.

## Tasks & Acceptance

**Execution:**
- [x] U1: in `e2e/connector-scope.spec.ts:206-210`, after the successful exchange, use `followed.preview.getByText(..., { exact: true })` with `toBeVisible()` for `Address: ${docsOrigin}${bounce}` and `Fetched from: ${docsOrigin}${final}`. Build both expectations from fixture paths, not the response. Leave the JSON and hit assertions in place. Stop there.
- [x] Caller: run Verification. Keep failures as failures. Do not extend waits, weaken assertions or widen the sweep to fix unrelated tests.

**Acceptance Criteria:**
- [x] Given the existing redirect preview, when the final line is absent or either line names the wrong address, U1 fails on the rendered preview, not on a request count.
- [x] Given a direct fetch or denied redirect, the unchanged controls in the Code Map still pass. Given no credentials for live hosts, U1 requires none. The only implementation diff is the two assertions in one spec.
- [x] The ticket's gates pass on the implementation revision. A green fake suite is not evidence for 11.14 and does not clear its human gate.

## Implementation Notes

## Plan Change Log

- 2026-12-24: the ticket no longer waits for 11.14 (see the epic's Notes). A green suite against the fake server is still no evidence for 11.14.

## Review Triage Log

Pass 1 (quick, 2026-12-24): no findings. The change is two assertions in one spec.

## Auto Run Result

**Verification (2026-12-24).** `connector-scope.spec.ts` and `online-material.spec.ts` passed in the full browser suites: 389 passed on PostgreSQL and 389 on Turso, 4 shards each. Format, clippy (workspace and wasm), 5,324 workspace tests, conformance, license headers, experience check with its self-test and `cargo xtask verify`: exit 0.

## Design Notes

**Scope ledger at `a8d1b070`.** `DW` means `../deferred-work.md`. Numbered sources are these local plan files: 1 `story-connector-online-tracer-plan.md`; 2 `story-connector-failures-plan.md`; 3 `story-connector-credentials-plan.md`; 4 `story-connector-scope-plan.md`; 5 `story-connector-sharing-plan.md`; 6 `story-connector-refresh-plan.md`; 7 `story-connector-git-plan.md`; 8 `story-connector-git-versions-plan.md`; 9 `story-connector-slack-plan.md`; 10 `story-connector-teams-plan.md`; 11 `story-connector-attention-plan.md`; 13 `story-e2e-suite-connector-s-05-kf-3-plan.md`; 14 `story-live-connection-check-plan.md`. A range groups records with the same decision. Anchor prefixes: `A/` = `crates/application/src/`, `T/` = `crates/application/tests/`, `P/` = `crates/adapters/src/connector/`, `W/` = `crates/web/src/`. All are read-only except U1.

| Source | Recorded item | Verdict and current evidence |
|---|---|---|
| DW:409; 1:255 | Visible final address on an allowed redirect | **Take U1.** `e2e/connector-scope.spec.ts:206-209` checks the JSON and count only. The direct negative control is `e2e/online-material.spec.ts:134`. |
| DW:409 | No-sources sentence | Gone. The topic-specific replacement is asserted in `W/online_material.rs:2182` and `e2e/connector-scope.spec.ts:85`. |
| 2:130,137,145,172 | Make the whole workbench fold fallible | Do not take. `A/services/workbench.rs:362-365,457-475,549` already exposes per-record failure. `A/services/attention/items/connector.rs:85-99` checks visibility first. Failing an entire snapshot on one invisible malformed record is not equivalent. A caller-wide migration is outside this ticket even if it preserves that distinction. |
| DW:389,425-426,814-815,834-835,840; 7:186; 8:179; 9:201; 14:29,38,81-82 | Real GitHub and Slack evidence, then fixtures for observed differences; GHES, Gitea, Graph and external web compatibility | Leave to 11.14 for GitHub/Slack only. No live claim for the others. `docs/connector-credentials.md:441-463` records D-1 through D-23: ref/contents paths, compare, merge history, link and large-file shapes, auth, rate limits, redirect, headers and token permissions; Slack shapes, error codes, membership, tombstones, limits, scopes, markup, window bounds, paging, names and permalinks; token rotation and unreachable hosts. Relevant code: `P/git.rs:294-339,350-389,534,632-680`, `P/web.rs:210-221`, `P/slack.rs:186-268,310-330,443,557,673,828,1089`. `P/fake_git.rs:515-550` follows the retained parent when there is one, not unconditionally every parent as the old ledger says. Do not rewrite either side as if it were live evidence. |
| DW:390,792; 4:167 | Per-member OAuth, tokens, vault and upstream permission | New identity and storage model. Grants select connection targets, not upstream identities (`A/ports/connector.rs:311,361,444,515`; `A/services/connector_scope.rs:13-23`). |
| DW:391,809; 6:173 | Scheduled, webhook or background refresh | New actor and budget policy. Refresh checks the requester against the registrant (`A/services/connector/refresh.rs:419-420`). |
| DW:392,396-398,511,823; 1:239-240 | Uploaded exports/archives, original bytes, Git binary/non-UTF-8 or other extensions, HTML/PDF web extraction, partial document selection | New inputs or storage semantics. `crates/domain/src/source.rs:63-70,640`, `P/web.rs:404-426`, `A/services/connector/normalize.rs:28-44,76-92`, `A/services/connector/git.rs:288-299` delimit the current paths. |
| DW:393-394,438; 5:156,164,193 | AI opt-in by connection; externally deliver connector-derived material | New disclosure policy, explicitly excluded in the pilot (`epic-connector-inputs.md:61,76`). `A/services/workbench.rs:464-469`, `A/services/connector_lineage.rs:248-307` and the eligible/ineligible candidates at `e2e/connector-journey.spec.ts:388-406` are controls. |
| DW:395,436,841,845; 10:32-38,249-258 | Teams/Graph, delegated tokens or certificates, hosted content and chat; Slack DMs, group DMs, reactions, rich attachments, emoji import or identity linking | New channels or data. Teams plan retained but dropped (`epic-connector-inputs.md:73`); domain kinds are Web/Git/Slack (`crates/domain/src/source.rs:285-291`). Slack checks DM flags and renders file counts, not files (`P/slack.rs:194-215`; `A/services/connector/conversation.rs:524-540`). |
| DW:399-402 | Query/userinfo URLs, IP-literal origins, Last-Modified versioning, private CA or mTLS | New network, secret or version policy. Preserve domain-host parsing and address refusal (`A/connectors_config.rs:74-80,869`; `e2e/online-material.spec.ts:234-251`), the ETag/digest choice (`A/services/connector/normalize.rs:76-82`; bearer override at `A/services/connector.rs:366`) and client builder (`P/web.rs:210-221`). |
| DW:406,413,418; 2:139,145-146; 7:175 | Missing fetch caps; shared test identity, per-process rate windows, multi-instance accounting, starvation and sizing | Missing caps are gone (`A/services/connector/admission.rs:100,160,186-215,273,335`). Combined accounting, fairness, queueing or new limits change admission. No U1 fetch is added. Keep per-spec members where already used (`e2e/connector-journey.spec.ts:212-219`; 13:96). |
| DW:407,416-417; 2:128 | Invisible format characters; expand denial to soft hyphen, Mongolian/Arabic controls or variation selectors | Body's controls-only gap is gone. Do not generalize the body policy to addresses/titles or widen the list. That changes accepted text, digest and revisions. `A/services/connector/normalize.rs:28-44,95-114,188`; D82 in `epic-connector-inputs.md:76`. |
| DW:408 | Isolate the loopback fixture feature or add a compile error | New build contract, not a rename. `P/web.rs:113,123,228,537` separates operational and fixture construction. No feature or dependency change. |
| DW:414-415; 2:146 | Import-again browser reload and membership loss; dedicated old-event identity check | Not worth separate journeys or another golden here. Replay after removal is covered by `T/connector_failures.rs:1255-1290`; the browser exercises recovery and import at `e2e/connector-failures.spec.ts:182-197,215-270`. Canonical registration/revision samples already exist (`crates/domain/tests/workbench_golden.rs:69-85,185-215,319-345`). These are not claims of browser reload coverage. |
| DW:422-424,427,431-432,442; 3:152-153,185,188-195 | OTel attribute denial, stdout transport traces, encoded/partial credential echoes, writable directory and non-Unix checks; HTTP middleware harness | Exported span filter exists (`crates/server/src/otel.rs:63,531`); stdout layers are separate (`:311-318,353`). Do not change either here. Encoded field checks exist; body and short-secret matching are narrower (`A/ports/connector.rs:104-112,566-573,983`). More body matching changes refusal behavior. Directory/FD guards and unsupported-platform refusal are deliberate (`P/credential.rs:108,177,230-238,592,660`). Extra HTTP harness is not refactoring: direct principal test at `crates/server/tests/connector_credential_access.rs:296-303`, transport capture at `crates/adapters/tests/connector_credentials.rs:541,609-612`. |
| DW:791; 4:141-155,167 | Bind a narrower re-grant to older registrations; allow redirected preview across a changed grant; snapshot attribution by payload instead of stream | Policy or persistence change, not cleanup. Existing tests reject the moved grant and require the material's own grant (`T/connector_scope_enforcement.rs:866,1246,1390,1418`); keep the closed domain scope contract (`crates/domain/src/connector.rs:50,119,223`). |
| DW:793,807,836,856; 6:173; 8:179; 11:165-177 | Attention for new version, loss/recovery, revocation and reviewed SHA loss/return | Gone as missing work. Items derive from current records, not separate recovery notifications (`A/services/attention/items/connector.rs:42-109,123-146,175-224`; `A/services/workbench.rs:427-455`). |
| DW:797-800; 5:144-156,195,198 | Durable copy acknowledgement, identical preview reread, extra recipient fields, expert turn ancestry, as-recorded disputes, missing official/draft exclusion rows and share replay order | Keep UI confirmation and preview version checks (`W/sharing_preview.rs:4012-4018,4087-4095`; `A/services/sharing.rs:1113-1136`). Auditing it, resetting it on identical data, changing replay order or exposing admin actions changes behavior. Recorded versus current dispute sources, expert provenance and new exclusion rows are lineage/UX changes (`A/services/connector_lineage.rs:103,264-274,324-330`; `A/services/delivery/read.rs:460-477`). Channel boundary variants are already present for Slack (`crates/domain/src/source.rs:306-312`; `P/slack.rs:212-215`), not Teams. |
| DW:804,829-831; 6:173; 8:179 | Version diff, inline/word highlights, arbitrary stored pairs, partial large diff | Simple line comparison delivered (`A/services/connector/diff.rs:84-90,315,406,516,641,675`; `e2e/connector-git-versions.spec.ts:96`). Other comparison modes are new behavior. |
| DW:805-806,808,810,857; 6:158-161,173 | Close another reporter's loss; TopicMembers restoration effects; distinguish deletion from denial; eventless conflict; combined restore/observe fault injection; additional HTTP/AI fixtures | New state rules or extra harness. Preserve registrant-only restore (`A/services/connector/refresh.rs:572,605-617`), shared loss result (`:518-539`) and moved-head conflict (`:356-381`). `A/testkit/conformance/persistence/connector_refresh.rs:196-234,299-324` checks loss, restoration and contradictory facts, not combined-batch rollback. Connector sources are AI-excluded (`A/services/workbench.rs:464-469`); no synthetic derivative. |
| DW:816-822,824-825,832-833; 7:186; 8:179 | Raw large files, LFS, even in-prefix links; public repo label; branch/tag picker; follow repo rename; provider web links; Git landing, refresh/adopt, pinned refs and path moves | Refetch/adopt delivered (`e2e/connector-git-versions.spec.ts:96,274,376`). The other requests change what is fetched, shown or tracked. Keep file/size/LFS decisions (`P/git.rs:632-680`), internal boundary (`A/services/connector/git.rs:624`), manual ref and branch tracking (`W/git_material.rs:135-145,594`), result announcement (`W/online_material.rs:934-947`) and redirect policy (`P/web.rs:215`). |
| DW:842-848; 9:188-201 | Channel grant names, Connect/Grid, window replies, blocks/canvas/huddles or attachment names, automatic boundary rewrite, ignore name-only changes, detect agreement | New fields, requests, input or semantics. Keep grant IDs (`A/services/connector/conversation.rs:747-774`), public/private state (`P/slack.rs:212-215`), names and counts as normalized text (`A/services/connector/conversation.rs:487-500,524-540`), and eventless boundary transitions (`A/services/connector/refresh.rs:556-567`). Promoting agreement is permanently excluded (`A/services/connector/conversation.rs:568-582`). Do not change ordinary failed user lookup versus transient provider failure (`P/slack.rs:557-586`) or the fake's per-user counter (`P/fake_slack.rs:689`). |
| DW:852-857; 11:166,177 | Boundary-change, transient-attempt, manual-loss and removed-connection attention; instant recipient update, external notifications, per-kind preferences, full-width material anchors | New durable facts, subscription, delivery, preference or navigation contracts. Current items are derived for eligible viewers (`A/services/attention/items/connector.rs:74-109,141,228`); transient outcomes are not events (`A/services/connector/refresh.rs:546-567`); no Share subscription (`W/attention.rs:40,2129`); the short anchor is shared by record kinds (`W/form.rs:541-555`). No SSE or attention changes. |
| DW:688; 6:173; 13:146-149 | Add connector import to the general progress registry; extend progress/floor coverage to every form and state | New wire contract or test matrix. `crates/wire/src/progress.rs:100-115` is the job registry; the existing connector journey checks pending states at `e2e/connector-journey.spec.ts:441-448,545-555` and checks the open records at `:660,776,868`. Do not add stages, clocks or coverage beyond U1. |
| 13:96-101,143-170,205-209; 8:179 | KF-3 dependent alignment and draft-part review; official/draft handoff lineage instead of concepts; fake counters as network proof; old Turso failures | Not cleanup. No new invalid lineage fixture or impact rule. Citing claims and unchanged controls are tested at `e2e/connector-journey.spec.ts:228-232,753-759`; handoff uses eligible and excluded concepts at `:388-406`; fake counters at `:517,536-537` cover only monitored paths (`P/fake_git.rs:736-752`). Do not count historical failures as current passes or patch unrelated specs. |
| 1:165-166; 2:137,145; 3:175-195; 4:133-157; 5:125-146; 6:141-163; 7:154-176; 8:148-169; 9:165-191; 11:150-168 | Already-patched review items, including late previews, receipt recovery, malformed reads, admission clock rollback, echo/FD guards, scope races, sharing privacy, refresh authority, git pins and bounded diff, Slack identity and attention reads; README counts and test wording | Not new work. Do not replay finished patches or reopen rejected count changes. Examples at HEAD: `A/services/connector.rs:472,605-609`, `A/services/connector/admission.rs:335-350`, `P/credential.rs:625-660`, `T/connector_scope_enforcement.rs:1246,1338`, `A/services/workbench.rs:387-399`, `A/services/connector/refresh.rs:356-381`, `T/git_material.rs:2169`, `A/services/connector/diff.rs:84`, `P/slack.rs:194-215,883`, `A/services/attention/items/connector.rs:46-69`. The exceptions and residuals are classified above. |
| 13:105-170; 14:42-68 | Journey amendments and live-check review patches; rejected single combined journey, UI-only seeding, denials always writing nothing and extra runbook/script checks | Not sweep work. Preserve three journeys (`e2e/connector-journey.spec.ts:462,665,781`), their existing seed and controls (`:212-232,388-406`), and the loss versus no-event distinction (`A/services/connector/refresh.rs:518-551`). Runbooks/scripts and their checks belong to their owners. |

## Verification

**Commands:** Caller only. Use the repository's existing build environment. The first browser command is the focused check. The final one is the ticket gate, not a replacement with only connector specs. Use separate existing evidence directories with `.owned` files (`scripts/verify-browser.sh:5-16`).

- `(cd e2e && npm run check:helpers && npm run typecheck)`; expect exit 0 (13:177-183).
- `scripts/verify-browser.sh . "$FOCUSED_EVIDENCE" both --project=existing --no-deps connector-scope.spec.ts online-material.spec.ts`; expect both stacks to pass, including U1 and the direct negative control.
- `cargo fmt --all -- --check`; `cargo clippy --workspace --all-targets --features ideapot-adapters/pg -- -D warnings`; `cargo clippy -p ideapot-web --features web --target wasm32-unknown-unknown -- -D warnings`; `cargo test --workspace`; expect clean results (`README.md:403-414`).
- `cargo xtask conformance`; `cargo xtask check-license-headers`; `cargo xtask experience-check`; `cargo xtask experience-check --self-test`; `cargo xtask verify`; expect all pass (`README.md:413-423`; `xtask/src/main.rs:24,246`).
- `scripts/verify-browser.sh . "$FULL_EVIDENCE" both`; expect the unfiltered PG and Turso Compose suites to pass. Do not sign off either stack from a focused rerun or an old result.
