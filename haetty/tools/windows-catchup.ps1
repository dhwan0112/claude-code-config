param(
    [int]$SoakMinutes = 10,
    [int]$IdleWaitMinutes = 60,
    [string]$OutDir,
    [string[]]$Only = @(),
    [int]$Restarts = 1,
    [switch]$NoBuild,
    [switch]$TaskFocusProbe,
    [switch]$DryRun
)
$ErrorActionPreference = "Continue"
$root = Split-Path $PSScriptRoot
$e2e = Join-Path $root "scripts\e2e\windows"
$targetDir = if ($env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR } else { Join-Path $root "target-win" }
$built = Join-Path $targetDir "x86_64-pc-windows-gnu\release"
. (Join-Path $root "scripts\test-guard.ps1")
try { $OutDir = Get-HaettyOutDir $OutDir "haetty-catchup" } catch { Write-Host "windows-catchup.ps1: $_"; exit 1 }
$bin = Join-Path $OutDir "bin"; $logs = Join-Path $OutDir "logs"
$stamp = Get-Date -Format "yyyyMMdd-HHmm"
$result = Join-Path $OutDir "result-$stamp.txt"
$exe = Join-Path $bin "haetty.exe"; $headless = Join-Path $bin "haetty-headless.exe"
$updTest = Join-Path $bin "update-test"
$updFiles = "haetty-0.90.0.exe", "haetty-0.90.1.exe", "fake_release_server.exe"

$items = @(
    @{ name = "focus-probe"; script = "focus-probe.ps1"; args = @("-Exe", $exe) },
    @{ name = "tabs"; script = "tabs.ps1"; args = @("-Exe", $exe) },
    @{ name = "orchestrator"; script = "orchestrator.ps1"; args = @("-Exe", $exe) },
    @{ name = "settings"; script = "settings.ps1"; args = @("-Exe", $exe) },
    @{ name = "diff"; script = "diff.ps1"; args = @("-Exe", $exe) },
    @{ name = "diff-dock"; script = "diff-dock.ps1"; args = @("-Exe", $exe) },
    @{ name = "sidebar"; script = "sidebar.ps1"; args = @("-Exe", $exe) },
    @{ name = "coordinator"; script = "coordinator.ps1"; args = @("-Exe", $exe) },
    @{ name = "select"; script = "select.ps1"; args = @("-Exe", $exe) },
    @{ name = "inline-diff"; script = "inline-diff.ps1"; args = @("-Exe", $exe) },
    @{ name = "messages"; script = "messages.ps1"; args = @("-Exe", $exe) },
    @{ name = "remote-messages"; script = "remote-messages.ps1"; args = @("-Exe", $exe) },
    @{ name = "title-save"; script = "title-save.ps1"; args = @("-Exe", $exe) },
    @{ name = "restore-cmd"; script = "restore-cmd.ps1"; args = @("-Exe", $exe) },
    @{ name = "newtab-program"; script = "newtab-program.ps1"; args = @("-Exe", $exe) },
    @{ name = "profiles"; script = "profiles.ps1"; args = @("-Exe", $exe) },
    @{ name = "real-claude"; script = "real-claude-check.ps1"; args = @("-Exe", $exe) },
    @{ name = "lessons"; script = "lessons.ps1"; args = @("-Exe", $exe) },
    @{ name = "sessions"; script = "sessions.ps1"; args = @("-Exe", $exe) },
    @{ name = "connections"; script = "connections.ps1"; args = @("-Exe", $exe) },
    @{ name = "processes"; script = "processes.ps1"; args = @("-Exe", $exe) },
    @{ name = "fleet"; script = "fleet.ps1"; args = @("-Exe", $exe) },
    @{ name = "dispatch"; script = "dispatch.ps1"; args = @("-Exe", $exe) },
    @{ name = "links"; script = "links.ps1"; args = @("-Exe", $exe) },
    @{ name = "themes"; script = "themes.ps1"; args = @("-Exe", $exe) },
    @{ name = "remap"; script = "remap.ps1"; args = @("-Exe", $exe) },
    @{ name = "ssh"; script = "ssh.ps1"; args = @("-Exe", $exe, "-Window") },
    @{ name = "tailscale"; script = "tailscale.ps1"; args = @("-Exe", $exe, "-Window") },
    @{ name = "remote"; script = "remote.ps1"; args = @("-Exe", $exe, "-Window") },
    @{ name = "kill-shells"; script = "daemon-kill-shells.ps1"; args = @("-Exe", $exe) },
    @{ name = "tab-ctrl-c"; script = "tab-ctrl-c.ps1"; args = @("-Exe", $exe) },
    @{ name = "update"; script = "update.ps1"; args = @("-From", $updTest) },
    @{ name = "soak-ghostty"; script = "soak.ps1"; args = @("-Exe", $exe, "-Out", (Join-Path $logs "soak-ghostty.csv"), "-Dur", "$($SoakMinutes * 60)"); engine = "ghostty" },
    @{ name = "soak-native"; script = "soak.ps1"; args = @("-Exe", $exe, "-Out", (Join-Path $logs "soak-native.csv"), "-Dur", "$($SoakMinutes * 60)"); engine = "native" }
)
$want = @($Only | ForEach-Object { $_ -split "," } | ForEach-Object { $_.Trim() } | Where-Object { $_ })
if ($want.Count) {
    $unknown = @($want | Where-Object { $_ -notin $items.name })
    if ($unknown.Count) { Write-Host "windows-catchup.ps1: unknown item(s) for -Only: $($unknown -join ', ') (known: $($items.name -join ', '))"; exit 1 }
    $items = @($items | Where-Object { $want -contains $_.name })
}

