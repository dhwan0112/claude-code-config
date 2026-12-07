# The Windows night run (docs/dev-commands.md, "Windows night run"): start it once before going to bed, from a
# PowerShell window — not from Claude Code — with nothing else heavy running:
#   pwsh -NoProfile -ExecutionPolicy Bypass -File <checkout>\haetty\tools\overnight-soak.ps1
# It needs no WSL: the checkout is a Windows folder and the build is native. The Linux soak is not part of it; the
# Linux machine runs its own (tools/overnight-soak-linux.sh night). It
#   1. checks that no other heavy job runs (the heavy-job slots of tools\heavy.ps1, and any cargo, rustc or zig
#      process) and then holds every slot for the whole night, so nothing else can start next to it;
#   2. builds -Commit (default HEAD: the commit this checkout has when the run starts, resolved to its hash in the
#      result file) in a checkout of its own, -OutDir\wt, with that commit's tools\build.ps1 (the tools:
#      tools\windows-env.ps1; the target folder is CARGO_TARGET_DIR, else -OutDir\target, kept for the next night:
#      several GB), and copies haetty.exe and haetty-headless.exe to -OutDir\bin; the test scripts are this
#      checkout's (the current harness, its fixes included), the program is the commit's;
#   3. waits (up to -IdleWaitMinutes, default 240) for a desktop nobody has touched for 120 s and runs the Windows
#      soak v2 for -Minutes (default 60); any keyboard or mouse input from you stops it at once (no more keys are
#      sent) and it counts as not passed;
#   4. with -GuiE2E, then the Windows GUI end-to-end runs of that commit (scripts/e2e/windows/tabs.ps1 and
#      orchestrator.ps1), each again only after 120 s without input (the soak's own keys count as input) and
#      stopped at once by any input of yours;
#   5. writes the verdicts and the time series into one file: -OutDir\result-<date-time>.txt, also copied to
#      -OutDir\latest.txt (default %PUBLIC%\haetty-overnight);
#   6. keeps the computer from sleeping (and the screen from locking, which would stop the run) only while it
#      runs; normal power settings return when it ends.
# -Engine native: every session on haetty's own engine (the GUI's `--engine`, through scripts/e2e/windows/lib.ps1).
# Default ghostty (libghostty-vt).
# -DryRun: steps 1 and 2, the version lines and a parse of the scripts it would run; then it stops: no window is
# opened, no key is sent, and the verdicts are "NOT-RUN (dry run)". It runs anywhere; a real run refuses to start
# from Claude Code.
# Every haetty of the run is a dev instance in HAETTY_TEST_TMP (default %PUBLIC%\haetty-test;
# scripts\test-guard.ps1, scripts\e2e\windows\lib.ps1).
# The first lines of the result file are the verdicts: "RESULT WINDOWS PASS|FAIL|NOT-RUN …", then GUI-TABS and
# GUI-ORCHESTRATOR. Progress goes to -OutDir\progress.log, the build's output to -OutDir\build.log.
# Exit code: 0 when the Windows soak (and, with -GuiE2E, both GUI runs) passed, or a dry run found no problem; 1
# otherwise; 2 when a real run is started from Claude Code.
param(
    [string]$Commit = "HEAD",
    [int]$Minutes = 60,
    [int]$IdleWaitMinutes = 240,
    [string]$OutDir = (Join-Path $env:PUBLIC "haetty-overnight"),
    # Also the Windows GUI end-to-end runs (tabs.ps1, orchestrator.ps1) after the soak.
    [switch]$GuiE2E,
    # The engine every session runs on.
    [ValidateSet("ghostty", "native")][string]$Engine = "ghostty",
    [switch]$DryRun
)
$ErrorActionPreference = "Continue"
if (-not $DryRun -and ($env:CLAUDECODE -or $env:CLAUDE_CODE_ENTRYPOINT)) {
    Write-Host "overnight-soak.ps1: start it from a PowerShell window, not from Claude Code (it sends keys to the desktop and holds the heavy slots for hours). -DryRun works anywhere."
    exit 2
}
$root = Split-Path $PSScriptRoot
$e2e = Join-Path $root "scripts\e2e\windows"
. (Join-Path $PSScriptRoot "heavy.ps1")
. (Join-Path $root "scripts\test-guard.ps1")
. (Join-Path $e2e "idle.ps1")
New-Item -ItemType Directory -Force $OutDir | Out-Null
$OutDir = (Resolve-Path -LiteralPath $OutDir).ProviderPath
$stamp = Get-Date -Format "yyyyMMdd-HHmm"
$result = Join-Path $OutDir "result-$stamp.txt"; $plog = Join-Path $OutDir "progress.log"; $blog = Join-Path $OutDir "build.log"
$wt = Join-Path $OutDir "wt"; $bin = Join-Path $OutDir "bin"; $wcsv = Join-Path $OutDir "windows.csv"
$exe = Join-Path $bin "haetty.exe"; $headless = Join-Path $bin "haetty-headless.exe"
$targetDir = if ($env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR } else { Join-Path $OutDir "target" }
$git = (Get-Command git.exe -CommandType Application -ErrorAction SilentlyContinue | Select-Object -First 1).Source
function Say([string]$m) { $l = "$(Get-Date -Format 'yyyy-MM-dd HH:mm:ss') $m"; Write-Host $l; Add-Content $plog $l }
function RootGit { & $git -C $root @args 2>&1 | ForEach-Object { "$_" } }
function Version-Of([string]$File) {
    $psi = New-Object System.Diagnostics.ProcessStartInfo $File, "--version"
    $psi.UseShellExecute = $false; $psi.CreateNoWindow = $true; $psi.RedirectStandardOutput = $true; $psi.RedirectStandardError = $true
    $psi.Environment["HAETTY_INSTANCE"] = "dev"
    $p = [System.Diagnostics.Process]::Start($psi)
    $so = $p.StandardOutput.ReadToEndAsync(); $se = $p.StandardError.ReadToEndAsync()
    [void](Wait-HaettyProcess -Seconds 30 $p)
    [void][System.Threading.Tasks.Task]::WaitAll(@($so, $se), 5000)
    if ($so.IsCompleted -and $so.Result.Trim()) { $so.Result.Trim() } else { "(no --version output)" }
}
$dry = "NOT-RUN (dry run)"
$win = "NOT-RUN"; $winOut = @(); $ver = @()
$notAsked = "NOT-RUN (not asked: -GuiE2E)"
$gui = [ordered]@{ tabs = $notAsked; orchestrator = $notAsked }; $guiOut = @()
if ($GuiE2E) { $gui.tabs = "NOT-RUN"; $gui.orchestrator = "NOT-RUN" }
$ran = @("soak.ps1") + $(if ($GuiE2E) { @("tabs.ps1", "orchestrator.ps1") } else { @() })

