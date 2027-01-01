param([Parameter(Mandatory = $true)][string]$Exe, [string]$GitRoot = "", [switch]$NoKeys)
$ErrorActionPreference = "Continue"
. (Join-Path $PSScriptRoot "..\..\test-guard.ps1")
. (Join-Path $PSScriptRoot "sshd.ps1")
$Exe = (Resolve-Path -LiteralPath $Exe).ProviderPath
$env:HAETTY_E2E_QUIET = "1"
. (Join-Path $PSScriptRoot "lib.ps1")
. (Join-Path $PSScriptRoot "kit.ps1")
. (Join-Path $PSScriptRoot "own.ps1")
if (-not $NoKeys) { Require-Idle }
$script:RealNames = @($env:USERNAME, $env:COMPUTERNAME)
function Plain([string]$Text) {
    $t = $Text -replace [regex]::Escape($env:HAETTY_REAL_HOME), '%USERPROFILE%' -replace [regex]::Escape(($env:HAETTY_REAL_HOME -replace '\\', '/')), '%USERPROFILE%'
    foreach ($n in $script:RealNames) { if ($n) { $t = $t -replace "(?i)\b$([regex]::Escape($n))\b", '<name>' } }
    $t
}
$tools = Get-TestSshdTools $GitRoot
if (-not $tools) { Write-Host "SKIP remote-messages.ps1: no Git for Windows sshd.exe (<Git>\usr\bin\sshd.exe)"; Write-Host "TOTAL remotemessages (Windows): 0 passed, 0 failed"; exit 0 }
$ssh = if ($tools.WindowsSsh) { $tools.WindowsSsh } else { $tools.GitSsh }
$headless = Join-Path (Split-Path $Exe) "haetty-headless.exe"
if (-not (Test-Path -LiteralPath $headless)) { Write-Host "remote-messages.ps1: no haetty-headless.exe beside $(Plain $Exe)"; exit 2 }
$run = Initialize-HaettyGuard -Name HAETTY_TEST_TMP
Set-HaettyClaudeGuard
$W = Join-Path $run "remotemsg"; Assert-HaettyPath $W
foreach ($d in $W, "$W\bin", "$W\state\tabs", "$W\cfg", "$W\claude", "$W\home\projects", "$W\home\local", "$W\home\roaming", "$W\pf") { New-Item -ItemType Directory -Force $d | Out-Null }

function Initialize-WindowSide {
    $sys = Join-Path $env:SystemRoot "System32"
    foreach ($v in @(Get-ChildItem env: | Where-Object { $_.Name -match '^(HAETTY_SESSION_ID|HAETTY_PROXY_DIR|HAETTY_PROXIED|HAETTY_COORDINATOR|SSH_AUTH_SOCK|SSH_AGENT_PID|SSH_ASKPASS|SSH_ASKPASS_REQUIRE|DISPLAY|CLAUDE_CODE_.*|CLAUDECODE)$' })) { Remove-Item -LiteralPath "env:$($v.Name)" }
    $env:HAETTY_INSTANCE = "dev"; $env:HAETTY_SOCKET = "\\.\pipe\haetty-e2e-rmsg-$PID"
    $env:HAETTY_STATE_DIR = "$W\state"; $env:HAETTY_CONFIG_DIR = "$W\cfg"; $env:HAETTY_LOG = "debug"; $env:HAETTY_LOG_FILE = "$W\gui.log"; $env:HAETTY_DUMP_FRAME = "$W\f.ppm"
    $env:CLAUDE_CONFIG_DIR = "$W\claude"; $env:USERPROFILE = "$W\home"; $env:HOME = "$W\home"; $env:LOCALAPPDATA = "$W\home\local"; $env:APPDATA = "$W\home\roaming"
    $env:ProgramFiles = "$W\pf"; $env:ProgramW6432 = "$W\pf"; ${env:ProgramFiles(x86)} = "$W\pf"
    $env:GIT_CONFIG_NOSYSTEM = "1"; $env:GIT_CONFIG_GLOBAL = "NUL"
    $env:HAETTY_SSH_CONFIG = $S.Config
    $env:PATH = @((Split-Path $ssh), (Split-Path $script:GitExe), $sys, $env:SystemRoot, "$sys\Wbem", "$sys\WindowsPowerShell\v1.0") -join ';'
    Set-HaettyClaudeGuard
    $ts = @(($env:PATH -split ';') + "$W\pf\Tailscale" | Where-Object { $_ -and (Test-Path -LiteralPath (Join-Path $_ "tailscale.exe")) })
    if ($ts.Count) { throw "refusing: a tailscale.exe the window would run: $(Plain ($ts -join ', '))" }
}

