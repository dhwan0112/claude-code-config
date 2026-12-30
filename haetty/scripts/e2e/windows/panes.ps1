param([Parameter(Mandatory = $true)][string]$Exe)
$ErrorActionPreference = "Continue"
$env:HAETTY_E2E_QUIET = "1"
$origExe = (Resolve-Path -LiteralPath $Exe).ProviderPath
. (Join-Path $PSScriptRoot "lib.ps1")

$script:RunStart = (Get-Date).AddSeconds(-2)
$script:Aborted = $false
$script:OwnedByPid = @{}

$W = New-HaettyRun "panesrun" -NoDesktop
if (-not $W) { throw "panes.ps1: no run folder (lib.ps1 failed)" }
$W = (Get-Item -LiteralPath $W).FullName
Copy-Item -LiteralPath $origExe "$W\bin\haetty.exe" -Force -ErrorAction Stop
$origHeadless = Join-Path (Split-Path $origExe) "haetty-headless.exe"
if (Test-Path -LiteralPath $origHeadless -PathType Leaf) {
    Copy-Item -LiteralPath $origHeadless "$W\bin\haetty-headless.exe" -Force -ErrorAction Stop
}
$Exe = "$W\bin\haetty.exe"
$R = "$W\work"
New-Item -ItemType Directory -Force $R | Out-Null
$SID = "7c2e91a4-5b0d-4f38-8a61-2d9e4c7b1f03"

if (-not ('QuietPaneWin' -as [type])) {
    Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
using System.Threading;
public static class QuietPaneWin {
  delegate bool EnumProc(IntPtr w, IntPtr l);
  [StructLayout(LayoutKind.Sequential)] struct RC { public int l; public int t; public int r; public int b; }
  [DllImport("kernel32.dll")] static extern uint GetCurrentThreadId();
  [DllImport("user32.dll")] static extern IntPtr GetThreadDesktop(uint tid);
  [DllImport("user32.dll", SetLastError = true, CharSet = CharSet.Unicode)] static extern IntPtr OpenDesktopW(string name, uint flags, bool inherit, uint access);
  [DllImport("user32.dll", SetLastError = true)] static extern bool SetThreadDesktop(IntPtr desk);
  [DllImport("user32.dll")] static extern bool CloseDesktop(IntPtr desk);
  [DllImport("user32.dll")] static extern bool EnumDesktopWindows(IntPtr desk, EnumProc f, IntPtr l);
  [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr w);
  [DllImport("user32.dll")] static extern bool GetWindowRect(IntPtr w, out RC r);
  [DllImport("user32.dll")] static extern bool GetClientRect(IntPtr w, out RC r);
  [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr w, out uint pid);
  [DllImport("user32.dll")] static extern bool SetWindowPos(IntPtr w, IntPtr after, int x, int y, int cx, int cy, uint flags);

  static bool Drawn(IntPtr w) { RC r; return IsWindowVisible(w) && GetClientRect(w, out r) && r.r >= 200 && r.b >= 100; }

  static T OnDesk<T>(string desktop, Func<IntPtr, T> fn, T fallback) {
    T res = fallback;
    Thread t = new Thread(delegate() {
      IntPtr orig = GetThreadDesktop(GetCurrentThreadId());
      IntPtr d = OpenDesktopW(desktop, 0, false, 0x10000000);
      if (d == IntPtr.Zero) return;
      try {
        if (!SetThreadDesktop(d)) return;
        res = fn(d);
      } finally {
        if (orig != IntPtr.Zero) SetThreadDesktop(orig);
        CloseDesktop(d);
      }
    });
    t.IsBackground = true; t.Start(); t.Join();
    return res;
  }

  static IntPtr FindOf(IntPtr d, int pid) {
    IntPtr found = IntPtr.Zero;
    EnumDesktopWindows(d, delegate(IntPtr w, IntPtr l) {
      uint p; GetWindowThreadProcessId(w, out p);
      if (p == (uint)pid && Drawn(w)) { found = w; return false; }
      return true;
    }, IntPtr.Zero);
    return found;
  }

  public static bool SetInnerSize(string desktop, int pid, int innerW, int innerH) {
    return OnDesk<bool>(desktop, delegate(IntPtr d) {
      IntPtr w = FindOf(d, pid);
      if (w == IntPtr.Zero) return false;
      RC wr, cr;
      if (!GetWindowRect(w, out wr) || !GetClientRect(w, out cr)) return false;
      int fw = (wr.r - wr.l) - (cr.r - cr.l);
      int fh = (wr.b - wr.t) - (cr.b - cr.t);
      return SetWindowPos(w, IntPtr.Zero, 0, 0, innerW + fw, innerH + fh, 0x0002 | 0x0004 | 0x0010);
    }, false);
  }
}
'@
}

$claudeSrc = @'
using System; using System.Diagnostics; using System.IO; using System.Runtime.InteropServices; using System.Text; using System.Threading;
public static class PaneFakeClaude {
  [DllImport("kernel32.dll")] static extern IntPtr GetStdHandle(int n);
  [DllImport("kernel32.dll")] static extern bool GetConsoleMode(IntPtr h, out uint m);
  [DllImport("kernel32.dll")] static extern bool SetConsoleMode(IntPtr h, uint m);
  const string HaettyExe = @"__HAETTY__";
  const string WorkDir = @"__WORK__";
  const string RunDir = @"__RUN__";
  const string Sid = "__SID__";
  static readonly Encoding Utf8 = new UTF8Encoding(false);
  static string JsonStr(string s) { return "\"" + s.Replace("\\", "\\\\").Replace("\"", "\\\"") + "\""; }
  static void Hook(string ev, string json) {
    ProcessStartInfo psi = new ProcessStartInfo(HaettyExe, "hook " + ev);
    psi.UseShellExecute = false; psi.CreateNoWindow = true;
    psi.RedirectStandardInput = true; psi.RedirectStandardOutput = true; psi.RedirectStandardError = true;
    using (Process pr = Process.Start(psi)) {
      pr.StandardInput.Write(json);
      pr.StandardInput.Close();
      pr.WaitForExit(15000);
    }
  }
  public static int Main() {
    string b = "\"session_id\":" + JsonStr(Sid) + ",\"cwd\":" + JsonStr(WorkDir);
    Hook("SessionStart", "{" + b + ",\"source\":\"startup\",\"model\":\"claude-sonnet-5-5\"}");
    Hook("UserPromptSubmit", "{" + b + "}");
    Thread askThread = new Thread(delegate() {
      string askFile = Path.Combine(RunDir, "ask");
      while (!File.Exists(askFile)) Thread.Sleep(100);
      Hook("PermissionRequest", "{" + b + ",\"tool_name\":\"Bash\"}");
    });
    askThread.IsBackground = true;
    askThread.Start();
    IntPtr h = GetStdHandle(-10); uint m;
    if (GetConsoleMode(h, out m)) SetConsoleMode(h, m & ~7u);
    string logFile = Path.Combine(RunDir, "claude-in.log");
    Stream s = Console.OpenStandardInput();
    byte[] buf = new byte[4096];
    while (true) {
      int n = s.Read(buf, 0, buf.Length);
      if (n <= 0) break;
      using (FileStream fs = new FileStream(logFile, FileMode.Append, FileAccess.Write, FileShare.ReadWrite)) fs.Write(buf, 0, n);
    }
    return 0;
  }
}
'@

