#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."

# Hosted CI builds the two browser-test images once (`build`), hands them on as one archive, and every browser job
# verifies the handoff before Compose may start (`load`). Layer reuse comes from a GHCR registry cache; a cache problem
# never fails the gate, a source or integrity problem always does.
readonly CACHE_KIT=ghcr.io/lunarpulse/ideapot-gate-cache:main-v1-kit
readonly CACHE_BROWSER=ghcr.io/lunarpulse/ideapot-gate-cache:main-v1-browser
readonly PLATFORM=linux/amd64
readonly DOCKERFILE=e2e/Dockerfile.gate
readonly ARCHIVE_NAME=images.tar.zst
readonly SHA_RE='^[0-9a-f]{40}$'
readonly DIGEST_RE='^[0-9a-f]{64}$'
readonly IMAGE_ID_RE='^sha256:[0-9a-f]{64}$'
# Only a self-test points this at a stub; CI always runs the real launcher.
readonly LAUNCHER=${GATE_LAUNCHER:-e2e/compose-e2e.sh}
# A failure that matches the first pattern is the code's or a pinned tool's fault and is never repeated. Otherwise a
# line that names the registry, cache, blob or manifest with a transport or integrity word marks a cache failure. Both
# that and an unclassified failure are settled by one cache-free solve.
readonly SOURCE_RE='error\[E[0-9]{4}\]|error: could not compile|failed to run custom build command|Pinned tool digest mismatch|test result: FAILED|error: failed to (parse|select a version|resolve patches)'
readonly CACHE_WORD_RE='error|failed|denied|unauthorized|toomanyrequests|not found|timeout|timed out|reset by peer|unexpected EOF|mismatch|corrupt|no such host|TLS handshake'
readonly CACHE_SUBJECT_RE='ghcr\.io|registry|cache|blob|manifest|layer'

usage() {
  echo 'usage: e2e/hosted-gate-images.sh build <out-dir> | load <dir> | login | --self-test' >&2
  return 2
}

die() {
  printf 'hosted-gate-images: %s\n' "$*" >&2
  exit 1
}

# Globals shared by the build functions below.
OUT=''
BUILDER=''
PUBLISH=false
CLEAN_RETRY=''
FINAL_ATTEMPT=0
ATTEMPT_LOG=''
DISK_BEFORE=''
declare -a STAGES=()

avail_mib() { df -Pm "$1" | awk 'NR == 2 { print $4 }'; }

record_stage() { STAGES+=("$1"$'\t'"$2"$'\t'"${3:--}"); }

remove_builder() {
  if [[ -n "$BUILDER" ]]; then docker buildx rm --force "$BUILDER" > /dev/null 2>&1 || true; fi
  BUILDER=''
}

create_builder() {
  # The name is unique per run and attempt so a shared Docker daemon never mixes builders.
  BUILDER=ideapot-gate-${GITHUB_RUN_ID:-local}-$$-$1
  docker buildx create --name "$BUILDER" --driver docker-container > /dev/null
  docker buildx inspect --bootstrap "$BUILDER" > /dev/null
}

# Prints source, cache or ambiguous for the failed attempt's log.
classify() {
  local lines
  if grep -Eq "$SOURCE_RE" "$1"; then
    echo source
    return
  fi
  # Not a pipe into `grep -q`: its early exit would fail the pipeline under pipefail.
  lines=$(grep -Ei "$CACHE_WORD_RE" "$1" || true)
  if grep -Eqi "$CACHE_SUBJECT_RE" <<< "$lines"; then
    echo cache
  else
    echo ambiguous
  fi
}

# step_state <log> <phrase>: none when BuildKit never ran the step, failed when it reported an error, else ok.
step_state() {
  awk -v phrase="$2" '
    index($0, phrase) && /^#[0-9]+ / { id = $1; seen = 1; next }
    seen && $1 == id && $2 == "ERROR:" { bad = 1 }
    END { print !seen ? "none" : bad ? "failed" : "ok" }' "$1"
}

