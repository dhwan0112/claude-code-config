param(
    [string]$Exe = "",
    [string]$From = "",
    [string]$Ca = "",
    [int]$Runs = 5
)
$ErrorActionPreference = "Continue"
$env:HAETTY_E2E_QUIET = "1"
if (-not $Exe -and $From) { $Exe = Join-Path $From "haetty-0.90.0.exe" }
if (-not $Ca) { $Ca = Join-Path $PSScriptRoot "..\..\..\crates\haetty-update\tests\TEST-ONLY-ca.pem" }
. (Join-Path $PSScriptRoot "lib.ps1")
. (Join-Path $PSScriptRoot "kit.ps1")

if (-not $Exe -or -not (Test-Path -LiteralPath $Exe -PathType Leaf)) {
    Write-Host "SKIP update-timing.ps1: pass -Exe <update-test haetty.exe> or -From <tools\build.ps1 -UpdateTest folder>"
    Write-Host "TOTAL update-timing (Windows): 0 passed, 0 failed"
    exit 0
}
if (-not (Test-Path -LiteralPath $Ca -PathType Leaf)) { throw "update-timing.ps1: missing test CA '$Ca'" }
$Exe = (Resolve-Path -LiteralPath $Exe).ProviderPath
$Ca = (Resolve-Path -LiteralPath $Ca).ProviderPath

$W = New-HaettyRun "updtiming" -NoDesktop
if (-not $W) { throw "update-timing.ps1: no run folder (lib.ps1 failed)" }

$realRoot = Join-Path $env:HAETTY_REAL_LOCALAPPDATA "Programs\haetty"
$realLnk = Join-Path $env:HAETTY_REAL_APPDATA "Microsoft\Windows\Start Menu\Programs\haetty.lnk"
function Real-State {
    $r = if (Test-Path -LiteralPath $realRoot) { (Get-ChildItem -LiteralPath $realRoot -Force | ForEach-Object { "$($_.Name)@$($_.LastWriteTimeUtc.Ticks)" }) -join "," } else { "absent" }
    $l = if (Test-Path -LiteralPath $realLnk) { (Get-Item -LiteralPath $realLnk).LastWriteTimeUtc.Ticks } else { "absent" }
    "$r|$l"
}
$real0 = Real-State

Remove-Item env:HAETTY_INSTANCE -ErrorAction SilentlyContinue
foreach ($d in "$W\local", "$W\roaming") { New-Item -ItemType Directory -Force $d | Out-Null }
$env:LOCALAPPDATA = "$W\local"
$env:APPDATA = "$W\roaming"
$env:HAETTY_LOG = "trace"
$env:HAETTY_UPDATE_TEST = "1"
$env:HAETTY_UPDATE_TEST_FIRST_MS = "0"
$env:HAETTY_UPDATE_TEST_ROOT = $Ca
foreach ($k in "HTTPS_PROXY", "ALL_PROXY", "NO_PROXY") { Remove-Item "env:$k" -ErrorAction SilentlyContinue }

$hangSrc = @'
using System; using System.Collections.Generic; using System.IO; using System.Net; using System.Net.Sockets; using System.Text;
public static class HangServer {
  public static int Main(string[] a) {
    TcpListener l = new TcpListener(IPAddress.Loopback, 0);
    l.Start(8);
    int port = ((IPEndPoint)l.LocalEndpoint).Port;
    File.WriteAllText(a[0], port.ToString(), new UTF8Encoding(false));
    List<TcpClient> held = new List<TcpClient>();
    while (true) { held.Add(l.AcceptTcpClient()); }
  }
}
'@

$tickerSrc = @'
using System; using System.Threading;
public static class FrameTicker {
  public static int Main() {
    for (int i = 0; i < 15; i++) {
      Console.WriteLine("the quick brown fox jumps over the lazy dog 0123456789 " + i);
      Console.Out.Flush();
      Thread.Sleep(100);
    }
    Thread.Sleep(600000);
    return 0;
  }
}
'@

function Median-Of([int[]]$Values) {
    if (-not $Values -or $Values.Count -eq 0) { return -1 }
    $s = @($Values | Sort-Object)
    $s[[int][Math]::Floor(($s.Count - 1) / 2)]
}
function Pct95-Of([int[]]$Values) {
    if (-not $Values -or $Values.Count -eq 0) { return -1 }
    $s = @($Values | Sort-Object)
    $idx = [int][Math]::Ceiling($s.Count * 0.95) - 1
    if ($idx -lt 0) { $idx = 0 }
    if ($idx -ge $s.Count) { $idx = $s.Count - 1 }
    $s[$idx]
}

