param(
    [Parameter(Mandatory = $true)][string]$Exe,
    [string]$Latency = "",
    [int]$Keys = 300,
    [int]$DelayMs = 60,
    [int]$Rounds = 1,
    [switch]$Strict,
    [switch]$Idle,
    [int]$IdleSeconds = 60
)
$KeyCount = $Keys
$env:HAETTY_E2E_QUIET = "1"
. (Join-Path $PSScriptRoot "lib.ps1")
. (Join-Path $PSScriptRoot "kit.ps1")
$Exe = (Resolve-Path -LiteralPath $Exe).ProviderPath
if ($KeyCount -lt 20 -or $Rounds -lt 1 -or $DelayMs -lt 1) { throw "measure-panel.ps1: at least 20 keys, 1 round and 1 ms" }
if ($Idle -and $IdleSeconds -lt 30) { throw "measure-panel.ps1: -Idle needs 30 seconds or more" }
if ($Strict -and $Rounds -lt 3) { throw "measure-panel.ps1: -Strict needs -Rounds 3 or more" }
if ($Latency -and -not (Test-Path -LiteralPath $Latency -PathType Leaf)) { throw "measure-panel.ps1: no $Latency" }
if (-not $Latency) { $Latency = Join-Path (Split-Path $Exe) "latency.exe" }
$W = New-HaettyRun "measurepanel"
if (-not $W) { throw "measure-panel.ps1: no run folder (lib.ps1 failed)" }
$Work = "$W\work"; New-Item -ItemType Directory -Force $Work | Out-Null
$PIC = "$W\bin\moving-picture.exe"
$inv = [Globalization.CultureInfo]::InvariantCulture

Add-Type -Namespace MeasurePanel -Name Cycles -MemberDefinition '[DllImport("kernel32.dll", SetLastError = true)] public static extern bool QueryProcessCycleTime(IntPtr process, out ulong cycles);'

