param([Parameter(Mandatory = $true)][string]$Exe)
. (Join-Path $PSScriptRoot "lib.ps1")
. (Join-Path $PSScriptRoot "kit.ps1")
$W = New-HaettyRun "remap"
if (-not $W) { throw "remap.ps1: no run folder (lib.ps1 failed)" }
"restore-tabs = false" | Set-Content "$W\cfg\config" -Encoding ascii
if (-not ('HaettyGrab' -as [type])) {
    Add-Type -TypeDefinition @'
using System; using System.Runtime.InteropServices;
public static class HaettyGrab {
  [DllImport("user32.dll")] static extern IntPtr GetDC(IntPtr w);
  [DllImport("user32.dll")] static extern int ReleaseDC(IntPtr w, IntPtr dc);
  [DllImport("gdi32.dll")] static extern IntPtr CreateCompatibleDC(IntPtr dc);
  [DllImport("gdi32.dll")] static extern IntPtr CreateCompatibleBitmap(IntPtr dc, int w, int h);
  [DllImport("gdi32.dll")] static extern IntPtr SelectObject(IntPtr dc, IntPtr o);
  [DllImport("gdi32.dll")] static extern bool BitBlt(IntPtr d, int x, int y, int w, int h, IntPtr s, int sx, int sy, uint op);
  [DllImport("gdi32.dll")] static extern int GetDIBits(IntPtr dc, IntPtr bm, uint start, uint lines, int[] bits, byte[] info, uint usage);
  [DllImport("gdi32.dll")] static extern bool DeleteObject(IntPtr o);
  [DllImport("gdi32.dll")] static extern bool DeleteDC(IntPtr dc);
  public static int[] Take(int x, int y, int w, int h) {
    IntPtr screen = GetDC(IntPtr.Zero), mem = CreateCompatibleDC(screen), bm = CreateCompatibleBitmap(screen, w, h);
    IntPtr old = SelectObject(mem, bm);
    BitBlt(mem, 0, 0, w, h, screen, x, y, 0x00CC0020);
    SelectObject(mem, old);
    byte[] info = new byte[40];
    BitConverter.GetBytes(40).CopyTo(info, 0); BitConverter.GetBytes(w).CopyTo(info, 4); BitConverter.GetBytes(-h).CopyTo(info, 8);
    BitConverter.GetBytes((short)1).CopyTo(info, 12); BitConverter.GetBytes((short)32).CopyTo(info, 14);
    int[] px = new int[w * h];
    GetDIBits(mem, bm, 0, (uint)h, px, info, 0);
    DeleteObject(bm); DeleteDC(mem); ReleaseDC(IntPtr.Zero, screen);
    for (int i = 0; i < px.Length; i++) px[i] &= 0xFFFFFF;
    return px;
  }
  public static int Differ(int[] a, int[] c, int count) {
    if (a.Length != c.Length) return -1;
    int lim = count > 0 ? Math.Min(a.Length, count) : a.Length;
    int n = 0; for (int i = 0; i < lim; i++) if (a[i] != c[i]) n++;
    return n;
  }
  public static int Ink(int[] a) {
    int n = 0; for (int i = 0; i < a.Length; i++) if (a[i] != a[0]) n++;
    return n;
  }
}
'@
}
$prog = @'
$e = [char]27
$o = [Console]::OpenStandardOutput()
$b = [Text.UTF8Encoding]::new($false).GetBytes("remap check`r`nline two`r`n$e[7m reverse $e[0m`r`n"); $o.Write($b, 0, $b.Length); $o.Flush()
Start-Sleep 600
'@
[IO.File]::WriteAllText("$W\prog.ps1", $prog, (New-Object Text.UTF8Encoding $false))
$ps5 = Join-Path $env:SystemRoot "System32\WindowsPowerShell\v1.0\powershell.exe"
function Grab {
    if (-not (Front)) { throw "remap.ps1: the window is not in front" }
    Start-Sleep -Milliseconds 300
    $p = New-Object HW+PT; [void][HW]::ClientToScreen($script:Gui.MainWindowHandle, [ref]$p)
    $cs = Client-Size
    $script:Rect = @($p.x, $p.y, $cs[0], $cs[1])
    [HaettyGrab]::Take($p.x, $p.y, $cs[0], $cs[1])
}

try {
Open-Gui 50 8 $ps5 @("-NoProfile", "-ExecutionPolicy", "Bypass", "-File", "$W\prog.ps1") $W
Start-Sleep 1
Guard-Pointer "the move away"
Pointer-To ($script:WW + 40) ($script:WH + 40); Mark-Sent
$before = Grab
$ink = [HaettyGrab]::Ink($before)
if ($ink -gt 100) { Ok "window painted before the minimize ($ink px of text)" } else { Bad "first frame" "$ink px" }
foreach ($round in 1, 2) {
    if (Someone-Active) { Stop-ForInput "round $round not done" }
    [void][HW]::ShowWindow($script:Gui.MainWindowHandle, 6); Mark-Sent; Start-Sleep -Milliseconds 700
    $gone = [HaettyGrab]::Take($script:Rect[0], $script:Rect[1], $script:Rect[2], $script:Rect[3])
    $dg = [HaettyGrab]::Differ($before, $gone, 0)
    if ([HW]::IsIconic($script:Gui.MainWindowHandle) -and $dg -gt 100) { Ok "minimized ${round}: the window's place on the screen shows something else ($dg px differ)" } else { Bad "minimized ${round}" "iconic $([HW]::IsIconic($script:Gui.MainWindowHandle)), $dg px differ" }
    [void][HW]::ShowWindow($script:Gui.MainWindowHandle, 9); Mark-Sent; Start-Sleep 1
    $after = Grab
    $barPx = $script:Rect[2] * [Math]::Min($script:Rect[3], $script:OY + 8 * $script:CH)
    $d = [HaettyGrab]::Differ($before, $after, $barPx)
    if ($d -eq 0) { Ok "restore ${round}: the whole window painted again (above the system bar's row)" } else { Bad "restore ${round}" "$d px differ from before" }
}
} catch { Script-Error $_ } finally { Stop-All }
Total "remap (Windows)"
Complete-HaettyRun (Get-HaettyFailed)
exit (Get-HaettyFailed)
