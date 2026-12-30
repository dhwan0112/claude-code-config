param([Parameter(Mandatory = $true)][string]$Exe)
$env:HAETTY_E2E_QUIET = "1"
. (Join-Path $PSScriptRoot "lib.ps1")
. (Join-Path $PSScriptRoot "kit.ps1")
$Exe = (Resolve-Path -LiteralPath $Exe).ProviderPath
$W = New-HaettyRun "panelprog"
if (-not $W) { throw "panel-prog.ps1: no run folder (lib.ps1 failed)" }
$env:HAETTY_DUMP_FRAME = "$W\f.ppm"
$Work = "$W\work"; $PD = "$W\prog"
foreach ($d in $Work, $PD) { New-Item -ItemType Directory -Force $d | Out-Null }
$PIC = "$W\bin\moving-picture.exe"
$Leaks = [ordered]@{ CLAUDECODE = "1"; CLAUDE_CODE_SESSION_ID = "leak"; CLAUDE_CODE_CHILD_SESSION = "1"; CLAUDE_PID = "1"; HAETTY_SESSION = "leak"; HAETTY_SESSION_ID = "leak"; HAETTY_PROXIED = "1"; HAETTY_PROXY_DIR = "$W\leak"; PANEL_PROG_SEEN = "1" }
$Marker = '^(HAETTY_SESSION|HAETTY_SESSION_ID|HAETTY_PROXIED|HAETTY_PROXY_DIR|CLAUDECODE|CLAUDE_CODE_[A-Z_]*|CLAUDE_PID)$'

