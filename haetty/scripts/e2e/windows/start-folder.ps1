param([Parameter(Mandatory = $true)][string]$Exe)
$env:HAETTY_E2E_QUIET = "1"
. (Join-Path $PSScriptRoot "lib.ps1")
$Exe = (Resolve-Path -LiteralPath $Exe).ProviderPath
$W = New-HaettyRun "startfolder" -NoDesktop
if (-not $W) { throw "start-folder.ps1: no run folder (lib.ps1 failed)" }
foreach ($d in "launch", "other") { New-Item -ItemType Directory -Force "$W\$d" | Out-Null }
$sys = Join-Path $env:SystemRoot "System32"
$ps = Join-Path $env:SystemRoot "System32\WindowsPowerShell\v1.0\powershell.exe"
@'
using System;
using System.Runtime.InteropServices;
using System.Text;
public static class Launch {
  [StructLayout(LayoutKind.Sequential, CharSet = CharSet.Unicode)] struct SI { public int cb; public string lpReserved; public string lpDesktop; public string lpTitle; public int dwX; public int dwY; public int dwXSize; public int dwYSize; public int dwXCountChars; public int dwYCountChars; public int dwFillAttribute; public int dwFlags; public short wShowWindow; public short cbReserved2; public IntPtr lpReserved2; public IntPtr hStdInput; public IntPtr hStdOutput; public IntPtr hStdError; }
  [StructLayout(LayoutKind.Sequential)] struct PI { public IntPtr hProcess; public IntPtr hThread; public int dwProcessId; public int dwThreadId; }
  [DllImport("kernel32.dll", SetLastError = true, CharSet = CharSet.Unicode)] static extern bool CreateProcessW(string app, StringBuilder cmd, IntPtr pa, IntPtr ta, bool inherit, uint flags, IntPtr env, string cwd, ref SI si, out PI pi);
  [DllImport("kernel32.dll")] static extern uint WaitForSingleObject(IntPtr h, uint ms);
  [DllImport("user32.dll", SetLastError = true, CharSet = CharSet.Unicode)] static extern IntPtr CreateDesktopW(string name, IntPtr device, IntPtr mode, uint flags, uint access, IntPtr sa);
  public static int Main(string[] a) {
    IntPtr desk = CreateDesktopW(a[0], IntPtr.Zero, IntPtr.Zero, 0, 0x10000000, IntPtr.Zero);
    if (desk == IntPtr.Zero) return 3;
    SI si = new SI(); si.cb = Marshal.SizeOf(typeof(SI)); si.lpDesktop = "WinSta0\\" + a[0];
    PI pi;
    if (!CreateProcessW(null, new StringBuilder(a[3]), IntPtr.Zero, IntPtr.Zero, false, 0x400, IntPtr.Zero, a[1], ref si, out pi)) return 4;
    System.IO.File.WriteAllText(a[2], pi.dwProcessId.ToString());
    WaitForSingleObject(pi.hProcess, 0xFFFFFFFF);
    return 0;
  }
}
'@ | Set-Content -Path "$W\launch.cs" -Encoding utf8
& $ps -NoProfile -NonInteractive -Command "Add-Type -TypeDefinition ([IO.File]::ReadAllText('$W\launch.cs')) -OutputAssembly '$W\bin\launch.exe' -OutputType ConsoleApplication" | Out-Null
if (-not (Test-Path "$W\bin\launch.exe")) { throw "start-folder.ps1: launch.exe was not built" }
Write-Host "INFO every window runs on the desktop $(Quiet-Desktop), never the one in use; no key or pointer input is sent to the desktop in use"
Write-Host "INFO 'a terminal': haetty's parent has a console (CREATE_NO_WINDOW); 'a shortcut': its parent has none (DETACHED_PROCESS), as for Explorer"

