# Pilot operations

How the pilot is configured, deployed, rolled back and watched. The HTTPS profile itself (certificates, device
trust, the proxy) is in [pilot-https.md](pilot-https.md). Everything here was rehearsed on synthetic data by
`scripts/verify-pilot-ops.sh`; backup, restore, the recovery record's gate and secret rotation by
`scripts/verify-pilot-backup.sh`. The drills on the pilot host with real values are the operator's (tickets 13.16 and
13.17, see the last sections).

## Environments

| | Demo | Pilot |
|---|---|---|
| Compose files | `docker-compose.yml` | `docker-compose.yml` + `docker-compose.pilot.yml` |
| Image | built by Compose (`--build`) | `ideapot-pilot:<tag>`, built by you beforehand; Compose never builds or pulls it |
| Transport | plain HTTP on 8080 | HTTPS through the proxy (443), Secure session cookie, no app port |
| Attachments | local files in the `blobs` volume | S3 bucket (no `blobs` volume for `app` and `daemon`) |
| Input limits, lifecycle | the files committed in `config/` | `config/pilot/input-budget.json`, `config/pilot/attachment-lifecycle.json` |
| Question limit | `IDEAPOT_QUESTION_LIMIT` (default 10) | same variable, 10 for now |

## Variables and files

Set them in `.env` (git-ignored) or the shell. **Secrets live in `.env` only and are never committed.** Compose stops
with a message when a required variable is missing.

| Variable | Meaning |
|---|---|
| `IDEAPOT_PILOT_IMAGE` | The promoted image: `scripts/pilot-release.sh` sets the immutable image id from its record (a tag works with a bare `docker compose`). Required. |
| `IDEAPOT_PILOT_CONFIG_DIR` | The directory mounted at `/config` for `app` and `daemon`: the release's snapshot of `config/`. The release script sets it; a bare `docker compose` needs `$PWD/config`. Required. |
| `IDEAPOT_PILOT_HOST`, `IDEAPOT_PILOT_BIND`, `IDEAPOT_PILOT_CERT_DIR` | The proxy (see [pilot-https.md](pilot-https.md)). |
| `IDEAPOT_S3_ENDPOINT` | Endpoint URL of the S3 service. Required. |
| `IDEAPOT_S3_BUCKET` | Bucket for the attachments. Required. |
| `IDEAPOT_S3_ACCESS_KEY_ID`, `IDEAPOT_S3_SECRET_ACCESS_KEY` | The dedicated IdeaPot key. Required. |
| `IDEAPOT_S3_REGION` | Optional; empty means `us-east-1`. |
| `IDEAPOT_S3_ALLOW_HTTP` | Required, `true` or `false`. Say `true` only for a plain-HTTP endpoint on the private host; the adapter refuses an `http://` endpoint otherwise. |
| `IDEAPOT_RECOVERY_S3_ENDPOINT`, `IDEAPOT_RECOVERY_S3_BUCKET` | The recovery record's store (see Recovery record): endpoint URL and bucket. **Required: Compose stops without them, so the pilot cannot start without a recovery record.** The bucket is **not** the attachment bucket. |
| `IDEAPOT_RECOVERY_S3_ACCESS_KEY_ID`, `IDEAPOT_RECOVERY_S3_SECRET_ACCESS_KEY` | The recovery bucket's own key, separate from the attachment key. Required. |
| `IDEAPOT_RECOVERY_S3_REGION`, `IDEAPOT_RECOVERY_S3_ALLOW_HTTP`, `IDEAPOT_RECOVERY_S3_PREFIX`, `IDEAPOT_RECOVERY_S3_TIMEOUT_MS` | Optional: region (default `us-east-1`), `true` only for a plain-HTTP endpoint (default `false`), key prefix (default `recovery/`), and the per-request timeout in milliseconds (default 5000). |
| `IDEAPOT_QUESTION_LIMIT` | Questions per topic. Default 10: the demo value, kept (OQ-4) until the SM-C1 evidence of 16.2 replaces it; the value is decided in 16.3. |
| `IDEAPOT_CONTEXT_INPUT_BUDGET` | As in the base file (default 12000). |

`app` and `daemon` get exactly the same S3, lifecycle and budget settings. The override sets
`IDEAPOT_INPUT_BUDGET_PATH=/config/pilot/input-budget.json` and
`IDEAPOT_ATTACHMENT_LIFECYCLE_PATH=/config/pilot/attachment-lifecycle.json`; The release's snapshot of `config/` is mounted read-only at
`/config`. A budget file with another `version` than the server's, an unknown field or a zero limit stops start-up.

### The recorded S3 endpoint (DF-8)

- Endpoint recorded in DF-8: `http://k3d-dev-server-0:31920` (plain HTTP on the private host, so
  `IDEAPOT_S3_ALLOW_HTTP=true`).
- Bucket: `ideapot-attachments`.
- The bucket must **not** have versioning enabled or suspended and must have **no object lock**; the adapter checks
  this at start and refuses otherwise.
- The key is the dedicated IdeaPot key, not an administrator key. The server and the daemon never create a bucket.

### The two pilot files

Both started as copies of the committed defaults at the time of 13.11; JSON has no comments, so the notes are here.

- `config/pilot/input-budget.json` is version 5 with `"basis": "owner-judgement-2026-12-31"`, the OQ-5 decision of the
  product owner on 2026-12-31 (ticket 13.16):

  | Key | Before | Decided | Derived from |
  |---|---|---|---|
  | `pdf.max_bytes` | 1048576 | 10485760 | operator judgement: the sample held no PDF; PDFs with figures often exceed 1 MiB |
  | `pdf.max_pages` | 64 | 100 | operator judgement: the sample held no PDF |
  | `docx.max_bytes` | 1048576 | 10485760 | operator judgement: the sample held no DOCX; the same limit as PDF |
  | `image.max_bytes` | 1048576 | 10485760 | operator judgement: the sample's 6 images are screenshots (max 176482 bytes); phone photos are larger |
  | every other key | | kept | operator judgement: nothing in the sample asks for a change |

  The sample was 25 Markdown documents and 6 PNG screenshots, so no measurement supports the PDF and DOCX values. A
  large PDF may still end as **Extraction unconfirmed**: `extraction.timeout_ms` (10 s) and `extraction.max_chars`
  (200000) are unchanged. `extraction.max_chars` counts only the text extracted from a PDF or DOCX file, so the sample's
  longest Markdown document (476082 characters) is no reason to change it.
- `config/pilot/attachment-lifecycle.json` is version 1 (reservation TTL 3600 s, cleanup every 300 s, batches of 100).

The files are versioned in the repository; changing a value means a commit, and the new values apply at the next
promotion (app and daemon read them at start).

## Release record

`scripts/pilot-release.sh` keeps `${IDEAPOT_PILOT_STATE_DIR:-$HOME/.local/state/ideapot-pilot}/releases.json`
(directory mode 0700, never committed):

```json
{ "current": "r2",
  "diagnostic": "sha256:…",
  "releases": { "r2": { "image_id": "sha256:…", "promoted_at": "2026-12-13T10:00:00.000Z",
                         "migrations_embedded_max": 19, "event_schema_supported_max": 1,
                         "config_dir": "<state>/config/<image id>" } } }
```

- `image_id` is the immutable id of `ideapot-pilot:<tag>`, resolved **once** at promote time. The stack is always
  started from that id (`IDEAPOT_PILOT_IMAGE=<id>`), never from the tag, so re-tagging an image afterwards changes nothing
  that runs or that a rollback starts.
- `recovery_head` and `recovery_checked_at` are written by `promote` after its recovery check passed: the head of the
  recovery record the promotion saw (`<sequence>:<64 hex digits>`).
- `migrations_embedded_max` is the highest PostgreSQL migration the image carries and `event_schema_supported_max` the
  highest ledger event schema version it can read; both come from `docker run --rm --entrypoint /app/cli <id> db-state
  --embedded`.
- `config_dir` is a snapshot of the checkout's whole `config/` directory, taken at promote time into
  `<state>/config/<image id without sha256:>/` (mode 0700; created once and never overwritten, so a changed `config/`
  needs a new image, which `docker build` produces because `config/` is part of the build context).
  `docker-compose.pilot.yml` mounts the snapshot at `/config` for `app` and `daemon` (`IDEAPOT_PILOT_CONFIG_DIR`), so a
  rollback brings the target release's budget and lifecycle files back with its image. **The proxy is not part of the
  record**: it keeps reading `./config/pilot/Caddyfile` and the certificate directory from the checkout.
- `diagnostic` is the image id of the most recent promoted release whose image answered `db-state --embedded`. Every
  live `db-state` read uses this pinned image, not the current one. A release added by hand with `register <tag>
  <migrations> <schema>` (an image built before `db-state` existed; the operator asserts the numbers) never becomes the
  diagnostic image.

All mutating commands (`promote`, `rollback`, `register`) hold an exclusive lock on `<state>/lock` for their whole run; a
second one exits with `another release operation is running`. `status` and `compose` take no lock.

## Promote

Build and tag the image first (the script never builds): `docker build --target runtime -t ideapot-pilot:<tag> .`
(or the CI/gate Dockerfile). Then:

```bash
scripts/pilot-release.sh promote <tag>
```

Order, and why:

1. Resolve the tag to its image id once; read the image's embedded numbers (it must exist locally, else the script
   stops with a message); snapshot `config/`.
   **Then check the recovery record (no database): `recovery-check`, run with the candidate image before anything is
   stopped.** A missing, unconfigured, unreachable, corrupt or discontinuous record refuses the promotion (exit 1, the
   class and the CLI's message are printed, nothing was stopped, started or changed). The pilot has no record on first
   use: run `scripts/pilot-release.sh recovery-init <tag>` once before the first promotion (see Recovery record). The
   check's result is printed (`promote <tag>: recovery record ok (recovery-check: ok head=<seq>:<hex> …)`) and the head is
   written to the release's record entry (`recovery_head`, `recovery_checked_at`), so `status` shows it. The check runs
   with `--expected-head <floor>` once the release record holds a **recovery floor**, the last head this installation
   confirmed: a record older than it, or forked from it, is refused (class `stale-or-forked`). No floor means the first
   promotion after `recovery-init`. After a successful promote (or rollback) the floor is raised to the head seen, never
   lowered. `backup` uses the same floor for its own check.
2. Stop the proxy, the daemon and the app: no reader or writer is open while the schema changes. PostgreSQL stays up
   (the script starts it and waits until it is healthy if it was down).
3. **Guard an existing database** before anything migrates or starts: unless the database has no `_sqlx_migrations`
   table yet (a fresh one), the live state is read with the diagnostic image (with the candidate itself while there is
   no diagnostic image yet) and the same compatibility rule as a rollback is applied against the candidate's embedded
   numbers. On promote, an applied migration *below* the embedded maximum is the normal forward move; the promotion is
   refused (exit 1, everything stays stopped) when the applied maximum is above the candidate's embedded maximum or the
   ledger holds an event schema version above what the candidate supports.
4. Record the release, then `app /app/cli migrate` with the **new** image, as its own step, so a failed migration leaves
   everything stopped (the app's own start also migrates; running it first is the documented order).
5. Start the app and wait for its health check (a plain-bash request to `/health` inside the container; the runtime
   image has no `curl`).
6. Start the daemon, then the proxy: nothing is reachable from outside until the app is healthy.
7. Write `current`, `diagnostic` and the release's `recovery_head` (the head the pre-promote check saw).

`/health` is liveness only: it says the process answers, not that PostgreSQL or S3 work.

Other Compose commands after a promotion (for example reloading the proxy after a certificate renewal) go through
`scripts/pilot-release.sh compose <docker compose args>`, which runs `docker compose -f docker-compose.yml -f
docker-compose.pilot.yml <args>` with the current release's image id and configuration snapshot:

```bash
scripts/pilot-release.sh compose exec proxy caddy reload --force --config /etc/caddy/Caddyfile
```

A `compose` subcommand that can start a service (`up`, `start`, `restart`, `run`, `create`) holds the release lock for the
whole command (so a restore cannot interleave) and is refused when another operation holds it. While the
`restore-incomplete` marker exists (see Restore), `compose` **fails closed**: only `compose <verb> ...` with the verb as
the **first** argument and one of `ps`, `logs`, `config`, `images`, `ls`, `top`, `version`, `exec`, `stop`, `down`, `rm`
runs; anything else is refused, global options before the verb (`--progress plain up`, `-f x up`), unknown verbs
(`watch`) and the start verbs alike, even for a caller that holds the lock.

## Roll back

```bash
scripts/pilot-release.sh rollback <tag>
```

The command has two phases, and the split is deliberate:

1. **Input validation, with the running stack undisturbed.** The tag has a record (with an image id and a configuration
   snapshot), a current release is recorded and differs from the target, the target's recorded image id still exists
   locally, its snapshot exists, and a diagnostic image is recorded and exists. **The target image's `recovery-check` must
   pass** (with `--expected-head <floor>` once the release record holds one, as for promote); an image that cannot run it is
   refused here. Any failure is a refusal that stops nothing.
2. **The compatibility decision, with the writers stopped.** Stop the proxy, daemon and app (fail closed); read the live
   database with the pinned diagnostic image (highest applied migration, highest event schema version in the ledger);
   compare with the target's record; only if the target supports both, start it from its recorded image id and
   snapshot (app, daemon, proxy) and write `current`.

The compatibility rule: the rollback is **refused** after the stop (exit 1, the message names the number that is too
high, everything stays stopped) when

- `migrations_applied_max` is higher than the target's `migrations_embedded_max` (the database has a migration the
  target does not know), or
- `ledger_event_schema_max` is higher than the target's `event_schema_supported_max` (the ledger holds an event
  version the target cannot read).

Two lines of defence: this guard, and SQLx, which itself refuses a binary that finds an applied migration it does not
know. The guard is needed for the second case: decoding an event payload does not dispatch on the stored schema
version, so an older binary would not fail cleanly; the guard compares the ledger's highest version with what the
target supports. Its limits: it compares maxima, not individual rows; it trusts the recorded numbers of the target
(including numbers asserted by hand for a `register`ed legacy image); and the diagnostic image must itself know the
live state.

A refusal never reopens access by itself. After one, proxy, app and daemon stay stopped and `current` still names the
release that was running before. The operator decides: promote the current (or a newer) tag again, or restore from a
backup into a fresh project (see Backups and Restore below).

`scripts/pilot-release.sh status` prints the record and `docker compose ps`.

## Observability

