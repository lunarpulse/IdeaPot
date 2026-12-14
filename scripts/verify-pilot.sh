#!/usr/bin/env bash
# Pilot HTTPS profile check for one IdeaPot worktree: a throwaway test CA, the effective-configuration assertions, the
# pilot Playwright project over HTTPS against the e2e stack, the published ports of the running stack, and host-side
# probes of the proxy. Same inputs and runner conventions as scripts/verify-browser.sh (the checkout's own
# e2e/compose-e2e.sh helpers, an `.owned` evidence dir, only its own compose project, no pruning).
#
# usage: scripts/verify-pilot.sh <worktree> <evidence-dir> [playwright args...]
#        scripts/verify-pilot.sh --self-test
#   playwright args -> extra arguments of `playwright test` for the pilot-https project, e.g. pilot-https.spec.ts
# The evidence dir must already exist and contain a `.owned` file.
set -euo pipefail

# free_port: a port the operating system just gave to a listener on 127.0.0.1 and took back.
free_port() {
  node -e 'const s = require("node:net").createServer(); s.listen(0, "127.0.0.1", () => { console.log(s.address().port); s.close(); });'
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
  local found evidence summary status
  found=$(free_port)
  [[ $found =~ ^[0-9]+$ ]] && ((found > 0)) || { echo "self-test: free_port must print a port, got '$found'" >&2; return 1; }
  # The port can be bound right away.
  node -e 'const s = require("node:net").createServer(); s.on("error", () => process.exit(1)); s.listen(Number(process.argv[1]), "127.0.0.1", () => s.close());' "$found" \
    || { echo "self-test: port $found was not free" >&2; return 1; }
  # A failing function makes its stage fail; a passing one does not.
  evidence=$(mktemp -d) summary=$evidence/summary.tsv status=0
  failing() { node -e 'process.exit(3)' || return 1; echo "not reached"; }
  passing() { node -e 'process.exit(0)' || return 1; }
  stage self-pass passing > /dev/null
  ((status == 0)) || { echo "self-test: a passing stage must not set the status" >&2; rm -rf -- "$evidence"; return 1; }
  stage self-fail failing > /dev/null
  ((status != 0)) || { echo "self-test: a failing stage must set the status" >&2; rm -rf -- "$evidence"; return 1; }
  rm -rf -- "$evidence"
  echo "verify-pilot self-test ok"
}

case ${1:-} in
  --self-test) self_test; exit ;;
esac

