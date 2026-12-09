<#
  Remote-daemon tabs on Windows (stage R2, design/14 §14.8–§14.9; the counterpart of scripts/e2e/remote.sh). The
  remote is a second haetty instance on this machine (its own pipe, state, config and home in the run folder) behind
  the test sshd of sshd.ps1 (Git for Windows' MSYS sshd.exe on 127.0.0.1, run by the current user, a POSIX login
  shell), with `ssh-host.NAME.daemon = yes`; the local side is a dev instance of the same run folder.

    $env:HAETTY_TEST_TMP = "$env:PUBLIC\haetty-test"
    pwsh -NoProfile -File scripts\e2e\windows\remote.ps1 [-Exe <haetty.exe>] [-GitRoot <Git for Windows>]

  No window, no key (about three minutes, a build included). It builds the debug haetty.exe (the
  remote's haetty, unless -Exe names one) and haetty-gui's unit tests (tools\windows-env.ps1's toolchain must be on
  PATH), starts the fixture, checks through a login that the remote side's HAETTY_* are the fixture's letter for letter
  and no haetty is on its PATH, and runs the unit test app_remote::through_sshd::remote_tabs_through_the_test_sshd
  with the fixture's facts in HAETTY_TEST_REMOTE_*: the window's own link (bridges::Link, the bridge command the
  window makes, Windows' own ssh.exe on a console without a window) and one loop that plays the window's part. In
  remote.sh's order, as far as it goes without a window: connect; a cmd.exe tab on the remote, typed keys and its
  screen, the remote login's environment and folder; the drop (the connection's sshd.exe ended by PID and start time,
  the listener stopped): `connection lost · reconnecting`, the remote session and its program running on, seen on the
  remote daemon itself, a key typed during the drop never arriving; the listener back: the link back by itself to the
  same sessions and rows; a silent drop (the connection's sshd.exe suspended): lost after 45 s by the ping; refusals
  that stop the retries (a changed host key, a login key no longer authorized, a remote haetty of another protocol):
  the line, no new connection in the listener's log for 20 s, Enter connecting again; test-p's passphrase question
  on the link's line and the typed answer logging in; the tab set with host and remote session id and a window
  started again reattaching both; a host without daemon = yes getting no bridge. The test asks this script for the
  fixture's part (CMD lines on its output, DONE lines on its input); each of its CHECK lines is a check here.

  Exit code: the number of failed checks. Without Git for Windows' sshd.exe: one SKIP line, exit 0.
#>
param([string]$Exe = "", [string]$GitRoot = "")
$ErrorActionPreference = "Continue"
. (Join-Path $PSScriptRoot "..\..\test-guard.ps1")
. (Join-Path $PSScriptRoot "sshd.ps1")
foreach ($h in (Join-Path $PSScriptRoot "..\..\..\tools\heavy.ps1"), (Join-Path $PSScriptRoot "heavy.ps1")) { if (Test-Path $h) { . $h; break } }
if (-not (Get-Command Enter-HaettyHeavy -ErrorAction SilentlyContinue)) { Write-Host "remote.ps1: tools\heavy.ps1 not found"; exit 2 }
Enter-HaettyHeavy "remote.ps1"
. (Join-Path $PSScriptRoot "count.ps1")
$script:RealNames = @($env:USERNAME, $env:COMPUTERNAME)
function Plain([string]$Text) {
    $t = $Text -replace [regex]::Escape($env:HAETTY_REAL_HOME), '%USERPROFILE%' -replace [regex]::Escape(($env:HAETTY_REAL_HOME -replace '\\', '/')), '%USERPROFILE%'
    foreach ($n in $script:RealNames) { if ($n) { $t = $t -replace "(?i)\b$([regex]::Escape($n))\b", '<name>' } }
    $t
}
function Finish { Write-Host "TOTAL remote.ps1: $(Get-HaettyPassed) passed, $(Get-HaettyFailed) failed"; Complete-HaettyRun (Get-HaettyFailed); exit (Get-HaettyFailed) }

if (-not ('HaettyTestFreeze' -as [type])) {
    Add-Type -TypeDefinition @'
using System; using System.Runtime.InteropServices;
public static class HaettyTestFreeze {
  [DllImport("kernel32.dll", SetLastError = true)] static extern IntPtr OpenProcess(uint access, bool inherit, int pid);
  [DllImport("ntdll.dll")] static extern int NtSuspendProcess(IntPtr process);
  [DllImport("kernel32.dll")] static extern bool CloseHandle(IntPtr h);
  public static int Suspend(int pid) {
    IntPtr h = OpenProcess(0x0800, false, pid);
    if (h == IntPtr.Zero) return -1;
    try { return NtSuspendProcess(h); } finally { CloseHandle(h); }
  }
}
'@
}

$me = [Security.Principal.WindowsIdentity]::GetCurrent()
$elevated = ([Security.Principal.WindowsPrincipal]$me).IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)
Write-Host "INFO run as: $(if ($elevated) { 'an administrator (elevated)' } else { 'not elevated' }), pwsh $($PSVersionTable.PSVersion)"
$tools = Get-TestSshdTools $GitRoot
if (-not $tools) { Write-Host "SKIP remote.ps1: no Git for Windows sshd.exe (<Git>\usr\bin\sshd.exe)"; Write-Host "TOTAL remote.ps1: 0 passed, 0 failed"; exit 0 }
$ssh = if ($tools.WindowsSsh) { $tools.WindowsSsh } else { $tools.GitSsh }
$repo = (Resolve-Path (Join-Path $PSScriptRoot "..\..\..")).ProviderPath
$run = Initialize-HaettyGuard -Name HAETTY_TEST_TMP
Set-HaettyClaudeGuard
$W = Join-Path $run "remote"; Assert-HaettyPath $W
foreach ($d in $W, "$W\local\state\tabs", "$W\local\cfg", "$W\local\pf", "$W\local\home") { New-Item -ItemType Directory -Force $d | Out-Null }

function Build-Tests {
    $triple = "x86_64-pc-windows-gnu"
    $script:TestExe = $null
    if (-not (Get-Command cargo -CommandType Application -ErrorAction SilentlyContinue)) { return "no cargo on PATH (tools\windows-env.ps1 puts it there)" }
    Push-Location -LiteralPath $repo
    try {
        if (-not $Exe) {
            $out = & cargo build --target $triple -p haetty-gui --bin haetty 2>&1 | ForEach-Object { "$_" }
            if ($LASTEXITCODE -ne 0) { return "cargo build: $(($out | Select-Object -Last 3) -join ' | ')" }
            $script:Exe = Join-Path ((& cargo metadata --format-version 1 --no-deps | ConvertFrom-Json).target_directory) "$triple\debug\haetty.exe"
        }
        $json = & cargo test --target $triple -p haetty-gui --bin haetty --no-run --message-format=json 2>$null
        if ($LASTEXITCODE -ne 0) { return "cargo test --no-run ended with $LASTEXITCODE" }
        foreach ($l in $json) {
            if ($l -notmatch '"reason":"compiler-artifact"' -or $l -notmatch '"executable":"') { continue }
            $a = $l | ConvertFrom-Json
            if ($a.target.name -eq "haetty" -and $a.profile.test -and $a.executable) { $script:TestExe = $a.executable }
        }
    } finally { Pop-Location }
    if (-not $script:TestExe) { return "no unit test executable of haetty-gui's bin in cargo's output" }
    ""
}

# test-w: a Windows host whose login shell is cmd.exe, as Windows' own OpenSSH server has it by default. This machine
# has no such server; its stand-in is a key of its own in authorized_keys whose forced command hands the client's
# command to cmd.exe (written into a .cmd file, run with `cmd.exe /d /c FILE`: MSYS would quote the words in its own
# way on a command line, which cmd does not read). Win32-OpenSSH's own form, `cmd.exe /c "WORDS"`, is what
# remote::tests::each_login_shell_starts_haetty_bridge_once_from_the_install_place_or_path runs. The client config of
# this script names test-a, test-p and test-w and keeps everything in the fixture's folder.
function Add-CmdHost {
    $key = "$($S.Dir)\k\win"
    $r = Complete-TestSshdTool (Start-TestSshdTool $tools.Keygen @("-q", "-t", "ed25519", "-N", "", "-C", "test-win", "-f", ($key -replace '\\', '/')) $S.ListenerEnvironment -OnlyEnvironment)
    if ($r.Rc -ne 0) { throw "ssh-keygen: $($r.Err.Trim())" }
    Protect-TestSshFile $key
    $login = "$($S.Dir)\cmdlogin.sh"
    $text = 'f="$HOME/cmdlogin-$$.cmd"' + "`n" + 'printf ''@%s\r\n'' "$SSH_ORIGINAL_COMMAND" > "$f"' + "`n" + 'exec cmd.exe //d //c "$(cygpath -w "$f")"' + "`n"
    [IO.File]::WriteAllText($login, $text)
    $pub = (Get-Content -LiteralPath "$key.pub" -Raw).Trim()
    [IO.File]::AppendAllText($S.AuthorizedKeys, "command=""sh $(ConvertTo-TestSshdPosix $login)"",no-pty,no-port-forwarding $pub`n")
    $block = { param($alias, $k, $batch) "Host $alias`n  HostName 127.0.0.1`n  Port $($S.Port)`n  User $($S.User)`n  IdentityFile $($k -replace '\\', '/')`n  BatchMode $batch`n" }
    $script:Config = "$W\ssh_config"
    Write-TestSshConfig $S $script:Config ((& $block "test-a" $S.UserKey "yes") + (& $block "test-p" $S.LockedKey "no") + (& $block "test-w" $key "yes")) -NoDefaultIdentity
    foreach ($h in "test-a", "test-p", "test-w") { foreach ($l in (Test-TestSshConfigIsolation $S $h -Config $script:Config)) { Write-Host "INFO $(Plain $l)" } }
    $r = Invoke-TestSsh $S $ssh @("-T", "test-w", "echo cmd-login=%COMSPEC% ver=%CMDEXTVERSION%") -Config $script:Config
    if ($r.Rc -ne 0 -or $r.Out -notmatch 'cmd-login=\S*cmd\.exe ver=\d') { throw "test-w's login does not run cmd.exe: exit $($r.Rc): $(Plain $r.Out.Trim()) $(Plain $r.Err.Trim())" }
    Ok "test-w: a login whose command cmd.exe runs ($(Plain $r.Out.Trim()))"
}

function Invoke-Fixture([string]$What) {
    switch ($What) {
        "drop" { Stop-TestSshdListener $S; $n = Stop-TestSshdConnection $S; return "$n connection process(es) of sshd.exe ended by PID and start time, the listener stopped" }
        "up" { if (-not (Start-TestSshdListener $S)) { throw "port $($S.Port) was taken" }; [void](Test-TestSshdListener $S); return "the listener on 127.0.0.1:$($S.Port) again" }
        "kick" { $n = Stop-TestSshdConnection $S; return "$n connection process(es) ended" }
        "freeze" {
            $script:Frozen = @(Get-TestSshdConnection $S)
            $done = 0
            foreach ($c in $script:Frozen) {
                $p = Get-Process -Id $c.Id -ErrorAction SilentlyContinue
                if ($p -and $p.StartTime -eq $c.Start -and [HaettyTestFreeze]::Suspend($c.Id) -eq 0) { $done++ }
            }
            if (-not $done) { throw "no connection to suspend" }
            return "$done connection process(es) of sshd.exe suspended, none closed"
        }
        "thaw-end" { $n = 0; foreach ($c in $script:Frozen) { if (Stop-TestSshdProcess $c.Id $c.Start) { $n++ } }; return "the $n suspended process(es) ended by PID and start time" }
        "hostkey" {
            Copy-Item -LiteralPath $S.HostKey "$($S.HostKey).kept" -Force; Copy-Item -LiteralPath "$($S.HostKey).pub" "$($S.HostKey).pub.kept" -Force
            $new = "$($S.Dir)\k\host-other"
            $r = Complete-TestSshdTool (Start-TestSshdTool $tools.Keygen @("-q", "-t", "ed25519", "-N", "", "-C", "test-host-other", "-f", ($new -replace '\\', '/')) $S.ListenerEnvironment -OnlyEnvironment)
            if ($r.Rc -ne 0) { throw "ssh-keygen: $($r.Err.Trim())" }
            Stop-TestSshdListener $S; [void](Stop-TestSshdConnection $S)
            Copy-Item -LiteralPath $new $S.HostKey -Force; Copy-Item -LiteralPath "$new.pub" "$($S.HostKey).pub" -Force; Protect-TestSshFile $S.HostKey
            if (-not (Start-TestSshdListener $S)) { throw "port $($S.Port) was taken" }
            return "another host key, the listener restarted on the same port; known_hosts unchanged"
        }
        "hostkey-back" {
            Stop-TestSshdListener $S
            Copy-Item -LiteralPath "$($S.HostKey).kept" $S.HostKey -Force; Copy-Item -LiteralPath "$($S.HostKey).pub.kept" "$($S.HostKey).pub" -Force; Protect-TestSshFile $S.HostKey
            if (-not (Start-TestSshdListener $S)) { throw "port $($S.Port) was taken" }
            return "the known host key again"
        }
        "unauth" {
            $script:Authorized = [IO.File]::ReadAllText($S.AuthorizedKeys)
            $user = (Get-Content -LiteralPath "$($S.UserKey).pub" -Raw).Trim()
            [IO.File]::WriteAllText($S.AuthorizedKeys, (($script:Authorized -split "`n" | Where-Object { $_.Trim() -and $_.Trim() -ne $user }) -join "`n") + "`n")
            $n = Stop-TestSshdConnection $S
            return "the login key taken out of authorized_keys, $n connection process(es) ended"
        }
        "auth" { [IO.File]::WriteAllText($S.AuthorizedKeys, $script:Authorized); return "authorized_keys as before" }
        default { throw "unknown: $What" }
    }
}

function Invoke-WindowlessHalf {
    $why = Build-Tests
    if ($why) { Bad "build" $why; return }
    Ok "built: the remote's haetty $(Plain $Exe) and the unit tests $(Plain $script:TestExe)"
    $through = $ssh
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

    $psi = [System.Diagnostics.ProcessStartInfo]::new($script:TestExe)
    foreach ($a in "app::app_remote::through_sshd::remote_tabs_through_the_test_sshd", "--exact", "--nocapture", "--test-threads=1") { [void]$psi.ArgumentList.Add($a) }
    $psi.UseShellExecute = $false; $psi.CreateNoWindow = $true; $psi.WorkingDirectory = $W
    $psi.RedirectStandardInput = $true; $psi.RedirectStandardOutput = $true; $psi.RedirectStandardError = $true
    $psi.StandardOutputEncoding = [Text.Encoding]::UTF8; $psi.StandardErrorEncoding = [Text.Encoding]::UTF8
    foreach ($k in "SSH_AUTH_SOCK", "SSH_AGENT_PID", "SSH_ASKPASS", "SSH_ASKPASS_REQUIRE", "DISPLAY", "HAETTY_SESSION_ID", "HAETTY_PROXY_DIR", "HAETTY_PROXIED") { [void]$psi.Environment.Remove($k) }
    $local = @{
        HAETTY_INSTANCE = "dev"; HAETTY_SOCKET = "\\.\pipe\haetty-test-remote-local-$PID"; HAETTY_STATE_DIR = "$W\local\state"; HAETTY_CONFIG_DIR = "$W\local\cfg"
        HAETTY_SSH_CONFIG = $script:Config; HOME = $S.ClientHome; ProgramFiles = "$W\local\pf"; ProgramW6432 = "$W\local\pf"; "ProgramFiles(x86)" = "$W\local\pf"
        PATH = "$(Split-Path $ssh);$env:PATH"; HAETTY_TEST_REMOTE_LOCAL_ONLY = "local"
        HAETTY_TEST_REMOTE_DIR = $S.Dir; HAETTY_TEST_REMOTE_HOST = $S.HostAlias; HAETTY_TEST_REMOTE_LOCKED = "test-p"; HAETTY_TEST_REMOTE_CMD_HOST = "test-w"; HAETTY_TEST_REMOTE_PASSPHRASE = $script:Passphrase
        HAETTY_TEST_REMOTE_SOCKET = $S.RemoteEnv["HAETTY_SOCKET"]; HAETTY_TEST_REMOTE_BIN = $S.RemoteBin; HAETTY_TEST_REMOTE_HOME = $S.RemoteHome
        HAETTY_TEST_REMOTE_EXE = $Exe; HAETTY_TEST_REMOTE_LOG = $S.Log; HAETTY_TEST_REMOTE_SSH = $ssh
    }
    foreach ($k in $local.Keys) { $psi.Environment[$k] = [string]$local[$k] }
    $t = [System.Diagnostics.Process]::Start($psi)
    $err = $t.StandardError.ReadToEndAsync()
    $end = (Get-Date).AddMinutes(15)
    $passed = $false
    while ($true) {
        $next = $t.StandardOutput.ReadLineAsync()
        $left = [int][Math]::Max(1, ($end - (Get-Date)).TotalMilliseconds)
        if (-not $next.Wait($left)) { Bad "the test" "no end within 15 minutes"; try { $t.Kill() } catch {}; break }
        $line = $next.Result
        if ($null -eq $line) { break }
        if ($line -match '^CMD (\S+)$') {
            $what = $Matches[1]
            try { $said = Invoke-Fixture $what; Write-Host "  | fixture ${what}: $(Plain $said)"; $t.StandardInput.WriteLine("DONE $what $said") }
            catch { Write-Host "  | fixture ${what} failed: $(Plain "$_")"; $t.StandardInput.WriteLine("FAILED $what $_") }
            $t.StandardInput.Flush()
        } elseif ($line -match '^CHECK (.*)$') { Ok (Plain $Matches[1]) }
        elseif ($line -match '^test result: ok\. 1 passed;') { $passed = $true; Write-Host "  | $line" }
        elseif ($line -match '\S') { Write-Host "  | $(Plain $line)" }
    }
    [void]$t.WaitForExit(30000)
    $said = if ($err.Wait(10000)) { $err.Result } else { "" }
    foreach ($l in ($said -split "`r?`n" | Where-Object { $_ -match '\S' } | Select-Object -Last 15)) { Write-Host "  ! $(Plain $l)" }
    if ($t.HasExited -and $t.ExitCode -eq 0 -and $passed) { Ok "the unit test ran to its end (exit 0)" }
    else { Bad "the unit test" "exit $(if ($t.HasExited) { $t.ExitCode } else { 'none' }), finished: $passed" }
}

$S = $null
try {
    $script:Passphrase = "pw-$([IO.Path]::GetRandomFileName().Replace('.', ''))"
    $S = Start-TestSshd -Dir "$W\s" -Passphrase $script:Passphrase -GitRoot $GitRoot
    foreach ($l in $S.Evidence) { Write-Host "INFO $(Plain $l)" }
    Ok "the test sshd on 127.0.0.1:$($S.Port), its probe passed; the link's ssh: $ssh"
    Add-CmdHost
    Invoke-WindowlessHalf
    $shown = @(Get-TestSshdWindows $S)
    if ($shown.Count -eq 0) { Ok "no process of the fixture showed a window" } else { Bad "windows" ($shown -join '; ') }
} catch {
    Bad "remote.ps1" "$($_.InvocationInfo.ScriptLineNumber): $(Plain "$_")"
} finally {
    if ($S) {
        $left = @(Stop-TestSshd $S)
        if ($left.Count -eq 0) { Ok "Stop-TestSshd: no process of the fixture left (the remote daemon and its sessions included)" } else { Bad "Stop-TestSshd" "left: $($left -join ', ')" }
    }
}
Finish
