$ErrorActionPreference = "Stop"
. (Join-Path $PSScriptRoot "..\scripts\test-guard.ps1")
$run = Initialize-HaettyGuard -Name HAETTY_TEST_TMP
Set-HaettyClaudeGuard
$check = Join-Path $PSScriptRoot "check-e2e-counters.ps1"
$tree = Join-Path $run "counters"; Assert-HaettyPath $tree
$e2e = Join-Path $tree "scripts\e2e\windows"
$toolsDir = Join-Path $tree "tools"
New-Item -ItemType Directory -Force $e2e, $toolsDir | Out-Null
$store = [IO.File]::ReadAllText((Join-Path $PSScriptRoot "..\scripts\e2e\windows\count.ps1"))
[IO.File]::WriteAllText("$e2e\count.ps1", $store)
[IO.File]::WriteAllText("$e2e\lib.ps1", ". (Join-Path `$PSScriptRoot `"count.ps1`")`nfunction Total(`$name) { Write-Host `"TOTAL `${name}: `$(Get-HaettyPassed) passed, `$(Get-HaettyFailed) failed`" }`n")
$script:pass = 0; $script:fail = 0
function Ok([bool]$c, [string]$m, [string]$why = "") { if ($c) { $script:pass++; "PASS $m" } else { $script:fail++; "FAIL $m $why" } }
function Invoke-Check([string]$Root = $tree) {
    $out = @(& $check -Root $Root *>&1 | ForEach-Object { "$_" })
    [pscustomobject]@{ Rc = $LASTEXITCODE; Out = $out }
}
$lib = '. (Join-Path $PSScriptRoot "lib.ps1")'

$ending = 'exit (Get-HaettyFailed)'

function Test-Refused([string]$What, [string[]]$Lines, [int]$Line, [string]$Dir = $e2e, [string]$Name = "case.ps1", [switch]$AsIs) {
    $file = Join-Path $Dir $Name
    if (-not $AsIs) { $Lines += $ending }
    [IO.File]::WriteAllText($file, ($Lines -join "`n") + "`n")
    $r = Invoke-Check
    Remove-Item -LiteralPath $file
    $prefix = "$($file.Substring($tree.Length + 1)):${Line}: "
    $hits = @($r.Out | Where-Object { $_.StartsWith($prefix) })
    $others = @($r.Out | Where-Object { $_ -match '^\S+\.ps1:\d+: ' -and -not $_.StartsWith($file.Substring($tree.Length + 1) + ":") })
    Ok ($r.Rc -eq 1 -and $hits.Count -ge 1 -and $others.Count -eq 0) "refused: $What (line $Line named)" "exit $($r.Rc); $($r.Out -join ' | ')"
}
function Test-Passed([string]$What, [string[]]$Lines, [string]$Dir = $e2e, [string]$Name = "case.ps1", [switch]$AsIs) {
    $file = Join-Path $Dir $Name
    if (-not $AsIs) { $Lines += $ending }
    [IO.File]::WriteAllText($file, ($Lines -join "`n") + "`n")
    $r = Invoke-Check
    Remove-Item -LiteralPath $file
    Ok ($r.Rc -eq 0) "passed: $What" "exit $($r.Rc); $($r.Out -join ' | ')"
}

$r = Invoke-Check
Ok ($r.Rc -eq 0) "the made-up tree alone (count.ps1 and a lib.ps1 that dot-sources it) is clean" "exit $($r.Rc); $($r.Out -join ' | ')"

Test-Refused "an assignment at script level (connections.ps1 before 5fae8af)" @($lib, '$P = "C:\run\p\proj"') 2
Test-Refused "an assignment in another case" @($lib, '$f = [Math]::Min(1.0, 600 / 3600)') 2
Test-Refused "a foreach variable at script level" @($lib, 'foreach ($p in 1..2) { }') 2
Test-Refused "a param of the script" @('param($F)', $lib) 1
Test-Refused "[ref] at script level" @($lib, '[void][int]::TryParse("1", [ref]$p)') 2
Test-Refused "++ at script level" @($lib, '$F++') 2
Test-Refused "a ForEach-Object block at script level (the caller's scope)" @($lib, '1..2 | ForEach-Object { $f = $_ }') 2
Test-Refused "a dot-sourced block" @($lib, '. { $p = 1 }') 2
Test-Refused "a script block value at script level" @($lib, '$posix = { param($p) $p }') 2
Test-Refused "`$script:F in a function" @($lib, 'function Reset { $script:F = 0 }') 2
Test-Refused "`$global:p in a function" @($lib, 'function Up { $global:p++ }') 2
Test-Refused "a function that reads the caller's `$F" @($lib, 'function Any { $F -gt 0 }') 2
Test-Refused "exit `$script:F (a read left behind)" @($lib, 'exit $script:F') 2
Test-Refused "a TOTAL line of its own that reads `$P" @($lib, 'Write-Host "TOTAL x: $P passed"') 2
Test-Refused "`$variable:f" @($lib, '$variable:f = 1') 2
Test-Refused "`${F}" @($lib, '${F} = 0') 2
Test-Refused "Set-Variable -Name" @($lib, 'Set-Variable -Name F -Value 0 -Scope Script') 2
Test-Refused "Set-Variable by position" @($lib, 'Set-Variable p 0') 2
Test-Refused "New-Variable" @($lib, 'New-Variable -Name f -Value 1') 2
Test-Refused "Remove-Variable" @($lib, 'Remove-Variable F') 2
Test-Refused "-OutVariable" @($lib, 'Get-Date -OutVariable f | Out-Null') 2
Test-Refused "-OutVariable with +" @($lib, 'Get-Date -OutVariable +p | Out-Null') 2
Test-Refused "-PipelineVariable" @($lib, '1..2 | ForEach-Object -PipelineVariable p { $_ } | Out-Null') 2
Test-Refused "an accessor as a bare word" @($lib, 'Complete-HaettyRun Get-HaettyFailed') 2
Test-Refused "Ok with a condition first (a Check of its own written as Ok)" @($lib, 'Ok (1 -eq 2) "what" "why"') 2
Test-Refused "Bad with three arguments" @($lib, 'Bad (1 -eq 2) "what" "why"') 2
Test-Refused "a function Ok after lib.ps1" @($lib, 'function Ok($what) { Write-Host "PASS $what" }') 2
Test-Refused "a function Bad after lib.ps1, any case" @($lib, 'function bAD($what, $why) { }') 2
Test-Refused "an alias for Bad" @($lib, 'Set-Alias Bad Write-Host') 2
[IO.File]::WriteAllText("$e2e\user.ps1", "$lib`n. (Join-Path `$PSScriptRoot `"helper.ps1`")`n$ending`n")
Test-Refused "a helper a lib.ps1 script dot-sources that defines Bad" @('function Bad($what, $why) { }') 1 $e2e "helper.ps1"
Remove-Item -LiteralPath "$e2e\user.ps1"
Test-Refused "a script outside scripts\e2e\windows that dot-sources lib.ps1" @('. (Join-Path $PSScriptRoot "..\scripts\e2e\windows\lib.ps1")', '$p = 1') 2 $toolsDir "other.ps1"
Test-Refused "a script that dot-sources count.ps1 alone" @('. (Join-Path $PSScriptRoot "count.ps1")', 'exit $F') 2
Test-Refused "a pair of its own named pass and fail (proxy-tab.ps1, test-idle.ps1 before)" @('$script:pass = 0; $script:fail = 0') 1
Test-Refused "exit `$fail left behind" @('. (Join-Path $PSScriptRoot "count.ps1")', 'exit $fail') 2

[IO.File]::WriteAllText("$e2e\count.ps1", $store + "`$script:passed = 0`n")
$r = Invoke-Check
Ok ($r.Rc -eq 1 -and @($r.Out | Where-Object { $_ -like 'scripts\e2e\windows\count.ps1:*' }).Count -ge 1) "refused: count.ps1 keeping a count in a `$script: variable" "exit $($r.Rc); $($r.Out -join ' | ')"
[IO.File]::WriteAllText("$e2e\count.ps1", $store)

Test-Passed "locals in functions, the accessors in parentheses, other names" @($lib,
    'function Pointer { $p = 1; $f = $p + 1; [void][int]::TryParse("2", [ref]$p); $f }',
    'function Names { 1..2 | ForEach-Object { $f = $_; $f } }',
    '$proj = "C:\run\p\proj"; $scale = 0.5; foreach ($leftover in 1..2) { }',
    'Ok "one"; Bad "two" "why"',
    'Write-Host "TOTAL x: $(Get-HaettyPassed) passed, $(Get-HaettyFailed) failed"',
    'Complete-HaettyRun (Get-HaettyFailed)',
    'exit (Get-HaettyFailed)')
Test-Passed "a script in scripts\e2e\windows without lib.ps1 keeps its own Ok" @('$script:passes = 0', 'function Ok([bool]$c, [string]$m) { if ($c) { $script:passes++ } }', 'Ok $true "x"')
Test-Passed "a tools script that does not dot-source lib.ps1 may use `$p" @('foreach ($p in 1..2) { $p }', '# lib.ps1 named in a comment only') $toolsDir "clean.ps1"

Test-Refused "a script that ends with Total (start-folder.ps1 before): exit 0 after a failed check" @($lib, 'Bad "x" "y"', 'Total "case"') 3 -AsIs
Test-Refused "a script that ends with a stop, FAIL lines of its own (daemon-crash.ps1 before)" @('Write-Host "FAIL x"', 'Stop-Process -Id 1') 2 -AsIs
Test-Refused "a last exit 0" @($lib, 'Bad "x" "y"', 'exit 0') 3 -AsIs
Test-Refused "a last exit without a code" @($lib, 'exit') 2 -AsIs
Test-Refused "a last exit of a variable that is only ever 0" @($lib, '$rc = 0', 'exit $rc') 3 -AsIs
Test-Refused "an exit on the count that is not last" @($lib, 'if ($env:X) { exit (Get-HaettyFailed) }', 'Total "case"') 3 -AsIs
Test-Refused "a last if on the count that exits 0" @($lib, 'if ((Get-HaettyFailed) -gt 0) { exit 0 }') 2 -AsIs
Test-Refused "a last call of a function that does not exit" @($lib, 'function Finish { Total "case" }', 'Finish') 3 -AsIs
Test-Refused "a script outside scripts\e2e\windows that dot-sources lib.ps1 and ends with Total" @('. (Join-Path $PSScriptRoot "..\scripts\e2e\windows\lib.ps1")', 'Total "case"') 2 $toolsDir "other.ps1" -AsIs
Test-Refused "a listed helper that ends on the count (the list is stale)" @('exit (Get-HaettyFailed)') 1 $e2e "own.ps1" -AsIs
Test-Refused "a top-level try without a catch (update.ps1 before)" @($lib, 'try { Form-A } finally { Stop-All }') 2
Test-Refused "a try without a catch in an if, around checks (git.ps1 before)" @($lib, 'if ($env:X) {', '    try { Ok "x" } finally { Stop-All }', '}') 3
Test-Refused "a try with an empty catch" @($lib, 'try { Ok "x" } catch { } finally { Stop-All }') 2
Test-Refused "a second try without a catch after a right one" @($lib, 'try { Ok "x" } catch { Bad "x" "$_" }', 'try { Ok "y" } finally { Stop-All }') 3
Test-Refused "Stop set only after the try" @($lib, 'try { Ok "x" } finally { Stop-All }', '$ErrorActionPreference = "Stop"') 2
Test-Passed "a top-level try with a catch that counts" @($lib, 'try { Ok "x" } catch { Bad "script error" "$_" } finally { Stop-All }')
Test-Passed "a try without a catch where every error stops the script (test-quiet.ps1)" @('$ErrorActionPreference = "Stop"', '. (Join-Path $PSScriptRoot "count.ps1")', 'try { Ok "x" } finally { Stop-All }')
Test-Passed "Stop set again after lib.ps1" @($lib, '$ErrorActionPreference = "Stop"', 'try { Ok "x" } finally { Stop-All }')
Test-Refused "Stop set before lib.ps1, which sets Continue" @('$ErrorActionPreference = "Stop"', $lib, 'try { Ok "x" } finally { Stop-All }') 3
Test-Refused "Stop, then Continue" @($lib, '$ErrorActionPreference = "Stop"', '$ErrorActionPreference = "Continue"', 'try { Ok "x" } finally { Stop-All }') 4
Test-Refused "Stop set in an if only" @($lib, 'if ($env:X) { $ErrorActionPreference = "Stop" }', 'try { Ok "x" } finally { Stop-All }') 3
Test-Passed "a try without a catch inside one that has it, or in a function" @($lib, 'function One { try { Ok "x" } finally { } }', 'try { try { Ok "y" } finally { } } catch { Bad "script error" "$_" }')
Test-Passed "a try in a loop that only lets go of a handle (proxy-tab.ps1)" @($lib, 'foreach ($one in 1..2) { try { Stop-Held $one } finally { $one.Dispose() } }')
Test-Passed "a last exit on the count" @($lib, 'exit (Get-HaettyFailed)') -AsIs
Test-Passed "a last exit of a variable that took the count (tailscale.ps1)" @($lib, '$failed = Get-HaettyFailed', 'exit $failed') -AsIs
Test-Passed "a last exit of a variable the script raises (test-soak-verdict.ps1)" @('$bad = 0', 'if ($env:X) { $bad++ }', 'exit $bad') -AsIs
Test-Passed "a last exit of a variable set to 1 on a failure (bridge-measure.ps1)" @('$rc = 0', 'if ($env:X) { $rc = 1 }', 'exit $rc') -AsIs
Test-Passed "a last if on the count with exit 1 (proxy.ps1)" @($lib, 'if ((Get-HaettyFailed) -gt 0) { exit 1 }') -AsIs
Test-Passed "a last call of a function that ends on the count (remote.ps1)" @($lib, 'function Finish { exit (Get-HaettyFailed) }', 'Finish') -AsIs
Test-Passed "a listed helper without an exit" @('function Hold { 1 }') $e2e "own.ps1" -AsIs

[IO.File]::WriteAllText("$e2e\broken.ps1", "function {`n")
$r = Invoke-Check
Remove-Item -LiteralPath "$e2e\broken.ps1"
Ok ($r.Rc -eq 2 -and ($r.Out -join "`n") -match 'broken\.ps1:\d+: does not parse') "a file that does not parse: exit 2 and its name" "exit $($r.Rc); $($r.Out -join ' | ')"

$out = @(& $check *>&1 | ForEach-Object { "$_" }); $rc = $LASTEXITCODE
Ok ($rc -eq 0) "this checkout, the list's files included: $(@($out)[-1])" ($out -join ' | ')

"TOTAL check-e2e-counters self-test: $script:pass passed, $script:fail failed"
Complete-HaettyRun $script:fail
exit $script:fail