function Parse-All([string[]]$Files) {
    $bad = @()
    foreach ($f in $Files) {
        $t = $null; $e = $null
        [void][System.Management.Automation.Language.Parser]::ParseFile($f, [ref]$t, [ref]$e)
        if ($e.Count) { $bad += "$(Split-Path -Leaf $f): line $($e[0].Extent.StartLineNumber): $($e[0].Message)" }
    }
    $bad
}
function Harness-Line {
    $git = (Get-Command git.exe -CommandType Application -ErrorAction SilentlyContinue | Select-Object -First 1).Source
    if (-not $git) { return "harness: $root (no git.exe)" }
    $h = (& $git -C $root log -1 --format="%h %s" 2>$null) -join ' '
    $dirty = (& $git -C $root status --porcelain 2>$null) -join ''
    "harness: $h$(if ($dirty) { ' (+ uncommitted changes)' })"
}
function Stop-Reason([string[]]$Lines) {
    $front = { param($l) if ($l -match 'foreground hwnd \d+ = (\S+) \(pid') { $Matches[1] } else { 'unknown' } }
    $typed = $Lines | Where-Object { $_ -match '^DIAG input: ' } | Select-Object -Last 1
    if ($Lines -match '^STOP') {
        $kind = if ("$typed" -match 'the pointer moved') { 'the pointer moved' } elseif ("$typed" -match 'the pointer did not move') { 'a key, a button or the wheel' } else { 'kind not recorded' }
        $diag = $Lines | Where-Object { $_ -match '^DIAG stopped by input: ' } | Select-Object -Last 1
        return "by input: $kind; in front: $(& $front "$diag")"
    }
    $diag = $Lines | Where-Object { $_ -match '^DIAG focus lost: ' } | Select-Object -Last 1
    "the window lost the foreground to $(& $front "$diag")"
}
function Version-Of([string]$File) {
    $psi = New-Object System.Diagnostics.ProcessStartInfo $File, "--version"
    $psi.UseShellExecute = $false; $psi.CreateNoWindow = $true; $psi.RedirectStandardOutput = $true; $psi.RedirectStandardError = $true
    $psi.Environment["HAETTY_INSTANCE"] = "dev"
    $p = [System.Diagnostics.Process]::Start($psi)
    $o = $p.StandardOutput.ReadToEndAsync(); [void]$p.StandardError.ReadToEndAsync()
    if (-not $p.WaitForExit(30000)) { try { $p.Kill() } catch {}; [void]$p.WaitForExit(5000); return "(no --version output within 30 s)" }
    try { [void]$o.Wait(10000) } catch {}
    if ($o.Status -eq 'RanToCompletion') { $o.Result.Trim() } else { "(its --version output stayed open)" }
}
$needed = @((Join-Path $root "scripts\test-guard.ps1"), (Join-Path $e2e "own.ps1"), (Join-Path $e2e "lib.ps1"), (Join-Path $e2e "count.ps1"), (Join-Path $e2e "kit.ps1"), (Join-Path $e2e "idle.ps1"), (Join-Path $e2e "leftovers.ps1"), (Join-Path $e2e "real-claude.ps1"), (Join-Path $e2e "soak-verdict.ps1"), (Join-Path $e2e "sshd.ps1"),
    (Join-Path $PSScriptRoot "heavy.ps1"), (Join-Path $PSScriptRoot "build.ps1"), (Join-Path $PSScriptRoot "windows-env.ps1"))

