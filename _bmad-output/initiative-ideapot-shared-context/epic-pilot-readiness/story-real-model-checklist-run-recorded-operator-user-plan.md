---
title: "Real-model checklist run recorded (operator/user)"
ticket: 20
status: in-progress
blocked_at: "2026-12-19"
blocked_reason: "Agent run script and filled-copy checker done; 14.10's SM-C1 session has not been held and the user has not run the checklist with a real model yet"
---

## Implementation Notes

Human-in-the-loop ticket (hitl). The agent's part is the run script and a checker for the filled copy; the run itself is the user's and is pending. The ticket stays in-progress and blocked, never done by the agent.

**Placement decision.** The run script is a prose section "Real-model run (ticket 13.20)" in `docs/pilot-evaluation.md` (listed in `PROSE_SECTIONS` of the checker), not a separate document: it uses the same outcome words, person gate and Recording rules as the blank Real-model checklist, and a second file would have to repeat them and drift. The section holds no fields, so the committed file stays an unfilled template (`--template` still exits 0).

**Made.**
- `docs/pilot-evaluation.md`: the section (who runs it and that the affected person and the Korean reader are real people who confirm in their own words; outcome words `passed`, `failed`, `not checked`, `not run`, `not sure`; prerequisites with the SM-C1 record cited only as `SM-C1 record: <date or reference label>`, provider configuration by variable name only, limits read not changed, locale, the synthetic case seeded as `docs/internal-use.md` says; the 11-step run in checklist order; what to do with bad model output: record, never retry or edit; the filled copy kept outside the repository and checked with `--filled`; findings become tickets in the epic that owns the screen, naming item and screen only; closing by the user). The Checklist prose and Procedure step 7 now name the five outcome words; the header documents `--filled`.
- `scripts/check-pilot-evaluation.sh --filled <path>`: checks a filled copy of the Real-model checklist (that section alone or the whole document; other sections ignored). Rules: every field exactly once, no placeholder or empty value, one outcome from the five words, run-date/locale/backend/case-kind formats, `confirmed-by` is `none` or `P<n>`, `korean-meaning` and `sm-c2-affected-person` are `passed` only with a `P<n>` in `confirmed-by`, no e-mail, handle (including seeded handles), URL, key or token in any field, values at most 60 characters. Problem lines are `<file>:<line>: <section>.<field>: <fixed reason>`; an unknown field is reported as `(unknown field)`. Not combinable with `--file` or `--template`. `--template` and `--self-test` semantics unchanged; `xtask` untouched (it already runs `--template` and `--self-test`).
- Self-test: a valid filled copy, valid variants (not run, not sure, failed, person items passed with a pseudonym), and one mutation per rule including output-must-not-echo checks for each leak rule.

**Still the user's.** Hold 14.10's SM-C1 session; configure the real model and seed the synthetic case; run the checklist with a facilitator, a Korean reader and the affected person present; run `--filled` on the copy; file the sanitized copy; add the Notes line; decide on findings.

## Review Triage Log

One independent read-only pass (`omp -p`, tools read, grep, glob) over the new section, the checklist prose and the `--filled` mode against `docs/internal-use.md` and the README.

| Finding | Class | Action |
|---|---|---|
| `Remaining questions` never reads "none"; "reason" and the language switch were not the UI labels | patch | Reworded with the real strings (`reaches 0`, `Why this was asked`, `Stopped: no questions left`, `Automatic progress: exhausted`, `한국어로 보기`) |
| Fixed `.check` fields had no leak check | patch | The leak check now covers fixed fields; mutation added |
| Seeded handles, topic titles and long sentences not caught | patch | Seeded handles (`iu-*`, `tracer_*`, demo accounts) rejected; value cap 60 characters. Titles and names cannot be recognised by a script; the doc says what to write and the facilitator signs off |
| `not asked` named as an outcome | patch | The item text uses `not checked` or `not sure` |
| Who writes `confirmed-by` unclear against the facilitator placeholder | patch | The field receives only the pseudonym the person gives themselves |
| "Second run" against "one copy kept" for Korean | patch | A Korean run has its own filled copy |
| Notes line differs from Recording | patch | Said to follow Recording's form, plus SM-C1 label and outcome counts |
| L1 and L2 handling of `internal-use.md` not referenced | patch | The stop paragraph points to them |
| `turso` allowed without condition | patch | Doc says `postgres` unless a Turso dry run has passed |
| Template-mode problem lines echo an unknown field or heading name | reject | Existing 13.9 behavior on the committed file, which holds no content; the claim in the header is limited to `--filled` |
| Any `P<n>` is accepted; a facilitator could invent one | reject | A script cannot know who a pseudonym is; the doc and the checker header say so and the user signs off |
| `confirmed-by` not forced to `none` when not passed | reject | A person who looked and said `failed` has confirmed that result |
| `--filled` accepts `case-kind: real` | reject | The checklist is reused for 16.1 |
| Gate bypass for the two person items via `--filled` | none | Reviewer found none (fences, duplicates, missing and blank values all fail) |

## Verification

- `scripts/check-pilot-evaluation.sh --self-test` exit 0; `--template` exit 0.
- Hand-built filled copy (the checklist section of the committed file, filled) exit 0; copies with a person item `passed` and `confirmed-by none`, a URL in a note, and a placeholder outcome each exit 1, naming line, field and fixed reason only.

## Auto Run Result

- **Status: `built`; the user's run is pending. Nothing is recorded as passed.**
- Changed: `docs/pilot-evaluation.md`, `scripts/check-pilot-evaluation.sh`, this plan.
- Review: one read-only pass; 9 patched, 4 rejected with reasons (see the log).
- Remaining risk: the script cannot tell who a pseudonym is or recognise names and titles in a note; the run script's UI steps were checked against labels in `crates/web/src/i18n/en.rs`, not run against a live stack.
