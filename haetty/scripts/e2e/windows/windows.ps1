param([Parameter(Mandatory = $true)][string]$Exe)
$ErrorActionPreference = "Continue"
$env:HAETTY_E2E_QUIET = "1"
$origExe = (Resolve-Path -LiteralPath $Exe).ProviderPath
. (Join-Path $PSScriptRoot "lib.ps1")
. (Join-Path $PSScriptRoot "own.ps1")

$script:RunStart = (Get-Date).AddSeconds(-2)
$script:Aborted = $false
$script:OwnedByPid = @{}

$W = New-HaettyRun "windowsrun" -NoDesktop
if (-not $W) { throw "windows.ps1: no run folder (lib.ps1 failed)" }
$W = (Get-Item -LiteralPath $W).FullName
Copy-Item -LiteralPath $origExe "$W\bin\haetty.exe" -Force -ErrorAction Stop
$origHeadless = Join-Path (Split-Path $origExe) "haetty-headless.exe"
if (Test-Path -LiteralPath $origHeadless -PathType Leaf) {
    Copy-Item -LiteralPath $origHeadless "$W\bin\haetty-headless.exe" -Force -ErrorAction Stop
}
$Exe = "$W\bin\haetty.exe"

$R = "$W\work"
$R2 = "$W\work2"
$T = "$W\state\tabs"
$LASTF = "$T\last.tsv"
$WTSV = "$T\last\windows.tsv"
$W1F = "$T\last\w1.tsv"
$W2F = "$T\last\w2.tsv"
foreach ($d in $R, $R2) { New-Item -ItemType Directory -Force $d | Out-Null }
foreach ($k in "HAETTY_WINDOW", "HAETTY_ATTACH", "HAETTY_DUMP_FRAME") { Remove-Item "env:$k" -ErrorAction SilentlyContinue }

if (-not ('QuietWin' -as [type])) {
    Add-Type -TypeDefinition @'
using System;
using System.Collections.Generic;
using System.Runtime.InteropServices;
using System.Threading;
public static class QuietWin {
  delegate bool EnumProc(IntPtr w, IntPtr l);
  [StructLayout(LayoutKind.Sequential)] struct RC { public int l; public int t; public int r; public int b; }
  [StructLayout(LayoutKind.Sequential, CharSet = CharSet.Unicode)] struct MI {
    public int cb; public RC mon; public RC work; public uint flags;
    [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 32)] public string dev;
  }
  [DllImport("kernel32.dll")] static extern uint GetCurrentThreadId();
  [DllImport("user32.dll")] static extern IntPtr GetThreadDesktop(uint tid);
  [DllImport("user32.dll", SetLastError = true, CharSet = CharSet.Unicode)] static extern IntPtr OpenDesktopW(string name, uint flags, bool inherit, uint access);
  [DllImport("user32.dll", SetLastError = true)] static extern bool SetThreadDesktop(IntPtr desk);
  [DllImport("user32.dll")] static extern bool CloseDesktop(IntPtr desk);
  [DllImport("user32.dll")] static extern bool EnumDesktopWindows(IntPtr desk, EnumProc f, IntPtr l);
  [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr w);
  [DllImport("user32.dll")] static extern bool IsZoomed(IntPtr w);
  [DllImport("user32.dll")] static extern bool GetWindowRect(IntPtr w, out RC r);
  [DllImport("user32.dll")] static extern bool GetClientRect(IntPtr w, out RC r);
  [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr w, out uint pid);
  [DllImport("user32.dll")] static extern bool SetWindowPos(IntPtr w, IntPtr after, int x, int y, int cx, int cy, uint flags);
  [DllImport("user32.dll")] static extern bool ShowWindow(IntPtr w, int cmd);
  [DllImport("user32.dll")] static extern bool PostMessageW(IntPtr w, uint msg, IntPtr wp, IntPtr lp);
  [DllImport("user32.dll")] static extern IntPtr MonitorFromWindow(IntPtr w, uint flags);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern bool GetMonitorInfoW(IntPtr m, ref MI info);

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

  public static int[] ListPids(string desktop) {
    return OnDesk<int[]>(desktop, delegate(IntPtr d) {
      HashSet<int> set = new HashSet<int>();
      EnumDesktopWindows(d, delegate(IntPtr w, IntPtr l) {
        if (Drawn(w)) { uint p; GetWindowThreadProcessId(w, out p); if (p > 0) set.Add((int)p); }
        return true;
      }, IntPtr.Zero);
      int[] arr = new int[set.Count];
      set.CopyTo(arr);
      Array.Sort(arr);
      return arr;
    }, new int[0]);
  }

  public static int[] Geom(string desktop, int pid) {
    return OnDesk<int[]>(desktop, delegate(IntPtr d) {
      IntPtr w = FindOf(d, pid);
      if (w == IntPtr.Zero) return null;
      RC wr, cr;
      if (!GetWindowRect(w, out wr) || !GetClientRect(w, out cr)) return null;
      MI mi = new MI(); mi.cb = Marshal.SizeOf(typeof(MI));
      IntPtr mon = MonitorFromWindow(w, 2);
      int mx = 0, my = 0, mw = 0, mh = 0;
      if (mon != IntPtr.Zero && GetMonitorInfoW(mon, ref mi)) {
        mx = mi.mon.l; my = mi.mon.t; mw = mi.mon.r - mi.mon.l; mh = mi.mon.b - mi.mon.t;
      }
      return new int[] {
        wr.l, wr.t, cr.r - cr.l, cr.b - cr.t, IsZoomed(w) ? 1 : 0,
        wr.r - wr.l, wr.b - wr.t, mx, my, mw, mh
      };
    }, null);
  }

  public static string MonitorName(string desktop, int pid) {
    return OnDesk<string>(desktop, delegate(IntPtr d) {
      IntPtr w = FindOf(d, pid);
      if (w == IntPtr.Zero) return "";
      MI mi = new MI(); mi.cb = Marshal.SizeOf(typeof(MI));
      IntPtr mon = MonitorFromWindow(w, 2);
      if (mon != IntPtr.Zero && GetMonitorInfoW(mon, ref mi)) return mi.dev ?? "";
      return "";
    }, "");
  }

  public static bool MoveSize(string desktop, int pid, int x, int y, int innerW, int innerH) {
    return OnDesk<bool>(desktop, delegate(IntPtr d) {
      IntPtr w = FindOf(d, pid);
      if (w == IntPtr.Zero) return false;
      RC wr, cr;
      if (!GetWindowRect(w, out wr) || !GetClientRect(w, out cr)) return false;
      int fw = (wr.r - wr.l) - (cr.r - cr.l);
      int fh = (wr.b - wr.t) - (cr.b - cr.t);
      return SetWindowPos(w, IntPtr.Zero, x, y, innerW + fw, innerH + fh, 0x0004 | 0x0010);
    }, false);
  }

  public static bool Maximize(string desktop, int pid) {
    return OnDesk<bool>(desktop, delegate(IntPtr d) {
      IntPtr w = FindOf(d, pid);
      if (w == IntPtr.Zero) return false;
      return ShowWindow(w, 3);
    }, false);
  }

  public static bool CloseWin(string desktop, int pid) {
    return OnDesk<bool>(desktop, delegate(IntPtr d) {
      IntPtr w = FindOf(d, pid);
      if (w == IntPtr.Zero) return false;
      return PostMessageW(w, 0x0010, IntPtr.Zero, IntPtr.Zero);
    }, false);
  }
}
'@
}

