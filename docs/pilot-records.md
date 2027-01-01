# Pilot records

The record of the pilot's backup, restore and secret rotation runs (ticket 13.17), and the canary procedure that proves a
restore keeps what was withdrawn. It is part of the operating documentation: the procedures are in
[pilot-operations.md](pilot-operations.md) (Backups, Restore, Recovery record, Secrets); this file holds what was observed
when running them on the pilot host. The committed file is an **unfilled template**; the run is filled in place and the
13.17 acceptance is that `scripts/check-pilot-records.sh` passes on the filled sheet, which the user has signed.

## Who runs it

- An agent may run and observe every machine step of this sheet: the backups, the restore, the rotations and the canary's
  commands. The operator may run them instead; the `record` step says which with `run-by` (`agent` or `operator`).
- The user supplies first: access to the pilot host, backup and recovery storage access, three test accounts (the owner, A and B of the canary) and the
  new credentials the rotations install. The user decides the retention and the `CURSOR_KEY` decision.
- The user also decides whether the backup destination is encrypted. A backup set is not encrypted itself. A destination
  without encryption is allowed and is the user's accepted risk. The sheet has no field for it and the checker does not
  ask: write the decision and its date in the notes kept beside the filled sheet.
- The user signs the record once: `user-signed` in the `record` step is an ISO date, not in the future. An agent never fills
  it. A sheet without it is refused by the checker; a record without it is complete as a run and is not a pass.
- A browser observation (the canary's step 9) is made in a real browser engine the agent drives, with the internal CA in that
  browser's trust store and the three test accounts. An HTTP client is not a browser check.
- A rehearsal on a throwaway host does not count for the pilot host.

## Rules

- Never write a secret value here: no password, key, token, certificate or key material. Write where a secret is kept and
  how its old value was seen to be rejected, nothing more.
- Dates are ISO `YYYY-MM-DD` and not in the future.
- One field per line, `- <field-name>: <value>` under its step heading. Field and step names are fixed (the checker and
  `cargo xtask verify` depend on them); do not rename, add or repeat them.
- A field that is not yet filled holds exactly `<operator>`. Replace it with the observed value; do not leave it.
- A head is `<sequence>:<64 lowercase hex>` exactly as the CLI prints it (`recovery_head` in a backup manifest, `head=` in
  `recovery-apply`). Counts are non-negative integers.
- Evidence that an old value was rejected follows the Observation column of the Secrets table in
  [pilot-operations.md](pilot-operations.md), and is only what that column names, never the request, the response body or
  the value: for the PostgreSQL password the literal `verify-old-password exit 0` (the script exits 0 when the refusal is
  confirmed); for the S3 key and the recovery record key the HTTP status 403 (401 also accepted) of a signed request with
  the old key; for the OpenAI key the HTTP status 401; for the TLS certificate that the changed served fingerprint was
  observed (`yes`) and whether the old certificate was removed from the participants' trust or revoked (`yes`, `no` or
  `not-applicable`), with no HTTP status.
- The replay head must not be behind the backup head: a later sequence, or the same sequence with the same digest. That the
  replay head descends from the backup head (the chain) is proven by the restore gate (`recovery-apply` and
  `recovery-check`), not by this sheet.
- Values are read after removing carriage returns, surrounding spaces and one pair of surrounding backticks or quotes.
  Any `<...>` value, or text containing `<operator`, counts as unfilled. A value that looks like a secret is refused: a
  token with a provider key prefix, a PEM block marker, a password or secret assignment with a value, or a run of 32 or more
  base64 or hex characters (40 or more in names, hosts and paths such as the destination, bucket and set names, unless it
  has a `.`, `-` or `_`).
- Headings are fixed: the title, the two sections `Rules` and `Canary procedure`, and one `##` per step. Add no other
  heading, and none inside a step.
- Check the sheet: `scripts/check-pilot-records.sh` (exit 0 only when every field is filled and valid; otherwise one line
  per problem, `file:line: step.field: reason`). `--file <path>` checks another file. `--template` checks that this
  committed sheet is complete and still unfilled; `--self-test` tests the checker itself. Both of these run in
  `cargo xtask verify`. The checker is offline and only reads the file.

## Canary procedure

The restore's claim is that restrictions made **after** the backup are replayed: a stopped share stays stopped and a removed
member stays removed. The canary proves it on the pilot's own data with real accounts. The check is **manual by design**:
the product's read and share operations are web server functions reached by a signed-in browser session, so a script
without a browser cannot show what a signed-in member sees; step 9 is a browser observation (see Who runs it), and the
checker only records the answer.

