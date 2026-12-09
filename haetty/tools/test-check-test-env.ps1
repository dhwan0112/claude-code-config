<#
  Self-test of tools\check-test-env.ps1: a made-up tree in the test run folder gets one script per form the check
  must refuse, one at a time, and the check must name that file and line and exit 1; then the forms it must let
  pass, an exemption that matches nothing, a file that does not parse (exit 2), lane b's first ssh.ps1 of PW5 (the
  one whose `haetty ssh --list` ran the real tailscale.exe, 11e4044) when this clone has that commit; RULES #150's
  forms (a script that runs haetty without the guard, the guard named only in a comment or a string, a $NoGuard
  entry that matches nothing or whose file is gone, and what passes) and daemon-crash.ps1 as of 62a029d (it would
  start haetty with the real profile: the guard of its time did not move USERPROFILE); and this checkout itself
  (exit 0).
    pwsh -NoProfile -File tools\test-check-test-env.ps1
  Exit code: the number of failed checks.
#>
$ErrorActionPreference = "Stop"
. (Join-Path $PSScriptRoot "..\scripts\test-guard.ps1")
$run = Initialize-HaettyGuard -Name HAETTY_TEST_TMP
Set-HaettyClaudeGuard
$check = Join-Path $PSScriptRoot "check-test-env.ps1"
$tree = Join-Path $run "testenv"; Assert-HaettyPath $tree
$scr = Join-Path $tree "scripts"
$e2e = Join-Path $tree "scripts\e2e\windows"
$toolsDir = Join-Path $tree "tools"
New-Item -ItemType Directory -Force $e2e, $toolsDir | Out-Null
$script:passes = 0; $script:fails = 0
function Ok([bool]$c, [string]$m, [string]$why = "") { if ($c) { $script:passes++; "PASS $m" } else { $script:fails++; "FAIL $m $why" } }
function Invoke-Check([string]$Root = $tree, [string[]]$Extra = @()) {
    $out = @(& $check -Root $Root -Extra $Extra *>&1 | ForEach-Object { "$_" })
    [pscustomobject]@{ Rc = $LASTEXITCODE; Out = $out }
}
function Test-Refused([string]$What, [string[]]$Lines, [int]$Line, [string]$Dir = $scr, [string]$Name = "case.ps1") {
    $file = Join-Path $Dir $Name
    [IO.File]::WriteAllText($file, ($Lines -join "`n") + "`n")
    $r = Invoke-Check
    Remove-Item -LiteralPath $file
    $hits = @($r.Out | Where-Object { $_.StartsWith("$($file.Substring($tree.Length + 1)):${Line}: ") })
    Ok ($r.Rc -eq 1 -and $hits.Count -ge 1) "refused: $What (line $Line named)" "exit $($r.Rc); $($r.Out -join ' | ')"
}
function Test-Passed([string]$What, [string[]]$Lines, [string]$Dir = $scr, [string]$Name = "case.ps1") {
    $file = Join-Path $Dir $Name
    [IO.File]::WriteAllText($file, ($Lines -join "`n") + "`n")
    $r = Invoke-Check
    Remove-Item -LiteralPath $file
    Ok ($r.Rc -eq 0) "passed: $What" "exit $($r.Rc); $($r.Out -join ' | ')"
}
function Test-Unguarded([string]$What, [string[]]$Lines, [string]$Dir, [string]$Name, [string]$Says = "RULES #150") {
    $file = Join-Path $Dir $Name
    [IO.File]::WriteAllText($file, ($Lines -join "`n") + "`n")
    $r = Invoke-Check
    Remove-Item -LiteralPath $file
    $hits = @($r.Out | Where-Object { $_.StartsWith("$($file.Substring($tree.Length + 1)): ") -and $_.Contains($Says) })
    Ok ($r.Rc -eq 1 -and $hits.Count -eq 1) "refused: $What" "exit $($r.Rc); $($r.Out -join ' | ')"
}

$r = Invoke-Check
Ok ($r.Rc -eq 0) "the empty made-up tree is clean" "exit $($r.Rc); $($r.Out -join ' | ')"

