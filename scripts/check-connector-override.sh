#!/usr/bin/env bash
# Safety check for the live GitHub and Slack connection check (ticket 11.14, docs/connector-live-check.md). Offline;
# reads the git index and a few tracked files of one checkout and never prints matched text.
#
# usage: scripts/check-connector-override.sh [--check] [--root <checkout>]
#        scripts/check-connector-override.sh --self-test
#
#   (default)    (`--check` is the same) exit 0 when all of these hold, otherwise exit 1 with one line per problem
#                (`<file>:<line>: <reason>`, never the text that matched):
#                - nothing under `secrets/` and no `docker-compose.override.yml` is tracked by git;
#                - the four files of the live check (the uncommitted override, its connection file and the two secret
#                  files) are ignored by git, and `.dockerignore` keeps `secrets` out of the build context;
#                - no tracked file holds a token-like string (Slack bot, user, app or config tokens, Slack webhook URLs,
#                  GitHub tokens, a private key block);
#                - the two documents that hold the operator's record (docs/connector-credentials.md and
#                  docs/connector-live-check.md) name no provider identifier (a Slack channel, user, bot or team id, a
#                  permalink, a workspace host name, a GitHub repository URL, an installation or app id, an e-mail address).
#   --self-test  build a throwaway git checkout in a temp dir and assert the verdicts, including that no output line holds
#                the matched text.
#
# It reads files only: it makes no network call and writes nothing outside its own temp dir.
# Exit: 0 ok; 1 a problem was found; 2 usage error or not a git checkout.
set -u

# The files the live check creates; the operator keeps them out of git (see docs/connector-live-check.md, section 2).
LIVE_PATHS=(
  secrets/live/connectors-live.json
  secrets/docker-compose.live.yml
  secrets/connectors/live-git-token
  secrets/connectors/live-slack-bot-token
)
RECORD_FILES=(docs/connector-credentials.md docs/connector-live-check.md)

# Token-like strings (ERE). The Slack and GitHub prefixes are the providers' documented token prefixes.
TOKEN_RE='xox[abeoprs]-[0-9A-Za-z-]{10,}|xapp-[0-9]-[A-Za-z0-9-]{10,}|gh[pousr]_[A-Za-z0-9]{30,}|github_pat_[A-Za-z0-9_]{20,}|hooks\.slack\.com/(services|triggers|workflows)/[A-Za-z0-9/]{8,}|-----BEGIN [A-Z ]*PRIVATE KEY-----'

# Provider identifiers (PCRE). `C0123ABCD` and `D0123ABCD` are the placeholders of docs/connector-credentials.md, and
# `example.slack.com` is its placeholder workspace.
ID_RE_LIST=(
  '\b(?![CD]0123ABCD\b)[ABCDEFGTUWZ](?=[A-Z0-9]*[0-9])[A-Z0-9]{8,}\b'
  'github\.com/[A-Za-z0-9_.-]+/[A-Za-z0-9_.-]+'
  '\b(?!example\.)[a-z0-9-]+\.slack\.com'
  '/archives/[A-Z0-9]+/p[0-9]{10,}'
  '(?i)\b(installation|app|team)[_ -]?id\b[`"'"'"']?\s*[:=]\s*[`"'"'"']?[A-Za-z0-9]{5,}'
  '[A-Za-z0-9._%+-]+@[A-Za-z0-9-]+(\.[A-Za-z0-9-]+)*\.[A-Za-z]{2,}'
)

problems=()

