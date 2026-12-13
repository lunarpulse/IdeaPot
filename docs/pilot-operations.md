# Pilot operations

How the pilot is configured, deployed, rolled back and watched. The HTTPS profile itself (certificates, device
trust, the proxy) is in [pilot-https.md](pilot-https.md). Everything here was rehearsed on synthetic data by
`scripts/verify-pilot-ops.sh`; the drills on the pilot host with real values are the operator's (ticket 13.16, see
the last section).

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
| `IDEAPOT_QUESTION_LIMIT` | Questions per topic. Default 10: the demo value, kept (OQ-4) until the 14.10 evidence replaces it. |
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

Both are copies of the committed defaults at the time of 13.11; JSON has no comments, so the notes are here.

- `config/pilot/input-budget.json` is version 5 with `"basis": "fixture"`: the limits are the fixture values, not
  measured on the pilot's documents. Ticket 13.16 measures a sample, replaces the values and records the date-stamped
  OQ-5 decision; the `basis` then changes with them.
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
7. Write `current` and `diagnostic`.

`/health` is liveness only: it says the process answers, not that PostgreSQL or S3 work.

Other Compose commands after a promotion (for example reloading the proxy after a certificate renewal) go through
`scripts/pilot-release.sh compose <docker compose args>`, which runs `docker compose -f docker-compose.yml -f
docker-compose.pilot.yml <args>` with the current release's image id and configuration snapshot:

```bash
scripts/pilot-release.sh compose exec proxy caddy reload --force --config /etc/caddy/Caddyfile
```

## Roll back

```bash
scripts/pilot-release.sh rollback <tag>
```

The command has two phases, and the split is deliberate:

1. **Input validation, with the running stack undisturbed.** The tag has a record (with an image id and a configuration
   snapshot), a current release is recorded and differs from the target, the target's recorded image id still exists
   locally, its snapshot exists, and a diagnostic image is recorded and exists. Any failure is a refusal that stops
   nothing.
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
backup (ticket 13.3).

`scripts/pilot-release.sh status` prints the record and `docker compose ps`.

## Observability

- Set `OTEL_EXPORTER_OTLP_ENDPOINT` (OTLP/HTTP) to export traces and logs; empty means export off.
- `GET /metrics` serves the Prometheus text. The request counter is
  `http_server_requests_total{http_request_method, http_response_status_code}` and the duration histogram
  `http_server_request_duration_seconds`; `/health` and `/metrics` requests are not counted. `/metrics` bypasses the
  session layer in the app, so the proxy answers 404 for `/metrics` (`config/pilot/Caddyfile`): scrape `app:8080` from inside the
  Compose network.
- Prometheus must scrape the app directly inside the Compose network, with the job named `ideapot` (the alert rules
  select it):

  ```yaml
  scrape_configs:
    - job_name: ideapot
      metrics_path: /metrics
      static_configs:
        - targets: ["app:8080"]
  ```
- Span redaction: before spans leave the process, the attributes `authorization`, `cookie`, `url.query` and
  `url.full` are removed from every span. Span events and span links are filtered the same way. Limits: log records and resource attributes are not
  touched, so do not put those values there.
- `/health` is liveness only (see Promote).

## Alert criterion

`config/pilot/alerts.rules.yml` has three rules; `scripts/check-pilot-alerts.sh` runs `promtool check rules` and the
unit tests `config/pilot/alerts.tests.yml` (series that fire, healthy ones, a low-traffic one with 100% 5xx
that does not, and a missing target) with the pinned `promtool` image (`--pull never`; `--pull` allows the first pull).

| Alert | Fires when | Severity |
|---|---|---|
| `IdeaPotHttp5xxRatioHigh` | more than 5% of the requests of the last 10 minutes were 5xx, with at least 20 requests in that window, for 10 minutes | page |
| `IdeaPotInstanceNotScraped` | `up{job="ideapot"} == 0` for 5 minutes | page |
| `IdeaPotTargetMissing` | `absent(up{job="ideapot"})` for 5 minutes: no such target at all (the pilot has exactly one) | page |

The thresholds (5%, 10 minutes, 20 requests, 5 minutes) are **proposals** until 13.16 confirms them. The scrape job
must be named `ideapot`. Who is notified, and through which channel, is the operator's decision, recorded in 13.16;
nothing here sends a notification.

## Rehearsal

`scripts/verify-pilot-ops.sh <worktree> <evidence-dir>` builds the production runtime image (tagged
`ideapot-pilot:rehearsal-<runid>-a|b|old`; these tags are removed at exit, nothing else is pruned), then on synthetic
data: promotes it with the e2e RustFS as the S3 endpoint and checks `/health` over HTTPS with a test CA; shows the
lowered PDF limit refusing an upload (bucket unchanged) and an upload within it stored under the exact blob key the API
returned; promotes a second tag and rolls back to the first; and checks that rolling back to an image with fewer
migrations, rolling back when the ledger holds a higher event schema version, and promoting over that same ledger are
all refused with everything stopped. The run directory comes from `mktemp -d` and the Compose project name is derived from
it; the run removes only its own project, directory and tags.

## What the operator does (13.16)

- Measure a sample of the pilot's documents, decide the OQ-5 values (dated decision), put them in
  `config/pilot/input-budget.json` and change its `basis`.
- Set the S3 variables for the recorded endpoint and bucket; confirm no versioning and no object lock.
- Do one promotion with a migration and one rollback on the pilot host following this document, and record them.
- Choose the alert owner and notification channel, confirm or change the proposed thresholds, run Prometheus with the
  `ideapot` scrape job and the rule file, and record one alert that actually fired.
