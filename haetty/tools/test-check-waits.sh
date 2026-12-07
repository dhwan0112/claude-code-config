#!/usr/bin/env bash
# Self-test of tools/check-waits.sh in a throwaway repository of the test run: a loop that waits for a process found by
# its name or command line fails (the waiting shell's own command line holds the pattern: 2026-12-02 and P6, 15 h), a
# bare wait fails, a wait by PID or a child lookup by parent PID passes. In a .ps1 every wait without a time limit
# fails (RULES #139: .WaitForExit() and .WaitOne() without a time, Wait-Process and Wait-Job without -Timeout,
# Start-Process -Wait, Receive-Job -Wait) and the same wait with its limit passes.
#   HAETTY_TEST_TMP=/tmp/haetty-test tools/test-check-waits.sh
here=$(cd "$(dirname "$0")" && pwd)
. "$here/../scripts/test-guard.sh"; haetty_guard_init HAETTY_TEST_TMP || exit 3
pass=0 fail=0
ok() { if [ "$1" = 1 ]; then pass=$((pass + 1)); echo "PASS $2"; else fail=$((fail + 1)); echo "FAIL $2"; fi; }
R=$HAETTY_RUN/repo
mkdir -p "$R/tools" && git -C "$R" init -q && cp "$here/check-waits.sh" "$R/tools/"
judge() {
  printf '%s\n' "$2" > "$R/x.$3"
  bash "$R/tools/check-waits.sh" > "$HAETTY_RUN/out" 2>&1
  local rc=$?
  ok "$([ $rc = "$1" ] && echo 1 || echo 0)" "exit $rc for: $2"
  rm -f "$R/x.$3"
}
judge 1 'until ! pgrep -f "check-range.sh a..b" > /dev/null; do sleep 30; done' sh
judge 1 'while pgrep -u "$USER" -x haetty > /dev/null; do sleep 1; done' sh
judge 1 'while pidof something; do sleep 1; done' sh
judge 1 'while ps ax | grep -q "[r]un-all"; do sleep 1; done' sh
judge 1 'sleep 9 & wait' sh
judge 1 'while (Get-Process -Name haetty -ErrorAction SilentlyContinue) { Start-Sleep 1 }' ps1
judge 1 'do { Start-Sleep 1 } while (Get-CimInstance Win32_Process | Where-Object { $_.CommandLine -like "*run-all*" })' ps1
judge 1 '$p.WaitForExit()' ps1
judge 1 '[void]$stopped.WaitOne()' ps1
judge 1 'Wait-Process -Id $p.Id' ps1
judge 1 'Wait-Job $job | Out-Null' ps1
judge 1 'Start-Process pwsh -ArgumentList "-NoProfile", "-File", $script -Wait' ps1
judge 1 'Receive-Job $job -Wait' ps1
judge 0 'while kill -0 "$p" 2> /dev/null; do sleep 1; done' sh
judge 0 'while pgrep -P "$p" > /dev/null; do sleep 1; done' sh
judge 0 'CH=$(pgrep -P $SP | head -1)' sh
judge 0 'until grep -q "^SLOT" "$f.out"; do sleep 2; done' sh
judge 0 'while (-not $p.HasExited) { Start-Sleep 1 }' ps1
judge 0 'if (-not $p.WaitForExit(5000)) { throw "still running" }' ps1
judge 0 'if (-not $stopped.WaitOne(5000)) { throw "not signalled" }' ps1
judge 0 'Wait-Process -Id $p.Id -Timeout 30' ps1
judge 0 'Wait-Job $job -Timeout 30 | Out-Null' ps1
judge 0 '$code = Wait-HaettyProcess -Seconds 30 $p' ps1
judge 0 '$p = Start-Process pwsh -ArgumentList "-NoProfile", "-File", $script -PassThru' ps1
echo "TOTAL check-waits: $pass passed, $fail failed"
[ $fail = 0 ]
