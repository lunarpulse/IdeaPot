#!/usr/bin/env bash
# Pilot release control: promote a locally built image, roll back to an earlier one only when it can still read the live
# database, and show the release record. The script never builds or pulls an image: a tag is `ideapot-pilot:<tag>` and
# must already exist locally. Procedure, order and the compatibility rule: docs/pilot-operations.md.
#
# usage: scripts/pilot-release.sh promote <tag>
#        scripts/pilot-release.sh rollback <tag>
#        scripts/pilot-release.sh register <tag> <migrations_embedded_max> <event_schema_supported_max>
#        scripts/pilot-release.sh recovery-init <tag>
#        scripts/pilot-release.sh status
#        scripts/pilot-release.sh compose <docker compose args...>
#        scripts/pilot-release.sh --self-test
#
# Environment:
#   IDEAPOT_PILOT_STATE_DIR            release record directory (default $HOME/.local/state/ideapot-pilot, created 0700)
#   COMPOSE_PROJECT_NAME               the Compose project (read by Docker Compose itself)
#   IDEAPOT_PILOT_EXTRA_COMPOSE_FILES  space-separated further -f files after the two pilot files (test rehearsals and the live connector check, docs/connector-live-check.md)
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
      -f | --file | -p | --project-name | --env-file | --profile | --project-directory | --ansi | --parallel | -c | --context | --progress) shift 2 || return 1 ;;
      -*) shift ;;
      *) printf '%s' "$1"; return 0 ;;
    esac
  done
  return 1
}

# starts_services <verb>: the compose subcommands that can start a service.
starts_services() { [[ $1 == up || $1 == start || $1 == run || $1 == restart || $1 == create ]]; }

# restore_marker_present: the restore-incomplete marker (or a link in its place) exists.
restore_marker_present() {
  local marker
  marker=$(state_dir)/restore-incomplete
  [[ -e $marker || -L $marker ]]
}

# compose_allowed_during_restore <compose args...>: while a restore is incomplete only `<verb> ...` with the verb as the FIRST
# argument and in this allowlist may run; anything else (global options first, unknown verbs, no argument) is refused.
compose_allowed_during_restore() {
  (($# >= 1)) || return 1
  case $1 in
    ps | logs | config | images | ls | top | version | exec | stop | down | rm) return 0 ;;
    *) return 1 ;;
  esac
}

record_file() { printf '%s/releases.json' "$(state_dir)"; }

