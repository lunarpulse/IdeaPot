#!/usr/bin/env bash
# Pilot operations rehearsal for one IdeaPot worktree, on synthetic data and the PRODUCTION runtime image: promotion with
# the pilot override, the configured input budget and S3 endpoint taking effect, a compatible rollback, and the two
# refused rollbacks (schema and payload) that must leave proxy, app and daemon stopped. Same conventions as
# scripts/verify-pilot.sh and scripts/verify-browser.sh: the checkout's own e2e/compose-e2e.sh helpers, an `.owned`
# evidence dir, only its own compose project (`down -v`), no pruning, a throwaway test CA.
#
# usage: scripts/verify-pilot-ops.sh <worktree> <evidence-dir>
#        scripts/verify-pilot-ops.sh --self-test
# The evidence dir must already exist and contain a `.owned` file.
# Images, tagged with the run id (ideapot-pilot:rehearsal-<runid>-a|b|old) and removed at exit (only those tags, never
# pruning): a is this worktree's HEAD, b the same image under a second tag (the "compatible previous release"), old the
# revision before migration 0019 was added.
# The builds use e2e/Dockerfile.gate (the production Dockerfile with the digest-pinned dx tools supplied as a build
# context) when the revision has it, else the plain Dockerfile; both `--target runtime`.
set -euo pipefail

# free_port: a port the operating system just gave to a listener on 127.0.0.1 and took back.
free_port() {
  node -e 'const s = require("node:net").createServer(); s.listen(0, "127.0.0.1", () => { console.log(s.address().port); s.close(); });'
}

# port_open <port>: true when something accepts a TCP connection on 127.0.0.1 (Node, so it does not depend on the
# shell's /dev/tcp support).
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
  evidence=$(mktemp -d) summary=$evidence/summary.tsv status=0
  failing() { node -e 'process.exit(3)' || return 1; echo "not reached"; }
  passing() { node -e 'process.exit(0)' || return 1; }
  stage self-pass passing > /dev/null
  ((status == 0)) || { echo "self-test: a passing stage must not set the status" >&2; rm -rf -- "$evidence"; return 1; }
  stage self-fail failing > /dev/null
  ((status != 0)) || { echo "self-test: a failing stage must set the status" >&2; rm -rf -- "$evidence"; return 1; }
  rm -rf -- "$evidence"
  echo "verify-pilot-ops self-test ok"
}

case ${1:-} in
  --self-test) self_test; exit ;;
esac

