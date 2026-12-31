param([Parameter(Mandatory = $true)][string]$Exe)
$ErrorActionPreference = "Continue"
$env:HAETTY_E2E_QUIET = "1"
$origExe = (Resolve-Path -LiteralPath $Exe).ProviderPath
. (Join-Path $PSScriptRoot "lib.ps1")

$script:RunStart = (Get-Date).AddSeconds(-2)
$script:Aborted = $false
$script:OwnedByPid = @{}

$W = New-HaettyRun "keypadrun" -NoDesktop
if (-not $W) { throw "keypad.ps1: no run folder (lib.ps1 failed)" }
$W = (Get-Item -LiteralPath $W).FullName
Copy-Item -LiteralPath $origExe "$W\bin\haetty.exe" -Force -ErrorAction Stop
$origHeadless = Join-Path (Split-Path $origExe) "haetty-headless.exe"
if (Test-Path -LiteralPath $origHeadless -PathType Leaf) {
    Copy-Item -LiteralPath $origHeadless "$W\bin\haetty-headless.exe" -Force -ErrorAction Stop
}
$Exe = "$W\bin\haetty.exe"
$KDir = "$W\k"
New-Item -ItemType Directory -Force $KDir | Out-Null
foreach ($k in "HAETTY_WINDOW", "HAETTY_ATTACH", "HAETTY_DUMP_FRAME") {
    Remove-Item "env:$k" -ErrorAction SilentlyContinue
}

