#!/usr/bin/env bash
# Aggregate measurements of the operator's sample of pilot materials, for the OQ-5 decision (ticket 13.16,
# docs/pilot-envelope-run.md). Offline: needs only bash, coreutils, awk and find.
#
# usage: scripts/measure-pilot-sample.sh <sample-directory>
#        scripts/measure-pilot-sample.sh --self-test
#
# It prints numbers only: file counts, bytes and, for text-like files, characters. It never prints a file name, a path
# below the root, file content or a hash of content. A name is used only to choose a class from its last extension, and
# only the allow-listed extensions below are printed (any other extension is counted as `other`, so a name can never
# leak through an extension). The sample directory is only read: nothing is written into it, uploaded or followed
# outside it. A symbolic link is never followed; the run refuses when one points outside the root (the count only is
# printed) and skips the ones that stay inside (the target is counted as the file it is).
#
# Output is one banner line, then one `key: value` line per number. Percentiles use the nearest-rank rule on the
# ascending sizes: the p-th percentile is the value at rank ceil(p * n / 100). The sample must not change while it runs.
#
# Characters are Unicode scalar values (the unit the AI context input budget counts, README "AI session configuration")
# computed as the bytes that are not UTF-8 continuation bytes; for text that is not valid UTF-8 the figure is approximate.
#
# Exit: 0 ok; 1 the sample is empty, unreadable or holds a symlink that escapes the root; 2 usage error.
set -euo pipefail

CLASS_PDF=pdf
CLASS_DOCX=docx
CLASS_IMAGE=image
CLASS_TEXT=text
CLASS_OTHER=other
# Extensions that are printed one by one, in this order; every other extension (or none) is `other`.
PRINTED_EXTENSIONS=(pdf docx png jpg jpeg gif webp txt md markdown csv tsv json yaml yml log xml html htm rst)

# classify <extension>: prints "<extension-or-other> <class>".
classify() {
  case $1 in
    pdf) echo "pdf $CLASS_PDF" ;;
    docx) echo "docx $CLASS_DOCX" ;;
    png | jpg | jpeg | gif | webp) echo "$1 $CLASS_IMAGE" ;;
    txt | md | markdown | csv | tsv | json | yaml | yml | log | xml | html | htm | rst) echo "$1 $CLASS_TEXT" ;;
    *) echo "other $CLASS_OTHER" ;;
  esac
}

# stats: reads numbers (one per line) and prints `<count> <total> <p50> <p90> <p99> <max>` (zeros when none).
stats() {
  sort -n | awk '
    NF { a[++n] = $1; s += $1 }
    function rank(p,   r) { r = int((p * n + 99) / 100); return (r < 1 ? 1 : r) }
    END {
      if (n == 0) { print "0 0 0 0 0 0"; exit }
      printf "%d %.0f %.0f %.0f %.0f %.0f\n", n, s, a[rank(50)], a[rank(90)], a[rank(99)], a[n]
    }'
}

# print_stats <prefix> <unit> <numbers-file>: five lines `<prefix>-total`, `-p50`, `-p90`, `-p99`, `-max` for <unit>.
print_stats() {
  local count total p50 p90 p99 max
  read -r count total p50 p90 p99 max < <(stats < "$3")
  echo "$1.$2-total: $total"
  echo "$1.$2-p50: $p50"
  echo "$1.$2-p90: $p90"
  echo "$1.$2-p99: $p99"
  echo "$1.$2-max: $max"
}

fail() {
  echo "measure-pilot-sample: $1" >&2
  exit 1
}

