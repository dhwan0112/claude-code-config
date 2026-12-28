param(
    [Parameter(Mandatory = $true)][string]$Exe,
    [string]$Out = "",
    [double]$Pt = 12
)
$ErrorActionPreference = "Continue"
$env:HAETTY_E2E_QUIET = "1"
$origExe = (Resolve-Path -LiteralPath $Exe).ProviderPath
. (Join-Path $PSScriptRoot "lib.ps1")

$script:RunStart = (Get-Date).AddSeconds(-2)
$script:Aborted = $false
$script:OwnedByPid = @{}

$W = New-HaettyRun "dumpsample" -NoDesktop
if (-not $W) { throw "dump-sample.ps1: no run folder (lib.ps1 failed)" }
$W = (Get-Item -LiteralPath $W).FullName

if ($Out) {
    $Out = [IO.Path]::GetFullPath($Out)
    Assert-HaettyPath $Out
} else {
    $Out = "$W\out\sample"
}
$outDir = Split-Path -Parent $Out
if ($outDir) {
    Assert-HaettyPath $outDir
    New-Item -ItemType Directory -Force $outDir | Out-Null
}

Copy-Item -LiteralPath $origExe "$W\bin\haetty.exe" -Force -ErrorAction Stop
$origHeadless = Join-Path (Split-Path $origExe) "haetty-headless.exe"
if (Test-Path -LiteralPath $origHeadless -PathType Leaf) {
    Copy-Item -LiteralPath $origHeadless "$W\bin\haetty-headless.exe" -Force -ErrorAction Stop
}
$Exe = "$W\bin\haetty.exe"

$cfgDir = "$W\dump-cfg-$PID"
$dumpPpm = "$W\dump-$PID.ppm"
$outLog = "$Out.log"
$outPng = "$Out.png"
$outPng3 = "$Out-x3.png"
foreach ($d in $cfgDir, "$W\appdata", "$W\localappdata") {
    New-Item -ItemType Directory -Force $d | Out-Null
}
foreach ($k in "HAETTY_WINDOW", "HAETTY_ATTACH", "SSH_CONNECTION", "SSH_CLIENT", "SSH_TTY") {
    Remove-Item "env:$k" -ErrorAction SilentlyContinue
}
Remove-Item -LiteralPath $dumpPpm, "$Out.ppm", $outLog, $outPng, $outPng3 -Force -ErrorAction SilentlyContinue
$env:APPDATA = "$W\appdata"
$env:LOCALAPPDATA = "$W\localappdata"
$env:HAETTY_CONFIG_DIR = $cfgDir
$env:HAETTY_LOG = "info"
$env:HAETTY_LOG_FILE = $outLog
$env:HAETTY_DUMP_FRAME = $dumpPpm

function Write-Lf([string]$Path, [string]$Text) {
    $parent = Split-Path -Parent $Path
    if ($parent) { New-Item -ItemType Directory -Force $parent | Out-Null }
    [IO.File]::WriteAllText($Path, ($Text -replace "`r`n", "`n"), (New-Object Text.UTF8Encoding $false))
}

