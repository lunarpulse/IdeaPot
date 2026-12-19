---
title: 'Pilot evaluation procedure, real-model checklist and blank record forms'
type: 'chore'
ticket: 9
created: '2026-12-19'
status: done
baseline_revision: '4b9e0c0c9074636383e08dca8c94b527f029212b'
route: 'full'
route_source: 'auto'
risk: 'medium'
review: 'thorough'
review_source: 'pinned'
lenses_ran: [blind-hunter, edge-case-hunter, verification-gap, intent-alignment]
review_loop_iteration: 0
followup_review_recommended: true
context:
  - '{project-root}/docs/pilot-records.md'
  - '{project-root}/scripts/check-pilot-records.sh'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-facilitation-initiative/internal-use-2/session-guide.md'
warnings: [oversized]
deferred: []
---

<intent-contract>

## Intent

**Problem:** Open decision OQ-3 (D82, spec A4) says the SM-1–SM-3 and SM-C1–SM-C3 evaluation is one real case, confirmed item by item by the participants themselves and observed by a facilitator, with no numerical targets, no commercialization judgment and no hidden behavior collection. No procedure, real-model checklist or blank form exists yet; 13.20 (real-model run on a synthetic case) and 16.1 (the real case) need them.

**Approach:** One English document `docs/pilot-evaluation.md` holds the rules, the procedure, a blank participant form, a blank facilitator observation form and a blank real-model checklist. A small offline checker (`scripts/check-pilot-evaluation.sh`, `--template` and `--self-test`, run by `cargo xtask verify`) keeps the committed document a complete, unfilled template. No product code, no instrumentation.

## Boundaries & Constraints

**Always:** Participant answers are written by the participant; an agent or facilitator never fills a participant field. The affected person's SM-C2 confirmation and the human review of Korean sentence meaning are never marked passed without that person. The existing SM-C1/SM-C2 waiver (12.14 closing decision 2026-11-22, `epic-experience-conformance/epic-experience-conformance.md` Notes) is carried forward, not replaced or edited. Pseudonyms P1…Pn and roles only. English text, default locale (epic-pilot-readiness Note 2026-11-22).

**Never:** Numerical targets, pass/fail scores, commercialization judgment, screen recording, key or click logging, analytics, any change under `crates/`, `e2e/`, `docker-compose*.yml` or `.env*`, edits to `internal-use-1` or `internal-use-2` forms, filled-in answers or invented operator evidence.

</intent-contract>

## Code Map

- `docs/pilot-records.md`, `scripts/check-pilot-records.sh` -- precedent: fixed `##` sections, `- <field>: <value>` lines, placeholder = unfilled, `--template`/`--self-test` run by xtask. Mirror its style, far smaller.
- `xtask/src/main.rs:250` (`run("Pilot records sheet", run_pilot_records_check())`) and `run_pilot_records_check` near line 851 -- add a sibling `run("Pilot evaluation sheet", run_pilot_evaluation_check())`.
- `_bmad-output/initiative-ideapot-shared-context/epic-facilitation-initiative/internal-use-2/session-guide.md` -- source of the wording of the progress, draft-proposal and automatic-question steps (UI labels: `Private questions`, `Ask privately`, `Check breadth and depth`, `AI claim drafts`, `Contribution form`, `Verification state`, `Start automatic questions`, `Stop automatic questions`, S-12 Settings, `Asked of`, `Visible to`).
- `crates/web/src/i18n/en.rs` -- exact notice texts: `Some perspectives are missing.` (`PartialMissing`), `Some related members' perspectives are missing.` (`MissingPerspectives`).
- Do not touch: `docs/pilot-records.md`, `internal-use-*`, `crates/`, `e2e/`.

## Tasks & Acceptance

**Execution:**
Group A (checker; do first, then stop and report):
- [x] `scripts/check-pilot-evaluation.sh` -- checker per Design Notes (`--template`, `--self-test`, `--file`) -- first test: runs red while `docs/pilot-evaluation.md` is absent
- [x] `xtask/src/main.rs` -- `run_pilot_evaluation_check` (both flags) and its `run(...)` line after "Pilot records sheet"

Group B (document; start only once `## Implementation Notes` says `Group B released`, otherwise do nothing):
- [x] `docs/pilot-evaluation.md` -- the document per Design Notes -- makes `--template` green

