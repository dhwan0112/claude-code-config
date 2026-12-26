#!/usr/bin/env bash
here=$(cd "$(dirname "$0")" && pwd)
. "$here/../scripts/test-guard.sh"; haetty_guard_init HAETTY_TEST_TMP || exit 3
export HAETTY_HEAVY_DIR=$HAETTY_RUN/heavy HAETTY_HEAVY_SLOTS=2
unset HAETTY_HEAVY_SLOT HAETTY_PROJ
for v in $(git rev-parse --local-env-vars); do unset "$v"; done
foreign_setup() {
  sleep 600 & fpid=$!
  fdir=$HAETTY_TEST_TMP/haetty-run.foreign-$$
  mkdir -p "$fdir/check-0000000" && echo $fpid > "$fdir/.owner" && echo keep > "$fdir/check-0000000/marker"
  dec=$HAETTY_RUN/decoy
  git init -q "$dec"
  ( cd "$dec" && echo a > a && git add a && git -c user.name=t -c user.email=t@t -c commit.gpgsign=false commit -q -m d && git worktree add -q --detach "$HAETTY_RUN/decoy-wt" )
  decoy_sig=$(git -C "$dec" worktree list --porcelain | md5sum)$(git -C "$dec" rev-parse HEAD)$(git -C "$dec" status --porcelain | md5sum)
}
foreign_intact() {
  local sig
  sig=$(git -C "$dec" worktree list --porcelain | md5sum)$(git -C "$dec" rev-parse HEAD)$(git -C "$dec" status --porcelain | md5sum)
  [ -f "$fdir/check-0000000/marker" ] && [ -d "$HAETTY_RUN/decoy-wt" ] && [ "$sig" = "$decoy_sig" ] && echo 1 || echo 0
}
foreign_end() { kill "$fpid" 2>/dev/null; haetty_reap 5 "$fpid"; rm -rf "${fdir:?}"; }
foreign_setup
pass=0 fail=0
ok() { if [ "$1" = 1 ]; then pass=$((pass + 1)); echo "PASS $2"; else fail=$((fail + 1)); echo "FAIL $2"; fi; }
t() { [ "$@" ] && echo 1 || echo 0; }

G="git -c user.name=t -c user.email=t@t -c commit.gpgsign=false"
rp=$HAETTY_RUN/rp
mkdir -p "$rp/haetty" && cp -r "$here" "$rp/haetty/tools" && rm -rf "$rp/haetty/tools/__pycache__"
( cd "$rp" && git init -q . && git add -A && $G commit -q -m c1 )
c1=$(git -C "$rp" rev-parse HEAD)
printf '%s\t%s\t%s\t%s\t%s\n' "$(printf '%040d' 7)" "test=a_listed_test" cause fixed approved >> "$rp/haetty/tools/known-gate-failures"
( cd "$rp" && git add -A && $G commit -q -m c2 )
c2=$(git -C "$rp" rev-parse HEAD)
G2="$HAETTY_RUN/fake-step2"
cat > "$G2" <<EOF
#!/usr/bin/env bash
echo "\$1 \$PWD" >> "$HAETTY_RUN/seen2"
[ "\$1" = check-range ] && echo "\$*" >> "$HAETTY_RUN/cr-args"
exit 0
EOF
chmod 755 "$G2"
git -C "$rp" checkout -q "$c2"
CC=$rp/haetty/tools/candidate-check.sh

F=$HAETTY_RUN/fake-step
cat > "$F.src" <<EOF
#!/usr/bin/env bash
"$here/heavy.sh" --status > /dev/null
echo "\$1 \$?" >> "$HAETTY_RUN/seen"
echo "\$*" >> "$HAETTY_RUN/step-args"
[ "\$1" = run-all ] && [ -e "$HAETTY_RUN/reuse-run-all" ] && echo "run-all: reused the pass of 2026-12-27 at abcdef123456 (same code state 0123456789ab, same machine and toolchain, run-all-default); nothing ran"
[ "\$1" = run-all ] && sleep 4
[ "\$1" = release ] && [ -e "$HAETTY_RUN/make-archive" ] && { mkdir -p "\${@: -1}"; : > "\${@: -1}/haetty-9.9.9-x86_64-linux.tar.gz"; : > "\${@: -1}/haetty-9.9.9-x86_64-windows.zip"; }
[ "\$1" = release ] && [ -e "$HAETTY_RUN/fail-release" ] && exit 1
[ "\$1" = install ] && echo "\$*" >> "$HAETTY_RUN/install-args"
[ "\$1" = soak-native ] && [ -e "$HAETTY_RUN/fail-native" ] && exit 1
exit 0
EOF
install -m 755 "$F.src" "$F"

