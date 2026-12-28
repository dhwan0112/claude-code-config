param(
    [Parameter(Mandatory = $true)][string]$Exe,
    [string]$Out = ""
)
$ErrorActionPreference = "Continue"
$env:HAETTY_E2E_QUIET = "1"
$origExe = (Resolve-Path -LiteralPath $Exe).ProviderPath
. (Join-Path $PSScriptRoot "lib.ps1")
. (Join-Path $PSScriptRoot "own.ps1")

$script:RunStart = (Get-Date).AddSeconds(-2)
$script:Aborted = $false
$script:OwnedByPid = @{}

$W = New-HaettyRun "tabwidthrun" -NoDesktop
if (-not $W) { throw "tabwidth.ps1: no run folder (lib.ps1 failed)" }
$W = (Get-Item -LiteralPath $W).FullName

if ($Out) {
    $Out = [IO.Path]::GetFullPath($Out)
    Assert-HaettyPath $Out
} else {
    $Out = "$W\out"
}

Copy-Item -LiteralPath $origExe "$W\bin\haetty.exe" -Force -ErrorAction Stop
$origHeadless = Join-Path (Split-Path $origExe) "haetty-headless.exe"
if (Test-Path -LiteralPath $origHeadless -PathType Leaf) {
    Copy-Item -LiteralPath $origHeadless "$W\bin\haetty-headless.exe" -Force -ErrorAction Stop
}
$Exe = "$W\bin\haetty.exe"

foreach ($d in "$W\work", "$W\appdata", "$W\localappdata", $Out) {
    New-Item -ItemType Directory -Force $d | Out-Null
}
foreach ($k in "HAETTY_WINDOW", "HAETTY_ATTACH", "HAETTY_TITLE_BUTTONS", "SSH_CONNECTION", "SSH_CLIENT", "SSH_TTY") {
    Remove-Item "env:$k" -ErrorAction SilentlyContinue
}
$env:APPDATA = "$W\appdata"
$env:LOCALAPPDATA = "$W\localappdata"
$env:HAETTY_LOG = "debug"
$env:HAETTY_LOG_FILE = "$W\gui.log"
$env:HAETTY_DUMP_FRAME = "$W\f.ppm"

function Write-Lf([string]$Path, [string]$Text) {
    $parent = Split-Path -Parent $Path
    if ($parent) { New-Item -ItemType Directory -Force $parent | Out-Null }
    [IO.File]::WriteAllText($Path, ($Text -replace "`r`n", "`n"), (New-Object Text.UTF8Encoding $false))
}

