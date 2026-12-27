param([Parameter(Mandatory = $true)][string]$Exe, [string]$GitRoot = "")
$env:HAETTY_E2E_QUIET = "1"
$ErrorActionPreference = "Continue"
. (Join-Path $PSScriptRoot "..\..\test-guard.ps1")
. (Join-Path $PSScriptRoot "sshd.ps1")
$tools = Get-TestSshdTools $GitRoot
if (-not $tools) { Write-Host "SKIP git-remote.ps1: no Git for Windows sshd.exe (<Git>\usr\bin\sshd.exe)"; Write-Host "TOTAL gitremote (Windows): 0 passed, 0 failed"; exit 0 }
. (Join-Path $PSScriptRoot "lib.ps1")
$Exe = (Resolve-Path -LiteralPath $Exe).ProviderPath
$headless = Join-Path (Split-Path $Exe) "haetty-headless.exe"
$realGit = Join-Path $tools.Root "mingw64\bin\git.exe"
if (-not (Test-Path -LiteralPath $realGit -PathType Leaf)) { throw "git-remote.ps1: no git.exe in Git for Windows' mingw64\bin" }
$ssh = if ($tools.WindowsSsh) { $tools.WindowsSsh } else { $tools.GitSsh }
$W = New-HaettyRun "gitremote" -NoDesktop
if (-not $W) { throw "git-remote.ps1: no run folder (lib.ps1 failed)" }
$W = (Get-Item -LiteralPath $W).FullName
$cmd = Join-Path $env:SystemRoot "System32\cmd.exe"
$ps = Join-Path $env:SystemRoot "System32\WindowsPowerShell\v1.0\powershell.exe"
foreach ($d in "launch", "lrepo", "rrepos", "wrap") { New-Item -ItemType Directory -Force "$W\$d" | Out-Null }
$RREPO = "qrepo-7f3"; $RWT = "qwt-7f3"; $RBRANCH = "qbranch-7f3"
$RR = "$W\rrepos\$RREPO"
$GitLog = "$W\git.log"
$script:S = $null; $script:Gui = $null; $script:Daemon = $null; $script:RunStopped = $false

