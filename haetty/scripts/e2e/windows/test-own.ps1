. (Join-Path $PSScriptRoot "count.ps1")
. (Join-Path $PSScriptRoot "own.ps1")
$psi = New-Object Diagnostics.ProcessStartInfo (Join-Path $env:SystemRoot "System32\cmd.exe"), "/d /c ping -n 60 127.0.0.1 & rem"
$psi.UseShellExecute = $false; $psi.CreateNoWindow = $true; $psi.RedirectStandardOutput = $true
$root = [Diagnostics.Process]::Start($psi)
$kids = @()
try {
    for ($i = 0; $i -lt 40 -and @($kids | Where-Object { $_.ProcessName -eq "PING" }).Count -eq 0; $i++) { Start-Sleep -Milliseconds 250; $kids = @(Hold-Children $root @(Get-CimInstance Win32_Process)) }
    $ping = @($kids | Where-Object { $_.ProcessName -eq "PING" }) | Select-Object -First 1
    if ($ping) { Ok "the child is found (pid $($ping.Id))" } else { Bad "child" "no ping under $($root.Id)" }
    $me = [Diagnostics.Process]::GetCurrentProcess()
    $older = [pscustomobject]@{ ProcessId = $PID; ParentProcessId = $root.Id; CreationDate = $me.StartTime }
    if (@(Hold-Children $root @($older)).Count -eq 0) { Ok "an older process with the same parent number is refused" } else { Bad "older" "taken as a child" }
    if (Hold-Listed $older) { Ok "a row with the right start time is held" } else { Bad "row" "refused" }
    $other = [pscustomobject]@{ ProcessId = $PID; ParentProcessId = 0; CreationDate = $me.StartTime.AddSeconds(1) }
    if (-not (Hold-Listed $other)) { Ok "a row with another start time is refused" } else { Bad "start" "held" }
    if (-not (Hold-Process $PID $root.StartTime)) { Ok "a process older than the given time is refused" } else { Bad "since" "held" }
    if (-not (Hold-Process $root.Id -Path "$env:SystemRoot\System32\ping.exe")) { Ok "another program's path is refused" } else { Bad "path" "held" }
    $late = @()
    foreach ($i in 1..10) {
        $fresh = [Diagnostics.Process]::Start($psi)
        try { if (-not (Hold-Process $fresh.Id -Path $psi.FileName)) { $late += $i } } finally { Stop-HeldTree $fresh }
    }
    if ($late.Count -eq 0) { Ok "a process just started is held by its path, 10 of 10" } else { Bad "fresh" "not held: $($late.Count) of 10" }
    if (-not (Hold-Process 0)) { Ok "number 0 is refused" } else { Bad "zero" "held" }
    Stop-HeldTree $root
    if ($root.WaitForExit(5000) -and $ping -and $ping.WaitForExit(5000)) { Ok "the tree is ended" } else { Bad "tree" "something still runs" }
} finally { Stop-Held $kids; Stop-Held $root }
Write-Host "TOTAL own.ps1: $(Get-HaettyPassed) passed, $(Get-HaettyFailed) failed"
exit (Get-HaettyFailed)
