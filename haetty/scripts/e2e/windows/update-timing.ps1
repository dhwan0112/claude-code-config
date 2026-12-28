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
$origExe = (Resolve-Path -LiteralPath $Exe).ProviderPath
$Ca = (Resolve-Path -LiteralPath $Ca).ProviderPath

$W = New-HaettyRun "updtiming" -NoDesktop
if (-not $W) { throw "update-timing.ps1: no run folder (lib.ps1 failed)" }

Copy-Item -LiteralPath $origExe "$W\bin\haetty.exe" -Force
$origHeadless = Join-Path (Split-Path $origExe) "haetty-headless.exe"
if (Test-Path -LiteralPath $origHeadless -PathType Leaf) {
    Copy-Item -LiteralPath $origHeadless "$W\bin\haetty-headless.exe" -Force
}
$Exe = "$W\bin\haetty.exe"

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
foreach ($k in "HTTP_PROXY", "HTTPS_PROXY", "ALL_PROXY", "NO_PROXY") { Remove-Item "env:$k" -ErrorAction SilentlyContinue }

$hangSrc = @'
using System; using System.Collections.Generic; using System.IO; using System.Net; using System.Net.Sockets; using System.Text; using System.Threading;
public static class HangServer {
  static readonly object Gate = new object();
  static readonly List<TcpClient> Held = new List<TcpClient>();
  static readonly Encoding Utf8 = new UTF8Encoding(false);
  static void AcceptLoop(TcpListener l, string countFile) {
    while (true) {
      TcpClient c;
      try { c = l.AcceptTcpClient(); } catch (Exception) { return; }
      lock (Gate) {
        Held.Add(c);
        try { File.WriteAllText(countFile, Held.Count.ToString(), Utf8); } catch (IOException) { }
      }
    }
  }
  public static int Main(string[] a) {
    string portFile = a[0];
    string countFile = a[1];
    File.WriteAllText(countFile, "0", Utf8);
    TcpListener v4 = new TcpListener(IPAddress.Loopback, 0);
    v4.Start(16);
    int port = ((IPEndPoint)v4.LocalEndpoint).Port;
    TcpListener v6 = null;
    try {
      v6 = new TcpListener(IPAddress.IPv6Loopback, port);
      v6.Start(16);
      Thread t6 = new Thread(delegate() { AcceptLoop(v6, countFile); });
      t6.IsBackground = true;
      t6.Start();
    } catch (Exception) { }
    File.WriteAllText(portFile, port.ToString(), Utf8);
    AcceptLoop(v4, countFile);
    return 0;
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
function Accepted-Count {
    if (-not (Test-Path -LiteralPath "$W\accepted")) { return 0 }
    $raw = ([IO.File]::ReadAllText("$W\accepted")).Trim()
    if ($raw -match '^\d+$') { [int]$raw } else { 0 }
}
function Stop-Iteration {
    try { Stop-Gui } catch {}
    $ticks = @(Get-CimInstance Win32_Process | Where-Object { $_.ExecutablePath -and $_.ExecutablePath -ieq "$W\bin\ticker.exe" })
    foreach ($tk in $ticks) { Stop-Process -Id $tk.ProcessId -Force -ErrorAction SilentlyContinue }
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

    $hangProc = Start-Process -FilePath "$W\bin\hang.exe" -ArgumentList "`"$W\port`" `"$W\accepted`"" -WindowStyle Hidden -PassThru
    $portReady = Wait-Until { (Test-Path -LiteralPath "$W\port") -and ((Get-Item -LiteralPath "$W\port").Length -gt 0) } 5000
    if (-not $portReady) { throw "update-timing.ps1: hanging server wrote no port" }
    $port = ([IO.File]::ReadAllText("$W\port")).Trim()
    Ok "hanging local listener ready on 127.0.0.1:$port"

    function Run-Mode([string]$Tag, [string]$Label, [string]$CfgLine, [bool]$ExpectCheck) {
        [IO.File]::WriteAllText("$W\cfg\config", "$CfgLine`n", (New-Object Text.UTF8Encoding $false))
        $hangProc.Refresh()
        $aliveBefore = -not $hangProc.HasExited
        $accBefore = Accepted-Count
        $starts = @()
        $failedLines = 0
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
            Start-Sleep -Milliseconds 1800
            Stop-Iteration
            Start-Sleep -Milliseconds 400
            if (Test-Path -LiteralPath $logFile) {
                $failedLines += @(Select-String -LiteralPath $logFile -Pattern 'update check: failed' -ErrorAction SilentlyContinue).Count
            }
        }
        $hangProc.Refresh()
        $aliveAfter = -not $hangProc.HasExited
        $accDelta = (Accepted-Count) - $accBefore
        $log1 = "$W\$Tag-1.log"
        $log1HasStart = (Test-Path -LiteralPath $log1) -and (Select-String -LiteralPath $log1 -Pattern 'frame drawn in \d+ us' -Quiet -ErrorAction SilentlyContinue)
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
        Write-Host ("{0,-28} start ms: {1} (median {2})  draw us: median {3} p95 {4} ({5} frames)  check lines in log: {6}  accepted: {7}" -f $Label, ($starts -join ' '), $startMed, $drawMed, $drawP95, $draws.Count, $checking, $accDelta)
        if ($starts.Count -eq $Runs -and $startMed -gt 0 -and $draws.Count -ge 5) {
            Ok "$Label drew frames on all $Runs/$Runs runs (median start $startMed ms, draw median $drawMed us p95 $drawP95 us, $($draws.Count) frames)"
        } else {
            Bad "$Tag runs" "$($starts.Count)/$Runs started (median $startMed ms), $($draws.Count) frames (want >=5)"
        }
        if ($ExpectCheck) {
            if ($aliveBefore -and $aliveAfter) {
                Ok "${Label}: hanging listener stayed alive before and after all $Runs runs"
            } else {
                Bad "$Tag listener" "aliveBefore=$aliveBefore aliveAfter=$aliveAfter"
            }
            if ($starts.Count -eq $Runs -and $startMed -gt 0 -and $accDelta -ge $Runs -and $failedLines -eq 0 -and $checking -ge 1) {
                Ok "${Label}: listener accepted and held $accDelta connection(s) across $Runs runs (0 failed checks)"
            } else {
                Bad "$Tag check" "starts=$($starts.Count)/$Runs, medianStart=${startMed} ms, accepted=$accDelta (want >=$Runs), failedLines=$failedLines, checkLines=$checking"
            }
        } else {
            if ($log1HasStart -and $checking -eq 0 -and $accDelta -eq 0) {
                Ok "${Label}: update check stayed off (log recorded start, 0 check lines, 0 connections)"
            } else {
                Bad "$Tag off" "logHasStart=$log1HasStart, checkLines=$checking, accepted=$accDelta"
            }
        }
        [pscustomobject]@{ startMed = $startMed; drawMed = $drawMed; drawP95 = $drawP95; runs = $starts.Count; draws = $draws.Count }
    }

    $offRes = Run-Mode "off" "update-check off" "update-check = false" $false
    $hangRes = Run-Mode "hanging" "check hanging (no answer)" "update-url = https://localhost:$port/r" $true
    $startLimit = [Math]::Max($offRes.startMed * 3, $offRes.startMed + 1000)
    if ($offRes.startMed -gt 0 -and $hangRes.startMed -gt 0 -and $hangRes.startMed -le $startLimit) {
        Ok "hanging start median ($($hangRes.startMed) ms) did not block against off ($($offRes.startMed) ms, limit $startLimit ms)"
    } else {
        Bad "start comparison" "off=$($offRes.startMed) ms, hanging=$($hangRes.startMed) ms (limit $startLimit ms)"
    }
} catch {
    Script-Error $_
} finally {
    Stop-Iteration
    if ($hangProc -and -not $hangProc.HasExited) {
        Stop-Process -Id $hangProc.Id -Force -ErrorAction SilentlyContinue
        [void]$hangProc.WaitForExit(5000)
    }
    Stop-All
    Start-Sleep -Milliseconds 400
    $rem = @(Get-CimInstance Win32_Process | Where-Object { $_.ExecutablePath -and $_.ExecutablePath.StartsWith("$W\", [StringComparison]::OrdinalIgnoreCase) }).Count
    if ($rem -eq 0) { Ok "no process of this run is left" } else { Bad "leftovers" "$rem process(es) left" }
    if ((Real-State) -eq $real0) { Ok "the real install folder and Start menu are as before" } else { Bad "real" "changed" }
}
Total "update-timing (Windows)"
exit (Get-HaettyFailed)
