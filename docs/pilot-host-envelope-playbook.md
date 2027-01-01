# Pilot on the workstation: ticket 13.16 playbook for a host agent

Runs the form of [pilot-envelope-run.md](pilot-envelope-run.md) on the workstation pilot that
[pilot-host-playbook.md](pilot-host-playbook.md) set up. Read that playbook's **Rules for the host agent** first: they apply
here unchanged.

| Part | What | Needs from the user first |
|---|---|---|
| A | Update the pilot to release `13.16` (its data stays), add the monitoring container, make one alert fire | for A4 only: the alert thresholds, owner and notification channel (section 5 of the form) |
| B | Measure the material sample | a directory with the sample |
| C | Deploy with a migration, roll back | the OQ-5 values decided from Part B, and consent to delete the pilot's data |

Run them in this order. Part C comes last because the run must end on a release that carries the decided input budget.

## What changes on the host

| # | Change | Part | Undone by |
|---|---|---|---|
| 1 | `~/ideapot-pilot/app/` is updated to the committed code; `.env` gets one new secret; `pilot.sh` gets one more Compose file | A | Undo of the first playbook |
| 2 | Pulled image `grafana/otel-lgtm:0.38.0` (about 3.7 GB), container `lgtm`, volume `ideapot-pilot_lgtm-data` | A | same |
| 3 | TCP ports 13000 (Grafana) and 19090 (Prometheus, no login) on `127.0.0.1` only | A | same |
| 4 | The app sends traces, logs and metrics to `lgtm` inside the Compose network. They stay on this computer | A | remove the file from `pilot.sh`, then `promote` |
| 5 | Image `ideapot-pilot:13.16` (A), images `13.16-a` and `13.16-b` (C). `13.15` stays for a rollback | A, C | `docker image rm` |
| 6 | **The pilot's database, both object stores and the release record are deleted** (test account and synthetic topics) | C | cannot be undone |

No `sudo`, no package and no change to the system is needed.

## Part A: update, monitoring and one alert

A1 to A3 keep the pilot's data. Release `13.16` is the current code, compiled only from its own sources; `13.15` was built on a
cache shared with other sources, so what it contains is not proven.

### A1: get the image and the code

```bash
set -euo pipefail
P=$HOME/ideapot-pilot REPO=${REPO:-$HOME/Projects/Tools/MagicPot/IdeaPot}
for f in docker-compose.pilot-monitoring.yml config/pilot/prometheus.yaml; do
  git -C "$REPO" cat-file -e "HEAD:$f" 2>/dev/null || { echo "STOP: $f is not committed in $REPO"; exit 1; }
done
DEV=$(docker ps -q --filter volume=MagicPot_micro-service-home)
docker exec -u lunarpulse "$DEV" docker save ideapot-pilot:13.16 | docker load
docker image inspect ideapot-pilot:13.16 --format '{{.Id}}'
docker run --rm --entrypoint /app/cli ideapot-pilot:13.16 db-state --embedded
git -C "$REPO" archive HEAD | tar -x -C "$P/app"
git -C "$REPO" rev-parse HEAD
"$P/pilot.sh" status | tail -8
```

Required: the image id `sha256:60caa9aeda5bd461eb752791f32778f702a5ba0c81828791c937e16076ff4308` (built on 2026-12-29 from the
sources of commit `7e709206` with the corrected `Dockerfile`), `"migrations_embedded_max":24`, a commit id (record it), and
the pilot's services as before. `.env` is not part of the archive and stays.

### A2: start the monitoring container and release 13.16

```bash
set -euo pipefail
P=$HOME/ideapot-pilot
grep -q '^IDEAPOT_PILOT_GRAFANA_PASSWORD=' "$P/app/.env" ||
  echo "IDEAPOT_PILOT_GRAFANA_PASSWORD=$(openssl rand -hex 16)" >> "$P/app/.env"
grep -q 'pilot-monitoring' "$P/pilot.sh" ||
  sed -i 's#IDEAPOT_PILOT_EXTRA_COMPOSE_FILES="$P/host.yml"#IDEAPOT_PILOT_EXTRA_COMPOSE_FILES="$P/host.yml $P/app/docker-compose.pilot-monitoring.yml"#' "$P/pilot.sh"
grep -c 'pilot-monitoring' "$P/pilot.sh"
"$P/pilot.sh" compose start s3-attach s3-recovery
"$P/pilot.sh" compose up -d --wait lgtm
"$P/pilot.sh" promote 13.16
```

