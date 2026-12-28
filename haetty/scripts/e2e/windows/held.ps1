param([Parameter(Mandatory = $true)][string]$Exe)
$ErrorActionPreference = "Continue"
$env:HAETTY_E2E_QUIET = "1"
$origExe = (Resolve-Path -LiteralPath $Exe).ProviderPath
. (Join-Path $PSScriptRoot "lib.ps1")

$script:RunStart = (Get-Date).AddSeconds(-2)
$script:Aborted = $false
$script:OwnedByPid = @{}

$W = New-HaettyRun "heldrun" -NoDesktop
if (-not $W) { throw "held.ps1: no run folder (lib.ps1 failed)" }
$W = (Get-Item -LiteralPath $W).FullName
Copy-Item -LiteralPath $origExe "$W\bin\haetty.exe" -Force -ErrorAction Stop
$origHeadless = Join-Path (Split-Path $origExe) "haetty-headless.exe"
if (Test-Path -LiteralPath $origHeadless -PathType Leaf) {
    Copy-Item -LiteralPath $origHeadless "$W\bin\haetty-headless.exe" -Force -ErrorAction Stop
}
$Exe = "$W\bin\haetty.exe"

foreach ($d in "$W\fakebin", "$W\proj") {
    New-Item -ItemType Directory -Force $d | Out-Null
}
foreach ($k in "HAETTY_WINDOW", "HAETTY_ATTACH", "HAETTY_DUMP_FRAME", "SSH_CONNECTION", "SSH_CLIENT", "SSH_TTY") {
    Remove-Item "env:$k" -ErrorAction SilentlyContinue
}

function Write-Lf([string]$Path, [string]$Text) {
    $parent = Split-Path -Parent $Path
    if ($parent) { New-Item -ItemType Directory -Force $parent | Out-Null }
    [IO.File]::WriteAllText($Path, ($Text -replace "`r`n", "`n"), (New-Object Text.UTF8Encoding $false))
}

$claudeSrc = @'
using System;
using System.IO;
using System.Text;
using System.Threading;
public static class HeldClaude {
  const string LogPath = @"__LOG__";
  public static int Main() {
    string line = Environment.CurrentDirectory + "\n";
    for (int i = 0; i < 40; i++) {
      try {
        File.AppendAllText(LogPath, line, new UTF8Encoding(false));
        break;
      } catch (IOException) {
        Thread.Sleep(25);
      }
    }
    Console.Write("\x1b[?25lHELDCLAUDE\r\n");
    Console.Out.Flush();
    Thread.Sleep(600000);
    return 0;
  }
}
'@

$sleeperSrc = @'
using System.Threading;
public static class HeldSleeper {
  public static int Main() {
    Thread.Sleep(600000);
    return 0;
  }
}
'@

$ps5 = Join-Path $env:SystemRoot "System32\WindowsPowerShell\v1.0\powershell.exe"
$StartedLog = "$W\started.log"
$FakeClaudeExe = "$W\fakebin\claude.exe"
$SleeperExe = "$W\bin\sleeper.exe"
$R = "$W\proj"

Remove-Item -LiteralPath $StartedLog, $FakeClaudeExe, $SleeperExe -Force -ErrorAction SilentlyContinue
Write-Lf "$W\held-claude.cs" ($claudeSrc.Replace("__LOG__", $StartedLog))
Write-Lf "$W\held-sleeper.cs" $sleeperSrc
& $ps5 -NoProfile -NonInteractive -Command "Add-Type -TypeDefinition ([IO.File]::ReadAllText('$W\held-claude.cs')) -OutputAssembly '$FakeClaudeExe' -OutputType ConsoleApplication" | Out-Null
& $ps5 -NoProfile -NonInteractive -Command "Add-Type -TypeDefinition ([IO.File]::ReadAllText('$W\held-sleeper.cs')) -OutputAssembly '$SleeperExe' -OutputType ConsoleApplication" | Out-Null
foreach ($built in $FakeClaudeExe, $SleeperExe) {
    if (-not (Test-Path -LiteralPath $built -PathType Leaf)) { throw "held.ps1: failed to compile $built" }
}