$noBase = ""
try { $env:HAETTY_TEST_TMP = Get-HaettyTestBase } catch { $noBase = "$_" }

if ($DryRun) {
    "DRY RUN: nothing is built, started or sent."
    "checkout: $root"
    "results would go to $result ; logs to $logs"
    $problems = @()
    "test folder: $(if ($noBase) { $problems += $noBase; 'REFUSED' } else { $env:HAETTY_TEST_TMP })"
    foreach ($i in $items) { if (-not (Test-Path (Join-Path $e2e $i.script))) { $problems += "missing script: $($i.script)" } }
    foreach ($f in $needed) { if (-not (Test-Path $f)) { $problems += "missing file: $f" } }
    $pe = @(Parse-All @((Get-ChildItem -Recurse -File -Filter *.ps1 (Join-Path $root "scripts")).FullName + (Get-ChildItem -File -Filter *.ps1 $PSScriptRoot).FullName))
    "parse (PowerShell $($PSVersionTable.PSVersion)): $(if ($pe.Count) { $pe -join '; ' } else { 'every .ps1 under scripts\ and tools\ parses' })"
    $problems += $pe
    $ps5 = Join-Path $env:SystemRoot "System32\WindowsPowerShell\v1.0\powershell.exe"
    foreach ($t in @(@("pwsh", (Get-Command pwsh -ErrorAction SilentlyContinue)), @("powershell.exe 5.1 (the fake claude)", (Test-Path $ps5)), @("git.exe", (Get-Command git.exe -ErrorAction SilentlyContinue)))) {
        "tool {0}: {1}" -f $t[0], $(if ($t[1]) { "found" } else { $problems += "missing tool: $($t[0])"; "MISSING" })
    }
    if (-not $NoBuild) {
        $chk = & pwsh -NoProfile -Command ". '$(Join-Path $PSScriptRoot "windows-env.ps1")'; try { `$e = Set-HaettyBuildEnv; 'OK ' + `$e.Rustc + ', zig ' + `$e.Zig } catch { 'ERR ' + `$_.Exception.Message }" 2>&1 | Select-Object -Last 1
        "build tools (tools\windows-env.ps1): $chk"
        if ("$chk" -notmatch '^OK ') { $problems += "build tools: $chk" }
        "build: pwsh -NoProfile -File tools\build.ps1 -Profile release   (target dir $targetDir; then haetty.exe and haetty-headless.exe copied to $bin)"
        if ($items.name -contains "update") { "build: pwsh -NoProfile -File tools\build.ps1 -UpdateTest   (target dir $targetDir-ut; then $($updFiles -join ', ') copied to $updTest)" }
    } else {
        foreach ($f in $exe, $headless) { if (-not (Test-Path $f)) { $problems += "missing binary for -NoBuild: $f" } }
        "binaries for -NoBuild: $(if (Test-Path $exe) { Version-Of $exe } else { 'no haetty.exe' }) | $(if (Test-Path $headless) { Version-Of $headless } else { 'no haetty-headless.exe' })"
    }
    "the run, in this order (each after 120 s without input, waiting up to $IdleWaitMinutes min):"
    foreach ($i in $items) {
        if ($i.notrun) { "  {0,-13} {1}" -f $i.name, $i.notrun; continue }
        "  {0,-13} pwsh -File scripts\e2e\windows\{1} {2}{3}" -f $i.name, $i.script, ($i.args -join ' '), $(if ($i.engine) { "   [HAETTY_E2E_ENGINE=$($i.engine)]" } else { "" })
    }
    "  leftovers     pwsh -File scripts\e2e\windows\leftovers.ps1 -Mode before (at the start) and -Mode after (at the end): no process of the run left, the stable haetty's processes unchanged, no run folder left"
    if ($TaskFocusProbe) { "  focus-probe (task): the same script from a scheduled task 'haetty-catchup-focus' (run level Limited), removed afterwards" }
    "in Claude Code now: $([bool]($env:CLAUDECODE -or $env:CLAUDE_CODE_ENTRYPOINT)) (a real run refuses to start there)"
    if ($problems.Count) { "DRY RUN: $($problems.Count) problem(s):"; $problems | ForEach-Object { "  $_" }; exit 1 }
    "DRY RUN: no problem found."
    exit 0
}