check_root() {
  local root=$1 path pattern file hits status
  git -C "$root" rev-parse --is-inside-work-tree >/dev/null 2>&1 || return 2
  # The scans below must not pass silently when grep cannot run them: PCRE support is required.
  printf 'a\n' | grep -P -e 'a' >/dev/null 2>&1 || { echo "check-connector-override: grep -P is not available" >&2; return 2; }

  # 1. Nothing of the live check is tracked.
  while IFS= read -r path; do
    [ -n "$path" ] && problems+=("$path:0: tracked by git; the live check files must stay uncommitted")
  done < <(git -C "$root" ls-files -- secrets docker-compose.override.yml)

  # 2. The live check files are ignored, and the build context leaves `secrets` out.
  for path in "${LIVE_PATHS[@]}"; do
    git -C "$root" check-ignore -q -- "$path" || problems+=("$path:0: not ignored by git")
  done
  grep -qx 'secrets' "$root/.dockerignore" 2>/dev/null || problems+=(".dockerignore:0: does not list secrets")

  # 3. No tracked file holds a token-like string. Only `file:line` is kept from each hit.
  hits=$(git -C "$root" grep -I -n -E -e "$TOKEN_RE" -- . 2>/dev/null; echo "git-grep-status=$?")
  status=${hits##*git-grep-status=}
  [ "$status" -le 1 ] || return 2
  while IFS= read -r hits; do
    [ -n "$hits" ] && problems+=("$hits: token-like text")
  done < <(printf '%s\n' "${hits%git-grep-status=*}" | cut -d: -f1,2)

  # 4. The record documents name no provider identifier.
  for file in "${RECORD_FILES[@]}"; do
    if [ ! -f "$root/$file" ]; then problems+=("$file:0: missing record document"); continue; fi
    for pattern in "${ID_RE_LIST[@]}"; do
      while IFS= read -r hits; do
        [ -n "$hits" ] && problems+=("$file:$hits: provider identifier")
      done < <(grep -n -P -o -e "$pattern" "$root/$file" 2>/dev/null | cut -d: -f1)
    done
  done
  return 0
}

run_check() {
  local root=$1 rc
  problems=()
  check_root "$root"
  rc=$?
  if ((rc == 2)); then echo "check-connector-override: $root is not a git checkout, or a scan could not run" >&2; return 2; fi
  if ((${#problems[@]} > 0)); then
    printf '%s\n' "${problems[@]}" | sort -u
    return 1
  fi
  echo "check-connector-override: ok"
  return 0
}

self_test() {
  local tmp fails=0 total=0 out rc
  tmp=$(mktemp -d) || exit 2
  trap 'rm -rf "$tmp"' EXIT
  # The host's own git configuration (global excludes, templates) must not decide a verdict.
  export GIT_CONFIG_GLOBAL=/dev/null GIT_CONFIG_NOSYSTEM=1

  # Fixture strings are assembled here so that this file itself holds no token-like text.
  local slack_token="xox""b-1234567890-abcdefghijkl"
  local gh_token="gh""p_$(printf 'a%.0s' $(seq 1 36))"
  local slack_id="C""01ABCDE234"
  local webhook="https://hooks.slack"".com/services/T00000000/B00000000/abcdefghij"

  fixture() { # fixture <dir>: a clean checkout
    local d=$1
    mkdir -p "$d/docs" "$d/secrets/live"
    git -C "$d" init -q
    printf '/secrets/\n' >"$d/.gitignore"
    printf 'secrets\ntarget\n' >"$d/.dockerignore"
    printf '# Connector credentials\nUse C0123ABCD and https://example.slack.com as placeholders.\n' >"$d/docs/connector-credentials.md"
    printf '# Live check\nNothing recorded.\n' >"$d/docs/connector-live-check.md"
    git -C "$d" add .gitignore .dockerignore docs
  }
  expect() { # expect <label> <want rc> <dir> [<text that must not appear in the output>]
    local label=$1 want=$2 dir=$3 secret=${4:-}
    total=$((total + 1))
    out=$(bash "$0" --root "$dir" 2>&1)
    rc=$?
    if ((rc != want)); then
      echo "self-test FAIL: $label: exit $rc, wanted $want"; printf '%s\n' "$out" | head -5; fails=$((fails + 1)); return
    fi
    if [ -n "$secret" ] && printf '%s' "$out" | grep -qF -- "$secret"; then
      echo "self-test FAIL: $label: the output holds the matched text"; fails=$((fails + 1))
    fi
  }
  expect_line() { # expect_line <label> <dir> <regex the output must match>
    total=$((total + 1))
    out=$(bash "$0" --root "$2" 2>&1)
    if ! printf '%s\n' "$out" | grep -qE -- "$3"; then
      echo "self-test FAIL: $1: output lacks /$3/"; printf '%s\n' "$out" | head -5; fails=$((fails + 1))
    fi
  }

  local d
  d=$tmp/clean; fixture "$d"; expect "clean checkout" 0 "$d"

  d=$tmp/tracked; fixture "$d"
  printf '{}\n' >"$d/secrets/live/connectors-live.json"; git -C "$d" add -f secrets/live/connectors-live.json
  expect "tracked live file" 1 "$d"; expect_line "tracked live file names it" "$d" '^secrets/live/connectors-live.json:0: tracked'

  d=$tmp/override; fixture "$d"
  printf 'services: {}\n' >"$d/docker-compose.override.yml"; git -C "$d" add docker-compose.override.yml
  expect "tracked compose override" 1 "$d"

  d=$tmp/slacktoken; fixture "$d"
  printf 'token = %s\n' "$slack_token" >"$d/notes.txt"; git -C "$d" add notes.txt
  expect "slack token in a tracked file" 1 "$d" "$slack_token"; expect_line "slack token position" "$d" '^notes.txt:1: token-like text'

  d=$tmp/ghtoken; fixture "$d"
  printf 'x\n%s\n' "$gh_token" >"$d/notes.txt"; git -C "$d" add notes.txt
  expect "github token in a tracked file" 1 "$d" "$gh_token"

  d=$tmp/webhook; fixture "$d"
  printf '%s\n' "$webhook" >"$d/notes.txt"; git -C "$d" add notes.txt
  expect "slack webhook URL" 1 "$d" "$webhook"

  d=$tmp/appslack; fixture "$d"
  printf 'x\n%s\n' "xapp""-1-A0123456789-1234567890123-abcdef" >"$d/notes.txt"; git -C "$d" add notes.txt
  expect "slack app-level token" 1 "$d" "A0123456789"

  d=$tmp/ghpat; fixture "$d"
  printf '%s\n' "github""_pat_11ABCDEFG0abcdefghijkl_abcdefghijklmnopqrstuvwxyz" >"$d/notes.txt"; git -C "$d" add notes.txt
  expect "github fine-grained token" 1 "$d" "11ABCDEFG0"

  d=$tmp/permalink; fixture "$d"
  printf 'See /archives/%s/p1700000000123456.\n' "X""123" >>"$d/docs/connector-live-check.md"
  expect "permalink in the record" 1 "$d" "p1700000000123456"

  d=$tmp/directid; fixture "$d"
  printf 'Direct %s read.\n' "D""01ZZZZ9999" >>"$d/docs/connector-credentials.md"
  expect "non-placeholder direct id in the record" 1 "$d" "01ZZZZ9999"

  d=$tmp/missingdoc; fixture "$d"; git -C "$d" rm -q -f docs/connector-live-check.md
  expect "missing record document" 1 "$d"

  d=$tmp/checkflag
  fixture "$d"; total=$((total + 1))
  bash "$0" --check --root "$d" >/dev/null 2>&1; rc=$?
  ((rc == 0)) || { echo "self-test FAIL: --check with --root: exit $rc, wanted 0"; fails=$((fails + 1)); }

  d=$tmp/pem; fixture "$d"
  printf -- '-----BEGIN %s PRIVATE KEY-----\n' RSA >"$d/key.txt"; git -C "$d" add key.txt
  expect "private key block" 1 "$d"

  d=$tmp/channel; fixture "$d"
  printf '# Live check\nChannel %s read.\n' "$slack_id" >"$d/docs/connector-live-check.md"
  expect "channel id in the record" 1 "$d" "$slack_id"; expect_line "channel id position" "$d" '^docs/connector-live-check.md:2: provider identifier'

  d=$tmp/repourl; fixture "$d"
  printf 'See github.com/someone/somerepo.\n' >>"$d/docs/connector-credentials.md"
  expect "repository URL in the record" 1 "$d" "someone/somerepo"

  d=$tmp/workspace; fixture "$d"
  printf 'Workspace acme-team.slack.com.\n' >>"$d/docs/connector-credentials.md"
  expect "workspace host in the record" 1 "$d" "acme-team"

  d=$tmp/email; fixture "$d"
  printf 'Asked a.person@example.org.\n' >>"$d/docs/connector-credentials.md"
  expect "e-mail address in the record" 1 "$d" "a.person"

  d=$tmp/appid; fixture "$d"
  printf 'installation id: 12345678\n' >>"$d/docs/connector-credentials.md"
  expect "installation id in the record" 1 "$d" "12345678"

  d=$tmp/prose; fixture "$d"
  printf 'Result: yes. Counts: 3 messages, 2 speakers. IDEAPOT_CONNECTOR_SECRETS_DIR and CONNECTIONS stay prose.\n' >>"$d/docs/connector-live-check.md"
  expect "plain prose and upper-case names pass" 0 "$d"

  d=$tmp/noignore; fixture "$d"; : >"$d/.gitignore"; git -C "$d" add .gitignore
  expect "live files not ignored" 1 "$d"; expect_line "not ignored line" "$d" ':0: not ignored by git'

  d=$tmp/nodockerignore; fixture "$d"; printf 'target\n' >"$d/.dockerignore"; git -C "$d" add .dockerignore
  expect "secrets missing from .dockerignore" 1 "$d"

  total=$((total + 1))
  bash "$0" --root "$tmp/nowhere" >/dev/null 2>&1; rc=$?
  ((rc == 2)) || { echo "self-test FAIL: not a checkout: exit $rc, wanted 2"; fails=$((fails + 1)); }
  total=$((total + 1))
  bash "$0" --bogus >/dev/null 2>&1; rc=$?
  ((rc == 2)) || { echo "self-test FAIL: unknown option: exit $rc, wanted 2"; fails=$((fails + 1)); }

  if ((fails > 0)); then echo "check-connector-override self-test: $fails of $total checks failed" >&2; exit 1; fi
  echo "check-connector-override self-test ok ($total checks)"
  exit 0
}

usage() { echo "usage: $0 [--check] [--root <checkout>] | --self-test" >&2; exit 2; }

root=$(cd "$(dirname "$0")/.." && pwd)
if [ "${1:-}" = "--self-test" ]; then [ $# -eq 1 ] || usage; self_test; fi
while [ $# -gt 0 ]; do
  case "$1" in
    --check) shift ;;
    --root) [ $# -ge 2 ] || usage; root=$2; shift 2 ;;
    *) usage ;;
  esac
done
run_check "$root"
exit $?
