param(
    [Parameter(Mandatory = $true)][string]$Exe,
    [string]$Latency = "",
    [string]$Attach = "",
    [int]$Runs = 1,
    [string]$Delays = "10 20 40 80",
    [int]$QuietPercent = 15,
    [int]$QuietTries = 10,
    [string]$Out = "",
    [string]$GitRoot = ""
)
$ErrorActionPreference = "Continue"
. (Join-Path $PSScriptRoot "..\..\test-guard.ps1")
. (Join-Path $PSScriptRoot "sshd.ps1")
$repo = (Resolve-Path (Join-Path $PSScriptRoot "..\..\..")).ProviderPath
$Exe = (Resolve-Path -LiteralPath $Exe).ProviderPath
if (-not $Latency -or -not $Attach) {
    . (Join-Path $repo "tools\windows-env.ps1")
    [void](Set-HaettyBuildEnv)
    Push-Location -LiteralPath $repo
    try {
        $o = & cargo build -q --release --target x86_64-pc-windows-gnu -p haetty-daemon --example latency --example attach 2>&1 | ForEach-Object { "$_" }
        if ($LASTEXITCODE -ne 0) { Write-Host "bridge-measure: cargo build: $(($o | Select-Object -Last 3) -join ' | ')"; exit 3 }
        $t = (& cargo metadata --format-version 1 --no-deps | ConvertFrom-Json).target_directory
    } finally { Pop-Location }
    if (-not $Latency) { $Latency = Join-Path $t "x86_64-pc-windows-gnu\release\examples\latency.exe" }
    if (-not $Attach) { $Attach = Join-Path $t "x86_64-pc-windows-gnu\release\examples\attach.exe" }
}
foreach ($x in $Exe, $Latency, $Attach) { if (-not (Test-Path -LiteralPath $x)) { Write-Host "bridge-measure: no $x"; exit 3 } }
$Latency = (Resolve-Path -LiteralPath $Latency).ProviderPath
$Attach = (Resolve-Path -LiteralPath $Attach).ProviderPath

$run = Initialize-HaettyGuard -Name HAETTY_TEST_TMP
Set-HaettyClaudeGuard
Set-HaettyRunEnv
$W = Join-Path $run "bridgemeasure"; Assert-HaettyPath $W
foreach ($d in "$W\state", "$W\cfg", "$W\cap", "$W\fake", "$W\bin") { New-Item -ItemType Directory -Force $d | Out-Null }
$tag = "$PID-$([IO.Path]::GetRandomFileName().Replace('.', ''))"
$env:HAETTY_INSTANCE = "dev"; $env:HAETTY_SOCKET = "\\.\pipe\haetty-test-bm-$tag"; $env:HAETTY_STATE_DIR = "$W\state"; $env:HAETTY_CONFIG_DIR = "$W\cfg"
$env:HAETTY_LOG = "warn"
Remove-Item env:SSH_AUTH_SOCK -ErrorAction SilentlyContinue
Assert-HaettyRunEnv
$Res = "$W\results.tsv"; [IO.File]::WriteAllText($Res, "")
$inv = [Globalization.CultureInfo]::InvariantCulture

