param([Parameter(Mandatory = $true)][string]$Exe, [string]$Bands = $(if ($env:E2E_BANDS) { $env:E2E_BANDS } else { "1" }), [string]$GuiArgs = "$env:E2E_ARGS")
$env:HAETTY_E2E_QUIET = "1"
. (Join-Path $PSScriptRoot "lib.ps1")
. (Join-Path $PSScriptRoot "kit.ps1")
$Exe = (Resolve-Path -LiteralPath $Exe).ProviderPath
$W = New-HaettyRun "design23" -NoDesktop
if (-not $W) { throw "design-2-3.ps1: no run folder (lib.ps1 failed)" }
$W = (Get-Item -LiteralPath $W).FullName
$env:HAETTY_DUMP_FRAME = "$W\f.ppm"
$ps = Join-Path $env:SystemRoot "System32\WindowsPowerShell\v1.0\powershell.exe"
New-Item -ItemType Directory -Force "$W\still" | Out-Null
@'
using System;
using System.IO;
using System.Reflection;
using System.Runtime.InteropServices;
using System.Threading;
public static class StillClaude {
  [DllImport("kernel32.dll")] static extern IntPtr GetStdHandle(int n);
  [DllImport("kernel32.dll")] static extern bool GetConsoleMode(IntPtr h, out uint m);
  [DllImport("kernel32.dll")] static extern bool SetConsoleMode(IntPtr h, uint m);
  public static int Main(string[] a) {
    IntPtr o = GetStdHandle(-11); uint m;
    if (GetConsoleMode(o, out m)) SetConsoleMode(o, m | 0x0004);
    Console.Out.Write("\x1b[?25l"); Console.Out.Flush();
    File.WriteAllText(Path.Combine(Path.GetDirectoryName(Assembly.GetEntryAssembly().Location), "ready"), "");
    Thread.Sleep(600000);
    return 0;
  }
}
'@ | Set-Content -Path "$W\still\claude.cs" -Encoding utf8
& $ps -NoProfile -NonInteractive -Command "Add-Type -TypeDefinition ([IO.File]::ReadAllText('$W\still\claude.cs')) -OutputAssembly '$W\still\claude.exe' -OutputType ConsoleApplication" | Out-Null
if (-not (Test-Path "$W\still\claude.exe")) { throw "design-2-3.ps1: the still claude.exe was not built" }
if (-not ('Design23Frame' -as [type])) {
    Add-Type -TypeDefinition @'
using System;
using System.Collections.Generic;
using System.IO;
using System.Text;
public class Design23Frame {
  public int Width;
  public int Height;
  public int NonGrey = -1;
  public int Bands = -1;
  public string Text = "no frame";
  public static Design23Frame Read(string p) {
    Design23Frame f = new Design23Frame();
    byte[] b; try { b = File.ReadAllBytes(p); } catch (IOException) { return f; }
    int i = 0; string[] tok = new string[4];
    for (int t = 0; t < 4; t++) {
      while (i < b.Length && b[i] <= 32) i++;
      int s = i; while (i < b.Length && b[i] > 32) i++;
      if (i >= b.Length) return f;
      tok[t] = Encoding.ASCII.GetString(b, s, i - s);
    }
    int o = i + 1;
    if (tok[0] != "P6") return f;
    int w = int.Parse(tok[1]), h = int.Parse(tok[2]);
    if (b.Length != o + 3 * w * h) return f;
    Dictionary<int, int> seen = new Dictionary<int, int>(); int best = 0, bg = 0;
    for (int k = o; k + 2 < b.Length; k += 3) {
      int c = (b[k] << 16) | (b[k + 1] << 8) | b[k + 2]; int n; seen.TryGetValue(c, out n); seen[c] = ++n;
      if (n > best) { best = n; bg = c; }
    }
    int colour = 0; List<int[]> bands = new List<int[]>();
    for (int y = 0; y < h; y++) {
      bool differs = false;
      for (int x = 0; x < w; x++) {
        int k = o + 3 * (y * w + x); int r = b[k], g = b[k + 1], bl = b[k + 2];
        if (((r << 16) | (g << 8) | bl) == bg) continue;
        differs = true;
        if (Math.Max(Math.Abs(r - g), Math.Max(Math.Abs(g - bl), Math.Abs(r - bl))) > 12) colour++;
      }
      if (!differs) continue;
      if (bands.Count > 0 && bands[bands.Count - 1][1] == y - 1) bands[bands.Count - 1][1] = y; else bands.Add(new int[] { y, y });
    }
    StringBuilder sb = new StringBuilder();
    foreach (int[] band in bands) sb.Append((sb.Length > 0 ? ", " : "") + "[" + band[0] + ", " + band[1] + "]");
    f.Width = w; f.Height = h; f.NonGrey = colour; f.Bands = bands.Count;
    f.Text = w + "x" + h + " nongrey=" + colour + " bands=[" + sb + "]";
    return f;
  }
}
'@
}

