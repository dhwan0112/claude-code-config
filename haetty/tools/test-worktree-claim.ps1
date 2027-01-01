if (-not $env:HAETTY_TEST_TMP) { $env:HAETTY_TEST_TMP = Join-Path $env:PUBLIC "haetty-test" }
. (Join-Path $PSScriptRoot "..\scripts\test-guard.ps1")
$run = Initialize-HaettyGuard -Name HAETTY_TEST_TMP
Set-HaettyClaudeGuard
$T = Join-Path $run "claim-$PID"; Assert-HaettyPath $T
foreach ($v in "HAETTY_CLAIM", "HAETTY_CLAIM_STALE_MIN", "HAETTY_HEAVY_SLOT", "HAETTY_HEAVY_SH", "GIT_DIR", "GIT_WORK_TREE") {
    Remove-Item "env:$v" -ErrorAction SilentlyContinue
}
$env:HAETTY_HEAVY_WINDIR = Join-Path $T "heavy"; $env:HAETTY_HEAVY_SLOTS = "2"
$pass = 0; $fail = 0
function Ok([bool]$c, [string]$what) { if ($c) { $script:pass++; "PASS $what" } else { $script:fail++; "FAIL $what" } }

$repo = Join-Path $T "repo"; $lane = Join-Path $T "lane two"; $plain = Join-Path $T "plain\tools"
$rt = Join-Path $repo "haetty\tools"; $lt = Join-Path $lane "haetty\tools"
& git init -q $repo 2>&1 | Out-Null
& git -C $repo -c user.name=t -c user.email=t@example.invalid -c commit.gpgsign=false commit -q --allow-empty -m base 2>&1 | Out-Null
& git -C $repo worktree add -q -b lane $lane 2>&1 | Out-Null
if (-not (Test-Path -LiteralPath (Join-Path $lane ".git") -PathType Leaf)) { "FAIL setup: the throwaway repository with its linked worktree"; exit 1 }
$gitfile = Join-Path $lane ".git"
$adm = "$(Get-Content -LiteralPath $gitfile -TotalCount 1)".Trim() -replace '^.*[/\\]', ''
foreach ($d in $rt, $lt, $plain) {
    New-Item -ItemType Directory -Force $d | Out-Null
    foreach ($f in "heavy.ps1", "worktree-claim.ps1", "worktree-claim.sh") { Copy-Item -LiteralPath (Join-Path $PSScriptRoot $f) -Destination $d }
}
$job = Join-Path $T "job.ps1"
@'
param([string]$Heavy, [string]$Marker)
$ErrorActionPreference = "Stop"
. $Heavy
try { Enter-HaettyHeavy "claim self-test" } catch { [Console]::Out.WriteLine("REFUSED $_"); throw }
try { Set-Content -LiteralPath $Marker -Value "slot=$env:HAETTY_HEAVY_SLOT" } finally { Exit-HaettyHeavy }
'@ | Set-Content -LiteralPath $job -Encoding ascii
$n = 0
function Job([string]$Shell, [string]$Tools, [string]$Name) {
    $script:n++
    $marker = Join-Path $T "ran-$script:n"
    if ($Name) { $env:HAETTY_CLAIM = $Name }
    $out = (& $Shell -NoProfile -ExecutionPolicy Bypass -File $job -Heavy (Join-Path $Tools "heavy.ps1") -Marker $marker 2>&1 | ForEach-Object { "$_" }) -join "`n"
    $rc = $LASTEXITCODE
    Remove-Item env:HAETTY_CLAIM -ErrorAction SilentlyContinue
    @{ rc = $rc; out = $out; ran = (Test-Path -LiteralPath $marker); refused = ($rc -ne 0 -and -not (Test-Path -LiteralPath $marker)) }
}
function Names([string]$Out, [string]$Name) { $Out.Contains("'$Name'") -or $Out.Contains("=$Name") }
function Claim([string]$Shell, [string]$Tools) {
    $out = (& $Shell -NoProfile -ExecutionPolicy Bypass -File (Join-Path $Tools "worktree-claim.ps1") @args 2>&1 | ForEach-Object { "$_" }) -join "`n"
    @{ rc = $LASTEXITCODE; out = $out }
}
$noBash = Join-Path $T "worktree-claim-no-bash.ps1"
$text = [System.IO.File]::ReadAllText((Join-Path $PSScriptRoot "worktree-claim.ps1"))
$aimed = $text.Replace('"C:\Program Files\Git\bin\bash.exe"', "`"$T`"")
[System.IO.File]::WriteAllText($noBash, $aimed)
function Direct([string]$Shell, [string]$Name) {
    if ($Name) { $env:HAETTY_CLAIM = $Name }
    & $Shell -NoProfile -ExecutionPolicy Bypass -File (Join-Path $rt "heavy.ps1") -Label door -- cmd /c exit 7 2>&1 | Out-Null
    $rc = $LASTEXITCODE
    Remove-Item env:HAETTY_CLAIM -ErrorAction SilentlyContinue
    $rc
}

function Broken([string]$Shell) {
    & $Shell -NoProfile -ExecutionPolicy Bypass -File (Join-Path $rt "heavy.ps1") -Label broken -- "haetty-no-such-program-$PID" 2>&1 | Out-Null
    $LASTEXITCODE
}
function Logged([string]$What, [string]$Label) {
    @(Get-Content -LiteralPath (Join-Path $env:HAETTY_HEAVY_WINDIR "heavy.log") | Where-Object { ($_ -split "`t")[1] -eq $What -and ($_ -split "`t")[5] -eq $Label }).Count
}

$claim = Join-Path $repo ".git\haetty-claim"
$outside = $true
for ($d = $plain; $d; $d = Split-Path -Parent $d) { if (Test-Path -LiteralPath (Join-Path $d ".git")) { $outside = $false } }
foreach ($s in @(@("powershell.exe", "51"), @("pwsh.exe", "7"))) {
    $shell, $tag = $s
    if (-not (Get-Command $shell -ErrorAction SilentlyContinue)) { "SKIP $shell (not installed)"; continue }
    $one = "one-$tag"; $two = "two-$tag"; $side = "lane-$tag"

    if ($outside) {
        $r = Job $shell $plain ""
        Ok ($r.rc -eq 0 -and $r.ran) "$shell heavy.ps1 copied outside any repository takes its slot as before (exit $($r.rc))"
    } else { "SKIP $shell heavy.ps1 outside any repository: $T lies inside a git checkout" }
    $r = Job $shell $rt ""
    Ok ($r.rc -eq 0 -and $r.ran) "$shell no claim: a job without a name runs as before (exit $($r.rc))"
    Ok ((Direct $shell "") -eq 7) "$shell no claim: heavy.ps1 -Label .. -- CMD passes the exit code on"
    $started = Logged start broken; $ended = Logged end broken
    $rc = Broken $shell
    $started = (Logged start broken) - $started; $ended = (Logged end broken) - $ended
    Ok ($rc -eq 1) "$shell a run that breaks before its exit code is read is a failure (exit $rc)"
    Ok ($started -eq 1 -and $ended -eq 1) "$shell ... and it gives its slot back itself ($started start and $ended end in the log)"

    & $shell -NoProfile -ExecutionPolicy Bypass -File $noBash claim $one self-test 2>&1 | Out-Null
    $rc = $LASTEXITCODE
    Ok ($aimed -ne $text -and $rc -eq 1 -and -not (Test-Path -LiteralPath $claim)) "$shell worktree-claim.ps1 whose bash cannot be started says so and claims nothing (exit $rc)"
    $c = Claim $shell $rt claim $one self-test
    Ok ($c.rc -eq 0 -and $c.out -match "'$one' holds ") "$shell worktree-claim.ps1 claim $one (exit $($c.rc))"
    $r = Job $shell $rt ""
    Ok ($r.refused -and $r.out -match "REFUSED heavy: refused: this command gave no name .* is claimed since \d{4}-") "$shell claimed: a job without a name is refused and does not run (exit $($r.rc))"
    Ok (-not (Names $r.out $one)) "$shell ... and the refusal does not name the holder"
    Ok ($r.out -match "take-over NEWNAME REASON") "$shell the refusal says how the claim is taken over"
    $r = Job $shell $rt $two
    Ok ($r.refused -and $r.out -match "REFUSED heavy: refused: this command's name '$two' is not the holder's") "$shell claimed: a job under another name is refused and does not run (exit $($r.rc))"
    (Get-Item -LiteralPath $claim).LastWriteTime = (Get-Date).AddHours(-3)
    $r = Job $shell $rt $two
    Ok ($r.refused -and $r.out -match "last seen 18\d min ago \(stale: over 120 min") "$shell age lets nobody in: a claim not seen for three hours still refuses another name, and says it is stale"
    $r = Job $shell $rt $one
    Ok ($r.rc -eq 0 -and $r.ran -and ((Get-Date) - (Get-Item -LiteralPath $claim).LastWriteTime).TotalMinutes -lt 5) "$shell the holder's job runs and the claim counts as seen now (exit $($r.rc))"
    Ok ((Direct $shell $one) -eq 7) "$shell heavy.ps1 -Label .. -- CMD under the holder's name passes the exit code on"
    $rc = Direct $shell ""
    Ok ($rc -ne 0 -and $rc -ne 7) "$shell heavy.ps1 -Label .. -- CMD without a name is refused (exit $rc)"
    $env:HAETTY_HEAVY_SLOT = "9"
    $r = Job $shell $rt ""
    Remove-Item env:HAETTY_HEAVY_SLOT
    Ok ($r.rc -eq 0 -and $r.ran) "$shell a job nested in a slot is not asked again (exit $($r.rc))"

    $r = Job $shell $lt ""
    Ok ($r.rc -eq 0 -and $r.ran) "$shell the linked worktree is not claimed with it: a job without a name runs (exit $($r.rc))"
    $c = Claim $shell $lt claim $side
    $r = Job $shell $lt $one
    Ok ($c.rc -eq 0 -and $r.refused -and $r.out -match "is claimed since " -and -not (Names $r.out $side)) "$shell the linked worktree's own claim refuses the main checkout's holder, without naming its own (exit $($r.rc))"
    [System.IO.File]::SetAttributes($gitfile, 'Normal')
    $absolute = [System.IO.File]::ReadAllText($gitfile)
    [System.IO.File]::WriteAllText($gitfile, "gitdir: ../repo/.git/worktrees/$adm`n")
    $rel = "$(Get-Content -LiteralPath $gitfile -TotalCount 1)" -eq "gitdir: ../repo/.git/worktrees/$adm"
    $r = Job $shell $lt $one
    [System.IO.File]::WriteAllText($gitfile, $absolute)
    Ok ($rel -and $r.refused -and $r.out -match "is claimed since ") "$shell a linked worktree whose .git file names a relative path is found too (exit $($r.rc))"
    Ok ($absolute -match '^gitdir: [A-Za-z]:' -and [System.IO.File]::ReadAllText($gitfile) -eq $absolute) "$shell ... and its absolute gitdir is put back for the next shell"
    $c = Claim $shell $lt release $side
    $r = Job $shell $lt ""
    Ok ($c.rc -eq 0 -and $r.rc -eq 0 -and $r.ran) "$shell the linked worktree released: a job without a name runs again"

    $said = @(Get-Content -LiteralPath "$claim.log" | Where-Object { ($_ -split "`t")[1] -eq "refused" -and ($_ -split "`t")[2] -eq $two })
    Ok ($said.Count -eq 2 -and $said[0] -match "is not the holder's$") "$shell the door's refusals are in the claim's log ($($said.Count) for $two)"
    $c = Claim $shell $rt status
    Ok ($c.rc -eq 0 -and $c.out -match "claimed by '$one' since .*; note: self-test") "$shell worktree-claim.ps1 status"
    $c = Claim $shell $rt take-over $two "the self-test takes it over"
    $logged = @(Get-Content -LiteralPath "$claim.log" | Where-Object { $_ -match "`ttake-over`t$two`tfrom '$one' .*: the self-test takes it over$" })
    Ok ($c.rc -eq 0 -and $logged.Count -eq 1) "$shell worktree-claim.ps1 take-over: the reason, with its spaces, is in the log"
    $r = Job $shell $rt $one
    Ok ($r.refused -and $r.out -match "is claimed since " -and -not (Names $r.out $two)) "$shell the replaced start comes back: refused, and not told the new holder's name (exit $($r.rc))"
    $c = Claim $shell $rt release $two
    $r = Job $shell $rt ""
    Ok ($c.rc -eq 0 -and $r.rc -eq 0 -and $r.ran) "$shell released: a job without a name runs again"

    [System.IO.File]::WriteAllText($claim, "")
    $r = Job $shell $rt ""
    Ok $r.refused "$shell a claim file without a name lets nobody in (exit $($r.rc))"
    Remove-Item -LiteralPath $claim
}
"TOTAL worktree-claim.ps1: $pass passed, $fail failed"
Complete-HaettyRun $fail
exit $fail
