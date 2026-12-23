#!/usr/bin/env bash
# Local PG/Turso compose e2e for one IdeaPot worktree. Reuses the helper functions of the checkout's own
# e2e/compose-e2e.sh (missing-only .env with random secrets, digest-pinned dxtools) so the inputs are the CI ones.
#
# usage: scripts/verify-browser.sh <worktree> <evidence-dir> <pg|turso|both> [--smoke | playwright args...]
#        scripts/verify-browser.sh --preflight <worktree>
#        scripts/verify-browser.sh --self-test
#   no playwright args  -> the compose service's own command (the whole suite, both Playwright projects)
#   playwright args     -> only those: e.g.  --project=sharing-defaults --no-deps data-processing-approval.spec.ts
#   --smoke             -> the named Turso smoke set (`npm run test:smoke` in e2e/): six tests, no retries; the same
#                          shell script as `e2e/compose-e2e.sh --smoke`. It is the only argument after the backend.
#                          It does not replace the full suite or `cargo xtask conformance`.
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

self_test() {
  [[ $(size_to_gb 46.59GB) == 46 && $(size_to_gb 512MB) == 0 && $(size_to_gb 3kB) == 0 && $(size_to_gb 1.2TB) == 1200 ]] || { echo "self-test: size_to_gb" >&2; return 1; }
  disk_ok 89 90 || { echo "self-test: 89 of 90 must pass" >&2; return 1; }
  ! disk_ok 90 90 || { echo "self-test: 90 of 90 must fail" >&2; return 1; }
  ! IDEAPOT_VERIFY_MAX_USED_PCT=1 preflight / > /dev/null 2>&1 || { echo "self-test: a 1% limit must refuse to start" >&2; return 1; }
  IDEAPOT_VERIFY_MAX_USED_PCT=101 preflight / > /dev/null 2>&1 || { echo "self-test: a 101% limit must start" >&2; return 1; }
  local err status
  status=0
  err=$(bash "$0" /nonexistent /nonexistent turso --smoke --project=existing 2>&1 > /dev/null) || status=$?
  [[ $status == 2 && $err == *"--smoke takes no other arguments"* ]] || { echo "self-test: --smoke refusal message" >&2; return 1; }
  status=0
  err=$(bash "$0" /nonexistent /nonexistent turso --project=existing --smoke 2>&1 > /dev/null) || status=$?
  [[ $status == 2 && $err == *"--smoke takes no other arguments"* ]] || { echo "self-test: --smoke after other arguments must exit 2 with usage" >&2; return 1; }
  grep -Fq 'npm run test:smoke' "$(dirname "$0")/../e2e/compose-e2e.sh" || { echo "self-test: shared smoke script" >&2; return 1; }
  echo "verify-browser self-test ok"
}

case ${1:-} in
  --self-test) self_test; exit ;;
  --preflight) preflight "${2:?worktree}"; exit ;;
esac

(($# >= 3)) || { echo "usage: $0 <worktree> <evidence-dir> <pg|turso|both> [--smoke | playwright args...]" >&2; exit 2; }
worktree=$1 evidence=$2 which=$3; shift 3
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
cleanup() {
  [[ -n ${profile:-} && -n ${COMPOSE_PROJECT_NAME:-} ]] || return 0
  docker compose --profile "$profile" down -v --remove-orphans > "$evidence/exit-down.log" 2>&1 || true
}
trap cleanup EXIT
for backend in $([[ $which == both ]] && echo pg turso || echo "$which"); do
  if [[ $backend == pg ]]; then profile=e2e; service=playwright; else profile=turso-e2e; service=playwright-turso; fi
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