function Log-Lines {
    try {
        $f = [IO.File]::Open("$W\gui.log", "Open", "Read", "ReadWrite, Delete")
        try { @((New-Object IO.StreamReader $f, ([Text.Encoding]::UTF8)).ReadToEnd() -split "`r?`n") } finally { $f.Dispose() }
    } catch [IO.IOException] { @() }
}
function Count([string]$Pattern) { @(Log-Lines | Where-Object { $_ -cmatch $Pattern }).Count }
function Wait-Log([string]$Pattern, [int]$N = 1) { Wait-Until { (Count $Pattern) -ge $N } 20000 }
function Log-Last([string]$Pattern) { "$(@(Log-Lines | Where-Object { $_ -cmatch $Pattern }) | Select-Object -Last 1)" -replace '^\S+ \S+ ', '' }
function Stop-Mine {
    if ($script:Stopped) { return }
    $script:Stopped = $true
    $watch = @()
    try { $st = Status; $watch = @(@($st.daemon_pid) + @($st.sessions | ForEach-Object { $_.pid }) | Where-Object { $_ } | ForEach-Object { Get-Process -Id $_ -ErrorAction SilentlyContinue }) } catch {}
    if ($script:Gui) { $watch += $script:Gui }
    Stop-All
    [void](Wait-Until { @($watch | Where-Object { -not $_.HasExited }).Count -eq 0 } 10000)
    $still = @($watch | Where-Object { -not $_.HasExited })
    foreach ($p in $still) { Stop-Process -Id $p.Id -Force -ErrorAction SilentlyContinue }
    if ($still.Count -eq 0) { Ok "nothing of the run is left running: the window, its daemon and the sessions' programs are gone" } else { Bad "leftovers" "still running after the stop, then stopped by PID: $(($still | ForEach-Object { $_.Id }) -join ' ')" }
}
function Stop-Run([string]$What, [string]$Why) { Bad $What $Why; Stop-Mine; Total "design-2-3 (Windows)" -Stopped; exit 2 }
function Send-Quiet([scriptblock]$Do) { try { & $Do } catch { Stop-Run "keys" "$_" } }
function K { $keys = $args; Send-Quiet { foreach ($c in $keys) { Quiet-Chord $script:Gui.Id $c } } }
function Shot([string]$Name) { Snap $Name; [Design23Frame]::Read("$W\$Name.ppm") }
function Sizes { (Sessions | ForEach-Object { "$($_.cols)x$($_.rows)" }) -join " " }
function Active-Tab { $l = @(Last); for ($i = 0; $i -lt $l.Count; $i++) { if (($l[$i] -split "`t")[5] -eq "1") { return "$($i + 1) of $($l.Count)" } }; "none of $($l.Count)" }

