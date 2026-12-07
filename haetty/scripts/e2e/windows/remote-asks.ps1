<#
  A remote tab's ssh.exe asking on the tab's line, with the real ssh.exe (design/14 §14.8, decision 20). No window,
  no key: the link of a remote tab (crates\haetty-gui\src\bridges.rs) is driven by the unit test
  bridges::tests::on_a_console::the_real_ssh_s_questions_wait_on_the_line, which only runs when this script names
  it a host.

    $env:HAETTY_TEST_TMP = "$env:PUBLIC\haetty-test"
    pwsh -NoProfile -File scripts\e2e\windows\remote-asks.ps1 [-GitRoot <Git for Windows>]

  The run is isolated as the gate's tests are (tools\windows-env.ps1, Enter-HaettyTestEnv). The remote is scripts\e2e\windows\sshd.ps1's test sshd on 127.0.0.1 (Git for Windows' sshd.exe, run by the current
  user) with -AskHostKey (the client's known_hosts is empty) and a key locked by a passphrase made up for this run
  (host test-p). The client is Windows' own ssh.exe, started by the link on a console of its own, in Windows' own
  console host and in the one haetty ships. What the test checks for each: the host-key question on the link's line,
  `yes` taken, the passphrase question, a wrong passphrase asked for again, the right one logging in (what runs on the
  other side joins its pipes with a daemon of the test's process, which answers), the link's end ending ssh.exe; then
  three wrong passphrases: "the login was refused", no retry by itself; and neither a question nor an answer in the
  window's log or the daemon's event log. This script checks the sshd's side: one connection for each attempt, one
  login for each right passphrase, nothing left running.

  It needs cargo (tools\windows-env.ps1 sets the toolchain when RUSTUP_TOOLCHAIN is not set) and builds the test
  executable of haetty-gui when it is not built (minutes then, about a minute otherwise). Without Git for Windows'
  sshd.exe or without Windows' ssh.exe it says so and passes nothing. Exit code: the number of failed checks.
#>
param([string]$GitRoot = "")
$ErrorActionPreference = "Continue"
. (Join-Path $PSScriptRoot "..\..\..\tools\windows-env.ps1")
. (Join-Path $PSScriptRoot "sshd.ps1")
if (-not $env:RUSTUP_TOOLCHAIN) { [void](Set-HaettyBuildEnv) }
$run = Enter-HaettyTestEnv
$script:P = 0; $script:F = 0
function Ok($what) { $script:P++; Write-Host "PASS $what" }
function Bad($what, $why) { $script:F++; Write-Host "FAIL $what :: $why" }
function Plain([string]$Text) {
    $t = $Text -replace [regex]::Escape($env:HAETTY_REAL_HOME), '%USERPROFILE%'
    foreach ($n in $env:USERNAME, $env:COMPUTERNAME) { if ($n) { $t = $t -replace "(?i)\b$([regex]::Escape($n))\b", '<name>' } }
    $t
}
function Finish { Write-Host "TOTAL remote-asks.ps1: $script:P passed, $script:F failed"; Complete-HaettyRun $script:F; exit $script:F }

$tools = Get-TestSshdTools $GitRoot
if (-not $tools) { Write-Host "SKIP remote-asks.ps1: no Git for Windows sshd.exe (<Git>\usr\bin\sshd.exe)"; Finish }
if (-not $tools.WindowsSsh) { Write-Host "SKIP remote-asks.ps1: no Windows ssh.exe ($env:SystemRoot\System32\OpenSSH\ssh.exe)"; Finish }
$cargo = (Get-Command cargo.exe -CommandType Application -ErrorAction SilentlyContinue | Select-Object -First 1).Source
if (-not $cargo) { Bad "cargo" "not on PATH (tools\windows-env.ps1)"; Finish }
$W = Join-Path $run "remote-asks"; Assert-HaettyPath $W
New-Item -ItemType Directory -Force $W | Out-Null
$passphrase = "pw " + [IO.Path]::GetRandomFileName().Replace('.', '')
$test = "bridges::tests::on_a_console::the_real_ssh_s_questions_wait_on_the_line"
$S = $null
try {
    $S = Start-TestSshd -Dir (Join-Path $W "s") -Passphrase $passphrase -AskHostKey -GitRoot $GitRoot
    Ok "the test sshd is up on 127.0.0.1:$($S.Port) with an empty known_hosts and a locked key, and its probe passed"
    foreach ($l in $S.Evidence) { Write-Host "INFO $(Plain $l)" }
    $version = (Complete-TestSshdTool (Start-TestSshdTool $tools.WindowsSsh @("-V"))).Err.Trim()
    Write-Host "INFO the link's ssh: $($tools.WindowsSsh) ($version)"
    $named = Join-Path $W "named.txt"
    [IO.File]::WriteAllText($named, (@($tools.WindowsSsh, $S.Config, "test-p", $passphrase, $S.KnownHosts) -join "`n") + "`n")
    $before = (Get-TestSshdListening $S.Log $S.Port).Text.Length
    $client = @{ HAETTY_TEST_REAL_SSH = $named; SSH_AUTH_SOCK = $null; SSH_AGENT_PID = $null; SSH_ASKPASS = $null; SSH_ASKPASS_REQUIRE = $null; DISPLAY = $null }
    $arguments = @("test", "--target", $script:HaettyTarget, "-p", "haetty-gui", "--bin", "haetty", $test, "--", "--exact", "--nocapture")
    $ran = Complete-TestSshdTool (Start-TestSshdTool $cargo $arguments $client) 1800000
    $said = @(($ran.Out + "`n" + $ran.Err) -split "`r?`n")
    $steps = @($said | Where-Object { $_ -like "REAL *" })
    foreach ($l in $steps) { Ok (Plain $l.Substring(5)) }
    $passed = @($said | Where-Object { $_ -match '^test result: ok\. 1 passed' }).Count -eq 1
    if ($ran.Rc -eq 0 -and $passed -and $steps.Count -eq 13) { Ok "the link's test passed with every step (cargo test $test)" }
    else { Bad "the link's test" "exit $($ran.Rc), timed out: $($ran.TimedOut), $($steps.Count) of 13 steps; its end: $(Plain ((@($said | Where-Object { $_.Trim() }) | Select-Object -Last 12) -join ' | '))" }
    $log = (Get-TestSshdListening $S.Log $S.Port).Text.Substring($before)
    $connections = [regex]::Matches($log, 'Connection from 127\.0\.0\.1 ').Count
    $logins = [regex]::Matches($log, 'Accepted publickey for ').Count
    if ($connections -eq 4 -and $logins -eq 2) { Ok "the sshd saw 4 connections, one for each attempt (no retry by itself), and 2 logins, one for each right passphrase" }
    else { Bad "the sshd's log" "$connections connections and $logins logins (4 and 2 wanted)" }
    $known = (Get-Content -LiteralPath $S.KnownHosts -Raw -ErrorAction SilentlyContinue) + ""
    if ($known -match '^\[127\.0\.0\.1\]:\d+ ') { Ok "known_hosts in the fixture's folder holds the host's key after the typed yes" } else { Bad "known_hosts" "$($known.Length) bytes" }
} catch {
    Bad "script error" "$($_.InvocationInfo.ScriptName):$($_.InvocationInfo.ScriptLineNumber): $(Plain $_.Exception.Message)"
} finally {
    if ($S) {
        $left = @(Stop-TestSshd $S)
        if ($left.Count -eq 0) { Ok "Stop-TestSshd: nothing of the fixture is left running" } else { Bad "leftovers" "$($left -join ' ')" }
    }
}
Finish