function Write-Lf([string]$Path, [string]$Text) {
    $parent = Split-Path -Parent $Path
    if ($parent) { New-Item -ItemType Directory -Force $parent | Out-Null }
    [IO.File]::WriteAllText($Path, ($Text -replace "`r`n", "`n"), (New-Object Text.UTF8Encoding $false))
}

$ps5 = Join-Path $env:SystemRoot "System32\WindowsPowerShell\v1.0\powershell.exe"
Remove-Item -LiteralPath "$W\bin\claude.exe" -Force -ErrorAction SilentlyContinue
Write-Lf "$W\pane-claude.cs" ($claudeSrc.Replace("__HAETTY__", $Exe).Replace("__WORK__", $R).Replace("__RUN__", $W).Replace("__SID__", $SID))
& $ps5 -NoProfile -NonInteractive -Command "Add-Type -TypeDefinition ([IO.File]::ReadAllText('$W\pane-claude.cs')) -OutputAssembly '$W\bin\claude.exe' -OutputType ConsoleApplication" | Out-Null
if (-not (Test-Path -LiteralPath "$W\bin\claude.exe")) { throw "panes.ps1: fake claude.exe was not built" }
Write-Lf "$W\claude-in.log" ""
$env:PATH = "$W\bin;$env:PATH"
Set-HaettyClaudeGuard

