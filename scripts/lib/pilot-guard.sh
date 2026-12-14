# shellcheck shell=bash
# Pure helpers shared by scripts/pilot-release.sh and scripts/pilot-backup.sh: the compatibility rule between a database
# and a release, and the parsing of the CLI's one-line JSON output. Sourced, never executed; no side effects here.

# guard_verdict <migrations_applied_max> <ledger_event_schema_max> <target_migrations_embedded_max> <target_event_schema_supported_max>
# The compatibility rule of a rollback AND of a promotion of an existing database. Prints one line per exceeded number and
# returns 1 (refuse); prints nothing and returns 0 when the release supports the live state. Fails closed: anything that is
# not a plain non-negative decimal integer of at most 15 digits (leading zeros are decimal, never octal) prints a reason
# and returns 2, which every caller must treat as a refusal. (An applied migration below the embedded maximum is the
# normal forward move of a promote.)
guard_verdict() {
  local value refused=0 applied ledger target_migrations target_schema
  if (($# != 4)); then
    echo "expected four numbers (applied migrations, ledger schema, target migrations, target schema)"
    return 2
  fi
  for value in "$@"; do
    if [[ ! $value =~ ^[0-9]{1,15}$ ]]; then
      echo "'$value' is not a plain non-negative integer; refusing"
      return 2
    fi
  done
  applied=$((10#$1)) ledger=$((10#$2)) target_migrations=$((10#$3)) target_schema=$((10#$4))
  if ((applied > target_migrations)); then
    echo "migrations_applied_max $applied exceeds the target's migrations_embedded_max $target_migrations"
    refused=1
  fi
  if ((ledger > target_schema)); then
    echo "ledger_event_schema_max $ledger exceeds the target's event_schema_supported_max $target_schema"
    refused=1
  fi
  return "$refused"
}

# json_int <json> <key>: the non-negative integer member <key> of a JSON object; non-zero when absent or malformed.
json_int() {
  J=$1 node -e '
    let o;
    try { o = JSON.parse(process.env.J); } catch { process.exit(1); }
    const v = o?.[process.argv[1]];
    if (!Number.isSafeInteger(v) || v < 0) process.exit(1);
    console.log(v);
  ' "$2"
}

# last_line <text>: the last non-empty line (`compose run` may print progress lines before the CLI's one JSON line).
last_line() { printf '%s\n' "$1" | awk 'NF { line = $0 } END { print line }'; }

# ---------------------------------------------------------------------------------------------------------------------
# Recovery record (13.18): pure helpers for the CLI's `recovery-*` commands. Their exit codes are a contract.
# ---------------------------------------------------------------------------------------------------------------------

# recovery_exit_class <exit-code>: the name of the failure class of a `recovery-*` command.
recovery_exit_class() {
  case $1 in
    0) echo ok ;;
    2) echo usage ;;
    10) echo not-configured ;;
    11) echo missing ;;
    12) echo corrupt ;;
    13) echo discontinuous ;;
    14) echo stale-or-forked ;;
    15) echo store-unavailable ;;
    16) echo unapplied-effects ;;
    17) echo replay-failed ;;
    18) echo import-rejected ;;
    *) echo "unknown-exit-$1" ;;
  esac
}

# valid_head <text>: `<sequence>:<64 lowercase hex>`.
valid_head() { [[ $1 =~ ^[0-9]+:[0-9a-f]{64}$ ]]; }

# recovery_field <line> <key>: the value of ` key=value` in a `recovery-*: ok ...` line; non-zero when absent.
recovery_field() {
  local value
  value=$(printf '%s\n' "$1" | sed -n "s/.* $2=\\([^ ]*\\).*/\\1/p" | head -n 1)
  [[ -n $value ]] || return 1
  printf '%s' "$value"
}

# recovery_ok_line <command> <output>: the last line of the output when it is `<command>: ok ...`; non-zero otherwise.
recovery_ok_line() {
  local line
  line=$(last_line "$2")
  [[ $line == "$1: ok "* ]] || return 1
  printf '%s' "$line"
}
