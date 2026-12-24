#!/usr/bin/env bash
# Local PG/Turso compose e2e for one IdeaPot worktree. Reuses the helper functions of the checkout's own
# e2e/compose-e2e.sh (missing-only .env with random secrets, digest-pinned dxtools) so the inputs are the CI ones.
#
# usage: scripts/verify-browser.sh <worktree> <evidence-dir> <pg|turso|both> [--smoke | --shards N (1-99) | playwright args...]
#        scripts/verify-browser.sh --preflight <worktree>
#        scripts/verify-browser.sh --self-test
#   no playwright args  -> the compose service's own command (the whole suite, both Playwright projects)
#   playwright args     -> only those: e.g.  --project=sharing-defaults --no-deps data-processing-approval.spec.ts
#   --smoke             -> the named Turso smoke set (`npm run test:smoke` in e2e/): six tests, no retries; the same
#                          shell script as `e2e/compose-e2e.sh --smoke`. It is the only argument after the backend.
#                          It does not replace the full suite or `cargo xtask conformance`.
#   --shards N          -> the whole suite in N shards that run at the same time, each in its own Compose project with
#                          its own database, volumes and copy of e2e/, demo/ and config/ under a fresh <evidence>/shards-<backend>-XXXXXX/shard-<i>/. N is 1 to 99.
#                          It is the only argument after the backend. Rows: one per shard, then <backend>-total.
# The evidence dir must already exist and contain a `.owned` file (create it in an earlier call).
#
# Start check (also `--preflight`): the file system holding the worktree must be below IDEAPOT_VERIFY_MAX_USED_PCT
# (default 90) percent used, or the run does not start. The Docker build cache is only reported: above
# IDEAPOT_VERIFY_WARN_CACHE_GB (default 60) reclaimable gigabytes the check prints a warning. This script never
# prunes a cache or deletes a target: the Docker builder cache and /mnt/build are shared with other projects, so
# freeing them needs the owner's approval (README, "Local verification runner").
# The only thing the run itself removes is its own compose project (`down -v`).
set -euo pipefail

# Whole-number gigabytes of a Docker size such as 46.59GB, 512MB, 3kB or 0B.
size_to_gb() {
  awk -v s="$1" 'BEGIN {
    n = s + 0; u = s; sub(/^[0-9.]+/, "", u)
    if (u == "TB") n *= 1000; else if (u == "MB") n /= 1000; else if (u == "kB" || u == "KB" || u == "B" || u == "") n /= 1000000
    printf "%d", n
  }'
}

# disk_ok <used percent> <max percent>: true when the file system is below the limit.
disk_ok() { (($1 < $2)); }

preflight() {
  local path=$1 max=${IDEAPOT_VERIFY_MAX_USED_PCT:-90} warn=${IDEAPOT_VERIFY_WARN_CACHE_GB:-60} used cache gb
  used=$(df -P "$path" | awk 'NR == 2 { gsub("%", "", $5); print $5 }')
  echo "preflight: $path is ${used}% used (limit ${max}%)"
  if ! disk_ok "$used" "$max"; then
    echo "preflight: refusing to start: free space on this file system first (only your own targets, with their safe-clean helper; shared caches need their owner's approval)" >&2
    return 1
  fi
  if ! cache=$(docker system df --format '{{.Type}}={{.Reclaimable}}' 2> /dev/null | awk -F= '$1 == "Build Cache" { sub(/ .*/, "", $2); print $2 }'); then
    echo "preflight: could not read the Docker build cache size (docker system df failed); continuing" >&2
    cache=
  fi
  if [[ -n $cache ]]; then
    gb=$(size_to_gb "$cache")
    echo "preflight: Docker build cache reclaimable ${cache}"
    if ((gb >= warn)); then
      echo "preflight: WARNING reclaimable build cache is at least ${warn} GB; it is shared with other projects, so prune it only with the owner's approval" >&2
    fi
  fi
}

# passed_count <log>: the sum of Playwright's "N passed" result lines; status 1 when the log has none.
passed_count() {
  awk '{ gsub(/\r|\033\[[0-9;]*m/, "") } /^ +[0-9]+ passed/ { s += $1; found = 1 } END { print s + 0; exit !found }' "$1"
}

# copy_shard_tree <worktree> <destination>: the test inputs of one shard, without the installed modules, old results, reports and local credentials files.
copy_shard_tree() {
  mkdir -p "$2"
  tar -C "$1" --exclude=e2e/node_modules --exclude=e2e/test-results --exclude=e2e/.env --exclude=e2e/.npmrc --exclude=e2e/playwright-report -cf - e2e demo config | tar -C "$2" -xf -
}