CANDIDATE_CHECK_STEPS=$F bash "$CC" haetty-v0.0.0 HEAD "$HAETTY_RUN/c1" > "$HAETTY_RUN/c1.out" 2>&1 &
C=$!
for ((i = 0; i < 100; i++)); do grep -q "^run-all" "$HAETTY_RUN/seen" 2>/dev/null && break; sleep 0.1; done
t0=$(date +%s)
"$here/heavy.sh" --label beside -- true 2> /dev/null
beside=$(( $(date +%s) - t0 ))
haetty_reap 60 $C; rc=$?
order=$(cut -d' ' -f1 "$HAETTY_RUN/seen" | paste -sd' ')
ok "$(t "$order" = "run-all soak-ghostty soak-native soak-verdict release install check-range")" "steps in order, check-range last: $order"
ok "$(t "$(cut -d' ' -f2 "$HAETTY_RUN/seen" | sort -u | paste -sd' ')" = 2)" "every step ran with both heavy slots held"
ok "$(t "$beside" -ge 3)" "a job started during run-all waited for the check to end (${beside} s)"
ok "$(t $rc = 0 -a "$(tail -1 "$HAETTY_RUN/c1/steps.txt")" = "CANDIDATE HEAD: PASS")" "exit 0 and PASS: $(tail -1 "$HAETTY_RUN/c1/steps.txt")"
"$here/heavy.sh" --status > /dev/null; ok "$(t $? = 0)" "both slots free afterwards"

