param([string]$Exe)
$ErrorActionPreference = "Continue"
. (Join-Path $PSScriptRoot "..\..\test-guard.ps1")
foreach ($h in (Join-Path $PSScriptRoot "..\..\..\tools\heavy.ps1"), (Join-Path $PSScriptRoot "heavy.ps1")) { if (Test-Path $h) { . $h; break } }
if (-not (Get-Command Enter-HaettyHeavy -ErrorAction SilentlyContinue)) { Write-Host "daemon-crash.ps1: tools\heavy.ps1 not found"; exit 2 }
Enter-HaettyHeavy "daemon-crash.ps1 $args"
$run = Initialize-HaettyGuard -Name HAETTY_TEST_TMP
Set-HaettyClaudeGuard
. (Join-Path $PSScriptRoot "quiet.ps1")
. (Join-Path $PSScriptRoot "own.ps1")
. (Join-Path $PSScriptRoot "count.ps1")
function Finish {
    Write-Host "TOTAL daemon-crash.ps1: $(Get-HaettyPassed) passed, $(Get-HaettyFailed) failed"
    Complete-HaettyRun (Get-HaettyFailed)
    exit (Get-HaettyFailed)
}
$Exe = (Resolve-Path -LiteralPath $Exe).ProviderPath
$w = Join-Path $run "crash"; Assert-HaettyPath $w
foreach ($d in "$w", "$w\state\tabs", "$w\cfg") { New-Item -ItemType Directory -Force $d | Out-Null }
$env:HAETTY_INSTANCE = "dev"; $env:HAETTY_SOCKET = "\\.\pipe\haetty-crash-$PID"
$env:HAETTY_STATE_DIR = "$w\state"; $env:HAETTY_CONFIG_DIR = "$w\cfg"; $env:HAETTY_LOG = "info"; $env:HAETTY_LOG_FILE = "$w\gui.log"
$ps = (Get-Command powershell.exe).Source
$line = "tab2`t$($w -replace '\\', '\\')`t$($ps -replace '\\', '\\')`t" + ((@("-NoLogo", "-NoProfile", "-Command", "Start-Sleep 600") | ForEach-Object { $_ }) -join [char]0x1f) + "`t`t0`t0"
[IO.File]::WriteAllText("$w\state\tabs\last.tsv", "$line`n")
$gui = Start-Quiet @($Exe, "--cols", "90", "--rows", "20", "--start-folder", "launch", $ps, "-NoLogo", "-NoProfile", "-Command", "Start-Sleep 600") $w
[void]$gui.Handle
Start-Sleep 6
$st = cmd /c "`"$Exe`" status --json" | Out-String | ConvertFrom-Json
$dp = $st.daemon_pid; $pids = @($st.sessions | ForEach-Object { $_.pid })
$daemon = Hold-Process $dp -Path $Exe
if (-not $daemon) { Bad "daemon" "pid '$dp' from status is not a process of $Exe that this run started; only this window and what it started are ended"; Stop-HeldTree $gui; Finish }
$kids = @(Hold-Children $daemon @(Get-CimInstance Win32_Process)); $all = @($kids | ForEach-Object { $_.Id })
$watch = @($kids) + @($pids | Where-Object { $all -notcontains $_ } | ForEach-Object { Hold-Process $_ $daemon.StartTime })
$unheld = @($pids | Where-Object { @($watch | ForEach-Object { $_.Id }) -notcontains $_ })
Write-Host "gui $($gui.Id) daemon $dp sessions $($pids -join ',') daemon children $($all -join ',')"
$before = Get-Content "$w\state\tabs\last.tsv" -Raw
$daemon.Kill()
Start-Sleep 5
$left = @($watch | Where-Object { -not $_.HasExited })
if ($pids.Count -eq 0 -or $unheld.Count) { Bad "orphans" "not measured, $($pids.Count) sessions, no running program for pid $($unheld -join ',')" }
elseif ($left.Count -eq 0) { Ok "no orphans ($((@($pids + $all) | Sort-Object -Unique) -join ','))" }
else { Bad "orphans" "$(($left | ForEach-Object { $_.ProcessName + ':' + $_.Id }) -join ', ')" }
if (-not $gui.HasExited) { Ok "the window stays" } else { Bad "window" "the window closed with the daemon" }
if ((Get-Content "$w\state\tabs\last.tsv" -Raw) -eq $before) { Ok "tab set last unchanged" } else { Bad "tab set last" "changed" }
if (Select-String -Path "$w\gui.log" -Pattern "the daemon \(pid $dp\) is gone" -Quiet) { Ok "the window logged the daemon's end" } else { Bad "log" "no line says that the daemon (pid $dp) is gone" }
Stop-Held $gui
Stop-Held $left
Finish