if (-not ('QuietKeypad' -as [type])) {
    Add-Type -TypeDefinition @'
using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.Runtime.InteropServices;
using System.Threading;
public static class QuietKeypad {
  delegate bool EnumProc(IntPtr w, IntPtr l);
  [StructLayout(LayoutKind.Sequential)] struct RC { public int l; public int t; public int r; public int b; }
  [DllImport("kernel32.dll")] static extern uint GetCurrentThreadId();
  [DllImport("user32.dll")] static extern IntPtr GetThreadDesktop(uint tid);
  [DllImport("user32.dll", SetLastError = true, CharSet = CharSet.Unicode)] static extern IntPtr OpenDesktopW(string name, uint flags, bool inherit, uint access);
  [DllImport("user32.dll", SetLastError = true)] static extern bool SetThreadDesktop(IntPtr desk);
  [DllImport("user32.dll")] static extern bool CloseDesktop(IntPtr desk);
  [DllImport("user32.dll")] static extern bool EnumDesktopWindows(IntPtr desk, EnumProc f, IntPtr l);
  [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr w);
  [DllImport("user32.dll")] static extern bool GetClientRect(IntPtr w, out RC r);
  [DllImport("user32.dll")] static extern bool IsWindow(IntPtr w);
  [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr w, out uint pid);
  [DllImport("user32.dll", SetLastError = true)] static extern bool AttachThreadInput(uint a, uint b, bool on);
  [DllImport("user32.dll", SetLastError = true)] static extern bool SetKeyboardState(byte[] s);
  [DllImport("user32.dll")] static extern short GetKeyState(int vk);
  [DllImport("user32.dll", SetLastError = true)] static extern bool PostMessageW(IntPtr w, uint m, IntPtr wp, IntPtr lp);
  [DllImport("user32.dll", SetLastError = true)] static extern IntPtr SendMessageTimeoutW(IntPtr w, uint m, IntPtr wp, IntPtr lp, uint flags, uint ms, out IntPtr r);

  public static string LockState() { return ((GetKeyState(0x90) & 1) != 0 ? "1" : "0") + "/" + ((GetKeyState(0x14) & 1) != 0 ? "1" : "0"); }

  static bool Drawn(IntPtr w) { RC r; return IsWindowVisible(w) && GetClientRect(w, out r) && r.r >= 200 && r.b >= 100; }

  static bool Asked(IntPtr win, Stopwatch t, int limitMs, out long state) {
    IntPtr r; state = 0;
    long left = limitMs - t.ElapsedMilliseconds;
    if (left <= 0 || SendMessageTimeoutW(win, 0x129, IntPtr.Zero, IntPtr.Zero, 0, (uint)left, out r) == IntPtr.Zero) return false;
    state = r.ToInt64(); return true;
  }

  static string Taken(IntPtr win, uint m, int vk, long lp, int limitMs) {
    Stopwatch t = Stopwatch.StartNew(); long state;
    if (!Asked(win, t, limitMs, out state)) return IsWindow(win) ? "the window does not answer; the key was not sent" : "the window closed before the key";
    long want = (state & 1) ^ 1;
    if (!PostMessageW(win, m, new IntPtr(vk), new IntPtr(lp))) return "PostMessage error " + Marshal.GetLastWin32Error();
    if (!PostMessageW(win, 0x128, new IntPtr((1L << 16) | (want == 1 ? 1L : 2L)), IntPtr.Zero)) return "PostMessage error " + Marshal.GetLastWin32Error();
    while (Asked(win, t, limitMs, out state)) { if ((state & 1) == want) return ""; Thread.Sleep(2); }
    return IsWindow(win) ? "the window did not take the key within " + limitMs + " ms" : "the window closed on the key";
  }

  public static string SendNumpad(string desktop, int pid, int vk, int scanCode, bool numLock, int limitMs) {
    string res = "no answer";
    Thread t = new Thread(delegate() {
      IntPtr orig = GetThreadDesktop(GetCurrentThreadId());
      IntPtr d = OpenDesktopW(desktop, 0, false, 0x10000000);
      if (d == IntPtr.Zero) { res = "OpenDesktop error " + Marshal.GetLastWin32Error(); return; }
      try {
        if (!SetThreadDesktop(d)) { res = "SetThreadDesktop error " + Marshal.GetLastWin32Error(); return; }
        List<IntPtr> found = new List<IntPtr>();
        EnumDesktopWindows(d, delegate(IntPtr w, IntPtr l) {
          uint p; GetWindowThreadProcessId(w, out p);
          if (p == (uint)pid && Drawn(w)) found.Add(w);
          return true;
        }, IntPtr.Zero);
        if (found.Count != 1) { res = found.Count + " drawn windows of process " + pid + " on the quiet desktop"; return; }
        IntPtr win = found[0];
        uint owner; uint tid = GetWindowThreadProcessId(win, out owner);
        uint me = GetCurrentThreadId();
        if (!AttachThreadInput(me, tid, true)) { res = "AttachThreadInput error " + Marshal.GetLastWin32Error(); return; }
        try {
          byte[] ks = new byte[256];
          if (numLock) ks[0x90] = 0x01;
          if (!SetKeyboardState(ks)) { res = "SetKeyboardState error " + Marshal.GetLastWin32Error(); return; }
          long lpDown = 1L | ((long)scanCode << 16);
          string e = Taken(win, 0x100u, vk, lpDown, limitMs);
          if (e != "") { res = e; return; }
          long lpUp = lpDown | (1L << 30) | (1L << 31);
          e = Taken(win, 0x101u, vk, lpUp, limitMs);
          res = e;
        } finally {
          SetKeyboardState(new byte[256]);
          AttachThreadInput(me, tid, false);
        }
      } finally {
        if (orig != IntPtr.Zero) SetThreadDesktop(orig);
        CloseDesktop(d);
      }
    });
    t.IsBackground = true; t.Start(); t.Join();
    return res;
  }
}
'@
}

function Write-Lf([string]$Path, [string]$Text) {
    $parent = Split-Path -Parent $Path
    if ($parent) { New-Item -ItemType Directory -Force $parent | Out-Null }
    [IO.File]::WriteAllText($Path, ($Text -replace "`r`n", "`n"), (New-Object Text.UTF8Encoding $false))
}

