param([Parameter(Mandatory = $true)][string]$Exe)
. (Join-Path $PSScriptRoot "lib.ps1")
$W = New-HaettyRun "focus"
if (-not $W) { throw "focus-probe.ps1: no run folder (lib.ps1 failed)" }
Start-Gui "cmd.exe" @("/k") $W
$own = Ours
Write-Host "the new window had the foreground by itself: $own"
if (Front) { Ok "the haetty window is in the foreground (by itself: $own)" }
else { Bad "focus" "the haetty window did not get the foreground (the DIAG lines above say what was in front)" }
Focus-Diag "end"
Stop-Gui
Total "focus-probe"
exit (Get-HaettyFailed)