function Status-Obj {
    $raw = Run-Haetty @("status", "--json") $null @{ HAETTY_LOG = "warn" }
    if (-not $raw) { return $null }
    try { $raw | ConvertFrom-Json } catch { $null }
}
function Sessions-Sorted {
    $st = Status-Obj
    if (-not $st -or -not $st.sessions) { return @() }
    @($st.sessions | Sort-Object created_ms)
}
function Sid-At([int]$Index1) {
    $s = Sessions-Sorted
    if ($s.Count -ge $Index1) { [string]$s[$Index1 - 1].id } else { "" }
}
function Field-Of([string]$SessionId, [string]$Field) {
    $m = @(Sessions-Sorted | Where-Object { $_.id -eq $SessionId })
    if ($m.Count) { [string]$m[0].$Field } else { "" }
}
function NSess { (Sessions-Sorted).Count }
function Grid-Of([string]$SessionId) { "$(Field-Of $SessionId 'cols')x$(Field-Of $SessionId 'rows')" }
function Screen-Of([string]$SessionId) { Run-Haetty @("screen", $SessionId) $null @{ HAETTY_LOG = "warn" } }
function Log-Lines {
    if (-not (Test-Path -LiteralPath "$W\gui.log")) { return @() }
    try {
        $fs = [IO.File]::Open("$W\gui.log", "Open", "Read", "ReadWrite, Delete")
        try {
            $sr = New-Object IO.StreamReader $fs, ([Text.Encoding]::UTF8)
            $lines = [System.Collections.Generic.List[string]]::new()
            while ($null -ne ($line = $sr.ReadLine())) { $lines.Add($line) }
            return @($lines.ToArray())
        } finally { $fs.Dispose() }
    } catch { @() }
}
function Rz-Count { @(Log-Lines | Where-Object { $_.Contains("resize session") }).Count }
function Rz-Of([string]$SessionId) { @(Log-Lines | Where-Object { $_.Contains("resize session $SessionId ") }).Count }
function Rz-Sum([string[]]$Ids) { $t = 0; foreach ($id in $Ids) { $t += Rz-Of $id }; $t }
function File-Size([string]$Path) { if (Test-Path -LiteralPath $Path) { (Get-Item -LiteralPath $Path).Length } else { 0 } }
function Wait-For([int]$Sec, [scriptblock]$Cond) {
    $end = (Get-Date).AddSeconds($Sec)
    while ((Get-Date) -lt $end) { if (& $Cond) { return $true }; Start-Sleep -Milliseconds 150 }
    [bool](& $Cond)
}
function Wait-Until([scriptblock]$Cond, [int]$TimeoutMs = 15000) {
    $end = (Get-Date).AddMilliseconds($TimeoutMs)
    while ((Get-Date) -lt $end) { if (& $Cond) { return $true }; Start-Sleep -Milliseconds 150 }
    [bool](& $Cond)
}
function Sizes-Are([hashtable]$Want) {
    foreach ($k in $Want.Keys) {
        if ((Grid-Of $k) -ne $Want[$k]) { return $false }
    }
    $true
}
function Sizes-Diag([hashtable]$Want) {
    (@($Want.Keys | ForEach-Object { "$_=$(Grid-Of $_) (want $($Want[$_]))" }) -join ", ")
}
function Pane-Row([string]$Mark, [int]$Pane, [bool]$Active) {
    $cmdExe = Join-Path $env:SystemRoot "System32\cmd.exe"
    $dir = "$W\$Mark"
    New-Item -ItemType Directory -Force $dir | Out-Null
    $rowArgs = @("/d", "/k", "rem", $Mark) -join [char]0x1F
    (@($Mark, $dir, $cmdExe, $rowArgs, "", [int]$Active, "", "", "", "", "", $Pane) | ForEach-Object { "$_" -replace '\\', '\\' }) -join "`t"
}
function Sess-In([string]$Mark) {
    $want = "$W\$Mark".TrimEnd('\').ToLowerInvariant()
    @(Sessions-Sorted | Where-Object { "$($_.cwd)".TrimEnd('\').ToLowerInvariant() -eq $want }) | Select-Object -First 1
}

function Read-ProcPath([System.Diagnostics.Process]$Proc) {
    for ($try = 0; $try -lt 10; $try++) {
        try {
            $path = $Proc.MainModule.FileName
            if ($path) { return $path }
        } catch {}
        if ($try -eq 0) {
            try {
                $row = Get-CimInstance Win32_Process -Filter "ProcessId = $($Proc.Id)" -ErrorAction SilentlyContinue
                if ($row -and $row.ExecutablePath) { return [string]$row.ExecutablePath }
            } catch {}
        }
        try { if ($Proc.HasExited) { return "" } } catch { return "" }
        Start-Sleep -Milliseconds 25
    }
    ""
}
function Track-Proc([System.Diagnostics.Process]$Proc, [string]$WantPath = $Exe) {
    if (-not $Proc -or $Proc.Id -le 0 -or $Proc.Id -eq $PID) { return }
    if ($script:OwnedByPid.ContainsKey($Proc.Id)) { return }
    try {
        $null = $Proc.Handle
        if ($Proc.HasExited -or $Proc.StartTime -lt $script:RunStart) { return }
        $path = Read-ProcPath $Proc
        if (-not $path -or $path -ine $WantPath) { return }
        $script:OwnedByPid[$Proc.Id] = $Proc
    } catch {}
}
function Track-Pid([int]$PidVal, [datetime]$NotBefore, [string]$PathPrefix = "", [int]$WantParent = 0) {
    if ($PidVal -le 0 -or $PidVal -eq $PID -or $script:OwnedByPid.ContainsKey($PidVal)) { return }
    $pr = $null
    try {
        $pr = Get-Process -Id $PidVal -ErrorAction Stop
        $null = $pr.Handle
        if ($pr.HasExited -or $pr.StartTime -lt $NotBefore -or $pr.StartTime -lt $script:RunStart) {
            $pr.Dispose()
            return
        }
        if ($PathPrefix) {
            $path = $pr.MainModule.FileName
            if (-not $path -or -not $path.StartsWith($PathPrefix, [StringComparison]::OrdinalIgnoreCase)) {
                $pr.Dispose()
                return
            }
        }
        if ($WantParent -gt 0) {
            $row = Get-CimInstance Win32_Process -Filter "ProcessId = $PidVal" -ErrorAction SilentlyContinue
            if (-not $row -or [int]$row.ParentProcessId -ne $WantParent) {
                $pr.Dispose()
                return
            }
        }
        $script:OwnedByPid[$PidVal] = $pr
    } catch { if ($pr) { $pr.Dispose() } }
}
function Track-RunProcs {
    foreach ($wp in @(Get-CimInstance Win32_Process | Where-Object { $_.ExecutablePath -and $_.ExecutablePath.StartsWith("$W\", [StringComparison]::OrdinalIgnoreCase) })) {
        Track-Pid ([int]$wp.ProcessId) $script:RunStart "$W\"
    }
}
function Capture-Children {
    for ($passIdx = 0; $passIdx -lt 2; $passIdx++) {
        $snap = @($script:OwnedByPid.Values)
        foreach ($parent in $snap) {
            try {
                if ($parent.HasExited) { continue }
                $ppid = $parent.Id
                $pstart = $parent.StartTime
                foreach ($ch in @(Get-CimInstance Win32_Process -Filter "ParentProcessId = $ppid")) {
                    Track-Pid ([int]$ch.ProcessId) $pstart "" $ppid
                }
            } catch {}
        }
    }
}
function Daemon-Pid {
    $st = Status-Obj
    if ($null -eq $st) { return -1 }
    if ($st -and $st.daemon_pid) {
        $dp = [int]$st.daemon_pid
        Track-Pid $dp $script:RunStart "$W\"
        $dp
    } else { 0 }
}
function Owned-Alive {
    Track-RunProcs
    $alive = New-Object System.Collections.Generic.List[int]
    foreach ($pr in $script:OwnedByPid.Values) {
        try { if (-not $pr.HasExited) { [void]$alive.Add($pr.Id) } } catch {}
    }
    @($alive)
}
function Stop-OnlyGui {
    $gone = $false
    if ($script:Gui -and $script:OwnedByPid.ContainsKey($script:Gui.Id)) {
        try { if (-not $script:Gui.HasExited) { $script:Gui.Kill() } } catch {}
        $gone = Wait-For 10 { try { $script:Gui.HasExited } catch { $true } }
    }
    Start-Sleep -Milliseconds 500
    $gone
}
function Stop-Both {
    Track-RunProcs
    Capture-Children
    [void](Stop-OnlyGui)
    $d = Daemon-Pid
    Capture-Children
    if ($d -gt 0 -and $script:OwnedByPid.ContainsKey($d)) {
        $dp = $script:OwnedByPid[$d]
        try { if (-not $dp.HasExited) { $dp.Kill() } } catch {}
        [void](Wait-For 10 { try { $dp.HasExited } catch { $true } })
    }
    Track-RunProcs
    Capture-Children
    foreach ($pr in @($script:OwnedByPid.Values)) {
        try { if (-not $pr.HasExited) { $pr.Kill() } } catch {}
    }
    foreach ($pr in @($script:OwnedByPid.Values)) {
        [void](Wait-For 5 { try { $pr.HasExited } catch { $true } })
    }
    Start-Sleep -Milliseconds 300
}
function Start-PaneGui([string[]]$ExtraArgs) {
    $al = @($Exe) + (Engine-Args) + $ExtraArgs
    $script:Gui = Start-Quiet $al $R
    Track-Proc $script:Gui
    Quiet-Up $script:Gui.Id
    [void](Wait-Until {
        $st = Status-Obj
        $st -and $st.daemon_pid -and @($st.sessions).Count -ge 1 -and @($st.sessions | Where-Object { $_.state -eq "running" -and ([int]$_.cols -le 0 -or [int]$_.rows -le 0) }).Count -eq 0
    } 15000)
    [void](Daemon-Pid)
    Capture-Children
}
function Send-Quiet([scriptblock]$Do) {
    try { & $Do } catch {
        $script:Aborted = $true
        Bad "keys" "$_"
        Stop-Both
        Total "panes (Windows)" -Stopped
        exit 2
    }
}
function K([string]$Chord, [int]$WaitMs = 550) { Send-Quiet { Quiet-Chord $script:Gui.Id $Chord $WaitMs } }
function QK([string]$Spec, [int]$WaitMs = 550) { Send-Quiet { Quiet-Keys $script:Gui.Id $Spec $WaitMs } }
function Typ([string]$Text, [int]$WaitMs = 500) { Send-Quiet { Quiet-Type $script:Gui.Id $Text $WaitMs } }
function Cpu-Pct([int]$PidVal, [int]$Seconds) {
    $pr = Get-Process -Id $PidVal -ErrorAction Stop
    $a = $pr.TotalProcessorTime.TotalSeconds
    Start-Sleep $Seconds
    $pr.Refresh()
    $b = $pr.TotalProcessorTime.TotalSeconds
    [Math]::Round((($b - $a) * 100.0) / $Seconds, 2)
}

try {
    Write-Lf "$W\cfg\config" "restore-tabs = false`nsidebar = hide`nobserve-new-tabs = true`nnew-tab-program = cmd.exe`n"
    Start-PaneGui @("--cols", "200", "--rows", "30", "--restore-tabs", "false", "--start-folder", "launch", "cmd.exe", "/d")
    $s1 = Sid-At 1; $g0 = Grid-Of $s1
    $cc = [int]($g0 -split 'x')[0]; $rr = [int]($g0 -split 'x')[1]
    $lc = [int][Math]::Floor(($cc - 1) / 2); $rc = $cc - 1 - $lc
    if ($s1 -and $cc -ge 161) { Ok "one tab, no sidebar: the program grid is the pane area ($g0)" } else { Bad "start" "grid '$g0'" }
    Write-Host "INFO window $cc x $rr cells, left pane $lc, right pane $rc columns"

    $r0 = Rz-Count; $a0 = Rz-Of $s1
    QK '^+\'
    if (Wait-For 5 { Sizes-Are @{ $s1 = "${lc}x$rr" } }) { Ok "(1) split right: the shell's session has the left pane's grid (${lc}x$rr)" } else { Bad "split grid" (Grid-Of $s1) }
    if (((Rz-Of $s1) - $a0) -eq 1 -and ((Rz-Count) - $r0) -eq 1) { Ok "(1) split right: exactly one resize line, for that session" } else { Bad "split resize" "$((Rz-Of $s1) - $a0) own, $((Rz-Count) - $r0) all" }
    Typ "NOPE"
    if (-not (Screen-Of $s1).Contains("NOPE")) { Ok "(1) the new empty pane has the focus: typed keys reach no session" } else { Bad "(1) empty pane" "keys reached left pane's session" }
    K "ctrl+shift+t"
    [void](Wait-For 10 { (NSess) -ge 2 })
    $s2 = Sid-At 2
    if (Wait-For 5 { Sizes-Are @{ $s1 = "${lc}x$rr"; $s2 = "${rc}x$rr" } }) { Ok "(1) Ctrl+Shift+T in the right pane: new session at the right pane's grid (${rc}x$rr), the left one unchanged" } else { Bad "right tab" "$(Grid-Of $s1) $(Grid-Of $s2)" }
    if (((Rz-Of $s1) - $a0) -eq 1) { Ok "(1) the new tab did not resize the left pane's session" } else { Bad "left resized" "$((Rz-Of $s1) - $a0)" }

    K "ctrl+shift+left"; Typ "LEFTMARK"
    K "ctrl+shift+right"; Typ "RIGHTMARK"
    $sc1 = Screen-Of $s1; $sc2 = Screen-Of $s2
    if ($sc1.Contains("LEFTMARK") -and -not $sc1.Contains("RIGHTMARK")) { Ok "(2) the left session shows only its marker" } else { Bad "left screen" ($sc1.Substring(0, [Math]::Min(120, $sc1.Length))) }
    if ($sc2.Contains("RIGHTMARK") -and -not $sc2.Contains("LEFTMARK")) { Ok "(2) the right session shows only its marker" } else { Bad "right screen" ($sc2.Substring(0, [Math]::Min(120, $sc2.Length))) }
    if (-not $sc1.Contains("NOPE") -and -not $sc2.Contains("NOPE")) { Ok "(2) the keys typed into the empty pane reached neither" } else { Bad "nope" "NOPE on a screen" }

    Write-Host "INFO (3) pointer click focus checks skipped in quiet mode (no pointer input sent to the desktop in use)"
    K "ctrl+shift+left"

    K "ctrl+shift+t"
    [void](Wait-For 10 { (NSess) -ge 3 })
    $s3 = Sid-At 3
    if (Wait-For 5 { Sizes-Are @{ $s1 = "${lc}x$($rr - 1)"; $s3 = "${lc}x$($rr - 1)" } }) { Ok "(4) a second tab in the left pane: the pane's tab row takes a row (${lc}x$($rr - 1))" } else { Bad "left two tabs" "$(Grid-Of $s1) $(Grid-Of $s3)" }
    $a1 = Rz-Of $s1; $a2 = Rz-Of $s2; $a3 = Rz-Of $s3; $r0 = Rz-Count
    K "ctrl+shift+alt+right"
    $w4 = @{ $s3 = "${rc}x$($rr - 1)"; $s2 = "${rc}x$($rr - 1)"; $s1 = "${lc}x$rr" }
    if (Wait-For 5 { Sizes-Are $w4 }) { Ok "(4) move tab right: the moved session has the right pane's grid, both panes follow their tab rows" } else { Bad "move grid" (Sizes-Diag $w4) }
    if (((Rz-Of $s3) - $a3) -eq 1) { Ok "(4) the moved session: exactly one resize" } else { Bad "moved count" "$((Rz-Of $s3) - $a3)" }
    if (((Rz-Of $s1) - $a1) -eq 1 -and ((Rz-Of $s2) - $a2) -eq 1 -and ((Rz-Count) - $r0) -eq 3) { Ok "(4) one resize each for the three sessions whose grid changed (tab rows came and went)" } else { Bad "move resizes" "$((Rz-Of $s1) - $a1) $((Rz-Of $s2) - $a2) $((Rz-Of $s3) - $a3) all $((Rz-Count) - $r0)" }
    Typ "MOVED"
    if ((Screen-Of $s3).Contains("MOVED") -and -not (Screen-Of $s1).Contains("MOVED") -and -not (Screen-Of $s2).Contains("MOVED")) { Ok "(4) the focus followed the moved tab" } else { Bad "move focus" "MOVED not exclusively on $s3" }

    $n0 = NSess; $a1 = Rz-Of $s1; $a2 = Rz-Of $s2; $a3 = Rz-Of $s3; $r0 = Rz-Count
    K "ctrl+shift+x"
    $w5 = @{ $s1 = "${cc}x$($rr - 1)"; $s2 = "${cc}x$($rr - 1)"; $s3 = "${cc}x$($rr - 1)" }
    if (Wait-For 5 { Sizes-Are $w5 }) { Ok "(5) close pane: three tabs in one pane at ${cc}x$($rr - 1)" } else { Bad "close grids" (Sizes-Diag $w5) }
    if (((Rz-Of $s1) - $a1) -eq 1 -and ((Rz-Of $s2) - $a2) -eq 1 -and ((Rz-Of $s3) - $a3) -eq 1 -and ((Rz-Count) - $r0) -eq 3) { Ok "(5) one resize each for the three sessions" } else { Bad "close resizes" "$((Rz-Count) - $r0) lines" }
    if ((NSess) -eq $n0 -and (Field-Of $s1 "state") -eq "running" -and (Field-Of $s2 "state") -eq "running" -and (Field-Of $s3 "state") -eq "running") { Ok "(5) no session ended ($n0 sessions)" } else { Bad "close ended" "$n0 -> $(NSess)" }

    $tr = [int][Math]::Floor(($rr - 1) / 2); $br = $rr - 1 - $tr
    $a1 = Rz-Of $s1; $a2 = Rz-Of $s2; $a3 = Rz-Of $s3; $r0 = Rz-Count
    K "ctrl+shift+-"
    $w6 = @{ $s1 = "${cc}x$($tr - 1)"; $s2 = "${cc}x$($tr - 1)"; $s3 = "${cc}x$($tr - 1)" }
    if (Wait-For 5 { Sizes-Are $w6 }) { Ok "(6) split down: the top pane's sessions have ${cc}x$($tr - 1) (rows (R-1)/2 = $tr less the tab row)" } else { Bad "rows grids" (Sizes-Diag $w6) }
    if (((Rz-Of $s1) - $a1) -eq 1 -and ((Rz-Of $s2) - $a2) -eq 1 -and ((Rz-Of $s3) - $a3) -eq 1 -and ((Rz-Count) - $r0) -eq 3) { Ok "(6) one resize each for the three sessions" } else { Bad "rows resizes" "$((Rz-Count) - $r0) lines" }
    K "ctrl+shift+t"
    [void](Wait-For 10 { (NSess) -ge 4 })
    $s4 = Sid-At 4
    if (Wait-For 5 { Sizes-Are @{ $s4 = "${cc}x$br" } }) { Ok "(6) a tab in the bottom pane: ${cc}x$br" } else { Bad "bottom grid" (Grid-Of $s4) }
    if (((Rz-Count) - $r0) -eq 3) { Ok "(6) the new tab resized no other session" } else { Bad "bottom resizes" "$((Rz-Count) - $r0) lines" }
    K "ctrl+shift+x"
    if (Wait-For 5 { Sizes-Are @{ $s1 = "${cc}x$($rr - 1)"; $s4 = "${cc}x$($rr - 1)" } }) { Ok "(6) close pane: four tabs in one pane again" } else { Bad "rows closed" "$(Grid-Of $s1) $(Grid-Of $s4)" }

    QK '^+\'
    K "ctrl+shift+t"
    [void](Wait-For 10 { (NSess) -ge 5 })
    $s5 = Sid-At 5
    $w7 = @{ $s5 = "${rc}x$rr"; $s1 = "${lc}x$($rr - 1)"; $s4 = "${lc}x$($rr - 1)" }
    if (Wait-For 5 { Sizes-Are $w7 }) { Ok "(7) setup: split right again, S5 alone in the right pane (${rc}x$rr), four tabs left (${lc}x$($rr - 1))" } else { Bad "cols again" (Sizes-Diag $w7) }
    $f0 = Rz-Of $s5; $grid0 = Grid-Of $s5; $h0 = Rz-Sum @($s1, $s2, $s3, $s4)
    $sz0 = Quiet-Size $script:Gui.Id
    $w0 = $sz0[0]; $h0px = $sz0[1]
    $cw = [int][Math]::Floor(($w0 - 20) / $cc)
    [void][QuietPaneWin]::SetInnerSize((Quiet-Desktop), $script:Gui.Id, (140 * $cw + 20), $h0px)
    [void](Wait-Until {
        $c = [int](Field-Of $s5 "cols"); $r = [int](Field-Of $s5 "rows")
        $c -lt 161 -and $c -ge 100 -and $r -eq ($rr - 1) -and ((Rz-Of $s5) - $f0) -ge 1
    } 10000)
    $fc = [int](Field-Of $s5 "cols"); $fr = [int](Field-Of $s5 "rows")
    if ($fc -lt 161 -and $fc -ge 100 -and $fr -eq ($rr - 1)) { Ok "(7) narrow window: the focused pane alone is full width ($(Grid-Of $s5), tab row shown)" } else { Bad "fold grid" (Grid-Of $s5) }
    if (((Rz-Of $s5) - $f0) -eq 1) { Ok "(7) the focused session: one resize" } else { Bad "fold resize" "$((Rz-Of $s5) - $f0)" }
    $w7h = @{ $s1 = "${lc}x$($rr - 1)"; $s2 = "${lc}x$($rr - 1)"; $s3 = "${lc}x$($rr - 1)"; $s4 = "${lc}x$($rr - 1)" }
    if ((Sizes-Are $w7h) -and (Rz-Sum @($s1, $s2, $s3, $s4)) -eq $h0) { Ok "(7) the hidden pane's sessions keep their size and get no resize" } else { Bad "hidden resized" "$(Sizes-Diag $w7h) sum=$((Rz-Sum @($s1, $s2, $s3, $s4))) vs $h0" }
    [void][QuietPaneWin]::SetInnerSize((Quiet-Desktop), $script:Gui.Id, $w0, $h0px)
    if (Wait-Until { (Sizes-Are @{ $s5 = $grid0; $s1 = "${lc}x$($rr - 1)"; $s4 = "${lc}x$($rr - 1)" }) -and ((Rz-Of $s5) - $f0) -ge 2 } 10000) { Ok "(7) widened again: sizes are back" } else { Bad "unfold grid" "$(Grid-Of $s5) $(Grid-Of $s1)" }
    if (((Rz-Of $s5) - $f0) -eq 2) { Ok "(7) the focused session: one more resize on widening" } else { Bad "unfold resize" "$((Rz-Of $s5) - $f0)" }
    if ((Rz-Sum @($s1, $s2, $s3, $s4)) -eq $h0) { Ok "(7) the hidden pane's sessions: no resize through the whole narrow trip" } else { Bad "hidden count" "$h0 -> $(Rz-Sum @($s1, $s2, $s3, $s4))" }

    $r0 = Rz-Count
    Typ "exit"; K "enter" 1000
    if (Wait-For 5 { (Field-Of $s5 "state") -ne "running" }) { Ok "(8) the program of the right pane's tab exited" } else { Bad "exit" (Field-Of $s5 "state") }
    if ((Rz-Count) -eq $r0) { Ok "(8) a tab whose program exits: zero new resize lines" } else { Bad "exit resize" "$((Rz-Count) - $r0)" }
    K "ctrl+shift+left"; K "alt+4"
    Typ "claude"; K "enter" 2000
    [void](Wait-For 10 { (Field-Of $s4 "claude_session") -eq $SID })
    $sc = Field-Of $s4 "claude_session"
    if ($sc -eq $SID) { Ok "(8) a fake Claude Code tab in the left pane" } else { Bad "claude tab" "'$sc' ($(Field-Of $s1 'claude_session')/$(Field-Of $s2 'claude_session')/$(Field-Of $s3 'claude_session'))" }
    K "ctrl+shift+right"
    $r0 = Rz-Count; $c0 = File-Size "$W\claude-in.log"
    Write-Lf "$W\ask" "1"
    [void](Wait-For 8 { (Field-Of $s4 "attention") -eq "Ask" })
    if ((Field-Of $s4 "attention") -eq "Ask") { Ok "(8) the permission question is reported in the unfocused pane" } else { Bad "attention" (Field-Of $s4 "attention") }
    if ((Rz-Count) -eq $r0) { Ok "(8) the permission question: zero new resize lines" } else { Bad "ask resize" "$((Rz-Count) - $r0)" }
    Typ "y1"; K "enter"
    if ((File-Size "$W\claude-in.log") -eq $c0) { Ok "(8) keys typed into the focused pane do not reach the question's session" } else { Bad "claude bytes" "$c0 -> $(File-Size "$W\claude-in.log")" }
    if ((Field-Of $s4 "attention") -eq "Ask") { Ok "(8) the question still waits" } else { Bad "attention after" (Field-Of $s4 "attention") }
    K "ctrl+shift+left"; Typ "y"
    [void](Wait-For 5 { (File-Size "$W\claude-in.log") -gt $c0 })
    if ((File-Size "$W\claude-in.log") -gt $c0) { Ok "(8) after the person focuses the pane, a key reaches the question's session" } else { Bad "claude after focus" "$c0 -> $(File-Size "$W\claude-in.log")" }

    $cIdle = Cpu-Pct $script:Gui.Id 10
    Write-Host "INFO GUI idle CPU over 10 s with two panes: ${cIdle}%"
    if ($cIdle -lt 3.0) { Ok "(9) two panes: GUI idle CPU ${cIdle}% < 3%" } else { Bad "idle CPU" "${cIdle}%" }

    K "ctrl+shift+right"; K "ctrl+shift+t"
    [void](Wait-For 10 { (NSess) -ge 6 })
    $s6 = Sid-At 6
    if (Wait-For 5 { Sizes-Are @{ $s6 = "${rc}x$($rr - 1)" } }) { Ok "(10) setup: a second tab in the right pane ($(Grid-Of $s6))" } else { Bad "S6 grid" (Grid-Of $s6) }
    $last = "$W\state\tabs\last.tsv"
    $wantLayout = "#layout cols=0,0.5,1 rows=0,1 cells=0,0,1,1;1,0,2,1 focus=1"
    [void](Wait-Until {
        if (-not (Test-Path -LiteralPath $last)) { return $false }
        try { @([IO.File]::ReadAllText($last) -split "`r?`n") -contains $wantLayout } catch { $false }
    } 10000)
    $lastLines = if (Test-Path -LiteralPath $last) { @([IO.File]::ReadAllText($last) -split "`r?`n" | Where-Object { $_ }) } else { @() }
    if ($lastLines -contains $wantLayout) { Ok "(10) last.tsv has the #layout line (cols split, focus 1)" } else { Bad "layout line" (($lastLines | Where-Object { $_.StartsWith("#layout") }) -join " | ") }
    $bodyRows = @($lastLines | Where-Object { -not $_.StartsWith("#") })
    $p0 = @($bodyRows | Where-Object { ($_ -split "`t")[11] -eq "0" }).Count
    $p1 = @($bodyRows | Where-Object { ($_ -split "`t")[11] -eq "1" }).Count
    if ($p0 -eq 4 -and $p1 -eq 1 -and ($p0 + $p1) -eq $bodyRows.Count) { Ok "(10) every row has the 12th column: $p0 tabs in pane 0, $p1 in pane 1" } else { Bad "pane column" "$p0/$p1 of $($bodyRows.Count)" }
    Remove-Item -LiteralPath "$W\ask" -ErrorAction SilentlyContinue
    $firstGuiGone = Stop-OnlyGui
    if (-not $firstGuiGone) { Bad "(10) first window exited before restart" "window handle still running" }
    Write-Lf "$W\cfg\config" "restore-tabs = true`nsidebar = hide`nobserve-new-tabs = true`nnew-tab-program = cmd.exe`n"
    $l0 = (Log-Lines).Count
    Start-PaneGui @("--cols", "200", "--rows", "30", "--start-folder", "launch")
    [void](Wait-Until {
        $tl = @(Log-Lines | Select-Object -Skip $l0)
        $la = if (Test-Path -LiteralPath $last) { try { @([IO.File]::ReadAllText($last) -split "`r?`n") } catch { @() } } else { @() }
        @($tl | Where-Object { $_.Contains("panes: restoring a Some(Cols) split, focus 2") }).Count -ge 1 -and
            @(Sessions-Sorted | Where-Object { $_.state -eq "running" -and [int]$_.cols -eq $lc }).Count -ge 4 -and
            @(Sessions-Sorted | Where-Object { $_.state -eq "running" -and [int]$_.cols -eq $rc }).Count -ge 1 -and
            @($la | Where-Object { $_.StartsWith("#layout cols=0,0.5,1 rows=0,1 ") }).Count -ge 1
    } 15000)
    $tailLogs = @(Log-Lines | Select-Object -Skip $l0)
    $nr0 = @($tailLogs | Where-Object { $_.Contains("resize session") }).Count
    if ($nr0 -eq 0) { Ok "(10) the restored sessions start at their pane's size: no resize line from the restart to the first act" } else { Bad "restore resizes" "$nr0 lines" }
    if (@($tailLogs | Where-Object { $_.Contains("panes: restoring a Some(Cols) split, focus 2") }).Count -ge 1) { Ok "(10) after the restart the GUI restored the side-by-side split with the focus on pane 2" } else { Bad "restore log" (($tailLogs | Where-Object { $_.Contains("panes:") } | Select-Object -Last 2) -join " | ") }
    $nl = @(Sessions-Sorted | Where-Object { $_.state -eq "running" -and [int]$_.cols -eq $lc }).Count
    $nr = @(Sessions-Sorted | Where-Object { $_.state -eq "running" -and [int]$_.cols -eq $rc }).Count
    if ($nl -ge 4 -and $nr -ge 1) { Ok "(10) after the restart both panes came back: $nl sessions at $lc columns, $nr at $rc" } else { Bad "restore panes" "$nl at $lc, $nr at $rc" }
    $lastAfter = if (Test-Path -LiteralPath $last) { @([IO.File]::ReadAllText($last) -split "`r?`n") } else { @() }
    if (@($lastAfter | Where-Object { $_.StartsWith("#layout cols=0,0.5,1 rows=0,1 ") }).Count -ge 1) { Ok "(10) after the restart the layout line is still written" } else { Bad "restored layout" "missing #layout" }
    Stop-Both

    Remove-Item -Recurse -Force "$W\state\tabs" -ErrorAction SilentlyContinue
    New-Item -ItemType Directory -Force "$W\state\tabs" | Out-Null
    Write-Lf "$W\cfg\config" "restore-tabs = false`nsidebar = auto`nnew-tab-program = cmd.exe`n"
    Start-PaneGui @("--cols", "175", "--rows", "30", "--restore-tabs", "false", "--start-folder", "launch", "cmd.exe", "/d")
    $s1b = Sid-At 1; $g1b = Grid-Of $s1b; $c1b = [int]($g1b -split 'x')[0]
    if ($c1b -lt 175) {
        QK '^+\'
        if (Wait-For 5 { [int](Field-Of $s1b "cols") -eq 87 }) { Ok "(1) sidebar docked at 175 columns: the split undocks it, the left pane is 87 columns (was $g1b)" } else { Bad "sidebar undock" "$g1b -> $(Grid-Of $s1b)" }
    } else {
        Write-Host "INFO the sidebar is not docked at 175 columns on this build; undock case skipped"
    }
    Stop-Both

    Remove-Item -Recurse -Force "$W\state\tabs" -ErrorAction SilentlyContinue
    New-Item -ItemType Directory -Force "$W\state\tabs" | Out-Null
    Write-Lf "$W\cfg\config" "restore-tabs = true`nsidebar = hide`nobserve-new-tabs = true`nnew-tab-program = cmd.exe`n"
    Write-Lf $last ("# panes.ps1`n#layout cols=0,0.5,1 rows=0,1 cells=0,0,1,1;1,0,2,1 focus=1`n" + (Pane-Row "p0a" 0 $true) + "`n" + (Pane-Row "p0b" 0 $false) + "`n" + (Pane-Row "p0c" 0 $false) + "`n" + (Pane-Row "p1a" 1 $true) + "`n")
    $lA = (Log-Lines).Count
    Start-PaneGui @("--cols", "200", "--rows", "30", "--start-folder", "launch")
    [void](Wait-Until {
        $a = Sess-In "p0a"; $b = Sess-In "p0b"; $c = Sess-In "p0c"; $r = Sess-In "p1a"
        $tl = @(Log-Lines | Select-Object -Skip $lA)
        $la = if (Test-Path -LiteralPath $last) { try { @([IO.File]::ReadAllText($last) -split "`r?`n" | Where-Object { $_ }) } catch { @() } } else { @() }
        $a -and $b -and $c -and $r -and ([int]$a.cols + [int]$r.cols -eq ($cc - 1)) -and
            @($tl | Where-Object { $_.Contains("panes: restoring a Some(Cols) split, focus 2") }).Count -ge 1 -and
            ($la.Count -gt 0 -and $la[0] -ne "# panes.ps1") -and
            @($la | Where-Object { -not $_.StartsWith("#") }).Count -eq 4
    } 15000)
    $sA0 = Sess-In "p0a"; $sA1 = Sess-In "p0b"; $sA2 = Sess-In "p0c"; $sAR = Sess-In "p1a"
    $tailA = @(Log-Lines | Select-Object -Skip $lA)
    if ($sA0 -and $sA1 -and $sA2 -and $sAR) { Ok "(A) the saved side-by-side set came back: four tabs, three of them in the left pane" } else { Bad "(A) restore" "p0a=$([bool]$sA0) p0b=$([bool]$sA1) p0c=$([bool]$sA2) p1a=$([bool]$sAR)" }
    if ($sA0 -and $sAR -and ([int]$sA0.cols + [int]$sAR.cols -eq ($cc - 1)) -and [Math]::Abs([int]$sA0.cols - [int]$sAR.cols) -le 1) { Ok "(A) the two panes split the columns: $($sA0.cols) + 1 + $($sAR.cols) = $cc" } else { Bad "(A) columns" "left=$(if ($sA0) { "$($sA0.cols)x$($sA0.rows)" } else { 'none' }) right=$(if ($sAR) { "$($sAR.cols)x$($sAR.rows)" } else { 'none' }) base=$cc" }
    if ($sA0 -and $sA1 -and $sA2 -and "$($sA0.cols)x$($sA0.rows)" -eq "$($sA1.cols)x$($sA1.rows)" -and "$($sA0.cols)x$($sA0.rows)" -eq "$($sA2.cols)x$($sA2.rows)") { Ok "(A) the left pane's tabs share one grid ($($sA0.cols)x$($sA0.rows))" } else { Bad "(A) left tabs" "$(if ($sA0) { "$($sA0.cols)x$($sA0.rows)" } else { 'none' }) $(if ($sA1) { "$($sA1.cols)x$($sA1.rows)" } else { 'none' }) $(if ($sA2) { "$($sA2.cols)x$($sA2.rows)" } else { 'none' })" }
    if ($sA0 -and $sAR -and [int]$sAR.rows -eq ([int]$sA0.rows + 1)) { Ok "(A) the left pane's tab row takes a row; the right pane with one tab has none" } else { Bad "(A) tab row" "left=$(if ($sA0) { "$($sA0.cols)x$($sA0.rows)" } else { 'none' }) right=$(if ($sAR) { "$($sAR.cols)x$($sAR.rows)" } else { 'none' })" }
    if ($sAR -and ([int]$sAR.rows -eq $rr -or [int]$sAR.rows -eq ($rr - 1))) { Ok "(A) a pane without a tab row has the window's rows ($($sAR.rows) of $rr)" } else { Bad "(A) rows" "right=$(if ($sAR) { "$($sAR.cols)x$($sAR.rows)" } else { 'none' }) base=$rr" }
    $rzA = @($tailA | Where-Object { $_.Contains("resize session") }).Count
    if ($rzA -eq 0) { Ok "(A) the restored sessions started at their pane's size: no resize line" } else { Bad "(A) resizes" "$rzA lines" }
    if (@($tailA | Where-Object { $_.Contains("panes: restoring a Some(Cols) split, focus 2") }).Count -ge 1) { Ok "(A) the GUI restored the side-by-side split with the focus on pane 2" } else { Bad "(A) log" (($tailA | Where-Object { $_.Contains("panes:") } | Select-Object -Last 2) -join " | ") }
    $lastA = if (Test-Path -LiteralPath $last) { @([IO.File]::ReadAllText($last) -split "`r?`n" | Where-Object { $_ }) } else { @() }
    $rewrittenA = ($lastA.Count -gt 0 -and $lastA[0] -ne "# panes.ps1")
    if ($rewrittenA -and @($lastA | Where-Object { $_.StartsWith("#layout cols=0,0.5,1 rows=0,1 ") }).Count -eq 1) { Ok "(A) the tab set is written again with its layout line" } else { Bad "(A) layout line" "rewritten=$rewrittenA $(($lastA | Where-Object { $_.StartsWith('#') }) -join ' | ')" }
    $bodyA = @($lastA | Where-Object { -not $_.StartsWith("#") })
    $a0 = @($bodyA | Where-Object { ($_ -split "`t")[11] -eq "0" }).Count
    $a1 = @($bodyA | Where-Object { ($_ -split "`t")[11] -eq "1" }).Count
    if ($rewrittenA -and $a0 -eq 3 -and $a1 -eq 1 -and ($a0 + $a1) -eq $bodyA.Count) { Ok "(A) every row has the pane column: three tabs in pane 0, one in pane 1" } else { Bad "(A) pane column" "rewritten=$rewrittenA $a0/$a1 of $($bodyA.Count)" }
    Stop-Both

    Remove-Item -Recurse -Force "$W\state\tabs" -ErrorAction SilentlyContinue
    New-Item -ItemType Directory -Force "$W\state\tabs" | Out-Null
    Write-Lf "$W\cfg\config" "restore-tabs = true`nsidebar = hide`nobserve-new-tabs = true`nnew-tab-program = cmd.exe`n"
    Write-Lf $last ("# panes.ps1`n#layout cols=0,1 rows=0,0.5,1 cells=0,0,1,1;0,1,1,2 focus=0`n" + (Pane-Row "r0" 0 $true) + "`n" + (Pane-Row "r1" 1 $true) + "`n")
    $lE = (Log-Lines).Count
    Start-PaneGui @("--cols", "200", "--rows", "30", "--start-folder", "launch")
    [void](Wait-Until {
        $a = Sess-In "r0"; $b = Sess-In "r1"
        $tl = @(Log-Lines | Select-Object -Skip $lE)
        $a -and $b -and [int]$a.cols -eq $cc -and [int]$b.cols -eq $cc -and
            @($tl | Where-Object { $_.Contains("panes: restoring a Some(Rows) split, focus 1") }).Count -ge 1
    } 15000)
    $sR0 = Sess-In "r0"; $sR1 = Sess-In "r1"
    $tailE = @(Log-Lines | Select-Object -Skip $lE)
    if ($sR0 -and $sR1 -and [int]$sR0.cols -eq $cc -and [int]$sR1.cols -eq $cc) { Ok "(E) rows split restore: both panes have the window's $cc columns" } else { Bad "(E) columns" "r0=$(if ($sR0) { "$($sR0.cols)x$($sR0.rows)" } else { 'none' }) r1=$(if ($sR1) { "$($sR1.cols)x$($sR1.rows)" } else { 'none' })" }
    $sumE = if ($sR0 -and $sR1) { [int]$sR0.rows + [int]$sR1.rows } else { 0 }
    if ($sR0 -and $sR1 -and ($sumE -eq ($rr - 1) -or $sumE -eq ($rr - 2)) -and [Math]::Abs([int]$sR0.rows - [int]$sR1.rows) -le 1) { Ok "(E) rows split restore: the two panes split the rows ($($sR0.rows) + 1 + $($sR1.rows))" } else { Bad "(E) rows" "sum=$sumE of $rr" }
    $rzE = @($tailE | Where-Object { $_.Contains("resize session") }).Count
    if ($rzE -eq 0) { Ok "(E) no resize line on the rows-split restore" } else { Bad "(E) resizes" "$rzE lines" }
    if (@($tailE | Where-Object { $_.Contains("panes: restoring a Some(Rows) split, focus 1") }).Count -ge 1) { Ok "(E) the GUI restored the rows split with the focus on pane 1" } else { Bad "(E) log" (($tailE | Where-Object { $_.Contains("panes:") } | Select-Object -Last 2) -join " | ") }
    Stop-Both

    Remove-Item -Recurse -Force "$W\state\tabs" -ErrorAction SilentlyContinue
    New-Item -ItemType Directory -Force "$W\state\tabs" | Out-Null
    Write-Lf $last ("# panes.ps1`n#layout cols=0,0.5,1 rows=0,1 cells=0,0,1,1;1,0,2,1 focus=1`n" + (Pane-Row "f0" 0 $true) + "`n" + (Pane-Row "f1" 1 $true) + "`n")
    $lF = (Log-Lines).Count
    Start-PaneGui @("--cols", "140", "--rows", "30", "--start-folder", "launch")
    [void](Wait-Until {
        $a = Sess-In "f0"; $b = Sess-In "f1"
        $tl = @(Log-Lines | Select-Object -Skip $lF)
        $a -and $b -and [int]$b.cols -ge 100 -and [int]$b.cols -lt 161 -and "$($a.cols)x$($a.rows)" -eq "$($b.cols)x$($b.rows)" -and
            @($tl | Where-Object { $_.Contains("panes: restoring a Some(Cols) split, focus 2") }).Count -ge 1
    } 15000)
    $sF0 = Sess-In "f0"; $sF1 = Sess-In "f1"
    $tailF = @(Log-Lines | Select-Object -Skip $lF)
    if ($sF1 -and [int]$sF1.cols -ge 100 -and [int]$sF1.cols -lt 161) { Ok "(F) narrow window restore: the focused pane alone is full width ($($sF1.cols)x$($sF1.rows))" } else { Bad "(F) fold" "$(if ($sF1) { "$($sF1.cols)x$($sF1.rows)" } else { 'none' })" }
    if ($sF1 -and ([int]$sF1.rows -eq ($rr - 1) -or [int]$sF1.rows -eq ($rr - 2))) { Ok "(F) the folded pane shows its tab row ($($sF1.rows) rows of $rr)" } else { Bad "(F) fold rows" "$(if ($sF1) { $sF1.rows } else { 'none' }) of $rr" }
    if ($sF0 -and $sF1 -and "$($sF0.cols)x$($sF0.rows)" -eq "$($sF1.cols)x$($sF1.rows)") { Ok "(F) the folded-away pane's tab already has the size it gets when shown ($($sF0.cols)x$($sF0.rows))" } else { Bad "(F) hidden size" "$(if ($sF0) { "$($sF0.cols)x$($sF0.rows)" } else { 'none' }) vs $(if ($sF1) { "$($sF1.cols)x$($sF1.rows)" } else { 'none' })" }
    $rzF = @($tailF | Where-Object { $_.Contains("resize session") }).Count
    if ($rzF -eq 0) { Ok "(F) no resize line on the folded restore" } else { Bad "(F) resizes" "$rzF lines" }
    if (@($tailF | Where-Object { $_.Contains("panes: restoring a Some(Cols) split, focus 2") }).Count -ge 1) { Ok "(F) the side-by-side split is restored folded, the focus on pane 2" } else { Bad "(F) log" (($tailF | Where-Object { $_.Contains("panes:") } | Select-Object -Last 2) -join " | ") }
} catch {
    Bad "script error" "$($_.InvocationInfo.ScriptName):$($_.InvocationInfo.ScriptLineNumber): $($_.Exception.Message)"
} finally {
    Stop-Both
    [void](Wait-Until { @(Owned-Alive).Count -eq 0 -and (Daemon-Pid) -eq 0 } 10000)
    if (-not $script:Aborted) {
        $remProcs = @(Owned-Alive)
        $liveDaemon = Daemon-Pid
        if ($remProcs.Count -eq 0 -and $liveDaemon -eq 0) { Ok "no process of this run is left" } else { Bad "leftovers" "$($remProcs.Count) process(es), daemon $(if ($liveDaemon -lt 0) { 'unknown: haetty status could not be read' } else { $liveDaemon })" }
    }
    foreach ($pr in @($script:OwnedByPid.Values)) {
        try { $pr.Dispose() } catch {}
    }
}
Total "panes (Windows)"
exit (Get-HaettyFailed)