function New-Picture {
    $src = @'
using System; using System.IO; using System.Text; using System.Threading; using System.Diagnostics; using System.Runtime.InteropServices;
public static class MovingPicture {
  delegate bool Handler(uint kind);
  [DllImport("kernel32.dll")] static extern bool SetConsoleCtrlHandler(Handler h, bool add);
  [DllImport("kernel32.dll")] static extern IntPtr GetStdHandle(int n);
  [DllImport("kernel32.dll")] static extern bool GetConsoleMode(IntPtr h, out uint m);
  [DllImport("kernel32.dll")] static extern bool SetConsoleMode(IntPtr h, uint m);
  static Handler keep;
  static string me;
  static bool Hold(uint kind) { File.WriteAllText(me + ".close", kind.ToString()); Thread.Sleep(Timeout.Infinite); return true; }
  public static int Main(string[] a) {
    me = Path.Combine(@"__DIR__", Process.GetCurrentProcess().Id.ToString());
    bool slow = a.Length > 0 && a[0] == "slow";
    if (slow) { keep = new Handler(Hold); SetConsoleCtrlHandler(keep, true); }
    StringBuilder b = new StringBuilder("cwd=" + Environment.CurrentDirectory + "\n");
    foreach (System.Collections.DictionaryEntry e in Environment.GetEnvironmentVariables()) {
      string k = (string)e.Key;
      b.Append("env " + k + (k == "TERM_PROGRAM" ? "=" + e.Value : "") + "\n");
    }
    File.WriteAllText(me + ".tmp", b.ToString()); File.Move(me + ".tmp", me + ".txt");
    IntPtr o = GetStdHandle(-11); uint m; if (GetConsoleMode(o, out m)) SetConsoleMode(o, m | 0x0004);
    if (slow) { Console.Write("holding"); Console.Out.Flush(); Thread.Sleep(1000000); return 0; }
    int fps = int.Parse(a[0]), cols = int.Parse(a[1]), rows = int.Parse(a[2]);
    Stream s = Console.OpenStandardOutput();
    for (int step = 0; ; step++) {
      StringBuilder t = new StringBuilder(step == 0 ? "\x1b[?25l\x1b[2J\x1b[H" : "\x1b[H");
      for (int y = 0; y < rows; y++) { if (y > 0) t.Append("\r\n"); for (int x = 0; x < cols; x++) t.Append((char)('a' + (x + y + step) % 26)); }
      byte[] by = Encoding.ASCII.GetBytes(t.ToString());
      try { s.Write(by, 0, by.Length); s.Flush(); } catch (IOException) { return 0; }
      Thread.Sleep(1000 / fps);
    }
  }
}
'@
    [IO.File]::WriteAllText("$W\picture.cs", $src.Replace("__DIR__", $PD))
    $ps5 = Join-Path $env:SystemRoot "System32\WindowsPowerShell\v1.0\powershell.exe"
    & $ps5 -NoProfile -NonInteractive -Command "Add-Type -TypeDefinition ([IO.File]::ReadAllText('$W\picture.cs')) -OutputAssembly '$PIC' -OutputType ConsoleApplication" | Out-Null
    if (-not (Test-Path -LiteralPath $PIC)) { throw "panel-prog.ps1: the program was not built" }
}
function Starts([string]$View = "video") { Log-Count "panel program started, view $View," }
function Last-Program([string]$View = "video") {
    $m = @(Select-String -LiteralPath "$W\gui.log" -Pattern "panel program started, view $View, pid (\d+)" -ErrorAction SilentlyContinue)
    if ($m.Count) { Own-Process ([int]$m[-1].Matches[0].Groups[1].Value) }
}
function Drawn-Frames { Log-Count "panel event handled in" }
function Alive($P) { $null -ne $P -and -not $P.HasExited }
function Gone($P, [int]$Seconds) { $null -ne $P -and $P.WaitForExit($Seconds * 1000) }
function Id-Of($P) { if ($P) { $P.Id } else { "none" } }
function Ui-State { $f = "$W\state\ui"; if (Test-Path -LiteralPath $f) { [IO.File]::ReadAllText($f) } else { "" } }
function Write-Config([string]$Words, [switch]$Slow) {
    $t = "restore-tabs = false`nsidebar-panel = on`npanel-view.video.kind = program`npanel-view.video.command = $PIC $Words`npanel-view.video.fps = 30`n"
    if ($Slow) { $t += "panel-view.slow.kind = program`npanel-view.slow.command = $PIC slow`n" }
    [IO.File]::WriteAllText("$W\cfg\config", $t)
}
function Open-Prog([string]$Level = "debug") {
    $env:HAETTY_LOG = $Level
    foreach ($k in $Leaks.Keys) { Set-Item "env:$k" $Leaks[$k] }
    try { Open-Gui 130 36 "cmd.exe" @("/d", "/k") $Work } finally { foreach ($k in $Leaks.Keys) { Remove-Item "env:$k" -ErrorAction SilentlyContinue } }
    if (-not (Wait-Until { (Log-Count "app_query: git:") -ge 1 } 30000)) { throw "the window did not finish its start in 30 s" }
}
function Confirm-Run { Keys "^+e"; Keys ("{DOWN}" * 30) 500; Keys "{ENTER}"; Keys "{ESC}" }
function Start-Minimised([int]$Ms) {
    $ps = [powershell]::Create()
    [void]$ps.AddScript('param($Desk, $Id, $Ms, $Limit) [QuietKeys]::Pointer($Desk, $Id, [uint32[]]@(0x0112, 0x0112), [int[]]@(0xF020, 0xF120), [int[]]@(0, 0), [int[]]@(0, 0), [int[]]@(0, $Ms), $Limit)')
    foreach ($x in (Quiet-Desktop), $script:Gui.Id, $Ms, $script:QuietLimitMs) { [void]$ps.AddArgument($x) }
    [pscustomobject]@{ Shell = $ps; Call = $ps.BeginInvoke() }
}
function Wait-Restored($M) {
    if ($M.Call.AsyncWaitHandle.WaitOne(30000)) { $M.Shell.EndInvoke($M.Call) -join ' ' } else { "no answer in 30 s" }
}
function Win-Width { (Quiet-Size $script:Gui.Id)[0] }
function Close-Tab { Keys "^+w"; if (Alive $script:Gui) { Keys "^+w" } }
function Close-Last([string]$Good) {
    Keys "^+w"
    if (-not $script:Gui.WaitForExit(1500)) {
        try { Quiet-Keys $script:Gui.Id "^+w" 0 } catch { if (-not $script:Gui.WaitForExit(2000)) { throw } }
    }
    if ($script:Gui.WaitForExit(12000)) { Ok $Good } else { Bad $Good "the window is still there after 12 s" }
}
function End-Run([string]$Name) { Stop-Gui; Move-Item -Force -LiteralPath "$W\gui.log" "$W\gui-$Name.log" }
function Started([string]$View, [int]$N = 1) { Wait-Until { (Starts $View) -ge $N } 12000 }

