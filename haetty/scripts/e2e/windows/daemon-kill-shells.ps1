param([Parameter(Mandatory = $true)][string]$Exe)
$ErrorActionPreference = "Continue"
. (Join-Path $PSScriptRoot "..\..\test-guard.ps1")
foreach ($h in (Join-Path $PSScriptRoot "..\..\..\tools\heavy.ps1"), (Join-Path $PSScriptRoot "heavy.ps1")) { if (Test-Path $h) { . $h; break } }
if (-not (Get-Command Enter-HaettyHeavy -ErrorAction SilentlyContinue)) { Write-Host "daemon-kill-shells.ps1: tools\heavy.ps1 not found"; exit 2 }
Enter-HaettyHeavy "daemon-kill-shells.ps1"
$run = Initialize-HaettyGuard -Name HAETTY_TEST_TMP
Set-HaettyClaudeGuard
. (Join-Path $PSScriptRoot "quiet.ps1")
. (Join-Path $PSScriptRoot "own.ps1")
$Exe = (Resolve-Path -LiteralPath $Exe).ProviderPath
if (-not (Test-Path -LiteralPath (Join-Path (Split-Path $Exe) "haetty-headless.exe"))) { Write-Host "daemon-kill-shells.ps1: no haetty-headless.exe beside $Exe (no claude proxy without it)"; exit 2 }
$git = Join-Path $env:HAETTY_REAL_PROGRAMFILES "Git"
$bash = Join-Path $git "bin\bash.exe"
if (-not (Test-Path -LiteralPath $bash)) { Write-Host "daemon-kill-shells.ps1: Git for Windows' bash is needed ($bash)"; exit 2 }
$w = Join-Path $run "killshells"; Assert-HaettyPath $w
$homeDir = Join-Path $w "home"
foreach ($d in $w, "$homeDir\.local\bin", "$homeDir\AppData\Roaming", "$homeDir\AppData\Local") { New-Item -ItemType Directory -Force $d | Out-Null }
. (Join-Path $PSScriptRoot "count.ps1")

$begin = [Diagnostics.Process]::GetCurrentProcess().StartTime
$addr = "127.$(($PID -shr 16) -band 255).$(($PID -shr 8) -band 255).$(($PID -band 255) -bor 1)"
$src = @'
using System; using System.IO; using System.Diagnostics; using System.Threading;
public static class FakeClaude {
  public static int Main(string[] a) {
    string dir = Environment.GetEnvironmentVariable("KILLSHELLS_DIR");
    ProcessStartInfo i = new ProcessStartInfo("ping.exe", "-n 613 " + Environment.GetEnvironmentVariable("KILLSHELLS_ADDR")); i.UseShellExecute = false; i.RedirectStandardOutput = true;
    Process c = Process.Start(i);
    File.WriteAllText(Path.Combine(dir, "claude-start-" + Process.GetCurrentProcess().Id + ".txt"), Process.GetCurrentProcess().Id + " " + (Environment.GetEnvironmentVariable("HAETTY_PROXIED") ?? "unset") + " " + c.Id + "\r\n");
    Thread.Sleep(600000);
    return 0;
  }
}
'@
[IO.File]::WriteAllText("$w\fake.cs", $src)
$ps51 = Join-Path $env:SystemRoot "System32\WindowsPowerShell\v1.0\powershell.exe"
& $ps51 -NoProfile -Command "Add-Type -TypeDefinition ([IO.File]::ReadAllText('$w\fake.cs')) -OutputAssembly '$homeDir\.local\bin\claude.exe' -OutputType ConsoleApplication" | Out-Null
if (-not (Test-Path "$homeDir\.local\bin\claude.exe")) { Write-Host "daemon-kill-shells.ps1: the fake claude.exe was not built"; exit 2 }

$env:HAETTY_INSTANCE = "dev"; $env:HAETTY_SOCKET = "\\.\pipe\haetty-killshells-$PID"
$env:HAETTY_LOG = "info"; $env:KILLSHELLS_DIR = $w; $env:KILLSHELLS_ADDR = $addr
$env:USERPROFILE = $homeDir; $env:HOME = $homeDir; $env:APPDATA = "$homeDir\AppData\Roaming"; $env:LOCALAPPDATA = "$homeDir\AppData\Local"
$env:PATH = @("$homeDir\.local\bin", "$env:SystemRoot\System32", $env:SystemRoot, (Split-Path $ps51), "$git\usr\bin", "$git\bin") -join ';'
foreach ($d in ($env:PATH -split ';')) {
    if ((Test-HaettyClaudeIn $d) -and -not (Test-HaettyInside $d $run)) { Write-Host "daemon-kill-shells.ps1: refusing: a claude outside the run directory is in $d"; exit 2 }
}

