---
title: '13.22 Runbooks accept an agent-run record signed by the user'
type: 'chore'
ticket: '22'
created: '2026-12-23'
status: 'draft'
baseline_revision: ''
route: 'full'
route_source: 'auto'
risk: 'medium'
review: ''
review_source: ''
lenses_ran: []
review_loop_iteration: 0
context: []
---

<frozen-after-approval reason="human-owned intent — do not modify unless human renegotiates">

## Intent

**Problem:** The decision of 2026-12-23 lets an agent run and observe the machine steps of 13.8, 13.15, 13.16, 13.17, 13.20 and 11.14, but the six runbooks still say that only the operator's own statement is evidence, no form has a place for the user's signature, and 13.20 still waits for the SM-C1 session.

**Approach:** Put one rule in each runbook: who may run the steps, what the user supplies first, and that the user signs the record once. Add the same two fields to every record form, and make the two checkers that read forms enforce them. Correct the references to the moved tickets.

## Boundaries & Constraints

**Always:** Every record form carries `run-by` (`agent` or `operator`) and `user-signed` (an ISO date, not in the future). An agent never fills `user-signed`; an unsigned record is complete as a run and is not a pass. The user still decides costs, limits, budget values, alert owners and data-processing approval. The rules about secrets, redaction, observed-not-expected and not repeating a failed step stay word for word.

**Never:** No change to participant fields, `confirmed-by`, the facilitator's `signed-off`, or the rule that nobody answers for a participant, the Korean reader or the affected person. No filled record. No weaker check in any checker. A rehearsal on a throwaway host still does not count for the pilot host.

## I/O & Edge-Case Matrix

| Scenario | Input / State | Expected Output / Behavior | Error Handling |
|----------|--------------|---------------------------|----------------|
| Signed agent record | filled records sheet, `run-by: agent`, `user-signed: <today>` | checker exits 0 | none |
| Unsigned record | `user-signed` missing or still a placeholder | refused | names the line and field |
| Bad runner | `run-by: someone` | refused | names the field, not the value |
| Bad date | future or impossible date | refused | names the field |
| Checklist for 13.20 | person items `not checked`, `confirmed-by: none`, signed | `--filled` exits 0 | none |
| Person item passed without a pseudonym | as today | refused | as today |
| Committed templates | unfilled forms with the new fields | `--template` exits 0 | none |

</frozen-after-approval>

## Code Map

- `docs/pilot-host-certificate.md:3-8,62-77,88-108`; `docs/pilot-envelope-run.md:3-10,26-42,200-225`; `docs/pilot-records.md:3-6,43-46,49-98`; `docs/pilot-evaluation.md:49-55,75-78,104-126,145-153,197-217,280-284`; `docs/hosted-ci-evidence.md:3-5,23-48,144-150`; `docs/connector-live-check.md:3-10,36-53,387-397`; `docs/connector-credentials.md:309-311,333-334,425-478` -- sentences that reserve running, observing or evidence to the operator or administrator, and the record forms.
- `docs/pilot-operations.md:38` -- cites 14.10; now 16.2, with the value decided in 16.3.
- `scripts/check-pilot-records.sh:16-51` -- `SPEC` lists each step and typed fields; `date` type exists. `--template`, `--self-test`, default checks a filled copy.
- `scripts/check-pilot-evaluation.sh:26-50` -- `run-by` already exists in the checklist without a value rule; `signed-off` belongs to the facilitator form.
- `scripts/check-connector-override.sh` -- leak checks over the connector record documents; must keep passing.
- `xtask/src/main.rs:253-269,856-899` -- runs the three scripts' `--template`, `--check` and `--self-test`.
- The certificate, envelope, hosted-CI and connector forms have no completeness checker; their fields are read by a person.

## Tasks & Acceptance

**Execution:**
- [ ] the six runbooks and `docs/connector-credentials.md` -- replace the operator-only sentences with the rule, and list under "Before you start" what the user supplies: host access, name, CA chain and key, bind address and test accounts (13.15); sample directory, Prometheus access, release images, and the values to decide (13.16); backup and recovery storage access, three test accounts and new credentials (13.17); approved model key, endpoint and purpose (13.20); push and Actions read access (13.8); test repository and token with `Contents` and `Metadata` read, Slack bot token with `channels:read`, `groups:read`, `channels:history`, `groups:history`, `users:read` (11.14).
- [ ] the same documents -- say how an agent makes a browser observation: a real browser engine it drives, with the internal CA in that browser's trust store and the pilot test accounts; an HTTP client is not a browser check.
- [ ] every record form -- add `run-by` and `user-signed` once per record.
- [ ] `docs/pilot-evaluation.md`, `docs/pilot-operations.md` -- 13.20 no longer waits for the SM-C1 record; its two person items stay `not checked` and are answered in 16.4; cite 16.2 and 16.3.
- [ ] `scripts/check-pilot-records.sh`, `scripts/check-pilot-evaluation.sh` -- enforce both fields on filled copies, keep templates valid, extend the self-tests with every refusal of the matrix.

**Acceptance Criteria:**
- Given each of the six documents, when it is read, then it names the steps an agent may run, the inputs the user supplies and the signature field.
- Given a filled copy without a signature, when its checker runs, then it is refused by field name.
- Given `docs/` and `scripts/`, when they are searched, then no text names 14.10 or 13.21.
- Given the change, when `cargo xtask verify` runs, then it passes.

## Implementation Notes

## Plan Change Log

## Review Triage Log

## Design Notes

One date is the whole signature: the forms forbid names and handles, and a second field would repeat "the user". Neither checker can know who typed the date, so the documents state the rule and the user commits or confirms the signed record.

## Verification

**Commands:**
- `scripts/check-pilot-records.sh --template` and `--self-test` -- expected: exit 0
- `scripts/check-pilot-evaluation.sh --template` and `--self-test` -- expected: exit 0
- `bash scripts/check-connector-override.sh --check` and `--self-test` -- expected: exit 0
- `cargo xtask verify` -- expected: `ALL GUARDS PASSED`
- `rg -n '14\.10|13\.21' docs scripts` -- expected: no match
