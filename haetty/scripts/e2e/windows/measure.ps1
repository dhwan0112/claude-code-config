param(
    [string]$Profile = "dist",
    [string]$Exe = "",
    [string]$Headless = "",
    [string]$Latency = "",
    [string]$Engine = $env:ENGINE,
    [switch]$NoGhostty
)
$ErrorActionPreference = "Continue"
. (Join-Path $PSScriptRoot "..\..\test-guard.ps1")
. (Join-Path $PSScriptRoot "quiet.ps1")
. (Join-Path $PSScriptRoot "own.ps1")

$repo = (Resolve-Path (Join-Path $PSScriptRoot "..\..\..")).ProviderPath
$useNoGhostty = $NoGhostty.IsPresent -or ([bool]$env:NOGHOSTTY)
$utf8NoBom = New-Object Text.UTF8Encoding $false
$inv = [Globalization.CultureInfo]::InvariantCulture
$script:RunStart = (Get-Date).AddSeconds(-2)
$script:OwnedByPid = @{}
$enteredHeavy = $false
$rc = 0
$missing = 0

function Write-Lf([string]$Path, [string]$Text) {
    $parent = Split-Path -Parent $Path
    if ($parent) { New-Item -ItemType Directory -Force $parent | Out-Null }
    [IO.File]::WriteAllText($Path, ($Text -replace "`r`n", "`n"), $utf8NoBom)
}

function Invoke-Bounded([string]$FileName, [string[]]$ArgList, [string]$WorkDir, [int]$TimeoutMs, [hashtable]$ExtraEnv = @{}) {
    $psi = New-Object System.Diagnostics.ProcessStartInfo
    $psi.FileName = $FileName
    foreach ($a in $ArgList) { [void]$psi.ArgumentList.Add($a) }
    if ($WorkDir) { $psi.WorkingDirectory = $WorkDir }
    $psi.UseShellExecute = $false
    $psi.CreateNoWindow = $true
    $psi.RedirectStandardOutput = $true
    $psi.RedirectStandardError = $true
    $psi.StandardOutputEncoding = $utf8NoBom
    $psi.StandardErrorEncoding = $utf8NoBom
    foreach ($ek in $ExtraEnv.Keys) {
        if ($null -eq $ExtraEnv[$ek]) { [void]$psi.Environment.Remove($ek) }
        else { $psi.Environment[$ek] = [string]$ExtraEnv[$ek] }
    }
    $proc = [System.Diagnostics.Process]::Start($psi)
    try {
        $outTask = $proc.StandardOutput.ReadToEndAsync()
        $errTask = $proc.StandardError.ReadToEndAsync()
        $ended = $proc.WaitForExit($TimeoutMs)
        if (-not $ended) {
            try { $proc.Kill() } catch {}
            [void]$proc.WaitForExit(5000)
            return [pscustomobject]@{ Rc = -1; Out = ""; Err = "timed out after $TimeoutMs ms" }
        }
        $outTxt = if ($outTask.Wait(5000)) { [string]$outTask.Result } else { "" }
        $errTxt = if ($errTask.Wait(5000)) { [string]$errTask.Result } else { "" }
        [pscustomobject]@{ Rc = $proc.ExitCode; Out = $outTxt; Err = $errTxt }
    } finally {
        $proc.Dispose()
    }
}

if (-not $Exe) {
    . (Join-Path $repo "tools\windows-env.ps1")
    . (Join-Path $repo "tools\heavy.ps1")
    $buildInfo = Set-HaettyBuildEnv
    Enter-HaettyHeavy "measure.ps1 ($Profile)"
    $enteredHeavy = $true
    try {
        $targetRoot = $buildInfo.TargetDir
        if ($useNoGhostty) {
            $targetRoot = "$targetRoot-native"
            $env:CARGO_TARGET_DIR = $targetRoot
        }
        $profArgs = if ($Profile -ceq "release") { @("--release"); $profDir = "release" } else { $profDir = $Profile; @("--profile", $Profile) }
        $featArgs = if ($useNoGhostty) { @("--no-default-features") } else { @() }
        $commonArgs = @("build", "-q") + $profArgs + $featArgs + @("--target", "x86_64-pc-windows-gnu")
        foreach ($pkgArgs in @(
            @("-p", "haetty-gui", "-p", "haetty-headless"),
            @("-p", "haetty-daemon", "--example", "latency")
        )) {
            $res = Invoke-Bounded "cargo" ($commonArgs + $pkgArgs) $repo 1800000
            $combined = (($res.Out + "`n" + $res.Err) -split "`r?`n" | Where-Object { $_.Trim() } | Select-Object -Last 3)
            foreach ($ln in $combined) { Write-Host $ln }
            if ($res.Rc -ne 0) {
                Write-Host "measure.ps1: cargo build failed (exit $($res.Rc))"
                exit 2
            }
        }
        $outDir = Join-Path $targetRoot "x86_64-pc-windows-gnu\$profDir"
        $Exe = Join-Path $outDir "haetty.exe"
        if (-not $Headless) { $Headless = Join-Path $outDir "haetty-headless.exe" }
        if (-not $Latency) { $Latency = Join-Path $outDir "examples\latency.exe" }
    } finally {
        if ($enteredHeavy) { Exit-HaettyHeavy; $enteredHeavy = $false }
    }
}

