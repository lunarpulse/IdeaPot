#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."

# Read-only reference: /tmp/ideapot-32-gates.sh e2e_pg/e2e_turso.
readonly PG_COMMANDS=$'docker compose --profile e2e down -v\ndocker compose --profile e2e run --rm --build playwright'
readonly TURSO_COMMANDS=$'docker compose --profile turso-e2e down -v\ndocker compose --profile turso-e2e run --rm --build playwright-turso'
# The smoke run: the readiness steps of the full run, then the named smoke set (`npm run test:smoke` in e2e/package.json).
# scripts/verify-browser.sh sources this file and runs the same text, so local and CI smoke runs cannot drift.
readonly READY_SHELL=$(cat <<'READY'
npm ci --no-audit --no-fund
npm run check:helpers
npm run typecheck
node -e '(async()=>{const until=Date.now()+90000; while(Date.now()<until){try{const r=await fetch(process.env.PLAYWRIGHT_BASE_URL,{signal:AbortSignal.timeout(1500)}); if(r.status<500){await r.body?.cancel(); return;}}catch{} await new Promise(r=>setTimeout(r,250));} throw Error("App not ready")})().catch(e=>{console.error(e);process.exitCode=1})'
READY
)
# One shard of the full suite: $0 is `i/N`, $1 is `true` for the shard that also runs `sharing-defaults`.
# Plain `--shard` on the whole configuration would run the depended-on `existing` project in full in every shard, so
# `existing` is sharded alone and `sharing-defaults` (deployment-wide policy writes) follows it in the last shard, in the
# same project (its own output directory, so both runs keep their traces and experience reports), only when `existing` passed (as a failed dependency skips it in the serial run). Retries stay as configured.
# scripts/verify-browser.sh runs the same text.
readonly SHARD_SHELL=$READY_SHELL$'\n'$(cat <<'SHARD'
npm run check:helpers:self-test
npm run typecheck:self-test
npm run report:self-test
rc=0
npx --no-install playwright test --project=existing --shard="$0" || rc=$?
if [ "$rc" -eq 0 ] && [ "$1" = true ]; then
  npx --no-install playwright test --project=sharing-defaults --no-deps --output=test-results/sharing-defaults || rc=$?
elif [ "$1" = true ]; then
  echo "sharing-defaults skipped: existing failed in this shard" >&2
fi
exit "$rc"
SHARD
)
readonly SMOKE_SHELL=$READY_SHELL$'\n'$(cat <<'SMOKE'
out=$(mktemp)
rc=0
npm run test:smoke > "$out" 2>&1 || rc=$?
cat "$out"
[ "$rc" -eq 0 ] || exit "$rc"
# The set is selected by line number: fewer than five `existing` passes then one `sharing-defaults` pass is a failure.
grep -Eq '^ +5 passed' "$out" && grep -Eq '^ +1 passed' "$out" || { echo 'smoke set did not run 5 existing + 1 sharing-defaults tests' >&2; exit 1; }
SMOKE
)
readonly GATE_COMPOSE_FILE=docker-compose.yml:e2e/compose-gate-override.yml
# --prebuilt adds this file last: it maps every building e2e service to the images the hosted producer loaded.
readonly GATE_IMAGES_COMPOSE_FILE=$GATE_COMPOSE_FILE:e2e/compose-gate-images.yml
readonly DXTOOLS_CONTEXT=test-results/e2e-gate/dioxus-cli-0.7.10/tools

usage() {
  echo 'usage: e2e/compose-e2e.sh [--ci-env [--prebuilt]] [--dry-run] [--smoke | --shard i/N] pg|turso | --self-test | --prepare-dxtools <dir>' >&2
  echo '  --prebuilt  run the images already loaded as IDEAPOT_GATE_KIT_IMAGE=ideapot-gate-kit:<sha> and' >&2
  echo '              IDEAPOT_GATE_BROWSER_IMAGE=ideapot-gate-browser:<sha> (same 40-hex sha); needs --ci-env; builds nothing' >&2
  echo '  --prepare-dxtools <dir>  only download and digest-check the pinned build tools into <dir>, then exit' >&2
  return 2
}

# valid_prebuilt_tags: both tag variables are set, well formed and from the same checkout sha.
valid_prebuilt_tags() {
  local kit=${IDEAPOT_GATE_KIT_IMAGE-} browser=${IDEAPOT_GATE_BROWSER_IMAGE-}
  if [[ ! "$kit" =~ ^ideapot-gate-kit:[0-9a-f]{40}$ ]]; then
    echo "--prebuilt: IDEAPOT_GATE_KIT_IMAGE must be ideapot-gate-kit:<40-hex sha>, got '$kit'." >&2
    return 2
  fi
  if [[ ! "$browser" =~ ^ideapot-gate-browser:[0-9a-f]{40}$ ]]; then
    echo "--prebuilt: IDEAPOT_GATE_BROWSER_IMAGE must be ideapot-gate-browser:<40-hex sha>, got '$browser'." >&2
    return 2
  fi
  if [[ "${kit#*:}" != "${browser#*:}" ]]; then
    echo "--prebuilt: the two images come from different checkouts (${kit#*:} and ${browser#*:})." >&2
    return 2
  fi
}

# shard_last i/N: prints true for the shard that also runs `sharing-defaults`.
shard_last() { [[ ${1%/*} == "${1#*/}" ]] && printf true || printf false; }

# valid_shard i/N: 1 <= i <= N, plain decimal numbers.
valid_shard() {
  [[ $1 =~ ^[1-9][0-9]*/[1-9][0-9]*$ ]] && (( ${1%/*} <= ${1#*/} ))
}

select_backend() {
  case "$1" in
    pg) profile=e2e; service=playwright ;;
    turso) profile=turso-e2e; service=playwright-turso ;;
    *) return 2 ;;
  esac
}

