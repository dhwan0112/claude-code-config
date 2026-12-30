param([Parameter(Mandatory = $true)][string]$Exe, [string]$GitRoot = "")
$ErrorActionPreference = "Continue"
. (Join-Path $PSScriptRoot "..\..\test-guard.ps1")
. (Join-Path $PSScriptRoot "sshd.ps1")
$Exe = (Resolve-Path -LiteralPath $Exe).ProviderPath
$env:HAETTY_E2E_QUIET = "1"
. (Join-Path $PSScriptRoot "lib.ps1")
. (Join-Path $PSScriptRoot "kit.ps1")
Require-Idle
$script:RealNames = @($env:USERNAME, $env:COMPUTERNAME)
function Plain([string]$Text) {
    $t = $Text -replace [regex]::Escape($env:HAETTY_REAL_HOME), '%USERPROFILE%' -replace [regex]::Escape(($env:HAETTY_REAL_HOME -replace '\\', '/')), '%USERPROFILE%'
    foreach ($n in $script:RealNames) { if ($n) { $t = $t -replace "(?i)\b$([regex]::Escape($n))\b", '<name>' } }
    $t
}
$tools = Get-TestSshdTools $GitRoot
if (-not $tools) { Write-Host "SKIP git-remote.ps1: no Git for Windows sshd.exe (<Git>\usr\bin\sshd.exe)"; Total "git-remote (Windows)"; exit 0 }
$ssh = if ($tools.WindowsSsh) { $tools.WindowsSsh } else { $tools.GitSsh }
$run = Initialize-HaettyGuard -Name HAETTY_TEST_TMP
Set-HaettyClaudeGuard
$W = Join-Path $run "gitremote"; Assert-HaettyPath $W
foreach ($d in $W, "$W\state\tabs", "$W\cfg", "$W\claude", "$W\home\local", "$W\home\roaming", "$W\pf", "$W\rrepos", "$W\launch") { New-Item -ItemType Directory -Force $d | Out-Null }
$env:GIT_CONFIG_NOSYSTEM = "1"; $env:GIT_CONFIG_GLOBAL = "NUL"
$RREPO = "qrepo-7f3"; $RWT = "qwt-7f3"; $RBRANCH = "qbranch-7f3"
$RR = "$W\rrepos\$RREPO"; $RW = "$W\rrepos\$RWT"; $LR = "$W\lrepo"
$RLOG = "$W\rdaemon.log"; $GLOG = "$W\git.log"

function New-Repos {
    & $script:GitExe init -q -b main $LR
    [IO.File]::WriteAllText("$LR\l.txt", "l`n"); RepoGit $LR add .; RepoGit $LR commit -qm "local 1"
    & $script:GitExe init -q -b main $RR
    foreach ($i in 1..3) { [IO.File]::WriteAllText("$RR\r$i.txt", "r$i`n"); RepoGit $RR add .; RepoGit $RR commit -qm "remote $i" }
    RepoGit $RR worktree add -q -b $RBRANCH $RW
    [IO.File]::WriteAllText("$RW\w.txt", "w`n"); RepoGit $RW add .; RepoGit $RW commit -qm "wt 4"
    [IO.File]::AppendAllText("$RR\r1.txt", "dirty`n"); [IO.File]::WriteAllText("$RR\new.txt", "new`n")
    $script:Before = Repo-State
    if ($script:Before -notmatch '^[0-9a-f]{40};.*r1\.txt;.*new\.txt$') { throw "the remote repository is not as planned: $(Plain $script:Before)" }
}
function Repo-State { (@(RepoGit $RR rev-parse HEAD) + @(RepoGit $RR status --porcelain=v1)) -join ";" }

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
    $script:Config = "$W\ssh_config"
    Write-TestSshConfig $S $script:Config "Host test-w`n  HostName 127.0.0.1`n  Port $($S.Port)`n  User $($S.User)`n  IdentityFile $($key -replace '\\', '/')`n  BatchMode yes`n" -NoDefaultIdentity
    foreach ($l in (Test-TestSshConfigIsolation $S "test-w" -Config $script:Config)) { Write-Host "INFO $(Plain $l)" }
}