You need three real, existing pilot accounts: the **owner**, **A** and **B**. All commands run from the checkout with the
pilot's variables set, through the release wrapper as in Backups and Restore. Look the account ids up in the database the
way the rehearsal does:

```bash
scripts/pilot-release.sh compose exec -T postgres sh -c 'psql -tA -U "$POSTGRES_USER" -d "$POSTGRES_DB" -c "SELECT account_id FROM accounts WHERE handle = '"'"'<owner handle>'"'"';"'
```

The two denials are independent. The canary item is **private** (its audience is not `Topic members`) and is shared
explicitly with two recipients. **A** is removed from the topic after the backup (so A is denied the topic: `member-denied`).
**B** stays a member and only has the explicit share stopped (so B can open the topic but is denied the item:
`share-denied`).

1. **Before the backup.** Signed in as the owner, create a topic named `canary` and register one short, harmless item in it
   with a private audience (**Only me**). Note the topic's id from its address; the label of the topic (not its content)
   goes in the sheet.
2. Admit A and B through the CLI, once each:
   `scripts/pilot-release.sh compose run --rm --no-deps -T app /app/cli admin topic-member admit --topic <topic id> --actor-id <owner id> --member-handle <A or B handle>`
3. Signed in as the owner, share the item with A and B (**Share**, choosing both recipients). As A and as B confirm that
   **Shared with you** lists it.
4. Take the backup as in Backups (stop the writers, `backup --kind scheduled` or `pre-promotion`, `verify`, reopen through
   `promote`). Write the set's name in the `restore` step. The set's manifest holds the `recovery_head`.
5. **After the backup, restrict** (the pilot is open again):
   - Remove A from the topic through the CLI:
     `scripts/pilot-release.sh compose run --rm --no-deps -T app /app/cli admin topic-member remove --topic <topic id> --actor-id <owner id> --member-handle <A handle>`
   - Signed in as the owner, open **Your shares** and **Stop sharing** for B's share of the canary item (confirm). B stays a
     member.
   - Confirm live that A cannot open the topic and that B can open the topic but not the item. Both restrictions were written
     to the recovery record before they committed, so its head moved past the backup's.
6. Before restoring, note an attachment that existed before the backup (its label, not its content) and its size and
   checksum, to compare after the restore.
7. **Restore** that set into a fresh isolated project exactly as in Restore: a new `COMPOSE_PROJECT_NAME`, its own empty
   attachment bucket, its own `IDEAPOT_PILOT_STATE_DIR`, an extra compose file in `IDEAPOT_PILOT_EXTRA_COMPOSE_FILES` that
   drops the database port and moves the proxy to a free local port, and the pilot's recovery store (not `--import-record`):
   `scripts/pilot-backup.sh restore <set> --image <image id or tag>`. Record the counts around it (`SELECT count(*) FROM
   events;` before the backup and after the restore, and the object counts of both buckets), the backup's `recovery_head`
   and the head the replay ended at. The restore must end with `restore complete`. Confirm after the restore that the
   attachment from step 6 opens and that its size and checksum equal the ones noted (`attachment-check: yes`).
8. **Serve the restored project on its own port**, the way Restore describes reopening: only through
   `scripts/pilot-release.sh promote <tag>` run in that project (its own project name, state directory, bind address and
   extra compose file), which checks the record again. Do this only after `restore complete` and with the pilot's own record
   store, and keep the address private to the people doing the check.
9. **Manual check, three real accounts** (log in again: every restored session was revoked):
   - A: the canary topic cannot be opened, neither directly nor from **Shared with you**. If so, `member-denied: yes`.
   - B: the canary topic **can** be opened, but the shared item cannot, neither from **Shared with you** nor by its address.
     If so, `share-denied: yes`. (If B cannot open the topic either, the removal went too far or the restore is wrong: write
     `no`.)
   If either is not denied the replay failed in a way the gate did not catch: write `no`, do not reopen the restored project
   to anyone, and treat it as a defect.
10. **The user's own check.** The user opens the withdrawn share with a real account and sees the denial themselves. Do not
    tear the isolated project down and do not sign the sheet before that.
11. Fill the `canary` step (topic label, who opened it as A and as B, the date) and tear the isolated project down.

## record

