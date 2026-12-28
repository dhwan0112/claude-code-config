param(
    [Parameter(Mandatory = $true)][string]$Exe,
    [string]$Tag = "win",
    [string]$Out = "",
    [ValidateSet("quiet", "x11", "nokeys")][string]$Mode = "quiet"
)
$ErrorActionPreference = "Continue"
$env:HAETTY_E2E_QUIET = "1"
$origExe = (Resolve-Path -LiteralPath $Exe).ProviderPath
. (Join-Path $PSScriptRoot "lib.ps1")

$script:RunStart = (Get-Date).AddSeconds(-2)
$script:Aborted = $false
$script:OwnedByPid = @{}

$safeTag = ($Tag -replace '[^A-Za-z0-9._-]', '-')
if (-not $safeTag) { $safeTag = "win" }
$W = New-HaettyRun "look-$safeTag" -NoDesktop
if (-not $W) { throw "look.ps1: no run folder (lib.ps1 failed)" }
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

if (-not ('LookPpmPng' -as [type])) {
    Add-Type -TypeDefinition @'
using System;
using System.IO;
using System.IO.Compression;
using System.Text;
public static class LookPpmPng {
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

$fakeClaudeSrc = @'
using System;
using System.Runtime.InteropServices;
using System.Text;
using System.Threading;
public static class LookFakeClaude {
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
public static class LookFakeShell {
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
$FakeShellExe = "$W\bin\look-shell.exe"
Remove-Item -LiteralPath $FakeClaudeExe, $FakeShellExe, "$W\f.ppm", "$W\gui.log" -Force -ErrorAction SilentlyContinue
Write-Lf "$W\look-claude.cs" $fakeClaudeSrc
Write-Lf "$W\look-shell.cs" $fakeShellSrc
& $ps5 -NoProfile -NonInteractive -Command "Add-Type -TypeDefinition ([IO.File]::ReadAllText('$W\look-claude.cs')) -OutputAssembly '$FakeClaudeExe' -OutputType ConsoleApplication" | Out-Null
& $ps5 -NoProfile -NonInteractive -Command "Add-Type -TypeDefinition ([IO.File]::ReadAllText('$W\look-shell.cs')) -OutputAssembly '$FakeShellExe' -OutputType ConsoleApplication" | Out-Null
foreach ($built in $FakeClaudeExe, $FakeShellExe) {
    if (-not (Test-Path -LiteralPath $built -PathType Leaf)) { throw "look.ps1: failed to compile $built" }
}

function Tsv-Field([string]$Val) { $Val.Replace('\', '\\') }
$header = ([string][char]35) + ' haetty tabs "last"'
$row = @("Claude Code", (Tsv-Field $W), (Tsv-Field $FakeClaudeExe), "", "", "0") -join "`t"
Write-Lf "$W\state\tabs\last.tsv" "$header`n$row`n"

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
    while ((Get-Date) -lt $end) { if (& $Cond) { return $true }; Start-Sleep -Milliseconds 250 }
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
    if (-not (Test-Path -LiteralPath "$W\gui.log")) { return @() }
    try {
        $fs = [IO.File]::Open("$W\gui.log", "Open", "Read", "ReadWrite, Delete")
        try { @((New-Object IO.StreamReader $fs, ([Text.Encoding]::UTF8)).ReadToEnd() -split "`r?`n") } finally { $fs.Dispose() }
    } catch [IO.IOException] { @() }
}
function Count-Resize {
    @(Log-Lines | Where-Object { $_.Contains("resize") }).Count
}
function Count-GotoTab {
    @(Log-Lines | Where-Object { $_.Contains("action goto_tab:") }).Count
}
function Session-Column([string[]]$Lines) {
    $head = @($Lines | Where-Object { $_.StartsWith("#") -and $_.Contains("Columns: ") } | Select-Object -First 1)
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
            foreach ($ln in $lines) {
                if (-not $ln -or $ln.StartsWith("#")) { continue }
                $cols = $ln -split "`t"
                if ($cols.Count -gt $at -and $cols[$at] -ceq $WantId) { return $true }
            }
            $false
        } finally { $fs.Dispose() }
    } catch { $false }
}
function Sizes-Text {
    $st = Status-Obj
    if (-not $st -or -not $st.sessions) { return "" }
    (@($st.sessions | ForEach-Object { "$([IO.Path]::GetFileName("$($_.program)"))=$($_.cols)x$($_.rows)" })) -join " "
}
function Claude-SessionId {
    $st = Status-Obj
    if (-not $st -or -not $st.sessions) { return "" }
    $hit = @($st.sessions | Where-Object { ([IO.Path]::GetFileNameWithoutExtension("$($_.program)")) -ieq "claude" })
    if ($hit.Count) { [string]$hit[0].id } else { "" }
}
function Abort-Keys([string]$Why) {
    $script:Aborted = $true
    Bad "keys" $Why
    throw "quiet key failed: $Why"
}
function K([int]$GuiId, [string]$Chord, [int]$WaitMs = 400) {
    try { Quiet-Chord $GuiId $Chord $WaitMs } catch { Abort-Keys "$Chord -> $($_.Exception.Message)" }
}

function Has-GuiLog {
    (Test-Path -LiteralPath "$W\gui.log" -PathType Leaf) -and ((Get-Item -LiteralPath "$W\gui.log").Length -gt 0) -and (@(Log-Lines).Count -gt 0)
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
$script:DumpSeq = 0
function Dump-Frame([string]$Label) {
    Start-Sleep -Milliseconds 1300
    $script:DumpSeq++
    $pngName = "$safeTag-$($script:DumpSeq)-$Label.png"
    $pngFile = Join-Path $Out $pngName
    $dim = [LookPpmPng]::Convert("$W\f.ppm", $pngFile, 1)
    if ($dim) {
        Write-Host "  dump $pngName ($dim)"
        Ok "dumped $pngName ($dim)"
        return $pngFile
    }
    Bad "dump $Label" "missing or incomplete frame at $W\f.ppm"
    ""
}

$useKeys = $Mode -in "quiet", "x11"
$gridCols = 70; $gridRows = 12; $tabRow = 1; $statusRow = 1
$shellSize = "look-shell.exe=${gridCols}x$($gridRows - $tabRow)"
$claudeSize = "claude.exe=${gridCols}x$($gridRows - $tabRow - $statusRow)"
try {
    $words = @($Exe, "--cols", "$gridCols", "--rows", "$gridRows", "--start-folder", "launch") + (Engine-Args) + @($FakeShellExe)
    $guiProc = Start-Quiet $words $W
    Track-Proc $guiProc $Exe
    $g = $guiProc.Id

    $up = Wait-For 20 {
        (Has-Window $g) -and ((Daemon-Pid) -gt 0) -and ((Claude-SessionId) -ne "") -and
        (-not (Compare-Object @((Sizes-Text) -split ' ') @($shellSize, $claudeSize) -CaseSensitive)) -and
        (Test-Path -LiteralPath "$W\f.ppm") -and ((Get-Item -LiteralPath "$W\f.ppm").Length -gt 64)
    }
    Track-RunProcs
    Capture-Children
    Write-Host "  sessions: $(Sizes-Text)"
    if ($up) { Ok "started with two sessions in a ${gridCols}x$gridRows window ($(Sizes-Text))" } else { Bad "start" "window=$(Has-Window $g) sizes='$(Sizes-Text)', not '$shellSize $claudeSize'" }

    $pngShell = ""
    $pngClaude = ""
    if ($useKeys) {
        K $g "alt+1" 400
        $pngShell = Dump-Frame "shell-tab"
        K $g "alt+2" 400
        $pngClaude = Dump-Frame "claude-tab-no-status-yet"
    } else {
        [void](Dump-Frame "start")
    }

    $cid = Claude-SessionId
    $statusJson = '{"session_id":"s1","context_window":{"used_percentage":12,"context_window_size":200000},"rate_limits":{"five_hour":{"used_percentage":20}},"cost":{"total_cost_usd":0.42}}'
    if ($cid) {
        [void](Run-Haetty @("statusline") $statusJson @{ HAETTY_SESSION_ID = $cid; HAETTY_LOG = "warn" })
        if (Wait-For 10 { Last-HasSessionId "s1" }) {
            Ok "statusline recorded session s1 on claude tab $cid"
        } else {
            Bad "statusline" "session s1 did not reach last.tsv for $cid"
        }
    } else {
        Bad "statusline" "no claude session in status --json"
    }
    $pngClaudeStatus = Dump-Frame "claude-tab-with-status"

    if ($useKeys) {
        $before = Sizes-Text
        $r0 = Count-Resize
        $g0 = Count-GotoTab
        for ($idx = 1; $idx -le 10; $idx++) {
            K $g "alt+1" 150
            K $g "alt+2" 150
        }
        K $g "alt+1" 300
        $pngAfter = Dump-Frame "shell-tab-after-switching"
        $after = Sizes-Text
        $r1 = Count-Resize
        $g1 = Count-GotoTab
        $gDelta = $g1 - $g0
        $logOk = Has-GuiLog
        $sw12 = Frames-Differ $pngShell $pngClaude
        $sw34 = Frames-Differ $pngClaudeStatus $pngAfter
        Write-Host "  sizes before 20 switches: $before"
        Write-Host "  sizes after:              $after"
        Write-Host "  resize log lines: $r0 -> $r1; goto_tab actions: $g0 -> $g1 (+$gDelta); frames switched: $sw12/$sw34"
        if ($logOk -and ($gDelta -eq 21) -and $sw12 -and $sw34 -and $before -and ($before -ceq $after) -and ($r0 -eq $r1)) {
            Ok "tab switches ran all 21 goto_tab actions, changed the rendered tab, and resized nothing"
        } else {
            Bad "tab switches" "sizes '$before' -> '$after', resize $r0 -> $r1, goto_tab +$gDelta, logOk=$logOk, switched=$sw12/$sw34"
        }
    }

    $scaleLine = @(Log-Lines | Where-Object { $_.Contains("scale") } | Select-Object -First 1)
    if ($scaleLine.Count) { Write-Host "  log: $($scaleLine[0])" }
    Write-Host "  frames folder: $Out$(if (-not $env:HAETTY_KEEP_RUN) { ' (set HAETTY_KEEP_RUN=1 to keep the run folder after a passing run)' })"
} catch {
    if (-not $script:Aborted) {
        Bad "script error" "$($_.InvocationInfo.ScriptName):$($_.InvocationInfo.ScriptLineNumber): $($_.Exception.Message)"
    }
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
Total "look (Windows)"
exit (Get-HaettyFailed)
