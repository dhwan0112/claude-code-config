#!/usr/bin/env bash
here=$(cd "$(dirname "$0")" && pwd)
. "$here/../scripts/test-guard.sh"
for v in $(git rev-parse --local-env-vars); do unset "$v"; done
unset HAETTY_PROJ HAETTY_HEAVY_SLOT HAETTY_GATE_INNER
haetty_guard_init HAETTY_TEST_TMP || exit 3
unset GIT_DIR GIT_WORK_TREE GIT_INDEX_FILE GIT_AUTHOR_NAME GIT_AUTHOR_EMAIL GIT_COMMITTER_NAME GIT_COMMITTER_EMAIL CARGO_TARGET_DIR
export HOME=$HAETTY_RUN/home HAETTY_HEAVY_SLOT=1 HAETTY_HEAVY_DIR=$HAETTY_RUN/heavy FAKE_LOG=$HAETTY_RUN/fake.log
mkdir -p "$HOME" "$HAETTY_RUN/fake"
cat > "$HAETTY_RUN/fake/cargo" << 'EOF'
#!/usr/bin/env bash
echo "cargo $*" >> "$FAKE_LOG"
[ -z "${GIT_DIR:-}${GIT_WORK_TREE:-}${GIT_INDEX_FILE:-}" ] || echo "cargo saw git variables" >> "$FAKE_LOG"
[ -z "${CARGO_BUILD_TARGET:-}" ] || echo "cargo target $CARGO_BUILD_TARGET" >> "$FAKE_LOG"
case "$1:${FAKE_FAIL:-}" in
  fmt:fmt) echo "Diff in src/lib.rs"; exit 1 ;;
  clippy:clippy) echo "warning: unused variable: \`x\`" ;;
  build:build) echo "error[E0425]: cannot find value \`y\`"; exit 101 ;;
  test:test) echo "test t::a ... FAILED"; echo "test result: FAILED. 1 passed; 1 failed; 0 ignored"; exit 101 ;;
  test:*) echo "test result: ok. 3 passed; 0 failed; 0 ignored" ;;
