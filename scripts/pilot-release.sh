#!/usr/bin/env bash
# Pilot release control: promote a locally built image, roll back to an earlier one only when it can still read the live
# database, and show the release record. The script never builds or pulls an image: a tag is `ideapot-pilot:<tag>` and
# must already exist locally. Procedure, order and the compatibility rule: docs/pilot-operations.md.
#
# usage: scripts/pilot-release.sh promote <tag>
#        scripts/pilot-release.sh rollback <tag>
#        scripts/pilot-release.sh register <tag> <migrations_embedded_max> <event_schema_supported_max>
#        scripts/pilot-release.sh status
#        scripts/pilot-release.sh compose <docker compose args...>
#        scripts/pilot-release.sh --self-test
#
# Environment:
#   IDEAPOT_PILOT_STATE_DIR            release record directory (default $HOME/.local/state/ideapot-pilot, created 0700)
#   COMPOSE_PROJECT_NAME               the Compose project (read by Docker Compose itself)
#   IDEAPOT_PILOT_EXTRA_COMPOSE_FILES  space-separated further -f files after the two pilot files (test rehearsals only)
#   IDEAPOT_PILOT_WAIT_TIMEOUT         seconds to wait for a service to be healthy (default 180)
# plus every variable docker-compose.pilot.yml requires (host, certificates, S3, secrets): the same .env or shell.
#
# The release record `releases.json`: {"current": <tag>|null, "diagnostic": <image id>|null, "releases": {<tag>:
# {image_id, promoted_at, migrations_embedded_max, event_schema_supported_max, config_dir}}}. It is written with Node and
# is never committed. The stack always starts from the recorded immutable image id and the release's own snapshot of
# config/, never from the mutable tag or the checkout. A refused rollback or promotion leaves proxy, app and daemon
# stopped; nothing here restores access automatically. Mutating commands hold an exclusive lock for their whole run.
set -euo pipefail

# ---------------------------------------------------------------------------------------------------------------------
# Pure logic (exercised by --self-test without Docker): guard_verdict, json_int and last_line live in lib/pilot-guard.sh,
# shared with scripts/pilot-backup.sh.
# ---------------------------------------------------------------------------------------------------------------------

# shellcheck source=lib/pilot-guard.sh
source "$(dirname "${BASH_SOURCE[0]}")/lib/pilot-guard.sh"

# ---------------------------------------------------------------------------------------------------------------------
# State directory, lock, release record, configuration snapshots
# ---------------------------------------------------------------------------------------------------------------------

die() { echo "pilot-release: $*" >&2; exit 1; }

state_dir() { printf '%s' "${IDEAPOT_PILOT_STATE_DIR:-$HOME/.local/state/ideapot-pilot}"; }

ensure_state_dir() {
  local dir
  dir=$(state_dir)
  mkdir -p "$dir" && chmod 0700 "$dir"
}

# take_lock: exclusive, non-blocking lock on <state dir>/lock, held (fd 9) until the process ends. The lock file is opened
# for append (never truncated) and a symbolic link in its place is refused.
take_lock() {
  local lock
  ensure_state_dir
  lock=$(state_dir)/lock
  [[ ! -L $lock ]] || die "$lock is a symbolic link; refusing"
  exec 9>> "$lock"
  flock -n 9 || die "another release operation is running"
}

# refuse_incomplete_restore: scripts/pilot-backup.sh restore leaves <state dir>/restore-incomplete until the restore has
# fully succeeded; no promotion or rollback may run meanwhile.
refuse_incomplete_restore() {
  local marker
  marker=$(state_dir)/restore-incomplete
  if [[ -e $marker || -L $marker ]]; then
    die "an earlier restore did not complete ($marker): finish or redo it in a fresh project; the marker is removed only by a successful restore (docs/pilot-operations.md, Restore). Nothing was started or changed"
  fi
}

