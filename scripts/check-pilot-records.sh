#!/usr/bin/env bash
# Checker for the operator's pilot record sheet (docs/pilot-records.md, ticket 13.17). Offline; reads one file.
#
# usage: scripts/check-pilot-records.sh [--file <path>] [--template] [--self-test]
#
#   (default)    exit 0 only when every required field is filled and valid; otherwise exit 1 with one line per problem:
#                <file>:<line>: <step>.<field>: <reason>
#   --template   exit 0 when the sheet holds every step and every field exactly once, all unfilled (`<operator>`): the
#                committed file is a complete, unfilled template. Run by `cargo xtask verify`.
#   --self-test  build fixtures in a temp dir (a valid sheet and one mutation per rule) and assert the verdicts.
#
# The step and field names live ONLY in SPEC below; the template check and the default check both read it.
set -u

# One entry per step: "<step>|<field>:<type> <field>:<type> ...". Types:
#   text        any non-blank text (long base64/hex runs of 32+ characters are refused as secret-looking)
#   ident       a name, host or path (bucket, backup set, label): long runs are allowed unless a token of 40+ base64/hex
#               characters has no `.`, `-` or `_` and is not a path
#   date        ISO YYYY-MM-DD, a real day, not in the future
#   head        <seq>:<64 lowercase hex>        count    non-negative integer
#   yesno       yes or no                       yes      exactly yes
#   ok          exactly ok                      n12/n5   exactly 12 / exactly 5 (the approved retention)
#   yesnona     yes, no or not-applicable
#   pgrefused   exactly `verify-old-password exit 0` (the script exits 0 when the refusal is CONFIRMED)
#   http403     HTTP status 401 or 403 (an S3 service refusing a signed request with the old key)
#   http401     HTTP status 401 (the provider refusing the old key)
#   runby       exactly `agent` or `operator` (who ran the steps; the refusal never echoes the value)
#   decision    `not rotated in the pilot` or `migration plan: <reference>`
SPEC=(
  "record|run-by:runby user-signed:date"
  "backup-destination|destination:ident outside-checkout-and-rustfs:yes schedule:text keep-scheduled:n12 keep-pre-promotion:n5 date-installed:date"
  "backup-dry-run|backup-date:date backup-name:ident backup-outcome:ok verify-date:date verify-outcome:ok prune-date:date prune-outcome:ok"
  "secrets-backup|covered:text includes-cursor-key:yes includes-recovery-key:yes location:ident readers:text date:date tool:text"
  "recovery-record|init-date:date bucket-name:ident key-scope:text head-location:ident retention-date:date retention-decision:text"
  "restore|backup-name:ident date:date backup-head:head replay-head:head applied-count:count events-before:count events-after:count objects-before:count objects-after:count sessions-revoked:count restore-complete:yes record-store-is-pilots:yesno attachment-check:yes attachment-label:ident"
  "canary|topic-label:ident opened-by-a:text opened-by-b:text member-denied:yes share-denied:yes date:date"
  "rotation-postgres-password|date:date procedure:text old-value-rejection:pgrefused"
  "rotation-s3-key|date:date procedure:text old-value-rejection:http403"
  "rotation-recovery-key|date:date procedure:text old-value-rejection:http403"
  "rotation-openai-key|date:date procedure:text old-value-rejection:http401"
  "rotation-tls|date:date procedure:text new-fingerprint-observed:yes old-certificate-removed-from-trust-or-revoked:yesnona"
  "session-revocation|account-handle:text date:date"
  "cursor-key-decision|decision:decision date:date decided-by:text"
)
# Headings that are fixed text, not steps: the title (level 1) and these `##` sections.
TITLE="Pilot records"
PROSE_SECTIONS=("Who runs it" "Rules" "Canary procedure")
PLACEHOLDER='<operator>'
HEAD_RE='^[0-9]+:[0-9a-f]{64}$'

problems=()
add() { problems+=("$1:$2: $3: $4"); }