measure() {
  local dir=$1 root tmpbase list rec size path name ext class chars escaping=0 inside=0 link target
  [[ -d $dir && -r $dir && -x $dir ]] || fail "the sample directory is not a readable directory"
  root=$(cd -P -- "$dir" > /dev/null && pwd -P) || fail "the sample directory is not readable"
  # The temporary directory is chosen, in its physical form, before anything is created: never inside the sample.
  tmpbase=$(cd -P -- "${TMPDIR:-/tmp}" > /dev/null && pwd -P) || fail "the temporary directory is not usable"
  [[ $root != / ]] || fail "the file system root is not a sample"
  case $tmpbase/ in "$root"/*) fail "the temporary directory is inside the sample directory (set TMPDIR elsewhere)" ;; esac
  tmp=$(mktemp -d "$tmpbase/measure-pilot-sample.XXXXXX") || fail "cannot create a temporary directory"
  trap 'rm -rf -- "$tmp"' EXIT

  # Symbolic links: counted, never followed.
  while IFS= read -r -d '' link; do
    target=$(readlink -f -- "$link" 2> /dev/null) || target=
    case $target/ in
      "$root"/*) inside=$((inside + 1)) ;;
      *) escaping=$((escaping + 1)) ;;
    esac
  done < <(find "$root" -type l -print0 2> /dev/null)
  ((escaping == 0)) || fail "$escaping symbolic link(s) in the sample point outside it (or nowhere); remove them and run again"

  # Regular files: `<size> <path>` NUL-terminated. A failing find means an unreadable directory.
  list=$tmp/list
  find "$root" -type f -printf '%s %p\0' > "$list" 2> /dev/null || fail "a directory in the sample could not be read"

  : > "$tmp/rows"
  while IFS= read -r -d '' rec; do
    size=${rec%% *}
    path=${rec#* }
    # The sample must stay unchanged while it is measured: a regular file that became a link is refused.
    [[ -f $path && -r $path && ! -L $path ]] || fail "a file in the sample could not be read (or changed while it was measured)"
    name=${path##*/}
    ext=
    if [[ $name == ?*.* ]]; then ext=${name##*.}; ext=${ext,,}; fi
    read -r ext class < <(classify "$ext")
    chars=-
    if [[ $class == "$CLASS_TEXT" ]]; then
      # The brace group keeps bash's own redirect error, which would name the file, off the terminal.
      chars=$({ LC_ALL=C tr -d '\200-\277' < "$path" | wc -c; } 2> /dev/null) || fail "a file in the sample could not be read"
      chars=${chars//[[:space:]]/}
    fi
    printf '%s\t%s\t%s\t%s\n' "$ext" "$class" "$size" "$chars" >> "$tmp/rows"
  done < "$list"

  [[ -s $tmp/rows ]] || fail "the sample holds no regular files"

  local count
  count=$(wc -l < "$tmp/rows")
  count=${count//[[:space:]]/}
  echo "measure-pilot-sample: aggregate numbers only (no names, paths, content or hashes)"
  echo "files: $count"
  awk -F'\t' '$3 == 0 { n++ } END { print "empty-files: " n + 0 }' "$tmp/rows"
  echo "symlinks-skipped: $inside"

  cut -f3 "$tmp/rows" > "$tmp/all"
  print_stats all bytes "$tmp/all"

  local e c n
  for e in "${PRINTED_EXTENSIONS[@]}" other; do
    n=$(awk -F'\t' -v e="$e" '$1 == e { n++ } END { print n + 0 }' "$tmp/rows")
    if ((n > 0)); then echo "extension.$e: $n"; fi
  done

  for c in "$CLASS_PDF" "$CLASS_DOCX" "$CLASS_IMAGE" "$CLASS_TEXT" "$CLASS_OTHER"; do
    n=$(awk -F'\t' -v c="$c" '$2 == c { n++ } END { print n + 0 }' "$tmp/rows")
    ((n > 0)) || continue
    echo "class.$c.files: $n"
    awk -F'\t' -v c="$c" '$2 == c { print $3 }' "$tmp/rows" > "$tmp/class"
    print_stats "class.$c" bytes "$tmp/class"
    if [[ $c == "$CLASS_TEXT" ]]; then
      awk -F'\t' '$2 == "text" { print $4 }' "$tmp/rows" > "$tmp/chars"
      print_stats "class.text" chars "$tmp/chars"
    fi
  done
}

# --- self-test -------------------------------------------------------------------------------------------------------

self_test() {
  local out rc fails=0 script before after
  script=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd -P)/$(basename "${BASH_SOURCE[0]}")
  dir=$(mktemp -d) || exit 1
  trap 'rm -rf -- "$dir"' EXIT

  expect() { # expect <label> <pattern> <text>
    if ! grep -Eq -- "$2" <<< "$3"; then
      echo "self-test FAIL: $1: output lacks /$2/" >&2
      fails=$((fails + 1))
    fi
  }
  refuse() { # refuse <label> <pattern> <text>
    if grep -Eq -- "$2" <<< "$3"; then
      echo "self-test FAIL: $1: output holds /$2/" >&2
      fails=$((fails + 1))
    fi
  }

  # Ten PDFs of 100..1000 bytes in a nested directory whose name has a space, plus tricky names.
  local s i
  mkdir -p "$dir/sample/nested dir/sub"
  for i in 1 2 3 4 5 6 7 8 9 10; do
    s=$((i * 100))
    head -c "$s" /dev/zero > "$dir/sample/nested dir/doc-$i-SECRETNAME.pdf"
  done
  printf 'h\xc3\xa9llo SECRETCONTENT\n' > "$dir/sample/note with space.TXT"  # 20 characters (21 bytes) with the newline
  printf 'abc' > "$dir/sample/$(printf 'line\nbreak').md"                                   # a newline in the name
  : > "$dir/sample/nested dir/sub/empty.weird-ext-LEAK"
  head -c 5000 /dev/zero > "$dir/sample/photo.JPG"
  ln -s "nested dir/sub" "$dir/sample/inside-link"
  before=$(cd "$dir/sample" && find . -printf '%p %s %T@\n' | sort)

  rc=0
  out=$("$script" "$dir/sample" 2>&1) || rc=$?
  [[ $rc == 0 ]] || { echo "self-test FAIL: sample run exited $rc: $out" >&2; fails=$((fails + 1)); }
  expect files '^files: 14$' "$out"
  expect empty '^empty-files: 1$' "$out"
  expect links '^symlinks-skipped: 1$' "$out"
  expect all-total '^all\.bytes-total: 10524$' "$out"
  refuse leak-name 'SECRETNAME|SECRETCONTENT|LEAK|nested|space|break|inside-link|photo' "$out"
  expect ext-pdf '^extension\.pdf: 10$' "$out"
  expect ext-txt '^extension\.txt: 1$' "$out"
  expect ext-md '^extension\.md: 1$' "$out"
  expect ext-jpg '^extension\.jpg: 1$' "$out"
  expect ext-other '^extension\.other: 1$' "$out"
  expect pdf-files '^class\.pdf\.files: 10$' "$out"
  expect pdf-total '^class\.pdf\.bytes-total: 5500$' "$out"
  expect pdf-p50 '^class\.pdf\.bytes-p50: 500$' "$out"
  expect pdf-p90 '^class\.pdf\.bytes-p90: 900$' "$out"
  expect pdf-p99 '^class\.pdf\.bytes-p99: 1000$' "$out"
  expect pdf-max '^class\.pdf\.bytes-max: 1000$' "$out"
  expect image-max '^class\.image\.bytes-max: 5000$' "$out"
  expect text-files '^class\.text\.files: 2$' "$out"
  expect text-chars-total '^class\.text\.chars-total: 23$' "$out" # 20 + 3
  expect text-chars-max '^class\.text\.chars-max: 20$' "$out"
  after=$(cd "$dir/sample" && find . -printf '%p %s %T@\n' | sort)
  [[ $before == "$after" ]] || { echo "self-test FAIL: the sample directory changed" >&2; fails=$((fails + 1)); }

  # A symlink that escapes the root is refused, without a name.
  mkdir -p "$dir/escape"
  printf 'x' > "$dir/outside-SECRETTARGET.txt"
  cp -a "$dir/sample/photo.JPG" "$dir/escape/photo.jpg"
  ln -s "$dir/outside-SECRETTARGET.txt" "$dir/escape/out-link"
  rc=0
  out=$("$script" "$dir/escape" 2>&1) || rc=$?
  [[ $rc == 1 ]] || { echo "self-test FAIL: an escaping symlink exited $rc, wanted 1" >&2; fails=$((fails + 1)); }
  expect escape-msg 'symbolic link' "$out"
  refuse escape-leak 'SECRETTARGET|out-link' "$out"

  # A temporary directory inside the sample (also through a symbolic link) is refused before anything is created.
  mkdir -p "$dir/tmp-in"
  ln -s "$dir/sample" "$dir/tmp-in/via-link"
  rc=0
  out=$(TMPDIR="$dir/tmp-in/via-link" "$script" "$dir/sample" 2>&1) || rc=$?
  [[ $rc == 1 ]] || { echo "self-test FAIL: a TMPDIR inside the sample exited $rc, wanted 1" >&2; fails=$((fails + 1)); }
  expect tmp-msg 'temporary directory' "$out"
  after=$(cd "$dir/sample" && find . -printf '%p %s %T@\n' | sort)
  [[ $before == "$after" ]] || { echo "self-test FAIL: a TMPDIR inside the sample changed it" >&2; fails=$((fails + 1)); }

  # An empty directory, a missing directory and a directory with only a subdirectory are refused.
  mkdir -p "$dir/empty/only-subdir"
  rc=0
  out=$("$script" "$dir/empty" 2>&1) || rc=$?
  [[ $rc == 1 ]] || { echo "self-test FAIL: an empty sample exited $rc, wanted 1" >&2; fails=$((fails + 1)); }
  expect empty-msg 'no regular files' "$out"
  rc=0
  out=$("$script" "$dir/missing" 2>&1) || rc=$?
  [[ $rc == 1 ]] || { echo "self-test FAIL: a missing directory exited $rc, wanted 1" >&2; fails=$((fails + 1)); }
  rc=0
  "$script" > /dev/null 2>&1 || rc=$?
  [[ $rc == 2 ]] || { echo "self-test FAIL: no argument exited $rc, wanted 2" >&2; fails=$((fails + 1)); }

  # An unreadable subdirectory is refused (skipped when the user can read it anyway, for example as root).
  mkdir -p "$dir/locked/closed"
  printf 'x' > "$dir/locked/closed/f.txt"
  chmod 000 "$dir/locked/closed"
  if [[ ! -r $dir/locked/closed ]]; then
    rc=0
    out=$("$script" "$dir/locked" 2>&1) || rc=$?
    [[ $rc == 1 ]] || { echo "self-test FAIL: an unreadable directory exited $rc, wanted 1" >&2; fails=$((fails + 1)); }
    refuse locked-leak 'closed' "$out"
  fi
  chmod 755 "$dir/locked/closed"

  if ((fails > 0)); then echo "measure-pilot-sample self-test: $fails check(s) failed" >&2; exit 1; fi
  echo "measure-pilot-sample self-test ok"
}

case ${1:-} in
  --self-test) [[ $# == 1 ]] || { echo "usage: $0 <sample-directory> | --self-test" >&2; exit 2; }; self_test ;;
  '' | -*) echo "usage: $0 <sample-directory> | --self-test" >&2; exit 2 ;;
  *) [[ $# == 1 ]] || { echo "usage: $0 <sample-directory> | --self-test" >&2; exit 2; }; measure "$1" ;;
esac
