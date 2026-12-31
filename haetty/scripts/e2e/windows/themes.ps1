param([Parameter(Mandatory = $true)][string]$Exe)
$Exe = (Resolve-Path -LiteralPath $Exe).ProviderPath
. (Join-Path $PSScriptRoot "lib.ps1")
. (Join-Path $PSScriptRoot "kit.ps1")
. (Join-Path $PSScriptRoot "own.ps1")
$W = New-HaettyRun "themes"
if (-not $W) { throw "themes.ps1: no run folder (lib.ps1 failed)" }
$env:HAETTY_DUMP_FRAME = "$W\f.ppm"
if (-not ('HaettyColors' -as [type])) {
    Add-Type -TypeDefinition @'
using System; using System.Collections.Generic;
public static class HaettyColors {
  static byte[] Px(string p, out int o) {
    o = 0; byte[] b; try { b = System.IO.File.ReadAllBytes(p); } catch (System.IO.IOException) { return null; }
    int i = 0; string[] tok = new string[4];
    for (int t = 0; t < 4; t++) {
      while (i < b.Length && b[i] <= 32) i++;
      int s = i; while (i < b.Length && b[i] > 32) i++;
      if (i >= b.Length) return null;
      tok[t] = System.Text.Encoding.ASCII.GetString(b, s, i - s);
    }
    o = i + 1;
    return tok[0] == "P6" && b.Length == o + 3 * int.Parse(tok[1]) * int.Parse(tok[2]) ? b : null;
  }
  public static string Top(string p) {
    int o; byte[] b = Px(p, out o); if (b == null) return "none";
    var c = new Dictionary<int, int>(); int best = 0, top = 0;
    for (int i = o; i + 2 < b.Length; i += 3) {
      int k = (b[i] << 16) | (b[i + 1] << 8) | b[i + 2]; int n; c.TryGetValue(k, out n); c[k] = ++n;
      if (n > best) { best = n; top = k; }
    }
    return top.ToString("x6");
  }
  public static int Count(string p, string hex) {
    int o; byte[] b = Px(p, out o); if (b == null) return -1;
    int want = Convert.ToInt32(hex, 16), n = 0;
    for (int i = o; i + 2 < b.Length; i += 3) if (((b[i] << 16) | (b[i + 1] << 8) | b[i + 2]) == want) n++;
    return n;
  }
}
'@
}
$prog = @'
$e = [char]27
$o = [Console]::OpenStandardOutput()
$b = [Text.UTF8Encoding]::new($false).GetBytes("$e[31mRED RED RED$e[0m`r`n"); $o.Write($b, 0, $b.Length); $o.Flush()
Start-Sleep 600
'@
[IO.File]::WriteAllText("$W\prog.ps1", $prog, (New-Object Text.UTF8Encoding $false))
$ps5 = Join-Path $env:SystemRoot "System32\WindowsPowerShell\v1.0\powershell.exe"
function Conf([string]$Theme, [int]$Ahead) {
    [IO.File]::WriteAllText("$W\cfg\config", "theme = $Theme`nrestore-tabs = false`n")
    (Get-Item "$W\cfg\config").LastWriteTime = (Get-Date).AddSeconds($Ahead)
}
function Check([string]$What, [string]$Bg, [string]$Red) {
    Snap theme 1200
    $top = [HaettyColors]::Top("$W\theme.ppm"); $n = [HaettyColors]::Count("$W\theme.ppm", $Red)
    if ($top -eq $Bg -and $n -gt 0) { Ok "${What}: bg #$top, #$Red $n px" } else { Bad $What "bg #$top (want #$Bg), #$Red $n px" }
}
function Front-Other {
    Refuse-Quiet "bringing the other window to the front"
    for ($i = 0; $i -lt 10; $i++) {
        $fg = [HW]::GetForegroundWindow(); $fp = 0; [void][HW]::GetWindowThreadProcessId($fg, [ref]$fp)
        if ($fp -eq $script:Other.Id) { return $true }
        [HW]::keybd_event(0x12, 0, 0, [UIntPtr]::Zero); [HW]::keybd_event(0x12, 0, 2, [UIntPtr]::Zero); Mark-Sent
        [void][HW]::ShowWindow($script:Other.MainWindowHandle, 9); [void][HW]::SetForegroundWindow($script:Other.MainWindowHandle)
        Start-Sleep -Milliseconds 300
    }
    $false
}
$script:Other = $null