# build_target <name> <target> <tag> <cache-ref> <cached> <log>
build_target() {
  local target=$2 tag=$3 ref=$4 cached=$5 log=$6
  local -a args=(buildx build --builder "$BUILDER" --platform "$PLATFORM" --progress plain -f "$DOCKERFILE"
    --target "$target" --build-context "dxtools=$OUT/dxtools" --load --tag "$tag")
  if [[ "$cached" == true ]]; then
    args+=(--cache-from "type=registry,ref=$ref")
    # With mode=max and --load on a container driver, one call produces both the image and the cache export.
    if [[ "$PUBLISH" == true ]]; then args+=(--cache-to "type=registry,ref=$ref,mode=max,ignore-error=true"); fi
  fi
  docker "${args[@]}" . 2>&1 | tee "$log"
}

# run_attempt <n> <cached>: a fresh builder, both targets. Returns 1 on the first failed target.
run_attempt() {
  local n=$1 cached=$2 name target tag ref start rc=0 status=0
  ATTEMPT_LOG=$OUT/attempt-$n.log
  : > "$ATTEMPT_LOG"
  FINAL_ATTEMPT=$n
  create_builder "$n" || { echo 'could not create the Buildx builder' | tee -a "$ATTEMPT_LOG" > /dev/null; status=1; }
  for name in kit browser; do
    [[ "$status" == 0 ]] || break
    if [[ "$name" == kit ]]; then target=test-kit-runtime; ref=$CACHE_KIT; else target=playwright; ref=$CACHE_BROWSER; fi
    tag=ideapot-gate-$name:$GITHUB_SHA
    start=$(date +%s)
    rc=0
    build_target "$name" "$target" "$tag" "$ref" "$cached" "$OUT/build-$name-$n.log" || rc=$?
    cat "$OUT/build-$name-$n.log" >> "$ATTEMPT_LOG"
    record_stage "build-$name (attempt $n)" "$(( $(date +%s) - start ))" \
      "$( [[ "$rc" == 0 ]] && docker image inspect --format '{{.Size}}' "$tag" || echo - )"
    if [[ "$rc" != 0 ]]; then status=1; fi
  done
  { printf '=== attempt %s (%s) ===\n' "$n" "$( [[ "$cached" == true ]] && echo cached || echo cache-free )"; cat "$ATTEMPT_LOG"; } >> "$OUT/build.log"
  return "$status"
}

report() {
  local row name secs bytes text kit browser
  text=$(
    printf '### Gate images build\n\n'
    printf 'checkout `%s`, run `%s`, publish `%s`\n\n' "${GITHUB_SHA:-?}" "${GITHUB_RUN_ID:-local}" "$PUBLISH"
    printf '| stage | seconds | bytes |\n|---|---:|---:|\n'
    for row in "${STAGES[@]}"; do IFS=$'\t' read -r name secs bytes <<< "$row"; printf '| %s | %s | %s |\n' "$name" "$secs" "$bytes"; done
    printf '\n| target | cache import | cache export | CACHED steps | cache-free retry |\n|---|---|---|---:|---|\n'
    for name in kit browser; do
      row=$OUT/build-$name-$FINAL_ATTEMPT.log
      if [[ -f "$row" ]]; then
        printf '| %s | %s | %s | %s | %s |\n' "$name" "$(step_state "$row" 'importing cache manifest from')" \
          "$( [[ "$PUBLISH" == true ]] && step_state "$row" 'exporting cache to registry' || echo off )" \
          "$(grep -Ec '^#[0-9]+ CACHED' "$row" || true)" "${CLEAN_RETRY:-no}"
      fi
    done
    printf '\navailable disk before: %s MiB, after: %s MiB\n' "$DISK_BEFORE" "$(avail_mib "$OUT")"
  )
  printf '%s\n' "$text"
  if [[ -n "${GITHUB_STEP_SUMMARY:-}" ]]; then printf '%s\n' "$text" >> "$GITHUB_STEP_SUMMARY"; fi
}