(($# >= 2)) || { echo "usage: $0 <worktree> <evidence-dir> [playwright args...]" >&2; exit 2; }
worktree=$1 evidence=$2; shift 2
[[ -d $worktree/e2e && -f $evidence/.owned ]] || { echo "need a worktree and an owned evidence dir" >&2; exit 2; }
worktree=$(cd "$worktree" && pwd -P) evidence=$(cd "$evidence" && pwd -P)
cd "$worktree"
for tool in node openssl docker; do command -v "$tool" > /dev/null || { echo "$tool is required" >&2; exit 2; }; done
# Disk and builder-cache start check, the same as verify-browser.sh (this script never prunes).
"$worktree/scripts/verify-browser.sh" --preflight "$worktree"
# Source the checkout's helper functions without running its main or its cd.
eval "$(sed -e '/^cd "\$(dirname/d' -e '$d' e2e/compose-e2e.sh)"
prepare_ci_env "$PWD" 2>&1 | tee -a "$evidence/env.log"
export BUILDX_BAKE_ENTITLEMENTS_FS=0 IDEAPOT_DXTOOLS_CONTEXT=$DXTOOLS_CONTEXT
export IDEAPOT_E2E_BIND_ROOT=$PWD
export LOG_DIR=$evidence
unset RUST_LOG DATABASE_URL NODE_EXTRA_CA_CERTS
[[ -d $DXTOOLS_CONTEXT ]] || run_logged prepare-dxtools prepare_dxtools

summary=$evidence/pilot-summary.tsv
status=0

# 1. Per-run directories under this worktree's git-ignored test-results/, created (never reused) and removed by this
#    run alone: the test CA, and a scratch place for the missing-certificate controls.
run_id=$(od -An -N4 -tx1 /dev/urandom | tr -d ' \n')
certs=$worktree/test-results/pilot-certs-$run_id
scratch=$worktree/test-results/pilot-scratch-$run_id
made_dirs=()
cleanup() {
  docker compose --profile e2e down -v --remove-orphans > "$evidence/exit-down.log" 2>&1 || true
  local dir
  for dir in ${made_dirs[@]+"${made_dirs[@]}"}; do rm -rf -- "$dir"; done
}
trap cleanup EXIT
mkdir -p "$worktree/test-results"
mkdir "$certs"
made_dirs+=("$certs")
mkdir "$scratch"
made_dirs+=("$scratch")
scripts/pilot-test-ca.sh "$certs" pilot.test | tee "$evidence/pilot-ca.log"

# 2. Pilot environment.
port=$(free_port)
export IDEAPOT_PILOT_HOST=pilot.test IDEAPOT_PILOT_CERT_DIR=$certs IDEAPOT_PILOT_PORT=$port IDEAPOT_PILOT_BIND=127.0.0.1
# The pilot override requires the release image and the S3 settings even for `config` and `run --no-deps`: placeholders
# here (nothing in this script starts the pilot `app` or `daemon`; the stack under test is app-e2e).
export IDEAPOT_PILOT_IMAGE=ideapot-pilot:verify-placeholder IDEAPOT_PILOT_CONFIG_DIR=$PWD/config IDEAPOT_S3_ENDPOINT=http://rustfs:9000 IDEAPOT_S3_BUCKET=ideapot-e2e \
  IDEAPOT_S3_ACCESS_KEY_ID=placeholder IDEAPOT_S3_SECRET_ACCESS_KEY=placeholder IDEAPOT_S3_ALLOW_HTTP=true \
  IDEAPOT_RECOVERY_S3_ENDPOINT=http://rustfs:9000 IDEAPOT_RECOVERY_S3_BUCKET=ideapot-recovery \
  IDEAPOT_RECOVERY_S3_ACCESS_KEY_ID=placeholder IDEAPOT_RECOVERY_S3_SECRET_ACCESS_KEY=placeholder IDEAPOT_RECOVERY_S3_ALLOW_HTTP=true
base_files=docker-compose.yml:docker-compose.pilot.yml
export COMPOSE_FILE=$GATE_COMPOSE_FILE:docker-compose.pilot.yml:e2e/compose-pilot-e2e.yml
export COMPOSE_PROJECT_NAME="ideapot-verify-pilot-$run_id"

# missing_cert_check <file>: the proxy started with a certificate directory lacking <file> must run Caddy far enough to
# report the missing file and then exit non-zero. A mount or Compose error does not satisfy it.
missing_cert_check() {
  local missing=$1 dir=$scratch/missing-$1 log=$evidence/missing-$1.log rc=0 file
  mkdir "$dir" || return 1
  for file in fullchain.pem privkey.pem; do
    [[ $file == "$missing" ]] || cp "$certs/$file" "$dir/$file" || return 1
  done
  IDEAPOT_PILOT_CERT_DIR=$dir COMPOSE_FILE=$base_files timeout 30 docker compose run --rm --no-deps -T proxy > "$log" 2>&1 || rc=$?
  if ((rc == 0)); then echo "the proxy started without $missing" >&2; return 1; fi
  if ((rc == 124)); then echo "the proxy did not stop within 30 s without $missing" >&2; return 1; fi
  grep -qF "admin endpoint started" "$log" || { echo "without $missing: Caddy never started (see $log)" >&2; return 1; }
  grep -qF "no such file or directory" "$log" || { echo "without $missing: no 'no such file or directory' diagnostic (see $log)" >&2; return 1; }
  grep -F "no such file or directory" "$log" | grep -qF "$missing" || { echo "without $missing: the diagnostic does not name the file (see $log)" >&2; return 1; }
  echo "proxy without $missing exited $rc with Caddy's missing-file diagnostic"
}

# 3. Effective configuration. The base pilot files alone (no e2e profile, no test override) are the pilot deployment;
#    the merged test stack is checked as well.
assert_config() {
  local base test_stack
  base=$(COMPOSE_FILE=$base_files docker compose config --format json) || return 1
  test_stack=$(docker compose --profile e2e config --format json) || return 1
  BASE=$base TEST_STACK=$test_stack node -e '
    const base = JSON.parse(process.env.BASE).services;
    const stack = JSON.parse(process.env.TEST_STACK).services;
    const fail = [];
    const published = services =>
      Object.entries(services).flatMap(([name, s]) => (s.ports ?? []).map(p => ({ name, ...p })));
    for (const [label, services] of [["pilot", base], ["pilot test stack", stack]]) {
      const odd = published(services).filter(p => !(p.name === "proxy" || (p.name === "postgres" && p.host_ip === "127.0.0.1" && Number(p.target) === 5432)));
      if (odd.length) fail.push(`${label}: unexpected published ports: ${JSON.stringify(odd)}`);
      const proxyPorts = published(services).filter(p => p.name === "proxy");
      if (proxyPorts.length !== 1 || Number(proxyPorts[0].target) !== 443) fail.push(`${label}: proxy must publish exactly target 443, got ${JSON.stringify(proxyPorts)}`);
      if (proxyPorts.length === 1 && proxyPorts[0].host_ip !== process.env.IDEAPOT_PILOT_BIND) fail.push(`${label}: proxy must bind ${process.env.IDEAPOT_PILOT_BIND}, got ${proxyPorts[0].host_ip}`);
      for (const name of ["app", "app-e2e"]) if (services[name] && (services[name].ports ?? []).length) fail.push(`${label}: ${name} publishes a port`);
      if (services.app?.environment?.COOKIE_SECURE !== "true") fail.push(`${label}: app COOKIE_SECURE is not "true"`);
    }
    if (stack["app-e2e"]?.environment?.COOKIE_SECURE !== "true") fail.push("pilot test stack: app-e2e COOKIE_SECURE is not \"true\"");
    const connectorVariables = service => Object.keys(service?.environment ?? {}).filter(key => key.startsWith("IDEAPOT_CONNECTOR"));
    for (const name of ["app", "proxy"]) {
      if (base[name] === undefined) fail.push(`pilot: service ${name} missing`);
      else if (connectorVariables(base[name]).length) fail.push(`pilot: ${name} sets ${connectorVariables(base[name]).join(", ")}`);
    }
    const appE2e = stack["app-e2e"];
    if (appE2e === undefined) fail.push("pilot test stack: service app-e2e missing");
    else {
      if (connectorVariables(appE2e).length) fail.push(`pilot test stack: app-e2e sets ${connectorVariables(appE2e).join(", ")}`);
      if ("connector-fake" in (appE2e.depends_on ?? {})) fail.push("pilot test stack: app-e2e depends on connector-fake");
      if ((appE2e.volumes ?? []).some(v => String(v.source ?? "").includes("connector-secrets"))) fail.push("pilot test stack: app-e2e mounts connector secrets");
    }
    if (fail.length) { console.error(fail.join("\n")); process.exit(1); }
    console.log("effective configuration ok");
  ' || return 1
  # A proxy without one of its certificate files must stop, not serve.
  missing_cert_check fullchain.pem || return 1
  missing_cert_check privkey.pem || return 1
}
stage config-assertions assert_config

# 4. The stack and the pilot Playwright project (its arguments are appended to the service's entrypoint).
if ((status == 0)); then
  docker compose --profile e2e down -v --remove-orphans > "$evidence/pre-down.log" 2>&1 || true
  stage playwright docker compose --profile e2e run --rm --build playwright "$@"
fi

# 5. Published ports of this project's containers while the stack is up: only the proxy's <bind>:<port>-><443>, and
#    postgres on loopback 5432. This is the check for 80 and 8080 (nothing of this stack publishes them).
runtime_ports() {
  local listing
  listing=$(docker compose --profile e2e ps -a --format json) || return 1
  LISTING=$listing node -e '
    const text = process.env.LISTING.trim();
    const rows = text.startsWith("[") ? JSON.parse(text) : text.split("\n").filter(Boolean).map(line => JSON.parse(line));
    const published = rows.flatMap(row => (row.Publishers ?? []).filter(p => p.PublishedPort > 0).map(p => ({ service: row.Service, url: p.URL, target: p.TargetPort, published: p.PublishedPort })));
    const fail = [];
    for (const p of published) {
      const proxy = p.service === "proxy" && p.url === process.env.IDEAPOT_PILOT_BIND && p.target === 443 && String(p.published) === process.env.IDEAPOT_PILOT_PORT;
      const postgres = p.service === "postgres" && p.url === "127.0.0.1" && p.target === 5432;
      if (!proxy && !postgres) fail.push(`unexpected published port: ${JSON.stringify(p)}`);
    }
    if (!published.some(p => p.service === "proxy")) fail.push("the proxy publishes no port (is it running?)");
    if (rows.length === 0) fail.push("no containers listed");
    if (fail.length) { console.error(fail.join("\n")); process.exit(1); }
    console.log(`published ports of ${rows.length} containers ok: ${JSON.stringify(published)}`);
  ' || return 1
}
if ((status == 0)); then
  stage runtime-ports runtime_ports
fi

# 6. Host-side probes of the running proxy (the stack is still up: Playwright's dependencies stay running).
if ((status == 0)); then
  stage probe node scripts/pilot-probe.mjs "$port" "$certs/ca.pem" pilot.test
fi

docker compose --profile e2e logs --no-color > "$evidence/pilot-service.log" 2>&1 || true
if ! docker compose --profile e2e down -v --remove-orphans > "$evidence/down.log" 2>&1; then
  echo "teardown of $COMPOSE_PROJECT_NAME failed; see $evidence/down.log" >&2
  ((status != 0)) || status=1
fi
exit "$status"