esac
exit 0
EOF
printf '#!/usr/bin/env bash\necho "shellcheck $*" >> "$FAKE_LOG"\nexit "${FAKE_SC_RC:-0}"\n' > "$HAETTY_RUN/fake/shellcheck"
chmod +x "$HAETTY_RUN/fake/cargo" "$HAETTY_RUN/fake/shellcheck"
export PATH=$HAETTY_RUN/fake:$PATH
case "$(uname -s)" in MINGW* | MSYS*) export CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER=fake ;; esac
remote=$HAETTY_RUN/remote.git r=$HAETTY_RUN/repo
git init -q --bare "$remote"
git init -q -b main "$r"
git -C "$r" config user.name t
git -C "$r" config user.email t@example.invalid
mkdir -p "$r/haetty/tools/stage" "$r/haetty/src" "$r/other"
cp -r "$here/hooks" "$here/machines" "$here/check-comments.sh" "$here/comments.awk" "$here/heavy.sh" "$here/machine.sh" "$here/check-docs.py" "$r/haetty/tools/"
cp "$here/stage/msg-check.sh" "$r/haetty/tools/stage/"
cp "$here/check-protected.sh" "$r/haetty/tools/"
mkdir -p "$r/haetty/docs"
printf 'docs/guarded.md\n' > "$r/haetty/tools/protected-paths"
printf 'guarded\n' > "$r/haetty/docs/guarded.md"
printf 'fn main() {}\n' > "$r/haetty/src/main.rs"
printf '#!/usr/bin/env bash\necho one\n' > "$r/haetty/a.sh"
printf 'notes\n' > "$r/other/notes.md"
git -C "$r" add -A
git -C "$r" commit -q -m "Start"
git -C "$r" remote add origin "$remote"
git -C "$r" push -q origin main
git -C "$r" remote set-head origin main
git -C "$r" config core.hooksPath haetty/tools/hooks
pass=0 fail=0
ok() { pass=$((pass + 1)); echo "PASS $1"; }
bad() { fail=$((fail + 1)); echo "FAIL $1"; sed 's/^/  | /' "$HAETTY_RUN/out.txt" | tail -12; }
commit() {
  local want=$1 desc=$2 msg=$3 before got
  shift 3
  : > "$FAKE_LOG"
  before=$(git -C "$r" rev-parse HEAD)
  (cd "$r" && env "$@" git commit -q -m "$msg") > "$HAETTY_RUN/out.txt" 2>&1
  [ "$(git -C "$r" rev-parse HEAD)" != "$before" ] && got=committed || got=blocked
  if [ "$got" = "$want" ]; then ok "$desc ($got)"; else bad "$desc: $got, wanted $want"; fi
  [ "$got" = committed ] || git -C "$r" reset -q --hard HEAD
}
logs() { if grep -q -- "$2" "$FAKE_LOG"; then ok "$1"; else echo "  | log: $(tr '\n' ';' < "$FAKE_LOG")"; fail=$((fail + 1)); echo "FAIL $1"; fi; }
nolog() { if grep -q -- "$2" "$FAKE_LOG"; then fail=$((fail + 1)); echo "FAIL $1"; else ok "$1"; fi; }
push() {
  local want=$1 desc=$2 ref=${3:-main} before got
  shift 3
  : > "$FAKE_LOG"
  before=$(git -C "$remote" rev-parse -q --verify "refs/heads/$ref")
  (cd "$r" && env "$@" git push -q origin "$ref") > "$HAETTY_RUN/out.txt" 2>&1
  [ "$(git -C "$remote" rev-parse -q --verify "refs/heads/$ref")" != "$before" ] && got=pushed || got=blocked
  if [ "$got" = "$want" ]; then ok "$desc ($got)"; else bad "$desc: $got, wanted $want"; fi
}
echo two >> "$r/haetty/a.sh"; git -C "$r" add -A
commit blocked "a Co-Authored-By line in the message" $'Shell\n\nCo-Authored-By: Claude <noreply@anthropic.com>' X=1
echo two >> "$r/haetty/a.sh"; git -C "$r" add -A
commit committed "a script that passes shellcheck" "Shell" X=1
logs "shellcheck read the staged script" "shellcheck -S warning -x -P SCRIPTDIR -- a.sh"
nolog "no cargo without a Rust file" "cargo"
printf '# why\necho three\n' >> "$r/haetty/a.sh"; git -C "$r" add -A
commit blocked "a comment in a staged script" "Comment" X=1
echo four >> "$r/haetty/a.sh"; git -C "$r" add -A
commit blocked "a shellcheck warning" "Warn" FAKE_SC_RC=1
echo five >> "$r/haetty/a.sh"; git -C "$r" add -A
commit blocked "no shellcheck installed" "Missing" HAETTY_SHELLCHECK=no-such-shellcheck
printf 'fn main() { let _x = 1; }\n' > "$r/haetty/src/main.rs"; git -C "$r" add -A
commit committed "a Rust change that passes fmt and clippy" "Rust" X=1
logs "fmt --check ran" "cargo fmt --all -- --check"
logs "clippy ran on all targets" "cargo clippy --all-targets"
printf 'fn main() { let _x = 2; }\n' > "$r/haetty/src/main.rs"; git -C "$r" add -A
commit blocked "a clippy warning" "Clippy" FAKE_FAIL=clippy
printf 'fn main() { let _x = 3; }\n' > "$r/haetty/src/main.rs"; git -C "$r" add -A
commit blocked "a fmt difference" "Fmt" FAKE_FAIL=fmt
printf 'fn main() { let _x = 4; }\n' > "$r/haetty/src/main.rs"; git -C "$r" add -A
echo six >> "$r/haetty/a.sh"
commit blocked "an unstaged change beside the staged one" "Unstaged" X=1
git -C "$r" checkout -q -- haetty/a.sh
printf '# not code\n' >> "$r/other/notes.md"; git -C "$r" add -A
commit committed "a change outside haetty/ only" "Other" FAKE_FAIL=clippy
nolog "nothing ran for it" "cargo\|shellcheck"
rules() {
  printf '| # | Rule | Enforcement | Where |\n|---|---|---|---|\n| 1 | a | `none` | x |\n'
  for n in $2; do printf '| %s | b | a test | y |\n' "$n"; done
  printf '\nRows whose enforcement is `none` (said here): 1 of %s.\n#1\n' "$1"
}
counted() { if grep -q 'the count at the end of docs/RULES.md' "$HAETTY_RUN/out.txt"; then echo yes; else echo no; fi; }
mkdir -p "$HAETTY_RUN/nopy"
for p in python3 python; do printf '#!/usr/bin/env bash\nexit 9\n' > "$HAETTY_RUN/nopy/$p"; chmod +x "$HAETTY_RUN/nopy/$p"; done
rules 2 2 > "$r/haetty/docs/RULES.md"; git -C "$r" add -A
commit committed "RULES.md whose count is right" "Rules" X=1
[ "$(counted)" = yes ] && ok "the count was checked" || bad "the count was not checked"
rules 2 "2 3" > "$r/haetty/docs/RULES.md"; git -C "$r" add -A
commit blocked "a new row in RULES.md without its count" "Row" X=1
grep -q 'says 1 of 2 at its end, but its rows give 1 of 3' "$HAETTY_RUN/out.txt" && ok "it says both counts" || bad "no counts in the refusal"
rules 2 "2 3" > "$r/haetty/docs/RULES.md"; git -C "$r" add -A
commit committed "the same without a Python that runs" "No Python" HAETTY_PYTHON=no-such-python PATH="$HAETTY_RUN/nopy:$PATH"
grep -q 'no Python 3 that runs: the count is not checked here' "$HAETTY_RUN/out.txt" && ok "it says that the count was not checked" || bad "no word of the missing Python"
printf 'five\n' >> "$r/other/notes.md"; echo rules >> "$r/haetty/docs/other.md"; git -C "$r" add -A
commit committed "another document while RULES.md's count is wrong" "Other document" X=1
[ "$(counted)" = no ] && ok "the count is read only when RULES.md is staged" || bad "the count was read without RULES.md staged"
hand() {
  local want=$1 desc=$2 rc
  shift 2
  (cd "$r/haetty" && bash tools/hooks/pre-commit.sh "$@") > "$HAETTY_RUN/out.txt" 2>&1
  rc=$?
  if [ "$rc" = "$want" ]; then ok "$desc (exit $rc)"; else bad "$desc: exit $rc, wanted $want"; fi
}
approved=$'Guarded\n\nprotected area, approved (the person, a test).'
printf 'one\n' >> "$r/haetty/docs/guarded.md"; git -C "$r" add -A
commit blocked "a protected file without the approval phrase" "Guarded" X=1
printf 'two\n' >> "$r/haetty/docs/guarded.md"; git -C "$r" add -A
commit committed "a protected file with the approval phrase" "$approved" X=1
printf 'three\n' >> "$r/haetty/tools/protected-paths"; git -C "$r" add -A
commit blocked "a change of the protected list itself without the phrase" "List" X=1
printf '%s\n' "$approved" > "$HAETTY_RUN/msg-ok"
printf 'Guarded\n' > "$HAETTY_RUN/msg-no"
printf 'four\n' >> "$r/haetty/docs/guarded.md"; git -C "$r" add -A
hand 1 "pre-commit.sh by hand: a protected file staged, no message file"
grep -q 'pass the message file' "$HAETTY_RUN/out.txt" && ok "it names the message file argument" || bad "no hint for the message file"
hand 0 "pre-commit.sh by hand with a message that carries the phrase" "$HAETTY_RUN/msg-ok"
hand 1 "pre-commit.sh by hand with a message without the phrase" "$HAETTY_RUN/msg-no"
(cd "$r" && bash haetty/tools/hooks/pre-commit.sh ../msg-ok) > "$HAETTY_RUN/out.txt" 2>&1
[ $? = 0 ] && ok "a relative message file is read from the caller's folder" || bad "a relative message file"
git -C "$r" reset -q --hard HEAD
echo ten >> "$r/haetty/a.sh"; git -C "$r" add -A
hand 0 "pre-commit.sh by hand: no protected file, no message file"
git -C "$r" reset -q --hard HEAD
push pushed "a push of HEAD with haetty changes" main X=1
logs "the build ran" "cargo build --workspace --all-targets"
logs "the unit tests ran" "cargo test --workspace --lib --bins"
printf 'fn main() { let _x = 5; }\n' > "$r/haetty/src/main.rs"; git -C "$r" commit -qam "Five" > /dev/null 2>&1
push blocked "a failing unit test" main FAKE_FAIL=test
push blocked "a build that fails" main FAKE_FAIL=build
git -C "$r" branch side
git -C "$r" checkout -q -b elsewhere HEAD~1
push blocked "a branch other than the checked-out one" side X=1
git -C "$r" checkout -q main
printf 'more\n' >> "$r/other/notes.md"; git -C "$r" commit -qam "Notes" > /dev/null 2>&1
git -C "$r" push -q origin main > /dev/null 2>&1
git -C "$r" checkout -q -b docs-only origin/main
printf 'docs\n' >> "$r/other/notes.md"; git -C "$r" commit -qam "Docs"
git -C "$r" checkout -q main
push pushed "a branch without haetty changes, not checked out" docs-only FAKE_FAIL=build
nolog "no cargo for it" "cargo"
wt=$HAETTY_RUN/linked
git -C "$r" worktree add -q -b linked "$wt" main
echo seven >> "$wt/haetty/a.sh"; git -C "$wt" add -A
: > "$FAKE_LOG"
before=$(git -C "$wt" rev-parse HEAD)
(cd "$wt/haetty" && git commit -q -m "Linked") > "$HAETTY_RUN/out.txt" 2>&1
if [ "$(git -C "$wt" rev-parse HEAD)" != "$before" ]; then ok "a staged script in a linked worktree (committed)"; else bad "a staged script in a linked worktree: blocked, wanted committed"; fi
logs "shellcheck read the linked worktree's script" "shellcheck -S warning -x -P SCRIPTDIR -- a.sh"
echo eight >> "$wt/haetty/a.sh"; git -C "$wt" add -A; echo nine >> "$wt/haetty/a.sh"
before=$(git -C "$wt" rev-parse HEAD)
(cd "$wt/haetty" && git commit -q -m "Linked unstaged") > "$HAETTY_RUN/out.txt" 2>&1
if [ "$(git -C "$wt" rev-parse HEAD)" = "$before" ]; then ok "an unstaged change in a linked worktree (blocked)"; else bad "an unstaged change in a linked worktree: committed, wanted blocked"; fi
tagpush() {
  local want=$1 desc=$2 dir=$3 tag=$4 got
  shift 4
  : > "$FAKE_LOG"
  (cd "$dir" && env "$@" git push -q origin "$tag") > "$HAETTY_RUN/out.txt" 2>&1
  git -C "$remote" rev-parse -q --verify "refs/tags/$tag" > /dev/null && got=pushed || got=blocked
  if [ "$got" = "$want" ]; then ok "$desc ($got)"; else bad "$desc: $got, wanted $want"; fi
}
git -C "$r" checkout -q main
printf 'fn main() { let _x = 6; }\n' > "$r/haetty/src/main.rs"; git -C "$r" commit -qam "Six" > /dev/null 2>&1
printf 'fn main() { let _x = 7; }\n' > "$r/haetty/src/main.rs"; git -C "$r" commit -qam "Seven" > /dev/null 2>&1
git -C "$r" tag -a v-head -m "head"
tagpush pushed "an annotated tag of the checked-out commit" "$r" v-head X=1
logs "the build ran for the tag" "cargo build --workspace --all-targets"
git -C "$r" tag -a v-fail -m "fail"
tagpush blocked "an annotated tag when a unit test fails" "$r" v-fail FAKE_FAIL=test
git -C "$r" tag -a v-old -m "old" HEAD~1
tagpush blocked "an annotated tag of a commit that is not checked out" "$r" v-old X=1
tw=$HAETTY_RUN/tagwt
git -C "$r" worktree add -q --detach "$tw" v-old
tagpush pushed "the same tag from a detached worktree of its commit" "$tw" v-old X=1
logs "the build ran in the worktree" "cargo build --workspace --all-targets"
git -C "$r" tag v-light
tagpush pushed "a lightweight tag of the checked-out commit" "$r" v-light X=1
printf 'fn main() { let _x = 8; }\n' > "$tw/haetty/src/main.rs"; git -C "$tw" add -A
: > "$FAKE_LOG"
(cd "$tw/haetty" && git commit -q -m "Eight") > "$HAETTY_RUN/out.txt" 2>&1
logs "clippy ran for a commit in a linked worktree" "cargo clippy --all-targets"
nolog "the commit's cargo got none of git's hook variables" "cargo saw git variables"
git -C "$tw" tag -a v-wt -m "wt"
tagpush pushed "an annotated tag of a commit made in the worktree" "$tw" v-wt X=1
logs "the build ran for it" "cargo build --workspace --all-targets"
nolog "the push's cargo got none of git's hook variables" "cargo saw git variables"
case "$(uname -s)" in
  MINGW* | MSYS*)
    printf 'fn main() { let _x = 9; }\n' > "$r/haetty/src/main.rs"; git -C "$r" add -A
    commit committed "Windows: a Rust change" "Win" X=1
    logs "Windows: cargo builds for x86_64-pc-windows-gnu" "cargo target x86_64-pc-windows-gnu"
    if command -v flock > /dev/null 2>&1; then
      echo "SKIP the Windows slot cases: flock is installed here"
    else
      hs=$HAETTY_RUN/heavy-win; mkdir -p "$hs"
      cp "$here/heavy.sh" "$here/heavy.ps1" "$hs/"
      (cd "$HAETTY_RUN" && env -u HAETTY_HEAVY_SLOT HAETTY_HEAVY_WINDIR="$(cygpath -w "$HAETTY_RUN/winslots")" bash "$hs/heavy.sh" --label win-test -- bash -c 'echo "slot=$HAETTY_HEAVY_SLOT"; exit 7') > "$HAETTY_RUN/out.txt" 2>&1
      rc=$?
      if [ $rc = 7 ] && grep -Eq '^slot=[0-9]+' "$HAETTY_RUN/out.txt"; then ok "Windows: without flock heavy.sh runs the job in a heavy.ps1 slot and passes its exit code on"; else bad "Windows: heavy.ps1 slot: exit $rc"; fi
      if grep -q 'start' "$HAETTY_RUN/winslots/heavy.log" 2> /dev/null && grep -q 'end' "$HAETTY_RUN/winslots/heavy.log"; then ok "Windows: the slot was logged and given back"; else bad "Windows: no slot log"; fi
      hn=$HAETTY_RUN/heavy-none; mkdir -p "$hn"; cp "$here/heavy.sh" "$hn/"
      (cd "$HAETTY_RUN" && env -u HAETTY_HEAVY_SLOT bash "$hn/heavy.sh" --label none-test -- touch "$HAETTY_RUN/ran") > "$HAETTY_RUN/out.txt" 2>&1
      rc=$?
      if [ $rc = 2 ] && [ ! -e "$HAETTY_RUN/ran" ] && [ "$(wc -l < "$HAETTY_RUN/out.txt")" = 1 ]; then ok "Windows: no flock and no heavy.ps1: one line, exit 2, nothing run"; else bad "Windows: no slot: exit $rc"; fi
      (cd "$HAETTY_RUN" && env -u HAETTY_HEAVY_SLOT HAETTY_HEAVY_WINDIR="$(cygpath -w "$HAETTY_RUN/winslots")" bash "$hs/heavy.sh" --label missing-test -- no-such-command-here) > "$HAETTY_RUN/out.txt" 2>&1
      rc=$?
      if [ $rc != 0 ]; then ok "Windows: a command that cannot start fails the slot run (exit $rc)"; else bad "Windows: a command that cannot start gave exit 0"; fi
    fi
    ;;
  *) echo "SKIP the Windows cases (Git Bash only): $(uname -s)" ;;
