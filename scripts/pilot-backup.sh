#!/usr/bin/env bash
# Pilot backup, verify, prune and restore. A backup set is one directory: a `pg_dump -Fc` of the database, a full copy of
# the S3 bucket (pinned `rclone` image), an export of the recovery record (13.18) and a manifest with sizes and sha256
# digests. The restore goes into a fresh, isolated Compose project, never starts app, daemon or proxy, invalidates every
# restored session and replays the recovery record before it removes its incomplete-restore marker. Before the replay the
# selected image must prove that it reports acceptance proofs (`unproven=` of a read-only `recovery-check`), and the
# restored database is migrated with that image (`migrate`, its level read back). Procedure, what is and is not in the
# set: docs/pilot-operations.md (Backups, Restore, Recovery record).
#
# usage: scripts/pilot-backup.sh backup <backup-root> [--kind scheduled|pre-promotion] [--accept-unproven-deletions] [--pull]
#        scripts/pilot-backup.sh verify <backup-dir>
#        scripts/pilot-backup.sh prune <backup-root> [--keep-scheduled 12] [--keep-pre-promotion 5] [--apply]
#        scripts/pilot-backup.sh restore <backup-dir> --image <image> [--assert-embedded <migrations_max> <event_schema_max>] [--import-record] [--pull]
#        scripts/pilot-backup.sh --self-test
#
# Environment: the same Compose files and variables as scripts/pilot-release.sh (the pilot stack, the release record in
# IDEAPOT_PILOT_STATE_DIR, COMPOSE_PROJECT_NAME, IDEAPOT_PILOT_EXTRA_COMPOSE_FILES, IDEAPOT_PILOT_WAIT_TIMEOUT) and the
# IDEAPOT_S3_* variables (the bucket that is copied; for a restore, the TARGET project's bucket); the CLI containers that
# check, export, import and replay the recovery record read IDEAPOT_RECOVERY_S3_* from the same Compose environment.
# Optional: IDEAPOT_BACKUP_DOCKER_NETWORK names the Docker network the rclone container joins (default: the first network
# of the postgres container of the selected Compose project).
#
# Safety rules: a backup needs proxy, app and daemon stopped and postgres running; the backup root is outside the
# checkout and not readable by group or others; backup and prune hold an exclusive lock on <backup-root>/lock (backup also
# the release script's lock); prune deletes only directories this script created (name, `.ideapot-backup` marker and a
# manifest of the matching kind) and never the newest verified set of a kind; the S3 credentials reach the rclone
# container as `-e NAME` without a value, so they never appear in a process list or a log. `--pull` allows one first pull
# of the rclone image (otherwise `--pull never`). A backup first runs `recovery-resolve` (acceptance only) against the live
# database, then refuses (exit 1, nothing kept) while the recovery record holds a deletion request whose acceptance is
# still unproven (`recovery-check --with-db`, `unproven` above 0). `--accept-unproven-deletions` lifts that one refusal
# for one backup; it never lifts a failing or malformed check.
set -euo pipefail

ROOT=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd -P)
# shellcheck source=lib/pilot-guard.sh
source "$ROOT/scripts/lib/pilot-guard.sh"

# The only copy of the rclone image reference (MIT, digest-pinned, resolved 2026-12-13).
RCLONE_IMAGE=rclone/rclone:1.76.1@sha256:62dae32d3bf7a5d665b6bdb184ae8a154f94a4ef3481de0172d9f25768166134
MARKER=.ideapot-backup
MANIFEST_TOOL=$ROOT/scripts/pilot-backup-manifest.mjs
BACKUP_TMP=
CTX_IMAGE=
CTX_CONFIG=

die() { echo "pilot-backup: $*" >&2; exit 1; }

refuse() {
  echo "pilot-backup: REFUSED: $*" >&2
  exit 1
}

# ---------------------------------------------------------------------------------------------------------------------
# Pure logic (exercised by --self-test without Docker)
# ---------------------------------------------------------------------------------------------------------------------

valid_kind() { [[ $1 == scheduled || $1 == pre-promotion ]]; }

# backup_name <utc-stamp> <kind>
backup_name() { printf '%s-%s' "$1" "$2"; }

# is_backup_name <name> [kind]: <YYYYMMDDTHHMMSSZ>-<kind>
is_backup_name() {
  [[ $1 =~ ^[0-9]{8}T[0-9]{6}Z-(scheduled|pre-promotion)$ ]] || return 1
  [[ -z ${2:-} || $1 == *-"$2" ]]
}

