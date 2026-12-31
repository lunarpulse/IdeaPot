# Pilot operations envelope run

Checklist and record form for ticket 13.16. A sample of the materials that will go into the pilot is measured, the OQ-5
input budget values are decided and applied, one deployment with a migration and one rollback are performed on the pilot
host, and one alert that actually fired is recorded. The measurement script is `scripts/measure-pilot-sample.sh`. The
procedures themselves are in [pilot-operations.md](pilot-operations.md); this sheet holds what was observed and never
repeats them.

For the workstation pilot, the commands are in [pilot-host-envelope-playbook.md](pilot-host-envelope-playbook.md).

This sheet is an **unfilled template**. Nothing here is a pass. The evidence is what was observed when the steps ran on the
real host, by an agent or by the operator, signed by the user once (see Who runs it); the product cannot verify it, and the
rehearsals of `scripts/verify-pilot-ops.sh` on synthetic data are not evidence for the pilot host.

## Who runs it

- An agent may run and observe every machine step of this sheet: the measurement, applying the decided values, the
  promotion, the rollback and the alert provocation. The operator may run them instead; the record says which with
  `run-by` (`agent` or `operator`).
- The user supplies first (see Before you start): access to the pilot host, the sample directory, Prometheus access and the
  release images. The user then decides, after the measurement and before the values are applied: the OQ-5 budget values,
  the alert thresholds, the alert owner and the notification channel. An agent never decides these.
- The user signs the record once: `user-signed` is an ISO date, not in the future. An agent never fills it. A record
  without it is complete as a run and is not a pass.
- A browser observation (the participant-facing check of section 3) is made in a real browser engine the agent drives, with
  the internal CA in that browser's trust store and a pilot test account. An HTTP client is not a browser check.
- A rehearsal on a throwaway host does not count for the pilot host.

## Before you start

The user supplied: access to the pilot host, the sample directory, Prometheus access and the release images (tags A and B
of section 3). The OQ-5 values (section 1b) are decided by the user after the measurement of section 1 and before section 2
applies them; the alert thresholds, owner and channel (section 5) are decided by the user before the alert is provoked.

## Rules

- Record numbers, dates, labels and yes/no answers only. Never record a file name, a file's content, a hash of content, a
  secret, a token, a password, a certificate or a cookie value, here or in the deployment record. A real address or host
  name belongs only in the operator's deployment record, never in this repository.
- Record what you observed, not what you expect. A field you did not observe stays `<operator>`.
- A refusal, a failed health check or a failed step is recorded as it is. Do not repeat a step silently: keep the failed
  record and add a new one.
- The measurement script prints aggregate numbers only. Do not paste anything else from the sample into a record.

## 1. Sample measurement and the OQ-5 decision

OQ-5 is the input budget of the pilot profile: the limits of `config/pilot/input-budget.json` (version 5; the decision in
force is in [pilot-operations.md](pilot-operations.md), The two pilot files). Choose the sample first: a few dozen of the
real materials, in the formats the pilot will take, copied into one directory that nobody else needs to read. Then run,
from the checkout (offline; it reads the directory, writes nothing into it and keeps its temporary files under `$TMPDIR`,
removed on exit). The sample must not change while the script runs:

```bash
scripts/measure-pilot-sample.sh <sample directory>
```

It prints one banner line, then `key: value` lines: `files`, `empty-files`, `symlinks-skipped`, `all.bytes-total/-p50/-p90/-p99/-max`, the count
per printed extension, and per class (`pdf`, `docx`, `image`, `text`, `other`) `files` and `bytes-*`; for the `text` class
also `chars-*` (Unicode scalar values, the unit of the context budget; approximate for text that is not valid UTF-8).
Percentiles are nearest-rank. Only the extensions
`pdf docx png jpg jpeg gif webp txt md markdown csv tsv json yaml yml log xml html htm rst` are named; any other extension
is counted as `other`. It never prints a name, a path, content or a hash, never follows a symbolic link, and refuses an
empty or unreadable directory, or a link that points outside it. It also gives no recommended value: **neither this document
nor pilot-operations.md defines a rule that turns a measurement into a limit, so the operator decides.** `--self-test`
checks the script itself (it runs in `cargo xtask verify`).