if ($env:CLAUDECODE -or $env:CLAUDE_CODE_ENTRYPOINT) { Write-Host "windows-catchup.ps1: start it from a PowerShell window, not from Claude Code (it sends keys to the desktop and runs for a long time). -DryRun works anywhere."; exit 2 }
if ($noBase) { Write-Host "windows-catchup.ps1: $noBase"; exit 1 }
New-Item -ItemType Directory -Force $OutDir, $logs, $bin | Out-Null
$plog = Join-Path $OutDir "progress.log"
function Say([string]$m) { $l = "$(Get-Date -Format 'yyyy-MM-dd HH:mm:ss') $m"; Write-Host $l; Add-Content $plog $l }
Add-Type @"
using System; using System.Runtime.InteropServices;
public static class CatchupPower {
  [DllImport("kernel32.dll")] public static extern uint SetThreadExecutionState(uint f);
}
"@
. (Join-Path $e2e "idle.ps1")
function Idle { Get-HaettyIdleSeconds }
function Locked { [bool](Get-Process -Name LogonUI -ErrorAction SilentlyContinue) }
function Wait-Desktop {
    $until = (Get-Date).AddMinutes($IdleWaitMinutes)
    while ((Get-Date) -lt $until -and ((Idle) -lt 125 -or (Locked))) { Start-Sleep 10 }
    if ((Idle) -ge 125 -and -not (Locked)) { return $null }
    "NOT-RUN (foreground: $(if (Locked) { 'the screen was locked' } else { 'the desktop was in use' }) for $IdleWaitMinutes min)"
}
$rows = [ordered]@{}; foreach ($i in $items) { $rows[$i.name] = "NOT-RUN" }
if ($TaskFocusProbe) { $rows["focus-probe (task)"] = "NOT-RUN" }
$head = @()
try {
    [void][CatchupPower]::SetThreadExecutionState([uint32]"0x80000003")
    Say "windows catch-up: results in $result"
    if (-not $NoBuild) {
        Say "building natively: tools\build.ps1 -Profile release (target dir $targetDir)"
        $env:CARGO_TARGET_DIR = $targetDir
        $blog = Join-Path $logs "build.log"
        & pwsh -NoProfile -File (Join-Path $PSScriptRoot "build.ps1") -Profile release 2>&1 | ForEach-Object { "$_" } | Set-Content -Path $blog -Encoding utf8
        $brc = $LASTEXITCODE
        Get-Content $blog -Tail 3 | ForEach-Object { Say "  $_" }
        if ($brc -ne 0) { Say "the build failed (exit $brc): $blog"; foreach ($k in @($rows.Keys)) { $rows[$k] = "NOT-RUN (build failed: $blog)" }; return }
        foreach ($n in "haetty.exe", "haetty-headless.exe") { Copy-Item -LiteralPath (Join-Path $built $n) (Join-Path $bin $n) -Force }
        if ($items.name -contains "update") {
            Say "building for update.ps1: tools\build.ps1 -UpdateTest (target dir $targetDir-ut)"
            $ulog = Join-Path $logs "build-update-test.log"
            & pwsh -NoProfile -File (Join-Path $PSScriptRoot "build.ps1") -UpdateTest 2>&1 | ForEach-Object { "$_" } | Set-Content -Path $ulog -Encoding utf8
            $from = Join-Path "$targetDir-ut" "update-test"
            if ($LASTEXITCODE -eq 0) {
                New-Item -ItemType Directory -Force $updTest | Out-Null
                foreach ($n in $updFiles) { Copy-Item -LiteralPath (Join-Path $from $n) (Join-Path $updTest $n) -Force }
            } else { Say "the update-test build failed: $ulog" }
        }
    }
    $noUpd = @($updFiles | Where-Object { -not (Test-Path (Join-Path $updTest $_)) })
    if ($noUpd.Count) { foreach ($i in $items) { if ($i.name -eq "update") { $i.notrun = "NOT-RUN (no $($noUpd -join ', ') in ${updTest}: the update-test build failed, or -NoBuild without an earlier run)" } } }
    foreach ($f in $exe, $headless) {
        if (-not (Test-Path $f)) { Say "missing ${f}: the build failed (or -NoBuild without an earlier run)"; foreach ($k in @($rows.Keys)) { $rows[$k] = "NOT-RUN (no $(Split-Path -Leaf $f))" }; return }
    }
    $head += "haetty.exe: $(Version-Of $exe) ($exe)"
    $head += "haetty-headless.exe: $(Version-Of $headless)"
    $head += Harness-Line
    $head += "this run: pwsh $($PSVersionTable.PSVersion), integrity of the run's processes: see the DIAG lines"
    $head | ForEach-Object { Say $_ }
    $pe = @(Parse-All @((Get-ChildItem -File -Filter *.ps1 $e2e).FullName + (Join-Path $root "scripts\test-guard.ps1")))
    if ($pe.Count) { Say "parse errors: $($pe -join '; ')"; foreach ($k in @($rows.Keys)) { $rows[$k] = "NOT-RUN (a script does not parse)" }; return }
    New-Item -ItemType Directory -Force "$OutDir\profile\local", "$OutDir\profile\roaming" | Out-Null
    $env:LOCALAPPDATA = "$OutDir\profile\local"; $env:APPDATA = "$OutDir\profile\roaming"
    Get-ChildItem env: | Where-Object { $_.Name -match '^CLAUDE_CODE_|^CLAUDECODE$|^CLAUDE_.*SESSION|^HAETTY_SESSION_ID$|^HAETTY_RUN$|^HAETTY_HEAVY_SLOT$' } | ForEach-Object { Remove-Item "env:$($_.Name)" }
    $leftState = Join-Path $OutDir "leftovers-$stamp"
    & pwsh -NoProfile -ExecutionPolicy Bypass -File (Join-Path $e2e "leftovers.ps1") -Mode before -State $leftState -Built "$bin;$targetDir" | Out-Null
    foreach ($i in $items) {
        if ($i.notrun) { $rows[$i.name] = $i.notrun; Say "$($i.name): $($i.notrun)"; continue }
        $why = Wait-Desktop
        if ($why) { $rows[$i.name] = $why; Say "$($i.name): $why"; continue }
        if ($i.engine) { $env:HAETTY_E2E_ENGINE = $i.engine } else { Remove-Item env:HAETTY_E2E_ENGINE -ErrorAction SilentlyContinue }
        $log = Join-Path $logs "$($i.name).log"
        $al = @("-NoProfile", "-ExecutionPolicy", "Bypass", "-File", (Join-Path $e2e $i.script)) + $i.args
        $stops = @(); $again = $null
        for ($try = 0; ; $try++) {
            Say "$($i.name): started (desktop idle $(Idle) s)"
            & pwsh @al 2>&1 | ForEach-Object { "$_" } | Set-Content -Path $log -Encoding utf8
            $rc = $LASTEXITCODE
            $out = @(Get-Content $log)
            $stopped = $rc -eq 2 -and [bool]($out -match '^(STOP|FAIL focus)')
            if ($stopped) { $stops += Stop-Reason $out }
            if (-not $stopped -or $try -ge $Restarts) { break }
            Copy-Item -LiteralPath $log -Destination (Join-Path $logs "$($i.name).stopped-$($try + 1).log") -Force
            Say "$($i.name): stopped $($stops[-1]); it starts once more when the desktop has been idle again"
            $again = Wait-Desktop
            if ($again) { break }
        }
        $before = if ($stops.Count -and -not $stopped) { "; started $($try + 1) times, stopped before $($stops[0])" } else { "" }
        $total = $out | Where-Object { $_ -match '^TOTAL ' } | Select-Object -Last 1
        $verdict = $out | Where-Object { $_ -match '^VERDICT ' } | Select-Object -Last 1
        $rows[$i.name] = if ($rc -eq 77) { "NOT-RUN (foreground: the desktop was in use at its start)" }
            elseif ($stopped) { "FAIL (stopped $($stops[-1])$(if ($again) { '; not started again: ' + $again })$(if ($stops.Count -gt 1) { '; the run before it: ' + $stops[0] })) - $log" }
            elseif ($i.script -eq "soak.ps1") { if ($verdict -match 'VERDICT PASS') { "PASS ($SoakMinutes min, $($out | Where-Object { $_ -match '^operations:' } | Select-Object -Last 1)$before)" } else { "FAIL ($verdict; exit $rc$before) - $log" } }
            elseif ($rc -eq 0 -and $total -match ' 0 failed') { "PASS ($total$before)" }
            else { "FAIL (exit $rc; $total$before) - $log" }
        Say "$($i.name): $($rows[$i.name])"
    }
    $llog = Join-Path $logs "leftovers.log"
    $nf = @($rows.Values | Where-Object { "$_" -match '^FAIL' }).Count
    & pwsh -NoProfile -ExecutionPolicy Bypass -File (Join-Path $e2e "leftovers.ps1") -Mode after -State $leftState -Failed $nf -Built "$bin;$targetDir" 2>&1 | ForEach-Object { "$_" } | Set-Content -Path $llog -Encoding utf8
    $lrc = $LASTEXITCODE
    $lt = Get-Content $llog | Where-Object { $_ -match '^TOTAL ' } | Select-Object -Last 1
    $rows["leftovers"] = if ($lrc -eq 0) { "PASS ($lt)" } else { "FAIL (exit $lrc; $lt) - $llog" }
    Say "leftovers: $($rows['leftovers'])"
    if ($TaskFocusProbe) {
        $why = Wait-Desktop
        if ($why) { $rows["focus-probe (task)"] = $why }
        else {
            $tlog = Join-Path $logs "focus-probe-task.log"; $done = Join-Path $logs "focus-probe-task.done"
            Remove-Item $tlog, $done -ErrorAction SilentlyContinue
            $wrap = Join-Path $OutDir "focus-probe-task.ps1"
            @"
`$env:HAETTY_TEST_TMP = '$($env:HAETTY_TEST_TMP)'; `$env:HAETTY_INSTANCE = 'dev'
`$env:HAETTY_REAL_HOME = '$($env:HAETTY_REAL_HOME)'; `$env:HAETTY_REAL_APPDATA = '$($env:HAETTY_REAL_APPDATA)'; `$env:HAETTY_REAL_LOCALAPPDATA = '$($env:HAETTY_REAL_LOCALAPPDATA)'
`$env:LOCALAPPDATA = '$($env:LOCALAPPDATA)'; `$env:APPDATA = '$($env:APPDATA)'
& pwsh -NoProfile -ExecutionPolicy Bypass -File '$(Join-Path $e2e "focus-probe.ps1")' -Exe '$exe' 2>&1 | ForEach-Object { "`$_" } | Set-Content -Path '$tlog' -Encoding utf8
"exit `$LASTEXITCODE" | Set-Content '$done'
"@ | Set-Content -Path $wrap -Encoding utf8
            $name = "haetty-catchup-focus"
            $act = New-ScheduledTaskAction -Execute (Get-Command pwsh).Source -Argument "-NoProfile -ExecutionPolicy Bypass -File `"$wrap`""
            $pr = New-ScheduledTaskPrincipal -UserId ([Security.Principal.WindowsIdentity]::GetCurrent().Name) -LogonType Interactive -RunLevel Limited
            Unregister-ScheduledTask -TaskName $name -Confirm:$false -ErrorAction SilentlyContinue
            Register-ScheduledTask -TaskName $name -Action $act -Principal $pr | Out-Null
            Start-ScheduledTask -TaskName $name
            for ($k = 0; $k -lt 120 -and -not (Test-Path $done); $k++) { Start-Sleep 2 }
            Unregister-ScheduledTask -TaskName $name -Confirm:$false
            $out = @(Get-Content $tlog -ErrorAction SilentlyContinue); $total = $out | Where-Object { $_ -match '^TOTAL ' } | Select-Object -Last 1
            $trc = if (Test-Path $done) { (Get-Content $done -Raw) -replace '\D', '' } else { "" }
            $rows["focus-probe (task)"] = if (-not (Test-Path $done)) { "FAIL (the task did not finish in 4 min) - $tlog" }
                elseif ($trc -eq "77") { "NOT-RUN (foreground: the desktop was in use at its start)" }
                elseif ($total -match ' 0 failed') { "PASS ($total)" } else { "FAIL ($total) - $tlog" }
            Say "focus-probe (task): $($rows['focus-probe (task)']); the task $name was removed"
        }
    }
}
finally {
    [void][CatchupPower]::SetThreadExecutionState([uint32]"0x80000000")
    $w = [Math]::Max(4, [int](($rows.Keys | ForEach-Object { $_.Length } | Measure-Object -Maximum).Maximum))
    $body = @("windows-catchup.ps1, started $stamp, ended $(Get-Date -Format 'yyyyMMdd-HHmm')") + $head + @("", ("{0,-$w}  {1}" -f "item", "result"), ("{0,-$w}  {1}" -f ("-" * $w), "------"))
    foreach ($k in $rows.Keys) { $body += ("{0,-$w}  {1}" -f $k, $rows[$k]) }
    $body += @("", "== DIAG lines (scripts\e2e\windows\lib.ps1)")
    foreach ($f in Get-ChildItem $logs -Filter *.log -ErrorAction SilentlyContinue | Where-Object { $_.LastWriteTime -ge [datetime]::ParseExact($stamp, "yyyyMMdd-HHmm", $null) }) {
        Get-Content $f.FullName | Where-Object { $_ -match '^DIAG ' } | ForEach-Object { $body += "$($f.BaseName): $_" }
    }
    foreach ($k in $rows.Keys) {
        if ($rows[$k] -match '^FAIL') { $f = Join-Path $logs "$(($k -replace ' \(task\)', '-task')).log"; $body += @("", "== $k ($f)"); if (Test-Path $f) { $body += Get-Content $f } }
    }
    $body | Set-Content $result -Encoding utf8
    Copy-Item $result (Join-Path $OutDir "latest.txt") -Force
    Write-Host ""; $body | Select-Object -First ($rows.Count + 6 + $head.Count) | ForEach-Object { Write-Host $_ }
    Write-Host "result file: $result"
}