function Field([string]$s) { $s -replace '\\', '\\' }
function Tab-Line([string]$name, [string]$program, [string[]]$arguments) {
    "$name`t$(Field $w)`t$(Field $program)`t" + ((@($arguments) | ForEach-Object { Field $_ }) -join [char]0x1f) + "`t`t0`t0"
}
function Processes { @(Get-CimInstance Win32_Process) }
function Below([int]$root, $all) {
    $out = [System.Collections.Generic.List[object]]::new(); $todo = [System.Collections.Generic.Queue[object]]::new()
    $first = $all | Where-Object { $_.ProcessId -eq $root } | Select-Object -First 1
    if ($first) { $todo.Enqueue($first) }
    $seen = @{ $root = $true }
    while ($todo.Count) {
        $p = $todo.Dequeue()
        foreach ($c in $all) {
            if ($c.ParentProcessId -eq $p.ProcessId -and $c.CreationDate -ge $p.CreationDate -and -not $seen.ContainsKey([int]$c.ProcessId)) { $seen[[int]$c.ProcessId] = $true; $out.Add($c); $todo.Enqueue($c) }
        }
    }
    $out.ToArray()
}
function Marked([string]$number, $all) { $all | Where-Object { ($_.Name -in "PING.EXE", "sleep.exe") -and "$($_.CommandLine)" -match "(-n $number $([regex]::Escape($addr))(\s|$)|sleep(\.exe.)? $number\.0$PID$)" -and $_.CreationDate -ge $begin } }
function Running($procs) { $now = @{}; foreach ($p in Processes) { $now["$($p.ProcessId) $($p.CreationDate.Ticks)"] = $true }; @($procs) | Where-Object { $_ -and $now.ContainsKey("$($_.ProcessId) $($_.CreationDate.Ticks)") } }
function Names($procs) { (@($procs) | ForEach-Object { "$($_.Name):$($_.ProcessId)" }) -join " " }
function Status { try { cmd /c "`"$Exe`" status --json" | Out-String | ConvertFrom-Json } catch { $null } }
function Wait-Until([scriptblock]$Cond, [int]$TimeoutMs = 20000) {
    $end = (Get-Date).AddMilliseconds($TimeoutMs)
    while ((Get-Date) -lt $end) { if (& $Cond) { return $true }; Start-Sleep -Milliseconds 250 }
    [bool](& $Cond)
}

function Open-Round([string]$tag, [object[]]$tabs) {
    $state = "$w\state-$tag"
    New-Item -ItemType Directory -Force "$state\tabs", "$w\cfg-$tag" | Out-Null
    $env:HAETTY_STATE_DIR = $state; $env:HAETTY_CONFIG_DIR = "$w\cfg-$tag"; $env:HAETTY_LOG_FILE = "$w\gui-$tag.log"
    $rest = @($tabs | Select-Object -Skip 1 | ForEach-Object { Tab-Line $_.name $_.program $_.args })
    [IO.File]::WriteAllText("$state\tabs\last.tsv", (($rest -join "`n") + "`n"))
    $first = $tabs[0]
    $gui = Start-Quiet (@($Exe, "--cols", "100", "--rows", "24", "--start-folder", "launch", $first.program) + $first.args) $w
    $st = $null
    [void](Wait-Until { $script:lastSt = Status; $script:lastSt -and $script:lastSt.daemon_pid -and @($script:lastSt.sessions).Count -ge $tabs.Count } 20000)
    $st = $script:lastSt
    $held = if ($st -and $st.daemon_pid) { Hold-Process $st.daemon_pid -Path $Exe }
    [pscustomobject]@{ Gui = $gui; Held = $held; Daemon = $(if ($held) { $held.Id } else { 0 }); Sessions = @($(if ($st) { $st.sessions } else { @() })) }
}
function Close-Round($round, $left) {
    Stop-HeldTree $round.Gui
    foreach ($p in @($left)) { Stop-Held (Hold-Listed $p) }
    Stop-Held $round.Held
}

$quiet = @(
    @{ name = "cmd"; program = "cmd.exe"; args = @("/k", "start /b ping -n 611 $addr > nul & claude") },
    @{ name = "powershell"; program = $ps51; args = @("-NoLogo", "-NoProfile", "-NoExit", "-Command", "Start-Process ping.exe -ArgumentList '-n 611 $addr' -NoNewWindow -RedirectStandardOutput bg-ps.txt; claude") },
    @{ name = "gitbash"; program = $bash; args = @("-c", "sleep 611.0$PID & claude") }
)
$r = Open-Round "quiet" $quiet
if (-not $r.Daemon -or $r.Sessions.Count -lt 3) { Bad "three tabs" "daemon $($r.Daemon), $($r.Sessions.Count) sessions (see $w\gui-quiet.log)"; Close-Round $r @() }
else {
    $starts = @()
    [void](Wait-Until {
        $script:startsNow = @(Get-ChildItem "$w\claude-start-*.txt" -ErrorAction SilentlyContinue | ForEach-Object { Get-Content -LiteralPath $_.FullName -ErrorAction SilentlyContinue } | Where-Object { $_ })
        $script:startsNow.Count -ge 3
    } 40000)
    $starts = $script:startsNow
    if ($starts.Count -eq 3 -and @($starts | Where-Object { ($_ -split ' ')[1] -eq "1" }).Count -eq 3) { Ok "the three claude runs went through the proxy (HAETTY_PROXIED=1)" }
    else {
        Bad "proxy" "the fake claudes that started: $($starts -join ' | ')"
        foreach ($s in $r.Sessions) { Write-Host "  session $($s.id) ($($s.state)): $((cmd /c "`"$Exe`" status --screen $($s.id)" | Where-Object { "$_".Trim() } | Select-Object -First 6) -join ' / ')" }
    }
    $all = Processes
    $watch = @(@(Below $r.Daemon $all) + @(Marked "611" $all) + @(Marked "613" $all) | Sort-Object ProcessId -Unique)
    Write-Host "  daemon $($r.Daemon), $($r.Sessions.Count) sessions; before the kill: $(Names $watch)"
    $count = { param($name) @($watch | Where-Object { $_.Name -eq $name }).Count }
    $hosts = (& $count "OpenConsole.exe") + (& $count "conhost.exe")
    foreach ($want in @(@("cmd.exe", 1, "the cmd tab"), @("powershell.exe", 1, "the PowerShell tab"), @("bash.exe", 1, "the Git Bash tab"), @("sleep.exe", 1, "the Git Bash tab's background program"),
            @("PING.EXE", 5, "two background programs and three children of the fake claudes"), @("claude.exe", 6, "three proxies and three fake real claudes"))) {
        if ((& $count $want[0]) -ge $want[1]) { Ok "running before the kill: $($want[2])" } else { Bad "before" "$($want[2]): $(& $count $want[0]) $($want[0])" }
    }
    if ($hosts -ge 3) { Ok "running before the kill: a console host for each tab" } else { Bad "before" "$hosts console hosts" }
    $t0 = Get-Date
    $r.Held.Kill()
    [void](Wait-Until { @(Running $watch).Count -eq 0 } 15000)
    $left = @(Running $watch)
    if ($left.Count -eq 0) { Ok ("the daemon ended by its PID: nothing of the three tabs is left (after {0:N1} s, {1} processes)" -f ((Get-Date) - $t0).TotalSeconds, $watch.Count) }
    else { Bad "left behind" "$($left.Count) of $($watch.Count): $(Names $left)" }
    if (-not $r.Gui.HasExited) { Ok "the window stays" } else { Bad "window" "the window closed with the daemon" }
    Close-Round $r $left
}
Start-Sleep 2

