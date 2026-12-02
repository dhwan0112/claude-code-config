# Self-test of test-guard.ps1 under both Windows PowerShell 5.1 (powershell.exe, what windows-smoke.ps1 is run
# with) and PowerShell 7 (pwsh): each base below must be refused or accepted as stated. Run:
#   powershell -ExecutionPolicy Bypass -File scripts\test-guard-selftest.ps1
# It writes only in $env:PUBLIC\haetty-test\guard-selftest (an accepted base) and removes it.
$ErrorActionPreference = "Stop"
$guard = Join-Path $PSScriptRoot "test-guard.ps1"
$ok = Join-Path $env:PUBLIC "haetty-test\guard-selftest"
$cases = @(
    @("", "refuse"), @("relative\dir", "refuse"), @("C:relative", "refuse"), @("\rooted-no-drive", "refuse"),
    @("$env:APPDATA\haetty-test", "refuse"), @("$env:LOCALAPPDATA\x", "refuse"), @("$env:USERPROFILE", "refuse"),
    @($ok, "accept")
)
$fail = 0
foreach ($shell in "powershell.exe", "pwsh.exe") {
    if (-not (Get-Command $shell -ErrorAction SilentlyContinue)) { Write-Host "SKIP $shell (not installed)"; continue }
    foreach ($c in $cases) {
        $base, $want = $c
        $env:GUARD_SELFTEST_BASE = $base
        $script = "`$ErrorActionPreference='Continue'; `$env:HAETTY_TEST_TMP=`$env:GUARD_SELFTEST_BASE; Remove-Item env:HAETTY_RUN -ErrorAction SilentlyContinue; . '$guard'; try { `$r = Initialize-HaettyGuard -Name HAETTY_TEST_TMP; 'ACCEPT ' + `$r } catch { 'REFUSE ' + `$_ }"
        $out = & $shell -NoProfile -ExecutionPolicy Bypass -Command $script 2>&1 | Out-String
        $got = if ($out -match '(?m)^ACCEPT ') { "accept" } elseif ($out -match '(?m)^REFUSE test-guard: refusing') { "refuse" } else { "error" }
        $shown = if ($base) { $base } else { "(empty)" }
        if ($got -eq $want) { Write-Host "PASS $shell $want $shown" } else { Write-Host "FAIL $shell $shown -> $got (want $want): $($out.Trim())"; $fail++ }
    }
}
$probe = @'
$ErrorActionPreference = 'Stop'
$env:HAETTY_TEST_TMP = $env:GUARD_SELFTEST_BASE; Remove-Item env:HAETTY_RUN -ErrorAction SilentlyContinue
. $env:GUARD_SELFTEST_GUARD
$outside = Join-Path $env:GUARD_SELFTEST_BASE 'outside-bin'
New-Item -ItemType Directory -Force $outside | Out-Null; Set-Content (Join-Path $outside 'claude.cmd') '@exit 9'
$run = Initialize-HaettyGuard -Name HAETTY_TEST_TMP
$inside = Join-Path $run 'bin'; New-Item -ItemType Directory $inside | Out-Null; Set-Content (Join-Path $inside 'claude.cmd') '@exit 0'
$env:PATH = "$outside;$inside;$env:PATH"; $env:CLAUDECODE = '1'; $env:CLAUDE_CODE_ENTRYPOINT = 'x'; $env:CLAUDE_X_SESSION_ID = 'y'
Set-HaettyClaudeGuard
$paths = $env:PATH -split ';'
"OUTSIDE-DROPPED $(-not ($paths -contains $outside))"
"INSIDE-KEPT $($paths -contains $inside)"
"MARKERS-GONE $(-not ($env:CLAUDECODE -or $env:CLAUDE_CODE_ENTRYPOINT -or $env:CLAUDE_X_SESSION_ID))"
"FOUND $((Get-Command claude -All -ErrorAction SilentlyContinue | ForEach-Object Source) -join ',')"
$env:PATH = "$outside;$env:PATH"
try { Set-HaettyClaudeGuard; 'SECOND-GUARD ok' } catch { "SECOND-GUARD $_" }
$ro = Join-Path $run 'ro.txt'; Set-Content $ro 'x'; (Get-Item $ro).IsReadOnly = $true
Complete-HaettyRun 1
"KEPT-ON-FAIL $(Test-Path $run)"
Complete-HaettyRun 0
"REMOVED-ON-SUCCESS $(-not (Test-Path $run))"
'@
$env:GUARD_SELFTEST_GUARD = $guard
foreach ($shell in "powershell.exe", "pwsh.exe") {
    if (-not (Get-Command $shell -ErrorAction SilentlyContinue)) { continue }
    $env:GUARD_SELFTEST_BASE = $ok
    $out = & $shell -NoProfile -ExecutionPolicy Bypass -Command $probe 2>&1 | Out-String
    $want = @('OUTSIDE-DROPPED True', 'INSIDE-KEPT True', 'MARKERS-GONE True', 'SECOND-GUARD ok', 'KEPT-ON-FAIL True', 'REMOVED-ON-SUCCESS True')
    foreach ($w in $want) {
        if ($out -match "(?m)^$([regex]::Escape($w))\s*$") { Write-Host "PASS $shell $w" } else { Write-Host "FAIL $shell $w"; $fail++ }
    }
    $found = if ($out -match '(?m)^FOUND (.*)$') { $Matches[1].Trim() } else { "?" }
    if ($found -and $found -ne "?" -and -not (($found -split ',') | Where-Object { $_ -and -not $_.StartsWith($ok, [StringComparison]::OrdinalIgnoreCase) })) {
        Write-Host "PASS $shell only the run directory's claude is found ($found)"
    } else { Write-Host "FAIL $shell claude found outside the run directory: $found"; $fail++; Write-Host $out }
}
Remove-Item env:GUARD_SELFTEST_BASE, env:GUARD_SELFTEST_GUARD
if (Test-Path $ok) { Remove-Item -Recurse -Force $ok }
Write-Host "TOTAL guard self-test: $fail failed"
exit $fail
