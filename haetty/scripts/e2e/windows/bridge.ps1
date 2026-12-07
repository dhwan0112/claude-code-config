<#
  `haetty bridge` through a real sshd on Windows: the test sshd of sshd.ps1 (Git for Windows' MSYS sshd.exe, run by
  the current user on 127.0.0.1, never as a service) and its two clients, Windows' own ssh.exe and Git's. No window,
  no key. Run it from the toolchain's environment (tools\windows-env.ps1: cargo builds the test):

    $env:HAETTY_TEST_TMP = "$env:PUBLIC\haetty-test"
    pwsh -NoProfile -File scripts\e2e\windows\bridge.ps1 [-GitRoot <Git for Windows>]

  The script owns the fixture and runs one Rust test, tests/bridge.rs `through_the_test_sshd_on_windows`, with the
  fixture's facts in HAETTY_TEST_SSHD_* (without them that test prints one SKIP line and passes). Before it, through a
  login: the remote side's HAETTY_* are the fixture's letter for letter and no `haetty` is on the login's PATH (the
  test puts the builds under test into the remote side's bin folder itself). The test checks every byte value both
  ways through ssh -T and the bridge (both clients; the console build and a windowed one), a second instance served
  through the bridge (sessions, a bridged session's environment, --observe, Report, another protocol version), a
  remote whose haetty ends without answering or is missing, and `haetty remote check` through Windows' ssh.exe (a host
  with daemon = yes; one without, which names the listener: no connection; one whose ssh config sets a RemoteCommand:
  no connection; the fixture's test-p, whose key asks for a passphrase that nobody can see: the 30 s limit and its
  line). Afterwards no process of the fixture is left and none showed a window. With HAETTY_TEST_BIN naming a release
  haetty.exe the test runs that build everywhere (the windowed rows are then the release build itself, not a debug
  copy marked windowed).

  The login shell here is MSYS bash, so the bridge's POSIX words are what runs; Windows' own sshd (cmd or PowerShell
  as the login shell) is not on this machine and none is installed. Exit code: the number of failed checks. Without
  Git for Windows' sshd.exe it says so and passes nothing.
#>
param([string]$GitRoot = "")
$ErrorActionPreference = "Continue"
. (Join-Path $PSScriptRoot "..\..\test-guard.ps1")
. (Join-Path $PSScriptRoot "sshd.ps1")
$run = Initialize-HaettyGuard -Name HAETTY_TEST_TMP
Set-HaettyClaudeGuard
$script:P = 0; $script:F = 0
function Ok($what) { $script:P++; Write-Host "PASS $what" }
function Bad($what, $why) { $script:F++; Write-Host "FAIL $what :: $why" }
function Plain([string]$Text) {
    $t = $Text -replace [regex]::Escape($env:HAETTY_REAL_HOME), '%USERPROFILE%'
    foreach ($n in $env:USERNAME, $env:COMPUTERNAME) { if ($n) { $t = $t -replace "(?i)\b$([regex]::Escape($n))\b", '<name>' } }
    $t
}

