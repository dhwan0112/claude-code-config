param([Parameter(Mandatory = $true)][string]$Exe)
$ErrorActionPreference = "Continue"
$env:HAETTY_E2E_QUIET = "1"
$Exe = (Resolve-Path -LiteralPath $Exe).ProviderPath
. (Join-Path $PSScriptRoot "lib.ps1")
. (Join-Path $PSScriptRoot "kit.ps1")

$W = New-HaettyRun "firehose" -NoDesktop
if (-not $W) { throw "firehose.ps1: no run folder (lib.ps1 failed)" }

$floodSrc = @'
using System; using System.IO; using System.Text; using System.Threading;
public static class FirehoseFlood {
  const string Dir = @"__DIR__";
  public static int Main() {
    string go = Path.Combine(Dir, "go");
    while (!File.Exists(go)) Thread.Sleep(50);
    File.WriteAllText(Path.Combine(Dir, "started"), "1", new UTF8Encoding(false));
    byte[] line = Encoding.ASCII.GetBytes("firehose line with some text in it\r\n");
    Stream s = Console.OpenStandardOutput();
    while (!File.Exists(Path.Combine(Dir, "stop"))) {
      try { s.Write(line, 0, line.Length); } catch (IOException) { return 0; }
    }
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
    $fg = [HW]::GetForegroundWindow(); $fp = 0; [void][HW]::GetWindowThreadProcessId($fg, [ref]$fp)
    if ($fp -ne $script:Gui.Id) { Ok "quiet desktop: the desktop in use kept its foreground window" } else { Bad "focus" "haetty took the active desktop foreground" }

    Start-Sleep 1
    Measure-Latency "idle"

    [IO.File]::WriteAllText("$W\go", "1", (New-Object Text.UTF8Encoding $false))
    $flooding = Wait-Until { Test-Path -LiteralPath "$W\started" } 5000
    if ($flooding) { Ok "firehose stdout flood started" } else { Bad "flood start" "missing $W\started" }
    Start-Sleep 1
    Measure-Latency "firehose"

    $script:Gui.Refresh()
    if (-not $script:Gui.HasExited) { Ok "window stayed up through sustained stdout flood" } else { Bad "window exited" "exit code $($script:Gui.ExitCode)" }
} catch {
    Script-Error $_
} finally {
    try { [IO.File]::WriteAllText("$W\stop", "1", (New-Object Text.UTF8Encoding $false)) } catch {}
    Stop-All
}
Total "firehose (Windows)"
exit (Get-HaettyFailed)
