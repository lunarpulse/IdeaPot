#!/usr/bin/env bash
# The run-owned Compose environment file of the pilot rehearsals (scripts/verify-pilot-backup.sh and
# scripts/verify-pilot-ops.sh source this file; `--self-test` runs its offline check).
#
# A rehearsal never edits the worktree's .env. It copies it into a 0600 file under its own run directory and makes that
# file complete: a password Compose requires that the .env lacks (absent, empty or still a `replace-with-` placeholder)
# is generated afresh for every run, and a value only the operator can give is required by name (an absent or empty
# value stops the run; a placeholder value is kept as given, as e2e/compose-e2e.sh `prepare_ci_env` keeps it). `cargo xtask verify`
# compares the two arrays below, and each generator's own `run_env_exported` array, with the required (`:?`) keys of
# docker-compose.yml and docker-compose.pilot.yml, so a new required key cannot be forgotten here.
#
# usage: source scripts/pilot-run-env.sh; write_run_env <source-env> <dest>
#        scripts/pilot-run-env.sh --self-test

# Keys generated for every run when the source has no real value. One name per line or space separated; `#` comments.
run_env_generated=(
  TRACER_OWNER_PASSWORD
  TRACER_OBSERVER_PASSWORD
  TRACER_CONSULTANT_PASSWORD
  TRACER_SCOPE_ADMIN_PASSWORD
  DEMO_JIMIN_PASSWORD
  DEMO_JUNHO_PASSWORD
  DEMO_MINSEO_PASSWORD
)

# Keys only the operator can supply: an absent or empty value stops the run, naming the key.
run_env_operator=(
  POSTGRES_PASSWORD
  CURSOR_KEY
  IDEAPOT_E2E_S3_SECRET_ACCESS_KEY
)