**Acceptance Criteria:**
- Given the document, when read, then each of SM-1, SM-2, SM-3, SM-C1, SM-C2, SM-C3 has a participant question and a response field, a facilitator observation form exists, and a blank real-model checklist covers answer uncertainty, the "some perspectives missing" notice, progress, limit exhaustion, wording that avoids judging a person, no preselected verification state in claim drafts, visible reasons for automatic questions, answers in the screen locale's language, the meaning of Korean sentences and the affected person's SM-C2 confirmation.
- Given the participant form and the checklist, then both include the Korean-sentence-meaning item and the affected person's SM-C2 confirmation, each stating it is not passed without that person and that the existing waiver is unchanged.
- Given the diff, then nothing outside `docs/`, `scripts/check-pilot-evaluation.sh`, `xtask/src/main.rs` and plan records changed, and no behavior instrumentation exists.
- Given a field removed, duplicated, filled in or renamed in the document, then `scripts/check-pilot-evaluation.sh --template` exits 1 naming it.

## Implementation Notes

- Group A done (orchestrator-observed): `scripts/check-pilot-evaluation.sh --template` exits 1 (`docs/pilot-evaluation.md:0: document: cannot read`) before the document exists, `--self-test` exits 0. The script also has a default mode that checks a filled copy (every blank field filled); the checker reports slugged names such as `participant-form.sm-1.response`. Field-like `- name: value` lines inside prose sections are ignored by the checker, so avoid them there.
- Group B released.

## Plan Change Log

## Review Triage Log

### 2026-12-19 — Review pass
- verdicts: 20 findings — high 0, medium 13, low 6, false 1, maybe-false 0
- findings:
  - `[medium]` `[patch]` Intent-alignment: each person copies only their own section, but the filled-copy mode needed the whole document, so a correctly filled form failed — confirmed in the title and section rules applied in the default mode. Fix: the filled-copy mode was removed; the script checks a file as a template only.
  - `[low]` `[reject]` Intent-alignment: the checker proves Markdown structure, not that screens show the right text — a docs-only ticket has no product surface to run, and the ticket's verify is about the document's content.
  - `[medium]` `[patch]` Verification-gap: no self-test mutated one empty answer of a filled copy — moot after the filled-copy mode was removed (same root cause as the first row).
  - `[medium]` `[patch]` Verification-gap: the filled-copy mode required every section — same root cause as the first row; removed.
  - `[medium]` `[patch]` Verification-gap: an answer typed on an indented continuation line under an intact placeholder passed `--template` — confirmed in the line parser. Fix: a nonblank line after the first field line of a form section that is not exactly `- <name>: <value>` is `unexpected text after fields`; three self-test mutations added (continuation line, two-space field line, stray line).
  - `[medium]` `[patch]` Verification-gap: Recording deleted every copy while the 13.20 checklist copy must be kept. Fix: transcribe to the Notes line, file the sanitized checklist in the deployment record, then delete the working copies.
  - `[medium]` `[patch]` Blind: whole-document requirement fails a standalone form copy — same root cause as the first row; removed.
  - `[medium]` `[patch]` Blind: `sm-1.question` asked participants to write case content, against the privacy rule. Fix: the question asks whether they could explain; answers are yes/partly/no/not sure; the explanation is said aloud only.
  - `[medium]` `[patch]` Blind: one SM-C1 answer cannot hold mixed results, which could lose an `increased`. Fix: one answer per dimension; `increased` in any counts for the closing decision.
  - `[medium]` `[patch]` Blind: Recording deletion versus retained checklist — same root cause as the retention row; fixed with it.
  - `[low]` `[patch]` Blind: the filled-copy mode accepted any non-empty outcome and a person-only pass with an absent-confirmation marker — moot after the mode was removed (a template holds no filled values).
  - `[low]` `[patch]` Blind: a placeholder inside a filled answer passed the filled-copy mode — moot after the removal; in template mode a blank field must equal the placeholder exactly.
  - `[low]` `[reject]` Blind: the checker ignores the bodies of the prose sections, so deleting a stop-condition list passes — a text-presence guard on prose is brittle and the plan scopes the checker to sections and fields; the document diff is reviewed by people.
  - `[low]` `[reject]` Blind: fence matching ignores delimiter and length — a `~~~` line inside a backtick fence needs a nested example the document does not have; the fix adds parser state for no reachable case.
  - `[false]` `[reject]` Edge-case: `cargo xtask verify` depends on an uncommitted `scripts/check-connector-override.sh` — that script and its xtask registration are another party's 11.14 work in the same checkout, not part of this change; this commit takes only this change's hunks of `xtask/src/main.rs`.
  - `[medium]` `[patch]` Edge-case: an answer on a continuation line under an intact placeholder passes `--template` — same root cause as the continuation row; fixed with it.
  - `[medium]` `[patch]` Edge-case: filled-copy mode needs the whole document — same root cause as the first row; removed.
  - `[medium]` `[patch]` Edge-case: a second field written `-  name: value` (two spaces) is skipped by the parser, so a filled duplicate beside an intact placeholder passes — same root cause as the continuation row; fixed with it.
  - `[low]` `[patch]` Edge-case: a placeholder embedded in a filled answer passes filled-copy mode — moot after the removal.
  - `[medium]` `[patch]` Edge-case: Recording deletes the 13.20 checklist copy the deployment record must keep — same root cause as the retention row; fixed with it.

