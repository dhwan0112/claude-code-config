. (Join-Path $PSScriptRoot "count.ps1")
. (Join-Path $PSScriptRoot "own.ps1")
$psi = New-Object Diagnostics.ProcessStartInfo (Join-Path $env:SystemRoot "System32\cmd.exe"), "/d /c ping -n 60 127.0.0.1 & rem"
$psi.UseShellExecute = $false; $psi.CreateNoWindow = $true; $psi.RedirectStandardOutput = $true
$root = [Diagnostics.Process]::Start($psi)
$kids = @(); $placed = @()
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
    $late = @(); $taken = 0; $kept = 0
    foreach ($i in 1..10) {
        $fresh = [Diagnostics.Process]::Start($psi)
        $held = $null; $wrong = $null
        try {
            if ($i -le 5) { $held = Hold-Process $fresh.Id -Path $psi.FileName } else { $wrong = Hold-Process $fresh.Id -Path "$env:SystemRoot\System32\ping.exe"; $held = Hold-Process $fresh.Id -Path $psi.FileName }
            if ($wrong) { $taken++ }
            if ($held) { $h = $held.SafeHandle; $held.Refresh(); if ([object]::ReferenceEquals($h, $held.SafeHandle) -and -not $h.IsClosed) { $kept++ } } else { $late += $i }
        } finally { Stop-HeldTree $fresh; foreach ($x in $held, $wrong, $fresh) { if ($x) { $x.Dispose() } } }
    }
    if ($late.Count -eq 0) { Ok "a process just started is held by its path, 10 of 10" } else { Bad "fresh" "not held: $($late.Count) of 10" }
    if ($taken -eq 0) { Ok "a process just started is refused for another program's path, 5 of 5" } else { Bad "fresh path" "held: $taken of 5" }
    if ($kept -eq 10) { Ok "Refresh keeps the held handle open" } else { Bad "refresh" "the handle stayed in $kept of 10" }
    if (-not (Hold-Process 0)) { Ok "number 0 is refused" } else { Bad "zero" "held" }
    $under = @(
        @("C:\t\run\a.exe", "C:\t\run", $true), @("\\?\C:\t\run\a.exe", "C:\t\run", $true), @("C:\t\run\a.exe", "\\?\c:\T\RUN\", $true),
        @("C:\t\run2\a.exe", "C:\t\run", $false), @("C:\t\run\..\b.exe", "C:\t\run", $false), @("C:\t\run", "C:\t\run", $false),
        @("C:\t\a.exe", "C:\", $false), @("C:\t\a.exe", "", $false), @("", "C:\t", $false), @("C:\t\a.exe", "t", $false)
    )
    $wrongs = @($under | Where-Object { (Test-Under $_[0] $_[1]) -ne $_[2] } | ForEach-Object { "'$($_[0])' in '$($_[1])'" })
    if (-not $wrongs.Count) { Ok "a path is in a folder only below it: $($under.Count) cases, a longer name, '..', a drive and no folder refused" } else { Bad "under" ($wrongs -join '; ') }
    $base = Join-Path $(if ($env:HAETTY_TEST_TMP) { $env:HAETTY_TEST_TMP } else { Join-Path $env:PUBLIC "haetty-test" }) "own-$PID"
    foreach ($d in "$base\run", "$base\run2") { New-Item -ItemType Directory -Force $d | Out-Null; Copy-Item (Join-Path $env:SystemRoot "System32\cmd.exe") "$d\own.exe" }
    $placed = @(foreach ($program in "$base\run\own.exe", "\\?\$base\run\own.exe", "$base\run2\own.exe") {
            $one = New-Object Diagnostics.ProcessStartInfo $program, "/d /q /k"
            $one.UseShellExecute = $false; $one.CreateNoWindow = $true; $one.RedirectStandardInput = $true; $one.RedirectStandardOutput = $true
            [Diagnostics.Process]::Start($one)
        })
    $found = @(Hold-Under "$base\run")
    if ((($found.Id | Sort-Object) -join " ") -eq (($placed[0, 1].Id | Sort-Object) -join " ")) { Ok "the programs of a folder are found, also one started by its \\?\ path; the folder beside it is not touched" } else { Bad "programs of a folder" "$($found.Id -join ' ') of $($placed.Id -join ' ')" }
    Stop-Held $found
    if ($placed[0].WaitForExit(5000) -and $placed[1].WaitForExit(5000) -and -not $placed[2].HasExited -and -not @(Hold-Under "$base\run").Count) { Ok "they are ended, and the one beside still runs" } else { Bad "end of a folder's programs" "ended: $($placed.HasExited -join ' ')" }
    Stop-HeldTree $root
    if ($root.WaitForExit(5000) -and $ping -and $ping.WaitForExit(5000)) { Ok "the tree is ended" } else { Bad "tree" "something still runs" }
} catch { Bad "script error" "$($_.InvocationInfo.ScriptName):$($_.InvocationInfo.ScriptLineNumber): $($_.Exception.Message)" } finally {
    Stop-Held $kids; Stop-Held $root; Stop-Held $placed
    foreach ($one in $placed) { [void]$one.WaitForExit(5000) }
    if ($base -and (Test-Path -LiteralPath $base)) { Remove-Item -LiteralPath $base -Recurse -Force -ErrorAction SilentlyContinue }
}
Write-Host "TOTAL own.ps1: $(Get-HaettyPassed) passed, $(Get-HaettyFailed) failed"
exit (Get-HaettyFailed)