# compose_verb <compose args...>: the first word that is not a global flag or a global flag's value (empty when none).
compose_verb() {
  while (($#)); do
    case $1 in
      -f | --file | -p | --project-name | --env-file | --profile | --project-directory | --ansi | --parallel | -c | --context) shift 2 || return 1 ;;
      -*) shift ;;
      *) printf '%s' "$1"; return 0 ;;
    esac
  done
  return 1
}

# starts_services <verb>: the compose subcommands that can start a service.
starts_services() { [[ $1 == up || $1 == start || $1 == run || $1 == restart || $1 == create ]]; }

# require_lock_free: refuse when another operation holds the release lock; the lock is not kept (the check is advisory).
require_lock_free() {
  local lock
  ensure_state_dir
  lock=$(state_dir)/lock
  [[ ! -L $lock ]] || die "$lock is a symbolic link; refusing"
  ( exec 9>> "$lock"; flock -n 9 ) || die "another release operation is running; refusing to start services through compose (promote and rollback are the way to start them)"
}

record_file() { printf '%s/releases.json' "$(state_dir)"; }

# record <op> [args...] against releases.json (Node; the file is replaced atomically):
#   put <tag> <image_id> <migrations_embedded_max> <event_schema_supported_max> <config_dir>
#   current <tag>          set-diagnostic <image_id>
#   get-current            get-diagnostic          print the value or nothing
#   get <tag> <field>      prints the field; exit 1 when the tag has no record
#   dump                   prints the record, or says there is none
record() {
  local file
  file=$(record_file)
  RECORD_FILE=$file node -e '
    const fs = require("node:fs");
    const file = process.env.RECORD_FILE;
    const [op, ...args] = process.argv.slice(1);
    let data = { current: null, diagnostic: null, releases: {} };
    if (fs.existsSync(file)) {
      data = JSON.parse(fs.readFileSync(file, "utf8"));
      if (typeof data !== "object" || data === null || typeof data.releases !== "object") throw new Error(`${file} is not a release record`);
    }
    const save = () => {
      const tmp = `${file}.tmp-${process.pid}`;
      fs.writeFileSync(tmp, JSON.stringify({ current: data.current ?? null, diagnostic: data.diagnostic ?? null, releases: data.releases }, null, 2) + "\n", { mode: 0o600 });
      fs.renameSync(tmp, file);
    };
    if (op === "put") {
      const [tag, imageId, migrations, schema, configDir] = args;
      data.releases[tag] = {
        image_id: imageId,
        promoted_at: new Date().toISOString(),
        migrations_embedded_max: Number(migrations),
        event_schema_supported_max: Number(schema),
        config_dir: configDir,
      };
      save();
    } else if (op === "current") {
      if (!Object.hasOwn(data.releases, args[0])) throw new Error(`no record for ${args[0]}`);
      data.current = args[0];
      save();
    } else if (op === "set-diagnostic") {
      data.diagnostic = args[0];
      save();
    } else if (op === "get-current") {
      if (data.current !== null && data.current !== undefined) console.log(data.current);
    } else if (op === "get-diagnostic") {
      if (data.diagnostic !== null && data.diagnostic !== undefined) console.log(data.diagnostic);
    } else if (op === "get") {
      const release = Object.hasOwn(data.releases, args[0]) ? data.releases[args[0]] : undefined;
      if (release === undefined || release[args[1]] === undefined) process.exit(1);
      console.log(release[args[1]]);
    } else if (op === "dump") {
      if (!fs.existsSync(file)) console.log("no release record yet");
      else console.log(JSON.stringify(data, null, 2));
    } else {
      throw new Error(`unknown record op ${op}`);
    }
  ' "$@"
}

