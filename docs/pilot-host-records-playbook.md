# Pilot on the workstation: ticket 13.17 playbook for a host agent

Runs the sheet of [pilot-records.md](pilot-records.md) (backup, restore with the canary, secret rotation) on the workstation
pilot that [pilot-host-playbook.md](pilot-host-playbook.md) and [pilot-host-envelope-playbook.md](pilot-host-envelope-playbook.md)
set up. Read the **Rules for the host agent** of the first one: they apply here unchanged. Every `bash` block below is run
from a file, not on stdin.

| Part | What | The pilot is away | Needs from the user |
|---|---|---|---|
| A | Wrappers, blob store binding, accounts, the canary topic | no | the decisions below; browser steps |
| B | First backup, then two restrictions after it | about 2 minutes | browser steps |
| C | Restore into an isolated project, check it, remove it | no | browser checks with three accounts |
| D | Rotate the database password, both S3 keys, the OpenAI key and the certificate; revoke one account's sessions | about 1 minute each | a new OpenAI key; consent for a new certificate |
| E | Weekly backup, secrets backup, independent head, the record | about 2 minutes | a passphrase; the signature |

## The user decides first

Ask for all of them before Part A. Do not choose for the user.

1. **Backup destination**: a directory on **another disk** than the pilot's (an external disk, a NAS mount). A set holds
   the pilot's whole database and every attachment in the clear, and nothing in the run requires an encrypted disk. For
   this workstation the user decided on 2027-01-01: `/mnt/store/ideapot-pilot-backup`, **not encrypted**. Whoever can read
   that disk can read the pilot's data; the user accepts that risk. The decision is recorded in
   `epic-pilot-readiness.md` (Decision of 2027-01-01) and again in the notes of E4.
2. **Weekly time** of the scheduled backup. The pilot is away for about 2 minutes.
3. **Place of the secrets backup**: somewhere else than the backup destination. It is encrypted with a passphrase only the
   user knows.
4. **Place of the independent head** (one line of text, not secret), for example the user's password manager.
5. **Retention**: 12 scheduled and 5 pre-promotion sets are the approved values, and the recovery record is kept as long as
   any set exists. The user confirms.
6. **`CURSOR_KEY`**: `not rotated in the pilot` is the documented choice. The user confirms.
7. **Accounts**: `pilot_test` is the owner; `pilot_test2` is **A** (removed), `pilot_test3` is **B** (share stopped).

## What changes on the host

| # | Change | Part | Undone by |
|---|---|---|---|
| 1 | In `~/ideapot-pilot/`: `backup.sh`, `secrets.sh`, `restore.sh`, `s3.sh`, `weekly-backup.sh`, `restore/`; three more variables in `bin/node` | A, E | delete the files |
| 2 | Two accounts and one synthetic topic in the pilot | A | they stay |
| 3 | Backup sets in the destination the user chose; image `rclone/rclone` | B, E | the user deletes them |
| 4 | Network `ideapot-pilot-recovery`; for an hour or so a second Compose project `ideapot-restore` with its own volumes, on `127.0.0.1:8443` | C | end of Part C |
| 5 | New values in `.env` and a new certificate in `certs/`; the old ones stop working | D | not undone |
| 6 | A systemd **user** timer `ideapot-backup.timer` | E | `systemctl --user disable --now ideapot-backup.timer` |

No package is needed. `/mnt/store` belongs to root, so the user creates the destination once, before A1, in their own
terminal. Nothing is formatted:

```bash
findmnt /mnt/store && sudo install -d -m 700 -o "$(id -un)" -g "$(id -gn)" /mnt/store/ideapot-pilot-backup
ls -ld /mnt/store/ideapot-pilot-backup; grep -n '/mnt/store' /etc/fstab
```

Required: the mount, a `drwx------` directory of the user, and a line of `/etc/fstab`. Without that line the disk may be
missing after a reboot, and the weekly run then refuses to start: tell the user. No other step needs `sudo`.

## Part A: prepare

### A1: preflight and wrappers

