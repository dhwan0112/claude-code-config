#!/usr/bin/env bash
cd "$(dirname "$0")/.." || exit 2
. scripts/test-guard.sh
for v in $(git rev-parse --local-env-vars); do unset "$v"; done
unset HAETTY_PROJ HAETTY_HEAVY_SLOT HAETTY_GATE_INNER HAETTY_TEST_TMP_MAX_MB HAETTY_KEEP_HOURS HAETTY_KEEP_RUN HAETTY_RUN
haetty_guard_init HAETTY_TEST_TMP || exit 3
d=$HAETTY_RUN/hook-deps; mkdir -p "$d"
P=0 F=0; ok() { P=$((P+1)); echo "PASS $1"; }; bad() { F=$((F+1)); echo "FAIL $1"; }
judge() {
  local want=$1 desc=$2
  printf '%s\n' "$3" > "$d/hook.rs"
  bash tools/check-hook-deps.sh "$d" > "$d/out.txt" 2>&1; local got=$?
  [ "$got" = "$want" ] && ok "$desc" || { bad "$desc: exit $got"; cat "$d/out.txt"; }
}
judge 0 "a plain hook passes" 'fn hook() { let s = std::env::var("HOME"); }'
judge 0 "prompt_cache fields of the status line pass" 'let w = j.at(&["prompt_cache", "warm"]); self.cache_read += 1;'
judge 0 "a word that only contains jq passes" 'let jqx = 1; let ajq = 2;'
judge 1 "a call of jq fails" 'Command::new("jq").arg(".").output();'
judge 1 "jq in a shell string fails" 'let s = "echo $x | jq -r .a";'
judge 1 "flock fails" 'let rc = libc::flock(fd, libc::LOCK_EX);'
judge 1 "the flock command fails" 'Command::new("flock").arg("-n");'
judge 1 "XDG_CACHE_HOME fails" 'let c = std::env::var("XDG_CACHE_HOME");'
judge 1 "a .cache folder fails" 'let p = home.join(".cache/haetty/state");'
judge 1 "a cache file name fails" 'let p = dir.join("hook-cache.json");'
judge 1 "a cache_dir call fails" 'let p = dirs::cache_dir();'
printf 'fn a() {}\n' > "$d/ok.rs"; printf 'Command::new("jq");\n' > "$d/sub.rs"; rm -f "$d/hook.rs"
bash tools/check-hook-deps.sh "$d" 2>&1 | grep -q 'sub.rs:1:' && ok "the report names file and line" || bad "the report names file and line"
bash tools/check-hook-deps.sh "$d/none" > /dev/null 2>&1; [ $? = 2 ] && ok "a missing folder is an error, not a pass" || bad "a missing folder is an error, not a pass"
bash tools/check-hook-deps.sh > /dev/null && ok "the repository's haetty-cc passes" || bad "the repository's haetty-cc fails"
echo "TOTAL check-hook-deps: $P passed, $F failed"
exit $((F > 0))
