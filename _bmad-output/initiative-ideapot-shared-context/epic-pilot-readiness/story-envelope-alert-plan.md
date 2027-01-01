---
title: "Operations envelope run record: sample measurement, pilot deploy and rollback, an alert firing (operator)"
type: 'chore'
ticket: 16
created: '2026-12-19'
status: done
baseline_revision: 'e6d4a5f30680cbda4ef9eb80e5009682e8d0af9c'
route: 'oneshot'
route_source: 'auto'
risk: 'medium'
review: 'none'
review_source: 'auto'
lenses_ran: []
review_loop_iteration: 0
followup_review_recommended: false
context:
  - '{project-root}/docs/pilot-operations.md'
  - '{project-root}/docs/pilot-records.md'
  - '{project-root}/config/pilot/input-budget.json'
warnings: []
deferred: []
---

## Implementation Notes

oneshot route: the agent's part of 13.16 is a measurement script, a record form and the wiring of the script's self-test. The operator's part (a real sample, the OQ-5 decision, the budget commit, one promotion with a migration, one rollback, one alert that fired, the records) is pending, so the ticket stays open.

**What OQ-5 bounds.** `config/pilot/input-budget.json` (version 5, `basis` now `fixture`, applied through `IDEAPOT_INPUT_BUDGET_PATH=/config/pilot/input-budget.json`): per-channel size limits (`pdf.max_bytes`, `pdf.max_pages`, `docx.max_bytes`, `docx.max_uncompressed_bytes`, `docx.max_entries`, `image.max_bytes`, `extraction.max_chars` and the timeout and concurrency keys) and the connector, web, git, conversation and version-diff limits. No document defines a rule that derives a limit from a measurement, so the script prints measurements only and the form says the operator decides, key by key, with a dated block each (value, date, who, derived from which measurement line, `kept` allowed with a reason). `IDEAPOT_QUESTION_LIMIT` (OQ-4) is not part of this decision (14.10 owns it).

