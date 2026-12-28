param(
    [Parameter(Mandatory = $true)][string]$Exe,
    [string]$Out = ""
)
$ErrorActionPreference = "Continue"
$env:HAETTY_E2E_QUIET = "1"
$origExe = (Resolve-Path -LiteralPath $Exe).ProviderPath
. (Join-Path $PSScriptRoot "lib.ps1")

$script:RunStart = (Get-Date).AddSeconds(-2)
$script:Aborted = $false
$script:OwnedByPid = @{}

$W = New-HaettyRun "settings-look" -NoDesktop
if (-not $W) { throw "settings-look.ps1: no run folder (lib.ps1 failed)" }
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

foreach ($d in "$W\fb", "$W\appdata", "$W\localappdata", $Out) {
    New-Item -ItemType Directory -Force $d | Out-Null
}
foreach ($k in "HAETTY_WINDOW", "HAETTY_ATTACH", "SSH_CONNECTION", "SSH_CLIENT", "SSH_TTY") {
    Remove-Item "env:$k" -ErrorAction SilentlyContinue
}
$env:APPDATA = "$W\appdata"
$env:LOCALAPPDATA = "$W\localappdata"
$env:HAETTY_DUMP_FRAME = "$W\f.ppm"
$env:HAETTY_LOG = "debug"
$env:HAETTY_LOG_FILE = "$W\gui.log"

function Write-Lf([string]$Path, [string]$Text) {
    $parent = Split-Path -Parent $Path
    if ($parent) { New-Item -ItemType Directory -Force $parent | Out-Null }
    [IO.File]::WriteAllText($Path, ($Text -replace "`r`n", "`n"), (New-Object Text.UTF8Encoding $false))
}

if (-not ('SettingsLookPpmPng' -as [type])) {
    Add-Type -TypeDefinition @'
using System;
using System.Collections.Generic;
using System.IO;
using System.IO.Compression;
using System.Text;
public static class SettingsLookPpmPng {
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
  public static int DistinctColors(string ppmPath) {
    int o, w, h;
    byte[] b = ReadPpm(ppmPath, out o, out w, out h);
    if (b == null) return 0;
    HashSet<int> seen = new HashSet<int>();
    for (int k = o; k + 2 < b.Length; k += 3) {
      seen.Add((b[k] << 16) | (b[k + 1] << 8) | b[k + 2]);
    }
    return seen.Count;
  }
  public static string Convert(string ppmPath, string pngPath, out int width, out int colors) {
    width = 0; colors = 0;
    int o, w, h;
    byte[] b = ReadPpm(ppmPath, out o, out w, out h);
    if (b == null) return "";
    HashSet<int> seen = new HashSet<int>();
    for (int k = o; k + 2 < b.Length; k += 3) {
      seen.Add((b[k] << 16) | (b[k + 1] << 8) | b[k + 2]);
    }
    if (seen.Count <= 1) return "";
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
    width = w;
    colors = seen.Count;
    return w + "x" + h;
  }
}
'@
}

$fakeClaudeSrc = @'
using System;
using System.Runtime.InteropServices;
using System.Text;
using System.Threading;
public static class SettingsFakeClaude {
  [DllImport("kernel32.dll")] static extern IntPtr GetStdHandle(int n);
  [DllImport("kernel32.dll")] static extern bool GetConsoleMode(IntPtr h, out uint m);
  [DllImport("kernel32.dll")] static extern bool SetConsoleMode(IntPtr h, uint m);
  [DllImport("kernel32.dll")] static extern bool SetConsoleOutputCP(uint cp);
  public static int Main() {
    SetConsoleOutputCP(65001);
    Console.OutputEncoding = new UTF8Encoding(false);
    IntPtr o = GetStdHandle(-11); uint m;
    if (GetConsoleMode(o, out m)) SetConsoleMode(o, m | 0x0004);
    Console.Write("\x1b[1mClaude Code\x1b[0m (fake)\r\n\r\n> fix the parser\r\n");
    Console.Out.Flush();
    Thread.Sleep(600000);
    return 0;
  }
}
'@