try {
Conf "haetty classic" 0
Open-Gui 40 6 $ps5 @("-NoProfile", "-ExecutionPolicy", "Bypass", "-File", "$W\prog.ps1") $W
Keys "^+t" 1500
Keys "$ps5 -NoProfile -ExecutionPolicy Bypass -File prog.ps1{ENTER}" 2000
Check "start, haetty classic (tab 2)" "1e1e1e" "cc6666"
Conf "IBM 5153 CGA" 5
Palette "reload config"
Check "palette reload -> CGA (tab 2)" "141414" "d03333"
Keys "%1" 800
Check "palette reload -> CGA (tab 1)" "141414" "d03333"
Conf "IBM 5153 CGA (Black)" 10
$keep = @{}; foreach ($k in "HAETTY_SOCKET", "HAETTY_CONFIG_DIR", "HAETTY_STATE_DIR", "HAETTY_DUMP_FRAME", "HAETTY_LOG_FILE") { $keep[$k] = [Environment]::GetEnvironmentVariable($k) }
New-Item -ItemType Directory -Force "$W\cfg2", "$W\state2" | Out-Null
"restore-tabs = false" | Set-Content "$W\cfg2\config" -Encoding ascii
$env:HAETTY_SOCKET = "$($keep['HAETTY_SOCKET'])-other"; $env:HAETTY_CONFIG_DIR = "$W\cfg2"; $env:HAETTY_STATE_DIR = "$W\state2"
$env:HAETTY_DUMP_FRAME = "$W\other.ppm"; $env:HAETTY_LOG_FILE = "$W\other.log"
try {
    $script:Other = Start-Process -FilePath $Exe -ArgumentList @("--notifications", "false", "--cols", "20", "--rows", "3", "--restore-tabs", "false", "--start-folder", "launch", "cmd.exe", "/k") -WorkingDirectory $W -PassThru; [void]$script:Other.Handle
} finally { foreach ($k in $keep.Keys) { [Environment]::SetEnvironmentVariable($k, $keep[$k]) } }
for ($i = 0; $i -lt 60; $i++) { Start-Sleep -Milliseconds 250; $script:Other.Refresh(); if ($script:Other.MainWindowHandle -ne 0) { break } }
Start-Sleep 1
if (Front-Other) { Ok "the other window took the focus" } else { Bad "other window" "it did not come to the front" }
Start-Sleep 1
if (Front) { Ok "the focus is back on the window" } else { Bad "focus back" "not in front" }
Check "focus reload -> CGA Black (tab 1)" "000000" "c40000"
Keys "%2" 800
Check "focus reload -> CGA Black (tab 2)" "000000" "c40000"
$daemon = (Status).daemon_pid
try { if (-not $script:Gui.HasExited) { $script:Gui.Kill() } } catch {}; [void]$script:Gui.WaitForExit(10000)
if ($daemon -and (Get-Process -Id $daemon -ErrorAction SilentlyContinue)) { Ok "the window was killed; its daemon ($daemon) keeps the sessions" } else { Bad "daemon" "gone after the window was killed" }
Conf "haetty classic" 15
$r0 = Log-Count "reattaching session"
Open-Gui 40 6 "" @() $W -Restore
$r = (Log-Count "reattaching session") - $r0
if ($r -eq 2) { Ok "reattached: 2 sessions" } else { Bad "reattach" "$r session(s)" }
Check "reattached, haetty classic (active tab)" "1e1e1e" "cc6666"
Keys "%1" 800
Check "reattached, haetty classic (tab 1)" "1e1e1e" "cc6666"
Keys "%2" 800
Check "reattached, haetty classic (tab 2)" "1e1e1e" "cc6666"
} catch { Script-Error $_ } finally {
    if ($script:Other) { try { if (-not $script:Other.HasExited) { $script:Other.Kill() } } catch {} }
    $od = 0
    try {
        $env:HAETTY_SOCKET = "$($keep['HAETTY_SOCKET'])-other"
        $od = [int]((Run-Cli @("status", "--json")).out | ConvertFrom-Json).daemon_pid
    } catch {} finally { if ($keep) { $env:HAETTY_SOCKET = $keep['HAETTY_SOCKET'] } }
    if ($od -gt 0) {
        $heldOd = Hold-Process $od -Path $Exe
        if ($heldOd) { try { Stop-Held $heldOd } finally { $heldOd.Dispose() } }
    }
    Stop-All
}
Total "themes (Windows)"
Complete-HaettyRun (Get-HaettyFailed)
exit (Get-HaettyFailed)