(($# == 2)) || { echo "usage: $0 <worktree> <evidence-dir>" >&2; exit 2; }
worktree=$1 evidence=$2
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
# The run-owned environment helper. The shell must hold none of the keys it manages: a shell value beats an env file in
# Compose, so a stale one would silently win over the run-owned file.
source scripts/pilot-run-env.sh
unset RUST_LOG DATABASE_URL NODE_EXTRA_CA_CERTS COMPOSE_FILE COMPOSE_PROFILES "${run_env_generated[@]}" "${run_env_operator[@]}"
[[ -d $DXTOOLS_CONTEXT ]] || run_logged prepare-dxtools prepare_dxtools
dxtools=$worktree/$DXTOOLS_CONTEXT

summary=$evidence/pilot-ops-summary.tsv
status=0

# 1. Per-run directory under this worktree's git-ignored test-results/, created (never reused) and removed by this run alone.
mkdir -p "$worktree/test-results"
run=$(mktemp -d "$worktree/test-results/pilot-ops-XXXXXXXXXX")
run_id=$(basename "$run"); run_id=${run_id#pilot-ops-}; run_id=$(tr 'A-Z' 'a-z' <<< "$run_id")
old_src=$run/old-src
export COMPOSE_PROJECT_NAME="ideapot-verify-ops-$run_id"
# Run-scoped image tags: only this run's own tags are ever removed.
tag_a=rehearsal-$run_id-a tag_b=rehearsal-$run_id-b tag_old=rehearsal-$run_id-old
export IDEAPOT_PILOT_IMAGE=ideapot-pilot:$tag_a IDEAPOT_PILOT_CONFIG_DIR=$worktree/config
compose_ops_file=$run/compose-ops.yml

# ops_compose <args...>: this run's pilot stack (the two pilot files plus the run's own override).
ops_compose() {
  docker compose -f docker-compose.yml -f docker-compose.pilot.yml -f "$compose_ops_file" "$@"
}

cleanup() {
  ops_compose down -v --remove-orphans > "$evidence/exit-down.log" 2>&1 || true
  if [[ -d $old_src ]]; then
    git -C "$worktree" worktree remove --force "$old_src" > "$evidence/exit-worktree-remove.log" 2>&1 || true
  fi
  local tag
  for tag in "$tag_a" "$tag_b" "$tag_old"; do docker rmi "ideapot-pilot:$tag" >> "$evidence/exit-rmi.log" 2>&1 || true; done
  rm -rf -- "$run"
}
trap cleanup EXIT
mkdir "$run/certs" "$run/state" "$run/budget"
chmod 0700 "$run/state"
scripts/pilot-test-ca.sh "$run/certs" pilot.test | tee "$evidence/pilot-ca.log"

# 2. Environment. The 0600 file $run/stack.env is built by scripts/pilot-run-env.sh from the generated, git-ignored .env
#    (which is only read): every password Compose requires that the .env lacks is generated afresh for this run, and an
#    operator input that is missing stops the run naming the key. Values stay in this process and that file (never
#    printed or committed); the run directory is removed at exit.
write_run_env .env "$run/stack.env" || exit 2
# Compose reads this file instead of .env for every call of this run (the release script included).
export COMPOSE_ENV_FILES=$run/stack.env
port=$(free_port)
s3_port=$(free_port)
export IDEAPOT_PILOT_HOST=pilot.test IDEAPOT_PILOT_CERT_DIR=$run/certs IDEAPOT_PILOT_PORT=$port IDEAPOT_PILOT_BIND=127.0.0.1
export IDEAPOT_S3_ENDPOINT=http://rustfs:9000 IDEAPOT_S3_BUCKET=ideapot-e2e IDEAPOT_S3_ALLOW_HTTP=true
IDEAPOT_S3_ACCESS_KEY_ID=$(run_env_value "$run/stack.env" IDEAPOT_E2E_S3_ACCESS_KEY_ID)
IDEAPOT_S3_ACCESS_KEY_ID=${IDEAPOT_S3_ACCESS_KEY_ID:-ideapot-e2e-key}
IDEAPOT_S3_SECRET_ACCESS_KEY=$(run_env_value "$run/stack.env" IDEAPOT_E2E_S3_SECRET_ACCESS_KEY)
TRACER_OWNER_PASSWORD=$(run_env_value "$run/stack.env" TRACER_OWNER_PASSWORD)
TRACER_OBSERVER_PASSWORD=$(run_env_value "$run/stack.env" TRACER_OBSERVER_PASSWORD)
export IDEAPOT_S3_ACCESS_KEY_ID IDEAPOT_S3_SECRET_ACCESS_KEY TRACER_OWNER_PASSWORD TRACER_OBSERVER_PASSWORD
# 13.18: the recovery record lives in its own bucket of the same RustFS here, with the same (e2e) key standing in for
# the separate credentials of a real deployment.
export IDEAPOT_RECOVERY_S3_ENDPOINT=http://rustfs:9000 IDEAPOT_RECOVERY_S3_BUCKET=ideapot-recovery IDEAPOT_RECOVERY_S3_ALLOW_HTTP=true
export IDEAPOT_RECOVERY_S3_ACCESS_KEY_ID=$IDEAPOT_S3_ACCESS_KEY_ID IDEAPOT_RECOVERY_S3_SECRET_ACCESS_KEY=$IDEAPOT_S3_SECRET_ACCESS_KEY
export IDEAPOT_PILOT_STATE_DIR=$run/state IDEAPOT_PILOT_EXTRA_COMPOSE_FILES=$compose_ops_file
# The Compose-required keys this script exports itself (the helper supplies the passwords): `cargo xtask verify` compares
# this list with the `:?` keys of the compose files, so keep it in step with the exports above (and the image and
# configuration exports near the top of the script). IDEAPOT_PILOT_PORT is exported too but no compose file requires it.
run_env_exported=(
  IDEAPOT_PILOT_IMAGE
  IDEAPOT_PILOT_CONFIG_DIR
  IDEAPOT_PILOT_HOST
  IDEAPOT_PILOT_CERT_DIR
  IDEAPOT_PILOT_BIND
  IDEAPOT_S3_ENDPOINT
  IDEAPOT_S3_BUCKET
  IDEAPOT_S3_ACCESS_KEY_ID
  IDEAPOT_S3_SECRET_ACCESS_KEY
  IDEAPOT_S3_ALLOW_HTTP
  IDEAPOT_RECOVERY_S3_ENDPOINT
  IDEAPOT_RECOVERY_S3_BUCKET
  IDEAPOT_RECOVERY_S3_ACCESS_KEY_ID
  IDEAPOT_RECOVERY_S3_SECRET_ACCESS_KEY
)
for exported_key in "${run_env_exported[@]}"; do
  [[ -n ${!exported_key:-} && $(declare -p "$exported_key" 2> /dev/null) == "declare -x"* ]] \
    || { echo "run env: $exported_key is declared in run_env_exported but is not exported" >&2; exit 2; }
done
# The pilot budget with pdf.max_bytes lowered: mounted over config/pilot/input-budget.json for app and daemon.
pdf_limit=2048
node -e '
  const fs = require("node:fs");
  const budget = JSON.parse(fs.readFileSync("config/pilot/input-budget.json", "utf8"));
  budget.pdf.max_bytes = Number(process.argv[2]);
  fs.writeFileSync(process.argv[1], JSON.stringify(budget, null, 2) + "\n");
' "$run/budget/input-budget.json" "$pdf_limit"
# The run's own override: the e2e RustFS (and its bucket step, from image A instead of a test-kit build) as the S3
# endpoint, a free proxy port, no postgres port, the lowered budget for app and daemon.
cat > "$compose_ops_file" << EOF
services:
  postgres:
    ports: !reset []
  rustfs:
    profiles: !reset []
    ports:
      - "127.0.0.1:$s3_port:9000"
  rustfs-init:
    profiles: !reset []
    image: ideapot-pilot:$tag_a
    build: !reset null
    pull_policy: never
  proxy:
    ports: !override
      - "127.0.0.1:$port:443"
  app:
    volumes:
      - $run/budget/input-budget.json:/config/pilot/input-budget.json:ro
  daemon:
    volumes:
      - $run/budget/input-budget.json:/config/pilot/input-budget.json:ro
EOF

release() { scripts/pilot-release.sh "$@"; }
client() { node scripts/pilot-ops-client.mjs "$@"; }
record_field() { # record_field <tag> <field>
  node -e 'const r = JSON.parse(require("node:fs").readFileSync(process.argv[1], "utf8")); console.log(process.argv[3] === "current" ? r.current : r.releases[process.argv[2]][process.argv[3]]);' \
    "$run/state/releases.json" "$1" "$2"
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
  docker tag ideapot-pilot:$tag_a ideapot-pilot:$tag_b || return 1
  # The revision just before migration 0019 was added: fewer migrations than this HEAD.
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

# 4. (b) The stack: the e2e RustFS as the S3 endpoint, then promotion of image A.
infra_up() {
  ops_compose up -d --no-deps --wait rustfs || return 1
  ops_compose run --rm --no-deps -T rustfs-init || return 1
  # The recovery record's own bucket (the same RustFS stands in for the separate store of a real deployment).
  ops_compose run --rm --no-deps -T -e "IDEAPOT_S3_BUCKET=$IDEAPOT_RECOVERY_S3_BUCKET" rustfs-init || return 1
}

proxy_health() {
  local attempt
  for attempt in 1 2 3 4 5; do
    if client health "$port" "$run/certs/ca.pem" pilot.test; then return 0; fi
    sleep 2
  done
  echo "the proxy did not answer /health over HTTPS" >&2
  return 1
}

# assert_runs <tag>: the running app container uses the release record's immutable image id and configuration snapshot
# (the tags A and B name one image, so the id alone cannot tell them apart; the record's current does).
assert_runs() {
  local container image config
  container=$(ops_compose ps -q app) || return 1
  image=$(docker inspect --format '{{.Image}}' "$container") || return 1
  config=$(docker inspect --format '{{range .Mounts}}{{if eq .Destination "/config"}}{{.Source}}{{end}}{{end}}' "$container") || return 1
  [[ $image == "$(record_field "$1" image_id)" ]] || { echo "app runs image $image, not the recorded $(record_field "$1" image_id) of $1" >&2; return 1; }
  [[ $config == "$(record_field "$1" config_dir)" && $config == "$run/state/config/"* ]] || { echo "app mounts /config from $config, not the snapshot of $1" >&2; return 1; }
}

promote_a() {
  local out rc=0
  # A promotion against a record store that holds no initialised record is refused before anything starts (13.18).
  out=$(release promote $tag_a 2>&1) || rc=$?
  echo "$out"
  ((rc == 1)) && grep -q "REFUSED" <<< "$out" && grep -q "recovery-init" <<< "$out" || { echo "promote without an initialised recovery record must be refused (exit $rc)" >&2; return 1; }
  ! ops_compose ps --status running --services | grep -qxE 'proxy|app|daemon' || { echo "the refused promotion started or left a serving service running" >&2; return 1; }
  release recovery-init $tag_a || return 1
  release promote $tag_a || return 1
  [[ $(record_field $tag_a recovery_head) =~ ^[0-9]+:[0-9a-f]{64}$ ]] || { echo "the release record has no recovery_head after promote" >&2; return 1; }
  [[ $(record_field $tag_a current) == $tag_a ]] || { echo "current is not $tag_a" >&2; return 1; }
  proxy_health || return 1
  # The promoted app really runs the pinned tag, and the old image's record is the operator-asserted one.
  assert_runs $tag_a || return 1
  release register $tag_old "$old_migrations_max" "$(record_field $tag_a event_schema_supported_max)" || return 1
  echo "records: a embeds migrations $(record_field $tag_a migrations_embedded_max) / schema $(record_field $tag_a event_schema_supported_max); old embeds $old_migrations_max"
  ((old_migrations_max < $(record_field $tag_a migrations_embedded_max))) || { echo "the old image must embed fewer migrations" >&2; return 1; }
}
if ((status == 0)); then stage infra-up infra_up; fi
if ((status == 0)); then stage promote-a promote_a; fi

# 5. (c) Configuration applied: the lowered PDF limit refuses an upload that the committed limit would take, an upload
#    within it is accepted, and the object exists in the S3 bucket (listed with one signed request from the host).
seed_topic() {
  local out
  out=$(ops_compose run --rm --no-deps -T -e TRACER_OWNER_PASSWORD -e TRACER_OBSERVER_PASSWORD \
    -v "$worktree/e2e/fixtures:/fixtures:ro" app /app/cli seed --fixture /fixtures/tracer.json --json) || return 1
  # The CLI prints progress lines and then one pretty-printed JSON document: parse from its first brace.
  topic_id=$(printf '%s\n' "$out" \
    | node -e 'let s = ""; process.stdin.on("data", d => (s += d)).on("end", () => { const id = JSON.parse(s.slice(s.indexOf("{"))).topics?.[0]?.topic_id; if (!id) process.exit(1); console.log(id); });') || return 1
  echo "seeded throwaway topic $topic_id"
}

s3_count() { client s3-count "http://127.0.0.1:$s3_port" "$IDEAPOT_S3_BUCKET" "$IDEAPOT_S3_ACCESS_KEY_ID"; }

config_applied() {
  local before mid after committed out key
  committed=$(node -p 'JSON.parse(require("node:fs").readFileSync("config/pilot/input-budget.json", "utf8")).pdf.max_bytes') || return 1
  ((committed > pdf_limit + 1)) || { echo "the committed pilot PDF limit $committed must exceed the rehearsal limit $pdf_limit by more than one byte" >&2; return 1; }
  seed_topic || return 1
  before=$(s3_count) || return 1
  client upload "$port" "$run/certs/ca.pem" pilot.test "$topic_id" over "$pdf_limit" || return 1
  mid=$(s3_count) || return 1
  ((mid == before)) || { echo "the rejected upload changed the bucket: $before -> $mid objects" >&2; return 1; }
  out=$(client upload "$port" "$run/certs/ca.pem" pilot.test "$topic_id" within "$pdf_limit") || return 1
  echo "$out"
  key=$(sed -n 's/^KEY //p' <<< "$out")
  [[ -n $key ]] || { echo "no blob key in the upload answer" >&2; return 1; }
  after=$(s3_count) || return 1
  echo "bucket $IDEAPOT_S3_BUCKET objects: $before -> $mid (rejected) -> $after (accepted)"
  ((after == mid + 1)) || { echo "expected exactly one new object in the bucket after the accepted upload" >&2; return 1; }
  client s3-has "http://127.0.0.1:$s3_port" "$IDEAPOT_S3_BUCKET" "$IDEAPOT_S3_ACCESS_KEY_ID" "$key" || return 1
}
if ((status == 0)); then stage config-applied config_applied; fi

# 6. (d) Compatible rollback: B is promoted, then rolled back to A; the stack answers /health and runs A.

compatible_rollback() {
  release promote $tag_b || return 1
  [[ $(record_field $tag_b current) == $tag_b ]] && assert_runs $tag_b || { echo "B is not running after promote" >&2; return 1; }
  proxy_health || return 1
  release rollback $tag_a || return 1
  [[ $(record_field $tag_a current) == $tag_a ]] && assert_runs $tag_a || { echo "A is not running after rollback" >&2; return 1; }
  proxy_health || return 1
  # An unknown tag has no record: refused, and the running stack is untouched.
  if release rollback no-such-release; then echo "a rollback to an unrecorded tag must be refused" >&2; return 1; fi
  proxy_health || return 1
}
if ((status == 0)); then stage compatible-rollback compatible_rollback; fi

# assert_stopped: no proxy, app or daemon container runs, and the proxy port refuses connections.
assert_stopped() {
  local running service
  running=$(ops_compose ps --status running --services) || return 1
  for service in proxy app daemon; do
    if grep -qx "$service" <<< "$running"; then echo "$service is still running after a refused rollback" >&2; return 1; fi
  done
  if port_open "$port"; then echo "the proxy port $port still accepts connections" >&2; return 1; fi
  echo "proxy, app and daemon are stopped; port $port refuses connections"
}

# expect_refused <rollback|promote> <tag> <named-number> <other-number>: the command exits 1, says REFUSED, names only
# <named-number>, and leaves proxy, app and daemon stopped.
expect_refused() {
  local verb=$1 tag=$2 named=$3 other=$4 out rc=0
  out=$(release "$verb" "$tag" 2>&1) || rc=$?
  echo "$out"
  ((rc == 1)) || { echo "$verb $tag exited $rc, expected 1" >&2; return 1; }
  grep -qF "REFUSED" <<< "$out" || { echo "no REFUSED line" >&2; return 1; }
  grep -qF "$named" <<< "$out" || { echo "the refusal does not name $named" >&2; return 1; }
  if grep -qF "$other" <<< "$out"; then echo "the refusal names $other too" >&2; return 1; fi
  assert_stopped || return 1
}

# 7. (e) Incompatible schema: the old image embeds fewer migrations than the database has applied.
refuse_schema() {
  local out rc=0
  release promote $tag_a || return 1
  proxy_health || return 1
  # The old image cannot run recovery-check, so a rollback to it is refused by the recovery precheck, before anything is
  # stopped (the schema axis of the guard is covered by the release script's self-test).
  out=$(release rollback $tag_old 2>&1) || rc=$?
  echo "$out"
  ((rc == 1)) && grep -q "REFUSED" <<< "$out" && grep -q "recovery record" <<< "$out" || { echo "a rollback to an image without recovery-check must be refused by the recovery precheck (exit $rc)" >&2; return 1; }
  proxy_health || { echo "the refused rollback must leave the running stack untouched" >&2; return 1; }
}
if ((status == 0)); then stage refuse-schema refuse_schema; fi

# 8. (f) Incompatible payload: one event of the throwaway topic gets a schema version above what the target supports.
#    Safe: the database belongs to this run's own compose project and is removed by `down -v`.
refuse_payload() {
  local raised out
  release promote $tag_a || return 1
  proxy_health || return 1
  raised=$(($(record_field $tag_b event_schema_supported_max) + 1))
  out=$(printf 'UPDATE events SET schema_version = %s WHERE sequence_number = (SELECT max(sequence_number) FROM events);\n' "$raised" \
    | ops_compose exec -T postgres sh -c 'psql -v ON_ERROR_STOP=1 -U "$POSTGRES_USER" -d "$POSTGRES_DB"') || return 1
  echo "$out"
  grep -qx 'UPDATE 1' <<< "$out" || { echo "the tamper did not update exactly one event" >&2; return 1; }
  expect_refused rollback $tag_b ledger_event_schema_max migrations_applied_max || return 1
}
if ((status == 0)); then stage refuse-payload refuse_payload; fi

# 9. (g) Promote guards an existing database: the same doctored database refuses a promotion of A (its ledger holds a
#    schema version above what A supports) and everything stays stopped.
refuse_promote() {
  expect_refused promote $tag_a ledger_event_schema_max migrations_applied_max || return 1
}
if ((status == 0)); then stage refuse-promote refuse_promote; fi

# 10. Teardown of this project only; summary.
ops_compose logs --no-color > "$evidence/pilot-ops-service.log" 2>&1 || true
if ! ops_compose down -v --remove-orphans > "$evidence/down.log" 2>&1; then
  echo "teardown of $COMPOSE_PROJECT_NAME failed; see $evidence/down.log" >&2
  ((status != 0)) || status=1
fi
exit "$status"