if (-not ('SamplePpmPng' -as [type])) {
    Add-Type -TypeDefinition @'
using System;
using System.Collections.Generic;
using System.IO;
using System.IO.Compression;
using System.Text;
public static class SamplePpmPng {
  static uint[] crcTab;
  static uint Crc32(byte[] a, byte[] b) {
    if (crcTab == null) {
      crcTab = new uint[256];
      for (uint n = 0; n < 256; n++) {
        uint c = n;
        for (int k = 0; k < 8; k++) c = (c & 1) != 0 ? (0xEDB88320u ^ (c >> 1)) : (c >> 1);
        crcTab[n] = c;
      }
    }
    uint v = 0xFFFFFFFFu;
    for (int i = 0; i < a.Length; i++) v = crcTab[(v ^ a[i]) & 0xFF] ^ (v >> 8);
    for (int i = 0; i < b.Length; i++) v = crcTab[(v ^ b[i]) & 0xFF] ^ (v >> 8);
    return v ^ 0xFFFFFFFFu;
  }
  static uint Adler32(byte[] d) {
    uint s1 = 1, s2 = 0;
    int i = 0;
    while (i < d.Length) {
      int end = Math.Min(i + 5552, d.Length);
      while (i < end) { s1 += d[i++]; s2 += s1; }
      s1 %= 65521; s2 %= 65521;
    }
    return (s2 << 16) | s1;
  }
  static void Be32(Stream s, uint v) {
    s.WriteByte((byte)(v >> 24)); s.WriteByte((byte)(v >> 16));
    s.WriteByte((byte)(v >> 8)); s.WriteByte((byte)v);
  }
  static void Chunk(Stream s, string kind, byte[] data) {
    byte[] kb = Encoding.ASCII.GetBytes(kind);
    Be32(s, (uint)data.Length);
    s.Write(kb, 0, kb.Length);
    if (data.Length > 0) s.Write(data, 0, data.Length);
    Be32(s, Crc32(kb, data));
  }
  static byte[] ReadPpm(string ppmPath, out int dataOffset, out int w, out int h) {
    dataOffset = 0; w = 0; h = 0;
    if (!File.Exists(ppmPath)) return null;
    byte[] b;
    try {
      using (FileStream fs = new FileStream(ppmPath, FileMode.Open, FileAccess.Read, FileShare.ReadWrite | FileShare.Delete)) {
        using (MemoryStream ms = new MemoryStream()) { fs.CopyTo(ms); b = ms.ToArray(); }
      }
    } catch (IOException) { return null; }
    int i = 0;
    string[] tok = new string[4];
    for (int t = 0; t < 4; t++) {
      while (i < b.Length && b[i] <= 32) i++;
      int st = i;
      while (i < b.Length && b[i] > 32) i++;
      if (i >= b.Length) return null;
      tok[t] = Encoding.ASCII.GetString(b, st, i - st);
    }
    int o = i + 1;
    if (tok[0] != "P6" || !int.TryParse(tok[1], out w) || !int.TryParse(tok[2], out h) || w <= 0 || h <= 0) return null;
    if (b.Length != o + 3 * w * h) return null;
    dataOffset = o;
    return b;
  }
  public static string FrameDimensions(string ppmPath) {
    int o, w, h;
    if (ReadPpm(ppmPath, out o, out w, out h) == null) return "";
    return w + "x" + h;
  }
  public static int RowBandColors(string ppmPath, int yStart, int yEnd) {
    int o, w, h;
    byte[] b = ReadPpm(ppmPath, out o, out w, out h);
    if (b == null || yStart < 0 || yEnd > h || yStart >= yEnd) return 0;
    HashSet<int> seen = new HashSet<int>();
    int startIdx = o + 3 * yStart * w;
    int endIdx = o + 3 * yEnd * w;
    for (int k = startIdx; k + 2 < endIdx; k += 3) {
      seen.Add((b[k] << 16) | (b[k + 1] << 8) | b[k + 2]);
    }
    return seen.Count;
  }
  public static string Convert(string ppmPath, string pngPath, int scale) {
    if (scale < 1 || !File.Exists(ppmPath)) return "";
    byte[] b;
    try {
      using (FileStream fs = new FileStream(ppmPath, FileMode.Open, FileAccess.Read, FileShare.ReadWrite | FileShare.Delete)) {
        using (MemoryStream ms = new MemoryStream()) { fs.CopyTo(ms); b = ms.ToArray(); }
      }
    } catch (IOException) { return ""; }
    int i = 0;
    string[] tok = new string[4];
    for (int t = 0; t < 4; t++) {
      while (i < b.Length && b[i] <= 32) i++;
      int st = i;
      while (i < b.Length && b[i] > 32) i++;
      if (i >= b.Length) return "";
      tok[t] = Encoding.ASCII.GetString(b, st, i - st);
    }
    int o = i + 1;
    int w, h;
    if (tok[0] != "P6" || !int.TryParse(tok[1], out w) || !int.TryParse(tok[2], out h) || w <= 0 || h <= 0) return "";
    if (b.Length != o + 3 * w * h) return "";
    int ow = w * scale, oh = h * scale;
    int stride = 1 + 3 * ow;
    byte[] raw = new byte[oh * stride];
    for (int oy = 0; oy < oh; oy++) {
      int sy = oy / scale;
      int dst = oy * stride;
      raw[dst++] = 0;
      int rowOff = o + 3 * sy * w;
      for (int ox = 0; ox < ow; ox++) {
        int src = rowOff + 3 * (ox / scale);
        raw[dst++] = b[src];
        raw[dst++] = b[src + 1];
        raw[dst++] = b[src + 2];
      }
    }
    byte[] idat;
    using (MemoryStream z = new MemoryStream()) {
      z.WriteByte(0x78); z.WriteByte(0x9C);
      using (DeflateStream ds = new DeflateStream(z, CompressionMode.Compress, true)) { ds.Write(raw, 0, raw.Length); }
      Be32(z, Adler32(raw));
      idat = z.ToArray();
    }
    byte[] ihdr = new byte[13];
    ihdr[0] = (byte)(ow >> 24); ihdr[1] = (byte)(ow >> 16); ihdr[2] = (byte)(ow >> 8); ihdr[3] = (byte)ow;
    ihdr[4] = (byte)(oh >> 24); ihdr[5] = (byte)(oh >> 16); ihdr[6] = (byte)(oh >> 8); ihdr[7] = (byte)oh;
    ihdr[8] = 8; ihdr[9] = 2; ihdr[10] = 0; ihdr[11] = 0; ihdr[12] = 0;
    using (MemoryStream png = new MemoryStream()) {
      byte[] sig = new byte[] { 137, 80, 78, 71, 13, 10, 26, 10 };
      png.Write(sig, 0, sig.Length);
      Chunk(png, "IHDR", ihdr);
      Chunk(png, "IDAT", idat);
      Chunk(png, "IEND", new byte[0]);
      File.WriteAllBytes(pngPath, png.ToArray());
    }
    return ow + "x" + oh;
  }
}
'@
}

