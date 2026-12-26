#!/usr/bin/env bash
set -u
for _v in $(git rev-parse --local-env-vars); do unset "$_v"; done
here=$(cd "$(dirname "$0")" && pwd)
[ "${1:-}" = --record-gate ] || [ -n "${HAETTY_HEAVY_SLOT:-}" ] || exec "$(dirname "$0")/heavy.sh" --label "check-range.sh $*" -- bash "$0" "$@"
. "$here/../scripts/test-guard.sh"
[ "${1:-}" = --record-gate ] || haetty_guard_init HAETTY_TEST_TMP || exit 3
windows=1 test=1 keep=0 tip_only=0 range='' known_at='' fresh_rev='' record_gate='' accept_gate=0
while [ $# -gt 0 ]; do
  a=$1; shift
  case "$a" in
    --no-windows) windows=0 ;;
    --no-test) test=0 ;;
    --keep) keep=1 ;;
    --tip-only) tip_only=1 ;;
    --known-at) [ $# -gt 0 ] || { echo "check-range.sh: --known-at needs a commit" >&2; exit 2; }; known_at=$1; shift ;;
    --fresh) [ $# -gt 0 ] || { echo "check-range.sh: --fresh needs a commit" >&2; exit 2; }; fresh_rev=$1; shift ;;
    --accept-gate) accept_gate=1 ;;
    --record-gate) [ $# -gt 0 ] || { echo "check-range.sh: --record-gate needs a commit" >&2; exit 2; }; record_gate=$1; shift ;;
    -h|--help) printf '%s\n' 'usage: HAETTY_TEST_TMP=DIR tools/check-range.sh [--tip-only] [--known-at COMMIT] [--fresh COMMIT [--accept-gate]] RANGE    (e.g. origin/main..HEAD)' '       tools/check-range.sh --record-gate COMMIT    (what the gate does after a pass)' 'details: docs/code/tools.md'; exit 0 ;;
    *) range=$a ;;
  esac
done
[ -n "$range" ] || [ -n "$record_gate" ] || { echo "usage: check-range.sh [--no-windows] [--no-test] [--keep] [--tip-only] [--known-at COMMIT] [--fresh COMMIT [--accept-gate]] RANGE | --record-gate COMMIT" >&2; exit 2; }
top=$(git -C "$here" rev-parse --show-toplevel) || exit 2
export CARGO_TARGET_DIR=${HAETTY_CHECK_TARGET:-${CARGO_TARGET_DIR:-$top/haetty/target}}
. "$here/machine.sh"
command -v zig > /dev/null || { echo "check-range.sh: zig is not on PATH (libghostty-vt-sys needs it)" >&2; exit 2; }
command -v cargo > /dev/null || { echo "check-range.sh: cargo is not on PATH" >&2; exit 2; }
[ -z "$record_gate" ] && [ $windows = 1 ] && ! rustup target list --installed 2>/dev/null | grep -qx x86_64-pc-windows-gnu && {
  echo "note: x86_64-pc-windows-gnu not installed: Windows clippy skipped"; windows=0; }
commits=''
[ -n "$record_gate" ] || commits=$(git -C "$top" rev-list --reverse "$range" -- haetty) || exit 2
for _v in $(env | grep -oE '^(CLAUDE_CODE_[A-Z_]*|CLAUDECODE|CLAUDE_[A-Z_]*SESSION[A-Z_]*|CLAUDE_PID|HAETTY_SESSION_ID|HAETTY_INSTANCE)='); do
  unset "${_v%=}"