# record <op> [args...] against releases.json (Node; the file is replaced atomically):
#   put <tag> <image_id> <migrations_embedded_max> <event_schema_supported_max> <config_dir>
#   current <tag>          set-diagnostic <image_id>          set-recovery <tag> <head>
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
      fs.writeFileSync(tmp, JSON.stringify({ current: data.current ?? null, diagnostic: data.diagnostic ?? null, recovery_floor: data.recovery_floor ?? null, releases: data.releases }, null, 2) + "\n", { mode: 0o600 });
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
    } else if (op === "set-recovery") {
      if (!Object.hasOwn(data.releases, args[0])) throw new Error(`no record for ${args[0]}`);
      data.releases[args[0]].recovery_head = args[1];
      data.releases[args[0]].recovery_checked_at = new Date().toISOString();
      save();
    } else if (op === "get-floor") {
      if (data.recovery_floor !== null && data.recovery_floor !== undefined) console.log(data.recovery_floor);
    } else if (op === "advance-floor") {
      // The last confirmed head of the installation: it only ever moves forward.
      const next = /^([0-9]+):[0-9a-f]{64}$/.exec(args[0] ?? "");
      if (!next) throw new Error(`not a head: ${args[0]}`);
      const old = data.recovery_floor ? Number(data.recovery_floor.split(":")[0]) : -1;
      if (Number(next[1]) > old) {
        data.recovery_floor = args[0];
        save();
      }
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

# recovery_cli <image-id> <config-dir> <cli args...>: one `recovery-*` command of the CLI in a one-off `app` container with
# the stack's recovery settings. Sets RC_EXIT and RC_OUT (stdout and stderr; the CLI never prints secrets).
RC_OUT= RC_EXIT=0
recovery_cli() {
  local image=$1 config=$2
  shift 2
  RC_EXIT=0
  RC_OUT=$(compose "$image" "$config" run --rm --no-deps -T app /app/cli "$@" 2>&1) || RC_EXIT=$?
}

# precheck_recovery <promote|rollback> <tag> <image-id> <config-dir>: `recovery-check` without the database, with
# `--expected-head <floor>` when the release record holds the last confirmed head of this installation (no floor: first
# promotion). On success sets RECOVERY_LINE and RECOVERY_HEAD; otherwise prints the class and the CLI's message and exits 1,
# with nothing stopped or changed.
RECOVERY_LINE= RECOVERY_HEAD=
precheck_recovery() {
  local verb=$1 tag=$2 floor hint=
  local -a check=(recovery-check)
  floor=$(record get-floor)
  if [[ -n $floor ]]; then
    valid_head "$floor" || die "recovery_floor in the release record is malformed ('$floor'); nothing was stopped, started or changed"
    check+=(--expected-head "$floor")
  fi
  recovery_cli "$3" "$4" "${check[@]}"
  if ((RC_EXIT != 0)); then
    case $RC_EXIT in
      2) hint="this image cannot run recovery-check (built before the recovery record existed?)" ;;
      10) hint="set the IDEAPOT_RECOVERY_S3_* variables; the pilot cannot run without a recovery record" ;;
      11) hint="the record is not initialised: run scripts/pilot-release.sh recovery-init $tag once (first-time set-up), or repair the store" ;;
      14) hint="the record is older than, or forked from, the last head this installation confirmed (${floor:-none}); this is not the store the pilot wrote to, or recent segments are lost" ;;
      15) hint="the record store is unreachable; fix it first" ;;
      *) hint="the record is damaged or discontinuous; do not continue (docs/pilot-operations.md, Recovery record)" ;;
    esac
    echo "$verb $tag REFUSED: the recovery record does not check out: $(recovery_exit_class "$RC_EXIT") (exit $RC_EXIT): $(last_line "$RC_OUT")" >&2
    echo "$hint" >&2
    echo "nothing was stopped, started or changed" >&2
    exit 1
  fi
  RECOVERY_LINE=$(recovery_ok_line recovery-check "$RC_OUT") && RECOVERY_HEAD=$(recovery_field "$RECOVERY_LINE" head) && valid_head "$RECOVERY_HEAD" \
    || die "unexpected recovery-check output: $(last_line "$RC_OUT"); nothing was stopped, started or changed"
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
  # The recovery record must verify BEFORE anything is stopped, started or migrated: a missing, corrupt or discontinuous
  # record would let the promoted release serve data whose withdrawals cannot be proven.
  precheck_recovery promote "$tag" "$id" "$config"
  echo "promote $tag: recovery record ok ($RECOVERY_LINE)"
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
  record set-recovery "$tag" "$RECOVERY_HEAD"
  # Documented order: the explicit migrate step with the new image, then the services (the app's own entry migrates too).
  compose "$id" "$config" run --rm --no-deps -T app /app/cli migrate || die "migrate failed with $(image_ref "$tag"); app, daemon and proxy stay stopped"
  start_stack "$id" "$config"
  record current "$tag"
  record advance-floor "$RECOVERY_HEAD"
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

# recovery-init <tag>: creates the genesis segment of the recovery record (first-time set-up; the record store is the
# IDEAPOT_RECOVERY_S3_* bucket) with the CLI of that release's image. It needs no database and starts nothing; an existing
# record is never touched (the CLI refuses).
cmd_recovery_init() {
  local tag=$1 id config
  valid_tag "$tag" || die "invalid tag '$tag'"
  take_lock
  refuse_incomplete_restore
  id=$(resolve_tag "$tag")
  config=$(snapshot_config config "$id") || die "could not snapshot config/"
  recovery_cli "$id" "$config" recovery-init
  if ((RC_EXIT != 0)); then
    if ((RC_EXIT == 11)); then die "recovery-init refused: the record already exists or the store rejected the creation (exit 11): $(last_line "$RC_OUT")"; fi
    die "recovery-init FAILED: $(recovery_exit_class "$RC_EXIT") (exit $RC_EXIT): $(last_line "$RC_OUT")"
  fi
  recovery_ok_line recovery-init "$RC_OUT" || die "unexpected recovery-init output: $(last_line "$RC_OUT")"
  echo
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
  # The target must also see a recovery record not older than the last confirmed head, before anything is stopped.
  precheck_recovery rollback "$target" "$id" "$config"
  echo "rollback $target: recovery record ok ($RECOVERY_LINE)"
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
  record set-recovery "$target" "$RECOVERY_HEAD"
  record advance-floor "$RECOVERY_HEAD"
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
  local context accepted
  record dump
  accepted=$(state_dir)/restore-cutoff-accepted
  if [[ -e $accepted ]]; then
    echo "restore-cutoff-accepted (an --import-record restore was accepted without proof of what happened after its backup):"
    sed 's/^/  /' "$accepted"
  fi
  if context=$(current_context); then compose "${context% *}" "${context#* }" ps; else compose none "$PWD/config" ps; fi
}

