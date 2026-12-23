#!/usr/bin/env bash
# Checker for the pilot evaluation document (docs/pilot-evaluation.md, ticket 13.9). Offline; reads one file.
#
# usage: scripts/check-pilot-evaluation.sh [--file <path>] [--template] [--filled <path>] [--self-test]
#
#   (default)    same as --template.
#   --template   exit 0 when the document holds every section and field exactly once and every blank field still has the
#                section's placeholder: the committed file is a complete, unfilled template. Run by `cargo xtask verify`.
#   --file       the file to check (default docs/pilot-evaluation.md); always checked as a template.
#   --filled     exit 0 when a FILLED copy of the Real-model checklist (ticket 13.20; the whole document or just that
#                section, any other section is ignored) is complete: every checklist field exactly once, no placeholder left,
#                `run-by` is agent or operator and `user-signed` an ISO date not in the future (an agent never fills it); one outcome per item from passed, failed, not checked, not run, not sure; the two person items
#                (korean-meaning, sm-c2-affected-person) are `passed` only when `confirmed-by` names a pseudonym P<n> (`none`
#                otherwise); values hold no handle, e-mail, key, token or URL and stay short. Not part of `cargo xtask verify`
#                (a filled copy lives outside the repository). Cannot be combined with --file or --template.
#   --self-test  build a valid template and a valid filled copy in a temp dir, then one mutation per rule, and assert the
#                verdicts (and, for the leak rules, that the secret is not echoed).
#
# Problem lines: <file>:<line>: <section>.<field>: <reason>. With --filled a reason is fixed text and an unknown field is
# reported as `(unknown field)`: a problem line never repeats the content of a field.
# The section and field names live ONLY in the SPEC block below.
set -u

TITLE="Pilot evaluation"
# Prose sections hold no fields (field-like lines in them are ignored). Form sections hold `- <name>: <value>` lines.
PROSE_SECTIONS=("Rules" "Procedure" "Recording" "Real-model run (ticket 13.20)")
# Form sections: "<heading>|<placeholder>". Fields per form section (slug = lowercase heading, spaces to `-`):
# `<name>:f` is fixed text (a question or check, never a placeholder), `<name>:b` is blank (the placeholder).
FORM_SECTIONS=(
  "Participant form|<participant>"
  "Facilitator observation form|<facilitator>"
  "Real-model checklist|<facilitator>"
)
declare -A FIELDS
participant="pseudonym:b role:b locale:b date:b"
for id in sm-1 sm-2 sm-3 sm-c1 sm-c2 sm-c3; do participant+=" $id.question:f $id.response:b $id.screen:b"; done
participant+=" korean-meaning.question:f korean-meaning.response:b"
participant+=" sm-c2-affected-person.question:f sm-c2-affected-person.response:b self-confirmed:b"
FIELDS[participant-form]=$participant
FIELDS[facilitator-observation-form]="date:b session-label:b participants:b locale-and-width:b model-used:b approval-date:b stages-observed:b stuck-points:b questions-received:b participants-answered-themselves:b incidents:b unrecorded-participants:b no-recording:b no-input-logging:b telemetry-export-off:b signed-off:b"
checklist="run-date:b model:b locale:b backend:b case-kind:b run-by:b user-signed:b"
for item in answer-uncertainty missing-perspectives-notice progress limit-exhaustion non-judging-wording \
  no-preselected-verification automatic-question-reasons answer-locale korean-meaning sm-c2-affected-person; do
  checklist+=" $item.check:f $item.outcome:b $item.note:b"
  case $item in korean-meaning | sm-c2-affected-person) checklist+=" $item.confirmed-by:b" ;; esac
done
FIELDS[real-model-checklist]=$checklist

# Filled-copy rules (--filled). The checklist section is FILLED_SECTION; a person item is `passed` only with a pseudonym.
FILLED_SECTION=real-model-checklist
OUTCOMES=("passed" "failed" "not checked" "not run" "not sure")
PERSON_ITEMS=(korean-meaning sm-c2-affected-person)
MAX_VALUE=60

