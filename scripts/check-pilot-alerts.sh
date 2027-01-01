#!/usr/bin/env bash
# Checks and unit-tests the pilot alert rules (config/pilot/alerts.rules.yml, alerts.tests.yml) with the pinned promtool.
#
# usage: scripts/check-pilot-alerts.sh [--pull]
#        scripts/check-pilot-alerts.sh --self-test
#   The pinned image must already exist locally (the run uses `--pull never`); --pull allows one explicit first pull.
set -euo pipefail

PROMETHEUS_IMAGE=prom/prometheus:v3.17.0@sha256:a6f2ddb4d32d78318cb4b13444db5bc15121785be19b74599ae1067a9a20761c

# promtool_args <rules-dir> <pull-policy>: the `docker run` argument list up to and including the entrypoint.
promtool_args() {
  printf '%s\n' run --rm --pull "$2" -v "$1:/rules:ro" --entrypoint /bin/promtool "$PROMETHEUS_IMAGE"
}

self_test() {
  local args
  args=$(promtool_args /x/config/pilot never | tr '\n' ' ')
  [[ $args == "run --rm --pull never -v /x/config/pilot:/rules:ro --entrypoint /bin/promtool $PROMETHEUS_IMAGE " ]] \
    || { echo "self-test: unexpected promtool command: $args" >&2; return 1; }
  [[ $PROMETHEUS_IMAGE == *@sha256:* ]] || { echo "self-test: the image must be digest-pinned" >&2; return 1; }
  local dir
  dir=$(cd "$(dirname "${BASH_SOURCE[0]}")/../config/pilot" && pwd -P)
  [[ -f $dir/alerts.rules.yml && -f $dir/alerts.tests.yml ]] || { echo "self-test: rule files missing in $dir" >&2; return 1; }
  local name
  for name in IdeaPotHttp5xxRatioHigh IdeaPotInstanceNotScraped IdeaPotTargetMissing IdeaPotProxyNoHealthyUpstream IdeaPotProxyHealthUnknown; do
    grep -q "alert: $name\$" "$dir/alerts.rules.yml" || { echo "self-test: the alert $name is missing" >&2; return 1; }
  done
  echo "check-pilot-alerts self-test ok"
}

policy=never
case ${1:-} in
  --self-test) self_test; exit ;;
  --pull) policy=missing ;;
  '') ;;
  *) echo "usage: $0 [--pull | --self-test]" >&2; exit 2 ;;
esac

command -v docker > /dev/null || { echo "docker is required" >&2; exit 2; }
rules=$(cd "$(dirname "${BASH_SOURCE[0]}")/../config/pilot" && pwd -P)
mapfile -t base < <(promtool_args "$rules" "$policy")
docker "${base[@]}" check rules /rules/alerts.rules.yml
docker "${base[@]}" test rules /rules/alerts.tests.yml
echo "pilot alert rules ok"
