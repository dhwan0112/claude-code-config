$ErrorActionPreference = "Continue"
. (Join-Path $PSScriptRoot "..\..\test-guard.ps1")
foreach ($h in (Join-Path $PSScriptRoot "..\..\..\tools\heavy.ps1"), (Join-Path $PSScriptRoot "heavy.ps1")) { if (Test-Path $h) { . $h; break } }
if (Get-Command Enter-HaettyHeavy -ErrorAction SilentlyContinue) { Enter-HaettyHeavy (Split-Path -Leaf $MyInvocation.PSCommandPath) }
elseif (-not $env:HAETTY_HEAVY_SLOT) { throw "lib.ps1: tools\heavy.ps1 not found (and no heavy-job slot held)" }
Add-Type -AssemblyName System.Windows.Forms
Add-Type @"
using System; using System.Text; using System.Runtime.InteropServices;
public static class HW {
  [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
  [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
  [DllImport("user32.dll", SetLastError = true)] public static extern bool SetForegroundWindow(IntPtr h);
  [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr h, int cmd);
  [DllImport("user32.dll")] public static extern void keybd_event(byte vk, byte scan, uint flags, UIntPtr extra);
  [StructLayout(LayoutKind.Sequential)] public struct LII { public uint cbSize; public uint dwTime; }
  [DllImport("user32.dll")] public static extern bool GetLastInputInfo(ref LII p);
  // Stage W1: the pointer (windows\settings.ps1) and what the focus diagnostics read. Nothing here sends input
  // except SetCursorPos and mouse_event, which the scripts call only through Click-At / Move-To.
  [StructLayout(LayoutKind.Sequential)] public struct PT { public int x; public int y; }
  [StructLayout(LayoutKind.Sequential)] public struct RC { public int l; public int t; public int r; public int b; }
  [DllImport("user32.dll")] public static extern bool GetClientRect(IntPtr h, out RC r);
  [DllImport("user32.dll")] public static extern bool ClientToScreen(IntPtr h, ref PT p);
  [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
  [DllImport("user32.dll")] public static extern bool GetCursorPos(out PT p);
  [DllImport("user32.dll")] public static extern void mouse_event(uint flags, uint dx, uint dy, uint data, UIntPtr extra);
  [DllImport("user32.dll")] public static extern bool IsIconic(IntPtr h);
  [DllImport("user32.dll")] public static extern int GetSystemMetrics(int i);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetClassNameW(IntPtr h, StringBuilder s, int n);
  [DllImport("user32.dll")] static extern bool SystemParametersInfoW(uint action, uint p, ref uint v, uint f);
  [DllImport("user32.dll")] static extern IntPtr GetProcessWindowStation();
  [DllImport("user32.dll")] static extern IntPtr GetThreadDesktop(uint tid);
  [DllImport("user32.dll", SetLastError = true)] static extern IntPtr OpenInputDesktop(uint flags, bool inherit, uint access);
  [DllImport("user32.dll")] static extern bool CloseDesktop(IntPtr h);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern bool GetUserObjectInformationW(IntPtr h, int index, StringBuilder s, int n, out int needed);
  [DllImport("kernel32.dll")] static extern uint GetCurrentThreadId();
  [DllImport("kernel32.dll")] public static extern uint WTSGetActiveConsoleSessionId();
  [DllImport("kernel32.dll", SetLastError = true)] static extern IntPtr OpenProcess(uint access, bool inherit, uint pid);
  [DllImport("kernel32.dll")] static extern bool CloseHandle(IntPtr h);
  [DllImport("advapi32.dll", SetLastError = true)] static extern bool OpenProcessToken(IntPtr p, uint access, out IntPtr tok);
  [DllImport("advapi32.dll", SetLastError = true)] static extern bool GetTokenInformation(IntPtr tok, int cls, IntPtr buf, uint len, out uint ret);
  [DllImport("advapi32.dll")] static extern IntPtr GetSidSubAuthorityCount(IntPtr sid);
  [DllImport("advapi32.dll")] static extern IntPtr GetSidSubAuthority(IntPtr sid, uint n);
  public static string ClassName(IntPtr h) { StringBuilder s = new StringBuilder(128); GetClassNameW(h, s, 128); return s.ToString(); }
  public static uint ForegroundLockTimeout() { uint v = 0; SystemParametersInfoW(0x2000, 0, ref v, 0); return v; }
  static string ObjName(IntPtr h) { StringBuilder s = new StringBuilder(256); int n; return GetUserObjectInformationW(h, 2, s, 512, out n) ? s.ToString() : "?"; }
  public static string Station() { return ObjName(GetProcessWindowStation()) + "\\" + ObjName(GetThreadDesktop(GetCurrentThreadId())); }
  // The desktop that receives input now: "Default" for the user's, "Winlogon" (or not readable) while locked.
  public static string InputDesktop() {
    IntPtr d = OpenInputDesktop(0, false, 0x0001);
    if (d == IntPtr.Zero) return "not readable (error " + Marshal.GetLastWin32Error() + ")";
    string n = ObjName(d); CloseDesktop(d); return n;
  }
  // low / medium / high / system: a medium process cannot put keys into, or take the foreground from, a high one.
  public static string Integrity(uint pid) {
    IntPtr p = OpenProcess(0x1000, false, pid);
    if (p == IntPtr.Zero) return "unknown (OpenProcess error " + Marshal.GetLastWin32Error() + ")";
    try {
      IntPtr tok;
      if (!OpenProcessToken(p, 0x0008, out tok)) return "unknown (OpenProcessToken error " + Marshal.GetLastWin32Error() + ")";
      try {
        uint len; GetTokenInformation(tok, 25, IntPtr.Zero, 0, out len);
        IntPtr buf = Marshal.AllocHGlobal((int)len);
        try {
          if (!GetTokenInformation(tok, 25, buf, len, out len)) return "unknown (GetTokenInformation error " + Marshal.GetLastWin32Error() + ")";
          IntPtr sid = Marshal.ReadIntPtr(buf);
          int n = Marshal.ReadByte(GetSidSubAuthorityCount(sid));
          int rid = Marshal.ReadInt32(GetSidSubAuthority(sid, (uint)(n - 1)));
          return rid >= 0x4000 ? "system" : rid >= 0x3000 ? "high" : rid >= 0x2000 ? "medium" : "low";
        } finally { Marshal.FreeHGlobal(buf); }
      } finally { CloseHandle(tok); }
    } finally { CloseHandle(p); }
  }
}
"@
. (Join-Path $PSScriptRoot "count.ps1")
function Total($name, [switch]$Stopped) {
    Write-Host "TOTAL ${name}: $(Get-HaettyPassed) passed, $(Get-HaettyFailed) failed"
    Complete-HaettyRun $(if ($Stopped) { 2 } else { Get-HaettyFailed })
}

$script:MinIdle = 120
$script:Quiet = $env:HAETTY_E2E_QUIET -eq "1"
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
function Start-Quiet([string[]]$Words, [string]$Cwd) {
    $p = Get-Process -Id ([QuietDesk]::Start((Quiet-Line $Words), $Cwd, (Quiet-Desktop), 0))
    Write-Host "INFO quiet: the window runs on the desktop $(Quiet-Desktop), never the one in use; no key or pointer input is sent"
    $p
}
function Refuse-Quiet([string]$What) {
    if (-not $script:Quiet) { return }
    Bad "quiet" "$What needs the desktop in use; HAETTY_E2E_QUIET=1 runs only scripts that send no keys or pointer input"
    Stop-Gui; Total "aborted" -Stopped; exit 2
}
. (Join-Path $PSScriptRoot "idle.ps1")
function Idle-Seconds { Get-HaettyIdleSeconds }
function Last-Input { $l = New-Object HW+LII; $l.cbSize = 8; [void][HW]::GetLastInputInfo([ref]$l); $l.dwTime }

function Display-Timeout {
    if ($null -ne $script:DisplayTimeout) { return $script:DisplayTimeout }
    $v = @(& powercfg.exe /q SCHEME_CURRENT SUB_VIDEO VIDEOIDLE 2>$null | Select-String '0x[0-9a-fA-F]{8}\s*$' | ForEach-Object { [Convert]::ToInt32(($_.Line -replace '.*(0x[0-9a-fA-F]{8})\s*$', '$1'), 16) })
    $script:DisplayTimeout = if ($v.Count -ge 2) { "AC $($v[$v.Count - 2]) s, DC $($v[$v.Count - 1]) s" } else { "unknown" }
    $script:DisplayTimeout
}
function Focus-Diag([string]$Where) {
    $me = [Diagnostics.Process]::GetCurrentProcess()
    $fg = [HW]::GetForegroundWindow(); $fp = 0; [void][HW]::GetWindowThreadProcessId($fg, [ref]$fp)
    $fn = if ($fp) { try { (Get-Process -Id $fp -ErrorAction Stop).ProcessName } catch { "?" } } else { "none" }
    $fi = if ($fp) { [HW]::Integrity($fp) } else { "-" }
    $ours = if ($script:Gui) { "pid $($script:Gui.Id) hwnd $($script:Gui.MainWindowHandle) minimized $([HW]::IsIconic($script:Gui.MainWindowHandle)) integrity $([HW]::Integrity($script:Gui.Id))" } else { "not started" }
    $locked = [bool](Get-Process -Name LogonUI -ErrorAction SilentlyContinue)
    Write-Host ("DIAG {0}: script pid {1} integrity {2} session {3} (console session {4}, remote {5}) station {6}; foreground hwnd {7} = {8} (pid {9}, integrity {10}, class {11}); haetty window: {12}; ours in front: {13}; locked {14}; input desktop {15}; idle {16} s; foreground lock timeout {17} ms; display timeout {18}" -f
        $Where, $PID, [HW]::Integrity($PID), $me.SessionId, [HW]::WTSGetActiveConsoleSessionId(), ([HW]::GetSystemMetrics(0x1000) -ne 0), [HW]::Station(),
        $fg, $fn, $fp, $fi, $(if ($fg -ne [IntPtr]::Zero) { [HW]::ClassName($fg) } else { "-" }), $ours, $(if ($script:Gui) { Ours } else { "-" }), $locked, [HW]::InputDesktop(), (Idle-Seconds), [HW]::ForegroundLockTimeout(), (Display-Timeout))
}

function Pointer-Now { $p = New-Object HW+PT; [void][HW]::GetCursorPos([ref]$p); "$($p.x),$($p.y)" }
function Mark-Sent { $script:LastSent = Last-Input; $script:LastPointer = Pointer-Now }
function Require-Idle {
    if ($script:Quiet) { Write-Host "INFO quiet: no idle desktop needed (HAETTY_E2E_QUIET=1)"; Mark-Sent; return }
    $i = Idle-Seconds
    if ($i -lt $script:MinIdle) { Write-Host "SKIP: the desktop is in use (last input $i s ago; needs $script:MinIdle s idle)"; exit 77 }
    Mark-Sent
}
function Someone-Active { [int64](Last-Input) - [int64]$script:LastSent -gt 1500 }
function Stop-ForInput([string]$What) {
    Write-Host "STOP: keyboard or mouse input from somebody else; $What"
    $after = [int64](Last-Input) - [int64]$script:LastSent
    $ago = [int64][HaettyIdle]::Since([HaettyIdle]::GetTickCount(), [uint32](Last-Input))
    $at = Pointer-Now
    $kind = if ($at -ne $script:LastPointer) { "the pointer moved (a mouse or a touchpad)" } else { "the pointer did not move (a key, a button or the wheel)" }
    Write-Host "DIAG input: $ago ms ago, $after ms after this script's own last key or pointer move; $kind"
    Focus-Diag "stopped by input"
    Stop-Gui; Total "aborted" -Stopped; exit 2
}

function New-HaettyRun([string]$Name, [switch]$NoDesktop) {
    if (-not $NoDesktop) { Require-Idle }
    $run = Initialize-HaettyGuard -Name HAETTY_TEST_TMP
    Set-HaettyClaudeGuard
    $w = Join-Path $run $Name; Assert-HaettyPath $w
    foreach ($d in "$w", "$w\state\tabs", "$w\cfg", "$w\bin", "$w\home", "$w\claude") { New-Item -ItemType Directory -Force $d | Out-Null }
    Get-ChildItem env: | Where-Object { $_.Name -match '^CLAUDE_CODE_|^CLAUDECODE$|^CLAUDE_.*SESSION' } | ForEach-Object { Remove-Item "env:$($_.Name)" }
    $env:HAETTY_INSTANCE = "dev"; $env:HAETTY_SOCKET = "\\.\pipe\haetty-e2e-$Name-$PID"
    $env:HAETTY_STATE_DIR = "$w\state"; $env:HAETTY_CONFIG_DIR = "$w\cfg"; $env:HAETTY_LOG = "debug"; $env:HAETTY_LOG_FILE = "$w\gui.log"
    $env:CLAUDE_CONFIG_DIR = "$w\claude"; $env:USERPROFILE = "$w\home"; $env:HOME = "$w\home"
    $env:GIT_CONFIG_NOSYSTEM = "1"; $env:GIT_CONFIG_GLOBAL = "NUL"
    $ps = Join-Path $env:SystemRoot "System32\WindowsPowerShell\v1.0\powershell.exe"
    @'
using System;
using System.Diagnostics;
public static class FakeClaude {
    public static int Main(string[] a) {
        string line = Environment.CommandLine;
        int i = 0;
        if (line.StartsWith("\"")) { i = line.IndexOf('"', 1); i = i < 0 ? line.Length : i + 1; }
        else { while (i < line.Length && line[i] != ' ' && line[i] != '\t') i++; }
        string self = System.Reflection.Assembly.GetEntryAssembly().Location;
        string script = System.IO.Path.Combine(System.IO.Path.GetDirectoryName(self), @"..\fake.ps1");
        ProcessStartInfo p = new ProcessStartInfo(Environment.ExpandEnvironmentVariables(@"%SystemRoot%\System32\WindowsPowerShell\v1.0\powershell.exe"),
            "-NoProfile -NonInteractive -ExecutionPolicy Bypass -File \"" + script + "\" " + line.Substring(i).TrimStart(' ', '\t'));
        p.UseShellExecute = false;
        Process c = Process.Start(p);
        if (!c.WaitForExit(6 * 3600 * 1000)) { c.Kill(); return 124; }
        return c.ExitCode;
    }
}
'@ | Set-Content -Path "$w\fake-claude.cs" -Encoding utf8
    & $ps -NoProfile -NonInteractive -Command "Add-Type -TypeDefinition ([IO.File]::ReadAllText('$w\fake-claude.cs')) -OutputAssembly '$w\bin\claude.exe' -OutputType ConsoleApplication" | Out-Null
    if (-not (Test-Path "$w\bin\claude.exe")) { throw "lib.ps1: the fake claude.exe was not built" }
    @"
`$a = (`$args | ForEach-Object { '[' + ((`$_ -split "``n")[0]) + ']' }) -join ''
for (`$try = 0; `$try -lt 50; `$try++) { try { [IO.File]::AppendAllText('$w\claude-starts.log', "`$PID|`$PWD|`$a``n"); break } catch [IO.IOException] { Start-Sleep -Milliseconds 20 } }
while (`$true) { `$k = [Console]::ReadKey(`$true); [IO.File]::AppendAllText('$w\claude-input.txt', [string]`$k.KeyChar) }
"@ | Set-Content -Path "$w\fake.ps1" -Encoding utf8
    Focus-Diag "start of $Name"
    $w
}

function Fake-Claude([string]$W) { ,@("$W\bin\claude.exe", @()) }

function Cmd-Tab-Args { @("--new-tab-program", "cmd.exe") }

function Engine-Args { if ($env:HAETTY_E2E_ENGINE) { @("--engine", $env:HAETTY_E2E_ENGINE) } else { @() } }

function Start-Gui([string]$Program, [string[]]$Arguments, [string]$Cwd, [string[]]$Extra = @()) {
    $al = @("--cols", "100", "--rows", "26", "--restore-tabs", "false", "--start-folder", "launch") + (Engine-Args) + $Extra + @($Program) + $Arguments
    if ($script:Quiet) { $script:Gui = Start-Quiet (@($Exe) + $al) $Cwd; Start-Sleep 3; return }
    $script:Gui = Start-Process -FilePath $Exe -ArgumentList $al -WorkingDirectory $Cwd -PassThru
    for ($i = 0; $i -lt 60; $i++) { Start-Sleep -Milliseconds 250; $script:Gui.Refresh(); if ($script:Gui.MainWindowHandle -ne 0) { break } }
    Start-Sleep 2
    Focus-Diag "window up"
}

function Ours { $fg = [HW]::GetForegroundWindow(); $fp = 0; [void][HW]::GetWindowThreadProcessId($fg, [ref]$fp); $fp -eq $script:Gui.Id }
function Front {
    Refuse-Quiet "bringing the window to the front"
    $tries = @()
    for ($i = 0; $i -lt 10; $i++) {
        if (Ours) { return $true }
        [HW]::keybd_event(0x12, 0, 0, [UIntPtr]::Zero); [HW]::keybd_event(0x12, 0, 2, [UIntPtr]::Zero)
        Mark-Sent
        [void][HW]::ShowWindow($script:Gui.MainWindowHandle, 9)
        $ok = [HW]::SetForegroundWindow($script:Gui.MainWindowHandle); $err = [Runtime.InteropServices.Marshal]::GetLastWin32Error()
        $tries += "$ok/$err"
        Start-Sleep -Milliseconds 300
    }
    if (Ours) { return $true }
    Write-Host "DIAG SetForegroundWindow tries (result/error): $($tries -join ' ')"
    Focus-Diag "focus lost"
    $false
}
function Keys([string]$k, [int]$WaitMs = 600) {
    Refuse-Quiet "a key ($k)"
    if (Someone-Active) { Stop-ForInput "no more keys are sent" }
    if (-not (Front)) {
        Bad "focus" "the haetty window is not in the foreground: stopping without sending more keys ($k)"
        Stop-Gui; Total "aborted" -Stopped; exit 2
    }
    [System.Windows.Forms.SendKeys]::SendWait($k); Mark-Sent; Start-Sleep -Milliseconds $WaitMs
}
function Palette([string]$Filter) { Keys "^+p"; Keys $Filter 300; Keys "{ENTER}" }

function Client-Size { $r = New-Object HW+RC; [void][HW]::GetClientRect($script:Gui.MainWindowHandle, [ref]$r); @(($r.r - $r.l), ($r.b - $r.t)) }
function Move-To([int]$X, [int]$Y, [int]$WaitMs = 400) {
    Refuse-Quiet "a pointer move"
    if (Someone-Active) { Stop-ForInput "the pointer is not moved" }
    if (-not (Front)) { Bad "focus" "the haetty window is not in the foreground: the pointer is not moved"; Stop-Gui; Total "aborted" -Stopped; exit 2 }
    $p = New-Object HW+PT; $p.x = $X; $p.y = $Y; [void][HW]::ClientToScreen($script:Gui.MainWindowHandle, [ref]$p)
    [void][HW]::SetCursorPos($p.x, $p.y)
    [HW]::mouse_event(0x0001, 0, 0, 0, [UIntPtr]::Zero)
    Mark-Sent; Start-Sleep -Milliseconds $WaitMs
}
function Click-At([int]$X, [int]$Y, [int]$WaitMs = 600) {
    Move-To $X $Y 200
    [HW]::mouse_event(0x0002, 0, 0, 0, [UIntPtr]::Zero); [HW]::mouse_event(0x0004, 0, 0, 0, [UIntPtr]::Zero)
    Mark-Sent; Start-Sleep -Milliseconds $WaitMs
}

function Run-Haetty([string[]]$Arguments, [string]$Stdin = $null, [hashtable]$Env = @{}) {
    $psi = New-Object System.Diagnostics.ProcessStartInfo
    $psi.FileName = $Exe; foreach ($a in $Arguments) { [void]$psi.ArgumentList.Add($a) }
    $psi.UseShellExecute = $false; $psi.CreateNoWindow = $true
    $psi.RedirectStandardOutput = $true; $psi.RedirectStandardInput = $true
    foreach ($k in $Env.Keys) { $psi.Environment[$k] = $Env[$k] }
    $p = [System.Diagnostics.Process]::Start($psi)
    if ($Stdin) { $p.StandardInput.Write($Stdin) }
    $p.StandardInput.Close()
    $out = $p.StandardOutput.ReadToEnd(); [void]$p.WaitForExit(10000)
    $out
}
function Status { Run-Haetty @("status", "--json") | ConvertFrom-Json }
function Running { @((Status).sessions | Where-Object { $_.state -eq "running" }) }
function Last { @(Get-Content "$env:HAETTY_STATE_DIR\tabs\last.tsv" -Encoding utf8 -ErrorAction SilentlyContinue | Where-Object { $_ -and -not $_.StartsWith("#") }) }
function LastNames { (Last | ForEach-Object { $f = $_ -split "`t"; "$($f[0])|$($f[6])" }) -join ";" }
function Report([string]$Session, [string]$Kind, [string]$Json) {
    [void](Run-Haetty ($Kind -split ' ') $Json @{ HAETTY_SESSION_ID = $Session })
}
function Stop-Gui {
    $d = $null; try { $d = (Status).daemon_pid } catch {}
    if ($script:Gui -and -not $script:Gui.HasExited) { Stop-Process -Id $script:Gui.Id -ErrorAction SilentlyContinue }
    Start-Sleep 1
    if ($d) { Stop-Process -Id $d -ErrorAction SilentlyContinue }
    Start-Sleep 1
}
$script:GitExe = (Get-Command git.exe -CommandType Application -ErrorAction Stop | Select-Object -First 1).Source
function RepoGit([string]$Repo) { & $script:GitExe -C $Repo -c user.name=t -c user.email=t@example.invalid -c commit.gpgsign=false @args 2>$null }