```bash
set -euo pipefail
P=$HOME/ideapot-pilot REPO=${REPO:-$HOME/Projects/Tools/MagicPot/IdeaPot}
BACKUP_ROOT=${BACKUP_ROOT:?set it to the directory the user chose}
for f in docs/pilot-host-records-playbook.md scripts/pilot-backup.sh; do
  git -C "$REPO" cat-file -e "HEAD:$f" 2>/dev/null || { echo "STOP: $f is not committed in $REPO"; exit 1; }
done
echo "deployment files that change (expected: none):"
for f in docker-compose.yml docker-compose.pilot.yml docker-compose.pilot-monitoring.yml config/pilot/Caddyfile config/pilot/input-budget.json; do
  git -C "$REPO" show "HEAD:$f" | cmp -s - "$P/app/$f" || echo "CHANGED $f"
done
git -C "$REPO" archive HEAD | tar -x -C "$P/app"
git -C "$REPO" rev-parse HEAD
case "$(realpath -m "$BACKUP_ROOT")/" in "$P"/*) echo "STOP: the destination is inside $P"; exit 1 ;; esac
install -d -m 700 "$BACKUP_ROOT"
: > "$BACKUP_ROOT/.ideapot-backup-root"   # the weekly run refuses a directory without it (disk not mounted)
printf '%s\n' "$BACKUP_ROOT" > "$P/backup-root"
echo "disks (pilot data, home, destination):"
findmnt -no SOURCE,FSTYPE,AVAIL -T "$(docker info --format '{{.DockerRootDir}}')"
findmnt -no SOURCE,FSTYPE,AVAIL -T "$P"; findmnt -no SOURCE,FSTYPE,AVAIL -T "$BACKUP_ROOT"
free -g | sed -n 1,3p
echo "listeners on 8443:"; ss -Hltn 'sport = :8443'

# bin/node: three more variables, and standard input for the one command that reads it. Never for the others: inside
# `printf <sql> | pilot.sh compose exec`, Node runs first and would swallow the SQL, so a password change would do nothing.
cat > "$P/bin/node" <<'SH'
#!/bin/sh
# The host has no Node: run it in the Distrobox box "ideapot-pilot" (why podman exec: docs/pilot-host-playbook.md, Step 1).
podman start ideapot-pilot >/dev/null 9>&- </dev/null || exit
run() {
  podman exec "$@" 9>&-
}
set -- --user "$(id -u):$(id -g)" --env J --env RECORD_FILE --env RECOVERY_HEAD --env RELEASE_JSON --env DB_STATE_JSON \
  ideapot-pilot /usr/bin/node "$@"
case " $* " in
  *" compare-listing "*) run -i "$@" ;;
  *) run "$@" </dev/null ;;
esac
SH
chmod 700 "$P/bin/node"
"$P/bin/node" -e 'require("node:fs").accessSync(process.argv[1] + "/.ideapot-backup-root"); console.log("node sees the destination")' "$BACKUP_ROOT"
printf 'kept\n' | { "$P/bin/node" -e 0; echo "stdin after node: $(cat)"; }

# The wrappers start with pilot.sh's own environment (everything but its last line).
wrapper() { { grep -v '^exec ' "$P/pilot.sh"; cat; } > "$P/$1"; chmod 700 "$P/$1"; }
wrapper backup.sh <<'SH'
# scripts/pilot-backup.sh on the pilot. It reads the attachment store's settings from the environment, not from .env.
for v in IDEAPOT_S3_ENDPOINT IDEAPOT_S3_BUCKET IDEAPOT_S3_ACCESS_KEY_ID IDEAPOT_S3_SECRET_ACCESS_KEY; do
  export "$v=$(sed -n "s/^$v=//p" .env | tail -n 1)"
done
exec scripts/pilot-backup.sh "$@"
SH
wrapper secrets.sh <<'SH'
exec scripts/pilot-secrets.sh "$@"
SH
install -d -m 700 "$P/restore" "$P/restore/state"
cat > "$P/restore/restore.yml" <<'YML'
# The isolated restore project: own database, own attachment store, no shared name with the pilot. Only the recovery
# record is the pilot's. It is reached over a network that holds nothing else of the pilot: on a shared default network
# the names `postgres` and `app` would mean both projects.
services:
  postgres:
    ports: !reset []
  app:
    networks: [default, pilot-recovery]
  daemon:
    networks: [default, pilot-recovery]
  proxy:
    ports: !override
      - "127.0.0.1:8443:443"
    restart: "no"
  restore-attach:
    image: rustfs/rustfs:1.0.4@sha256:ed9210d6411d77ffceb70d94b964a3cb7d225983368bc25bebe01e995293dcc2
    environment:
      RUSTFS_ACCESS_KEY: ${IDEAPOT_S3_ACCESS_KEY_ID}
      RUSTFS_SECRET_KEY: ${IDEAPOT_S3_SECRET_ACCESS_KEY}
      RUSTFS_VOLUMES: /data
      RUSTFS_CONSOLE_ENABLE: "false"
    volumes:
      - restore-attach-data:/data
    healthcheck:
      test: ["CMD", "curl", "-fsS", "http://127.0.0.1:9000/health/ready"]
      interval: 2s
      timeout: 3s
      retries: 30
volumes:
  restore-attach-data:
networks:
  pilot-recovery:
    name: ideapot-pilot-recovery
    external: true
YML
wrapper restore.sh <<'SH'
# The isolated restore project: `restore ...` runs scripts/pilot-backup.sh, `dc ...` Docker Compose itself (before a
# release is recorded), anything else scripts/pilot-release.sh.
export COMPOSE_PROJECT_NAME=ideapot-restore IDEAPOT_PILOT_STATE_DIR="$P/restore/state" \
  IDEAPOT_PILOT_EXTRA_COMPOSE_FILES="$P/restore/restore.yml"
for v in IDEAPOT_S3_BUCKET IDEAPOT_S3_ACCESS_KEY_ID IDEAPOT_S3_SECRET_ACCESS_KEY; do
  export "$v=$(sed -n "s/^$v=//p" .env | tail -n 1)"
done
export IDEAPOT_S3_ENDPOINT=http://restore-attach:9000
case ${1:-} in
  restore) exec scripts/pilot-backup.sh "$@" ;;
  dc) shift; export IDEAPOT_PILOT_IMAGE=ideapot-pilot:13.16-b IDEAPOT_PILOT_CONFIG_DIR="$P/app/config"
    exec docker compose -f docker-compose.yml -f docker-compose.pilot.yml -f "$P/restore/restore.yml" "$@" ;;
  *) exec scripts/pilot-release.sh "$@" ;;
esac
SH
cat > "$P/s3.sh" <<'SH'
#!/usr/bin/env bash
# s3.sh pilot|restore <store service> <bucket>: one signed listing of the bucket, from inside the store's container. Key id
# and secret are the two lines on stdin. Prints the HTTP status and the number of objects, never a key or a name.
set -euo pipefail
IFS= read -r id; IFS= read -r secret
case $1 in pilot) w=(pilot.sh compose) ;; restore) w=(restore.sh dc) ;; *) exit 2 ;; esac
printf 'user = "%s:%s"\n' "$id" "$secret" | "$HOME/ideapot-pilot/${w[0]}" "${w[1]}" exec -T "$2" \
  curl -sS -m 20 -K - --aws-sigv4 aws:amz:us-east-1:s3 -w '\n%{http_code}\n' "http://127.0.0.1:9000/$3?list-type=2" |
  awk '{ n += gsub(/<Key>/, "") } END { print "status " $0 " objects " n + 0 }'
SH
chmod 700 "$P/s3.sh"
"$P/backup.sh" --self-test
"$P/pilot.sh" status | tail -8
```

