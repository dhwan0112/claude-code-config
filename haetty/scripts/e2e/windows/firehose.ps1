param([Parameter(Mandatory = $true)][string]$Exe)
$ErrorActionPreference = "Continue"
$env:HAETTY_E2E_QUIET = "1"
$Exe = (Resolve-Path -LiteralPath $Exe).ProviderPath
. (Join-Path $PSScriptRoot "lib.ps1")
. (Join-Path $PSScriptRoot "kit.ps1")

$W = New-HaettyRun "firehose" -NoDesktop
if (-not $W) { throw "firehose.ps1: no run folder (lib.ps1 failed)" }
$W = (Get-Item -LiteralPath $W).FullName
$script:RunStart = (Get-Date).AddSeconds(-2)
$script:OwnedByPid = @{}

$OrigExe = $Exe
$ExeDir = Split-Path -Parent $OrigExe
New-Item -ItemType Directory -Force "$W\bin" | Out-Null
Copy-Item -LiteralPath $OrigExe -Destination "$W\bin\haetty.exe" -Force -ErrorAction Stop
$HlSrc = Join-Path $ExeDir "haetty-headless.exe"
if (Test-Path -LiteralPath $HlSrc) {
    Copy-Item -LiteralPath $HlSrc -Destination "$W\bin\haetty-headless.exe" -Force -ErrorAction Stop
}
$Exe = "$W\bin\haetty.exe"

foreach ($stale in "go", "started", "stop", "stats") {
    Remove-Item -LiteralPath "$W\$stale" -Force -ErrorAction SilentlyContinue
}

