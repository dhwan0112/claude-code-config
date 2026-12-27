param([Parameter(Mandatory = $true)][string]$Exe)
$ErrorActionPreference = "Continue"
$env:HAETTY_E2E_QUIET = "1"
$Exe = (Resolve-Path -LiteralPath $Exe).ProviderPath
. (Join-Path $PSScriptRoot "lib.ps1")
. (Join-Path $PSScriptRoot "kit.ps1")

$W = New-HaettyRun "firehose" -NoDesktop
if (-not $W) { throw "firehose.ps1: no run folder (lib.ps1 failed)" }

$floodSrc = @'
using System; using System.Diagnostics; using System.IO; using System.Text; using System.Threading;
public static class FirehoseFlood {
  const string Dir = @"__DIR__";
  static volatile bool done = false;
  public static int Main() {
    string go = Path.Combine(Dir, "go");
    string stop = Path.Combine(Dir, "stop");
    while (!File.Exists(go)) {
      if (File.Exists(stop)) return 0;
      Thread.Sleep(50);
    }
    Thread watcher = new Thread(delegate() {
      while (!File.Exists(stop)) Thread.Sleep(50);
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
    [IO.File]::WriteAllText("$W\flood.cs", $floodSrc.Replace("__DIR__", $W), (New-Object Text.UTF8Encoding $false))
    $ps5 = Join-Path $env:SystemRoot "System32\WindowsPowerShell\v1.0\powershell.exe"
    & $ps5 -NoProfile -NonInteractive -Command "Add-Type -TypeDefinition ([IO.File]::ReadAllText('$W\flood.cs')) -OutputAssembly '$W\bin\flood.exe' -OutputType ConsoleApplication" | Out-Null
    if (-not (Test-Path -LiteralPath "$W\bin\flood.exe")) { throw "firehose.ps1: flood.exe was not built" }

    $env:HAETTY_LOG = "warn"
    $al = @($Exe, "--cols", "120", "--rows", "40", "--restore-tabs", "false", "--start-folder", "launch") + (Engine-Args) + @("$W\bin\flood.exe")
    $script:Gui = Start-Quiet $al $W
    $ready = Wait-Until { @(Sessions | Where-Object { $_.state -eq "running" }).Count -ge 1 } 15000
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
    [void](Wait-Until { Test-Path -LiteralPath "$W\stats" } 3000)
    if (Test-Path -LiteralPath "$W\stats") {
        $parts = ([IO.File]::ReadAllText("$W\stats")).Trim() -split ' '
        if ($parts.Count -eq 2 -and [int64]$parts[1] -gt 0) {
            $mb = [Math]::Round(([double]$parts[0]) / 1MB, 2)
            $mbps = [Math]::Round((([double]$parts[0]) / 1MB) / (([double]$parts[1]) / 1000.0), 2)
            Write-Host "INFO firehose output: $mb MB in $($parts[1]) ms ($mbps MB/s)"
        }
    }
} catch {
    Script-Error $_
} finally {
    try { [IO.File]::WriteAllText("$W\stop", "1", (New-Object Text.UTF8Encoding $false)) } catch {}
    Stop-All
    Start-Sleep -Milliseconds 400
    $rem = @(Get-CimInstance Win32_Process | Where-Object { $_.ExecutablePath -and $_.ExecutablePath.StartsWith("$W\", [StringComparison]::OrdinalIgnoreCase) }).Count
    if ($rem -eq 0) { Ok "no process of this run is left" } else { Bad "leftovers" "$rem process(es) left" }
}
Total "firehose (Windows)"
exit (Get-HaettyFailed)