# snapshot_config <source-dir> <image-id>: copy the configuration directory to <state>/config/<id without sha256:>/ once
# (an existing snapshot is never overwritten) and print the snapshot path.
snapshot_config() {
  local source=$1 id=$2 root dest tmp
  root=$(state_dir)/config
  dest=$root/${id#sha256:}
  mkdir -p "$root" && chmod 0700 "$root"
  if [[ ! -d $dest ]]; then
    tmp=$(mktemp -d "$root/.tmp.XXXXXX")
    cp -a "$source/." "$tmp/" || { rm -rf -- "$tmp"; return 1; }
    chmod 0700 "$tmp"
    mv -T "$tmp" "$dest" || { rm -rf -- "$tmp"; return 1; }
  fi
  printf '%s' "$dest"
}

# ---------------------------------------------------------------------------------------------------------------------
# Docker and Compose
# ---------------------------------------------------------------------------------------------------------------------

valid_tag() { [[ $1 =~ ^[A-Za-z0-9][A-Za-z0-9_.-]*$ ]]; }

image_ref() { printf 'ideapot-pilot:%s' "$1"; }

image_present() { docker image inspect "$1" > /dev/null 2>&1; }

# compose <image-id> <config-dir> <compose args...>: the pilot stack pinned to that image id and configuration snapshot.
compose() {
  local image=$1 config=$2 file
  shift 2
  local -a files=(-f docker-compose.yml -f docker-compose.pilot.yml)
  # Intentional word splitting: a space-separated list of file names.
  for file in ${IDEAPOT_PILOT_EXTRA_COMPOSE_FILES:-}; do files+=(-f "$file"); done
  IDEAPOT_PILOT_IMAGE=$image IDEAPOT_PILOT_CONFIG_DIR=$config docker compose "${files[@]}" "$@"
}

wait_timeout() { printf '%s' "${IDEAPOT_PILOT_WAIT_TIMEOUT:-180}"; }

# stop_front <image> <config>: stop and remove the readers and writers (proxy first), keeping postgres.
stop_front() {
  compose "$1" "$2" rm -sf proxy daemon app > /dev/null || die "could not stop proxy, daemon and app"
}

# ensure_postgres <image> <config>: start postgres when it is down and wait until it is healthy.
ensure_postgres() {
  compose "$1" "$2" up -d --no-deps --wait --wait-timeout "$(wait_timeout)" postgres || die "postgres did not become healthy"
}

# start_stack <image> <config>: app (waits for its /health check), then daemon, then proxy.
start_stack() {
  local service
  for service in app daemon proxy; do
    compose "$1" "$2" up -d --no-deps --wait --wait-timeout "$(wait_timeout)" "$service" || die "$service did not start healthy"
  done
}

# wait_database <image> <config>: the postgres service answers a query. The official image reports healthy while its
# temporary initialisation server runs, which then shuts down and restarts: retry for a short while instead of failing.
wait_database() {
  local attempt
  # Over TCP: the entrypoint's temporary server listens on the Unix socket only, so this answers only once the real server runs.
  for attempt in $(seq 1 30); do
    if compose "$1" "$2" exec -T postgres sh -c 'psql -tA -h 127.0.0.1 -U "$POSTGRES_USER" -d "$POSTGRES_DB" -c "SELECT 1"' > /dev/null 2>&1; then return 0; fi
    sleep 1
  done
  die "the database did not answer within 30 seconds"
}

# database_is_fresh <image> <config>: true when the database has no `_sqlx_migrations` table yet.
database_is_fresh() {
  local answer
  wait_database "$1" "$2"
  answer=$(printf "SELECT to_regclass('_sqlx_migrations') IS NOT NULL;\n" \
    | compose "$1" "$2" exec -T postgres sh -c 'psql -tA -v ON_ERROR_STOP=1 -U "$POSTGRES_USER" -d "$POSTGRES_DB"') \
    || die "could not look at the database"
  case $(last_line "$answer") in
    t) return 1 ;;
    f) return 0 ;;
    *) die "unexpected answer when looking for the migration table: $answer" ;;
  esac
}