# run_shard <backend> <profile> <service> <i> <n> <project> <bind root>: one shard in its own project; runs in a subshell.
# Writes "<run status> <seconds> <teardown status>" to <evidence>/<label>.result.
run_shard() {
  local backend=$1 profile=$2 service=$3 i=$4 n=$5 project=$6 dir=$7 label start=$SECONDS run=0 down=0 last=false
  label=$backend-shard-${i}of$n
  if ((i == n)); then last=true; fi
  export COMPOSE_PROJECT_NAME=$project IDEAPOT_E2E_BIND_ROOT=$dir
  docker compose --profile "$profile" run -T --rm --build "$service" /bin/sh -ec "$SHARD_SHELL" "$i/$n" "$last" > "$evidence/$label.log" 2>&1 || run=$?
  docker compose --profile "$profile" logs --no-color > "$evidence/$label-service.log" 2>&1 || true
  docker compose --profile "$profile" down -v --remove-orphans --rmi local > "$evidence/$label-down.log" 2>&1 || down=$?
  printf '%s\t%s\t%s\n' "$run" "$((SECONDS - start))" "$down" > "$evidence/$label.result"
}

# run_sharded <backend> <profile> <service> <n>: N shards at the same time, one row per shard, then the total row.
# Returns 1 when any shard failed, failed to tear down, ran zero tests or printed no result line.
run_sharded() {
  local backend=$1 profile=$2 service=$3 n=$4 wall=$SECONDS suffix i label project run secs down passed total=0 result=0 note build root row failed=
  local -a pids=() kept=()
  suffix=$(od -An -N4 -tx1 /dev/urandom | tr -d ' \n')
  build=$prefix-$backend-build-$suffix
  shard_projects+=("$profile $build")
  if ! COMPOSE_PROJECT_NAME=$build docker compose --profile "$profile" build --with-dependencies "$service" > "$evidence/$backend-build.log" 2>&1; then
    echo "image build failed; see $evidence/$backend-build.log" >&2
    return 1
  fi
  COMPOSE_PROJECT_NAME=$build docker compose --profile "$profile" down --remove-orphans --rmi local > "$evidence/$backend-build-down.log" 2>&1 || true
  shard_projects=()
  # A fresh tree per run and backend: nothing of an earlier run in a reused evidence directory leaks into a shard.
  root=$(mktemp -d "$evidence/shards-$backend-XXXXXX") || return 1
  for ((i = 1; i <= n; i++)); do
    label=$backend-shard-${i}of$n
    project=$prefix-$backend-s${i}of$n-$suffix
    rm -f "$evidence/$label.result"
    if ! copy_shard_tree "$worktree" "$root/shard-$i"; then
      echo "setup failed: could not copy the test inputs to $root/shard-$i" > "$evidence/$label.log"
      printf '1\t0\t0\n' > "$evidence/$label.result"
      continue
    fi
    shard_projects+=("$profile $project")
    run_shard "$backend" "$profile" "$service" "$i" "$n" "$project" "$root/shard-$i" &
    pids+=($!)
    shard_pids+=($!)
  done
  for i in "${pids[@]}"; do wait "$i" || true; done
  shard_pids=()
  for ((i = 1; i <= n; i++)); do
    label=$backend-shard-${i}of$n
    note=
    if [[ -f $evidence/$label.result ]]; then
      IFS=$'\t' read -r run secs down < "$evidence/$label.result"
    else
      run=1 secs=0 down=1 note=" no result file"
    fi
    if passed=$(passed_count "$evidence/$label.log" 2> /dev/null); then
      ((passed > 0)) || note+=" ran zero tests"
    else
      passed=0 note+=" no result line in the log"
    fi
    ((run == 0)) || note+=" failed"
    if ((down != 0)); then
      note+=" teardown failed (see $evidence/$label-down.log)"
      kept+=("$profile $prefix-$backend-s${i}of$n-$suffix")
    fi
    row=$run
    if [[ -n $note ]]; then
      result=1 failed+=" $label"
      ((row != 0)) || row=1
    fi
    total=$((total + passed))
    printf '%s\t%s\t%ss\t%s\tpassed=%s%s\n' "$label" "$row" "$secs" "$evidence/$label.log" "$passed" "$note" | tee -a "$summary"
  done
  shard_projects=("${kept[@]}")
  printf '%s\t%s\t%ss\t%s\tpassed=%s shards=%s%s\n' "$backend-total" "$result" "$((SECONDS - wall))" "$evidence" "$total" "$n" "${failed:+ failed:$failed}" | tee -a "$summary"
  return "$result"
}