if (-not (Test-Path -LiteralPath $Exe -PathType Leaf)) {
    Write-Host "measure.ps1: missing haetty.exe at $Exe"
    exit 2
}
$origExe = (Resolve-Path -LiteralPath $Exe).ProviderPath
if (-not $Headless) { $Headless = Join-Path (Split-Path $origExe) "haetty-headless.exe" }
if (-not (Test-Path -LiteralPath $Headless -PathType Leaf)) {
    Write-Host "measure.ps1: missing haetty-headless.exe at $Headless"
    exit 2
}
$origHeadless = (Resolve-Path -LiteralPath $Headless).ProviderPath
if (-not $Latency) {
    $candLat = Join-Path (Split-Path $origExe) "examples\latency.exe"
    if (Test-Path -LiteralPath $candLat -PathType Leaf) { $Latency = $candLat }
}
$origLatency = if ($Latency -and (Test-Path -LiteralPath $Latency -PathType Leaf)) { (Resolve-Path -LiteralPath $Latency).ProviderPath } else { "" }

$run = Initialize-HaettyGuard -Name HAETTY_TEST_TMP
Set-HaettyClaudeGuard
Set-HaettyRunEnv
$W = Join-Path $run "measure"
Assert-HaettyPath $W
foreach ($d in $W, "$W\bin", "$W\data", "$W\state\tabs", "$W\cfg", "$W\local", "$W\roaming") {
    New-Item -ItemType Directory -Force $d | Out-Null
}

Copy-Item -LiteralPath $origExe "$W\bin\haetty.exe" -Force -ErrorAction Stop
Copy-Item -LiteralPath $origHeadless "$W\bin\haetty-headless.exe" -Force -ErrorAction Stop
$BinExe = "$W\bin\haetty.exe"
$HeadlessExe = "$W\bin\haetty-headless.exe"
$LatencyExe = ""
if ($origLatency) {
    Copy-Item -LiteralPath $origLatency "$W\bin\latency.exe" -Force -ErrorAction Stop
    $LatencyExe = "$W\bin\latency.exe"
}

foreach ($k in "HAETTY_WINDOW", "HAETTY_ATTACH", "SSH_CONNECTION", "SSH_CLIENT", "SSH_TTY") {
    Remove-Item "env:$k" -ErrorAction SilentlyContinue
}
$tag = "$PID-$([IO.Path]::GetRandomFileName().Replace('.', ''))"
$env:HAETTY_INSTANCE = "dev"
$env:HAETTY_SOCKET = "\\.\pipe\haetty-test-measure-$tag"
$env:HAETTY_STATE_DIR = "$W\state"
$env:HAETTY_CONFIG_DIR = "$W\cfg"
$env:LOCALAPPDATA = "$W\local"
$env:APPDATA = "$W\roaming"
if ($Engine) { $env:HAETTY_ENGINE = $Engine } else { Remove-Item env:HAETTY_ENGINE -ErrorAction SilentlyContinue }
Assert-HaettyRunEnv

$engArgs = if ($Engine) { @("--engine", $Engine) } else { @() }
$engLabel = "$(if ($Engine) { $Engine } else { 'ghostty' })$(if ($useNoGhostty) { ' (no libghostty)' } else { '' })"

