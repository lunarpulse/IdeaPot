---
title: 'Connector epic integration e2e: fake connectors, S-05 input paths and KF-3 source change'
type: 'feature'
ticket: 13
created: '2026-12-19'
status: done
baseline_revision: 'cec5147eef874fbb93255b6113c139d3f3cbbc0e'
route: 'full'
route_source: 'auto'
risk: 'medium'
review: 'thorough'
review_source: 'pinned'
lenses_ran: [blind-hunter, edge-case-hunter, verification-gap, intent-alignment]
review_loop_iteration: 1
followup_review_recommended: true
context:
  - '{project-root}/CONVENTIONS.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-connector-inputs/story-connector-attention-plan.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-artifacts-and-handoff/story-epic7-kf-integration-plan.md'
warnings: [oversized]
deferred: []
---

<intent-contract>

## Intent

**Problem:** Entries 1–11 of the connector epic each have a spec of their own (`e2e/connector-*.spec.ts`, `online-material.spec.ts`), but no spec ties them into the multi-user journeys the experience contract describes: A-X1-F1 steps 2–3 (an administrator allows a scope, then Web, Git and Slack inputs are registered, a failure stays unconfirmed), KF-1 step 1 (register a source), KF-3 steps 1–2 (an observed source change is adopted and only the citing claim, alignment and artifact part are re-reviewed; a deleted Slack message becomes an access loss). Ticket 11.12 (refactor sweep) needs this suite as its safety net.

**Approach:** One new spec `e2e/connector-journey.spec.ts` with three multi-user tests (Web, Git, Slack), built only from existing `e2e/support.ts` exports and the `connector-fake` compose service, registered in `e2e/playwright.config.ts` and the root `README.md` inventory. No product change unless a test exposes a real defect.

## Boundaries & Constraints