# compose passthrough with the environment of the current release. A subcommand that can start a service (up, start, run,
# restart, create) holds the release lock for the whole command (unless the caller holds it itself and says so with
# IDEAPOT_PILOT_LOCK_HELD=1, scripts/pilot-secrets.sh rotate-db-password), so a restore cannot interleave, and is refused
# when another operation holds it. While the `restore-incomplete` marker exists the passthrough fails closed: only
# `compose <verb> ...` with the verb as the FIRST argument and in the allowlist runs; global options before the verb, unknown
# verbs and everything else are refused. Promote and rollback are the supported way to start services.
cmd_compose() {
  local context verb
  context=$(current_context) || die "no current release recorded"
  verb=$(compose_verb "$@") || verb=
  if starts_services "$verb" && [[ ${IDEAPOT_PILOT_LOCK_HELD:-} != 1 ]]; then take_lock; fi
  # Checked under the lock (for a start): a restore that began meanwhile has left its marker.
  if restore_marker_present && ! compose_allowed_during_restore "$@"; then
    echo "pilot-release: while a restore is incomplete only 'compose <verb> ...' with the verb as the first argument and one of ps, logs, config, images, ls, top, version, exec, stop, down, rm is allowed" >&2
    refuse_incomplete_restore
  fi
  compose "${context% *}" "${context#* }" "$@"
}

# ---------------------------------------------------------------------------------------------------------------------
# Self-test
# ---------------------------------------------------------------------------------------------------------------------