$helperSrc = @'
using System;
using System.Globalization;
using System.IO;
using System.Runtime.InteropServices;
using System.Text;
using System.Threading;
public static class MeasureHelper {
  [DllImport("kernel32.dll")] static extern IntPtr GetStdHandle(int n);
  [DllImport("kernel32.dll")] static extern bool GetConsoleMode(IntPtr h, out uint m);
  [DllImport("kernel32.dll")] static extern bool SetConsoleMode(IntPtr h, uint m);
  static void EnableVt() {
    IntPtr o = GetStdHandle(-11); uint m;
    if (GetConsoleMode(o, out m)) SetConsoleMode(o, m | 0x0004);
  }
  static void GenData(string dir) {
    Encoding ascii = Encoding.ASCII;
    using (FileStream fs = new FileStream(Path.Combine(dir, "lines"), FileMode.Create, FileAccess.Write))
    using (BufferedStream bs = new BufferedStream(fs, 131072)) {
      for (int i = 0; i < 400000; i++) {
        byte[] b = ascii.GetBytes("line " + i.ToString(CultureInfo.InvariantCulture) + " of plain text output\n");
        bs.Write(b, 0, b.Length);
      }
    }
    byte[] wrapLine = new byte[1001];
    for (int i = 0; i < 1000; i++) wrapLine[i] = (byte)'x';
    wrapLine[1000] = (byte)'\n';
    using (FileStream fs = new FileStream(Path.Combine(dir, "wrapped"), FileMode.Create, FileAccess.Write))
    using (BufferedStream bs = new BufferedStream(fs, 131072)) {
      for (int i = 0; i < 12000; i++) bs.Write(wrapLine, 0, wrapLine.Length);
    }
    using (FileStream fs = new FileStream(Path.Combine(dir, "sgr"), FileMode.Create, FileAccess.Write))
    using (BufferedStream bs = new BufferedStream(fs, 131072)) {
      StringBuilder sb = new StringBuilder(64);
      for (int i = 0; i < 1000000; i++) {
        sb.Clear();
        sb.Append("\x1b[38;2;");
        sb.Append(i % 256).Append(';').Append((i * 7) % 256).Append(';').Append((i * 13) % 256).Append('m');
        sb.Append(i).Append("\x1b[0m ");
        byte[] b = ascii.GetBytes(sb.ToString());
        bs.Write(b, 0, b.Length);
      }
    }
  }
  static int Emit(string filePath) {
    EnableVt();
    byte[] buf = new byte[65536];
    using (FileStream fs = new FileStream(filePath, FileMode.Open, FileAccess.Read, FileShare.Read))
    using (Stream sout = Console.OpenStandardOutput()) {
      int n;
      while ((n = fs.Read(buf, 0, buf.Length)) > 0) sout.Write(buf, 0, n);
      sout.Flush();
    }
    return 0;
  }
  static int Fill(int lines) {
    EnableVt();
    using (Stream sout = Console.OpenStandardOutput()) {
      byte[] buf = Encoding.ASCII.GetBytes(new string('0', 119) + "\r\n");
      for (int i = 0; i < lines; i++) {
        string num = i.ToString(CultureInfo.InvariantCulture);
        int pad = 119 - num.Length;
        for (int z = 0; z < 119; z++) buf[z] = z < pad ? (byte)'0' : (byte)num[z - pad];
        sout.Write(buf, 0, buf.Length);
      }
      sout.Flush();
    }
    Thread.Sleep(600000);
    return 0;
  }
  static int EchoInput() {
    EnableVt();
    byte[] buf = new byte[256];
    using (Stream sin = Console.OpenStandardInput())
    using (Stream sout = Console.OpenStandardOutput()) {
      int n;
      while ((n = sin.Read(buf, 0, buf.Length)) > 0) {
        sout.Write(buf, 0, n);
        sout.Flush();
      }
    }
    return 0;
  }
  public static int Main(string[] a) {
    if (a.Length >= 2 && a[0] == "gen-data") { GenData(a[1]); return 0; }
    if (a.Length >= 2 && a[0] == "emit") return Emit(a[1]);
    if (a.Length >= 2 && a[0] == "fill") return Fill(int.Parse(a[1], CultureInfo.InvariantCulture));
    if (a.Length >= 1 && a[0] == "echo-input") return EchoInput();
    return 2;
  }
}
'@