### 1a. Result form (copy the printed numbers)

- Date (ISO `YYYY-MM-DD`): `<operator>`
- Run by (`agent` or `operator`): `<operator>`
- Operator (initials or pseudonym, or `none` when an agent ran it): `<operator>`
- Signed by the user on (ISO `YYYY-MM-DD`, filled by the user only, `user-signed`; once for the whole record): `<user>`
- Sample size label (how it was chosen, no names): `<operator>`
- files / empty-files / symlinks-skipped: `<operator>`
- all.bytes-p50 / p90 / p99 / max: `<operator>`
- class.pdf: files, bytes-p50 / p90 / p99 / max (or `none`): `<operator>`
- class.docx: files, bytes-p50 / p90 / p99 / max (or `none`): `<operator>`
- class.image: files, bytes-p50 / p90 / p99 / max (or `none`): `<operator>`
- class.text: files, bytes-max, chars-p50 / p90 / p99 / max (or `none`): `<operator>`
- Numbers the script cannot give and the operator read another way (PDF page count, DOCX entries and uncompressed size),
  each as a number and the tool class used (no names): `<operator>`

### 1b. Dated decision, one block per key

The sample informs these keys directly: `pdf.max_bytes` (class `pdf` bytes), `docx.max_bytes` (class `docx` bytes),
`image.max_bytes` (class `image` bytes) and, for text-like files only, a comparison for `extraction.max_chars` (class
`text` chars; the extracted text of PDF and DOCX files is not measured by the script). `pdf.max_pages`,
`docx.max_uncompressed_bytes` and `docx.max_entries` come from the numbers read in 1a. Every other key of the file
(`image.max_interpretation_chars`, `image.max_position_chars`, `offline.*`, `extraction.timeout_ms`,
`extraction.max_concurrent`, `connector.*`, `web.*`, `git.*`, `conversation.*`, `version_diff.*`) has no measurement here:
record `kept` with the reason, or the new value with the reason.

For each key you decide, copy one block:

- Key (the name in `config/pilot/input-budget.json`): `<operator>`
- Previous value: `<operator>`
- New value (a number, or `kept`): `<operator>`
- Date decided (ISO): `<operator>`
- Decided by: `<operator>`
- Derived from (a result-form line from 1a, or `operator judgement: <reason, no sample content>`): `<operator>`

The `basis` of the file is then set to a short non-empty label of the decision (for example `sample-<date>`); the server only
requires it to be non-empty.

## 2. Apply the values and confirm the profile uses them

The values live only in `config/pilot/input-budget.json`; `IDEAPOT_INPUT_BUDGET_PATH` already points at it
(`/config/pilot/input-budget.json`, [pilot-operations.md](pilot-operations.md), Variables and files). Do not add a variable.

- [ ] The file is edited (values and `basis`), keeps `"version": 5`, has no new field and no zero limit (a wrong version, an
  unknown field or a zero limit stops start-up) and is **committed**: a changed value means a commit.
- [ ] The commit is part of the image the next promotion uses: `config/` is part of the build context and the release
  snapshots it at promote time, so a changed `config/` needs a new image (`docker build --target runtime -t
  ideapot-pilot:<tag> .`, then `promote`, [pilot-operations.md](pilot-operations.md), Release record and Promote). The
  deployment of section 3 can be that promotion.
- [ ] After the promotion, `scripts/pilot-release.sh status` shows the release's `config_dir`; the snapshot there equals the
  committed file: `cmp "<config_dir>/pilot/input-budget.json" config/pilot/input-budget.json` prints nothing.
- [ ] The app and the daemon started and `status` shows them up: a budget the server rejects stops start-up, so a running
  stack read a valid file.
- [ ] Behaviour, as the rehearsal shows it: with a synthetic file, not a real one, a PDF just above the new `pdf.max_bytes`
  is refused at upload and one within it is accepted.

Result:

