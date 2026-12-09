# Runs the Windows soak verdict on the synthetic series (scripts/e2e/soak-cases/windows) and compares each with expect.txt.
# Also: the sessions are judged in the order they first appear in the series, as soak-verdict.py judges them.
. (Join-Path $PSScriptRoot "soak-verdict.ps1")
$cases = Join-Path $PSScriptRoot "..\soak-cases"
$bad = 0
foreach ($line in Get-Content (Join-Path $cases "expect.txt")) {
    if (-not $line.Trim()) { continue }
    $fields = @($line.Trim() -split '\s+')
    $name, $want, $dur = $fields[0..2]
    $engine = if ($fields.Count -gt 3) { $fields[3] } else { "" }
    $limit = if ($fields.Count -gt 4) { [long]$fields[4] } else { 0 }
    $grid = if ($fields.Count -gt 5) { $fields[5] } else { "" }
    $csv = Join-Path $cases "windows\$name.csv"
    $series = Read-SoakSeries $csv
    $r = Get-SoakVerdict $series ([int]$dur) "yes" $engine $limit $grid
    $got = if ($r.Ok) { "PASS" } else { "FAIL" }
    $read = @(); foreach ($row in $series.Rows | Where-Object { $null -ne $_.sessions_rows }) { foreach ($k in @($row.sessions_rows.Keys)) { if ($read -notcontains $k) { $read += $k } } }
    $file = @(); foreach ($m in [regex]::Matches([IO.File]::ReadAllText($csv), '(?m)(?<=[,;])([^,;:\r\n]+):\d+(?=;|\r?$)')) { if ($file -notcontains $m.Groups[1].Value) { $file += $m.Groups[1].Value } }
    $order = ($read -join ' ') -ceq ($file -join ' ')
    if ($got -ne $want -or -not $order) { $bad++ }
    $tail = if ($order) { "" } else { "; sessions read as [$($read -join ' ')], the series has [$($file -join ' ')]" }
    "{0,-9} {1,-22} want {2} got {3}{4}" -f $(if ($got -eq $want -and $order) { "ok" } else { "MISMATCH" }), $name, $want, $got, $tail
}
"mismatches: $bad"
exit $bad