esac
git -C "$r" worktree add -q -b scope "$HAETTY_RUN/scope" main
s=$HAETTY_RUN/scope/haetty b=scope
quiet() { git -C "$s" -c core.hooksPath=/dev/null "$@"; }
settle() { git -C "$s" -c core.autocrlf=false add -A; quiet commit -q -m "$1"; quiet push -q origin "$b"; }
scope() {
  local want=$1 desc=$2 from=$s before got f
  shift 2
  for f in "$@"; do mkdir -p "$(dirname "$s/$f")"; echo "echo $RANDOM$RANDOM" >> "$s/$f"; done
  git -C "$s" add -A
  quiet commit -q -m "Scope"
  [ -z "${elsewhere:-}" ] || from=$elsewhere
  before=$(git -C "$remote" rev-parse -q --verify "refs/heads/$b")
  (cd "$from" && FAKE_FAIL=build git push -q origin "$b" ${also:-}) > "$HAETTY_RUN/out.txt" 2>&1
  got=unclear
  if [ "$(git -C "$remote" rev-parse -q --verify "refs/heads/$b")" != "$before" ]; then
    grep -q 'no build for it (RULES 160)' "$HAETTY_RUN/out.txt" && got=exempt
  else
    grep -qF 'error[E0425]' "$HAETTY_RUN/out.txt" && got=built
  fi
  if [ "$got" = "$want" ]; then ok "$desc ($got)"; else bad "$desc: $got, wanted $want"; fi
  [ "$got" = exempt ] || git -C "$s" reset -q --hard HEAD~1
}
quiet push -q origin scope
scope exempt "a script alone" scripts/e2e/one.sh
scope exempt "a tool and a document" tools/two.ps1 docs/two.md
scope exempt "a document alone" docs/three.md
scope exempt "a script with a space and a Korean name" "scripts/한 글.sh"
git -C "$s" rm -q scripts/e2e/one.sh
scope exempt "a script deleted"
scope built "a Rust file" crates/x/src/lib.rs
scope built "a script beside a Rust file" scripts/e2e/one.sh crates/x/src/lib.rs
scope built "build.rs" crates/x/build.rs
scope built "Cargo.lock" Cargo.lock
scope built "a crate's Cargo.toml" crates/x/Cargo.toml
scope built "a crate's test data" crates/x/tests/data/a.md
scope built "a Rust file under tools" tools/x.rs
scope built "an asset" assets/a.svg
scope built "a file of no known kind" new.conf
while IFS= read -r f; do scope built "a script that a crate reads: $f" "$f"; done < "$here/hooks/build-reads"
mkdir -p "$s/crates/x/src" "$s/scripts/e2e"
for i in 1 2 3 4 5 6 7 8 9 10 11 12 13 14 15 16 17 18 19 20; do echo "fn f$i() {}"; done > "$s/crates/x/src/moved.rs"
settle "Move from"
git -C "$s" mv crates/x/src/moved.rs scripts/moved.sh
scope built "a Rust file moved to a script" scripts/moved.sh
git -C "$s" rm -q crates/x/src/moved.rs
scope built "a Rust file deleted"
scope built "the list itself changed" tools/hooks/build-reads
grep -v link-sshd "$s/tools/hooks/build-reads" > "$HAETTY_RUN/shorter"
cp "$HAETTY_RUN/shorter" "$s/tools/hooks/build-reads"
scope built "a line taken from the list together with its script" scripts/e2e/windows/link-sshd.ps1
sed 's/$/\r/' "$here/hooks/build-reads" > "$s/tools/hooks/build-reads"
settle "CRLF list"
scope built "a script on a list with CRLF line ends" scripts/e2e/windows/link-sshd.ps1
: > "$s/tools/hooks/build-reads"
settle "Empty list"
scope built "a script with an empty list" scripts/e2e/two.sh
git -C "$s" rm -q tools/hooks/build-reads
settle "No list"
scope built "a script without a list" scripts/e2e/two.sh
scope exempt "a document without a list" docs/four.md
b=first; git -C "$s" checkout -q -b first origin/main
scope exempt "the first push of a branch with a script" scripts/new.sh
b=second; git -C "$s" checkout -q -b second origin/main
scope built "the first push of a branch with a Rust file" crates/x/src/lib.rs
git -C "$r" remote set-head origin -d
scope built "a first push with nothing to compare with" scripts/new.sh
git -C "$r" remote set-head origin main
b=third; git -C "$s" checkout -q -b third origin/main
elsewhere=$r
scope exempt "a branch with a script, not checked out" scripts/new.sh
git -C "$r" worktree add -q --detach "$HAETTY_RUN/nolist" scope
elsewhere=$HAETTY_RUN/nolist/haetty
scope exempt "the list is read from the pushed commit, not from the checkout" scripts/new.sh
elsewhere=
b=fourth; git -C "$s" checkout -q -b fourth origin/main
mkdir -p "$s/scripts"; echo x > "$s/scripts/new.sh"; git -C "$s" add -A; quiet commit -q -m "Fourth"
b=fifth; git -C "$s" checkout -q -b fifth origin/main
also=fourth
scope built "a Rust branch and a script branch in one push" crates/x/src/lib.rs
also=
if git -C "$remote" rev-parse -q --verify refs/heads/fourth > /dev/null; then bad "the script branch of that push went out alone"; else ok "the script branch of that push stayed back too"; fi
found=$(grep -rhE 'include_(str|bytes)!|CARGO_MANIFEST_DIR' "$here/../crates" --include='*.rs' | tr '\\' '/' | grep -oE '(tools|scripts)/[A-Za-z0-9_./-]+' | LC_ALL=C sort -u | while IFS= read -r f; do [ ! -f "$here/../$f" ] || echo "$f"; done)
listed=$(tr -d '\r' < "$here/hooks/build-reads" | LC_ALL=C sort -u)
printf 'read by crates/:\n%s\nbuild-reads:\n%s\n' "$found" "$listed" > "$HAETTY_RUN/out.txt"
if [ -n "$found" ] && [ "$found" = "$listed" ]; then ok "build-reads is the list of the scripts that crates/ reads"; else bad "build-reads differs from what crates/ reads"; fi
echo "TOTAL hooks: $pass passed, $fail failed"
[ "$fail" = 0 ]