$sampleSrc = @'
using System;
using System.Runtime.InteropServices;
using System.Text;
using System.Threading;
public static class DumpSampleProg {
  [DllImport("kernel32.dll")] static extern bool SetConsoleOutputCP(uint cp);
  public static int Main() {
    SetConsoleOutputCP(65001);
    Console.OutputEncoding = new UTF8Encoding(false);
    Console.Write("\uD55C\uAE00 \uC785\uB825 \uD14C\uC2A4\uD2B8 ok\r\n");
    Console.Write("A\uD55CB \u6C34\u4E00\u3002\uFF0C\u300C\u300D\u3131\u314F \uBDC1\r\n");
    Console.Write("\u2500\u2502\u250C\u2510 \u23F8 \u23F8\uFE0F \u26A0 \u2714 \uD83D\uDE00\r\n");
    Console.Out.Flush();
    Thread.Sleep(60000);
    return 0;
  }
}
'@

$ps5 = Join-Path $env:SystemRoot "System32\WindowsPowerShell\v1.0\powershell.exe"
$SampleProgExe = "$W\bin\sample-prog.exe"
Remove-Item -LiteralPath $SampleProgExe -Force -ErrorAction SilentlyContinue
Write-Lf "$W\sample-prog.cs" $sampleSrc
& $ps5 -NoProfile -NonInteractive -Command "Add-Type -TypeDefinition ([IO.File]::ReadAllText('$W\sample-prog.cs')) -OutputAssembly '$SampleProgExe' -OutputType ConsoleApplication" | Out-Null
if (-not (Test-Path -LiteralPath $SampleProgExe -PathType Leaf)) { throw "dump-sample.ps1: failed to compile $SampleProgExe" }