Test-Refused "`$env:ProgramFiles alone (ssh.ps1 at 11e4044)" @('$W = "C:\run"', '$env:ProgramFiles = "$W\pf"') 2
Test-Refused "`${env:ProgramW6432} alone" @('${env:ProgramW6432} = "C:\run\pf"') 1
Test-Refused "[Environment]::SetEnvironmentVariable of CommonProgramFiles alone" @('[Environment]::SetEnvironmentVariable("CommonProgramFiles", "C:\run\c")') 1
Test-Refused "a child's Environment[USERPROFILE] alone" @('$psi = New-Object System.Diagnostics.ProcessStartInfo "x"', '$psi.Environment["USERPROFILE"] = "C:\run\home"') 2
Test-Refused "-Environment @{ HOME } alone" @('Invoke-Thing -Environment @{ HOME = "C:\run\home" }') 1
Test-Refused "an assigned hashtable with ProgramFiles alone" @('$envs = [ordered]@{', '    PATH = "C:\Windows"', '    ProgramFiles = "C:\run\pf"', '}') 3
Test-Refused "Set-Item env:CommonProgramW6432 alone" @('Set-Item env:CommonProgramW6432 "C:\run\c"') 1
Test-Refused "a tools script, USERPROFILE alone" @('$env:USERPROFILE = "C:\run\home"') 1 $toolsDir "other.ps1"
Test-Refused "a child's EnvironmentVariables[ProgramFiles] alone (.NET Framework, PowerShell 5.1)" @('$psi = New-Object System.Diagnostics.ProcessStartInfo "cmd.exe"', '$psi.EnvironmentVariables["ProgramFiles"] = "C:\run\pf"') 2
Test-Refused "a child's Environment.Add(ProgramFiles) alone" @('$psi = New-Object System.Diagnostics.ProcessStartInfo "cmd.exe"', '$psi.Environment.Add("ProgramFiles", "C:\run\pf")') 2
Test-Refused "a child's Environment.Remove(HOME) alone" @('$psi = New-Object System.Diagnostics.ProcessStartInfo "cmd.exe"', '[void]$psi.Environment.Remove("HOME")') 2
Test-Refused "a child's Environment[ProgramW6432] alone, the process environment naming both" @('function A { $env:ProgramW6432 = "C:\run\pf"; $env:ProgramFiles = "C:\run\pf" }',
    '$psi = New-Object System.Diagnostics.ProcessStartInfo "cmd.exe"', '$psi.Environment["ProgramW6432"] = $env:HAETTY_REAL_PROGRAMFILES') 3
Test-Refused "two children in one script, each naming one of a pair" @('function A { $a = New-Object System.Diagnostics.ProcessStartInfo "x"; $a.Environment["USERPROFILE"] = "C:\run\h" }',
    'function B { $b = New-Object System.Diagnostics.ProcessStartInfo "x"; $b.Environment["HOME"] = "C:\run\h" }') 1
Test-Refused "one name in two functions' children of the same name" @('function A { $psi = New-Object System.Diagnostics.ProcessStartInfo "x"; $psi.Environment["ProgramFiles"] = "C:\run\pf" }',
    'function B { $psi = New-Object System.Diagnostics.ProcessStartInfo "x"; $psi.Environment["ProgramW6432"] = "C:\run\pf" }') 2

Test-Passed "both of every pair in the environment" @('$env:ProgramFiles = "C:\run\pf"; $env:ProgramW6432 = "C:\run\pf"',
    '$env:USERPROFILE = "C:\run\h"', '$env:HOME = "C:\run\h"', '[Environment]::SetEnvironmentVariable("CommonProgramFiles", "C:\run\c")', '${env:CommonProgramW6432} = "C:\run\c"')
Test-Passed "a hashtable naming the other one as removed (`$null)" @('Invoke-Thing -Environment @{ USERPROFILE = "C:\run\h"; HOME = $null }')
Test-Passed "a child naming both of a pair in its three forms" @('$psi = New-Object System.Diagnostics.ProcessStartInfo "x"', '$psi.Environment["ProgramFiles"] = "C:\run\pf"',
    '$psi.EnvironmentVariables["ProgramW6432"] = "C:\run\pf"', '$psi.Environment.Add("USERPROFILE", "C:\run\h")', '[void]$psi.Environment.Remove("HOME")')
Test-Passed "other variables alone"@('$env:PATH = "C:\Windows"', '$env:LOCALAPPDATA = "C:\run\l"', '$t = @{ HAETTY_LOG = "warn" }')
Test-Passed "the names in strings and comments only" @('Write-Host "ProgramFiles = x"', '# $env:ProgramFiles = "x"', '$k = "USERPROFILE"')

Test-Unguarded "#150: a Windows e2e script without the guard" @('param([string]$Exe)', 'Start-Process -FilePath $Exe -ArgumentList "--cols", "80"') $e2e "plain.ps1"
Test-Unguarded "#150: a Windows e2e script naming the guard in a comment and a string only" @('# Set-HaettyClaudeGuard', '$s = "New-HaettyRun"', 'Write-Host $s') $e2e "plain.ps1"
Test-Unguarded "#150: a tools script running `$Exe" @('param([string]$Exe)', '& $Exe status --json') $toolsDir "other.ps1"
Test-Unguarded "#150: a scripts script running haetty-headless.exe by name" @('$bin = "C:\run\bin"', '& "$bin\haetty-headless.exe" --cols 80') $scr "smoke.ps1"
Test-Unguarded "#150: a scripts script running haetty.exe through a subexpression" @('& "$($env:HAETTY_RUN)\bin\haetty.exe" status') $scr "smoke.ps1"
Test-Unguarded "#150: a tools script calling Start-Gui" @('. .\lib.ps1', 'Start-Gui "cmd.exe" @("/k") "C:\run"') $toolsDir "other.ps1"
Test-Unguarded "#150: an entry in `$NoGuard whose file calls the guard" @('Set-HaettyClaudeGuard', '& $Exe --version') $toolsDir "build.ps1" "matches nothing (it calls the guard)"
Test-Unguarded "#150: an entry in `$NoGuard whose file runs no haetty" @('& git status') $toolsDir "build.ps1" "matches nothing (it runs no haetty)"
Test-Passed "#150: a Windows e2e script calling New-HaettyRun" @('param([string]$Exe)', '. "$PSScriptRoot\lib.ps1"', '$W = New-HaettyRun "x"', 'Start-Gui "cmd.exe" @("/k") $W') $e2e "plain.ps1"
Test-Passed "#150: a Windows e2e script calling Set-HaettyClaudeGuard inside a function" @('param([string]$Exe)', 'function Prepare { [void](Initialize-HaettyGuard -Name HAETTY_TEST_TMP); Set-HaettyClaudeGuard }', 'Prepare', '& $Exe status') $e2e "plain.ps1"
Test-Passed "#150: a tools script calling Enter-HaettyTestEnv before haetty" @('$run = Enter-HaettyTestEnv', '& $Exe --cols 80') $toolsDir "other.ps1"
Test-Passed "#150: a tools script that runs no haetty" @('& git status', '$x = "haetty"') $toolsDir "other.ps1"
Test-Passed "#150: an entry in `$NoGuard honoured" @('param([string]$Exe)', '& $Exe --version') $toolsDir "build.ps1"