Required: no `CHANGED` line (the next promotion would apply it: stop and report); a commit id (record it); the destination is
on **another** device than the first two lines, or the user accepts in words that it is not (a destination without
encryption is already accepted, do not ask again); nothing on 8443; at least 8 GB
`available` memory (the pilot answered 503 once when the host ran out); `node sees the destination`; `stdin after node:
kept`; `pilot-backup self-test ok`; the services as before, release `13.16-b`. If Node does not see the destination, the box
does not mount that path: stop and report.

### A2: bind the attachment store, create the accounts

```bash
set -euo pipefail
P=$HOME/ideapot-pilot
"$P/pilot.sh" compose run --rm --no-deps -T app /app/cli deletion-store bind --confirm-original-store </dev/null
"$P/pilot.sh" compose run --rm --no-deps -T app /app/cli deletion-store check </dev/null
for h in pilot_test2 pilot_test3; do
  if grep -q "^$h " "$P/test-account"; then echo "$h exists"; continue; fi
  export PILOT_PASSWORD=$(openssl rand -hex 16)
  "$P/pilot.sh" compose exec -T -e PILOT_PASSWORD app /app/cli admin account create --handle "$h" --password-env PILOT_PASSWORD </dev/null
  ( umask 077; printf '%s %s\n' "$h" "$PILOT_PASSWORD" >> "$P/test-account" )
done
unset PILOT_PASSWORD
cut -d' ' -f1 "$P/test-account"
# A synthetic attachment whose size and checksum are compared after the restore.
[ -e "$P/canary.pdf" ] ||
  { printf '%%PDF-1.4\n%% ideapot canary %s\n' "$(openssl rand -hex 8)"; head -c 20000 /dev/zero | tr '\0' ' '; } > "$P/canary.pdf"
printf '# Canary\n\nA harmless synthetic note.\n' > "$P/canary.md"
stat -c '%s bytes' "$P/canary.pdf"; sha256sum "$P/canary.pdf" | cut -d' ' -f1
```

Required: `deletion-store: ok bind`, `deletion-store: ok check state=bound`, and the three handles. Each password is the
second word of that handle's line in `~/ideapot-pilot/test-account`: tell the user the file, not the value. Keep the size
and the checksum for C3. The binding says that this bucket is the pilot's original store; without it no file ever counts as
deleted ([pilot-operations.md](pilot-operations.md), Connecting the blob store).

### A3: the canary topic

The user, logged in as `pilot_test`:

1. creates a topic named `canary`;
2. in **Evidence and claims** > **Register material** registers `~/ideapot-pilot/canary.md` as `Canary note`, **Audience**
   `Only me`;
3. registers `~/ideapot-pilot/canary.pdf` as `Canary file`, **Audience** `Topic members`;
4. copies the id out of the address bar: `https://pilot.ideapot.internal/topics/<id>/evidence`.

Then the agent admits A and B, with `TOPIC` set to that id:

```bash
set -euo pipefail
P=$HOME/ideapot-pilot TOPIC=${TOPIC:?set it to the id from the address bar}
sql() { "$P/pilot.sh" compose exec -T postgres sh -c 'psql -tA -v ON_ERROR_STOP=1 -U "$POSTGRES_USER" -d "$POSTGRES_DB" -c "$1"' sh "$1" </dev/null; }
OWNER=$(sql "SELECT account_id FROM accounts WHERE handle = 'pilot_test'")
printf 'OWNER=%s\nTOPIC=%s\n' "$OWNER" "$TOPIC" | tee "$P/canary.env"
for h in pilot_test2 pilot_test3; do
  "$P/pilot.sh" compose run --rm --no-deps -T app /app/cli admin topic-member admit --topic "$TOPIC" --actor-id "$OWNER" --member-handle "$h" </dev/null
done
```

Required: `recorded topic member action` twice, and no error.

The user then:

5. as `pilot_test`, reloads the topic and, on `Canary note`, presses **Share**, chooses `pilot_test2` and `pilot_test3`, and
   confirms with **Share**;