# recovery_selftest <dir>: the recovery branches (promote pre-check, compose fence, recovery-init) against a scripted fake
# `docker` (a shell function shadows the binary). Returns the number of the first failing step. Each scenario runs in a
# subshell because the failure paths exit.
recovery_selftest() {
  local dir=$1 head out rc log root n
  head=5:$(printf 'd%.0s' {1..64})
  root=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd -P)
  mkdir -p "$dir/rs" || return 1
  FAKE_LOG=$dir/rs/fake.log
  docker() {
    printf '%s\n' "$*" >> "$FAKE_LOG"
    case "$*" in
      *" up "*) if ( exec 9>> "$IDEAPOT_PILOT_STATE_DIR/lock"; flock -n 9 ) 2> /dev/null; then echo LOCK-FREE >> "$FAKE_LOG"; else echo LOCK-HELD >> "$FAKE_LOG"; fi ;;
      "image inspect --format {{.Id}} ideapot-pilot:"*) echo sha256:fakeid ;;
      "run --rm --entrypoint /app/cli sha256:fakeid db-state --embedded") echo '{"migrations_embedded_max":19,"event_schema_supported_max":1}' ;;
      *"/app/cli recovery-check"*) printf '%s\n' "${FAKE_CHECK_OUT-recovery-check: ok head=$head segments=2 effects=1 pending=na}"; return "${FAKE_CHECK_RC:-0}" ;;
      *"/app/cli recovery-init"*) printf '%s\n' "${FAKE_INIT_OUT-recovery-init: ok installation=00000000-0000-0000-0000-000000000001 head=0:$head}"; return "${FAKE_INIT_RC:-0}" ;;
      *"-tA -v ON_ERROR_STOP=1"*) echo f ;;
    esac
    return 0
  }
  # scenario <state-name> <function and arguments...> [with VAR=value in the environment of the caller]: sets out, rc, log.
  scenario() {
    local state=$1
    shift
    : > "$FAKE_LOG"
    rc=0
    out=$(
      (
        export IDEAPOT_PILOT_STATE_DIR=$dir/rs/$state
        cd "$root"
        "$@"
      ) 2>&1
    ) || rc=$?
    log=$(cat "$FAKE_LOG")
  }
  # One release recorded as current, so that `compose` has a context.
  ( export IDEAPOT_PILOT_STATE_DIR=$dir/rs/s1; ensure_state_dir && record put r1 sha256:fakeid 19 1 "$dir/rs/cfg" && record current r1 ) || return 1

  # promote: the recovery check comes first; its failure changes nothing, whatever the class.
  scenario s2 cmd_promote t1
  [[ $rc == 0 && $out == *"recovery record ok"* ]] || return 11
  [[ $(grep -n 'recovery-check' <<< "$log" | head -n 1 | cut -d: -f1) -lt $(grep -n ' rm -sf ' <<< "$log" | head -n 1 | cut -d: -f1) ]] || return 12
  [[ $log != *"--with-db"* ]] || return 13
  [[ $(IDEAPOT_PILOT_STATE_DIR=$dir/rs/s2 record get t1 recovery_head) == "$head" ]] || return 14
  for n in 11 12 13 15; do
    FAKE_CHECK_RC=$n FAKE_CHECK_OUT="recovery-check: FAIL x: detail" scenario "s3-$n" cmd_promote t1
    [[ $rc == 1 && $out == *"REFUSED"* && $out == *"(exit $n)"* && $out == *"$(recovery_exit_class "$n")"* ]] || return 15
    [[ $log != *" rm -sf "* && $log != *" up "* && $log != *"/app/cli migrate"* && $log != *"-tA -v ON_ERROR_STOP=1"* ]] || return 16
    [[ -z $(IDEAPOT_PILOT_STATE_DIR=$dir/rs/s3-$n record get-current) ]] || return 17
  done
  FAKE_CHECK_RC=11 FAKE_CHECK_OUT="recovery-check: FAIL missing: not initialised" scenario s4 cmd_promote t1
  [[ $out == *"recovery-init"* ]] || return 18
  FAKE_CHECK_OUT=garbage scenario s5 cmd_promote t1
  [[ $rc == 1 && $out == *"unexpected recovery-check output"* && $log != *" rm -sf "* ]] || return 19
  # An incomplete restore refuses before anything, the recovery check included.
  mkdir -p "$dir/rs/s6" && : > "$dir/rs/s6/restore-incomplete" || return 1
  scenario s6 cmd_promote t1
  [[ $rc == 1 && $out == *"did not complete"* && $log != *recovery-check* && $log != *" rm -sf "* ]] || return 21

  # compose passthrough: while the marker exists, every service-starting verb is refused, the others still work.
  cp -a "$dir/rs/s1" "$dir/rs/s7" && sed -i "s|$dir/rs/s1|$dir/rs/s7|g" "$dir/rs/s7/releases.json" || return 1
  : > "$dir/rs/s7/restore-incomplete"
  for n in "up -d app" "start app" "restart app" "run --rm app /app/cli migrate" "create app" "-p other up -d" "--profile x up" \
    "--progress plain up" "--progress x up -d" "-f x up" "watch" "UP" "-p x" "" "up"; do
    # Intentional word splitting of the argument list.
    # shellcheck disable=SC2086
    scenario s7 cmd_compose $n
    [[ $rc == 1 && $out == *"did not complete"* && $log != *"compose "* ]] || return 22
  done
  IDEAPOT_PILOT_LOCK_HELD=1 scenario s7 cmd_compose up -d app
  [[ $rc == 1 && $out == *"did not complete"* && $log != *"compose "* ]] || return 23
  for n in "ps" "logs app" "config" "images" "ls" "top" "version" "down" "stop app" "rm -sf proxy daemon app" "exec -T postgres true"; do
    # shellcheck disable=SC2086
    scenario s7 cmd_compose $n
    [[ $rc == 0 && $log == *" ${n%% *}"* ]] || return 24
  done
  rm -f "$dir/rs/s7/restore-incomplete"
  scenario s7 cmd_compose up -d app
  [[ $rc == 0 && $log == *" up -d app"* && $log == *LOCK-HELD* && $log != *LOCK-FREE* ]] || return 25
  # A service start through compose waits for nobody: another operation holding the lock refuses it.
  flock -n "$dir/rs/s7/lock" sleep 3 &
  sleep 0.5
  scenario s7 cmd_compose up -d app
  [[ $rc == 1 && $out == *"another release operation is running"* && $log != *"compose "* ]] || return 26
  wait || true

  # recovery-init: the CLI's one line is printed; its failure is named and exits non-zero.
  scenario s8 cmd_recovery_init t1
  [[ $rc == 0 && $out == *"recovery-init: ok installation="* && $log == *"/app/cli recovery-init"* && $log != *" rm -sf "* ]] || return 31
  FAKE_INIT_RC=11 FAKE_INIT_OUT="recovery-init: FAIL rejected: the record already exists" scenario s9 cmd_recovery_init t1
  [[ $rc == 1 && $out == *"already"* ]] || return 32
  FAKE_INIT_RC=10 FAKE_INIT_OUT="recovery-init: FAIL not-configured: endpoint unset" scenario s10 cmd_recovery_init t1
  [[ $rc == 1 && $out == *"not-configured"* ]] || return 33
  # The recorded floor: promote and rollback pass it as --expected-head; it only ever advances.
  ( export IDEAPOT_PILOT_STATE_DIR=$dir/rs/s11; ensure_state_dir && mkdir -p "$dir/rs/cfg0" \
    && record put t0 sha256:fakeid 19 1 "$dir/rs/cfg0" && record put r1 sha256:cur 19 1 "$dir/rs/cfg" && record current r1 \
    && record set-diagnostic sha256:diag && record advance-floor "$head" ) || return 1
  FAKE_CHECK_RC=14 FAKE_CHECK_OUT="recovery-check: FAIL stale: older than expected" scenario s11 cmd_rollback t0
  [[ $rc == 1 && $out == *"rollback t0 REFUSED"* && $out == *"stale-or-forked (exit 14)"* && $log == *"recovery-check --expected-head $head"* ]] || return 41
  [[ $log != *" rm -sf "* && $log != *" up "* && $log != *"db-state"* ]] || return 42
  [[ $(IDEAPOT_PILOT_STATE_DIR=$dir/rs/s11 record get-current) == r1 ]] || return 43
  scenario s11 cmd_rollback t0
  [[ $(grep -n 'recovery-check' <<< "$log" | head -n 1 | cut -d: -f1) -lt $(grep -n ' rm -sf ' <<< "$log" | head -n 1 | cut -d: -f1) && $log == *"recovery-check --expected-head $head"* ]] || return 44
  FAKE_CHECK_RC=11 FAKE_CHECK_OUT="recovery-check: FAIL missing: x" scenario s11 cmd_rollback t0
  [[ $rc == 1 && $log != *" rm -sf "* ]] || return 45
  # promote with a floor passes it; a first promotion (no floor) passes none; the floor never goes down.
  ( export IDEAPOT_PILOT_STATE_DIR=$dir/rs/s13; ensure_state_dir && record advance-floor "9:$(printf 'e%.0s' {1..64})" ) || return 1
  scenario s13 cmd_promote t1
  [[ $log == *"recovery-check --expected-head 9:"* ]] || return 46
  [[ $(IDEAPOT_PILOT_STATE_DIR=$dir/rs/s13 record get-floor) == "9:$(printf 'e%.0s' {1..64})" ]] || return 47
  [[ $(IDEAPOT_PILOT_STATE_DIR=$dir/rs/s2 record get-floor) == "$head" ]] || return 48
  rc=0
  (
    export IDEAPOT_PILOT_STATE_DIR=$dir/rs/s12
    ensure_state_dir || exit 1
    [[ -z $(record get-floor) ]] || exit 2
    record advance-floor "3:$(printf 'a%.0s' {1..64})" || exit 3
    record advance-floor "2:$(printf 'b%.0s' {1..64})" || exit 4
    [[ $(record get-floor) == "3:$(printf 'a%.0s' {1..64})" ]] || exit 5
    record advance-floor "4:$(printf 'c%.0s' {1..64})" || exit 6
    record put x sha256:x 1 1 /c || exit 7
    [[ $(record get-floor) == "4:$(printf 'c%.0s' {1..64})" ]] || exit 8
    if record advance-floor junk 2> /dev/null; then exit 9; fi
  ) || rc=$?
  ((rc == 0)) || return $((50 + rc))
  unset -f docker scenario
  return 0
}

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
  recovery_selftest "$dir" || { echo "self-test: recovery step $?" >&2; rm -rf -- "$dir"; return 1; }
  rm -rf -- "$dir"
  valid_tag "rehearsal-a.1" && ! valid_tag "../x" && ! valid_tag "a b" || { echo "self-test: valid_tag" >&2; return 1; }
  echo "pilot-release self-test ok"
}

usage() {
  echo "usage: $0 promote <tag> | rollback <tag> | register <tag> <migrations_max> <event_schema_max> | recovery-init <tag> | status | compose <args...> | --self-test" >&2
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
  recovery-init) (($# == 2)) || usage; cmd_recovery_init "$2" ;;
  status) (($# == 1)) || usage; cmd_status ;;
  compose) shift; (($# >= 1)) || usage; cmd_compose "$@" ;;
  *) usage ;;
esac
