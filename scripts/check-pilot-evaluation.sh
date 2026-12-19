#!/usr/bin/env bash
# Checker for the pilot evaluation document (docs/pilot-evaluation.md, ticket 13.9). Offline; reads one file.
#
# usage: scripts/check-pilot-evaluation.sh [--file <path>] [--template] [--self-test]
#
#   (default)    same as --template.
#   --template   exit 0 when the document holds every section and field exactly once and every blank field still has the
#                section's placeholder: the committed file is a complete, unfilled template. Run by `cargo xtask verify`.
#   --file       the file to check (default docs/pilot-evaluation.md); always checked as a template.
#   --self-test  build a valid template in a temp dir, then one mutation per rule, and assert the verdicts.
#
# Problem lines: <file>:<line>: <section>.<field>: <reason>
# The section and field names live ONLY in the SPEC block below.
set -u

TITLE="Pilot evaluation"
# Prose sections hold no fields (field-like lines in them are ignored). Form sections hold `- <name>: <value>` lines.
PROSE_SECTIONS=("Rules" "Procedure" "Recording")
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
checklist="run-date:b model:b locale:b backend:b case-kind:b run-by:b"
for item in answer-uncertainty missing-perspectives-notice progress limit-exhaustion non-judging-wording \
  no-preselected-verification automatic-question-reasons answer-locale korean-meaning sm-c2-affected-person; do
  checklist+=" $item.check:f $item.outcome:b $item.note:b"
  case $item in korean-meaning | sm-c2-affected-person) checklist+=" $item.confirmed-by:b" ;; esac
done
FIELDS[real-model-checklist]=$checklist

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
        else printf -- '- %s: %s\n' "$name" "$ph"; fi
      done
      printf '\n'
    done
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

  if ((fails)); then echo "self-test: $fails failure(s)" >&2; exit 1; fi
  echo "self-test: ok"
  exit 0
}

usage() { echo "usage: $0 [--file <path>] [--template] [--self-test]" >&2; exit 2; }

file=''
while (($# > 0)); do
  case $1 in
    --file) (($# >= 2)) || usage; file=$2; shift 2 ;;
    --template) shift ;;
    --self-test) self_test ;;
    *) usage ;;
  esac
done
if [[ -z $file ]]; then
  file=$(cd "$(dirname "${BASH_SOURCE[0]}")/../docs" && pwd)/pilot-evaluation.md
fi

check_file "$file"
if report; then
  echo "pilot evaluation: ok"
  exit 0
fi
exit 1