function New-Picture {
    $src = @'
using System; using System.Diagnostics; using System.IO; using System.Text; using System.Threading; using System.Runtime.InteropServices;
public static class MovingPicture {
  [DllImport("kernel32.dll")] static extern IntPtr GetStdHandle(int n);
  [DllImport("kernel32.dll")] static extern bool GetConsoleMode(IntPtr h, out uint m);
  [DllImport("kernel32.dll")] static extern bool SetConsoleMode(IntPtr h, uint m);
  [DllImport("winmm.dll")] static extern uint timeBeginPeriod(uint ms);
  [DllImport("winmm.dll")] static extern uint timeEndPeriod(uint ms);
  public static int Main(string[] a) {
    IntPtr o = GetStdHandle(-11); uint m; if (GetConsoleMode(o, out m)) SetConsoleMode(o, m | 0x0004);
    Stream s = Console.OpenStandardOutput();
    if (a[0] == "echo-input") {
      SetConsoleMode(GetStdHandle(-10), 0x0200);
      Stream i = Console.OpenStandardInput(); byte[] b = new byte[4096]; int n;
      while ((n = i.Read(b, 0, b.Length)) > 0) { s.Write(b, 0, n); s.Flush(); }
      return 0;
    }
    int fps = int.Parse(a[0]), cols = int.Parse(a[1]), rows = int.Parse(a[2]);
    string pace = Process.GetCurrentProcess().MainModule.FileName + ".pace";
    timeBeginPeriod(1);
    Stopwatch clock = Stopwatch.StartNew();
    for (int step = 0; ; step++) {
      StringBuilder t = new StringBuilder(step == 0 ? "\x1b[?25l\x1b[2J\x1b[H" : "\x1b[H");
      for (int y = 0; y < rows; y++) { if (y > 0) t.Append("\r\n"); for (int x = 0; x < cols; x++) t.Append((char)('a' + (x + y + step) % 26)); }
      byte[] by = Encoding.ASCII.GetBytes(t.ToString());
      try { s.Write(by, 0, by.Length); s.Flush(); } catch (IOException) { timeEndPeriod(1); return 0; }
      if (step % 30 == 0) File.WriteAllText(pace, step + " " + clock.ElapsedMilliseconds);
      long wait = (step + 1) * 1000L / fps - clock.ElapsedMilliseconds;
      if (wait > 0) Thread.Sleep((int)wait);
    }
  }
}
'@
    [IO.File]::WriteAllText("$W\picture.cs", $src)
    $ps5 = Join-Path $env:SystemRoot "System32\WindowsPowerShell\v1.0\powershell.exe"
    & $ps5 -NoProfile -NonInteractive -Command "Add-Type -TypeDefinition ([IO.File]::ReadAllText('$W\picture.cs')) -OutputAssembly '$PIC' -OutputType ConsoleApplication" | Out-Null
    if (-not (Test-Path -LiteralPath $PIC)) { throw "measure-panel.ps1: the program was not built" }
}
function Hash-Of([string[]]$Words) {
    $framed = -join ($Words | ForEach-Object { "$([Text.Encoding]::UTF8.GetByteCount($_)):$_`n" })
    [Convert]::ToHexString([Security.Cryptography.SHA256]::HashData([Text.Encoding]::UTF8.GetBytes($framed))).ToLowerInvariant()
}
function Read-Log { $f = [IO.File]::Open("$W\gui.log", "Open", "Read", "ReadWrite"); try { (New-Object IO.StreamReader $f).ReadToEnd() } finally { $f.Dispose() } }
function Micros([string]$Text, [string]$Pattern) { @([regex]::Matches($Text, $Pattern) | ForEach-Object { [int]$_.Groups[1].Value } | Sort-Object) }
function Pick([int[]]$V, [int]$P) { if ($V.Count) { $V[[Math]::Min($V.Count - 1, [Math]::Floor($V.Count * $P / 100))] / 1000 } else { [double]::NaN } }
function Median([double[]]$V) { $s = @($V | Sort-Object); $h = [int][Math]::Floor($s.Count / 2); if ($s.Count % 2) { $s[$h] } else { ($s[$h - 1] + $s[$h]) / 2 } }
function Num([double]$V) { $V.ToString("0.00", $inv) }
function Cpu-Ms { $script:Gui.Refresh(); $script:Gui.TotalProcessorTime.TotalMilliseconds }
function Cpu-Mcycles {
    [uint64]$n = 0
    if (-not [MeasurePanel.Cycles]::QueryProcessCycleTime($script:Gui.Handle, [ref]$n)) { throw "measure-panel.ps1: no cycle count of the window" }
    $n / 1e6
}
function Close-Window {
    foreach ($i in 1, 2) { if (-not $script:Gui.HasExited) { try { Quiet-Keys $script:Gui.Id "^+w" 0 } catch { if (-not $script:Gui.WaitForExit(2000)) { throw } }; [void]$script:Gui.WaitForExit(1500) } }
    $script:Gui.WaitForExit(12000)
}