problems=()
add() { problems+=("$1:$2: $3: $4"); }
trim() { local v=$1; v=${v#"${v%%[![:space:]]*}"}; v=${v%"${v##*[![:space:]]}"}; printf '%s' "$v"; }
slug() { local s=${1,,}; printf '%s' "${s// /-}"; }

declare -A sec_ph kind sec_known
for s in "${PROSE_SECTIONS[@]}"; do sec_known[$(slug "$s")]=prose; done
for entry in "${FORM_SECTIONS[@]}"; do
  heading=${entry%%|*}
  sl=$(slug "$heading")
  sec_known[$sl]=form
  sec_ph[$sl]=${entry#*|}
  for f in ${FIELDS[$sl]}; do kind[$sl.${f%:*}]=${f##*:}; done
done

# check_file <file>
check_file() {
  local file=$1 raw line n=0 fence=0 cur='' name val k ph title_seen=0 in_fields=0
  local -A seen_sec=() seen_field=()
  if [[ ! -r $file ]]; then problems+=("$file:0: document: cannot read"); return; fi
  while IFS= read -r raw || [[ -n $raw ]]; do
    n=$((n + 1))
    line=${raw%$'\r'}
    if [[ $line =~ ^(\`\`\`|~~~) ]]; then fence=$((1 - fence)); continue; fi
    ((fence)) && continue
    if [[ $line =~ ^#{3,}[[:space:]] ]]; then add "$file" "$n" "${cur:-document}" "subsection heading"; continue; fi
    if [[ $line =~ ^##[[:space:]]+(.*)$ ]]; then
      name=$(trim "${BASH_REMATCH[1]}")
      k=$(slug "$name")
      if [[ -z ${sec_known[$k]:-} ]]; then
        add "$file" "$n" "$k" "unknown section"; cur=''
      else
        [[ -n ${seen_sec[$k]:-} ]] && add "$file" "$n" "$k" "section appears twice"
        seen_sec[$k]=1; cur=$k
      fi
      in_fields=0
      continue
    fi
    if [[ $line =~ ^#[[:space:]]+(.*)$ ]]; then
      [[ $(trim "${BASH_REMATCH[1]}") == "$TITLE" ]] && title_seen=1
      continue
    fi
    [[ -n $cur && ${sec_known[$cur]} == form ]] || continue
    if ! [[ $line =~ ^-\ ([a-z0-9][a-z0-9.-]*):(\ .*)?$ ]]; then
      if ((in_fields)) && [[ -n $(trim "$line") ]]; then add "$file" "$n" "$cur" "unexpected text after fields"; fi
      continue
    fi
    in_fields=1
    name=${BASH_REMATCH[1]}
    val=$(trim "${BASH_REMATCH[2]}")
    k=$cur.$name
    if [[ -z ${kind[$k]:-} ]]; then add "$file" "$n" "$k" "unknown field"; continue; fi
    if [[ -n ${seen_field[$k]:-} ]]; then add "$file" "$n" "$k" "appears twice"; continue; fi
    seen_field[$k]=$n
    ph=${sec_ph[$cur]}
    [[ $k == real-model-checklist.user-signed ]] && ph='<user>'
    if [[ ${kind[$k]} == f ]]; then
      if [[ -z $val ]]; then add "$file" "$n" "$k" "fixed text blank"
      elif [[ $val =~ ^\<[^\>]*\>$ ]]; then add "$file" "$n" "$k" "fixed text is a placeholder"; fi
    else
      [[ $val == "$ph" ]] || add "$file" "$n" "$k" "filled in a template (value must be exactly $ph)"
    fi
  done <"$file"
  ((title_seen)) || add "$file" 0 "title" "missing (# $TITLE)"
  local sl f
  for sl in "${!sec_known[@]}"; do
    [[ -n ${seen_sec[$sl]:-} ]] || add "$file" 0 "$sl" "section missing"
  done
  for sl in "${!FIELDS[@]}"; do
    [[ -n ${seen_sec[$sl]:-} ]] || continue
    for f in ${FIELDS[$sl]}; do
      [[ -n ${seen_field[$sl.${f%:*}]:-} ]] || add "$file" 0 "$sl.${f%:*}" "missing"
    done
  done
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

# leak_reason <value>: prints a fixed reason when the value looks like an identifier or a secret, nothing otherwise.
leak_reason() {
  local v=$1 lower=${1,,}
  local re_mail='[^[:space:]@]+@[^[:space:]@]+\.[A-Za-z]{2,}'
  local re_handle='(^|[^A-Za-z0-9])@[A-Za-z0-9_]|(^|[^a-z0-9])(iu-[a-z]+|tracer_[a-z]+|jimin|junho|minseo)([^a-z0-9]|$)'
  local re_url='[A-Za-z][A-Za-z0-9+.-]*://|(^|[^A-Za-z0-9])www\.'
  local re_key='sk-[A-Za-z0-9_-]{8,}|[A-Za-z0-9_+/=-]{32,}|(key|token|password|passwd|secret)[[:space:]]*[:=]|bearer[[:space:]]'
  if [[ $v =~ $re_mail ]]; then printf 'looks like an e-mail address'
  elif [[ $v =~ $re_handle ]]; then printf 'looks like a handle'
  elif [[ $v =~ $re_url ]]; then printf 'looks like a URL'
  elif [[ $lower =~ $re_key ]]; then printf 'looks like a key or token'
  fi
}

# check_filled <file>: the Real-model checklist section of a filled copy. Other sections are ignored.
check_filled() {
  local file=$1 raw line n=0 fence=0 cur='' in_fields=0 name val k f kind seen=0 reason ok o item cb
  local -A fv=() fl=() known=()
  local sec=$FILLED_SECTION
  for f in ${FIELDS[$sec]}; do known[${f%:*}]=${f##*:}; done
  if [[ ! -r $file ]]; then problems+=("$file:0: document: cannot read"); return; fi
  while IFS= read -r raw || [[ -n $raw ]]; do
    n=$((n + 1))
    line=${raw%$'\r'}
    if [[ $line =~ ^(\`\`\`|~~~) ]]; then fence=$((1 - fence)); continue; fi
    ((fence)) && continue
    if [[ $line =~ ^##[[:space:]]+(.*)$ ]]; then
      k=$(slug "$(trim "${BASH_REMATCH[1]}")")
      if [[ $k == "$sec" ]]; then
        seen=$((seen + 1))
        ((seen > 1)) && add "$file" "$n" "$sec" "section appears twice"
        cur=$sec
      else
        cur=''
      fi
      in_fields=0
      continue
    fi
    [[ $cur == "$sec" ]] || continue
    if ! [[ $line =~ ^-\ ([a-z0-9][a-z0-9.-]*):(\ .*)?$ ]]; then
      if ((in_fields)) && [[ -n $(trim "$line") ]]; then add "$file" "$n" "$sec" "unexpected text after fields"; fi
      continue
    fi
    in_fields=1
    name=${BASH_REMATCH[1]}
    val=$(trim "${BASH_REMATCH[2]}")
    if [[ -z ${known[$name]:-} ]]; then add "$file" "$n" "$sec.(unknown field)" "unknown field"; continue; fi
    if [[ -n ${fl[$name]:-} ]]; then add "$file" "$n" "$sec.$name" "appears twice"; continue; fi
    fl[$name]=$n
    fv[$name]=$val
  done <"$file"
  ((seen)) || { add "$file" 0 "$sec" "section missing"; return; }

  for f in ${FIELDS[$sec]}; do
    name=${f%:*}; kind=${f##*:}; k=$sec.$name
    if [[ -z ${fl[$name]:-} ]]; then add "$file" 0 "$k" "missing"; continue; fi
    n=${fl[$name]}; val=${fv[$name]}
    if [[ $kind == f ]]; then
      if [[ -z $val ]]; then add "$file" "$n" "$k" "fixed text blank"
      elif [[ $val =~ ^\<[^\>]*\>$ ]]; then add "$file" "$n" "$k" "fixed text is a placeholder"
      else
        reason=$(leak_reason "$val")
        [[ -z $reason ]] || add "$file" "$n" "$k" "$reason"
      fi
      continue
    fi
    if [[ -z $val ]]; then add "$file" "$n" "$k" "empty"; continue; fi
    if [[ $val =~ \<[^\>]*\> ]]; then add "$file" "$n" "$k" "placeholder remains"; continue; fi
    if ((${#val} > MAX_VALUE)); then add "$file" "$n" "$k" "too long for a name, a date or a screen or area name"; continue; fi
    reason=$(leak_reason "$val")
    if [[ -n $reason ]]; then add "$file" "$n" "$k" "$reason"; continue; fi
    case $name in
      run-date) [[ $val =~ ^[0-9]{4}-[0-9]{2}-[0-9]{2}$ ]] || add "$file" "$n" "$k" "not a date YYYY-MM-DD" ;;
      run-by) [[ $val == agent || $val == operator ]] || add "$file" "$n" "$k" "not an allowed value (agent or operator)" ;;
      user-signed)
        if ! is_date "$val"; then add "$file" "$n" "$k" "not a real date YYYY-MM-DD"
        elif [[ $val > $(date +%F) ]]; then add "$file" "$n" "$k" "date is in the future"; fi
        ;;
      locale) [[ $val == en || $val == ko ]] || add "$file" "$n" "$k" "not an allowed value (en or ko)" ;;
      backend) [[ $val == postgres || $val == turso ]] || add "$file" "$n" "$k" "not an allowed value (postgres or turso)" ;;
      case-kind) [[ $val == synthetic || $val == real ]] || add "$file" "$n" "$k" "not an allowed value (synthetic or real)" ;;
      *.outcome)
        ok=0
        for o in "${OUTCOMES[@]}"; do [[ $val == "$o" ]] && ok=1; done
        ((ok)) || add "$file" "$n" "$k" "outcome is not exactly one of: ${OUTCOMES[*]}"
        ;;
      *.confirmed-by)
        [[ $val == none || $val =~ ^P[0-9]+$ ]] || add "$file" "$n" "$k" "must be a pseudonym P<n> or none"
        ;;
    esac
  done

  # A person item is `passed` only when that person's pseudonym is in confirmed-by. Nobody else can confirm it.
  for item in "${PERSON_ITEMS[@]}"; do
    [[ ${fv[$item.outcome]:-} == passed ]] || continue
    cb=${fv[$item.confirmed-by]:-}
    [[ $cb =~ ^P[0-9]+$ ]] || add "$file" "${fl[$item.outcome]}" "$sec.$item.outcome" "passed without a confirming person (confirmed-by must be a pseudonym P<n>)"
  done
}

report() {
  if ((${#problems[@]} == 0)); then return 0; fi
  printf '%s\n' "${problems[@]}" >&2
  return 1
}

# ---------------------------------------------------------------------------------------------------------------------
# self-test
# gen_doc <out>: a valid template generated from the specification.
gen_doc() {
  local out=$1 s entry heading sl ph f name
  {
    printf '# %s\n\n' "$TITLE"
    for s in "${PROSE_SECTIONS[@]}"; do printf '## %s\n\nProse.\n\n' "$s"; done
    for entry in "${FORM_SECTIONS[@]}"; do
      heading=${entry%%|*}; sl=$(slug "$heading"); ph=${entry#*|}
      printf '## %s\n\nProse before the fields.\n\n' "$heading"
      for f in ${FIELDS[$sl]}; do
        name=${f%:*}
        if [[ ${f##*:} == f ]]; then printf -- '- %s: Fixed text?\n' "$name"
        elif [[ $sl.$name == real-model-checklist.user-signed ]]; then printf -- '- %s: <user>\n' "$name"
        else printf -- '- %s: %s\n' "$name" "$ph"; fi
      done
      printf '\n'
    done
  } >"$out"
}

# gen_filled <out>: a valid filled copy of the Real-model checklist. The two person items are `not checked`, no one confirmed.
gen_filled() {
  local out=$1 f name
  {
    printf '## Real-model checklist\n\nProse before the fields.\n\n'
    for f in ${FIELDS[$FILLED_SECTION]}; do
      name=${f%:*}
      if [[ ${f##*:} == f ]]; then printf -- '- %s: Fixed text?\n' "$name"; continue; fi
      case $name in
        run-date) printf -- '- %s: 2026-12-20\n' "$name" ;;
        model) printf -- '- %s: gpt-6-luna\n' "$name" ;;
        locale) printf -- '- %s: en\n' "$name" ;;
        backend) printf -- '- %s: postgres\n' "$name" ;;
        case-kind) printf -- '- %s: synthetic\n' "$name" ;;
        run-by) printf -- '- %s: agent\n' "$name" ;;
        user-signed) printf -- '- %s: 2026-12-23\n' "$name" ;;
        korean-meaning.outcome | sm-c2-affected-person.outcome) printf -- '- %s: not checked\n' "$name" ;;
        *.outcome) printf -- '- %s: passed\n' "$name" ;;
        *.confirmed-by) printf -- '- %s: none\n' "$name" ;;
        *.note) printf -- '- %s: Private questions panel\n' "$name" ;;
      esac
    done
    printf '\n'
  } >"$out"
}

self_test() {
  local dir fails=0 t
  dir=$(mktemp -d) || exit 2
  trap 'rm -rf "$dir"' EXIT
  t=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)/$(basename "${BASH_SOURCE[0]}")

  # expect <label> <status> <reason substring> <args...>
  expect() {
    local label=$1 want=$2 reason=$3 out got
    shift 3
    out=$("$t" "$@" 2>&1); got=$?
    if ((got != want)); then echo "FAIL: $label: exit $got, wanted $want: $out" >&2; fails=$((fails + 1)); return; fi
    if [[ -n $reason && $out != *"$reason"* ]]; then
      echo "FAIL: $label: output lacks '$reason': $out" >&2; fails=$((fails + 1))
    fi
  }
  # mutate <label> <reason> <sed script>: apply to a fresh template and expect exit 1.
  mutate() {
    gen_doc "$dir/m.md"
    sed -i -e "$3" "$dir/m.md"
    expect "$1" 1 "$2" --file "$dir/m.md" --template
  }

  # expect_clean <label> <secret> <args...>: exit 1, and the secret text appears nowhere in the output.
  expect_clean() {
    local label=$1 secret=$2 out got
    shift 2
    out=$("$t" "$@" 2>&1); got=$?
    if ((got != 1)); then echo "FAIL: $label: exit $got, wanted 1: $out" >&2; fails=$((fails + 1)); return; fi
    if [[ $out == *"$secret"* ]]; then echo "FAIL: $label: output echoes field content" >&2; fails=$((fails + 1)); fi
  }
  # fmutate <label> <reason> <sed script> [secret]: apply to a fresh valid filled copy and expect exit 1.
  fmutate() {
    gen_filled "$dir/f.md"
    sed -i -e "$3" "$dir/f.md"
    expect "$1" 1 "$2" --filled "$dir/f.md"
    if [[ -n ${4:-} ]]; then expect_clean "$1 (no echo)" "$4" --filled "$dir/f.md"; fi
  }

  gen_doc "$dir/t.md"
  expect "valid template" 0 "" --file "$dir/t.md" --template
  expect "default is the template check" 0 "" --file "$dir/t.md"
  expect "missing file" 1 "cannot read" --file "$dir/none.md" --template

  mutate "field missing" "participant-form.sm-1.response: missing" '/^- sm-1\.response:/d'
  mutate "field duplicated" "participant-form.pseudonym: appears twice" '/^- pseudonym:/p'
  mutate "field renamed" "participant-form.role: missing" 's/^- role:/- job:/'
  mutate "renamed field unknown" "participant-form.job: unknown field" 's/^- role:/- job:/'
  mutate "participant field filled" "participant-form.pseudonym: filled in a template" 's/^- pseudonym: .*/- pseudonym: P1/'
  mutate "participant field empty" "participant-form.date: filled in a template" '0,/^- date: .*/s//- date:/'
  mutate "wrong placeholder" "participant-form.role: filled in a template" 's/^- role: .*/- role: <facilitator>/'
  mutate "facilitator field filled" "facilitator-observation-form.incidents: filled in a template" 's/^- incidents: .*/- incidents: one/'
  mutate "user-signed with the facilitator placeholder" "real-model-checklist.user-signed: filled in a template" 's/^- user-signed: .*/- user-signed: <facilitator>/'
  mutate "user-signed filled in a template" "real-model-checklist.user-signed: filled in a template" 's/^- user-signed: .*/- user-signed: 2026-12-23/'
  mutate "checklist field filled" "real-model-checklist.progress.outcome: filled in a template" 's/^- progress\.outcome: .*/- progress.outcome: passed/'
  mutate "fixed text blank" "participant-form.sm-3.question: fixed text blank" 's/^- sm-3\.question: .*/- sm-3.question:/'
  mutate "fixed text placeholder" "real-model-checklist.progress.check: fixed text is a placeholder" 's/^- progress\.check: .*/- progress.check: <facilitator>/'
  mutate "unknown section" "extras: unknown section" '$a ## Extras'
  mutate "section twice" "rules: section appears twice" '$a ## Rules'
  mutate "section missing" "recording: section missing" '/^## Recording$/d'
  mutate "subsection heading" "subsection heading" '$a ### Sub'
  mutate "title missing" "title: missing" '/^# Pilot evaluation$/d'

  mutate "indented continuation line" "unexpected text after fields" '/^- pseudonym: /a\  P1'
  mutate "two-space field line" "unexpected text after fields" 's/^- role: /-  role: /'
  mutate "text between fields" "unexpected text after fields" '/^- pseudonym: /a\stray'

  # Fenced text is ignored: a duplicated field and a heading inside a fence do not count.
  gen_doc "$dir/fence.md"
  printf '\n```text\n## Rules\n- pseudonym: P1\n```\n' >>"$dir/fence.md"
  expect "fenced lines ignored" 0 "" --file "$dir/fence.md" --template
  gen_doc "$dir/fence2.md"
  printf '\n~~~\n### Sub\n~~~\n' >>"$dir/fence2.md"
  expect "tilde fence ignored" 0 "" --file "$dir/fence2.md" --template

  # --filled: a valid filled checklist copy, then one mutation per rule.
  gen_filled "$dir/ok.md"
  expect "valid filled copy" 0 "" --filled "$dir/ok.md"
  gen_filled "$dir/ok2.md"
  sed -i -e 's/^- progress\.outcome: .*/- progress.outcome: not run/' -e 's/^- answer-locale\.outcome: .*/- answer-locale.outcome: not sure/' \
    -e 's/^- limit-exhaustion\.outcome: .*/- limit-exhaustion.outcome: failed/' "$dir/ok2.md"
  expect "not run, not sure and failed are valid outcomes" 0 "" --filled "$dir/ok2.md"
  gen_filled "$dir/ok3.md"
  sed -i -e 's/^- korean-meaning\.outcome: .*/- korean-meaning.outcome: passed/' -e 's/^- korean-meaning\.confirmed-by: .*/- korean-meaning.confirmed-by: P2/' \
    -e 's/^- sm-c2-affected-person\.outcome: .*/- sm-c2-affected-person.outcome: passed/' -e 's/^- sm-c2-affected-person\.confirmed-by: .*/- sm-c2-affected-person.confirmed-by: P1/' "$dir/ok3.md"
  expect "person items passed with a pseudonym" 0 "" --filled "$dir/ok3.md"
  gen_filled "$dir/ok4.md"
  sed -i -e 's/^- sm-c2-affected-person\.outcome: .*/- sm-c2-affected-person.outcome: failed/' -e 's/^- sm-c2-affected-person\.confirmed-by: .*/- sm-c2-affected-person.confirmed-by: P3/' "$dir/ok4.md"
  expect "person item failed with a pseudonym" 0 "" --filled "$dir/ok4.md"
  { printf '# Pilot evaluation\n\n## Rules\n\n- pseudonym: P1\n\n'; cat "$dir/ok.md"; printf '\n## Participant form\n\n- pseudonym: P1\n'; } >"$dir/whole.md"
  expect "other sections are ignored" 0 "" --filled "$dir/whole.md"
  { cat "$dir/ok.md"; printf '\n```text\n## Real-model checklist\n- progress.outcome: <facilitator>\n```\n'; } >"$dir/fence3.md"
  expect "fenced lines ignored when filled" 0 "" --filled "$dir/fence3.md"
  expect "template is not a filled copy" 1 "placeholder remains" --filled "$dir/t.md"
  expect "filled missing file" 1 "cannot read" --filled "$dir/none.md"
  expect "filled with --file is a usage error" 2 "" --filled "$dir/ok.md" --file "$dir/ok.md"
  expect "filled with --template is a usage error" 2 "" --filled "$dir/ok.md" --template

  fmutate "outcome placeholder" "real-model-checklist.progress.outcome: placeholder remains" 's/^- progress\.outcome: .*/- progress.outcome: <facilitator>/'
  fmutate "outcome empty" "real-model-checklist.progress.outcome: empty" 's/^- progress\.outcome: .*/- progress.outcome:/'
  fmutate "outcome unknown word" "real-model-checklist.progress.outcome: outcome is not exactly one of" 's/^- progress\.outcome: .*/- progress.outcome: ok/'
  fmutate "two outcomes" "real-model-checklist.progress.outcome: outcome is not exactly one of" 's/^- progress\.outcome: .*/- progress.outcome: passed, failed/'
  fmutate "outcome wrong case" "real-model-checklist.progress.outcome: outcome is not exactly one of" 's/^- progress\.outcome: .*/- progress.outcome: Passed/'
  fmutate "note placeholder" "real-model-checklist.progress.note: placeholder remains" 's/^- progress\.note: .*/- progress.note: <facilitator>/'
  fmutate "note empty" "real-model-checklist.progress.note: empty" 's/^- progress\.note: .*/- progress.note:/'
  fmutate "placeholder inside a note" "real-model-checklist.progress.note: placeholder remains" 's/^- progress\.note: .*/- progress.note: Private questions <facilitator>/'
  fmutate "run field placeholder" "real-model-checklist.model: placeholder remains" 's/^- model: .*/- model: <facilitator>/'
  fmutate "run-date not a date" "real-model-checklist.run-date: not a date" 's/^- run-date: .*/- run-date: yesterday/'
  fmutate "locale not allowed" "real-model-checklist.locale: not an allowed value" 's/^- locale: .*/- locale: fr/'
  fmutate "backend not allowed" "real-model-checklist.backend: not an allowed value" 's/^- backend: .*/- backend: sqlite/'
  fmutate "case-kind not allowed" "real-model-checklist.case-kind: not an allowed value" 's/^- case-kind: .*/- case-kind: demo/'
  fmutate "field missing" "real-model-checklist.progress.note: missing" '/^- progress\.note:/d'
  fmutate "field duplicated" "real-model-checklist.progress.outcome: appears twice" '/^- progress\.outcome:/p'
  fmutate "unknown field, name not echoed" "unknown field" 's/^- progress\.note:/- zzqq.private:/' "zzqq"
  fmutate "fixed text blank" "real-model-checklist.progress.check: fixed text blank" 's/^- progress\.check: .*/- progress.check:/'
  fmutate "fixed text placeholder" "real-model-checklist.progress.check: fixed text is a placeholder" 's/^- progress\.check: .*/- progress.check: <facilitator>/'
  fmutate "continuation line" "unexpected text after fields" '/^- progress\.note: /a\  more'
  fmutate "section missing" "real-model-checklist: section missing" '/^## Real-model checklist$/d'
  fmutate "section twice" "real-model-checklist: section appears twice" '$a ## Real-model checklist'
  fmutate "note too long" "too long for a name" "s/^- progress\\.note: .*/- progress.note: $(printf 'a%.0s ' $(seq 1 45))/"
  fmutate "content in a fixed check field" "real-model-checklist.progress.check: looks like a URL" 's|^- progress\.check: .*|- progress.check: see https://zqfixed.example|' "zqfixed"
  fmutate "seeded handle in a note" "real-model-checklist.progress.note: looks like a handle" 's/^- progress\.note: .*/- progress.note: iu-zqdev screen/' "zqdev"

  # The record signature.
  fmutate "unsigned checklist" "real-model-checklist.user-signed: placeholder remains" 's/^- user-signed: .*/- user-signed: <user>/'
  fmutate "empty signature" "real-model-checklist.user-signed: empty" 's/^- user-signed: .*/- user-signed:/'
  fmutate "missing signature" "real-model-checklist.user-signed: missing" '/^- user-signed:/d'
  fmutate "future signature" "real-model-checklist.user-signed: date is in the future" 's/^- user-signed: .*/- user-signed: 2999-01-01/'
  fmutate "impossible signature date" "real-model-checklist.user-signed: not a real date" 's/^- user-signed: .*/- user-signed: 2026-02-30/'
  fmutate "bad runner" "real-model-checklist.run-by: not an allowed value" 's/^- run-by: .*/- run-by: someone/' "someone"
  fmutate "missing runner" "real-model-checklist.run-by: missing" '/^- run-by:/d'
  gen_filled "$dir/ok5.md"
  sed -i -e 's/^- run-by: .*/- run-by: operator/' "$dir/ok5.md"
  expect "operator run is valid" 0 "" --filled "$dir/ok5.md"

  # The two human items: never passed without a confirming person.
  fmutate "korean passed with confirmed-by none" "real-model-checklist.korean-meaning.outcome: passed without a confirming person" \
    's/^- korean-meaning\.outcome: .*/- korean-meaning.outcome: passed/'
  fmutate "sm-c2 passed with confirmed-by none" "real-model-checklist.sm-c2-affected-person.outcome: passed without a confirming person" \
    's/^- sm-c2-affected-person\.outcome: .*/- sm-c2-affected-person.outcome: passed/'
  fmutate "korean passed with a placeholder" "real-model-checklist.korean-meaning.confirmed-by: placeholder remains" \
    's/^- korean-meaning\.outcome: .*/- korean-meaning.outcome: passed/;s/^- korean-meaning\.confirmed-by: .*/- korean-meaning.confirmed-by: <facilitator>/'
  fmutate "korean passed with a role instead of a pseudonym" "real-model-checklist.korean-meaning.confirmed-by: must be a pseudonym" \
    's/^- korean-meaning\.outcome: .*/- korean-meaning.outcome: passed/;s/^- korean-meaning\.confirmed-by: .*/- korean-meaning.confirmed-by: facilitator/'
  fmutate "sm-c2 passed with confirmed-by empty" "real-model-checklist.sm-c2-affected-person.confirmed-by: empty" \
    's/^- sm-c2-affected-person\.outcome: .*/- sm-c2-affected-person.outcome: passed/;s/^- sm-c2-affected-person\.confirmed-by: .*/- sm-c2-affected-person.confirmed-by:/'
  fmutate "sm-c2 passed with confirmed-by missing" "real-model-checklist.sm-c2-affected-person.outcome: passed without a confirming person" \
    's/^- sm-c2-affected-person\.outcome: .*/- sm-c2-affected-person.outcome: passed/;/^- sm-c2-affected-person\.confirmed-by:/d'
  fmutate "confirmed-by with two pseudonyms" "real-model-checklist.korean-meaning.confirmed-by: must be a pseudonym" \
    's/^- korean-meaning\.confirmed-by: .*/- korean-meaning.confirmed-by: P1 and P2/'

  # Leaks: pseudonyms and roles only. The offending text must not appear in the problem line.
  fmutate "handle in a note" "real-model-checklist.progress.note: looks like a handle" 's/^- progress\.note: .*/- progress.note: ask @zqalice_dev/' "zqalice"
  fmutate "e-mail in a note" "real-model-checklist.progress.note: looks like an e-mail address" 's/^- progress\.note: .*/- progress.note: zqbob.k@mail.example/' "zqbob"
  fmutate "URL in a note" "real-model-checklist.progress.note: looks like a URL" 's|^- progress\.note: .*|- progress.note: https://zqhost.example/path|' "zqhost"
  fmutate "www in a note" "real-model-checklist.progress.note: looks like a URL" 's|^- progress\.note: .*|- progress.note: www.zqsite.example|' "zqsite"
  fmutate "sk key in a model field" "real-model-checklist.model: looks like a key or token" 's/^- model: .*/- model: sk-zqabcdefgh12345/' "zqabcdefgh"
  fmutate "long token in a note" "real-model-checklist.progress.note: looks like a key or token" \
    's/^- progress\.note: .*/- progress.note: zqTOKENabcdefghijklmnopqrstuvwxyz012345/' "zqTOKEN"
  fmutate "password assignment in a note" "real-model-checklist.progress.note: looks like a key or token" 's/^- progress\.note: .*/- progress.note: password=zqhunter2/' "zqhunter"
  fmutate "bearer in a run field" "real-model-checklist.run-by: looks like a key or token" 's/^- run-by: .*/- run-by: Bearer zqsecret/' "zqsecret"
  fmutate "e-mail in confirmed-by" "real-model-checklist.korean-meaning.confirmed-by: looks like an e-mail address" \
    's/^- korean-meaning\.confirmed-by: .*/- korean-meaning.confirmed-by: zqmin@mail.example/' "zqmin"

  if ((fails)); then echo "self-test: $fails failure(s)" >&2; exit 1; fi
  echo "self-test: ok"
  exit 0
}

usage() { echo "usage: $0 [--file <path>] [--template] [--filled <path>] [--self-test]" >&2; exit 2; }

file=''; filled=''; have_template=0
while (($# > 0)); do
  case $1 in
    --file) (($# >= 2)) || usage; file=$2; shift 2 ;;
    --template) have_template=1; shift ;;
    --filled) (($# >= 2)) || usage; filled=$2; shift 2 ;;
    --self-test) self_test ;;
    *) usage ;;
  esac
done
if [[ -n $filled ]]; then
  [[ -z $file ]] && ((!have_template)) || usage
  check_filled "$filled"
  if report; then
    echo "pilot evaluation (filled checklist): ok"
    exit 0
  fi
  exit 1
fi
if [[ -z $file ]]; then
  file=$(cd "$(dirname "${BASH_SOURCE[0]}")/../docs" && pwd)/pilot-evaluation.md
fi

check_file "$file"
if report; then
  echo "pilot evaluation: ok"
  exit 0
fi
exit 1