- Set `OTEL_EXPORTER_OTLP_ENDPOINT` (OTLP/HTTP) to export traces and logs; empty means export off.
- `GET /metrics` serves the Prometheus text. The request counter is
  `http_server_requests_total{http_request_method, http_response_status_code}` and the duration histogram
  `http_server_request_duration_seconds`; `/health` and `/metrics` requests are not counted. `/metrics` bypasses the
  session layer in the app, so the proxy answers 404 for `/metrics` (`config/pilot/Caddyfile`): scrape `app:8080` from inside the
  Compose network.
- `docker-compose.pilot-monitoring.yml` adds a `grafana/otel-lgtm` container that does both: OTLP export from the app and
  the scrape job with the alert rules (`config/pilot/prometheus.yaml`). Name the file in
  `IDEAPOT_PILOT_EXTRA_COMPOSE_FILES`, set `IDEAPOT_PILOT_GRAFANA_PASSWORD`, run
  `scripts/pilot-release.sh compose up -d --wait lgtm` and promote again. Grafana is on `127.0.0.1:13000`, Prometheus
  (no login) on `127.0.0.1:19090`. On the workstation pilot: [pilot-host-envelope-playbook.md](pilot-host-envelope-playbook.md).
- The proxy serves its own metrics on a second plain-HTTP listener, `proxy:2020` (`config/pilot/Caddyfile`), not
  published by any compose file; the containers of the Compose network can read it, and so can the host through the proxy container's address. `caddy_reverse_proxy_upstreams_healthy` is 0 while the
  proxy's check of `/health` fails and it answers 503: those requests never reach the app, so `up{job="ideapot"}` stays 1.
- With another Prometheus, it must scrape the app and the proxy directly inside the Compose network, with the jobs named
  `ideapot` and `ideapot-proxy` (the alert rules select them):

  ```yaml
  scrape_configs:
    - job_name: ideapot
      metrics_path: /metrics
      static_configs:
        - targets: ["app:8080"]
    - job_name: ideapot-proxy
      scrape_interval: 15s
      metrics_path: /metrics
      static_configs:
        - targets: ["proxy:2020"]
  ```
- Span redaction: before spans leave the process, the attributes `authorization`, `cookie`, `url.query` and
  `url.full` are removed from every span. Span events and span links are filtered the same way. Limits: log records and resource attributes are not
  touched, so do not put those values there.
- Do not enable TRACE for `hyper_util` or `reqwest` on a pilot host. Their transport diagnostics can write destination
  hosts and ports to stdout. Span redaction and the OTLP log filter do not cover stdout, whether export is on or off.
- `/health` is liveness only (see Promote).

## Alert criterion

`config/pilot/alerts.rules.yml` has five rules; `scripts/check-pilot-alerts.sh` runs `promtool check rules` and the
unit tests `config/pilot/alerts.tests.yml` (series that fire, healthy ones, a low-traffic one with 100% 5xx
that does not, a missing target, and the proxy outages) with the pinned `promtool` image (`--pull never`; `--pull` allows the first pull).

| Alert | Fires when | Severity |
|---|---|---|
| `IdeaPotHttp5xxRatioHigh` | more than 5% of the requests of the last 10 minutes were 5xx, with at least 20 requests in that window, for 10 minutes | page |
| `IdeaPotInstanceNotScraped` | `up{job="ideapot"} == 0` for 5 minutes | page |
| `IdeaPotTargetMissing` | `absent(up{job="ideapot"})` for 5 minutes: no such target at all (the pilot has exactly one) | page |
| `IdeaPotProxyNoHealthyUpstream` | the proxy's upstream health was 0 for 2 minutes within the last 5 (steady or intermittent); clears within 5 minutes of recovery | page |
| `IdeaPotProxyHealthUnknown` | `absent(caddy_reverse_proxy_upstreams_healthy{job="ideapot-proxy"})` for 2 minutes: proxy not scraped, target missing or no upstream health; a release promotion that keeps the proxy down over 2 minutes raises it | page |

The thresholds (5%, 10 minutes, 20 requests, 5 minutes; 2 minutes within 5 and 2 minutes for the proxy) are **proposals** until 13.16 confirms them. The scrape jobs
must be named `ideapot` and `ideapot-proxy`. Who is notified, and through which channel, is the operator's decision, recorded in 13.16;
nothing here sends a notification.

## Rehearsal

`scripts/verify-pilot-ops.sh <worktree> <evidence-dir>` builds the production runtime image (tagged
`ideapot-pilot:rehearsal-<runid>-a|b|old`; these tags are removed at exit, nothing else is pruned), then on synthetic
data: shows a promotion refused (nothing started) while the recovery record is not initialised, initialises it with
`recovery-init`, promotes with the e2e RustFS as the S3 endpoint and checks `/health` over HTTPS with a test CA; shows the
lowered PDF limit refusing an upload (bucket unchanged) and an upload within it stored under the exact blob key the API
returned; promotes a second tag and rolls back to the first; and checks that rolling back to an image with fewer
migrations, rolling back when the ledger holds a higher event schema version, and promoting over that same ledger are
all refused with everything stopped. The run directory comes from `mktemp -d` and the Compose project name is derived from
it; the run removes only its own project, directory and tags.

**The run-owned environment.** Neither rehearsal edits `.env`. `scripts/pilot-run-env.sh` copies it into a 0600 file under
the run directory and points Compose at that file (`COMPOSE_ENV_FILES`) for every call of the run. A demo password
Compose requires that the `.env` lacks (absent, empty or still a `replace-with-` placeholder: the `TRACER_*` and `DEMO_*`
passwords) is generated afresh for each run in that copy; a value only the operator can give (`POSTGRES_PASSWORD`,
`CURSOR_KEY`, `IDEAPOT_E2E_S3_SECRET_ACCESS_KEY`) is required by name (values are plain `KEY=value`, never quoted), and a missing one stops the script with exit 2
before any Compose call (`run env: <KEY> is required in .env`, never a value). The rehearsal's shell is stripped of those
keys first, because a shell value beats an env file in Compose. `cargo xtask verify` compares the keys
that the helper generates or requires, plus the ones each rehearsal exports itself, with every `${NAME:?` key of
`docker-compose.yml` and `docker-compose.pilot.yml`; a new required key that no generator supplies fails it, naming the
script and the key. The helper's own offline check is `scripts/pilot-run-env.sh --self-test`.

## Backups

`scripts/pilot-backup.sh` makes one backup set per run: a directory `<backup-root>/<UTC timestamp>-<kind>/` (mode 0700) with

| File | Content |
|---|---|
| `.ideapot-backup` | Marker: only directories that carry it (and a manifest) are ever pruned. |
| `db.dump` | `pg_dump -Fc` of the database, taken inside the postgres service (mode 0600). |
| `objects/` | A full copy of the S3 bucket (key paths preserved), made by the pinned `rclone` image. It includes the blob store's identity marker `.ideapot-store-id` (8.30, see Connecting the blob store): the marker is an object in the bucket root, so a copy of the bucket carries it and a restore into an empty bucket brings it back. The binding of the ledger is in `db.dump`. |
| `recovery-record/` | The recovery record at backup time: one file `<20-digit sequence>.seg` per segment, exactly the stored objects, exported after the chain was verified (mode 0700 directory, 0600 files). It travels with every backup and is covered by the manifest digests. |
| `manifest.json` | Version 2. Size and sha256 of the dump, of every object and of every recovery record file (computed on the host over the copied files), the creation time, the kind, a copy of the current release's record entry (tag, image id, embedded numbers), the database state (`cli db-state`) at backup time and `recovery_head` (`<sequence>:<hex>`, the record's head at backup time: the cutoff a restore must reach). A version 1 manifest (taken before the recovery record existed) still verifies but has no `recovery_head`, so `restore` refuses it: take a new backup. |

**Not in the set:** `.env` and every other secret, the TLS certificate and key, the release record file
(`releases.json`) and the configuration snapshots under `IDEAPOT_PILOT_STATE_DIR`, the RustFS volume itself, Prometheus
data and logs. Back the secrets up **separately** (an encrypted store of the operator's choice, not next to the dumps: a
restore needs the same `CURSOR_KEY`, see Secrets). The release record entry in the manifest says which image the dump
belongs to; the image and its configuration come from the commit that built it. Sessions are in the dump but are
invalidated by every restore.

**Destination.** A directory outside the repository checkout and outside the RustFS volume, on another disk or host
when possible, mode 0700 (the script refuses a root inside the checkout or readable by group or others, and takes an
exclusive lock on `<backup-root>/lock`). It holds personal data of the pilot: protect it like the database. The sets are
not encrypted. A destination disk without encryption is the user's decision and accepted risk
([pilot-records.md](pilot-records.md), Who runs it).

**Schedule (approved values).** One *scheduled* backup every week, keeping the newest 12; one *pre-promotion* backup before
every promotion, keeping the newest 5. Prune never removes the newest backup of a kind that still verifies, never
touches a directory it did not create, and deletes nothing without `--apply`.

**Writers stop during a backup.** The dump and the object copy must describe the same moment, so proxy, app and daemon
are stopped first (the script refuses to run otherwise) and postgres stays up. The pilot is therefore unavailable for the
duration of the dump and copy; schedule it outside use. The script does not restart anything: reopen the same release
through the release script, whose guard checks the database again.

**The recovery record is checked, settled and exported first.** Before the dump, `backup` runs `recovery-check` (no
database) through the CLI of the current release, exactly as it reads `db-state`, with the `--expected-head` floor from
the release record: a stale or forked record is refused here, before anything is appended to it. It then runs
`recovery-resolve` (8.29, acceptance only: never `--writers-stopped`) against the live database, so a request whose commit
landed but whose receipt the record never got (a lost outcome task) is accepted in the record before anything is
exported; exit 0 and exit 16 (a request absent from the live ledger stays unresolved; the backup prints a neutral line
for it and the `unproven` rule below judges it) continue, any other exit aborts. The settlement may have appended
segments, so the plain check runs again and its head is the one the rest compares against. Then it runs the same check
against the live database (`recovery-check --with-db`, same floor) and `recovery-export --out <set>/recovery-record/`. A
failing check aborts the backup with the CLI's message and its class (nothing is kept); the post-settlement check, the
check against the database and the export must report the same head, which goes into the manifest as `recovery_head`.
The backup never writes `RequestRejected`: a request absent from the live ledger stays unproven. "Nothing was kept"
is about the backup set: an acceptance that `recovery-resolve` appended to the live record stays after an aborted backup
(it records a fact, that the commit is in the live ledger, and appending it again is idempotent).

**A backup refuses while a deletion request is unproven (8.15).** The check against the database reports `unproven=<n>`:
the number of deletion requests whose effect the record holds, that the ledger does not hold and that the record neither
confirms nor refuses (see Recovery record). A set that holds such a request can only be restored after `recovery-resolve`
settles it, so the backup says so now instead of at restore time: with `unproven` above 0 it exits 1 before
`recovery-export`, the dump and the object copy, keeps nothing, and names `recovery-resolve`, the count and
`--accept-unproven-deletions`. The backup's own `recovery-resolve` already settles every request whose commit landed, so
only a request absent from the live ledger can still refuse it. The steps before a backup:

1. Stop the writers (`scripts/pilot-release.sh compose rm -sf proxy daemon app`; postgres stays up).
2. Run `scripts/pilot-release.sh compose run --rm --no-deps -T app /app/cli recovery-resolve` against the live database.
   Do not skip it because `unproven` is 0: a commit whose outcome task was lost leaves the record without its
   acceptance while the live `unproven` counts nothing, and an older retained backup then refuses to restore from that
   record (`unproven` on the older backup). The backup runs this step itself; running it here shows the counts first.
3. Run `scripts/pilot-release.sh compose run --rm --no-deps -T app /app/cli recovery-check --with-db`. With `unproven=0`
   go to the backup. (The backup runs the same check with the `--expected-head` floor of the release record; this
   pre-check does not, so a record older than the floor is refused by the backup, not here.) The CLI of the current
   release must be one that prints `unproven=` (8.14 or later): the backup refuses output without it.
4. With `unproven` above 0 (a request absent from the live ledger) run
   `scripts/pilot-release.sh compose run --rm --no-deps -T app /app/cli recovery-resolve [--writers-stopped]` against
   the live database. Add `--writers-stopped` only when no commit is in flight (step 1 satisfies this; a server that
   is still running or a retry about to land does not); without it the absent request stays unresolved (exit 16) and
   the backup refuses it. Then back up.

**`--accept-unproven-deletions` (one backup only).** When a request cannot be settled (no window to stop the writers, or
the live ledger is the very thing being backed up before a risky change) the operator may accept that one backup with the
unproven requests in it: `scripts/pilot-backup.sh backup <root> --accept-unproven-deletions`. The backup then continues
with a warning that names the count. The option is per invocation: it is not a default, not an environment variable and
not part of the manifest, so the next backup refuses again. **It lifts only a normally read `unproven` above 0**: the
check against the database exited 0, printed a `recovery-check: ok` line with a valid head equal to the first check's head
and a numeric `unproven`. A failing check (any non-zero exit: corrupt, stale or forked, store unavailable), a
malformed line (a missing or non-numeric `unproven`, such as `unproven=na`), a head that differs from the first check's and
a damaged record are refused even with the option, and it never bypasses the first check, the floor or the export. With
`unproven=0` the option changes nothing and prints nothing extra. **A restore of a set taken with it refuses**
(`recovery-apply` exits 17 before any write or removal) until `recovery-resolve` settles the requests against the live
database; nothing is erased or opened on the way, so the set is better than no backup, but it is not restorable by itself.
Never use it to get past a failing check.

```bash
export IDEAPOT_S3_ENDPOINT=... IDEAPOT_S3_BUCKET=... IDEAPOT_S3_ACCESS_KEY_ID=... IDEAPOT_S3_SECRET_ACCESS_KEY=...   # as in .env (and the IDEAPOT_RECOVERY_S3_* variables, which the CLI containers read)
scripts/pilot-release.sh compose rm -sf proxy daemon app
scripts/pilot-backup.sh backup /srv/ideapot-backups --kind scheduled [--accept-unproven-deletions] [--pull]
scripts/pilot-backup.sh verify /srv/ideapot-backups/<timestamp>-scheduled
scripts/pilot-release.sh promote <current-tag>
scripts/pilot-backup.sh prune /srv/ideapot-backups --keep-scheduled 12 --keep-pre-promotion 5            # dry run
scripts/pilot-backup.sh prune /srv/ideapot-backups --keep-scheduled 12 --keep-pre-promotion 5 --apply
```

Before a promotion: stop the writers, `backup ... --kind pre-promotion`, then `promote <tag>`. `--pull` allows the one
explicit first pull of the pinned rclone image (otherwise `--pull never`); the S3 credentials reach that container by
name only (`-e NAME`), never as a value in a command line. A plain-HTTP endpoint (`IDEAPOT_S3_ALLOW_HTTP=true`) works: rclone
accepts `http://` endpoints. The rclone container joins the Compose project's network (override with
`IDEAPOT_BACKUP_DOCKER_NETWORK`), so an endpoint such as `http://rustfs:9000` resolves.