$fakeShellSrc = @'
using System;
using System.Text;
using System.Threading;
public static class SettingsFakeShell {
  public static int Main() {
    Console.OutputEncoding = new UTF8Encoding(false);
    Console.Write("$ ls\r\nCargo.toml  README.md  crates  docs\r\n$ ");
    Console.Out.Flush();
    Thread.Sleep(600000);
    return 0;
  }
}
'@

$ps5 = Join-Path $env:SystemRoot "System32\WindowsPowerShell\v1.0\powershell.exe"
$FakeClaudeExe = "$W\fb\claude.exe"
$FakeShellExe = "$W\bin\settings-shell.exe"
Remove-Item -LiteralPath $FakeClaudeExe, $FakeShellExe, "$W\f.ppm", "$W\gui.log" -Force -ErrorAction SilentlyContinue
Write-Lf "$W\settings-claude.cs" $fakeClaudeSrc
Write-Lf "$W\settings-shell.cs" $fakeShellSrc
& $ps5 -NoProfile -NonInteractive -Command "Add-Type -TypeDefinition ([IO.File]::ReadAllText('$W\settings-claude.cs')) -OutputAssembly '$FakeClaudeExe' -OutputType ConsoleApplication" | Out-Null
& $ps5 -NoProfile -NonInteractive -Command "Add-Type -TypeDefinition ([IO.File]::ReadAllText('$W\settings-shell.cs')) -OutputAssembly '$FakeShellExe' -OutputType ConsoleApplication" | Out-Null
foreach ($built in $FakeClaudeExe, $FakeShellExe) {
    if (-not (Test-Path -LiteralPath $built -PathType Leaf)) { throw "settings-look.ps1: failed to compile $built" }
}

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
        $Proc.Refresh()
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
            $path = Read-ProcPath $pr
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
    $rows = @(Get-CimInstance Win32_Process -ErrorAction Stop)
    foreach ($wp in @($rows | Where-Object { $_.ExecutablePath -and $_.ExecutablePath.StartsWith("$W\", [StringComparison]::OrdinalIgnoreCase) })) {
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
function Run-CliUtf8([string[]]$Arguments, [string]$Stdin = $null, [hashtable]$ExtraEnv = @{}) {
    $psi = New-Object System.Diagnostics.ProcessStartInfo
    $psi.FileName = $Exe
    foreach ($a in $Arguments) { [void]$psi.ArgumentList.Add($a) }
    $psi.UseShellExecute = $false
    $psi.CreateNoWindow = $true
    $psi.RedirectStandardOutput = $true
    $psi.RedirectStandardInput = $true
    $psi.StandardOutputEncoding = [Text.Encoding]::UTF8
    $psi.Environment["HAETTY_LOG"] = "warn"
    foreach ($ek in $ExtraEnv.Keys) { $psi.Environment[$ek] = $ExtraEnv[$ek] }
    $cli = [System.Diagnostics.Process]::Start($psi)
    try {
        if ($null -ne $Stdin) { $cli.StandardInput.Write($Stdin) }
        $cli.StandardInput.Close()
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
        Track-Pid $dp $script:RunStart "$W\"
        $dp
    } else { 0 }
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
function Stop-WindowAndDaemon([int]$GuiPid) {
    try { Track-RunProcs } catch {}
    Capture-Children
    [void](Kill-Handle $GuiPid)
    $d = Daemon-Pid
    Capture-Children
    if ($d -gt 0 -and $script:OwnedByPid.ContainsKey($d)) { [void](Kill-Handle $d) }
    Start-Sleep -Milliseconds 400
}
function Teardown {
    try { Track-RunProcs } catch {}
    Capture-Children
    foreach ($wp in @(Get-CimInstance Win32_Process -ErrorAction SilentlyContinue | Where-Object { $_.ExecutablePath -and $_.ExecutablePath -ieq $Exe -and "$($_.CommandLine)" -notmatch '\bdaemon\b' })) {
        $wid = [int]$wp.ProcessId
        Track-Pid $wid $script:RunStart "$W\"
        [void](Kill-Handle $wid)
    }
    $d = Daemon-Pid
    Capture-Children
    if ($d -gt 0 -and $script:OwnedByPid.ContainsKey($d)) { [void](Kill-Handle $d) }
    try { Track-RunProcs } catch {}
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
    if (-not (Test-Path -LiteralPath "$W\gui.log")) { return @() }
    try {
        $fs = [IO.File]::Open("$W\gui.log", "Open", "Read", "ReadWrite, Delete")
        try { @((New-Object IO.StreamReader $fs, ([Text.Encoding]::UTF8)).ReadToEnd() -split "`r?`n") } finally { $fs.Dispose() }
    } catch [IO.IOException] { @() }
}
$script:WinLogStart = 0
function Win-Logged([string]$Sub) {
    $all = @(Log-Lines)
    if ($script:WinLogStart -ge $all.Count) { return 0 }
    @($all[$script:WinLogStart..($all.Count - 1)] | Where-Object { $_.Contains($Sub) }).Count
}
function Session-Column([string[]]$Lines) {
    $mark = [string][char]35
    $head = @($Lines | Where-Object { $_.StartsWith($mark) -and $_.Contains("Columns: ") } | Select-Object -First 1)
    if (-not $head.Count) { return -1 }
    $names = @($head[0].Substring($head[0].IndexOf("Columns: ") + 9) -split ', ')
    [Array]::IndexOf($names, "Claude Code session id")
}
function Last-HasSessionId([string]$WantId) {
    $lastFile = "$W\state\tabs\last.tsv"
    if (-not (Test-Path -LiteralPath $lastFile)) { return $false }
    try {
        $fs = [IO.File]::Open($lastFile, "Open", "Read", "ReadWrite, Delete")
        try {
            $txt = (New-Object IO.StreamReader $fs, ([Text.Encoding]::UTF8)).ReadToEnd()
            $lines = @($txt -split "`r?`n")
            $at = Session-Column $lines
            if ($at -lt 0) { return $false }
            $mark = [string][char]35
            foreach ($ln in $lines) {
                if (-not $ln -or $ln.StartsWith($mark)) { continue }
                $cols = $ln -split "`t"
                if ($cols.Count -gt $at -and $cols[$at] -ceq $WantId) { return $true }
            }
            $false
        } finally { $fs.Dispose() }
    } catch { $false }
}
function Frames-Differ([string]$PathA, [string]$PathB) {
    if (-not $PathA -or -not $PathB) { return $false }
    if (-not (Test-Path -LiteralPath $PathA -PathType Leaf) -or -not (Test-Path -LiteralPath $PathB -PathType Leaf)) { return $false }
    $ba = [IO.File]::ReadAllBytes($PathA)
    $bb = [IO.File]::ReadAllBytes($PathB)
    if ($ba.Length -le 64 -or $bb.Length -le 64) { return $false }
    if ($ba.Length -ne $bb.Length) { return $true }
    for ($idx = 0; $idx -lt $ba.Length; $idx++) {
        if ($ba[$idx] -ne $bb[$idx]) { return $true }
    }
    $false
}
function Abort-Keys([string]$Why) {
    $script:Aborted = $true
    Bad "keys" $Why
    throw "quiet key failed: $Why"
}
function K([int]$GuiId, [string]$Chord, [int]$WaitMs = 400) {
    try { Quiet-Chord $GuiId $Chord $WaitMs } catch { Abort-Keys "$Chord -> $($_.Exception.Message)" }
}
function QK([int]$GuiId, [string]$Spec, [int]$WaitMs = 450) {
    try { Quiet-Keys $GuiId $Spec $WaitMs } catch { Abort-Keys "$Spec -> $($_.Exception.Message)" }
}
function Open-Panel([int]$GuiId) {
    $before = Win-Logged "settings: opened"
    QK $GuiId "^," 450
    Wait-For 10 { (Win-Logged "settings: opened") -gt $before }
}
function Close-Panel([int]$GuiId) {
    $before = Win-Logged "settings: closed"
    K $GuiId "esc" 400
    Wait-For 10 { (Win-Logged "settings: closed") -gt $before }
}
function Send-ClaudeStatus([string]$SessTag) {
    $st = Status-Obj
    if (-not $st -or -not $st.sessions) { return $false }
    $hit = @($st.sessions | Where-Object { ([IO.Path]::GetFileNameWithoutExtension("$($_.program)")) -ieq "claude" })
    if (-not $hit.Count) { return $false }
    $cid = [string]$hit[0].id
    $json = "{`"session_id`":`"$SessTag`",`"context_window`":{`"used_percentage`":12,`"context_window_size`":200000},`"rate_limits`":{`"five_hour`":{`"used_percentage`":20}},`"cost`":{`"total_cost_usd`":0.42}}"
    [void](Run-CliUtf8 @("statusline") $json @{ HAETTY_SESSION_ID = $cid })
    Wait-For 10 { Last-HasSessionId $SessTag }
}
function Start-LookWindow([int]$Cols, [int]$Rows, [string]$ProgExe, [string]$WantText) {
    $script:WinLogStart = @(Log-Lines).Count
    Remove-Item -LiteralPath "$W\f.ppm" -Force -ErrorAction SilentlyContinue
    $words = @($Exe, "--restore-tabs", "false", "--observe-new-tabs", "true", "--start-folder", "launch", "--cols", "$Cols", "--rows", "$Rows") + (Engine-Args) + @($ProgExe)
    $guiProc = Start-Quiet $words $W
    Track-Proc $guiProc $Exe
    $gid = $guiProc.Id
    $up = Wait-For 20 {
        if ((-not (Has-Window $gid)) -or ((Daemon-Pid) -le 0)) { return $false }
        $st = Status-Obj
        if (-not $st -or -not $st.sessions -or -not @($st.sessions).Count) { return $false }
        $sid = [string]@($st.sessions)[0].id
        $scr = Run-CliUtf8 @("screen", $sid)
        $scr.Contains($WantText) -and ([SettingsLookPpmPng]::DistinctColors("$W\f.ppm") -gt 1)
    }
    try { Track-RunProcs } catch {}
    Capture-Children
    if (-not $up) { throw "settings-look.ps1: window $gid (${Cols}x${Rows}) failed to render '$WantText'" }
    $gid
}
function Dump-Png([string]$Tag, [ref]$OutWidth) {
    Start-Sleep -Milliseconds 1200
    $pngName = "ps-$Tag.png"
    $pngFile = Join-Path $Out $pngName
    $wPx = 0; $cCnt = 0
    $dim = [SettingsLookPpmPng]::Convert("$W\f.ppm", $pngFile, [ref]$wPx, [ref]$cCnt)
    $OutWidth.Value = $wPx
    if ($dim -and (Test-Path -LiteralPath $pngFile -PathType Leaf) -and ((Get-Item -LiteralPath $pngFile).Length -gt 64)) {
        Write-Host "  dump $pngName ($dim, $cCnt colours)"
        return $pngFile
    }
    ""
}

try {
    $g = Start-LookWindow 80 14 $FakeClaudeExe "fix the parser"
    $wWide = 0
    $png1 = Dump-Png "1-claude-gear-no-status-yet" ([ref]$wWide)
    if ($png1) { Ok "dumped multi-colour ps-1-claude-gear-no-status-yet.png" } else { Bad "dump 1" "missing or single-colour frame" }

    $stOk = Send-ClaudeStatus "s1"
    $wDummy = 0
    $png2 = Dump-Png "2-claude-gear-with-status" ([ref]$wDummy)
    if ($stOk -and $png2 -and (Frames-Differ $png1 $png2)) {
        Ok "statusline updated last.tsv and ps-2-claude-gear-with-status.png differs from pre-status frame"
    } else {
        Bad "dump 2" "statusOk=$stOk file='$png2' differ=$(Frames-Differ $png1 $png2)"
    }

    $opened1 = Open-Panel $g
    $prevPng = $png2
    $groups = @("appearance", "font", "window", "terminal", "claude-code", "advanced")
    $pngAppearance = ""
    foreach ($grp in $groups) {
        $wGrp = 0
        $pngGrp = Dump-Png "3-panel-$grp" ([ref]$wGrp)
        if ($grp -ceq "appearance") { $pngAppearance = $pngGrp; $wWide = $wGrp }
        if ($opened1 -and $pngGrp -and (Frames-Differ $prevPng $pngGrp)) {
            Ok "settings panel opened and dumped distinct ps-3-panel-$grp.png"
        } else {
            Bad "panel $grp" "opened=$opened1 file='$pngGrp' differ=$(Frames-Differ $prevPng $pngGrp)"
        }
        $prevPng = $pngGrp
        K $g "tab" 400
    }
    $closed1 = Close-Panel $g
    if (-not $closed1) { Bad "close panel 1" "settings: closed not logged" }
    Stop-WindowAndDaemon $g

    $g = Start-LookWindow 80 14 $FakeShellExe "Cargo.toml"
    $wShell = 0
    $png4 = Dump-Png "4-shell-pointer-away" ([ref]$wShell)
    if ($png4) { Ok "dumped multi-colour ps-4-shell-pointer-away.png" } else { Bad "dump 4" "missing or single-colour shell frame" }
    Write-Host "INFO skipped ps-5-shell-pointer-at-corner.png: by code inspection of Win32/winit (not measured by this script), TrackMouseEvent posts WM_MOUSELEAVE after a posted WM_MOUSEMOVE on the quiet desktop, which triggers CursorLeft -> gear_away(true) and clears the hover gear before the frame dump"
    Stop-WindowAndDaemon $g

    $g = Start-LookWindow 46 14 $FakeClaudeExe "fix the parser"
    $openedNarrow = Open-Panel $g
    $wNarrow = 0
    $png6 = Dump-Png "6-panel-narrow" ([ref]$wNarrow)
    if ($openedNarrow -and $png6 -and ($wNarrow -gt 0) -and ($wWide -gt $wNarrow)) {
        Ok "opened narrow 46x14 settings panel and dumped ps-6-panel-narrow.png (${wNarrow}px < ${wWide}px)"
    } else {
        Bad "dump 6 narrow" "opened=$openedNarrow file='$png6' wNarrow=$wNarrow wWide=$wWide"
    }
    $closedNarrow = Close-Panel $g
    if (-not $closedNarrow) { Bad "close panel narrow" "settings: closed not logged" }
    Stop-WindowAndDaemon $g

    $themes = @(
        @{ Name = "IBM 5153 CGA"; Slug = "ibm-5153-cga"; Sid = "s-cga" },
        @{ Name = "IBM 5153 CGA (Black)"; Slug = "ibm-5153-cga-black"; Sid = "s-cgablk" },
        @{ Name = "haetty classic"; Slug = "haetty-classic"; Sid = "s-classic" }
    )
    $themePngs = @{}
    foreach ($th in $themes) {
        Write-Lf "$W\cfg\config" "theme = $($th.Name)`n"
        $g = Start-LookWindow 80 14 $FakeClaudeExe "fix the parser"
        $thStatus = Send-ClaudeStatus $th.Sid
        $thOpen = Open-Panel $g
        K $g "tab" 350
        K $g "tab" 400
        $wTh = 0
        $pngTh = Dump-Png "7-theme-$($th.Slug)" ([ref]$wTh)
        $themePngs[$th.Slug] = $pngTh
        if ($thStatus -and $thOpen -and $pngTh) {
            Ok "opened window group under theme '$($th.Name)' and dumped ps-7-theme-$($th.Slug).png"
        } else {
            Bad "theme $($th.Slug)" "status=$thStatus open=$thOpen file='$pngTh'"
        }
        $thClosed = Close-Panel $g
        if (-not $thClosed) { Bad "close theme $($th.Slug)" "settings: closed not logged" }
        Stop-WindowAndDaemon $g
    }
    if ((Frames-Differ $themePngs["ibm-5153-cga"] $themePngs["ibm-5153-cga-black"]) -and
        (Frames-Differ $themePngs["ibm-5153-cga-black"] $themePngs["haetty-classic"]) -and
        (Frames-Differ $themePngs["ibm-5153-cga"] $themePngs["haetty-classic"])) {
        Ok "the three theme panel dumps render distinct palettes"
    } else {
        Bad "theme diff" "two or more theme PNG dumps were byte-identical"
    }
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
Total "settings-look (Windows)"
exit (Get-HaettyFailed)
