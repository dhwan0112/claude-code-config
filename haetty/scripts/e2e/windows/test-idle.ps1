# Self-test of scripts\e2e\windows\idle.ps1 (no input is sent, no window opened):
#   pwsh -NoProfile -File scripts\e2e\windows\test-idle.ps1
# Exit code: the number of failed checks.
. (Join-Path $PSScriptRoot "idle.ps1")
$pass = 0; $fail = 0
function Ok([bool]$c, [string]$m) { if ($c) { $script:pass++; "PASS $m" } else { $script:fail++; "FAIL $m" } }
Ok ((Get-HaettyIdleMs 5000 2000) -eq 3000) "3000 ms between two ticks"
Ok ((Get-HaettyIdleMs 999 ([uint32]::MaxValue - 1000)) -eq 2000) "across the 2^32 wrap: 2000 ms"
$up = [int]([Environment]::TickCount64 / 1000)
$idle = Get-HaettyIdleSeconds
$uptime = [int]([HaettyIdle]::GetTickCount() / 1000)
Ok ($idle -ge 0 -and $idle -le $uptime) "idle $idle s, within the time since boot as GetTickCount counts it ($uptime s)"
$slept = $uptime - $up
if ($up -gt 0) { "INFO GetTickCount runs ahead of [Environment]::TickCount64 by $slept s (time asleep since boot): the old formula was off by that" }
"TOTAL idle.ps1: $pass passed, $fail failed"
exit $fail
