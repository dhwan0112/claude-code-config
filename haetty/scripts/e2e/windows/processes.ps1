param([Parameter(Mandatory = $true)][string]$Exe)
$env:HAETTY_E2E_QUIET = "1"
. (Join-Path $PSScriptRoot "lib.ps1")
. (Join-Path $PSScriptRoot "kit.ps1")
$W = New-HaettyRun "procsrun"
if (-not $W) { throw "processes.ps1: no run folder (lib.ps1 failed)" }
foreach ($d in "$W\appdata", "$W\localappdata") { New-Item -ItemType Directory -Force $d | Out-Null }
$env:APPDATA = "$W\appdata"; $env:LOCALAPPDATA = "$W\localappdata"
$env:HAETTY_DUMP_FRAME = "$W\f.ppm"
[IO.File]::WriteAllText("$W\cfg\config", "sidebar = auto`n")

function Ps-Rows {
    $r = Run-Cli @("ps", "--json")
    if ($r.rc -ne 0 -or -not $r.out) { return @() }
    @((($r.out | ConvertFrom-Json).sessions) | ForEach-Object { $_.processes })
}
function Child-Pid { $c = @(Ps-Rows | Where-Object { $_.name -match '^ping(\.exe)?$' }); if ($c.Count) { [int]$c[0].pid } else { 0 } }
function Alive([int]$ProcId) { $ProcId -and [bool](Get-Process -Id $ProcId -ErrorAction SilentlyContinue) }
function Lines { Log-Count "app_procs: processes:" }
function Wait-Log([string]$Pattern, [int]$N = 1, [int]$TimeoutMs = 20000) { Wait-Until { (Log-Count $Pattern) -ge $N } $TimeoutMs }
function Listed { @(Select-String -Path "$W\gui.log" -Pattern 'processes: (\d+) listed' -ErrorAction SilentlyContinue | ForEach-Object { [int]$_.Matches[0].Groups[1].Value }) }
function Ended { @(Select-String -Path "$W\gui.log" -Pattern 'processes: end (\d+)' -ErrorAction SilentlyContinue | ForEach-Object { [int]$_.Matches[0].Groups[1].Value }) }

try {
Open-Gui 120 30 "cmd.exe" @("/d", "/k", "start /b ping -n 4711 127.0.0.1 > nul") $W
$ch = 0; [void](Wait-Until { $script:ch = Child-Pid; $script:ch -ne 0 } 15000)
if ($ch -and (Alive $ch)) { Ok "the child ping is running (pid $ch, found by haetty ps --json in the session's job)" } else { Bad "child" "no ping row: $((Ps-Rows | ForEach-Object { "$($_.name)/$($_.pid)" }) -join ' ')" }
Start-Sleep 3
if ((Lines) -eq 0) { Ok "closed: the window logged no processes line in 3 s" } else { Bad "closed" ((Select-String -Path "$W\gui.log" -Pattern "app_procs: processes:" | ForEach-Object { $_.Line }) -join " | ") }

Palette "Processes"
if ((Wait-Log "processes: opened") -and (Wait-Until { @(Listed | Where-Object { $_ -ge 2 }).Count -ge 1 } 15000)) { Ok "the palette opens it and the first read lists the top program and the child ($((Listed)[0]) listed)" } else { Bad "open" ((Select-String -Path "$W\gui.log" -Pattern "app_procs: processes:" | ForEach-Object { $_.Line }) -join " | ") }
Snap "tm-e2e-1-list"
$before = @(Listed)[-1]
Keys "{ENTER}" 1200
if (Alive $ch) { Ok "Enter does not end anything" } else { Bad "enter" "the child ended" }
Keys "x"
if (Wait-Log "processes: end ") { $e = @(Ended)[-1]; if ($e -eq $ch) { Ok "x: the selected child was ended (TerminateProcess, pid $e)" } else { Bad "x" "ended pid $e, the child is $ch" } } else { Bad "x" ((Select-String -Path "$W\gui.log" -Pattern "app_procs: processes:" | ForEach-Object { $_.Line }) -join " | ") }
Snap "tm-e2e-2-term"
if (Wait-Until { -not (Alive $ch) } 4000) { Ok "the child ended" } else { Bad "child" "still running after x" }
if (Wait-Until { @(Listed)[-1] -lt $before } 10000) { Ok "the next read lists one process fewer ($before, then $(@(Listed)[-1]))" } else { Bad "shrink" "$((Listed) -join ',')" }
$e0 = @(Ended).Count
Keys "{UP}"; Keys "x" 500
if (@(Ended).Count -eq $e0) { Ok "x on the top program asks nothing" } else { Bad "top" "an end was logged: $((Ended) -join ',')" }
Snap "tm-e2e-3-top"
Keys "{ESC}"
if (Wait-Log "processes: closed after") { Ok "Esc closes: $((Select-String -Path "$W\gui.log" -Pattern 'processes: closed after.*' | Select-Object -Last 1).Matches[0].Value)" } else { Bad "close" "no closed line" }
$n = Lines; Start-Sleep 4
if ((Lines) -eq $n) { Ok "closed again: no further processes line in 4 s" } else { Bad "after close" "$n then $(Lines)" }
Snap "tm-e2e-4-closed"
Keys "^+k"
if (Wait-Log "processes: opened" 2) { Ok "Ctrl+Shift+K opens it again" } else { Bad "chord" "not opened" }
Snap "tm-e2e-5-sidebar"
Keys "{ESC}"
$hit = Log-Has @("4711", "127.0.0.1")
if (-not $hit) { Ok "no command line in any log" } else { Bad "command lines" "a log holds '$hit'" }
} catch { Script-Error $_ } finally { Stop-All }
Total "processes (Windows)"
exit (Get-HaettyFailed)