$relaySource = @'
using System; using System.IO; using System.IO.Pipes; using System.Diagnostics; using System.Threading;
using System.Collections.Generic; using System.Collections.Concurrent; using System.Text; using System.Globalization;
using System.Runtime.InteropServices;
public static class Relay {
  [DllImport("winmm.dll")] static extern uint timeBeginPeriod(uint ms);
  static string pipe, stats, capture, program, arguments; static double delayMs;
  public static int Main(string[] a) {
    var rest = new List<string>();
    for (int i = 0; i < a.Length; i++) {
      if (a[i] == "--listen") pipe = a[++i];
      else if (a[i] == "--delay-ms") delayMs = double.Parse(a[++i], CultureInfo.InvariantCulture);
      else if (a[i] == "--stats") stats = a[++i];
      else if (a[i] == "--capture") capture = a[++i];
      else if (a[i] == "--") { for (i++; i < a.Length; i++) rest.Add(a[i]); }
    }
    if (pipe == null || rest.Count == 0) { Console.Error.WriteLine("relay: --listen NAME [--delay-ms N] [--stats FILE] [--capture FILE] -- PROGRAM [ARGS]"); return 2; }
    timeBeginPeriod(1);
    Console.InputEncoding = new UTF8Encoding(false);
    program = rest[0];
    var sb = new StringBuilder();
    for (int k = 1; k < rest.Count; k++) { if (k > 1) sb.Append(' '); sb.Append(Quote(rest[k])); }
    arguments = sb.ToString();
    while (true) {
      var s = new NamedPipeServerStream(pipe, PipeDirection.InOut, NamedPipeServerStream.MaxAllowedServerInstances, PipeTransmissionMode.Byte, PipeOptions.Asynchronous);
      s.WaitForConnection();
      var t = new Thread(() => Serve(s)); t.IsBackground = true; t.Start();
    }
  }
  static string Quote(string s) {
    if (s.Length > 0 && s.IndexOfAny(new[] { ' ', '\t', '"' }) < 0) return s;
    var b = new StringBuilder("\""); int bs = 0;
    foreach (char c in s) {
      if (c == '\\') { bs++; continue; }
      if (c == '"') { b.Append('\\', bs * 2 + 1); b.Append('"'); bs = 0; continue; }
      b.Append('\\', bs); bs = 0; b.Append(c);
    }
    b.Append('\\', bs * 2); b.Append('"');
    return b.ToString();
  }
  static Thread[] Pump(Stream from, Stream to, Stopwatch clock, Action<byte[]> tally, bool closeAfter) {
    var q = new BlockingCollection<Tuple<double, byte[]>>();
    var r = new Thread(() => {
      var buf = new byte[65536];
      while (true) {
        int n;
        try { n = from.Read(buf, 0, buf.Length); } catch (Exception) { n = 0; }
        if (n <= 0) break;
        var b = new byte[n]; Buffer.BlockCopy(buf, 0, b, 0, n);
        tally(b);
        q.Add(Tuple.Create(clock.Elapsed.TotalMilliseconds + delayMs, b));
      }
      q.CompleteAdding();
    });
    var w = new Thread(() => {
      foreach (var item in q.GetConsumingEnumerable()) {
        double wait = item.Item1 - clock.Elapsed.TotalMilliseconds;
        if (wait >= 1) Thread.Sleep(TimeSpan.FromMilliseconds(wait));
        try { to.Write(item.Item2, 0, item.Item2.Length); to.Flush(); } catch (Exception) { break; }
      }
      if (closeAfter) { try { to.Close(); } catch (Exception) { } }
    });
    r.IsBackground = true; w.IsBackground = true; r.Start(); w.Start();
    return new[] { r, w };
  }
  static void Serve(NamedPipeServerStream conn) {
    var clock = Stopwatch.StartNew();
    var psi = new ProcessStartInfo(program, arguments);
    psi.UseShellExecute = false; psi.RedirectStandardInput = true; psi.RedirectStandardOutput = true; psi.RedirectStandardError = true; psi.CreateNoWindow = true;
    var p = Process.Start(psi);
    p.ErrorDataReceived += (o, e) => { };
    p.BeginErrorReadLine();
    var counts = new long[3];
    var kept = new long[2];
    const long Keep = 16L << 20;
    var chunks = new List<Tuple<double, byte[]>>();
    var up = Pump(conn, p.StandardInput.BaseStream, clock, b => { Interlocked.Add(ref counts[0], b.Length); }, true);
    var down = Pump(p.StandardOutput.BaseStream, conn, clock, b => {
      double t = clock.Elapsed.TotalSeconds; int w = t >= 3.0 ? 1 : 0;
      Interlocked.Add(ref counts[1], b.Length);
      if (w == 1) Interlocked.Add(ref counts[2], b.Length);
      lock (chunks) { if (kept[w] < Keep) { kept[w] += b.Length; chunks.Add(Tuple.Create(t, b)); } }
    }, false);
    up[0].Join(); up[1].Join();
    down[0].Join(10000); down[1].Join(10000);
    if (!p.WaitForExit(10000)) { try { p.Kill(); } catch (Exception) { } p.WaitForExit(10000); }
    try { conn.Dispose(); } catch (Exception) { }
    double secs = clock.Elapsed.TotalSeconds;
    lock (chunks) {
      if (capture != null) {
        using (var f = new FileStream(capture, FileMode.Append)) foreach (var c in chunks) f.Write(c.Item2, 0, c.Item2.Length);
        var sb = new StringBuilder();
        foreach (var c in chunks) sb.Append(c.Item1.ToString("0.0000", CultureInfo.InvariantCulture)).Append(' ').Append(c.Item2.Length).Append('\n');
        File.AppendAllText(capture + ".chunks", sb.ToString());
      }
    }
    if (stats != null) {
      File.AppendAllText(stats, string.Format(CultureInfo.InvariantCulture, "{{\"up\":{0},\"down\":{1},\"down_steady\":{4},\"secs\":{2:0.000},\"delay_ms\":{3}}}\n", counts[0], counts[1], secs, delayMs, counts[2]));
    }
  }
}
'@
[IO.File]::WriteAllText("$W\relay.cs", $relaySource)
$ps5 = Join-Path $env:SystemRoot "System32\WindowsPowerShell\v1.0\powershell.exe"
& $ps5 -NoProfile -NonInteractive -Command "Add-Type -TypeDefinition ([IO.File]::ReadAllText('$W\relay.cs')) -OutputAssembly '$W\bin\relay.exe' -OutputType ConsoleApplication" | Out-Null
if (-not (Test-Path -LiteralPath "$W\bin\relay.exe")) { Write-Host "bridge-measure: the relay did not compile (Windows PowerShell's Add-Type)"; Complete-HaettyRun 3; exit 3 }

