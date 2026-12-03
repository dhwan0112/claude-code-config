<#
  Windows: what a daemon that is killed leaves of its shell tabs (the counterpart of scripts/e2e/daemon-kill-shells.sh;
  the defect of 2026-12-02, "a killed daemon leaves a Git Bash tab's bash"). One haetty window with a cmd tab, a
  Windows PowerShell tab and a Git Bash tab, opened from a saved tab set: no key and no pointer input is sent, so the
  window needs no focus. Two rounds, each with a daemon of its own:

    1. every tab starts a background program and `claude`, which the tab's PATH resolves to the claude proxy; the fake
       real claude (a console program in the run directory) notes HAETTY_PROXIED, starts a child of its own and waits.
       The daemon is ended by its PID; the shells, the background programs, the proxies, the fake claudes, their
       children and the console hosts must all be gone within 10 s, and the window stays.
    2. every tab starts one background program after the other (300 each) and the daemon is ended in the middle of
       it: none of those programs and no console host may run 8 s later. A build without the job of
       haetty-pty's Windows backend fails here: the closing console misses a program that is just starting.

    $env:HAETTY_TEST_TMP = "$env:PUBLIC\haetty-test"
    pwsh -NoProfile -File scripts\e2e\windows\daemon-kill-shells.ps1 -Exe <release haetty.exe, haetty-headless.exe beside it>

  The installed claude is never started: the tabs' PATH is the run directory's fake, Windows' own folders and Git's.
  Isolation: test-guard.ps1 run directory, dev instance, a pipe of its own; every process is stopped by its PID.
  Exit code: the number of failed checks (2: refused before running).
#>
param([Parameter(Mandatory = $true)][string]$Exe)
$ErrorActionPreference = "Continue"
. (Join-Path $PSScriptRoot "..\..\test-guard.ps1")
foreach ($h in (Join-Path $PSScriptRoot "..\..\..\tools\heavy.ps1"), (Join-Path $PSScriptRoot "heavy.ps1")) { if (Test-Path $h) { . $h; break } }
if (-not (Get-Command Enter-HaettyHeavy -ErrorAction SilentlyContinue)) { Write-Host "daemon-kill-shells.ps1: tools\heavy.ps1 not found"; exit 2 }
Enter-HaettyHeavy "daemon-kill-shells.ps1"
$run = Initialize-HaettyGuard -Name HAETTY_TEST_TMP
Set-HaettyClaudeGuard
$Exe = (Resolve-Path -LiteralPath $Exe).ProviderPath
if (-not (Test-Path -LiteralPath (Join-Path (Split-Path $Exe) "haetty-headless.exe"))) { Write-Host "daemon-kill-shells.ps1: no haetty-headless.exe beside $Exe (no claude proxy without it)"; exit 2 }
$git = Join-Path $env:ProgramFiles "Git"
$bash = Join-Path $git "bin\bash.exe"
if (-not (Test-Path -LiteralPath $bash)) { Write-Host "daemon-kill-shells.ps1: Git for Windows' bash is needed ($bash)"; exit 2 }
$w = Join-Path $run "killshells"; Assert-HaettyPath $w
$homeDir = Join-Path $w "home"
foreach ($d in $w, "$homeDir\.local\bin", "$homeDir\AppData\Roaming", "$homeDir\AppData\Local") { New-Item -ItemType Directory -Force $d | Out-Null }
$script:P = 0; $script:F = 0
function Ok([string]$what) { $script:P++; Write-Host "PASS $what" }
function Bad([string]$what, [string]$why) { $script:F++; Write-Host "FAIL $what :: $why" }