function Read-ProcPath([System.Diagnostics.Process]$Proc) {
    for ($try = 0; $try -lt 10; $try++) {
        try {
            $path = $Proc.MainModule.FileName
            if ($path) { return $path }
        } catch {}
        if ($try -eq 0) {
            try {
                $cim = Get-CimInstance Win32_Process -Filter "ProcessId = $($Proc.Id)" -ErrorAction SilentlyContinue
                if ($cim -and $cim.ExecutablePath) { return [string]$cim.ExecutablePath }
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
            $cim = Get-CimInstance Win32_Process -Filter "ProcessId = $PidVal" -ErrorAction SilentlyContinue
            if (-not $cim -or [int]$cim.ParentProcessId -ne $WantParent) {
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
    while ((Get-Date) -lt $end) { if (& $Cond) { return $true }; Start-Sleep -Milliseconds 200 }
    [bool](& $Cond)
}
function Kill-Handle([int]$PidVal) {
    if ($PidVal -le 0 -or -not $script:OwnedByPid.ContainsKey($PidVal)) { return $false }
    $pr = $script:OwnedByPid[$PidVal]
    try { if (-not $pr.HasExited) { $pr.Kill() } } catch {}
    Wait-For 10 { try { $pr.HasExited } catch { $true } }
}
function Teardown {
    Track-RunProcs
    Capture-Children
    foreach ($wp in @(Get-CimInstance Win32_Process | Where-Object { $_.ExecutablePath -and $_.ExecutablePath -ieq $Exe -and "$($_.CommandLine)" -notmatch '\bdaemon\b' })) {
        $wid = [int]$wp.ProcessId
        Track-Pid $wid $script:RunStart "$W\"
        [void](Kill-Handle $wid)
    }
    $d = Daemon-Pid
    Capture-Children
    if ($d -gt 0 -and $script:OwnedByPid.ContainsKey($d)) { [void](Kill-Handle $d) }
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

function Log-Lines {
    if (-not (Test-Path -LiteralPath $outLog)) { return @() }
    try {
        $fs = [IO.File]::Open($outLog, "Open", "Read", "ReadWrite, Delete")
        try { @((New-Object IO.StreamReader $fs, ([Text.Encoding]::UTF8)).ReadToEnd() -split "`r?`n") } finally { $fs.Dispose() }
    } catch [IO.IOException] { @() }
}
$script:LastScreenErr = ""
function Read-ScreenUtf8([string]$SessionId) {
    $psi = New-Object System.Diagnostics.ProcessStartInfo
    $psi.FileName = $Exe
    [void]$psi.ArgumentList.Add("screen")
    [void]$psi.ArgumentList.Add($SessionId)
    $psi.UseShellExecute = $false
    $psi.CreateNoWindow = $true
    $psi.RedirectStandardOutput = $true
    $psi.RedirectStandardError = $true
    $psi.StandardOutputEncoding = [Text.Encoding]::UTF8
    $psi.StandardErrorEncoding = [Text.Encoding]::UTF8
    $psi.Environment["HAETTY_LOG"] = "warn"
    $cli = [System.Diagnostics.Process]::Start($psi)
    try {
        $text = $cli.StandardOutput.ReadToEndAsync()
        $errText = $cli.StandardError.ReadToEndAsync()
        if (-not $cli.WaitForExit(10000)) {
            $cli.Kill()
            Bad "haetty screen" "not done in 10 s; stopped (gone: $($cli.WaitForExit(5000)))"
            return ""
        }
        if (-not ($text.Wait(5000) -and $errText.Wait(5000))) { Bad "haetty screen" "its output did not end 5 s after it"; return "" }
        $screenText = [string]$text.Result
        if ($cli.ExitCode -ne 0 -or $errText.Result.Trim()) {
            $script:LastScreenErr = $errText.Result.Trim()
        } else {
            $script:LastScreenErr = ""
        }
        $screenText
    } finally {
        $cli.Dispose()
    }
}
$script:SampleLine1 = "$([char]0xD55C)$([char]0xAE00) $([char]0xC785)$([char]0xB825) $([char]0xD14C)$([char]0xC2A4)$([char]0xD2B8) ok"
$script:SampleLine2 = "A$([char]0xD55C)B $([char]0x6C34)$([char]0x4E00)$([char]0x3002)$([char]0xFF0C)$([char]0x300C)$([char]0x300D)$([char]0x3131)$([char]0x314F) $([char]0xBDC1)"
$script:SampleBoxes = "$([char]0x2500)$([char]0x2502)$([char]0x250C)$([char]0x2510)"
$script:SamplePause = [string][char]0x23F8
$script:SampleWarn = [string][char]0x26A0
$script:SampleCheck = [string][char]0x2714
$script:SampleSmile = [char]::ConvertFromUtf32(0x1F600)
function Session-ScreenReady {
    $st = Status-Obj
    if (-not $st -or -not $st.sessions -or -not @($st.sessions).Count) { return $false }
    $sid = [string]@($st.sessions)[0].id
    if (-not $sid) { return $false }
    $scr = Read-ScreenUtf8 $sid
    $scr.Contains($script:SampleLine1) -and $scr.Contains($script:SampleLine2) -and
        $scr.Contains($script:SampleBoxes) -and $scr.Contains($script:SamplePause) -and
        $scr.Contains($script:SampleWarn) -and $scr.Contains($script:SampleCheck) -and
        $scr.Contains($script:SampleSmile)
}

function Measure-TopThreeRows {
    $dim = [SamplePpmPng]::FrameDimensions($dumpPpm)
    if ($dim -notmatch '^(\d+)x(\d+)$') { return $null }
    $frameW = [int]$Matches[1]
    $frameH = [int]$Matches[2]
    $winLine = @(Log-Lines | Where-Object { $_ -match 'window:\s+\d+x\d+\s+px asked for a \d+x\d+ grid at scale [0-9.]+' } | Select-Object -First 1)
    if (-not $winLine.Count) { return $null }
    if ($winLine[0] -notmatch 'window:\s+(\d+)x(\d+)\s+px asked for a (\d+)x(\d+) grid at scale ([0-9.]+)') { return $null }
    $askedW = [int]$Matches[1]
    $askedH = [int]$Matches[2]
    $gridRows = [int]$Matches[4]
    $scaleStr = $Matches[5]
    $scaleVal = [double]::Parse($scaleStr, [Globalization.CultureInfo]::InvariantCulture)
    $padY = [int][Math]::Round(6.0 * $scaleVal, [MidpointRounding]::AwayFromZero)
    if ($gridRows -lt 3 -or $askedH -le (2 * $padY)) { return $null }
    $cellH = [int](($askedH - (2 * $padY)) / $gridRows)
    if ($cellH -le 0 -or (($gridRows * $cellH) + (2 * $padY)) -ne $askedH) { return $null }
    $gridH = $gridRows * $cellH
    if ($frameH -lt (3 * $cellH)) { return $null }
    $originY = if ($frameH -gt $gridH) { [int](($frameH - $gridH) / 2) } else { 0 }
    if (($originY + (3 * $cellH)) -gt $frameH) { return $null }
    $y0a = $originY; $y0b = $originY + $cellH
    $y1a = $y0b; $y1b = $originY + (2 * $cellH)
    $y2a = $y1b; $y2b = $originY + (3 * $cellH)
    $c0 = [SamplePpmPng]::RowBandColors($dumpPpm, $y0a, $y0b)
    $c1 = [SamplePpmPng]::RowBandColors($dumpPpm, $y1a, $y1b)
    $c2 = [SamplePpmPng]::RowBandColors($dumpPpm, $y2a, $y2b)
    [pscustomobject]@{
        FrameDim = "${frameW}x${frameH}"
        AskedDim = "${askedW}x${askedH}"
        Scale    = $scaleStr
        PadY     = $padY
        OriginY  = $originY
        CellH    = $cellH
        Bands    = "[${y0a}..${y0b})=${c0}, [${y1a}..${y1b})=${c1}, [${y2a}..${y2b})=${c2}"
        AllMulti = (($c0 -gt 1) -and ($c1 -gt 1) -and ($c2 -gt 1))
    }
}

try {
    Write-Lf "$cfgDir\config" "observe-new-tabs = true`n"
    $ptArg = $Pt.ToString([Globalization.CultureInfo]::InvariantCulture)
    $words = @($Exe, "--restore-tabs", "false", "--start-folder", "launch", "--font-size", $ptArg, "--cols", "40", "--rows", "6") + (Engine-Args) + @($SampleProgExe)
    $guiProc = Start-Quiet $words $W
    Track-Proc $guiProc $Exe

    $ready = Wait-For 20 {
        if (((Daemon-Pid) -le 0) -or (-not (Session-ScreenReady))) { return $false }
        $m = Measure-TopThreeRows
        ($null -ne $m) -and $m.AllMulti
    }
    Track-RunProcs
    Capture-Children
    Start-Sleep -Milliseconds 600
    $rowInfo = Measure-TopThreeRows
    if ($null -ne $rowInfo) {
        Write-Host "INFO frame: $($rowInfo.FrameDim) px (asked $($rowInfo.AskedDim) at scale $($rowInfo.Scale), pad_y=$($rowInfo.PadY), origin_y=$($rowInfo.OriginY), cell_h=$($rowInfo.CellH)); top 3 row bands colours: $($rowInfo.Bands)"
    }
    if ($ready -and ($null -ne $rowInfo) -and $rowInfo.AllMulti) {
        Ok "rendered Hangul, CJK, box-drawing and emoji sample frame at ${ptArg}pt (top 3 row bands $($rowInfo.Bands))"
    } else {
        $diag = if ($null -ne $rowInfo) { "frame=$($rowInfo.FrameDim) cell_h=$($rowInfo.CellH) bands=$($rowInfo.Bands)" } else { "no valid frame or layout log" }
        if ($script:LastScreenErr) { $diag += " screenErr='$($script:LastScreenErr)'" }
        Bad "sample frame" "ready=$ready $diag"
    }

    Copy-Item -LiteralPath $dumpPpm "$Out.ppm" -Force -ErrorAction Stop
    $dim1 = [SamplePpmPng]::Convert("$Out.ppm", $outPng, 1)
    $dim3 = [SamplePpmPng]::Convert("$Out.ppm", $outPng3, 3)
    Remove-Item -LiteralPath "$Out.ppm" -Force -ErrorAction SilentlyContinue

    $wantDim3 = ""
    if ($dim1 -match '^(\d+)x(\d+)$') {
        $wantDim3 = "$(3 * [int]$Matches[1])x$(3 * [int]$Matches[2])"
    }
    if ($dim1 -and (Test-Path -LiteralPath $outPng -PathType Leaf) -and ((Get-Item -LiteralPath $outPng).Length -gt 64)) {
        Ok "wrote 1x PNG $outPng ($dim1)"
    } else {
        Bad "1x PNG" "dim='$dim1' file='$outPng'"
    }
    if ($wantDim3 -and ($dim3 -ceq $wantDim3) -and (Test-Path -LiteralPath $outPng3 -PathType Leaf) -and ((Get-Item -LiteralPath $outPng3).Length -gt 64) -and (-not (Test-Path -LiteralPath "$Out.ppm"))) {
        Ok "wrote 3x PNG $outPng3 ($dim3) and removed temporary .ppm"
    } else {
        Bad "3x PNG" "dim='$dim3' want='$wantDim3' file='$outPng3'"
    }

    [void](Kill-Handle $guiProc.Id)
    $fontLines = @(Log-Lines | Where-Object { $_.Contains("font: primary") })
    foreach ($fl in $fontLines) { Write-Host "  $fl" }
    if ($fontLines.Count -ge 1) { Ok "logged primary font selection ($($fontLines.Count) line(s))" } else { Bad "font: primary" "not found in $outLog" }
    Write-Host "  -> $outPng$(if (-not $env:HAETTY_KEEP_RUN) { ' (set HAETTY_KEEP_RUN=1 to keep the run folder after a passing run)' })"
} catch {
    Bad "script error" "$($_.InvocationInfo.ScriptName):$($_.InvocationInfo.ScriptLineNumber): $($_.Exception.Message)"
} finally {
    Teardown
    Start-Sleep -Milliseconds 400
    if (-not $script:Aborted) {
        $remProcs = @(Owned-Alive)
        $liveDaemon = Daemon-Pid
        if ($remProcs.Count -eq 0 -and $liveDaemon -eq 0) { Ok "no process of this run is left" } else { Bad "leftovers" "$($remProcs.Count) process(es), daemon=$liveDaemon" }
    }
    foreach ($pr in @($script:OwnedByPid.Values)) {
        try { $pr.Dispose() } catch {}
    }
}
Total "dump-sample (Windows)"
exit (Get-HaettyFailed)