- Values applied by release tag label: `<operator>`
- Snapshot equals the committed file (`cmp` printed nothing): `<yes|no>`
- App and daemon running on that release: `<yes|no>`
- Synthetic PDF above `pdf.max_bytes` refused: `<yes|no>`
- Synthetic PDF within `pdf.max_bytes` accepted: `<yes|no>`

## 3. Deployment with a migration

Follow [pilot-operations.md](pilot-operations.md), Promote, with the pilot's own variables set (S3, recovery record, proxy;
the recovery record exists once `recovery-init` ran, which that document requires before the first promotion). You need two
images: tag A, the release currently running, and tag B, whose image embeds a **newer migration** than A. The script
prints the numbers it saw: `promote <tag> (<id>): embeds migrations up to <n>, event schema up to <m>` and, for an existing
database, `live state (migrations <k>, event schema <j>) is within what <tag> supports`; it ends with `promote <tag>: done`
after the app's health check and the daemon and proxy start.

- [ ] Tag B is built and tagged; the S3 bucket has no versioning and no object lock (the adapter refuses otherwise).
- [ ] A pre-promotion backup is part of every promotion ([pilot-operations.md](pilot-operations.md), Backups), but its
  destination and schedule are set up by 13.17, which comes after this run. If none exists yet, record that in the
  deployment record instead of skipping the question silently; if one exists, take it before each promotion.
- [ ] `scripts/pilot-release.sh promote <A>` ran on the host (skip if A is already current), then `promote <B>`.
- [ ] `promote <B>` printed `recovery record ok`, the live state line, and ended with `done`.
- [ ] `scripts/pilot-release.sh status` shows B as `current` and the services up.

Record:

- Release tag label of B (a label, no image id needed): `<operator>`
- Date (ISO): `<operator>`
- Migration applied (the embedded maximum of B is above the live level that was printed): `<yes|no>`
- Live migration level before / embedded maximum of B: `<operator>`
- Event schema level printed (live / supported by B): `<operator>`
- Health check (the promote ended with `done` and `status` shows the app healthy): `<pass|fail>`
- Participant-facing check (the pilot address answers over HTTPS and a pilot test account can log in): `<yes|no>`

## 4. Rollback

Follow [pilot-operations.md](pilot-operations.md), Roll back: `scripts/pilot-release.sh rollback <tag>`. The compatibility
guard decides, with the writers stopped, from the live numbers and the target's recorded numbers: it **refuses** when
`migrations_applied_max` is above the target's `migrations_embedded_max`, or `ledger_event_schema_max` is above its
`event_schema_supported_max`. So, after section 3:

