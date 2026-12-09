<#
  Remote-daemon tabs on Windows (stage R2, design/14 §14.8–§14.9; the counterpart of scripts/e2e/remote.sh). The
  remote is a second haetty instance on this machine (its own pipe, state, config and home in the run folder) behind
  the test sshd of sshd.ps1 (Git for Windows' MSYS sshd.exe on 127.0.0.1, run by the current user, a POSIX login
  shell), with `ssh-host.NAME.daemon = yes`; the local side is a dev instance of the same run folder.

    $env:HAETTY_TEST_TMP = "$env:PUBLIC\haetty-test"
    pwsh -NoProfile -File scripts\e2e\windows\remote.ps1 [-Exe <haetty.exe>] [-GitRoot <Git for Windows>]

  No window, no key (about three minutes, a build included). It builds the debug haetty.exe (the
  remote's haetty, unless -Exe names one; haetty-headless.exe beside it, for the remote daemon's claude proxy) and
  haetty-gui's unit tests with tools\windows-env.ps1's toolchain (its tools must be installed), starts the fixture,
  checks through a login that the remote side's HAETTY_* are the fixture's letter for letter and no haetty is on its
  PATH, and runs the unit test app_remote::through_sshd::remote_tabs_through_the_test_sshd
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

  -Window adds, after that, what needs the haetty window in the foreground (lib.ps1's rules: an idle desktop, else SKIP
  with exit 77; it stops at any input that is not its own; about eight minutes more). It needs -Exe, a release
  haetty.exe (the window, and the remote's haetty). The window is a dev instance of the run folder whose programs see
  ProgramFiles there and no tailscale.exe; its config: test-w (a login that runs cmd.exe) with daemon = yes, shell =
  cmd, a folder with a space and no ssh-host.test-w.command (so `c` runs `claude` there: the remote daemon's claude
  proxy, which starts the remote's fake claude.cmd); test-p with daemon = yes; test-n
  without. In remote.sh's order: Enter on test-w on the Hosts screen: the bridge connects, a cmd.exe tab of the remote
  daemon (no new session in the local one), the host and the remote session id in the tab set, typed keys there,
  the remote login's environment; the remote tab's sidebar (R3): the remote's task records, tools and git changes,
  not this machine's; the drop (the connection's sshd.exe ended by PID and start time, the listener stopped): the
  remote program running on, a key typed then dropped with a note and never arriving; the listener back: the tab
  reconnected by itself to the same session and rows; `c`: the fake claude on the remote reports through the
  remote's hooks and the window hears it through the bridge; the window started again reattaching the remote
  sessions from the tab set; test-p's passphrase question on the tab's line and the typed answer logging in, the
  answer and the question in no log; test-n: a plain ssh tab, no bridge. Frames: $W\remote-tab.ppm, lost.ppm,
  passphrase.ppm (the host in the tab name, `connection lost · reconnecting`, the question on the tab's line); the
  host in the tab name is kept as a frame only, no check reads it. ssh's arguments (-T, no forwarding, no option of
  haetty's own), which remote.sh reads from its fake ssh, are checked by remote::tests on bridge_command, the function
  both halves connect with; Windows' own ssh.exe here logs no arguments.

  test-w: a Windows host whose login shell is cmd.exe, as Windows' own OpenSSH server has it by default. This machine
  has no such server; its stand-in is a key of its own in authorized_keys whose forced command hands the client's
  command to cmd.exe (written into a .cmd file, run with `cmd.exe /d /c FILE`: MSYS would quote the words in its own
  way on a command line, which cmd does not read). Win32-OpenSSH's own form, `cmd.exe /c "WORDS"`, is what
  remote::tests::each_login_shell_starts_haetty_bridge_once_from_the_install_place_or_path runs. The client config of
  this script names test-a, test-p, test-w and test-n (a plain host for the window half) and keeps everything in the
  fixture's folder.

  Exit code: the number of failed checks (with -Window also 77 and 2, as lib.ps1 gives them). Without Git for
  Windows' sshd.exe: one SKIP line, exit 0.
#>
param([string]$Exe = "", [string]$GitRoot = "", [switch]$Window)
$ErrorActionPreference = "Continue"
. (Join-Path $PSScriptRoot "..\..\test-guard.ps1")
. (Join-Path $PSScriptRoot "sshd.ps1")
if ($Window) {
    if (-not $Exe) { Write-Host "remote.ps1: -Window needs -Exe <a release haetty.exe>"; exit 2 }
    $Exe = (Resolve-Path -LiteralPath $Exe).ProviderPath
    . (Join-Path $PSScriptRoot "lib.ps1")
    . (Join-Path $PSScriptRoot "kit.ps1")
    Require-Idle
} else {
    foreach ($h in (Join-Path $PSScriptRoot "..\..\..\tools\heavy.ps1"), (Join-Path $PSScriptRoot "heavy.ps1")) { if (Test-Path $h) { . $h; break } }
    if (-not (Get-Command Enter-HaettyHeavy -ErrorAction SilentlyContinue)) { Write-Host "remote.ps1: tools\heavy.ps1 not found"; exit 2 }
    Enter-HaettyHeavy "remote.ps1"
}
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
foreach ($d in $W, "$W\local\state\tabs", "$W\local\cfg", "$W\local\claude", "$W\local\pf", "$W\local\home") { New-Item -ItemType Directory -Force $d | Out-Null }

function Build-Tests {
    $triple = "x86_64-pc-windows-gnu"
    $script:TestExe = $null
    try { . (Join-Path $repo "tools\windows-env.ps1"); [void](Set-HaettyBuildEnv) } catch { return "tools\windows-env.ps1: $($_.Exception.Message)" }
    if (-not (Get-Command cargo -CommandType Application -ErrorAction SilentlyContinue)) { return "no cargo on PATH after tools\windows-env.ps1" }
    Push-Location -LiteralPath $repo
    try {
        if (-not $Exe) {
            $out = & cargo build --target $triple -p haetty-gui --bin haetty 2>&1 | ForEach-Object { "$_" }
            if ($LASTEXITCODE -ne 0) { return "cargo build: $(($out | Select-Object -Last 3) -join ' | ')" }
            $out = & cargo build --target $triple -p haetty-headless 2>&1 | ForEach-Object { "$_" }
            if ($LASTEXITCODE -ne 0) { return "cargo build haetty-headless: $(($out | Select-Object -Last 3) -join ' | ')" }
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
    Write-TestSshConfig $S $script:Config ((& $block "test-a" $S.UserKey "yes") + (& $block "test-p" $S.LockedKey "no") + (& $block "test-w" $key "yes") + (& $block "test-n" $S.UserKey "yes")) -NoDefaultIdentity
    foreach ($h in "test-a", "test-p", "test-w", "test-n") { foreach ($l in (Test-TestSshConfigIsolation $S $h -Config $script:Config)) { Write-Host "INFO $(Plain $l)" } }
    $r = Invoke-TestSsh $S $ssh @("-T", "test-w", "echo cmd-login=%COMSPEC% ver=%CMDEXTVERSION%") -Config $script:Config
    if ($r.Rc -ne 0 -or $r.Out -notmatch 'cmd-login=\S*cmd\.exe ver=\d') { throw "test-w's login does not run cmd.exe: exit $($r.Rc): $(Plain $r.Out.Trim()) $(Plain $r.Err.Trim())" }
    Ok "test-w: a login whose command cmd.exe runs ($(Plain $r.Out.Trim()))"
}

function Write-FakeClaude {
    $script:Sid = "6c1a7f3e-2b40-4e0f-9d55-0a2f1c3e4b5d"
    $script:FakeClaude = Join-Path $S.RemoteHome "fakeclaude.ps1"
    $body = @'
[Console]::InputEncoding = New-Object System.Text.UTF8Encoding $false
$base = @{ session_id = '<<SID>>'; transcript_path = '<<HOME>>\t.jsonl'; cwd = '<<HOME>>' }
function Send-Hook([string]$Name, [hashtable]$More) {
    $j = @{}; foreach ($k in $base.Keys) { $j[$k] = $base[$k] }; foreach ($k in $More.Keys) { $j[$k] = $More[$k] }
    $psi = New-Object System.Diagnostics.ProcessStartInfo '<<HAETTY>>'
    $psi.Arguments = "hook $Name"; $psi.UseShellExecute = $false; $psi.RedirectStandardInput = $true; $psi.CreateNoWindow = $true
    $p = [System.Diagnostics.Process]::Start($psi)
    $p.StandardInput.Write(($j | ConvertTo-Json -Compress)); $p.StandardInput.Close()
    [void]$p.WaitForExit(10000)
}
Send-Hook "SessionStart" @{ source = "startup"; model = "claude-haiku-5-5" }
Send-Hook "UserPromptSubmit" @{}
Write-Host "fake claude on the remote"
[void][Console]::ReadLine()
Send-Hook "SessionEnd" @{ reason = "prompt_input_exit" }
'@
    [IO.File]::WriteAllText($script:FakeClaude, $body.Replace('<<SID>>', $script:Sid).Replace('<<HOME>>', $S.RemoteHome).Replace('<<HAETTY>>', (Join-Path $S.RemoteBin "haetty.exe")))
    [IO.File]::WriteAllText((Join-Path $S.RemoteBin "claude.cmd"), "@powershell.exe -NoProfile -ExecutionPolicy Bypass -File `"$($script:FakeClaude)`" %*`r`n")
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
    $headless = Join-Path (Split-Path $Exe) "haetty-headless.exe"
    if (-not (Test-Path -LiteralPath $headless)) { Bad "haetty-headless.exe" "none beside $(Plain $Exe): the remote daemon would make no claude proxy"; return }
    Copy-Item -LiteralPath $headless (Join-Path $S.RemoteBin "haetty-headless.exe")

    $psi = [System.Diagnostics.ProcessStartInfo]::new($script:TestExe)
    foreach ($a in "app::app_remote::through_sshd::remote_tabs_through_the_test_sshd", "--exact", "--nocapture", "--test-threads=1") { [void]$psi.ArgumentList.Add($a) }
    $psi.UseShellExecute = $false; $psi.CreateNoWindow = $true; $psi.WorkingDirectory = $W
    $psi.RedirectStandardInput = $true; $psi.RedirectStandardOutput = $true; $psi.RedirectStandardError = $true
    $psi.StandardOutputEncoding = [Text.Encoding]::UTF8; $psi.StandardErrorEncoding = [Text.Encoding]::UTF8
    foreach ($k in "SSH_AUTH_SOCK", "SSH_AGENT_PID", "SSH_ASKPASS", "SSH_ASKPASS_REQUIRE", "DISPLAY", "HAETTY_SESSION_ID", "HAETTY_PROXY_DIR", "HAETTY_PROXIED") { [void]$psi.Environment.Remove($k) }
    $local = @{
        HAETTY_INSTANCE = "dev"; HAETTY_SOCKET = "\\.\pipe\haetty-test-remote-local-$PID"; HAETTY_STATE_DIR = "$W\local\state"; HAETTY_CONFIG_DIR = "$W\local\cfg"
        HAETTY_SSH_CONFIG = $script:Config; HOME = $S.ClientHome; CLAUDE_CONFIG_DIR = "$W\local\claude"; ProgramFiles = "$W\local\pf"; ProgramW6432 = "$W\local\pf"; "ProgramFiles(x86)" = "$W\local\pf"
        PATH = "$(Split-Path $ssh);$env:PATH"; HAETTY_TEST_REMOTE_LOCAL_ONLY = "local"
        HAETTY_TEST_REMOTE_DIR = $S.Dir; HAETTY_TEST_REMOTE_HOST = $S.HostAlias; HAETTY_TEST_REMOTE_LOCKED = "test-p"; HAETTY_TEST_REMOTE_CMD_HOST = "test-w"; HAETTY_TEST_REMOTE_SID = $script:Sid; HAETTY_TEST_REMOTE_PASSPHRASE = $script:Passphrase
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

function Send-Text([string]$Text) { Keys ((@($Text.ToCharArray()) | ForEach-Object { if ('+^%~(){}[]'.Contains([string]$_)) { "{$_}" } else { [string]$_ } }) -join '') 300 }
function Read-Tick([string]$File) { for ($i = 0; $i -lt 5; $i++) { try { return [IO.File]::ReadAllText($File) } catch { Start-Sleep -Milliseconds 100 } }; "" }
function Remote-Cli([string[]]$Arguments) {
    $e = @{ HOME = $S.RemoteHome; HAETTY_LOG_FILE = $null; HAETTY_SSH_CONFIG = $null; HAETTY_DUMP_FRAME = $null }
    foreach ($k in $S.RemoteEnv.Keys) { $e["$k"] = [string]$S.RemoteEnv[$k] }
    Run-Cli $Arguments $e $S.RemoteHome
}
function Remote-Sessions { $o = (Remote-Cli @("status", "--json")).out; if ($o) { @(($o | ConvertFrom-Json).sessions) } else { @() } }
function Remote-Newest { $s = @(Remote-Sessions | Sort-Object created_ms); if ($s.Count) { $s[-1].id } else { "" } }
function Remote-Screen([string]$Id) { (Remote-Cli @("status", "--screen", $Id)).out }
function Remote-Shows([string]$Id, [string]$Text, [int]$Ms = 20000) { Wait-Until { (Remote-Screen $Id).Contains($Text) } $Ms }
function Remote-Tail([string]$Id) { Plain ((@((Remote-Screen $Id) -split "`r?`n" | Where-Object { $_.Trim() }) | Select-Object -Last 3) -join ' | ') }
function Remote-Cd([string]$Id, [string]$Folder) {
    Send-Text "if /i `"%CD%`"==`"$Folder`" echo D=%TERM_PROGRAM%-here"; Keys "{ENTER}"
    Remote-Shows $Id "D=haetty-here"
}
function Log-Lines([string]$Pattern) { Plain ((@(Select-String -Path "$W\gui.log" -Pattern $Pattern -ErrorAction SilentlyContinue | Select-Object -Last 3 | ForEach-Object { $_.Line }) -join ' | ')) }
function Host-Tab([string]$Name, [string]$Last = "{ENTER}") {
    $n = Log-Count 'hosts: \d+ rows'
    Palette "SSH: connect"
    [void](Wait-Until { (Log-Count 'hosts: \d+ rows') -gt $n } 20000)
    Keys "/"; Send-Text $Name; Keys "{ENTER}"; Keys $Last
}

function Initialize-WindowSide {
    $sys = Join-Path $env:SystemRoot "System32"
    foreach ($d in "$W\state\tasks", "$W\cfg", "$W\claude", "$W\home\local", "$W\home\roaming", "$W\pf") { New-Item -ItemType Directory -Force $d | Out-Null }
    foreach ($v in @(Get-ChildItem env: | Where-Object { $_.Name -match '^(HAETTY_SESSION_ID|HAETTY_PROXY_DIR|HAETTY_PROXIED|SSH_AUTH_SOCK|SSH_AGENT_PID|SSH_ASKPASS|SSH_ASKPASS_REQUIRE|DISPLAY)$' })) { Remove-Item -LiteralPath "env:$($v.Name)" }
    $env:HAETTY_INSTANCE = "dev"; $env:HAETTY_SOCKET = "\\.\pipe\haetty-e2e-remote-$PID"
    $env:HAETTY_STATE_DIR = "$W\state"; $env:HAETTY_CONFIG_DIR = "$W\cfg"; $env:HAETTY_LOG = "debug"; $env:HAETTY_LOG_FILE = "$W\gui.log"; $env:HAETTY_DUMP_FRAME = "$W\f.ppm"
    $env:CLAUDE_CONFIG_DIR = "$W\claude"; $env:USERPROFILE = "$W\home"; $env:HOME = "$W\home"; $env:LOCALAPPDATA = "$W\home\local"; $env:APPDATA = "$W\home\roaming"
    $env:ProgramFiles = "$W\pf"; $env:ProgramW6432 = "$W\pf"; ${env:ProgramFiles(x86)} = "$W\pf"
    $env:GIT_CONFIG_NOSYSTEM = "1"; $env:GIT_CONFIG_GLOBAL = "NUL"
    $env:HAETTY_SSH_CONFIG = $script:Config
    $env:PATH = @((Split-Path $ssh), $sys, $env:SystemRoot, "$sys\Wbem", "$sys\WindowsPowerShell\v1.0") -join ';'
    Set-HaettyClaudeGuard
    $asked = Complete-TestSshdTool (Start-TestSshdTool (Join-Path $sys "cmd.exe") @("/d", "/c", "echo %ProgramFiles%"))
    $pf = $asked.Out.Trim()
    if ($asked.Rc -ne 0 -or -not (Test-HaettyInside $pf $W)) { throw "refusing: a program started from here has ProgramFiles '$(Plain $pf)', not the run folder's" }
    $ts = @(($env:PATH -split ';') + "$pf\Tailscale" | Where-Object { $_ -and (Test-Path -LiteralPath (Join-Path $_ "tailscale.exe")) })
    if ($ts.Count) { throw "refusing: a tailscale.exe the window would run: $(Plain ($ts -join ', '))" }
    Ok "window: a program started from here sees ProgramFiles in the run folder; no tailscale.exe on its PATH or there"

    $remoteHaetty = Join-Path $S.RemoteBin "haetty.exe"
    if (-not (Test-Path -LiteralPath $remoteHaetty)) { Copy-Item -LiteralPath $Exe $remoteHaetty }
    $proj = Join-Path $S.RemoteHome "my proj"
    New-Item -ItemType Directory -Force $proj | Out-Null
    $script:Proj = $proj
    $tick = Join-Path $S.RemoteHome "window-tick"
    $script:Tick = $tick
    [IO.File]::WriteAllText((Join-Path $proj "ticker.cmd"), "@echo off`r`nset n=0`r`n:loop`r`nset /a n+=1 >nul`r`necho tick-%n%> `"$tick`"`r`nping -n 2 127.0.0.1 >nul`r`ngoto loop`r`n")
    $config = @("ssh-host.test-w.daemon = yes", "ssh-host.test-w.shell = cmd", "ssh-host.test-w.dir = `"$proj`"",
        "ssh-host.test-p.daemon = yes")
    [IO.File]::WriteAllText("$W\cfg\config", ($config -join "`n") + "`n")
    foreach ($t in "t1", "t2") { [IO.File]::WriteAllText("$W\state\tasks\$t.task", "id=$t`ntitle=local-task`nsession=local-$t`n") }
    New-Item -ItemType Directory -Force "$($S.Dir)\rstate\tasks" | Out-Null
    [IO.File]::WriteAllText("$($S.Dir)\rstate\tasks\t1.task", "id=t1`ntitle=remote-task`nsession=remote-t1`n")
    [IO.File]::WriteAllText("$W\claude\.claude.json", '{"mcpServers":{"local-one":{"command":"x"}}}')
    [IO.File]::WriteAllText("$($S.Dir)\rclaude\.claude.json", '{"mcpServers":{"remote-one":{"command":"x"},"remote-two":{"type":"http","url":"http://127.0.0.1:9"}}}')
    RepoGit $proj init -q -b main
    [IO.File]::WriteAllText((Join-Path $proj "a.txt"), "1`n2`n")
    RepoGit $proj add a.txt
    RepoGit $proj commit -qm one
    [IO.File]::WriteAllText((Join-Path $proj "a.txt"), "1`n3`n")
    $s = @(Remote-Sessions)
    Ok "window: the side is ready: remote status read ($($s.Count) session(s) there), the remote repository has $(@(RepoGit $proj status --porcelain).Count) changed file(s)"
}

function Invoke-WindowHalf {
    Initialize-WindowSide
    if (Someone-Active) { Stop-ForInput "before the window half" }
    $proj = $script:Proj; $tick = $script:Tick; $sid = $script:Sid
    $nWin = { (Log-Count 'remote test-w: connected') }
    try {
        Open-Gui 140 30 "cmd.exe" @("/d") $W
        $l0 = @(Sessions).Count; $r0 = @(Remote-Sessions).Count
        Host-Tab "test-w"
        if (Wait-Until { (& $nWin) -ge 1 } 40000) { Ok "window: Enter on test-w (daemon = yes): the bridge connected ($(Log-Lines 'remote test-w: connected'))" } else { Bad "window: connect" (Log-Lines 'remote|hosts') }
        [void](Wait-Until { @(Remote-Sessions).Count -gt $r0 } 10000)
        $rs = Remote-Newest
        if ($rs -and (Remote-Shows $rs ">") -and (Remote-Cd $rs $proj)) { Ok "window: a cmd.exe tab of the remote daemon (session $rs), in ssh-host.test-w.dir" } else { Bad "window: remote tab" "$rs $(Remote-Tail $rs)" }
        if (@(Sessions).Count -eq $l0) { Ok "window: no new session in the local daemon ($l0)" } else { Bad "window: local" "$l0 -> $(@(Sessions).Count)" }
        $row = @(Last | Where-Object { ($_ -split "`t")[8] -eq "test-w" })
        if ($row.Count -eq 1 -and ($row[0] -split "`t")[9] -eq $rs) { Ok "window: the tab set holds the host and the remote session id (host test-w, session $rs)" } else { Bad "window: tab set" (Plain ((Last) -join ' / ')) }
        Send-Text "echo T=%TERM_PROGRAM% L=%HAETTY_LOG_FILE%"; Keys "{ENTER}"
        Send-Text "if /i `"%USERPROFILE%`"==`"$($S.RemoteHome)`" echo H=%TERM_PROGRAM%-home"; Keys "{ENTER}"
        if ((Remote-Shows $rs "T=haetty L=%HAETTY_LOG_FILE%") -and (Remote-Shows $rs "H=haetty-home")) { Ok "window: typed keys reach the remote session; its environment is the remote login's (no variable of this side)" } else { Bad "window: typed" (Remote-Tail $rs) }
        Snap "remote-tab"
        if (Wait-Until { (Log-Count 'remote test-w: 1 task record') -ge 1 } 20000) { Ok "window: R3: the remote tab's Workers are the remote's task records (1 there, 2 here)" } else { Bad "window: remote tasks" (Log-Lines 'task record|remote test-w') }
        if (Wait-Until { (Log-Count 'remote test-w: the tab''s tools came from there: 2 MCP server\(s\), 0 skill') -ge 1 } 25000) { Ok "window: R3: the remote tab's Tools are the remote's (2 servers there, 1 here)" } else { Bad "window: remote tools" (Log-Lines 'tools came') }
        if (Wait-Until { (Log-Count 'git \(on test-w\): 1 changed') -ge 1 } 20000) { Ok "window: R3: the remote tab's git line is the remote repository's" } else { Bad "window: remote git" (Log-Lines 'git') }

        Send-Text 'start /b "" ticker.cmd'; Keys "{ENTER}"
        [void](Wait-Until { Test-Path -LiteralPath $tick } 10000)
        $rpid = [int](@(Remote-Sessions | Where-Object { $_.id -eq $rs })[0].pid)
        $rproc = Get-Process -Id $rpid -ErrorAction SilentlyContinue
        $rstart = if ($rproc) { $rproc.StartTime } else { $null }
        Stop-TestSshdListener $S
        $n = Stop-TestSshdConnection $S
        if (Wait-Until { (Log-Count 'remote test-w: connection lost') -ge 1 } 20000) { Ok "window: the drop ($n connection process(es) of sshd.exe ended by PID and start time, the listener stopped) is seen: $(Log-Lines 'remote test-w: connection lost')" } else { Bad "window: lost" (Log-Lines 'remote') }
        Start-Sleep 1; $t1 = Read-Tick $tick; Start-Sleep -Milliseconds 2500; $t2 = Read-Tick $tick
        $alive = Get-Process -Id $rpid -ErrorAction SilentlyContinue
        if ($t1 -and $t2 -and $t1 -ne $t2 -and $alive -and $alive.StartTime -eq $rstart) { Ok "window: the remote session (pid $rpid) and its program keep running during the drop ($($t1.Trim()) then $($t2.Trim()))" } else { Bad "window: running" "$rpid $t1 $t2" }
        $marker = Join-Path $S.RemoteHome "typed-during-drop"
        Send-Text "type nul > `"$marker`""; Keys "{ENTER}"
        if (Wait-Until { (Log-Count 'remote test-w: a key was not sent') -ge 1 } 8000) { Ok "window: the keys typed during the drop were dropped with a note" } else { Bad "window: note" (Log-Lines 'remote') }
        Snap "lost" 3500
        if (-not (Start-TestSshdListener $S)) { throw "port $($S.Port) was taken" }
        if (Wait-Until { (& $nWin) -ge 2 } 75000) { Ok "window: the tab reconnected by itself (back-off): $(Log-Lines 'remote test-w: connected')" } else { Bad "window: reconnect" (Log-Lines 'remote') }
        Start-Sleep 1
        if (-not (Test-Path -LiteralPath $marker)) { Ok "window: a key typed during the drop never arrived" } else { Bad "window: replayed" "the marker file exists" }
        if ((Remote-Newest) -eq $rs) { Ok "window: the same remote session again (no new one)" } else { Bad "window: same" "$(Remote-Newest), not $rs" }
        Send-Text "set /a 6*7+1000"; Keys "{ENTER}"
        if ((Remote-Shows $rs "1042") -and (Remote-Screen $rs).Contains("T=haetty")) { Ok "window: the same rows and input again after the reconnect" } else { Bad "window: rows" (Remote-Tail $rs) }

        $rn = @(Remote-Sessions).Count
        Host-Tab "test-w" "c"
        [void](Wait-Until { @(Remote-Sessions).Count -gt $rn } 20000)
        $rc = Remote-Newest
        if ($rc -ne $rs -and (Remote-Shows $rc "fake claude on the remote" 30000)) { Ok "window: c: claude in a remote tab (the remote daemon's proxy, then the remote's fake claude.cmd)" } else { Bad "window: c" "$rc $(Remote-Tail $rc)" }
        if (Wait-Until { @(Remote-Sessions | Where-Object { $_.id -eq $rc -and $_.claude_session -eq $sid }).Count -eq 1 } 15000) { Ok "window: the remote daemon knows the conversation from the remote hooks" } else { Bad "window: hooks" "claude_session '$(@(Remote-Sessions | Where-Object { $_.id -eq $rc })[0].claude_session)'" }
        if (Wait-Until { (Log-Count 'Claude Code reported its conversation \(on test-w\)') -ge 1 } 15000) { Ok "window: the window got the remote claude's state through the bridge" } else { Bad "window: sidebar" (Log-Lines 'remote|Claude') }

        $rn = @(Remote-Sessions).Count
        $sets = @(Get-ChildItem "$W\state\tabs" -Filter *.tsv -File -ErrorAction SilentlyContinue | Where-Object { Select-String -LiteralPath $_.FullName -Pattern "test-w`t$rs" -SimpleMatch -Quiet })
        Stop-Gui
        if ($sets.Count) { Ok "window: the tab set keeps the host and the remote session id ($($sets[0].Name))" } else { Bad "window: set" (Plain ((Last) -join ' / ')) }
        $gone = Log-Count 'has no session there any more'
        Open-Gui 140 30 "" @() $W -Restore
        if (Wait-Until { (& $nWin) -ge 3 } 40000) { Ok "window: the window started again connected test-w by itself" } else { Bad "window: restart" (Log-Lines 'remote') }
        Start-Sleep -Milliseconds 1500
        if (@(Remote-Sessions).Count -eq $rn) { Ok "window: the remote sessions were reattached, none started anew ($rn)" } else { Bad "window: reattach" "$rn -> $(@(Remote-Sessions).Count)" }
        if ((Log-Count 'has no session there any more') -eq $gone) { Ok "window: each saved remote session was found" } else { Bad "window: gone" "a session was started again" }
        Stop-Gui

        foreach ($set in @(Get-ChildItem -LiteralPath "$W\state\tabs" -Filter last.tsv -File -ErrorAction SilentlyContinue)) { Remove-Item -LiteralPath $set.FullName -Force }
        Open-Gui 140 30 "cmd.exe" @("/d") $W
        Host-Tab "test-p"
        if (Wait-Until { (Log-Count "remote test-p: ssh asks a question on the tab's line") -ge 1 } 40000) { Ok "window: the passphrase question waits on the tab's line" } else { Bad "window: question" (Log-Lines 'remote') }
        Snap "passphrase"
        Send-Text $script:Passphrase; Keys "{ENTER}"
        if (Wait-Until { (Log-Count 'remote test-p: connected') -ge 1 } 60000) { Ok "window: the typed answer logged in: $(Log-Lines 'remote test-p: connected')" } else { Bad "window: login" (Log-Lines 'remote') }
        Write-Host "INFO window: test-p's own tab: $(Log-Lines 'remote test-p: tab') (test-p's login is the fixture's POSIX shell on a Windows remote daemon: its tab's /bin/sh cannot start there)"
        $logs = @("$W\gui.log") + @(Get-ChildItem "$W\state", "$($S.Dir)\rstate" -Filter *.log -File -ErrorAction SilentlyContinue | ForEach-Object { $_.FullName })
        if (Select-String -LiteralPath $logs -Pattern $script:Passphrase -SimpleMatch -Quiet -ErrorAction SilentlyContinue) { Bad "window: logged" "the answer is in a log" } else { Ok "window: the answer is in no log" }
        if (Select-String -LiteralPath "$W\gui.log" -Pattern "Enter passphrase" -SimpleMatch -Quiet -ErrorAction SilentlyContinue) { Bad "window: logged" "the question is in the log" } else { Ok "window: ssh's question is in no log" }

        $l1 = @(Sessions).Count; $plain = Log-Count 'hosts: a connection in a new tab'
        Host-Tab "test-n"
        if (Wait-Until { (Log-Count 'hosts: a connection in a new tab') -gt $plain -and @(Sessions).Count -gt $l1 } 15000) {
            $p = @(Sessions | Sort-Object created_ms)[-1].program
            if ($p -match '(^|\\)ssh(\.exe)?$' -and (Log-Count 'remote test-n') -eq 0) { Ok "window: test-n (no daemon line): a plain ssh tab in the local daemon ($p), no bridge" } else { Bad "window: test-n" "program $p; $(Log-Lines 'remote test-n')" }
        } else { Bad "window: test-n" (Log-Lines 'hosts') }
        if (Log-Has @("PRIVATE KEY")) { Bad "window: log" "key material in a log" } else { Ok "window: no key material in the window's log" }
    } catch { Script-Error $_ } finally {
        Stop-Gui
    }
}

$S = $null
try {
    $script:Passphrase = "pw-$([IO.Path]::GetRandomFileName().Replace('.', ''))"
    $S = Start-TestSshd -Dir "$W\s" -Passphrase $script:Passphrase -GitRoot $GitRoot
    foreach ($l in $S.Evidence) { Write-Host "INFO $(Plain $l)" }
    Ok "the test sshd on 127.0.0.1:$($S.Port), its probe passed; the link's ssh: $ssh"
    Add-CmdHost
    Write-FakeClaude
    Invoke-WindowlessHalf
    if ($Window) { Invoke-WindowHalf }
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