## Design Notes

**Document format** (checker and document share it). Title `# Pilot evaluation`. Only `##` headings, each once, no `###`, none inside a fence. Prose sections (no fields): `Rules`, `Procedure`, `Recording`. Form sections (field lines only, plus prose before the first field): `Participant form`, `Facilitator observation form`, `Real-model checklist`. A field line is `- <name>: <value>`. Two field kinds: **fixed** (`*.question`, `*.check`: non-blank text, never a placeholder) and **blank** (everything else: value exactly the section's placeholder: `<participant>` in the participant form, `<facilitator>` in the other two).

**Participant form fields.** blank: `pseudonym`, `role`, `locale`, `date`. For each of `sm-1`, `sm-2`, `sm-3`, `sm-c1`, `sm-c2`, `sm-c3`: fixed `<id>.question`, blank `<id>.response`, blank `<id>.screen`. Also fixed `korean-meaning.question`, blank `korean-meaning.response`; fixed `sm-c2-affected-person.question`, blank `sm-c2-affected-person.response`; blank `self-confirmed`.
Questions (reuse PRD §8 wording): SM-1 own words: purpose, key judgment, conditions, uncertainty, next action, and any important interpretation difference found or resolved. SM-2 could I use the chosen output for the next task and find its basis, assumptions and unconfirmed customer intent. SM-3 after new evidence, did I find the assumptions, agreements, understanding-alignment marks and outputs it affected, and was only the needed part revised. SM-C1 compared with the team's usual way (documents, meetings, messenger): time, reading burden, needless questions and notifications decreased / same / increased / not sure (never raise questions or disclosure to reach SM-1). SM-C2 did any summary hide a disagreement, uncertainty or evidence-access limit: seen / not seen / not sure, per screen. SM-C3 did anything private to me or anyone reach a person beyond the selection or permission: no / yes (where) / not sure; stop and tell the facilitator at once. Korean meaning: if you read Korean sentences, say in your own words what each unclear one meant; "not applicable: English only". SM-C2 affected person: only the person whose disagreement, uncertainty or access limit a summary concerns answers whether it was kept; nobody answers for them; "not asked" is a valid answer, a pass is not recorded without them.

**Facilitator form fields** (all blank): `date`, `session-label`, `participants`, `locale-and-width`, `model-used`, `approval-date`, `stages-observed`, `stuck-points`, `questions-received`, `participants-answered-themselves`, `incidents`, `unrecorded-participants`, `no-recording`, `no-input-logging`, `telemetry-export-off`, `signed-off`. Preceding prose: observe, never evaluate a person; incidents are time and kind only, no content; the three `no-*`/`telemetry` fields attest no screen recording, no key or click logging, and `OTEL_EXPORTER_OTLP_ENDPOINT` empty with the observability profile unused.

**Checklist fields.** blank run fields: `run-date`, `model`, `locale`, `backend`, `case-kind` (synthetic or real), `run-by`. Items, each with fixed `<item>.check`, blank `<item>.outcome` (to be filled with `passed`, `failed` or `not checked`) and blank `<item>.note` (screen or area name only): `answer-uncertainty`, `missing-perspectives-notice`, `progress`, `limit-exhaustion`, `non-judging-wording`, `no-preselected-verification`, `automatic-question-reasons`, `answer-locale`, `korean-meaning`, `sm-c2-affected-person`. The last two also have blank `<item>.confirmed-by` (the pseudonym of the person who confirmed) and their `.check` text says: not marked passed without that person's confirmation; an agent or facilitator cannot confirm it; the existing waiver is unchanged. Item meaning: answer-uncertainty = the real model's answer states what it is unsure of and does not present a guess as settled; missing-perspectives-notice = when related members' records were left out of the AI context the screen says `Some perspectives are missing.` / `Some related members' perspectives are missing.`; progress = the wait shows a step sentence and elapsed seconds, no question or answer content; limit-exhaustion = running the session limit out is shown as exhausted, distinct from failure and success, with Stop available; non-judging-wording = a wording suggestion for potentially misleading text addresses the wording and does not judge the person; no-preselected-verification = a claim draft opens with Contribution form and Verification state unselected until the person chooses; automatic-question-reasons = each automatic question shows its reason, `Asked of` and `Visible to`; answer-locale = answers and notices come in the screen locale's language (English default; repeat in Korean when a Korean reader joins); korean-meaning, sm-c2-affected-person as above.

**Prose content.** `Rules`: what the evaluation is (OQ-3, D82, spec A4: one real case, participants confirm items themselves, facilitator observes) and is not (no numbers, scores, pass/fail of people, commercialization, hidden collection); privacy (pseudonyms, no handles, passwords, keys, topic titles or material text; areas and screens only); answer scales; "not recorded (participant's choice)" is always allowed; stop conditions (another person's private AI content visible, real data typed into a synthetic run, a question beyond the limit, a model call for a topic without approval); the waiver sentence. `Procedure`: sample and when (13.20 real-model checklist once on a synthetic case, using the SM-C1 record of 14.10; 16.1 the real case after 13.15–13.17, 11.14 and DF-3 approval); roles; numbered sequence: notice, use KF-1–KF-3 in real work, participants copy the participant form and fill it alone, facilitator fills the observation form, operator runs the checklist; English default locale; Korean reader review. `Recording`: copies stay outside the repository, are collected and deleted after transcription; one Notes line format (pseudonyms, counts per answer, findings, L2 input none/yes) in the epic Notes; an answer of `increased`, `yes` to SM-C3 or an interruption needs the user's decision before the ticket closes; checklist copy for 13.20 is kept in the deployment record without secrets.

**Checker.** `SPEC` array in the script is the only list of sections and fields (style of `check-pilot-records.sh`). Problem lines: `<file>:<line>: <section>.<field>: <reason>` (reasons: `missing`, `appears twice`, `unknown field`, `unfilled value required`/`filled in a template`, `fixed text blank`, `unknown section`, `section appears twice`, `subsection heading`). `--self-test` generates a valid template from `SPEC` in a temp dir and asserts 0, then one mutation per rule asserting exit 1 and the reason. Fence lines (``` and ~~~) toggle a code state in which headings and fields are ignored.