ok "$(t "$(grep -c 'E2E_REUSE_PASS=same-day' "$HAETTY_RUN/step-args")" = 3 -a "$(grep -E '^(run-all|soak-ghostty|soak-native) ' "$HAETTY_RUN/step-args" | grep -c 'E2E_REUSE_PASS=same-day')" = 3)" "run-all and both soaks are asked to reuse a same-day pass; no other step is"
ok "$(t "$(grep -c 'E2E_ENGINE=ghostty E2E_REUSE_PASS=same-day' "$HAETTY_RUN/step-args")" = 1 -a "$(grep -c 'E2E_ENGINE=native E2E_REUSE_PASS=same-day' "$HAETTY_RUN/step-args")" = 1)" "each soak keeps its engine beside the reuse variable"
ok "$(t "$(grep -c ': reused the pass of ' "$HAETTY_RUN/c1/steps.txt")" = 0)" "a run that reused nothing says nothing about reuse in steps.txt"
: > "$HAETTY_RUN/reuse-run-all"
CANDIDATE_CHECK_STEPS=$F bash "$CC" haetty-v0.0.0 HEAD "$HAETTY_RUN/c1r" > "$HAETTY_RUN/c1r.out" 2>&1
rc=$?
ok "$(t $rc = 0 -a "$(grep -c '^   run-all: reused the pass of 2026-12-27 at abcdef123456' "$HAETTY_RUN/c1r/steps.txt")" = 1)" "a reused step is named in steps.txt with the pass it took (rc $rc)"
rm -f "$HAETTY_RUN/reuse-run-all"
ok "$(t "$(head -n 1 "$HAETTY_RUN/install-args" | sed 's/ *$//')" = "install bash tools/test-install-stable.sh haetty-v0.0.0 HEAD")" "no archive from the release dry run: the install self-test gets two references and builds itself"
ok "$(t "$(grep -n '^== release ' "$HAETTY_RUN/c1/steps.txt" | head -1 | cut -d: -f1)" -lt "$(grep -n '^== install ' "$HAETTY_RUN/c1/steps.txt" | head -1 | cut -d: -f1)")" "the release dry run is logged before the install step"
rm -f "$HAETTY_RUN/install-args"; : > "$HAETTY_RUN/make-archive"
CANDIDATE_CHECK_STEPS=$F bash "$CC" haetty-v0.0.0 HEAD "$HAETTY_RUN/c1b" > "$HAETTY_RUN/c1b.out" 2>&1
rc=$?
ok "$(t $rc = 0 -a "$(awk '{print $NF}' "$HAETTY_RUN/install-args")" = "$HAETTY_RUN/c1b/release/haetty-9.9.9-x86_64-linux.tar.gz")" "the archive the release dry run made is handed to the install self-test as its third argument (rc $rc)"
ok "$(t "$(grep -c "^== install from the release dry run's archive: haetty-9.9.9-x86_64-linux.tar.gz" "$HAETTY_RUN/c1b/steps.txt")" = 1)" "steps.txt says the install used the archive"
rm -f "$HAETTY_RUN/install-args"; : > "$HAETTY_RUN/fail-release"
CANDIDATE_CHECK_STEPS=$F bash "$CC" haetty-v0.0.0 HEAD "$HAETTY_RUN/c1c" > "$HAETTY_RUN/c1c.out" 2>&1
rc=$?
ok "$(t $rc = 1 -a "$(tail -1 "$HAETTY_RUN/c1c/steps.txt")" = "CANDIDATE HEAD: FAIL: release" -a "$(sed 's/ *$//' "$HAETTY_RUN/install-args" | awk '{print NF}')" = 5)" "a failing release dry run: its archive is not used, the install step builds itself and still runs (rc $rc)"
ok "$(t "$(grep -c '^== install builds ' "$HAETTY_RUN/c1c/steps.txt")" = 1)" "steps.txt says the install builds itself"
rm -f "$HAETTY_RUN/make-archive" "$HAETTY_RUN/fail-release" "$HAETTY_RUN/install-args" "$HAETTY_RUN/seen"
rm -f "$HAETTY_RUN/seen"; : > "$HAETTY_RUN/fail-native"
CANDIDATE_CHECK_STEPS=$F bash "$CC" haetty-v0.0.0 HEAD "$HAETTY_RUN/c2" > "$HAETTY_RUN/c2.out" 2>&1
rc=$?
ok "$(t $rc = 1 -a "$(tail -1 "$HAETTY_RUN/c2/steps.txt")" = "CANDIDATE HEAD: FAIL: soak-native")" "a failing step: exit $rc, $(tail -1 "$HAETTY_RUN/c2/steps.txt")"
ok "$(t "$(wc -l < "$HAETTY_RUN/seen")" = 7)" "the steps after a failure still run (their logs are evidence)"
mkdir -p "$HAETTY_RUN/work/elsewhere"; echo "$HAETTY_RUN/work/elsewhere" > "$HAETTY_RUN/work/current-wt"

git -C "$rp" checkout -q "$c1"
CANDIDATE_CHECK_STEPS=$G2 HAETTY_WORK=$HAETTY_RUN/work bash "$rp/haetty/tools/candidate-check.sh" haetty-v0.0.0 "$c2" "$HAETTY_RUN/c3" > "$HAETTY_RUN/c3.out" 2>&1
rc=$?
ok "$(t $rc = 2 -a ! -e "$HAETTY_RUN/seen2" -a ! -e "$HAETTY_RUN/c3/steps.txt")" "run from a checkout whose known list lacks the candidate's lines: refused, no step ran (rc $rc): $(head -1 "$HAETTY_RUN/c3.out" | cut -c1-90)"
ok "$(t "$(grep -c 'known-gate-failures beside this script differs' "$HAETTY_RUN/c3.out")" = 1)" "the refusal names the list"