6. as `pilot_test2` and as `pilot_test3` (private windows), opens the topic: **Shared with you** lists the item.

Do not go on until the user has confirmed both.

## Part B: back up, then restrict

### B1: the first backup

```bash
set -euo pipefail
P=$HOME/ideapot-pilot ROOT=$(cat "$HOME/ideapot-pilot/backup-root")
sql() { "$P/pilot.sh" compose exec -T postgres sh -c 'psql -tA -v ON_ERROR_STOP=1 -U "$POSTGRES_USER" -d "$POSTGRES_DB" -c "$1"' sh "$1" </dev/null; }
val() { sed -n "s/^$1=//p" "$P/app/.env" | tail -n 1; }
reopen() { rc=$?; "$P/pilot.sh" promote 13.16-b </dev/null || rc=1; exit "$rc"; }   # whatever happens below
trap reopen EXIT
"$P/pilot.sh" compose rm -sf proxy daemon app
echo "events-before $(sql 'SELECT count(*) FROM events')"
{ val IDEAPOT_S3_ACCESS_KEY_ID; val IDEAPOT_S3_SECRET_ACCESS_KEY; } | "$P/s3.sh" pilot s3-attach "$(val IDEAPOT_S3_BUCKET)"
"$P/backup.sh" backup "$ROOT" --kind scheduled --pull </dev/null
SET=$(ls -d "$ROOT"/*-scheduled | tail -n 1)
basename "$SET" | tee "$P/canary-set"
echo "recovery_head $("$P/bin/node" "$P/app/scripts/pilot-backup-manifest.mjs" recovery-head "$SET")"
"$P/backup.sh" verify "$SET" </dev/null
"$P/backup.sh" prune "$ROOT" --keep-scheduled 12 --keep-pre-promotion 5 </dev/null
```

Required: `status 200`, `backup complete: …`, a `recovery_head`, no error from `verify`, `prune scheduled: 1 backup(s), keeping
the newest 12` with nothing to remove, and last `promote 13.16-b: done`. If the backup fails, the pilot still comes back:
report the message.

### B2: two restrictions after the backup

The agent removes A; the user stops B's share.

```bash
set -euo pipefail
P=$HOME/ideapot-pilot; . "$P/canary.env"
"$P/pilot.sh" compose run --rm --no-deps -T app /app/cli admin topic-member remove --topic "$TOPIC" --actor-id "$OWNER" --member-handle pilot_test2 </dev/null
```

The user:

1. as `pilot_test`, on the `canary` topic, opens the private AI panel, and under **Your shares** presses **Stop sharing** on
   the entry of `pilot_test3`, then **Confirm stop sharing**. The entry of `pilot_test2` may be gone already;
2. as `pilot_test2`: the topic's address shows **Topic unavailable**;
3. as `pilot_test3`: the topic opens, and **Shared with you** no longer lists the item.

```bash
set -euo pipefail
"$HOME/ideapot-pilot/pilot.sh" compose run --rm --no-deps -T app /app/cli recovery-check --with-db </dev/null
```

Required: `recovery-check: ok`, a head with a **higher sequence** than the backup's `recovery_head`, `pending=0 unproven=0`.

## Part C: restore and check

### C1: restore into an isolated project

```bash
set -euo pipefail
P=$HOME/ideapot-pilot ROOT=$(cat "$HOME/ideapot-pilot/backup-root")
docker network inspect ideapot-pilot-recovery >/dev/null 2>&1 || docker network create ideapot-pilot-recovery >/dev/null
S3R=$("$P/pilot.sh" compose ps -q s3-recovery)
docker inspect "$S3R" --format '{{range $n, $_ := .NetworkSettings.Networks}}{{println $n}}{{end}}' | grep -qx ideapot-pilot-recovery ||
  docker network connect --alias s3-recovery ideapot-pilot-recovery "$S3R"
"$P/restore.sh" dc up -d --wait restore-attach </dev/null
"$P/restore.sh" dc run --rm --no-deps -T app /app/cli blob-bucket create </dev/null
"$P/restore.sh" restore "$ROOT/$(cat "$P/canary-set")" --image ideapot-pilot:13.16-b </dev/null
val() { sed -n "s/^$1=//p" "$P/app/.env" | tail -n 1; }
echo "events-after $("$P/restore.sh" dc exec -T postgres sh -c 'psql -tA -U "$POSTGRES_USER" -d "$POSTGRES_DB" -c "SELECT count(*) FROM events"' </dev/null)"
{ val IDEAPOT_S3_ACCESS_KEY_ID; val IDEAPOT_S3_SECRET_ACCESS_KEY; } | "$P/s3.sh" restore restore-attach "$(val IDEAPOT_S3_BUCKET)"
docker inspect "$S3R" --format 'record store: {{index .Config.Labels "com.docker.compose.project"}}/{{index .Config.Labels "com.docker.compose.service"}}'
```

Required: the bucket is `ready`; `invalidated <n> restored session(s)`; `recovery-apply: ok head=… applied=<n>` with at least
`applied=2`; `confirmed head` equal to the head of B2; `restore complete`; then `events-after` is `events-before` plus the
applied count, `status 200` with the object count of B1, and `record store: ideapot-pilot/s3-recovery`. Record these numbers.
**Without `restore complete`, stop: nothing of this project may be opened.**