trim() { local v=$1; v=${v#"${v%%[![:space:]]*}"}; v=${v%"${v##*[![:space:]]}"}; printf '%s' "$v"; }

# normalize <raw value>: strip CR, trim, strip one pair of surrounding backticks or quotes, trim again. Used for every
# value before validation AND scanning.
normalize() {
  local v=${1//$'\r'/} q
  v=$(trim "$v")
  if ((${#v} >= 2)); then
    q=${v:0:1}
    if [[ ($q == '`' || $q == '"' || $q == "'") && ${v: -1} == "$q" ]]; then v=${v:1:${#v}-2}; v=$(trim "$v"); fi
  fi
  printf '%s' "$v"
}

is_date() { # YYYY-MM-DD naming a real day
  local y m d max
  [[ $1 =~ ^([0-9]{4})-([0-9]{2})-([0-9]{2})$ ]] || return 1
  y=$((10#${BASH_REMATCH[1]})) m=$((10#${BASH_REMATCH[2]})) d=$((10#${BASH_REMATCH[3]}))
  ((m >= 1 && m <= 12 && d >= 1)) || return 1
  case $m in
    2) if ((y % 4 == 0 && (y % 100 != 0 || y % 400 == 0))); then max=29; else max=28; fi ;;
    4 | 6 | 9 | 11) max=30 ;;
    *) max=31 ;;
  esac
  ((d <= max))
}

# is_placeholder <normalized value>: `<operator>` in any spelling, any `<...>` value, or text containing `<operator`.
is_placeholder() {
  local lc=${1,,} re='^[<][^>]*[>]$'
  [[ $lc =~ $re || $lc == *"<operator"* ]]
}

# validate <type> <value>: prints a reason and returns 1 when invalid.
validate() {
  local type=$1 v=$2 today
  case $type in
    text | ident) [[ -n $v ]] || { echo "empty"; return 1; } ;;
    date)
      is_date "$v" || { echo "not a valid ISO date (YYYY-MM-DD)"; return 1; }
      today=$(date +%F)
      if [[ $v > $today ]]; then echo "date is in the future"; return 1; fi
      ;;
    head) [[ $v =~ $HEAD_RE ]] || { echo "not a head (<sequence>:<64 lowercase hex>)"; return 1; } ;;
    count) [[ $v =~ ^[0-9]+$ ]] || { echo "not a non-negative integer"; return 1; } ;;
    yesno) [[ $v == yes || $v == no ]] || { echo "must be yes or no"; return 1; } ;;
    yesnona) [[ $v == yes || $v == no || $v == not-applicable ]] || { echo "must be yes, no or not-applicable"; return 1; } ;;
    yes) [[ $v == yes ]] || { echo "must be yes"; return 1; } ;;
    ok) [[ $v == ok ]] || { echo "must be ok"; return 1; } ;;
    n12) [[ $v == 12 ]] || { echo "must be 12 (the approved scheduled retention)"; return 1; } ;;
    n5) [[ $v == 5 ]] || { echo "must be 5 (the approved pre-promotion retention)"; return 1; } ;;
    pgrefused) [[ $v == "verify-old-password exit 0" ]] || { echo "must be exactly 'verify-old-password exit 0' (the refusal of the old password confirmed)"; return 1; } ;;
    http403) [[ $v == 401 || $v == 403 ]] || { echo "must be the HTTP status 401 or 403 the service answered to the old key"; return 1; } ;;
    http401) [[ $v == 401 ]] || { echo "must be the HTTP status 401 the provider answered to the old key"; return 1; } ;;
    runby) [[ $v == agent || $v == operator ]] || { echo "must be agent or operator"; return 1; } ;;
    decision)
      [[ $v == "not rotated in the pilot" || $v =~ ^migration\ plan:\ .+ ]] \
        || { echo "must be 'not rotated in the pilot' or 'migration plan: <reference>'"; return 1; }
      ;;
    *) echo "internal: unknown type $type"; return 1 ;;
  esac
}

# scan_value <file> <line> <label> <type> <normalized value>: one problem per secret-looking value.
scan_value() {
  local file=$1 n=$2 label=$3 type=$4 v=$5 rest m tok
  local -a toks
  [[ $type == head ]] && return 0
  if [[ $v =~ sk-[A-Za-z0-9] ]]; then add "$file" "$n" "$label" "secret: looks like an API key (sk- prefix)"; fi
  if [[ $v == *"-----BEGIN"* ]]; then add "$file" "$n" "$label" "secret: contains a PEM block marker"; fi
  if [[ ${v,,} =~ (password|secret)=[^[:space:]] ]]; then add "$file" "$n" "$label" "secret: contains an assignment of ${BASH_REMATCH[1]} with a value"; fi
  if [[ $type == ident ]]; then
    read -ra toks <<< "$v"
    for tok in "${toks[@]}"; do
      [[ $tok == */* && $tok == /* || $tok == "~"* || $tok =~ [._-] ]] && continue
      if [[ $tok =~ [A-Za-z0-9+/=]{40,} ]]; then add "$file" "$n" "$label" "secret: contains a 40 or more character base64 or hex run"; break; fi
    done
  else
    rest=$v
    while [[ $rest =~ ([A-Za-z0-9+/=]{32,}) ]]; do
      m=${BASH_REMATCH[1]}
      rest=${rest#*"$m"}
      if [[ $m != */* ]] || { [[ $m =~ [A-Z] && $m =~ [a-z] && $m =~ [0-9] ]]; }; then
        add "$file" "$n" "$label" "secret: contains a 32 or more character base64 or hex run"
        break
      fi
    done
  fi
}

