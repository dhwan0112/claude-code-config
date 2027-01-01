Add-Type -TypeDefinition @"
using System;
using System.Runtime.InteropServices;
using System.Text;
public static class QuietDesk {
  [StructLayout(LayoutKind.Sequential, CharSet = CharSet.Unicode)] struct SI { public int cb; public string lpReserved; public string lpDesktop; public string lpTitle; public int dwX; public int dwY; public int dwXSize; public int dwYSize; public int dwXCountChars; public int dwYCountChars; public int dwFillAttribute; public int dwFlags; public short wShowWindow; public short cbReserved2; public IntPtr lpReserved2; public IntPtr hStdInput; public IntPtr hStdOutput; public IntPtr hStdError; }
  [StructLayout(LayoutKind.Sequential)] struct PI { public IntPtr hProcess; public IntPtr hThread; public int dwProcessId; public int dwThreadId; }
  [DllImport("kernel32.dll", SetLastError = true, CharSet = CharSet.Unicode)] static extern bool CreateProcessW(string app, StringBuilder cmd, IntPtr pa, IntPtr ta, bool inherit, uint flags, IntPtr env, string cwd, ref SI si, out PI pi);
  [DllImport("kernel32.dll")] static extern bool CloseHandle(IntPtr h);
  [DllImport("user32.dll", SetLastError = true, CharSet = CharSet.Unicode)] static extern IntPtr CreateDesktopW(string name, IntPtr device, IntPtr mode, uint flags, uint access, IntPtr sa);
  static IntPtr desk = IntPtr.Zero;
  public static int Start(string line, string cwd, string desktop, uint flags) {
    SI si = new SI(); si.cb = Marshal.SizeOf(typeof(SI));
    if (!string.IsNullOrEmpty(desktop)) {
      if (desk == IntPtr.Zero) desk = CreateDesktopW(desktop, IntPtr.Zero, IntPtr.Zero, 0, 0x10000000, IntPtr.Zero);
      if (desk == IntPtr.Zero) throw new System.ComponentModel.Win32Exception(Marshal.GetLastWin32Error());
      si.lpDesktop = "WinSta0\\" + desktop;
    }
    PI pi;
    if (!CreateProcessW(null, new StringBuilder(line), IntPtr.Zero, IntPtr.Zero, false, 0x400 | flags, IntPtr.Zero, cwd, ref si, out pi)) throw new System.ComponentModel.Win32Exception(Marshal.GetLastWin32Error());
    CloseHandle(pi.hThread); CloseHandle(pi.hProcess);
    return pi.dwProcessId;
  }
}
"@
function Quiet-Line([string[]]$Words) { ($Words | ForEach-Object { if ($_ -eq "" -or $_ -match '[\s"]') { '"' + ($_ -replace '"', '\"') + '"' } else { $_ } }) -join ' ' }
function Quiet-Desktop { "haetty-e2e-quiet-$PID" }
function Notices-Off([string[]]$Words) {
    $first = "$($Words | Select-Object -Skip 1 -First 1)"
    if ((Split-Path -Leaf $Words[0]) -notmatch '^haetty.*\.exe$' -or $first -eq "ssh" -or $Words -contains "--notifications") { return $Words }
    $head = if ($first -eq "gui") { 2 } else { 1 }
    @($Words | Select-Object -First $head) + @("--notifications", "false") + @($Words | Select-Object -Skip $head)
}
function Start-Quiet([string[]]$Words, [string]$Cwd) {
    $p = Get-Process -Id ([QuietDesk]::Start((Quiet-Line (Notices-Off $Words)), $Cwd, (Quiet-Desktop), 0)); [void]$p.Handle
    $script:QuietOwn[$p.Id] = $p
    Write-Host "INFO quiet: the window runs on the desktop $(Quiet-Desktop), never the one in use; the desktop in use gets no key or pointer input"
    $p
}
Add-Type -TypeDefinition @"
using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.Runtime.InteropServices;
using System.Text;
using System.Threading;
public static class QuietKeys {
  delegate bool EnumProc(IntPtr w, IntPtr l);
  [DllImport("user32.dll", SetLastError = true, CharSet = CharSet.Unicode)] static extern IntPtr OpenDesktopW(string name, uint flags, bool inherit, uint access);
  [DllImport("user32.dll", SetLastError = true)] static extern bool SetThreadDesktop(IntPtr desk);
  [DllImport("user32.dll")] static extern bool CloseDesktop(IntPtr desk);
  [DllImport("user32.dll")] static extern bool EnumDesktopWindows(IntPtr desk, EnumProc f, IntPtr l);
  [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr w);
  [StructLayout(LayoutKind.Sequential)] struct RC { public int l; public int t; public int r; public int b; }
  [DllImport("user32.dll")] static extern bool GetClientRect(IntPtr w, out RC r);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetWindowTextW(IntPtr w, StringBuilder s, int max);
  static bool Drawn(IntPtr w) { RC r; return IsWindowVisible(w) && GetClientRect(w, out r) && r.r >= 200 && r.b >= 100; }
  [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr w, out uint pid);
  [DllImport("kernel32.dll")] static extern uint GetCurrentThreadId();
  [DllImport("user32.dll", SetLastError = true)] static extern bool AttachThreadInput(uint a, uint b, bool on);
  [DllImport("user32.dll", SetLastError = true)] static extern bool SetKeyboardState(byte[] s);
  [DllImport("user32.dll", SetLastError = true)] static extern bool PostMessageW(IntPtr w, uint m, IntPtr wp, IntPtr lp);
  [DllImport("user32.dll", SetLastError = true)] static extern IntPtr SendMessageTimeoutW(IntPtr w, uint m, IntPtr wp, IntPtr lp, uint flags, uint ms, out IntPtr r);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern short VkKeyScanW(char c);
  [DllImport("user32.dll")] static extern uint MapVirtualKeyW(uint c, uint t);
  static bool Extended(int vk) { return vk >= 0x21 && vk <= 0x28 || vk == 0x2D || vk == 0x2E; }
  [DllImport("user32.dll")] static extern bool IsWindow(IntPtr w);
  [DllImport("kernel32.dll", SetLastError = true)] static extern IntPtr OpenThread(uint access, bool inherit, uint id);
  [DllImport("kernel32.dll", SetLastError = true)] static extern uint SuspendThread(IntPtr t);
  [DllImport("kernel32.dll")] static extern uint ResumeThread(IntPtr t);
  [DllImport("kernel32.dll", SetLastError = true)] static extern bool GetThreadContext(IntPtr t, IntPtr context);
  static string Stopped(IntPtr th) {
    IntPtr raw = Marshal.AllocHGlobal(2048);
    try {
      IntPtr c = new IntPtr((raw.ToInt64() + 15) & ~15L);
      for (int i = 0; i < 1232; i += 8) Marshal.WriteInt64(c, i, 0L);
      Marshal.WriteInt32(c, 0x30, 0x100001);
      for (int tries = 0; tries < 200; tries++) { if (GetThreadContext(th, c)) return ""; Thread.Sleep(1); }
      return "GetThreadContext error " + Marshal.GetLastWin32Error();
    } finally { Marshal.FreeHGlobal(raw); }
  }
  [DllImport("kernel32.dll")] static extern bool CloseHandle(IntPtr h);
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
  static IntPtr desk = IntPtr.Zero;
  static string deskName = "";
  static string Find(string desktop, int pid, out IntPtr win) {
    win = IntPtr.Zero;
    if (deskName != desktop) {
      IntPtr d = OpenDesktopW(desktop, 0, false, 0x10000000);
      if (d == IntPtr.Zero) return "OpenDesktop error " + Marshal.GetLastWin32Error();
      if (desk != IntPtr.Zero) CloseDesktop(desk);
      desk = d; deskName = desktop;
    }
    if (!SetThreadDesktop(desk)) return "SetThreadDesktop error " + Marshal.GetLastWin32Error();
    List<IntPtr> found = new List<IntPtr>();
    EnumDesktopWindows(desk, delegate(IntPtr w, IntPtr l) { uint p; GetWindowThreadProcessId(w, out p); if (p == (uint)pid && Drawn(w)) found.Add(w); return true; }, IntPtr.Zero);
    if (found.Count != 1) return found.Count + " drawn windows of process " + pid + " on the quiet desktop";
    win = found[0];
    return "";
  }
  public static int[] Size(string desktop, int pid) {
    int[] size = new int[] { 0, 0 };
    Thread t = new Thread(delegate() { IntPtr w; RC r; if (Find(desktop, pid, out w) == "" && GetClientRect(w, out r)) size = new int[] { r.r, r.b }; });
    t.IsBackground = true; t.Start(); t.Join();
    return size;
  }
  public static string Title(string desktop, int pid) {
    StringBuilder s = new StringBuilder(1024);
    Thread t = new Thread(delegate() { IntPtr w; if (Find(desktop, pid, out w) == "") GetWindowTextW(w, s, s.Capacity); });
    t.IsBackground = true; t.Start(); t.Join();
    return s.ToString();
  }
  static string Post(string desktop, int pid, int[] mods, int[] keys, int limitMs) {
    IntPtr win; string none = Find(desktop, pid, out win);
    if (none != "") return none;
    uint owner; uint tid = GetWindowThreadProcessId(win, out owner);
    uint me = GetCurrentThreadId();
    if (!AttachThreadInput(me, tid, true)) return "AttachThreadInput error " + Marshal.GetLastWin32Error();
    long alt = Array.IndexOf(mods, 0x12) >= 0 ? 1L << 29 : 0L;
    uint down = alt != 0 ? 0x104u : 0x100u, up = alt != 0 ? 0x105u : 0x101u;
    try {
      foreach (int vk in keys) {
        byte[] s = new byte[256];
        foreach (int m in mods) { s[m] = 0x80; if (m == 0x10) s[0xA0] = 0x80; if (m == 0x11) s[0xA2] = 0x80; if (m == 0x12) s[0xA4] = 0x80; }
        if (!SetKeyboardState(s)) return "SetKeyboardState error " + Marshal.GetLastWin32Error();
        long sc = ((long)MapVirtualKeyW((uint)vk, 0) << 16) | (Extended(vk) ? 1L << 24 : 0L);
        string e = Taken(win, down, vk, 1L | sc | alt, limitMs);
        if (e != "") return e;
        SetKeyboardState(new byte[256]);
        e = Taken(win, up, vk, 1L | sc | alt | (1L << 30) | (1L << 31), limitMs);
        if (e != "") return e;
      }
    } finally { SetKeyboardState(new byte[256]); AttachThreadInput(me, tid, false); }
    return "";
  }
  static string PostText(string desktop, int pid, int[] units, int limitMs) {
    if (IntPtr.Size != 8 || Environment.GetEnvironmentVariable("PROCESSOR_ARCHITECTURE") != "AMD64") return "a letter without a key is sent only from a 64-bit x86 process";
    IntPtr win; string none = Find(desktop, pid, out win);
    if (none != "") return none;
    Stopwatch t = Stopwatch.StartNew(); long state;
    if (!Asked(win, t, limitMs, out state)) return IsWindow(win) ? "the window does not answer; the letter was not sent" : "the window closed before the letter";
    long want = (state & 1) ^ 1;
    uint owner; uint tid = GetWindowThreadProcessId(win, out owner);
    if (owner != (uint)pid) return "the window is not of process " + pid;
    IntPtr th = OpenThread(0x000A, false, tid);
    if (th == IntPtr.Zero) return "OpenThread error " + Marshal.GetLastWin32Error();
    string e = "";
    try {
      if (SuspendThread(th) == 0xFFFFFFFF) return "SuspendThread error " + Marshal.GetLastWin32Error();
      try {
        e = Stopped(th);
        if (e == "" && !PostMessageW(win, 0x100, new IntPtr(0xE8), new IntPtr(1L))) e = "PostMessage error " + Marshal.GetLastWin32Error();
        foreach (int u in units) { if (e == "" && !PostMessageW(win, 0x102, new IntPtr(u), new IntPtr(1L))) e = "PostMessage error " + Marshal.GetLastWin32Error(); }
        if (e == "" && !PostMessageW(win, 0x101, new IntPtr(0xE8), new IntPtr(1L | (1L << 30) | (1L << 31)))) e = "PostMessage error " + Marshal.GetLastWin32Error();
        if (e == "" && !PostMessageW(win, 0x128, new IntPtr((1L << 16) | (want == 1 ? 1L : 2L)), IntPtr.Zero)) e = "PostMessage error " + Marshal.GetLastWin32Error();
      } finally { ResumeThread(th); }
    } finally { CloseHandle(th); }
    if (e != "") return e;
    while (Asked(win, t, limitMs, out state)) { if ((state & 1) == want) return ""; Thread.Sleep(2); }
    return IsWindow(win) ? "the window did not take the letter within " + limitMs + " ms" : "the window closed on the letter";
  }
  public static string Text(string desktop, int pid, int[] units, int limitMs) {
    string r = "no answer";
    Thread t = new Thread(delegate() { try { r = PostText(desktop, pid, units, limitMs); } catch (Exception e) { r = e.GetType().Name + ": " + e.Message; } });
    t.IsBackground = true; t.Start(); t.Join();
    return r;
  }
  public static string Send(string desktop, int pid, int[] mods, int[] keys, int limitMs) {
    string r = "no answer";
    Thread t = new Thread(delegate() { try { r = Post(desktop, pid, mods, keys, limitMs); } catch (Exception e) { r = e.GetType().Name + ": " + e.Message; } });
    t.IsBackground = true; t.Start(); t.Join();
    return r;
  }
  static string PostPointer(string desktop, int pid, uint[] msgs, int[] wps, int[] xs, int[] ys, int[] pausesMs, int limitMs) {
    IntPtr win; string none = Find(desktop, pid, out win);
    if (none != "") return none;
    for (int i = 0; i < msgs.Length; i++) {
      if (pausesMs != null && i < pausesMs.Length && pausesMs[i] > 0) Thread.Sleep(pausesMs[i]);
      long lp = (long)((uint)(ushort)(short)xs[i] | ((uint)(ushort)(short)ys[i] << 16));
      string e = Taken(win, msgs[i], wps[i], lp, limitMs);
      if (e != "") return e;
    }
    return "";
  }
  public static string Pointer(string desktop, int pid, uint[] msgs, int[] wps, int[] xs, int[] ys, int[] pausesMs, int limitMs) {
    string r = "no answer";
    Thread t = new Thread(delegate() { try { r = PostPointer(desktop, pid, msgs, wps, xs, ys, pausesMs, limitMs); } catch (Exception e) { r = e.GetType().Name + ": " + e.Message; } });
    t.IsBackground = true; t.Start(); t.Join();
    return r;
  }
}
"@
$script:QuietLimitMs = 10000
$script:QuietOwn = @{}
$script:QuietVk = @{ bs = 0x08; enter = 0x0D; esc = 0x1B; space = 0x20; left = 0x25; up = 0x26; right = 0x27; down = 0x28; end = 0x23; tab = 0x09; backspace = 0x08; "]" = 0xDD; "[" = 0xDB; "/" = 0xBF; "-" = 0xBD; "." = 0xBE }
$script:QuietVk["home"] = 0x24
function Quiet-Vk([string]$Name) {
    if ($script:QuietVk.ContainsKey($Name)) { return $script:QuietVk[$Name] }
    if ($Name -match '^[a-zA-Z0-9]$') { return [int][char]$Name.ToUpperInvariant() }
    throw "quiet.ps1: no key named '$Name'"
}
function Quiet-Chord([int]$ProcessId, [string]$Chord, [int]$WaitMs = 400) {
    $parts = $Chord -split '\+'
    $mods = @($parts | Select-Object -SkipLast 1 | ForEach-Object { switch ($_) { "ctrl" { 0x11 } "shift" { 0x10 } "alt" { 0x12 } default { throw "quiet.ps1: no modifier '$_'" } } })
    $r = [QuietKeys]::Send((Quiet-Desktop), $ProcessId, [int[]]$mods, [int[]]@(Quiet-Vk $parts[-1]), $script:QuietLimitMs)
    if ($r) { throw "quiet.ps1: ${Chord}: $r" }
    Start-Sleep -Milliseconds $WaitMs
}
function Quiet-Type([int]$ProcessId, [string]$Text, [int]$WaitMs = 300) {
    foreach ($c in $Text.ToCharArray()) {
        $k = if ($c -eq ' ') { "space" } else { "$c" }
        Quiet-Chord $ProcessId $(if ([char]::IsUpper($c)) { "shift+$k" } else { $k }) 0
    }
    Start-Sleep -Milliseconds $WaitMs
}
function Quiet-Size([int]$ProcessId) { [QuietKeys]::Size((Quiet-Desktop), $ProcessId) }
function Quiet-Title([int]$ProcessId) { [QuietKeys]::Title((Quiet-Desktop), $ProcessId) }
function Quiet-Up([int]$ProcessId) {
    for ($i = 0; $i -lt 60; $i++) { if ((Quiet-Size $ProcessId)[0]) { return }; Start-Sleep -Milliseconds 250 }
}
function Quiet-Read([string]$Keys) {
    $at = 0
    while ($at -lt $Keys.Length) {
        $held = @()
        while ($at -lt $Keys.Length -and "^+%".Contains($Keys[$at])) { $held += @{ "^" = 0x11; "+" = 0x10; "%" = 0x12 }["$($Keys[$at])"]; $at++ }
        if ($at -ge $Keys.Length) { throw "quiet.ps1: '$Keys' ends with a modifier" }
        $one = "$($Keys[$at])"; $at++
        if ("()}~".Contains($one)) { throw "quiet.ps1: '$one' in '$Keys' is not read here" }
        if ($one -eq "{") {
            $end = $Keys.IndexOf("}", $at + 1)
            if ($end -lt 0) { throw "quiet.ps1: '{' without '}' in '$Keys'" }
            $one = $Keys.Substring($at, $end - $at); $at = $end + 1
        }
        if ($one.Length -gt 1) {
            if (-not $script:QuietVk.ContainsKey($one)) { throw "quiet.ps1: no key named '{$one}'" }
            [pscustomobject]@{ Held = [int[]]$held; Vk = [int](Quiet-Vk $one) }
            continue
        }
        $scan = [int][QuietKeys]::VkKeyScanW([char]$one)
        if ($scan -eq -1) {
            $units = @([int][char]$one)
            if ([char]::IsHighSurrogate([char]$one) -and $at -lt $Keys.Length -and [char]::IsLowSurrogate($Keys[$at])) { $units += [int]$Keys[$at]; $at++ }
            elseif ([char]::IsSurrogate([char]$one)) { throw "quiet.ps1: half a letter (U+$('{0:X4}' -f $units[0])) at place $at" }
            if ($held.Count) { throw "quiet.ps1: '$one' is no key of this keyboard, so no key can be held with it" }
            [pscustomobject]@{ Held = [int[]]@(); Vk = 0; Units = [int[]]$units }
            continue
        }
        if ($scan -band 0x100 -and $held -notcontains 0x10) { $held += 0x10 }
        if ($scan -band 0x200 -and $held -notcontains 0x11) { $held += 0x11 }
        if ($scan -band 0x400 -and $held -notcontains 0x12) { $held += 0x12 }
        [pscustomobject]@{ Held = [int[]]$held; Vk = $scan -band 0xFF }
    }
}
function Quiet-Keys([int]$ProcessId, [string]$Keys, [int]$WaitMs = 600) {
    foreach ($key in @(Quiet-Read $Keys)) {
        if ($key.Units) {
            $own = $script:QuietOwn[$ProcessId]
            if (-not $own -or $own.HasExited) { throw "quiet.ps1: process $ProcessId is no living window that Start-Quiet started here; a letter without a key is sent to no other" }
        }
        $r = if ($key.Units) { [QuietKeys]::Text((Quiet-Desktop), $ProcessId, $key.Units, $script:QuietLimitMs) } else { [QuietKeys]::Send((Quiet-Desktop), $ProcessId, $key.Held, [int[]]@($key.Vk), $script:QuietLimitMs) }
        if ($r) { throw "quiet.ps1: $r" }
    }
    Start-Sleep -Milliseconds $WaitMs
}
function Quiet-Move([int]$ProcessId, [int]$X, [int]$Y, [int]$Buttons = 0, [int]$WaitMs = 200) {
    $r = [QuietKeys]::Pointer((Quiet-Desktop), $ProcessId, [uint32[]]@(0x0200), [int[]]@($Buttons), [int[]]@($X), [int[]]@($Y), [int[]]@(0), $script:QuietLimitMs)
    if ($r) { throw "quiet.ps1: move ($X,$Y): $r" }
    Start-Sleep -Milliseconds $WaitMs
}
function Quiet-Click([int]$ProcessId, [int]$X, [int]$Y, [switch]$Double, [int]$WaitMs = 300) {
    $msgs = if ($Double) { [uint32[]]@(0x0200, 0x0201, 0x0202, 0x0201, 0x0202) } else { [uint32[]]@(0x0200, 0x0201, 0x0202) }
    $wps = if ($Double) { [int[]]@(0, 1, 0, 1, 0) } else { [int[]]@(0, 1, 0) }
    $xs = if ($Double) { [int[]]@($X, $X, $X, $X, $X) } else { [int[]]@($X, $X, $X) }
    $ys = if ($Double) { [int[]]@($Y, $Y, $Y, $Y, $Y) } else { [int[]]@($Y, $Y, $Y) }
    $pauses = if ($Double) { [int[]]@(0, 0, 0, 60, 0) } else { [int[]]@(0, 0, 0) }
    $r = [QuietKeys]::Pointer((Quiet-Desktop), $ProcessId, $msgs, $wps, $xs, $ys, $pauses, $script:QuietLimitMs)
    if ($r) { throw "quiet.ps1: click ($X,$Y): $r" }
    Start-Sleep -Milliseconds $WaitMs
}
function Quiet-Drag([int]$ProcessId, [int]$X0, [int]$Y0, [int]$X1, [int]$Y1, [int]$Steps = 6, [int]$ReleaseY = $Y1, [scriptblock]$AfterPress = $null, [scriptblock]$BeforeRelease = $null, [int]$WaitMs = 300) {
    if ($Steps -lt 1) { throw "quiet.ps1: drag steps must be at least 1 (got $Steps)" }
    $desk = Quiet-Desktop
    $r = [QuietKeys]::Pointer($desk, $ProcessId, [uint32[]]@(0x0200, 0x0201), [int[]]@(0, 1), [int[]]@($X0, $X0), [int[]]@($Y0, $Y0), [int[]]@(0, 0), $script:QuietLimitMs)
    if ($r) { throw "quiet.ps1: drag press ($X0,$Y0): $r" }
    if ($AfterPress) { & $AfterPress }
    $mMsgs = New-Object uint32[] $Steps
    $mWps = New-Object int[] $Steps
    $mXs = New-Object int[] $Steps
    $mYs = New-Object int[] $Steps
    $mPauses = New-Object int[] $Steps
    for ($stepIdx = 1; $stepIdx -le $Steps; $stepIdx++) {
        $idx = $stepIdx - 1
        $mMsgs[$idx] = 0x0200
        $mWps[$idx] = 1
        $mXs[$idx] = [int][Math]::Round($X0 + (($X1 - $X0) * $stepIdx / [double]$Steps))
        $mYs[$idx] = [int][Math]::Round($Y0 + (($Y1 - $Y0) * $stepIdx / [double]$Steps))
        $mPauses[$idx] = if ($idx -eq 0) { 0 } else { 30 }
    }
    $r = [QuietKeys]::Pointer($desk, $ProcessId, $mMsgs, $mWps, $mXs, $mYs, $mPauses, $script:QuietLimitMs)
    if ($r) { throw "quiet.ps1: drag move ($X0,$Y0 -> $X1,$Y1): $r" }
    if ($BeforeRelease) { & $BeforeRelease }
    $endMsgs = if ($ReleaseY -ne $Y1) { [uint32[]]@(0x0200, 0x0202) } else { [uint32[]]@(0x0202) }
    $endWps = if ($ReleaseY -ne $Y1) { [int[]]@(1, 0) } else { [int[]]@(0) }
    $endXs = if ($ReleaseY -ne $Y1) { [int[]]@($X1, $X1) } else { [int[]]@($X1) }
    $endYs = if ($ReleaseY -ne $Y1) { [int[]]@($ReleaseY, $ReleaseY) } else { [int[]]@($Y1) }
    $endPauses = if ($ReleaseY -ne $Y1) { [int[]]@(0, 20) } else { [int[]]@(0) }
    $r = [QuietKeys]::Pointer($desk, $ProcessId, $endMsgs, $endWps, $endXs, $endYs, $endPauses, $script:QuietLimitMs)
    if ($r) { throw "quiet.ps1: drag release ($X1,$ReleaseY): $r" }
    Start-Sleep -Milliseconds $WaitMs
}