### C2: serve it on its own port

```bash
set -euo pipefail
P=$HOME/ideapot-pilot
"$P/restore.sh" promote 13.16-b </dev/null
curl -sS -m 5 --cacert "$P/certs/ca.pem" -o /dev/null -w 'restored %{http_code}\n' https://pilot.ideapot.internal:8443/
curl -sS -m 5 --cacert "$P/certs/ca.pem" -o /dev/null -w 'pilot %{http_code}\n' https://pilot.ideapot.internal/
```

Required: `promote 13.16-b: done`, `restored 303` and `pilot 303`.

### C3: the user's checks on the restored copy

At `https://pilot.ideapot.internal:8443/`. Everybody logs in again, and a browser shares one session between the two ports:
logging in here logs the same window out of the pilot. **Only look: change nothing here.** A restriction made in the copy
would be written to the pilot's own recovery record.

1. `pilot_test2` (A): the `canary` topic is not in the list, and its address,
   `https://pilot.ideapot.internal:8443/topics/<id>/evidence`, shows **Topic unavailable**. → `member-denied: yes`. Copy the
   address, do not retype it: a mistyped one is denied to everybody. `pilot_test` opens the same address in check 3.
2. `pilot_test3` (B): the topic opens, and **Shared with you** does not list the item. → `share-denied: yes`
3. `pilot_test`: on `Canary file`, **Open original** downloads the file. The agent compares it:
   `stat -c %s <file>; sha256sum <file>` equal to A2. → `attachment-check: yes`
4. **The user's own check** (ticket 13.17, high risk): the user personally opened the withdrawn item in step 2 and saw that
   it is not there. Record their words.

If A or B can open what was withdrawn, write `no`, leave the copy as it is, tell nobody the address and report it as a defect.

### C4: remove the copy

Only after the user says that the checks are done. This deletes the restored copy, not the pilot.

```bash
set -euo pipefail
P=$HOME/ideapot-pilot
"$P/restore.sh" dc down -v </dev/null
docker ps -a --filter label=com.docker.compose.project=ideapot-restore -q | wc -l
docker volume ls -q --filter label=com.docker.compose.project=ideapot-restore | wc -l
docker network disconnect ideapot-pilot-recovery "$("$P/pilot.sh" compose ps -q s3-recovery)" 2>/dev/null || true
docker network rm ideapot-pilot-recovery
rm -rf "$P/restore/state"; install -d -m 700 "$P/restore/state"
"$P/pilot.sh" status | tail -8
```

Required: `0` twice, and the pilot's services as before.

## Part D: rotate the secrets

Only after C4: the restored copy reads the same `.env` and loses its database when the password changes. One step at a time,
each with its check. Old values are kept in mode-600 files under `~/ideapot-pilot/old/` until D6 deletes
them. Never print one.

### D1: the database password

```bash
set -euo pipefail
P=$HOME/ideapot-pilot; install -d -m 700 "$P/old"
"$P/secrets.sh" rotate-db-password --recreate --save-old-to "$P/old/db-password" </dev/null
"$P/secrets.sh" verify-old-password "$P/old/db-password" </dev/null; echo "verify-old-password exit $?"
```

Required: `app and daemon recreated with the new password` and `verify-old-password exit 0`.

### D2: the two object store keys

On this host each store has one key, which is also its administrator key: it reaches that store only. Rotating it means
starting the store with the new pair.

```bash
set -euo pipefail
P=$HOME/ideapot-pilot; E=$P/app/.env; install -d -m 700 "$P/old"
val() { sed -n "s/^$1=//p" "$E" | tail -n 1; }
rotate() { # <store service> <variable prefix> <key name>; run again after a failure, it does not rotate a second time
  if [ ! -e "$P/old/$1" ]; then
    ( umask 077; I="$3-$(openssl rand -hex 8)" S="$(openssl rand -hex 32)" X=$2 awk '
      index($0, ENVIRON["X"] "_ACCESS_KEY_ID=") == 1 { print ENVIRON["X"] "_ACCESS_KEY_ID=" ENVIRON["I"]; next }
      index($0, ENVIRON["X"] "_SECRET_ACCESS_KEY=") == 1 { print ENVIRON["X"] "_SECRET_ACCESS_KEY=" ENVIRON["S"]; next }
      { print }' "$E" > "$E.new"
      { val "$2_ACCESS_KEY_ID"; val "$2_SECRET_ACCESS_KEY"; } > "$P/old/$1" )
    mv "$E.new" "$E"
  fi
  "$P/pilot.sh" compose up -d --no-deps --force-recreate --wait "$1" </dev/null
  "$P/pilot.sh" compose up -d --no-deps --force-recreate --wait app daemon </dev/null
  echo "$1 old key: $("$P/s3.sh" pilot "$1" "$(val "$2_BUCKET")" < "$P/old/$1")"
  echo "$1 new key: $({ val "$2_ACCESS_KEY_ID"; val "$2_SECRET_ACCESS_KEY"; } | "$P/s3.sh" pilot "$1" "$(val "$2_BUCKET")")"
}
rotate s3-attach IDEAPOT_S3 attach
rotate s3-recovery IDEAPOT_RECOVERY_S3 recovery
"$P/pilot.sh" compose run --rm --no-deps -T app /app/cli deletion-store check </dev/null
"$P/pilot.sh" compose run --rm --no-deps -T app /app/cli recovery-check --with-db </dev/null
```