self_test() {
  [[ $(size_to_gb 46.59GB) == 46 && $(size_to_gb 512MB) == 0 && $(size_to_gb 3kB) == 0 && $(size_to_gb 1.2TB) == 1200 ]] || { echo "self-test: size_to_gb" >&2; return 1; }
  disk_ok 89 90 || { echo "self-test: 89 of 90 must pass" >&2; return 1; }
  ! disk_ok 90 90 || { echo "self-test: 90 of 90 must fail" >&2; return 1; }
  ! IDEAPOT_VERIFY_MAX_USED_PCT=1 preflight / > /dev/null 2>&1 || { echo "self-test: a 1% limit must refuse to start" >&2; return 1; }
  IDEAPOT_VERIFY_MAX_USED_PCT=101 preflight / > /dev/null 2>&1 || { echo "self-test: a 101% limit must start" >&2; return 1; }
  local err out status
  status=0
  err=$(bash "$0" /nonexistent /nonexistent turso --smoke --project=existing 2>&1 > /dev/null) || status=$?
  [[ $status == 2 && $err == *"--smoke takes no other arguments"* ]] || { echo "self-test: --smoke refusal message" >&2; return 1; }
  status=0
  err=$(bash "$0" /nonexistent /nonexistent turso --project=existing --smoke 2>&1 > /dev/null) || status=$?
  [[ $status == 2 && $err == *"--smoke takes no other arguments"* ]] || { echo "self-test: --smoke after other arguments must exit 2 with usage" >&2; return 1; }
  local directory
  directory=$(mktemp -d)
  printf 'Running 4 tests\n  3 passed (1.0m)\n  1 skipped\n\033[32m  2 passed\033[0m (2s)\r\n' > "$directory/log"
  [[ $(passed_count "$directory/log") == 5 ]] || { rm -rf "$directory"; echo "self-test: passed_count sum" >&2; return 1; }
  printf '  1 failed\n' > "$directory/log"
  status=0
  err=$(passed_count "$directory/log") || status=$?
  [[ $status == 1 && $err == 0 ]] || { rm -rf "$directory"; echo "self-test: a log without a result line must fail" >&2; return 1; }
  mkdir -p "$directory/src/e2e/node_modules" "$directory/src/e2e/test-results" "$directory/src/demo" "$directory/src/config"
  mkdir -p "$directory/src/e2e/playwright-report"
  touch "$directory/src/e2e/.env" "$directory/src/e2e/.npmrc" "$directory/src/e2e/playwright-report/i" "$directory/src/e2e/a.spec.ts" "$directory/src/e2e/node_modules/m" "$directory/src/e2e/test-results/r" "$directory/src/demo/d" "$directory/src/config/c"
  copy_shard_tree "$directory/src" "$directory/dst"
  [[ -f $directory/dst/e2e/a.spec.ts && -f $directory/dst/demo/d && -f $directory/dst/config/c && ! -e $directory/dst/e2e/.env && ! -e $directory/dst/e2e/.npmrc && ! -e $directory/dst/e2e/playwright-report && ! -e $directory/dst/e2e/node_modules && ! -e $directory/dst/e2e/test-results ]] \
    || { rm -rf "$directory"; echo "self-test: shard tree copy" >&2; return 1; }
  # The sharded branch with a stubbed docker: two shards, the second fails.
  mkdir -p "$directory/src2/e2e" "$directory/src2/demo" "$directory/src2/config" "$directory/bin" "$directory/ev"
  cat > "$directory/bin/docker" <<'STUB'
#!/usr/bin/env bash
printf '%s\t%s\n' "${COMPOSE_PROJECT_NAME-}" "${*//$'\n'/ }" >> "$STUB_LOG"
if [[ $1 == compose && " $* " == *" run "* ]]; then
  if [[ ${COMPOSE_PROJECT_NAME-} == *s2of2* ]]; then echo '  1 failed'; exit 1; fi
  echo '  3 passed (1s)'
fi
exit 0
STUB
  chmod +x "$directory/bin/docker"
  status=0
  out=$(
    export STUB_LOG=$directory/docker.log PATH="$directory/bin:$PATH"
    eval "$(sed -e '/^cd "\$(dirname/d' -e '$d' "$(dirname "$0")/../e2e/compose-e2e.sh")"
    worktree=$directory/src2 evidence=$directory/ev prefix=p summary=$directory/ev/browser-summary.tsv
    run_sharded turso turso-e2e playwright-turso 2 > /dev/null
  ) || status=$?
  local rows=$directory/ev/browser-summary.tsv
  [[ $status == 1 ]] && grep -Fq $'turso-shard-1of2\t0\t' "$rows" && grep -Fq $'turso-shard-2of2\t1\t' "$rows" \
    && grep -E $'^turso-total\t1\t' "$rows" | grep -Fq 'passed=3 shards=2 failed: turso-shard-2of2' \
    || { cat "$rows" >&2; rm -rf "$directory"; echo "self-test: sharded rows and exit status" >&2; return 1; }
  local project
  for project in 1of2 2of2; do
    grep -E "^p-turso-s$project-[0-9a-f]+"$'\t'"compose --profile turso-e2e down -v" "$directory/docker.log" > /dev/null \
      && grep -E "^p-turso-s$project-[0-9a-f]+"$'\t'"compose --profile turso-e2e run" "$directory/docker.log" > /dev/null \
      || { rm -rf "$directory"; echo "self-test: shard $project run and teardown" >&2; return 1; }
  done
  [[ $(grep -F ' run ' "$directory/docker.log" | cut -f1 | sort -u | wc -l) == 2 ]] || { rm -rf "$directory"; echo "self-test: shard projects must be distinct" >&2; return 1; }
  grep -Fq 'build --with-dependencies playwright-turso' "$directory/docker.log" || { rm -rf "$directory"; echo "self-test: scoped build" >&2; return 1; }
  rm -rf "$directory"
  for err in '--shards' '--shards 0' '--shards x' '--shards 04' '--shards 2 --project=existing' '--project=existing --shards 2' '--shards 2 --smoke' '--smoke --shards 2' '--shards 2 3' '--shards 100' '--shards 99999999999999999999'; do
    status=0
    # Intentional splitting supplies the invalid argument lists.
    out=$(bash "$0" /nonexistent /nonexistent turso $err 2>&1 > /dev/null) || status=$?
    [[ $status == 2 && $out == *usage* ]] || { echo "self-test: '$err' must exit 2 with usage" >&2; return 1; }
  done
  grep -Fq 'SHARD_SHELL' "$(dirname "$0")/../e2e/compose-e2e.sh" || { echo "self-test: shared shard script" >&2; return 1; }
  grep -Fq 'npm run test:smoke' "$(dirname "$0")/../e2e/compose-e2e.sh" || { echo "self-test: shared smoke script" >&2; return 1; }
  echo "verify-browser self-test ok"
}

case ${1:-} in
  --self-test) self_test; exit ;;
  --preflight) preflight "${2:?worktree}"; exit ;;