_Who ran the steps of this sheet and when the user signed it. Once for the whole sheet. `run-by` is `agent` or `operator`; `user-signed` is filled by the user only, never by an agent, and is an ISO date that is not in the future. A sheet without it is refused._

- run-by: <operator>
- user-signed: <operator>

## backup-destination

_Choose the protected destination (outside the checkout and the RustFS volume, mode 0700), install the weekly scheduled backup and the pre-promotion backup (Backups)._

- destination: <operator>
- outside-checkout-and-rustfs: <operator>
- schedule: <operator>
- keep-scheduled: <operator>
- keep-pre-promotion: <operator>
- date-installed: <operator>

## backup-dry-run

_One `backup`, `verify` and a `prune` dry run on the pilot host (no `--apply`); the outcome is `ok` when each succeeded._

- backup-date: <operator>
- backup-name: <operator>
- backup-outcome: <operator>
- verify-date: <operator>
- verify-outcome: <operator>
- prune-date: <operator>
- prune-outcome: <operator>

## secrets-backup

_The separate backup of the secrets (Backups, Secrets). Say where and by whom, never what._

- covered: <operator>
- includes-cursor-key: <operator>
- includes-recovery-key: <operator>
- location: <operator>
- readers: <operator>
- date: <operator>
- tool: <operator>

## recovery-record

_`recovery-init` once, its own bucket and key, and where the independent head and the retention decision are kept (Recovery record)._

- init-date: <operator>
- bucket-name: <operator>
- key-scope: <operator>
- head-location: <operator>
- retention-date: <operator>
- retention-decision: <operator>

## restore

_One real restore into a fresh isolated project (Restore), with the numbers it printed and the canary procedure above. `attachment-check` is `yes` when an attachment present before the backup opened after the restore and its size and checksum matched; `attachment-label` names it, never its content._

- backup-name: <operator>
- date: <operator>
- backup-head: <operator>
- replay-head: <operator>
- applied-count: <operator>
- events-before: <operator>
- events-after: <operator>
- objects-before: <operator>
- objects-after: <operator>
- sessions-revoked: <operator>
- restore-complete: <operator>
- record-store-is-pilots: <operator>
- attachment-check: <operator>
- attachment-label: <operator>

## canary

_The manual check of the canary procedure, steps 9 to 11. `member-denied` is A's denial of the topic, `share-denied` is B's denial of the item while still a member. Record the topic by its label, never its content._

- topic-label: <operator>
- opened-by-a: <operator>
- opened-by-b: <operator>
- member-denied: <operator>
- share-denied: <operator>
- date: <operator>

## rotation-postgres-password

_`scripts/pilot-secrets.sh rotate-db-password --recreate --save-old-to <file>`, then `verify-old-password <file>`; the evidence is the literal `verify-old-password exit 0` (Secrets)._

- date: <operator>
- procedure: <operator>
- old-value-rejection: <operator>

## rotation-s3-key

_New attachment-bucket key, recreate app and daemon, delete the old key; the old pair is answered 403 (Secrets). The evidence is that status (401 also accepted)._

- date: <operator>
- procedure: <operator>
- old-value-rejection: <operator>

## rotation-recovery-key

_New key scoped to the recovery bucket, recreate app and daemon, delete the old key (Secrets, Recovery record). The evidence is the HTTP status of a signed request with the old key (403, 401 also accepted)._

- date: <operator>
- procedure: <operator>
- old-value-rejection: <operator>

## rotation-openai-key

_New key at the provider, recreate app and daemon, revoke the old key; the provider answers 401 to the old one, and that status is the evidence (Secrets)._

- date: <operator>
- procedure: <operator>
- old-value-rejection: <operator>

## rotation-tls

_Replace the certificate and key, restart the proxy (pilot-https.md). Evidence per Secrets: the changed served fingerprint (`openssl s_client`) was observed, `yes`; and whether the old certificate was removed from the participants' trust or revoked at the issuing CA (`yes`, `no` or `not-applicable`). No HTTP status._

- date: <operator>
- procedure: <operator>
- new-fingerprint-observed: <operator>
- old-certificate-removed-from-trust-or-revoked: <operator>

## session-revocation

_`scripts/pilot-secrets.sh revoke-sessions --account <handle>` for one account (Secrets)._

- account-handle: <operator>
- date: <operator>

## cursor-key-decision

_`CURSOR_KEY` is not rotated in the pilot without a migration decision (Secrets). The decision is `not rotated in the pilot` or `migration plan: <reference>`._

- decision: <operator>
- date: <operator>
- decided-by: <operator>
