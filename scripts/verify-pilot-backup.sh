#!/usr/bin/env bash
# Backup, restore and secret-rotation rehearsal for one IdeaPot worktree, on synthetic data and the PRODUCTION runtime
# image. Same conventions as scripts/verify-pilot-ops.sh: the checkout's own e2e/compose-e2e.sh helpers, an `.owned`
# evidence dir, only its own three Compose projects (`down -v`), run-scoped image tags removed at exit, no pruning, a
# throwaway test CA, the e2e RustFS as the S3 endpoint of each project.
#
# usage: scripts/verify-pilot-backup.sh <worktree> <evidence-dir> [--pull]
#        scripts/verify-pilot-backup.sh --self-test
# The evidence dir must already exist and contain a `.owned` file. --pull allows the first pull of the pinned rclone
# image (the backup script otherwise runs it with `--pull never`).
#
# Flow: (a) build image A from HEAD and the OLD image (revision before migration 0019); (b) project 1: promote A, seed a
# throwaway topic, upload attachment X, log in once (the cookie stays in a 0600 file under the run directory); (c) stop
# the writers, back up, verify (a tampered copy must fail), prune a planted older copy; (d) restart the writers, upload
# attachment Y, stop the writers; (e) disaster simulation: project 2 (fresh volumes, its own empty RustFS bucket) gets the
# restore: counts equal the backup time, X present with its digest, Y absent, every session revoked, nothing serving, a
# second restore refused; (f) project 3: a restore with the OLD image is refused naming the migration axis; (g) project 2
# is promoted (the documented reopen step): the old cookie is refused (401), a fresh login works; (h) project 1: rotate the
# PostgreSQL password, prove the old one is refused from a separate container, the stack works with the new one, and a
# revoked session is refused.
# Not covered here (13.17, on the pilot host): the S3, OpenAI and TLS rotations, and the protected backup destination.
# Recovery drill (13.18): the record is initialised before the first promotion; the backup checks and exports it and
# records its head in the manifest; after the backup, a member removal (through the CLI, recorded before it commits) moves
# the head; the restore into project 2 loads the full record into that project's store, replays it (the removed member is
# gone again, every event appended once) and clears its marker only then; the gate is exercised against project 2 for a
# missing, an unconfigured, an unreachable, a stale/forked, a corrupted (bit flipped in a stored segment) and a truncated
# (last object deleted) record, and a second replay applies nothing; project 3 restores with `--import-record` (the store
# was lost: it replays only what the backup exported, and says so).
set -euo pipefail

# free_port: a port the operating system just gave to a listener on 127.0.0.1 and took back.
free_port() {
  node -e 'const s = require("node:net").createServer(); s.listen(0, "127.0.0.1", () => { console.log(s.address().port); s.close(); });'
}

# port_open <port>: true when something accepts a TCP connection on 127.0.0.1.
port_open() {
  node -e 'const s = require("node:net").connect(Number(process.argv[1]), "127.0.0.1"); s.on("connect", () => process.exit(0)); s.on("error", () => process.exit(1)); setTimeout(() => process.exit(1), 3000);' "$1"
}

# highest_migration <migrations-dir>: the highest NNNN_*.sql number as an integer.
highest_migration() {
  local n
  n=$(ls "$1" | sed -n 's/^\([0-9][0-9]*\)_.*\.sql$/\1/p' | sort -n | tail -1)
  [[ -n $n ]] || return 1
  echo "$((10#$n))"
}

# field <NAME> <text>: the value of the first `NAME value` line.
field() { printf '%s\n' "$2" | sed -n "s/^$1 //p" | head -n 1; }

# kv <line> <key>: the value of ` key=value` in a `recovery-*: ok ...` line (nothing when absent).
kv() { printf '%s\n' "$1" | sed -n "s/.* $2=\\([^ ]*\\).*/\\1/p" | head -n 1; }

# stage <name> <command...>: run, log to <evidence>/<name>.log, record one summary line, set `status` on failure.
# The command runs on the left of `||`, so errexit is off inside it: a function used here must return non-zero
# explicitly (`|| return 1`) after every command whose failure matters.
stage() {
  local name=$1 start=$SECONDS rc=0
  shift
  "$@" > "$evidence/$name.log" 2>&1 || rc=$?
  printf '%s\t%s\t%ss\t%s\n' "$name" "$rc" "$((SECONDS - start))" "$evidence/$name.log" | tee -a "$summary"
  ((rc == 0)) || status=$rc
  return 0
}

self_test() {
  local dir found evidence summary status
  found=$(free_port)
  [[ $found =~ ^[0-9]+$ ]] && ((found > 0)) || { echo "self-test: free_port must print a port, got '$found'" >&2; return 1; }
  dir=$(mktemp -d)
  touch "$dir/0001_a.sql" "$dir/0009_b.sql" "$dir/0019_c.sql" "$dir/0010_d.sql" "$dir/README.md"
  [[ $(highest_migration "$dir") == 19 ]] || { echo "self-test: highest_migration must be numeric, not lexical" >&2; rm -rf -- "$dir"; return 1; }
  rm -rf -- "$dir"
  [[ $(field KEY $'login ok\nKEY blobs/ab\nKEY other') == blobs/ab && $(field SHA256 $'KEY x\nSHA256 deadbeef') == deadbeef && -z $(field NOPE 'KEY x') ]] \
    || { echo "self-test: field" >&2; return 1; }
  [[ $(kv 'recovery-apply: ok head=3:ab applied=2 skipped=0 noop=1' applied) == 2 && $(kv 'recovery-check: ok head=3:ab segments=2' head) == 3:ab && -z $(kv 'x head=1' applied) ]] \
    || { echo "self-test: kv" >&2; return 1; }
  evidence=$(mktemp -d) summary=$evidence/summary.tsv status=0
  failing() { node -e 'process.exit(3)' || return 1; echo "not reached"; }
  passing() { node -e 'process.exit(0)' || return 1; }
  stage self-pass passing > /dev/null
  ((status == 0)) || { echo "self-test: a passing stage must not set the status" >&2; rm -rf -- "$evidence"; return 1; }
  stage self-fail failing > /dev/null
  ((status != 0)) || { echo "self-test: a failing stage must set the status" >&2; rm -rf -- "$evidence"; return 1; }
  rm -rf -- "$evidence"
  echo "verify-pilot-backup self-test ok"
}

case ${1:-} in
  --self-test) self_test; exit ;;
esac