function Measure-One([string]$Kind, [int]$Round) {
    $name = "$Kind.$Round"
    Remove-Item -Recurse -Force "$W\state"; New-Item -ItemType Directory -Force "$W\state\tabs" | Out-Null
    $config = "restore-tabs = false`nsidebar-panel = $(if ($Kind -eq 'baseline') { 'off' } else { 'on' })`n"
    if ($Kind -ne "baseline") {
        $config += "panel-view.video.kind = program`npanel-view.video.command = $PIC 30 30 8`npanel-view.video.fps = 30`n"
        [IO.File]::WriteAllText("$W\state\ui", "sidebar-panel-view = video`nsidebar-panel-fold = $(if ($Kind -eq 'folded') { 'folded' } else { 'open' })`nsidebar-panel-confirmed = $(Hash-Of @($PIC, '30', '30', '8'))`n")
    }
    [IO.File]::WriteAllText("$W\cfg\config", $config)
    $env:HAETTY_LOG = "trace"
    $busy = (Get-CimInstance Win32_Processor | Measure-Object LoadPercentage -Average).Average
    Write-Host "== run ${name}: the PC's CPU is $busy % busy before it"
    Open-Gui 160 40 $PIC @("echo-input") $Work
    Start-Sleep 5
    $before = Read-Log
    $started = [regex]::Matches($before, "panel program started").Count
    $span = [Diagnostics.Stopwatch]::StartNew()
    $c0 = Cpu-Ms; $m0 = Cpu-Mcycles
    $clock = [Diagnostics.Stopwatch]::StartNew()
    for ($i = 0; $i -lt $KeyCount; $i++) {
        Quiet-Keys $script:Gui.Id "$($script:Text[$i])" 0
        $wait = ($i + 1) * $DelayMs - $clock.ElapsedMilliseconds
        if ($wait -gt 0) { Start-Sleep -Milliseconds $wait }
    }
    $typed = $clock.ElapsedMilliseconds
    Start-Sleep 1
    $cpu = (Cpu-Ms) - $c0; $cycles = (Cpu-Mcycles) - $m0
    $text = (Read-Log).Substring($before.Length); $seconds = $span.Elapsed.TotalSeconds
    $memory = [int]($script:Gui.WorkingSet64 / 1KB)
    $daemon = "n/a"
    if (Test-Path -LiteralPath $Latency) {
        $exeBefore = $script:Exe
        try { $script:Exe = $Latency; $r = Run-Cli @("300") @{} $Work 120000 } finally { $script:Exe = $exeBefore }
        if ($r.rc -eq 0 -and $r.all -match 'p95 ([0-9.]+) ?ms') { $daemon = $Matches[1] } else { Bad "$name daemon latency" "exit $($r.rc), no p95" }
    }
    $drawn = 0.0
    if ($Kind -eq "panel30" -and (Test-Path -LiteralPath "$PIC.pace")) { $at = [IO.File]::ReadAllText("$PIC.pace") -split ' '; if ([int]$at[0] -gt 0) { $drawn = 1000.0 * [int]$at[0] / [int]$at[1] } }
    if (-not (Close-Window)) { Bad "$name end" "the window is still there after 12 s" }
    $snaps = @([regex]::Matches((Read-Log), 'panel program: (\d+) snapshots taken') | ForEach-Object { [int]$_.Groups[1].Value })
    Stop-Gui
    Move-Item -Force -LiteralPath "$W\gui.log" "$W\$name.log"
    $draw = Micros $text 'frame drawn in (\d+) us \(full false\)'
    $key = Micros $text 'key to present (\d+) us'
    $split = [ordered]@{}
    foreach ($part in "wake", "refresh", "recompose", "draw", "rest") { $split[$part] = Micros $text "key split: .*?$part (\d+) us" }
    $script:Splits[$name] = $split
    $event = Micros $text 'panel event handled in (\d+) us'
    $script:Rows[$name] = [pscustomobject]@{
        Draws = $draw.Count; DrawMed = Pick $draw 50; DrawP95 = Pick $draw 95
        KeyN = $key.Count; KeyMed = Pick $key 50; KeyP95 = Pick $key 95; KeyMax = Pick $key 100
        Cpu = $cpu; Cycles = $cycles; Snaps = $(if ($snaps.Count) { $snaps[-1] } else { 0 }); Memory = $memory; Started = $started; Daemon = $daemon
        Patched = [regex]::Matches($text, ' us \(patched\)').Count; Events = $event.Count; EventMed = Pick $event 50; EventP95 = Pick $event 95; EventMax = Pick $event 100; Typed = $typed; Rate = $event.Count / $seconds; Drawn = $drawn
    }
}
function Last-Turns([string]$Text) {
    $all = [regex]::Matches($Text, 'loop turns: timer (\d+), event (\d+), in (\d+) ms')
    if ($all.Count) { $last = $all[$all.Count - 1]; [pscustomobject]@{ Timer = [long]$last.Groups[1].Value; Event = [long]$last.Groups[2].Value; Ms = [long]$last.Groups[3].Value } }
}
function Measure-Idle([string]$Kind) {
    Remove-Item -Recurse -Force "$W\state"; New-Item -ItemType Directory -Force "$W\state\tabs" | Out-Null
    $config = "restore-tabs = false`nsidebar = $(if ($Kind -eq 'hidden') { 'hide' } else { 'auto' })`nsidebar-panel = $(if ($Kind -in 'panel', 'folded') { 'on' } else { 'off' })`n"
    [IO.File]::WriteAllText("$W\cfg\config", $config)
    if ($Kind -in 'panel', 'folded') { [IO.File]::WriteAllText("$W\state\ui", "sidebar-panel-view = workflow`nsidebar-panel-fold = $(if ($Kind -eq 'folded') { 'folded' } else { 'open' })`n") }
    $env:HAETTY_LOG = "trace"
    Open-Gui 160 40 $PIC @("echo-input") $Work
    Start-Sleep 20
    $from = Last-Turns (Read-Log); $c0 = Cpu-Ms; $m0 = Cpu-Mcycles
    Start-Sleep $IdleSeconds
    $to = Last-Turns (Read-Log); $cpu = (Cpu-Ms) - $c0; $cycles = (Cpu-Mcycles) - $m0
    if (-not (Close-Window)) { Bad "idle $Kind end" "the window is still there after 12 s" }
    Stop-Gui
    $seen = (Read-Log) -match "frame drawn in"
    Move-Item -Force -LiteralPath "$W\gui.log" "$W\idle-$Kind.log"
    if ($from -and $to -and $to.Ms -gt $from.Ms) {
        $span = ($to.Ms - $from.Ms) / 1000.0
        Ok "idle ${Kind}: $(Num (($to.Timer - $from.Timer) / $span)) timer and $(Num (($to.Event - $from.Event) / $span)) event turns a second over $(Num $span) s; $(Num $cpu) ms CPU, $(Num $cycles) Mcycles in $IdleSeconds s"
    } elseif ($seen) { Ok "idle ${Kind}: no turn of the loop in $IdleSeconds s that could be told (at most the ones within 10 s of the last line); $(Num $cpu) ms CPU, $(Num $cycles) Mcycles" }
    else { Bad "idle $Kind" "no trace lines in the log" }
}
function Rule([bool]$Good, [string]$Text) {
    if (-not $Strict) { Write-Host "INFO $(if ($Good) { 'within' } else { 'OUTSIDE' }) the rule of measure-panel.sh: $Text" }
    elseif ($Good) { Ok $Text } else { Bad "pass rule" $Text }
}