git -C "$rp" checkout -q "$c2"
CANDIDATE_CHECK_STEPS=$G2 HAETTY_WORK=$HAETTY_RUN/work bash "$rp/haetty/tools/candidate-check.sh" haetty-v0.0.0 "$c2" "$HAETTY_RUN/c4" > "$HAETTY_RUN/c4.out" 2>&1
rc=$?
ok "$(t $rc = 0 -a "$(tail -1 "$HAETTY_RUN/c4/steps.txt")" = "CANDIDATE $c2: PASS")" "the candidate's own checkout: runs (rc $rc)"
ok "$(t "$(sed -n 's/^check-range //p' "$HAETTY_RUN/cr-args" | cut -d' ' -f1-6)" = "bash tools/check-range.sh --known-at $c2 --fresh $c2")" "check-range gets the candidate's list and the tip as fresh: $(cut -c1-120 "$HAETTY_RUN/cr-args")"
ok "$(t "$(grep -c -e ' --tip-only ' "$HAETTY_RUN/cr-args")" = 1 -a "$(grep -c 'check-range: tip-only' "$HAETTY_RUN/c4/steps.txt")" = 1)" "the default asks check-range for --tip-only and steps.txt says so"
ok "$(t "$(sed -n 's/^check-range //p' "$HAETTY_RUN/cr-args" | cut -d' ' -f7)" = --accept-gate)" "check-range may take the commit's own gate pass for the tip: --accept-gate follows --fresh"
rm -f "$HAETTY_RUN/cr-args"
CANDIDATE_CHECK_STEPS=$G2 HAETTY_WORK=$HAETTY_RUN/work bash "$rp/haetty/tools/candidate-check.sh" --every-commit haetty-v0.0.0 "$c2" "$HAETTY_RUN/c4b" > "$HAETTY_RUN/c4b.out" 2>&1
rc=$?
ok "$(t $rc = 0 -a "$(grep -c -e '--accept-gate' "$HAETTY_RUN/cr-args")" = 1)" "--every-commit takes the gate pass for the tip as well"
ok "$(t $rc = 0 -a "$(grep -c -e '--tip-only' "$HAETTY_RUN/cr-args")" = 0 -a "$(sed -n 's/^check-range //p' "$HAETTY_RUN/cr-args" | cut -d' ' -f1-6)" = "bash tools/check-range.sh --known-at $c2 --fresh $c2" -a "$(grep -c 'check-range: every commit' "$HAETTY_RUN/c4b/steps.txt")" = 1)" "--every-commit keeps the old way: no --tip-only for check-range (rc $rc)"
CANDIDATE_CHECK_STEPS=$G2 bash "$rp/haetty/tools/candidate-check.sh" --every-commit haetty-v0.0.0 "$c2" > "$HAETTY_RUN/c4c.out" 2>&1
rc=$?; ok "$(t $rc = 2 -a "$(grep -c -e '--every-commit' "$HAETTY_RUN/c4c.out")" -ge 1)" "the usage text names --every-commit and a missing argument is refused"
ok "$(t "$(cut -d' ' -f2 "$HAETTY_RUN/seen2" | sort -u)" = "$rp/haetty")" "every step runs in the checked-out tree, not where HAETTY_WORK/current-wt points: $(cut -d' ' -f2 "$HAETTY_RUN/seen2" | sort -u | paste -sd' ')"

echo "x" >> "$rp/haetty/tools/known-gate-judge.sh"
rm -f "$HAETTY_RUN/seen2"
CANDIDATE_CHECK_STEPS=$G2 bash "$rp/haetty/tools/candidate-check.sh" haetty-v0.0.0 "$c2" "$HAETTY_RUN/c5" > "$HAETTY_RUN/c5.out" 2>&1
rc=$?
ok "$(t $rc = 2 -a ! -e "$HAETTY_RUN/seen2")" "a judge script that differs from the candidate's is refused too (rc $rc)"
git -C "$rp" checkout -q -- .

git -C "$rp" worktree add -q --detach "$HAETTY_RUN/rp-other" "$c1"
rm -f "$HAETTY_RUN/seen2"
CANDIDATE_CHECK_STEPS=$G2 HAETTY_PROJ=$HAETTY_RUN/rp-other/haetty GIT_DIR=$dec/.git GIT_WORK_TREE=$dec GIT_INDEX_FILE=$dec/.git/index bash "$CC" haetty-v0.0.0 "$c2" "$HAETTY_RUN/c6" > "$HAETTY_RUN/c6.out" 2>&1
rc=$?
ok "$(t $rc = 0 -a "$(cut -d' ' -f2 "$HAETTY_RUN/seen2" | sort -u)" = "$rp/haetty")" "a hostile HAETTY_PROJ (another checkout) and stray GIT_DIR, GIT_WORK_TREE, GIT_INDEX_FILE: the check still runs in its own tree (rc $rc)"
ok "$(foreign_intact)" "a foreign haetty-run folder and a foreign repository with its worktree are left as they were"
foreign_end

echo "TOTAL candidate-check: $pass passed, $fail failed"
[ $fail = 0 ]
