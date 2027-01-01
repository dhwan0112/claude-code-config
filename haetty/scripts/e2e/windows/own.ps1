function Hold-Process([int]$Id, [datetime]$Since = [Diagnostics.Process]::GetCurrentProcess().StartTime, [string]$Path = "") {
    $p = $null
    try {
        $p = [Diagnostics.Process]::GetProcessById($Id)
        [void]$p.Handle
        if (-not $p.HasExited -and $p.StartTime -ge $Since) {
            $file = $null
            for ($i = 0; $Path -and $i -lt 100 -and -not $p.HasExited; $i++) {
                try { $file = $p.MainModule.FileName } catch {}
                if ($file) { break }
                Start-Sleep -Milliseconds 20; $p.Refresh()
            }
            if (-not $Path -or $file -ieq $Path) { return $p }
        }
    } catch {}
    if ($p) { $p.Dispose() }
}
function Hold-Listed($Row, [datetime]$Since = [Diagnostics.Process]::GetCurrentProcess().StartTime) {
    if (-not $Row -or -not $Row.CreationDate) { return }
    $p = Hold-Process ([int]$Row.ProcessId) $Since
    if (-not $p) { return }
    if ([Math]::Abs(($p.StartTime - $Row.CreationDate).TotalMilliseconds) -le 10) { return $p }
    $p.Dispose()
}
function Test-Under([string]$File, [string]$Dir) {
    $one, $top = $File, $Dir | ForEach-Object { $_ -replace '^\\\\\?\\(?!UNC\\)', '' }
    if ($one -notmatch '^[A-Za-z]:\\' -or $top -notmatch '^[A-Za-z]:\\') { return $false }
    $one = [IO.Path]::GetFullPath($one); $top = [IO.Path]::GetFullPath($top).TrimEnd('\')
    $top.Length -gt 3 -and $one.StartsWith("$top\", [StringComparison]::OrdinalIgnoreCase)
}
function Hold-Under([string]$Dir, [datetime]$Since = [Diagnostics.Process]::GetCurrentProcess().StartTime) {
    foreach ($row in @(Get-CimInstance Win32_Process -ErrorAction Stop)) { if ($row.ExecutablePath -and (Test-Under $row.ExecutablePath $Dir)) { Hold-Listed $row $Since } }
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
            foreach ($c in @(Hold-Children $held[$i] $rows)) { if (@($held | Where-Object { $_.Id -eq $c.Id }).Count -eq 0) { $held.Add($c) } else { $c.Dispose() } }
        }
        Stop-Held $held
    }
}