function Store-Held([System.Diagnostics.Process]$Held) {
    if (-not $Held) { return }
    if ($script:OwnedByPid.ContainsKey($Held.Id)) {
        if (-not [object]::ReferenceEquals($script:OwnedByPid[$Held.Id], $Held)) { $Held.Dispose() }
        return
    }
    $script:OwnedByPid[$Held.Id] = $Held
}
function Track-Proc([System.Diagnostics.Process]$Proc, [string]$WantPath = $BinExe) {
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
    $exeFile = ""
    for ($try = 0; $try -lt 40 -and -not $pr.HasExited; $try++) {
        try { $exeFile = $pr.MainModule.FileName } catch {}
        if ($exeFile) { break }
        Start-Sleep -Milliseconds 20
        $pr.Refresh()
    }
    if (-not $exeFile -or -not $exeFile.StartsWith("$W\", [StringComparison]::OrdinalIgnoreCase)) {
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
function Status-Obj {
    $res = Invoke-Bounded $BinExe @("status", "--json") $W 30000 @{ HAETTY_LOG = "warn"; HAETTY_LOG_FILE = $null }
    if ($res.Rc -ne 0 -or -not $res.Out) { return $null }
    try { $res.Out | ConvertFrom-Json } catch { $null }
}
function Daemon-Pid {
    $st = Status-Obj
    if ($null -eq $st) { return -1 }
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
function Stop-Case([int]$GuiPid) {
    try { Track-RunProcs } catch {}
    Capture-Children
    if ($GuiPid -gt 0 -and $script:OwnedByPid.ContainsKey($GuiPid)) {
        Stop-Held $script:OwnedByPid[$GuiPid]
        [void](Wait-For 15 { try { $script:OwnedByPid[$GuiPid].HasExited } catch { $true } })
    }
    $dp = Daemon-Pid
    Capture-Children
    if ($dp -gt 0 -and $script:OwnedByPid.ContainsKey($dp)) {
        Stop-Held $script:OwnedByPid[$dp]
        [void](Wait-For 15 { try { $script:OwnedByPid[$dp].HasExited } catch { $true } })
    }
    try { Track-RunProcs } catch {}
    Capture-Children
    Stop-Held @($script:OwnedByPid.Values)
    foreach ($pr in @($script:OwnedByPid.Values)) {
        [void](Wait-For 5 { try { $pr.HasExited } catch { $true } })
    }
    Start-Sleep -Milliseconds 500
}

function Invoke-FilledCase([string]$HelperExe, [int]$Tabs) {
    Write-Host "== GUI + daemon, $Tabs tab(s), 120x36, scrollback filled, idle"
    $sep = [string][char]0x1f
    $savedArgs = "fill${sep}12000"
    $sb = New-Object System.Text.StringBuilder
    $dirField = $W.Replace('\', '\\'); $exeField = $HelperExe.Replace('\', '\\')
    for ($idx = 2; $idx -le $Tabs; $idx++) {
        [void]$sb.Append("tab$idx`t$dirField`t$exeField`t$savedArgs`t`t0`t0`n")
    }
    Write-Lf "$W\state\tabs\last.tsv" $sb.ToString()
    $env:HAETTY_LOG = "info"
    $env:HAETTY_LOG_FILE = "$W\gui-filled-$Tabs.log"
    $words = @($BinExe) + $engArgs + @("--cols", "120", "--rows", "36", "--start-folder", "launch", $HelperExe, "fill", "12000")
    $guiProc = Start-Quiet $words $W
    $gid = $guiProc.Id
    Track-Proc $guiProc $BinExe
    $up = Wait-For 20 { ((Quiet-Size $gid)[0] -gt 0) -and ((Daemon-Pid) -gt 0) }
    try { Track-RunProcs } catch {}
    Capture-Children
    if (-not $up) {
        Write-Host "  measure.ps1: filled $Tabs window did not come up within 20 s"
        $script:missing++
        Stop-Case $gid
        return
    }
    Start-Sleep -Seconds 20
    $dpid = Daemon-Pid
    $gHeld = if ($script:OwnedByPid.ContainsKey($gid)) { $script:OwnedByPid[$gid] } else { $null }
    $dHeld = if ($dpid -gt 0 -and $script:OwnedByPid.ContainsKey($dpid)) { $script:OwnedByPid[$dpid] } else { $null }
    if (-not $gHeld -or -not $dHeld) {
        Write-Host "  measure.ps1: filled $Tabs missing GUI or daemon handle (gui=$gid daemon=$dpid)"
        $script:missing++
        Stop-Case $gid
        return
    }
    $gHeld.Refresh(); $dHeld.Refresh()
    $gCpu0 = $gHeld.TotalProcessorTime.TotalMilliseconds
    $dCpu0 = $dHeld.TotalProcessorTime.TotalMilliseconds
    Start-Sleep -Seconds 30
    $gHeld.Refresh(); $dHeld.Refresh()
    $gCpuMs = [int][Math]::Round($gHeld.TotalProcessorTime.TotalMilliseconds - $gCpu0)
    $dCpuMs = [int][Math]::Round($dHeld.TotalProcessorTime.TotalMilliseconds - $dCpu0)
    $gPrivKb = [int64][Math]::Round($gHeld.PrivateMemorySize64 / 1024.0)
    $dPrivKb = [int64][Math]::Round($dHeld.PrivateMemorySize64 / 1024.0)
    $dThreads = $dHeld.Threads.Count
    $st = Status-Obj
    $sessCount = if ($st -and $st.sessions) { @($st.sessions).Count } else { 0 }
    Write-Host "  sessions $sessCount; GUI $gCpuMs ms CPU, PrivateBytes $gPrivKb kB; daemon $dCpuMs ms CPU, PrivateBytes $dPrivKb kB, $dThreads threads"
    if ($sessCount -ne $Tabs) {
        Write-Host "  measure.ps1: $sessCount session(s) where $Tabs were asked for; the numbers above are not for $Tabs tab(s)"
        $script:missing++
    }
    Stop-Case $gid
}

try {
    $ps5 = Join-Path $env:SystemRoot "System32\WindowsPowerShell\v1.0\powershell.exe"
    $HelperExe = "$W\bin\measure-helper.exe"
    Write-Lf "$W\measure-helper.cs" $helperSrc
    $compRes = Invoke-Bounded $ps5 @(
        "-NoProfile", "-NonInteractive", "-Command",
        "Add-Type -TypeDefinition ([IO.File]::ReadAllText('$W\measure-helper.cs')) -OutputAssembly '$HelperExe' -OutputType ConsoleApplication"
    ) $W 60000
    if ($compRes.Rc -ne 0 -or -not (Test-Path -LiteralPath $HelperExe -PathType Leaf)) {
        throw "failed to compile measure-helper.exe: $($compRes.Err)"
    }

    $verRes = Invoke-Bounded $BinExe @("--version") $W 15000 @{ HAETTY_LOG = "warn"; HAETTY_LOG_FILE = $null }
    $verStr = ($verRes.Out + " " + $verRes.Err).Trim()
    Write-Host "== build: $verStr, profile $Profile, engine $engLabel"

    Write-Host "== key -> frame through the daemon (120x36, 300 keys)"
    if ($LatencyExe) {
        $latRes = Invoke-Bounded $LatencyExe @("300") $W 180000
        $latLines = @(($latRes.Out + "`n" + $latRes.Err) -split "`r?`n" | Where-Object { $_.Trim() } | Select-Object -Last 2)
        foreach ($ln in $latLines) { Write-Host $ln }
        if ($latRes.Rc -ne 0) { $missing++ }
    } else {
        Write-Host "  SKIP (no latency.exe beside -Exe; pass -Latency or run without -Exe to build it)"
    }

    Write-Host "== throughput through a session (80x24, haetty-headless, stream)"
    $genRes = Invoke-Bounded $HelperExe @("gen-data", "$W\data") $W 120000
    if ($genRes.Rc -ne 0) { throw "gen-data failed: $($genRes.Err)" }
    foreach ($dataName in "lines", "wrapped", "sgr") {
        $dataFile = "$W\data\$dataName"
        $sz = (Get-Item -LiteralPath $dataFile).Length
        $sw = [System.Diagnostics.Stopwatch]::StartNew()
        $hlArgs = $engArgs + @("--cols", "80", "--rows", "24", "--timeout", "300", "-e", "wait-exit 290000", "--dump", "none", "--", $HelperExe, "emit", $dataFile)
        $hlRes = Invoke-Bounded $HeadlessExe $hlArgs $W 310000
        $sw.Stop()
        if ($hlRes.Rc -ne 0) {
            Write-Host "  ${dataName}: failed (exit $($hlRes.Rc)): $($hlRes.Err.Trim())"
            $missing++
        } else {
            $ms = [int64][Math]::Max(1, $sw.ElapsedMilliseconds)
            $mib = [int64][Math]::Floor($sz / 1048576.0)
            $rate = [int64][Math]::Floor(($sz * 1000.0) / $ms / 1048576.0)
            Write-Host "  ${dataName}: $mib MiB in $ms ms = $rate MiB/s"
        }
    }

    Write-Host "== anonymous memory per session, default scrollback filled (examples/mem.rs, 4 sessions x 12 000 lines)"
    Write-Host "  SKIP on Windows (crates/haetty-core/examples/mem.rs reads /proc/self/status for RssAnon and spawns sh -c)"

    Write-Host "== claude 1: SKIP on Windows (measure.ps1 stays isolated from the real Claude Code login; RULES 150)"
    Invoke-FilledCase $HelperExe 1
    Invoke-FilledCase $HelperExe 2
    Invoke-FilledCase $HelperExe 4

    Write-Host "== GUI draw per incremental frame while typing (120x36)"
    $env:HAETTY_LOG = "trace"
    $env:HAETTY_LOG_FILE = "$W\draw.log"
    Remove-Item -LiteralPath "$W\draw.log" -Force -ErrorAction SilentlyContinue
    $drawWords = @($BinExe) + $engArgs + @("--cols", "120", "--rows", "36", "--restore-tabs", "false", "--start-folder", "launch", $HelperExe, "echo-input")
    $drawGui = Start-Quiet $drawWords $W
    $drawId = $drawGui.Id
    Track-Proc $drawGui $BinExe
    $drawUp = Wait-For 20 { ((Quiet-Size $drawId)[0] -gt 0) -and ((Daemon-Pid) -gt 0) }
    try { Track-RunProcs } catch {}
    Capture-Children
    if (-not $drawUp) {
        Write-Host "  measure.ps1: typing window did not come up within 20 s"
        $missing++
    } else {
        Start-Sleep -Seconds 2
        $sampleText = "the quick brown fox jumps over the lazy dog 0123456789"
        foreach ($ch in $sampleText.ToCharArray()) {
            $kName = if ($ch -eq ' ') { "space" } else { "$ch" }
            Quiet-Chord $drawId $kName 60
        }
        Start-Sleep -Seconds 1
    }
    Stop-Case $drawId
    if (Test-Path -LiteralPath "$W\draw.log" -PathType Leaf) {
        $fs = [IO.File]::Open("$W\draw.log", "Open", "Read", "ReadWrite, Delete")
        $logText = try { (New-Object IO.StreamReader $fs, $utf8NoBom).ReadToEnd() } finally { $fs.Dispose() }
        $samples = @(
            [regex]::Matches($logText, 'frame drawn in (\d+) us \(full false\)') |
            ForEach-Object { [int64]$_.Groups[1].Value } |
            Sort-Object
        )
        if ($samples.Count -gt 0) {
            $cnt = $samples.Count
            $med = ($samples[[int][Math]::Floor($cnt / 2.0)] / 1000.0).ToString("F2", $inv)
            $p95 = ($samples[[int][Math]::Floor(($cnt * 95.0) / 100.0)] / 1000.0).ToString("F2", $inv)
            $max = ($samples[$cnt - 1] / 1000.0).ToString("F2", $inv)
            Write-Host "  n=$cnt median $med ms p95 $p95 ms max $max ms"
        } else {
            Write-Host "  measure.ps1: no incremental frame timings recorded"
            $missing++
        }
    } else {
        $missing++
    }
} catch {
    Write-Host "measure.ps1: $($_.InvocationInfo.ScriptName):$($_.InvocationInfo.ScriptLineNumber): $($_.Exception.Message)"
    $rc = 1
} finally {
    if ($enteredHeavy) { try { Exit-HaettyHeavy } catch {} }
    Stop-Case 0
    $rem = @($script:OwnedByPid.Values | Where-Object { try { -not $_.HasExited } catch { $false } })
    $liveD = Daemon-Pid
    if ($rem.Count -gt 0 -or $liveD -ne 0) {
        Write-Host "measure.ps1: leftover processes ($($rem.Count) owned, daemon $(if ($liveD -lt 0) { 'unknown: haetty status could not be read' } else { $liveD }))"
        $rc = 1
    }
    foreach ($pr in @($script:OwnedByPid.Values)) {
        try { $pr.Dispose() } catch {}
    }
}
if ($missing -gt 0 -and $rc -eq 0) {
    Write-Host "measure.ps1: $missing measurement(s) produced no result"
    $rc = 1
}
Complete-HaettyRun $rc
exit $rc
