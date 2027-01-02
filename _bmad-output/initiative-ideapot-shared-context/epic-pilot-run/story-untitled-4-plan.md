---
title: 'The two person items of the real-model checklist: preparation'
type: 'chore'
ticket: '4'
created: '2027-01-02'
status: 'done'
baseline_revision: '0c0b303891d3229c5dbc1ec1a7ffcc08c25dc78d'
route: 'oneshot'
route_source: 'auto'
risk: 'medium'
review: 'none'
review_source: 'auto'
lenses_ran: []
review_loop_iteration: 0
context:
  - '{project-root}/docs/pilot-evaluation.md'
  - '{project-root}/docs/internal-use.md'
---

<frozen-after-approval reason="human-owned intent — do not modify unless human renegotiates">

## Intent

**Problem:** The 13.20 run left the Korean-sentence-meaning item and the affected person's SM-C2 item `not checked`, because no person took part.

**Approach:** Run the real-model checklist again on the synthetic case with Korean screens. The agent drives the machine steps; the user answers the two person items in their own words, as the Korean reader and as the participant whose own uncertainty a summary concerns. Only the user gives a pseudonym and signs.

</frozen-after-approval>

## Implementation Notes

- Stack: Compose project `ideapot-iu1` (PostgreSQL) in the devcontainer, built from the baseline revision, with the synthetic topic, the demo topic, the accounts `iu-owner`, `iu-operator`, `iu-dev` and `iu-research`, and the data processing approval (`openai`, `gpt-6-luna`, `demo`, both topics). The running app holds the key for the approved endpoint; question limit 10, input budget 12000.
- Differs from `docs/internal-use.md`: the session values are in a copy of `.env` outside the repository, so `.env` itself was not changed; the copy also needed `TRACER_SCOPE_ADMIN_PASSWORD` for Compose to read the file; the smoke test was not run.
- The blank Korean checklist copy, the session values and the helper `dc.sh` are outside the repository under `~/ideapot-records/`; the login file for the person is in the handoff folder. All are removed with the stack.
- The person records their uncertainty as a claim with the verification state Uncertainty, which the context summary lists under the disagreements and limits.
- Item 1 (`progress`) was run once with one summary question: `passed`. The copy holds the run fields and that outcome.
- The claim recorded as `iu-dev` holds the wording of the instruction given to the person, not an uncertainty of theirs. The ledger keeps it; the person adds their own claim, and items 2 to 9 run after that.
- The person also used the app as `iu-dev` during item 1. Their private session is not part of the run and was not read.
- The person then recorded an uncertainty of their own about what real-time notification means. Items 2 to 9 were run after it, in Korean, as `iu-owner`; item 2 asked about that point. Each was tried once, and the eight checklist items of these steps are `passed` (step 7 has none). No stop condition occurred, and the session limit of 10 was spent to 0.
- `limit-exhaustion`: the stop button was offered while the automatic run was active; the ended run shows `소진` and no stop button. `passed` is the agent's reading of "Stop is available".
- Seen outside the checklist items: the proposed key questions come with every box already ticked, and one automatic-run sentence shows the unresolved Korean particle `을(를)`.

## Review Triage Log

No code review: the ticket ran a checklist and changed no code or product document. The user confirmed the two person items and signed the copy, and the checker passed on it.

## Auto Run Result

Done on 2027-01-02. The ten checklist items are `passed`, the two person items confirmed by `P1`: the Korean sentences' meaning was right, and the summary kept the uncertainty. The user signed the copy, `scripts/check-pilot-evaluation.sh --filled` passed, and the copy is filed as `~/ideapot-records/16.4-real-model-checklist-ko.md`. The session stack, its volumes and images, the login file, the session values and the working copy are removed.
