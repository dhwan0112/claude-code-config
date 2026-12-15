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