done
if [ -z "$record_gate" ] && [ -x /usr/bin/gnucat ] && [ "$(readlink -f "$(command -v cat)")" != /usr/bin/gnucat ]; then
  gnubin=$HAETTY_RUN/gnubin; mkdir -p "$gnubin"
  for _f in /usr/bin/gnu*; do _n=${_f#/usr/bin/gnu}; [ -n "$_n" ] && ln -sf "$_f" "$gnubin/$_n"; done
  export PATH=$gnubin:$PATH
  echo "note: GNU coreutils first on PATH ($gnubin), session markers removed"
fi
known_file=$here/known-gate-failures
if [ -n "$known_at" ]; then
  known_blob=$(git -C "$top" rev-parse --verify -q "$known_at^{commit}") || { echo "check-range.sh: --known-at: no commit $known_at" >&2; exit 2; }
  known_file=$HAETTY_RUN/known-gate-failures.at-$known_blob
  git -C "$here/.." show "$known_blob:./tools/known-gate-failures" > "$known_file" 2>/dev/null || { echo "check-range.sh: $known_at has no tools/known-gate-failures" >&2; exit 2; }
  echo "note: the known list is $known_at's own, not the one beside this script"
fi
if [ -f "$known_file" ]; then
  bad=$(grep -vE '^(#|$)' "$known_file" | awk -F'\t' '$1 !~ /^[0-9a-f]{40}$/ || $2 !~ /^(fmt|clippy-linux|clippy-windows|test|portability|test=[A-Za-z0-9_:]+)(,(fmt|clippy-linux|clippy-windows|test|portability|test=[A-Za-z0-9_:]+))*$/ || NF < 5')
  [ -z "$bad" ] || { echo "check-range.sh: malformed line(s) in $known_file:" >&2; echo "$bad" >&2; exit 2; }
fi
known_steps() { [ -f "$known_file" ] && awk -F'\t' -v c="$1" '!/^#/ && $1 == c { print $2 }' "$known_file" | paste -sd,; }
. "$here/known-gate-judge.sh"
known_fix() { awk -F'\t' -v c="$1" '!/^#/ && $1 == c { print substr($4, 1, 7) }' "$known_file"; }
[ -n "$record_gate" ] || [ -n "$commits" ] || { echo "no commit in $range changes haetty/"; exit 0; }
mapfile -t clist <<< "$commits"
total=${#clist[@]}
code_of() { git -C "$top" ls-tree -r "$1" -- haetty | grep -vE $'\t''haetty/(docs/|.*\.md$)' | sha1sum | cut -c1-12; }
where() {
  local w; w=$(echo "$1" | grep -E '^ *--> ' | sort -u | head -3 | sed 's/^ *--> //' | paste -sd' ')
  [ -n "$w" ] && echo "$w" || echo "$1" | grep -m1 -E '^(warning|error)' | cut -c1-120
}
code_fresh=
if [ -n "$fresh_rev" ]; then
  fresh_full=$(git -C "$top" rev-parse --verify -q "$fresh_rev^{commit}") || { echo "check-range.sh: --fresh: no commit $fresh_rev" >&2; exit 2; }
  code_fresh=$(code_of "$fresh_full")
fi
store=${HAETTY_CHECK_STORE:-$HAETTY_WORK/check-store}
result_version=1
use_store=1
store_tools=$(printf '%s\n' "$(rustc -V 2>&1 && echo ok)" "$(cargo -V 2>&1 && echo ok)" "$(zig version 2>&1 && echo ok)")
[ "$(printf '%s\n' "$store_tools" | grep -c '^ok$')" = 3 ] || { use_store=0; echo "note: a toolchain version could not be read: the result store is not used"; }
store_base=$(printf '%s\n' "$store_tools" "result-version=$result_version" "windows=$windows test=$test" "host=$(hostname)")
store_key() { printf '%s\ncode=%s\n' "$store_base" "$1" | sha256sum | cut -d' ' -f1; }
gate_base=$(printf '%s\n' "$store_tools" "result-version=$result_version" "windows=1 test=1" "host=$(hostname)")
gate_key() { printf '%s\ncode=%s\nkind=gate\n' "$gate_base" "$1" | sha256sum | cut -d' ' -f1; }
gate_max_age=86400
gate_load() {
  local f=$store/gate/$1 line n=0 hdr=0 key='' gc='' gd='' gt='' now
  [ -f "$f" ] && [ ! -L "$f" ] || return 1
  while IFS= read -r line; do
    n=$((n + 1))
    case "$n:$line" in
      1:"haetty-gate-pass 1") hdr=1 ;;
      2:key=*) key=${line#key=} ;;
      3:commit=*) gc=${line#commit=} ;;
      4:date=*) gd=${line#date=} ;;
      5:time=*) gt=${line#time=} ;;
      *) return 1 ;;
    esac
  done < "$f"
  [ "$n" = 5 ] && [ $hdr = 1 ] && [ "$key" = "$1" ] || return 1
  [[ "$gc" =~ ^[0-9a-f]{7,40}$ ]] && [[ "$gd" =~ ^[0-9]{4}-[0-9]{2}-[0-9]{2}$ ]] && [[ "$gt" =~ ^[0-9]{9,11}$ ]] || return 1
  now=$(date +%s)
  [ "$gt" -le "$now" ] && [ $((now - gt)) -lt $gate_max_age ] || return 1
  g_commit=$gc g_date=$gd g_hours=$(((now - gt) / 3600))
}
gate_save() {
  local tmp
  mkdir -p "$store/gate" 2> /dev/null && tmp=$(mktemp "$store/gate/.tmp.XXXXXX" 2> /dev/null) || return 1
  printf 'haetty-gate-pass 1\nkey=%s\ncommit=%s\ndate=%s\ntime=%s\n' "$1" "$2" "$(date +%F)" "$(date +%s)" > "$tmp" \
    && mv -f "$tmp" "$store/gate/$1" || { rm -f "$tmp"; return 1; }
}
if [ -n "$record_gate" ]; then
  gate_full=$(git -C "$top" rev-parse --verify -q "$record_gate^{commit}") || { echo "check-range.sh: --record-gate: no commit $record_gate" >&2; exit 2; }
  [ $use_store = 1 ] || { echo "check-range.sh: --record-gate: a toolchain version could not be read, no gate pass recorded" >&2; exit 1; }
  gate_code=$(code_of "$gate_full")
  gate_save "$(gate_key "$gate_code")" "$(git -C "$top" rev-parse --short=7 "$gate_full")" || { echo "check-range.sh: --record-gate: $store cannot be written" >&2; exit 1; }
  echo "gate pass recorded for $(git -C "$top" rev-parse --short=7 "$gate_full") (code state $gate_code)"
  exit 0