# scan_prose <file>: PEM blocks and sk- tokens in prose. Skipped: field lines (their values are scanned as values), fenced
# blocks opened with ```text example, and the Rules section (which may quote the patterns).
scan_prose() {
  local file=$1 n=0 line fence=0 example=0 section='' kind=''
  while IFS= read -r line || [[ -n $line ]]; do
    n=$((n + 1))
    line=${line//$'\r'/}
    if [[ $line == '```'* ]]; then
      if ((fence)); then fence=0 example=0; else fence=1; [[ $line =~ ^\`\`\`text\ example[[:space:]]*$ ]] && example=1; fi
      continue
    fi
    if ((!fence)) && [[ $line =~ ^#{1,6}\ +(.+)$ ]]; then
      section=$(trim "${BASH_REMATCH[1]}")
      kind=prose
      local p; for p in "${SPEC[@]}"; do [[ ${p%%|*} == "$section" ]] && kind=step; done
      continue
    fi
    ((example)) && continue
    [[ $section == Rules ]] && continue
    if [[ $kind == step ]] && ((!fence)) && [[ $line =~ ^-\ [a-z][a-z0-9-]*: ]]; then continue; fi
    if [[ $line =~ sk-[A-Za-z0-9] ]]; then add "$file" "$n" "secret" "looks like an API key (sk- prefix) in text"; fi
    if [[ $line == *"-----BEGIN"* ]]; then add "$file" "$n" "secret" "contains a PEM block marker in text"; fi
  done < "$file"
}

# Parsed sheet, filled by parse_sheet: one record per field line (value normalized).
rec_step=() rec_field=() rec_value=() rec_line=()
declare -A step_line ftype

parse_sheet() { # parse_sheet <file>: also reports headings that are not allowed
  local file=$1 n=0 line cur='' kind='' level s ok p fence=0 v
  rec_step=() rec_field=() rec_value=() rec_line=()
  step_line=()
  while IFS= read -r line || [[ -n $line ]]; do
    n=$((n + 1))
    line=${line//$'\r'/}
    if [[ $line == '```'* ]]; then fence=$((1 - fence)); continue; fi
    ((fence)) && continue
    if [[ $line =~ ^(#{1,6})\ +(.+)$ ]]; then
      level=${#BASH_REMATCH[1]}
      s=$(trim "${BASH_REMATCH[2]}")
      ok=''
      if ((level == 1)) && [[ $s == "$TITLE" ]]; then ok=prose; fi
      if ((level == 2)); then
        for p in "${PROSE_SECTIONS[@]}"; do [[ $s == "$p" ]] && ok=prose; done
        for p in "${SPEC[@]}"; do [[ ${p%%|*} == "$s" ]] && ok=step; done
      fi
      if [[ $kind == step && $level -ge 3 ]]; then
        add "$file" "$n" "$cur" "subsection heading inside a step"
        cur='' kind=prose
      elif [[ -z $ok ]]; then
        add "$file" "$n" "$s" "unknown section (not the title, Who runs it, Rules, Canary procedure or a step of the sheet)"
        cur='' kind=prose
      elif [[ $ok == step ]]; then
        if [[ -n ${step_line[$s]:-} ]]; then add "$file" "$n" "$s" "step appears twice (first at line ${step_line[$s]})"; fi
        [[ -n ${step_line[$s]:-} ]] || step_line[$s]=$n
        cur=$s kind=step
      else
        cur='' kind=prose
      fi
      continue
    fi
    [[ $kind == step ]] || continue
    if [[ $line =~ ^-\ ([a-z][a-z0-9-]*):[[:space:]]*(.*)$ ]]; then
      v=$(normalize "${BASH_REMATCH[2]}")
      rec_step+=("$cur") rec_field+=("${BASH_REMATCH[1]}") rec_value+=("$v") rec_line+=("$n")
    elif [[ $line == -* ]]; then
      add "$file" "$n" "$cur" "malformed field line (expected '- <field-name>: <value>')"
    fi
  done < "$file"
}

# check_fields <file> <mode>: every spec step and field must be present once; mode template|fill decides the value rule.
check_fields() {
  local file=$1 mode=$2 entry step fields spec name type i count first_line val vline reason
  for entry in "${SPEC[@]}"; do
    step=${entry%%|*} fields=${entry#*|}
    if [[ -z ${step_line[$step]:-} ]]; then add "$file" 1 "$step" "step missing"; continue; fi
    for spec in $fields; do
      name=${spec%%:*} type=${spec#*:}
      ftype["$step.$name"]=$type
      count=0 first_line=${step_line[$step]} val='' vline=''
      for i in "${!rec_step[@]}"; do
        if [[ ${rec_step[$i]} == "$step" && ${rec_field[$i]} == "$name" ]]; then
          count=$((count + 1))
          if ((count == 1)); then val=${rec_value[$i]} vline=${rec_line[$i]}; else add "$file" "${rec_line[$i]}" "$step.$name" "field appears twice"; fi
        fi
      done
      if ((count == 0)); then add "$file" "$first_line" "$step.$name" "field missing"; continue; fi
      if [[ $mode == template ]]; then
        [[ $val == "$PLACEHOLDER" ]] || add "$file" "$vline" "$step.$name" "template field must be $PLACEHOLDER"
      elif is_placeholder "$val"; then
        if [[ $step == record ]]; then add "$file" "$vline" "$step.$name" "unfilled (placeholder)"
        else add "$file" "$vline" "$step.$name" "unfilled (placeholder $val)"; fi
      elif ! reason=$(validate "$type" "$val"); then
        add "$file" "$vline" "$step.$name" "$reason"
      fi
    done
    # Fields that are not part of the step.
    for i in "${!rec_step[@]}"; do
      [[ ${rec_step[$i]} == "$step" ]] || continue
      [[ " ${fields} " == *" ${rec_field[$i]}:"* ]] || add "$file" "${rec_line[$i]}" "$step.${rec_field[$i]}" "unknown field"
    done
  done
}

# fv <step> <field>: the (normalized) value of a field, first occurrence.
fv() {
  local i
  for i in "${!rec_step[@]}"; do
    [[ ${rec_step[$i]} == "$1" && ${rec_field[$i]} == "$2" ]] && { printf '%s' "${rec_value[$i]}"; return 0; }
  done
  return 1
}
fline() {
  local i
  for i in "${!rec_step[@]}"; do
    [[ ${rec_step[$i]} == "$1" && ${rec_field[$i]} == "$2" ]] && { printf '%s' "${rec_line[$i]}"; return 0; }
  done
  printf 1
}

check_file() { # check_file <file> <mode>: fills `problems`
  local file=$1 mode=$2 b r i
  problems=()
  [[ -r $file ]] || { problems+=("$file:0: file: not readable"); return; }
  parse_sheet "$file"
  check_fields "$file" "$mode"
  # The same normalized values, scanned in both modes.
  for i in "${!rec_step[@]}"; do
    scan_value "$file" "${rec_line[$i]}" "${rec_step[$i]}.${rec_field[$i]}" "${ftype["${rec_step[$i]}.${rec_field[$i]}"]:-text}" "${rec_value[$i]}"
  done
  scan_prose "$file"
  if [[ $mode == fill ]]; then
    b=$(fv restore backup-head) r=$(fv restore replay-head)
    if [[ $b =~ $HEAD_RE && $r =~ $HEAD_RE ]]; then
      # The sheet checks the cutoff only: the replay head is not behind the backup head, and at the same sequence it is the
      # same digest. That the replay head descends from the backup head (the chain) is proven by the restore gate, not here.
      if ((10#${r%%:*} < 10#${b%%:*})); then
        add "$file" "$(fline restore replay-head)" "restore.replay-head" "replay head sequence ${r%%:*} is older than the backup head sequence ${b%%:*}"
      elif ((10#${r%%:*} == 10#${b%%:*})) && [[ ${r#*:} != "${b#*:}" ]]; then
        add "$file" "$(fline restore replay-head)" "restore.replay-head" "same sequence as the backup head but a different digest (a fork)"
      fi
    fi
  fi
}

report() { # report -> exit status
  local p
  ((${#problems[@]} == 0)) && return 0
  for p in "${problems[@]}"; do printf '%s\n' "$p"; done
  return 1
}

# ---------------------------------------------------------------------------------------------------------------------
# self-test
sample() { # sample <type> -> a valid value
  case $1 in
    text) echo "sample text" ;;
    ident) echo "sample-ident" ;;
    date) echo "2026-01-15" ;;
    head) echo "7:$(printf 'a%.0s' {1..64})" ;;
    count) echo 3 ;;
    yesno | yes) echo yes ;;
    yesnona) echo not-applicable ;;
    ok) echo ok ;;
    n12) echo 12 ;;
    n5) echo 5 ;;
    pgrefused) echo "verify-old-password exit 0" ;;
    http403) echo 403 ;;
    http401) echo 401 ;;
    runby) echo agent ;;
    decision) echo "not rotated in the pilot" ;;
  esac
}

# gen_sheet <out> <fill|template> [skip-step] [skip-field "<step>.<field>"]. OVR overrides a value ("<step>.<field>" ->
# value), RULES_EXTRA adds lines to the Rules section, EXTRA_LINES goes at the very end.
gen_sheet() {
  local out=$1 mode=$2 skip_step=${3:-} skip_field=${4:-} entry step spec name type val extra
  {
    echo "# Pilot records"; echo
    echo "## Rules"; echo
    echo "- Fixed text only here."
    for extra in "${RULES_EXTRA[@]}"; do echo "$extra"; done
    echo
    echo "## Canary procedure"; echo
    echo "1. A numbered step."; echo
    for entry in "${SPEC[@]}"; do
      step=${entry%%|*}
      [[ $step == "$skip_step" ]] && continue
      echo "## $step"; echo
      echo "_Hint text._"; echo
      for spec in ${entry#*|}; do
        name=${spec%%:*} type=${spec#*:}
        [[ "$step.$name" == "$skip_field" ]] && continue
        if [[ $mode == template ]]; then val=$PLACEHOLDER; else val=$(sample "$type"); fi
        if [[ -n ${OVR["$step.$name"]+x} ]]; then val=${OVR["$step.$name"]}; fi
        echo "- $name: $val"
      done
      echo
    done
    for extra in "${EXTRA_LINES[@]}"; do echo "$extra"; done
  } > "$out"
}
declare -A OVR
EXTRA_LINES=() RULES_EXTRA=()

self_test() {
  local dir fails=0 total=0 out rc
  dir=$(mktemp -d) || exit 2
  trap 'rm -rf "$dir"' EXIT
  local me=${BASH_SOURCE[0]}
  local h64a h64b h64c
  h64a=$(printf 'a%.0s' {1..64}) h64b=$(printf 'b%.0s' {1..64}) h64c=$(printf 'c%.0s' {1..64})

  expect() { # expect <label> <want-rc> <grep-pattern|-> <args...>
    local label=$1 want=$2 pat=$3
    shift 3
    total=$((total + 1))
    out=$(bash "$me" "$@" 2>&1) && rc=0 || rc=$?
    if [[ $rc != "$want" ]]; then
      echo "self-test FAIL: $label: exit $rc, wanted $want"; printf '%s\n' "$out" | head -5; fails=$((fails + 1)); return
    fi
    if [[ $pat != - ]] && ! grep -Eq -- "$pat" <<< "$out"; then
      echo "self-test FAIL: $label: output lacks /$pat/"; printf '%s\n' "$out" | head -5; fails=$((fails + 1))
    fi
  }
  reset() { OVR=(); EXTRA_LINES=(); RULES_EXTRA=(); }
  mutate() { # mutate <label> <pattern> <step.field> <value>: the default check must fail with the pattern
    reset
    OVR["$3"]=$4
    gen_sheet "$dir/m.md" fill
    expect "$1" 1 "$2" --file "$dir/m.md"
    reset
  }
  accept() { # accept <label> <step.field> <value>: the default check must pass
    reset
    OVR["$2"]=$3
    gen_sheet "$dir/a.md" fill
    expect "$1" 0 - --file "$dir/a.md"
    reset
  }
  tmutate() { # tmutate <label> <pattern> <step.field> <value>: the template check must fail
    reset
    OVR["$3"]=$4
    gen_sheet "$dir/t.md" template
    expect "$1" 1 "$2" --template --file "$dir/t.md"
    reset
  }
  extra_fill() { # extra_fill <label> <want-rc> <pattern> <lines...>: appended after the last step
    local label=$1 want=$2 pat=$3
    shift 3
    reset
    EXTRA_LINES=("$@")
    gen_sheet "$dir/e.md" fill
    expect "$label" "$want" "$pat" --file "$dir/e.md"
    reset
  }
  extra_template() {
    local label=$1 want=$2 pat=$3
    shift 3
    reset
    EXTRA_LINES=("$@")
    gen_sheet "$dir/e.md" template
    expect "$label" "$want" "$pat" --template --file "$dir/e.md"
    reset
  }

  reset
  gen_sheet "$dir/valid.md" fill
  expect "valid filled sheet passes" 0 - --file "$dir/valid.md"
  gen_sheet "$dir/template.md" template
  expect "template passes --template" 0 - --template --file "$dir/template.md"
  expect "template fails the default check" 1 'unfilled' --file "$dir/template.md"
  expect "filled sheet is not a template" 1 'template field must be' --template --file "$dir/valid.md"
  expect "missing file" 1 'not readable' --file "$dir/none.md"
  expect "unknown option" 2 - --bogus

  # Template drift.
  gen_sheet "$dir/t.md" template "" "restore.sessions-revoked"
  expect "template lacking a field" 1 'restore.sessions-revoked: field missing' --template --file "$dir/t.md"
  gen_sheet "$dir/t.md" template "rotation-tls"
  expect "template lacking a step" 1 'rotation-tls: step missing' --template --file "$dir/t.md"
  extra_template "template with a repeated field" 1 'cursor-key-decision.date: field appears twice' "- date: <operator>"
  extra_template "template with an unknown field" 1 'unknown field' "- extra-field: <operator>"
  tmutate "template with a filled value" 'backup-destination.destination: template field must be' backup-destination.destination somewhere
  tmutate "template with a placeholder variant" 'template field must be' backup-destination.destination '<Operator>'
  extra_template "template with a secret in prose" 1 'secret: contains a PEM block marker in text' "-----""BEGIN PRIVATE KEY-----"
  extra_template "template with a key in prose" 1 'secret: looks like an API key' "token sk""-abcdefgh"
  tmutate "template with a secret in a value" 'secret: looks like an API key' backup-destination.destination "sk""-abcdefgh"

  # The record signature: who ran the steps and the date the user signed.
  mutate "unsigned record" 'record.user-signed: unfilled' record.user-signed '<operator>'
  mutate "empty signature" 'record.user-signed: not a valid ISO date' record.user-signed ''
  mutate "marker in record.run-by is not echoed" 'record.run-by: unfilled \(placeholder\)$' record.run-by '<private-handle>'
  mutate "marker in record.user-signed is not echoed" 'record.user-signed: unfilled \(placeholder\)$' record.user-signed '<private-handle>'
  reset
  OVR["record.user-signed"]="<private-handle>"
  gen_sheet "$dir/m.md" fill
  total=$((total + 1))
  if bash "$me" --file "$dir/m.md" 2>&1 | grep -q 'private-handle'; then echo "self-test FAIL: placeholder marker echoed"; fails=$((fails + 1)); fi
  reset
  mutate "signature in the future" 'record.user-signed: date is in the future' record.user-signed '2999-01-01'
  mutate "impossible signature date" 'record.user-signed: not a valid ISO date' record.user-signed '2026-02-30'
  mutate "signature is a name" 'record.user-signed: not a valid ISO date' record.user-signed 'the user'
  mutate "bad runner" 'record.run-by: must be agent or operator' record.run-by someone
  mutate "runner unfilled" 'record.run-by: unfilled' record.run-by '<operator>'
  accept "operator run" record.run-by operator
  gen_sheet "$dir/m.md" fill "" "record.user-signed"
  expect "missing signature field" 1 'record.user-signed: field missing' --file "$dir/m.md"
  gen_sheet "$dir/m.md" fill "" "record.run-by"
  expect "missing run-by field" 1 'record.run-by: field missing' --file "$dir/m.md"
  gen_sheet "$dir/m.md" fill "record"
  expect "missing record step" 1 'record: step missing' --file "$dir/m.md"
  reset
  OVR["record.run-by"]="somebody-zq"
  gen_sheet "$dir/m.md" fill
  total=$((total + 1))
  if bash "$me" --file "$dir/m.md" 2>&1 | grep -q 'somebody-zq'; then echo "self-test FAIL: bad runner value echoed"; fails=$((fails + 1)); fi
  reset

  # Default check: missing parts.
  gen_sheet "$dir/m.md" fill "rotation-openai-key"
  expect "missing rotation step" 1 'rotation-openai-key: step missing' --file "$dir/m.md"
  gen_sheet "$dir/m.md" fill "session-revocation"
  expect "missing session revocation" 1 'session-revocation: step missing' --file "$dir/m.md"
  gen_sheet "$dir/m.md" fill "cursor-key-decision"
  expect "missing CURSOR_KEY decision" 1 'cursor-key-decision: step missing' --file "$dir/m.md"
  gen_sheet "$dir/m.md" fill "" "canary.opened-by-a"
  expect "missing field" 1 'canary.opened-by-a: field missing' --file "$dir/m.md"
  gen_sheet "$dir/m.md" fill "" "restore.attachment-check"
  expect "missing attachment check" 1 'restore.attachment-check: field missing' --file "$dir/m.md"

  # Placeholders in every spelling, in fields of different types.
  mutate "unfilled field" 'backup-destination.destination: unfilled' backup-destination.destination '<operator>'
  mutate "placeholder upper case" 'canary.opened-by-a: unfilled' canary.opened-by-a '<OPERATOR>'
  mutate "placeholder with spaces" 'canary.date: unfilled' canary.date '< operator >'
  mutate "placeholder other word" 'restore.applied-count: unfilled' restore.applied-count '<tbd>'
  mutate "placeholder inside text" 'canary.opened-by-b: unfilled' canary.opened-by-b 'alice <operator> bob'
  mutate "placeholder in a quoted value" 'restore.restore-complete: unfilled' restore.restore-complete '"<operator>"'
  mutate "empty field" 'canary.opened-by-a: empty' canary.opened-by-a ''

  # Value rules.
  mutate "bad date" 'restore.date: not a valid ISO date' restore.date '2026-02-30'
  mutate "non-ISO date" 'restore.date: not a valid ISO date' restore.date '14/12/2026'
  mutate "future date" 'rotation-tls.date: date is in the future' rotation-tls.date '2999-01-01'
  mutate "bad head" 'restore.backup-head: not a head' restore.backup-head '7:abc'
  mutate "uppercase head" 'restore.replay-head: not a head' restore.replay-head "9:$(printf 'A%.0s' {1..64})"
  mutate "negative count" 'restore.events-after: not a non-negative integer' restore.events-after '-1'
  mutate "text count" 'restore.applied-count: not a non-negative integer' restore.applied-count 'two'
  mutate "yes/no" 'restore.record-store-is-pilots: must be yes or no' restore.record-store-is-pilots maybe
  mutate "share not denied" 'canary.share-denied: must be yes' canary.share-denied no
  mutate "member not denied" 'canary.member-denied: must be yes' canary.member-denied no
  mutate "restore not complete" 'restore.restore-complete: must be yes' restore.restore-complete no
  mutate "attachment not checked" 'restore.attachment-check: must be yes' restore.attachment-check no
  mutate "outcome not ok" 'backup-dry-run.verify-outcome: must be ok' backup-dry-run.verify-outcome failed
  mutate "wrong retention" 'backup-destination.keep-scheduled: must be 12' backup-destination.keep-scheduled 8
  mutate "wrong pre-promotion retention" 'backup-destination.keep-pre-promotion: must be 5' backup-destination.keep-pre-promotion 12
  mutate "decision text" 'cursor-key-decision.decision: must be' cursor-key-decision.decision 'later'
  accept "decision migration plan" cursor-key-decision.decision "migration plan: ticket 14.2"

  # Rejection evidence follows the Secrets table, per rotation.
  mutate "postgres exit class 1" 'rotation-postgres-password.old-value-rejection: must be exactly' rotation-postgres-password.old-value-rejection 'verify-old-password exit 1'
  mutate "postgres bare number" 'rotation-postgres-password.old-value-rejection: must be exactly' rotation-postgres-password.old-value-rejection 0
  mutate "postgres HTTP status" 'rotation-postgres-password.old-value-rejection: must be exactly' rotation-postgres-password.old-value-rejection 403
  accept "s3 key 401" rotation-s3-key.old-value-rejection 401
  mutate "s3 key 200" 'rotation-s3-key.old-value-rejection: must be the HTTP status 401 or 403' rotation-s3-key.old-value-rejection 200
  mutate "s3 key 404" 'rotation-s3-key.old-value-rejection: must be the HTTP status 401 or 403' rotation-s3-key.old-value-rejection 404
  mutate "s3 key exit class" 'rotation-s3-key.old-value-rejection: must be the HTTP status' rotation-s3-key.old-value-rejection 1
  mutate "recovery key 402" 'rotation-recovery-key.old-value-rejection: must be the HTTP status 401 or 403' rotation-recovery-key.old-value-rejection 402
  mutate "recovery key text" 'rotation-recovery-key.old-value-rejection: must be the HTTP status' rotation-recovery-key.old-value-rejection rejected
  mutate "openai 403" 'rotation-openai-key.old-value-rejection: must be the HTTP status 401' rotation-openai-key.old-value-rejection 403
  mutate "openai 200" 'rotation-openai-key.old-value-rejection: must be the HTTP status 401' rotation-openai-key.old-value-rejection 200
  mutate "tls fingerprint not observed" 'rotation-tls.new-fingerprint-observed: must be yes' rotation-tls.new-fingerprint-observed no
  mutate "tls trust value" 'rotation-tls.old-certificate-removed-from-trust-or-revoked: must be yes, no or not-applicable' rotation-tls.old-certificate-removed-from-trust-or-revoked maybe
  accept "tls old certificate not removed" rotation-tls.old-certificate-removed-from-trust-or-revoked no
  accept "tls old certificate removed" rotation-tls.old-certificate-removed-from-trust-or-revoked yes
  reset
  gen_sheet "$dir/m.md" fill
  sed -i '/^## rotation-tls$/,/^## session-revocation$/ s/^- date: .*/&\n- old-value-rejection: 403/' "$dir/m.md"
  expect "tls takes no HTTP status" 1 'rotation-tls.old-value-rejection: unknown field' --file "$dir/m.md"

  # Heads: later sequence passes; the same sequence passes only with the same digest.
  mutate "replay older than backup" 'restore.replay-head: replay head sequence 3 is older' restore.replay-head "3:$h64b"
  mutate "same sequence, other digest" 'restore.replay-head: same sequence as the backup head but a different digest' restore.replay-head "7:$h64b"
  accept "same sequence, same digest" restore.replay-head "7:$h64a"
  accept "later sequence" restore.replay-head "9:$h64c"

  # Normalization: CR, spaces, surrounding backticks and quotes are removed before validation and scan.
  accept "value with CR and spaces" canary.date "  2026-01-15  "$'\r'
  accept "backticked value" restore.restore-complete '`yes`'
  accept "quoted value" backup-dry-run.backup-outcome '"ok"'
  mutate "backticked secret still scanned" 'secrets-backup.tool: secret: contains a 32 or more' secrets-backup.tool "\`$(printf 'Ab1%.0s' {1..14})\`"
  mutate "CR does not hide a placeholder" 'canary.opened-by-a: unfilled' canary.opened-by-a "<operator>"$'\r'

  # Secret-looking values.
  local key="sk""-abcdefgh" pem="-----""BEGIN PRIVATE KEY-----"
  mutate "API key in a field" 'secrets-backup.tool: secret: looks like an API key' secrets-backup.tool "$key"
  mutate "PEM marker in a field" 'secrets-backup.location: secret: contains a PEM block marker' secrets-backup.location "$pem"
  mutate "long base64 run in text" 'secrets-backup.tool: secret: contains a 32 or more' secrets-backup.tool "$(printf 'Ab1%.0s' {1..14})"
  mutate "long hex run in an identifier" 'restore.backup-name: secret: contains a 40 or more' restore.backup-name "$(printf 'f%.0s' {1..40})"
  mutate "64 hex in destination" 'backup-destination.destination: secret: contains a 40 or more' backup-destination.destination "$h64a"
  mutate "head in the wrong field" 'canary.topic-label: secret: contains a 40 or more' canary.topic-label "7:$h64a"
  mutate "password assignment" 'secrets-backup.covered: secret: contains an assignment of password' secrets-backup.covered "pass""word=hunter2"
  mutate "secret assignment" 'secrets-backup.covered: secret: contains an assignment of secret' secrets-backup.covered "sec""ret=abc"
  accept "40-character bucket name with dashes" recovery-record.bucket-name "ideapot-recovery-bucket-pilot-0123456789-ab"
  accept "a backup path" backup-destination.destination "/srv/ideapot-backups/pilot/weekly/sets"
  accept "a host name" backup-destination.destination "backup.pilot.example.internal:/srv/ideapot-backups-of-the-pilot-host"
  accept "a long path without dashes" backup-destination.destination "/srv/ideapot/backupsets/pilot/weekly/archive"

  # Prose: only PEM blocks and sk- tokens, with the documented exemptions.
  extra_fill "key in prose" 1 'secret: looks like an API key' "Prose line with token $key inside."
  extra_fill "PEM in prose" 1 'secret: contains a PEM block marker in text' "$pem"
  extra_fill "a long run in prose is not scanned" 0 - "Prose: $(printf 'Ab1%.0s' {1..14})"
  extra_fill "key in a fenced text example" 0 - '```text example' "$key" "$pem" '```'
  extra_fill "key in an ordinary fence" 1 'secret: looks like an API key' '```text' "$key" '```'
  reset
  RULES_EXTRA=("- A key such as \`$key\` is refused.")
  gen_sheet "$dir/r.md" fill
  expect "key mentioned in the Rules section" 0 - --file "$dir/r.md"
  reset

  # Parser: headings.
  extra_fill "subsection inside a step" 1 'cursor-key-decision: subsection heading inside a step' "### Details"
  extra_fill "unknown level-2 section" 1 'surprise: unknown section' "## surprise"
  extra_fill "unknown level-1 section" 1 'Another title: unknown section' "# Another title"
  extra_fill "unknown level-3 section after prose" 1 'Sub: unknown section' "## Rules" "### Sub"
  extra_fill "step name at the wrong level" 1 'canary: unknown section' "# canary"
  extra_fill "a heading ends the step: later fields are ignored" 0 - "## Canary procedure" "- date: bogus"
  extra_fill "a heading in a code fence is text" 0 - '```text' "### not a heading" "## nor this" '```'
  extra_fill "a repeated step" 1 'canary: step appears twice' "## canary" "- topic-label: x"
  extra_fill "malformed field line" 1 'malformed field line' "- Not A Field"
  extra_fill "an unknown field" 1 'cursor-key-decision.bogus: unknown field' "- bogus: x"

  if ((fails > 0)); then echo "check-pilot-records self-test: $fails of $total checks failed" >&2; exit 1; fi
  echo "check-pilot-records self-test ok ($total checks)"
  exit 0
}

# ---------------------------------------------------------------------------------------------------------------------
usage() { echo "usage: $0 [--file <path>] [--template] [--self-test]" >&2; exit 2; }

file=''
template=0
while (($# > 0)); do
  case $1 in
    --file) (($# >= 2)) || usage; file=$2; shift 2 ;;
    --template) template=1; shift ;;
    --self-test) self_test ;;
    *) usage ;;
  esac
done
if [[ -z $file ]]; then
  file=$(cd "$(dirname "${BASH_SOURCE[0]}")/../docs" && pwd)/pilot-records.md
fi

if ((template)); then mode=template; else mode=fill; fi
check_file "$file" "$mode"
if report; then
  if ((template)); then echo "pilot record template: complete and unfilled"; else echo "pilot record sheet: complete"; fi
  exit 0
fi
exit 1