function Write-RemoteSide {
    Copy-Item -LiteralPath $Exe (Join-Path $S.RemoteBin "haetty.exe")
    $src = @'
using System; using System.Diagnostics; using System.IO; using System.Threading;
public static class RecordingGit {
  public static int Main() {
    string line = Environment.CommandLine; int i = 0;
    if (line.StartsWith("\"")) { i = line.IndexOf('"', 1); i = i < 0 ? line.Length : i + 1; }
    else { while (i < line.Length && line[i] != ' ' && line[i] != '\t') i++; }
    string rest = line.Substring(i).Trim();
    for (int t = 0; t < 100; t++) {
      try { File.AppendAllText(@"__LOG__", Environment.CurrentDirectory + "|" + rest + "\n"); break; } catch (IOException) { Thread.Sleep(20); }
    }
    ProcessStartInfo p = new ProcessStartInfo(@"__GIT__", rest); p.UseShellExecute = false;
    Process c = Process.Start(p);
    if (!c.WaitForExit(120000)) { c.Kill(); return 124; }
    return c.ExitCode;
  }
}
'@
    [IO.File]::WriteAllText("$W\recording-git.cs", $src.Replace("__LOG__", $GLOG).Replace("__GIT__", $script:GitExe))
    $ps5 = Join-Path $env:SystemRoot "System32\WindowsPowerShell\v1.0\powershell.exe"
    & $ps5 -NoProfile -NonInteractive -Command "Add-Type -TypeDefinition ([IO.File]::ReadAllText('$W\recording-git.cs')) -OutputAssembly '$($S.RemoteBin)\git.exe' -OutputType ConsoleApplication" | Out-Null
    if (-not (Test-Path -LiteralPath "$($S.RemoteBin)\git.exe")) { throw "the recording git.exe was not built" }
    [IO.File]::WriteAllText("$($S.RemoteEnv['HAETTY_CONFIG_DIR'])\config", "git-repos = $RR`n")
}

function Initialize-WindowSide {
    $sys = Join-Path $env:SystemRoot "System32"
    foreach ($v in @(Get-ChildItem env: | Where-Object { $_.Name -match '^(HAETTY_SESSION_ID|HAETTY_PROXY_DIR|HAETTY_PROXIED|SSH_AUTH_SOCK|SSH_AGENT_PID|SSH_ASKPASS|SSH_ASKPASS_REQUIRE|DISPLAY|CLAUDE_CODE_.*|CLAUDECODE)$' })) { Remove-Item -LiteralPath "env:$($v.Name)" }
    $env:HAETTY_INSTANCE = "dev"; $env:HAETTY_SOCKET = "\\.\pipe\haetty-e2e-gitremote-$PID"
    $env:HAETTY_STATE_DIR = "$W\state"; $env:HAETTY_CONFIG_DIR = "$W\cfg"; $env:HAETTY_LOG = "debug"; $env:HAETTY_LOG_FILE = "$W\gui.log"; $env:HAETTY_DUMP_FRAME = "$W\f.ppm"
    $env:CLAUDE_CONFIG_DIR = "$W\claude"; $env:USERPROFILE = "$W\home"; $env:HOME = "$W\home"; $env:LOCALAPPDATA = "$W\home\local"; $env:APPDATA = "$W\home\roaming"
    $env:ProgramFiles = "$W\pf"; $env:ProgramW6432 = "$W\pf"; ${env:ProgramFiles(x86)} = "$W\pf"
    $env:HAETTY_SSH_CONFIG = $script:Config
    $env:PATH = @((Split-Path $ssh), (Split-Path $script:GitExe), $sys, $env:SystemRoot, "$sys\Wbem", "$sys\WindowsPowerShell\v1.0") -join ';'
    Set-HaettyClaudeGuard
    $ts = @(($env:PATH -split ';') + "$W\pf\Tailscale" | Where-Object { $_ -and (Test-Path -LiteralPath (Join-Path $_ "tailscale.exe")) })
    if ($ts.Count) { throw "refusing: a tailscale.exe the window would run: $(Plain ($ts -join ', '))" }
    [IO.File]::WriteAllText("$W\cfg\config", "git-repos = $LR`nssh-host.test-w.daemon = yes`nssh-host.test-w.shell = cmd`n")
}

function Lines-Of([string]$File, [string]$Pattern) { @(Select-String -LiteralPath $File -Pattern $Pattern -ErrorAction SilentlyContinue | ForEach-Object { $_.Line }) }
function Wait-Log([string]$Pattern, [int]$N = 1, [int]$TimeoutMs = 20000) { Wait-Until { (Log-Count $Pattern) -ge $N } $TimeoutMs }
function Last-Lines([string]$Pattern = 'git screen:') { Plain ((Lines-Of "$W\gui.log" $Pattern | Select-Object -Last 4) -join ' | ') }
function Asked { @(Lines-Of $RLOG 'query GetGit:').Count }
function Git-Ran([string]$Words) { @(Lines-Of $GLOG "(^|[ |])($Words)( |$)") }
function Check-Log([string]$Pattern, [string]$Good, [string]$Name, [int]$N = 1, [int]$TimeoutMs = 20000) { if (Wait-Log $Pattern $N $TimeoutMs) { Ok $Good } else { Bad $Name (Last-Lines) } }
function Remote-Sessions {
    $e = @{ HOME = $S.RemoteHome; HAETTY_LOG_FILE = $null; HAETTY_SSH_CONFIG = $null; HAETTY_DUMP_FRAME = $null }
    foreach ($k in $S.RemoteEnv.Keys) { $e["$k"] = [string]$S.RemoteEnv[$k] }
    $e["HAETTY_LOG_FILE"] = "$W\rcli.log"
    $o = (Run-Cli @("status", "--json") $e $S.RemoteHome).out
    if ($o) { @(($o | ConvertFrom-Json).sessions).Count } else { -1 }
}
function Host-Tab([string]$Name) {
    $n = Log-Count 'hosts: \d+ rows'
    Palette "SSH: connect"
    [void](Wait-Until { (Log-Count 'hosts: \d+ rows') -gt $n } 20000)
    Keys "/"; Keys $Name; Keys "{ENTER}"; Keys "{ENTER}"
}