Required, for both stores: `old key: status 403 objects 0` and `new key: status 200` with the objects as before; then
`state=bound` and `recovery-check: ok` with the head of B2. Do not rotate while a user is working: a withdrawal made in that
half minute is refused and has to be repeated.

### D3: the OpenAI key

The user creates a new key at the provider, then runs this in **their own terminal** (the key is typed, not shown):

```bash
bash <<'SH'
set -euo pipefail; umask 077
P=$HOME/ideapot-pilot; E=$P/app/.env
grep -q '^OPENAI_API_KEY=.' "$E" || { echo "STOP: .env holds no OpenAI key to rotate"; exit 1; }
[ -s "$P/old/openai" ] || sed -n 's/^OPENAI_API_KEY=//p' "$E" | tail -n 1 > "$P/old/openai"
read -rsp 'new OpenAI key: ' V </dev/tty; echo
[ -n "$V" ] && [ "$V" != "$(cat "$P/old/openai")" ] || { echo "STOP: empty, or the old key again; nothing was changed"; exit 1; }
V=$V awk 'index($0, "OPENAI_API_KEY=") == 1 { print "OPENAI_API_KEY=" ENVIRON["V"]; next } { print }' "$E" > "$E.new"
mv "$E.new" "$E"
"$P/pilot.sh" compose up -d --no-deps --force-recreate --wait app daemon </dev/null
SH
```

The user asks one private question in the pilot and sees an answer, then **deletes the old key at the provider** and says so.
The agent checks both:

```bash
set -euo pipefail
P=$HOME/ideapot-pilot
ask() { printf 'header = "Authorization: Bearer %s"\n' "$1" | curl -sS -m 20 -K - -o /dev/null -w '%{http_code}\n' https://api.openai.com/v1/models; }
[ -s "$P/old/openai" ] || { echo "STOP: no old key was saved"; exit 1; }
echo "old key $(ask "$(cat "$P/old/openai")")"
echo "new key $(ask "$(sed -n 's/^OPENAI_API_KEY=//p' "$P/app/.env" | tail -n 1)")"
```

Required: `old key 401` and `new key 200`. A revoked key can answer 200 for some minutes: wait and repeat, and record the
final status. A new key with restricted permissions may answer 403 to this request although it works: then the answered
private question is the evidence for the new key.

### D4: the certificate

With the user's consent: the devcontainer's CA issues a second certificate for the same name, and both private keys of the
name are deleted in the devcontainer (the new one here, the old one in D6). This needs the intermediate CA only; do not touch
`root.key`. Nothing changes in the browser, which trusts the root.

```bash
set -euo pipefail
P=$HOME/ideapot-pilot CA=/home/lunarpulse/ideapot-pilot-ca N=pilot.ideapot.internal-$(date +%Y%m%d-%H%M%S)
DEV=${DEV:-$(docker ps -q --filter volume=MagicPot_micro-service-home)}
fp() { openssl s_client -connect pilot.ideapot.internal:443 -servername pilot.ideapot.internal </dev/null 2>/dev/null | openssl x509 -noout -fingerprint -sha256; }
echo "before $(fp)"
docker exec -u lunarpulse "$DEV" /home/lunarpulse/dev_ws/IdeaPot/scripts/pilot-ca.sh leaf "$CA" pilot.ideapot.internal "$CA/$N"
install -d -m 700 "$P/old" "$P/new-certs"
[ -d "$P/old/certs" ] || cp -rp "$P/certs" "$P/old/certs"
docker cp "$DEV:$CA/$N/fullchain.pem" "$P/new-certs/fullchain.pem"
docker cp "$DEV:$CA/$N/privkey.pem" "$P/new-certs/privkey.pem"; chmod 600 "$P/new-certs/privkey.pem"
[ "$(openssl x509 -noout -pubkey -in "$P/new-certs/fullchain.pem")" = "$(openssl pkey -pubout -in "$P/new-certs/privkey.pem")" ] ||
  { echo "STOP: the new key and certificate do not match; nothing was changed"; exit 1; }
mv "$P/new-certs/fullchain.pem" "$P/new-certs/privkey.pem" "$P/certs/"; rmdir "$P/new-certs"
docker exec -u lunarpulse "$DEV" rm -f "$CA/$N/privkey.pem"
"$P/pilot.sh" compose restart proxy; "$P/pilot.sh" compose up -d --no-deps --wait proxy
echo "after  $(fp)"
openssl x509 -noout -fingerprint -sha256 -enddate -in "$P/certs/fullchain.pem"
curl -sS -m 5 --cacert "$P/certs/ca.pem" -o /dev/null -w 'https %{http_code}\n' https://pilot.ideapot.internal/
```

Required: `before` and `after` differ, `after` equals the file, `https 303`. This CA publishes no revocation list, so the old
certificate stays valid on paper until its end date; its key is deleted in D6. Record
`old-certificate-removed-from-trust-or-revoked: no`.

