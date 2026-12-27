param([Parameter(Mandatory = $true)][string]$Exe)
. (Join-Path $PSScriptRoot "lib.ps1")
. (Join-Path $PSScriptRoot "kit.ps1")
$W = New-HaettyRun "links"
if (-not $W) { throw "links.ps1: no run folder (lib.ps1 failed)" }
$env:HAETTY_DUMP_FRAME = "$W\f.ppm"
"restore-tabs = false" | Set-Content "$W\cfg\config" -Encoding ascii
if (-not ('HaettyInk' -as [type])) {
    Add-Type -TypeDefinition @'
public static class HaettyInk {
  public static int Count(string p, int x0, int y0, int w, int h) {
    byte[] b; try { b = System.IO.File.ReadAllBytes(p); } catch (System.IO.IOException) { return -1; }
    int i0 = 0; string[] tok = new string[4];
    for (int t = 0; t < 4; t++) {
      while (i0 < b.Length && b[i0] <= 32) i0++;
      int s = i0; while (i0 < b.Length && b[i0] > 32) i0++;
      if (i0 >= b.Length) return -1;
      tok[t] = System.Text.Encoding.ASCII.GetString(b, s, i0 - s);
    }
    int fw = int.Parse(tok[1]), fh = int.Parse(tok[2]), o = i0 + 1;
    if (tok[0] != "P6" || b.Length != o + 3 * fw * fh) return -1;
    int n = 0; byte r0 = b[o], g0 = b[o + 1], b0 = b[o + 2];
    for (int y = y0; y < y0 + h && y < fh; y++)
      for (int x = x0; x < x0 + w && x < fw; x++) {
        int i = o + 3 * (y * fw + x);
        if (b[i] != r0 || b[i + 1] != g0 || b[i + 2] != b0) n++;
      }
    return n;
  }
}
'@
}
$opened = "$W\opened"
$src = @"
using System; using System.IO;
public static class LinkOpener { public static void Main(string[] a) { File.AppendAllText(@"$opened", (a.Length > 0 ? a[0] : "") + "\n"); } }
"@
[IO.File]::WriteAllText("$W\opener.cs", $src)
$ps5 = Join-Path $env:SystemRoot "System32\WindowsPowerShell\v1.0\powershell.exe"
& $ps5 -NoProfile -NonInteractive -Command "Add-Type -TypeDefinition ([IO.File]::ReadAllText('$W\opener.cs')) -OutputAssembly '$W\bin\opener.exe' -OutputType WindowsApplication" | Out-Null
if (-not (Test-Path "$W\bin\opener.exe")) { throw "links.ps1: the opener was not built" }
$env:HAETTY_LINK_OPENER = "$W\bin\opener.exe"
$prog = @'
$e = [char]27
$o = [Console]::OpenStandardOutput()
function Write-Bytes([string]$t) { $b = [Text.UTF8Encoding]::new($false).GetBytes($t); $o.Write($b, 0, $b.Length); $o.Flush() }
Write-Bytes "$e]8;;https://example.invalid/real$e\click here$e]8;;$e\ plain`r`n"
Write-Bytes "$e]8;;ssh://host/x$e\ssh link$e]8;;$e\`r`n"
Write-Bytes "$e[4mone$e[0m $e[4:2mtwo$e[0m $e[4:3mthree$e[0m $e[4:4mfour$e[0m $e[4:5mfive$e[0m $e[4:3;58;2;224;64;64mred$e[0m`r`n"
Write-Bytes "$e]8;id=n;file:///C:/e2e-links/notes.txt$e\notes$e]8;;$e\`r`n"
Start-Sleep 600
'@
[IO.File]::WriteAllText("$W\prog.ps1", $prog, (New-Object Text.UTF8Encoding $false))
function Ink([int]$Col, [int]$Row, [int]$Cols) { [HaettyInk]::Count("$W\f.ppm", $script:OX + $Col * $script:CW, $script:OY + $Row * $script:CH, $Cols * $script:CW, $script:CH) }
function Opened { if (Test-Path $opened) { @(Get-Content $opened -Encoding utf8 | Where-Object { $_ }) } else { @() } }
function Hover([int]$Col, [int]$Row) { Guard-Pointer "the hover"; Pointer-To (Cell-X $Col) (Cell-Y $Row); Mark-Sent; Start-Sleep -Milliseconds 700 }

try {
Open-Gui 60 10 $ps5 @("-NoProfile", "-ExecutionPolicy", "Bypass", "-File", "$W\prog.ps1") $W
Start-Sleep 2
Hover 50 6; Snap links-plain
function Foot { (Ink 0 9 6) + (Ink 0 10 6) }
$a0 = Ink 0 0 10; $b0 = Foot
if ($b0 -eq 0) { Ok "no link shown away from links (the hint place and the row above it empty)" } else { Bad "bottom row" "$b0 px" }
Hover 3 0; Snap links-hover
$a1 = Ink 0 0 10; $b1 = Foot
if ($a1 -gt $a0) { Ok "hover underlines the link ($a0 -> $a1 px)" } else { Bad "hover underline" "$a0 -> $a1" }
if ($b1 -gt 0) { Ok "hover shows the target in the bar row's hint place, or the row above when it does not fit ($b1 px)" } else { Bad "hover target" "$b1 px" }
Click-Cell 3 0 "" 700
if ((Opened).Count -eq 0) { Ok "a plain click opens nothing" } else { Bad "plain click" ((Opened) -join ", ") }
Click-Cell 3 0 "ctrl" 1000
$o = @(Opened)
if ($o.Count -eq 1 -and $o[0] -eq "https://example.invalid/real") { Ok "Ctrl+click opens the https target" } else { Bad "Ctrl+click" ($o -join ", ") }
Remove-Item $opened -ErrorAction SilentlyContinue
Hover 2 1
Click-Cell 2 1 "ctrl" 1000; Snap links-refused
if ((Opened).Count -eq 0) { Ok "an ssh: link is not opened" } else { Bad "ssh" ((Opened) -join ", ") }
Hover 2 3
Click-Cell 2 3 "ctrl" 1000
$o = @(Opened)
if ($o.Count -eq 1 -and $o[0] -eq "file:///C:/e2e-links/notes.txt") { Ok "Ctrl+click opens the file target" } else { Bad "file" ($o -join ", ") }
Hover 50 6; Snap links-underlines
$u = @(0, 4, 8, 14, 19) | ForEach-Object { Ink $_ 2 3 }
if (@($u | Where-Object { $_ -gt 0 }).Count -eq 5) { Ok "the five underline styles are drawn ($($u -join ', ') px)" } else { Bad "underlines" ($u -join ", ") }
$n = Log-Count "link: opened"
$leak = @(Select-String -Path "$W\gui.log" -Pattern "example.invalid|notes.txt|host/x" -ErrorAction SilentlyContinue).Count
if ($n -eq 2) { Ok "log: two links opened" } else { Bad "log opened" "$n" }
if ($leak -eq 0) { Ok "log: no target" } else { Bad "log leak" "$leak line(s)" }
} catch { Script-Error $_ } finally { Stop-All }
Total "links (Windows)"
Complete-HaettyRun (Get-HaettyFailed)
exit (Get-HaettyFailed)
