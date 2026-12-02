# How long the desktop has had no keyboard or mouse input, for the Windows GUI scripts. Dot-source it:
#
#   . scripts\e2e\windows\idle.ps1
#   Get-HaettyIdleSeconds          # seconds since the last input of this session's desktop
#   Get-HaettyIdleMs NOW LAST      # the same from two GetTickCount values (wraps at 2^32 ms)
#
# GetLastInputInfo stamps input with GetTickCount, which counts the time the PC slept. [Environment]::TickCount in
# PowerShell 7 (.NET 7 and later) does not, so the two drift apart by every sleep: never mix them (tools\gate.ps1
# refuses [Environment]::TickCount in a script).
if (-not ('HaettyIdle' -as [type])) {
    Add-Type -TypeDefinition @'
using System; using System.Runtime.InteropServices;
public static class HaettyIdle {
  [StructLayout(LayoutKind.Sequential)] public struct LII { public uint cbSize; public uint dwTime; }
  [DllImport("user32.dll")] static extern bool GetLastInputInfo(ref LII p);
  [DllImport("kernel32.dll")] public static extern uint GetTickCount();
  public static uint LastInput() { LII l = new LII(); l.cbSize = 8; GetLastInputInfo(ref l); return l.dwTime; }
  public static uint Since(uint now, uint last) { return unchecked(now - last); }
}
'@
}

function Get-HaettyIdleMs([uint32]$Now, [uint32]$Last) { [HaettyIdle]::Since($Now, $Last) }

function Get-HaettyIdleSeconds {
    [int]([HaettyIdle]::Since([HaettyIdle]::GetTickCount(), [HaettyIdle]::LastInput()) / 1000)
}