# live_state <diagnostic-image> <config>: "<migrations_applied_max> <ledger_event_schema_max>" of the live database,
# read by the diagnostic image's CLI (the target's CLI may not know the newer state).
live_state() {
  local state applied ledger
  state=$(compose "$1" "$2" run --rm --no-deps -T app /app/cli db-state) \
    || die "could not read the database state with the diagnostic image; app, daemon and proxy stay stopped"
  state=$(last_line "$state")
  applied=$(json_int "$state" migrations_applied_max) || die "unexpected db-state output: $state; app, daemon and proxy stay stopped"
  ledger=$(json_int "$state" ledger_event_schema_max) || die "unexpected db-state output: $state; app, daemon and proxy stay stopped"
  printf '%s %s' "$applied" "$ledger"
}

# embedded_numbers <image-id>: "<migrations_embedded_max> <event_schema_supported_max>" read from the image's own CLI.
embedded_numbers() {
  local output migrations schema
  output=$(docker run --rm --entrypoint /app/cli "$1" db-state --embedded) \
    || die "the image cannot report its embedded numbers (/app/cli db-state --embedded failed); an image built before db-state existed needs 'register'"
  output=$(last_line "$output")
  migrations=$(json_int "$output" migrations_embedded_max) || die "unexpected db-state --embedded output: $output"
  schema=$(json_int "$output" event_schema_supported_max) || die "unexpected db-state --embedded output: $output"
  printf '%s %s' "$migrations" "$schema"
}

# resolve_tag <tag>: the immutable image id of ideapot-pilot:<tag>, resolved once.
resolve_tag() {
  docker image inspect --format '{{.Id}}' "$(image_ref "$1")" 2> /dev/null \
    || die "image $(image_ref "$1") does not exist locally; build and tag it first (this script never builds or pulls)"
}

# refuse_with <verb> <tag> <verdict>: print the refusal and exit 1 (everything stays stopped).
refuse_with() {
  echo "$1 $2 REFUSED:" >&2
  printf '  %s\n' "$3" >&2
  echo "app, daemon and proxy stay stopped; see docs/pilot-operations.md (nothing restores access automatically)" >&2
  exit 1
}

# ---------------------------------------------------------------------------------------------------------------------
# Commands
# ---------------------------------------------------------------------------------------------------------------------