$progSrc = @'
using System;
using System.Diagnostics;
using System.IO;
using System.Runtime.InteropServices;
using System.Text;
using System.Threading;
public static class KeypadProg {
  [DllImport("kernel32.dll")] static extern IntPtr GetStdHandle(int n);
  [DllImport("kernel32.dll")] static extern bool GetConsoleMode(IntPtr h, out uint m);
  [DllImport("kernel32.dll")] static extern bool SetConsoleMode(IntPtr h, uint m);
  [DllImport("kernel32.dll")] static extern bool SetConsoleOutputCP(uint cp);
  public static int Main(string[] args) {
    string dir = args[0];
    SetConsoleOutputCP(65001);
    IntPtr hOut = GetStdHandle(-11);
    uint om;
    if (GetConsoleMode(hOut, out om)) SetConsoleMode(hOut, om | 0x0004u);
    IntPtr hIn = GetStdHandle(-10);
    uint im;
    if (GetConsoleMode(hIn, out im)) SetConsoleMode(hIn, 0x0200u);
    Stream sout = Console.OpenStandardOutput();
    byte[] init = Encoding.ASCII.GetBytes("\x1b>\x1b[?1lKEYPAD READY\r\n");
    sout.Write(init, 0, init.Length);
    sout.Flush();
    File.WriteAllText(Path.Combine(dir, "ready"), "", new UTF8Encoding(false));
    string logPath = Path.Combine(dir, "keys.bin");
    object sync = new object();
    Thread reader = new Thread(delegate() {
      Stream sin = Console.OpenStandardInput();
      byte[] buf = new byte[4096];
      while (true) {
        int n;
        try { n = sin.Read(buf, 0, buf.Length); } catch (IOException) { break; }
        if (n <= 0) break;
        lock (sync) {
          using (FileStream fs = new FileStream(logPath, FileMode.Append, FileAccess.Write, FileShare.ReadWrite)) {
            fs.Write(buf, 0, n);
            fs.Flush();
          }
        }
      }
    });
    reader.IsBackground = true;
    reader.Start();
    bool app = false;
    Stopwatch sw = Stopwatch.StartNew();
    while (!File.Exists(Path.Combine(dir, "quit")) && sw.ElapsedMilliseconds < 120000) {
      if (!app && File.Exists(Path.Combine(dir, "app"))) {
        byte[] appSeq = Encoding.ASCII.GetBytes("\x1b=APPLICATION KEYPAD\r\n");
        sout.Write(appSeq, 0, appSeq.Length);
        sout.Flush();
        app = true;
        Thread.Sleep(300);
        File.WriteAllText(Path.Combine(dir, "app-on"), "", new UTF8Encoding(false));
      }
      Thread.Sleep(25);
    }
    byte[] reset = Encoding.ASCII.GetBytes("\x1b>");
    try { sout.Write(reset, 0, reset.Length); sout.Flush(); } catch (IOException) {}
    return 0;
  }
}
'@

