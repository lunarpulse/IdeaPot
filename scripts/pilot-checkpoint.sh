#!/usr/bin/env bash
# Daily stream-checkpoint steps for the operator's schedule (docs/pilot-operations.md, Stream checkpoints).
#
# usage: scripts/pilot-checkpoint.sh prepare            # pilot host: export today's unsigned checkpoint, then wait for the offline signature
#        scripts/pilot-checkpoint.sh publish <signed>   # operator machine: publish, read back, verify, record
#        scripts/pilot-checkpoint.sh status             # operator machine: days without a publication record
#        scripts/pilot-checkpoint.sh expire [--apply]   # operator machine: dry-run (default) or apply the 365-day expiry
#        scripts/pilot-checkpoint.sh --self-test
#
# Settings come from the environment, never from arguments, and no secret is read or printed here:
#   IDEAPOT_CHECKPOINT_CLI       command that runs `ideapot-cli` (default: ideapot-cli); word-split, so it may be a wrapper
#   IDEAPOT_CHECKPOINT_LEDGER_ID the installation's fixed ledger UUID
#   IDEAPOT_CHECKPOINT_WORK_DIR  prepare: where unsigned files are written
#   IDEAPOT_CHECKPOINT_TRUST_DIR publish: the trust directory (public keys and windows)
#   IDEAPOT_CHECKPOINT_STORE_CONFIG publish/expire: the store config file
#   IDEAPOT_CHECKPOINT_RECORD_DIR   publish/status/expire: the operator's publication records
#   IDEAPOT_CHECKPOINT_NOTIFY    optional command that receives one message argument (page, mail, chat); default: stderr
#
# The signing key never exists on the host that runs `prepare`, and `prepare` is the only step that reads the database.
set -euo pipefail

notify() {
  if [[ -n ${IDEAPOT_CHECKPOINT_NOTIFY:-} ]]; then
    # shellcheck disable=SC2086 # the notify command is deliberately word-split
    $IDEAPOT_CHECKPOINT_NOTIFY "$1" || echo "pilot-checkpoint: the notify command failed" >&2
  fi
  echo "pilot-checkpoint: $1" >&2
}

need() {
  local name
  for name in "$@"; do
    [[ -n ${!name:-} ]] || { echo "pilot-checkpoint: $name is not set" >&2; exit 2; }
  done
}

cli() {
  local -a words
  read -ra words <<<"${IDEAPOT_CHECKPOINT_CLI:-ideapot-cli}"
  "${words[@]}" checkpoint "$@"
}

# days_missing <record-dir> <ledger> <today> <count>: prints each of the last <count> UTC days before <today> that has no record.
days_missing() {
  local records=$1 ledger=$2 today=$3 count=$4 offset day
  for ((offset = count; offset >= 1; offset--)); do
    day=$(date -u -d "$today -$offset day" +%F)
    [[ -f $records/$ledger/$day.json ]] || echo "$day"
  done
}

cmd_prepare() {
  need IDEAPOT_CHECKPOINT_LEDGER_ID IDEAPOT_CHECKPOINT_WORK_DIR
  local day out
  day=$(date -u +%F)
  out=$IDEAPOT_CHECKPOINT_WORK_DIR/$day.unsigned.json
  if [[ -e $out ]]; then
    echo "pilot-checkpoint: $day is already prepared; waiting for the offline signature"
    return 0
  fi
  if ! cli prepare --ledger-id "$IDEAPOT_CHECKPOINT_LEDGER_ID" --day "$day" --out "$out"; then
    notify "checkpoint $day: prepare FAILED; today is unpublished until the cause is fixed"
    return 1
  fi
  notify "checkpoint $day: unsigned file ready, sign it offline and publish today (UTC)"
}