$S = $null
try {
    New-Repos
    $S = Start-TestSshd -Dir "$W\s" -GitRoot $GitRoot -RemoteEnv @{ HAETTY_LOG = "debug"; HAETTY_LOG_FILE = $RLOG; GIT_CONFIG_NOSYSTEM = "1"; GIT_CONFIG_GLOBAL = "NUL" }
    foreach ($l in $S.Evidence) { Write-Host "INFO $(Plain $l)" }
    Ok "the test sshd on 127.0.0.1:$($S.Port), its probe passed; the link's ssh: $(Plain $ssh)"
    Add-CmdHost
    Write-RemoteSide
    Initialize-WindowSide

    Open-Gui 140 30 "cmd.exe" @("/d") "$W\launch"
    Host-Tab "test-w"
    if (Wait-Log "remote test-w: connected" 1 40000) { Ok "a remote tab on a daemon host: the link is up" } else { Bad "connect" (Last-Lines 'remote|hosts') }
    Start-Sleep 2
    if ((Log-Count "git screen:") -eq 0) { Ok "before the screen opens: no git line" } else { Bad "closed" (Last-Lines) }
    if ((Test-Path -LiteralPath $RLOG) -and (Asked) -eq 0) { Ok "before the screen opens: the remote daemon answered no GetGit" } else { Bad "early ask" "$(Asked); log there: $(Test-Path -LiteralPath $RLOG)" }

    Palette "Git repositories"
    Check-Log "git screen: opened, 1 repositories" "the palette's Git: the local repository" "open"
    Check-Log "git screen: remote, 1 host\(s\), 2 repositories" "the connected host is shown with the remote repository and its worktree" "remote rows"
    Check-Log "git screen: remote read, 0 refused" "the remote reads were all answered (0 refused)" "remote read"
    if ((Asked) -ge 1) { Ok "the remote daemon answered GetGit ($(Asked))" } else { Bad "no ask" "0" }
    if (@(Lines-Of $GLOG '\|').Count -ge 1) { Ok "the remote daemon's git is the recording one ($(@(Lines-Of $GLOG '\|').Count) runs)" } else { Bad "recording git" "no run recorded" }
    Check-Log "git screen: log of the selected repository, 1 commit\(s\)" "the first row is the local repository (its log, 1 commit)" "log local"
    Snap "host-rows"
    Keys "{DOWN}"
    Check-Log "git screen: log of the selected repository, 3 commit\(s\)" "Down skips the host header: the remote repository's log, 3 commits" "log remote"
    $l0 = Log-Count "git screen: log"
    Keys "{DOWN}"
    Check-Log "git screen: log of the selected repository, 4 commit\(s\)" "Down: the remote worktree under its repository, 4 commits" "log remote wt"
    Keys "{UP}" 1600
    if ((Log-Count "git screen: log") -eq $l0 + 1) { Ok "back up: the remote log already read is not read again" } else { Bad "cache" (Last-Lines) }
    Keys "{ENTER}"; Keys "{ENTER}"
    Check-Log "git screen: diff, 1 file\(s\) of 1 changed" "Enter on the newest remote commit: its diff, the one file it changed" "commit diff"
    Snap "remote-commit"
    Keys "{ESC}"; Keys "{ESC}"; Keys "d"
    Check-Log "git screen: diff, 2 file\(s\) of 2 changed" "d: the remote working-tree diff (the changed file and the untracked one)" "tree diff"
    Snap "remote-tree"
    Keys "{ESC}"; Snap "before-p"

    Keys "+p" 1600; Snap "after-p"
    if (Same-Left "before-p" "after-p") { Bad "P's line" "the frame did not change" } else { Ok "P on a remote repository: the screen answers (its frame changed)" }
    $ran = Git-Ran "push"
    if ($ran.Count -eq 0) { Ok "P on a remote repository: nothing was pushed" } else { Bad "push" (Plain "$($ran | Select-Object -First 1)") }
    $now = Repo-State
    if ($now -eq $script:Before) { Ok "the remote repository is unchanged after the write key" } else { Bad "changed" (Plain $now) }
    $c0 = Log-Count "git screen: closed"; $s0 = Remote-Sessions
    Keys "f" 3000; Snap "fetch-refused"
    if (Same-Left "after-p" "fetch-refused") { Bad "f's line" "the frame did not change" } else { Ok "f on a repository of a cmd host: the screen answers (its frame changed)" }
    if ((Log-Count "git screen: remote fetch in a new tab") -eq 0 -and (Log-Count "git screen: closed") -eq $c0) { Ok "f on a repository of a cmd host: no tab opened (it needs a posix shell there), the screen stays" } else { Bad "fetch tab" (Last-Lines) }
    $s1 = Remote-Sessions
    if ($s0 -ge 1 -and $s1 -eq $s0) { Ok "f started no session on the remote ($s0 before and after)" } else { Bad "fetch session" "$s0 -> $s1" }
    $ran = Git-Ran "fetch|pull|push|clone|remote|--upload-pack|--exec"
    if ($ran.Count -eq 0) { Ok "no fetch, pull, push, clone, remote, --upload-pack or --exec ran on the remote" } else { Bad "other git" (Plain "$($ran | Select-Object -First 1)") }

    Keys "{ESC}"
    if (-not (Wait-Log "git screen: closed" ($c0 + 1))) { Bad "close 1" (Last-Lines) }
    Palette "Git repositories"
    if ((Wait-Log "git screen: remote, 1 host\(s\), 2 repositories" 2) -and (Wait-Log "git screen: remote read, 0 refused" 2)) { Ok "opened again: the host read again" } else { Bad "reopen" (Last-Lines) }
    $g0 = Asked; $rr0 = Log-Count "git screen: remote read"; $ld0 = Log-Count "git screen: remote link down"
    Stop-TestSshdListener $S
    $ended = Stop-TestSshdConnection $S
    if (Wait-Log "remote test-w: connection lost") { Ok "the link dropped: connection lost ($ended connection process(es) of sshd.exe ended by PID and start time, the listener stopped)" } else { Bad "lost" (Last-Lines 'remote') }
    Keys "r"
    Check-Log "git screen: remote link down, 1 host\(s\)" "r with the link down: the screen says the link is down" "down line" ($ld0 + 1)
    Snap "link-down"
    Start-Sleep 2
    if ((Asked) -eq $g0) { Ok "no GetGit was sent while the link was down ($g0 before and after)" } else { Bad "ask while down" "$g0 -> $(Asked)" }
    if (-not (Start-TestSshdListener $S)) { throw "port $($S.Port) was taken" }
    if (Wait-Log "remote test-w: connected" 2 60000) { Ok "the link came back by itself" } else { Bad "reconnect" (Last-Lines 'remote') }
    Check-Log "git screen: remote read, 0 refused" "link up again: the host was read once more" "re-read" ($rr0 + 1)
    if ((Asked) -gt $g0) { Ok "the remote daemon answered GetGit again ($g0 -> $(Asked))" } else { Bad "no re-ask" "$(Asked)" }
    Snap "relinked"
    $c0 = Log-Count "git screen: closed"
    Keys "{ESC}"
    Check-Log "git screen: closed" "Esc closes the screen" "close" ($c0 + 1)

    $hidden = "$RREPO|$RWT|$RBRANCH"; $names = "test-w|$hidden|lrepo|gitremote"
    foreach ($c in @(
            @("$W\gui.log", 'git screen:', $names, "the window's git lines name no host, repository, branch or folder"),
            @("$W\gui.log", '.', $hidden, "the window's log names no remote repository, worktree or branch"),
            @($RLOG, 'GetGit', "$names|[/\\]", "the remote daemon's GetGit lines name no host, repository, branch or folder"),
            @($RLOG, '.', $hidden, "the remote daemon's log names no repository, worktree or branch"))) {
        $all = Lines-Of $c[0] $c[1]
        $hit = @($all | Where-Object { $_ -match $c[2] })
        if ($all.Count -ge 1 -and $hit.Count -eq 0) { Ok "$($c[3]) ($($all.Count) lines)" } else { Bad "log" "$($hit.Count) of $($all.Count) lines: $(Plain "$($hit | Select-Object -First 1)")" }
    }
    $shown = @(Get-TestSshdWindows $S)
    if ($shown.Count -eq 0) { Ok "no process of the fixture showed a window" } else { Bad "windows" ($shown -join '; ') }
} catch {
    Script-Error $_
} finally {
    try { Stop-Gui } catch {}
    if ($S) {
        $left = @(Stop-TestSshd $S)
        if ($left.Count -eq 0) { Ok "Stop-TestSshd: no process of the fixture left (the remote daemon and its sessions included)" } else { Bad "Stop-TestSshd" "left: $($left -join ', ')" }
    }
}
Total "git-remote (Windows)"
exit (Get-HaettyFailed)