cmd_promote() {
  local tag=$1 id numbers config diag state verdict applied ledger migrations schema
  valid_tag "$tag" || die "invalid tag '$tag'"
  take_lock
  refuse_incomplete_restore
  id=$(resolve_tag "$tag")
  numbers=$(embedded_numbers "$id")
  migrations=${numbers% *} schema=${numbers#* }
  config=$(snapshot_config config "$id") || die "could not snapshot config/"
  echo "promote $tag ($id): embeds migrations up to $migrations, event schema up to $schema"
  stop_front "$id" "$config"
  ensure_postgres "$id" "$config"
  # An existing database must be readable by the candidate before anything starts or migrates.
  if database_is_fresh "$id" "$config"; then
    echo "promote $tag: fresh database (no migration table yet)"
  else
    diag=$(record get-diagnostic)
    if [[ -z $diag ]] || ! image_present "$diag"; then diag=$id; fi
    state=$(live_state "$diag" "$config")
    applied=${state% *} ledger=${state#* }
    if ! verdict=$(guard_verdict "$applied" "$ledger" "$migrations" "$schema"); then
      refuse_with promote "$tag" "$verdict"
    fi
    echo "promote $tag: live state (migrations $applied, event schema $ledger) is within what $tag supports"
  fi
  record put "$tag" "$id" "$migrations" "$schema" "$config"
  # Documented order: the explicit migrate step with the new image, then the services (the app's own entry migrates too).
  compose "$id" "$config" run --rm --no-deps -T app /app/cli migrate || die "migrate failed with $(image_ref "$tag"); app, daemon and proxy stay stopped"
  start_stack "$id" "$config"
  record current "$tag"
  # This image answered `db-state --embedded`: it is now the pinned diagnostic image.
  record set-diagnostic "$id"
  echo "promote $tag: done"
}

# register: for an image built before `cli db-state` existed. The operator asserts the two numbers. Such an image never
# becomes the diagnostic image.
cmd_register() {
  local tag=$1 migrations=$2 schema=$3 id config
  valid_tag "$tag" || die "invalid tag '$tag'"
  [[ $migrations =~ ^[0-9]+$ && $schema =~ ^[0-9]+$ ]] || die "the two numbers must be non-negative integers"
  take_lock
  id=$(resolve_tag "$tag")
  config=$(snapshot_config config "$id") || die "could not snapshot config/"
  record put "$tag" "$id" "$migrations" "$schema" "$config"
  echo "register $tag ($id): migrations up to $migrations, event schema up to $schema (operator-asserted)"
}

cmd_rollback() {
  local target=$1 current id config diag target_migrations target_schema state applied ledger verdict
  valid_tag "$target" || die "invalid tag '$target'"
  take_lock
  refuse_incomplete_restore
  # Checks that need no database state come first and leave the running stack alone.
  target_migrations=$(record get "$target" migrations_embedded_max) || die "no release record for '$target'; refusing (the stack is untouched)"
  target_schema=$(record get "$target" event_schema_supported_max) || die "no release record for '$target'; refusing (the stack is untouched)"
  id=$(record get "$target" image_id) || die "the record of '$target' has no image id; refusing (the stack is untouched)"
  config=$(record get "$target" config_dir) || die "the record of '$target' has no configuration snapshot; refusing (the stack is untouched)"
  current=$(record get-current)
  [[ -n $current ]] || die "no current release recorded; refusing (the stack is untouched)"
  [[ $current != "$target" ]] || die "'$target' is already the current release"
  image_present "$id" || die "the recorded image $id of '$target' no longer exists locally; refusing (the stack is untouched)"
  [[ -d $config ]] || die "the configuration snapshot $config of '$target' is missing; refusing (the stack is untouched)"
  diag=$(record get-diagnostic)
  [[ -n $diag ]] || die "no diagnostic image recorded; refusing (the stack is untouched)"
  image_present "$diag" || die "the diagnostic image $diag no longer exists locally; refusing (the stack is untouched)"
  # Fail closed: from here on proxy, daemon and app stay stopped until the target is accepted.
  stop_front "$id" "$config"
  ensure_postgres "$id" "$config"
  state=$(live_state "$diag" "$config")
  applied=${state% *} ledger=${state#* }
  if ! verdict=$(guard_verdict "$applied" "$ledger" "$target_migrations" "$target_schema"); then
    refuse_with "rollback to" "$target" "$verdict"
  fi
  echo "rollback $target: live state (migrations $applied, event schema $ledger) is within what $target supports"
  start_stack "$id" "$config"
  record current "$target"
  echo "rollback $target: done"
}

# current_context: "<image id> <config dir>" of the current release; non-zero when there is none.
current_context() {
  local current id config
  current=$(record get-current)
  [[ -n $current ]] || return 1
  id=$(record get "$current" image_id) || return 1
  config=$(record get "$current" config_dir) || return 1
  printf '%s %s' "$id" "$config"
}

cmd_status() {
  local context
  record dump
  if context=$(current_context); then compose "${context% *}" "${context#* }" ps; else compose none "$PWD/config" ps; fi
}

# compose passthrough with the environment of the current release. Read-only subcommands take no lock; the ones that can
# start services (up, start, run, restart, create) are refused while another operation holds the release lock, unless the
# caller holds it itself and says so with IDEAPOT_PILOT_LOCK_HELD=1 (scripts/pilot-secrets.sh rotate-db-password). With the
# lock free the command proceeds WITHOUT holding it: promote and rollback are the supported way to start services.
cmd_compose() {
  local context verb
  context=$(current_context) || die "no current release recorded"
  verb=$(compose_verb "$@") || verb=
  if [[ ${IDEAPOT_PILOT_LOCK_HELD:-} != 1 ]] && starts_services "$verb"; then require_lock_free; fi
  compose "${context% *}" "${context#* }" "$@"
}

# ---------------------------------------------------------------------------------------------------------------------
# Self-test
# ---------------------------------------------------------------------------------------------------------------------

self_test() {
  local dir rc out holder
  # The comparison: equal, lower and higher on each axis. Arguments: applied, ledger, target migrations, target schema.
  guard_verdict 19 1 19 1 > /dev/null || { echo "self-test: equal on both axes must be accepted" >&2; return 1; }
  guard_verdict 18 1 19 1 > /dev/null || { echo "self-test: lower applied must be accepted" >&2; return 1; }
  guard_verdict 19 0 19 1 > /dev/null || { echo "self-test: lower ledger must be accepted" >&2; return 1; }
  rc=0
  out=$(guard_verdict 20 1 19 1) || rc=$?
  [[ $rc == 1 && $out == *"migrations_applied_max 20 exceeds"*"19"* && $out != *ledger* ]] \
    || { echo "self-test: higher applied migration must be refused naming the migration number only ($rc: $out)" >&2; return 1; }
  rc=0
  out=$(guard_verdict 19 2 19 1) || rc=$?
  [[ $rc == 1 && $out == *"ledger_event_schema_max 2 exceeds"*"1"* && $out != *migrations_applied* ]] \
    || { echo "self-test: higher ledger schema must be refused naming the schema only ($rc: $out)" >&2; return 1; }
  rc=0
  out=$(guard_verdict 20 2 19 1) || rc=$?
  [[ $rc == 1 && $out == *migrations_applied_max* && $out == *ledger_event_schema_max* ]] \
    || { echo "self-test: both axes higher must name both ($rc: $out)" >&2; return 1; }
  rc=0
  guard_verdict 1 x 1 1 > /dev/null 2>&1 || rc=$?
  [[ $rc == 2 ]] || { echo "self-test: a non-integer argument must be a usage error" >&2; return 1; }
  rc=0
  guard_verdict 1 1 1 > /dev/null 2>&1 || rc=$?
  [[ $rc == 2 ]] || { echo "self-test: a wrong argument count must be a usage error" >&2; return 1; }
  # The promote side: the live database against the candidate's embedded numbers (migrations forward-moving).
  guard_verdict 18 1 19 1 > /dev/null || { echo "self-test: promote: applied below embedded is the normal forward move" >&2; return 1; }
  guard_verdict 19 1 19 1 > /dev/null || { echo "self-test: promote: applied equal to embedded must be accepted" >&2; return 1; }
  rc=0
  out=$(guard_verdict 18 2 19 1) || rc=$?
  [[ $rc == 1 && $out == *ledger_event_schema_max* && $out != *migrations_applied* ]] \
    || { echo "self-test: promote: a ledger above the candidate's schema must be refused ($rc: $out)" >&2; return 1; }
  rc=0
  out=$(guard_verdict 21 1 19 1) || rc=$?
  [[ $rc == 1 && $out == *migrations_applied_max* ]] || { echo "self-test: promote: applied above embedded must be refused ($rc: $out)" >&2; return 1; }

  # JSON helpers.
  [[ $(json_int '{"a":7,"b":0}' a) == 7 && $(json_int '{"a":7,"b":0}' b) == 0 ]] || { echo "self-test: json_int" >&2; return 1; }
  ! json_int '{"a":-1}' a > /dev/null 2>&1 || { echo "self-test: json_int must refuse a negative number" >&2; return 1; }
  ! json_int '{"a":"7"}' a > /dev/null 2>&1 || { echo "self-test: json_int must refuse a string" >&2; return 1; }
  ! json_int 'not json' a > /dev/null 2>&1 || { echo "self-test: json_int must refuse malformed JSON" >&2; return 1; }
  [[ $(last_line $'progress\n{"x":1}\n\n') == '{"x":1}' ]] || { echo "self-test: last_line" >&2; return 1; }

  dir=$(mktemp -d)
  (
    export IDEAPOT_PILOT_STATE_DIR=$dir/state
    # The release record: mode, round trip, unknown tag, current, diagnostic.
    ensure_state_dir
    [[ $(stat -c %a "$IDEAPOT_PILOT_STATE_DIR") == 700 ]] || { echo "self-test: the state directory must be 0700" >&2; exit 1; }
    [[ -z $(record get-current) && -z $(record get-diagnostic) ]] || { echo "self-test: a new record has no current or diagnostic release" >&2; exit 1; }
    record put a1 sha256:aaa 19 1 /cfg/a
    record put b2 sha256:bbb 20 2 /cfg/b
    [[ $(record get a1 migrations_embedded_max) == 19 && $(record get b2 event_schema_supported_max) == 2 && $(record get b2 config_dir) == /cfg/b ]] \
      || { echo "self-test: record round trip" >&2; exit 1; }
    ! record get nope migrations_embedded_max 2> /dev/null || { echo "self-test: an unknown tag must have no record" >&2; exit 1; }
    ! record get __proto__ migrations_embedded_max 2> /dev/null || { echo "self-test: a prototype name must have no record" >&2; exit 1; }
    ! record current nope 2> /dev/null || { echo "self-test: current must refuse an unrecorded tag" >&2; exit 1; }
    record current b2
    record set-diagnostic sha256:bbb
    [[ $(record get-current) == b2 && $(record get-diagnostic) == sha256:bbb ]] || { echo "self-test: current and diagnostic" >&2; exit 1; }
    record put a1 sha256:aaa2 19 1 /cfg/a
    [[ $(record get-current) == b2 && $(record get-diagnostic) == sha256:bbb && $(record get a1 image_id) == sha256:aaa2 ]] \
      || { echo "self-test: put must keep current and diagnostic" >&2; exit 1; }
    [[ $(stat -c %a "$IDEAPOT_PILOT_STATE_DIR/releases.json") == 600 ]] || { echo "self-test: releases.json must be 0600" >&2; exit 1; }

    # Configuration snapshots: created once, 0700, never overwritten.
    mkdir -p "$dir/src/pilot"
    echo one > "$dir/src/pilot/file.json"
    snap=$(snapshot_config "$dir/src" sha256:abc123)
    [[ $snap == "$IDEAPOT_PILOT_STATE_DIR/config/abc123" && $(cat "$snap/pilot/file.json") == one && $(stat -c %a "$snap") == 700 ]] \
      || { echo "self-test: snapshot ($snap)" >&2; exit 1; }
    echo two > "$dir/src/pilot/file.json"
    snapshot_config "$dir/src" sha256:abc123 > /dev/null
    [[ $(cat "$snap/pilot/file.json") == one ]] || { echo "self-test: an existing snapshot must not be overwritten" >&2; exit 1; }
    snap2=$(snapshot_config "$dir/src" sha256:def456)
    [[ $(cat "$snap2/pilot/file.json") == two ]] || { echo "self-test: a new image id gets its own snapshot" >&2; exit 1; }

    # The lock: refused while another holder has it, free again afterwards.
    ( take_lock ) || { echo "self-test: a free lock must be taken" >&2; exit 1; }
    flock -n "$IDEAPOT_PILOT_STATE_DIR/lock" sleep 3 &
    holder=$!
    sleep 0.5
    rc=0
    out=$( ( take_lock ) 2>&1 ) || rc=$?
    [[ $rc != 0 && $out == *"another release operation is running"* ]] || { echo "self-test: a held lock must refuse ($rc: $out)" >&2; exit 1; }
    wait "$holder" || true
    ( take_lock ) || { echo "self-test: the lock must be free after the holder ended" >&2; exit 1; }
    # A symbolic link in place of the lock is refused; an incomplete restore blocks the guard-protected commands.
    mkdir "$dir/s2" && ln -s /dev/null "$dir/s2/lock" || exit 1
    rc=0
    out=$( ( IDEAPOT_PILOT_STATE_DIR=$dir/s2; take_lock ) 2>&1 ) || rc=$?
    [[ $rc != 0 && $out == *"symbolic link"* ]] || { echo "self-test: a symlinked lock must be refused ($rc: $out)" >&2; exit 1; }
    [[ -L $dir/s2/lock && $(readlink "$dir/s2/lock") == /dev/null ]] || { echo "self-test: the lock path must not be written through" >&2; exit 1; }
    ( refuse_incomplete_restore ) || { echo "self-test: no marker, no refusal" >&2; exit 1; }
    : > "$IDEAPOT_PILOT_STATE_DIR/restore-incomplete"
    rc=0
    out=$( ( refuse_incomplete_restore ) 2>&1 ) || rc=$?
    [[ $rc != 0 && $out == *"did not complete"* ]] || { echo "self-test: the incomplete-restore marker must refuse ($rc: $out)" >&2; exit 1; }
    rm -f "$IDEAPOT_PILOT_STATE_DIR/restore-incomplete"
    # The lock file keeps its content (it is never truncated).
    printf 'keep' >> "$IDEAPOT_PILOT_STATE_DIR/lock"
    ( take_lock )
    [[ $(cat "$IDEAPOT_PILOT_STATE_DIR/lock") == keep ]] || { echo "self-test: take_lock truncated the lock file" >&2; exit 1; }
  ) || { rm -rf -- "$dir"; return 1; }
  [[ $(compose_verb --env-file x.env -p proj up -d app) == up && $(compose_verb ps) == ps && $(compose_verb -f a.yml rm -sf app) == rm ]] \
    && ! compose_verb --env-file > /dev/null || { echo "self-test: compose_verb" >&2; rm -rf -- "$dir"; return 1; }
  starts_services up && starts_services run && starts_services restart && ! starts_services ps && ! starts_services rm && ! starts_services exec \
    || { echo "self-test: starts_services" >&2; rm -rf -- "$dir"; return 1; }
  guard_verdict 08 1 19 1 > /dev/null || { echo "self-test: leading zeros are decimal (08 is 8, not an octal error)" >&2; rm -rf -- "$dir"; return 1; }
  rc=0
  out=$(guard_verdict 1 1 1 99999999999999999999) || rc=$?
  [[ $rc == 2 && -n $out ]] || { echo "self-test: an oversized number must be refused with a reason" >&2; rm -rf -- "$dir"; return 1; }
  rm -rf -- "$dir"
  valid_tag "rehearsal-a.1" && ! valid_tag "../x" && ! valid_tag "a b" || { echo "self-test: valid_tag" >&2; return 1; }
  echo "pilot-release self-test ok"
}

usage() {
  echo "usage: $0 promote <tag> | rollback <tag> | register <tag> <migrations_max> <event_schema_max> | status | compose <args...> | --self-test" >&2
  exit 2
}

case ${1:-} in
  --self-test) self_test; exit ;;
esac

command -v node > /dev/null || die "node is required (it writes the release record)"
command -v docker > /dev/null || die "docker is required"
command -v flock > /dev/null || die "flock is required"
cd "$(dirname "${BASH_SOURCE[0]}")/.."

case ${1:-} in
  promote) (($# == 2)) || usage; cmd_promote "$2" ;;
  rollback) (($# == 2)) || usage; cmd_rollback "$2" ;;
  register) (($# == 4)) || usage; cmd_register "$2" "$3" "$4" ;;
  status) (($# == 1)) || usage; cmd_status ;;
  compose) shift; (($# >= 1)) || usage; cmd_compose "$@" ;;
  *) usage ;;
esac
