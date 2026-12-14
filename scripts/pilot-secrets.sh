#!/usr/bin/env bash
# Pilot secret operations: rotate the PostgreSQL password, revoke sessions, and prove that a password is accepted or refused.
# The inventory of every secret, where it is read and what its rotation costs is in docs/pilot-operations.md (Secrets).
# The recovery record's S3 key (IDEAPOT_RECOVERY_S3_ACCESS_KEY_ID / _SECRET_ACCESS_KEY, 13.18) is a separate secret from the
# attachment key; it is rotated by hand like the S3 key (same table), not by this script. A restore in progress (the
# `restore-incomplete` marker) makes `rotate-db-password --recreate` fail at the compose fence of the release script.
#
# usage: scripts/pilot-secrets.sh rotate-db-password [--env-file <file>] [--recreate] [--save-old-to <file>]
#        scripts/pilot-secrets.sh revoke-sessions (--all | --account <handle>) [--env-file <file>]
#        scripts/pilot-secrets.sh verify-old-password <old-password-file> [--env-file <file>]
#        scripts/pilot-secrets.sh check-password <password-file> [--env-file <file>]
#        scripts/pilot-secrets.sh --self-test
#
# Every Compose call goes through `scripts/pilot-release.sh compose` (the current release's image and configuration
# snapshot, the caller's COMPOSE_PROJECT_NAME and IDEAPOT_PILOT_* variables), so a release must be recorded and postgres
# running. `--env-file` is passed to Compose as well, so the file that is rewritten is the file the stack reads; a
# POSTGRES_PASSWORD already exported in the shell would override it, so rotation refuses to run then. The env file must
# hold plain `KEY=value` lines (no inline comments, no `${...}` interpolation in the password line).
#
# rotate-db-password holds the release lock (the file scripts/pilot-release.sh locks) for the whole command: read, checks,
# staging, ALTER ROLE, rename and recreate. Order: (1) the password read from the env file must authenticate over TCP from
# a separate container, else nothing is changed; (2) a new 32-byte password (`openssl rand -hex 32`) is written to a staged
# file next to the env file (mode 0600, every other line kept, every write checked), BEFORE the database is touched;
# (3) ALTER ROLE runs inside the postgres service with the SQL on stdin (the password is in no process list);
# (4) the staged file replaces the env file by an atomic rename; (5) with --recreate, app and daemon are recreated so they
# read the new value. The password is never printed. If ALTER ROLE ends in an AMBIGUOUS way (connection lost, no clear
# SQL error), the staged file is kept and its path printed: the outcome is unknown until `check-password` shows which
# password the server accepts. Staged material is deleted only after a confirmed SQL refusal or full success.
# Note: the `POSTGRES_PASSWORD` environment variable of the postgres service only matters when the data directory is first
# initialised; afterwards the role's stored password is what counts, which is why ALTER ROLE is the rotation. Without
# --recreate the running app and daemon keep their open connections but cannot open new ones until recreated.
# --save-old-to creates (exclusively, mode 0600) a file with the previous value for `verify-old-password`; delete it after.
set -euo pipefail

ROOT=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd -P)
ORIG_PWD=$PWD

die() { echo "pilot-secrets: $*" >&2; exit 1; }

usage() {
  cat >&2 << EOF
usage: $0 rotate-db-password [--env-file <file>] [--recreate] [--save-old-to <file>]
       $0 revoke-sessions (--all | --account <handle>) [--env-file <file>]
       $0 verify-old-password <old-password-file> [--env-file <file>]
       $0 check-password <password-file> [--env-file <file>]
       $0 --self-test
EOF
  exit 2
}

# ---------------------------------------------------------------------------------------------------------------------
# Pure logic (exercised by --self-test without Docker)
# ---------------------------------------------------------------------------------------------------------------------

