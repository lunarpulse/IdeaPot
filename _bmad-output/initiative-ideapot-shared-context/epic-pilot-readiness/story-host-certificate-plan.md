---
title: "Pilot host name and certificate: operator checklist and result record form"
type: 'chore'
ticket: 15
created: '2026-12-19'
status: in-progress
baseline_revision: '548556bfe918898df70d200d72f52b7e3ff2f45d'
route: 'oneshot'
route_source: 'auto'
risk: 'medium'
review: 'none'
review_source: 'auto'
lenses_ran: []
review_loop_iteration: 0
followup_review_recommended: false
context:
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-pilot-readiness/story-tracer-https-secure.md'
  - '{project-root}/docs/pilot-https.md'
  - '{project-root}/docs/pilot-records.md'
warnings: []
deferred: []
blocked_at: "2026-12-19"
blocked_reason: "Host steps, pilot CA and checks prepared and rehearsed (2026-12-26); waiting for SSH access to the pilot server, its private address and the two S3 stores"
---

## Implementation Notes

oneshot route: the agent's part of 13.15 is one document, the checklist and the result record form. No product code, script or workflow changes. The operator's part (real host name, internal-CA certificate chain and key, a participant browser, the recorded confirmation) is pending, so the ticket stays open.

**Made.** `docs/pilot-host-certificate.md`: rules (no certificate, chain, key, password, token or session value; observed values only; the operator's statement is the evidence), pre-conditions (13.2 profile, name resolves to `IDEAPOT_PILOT_BIND`, SAN covers the name, chain order, key readability, root CA trusted on the participant device, the `IDEAPOT_PILOT_*` variables by name only), read-only host checks (not-before/not-after dates, SAN match, chain verification against the root CA, served end date equals the file's), the browser confirmation (no warning, login, synthetic topic, `ip_session` cookie flags `Secure`, `HttpOnly`, `SameSite=Strict`, `Path=/` in the storage inspector, plain HTTP and port 8080 refused), a failure table (expired, name mismatch, untrusted issuer, incomplete chain), the result record form, and where to record it (the operator's deployment record outside the repository; 13.16, 13.17 and 11.14 wait for it; later renewals go to `rotation-tls` in `pilot-records.md`).

**Checks against the repository.** The profile variables, file names, cookie attributes, ports and the reload command follow `docs/pilot-https.md`. No `xtask verify` guard or `check-pilot-records.sh` rule covers other `docs/pilot-*.md` files (only the `pilot-records.md` template), so no guard was added. The openssl commands beyond those in `pilot-https.md` (`-startdate`, `-checkhost`, `s_client -CAfile … -verify_hostname … -verify_return_error`) were run once against a throwaway CA and certificate in a temporary directory (OpenSSL printed `Hostname … does match certificate` and `Verify return code: 0 (ok)`; a wrong name printed `does NOT match`). README has no pointer to `hosted-ci-evidence.md`, so none was added for this document.

**Host preparation (2026-12-26).** Asked by the user, who chose the host name `pilot.ideapot.internal` and keeps the DF-8 RustFS as the object store. Added `scripts/pilot-ca.sh` (root, intermediate and leaf; both CA certificates are name-constrained to `ideapot.internal` and exclude IP addresses) and section 0 of the runbook (host check, code and image transfer, `.env`, start, test account). The pilot CA and the leaf are in `~/ideapot-pilot-ca` on the agent's machine, the server login key in `~/ideapot-pilot-access`, the browser check in `~/ideapot-records/13.15`; none of them is in the repository.

Rehearsed with a local directory standing in for the host, a clean environment, the real CA and a throwaway RustFS: the host steps ran to `promote: done`, the section 2 checks returned `Verify return code: 0`, and Chromium refused the site without the CA, then logged in, opened a synthetic topic and saw `Secure`, `HttpOnly`, `SameSite=Strict`, `Path=/`; ports 80 and 8080 refused. This is no evidence for the real host. Not rehearsed: SSH and `scp`, a host without registry access, the real RustFS with two keys, name resolution and a firewall. The rehearsal found that the host check reported port 443 free when `ss` was missing, and that the base Compose file requires unrelated e2e and demo values; both are handled in the runbook.

## Review Triage Log

One independent read-only pass over `docs/pilot-host-certificate.md` against `docs/pilot-https.md`, `docs/pilot-operations.md` and `docs/pilot-records.md`, looking for secret-recording risks, wrong commands and contradictions.

| Finding | Class | Action |
|---|---|---|
| Key permission wording ("not world-readable") claimed more than `pilot-https.md` states; the document only says the proxy stops when a file is missing or unreadable | patch | Reworded to what the profile does |
| "Write `refused` … only if refused or timed out" mixed a text answer into a yes/no field and treated a timeout as refusal ambiguously | patch | Yes/no answer: connection failed (refused or no answer in 5 seconds); any HTTP status is a fail |
| Secret risks: the form holds dates, yes/no, labels and cookie attribute names only; no command prints certificate text or key material (`-showcerts` is forbidden in the checklist) | none | Kept |
| `rotation-tls` in `pilot-records.md` overlaps renewal | none | Cross-referenced, not duplicated |

Patches 2, deferred 0, rejected 0.

## Verification

**Manual checks:** the openssl commands above, once, on a throwaway CA (no real host or certificate). The real-host checks are the operator's.

## Auto Run Result

- **Status: `built`. The operator's confirmation on the real host is pending; the ticket is not `done`.** No pass is recorded.
- Changed: added `docs/pilot-host-certificate.md` and this plan. No code, script or workflow changed.
- Review: one read-only pass, 2 patches applied (see the log).
- Still the operator's: prepare the private-network host name and the internal-CA chain and key, set the `IDEAPOT_PILOT_*` names, install the root CA on a participant device, run the checks and the browser confirmation, and fill the result record in the deployment record (no certificate, key or password). Then 13.15 can be marked `done`.
- Remaining risk: the real CA's chain, SAN and browser trust are untested until the operator runs them.