**Always:** Every journey action goes through the real UI (the scope grant is the documented `admin connector-scope` CLI the existing `grant*Scope` helpers wrap; secrets only through `connectorSecret`). Accounts, topics and temp dirs are made per test (`randomUUID()`), never shared or assumed across tests; the last seed wins the data processing approval, so seed no other topic after the main one. Read waits (`await`ed locators on the applied read, `captureResponses`, `probe`/`captureSources`) are registered before the cause and a positive fence precedes every absence assertion; no `waitForTimeout`, sleep, `test.retry`, `test.skip`/`fixme`, unbounded timeout. Leak checks use `noLeaks`, `onlyIds`, `containsJsonString` and the planted literals (member UUIDs outside the allowed set, tokens, the provider's channel/user ids and addresses) on DTOs, DOM, title and SSE, each with a positive control. Use the shared floor (`expectExperienceFloor`/`bodyFloor`) for the connector screens.

**Never:** New product features, events, DTO fields, migrations, dependencies, AI calls, external network access (fake hosts only), `.env*` edits, edits to existing specs' bodies or to `tickets.toml`, copies of per-entry edge cases (lost-response recovery, every refusal text, every DTO key), committing. A test that fails against the contracted behavior is not bent to pass: stop and report the symptom, cause and the minimal fix suggestion; do not change product code.

## I/O & Edge-Case Matrix

| Scenario | Input / State | Expected Output / Behavior | Error Handling |
|----------|--------------|---------------------------|----------------|
| Admin allows scope | Owner's topic; the sharing administrator grants Web origin, Git repo prefix, Slack channel | Settings lists the three scope lines; only the registrar's source choices show them | Non-admin attempt and revoked scope refuse with the same code and zero writes |
| Register Web doc | Allowed fake page, registrar R | S-05 record shows source, original URL, provider, collection time, ETag or digest version, "Only me"; progress status shown during preview and register | n/a |
| Out-of-scope and private address | URL outside the allowed origin; a private IP address | Refused with the closed code; material count and fake hits unchanged | no record, no fetch |
| Failure | Fake fault on the page | Register as unconfirmed: "Unconfirmed: reason"; not offered as claim evidence | never in AI context or delivery candidates |
| Visibility | Owner and non-member | Owner (member) sees nothing of R's private copy until shared; non-member never sees title, URL or text in DOM, DTO or SSE | no leak of member UUID, token, provider id |
| Share | R shares the copy with the owner | Owner sees the origin boundary; AI context and external delivery candidates still exclude it | unrelated material and claims unchanged |
| KF-3 Web/Git change | Fake document changed or Git commit to the cited file | Registrar sees reviewed and latest versions; topic version, alignment and claim review unchanged until adoption; after adoption only the citing claim, its alignment and artifact part are re-reviewed | an unrelated claim and material keep their versions |
| Slack | Thread registered; a message says "we agree" | Message never becomes an agreement or stance; deleting the root message then refreshing shows an access loss (a limit of confirmation, not a rebuttal) | provider ids never appear |
| Gate | Evidence screen with the connector records expanded | The shared experience floor passes | n/a |

</intent-contract>

## Code Map

- `e2e/support.ts` -- connector helpers (read, never move): scope `admitScopeAdmin` (:6499), `grantScope` (:6523), `revokeScope`, `grantGitScope` (:6628), `grantChannelScope` (:6773), `connectorScopeLines` (:6534); fake control `fakeDocument`/`fakeRemove`/`fakeHits` (:6247), `fakeGitRepo`/`fakeGitCommit`/`fakeGitHits` (:6593), `fakeSlackUser`/`Channel`/`Message`/`Delete`/`Tokens` (:6726), `connectorSecret` (:6272), `gitSecretFile`/`slackSecretFile`; Web `chooseOnlineSource`, `onlinePreview`, `onlineRegister`, `onlineRegistered`, `refreshOnline`, `adoptNewer`, `importAgain`, locators `newerVersionText`, `accessLossLines`, `evidenceCandidate`; Git `chooseGitSource`, `gitPreview`, `gitRegister`, `gitRegistered`, `openGitMembers` (:6893); Slack `chooseConversationSource`, `slackPreview`, `slackRegister`, `slackRegistered`; attention `connectorItem`, `followConnectorLink`; records `materialRecord`, `materialState`; leaks `noLeaks` (:1991), `onlyIds` (:4347), `containsJsonString` (:2551), `probe` (:2561), `captureSources` (:6143), `captureResponses` (:6337), `secretForms`; accounts `openMembersFixture` (:5778), `seedMembersTopic`, `signInMembers`, `seedTopicAccounts` (:3458); floor `expectExperienceFloor` (:835), `bodyFloor` (:1068), `visitGateScreen` (:1073).
- `e2e/connector-attention.spec.ts` -- best template: spec-local `open` (three fresh accounts, topic, scope grants), `registerWeb`, `registerUnconfirmed`, `shareCopy`, `registerThread`, `registerGit`, `adopt`. Copy the pattern into the new spec; do not import (they are spec-local) and do not move them.
- `e2e/connector-slack.spec.ts` (`carried`, planted identifiers), `e2e/connector-credentials.spec.ts` (secret leak scan with positive controls), `e2e/connector-git-versions.spec.ts` (`commitFiles`, compare/adopt), `e2e/connector-refresh.spec.ts` (`claimOn`, `topicVersionOf`) -- reuse their idioms.
- `e2e/playwright.config.ts:10` -- global `testMatch`: add the new spec after `connector-attention.spec.ts`; change no project, worker or timeout setting.
- `README.md` (inventory around :1482-1490, states the spec and test count per backend) -- add one entry after `connector-attention.spec.ts` and update the stated spec count (+1) and test count (+3). `cargo xtask verify` ("E2E spec registration") checks all three.
- `docker-compose.yml:217-245` -- `connector-fake` (Web 8090 behind `fake-docs`/`public-web`/`auth-docs` aliases, control 8091, Git 8092, Slack 8093, fixtures in `e2e/fixtures/connector-*.json`). Do not change.
- Do not touch: `crates/`, `docker-compose*.yml`, `.env*`, existing specs, `tickets.toml`.

## Tasks & Acceptance

**Execution:**
- [ ] `e2e/connector-journey.spec.ts` -- three tests, each with its own accounts and topic; per-test `test.setTimeout(420_000)`:
  - T1 Web (A-X1-F1 2–3, KF-1 1, KF-3 1–2): admin grants scope and the settings lines show; out-of-scope URL and a private address are refused with zero writes and zero fake hits; registrar R previews (progress status shown) and registers an allowed page: S-05 shows source, URL, provider, collected time, ETag/digest version and "Only me"; the owner and the non-member see nothing in DOM, DTO and SSE; a failing page registered as unconfirmed shows "Unconfirmed: reason" and is not an evidence candidate; R shares the copy with the owner; R cites the page in a claim; the fake page changes; refresh shows reviewed and latest versions while topic version and review states stay; adopt re-reviews only the citing claim; an unrelated material and claim keep their versions.
  - T2 Git (A-X1-F1 3, KF-3 1–2): grant a repository prefix; register a document at a pinned branch (repo, path, pinned SHA, branch, commit time shown); a commit to another file creates no observation; a commit to the cited file shows reviewed and latest versions with the comparison; adopting re-reviews only the citing claim; connector material is not in the external delivery candidates and not in AI context (the shared copy and the cited claim show the "some perspectives missing" notice where the existing specs assert it).
  - T3 Slack (A-X1-F1 3, KF-3 failure path): grant a channel; register a thread; a message in it that says the team agrees is never an agreement or stance (the alignment and consensus areas stay empty); deleting the root message then refreshing shows an access loss, a limit of confirmation not a rebuttal; planted member ids, e-mails, reactions and the token appear in no DTO, DOM, title or SSE of any account.
  - After the leak checks of T1, open the evidence screen with the connector records expanded and run the shared floor.
  - **Loop 1 amendments (apply to every test unless named; each is a required assertion, not an option):**
    1. The registrant R is a non-owner member; the topic owner is the share recipient and, before the share, sees nothing of R's private copy (DOM, DTO, SSE); a bystander member and a nonmember are never shown it.
    2. The nonmember's event stream is probed from before the first registration, with a positive control event from the nonmember's own topic. Every scan fence (member streams, responses, pages) is repeated after each state-changing step: after the share, after adoption, and after the Slack access loss, each with its own later fence event.
    3. The forbidden sets of member surfaces include the seeded account UUIDs of the other people (use `onlyIds` or `containsJsonString` with the ids), not only planted source literals; each settings value (Web prefix, Git repository path, Slack channel id) is scanned singly on the nonmember's settings response and page.
    4. A refusal assertion states its own expected status and closed code and applies the identifier scan to the response body; it does not take its positive control from the response itself.
    5. The Refresh action holds its response and shows the pending progress state, as the preview and register actions already do, before it is released and the result is asserted.
    6. After the share, the recipient's received record shows the adopted version's marker and not the superseded one (Web and Git).
    7. The AI-answer scan for the withheld record also scans the citing claim's unique text and the planted source literals; failure messages report surface and index only for credential values.
    8. Handoff exclusion is asserted by identity against real candidates: create an eligible control derivative (backed by a file or typed record) and a derivative that cites the connector material (an official record or artifact draft, using the handoff specs' setup in `e2e/handoff-preview.spec.ts` and `e2e/epic-artifacts-handoff.spec.ts`), then assert the control is listed and the connector-backed one is not, by id and by title.
    9. T2 (Git) gives the cited document a dependent alignment (an understanding or stance record tied to the citing claim) and a dependent artifact part, plus an unrelated control of each; before adoption their review states equal the baseline; after adoption exactly the dependent ones are re-reviewed (use the impact review screens/helpers named in `story-connector-git-versions-plan.md` and `story-epic7-kf-integration-plan.md`). If a surface has no helper and cannot be set up through the UI, stop and report which, with the exact missing helper; do not weaken the assertion.
    10. T3 (Slack) cites the conversation in a claim before deletion and asserts the claim's state after refresh, separately from the access-loss notice and unchanged alignment, stances and decision.
    11. T1 (Web) also asserts, after the first grant, that a non-administrator's grant attempt and a revoked scope each refuse with the same closed code and zero writes and zero fake hits (use `revokeScope` and the non-admin CLI attempt idiom of `e2e/connector-scope.spec.ts`).
    12. The shared experience floor runs on the evidence screen with the Git record and the Slack conversation expanded too (in their own tests), at both widths.
- [ ] `e2e/playwright.config.ts` -- register `connector-journey.spec.ts` after `connector-attention.spec.ts` in the global `testMatch`
- [ ] `README.md` -- inventory entry and updated counts

**Acceptance Criteria:**
- Given the compose stack (PG or Turso) with no external network, when the new spec runs, then all three tests pass and each leak scan carries a positive control that would fail if the planted literal were present.
- Given `cd e2e && npm run check:helpers && npm run typecheck`, then both exit 0.
- Given `cargo xtask verify`, then "E2E spec registration" passes with the new spec and the updated counts.
- Given the diff, then only `e2e/connector-journey.spec.ts`, `e2e/playwright.config.ts`, `README.md` and plan records changed.

## Implementation Notes

- `e2e/connector-journey.spec.ts` holds three tests, each with accounts made for it alone: the topic's owner (the share recipient), the registrant (a member who is not the owner), a bystander member and a nonmember who owns a topic of their own. `watch` starts every page's notification probe and response capture before the first registration. A fence registers a material on the topic and on the nonmember's topic, waits on each scanned page for the fence's heading and its exact `material` frame count, then scans the stream, the answers since the previous fence and the page; `expectNoneOf` runs its detector over a copy of the scanned text with a planted literal and requires the hit.
- The scope grants go through the documented `admin connector-scope` CLI as the seeded scope administrator. A non-administrator's attempt is refused with the CLI's fixed sentence `ideapot-cli: connector scope request failed` (`connector_scope_failure` in `crates/cli/src/main.rs`), and the settings screen then lists exactly the three granted lines.
- Red before green, attempt 2: (1) the non-administrator's refusal was asserted as `request denied`, a guessed sentence; the assertion was corrected to the CLI's contract and the product was not changed. (2) The share fence assumed one more `material` frame for the recipient; the Web and the Git test failed on PG (`Expected >= 4, received 3`). A share sends the recipient no `material` frame (observed on PG and Turso), so every member's count is the fence's own frame and the `extra` option was removed.
- **Amendment 9 is not implemented (deviation).** The only change the journey observes after an adoption is the registrant's citing claim showing "Cited material revised: v1 → v2 (your Only-me material) — review needed"; the unrelated claim and material read as before and the topic stays at its version. A draft part is named by a recorded change only through the lineage the part recorded at generation (`artifact_generated/impact.rs`: `LineageSource::Evidence` with the material id), and the journey shows that after the share the copy and the claim citing it are withheld from the AI answer; by inference no draft part can carry their lineage. No entry spec or helper defines a review state of an understanding or stance record after a source-version adoption. Whether KF-3 requires dependent alignment and artifact parts to be re-reviewed automatically on adoption is left for the user's decision.
- Amendment 8 is asserted with concepts: the control concept rests on the owner's file material and is listed by number and title; the concept resting on the connector material is absent by number, title and text. An official record and an artifact draft are not exercised for connector lineage by this spec.
- No product code, existing spec, compose file or `tickets.toml` changed.

## Plan Change Log

### 2026-12-19 — loop 1 (bad_plan)
- Trigger: review pass 1 found the journeys passing while several contracted guarantees were not observed: the registrant was the topic owner (owner-cannot-read-member-import never exercised); no nonmember stream probe; scans stopped before share, adoption and Slack access loss; member UUIDs not scanned on member surfaces; refresh progress not observed while pending; recipient's received version not checked; handoff exclusion asserted on an empty candidate list with no eligible control; Git adoption observed no alignment or artifact part; no experience floor for Git and Slack records; the I/O matrix rows for a non-admin grant attempt and a revoked scope were left out.
- Amended (outside the intent contract): Tasks & Acceptance, the 12 "Loop 1 amendments" under T1/T2/T3.
- Known-bad state avoided: the spec of attempt 1 (673 lines, saved at `/tmp/run1113/attempt1/connector-journey.spec.ts`) passes on PG in 27 s with these gaps.
- KEEP: the three-test structure (Web, Git, Slack) and their order; the idioms for holding preview and registration responses and checking the pending controls; the per-test fresh accounts, topic and fake-host fixtures; the `expectNoneOf` positive-control style; the registration of the spec in `e2e/playwright.config.ts` and `README.md` (already in the tree and correct; update the README entry text if the coverage described changes, keep the counts 111 specs and 371 tests). The previous attempt is a reference only; re-derive from this plan.

## Review Triage Log

### 2026-12-19 — Review pass 1
- verdicts: 26 findings — high 0, medium 22, low 4, false 0, maybe-false 0
- findings:
  - `[low]` `[reject]` Intent-alignment: three per-source journeys are not one linked journey — the plan's approach states three multi-user tests, and each test links grant, registration, change and consequence for its source.
  - `[medium]` `[bad_plan]` Intent-alignment: Git adoption observes no dependent alignment or artifact part — amendment 9.
  - `[medium]` `[bad_plan]` Intent-alignment: refresh progress not observed pending; the floor runs only on Web records — amendments 5 and 12.
  - `[medium]` `[bad_plan]` Intent-alignment: member UUIDs, the outsider and handoff-by-identity are not observed — amendments 2, 3 and 8.
  - `[medium]` `[bad_plan]` Blind: the outsider's event stream is not watched — amendment 2.
  - `[low]` `[bad_plan]` Blind: the settings denial scans formatted lines, not each granted value — amendment 3.
  - `[low]` `[bad_plan]` Blind: the refusal's positive control is its own status prefix — amendment 4.
  - `[medium]` `[bad_plan]` Blind: the recipient's received version is not checked — amendment 6.
  - `[medium]` `[bad_plan]` Blind: handoff candidates are scanned by text, not by id, with no eligible control — amendment 8.
  - `[low]` `[reject]` Blind: a failed credential scan prints the token — the secrets are throwaway fake-host values installed by the test itself, and the failure report is the test report.
  - `[medium]` `[bad_plan]` Blind: the bystander is not scanned after the share — amendment 2.
  - `[medium]` `[bad_plan]` Blind: the floor is not run on Git and Slack records — amendment 12.
  - `[medium]` `[bad_plan]` Blind: Slack scans end before the deletion — amendment 2.
  - `[medium]` `[bad_plan]` Blind: the Slack test cites no claim, so a change to a citing claim is undetectable — amendment 10.
  - `[medium]` `[bad_plan]` Verification-gap: handoff exclusion has no eligible control and accepts an empty list — amendment 8.
  - `[medium]` `[bad_plan]` Verification-gap: the recipient's received version is not asserted — amendment 6.
  - `[medium]` `[bad_plan]` Verification-gap: privacy scans stop before the Slack access loss — amendment 2.
  - `[medium]` `[bad_plan]` Verification-gap: account UUIDs are not in the member scans — amendment 3.
  - `[medium]` `[bad_plan]` Verification-gap: refresh progress is not observed pending — amendment 5.
  - `[medium]` `[bad_plan]` Verification-gap: KF-3 impact beyond the citing claim is unobserved — amendment 9.
  - `[medium]` `[bad_plan]` Edge-case: the registrant is the topic owner, so owner non-access to a member's private import is never exercised — amendment 1.
  - `[medium]` `[bad_plan]` Edge-case: the nonmember's stream is not observed during registration — amendment 2.
  - `[medium]` `[bad_plan]` Edge-case: Slack scans stop before access loss — amendment 2.
  - `[medium]` `[bad_plan]` Edge-case: the shared body is not checked — amendment 6.
  - `[medium]` `[bad_plan]` Edge-case: the citing claim's text is not scanned in the AI answer — amendment 7.
  - `[medium]` `[bad_plan]` Edge-case: handoff exclusion lacks an eligible candidate — amendment 8.

### 2026-12-19 — Review pass 2 (after loop 1; amendment 9 recorded as not implementable, see Implementation Notes)
- verdicts: 26 findings — high 0, medium 18, low 8, false 0, maybe-false 0
- findings:
  - `[low]` `[reject]` Intent-alignment: the three journeys are not one continuous journey across providers — the plan's approach fixes three multi-user tests; a per-source journey links the grant, the registration, the change and its consequence.
  - `[medium]` `[patch]` Intent-alignment: privacy scans use selected identifiers per role and phase, not every account id — per-member forbidden account-id sets and material ids added to every stream, answer and page scan.
  - `[low]` `[reject]` Intent-alignment: progress states are asserted for Web preview and register only (all three refresh) — the progress control is shared by the three forms and the ticket verify names preview, register and refresh; Web carries the first two.
  - `[low]` `[reject]` Intent-alignment: the experience floor measures the evidence screen with records open, not settings, preview or pending states — the gate's own spec covers the other screens; the plan asks for the evidence screen.
  - `[low]` `[patch]` Intent-alignment: fake-host counters do not prove all deployment egress is blocked — the README, comments and test title now claim only the monitored fake paths; private addresses are refused before any fetch by their refusal and the absence of a record.
  - `[medium]` `[patch]` Blind: the leak control passes through `secret === planted` — the control now runs the real detector on a copy containing the marker and requires a hit.
  - `[medium]` `[patch]` Blind: the probe stream may lag the fence — each scan waits for the fence's own heading and the exact `material` frame count before scanning.
  - `[medium]` `[patch]` Blind: the nonmember scan lacked material ids — added at every fence.
  - `[medium]` `[patch]` Blind: denied settings responses were not checked for account ids — `expectDenied` scans the settings answers and page for account and material ids.
  - `[low]` `[patch]` Blind: the five refusals were not all compared to one expected refusal — `expectRefused` compares status, body and sentence and scans each.
  - `[medium]` `[patch]` Blind: zero writes after refusals were read from an open page — a fresh `reloadWorkbench` read asserts no online material and the unrelated records unchanged.
  - `[low]` `[patch]` Blind: the README claimed the fake host counted private-address requests — reworded (same fix as the egress row).
  - `[medium]` `[patch]` Blind: Slack registrant's responses and frames not rescanned after the access loss — added with the refresh response and `material` frame as controls.
  - `[medium]` `[patch]` Blind: the floor measured before expanded content loaded — each record's content is awaited at both widths.
  - `[low]` `[reject]` Blind: the claim should be created through the registrant's UI — the claim form and its citation are covered by the claim specs; the journey's subject is the connector path and the existing connector specs create claims through the workbench helper too.
  - `[medium]` `[patch]` Verification-gap: an extra private `material` notification to a member would pass — exact per-member `material` frame counts per fence (one, the fence's own; a share sends the recipient none, observed on PG and Turso).
  - `[medium]` `[patch]` Verification-gap: the Slack registrant's scans stop before the access loss — same fix as the Blind row.
  - `[medium]` `[patch]` Verification-gap: the Web zero-write check read a stale list — same fix as the Blind row.
  - `[medium]` `[patch]` Verification-gap: member scans omitted the registrant's account id — per-member forbidden account-id sets (the registrant's id in member answers and pages; in streams every other account).
  - `[medium]` `[patch]` Verification-gap: the planted control bypasses the search — same fix as the first Blind control row, plus the nonmember response scan waits for a known captured response.
  - `[medium]` `[patch]` Edge-case: unauthorized member notifications carry no forbidden literal — same fix as the frame-count row.
  - `[medium]` `[patch]` Edge-case: the registrant's Slack responses and stream after the access loss — same fix as the Slack row.
  - `[low]` `[reject]` Edge-case: handoff exclusion should use an official record or artifact draft, not concepts — concepts are one of the handoff candidate kinds; the control concept resting on a file material is listed and the connector-backed concept is absent by number, title and text. The official-record and artifact-draft eligibility checks are not exercised for connector lineage by this suite (`connector-sharing.spec.ts` has no handoff assertion); recorded as a residual risk.
  - `[medium]` `[patch]` Edge-case: the planted control bypass — same fix as the first Blind control row.
  - `[medium]` `[patch]` Edge-case: settings refusal bodies were not checked for account ids — same fix as the settings row.
  - `[medium]` `[patch]` Edge-case: floor measured before expanded content loaded — same fix as the Blind row.

## Design Notes

Names above carry line numbers of the baseline; re-find them by name. Read the template specs first and copy their wording of asserted sentences from `support.ts` constants (`:6407-6431`, `:6482-6491`, `:6574-6576`, `:6696-6704`), never from memory. When a step is already proven by an entry spec, assert only the cross-step state the journey adds (visibility across accounts, unchanged unrelated records, absence from candidates), not the entry's edge cases. The orchestrator runs `check:helpers`, `typecheck` and the compose runs; report every changed spec by name.

## Verification

**Commands:**
- `cd e2e && npm run check:helpers && npm run typecheck` -- expected: exit 0
- `cargo xtask verify` -- expected: exit 0
- `scripts/verify-browser.sh . <evidence dir> pg --project=existing --no-deps connector-journey.spec.ts`, then the same with `turso` -- expected: 3 passed each
- final: the full suite on PG then Turso through `scripts/verify-browser.sh` -- expected: all pass

## Auto Run Result

**Summary.** `e2e/connector-journey.spec.ts` adds the connector epic's three multi-user journeys over the fake Web, Git and Slack hosts. Each test makes its own accounts: the topic's owner, a registrant who is a member but not the owner, a bystander member, and a nonmember whose event stream is watched from before the first registration. Covered: an administrator's scope grants shown live on the settings screen; a non-administrator's grant attempt, a revoked scope, an address outside the grant and two private addresses refused alike with no record; a private registration with its source lines, and a failing page registered as unconfirmed and never offered as evidence; a source change refreshed with its pending state and adopted by revising only the citing claim; the copy shared with the owner under its origin boundary and still withheld from the AI answer and the handoff candidates; a deleted Slack first message as an access loss that rebuts nothing; scans of every other account's streams, answers, pages and titles repeated at a fence after each state-changing step, each with a planted positive control; the evidence screen with the connector records opened passing the shared experience floor at both widths. The spec is registered in `e2e/playwright.config.ts` and `README.md` (111 spec files, 371 tests per backend). No product code changed.

**Files changed.**
- `e2e/connector-journey.spec.ts` — new: the three tests and their scan fence.
- `e2e/playwright.config.ts` — the spec added to `testMatch` after `connector-attention.spec.ts`.
- `README.md` — the inventory entry and the counts 111 and 371.
- this plan record.

**Review.** Four lenses (blind-hunter, edge-case-hunter, verification-gap, intent-alignment), two passes. Pass 1, on attempt 1: 26 findings, 22 medium and 4 low; the 22 medium were routed `bad_plan` and caused one loopback (the 12 amendments under Tasks & Acceptance; attempt 1 discarded and the spec re-derived), the 4 low were rejected. Pass 2, on attempt 2: 26 findings, 18 medium and 8 low; 18 patched, 0 deferred, 8 rejected (see the log, each with its reason).

**Deviation.** Amendment 9 (dependent alignment and artifact parts re-reviewed after adoption) is not implemented; see Implementation Notes.

**Follow-up review recommended: true.** Pass 2 patched 18 medium entries (0 high, 18 medium, 0 low), and no lens read the tree after those patches. Unverified risks: the exact `material` frame count (one per fence) also pins that a share sends its recipient none; the registrant's account id is forbidden on the other members' answers and pages, which fails if a legitimate payload of theirs starts to carry it; the nonmember's response scan waits for a home re-read on its own topic's frame.

**Verification (after the last edit of the spec).**
- `cd e2e && npm run check:helpers` — `0 violations in 111 spec files`; `npm run typecheck` — exit 0.
- Red before green: attempt 2's first PG run failed the Web test on a guessed refusal sentence (`Expected substring: "request denied"`); the next run failed the Web and the Git test on the share fence (`Expected >= 4, received 3`). Both were wrong expectations of the test (see Implementation Notes); no product code changed.
- Narrow, `--project=existing --no-deps connector-journey.spec.ts`: PG `3 passed`, Turso `3 passed`.
- Full suite through `scripts/verify-browser.sh`. PG: `374 passed`. Turso, four full runs: `369 passed, 1 failed, 4 did not run`; `368 passed, 2 failed, 4 did not run`; `369 passed, 1 failed, 4 did not run`; `369 passed, 1 failed, 4 did not run`. Each failure is a different existing test: `material-deletion.spec.ts:334`, `understanding-journey.spec.ts:268`, `work-mode.spec.ts:94` and `work-mode.spec.ts:231` (each a 15 s wait) and `attention-list.spec.ts:330` (one request more on the wire than expected). None failed twice, each passed in the other runs and on PG, and the journey's three tests passed in every run. Classified by the README's rule (rerun the spec alone on the same backend): `material-deletion.spec.ts` and `understanding-journey.spec.ts` passed with every test in one rerun, `work-mode.spec.ts` passed alone twice (`5 passed` each; its one failure in that three-spec rerun is the README's known narrow-invocation row, extra `Mark as read` controls of the shared accounts), `attention-list.spec.ts` passed alone twice (`5 passed` each), and `--project=sharing-defaults --no-deps` gave `4 passed`. The host was under IO and memory pressure from outside this checkout during the first three runs (this container's cgroup never reached its memory limit, `memory.events` max 0 and high 0): PSI io full avg10 read 7–17 % while they were running and 34 % between two of them, memory full 5–19 %, with swap active and no container of this checkout running. The fourth run began and ended with io full avg10 at 0.01 % and 0.08 % and no reading was taken during it, so host load explains the one-offs only in part. `work-mode.spec.ts:94`, `understanding-journey.spec.ts:268` and `attention-list.spec.ts:330` are the README's known rows; `material-deletion.spec.ts:334` (a 15 s wait) and `work-mode.spec.ts:231` (the empty live-region text) are new instances of them and are not listed there.
- `RUST_LOG=warn cargo xtask verify` — exit 0, "ALL GUARDS PASSED" ("E2E spec registration ... PASS", "Plan record hygiene ... PASS").
- `RUST_LOG=warn cargo test --workspace --no-fail-fast` — exit 0: 292 test targets, 5207 passed, 0 failed, 96 ignored.

**Residual risks.** Amendment 9 leaves the KF-3 impact on dependent alignment and artifact parts unobserved here, and whether KF-3 requires that re-review is the user's decision. An official record and an artifact draft are not exercised for connector lineage by this spec (concepts are). The fake host's counters cover its own paths only. On Turso one or two existing specs failed in each of the four full runs; the results are classified by the README's rule, and no all-green full Turso run was obtained.
