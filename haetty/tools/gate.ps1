<#
  The Windows side of the gate, run natively on Windows without WSL: the same checks as the Windows parts of
  scripts/gate.sh, plus the native tests only Windows can run. Takes one heavy slot (tools\heavy.ps1); the tools:
  tools\windows-env.ps1.

    pwsh -NoProfile -File tools\gate.ps1                 # everything
    pwsh -NoProfile -File tools\gate.ps1 -NoTest         # without the native tests

  Steps: the test folder's sweep (scripts\test-guard.ps1: old runs go, a folder over HAETTY_TEST_TMP_MAX_MB stops the
  gate); fmt; the release build; the native-only build without Zig on PATH; clippy for x86_64-pc-windows-gnu (all
  targets, 0 warnings); clippy for x86_64-unknown-linux-gnu as a type check of the Linux code (tests and examples of
  every crate but haetty-vtdiff, then haetty and haetty-headless as shipped, without test-support; both without the
  Ghostty engine; tools\windows-env.ps1, Enter-HaettyLinuxCheckEnv); the native tests in an isolated environment
  (HAETTY_TEST_TMP, default %PUBLIC%\haetty-test; LOCALAPPDATA and APPDATA in the run directory; no claude outside
  it on PATH); the comment check on added lines;
  tools/check-waits.sh (no wait without a time limit in a .sh or .ps1; Git Bash); tools/check-build-shape.sh (Git
  Bash: Cargo.lock holds no web view, GPU renderer or UI framework, and haetty.exe and haetty-headless.exe import
  only Windows' own DLLs, read with MinGW-w64's objdump; both lists live in that script, the Linux gate's too);
  tools/check-docs.py (the size of CLAUDE.md, HANDOFF and what every session reads, and their pointers); the
  self-tests that show the checks failing on their old mistakes (tools/test-check-waits.sh, test-check-docs.sh,
  test-check-test-portability.sh, test-check-frames.sh, and test-worktree-claim.sh: a claimed worktree refuses
  another name; all in Git Bash, with a test folder of their own under the gate's logs;
  tools/test-candidate-check.sh stays with the Linux gate: one line says so); tools/check-test-portability.py
  (the two ways a Linux test breaks on Windows); tools/check-frames.sh (every Linux reference frame has its Windows
  frame or its name in HANDOFF's PW list). The Python steps use the first of `python`, `python3`, `py -3` that runs
  and says "Python 3" (a Store stub does not; without one each prints that it is skipped). Then the test guard's
  self-test; tools\test-worktree-claim.ps1 (the worktree claim's door in heavy.ps1, RULES #21, under Windows
  PowerShell 5.1 and PowerShell 7); the e2e scripts' counts (tools\check-e2e-counters.ps1: no script under
  scripts\e2e\windows, and none that dot-sources lib.ps1 or count.ps1, sets or reads the counter names p, f, pass and
  fail, replaces count.ps1's Ok, Bad and accessors or calls Ok and Bad with more arguments than they take; its
  self-test tools\test-check-e2e-counters.ps1); the test environments (tools\check-test-env.ps1: no script under
  scripts\ or tools\ moves ProgramFiles, CommonProgramFiles or USERPROFILE without ProgramW6432,
  CommonProgramW6432 or HOME, or the other way round, and every one that runs haetty, every script under
  scripts\e2e\windows above all, calls Set-HaettyClaudeGuard, New-HaettyRun or Enter-HaettyTestEnv, so that haetty
  reads the run folder's Claude Code folder, RULES #150; its self-test tools\test-check-test-env.ps1); stripped sizes;
  the DLLs haetty.exe and haetty-headless.exe import (each must be in System32). The native tests run in
  Enter-HaettyTestEnv, whose Set-HaettyClaudeGuard (scripts\test-guard.ps1) puts the profile, the ProgramFiles
  family, the ssh and git configurations and PATH in the run folder and refuses what a child would still see outside
  it; the test guard's self-test shows a half one refused.
  Ends with "GATE fail=0" when every step passed, else "GATE fail=N (the steps)" after a "GATE STEP FAILED: …" line
  for each of them; exit code: the number of failed steps. The full output of each step:
  $HAETTY_TEST_TMP\gate-win\<step>.log.
#>
param([switch]$NoTest)
$ErrorActionPreference = "Stop"
. (Join-Path $PSScriptRoot "windows-env.ps1")
. (Join-Path $PSScriptRoot "heavy.ps1")
if (-not $env:HAETTY_TEST_TMP) { $env:HAETTY_TEST_TMP = Join-Path $env:PUBLIC "haetty-test" }
$logs = Join-Path $env:HAETTY_TEST_TMP "gate-win"
New-Item -ItemType Directory -Force $logs | Out-Null
$failed = [System.Collections.Generic.List[string]]::new()

function Step([string]$Name) { Write-Host "== $Name" }
function Fail([string]$Name) { $script:failed.Add($Name); Write-Host "GATE STEP FAILED: $Name" }
function Run([string]$Log, [string[]]$Cmd) {
    $f = Join-Path $logs $Log
    & $Cmd[0] @($Cmd | Select-Object -Skip 1) *> $f
    $rc = $LASTEXITCODE
    [pscustomobject]@{ Rc = $rc; Text = (Get-Content -LiteralPath $f -Raw -ErrorAction SilentlyContinue) + ""; File = $f }
}
function Get-GatePython {
    foreach ($c in @(@("python"), @("python3"), @("py", "-3"))) {
        if (-not (Get-Command $c[0] -ErrorAction SilentlyContinue)) { continue }
        try { $v = (& $c[0] @($c | Select-Object -Skip 1) --version 2>&1 | Out-String) } catch { continue }
        if ($LASTEXITCODE -eq 0 -and $v -match '^Python 3\.') { return , $c }
    }
    $null
}
function Tail([string]$Text, [int]$N = 3) { ($Text -split "`r?`n" | Where-Object { $_ } | Select-Object -Last $N) -join "`n" }

Step "test folder (old runs swept; a full folder stops the gate)"
try { Invoke-HaettySweep $env:HAETTY_TEST_TMP } catch {
    Write-Host "$_"
    Write-Host "GATE STEP FAILED: test folder"
    Write-Host "GATE fail=1 (test folder)"
    exit 1
}

Enter-HaettyHeavy "gate.ps1"
try {
    $e = Set-HaettyBuildEnv
    Write-Host "gate: $($e.Rustc), toolchain $($e.Toolchain), target dir $($e.TargetDir), commit $(git -C $script:HaettyRoot rev-parse --short=12 HEAD)"
    Set-Location $script:HaettyRoot
    $T = $script:HaettyTarget

    Step "fmt check"
    $r = Run "fmt.log" @("cargo", "fmt", "--all", "--", "--check")
    if ($r.Rc -ne 0) { Write-Host "FMT DIFF"; Write-Host (($r.Text -split "`r?`n" | Select-Object -First 40) -join "`n"); Fail "fmt" }

    Step "build windows release"
    $r = Run "build.log" @("cargo", "build", "--release", "--target", $T)
    Write-Host (Tail $r.Text)
    if ($r.Rc -ne 0) { Fail "build windows" }

    Step "build native-only (no zig)"
    $tree = & cargo tree -q -p haetty-gui -p haetty-headless --no-default-features -e normal --target $T 2>$null
    $saved = $env:PATH; $env:PATH = Get-HaettyNativeOnlyPath
    try {
        if (Get-Command zig -ErrorAction SilentlyContinue) { Write-Host "zig still on the filtered PATH"; Fail "native-only" }
        elseif ($tree -match 'ghostty') { Write-Host "libghostty in the native-only graph"; Fail "native-only" }
        else {
            $saveTd = $env:CARGO_TARGET_DIR; $env:CARGO_TARGET_DIR = "$saveTd-native"
            try { $r = Run "native-only.log" @("cargo", "build", "--release", "--target", $T, "-p", "haetty-gui", "-p", "haetty-headless", "--no-default-features") }
            finally { $env:CARGO_TARGET_DIR = $saveTd }
            Write-Host (Tail $r.Text)
            if ($r.Rc -ne 0) { Fail "native-only" }
        }
    } finally { $env:PATH = $saved }

    $now = Get-Date
    Get-ChildItem -LiteralPath (Join-Path $script:HaettyRoot "crates") -Recurse -Filter *.rs | ForEach-Object { $_.LastWriteTime = $now }
    $targets = @(@{ Name = "windows"; Triple = $T })
    foreach ($tg in $targets) {
        Step "clippy $($tg.Name)"
        $r = Run "clippy-$($tg.Name).log" @("cargo", "clippy", "--all-targets", "--target", $tg.Triple)
        $w = @($r.Text -split "`r?`n" | Where-Object { $_ -match '^(warning|error)' })
        $w | Group-Object | ForEach-Object { "{0,7} {1}" -f $_.Count, $_.Name }
        if ($w.Count -gt 0 -or $r.Rc -ne 0) { Fail "clippy $($tg.Name)" }
    }

    Step "clippy linux (types only: nothing linked or run; the graph without Ghostty)"
    try {
        $lx = Enter-HaettyLinuxCheckEnv
        try {
            $cmd = @("cargo", "clippy", "--tests", "--examples", "--no-default-features", "--target", "x86_64-unknown-linux-gnu")
            foreach ($p in Get-HaettyLinuxCheckPackages) { $cmd += @("-p", $p) }
            $r = Run "clippy-linux.log" $cmd
            $shipped = Run "clippy-linux-shipped.log" @("cargo", "clippy", "--no-default-features", "--target", "x86_64-unknown-linux-gnu", "-p", "haetty-gui", "-p", "haetty-headless")
        } finally { Exit-HaettyLinuxCheckEnv $lx }
        $w = @(($r.Text + "`n" + $shipped.Text) -split "`r?`n" | Where-Object { $_ -match '^(warning|error)' })
        $w | Group-Object | ForEach-Object { "{0,7} {1}" -f $_.Count, $_.Name }
        if ($w.Count -gt 0 -or $r.Rc -ne 0 -or $shipped.Rc -ne 0) { Fail "clippy linux" }
    } catch { Write-Host "$_"; Fail "clippy linux" }

    if (-not $NoTest) {
        Step "test (native)"
        $r = Run "test-build.log" @("cargo", "test", "--target", $T, "--no-run")
        if ($r.Rc -ne 0) { Write-Host (Tail $r.Text 10); Fail "test" }
        else {
            $saved = Save-HaettyEnv @("HAETTY_RUN", "HAETTY_TEST_TMP")
            try {
                $run = Enter-HaettyTestEnv
                Write-Host "test run directory: $run"
                $r = Run "test.log" @("cargo", "test", "--target", $T, "--no-fail-fast")
                $lines = $r.Text -split "`r?`n"
                $lines | Where-Object { $_ -cmatch '^test result|FAILED|panicked|^error' }
                $bad = ($r.Text -cmatch 'FAILED|panicked|(?m)^error(\[|:)') -or -not ($r.Text -cmatch '(?m)^test result')
                if ($bad -or $r.Rc -ne 0) { Fail "test" }
                Complete-HaettyRun ([int]$bad)
            } finally {
                Restore-HaettyEnv $saved
            }
        }
    }

    Step "comments on added lines (a warning until 2026-12-19)"
    $bash = @("C:\Program Files\Git\bin\bash.exe", (Get-Command bash -ErrorAction SilentlyContinue).Source) | Where-Object { $_ -and (Test-Path $_) } | Select-Object -First 1
    if ($bash) {
        & $bash tools/check-comments.sh
        if ($LASTEXITCODE -ne 0) { Fail "comments" }
    } else { Write-Host "no bash (Git Bash): comment check not run" }

    Step "waits have a time limit (.sh and .ps1)"
    if ($bash) {
        & $bash tools/check-waits.sh
        if ($LASTEXITCODE -ne 0) { Fail "waits" }
    } else { Write-Host "no bash (Git Bash): the wait check cannot run"; Fail "waits" }

    $py = Get-GatePython
    $objdump = Get-HaettyMingwTool objdump
    $targetDir = $env:CARGO_TARGET_DIR -replace '\\', '/'
    $env:HAETTY_SHAPE_ELF = "none"
    $env:HAETTY_SHAPE_OBJDUMP = $objdump
    $env:HAETTY_PYTHON = if ($py) { $py -join ' ' } else { $null }

    Step "the build's shape: no UI framework, Windows' own DLLs only (tools/check-build-shape.sh, RULES #5, #7)"
    if (-not $bash) { Write-Host "no bash (Git Bash): the build shape check cannot run"; Fail "build shape" }
    elseif (-not $objdump) { Write-Host "no MinGW-w64 objdump: the executables' DLL lists cannot be read"; Fail "build shape" }
    else {
        & $bash tools/check-build-shape.sh $targetDir
        if ($LASTEXITCODE -ne 0) { Fail "build shape" }
    }

    Step "the text sessions read: sizes and pointers (tools/check-docs.py)"
    if ($py) {
        & $py[0] @($py | Select-Object -Skip 1) -I tools/check-docs.py
        if ($LASTEXITCODE -ne 0) { Fail "docs" }
    } else { Write-Host "no Python 3 that runs (python, python3, py -3): the docs check is skipped (kramers' gate runs it)" }

    Step "the wait, docs, test portability and frame checks catch their old mistakes; a claimed worktree refuses another name"
    Write-Host "tools/test-candidate-check.sh: not run here (the candidate check is Linux's: tools/heavy.sh holds its slots with flock, which Git Bash lacks); kramers' gate runs it"
    $savedTmp = $env:HAETTY_TEST_TMP
    $env:HAETTY_TEST_TMP = Join-Path $logs "selftest"
    try {
        foreach ($check in "check-waits", "check-docs", "check-test-portability", "check-frames", "worktree-claim") {
            if (-not $bash) { Write-Host "no bash (Git Bash): tools/test-$check.sh cannot run"; Fail "test-$check"; continue }
            if (-not $py -and $check -in "check-docs", "check-test-portability") {
                Write-Host "no Python 3 that runs: tools/test-$check.sh is skipped (kramers' gate runs it)"
                continue
            }
            $line = @($bash, "tools/test-$check.sh")
            if ($check -eq "check-docs") { $line += $targetDir }
            $r = Run "selftest-$check.log" $line
            $said = @($r.Text -split "`r?`n" | Where-Object { $_ -cmatch '^(FAIL|TOTAL)' })
            if ($said.Count) { $said | ForEach-Object { Write-Host $_ } } else { Write-Host (Tail $r.Text) }
            if ($r.Rc -ne 0) { Fail "test-$check" }
        }
    } finally { $env:HAETTY_TEST_TMP = $savedTmp }

    Step "tests that would break on Windows (tools/check-test-portability.py, RULES #140, #141)"
    if ($py) {
        & $py[0] @($py | Select-Object -Skip 1) -I tools/check-test-portability.py
        if ($LASTEXITCODE -ne 0) { Fail "test portability" }
    } else { Write-Host "no Python 3 that runs (python, python3, py -3): the test portability check is skipped (kramers' gate runs it)" }

    Step "reference scenes have their frames on both sides (tools/check-frames.sh, RULES #142)"
    if ($bash) {
        & $bash tools/check-frames.sh
        if ($LASTEXITCODE -ne 0) { Fail "frames" }
    } else { Write-Host "no bash (Git Bash): the frame check cannot run"; Fail "frames" }

    Step "test-guard self-test (Windows PowerShell 5.1 and PowerShell 7)"
    $r = Run "guard-selftest.log" @("pwsh", "-NoProfile", "-ExecutionPolicy", "Bypass", "-File", (Join-Path $script:HaettyRoot "scripts\test-guard-selftest.ps1"))
    Write-Host (Tail $r.Text 1)
    if ($r.Rc -ne 0) { $r.Text -split "`r?`n" | Where-Object { $_ -cmatch '^FAIL' }; Fail "guard self-test" }

    Step "worktree claim: the door in heavy.ps1 (Windows PowerShell 5.1 and PowerShell 7; RULES #21)"
    $r = Run "claim-selftest.log" @("pwsh", "-NoProfile", "-ExecutionPolicy", "Bypass", "-File", (Join-Path $script:HaettyRoot "tools\test-worktree-claim.ps1"))
    Write-Host (Tail $r.Text 1)
    if ($r.Rc -ne 0) { $r.Text -split "`r?`n" | Where-Object { $_ -cmatch '^FAIL' }; Fail "claim self-test" }

    Step "PowerShell test scripts guard against the installed claude"
    $exempt = "scripts\test-guard.ps1", "scripts\test-guard-selftest.ps1", "tools\install-stable.ps1"
    $unguarded = @(Get-ChildItem -LiteralPath (Join-Path $script:HaettyRoot "scripts"), (Join-Path $script:HaettyRoot "tools") -Recurse -Filter *.ps1 |
        Where-Object { $exempt -notcontains $_.FullName.Substring($script:HaettyRoot.Length + 1) } |
        Where-Object { (Select-String -LiteralPath $_.FullName -SimpleMatch "Initialize-HaettyGuard -Name" -Quiet) -and
            -not (Select-String -LiteralPath $_.FullName -SimpleMatch "Set-HaettyClaudeGuard" -Quiet) })
    foreach ($u in $unguarded) { Write-Host "  $($u.FullName.Substring($script:HaettyRoot.Length + 1)): Initialize-HaettyGuard without Set-HaettyClaudeGuard" }
    if ($unguarded.Count) { Fail "claude guard" }

    Step "the e2e scripts' pass and fail counts: no script sets or reads them but through count.ps1 (tools\check-e2e-counters.ps1)"
    $r = Run "e2e-counters.log" @("pwsh", "-NoProfile", "-ExecutionPolicy", "Bypass", "-File", (Join-Path $script:HaettyRoot "tools\check-e2e-counters.ps1"))
    $r.Text -split "`r?`n" | Where-Object { $_ -match '^\S+\.ps1:\d+: ' } | Select-Object -First 30 | ForEach-Object { Write-Host "  $_" }
    Write-Host (Tail $r.Text 1)
    if ($r.Rc -ne 0) { Fail "e2e counters" }
    $savedTmp = $env:HAETTY_TEST_TMP
    $env:HAETTY_TEST_TMP = Join-Path $logs "selftest"
    try { $r = Run "selftest-check-e2e-counters.log" @("pwsh", "-NoProfile", "-ExecutionPolicy", "Bypass", "-File", (Join-Path $script:HaettyRoot "tools\test-check-e2e-counters.ps1")) }
    finally { $env:HAETTY_TEST_TMP = $savedTmp }
    $r.Text -split "`r?`n" | Where-Object { $_ -cmatch '^FAIL' } | ForEach-Object { Write-Host $_ }
    Write-Host (Tail $r.Text 1)
    if ($r.Rc -ne 0) { Fail "test-check-e2e-counters" }

    Step "test environments move both of a pair Windows refills from each other, and haetty reads a Claude Code folder of its run (tools\check-test-env.ps1, RULES #150)"
    $r = Run "test-env.log" @("pwsh", "-NoProfile", "-ExecutionPolicy", "Bypass", "-File", (Join-Path $script:HaettyRoot "tools\check-test-env.ps1"))
    $r.Text -split "`r?`n" | Where-Object { $_ -match '^\S+\.ps1(:\d+)?: ' } | Select-Object -First 30 | ForEach-Object { Write-Host "  $_" }
    Write-Host (Tail $r.Text 1)
    if ($r.Rc -ne 0) { Fail "test env" }
    $savedTmp = $env:HAETTY_TEST_TMP
    $env:HAETTY_TEST_TMP = Join-Path $logs "selftest"
    try { $r = Run "selftest-check-test-env.log" @("pwsh", "-NoProfile", "-ExecutionPolicy", "Bypass", "-File", (Join-Path $script:HaettyRoot "tools\test-check-test-env.ps1")) }
    finally { $env:HAETTY_TEST_TMP = $savedTmp }
    $r.Text -split "`r?`n" | Where-Object { $_ -cmatch '^FAIL' } | ForEach-Object { Write-Host $_ }
    Write-Host (Tail $r.Text 1)
    if ($r.Rc -ne 0) { Fail "test-check-test-env" }

    Step "PowerShell scripts measure idle time against GetTickCount"
    $tick = @(Get-ChildItem -LiteralPath (Join-Path $script:HaettyRoot "scripts"), (Join-Path $script:HaettyRoot "tools") -Recurse -Filter *.ps1 |
        Select-String -Pattern '\[Environment\]::TickCount\b' | Where-Object { $_.Path -ne $PSCommandPath -and $_.Line.TrimStart() -notmatch '^#' })
    foreach ($m in $tick) { Write-Host "  $($m.Path.Substring($script:HaettyRoot.Length + 1)):$($m.LineNumber): [Environment]::TickCount (no sleep time: use scripts\e2e\windows\idle.ps1)" }
    if ($tick.Count) { Fail "idle time" }

    Step "sizes (stripped copies)"
    $strip = Get-HaettyMingwTool strip
    $sizes = Join-Path $logs "sizes"; New-Item -ItemType Directory -Force $sizes | Out-Null
    $exes = foreach ($n in "haetty-headless.exe", "haetty.exe") { Join-Path $env:CARGO_TARGET_DIR "$T\release\$n" }
    foreach ($b in $exes) {
        if (-not (Test-Path -LiteralPath $b)) { continue }
        if ($strip) {
            $out = Join-Path $sizes (Split-Path $b -Leaf)
            & $strip -o $out $b
            "{0,-70} {1,10} bytes  ({2:N1} MiB)" -f $b, (Get-Item $out).Length, ((Get-Item $out).Length / 1MB)
        } else { "{0,-70} {1,10} bytes  (not stripped: no MinGW-w64 strip)" -f $b, (Get-Item $b).Length }
    }

    Step "linkage"
    if (-not $objdump) { Write-Host "no MinGW-w64 objdump: DLL list not checked"; Fail "linkage" }
    else {
        foreach ($b in $exes) {
            if (-not (Test-Path -LiteralPath $b)) { continue }
            $dlls = @(& $objdump -p $b | Where-Object { $_ -match 'DLL Name: (.+)$' } | ForEach-Object { $Matches[1].Trim() } | Sort-Object -Unique)
            $foreign = @($dlls | Where-Object { -not (Test-Path -LiteralPath (Join-Path $env:SystemRoot "System32\$_")) -and $_ -notlike 'api-ms-win-*' })
            Write-Host "$(Split-Path $b -Leaf) DLLs: $($dlls -join ' ')"
            if ($foreign.Count) { Write-Host "  not system DLLs: $($foreign -join ' ')"; Fail "linkage" }
        }
    }
    $names = if ($failed.Count) { " ($($failed -join ', '))" } else { "" }
    Write-Host "GATE fail=$($failed.Count)$names"
} finally { Exit-HaettyHeavy }
exit $failed.Count