function Plain([string]$Text) {
    $t = $Text -replace [regex]::Escape($W), '<run>' -replace [regex]::Escape(($W -replace '\\', '/')), '<run>' -replace [regex]::Escape($env:HAETTY_REAL_HOME), '%USERPROFILE%'
    foreach ($n in $env:USERNAME, $env:COMPUTERNAME) { if ($n) { $t = $t -replace "(?i)\b$([regex]::Escape($n))\b", '<name>' } }
    $t
}
function G([string]$Repo) { $o = & $script:GitExe -C $Repo -c user.name=t -c user.email=t@example.invalid -c commit.gpgsign=false @args 2>$null; $o }
function G1([string]$Repo) { "$(@(G $Repo @args)[0])" }
function Put([string]$Path, [string]$Text) { [IO.File]::WriteAllText($Path, $Text, (New-Object Text.UTF8Encoding $false)) }
function Lines-Of([string]$Path) {
    try {
        $f = [IO.File]::Open($Path, "Open", "Read", "ReadWrite, Delete")
        try { @((New-Object IO.StreamReader $f, ([Text.Encoding]::UTF8)).ReadToEnd() -split "`r?`n" | Where-Object { $_ }) } finally { $f.Dispose() }
    } catch [IO.IOException] { @() }
}
function Log-Lines { Lines-Of "$W\gui.log" }
function Count([string]$What) { @(Log-Lines | Where-Object { $_.Contains($What) }).Count }
function Count-Like([string]$Pattern) { @(Log-Lines | Where-Object { $_ -match $Pattern }).Count }
function Wait-Log([string]$What, [int]$N = 1, [int]$Tries = 80) { for ($i = 0; $i -lt $Tries; $i++) { if ((Count $What) -ge $N) { return $true }; Start-Sleep -Milliseconds 250 }; (Count $What) -ge $N }
function Wait-Until([scriptblock]$Is, [int]$Tries = 60) { for ($i = 0; $i -lt $Tries; $i++) { if (& $Is) { return $true }; Start-Sleep -Milliseconds 250 }; [bool](& $Is) }
function Tail([string]$Pattern, [int]$Last = 4) { Plain ((@(Log-Lines | Where-Object { $_ -match $Pattern }) | Select-Object -Last $Last | ForEach-Object { $_ -replace '^\S+ \S+ ', '' }) -join " | ") }
function Check([bool]$Is, [string]$Good, [string]$Name, [string]$Why = "") { if ($Is) { Ok $Good } else { Bad $Name $(if ($Why) { $Why } else { Tail 'git screen:' }) } }
function Tab-Cause { $c = @(Log-Lines | Where-Object { $_ -match 'remote test-r: tab \d+: cannot start' }) | Select-Object -Last 1; if ($c) { "cause: the remote daemon could not start a remote tab's program ($(Plain ($c -replace '^\S+ \S+ ', '')))" } else { "the window's log has no 'cannot start' line of a remote tab" } }
function GQ { @(Lines-Of "$($script:S.Dir)\rdaemon.log" | Where-Object { $_.Contains("query GetGit:") }).Count }
function Git-Calls { @(Lines-Of $GitLog) }
function GLog([string]$Pattern) { @(Git-Calls | Where-Object { $_ -match $Pattern }).Count }
function Folder-Of([string]$Path) { Get-HaettyNormPath (ConvertFrom-TestSshdPosix ($Path -replace '^\\\\\?\\', '')) }
function Ran-In([string]$Folder, [string]$Words) {
    @(Git-Calls | Where-Object { $i = $_.IndexOf('|'); $i -gt 0 -and $_.Substring($i + 1) -ceq $Words -and (Folder-Of $_.Substring(0, $i)) -eq (Folder-Of $Folder) }).Count
}
function Fetch-Here { Ran-In $RR "fetch --all --prune" }
function Shown([string]$Pattern) { Plain ((@(Git-Calls | Where-Object { $_ -match $Pattern }) | Select-Object -First 3) -join " || ") }
function Stop-Run {
    if ($script:RunStopped) { return }
    $script:RunStopped = $true
    $ours = @($script:Gui, $script:Daemon | Where-Object { $_ })
    try { Stop-Gui } catch {}
    foreach ($p in $ours) { if (-not $p.HasExited) { try { $p.Kill() } catch {} }; [void]$p.WaitForExit(10000) }
    $left = @()
    if ($script:S) { try { $left += @(Stop-TestSshd $script:S) } catch { $left += "Stop-TestSshd: $_" } }
    $left += @($ours | Where-Object { -not $_.HasExited } | ForEach-Object { $_.Id })
    $under = @(Get-CimInstance Win32_Process | Where-Object { $_.ExecutablePath -and $_.ExecutablePath.StartsWith("$W\", [StringComparison]::OrdinalIgnoreCase) })
    foreach ($p in $under) { $left += "$($p.ProcessId) $($p.Name)"; Stop-Process -Id $p.ProcessId -Force -ErrorAction SilentlyContinue }
    if ($left.Count -eq 0) { Ok "nothing of the run is left running: the window, its daemon, the sshd, its logins and the remote daemon are gone" } else { Bad "leftovers" "still there after the stop: $($left -join ', ')" }
}
function Finish([switch]$Stopped) {
    Stop-Run
    Total "gitremote (Windows)" -Stopped:$Stopped
    exit $(if ($Stopped) { 2 } else { Get-HaettyFailed })
}
function Send-Quiet([scriptblock]$Do) {
    try { & $Do } catch { Bad "keys" "$_"; Finish -Stopped }
}
function K { $keys = $args; Send-Quiet { foreach ($c in $keys) { Quiet-Chord $script:Gui.Id $c } } }
function Type-In([string]$Text) { Send-Quiet { Quiet-Type $script:Gui.Id $Text } }
function Pal([string]$Filter) {
    $n = Count "action command_palette"
    K "ctrl+shift+p"
    if (-not (Wait-Log "action command_palette" ($n + 1) 40)) { Bad "keys" "ctrl+shift+p did not open the palette in 10 s"; Finish -Stopped }
    Type-In $Filter; K "enter"
}
function Host-Tab([int]$N, [string]$Name) {
    Pal "ssh connect"
    [void](Wait-Until { (Count-Like 'hosts: \d+ rows') -ge $N } 80)
    K "/"; Type-In $Name; K "enter" "enter"
}
function Login-Shell([string]$Words) { Invoke-TestSsh $script:S $ssh @("-T", $script:S.HostAlias, ('$SHELL -l -c ' + "'" + $Words + "'")) -TimeoutMs 60000 }

try {
    @'
using System;
using System.Diagnostics;
using System.IO;
using System.Reflection;
using System.Text;
using System.Threading;
public static class Wrap {
    public static int Main(string[] a) {
        string self = Assembly.GetEntryAssembly().Location;
        if (Path.GetFileNameWithoutExtension(self).ToLowerInvariant() == "tailscale") return 2;
        string line = Environment.CommandLine;
        int i = 0;
        if (line.StartsWith("\"")) { i = line.IndexOf('"', 1); i = i < 0 ? line.Length : i + 1; }
        else { while (i < line.Length && line[i] != ' ' && line[i] != '\t') i++; }
        byte[] row = new UTF8Encoding(false).GetBytes(Directory.GetCurrentDirectory() + "|" + string.Join(" ", a) + "\n");
        bool logged = false;
        for (int t = 0; t < 300 && !logged; t++) {
            try { using (FileStream f = new FileStream(@"__LOG__", FileMode.Append, FileAccess.Write, FileShare.Read)) { f.Write(row, 0, row.Length); } logged = true; }
            catch (IOException) { Thread.Sleep(10); }
        }
        if (!logged) return 97;
        ProcessStartInfo p = new ProcessStartInfo(@"__GIT__", line.Substring(i).TrimStart(' ', '\t'));
        p.UseShellExecute = false;
        using (Process g = Process.Start(p)) { g.WaitForExit(); return g.ExitCode; }
    }
}
'@.Replace("__LOG__", $GitLog).Replace("__GIT__", $realGit) | Set-Content -Path "$W\wrap\wrap.cs" -Encoding utf8
    & $ps -NoProfile -NonInteractive -Command "Add-Type -TypeDefinition ([IO.File]::ReadAllText('$W\wrap\wrap.cs')) -OutputAssembly '$W\wrap\git.exe' -OutputType ConsoleApplication" | Out-Null
    if (-not (Test-Path "$W\wrap\git.exe")) { throw "git-remote.ps1: the logging git.exe was not built" }
    Copy-Item "$W\wrap\git.exe" "$W\bin\tailscale.exe"

    Put "$W\wrap\gitconfig" ""
    $script:S = Start-TestSshd -Dir "$W\s" -GitRoot $GitRoot -HostAlias "test-r" -RemoteEnv @{ HAETTY_LOG = "debug"; HAETTY_LOG_FILE = "$W\s\rdaemon.log"; GIT_CONFIG_NOSYSTEM = "1"; GIT_CONFIG_GLOBAL = "$W\wrap\gitconfig" }
    $S = $script:S
    foreach ($l in $S.Evidence) { Write-Host "INFO $(Plain $l)" }
    Ok "isolated sshd on 127.0.0.1:$($S.Port) (pid $($S.ListenerPid)), its probe passed; the link's ssh: $(Plain $ssh)"
    Copy-Item -LiteralPath $Exe (Join-Path $S.RemoteBin "haetty.exe")
    if (Test-Path -LiteralPath $headless) { Copy-Item -LiteralPath $headless (Join-Path $S.RemoteBin "haetty-headless.exe") }
    Copy-Item "$W\wrap\git.exe" (Join-Path $S.RemoteBin "git.exe")

    & $script:GitExe init -q -b main "$W\lrepo"; G "$W\lrepo" config core.autocrlf false
    Put "$W\lrepo\l.txt" "l`n"; G "$W\lrepo" add .; G "$W\lrepo" commit -qm "local 1"
    & $script:GitExe init -q -b main $RR; G $RR config core.autocrlf false
    foreach ($i in 1, 2, 3) { Put "$RR\r$i.txt" "r$i`n"; G $RR add .; G $RR commit -qm "remote $i" }
    G $RR worktree add -q -b $RBRANCH "$W\rrepos\$RWT"
    Put "$W\rrepos\$RWT\w.txt" "w`n"; G "$W\rrepos\$RWT" add .; G "$W\rrepos\$RWT" commit -qm "wt 4"
    Put "$RR\r1.txt" "r1`ndirty`n"; Put "$RR\new.txt" "new`n"
    $RHEAD = G1 $RR rev-parse HEAD; $RSTAT = (G $RR status --porcelain=v1) -join "|"
    Put "$($S.Dir)\rcfg\config" "git-repos = $RR`n"
    Put "$W\cfg\config" "git-repos = $W\lrepo`nssh-host.test-r.daemon = yes`n"

    $r = Login-Shell "cd $(ConvertTo-TestSshdPosix $RR) && command -v git && git rev-parse --is-inside-work-tree"
    $found = "$(@($r.Out -split "`r?`n")[0])".Trim()
    if ($r.Rc -ne 0 -or (Folder-Of $found) -ne (Folder-Of (Join-Path $S.RemoteBin "git")) -or (Ran-In $RR "rev-parse --is-inside-work-tree") -ne 1) {
        throw "refusing: the git of a login shell there is not the logging one, or its line is not in the log (exit $($r.Rc), git '$found', log: $(Shown '.'))"
    }
    Remove-Item -LiteralPath $GitLog

    $env:HAETTY_SSH_CONFIG = $S.Config
    $env:PATH = "$W\bin;$(Split-Path $ssh);$(Split-Path $script:GitExe);$env:PATH"
    Set-HaettyClaudeGuard

    $script:Gui = Start-Quiet (@($Exe, "--cols", "140", "--rows", "30", "--restore-tabs", "false", "--start-folder", "launch") + (Cmd-Tab-Args) + (Engine-Args) + @($cmd, "/d", "/k", "rem")) "$W\launch"
    [void](Wait-Until { @((Status).sessions).Count -ge 1 })
    $script:Daemon = Get-Process -Id ([int](Status).daemon_pid) -ErrorAction SilentlyContinue
    if (-not $script:Daemon) { throw "the window's daemon is not up" }
    [void]$script:Daemon.Handle; [void]$script:Gui.Handle
    Start-Sleep 2
    Host-Tab 1 "test-r"
    Check (Wait-Log "remote test-r: connected" 1 160) "a remote tab on a daemon host: the link is up" "connect" (Tail 'remote|hosts')
    Start-Sleep 2
    Check ((Count "git screen:") -eq 0) "before the screen opens: no git line" "closed"
    Check ((GQ) -eq 0) "before the screen opens: the remote daemon answered no GetGit" "early ask" "$(GQ)"

    Pal "git repositories"
    Check (Wait-Log "git screen: opened, 1 repositories") "the palette's Git: the local repository" "open"
    Check (Wait-Log "git screen: remote, 1 host(s), 2 repositories") "the connected host is shown with the remote repository and its worktree" "remote rows"
    Check (Wait-Log "git screen: remote read, 0 refused") "the remote reads were all answered (0 refused)" "remote read"
    Check ((GQ) -ge 1) "the remote daemon answered GetGit ($(GQ))" "no ask" "$(GQ)"
    Check (Wait-Log "git screen: log of the selected repository, 1 commit(s)") "the first row is the local repository (its log, 1 commit)" "log local" (Tail 'git screen: log')
    K "down"
    Check (Wait-Log "git screen: log of the selected repository, 3 commit(s)") "Down skips the host header: the remote repository's log, 3 commits" "log remote" (Tail 'git screen: log')
    $l = Count "git screen: log"
    K "down"
    Check (Wait-Log "git screen: log of the selected repository, 4 commit(s)") "Down: the remote worktree under its repository, 4 commits" "log remote wt" (Tail 'git screen: log')
    K "up"; Start-Sleep 1
    Check ((Count "git screen: log") -eq ($l + 1)) "back up: the remote log already read is not read again" "cache" (Tail 'git screen: log' 3)
    K "enter" "enter"
    Check (Wait-Log "git screen: diff, 1 file(s) of 1 changed") "Enter on the newest remote commit: its diff, the one file it changed" "commit diff" (Tail 'git screen: diff')
    K "esc" "esc"
    K "d"
    Check (Wait-Log "git screen: diff, 2 file(s) of 2 changed") "d: the remote working-tree diff (the changed file and the untracked one)" "tree diff" (Tail 'git screen: diff')
    K "esc"
    Start-Sleep -Milliseconds 600
    $pulls = Count "git screen: remote pull in a new tab"
    K "shift+p"
    Start-Sleep 1
    if ((Count "git screen: remote pull in a new tab") -gt $pulls) { Bad "keys" "shift+p reached the window as p (its shift was lost on the way), so a pull tab opened"; Finish -Stopped }
    Check ((GLog '(^|[ |])push( |$)') -eq 0) "P on a remote repository: nothing was pushed" "push" (Shown 'push')
    Check ((G1 $RR rev-parse HEAD) -eq $RHEAD -and ((G $RR status --porcelain=v1) -join "|") -eq $RSTAT) "the remote repository is unchanged after the write key" "changed" ((G $RR status --short) -join " | ")
    $byDaemon = GLog '\|-C '
    Check ((GLog '(^|[ |])fetch( |$)') -eq 0 -and $byDaemon -ge 1) "the remote daemon never ran fetch while the screen was read ($byDaemon git calls of its own in the log)" "fetch by daemon" "$byDaemon calls of the daemon logged; $(Shown 'fetch')"

    K "f"
    Check (Wait-Log "git screen: remote fetch in a new tab") "f on a remote repository: a fetch tab opened and the screen closed" "fetch tab" (Tail 'git screen:' 3)
    [void](Wait-Until { (Fetch-Here) -ge 1 })
    Check ((Fetch-Here) -eq 1) "the remote tab's shell ran git fetch --all --prune in the repository's folder" "fetch ran" "$(Tab-Cause) :: git calls on the remote: $(Shown 'fetch|pull|push')"
    Check ((GLog '(^|[ |])(pull|push|clone|remote|--upload-pack|--exec)( |$)') -eq 0) "no pull, push, clone, remote, --upload-pack or --exec ran on the remote" "other git" (Shown 'pull|push|clone|remote|upload|exec')

    Pal "git repositories"
    Check ((Wait-Log "git screen: remote, 1 host(s), 2 repositories" 2) -and (Wait-Log "git screen: remote read, 0 refused" 2)) "opened again: the host read again" "reopen"
    $g0 = GQ; $rr0 = Count "git screen: remote read"; $ld0 = Count "git screen: remote link down"
    Stop-TestSshdListener $S
    $dropped = Stop-TestSshdConnection $S
    $since = [Diagnostics.Stopwatch]::StartNew()
    $lost = Wait-Log "remote test-r: connection lost"
    if (-not $lost) { [void](Wait-Log "remote test-r: connection lost" 1 200) }
    $late = if ((Count "remote test-r: connection lost") -ge 1) { "it came about $([int]$since.Elapsed.TotalSeconds) s after the drop" } else { "it did not come in 70 s either" }
    Check $lost "the link dropped: connection lost" "lost" "not within 20 s of the end of $dropped connection process(es) of the sshd; $late; with no remote tab alive only the silence rule is left to notice it; $(Tab-Cause) :: $(Tail 'remote test-r:' 3)"
    K "r"
    Check (Wait-Log "git screen: remote link down, 1 host(s)" ($ld0 + 1)) "r with the link down: the screen says the link is down" "down line" (Tail 'git screen:' 3)
    Start-Sleep 2
    Check ((GQ) -eq $g0) "no GetGit was sent while the link was down ($g0 before and after)" "ask while down" "$g0 -> $(GQ)"
    if (-not (Start-TestSshdListener $S)) { Bad "sshd again" "port $($S.Port) was taken while the listener was down" }
    Check (Wait-Log "remote test-r: connected" 2 200) "the link came back by itself" "reconnect" (Tail 'remote')
    Check (Wait-Log "git screen: remote read, 0 refused" ($rr0 + 1) 60) "link up again: the host was read once more" "re-read"
    Check ((GQ) -gt $g0) "the remote daemon answered GetGit again ($g0 -> $(GQ))" "no re-ask" "$(GQ)"
    $cl = Count "git screen: closed"
    K "esc"
    Check (Wait-Log "git screen: closed" ($cl + 1)) "Esc closes the screen" "close" (Tail 'git screen:' 2)

    $folder = "$([regex]::Escape($W))|$([regex]::Escape(($W -replace '\\', '/')))|$([regex]::Escape((ConvertTo-TestSshdPosix $W)))"
    $names = "test-r|$RREPO|$RWT|$RBRANCH|lrepo|$folder"
    $far = "$RREPO|$RWT|$RBRANCH"
    $hit = @(Log-Lines | Where-Object { $_.Contains("git screen:") -and $_ -match $names })
    Check ($hit.Count -eq 0) "the window's git lines name no host, repository, branch or folder" "gui log" (Plain (($hit | Select-Object -First 2) -join " | "))
    $hit = @(Log-Lines | Where-Object { $_ -match $far })
    Check ($hit.Count -eq 0) "the window's log names no remote repository, worktree or branch" "gui log names" (Plain (($hit | Select-Object -First 2) -join " | "))
    $there = @(Lines-Of "$($S.Dir)\rdaemon.log")
    $hit = @($there | Where-Object { $_.Contains("GetGit") -and $_ -match "$names|[\\/]" })
    Check ($hit.Count -eq 0) "the remote daemon's GetGit lines name no host, repository, branch or folder" "daemon log" (Plain (($hit | Select-Object -First 2) -join " | "))
    $hit = @($there | Where-Object { $_ -match $far })
    Check ($hit.Count -eq 0) "the remote daemon's log names no repository, worktree or branch" "daemon log names" (Plain (($hit | Select-Object -First 2) -join " | "))
} catch {
    Bad "script error" "$($_.InvocationInfo.ScriptName):$($_.InvocationInfo.ScriptLineNumber): $(Plain $_.Exception.Message)"
}
Finish