function Remote-Env {
    $e = @{}
    foreach ($k in $S.RemoteEnv.Keys) { $e["$k"] = [string]$S.RemoteEnv[$k] }
    $e["HOME"] = $S.RemoteHome; $e["HAETTY_LOG"] = "warn"; $e["HAETTY_LOG_FILE"] = "$($S.Dir)\rcli.log"; $e["HAETTY_SSH_CONFIG"] = "NUL"; $e["HAETTY_DUMP_FRAME"] = "$($S.Dir)\rframe.ppm"
    $e
}
function RCli([string[]]$Arguments, [hashtable]$More = @{}) { $e = Remote-Env; foreach ($k in $More.Keys) { $e[$k] = $More[$k] }; Run-Cli $Arguments $e "$($S.RemoteHome)\projects\repo" 60000 }
function Here-Cli([string[]]$Arguments) { Run-Cli $Arguments @{} "$W\home\projects\repo" 90000 }
function RHook([string]$Session, [string]$Event, [string]$Json) { $e = Remote-Env; $e["HAETTY_SESSION_ID"] = $Session; [void](Run-Haetty @("hook", $Event) $Json $e) }
function Worker-Of($List, [string]$Folder) { @($List | Where-Object { "$($_.cwd)".TrimEnd('\') -like "*$Folder" }) | Select-Object -First 1 }
function Remote-Sessions { $r = RCli @("status", "--json"); if ($r.rc -eq 0 -and $r.out) { @(($r.out | ConvertFrom-Json).sessions) } else { @() } }
function Turn([scriptblock]$Hook, [string]$Sid) {
    & $Hook $Sid "SessionStart" "{`"session_id`":`"cc-$Sid`",`"source`":`"startup`"}"
    & $Hook $Sid "UserPromptSubmit" "{`"session_id`":`"cc-$Sid`",`"permission_mode`":`"default`"}"
    & $Hook $Sid "Stop" "{`"session_id`":`"cc-$Sid`",`"permission_mode`":`"default`",`"last_assistant_message`":`"STATUS: verified\nEVIDENCE: fake`"}"
}
function LHook([string]$Session, [string]$Event, [string]$Json) { Report $Session "hook $Event" $Json }
function Wait-Log([string]$Pattern, [int]$N = 1, [int]$TimeoutMs = 20000) { Wait-Until { (Log-Count $Pattern) -ge $N } $TimeoutMs }
function Log-Lines([string]$Pattern) { Plain ((@(Select-String -Path "$W\gui.log" -Pattern $Pattern -ErrorAction SilentlyContinue | Select-Object -Last 3 | ForEach-Object { $_.Line }) -join ' | ')) }
function Send-Text([string]$Text) { Keys ((@($Text.ToCharArray()) | ForEach-Object { if ('+^%~(){}[]'.Contains([string]$_)) { "{$_}" } else { [string]$_ } }) -join '') 300 }
function Host-Tab([string]$Name) {
    $n = Log-Count 'hosts: \d+ rows'
    Palette "SSH: connect"
    [void](Wait-Until { (Log-Count 'hosts: \d+ rows') -gt $n } 20000)
    Keys "/"; Send-Text $Name; Keys "{ENTER}"; Keys "{ENTER}"
}
Add-Type -TypeDefinition @"
using System;
using System.Runtime.InteropServices;
using System.Text;
public static class QuietStart {
  [StructLayout(LayoutKind.Sequential, CharSet = CharSet.Unicode)] struct SI { public int cb; public string lpReserved; public string lpDesktop; public string lpTitle; public int dwX; public int dwY; public int dwXSize; public int dwYSize; public int dwXCountChars; public int dwYCountChars; public int dwFillAttribute; public int dwFlags; public short wShowWindow; public short cbReserved2; public IntPtr lpReserved2; public IntPtr hStdInput; public IntPtr hStdOutput; public IntPtr hStdError; }
  [StructLayout(LayoutKind.Sequential)] struct PI { public IntPtr hProcess; public IntPtr hThread; public int dwProcessId; public int dwThreadId; }
  [DllImport("kernel32.dll", SetLastError = true, CharSet = CharSet.Unicode)] static extern bool CreateProcessW(string app, StringBuilder cmd, IntPtr pa, IntPtr ta, bool inherit, uint flags, IntPtr env, string cwd, ref SI si, out PI pi);
  [DllImport("kernel32.dll")] static extern bool CloseHandle(IntPtr h);
  [DllImport("user32.dll", SetLastError = true, CharSet = CharSet.Unicode)] static extern IntPtr CreateDesktopW(string name, IntPtr device, IntPtr mode, uint flags, uint access, IntPtr sa);
  [DllImport("user32.dll")] static extern bool CloseDesktop(IntPtr d);
  static IntPtr desk = IntPtr.Zero;
  public static void CloseOwnDesktop() { if (desk != IntPtr.Zero) { CloseDesktop(desk); desk = IntPtr.Zero; } }
  public static int OnOwnDesktop(string line, string cwd, string name) {
    desk = CreateDesktopW(name, IntPtr.Zero, IntPtr.Zero, 0, 0x10000000, IntPtr.Zero);
    if (desk == IntPtr.Zero) throw new System.ComponentModel.Win32Exception(Marshal.GetLastWin32Error());
    SI si = new SI(); si.cb = Marshal.SizeOf(typeof(SI)); si.lpDesktop = "WinSta0\\" + name;
    PI pi;
    if (!CreateProcessW(null, new StringBuilder(line), IntPtr.Zero, IntPtr.Zero, false, 0x400, IntPtr.Zero, cwd, ref si, out pi)) throw new System.ComponentModel.Win32Exception(Marshal.GetLastWin32Error());
    CloseHandle(pi.hThread); CloseHandle(pi.hProcess);
    return pi.dwProcessId;
  }
}
"@
function Open-Quiet([string]$Cwd) {
    [IO.File]::WriteAllText("$W\state\tabs\last.tsv", "# remote-messages -NoKeys`n" + (@("test-r", "", "cmd.exe", "/d", "", "1", "", "", "test-r", "", "") -join "`t") + "`n", (New-Object Text.UTF8Encoding $false))
    $line = (@($Exe, "--notifications", "false", "--cols", "150", "--rows", "30") + (Engine-Args) + (Cmd-Tab-Args) | ForEach-Object { if ($_ -match '[\s"]') { '"' + ($_ -replace '"', '\"') + '"' } else { $_ } }) -join ' '
    $script:Gui = Hold-Process ([QuietStart]::OnOwnDesktop($line, $Cwd, "haetty-e2e-rmsg-$PID")) -Path $Exe
    if (-not $script:Gui) { throw "remote-messages.ps1: the quiet window is not a running process of $(Plain $Exe)" }
    Start-Sleep 3
    $fg = [HW]::GetForegroundWindow(); $fp = 0; [void][HW]::GetWindowThreadProcessId($fg, [ref]$fp)
    Write-Host "INFO -NoKeys: the window runs on a desktop of its own (haetty-e2e-rmsg-$PID), never the input desktop; no key or pointer move is sent to any window"
    if ($fp -ne $script:Gui.Id) { Ok "-NoKeys: the person's foreground window is not haetty's (the desktop in use keeps its focus)" } else { Bad "focus" "-NoKeys: haetty's window is in the foreground of the desktop in use" }
}
function Show($R) { Plain "exit $($R.rc): $($R.all -replace "`r?`n", ' | ')" }
function Input-Of([int]$FakePid) { Fake-In $FakePid }

$env:HAETTY_INSTANCE = "dev"; $env:HAETTY_SOCKET = "\\.\pipe\haetty-e2e-rmsg-$PID"
$S = $null
try {
    $S = Start-TestSshd -Dir "$W\s" -GitRoot $GitRoot -HostAlias "test-r"
    foreach ($l in $S.Evidence) { Write-Host "INFO $(Plain $l)" }
    Ok "the test sshd on 127.0.0.1:$($S.Port), its probe passed; the link's ssh: $(Plain $ssh)"
    Copy-Item -LiteralPath $Exe (Join-Path $S.RemoteBin "haetty.exe")
    Copy-Item -LiteralPath $headless (Join-Path $S.RemoteBin "haetty-headless.exe")
    $r = Invoke-TestSsh $S $ssh @("-T", $S.HostAlias, 'cmd //c set HAETTY_; printf "haetty=%s\n" "$(cygpath -w "$(command -v haetty)")"')
    $seen = @{}; $found = ""
    foreach ($l in ($r.Out -split "`r?`n")) {
        if ($l -match '^(HAETTY_[A-Za-z0-9_]*)=(.*)$') { $seen[$Matches[1]] = $Matches[2] }
        if ($l -match '^haetty=(.*)$') { $found = $Matches[1].Trim() }
    }
    $want = @{}
    foreach ($k in $S.RemoteEnv.Keys) { if ("$k" -like "HAETTY_*") { $want["$k"] = [string]$S.RemoteEnv[$k] } }
    $off = @()
    foreach ($k in $want.Keys) { if ($seen[$k] -cne $want[$k]) { $off += "$k is '$($seen[$k])', not '$($want[$k])'" } }
    foreach ($k in $seen.Keys) { if (-not $want.ContainsKey($k)) { $off += "$k is set ('$($seen[$k])')" } }
    if ($want["HAETTY_INSTANCE"] -ne "dev" -or $want["HAETTY_SOCKET"] -notlike "\\.\pipe\haetty-test-sshd-*") { $off += "the fixture's own pin is not a dev instance on a test pipe" }
    if ($found -notlike "$($S.RemoteBin)\haetty*") { $off += "the login's haetty is '$found', not the copy in the fixture's bin" }
    if ($r.Rc -ne 0 -or $off.Count) { throw "refusing: the remote login is not the fixture's (exit $($r.Rc)): $(Plain ($off -join '; ')) $(Plain $r.Err.Trim())" }
    Ok "the remote login: HAETTY_* letter for letter the fixture's ($($want.Count)), a dev instance on a test pipe, haetty is the copy in the fixture's bin"
    Initialize-WindowSide
    [void](New-Fakes)
    $env:PATH = (@(($env:PATH -split ';') | Where-Object { $_ -ne "$W\bin" })) -join ';'
    Set-HaettyClaudeGuard
    [IO.File]::WriteAllText("$($S.Dir)\rcfg\config", "ssh-host.kramers-e2e.messages = both`nmachine-name = remote-e2e`nworker-command = $W\bin\claude.exe`n")
    [IO.File]::WriteAllText("$W\cfg\config", "notifications = false`nssh-host.test-r.daemon = yes`nssh-host.test-r.messages = both`nmachine-name = kramers-e2e`nworker-command = $W\bin\claude.exe`n")
    foreach ($r in "$W\home\projects\repo", "$($S.RemoteHome)\projects\repo") {
        New-Item -ItemType Directory -Force $r | Out-Null
        [void](RepoGit $r init -q -b main); [IO.File]::WriteAllText("$r\a.txt", "one`n"); [void](RepoGit $r add .); [void](RepoGit $r commit -qm one)
    }
    if ($NoKeys) { Open-Quiet "$W\home\projects\repo" } else {
        if (Someone-Active) { Stop-ForInput "before the window" }
        Open-Gui 150 30 "cmd.exe" @("/d") "$W\home\projects\repo"
        Host-Tab "test-r"
    }
    if (Wait-Log "remote test-r: connected" 1 40000) { Ok "a tab of test-r's daemon: the bridge is up" } else { Bad "bridge" (Log-Lines 'remote') }
    if (Wait-Log "remote test-r: relaying messages" 1 20000) { Ok "the window relays messages for test-r (messages = both)" } else { Bad "relay" (Log-Lines 'relay') }
    if (-not $NoKeys) { Keys "%1" }

    $l = Here-Cli @("task", "new", "--title", "local")
    $farTask = RCli @("task", "new", "--title", "far", "--repo", "$($S.RemoteHome)\projects\repo")
    if ($l.rc -eq 0 -and $farTask.rc -eq 0 -and (Test-Path "$W\home\projects\repo-tasks") -and (Test-Path "$($S.RemoteHome)\projects\repo-tasks")) { Ok "a worker t1 on each machine (fake claudes)" } else { Bad "workers" "$(Show $l) / $(Show $farTask)" }
    $near = $null; $far = $null
    [void](Wait-Until { $script:near = Worker-Of (Sessions) "t1-local"; $script:far = Worker-Of (Remote-Sessions) "t1-far"; $script:near -and $script:far } 15000)
    if (-not $near -or -not $far) { throw "the worker sessions: near $($null -ne $near), far $($null -ne $far)" }
    Turn ${function:LHook} $near.id
    Turn ${function:RHook} $far.id
    Start-Sleep 2

    $r = Here-Cli @("send", "test-r:t1", "hello far")
    if ($r.rc -eq 0 -and (Show $r) -match "accepted by test-r for t1") { Ok "send test-r:t1: accepted through the window's link (exit 0)" } else { Bad "send" (Show $r) }
    if ((Wait-Until { (Input-Of ([int]$far.pid)).Contains("hello far") } 15000) -and (Input-Of ([int]$far.pid)).Contains("[haetty: message from kramers-e2e, 9 B, no session to reply to]")) { Ok "the far tab got haetty's own header with the sender's machine, then the text" } else { Bad "far got" (Plain (Input-Of ([int]$far.pid))) }
    $r = RCli @("send", "kramers-e2e:t1", "hello near")
    if ($r.rc -eq 0) { Ok "the far machine sends back through the same link (exit 0)" } else { Bad "send back" (Show $r) }
    if ((Wait-Until { (Input-Of ([int]$near.pid)).Contains("hello near") } 15000) -and (Input-Of ([int]$near.pid)).Contains("[haetty: message from test-r, 10 B, no session to reply to]")) { Ok "this machine's tab got it with the far machine's name" } else { Bad "near got" (Plain (Input-Of ([int]$near.pid))) }

    [IO.File]::WriteAllText("$($S.Dir)\rcfg\config", "ssh-host.kramers-e2e.messages = off`nmachine-name = remote-e2e`nworker-command = $W\bin\claude.exe`n")
    $r = Here-Cli @("send", "test-r:t1", "refused")
    if ($r.rc -eq 1 -and $r.all.Contains("test-r: refused: messages from kramers-e2e are off here")) { Ok "a pair that is off at the receiver is refused there, with its reason" } else { Bad "off" (Show $r) }
    [IO.File]::WriteAllText("$($S.Dir)\rcfg\config", "ssh-host.kramers-e2e.messages = both`nmachine-name = remote-e2e`nworker-command = $W\bin\claude.exe`n")

    $n = 0
    for ($i = 1; $i -le 31; $i++) { $r = Here-Cli @("send", "test-r:t1", "n$i"); if ($r.rc -ne 0) { break }; $n++ }
    if ($r.all.Contains("more than 30 messages from kramers-e2e in an hour")) { Ok "the 31st message of the hour is refused by the receiver ($n accepted in the loop)" } else { Bad "hour" "$n $(Show $r)" }

    if ($NoKeys) { Write-Host "SKIP palette: Stop messages from HOST and Receive messages from HOST (-NoKeys: the palette needs keys, and no command line does these)" } else {
        Palette "Stop messages from HOST"; Keys "{ENTER}"
        [void](Wait-Until { $script:st = RCli @("send", "kramers-e2e:t1", "stopped?"); $script:st.rc -ne 0 } 6000)
        if ($st.all.Contains("messages from test-r are stopped here")) { Ok "palette: Stop messages from HOST refuses further messages from that machine" } else { Bad "stop" (Show $st) }
        Palette "Receive messages from HOST"; Keys "{ENTER}"
        $r = $null
        [void](Wait-Until { $script:r = RCli @("send", "kramers-e2e:t1", "again"); $script:r.rc -eq 0 } 6000)
        if ($r.rc -eq 0) { Ok "palette: Receive messages from HOST takes them again" } else { Bad "receive" (Show $r) }
    }

    $g = $script:Gui
    if ($g -and -not $g.HasExited) { $g.Kill() }
    if ($g) { [void]$g.WaitForExit(20000) }
    $r = Here-Cli @("send", "test-r:t1", "nobody holds the link")
    if ($r.rc -eq 1 -and $r.all.Contains("test-r: not connected (no window holds its link)")) { Ok "the window closed: the sender gets 'not connected' at once" } else { Bad "closed" (Show $r) }
    $leak = Log-Has @("hello far", "hello near", "nobody holds")
    if ($leak) { Bad "log" "message text in a log: $leak" } else { Ok "no message text in the window's log" }
    $shown = @(Get-TestSshdWindows $S)
    if ($shown.Count -eq 0) { Ok "no process of the fixture showed a window" } else { Bad "windows" ($shown -join '; ') }
} catch {
    Script-Error $_
} finally {
    if ($env:HAETTY_INSTANCE -eq "dev" -and $env:HAETTY_SOCKET -eq "\\.\pipe\haetty-e2e-rmsg-$PID") { try { Stop-All } catch {} }
    [QuietStart]::CloseOwnDesktop()
    if ($S) {
        $left = @(Stop-TestSshd $S)
        if ($left.Count -eq 0) { Ok "Stop-TestSshd: no process of the fixture left (the remote daemon and its sessions included)" } else { Bad "Stop-TestSshd" "left: $($left -join ', ')" }
    }
}
Total "remotemessages (Windows)"
exit (Get-HaettyFailed)
