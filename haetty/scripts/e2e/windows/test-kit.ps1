param([string]$Refuse = "")
. (Join-Path $PSScriptRoot "count.ps1")
. (Join-Path $PSScriptRoot "kit.ps1")
if ($Refuse) {
    Add-Type -TypeDefinition @'
using System;
public static class HW {
  public static int Sent;
  public static IntPtr GetForegroundWindow() { return IntPtr.Zero; }
  public static uint GetWindowThreadProcessId(IntPtr h, out uint p) { p = 0; return 0; }
  public struct PT { public int x; public int y; }
  public static bool ClientToScreen(IntPtr h, ref PT p) { return true; }
  public static bool SetCursorPos(int x, int y) { Sent++; return true; }
  public static bool ShowWindow(IntPtr h, int c) { Sent++; return true; }
  public static bool SetForegroundWindow(IntPtr h) { Sent++; return true; }
  public static void mouse_event(uint f, uint x, uint y, uint d, UIntPtr e) { Sent++; }
  public static void keybd_event(byte v, byte s, uint f, UIntPtr e) { Sent++; }
}
'@
    foreach ($from in @("Refuse-Quiet", "lib.ps1"), @("Front", "lib.ps1"), @("Front-Other", "themes.ps1")) {
        $name = $from[0]
        $tree = [Management.Automation.Language.Parser]::ParseFile((Join-Path $PSScriptRoot $from[1]), [ref]$null, [ref]$null)
        $def = $tree.Find({ param($n) $n -is [Management.Automation.Language.FunctionDefinitionAst] -and $n.Name -eq $name }, $true)
        . ([scriptblock]::Create($def.Extent.Text))
    }
    function Ours { $false }
    function Mark-Sent { }
    function Someone-Active { $false }
    function Focus-Diag { }
    function Stop-Gui { }
    function Total { Write-Host "STOPPED sent $([HW]::Sent)" }
    $script:Quiet = $true
    $script:Gui = [pscustomobject]@{ MainWindowHandle = [IntPtr]::Zero }
    switch ($Refuse) {
        "a click" { Click-Cell 1 1 }
        "a click with Shift" { Clicks-Cell 1 1 2 "shift" }
        "a drag" { Drag-Cells 1 1 5 1 }
        "a pointer move" { Pointer-To 1 1 }
        "bringing the window to the front" { [void](Front) }
        "bringing the other window to the front" { [void](Front-Other) }
    }
    Write-Host "NOT STOPPED sent $([HW]::Sent)"
    exit 0
}
function Check([bool]$c, [string]$m) { if ($c) { Ok $m } else { Bad $m "" } }
$ps = Join-Path $env:SystemRoot "System32\WindowsPowerShell\v1.0\powershell.exe"
function New-Child { $new = Start-Process -FilePath $ps -ArgumentList "-NoProfile", "-NonInteractive", "-Command", "Start-Sleep 60" -WindowStyle Hidden -PassThru; [void]$new.Handle; $new }
foreach ($name in "Own-Process", "Test-Pipe", "Stop-Gui") {
    $tree = [Management.Automation.Language.Parser]::ParseFile((Join-Path $PSScriptRoot "lib.ps1"), [ref]$null, [ref]$null)
    $def = $tree.Find({ param($n) $n -is [Management.Automation.Language.FunctionDefinitionAst] -and $n.Name -eq $name }, $true)
    . ([scriptblock]::Create($def.Extent.Text))
}
$W = Join-Path ([IO.Path]::GetTempPath()) "haetty-no-such-folder-$PID"
$mine = New-Child; $given = New-Child; $cim = New-Child
try {
    $extra = @($mine.Id)
    $script:Extra = @($mine.Id)
    Register-Stop $given.Id
    Register-Stop (Get-CimInstance Win32_Process -Filter "ProcessId=$($cim.Id)").ProcessId
    Check ([HaettyStops]::Count -eq 2) "a process id from Start-Process and one from CIM are taken"
    foreach ($case in @("$($mine.Id)", "text"), @("--decorations", "a word"), @($null, "nothing"), @(0, "zero"), @(-1, "a negative number"), @(1.5, "a fraction"), @($PID, "a process older than the run's children")) {
        Check ([HaettyStops]::Add($case[0]) -ne "" -and [HaettyStops]::Count -eq 2) "refused: $($case[1])"
    }
    $gone = New-Child; $gone.Kill(); if (-not $gone.WaitForExit(5000)) { throw "test-kit: the ended child is still running" }; $goneId = $gone.Id; $gone.Dispose()
    Check ([HaettyStops]::Add($goneId) -ne "" -and [HaettyStops]::Count -eq 2) "refused: a process that has ended"
    Stop-All
    Check ($given.WaitForExit(5000) -and $cim.WaitForExit(5000)) "Stop-All ends the two registered processes"
    Check (-not $mine.WaitForExit(1000)) "a caller's own `$extra does not reach Stop-All"
    Check ([HaettyStops]::Count -eq 0) "the list is empty afterwards"
} finally {
    foreach ($child in $mine, $given, $cim) { if (-not $child.HasExited) { $child.Kill() } }
}
$daemon = New-Child
$kept = $env:HAETTY_INSTANCE, $env:HAETTY_SOCKET
function Status { [pscustomobject]@{ daemon_pid = $daemon.Id } }
try {
    $older = (Get-CimInstance Win32_Process -Filter "ProcessId=$PID").ParentProcessId
    Check ($null -eq (Own-Process $older) -and $null -eq (Own-Process $PID) -and $null -eq (Own-Process $null)) "a process older than the script is not its own"
    $script:Gui = $null
    foreach ($pipe in @("", ""), @("dev", ""), @("", "\\.\pipe\haetty-e2e-kit-$PID"), @("stable", "\\.\pipe\haetty-e2e-kit-$PID"), @("dev", "\\.\pipe\haetty-stable-1")) {
        $env:HAETTY_INSTANCE = $pipe[0]; $env:HAETTY_SOCKET = $pipe[1]
        Stop-Gui
        Check (-not $daemon.HasExited) "Stop-Gui leaves the daemon alone with instance '$($pipe[0])' and pipe '$($pipe[1] -replace '\d+$', 'N')'"
    }
    $env:HAETTY_INSTANCE = "dev"; $env:HAETTY_SOCKET = "\\.\pipe\haetty-e2e-kit-$PID"
    Stop-Gui
    Check ($daemon.WaitForExit(5000)) "Stop-Gui ends the daemon of the run's own pipe"
} finally {
    $env:HAETTY_INSTANCE = $kept[0]; $env:HAETTY_SOCKET = $kept[1]
    if (-not $daemon.HasExited) { $daemon.Kill() }
}
foreach ($what in "a click", "a click with Shift", "a drag", "a pointer move", "bringing the window to the front", "bringing the other window to the front") {
    $said = @(& (Get-Process -Id $PID).Path -NoProfile -File $PSCommandPath -Refuse $what 6>&1 | ForEach-Object { "$_" }); $rc = $LASTEXITCODE
    if ($rc -eq 2 -and $said -contains "STOPPED sent 0") { Ok "quiet mode refuses $what before any input" } else { Bad "quiet: $what" "exit ${rc}: $($said -join ' / ')" }
}
Write-Host "TOTAL kit.ps1: $(Get-HaettyPassed) passed, $(Get-HaettyFailed) failed"
exit (Get-HaettyFailed)