function Read-ProcPath([System.Diagnostics.Process]$Proc) {
    for ($try = 0; $try -lt 10; $try++) {
        try {
            $path = $Proc.MainModule.FileName
            if ($path) { return $path }
        } catch {}
        if ($try -eq 0) {
            try {
                $row = Get-CimInstance Win32_Process -Filter "ProcessId = $($Proc.Id)" -ErrorAction SilentlyContinue
                if ($row -and $row.ExecutablePath) { return [string]$row.ExecutablePath }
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
            $row = Get-CimInstance Win32_Process -Filter "ProcessId = $PidVal" -ErrorAction SilentlyContinue
            if (-not $row -or [int]$row.ParentProcessId -ne $WantParent) {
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
function Daemon-Pid {
    $r = Run-Cli @("status", "--json") @{ HAETTY_LOG = "warn" } $W 10000
    if ($r.rc -ne 0 -or -not $r.out) { return -1 }
    try {
        $st = $r.out | ConvertFrom-Json
        if ($st -and $st.daemon_pid) {
            $dp = [int]$st.daemon_pid
            Track-Pid $dp $script:RunStart "$W\"
            return $dp
        }
    } catch { return -1 }
    0
}
function Stop-Firehose {
    Track-RunProcs
    Capture-Children
    if ($script:Gui -and -not $script:Gui.HasExited -and $script:OwnedByPid.ContainsKey($script:Gui.Id)) {
        try { $script:Gui.Kill() } catch {}
        [void](Wait-Until { $script:Gui.HasExited } 10000)
    }
    $d = Daemon-Pid
    Capture-Children
    if ($d -gt 0 -and $script:OwnedByPid.ContainsKey($d)) {
        $dp = $script:OwnedByPid[$d]
        try { if (-not $dp.HasExited) { $dp.Kill() } } catch {}
        [void](Wait-Until { try { $dp.HasExited } catch { $true } } 10000)
    }
    Track-RunProcs
    Capture-Children
    foreach ($pr in @($script:OwnedByPid.Values)) {
        try { if (-not $pr.HasExited) { $pr.Kill() } } catch {}
    }
    foreach ($pr in @($script:OwnedByPid.Values)) {
        [void](Wait-Until { try { $pr.HasExited } catch { $true } } 5000)
    }
}

$floodSrc = @'
using System; using System.Diagnostics; using System.IO; using System.Text; using System.Threading;
public static class FirehoseFlood {
  const string Dir = @"__DIR__";
  const long MaxLifeMs = 120000;
  static volatile bool done = false;
  public static int Main() {
    string go = Path.Combine(Dir, "go");
    string stop = Path.Combine(Dir, "stop");
    Stopwatch life = Stopwatch.StartNew();
    while (!File.Exists(go)) {
      if (File.Exists(stop) || life.ElapsedMilliseconds >= MaxLifeMs) return 0;
      Thread.Sleep(50);
    }
    Thread watcher = new Thread(delegate() {
      while (!File.Exists(stop) && life.ElapsedMilliseconds < MaxLifeMs) Thread.Sleep(50);
      done = true;
    });
    watcher.IsBackground = true;
    watcher.Start();
    StringBuilder sb = new StringBuilder(4608);
    for (int i = 0; i < 128; i++) sb.Append("firehose line with some text in it\r\n");
    byte[] chunk = Encoding.ASCII.GetBytes(sb.ToString());
    Stream s = Console.OpenStandardOutput();
    long total = 0;
    Stopwatch sw = Stopwatch.StartNew();
    bool marked = false;
    while (!done) {
      try {
        s.Write(chunk, 0, chunk.Length);
        total += chunk.Length;
        if (!marked && total >= 65536) {
          s.Flush();
          File.WriteAllText(Path.Combine(Dir, "started"), total.ToString(), new UTF8Encoding(false));
          marked = true;
        }
      } catch (IOException) { break; }
    }
    sw.Stop();
    try {
      File.WriteAllText(Path.Combine(Dir, "stats"), total + " " + Math.Max(1L, sw.ElapsedMilliseconds), new UTF8Encoding(false));
    } catch (IOException) { }
    return 0;
  }
}
'@

function Measure-Latency([string]$Label) {
    $sum = 0; $max = 0; $okCount = 0
    for ($i = 0; $i -lt 20; $i++) {
        $sw = [Diagnostics.Stopwatch]::StartNew()
        $r = Run-Cli @("status", "--json") @{ HAETTY_LOG = "warn" } $W 15000
        $sw.Stop()
        $ms = [int]$sw.ElapsedMilliseconds
        $sum += $ms
        if ($ms -gt $max) { $max = $ms }
        $parsed = $null
        try { $parsed = $r.out | ConvertFrom-Json } catch {}
        if ($r.rc -eq 0 -and $parsed -and @($parsed.sessions | Where-Object { $_.state -eq "running" }).Count -ge 1) {
            $okCount++
        }
        Start-Sleep -Milliseconds 100
    }
    $avg = [int][Math]::Round($sum / 20.0)
    Write-Host ("{0,-10} avg {1} ms, max {2} ms ({3}/20 ok)" -f "${Label}:", $avg, $max, $okCount)
    if ($okCount -eq 20) {
        Ok "$Label status --json responded 20/20 (avg $avg ms, max $max ms)"
    } else {
        Bad "$Label latency" "$okCount/20 ok (avg $avg ms, max $max ms)"
    }
}

try {
    Remove-Item -LiteralPath "$W\bin\flood.exe" -Force -ErrorAction SilentlyContinue
    [IO.File]::WriteAllText("$W\flood.cs", $floodSrc.Replace("__DIR__", $W), (New-Object Text.UTF8Encoding $false))
    $ps5 = Join-Path $env:SystemRoot "System32\WindowsPowerShell\v1.0\powershell.exe"
    & $ps5 -NoProfile -NonInteractive -Command "Add-Type -TypeDefinition ([IO.File]::ReadAllText('$W\flood.cs')) -OutputAssembly '$W\bin\flood.exe' -OutputType ConsoleApplication" | Out-Null
    if (-not (Test-Path -LiteralPath "$W\bin\flood.exe")) { throw "firehose.ps1: flood.exe was not built" }

    $env:HAETTY_LOG = "warn"
    $al = @($Exe, "--cols", "120", "--rows", "40", "--restore-tabs", "false", "--start-folder", "launch") + (Engine-Args) + @("$W\bin\flood.exe")
    $script:Gui = Start-Quiet $al $W
    Track-Proc $script:Gui
    $ready = Wait-Until { @(Sessions | Where-Object { $_.state -eq "running" }).Count -ge 1 } 15000
    [void](Daemon-Pid)
    Capture-Children
    if ($ready) { Ok "window started on quiet desktop with flood helper running" } else { Bad "start" "no running session in status --json" }

    Start-Sleep 1
    Measure-Latency "idle"

    [IO.File]::WriteAllText("$W\go", "1", (New-Object Text.UTF8Encoding $false))
    $flooding = Wait-Until { Test-Path -LiteralPath "$W\started" } 5000
    $firstBytes = if ($flooding) { ([IO.File]::ReadAllText("$W\started")).Trim() } else { "0" }
    if ($flooding -and $firstBytes -match '^\d+$' -and [int64]$firstBytes -ge 65536) {
        Ok "firehose stdout flood flowing ($firstBytes+ bytes written before measurements)"
    } else {
        Bad "flood start" "started=$flooding bytes=$firstBytes"
    }
    Start-Sleep 1
    Measure-Latency "firehose"

    $script:Gui.Refresh()
    if (-not $script:Gui.HasExited) { Ok "window stayed up through sustained stdout flood" } else { Bad "window exited" "exit code $($script:Gui.ExitCode)" }
    [IO.File]::WriteAllText("$W\stop", "1", (New-Object Text.UTF8Encoding $false))
    $gotStats = Wait-Until { Test-Path -LiteralPath "$W\stats" } 5000
    $totalBytes = 0L; $elapsedMs = 0L
    if ($gotStats) {
        $parts = ([IO.File]::ReadAllText("$W\stats")).Trim() -split ' '
        if ($parts.Count -eq 2 -and $parts[0] -match '^\d+$' -and $parts[1] -match '^\d+$') {
            $totalBytes = [int64]$parts[0]; $elapsedMs = [int64]$parts[1]
        }
    }
    if ($totalBytes -ge 1048576 -and $elapsedMs -gt 0) {
        $mb = [Math]::Round(([double]$totalBytes) / 1MB, 2)
        $mbps = [Math]::Round((([double]$totalBytes) / 1MB) / (([double]$elapsedMs) / 1000.0), 2)
        Ok "firehose output: $mb MB in $elapsedMs ms ($mbps MB/s)"
    } else {
        Bad "firehose output" "stats=$gotStats bytes=$totalBytes ms=$elapsedMs (need >= 1 MB)"
    }
} catch {
    Script-Error $_
} finally {
    try { [IO.File]::WriteAllText("$W\stop", "1", (New-Object Text.UTF8Encoding $false)) } catch {}
    Stop-Firehose
    Start-Sleep -Milliseconds 400
    Track-RunProcs
    $rem = @($script:OwnedByPid.Values | Where-Object { try { -not $_.HasExited } catch { $false } }).Count
    $liveDaemon = Daemon-Pid
    if ($rem -eq 0 -and $liveDaemon -eq 0) { Ok "no process of this run is left" } else { Bad "leftovers" "$rem process(es), daemon $(if ($liveDaemon -lt 0) { 'unknown: haetty status could not be read' } else { $liveDaemon })" }
    foreach ($pr in @($script:OwnedByPid.Values)) {
        try { $pr.Dispose() } catch {}
    }
}
Total "firehose (Windows)"
exit (Get-HaettyFailed)
