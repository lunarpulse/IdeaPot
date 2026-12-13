#!/usr/bin/env bash
# Pilot backup, verify, prune and restore. A backup set is one directory: a `pg_dump -Fc` of the database, a full copy of
# the S3 bucket (pinned `rclone` image) and a manifest with sizes and sha256 digests. The restore goes into a fresh,
# isolated Compose project, never starts app, daemon or proxy, and invalidates every restored session. Procedure, what
# is and is not in the set, and the warning about post-backup withdrawals: docs/pilot-operations.md (Backups, Restore).
#
# usage: scripts/pilot-backup.sh backup <backup-root> [--kind scheduled|pre-promotion] [--pull]
#        scripts/pilot-backup.sh verify <backup-dir>
#        scripts/pilot-backup.sh prune <backup-root> [--keep-scheduled 12] [--keep-pre-promotion 5] [--apply]
#        scripts/pilot-backup.sh restore <backup-dir> --image <image> [--assert-embedded <migrations_max> <event_schema_max>] [--pull]
#        scripts/pilot-backup.sh --self-test
#
# Environment: the same Compose files and variables as scripts/pilot-release.sh (the pilot stack, the release record in
# IDEAPOT_PILOT_STATE_DIR, COMPOSE_PROJECT_NAME, IDEAPOT_PILOT_EXTRA_COMPOSE_FILES, IDEAPOT_PILOT_WAIT_TIMEOUT) and the
# IDEAPOT_S3_* variables (the bucket that is copied; for a restore, the TARGET project's bucket). Optional:
# IDEAPOT_BACKUP_DOCKER_NETWORK names the Docker network the rclone container joins (default: the first network of the
# postgres container of the selected Compose project).
#
# Safety rules: a backup needs proxy, app and daemon stopped and postgres running; the backup root is outside the
# checkout and not readable by group or others; backup and prune hold an exclusive lock on <backup-root>/lock (backup also
# the release script's lock); prune deletes only directories this script created (name, `.ideapot-backup` marker and a
# manifest of the matching kind) and never the newest verified set of a kind; the S3 credentials reach the rclone
# container as `-e NAME` without a value, so they never appear in a process list or a log. `--pull` allows one first pull
# of the rclone image (otherwise `--pull never`).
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
}

# restore_marker_clear: only a fully successful restore calls this.
restore_marker_clear() { rm -f -- "$(restore_marker_path)"; }

# live_db_state <diagnostic-image>: the one-line JSON `db-state` of the project's database (read-only).
live_db_state() {
  local out
  out=$(pcompose "$1" "$CTX_CONFIG" run --rm --no-deps -T app /app/cli db-state) || return 1
  last_line "$out"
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
  RELEASE_JSON=$release_json DB_STATE_JSON=$state_json node "$MANIFEST_TOOL" create "$BACKUP_TMP" "$kind" || die "could not write the manifest; nothing was kept"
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
  local early applied ledger verdict diag candidate state out reported=0
  while (($#)); do
    case $1 in
      --image) (($# >= 2)) || usage; image=$2; shift 2 ;;
      --assert-embedded) (($# >= 3)) || usage; asserted="$2 $3"; shift 3 ;;
      --pull) PULL_POLICY=missing; shift ;;
      -*) usage ;;
      *) [[ -z $dir ]] || usage; dir=$1; shift ;;
    esac
  done
  [[ -d $dir && -n $image ]] || usage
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
  restore_marker_clear || die "the restore succeeded but the incomplete-restore marker $(restore_marker_path) could not be removed; remove it by hand"
  echo "restore complete: no serving process was started; reopen only through scripts/pilot-release.sh promote"
  echo "WARNING: withdrawals, member removals, scope reductions and deletions made AFTER this backup are NOT re-applied (the recovery record and replay gate of 13.18 do not exist yet). Treat this instance as stale for sharing, members and withdrawn material; do not reopen it to participants until those effects are re-applied by hand (docs/pilot-operations.md, Restore)."
}

# ---------------------------------------------------------------------------------------------------------------------
# Self-test
# ---------------------------------------------------------------------------------------------------------------------

# manifest_selftest <dir>: returns the number of the first failing step (every command is checked explicitly: this runs
# on the left of `||`, where errexit is off).
manifest_selftest() {
  local dir=$1 listing
  mkdir -p "$dir/objects/a/b" || return 1
  : > "$dir/.ideapot-backup" || return 1
  printf 'dump' > "$dir/db.dump" || return 1
  printf 'one' > "$dir/objects/a/b/k1" || return 1
  printf 'two' > "$dir/objects/k2" || return 1
  RELEASE_JSON=null DB_STATE_JSON='{"migrations_applied_max":19,"ledger_event_schema_max":2}' node "$MANIFEST_TOOL" create "$dir" scheduled > /dev/null || return 2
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
  # The database state is mandatory, when writing and when reading.
  if RELEASE_JSON=null DB_STATE_JSON=null node "$MANIFEST_TOOL" create "$dir" scheduled > /dev/null 2>&1; then return 24; fi
  if RELEASE_JSON=null DB_STATE_JSON='{"migrations_applied_max":"19","ledger_event_schema_max":2}' node "$MANIFEST_TOOL" create "$dir" scheduled > /dev/null 2>&1; then return 25; fi
  node -e 'const f = process.argv[1] + "/manifest.json"; const fs = require("node:fs"); const m = JSON.parse(fs.readFileSync(f, "utf8")); delete m.db_state.ledger_event_schema_max; fs.writeFileSync(f, JSON.stringify(m));' "$dir" || return 1
  if node "$MANIFEST_TOOL" verify "$dir" 2> /dev/null; then return 26; fi
  if node "$MANIFEST_TOOL" db-state "$dir" > /dev/null 2>&1; then return 27; fi
  return 0
}

self_test() {
  local dir rc image args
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
  rm -rf -- "$dir"
  echo "pilot-backup self-test ok"
}

usage() {
  cat >&2 << EOF
usage: $0 backup <backup-root> [--kind scheduled|pre-promotion] [--pull]
       $0 verify <backup-dir>
       $0 prune <backup-root> [--keep-scheduled 12] [--keep-pre-promotion 5] [--apply]
       $0 restore <backup-dir> --image <image> [--assert-embedded <migrations_max> <event_schema_max>] [--pull]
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
