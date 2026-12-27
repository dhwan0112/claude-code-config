function Hold-Process([int]$Id, [datetime]$Since = [Diagnostics.Process]::GetCurrentProcess().StartTime, [string]$Path = "") {
    try {
        $p = [Diagnostics.Process]::GetProcessById($Id)
        [void]$p.Handle
        if ($p.HasExited -or $p.StartTime -lt $Since) { return }
        if ($Path -and $p.MainModule.FileName -ine $Path) { return }
        $p
    } catch {}
}
function Hold-Listed($Row, [datetime]$Since = [Diagnostics.Process]::GetCurrentProcess().StartTime) {
    if (-not $Row -or -not $Row.CreationDate) { return }
    $p = Hold-Process ([int]$Row.ProcessId) $Since
    if ($p -and [Math]::Abs(($p.StartTime - $Row.CreationDate).TotalMilliseconds) -le 10) { $p }
}
function Hold-Children([Diagnostics.Process]$Parent, $Rows) {
    foreach ($row in @($Rows)) { if ($row -and [int]$row.ParentProcessId -eq $Parent.Id) { Hold-Listed $row $Parent.StartTime } }
}
function Stop-Held($Process) { foreach ($p in @($Process)) { if ($p) { try { if (-not $p.HasExited) { $p.Kill() } } catch {} } } }
function Stop-HeldTree([Diagnostics.Process]$Root) {
    if (-not $Root) { return }
    try { [void]$Root.Handle } catch { return }
    $held = New-Object System.Collections.Generic.List[Diagnostics.Process]
    $held.Add($Root)
    foreach ($round in 1, 2) {
        $rows = @(Get-CimInstance Win32_Process -ErrorAction SilentlyContinue)
        for ($i = 0; $i -lt $held.Count; $i++) {
            foreach ($c in @(Hold-Children $held[$i] $rows)) { if (@($held | Where-Object { $_.Id -eq $c.Id }).Count -eq 0) { $held.Add($c) } }
        }
        Stop-Held $held
    }
}
