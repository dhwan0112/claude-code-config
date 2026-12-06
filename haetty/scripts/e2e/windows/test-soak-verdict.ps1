# Runs the Windows soak verdict on the synthetic series (scripts/e2e/soak-cases/windows) and compares each with expect.txt.
. (Join-Path $PSScriptRoot "soak-verdict.ps1")
$cases = Join-Path $PSScriptRoot "..\soak-cases"
$bad = 0
foreach ($line in Get-Content (Join-Path $cases "expect.txt")) {
    if (-not $line.Trim()) { continue }
    $f = @($line.Trim() -split '\s+')
    $name, $want, $dur = $f[0..2]
    $engine = if ($f.Count -gt 3) { $f[3] } else { "" }
    $limit = if ($f.Count -gt 4) { [long]$f[4] } else { 0 }
    $grid = if ($f.Count -gt 5) { $f[5] } else { "" }
    $r = Get-SoakVerdict (Read-SoakSeries (Join-Path $cases "windows\$name.csv")) ([int]$dur) "yes" $engine $limit $grid
    $got = if ($r.Ok) { "PASS" } else { "FAIL" }
    if ($got -ne $want) { $bad++ }
    "{0,-9} {1,-22} want {2} got {3}" -f $(if ($got -eq $want) { "ok" } else { "MISMATCH" }), $name, $want, $got
}
"mismatches: $bad"
exit $bad