if ($Idle) {
    try {
        New-Picture
        foreach ($kind in "hidden", "sidebar", "panel", "folded") { Measure-Idle $kind }
    } catch { Script-Error $_ } finally { Stop-All }
    Total "measure-panel idle (Windows)"
    exit (Get-HaettyFailed)
}

try {
    New-Picture
    $words = "the slow brown fox jumps over the lazy dog "
    $script:Text = ($words * [Math]::Ceiling($KeyCount / $words.Length)).Substring(0, $KeyCount)
    $script:Rows = [ordered]@{}
    $script:Splits = [ordered]@{}
    if (-not (Test-Path -LiteralPath $Latency)) { Write-Host "SKIP the daemon's latency: no latency.exe (-Latency, or beside -Exe)" }
    foreach ($n in 1..$Rounds) { foreach ($kind in "baseline", "panel30", "folded") { Measure-One $kind $n } }

    Write-Host ""
    Write-Host ("run", "draw n", "draw median ms", "draw p95 ms", "key n", "key median ms", "key p95 ms", "key max ms", "GUI CPU ms", "GUI Mcycles", "panel snapshots", "GUI working set kB", "program starts", "daemon latency p95 ms", "panel events patched/all", "event median ms", "event p95 ms", "event max ms", "typed in ms", "panel events a second", "program frames a second" -join "`t")
    foreach ($name in $Rows.Keys) {
        $r = $Rows[$name]
        Write-Host ($name, $r.Draws, (Num $r.DrawMed), (Num $r.DrawP95), $r.KeyN, (Num $r.KeyMed), (Num $r.KeyP95), (Num $r.KeyMax), (Num $r.Cpu), (Num $r.Cycles), $r.Snaps, $r.Memory, $r.Started, $r.Daemon, "$($r.Patched)/$($r.Events)", (Num $r.EventMed), (Num $r.EventP95), (Num $r.EventMax), $r.Typed, (Num $r.Rate), (Num $r.Drawn) -join "`t")
    }
    Write-Host ""
    Write-Host ("key split: median/p95/max ms", "n", "wake", "refresh", "recompose", "draw", "rest" -join "`t")
    foreach ($name in $Splits.Keys) {
        $s = $Splits[$name]
        Write-Host ((@($name, $s["wake"].Count) + @($s.Keys | ForEach-Object { "$(Num (Pick $s[$_] 50))/$(Num (Pick $s[$_] 95))/$(Num (Pick $s[$_] 100))" })) -join "`t")
    }
    $base = @(1..$Rounds | ForEach-Object { $Rows["baseline.$_"] }); $panel = @(1..$Rounds | ForEach-Object { $Rows["panel30.$_"] }); $fold = @(1..$Rounds | ForEach-Object { $Rows["folded.$_"] })

    $few = @($Rows.Keys | Where-Object { $Rows[$_].KeyN -lt 0.9 * $KeyCount })
    if ($few.Count -eq 0) { Ok "every run timed at least 9 of 10 of its $KeyCount keys ($(($Rows.Values | ForEach-Object { $_.KeyN }) -join ', '))" } else { Bad "key samples" "$(($Rows.Keys | ForEach-Object { "$_ $($Rows[$_].KeyN)" }) -join ', ') of $KeyCount" }
    $rates = ($panel | ForEach-Object { Num $_.Rate }) -join ', '; $none = ($base | Measure-Object Snaps -Sum).Sum + ($base | Measure-Object Started -Sum).Sum
    if (($panel.Rate | Measure-Object -Minimum).Minimum -ge 10 -and $none -eq 0) { Ok "panel events a second while typing: $rates taken of the 30 frames a second the program draws ($(($panel | ForEach-Object { Num $_.Drawn }) -join ', ') measured), no snapshot in the baseline" } else { Bad "panel events" "$rates a second while typing, $none snapshots and starts in the baseline" }
    $starts = @($panel | Where-Object { $_.Started -ne 1 }).Count
    if ($starts -eq 0) { Ok "the confirmed program started once in every run with the panel" } else { Bad "program starts" "$($panel.Started -join ', ')" }
    $sum = ($fold | Measure-Object Snaps -Sum).Sum + ($fold | Measure-Object Started -Sum).Sum + ($fold | Measure-Object Events -Sum).Sum
    if ($sum -eq 0) { Ok "folded: no panel snapshot, program start or panel event in $Rounds round(s)" } else { Bad "folded" "$sum snapshots, starts and events" }

    $bp = Median $base.KeyP95; $pp = Median $panel.KeyP95
    Rule ($pp -le $bp + 1.0) "key-to-present p95, median of $Rounds round(s): $(Num $pp) ms with the panel (program at 30 frames a second, $rates taken), $(Num $bp) ms baseline (at most +1.00)"
    $bm = ($base.KeyMax | Measure-Object -Maximum).Maximum; $pm = ($panel.KeyMax | Measure-Object -Maximum).Maximum; $limit = [Math]::Max(16.0, $bm)
    Rule ($pm -le $limit) "key-to-present worst sample: $(Num $pm) ms with the panel, $(Num $bm) ms baseline (limit $(Num $limit) ms)"
    $bc = Median $base.Cycles; $fc = Median $fold.Cycles
    Rule ([Math]::Abs($fc - $bc) -le 0.1 * $bc) "folded CPU, median of $Rounds round(s): $(Num $fc) Mcycles, baseline $(Num $bc) (at most 10 % apart; measure-panel.sh also allows 100 ms)"
} catch { Script-Error $_ } finally { Stop-All }
Total "measure-panel (Windows)"
exit (Get-HaettyFailed)