$guiWords = @($GuiArgs -split '\s+' | Where-Object { $_ })
try {
    $script:Gui = Start-Quiet (@($Exe, "--cols", "80", "--rows", "20", "--restore-tabs", "false", "--start-folder", "launch") + (Engine-Args) + $guiWords + @("$W\still\claude.exe")) $W
    if (-not (Wait-Until { (Test-Path "$W\still\ready") -and @(Sessions).Count -ge 1 } 30000)) { Stop-Run "start" "the first tab's program did not start in 30 s" }
    Start-Sleep 2
    Write-Host "INFO $(Log-Last 'decorations: '); $(Log-Last 'window: \d+x\d+ px asked')"
    $A = (Sessions)[0].id
    Report $A "statusline" '{"session_id":"s1","context_window":{"used_percentage":12,"context_window_size":200000},"rate_limits":{"five_hour":{"used_percentage":20}},"cost":{"total_cost_usd":0.42}}'
    if (-not (Wait-Log 'tab 1: Claude Code reported its conversation')) { Bad "first status line" "the window did not log that tab 1's Claude Code reported its conversation in 20 s" }
    $one = Shot "c-one-tab"; Write-Host "  one tab: $($one.Text)"
    if ("$($one.Bands)" -eq $Bands) { Ok "one tab: $Bands band(s) besides the background (status row; Windows draws no title row of its own)" } else { Bad "one tab" $one.Text }
    if ($one.NonGrey -eq 0) { Ok "idle, one tab: no accent colour" } else { Bad "accent, one tab" $one.Text }

    K "ctrl+shift+t"
    if (-not (Wait-Until { @(Sessions).Count -ge 2 } 20000)) { Stop-Run "second tab" "Ctrl+Shift+T opened no second session in 20 s (no key reached the window)" }
    Start-Sleep 2
    $B = @(Sessions | Where-Object { $_.id -ne $A })[0].id
    K "ctrl+shift+tab"
    if (-not (Wait-Until { (Active-Tab) -eq "1 of 2" } 10000)) { Stop-Run "first tab" "Ctrl+Shift+Tab did not select tab 1 (the saved tabs say: active $(Active-Tab))" }
    Start-Sleep -Milliseconds 500
    $two = Shot "b-two-tabs-idle"; Write-Host "  two tabs idle: $($two.Text)"
    if ($two.NonGrey -eq 0) { Ok "idle, two tabs: no accent colour" } else { Bad "accent, two tabs" $two.Text }

    $S0 = Sizes; $L0 = Count 'resize|relayout'
    Report $B "statusline" '{"session_id":"s2","context_window":{"used_percentage":50}}'
    Report $B "hook PermissionRequest" '{"session_id":"s2","tool_name":"Bash"}'
    if (-not (Wait-Log 'tab 2 attention \w+ -> Ask ')) { Bad "permission request" "the window did not log tab 2's attention going to Ask in 20 s" }
    Start-Sleep -Milliseconds 500
    Write-Host "INFO $(Log-Last 'tab 2 attention \w+ -> Ask ')"
    $ask = Shot "a-ask-mark"; Write-Host "  ask on tab 2 (an event, not idle): $($ask.Text)"
    Report $B "hook PostToolUse" '{"session_id":"s2","tool_name":"Bash"}'; Report $B "hook Stop" '{"session_id":"s2"}'
    $left = Wait-Log 'tab 2 attention Ask -> '
    Report $A "statusline" '{"session_id":"s1","context_window":{"used_percentage":96}}'; Start-Sleep -Milliseconds 500
    $events = Shot "a-events"; Write-Host "  after events (tab 1 at 96 %: red expected): $($events.Text)"
    Report $A "hook SubagentStart" '{"session_id":"s1","agent_id":"x","agent_type":"Explore"}'; Report $A "hook Stop" '{"session_id":"s1"}'; Start-Sleep -Milliseconds 500
    $S1 = Sizes; $L1 = Count 'resize|relayout'
    Write-Host "  session grids before/after events: [$S0] [$S1]; resize log lines $L0 -> $L1"
    Write-Host "  events seen: tab 2 left Ask: $left; coloured pixels $($ask.NonGrey) -> $($events.NonGrey)"
    if (-not $left -or $events.NonGrey -le $ask.NonGrey) { Bad "events" "they did not all reach the window: tab 2 left Ask: $left; coloured pixels $($ask.NonGrey) -> $($events.NonGrey) (tab 1 at 96 % must add colour)" }
    elseif ($S0 -and $S0 -eq $S1 -and $L0 -eq $L1) { Ok "events changed no layout" } else { Bad "layout" "[$S0] [$S1] $L0 $L1" }
    if ($ask.NonGrey -gt 0) { Ok "the question mark is coloured (check sees colour)" } else { Bad "check sensitivity" $ask.Text }
} catch { Script-Error $_ } finally { Stop-Mine }
Total "design-2-3 (Windows)"
exit (Get-HaettyFailed)