try {
    New-Picture
    Write-Config "30 30 8"
    [IO.File]::WriteAllText("$W\state\ui", "sidebar-panel-view = video`n")
    Open-Prog "trace"
    Start-Sleep 3
    if ((Starts) -eq 0) { Ok "a program view with no confirmation runs nothing" } else { Bad "no start" "$(Starts) starts" }
    Snap "asking"
    Confirm-Run
    if (Started "video") { Ok "Enter on the panel line runs the program" } else { Bad "enter" "$(Starts) starts" }
    $p1 = Last-Program
    if (Alive $p1) { Ok "the program runs (pid $($p1.Id))" } else { Bad "alive" "pid $(Id-Of $p1)" }
    $said = "$PD\$(Id-Of $p1).txt"
    [void](Wait-Until { Test-Path -LiteralPath $said } 8000)
    $lines = @(Get-Content -LiteralPath $said -ErrorAction SilentlyContinue)
    $names = @($lines | Where-Object { $_ -match '^env ' } | ForEach-Object { ($_.Substring(4) -split '=')[0] })
    $leaked = @($names | Where-Object { $_ -match $Marker })
    if ($lines -contains "env TERM_PROGRAM=haetty" -and $names -contains "PANEL_PROG_SEEN" -and $leaked.Count -eq 0) { Ok "its environment is the window's without HAETTY_SESSION and the child markers ($($names.Count) names looked at)" } else { Bad "environ" "$($names.Count) names, the window's own mark there: $($names -contains 'PANEL_PROG_SEEN'), leaks '$($leaked -join ' ')'" }
    if ($lines -contains "cwd=$W\home") { Ok "its folder is the home folder" } else { Bad "cwd" "$($lines | Select-Object -First 1)" }
    $ui = Ui-State
    $hash = if ($ui -match '(?m)^sidebar-panel-confirmed = ([0-9a-f]{64})\r?$') { $Matches[1] } else { "" }
    if ($hash -and $ui -notmatch 'moving-picture') { Ok "the state file keeps a hash of the accepted text, not the text" } else { Bad "confirmed" ($ui -replace '\s+', ' ') }
    Snap "running"

    $a = Drawn-Frames; Start-Sleep 3; $open = (Drawn-Frames) - $a
    $m = Start-Minimised 7000
    $small = Wait-Until { (Win-Width) -eq 0 } 3000
    Start-Sleep 1
    $a = Drawn-Frames; Start-Sleep 3; $hidden = (Drawn-Frames) - $a
    $small = $small -and (Win-Width) -eq 0
    if ($small -and (Alive $p1)) { Ok "a minimised window keeps the program running" } else { Bad "keep running" "minimised: $small, pid $(Id-Of $p1)" }
    if ($small -and $open -ge 30 -and $hidden -eq 0) { Ok "minimised, the panel takes no frame from the program (panel events in 3 s: $open shown, $hidden minimised)" } else { Bad "hidden frames" "minimised: $small, $open shown, $hidden minimised" }
    $why = Wait-Restored $m
    $back = Wait-Until { (Win-Width) -gt 0 } 3000
    $a = Drawn-Frames; Start-Sleep 3; $again = (Drawn-Frames) - $a
    if (-not $why -and $back -and $again -ge 30) { Ok "restored, it takes them again ($again panel events in 3 s)" } else { Bad "restored" "$why; back: $back, $again events" }

    Keys "^+j"
    if (Gone $p1 8) { Ok "switching the view away ends the program" } else { Bad "view switch" "pid $(Id-Of $p1) still there" }
    if (Wait-Until { (Log-Count "panel program ended, view video, pid $(Id-Of $p1)\b") -eq 1 }) { Ok "logged: panel program ended, view and pid, no command line" } else { Bad "ended log" "$(Log-Count 'panel program ended') lines" }
    if ((Log-Count "moving-picture") -eq 0) { Ok "the log never names the command line" } else { Bad "log" "the command line is in the log" }
    Keys "^+j"; Keys "^+j"; Keys "^+j"
    [void](Started "video" 2); [void](Wait-Until { $q = Last-Program; (Alive $q) -and $q.Id -ne $p1.Id } 8000); $p2 = Last-Program
    if ((Starts) -eq 2 -and (Alive $p2) -and $p2.Id -ne $p1.Id) { Ok "back on the view, the confirmed command starts again by itself (pid $($p2.Id))" } else { Bad "restart" "$(Starts) starts" }
    Keys "^+h"
    if (Gone $p2 8) { Ok "folding the panel ends the program" } else { Bad "fold" "pid $(Id-Of $p2) still there" }
    Keys "^+h"
    [void](Started "video" 3); [void](Wait-Until { Alive (Last-Program) } 8000); $p3 = Last-Program
    if ((Starts) -eq 3 -and (Alive $p3)) { Ok "unfolding starts a new run (pid $($p3.Id))" } else { Bad "unfold" "$(Starts) starts" }
    Keys "^+s"
    if (Gone $p3 8) { Ok "hiding the sidebar ends the program" } else { Bad "sidebar hide" "pid $(Id-Of $p3) still there" }
    Keys "^+s"
    [void](Started "video" 4); [void](Wait-Until { Alive (Last-Program) } 8000); $p4 = Last-Program
    if ((Starts) -eq 4 -and (Alive $p4)) { Ok "showing the sidebar starts a new run (pid $($p4.Id))" } else { Bad "sidebar show" "$(Starts) starts" }
    Keys "^+t"
    [void](Wait-Until { @(Sessions).Count -eq 2 } 10000)
    $tabs = @(Sessions).Count
    if ($tabs -eq 2 -and (Alive $p4)) { Ok "a new tab does not touch the program" } else { Bad "new tab" "$tabs tabs, pid $(Id-Of $p4)" }
    Keys "%1"
    if ((Alive $p4) -and (Starts) -eq 4) { Ok "a tab switch does not touch the program" } else { Bad "tab switch" "$(Starts) starts" }
    Close-Tab
    [void](Wait-Until { @(Sessions | Where-Object { $_.state -eq "running" }).Count -eq 1 })
    $tabs = @(Sessions | Where-Object { $_.state -eq "running" }).Count
    if ($tabs -eq 1 -and (Alive $p4) -and (Starts) -eq 4) { Ok "closing a tab does not touch the program" } else { Bad "tab close" "$tabs tabs, pid $(Id-Of $p4), $(Starts) starts" }
    Close-Last "closing the last tab ends the window by itself"
    if (Gone $p4 8) { Ok "and the program with it" } else { Bad "window close" "pid $(Id-Of $p4) still there" }
    $n = 0; foreach ($m in @(Select-String -LiteralPath "$W\gui.log" -Pattern 'panel program: (\d+) snapshots taken')) { $n = [Math]::Max($n, [int]$m.Matches[0].Groups[1].Value) }
    if ($n -ge 30) { Ok "the debug log counts the snapshots taken ($n over the longest run)" } else { Bad "snapshots" "$n" }
    End-Run "1"

    [IO.File]::WriteAllText("$W\state\ui", "sidebar-panel-view = video`nsidebar-panel-confirmed = $hash`n")
    Open-Prog
    [void](Started "video"); $pa = Last-Program
    if ((Starts) -eq 1 -and (Alive $pa)) { Ok "a window that starts with the confirmed hash runs the program by itself" } else { Bad "confirmed start" "$(Starts) starts" }
    Close-Last "the window of the confirmed start ends by itself"
    if (-not (Gone $pa 8)) { Bad "close" "pid $(Id-Of $pa) still there" }
    End-Run "2"

    Write-Config "30 31 9"
    Open-Prog
    Start-Sleep 3
    if ((Starts) -eq 0) { Ok "a changed command in the config does not start without Enter" } else { Bad "changed start" "$(Starts) starts" }
    Confirm-Run
    [void](Started "video"); $pb = Last-Program
    if (Alive $pb) { Ok "Enter runs the changed command (pid $($pb.Id))" } else { Bad "changed enter" "$(Starts) starts" }
    Write-Config "30 32 10"
    Palette "reload config"
    Start-Sleep 2
    if ((Starts) -eq 1 -and (Alive $pb)) { Ok "a command changed in the config after a reload keeps the old program running" } else { Bad "held" "$(Starts) starts" }
    Confirm-Run
    [void](Started "video" 2)
    $ended = Gone $pb 8; $pc = Last-Program
    if ($ended -and (Starts) -eq 2 -and (Alive $pc) -and $pc.Id -ne $pb.Id) { Ok "Enter on the held line ends the old program and runs the new one (pid $($pc.Id))" } else { Bad "held enter" "$(Starts) starts, the old one ended: $ended" }
    Close-Last "the window of the changed command ends by itself"
    if (-not (Gone $pc 8)) { Bad "close" "pid $(Id-Of $pc) still there" }
    End-Run "3"

    Write-Config "30 30 8" -Slow
    [IO.File]::WriteAllText("$W\state\ui", "sidebar-panel-view = slow`n")
    Open-Prog
    Confirm-Run
    [void](Started "slow"); $ps = Last-Program "slow"
    if ((Alive $ps) -and (Wait-Until { Test-Path -LiteralPath "$PD\$($ps.Id).txt" } 8000)) { Ok "a program that holds its close event runs (pid $($ps.Id))" } else { Bad "slow start" "pid $(Id-Of $ps)" }
    $t0 = Get-Date
    Keys "^+j" 0
    if ((Wait-Until { Test-Path -LiteralPath "$PD\$(Id-Of $ps).close" } 4000) -and (Alive $ps)) { Ok "it got the console's close event (the hang-up) and is still there" } else { Bad "survives" "event: $(Test-Path -LiteralPath "$PD\$(Id-Of $ps).close"), alive: $(Alive $ps)" }
    if (Gone $ps 15) { Ok "it is ended all the same ($([int]($ps.ExitTime - $t0).TotalMilliseconds) ms after the view change)" } else { Bad "escalation" "pid $(Id-Of $ps) still there after 15 s" }
    Close-Last "the window of the slow program ends by itself"
} catch { Script-Error $_ } finally {
    try { Stop-Gui } catch {}
    $left = @(Get-CimInstance Win32_Process | Where-Object { $_.ExecutablePath -and $_.ExecutablePath.StartsWith("$W\", [StringComparison]::OrdinalIgnoreCase) })
    Write-Host "INFO left for the script to stop at its end: $($left.Count) process(es) of the run folder$(if ($left.Count) { ": $(($left | ForEach-Object { "$($_.Name) $($_.ProcessId)" }) -join ', ')" })"
    Stop-All
}
Total "panel-prog (Windows)"
exit (Get-HaettyFailed)