$src = @'
using System; using System.IO; using System.Diagnostics; using System.Threading;
public static class FakeClaude {
  public static int Main(string[] a) {
    string dir = Environment.GetEnvironmentVariable("KILLSHELLS_DIR");
    ProcessStartInfo i = new ProcessStartInfo("ping.exe", "-n 613 127.0.0.3"); i.UseShellExecute = false; i.RedirectStandardOutput = true;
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
$env:HAETTY_LOG = "info"; $env:KILLSHELLS_DIR = $w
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
function Marked([string]$number, $all) { $all | Where-Object { ($_.Name -in "PING.EXE", "sleep.exe") -and "$($_.CommandLine)" -match "(-n $number |sleep(\.exe.)? $number$)" } }
function Running($procs) { $now = @{}; foreach ($p in Processes) { $now["$($p.ProcessId) $($p.CreationDate.Ticks)"] = $true }; @($procs) | Where-Object { $_ -and $now.ContainsKey("$($_.ProcessId) $($_.CreationDate.Ticks)") } }
function Names($procs) { (@($procs) | ForEach-Object { "$($_.Name):$($_.ProcessId)" }) -join " " }
function Status { try { cmd /c "`"$Exe`" status --json" | Out-String | ConvertFrom-Json } catch { $null } }

function Open-Round([string]$tag, [object[]]$tabs) {
    $state = "$w\state-$tag"
    New-Item -ItemType Directory -Force "$state\tabs", "$w\cfg-$tag" | Out-Null
    $env:HAETTY_STATE_DIR = $state; $env:HAETTY_CONFIG_DIR = "$w\cfg-$tag"; $env:HAETTY_LOG_FILE = "$w\gui-$tag.log"
    $rest = @($tabs | Select-Object -Skip 1 | ForEach-Object { Tab-Line $_.name $_.program $_.args })
    [IO.File]::WriteAllText("$state\tabs\last.tsv", (($rest -join "`n") + "`n"))
    $first = $tabs[0]
    $gui = Start-Process -FilePath $Exe -ArgumentList (@("--cols", "100", "--rows", "24", $first.program) + $first.args) -WorkingDirectory $w -PassThru
    $st = $null
    for ($i = 0; $i -lt 80; $i++) {
        Start-Sleep -Milliseconds 250
        $st = Status
        if ($st -and $st.daemon_pid -and @($st.sessions).Count -ge $tabs.Count) { break }
    }
    [pscustomobject]@{ Gui = $gui; Daemon = $(if ($st) { [int]$st.daemon_pid } else { 0 }); Sessions = @($(if ($st) { $st.sessions } else { @() })) }
}
function Close-Round($round, $left) {
    if ($round.Gui -and -not $round.Gui.HasExited) { Stop-Process -Id $round.Gui.Id -Force -ErrorAction SilentlyContinue }
    foreach ($p in @(Running $left)) { Stop-Process -Id $p.ProcessId -Force -ErrorAction SilentlyContinue }
    if ($round.Daemon -and (Get-Process -Id $round.Daemon -ErrorAction SilentlyContinue)) { Stop-Process -Id $round.Daemon -Force -ErrorAction SilentlyContinue }
}

$quiet = @(
    @{ name = "cmd"; program = "cmd.exe"; args = @("/k", "start /b ping -n 611 127.0.0.1 > nul & claude") },
    @{ name = "powershell"; program = $ps51; args = @("-NoLogo", "-NoProfile", "-NoExit", "-Command", "Start-Process ping.exe -ArgumentList '-n 611 127.0.0.2' -NoNewWindow -RedirectStandardOutput bg-ps.txt; claude") },
    @{ name = "gitbash"; program = $bash; args = @("-c", "sleep 611 & claude") }
)
$r = Open-Round "quiet" $quiet
if (-not $r.Daemon -or $r.Sessions.Count -lt 3) { Bad "three tabs" "daemon $($r.Daemon), $($r.Sessions.Count) sessions (see $w\gui-quiet.log)" }
else {
    $starts = @()
    for ($i = 0; $i -lt 160; $i++) {
        $starts = @(Get-ChildItem "$w\claude-start-*.txt" -ErrorAction SilentlyContinue | ForEach-Object { Get-Content -LiteralPath $_.FullName -ErrorAction SilentlyContinue } | Where-Object { $_ })
        if ($starts.Count -ge 3) { break }
        Start-Sleep -Milliseconds 250
    }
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
    Stop-Process -Id $r.Daemon -Force
    $left = $watch
    for ($i = 0; $i -lt 50; $i++) { $left = @(Running $watch); if ($left.Count -eq 0) { break }; Start-Sleep -Milliseconds 200 }
    if ($left.Count -eq 0) { Ok ("the daemon ended by its PID: nothing of the three tabs is left (after {0:N1} s, {1} processes)" -f ((Get-Date) - $t0).TotalSeconds, $watch.Count) }
    else { Bad "left behind" "$($left.Count) of $($watch.Count): $(Names $left)" }
    if (-not $r.Gui.HasExited) { Ok "the window stays" } else { Bad "window" "the window closed with the daemon" }
    Close-Round $r $left
}
Start-Sleep 2

$storm = @(
    @{ name = "cmd"; program = "cmd.exe"; args = @("/k", "for /l %i in (1,1,300) do @start /b ping -n 612 127.0.0.1 > nul") },
    @{ name = "powershell"; program = $ps51; args = @("-NoLogo", "-NoProfile", "-NoExit", "-Command", "1..300 | ForEach-Object { Start-Process ping.exe -ArgumentList '-n 612 127.0.0.2' -NoNewWindow; Start-Sleep -Milliseconds 20 }") },
    @{ name = "gitbash"; program = $bash; args = @("-c", 'for i in $(seq 300); do sleep 612 & done; wait') }
)
$r = Open-Round "storm" $storm
if (-not $r.Daemon -or $r.Sessions.Count -lt 3) { Bad "three tabs (second round)" "daemon $($r.Daemon), $($r.Sessions.Count) sessions (see $w\gui-storm.log)" }
else {
    $jobs = @()
    for ($i = 0; $i -lt 120; $i++) { $jobs = @(Marked "612" (Processes)); if ($jobs.Count -ge 60) { break }; Start-Sleep -Milliseconds 250 }
    if ($jobs.Count -ge 60) { Ok "the tabs are starting programs ($($jobs.Count) run)" } else { Bad "storm" "only $($jobs.Count) programs started" }
    $tree = @(Below $r.Daemon (Processes))
    Stop-Process -Id $r.Daemon -Force
    Start-Sleep 8
    $leftJobs = @(Marked "612" (Processes))
    $leftTree = @(Running $tree | Where-Object { $_.Name -notin "PING.EXE", "sleep.exe" })
    if ($leftJobs.Count -eq 0 -and $leftTree.Count -eq 0) { Ok "the daemon ended while its tabs started programs: nothing is left 8 s later" }
    else { Bad "left behind (programs that were starting)" "$($leftJobs.Count) programs ($(Names $leftJobs)), $($leftTree.Count) others of the daemon's tree ($(Names $leftTree))" }
    Close-Round $r (@($leftJobs) + @($leftTree))
}
Start-Sleep 1
Write-Host "TOTAL daemon-kill-shells: $script:P passed, $script:F failed"
Complete-HaettyRun $script:F
exit $script:F