# abs_path <path>: absolute, relative to the directory the script was started in (symbolic links are not resolved).
abs_path() { if [[ $1 == /* ]]; then printf '%s' "$1"; else printf '%s/%s' "$ORIG_PWD" "$1"; fi; }

# env_has_key <file> <key>: the file has a `KEY=` line.
env_has_key() { grep -q "^$2=" "$1"; }

# env_value <file> <key>: the value of the last `KEY=` line, one pair of surrounding quotes removed.
env_value() {
  local line value= found=0
  while IFS= read -r line || [[ -n $line ]]; do
    if [[ $line == "$2="* ]]; then value=${line#*=} found=1; fi
  done < "$1"
  ((found)) || return 1
  if [[ $value == \"*\" && ${#value} -ge 2 ]] || [[ $value == \'*\' && ${#value} -ge 2 ]]; then value=${value:1:${#value}-2}; fi
  printf '%s' "$value"
}

# render_env <source> <key> <value> <dest>: <dest> (mode 0600) holds <source> with every `KEY=` line replaced by
# `KEY=<value>`; all other lines are kept as they are. Every write is checked and the function returns non-zero on the
# first failure (it never relies on errexit, so it is safe on the left of `||`), when no line was replaced, or when the
# replaced line cannot be read back. The result is flushed to disk before returning.
render_env() {
  local src=$1 key=$2 value=$3 dest=$4 line replaced=0
  ( umask 077; : > "$dest" ) || return 1
  chmod 0600 "$dest" || return 1
  while IFS= read -r line || [[ -n $line ]]; do
    if [[ $line == "$key="* ]]; then
      printf '%s=%s\n' "$key" "$value" >&3 || return 1
      replaced=1
    else
      printf '%s\n' "$line" >&3 || return 1
    fi
  done < "$src" 3>> "$dest" || return 1
  ((replaced)) || return 1
  grep -qxF -- "$key=$value" "$dest" || return 1
  sync -- "$dest" || return 1
}

# write_exclusive <path> <content>: create the file (mode 0600) and refuse when it exists (noclobber).
write_exclusive() { ( set -o noclobber; umask 077; printf '%s\n' "$2" > "$1" ); }

# check_save_old <path> <env-file>: the old-password file must not exist (not even as a symbolic link), must not be the
# env file, and must lie outside the checkout. Prints the reason and returns 1 otherwise.
check_save_old() {
  local raw=$1 env=$2 resolved
  if [[ -e $raw || -L $raw ]]; then echo "$raw already exists (or is a symbolic link); refusing to overwrite it" >&2; return 1; fi
  resolved=$(realpath -m -- "$raw")
  if [[ $resolved == "$(realpath -m -- "$env")" ]]; then echo "$raw is the env file" >&2; return 1; fi
  if [[ $resolved == "$ROOT" || $resolved == "$ROOT"/* ]]; then echo "$raw is inside the repository checkout; keep the old password outside it" >&2; return 1; fi
  [[ -d $(dirname "$resolved") ]] || { echo "the directory of $raw does not exist" >&2; return 1; }
}

# classify_alter <psql-exit-code> <output>: ok (0), refused (psql's exit 3: the server answered with an SQL error, so the
# role is unchanged), unknown (anything else: connection lost, no clear SQL error).
classify_alter() {
  if (($1 == 0)); then echo ok
  elif (($1 == 3)) && [[ $2 == *"ERROR:"* ]]; then echo refused
  else echo unknown
  fi
}

# classify_auth_result <exit-code> <output>: 0 when the connection was refused for a wrong password, 1 when the connection
# succeeded, 2 when the failure says nothing about the password.
classify_auth_result() {
  if (($1 == 0)); then return 1; fi
  if [[ $2 == *"password authentication failed"* ]]; then return 0; fi
  return 2
}

# ---------------------------------------------------------------------------------------------------------------------
# Compose access, locks
# ---------------------------------------------------------------------------------------------------------------------

ENV_FILE=
# rcompose <compose args...>: the current release's stack, with the env file when one was named.
rcompose() {
  local -a env_args=()
  if [[ -n $ENV_FILE ]]; then env_args=(--env-file "$ENV_FILE"); fi
  "$ROOT/scripts/pilot-release.sh" compose "${env_args[@]}" "$@"
}

# take_release_lock: the file scripts/pilot-release.sh locks, held (fd 8) until this process ends; opened for append and
# never through a symbolic link. The release script's `compose` refuses to start services while another operation holds
# the lock, so the holder says so with IDEAPOT_PILOT_LOCK_HELD=1.
take_release_lock() {
  local dir=${IDEAPOT_PILOT_STATE_DIR:-$HOME/.local/state/ideapot-pilot} lock
  mkdir -p "$dir" && chmod 0700 "$dir" || die "cannot prepare $dir"
  lock=$dir/lock
  [[ ! -L $lock ]] || die "$lock is a symbolic link; refusing"
  exec 8>> "$lock"
  flock -n 8 || die "a release operation is running (the release script's lock is held)"
  export IDEAPOT_PILOT_LOCK_HELD=1
}

# psql_stdin: the SQL on stdin runs against the project's database inside the postgres service.
psql_stdin() {
  rcompose exec -T postgres sh -c 'psql -tA -v ON_ERROR_STOP=1 -v "u=$POSTGRES_USER" -U "$POSTGRES_USER" -d "$POSTGRES_DB"'
}

# psql_handle <handle>: as psql_stdin with the handle bound as the psql variable `handle` (use :'handle' in the SQL).
psql_handle() {
  rcompose exec -T postgres sh -c 'psql -tA -v ON_ERROR_STOP=1 -v "handle=$1" -U "$POSTGRES_USER" -d "$POSTGRES_DB"' sh "$1"
}

last_line() { printf '%s\n' "$1" | awk 'NF { line = $0 } END { print line }'; }

# tcp_probe <password>: one FRESH connection from a separate one-off container, over the network (`-h postgres`): the
# official image trusts 127.0.0.1 inside its own container, so a check from there proves nothing. Sets PROBE_STATUS and
# PROBE_OUT (the password redacted). PGPASSWORD is passed by name (`-e PGPASSWORD`): its value is in this process's
# environment only.
PROBE_STATUS=0 PROBE_OUT=
tcp_probe() {
  local pw=$1 out status=0
  out=$(PGPASSWORD=$pw rcompose run --rm --no-deps -T -e PGPASSWORD postgres \
    sh -c 'psql -w -h postgres -U "$POSTGRES_USER" -d "$POSTGRES_DB" -c "select 1"' 2>&1) || status=$?
  PROBE_STATUS=$status PROBE_OUT=${out//"$pw"/[redacted]}
}

# ---------------------------------------------------------------------------------------------------------------------
# Commands
# ---------------------------------------------------------------------------------------------------------------------

cmd_rotate() {
  local env_file=$ROOT/.env recreate=0 save_old='' old new tmp out alter_rc=0
  while (($#)); do
    case $1 in
      --env-file) (($# >= 2)) || usage; env_file=$(realpath -m -- "$(abs_path "$2")"); shift 2 ;;
      --recreate) recreate=1; shift ;;
      --save-old-to) (($# >= 2)) || usage; save_old=$(abs_path "$2"); shift 2 ;;
      *) usage ;;
    esac
  done
  [[ -z ${POSTGRES_PASSWORD+x} ]] || die "POSTGRES_PASSWORD is set in the environment and would override the env file; unset it first"
  [[ -f $env_file ]] || die "$env_file does not exist"
  env_has_key "$env_file" POSTGRES_PASSWORD || die "$env_file has no POSTGRES_PASSWORD= line; refusing (nothing was changed)"
  command -v openssl > /dev/null || die "openssl is required"
  command -v docker > /dev/null || die "docker is required"
  if [[ -n $save_old ]]; then check_save_old "$save_old" "$env_file" || die "invalid --save-old-to; nothing was changed"; fi
  ENV_FILE=$env_file
  take_release_lock
  old=$(env_value "$env_file" POSTGRES_PASSWORD)
  [[ -n $old ]] || die "POSTGRES_PASSWORD in $env_file is empty; nothing was changed"
  # The value read from the file must be the password the server really has.
  tcp_probe "$old"
  if ((PROBE_STATUS != 0)); then
    die "the password read from $env_file does not authenticate over TCP (inline comments, quotes or \${...} interpolation in the value are not understood: .env values must be plain KEY=value lines; or the server is down). Nothing was changed: $(last_line "$PROBE_OUT")"
  fi
  new=$(openssl rand -hex 32) && [[ ${#new} == 64 ]] || die "could not generate a password"
  tmp=$(mktemp "$(dirname "$env_file")/.env-rotate.XXXXXX") || die "cannot stage the new env file next to $env_file; nothing was changed"
  # Everything that can fail locally happens before the database is touched.
  if ! render_env "$env_file" POSTGRES_PASSWORD "$new" "$tmp"; then
    rm -f -- "$tmp"
    die "could not write the staged env file (disk full or permissions?); nothing was changed"
  fi
  if [[ -n $save_old ]]; then
    if ! write_exclusive "$save_old" "$old"; then
      rm -f -- "$tmp"
      die "could not create $save_old exclusively; nothing was changed"
    fi
    chmod 0600 "$save_old" || { rm -f -- "$tmp" "$save_old"; die "could not protect $save_old; nothing was changed"; }
  fi
  # The password travels in the SQL on stdin (printf is a shell builtin: nothing in a process list).
  out=$(printf '\\set pw '"'"'%s'"'"'\nALTER ROLE :"u" PASSWORD :'"'"'pw'"'"';\n' "$new" | psql_stdin 2>&1) || alter_rc=$?
  out=${out//"$new"/[redacted]}
  case $(classify_alter "$alter_rc" "$out") in
    ok) ;;
    refused)
      rm -f -- "$tmp"
      if [[ -n $save_old ]]; then rm -f -- "$save_old"; fi
      die "the database refused ALTER ROLE; the old password is still valid and $env_file is unchanged: $(last_line "$out")"
      ;;
    *)
      echo "pilot-secrets: ALTER ROLE ended in an AMBIGUOUS way (exit $alter_rc: $(last_line "$out")). The role's password may or may not have changed; $env_file is UNCHANGED." >&2
      echo "pilot-secrets: the staged env file with the NEW password is kept: $tmp (mode 0600). Do not delete it until you know." >&2
      echo "pilot-secrets: to find out, run 'scripts/pilot-secrets.sh check-password <file holding the old password>' and the same with a file holding the new one: if the NEW password is accepted, move $tmp over $env_file and recreate app and daemon; if the OLD one is accepted, the change did not happen: delete $tmp." >&2
      exit 1
      ;;
  esac
  mv -f -- "$tmp" "$env_file" || die "ALTER ROLE succeeded but $env_file could not be replaced; the new password is in $tmp (mode 0600): move it over $env_file by hand and recreate app and daemon"
  echo "rotate-db-password: the role's password was changed and POSTGRES_PASSWORD in $env_file was replaced (mode 0600; the value is not printed)"
  if ((recreate)); then
    rcompose up -d --no-deps --force-recreate --wait --wait-timeout "${IDEAPOT_PILOT_WAIT_TIMEOUT:-180}" app daemon || die "app and daemon did not come back healthy with the new password"
    echo "rotate-db-password: app and daemon recreated with the new password"
  else
    echo "rotate-db-password: app and daemon still hold the OLD password in their environment: recreate them now (scripts/pilot-release.sh compose up -d --no-deps --force-recreate app daemon)"
  fi
  if [[ -n $save_old ]]; then echo "rotate-db-password: the old password is in $save_old (mode 0600); delete it after verify-old-password"; fi
}

cmd_revoke() {
  local mode='' handle='' out count exists
  while (($#)); do
    case $1 in
      --all) [[ -z $mode ]] || usage; mode=all; shift ;;
      --account) [[ -z $mode ]] || usage; (($# >= 2)) || usage; mode=account handle=$2; shift 2 ;;
      --env-file) (($# >= 2)) || usage; ENV_FILE=$(realpath -m -- "$(abs_path "$2")"); shift 2 ;;
      *) usage ;;
    esac
  done
  [[ -n $mode ]] || usage
  command -v docker > /dev/null || die "docker is required"
  if [[ $mode == all ]]; then
    out=$(printf 'UPDATE auth_sessions SET revoked_at = now() WHERE revoked_at IS NULL;\n' | psql_stdin) || die "could not revoke the sessions"
  else
    [[ -n $handle ]] || die "an empty handle"
    # The handle is a bound psql variable: it is never part of the SQL text, whatever characters it holds.
    exists=$(printf "SELECT count(*) FROM accounts WHERE handle = :'handle';\n" | psql_handle "$handle") || die "could not look up the account"
    [[ $(last_line "$exists") == 1 ]] || die "no account with that handle; nothing was revoked"
    out=$(printf "UPDATE auth_sessions SET revoked_at = now() WHERE revoked_at IS NULL AND account_id IN (SELECT account_id FROM accounts WHERE handle = :'handle');\n" \
      | psql_handle "$handle") || die "could not revoke the sessions"
  fi
  [[ $(last_line "$out") =~ ^UPDATE\ ([0-9]+)$ ]] || die "unexpected answer: $out"
  count=${BASH_REMATCH[1]}
  echo "revoked $count session(s)"
}

# read_password_file <file>: the first line of the file (never printed).
read_password_file() {
  local value=
  [[ -f $1 ]] || die "the password file $1 does not exist"
  IFS= read -r value < "$1" || [[ -n $value ]] || die "the password file is empty"
  [[ -n $value ]] || die "the password file is empty"
  printf '%s' "$value"
}

parse_file_and_env() { # sets FILE_ARG and ENV_FILE
  FILE_ARG=
  while (($#)); do
    case $1 in
      --env-file) (($# >= 2)) || usage; ENV_FILE=$(realpath -m -- "$(abs_path "$2")"); shift 2 ;;
      -*) usage ;;
      *) [[ -z $FILE_ARG ]] || usage; FILE_ARG=$(abs_path "$1"); shift ;;
    esac
  done
  [[ -n $FILE_ARG ]] || usage
  command -v docker > /dev/null || die "docker is required"
}

# verify-old-password: exit 0 only when the server REFUSES the password (an authentication failure).
cmd_verify_old() {
  local FILE_ARG
  parse_file_and_env "$@"
  tcp_probe "$(read_password_file "$FILE_ARG")"
  if classify_auth_result "$PROBE_STATUS" "$PROBE_OUT"; then
    echo "verify-old-password: the old password is refused (password authentication failed)"
    return 0
  fi
  case $? in
    1) echo "verify-old-password: the OLD password was ACCEPTED: the rotation did not take effect" >&2 ;;
    *) echo "verify-old-password: inconclusive (the failure is not an authentication failure): $(last_line "$PROBE_OUT")" >&2 ;;
  esac
  return 1
}

# check-password: which way the server answers a password: exit 0 accepted, 1 refused, 2 inconclusive.
cmd_check_password() {
  local FILE_ARG
  parse_file_and_env "$@"
  tcp_probe "$(read_password_file "$FILE_ARG")"
  if classify_auth_result "$PROBE_STATUS" "$PROBE_OUT"; then echo "check-password: refused"; return 1; fi
  case $? in
    1) echo "check-password: accepted"; return 0 ;;
    *) echo "check-password: inconclusive: $(last_line "$PROBE_OUT")" >&2; return 2 ;;
  esac
}

# ---------------------------------------------------------------------------------------------------------------------
# Self-test
# ---------------------------------------------------------------------------------------------------------------------

self_test() {
  local dir out rc
  dir=$(mktemp -d)
  printf '# comment\nA=1\nPOSTGRES_PASSWORD=oldpass\nXPOSTGRES_PASSWORD=keep\nB="two words"\nPOSTGRES_PASSWORD_EXTRA=keep2' > "$dir/env"
  chmod 0644 "$dir/env"
  [[ $(env_value "$dir/env" POSTGRES_PASSWORD) == oldpass ]] || { echo "self-test: env_value" >&2; rm -rf -- "$dir"; return 1; }
  [[ $(env_value "$dir/env" B) == "two words" ]] || { echo "self-test: env_value must strip quotes" >&2; rm -rf -- "$dir"; return 1; }
  rc=0
  render_env "$dir/env" POSTGRES_PASSWORD newpass "$dir/out" || rc=$?
  [[ $rc == 0 && $(stat -c %a "$dir/out") == 600 ]] || { echo "self-test: render_env result or mode" >&2; rm -rf -- "$dir"; return 1; }
  [[ $(cat "$dir/out") == $'# comment\nA=1\nPOSTGRES_PASSWORD=newpass\nXPOSTGRES_PASSWORD=keep\nB="two words"\nPOSTGRES_PASSWORD_EXTRA=keep2' ]] \
    || { echo "self-test: render_env must replace only the key's line and keep the rest" >&2; rm -rf -- "$dir"; return 1; }
  rc=0
  render_env "$dir/env" NOT_THERE x "$dir/out2" 2> /dev/null || rc=$?
  [[ $rc != 0 ]] || { echo "self-test: render_env must fail when the key is absent" >&2; rm -rf -- "$dir"; return 1; }
  rc=0
  render_env "$dir/env" POSTGRES_PASSWORD x "$dir/no-such-dir/out" 2> /dev/null || rc=$?
  [[ $rc != 0 ]] || { echo "self-test: render_env must fail when the destination cannot be written" >&2; rm -rf -- "$dir"; return 1; }
  rc=0
  render_env "$dir/env" POSTGRES_PASSWORD x /dev/full 2> /dev/null || rc=$?
  [[ $rc != 0 ]] || { echo "self-test: render_env must fail on a write error (/dev/full)" >&2; rm -rf -- "$dir"; return 1; }
  env_has_key "$dir/env" POSTGRES_PASSWORD && ! env_has_key "$dir/env" NOT_THERE || { echo "self-test: env_has_key" >&2; rm -rf -- "$dir"; return 1; }
  # --save-old-to: exclusive creation, no existing file, no symlink, not the env file, not inside the checkout.
  write_exclusive "$dir/old" secret && [[ $(stat -c %a "$dir/old") == 600 && $(cat "$dir/old") == secret ]] || { echo "self-test: write_exclusive" >&2; rm -rf -- "$dir"; return 1; }
  rc=0
  write_exclusive "$dir/old" other 2> /dev/null || rc=$?
  [[ $rc != 0 && $(cat "$dir/old") == secret ]] || { echo "self-test: write_exclusive must not overwrite" >&2; rm -rf -- "$dir"; return 1; }
  check_save_old "$dir/fresh" "$dir/env" || { echo "self-test: check_save_old must accept a fresh path" >&2; rm -rf -- "$dir"; return 1; }
  ln -s "$dir/nowhere" "$dir/dangling"
  ! check_save_old "$dir/old" "$dir/env" 2> /dev/null && ! check_save_old "$dir/dangling" "$dir/env" 2> /dev/null \
    && ! check_save_old "$dir/envlink/../env" "$dir/env" 2> /dev/null && ! check_save_old "$dir/env" "$dir/env" 2> /dev/null \
    && ! check_save_old "$ROOT/old-password-test" "$dir/env" 2> /dev/null && ! check_save_old "$dir/missing-dir/x" "$dir/env" 2> /dev/null \
    || { echo "self-test: check_save_old must refuse an existing file, a symlink, the env file, the checkout and a missing directory" >&2; rm -rf -- "$dir"; return 1; }
  # ALTER ROLE outcomes: only psql's exit 3 with an SQL error is a confirmed refusal.
  [[ $(classify_alter 0 '') == ok && $(classify_alter 3 'ERROR:  role "x" does not exist') == refused && $(classify_alter 3 'no error text') == unknown \
    && $(classify_alter 2 'connection to server was lost') == unknown && $(classify_alter 1 'ERROR: out of memory') == unknown ]] \
    || { echo "self-test: classify_alter" >&2; rm -rf -- "$dir"; return 1; }
  # The rotation refuses an env file without the key, and a shell-exported password, before touching anything.
  printf 'A=1\n' > "$dir/nokey"
  rc=0
  out=$(env -u POSTGRES_PASSWORD "${BASH_SOURCE[0]}" rotate-db-password --env-file "$dir/nokey" 2>&1) || rc=$?
  [[ $rc == 1 && $out == *"no POSTGRES_PASSWORD="* && $(cat "$dir/nokey") == A=1 ]] || { echo "self-test: rotation must refuse an env file without the key ($rc: $out)" >&2; rm -rf -- "$dir"; return 1; }
  rc=0
  out=$(POSTGRES_PASSWORD=x "${BASH_SOURCE[0]}" rotate-db-password --env-file "$dir/env" 2>&1) || rc=$?
  [[ $rc == 1 && $out == *"override the env file"* ]] || { echo "self-test: rotation must refuse a shell-exported POSTGRES_PASSWORD ($rc: $out)" >&2; rm -rf -- "$dir"; return 1; }
  # A symbolic link in place of the release lock is refused.
  mkdir "$dir/st" && ln -s /dev/null "$dir/st/lock" || { rm -rf -- "$dir"; return 1; }
  rc=0
  out=$( ( IDEAPOT_PILOT_STATE_DIR=$dir/st; take_release_lock ) 2>&1 ) || rc=$?
  [[ $rc != 0 && $out == *"symbolic link"* ]] || { echo "self-test: a symlinked release lock must be refused ($rc: $out)" >&2; rm -rf -- "$dir"; return 1; }
  rm -rf -- "$dir"
  classify_auth_result 2 'psql: error: connection to server at "postgres" failed: FATAL:  password authentication failed for user "ideapot"' \
    || { echo "self-test: an authentication failure must classify as refused" >&2; return 1; }
  rc=0; classify_auth_result 0 '?column?' || rc=$?
  [[ $rc == 1 ]] || { echo "self-test: a successful connection must classify as accepted" >&2; return 1; }
  rc=0; classify_auth_result 2 'could not translate host name "postgres"' || rc=$?
  [[ $rc == 2 ]] || { echo "self-test: another failure must classify as inconclusive" >&2; return 1; }
  echo "pilot-secrets self-test ok"
}

case ${1:-} in
  --self-test) self_test; exit ;;
esac

cd "$ROOT"
case ${1:-} in
  rotate-db-password) shift; cmd_rotate "$@" ;;
  revoke-sessions) shift; (($# >= 1)) || usage; cmd_revoke "$@" ;;
  verify-old-password) shift; (($# >= 1)) || usage; cmd_verify_old "$@" ;;
  check-password) shift; (($# >= 1)) || usage; cmd_check_password "$@" ;;
  *) usage ;;
esac