Add-Type @"
using System; using System.Runtime.InteropServices;
public static class OvernightPower {
  [DllImport("kernel32.dll")] public static extern uint SetThreadExecutionState(uint f);
}
"@
function Idle { Get-HaettyIdleSeconds }
function Locked { [bool](Get-Process -Name LogonUI -ErrorAction SilentlyContinue) }
# Waits up to -IdleWaitMinutes for 120 s without input and an unlocked screen; $null when it came, else why not.
function Wait-Desktop {
    $until = (Get-Date).AddMinutes($IdleWaitMinutes)
    while ((Get-Date) -lt $until -and ((Idle) -lt 120 -or (Locked))) { Start-Sleep 20 }
    if ((Idle) -ge 120 -and -not (Locked)) { return $null }
    "NOT-RUN ($(if (Locked) { 'the screen was locked' } else { 'the desktop was in use' }) for $IdleWaitMinutes min)"
}
function Stop-Run([string]$Why, [string[]]$Lines = @()) {
    $script:win = $Why; $script:winOut = $Lines
    if ($GuiE2E) { $gui.tabs = $Why; $gui.orchestrator = $Why }
    Say "Windows: $Why"; $Lines | ForEach-Object { Say "  $_" }
}

$holds = @(); $checkout = $false; $soaked = $false
$run = {
    Say "night run: commit $Commit, engine $Engine, $Minutes min$(if ($DryRun) { ' (dry run)' }), results in $result"
    # 1. Nothing else heavy; then every slot is ours.
    Remove-Item env:HAETTY_HEAVY_SLOT -ErrorAction SilentlyContinue
    $busy = @(Get-HaettyHeavyStatus) + @(Get-Process -Name cargo, rustc, zig -ErrorAction SilentlyContinue | ForEach-Object { "pid $($_.Id): $($_.ProcessName)" })
    if ($busy.Count) { Stop-Run "NOT-RUN (other heavy work running)" $busy; return }
    for ($i = 1; $i -le (Get-HaettyHeavyCount); $i++) { $script:holds += Start-HaettyHeavyFile "overnight soak ($i/$(Get-HaettyHeavyCount))" }
    $env:HAETTY_HEAVY_SLOT = "overnight"
    # 0x80000000 continuous | 0x1 system required (no sleep) | 0x2 display required (no screen off or lock)
    $prev = [OvernightPower]::SetThreadExecutionState([uint32]"0x80000003")
    Say "slots held; sleep and screen lock prevented while this runs (SetThreadExecutionState: $(if ($prev -ne 0) { 'accepted' } else { 'FAILED' }))"

    # 2. The build of the commit, in its own checkout.
    if (-not $git) { Stop-Run "NOT-RUN (no git.exe on PATH)"; return }
    [void](RootGit worktree remove --force $wt); [void](RootGit worktree prune)
    if (Test-Path -LiteralPath $wt) { Stop-Run "NOT-RUN ($wt is there and is not a checkout of an earlier run: remove it)"; return }
    $script:checkout = $true
    $add = @(RootGit worktree add --detach $wt $Commit)
    if ($LASTEXITCODE -ne 0) { Stop-Run "NOT-RUN (no checkout of $Commit)" $add; return }
    $script:ver += "commit $Commit = $((& $git -C $wt rev-parse --short=12 HEAD) -join '')"
    $build = Join-Path $wt "haetty\tools\build.ps1"
    if (-not (Test-Path -LiteralPath $build)) { Stop-Run "NOT-RUN (build failed: $Commit has no haetty\tools\build.ps1, the native build of stage PW)"; return }
    Say "building $Commit natively: tools\build.ps1 -Profile release (target folder $targetDir; output in $blog)"
    $env:CARGO_TARGET_DIR = $targetDir
    & pwsh -NoProfile -ExecutionPolicy Bypass -File $build -Profile release 2>&1 | ForEach-Object { "$_" } | Set-Content -Path $blog -Encoding utf8
    $brc = $LASTEXITCODE
    $tail = @(Get-Content $blog -Tail 3)
    if ($brc -ne 0) { Stop-Run "NOT-RUN (build failed, exit ${brc}: $blog)" $tail; return }
    New-Item -ItemType Directory -Force $bin | Out-Null
    Remove-Item -LiteralPath $exe, $headless -ErrorAction SilentlyContinue
    foreach ($n in "haetty.exe", "haetty-headless.exe") { Copy-Item -LiteralPath (Join-Path $targetDir "x86_64-pc-windows-gnu\release\$n") (Join-Path $bin $n) -Force }
    if (-not ((Test-Path -LiteralPath $exe) -and (Test-Path -LiteralPath $headless))) { Stop-Run "NOT-RUN (build failed: no haetty.exe or haetty-headless.exe in $bin)" $tail; return }
    $script:ver += "windows: $(Version-Of $exe)"
    $script:ver += "headless: $(Version-Of $headless)"
    $script:ver += "harness: $((RootGit log -1 --format='%h %s') -join ' ')$(if (RootGit status --porcelain) { ' (+ uncommitted changes)' })"
    $ver | ForEach-Object { Say $_ }
    $bad = @()
    foreach ($f in @((Join-Path $root "scripts\test-guard.ps1")) + @("lib.ps1", "count.ps1", "kit.ps1", "idle.ps1", "soak-verdict.ps1" | ForEach-Object { Join-Path $e2e $_ }) + @($ran | ForEach-Object { Join-Path $e2e $_ })) {
        $t = $null; $e = $null
        [void][System.Management.Automation.Language.Parser]::ParseFile($f, [ref]$t, [ref]$e)
        if ($e.Count) { $bad += "$(Split-Path -Leaf $f): line $($e[0].Extent.StartLineNumber): $($e[0].Message)" }
    }
    if ($bad.Count) { Stop-Run "NOT-RUN (a script does not parse)" $bad; return }

    # 3. Windows, on a desktop nobody uses.
    if (-not $env:HAETTY_TEST_TMP) { $env:HAETTY_TEST_TMP = Join-Path $env:PUBLIC "haetty-test" }
    if ($Engine -ne "ghostty") { $env:HAETTY_E2E_ENGINE = $Engine } else { Remove-Item env:HAETTY_E2E_ENGINE -ErrorAction SilentlyContinue }
    if ($DryRun) {
        $script:win = $dry; if ($GuiE2E) { $gui.tabs = $dry; $gui.orchestrator = $dry }
        Say "dry run: it would now wait for an idle desktop (idle $(Idle) s, locked $(Locked)) and run $($ran -join ', ') with -Exe $exe"
        return
    }
    $why = Wait-Desktop
    if ($why) { Stop-Run $why; return }
    Say "Windows soak v2: $Minutes min (desktop idle $(Idle) s)"
    Remove-Item -LiteralPath $wcsv -ErrorAction SilentlyContinue
    $script:soaked = $true
    $script:winOut = & pwsh -NoProfile -ExecutionPolicy Bypass -File (Join-Path $e2e "soak.ps1") -Exe $exe -Out $wcsv -Dur ($Minutes * 60) 2>&1 | ForEach-Object { "$_" }
    $rc = $LASTEXITCODE
    $v = $winOut | Where-Object { $_ -match '^VERDICT ' } | Select-Object -Last 1
    $script:win = if ($v -match 'VERDICT PASS') { "PASS" } elseif ($rc -eq 2) { "FAIL (stopped: input from somebody, or the window lost the foreground)" } elseif ($rc -eq 77) { "NOT-RUN (desktop in use at the start)" } elseif ($v) { "FAIL" } else { "FAIL (no verdict, exit $rc)" }
    Say "Windows: $win"

    # 4. Windows GUI end-to-end runs, the same rules.
    if ($GuiE2E) {
        foreach ($name in "tabs", "orchestrator") {
            $why = Wait-Desktop
            if ($why) { $gui[$name] = $why; Say "GUI $name`: $why"; continue }
            Say "GUI e2e $name.ps1 (desktop idle $(Idle) s)"
            $o = & pwsh -NoProfile -ExecutionPolicy Bypass -File (Join-Path $e2e "$name.ps1") -Exe $exe 2>&1 | ForEach-Object { "$_" }
            $rc = $LASTEXITCODE
            $total = $o | Where-Object { $_ -match '^TOTAL ' } | Select-Object -Last 1
            $gui[$name] = if ($rc -eq 0 -and $total -match ' 0 failed') { "PASS ($total)" } elseif ($rc -eq 77) { "NOT-RUN (desktop in use at the start)" } elseif ($rc -eq 2) { "FAIL (stopped: input from somebody, or the window lost the foreground)" } else { "FAIL (exit $rc; $total)" }
            $script:guiOut += @("", "== $name.ps1 (scripts/e2e/windows)") + $o
            Say "GUI $name`: $($gui[$name])"
        }
    }
}
try { . $run }
finally {
    [void][OvernightPower]::SetThreadExecutionState([uint32]"0x80000000")
    foreach ($h in $holds) { try { $h.Stream.Dispose(); Add-HaettyHeavyLog $h.Dir "$((Get-Date).ToString('s'))`tend`tslot $($h.Slot)`tpid $PID`t`t$($h.Text)" } catch {} }
    Remove-Item env:HAETTY_HEAVY_SLOT -ErrorAction SilentlyContinue
    if ($checkout) { [void](RootGit worktree remove --force $wt); [void](RootGit worktree prune) }
    $series = if ($soaked -and (Test-Path $wcsv)) { @(Get-Content $wcsv) } else { @("(none)") }
    $body = @("RESULT WINDOWS $win", "RESULT GUI-TABS $($gui.tabs)", "RESULT GUI-ORCHESTRATOR $($gui.orchestrator)",
        "commit: $Commit; engine: $Engine; $Minutes min; started $stamp, ended $(Get-Date -Format 'yyyyMMdd-HHmm')") + $ver +
        @("", "== Windows soak v2 (scripts/e2e/windows/soak.ps1)") + $winOut + @("-- windows.csv") + $series +
        $guiOut
    $body | Set-Content $result -Encoding utf8
    Copy-Item $result (Join-Path $OutDir "latest.txt") -Force
    Say "done: WINDOWS $win, GUI-TABS $($gui.tabs), GUI-ORCHESTRATOR $($gui.orchestrator); $result"
}
$passed = if ($DryRun) { $win -eq $dry } else { $win -eq "PASS" -and (-not $GuiE2E -or ($gui.tabs -match '^PASS' -and $gui.orchestrator -match '^PASS')) }
if ($passed) { exit 0 } else { exit 1 }