- A rollback to A (older than B's migration) is refused by that rule; it is a valid observation of the guard, everything
  stays stopped, and you then promote B again (or another current tag) to reopen access. It is not a failure to record.
- A rollback that is accepted needs a target whose embedded maximum is at least the live level, for example the release
  before B when it already carries B's migration level, or a later promotion of a tag C without a newer migration followed
  by a rollback to B.

Run the rollback once for the tag you choose, and record what the script printed. An acceptance prints `rollback <tag>:
live state (migrations <k>, event schema <j>) is within what <tag> supports` and ends with `rollback <tag>: done`. A guard
refusal prints `rollback to <tag> REFUSED:` and a line naming `migrations_applied_max` and/or `ledger_event_schema_max`
with the exceeded number only (the other live number is not printed; write `not printed`). Any other refusal or error (a
missing snapshot, a recovery record that does not check out) is not a guard observation: fix its cause and run again.
If the guard refused, promote again and record the health after reopening; if you also want an accepted rollback, record a
second block.

A rollback restores the **target's own** configuration snapshot, so a target built before the budget commit of section 2
brings the old budget back. The run ends on a release that carries the decided budget: if the rollback target does not,
promote a tag that does and run the `cmp` check of section 2 again.

- Target tag label: `<operator>`
- Date (ISO): `<operator>`
- Live migration level and event schema level as printed (or `not printed` for the one a refusal does not show): `<operator>`
- Target's embedded maximum and supported schema (from `status`): `<operator>`
- Guard result (`accepted` when the script printed the `within what … supports` line, `refused` for the guard's `rollback to <tag> REFUSED:`): `<accepted|refused>`
- The result agrees with the compatibility rule for those numbers: `<yes|no>`
- After an acceptance: the target is `current`, the app is healthy and the target's budget files are the ones in effect
  (the rollback restores that release's snapshot): `<yes|no|not-applicable>`
- After a refusal: access was reopened by a new promotion and its health check passed: `<yes|no|not-applicable>`
- The release current at the end of the run carries the decided budget (`cmp` of section 2 printed nothing): `<yes|no>`

## 5. One alert fires

The alert criteria are in `config/pilot/alerts.rules.yml` ([pilot-operations.md](pilot-operations.md), Alert criterion);
Prometheus must run the rule file and scrape `app:8080` with the job `ideapot` ([pilot-operations.md](pilot-operations.md),
Observability). Nothing in the repository sends a notification: choosing who is notified and how is yours, recorded below.
First confirm or change the proposed thresholds (5%, 10 minutes, 20 requests, 5 minutes) as a decision.

The least invasive way to provoke **one** criterion without touching the pilot is `IdeaPotInstanceNotScraped`
(`up{job="ideapot"} == 0` for 5 minutes): point the `ideapot` job's target at an address nothing listens on (for example
`app:8081`) in Prometheus's own configuration and reload Prometheus the way your installation does it. The app, the
participants and the data are not touched. Wait out the 5 minutes, look for the alert, then restore the real target and
reload. Do not provoke a 5xx rate on the product or stop the app for this.

- [ ] Prometheus loaded `config/pilot/alerts.rules.yml` and the job is named `ideapot`.
- [ ] The alert shows `firing` (Prometheus's Alerts page, or the query `ALERTS{alertname="IdeaPotInstanceNotScraped"}`).
- [ ] The notification reached the chosen channel (or `none: <reason>` is recorded).
- [ ] The real target was restored and the alert returned to `inactive`.

Record:

- Alert criterion that fired: `<operator>`
- How it was provoked (class of change, no addresses): `<operator>`
- Time it fired (ISO date and UTC time) and time cleared: `<operator>`
- Where it was observed (Prometheus Alerts page, query, notification channel class): `<operator>`
- How it was cleared: `<operator>`
- Alert owner (initials or pseudonym) and notification channel class: `<operator>`
- Thresholds confirmed as proposed, or the changed values with the date (ISO): `<operator>`

## 6. Pass rule

13.16 passes when the user has signed the record (`user-signed`) and the record states all of the following, each from the
observations above:

1. Section 1 has a measurement result and a dated decision for each OQ-5 key that changed, and a `kept` with a reason for the
   rest you reviewed; each decision names where it came from.
2. Section 2: the snapshot equals the committed file, the app and daemon run on that release, and the two synthetic
   upload checks are `yes`.
3. Section 3: the migration was applied (`yes`), the health check passed and the participant-facing check is `yes`.
4. Section 4: one rollback ran, its guard result agrees with the compatibility rule for the observed numbers, the stack
   is healthy afterwards (after an acceptance, or after the new promotion that follows a refusal) and the release current
   at the end carries the decided budget.
5. Section 5: one listed criterion fired, was observed, and was cleared, with an owner and channel recorded.

Any `no` or `fail`, a mismatched guard result, or a secret or file name in a record is a fail: record it, fix the cause
and run the step again.

## 7. Where to record it

The deployment record of the pilot host, the one that holds the host name, the endpoint and bucket and the
release entries ([pilot-operations.md](pilot-operations.md), Release record and What the operator does (13.16); see also
[pilot-records.md](pilot-records.md) for the conventions of the other pilot records). It is kept outside the repository and
never committed. Copy the result and decision blocks there with their dates. The committed copy of this sheet stays
unfilled; the only repository changes the run makes are the budget file's values and `basis`, with the decision date in
the commit message.

No script checks that the committed copy stays unfilled or that a filled copy is complete; the observations and the user's
signature are the evidence.

This record unblocks ticket 13.17 (backup, restore and rotation records on the pilot host, which use the release and the
budget this run left in place) and, through it, 11.14.