Copy-Item -LiteralPath $check (Join-Path $toolsDir "check-test-env.ps1")
$out = @(& (Join-Path $toolsDir "check-test-env.ps1") *>&1 | ForEach-Object { "$_" }); $rc = $LASTEXITCODE
Remove-Item -LiteralPath (Join-Path $toolsDir "check-test-env.ps1")
Ok ($rc -eq 1 -and @($out | Where-Object { $_ -match '^tools\\build\.ps1: the entry in \$NoGuard names no file' }).Count -eq 1) "#150: an entry in `$NoGuard whose file is gone (the check reading its own checkout)" "exit $rc; $($out -join ' | ')"

New-Item -ItemType Directory -Force $e2e | Out-Null
[IO.File]::WriteAllText("$e2e\sshd.ps1", "`$remote = @{ USERPROFILE = 'C:\run\r'; HOME = 'C:\run\r' }`n`$S = @{ ListenerEnvironment = @{ ProgramFiles = 'C:\run\pf'; ProgramW6432 = 'C:\run\pf' } }`n")
$r = Invoke-Check
Ok ($r.Rc -eq 1 -and @($r.Out | Where-Object { $_ -match 'sshd\.ps1: the exemption for remote \(USERPROFILE\) matches nothing' }).Count -eq 1) "an exemption that matches nothing fails" "exit $($r.Rc); $($r.Out -join ' | ')"
Remove-Item -LiteralPath "$e2e\sshd.ps1"

[IO.File]::WriteAllText("$e2e\broken.ps1", "function {`n")
$r = Invoke-Check
Remove-Item -LiteralPath "$e2e\broken.ps1"
Ok ($r.Rc -eq 2 -and ($r.Out -join "`n") -match 'broken\.ps1:\d+: does not parse') "a file that does not parse: exit 2 and its name" "exit $($r.Rc); $($r.Out -join ' | ')"

$repo = Join-Path $PSScriptRoot ".."
$old = Join-Path $run "ssh-11e4044.ps1"; Assert-HaettyPath $old
$text = & git -C $repo show "11e4044:haetty/scripts/e2e/windows/ssh.ps1" 2>$null
if ($LASTEXITCODE -eq 0 -and $text) {
    [IO.File]::WriteAllLines($old, [string[]]$text)
    $r = Invoke-Check $tree @($old)
    Ok ($r.Rc -eq 1 -and @($r.Out | Where-Object { $_ -match 'ssh-11e4044\.ps1:95: the environment names ProgramFiles without ProgramW6432' }).Count -eq 1) "refused: ssh.ps1 as of 11e4044 (line 95, ProgramFiles without ProgramW6432)" "exit $($r.Rc); $($r.Out -join ' | ')"
} else { "SKIP ssh.ps1 as of 11e4044: this clone does not have that commit" }

$old = Join-Path $run "daemon-crash-62a029d.ps1"; Assert-HaettyPath $old
$text = & git -C $repo show "62a029d:haetty/scripts/e2e/windows/daemon-crash.ps1" 2>$null
if ($LASTEXITCODE -eq 0 -and $text) {
    [IO.File]::WriteAllLines($old, [string[]]$text)
    $r = Invoke-Check $tree @($old)
    Ok ($r.Rc -eq 1 -and @($r.Out | Where-Object { $_ -match 'daemon-crash-62a029d\.ps1: runs haetty without Set-HaettyClaudeGuard' }).Count -eq 1) "refused (#150): daemon-crash.ps1 as of 62a029d (it would start haetty with the real profile)" "exit $($r.Rc); $($r.Out -join ' | ')"
} else { "SKIP daemon-crash.ps1 as of 62a029d: this clone does not have that commit" }

$r = Invoke-Check $repo
Ok ($r.Rc -eq 0) "this checkout: $(@($r.Out)[-1])" ($r.Out -join ' | ')

"TOTAL check-test-env self-test: $script:passes passed, $script:fails failed"
Complete-HaettyRun $script:fails
exit $script:fails
