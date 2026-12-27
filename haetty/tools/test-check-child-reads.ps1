$ErrorActionPreference = "Stop"
. (Join-Path $PSScriptRoot "..\scripts\test-guard.ps1")
$run = Initialize-HaettyGuard -Name HAETTY_TEST_TMP
Set-HaettyClaudeGuard
$check = Join-Path $PSScriptRoot "check-child-reads.ps1"
$tree = Join-Path $run "childreads"; Assert-HaettyPath $tree
$e2e = Join-Path $tree "scripts\e2e\windows"; $toolsDir = Join-Path $tree "tools"
New-Item -ItemType Directory -Force $e2e, $toolsDir | Out-Null
$script:passes = 0; $script:fails = 0
function Ok([bool]$c, [string]$m, [string]$why = "") { if ($c) { $script:passes++; "PASS $m" } else { $script:fails++; "FAIL $m $why" } }
function Invoke-Check([string]$Root = $tree) {
    $out = @(& $check -Root $Root *>&1 | ForEach-Object { "$_" })
    [pscustomobject]@{ Rc = $LASTEXITCODE; Out = $out }
}
function Test-Case([string]$What, [string]$Text, [int]$Line, [string]$Dir = $e2e) {
    $file = Join-Path $Dir "case.ps1"
    [IO.File]::WriteAllText($file, $Text)
    $r = Invoke-Check
    Remove-Item -LiteralPath $file
    $hits = @($r.Out | Where-Object { $_.StartsWith("$($file.Substring($tree.Length + 1)):${Line}: ") })
    if ($Line) { Ok ($r.Rc -eq 1 -and $hits.Count -ge 1) "refused: $What (line $Line named)" "exit $($r.Rc); $($r.Out -join ' | ')" }
    else { Ok ($r.Rc -eq 0) "passed: $What" "exit $($r.Rc); $($r.Out -join ' | ')" }
}
$all = "ReadTo" + "End()"
$r = Invoke-Check
Ok ($r.Rc -eq 2) "a tree without a script is no pass (exit 2)" "exit $($r.Rc); $($r.Out -join ' | ')"
[IO.File]::WriteAllText("$toolsDir\clean.ps1", "'clean'`n")

Test-Case "Run-Haetty's old line" "`$p = 1`n`$out = `$p.StandardOutput.$all; [void]`$p.WaitForExit(10000)`n" 2
Test-Case "the error stream" "[void]`$p.StandardError.$all`n" 1
Test-Case "a value trimmed at once" "`n`n`$o = `$p.StandardOutput.$all.Trim()`n" 3
Test-Case "C# in a here-string" "`$s = @'`n  Process p = Process.Start(i);`n  string o = p.StandardOutput.$all;`n'@`n" 3
Test-Case "a call broken over two lines" "`$o = `$p.StandardOutput.`n    $all`n" 1
Test-Case "another spelling of the case" "`$o = `$p.standardoutput.$($all.ToLowerInvariant())`n" 1
Test-Case "a process started in brackets" "`$o = ([Diagnostics.Process]::Start(`$i).StandardOutput).$all`n" 1
Test-Case "a script in tools" "`$o = `$p.StandardOutput.$all`n" 1 $toolsDir

$held = "Re" + "sult"
Test-Case "a result after a wait whose answer is dropped" "`$o = `$p.StandardOutput.ReadToEndAsync()`n[void]`$o.Wait(10000)`n`$o.$held.Trim()`n" 3
Test-Case "a result after the process's own wait" "if (-not `$p.WaitForExit(1000)) { `$p.Kill() }`n`$t = `$o.$held`n" 2
Test-Case "a result when another task was asked" "if (`$e.IsCompleted) { `$o.$held }`n" 1
Test-Case "a result when a longer name was asked" "if (`$job.o.IsCompleted) { o.$held }`n" 1
Test-Case "a wait without a limit in the condition" "if (`$o.Wait()) { `$o.$held }`n" 1
Test-Case "a property's result" "Bad 'x' `$job.OutTask.$held`n" 1

Test-Case "a result taken from the read at once" "`$o = `$p.StandardOutput.ReadToEndAsync().$held`n" 1
Test-Case "GetAwaiter and its result" "`n`$o.GetAwaiter().Get$held()`n" 2
Test-Case "a wait with no time" "`$o.Wait()`n" 1
Test-Case "WaitAll with no time" "[void][Threading.Tasks.Task]::WaitAll(@(`$o, `$e))`n" 1
Test-Case "a result of an array's task" "[void]`$tasks[0].Wait(1000)`n`$tasks[0].$held`n" 2

Test-Case "a result asked in an elseif" "if (`$x) { 1 } elseif (`$o.IsCompleted) { `$o.$held }`n" 0
Test-Case "an array's task, asked" "if (`$tasks[0].Wait(1000)) { `$tasks[0].$held }`n" 0
Test-Case "WaitAll with a time" "[void][Threading.Tasks.Task]::WaitAll(@(`$o, `$e), 1000)`n" 0
Test-Case "a result asked on its line" "`$t = if (`$o.IsCompleted) { `$o.$held } else { '' }`n" 0
Test-Case "a result asked by its status" "if (`$Run.Out.Status -eq 'RanToCompletion') { `$Run.Out.$held }`n" 0
Test-Case "two results after one condition that leaves" "if (-not (`$o.Wait(5000) -and `$e.Wait(5000))) { return }`n`$o.$held + `$e.$held`n" 0
Test-Case "C#: a result after a condition that leaves" "if (!t.Wait(15000)) return -1;`nint n = t.$held.Length;`n" 0
Test-Case "the asynchronous read" "`$o = `$p.StandardOutput.ReadToEndAsync()`nif (-not `$p.WaitForExit(1000)) { `$p.Kill() }`n" 0
Test-Case "a file read to its end" "(New-Object IO.StreamReader `$f).$all`n" 0

$r = Invoke-Check (Join-Path $PSScriptRoot "..")
Ok ($r.Rc -eq 0) "this checkout is clean" "exit $($r.Rc); $($r.Out -join ' | ')"
"TOTAL check-child-reads self-test: $script:passes passed, $script:fails failed"
Complete-HaettyRun $script:fails
exit $script:fails