# run_env_value <file> <KEY>: the last value of a `KEY=value` line (Compose reads the last duplicate); empty when absent.
run_env_value() {
  local line value=
  while IFS= read -r line || [[ -n $line ]]; do
    if [[ $line == "$2="* ]]; then value=${line#*=}; fi
  done < "$1"
  printf '%s' "$value"
}

# write_run_env <source-env> <dest>: <dest> (mode 0600) holds the source's lines, then one `KEY=<random>` line for every
# generated key without a real value. A missing operator key prints `run env: <KEY> is required in <source>` (the name
# only) and returns 1 before <dest> is created. The source is only read.
write_run_env() {
  local src_env=$1 dest_env=$2 gen_key op_key value
  [[ -f $src_env ]] || { echo "run env: $src_env not found" >&2; return 1; }
  for op_key in "${run_env_operator[@]}"; do
    value=$(run_env_value "$src_env" "$op_key")
    [[ -n $value ]] || { echo "run env: $op_key is required in $src_env" >&2; return 1; }
  done
  (
    umask 077
    cat -- "$src_env" > "$dest_env" || exit 1
    # A source without a final line feed must not glue its last line to the first generated one.
    if [[ -n $(tail -c 1 "$dest_env") ]]; then printf '\n' >> "$dest_env" || exit 1; fi
    for gen_key in "${run_env_generated[@]}"; do
      value=$(run_env_value "$src_env" "$gen_key")
      if [[ -z $value || $value == replace-with-* ]]; then
        value=$(openssl rand -hex 16) || exit 1
        printf '%s=%s\n' "$gen_key" "$value" >> "$dest_env" || exit 1
      fi
    done
    chmod 0600 "$dest_env" || exit 1
  ) || { rm -f -- "$dest_env"; return 1; }
}

# run_env_checks <dir>: the assertions of the self-test, in <dir>.
run_env_checks() {
  local dir=$1 src_env dest_env second_env cut_env key value other err
  src_env=$dir/source.env dest_env=$dir/run.env second_env=$dir/run2.env
  # A source with a real value, a placeholder, an empty value, missing keys, and no final line feed.
  {
    printf '%s\n' 'POSTGRES_PASSWORD=pg-operator-value-0123456789abcdef' \
      'CURSOR_KEY=cursor-operator-value-0123456789abcdef' \
      'IDEAPOT_E2E_S3_SECRET_ACCESS_KEY=s3-operator-value-0123456789abcdef' \
      'TRACER_OWNER_PASSWORD=owner-operator-value-0123456789abcdef' \
      'TRACER_OBSERVER_PASSWORD=replace-with-an-observer-password' \
      'TRACER_CONSULTANT_PASSWORD='
    printf '%s' 'DEMO_JIMIN_PASSWORD=jimin-operator-value-0123456789abcdef'
  } > "$src_env"
  cp -- "$src_env" "$dir/source.copy"
  write_run_env "$src_env" "$dest_env" || { echo "self-test: write_run_env failed on a complete source" >&2; return 1; }
  cmp -s "$src_env" "$dir/source.copy" || { echo "self-test: the source env was changed" >&2; return 1; }
  [[ $(stat -c %a "$dest_env") == 600 ]] || { echo "self-test: the run env file is not mode 0600" >&2; return 1; }
  [[ $(run_env_value "$dest_env" TRACER_OWNER_PASSWORD) == owner-operator-value-0123456789abcdef \
    && $(run_env_value "$dest_env" DEMO_JIMIN_PASSWORD) == jimin-operator-value-0123456789abcdef \
    && $(run_env_value "$dest_env" POSTGRES_PASSWORD) == pg-operator-value-0123456789abcdef ]] \
    || { echo "self-test: a value the operator gave was not kept as it is" >&2; return 1; }
  for key in "${run_env_generated[@]}"; do
    value=$(run_env_value "$dest_env" "$key")
    [[ -n $value && $value != replace-with-* ]] || { echo "self-test: $key has no real value in the run env" >&2; return 1; }
  done
  for key in TRACER_OBSERVER_PASSWORD TRACER_CONSULTANT_PASSWORD TRACER_SCOPE_ADMIN_PASSWORD DEMO_JUNHO_PASSWORD DEMO_MINSEO_PASSWORD; do
    [[ $(run_env_value "$dest_env" "$key") =~ ^[0-9a-f]{32}$ ]] || { echo "self-test: $key was not generated (32 hex characters)" >&2; return 1; }
  done
  # Another run generates other passwords.
  write_run_env "$src_env" "$second_env" || { echo "self-test: the second write_run_env failed" >&2; return 1; }
  for key in TRACER_OBSERVER_PASSWORD TRACER_SCOPE_ADMIN_PASSWORD DEMO_MINSEO_PASSWORD; do
    [[ $(run_env_value "$dest_env" "$key") != "$(run_env_value "$second_env" "$key")" ]] \
      || { echo "self-test: $key is the same in two runs" >&2; return 1; }
  done
  # A missing or empty operator key stops the run naming the key only, and creates no file.
  for key in "${run_env_operator[@]}"; do
    cut_env=$dir/without-$key.env
    grep -v "^$key=" "$src_env" > "$cut_env" || true
    other=$dir/without-$key.out
    if err=$(write_run_env "$cut_env" "$other" 2>&1); then echo "self-test: a source without $key was accepted" >&2; return 1; fi
    [[ $err == "run env: $key is required in $cut_env" ]] || { echo "self-test: the refusal for $key is not 'run env: <KEY> is required in <source>'" >&2; return 1; }
    [[ ! -e $other ]] || { echo "self-test: a run env file exists after the refusal for $key" >&2; return 1; }
  done
  cut_env=$dir/empty-postgres.env
  sed 's/^POSTGRES_PASSWORD=.*/POSTGRES_PASSWORD=/' "$src_env" > "$cut_env"
  if err=$(write_run_env "$cut_env" "$dir/empty-postgres.out" 2>&1); then echo "self-test: an empty POSTGRES_PASSWORD was accepted" >&2; return 1; fi
  [[ $err == *POSTGRES_PASSWORD* && $err != *pg-operator-value* ]] || { echo "self-test: the empty-value refusal must name the key and no value" >&2; return 1; }
  [[ ! -e $dir/empty-postgres.out ]] || { echo "self-test: a run env file exists after the empty-value refusal" >&2; return 1; }
  # An operator key holding a `replace-with-` placeholder is accepted and kept as given (a generated key's placeholder is replaced above).
  cut_env=$dir/placeholder-postgres.env
  sed 's/^POSTGRES_PASSWORD=.*/POSTGRES_PASSWORD=replace-with-a-strong-password/' "$src_env" > "$cut_env"
  write_run_env "$cut_env" "$dir/placeholder-postgres.out" || { echo "self-test: a placeholder POSTGRES_PASSWORD was refused" >&2; return 1; }
  [[ $(run_env_value "$dir/placeholder-postgres.out" POSTGRES_PASSWORD) == replace-with-a-strong-password ]] \
    || { echo "self-test: a placeholder POSTGRES_PASSWORD was not kept as given" >&2; return 1; }
}

run_env_self_test() {
  local dir rc=0
  dir=$(mktemp -d) || return 1
  run_env_checks "$dir" || rc=1
  rm -rf -- "$dir"
  ((rc == 0)) || return 1
  echo "pilot-run-env self-test ok"
}

if [[ ${BASH_SOURCE[0]} == "$0" ]]; then
  set -euo pipefail
  case ${1:-} in
    --self-test) run_env_self_test ;;
    *) echo "usage: $0 --self-test (otherwise this file is sourced by the rehearsal scripts)" >&2; exit 2 ;;
  esac
fi