cmd_publish() {
  (($# == 1)) || { echo "usage: pilot-checkpoint.sh publish <signed-file>" >&2; exit 2; }
  need IDEAPOT_CHECKPOINT_LEDGER_ID IDEAPOT_CHECKPOINT_TRUST_DIR IDEAPOT_CHECKPOINT_STORE_CONFIG IDEAPOT_CHECKPOINT_RECORD_DIR
  local code=0
  cli publish --input "$1" --ledger-id "$IDEAPOT_CHECKPOINT_LEDGER_ID" --trust-dir "$IDEAPOT_CHECKPOINT_TRUST_DIR" \
    --store-config "$IDEAPOT_CHECKPOINT_STORE_CONFIG" --record-dir "$IDEAPOT_CHECKPOINT_RECORD_DIR" || code=$?
  case $code in
    0) ;;
    3) notify "checkpoint publish UNVERIFIED (exit 3): nothing recorded; run the same file again" ;;
    4) notify "checkpoint publish CONFLICT (exit 4): the store or a record disagrees; this is an incident, do not retry blindly" ;;
    1) notify "checkpoint publish REFUSED (exit 1): nothing recorded (a future day, a past day with no slot, or an invalid file/record directory); a missed day is never created late" ;;
    *) notify "checkpoint publish FAILED (exit $code): nothing recorded" ;;
  esac
  return "$code"
}

cmd_status() {
  need IDEAPOT_CHECKPOINT_LEDGER_ID IDEAPOT_CHECKPOINT_RECORD_DIR
  local missing
  missing=$(days_missing "$IDEAPOT_CHECKPOINT_RECORD_DIR" "$IDEAPOT_CHECKPOINT_LEDGER_ID" "$(date -u +%F)" "${IDEAPOT_CHECKPOINT_STATUS_DAYS:-7}")
  if [[ -n $missing ]]; then
    notify "checkpoint days without a publication record: $(tr '\n' ' ' <<<"$missing")"
    return 1
  fi
  echo "pilot-checkpoint: every one of the last ${IDEAPOT_CHECKPOINT_STATUS_DAYS:-7} days has a publication record"
}

cmd_expire() {
  need IDEAPOT_CHECKPOINT_LEDGER_ID IDEAPOT_CHECKPOINT_STORE_CONFIG IDEAPOT_CHECKPOINT_RECORD_DIR
  local -a apply=()
  case ${1:-} in
    "") ;;
    --apply) apply=(--apply) ;;
    *) echo "usage: pilot-checkpoint.sh expire [--apply]" >&2; exit 2 ;;
  esac
  cli prune --ledger-id "$IDEAPOT_CHECKPOINT_LEDGER_ID" --store-config "$IDEAPOT_CHECKPOINT_STORE_CONFIG" \
    --record-dir "$IDEAPOT_CHECKPOINT_RECORD_DIR" "${apply[@]}"
}

self_test() {
  local dir out
  dir=$(mktemp -d)
  trap 'rm -rf "$dir"' RETURN
  mkdir -p "$dir/L"
  touch "$dir/L/2026-12-14.json" "$dir/L/2026-12-16.json"
  out=$(days_missing "$dir" L 2026-12-17 4 | tr '\n' ' ')
  [[ $out == "2026-12-13 2026-12-15 " ]] || { echo "self-test: unexpected missing days '$out'" >&2; return 1; }
  [[ -z $(days_missing "$dir" L 2026-12-15 2 | grep -v 2026-12-13 || true) ]] || { echo "self-test: missing-day window" >&2; return 1; }
  if (IDEAPOT_CHECKPOINT_LEDGER_ID='' need IDEAPOT_CHECKPOINT_LEDGER_ID) 2>/dev/null; then
    echo "self-test: a missing setting must refuse" >&2
    return 1
  fi
  echo "pilot-checkpoint self-test ok"
}

case ${1:-} in
  prepare) shift; cmd_prepare "$@" ;;
  publish) shift; cmd_publish "$@" ;;
  status) shift; cmd_status "$@" ;;
  expire) shift; cmd_expire "$@" ;;
  --self-test) self_test ;;
  *) echo "usage: pilot-checkpoint.sh prepare|publish <signed-file>|status|expire [--apply]|--self-test" >&2; exit 2 ;;
esac