if (-not ('TabWidthPpmPng' -as [type])) {
    Add-Type -TypeDefinition @'
using System;
using System.IO;
using System.IO.Compression;
using System.Security.Cryptography;
using System.Text;
public static class TabWidthPpmPng {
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
  static byte[] ReadCompletePpm(string ppmPath, out int dataOffset, out int w, out int h) {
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
  public static string HashComplete(string ppmPath) {
    int o, w, h;
    byte[] b = ReadCompletePpm(ppmPath, out o, out w, out h);
    if (b == null) return "";
    using (SHA256 sha = SHA256.Create()) {
      byte[] sum = sha.ComputeHash(b);
      StringBuilder sb = new StringBuilder(sum.Length * 2);
      for (int i = 0; i < sum.Length; i++) sb.Append(sum[i].ToString("x2"));
      return sb.ToString();
    }
  }
  public static string Convert(string ppmPath, string pngPath) {
    int o, w, h;
    byte[] b = ReadCompletePpm(ppmPath, out o, out w, out h);
    if (b == null) return "";
    int stride = 1 + 3 * w;
    byte[] raw = new byte[h * stride];
    for (int y = 0; y < h; y++) {
      int dst = y * stride;
      raw[dst++] = 0;
      Buffer.BlockCopy(b, o + 3 * y * w, raw, dst, 3 * w);
    }
    byte[] idat;
    using (MemoryStream z = new MemoryStream()) {
      z.WriteByte(0x78); z.WriteByte(0x9C);
      using (DeflateStream ds = new DeflateStream(z, CompressionMode.Compress, true)) { ds.Write(raw, 0, raw.Length); }
      Be32(z, Adler32(raw));
      idat = z.ToArray();
    }
    byte[] ihdr = new byte[13];
    ihdr[0] = (byte)(w >> 24); ihdr[1] = (byte)(w >> 16); ihdr[2] = (byte)(w >> 8); ihdr[3] = (byte)w;
    ihdr[4] = (byte)(h >> 24); ihdr[5] = (byte)(h >> 16); ihdr[6] = (byte)(h >> 8); ihdr[7] = (byte)h;
    ihdr[8] = 8; ihdr[9] = 2; ihdr[10] = 0; ihdr[11] = 0; ihdr[12] = 0;
    using (MemoryStream png = new MemoryStream()) {
      byte[] sig = new byte[] { 137, 80, 78, 71, 13, 10, 26, 10 };
      png.Write(sig, 0, sig.Length);
      Chunk(png, "IHDR", ihdr);
      Chunk(png, "IDAT", idat);
      Chunk(png, "IEND", new byte[0]);
      File.WriteAllBytes(pngPath, png.ToArray());
    }
    return w + "x" + h;
  }
}
'@
}

$echoSrc = @'
using System;
using System.IO;
using System.Text;
public static class TabWidthEcho {
  public static int Main() {
    Console.InputEncoding = new UTF8Encoding(false);
    Console.OutputEncoding = new UTF8Encoding(false);
    Console.Write("$ ");
    Console.Out.Flush();
    Stream sin = Console.OpenStandardInput();
    Stream sout = Console.OpenStandardOutput();
    byte[] buf = new byte[256];
    while (true) {
      int n = sin.Read(buf, 0, buf.Length);
      if (n <= 0) break;
      sout.Write(buf, 0, n);
      sout.Flush();
    }
    return 0;
  }
}
'@

$ps5 = Join-Path $env:SystemRoot "System32\WindowsPowerShell\v1.0\powershell.exe"
$EchoExe = "$W\bin\echo-tab.exe"
Remove-Item -LiteralPath $EchoExe, "$W\f.ppm", "$W\gui.log" -Force -ErrorAction SilentlyContinue
Write-Lf "$W\echo-tab.cs" $echoSrc
& $ps5 -NoProfile -NonInteractive -Command "Add-Type -TypeDefinition ([IO.File]::ReadAllText('$W\echo-tab.cs')) -OutputAssembly '$EchoExe' -OutputType ConsoleApplication" | Out-Null
if (-not (Test-Path -LiteralPath $EchoExe -PathType Leaf)) { throw "tabwidth.ps1: failed to compile $EchoExe" }

Write-Lf "$W\cfg\config" "restore-tabs = false`nsidebar = hide`nobserve-new-tabs = true`nnew-tab-program = $EchoExe`n"

function Store-Held([System.Diagnostics.Process]$Held) {
    if (-not $Held) { return }
    if ($script:OwnedByPid.ContainsKey($Held.Id)) {
        if (-not [object]::ReferenceEquals($script:OwnedByPid[$Held.Id], $Held)) { $Held.Dispose() }
        return
    }
    $script:OwnedByPid[$Held.Id] = $Held
}
function Track-Proc([System.Diagnostics.Process]$Proc, [string]$WantPath = $Exe) {
    if (-not $Proc -or $Proc.Id -le 0 -or $Proc.Id -eq $PID) { return }
    $held = Hold-Process $Proc.Id $script:RunStart -Path $WantPath
    if (-not [object]::ReferenceEquals($held, $Proc)) { try { $Proc.Dispose() } catch {} }
    Store-Held $held
}
function Track-Under([int]$PidVal, [datetime]$Since = $script:RunStart) {
    if ($PidVal -le 0 -or $PidVal -eq $PID -or $script:OwnedByPid.ContainsKey($PidVal)) { return }
    $eff = if ($Since -gt $script:RunStart) { $Since } else { $script:RunStart }
    $pr = Hold-Process $PidVal $eff
    if (-not $pr) { return }
    $file = ""
    for ($try = 0; $try -lt 40 -and -not $pr.HasExited; $try++) {
        try { $file = $pr.MainModule.FileName } catch {}
        if ($file) { break }
        Start-Sleep -Milliseconds 20
        $pr.Refresh()
    }
    if (-not $file -or -not $file.StartsWith("$W\", [StringComparison]::OrdinalIgnoreCase)) {
        $pr.Dispose()
        return
    }
    Store-Held $pr
}
function Track-RunProcs {
    $rows = @(Get-CimInstance Win32_Process -ErrorAction Stop)
    foreach ($wp in @($rows | Where-Object { $_.ExecutablePath -and $_.ExecutablePath.StartsWith("$W\", [StringComparison]::OrdinalIgnoreCase) })) {
        Track-Under ([int]$wp.ProcessId) $script:RunStart
    }
}
function Capture-Children {
    for ($round = 0; $round -lt 2; $round++) {
        $rows = @(Get-CimInstance Win32_Process -ErrorAction SilentlyContinue)
        foreach ($parent in @($script:OwnedByPid.Values)) {
            if (-not $parent) { continue }
            try { if ($parent.HasExited) { continue } } catch { continue }
            foreach ($kid in @(Hold-Children $parent $rows)) { Store-Held $kid }
        }
    }
}
function Run-CliUtf8([string[]]$Arguments) {
    $psi = New-Object System.Diagnostics.ProcessStartInfo
    $psi.FileName = $Exe
    foreach ($a in $Arguments) { [void]$psi.ArgumentList.Add($a) }
    $psi.UseShellExecute = $false
    $psi.CreateNoWindow = $true
    $psi.RedirectStandardOutput = $true
    $psi.StandardOutputEncoding = [Text.Encoding]::UTF8
    $psi.Environment["HAETTY_LOG"] = "warn"
    $cli = [System.Diagnostics.Process]::Start($psi)
    try {
        $outTask = $cli.StandardOutput.ReadToEndAsync()
        $ended = $cli.WaitForExit(30000)
        if (-not $ended) {
            try { $cli.Kill() } catch {}
            [void]$cli.WaitForExit(5000)
            Bad "haetty cli" "timed out after 30 s ($($Arguments -join ' '))"
            return ""
        }
        if ($outTask.Wait(5000)) {
            return [string]$outTask.Result
        }
        Bad "haetty cli" "stdout stayed open for 5 s ($($Arguments -join ' '))"
        ""
    } finally {
        $cli.Dispose()
    }
}
function Status-Obj {
    $raw = Run-CliUtf8 @("status", "--json")
    if (-not $raw) { return $null }
    try { $raw | ConvertFrom-Json } catch { $null }
}
function Daemon-Pid {
    $st = Status-Obj
    if ($st -and $st.daemon_pid) {
        $dp = [int]$st.daemon_pid
        Track-Under $dp $script:RunStart
        $dp
    } else { 0 }
}
function Wait-For([int]$Sec, [scriptblock]$Cond) {
    $end = (Get-Date).AddSeconds($Sec)
    while ((Get-Date) -lt $end) { if (& $Cond) { return $true }; Start-Sleep -Milliseconds 200 }
    [bool](& $Cond)
}
function Stop-WindowAndDaemon([int]$GuiPid) {
    try { Track-RunProcs } catch {}
    Capture-Children
    if ($GuiPid -gt 0 -and $script:OwnedByPid.ContainsKey($GuiPid)) {
        Stop-Held $script:OwnedByPid[$GuiPid]
        [void](Wait-For 10 { try { $script:OwnedByPid[$GuiPid].HasExited } catch { $true } })
    }
    $dp = Daemon-Pid
    Capture-Children
    if ($dp -gt 0 -and $script:OwnedByPid.ContainsKey($dp)) {
        Stop-Held $script:OwnedByPid[$dp]
        [void](Wait-For 10 { try { $script:OwnedByPid[$dp].HasExited } catch { $true } })
    }
    Start-Sleep -Milliseconds 500
}
function Teardown {
    try { Track-RunProcs } catch {}
    Capture-Children
    $rows = @(Get-CimInstance Win32_Process -ErrorAction SilentlyContinue)
    foreach ($wp in @($rows | Where-Object { $_.ExecutablePath -and $_.ExecutablePath -ieq $Exe -and "$($_.CommandLine)" -notmatch '\bdaemon\b' })) {
        Track-Under ([int]$wp.ProcessId) $script:RunStart
    }
    [void](Daemon-Pid)
    Capture-Children
    Stop-Held @($script:OwnedByPid.Values)
    foreach ($pr in @($script:OwnedByPid.Values)) {
        [void](Wait-For 5 { try { $pr.HasExited } catch { $true } })
    }
    Start-Sleep -Milliseconds 300
}

function Log-Lines {
    if (-not (Test-Path -LiteralPath "$W\gui.log")) { return @() }
    try {
        $fs = [IO.File]::Open("$W\gui.log", "Open", "Read", "ReadWrite, Delete")
        try { @((New-Object IO.StreamReader $fs, ([Text.Encoding]::UTF8)).ReadToEnd() -split "`r?`n") } finally { $fs.Dispose() }
    } catch [IO.IOException] { @() }
}
$script:WinLogStart = 0
function Win-Logs {
    $all = @(Log-Lines)
    if ($script:WinLogStart -ge $all.Count) { return @() }
    @($all[$script:WinLogStart..($all.Count - 1)])
}
function Logged([string]$Sub) {
    @(Win-Logs | Where-Object { $_.Contains($Sub) }).Count
}
function Last-PointerLog {
    $hits = @(Win-Logs | Where-Object { $_.Contains("pointer:") })
    if ($hits.Count) { $hits[-1] } else { "" }
}
function Grip-Base([int]$TabNum) {
    $pat = "tab width: grip tab $TabNum at (\d+)"
    $hits = @(Win-Logs | Where-Object { $_ -match $pat })
    if (-not $hits.Count) { return "" }
    if ($hits[-1] -match $pat) { $Matches[1] } else { "" }
}
function Last-TsvLines {
    $lastFile = "$W\state\tabs\last.tsv"
    if (-not (Test-Path -LiteralPath $lastFile)) { return @() }
    try {
        $fs = [IO.File]::Open($lastFile, "Open", "Read", "ReadWrite, Delete")
        try { @((New-Object IO.StreamReader $fs, ([Text.Encoding]::UTF8)).ReadToEnd() -split "`r?`n") } finally { $fs.Dispose() }
    } catch { @() }
}
function Width-Column([string[]]$Lines) {
    $mark = [string][char]35
    $head = @($Lines | Where-Object { $_.StartsWith($mark) -and $_.Contains("Columns: ") } | Select-Object -First 1)
    if (-not $head.Count) { return 13 }
    $names = @($head[0].Substring($head[0].IndexOf("Columns: ") + 9) -split ', ')
    for ($idx = 0; $idx -lt $names.Count; $idx++) {
        if ($names[$idx].StartsWith("width")) { return $idx }
    }
    13
}
function Col14([string]$TabName) {
    $lines = @(Last-TsvLines)
    $at = Width-Column $lines
    $mark = [string][char]35
    foreach ($ln in $lines) {
        if (-not $ln -or $ln.StartsWith($mark)) { continue }
        $cols = $ln -split "`t"
        if ($cols[0] -ceq $TabName) {
            if ($cols.Count -gt $at) { return $cols[$at] }
            return ""
        }
    }
    $null
}
function Sessions-Ordered {
    $st = Status-Obj
    if (-not $st -or -not $st.sessions) { return @() }
    @($st.sessions | Sort-Object { [int64]$_.created_ms }, { [string]$_.id })
}
function Sid([int]$Index1) {
    $list = @(Sessions-Ordered)
    if ($list.Count -ge $Index1 -and $Index1 -ge 1) { [string]$list[$Index1 - 1].id } else { "" }
}
function Scr([string]$SessionId) {
    if (-not $SessionId) { return "" }
    Run-CliUtf8 @("screen", $SessionId)
}
function Auto-Width5([object]$Sess) {
    $pty = if ($Sess) { "$($Sess.pty)" } else { "" }
    $sysHost = $pty.StartsWith("conpty in-box conhost")
    1 + 2 + 2 + $(if ($sysHost) { 2 } else { 0 }) + 5 + 1
}

function Abort-Input([string]$What, [string]$Why) {
    $script:Aborted = $true
    Bad $What $Why
    throw "${What}: $Why"
}
function K([int]$GuiId, [string]$Chord, [int]$WaitMs = 500) {
    try { Quiet-Chord $GuiId $Chord $WaitMs } catch { Abort-Input "keys" "$Chord -> $($_.Exception.Message)" }
}
function QK([int]$GuiId, [string]$Spec, [int]$WaitMs = 550) {
    try { Quiet-Keys $GuiId $Spec $WaitMs } catch { Abort-Input "keys" "$Spec -> $($_.Exception.Message)" }
}
function Typ([int]$GuiId, [string]$Text, [int]$WaitMs = 450) {
    try { Quiet-Type $GuiId $Text $WaitMs } catch { Abort-Input "type" "$Text -> $($_.Exception.Message)" }
}
function Pal([int]$GuiId, [string]$Query) {
    K $GuiId "ctrl+shift+p" 350
    QK $GuiId $Query 300
    K $GuiId "enter" 600
}
function Name-Tab([int]$GuiId, [string]$TabName) {
    K $GuiId "ctrl+shift+r" 350
    Typ $GuiId $TabName 300
    K $GuiId "enter" 500
    [void](Wait-For 8 { $null -ne (Col14 $TabName) })
}
function Shot([string]$Label) {
    Start-Sleep -Milliseconds 400
    $pngPath = Join-Path $Out "tabwidth-$Label.png"
    [void][TabWidthPpmPng]::Convert("$W\f.ppm", $pngPath)
}

$script:CW = 0; $script:CH = 0; $script:OX = 0; $script:OY = 0; $script:TY = 0
function Read-Geom([int]$GuiId) {
    $winLine = @(Win-Logs | Where-Object { $_ -match 'window:\s+\d+x\d+\s+px asked for a \d+x\d+ grid at scale [0-9.]+' } | Select-Object -First 1)
    if (-not $winLine.Count) { return $false }
    if ($winLine[0] -notmatch 'window:\s+(\d+)x(\d+)\s+px asked for a (\d+)x(\d+) grid at scale ([0-9.]+)') { return $false }
    $askedW = [int]$Matches[1]
    $askedH = [int]$Matches[2]
    $cc = [int]$Matches[3]
    $rr = [int]$Matches[4]
    $scaleVal = [double]::Parse($Matches[5], [Globalization.CultureInfo]::InvariantCulture)
    $padX = [int][Math]::Round(10.0 * $scaleVal, [MidpointRounding]::AwayFromZero)
    $padY = [int][Math]::Round(6.0 * $scaleVal, [MidpointRounding]::AwayFromZero)
    if ($cc -le 0 -or $rr -le 0 -or $askedW -le (2 * $padX) -or $askedH -le (2 * $padY)) { return $false }
    $cw = [int][Math]::Floor(($askedW - (2 * $padX)) / [double]$cc)
    $ch = [int][Math]::Floor(($askedH - (2 * $padY)) / [double]$rr)
    if ($cw -le 0 -or $ch -le 0) { return $false }
    $sz = Quiet-Size $GuiId
    if (-not $sz -or $sz[0] -le 0 -or $sz[1] -le 0) { return $false }
    if ($sz[0] -ne $askedW -or $sz[1] -ne $askedH) {
        throw "tabwidth.ps1: window client size $($sz[0])x$($sz[1]) px differs from asked ${askedW}x${askedH} px for ${cc}x${rr} at scale $scaleVal"
    }
    $ox = [int][Math]::Floor([Math]::Max(0, $sz[0] - ($cc * $cw)) / 2.0)
    $oy = [int][Math]::Floor([Math]::Max(0, $sz[1] - ($rr * $ch)) / 2.0)
    $script:CW = $cw; $script:CH = $ch; $script:OX = $ox; $script:OY = $oy; $script:TY = [int]($oy + [Math]::Floor($ch / 2.0))
    Write-Host "INFO window $($sz[0])x$($sz[1]) px, ${cc}x${rr} cells of ${cw}x${ch}, origin ${ox},${oy}, row0_y=$($script:TY)"
    $true
}
function Col-X([int]$Col) {
    [int]($script:OX + ($Col * $script:CW) + [Math]::Floor($script:CW / 2.0))
}
function At-Col([int]$GuiId, [int]$Col, [int]$WaitMs = 350) {
    try { Quiet-Move $GuiId (Col-X $Col) $script:TY 0 $WaitMs } catch { Abort-Input "move" "col $Col -> $($_.Exception.Message)" }
}
function Press-AtCol([int]$GuiId, [int]$Col, [int]$WaitMs = 600) {
    try { Quiet-Click $GuiId (Col-X $Col) $script:TY -WaitMs $WaitMs } catch { Abort-Input "click" "col $Col -> $($_.Exception.Message)" }
}
function Double-AtCol([int]$GuiId, [int]$Col, [int]$WaitMs = 700) {
    try { Quiet-Click $GuiId (Col-X $Col) $script:TY -Double -WaitMs $WaitMs } catch { Abort-Input "double-click" "col $Col -> $($_.Exception.Message)" }
}
$script:H0 = ""; $script:H1 = ""
function Drag-Col([int]$GuiId, [int]$FromCol, [int]$ByCells) {
    $x0 = Col-X $FromCol
    $x1 = Col-X ($FromCol + $ByCells)
    $relY = [int]($script:OY + (6 * $script:CH))
    $steps = [Math]::Max(1, [Math]::Abs($ByCells))
    $script:H0 = ""; $script:H1 = ""
    try {
        Quiet-Drag $GuiId $x0 $script:TY $x1 $script:TY -Steps $steps -ReleaseY $relY `
            -AfterPress { Start-Sleep -Milliseconds 400; $script:H0 = [TabWidthPpmPng]::HashComplete("$W\f.ppm") } `
            -BeforeRelease { Start-Sleep -Milliseconds 600; $script:H1 = [TabWidthPpmPng]::HashComplete("$W\f.ppm") } `
            -WaitMs 700
    } catch {
        Abort-Input "drag" "col $FromCol by $ByCells -> $($_.Exception.Message)"
    }
}
function Start-TabWidthGui([string[]]$ExtraArgs) {
    $script:WinLogStart = @(Log-Lines).Count
    Remove-Item -LiteralPath "$W\f.ppm" -Force -ErrorAction SilentlyContinue
    $words = @($Exe) + $ExtraArgs + (Engine-Args) + @($EchoExe)
    $guiProc = Start-Quiet $words "$W\work"
    $gid = [int]$guiProc.Id
    Track-Proc $guiProc $Exe
    $up = Wait-For 20 {
        (Has-Window $gid) -and ((Daemon-Pid) -gt 0) -and (@(Sessions-Ordered).Count -ge 1) -and
        ([TabWidthPpmPng]::HashComplete("$W\f.ppm") -ne "") -and (Read-Geom $gid)
    }
    try { Track-RunProcs } catch {}
    Capture-Children
    if (-not $up) { throw "tabwidth.ps1: window $gid failed to come up with geometry and frame" }
    $gid
}

try {
    $g = Start-TabWidthGui @("--cols", "100", "--rows", "10", "--restore-tabs", "false", "--start-folder", "launch", "--decorations", "integrated")
    if ((Logged "decorations: Integrated on Windows -> Native") -ge 1) {
        Ok "(A) --decorations integrated maps to Native on Windows (row 0 becomes the window tab row once multi-tab)"
    } else {
        Bad "(A) decorations" ((Win-Logs | Where-Object { $_.Contains("decorations:") }) -join " | ")
    }

    Name-Tab $g "alpha"
    K $g "ctrl+shift+t" 600; [void](Wait-For 10 { @(Sessions-Ordered).Count -ge 2 }); Name-Tab $g "bravo"
    K $g "ctrl+shift+t" 600; [void](Wait-For 10 { @(Sessions-Ordered).Count -ge 3 }); Name-Tab $g "charlie"
    try { Track-RunProcs } catch {}; Capture-Children
    $sListA = @(Sessions-Ordered)
    $S1 = Sid 1; $S2 = Sid 2; $S3 = Sid 3
    if ($S3 -and ($null -ne (Col14 "alpha")) -and ($null -ne (Col14 "bravo")) -and ($null -ne (Col14 "charlie"))) {
        Ok "(A) three tabs named alpha, bravo, charlie"
    } else {
        Bad "(A) tabs" "sessions '$S1' '$S2' '$S3'"
    }
    Shot "three"

    $W1 = Auto-Width5 $sListA[0]
    $bodyCol = $W1 + 3
    Write-Host "INFO (A) automatic width of alpha W1=$W1 cells (from session pty '$($sListA[0].pty)'); posted moves may trigger WM_MOUSELEAVE on the quiet desktop, which leaves haetty's logged cursor decision intact"

    At-Col $g 4
    At-Col $g ($W1 - 1)
    if ((Logged "pointer: ColResize") -ge 1) {
        Ok "(A) haetty's cursor decision after a posted move to tab 1's right edge: pointer: ColResize logged (WM_MOUSELEAVE may follow on the quiet desktop without resetting self.cursor; real OS cursor glyph not measured)"
    } else {
        Bad "(A) cursor" (Last-PointerLog)
    }

    At-Col $g 4
    if ((Last-PointerLog) -cmatch 'Default') {
        Ok "(A) haetty's cursor decision after a posted move back to tab 1's body: pointer: Default logged (real OS cursor glyph not measured)"
    } else {
        Bad "(A) cursor back" (Last-PointerLog)
    }

    Drag-Col $g ($W1 - 1) 6
    $baseA = Grip-Base 1
    if ($baseA -ceq "$W1") {
        Ok "(A) haetty's grip decision after a posted press on the edge: grips tab 1 at its automatic width $W1 (OS hit test not measured)"
    } else {
        Bad "(A) grip" "got '$baseA', want '$W1'"
    }
    if ($script:H0 -and $script:H1 -and ($script:H0 -cne $script:H1)) {
        Ok "(A) the row is drawn again while the posted button press is held (live frame hash changed before release)"
    } else {
        Bad "(A) live" "H0='$($script:H0)' H1='$($script:H1)'"
    }
    if ((Logged "tab width: tab 1 manual $($W1 + 6) (mouse)") -eq 1) {
        Ok "(A) posted drag of 6 cells right released below row 0: haetty sets tab 1 manual $($W1 + 6) (OS mouse capture outside the window not measured)"
    } else {
        Bad "(A) drag" ((Win-Logs | Where-Object { $_.Contains("tab width:") } | Select-Object -Last 3) -join " | ")
    }
    if ([string](Col14 "alpha") -ceq "$($W1 + 6)") {
        Ok "(A) last.tsv saves alpha's width $($W1 + 6) (column 14) after the posted release"
    } else {
        Bad "(A) saved width" "column 14 of alpha: '$(Col14 'alpha')'"
    }
    Write-Host "INFO (A) skipped on Windows: title bar: drag_window absence check after an edge press does not apply because Decorations::Integrated maps to Native on Windows (that log line is never written)"
    if ((Last-PointerLog) -cmatch 'Default') {
        Ok "(A) haetty's cursor decision after the posted release below row 0: pointer: Default logged again"
    } else {
        Bad "(A) cursor after" (Last-PointerLog)
    }

    Typ $g "M3" 500
    $scr3 = Scr $S3; $scr1 = Scr $S1
    if ($scr3.Contains("M3") -and (-not $scr1.Contains("M3"))) {
        Ok "(A) the posted press on tab 1's edge did not select tab 1 (keys still reach tab 3)"
    } else {
        Bad "(A) selected" "S3='$scr3' S1='$scr1'"
    }
    Shot "dragged"

    Press-AtCol $g $bodyCol
    Typ $g "M1" 500
    if ((Scr $S1).Contains("M1")) {
        Ok "(A) haetty's hit decision after a posted press at column $bodyCol (bravo's body before): selects the wider tab 1 (OS hit test not measured)"
    } else {
        Bad "(A) wider select" (Scr $S2)
    }

    Double-AtCol $g ($W1 + 6 - 1)
    if ((Logged "tab width: tab 1 automatic (double click)") -eq 1) {
        Ok "(A) posted double click on the edge: haetty sets tab 1 automatic again (OS hit test not measured)"
    } else {
        Bad "(A) double click" ((Win-Logs | Where-Object { $_.Contains("tab width:") } | Select-Object -Last 3) -join " | ")
    }
    $alphaCol14 = Col14 "alpha"
    if (($null -ne $alphaCol14) -and ($alphaCol14 -ceq "")) {
        Ok "(A) after the posted double click last.tsv saves alpha automatic (column 14 empty)"
    } else {
        Bad "(A) saved automatic" "column 14 of alpha: '$alphaCol14'"
    }
    Write-Host "INFO (A) skipped on Windows: integrated title-bar double-click maximize/drag absence check on the edge does not apply because Decorations::Integrated maps to Native on Windows"

    Press-AtCol $g $bodyCol
    Typ $g "M2" 500
    if ((Scr $S2).Contains("M2") -and (-not (Scr $S1).Contains("M2"))) {
        Ok "(A) column $bodyCol is bravo's again and haetty selects bravo after a posted press on its body (OS hit test not measured)"
    } else {
        Bad "(A) body select" "S2='$(Scr $S2)' S1='$(Scr $S1)'"
    }

    Pal $g "tab wider"
    if ((Logged "tab width: tab 2 manual $($W1 + 4) (palette)") -eq 1) {
        Ok "(A) palette Tab wider: the active tab 2 is 4 cells wider ($($W1 + 4))"
    } else {
        Bad "(A) wider" ((Win-Logs | Where-Object { $_.Contains("tab width:") } | Select-Object -Last 2) -join " | ")
    }
    if ([string](Col14 "bravo") -ceq "$($W1 + 4)") {
        Ok "(A) last.tsv saves bravo's width $($W1 + 4) after the palette step"
    } else {
        Bad "(A) saved palette width" "column 14 of bravo: '$(Col14 'bravo')'"
    }
    Pal $g "tab narrower"
    Pal $g "tab narrower"
    if ((Logged "tab width: tab 2 manual $($W1 - 4) (palette)") -eq 1) {
        Ok "(A) palette Tab narrower twice: $($W1 - 4)"
    } else {
        Bad "(A) narrower" ((Win-Logs | Where-Object { $_.Contains("tab width:") } | Select-Object -Last 2) -join " | ")
    }
    Pal $g "width: automatic"
    if ((Logged "tab width: tab 2 automatic (palette)") -eq 1) {
        Ok "(A) palette Tab width: automatic"
    } else {
        Bad "(A) auto" ((Win-Logs | Where-Object { $_.Contains("tab width:") } | Select-Object -Last 2) -join " | ")
    }

    K $g "ctrl+shift+p" 350
    $n0 = Logged "tab width: grip"
    Press-AtCol $g ($W1 - 1) 500
    K $g "esc" 400
    if ((Logged "tab width: grip") -eq $n0) {
        Ok "(A) with the palette open haetty ignores a posted press on the edge (no grip)"
    } else {
        Bad "(A) overlay" ((Win-Logs | Where-Object { $_.Contains("tab width:") } | Select-Object -Last 2) -join " | ")
    }

    Write-Host "INFO (A) skipped on Windows: free integrated-title-bar space drag_window and double-click maximize do not apply because Decorations::Integrated maps to Native on Windows (config.rs:40) and Win32 caption dragging uses the non-client modal loop"
    $partALogs = @(Win-Logs)
    Stop-WindowAndDaemon $g

    $CC = 200
    $g = Start-TabWidthGui @("--cols", "200", "--rows", "12", "--restore-tabs", "false", "--start-folder", "launch", "--decorations", "native")
    QK $g "^+\" 650
    K $g "ctrl+shift+t" 600; [void](Wait-For 10 { @(Sessions-Ordered).Count -ge 2 }); Name-Tab $g "delta"
    K $g "ctrl+shift+t" 600; [void](Wait-For 10 { @(Sessions-Ordered).Count -ge 3 }); Name-Tab $g "echo"
    try { Track-RunProcs } catch {}; Capture-Children
    $sListB = @(Sessions-Ordered)
    $T1 = Sid 1; $T2 = Sid 2; $T3 = Sid 3
    $LC = [int][Math]::Floor(($CC - 1) / 2.0)
    $RX = $LC + 1
    $WB = Auto-Width5 $sListB[1]
    if ($T3 -and ($null -ne (Col14 "delta")) -and ($null -ne (Col14 "echo"))) {
        Ok "(B) two panes; the right one has delta and echo, its tab row from column $RX"
    } else {
        Bad "(B) panes" "sessions '$T1' '$T2' '$T3'"
    }

    K $g "ctrl+shift+left" 500
    Shot "panes"
    Drag-Col $g ($RX + $WB - 1) 5
    if (((Grip-Base 2) -ceq "$WB") -and ((Logged "tab width: tab 2 manual $($WB + 5) (mouse)") -eq 1)) {
        Ok "(B) posted drag of 5 cells on delta's edge in the right pane's row: haetty grips at $WB and sets tab 2 manual $($WB + 5)"
    } else {
        Bad "(B) pane drag" ((Win-Logs | Where-Object { $_.Contains("tab width:") } | Select-Object -Last 3) -join " | ")
    }

    Typ $g "L1" 500
    if ((Scr $T1).Contains("L1") -and (-not (Scr $T3).Contains("L1"))) {
        Ok "(B) focus stayed in the left pane after the posted drag in the right pane's row"
    } else {
        Bad "(B) focus" "T1='$(Scr $T1)' T3='$(Scr $T3)'"
    }

    Double-AtCol $g ($RX + $WB + 5 - 1)
    if ((Logged "tab width: tab 2 automatic (double click)") -eq 1) {
        Ok "(B) posted double click on delta's edge: haetty sets tab 2 automatic again"
    } else {
        Bad "(B) double" ((Win-Logs | Where-Object { $_.Contains("tab width:") } | Select-Object -Last 2) -join " | ")
    }

    Press-AtCol $g ($RX + 3)
    Typ $g "R2" 500
    if ((Scr $T2).Contains("R2")) {
        Ok "(B) haetty's hit decision selects delta and focuses the right pane after a posted press on delta's body (OS hit test not measured)"
    } else {
        Bad "(B) select" (Scr $T2)
    }

    K $g "ctrl+shift+left" 500
    K $g "ctrl+shift+t" 600; [void](Wait-For 10 { @(Sessions-Ordered).Count -ge 4 }); Name-Tab $g "foxtrot"
    try { Track-RunProcs } catch {}; Capture-Children
    $T4 = Sid 4
    if ($T4 -and ($null -ne (Col14 "foxtrot"))) {
        Ok "(C) the left pane has two tabs too, so both panes' rows share row 0"
    } else {
        Bad "(C) left tabs" "sessions '$T4'"
    }
    Shot "panes-both"

    $g0 = Logged "tab width: grip"
    Drag-Col $g ($RX + $WB - 1) 3
    $cManual = @(Win-Logs | Where-Object { $_ -match "tab width: tab \d+ manual $($WB + 3) \(mouse\)" }).Count
    if (((Logged "tab width: grip") -gt $g0) -and ($cManual -eq 1)) {
        Ok "(C) posted drag of 3 cells on the right pane's grip beside the left pane's row: haetty sets delta manual $($WB + 3)"
    } else {
        Bad "(C) right grip" ((Win-Logs | Where-Object { $_.Contains("tab width:") } | Select-Object -Last 3) -join " | ")
    }

    Typ $g "F1" 500
    if ((Scr $T4).Contains("F1")) {
        Ok "(C) focus stayed in the left pane after the posted drag on the shared first line"
    } else {
        Bad "(C) focus" (Scr $T4)
    }

    $allTabWidthLogs = @(@($partALogs) + @(Win-Logs) | Where-Object { $_.Contains("tab width:") })
    $leaked = @($allTabWidthLogs | Where-Object { $_ -imatch 'alpha|bravo|charlie|delta|echo|foxtrot' })
    if (($allTabWidthLogs.Count -gt 0) -and ($leaked.Count -eq 0)) {
        Ok "no tab name in the $($allTabWidthLogs.Count) tab width log lines"
    } else {
        Bad "log" "count=$($allTabWidthLogs.Count) leaked=$($leaked -join ' | ')"
    }
    Stop-WindowAndDaemon $g
    Write-Host "  frames folder: $Out$(if (-not $env:HAETTY_KEEP_RUN) { ' (set HAETTY_KEEP_RUN=1 to keep the run folder after a passing run)' })"
} catch {
    if (-not $script:Aborted) {
        Bad "script error" "$($_.InvocationInfo.ScriptName):$($_.InvocationInfo.ScriptLineNumber): $($_.Exception.Message)"
    }
} finally {
    Teardown
    Start-Sleep -Milliseconds 400
    if (-not $script:Aborted) {
        $queryOk = $true
        try { Track-RunProcs } catch { $queryOk = $false }
        $remProcs = New-Object System.Collections.Generic.List[int]
        foreach ($pr in $script:OwnedByPid.Values) {
            try { if (-not $pr.HasExited) { [void]$remProcs.Add($pr.Id) } } catch {}
        }
        $liveDaemon = Daemon-Pid
        if ($queryOk -and $remProcs.Count -eq 0 -and $liveDaemon -eq 0) {
            Ok "no process of this run is left"
        } else {
            Bad "leftovers" "queryOk=$queryOk, $($remProcs.Count) process(es), daemon=$liveDaemon"
        }
    }
    foreach ($pr in @($script:OwnedByPid.Values)) {
        try { $pr.Dispose() } catch {}
    }
}
Total "tabwidth (Windows)"
exit (Get-HaettyFailed)