$tabprogSrc = @'
using System.Threading;
public static class TabProg {
  public static int Main() {
    while (true) Thread.Sleep(60000);
  }
}
'@
$TP = "$W\bin\tabprog.exe"
$ps5 = Join-Path $env:SystemRoot "System32\WindowsPowerShell\v1.0\powershell.exe"
Remove-Item -LiteralPath $TP -Force -ErrorAction SilentlyContinue
[IO.File]::WriteAllText("$W\tabprog.cs", $tabprogSrc, (New-Object Text.UTF8Encoding $false))
& $ps5 -NoProfile -NonInteractive -Command "Add-Type -TypeDefinition ([IO.File]::ReadAllText('$W\tabprog.cs')) -OutputAssembly '$TP' -OutputType ConsoleApplication" | Out-Null
if (-not (Test-Path -LiteralPath $TP)) { throw "windows.ps1: tabprog.exe was not built" }

function Write-Lf([string]$Path, [string]$Text) {
    $parent = Split-Path -Parent $Path
    if ($parent) { New-Item -ItemType Directory -Force $parent | Out-Null }
    [IO.File]::WriteAllText($Path, ($Text -replace "`r`n", "`n"), (New-Object Text.UTF8Encoding $false))
}

$cfgText = @(
    "notifications = false"
    "sidebar = hide"
    "observe-new-tabs = true"
    "start-folder = launch"
    "profile.pa.command = $TP one"
    "profile.pb.command = $TP two"
    "profile.pc.command = $TP three"
) -join "`n"
Write-Lf "$W\cfg\config" ($cfgText + "`n")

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
function Field-Of([string]$Sid, [string]$Field) {
    $m = @(Sessions-Sorted | Where-Object { $_.id -eq $Sid })
    if ($m.Count) { [string]$m[0].$Field } else { "" }
}
function Grid-Of([string]$Sid) { "$(Field-Of $Sid 'cols')x$(Field-Of $Sid 'rows')" }
function NRun { @(Sessions-Sorted | Where-Object { $_.state -eq "running" }).Count }
function Running-Ids { (@(Sessions-Sorted | Where-Object { $_.state -eq "running" } | ForEach-Object { $_.id } | Sort-Object) -join ' ') }
function All-One {
    $r = @(Sessions-Sorted | Where-Object { $_.state -eq "running" })
    $r.Count -gt 0 -and @($r | Where-Object { $_.attached -ne 1 }).Count -eq 0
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

function Body-Lines([string]$File) {
    if (-not (Test-Path -LiteralPath $File)) { return @() }
    try {
        $fs = [IO.File]::Open($File, "Open", "Read", "ReadWrite, Delete")
        try {
            $txt = (New-Object IO.StreamReader $fs, ([Text.Encoding]::UTF8)).ReadToEnd()
            @($txt -split "`r?`n" | Where-Object { $_ -and -not $_.StartsWith("#") })
        } finally { $fs.Dispose() }
    } catch { @() }
}
function Tabs-Of([string]$File) { (Body-Lines $File).Count }
function Rows4([string]$File) {
    (@(Body-Lines $File | ForEach-Object { $c = $_ -split "`t"; ($c[0..3] -join "`t") } | Sort-Object) -join "`n")
}
function Rows-Cols([string]$File, [int[]]$Indices) {
    (@(Body-Lines $File | ForEach-Object { $c = $_ -split "`t"; (@($Indices | ForEach-Object { if ($_ -lt $c.Count) { $c[$_] } else { "" } }) -join "`t") }) -join "`n")
}
function Sess-Of([string]$File) {
    (@(Body-Lines $File | ForEach-Object { $c = $_ -split "`t"; if ($c.Count -ge 13 -and $c[12]) { $c[12] } } | Sort-Object) -join ' ')
}
function Row-Field([string]$Id, [int]$Col1, [string]$File = "") {
    if (-not $File) { $File = $WTSV }
    foreach ($l in (Body-Lines $File)) {
        $c = $l -split "`t"
        if ($c.Count -ge $Col1 -and $c[0] -eq $Id) { return $c[$Col1 - 1] }
    }
    ""
}
function Win-Ids {
    (@(Body-Lines $WTSV | ForEach-Object { ($_ -split "`t")[0] } | Where-Object { $_ }) -join ' ')
}
function Win-Line([string]$File) {
    if (-not (Test-Path -LiteralPath $File)) { return "" }
    try {
        $fs = [IO.File]::Open($File, "Open", "Read", "ReadWrite, Delete")
        try {
            $txt = (New-Object IO.StreamReader $fs, ([Text.Encoding]::UTF8)).ReadToEnd()
            $m = @($txt -split "`r?`n" | Where-Object { $_.StartsWith("#windows ") } | Select-Object -First 1)
            if ($m.Count) { $m[0] } else { "" }
        } finally { $fs.Dispose() }
    } catch { "" }
}
function Has-Line([string]$File, [string]$Exact) {
    if (-not (Test-Path -LiteralPath $File)) { return $false }
    try {
        $fs = [IO.File]::Open($File, "Open", "Read", "ReadWrite, Delete")
        try {
            $txt = (New-Object IO.StreamReader $fs, ([Text.Encoding]::UTF8)).ReadToEnd()
            @($txt -split "`r?`n" | Where-Object { $_ -ceq $Exact }).Count -gt 0
        } finally { $fs.Dispose() }
    } catch { $false }
}
function Prev-Hash {
    $file = "$T\previous.tsv"
    if (-not (Test-Path -LiteralPath $file)) { return "absent" }
    (Get-FileHash -LiteralPath $file -Algorithm SHA256).Hash
}
function Esc-Tsv([string]$Text) { $Text -replace '\\', '\\' }
function Closed-In([string]$Folder) {
    $want = Esc-Tsv $Folder
    @(Body-Lines "$T\closed.tsv" | Where-Object { $c = $_ -split "`t"; $c.Count -ge 2 -and ($c[1] -ieq $want -or $c[1] -ieq $Folder) }).Count
}

function Is-OurGui([int]$PidVal) {
    if ($PidVal -le 0 -or $PidVal -eq $PID) { return $false }
    $pr = $null
    try {
        $pr = Get-Process -Id $PidVal -ErrorAction Stop
        $null = $pr.Handle
        if ($pr.HasExited) { return $false }
        if ($pr.StartTime -lt $script:RunStart) { return $false }
        $pr.MainModule.FileName -ieq $Exe
    } catch { $false } finally { if ($pr) { $pr.Dispose() } }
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
    foreach ($wp in @(Get-CimInstance Win32_Process | Where-Object { $_.ExecutablePath -and (Test-Under $_.ExecutablePath $W) })) {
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
function Gui-Pids {
    $pids = @([QuietWin]::ListPids((Quiet-Desktop)) | Where-Object { Is-OurGui $_ } | Sort-Object -Unique)
    foreach ($id in $pids) { Track-Pid $id $script:RunStart $Exe }
    $pids
}
function Owned-Alive {
    Track-RunProcs
    $alive = New-Object System.Collections.Generic.List[int]
    foreach ($pr in $script:OwnedByPid.Values) {
        try { if (-not $pr.HasExited) { [void]$alive.Add($pr.Id) } } catch {}
    }
    @($alive)
}
function Gone([int]$PidVal) {
    if ($PidVal -le 0) { return $true }
    if ($script:OwnedByPid.ContainsKey($PidVal)) {
        try { return $script:OwnedByPid[$PidVal].HasExited } catch { return $true }
    }
    $pr = Get-Process -Id $PidVal -ErrorAction SilentlyContinue
    if (-not $pr) { return $true }
    try { $pr.HasExited } finally { $pr.Dispose() }
}
function Wait-For([int]$Sec, [scriptblock]$Cond) {
    $end = (Get-Date).AddSeconds($Sec)
    while ((Get-Date) -lt $end) {
        if (& $Cond) { return $true }
        Start-Sleep -Milliseconds 200
    }
    [bool](& $Cond)
}
function New-GuiPid([int[]]$Known) {
    $found = @(Gui-Pids | Where-Object { $Known -notcontains $_ })
    if ($found.Count) { [int]$found[0] } else { 0 }
}
function Close-Win([int]$PidVal) {
    [void][QuietWin]::CloseWin((Quiet-Desktop), $PidVal)
    Wait-For 15 { Gone $PidVal }
}
function Stop-Pids([int[]]$Pids) {
    foreach ($id in @($Pids | Sort-Object -Unique)) {
        if ($id -le 0 -or $id -eq $PID) { continue }
        if (-not $script:OwnedByPid.ContainsKey($id)) { Track-Pid $id $script:RunStart "$W\" }
        if ($script:OwnedByPid.ContainsKey($id)) {
            $pr = $script:OwnedByPid[$id]
            try { if (-not $pr.HasExited) { $pr.Kill() } } catch {}
        }
    }
    $ok = $true
    foreach ($id in @($Pids | Sort-Object -Unique)) {
        if ($id -gt 0 -and -not (Wait-For 10 { Gone $id })) { $ok = $false }
    }
    $ok
}
function Stop-Daemon {
    $st = Status-Obj
    if ($null -eq $st) { return $false }
    $d = if ($st.daemon_pid) { [int]$st.daemon_pid } else { 0 }
    if ($d -eq 0) { return $true }
    Track-Pid $d $script:RunStart "$W\"
    Capture-Children
    if ($script:OwnedByPid.ContainsKey($d)) {
        return (Stop-Pids @($d))
    }
    $false
}
function Teardown {
    Track-RunProcs
    $guis = @(Gui-Pids)
    foreach ($wp in @(Get-CimInstance Win32_Process | Where-Object { $_.ExecutablePath -and $_.ExecutablePath -ieq $Exe -and "$($_.CommandLine)" -notmatch '\bdaemon\b' })) {
        $wid = [int]$wp.ProcessId
        Track-Pid $wid $script:RunStart $Exe
        if ($script:OwnedByPid.ContainsKey($wid)) { $guis += $wid }
    }
    Capture-Children
    [void](Stop-Pids $guis)
    $dOk = Stop-Daemon
    Track-RunProcs
    Capture-Children
    foreach ($pr in @($script:OwnedByPid.Values)) {
        try { if (-not $pr.HasExited) { $pr.Kill() } } catch {}
    }
    foreach ($pr in @($script:OwnedByPid.Values)) {
        [void](Wait-For 5 { try { $pr.HasExited } catch { $true } })
    }
    Start-Sleep -Milliseconds 300
    $dOk
}
function Start-Win([string[]]$ArgsList = @(), [string]$Cwd = "", [hashtable]$ExtraEnv = @{}) {
    if (-not $Cwd) { $Cwd = $R }
    $savedEnv = @{}
    foreach ($k in $ExtraEnv.Keys) {
        $savedEnv[$k] = [Environment]::GetEnvironmentVariable($k)
        [Environment]::SetEnvironmentVariable($k, [string]$ExtraEnv[$k])
    }
    try {
        $pr = Start-Quiet (@($Exe) + (Engine-Args) + $ArgsList) $Cwd
    } finally {
        foreach ($k in $savedEnv.Keys) { [Environment]::SetEnvironmentVariable($k, $savedEnv[$k]) }
    }
    $script:Gui = $pr
    Track-Proc $pr
    $drawn = Wait-For 15 { (Gui-Pids) -contains $pr.Id }
    if (-not $drawn) { Write-Host "DIAG Start-Win: pid $($pr.Id) did not appear drawn on $(Quiet-Desktop)" }
    Start-Sleep 2
    [void](Daemon-Pid)
    Capture-Children
    [int]$pr.Id
}

function Send-Quiet([scriptblock]$Do) {
    try { & $Do } catch {
        $script:Aborted = $true
        Bad "keys" "$_"
        [void](Teardown)
        Total "windows (Windows)" -Stopped
        exit 2
    }
}
function K([int]$PidVal, [string[]]$Chords) {
    Send-Quiet { foreach ($c in $Chords) { Quiet-Chord $PidVal $c 500 } }
}
function Pal([int]$PidVal, [string]$Filter) {
    Send-Quiet {
        Quiet-Chord $PidVal "ctrl+shift+p" 400
        Quiet-Type $PidVal $Filter 300
        Quiet-Chord $PidVal "enter" 600
    }
}
function Mem-Of([int]$PidVal) {
    $pr = Get-Process -Id $PidVal -ErrorAction SilentlyContinue
    if (-not $pr) { return $null }
    [pscustomobject]@{
        ws = [Math]::Round($pr.WorkingSet64 / 1MB, 1)
        priv = [Math]::Round($pr.PrivateMemorySize64 / 1MB, 1)
    }
}

$COLS12 = "name, folder, program, args (U+001F-separated), Claude Code session id, active, custom name, claude's arguments (U+001F-separated), host, remote session, tailnet address"
function Hdr([string]$Name, [int]$N) { "# haetty tabs `"$Name`": $N tab(s). Columns: $COLS12, pane (0 or 1)" }
function WHdr([string]$Name, [int]$N) { "# haetty tabs `"last/$Name`": $N tab(s). Columns: $COLS12, pane (0 to 3), session" }
function RHdr([int]$N) { "# haetty windows `"last`": $N window(s). Columns: id, process id, x, y (outer position from the monitor's top-left, physical px; empty = unknown), columns, rows, width, height (inner size, physical px), monitor, scale, maximized, closed (ms since 1970; 0 = not closed), ended (1 = ended without the person closing it)" }
function Fixture-One([string]$WinRow) {
    Remove-Item -Recurse -Force $T -ErrorAction SilentlyContinue
    New-Item -ItemType Directory -Force "$T\last" | Out-Null
    $er = Esc-Tsv $R; $etp = Esc-Tsv $TP
    Write-Lf $LASTF ((Hdr "last" 1) + "`n#windows w1`n" + (@("tab", $er, $etp, "", "", "1", "0", "", "", "", "", "0") -join "`t") + "`n")
    Write-Lf $W1F ((WHdr "w1" 1) + "`n" + (@("tab", $er, $etp, "", "", "1", "0", "", "", "", "", "0", "") -join "`t") + "`n")
    Write-Lf $WTSV ((RHdr 1) + "`n$WinRow`n")
}
function Rows-Live {
    $live = @(Gui-Pids)
    $p1 = Row-Field "w1" 2; $p2 = Row-Field "w2" 2
    ($p1 -match '^\d+$') -and ($p2 -match '^\d+$') -and ($p1 -ne $p2) -and ($live -contains [int]$p1) -and ($live -contains [int]$p2)
}
function Mirror-Is-W1 {
    ((Win-Line $LASTF) -eq "#windows w1,w2") -and ((Rows-Cols $LASTF (0..11)) -eq (Rows-Cols $W1F (0..11)))
}

try {
    $g1 = Start-Win @("--cols", "100", "--rows", "26")
    K $g1 @("ctrl+shift+1", "ctrl+shift+2")
    [void](Wait-For 10 { (Tabs-Of $W1F) -eq 3 -and (NRun) -eq 3 })
    if ((Tabs-Of $W1F) -eq 3 -and (NRun) -eq 3) { Ok "(1) setup: window w1 with 3 tabs, saved in last/w1.tsv" } else { Bad "(1) setup" "$(Tabs-Of $W1F) rows in w1.tsv, $(NRun) sessions" }

    $activeRow = @(Body-Lines $W1F | Where-Object { ($_ -split "`t")[5] -eq "1" } | Select-Object -First 1)
    $moved4 = if ($activeRow.Count) { (($activeRow[0] -split "`t")[0..3] -join "`t") } else { "" }
    $col13 = if ($activeRow.Count -and ($activeRow[0] -split "`t").Count -ge 13) { ($activeRow[0] -split "`t")[12] } else { "" }
    $ms = if ($col13) { $col13 } else { Sid-At 3 }
    $g0 = if ($ms) { Grid-Of $ms } else { "" }

    Pal $g1 "move tab to new window"
    [void](Wait-For 15 { (Gui-Pids).Count -eq 2 })
    $g2 = New-GuiPid @($g1)
    if ($g2 -gt 0 -and $g2 -ne $g1) { Ok "(1) Move tab to new window: a second window (pid $g2, the first $g1)" } else { Bad "(1) move" "$((Gui-Pids).Count) windows: $((Gui-Pids) -join ' ')" }

    [void](Wait-For 10 { (Tabs-Of $W2F) -eq 1 -and (Tabs-Of $W1F) -eq 2 })
    if ((Tabs-Of $W1F) -eq 2 -and (Tabs-Of $W2F) -eq 1 -and $moved4 -and (Rows4 $W2F) -eq $moved4) {
        Ok "(1) last/w1.tsv 2 rows, last/w2.tsv 1 row: the moved tab (name, folder, program, args as in w1.tsv before)"
    } else {
        Bad "(1) tab files" "w1 $(Tabs-Of $W1F), w2 $(Tabs-Of $W2F): '$(Rows4 $W2F)' vs '$moved4'"
    }

    [void](Wait-For 10 { (Row-Field "w1" 2) -eq "$g1" -and (Row-Field "w2" 2) -eq "$g2" })
    if ((Win-Ids) -eq "w1 w2" -and (Row-Field "w1" 2) -eq "$g1" -and (Row-Field "w2" 2) -eq "$g2") {
        Ok "(1) windows.tsv: rows w1, w2 with the two live pids"
    } else {
        Bad "(1) windows.tsv" "ids '$(Win-Ids)', pids $(Row-Field 'w1' 2)/$(Row-Field 'w2' 2) vs $g1/$g2"
    }

    [void](Wait-For 10 { Mirror-Is-W1 })
    if (Mirror-Is-W1) { Ok "(1) last.tsv: #windows w1,w2 and only w1's rows" } else { Bad "(1) mirror" "$(Win-Line $LASTF); $(Tabs-Of $LASTF) rows" }

    Start-Sleep 1
    if ($ms -and $g0 -match '^\d+x\d+$' -and (Grid-Of $ms) -eq $g0) { Ok "(1) the moved session keeps its grid ($g0)" } else { Bad "(1) moved grid" "ms='$ms' $g0 -> $(Grid-Of $ms)" }
    if ($ms -and (Sess-Of $W2F) -eq $ms) { Ok "(1) w2.tsv's session column names the moved session" } else { Bad "(1) w2 session" "'$(Sess-Of $W2F)' vs '$ms'" }

    K $g2 @("ctrl+shift+3")
    [void](Wait-For 10 { (Tabs-Of $W2F) -eq 2 })
    if ((Tabs-Of $W2F) -eq 2 -and (Tabs-Of $W1F) -eq 2) { Ok "(1) a new tab in w2: w2.tsv 2 rows, w1.tsv still 2" } else { Bad "(1) w2 tab" "w1 $(Tabs-Of $W1F), w2 $(Tabs-Of $W2F)" }

    $s2Ready = Wait-For 10 { ((Sess-Of $W2F) -split ' ' | Where-Object { $_ }).Count -eq 2 }
    $b1 = Sess-Of $W1F; $b2 = Sess-Of $W2F; $n0 = NRun; $r1Rows = Rows4 $W1F; $r2Rows = Rows4 $W2F
    Write-Host "INFO before the kill: w1 sessions $b1; w2 sessions $b2; $n0 sessions (w2 ready=$s2Ready)"

    $d1a = Daemon-Pid
    Capture-Children
    $killedGuis = Stop-Pids @($g1, $g2)
    [void](Start-Win)
    [void](Wait-For 20 { (Gui-Pids).Count -eq 2 -and (Rows-Live) })
    if ($killedGuis -and (Gui-Pids).Count -eq 2 -and (Win-Ids) -eq "w1 w2" -and (Rows-Live)) {
        Ok "(1a) GUIs killed, daemon alive, one start: two windows, windows.tsv w1, w2 with their pids"
    } else {
        Bad "(1a) restore" "killed=$killedGuis $((Gui-Pids).Count) windows ($((Gui-Pids) -join ' ')), ids '$(Win-Ids)', pids $(Row-Field 'w1' 2)/$(Row-Field 'w2' 2)"
    }
    [void](Wait-For 15 { $b1 -and $b2 -and (Sess-Of $W1F) -eq $b1 -and (Sess-Of $W2F) -eq $b2 })
    if ($b1 -and $b2 -and (Sess-Of $W1F) -eq $b1 -and (Sess-Of $W2F) -eq $b2) {
        Ok "(1a) each window's session column holds the same sessions as before"
    } else {
        Bad "(1a) sessions" "w1 '$(Sess-Of $W1F)' vs '$b1', w2 '$(Sess-Of $W2F)' vs '$b2'"
    }
    if ((NRun) -eq $n0 -and (All-One)) { Ok "(1a) $n0 sessions, none reopened, each attached once" } else { Bad "(1a) attach" "$(NRun) sessions" }

    $daemonDown = Teardown
    [void](Start-Win)
    [void](Wait-For 20 { (Gui-Pids).Count -eq 2 -and (Tabs-Of $W1F) -eq 2 -and (Tabs-Of $W2F) -eq 2 -and (NRun) -eq 4 })
    $d1b = Daemon-Pid
    if ($daemonDown -and $d1a -gt 0 -and $d1b -gt 0 -and $d1b -ne $d1a -and (Gui-Pids).Count -eq 2 -and (Rows4 $W1F) -eq $r1Rows -and (Rows4 $W2F) -eq $r2Rows) {
        Ok "(1b) GUIs and daemon stopped (daemon $d1a -> $d1b), one start: two windows, w1.tsv and w2.tsv rows as before"
    } else {
        Bad "(1b) restore" "daemonDown=$daemonDown d=$d1a->$d1b $((Gui-Pids).Count) windows; w1 $(Tabs-Of $W1F) w2 $(Tabs-Of $W2F)"
    }
    [void](Wait-For 10 { ((Sess-Of $W1F) -split ' ' | Where-Object { $_ }).Count -eq 2 -and ((Sess-Of $W2F) -split ' ' | Where-Object { $_ }).Count -eq 2 })
    $both = (@(((Sess-Of $W1F) -split ' ') + ((Sess-Of $W2F) -split ' ') | Where-Object { $_ } | Sort-Object) -join ' ')
    if ((NRun) -eq 4 -and $both -and $both -eq (Running-Ids) -and (All-One)) {
        Ok "(1b) sessions = rows: 4 sessions, each reopened once and attached once"
    } else {
        Bad "(1b) sessions" "$(NRun) running; rows '$both' vs '$(Running-Ids)'"
    }
    if ((Win-Line "$T\previous.tsv") -eq "#windows w1,w2") { Ok "(1b) previous.tsv has #windows w1,w2" } else { Bad "(1b) previous" "'$(Win-Line "$T\previous.tsv")'" }
    [void](Teardown)
    Remove-Item -Recurse -Force $T -ErrorAction SilentlyContinue

    $g1 = Start-Win @("--cols", "100", "--rows", "26")
    K $g1 @("ctrl+shift+1")
    $twoUp = Wait-For 10 { (NRun) -eq 2 }
    $s1 = Sid-At 1; $s2 = Sid-At 2
    $g2 = Start-Win @("gui") $R @{ HAETTY_ATTACH = $s1 }
    [void](Wait-For 10 { (Row-Field "w2" 2) -eq "$g2" -and (Field-Of $s1 "attached") -eq "2" })
    if ($twoUp -and $s1 -and $s2 -and (Row-Field "w2" 2) -eq "$g2" -and (Field-Of $s1 "attached") -eq "2") {
        Ok "(2) a window started with HAETTY_ATTACH=S1 joins as w2 and shows S1 (attached 2)"
    } else {
        Bad "(2) join" "twoUp=$twoUp s1='$s1' s2='$s2' w2 pid '$(Row-Field 'w2' 2)' vs $g2, S1 attached $(Field-Of $s1 'attached')"
    }
    K $g2 @("ctrl+shift+2")
    [void](Wait-For 10 { (NRun) -eq 3 })
    $s3 = Sid-At 3
    if ($s3) { Ok "(2) a new tab in w2 (S3)" } else { Bad "(2) S3" "$(NRun) sessions" }
    $w2Closed = Close-Win $g2
    [void](Wait-For 10 { (Field-Of $s1 "attached") -eq "1" })
    if ($w2Closed -and (Gone $g2) -and (Field-Of $s1 "state") -eq "running" -and (Field-Of $s1 "attached") -eq "1") {
        Ok "(2) w2 closed (WM_CLOSE): S1 keeps running, attached 1"
    } else {
        Bad "(2) shared" "w2Closed=$w2Closed gone=$(Gone $g2); S1 $(Field-Of $s1 'state') attached $(Field-Of $s1 'attached')"
    }
    [void](Wait-For 10 { $null -ne (Status-Obj) -and (Field-Of $s3 "state") -ne "running" })
    if ($null -ne (Status-Obj) -and $s3 -and (Field-Of $s3 "state") -ne "running") { Ok "(2) S3, shown only in w2, was closed" } else { Bad "(2) S3 kept" "$(Field-Of $s3 'state')" }
    if (-not (Gone $g1) -and (Gui-Pids).Count -eq 1) { Ok "(2) w1 still runs" } else { Bad "(2) w1" "$((Gui-Pids).Count) windows" }
    $c2 = Row-Field "w2" 12
    if ($c2 -and $c2 -ne "0") { Ok "(2) windows.tsv: w2 closed ($c2)" } else { Bad "(2) closed column" "'$c2'" }
    $r1Keep = Rows-Cols $W1F (0..3)
    $w1Closed = Close-Win $g1
    [void](Wait-For 10 { $null -ne (Status-Obj) -and (Field-Of $s1 "state") -ne "running" -and (Field-Of $s2 "state") -ne "running" })
    if ($w1Closed -and $null -ne (Status-Obj) -and $s1 -and $s2 -and (Field-Of $s1 "state") -ne "running" -and (Field-Of $s2 "state") -ne "running") {
        Ok "(2) the last window's close ends S1 and S2"
    } else {
        Bad "(2) last close" "w1Closed=$w1Closed S1 $(Field-Of $s1 'state'), S2 $(Field-Of $s2 'state')"
    }
    if ((Rows-Cols $LASTF (0..3)) -eq $r1Keep -and (Tabs-Of $LASTF) -eq 2) {
        Ok "(2) last.tsv still lists w1's 2 tabs"
    } else {
        Bad "(2) set kept" "$(Tabs-Of $LASTF) rows"
    }
    [void](Teardown)
    Remove-Item -Recurse -Force $T -ErrorAction SilentlyContinue

    $g1 = Start-Win @("--cols", "100", "--rows", "26")
    K $g1 @("ctrl+shift+1")
    [void](Wait-For 10 { (NRun) -eq 2 })
    $s1 = Sid-At 1
    $g2 = Start-Win @("gui") $R @{ HAETTY_ATTACH = $s1 }
    [void](Wait-For 10 { (Field-Of $s1 "attached") -eq "2" })
    K $g2 @("ctrl+shift+2")
    [void](Wait-For 10 { (NRun) -eq 3 })
    $s3 = Sid-At 3
    $shared = Field-Of $s1 "attached"
    K $g2 @("alt+1", "ctrl+shift+w")
    [void](Wait-For 10 { (Field-Of $s1 "attached") -eq "1" })
    if ($s1 -and $s3 -and $shared -eq "2" -and (Field-Of $s1 "state") -eq "running" -and (Field-Of $s1 "attached") -eq "1" -and -not (Gone $g1) -and -not (Gone $g2) -and (Field-Of $s3 "state") -eq "running") {
        Ok "(2b) one Ctrl+Shift+W on S1's tab in w2: S1 keeps running in w1 (attached 2 -> 1), w2 stays with S3"
    } else {
        Bad "(2b) shared tab" "S1 $(Field-Of $s1 'state') attached $shared -> $(Field-Of $s1 'attached'); S3 $(Field-Of $s3 'state'); gone w1=$(Gone $g1) w2=$(Gone $g2)"
    }
    if ((Tabs-Of "$T\closed.tsv") -eq 0) { Ok "(2b) the detached tab is not in the closed tabs" } else { Bad "(2b) closed.tsv" "$(Tabs-Of "$T\closed.tsv") rows" }
    K $g2 @("ctrl+shift+w")
    Start-Sleep 4
    if ((Field-Of $s3 "state") -eq "running" -and -not (Gone $g2)) { Ok "(2b) S3, shown only in w2: one Ctrl+Shift+W still only asks" } else { Bad "(2b) asks" "S3 $(Field-Of $s3 'state')" }
    K $g2 @("ctrl+shift+w")
    Send-Quiet { try { Quiet-Chord $g2 "ctrl+shift+w" 500 } catch { if (-not (Wait-For 5 { Gone $g2 })) { throw } } }
    [void](Wait-For 10 { (Gone $g2) -and (Field-Of $s3 "state") -ne "running" })
    if ((Gone $g2) -and $null -ne (Status-Obj) -and (Field-Of $s3 "state") -ne "running" -and (Field-Of $s1 "state") -eq "running") { Ok "(2b) a second press ends S3 and closes w2; S1 still runs" } else { Bad "(2b) ends" "w2 gone=$(Gone $g2) S3 $(Field-Of $s3 'state') S1 $(Field-Of $s1 'state')" }
    [void](Teardown)

    Fixture-One (@("w1", "0", "30000", "25000", "0", "0", "800", "600", "HDMI-9", "1", "0", "0", "0") -join "`t")
    $g1 = Start-Win
    $gm = [QuietWin]::Geom((Quiet-Desktop), $g1)
    $realMon = [QuietWin]::MonitorName((Quiet-Desktop), $g1)
    if ($gm) {
        Write-Host "INFO (3) window at $($gm[0]),$($gm[1]) inner $($gm[2])x$($gm[3]) outer $($gm[5])x$($gm[6]) mon '$realMon' ($($gm[7]),$($gm[8]) $($gm[9])x$($gm[10]))"
        if ($gm[0] -ge ($gm[7] - 8) -and $gm[1] -ge $gm[8] -and ($gm[0] + $gm[2]) -le ($gm[7] + $gm[9]) -and ($gm[1] + $gm[3]) -le ($gm[8] + $gm[10])) {
            Ok "(3) saved on missing monitor HDMI-9 at 30000,25000: the window is inside the monitor"
        } else {
            Bad "(3) placement" "$($gm -join ',')"
        }
    } else {
        Bad "(3) placement" "no drawn window for pid $g1"
    }
    [void](Close-Win $g1)
    $mon = Row-Field "w1" 9
    $monWant = Esc-Tsv $realMon
    if ($mon -and $mon -ne "HDMI-9" -and $realMon -and ($mon -ieq $monWant -or $mon -ieq $realMon)) {
        Ok "(3) after the save its row names the real monitor ($mon)"
    } else {
        Bad "(3) monitor" "'$mon' vs real '$realMon'"
    }

    $g1 = Start-Win
    $gm0 = [QuietWin]::Geom((Quiet-Desktop), $g1)
    if ($gm0) {
        $mx = $gm0[7]; $my = $gm0[8]
        [void][QuietWin]::MoveSize((Quiet-Desktop), $g1, ($mx + 220), ($my + 140), 900, 600)
        [void](Wait-For 6 { (Row-Field "w1" 3) -eq "220" -and (Row-Field "w1" 4) -eq "140" })
        Start-Sleep -Milliseconds 1500
        $gm1 = [QuietWin]::Geom((Quiet-Desktop), $g1)
        if ("$(Row-Field 'w1' 3),$(Row-Field 'w1' 4)" -eq "220,140") {
            Ok "(4) moved to 220,140: windows.tsv x, y = 220, 140"
        } else {
            Bad "(4) position" "row $(Row-Field 'w1' 3),$(Row-Field 'w1' 4)"
        }
        $sw = Row-Field "w1" 7; $sh = Row-Field "w1" 8
        if ($gm1 -and ("${sw}x$sh" -eq "900x600" -or ("${sw}x$sh" -eq "$($gm1[2])x$($gm1[3])" -and $sw -ne "0"))) {
            Ok "(4) sized to 900x600: windows.tsv width, height = ${sw}x$sh"
        } else {
            Bad "(4) size" "row ${sw}x$sh"
        }
        [void](Close-Win $g1)
        $g1 = Start-Win
        $gm2 = [QuietWin]::Geom((Quiet-Desktop), $g1)
        if ($gm2) {
            $rx = $gm2[0] - $gm2[7]; $ry = $gm2[1] - $gm2[8]
            Write-Host "INFO (4) after restart: rel $rx,$ry inner $($gm2[2])x$($gm2[3])"
            if ("$rx,$ry" -eq "220,140") { Ok "(4) restarted (no --cols/--rows): position 220,140 again" } else { Bad "(4) restored position" "$rx,$ry" }
            if ("$($gm2[2])x$($gm2[3])" -eq "${sw}x$sh") { Ok "(4) restarted: the same size ${sw}x$sh" } else { Bad "(4) restored size" "$($gm2[2])x$($gm2[3]) vs ${sw}x$sh" }
        } else {
            Bad "(4) restored position" "no drawn window for pid $g1"
            Bad "(4) restored size" "no drawn window for pid $g1"
        }
    } else {
        Bad "(4) position" "no drawn window for pid $g1"
        Bad "(4) size" "no drawn window for pid $g1"
        Bad "(4) restored position" "skipped (no initial window)"
        Bad "(4) restored size" "skipped (no initial window)"
    }
    [void](Teardown)
    Remove-Item -Recurse -Force $T -ErrorAction SilentlyContinue

    $g1 = Start-Win @("--cols", "100", "--rows", "26")
    K $g1 @("ctrl+shift+1", "ctrl+shift+2")
    $threeUp = Wait-For 10 { (NRun) -eq 3 }
    Start-Sleep 3
    $m1 = Mem-Of $g1
    Pal $g1 "move tab to new window"
    [void](Wait-For 15 { (Gui-Pids).Count -eq 2 })
    $g2 = New-GuiPid @($g1)
    Start-Sleep 3
    $m2 = Mem-Of $g2
    Pal $g1 "move tab to new window"
    [void](Wait-For 15 { (Gui-Pids).Count -eq 3 })
    $g3 = New-GuiPid @($g1, $g2)
    Start-Sleep 3
    $m3 = Mem-Of $g3
    if ($m1 -and $m2 -and $m3) {
        Write-Host "INFO memory: w1 WS $($m1.ws) MB priv $($m1.priv) MB; w2 WS $($m2.ws) MB priv $($m2.priv) MB; w3 WS $($m3.ws) MB priv $($m3.priv) MB"
    }
    if ($threeUp -and $m1 -and $m2 -and $m3 -and $m1.ws -gt 0 -and $m1.priv -gt 0 -and $m2.ws -gt 0 -and $m2.priv -gt 0 -and $m3.ws -gt 0 -and $m3.priv -gt 0) {
        Ok "(5) working set and private bytes read for each of the three window processes"
    } else {
        Bad "(5) memory" "threeUp=$threeUp pids $g1 $g2 $g3"
    }
    [void](Wait-For 10 { (Row-Field "w3" 2) -eq "$g3" })
    if ($g3 -gt 0 -and (Row-Field "w3" 2) -eq "$g3") { Ok "(5) the third window takes the id w3" } else { Bad "(5) w3" "ids '$(Win-Ids)'" }
    [void](Teardown)
    Remove-Item -Recurse -Force $T -ErrorAction SilentlyContinue

    $curScale = 1.0
    $sm = Select-String -Path "$W\gui.log" -Pattern 'at scale ([0-9.]+)' -ErrorAction SilentlyContinue | Select-Object -Last 1
    if ($sm) { $curScale = [double]$sm.Matches[0].Groups[1].Value }
    $savedScale = if ([Math]::Abs($curScale - 2.0) -lt 0.05) { "1" } else { "2" }
    Fixture-One (@("w1", "0", "", "", "100", "30", "3000", "2000", "", $savedScale, "0", "0", "0") -join "`t")
    $g1 = Start-Win
    [void](Wait-For 10 { (NRun) -eq 1 })
    $s1 = Sid-At 1
    $gm6 = [QuietWin]::Geom((Quiet-Desktop), $g1)
    if ($s1 -and (Grid-Of $s1) -eq "100x30") {
        Ok "(6) saved at scale $savedScale, restored at scale ${curScale}: the grid in cells (100x30)"
    } else {
        Bad "(6) cells" "$(Grid-Of $s1)"
    }
    if ($gm6 -and $gm6[2] -gt 0 -and $gm6[2] -lt 3000) {
        Ok "(6) the window is not 3000 px wide ($($gm6[2])x$($gm6[3]))"
    } else {
        Bad "(6) pixels" $(if ($gm6) { "$($gm6[2])x$($gm6[3])" } else { "no drawn window" })
    }
    [void](Teardown)
    Remove-Item -Recurse -Force $T -ErrorAction SilentlyContinue

    $layout = "cols=0,0.5,1 rows=0,1 cells=0,0,1,1;1,0,2,1 focus=1"
    New-Item -ItemType Directory -Force $T | Out-Null
    $er = Esc-Tsv $R; $etp = Esc-Tsv $TP
    $oldLines = @(
        (Hdr "last" 2)
        "#layout $layout"
        (@("left", $er, $etp, "left", "", "0", "0", "", "", "", "", "0") -join "`t")
        (@("right", $er, $etp, "right", "", "1", "0", "", "", "", "", "1") -join "`t")
    ) -join "`n"
    Write-Lf $LASTF ($oldLines + "`n")
    $oldCols = Rows-Cols $LASTF @(1, 2, 3, 11)
    $g1 = Start-Win @("--cols", "200", "--rows", "30")
    [void](Wait-For 10 { (NRun) -eq 2 })
    $colList = @(Sessions-Sorted | Where-Object { $_.state -eq "running" } | ForEach-Object { [int]$_.cols } | Sort-Object)
    Write-Host "INFO (7) the two sessions: $($colList -join ' and ') columns"
    if ((NRun) -eq 2 -and (Gui-Pids).Count -eq 1 -and $colList.Count -eq 2 -and $colList[0] -ge 60 -and ($colList[1] - $colList[0]) -le 1) {
        Ok "(7) an old last.tsv (MV1, #layout, panes 0 and 1): one window, its split restored ($($colList[0]) and $($colList[1]) cols)"
    } else {
        Bad "(7) split" "$(NRun) sessions, $((Gui-Pids).Count) windows, cols '$($colList -join ',')'"
    }
    [void](Wait-For 10 { (Tabs-Of $W1F) -eq 2 })
    if ((Rows-Cols $W1F @(1, 2, 3, 11)) -eq $oldCols -and (Has-Line $W1F "#layout $layout")) {
        Ok "(7) last/w1.tsv: the same rows and the layout"
    } else {
        Bad "(7) w1.tsv" "rows/layout mismatch"
    }
    if ((Win-Line $LASTF) -eq "#windows w1" -and (Has-Line $LASTF "#layout $layout")) {
        Ok "(7) last.tsv: #windows w1 and the #layout line"
    } else {
        Bad "(7) mirror" "$(Win-Line $LASTF)"
    }

    $pm0 = Prev-Hash; $bSess = @((Sess-Of $W1F) -split ' ' | Where-Object { $_ })
    $g2 = Start-Win @() $R2
    [void](Wait-For 10 { (Row-Field "w2" 2) -eq "$g2" -and (Tabs-Of $W2F) -eq 1 })
    $w2Folder = (Rows-Cols $W2F @(1)).Trim()
    $er2 = Esc-Tsv $R2
    if ((Gui-Pids).Count -eq 2 -and (Row-Field "w2" 2) -eq "$g2" -and (Tabs-Of $W2F) -eq 1 -and ($w2Folder -ieq $er2 -or $w2Folder -ieq $R2)) {
        Ok "(8) haetty started while w1 runs: a second window w2 with one fresh tab"
    } else {
        Bad "(8) join" "$((Gui-Pids).Count) windows, w2 pid '$(Row-Field 'w2' 2)' vs $g2, folder '$w2Folder'"
    }
    if ((Prev-Hash) -eq $pm0) { Ok "(8) previous.tsv unchanged (no rotation)" } else { Bad "(8) rotation" "previous.tsv changed" }
    $allAtt1 = $bSess.Count -gt 0 -and @($bSess | Where-Object { (Field-Of $_ "attached") -ne "1" }).Count -eq 0
    if ($allAtt1 -and (NRun) -eq 3) { Ok "(8) every w1 session still attached once; 3 sessions" } else { Bad "(8) attach" "$(NRun) sessions" }

    [void][QuietWin]::CloseWin((Quiet-Desktop), $g2)
    [void][QuietWin]::CloseWin((Quiet-Desktop), $g1)
    $bothGone = Wait-For 15 { (Gone $g2) -and (Gone $g1) }
    Write-Host "INFO (9) closed: w1 at $(Row-Field 'w1' 12), w2 at $(Row-Field 'w2' 12) (bothGone=$bothGone)"
    [void](Start-Win)
    [void](Wait-For 20 { (Gui-Pids).Count -eq 2 -and (Rows-Live) })
    if ($bothGone -and (Gui-Pids).Count -eq 2 -and (Win-Ids) -eq "w1 w2" -and (Rows-Live)) {
        Ok "(9) two windows closed within 1 s: both reopened"
    } else {
        Bad "(9) together" "bothGone=$bothGone $((Gui-Pids).Count) windows, ids '$(Win-Ids)'"
    }
    $g1 = [int](Row-Field "w1" 2); $g2 = [int](Row-Field "w2" 2)
    $g2Gone = if (Is-OurGui $g2) { Close-Win $g2 } else { $false }
    Start-Sleep 6
    $g1Gone = if (Is-OurGui $g1) { Close-Win $g1 } else { $false }
    $cc0 = Closed-In $R2
    $g1 = Start-Win
    Start-Sleep 5
    if ($g2Gone -and $g1Gone -and (Gui-Pids).Count -eq 1 -and (Win-Line $LASTF) -eq "#windows w1") {
        Ok "(9) w2 closed, w1 closed 6 s later: only w1 reopened"
    } else {
        Bad "(9) alone" "g2Gone=$g2Gone g1Gone=$g1Gone $((Gui-Pids).Count) windows, $(Win-Line $LASTF)"
    }
    if ((Closed-In $R2) -gt $cc0) { Ok "(9) w2's tab is in closed.tsv (Reopen a closed tab)" } else { Bad "(9) closed.tsv" "$cc0 -> $(Closed-In $R2)" }

    [void][QuietWin]::Maximize((Quiet-Desktop), $g1)
    $didMax = Wait-For 5 { $gmM = [QuietWin]::Geom((Quiet-Desktop), $g1); $gmM -and $gmM[4] -eq 1 }
    $maxClosed = Close-Win $g1
    if ($didMax -and $maxClosed -and (Row-Field "w1" 11) -eq "1") { Ok "(10) maximized and closed: windows.tsv maximized = 1" } else { Bad "(10) saved" "didMax=$didMax closed=$maxClosed maximized '$(Row-Field 'w1' 11)'" }
    $g1 = Start-Win
    [void](Wait-For 6 { $gmR = [QuietWin]::Geom((Quiet-Desktop), $g1); $gmR -and $gmR[4] -eq 1 })
    $gmMax = [QuietWin]::Geom((Quiet-Desktop), $g1)
    if ($gmMax -and $gmMax[4] -eq 1) { Ok "(10) restarted: the window is maximized again (IsZoomed)" } else { Bad "(10) restored" $(if ($gmMax) { "zoomed=$($gmMax[4])" } else { "no drawn window" }) }
} catch {
    Bad "script error" "$($_.InvocationInfo.ScriptName):$($_.InvocationInfo.ScriptLineNumber): $($_.Exception.Message)"
} finally {
    [void](Teardown)
    Start-Sleep -Milliseconds 500
    if (-not $script:Aborted) {
        $remProcs = @(Owned-Alive)
        $liveDaemon = Daemon-Pid
        if ($remProcs.Count -eq 0 -and $liveDaemon -eq 0) {
            Ok "no process of this run is left"
        } else {
            Bad "leftovers" "$($remProcs.Count) process(es), daemon $(if ($liveDaemon -lt 0) { 'unknown: haetty status could not be read' } else { $liveDaemon })"
        }
    }
    foreach ($pr in @($script:OwnedByPid.Values)) {
        try { $pr.Dispose() } catch {}
    }
}
Total "windows (Windows)"
exit (Get-HaettyFailed)
