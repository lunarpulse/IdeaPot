---
title: "Pilot host name and certificate: operator checklist and result record form"
type: 'chore'
ticket: 15
created: '2026-12-19'
status: done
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
---

## Implementation Notes

oneshot route: the agent's part of 13.15 is one document, the checklist and the result record form. No product code, script or workflow changes. The check on the real host came later (Run on the pilot host, below).

**Made.** `docs/pilot-host-certificate.md`: rules (no certificate, chain, key, password, token or session value; observed values only; the evidence is what was observed on the host, signed by the user, per the decision of 2026-12-23), pre-conditions (13.2 profile, name resolves to `IDEAPOT_PILOT_BIND`, SAN covers the name, chain order, key readability, root CA trusted on the participant device, the `IDEAPOT_PILOT_*` variables by name only), read-only host checks (not-before/not-after dates, SAN match, chain verification against the root CA, served end date equals the file's), the browser confirmation (no warning, login, synthetic topic, `ip_session` cookie flags `Secure`, `HttpOnly`, `SameSite=Strict`, `Path=/` in the storage inspector, plain HTTP and port 8080 refused), a failure table (expired, name mismatch, untrusted issuer, incomplete chain), the result record form, and where to record it (the operator's deployment record outside the repository; 13.16, 13.17 and 11.14 wait for it; later renewals go to `rotation-tls` in `pilot-records.md`).

**Checks against the repository.** The profile variables, file names, cookie attributes, ports and the reload command follow `docs/pilot-https.md`. No `xtask verify` guard or `check-pilot-records.sh` rule covers other `docs/pilot-*.md` files (only the `pilot-records.md` template), so no guard was added. The openssl commands beyond those in `pilot-https.md` (`-startdate`, `-checkhost`, `s_client -CAfile … -verify_hostname … -verify_return_error`) were run once against a throwaway CA and certificate in a temporary directory (OpenSSL printed `Hostname … does match certificate` and `Verify return code: 0 (ok)`; a wrong name printed `does NOT match`). README has no pointer to `hosted-ci-evidence.md`, so none was added for this document.

**Host preparation (2026-12-26).** Asked by the user, who chose the host name `pilot.ideapot.internal` and keeps the DF-8 RustFS as the object store. Added `scripts/pilot-ca.sh` (root, intermediate and leaf; both CA certificates are name-constrained to `ideapot.internal` and exclude IP addresses) and section 0 of the runbook (host check, code and image transfer, `.env`, start, test account). The pilot CA and the leaf are in `~/ideapot-pilot-ca` on the agent's machine, the server login key in `~/ideapot-pilot-access`, the browser check in `~/ideapot-records/13.15`; none of them is in the repository.

Rehearsed with a local directory standing in for the host, a clean environment, the real CA and a throwaway RustFS: the host steps ran to `promote: done`, the section 2 checks returned `Verify return code: 0`, and Chromium refused the site without the CA, then logged in, opened a synthetic topic and saw `Secure`, `HttpOnly`, `SameSite=Strict`, `Path=/`; ports 80 and 8080 refused. This is no evidence for the real host. Not rehearsed: SSH and `scp`, a host without registry access, the real RustFS with two keys, name resolution and a firewall. The rehearsal found that the host check reported port 443 free when `ss` was missing, and that the base Compose file requires unrelated e2e and demo values; both are handled in the runbook.

**Run on the pilot host (2026-12-29).** The user confirmed that their workstation is the pilot host. A host agent ran `docs/pilot-host-playbook.md` on the code of commit `3e279ede`; the devcontainer agent cannot reach that host and did not observe the run. Observed and recorded: the certificate covers the host name and the served end date equals the file's, chain verification returned 0, plain HTTP on 80 and the app port 8080 were refused (machine checks by the host agent); in Firefox 162.0.1, reported by the user, no certificate warning, login, a synthetic topic created and opened, and `ip_session` with `Secure`, `HttpOnly`, `SameSite=Strict`, `Path=/`. Result `pass`, signed by the user on 2026-12-29. The record stays outside the repository. The values that can be checked from the devcontainer (certificate dates, root fingerprint, image id, commit) match what is here.

The run differed from the playbook as it then was: Node came from a Distrobox box, because the host has no Node package, and the hosts line had to be checked against the hosts file alone because of systemd-resolved. The playbook now says both.

Limits: only that computer can open the pilot (hosts line, loopback bind), so no other participant device was checked, and a real reboot was not tried.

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

**Manual checks:** the openssl commands above, once, on a throwaway CA (no real host or certificate). The real-host checks ran on 2026-12-29 (see Run on the pilot host).

## Auto Run Result

- **Status: `done` (2026-12-29).** The check on the real host passed and the user signed the record.
- Changed: added `docs/pilot-host-certificate.md`, `docs/pilot-host-playbook.md`, `scripts/pilot-ca.sh` and this plan. No product code or workflow changed.
- Review: one read-only pass, 2 patches applied (see the log).
- Remaining risk: a participant device other than the pilot host has neither resolved the name nor trusted the CA yet (playbook, Optional A).