$hangProc = $null
try {
    $ps5 = Join-Path $env:SystemRoot "System32\WindowsPowerShell\v1.0\powershell.exe"
    [IO.File]::WriteAllText("$W\hang.cs", $hangSrc, (New-Object Text.UTF8Encoding $false))
    & $ps5 -NoProfile -NonInteractive -Command "Add-Type -TypeDefinition ([IO.File]::ReadAllText('$W\hang.cs')) -OutputAssembly '$W\bin\hang.exe' -OutputType ConsoleApplication" | Out-Null
    if (-not (Test-Path -LiteralPath "$W\bin\hang.exe")) { throw "update-timing.ps1: hang.exe was not built" }

    [IO.File]::WriteAllText("$W\ticker.cs", $tickerSrc, (New-Object Text.UTF8Encoding $false))
    & $ps5 -NoProfile -NonInteractive -Command "Add-Type -TypeDefinition ([IO.File]::ReadAllText('$W\ticker.cs')) -OutputAssembly '$W\bin\ticker.exe' -OutputType ConsoleApplication" | Out-Null
    if (-not (Test-Path -LiteralPath "$W\bin\ticker.exe")) { throw "update-timing.ps1: ticker.exe was not built" }

    $hangProc = Start-Process -FilePath "$W\bin\hang.exe" -ArgumentList "`"$W\port`"" -WindowStyle Hidden -PassThru
    $portReady = Wait-Until { (Test-Path -LiteralPath "$W\port") -and ((Get-Item -LiteralPath "$W\port").Length -gt 0) } 5000
    if (-not $portReady) { throw "update-timing.ps1: hanging server wrote no port" }
    $port = ([IO.File]::ReadAllText("$W\port")).Trim()
    Ok "hanging local listener ready on 127.0.0.1:$port"

    function Run-Mode([string]$Tag, [string]$Label, [string]$CfgLine, [bool]$ExpectCheck) {
        [IO.File]::WriteAllText("$W\cfg\config", "$CfgLine`n", (New-Object Text.UTF8Encoding $false))
        $starts = @()
        $fgOk = $true
        for ($n = 1; $n -le $Runs; $n++) {
            $logFile = "$W\$Tag-$n.log"
            Remove-Item -LiteralPath $logFile -ErrorAction SilentlyContinue
            $env:HAETTY_LOG_FILE = $logFile
            $sw = [Diagnostics.Stopwatch]::StartNew()
            $al = @($Exe, "--cols", "80", "--rows", "24", "--restore-tabs", "false", "--start-folder", "launch") + (Engine-Args) + @("$W\bin\ticker.exe")
            $script:Gui = Start-Quiet $al $W
            $drawn = Wait-Until { (Test-Path -LiteralPath $logFile) -and (Select-String -LiteralPath $logFile -Pattern 'frame drawn in \d+ us' -Quiet -ErrorAction SilentlyContinue) } 15000
            $sw.Stop()
            if ($drawn) { $starts += [int]$sw.ElapsedMilliseconds }
            $fg = [HW]::GetForegroundWindow(); $fp = 0; [void][HW]::GetWindowThreadProcessId($fg, [ref]$fp)
            if ($fp -eq $script:Gui.Id) { $fgOk = $false }
            Start-Sleep -Milliseconds 1800
            Stop-All
            Start-Sleep -Milliseconds 400
        }
        $log1 = "$W\$Tag-1.log"
        $draws = @(if (Test-Path -LiteralPath $log1) {
            Select-String -LiteralPath $log1 -Pattern 'frame drawn in (\d+) us' -ErrorAction SilentlyContinue |
                ForEach-Object { [int]$_.Matches[0].Groups[1].Value }
        })
        $checking = @(if (Test-Path -LiteralPath $log1) {
            Select-String -LiteralPath $log1 -Pattern 'update check' -ErrorAction SilentlyContinue
        }).Count
        $startMed = Median-Of $starts
        $drawMed = Median-Of $draws
        $drawP95 = Pct95-Of $draws
        Write-Host ("{0,-28} start ms: {1} (median {2})  draw us: median {3} p95 {4} ({5} frames)  check lines in log: {6}" -f $Label, ($starts -join ' '), $startMed, $drawMed, $drawP95, $draws.Count, $checking)
        if ($starts.Count -eq $Runs -and $draws.Count -ge 1) {
            Ok "$Label drew frames on all $Runs/$Runs runs (median start $startMed ms, draw median $drawMed us p95 $drawP95 us)"
        } else {
            Bad "$Tag runs" "$($starts.Count)/$Runs started, $($draws.Count) frames"
        }
        if ($fgOk) { Ok "${Label}: active desktop kept its foreground window" } else { Bad "$Tag focus" "haetty took the active desktop foreground" }
        if ($ExpectCheck) {
            if ($checking -ge 1 -and $startMed -lt 5000) {
                Ok "${Label}: update check ran in background ($checking log line(s)) without blocking start ($startMed ms)"
            } else {
                Bad "$Tag check" "check lines=$checking, median start=${startMed} ms"
            }
        } else {
            if ($checking -eq 0) {
                Ok "${Label}: update check stayed off (0 log lines)"
            } else {
                Bad "$Tag off" "unexpected $checking update check line(s)"
            }
        }
    }

    Run-Mode "off" "update-check off" "update-check = false" $false
    Run-Mode "hanging" "check hanging (no answer)" "update-url = https://localhost:$port/r" $true
} catch {
    Script-Error $_
} finally {
    Stop-All
    if ($hangProc -and -not $hangProc.HasExited) { Stop-Process -Id $hangProc.Id -Force -ErrorAction SilentlyContinue }
    if ((Real-State) -eq $real0) { Ok "the real install folder and Start menu are as before" } else { Bad "real" "changed" }
}
Total "update-timing (Windows)"
exit (Get-HaettyFailed)
