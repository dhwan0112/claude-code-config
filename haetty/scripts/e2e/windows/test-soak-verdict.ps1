# Runs the Windows soak verdict on the synthetic series (scripts/e2e/soak-cases/windows) and compares each with expect.txt.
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
    $r = Get-SoakVerdict (Read-SoakSeries (Join-Path $cases "windows\$name.csv")) ([int]$dur) "yes" $engine $limit $grid
    $got = if ($r.Ok) { "PASS" } else { "FAIL" }
    if ($got -ne $want) { $bad++ }
    "{0,-9} {1,-22} want {2} got {3}" -f $(if ($got -eq $want) { "ok" } else { "MISMATCH" }), $name, $want, $got
}
"mismatches: $bad"
exit $bad