Required: `1`, `lgtm` healthy (the first start downloads the image and takes a few minutes), `live state (migrations 24, …) is
within what 13.16 supports`, and `promote 13.16: done`. The site is away for about a minute. If `promote` fails, report the
output; `~/ideapot-pilot/pilot.sh promote 13.15` brings the earlier release back (both embed migrations up to 24 and event
schema 1, so the guard accepts it).

### A3: checks

```bash
set -uo pipefail
q() { curl -sS -m 10 http://127.0.0.1:19090/api/v1/query --data-urlencode "query=$1"; echo; }
sleep 45
q 'up{job="ideapot"}'
curl -sS -m 10 http://127.0.0.1:19090/api/v1/rules | grep -o '"name":"IdeaPot[A-Za-z0-9]*"'
q 'count(target_info{service_name="ideapot-server"})'
curl -sS -m 10 -o /dev/null -w 'grafana without login %{http_code}\n' http://127.0.0.1:13000/api/org
ss -Hltn 'sport = :13000 or sport = :19090 or sport = :4318 or sport = :3000'
```

Required: `up` has the value `"1"`; five rule names (`IdeaPotHttp5xxRatioHigh`, `IdeaPotInstanceNotScraped`,
`IdeaPotTargetMissing`, `IdeaPotProxyNoHealthyUpstream`, `IdeaPotProxyHealthUnknown`); the `target_info` count is `"1"` or more (the app's OTLP export arrives); `401`; 13000 and 19090
listen on `127.0.0.1` only. A listener on 3000 or 4318 that was there before is not the pilot's.

The user then opens `https://pilot.ideapot.internal/`, logs in as `pilot_test` as before, and sees the earlier topic.

The user may look at Grafana at `http://127.0.0.1:13000/`, user `admin`, with the password on the
`IDEAPOT_PILOT_GRAFANA_PASSWORD` line of `~/ideapot-pilot/app/.env`. Do not print it.

### A4: make one alert fire

The user confirms the thresholds, the owner and the channel first. The app, the participants and the data are not touched:
only the address Prometheus scrapes is changed, for about 6 minutes.

```bash
set -euo pipefail
P=$HOME/ideapot-pilot
# Active alerts only (the Alerts page). The query `ALERTS{…}` still returns the last sample for 5 minutes after a restart.
q() { curl -sS -m 10 http://127.0.0.1:19090/api/v1/alerts; echo; }
# Change the target in place (the container sees the same file) and reload Prometheus. A restart instead would leave the
# old target's samples in the rules for 5 more minutes.
target() {
  local f="$P/app/config/pilot/prometheus.yaml"
  sed "s/\"app:808[01]\"/\"app:$1\"/" "$f" > "$f.tmp"; cat "$f.tmp" > "$f"; rm "$f.tmp"
  "$P/pilot.sh" compose exec -T lgtm sh -c \
    'for p in /proc/[0-9]*; do [ "$(cat $p/comm 2>/dev/null)" = prometheus ] && kill -HUP ${p#/proc/}; done; true' </dev/null
}
"$P/pilot.sh" compose restart lgtm   # mount the current file
"$P/pilot.sh" compose up -d --wait lgtm
trap 'target 8080' EXIT
target 8081
for i in $(seq 1 24); do
  sleep 30
  if q 2>/dev/null | grep -q '"alertname":"IdeaPotInstanceNotScraped".*"state":"firing"'; then echo "firing $(date -u +%FT%TZ)"; break; fi
done
q
trap - EXIT
target 8080
for i in $(seq 1 24); do
  sleep 5
  if q 2>/dev/null | grep -q '"alerts":\[\]'; then echo "cleared $(date -u +%FT%TZ)"; break; fi
done
q
grep -c '"app:8080"' "$P/app/config/pilot/prometheus.yaml"
```

Required: `firing <time>` (after 5 to 7 minutes) and the alert, then, after the restore, `cleared <time>` (within 2
minutes), `"alerts":[]` and `1`. Both times go into section 5 of the record. Nothing in
the pilot sends a notification: record the channel the user chose, or `none: <reason>`.

## Part B: measure the sample

The user names a directory with a few dozen of the real materials. Do not list it, open its files or copy them.

```bash
set -euo pipefail
"$HOME/ideapot-pilot/app/scripts/measure-pilot-sample.sh" "<sample directory>"
```

Required: a banner line and `key: value` lines with numbers only. Put them into section 1a of the record. Then stop: the
user decides the values (section 1b), and the devcontainer agent applies them, commits and prepares the release image for
Part C.

## Part C: deploy with a migration, roll back

Release **A** is `13.16-a`, built from commit `ee2a0948`: it embeds migrations up to 23. Release **B** is `13.16-b`, built
from commit `a9c4e898`, which carries the decided budget: up to 24. The pilot's database is already at 24, so it has to be
empty to start at A. The budget is not inside an image: `promote` snapshots it from `~/ideapot-pilot/app/config`, which C1
updates.

**Ask the user for consent before C2: it deletes the pilot's data.**

### C1: get the images and the code

```bash
set -euo pipefail
P=$HOME/ideapot-pilot REPO=${REPO:-$HOME/Projects/Tools/MagicPot/IdeaPot}
DEV=$(docker ps -q --filter volume=MagicPot_micro-service-home)
git -C "$REPO" archive HEAD | tar -x -C "$P/app"
for t in 13.16-a 13.16-b; do docker exec -u lunarpulse "$DEV" docker save "ideapot-pilot:$t" | docker load; done
for t in 13.16-a 13.16-b; do docker image inspect "ideapot-pilot:$t" --format '{{.Id}}'; done
for t in 13.16-a 13.16-b; do docker run --rm --entrypoint /app/cli "ideapot-pilot:$t" db-state --embedded; done
grep '"basis"' "$P/app/config/pilot/input-budget.json"
git -C "$REPO" rev-parse HEAD
```

Required: `sha256:bd67c0b4adbdeb5e22ca4b4c2259ad6b227616a581e672ff4a02b4c8ca865a15` then
`sha256:5031af24deaf6a6934f6a927612636587530ca1e046e93fd5c6668e0a8ebc3e0`; `"migrations_embedded_max":23` then
`"migrations_embedded_max":24`; `"basis": "owner-judgement-2026-12-31"`; a commit id (record it). If an image is missing from the devcontainer,
ask the devcontainer agent to build it. **Build an old commit with the current `Dockerfile`** (`docker build -f <current
checkout>/Dockerfile …`): the one in commits up to `7e709206` can reuse artifacts compiled from other sources.

### C2: empty the pilot, then release A

```bash
set -euo pipefail
P=$HOME/ideapot-pilot
"$P/pilot.sh" compose down
docker volume rm ideapot-pilot_pgdata ideapot-pilot_s3-attach-data ideapot-pilot_s3-recovery-data
rm -rf "$P/state/releases.json" "$P/state/config"
cd "$P/app"
for v in $(grep -ohE '\$\{[A-Z_][A-Z_0-9]*' docker-compose.yml docker-compose.pilot.yml | cut -c3- | sort -u); do
  [ "$v" = HOME ] || unset "$v"
done
export COMPOSE_PROJECT_NAME=ideapot-pilot IDEAPOT_PILOT_IMAGE=ideapot-pilot:13.16-a IDEAPOT_PILOT_CONFIG_DIR="$P/app/config"
dc() { docker compose -f docker-compose.yml -f docker-compose.pilot.yml -f "$P/host.yml" -f docker-compose.pilot-monitoring.yml "$@"; }
dc up -d --wait s3-attach s3-recovery lgtm
dc run --rm --no-deps -T app /app/cli blob-bucket create </dev/null
dc run --rm --no-deps -T app sh -c 'IDEAPOT_S3_ENDPOINT=$IDEAPOT_RECOVERY_S3_ENDPOINT \
  IDEAPOT_S3_BUCKET=$IDEAPOT_RECOVERY_S3_BUCKET IDEAPOT_S3_ACCESS_KEY_ID=$IDEAPOT_RECOVERY_S3_ACCESS_KEY_ID \
  IDEAPOT_S3_SECRET_ACCESS_KEY=$IDEAPOT_RECOVERY_S3_SECRET_ACCESS_KEY IDEAPOT_S3_ALLOW_HTTP=true /app/cli blob-bucket create' </dev/null
"$P/pilot.sh" recovery-init 13.16-a
"$P/pilot.sh" promote 13.16-a
export PILOT_PASSWORD=$(openssl rand -hex 16)
"$P/pilot.sh" compose exec -T -e PILOT_PASSWORD app /app/cli admin account create --handle pilot_test --password-env PILOT_PASSWORD </dev/null
( umask 077; printf 'pilot_test %s\n' "$PILOT_PASSWORD" > "$P/test-account" )
```

Required: both buckets `ready`, `embeds migrations up to 23`, `fresh database`, `promote 13.16-a: done`.

### C3: deploy B (section 3 of the form)

```bash
set -euo pipefail
P=$HOME/ideapot-pilot
"$P/pilot.sh" promote 13.16-b
"$P/pilot.sh" status | tail -8
config=$(grep -A8 '"13.16-b": *{' "$P/state/releases.json" | grep -o '"config_dir": *"[^"]*"' | cut -d'"' -f4)
cmp "$config/pilot/input-budget.json" "$P/app/config/pilot/input-budget.json" && echo "budget snapshot equals the committed file"
```

Required: `embeds migrations up to 24`, `live state (migrations 23, …) is within what 13.16-b supports`, `promote 13.16-b: done`,
services healthy, `budget snapshot equals the committed file`. No pre-promotion backup exists yet (13.17): record that.

The user then logs in as `pilot_test` (a new password, in `~/ideapot-pilot/test-account`), creates a synthetic topic, and
registers two synthetic files made like this in **Evidence and claims** > **Register material**, choosing the
**Audience** each time (the form does not submit without it).

```bash
set -euo pipefail
cd "$HOME/ideapot-pilot"
limit=$(awk '/"pdf"/ {p=1} p && /"max_bytes"/ {gsub(/[^0-9]/, ""); print; exit}' app/config/pilot/input-budget.json)
mk() { { printf '%%PDF-1.4\n'; head -c $(($2 - 9)) /dev/zero | tr '\0' ' '; } > "$1"; wc -c "$1"; }
mk over.pdf $((limit + 1))
mk within.pdf "$limit"
```

Required: `10485761 over.pdf` and `10485760 within.pdf`. Registering `over.pdf` answers **Not committed: The PDF exceeds the
input size limit. Your inputs are retained.**; `within.pdf` is registered. Its **Extraction unconfirmed** is expected: the
file holds no text.

### C4: roll back (section 4 of the form)

```bash
set -uo pipefail
P=$HOME/ideapot-pilot
"$P/pilot.sh" rollback 13.16-a; echo "exit $?"
"$P/pilot.sh" promote 13.16-b
"$P/pilot.sh" promote 13.16
"$P/pilot.sh" rollback 13.16-b; echo "exit $?"
"$P/pilot.sh" status | tail -8
config=$(grep -A8 '"13.16-b": *{' "$P/state/releases.json" | grep -o '"config_dir": *"[^"]*"' | cut -d'"' -f4)
cmp "$config/pilot/input-budget.json" "$P/app/config/pilot/input-budget.json" && echo "budget snapshot equals the committed file"
curl -sS -m 5 --cacert "$P/certs/ca.pem" -o /dev/null -w 'https %{http_code}\n' https://pilot.ideapot.internal/
```

Required, in order: `rollback to 13.16-a REFUSED:` naming `migrations_applied_max`, then `exit 1` (the guard observation);
`promote 13.16-b: done` and `promote 13.16: done`; `rollback 13.16-b: done` with `exit 0` (an accepted rollback); `13.16-b` is
`current`; `budget snapshot equals the committed file`; `https 303`. Delete `over.pdf` and `within.pdf`.

## Part D: the proxy alert on the running pilot

Ticket 13.33. Needs the user's consent: the participants' site is away for a few seconds in D1 and answers 503 for up to
5 minutes in D2. Part A is done. The release does not change: the proxy and Prometheus read their files from the copy in
`~/ideapot-pilot/app`.

### D1: apply the change

```bash
set -euo pipefail
P=$HOME/ideapot-pilot REPO=${REPO:-$HOME/Projects/Tools/MagicPot/IdeaPot}
git -C "$REPO" show HEAD:config/pilot/Caddyfile | grep -q '^:2020 {' ||
  { echo "STOP: the proxy's metrics listener is not committed in $REPO"; exit 1; }
git -C "$REPO" archive HEAD | tar -x -C "$P/app"
git -C "$REPO" rev-parse HEAD
"$P/pilot.sh" compose up -d --wait --force-recreate --no-deps proxy lgtm
sleep 45
q() { curl -sS -m 10 http://127.0.0.1:19090/api/v1/query --data-urlencode "query=$1"; echo; }
q 'caddy_reverse_proxy_upstreams_healthy{job="ideapot-proxy"}'
curl -sS -m 10 http://127.0.0.1:19090/api/v1/rules | grep -o '"name":"IdeaPot[A-Za-z0-9]*"'
curl -sS -m 5 --cacert "$P/certs/ca.pem" -o /dev/null -w 'https %{http_code}\n' https://pilot.ideapot.internal/
curl -sS -m 5 --cacert "$P/certs/ca.pem" -o /dev/null -w 'metrics through the site %{http_code}\n' https://pilot.ideapot.internal/metrics
echo "published on the host:"; ss -Hltn 'sport = :2020 or sport = :2019'
"$P/pilot.sh" status | tail -8
```

Required: a commit id (record it); the query returns the value `"1"`; the five rule names; `https 303`; `metrics through the
site 404`; nothing listed under `published on the host:`; the same release as before.

### D2: make the alert fire, then clear it

```bash
set -euo pipefail
P=$HOME/ideapot-pilot
q() { curl -sS -m 10 http://127.0.0.1:19090/api/v1/alerts; echo; }
trap '"$P/pilot.sh" compose unpause app' EXIT
"$P/pilot.sh" compose pause app
echo "paused $(date -u +%FT%TZ)"
# Bounded by the clock (query time included): the app is paused for 300 s at most.
SECONDS=0
while (( SECONDS < 300 )); do
  sleep 5
  if q 2>/dev/null | grep -q '"alertname":"IdeaPotProxyNoHealthyUpstream".*"state":"firing"'; then echo "firing $(date -u +%FT%TZ)"; break; fi
done
"$P/pilot.sh" compose unpause app
trap - EXIT
echo "resumed $(date -u +%FT%TZ)"
q
# Cleared: the API answered successfully and lists no IdeaPotProxy alert (other alerts do not matter here).
SECONDS=0
while (( SECONDS < 600 )); do
  sleep 5
  out=$(q 2>/dev/null) || continue
  if grep -q '"status":"success"' <<<"$out" && ! grep -q 'IdeaPotProxy' <<<"$out"; then echo "cleared $(date -u +%FT%TZ)"; break; fi
done
q
```

Required: `firing <time>` within 300 seconds of `paused`, and `cleared <time>` after `resumed` (within 10 minutes; the API answered and lists no `IdeaPotProxy` alert). If `firing`
does not print, the app is unpaused anyway; report the output. Write the date, the release, the commit id of D1, the times
`paused`, `firing`, `resumed` and `cleared` and the result into `~/ideapot-pilot/13.33-record.md`, and copy it to the
handoff folder. The ticket's plan is filled from that file.

## The record

Copy the form's record blocks (sections 1 to 5) into `~/ideapot-pilot/13.16-record.md` and fill them only with what was
observed. `run-by` is `agent`. Add the commit ids of A1 and C1 and anything that differed from this playbook. Section 1b is
the decision table in [pilot-operations.md](pilot-operations.md) (The two pilot files): one block per row, decided by the
user on 2026-12-31. Leave `user-signed` to the user. Then copy the file to `~/Projects/Tools/MagicPot/ideapot-handoff/13.16-record.md`.

Parts that were not run stay `<operator>`: a partly filled record does not close the ticket.

## If it does not work

| What you see | Cause | Do |
|---|---|---|
| `STOP: … is not committed` | The monitoring files are not in the host repository's `HEAD` | Ask the devcontainer agent to commit them |
| `Set IDEAPOT_PILOT_GRAFANA_PASSWORD` | The line is missing from `.env` | A2 |
| Port 13000 or 19090 in use | Another program holds it | Stop and report |
| `up{job="ideapot"}` is `0` without A4 | The app is down, or the target was left at `8081` | `pilot.sh status`; check the last line of A4 |
| `promote` refuses with `store-unavailable` | The object stores are stopped | `pilot.sh compose start s3-attach s3-recovery` |
| `REFUSED: the recovery record does not check out` after C2 | The old release record was not removed | Stop and report |