$sgr = New-Object Text.StringBuilder
for ($i = 0; $i -lt 20000; $i++) { [void]$sgr.Append("$([char]27)[38;2;$($i % 256);$(($i * 7) % 256);$(($i * 13) % 256)m$i line of coloured build output$([char]27)[0m`r`n") }
[IO.File]::WriteAllText("$W\fake\sgr.txt", $sgr.ToString())
$fake = @'
[Console]::OutputEncoding = New-Object System.Text.UTF8Encoding $false
$e = [char]27
$spin = @(0x280B, 0x2819, 0x2839, 0x2838, 0x283C, 0x2834, 0x2826, 0x2827, 0x2807, 0x280F) | ForEach-Object { [string][char]$_ }
$bar = [string][char]0x2500 * 73
[Console]::Out.Write("$e[2J$e[H$e[38;5;173m$([char]0x273B)$e[0m Welcome to Claude Code (a FAKE script for byte counts)`r`n`r`n")
[Console]::Out.Write("$e[38;5;244m$([char]0x256D)$bar$([char]0x256E)$e[0m`r`n")
[Console]::Out.Write("$e[38;5;244m$([char]0x2502)$e[0m > Try `"how does this repository work?`"                                  $e[38;5;244m$([char]0x2502)$e[0m`r`n")
[Console]::Out.Write("$e[38;5;244m$([char]0x2570)$bar$([char]0x256F)$e[0m`r`n")
$i = 0
while ($true) {
    [Console]::Out.Write("$($e)7$e[33;3H$e[38;5;173m$($spin[$i % 10])$e[0m $e[2K$e[38;5;244mIdle ($($i)s)$e[0m")
    [Console]::Out.Write("$e[35;3H$e[2K$e[38;5;244m? for shortcuts            claude-fake $([char]0x00B7) context 12% $([char]0x00B7) $(Get-Date -Format HH:mm:ss)$e[0m$($e)8")
    [Console]::Out.Flush()
    $i++
    Start-Sleep -Seconds 1
}
'@
[IO.File]::WriteAllText("$W\fake\fake-claude.ps1", $fake)

$RP = $null
$DP = $null
$Missing = 0
function Plain([string]$Text) {
    $t = $Text
    if ($env:HAETTY_REAL_HOME) { $t = $t -replace [regex]::Escape($env:HAETTY_REAL_HOME), '%USERPROFILE%' }
    foreach ($n in $env:USERNAME, $env:COMPUTERNAME) { if ($n) { $t = $t -replace "(?i)\b$([regex]::Escape($n))\b", '<name>' } }
    $t
}
function Test-Pipe([string]$Name) { [IO.Directory]::GetFiles('\\.\pipe\') -contains $Name }
function Start-Hidden([string]$File, [string[]]$Arguments) {
    $psi = New-Object Diagnostics.ProcessStartInfo $File
    $psi.Arguments = ($Arguments | ForEach-Object { if ($_ -match '[\s"]' -or $_ -eq '') { '"' + ($_ -replace '(\\*)"', '$1$1\"' -replace '(\\+)$', '$1$1') + '"' } else { $_ } }) -join ' '
    $psi.UseShellExecute = $false; $psi.CreateNoWindow = $true
    [Diagnostics.Process]::Start($psi)
}
function Run-Timed([string]$File, [string[]]$Arguments, [int]$Seconds) {
    $psi = New-Object Diagnostics.ProcessStartInfo $File
    $psi.Arguments = ($Arguments | ForEach-Object { if ($_ -match '[\s"]' -or $_ -eq '') { '"' + ($_ -replace '(\\*)"', '$1$1\"' -replace '(\\+)$', '$1$1') + '"' } else { $_ } }) -join ' '
    $psi.UseShellExecute = $false; $psi.CreateNoWindow = $true; $psi.RedirectStandardOutput = $true; $psi.RedirectStandardError = $true
    $psi.EnvironmentVariables["HAETTY_TEST_TMP"] = $W
    $p = [Diagnostics.Process]::Start($psi)
    $o = $p.StandardOutput.ReadToEndAsync(); $e = $p.StandardError.ReadToEndAsync()
    if (-not $p.WaitForExit($Seconds * 1000)) { Stop-Tree $p.Id; [void]$p.WaitForExit(5000); return @("timed out after $Seconds s") }
    [void]$p.WaitForExit(5000)
    @(($o.Result + $e.Result) -split "`r?`n" | Where-Object { $_ })
}
function Stop-Tree([int]$Id) {
    if (-not $Id) { return }
    $kids = @(Get-CimInstance Win32_Process -Filter "ParentProcessId=$Id" -ErrorAction SilentlyContinue)
    Stop-Process -Id $Id -Force -ErrorAction SilentlyContinue
    foreach ($k in $kids) { Stop-Tree ([int]$k.ProcessId) }
}
function Start-Daemon {
    $script:DP = Start-Hidden $Exe @("daemon")
    for ($i = 0; $i -lt 100 -and -not (Test-Pipe $env:HAETTY_SOCKET); $i++) { Start-Sleep -Milliseconds 100 }
    if (-not (Test-Pipe $env:HAETTY_SOCKET)) { throw "the dev daemon did not start" }
}
function Stop-Daemon { if ($script:DP) { Stop-Tree $script:DP.Id; [void]$script:DP.WaitForExit(10000); $script:DP = $null } }
function Start-Relay([string]$Pipe, [double]$Delay, [string[]]$Command, [string]$Capture = "", [string]$Stats = "") {
    $a = @("--listen", $Pipe, "--delay-ms", $Delay.ToString($inv))
    if ($Capture) { $a += @("--capture", $Capture) }
    if ($Stats) { $a += @("--stats", $Stats) }
    $script:RP = Start-Hidden "$W\bin\relay.exe" ($a + @("--") + $Command)
    for ($i = 0; $i -lt 50 -and -not (Test-Pipe "\\.\pipe\$Pipe"); $i++) { Start-Sleep -Milliseconds 100 }
    Test-Pipe "\\.\pipe\$Pipe"
}
function Stop-Relay { if ($script:RP) { Stop-Tree $script:RP.Id; [void]$script:RP.WaitForExit(5000); $script:RP = $null } }
function Rec([string]$Key, [double]$Value) { [IO.File]::AppendAllText($Res, "$RUN`t$Key`t$($Value.ToString('G6', $inv))`n") }
function Cpu-Percent { [double](@(Get-CimInstance Win32_Processor | Measure-Object -Property LoadPercentage -Average)[0].Average) }
function Lat([string]$Name, [string]$Socket) {
    $o = @(Run-Timed $Latency @("300", "--socket", $Socket) 120 | Where-Object { $_ -match 'median|timed out|panicked|error' })
    $last = if ($o.Count) { $o[-1] } else { "" }
    if ($last -match 'median ([0-9.]+) ms, p95 ([0-9.]+) ms, max ([0-9.]+) ms') {
        Write-Host "  ${Name}: median $($Matches[1]) ms, p95 $($Matches[2]) ms, max $($Matches[3]) ms"
        Rec "lat.$Name.median" ([double]::Parse($Matches[1], $inv)); Rec "lat.$Name.p95" ([double]::Parse($Matches[2], $inv)); Rec "lat.$Name.max" ([double]::Parse($Matches[3], $inv))
    } else { Write-Host "  ${Name}: no result: $(Plain $last)"; $script:Missing++ }
}
function Deflate([byte[]]$Data) {
    $m = New-Object IO.MemoryStream
    $z = New-Object IO.Compression.DeflateStream($m, [IO.Compression.CompressionLevel]::Fastest, $true)
    $z.Write($Data, 0, $Data.Length); $z.Dispose()
    $m.Length
}
function Bytes([string]$Name, [int]$Secs, [string[]]$Program) {
    $cap = "$W\cap\$Name.$RUN"; $stats = "$cap.stats"
    foreach ($f in $cap, "$cap.chunks", $stats) { Remove-Item -LiteralPath $f -ErrorAction SilentlyContinue }
    $pipe = "haetty-test-bm-$tag-b-$Name"
    if (-not (Start-Relay $pipe 0 @($Exe, "bridge") $cap $stats)) { Write-Host "  ${Name}: relay failed"; $script:Missing++; Stop-Relay; return }
    $ao = @(Run-Timed $Attach (@("--socket", "\\.\pipe\$pipe", "--secs", "$Secs", "--") + $Program) ($Secs + 60))
    if ($ao -match 'timed out') { Write-Host "  ${Name}: attach $($ao[-1])"; $script:Missing++ }
    for ($i = 0; $i -lt 100 -and -not (Test-Path -LiteralPath $stats); $i++) { Start-Sleep -Milliseconds 100 }
    Stop-Relay
    if (-not (Test-Path -LiteralPath $stats)) { Write-Host "  ${Name}: no stats from the relay"; $script:Missing++; return }
    $st = (Get-Content -LiteralPath $stats | Select-Object -Last 1) | ConvertFrom-Json
    $data = if (Test-Path -LiteralPath $cap) { [IO.File]::ReadAllBytes($cap) } else { [byte[]]@() }
    $steady = New-Object IO.MemoryStream
    $pos = 0; $chunks = 0; $perChunk = 0L; $perChunkSteady = 0L
    foreach ($l in @(Get-Content -LiteralPath "$cap.chunks" -ErrorAction SilentlyContinue)) {
        $p = $l -split ' '; $t = [double]::Parse($p[0], $inv); $n = [int]$p[1]
        $chunk = New-Object byte[] $n; [Array]::Copy($data, $pos, $chunk, 0, $n); $pos += $n; $chunks++
        $d = Deflate $chunk; $perChunk += $d
        if ($t -ge 3.0) { $steady.Write($chunk, 0, $n); $perChunkSteady += $d }
    }
    $sb = $steady.ToArray()
    $secs = [double]$st.secs
    $out = [ordered]@{
        up_bytes = [double]$st.up; down_bytes = [double]$st.down; secs = $secs; rate_all_Bps = [double]$st.down / [Math]::Max($secs, 1e-9)
        steady_bytes = [double]$st.down_steady; rate_steady_Bps = [double]$st.down_steady / [Math]::Max($secs - 3.0, 1e-9); chunks_kept = [double]$chunks
    }
    if ($data.Length -ge 1000) { $out["deflate_fast_ratio_all"] = (Deflate $data) / $data.Length; $out["deflate_fast_chunk_ratio_all"] = $perChunk / $data.Length }
    if ($sb.Length -ge 1000) { $out["deflate_fast_ratio_steady"] = (Deflate $sb) / $sb.Length; $out["deflate_fast_chunk_ratio_steady"] = $perChunkSteady / $sb.Length }
    foreach ($k in $out.Keys) { Rec "$Name.$k" $out[$k] }
    $g = { param($k) if ($out.Contains($k)) { $out[$k].ToString("0.000", $inv) } else { "-" } }
    Write-Host ("  ${Name}: $($st.down) B down in $($secs.ToString('0.0', $inv)) s = $(($out.rate_all_Bps / 1024).ToString('0.0', $inv)) KB/s (steady $(($out.rate_steady_Bps / 1024).ToString('0.0', $inv)) KB/s); " +
        "deflate (fastest) all/steady $(& $g 'deflate_fast_ratio_all')/$(& $g 'deflate_fast_ratio_steady'), per chunk $(& $g 'deflate_fast_chunk_ratio_all')/$(& $g 'deflate_fast_chunk_ratio_steady')")
}

$S = $null
$rc = 0
try {
    $os = Get-CimInstance Win32_OperatingSystem
    $ver = @(Run-Timed $Exe @("--version") 30) -join ' '
    Write-Host "== build: $ver, release; Windows $($os.Version) (build $($os.BuildNumber)); $([Environment]::ProcessorCount) threads"
    Write-Host "== relay: relay.exe (C#, .NET Framework, timer period 1 ms); compression: .NET DeflateStream (no gzip or zstd here)"
    $tools = Get-TestSshdTools $GitRoot
    $through = ""
    if ($tools) {
        try {
            $S = Start-TestSshd -Dir "$W\sshd" -GitRoot $GitRoot
            Copy-Item -LiteralPath $Exe "$($S.RemoteBin)\haetty.exe"
            $through = if ($tools.WindowsSsh) { $tools.WindowsSsh } else { $tools.GitSsh }
            Write-Host "== isolated sshd: 127.0.0.1:$($S.Port) (Git for Windows' sshd.exe; the client: $(Plain $through)); the remote is this PC with a daemon of its own"
        } catch { Write-Host "== isolated sshd: none ($(Plain $_.Exception.Message))"; $S = $null }
    } else { Write-Host "== isolated sshd: none (no Git for Windows sshd.exe)" }
    for ($RUN = 1; $RUN -le $Runs; $RUN++) {
        $n = 0
        while ((Cpu-Percent) -ge $QuietPercent -and $n -lt $QuietTries) { $n++; Start-Sleep -Seconds 30 }
        Start-Daemon
        $l0 = Cpu-Percent
        Write-Host "== pass $RUN of $Runs, CPU $l0 % (waited $n x 30 s for it below $QuietPercent %)"
        Rec "cpu.start" $l0
        Write-Host "== key -> frame, 120x36, 300 keys (cmd.exe in a session; relay = relay.exe)"
        [void](Run-Timed $Latency @("100", "--socket", $env:HAETTY_SOCKET) 120)
        Lat "a.direct" $env:HAETTY_SOCKET
        $pipeName = "haetty-test-bm-$tag-b"
        if (Start-Relay $pipeName 0 @($Exe, "bridge")) { Lat "b.bridge" "\\.\pipe\$pipeName" } else { Write-Host "  b.bridge: relay failed"; $Missing++ }
        Stop-Relay
        if ($S) {
            $pipeName = "haetty-test-bm-$tag-bs"
            $remote = "$(ConvertTo-TestSshdPosix "$($S.RemoteBin)\haetty.exe") bridge"
            if (Start-Relay $pipeName 0 @($through, "-T", "-F", $S.Config, $S.HostAlias, $remote)) { Lat "b2.ssh-bridge" "\\.\pipe\$pipeName" } else { Write-Host "  b2.ssh-bridge: relay failed"; $Missing++ }
            Stop-Relay
        }
        foreach ($d in ($Delays -split '\s+' | Where-Object { $_ })) {
            $pipeName = "haetty-test-bm-$tag-b$d"
            if (Start-Relay $pipeName ([double]$d) @($Exe, "bridge")) { Lat "c.delay$d" "\\.\pipe\$pipeName" } else { Write-Host "  c.delay${d}: relay failed"; $Missing++ }
            Stop-Relay
        }
        Write-Host "== bytes per second, daemon -> client through the bridge, 120x36, one attached client"
        Bytes "firehose" 10 @("cmd.exe", "/d", "/c", "for /l %i in (0,0,1) do @echo firehose line with some text in it")
        Bytes "firehose-sgr" 10 @("cmd.exe", "/d", "/c", "for /l %i in (0,0,1) do @type $W\fake\sgr.txt")
        Bytes "idle-shell" 30 @("cmd.exe", "/d")
        Bytes "idle-fake-claude" 30 @($ps5, "-NoProfile", "-NoLogo", "-ExecutionPolicy", "Bypass", "-File", "$W\fake\fake-claude.ps1")
        Stop-Daemon
        $l1 = Cpu-Percent
        Rec "cpu.end" $l1
        Write-Host "== CPU at the end: $l1 %"
    }
    Write-Host "== summary (median of $Runs pass(es); min-max in brackets)"
    $vals = [ordered]@{}
    foreach ($l in [IO.File]::ReadAllLines($Res)) {
        if (-not $l) { continue }
        $fields = $l -split "`t"
        if (-not $vals.Contains($fields[1])) { $vals[$fields[1]] = New-Object Collections.Generic.List[double] }
        $vals[$fields[1]].Add([double]::Parse($fields[2], $inv))
    }
    foreach ($k in $vals.Keys) {
        $v = @($vals[$k] | Sort-Object)
        $med = if ($v.Count % 2) { $v[[int][Math]::Floor($v.Count / 2)] } else { ($v[$v.Count / 2 - 1] + $v[$v.Count / 2]) / 2 }
        Write-Host ("{0,-44} {1,14}  [{2} - {3}]  n={4}" -f $k, $med.ToString('G6', $inv), $v[0].ToString('G6', $inv), $v[-1].ToString('G6', $inv), $v.Count)
    }
    if ($Out) { Copy-Item -LiteralPath $Res $Out; Write-Host "results copied to $(Plain $Out)" }
} catch {
    Write-Host "bridge-measure: $(Plain $_.Exception.Message)"
    $rc = 1
} finally {
    Stop-Relay
    Stop-Daemon
    if ($S) { [void](Stop-TestSshd $S) }
}
if ($Missing -and -not $rc) { Write-Host "bridge-measure: $Missing measurement(s) without a result"; $rc = 1 }
Complete-HaettyRun $rc
exit $rc