esac

usage="usage: $0 <worktree> <evidence-dir> <pg|turso|both> [--smoke | --shards N (1-99) | playwright args...]"
(($# >= 3)) || { echo "$usage" >&2; exit 2; }
worktree=$1 evidence=$2 which=$3; shift 3
shards=0
for argument in "$@"; do
  if [[ $argument == --shards ]]; then
    { (($# == 2)) && [[ $1 == --shards && $2 =~ ^[1-9][0-9]?$ ]]; } \
      || { echo "--shards takes one whole number from 1 to 99 and no other arguments; $usage" >&2; exit 2; }
    shards=$2
  fi
done
((shards == 0)) || shift 2
smoke=false
for argument in "$@"; do
  if [[ $argument == --smoke ]]; then
    (($# == 1)) || { echo "--smoke takes no other arguments; usage: $0 <worktree> <evidence-dir> <pg|turso|both> --smoke" >&2; exit 2; }
    smoke=true
  fi
done
[[ $smoke == false ]] || shift
case $which in pg | turso | both) ;; *) echo "backend must be pg, turso or both, not '$which'" >&2; exit 2 ;; esac
[[ -d $worktree/e2e && -f $evidence/.owned ]] || { echo "need a worktree and an owned evidence dir" >&2; exit 2; }
worktree=$(cd "$worktree" && pwd -P) evidence=$(cd "$evidence" && pwd -P)
# Only projects this run creates are ever torn down: never act on an inherited name.
unset COMPOSE_PROJECT_NAME
preflight "$worktree"
cd "$worktree"
# Source the checkout's helper functions without running its main or its cd.
eval "$(sed -e '/^cd "\$(dirname/d' -e '$d' e2e/compose-e2e.sh)"
prepare_ci_env "$PWD" 2>&1 | tee -a "$evidence/env.log"
export COMPOSE_FILE=$GATE_COMPOSE_FILE BUILDX_BAKE_ENTITLEMENTS_FS=0 IDEAPOT_DXTOOLS_CONTEXT=$DXTOOLS_CONTEXT
export IDEAPOT_E2E_BIND_ROOT=$PWD
export LOG_DIR=$evidence
unset RUST_LOG DATABASE_URL
[[ -d $DXTOOLS_CONTEXT ]] || run_logged prepare-dxtools prepare_dxtools
summary=$evidence/browser-summary.tsv
status=0
prefix=ideapot-verify-$(basename "$worktree" | tr -c 'a-z0-9' '-' | sed 's/^-*//; s/-*$//')
shard_pids=() shard_projects=()
cleanup() {
  local pid entry
  for pid in "${shard_pids[@]}"; do
    pkill -P "$pid" 2> /dev/null || true
    kill "$pid" 2> /dev/null || true
  done
  for entry in "${shard_projects[@]}"; do
    COMPOSE_PROJECT_NAME=${entry#* } docker compose --profile "${entry%% *}" down -v --remove-orphans --rmi local > "$evidence/exit-down-${entry#* }.log" 2>&1 || true
  done
  [[ -n ${profile:-} && -n ${COMPOSE_PROJECT_NAME:-} ]] || return 0
  docker compose --profile "$profile" down -v --remove-orphans > "$evidence/exit-down.log" 2>&1 || true
}
trap cleanup EXIT
trap 'exit 130' INT
trap 'exit 143' TERM

for backend in $([[ $which == both ]] && echo pg turso || echo "$which"); do
  if [[ $backend == pg ]]; then profile=e2e; service=playwright; else profile=turso-e2e; service=playwright-turso; fi
  if ((shards > 0)); then
    run_sharded "$backend" "$profile" "$service" "$shards" || status=$?
    profile=
    ((status == 0)) || break
    continue
  fi
  export COMPOSE_PROJECT_NAME="$prefix-$backend-$(od -An -N4 -tx1 /dev/urandom | tr -d ' \n')"
  start=$SECONDS
  label=$backend
  [[ $smoke == false ]] || label=$backend-smoke
  docker compose --profile "$profile" down -v --remove-orphans > "$evidence/$backend-pre-down.log" 2>&1 || true
  if [[ $smoke == true ]]; then
    docker compose --profile "$profile" run --rm --build "$service" /bin/sh -ec "$SMOKE_SHELL" > "$evidence/$label.log" 2>&1 || status=$?
  elif (($# == 0)); then
    docker compose --profile "$profile" run --rm --build "$service" > "$evidence/$backend.log" 2>&1 || status=$?
  else
    docker compose --profile "$profile" run --rm --build "$service" /bin/sh -ec '
      npm ci --no-audit --no-fund
      npm run check:helpers
      npm run typecheck
      node -e '\''(async()=>{const until=Date.now()+90000; while(Date.now()<until){try{const r=await fetch(process.env.PLAYWRIGHT_BASE_URL,{signal:AbortSignal.timeout(1500)}); if(r.status<500){await r.body?.cancel(); return;}}catch{} await new Promise(r=>setTimeout(r,250));} throw Error("App not ready")})().catch(e=>{console.error(e);process.exitCode=1})'\''
      exec npx --no-install playwright test "$@" --retries=0 --trace=retain-on-failure --output="test-results/$0"
    ' "$backend" "$@" > "$evidence/$backend.log" 2>&1 || status=$?
  fi
  printf '%s\t%s\t%ss\t%s\n' "$label" "$status" "$((SECONDS - start))" "$evidence/$label.log" | tee -a "$summary"
  docker compose --profile "$profile" logs --no-color > "$evidence/$backend-service.log" 2>&1 || true
  if ! docker compose --profile "$profile" down -v --remove-orphans > "$evidence/$backend-down.log" 2>&1; then
    echo "teardown of $COMPOSE_PROJECT_NAME failed; see $evidence/$backend-down.log" >&2
    ((status != 0)) || status=1
  fi
  ((status == 0)) || break
done
exit "$status"