$ps5 = Join-Path $env:SystemRoot "System32\WindowsPowerShell\v1.0\powershell.exe"
$ProgExe = "$W\bin\keypad-prog.exe"
Remove-Item -LiteralPath $ProgExe -Force -ErrorAction SilentlyContinue
Write-Lf "$W\keypad-prog.cs" $progSrc
& $ps5 -NoProfile -NonInteractive -Command "Add-Type -TypeDefinition ([IO.File]::ReadAllText('$W\keypad-prog.cs')) -OutputAssembly '$ProgExe' -OutputType ConsoleApplication" | Out-Null
if (-not (Test-Path -LiteralPath $ProgExe -PathType Leaf)) { throw "keypad.ps1: failed to compile keypad-prog.exe" }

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
function Status-Obj {
    $raw = Run-Haetty @("status", "--json") $null @{ HAETTY_LOG = "warn" }
    if (-not $raw) { return $null }
    try { $raw | ConvertFrom-Json } catch { $null }
}
function Daemon-Pid {
    $st = Status-Obj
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
function Wait-For([int]$Sec, [scriptblock]$Cond) {
    $end = (Get-Date).AddSeconds($Sec)
    while ((Get-Date) -lt $end) { if (& $Cond) { return $true }; Start-Sleep -Milliseconds 100 }
    [bool](& $Cond)
}
function Kill-Handle([int]$PidVal) {
    if ($PidVal -le 0 -or -not $script:OwnedByPid.ContainsKey($PidVal)) { return }
    $pr = $script:OwnedByPid[$PidVal]
    try { if (-not $pr.HasExited) { $pr.Kill() } } catch {}
    [void](Wait-For 10 { try { $pr.HasExited } catch { $true } })
}
function Teardown {
    try { Write-Lf "$KDir\quit" "" } catch {}
    Track-RunProcs
    Capture-Children
    foreach ($wp in @(Get-CimInstance Win32_Process | Where-Object { $_.ExecutablePath -and $_.ExecutablePath -ieq $Exe -and "$($_.CommandLine)" -notmatch '\bdaemon\b' })) {
        $wid = [int]$wp.ProcessId
        Track-Pid $wid $script:RunStart "$W\"
        Kill-Handle $wid
    }
    $d = Daemon-Pid
    Capture-Children
    if ($d -gt 0 -and $script:OwnedByPid.ContainsKey($d)) { Kill-Handle $d }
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

function Read-KeysBin {
    $file = "$KDir\keys.bin"
    if (-not (Test-Path -LiteralPath $file)) { return [byte[]]@() }
    try {
        $fs = [IO.File]::Open($file, "Open", "Read", "ReadWrite, Delete")
        try {
            $ms = New-Object IO.MemoryStream
            $fs.CopyTo($ms)
            $ms.ToArray()
        } finally { $fs.Dispose() }
    } catch { [byte[]]@() }
}
function Bytes-Hex([byte[]]$Data) {
    if (-not $Data -or $Data.Length -eq 0) { return "" }
    (@($Data | ForEach-Object { "{0:x2}" -f $_ }) -join ' ')
}
$script:LocksBefore = [QuietKeypad]::LockState()
$script:LocksChecked = $false
function Check-Locks {
    if ($script:LocksChecked) { return }
    $script:LocksChecked = $true
    $after = [QuietKeypad]::LockState()
    if ($after -eq $script:LocksBefore) {
        Ok "host Num Lock and Caps Lock state unchanged ($($script:LocksBefore) -> $after)"
    } else {
        Bad "lock keys changed" "$($script:LocksBefore) -> $after"
    }
}
function Send-NumpadKey([int]$PidVal, [int]$Vk, [int]$Scan, [bool]$NumLock) {
    $err = [QuietKeypad]::SendNumpad((Quiet-Desktop), $PidVal, $Vk, $Scan, $NumLock, $script:QuietLimitMs)
    if ($err) {
        $script:Aborted = $true
        Bad "keys" "quiet keypad: $err"
        Teardown
        Check-Locks
        Total "keypad (Windows)" -Stopped
        exit 2
    }
    Start-Sleep -Milliseconds 200
    try { Quiet-Type $PidVal "z" 50 } catch {
        $script:Aborted = $true
        Bad "keys" "$_"
        Teardown
        Check-Locks
        Total "keypad (Windows)" -Stopped
        exit 2
    }
}
function Check-Key([int]$PidVal, [string]$Mode, [string]$Name, [int]$Vk, [int]$Scan, [bool]$NumLock, [byte[]]$WantBytes) {
    $before = (Read-KeysBin).Length
    Send-NumpadKey $PidVal $Vk $Scan $NumLock
    [void](Wait-For 3 {
        $all = Read-KeysBin
        if ($all.Length -le $before) { return $false }
        for ($i = $before; $i -lt $all.Length; $i++) {
            if ($all[$i] -eq 0x7A) { return $true }
        }
        $false
    })
    $all = Read-KeysBin
    $slice = if ($all.Length -gt $before) { $all[$before..($all.Length - 1)] } else { [byte[]]@() }
    $lastZ = [Array]::LastIndexOf($slice, [byte]0x7A)
    if ($lastZ -lt 0) {
        Bad "$Mode $Name" "closing sentinel z did not arrive (got [$(Bytes-Hex $slice)])"
        return
    }
    $payload = if ($lastZ -gt 0) { $slice[0..($lastZ - 1)] } else { [byte[]]@() }
    $gotHex = Bytes-Hex $payload
    $wantHex = Bytes-Hex $WantBytes
    $gotShow = if ($gotHex) { $gotHex } else { "nothing" }
    $wantShow = if ($wantHex) { $wantHex } else { "nothing" }
    if ($gotHex -eq $wantHex) {
        Ok "$Mode ${Name}: [$gotShow]"
    } else {
        Bad "$Mode $Name" "got [$gotShow], want [$wantShow]"
    }
}

$esc = [byte]0x1B
$OffKeys = @(
    @{ Name = "KP_Down";   Vk = 0x28; Scan = 0x50; Want = [byte[]]@($esc, 0x5B, 0x42) }
    @{ Name = "KP_Up";     Vk = 0x26; Scan = 0x48; Want = [byte[]]@($esc, 0x5B, 0x41) }
    @{ Name = "KP_Left";   Vk = 0x25; Scan = 0x4B; Want = [byte[]]@($esc, 0x5B, 0x44) }
    @{ Name = "KP_Right";  Vk = 0x27; Scan = 0x4D; Want = [byte[]]@($esc, 0x5B, 0x43) }
    @{ Name = "KP_Home";   Vk = 0x24; Scan = 0x47; Want = [byte[]]@($esc, 0x5B, 0x48) }
    @{ Name = "KP_End";    Vk = 0x23; Scan = 0x4F; Want = [byte[]]@($esc, 0x5B, 0x46) }
    @{ Name = "KP_Prior";  Vk = 0x21; Scan = 0x49; Want = [byte[]]@($esc, 0x5B, 0x35, 0x7E) }
    @{ Name = "KP_Next";   Vk = 0x22; Scan = 0x51; Want = [byte[]]@($esc, 0x5B, 0x36, 0x7E) }
    @{ Name = "KP_Insert"; Vk = 0x2D; Scan = 0x52; Want = [byte[]]@($esc, 0x5B, 0x32, 0x7E) }
    @{ Name = "KP_Delete"; Vk = 0x2E; Scan = 0x53; Want = [byte[]]@($esc, 0x5B, 0x33, 0x7E) }
    @{ Name = "KP_Begin";  Vk = 0x0C; Scan = 0x4C; Want = [byte[]]@($esc, 0x5B, 0x45) }
)
$OnKeys = @(
    @{ Name = "KP_2";       Vk = 0x62; Scan = 0x50; Want = [byte[]]@(0x32) }
    @{ Name = "KP_8";       Vk = 0x68; Scan = 0x48; Want = [byte[]]@(0x38) }
    @{ Name = "KP_4";       Vk = 0x64; Scan = 0x4B; Want = [byte[]]@(0x34) }
    @{ Name = "KP_6";       Vk = 0x66; Scan = 0x4D; Want = [byte[]]@(0x36) }
    @{ Name = "KP_7";       Vk = 0x67; Scan = 0x47; Want = [byte[]]@(0x37) }
    @{ Name = "KP_1";       Vk = 0x61; Scan = 0x4F; Want = [byte[]]@(0x31) }
    @{ Name = "KP_9";       Vk = 0x69; Scan = 0x49; Want = [byte[]]@(0x39) }
    @{ Name = "KP_3";       Vk = 0x63; Scan = 0x51; Want = [byte[]]@(0x33) }
    @{ Name = "KP_0";       Vk = 0x60; Scan = 0x52; Want = [byte[]]@(0x30) }
    @{ Name = "KP_Decimal"; Vk = 0x6E; Scan = 0x53; Want = [byte[]]@(0x2E) }
    @{ Name = "KP_5";       Vk = 0x65; Scan = 0x4C; Want = [byte[]]@(0x35) }
)
$ImeKeys = @(
    @{ Name = "Backspace (VK_BACK)";            Vk = 0x08; Scan = 0x0E; Want = [byte[]]@(0x7F) }
    @{ Name = "Backspace (VK_PROCESSKEY)";      Vk = 0xE5; Scan = 0x0E; Want = [byte[]]@() }
    @{ Name = "Enter (VK_PROCESSKEY)";          Vk = 0xE5; Scan = 0x1C; Want = [byte[]]@() }
    @{ Name = "Tab (VK_PROCESSKEY)";            Vk = 0xE5; Scan = 0x0F; Want = [byte[]]@() }
    @{ Name = "Escape (VK_PROCESSKEY)";         Vk = 0xE5; Scan = 0x01; Want = [byte[]]@() }
    @{ Name = "a letter key (VK_PROCESSKEY)";   Vk = 0xE5; Scan = 0x13; Want = [byte[]]@() }
)

try {
    Write-Host "INFO keypad: posts non-extended numpad scan codes with per-thread VK_NUMLOCK state on the quiet desktop; hardware global Num Lock is never toggled"
    Write-Lf "$W\cfg\config" "sidebar = hide`n"
    $al = @($Exe, "--cols", "60", "--rows", "8", "--restore-tabs", "false", "--start-folder", "launch") + (Engine-Args) + @($ProgExe, $KDir)
    $pr = Start-Quiet $al $W
    $script:Gui = $pr
    Track-Proc $pr
    Quiet-Up $pr.Id
    [void](Wait-For 12 { Test-Path -LiteralPath "$KDir\ready" })
    [void](Daemon-Pid)
    Capture-Children
    if (Test-Path -LiteralPath "$KDir\ready") { Ok "the recording program runs in the tab" } else { Bad "start" "no $KDir\ready" }

    foreach ($k in $OffKeys) { Check-Key $pr.Id "numlock-off normal" $k.Name $k.Vk $k.Scan $false $k.Want }
    foreach ($k in $OnKeys)  { Check-Key $pr.Id "numlock-on normal"  $k.Name $k.Vk $k.Scan $true  $k.Want }
    foreach ($k in $ImeKeys) { Check-Key $pr.Id "taken by the IME"   $k.Name $k.Vk $k.Scan $false $k.Want }

    Write-Lf "$KDir\app" ""
    if (Wait-For 5 { Test-Path -LiteralPath "$KDir\app-on" }) { Ok "the program asked for the application keypad (ESC =)" } else { Bad "DECKPAM" "no $KDir\app-on" }

    foreach ($k in $OnKeys)  { Check-Key $pr.Id "numlock-on DECKPAM"  $k.Name $k.Vk $k.Scan $true  $k.Want }
    foreach ($k in $OffKeys) { Check-Key $pr.Id "numlock-off DECKPAM" $k.Name $k.Vk $k.Scan $false $k.Want }

    Write-Lf "$KDir\quit" ""
    Start-Sleep -Milliseconds 500
} catch {
    Bad "script error" "$($_.InvocationInfo.ScriptName):$($_.InvocationInfo.ScriptLineNumber): $($_.Exception.Message)"
} finally {
    Teardown
    Start-Sleep -Milliseconds 400
    Check-Locks
    if (-not $script:Aborted) {
        $remProcs = @(Owned-Alive)
        $liveDaemon = Daemon-Pid
        if ($remProcs.Count -eq 0 -and $liveDaemon -eq 0) { Ok "no process of this run is left" } else { Bad "leftovers" "$($remProcs.Count) process(es), daemon=$liveDaemon" }
    }
    foreach ($pr in @($script:OwnedByPid.Values)) {
        try { $pr.Dispose() } catch {}
    }
}
Total "keypad (Windows)"
exit (Get-HaettyFailed)