print_commands() {
  # Prebuilt runs drop --build and nothing else.
  local build=' --build'
  if [[ "${3:-false}" == true ]]; then build=''; fi
  printf 'docker compose --profile %s down -v\n' "$profile"
  if [[ "${1:-false}" == true ]]; then
    printf 'docker compose --profile %s run --rm%s %s /bin/sh -ec %q\n' "$profile" "$build" "$service" "$SMOKE_SHELL"
  elif [[ -n "${2:-}" ]]; then
    printf 'docker compose --profile %s run --rm%s %s /bin/sh -ec %q %q %q\n' "$profile" "$build" "$service" "$SHARD_SHELL" "$2" "$(shard_last "$2")"
  else
    printf 'docker compose --profile %s run --rm%s %s\n' "$profile" "$build" "$service"
  fi
}

prepare_ci_env() {
  local directory=$1 line key value temporary
  if [[ -e "$directory/.env" || -L "$directory/.env" ]]; then
    echo 'Existing .env is preserved.' >&2
    return 0
  fi
  temporary=$(mktemp "$directory/.env.gate.XXXXXX")
  chmod 600 "$temporary"
  while IFS= read -r line || [[ -n "$line" ]]; do
    if [[ "$line" == *=* && "$line" != \#* ]]; then
      key=${line%%=*}
      value=${line#*=}
      if [[ "$value" == replace-with-* || ( "$key" == CURSOR_KEY && -z "$value" ) ]]; then
        if ! value=$(openssl rand -hex 32); then rm -f "$temporary"; return 1; fi
        line="$key=$value"
      fi
    fi
    printf '%s\n' "$line" >> "$temporary"
  done < "$directory/.env.example"
  # A hard link is an atomic missing-only publish; a concurrently-created .env wins.
  if ln "$temporary" "$directory/.env" 2>/dev/null; then
    echo 'Created .env with random gate-only secrets.' >&2
  elif [[ -e "$directory/.env" || -L "$directory/.env" ]]; then
    echo 'Existing .env is preserved.' >&2
  else
    rm -f "$temporary"
    return 1
  fi
  rm -f "$temporary"
}

fetch_tool() {
  local url=$1 destination=$2 algorithm=$3 expected=$4 actual
  curl --fail --silent --show-error --location "$url" --output "$destination"
  if [[ "$algorithm" == sha512 ]]; then
    actual=$(openssl dgst -sha512 -binary "$destination" | openssl base64 -A)
  else
    actual=$(sha256sum "$destination")
    actual=${actual%% *}
  fi
  if [[ "$actual" != "$expected" ]]; then
    echo "Pinned tool digest mismatch: ${destination##*/}" >&2
    return 1
  fi
}

# prepare_dxtools [dir]: the tools land in dir (default: the gate's own context).
prepare_dxtools() {
  # Linux x86_64 matches both the CI runner and the rust:1.99-bookworm build image.
  if [[ $(uname -s) != Linux || $(uname -m) != x86_64 ]]; then
    echo 'The pinned compose gate tool context requires Linux x86_64.' >&2
    return 1
  fi
  local context=${1:-$DXTOOLS_CONTEXT} root staging
  # The staging directory is a sibling so the final move stays on one filesystem.
  root=$(dirname "$context")
  mkdir -p "$root"
  staging=$(mktemp -d "$root/preparing.XXXXXX")
  trap 'rm -rf "$staging"' EXIT
  # Version pins and cache layout come from dioxus-cli 0.7.10 src/{wasm_opt,
  # wasm_bindgen,esbuild,tailwind}.rs. That CLI names its Binaryen cache 129,
  # but its Linux download URL is explicitly version_127; preserve that input.
  mkdir -p "$staging/tools/binaryen-129" "$staging/tools/wasm-bindgen-0.2.126" \
    "$staging/tools/esbuild-0.27.3" "$staging/tools/tailwindcss-v4.1.5"
  fetch_tool https://github.com/WebAssembly/binaryen/releases/download/version_127/binaryen-version_127-x86_64-linux.tar.gz \
    "$staging/binaryen.tar.gz" sha256 c8ebe5d00c978601086bcad33b2c80fcfe33d6a8b87b754ba4ea86a9a16cc316
  tar -xzf "$staging/binaryen.tar.gz" -C "$staging/tools/binaryen-129" --strip-components=1 \
    binaryen-version_127/bin/wasm-opt binaryen-version_127/lib
  fetch_tool https://github.com/wasm-bindgen/wasm-bindgen/releases/download/0.2.126/wasm-bindgen-0.2.126-x86_64-unknown-linux-musl.tar.gz \
    "$staging/wasm-bindgen.tar.gz" sha256 064948d58e2d6c0a745216477a639ba696216d6309aaa902939d1b865b1d869d
  tar -xzf "$staging/wasm-bindgen.tar.gz" -C "$staging/tools/wasm-bindgen-0.2.126" --strip-components=1 \
    wasm-bindgen-0.2.126-x86_64-unknown-linux-musl/wasm-bindgen
  fetch_tool https://registry.npmjs.org/@esbuild/linux-x64/-/linux-x64-0.27.3.tgz \
    "$staging/esbuild.tgz" sha512 Czi8yzXUWIQYAtL/2y6vogER8pvcsOsk5cpwL4Gk5nJqH5UZiVByIY8Eorm5R13gq+DQKYg0+JyQoytLQas4dA==
  tar -xzf "$staging/esbuild.tgz" -C "$staging/tools/esbuild-0.27.3" --strip-components=2 package/bin/esbuild
  fetch_tool https://github.com/tailwindlabs/tailwindcss/releases/download/v4.1.5/tailwindcss-linux-x64 \
    "$staging/tools/tailwindcss-v4.1.5/tailwindcss" sha256 9d258a7786c22f8572aea20ed35848f8cbef1d06277e4e6b97ad8561ffc21e07
  chmod 755 "$staging/tools/binaryen-129/bin/wasm-opt" "$staging/tools/wasm-bindgen-0.2.126/wasm-bindgen" \
    "$staging/tools/esbuild-0.27.3/esbuild" "$staging/tools/tailwindcss-v4.1.5/tailwindcss"
  # Never merge a half-populated personal cache into the reproducible build context.
  if [[ -e "$context" ]]; then rm -rf "$context"; fi
  mv "$staging/tools" "$context"
  rm -rf "$staging"
  trap - EXIT
  echo 'Prepared digest-pinned dxtools for dioxus-cli 0.7.10.'
}

run_logged() {
  local stage=$1 start status
  shift
  start=$(date +%s)
  printf '[compose-e2e] %s\n' "$stage"
  set +e
  (set -e; "$@") 2>&1 | tee "$LOG_DIR/$stage.log"
  local -a statuses=("${PIPESTATUS[@]}")
  set -e
  status=${statuses[0]}
  if [[ "$status" == 0 ]]; then status=${statuses[1]}; fi
  printf '%s\t%s\t%ss\t%s\n' "$stage" "$status" "$(( $(date +%s) - start ))" "$LOG_DIR/$stage.log" | tee -a "$LOG_DIR/summary.tsv"
  return "$status"
}

configure_environment() {
  if [[ "${1:-false}" == true ]]; then export COMPOSE_FILE=$GATE_IMAGES_COMPOSE_FILE; else export COMPOSE_FILE=$GATE_COMPOSE_FILE; fi
  export BUILDX_BAKE_ENTITLEMENTS_FS=0
  export IDEAPOT_DXTOOLS_CONTEXT=$DXTOOLS_CONTEXT
  export LOG_DIR=${LOG_DIR:-$PWD/test-results/compose-gate-$(date -u +%Y%m%dT%H%M%SZ)-$$}
}

# Never trust an inherited name: runner containers share one Docker daemon.
ci_project_name() {
  local suffix
  suffix=$(od -An -N6 -tx1 /dev/urandom | tr -d ' \n')
  printf 'ideapot-e2e-%s-%s-%s-%s' "$1" "$(date -u +%Y%m%d%H%M%S)" "$$" "$suffix"
}

# Maps the physical checkout $1 through daemon-side mount metadata $2 (one
# "type<TAB>destination<TAB>source" line per mount) to the path the Docker
# daemon sees. The longest destination containing $1 on a component boundary wins.
bind_root_from_mounts() {
  local checkout=$1 mounts=$2 type destination source normalized
  local best_type='' best_destination='' best_source='' found=false
  while IFS=$'\t' read -r type destination source; do
    [[ -n "$type$destination$source" ]] || continue
    normalized=${destination%/}
    [[ "$destination" == / ]] && normalized=
    if [[ "$checkout" == "$normalized" || "$checkout" == "$normalized"/* ]]; then
      if [[ "$found" == false || ${#normalized} -gt ${#best_destination} ]]; then
        found=true; best_type=$type; best_destination=$normalized; best_source=$source
      fi
    fi
  done <<< "$mounts"
  if [[ "$found" == false ]]; then
    echo "Hosted checkout $checkout is not under any mount of the current container." >&2
    return 1
  fi
  if [[ "$best_type" != bind && "$best_type" != volume ]]; then
    echo "Mount for hosted checkout $checkout has unusable type '$best_type' (need bind or volume)." >&2
    return 1
  fi
  if [[ "$best_source" != /* || "$best_source" == *$'\n'* ]]; then
    echo "Mount for hosted checkout $checkout has no usable absolute source ('$best_source')." >&2
    return 1
  fi
  best_source=${best_source%/}
  printf '%s%s' "$best_source" "${checkout#"$best_destination"}"
}

# Hosted Gitea runs the job inside a container whose checkout lives in a volume;
# Compose sibling containers resolve bind sources on the daemon, not here.
resolve_bind_root() {
  local ci_env=$1 checkout mounts
  checkout=$(pwd -P)
  if [[ "$ci_env" != true || "${GITEA_ACTIONS-}" != true ]]; then
    printf '%s' "$checkout"
    return
  fi
  if [[ -z "${HOSTNAME-}" ]]; then
    echo 'Hosted Gitea run: HOSTNAME is unset, cannot identify the current container.' >&2
    return 1
  fi
  if ! mounts=$(docker inspect --format '{{range .Mounts}}{{.Type}}{{"\t"}}{{.Destination}}{{"\t"}}{{.Source}}{{"\n"}}{{end}}' "$HOSTNAME"); then
    echo "Hosted Gitea run: cannot inspect current container '$HOSTNAME'." >&2
    return 1
  fi
  bind_root_from_mounts "$checkout" "$mounts"
}

# Local runs stop at the first failure. CI always attempts a project-scoped
# teardown afterwards, keeps the first failure and fails if only teardown failed.
compose_stages() {
  local backend=$1 profile=$2 service=$3 ci_env=$4 smoke=${5:-false} shard=${6:-} prebuilt=${7:-false} status=0 cleanup_status=0
  # Prebuilt images are never rebuilt: --build would replace them with a build of this runner.
  local -a build=(--build)
  if [[ "$prebuilt" == true ]]; then build=(); fi
  run_logged "${backend}-down" docker compose --profile "$profile" down -v || status=$?
  if [[ "$status" == 0 && "$smoke" == true ]]; then
    run_logged "${backend}-smoke" docker compose --profile "$profile" run --rm "${build[@]}" "$service" /bin/sh -ec "$SMOKE_SHELL" || status=$?
  elif [[ "$status" == 0 && -n "$shard" ]]; then
    run_logged "${backend}-shard-${shard%/*}of${shard#*/}" docker compose --profile "$profile" run --rm "${build[@]}" "$service" /bin/sh -ec "$SHARD_SHELL" "$shard" "$(shard_last "$shard")" || status=$?
  elif [[ "$status" == 0 ]]; then
    run_logged "${backend}-playwright" docker compose --profile "$profile" run --rm "${build[@]}" "$service" || status=$?
  fi
  if [[ "$ci_env" == true ]]; then
    # Capture service logs while the project still exists; never mask the original failure.
    if [[ "$status" != 0 ]]; then
      run_logged "${backend}-service-logs" docker compose --profile "$profile" logs --no-color --tail 100 || true
    fi
    run_logged "${backend}-cleanup" docker compose --profile "$profile" down -v || cleanup_status=$?
    if [[ "$status" == 0 ]]; then status=$cleanup_status; fi
  fi
  return "$status"
}

self_test() (
  local mounts parsed
  local directory script expected actual status backend original generated key value
  script="$PWD/e2e/compose-e2e.sh"
  directory=$(mktemp -d)
  trap 'rm -rf "$directory"' EXIT
  for backend in pg turso; do
    if [[ "$backend" == pg ]]; then expected=$PG_COMMANDS; else expected=$TURSO_COMMANDS; fi
    actual=$("$script" --dry-run "$backend")
    [[ "$actual" == "$expected" ]] || { echo "self-test FAILED: $backend commands" >&2; return 1; }
  done
  for backend in pg turso; do
    if [[ "$backend" == pg ]]; then expected=$PG_COMMANDS; else expected=$TURSO_COMMANDS; fi
    actual=$("$script" --dry-run --smoke "$backend")
    [[ "${actual%%$'\n'*}" == "${expected%%$'\n'*}" ]] || { echo "self-test FAILED: $backend smoke down command" >&2; return 1; }
    # The printed command must be pasteable: parse it back and compare the script argument.
    eval "parsed=(${actual#*$'\n'})"
    [[ ${#parsed[@]} == 11 && "${parsed[7]}" == "${expected##* }" && "${parsed[8]}" == /bin/sh && "${parsed[9]}" == -ec && "${parsed[10]}" == "$SMOKE_SHELL" ]] \
      || { echo "self-test FAILED: $backend smoke command" >&2; return 1; }
    [[ "$actual" == *'npm run test:smoke'* ]]
    [[ $("$script" --smoke --dry-run "$backend") == "$actual" ]] || { echo 'self-test FAILED: smoke argument order' >&2; return 1; }
  done
  grep -Fq '"test:smoke": "playwright test --project=existing' e2e/package.json || { echo 'self-test FAILED: test:smoke script' >&2; return 1; }
  # Every <spec>:<line> of the smoke set must still point at a test( line, so an edit above it cannot drop it silently.
  local reference count=0
  for reference in $(grep -o '"test:smoke": ".*"' e2e/package.json | grep -oE '[A-Za-z0-9-]+\.spec\.ts:[0-9]+'); do
    [[ $(sed -n "${reference#*:}p" "e2e/${reference%:*}") == test\(* ]] || { echo "self-test FAILED: smoke reference $reference is not a test( line" >&2; return 1; }
    count=$((count + 1))
  done
  [[ $count == 6 ]] || { echo "self-test FAILED: test:smoke names $count tests, not 6" >&2; return 1; }
  # One shard: the printed command is pasteable and the last shard alone carries sharing-defaults.
  for backend in pg turso; do
    if [[ "$backend" == pg ]]; then expected=$PG_COMMANDS; else expected=$TURSO_COMMANDS; fi
    for key in 2/4:false 4/4:true 1/1:true; do
      actual=$("$script" --dry-run --shard "${key%:*}" "$backend")
      [[ "${actual%%$'\n'*}" == "${expected%%$'\n'*}" ]] || { echo "self-test FAILED: $backend shard down command" >&2; return 1; }
      eval "parsed=(${actual#*$'\n'})"
      [[ ${#parsed[@]} == 13 && "${parsed[7]}" == "${expected##* }" && "${parsed[10]}" == "$SHARD_SHELL" && "${parsed[11]}" == "${key%:*}" && "${parsed[12]}" == "${key#*:}" ]] \
        || { echo "self-test FAILED: $backend shard command ${key%:*}" >&2; return 1; }
      [[ $("$script" --shard "${key%:*}" --dry-run "$backend") == "$actual" ]] || { echo 'self-test FAILED: shard argument order' >&2; return 1; }
    done
  done
  [[ "$SHARD_SHELL" == *'--project=existing --shard="$0"'* && "$SHARD_SHELL" == *'--project=sharing-defaults --no-deps'* && "$SHARD_SHELL" == "$READY_SHELL"* ]] \
    || { echo 'self-test FAILED: shard script' >&2; return 1; }
  # Gate runs publish no host port of the database: parallel PostgreSQL projects would collide on 5432.
  grep -Fq 'ports: !reset []' e2e/compose-gate-override.yml || { echo 'self-test FAILED: postgres host port reset' >&2; return 1; }
  # Prebuilt dry-runs are the default text without --build; the default text itself must keep --build.
  for backend in pg turso; do
    for key in '' --smoke '--shard 2/4'; do
      # Intentional splitting: $key is zero or more option words.
      expected=$("$script" --dry-run $key "$backend")
      [[ "$expected" == *' run --rm --build '* ]] || { echo "self-test FAILED: default $backend $key must build" >&2; return 1; }
      actual=$("$script" --ci-env --prebuilt --dry-run $key "$backend")
      [[ "$actual" != *--build* && "$actual" == "${expected/ --build / }" ]] \
        || { echo "self-test FAILED: prebuilt $backend $key dry-run" >&2; return 1; }
      [[ $("$script" --prebuilt --dry-run --ci-env $key "$backend") == "$actual" ]] || { echo 'self-test FAILED: prebuilt argument order' >&2; return 1; }
    done
  done
  # The default environment has no overlay; --prebuilt adds it after the normal override and nowhere else.
  [[ "$GATE_IMAGES_COMPOSE_FILE" == "$GATE_COMPOSE_FILE:e2e/compose-gate-images.yml" ]] || { echo 'self-test FAILED: overlay order' >&2; return 1; }
  [[ $(configure_environment > /dev/null; printf %s "$COMPOSE_FILE") == "$GATE_COMPOSE_FILE" \
    && $(configure_environment false > /dev/null; printf %s "$COMPOSE_FILE") == "$GATE_COMPOSE_FILE" \
    && $(configure_environment true > /dev/null; printf %s "$COMPOSE_FILE") == "$GATE_IMAGES_COMPOSE_FILE" ]] \
    || { echo 'self-test FAILED: compose file selection' >&2; return 1; }
  # The overlay maps all eight kit services and both Playwright services, never builds or pulls.
  for key in app-e2e app-e2e-turso seed connector-fake rustfs-init rustfs-turso-init rustfs-recovery-init rustfs-turso-recovery-init playwright playwright-turso; do
    grep -Eq "^  $key: \*gate-(kit|browser)$" e2e/compose-gate-images.yml || { echo "self-test FAILED: overlay misses $key" >&2; return 1; }
  done
  [[ $(grep -c '^  build: !reset null$' e2e/compose-gate-images.yml) == 2 && $(grep -c '^  pull_policy: never$' e2e/compose-gate-images.yml) == 2 ]] \
    || { echo 'self-test FAILED: overlay build reset or pull policy' >&2; return 1; }
  local good_sha=0123456789abcdef0123456789abcdef01234567 other_sha=fedcba9876543210fedcba9876543210fedcba98
  # Each refusal exits 2 before Docker is touched; the first line is the positive control (valid tags get past it).
  mkdir -p "$directory/bin"
  printf '#!/usr/bin/env bash\nprintf "%%s\\n" "$*" >> "$STUB_LOG"\nexit 1\n' > "$directory/bin/docker"
  chmod +x "$directory/bin/docker"
  export STUB_LOG="$directory/refusal.log"
  : > "$STUB_LOG"
  status=0
  PATH="$directory/bin:$PATH" IDEAPOT_GATE_KIT_IMAGE=ideapot-gate-kit:$good_sha IDEAPOT_GATE_BROWSER_IMAGE=ideapot-gate-browser:$good_sha \
    "$script" --ci-env --prebuilt pg > /dev/null 2>&1 || status=$?
  [[ "$status" == 1 && $(cat "$STUB_LOG") == "image inspect ideapot-gate-kit:$good_sha" ]] \
    || { echo 'self-test FAILED: valid tags must reach the image check and stop on a missing image' >&2; return 1; }
  : > "$STUB_LOG"
  for key in \
    "--prebuilt pg|$good_sha|$good_sha" "--prebuilt --smoke turso|$good_sha|$good_sha" "--ci-env --prebuilt --prebuilt pg|$good_sha|$good_sha" \
    "--ci-env --prebuilt pg||" "--ci-env --prebuilt pg|$good_sha|" "--ci-env --prebuilt pg||$good_sha" \
    "--ci-env --prebuilt pg|${good_sha:1}|$good_sha" "--ci-env --prebuilt pg|$good_sha|${good_sha}0" \
    "--ci-env --prebuilt pg|${good_sha^^}|${good_sha^^}" "--ci-env --prebuilt pg|${good_sha/0/g}|${good_sha/0/g}" \
    "--ci-env --prebuilt pg|$good_sha|$other_sha" "--ci-env --prebuilt --smoke turso|$other_sha|$good_sha"; do
    IFS='|' read -r actual original value <<< "$key"
    status=0
    # Intentional splitting supplies the option words. An empty sha makes the whole tag variable empty (missing).
    PATH="$directory/bin:$PATH" IDEAPOT_GATE_KIT_IMAGE=${original:+ideapot-gate-kit:$original} IDEAPOT_GATE_BROWSER_IMAGE=${value:+ideapot-gate-browser:$value} \
      "$script" $actual > /dev/null 2>&1 || status=$?
    [[ "$status" == 2 ]] || { echo "self-test FAILED: '$key' must exit 2" >&2; return 1; }
  done
  # A kit tag on the browser variable (swapped names) is malformed too.
  status=0
  PATH="$directory/bin:$PATH" IDEAPOT_GATE_KIT_IMAGE=ideapot-gate-browser:$good_sha IDEAPOT_GATE_BROWSER_IMAGE=ideapot-gate-kit:$good_sha \
    "$script" --ci-env --prebuilt pg > /dev/null 2>&1 || status=$?
  [[ "$status" == 2 ]] || { echo 'self-test FAILED: swapped image names must exit 2' >&2; return 1; }
  [[ ! -s "$STUB_LOG" ]] || { echo 'self-test FAILED: a refused handoff reached Docker' >&2; return 1; }
  for actual in '--prepare-dxtools' '--prepare-dxtools d extra' '--prepare-dxtools d pg' '--prepare-dxtools d --dry-run' '--ci-env --prepare-dxtools d' '--prebuilt --dry-run pg' '--ci-env --prebuilt --dry-run --shard 1/2 --smoke pg'; do
    status=0
    "$script" $actual > /dev/null 2>&1 || status=$?
    [[ "$status" == 2 ]] || { echo "self-test FAILED: '$actual' must exit 2" >&2; return 1; }
  done
  status=0
  "$script" --prepare-dxtools '' > /dev/null 2>&1 || status=$?
  [[ "$status" == 2 ]] || { echo 'self-test FAILED: empty --prepare-dxtools directory must exit 2' >&2; return 1; }
  status=0
  mkdir "$directory/kept"
  "$script" --prepare-dxtools "$directory/kept" > /dev/null 2>&1 || status=$?
  [[ "$status" == 2 && -d "$directory/kept" ]] || { echo 'self-test FAILED: an existing --prepare-dxtools directory must exit 2 and stay' >&2; return 1; }
  status=0
  "$script" --shard '' pg > /dev/null 2>&1 || status=$?
  [[ "$status" == 2 ]] || { echo 'self-test FAILED: empty --shard value must exit 2' >&2; return 1; }
  for actual in unknown '--dry-run' 'pg extra' '--self-test pg' '--unknown pg' '--smoke' '--smoke --smoke pg' '--smoke pg turso' '--dry-run --smoke' \
    '--shard' '--shard pg' '--shard 1/2' '--shard 0/4 pg' '--shard 5/4 pg' '--shard 1/0 pg' '--shard x pg' '--shard 01/4 pg' '--shard 2/4 --smoke pg' '--smoke --shard 2/4 pg' '--shard 1/2 --shard 1/2 pg'; do
    status=0
    # Intentional splitting supplies the invalid argument lists, not an external command.
    "$script" $actual > /dev/null 2>&1 || status=$?
    [[ "$status" == 2 ]] || { echo 'self-test FAILED: invalid arguments must exit 2' >&2; return 1; }
  done
  cp .env.example "$directory/.env.example"
  printf 'preserve this existing .env\n' > "$directory/.env"
  original=$(cat "$directory/.env")
  prepare_ci_env "$directory"
  [[ $(cat "$directory/.env") == "$original" ]] || { echo 'self-test FAILED: existing .env changed' >&2; return 1; }
  rm "$directory/.env"
  prepare_ci_env "$directory"
  generated=$(cat "$directory/.env")
  [[ "$generated" != *replace-with-* && "$generated" == *COOKIE_SECURE=false* ]] || { echo 'self-test FAILED: generated environment' >&2; return 1; }
  for key in CURSOR_KEY POSTGRES_PASSWORD IDEAPOT_E2E_S3_SECRET_ACCESS_KEY TRACER_OWNER_PASSWORD \
    TRACER_OBSERVER_PASSWORD TRACER_CONSULTANT_PASSWORD TRACER_SCOPE_ADMIN_PASSWORD DEMO_JIMIN_PASSWORD DEMO_JUNHO_PASSWORD DEMO_MINSEO_PASSWORD; do
    value=$(while IFS='=' read -r name rest; do if [[ "$name" == "$key" ]]; then printf '%s' "$rest"; fi; done < "$directory/.env")
    [[ "$value" =~ ^[0-9a-f]{64}$ ]] || { echo "self-test FAILED: random value for $key" >&2; return 1; }
  done
  original=$generated
  prepare_ci_env "$directory"
  [[ $(cat "$directory/.env") == "$original" ]] || { echo 'self-test FAILED: generated .env was replaced' >&2; return 1; }
  # Check the committed build inputs without reading any /tmp or personal-home files.
  [[ "$GATE_COMPOSE_FILE" == docker-compose.yml:e2e/compose-gate-override.yml ]]
  [[ "$DXTOOLS_CONTEXT" == test-results/e2e-gate/dioxus-cli-0.7.10/tools ]]
  [[ -f e2e/Dockerfile.gate && -f e2e/compose-gate-override.yml ]]
  grep -Fq 'dockerfile: e2e/Dockerfile.gate' e2e/compose-gate-override.yml
  grep -Fq 'dxtools: ${IDEAPOT_DXTOOLS_CONTEXT:-test-results/e2e-gate/dioxus-cli-0.7.10/tools}' e2e/compose-gate-override.yml
  grep -Fq 'cargo install dioxus-cli --version 0.7.10 --locked' e2e/Dockerfile.gate
  grep -Fq 'COPY --from=dxtools . /root/.local/share/.dx/tools' e2e/Dockerfile.gate
  COMPOSE_FILE=wrong BUILDX_BAKE_ENTITLEMENTS_FS=1 IDEAPOT_DXTOOLS_CONTEXT=wrong LOG_DIR="$directory/logs"
  configure_environment
  [[ "$COMPOSE_FILE" == "$GATE_COMPOSE_FILE" && "$BUILDX_BAKE_ENTITLEMENTS_FS" == 0 ]]
  [[ "$IDEAPOT_DXTOOLS_CONTEXT" == "$DXTOOLS_CONTEXT" && "$LOG_DIR" == "$directory/logs" ]]
  bash -c '[[ "$COMPOSE_FILE" == docker-compose.yml:e2e/compose-gate-override.yml && "$BUILDX_BAKE_ENTITLEMENTS_FS" == 0 && "$IDEAPOT_DXTOOLS_CONTEXT" == test-results/e2e-gate/dioxus-cli-0.7.10/tools && -n "$LOG_DIR" ]]'
  mkdir -p "$LOG_DIR"
  run_logged planted-output printf 'gate fixture\n' > /dev/null
  [[ $(cat "$LOG_DIR/planted-output.log") == 'gate fixture' ]]
  grep -Fq $'planted-output\t0\t' "$LOG_DIR/summary.tsv"
  status=0
  run_logged planted-failure bash -c 'echo planted failure; exit 7' > /dev/null || status=$?
  [[ "$status" == 7 && $(cat "$LOG_DIR/planted-failure.log") == 'planted failure' ]]
  grep -Fq $'planted-failure\t7\t' "$LOG_DIR/summary.tsv"
  mkdir -p "$directory/bin"
  cat > "$directory/bin/docker" <<'STUB'
#!/usr/bin/env bash
printf '%s\t%s\n' "${COMPOSE_PROJECT_NAME-}" "${*//$'\n'/ }" >> "$STUB_LOG"
read -ra codes <<< "$STUB_STATUSES"
exit "${codes[$(( $(wc -l < "$STUB_LOG") - 1 ))]:-0}"
STUB
  chmod +x "$directory/bin/docker"
  export STUB_LOG="$directory/docker.log"
  actual=$(COMPOSE_PROJECT_NAME=inherited ci_project_name pg)
  original=$(COMPOSE_PROJECT_NAME=inherited ci_project_name pg)
  [[ "$actual" =~ ^ideapot-e2e-pg-[0-9]{14}-[0-9]+-[0-9a-f]{12}$ && "$actual" != "$original" ]] \
    || { echo 'self-test FAILED: CI project name' >&2; return 1; }
  for original in '0 0 0:true:0:3' '0 7 0 0:true:7:4' '0 0 9:true:9:3' '0 7 0 9:true:7:4' '5 0 0:true:5:3' '0 7 3 0:true:7:4' '0 0 0:false:0:2' '5 0 0:false:5:1'; do
    IFS=: read -r STUB_STATUSES expected value key <<< "$original"
    export STUB_STATUSES
    : > "$STUB_LOG"
    status=0
    COMPOSE_PROJECT_NAME=$actual PATH="$directory/bin:$PATH" compose_stages pg e2e playwright "$expected" > /dev/null || status=$?
    [[ "$status" == "$value" && $(wc -l < "$STUB_LOG") == "$key" ]] \
      || { echo "self-test FAILED: compose stages ($original)" >&2; return 1; }
    if [[ "$status" == 0 ]]; then
      grep -Fq $'pg-playwright\t' "$LOG_DIR/summary.tsv" || { echo 'self-test FAILED: full stage name' >&2; return 1; }
    fi
    [[ $(cut -f1 "$STUB_LOG" | sort -u) == "$actual" ]] || { echo 'self-test FAILED: compose project scope' >&2; return 1; }
    if [[ "$expected" == true ]]; then
      [[ $(tail -n 1 "$STUB_LOG") == "$actual"$'\t'compose\ --profile\ e2e\ down\ -v ]] \
        || { echo 'self-test FAILED: CI cleanup command' >&2; return 1; }
      grep -Fq $'pg-cleanup\t' "$LOG_DIR/summary.tsv" && [[ -f "$LOG_DIR/pg-cleanup.log" ]]
      read -ra codes <<< "$STUB_STATUSES"
      if [[ "${codes[0]:-0}" != 0 || "${codes[1]:-0}" != 0 ]]; then
        # Failure logs are captured before teardown and in gate-owned files.
        [[ $(tail -n 2 "$STUB_LOG" | head -n 1) == "$actual"$'\t'compose\ --profile\ e2e\ logs\ --no-color\ --tail\ 100 ]] \
          || { echo 'self-test FAILED: dependency logs before cleanup' >&2; return 1; }
        [[ -f "$LOG_DIR/pg-service-logs.log" ]] && grep -Fq $'pg-service-logs\t' "$LOG_DIR/summary.tsv"
      fi
    elif ! grep -Fq ' logs ' "$STUB_LOG" 2> /dev/null; then :
    else echo 'self-test FAILED: local run must not capture CI logs' >&2; return 1
    fi
  done
  # Smoke stage: same stub table, stage named <backend>-smoke, runs the shared shell script.
  for original in '0 0 0:true:0:3' '0 7 0 0:true:7:4' '0 0 0:false:0:2' '0 7 0:false:7:2'; do
    IFS=: read -r STUB_STATUSES expected value key <<< "$original"
    export STUB_STATUSES
    : > "$STUB_LOG"
    : > "$LOG_DIR/summary.tsv"
    status=0
    COMPOSE_PROJECT_NAME=$actual PATH="$directory/bin:$PATH" compose_stages turso turso-e2e playwright-turso "$expected" true > /dev/null || status=$?
    [[ "$status" == "$value" && $(wc -l < "$STUB_LOG") == "$key" ]] \
      || { echo "self-test FAILED: smoke stages ($original)" >&2; return 1; }
    grep -Fq $'turso-smoke\t' "$LOG_DIR/summary.tsv" && ! grep -Fq $'turso-playwright\t' "$LOG_DIR/summary.tsv" \
      || { echo 'self-test FAILED: smoke stage name' >&2; return 1; }
    sed -n 2p "$STUB_LOG" | grep -Fq -- 'run --rm --build playwright-turso /bin/sh -ec' \
      || { echo 'self-test FAILED: smoke command' >&2; return 1; }
  done
  # Shard stage: named with the shard, runs the shared shard script, last shard flagged.
  for original in '0 0 0:true:0:3:2/4:false' '0 7 0 0:true:7:4:4/4:true' '0 0 0:false:0:2:3/4:false' '0 7 0:false:7:2:1/2:false'; do
    IFS=: read -r STUB_STATUSES expected value key shard last <<< "$original"
    export STUB_STATUSES
    : > "$STUB_LOG"
    : > "$LOG_DIR/summary.tsv"
    status=0
    COMPOSE_PROJECT_NAME=$actual PATH="$directory/bin:$PATH" compose_stages pg e2e playwright "$expected" false "$shard" > /dev/null || status=$?
    [[ "$status" == "$value" && $(wc -l < "$STUB_LOG") == "$key" ]] \
      || { echo "self-test FAILED: shard stages ($original)" >&2; return 1; }
    grep -Fq "pg-shard-${shard%/*}of${shard#*/}"$'\t' "$LOG_DIR/summary.tsv" && ! grep -Fq $'pg-playwright\t' "$LOG_DIR/summary.tsv" \
      || { echo 'self-test FAILED: shard stage name' >&2; return 1; }
    sed -n 2p "$STUB_LOG" | grep -Fq -- 'run --rm --build playwright /bin/sh -ec' && sed -n 2p "$STUB_LOG" | grep -Fq -- " $shard $last" \
      || { echo 'self-test FAILED: shard command' >&2; return 1; }
  done
  # Hosted checkout mapping: longest component-boundary mount, explicit rejection otherwise.
  mounts=$'volume\t/workspace\t/var/lib/docker/volumes/work/_data\nbind\t/workspace/repo\t/srv/checkout\nvolume\t/work\t/var/lib/docker/volumes/other/_data\ntmpfs\t/tmpfs\t'
  [[ $(bind_root_from_mounts /workspace/repo/sub "$mounts") == /srv/checkout/sub ]] \
    || { echo 'self-test FAILED: longest mount selection' >&2; return 1; }
  [[ $(bind_root_from_mounts /workspace/other "$mounts") == /var/lib/docker/volumes/work/_data/other ]] \
    || { echo 'self-test FAILED: mount suffix' >&2; return 1; }
  [[ $(bind_root_from_mounts /workspace "$mounts") == /var/lib/docker/volumes/work/_data ]] \
    || { echo 'self-test FAILED: exact mount destination' >&2; return 1; }
  for original in /workspace-evil /elsewhere /tmpfs/x; do
    status=0
    bind_root_from_mounts "$original" "$mounts" > /dev/null 2>&1 || status=$?
    [[ "$status" == 1 ]] || { echo "self-test FAILED: mount rejection for $original" >&2; return 1; }
  done
  status=0
  bind_root_from_mounts /workspace $'volume\t/workspace\trelative/path' > /dev/null 2>&1 || status=$?
  [[ "$status" == 1 ]] || { echo 'self-test FAILED: non-absolute mount source' >&2; return 1; }
  status=0
  bind_root_from_mounts /workspace '' > /dev/null 2>&1 || status=$?
  [[ "$status" == 1 ]] || { echo 'self-test FAILED: missing mount metadata' >&2; return 1; }
  [[ $(GITEA_ACTIONS=true resolve_bind_root false) == "$(pwd -P)" && $(GITEA_ACTIONS=false resolve_bind_root true) == "$(pwd -P)" ]] \
    || { echo 'self-test FAILED: ordinary bind root' >&2; return 1; }
  status=0
  (unset HOSTNAME; GITEA_ACTIONS=true resolve_bind_root true) > /dev/null 2>&1 || status=$?
  [[ "$status" == 1 ]] || { echo 'self-test FAILED: hosted run without HOSTNAME' >&2; return 1; }
  echo 'self-test ok: compose commands, environment, pinned build inputs, missing-only CI secrets and CI cleanup'
)

main() {
  local ci_env=false dry_run=false smoke=false shard_given=false shard='' backend='' profile service prebuilt=false
  if [[ $# == 1 && "$1" == --self-test ]]; then self_test; return; fi
  # Standalone mode for the hosted producer: nothing else is accepted or run.
  if [[ "${1:-}" == --prepare-dxtools ]]; then
    [[ $# == 2 && -n "$2" ]] || { usage; return 2; }
    # prepare_dxtools replaces its target, which is only safe for the gate's own cache path.
    [[ ! -e "$2" && ! -L "$2" ]] || { echo "--prepare-dxtools: $2 already exists; name a new directory" >&2; return 2; }
    prepare_dxtools "$2"
    return
  fi
  while [[ $# -gt 0 ]]; do
    case "$1" in
      --ci-env) [[ "$ci_env" == false ]] || { usage; return 2; }; ci_env=true ;;
      --prebuilt) [[ "$prebuilt" == false ]] || { usage; return 2; }; prebuilt=true ;;
      --dry-run) [[ "$dry_run" == false ]] || { usage; return 2; }; dry_run=true ;;
      --smoke) [[ "$smoke" == false ]] || { usage; return 2; }; smoke=true ;;
      --shard) [[ "$shard_given" == false && $# -ge 2 ]] || { usage; return 2; }; shard_given=true; shard=$2; shift ;;
      pg|turso) [[ -z "$backend" ]] || { usage; return 2; }; backend=$1 ;;
      *) usage; return 2 ;;
    esac
    shift
  done
  [[ -n "$backend" ]] || { usage; return 2; }
  # Prebuilt images come from a hosted handoff; a local run must build its own.
  [[ "$prebuilt" == false || "$ci_env" == true ]] || { echo '--prebuilt needs --ci-env.' >&2; usage; return 2; }
  if [[ "$shard_given" == true ]]; then
    [[ "$smoke" == false ]] && valid_shard "$shard" || { usage; return 2; }
  fi
  select_backend "$backend"
  configure_environment "$prebuilt"
  if [[ "$dry_run" == true ]]; then print_commands "$smoke" "$shard" "$prebuilt"; return; fi
  if [[ "$prebuilt" == true ]]; then
    # Tag checks first: a bad handoff must not reach Docker, not even to look for the images.
    valid_prebuilt_tags
    export IDEAPOT_GATE_KIT_IMAGE IDEAPOT_GATE_BROWSER_IMAGE
    local image
    for image in "$IDEAPOT_GATE_KIT_IMAGE" "$IDEAPOT_GATE_BROWSER_IMAGE"; do
      docker image inspect "$image" > /dev/null 2>&1 || { echo "--prebuilt: image $image is not loaded; load the handoff first." >&2; return 1; }
    done
  fi
  IDEAPOT_E2E_BIND_ROOT=$(resolve_bind_root "$ci_env") || { echo 'Cannot determine the checkout path visible to the Docker daemon.' >&2; return 1; }
  export IDEAPOT_E2E_BIND_ROOT
  mkdir -p "$LOG_DIR"
  if [[ "$ci_env" == true ]]; then prepare_ci_env "$PWD"; fi
  if [[ "$ci_env" == true ]]; then
    COMPOSE_PROJECT_NAME=$(ci_project_name "$backend")
    export COMPOSE_PROJECT_NAME
  fi
  printf 'COMPOSE_FILE=%s\nBUILDX_BAKE_ENTITLEMENTS_FS=%s\nIDEAPOT_DXTOOLS_CONTEXT=%s\nLOG_DIR=%s\nIDEAPOT_E2E_BIND_ROOT=%s\n%s' \
    "$COMPOSE_FILE" "$BUILDX_BAKE_ENTITLEMENTS_FS" "$IDEAPOT_DXTOOLS_CONTEXT" "$LOG_DIR" "$IDEAPOT_E2E_BIND_ROOT" \
    "${COMPOSE_PROJECT_NAME:+COMPOSE_PROJECT_NAME=$COMPOSE_PROJECT_NAME$'\n'}" | tee "$LOG_DIR/environment.log"
  if [[ "$prebuilt" == true ]]; then
    printf 'IDEAPOT_GATE_KIT_IMAGE=%s\nIDEAPOT_GATE_BROWSER_IMAGE=%s\n' "$IDEAPOT_GATE_KIT_IMAGE" "$IDEAPOT_GATE_BROWSER_IMAGE" | tee -a "$LOG_DIR/environment.log"
  else
    run_logged prepare-dxtools prepare_dxtools
  fi
  compose_stages "$backend" "$profile" "$service" "$ci_env" "$smoke" "$shard" "$prebuilt"
}

main "$@"