$tools = Get-TestSshdTools $GitRoot
if (-not $tools) {
    Write-Host "SKIP bridge.ps1: no Git for Windows sshd.exe (<Git>\usr\bin\sshd.exe)"
    Write-Host "TOTAL bridge.ps1: 0 passed, 0 failed"
    Complete-HaettyRun 0
    exit 0
}
if (-not $tools.WindowsSsh) { Write-Host "INFO no Windows ssh.exe: Git's ssh.exe only" }
$repo = (Resolve-Path (Join-Path $PSScriptRoot "..\..\..")).ProviderPath
$W = Join-Path $run "bridge"; Assert-HaettyPath $W
New-Item -ItemType Directory -Force $W | Out-Null
$S = $null
try {
    $S = Start-TestSshd -Dir "$W\sshd" -GitRoot $GitRoot -Passphrase "throwaway-$([IO.Path]::GetRandomFileName())" -RemoteEnv @{ HAETTY_TEST_BRIDGE_SET = "1" }
    foreach ($l in $S.Evidence) { Write-Host "INFO $(Plain $l)" }
    $rc = Join-Path $W "ssh_config_rc"
    $key = $S.UserKey -replace '\\', '/'
    $block = "  HostName 127.0.0.1`n  Port $($S.Port)`n  User $($S.User)`n  IdentityFile $key`n  BatchMode yes`n"
    Write-TestSshConfig $S $rc "Host test-rc`n$block  RemoteCommand echo not-haetty`nHost test-no`n$block" -NoDefaultIdentity
    foreach ($h in "test-rc", "test-no") { foreach ($l in (Test-TestSshConfigIsolation $S $h -Config $rc)) { Write-Host "INFO $(Plain $l)" } }

    $through = if ($tools.WindowsSsh) { $tools.WindowsSsh } else { $tools.GitSsh }
    $r = Invoke-TestSsh $S $through @("-T", $S.HostAlias, 'cmd //c set HAETTY_; printf "haetty=%s\n" "$(command -v haetty)"')
    $seen = @{}
    $found = ""
    foreach ($l in ($r.Out -split "`r?`n")) {
        if ($l -match '^(HAETTY_[A-Za-z0-9_]*)=(.*)$') { $seen[$Matches[1]] = $Matches[2] }
        if ($l -match '^haetty=(.*)$') { $found = $Matches[1] }
    }
    $want = @{}
    foreach ($k in $S.RemoteEnv.Keys) { if ("$k" -like "HAETTY_*") { $want["$k"] = [string]$S.RemoteEnv[$k] } }
    $off = @()
    foreach ($k in $want.Keys) { if ($seen[$k] -cne $want[$k]) { $off += "$k is '$($seen[$k])', not '$($want[$k])'" } }
    foreach ($k in $seen.Keys) { if (-not $want.ContainsKey($k)) { $off += "$k is set ('$($seen[$k])')" } }
    if ($found) { $off += "a haetty on the login's PATH: $found" }
    if ($r.Rc -ne 0 -or $off.Count) { throw "refusing: the remote login is not the fixture's (exit $($r.Rc)): $(Plain ($off -join '; ')) $(Plain $r.Err.Trim())" }
    Ok "the remote login (through $through): HAETTY_* letter for letter the fixture's ($($want.Count)), no haetty on its PATH"

    $environment = @{
        HAETTY_TEST_SSHD_CONFIG = $S.Config; HAETTY_TEST_SSHD_CONFIG_RC = $rc; HAETTY_TEST_SSHD_HOST = $S.HostAlias
        HAETTY_TEST_SSHD_SOCKET = $S.RemoteEnv["HAETTY_SOCKET"]; HAETTY_TEST_SSHD_BIN = $S.RemoteBin; HAETTY_TEST_SSHD_HOME = $S.RemoteHome
        HAETTY_TEST_SSHD_LOG = $S.Log; HAETTY_TEST_SSHD_CLIENT_HOME = $S.ClientHome; HAETTY_TEST_SSHD_GIT_SSH = $tools.GitSsh
        HAETTY_TEST_SSHD_WINDOWS_SSH = $(if ($tools.WindowsSsh) { $tools.WindowsSsh } else { "" })
    }
    foreach ($k in $environment.Keys) { [Environment]::SetEnvironmentVariable($k, [string]$environment[$k]) }
    Push-Location -LiteralPath $repo
    try {
        $out = & cargo test --target x86_64-pc-windows-gnu -p haetty-gui --test bridge through_the_test_sshd_on_windows -- --nocapture --test-threads=1 2>&1 | ForEach-Object { "$_" }
        $code = $LASTEXITCODE
    } finally { Pop-Location }
    foreach ($l in $out) { if ($l -notmatch '^\s+(Compiling|Checking|Fresh)\b') { Write-Host "  | $(Plain $l)" } }
    $ran = @($out | Where-Object { $_ -match '^test result: ok\. 1 passed;' }).Count -eq 1
    $skipped = @($out | Where-Object { $_ -match 'SKIP through_the_test_sshd_on_windows' }).Count
    if ($code -eq 0 -and $ran -and -not $skipped) { Ok "tests/bridge.rs through_the_test_sshd_on_windows" }
    else { Bad "tests/bridge.rs through_the_test_sshd_on_windows" "cargo test ended with $code (ran: $ran, skipped: $skipped)" }

    $shown = @(Get-TestSshdWindows $S)
    if ($shown.Count -eq 0) { Ok "no process of the fixture showed a window" } else { Bad "windows" ($shown -join '; ') }
} catch {
    Bad "bridge.ps1" (Plain "$_")
} finally {
    if ($S) {
        $left = @(Stop-TestSshd $S)
        if ($left.Count -eq 0) { Ok "Stop-TestSshd: no process of the fixture left (the remote daemon included)" } else { Bad "Stop-TestSshd" "left: $($left -join ', ')" }
    }
}
Write-Host "TOTAL bridge.ps1: $script:P passed, $script:F failed"
Complete-HaettyRun $script:F
exit $script:F