$script:N = 0
function First-Folder([string]$Case, [bool]$Terminal, [string]$Cwd, [string]$Config, [string[]]$Extra = @(), [switch]$Restore) {
    $script:N++
    $out = "$W\pwd-$($script:N).txt"
    [IO.File]::WriteAllText("$W\cfg\config", $Config, (New-Object Text.UTF8Encoding $false))
    $words = @($Exe, "--cols", "90", "--rows", "20") + (Engine-Args) + $Extra
    if ($Restore) {
        $tab = (@("saved", "$W\other", "cmd.exe", (@("/d", "/k", "cd", ">", $out) -join [char]0x1f), "", "1", "", "", "", "", "") | ForEach-Object { $_ -replace '\\', '\\' }) -join "`t"
        [IO.File]::WriteAllText("$W\state\tabs\last.tsv", "# start-folder.ps1`n$tab`n", (New-Object Text.UTF8Encoding $false))
    } else {
        Remove-Item -LiteralPath "$W\state\tabs\last.tsv" -ErrorAction SilentlyContinue
        $words += @("--restore-tabs", "false", "--", "cmd.exe", "/d", "/k", "cd", ">", $out)
    }
    $pidFile = "$W\gui-$($script:N).pid"
    $flags = if ($Terminal) { 0x08000000 } else { 0x8 }
    $launcher = [QuietDesk]::Start((Quiet-Line @("$W\bin\launch.exe", (Quiet-Desktop), $Cwd, $pidFile, (Quiet-Line $words))), $Cwd, $null, $flags)
    $got = $null
    for ($i = 0; $i -lt 80; $i++) {
        Start-Sleep -Milliseconds 250
        if (-not $script:Gui -and (Test-Path $pidFile)) { $script:Gui = Get-Process -Id ([int](Get-Content -Raw $pidFile)) -ErrorAction SilentlyContinue }
        if (Test-Path $out) { $got = (Get-Content -Raw $out -ErrorAction SilentlyContinue); if ($got) { $got = $got.Trim(); break } }
    }
    if (-not $got) { Write-Host "DIAG ${Case}: $(@(Select-String -LiteralPath "$W\gui.log" -Pattern 'tab set|restor|reopen|skip|last\.tsv|previous' -ErrorAction SilentlyContinue | Select-Object -Last 8 | ForEach-Object { $_.Line -replace [regex]::Escape($W), '<run>' }) -join ' | ')" }
    Stop-Gui
    $script:Gui = $null
    Stop-Process -Id $launcher -ErrorAction SilentlyContinue
    $got
}
function Norm([string]$P) { if ($P) { ($P.Trim() -replace '/', '\').TrimEnd('\') } else { "" } }
function Same([string]$A, [string]$B) { $a = Norm $A; $b = Norm $B; $a -and $b -and ($a -ieq $b) }
function Check([string]$What, [string]$Got, [string]$Want) {
    if (Same $Got $Want) { Ok $What } else { Bad $What "the first tab opened in '$($Got -replace [regex]::Escape($W), '<run>')', not '$($Want -replace [regex]::Escape($W), '<run>')'" }
}

Check "default (auto), started from a terminal in a folder: the first tab opens in that folder" (First-Folder "a" $true "$W\launch" "") "$W\launch"
Check "default (auto), started like a shortcut: the first tab opens at home" (First-Folder "b" $false "$W\launch" "") "$W\home"
Check "auto from a terminal in System32: home, as before" (First-Folder "c" $true $sys "") "$W\home"
Check "start-folder = home written in the file wins over a terminal start" (First-Folder "d" $true "$W\launch" "start-folder = home`n") "$W\home"
Check "--start-folder launch wins over a shortcut-like start" (First-Folder "e" $false "$W\launch" "" @("--start-folder", "launch")) "$W\launch"
Check "a restored tab reopens in its own folder, from a terminal too" (First-Folder "f" $true "$W\launch" "" -Restore) "$W\other"

if (-not ('StartFolderKeys' -as [type])) {
    Add-Type -TypeDefinition @'
using System;
using System.Collections.Generic;
using System.Runtime.InteropServices;
using System.Threading;
public static class StartFolderKeys {
  delegate bool EnumProc(IntPtr w, IntPtr l);
  [DllImport("user32.dll", SetLastError = true, CharSet = CharSet.Unicode)] static extern IntPtr OpenDesktopW(string name, uint flags, bool inherit, uint access);
  [DllImport("user32.dll", SetLastError = true)] static extern bool SetThreadDesktop(IntPtr desk);
  [DllImport("user32.dll")] static extern bool CloseDesktop(IntPtr desk);
  [DllImport("user32.dll")] static extern bool EnumDesktopWindows(IntPtr desk, EnumProc f, IntPtr l);
  [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr w);
  [StructLayout(LayoutKind.Sequential)] struct RC { public int l; public int t; public int r; public int b; }
  [DllImport("user32.dll")] static extern bool GetClientRect(IntPtr w, out RC r);
  static bool Drawn(IntPtr w) { RC r; return IsWindowVisible(w) && GetClientRect(w, out r) && r.r >= 200 && r.b >= 100; }
  [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr w, out uint pid);
  [DllImport("kernel32.dll")] static extern uint GetCurrentThreadId();
  [DllImport("user32.dll", SetLastError = true)] static extern bool AttachThreadInput(uint a, uint b, bool on);
  [DllImport("user32.dll", SetLastError = true)] static extern bool SetKeyboardState(byte[] s);
  [DllImport("user32.dll", SetLastError = true)] static extern bool PostMessageW(IntPtr w, uint m, IntPtr wp, IntPtr lp);
  [DllImport("user32.dll", SetLastError = true)] static extern IntPtr SendMessageTimeoutW(IntPtr w, uint m, IntPtr wp, IntPtr lp, uint flags, uint ms, out IntPtr r);
  [DllImport("user32.dll")] static extern uint MapVirtualKeyW(uint c, uint t);
  static int CountOn(string desktop, int pid) {
    IntPtr desk = OpenDesktopW(desktop, 0, false, 0x10000000);
    if (desk == IntPtr.Zero) return -1;
    if (!SetThreadDesktop(desk)) { CloseDesktop(desk); return -2; }
    int n = 0;
    EnumDesktopWindows(desk, delegate(IntPtr w, IntPtr l) { uint p; GetWindowThreadProcessId(w, out p); if (p == (uint)pid && Drawn(w)) n++; return true; }, IntPtr.Zero);
    return n;
  }
  public static bool HasWindow(string desktop, int pid) {
    int n = -1;
    Thread t = new Thread(delegate() { n = CountOn(desktop, pid); });
    t.IsBackground = true; t.Start(); t.Join();
    return n >= 1;
  }
  static string Post(string desktop, int pid, int[] mods, int vk) {
    IntPtr desk = OpenDesktopW(desktop, 0, false, 0x10000000);
    if (desk == IntPtr.Zero) return "OpenDesktop error " + Marshal.GetLastWin32Error();
    if (!SetThreadDesktop(desk)) { string e = "SetThreadDesktop error " + Marshal.GetLastWin32Error(); CloseDesktop(desk); return e; }
    List<IntPtr> found = new List<IntPtr>();
    EnumDesktopWindows(desk, delegate(IntPtr w, IntPtr l) { uint p; GetWindowThreadProcessId(w, out p); if (p == (uint)pid && Drawn(w)) found.Add(w); return true; }, IntPtr.Zero);
    if (found.Count != 1) return found.Count + " drawn windows of process " + pid + " on the quiet desktop";
    IntPtr win = found[0];
    uint owner; uint tid = GetWindowThreadProcessId(win, out owner);
    uint me = GetCurrentThreadId();
    if (!AttachThreadInput(me, tid, true)) return "AttachThreadInput error " + Marshal.GetLastWin32Error();
    try {
      byte[] s = new byte[256];
      foreach (int m in mods) { s[m] = 0x80; if (m == 0x10) s[0xA0] = 0x80; if (m == 0x11) s[0xA2] = 0x80; }
      if (!SetKeyboardState(s)) return "SetKeyboardState error " + Marshal.GetLastWin32Error();
      long sc = ((long)MapVirtualKeyW((uint)vk, 0) << 16);
      if (!PostMessageW(win, 0x100, new IntPtr(vk), new IntPtr(1L | sc))) return "PostMessage error " + Marshal.GetLastWin32Error();
      Thread.Sleep(40);
      IntPtr r;
      if (SendMessageTimeoutW(win, 0, IntPtr.Zero, IntPtr.Zero, 2, 5000, out r) == IntPtr.Zero) return "the window does not answer";
      SetKeyboardState(new byte[256]);
      PostMessageW(win, 0x101, new IntPtr(vk), new IntPtr(1L | sc | (1L << 30) | (1L << 31)));
      Thread.Sleep(15);
    } finally { SetKeyboardState(new byte[256]); AttachThreadInput(me, tid, false); }
    return "";
  }
  public static string Send(string desktop, int pid, int[] mods, int vk) {
    string r = "no answer";
    Thread t = new Thread(delegate() { try { r = Post(desktop, pid, mods, vk); } catch (Exception e) { r = e.GetType().Name + ": " + e.Message; } });
    t.IsBackground = true; t.Start(); t.Join();
    return r;
  }
}
'@
}

$fshSrc = @'
using System;
using System.Diagnostics;
using System.IO;
using System.Runtime.InteropServices;
using System.Text;
using System.Threading;
public static class FakeShell {
  [DllImport("kernel32.dll")] static extern IntPtr GetStdHandle(int n);
  [DllImport("kernel32.dll")] static extern bool GetConsoleMode(IntPtr h, out uint m);
  [DllImport("kernel32.dll")] static extern bool SetConsoleMode(IntPtr h, uint m);
  const string Run = @"__RUN__";
  static readonly Encoding Utf8 = new UTF8Encoding(false);
  public static int Main(string[] a) {
    IntPtr o = GetStdHandle(-11); uint m; if (GetConsoleMode(o, out m)) SetConsoleMode(o, m | 0x0004);
    string log = Path.Combine(Run, "pwd.log");
    for (int i = 0; i < 40; i++) {
      try { File.AppendAllText(log, Environment.CurrentDirectory + "\n", Utf8); break; } catch (IOException) { Thread.Sleep(50); }
    }
    string osc = Path.Combine(Run, "osc7");
    if (File.Exists(osc)) {
      string p = File.ReadAllText(osc, Utf8).Trim().Replace('\\', '/');
      string uri = p.StartsWith("/") ? p : "/" + p;
      Console.Write("\x1b]7;file://localhost" + uri + "\x07\x1b]2;fsh " + Process.GetCurrentProcess().Id + "\x07");
      Console.Out.Flush();
    }
    Thread.Sleep(600000);
    return 0;
  }
}
'@
[IO.File]::WriteAllText("$W\fsh.cs", $fshSrc.Replace("__RUN__", $W), (New-Object Text.UTF8Encoding $false))
& $ps -NoProfile -NonInteractive -Command "Add-Type -TypeDefinition ([IO.File]::ReadAllText('$W\fsh.cs')) -OutputAssembly '$W\bin\fsh.exe' -OutputType ConsoleApplication" | Out-Null
if (-not (Test-Path "$W\bin\fsh.exe")) { throw "start-folder.ps1: fsh.exe was not built" }

function Send-QuietChord([int]$ProcessId, [int]$Vk, [int]$WaitMs = 600) {
    $r = [StartFolderKeys]::Send((Quiet-Desktop), $ProcessId, [int[]]@(0x11, 0x10), $Vk)
    if ($r) { throw "start-folder.ps1: quiet key 0x$($Vk.ToString('X')): $r" }
    Start-Sleep -Milliseconds $WaitMs
}
function Wait-Drawn([int]$ProcessId, [int]$Tries = 50) {
    for ($i = 0; $i -lt $Tries; $i++) {
        if ([StartFolderKeys]::HasWindow((Quiet-Desktop), $ProcessId)) { return $true }
        Start-Sleep -Milliseconds 200
    }
    $false
}
function Pwd-Lines {
    if (-not (Test-Path "$W\pwd.log")) { return @() }
    @(Get-Content -LiteralPath "$W\pwd.log" -Encoding utf8 -ErrorAction SilentlyContinue | Where-Object { $_ })
}
function Wait-Pwd([int]$Count) {
    for ($i = 0; $i -lt 50; $i++) {
        if ((Pwd-Lines).Count -ge $Count) { return $true }
        Start-Sleep -Milliseconds 100
    }
    $false
}
function Nth-Folder([int]$Index) {
    $ls = @(Pwd-Lines)
    if ($Index -lt 1 -or $Index -gt $ls.Count) { return "" }
    $p = Norm $ls[$Index - 1]
    $prefix = (Norm $W) + "\"
    if ($p.StartsWith($prefix, [StringComparison]::OrdinalIgnoreCase)) { $p.Substring($prefix.Length) } else { $p }
}
function Saved-Folders {
    $f = "$W\state\tabs\last.tsv"
    if (-not (Test-Path $f)) { return "" }
    $prefix = (Norm $W) + "\"
    $out = @(Get-Content -LiteralPath $f -Encoding utf8 -ErrorAction SilentlyContinue | Where-Object { $_ -and -not $_.StartsWith("#") } | ForEach-Object {
        $cols = $_ -split "`t"
        $p = Norm ($cols[1] -replace '\\\\', '\')
        if ($p.StartsWith($prefix, [StringComparison]::OrdinalIgnoreCase)) { $p.Substring($prefix.Length) } else { $p }
    })
    $out -join "|"
}
function Find-ChildGui([int]$ParentPid) {
    for ($i = 0; $i -lt 50; $i++) {
        $kids = @(Get-CimInstance Win32_Process -Filter "ParentProcessId = $ParentPid" -ErrorAction SilentlyContinue | Where-Object { $_.CommandLine -and $_.CommandLine -match '\bgui\s*$' })
        if ($kids.Count -ge 1) { return [int]$kids[0].ProcessId }
        Start-Sleep -Milliseconds 200
    }
    0
}
function Begin-Win([string]$ExtraConfig, [string[]]$ExtraArgs = @()) {
    Remove-Item -LiteralPath "$W\pwd.log" -ErrorAction SilentlyContinue
    $cfg = "start-folder = home`nnew-tab-program = $($W)\bin\fsh.exe`n$ExtraConfig"
    [IO.File]::WriteAllText("$W\cfg\config", $cfg, (New-Object Text.UTF8Encoding $false))
    $words = @($Exe, "--cols", "100", "--rows", "24") + (Engine-Args) + $ExtraArgs
    $script:Gui = Start-Quiet $words "$W\launch"
    [void](Wait-Drawn $script:Gui.Id 50)
    [void](Wait-Pwd 1)
    Start-Sleep 1
}
function Open-NewWin([int]$WantCount) {
    $script:LogBefore = if (Test-Path "$W\gui.log") { @(Get-Content -LiteralPath "$W\gui.log" -Encoding utf8 -ErrorAction SilentlyContinue).Count } else { 0 }
    Send-QuietChord $script:Gui.Id 0x0D 300
    [void](Wait-Pwd $WantCount)
    Start-Sleep -Milliseconds 300
    $cp = Find-ChildGui $script:Gui.Id
    if ($cp -gt 0 -and (Wait-Drawn $cp 50)) { return $cp }
    0
}
function Attached-Count {
    if (-not (Test-Path "$W\gui.log")) { return 0 }
    $lines = @(Get-Content -LiteralPath "$W\gui.log" -Encoding utf8 -ErrorAction SilentlyContinue | Select-Object -Skip $script:LogBefore)
    @($lines | Where-Object { $_ -match "reattaching session" }).Count
}
function Stop-Child([int]$ChildPid) {
    if ($ChildPid -le 0) { return }
    Stop-Process -Id $ChildPid -ErrorAction SilentlyContinue
    for ($i = 0; $i -lt 30; $i++) {
        if (-not (Get-Process -Id $ChildPid -ErrorAction SilentlyContinue)) { break }
        Start-Sleep -Milliseconds 100
    }
}

[IO.File]::WriteAllText("$W\osc7", "$W\other", (New-Object Text.UTF8Encoding $false))

$cp = 0
try {
    Remove-Item -LiteralPath "$W\state\tabs\last.tsv" -ErrorAction SilentlyContinue
    Begin-Win ""
    $cp = Open-NewWin 2
    if ($cp -gt 0) {
        $f2 = Nth-Folder 2; $att = Attached-Count
        if ($f2 -ieq "other" -and $att -ge 1) { Ok "Ctrl+Shift+Enter: a second window (pid $cp) shows a new session in the active tab's folder" } else { Bad "new window" "folder $f2, attached $att" }
        Start-Sleep 1
        $sv = Saved-Folders
        if ($sv -ieq "other") { Ok "the new window writes nothing to the tab set; the first window's set keeps its one tab" } else { Bad "new window tab set" $sv }
    } else {
        Bad "new window" "no second window (child '$cp', folder '$(Nth-Folder 2)')"
    }
    Stop-Child $cp; $cp = 0
    Stop-Gui; $script:Gui = $null
    $sv = Saved-Folders
    if ($sv -ieq "other") { Ok "after both windows closed the tab set is still the first window's" } else { Bad "tab set after close" $sv }

    Begin-Win "" @("--restore-tabs", "false")
    Send-QuietChord $script:Gui.Id 0xDC 600
    $cp = Open-NewWin 2
    if ($cp -gt 0) {
        Stop-Child $cp; $cp = 0
        Send-QuietChord $script:Gui.Id 0x54 300
        [void](Wait-Pwd 3)
        Start-Sleep -Milliseconds 300
        $got = "$(Nth-Folder 1)|$(Nth-Folder 2)|$(Nth-Folder 3)"
        if ($got -ieq "home|other|other") { Ok "from an empty pane the new window and a new tab both open in the last active tab's folder" } else { Bad "empty pane" $got }
    } else {
        Bad "new window from an empty pane" "no second window (child '$cp', folder '$(Nth-Folder 2)')"
    }
    Stop-Child $cp; $cp = 0
    Stop-Gui; $script:Gui = $null

    Begin-Win "new-tab-folder = home`n" @("--restore-tabs", "false")
    $cp = Open-NewWin 2
    if ($cp -gt 0) {
        $got = "$(Nth-Folder 1)|$(Nth-Folder 2)"
        if ($got -ieq "home|home") { Ok "new-tab-folder = home: the new window's tab opens at home" } else { Bad "new window at home" $got }
    } else {
        Bad "new window at home" "no second window (child '$cp', folder '$(Nth-Folder 2)')"
    }
    Stop-Child $cp; $cp = 0
    Stop-Gui; $script:Gui = $null
} catch {
    Bad "new window script error" "$($_.Exception.Message)"
    Stop-Child $cp
    Stop-Gui; $script:Gui = $null
}

Total "start-folder (Windows)"
exit (Get-HaettyFailed)