`scripts/pilot-backup.sh --self-test` (no Docker: a scripted fake `docker` stands in for the CLI containers) covers the
recovery paths of `backup`: `recovery-resolve` runs once, without `--writers-stopped`, after the first check (a stale
record is refused before it) and before the check against the database and the export, even with `unproven=0`; the plain
check runs again and its head is the one the later steps compare against; exit 16 of it continues into the `unproven`
rule and any other exit aborts before the check against the database or the export; the clean record passes with and without `--accept-unproven-deletions`, an unproven record is
refused with exit 1 before `recovery-export`, the option lifts only a numeric `unproven` above 0 and prints the warning,
and it does not lift a failing check (any non-zero exit: corrupt, stale, store unavailable), `unproven=na`, a malformed line, a
changed head or a damaged record. `cargo xtask verify` runs this self-test (it needs `node` and `flock`, not Docker, a network or a
running stack) and fails with the self-test's output when a step fails. The refusal rule is pinned at both ends: a
single unproven request (`unproven=1`) and two (`unproven=2`) must be refused, and the verification also runs the self-test
on copies of the script whose rule tolerates one or two unproven requests and demands that each fails at its own step. A
rule that tolerates three or more is not covered. The self-test ignores any `FAKE_*` variable of the caller's environment.

`backup` ends by comparing the copy with the bucket listing, recomputing every digest and verifying the set (below); a set
that fails any of these is deleted and the command fails. `verify <dir>` requires a real directory (the set may contain no
symbolic link anywhere: `objects/` and `recovery-record/` real directories, marker, manifest and dump regular files),
repeats the digest and listing checks (no extra and no missing object or record file), requires the manifest to carry the
database state (`db_state.migrations_applied_max` and `ledger_event_schema_max`, non-negative integers) and, for a version 2
manifest, a well-formed `recovery_head` with one exported file per sequence from 0 to the head's sequence, and runs in
one-off containers of the pinned postgres image (the reference is read from `docker-compose.yml`) both `pg_restore --list`
and a full read of the archive (`pg_restore --file=/dev/null`, which decompresses every table's data). It exits non-zero
naming the first problem. That proves the archive and the exported record files are the bytes that were backed up and
that the dump is readable end to end; **it does not prove that a restore will succeed, and it does not verify the record's
chain** (digests, previous-segment links, installation): `verify` checks the exported record only through the manifest's
digests and file names. The chain is proven by the CLI (`recovery-check`, `recovery-apply`, `recovery-import`) at the
moment it matters: when the backup is taken and when it is restored.

`backup` and `restore` hold the release lock (the file `scripts/pilot-release.sh` locks) for the whole command, and
`rotate-db-password` too. `scripts/pilot-release.sh compose up|start|run|restart|create` is refused while another
operation holds that lock, and refused outright while the `restore-incomplete` marker exists; with the lock free and no
marker it proceeds without holding it. Promote and rollback are the supported way to start services; the only caller that
starts them while holding the lock itself is `rotate-db-password`, which says so with `IDEAPOT_PILOT_LOCK_HELD=1`.

## Restore

A restore always goes into a **fresh, isolated Compose project**: a new `COMPOSE_PROJECT_NAME` (new database volume), an
empty bucket that already exists (the servers never create buckets; use `cli blob-bucket create` or your S3 tooling), the
`IDEAPOT_S3_*` variables of **that** bucket, and the same `.env` secrets as the instance that was backed up (the same
`CURSOR_KEY`).

```bash
export COMPOSE_PROJECT_NAME=ideapot-restore-<date>        # plus the IDEAPOT_PILOT_* and IDEAPOT_S3_* variables of the target,
                                                          # and the IDEAPOT_RECOVERY_S3_* variables of the record store
scripts/pilot-backup.sh verify /srv/ideapot-backups/<set>
scripts/pilot-backup.sh restore /srv/ideapot-backups/<set> --image <image id or tag> [--import-record] [--pull]
```

In order, `restore` (it holds the release lock throughout):

1. runs `verify` first and stops on any problem;
2. takes the target image's numbers from the image itself (`cli db-state --embedded`) whenever it can report them and
   compares them, with the guard of the release script (`scripts/lib/pilot-guard.sh`, which reads every number as a plain
   decimal and refuses anything non-numeric), against the database state recorded in the backup: a newer database than the
   image supports is refused **before anything is touched**, naming `migrations_applied_max` and/or
   `ledger_event_schema_max`. Only for a legacy image built before `db-state` existed, which cannot report, is
   `--assert-embedded <migrations_max> <event_schema_max>` accepted; the restore then says that the numbers are the
   operator's assertion. Giving the flag for an image that can report is refused;
3. refuses, before touching anything, when no available image can run `db-state` against the restored database (the
   recorded diagnostic image, else `--image`);
4. refuses when app, daemon or proxy run in the project, when the target database holds anything outside the system
   schemas (any relation including views and sequences, extra schemas, routines) or the bucket holds any object
   (restoring into a non-empty target is refused);
5. writes the incomplete-restore marker `<IDEAPOT_PILOT_STATE_DIR>/restore-incomplete` (mode 0600), loads the dump
   (`pg_restore --no-owner --exit-on-error`), copies the objects back, and checks that the bucket listing equals the
   manifest (keys and sizes) and that the bytes equal the backup copy (`rclone check --download`);
6. runs the compatibility check again on the restored database with the image chosen in step 3, refusing with exit 1 when
   the restored state exceeds what the target supports; services were never started;
7. revokes **every** restored session in SQL (`auth_sessions.revoked_at`), because a restored dump can resurrect a session
   that was revoked after the backup was taken. Everyone logs in again;
8. **the recovery gate**: with `--import-record`, first `recovery-import` of the backup's exported record into the empty
   store; then the **acceptance-proof capability check**, the read-only, database-free `recovery-check --expected-head
   <the manifest's recovery_head>` run with the selected image, whose `ok` line must carry an `unproven=` value (`na` or
   digits; an image built before 8.14 prints none, would read a request whose acceptance was never proven as accepted,
   and is refused: restore with a current image); then **the migration of the restored database with that image**
   (`app /app/cli migrate`, idempotent for a current database) followed by a `db-state` read that must report the
   target's `migrations_embedded_max` (the image's own number; for a legacy image the operator's assertion) as
   `migrations_applied_max` (a dump taken before the newest migrations is brought to the image's schema, which the
   replay needs); only then `recovery-apply --expected-head <the manifest's
   recovery_head>` (chain proof, head not older than the backup's, replay) and `recovery-check --with-db
   --require-applied --expected-head <the head recovery-apply reported>` (nothing pending; the head it confirms is
   printed as `confirmed head`). Any failure keeps the marker, prints the failure with its class and exit code, and exits
   non-zero; a refused capability check or a failed or unconfirmed migration never reaches `recovery-apply`;
9. removes the marker. Only a restore that passed all of the above removes it.

**The incomplete-restore marker.** While `restore-incomplete` exists, `scripts/pilot-release.sh promote`, `rollback` and
every service-starting `compose` subcommand (`up`, `start`, `restart`, `run`, `create`) refuse (nothing is started or
changed), and a restore of another Compose project is refused. It is left by a restore that failed after its first
mutation (dump load, object copy, listing or byte check, compatibility, session invalidation, **recovery import,
acceptance-proof capability check, migration, replay or final check**). Recovery: drop that project's database with
`docker compose down -v` (that project only), **empty or
replace the target bucket by hand** (external object storage keeps the partially restored objects; `down -v` does not
touch it), then run `restore` again in the same project name; the successful run removes the marker. Refusals that happen
before the first mutation (a non-empty target, a newer database, a running service, a backup without `recovery_head`)
leave no marker. A failure of the recovery gate leaves the restored database and objects in place but **not proven**:
never reopen them.

**Restore never starts a serving process.** Reads stay closed. It ends with `restore complete: no serving process was
started; reopen only through scripts/pilot-release.sh promote`, then a summary of the replay (head, applied, skipped,
noop) and either a NOTE on the condition under which the replay is authoritative or, after `--import-record`, a WARNING:
the reopen step is a promotion of the intended tag, which runs the same compatibility guard, recovery check and migration
order as any promotion.

**What a restore guarantees, and what it does not.** A restore that ends with `restore complete` has proven the recovery
record and replayed the restrictions it holds (see Recovery record); sessions are revoked, no serving process was started,
and the operator reopens through `scripts/pilot-release.sh promote <tag>` (which checks the record again). The restored
instance is **authoritative for sharing, members and withdrawn material up to the record's head** only if the store was the
one the pilot wrote to; after `--import-record` it is authoritative only up to the backup, and the script says so. Blob
objects deleted after the backup are back in the bucket; objects uploaded after the backup are not in it.

A same-host restore needs the second project not to collide with the first: the base compose file publishes postgres on
`127.0.0.1:5432` and the pilot file publishes the proxy on `IDEAPOT_PILOT_BIND:443`. Put an extra compose file in
`IDEAPOT_PILOT_EXTRA_COMPOSE_FILES` for the restore project that drops or changes those bindings (the rehearsal does
exactly this: `postgres: ports: !reset []` and `proxy: ports: !override ["127.0.0.1:<free port>:443"]`), and use another
`IDEAPOT_PILOT_BIND`/port for the proxy when it is promoted. Or restore on another host.

## Recovery record

**What it is.** A content-free, append-only record of the restrictions made in the database (a share stopped, a member
removed, material withdrawn or access lost, a sharing administrator or a data-processing approval revoked or **replaced**
by another: on replay the replaced approval is revoked again, never re-granted; a connector scope grant revoked: it is revoked again, never re-granted), kept in a
**separate S3 bucket with its own key**, outside the database and outside the attachment bucket. Each restricting command
writes its effects (kind, subject, recipient, ids, versions, actor and time; never a reason, title or body) as one
immutable segment: a format version, the installation id, a strictly increasing sequence number, the digest of the
previous segment and its own digest. A backup restores an old state; the record is what lets the restore re-apply the
restrictions made after it, and what lets the operator prove that none is missing.

**The write-ahead rule.** For a command that restricts, the effects are appended to the record and read back **before**
the database commit. If the store does not acknowledge (down, slow beyond `IDEAPOT_RECOVERY_S3_TIMEOUT_MS`, a rejected
write), the command **fails and nothing is committed**: it is refused as temporarily unavailable (a retryable error) and
the server logs `recovery record unavailable`. This is deliberate: a restriction that could not be recorded must not
take effect only in a database that a restore can undo. What to do: make the record store reachable (its endpoint,
bucket, key and clock; `scripts/pilot-release.sh compose run --rm --no-deps -T app /app/cli recovery-check` shows the
class), then repeat the command; it is safe to retry. Commands that do not restrict, reads and logins do not touch the
record. `IDEAPOT_RECOVERY_S3_ENDPOINT` is required by the pilot profile, so a pilot without a record cannot start; a
server whose record is configured but not initialised refuses to start.

**The recovery bucket must differ from the attachment bucket**: with the same endpoint and bucket name the server refuses to
start. A whitespace-only `IDEAPOT_RECOVERY_S3_ENDPOINT` is refused as a configuration error (it does not mean "not
configured").

**First-time set-up (once per installation).** Create the bucket and key (no lifecycle expiry on the
bucket), set the `IDEAPOT_RECOVERY_S3_*` variables, then

```bash
scripts/pilot-release.sh recovery-init <tag>      # prints: recovery-init: ok installation=<uuid> head=0:<hex>
scripts/pilot-release.sh promote <tag>
```

`recovery-init` writes the genesis segment with a fresh installation id and refuses (exit 11) when a record already
exists; run it again only after a deliberate decision to start a new installation (the old record then no longer applies
to new backups). Until it ran, `promote` and `backup` refuse with the class `missing`.

**Commands** (the CLI; each reads `IDEAPOT_RECOVERY_S3_*`, prints one stable line on stdout when it succeeds and
`<command>: FAIL <class>: <detail>` on stderr when it does not, never a secret; the scripts run them for you):

| Command | Does | Success line |
|---|---|---|
| `recovery-init` | creates the genesis segment | `recovery-init: ok installation=<uuid> head=<seq>:<hex>` |
| `recovery-check [--expected-head <seq>:<hex>] [--with-db] [--require-applied]` | reads the whole record and verifies the chain; `--expected-head` also refuses a record older than, or forked from, that head; `--with-db` counts the effects not yet applied in the database plus the deletion requests whose removal reading does not confirm; `--require-applied` fails when any is pending or `--with-db` is missing; a deletion request that is not in the database and that the record neither confirms nor refuses is **unproven**, counts in `pending` and in `unproven` | `recovery-check: ok head=… segments=<n> effects=<n> pending=<m\|na> unproven=<u\|na> deletions=<n> deletion_head=<seq>:<hex>\|none` |
| `recovery-apply --expected-head <seq>:<hex>` | check (needs the database), replay, remove again what each deletion request listed and confirm it in the stores, re-count; idempotent; refuses (17) before any write while a deletion request is unproven | `recovery-apply: ok head=… applied=<a> skipped=<s> noop=<n> deletions=<n> erased=<e> deletion_head=<seq>:<hex>\|none` |
| `recovery-resolve [--writers-stopped]` | against the **live** database, settles every deletion request the record holds without an outcome: the request event is in the ledger → records `RequestAccepted`; absent and `--writers-stopped` → records `RequestRejected`; otherwise leaves it unresolved (exit 16) | `recovery-resolve: ok accepted=<a> rejected=<r> unresolved=0` |
| `recovery-export --out <dir>` | verifies the chain, writes each segment as `<dir>/<20-digit seq>.seg` | `recovery-export: ok head=… segments=<n>` |
| `recovery-import --from <dir>` | into an **empty** store only, after the whole directory verifies as one chain from genesis | `recovery-import: ok head=…` |

| Exit | Class | Meaning |
|---|---|---|
| 0 | ok | |
| 2 | usage | bad arguments |
| 10 | not-configured | `IDEAPOT_RECOVERY_S3_ENDPOINT` is unset |
| 11 | missing | no record, or not initialised (for `recovery-init`: it already exists) |
| 12 | corrupt | a segment cannot be decoded, has a bad digest or an unknown codec version |
| 13 | discontinuous | a sequence gap, a previous-digest mismatch, a change of installation, or the chain does not start at genesis |
| 14 | stale-or-forked | older than, or not a continuation of, `--expected-head` |
| 15 | store-unavailable | the store cannot be reached or timed out |
| 16 | unapplied-effects | effects pending in the database, unproven deletion requests, `recovery-resolve` leaving a request unresolved, or `--require-applied` without `--with-db` |
| 17 | replay-failed | the replay failed or left effects pending, or a deletion request is unproven (nothing was written or erased) |
| 18 | import-rejected | the import target is not empty, or the input is invalid |

A file present is not a proof: the chain from genesis to the head, every digest and the head being not older than the
head the operator knows are. A **truncation** (the newest objects deleted) is a valid shorter chain; it is exposed only
against an independently known head (the manifest's `recovery_head`, the head printed by the last `promote`/`backup`,
kept by the operator). Keep a recent head outside the store.

**Retention.** The record is kept **until the oldest backup that could resurrect an earlier state is gone**: never
expire, shorten or recreate the bucket while any backup in the retention schedule (12 scheduled, 5 pre-promotion) is
still restorable. Prune deletes only backup sets; each set carries its own copy of the record up to its head
(`recovery-record/`), so the copies are covered by the same retention, but the **live store must hold the full record**
for a restore to see what came after the newest backup. Back the key up with the other secrets.

**Restore with replay.** `scripts/pilot-backup.sh restore` takes the `recovery_head` of the backup's manifest as the
cutoff to reach. After the dump, the objects and the session revocation, and **before** the marker is removed, it
(optionally imports the record, then) checks that the selected image reports acceptance proofs (`recovery-check
--expected-head <manifest head>`, read-only, no database; no `unproven=` value means the image is refused), migrates the
restored database with that image (`migrate`, then `db-state` must report the target's level), and only then runs
`recovery-apply --expected-head <manifest head>` against the restored database and `recovery-check --with-db
--require-applied --expected-head <manifest head>`. The replay appends, for every effect whose cause event is not yet in
the restored ledger, the same restricting event (with the original actor, a recovery marker and a deterministic
idempotency key) and folds it into the projections; an effect whose target does not exist in the restored data is a no-op
and creates nothing; a second run applies nothing. If any step exits non-zero the **marker stays**, the CLI's message,
the class and the exit code are printed, the restore exits non-zero and nothing may be reopened. A failed migration may
leave the restored database partly migrated: drop it, empty the target bucket and redo the restore; nothing was replayed
and no service started. A restore of a version 1 backup is refused before anything is touched.

**A connector scope revocation is replayed; a grant never is.** For each recorded revocation of a connector scope the
replay reads the topic's scope events and, when the cause event is not there and the named grant is still active in the
restored database, appends a new `ConnectorScopeRevoked` for exactly that grant (the recorded actor, no content write).
A grant that is absent or already revoked is a no-op, and a later, distinct grant of the same scope is another grant and
is not touched. A grant is not a reduction, so the record holds none and a replay never creates one: after a restore,
grants made after the backup are gone and must be granted again through `cli admin connector-scope grant`.

**A deletion request is replayed and then carried out again.** The restored database holds the texts and file bytes a
deletion request had already removed: the removal is undone with the database and the bucket. For every recorded
deletion effect `recovery-apply` (1) appends a new `MaterialDeletionRequested` for the person the record names (header
actor the system, causation the cause; the replay does not judge who may ask) when the material exists in the restored
database, the cause is not in its ledger, no earlier replay wrote it, no other request already restricts the material and
the record proves the request was accepted (see **A deletion request is applied only on proof** below); a material the
restored database does not have is a no-op; (2) for every request the restored ledger then holds, removes
the stored texts (including the title, the extracted text and the interpretation of every revision) and the file bytes
of **every revision's key**, reading each store again, and the blobs only when, in the same pass, every key's own object
version history shows nothing under it and the bucket's retention settings are confirmed. On an S3 store the history
check lists every page of the bucket's object versions and delete markers under the key: a version, a delete marker, or
an object kept by retention or a legal hold under that key is "still stored", and a listing that cannot be read to the
end (unreachable store, refused request, a response that is not a version listing) is the same refusal as an unreadable
retention setting. The product only reads this history: it never deletes object versions, delete markers or holds, so
what remains must be removed in the store itself (or the bucket made unversioned) before the next run. A request that is
not confirmed (no readable blob store, a failing delete or read, an unreadable key history or retention check, a failing
text store) ends `recovery-apply` with exit 17 (`replay-failed`, the number of
requests only, no store message or key) and the marker stays. The message counts requests; it does not say which store
failed. First check the blob store settings (`IDEAPOT_BLOB_BACKEND` and its variables, the bucket's versioning, lock and
default retention) and that the restored objects are present, then run `recovery-apply` again: it is repeatable and
reaches the same final state. When the blob store could not be opened at all, the message adds a fixed hint to check
`IDEAPOT_BLOB_BACKEND` and its settings (no error text, key, path or endpoint). When it opened but is not the store the
ledger is bound to (8.30), the message adds a second fixed hint that names `deletion-store check` and `deletion-store bind`
(see Connecting the blob store: it says what each refusal means and what to do).
`recovery-check --with-db` counts an unconfirmed request in `pending` (reading only: no stored text for any listed
reference, an erasure record for each, every listed key missing with no version or delete marker under it, and the
retention settings readable), so
`--require-applied` fails with 16 until it is 0. The blob store is the one the application uses
(`IDEAPOT_BLOB_BACKEND`, `IDEAPOT_BLOB_DIR` or `IDEAPOT_S3_*`) and it counts only when it is also the one the ledger is
bound to (8.30): a CLI that cannot open it, or that opens another store (an empty directory, another installation's bucket,
a copy that lost its marker), confirms no file original, and neither command registers a store.
A file that was uploaded after the backup is not in the restored ledger, so the pass does not know its key.
When the person who may ask (the registrant or an administrator) asks again for a material whose request a replay wrote,
the answer is the existing request's result (the same answer as a repeat of an ordinary request), not an error: nothing
new is written and the progress they see is the same. Anyone else still gets the same "not found" as before the
restore. If the replay's own record cannot be read, the answer stays the retryable "unavailable" error.

**An upload for a revision is removed with the request.** A new version's file is uploaded before the revision command
commits it, and a request that lands in between never names that key in the ledger. The browser therefore names the
material the upload is a revision of (`POST /api/topics/<topic>/attachments?filename=...&material=<material-id>`; a
malformed id is refused with 422) and the reservation records it. The commit of a deletion request for that material
moves its uploads that are still reserved to reclaiming, so the later revision commit is refused (a conflict); the
removal list also names every upload reserved for the material that no ledger event committed, and the removal pass,
`recovery-apply`, `recovery-check --with-db` and `deletion-status` treat each key like a file key: deleted, read as
absent, its version history proven empty, and the bucket's retention settings confirmed. Expiry only ends the right to
commit an upload, not a put that began earlier, so an upload's key is not reported removed, even when it reads as absent,
until its write has ended: the reservation has expired and is no longer reserved (the deletion request moved it to
reclaiming, so no revision upload can start a put) and no put is outstanding (the upload holds the key's write guard for
its whole put; a guard held, or not obtainable within 200 ms, keeps the key open). An upload that was still putting when
the request committed deletes its own bytes and is refused with the same `404`. The key stays open with the same refusal
as an unreadable retention setting (`blobs-not-removed`, no separate code); run the check again once the reservation
has expired (one hour by default for an upload) and the upload has ended; a key whose write guard stays held (a stuck
writer process) stays open until that process ends. An upload whose writer died, or never learned the answer of its
put, with the put possibly in flight (the writer records the key before it sends the put and removes the record when the
put has returned, or when it failed with a plain refusal) is different: the store may apply that put later, after any
check, and nothing in the product can see it. The key is never reported removed for that upload, whatever the clock and
whatever the bucket shows (`blobs-not-removed` stays, with the removal pass deleting an object that appeared late on
every run), so the deletion of that material stays incomplete. There is no operator override and no way to mark it
confirmed; the status is the honest one. An upload that names no material, another
person's upload, and an upload for another material are never touched (only the registrant's uploads under the
material's own topic count: nobody else can revise the material, so another person's upload naming it can never become a
revision and never holds up the request). An upload for a revision is accepted only from the material's registrant: for
anyone else, for a material that does not exist, is hidden, is in another topic or whose deletion was requested, the
upload is refused with the same `404` and nothing is stored, so a refusal never tells anyone that a request exists. An
upload that was reserved before the request is claimed by the request's own commit; one made after it is refused. An upload
that names no material (an API client, a browser bundle from before this change) is not tied to any material and keeps the
older behaviour: it is deleted only when its reservation is reclaimed after expiry. A reservation that cannot be read fails
the check like any store failure (never "no uploads").

**The deletion head.** `deletions=<n>` is the number of deletion effects in the record and `deletion_head=<seq>:<hex>`
the head of the **newest segment that holds one or the receipt of its commit** (`none` when there is none). It is in the form `--expected-head` takes:
a record given it as `--expected-head` is accepted only if it reaches that segment, so an export interrupted right after
the commit (the segment missing, exit 14), a record with a missing middle segment (13), a segment altered after sealing
(12) and an older export (14) are refused before the replay or any removal starts. Keep the `deletion_head` the last
`recovery-check` printed with the other off-store heads, and give it to `--expected-head` for the next restore: it is
the cutoff you restore against.
`recovery-check --with-db` also reads the blob bucket's retention settings and the version history of every listed
key (read only) when the record holds a deletion. What it proves is limited to what the record holds: a request whose
effect never reached the record is not in it.

The key history is one signed `GET ?versions` listing per listed key (sequential, one request when the key's prefix is
unshared), repeated by every pass, check and status read. The blob credentials therefore need the permission to list
object versions (`s3:ListBucketVersions` on AWS-compatible policies); without it, or on an S3-compatible service that
does not implement `ListObjectVersions`, every key stays unconfirmed under the same refusal as an unreadable bucket
setting, and no deletion completes. A delete marker alone holds no bytes, but it is refused too: it shows the key was
versioned (the bucket check refuses a versioned bucket anyway).

**A deletion request is applied only on proof.** The record is written before the database commit, so a deletion effect
can be in the record for a request nobody accepted: a version conflict, a failed commit, a server function cancelled
inside the commit. Removing the text is irreversible, so for a deletion the effect alone proves nothing. After the commit
returns, the application also records a content-free **receipt** (the request's cause id only): `RequestAccepted` after a
successful commit, `RequestRejected` after a definite refusal (conflict, not found, denied). After a commit error it first
asks the ledger for the batch's idempotency receipt (written in the same transaction as the events): when the ledger holds
it the commit landed and the receipt is `RequestAccepted` whatever the error said; a refusal is recorded only when the
ledger holds none. It writes no receipt when the result is unknown (the store was unavailable and the ledger holds no
receipt), when the future was dropped before the commit returned, or when the receipt itself could not be written (a
warning with the number of requests is logged). The server writes the receipt from a task of its own right after the
ledger commit, so the answer and the removal that follows a request wait for no record-store round trip; a short-lived
CLI command writes it before it returns. A process that stops between the commit and that write leaves the request
unproven (settle it with `recovery-resolve`). A deletion effect whose request the restored ledger does not hold is:

- **applied** only with a `RequestAccepted` for the same cause (a `RequestRejected` never overrides it);
- a **no-op** with only a `RequestRejected`: nothing is written, the text stays readable and `recovery-apply` exits 0;
- **unproven** with neither: `recovery-apply` exits 17 (`replay-failed`, the number of requests only) **before any write
  and before any removal**, `recovery-check --with-db` counts it in `pending` and `unproven`, and
  `--require-applied` exits 16. The restore is not opened.

The absence of the request event in a backup taken before the request is **not** evidence that it was not accepted, and an
event a replay wrote is not evidence of the original commit; a request the ledger holds (the backup was taken after it,
an earlier replay wrote it, another request already restricts the material, or the material is absent) is skipped as
before, with or without a receipt.

**Settling an unproven request: `recovery-resolve`.** Run it against the **live** database (the one that handled the
requests; the record from `IDEAPOT_RECOVERY_S3_*`). For each unproven request it reads the material's stream: when the
request event named by the effect is in the ledger the commit succeeded and `RequestAccepted` is recorded; when it is not
there, `RequestRejected` is recorded only with `--writers-stopped`, which is your statement that no commit is in flight
(stop the servers and the daemon first). A `RequestRejected` the live ledger contradicts (a wrong `--writers-stopped`, or
a refusal the hook wrote for a commit that landed late) is corrected on the next run: the ledger holds the request event,
so `RequestAccepted` is recorded, and an acceptance always wins over a refusal in a restore. Without the flag an unproven
request that is absent from the ledger stays unresolved and the command exits 16. Run it
before taking the backup whose record you will restore with, **also when `recovery-check --with-db` reports `unproven=0`**
(that count is taken against the live ledger, which holds a committed request whose receipt was lost, while an older
retained backup does not): `scripts/pilot-backup.sh backup` runs it first itself, acceptance only, and then refuses while
`recovery-check --with-db` reports `unproven` above 0, unless `--accept-unproven-deletions` is given for that one backup,
see Backups. Run it again whenever `recovery-check --with-db` reports `unproven` above 0; a record written before this change holds deletion effects without receipts and restores as unproven
until it is resolved. The `deletion_head` now reaches the newest segment holding a deletion effect **or a receipt**, so an
expected head taken from it admits only a record that kept the acceptance. The receipt kinds are new record tags (11 and
12): a build from before this change rejects a record that holds one as an unknown kind (exit 12), so do not roll the
binary back once a receipt was written; the record is extended in place because no real installation's record exists yet.

**When the gate passes.** The restored instance is safe to reopen only because the record of the store it used was
proven continuous up to a head not older than the backup's and everything in it is applied. That is an authoritative
cutoff when the store is the one the pilot wrote to (every restricting command was acknowledged there before it
committed, so nothing is missing after the backup's head) and the head it ended at is not older than the last head the
operator knows. A store that is a copy gives no guarantee beyond its own head.

**Loss of the record store.** If the store is unreachable or lost at restore time, the restore fails with the class
`missing`, `not-configured` or `store-unavailable` and the marker stays. If the store is back, redo the restore. If it is
lost for good, redo it in a fresh project with the fallback:

```bash
scripts/pilot-backup.sh restore <set> --image <image> --import-record [--accept-unproven-cutoff]   # the target record store must be configured and EMPTY
```

It first runs `recovery-import --from <set>/recovery-record/` (only into an empty store, only if the exported directory
verifies as one chain from genesis; otherwise exit 18), then the normal path. **What is lost is everything after the
backup:** the imported record and the head it is checked against both come from the backup itself, so nothing proves
what was restricted after the backup. Therefore **`--import-record` alone ends with the marker kept and exit 1** (`THE
RESTORE IS NOT ACCEPTED`): the database is restored and the record replayed up to the backup's head, but nothing may
reopen. Only the explicit `--accept-unproven-cutoff` (valid only together with `--import-record`) completes it: you
accept that restrictions made after the backup are **not recoverable**. The acceptance is written to
`<state>/restore-cutoff-accepted` (mode 0600, with the project, the backup head and a timestamp), `scripts/pilot-release.sh
status` shows it, and a later restore starts by forgetting it. After a refusal the record store is no longer empty: to
accept, redo in a fresh project with the database, the target bucket **and the record store** emptied. The restored
instance must then stay closed until the operator has re-applied the later restrictions from their own records
(withdrawals, `cli admin topic-member remove`, and so on). If a retry follows a failure after a successful import without
that flag, omit `--import-record` (the store is no longer empty).

**Residual risk.** The write-ahead order closes the window in which a committed restriction is missing from the record,
but a crash after the record write and before the commit leaves an **effect without a committed cause**. A later restore
replays it: it may apply a restriction that never happened (a member removed, a share stopped). That is the safe
direction (access is narrowed, never widened) and the owner can restore it by hand. What the record cannot do: it grants
nothing, carries no content, does not detect a store that was replaced wholesale by an older valid chain unless an
independent head is known, and does not cover restrictions that no command records (direct SQL on the database).

The earlier manual rule ("treat a restored instance as stale and re-apply withdrawals by hand") no longer applies to a
restore that ends with `restore complete` after a normal restore; it still applies after an accepted `--import-record`, to
the stretch after the backup.

## Deletion status (8.8)

A deletion request is **complete** only when the product can show every part of it, and it never stores that verdict:
`deletion-status` derives it again on each call from the stores and from what operators stated. The product removes and
reads back the stored texts (8.5) and the file bytes (8.6) itself. It cannot open a backup set or a provider's logs, so
backup and provider copies are tracked as **operator statements**.

```bash
cli deletion-status --topic <uuid> --request <request-event-id> [--expected-head <seq>:<hex64>]
cli deletion-copy register --topic <uuid> --request <id> --kind backup|provider --label <label> [--retain-until YYYY-MM-DD|unknown]
cli deletion-copy gone     --topic <uuid> --request <id> --kind backup|provider --label <label> --evidence retention-elapsed|operator-removed
cli deletion-copy attest   --topic <uuid> --request <id> --kind backup|provider
```

`<request-event-id>` is the event id of the request's `MaterialDeletionRequested` event (the cause the recovery record
names for it); the label of a copy is yours (1 to 80 characters of letters, digits and `. _ : -`; never a title, a body or a digest).

`deletion-status` prints one line. `ok complete=true ...` and exit 0 when nothing remains. Otherwise `incomplete ...
blockers=<code>,<code>` on stdout and **exit 19**. It sums, and each missing piece is one closed code:

| Code | Means |
|------|-------|
| `texts-not-removed` | A stored text of the request is still readable, or has no erasure record, or the store could not be read. |
| `blobs-not-removed` | A file key still reads, a version, delete marker, retention or legal hold is still listed under a file key in the S3 bucket, a key's version history cannot be read to the end, no blob store could be opened (`IDEAPOT_BLOB_BACKEND` and its settings), or the bucket's retention settings cannot be confirmed. The same holds when the blob store that was opened is not the one the ledger is bound to (the ledger has no binding, the store has no marker or another installation's: 8.30, `deletion-store check`), because an absence read there proves nothing; the line then says `blobs=present`, and the server's own removal and progress read (8.37) give the same `removing` with this code when its store is not the bound one. The same holds for an upload reserved for the material that no revision committed, and its key stays open until the upload's write has ended (the reservation has expired and is no longer reserved, and no put is outstanding). An unreadable key history is the same refusal as an unreadable bucket setting; there is no separate code or exit code (still 19). |
| `trace-incomplete:<n>` | `n` AI outputs have no recorded provenance: whether they rest on the original is unknown. |
| `record-not-durable` | No verified recovery record holds the request's own deletion effect together with its `RequestAccepted` (`record=unchecked` when no record is configured; `record=not-accepted` when the effect has no acceptance yet: run `recovery-resolve`; `record=not-in-record` when the record holds only another request's effect), or the ledger does not reflect it (`record=not-reflected`). With `record=durable:<n>`, `n` is the record segment that holds the request's `RequestAccepted` (before 8.29 it was the segment of the deletion intent; the acceptance is usually the next segment). |
| `copy-retained:<kind>:until\|elapsed\|unknown` | A registered copy is not confirmed gone: its known retention end is ahead, has passed, or is not known. |
| `inventory-unattested:<kind>` | Nobody stated that every copy of the kind is registered, or a copy was registered after the statement. |

The line carries ids, counts and these codes only: never a label, a text or a store message. The exception is a failure of
the recovery record's configuration or gate, which prints the recovery commands' own redacted `<class>: <detail>` as
`recovery-check` does. `register`, `gone` and `attest` all take `--topic` and read that the topic holds the request
before they write, so a mistyped request id never creates a row. Exit codes: 2 usage, 11 no such request or copy
(shared with the gate's `missing`; the class field says `no-such-request` or `no-such-copy` rather than `missing`),
15 a store could not be read or written, 19 incomplete, 20 a retention-elapsed statement refused, 21 an inventory statement
refused, 22 `deletion-store` refused (see Connecting the blob store); a configured recovery record that fails the gate keeps
the gate's codes (10, 12-14).

`deletion-status` can complete only where the recovery record store is configured and verifies. Without it the line
says `record=unchecked` and the request stays incomplete.

**What the operator does.**

1. Run `deletion-status` after the request. Once `texts-not-removed` and `blobs-not-removed` are gone (the removal pass
   of 8.5-8.7 ran), register every backup set and provider copy that may still hold the material with
   `deletion-copy register`. Give `--retain-until` as the **last day** of retention (UTC): the end is stored as the start
   of the next day. Without it the end is unknown.
2. When a copy is gone, state it. `--evidence retention-elapsed` is accepted only when the end is known and has passed
   (otherwise exit 20, nothing changes); `--evidence operator-removed` is your statement and the product does not check
   it. The first confirmation of a copy stays, and stating it again for a copy that is already gone changes nothing.
   A wrongly registered copy cannot be edited (the first registration wins): register the right one under a new label
   and close the wrong one with `--evidence operator-removed`, a statement the product does not check.
3. State that the list is complete with `deletion-copy attest --kind backup` and `--kind provider`, for each kind, **after
   the last registration**. It is refused (exit 21) while the request's texts or files are not confirmed removed by
   reading (a file counts only when it is read as absent from the blob store the ledger is bound to, 8.30): a backup made
   after the removal holds no body. A copy registered later makes the statement of its kind
   invalid; state it again. With no copy at all the statement is still required: the product cannot find copies itself, so
   an unattested list is never read as an empty one.
4. The last required step makes `deletion-status` exit 0.

**What is not tracked.** The product does not find backup sets or provider copies itself and does not check an operator's
statement. A file already exported or handed over is a copy outside the product: `deletion-status` counts the exports
whose recorded inputs come from the material (or whose concept or relation items cite it, or that carry a generated draft
whose lineage names it) as `outside_copies=<n>` and states nothing else. It does not recall the file, notify anyone or
change the delivery record, and it does not block the completion (D82). The copy the product itself stores is removed:
the stored bundle text of each such export and the stored body of every generated draft version (earlier versions
included) whose lineage names the material are listed for removal and must be read back as gone before the request is
complete; the export and draft events, digests and delivery statements stay in the ledger. Only exports the ledger records can be shown: a file a member copied by hand is unknown. Outside copies appear in the
`deletion-status` output for the requester or operator only. They are not put on the shared delivery records: those are
the same for every member, and showing them there would tell members who may not know that a deletion was requested.
The visibility rules are 8.9's (see "What the requester sees (8.9)" below). Texts quoted in
members' own records (claims, concepts, links) are not copies and are not counted. The external signed checkpoint
(`verify-ledger`, 8.10) is a separate check and does not feed this judgment.

### Connecting the blob store (8.30)

A file original counts as removed only when its key reads as absent, and "absent" means something only from the store the
installation really uses: a CLI pointed at an empty directory, a store left over from a test or another installation's
bucket would read every key as gone. The ledger is therefore **bound to one blob store**, and an absence read counts only
from that store.

- **The identity** is one opaque UUID. The ledger keeps it in one row (`blob_store_binding`, so it is in every database
  dump); the store keeps the same UUID in one object named `.ideapot-store-id` at its root (the blob directory, or the
  bucket root: no prefix), whose text is the hyphenated UUID and a line feed. An attachment key is a hyphenated UUID, so no
  attachment can name, list or delete the marker. No path, URL, bucket or prefix is the identity: moving a store keeps it,
  an empty replacement loses it.
- **What it gates** is the proof of absence only: a key that reads as missing, the bucket's retention check and a key's
  version-history check, in `deletion-status`, `deletion-copy attest`, the removal pass that `admin workbench` runs after a
  deletion request, `recovery-apply` and `recovery-check --with-db`. Each such read first reads the marker of **that** store
  and compares it with the ledger's id, every time. A missing, different or unreadable marker, or a ledger without a
  binding, makes the read unconfirmed (`blobs-not-removed`, `attest` exit 21, `recovery-check --require-applied` exit 16,
  `recovery-apply` exit 17). An object that is present is present in any store, and writes and deletes are unchanged.
- **The server and the daemon are gated too (8.37).** Both wrap the store they are configured with and read the ledger's
  binding **on every judgment**, so a binding made while they run counts from the next judgment without a restart. The
  server's removal pass (the first removal after a request, **Check again** and the progress read) reads a file as removed
  only from the bound store: from any other (an empty one, another installation's, an unbound ledger) the row stays
  `removing` with `blobs-not-removed`, never "Deletion confirmed". The daemon's cleanup of expired upload reservations
  deletes the object, then proves the key absent in the same store, and marks the reservation `Reclaimed` only when that
  proof holds; otherwise the reservation stays `Reclaiming`, the pass reports it failed (`--once` exits non-zero) and the
  next pass retries it. Reading, uploading and removing attachments elsewhere use the store as before, and requests that do
  not need a file confirmation (text removal, uploads, reads) work on an unbound installation.
- **Nothing registers a store by itself.** No status, statement, removal pass, check or restore writes a binding or a
  marker. Only `deletion-store bind` does.

```bash
cli deletion-store bind [--confirm-original-store]
cli deletion-store check
```

`bind` prints `deletion-store: ok bind store=<uuid>`; `check` prints `deletion-store: ok check state=bound` and exit 0 only for
the store the ledger is bound to (it is read-only). A refusal prints `deletion-store: FAIL <class>: <detail>` on stderr and
exits **22**, and writes nothing (the marker, the ledger and the objects are as they were). Both commands read the
environment of the application (`IDEAPOT_BLOB_BACKEND` and its settings, the database); a store that cannot be opened, or a
ledger or store that cannot be read or written, is exit 15 `unavailable`.

| Ledger | Store | `bind` |
|---|---|---|
| no binding | no marker, no objects | binds: the marker is written first (create-only) with a fresh id, then the ledger takes the same id |
| no binding | no marker, holds objects | `needs-confirmation` (22); with `--confirm-original-store` it binds |
| no binding | marked with another id | `foreign-marker` (22); with `--confirm-original-store` the ledger adopts that id and the marker is not touched |
| bound | marker equal | ok, nothing written (a second run is idempotent) |
| bound | marked with another id | `ledger-bound` (22), whatever the flag: a bound ledger never takes a different id |
| bound | no marker, no objects | `empty-store` (22), whatever the flag: an empty store is not the original of a bound ledger |
| bound | no marker, holds objects | `needs-confirmation` (22); with `--confirm-original-store` the store is marked with the ledger's id |

A marker that is not exactly a hyphenated UUID and a line feed counts as unreadable: `bind` ends with exit 15 and writes
nothing, and the product never replaces a marker: after you have checked that the object is only a damaged marker, remove it
by hand and bind again. A `bind` that was interrupted after it wrote the marker but before the ledger took the id leaves a
store with a marker and a ledger without a binding (`foreign-marker`): run `bind --confirm-original-store` again and the
ledger adopts the marker's id. `check` has the classes `unbound` (the ledger has no binding, or the store has no marker), `mismatch` (the store is
marked with another id) and `unreadable` (the marker or the store could not be read), all exit 22.

**A new installation.** After `cli migrate` and, on S3, `cli blob-bucket create`, with the same `IDEAPOT_BLOB_*` or
`IDEAPOT_S3_*` settings as the application:

```bash
scripts/pilot-release.sh compose run --rm --no-deps -T app /app/cli deletion-store bind
scripts/pilot-release.sh compose run --rm --no-deps -T app /app/cli deletion-store check
```

**An existing installation** has no binding and a store that already holds objects. Check that the settings the command
reads are the ones the application serves from (the endpoint and bucket of `.env`), because the product cannot tell: the
flag is your statement that this is the original store.

```bash
scripts/pilot-release.sh compose run --rm --no-deps -T app /app/cli deletion-store bind --confirm-original-store
scripts/pilot-release.sh compose run --rm --no-deps -T app /app/cli deletion-store check
```

Until this runs, no file original reads as removed (`deletion-status` says `blobs=present`, and so does the server's removal
and progress read: the row stays `removing` with `blobs-not-removed`) and `attest` is refused, and the daemon leaves every
expired upload reservation `Reclaiming` (reported failed each pass, so storage held by abandoned uploads is not released).
**Run this step before relying on file deletion or reservation cleanup** after upgrading to a release with 8.37; the running
server and daemon need no restart, they read the binding on their next judgment or pass. Take a new backup
afterwards: a backup carries the binding in the dump and the marker in the bucket copy, so only a backup taken after the
connection restores a bound installation.

**A restore that is refused for the binding.** A normal restore needs nothing: the dump brings the binding, the object copy
brings the marker (the restore requires an empty target bucket and copies the backup's objects into it). The replay reads a
file store only when the record holds a deletion, and then it refuses, exactly as it refuses any unconfirmed removal:
`recovery-apply` exits 17 (`replay-failed`), `recovery-check --with-db --require-applied` exits 16, the failing step's
message ends with the fixed hint that names `deletion-store`, **nothing is registered or written** (the ledger's binding and
the store are untouched), no service was started and the incomplete-restore marker stays: never reopen the instance. What it
means and what to do, in the restore project (its own database and `IDEAPOT_BLOB_*` or `IDEAPOT_S3_*` settings), where
`deletion-store check` is the read-only probe that names the reason:

| `check` says | Meaning | Operator action |
|---|---|---|
| `unbound`, and the restored ledger has no binding | The backup was taken before the installation was connected | Connect the live installation (above) and take a new backup. The restore script has no step that binds: an older set is proven only by hand in the isolated project (`deletion-store bind --confirm-original-store` against its restored database and bucket, which states that the bucket copy is the original store, then `recovery-apply --expected-head <the manifest's recovery_head>` and `recovery-check --with-db --require-applied`); the script's marker stays, so the instance is not reopened through the script. The backup and secrets rehearsal runs exactly this path on a real dump of the previous image, whose deletion request covers a stored file: there the refused replay has already erased the accepted request's text in the isolated database and deleted the file object from the bucket (an accepted deletion is replayed and the delete passes straight through to the store; only the absence confirmations need the binding), and what the refusal withholds is the confirmation that the file is gone, so the request stays unconfirmed, the instance stays closed and `promote` refuses until the by-hand replay confirms it |
| `unbound`, and the restored ledger is bound | The target store has no marker: the copy did not carry it (a tool that skips hidden files) or the target is not the backup's bucket | Copy the marker object from the set's `objects/` into the bucket root, or redo the restore into an empty bucket as the Restore section says. A store that holds the original objects but lost the marker can be re-marked with `deletion-store bind --confirm-original-store`, which writes the ledger's own id |
| `mismatch` | The target store is marked with another id: the settings point at another installation's store | Point `IDEAPOT_BLOB_*` or `IDEAPOT_S3_*` at the backup's own bucket. Never adopt another store: a bound ledger refuses it (`ledger-bound`) |
| `unreadable` | The marker is damaged (not a UUID and a line feed) or the store cannot be read | Restore the marker object from the set, or repair access to the store, then check again |
| `check` exits 15, or the hint says the blob store could not be opened | `IDEAPOT_BLOB_BACKEND` or its settings are wrong or incomplete | Correct the settings; the message names the variables to check, never a value |

After the cause is fixed, `recovery-apply` is repeatable and reaches the same final state; the restore script redoes the whole
restore from an empty database and bucket.

### Integration check (8.12)

`e2e/deletion-audit-flow.spec.ts` drives one **synthetic** deletion end to end, and the signed-checkpoint check on a scratch ledger,
in the compose stacks. It uses invented titles and bodies and a signing key of 32 random bytes that the spec writes to a
temporary directory (mode 0600), with a trust directory holding the public key only. **A run of it is not pilot evidence**, and it
is never described as one.

- **Deletion flow.** The request goes through the operator CLI (`admin workbench`) with a command id the spec chooses; the
  request's event id is `UUIDv5(CAUSE_NAMESPACE, "{principal}:{command_id}:{topic}:{material}")`, which the spec computes without
  reading any store. The CLI runs the removal once after it commits (8.19), so the spec reads its stderr line
  (`deletion-removal: stage=remaining reasons=inventory-unattested`, no `record-not-durable`) and the requester's row is read in the
  browser at each step: `Remaining` with only the inventory reason right after the request (the stored text is already removed;
  **Check again** repeats the same stage), the copy reason while a registered backup is retained, and "Deletion confirmed" only
  after the operator's `gone` and both `attest` statements. The spec first connects the stack's ledger to the stack's own store
  (`deletion-store bind --confirm-original-store`, idempotent, as an operator does for an existing installation) and checks it
  with `deletion-store check`. The operator's refusals need a request whose removal is really not confirmed, so the spec
  registers a small PDF original and requests its deletion through a CLI whose `IDEAPOT_BLOB_BACKEND=local` and an empty
  `IDEAPOT_BLOB_DIR` apply to that command only. The empty directory, an unconnected one that holds a file and no marker, and
  one marked with another UUID are then driven through `deletion-status`, both `attest` kinds and `deletion-store check`: none
  reads the key as removed (`blobs=present` and `blobs-not-removed`, `attest` exit 21, `check` exit 22 with `unbound` or
  `mismatch`) and the three directories are byte-identical afterwards. The operator's default environment (the stack's store)
  still reads the key present, `attest` before the removal is read is refused (exit 21) and changes nothing; the
  requester's **Check again** then removes the key through the server and the stack's store reads it removed.
  `gone --evidence retention-elapsed` before the end is refused (exit 20) and changes nothing.
  `recovery-check --with-db` and the idempotent `recovery-apply --expected-head` run on the live stack. The row never shows a copy's
  label, kind or date, and the experience floor passes at 1440×900 and 390×844 at each stage (in Korean at the copy-retained stage).
- **Checkpoint verification.** On a scratch ledger of the stack's own backend: the signed prefix passes, an append after the cutoff
  passes with the unattested range reported, an altered copy of the signed file and a copy signed by an untrusted key fail with
  `reason=signature` while the original still passes, a stored event changed in the scratch ledger fails with `reason=payload`
  and passes again once restored, and preparing an unchanged ledger twice gives the same bytes. Only scratch copies are changed;
  the stack's database is never modified. The spec attaches a `tamper-record` (case, exit code, output line with ids masked).
- **Recovery record variables.** The Playwright containers carry `IDEAPOT_E2E_RECOVERY_S3_*` (not the `IDEAPOT_RECOVERY_S3_*` names:
  those would make every CLI call of every spec record). The spec maps them for its own operator commands only. The pilot test stack's
  `app-e2e` holds the recovery record too; without it a deletion request is refused and "Deletion confirmed" can never appear.
- **Run it.** It is part of the whole suite: `e2e/compose-e2e.sh pg` and `e2e/compose-e2e.sh turso`. The pilot profile (PG, HTTPS)
  runs it alone with `scripts/verify-pilot.sh <worktree> <evidence> deletion-audit-flow.spec.ts` (the spec is in the `pilot-https`
  project). To run it alone in a compose stack, give the `playwright` (or `playwright-turso`) service a `command` override whose last
  step is `npx playwright test --project=existing deletion-audit-flow.spec.ts` (the service's own command runs `npm ci`, the helper
  checks and the readiness probe first). The `playwright` and `playwright-pilot` images carry
  `psql` (`postgresql-client`) for the scratch PostgreSQL ledger; the Turso scratch file is changed with `node:sqlite`.
  A run killed before its `finally` can leave a `ideapot_ck_<hex>` database on the PostgreSQL server: drop it with
  `DROP DATABASE "ideapot_ck_…" WITH (FORCE)`.
- **What it does not prove.** A real restore of the stack's database (the restore replay is proven by the 13.18/8.7 tests and the
  backup rehearsal), real backup or provider copies, a real operator's keys, or byte equality of the checkpoint across backends
  (one stack has one backend; the persistence conformance suites check that and run alongside).