$storm = @(
    @{ name = "cmd"; program = "cmd.exe"; args = @("/k", "for /l %i in (1,1,300) do @start /b ping -n 612 $addr > nul") },
    @{ name = "powershell"; program = $ps51; args = @("-NoLogo", "-NoProfile", "-NoExit", "-Command", "1..300 | ForEach-Object { Start-Process ping.exe -ArgumentList '-n 612 $addr' -NoNewWindow; Start-Sleep -Milliseconds 20 }") },
    @{ name = "gitbash"; program = $bash; args = @("-c", "for i in `$(seq 300); do sleep 612.0$PID & done; wait") }
)
$r = Open-Round "storm" $storm
if (-not $r.Daemon -or $r.Sessions.Count -lt 3) { Bad "three tabs (second round)" "daemon $($r.Daemon), $($r.Sessions.Count) sessions (see $w\gui-storm.log)"; Close-Round $r @() }
else {
    [void](Wait-Until { $script:jobsNow = @(Marked "612" (Processes)); $script:jobsNow.Count -ge 60 } 30000)
    $jobs = $script:jobsNow
    if ($jobs.Count -ge 60) { Ok "the tabs are starting programs ($($jobs.Count) run)" } else { Bad "storm" "only $($jobs.Count) programs started" }
    $tree = @(Below $r.Daemon (Processes))
    $r.Held.Kill()
    Start-Sleep 2
    [void](Wait-Until { @(Marked "612" (Processes)).Count -eq 0 -and @(Running $tree | Where-Object { $_.Name -notin "PING.EXE", "sleep.exe" }).Count -eq 0 } 20000)
    $leftJobs = @(Marked "612" (Processes))
    $leftTree = @(Running $tree | Where-Object { $_.Name -notin "PING.EXE", "sleep.exe" })
    if ($leftJobs.Count -eq 0 -and $leftTree.Count -eq 0) { Ok "the daemon ended while its tabs started programs: nothing is left" }
    else { Bad "left behind (programs that were starting)" "$($leftJobs.Count) programs ($(Names $leftJobs)), $($leftTree.Count) others of the daemon's tree ($(Names $leftTree))" }
    Close-Round $r (@($leftJobs) + @($leftTree))
}
Start-Sleep 1
Write-Host "TOTAL daemon-kill-shells: $(Get-HaettyPassed) passed, $(Get-HaettyFailed) failed"
Complete-HaettyRun (Get-HaettyFailed)
exit (Get-HaettyFailed)