finish() {
  remove_builder
  if [[ ${#STAGES[@]} -gt 0 ]]; then report || true; fi
}

build() {
  [[ $# == 1 && -n "$1" ]] || { usage; return 2; }
  local sha=${GITHUB_SHA:-} head start name tag archive_sha bytes kit_id browser_id cls
  [[ "$sha" =~ $SHA_RE ]] || die "GITHUB_SHA must be 40 lowercase hex characters, got: ${sha:-<unset>}"
  case "${GATE_PUBLISH:-false}" in
    true | false) PUBLISH=${GATE_PUBLISH:-false} ;;
    *) die "GATE_PUBLISH must be true or false, got: ${GATE_PUBLISH}" ;;
  esac
  head=$(git rev-parse HEAD)
  [[ "$head" == "$sha" ]] || die "checkout HEAD is $head, expected $sha"
  mkdir -p "$1"
  OUT=$(cd "$1" && pwd -P)
  rm -rf "$OUT/dxtools" "$OUT/$ARCHIVE_NAME" "$OUT/manifest.json" "$OUT/build.log" "$OUT"/attempt-*.log "$OUT"/build-*.log
  : > "$OUT/build.log"
  DISK_BEFORE=$(avail_mib "$OUT")
  trap finish EXIT

  start=$(date +%s)
  # A bad tool digest is an input error: stop here, never retry it.
  "$LAUNCHER" --prepare-dxtools "$OUT/dxtools" || die 'preparing the pinned dxtools failed; not retried'
  record_stage prepare-dxtools "$(( $(date +%s) - start ))" "$(du -sb "$OUT/dxtools" | cut -f1)"

  if ! run_attempt 1 true; then
    cls=$(classify "$ATTEMPT_LOG")
    remove_builder
    if [[ "$cls" == source ]]; then die "the build failed on a source, test or tool error; not retried (see $OUT/build.log)"; fi
    CLEAN_RETRY=$cls
    echo "hosted-gate-images: cached build failed ($cls); repeating once on a fresh builder without any cache flags" >&2
    docker image rm --force "ideapot-gate-kit:$sha" "ideapot-gate-browser:$sha" > /dev/null 2>&1 || true
    run_attempt 2 false || die "the cache-free build failed too (first failure: $cls); the clean solve decides (see $OUT/build.log)"
  fi
  remove_builder

  start=$(date +%s)
  archive=$OUT/$ARCHIVE_NAME
  docker save "ideapot-gate-kit:$sha" "ideapot-gate-browser:$sha" | zstd -T0 -1 -q -f -o "$archive"
  bytes=$(stat -c %s "$archive")
  record_stage save-archive "$(( $(date +%s) - start ))" "$bytes"
  archive_sha=$(sha256sum "$archive")
  archive_sha=${archive_sha%% *}
  kit_id=$(docker image inspect --format '{{.Id}}' "ideapot-gate-kit:$sha")
  browser_id=$(docker image inspect --format '{{.Id}}' "ideapot-gate-browser:$sha")
  [[ "$kit_id" =~ $IMAGE_ID_RE && "$browser_id" =~ $IMAGE_ID_RE ]] || die "unexpected image IDs: $kit_id, $browser_id"
  jq -n -S --arg sha "$sha" --arg run "${GITHUB_RUN_ID:-local}" --arg archive_sha "$archive_sha" --argjson bytes "$bytes" \
    --arg kit_id "$kit_id" --arg kit_tag "ideapot-gate-kit:$sha" --arg browser_id "$browser_id" --arg browser_tag "ideapot-gate-browser:$sha" \
    '{checkout_sha: $sha, run_id: $run, archive_sha256: $archive_sha, archive_bytes: $bytes,
      kit_image_id: $kit_id, kit_tag: $kit_tag, browser_image_id: $browser_id, browser_tag: $browser_tag}' > "$OUT/manifest.json"
  printf 'manifest sha256 %s\n' "$(sha256sum "$OUT/manifest.json" | cut -d' ' -f1)"
}

# Called by the workflow only after it rechecked repository, event and ref. A failure is not fatal: the build then runs
# without any cache export.
login() {
  [[ -n "${GATE_REGISTRY_TOKEN:-}" ]] || { echo 'hosted-gate-images: no registry token' >&2; return 1; }
  if printf '%s' "$GATE_REGISTRY_TOKEN" | docker login ghcr.io --username "${GITHUB_ACTOR:-github-actions}" --password-stdin > /dev/null; then
    echo 'Logged in to ghcr.io.'
  else
    echo 'hosted-gate-images: registry login failed; the build will not export a cache' >&2
    return 1
  fi
}

# mismatch <what> <expected> <actual>
mismatch() { die "load: $1 differs: expected $2, actual $(printf '%q' "${3:0:120}")"; }

# field <manifest> <key> <regex>: prints the string field, rejects a missing or malformed one.
field() {
  local value
  value=$(jq -er --arg key "$2" '.[$key] | select(type == "string")' "$1") || die "load: manifest field $2 is missing or not a string"
  [[ "$value" =~ $3 ]] || die "load: manifest field $2 is malformed: $(printf '%q' "${value:0:120}")"
  printf '%s' "$value"
}

load() {
  [[ $# == 1 && -n "$1" ]] || { usage; return 2; }
  local dir=$1 manifest actual head run_id bytes kit_tag browser_tag kit_id browser_id archive_sha start
  local expected_digest=${GATE_MANIFEST_SHA256:-} sha=${GITHUB_SHA:-}
  manifest=$dir/manifest.json
  [[ "$expected_digest" =~ $DIGEST_RE ]] || die "GATE_MANIFEST_SHA256 must be 64 lowercase hex characters, got: ${expected_digest:-<unset>}"
  [[ "$sha" =~ $SHA_RE ]] || die "GITHUB_SHA must be 40 lowercase hex characters, got: ${sha:-<unset>}"
  [[ -f "$manifest" && -f "$dir/$ARCHIVE_NAME" ]] || die "load: $dir must hold manifest.json and $ARCHIVE_NAME"
  actual=$(sha256sum "$manifest")
  actual=${actual%% *}
  [[ "$actual" == "$expected_digest" ]] || mismatch 'manifest digest' "$expected_digest" "$actual"
  # The manifest is data: jq reads it, nothing evaluates it.
  jq -e 'type == "object" and (keys | sort) == ["archive_bytes","archive_sha256","browser_image_id","browser_tag","checkout_sha","kit_image_id","kit_tag","run_id"]' \
    "$manifest" > /dev/null || die 'load: manifest fields differ from the expected set'
  head=$(field "$manifest" checkout_sha "$SHA_RE")
  [[ "$head" == "$sha" ]] || mismatch 'checkout sha' "$sha" "$head"
  head=$(git rev-parse HEAD)
  [[ "$head" == "$sha" ]] || mismatch 'checkout HEAD' "$sha" "$head"
  run_id=$(field "$manifest" run_id '^[A-Za-z0-9_-]+$')
  if [[ -n "${GITHUB_RUN_ID:-}" && "$run_id" != "$GITHUB_RUN_ID" ]]; then mismatch 'run id' "$GITHUB_RUN_ID" "$run_id"; fi
  archive_sha=$(field "$manifest" archive_sha256 "$DIGEST_RE")
  kit_id=$(field "$manifest" kit_image_id "$IMAGE_ID_RE")
  browser_id=$(field "$manifest" browser_image_id "$IMAGE_ID_RE")
  kit_tag=$(field "$manifest" kit_tag '^ideapot-gate-kit:[0-9a-f]{40}$')
  browser_tag=$(field "$manifest" browser_tag '^ideapot-gate-browser:[0-9a-f]{40}$')
  [[ "$kit_tag" == "ideapot-gate-kit:$sha" ]] || mismatch 'kit tag' "ideapot-gate-kit:$sha" "$kit_tag"
  [[ "$browser_tag" == "ideapot-gate-browser:$sha" ]] || mismatch 'browser tag' "ideapot-gate-browser:$sha" "$browser_tag"
  bytes=$(jq -er '.archive_bytes | select(type == "number" and . > 0 and . == floor)' "$manifest") || die 'load: archive_bytes is not a positive integer'
  actual=$(stat -c %s "$dir/$ARCHIVE_NAME")
  [[ "$actual" == "$bytes" ]] || mismatch 'archive bytes' "$bytes" "$actual"
  actual=$(sha256sum "$dir/$ARCHIVE_NAME")
  actual=${actual%% *}
  [[ "$actual" == "$archive_sha" ]] || mismatch 'archive digest' "$archive_sha" "$actual"

  start=$(date +%s)
  zstd -dc "$dir/$ARCHIVE_NAME" | docker load > /dev/null
  actual=$(docker image inspect --format '{{.Id}}' "$kit_tag")
  [[ "$actual" == "$kit_id" ]] || mismatch "image ID of $kit_tag" "$kit_id" "$actual"
  actual=$(docker image inspect --format '{{.Id}}' "$browser_tag")
  [[ "$actual" == "$browser_id" ]] || mismatch "image ID of $browser_tag" "$browser_id" "$actual"
  printf 'Loaded and verified in %ss: checkout %s, %s %s, %s %s, archive %s bytes\n' \
    "$(( $(date +%s) - start ))" "$sha" "$kit_tag" "$kit_id" "$browser_tag" "$browser_id" "$bytes"
  if [[ -n "${GITHUB_ENV:-}" ]]; then
    printf 'IDEAPOT_GATE_KIT_IMAGE=%s\nIDEAPOT_GATE_BROWSER_IMAGE=%s\n' "$kit_tag" "$browser_tag" >> "$GITHUB_ENV"
  else
    printf 'export IDEAPOT_GATE_KIT_IMAGE=%s\nexport IDEAPOT_GATE_BROWSER_IMAGE=%s\n' "$kit_tag" "$browser_tag"
  fi
}

# Runs `build` and `load` as real child processes against stub docker, git, zstd and launcher programs.
self_test() (
  local directory stubs self fixed_sha=0123456789abcdef0123456789abcdef01234567 output status build_dir digest
  self=$(realpath "${BASH_SOURCE[0]}")
  directory=$(mktemp -d)
  trap 'rm -rf "$directory"' EXIT
  stubs=$directory/bin
  mkdir -p "$stubs" "$directory/state"
  cat > "$stubs/git" <<'STUB'
#!/usr/bin/env bash
[[ "$1 $2" == 'rev-parse HEAD' ]] && printf '%s\n' "$STUB_HEAD"
STUB
  cat > "$stubs/zstd" <<'STUB'
#!/usr/bin/env bash
# Pass-through: compression is not what is tested. `-o file` writes the file, decompression copies stdin.
out=''; file=''
while [[ $# -gt 0 ]]; do
  if [[ "$1" == -o ]]; then out=$2; shift; elif [[ "$1" != -* ]]; then file=$1; fi
  shift
done
if [[ -n "$out" ]]; then cat > "$out"; else cat "$file"; fi
STUB
  cat > "$stubs/launcher" <<'STUB'
#!/usr/bin/env bash
printf '%s\n' "$*" >> "$STUB_LOG"
if [[ -n "${STUB_TOOLS_FAIL:-}" ]]; then echo 'Pinned tool digest mismatch: wasm-bindgen.tar.gz' >&2; exit 1; fi
mkdir -p "$2" && echo tool > "$2/tool"
STUB
  cat > "$stubs/docker" <<'STUB'
#!/usr/bin/env bash
printf 'docker %s\n' "$*" >> "$STUB_LOG"
case "$1" in
  buildx)
    case "$2" in
      build)
        n=$(grep -c '^docker buildx build ' "$STUB_LOG")
        read -ra plan <<< "${STUB_BUILDS:-}"
        tag=''; prev=''
        for a in "$@"; do [[ "$prev" == --tag ]] && tag=$a; prev=$a; done
        case "${plan[$(( n - 1 ))]:-ok}" in
          ok) printf '#5 importing cache manifest from ghcr.io/x\n#5 DONE 0.1s\n#6 CACHED\n'; : > "$STUB_STATE/$tag" ;;
          cache) printf '#5 ERROR: failed to push ghcr.io/x: denied\nERROR: failed to solve: error writing layer blob\n'; exit 1 ;;
          compile) printf 'error[E0308]: mismatched types\nerror: could not compile `ideapot-server`\n'; exit 1 ;;
          *) printf 'ERROR: failed to solve: process did not complete successfully\n'; exit 1 ;;
        esac ;;
    esac ;;
  save) printf 'archive of %s\n' "${*:2}" ;;
  load) cat > /dev/null ;;
  login) cat > "$STUB_STATE/login-stdin"; [[ -z "${STUB_LOGIN_FAIL:-}" ]] ;;
  image)
    case "$2" in
      inspect)
        if [[ "$*" == *'{{.Size}}'* ]]; then echo 1048576
        else printf 'sha256:%s\n' "$(printf '%s%s' "${*: -1}" "${STUB_ID_SALT-}" | sha256sum | cut -c1-64)"; fi ;;
    esac ;;