function Read-ProcPath([System.Diagnostics.Process]$Proc) {
    for ($try = 0; $try -lt 10; $try++) {
        try {
            $path = $Proc.MainModule.FileName
            if ($path) { return $path }
        } catch {}
        if ($try -eq 0) {
            try {
                $row = Get-CimInstance Win32_Process -Filter "ProcessId = $($Proc.Id)" -ErrorAction SilentlyContinue
                if ($row -and $row.ExecutablePath) { return [string]$row.ExecutablePath }
            } catch {}
        }
        try { if ($Proc.HasExited) { return "" } } catch { return "" }
        Start-Sleep -Milliseconds 25
    }
    ""
}
function Track-Proc([System.Diagnostics.Process]$Proc, [string]$WantPath = $Exe) {
    if (-not $Proc -or $Proc.Id -le 0 -or $Proc.Id -eq $PID) { return }
    if ($script:OwnedByPid.ContainsKey($Proc.Id)) { return }
    try {
        $null = $Proc.Handle
        if ($Proc.HasExited -or $Proc.StartTime -lt $script:RunStart) { return }
        $path = Read-ProcPath $Proc
        if (-not $path -or $path -ine $WantPath) { return }
        $script:OwnedByPid[$Proc.Id] = $Proc
    } catch {}
}
function Track-Pid([int]$PidVal, [datetime]$NotBefore, [string]$PathPrefix = "", [int]$WantParent = 0) {
    if ($PidVal -le 0 -or $PidVal -eq $PID -or $script:OwnedByPid.ContainsKey($PidVal)) { return }
    $pr = $null
    try {
        $pr = Get-Process -Id $PidVal -ErrorAction Stop
        $null = $pr.Handle
        if ($pr.HasExited -or $pr.StartTime -lt $NotBefore -or $pr.StartTime -lt $script:RunStart) {
            $pr.Dispose()
            return
        }
        if ($PathPrefix) {
            $path = $pr.MainModule.FileName
            if (-not $path -or -not $path.StartsWith($PathPrefix, [StringComparison]::OrdinalIgnoreCase)) {
                $pr.Dispose()
                return
            }
        }
        if ($WantParent -gt 0) {
            $row = Get-CimInstance Win32_Process -Filter "ProcessId = $PidVal" -ErrorAction SilentlyContinue
            if (-not $row -or [int]$row.ParentProcessId -ne $WantParent) {
                $pr.Dispose()
                return
            }
        }
        $script:OwnedByPid[$PidVal] = $pr
    } catch { if ($pr) { $pr.Dispose() } }
}
function Track-RunProcs {
    foreach ($wp in @(Get-CimInstance Win32_Process | Where-Object { $_.ExecutablePath -and $_.ExecutablePath.StartsWith("$W\", [StringComparison]::OrdinalIgnoreCase) })) {
        Track-Pid ([int]$wp.ProcessId) $script:RunStart "$W\"
    }
}
function Capture-Children {
    for ($passIdx = 0; $passIdx -lt 2; $passIdx++) {
        $snap = @($script:OwnedByPid.Values)
        foreach ($parent in $snap) {
            try {
                if ($parent.HasExited) { continue }
                $ppid = $parent.Id
                $pstart = $parent.StartTime
                foreach ($ch in @(Get-CimInstance Win32_Process -Filter "ParentProcessId = $ppid")) {
                    Track-Pid ([int]$ch.ProcessId) $pstart "" $ppid
                }
            } catch {}
        }
    }
}
function Status-Obj {
    $raw = Run-Haetty @("status", "--json") $null @{ HAETTY_LOG = "warn" }
    if (-not $raw) { return $null }
    try { $raw | ConvertFrom-Json } catch { $null }
}
function Daemon-Pid {
    $st = Status-Obj
    if ($st -and $st.daemon_pid) {
        $dp = [int]$st.daemon_pid
        Track-Pid $dp $script:RunStart "$W\"
        $dp
    } else { 0 }
}
function Owned-Alive {
    Track-RunProcs
    $alive = New-Object System.Collections.Generic.List[int]
    foreach ($pr in $script:OwnedByPid.Values) {
        try { if (-not $pr.HasExited) { [void]$alive.Add($pr.Id) } } catch {}
    }
    @($alive)
}
function Wait-For([int]$Sec, [scriptblock]$Cond) {
    $end = (Get-Date).AddSeconds($Sec)
    while ((Get-Date) -lt $end) { if (& $Cond) { return $true }; Start-Sleep -Milliseconds 250 }
    [bool](& $Cond)
}
function Kill-Handle([int]$PidVal) {
    if ($PidVal -le 0 -or -not $script:OwnedByPid.ContainsKey($PidVal)) { return $false }
    $pr = $script:OwnedByPid[$PidVal]
    try { if (-not $pr.HasExited) { $pr.Kill() } } catch {}
    Wait-For 10 { try { $pr.HasExited } catch { $true } }
}
function Close-GuiOnly([int]$PidVal) {
    $gone = Kill-Handle $PidVal
    Start-Sleep -Milliseconds 400
    $gone
}
function Teardown {
    Track-RunProcs
    Capture-Children
    foreach ($wp in @(Get-CimInstance Win32_Process | Where-Object { $_.ExecutablePath -and $_.ExecutablePath -ieq $Exe -and "$($_.CommandLine)" -notmatch '\bdaemon\b' })) {
        $wid = [int]$wp.ProcessId
        Track-Pid $wid $script:RunStart "$W\"
        [void](Kill-Handle $wid)
    }
    $d = Daemon-Pid
    Capture-Children
    if ($d -gt 0 -and $script:OwnedByPid.ContainsKey($d)) { [void](Kill-Handle $d) }
    Track-RunProcs
    Capture-Children
    foreach ($pr in @($script:OwnedByPid.Values)) {
        try { if (-not $pr.HasExited) { $pr.Kill() } } catch {}
    }
    foreach ($pr in @($script:OwnedByPid.Values)) {
        [void](Wait-For 5 { try { $pr.HasExited } catch { $true } })
    }
    Start-Sleep -Milliseconds 300
}

function Norm-Path([string]$Path) {
    if (-not $Path) { return "" }
    $Path.Replace('/', '\').TrimEnd('\').ToLowerInvariant()
}
function Write-Cfg([string]$WorkerCmd, [string]$Extra = "") {
    $lines = @(
        "worker-command = $WorkerCmd"
        "sidebar = true"
        "mcp-task-repos = $R"
    )
    if ($Extra) { $lines += $Extra }
    Write-Lf "$W\cfg\config" (($lines -join "`n") + "`n")
}
function Tab-Count {
    $last = "$W\state\tabs\last.tsv"
    if (-not (Test-Path -LiteralPath $last)) { return 0 }
    try {
        $fs = [IO.File]::Open($last, "Open", "Read", "ReadWrite, Delete")
        try {
            $txt = (New-Object IO.StreamReader $fs, ([Text.Encoding]::UTF8)).ReadToEnd()
            @($txt -split "`r?`n" | Where-Object { $_ -and -not $_.StartsWith("#") }).Count
        } finally { $fs.Dispose() }
    } catch { 0 }
}
function State-Of([string]$Folder) {
    $want = Norm-Path $Folder
    $st = Status-Obj
    if ($null -eq $st) { return "err" }
    if (-not $st.sessions) { return "gone" }
    $m = @($st.sessions | Where-Object { (Norm-Path ([string]$_.cwd)) -eq $want })
    if ($m.Count) { [string]$m[0].state } else { "gone" }
}
function Last-Started {
    if (-not (Test-Path -LiteralPath $StartedLog)) { return "" }
    try {
        $fs = [IO.File]::Open($StartedLog, "Open", "Read", "ReadWrite, Delete")
        try {
            $txt = (New-Object IO.StreamReader $fs, ([Text.Encoding]::UTF8)).ReadToEnd()
            $lines = @($txt -split "`r?`n" | Where-Object { $_.Trim() })
            if ($lines.Count) { $lines[-1].Trim() } else { "" }
        } finally { $fs.Dispose() }
    } catch { "" }
}
function Call-TaskNew([string]$Title) {
    $repoJson = $R.Replace('\', '\\')
    $body = @(
        '{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18"}}'
        '{"jsonrpc":"2.0","method":"notifications/initialized"}'
        ('{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"task_new","arguments":{"repo":"' + $repoJson + '","brief":"# ' + $Title + '\n\nHandle CRLF line ends."}}}')
    ) -join "`n"
    $psi = New-Object System.Diagnostics.ProcessStartInfo
    $psi.FileName = $Exe
    foreach ($a in @("mcp", "--tasks", "bot")) { [void]$psi.ArgumentList.Add($a) }
    $psi.WorkingDirectory = "$W\home"
    $psi.UseShellExecute = $false; $psi.CreateNoWindow = $true
    $psi.RedirectStandardInput = $true; $psi.RedirectStandardOutput = $true; $psi.RedirectStandardError = $true
    $psi.StandardOutputEncoding = [Text.Encoding]::UTF8; $psi.StandardErrorEncoding = [Text.Encoding]::UTF8
    $psi.Environment["HAETTY_LOG"] = "warn"
    $proc = [System.Diagnostics.Process]::Start($psi)
    Track-Proc $proc
    $outTask = $proc.StandardOutput.ReadToEndAsync()
    $errTask = $proc.StandardError.ReadToEndAsync()
    $bytes = [Text.Encoding]::UTF8.GetBytes($body + "`n")
    $proc.StandardInput.BaseStream.Write($bytes, 0, $bytes.Length)
    $proc.StandardInput.Close()
    if (-not $proc.WaitForExit(30000)) { [void](Kill-Handle $proc.Id) }
    [void][System.Threading.Tasks.Task]::WaitAll(@($outTask, $errTask), 5000)
    $o = if ($outTask.IsCompleted) { $outTask.Result } else { "" }
    $e = if ($errTask.IsCompleted) { $errTask.Result } else { "" }
    Write-Lf "$W\mcp.out" $o
    Write-Lf "$W\mcp.err" $e
    $o
}
function Open-HeldGui {
    $al = @($Exe, "--cols", "150", "--rows", "30", "--restore-tabs", "false", "--start-folder", "launch") + (Engine-Args) + @($SleeperExe)
    $pr = Start-Quiet $al "$W\home"
    $script:Gui = $pr
    Track-Proc $pr
    Quiet-Up $pr.Id
    Start-Sleep 2
    [void](Daemon-Pid)
    Capture-Children
    [int]$pr.Id
}
function Send-Quiet([scriptblock]$Do) {
    try { & $Do } catch {
        $script:Aborted = $true
        Bad "keys" "$_"
        Teardown
        Total "held (Windows)" -Stopped
        exit 2
    }
}
function K([int]$PidVal, [string]$Chord, [int]$WaitMs = 500) { Send-Quiet { Quiet-Chord $PidVal $Chord $WaitMs } }

try {
    RepoGit $R init -q -b main
    Write-Lf "$R\a.txt" "one`n"
    RepoGit $R add .
    RepoGit $R commit -qm one

    Write-Cfg $FakeClaudeExe
    $g = Open-HeldGui

    $mcp1 = Call-TaskNew "Fix the parser"
    $wt1 = "$W\proj-tasks\t1-fix-the-parser"
    if ($mcp1.Contains('\"state\":\"held\"') -or $mcp1.Contains('"state":"held"')) { Ok "task_new answers held" } else { Bad "task_new" $mcp1 }
    $task1 = if (Test-Path -LiteralPath "$W\state\tasks\t1.task") { [IO.File]::ReadAllText("$W\state\tasks\t1.task", [Text.Encoding]::UTF8) } else { "" }
    if (@($task1 -split "`r?`n" | Where-Object { $_ -ceq "by=bot" }).Count -ge 1) { Ok "the record says by=bot" } else { Bad "record" $task1 }
    if (Wait-For 12 { (State-Of $wt1) -eq "held" }) { Ok "the session is held" } else { Bad "state" (State-Of $wt1) }
    Start-Sleep 3
    if (-not (Test-Path -LiteralPath $StartedLog)) { Ok "no claude ran" } else { Bad "started" (Last-Started) }
    if ((Tab-Count) -eq 1) { Ok "the window has one tab" } else { Bad "tabs" "$(Tab-Count)" }

    Write-Host "INFO held: activating held sidebar row via keyboard Ctrl+Shift+E + Down + Enter (same sidebar_act(Hit::Worker) path; pointer click and PNG dumps omitted in quiet mode)"
    K $g "ctrl+shift+e" 400
    K $g "down" 300
    K $g "enter" 1000
    if (Wait-For 12 { (Tab-Count) -eq 2 }) { Ok "activating the held line opens a second tab" } else { Bad "activate tabs" "$(Tab-Count)" }
    if (Wait-For 12 { (Norm-Path (Last-Started)) -eq (Norm-Path $wt1) }) { Ok "claude started in the worktree after activation" } else { Bad "start" (Last-Started) }
    if ((State-Of $wt1) -eq "running") { Ok "the session runs" } else { Bad "state after" (State-Of $wt1) }

    if (-not (Close-GuiOnly $g)) { Bad "close before at-once" "window $g still running" }
    Write-Cfg $FakeClaudeExe "mcp-task-start = at-once"
    $g = Open-HeldGui
    [void](Call-TaskNew "Second job")
    $wt2 = "$W\proj-tasks\t2-second-job"
    if (Wait-For 20 { (State-Of $wt2) -eq "running" }) { Ok "at-once: the window started the plain claude without a click" } else { Bad "at-once" (State-Of $wt2) }
    if ((Norm-Path (Last-Started)) -eq (Norm-Path $wt2)) { Ok "at-once: claude ran in the second worktree" } else { Bad "at-once start" (Last-Started) }

    if (-not (Close-GuiOnly $g)) { Bad "close before failing job" "window $g still running" }
    Write-Cfg "$W\missing\claude.exe" "mcp-task-start = at-once"
    $g = Open-HeldGui
    $mcp3 = Call-TaskNew "Failing job"
    $wt3 = "$W\proj-tasks\t3-failing-job"
    $t3Made = ($mcp3.Contains('\"id\":\"t3\"') -or $mcp3.Contains('"id":"t3"')) -and (Test-Path -LiteralPath "$W\state\tasks\t3.task")
    if ($t3Made -and (Wait-For 20 { (State-Of $wt3) -eq "gone" })) { Ok "a start that fails removes the session" } else { Bad "failed start" "made=$t3Made state=$(State-Of $wt3)" }
    $guiAlive = $script:OwnedByPid.ContainsKey($g) -and (-not $script:OwnedByPid[$g].HasExited)
    $daemonLive = (Daemon-Pid) -gt 0
    if ($guiAlive -and $daemonLive) { Ok "the window and the daemon still run" } else { Bad "alive" "gui=$guiAlive daemon=$(Daemon-Pid)" }
    Remove-Item -Recurse -Force $wt3, "$W\state\tasks\t3.task", "$W\state\tasks\t3.briefing.md" -ErrorAction SilentlyContinue
    RepoGit $R worktree prune

    if (-not (Close-GuiOnly $g)) { Bad "close before bypass job" "window $g still running" }
    Write-Cfg "$FakeClaudeExe --dangerously-skip-permissions" "mcp-task-start = at-once"
    $g = Open-HeldGui
    [void](Call-TaskNew "Third job")
    $wt4 = "$W\proj-tasks\t3-third-job"
    Start-Sleep 6
    if ((State-Of $wt4) -eq "held") { Ok "at-once is ignored for a bypassing worker command: still held" } else { Bad "bypass" (State-Of $wt4) }
    $mcp4 = Call-TaskNew "Fourth job"
    if ($mcp4.Contains("at most 3")) { Ok "the fourth open task is refused" } else { Bad "fourth" $mcp4 }
} catch {
    Bad "script error" "$($_.InvocationInfo.ScriptName):$($_.InvocationInfo.ScriptLineNumber): $($_.Exception.Message)"
} finally {
    Teardown
    Start-Sleep -Milliseconds 400
    if (-not $script:Aborted) {
        $remProcs = @(Owned-Alive)
        $liveDaemon = Daemon-Pid
        if ($remProcs.Count -eq 0 -and $liveDaemon -eq 0) { Ok "no process of this run is left" } else { Bad "leftovers" "$($remProcs.Count) process(es), daemon=$liveDaemon" }
    }
    foreach ($pr in @($script:OwnedByPid.Values)) {
        try { $pr.Dispose() } catch {}
    }
}
Total "held (Windows)"
exit (Get-HaettyFailed)