### D5: one account's sessions

`pilot_test3` is logged in to the pilot in a browser. Then:

```bash
"$HOME/ideapot-pilot/secrets.sh" revoke-sessions --account pilot_test3 </dev/null
```

Required: `revoked <n> session(s)` with at least 1, and after a reload the user sees the sign-in page.

### D6: delete the old values

After every check above has passed:

```bash
DEV=${DEV:-$(docker ps -q --filter volume=MagicPot_micro-service-home)}
docker exec -u lunarpulse "$DEV" rm -f /home/lunarpulse/ideapot-pilot-ca/pilot.ideapot.internal/privkey.pem
rm -rf "$HOME/ideapot-pilot/old"; ls "$HOME/ideapot-pilot"; ls -A "$HOME/ideapot-pilot/app" | grep '^\.env'
```

Required: no `old`, and no `.env…` file but `.env` and the `.example` ones. A `.env-rotate.…` file is a leftover of D1 that
holds a password: report it.

## Part E: keep it running, and the record

### E1: the weekly backup

`WHEN` is the user's choice in systemd form, for example `Sun 04:00`.

```bash
set -euo pipefail
P=$HOME/ideapot-pilot WHEN=${WHEN:?set it to the time the user chose}
cat > "$P/weekly-backup.sh" <<'SH'
#!/usr/bin/env bash
# One scheduled backup of the pilot, then prune. The pilot is reopened whatever happens.
set -euo pipefail
P=$HOME/ideapot-pilot ROOT=$(cat "$HOME/ideapot-pilot/backup-root")
[ -e "$ROOT/.ideapot-backup-root" ] || { echo "STOP: the backup destination is not mounted; the pilot was not touched" >&2; exit 1; }
TAG=$(grep -o '"current": *"[^"]*"' "$P/state/releases.json" | cut -d'"' -f4)
reopen() { rc=$?; "$P/pilot.sh" promote "$TAG" || rc=1; exit "$rc"; }   # a pilot that stays down is a failed run
trap reopen EXIT
"$P/pilot.sh" compose rm -sf proxy daemon app
"$P/backup.sh" backup "$ROOT" --kind scheduled
"$P/backup.sh" prune "$ROOT" --keep-scheduled 12 --keep-pre-promotion 5 --apply
SH
chmod 700 "$P/weekly-backup.sh"
U=$HOME/.config/systemd/user; mkdir -p "$U"
printf '[Unit]\nDescription=IdeaPot pilot backup\n[Service]\nType=oneshot\nExecStart=%%h/ideapot-pilot/weekly-backup.sh\nStandardInput=null\n' > "$U/ideapot-backup.service"
printf '[Unit]\nDescription=IdeaPot pilot weekly backup\n[Timer]\nOnCalendar=%s\nPersistent=true\n[Install]\nWantedBy=timers.target\n' "$WHEN" > "$U/ideapot-backup.timer"
systemctl --user daemon-reload
systemctl --user enable --now ideapot-backup.timer
systemctl --user start ideapot-backup.service   # the first real run; about 2 minutes
systemctl --user show ideapot-backup.service -p Result
journalctl --user -u ideapot-backup.service -n 12 --no-pager -o cat
systemctl --user list-timers ideapot-backup.timer --no-pager
```

Required: `Result=success`, `backup complete`, `prune: removed 0 backup(s)`, `promote 13.16-b: done`, and the next run at the
chosen time. This second set was made with the rotated keys. The timer runs while the user is logged in and catches up a
missed run at the next login. A failed run sends no notification: the user looks at
`systemctl --user status ideapot-backup.service` from time to time.

Before every later promotion also run `backup.sh backup <destination> --kind pre-promotion` with the writers stopped
([pilot-operations.md](pilot-operations.md), Backups).

### E2: the secrets backup

The user runs this in **their own terminal**, with `DEST` set to the place they chose. It asks for a new passphrase twice and
then once more. The passphrase belongs in the user's password manager: without it the backup is worthless, and without
`CURSOR_KEY` a restore on another machine is not possible.

```bash
P=$HOME/ideapot-pilot; F=$DEST/ideapot-pilot-secrets-$(date +%F).tar.gz.gpg
tar -C "$P" -cz app/.env certs host.yml pilot.sh bin test-account | gpg --symmetric --cipher-algo AES256 -o "$F"
gpgconf --kill gpg-agent
gpg -d "$F" 2>/dev/null | tar -xzO app/.env | grep -oE '^(CURSOR_KEY|IDEAPOT_RECOVERY_S3_SECRET_ACCESS_KEY|POSTGRES_PASSWORD)='
```

Required: the three names. The user says where the file is; the agent does not read it. After any later rotation this is
repeated.

### E3: the independent head

```bash
P=$HOME/ideapot-pilot
"$P/bin/node" "$P/app/scripts/pilot-backup-manifest.mjs" recovery-head "$(ls -d "$(cat "$P/backup-root")"/*-scheduled | tail -n 1)"
```

The user stores that line, with the date, in the place they chose. It is the only way to notice that the newest entries of
the recovery record were lost.

### E4: the record

```bash
cp "$HOME/ideapot-pilot/app/docs/pilot-records.md" "$HOME/ideapot-pilot/13.17-record.md"; chmod 600 "$HOME/ideapot-pilot/13.17-record.md"
```