esac
STUB
  chmod +x "$stubs"/*
  export STUB_LOG=$directory/docker.log STUB_STATE=$directory/state STUB_HEAD=$fixed_sha
  unset GITHUB_STEP_SUMMARY GITHUB_ENV GATE_MANIFEST_SHA256 GATE_PUBLISH STUB_BUILDS STUB_TOOLS_FAIL STUB_LOGIN_FAIL STUB_ID_SALT
  export GITHUB_SHA=$fixed_sha GITHUB_RUN_ID=4242 GATE_LAUNCHER=$stubs/launcher PATH="$stubs:$PATH"

  # run <description> <expected status> <command...>: output in $output, fresh stub log.
  run() {
    : > "$STUB_LOG"
    status=0
    output=$("${@:3}" 2>&1) || status=$?
    [[ "$status" == "$2" ]] || { printf '%s\n' "$output" >&2; echo "self-test FAILED: $1 (status $status, wanted $2)" >&2; return 1; }
  }
  has() { grep -Fq -- "$1" "$STUB_LOG"; }
  count() { grep -c -- "$1" "$STUB_LOG" || true; }
  need() { [[ "$output" == *"$1"* ]] || { printf '%s\n' "$output" >&2; echo "self-test FAILED: output lacks: $1" >&2; return 1; }; }

  # Happy build with publish false: one run, imports only, no export, builder removed, manifest filled in.
  build_dir=$directory/out-ok
  GITHUB_STEP_SUMMARY=$directory/summary.md run 'publish false build' 0 bash "$self" build "$build_dir"
  [[ $(count '^docker buildx build ') == 2 && $(count '--cache-to') == 0 && $(count '--cache-from') == 2 ]] \
    || { echo 'self-test FAILED: publish false must import but never export' >&2; return 1; }
  has "--cache-from type=registry,ref=$CACHE_KIT" && has "--cache-from type=registry,ref=$CACHE_BROWSER" \
    && has '--target test-kit-runtime' && has '--target playwright' && has "--tag ideapot-gate-kit:$fixed_sha" \
    && has "--tag ideapot-gate-browser:$fixed_sha" && has "--platform $PLATFORM" && has '--progress plain' && has '--load' \
    && has "--build-context dxtools=$build_dir/dxtools" || { echo 'self-test FAILED: build flags' >&2; return 1; }
  [[ $(count 'buildx create') == 1 && $(count 'buildx rm --force') == 1 ]] || { echo 'self-test FAILED: builder not removed' >&2; return 1; }
  has "--prepare-dxtools $build_dir/dxtools" || { echo 'self-test FAILED: tools not prepared once' >&2; return 1; }
  jq -e --arg sha "$fixed_sha" '.checkout_sha == $sha and .run_id == "4242" and .kit_tag == "ideapot-gate-kit:" + $sha
    and (.archive_sha256 | test("^[0-9a-f]{64}$")) and .archive_bytes > 0 and (.kit_image_id | startswith("sha256:"))' \
    "$build_dir/manifest.json" > /dev/null || { echo 'self-test FAILED: manifest content' >&2; return 1; }
  [[ -s "$build_dir/build.log" ]]
  grep -Fq '| kit | ok | off | 1 | no |' "$directory/summary.md" && grep -Fq 'available disk before' "$directory/summary.md" \
    || { echo 'self-test FAILED: step summary' >&2; return 1; }
  need 'manifest sha256'

  # Publish true: each target exports to its own ref, nothing else does.
  run 'publish true build' 0 env GATE_PUBLISH=true bash "$self" build "$directory/out-publish"
  has "--cache-to type=registry,ref=$CACHE_KIT,mode=max,ignore-error=true" && has "--cache-to type=registry,ref=$CACHE_BROWSER,mode=max,ignore-error=true" \
    && [[ $(count '--cache-to') == 2 ]] || { echo 'self-test FAILED: export refs' >&2; return 1; }

  # Login failure: the workflow then builds with publish false, which never exports. The token goes through stdin only.
  run 'login failure' 1 env GATE_REGISTRY_TOKEN=tok123 STUB_LOGIN_FAIL=1 bash "$self" login
  [[ $(< "$STUB_STATE/login-stdin") == tok123 ]] && ! has tok123 && has 'login ghcr.io --username' && has '--password-stdin' \
    || { echo 'self-test FAILED: login must pass the token on stdin only' >&2; return 1; }
  run 'login success' 0 env GATE_REGISTRY_TOKEN=tok123 bash "$self" login
  run 'build after failed login' 0 env GATE_PUBLISH=false bash "$self" build "$directory/out-fallback"
  [[ $(count '--cache-to') == 0 ]] || { echo 'self-test FAILED: export after failed login' >&2; return 1; }
  run 'invalid publish value' 1 env GATE_PUBLISH=maybe bash "$self" build "$directory/out-bad"
  [[ $(count '^docker buildx') == 0 ]] || { echo 'self-test FAILED: docker touched on a bad publish value' >&2; return 1; }

  # Cache failure then a clean success: one repeat on a fresh builder with no cache flags; both builders removed.
  run 'cache failure then clean success' 0 env GATE_PUBLISH=true STUB_BUILDS='cache ok ok' bash "$self" build "$directory/out-retry"
  [[ $(count '^docker buildx build ') == 3 && $(count 'buildx create') == 2 && $(count 'buildx rm --force') == 2 ]] \
    || { echo 'self-test FAILED: retry shape' >&2; return 1; }
  [[ $(grep '^docker buildx build ' "$STUB_LOG" | tail -n 2 | grep -c -e '--cache-from' -e '--cache-to' || true) == 0 ]] \
    || { echo 'self-test FAILED: the repeat must carry no cache flags' >&2; return 1; }
  need 'repeating once' && grep -Fq 'cache-free' "$directory/out-retry/build.log"
  # An unclassified failure is confirmed by the clean solve, which then decides.
  run 'ambiguous failure then clean success' 0 env STUB_BUILDS='other ok ok' bash "$self" build "$directory/out-amb"
  [[ $(count '^docker buildx build ') == 3 ]] || { echo 'self-test FAILED: ambiguous failure must repeat once' >&2; return 1; }
  run 'clean solve fails too' 1 env STUB_BUILDS='cache other' bash "$self" build "$directory/out-clean-fail"
  [[ $(count '^docker buildx build ') == 2 && $(count 'buildx rm --force') == 2 ]] || { echo 'self-test FAILED: clean failure must stop' >&2; return 1; }
  need 'the clean solve decides'
  # A compile error is the code's fault: one solve, no repeat.
  run 'compile error' 1 env STUB_BUILDS='compile' bash "$self" build "$directory/out-compile"
  [[ $(count '^docker buildx build ') == 1 && $(count 'buildx rm --force') == 1 ]] || { echo 'self-test FAILED: compile error was retried' >&2; return 1; }
  need 'not retried'
  # A tool digest error stops before any builder exists; a wrong checkout stops before the launcher.
  run 'tool digest error' 1 env STUB_TOOLS_FAIL=1 bash "$self" build "$directory/out-tools"
  [[ $(count 'buildx') == 0 ]] || { echo 'self-test FAILED: build started after a tool error' >&2; return 1; }
  run 'wrong checkout' 1 env STUB_HEAD=ffffffffffffffffffffffffffffffffffffffff bash "$self" build "$directory/out-head"
  [[ ! -s "$STUB_LOG" ]] || { echo 'self-test FAILED: wrong checkout reached the launcher' >&2; return 1; }
  need 'expected '"$fixed_sha"

  # Load: the good case, then every difference fails with expected and actual and before any container starts.
  digest=$(sha256sum "$build_dir/manifest.json" | cut -d' ' -f1)
  export GATE_MANIFEST_SHA256=$digest
  run 'good load' 0 env GITHUB_ENV="$directory/github-env" bash "$self" load "$build_dir"
  [[ $(< "$directory/github-env") == "IDEAPOT_GATE_KIT_IMAGE=ideapot-gate-kit:$fixed_sha"$'\n'"IDEAPOT_GATE_BROWSER_IMAGE=ideapot-gate-browser:$fixed_sha" ]] \
    || { echo 'self-test FAILED: exported tags' >&2; return 1; }
  run 'printed tags' 0 bash "$self" load "$build_dir"
  need 'export IDEAPOT_GATE_KIT_IMAGE=ideapot-gate-kit:'
  run 'wrong manifest digest' 1 env GATE_MANIFEST_SHA256=$(printf '%064d' 7) bash "$self" load "$build_dir"
  need "expected $(printf '%064d' 7), actual $digest"
  [[ $(count 'docker load') == 0 ]] || { echo 'self-test FAILED: loaded after a wrong manifest digest' >&2; return 1; }
  run 'wrong checkout sha' 1 env GITHUB_SHA=ffffffffffffffffffffffffffffffffffffffff bash "$self" load "$build_dir"
  need 'checkout sha differs'
  [[ $(count 'docker load') == 0 ]] || { echo 'self-test FAILED: loaded for another sha' >&2; return 1; }
  mkdir -p "$directory/altered"
  cp "$build_dir/manifest.json" "$build_dir/$ARCHIVE_NAME" "$directory/altered/"
  printf x >> "$directory/altered/$ARCHIVE_NAME"
  run 'altered archive' 1 bash "$self" load "$directory/altered"
  need 'archive bytes differs'
  [[ $(count 'docker load') == 0 ]] || { echo 'self-test FAILED: loaded an altered archive' >&2; return 1; }
  # Same size, different bytes: the digest catches it.
  printf 'archive of %s\n' "$(printf 'z%.0s' $(seq 1 $(( $(stat -c %s "$build_dir/$ARCHIVE_NAME") - 12 ))))" > "$directory/altered/$ARCHIVE_NAME"
  run 'same-size altered archive' 1 bash "$self" load "$directory/altered"
  need 'archive digest differs'
  run 'wrong image ID' 1 env STUB_ID_SALT=changed bash "$self" load "$build_dir"
  need 'image ID of ideapot-gate-kit:'
  [[ $(count 'docker load') == 1 ]] || { echo 'self-test FAILED: image IDs are checked after the load' >&2; return 1; }
  # A manifest that is itself consistent but malformed or for another tag still fails; it is never sourced.
  mkdir -p "$directory/bad-tag"
  cp "$build_dir/$ARCHIVE_NAME" "$directory/bad-tag/"
  jq '.kit_tag = "ideapot-gate-kit:latest"' "$build_dir/manifest.json" > "$directory/bad-tag/manifest.json"
  run 'malformed tag' 1 env GATE_MANIFEST_SHA256="$(sha256sum "$directory/bad-tag/manifest.json" | cut -d' ' -f1)" bash "$self" load "$directory/bad-tag"
  need 'kit_tag is malformed'
  jq '.extra = "$(touch /tmp/never)"' "$build_dir/manifest.json" > "$directory/bad-tag/manifest.json"
  run 'extra field' 1 env GATE_MANIFEST_SHA256="$(sha256sum "$directory/bad-tag/manifest.json" | cut -d' ' -f1)" bash "$self" load "$directory/bad-tag"
  need 'fields differ'
  [[ ! -e /tmp/never ]] || { echo 'self-test FAILED: manifest content was evaluated' >&2; return 1; }
  echo 'self-test ok: build flags, publish gating, retry rule, login fallback, manifest and load checks'
)

main() {
  case "${1:-}" in
    --self-test) [[ $# == 1 ]] || { usage; return 2; }; self_test ;;
    build) shift; build "$@" ;;
    load) shift; load "$@" ;;
    login) [[ $# == 1 ]] || { usage; return 2; }; login ;;
    *) usage ;;
  esac
}

main "$@"