fi
store_load() {
  local f=$store/$1 line n=0 hdr=0 key='' sc='' sd='' steps=x broken=x failed=x
  [ -f "$f" ] && [ ! -L "$f" ] || return 1
  while IFS= read -r line; do
    n=$((n + 1))
    case "$n:$line" in
      1:"haetty-check-store 1") hdr=1 ;;
      2:key=*) key=${line#key=} ;;
      3:commit=*) sc=${line#commit=} ;;
      4:date=*) sd=${line#date=} ;;
      5:steps=*) steps=${line#steps=} ;;
      6:broken=*) broken=${line#broken=} ;;
      7:failed=*) failed=${line#failed=} ;;
      *) return 1 ;;
    esac
  done < "$f"
  [ "$n" = 7 ] && [ $hdr = 1 ] && [ "$key" = "$1" ] && [ -z "$steps" ] && [ "$broken" = 0 ] && [ -z "$failed" ] || return 1
  [[ "$sc" =~ ^[0-9a-f]{7,40}$ ]] && [[ "$sd" =~ ^[0-9]{4}-[0-9]{2}-[0-9]{2}$ ]] || return 1
  s_commit=$sc s_date=$sd
}
store_save() {
  local tmp
  [ $use_store = 1 ] || return 0
  mkdir -p "$store" 2>/dev/null && tmp=$(mktemp "$store/.tmp.XXXXXX" 2>/dev/null) || return 0
  printf 'haetty-check-store 1\nkey=%s\ncommit=%s\ndate=%s\nsteps=%s\nbroken=%s\nfailed=%s\n' "$1" "$2" "$(date +%F)" "$(echo $3)" "$4" "$(printf '%s\n' "$5" | paste -sd,)" > "$tmp" \
    && mv -f "$tmp" "$store/$1" || rm -f "$tmp"
}
declare -A M_seen=() M_steps=() M_failed=() M_broken=() M_why=() L_seen=() L_out=()
memo() { M_seen[$1]=1 M_steps[$1]=$2 M_failed[$1]=$3 M_broken[$1]=$4 M_why[$1]=$5; }
run_full() {
  local c=$1 short=$2 wt
  wt=$HAETTY_RUN/check-$short
  haetty_guard "$wt"
  git -C "$top" worktree add -q --detach "$wt" "$c" || { echo "$short  ERROR worktree"; exit 2; }
  cd "$wt/haetty" || exit 2
  why='' steps='' failed='' broken=0
  cargo fmt --all -- --check > "$wt.fmt.log" 2>&1 || { why="fmt: $(grep -m1 '^Diff in' "$wt.fmt.log" | cut -c1-90) (output: $wt.fmt.log)"; steps=fmt; }
  if grep -q 'check-test-portability' tools/check-range.sh && ! python3 -I tools/check-test-portability.py > "$wt.port.log" 2>&1; then
    why="${why:+$why; }portability: $(grep -m1 -v '^test portability' "$wt.port.log" | cut -c1-100)"; steps="$steps portability"
  fi
  find crates -name '*.rs' -exec touch {} +
  out=$(cargo clippy --all-targets 2>&1)
  if echo "$out" | grep -qE '^(warning|error)'; then
    echo "$out" > "$wt.clippy-linux.log"
    why="${why:+$why; }clippy linux: $(where "$out") (output: $wt.clippy-linux.log)"; steps="$steps clippy-linux"
  fi
  if [ $windows = 1 ]; then
    out=$(cargo clippy --all-targets --target x86_64-pc-windows-gnu 2>&1)
    if echo "$out" | grep -qE '^(warning|error)'; then
      echo "$out" > "$wt.clippy-windows.log"
      why="${why:+$why; }clippy windows: $(where "$out") (output: $wt.clippy-windows.log)"; steps="$steps clippy-windows"
    fi
  fi
  if [ $test = 1 ]; then
    out=$(cargo test --no-fail-fast 2>&1)
    if echo "$out" | grep -qE 'FAILED|panicked|^error(\[|:)' || ! echo "$out" | grep -q '^test result'; then
      failed=$(echo "$out" | sed -n 's/^test \(.*\) \.\.\. FAILED$/\1/p' | sort -u)
      { echo "$out" | grep -qE '^error(\[|: could not compile)' || ! echo "$out" | grep -q '^test result'; } && broken=1
      echo "$out" > "$wt.test.log"
      why="${why:+$why; }test: $(echo "$out" | grep -E '^test .* FAILED|^error' | head -3 | paste -sd' ' | cut -c1-160) (output: $wt.test.log)"
      steps="$steps test"
    fi
  fi
  cd "$top" || exit 2
  [ $keep = 1 ] || git -C "$top" worktree remove --force "$wt"
}
light_ready=0 light_wt=$HAETTY_RUN/light-wt light_id=$HAETTY_RUN/light-id
light_message() {
  local c=$1 mf=$HAETTY_RUN/light-message out
  [ -f "$here/stage/msg-check.sh" ] || { lnote="$lnote; message: skipped, no tools/stage/msg-check.sh"; return 0; }
  [ -d "$light_id/.git" ] || git init -q --initial-branch=light "$light_id" || return 0
  git -C "$top" log -1 --format=%B "$c" > "$mf"
  out=$(cd "$light_id" && env GIT_AUTHOR_NAME="$(git -C "$top" log -1 --format=%an "$c")" GIT_AUTHOR_EMAIL="$(git -C "$top" log -1 --format=%ae "$c")" \
    GIT_COMMITTER_NAME="$(git -C "$top" log -1 --format=%cn "$c")" GIT_COMMITTER_EMAIL="$(git -C "$top" log -1 --format=%ce "$c")" bash "$here/stage/msg-check.sh" "$mf" 2>&1) \
    && { lnote="message ok"; return 0; }
  lfail="message: $(printf '%s\n' "$out" | head -1 | sed 's/^NOT COMMITTED: //' | cut -c1-140)"
}
light_comments() {
  local c=$1 short=$2 code=$3 out
  if ! git -C "$top" cat-file -e "$c:haetty/tools/check-comments.sh" 2>/dev/null; then
    lnote="$lnote; comments: skipped, this commit is older than tools/check-comments.sh"; return 0
  fi
  if [ -z "${L_seen[$code]:-}" ]; then
    if [ $light_ready = 0 ]; then
      haetty_guard "$light_wt"
      git -C "$top" worktree add -q --detach "$light_wt" "$c" || { echo "$short  ERROR worktree"; exit 2; }
      light_ready=1
    fi
    git -C "$light_wt" checkout -q -f --detach "$c" || { echo "$short  ERROR checkout"; exit 2; }
    if out=$(bash "$light_wt/haetty/tools/check-comments.sh" 2>&1); then L_out[$code]=''; else
      echo "$out" > "$HAETTY_RUN/check-$short.comments.log"
      L_out[$code]="comments: $(printf '%s\n' "$out" | grep -m1 -E '^comments: [0-9]+ lines' | sed -E 's/^comments: ([0-9]+ lines).*/\1/') (output: $HAETTY_RUN/check-$short.comments.log)"
    fi
    L_seen[$code]=1
  fi
  if [ -n "${L_out[$code]}" ]; then lfail="${lfail:+$lfail; }${L_out[$code]}"; else lnote="$lnote; comments ok"; fi
}
light_checks() {
  lfail='' lnote=''
  light_message "$1"
  light_comments "$1" "$2" "$3"
}
light_protected() {
  local out
  if [ ! -f "$here/check-protected.sh" ]; then lnote="$lnote; protected area: skipped, no tools/check-protected.sh"; return 0; fi
  if out=$(cd "$here/.." && bash "$here/check-protected.sh" "$1" 2>&1); then lnote="$lnote; $out"; else lfail="${lfail:+$lfail; }$(printf '%s\n' "$out" | head -1 | cut -c1-200)"; fi
}
judge() {
  local listed
  listed=$(known_steps "$1")
  unlisted=''
  if [ -z "$steps" ]; then
    verdict=PASS result="PASS$same${listed:+ (listed in known-gate-failures, passes now)}"
  else
    unlisted=$(known_unlisted "$listed" "$steps" "$failed" "$broken" | xargs)
    if [ -n "$listed" ] && [ -z "$unlisted" ]; then
      verdict=KNOWN result="KNOWN — $why$same (known-gate-failures; fixed in $(known_fix "$1"))"
    else
      verdict=FAIL result="FAIL — $why$same${listed:+ (listed for $listed only; also failing:$unlisted)}"
    fi
  fi
}
probes=0 probed=()
probe() {
  local i=$1 c code short subj how key unl
  c=${clist[$((i - 1))]}
  short=$(git -C "$top" rev-parse --short=7 "$c")
  subj=$(git -C "$top" log -1 --format=%s "$c" | cut -c1-60)
  code=$(code_of "$c")
  probes=$((probes + 1))
  if [ -n "${M_seen[$code]:-}" ]; then
    how="same code state as an earlier result"
  else
    key=''
    [ $use_store = 1 ] && key=$(store_key "$code")
    if [ -n "$key" ] && [ "$code" != "$code_fresh" ] && store_load "$key"; then
      memo "$code" '' '' 0 ''
      how="stored: checked $s_date as $s_commit"
    else
      run_full "$c" "$short"
      memo "$code" "$steps" "$failed" "$broken" "$why"
      [ -z "$key" ] || store_save "$key" "$short" "$steps" "$broken" "$failed"
      how=built
    fi
  fi
  unl=$(known_unlisted "$(known_steps "$c")" "${M_steps[$code]}" "${M_failed[$code]}" "${M_broken[$code]}")
  case " $unl " in *" $bis_step "*) probed[$i]=bad ;; *) probed[$i]=ok ;; esac
  printf 'probe %d  %s  %-60s %s (%s)\n' "$probes" "$short" "$subj" "${probed[$i]}" "$how"
}
bisect() {
  local lo=1 hi=$total mid v=1 budget=3 culprit short subj
  while [ $v -lt $total ]; do v=$((v * 2)); budget=$((budget + 1)); done
  echo "bisect: the tip fails step $bis_step; the full checks find the first commit of the range that fails it (at most $budget probes)"
  if [ $total = 1 ]; then echo "bisect: the range has one commit: it is the tip"; return 0; fi
  probe 1
  if [ "${probed[1]}" = bad ]; then
    echo "bisect: FIRST FAILING: ${clist[0]:0:7}, the first commit of the range: it fails $bis_step already (it may have failed before the range began)"
    return 0
  fi
  while [ $((hi - lo)) -gt 1 ]; do
    [ $probes -lt $budget ] || { echo "bisect: probe budget ($budget) used up: the first failing commit lies between ${clist[$((lo - 1))]:0:7} (passes) and ${clist[$((hi - 1))]:0:7} (fails)"; return 0; }
    mid=$(((lo + hi) / 2))
    probe "$mid"
    if [ "${probed[$mid]}" = bad ]; then hi=$mid; else lo=$mid; fi
  done
  culprit=$hi
  if [ $culprit -lt $((total - 1)) ] && [ -z "${probed[$((culprit + 1))]:-}" ]; then probe $((culprit + 1)); fi
  short=${clist[$((culprit - 1))]:0:7}
  subj=$(git -C "$top" log -1 --format=%s "${clist[$((culprit - 1))]}" | cut -c1-70)
  if [ $culprit -lt $((total - 1)) ] && [ "${probed[$((culprit + 1))]}" = ok ]; then
    echo "bisect: NOT MONOTONIC: $bis_step fails at $short, passes at the next commit ${clist[$culprit]:0:7} and fails at the tip: it was fixed and broke again, or it is flaky. $short is the first commit that failed in this search, not necessarily the cause; build the commits between $short and the tip, or run the tip again"
    return 0
  fi
  echo "bisect: FIRST FAILING for $bis_step: $short  $subj (passes at ${clist[$((lo - 1))]:0:7}, fails from there to the tip as far as the probes show)"
}
fails=0 knowns=0 reused=0 built=0 lights=0 sames=0 gated=0 n=0 last_code='' last_result='' last_commit='' last_steps='' last_failed='' last_broken=0
tip=${clist[$((total - 1))]}
tip_code=''
[ $tip_only = 1 ] && tip_code=$(code_of "$tip")
bis_step=''
for c in $commits; do
  n=$((n + 1))
  short=$(git -C "$top" rev-parse --short=7 "$c")
  subj=$(git -C "$top" log -1 --format=%s "$c" | cut -c1-70)
  code=$(code_of "$c")
  mode=full lfail='' lnote=''
  [ $tip_only = 1 ] && [ $n -lt $total ] && { mode=light; light_checks "$c" "$short" "$code"; }
  light_protected "$c"
  run=0 kind=built
  if [ "$code" = "$last_code" ]; then
    why=$last_result steps=$last_steps failed=$last_failed broken=$last_broken same=" (same code as $last_commit)" kind=same
  else
    same='' key=''
    [ $use_store = 1 ] && key=$(store_key "$code")
    if [ -n "$key" ] && [ "$code" != "$code_fresh" ] && [ "$code" != "$tip_code" ] && store_load "$key"; then
      kind=stored
      why='' steps='' failed='' broken=0 same=" (stored: checked $s_date as $s_commit)"
      last_code=$code last_result='' last_commit=$short last_steps='' last_failed='' last_broken=0
      memo "$code" '' '' 0 ''
    elif [ $accept_gate = 1 ] && [ -n "$key" ] && [ $windows = 1 ] && [ $test = 1 ] && { [ "$code" = "$code_fresh" ] || [ "$code" = "$tip_code" ]; } && gate_load "$(gate_key "$code")"; then
      kind=gate
      why='' steps='' failed='' broken=0 same=" (gate pass: checked $g_date as $g_commit, $g_hours h old)"
      last_code=$code last_result='' last_commit=$short last_steps='' last_failed='' last_broken=0
      memo "$code" '' '' 0 ''
    elif [ $mode = light ]; then
      kind=light why='' steps='' failed='' broken=0
      last_code=''
    else
      run=1
    fi
  fi
  if [ $run = 1 ]; then
    run_full "$c" "$short"
    last_code=$code last_result=$why last_commit=$short last_steps=$steps last_failed=$failed last_broken=$broken
    memo "$code" "$steps" "$failed" "$broken" "$why"
    [ -z "$key" ] || store_save "$key" "$short" "$steps" "$broken" "$failed"
  fi
  if [ $kind = light ]; then
    unlisted=''
    if [ -n "$lfail" ]; then verdict=FAIL result="FAIL — $lfail (light checks only)"; else verdict=LIGHT result="LIGHT (${lnote#; })"; fi
  else
    judge "$c"
    if [ -n "$lfail" ]; then verdict=FAIL result="FAIL — $lfail${why:+; $why}$same"; fi
  fi
  case $verdict in FAIL) fails=$((fails + 1)) ;; KNOWN) knowns=$((knowns + 1)) ;; esac
  case $kind in built) built=$((built + 1)) ;; stored) reused=$((reused + 1)) ;; gate) gated=$((gated + 1)) ;; same) sames=$((sames + 1)) ;; light) lights=$((lights + 1)) ;; esac
  printf '%s  %-72s %s\n' "$short" "$subj" "$result"
  [ $tip_only = 1 ] && [ $n = $total ] && [ "$verdict" = FAIL ] && bis_step=${unlisted%% *}
done
[ -z "$bis_step" ] || bisect
git -C "$top" worktree prune
[ $light_ready = 0 ] || git -C "$top" worktree remove --force "$light_wt"
changed=$(git -C "$top" log --format=%h "$range" -- haetty/tools/known-gate-failures | paste -sd' ')
[ -z "$changed" ] || echo "NOTE: tools/known-gate-failures changed in this range ($changed): every new entry needs the user's approval (CLAUDE.md)"
echo "TOTAL check-range $range: $n commit(s) changing haetty/, $fails failing, $knowns known, $reused from the store,$([ $gated = 0 ] || echo " $gated from the gate pass,") $built built, $lights light only, $sames same code as the one before$([ $probes = 0 ] || echo ", $probes bisection probe(s)")"
[ $fails -gt 125 ] && fails=125
exit $fails