### What the requester sees (8.9)

The person who requested a deletion, and the topic's administrator who may ask about it, see the same judgment on the
material's row in the evidence screen. The product derives it again on every read from the stores, so a reload shows the
same stage and nothing is stored.

| Stage | When | Says |
|-------|------|------|
| Removing | `texts-not-removed` or `blobs-not-removed` is open: the removal is under way or checking it failed | "Removing, not confirmed yet" |
| Removal confirmed, steps remain | The stored text and files read as removed, and any other code is open | "Removal confirmed, steps remain" |
| Deletion confirmed | No code is open | "Deletion confirmed" (the only stage that says it is done) |

The row lists the open reasons as closed sentences (the codes of the table above, without copy labels, counts, times or
store messages). It also says, only when true, that a file made from the material was already exported (it is not taken
back and does not hold the deletion open) and that a web, Git or Slack original is left as it is (only IdeaPot's copy is
deleted; the same is said before the request is confirmed). A person who may not ask gets what a missing material gets,
and nothing is read or written for them.

**Who removes, and when.** Nothing runs on a schedule. The server runs the removal (stored texts, then file bytes when a
blob store is configured) **once** right after it accepts a request; that run is best effort, never changes the
answer to the request, and a failure is shown on the next read. After that the requester's **Check again** button runs
the same removal and reads the judgment back (it is safe to repeat or to press from two tabs). A pending backup or
provider copy is the operator's: `Confirmed` appears only after the steps of "What the operator does" above, so a row
that stays at "Removal confirmed, steps remain" with `inventory-unattested` is waiting for `deletion-copy attest`, not
failing. The server reads the configured recovery record (`IDEAPOT_RECOVERY_S3_*`) again for each judgment; without it,
or when it does not verify, the row keeps `record-not-durable` and prints no cause. A deployment with no recovery record
configured (`IDEAPOT_RECOVERY_S3_*` unset) can therefore never reach "Deletion confirmed": its rows stay at "Removal
confirmed, steps remain" with `record-not-durable`, whatever the operator states. The automatic removal after a request
is bounded (20 seconds, the same limit as the operator CLI's, `REMOVAL_PASS_LIMIT`) and reads no judgment; when it fails or
times out the server logs one line, `deletion removal after request: timeout|not-found|unavailable`, with the class only. A
process whose server binary did not set up the deletion runtime answers the status read and the check as unavailable and skips
the automatic removal.

**The operator CLI removes once too (8.19).** After `ideapot-cli admin workbench` has committed a `RequestMaterialDeletion` and
printed its unchanged JSON result on stdout, it runs the same removal once as the same principal (the requester or a persisted
administrator; for anyone else the commit is already refused and nothing runs) and prints one line on **stderr**:

```
deletion-removal: stage=<removing|remaining|confirmed|unreadable> reasons=<codes>
```

`reasons` is `none` or the closed codes of the judgment, comma-joined in this order: `texts-not-removed`, `blobs-not-removed`,
`trace-incomplete`, `record-not-durable`, `copy-retained`, `inventory-unattested`. `stage=unreadable` (no `reasons`) means the
removal or the judgment failed, timed out or could not be read: no stage is guessed and the removal is not reported as done.
The command exits 0 whenever the request was committed, whatever the removal did, and the request stands; run
`deletion-status` to read where it stands. The line carries closed codes only (no id, title, label or store message), and
nothing else about the command's output changes. There is no flag or setting to skip or schedule the removal and no retry
loop: repeat the same command (same command id) or press **Check again** to run it again; the removal is idempotent. The CLI
opens the blob store in its deleting role with its own `IDEAPOT_BLOB_*` settings: file keys that stay in a store those settings
point away from remain, the line says `removing` with `blobs-not-removed`, and the server's **Check again** removes them. The
recovery record is the one `IDEAPOT_RECOVERY_S3_*` names; unset, or set so that it cannot be opened, the removal still runs and
the line carries `record-not-durable`, as the server's does.

**What other members read of an AI output made from the material.** Once a deletion is requested, the text of an AI answer
or summary made from the original is withheld from every reader. Only a reader who may ask about that deletion (a topic
member who can see the original and is its registrant, or a persisted workspace administrator, judged from the stored
policy on each read) is told the reason "Made from an original whose deletion was requested". The registrant is told only
while the original is visible to them, as with the deletion progress row. Everyone else (a recipient of
a received share, a member who holds an Only-me copy) reads the reason of an output whose source is gone ("Source
withdrawn") and no sentence that names a deletion, so the withheld output does not tell them a deletion was requested. A
store that holds no administrator policy names no administrator, so only the registrant is told. A member who asks why a
withheld output says "Source withdrawn" is told that the output's text is withheld and that the product does not tell them
more; the reason is not shown to them on purpose.

## Secrets

Secrets live in `.env` (git-ignored) and, for TLS, in the certificate directory. None is committed or printed by the
scripts. "Old value rejected" says how the operator observes that the previous value no longer works. "Rehearsal" says
whether `scripts/verify-pilot-backup.sh` covers it (synthetic values) or only the pilot host (13.17).

| Secret | Read where | How it is rotated | Effect | Old value rejected, observed by | Rehearsal |
|---|---|---|---|---|---|
| PostgreSQL password (`POSTGRES_PASSWORD`) | `app` and `daemon` (`PGPASSWORD`); the postgres service reads it **only when the data directory is first initialised**, afterwards the role's stored password counts | `scripts/pilot-secrets.sh rotate-db-password --recreate` (`ALTER ROLE` over stdin, then the `.env` line is replaced atomically with mode 0600, then app and daemon are recreated; `--save-old-to <file>` keeps the old value for the check) | A few seconds without app and daemon; sessions and data are unaffected | `scripts/pilot-secrets.sh verify-old-password <file>`: a fresh connection from a separate one-off container (`-h postgres`; the official image trusts 127.0.0.1 inside its own container, so a check from there proves nothing) must fail with `password authentication failed` | Yes, on the synthetic role |
| `CURSOR_KEY` | `app`, `daemon` (encrypts ledger positions) | **Not rotated in the pilot without a migration decision.** Rotation would invalidate the cursors held by clients and by SSE streams **and the cursors persisted in idempotency receipts**; a restore needs the same key | n/a | n/a | No |
| OpenAI key (`OPENAI_API_KEY`) | `app`, `daemon` | New key at the provider, edit `.env`, `scripts/pilot-release.sh compose up -d --no-deps --force-recreate app daemon`, then revoke the old key at the provider | Model calls in flight fail once | The provider answers 401 to a request made with the old key | Pilot host only (13.17); no real key exists in the rehearsal |
| S3 key id and secret (`IDEAPOT_S3_ACCESS_KEY_ID`, `IDEAPOT_S3_SECRET_ACCESS_KEY`) | `app`, `daemon`; the backup and restore scripts (passed to the rclone container by name) | Create the new bucket-scoped key at the S3 service, edit `.env`, recreate app and daemon, then delete the old key | Attachment reads and writes fail until the recreate finishes | A signed request with the old pair answers 403 (for example `node scripts/pilot-ops-client.mjs s3-count` with the old values) | Pilot host only (13.17) |
| Recovery record key id and secret (`IDEAPOT_RECOVERY_S3_ACCESS_KEY_ID`, `IDEAPOT_RECOVERY_S3_SECRET_ACCESS_KEY`) | `app` and `daemon` (every restricting command writes to the record before it commits); the CLI containers of `promote`, `recovery-init`, `backup` and `restore` read it from the same Compose environment | Create the new key scoped to the recovery bucket only (create, get and list; no delete or overwrite if the service can express it), edit `.env`, recreate app and daemon (`scripts/pilot-release.sh compose up -d --no-deps --force-recreate app daemon`), then delete the old key | Restricting commands (withdrawals, removals, revocations) fail with a retryable error until the recreate finishes; reads and other writes are unaffected | A signed request with the old pair answers 403 (for example `node scripts/pilot-ops-client.mjs s3-count` with the old values against the recovery bucket); `scripts/pilot-release.sh recovery-init` is not a probe (it refuses an existing record), use `scripts/pilot-backup.sh backup` or `promote`, whose `recovery-check` must pass with the new key | Pilot host only (13.17) |
| TLS key and certificate | `proxy`, read from `IDEAPOT_PILOT_CERT_DIR` at start | Replace `fullchain.pem` and `privkey.pem`, restart the proxy ([pilot-https.md](pilot-https.md)) | Open connections reset | A changed served fingerprint (`openssl s_client`) shows only that **this proxy** now serves the new certificate. Rejection of the old key needs the issuing CA's revocation, or removing the old certificate from the participants' trust; the rehearsal does not demonstrate either | Pilot host only (13.17) |
| Session tokens (cookie `ip_session`; the database stores only digests) | `app` | `scripts/pilot-secrets.sh revoke-sessions --all` or `--account <handle>` (prints the count); a restore revokes all | The people concerned log in again | The old token is answered 401 by `/api/events` | Yes: a revoked session and a restore |
| Account passwords | `app` (login) | `cli admin account reset --handle <h> --password-env <VAR>`. **The reset does not revoke existing sessions: run `revoke-sessions --account <h>` too.** | The person logs in with the new password | The old password gets the invalid-credentials login page | Not the reset itself (the session part is covered); pilot host (13.17) |
| Connector secrets | None exist in the pilot (no connector is configured); where used, files in `IDEAPOT_CONNECTOR_SECRETS_DIR` are re-read at each fetch ([connector-credentials.md](connector-credentials.md)) | Replace the file | Next fetch uses it | n/a | No |
| Data-processing approval keys | Not secrets: authorization state in PostgreSQL, restored with the dump | Withdrawn with `cli admin data-processing revoke` | Processing for that topic stops | n/a | No |

`rotate-db-password` holds the release lock for the whole command and refuses when the env file has no `POSTGRES_PASSWORD=`
line, when `POSTGRES_PASSWORD` is exported in the shell (which would override the file), or when the password read from the
file does not authenticate over TCP from a separate container (before anything changes; `.env` values must be plain
`KEY=value` lines: no inline comments, no `${...}` interpolation). The new env file is staged next to the old one with
every write checked before the database is touched; `--save-old-to` creates its file exclusively (mode 0600) and refuses an
existing path, a symbolic link, the env file itself and any path inside the checkout. If `ALTER ROLE` ends ambiguously
(connection lost, no SQL error) the staged file with the new password is **kept** and its path printed: run
`scripts/pilot-secrets.sh check-password <file>` with the old and with the new password (exit 0 accepted, 1 refused) to see
which one the server accepts, then move the staged file over the env file or delete it. Staged material is deleted only
after a confirmed SQL refusal or full success. Without `--recreate` the running app and daemon keep their open
connections but cannot open new ones until they are recreated, and the script says so. The old-password file is the
operator's to delete.

## Backup and secrets rehearsal

`scripts/verify-pilot-backup.sh <worktree> <evidence-dir> [--pull]` (production runtime image, synthetic data, four own
Compose projects, e2e RustFS as the S3 endpoint, run-scoped image tags removed at exit, nothing pruned) shows, in order:
the record is initialised, a member is admitted and a text material carrying a run-unique marker is registered; a backup is refused while the writers run and refused (naming the
class) while the record cannot be read; a backup and its `verify` (the manifest carries the record's head, the exported
record sits in the set), a tampered copy and a copy with a tampered or missing record file failing `verify`, and `prune`
removing only a planted older copy; then, after more data was added, **the material's deletion was requested through the
CLI (the removal pass leaves no stored body that holds the marker) and the member was removed through the CLI (which
moves the record's head)**, the **disaster simulation** in a new project with a fresh database volume, an empty bucket and
the full record in its store (the ledger was bound to the installation's own, still empty blob store with
`deletion-store bind` before the first upload, as the new-installation path of "Connecting the blob store" says, so the
backup carries the binding and the marker): the restore replays the removal (events equal the backup-time count plus what was applied;
the member is gone) and the accepted deletion (the replay reports at least one deletion and one erasure, and no stored body of the
restored database holds the marker), brings back the first attachment with its digest, not the later one, with every session revoked and
nothing serving, and a second restore into that project is refused. Against that project the gate is then exercised:
a second `recovery-apply` applies nothing and `recovery-check --with-db --require-applied` reports `pending=0 unproven=0`; an unconfigured (10), a missing (11), an unreachable (15), a stale and a forked
(14), a corrupted (a bit flipped in a stored segment object, 12) and a truncated (last object deleted, found against the
head seen before the loss, 14) record each refuse with that exit code and leave the ledger unchanged; and
`--require-applied` without `--with-db` is refused (16). A restore with the old image (fewer migrations) is refused naming
`migrations_applied_max`; after an explicit `promote` the pre-backup session cookie is refused (401), a fresh login works
and the removed member is still removed; a further restore with `--import-record` into an empty store is refused (marker
kept, `promote` refuses) and, redone in a fresh state with `--accept-unproven-cutoff`, replays nothing, records the
acceptance (shown by `status`) and says that the post-backup removal is not covered (the imported record does not hold the
deletion request either, so the marker is still stored there: the residual the warning names); then **the previous image**:
the revision just before the blob-store binding migration (the parent of the commit that added the migration file whose
name contains `blob_store_binding`, so a later migration does not shift it; it has `recovery-resolve`, which the backup
procedure needs) is built as a further tagged image and promoted in a fourth project with its own material and marker
and a second material made from an uploaded file (a text-only erasure needs no blob-absence proof, so the binding is
refused only for a request that covers a stored file), backed up, both materials' deletions are requested, its full record
exported and the project removed (the older images are built from throwaway worktrees whose `/src/target` BuildKit cache
mounts get their own cache id, because the default id is shared by every build on the Docker host and cargo would reuse
another revision's newer artifacts for the checkout's own build); a restore in
project 3 then takes that older-format dump with the current image: the restored database is migrated by the target image
before the replay, the replay then refuses because the older ledger has no blob-store binding (exit 17, the
`deletion-store` hint, the incomplete-restore marker kept, `promote` refusing, nothing serving; the text material's stored
body is already erased in the isolated database and the file's key is already absent from the bucket, because the accepted
request's text erasure and the deletion of the file object are applied, and only the confirmation that the file is gone
is withheld: the request stays unconfirmed), and the
by-hand proof of an older set (see "Connecting the blob store") then succeeds in that isolated
project: `deletion-store check` exits 22 (`unbound`), `bind --confirm-original-store` binds, `recovery-apply` now only
confirms and reports at least one deletion (its erased count may be 0, since text and file were already erased),
`recovery-check --with-db --require-applied` reports `pending=0 unproven=0`, no
stored body holds the marker and the file's key is still absent from the bucket, with the marker file still in place; finally the PostgreSQL password is rotated (the old one is refused
from a separate container, the stack works with the new one) and a revoked session token is refused; a hand-placed
incomplete-restore marker makes promote and rollback refuse; and a final audit of the whole evidence directory finds no
database password, no other password of the run-owned environment file (the generated ones included), no session
token and no marker text. The access check is on the membership projection the access rules read, not a
browser session: the rehearsal drives the CLI and the database, not the web UI. The corrupt, stale and truncated cases
use a bit flip and a deletion made with the rehearsal's own S3 client on its own bucket; the interrupted-write cases
(a crash between the record write and the commit) are covered by the application's service tests, not by this script.

## Stream checkpoints

**What it is.** Once a day the operator publishes a signed list of every stream the ledger holds at one commit boundary:
the stream id, its version and the hash at the end of its chain, read from the last stored row. The list lives outside the
pilot host, in a separate private Git repository, so a change made to the database and its history together can be
noticed later. It exports no standalone title, body, body digest, payload, metadata, actor or content reference, and it
computes no new content hash. **Residual limit:** the chain-end hash it publishes commits to the canonical event
payloads, and some events encode body text or content hashes. Someone who already knows an event's other fields and the
previous hash in its chain could test a candidate body against a published tail. The checkpoint therefore hides the
text from reading, not from a guess that can be checked; the repository stays private for that reason too.

**What verification proves, and what it does not.** `verify` proves that a key the operator trusts signed exactly this
ledger id, this UTC day, this position and this list of stream tails, and that the file was not altered since. It does
not prove that the operator was honest, that the database still matches (that is `verify-ledger`, below, which reads
these files and the database), that this is
the latest publication, or that any deletion finished. A key the file names is never trusted by itself: only the
operator's trust directory decides.

**Who holds what.** Database access, the signing key and Git write access are three separate things and none stands in
for another.

| Thing | Where | Never |
|---|---|---|
| Private seed (32 random bytes, mode 0600 regular file) | An offline signing machine; an encrypted offline copy for backup | On the pilot host, in the app, the daemon, CI, `.env`, this repository, a chat or a shell argument |
| Trust directory (`<key_id>.pub` raw public keys, optional `<key_id>.window`) | The verifier's and the operator's machines, installed over a channel other than the Git repository; the key id (SHA-256 of the public key) is confirmed by a second channel | Fetched from the store or taken from a checkpoint file |
| Git deploy key for the checkpoint repository (write, no admin) | The operator's publishing machine | Next to the signing key, on the pilot host, in the product repository or a URL in the store config |
| Database access for `prepare` | The pilot host, read-only role | The signing machine |

**Commands.** `ideapot-cli checkpoint <command>`; each prints one `checkpoint <command>: ok ...` line (`prune` adds detail
lines) or one `checkpoint <command>: FAIL <class>: <fixed text>` line on stderr. Nothing from a file, a remote, a key or a
path is echoed.

| Command | Does | Needs |
|---|---|---|
| `prepare --ledger-id UUID --day YYYY-MM-DD [--cutoff N] --out FILE` | Exports the unsigned list from an existing, migrated ledger (never migrates or creates a Turso file; `IDEAPOT_BACKEND` is `postgres` or `turso`). `--cutoff` must be `0` or a commit boundary; the default is the latest. A refused cutoff writes no file | The database only |
| `sign --input FILE --key-file PATH --out FILE` | Adds `key_id` and `signature` | The offline key; a link or a file readable by group or others is refused |
| `public-key --key-file PATH --out FILE` | Writes the raw 32-byte public key and prints `key_id=` | The offline key |
| `verify --input FILE --ledger-id UUID --trust-dir DIR` | Verifies and prints `format day cutoff streams key_id` | Neither database nor network |
| `verify-ledger --input FILE --ledger-id UUID --trust-dir DIR [--previous FILE]` | Authenticates the file (and the previous file) exactly as `verify` does, then compares one read-only snapshot of the ledger with it and prints the signed and observed positions. Never writes, migrates or creates a database (`IDEAPOT_BACKEND` is `postgres` or `turso`, as for `prepare`) | The files, then the database read-only |
| `publish --input FILE --ledger-id UUID --trust-dir DIR --store-config FILE --record-dir DIR` | Checks locally, creates the slot only when the file's day is today (UTC), fetches the slot back into a fresh scratch directory, verifies that copy, and only then writes the publication record. A future day is refused (exit 1); a past day is only reconciled when its slot already holds this exact file (a missed day is never created late) | The store; no database; a provisioned `--record-dir` |
| `prune --ledger-id UUID --store-config FILE --record-dir DIR [--as-of UTC] [--apply]` | Dry run by default; with `--apply` removes expired slots using the host clock. `--as-of` places the clock for a dry run only and is refused with `--apply` (exit 2) | The store; a provisioned `--record-dir` |

Outputs are create-only: a file that exists with other bytes is never overwritten (exit 4); the same bytes succeed again.

Exit codes: **0** done; **1** invalid input, signature or trust failure (also a future or missed day, and a record root
that is not provisioned); **2** usage; **3** `unverified`: the store could not be reached or the copy could not be
confirmed, nothing was recorded (run the same file again); **4** `conflict`: the store holds different bytes for the
slot, or a record exists and the store, answering successfully, no longer has its slot, or a record or expiry
observation is damaged or disagrees with the file: an incident, not a retry.

A publication record is trusted only as a whole: its ledger, a real calendar day, the reference derived from ledger and
day, a canonical key id, the cutoff and key of the checkpoint it describes, a commit id, and a verification time that is
not before the slot's day must all agree, or `publish` and `prune` stop with exit 4 and remove nothing. The operator's
`--record-dir` must already exist (it is provisioned, not created implicitly); only the per-ledger directory beneath it
is created, and its directory entry is synced before the record is reported. A record that already exists is reported as
it is stored; a later run never replaces its verification time.

**The store.** One slot per ledger and UTC day: a single parentless commit holding only `checkpoint.json`, on the tag
`refs/tags/checkpoint-v1/<ledger-uuid>/<UTC-day>`. Never the default branch (its history would keep every file reachable
after expiry). The store config is a few `key=value` lines: `kind=git`, `ledger_id=<uuid>` and `remote=<remote>`, where
the remote is `ssh://[user@]host/path`, scp-like `user@host:path`, or (rehearsals) `file:///path` or an absolute local
path; HTTP(S), any `<helper>::<address>` form, option-looking and whitespace values, tokens in URLs and unknown keys are
refused. `kind=directory` with `path=` is for rehearsals and tests: its root must already exist, and a missing root is an
unreachable store, never evidence that a slot is absent. Every `git` the tool runs ignores the operator's repository
selecting environment (`GIT_DIR`, `GIT_WORK_TREE`, `GIT_INDEX_FILE`, `GIT_COMMON_DIR`, object-directory, namespace and
similar), has hooks off, allows only the `ssh` and `file` transports and reads no system configuration. Its global Git
configuration is empty unless `IDEAPOT_CHECKPOINT_GIT_CONFIG` names a file (use it for a `core.sshCommand` that selects
the deploy key); `GIT_SSH` and `GIT_SSH_COMMAND` pass through. Set the repository's rules so that tags under
`checkpoint-v1/` cannot be changed or deleted by the publishing role; only the expiry role may delete them.

**Daily procedure (UTC).** `scripts/pilot-checkpoint.sh` holds the steps; settings are `IDEAPOT_CHECKPOINT_*` variables
(see its header), no secret among them.

1. On the pilot host a timer runs `scripts/pilot-checkpoint.sh prepare` shortly after 00:00 UTC. A failure, or a file
   waiting for a signature, notifies the operator (`IDEAPOT_CHECKPOINT_NOTIFY`).
2. The operator carries the unsigned file to the signing machine, checks the ledger id, today's date and that the cutoff is
   not lower than the previous day's, then signs it. Only the signed file travels back.
3. On the publishing machine: `scripts/pilot-checkpoint.sh publish <signed-file>`. Success prints `published <ref>
   remote_oid=... verified_at_utc=...` and exits 0; that and the record file are the only evidence of publication.
4. `scripts/pilot-checkpoint.sh status` (daily, and as an alert) lists days without a record.

Example systemd units for the pilot host (the user, paths and the `IDEAPOT_CHECKPOINT_CLI` that reaches a read-only
database role are the operator's; the unit file carries no secret):

```ini
# /etc/systemd/system/ideapot-checkpoint-prepare.service
[Service]
Type=oneshot
EnvironmentFile=/etc/ideapot/checkpoint.env
ExecStart=/opt/ideapot/scripts/pilot-checkpoint.sh prepare
# /etc/systemd/system/ideapot-checkpoint-prepare.timer
[Timer]
OnCalendar=*-*-* 00:10:00 UTC
Persistent=true
[Install]
WantedBy=timers.target
```

The same with cron; cron does not export what a sourced file sets, so export it explicitly:
`10 0 * * * set -a; . /etc/ideapot/checkpoint.env; set +a; /opt/ideapot/scripts/pilot-checkpoint.sh prepare`, with the
host's time zone set to UTC.

**A new day, no change.** The same rows are signed again under the new day: a day's slot is not skipped because nothing
changed.

**A missed day.** There is no catch-up: the offline step was skipped or failed, so that day stays unpublished, `publish`
will not create a slot for a past day, and the operator records it as an incident with the cause. Never sign a past
date, never use an online or spare key to cover it. Publish the next day normally. If `prepare` ran but the publish was
interrupted (exit 3, a lost answer, a record that could not be written), run `publish` again with the same signed file
the same day: it reads the store back, and if the exact file is there it records the verification. On a later day the
same command only reconciles: if the slot already holds the exact file it records the verification at the real, later
time; if it holds nothing, the day stays missed (exit 1). A different file for a taken slot is exit 4.

**Key set-up and rotation (operator-initiated).**

1. Generate the seed on the signing machine from the operating system's random source, in a directory only the
   operator can enter, with the umask set before the file exists, an exclusive create that refuses to overwrite a key,
   and nothing secret on a command line or in shell history:
   `( umask 077; set -C; head -c 32 /dev/urandom > /path/private-dir/key )` (a prepared `0700` directory; `set -C`
   makes the redirect fail if the file exists). Keep an encrypted offline copy, derive the public key with
   `public-key`, and confirm the printed `key_id` over a second channel. `sign` and `public-key` read the key through one
   checked descriptor and refuse a link, a non-regular file or any group or other permission.
2. Install it in every trust directory as `<key_id>.pub`, and give it a window in `<key_id>.window`
   (`from=YYYY-MM-DD`, optional `to=YYYY-MM-DD`; the day of the file decides). A window file must be named after an
   installed key's fingerprint and a range that ends before it starts is refused (`verify` exits 1).
3. To rotate: install the new public key first and set the old key's `to=` to its last signing day and the new key's
   `from=` to the next day (overlapping windows are allowed during a hand-over). From then on only the new key signs;
   retire the old private seed from signing but keep it only as long as the operator's custody policy says.
4. Never remove an old `<key_id>.pub` or its `.window` before the **last** published file signed by it has expired:
   `prune` prints `key <key_id> keep-until <UTC>` for exactly this. A removed key makes its retained files fail with
   `signing key is not trusted`.
5. A leaked private key is not a rotation: stop publishing, record the affected period as an incident, and do not
   claim earlier trust was restored.

**Retention and expiry.** A slot is kept 365 × 24 hours from its record's `verified_at_utc` (the first confirmed
publication; a late confirmation counts from its real time). Each day the operator runs
`scripts/pilot-checkpoint.sh expire` (dry run, lists what is due), reads it, then `... expire --apply`. Apply removes a
slot only after the whole record validates and a fresh read shows the store still holds exactly the commit the record
names, holding a checkpoint the record describes; it deletes only that tag (the delete is conditional on the commit; the
directory rehearsal store moves the file to a private tombstone name and checks its identity before unlinking), writes
`<day>.expired.json` beside the record after the read-back shows it gone, and never deletes a record, a public key or any
other ref. Its report separates `removed` (done by this run), `absent` (the store no longer had it; the observation is
written now) and `already` (an earlier run's valid observation, skipped). A damaged record or observation, a
store/record mismatch (exit 4) or an unreachable store (exit 3) removes nothing for that slot. `--apply` always uses the
host clock (keep it in UTC and synchronised); `--as-of` is accepted only for a dry-run rehearsal.

**What expiry does not do.** Deleting the tag does not erase the commit from the hosting service's unreachable objects,
caches, forks or earlier clones, and the retention is not a physical-erasure promise. A checkpoint exports no body or
body digest, but see the residual limit under "What it is": a published tail can confirm a guessed body for someone who
knows the other event fields, and that cannot be taken back by expiry.

**Operator record (separate from `pilot-records.md`).** Keep one dated entry per event in the operator's own log: the
first real publication (date, `remote_oid`, `verify` result), key creation and custody (where the offline copy is, who can
reach it; never the key), each rotation (old and new key id, window days), each missed or failed day with cause, each
exit 3 or 4 with what was done, each expiry apply (count, date) and the repository rules in force. The record sheet of
13.17 is not changed by this.

**Comparing the database with a checkpoint (`verify-ledger`).** `verify` says who signed a list; `verify-ledger` asks
whether today's ledger still contains the history that list commits to.

1. *Fetch the file independently.* Take the signed file from the external slot
   (`refs/tags/checkpoint-v1/<ledger-uuid>/<UTC-day>`) on a machine other than the pilot host, or from the operator's own
   retained copy. Never use a file copied from the host being checked. Pin the ledger id and the trust directory from the
   operator's record; neither comes from the database or the file.
2. *Fetch the previous day's file the same way* and pass it as `--previous`. A valid signature does not show a file is
   the latest one; `--previous` is the only rollback check the command has, and it covers only the two files you give it.
   Without it nothing detects a database restored to an older state together with an older checkpoint.
3. *Run it with read-only access*, with the backend selected as for `prepare`:
   `IDEAPOT_BACKEND=postgres DATABASE_URL=... ideapot-cli checkpoint verify-ledger --input F --ledger-id U --trust-dir D [--previous P]`
   or `IDEAPOT_BACKEND=turso IDEAPOT_TURSO_DB_PATH=/path/to/ledger.db ideapot-cli checkpoint verify-ledger ...`.
   The database is opened only after every supplied file has been authenticated. Use a read-only role on PostgreSQL;
   the command takes one read-only `REPEATABLE READ` snapshot and reads it in fixed-size pages, so memory does not grow
   with the number of events and a writer committing meanwhile is seen entirely or not at all.

Success is one stdout line, exit 0, nothing on stderr:

```text
checkpoint verify-ledger: ok signed_through=C observed_through=H unattested_after=C unattested_through=H previous=checked|not_supplied
```

`C` is the signed global cutoff and `H` the highest global position in the snapshot (0 for an empty ledger).
`unattested_after=C unattested_through=H` name the range `(C, H]`: positions strictly after `C` through `H` in every
stream. It is a range of positions, not a count (positions may have gaps), and `C=H` means it is empty. Rows in it get
local integrity checks (payload, links, hashes) and no signature credit: they are the rows observed after the signed
cutoff `C` by global position, whenever they were written and whatever was signed or published when.
Streams created after the cutoff are wholly inside it. `previous=checked` means the second file was authenticated on the
same terms and is on an earlier UTC day with a cutoff not above this one (an equal cutoff is allowed); `not_supplied`
means no rollback comparison was made.

Failure is one stderr line, nothing on stdout:

```text
checkpoint verify-ledger: FAIL invalid: reason=R [stream=UUID version=N]      (exit 1)
checkpoint verify-ledger: FAIL usage: reason=usage                            (exit 2)
```

| `reason` | Meaning | Location |
|---|---|---|
| `signature` | Signature does not verify, key not trusted, or key not active on the file's day | none |
| `input` | File or trust directory unusable, or the file belongs to another ledger | none |
| `regression` | The previous file is not on an earlier day, or its cutoff is higher | none |
| `ledger` | The database could not be opened or read, or a row could not be located | none |
| `boundary` | The signed cutoff is not a commit boundary of this ledger and no earlier mismatch explains it | none |
| `missing` | A signed stream is absent, shorter than signed, or a version is skipped | first missing version (1 for an absent stream) |
| `unexpected` | A row at or before the cutoff that the file does not account for, including a whole stream | its version |
| `payload` | A stored event no longer re-derives its stored canonical payload | its version |
| `chain` | A repeated version, a broken link to the preceding row, or a stored hash that does not recompute | its version |
| `tail` | Every row is locally consistent, but the chain end at the signed version differs from the signed one | the signed version |

Only the stream id and version appear: no event content, hash, path, SQL or database error text. Signature, input and
regression failures give no location because nothing about the database was read yet, and a mismatch is reported only
for the first stream in raw UUID-byte order (signed prefix before any unsigned suffix). Exit codes 3 and 4 belong to
publication and are not used. Treat any exit 1 from a file that verified before as an incident: keep the independent
originals, investigate on a copy of the database, and do not sign a new checkpoint from the suspect database to make it
pass.

**What a pass proves, and what it does not.** A pass shows that every stream's rows up to `C` are locally consistent and
end at exactly the chain-end hashes a trusted key signed for that ledger and day, with no stream added or removed inside
the signed range. It does not prove: that the file is the newest publication (a newer one may exist, and a missing newer
file is invisible); anything about `(C, H]` beyond local consistency, so a consistent rewrite or removal made entirely
after the last signature is undetectable; the original authenticity of data written before checkpoints existed; or that
any deletion finished (physical erasure, blob versions, restore durability and completion are later tickets and are
not asserted here). A rewritten prefix is located only at its signed tail: a signature over one hash per stream cannot say
which historical event was edited, so `tail` (or an earlier `payload`/`chain`) names the first observable
disagreement, not the edited event. A database and an older checkpoint replaced together pass unless `--previous`
supplies a later cutoff. This is also not a restore gate.

**Rehearsal of `verify-ledger`.** Run it on a synthetic ledger of each backend (a signed prefix, then an append, then a
changed event, then a forged signature) before relying on it; the CLI's process tests do exactly this on a file-backed
Turso ledger, and an `#[ignore]` PostgreSQL run of the same cases is started with
`cargo test -p ideapot-cli --test checkpoint verify_ledger_ -- --ignored`. That run creates and drops throwaway
databases, so it needs rehearsal credentials: Docker (it starts its own server) or a `DATABASE_URL` for a separate test
server whose role may connect to `postgres` and has `CREATEDB`. Never point it at the pilot server, and never give
those credentials to the verifier: the operator's `verify-ledger` run uses a separate read-only role. Synthetic runs are
not pilot evidence; the first run against the real ledger and the real external file is the operator's step and is
recorded in the operator log.

**Failure classes and alerts.** Alert on: `prepare` failure or no signature by the end of the UTC day; `status` listing a
day; exit 3 left unresolved; any exit 4; a record or slot disappearing early; a trust directory that changed without a
recorded reason. Exit 1 on `verify` of a published file is an incident too (the file, the trust directory or the key
changed).

**Rehearsal.** The CLI's process tests drive prepare, sign, verify, publish, rotation and expiry against a real ledger
file, a directory store and a temporary bare Git remote. They are not a pilot publication; the first one on the real
repository, with the real key and rules, is the operator's step below.

## What the operator does (8.2)

- Create the separate private repository, its deploy key and the rules above; record them.
- Create the signing seed offline, back it up offline, install and confirm the public key and its window in every trust
  directory, and record where the custody is.
- Install the daily timer, notification and `status` alert; make the first real publication, run `verify` on the file
  fetched from the repository on another machine, and record the date, `remote_oid` and result.
- Rehearse once on the real repository: a rejected publish (exit 3, then the same file again), one rotation with
  windows, and an expiry dry run.

## What the operator does (8.10)

- Fetch the signed file and the previous day's file from the external repository on a machine other than the pilot host,
  pin the ledger id and the trust directory, and run `verify-ledger` with a read-only database role; record the date, the
  printed line and the exit code.
- Run it again after the next day's publication with `--previous`, and record that `previous=checked` was printed.
- Rehearse the failure path on a copy of the ledger, never on the live database: a changed event, a removed stream and a
  forged signature, and record the reasons printed. Do not sign a new checkpoint from a database that failed.
- Decide who runs it and how often (for example after each publication and before any restore is trusted), and alert on
  any exit 1.

## What the operator does (13.16)

An agent may run and observe the machine steps below instead of the operator; the user supplies the inputs first and signs
the record once ([pilot-envelope-run.md](pilot-envelope-run.md), Who runs it). The user still decides the budget values,
the thresholds, the alert owner and the channel.

- Measure a sample of the pilot's documents, decide the OQ-5 values (dated decision), put them in
  `config/pilot/input-budget.json` and change its `basis`.
- Set the S3 variables for the recorded endpoint and bucket; confirm no versioning and no object lock.
- Do one promotion with a migration and one rollback on the pilot host following this document, and record them.
- Choose the alert owner and notification channel, confirm or change the proposed thresholds, run Prometheus with the
  `ideapot` scrape job and the rule file, and record one alert that actually fired.

## What the operator does (13.17)

An agent may run and observe the machine steps below instead of the operator; the user supplies the storage access, the
test accounts and the new credentials first and signs the record once ([pilot-records.md](pilot-records.md), Who runs it).
The user still decides the retention and the `CURSOR_KEY` decision. For the workstation pilot, the commands are in
[pilot-host-records-playbook.md](pilot-host-records-playbook.md).

- Choose the protected backup destination (outside the checkout and the RustFS volume, ideally another disk or host),
  install the weekly scheduled backup (keep 12) and make a pre-promotion backup (keep 5) part of every promotion; run one
  `backup`, `verify` and `prune` dry run on the pilot host and record them.
- Back the secrets up separately from the dumps (`.env`, the TLS files, and in particular `CURSOR_KEY`) and record where.
- Restore one real backup into a fresh isolated project on the pilot host following Restore, confirm counts and an
  attachment, confirm every session is revoked, and record the date, the backup's `recovery_head` and the head the replay
  ended at. Do not reopen it to participants unless `restore` ended with `restore complete` (the gate passed: record
  proven, replayed, nothing pending) **and** the record store it used is the one the pilot wrote to (see Recovery record).
- Initialise the recovery record once (`recovery-init`), create its bucket and key (separate from the attachment bucket
  and key, no delete permission if the S3 service offers it), and record where the independent head and the retention
  decision are kept. Check the retention rule (Recovery record) against the real backup schedule.
- Rotate, with the pilot's real values and observing the old value's rejection: the PostgreSQL password, the S3 key, the
  recovery record key, the OpenAI key and the TLS key and certificate; revoke the sessions of one account. Record each
  with its date.
- Record the decision that `CURSOR_KEY` is not rotated in the pilot (or the migration plan that would allow it).

Every item above is recorded in [pilot-records.md](pilot-records.md), the operator's record sheet and the canary
procedure for the restore check. It is part of the operating documentation. The committed sheet is an unfilled template;
the item is done when `scripts/check-pilot-records.sh` passes on the filled sheet (`--template` and `--self-test` run in
`cargo xtask verify`).