(($# == 2 || $# == 3)) || { echo "usage: $0 <worktree> <evidence-dir> [--pull]" >&2; exit 2; }
worktree=$1 evidence=$2
pull_flag=()
if (($# == 3)); then
  [[ $3 == --pull ]] || { echo "usage: $0 <worktree> <evidence-dir> [--pull]" >&2; exit 2; }
  pull_flag=(--pull)
fi
[[ -d $worktree/e2e && -f $evidence/.owned ]] || { echo "need a worktree and an owned evidence dir" >&2; exit 2; }
worktree=$(cd "$worktree" && pwd -P) evidence=$(cd "$evidence" && pwd -P)
cd "$worktree"
for tool in node openssl docker git; do command -v "$tool" > /dev/null || { echo "$tool is required" >&2; exit 2; }; done
# Disk and builder-cache start check (this script never prunes).
"$worktree/scripts/verify-browser.sh" --preflight "$worktree"
# Source the checkout's helper functions without running its main or its cd.
eval "$(sed -e '/^cd "\$(dirname/d' -e '$d' e2e/compose-e2e.sh)"
prepare_ci_env "$PWD" 2>&1 | tee -a "$evidence/env.log"
export BUILDX_BAKE_ENTITLEMENTS_FS=0 IDEAPOT_DXTOOLS_CONTEXT=$DXTOOLS_CONTEXT
export LOG_DIR=$evidence
unset RUST_LOG DATABASE_URL NODE_EXTRA_CA_CERTS COMPOSE_FILE COMPOSE_PROFILES POSTGRES_PASSWORD
[[ -d $DXTOOLS_CONTEXT ]] || run_logged prepare-dxtools prepare_dxtools
dxtools=$worktree/$DXTOOLS_CONTEXT

summary=$evidence/pilot-backup-summary.tsv
status=0

# 1. Per-run directory under this worktree's git-ignored test-results/, created (never reused) and removed by this run alone.
mkdir -p "$worktree/test-results"
run=$(mktemp -d "$worktree/test-results/pilot-backup-XXXXXXXXXX")
run_id=$(basename "$run"); run_id=${run_id#pilot-backup-}; run_id=$(tr 'A-Z' 'a-z' <<< "$run_id")
old_src=$run/old-src
# The backup root must be outside the checkout (the backup script refuses a root inside it).
backup_root=$(mktemp -d "${TMPDIR:-/tmp}/ideapot-backup-rehearsal-XXXXXXXXXX")
tag_a=rehearsal-$run_id-bk-a tag_old=rehearsal-$run_id-bk-old
export IDEAPOT_PILOT_IMAGE=ideapot-pilot:$tag_a IDEAPOT_PILOT_CONFIG_DIR=$worktree/config
ca=$run/certs/ca.pem

# Three projects: 1 is the live stack, 2 the restore target, 3 a restore that must be refused.
declare -a ports=() s3_ports=()
use_project() { # use_project <1|2|3>: select the Compose project, release state dir, override file and ports
  export COMPOSE_PROJECT_NAME="ideapot-verify-bk$1-$run_id"
  export IDEAPOT_PILOT_STATE_DIR=$run/state$1
  export IDEAPOT_PILOT_EXTRA_COMPOSE_FILES=$run/compose-$1.yml
  port=${ports[$1]} s3_port=${s3_ports[$1]}
}
ops_compose() {
  docker compose -f docker-compose.yml -f docker-compose.pilot.yml -f "$IDEAPOT_PILOT_EXTRA_COMPOSE_FILES" "$@"
}

# audit_evidence: collect the service logs into the evidence dir FIRST, then scan the whole evidence dir for the database
# passwords (the original and the current one; only values of 16 characters or more, so that a short value cannot match
# ordinary words) and for every session token this run saw. Prints file names only. Runs on success and failure paths.
audit_done=0 audit_failed=0 orig_pw=
audit_evidence() {
  local n pats=$run/audit-patterns found cur f
  audit_done=1
  for n in 1 2 3; do
    use_project "$n"
    ops_compose logs --no-color > "$evidence/pilot-backup-service-$n.log" 2>&1 || true
  done
  ( umask 077; : > "$pats" ) || return 1
  {
    printf '%s\n' "$orig_pw"
    if [[ -f $run/stack.env ]]; then
      cur=$(grep '^POSTGRES_PASSWORD=' "$run/stack.env" | tail -n 1 | cut -d= -f2- || true)
      printf '%s\n' "$cur"
    fi
    if [[ -f $backup_root/old-password ]]; then head -n 1 "$backup_root/old-password"; fi
    for f in "$run"/cookie-*; do
      if [[ -f $f ]]; then sed -n 's/^ip_session=//p' "$f"; fi
    done
  } | awk 'length($0) >= 16' > "$pats" || return 1
  found=$(grep -rlF -f "$pats" "$evidence" || true)
  if [[ -n $found ]]; then
    echo "secret material (a database password or a session token) was found in: $found" >&2
    return 1
  fi
  echo "evidence audit: no database password and no session token in $(find "$evidence" -type f | wc -l) file(s)"
}

cleanup() {
  local n rc=$?
  if ((audit_done == 0)); then
    audit_evidence > "$evidence/exit-audit.log" 2>&1 || audit_failed=1
  fi
  for n in 1 2 3; do
    use_project "$n"
    ops_compose down -v --remove-orphans > "$evidence/exit-down-$n.log" 2>&1 || true
  done
  if [[ -d $old_src ]]; then
    git -C "$worktree" worktree remove --force "$old_src" > "$evidence/exit-worktree-remove.log" 2>&1 || true
  fi
  local tag
  for tag in "$tag_a" "$tag_old"; do docker rmi "ideapot-pilot:$tag" >> "$evidence/exit-rmi.log" 2>&1 || true; done
  rm -rf -- "$run" "$backup_root"
  if ((audit_failed && rc == 0)); then exit 1; fi
}
for n in 1 2 3; do ports[n]=$(free_port); s3_ports[n]=$(free_port); mkdir -m 0700 "$run/state$n"; done
trap cleanup EXIT
mkdir "$run/certs"
scripts/pilot-test-ca.sh "$run/certs" pilot.test | tee "$evidence/pilot-ca.log"

# 2. Environment. Secrets come from the generated, git-ignored .env and stay in this process and in a 0600 copy under
#    the run directory (the rotation rewrites that copy, never the worktree's .env); nothing is printed.
env_value() { # env_value <KEY> <default>: the value in .env, else the default.
  local line value=
  while IFS= read -r line || [[ -n $line ]]; do
    [[ $line == "$1="* ]] && value=${line#*=}
  done < .env
  printf '%s' "${value:-$2}"
}
grep -q '^POSTGRES_PASSWORD=' .env || { echo ".env has no POSTGRES_PASSWORD= line" >&2; exit 2; }
(umask 077; cp .env "$run/stack.env")
chmod 0600 "$run/stack.env"
orig_pw=$(grep '^POSTGRES_PASSWORD=' "$run/stack.env" | tail -n 1 | cut -d= -f2-)
# Compose reads this file instead of .env for every call of this run (the release and backup scripts included).
export COMPOSE_ENV_FILES=$run/stack.env
export IDEAPOT_PILOT_HOST=pilot.test IDEAPOT_PILOT_CERT_DIR=$run/certs IDEAPOT_PILOT_BIND=127.0.0.1
export IDEAPOT_S3_ENDPOINT=http://rustfs:9000 IDEAPOT_S3_BUCKET=ideapot-e2e IDEAPOT_S3_ALLOW_HTTP=true
IDEAPOT_S3_ACCESS_KEY_ID=$(env_value IDEAPOT_E2E_S3_ACCESS_KEY_ID ideapot-e2e-key)
IDEAPOT_S3_SECRET_ACCESS_KEY=$(env_value IDEAPOT_E2E_S3_SECRET_ACCESS_KEY "")
TRACER_OWNER_PASSWORD=$(env_value TRACER_OWNER_PASSWORD "")
TRACER_OBSERVER_PASSWORD=$(env_value TRACER_OBSERVER_PASSWORD "")
[[ -n $IDEAPOT_S3_SECRET_ACCESS_KEY && -n $TRACER_OWNER_PASSWORD && -n $TRACER_OBSERVER_PASSWORD ]] \
  || { echo ".env lacks IDEAPOT_E2E_S3_SECRET_ACCESS_KEY or the TRACER passwords" >&2; exit 2; }
export IDEAPOT_S3_ACCESS_KEY_ID IDEAPOT_S3_SECRET_ACCESS_KEY TRACER_OWNER_PASSWORD TRACER_OBSERVER_PASSWORD
# 13.18: the recovery record lives in its own bucket of the same RustFS here (each project has its own RustFS), with the
# same e2e key standing in for the separate credentials of a real deployment.
export IDEAPOT_RECOVERY_S3_ENDPOINT=http://rustfs:9000 IDEAPOT_RECOVERY_S3_BUCKET=ideapot-recovery IDEAPOT_RECOVERY_S3_ALLOW_HTTP=true
export IDEAPOT_RECOVERY_S3_ACCESS_KEY_ID=$IDEAPOT_S3_ACCESS_KEY_ID IDEAPOT_RECOVERY_S3_SECRET_ACCESS_KEY=$IDEAPOT_S3_SECRET_ACCESS_KEY

# One override per project: the e2e RustFS (and its bucket step, from image A) with a published port for the host-side
# checks, a free proxy port, no postgres port.
for n in 1 2 3; do
  cat > "$run/compose-$n.yml" << EOF
services:
  postgres:
    ports: !reset []
  rustfs:
    profiles: !reset []
    ports:
      - "127.0.0.1:${s3_ports[$n]}:9000"
  rustfs-init:
    profiles: !reset []
    image: ideapot-pilot:$tag_a
    build: !reset null
    pull_policy: never
  proxy:
    ports: !override
      - "127.0.0.1:${ports[$n]}:443"
EOF
done
use_project 1

release() { scripts/pilot-release.sh "$@"; }
bk() { scripts/pilot-backup.sh "$@"; }
secrets() { scripts/pilot-secrets.sh "$@"; }
client() { node scripts/pilot-ops-client.mjs "$@"; }
# record_field <state-dir> <tag> <field>
record_field() {
  node -e 'const r = JSON.parse(require("node:fs").readFileSync(process.argv[1] + "/releases.json", "utf8")); console.log(process.argv[3] === "current" ? r.current : r.releases[process.argv[2]][process.argv[3]]);' "$1" "$2" "$3"
}
psql_value() { # psql_value <statement>: the last output line, from the selected project's database
  local out
  out=$(printf '%s\n' "$1" | ops_compose exec -T postgres sh -c 'psql -tA -v ON_ERROR_STOP=1 -U "$POSTGRES_USER" -d "$POSTGRES_DB"') || return 1
  printf '%s\n' "$out" | awk 'NF { line = $0 } END { print line }'
}
events_count() { psql_value 'SELECT count(*) FROM events;'; }
sessions_total() { psql_value 'SELECT count(*) FROM auth_sessions;'; }
sessions_active() { psql_value 'SELECT count(*) FROM auth_sessions WHERE revoked_at IS NULL;'; }
s3_count() { client s3-count "http://127.0.0.1:$s3_port" "$IDEAPOT_S3_BUCKET" "$IDEAPOT_S3_ACCESS_KEY_ID"; }
s3_sha() { client s3-sha256 "http://127.0.0.1:$s3_port" "$IDEAPOT_S3_BUCKET" "$IDEAPOT_S3_ACCESS_KEY_ID" "$1"; }
http_status() { # http_status <cookie-file|-> <path>
  local out
  out=$(client status "$port" "$ca" pilot.test "$1" "$2") || return 1
  field STATUS "$out"
}
proxy_health() {
  local attempt
  for attempt in 1 2 3 4 5; do
    if client health "$port" "$ca" pilot.test; then return 0; fi
    sleep 2
  done
  echo "the proxy did not answer /health over HTTPS" >&2
  return 1
}
# assert_stopped: no proxy, app or daemon container runs in the selected project and the proxy port refuses connections.
assert_stopped() {
  local running service
  running=$(ops_compose ps --status running --services) || return 1
  for service in proxy app daemon; do
    if grep -qx "$service" <<< "$running"; then echo "$service is running in $COMPOSE_PROJECT_NAME" >&2; return 1; fi
  done
  if port_open "$port"; then echo "the proxy port $port accepts connections" >&2; return 1; fi
  echo "proxy, app and daemon are stopped in $COMPOSE_PROJECT_NAME"
}
stop_writers() { release compose rm -sf proxy daemon app || return 1; }
start_writers() {
  local service
  for service in app daemon proxy; do
    release compose up -d --no-deps --wait --wait-timeout 180 "$service" || return 1
  done
}
infra_up() {
  ops_compose up -d --no-deps --wait rustfs || return 1
  ops_compose run --rm --no-deps -T rustfs-init || return 1
  # The recovery record's own bucket (13.18; the same RustFS stands in for the separate store of a real deployment).
  ops_compose run --rm --no-deps -T -e "IDEAPOT_S3_BUCKET=$IDEAPOT_RECOVERY_S3_BUCKET" rustfs-init || return 1
}

# rcli [compose-run flags...] -- <cli args...>: one CLI command in the selected project (as the release and backup scripts do
# it); sets rc_exit and rc_out (stdout and stderr, never secrets).
rc_out= rc_exit=0
rcli() {
  local -a flags=()
  while (($#)) && [[ $1 != -- ]]; do flags+=("$1"); shift; done
  shift
  rc_exit=0
  rc_out=$(ops_compose run --rm --no-deps -T "${flags[@]}" app /app/cli "$@" 2>&1) || rc_exit=$?
}
# expect_exit <code> <what>: the last rcli exited with <code>.
expect_exit() {
  [[ $rc_exit == "$1" ]] || { echo "$2: expected exit $1, got $rc_exit: $rc_out" >&2; return 1; }
}
# last_nonempty <text>: the last non-empty line.
last_nonempty() { printf '%s\n' "$1" | awk 'NF { line = $0 } END { print line }'; }
# observer_member_count: 1 while tracer_observer is a member of the seeded topic in the selected project, else 0.
observer_member_count() {
  psql_value "SELECT count(*) FROM topic_member_projection WHERE topic_id = '$topic_id' AND member_id = (SELECT account_id FROM accounts WHERE handle = 'tracer_observer');"
}

# 3. (a) The images.
build_image() { # build_image <source-dir> <tag>
  local dir=$1 tag=$2
  local -a flags=(--target runtime -t "$tag")
  if [[ -f $dir/e2e/Dockerfile.gate ]]; then flags+=(-f e2e/Dockerfile.gate --build-context "dxtools=$dxtools"); fi
  (cd "$dir" && docker build "${flags[@]}" .) || return 1
}
old_migrations_max=
build_images() {
  local old_rev
  build_image "$worktree" ideapot-pilot:$tag_a || return 1
  # The revision just before migration 0019 was added: fewer migrations than this HEAD, and no `db-state` command.
  old_rev=$(git log --diff-filter=A --format=%H -n 1 -- migrations/0019_data_processing_keys.sql) || return 1
  [[ -n $old_rev ]] || { echo "could not find the commit that added migration 0019" >&2; return 1; }
  old_rev=$(git rev-parse "$old_rev^") || return 1
  echo "old revision: $old_rev"
  git worktree add --detach "$old_src" "$old_rev" || return 1
  old_migrations_max=$(highest_migration "$old_src/migrations") || return 1
  echo "old image migrations_embedded_max: $old_migrations_max"
  if ! build_image "$old_src" ideapot-pilot:$tag_old; then
    echo "the old revision $old_rev did not build (toolchain drift?): the orchestrator decides" >&2
    return 1
  fi
  git worktree remove --force "$old_src" || return 1
}
stage images build_images

# 4. (b) Project 1: infra, promotion of A, a throwaway topic, attachment X, one login.
topic_id= x_key= x_sha= y_key= y_sha= owner_id= head_backup= head_full=
seed_topic() {
  local out
  out=$(ops_compose run --rm --no-deps -T -e TRACER_OWNER_PASSWORD -e TRACER_OBSERVER_PASSWORD \
    -v "$worktree/e2e/fixtures:/fixtures:ro" app /app/cli seed --fixture /fixtures/tracer.json --json) || return 1
  topic_id=$(printf '%s\n' "$out" \
    | node -e 'let s = ""; process.stdin.on("data", d => (s += d)).on("end", () => { const id = JSON.parse(s.slice(s.indexOf("{"))).topics?.[0]?.topic_id; if (!id) process.exit(1); console.log(id); });') || return 1
  echo "seeded throwaway topic $topic_id"
}

# seed_extra_topic: a second topic for the same accounts, so the database gains events after the backup (an attachment
# upload alone adds none).
seed_extra_topic() {
  mkdir -m 0700 -p "$run/fixtures-extra" || return 1
  node -e 'const fs = require("node:fs"); const key = "tracer-owner-topic-v1"; const text = fs.readFileSync(process.argv[1], "utf8").replaceAll(key, key + "-after-backup").replace("Tracer private topic", "Topic created after the backup"); JSON.parse(text); fs.writeFileSync(process.argv[2], text);' \
    "$worktree/e2e/fixtures/tracer.json" "$run/fixtures-extra/after.json" || return 1
  ops_compose run --rm --no-deps -T -e TRACER_OWNER_PASSWORD -e TRACER_OBSERVER_PASSWORD \
    -v "$run/fixtures-extra:/fixtures:ro" app /app/cli seed --fixture /fixtures/after.json --json > /dev/null || return 1
  echo "seeded a topic after the backup"
}

# upload_attachment <label>: sets up_key and up_sha.
upload_attachment() {
  local out
  out=$(client upload "$port" "$ca" pilot.test "$topic_id" within 2048 "$1") || return 1
  up_key=$(field KEY "$out") up_sha=$(field SHA256 "$out")
  [[ -n $up_key && $up_sha =~ ^[0-9a-f]{64}$ ]] || { echo "the upload answered no key or digest" >&2; return 1; }
  # The host-side digest of the stored object equals the uploaded bytes.
  [[ $(s3_sha "$up_key") == "$up_sha" ]] || { echo "the stored object's digest differs from the uploaded bytes" >&2; return 1; }
}

p1_up() {
  infra_up || return 1
  release recovery-init $tag_a || return 1
  release promote $tag_a || return 1
  proxy_health || return 1
  seed_topic || return 1
  owner_id=$(psql_value "SELECT account_id FROM accounts WHERE handle = 'tracer_owner';") || return 1
  [[ -n $owner_id ]] || { echo "no tracer_owner account" >&2; return 1; }
  # A second member who is removed after the backup (the effect the replay must restore).
  ops_compose run --rm --no-deps -T app /app/cli admin topic-member admit --topic "$topic_id" --actor-id "$owner_id" --member-handle tracer_observer || return 1
  [[ $(observer_member_count) == 1 ]] || { echo "tracer_observer is not a member after the admission" >&2; return 1; }
  upload_attachment attachment-x || return 1
  x_key=$up_key x_sha=$up_sha
  echo "attachment X: key $x_key"
  client login "$port" "$ca" pilot.test tracer_owner TRACER_OWNER_PASSWORD "$run/cookie-1" || return 1
  [[ $(http_status "$run/cookie-1" /api/events) == 200 ]] || { echo "the fresh session was not accepted by /api/events" >&2; return 1; }
}
if ((status == 0)); then stage p1-up p1_up; fi

# 5. (c) Backup: refused while the writers run; then stopped writers, counts, backup, verify (a tampered copy fails), prune.
events_1= sessions_1= objects_1= backup_dir=
p1_backup() {
  local out rc=0 tampered
  # The writers are still running: the backup is refused and leaves nothing behind.
  out=$(bk backup "$backup_root" --kind scheduled "${pull_flag[@]}" 2>&1) || rc=$?
  echo "$out"
  ((rc != 0)) && grep -q "is running" <<< "$out" || { echo "a backup with running writers must be refused" >&2; return 1; }
  [[ -z $(ls -A "$backup_root" | grep -v '^lock$' || true) ]] || { echo "the refused backup left something behind" >&2; return 1; }
  stop_writers || return 1
  assert_stopped || return 1
  # An unreadable record aborts the backup with the CLI's message and leaves nothing behind.
  rc=0
  out=$(IDEAPOT_RECOVERY_S3_PREFIX=absent/ bk backup "$backup_root" --kind scheduled "${pull_flag[@]}" 2>&1) || rc=$?
  echo "$out"
  ((rc != 0)) && grep -q "recovery record check failed (missing, exit 11)" <<< "$out" || { echo "a backup without a readable recovery record must fail naming the class (exit $rc)" >&2; return 1; }
  [[ -z $(ls -A "$backup_root" | grep -v '^lock$' || true) ]] || { echo "the aborted backup left something behind" >&2; return 1; }
  events_1=$(events_count) || return 1
  sessions_1=$(sessions_total) || return 1
  objects_1=$(s3_count) || return 1
  echo "at backup time: events $events_1, sessions $sessions_1, objects $objects_1"
  ((events_1 > 0 && sessions_1 > 0 && objects_1 >= 1)) || { echo "expected data in the live stack" >&2; return 1; }
  bk backup "$backup_root" --kind scheduled "${pull_flag[@]}" || return 1
  backup_dir=$(ls -d "$backup_root"/*-scheduled)
  [[ -d $backup_dir && $(wc -l <<< "$backup_dir") == 1 ]] || { echo "expected exactly one scheduled backup" >&2; return 1; }
  [[ $(stat -c %a "$backup_dir") == 700 && $(stat -c %a "$backup_dir/db.dump") == 600 && -f $backup_dir/.ideapot-backup ]] \
    || { echo "unexpected backup directory or dump mode" >&2; return 1; }
  bk verify "$backup_dir" || return 1
  # The recovery record: checked and exported before the dump; its head is in the manifest, one file per sequence.
  head_backup=$(node scripts/pilot-backup-manifest.mjs recovery-head "$backup_dir") || return 1
  [[ $head_backup =~ ^[0-9]+:[0-9a-f]{64}$ ]] || { echo "the manifest has no valid recovery_head" >&2; return 1; }
  [[ $(ls "$backup_dir/recovery-record" | wc -l) == "$((${head_backup%%:*} + 1))" && $(stat -c %a "$backup_dir/recovery-record") == 700 ]] \
    || { echo "the exported record does not hold one file per sequence up to the head" >&2; return 1; }
  echo "backup recovery head: $head_backup"
  node -e '
    const m = JSON.parse(require("node:fs").readFileSync(process.argv[1] + "/manifest.json", "utf8"));
    if (m.objects.length !== Number(process.argv[2]) || !m.objects.some(o => o.key === process.argv[3] && o.sha256 === process.argv[4])) process.exit(1);
    if (m.release?.tag !== process.argv[5] || typeof m.db_state?.migrations_applied_max !== "number") process.exit(1);
  ' "$backup_dir" "$objects_1" "$x_key" "$x_sha" "$tag_a" || { echo "the manifest does not describe the live stack" >&2; return 1; }
  # A tampered copy fails the verification.
  tampered=$run/tampered/$(basename "$backup_dir")
  mkdir -m 0700 "$run/tampered" || return 1
  cp -a "$backup_dir" "$tampered" || return 1
  printf 'x' >> "$tampered/db.dump" || return 1
  if bk verify "$tampered"; then echo "a tampered dump must not verify" >&2; return 1; fi
  rm -rf -- "$run/tampered"
  # The exported record travels with the backup and is covered by the manifest: a flipped byte or a missing segment file fails.
  tampered=$run/tampered/$(basename "$backup_dir")
  mkdir -m 0700 "$run/tampered" || return 1
  cp -a "$backup_dir" "$tampered" || return 1
  seg=$(ls "$tampered/recovery-record" | tail -n 1)
  printf 'x' >> "$tampered/recovery-record/$seg" || return 1
  if bk verify "$tampered"; then echo "a tampered recovery record file must not verify" >&2; return 1; fi
  rm -rf -- "$tampered"
  cp -a "$backup_dir" "$tampered" || return 1
  rm -- "$tampered/recovery-record/$seg" || return 1
  if bk verify "$tampered"; then echo "a recovery record without its last segment file must not verify" >&2; return 1; fi
  rm -rf -- "$run/tampered"
}
if ((status == 0)); then stage p1-backup p1_backup; fi

# prune: a planted older copy is removed with --apply (never the newest verified set), a directory without the marker and a
# foreign directory are left alone, and a dry run deletes nothing.
p1_prune() {
  local old_name=20200101T000000Z-scheduled out
  cp -a "$backup_dir" "$backup_root/$old_name" || return 1
  mkdir -m 0700 "$backup_root/20190101T000000Z-scheduled" "$backup_root/foreign-dir" || return 1
  out=$(bk prune "$backup_root" --keep-scheduled 1 --keep-pre-promotion 5) || return 1
  echo "$out"
  grep -q "would remove $old_name" <<< "$out" && [[ -d $backup_root/$old_name ]] || { echo "the dry run must list the old copy and delete nothing" >&2; return 1; }
  out=$(bk prune "$backup_root" --keep-scheduled 1 --keep-pre-promotion 5 --apply) || return 1
  echo "$out"
  [[ ! -e $backup_root/$old_name && -d $backup_dir && -d $backup_root/20190101T000000Z-scheduled && -d $backup_root/foreign-dir ]] \
    || { echo "prune removed the wrong things" >&2; return 1; }
  rmdir "$backup_root/20190101T000000Z-scheduled" "$backup_root/foreign-dir" || return 1
  bk verify "$backup_dir" || return 1
}
if ((status == 0)); then stage p1-prune p1_prune; fi

# 6. (d) State changes after the backup: writers back, attachment Y, writers stopped again.
events_after=
p1_change() {
  start_writers || return 1
  proxy_health || return 1
  upload_attachment attachment-y || return 1
  y_key=$up_key y_sha=$up_sha
  [[ $y_key != "$x_key" ]] || { echo "X and Y must be different objects" >&2; return 1; }
  seed_extra_topic || return 1
  events_after=$(events_count) || return 1
  ((events_after > events_1)) || { echo "the changes after the backup did not add an event ($events_1 -> $events_after)" >&2; return 1; }
  echo "after the backup: events $events_1 -> $events_after; attachment Y: key $y_key"
  # A restriction made after the backup, through the CLI (recorded in the record before it commits): the observer is removed.
  ops_compose run --rm --no-deps -T app /app/cli admin topic-member remove --topic "$topic_id" --actor-id "$owner_id" --member-handle tracer_observer || return 1
  [[ $(observer_member_count) == 0 ]] || { echo "the member removal did not take effect in project 1" >&2; return 1; }
  rcli -- recovery-check
  [[ $rc_exit == 0 ]] || { echo "recovery-check in project 1 failed: exit $rc_exit: $rc_out" >&2; return 1; }
  head_full=$(kv "$(last_nonempty "$rc_out")" head)
  [[ $head_full =~ ^[0-9]+:[0-9a-f]{64}$ && $head_full != "$head_backup" && $(kv "$(last_nonempty "$rc_out")" effects) -ge 1 ]] \
    || { echo "the record head did not advance after the member removal (backup $head_backup, now $head_full): the removal was not recorded" >&2; return 1; }
  echo "record head: backup $head_backup -> now $head_full"
  mkdir -m 0700 "$run/record-full" || return 1
  rcli --user "$(id -u):$(id -g)" -v "$run/record-full:/recovery-out" -- recovery-export --out /recovery-out
  [[ $rc_exit == 0 && $rc_out == *"recovery-export: ok head=$head_full"* ]] || { echo "exporting the full record failed: exit $rc_exit: $rc_out" >&2; return 1; }
  stop_writers || return 1
}
if ((status == 0)); then stage p1-change p1_change; fi

# 7. (e) Disaster simulation: project 2 (fresh postgres volume, its own empty bucket of the same name).
p2_restore() {
  local out rc=0 keys applied
  use_project 2
  infra_up || return 1
  [[ $(s3_count) == 0 ]] || { echo "the new bucket must start empty" >&2; return 1; }
  # The independent record store of project 2 holds the FULL record (the head seen before the disaster): a copy of what
  # project 1 exported after the post-backup changes. (A real deployment's store simply survives; here each project has
  # its own RustFS, so the surviving record is loaded into project 2's store before the restore.)
  rcli --user "$(id -u):$(id -g)" -v "$run/record-full:/recovery-in:ro" -- recovery-import --from /recovery-in
  [[ $rc_exit == 0 && $rc_out == *"recovery-import: ok head=$head_full"* ]] || { echo "loading the full record into project 2's store failed: exit $rc_exit: $rc_out" >&2; return 1; }
  bk restore "$backup_dir" --image "ideapot-pilot:$tag_a" "${pull_flag[@]}" | tee "$run/restore-2.out" || return 1
  grep -q "restore complete: no serving process was started; reopen only through scripts/pilot-release.sh promote" "$run/restore-2.out" \
    && grep -q "the recovery record was replayed up to head $head_full" "$run/restore-2.out" \
    && grep -q "NOTE: the replay is authoritative only if" "$run/restore-2.out" || { echo "the completion line or the recovery replay summary is missing" >&2; return 1; }
  applied=$(kv "$(grep '^restore: recovery-apply: ok' "$run/restore-2.out" | tail -n 1)" applied)
  [[ $applied =~ ^[0-9]+$ ]] && ((applied >= 1)) || { echo "the replay applied no effect (applied=$applied); the post-backup member removal must be replayed" >&2; return 1; }
  # The replay appended exactly the applied events to the backup-time ledger; the removed member is gone again.
  [[ $(events_count) == "$((events_1 + applied))" ]] || { echo "events after the restore: $(events_count), expected $events_1 + $applied" >&2; return 1; }
  [[ $(observer_member_count) == 0 ]] || { echo "the member removed after the backup is still a member after the replay" >&2; return 1; }
  [[ $(s3_count) == "$objects_1" ]] || { echo "objects after the restore: $(s3_count), at backup time: $objects_1" >&2; return 1; }
  [[ $(s3_sha "$x_key") == "$x_sha" ]] || { echo "attachment X differs after the restore" >&2; return 1; }
  # Y is absent: first a SUCCESSFUL listing of the bucket, then its content.
  keys=$(client s3-keys "http://127.0.0.1:$s3_port" "$IDEAPOT_S3_BUCKET" "$IDEAPOT_S3_ACCESS_KEY_ID") || { echo "listing the restored bucket failed" >&2; return 1; }
  grep -qxF -- "$x_key" <<< "$keys" || { echo "attachment X is not in the listing of the restored bucket" >&2; return 1; }
  if grep -qxF -- "$y_key" <<< "$keys"; then
    echo "attachment Y (uploaded after the backup) must be absent after the restore" >&2
    return 1
  fi
  [[ ! -e $run/state2/restore-incomplete ]] || { echo "a successful restore must remove the incomplete-restore marker" >&2; return 1; }
  [[ $(sessions_total) == "$sessions_1" ]] || { echo "the sessions table was not restored" >&2; return 1; }
  [[ $(sessions_active) == 0 ]] || { echo "$(sessions_active) restored session(s) are still valid" >&2; return 1; }
  assert_stopped || return 1
  # A second restore into the now non-empty project is refused and changes nothing.
  out=$(bk restore "$backup_dir" --image "ideapot-pilot:$tag_a" "${pull_flag[@]}" 2>&1) || rc=$?
  echo "$out"
  ((rc == 1)) && grep -q "REFUSED" <<< "$out" || { echo "restoring into a non-empty target must be refused with exit 1 (got $rc)" >&2; return 1; }
  [[ $(events_count) == "$((events_1 + applied))" && $(s3_count) == "$objects_1" ]] || { echo "the refused restore changed the target" >&2; return 1; }
  assert_stopped || return 1
  [[ ! -e $run/state2/restore-incomplete ]] || { echo "a refused restore must not leave a marker" >&2; return 1; }
}
if ((status == 0)); then stage p2-restore p2_restore; fi

# 7b. The gate's refusals and its idempotence against the restored project 2 (database restored and replayed): a missing, an
#     unconfigured, an unreachable, a stale or forked, a corrupted and a truncated record each refuse with the documented
#     exit code and change nothing; a second replay applies nothing; a denied access stays denied throughout.
p2_gate() {
  local events_before key saved line seq hex bad
  use_project 2
  events_before=$(events_count) || return 1
  seq=${head_full%%:*} hex=${head_full#*:}
  # Idempotence: the clean record replays nothing the second time.
  rcli -- recovery-apply --expected-head "$head_backup"
  [[ $rc_exit == 0 && $(kv "$(last_nonempty "$rc_out")" applied) == 0 ]] || { echo "a second recovery-apply must apply 0 (exit $rc_exit): $rc_out" >&2; return 1; }
  rcli -- recovery-check --with-db --require-applied --expected-head "$head_full"
  [[ $rc_exit == 0 && $rc_out == *"pending=0"* ]] || { echo "recovery-check --with-db --require-applied: exit $rc_exit: $rc_out" >&2; return 1; }
  # --require-applied needs the database.
  rcli -- recovery-check --require-applied
  expect_exit 16 "--require-applied without --with-db" || return 1
  # Stale (the store is behind the independently known head) and forked (same sequence, other digest).
  rcli -- recovery-check --expected-head "$((seq + 1)):$hex"
  expect_exit 14 "a head newer than the store" || return 1
  bad=${hex:0:63}$([[ ${hex:63:1} == 0 ]] && echo 1 || echo 0)
  rcli -- recovery-check --expected-head "$seq:$bad"
  expect_exit 14 "a forked head" || return 1
  # Unconfigured, missing (an uninitialised prefix) and unreachable store.
  rcli -e IDEAPOT_RECOVERY_S3_ENDPOINT= -- recovery-check
  expect_exit 10 "an unconfigured record store" || return 1
  rcli -e IDEAPOT_RECOVERY_S3_PREFIX=absent/ -- recovery-check
  expect_exit 11 "a missing record" || return 1
  rcli -e IDEAPOT_RECOVERY_S3_PREFIX=absent/ -- recovery-apply --expected-head "$head_backup"
  expect_exit 11 "recovery-apply on a missing record" || return 1
  rcli -e IDEAPOT_RECOVERY_S3_ENDPOINT=http://127.0.0.1:1 -e IDEAPOT_RECOVERY_S3_TIMEOUT_MS=1000 -- recovery-check
  expect_exit 15 "an unreachable record store" || return 1
  # Corrupted: one bit of the last stored segment object is flipped; every command refuses, nothing is applied; the saved
  # original is put back afterwards.
  key=$(client s3-keys "http://127.0.0.1:$s3_port" "$IDEAPOT_RECOVERY_S3_BUCKET" "$IDEAPOT_S3_ACCESS_KEY_ID" | grep -E '/segments/[0-9]{20}\.seg$' | sort | tail -n 1) \
    && [[ -n $key ]] || { echo "no segment object found in the recovery bucket" >&2; return 1; }
  saved=$run/segment.saved
  client s3-save "http://127.0.0.1:$s3_port" "$IDEAPOT_RECOVERY_S3_BUCKET" "$IDEAPOT_S3_ACCESS_KEY_ID" "$key" "$saved" || return 1
  client s3-flip "http://127.0.0.1:$s3_port" "$IDEAPOT_RECOVERY_S3_BUCKET" "$IDEAPOT_S3_ACCESS_KEY_ID" "$key" || return 1
  rcli -- recovery-check --expected-head "$head_backup"
  expect_exit 12 "a corrupted segment (check)" || return 1
  rcli -- recovery-apply --expected-head "$head_backup"
  expect_exit 12 "a corrupted segment (apply)" || return 1
  [[ $(events_count) == "$events_before" ]] || { echo "a refused recovery-apply changed the ledger" >&2; return 1; }
  client s3-put-file "http://127.0.0.1:$s3_port" "$IDEAPOT_RECOVERY_S3_BUCKET" "$IDEAPOT_S3_ACCESS_KEY_ID" "$key" "$saved" || return 1
  rcli -- recovery-check --expected-head "$head_full"
  [[ $rc_exit == 0 ]] || { echo "the record does not check out after the original segment was put back: exit $rc_exit: $rc_out" >&2; return 1; }
  # Truncated: the last object is deleted. The shorter chain is valid by itself, so only an independently known head
  # (here the head seen before the loss) exposes it; the backup's older head does not.
  client s3-delete "http://127.0.0.1:$s3_port" "$IDEAPOT_RECOVERY_S3_BUCKET" "$IDEAPOT_S3_ACCESS_KEY_ID" "$key" || return 1
  rcli -- recovery-check --expected-head "$head_full"
  expect_exit 14 "a truncated record against the last known head" || return 1
  rcli -- recovery-apply --expected-head "$head_full"
  expect_exit 14 "recovery-apply on a truncated record" || return 1
  [[ $(events_count) == "$events_before" ]] || { echo "a refused recovery-apply changed the ledger" >&2; return 1; }
  client s3-put-file "http://127.0.0.1:$s3_port" "$IDEAPOT_RECOVERY_S3_BUCKET" "$IDEAPOT_S3_ACCESS_KEY_ID" "$key" "$saved" || return 1
  rm -f -- "$saved"
  rcli -- recovery-check --with-db --require-applied --expected-head "$head_full"
  [[ $rc_exit == 0 && $rc_out == *"pending=0"* ]] || { echo "the clean record must check out again: exit $rc_exit: $rc_out" >&2; return 1; }
  [[ $(observer_member_count) == 0 ]] || { echo "the removed member must stay removed" >&2; return 1; }
  assert_stopped || return 1
}
if ((status == 0)); then stage p2-gate p2_gate; fi

# 8. (f) Compatibility: project 3 (fresh) must refuse the OLD image, naming the migration axis only, touching nothing.
p3_refuse_old() {
  local out rc=0 schema_a running
  use_project 3
  schema_a=$(record_field "$run/state1" $tag_a event_schema_supported_max) || return 1
  out=$(bk restore "$backup_dir" --image "ideapot-pilot:$tag_old" --assert-embedded "$old_migrations_max" "$schema_a" "${pull_flag[@]}" 2>&1) || rc=$?
  echo "$out"
  ((rc == 1)) || { echo "restore with the old image exited $rc, expected 1" >&2; return 1; }
  grep -q "REFUSED" <<< "$out" && grep -qF "migrations_applied_max" <<< "$out" || { echo "the refusal does not name migrations_applied_max" >&2; return 1; }
  if grep -qF "ledger_event_schema_max" <<< "$out"; then echo "the refusal names the event schema axis too" >&2; return 1; fi
  running=$(ops_compose ps --status running --services) || { echo "could not list the services of project 3" >&2; return 1; }
  [[ -z $running ]] || { echo "the refused restore started services in project 3" >&2; return 1; }
  [[ ! -e $run/state3/restore-incomplete ]] || { echo "a refused restore must not leave a marker" >&2; return 1; }
}
if ((status == 0)); then stage p3-refuse-old p3_refuse_old; fi

# A restore that failed after its first mutation leaves <state dir>/restore-incomplete (written by `restore`, exercised by
# the backup script's self-test); here the marker is placed by hand, as such a failure leaves it, and promote and rollback
# must refuse while it exists, starting nothing.
p3_marker_blocks() {
  local out rc=0
  use_project 3
  ( umask 077; printf 'project=%s\nbackup=%s\nstarted=rehearsal\n' "$COMPOSE_PROJECT_NAME" "$backup_dir" > "$run/state3/restore-incomplete" ) || return 1
  out=$(release promote $tag_a 2>&1) || rc=$?
  echo "$out"
  ((rc != 0)) && grep -q "did not complete" <<< "$out" || { echo "promote must refuse while the restore marker exists" >&2; return 1; }
  rc=0
  out=$(release rollback $tag_a 2>&1) || rc=$?
  echo "$out"
  ((rc != 0)) && grep -q "did not complete" <<< "$out" || { echo "rollback must refuse while the restore marker exists" >&2; return 1; }
  assert_stopped || return 1
  rm -f -- "$run/state3/restore-incomplete"
}
if ((status == 0)); then stage p3-marker p3_marker_blocks; fi

# 9. (g) Reopen project 2 the documented way; the session from before the backup must be refused.
p2_serve() {
  use_project 2
  release promote $tag_a || return 1
  proxy_health || return 1
  [[ $(http_status "$run/cookie-1" /api/events) == 401 ]] || { echo "the pre-backup session cookie must be refused by the restored instance" >&2; return 1; }
  client login "$port" "$ca" pilot.test tracer_owner TRACER_OWNER_PASSWORD "$run/cookie-2" || return 1
  [[ $(http_status "$run/cookie-2" /api/events) == 200 ]] || { echo "a fresh login must work on the restored instance" >&2; return 1; }
  [[ $(http_status - /api/events) == 401 ]] || { echo "a request without a session must be refused" >&2; return 1; }
  [[ $(record_field "$run/state2" $tag_a recovery_head) =~ ^[0-9]+:[0-9a-f]{64}$ ]] || { echo "the release record has no recovery_head after the promotion" >&2; return 1; }
  [[ $(observer_member_count) == 0 ]] || { echo "the member removed after the backup has access again after the promotion" >&2; return 1; }
}
if ((status == 0)); then stage p2-serve p2_serve; fi

# 9b. (i) Project 3: the fallback for a lost record store. The backup's own exported record is imported into the EMPTY store
#     (`--import-record`), the replay then covers only what the backup held; the warning says so.
p3_import_record() {
  local out rc=0 applied
  use_project 3
  infra_up || return 1
  # Without the explicit acceptance an imported record is refused: the marker stays, nothing may reopen.
  out=$(bk restore "$backup_dir" --image "ideapot-pilot:$tag_a" --import-record "${pull_flag[@]}" 2>&1) || rc=$?
  echo "$out"
  ((rc == 1)) && grep -q "THE RESTORE IS NOT ACCEPTED" <<< "$out" && grep -q -- "--accept-unproven-cutoff" <<< "$out" || { echo "restore --import-record without the acceptance flag must exit 1 naming it (exit $rc)" >&2; return 1; }
  [[ -e $run/state3/restore-incomplete && ! -e $run/state3/restore-cutoff-accepted ]] || { echo "the marker must stay and no acceptance may be recorded" >&2; return 1; }
  rc=0
  out=$(release promote $tag_a 2>&1) || rc=$?
  ((rc != 0)) && grep -q "did not complete" <<< "$out" || { echo "promote must refuse while the unaccepted restore's marker exists" >&2; return 1; }
  assert_stopped || return 1
  # Redo in a fresh project state (database, bucket and record store all empty) with the explicit acceptance.
  ops_compose down -v --remove-orphans || return 1
  infra_up || return 1
  rc=0
  out=$(bk restore "$backup_dir" --image "ideapot-pilot:$tag_a" --import-record --accept-unproven-cutoff "${pull_flag[@]}" 2>&1) || rc=$?
  echo "$out"
  ((rc == 0)) || { echo "restore --import-record exited $rc" >&2; return 1; }
  grep -q "restore complete: no serving process was started" <<< "$out" || { echo "the completion line is missing" >&2; return 1; }
  grep -q "recovery-import: ok head=$head_backup" <<< "$out" || { echo "the import did not report the backup's head $head_backup" >&2; return 1; }
  grep -q "WARNING: the record store was filled FROM THIS BACKUP" <<< "$out" || { echo "the warning for an imported record is missing" >&2; return 1; }
  applied=$(kv "$(grep 'recovery-apply: ok' <<< "$out" | tail -n 1)" applied)
  [[ $applied == 0 ]] || { echo "an imported record that ends at the backup's head must replay nothing (applied=$applied)" >&2; return 1; }
  [[ ! -e $run/state3/restore-incomplete ]] || { echo "a successful restore must remove the marker" >&2; return 1; }
  [[ $(events_count) == "$events_1" ]] || { echo "events after the import restore: $(events_count), expected $events_1" >&2; return 1; }
  # The residual the warning names: the member removed AFTER the backup is a member again here (not in the imported record).
  [[ $(observer_member_count) == 1 ]] || { echo "expected the backup-time membership (1) in the import-record restore" >&2; return 1; }
  rcli -- recovery-check --with-db --require-applied --expected-head "$head_backup"
  [[ $rc_exit == 0 && $rc_out == *"pending=0"* ]] || { echo "recovery-check after the import restore: exit $rc_exit: $rc_out" >&2; return 1; }
  [[ -f $run/state3/restore-cutoff-accepted && $(stat -c %a "$run/state3/restore-cutoff-accepted") == 600 ]] && grep -q '^accepted=20' "$run/state3/restore-cutoff-accepted" \
    || { echo "the acceptance was not recorded with a timestamp" >&2; return 1; }
  out=$(release status 2>&1) || true
  grep -q "restore-cutoff-accepted" <<< "$out" || { echo "pilot-release.sh status does not show the acceptance" >&2; return 1; }
  assert_stopped || return 1
}
if ((status == 0)); then stage p3-import-record p3_import_record; fi

# 10. (h) Rotation in project 1: the PostgreSQL password and a revoked session.
p1_rotate() {
  local new old before out
  use_project 1
  release promote $tag_a || return 1
  proxy_health || return 1
  before=$(wc -l < "$run/stack.env")
  secrets rotate-db-password --env-file "$run/stack.env" --recreate --save-old-to "$backup_root/old-password" || return 1
  new=$(grep '^POSTGRES_PASSWORD=' "$run/stack.env" | cut -d= -f2-) old=$(head -n 1 "$backup_root/old-password")
  [[ -n $new && -n $old && $new != "$old" && $(wc -l < "$run/stack.env") == "$before" && $(stat -c %a "$run/stack.env") == 600 ]] \
    || { echo "the env file was not rewritten as expected" >&2; return 1; }
  # The old password is refused on a fresh connection from a separate container.
  secrets verify-old-password "$backup_root/old-password" --env-file "$run/stack.env" || return 1
  # The stack answers with the new password: /health is liveness only, so a login (a database write) proves it.
  proxy_health || return 1
  client login "$port" "$ca" pilot.test tracer_owner TRACER_OWNER_PASSWORD "$run/cookie-3" || return 1
  [[ $(http_status "$run/cookie-3" /api/events) == 200 ]] || { echo "the session was not accepted after the rotation" >&2; return 1; }
  # Revoke one account's sessions: the token is refused afterwards, a fresh login works.
  out=$(secrets revoke-sessions --account tracer_owner --env-file "$run/stack.env") || return 1
  echo "$out"
  [[ $out =~ ^revoked\ ([0-9]+)\ session ]] && ((BASH_REMATCH[1] >= 1)) || { echo "expected at least one revoked session" >&2; return 1; }
  [[ $(http_status "$run/cookie-3" /api/events) == 401 ]] || { echo "the revoked session token must be refused" >&2; return 1; }
  client login "$port" "$ca" pilot.test tracer_owner TRACER_OWNER_PASSWORD "$run/cookie-4" || return 1
  [[ $(http_status "$run/cookie-4" /api/events) == 200 ]] || { echo "a fresh login after the revocation must work" >&2; return 1; }
  # (The passwords and tokens are searched for in the whole evidence directory by the evidence audit at the end.)
}
if ((status == 0)); then stage p1-rotate p1_rotate; fi

# 11. Evidence audit (service logs first, then the scan), then teardown of these projects only; summary.
if ((status == 0)); then stage evidence-audit audit_evidence; else audit_evidence > "$evidence/evidence-audit.log" 2>&1 || status=$?; fi
for n in 1 2 3; do
  use_project "$n"
  if ! ops_compose down -v --remove-orphans > "$evidence/down-$n.log" 2>&1; then
    echo "teardown of $COMPOSE_PROJECT_NAME failed; see $evidence/down-$n.log" >&2
    ((status != 0)) || status=1
  fi
done

exit "$status"