# inside_dir <path> <dir>: the path is the directory or below it (both absolute, resolved).
inside_dir() { [[ $1 == "$2" || $1 == "$2"/* ]]; }

# private_mode <octal-mode>: no permission bit for group or others.
private_mode() { [[ $1 =~ ^[0-7]*[0-7]00$ ]]; }

# prune_plan <keep> <protected> <names, oldest first...>: the names to delete: everything but the newest <keep> and the
# protected one.
prune_plan() {
  local keep=$1 protected=$2 i
  shift 2
  local -a names=("$@")
  for ((i = 0; i < ${#names[@]} - keep; i++)); do
    [[ ${names[i]} == "$protected" ]] || printf '%s\n' "${names[i]}"
  done
}

# postgres_image: the postgres service's image reference in docker-compose.yml (one copy of the pin, read by parsing).
postgres_image() {
  awk '/^  postgres:[[:space:]]*$/ { in_service = 1; next }
       in_service && /^  [^ ]/ { exit }
       in_service && $1 == "image:" { print $2; exit }' "${1:-$ROOT/docker-compose.yml}"
}

# rclone_docker_args <network> <pull-policy> [<mount>]: the `docker run` arguments up to and including the image, one per
# line. The two credentials are `-e NAME` without a value: docker takes them from its own environment.
rclone_docker_args() {
  local network=$1 pull=$2 mount=${3:-}
  printf '%s\n' run --rm --pull "$pull" --user "$(id -u):$(id -g)" --network "$network" \
    -e HOME=/tmp -e RCLONE_CONFIG_PILOT_TYPE=s3 -e RCLONE_CONFIG_PILOT_PROVIDER=Other \
    -e "RCLONE_CONFIG_PILOT_ENDPOINT=${IDEAPOT_S3_ENDPOINT:?}" \
    -e RCLONE_CONFIG_PILOT_ACCESS_KEY_ID -e RCLONE_CONFIG_PILOT_SECRET_ACCESS_KEY \
    -e RCLONE_CONFIG_PILOT_FORCE_PATH_STYLE=true -e RCLONE_CONFIG_PILOT_NO_CHECK_BUCKET=true
  if [[ -n ${IDEAPOT_S3_REGION:-} ]]; then printf '%s\n' -e "RCLONE_CONFIG_PILOT_REGION=$IDEAPOT_S3_REGION"; fi
  if [[ -n $mount ]]; then printf '%s\n' -v "$mount"; fi
  printf '%s\n' "$RCLONE_IMAGE"
}

# ---------------------------------------------------------------------------------------------------------------------
# State directory, release record, Compose
# ---------------------------------------------------------------------------------------------------------------------

state_dir() { printf '%s' "${IDEAPOT_PILOT_STATE_DIR:-$HOME/.local/state/ideapot-pilot}"; }

# record_query entry|context|diagnostic: read-only look at the release record written by scripts/pilot-release.sh.
#   entry       {"tag": ..., <the current release's record entry>} or null
#   context     "<image id> <config dir>" of the current release; exit 1 when there is none
#   diagnostic  the diagnostic image id, or nothing
record_query() {
  node -e '
    const fs = require("node:fs");
    let r = null;
    try { r = JSON.parse(fs.readFileSync(process.argv[1], "utf8")); } catch {}
    const current = r?.current ?? null;
    const entry = current ? r.releases?.[current] : null;
    switch (process.argv[2]) {
      case "entry": console.log(JSON.stringify(entry ? { tag: current, ...entry } : null)); break;
      case "context":
        if (!entry?.image_id || !entry?.config_dir) process.exit(1);
        console.log(`${entry.image_id} ${entry.config_dir}`);
        break;
      case "diagnostic": console.log(r?.diagnostic ?? ""); break;
      case "recovery_floor": console.log(r?.recovery_floor ?? ""); break;
    }
  ' "$(state_dir)/releases.json" "$1"
}

image_present() { docker image inspect "$1" > /dev/null 2>&1; }

# pcompose <image-id> <config-dir> <compose args...>: the pilot stack pinned to that image and configuration (as the
# release script does it).
pcompose() {
  local image=$1 config=$2 file
  shift 2
  local -a files=(-f docker-compose.yml -f docker-compose.pilot.yml)
  # Intentional word splitting: a space-separated list of file names.
  for file in ${IDEAPOT_PILOT_EXTRA_COMPOSE_FILES:-}; do files+=(-f "$file"); done
  IDEAPOT_PILOT_IMAGE=$image IDEAPOT_PILOT_CONFIG_DIR=$config docker compose "${files[@]}" "$@"
}

dc() { pcompose "$CTX_IMAGE" "$CTX_CONFIG" "$@"; }

wait_timeout() { printf '%s' "${IDEAPOT_PILOT_WAIT_TIMEOUT:-180}"; }

# psql_stdin: the SQL on stdin runs against the project's database inside the postgres service, over TCP on 127.0.0.1
# (the entrypoint's temporary initialisation server listens on the Unix socket only, so this answers only once the real
# server runs; the official image trusts 127.0.0.1 inside its own container, which is fine for a local query).
psql_stdin() { dc exec -T postgres sh -c 'psql -tA -h 127.0.0.1 -v ON_ERROR_STOP=1 -U "$POSTGRES_USER" -d "$POSTGRES_DB"'; }

# wait_database: the postgres service answers a query over TCP (retry for up to 30 seconds).
wait_database() {
  local attempt
  for attempt in $(seq 1 30); do
    if dc exec -T postgres sh -c 'psql -tA -h 127.0.0.1 -U "$POSTGRES_USER" -d "$POSTGRES_DB" -c "SELECT 1"' > /dev/null 2>&1; then return 0; fi
    sleep 1
  done
  return 1
}

# sql_value <statement>: the last output line of one statement.
sql_value() {
  local out
  out=$(printf '%s\n' "$1" | psql_stdin) || return 1
  last_line "$out"
}

# running_services: the names of the running services of the selected project.
running_services() { dc ps --status running --services; }

# compose_network: the network the rclone container joins.
compose_network() {
  local cid
  if [[ -n ${IDEAPOT_BACKUP_DOCKER_NETWORK:-} ]]; then printf '%s' "$IDEAPOT_BACKUP_DOCKER_NETWORK"; return 0; fi
  cid=$(dc ps -q postgres) && [[ -n $cid ]] || return 1
  docker inspect --format '{{range $name, $net := .NetworkSettings.Networks}}{{$name}}{{"\n"}}{{end}}' "$cid" | sed -n 1p
}

require_s3_env() {
  local name
  for name in IDEAPOT_S3_ENDPOINT IDEAPOT_S3_BUCKET IDEAPOT_S3_ACCESS_KEY_ID IDEAPOT_S3_SECRET_ACCESS_KEY; do
    [[ -n ${!name:-} ]] || die "$name must be set (the S3 settings of the stack being backed up or restored into)"
  done
}

PULL_POLICY=never
# rclone_run <mount-or-empty> <rclone args...>: one rclone invocation in the pinned image, on the project's network.
rclone_run() {
  local mount=$1 network
  shift
  network=$(compose_network) && [[ -n $network ]] || { echo "pilot-backup: cannot find the Docker network of the postgres service" >&2; return 1; }
  local -a base
  mapfile -t base < <(rclone_docker_args "$network" "$PULL_POLICY" "$mount")
  RCLONE_CONFIG_PILOT_ACCESS_KEY_ID=$IDEAPOT_S3_ACCESS_KEY_ID RCLONE_CONFIG_PILOT_SECRET_ACCESS_KEY=$IDEAPOT_S3_SECRET_ACCESS_KEY \
    docker "${base[@]}" "$@"
}

# embedded_numbers <image-id>: "<migrations_embedded_max> <event_schema_supported_max>" read from the image's own CLI;
# returns 1 (printing nothing) when the image cannot report them (an image built before `db-state` existed).
embedded_numbers() {
  local output migrations schema
  output=$(docker run --rm --entrypoint /app/cli "$1" db-state --embedded 2> /dev/null) || return 1
  output=$(last_line "$output")
  migrations=$(json_int "$output" migrations_embedded_max) || return 1
  schema=$(json_int "$output" event_schema_supported_max) || return 1
  printf '%s %s' "$migrations" "$schema"
}

# restore_marker_path: scripts/pilot-release.sh refuses promote and rollback while this file exists.
restore_marker_path() { printf '%s/restore-incomplete' "$(state_dir)"; }

# restore_marker_check: an incomplete restore recorded for ANOTHER project blocks a new restore; one for this project is
# redone (the operator has dropped that project's volumes and emptied its bucket).
restore_marker_check() {
  local marker
  marker=$(restore_marker_path)
  if [[ -L $marker ]]; then refuse "$marker is a symbolic link"; fi
  if [[ -e $marker ]] && ! grep -qxF "project=${COMPOSE_PROJECT_NAME:-default}" "$marker"; then
    refuse "an incomplete restore of another project is recorded in $marker: finish or redo that restore first (docs/pilot-operations.md, Restore)"
  fi
  return 0
}

# restore_marker_begin <backup-dir>: record the restore before its first mutation (mode 0600).
restore_marker_begin() {
  local marker
  marker=$(restore_marker_path)
  mkdir -p "$(state_dir)" && chmod 0700 "$(state_dir)" || return 1
  ( umask 077; printf 'project=%s\nbackup=%s\nstarted=%s\n' "${COMPOSE_PROJECT_NAME:-default}" "$1" "$(date -u +%Y-%m-%dT%H:%M:%SZ)" > "$marker" ) || return 1
  chmod 0600 "$marker"
  # A new restore forgets the acceptance of an older one.
  rm -f -- "$(cutoff_accept_path)"
}

# restore_marker_clear: only a fully successful restore calls this.
restore_marker_clear() { rm -f -- "$(restore_marker_path)"; }

# cutoff_accept_path: written by a restore that was accepted with --accept-unproven-cutoff; shown by the release script's status.
cutoff_accept_path() { printf '%s/restore-cutoff-accepted' "$(state_dir)"; }

# live_db_state <diagnostic-image>: the one-line JSON `db-state` of the project's database (read-only).
live_db_state() {
  local out
  out=$(pcompose "$1" "$CTX_CONFIG" run --rm --no-deps -T app /app/cli db-state) || return 1
  last_line "$out"
}

# recovery_cli <image> <config> [docker-run flags...] -- <cli args...>: one `recovery-*` command of the CLI in a one-off
# `app` container (as `db-state` is called). Sets RC_EXIT and RC_OUT (stdout and stderr; the CLI never prints secrets).
# With flags (bind mounts) the container runs as the calling user, so files it writes belong to the caller.
RC_OUT= RC_EXIT=0
recovery_cli() {
  local image=$1 config=$2
  shift 2
  local -a flags=()
  while (($#)) && [[ $1 != -- ]]; do flags+=("$1"); shift; done
  shift
  if ((${#flags[@]})); then flags=(--user "$(id -u):$(id -g)" "${flags[@]}"); fi
  RC_EXIT=0
  RC_OUT=$(pcompose "$image" "$config" run --rm --no-deps -T "${flags[@]}" app /app/cli "$@" 2>&1) || RC_EXIT=$?
}

# backup_recovery_step <tmp-dir>: before the dump, the record must verify (`recovery-check`, no database, with the floor),
# so a stale or forked record is refused before anything is appended to it. Then the live database settles the
# acceptance of every deletion request whose commit landed but whose outcome the record never received
# (`recovery-resolve`, acceptance only: never `--writers-stopped`, so a request absent from the ledger is neither
# accepted nor refused; exit 16 means such a request is still unresolved and the `unproven` rule below judges it; any
# other exit aborts). The plain check runs again and its head is the one every later step compares against (the
# settlement may have appended segments). Then the same check runs against the live database (`recovery-check
# --with-db`): a deletion request whose acceptance is unproven
# (`unproven` above 0) refuses the backup unless ACCEPT_UNPROVEN=1 and the check was read normally (exit 0, an ok line,
# the same head, a numeric `unproven`). Only then is the record exported into <tmp-dir>/recovery-record
# (`recovery-export`, which verifies the chain again). The writers are stopped, so the post-settlement check, the check
# against the database and the export read the same head; any difference, and any failure, aborts the backup with the
# CLI's message. "Nothing was kept" is about the backup set: an acceptance that `recovery-resolve` appended to the live
# record stays after an aborted backup (it records that the commit is in the live ledger, and the append is idempotent).
# Sets BK_RECOVERY_HEAD.
BK_RECOVERY_HEAD=
ACCEPT_UNPROVEN=0
backup_recovery_step() {
  local tmp=$1 line head export_line export_head floor live_line live_head unproven
  local -a check=(recovery-check) live=(recovery-check --with-db)
  # The last confirmed head of this installation (the release record's floor): a record older than it, or forked from it,
  # is refused. None recorded means a first promotion has not happened yet.
  floor=$(record_query recovery_floor)
  if [[ -n $floor ]]; then
    valid_head "$floor" || die "recovery_floor in the release record is malformed ('$floor'); nothing was kept"
    check+=(--expected-head "$floor")
    live+=(--expected-head "$floor")
  fi
  recovery_cli "$CTX_IMAGE" "$CTX_CONFIG" -- "${check[@]}"
  ((RC_EXIT == 0)) || die "the recovery record check failed ($(recovery_exit_class "$RC_EXIT"), exit $RC_EXIT): $(last_line "$RC_OUT"); nothing was kept (docs/pilot-operations.md, Recovery record)"
  line=$(recovery_ok_line recovery-check "$RC_OUT") && head=$(recovery_field "$line" head) && valid_head "$head" \
    || die "unexpected recovery-check output: $(last_line "$RC_OUT"); nothing was kept"
  echo "backup: $line"
  recovery_cli "$CTX_IMAGE" "$CTX_CONFIG" -- recovery-resolve
  case $RC_EXIT in
    0) echo "backup: $(last_line "$RC_OUT")" ;;
    16) echo "backup: recovery-resolve: unresolved request(s) left to the unproven rule below: $(last_line "${RC_OUT//FAIL unapplied: /}")" ;;
    *) die "settling the deletion requests against the database failed ($(recovery_exit_class "$RC_EXIT"), exit $RC_EXIT): $(last_line "$RC_OUT"); nothing was kept (docs/pilot-operations.md, Backups)" ;;
  esac
  # The settlement may have appended segments: the head read now is the one the later steps must agree with.
  recovery_cli "$CTX_IMAGE" "$CTX_CONFIG" -- "${check[@]}"
  ((RC_EXIT == 0)) || die "the recovery record check after the settlement failed ($(recovery_exit_class "$RC_EXIT"), exit $RC_EXIT): $(last_line "$RC_OUT"); nothing was kept (docs/pilot-operations.md, Recovery record)"
  line=$(recovery_ok_line recovery-check "$RC_OUT") && head=$(recovery_field "$line" head) && valid_head "$head" \
    || die "unexpected recovery-check output after the settlement: $(last_line "$RC_OUT"); nothing was kept"
  echo "backup: $line"
  recovery_cli "$CTX_IMAGE" "$CTX_CONFIG" -- "${live[@]}"
  ((RC_EXIT == 0)) || die "the recovery record check against the database failed ($(recovery_exit_class "$RC_EXIT"), exit $RC_EXIT): $(last_line "$RC_OUT"); nothing was kept (docs/pilot-operations.md, Recovery record)"
  live_line=$(recovery_ok_line recovery-check "$RC_OUT") && live_head=$(recovery_field "$live_line" head) && valid_head "$live_head" \
    && unproven=$(recovery_field "$live_line" unproven) && [[ $unproven =~ ^[0-9]{1,15}$ ]] \
    || die "unexpected recovery-check --with-db output: $(last_line "$RC_OUT"); nothing was kept"
  [[ $live_head == "$head" ]] || die "the recovery record changed between the check ($head) and the check against the database ($live_head); nothing was kept"
  echo "backup: $live_line"
  if ((10#$unproven > 0)); then
    if ((ACCEPT_UNPROVEN == 1)); then
      echo "backup: WARNING: $((10#$unproven)) deletion request(s) in the recovery record are unproven; accepted with --accept-unproven-deletions. A restore of this backup refuses until recovery-resolve settles them" >&2
    else
      die "$((10#$unproven)) deletion request(s) in the recovery record are unproven (the backup's own recovery-resolve left them: they are absent from the live ledger). Either settle them with recovery-resolve --writers-stopped once no commit is in flight (docs/pilot-operations.md, Backups), or accept them for this one backup with --accept-unproven-deletions; nothing was kept"
    fi
  fi
  mkdir -m 0700 "$tmp/recovery-record" || die "cannot create $tmp/recovery-record; nothing was kept"
  recovery_cli "$CTX_IMAGE" "$CTX_CONFIG" -v "$tmp/recovery-record:/recovery-out" -- recovery-export --out /recovery-out
  ((RC_EXIT == 0)) || die "exporting the recovery record failed ($(recovery_exit_class "$RC_EXIT"), exit $RC_EXIT): $(last_line "$RC_OUT"); nothing was kept"
  export_line=$(recovery_ok_line recovery-export "$RC_OUT") && export_head=$(recovery_field "$export_line" head) \
    || die "unexpected recovery-export output: $(last_line "$RC_OUT"); nothing was kept"
  [[ $export_head == "$head" ]] || die "the recovery record changed between the check ($head) and the export ($export_head); nothing was kept"
  echo "backup: $export_line"
  find "$tmp/recovery-record" -type f -exec chmod 0600 {} + || die "cannot protect the exported recovery record; nothing was kept"
  BK_RECOVERY_HEAD=$head
}

# ---------------------------------------------------------------------------------------------------------------------
# Backup set operations
# ---------------------------------------------------------------------------------------------------------------------

cleanup_tmp() {
  if [[ -n $BACKUP_TMP && -d $BACKUP_TMP ]]; then rm -rf -- "$BACKUP_TMP"; fi
  return 0
}

# verify_dir <dir>: real directory and marker, manifest digests (no extra, no missing object, no symbolic link),
# `pg_restore --list` and a full read of the archive (`pg_restore --file=/dev/null` decompresses every table's data) in
# one-off containers of the pinned postgres image. It proves that the archive is readable end to end, not that a restore
# will succeed. Prints the first problem and returns 1.
verify_dir() {
  local dir=$1 image
  [[ -d $dir && ! -L $dir ]] || { echo "not a backup directory: $dir" >&2; return 1; }
  [[ -f $dir/$MARKER && ! -L $dir/$MARKER ]] || { echo "$dir has no $MARKER marker" >&2; return 1; }
  node "$MANIFEST_TOOL" verify "$dir" || return 1
  image=$(postgres_image)
  [[ -n $image ]] || { echo "cannot read the postgres image from docker-compose.yml" >&2; return 1; }
  docker run --rm --pull never -i "$image" pg_restore --list < "$dir/db.dump" > /dev/null \
    || { echo "pg_restore --list refused $dir/db.dump" >&2; return 1; }
  docker run --rm --pull never -i "$image" pg_restore --file=/dev/null < "$dir/db.dump" \
    || { echo "pg_restore could not read the whole archive $dir/db.dump" >&2; return 1; }
  echo "verify: $dir ok"
}

# prepare_root <root>: create (0700) when missing, require a private directory outside the checkout; sets ROOT_ABS.
ROOT_ABS=
prepare_root() {
  local root=$1 mode
  [[ -n $root ]] || die "a backup root is required"
  # Resolved before anything is created, so a refused root leaves no trace.
  ROOT_ABS=$(realpath -m -- "$root")
  if inside_dir "$ROOT_ABS" "$ROOT"; then refuse "the backup root $ROOT_ABS is inside the repository checkout; use a protected directory outside it (and outside the RustFS volume)"; fi
  if [[ ! -e $root ]]; then mkdir -p -m 0700 "$root" || die "cannot create $root"; fi
  [[ -d $root && ! -L $root ]] || die "$root is not a directory"
  ROOT_ABS=$(cd "$root" && pwd -P)
  mode=$(stat -c %a "$ROOT_ABS")
  private_mode "$mode" || refuse "the backup root $ROOT_ABS has mode $mode; it must not be accessible by group or others (chmod 700)"
}

take_root_lock() {
  local lock=$ROOT_ABS/lock
  [[ ! -L $lock ]] || die "$lock is a symbolic link; refusing"
  exec 9>> "$lock"
  flock -n 9 || die "another backup operation is running on $ROOT_ABS"
}

# take_release_lock: the release script's lock (the same file), held for the whole command, so no promotion starts the
# writers during a backup or a restore. Opened for append, never truncated; a symbolic link is refused.
take_release_lock() {
  local lock
  mkdir -p "$(state_dir)" && chmod 0700 "$(state_dir)" || die "cannot prepare $(state_dir)"
  lock=$(state_dir)/lock
  [[ ! -L $lock ]] || die "$lock is a symbolic link; refusing"
  exec 8>> "$lock"
  flock -n 8 || die "a release operation is running (the release script's lock is held)"
}

# ---------------------------------------------------------------------------------------------------------------------
# Commands
# ---------------------------------------------------------------------------------------------------------------------

cmd_backup() {
  local root='' kind=scheduled running service context diag state name release_json state_json bucket
  while (($#)); do
    case $1 in
      --kind) (($# >= 2)) || usage; kind=$2; shift 2 ;;
      --accept-unproven-deletions) ACCEPT_UNPROVEN=1; shift ;;
      --pull) PULL_POLICY=missing; shift ;;
      -*) usage ;;
      *) [[ -z $root ]] || usage; root=$1; shift ;;
    esac
  done
  valid_kind "$kind" || die "unknown kind '$kind' (scheduled or pre-promotion)"
  require_s3_env
  bucket=$IDEAPOT_S3_BUCKET
  prepare_root "$root"
  take_root_lock
  take_release_lock
  context=$(record_query context) || die "no current release recorded: nothing to back up (scripts/pilot-release.sh promote first)"
  CTX_IMAGE=${context% *} CTX_CONFIG=${context#* }
  # Writers stopped, postgres up.
  running=$(running_services) || die "cannot list the running services"
  for service in proxy app daemon; do
    if grep -qx "$service" <<< "$running"; then refuse "$service is running; stop the writers first: scripts/pilot-release.sh compose rm -sf proxy daemon app"; fi
  done
  grep -qx postgres <<< "$running" || die "postgres is not running (start it: scripts/pilot-release.sh compose up -d --no-deps --wait postgres)"

  name=$(backup_name "$(date -u +%Y%m%dT%H%M%SZ)" "$kind")
  [[ ! -e $ROOT_ABS/$name ]] || die "$ROOT_ABS/$name already exists"
  BACKUP_TMP=$(mktemp -d "$ROOT_ABS/.tmp.XXXXXX")
  trap cleanup_tmp EXIT
  chmod 0700 "$BACKUP_TMP"
  : > "$BACKUP_TMP/$MARKER"
  echo "backup $name: checking the recovery record against the database and exporting it"
  backup_recovery_step "$BACKUP_TMP"
  echo "backup $name: dumping the database"
  (umask 077; dc exec -T postgres sh -c 'pg_dump -Fc -U "$POSTGRES_USER" "$POSTGRES_DB"' > "$BACKUP_TMP/db.dump") || die "pg_dump failed; nothing was kept"
  [[ -s $BACKUP_TMP/db.dump ]] || die "pg_dump wrote an empty dump; nothing was kept"
  chmod 0600 "$BACKUP_TMP/db.dump"
  echo "backup $name: copying the objects of bucket $bucket"
  mkdir -m 0700 "$BACKUP_TMP/objects"
  rclone_run "$BACKUP_TMP/objects:/out" copy "pilot:$bucket" /out --checksum || die "the object copy failed; nothing was kept"
  diag=$(record_query diagnostic)
  if [[ -z $diag ]] || ! image_present "$diag"; then diag=$CTX_IMAGE; fi
  state=$(live_db_state "$diag") || die "could not read the database state with the diagnostic image; nothing was kept"
  json_int "$state" migrations_applied_max > /dev/null && json_int "$state" ledger_event_schema_max > /dev/null || die "unexpected db-state output: $state"
  release_json=$(record_query entry)
  state_json=$state
  RECOVERY_HEAD=$BK_RECOVERY_HEAD RELEASE_JSON=$release_json DB_STATE_JSON=$state_json node "$MANIFEST_TOOL" create "$BACKUP_TMP" "$kind" || die "could not write the manifest; nothing was kept"
  rclone_run "" lsjson -R --files-only "pilot:$bucket" | node "$MANIFEST_TOOL" compare-listing "$BACKUP_TMP" \
    || die "the object copy does not match the bucket listing; nothing was kept"
  verify_dir "$BACKUP_TMP" || die "the new backup does not verify; nothing was kept"
  mv -T "$BACKUP_TMP" "$ROOT_ABS/$name" || die "could not move the backup into place"
  BACKUP_TMP=
  echo "backup complete: $ROOT_ABS/$name"
  echo "the writers are still stopped; reopen with scripts/pilot-release.sh promote <tag> (or start them as documented)"
}

cmd_verify() {
  verify_dir "$1" || exit 1
}

cmd_prune() {
  local root='' keep_scheduled=12 keep_pre=5 apply=0 kind keep dir name count protected candidate removed=0 path
  while (($#)); do
    case $1 in
      --keep-scheduled) (($# >= 2)) || usage; keep_scheduled=$2; shift 2 ;;
      --keep-pre-promotion) (($# >= 2)) || usage; keep_pre=$2; shift 2 ;;
      --apply) apply=1; shift ;;
      -*) usage ;;
      *) [[ -z $root ]] || usage; root=$1; shift ;;
    esac
  done
  [[ $keep_scheduled =~ ^[1-9][0-9]*$ && $keep_pre =~ ^[1-9][0-9]*$ ]] || die "--keep-* must be positive integers"
  [[ -d $root ]] || die "$root is not a directory"
  prepare_root "$root"
  take_root_lock
  for kind in scheduled pre-promotion; do
    if [[ $kind == scheduled ]]; then keep=$keep_scheduled; else keep=$keep_pre; fi
    local -a names=()
    for path in "$ROOT_ABS"/*-"$kind"; do
      [[ -e $path || -L $path ]] || continue
      name=$(basename "$path")
      is_backup_name "$name" "$kind" || continue
      [[ -d $path && ! -L $path && -f $path/$MARKER && -f $path/manifest.json ]] || continue
      [[ $(node "$MANIFEST_TOOL" kind "$path" 2> /dev/null) == "$kind" ]] || continue
      names+=("$name")
    done
    count=${#names[@]}
    echo "prune $kind: $count backup(s), keeping the newest $keep"
    ((count > keep)) || continue
    # The newest set that still verifies is never removed (walk from the newest down).
    protected=
    for ((candidate = count - 1; candidate >= 0; candidate--)); do
      if verify_dir "$ROOT_ABS/${names[candidate]}" > /dev/null 2>&1; then protected=${names[candidate]}; break; fi
    done
    if [[ -z $protected ]]; then
      echo "prune $kind: no backup of this kind verifies; deleting nothing" >&2
      continue
    fi
    while IFS= read -r dir; do
      [[ -n $dir ]] || continue
      if ((apply)); then
        rm -rf -- "${ROOT_ABS:?}/$dir"
        echo "removed $dir"
        removed=$((removed + 1))
      else
        echo "would remove $dir (dry run; --apply deletes)"
      fi
    done < <(prune_plan "$keep" "$protected" "${names[@]}")
  done
  if ((apply)); then echo "prune: removed $removed backup(s)"; fi
}

# restore_fail <message>: a failure after the first mutation. The incomplete-restore marker stays, so promote and rollback
# refuse until a restore has fully succeeded.
restore_fail() {
  echo "pilot-backup: $1" >&2
  echo "pilot-backup: THE RESTORE IS INCOMPLETE; $(restore_marker_path) blocks promote and rollback. Drop this project's database (docker compose down -v for this project only) AND empty or replace the target bucket $IDEAPOT_S3_BUCKET by hand (external object storage keeps partially restored objects), then run restore again. Do NOT reopen this instance." >&2
  exit 1
}

# restore: into the fresh, isolated Compose project selected by the environment. Holds the release lock throughout.
cmd_restore() {
  local dir='' image='' asserted='' id numbers target_migrations target_schema running service relations events rows existing
  local early applied ledger verdict diag candidate state out reported=0 import=0 accept=0 expected_head
  while (($#)); do
    case $1 in
      --image) (($# >= 2)) || usage; image=$2; shift 2 ;;
      --assert-embedded) (($# >= 3)) || usage; asserted="$2 $3"; shift 3 ;;
      --import-record) import=1; shift ;;
      --accept-unproven-cutoff) accept=1; shift ;;
      --pull) PULL_POLICY=missing; shift ;;
      -*) usage ;;
      *) [[ -z $dir ]] || usage; dir=$1; shift ;;
    esac
  done
  [[ -d $dir && -n $image ]] || usage
  ((!accept || import)) || die "--accept-unproven-cutoff only goes with --import-record"
  dir=$(cd "$dir" && pwd -P)
  require_s3_env
  take_release_lock
  restore_marker_check
  id=$(docker image inspect --format '{{.Id}}' "$image" 2> /dev/null) || die "image $image does not exist locally (this script never builds or pulls it)"
  CTX_IMAGE=$id CTX_CONFIG=$ROOT/config
  verify_dir "$dir" || die "the backup does not verify; nothing was restored"
  # The target's numbers come from the image itself whenever it can report them; the operator's assertion is accepted
  # only for a legacy image that cannot.
  if numbers=$(embedded_numbers "$id"); then
    reported=1
    [[ -z $asserted ]] || die "the image reports its own numbers (db-state --embedded); --assert-embedded is only for images that cannot"
  elif [[ -n $asserted ]]; then
    [[ $asserted =~ ^[0-9]+\ [0-9]+$ ]] || die "--assert-embedded takes two non-negative integers"
    numbers=$asserted
    echo "restore: the image cannot report its numbers; using the OPERATOR'S ASSERTION (migrations ${numbers% *}, event schema ${numbers#* })"
  else
    die "the image cannot report its embedded numbers (/app/cli db-state --embedded failed); for an image built before db-state existed pass --assert-embedded <migrations_max> <event_schema_max>"
  fi
  target_migrations=${numbers% *} target_schema=${numbers#* }
  echo "restore: target image $id embeds migrations up to $target_migrations, event schema up to $target_schema$( ((reported)) || printf ' (asserted by the operator)')"
  # Early check against the state recorded in the backup (a manifest without it does not verify): nothing is touched
  # when the target cannot read it.
  early=$(node "$MANIFEST_TOOL" db-state "$dir") && [[ -n $early ]] || refuse "the manifest has no database state; nothing was restored"
  # The cutoff of the restore: the head of the record at backup time. A backup without it (taken before the recovery
  # record existed) cannot prove anything about later restrictions and is refused before anything is touched.
  expected_head=$(node "$MANIFEST_TOOL" recovery-head "$dir" 2> /dev/null) && valid_head "$expected_head" \
    || refuse "the manifest has no recovery_head (a backup taken before the recovery record existed): it cannot be restored through the replay gate; nothing was restored"
  applied=${early% *} ledger=${early#* }
  if ! verdict=$(guard_verdict "$applied" "$ledger" "$target_migrations" "$target_schema"); then
    refuse "the backup's database state (migrations $applied, event schema $ledger) is newer than the target image supports; nothing was restored and no service was touched:
$verdict"
  fi
  running=$(running_services) || die "cannot list the running services"
  for service in proxy app daemon; do
    if grep -qx "$service" <<< "$running"; then refuse "$service is running in this Compose project; a restore needs a fresh isolated project with no serving process"; fi
  done
  # An image that can run `db-state` against the restored database must exist BEFORE anything is mutated.
  diag=
  for candidate in "$(record_query diagnostic)" "$id"; do
    [[ -n $candidate ]] && image_present "$candidate" || continue
    if docker run --rm --entrypoint /app/cli "$candidate" db-state --embedded > /dev/null 2>&1; then diag=$candidate; break; fi
  done
  [[ -n $diag ]] || refuse "no available image can run db-state against the restored database (neither the recorded diagnostic image nor $image); nothing was touched. Build or promote a current image first"
  dc up -d --no-deps --wait --wait-timeout "$(wait_timeout)" postgres || die "postgres did not become healthy"
  wait_database || die "the database did not answer over TCP within 30 seconds"
  # The target must be empty: no relation, extra schema or routine outside the system schemas, no object in the bucket.
  relations=$(sql_value "SELECT (SELECT count(*) FROM pg_class c JOIN pg_namespace n ON n.oid = c.relnamespace WHERE n.nspname NOT IN ('pg_catalog', 'information_schema') AND n.nspname NOT LIKE 'pg\\_toast%' AND n.nspname NOT LIKE 'pg\\_temp\\_%') + (SELECT count(*) FROM pg_namespace WHERE nspname NOT IN ('pg_catalog', 'information_schema', 'public') AND nspname NOT LIKE 'pg\\_%') + (SELECT count(*) FROM pg_proc p JOIN pg_namespace n ON n.oid = p.pronamespace WHERE n.nspname NOT IN ('pg_catalog', 'information_schema'));") \
    || die "could not look at the target database"
  [[ $relations =~ ^[0-9]+$ ]] || die "unexpected answer when looking at the target database: $relations"
  if [[ $relations != 0 ]]; then
    events=$(sql_value "SELECT to_regclass('public.events') IS NOT NULL;") || die "could not look at the target database"
    rows=n/a
    if [[ $events == t ]]; then rows=$(sql_value "SELECT count(*) FROM events;") || die "could not look at the target database"; fi
    refuse "the target database is not empty ($relations relation(s), schema(s) or routine(s) outside the system schemas; events rows: $rows); restore only into a fresh isolated project"
  fi
  existing=$(rclone_run "" lsf -R --files-only "pilot:$IDEAPOT_S3_BUCKET") \
    || die "cannot list the target bucket $IDEAPOT_S3_BUCKET (it must exist and be empty)"
  [[ -z $existing ]] || refuse "the target bucket $IDEAPOT_S3_BUCKET already holds objects; restore only into an empty bucket"

  # First mutation from here on.
  restore_marker_begin "$dir" || die "could not write the incomplete-restore marker; nothing was restored"
  echo "restore: loading the dump"
  dc exec -T postgres sh -c 'pg_restore --no-owner --exit-on-error -h 127.0.0.1 -U "$POSTGRES_USER" -d "$POSTGRES_DB"' < "$dir/db.dump" \
    || restore_fail "pg_restore failed; the target database may be partly restored"
  echo "restore: copying the objects back"
  rclone_run "$dir/objects:/in:ro" copy /in "pilot:$IDEAPOT_S3_BUCKET" --checksum || restore_fail "the object copy back failed"
  rclone_run "" lsjson -R --files-only "pilot:$IDEAPOT_S3_BUCKET" | node "$MANIFEST_TOOL" compare-listing "$dir" \
    || restore_fail "the restored bucket does not match the manifest"
  # Digests: rclone downloads both sides and compares the bytes (no reliance on server-side checksums).
  rclone_run "$dir/objects:/in:ro" check /in "pilot:$IDEAPOT_S3_BUCKET" --download || restore_fail "the restored objects differ from the backup copy"

  # Compatibility with the restored database itself, read by the image resolved above.
  state=$(live_db_state "$diag") || restore_fail "could not read the restored database state with $diag"
  applied=$(json_int "$state" migrations_applied_max) && ledger=$(json_int "$state" ledger_event_schema_max) || restore_fail "unexpected db-state output: $state"
  if ! verdict=$(guard_verdict "$applied" "$ledger" "$target_migrations" "$target_schema"); then
    echo "pilot-backup: REFUSED: the restored database is newer than the target image supports; no service was started:" >&2
    printf '  %s\n' "$verdict" >&2
    restore_fail "the restored database does not fit the target image"
  fi
  echo "restore: restored state (migrations $applied, event schema $ledger) is within what the target image supports"

  # A restored dump can resurrect a session that was revoked after the backup: none may stay valid.
  out=$(printf 'UPDATE auth_sessions SET revoked_at = now() WHERE revoked_at IS NULL;\n' | psql_stdin) || restore_fail "could not invalidate the restored sessions"
  [[ $(last_line "$out") =~ ^UPDATE\ [0-9]+$ ]] || restore_fail "unexpected answer when invalidating sessions: $out"
  echo "restore: invalidated $(last_line "$out" | cut -d' ' -f2) restored session(s)"
  # The gate: the recovery record is proven (chain, and a head not older than the backup's) and replayed onto the restored
  # database BEFORE the marker is cleared; any failure keeps the marker and exits non-zero.
  restore_recovery_gate "$dir" "$expected_head" "$import" "$diag" "$target_migrations"
  # An imported record proves nothing about restrictions after the backup: refused unless explicitly accepted.
  restore_cutoff_decision "$import" "$accept" "$expected_head"
  restore_marker_clear || die "the restore succeeded but the incomplete-restore marker $(restore_marker_path) could not be removed; remove it by hand"
  echo "restore complete: no serving process was started; reopen only through scripts/pilot-release.sh promote"
  echo "restore: every restored session is revoked, serving is not started, and the recovery record was replayed up to head $GATE_HEAD with nothing pending (confirmed head $GATE_CONFIRMED)."
  if ((import)); then
    echo "WARNING: the record store was filled FROM THIS BACKUP (--import-record --accept-unproven-cutoff), so it ends at the backup's own head $expected_head. Restrictions (withdrawals, member removals, scope reductions) made AFTER the backup are NOT in it, were NOT re-applied and are NOT recoverable; you accepted that (recorded in $(cutoff_accept_path), shown by scripts/pilot-release.sh status). Do not reopen to participants before you have re-applied them from your own record of changes (docs/pilot-operations.md, Recovery record)."
  else
    echo "NOTE: the replay is authoritative only if the record store used here is the one the pilot wrote to: every restricting command was acknowledged there before it committed, so nothing it recorded after the backup's head $expected_head is missing; a copy or another store gives no such guarantee beyond its own head ($GATE_HEAD). Compare that head with the last head you saw. An effect recorded for a command that then failed to commit may have been applied although it never happened (the safe direction). Reopen only through scripts/pilot-release.sh promote (docs/pilot-operations.md, Recovery record)."
  fi
}

# restore_cutoff_decision <import 0|1> <accept 0|1> <backup head>: after --import-record the record and the expected head both
# come from the backup itself, so nothing proves what happened after it. Without --accept-unproven-cutoff the restore ends
# here with the marker kept (exit 1); with it, the acceptance is written to the state dir. A normal restore passes.
restore_cutoff_decision() {
  local import=$1 accept=$2 head=$3
  ((import)) || return 0
  if ((!accept)); then
    echo "pilot-backup: THE RESTORE IS NOT ACCEPTED: --import-record rebuilt the record store from this backup, so the record ends at the backup's own head $head and proves nothing about restrictions made after it (withdrawals, removals). The database was restored and the record replayed up to that head, but $(restore_marker_path) stays and blocks promote, rollback and service starts. Do NOT reopen this instance. If you accept that restrictions made after the backup are NOT recoverable, redo the restore in a fresh project (drop its database, empty the target bucket AND the recovery record store) with --import-record --accept-unproven-cutoff (docs/pilot-operations.md, Recovery record)." >&2
    exit 1
  fi
  ( umask 077; printf 'project=%s\nbackup_head=%s\naccepted=%s\nnote=restrictions after the backup are NOT recoverable\n' "${COMPOSE_PROJECT_NAME:-default}" "$head" "$(date -u +%Y-%m-%dT%H:%M:%SZ)" > "$(cutoff_accept_path)" ) \
    || die "could not record the acceptance in $(cutoff_accept_path); the marker stays"
  chmod 0600 "$(cutoff_accept_path)"
}

# restore_recovery_fail <step> [detail]: a failed recovery step of a restore (RC_EXIT and RC_OUT hold the CLI's answer).
# The database and the bucket are restored, but the cutoff was not proven or the replay is incomplete: the marker stays.
restore_recovery_fail() {
  local step=$1 detail=${2:-} hint
  echo "pilot-backup: $step FAILED: $(recovery_exit_class "$RC_EXIT") (exit $RC_EXIT): ${detail:-$(last_line "$RC_OUT")}" >&2
  case $RC_EXIT in
    0) hint="the command exited 0 but its answer is not one this restore can rely on; an image built before the acceptance proofs of 8.14 is not accepted: restore with a current image" ;;
    10) hint="the recovery record is not configured here: set the IDEAPOT_RECOVERY_S3_* variables of the record store" ;;
    11) hint="the record store holds no initialised record; if the store was lost, redo the restore in a fresh project with --import-record (it covers only what the backup exported)" ;;
    12 | 13) hint="the record in the store is damaged or discontinuous; do not reopen (docs/pilot-operations.md, Recovery record)" ;;
    14) hint="the record is older than, or has forked from, the head in the backup manifest; this is not the store the pilot wrote to, or recent segments are lost" ;;
    15) hint="the record store is unreachable or timed out; make it reachable and redo the restore" ;;
    16 | 17) hint="effects of the record are not (all) applied to the restored database" ;;
    18) hint="the record store is not empty, or the exported record of the backup is invalid" ;;
    *) hint="unexpected failure of the recovery command" ;;
  esac
  echo "pilot-backup: THE RESTORE IS INCOMPLETE: the database and objects were restored but the recovery record was NOT proven and replayed, so access withdrawn after the backup may still be granted. $(restore_marker_path) stays and blocks promote, rollback and service starts through the release script. Do NOT reopen this instance. ($hint) To retry: drop this project's database (docker compose down -v for this project only) AND empty the target bucket ${IDEAPOT_S3_BUCKET:-}, then run restore again (omit --import-record when the store already holds the record)." >&2
  exit 1
}

# restore_migrate <target-migrations> <diagnostic-image>: migrates the isolated restored database with the selected image
# (`app /app/cli migrate`, idempotent for a current database) and reads the level back: it must be the image's own
# (`migrations_applied_max` equal to <target-migrations>). Any failure exits through restore_fail (the marker stays; the
# database may be partly migrated, so it is dropped and the restore redone).
restore_migrate() {
  local target=$1 diag=$2 state applied
  echo "restore: migrating the restored database with the target image"
  pcompose "$CTX_IMAGE" "$CTX_CONFIG" run --rm --no-deps -T app /app/cli migrate \
    || restore_fail "the migration of the restored database with the target image failed; the database may be partly migrated: drop it and redo the restore. Nothing was replayed and no service was started"
  state=$(live_db_state "$diag") || restore_fail "could not read the restored database state after the migration with $diag; nothing was replayed"
  applied=$(json_int "$state" migrations_applied_max) || restore_fail "unexpected db-state output after the migration: $state; nothing was replayed"
  ((10#$applied == 10#$target)) || restore_fail "after the migration the restored database is at migration $applied, not at the target image's $target; nothing was replayed"
  echo "restore: migrated the restored database to migration $applied with the target image"
}

# restore_recovery_gate <backup-dir> <expected-head> <import 0|1> <diagnostic-image> <target-migrations>: with the
# restored database in place and the marker still present: optionally import the backup's record into the empty store;
# prove with the read-only, database-free `recovery-check --expected-head` that the selected image reports acceptance
# proofs (its ok line carries `unproven=`; an image built before 8.14 prints none and would apply an unaccepted request
# as accepted); migrate the restored database with that image (restore_migrate: the replay needs the current schema);
# only then replay (`recovery-apply`, which checks the chain and the head first) and require nothing pending with a
# second read-only check. Any failure exits through restore_recovery_fail or restore_fail, never reaching
# `recovery-apply` after a failed proof or migration. Sets GATE_HEAD, GATE_APPLY and GATE_CHECK.
GATE_HEAD= GATE_APPLY= GATE_CHECK= GATE_CONFIRMED=
restore_recovery_gate() {
  local dir=$1 head=$2 import=$3 diag=$4 target=$5 line proof
  if ((import)); then
    echo "restore: importing the backup's recovery record into the empty record store"
    recovery_cli "$CTX_IMAGE" "$CTX_CONFIG" -v "$dir/recovery-record:/recovery-in:ro" -- recovery-import --from /recovery-in
    ((RC_EXIT == 0)) || restore_recovery_fail recovery-import
    line=$(recovery_ok_line recovery-import "$RC_OUT") || restore_recovery_fail recovery-import "unexpected output: $(last_line "$RC_OUT")"
    echo "restore: $line"
  fi
  echo "restore: checking that the selected image reports acceptance proofs (read-only, no database)"
  recovery_cli "$CTX_IMAGE" "$CTX_CONFIG" -- recovery-check --expected-head "$head"
  ((RC_EXIT == 0)) || restore_recovery_fail recovery-check
  line=$(recovery_ok_line recovery-check "$RC_OUT") || restore_recovery_fail recovery-check "unexpected output: $(last_line "$RC_OUT")"
  proof=$(recovery_field "$line" unproven) && [[ $proof =~ ^([0-9]+|na)$ ]] \
    || restore_recovery_fail recovery-check "the selected image does not report acceptance proofs (no \`unproven\` value in: $line); images built before 8.14 treat an unaccepted deletion request as accepted: restore with a current image"
  restore_migrate "$target" "$diag"
  echo "restore: replaying the recovery record up to its head (expected at least $head)"
  recovery_cli "$CTX_IMAGE" "$CTX_CONFIG" -- recovery-apply --expected-head "$head"
  ((RC_EXIT == 0)) || restore_recovery_fail recovery-apply
  GATE_APPLY=$(recovery_ok_line recovery-apply "$RC_OUT") || restore_recovery_fail recovery-apply "unexpected output: $(last_line "$RC_OUT")"
  GATE_HEAD=$(recovery_field "$GATE_APPLY" head) && valid_head "$GATE_HEAD" || restore_recovery_fail recovery-apply "no valid head in: $GATE_APPLY"
  echo "restore: $GATE_APPLY"
  recovery_cli "$CTX_IMAGE" "$CTX_CONFIG" -- recovery-check --with-db --require-applied --expected-head "$GATE_HEAD"
  ((RC_EXIT == 0)) || restore_recovery_fail recovery-check
  GATE_CHECK=$(recovery_ok_line recovery-check "$RC_OUT") || restore_recovery_fail recovery-check "unexpected output: $(last_line "$RC_OUT")"
  GATE_CONFIRMED=$(recovery_field "$GATE_CHECK" head) || restore_recovery_fail recovery-check "no head in: $GATE_CHECK"
  [[ $GATE_CONFIRMED == "$GATE_HEAD" ]] || restore_recovery_fail recovery-check "the confirmed head $GATE_CONFIRMED differs from the replayed head $GATE_HEAD"
  echo "restore: $GATE_CHECK"
  echo "restore: confirmed head $GATE_CONFIRMED"
}

# ---------------------------------------------------------------------------------------------------------------------
# Self-test
# ---------------------------------------------------------------------------------------------------------------------

# manifest_selftest <dir>: returns the number of the first failing step (every command is checked explicitly: this runs
# on the left of `||`, where errexit is off).
manifest_selftest() {
  local dir=$1 listing rhead
  rhead=1:$(printf 'a%.0s' {1..64})
  mkdir -p "$dir/objects/a/b" "$dir/recovery-record" || return 1
  : > "$dir/.ideapot-backup" || return 1
  printf 'dump' > "$dir/db.dump" || return 1
  printf 'one' > "$dir/objects/a/b/k1" || return 1
  printf 'two' > "$dir/objects/k2" || return 1
  printf 'seg0' > "$dir/recovery-record/00000000000000000000.seg" || return 1
  printf 'seg1' > "$dir/recovery-record/00000000000000000001.seg" || return 1
  RECOVERY_HEAD=$rhead RELEASE_JSON=null DB_STATE_JSON='{"migrations_applied_max":19,"ledger_event_schema_max":2}' node "$MANIFEST_TOOL" create "$dir" scheduled > /dev/null || return 2
  node "$MANIFEST_TOOL" verify "$dir" > /dev/null || return 3
  [[ $(node "$MANIFEST_TOOL" kind "$dir") == scheduled && $(node "$MANIFEST_TOOL" db-state "$dir") == "19 2" ]] || return 4
  [[ $(stat -c %a "$dir/manifest.json") == 600 ]] || return 5
  listing='[{"Path":"a/b/k1","Size":3,"IsDir":false},{"Path":"k2","Size":3,"IsDir":false}]'
  printf '%s' "$listing" | node "$MANIFEST_TOOL" compare-listing "$dir" > /dev/null || return 6
  if printf '[{"Path":"k2","Size":3}]' | node "$MANIFEST_TOOL" compare-listing "$dir" 2> /dev/null; then return 11; fi
  if printf '[{"Path":"a/b/k1","Size":3},{"Path":"k2","Size":3},{"Path":"x","Size":1}]' | node "$MANIFEST_TOOL" compare-listing "$dir" 2> /dev/null; then return 12; fi
  if printf '[{"Path":"a/b/k1","Size":4},{"Path":"k2","Size":3}]' | node "$MANIFEST_TOOL" compare-listing "$dir" 2> /dev/null; then return 13; fi
  printf 'ONE' > "$dir/objects/a/b/k1" || return 1
  if node "$MANIFEST_TOOL" verify "$dir" 2> /dev/null; then return 14; fi
  printf 'one' > "$dir/objects/a/b/k1" || return 1
  node "$MANIFEST_TOOL" verify "$dir" > /dev/null || return 7
  printf 'x' > "$dir/objects/extra" || return 1
  if node "$MANIFEST_TOOL" verify "$dir" 2> /dev/null; then return 15; fi
  rm "$dir/objects/extra" "$dir/objects/k2" || return 1
  if node "$MANIFEST_TOOL" verify "$dir" 2> /dev/null; then return 16; fi
  printf 'two' > "$dir/objects/k2" || return 1
  printf 'dumB' > "$dir/db.dump" || return 1
  if node "$MANIFEST_TOOL" verify "$dir" 2> /dev/null; then return 17; fi
  printf 'dump' > "$dir/db.dump" || return 1
  node "$MANIFEST_TOOL" verify "$dir" > /dev/null || return 7
  # No symbolic link anywhere in the set.
  mv "$dir/objects/k2" "$dir/objects/k2.real" && ln -s k2.real "$dir/objects/k2" || return 1
  if node "$MANIFEST_TOOL" verify "$dir" 2> /dev/null; then return 21; fi
  rm "$dir/objects/k2" && mv "$dir/objects/k2.real" "$dir/objects/k2" || return 1
  mv "$dir/objects" "$dir/objects.real" && ln -s objects.real "$dir/objects" || return 1
  if node "$MANIFEST_TOOL" verify "$dir" 2> /dev/null; then return 22; fi
  rm "$dir/objects" && mv "$dir/objects.real" "$dir/objects" || return 1
  mv "$dir/.ideapot-backup" "$dir/marker.real" && ln -s marker.real "$dir/.ideapot-backup" || return 1
  if node "$MANIFEST_TOOL" verify "$dir" 2> /dev/null; then return 23; fi
  rm "$dir/.ideapot-backup" && mv "$dir/marker.real" "$dir/.ideapot-backup" || return 1
  node "$MANIFEST_TOOL" verify "$dir" > /dev/null || return 7
  # The recovery record copy: covered by the digests, named by the head, and the head is mandatory for a new manifest.
  [[ $(node "$MANIFEST_TOOL" recovery-head "$dir") == "$rhead" ]] || return 31
  printf 'x' >> "$dir/recovery-record/00000000000000000001.seg" || return 1
  if node "$MANIFEST_TOOL" verify "$dir" 2> /dev/null; then return 32; fi
  printf 'seg1' > "$dir/recovery-record/00000000000000000001.seg" || return 1
  node "$MANIFEST_TOOL" verify "$dir" > /dev/null || return 7
  mv "$dir/recovery-record/00000000000000000001.seg" "$dir/seg1.keep" || return 1
  if node "$MANIFEST_TOOL" verify "$dir" 2> /dev/null; then return 33; fi
  mv "$dir/seg1.keep" "$dir/recovery-record/00000000000000000001.seg" || return 1
  printf 'y' > "$dir/recovery-record/00000000000000000002.seg" || return 1
  if node "$MANIFEST_TOOL" verify "$dir" 2> /dev/null; then return 34; fi
  rm "$dir/recovery-record/00000000000000000002.seg" || return 1
  printf 'z' > "$dir/recovery-record/stray.txt" || return 1
  if node "$MANIFEST_TOOL" verify "$dir" 2> /dev/null; then return 35; fi
  rm "$dir/recovery-record/stray.txt" || return 1
  mv "$dir/recovery-record" "$dir/recovery-record.real" && ln -s recovery-record.real "$dir/recovery-record" || return 1
  if node "$MANIFEST_TOOL" verify "$dir" 2> /dev/null; then return 36; fi
  rm "$dir/recovery-record" && mv "$dir/recovery-record.real" "$dir/recovery-record" || return 1
  node "$MANIFEST_TOOL" verify "$dir" > /dev/null || return 7
  if RELEASE_JSON=null DB_STATE_JSON='{"migrations_applied_max":19,"ledger_event_schema_max":2}' node "$MANIFEST_TOOL" create "$dir" scheduled > /dev/null 2>&1; then return 37; fi
  if RECOVERY_HEAD=1:abc RELEASE_JSON=null DB_STATE_JSON='{"migrations_applied_max":19,"ledger_event_schema_max":2}' node "$MANIFEST_TOOL" create "$dir" scheduled > /dev/null 2>&1; then return 38; fi
  # A version 1 manifest (before 13.18) still verifies, but it has no head to restore against.
  cp "$dir/manifest.json" "$dir/manifest.v2" || return 1
  node -e 'const f = process.argv[1] + "/manifest.json"; const fs = require("node:fs"); const m = JSON.parse(fs.readFileSync(f, "utf8")); m.version = 1; delete m.recovery_head; delete m.recovery_record; fs.writeFileSync(f, JSON.stringify(m));' "$dir" || return 1
  mv "$dir/recovery-record" "$dir/recovery-record.away" || return 1
  node "$MANIFEST_TOOL" verify "$dir" > /dev/null || return 39
  if node "$MANIFEST_TOOL" recovery-head "$dir" > /dev/null 2>&1; then return 40; fi
  mv "$dir/recovery-record.away" "$dir/recovery-record" || return 1
  if node "$MANIFEST_TOOL" verify "$dir" 2> /dev/null; then return 29; fi
  mv "$dir/manifest.v2" "$dir/manifest.json" || return 1
  # Version 2 without a head is refused.
  cp "$dir/manifest.json" "$dir/manifest.keep" || return 1
  node -e 'const f = process.argv[1] + "/manifest.json"; const fs = require("node:fs"); const m = JSON.parse(fs.readFileSync(f, "utf8")); delete m.recovery_head; fs.writeFileSync(f, JSON.stringify(m));' "$dir" || return 1
  if node "$MANIFEST_TOOL" verify "$dir" 2> /dev/null; then return 28; fi
  mv "$dir/manifest.keep" "$dir/manifest.json" || return 1
  node "$MANIFEST_TOOL" verify "$dir" > /dev/null || return 7
  # The database state is mandatory, when writing and when reading.
  if RECOVERY_HEAD=$rhead RELEASE_JSON=null DB_STATE_JSON=null node "$MANIFEST_TOOL" create "$dir" scheduled > /dev/null 2>&1; then return 24; fi
  if RECOVERY_HEAD=$rhead RELEASE_JSON=null DB_STATE_JSON='{"migrations_applied_max":"19","ledger_event_schema_max":2}' node "$MANIFEST_TOOL" create "$dir" scheduled > /dev/null 2>&1; then return 25; fi
  node -e 'const f = process.argv[1] + "/manifest.json"; const fs = require("node:fs"); const m = JSON.parse(fs.readFileSync(f, "utf8")); delete m.db_state.ledger_event_schema_max; fs.writeFileSync(f, JSON.stringify(m));' "$dir" || return 1
  if node "$MANIFEST_TOOL" verify "$dir" 2> /dev/null; then return 26; fi
  if node "$MANIFEST_TOOL" db-state "$dir" > /dev/null 2>&1; then return 27; fi
  return 0
}

# gate_selftest <dir>: the recovery paths of `backup` (check, export) and `restore` (import, apply, check) against a
# scripted fake `docker` (a shell function shadows the binary; the real one is never called). Returns the number of the
# first failing step. Every scenario runs in a subshell because the failure paths exit.
gate_selftest() {
  # The fake docker reads fake_head, never `head`: bash scoping is dynamic, so the `local head` of the functions under test
  # (backup_recovery_step, restore_recovery_gate) would shadow it.
  local dir=$1 head other out rc log fake_head rc_class v
  head=7:$(printf 'b%.0s' {1..64})
  fake_head=$head
  other=7:$(printf 'c%.0s' {1..64})
  # The fixture variables are this function's own: a caller's FAKE_* must not change a scenario.
  for v in $(compgen -v FAKE_); do unset "$v"; done
  mkdir -p "$dir/gate/bk/recovery-record" "$dir/gate/tmp" || return 1
  FAKE_LOG=$dir/gate/fake.log
  docker() {
    printf '%s\n' "$*" >> "$FAKE_LOG"
    case "$*" in
      # The backup's pre-check settlement of committed deletion requests (8.29): exit 16 is "unresolved", not a failure.
      *"/app/cli recovery-resolve"*) printf '%s\n' "${FAKE_RESOLVE_OUT-recovery-resolve: ok accepted=0 rejected=0 unresolved=0}"; return "${FAKE_RESOLVE_RC:-0}" ;;
      *"/app/cli recovery-import"*) printf '%s\n' "${FAKE_IMPORT_OUT-recovery-import: ok head=$fake_head}"; return "${FAKE_IMPORT_RC:-0}" ;;
      *"/app/cli recovery-apply"*) printf '%s\n' "${FAKE_APPLY_OUT-recovery-apply: ok head=$fake_head applied=1 skipped=0 noop=0}"; return "${FAKE_APPLY_RC:-0}" ;;
      # Three kinds of recovery-check: the restore gate's (`--with-db --require-applied`) and the backup's first, plain call
      # share FAKE_CHECK_*; the backup's `--with-db` call reads FAKE_PREFLIGHT_*. Without a database the CLI prints `na`.
      *"/app/cli recovery-check"*"--require-applied"*) printf '%s\n' "${FAKE_CHECK_OUT-recovery-check: ok head=$fake_head segments=3 effects=2 pending=0 unproven=0}"; return "${FAKE_CHECK_RC:-0}" ;;
      *"/app/cli recovery-check"*"--with-db"*) printf '%s\n' "${FAKE_PREFLIGHT_OUT-recovery-check: ok head=$fake_head segments=3 effects=2 pending=0 unproven=0}"; return "${FAKE_PREFLIGHT_RC:-0}" ;;
      # The restore gate's capability probe (8.25): the database-free check of the record (`--expected-head`, neither
      # `--with-db` nor `--require-applied`). An image built before 8.14 prints no `unproven=` field.
      *"/app/cli recovery-check"*"--expected-head"*) printf '%s\n' "${FAKE_PROBE_OUT-recovery-check: ok head=$fake_head segments=3 effects=2 pending=na unproven=na}"; return "${FAKE_PROBE_RC:-0}" ;;
      # After a `recovery-resolve` the plain check may report another head (FAKE_POST_CHECK_OUT): the settlement appended.
      *"/app/cli recovery-check"*)
        if [[ -n ${FAKE_POST_CHECK_OUT+x} ]] && grep -q -F '/app/cli recovery-resolve' "$FAKE_LOG"; then
          printf '%s\n' "$FAKE_POST_CHECK_OUT"; return "${FAKE_CHECK_RC:-0}"
        fi
        printf '%s\n' "${FAKE_CHECK_OUT-recovery-check: ok head=$fake_head segments=3 effects=2 pending=na unproven=na}"; return "${FAKE_CHECK_RC:-0}" ;;
      *"/app/cli recovery-export"*) printf '%s\n' "${FAKE_EXPORT_OUT-recovery-export: ok head=$fake_head segments=8}"; return "${FAKE_EXPORT_RC:-0}" ;;
      # The restore's migration of the isolated database with the selected image, and the read-back of its level.
      *"/app/cli migrate"*) printf '%s\n' "${FAKE_MIGRATE_OUT-}"; return "${FAKE_MIGRATE_RC:-0}" ;;
      *"/app/cli db-state"*) printf '%s\n' "${FAKE_DBSTATE_OUT-{\"backend\":\"pg\",\"migrations_applied_max\":${FAKE_APPLIED_AFTER:-23},\"migrations_applied_count\":23,\"ledger_event_schema_max\":2\}}"; return "${FAKE_DBSTATE_RC:-0}" ;;
    esac
    return 0
  }
  # gate_scenario <import 0|1> [VAR=value...]: the restore gate with the marker begun; sets out, rc and log.
  gate_scenario() {
    local import=$1
    shift
    : > "$FAKE_LOG"
    rc=0
    out=$(
      (
        export IDEAPOT_PILOT_STATE_DIR=$dir/gate/st COMPOSE_PROJECT_NAME=gate IDEAPOT_S3_BUCKET=bucket "$@"
        CTX_IMAGE=sha256:img CTX_CONFIG=$dir/gate/cfg
        rm -rf -- "$IDEAPOT_PILOT_STATE_DIR"
        restore_marker_begin "$dir/gate/bk" || exit 90
        restore_recovery_gate "$dir/gate/bk" "$head" "$import" diag-image 23
        [[ -e $(restore_marker_path) ]] || exit 91
        echo GATE-RETURNED
      ) 2>&1
    ) || rc=$?
    log=$(cat "$FAKE_LOG")
  }
  # first_line <pattern>: the number of the first line of the call log that contains the fixed string.
  # A call that never happened gives a number no real line reaches, so an order check that needs it cannot pass.
  first_line() {
    local n
    n=$(grep -n -F -m 1 -- "$1" <<< "$log" | cut -d: -f1)
    printf '%s' "${n:-999999}"
  }
  # backup_scenario <accept 0|1> [VAR=value...]: the backup's checks and export; sets out, rc and log.
  backup_scenario() {
    local accept=$1
    shift
    : > "$FAKE_LOG"
    rm -rf -- "$dir/gate/tmp/recovery-record"
    rc=0
    out=$(
      (
        export IDEAPOT_PILOT_STATE_DIR=$dir/gate/st "$@"
        ACCEPT_UNPROVEN=$accept
        CTX_IMAGE=sha256:img CTX_CONFIG=$dir/gate/cfg
        backup_recovery_step "$dir/gate/tmp"
        echo "HEAD $BK_RECOVERY_HEAD"
      ) 2>&1
    ) || rc=$?
    log=$(cat "$FAKE_LOG")
  }

  # Restore, clean record: apply, then the final check; the marker is the caller's to clear.
  gate_scenario 0
  [[ $rc == 0 && $out == *GATE-RETURNED* && $log != *recovery-import* ]] || return 41
  [[ $log == *"recovery-apply --expected-head $head"* && $log == *"recovery-check --with-db --require-applied --expected-head $head"* ]] || return 42
  [[ $(grep -n 'recovery-apply' <<< "$log" | head -n 1 | cut -d: -f1) -lt $(grep -n -e '--require-applied' <<< "$log" | head -n 1 | cut -d: -f1) ]] || return 43
  # A failing replay (stale record) keeps the marker, names the class and the exit code, and never reaches the final check.
  gate_scenario 0 FAKE_APPLY_RC=14 'FAKE_APPLY_OUT=recovery-apply: FAIL stale: store head is older than expected'
  [[ $rc == 1 && $out == *"stale-or-forked"* && $out == *"exit 14"* && $out == *"INCOMPLETE"* && $out != *GATE-RETURNED* && $log != *--require-applied* ]] || return 44
  [[ -e $dir/gate/st/restore-incomplete ]] || return 45
  # Every other class is named, and a failure of the final check (pending effects) refuses too.
  gate_scenario 0 FAKE_APPLY_RC=12 'FAKE_APPLY_OUT=recovery-apply: FAIL corrupt: digest'
  [[ $rc == 1 && $out == *"corrupt (exit 12)"* ]] || return 46
  gate_scenario 0 FAKE_APPLY_RC=11 'FAKE_APPLY_OUT=recovery-apply: FAIL missing: not initialised'
  [[ $rc == 1 && $out == *"missing (exit 11)"* && $out == *"--import-record"* ]] || return 47
  gate_scenario 0 FAKE_CHECK_RC=16 'FAKE_CHECK_OUT=recovery-check: FAIL unapplied: 2 effect(s) pending'
  [[ $rc == 1 && $out == *"unapplied-effects (exit 16)"* && $out != *GATE-RETURNED* && -e $dir/gate/st/restore-incomplete ]] || return 48
  gate_scenario 0 FAKE_APPLY_OUT=garbage
  [[ $rc == 1 && $out == *"unexpected"* && $out != *GATE-RETURNED* ]] || return 49
  # --import-record: the import comes first, from the backup's directory mounted read-only; a rejected import stops the restore.
  gate_scenario 1
  [[ $rc == 0 && $log == *"/app/cli recovery-import --from /recovery-in"* && $log == *"/recovery-in:ro"* ]] || return 50
  [[ $(grep -n 'recovery-import' <<< "$log" | head -n 1 | cut -d: -f1) -lt $(grep -n 'recovery-apply' <<< "$log" | head -n 1 | cut -d: -f1) ]] || return 51
  gate_scenario 1 FAKE_IMPORT_RC=18 'FAKE_IMPORT_OUT=recovery-import: FAIL import-rejected: the record store is not empty'
  [[ $rc == 1 && $out == *"import-rejected (exit 18)"* && $log != *recovery-apply* && -e $dir/gate/st/restore-incomplete ]] || return 52

  # Backup: the plain check comes first, then the check against the database, then the export; all must agree on the head,
  # and any failure aborts.
  backup_scenario 0
  [[ $rc == 0 && $out == *"HEAD $head"* && -d $dir/gate/tmp/recovery-record && $out != *WARNING* ]] || return 61
  [[ $(grep -n 'recovery-check' <<< "$log" | head -n 1 | cut -d: -f1) -lt $(grep -n 'recovery-check --with-db' <<< "$log" | head -n 1 | cut -d: -f1) ]] || return 62
  [[ $(grep -n 'recovery-check --with-db' <<< "$log" | head -n 1 | cut -d: -f1) -lt $(grep -n 'recovery-export' <<< "$log" | head -n 1 | cut -d: -f1) ]] || return 62
  [[ $(grep -c 'recovery-check' <<< "$log") == 3 && $log == *"recovery-export --out /recovery-out"* ]] || return 63
  backup_scenario 0 FAKE_CHECK_RC=11 'FAKE_CHECK_OUT=recovery-check: FAIL missing: the record is not initialised'
  [[ $rc == 1 && $out == *"missing"* && $out == *"exit 11"* && $out == *"nothing was kept"* && $log != *recovery-export* && $log != *"--with-db"* ]] || return 64
  backup_scenario 0 FAKE_CHECK_RC=12 'FAKE_CHECK_OUT=recovery-check: FAIL corrupt: bad digest'
  [[ $rc == 1 && $out == *"corrupt"* && $log != *recovery-export* ]] || return 65
  backup_scenario 0 "FAKE_EXPORT_OUT=recovery-export: ok head=$other segments=8"
  [[ $rc == 1 && $out == *"changed between"* ]] || return 66
  backup_scenario 0 FAKE_EXPORT_RC=15 'FAKE_EXPORT_OUT=recovery-export: FAIL store-unavailable: timeout'
  [[ $rc == 1 && $out == *"store-unavailable"* ]] || return 67
  backup_scenario 0 FAKE_CHECK_OUT=garbage
  [[ $rc == 1 && $out == *"unexpected recovery-check output"* ]] || return 68
  # Unproven deletion requests (8.15): the backup is refused before the export, naming recovery-resolve, the count and the
  # option; the clean record passes with and without the option, the option adds no output then.
  backup_scenario 0 "FAKE_PREFLIGHT_OUT=recovery-check: ok head=$head segments=3 effects=2 pending=2 unproven=2"
  [[ $rc == 1 && $out == *"recovery-resolve"* && $out == *"2 deletion request"* && $out == *"--accept-unproven-deletions"* \
    && $out == *"nothing was kept"* && $log != *recovery-export* && $out != *"HEAD "* ]] || return 81
  # The boundary: a single unproven request is refused as well (a rule that tolerates one must not pass).
  backup_scenario 0 "FAKE_PREFLIGHT_OUT=recovery-check: ok head=$head segments=3 effects=2 pending=1 unproven=1"
  [[ $rc == 1 && $out == *"recovery-resolve"* && $out == *"1 deletion request"* && $out == *"--accept-unproven-deletions"* \
    && $log != *recovery-export* && $out != *"HEAD "* ]] || return 91
  backup_scenario 1
  [[ $rc == 0 && $out == *"HEAD $head"* && $out != *WARNING* && $log == *"recovery-export --out /recovery-out"* ]] || return 82
  # The option lifts only a normally read unproven count: it continues with a warning that names the count and the restore.
  backup_scenario 1 "FAKE_PREFLIGHT_OUT=recovery-check: ok head=$head segments=3 effects=2 pending=2 unproven=2"
  [[ $rc == 0 && $out == *"WARNING: 2 deletion request"* && $out == *"recovery-resolve"* && $out == *"HEAD $head"* \
    && $log == *"recovery-export --out /recovery-out"* ]] || return 83
  # It never lifts a failing check (any class), a malformed or non-numeric line, a head that differs or a damaged record.
  for rc_class in 1 2 11 12 13 14 15 16 17 18 125; do
    backup_scenario 1 "FAKE_PREFLIGHT_RC=$rc_class" "FAKE_PREFLIGHT_OUT=recovery-check: FAIL x: unproven=2"
    [[ $rc == 1 && $out == *"exit $rc_class"* && $out == *"nothing was kept"* && $log != *recovery-export* && $out != *"HEAD "* ]] || return 84
  done
  backup_scenario 1 "FAKE_PREFLIGHT_OUT=recovery-check: ok head=$head segments=3 effects=2 pending=na unproven=na"
  [[ $rc == 1 && $out == *"unexpected recovery-check --with-db output"* && $log != *recovery-export* ]] || return 85
  backup_scenario 1 "FAKE_PREFLIGHT_OUT=recovery-check: ok head=$head segments=3 effects=2 pending=2 unproven=-1"
  [[ $rc == 1 && $out == *"unexpected recovery-check --with-db output"* && $log != *recovery-export* ]] || return 86
  backup_scenario 1 "FAKE_PREFLIGHT_OUT=recovery-check: ok head=$head segments=3 effects=2 pending=2"
  [[ $rc == 1 && $out == *"unexpected recovery-check --with-db output"* && $log != *recovery-export* ]] || return 87
  backup_scenario 1 "FAKE_PREFLIGHT_OUT=recovery-check: ok head=$other segments=3 effects=2 pending=2 unproven=2"
  [[ $rc == 1 && $out == *"changed between"* && $log != *recovery-export* ]] || return 88
  backup_scenario 1 FAKE_PREFLIGHT_OUT=garbage
  [[ $rc == 1 && $out == *"unexpected recovery-check --with-db output"* && $log != *recovery-export* ]] || return 89
  # The option does not bypass the first check (a damaged record stops there, before the database is read).
  backup_scenario 1 FAKE_CHECK_RC=12 'FAKE_CHECK_OUT=recovery-check: FAIL corrupt: bad digest'
  [[ $rc == 1 && $out == *"corrupt"* && $log != *"--with-db"* && $log != *recovery-export* ]] || return 90
  # The final check runs against the head recovery-apply reported, and the head it confirms is reported.
  gate_scenario 0 "FAKE_APPLY_OUT=recovery-apply: ok head=$other applied=1 skipped=0 noop=0" "FAKE_CHECK_OUT=recovery-check: ok head=$other segments=3 effects=2 pending=0"
  [[ $rc == 0 && $log == *"recovery-check --with-db --require-applied --expected-head $other"* && $out == *"confirmed head $other"* ]] || return 71
  gate_scenario 0 "FAKE_CHECK_OUT=recovery-check: ok head=$other segments=3 effects=2 pending=0"
  [[ $rc == 1 && $out == *"differs"* && $out != *GATE-RETURNED* ]] || return 72
  # The recorded floor (release record) is passed to the backup's check; a malformed one aborts.
  mkdir -p "$dir/gate/st" && printf '{"current":"r1","releases":{"r1":{}},"recovery_floor":"%s"}' "$head" > "$dir/gate/st/releases.json" || return 1
  backup_scenario 0
  [[ $rc == 0 && $log == *"recovery-check --expected-head $head"* && $log == *"recovery-check --with-db --expected-head $head"* ]] || return 73
  printf '{"current":"r1","releases":{"r1":{}},"recovery_floor":"junk"}' > "$dir/gate/st/releases.json" || return 1
  backup_scenario 0
  [[ $rc == 1 && $out == *"recovery_floor"* && $log != *recovery-export* ]] || return 74
  rm -f "$dir/gate/st/releases.json"
  # Restore (8.25): before anything is replayed the selected image proves that it reports acceptance proofs (`unproven=`
  # in the read-only probe), then the restored database is migrated with that image and its level is read back.
  # The order of a proof-aware image, a current dump: probe, migrate, db-state, apply, final check; the marker is the caller's.
  gate_scenario 0
  [[ $rc == 0 && $out == *GATE-RETURNED* && $log == *"recovery-check --expected-head $head"* && $log == *"/app/cli migrate"* && $log == *"/app/cli db-state"* ]] || return 101
  [[ $(first_line 'recovery-check --expected-head') -lt $(first_line '/app/cli migrate') \
    && $(first_line '/app/cli migrate') -lt $(first_line '/app/cli db-state') \
    && $(first_line '/app/cli db-state') -lt $(first_line 'recovery-apply') \
    && $(first_line 'recovery-apply') -lt $(first_line '--require-applied') ]] || return 102
  [[ $(grep -c -F 'recovery-check --expected-head' <<< "$log") == 1 && $(grep -c -F '/app/cli migrate' <<< "$log") == 1 && $(grep -c -F 'recovery-apply' <<< "$log") == 1 \
    && $(grep -c -F -e '--require-applied' <<< "$log") == 1 ]] || return 103
  gate_scenario 1
  [[ $rc == 0 && $out == *GATE-RETURNED* && $log == *recovery-import* && $log == *recovery-apply* ]] || return 104
  [[ $(first_line 'recovery-import') -lt $(first_line 'recovery-check --expected-head') \
    && $(first_line 'recovery-check --expected-head') -lt $(first_line '/app/cli migrate') \
    && $(first_line '/app/cli migrate') -lt $(first_line '/app/cli db-state') \
    && $(first_line '/app/cli db-state') -lt $(first_line 'recovery-apply') ]] || return 105
  # R1: an image that predates acceptance proofs prints no `unproven=`: an unaccepted request would be applied as accepted.
  # The restore is refused with the marker kept, before any migration or replay.
  gate_scenario 0 "FAKE_PROBE_OUT=recovery-check: ok head=$head segments=3 effects=1 pending=na"
  [[ $rc == 1 && $out == *INCOMPLETE* && $out == *unproven* && $out != *GATE-RETURNED* && -e $dir/gate/st/restore-incomplete ]] || return 106
  [[ $log == *"recovery-check --expected-head $head"* && $log != *recovery-apply* && $log != *"/app/cli migrate"* && $log != *--require-applied* ]] || return 107
  gate_scenario 0 FAKE_PROBE_RC=12 'FAKE_PROBE_OUT=recovery-check: FAIL corrupt: bad digest'
  [[ $rc == 1 && $out == *"corrupt (exit 12)"* && $out == *INCOMPLETE* && $out != *GATE-RETURNED* && -e $dir/gate/st/restore-incomplete ]] || return 108
  [[ $log != *recovery-apply* && $log != *"/app/cli migrate"* && $log != *"/app/cli db-state"* ]] || return 109
  gate_scenario 0 FAKE_PROBE_OUT=garbage
  [[ $rc == 1 && $out == *INCOMPLETE* && $out != *GATE-RETURNED* && -e $dir/gate/st/restore-incomplete ]] || return 110
  [[ $log != *recovery-apply* && $log != *"/app/cli migrate"* ]] || return 111
  # The field must be a value (`na` or digits), not merely a key.
  gate_scenario 0 "FAKE_PROBE_OUT=recovery-check: ok head=$head segments=3 effects=2 pending=na unproven="
  [[ $rc == 1 && $out != *GATE-RETURNED* && $log != *recovery-apply* && $log != *"/app/cli migrate"* && -e $dir/gate/st/restore-incomplete ]] || return 112
  # With --import-record the import still comes first (it needs no proof of the image), and apply is still never reached.
  gate_scenario 1 "FAKE_PROBE_OUT=recovery-check: ok head=$head segments=3 effects=1 pending=na"
  [[ $rc == 1 && $out == *INCOMPLETE* && $out == *unproven* && $out != *GATE-RETURNED* && -e $dir/gate/st/restore-incomplete ]] || return 113
  [[ $log == *"recovery-import --from /recovery-in"* && $log != *recovery-apply* && $log != *"/app/cli migrate"* ]] || return 114
  [[ $(first_line 'recovery-import') -lt $(first_line 'recovery-check --expected-head') ]] || return 115
  # R2: a failed migration keeps the marker and nothing is replayed or confirmed.
  gate_scenario 0 FAKE_MIGRATE_RC=1 'FAKE_MIGRATE_OUT=migrate: connection refused'
  [[ $rc == 1 && $out == *INCOMPLETE* && $out != *GATE-RETURNED* && -e $dir/gate/st/restore-incomplete ]] || return 116
  [[ $log == *"/app/cli migrate"* && $log != *recovery-apply* && $log != *--require-applied* && $log != *recovery-import* ]] || return 117
  # The level read back after the migration must be the image's (23 here); another level, or none readable, stops the restore.
  gate_scenario 0 FAKE_APPLIED_AFTER=21
  [[ $rc == 1 && $out == *INCOMPLETE* && $out != *GATE-RETURNED* && -e $dir/gate/st/restore-incomplete ]] || return 118
  [[ $log == *"/app/cli db-state"* && $log != *recovery-apply* && $log != *--require-applied* ]] || return 119
  gate_scenario 0 FAKE_APPLIED_AFTER=24
  [[ $rc == 1 && $out != *GATE-RETURNED* && $log != *recovery-apply* && -e $dir/gate/st/restore-incomplete ]] || return 120
  gate_scenario 0 'FAKE_APPLIED_AFTER="23"'
  [[ $rc == 1 && $out == *INCOMPLETE* && $out != *GATE-RETURNED* && $log != *recovery-apply* && -e $dir/gate/st/restore-incomplete ]] || return 121
  gate_scenario 0 FAKE_DBSTATE_RC=1 'FAKE_DBSTATE_OUT=db-state: connection refused'
  [[ $rc == 1 && $out == *INCOMPLETE* && $out != *GATE-RETURNED* && $log != *recovery-apply* && $log != *--require-applied* && -e $dir/gate/st/restore-incomplete ]] || return 122
  gate_scenario 0 FAKE_DBSTATE_OUT=garbage
  [[ $rc == 1 && $out == *INCOMPLETE* && $out != *GATE-RETURNED* && $log != *recovery-apply* && -e $dir/gate/st/restore-incomplete ]] || return 123
  # 8.29 R4: a commit whose outcome task was lost leaves the record without its acceptance while the live `unproven` is 0,
  # so every backup settles the committed requests against the live database (`recovery-resolve`, acceptance only: never
  # `--writers-stopped`), once, after the first record check (a stale or forked record is refused before anything is
  # appended to it) and before the check against the database and the export, whatever the later `unproven` says.
  backup_scenario 0
  [[ $rc == 0 && $log == *"/app/cli recovery-resolve"* && $log != *"--writers-stopped"* && $log == *recovery-export* ]] || return 130
  [[ $(first_line 'recovery-check') -lt $(first_line 'recovery-resolve') && $(first_line 'recovery-resolve') -lt $(first_line '--with-db') \
    && $(first_line 'recovery-resolve') -lt $(first_line 'recovery-export') ]] || return 131
  [[ $(grep -c -F 'recovery-resolve' <<< "$log") == 1 ]] || return 132
  # The plain check runs again after the settlement (one before, one plus the check against the database after it).
  [[ $(sed -n '1,/recovery-resolve/p' <<< "$log" | grep -c -F 'recovery-check') == 1 \
    && $(sed -n '/recovery-resolve/,$p' <<< "$log" | grep -c -F 'recovery-check') == 2 ]] || return 137
  # The head after the settlement is the one the later steps agree with: the pre-settlement head only validates.
  backup_scenario 0 "FAKE_POST_CHECK_OUT=recovery-check: ok head=$other segments=4 effects=3 pending=na unproven=na" \
    "FAKE_PREFLIGHT_OUT=recovery-check: ok head=$other segments=4 effects=3 pending=0 unproven=0" "FAKE_EXPORT_OUT=recovery-export: ok head=$other segments=9"
  [[ $rc == 0 && $out == *"HEAD $other"* && $log == *recovery-export* ]] || return 138
  backup_scenario 0 "FAKE_POST_CHECK_OUT=recovery-check: ok head=$other segments=4 effects=3 pending=na unproven=na"
  [[ $rc == 1 && $out == *"changed between"* && $log != *recovery-export* ]] || return 139
  # A stale or forked record is refused by the first check, before the settlement can append to it.
  backup_scenario 0 FAKE_CHECK_RC=14 'FAKE_CHECK_OUT=recovery-check: FAIL stale: older than the expected head'
  [[ $rc == 1 && $out == *"exit 14"* && $log != *recovery-resolve* && $log != *recovery-export* ]] || return 140
  # Exit 16 (a request that stays unresolved) is not a failure of the step: it continues into the `unproven` rule and the
  # line it prints is neutral (no FAIL).
  backup_scenario 0 FAKE_RESOLVE_RC=16 'FAKE_RESOLVE_OUT=recovery-resolve: FAIL unapplied: accepted=0 rejected=0 unresolved=1: absent from the live ledger'
  [[ $rc == 0 && $log == *"/app/cli recovery-resolve"* && $log != *"--writers-stopped"* && $log == *recovery-export* && $out == *"HEAD $head"* \
    && $out == *"unresolved=1"* && $out != *FAIL* ]] || return 133
  backup_scenario 0 FAKE_RESOLVE_RC=16 'FAKE_RESOLVE_OUT=recovery-resolve: FAIL unapplied: accepted=0 rejected=0 unresolved=1: absent from the live ledger' \
    "FAKE_PREFLIGHT_OUT=recovery-check: ok head=$head segments=3 effects=2 pending=1 unproven=1"
  [[ $rc == 1 && $log == *"/app/cli recovery-resolve"* && $log != *"--writers-stopped"* && $out == *"1 deletion request"* \
    && $out == *"--accept-unproven-deletions"* && $out == *"nothing was kept"* && $log != *recovery-export* && $out != *"HEAD "* ]] || return 134
  backup_scenario 1 FAKE_RESOLVE_RC=16 'FAKE_RESOLVE_OUT=recovery-resolve: FAIL unapplied: accepted=0 rejected=0 unresolved=1: absent from the live ledger' \
    "FAKE_PREFLIGHT_OUT=recovery-check: ok head=$head segments=3 effects=2 pending=1 unproven=1"
  [[ $rc == 0 && $log == *"/app/cli recovery-resolve"* && $log != *"--writers-stopped"* && $out == *"WARNING: 1 deletion request"* \
    && $log == *recovery-export* ]] || return 135
  # Any other exit of the settlement aborts with nothing kept (of the backup set), after the one record check and before
  # the check against the database or the export.
  for rc_class in 1 2 11 12 13 14 15 17 18 125; do
    backup_scenario 1 "FAKE_RESOLVE_RC=$rc_class" 'FAKE_RESOLVE_OUT=recovery-resolve: FAIL x: y'
    [[ $rc == 1 && $out == *"exit $rc_class"* && $out == *"nothing was kept"* && $log == *"/app/cli recovery-resolve"* \
      && $(grep -c -F 'recovery-check' <<< "$log") == 1 && $log != *"--with-db"* && $log != *recovery-export* && $out != *"HEAD "* ]] || return 136
  done
  unset -f docker gate_scenario backup_scenario first_line
  return 0
}

self_test() {
  local dir rc image args
  # The prerequisites first, so that a missing one fails loudly before any temporary file exists.
  command -v node > /dev/null || die "node is required (manifest and release record)"
  command -v flock > /dev/null || die "flock is required"
  is_backup_name 20261213T101500Z-scheduled scheduled && is_backup_name 20261213T101500Z-pre-promotion \
    && ! is_backup_name 20261213T101500Z-scheduled pre-promotion && ! is_backup_name ../x && ! is_backup_name 20261213-scheduled \
    && ! is_backup_name 20261213T101500Z-scheduled.bad || { echo "self-test: is_backup_name" >&2; return 1; }
  valid_kind scheduled && valid_kind pre-promotion && ! valid_kind weekly || { echo "self-test: valid_kind" >&2; return 1; }
  inside_dir /a/b/c /a/b && inside_dir /a/b /a/b && ! inside_dir /a/bc /a/b || { echo "self-test: inside_dir" >&2; return 1; }
  private_mode 700 && private_mode 0700 && private_mode 600 && ! private_mode 750 && ! private_mode 707 && ! private_mode 755 \
    || { echo "self-test: private_mode" >&2; return 1; }
  # Retention: oldest first, keep the newest 2, never the protected one.
  [[ $(prune_plan 2 n3 n1 n2 n3 n4 n5 | tr '\n' ' ') == "n1 n2 " ]] || { echo "self-test: prune_plan keeps the newest 2" >&2; return 1; }
  [[ $(prune_plan 2 n2 n1 n2 n3 n4 n5 | tr "\n" " ") == "n1 n3 " ]] || { echo "self-test: prune_plan must spare the protected set" >&2; return 1; }
  [[ -z $(prune_plan 5 n1 n1 n2 n3) ]] || { echo "self-test: prune_plan with fewer sets than kept" >&2; return 1; }
  # The postgres pin is parsed from the compose file, not copied.
  image=$(postgres_image)
  [[ $image == postgres:*@sha256:* ]] || { echo "self-test: postgres_image gave '$image'" >&2; return 1; }
  [[ $RCLONE_IMAGE == rclone/rclone:*@sha256:* ]] || { echo "self-test: the rclone image must be digest-pinned" >&2; return 1; }
  # The rclone arguments carry no credential value, and the credentials are passed by name only.
  args=$(IDEAPOT_S3_ENDPOINT=http://rustfs:9000 IDEAPOT_S3_ACCESS_KEY_ID=KEYIDVALUE IDEAPOT_S3_SECRET_ACCESS_KEY=SECRETVALUE \
    rclone_docker_args net never /x:/out)
  [[ $args != *KEYIDVALUE* && $args != *SECRETVALUE* ]] || { echo "self-test: a credential value reached the docker arguments" >&2; return 1; }
  grep -qx 'RCLONE_CONFIG_PILOT_SECRET_ACCESS_KEY' <<< "$args" && grep -qx 'RCLONE_CONFIG_PILOT_ACCESS_KEY_ID' <<< "$args" \
    && grep -qx 'RCLONE_CONFIG_PILOT_ENDPOINT=http://rustfs:9000' <<< "$args" && grep -qx -- '--pull' <<< "$args" \
    && [[ $(tail -n 1 <<< "$args") == "$RCLONE_IMAGE" ]] || { echo "self-test: unexpected rclone arguments" >&2; return 1; }
  # Manifest: create, verify, and every tampering is found.
  dir=$(mktemp -d)
  rc=0
  manifest_selftest "$dir" || rc=$?
  ((rc == 0)) || { echo "self-test: manifest checks failed (step $rc)" >&2; rm -rf -- "$dir"; return 1; }
  # Lock: a held lock refuses the second taker.
  ROOT_ABS=$dir
  take_root_lock
  rc=0
  ( exec 9>> "$dir/lock"; flock -n 9 ) 2> /dev/null || rc=$?
  ((rc != 0)) || { echo "self-test: the second lock taker must be refused while the first holds it" >&2; rm -rf -- "$dir"; return 1; }
  # A root inside the checkout is refused without being created; a group-readable root is refused (subshells: refuse exits).
  rc=0
  ( prepare_root "$ROOT/test-results/never-created-by-selftest" ) > /dev/null 2>&1 || rc=$?
  if ((rc != 1)) || [[ -e $ROOT/test-results/never-created-by-selftest ]]; then
    echo "self-test: a backup root inside the checkout must be refused and not created" >&2
    rm -rf -- "$dir"
    return 1
  fi
  chmod 0755 "$dir"
  rc=0
  ( prepare_root "$dir" ) > /dev/null 2>&1 || rc=$?
  ((rc == 1)) || { echo "self-test: a group-readable backup root must be refused" >&2; rm -rf -- "$dir"; return 1; }
  # The incomplete-restore marker: none, then ours (0600), redoable by the same project, refused for another, cleared.
  rc=0
  (
    IDEAPOT_PILOT_STATE_DIR=$dir/st
    COMPOSE_PROJECT_NAME=p1
    restore_marker_check || exit 1
    restore_marker_begin /some/backup || exit 2
    [[ $(stat -c %a "$(restore_marker_path)") == 600 ]] || exit 3
    restore_marker_check || exit 4
    COMPOSE_PROJECT_NAME=other
    if ( restore_marker_check ) > /dev/null 2>&1; then exit 5; fi
    restore_marker_clear
    [[ ! -e $(restore_marker_path) ]] || exit 6
  ) || rc=$?
  ((rc == 0)) || { echo "self-test: restore marker step $rc" >&2; rm -rf -- "$dir"; return 1; }
  # The unproven-cutoff decision of an --import-record restore: refused (marker kept) unless explicitly accepted; the
  # acceptance is recorded with a timestamp and a new restore forgets an older acceptance.
  rc=0
  (
    IDEAPOT_PILOT_STATE_DIR=$dir/cut
    COMPOSE_PROJECT_NAME=c1
    restore_marker_begin /some/backup || exit 1
    restore_cutoff_decision 0 0 1:x || exit 2
    [[ ! -e $(cutoff_accept_path) ]] || exit 3
    out=$( ( restore_cutoff_decision 1 0 1:x; echo DECIDED ) 2>&1 ) && exit 4
    [[ $out == *"--accept-unproven-cutoff"* && $out != *DECIDED* && -e $(restore_marker_path) && ! -e $(cutoff_accept_path) ]] || exit 5
    restore_cutoff_decision 1 1 1:x || exit 6
    [[ -e $(restore_marker_path) && $(stat -c %a "$(cutoff_accept_path)") == 600 ]] || exit 7
    grep -q '^accepted=20' "$(cutoff_accept_path)" && grep -q '^backup_head=1:x$' "$(cutoff_accept_path)" || exit 8
    restore_marker_begin /some/backup || exit 9
    [[ ! -e $(cutoff_accept_path) ]] || exit 10
  ) || rc=$?
  ((rc == 0)) || { echo "self-test: cutoff decision step $rc" >&2; rm -rf -- "$dir"; return 1; }
  # The recovery paths of backup and restore against a scripted fake docker.
  rc=0
  gate_selftest "$dir" || rc=$?
  ((rc == 0)) || { echo "self-test: recovery gate step $rc" >&2; rm -rf -- "$dir"; return 1; }
  rm -rf -- "$dir"
  echo "pilot-backup self-test ok"
}

usage() {
  cat >&2 << EOF
usage: $0 backup <backup-root> [--kind scheduled|pre-promotion] [--accept-unproven-deletions] [--pull]
       $0 verify <backup-dir>
       $0 prune <backup-root> [--keep-scheduled 12] [--keep-pre-promotion 5] [--apply]
       $0 restore <backup-dir> --image <image> [--assert-embedded <migrations_max> <event_schema_max>] [--import-record [--accept-unproven-cutoff]] [--pull]
       $0 --self-test
EOF
  exit 2
}

case ${1:-} in
  --self-test) self_test; exit ;;
esac

command -v node > /dev/null || die "node is required (manifest and release record)"
command -v docker > /dev/null || die "docker is required"
command -v flock > /dev/null || die "flock is required"
cd "$ROOT"

case ${1:-} in
  backup) shift; (($# >= 1)) || usage; cmd_backup "$@" ;;
  verify) (($# == 2)) || usage; cmd_verify "$2" ;;
  prune) shift; (($# >= 1)) || usage; cmd_prune "$@" ;;
  restore) shift; (($# >= 1)) || usage; cmd_restore "$@" ;;
  *) usage ;;
esac