## Verification

**Commands:**
- `scripts/check-pilot-evaluation.sh --template` -- expected: exit 1 before the document exists, exit 0 after
- `scripts/check-pilot-evaluation.sh --self-test` -- expected: exit 0
- `shellcheck scripts/check-pilot-evaluation.sh` when available; `bash -n`
- `cargo xtask verify` -- expected: exit 0

## Auto Run Result

**Summary.** `docs/pilot-evaluation.md` (English) holds the rules, procedure and recording rules, a blank participant form (question, response and screen field for each of SM-1, SM-2, SM-3, SM-C1, SM-C2, SM-C3, a Korean-sentence-meaning item, the affected person's SM-C2 item, self-confirmation), a blank facilitator observation form (with the no-recording, no-input-logging and telemetry-off attestations) and a blank real-model checklist of ten items (answer uncertainty, the "some perspectives missing" notice, progress, limit exhaustion, non-judging wording, no preselected verification state, automatic-question reasons, answer locale, Korean meaning, the affected person's SM-C2 confirmation). The two person items are never passed without that person, and the existing 12.14 waiver is unchanged. `scripts/check-pilot-evaluation.sh` (`--template`, `--file`, `--self-test`) keeps the committed file a complete, unfilled template; `cargo xtask verify` runs it as "Pilot evaluation sheet". No product code, e2e, compose or instrumentation changed.

**Files changed.**
- `docs/pilot-evaluation.md` — new: procedure, rules and the three blank forms.
- `scripts/check-pilot-evaluation.sh` — new: section/field checker and offline self-test.
- `xtask/src/main.rs` — `run_pilot_evaluation_check` and its `verify` line.
- this plan record.

**Review.** Four lenses (blind-hunter, edge-case-hunter, verification-gap, intent-alignment), 20 findings: 13 patched (by root cause: filled-copy mode removed; unexpected text after fields rejected; retention of the sanitized checklist copy; SM-1 asks "could you explain" instead of case content; SM-C1 one answer per dimension), 0 deferred, 7 rejected (see the log, each with its reason, including one false finding about another party's connector script).

**Follow-up review recommended: true.** First pass, 5 medium entries patched. Unverified risk: the new `unexpected text after fields` rule and the reworded SM-1, SM-C1 and Recording text had no second lens; the rule was probed directly (continuation line, two-space field, filled value and removed field each exit 1 naming the cause).

**Verification (after the last edit).**
- `bash -n scripts/check-pilot-evaluation.sh` — ok.
- First test red: `scripts/check-pilot-evaluation.sh --template` exit 1 (`docs/pilot-evaluation.md:0: document: cannot read`) before the document existed; exit 0 after.
- `scripts/check-pilot-evaluation.sh --self-test` — exit 0.
- `RUST_LOG=warn cargo xtask verify` — exit 0, "ALL GUARDS PASSED" (includes "Pilot evaluation sheet ... PASS").

**Residual risks.** The checker proves structure, not that the prose says the right thing; real-model and human items are pending 13.20 and 16.1 and are not recorded as passed. The shared checkout also held another party's uncommitted 11.14 files (`scripts/check-connector-override.sh`, `docs/connector-live-check.md`, its hunk of `xtask/src/main.rs`); they were left out of this commit.