**Made.**
- `scripts/measure-pilot-sample.sh` (`<dir>` and `--self-test`): file count, empty files, symlinks skipped, total/p50/p90/p99/max bytes overall and per class (`pdf`, `docx`, `image`, `text`, `other`), per allow-listed extension counts (anything else is `other`, so a name cannot leak through an extension), and for text-like files characters as Unicode scalar values. It prints no name, path, content or hash; it reads only (temporary files go under a physically resolved `TMPDIR` that is refused when inside the sample); it never follows links and refuses a link that points outside the root, an unreadable or empty directory.
- `docs/pilot-envelope-run.md`: rules; section 1 measurement, result form and dated decision form; section 2 applying the values and confirming the profile uses them (committed file, new image, release `config_dir` snapshot `cmp`, services up, two synthetic upload checks); section 3 deployment with a migration; section 4 rollback with the compatibility-guard result and observed levels; section 5 one alert firing (the least invasive provocation is repointing the `ideapot` scrape target so `IdeaPotInstanceNotScraped` fires, with owner and channel decision); pass rule; where to record (the operator's deployment record, outside the repository); what it unblocks (13.17, then 11.14).
- `cargo xtask verify` runs `scripts/measure-pilot-sample.sh --self-test` as "Pilot sample measurement script self-test".

**Checks against the repository.** Keys and files follow `config/pilot/input-budget.json`, `docker-compose.pilot.yml` and `docs/pilot-operations.md`; the promote and rollback messages quoted in the form are the ones `scripts/pilot-release.sh` prints (`embeds migrations up to`, `recovery record ok`, `live state (...) is within what ... supports`, `done`, `rollback to <tag> REFUSED:`). No command was invented beyond `cmp` and the promote, rollback and status commands of `pilot-operations.md`. The alert provocation is a Prometheus configuration change (no product behaviour is invented); the repository sends no notification, which the form states. `check-pilot-records.sh` has fixed per-step fields tied to `pilot-records.md`; extending it to a second form is not small, so no checker was added and the form says nothing machine-checks it.

**Workstation preparation (2026-12-29).** The user chose: empty the pilot and deploy from an older release to the current one, and monitoring with a `grafana/otel-lgtm` container as on the host. Added `docker-compose.pilot-monitoring.yml`, `config/pilot/prometheus.yaml` and `docs/pilot-host-envelope-playbook.md`. The playbook's command blocks were run in the devcontainer standing in for the host, on the real CA and throwaway data: the alert fired and cleared; release A (`ee2a0948`, migrations up to 23) was deployed, then B (up to 24); rollback to A was refused by the guard and a rollback to B was accepted. This is no evidence for the pilot host. Not rehearsed: `ss`, the image transfer with `docker save`, a browser login and upload, a real sample. Found: a build of older code on the shared `target` cache fails (see `deferred-work.md`).

**Pilot host run, parts A and B (2026-12-30 and 2026-12-31).** The host agent updated the pilot to `13.16`, made `IdeaPotInstanceNotScraped` fire and clear, and measured 31 files (25 Markdown documents and 6 PNG screenshots of this repository, chosen by the devcontainer agent at the user's request). The sample held no PDF or DOCX.

**Decision (2026-12-31).** The user chose PDF 10 MiB and 100 pages, DOCX 10 MiB, image 10 MiB, every other limit kept, and consented to deleting the pilot's data in Part C. Committed in `a9c4e898`; the values are operator judgement, not measured.

**Rehearsal of Part C (2026-12-31, devcontainer, throwaway data).** The blocks C2, C3 and C4 were extracted from the playbook and run from a pilot at `13.16`: every Required line appeared. In a real browser through the proxy, a PDF one byte over the limit was refused with the limit message 5 times out of 5 and one of exactly 10485760 bytes was registered. Synthetic text PDFs: 100 pages in 10 MB were extracted in 0.7 s; 101 pages, and 100 pages of 2600 characters, ended as **Extraction unconfirmed** (page and character limits). This is no evidence for the pilot host. Not rehearsed: the image transfer of C1, a real PDF or DOCX, a phone photo.

**Pilot host run, part C (2027-01-01), and signature.** After the user's consent the host agent emptied the pilot and ran C1 to C4 (code copied from commit `2cd28dbd`). Observed: `13.16-a` at migration level 23, then `13.16-b` applied level 24 and was healthy; the budget snapshot equals the committed file; the rollback to `13.16-a` was refused (`migrations_applied_max` 24 above 23) and the rollback to `13.16-b` was accepted; the run ended on `13.16-b`. The user made the browser checks: a PDF of 10485761 bytes was refused with the limit message and one of 10485760 bytes was registered. The user signed the record (`user-signed` 2027-01-01) and confirmed the signature in the session. The record stays outside the repository.

**Limits of that run.** No PDF or DOCX was measured and no real one was uploaded. No backup existed before the promotions (13.17). Between C3 and C4 the address answered 503 while the host was out of memory, and no alert fired.

## Review Triage Log

Two independent read-only passes (`omp -p` children with read, grep and glob only) over the document and the script, against `pilot-operations.md`, `pilot-records.md`, `pilot-release.sh` and the budget file. Names, paths and content in output, injection, glob and newline-in-name handling, key names and invented commands were checked.

| Finding | Class | Action |
|---|---|---|
| A rollback refusal can be the phase-1 recovery-record refusal (`rollback <tag> REFUSED: the recovery record...`) as well as the compatibility guard's `rollback to <tag> REFUSED:` | patch | Form defines the guard result by the `rollback to <tag> REFUSED:` line and says any other refusal is not a guard observation |
| A refusal prints only the exceeded number, not both live numbers | patch | Form allows `not printed` for the other |
| A rollback restores the target's own config snapshot: an older target brings the old budget back, so the run could end with the fixture values | patch | Form requires the final current release to carry the decided budget (`cmp` again) and adds a record line and a pass-rule item |
| The checklist promotes without mentioning the pre-promotion backup, which 13.17 sets up later | patch | A checklist line: record that none exists yet, or take one |
| `mktemp` ran before the "inside the sample" test, and a symlinked `TMPDIR` defeated a lexical comparison; the script could write into the sample | patch | `TMPDIR` is resolved physically and tested before `mktemp`; a self-test covers a `TMPDIR` reached through a link into the sample |
| A failed read redirect printed bash's message with the full path | patch | The read runs in a brace group with stderr discarded |
| `CDPATH` could put text into the resolved root | patch | `cd -P ... > /dev/null` |
| A file swapped for a link or FIFO during the run; a link swapped after the scan | patch | Each file is tested `-f`, readable and not a link right before it is read; header and form say the sample must not change while it runs |
| Doc said the script "writes nothing", banner line not mentioned, character count approximate for non-UTF-8 text not stated | patch | Wording corrected |
| Mount points inside the sample are crossed (`-xdev` absent); small samples make percentiles equal single files; no machine check that the form stays unfilled | none | Kept: a mount in the sample is the operator's choice and its numbers are still aggregates; documented that nothing checks the form |

Patches 9, deferred 0, rejected 0 (3 informational items kept).

## Verification

**Manual checks:** `scripts/measure-pilot-sample.sh --self-test` (exit 0); one run on a throwaway synthetic directory under `/tmp` with names holding spaces and a newline, a link inside it and a link out of it: the output held numbers only, the escaping link was refused with exit 1 and no name, the directory was deleted afterwards. The operator's real run on the pilot host is not performed.

## Auto Run Result

- **Status: `done` (2027-01-01).** Parts A, B and C ran on the pilot host and the user signed the record; see the two pilot host paragraphs of the Implementation Notes. The bullets below describe the agent's preparation of 2026-12-19.
- Changed: added `scripts/measure-pilot-sample.sh`, `docs/pilot-envelope-run.md` and this plan; wired the script's self-test into `cargo xtask verify` (`xtask/src/main.rs`).
- Review: two read-only passes, 9 patches applied (see the log).
- At that time still the operator's: collect and measure the sample and fill the result form; decide the OQ-5 values (dated, per key), edit and commit `config/pilot/input-budget.json` and its `basis`; build the new image and promote it with a migration (tag B over tag A), check the snapshot equals the committed file and the two synthetic upload checks; run one rollback and record the guard result and levels; provoke one alert criterion, record the firing, owner and channel and the confirmed thresholds; copy all blocks to the deployment record outside the repository. Then 13.16 can be marked `done` and 13.17 started.
- Remaining risk: the budget values for PDF, DOCX and photos are judgement, not measurement.
