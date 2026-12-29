# Pilot on the workstation: playbook for a host agent

Makes `https://pilot.ideapot.internal/` work in a browser of the workstation that runs the MagicPot devcontainer. The pilot
runs on the **host's Docker**, not inside the devcontainer: the devcontainer publishes no port, has its own Docker daemon and
is recreated at will. Once the steps are done, the pilot no longer depends on the devcontainer.

The host needs no Node package: the Node that `scripts/pilot-release.sh` uses runs in a Distrobox box named
`ideapot-pilot`. Docker, the containers, port 443, `~/ideapot-pilot/`, the hosts line and the browser certificate are on the
host itself.

This is the form of [pilot-host-certificate.md](pilot-host-certificate.md) for that one host. It listens on `127.0.0.1`, so
only this computer can open it; other devices are [optional step A](#optional-a-participant-devices-on-the-network).

## Why the name does not work before this

Nothing listens for it. The earlier rehearsal of the pilot profile ran inside the devcontainer and was removed, and the name
`pilot.ideapot.internal` is in no name server: it exists only where a hosts file or a private DNS says so.

## What changes on the host

| # | Change | Step | Needs sudo | Undone by |
|---|---|---|---|---|
| 1 | Directory `~/ideapot-pilot/` (mode 700): a copy of the committed code, the leaf key and chain, `.env` with new random secrets, the release record, a test account password, the `bin/node` wrapper | 1, 2, 4 | no | Undo |
| 2 | Docker image `ideapot-pilot:13.15` (about 0.6 GB); pulled images `postgres`, `caddy`, `rustfs` | 1, 3 | no | Undo (pulled images stay) |
| 3 | Compose project `ideapot-pilot`: containers `postgres`, `app`, `daemon`, `proxy`, `s3-attach`, `s3-recovery`, their network, and volumes for the database, the two object stores and Caddy | 3, 4 | no | Undo |
| 4 | TCP port 443 on `127.0.0.1` only. No port 80, 8080 or 5432 | 4 | no | Undo |
| 5 | One line in `/etc/hosts`: `127.0.0.1 pilot.ideapot.internal` | 5 | **yes** | Undo |
| 6 | The pilot root certificate trusted in **one browser's own store**, not the system store | 5 | no | Undo |
| 7 | Distrobox box `ideapot-pilot` (Node) and its image, in rootless Podman storage. Only if missing: package `nss` (`certutil`) | 0 | only for `nss` | Undo (the box image stays) |

Nothing changes the devcontainer's configuration, the repository, the firewall or the system-wide trust store. The root
certificate can vouch only for names under `ideapot.internal`, never for another site.

## Rules for the host agent

- Run every command **on the host**, never through `docker exec` into the devcontainer, except where a step says so.
- Do one step at a time. Each step ends with what you must see. If you see anything else, stop and report the output; do not
  improvise, and never click through a certificate warning.
- Ask the user before any `sudo` command, any package install and anything under Undo.
- Never print a private key, a password or the contents of `.env` into the chat or a log.
- Do not commit anything. Nothing from `~/ideapot-pilot/` belongs in the repository.
- If you feed a step's block to `bash` on stdin, no command in it may read that stdin, or it swallows the rest of the
  block. Observed with `distrobox enter`; for `docker compose run -T` and `exec -T` in Steps 3 and 4 it is an inference.
  Run the block from a file, or give those commands `</dev/null`.

## Step 0: preflight (read-only)

```bash
REPO=${REPO:-$HOME/Projects/Tools/MagicPot/IdeaPot}
DEV=$(docker ps -q --filter volume=MagicPot_micro-service-home)
if [ -e /.dockerenv ]; then echo "STOP: this is a container, not the host"; else echo "host ok"; fi
if [ -n "$DEV" ]; then echo "devcontainer $DEV"; else echo "STOP: the devcontainer is not running"; fi
if [ -f "$REPO/docs/pilot-host-playbook.md" ]; then echo "repo ok"; else echo "STOP: repository not at $REPO"; fi
docker version --format 'docker {{.Server.Version}}'; docker compose version --short
if docker info --format '{{.SecurityOptions}}' | grep -q rootless; then echo "STOP: rootless Docker cannot listen on 443"; fi
for t in git flock openssl curl ss certutil distrobox podman; do command -v "$t" >/dev/null || echo "missing $t"; done
echo "listeners on 443:"; ss -Hltn 'sport = :443'
echo "earlier attempt:"; ls -d "$HOME/ideapot-pilot" 2>/dev/null; docker volume ls -q | grep '^ideapot-pilot_' || true
echo "name today:"; getent hosts pilot.ideapot.internal || echo "not resolved"
```

Required: `host ok`, a devcontainer id, `repo ok`, Docker Compose 2.24.4 or later, nothing listed after `listeners on 443:`
on `0.0.0.0`, `*`, `[::]` or `127.0.0.1`, and nothing after `earlier attempt:`. No Node is needed on the host. For
`missing certutil`, ask the user and install `nss` (`sudo pacman -S --needed nss` on this Arch-based host). For
`missing distrobox` or `missing podman`, stop.

Then the box. **The user runs these two commands, once, in a normal terminal**: an agent shell with `NoNewPrivs=1` cannot
create a box (`newuidmap: Could not set caps`).

```bash
distrobox create --name ideapot-pilot --image quay.io/toolbx/arch-toolbox:latest --additional-packages nodejs
distrobox enter ideapot-pilot -- node --version
```

Required: the second command prints a Node version (`v26.15.1` was observed). Do not create `~/ideapot-pilot` here: the
check above would then report an earlier attempt.

## Step 1: code, image and certificate

```bash
set -euo pipefail
P=$HOME/ideapot-pilot REPO=${REPO:-$HOME/Projects/Tools/MagicPot/IdeaPot}
DEV=$(docker ps -q --filter volume=MagicPot_micro-service-home)
install -d -m 700 "$P" "$P/certs" "$P/state"
mkdir -p "$P/app"
git -C "$REPO" archive HEAD | tar -x -C "$P/app"
docker exec -u lunarpulse "$DEV" docker save ideapot-pilot:13.15 | docker load
CA=/home/lunarpulse/ideapot-pilot-ca
docker cp "$DEV:$CA/ca.pem" "$P/certs/ca.pem"
docker cp "$DEV:$CA/pilot.ideapot.internal/fullchain.pem" "$P/certs/fullchain.pem"
docker cp "$DEV:$CA/pilot.ideapot.internal/privkey.pem" "$P/certs/privkey.pem"
chmod 600 "$P/certs/privkey.pem"
docker image inspect ideapot-pilot:13.15 --format '{{.Created}} {{.Architecture}}'
openssl x509 -noout -fingerprint -sha256 -in "$P/certs/ca.pem"
openssl x509 -noout -enddate -checkhost pilot.ideapot.internal -in "$P/certs/fullchain.pem"
install -d -m 700 "$P/bin"
cat > "$P/bin/node" <<'SH'
#!/bin/sh
# The host has no Node: run it in the Distrobox box "ideapot-pilot".
# - podman exec, not "distrobox enter": enter copies the whole host environment (passwords included) onto the command
#   line and drops values with a quote or "$" (pilot-release.sh passes JSON in J).
# - /usr/bin/node: never this wrapper again.
# - 9>&-: fd 9 is pilot-release.sh's lock; a box started from here must not keep it.
podman start ideapot-pilot >/dev/null 9>&- || exit
exec podman exec --user "$(id -u):$(id -g)" --env J --env RECORD_FILE ideapot-pilot /usr/bin/node "$@" 9>&-
SH
chmod 700 "$P/bin/node"
```

Required: the image line starts with `2026-12-25T12:51:39` and ends with `amd64`; the fingerprint is
`ED:DF:3D:FB:42:52:A1:A9:0B:F8:D8:DC:45:AD:DA:CF:6F:3D:DE:4D:7D:C5:B2:A3:F7:60:D7:89:0A:D4:0A:B2`; the host name matches. If
the image is gone from the devcontainer, build it here instead: `docker build --target runtime -t ideapot-pilot:13.15 "$P/app"`
(about 10 minutes), and skip the date check. The wrapper forwards only `J` and `RECORD_FILE`, the two variables
`pilot-release.sh` and `scripts/lib/` hand to Node.

## Step 2: configuration and secrets

```bash
set -euo pipefail
P=$HOME/ideapot-pilot
[ ! -e "$P/app/.env" ] || { echo "STOP: $P/app/.env exists"; exit 1; }
( umask 077; {
  echo "POSTGRES_PASSWORD=$(openssl rand -hex 32)"
  echo "CURSOR_KEY=$(openssl rand -hex 32)"
  echo "IDEAPOT_PILOT_HOST=pilot.ideapot.internal"
  echo "IDEAPOT_PILOT_CERT_DIR=$P/certs"
  echo "IDEAPOT_PILOT_BIND=127.0.0.1"
  echo "IDEAPOT_S3_ENDPOINT=http://s3-attach:9000"
  echo "IDEAPOT_S3_BUCKET=ideapot-pilot-attachments"
  echo "IDEAPOT_S3_ACCESS_KEY_ID=attach-$(openssl rand -hex 8)"
  echo "IDEAPOT_S3_SECRET_ACCESS_KEY=$(openssl rand -hex 32)"
  echo "IDEAPOT_S3_ALLOW_HTTP=true"
  echo "IDEAPOT_RECOVERY_S3_ENDPOINT=http://s3-recovery:9000"
  echo "IDEAPOT_RECOVERY_S3_BUCKET=ideapot-pilot-recovery"
  echo "IDEAPOT_RECOVERY_S3_ACCESS_KEY_ID=recovery-$(openssl rand -hex 8)"
  echo "IDEAPOT_RECOVERY_S3_SECRET_ACCESS_KEY=$(openssl rand -hex 32)"
  echo "IDEAPOT_RECOVERY_S3_ALLOW_HTTP=true"
  # docker-compose.yml does not load without these e2e and demo values; no pilot service reads them.
  for k in IDEAPOT_E2E_S3_SECRET_ACCESS_KEY DEMO_JIMIN_PASSWORD DEMO_JUNHO_PASSWORD DEMO_MINSEO_PASSWORD TRACER_OWNER_PASSWORD TRACER_OBSERVER_PASSWORD TRACER_CONSULTANT_PASSWORD TRACER_SCOPE_ADMIN_PASSWORD; do
    echo "$k=$(openssl rand -hex 16)"; done
} > "$P/app/.env" )

# This host's additions: the two object stores, and no PostgreSQL port on the host.
cat > "$P/host.yml" <<'YML'
services:
  postgres:
    ports: !reset []
  s3-attach: &s3
    image: rustfs/rustfs:1.0.4@sha256:ed9210d6411d77ffceb70d94b964a3cb7d225983368bc25bebe01e995293dcc2
    restart: unless-stopped
    environment:
      RUSTFS_ACCESS_KEY: ${IDEAPOT_S3_ACCESS_KEY_ID}
      RUSTFS_SECRET_KEY: ${IDEAPOT_S3_SECRET_ACCESS_KEY}
      RUSTFS_VOLUMES: /data
      RUSTFS_CONSOLE_ENABLE: "false"
    volumes:
      - s3-attach-data:/data
    healthcheck:
      test: ["CMD", "curl", "-fsS", "http://127.0.0.1:9000/health/ready"]
      interval: 2s
      timeout: 3s
      retries: 30
  s3-recovery:
    <<: *s3
    environment:
      RUSTFS_ACCESS_KEY: ${IDEAPOT_RECOVERY_S3_ACCESS_KEY_ID}
      RUSTFS_SECRET_KEY: ${IDEAPOT_RECOVERY_S3_SECRET_ACCESS_KEY}
      RUSTFS_VOLUMES: /data
      RUSTFS_CONSOLE_ENABLE: "false"
    volumes:
      - s3-recovery-data:/data
volumes:
  s3-attach-data:
  s3-recovery-data:
YML

# The one way to run the release script on this host. It drops exported variables that Compose would take over .env.
cat > "$P/pilot.sh" <<'SH'
#!/usr/bin/env bash
set -euo pipefail
P=$HOME/ideapot-pilot
export PATH="$P/bin:$PATH"  # node: the wrapper for the Distrobox "ideapot-pilot"
cd "$P/app"
for v in $(grep -ohE '\$\{[A-Z_][A-Z_0-9]*' docker-compose.yml docker-compose.pilot.yml | cut -c3- | sort -u); do
  [ "$v" = HOME ] || unset "$v"
done
export COMPOSE_PROJECT_NAME=ideapot-pilot IDEAPOT_PILOT_STATE_DIR="$P/state" IDEAPOT_PILOT_EXTRA_COMPOSE_FILES="$P/host.yml"
exec scripts/pilot-release.sh "$@"
SH
chmod 700 "$P/pilot.sh"
grep -c '=' "$P/app/.env"
```

Required: `23`. Do not print the file.

## Step 3: object stores and buckets

The pilot does not create its buckets; this host's two stores need them once.

```bash
set -euo pipefail
P=$HOME/ideapot-pilot
cd "$P/app"
for v in $(grep -ohE '\$\{[A-Z_][A-Z_0-9]*' docker-compose.yml docker-compose.pilot.yml | cut -c3- | sort -u); do
  [ "$v" = HOME ] || unset "$v"
done
export COMPOSE_PROJECT_NAME=ideapot-pilot IDEAPOT_PILOT_IMAGE=ideapot-pilot:13.15 IDEAPOT_PILOT_CONFIG_DIR="$P/app/config"
dc() { docker compose -f docker-compose.yml -f docker-compose.pilot.yml -f "$P/host.yml" "$@"; }
dc up -d --wait s3-attach s3-recovery
dc run --rm --no-deps -T app /app/cli blob-bucket create
dc run --rm --no-deps -T app sh -c 'IDEAPOT_S3_ENDPOINT=$IDEAPOT_RECOVERY_S3_ENDPOINT \
  IDEAPOT_S3_BUCKET=$IDEAPOT_RECOVERY_S3_BUCKET IDEAPOT_S3_ACCESS_KEY_ID=$IDEAPOT_RECOVERY_S3_ACCESS_KEY_ID \
  IDEAPOT_S3_SECRET_ACCESS_KEY=$IDEAPOT_RECOVERY_S3_SECRET_ACCESS_KEY IDEAPOT_S3_ALLOW_HTTP=true /app/cli blob-bucket create'
```

Required: `blob bucket 'ideapot-pilot-attachments' ready` and `blob bucket 'ideapot-pilot-recovery' ready`.

## Step 4: start the pilot and make a test account

```bash
set -euo pipefail
P=$HOME/ideapot-pilot
"$P/pilot.sh" recovery-init 13.15
"$P/pilot.sh" promote 13.15
export PILOT_PASSWORD=$(openssl rand -hex 16)
"$P/pilot.sh" compose exec -T -e PILOT_PASSWORD app /app/cli admin account create --handle pilot_test --password-env PILOT_PASSWORD
( umask 077; printf 'pilot_test %s\n' "$PILOT_PASSWORD" > "$P/test-account" )
"$P/pilot.sh" status | tail -8
```

Required: `promote 13.15: done`, and `postgres`, `app`, `proxy`, `s3-attach`, `s3-recovery` healthy, `daemon` running.
`recovery-init` runs once per installation; on a second run of this step leave that line out.

## Step 5: name and trust

The name, with the user's consent (sudo):

```bash
grep -q 'pilot\.ideapot\.internal' /etc/hosts || echo '127.0.0.1 pilot.ideapot.internal' | sudo tee -a /etc/hosts
getent -s files hosts pilot.ideapot.internal
```

Required: `127.0.0.1 pilot.ideapot.internal`. Ask the hosts file alone (`-s files`): with systemd-resolved (`resolve` before
`files` in the `hosts:` line of `/etc/nsswitch.conf`) plain `getent hosts` printed `127.0.0.1 localhost`, and
`getent ahosts` also listed `::1`, although the line was correct and Step 6 passed.

The certificate, in the browser the user will use (`xdg-settings get default-web-browser`; ask if unsure). Close that browser
completely first.

Chrome, Chromium, Brave, Edge or Vivaldi (not installed as Flatpak):

```bash
set -euo pipefail
mkdir -p "$HOME/.pki/nssdb"
[ -e "$HOME/.pki/nssdb/cert9.db" ] || certutil -d "sql:$HOME/.pki/nssdb" -N --empty-password
certutil -d "sql:$HOME/.pki/nssdb" -A -t C,, -n ideapot-pilot-ca -i "$HOME/ideapot-pilot/certs/ca.pem"
certutil -d "sql:$HOME/.pki/nssdb" -L | grep ideapot-pilot-ca
```

Firefox and its relatives (LibreWolf, Zen, Cachy): each profile has its own store. In the browser, `about:support` >
*Profile Folder* gives the directory in use; then

```bash
certutil -d "sql:<profile directory>" -A -t C,, -n ideapot-pilot-ca -i "$HOME/ideapot-pilot/certs/ca.pem"
```

For a Flatpak browser, or if `certutil` is not wanted, import `~/ideapot-pilot/certs/ca.pem` in the browser's certificate
settings instead ([pilot-https.md](pilot-https.md), Trusting the internal root CA).

## Step 6: machine checks

```bash
set -euo pipefail
cd "$HOME/ideapot-pilot/certs"
h=pilot.ideapot.internal
openssl s_client -connect "$h:443" -servername "$h" -CAfile ca.pem -verify_hostname "$h" -verify_return_error </dev/null 2>&1 |
  grep -E 'Verify return code' | head -1
served=$(openssl s_client -connect "$h:443" -servername "$h" </dev/null 2>/dev/null | openssl x509 -noout -enddate)
file=$(openssl x509 -noout -enddate -in fullchain.pem)
if [ "$served" = "$file" ]; then echo "served certificate matches the file"; else echo "STOP: $served / $file"; fi
curl -sS -m 5 --cacert ca.pem -o /dev/null -w 'https %{http_code}\n' "https://$h/"
for u in "http://$h/" "http://$h:8080/"; do curl -s -m 5 -o /dev/null "$u" && echo "STOP: $u answered" || echo "refused $u"; done
ss -Hltn 'sport = :443 or sport = :80 or sport = :8080 or sport = :5432'
```

Required: `Verify return code: 0 (ok)`, `served certificate matches the file`, `https 303` (a visitor without a session is
sent to the sign-in page), `refused` twice, and the only listener from this pilot is `127.0.0.1:443`. A listener on 5432 or
8080 that was there before is not the pilot's.

## Step 7: the user's browser

Ask the user to do this and report the answers; do not answer for them.

1. Open `https://pilot.ideapot.internal/`. The address bar shows a secure connection and no warning.
2. Log in as `pilot_test`. The password is the second word of `~/ideapot-pilot/test-account`.
3. Create a synthetic topic and open it.
4. Developer tools > Application (or Storage) > Cookies: `ip_session` has `Secure`, `HttpOnly`, `SameSite` `Strict`,
   `Path` `/`. Report the attributes, never the value.

Then fill the form of [pilot-host-certificate.md](pilot-host-certificate.md) section 5 into `~/ideapot-pilot/13.15-record.md`,
with what you observed in step 6 and what the user reported. Leave `user-signed` for the user. It counts for ticket 13.15
only if the user says this workstation is the pilot host.

## Every day

| Want | Command |
|---|---|
| State | `~/ideapot-pilot/pilot.sh status` |
| Start again, after a reboot or a stop | the two lines below |
| Logs | `~/ideapot-pilot/pilot.sh compose logs --tail 100 app proxy` |
| Stop (the data stays) | `~/ideapot-pilot/pilot.sh compose stop` |

Start again, with the release that was last in use:

```bash
~/ideapot-pilot/pilot.sh compose start s3-attach s3-recovery
~/ideapot-pilot/pilot.sh promote "$(grep -o '"current": *"[^"]*"' ~/ideapot-pilot/state/releases.json | cut -d'"' -f4)"
```

After a reboot only the proxy and the object stores come back by themselves, so the pilot answers 502 until it is started
again (not yet tried with a real reboot). `promote` alone does not start the stores and refuses when they are down. The
release commands run Node in the box; the wrapper starts a stopped box itself.

## If it does not work

| What you see | Cause | Do |
|---|---|---|
| "Site can't be reached", name not found | No hosts line, or the browser uses a proxy | Step 5; exclude `.ideapot.internal` from the proxy |
| Connection refused | The proxy is not running, or another program holds 443 | `pilot.sh status`; step 0 |
| 502 | The app is down, for example after a reboot | Start again, above |
| `promote` refuses with `store-unavailable` | The object stores are stopped | Start again, above |
| Certificate warning, untrusted issuer | The root is not in the store this browser reads | Step 5 for that browser or profile, then restart it |
| Login refused | Wrong password, or another host name or port was opened | Open exactly `https://pilot.ideapot.internal/` |
| Every `pilot.sh` command fails, the site still answers | The box was removed; the running containers do not need it | The user creates the box again (Step 0) |

## Optional A: participant devices on the network

Only with the user's consent: this makes the pilot reachable from the network. Docker's published ports bypass host firewalls
such as `ufw`, so the address is the only limit. In `~/ideapot-pilot/app/.env` set `IDEAPOT_PILOT_BIND` to this host's private
network address, change the `/etc/hosts` line to the same address, run the start-again lines above, and repeat
step 6 (the only 443 listener is now that address). Each participant device needs that name to resolve to the address and
`ca.pem` trusted ([pilot-https.md](pilot-https.md)). The `https://pilot.ideapot.internal/` address stays the same.

## Optional B: keep the CA's root key offline

Renewing the certificate needs only the intermediate. The user, not the agent, moves the root key: copy
`/home/lunarpulse/ideapot-pilot-ca/root.key` out of the devcontainer with `docker cp` to an offline medium, then delete it in
the devcontainer.

## Limits of this host

The attachment store, the recovery record and the database are on one disk of one workstation. That is enough to open the
pilot and to run ticket 13.15. It is not the separate backup storage of ticket 13.17, and no real participant material belongs
here before 13.16 and 13.17. The `bin/node` wrapper covers `pilot-release.sh` only: `scripts/pilot-backup.sh` hands three
more variables to Node (`RECOVERY_HEAD`, `RELEASE_JSON`, `DB_STATE_JSON`), so extend its `--env` list before 13.17.

## Undo

With the user's consent. **This deletes the pilot's data.**

```bash
set -uo pipefail
docker compose -p ideapot-pilot down
docker volume ls -q --filter label=com.docker.compose.project=ideapot-pilot | xargs -r docker volume rm
docker images -q ideapot-pilot | sort -u | xargs -r docker image rm -f
certutil -d "sql:$HOME/.pki/nssdb" -D -n ideapot-pilot-ca 2>/dev/null || true
distrobox rm --force ideapot-pilot
rm -rf "$HOME/ideapot-pilot"
```

Then remove the name (`sudo sed -i '/pilot\.ideapot\.internal/d' /etc/hosts`). The `certutil` line above covers only
`~/.pki/nssdb`: for a Firefox profile run `certutil -d "sql:<profile directory>" -D -n ideapot-pilot-ca` (the profile on
this host was under `~/.config/mozilla/firefox/`), and delete an imported certificate in the browser's certificate settings.