Replace every `<operator>` under the step headings with what was observed; change nothing else. `run-by` is `agent`.
`record.user-signed` stays `<operator>`. Where each value comes from:

| Step | Source |
|---|---|
| `backup-destination` | the user's decisions; `date-installed` is the day of E1; `outside-checkout-and-rustfs` from A1 |
| `backup-dry-run` | B1: the set's name, its `verify` and the `prune` dry run |
| `secrets-backup` | the user's answers after E2; `tool` is `tar and gpg (AES256)` |
| `recovery-record` | `init-date`: section 3 of `13.16-record.md` (Part C created the record anew); `bucket-name`: `ideapot-pilot-recovery`; `key-scope`: `administrator key of its own store, which holds only the recovery bucket`; `head-location` and retention: the user |
| `restore` | C1: `backup-head` is B1's `recovery_head`, `replay-head` the `confirmed head`, `applied-count`, `sessions-revoked` the `invalidated` number, the counts of B1 and C1, `record-store-is-pilots` the `record store:` line; `attachment-check` C3, `attachment-label` `Canary file` |
| `canary` | C3, as the user reported it: `topic-label` `canary`, `opened-by-a` and `opened-by-b` say who opened it, `date` the day of C3. The user's words of check 4 go into the notes |
| rotations | D1 `verify-old-password exit 0`; D2 the two `old key` statuses; D3 the `old key` status; D4 `yes` if `before` and `after` differ, and `no` |
| `session-revocation` | D5 |
| `cursor-key-decision` | the user |

The sheet takes no extra text, so write everything that differed from this playbook, every failed attempt and the commit id
of A1 into a second file `~/ideapot-pilot/13.17-notes.md`. Its first line is: `Backup destination not encrypted: risk
accepted by the user on 2027-01-01.`

```bash
"$HOME/ideapot-pilot/app/scripts/check-pilot-records.sh" --file "$HOME/ideapot-pilot/13.17-record.md"
```

Required: exactly one line, `record.user-signed: unfilled (placeholder)`. Then the user reads the sheet and the notes and signs:

```bash
sed -i "s/^- user-signed: <operator>\$/- user-signed: $(date +%F)/" ~/ideapot-pilot/13.17-record.md
~/ideapot-pilot/app/scripts/check-pilot-records.sh --file ~/ideapot-pilot/13.17-record.md; echo "exit $?"
cp -v ~/ideapot-pilot/13.17-record.md ~/ideapot-pilot/13.17-notes.md ~/Projects/Tools/MagicPot/ideapot-handoff/
```

Required: `exit 0`. Only the user runs the first line.

## What was rehearsed

On 2027-01-01 in the devcontainer, with throwaway data and a throwaway CA, every block of Parts A to E except E2 was taken
from this file and run; the restore ran twice, the second time after the rotations. A browser did the user's steps of A3, B2
and C3. Also seen: the weekly script leaves the pilot alone when the destination is missing, and reopens it when
the backup fails. This is no evidence for the pilot host.

Not rehearsed: the Distrobox Node (a stub with the same variables and standard input rules stood in), systemd itself (a stub
ran the script), `gpg`, a real OpenAI key, the stores under load, and Firefox with two ports of one name.

## If it does not work

| What you see | Cause | Do |
|---|---|---|
| `REFUSED: app is running` | The writers were not stopped | B1 from the start |
| `deletion request(s) … are unproven` | A deletion was interrupted | Stop and report; do not use `--accept-unproven-deletions` |
| `RECOVERY_HEAD` or `RELEASE_JSON` error from Node, or `the object copy does not match the bucket listing` | `bin/node` is not the one of A1 | A1 |
| D1 stops with `did not come back healthy` | The password is changed, in the database and in `.env` | `pilot.sh promote 13.16-b`, then only the `verify-old-password` line |
| D1 stops with `AMBIGUOUS` | The connection was lost during the change | Do exactly what the message says; keep the `.env-rotate.…` file it names until then |
| D1 refuses because `old/db-password` exists | D1 already ran | Only the `verify-old-password` line |
| D2 prints `old key: status 200` | The block stopped before `.env` was replaced | Delete `old/<store>` and run D2 again |
| The proxy does not start, or the browser warns, after D4 | The new pair is not usable | Copy `old/certs/fullchain.pem` and `privkey.pem` back to `certs/`, `pilot.sh compose up -d --no-deps --force-recreate --wait proxy`, report |
| `store-unavailable (exit 15)` in C1 | The copy does not reach the pilot's `s3-recovery` | The network lines of C1 |
| `THE RESTORE IS INCOMPLETE` | The gate refused | Report the lines above it. To retry: `restore.sh dc down -v`, then C1 |
| A store does not become healthy in D2 | It did not accept the new pair | Report. To go back, the user puts the two values of `old/<store>` (key id, then secret) into that store's two `.env` lines; then recreate that store, app and daemon as D2 does |
| The pilot answers 502 after any step | The app is down | `~/ideapot-pilot/pilot.sh promote 13.16-b` |
| `STOP: the backup destination is not mounted` | The disk is not attached | Attach it, then `systemctl --user start ideapot-backup.service` |
