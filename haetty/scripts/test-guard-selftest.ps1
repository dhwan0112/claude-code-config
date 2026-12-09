# Self-test of test-guard.ps1 under both Windows PowerShell 5.1 (powershell.exe, what windows-smoke.ps1 is run
# with) and PowerShell 7 (pwsh): each base below must be refused or accepted as stated. Run:
#   powershell -ExecutionPolicy Bypass -File scripts\test-guard-selftest.ps1
# or with pwsh, as tools\gate.ps1 does (each child script is handed on as -EncodedCommand: Windows PowerShell 5.1
# passes a -Command text on without its double quotes, and a child's line on the error stream must not stop this
# script). It writes only in $env:PUBLIC\haetty-test\haetty-test-<its PID>-guard-selftest (an accepted base; its
# own, so two self-tests at the same time do not remove each other's files, and named as a test process's folder,
# so the sweep takes what a stopped run left) and removes it. The sweep cases: a kept run with an ended owner (a
# read-only file inside), one whose owner's PID now belongs to a younger process, and an ended test process's
# folder go; a live owner's and fresh ones stay; a base over HAETTY_TEST_TMP_MAX_MB refuses; a file with three more
# hard links counts once (600000 bytes stay under a limit of 1 MB) and a copy of it, with a link of its own, a
# second time (over it); a size that cannot be measured (Add-Type builds nothing, no handler on the stack) stops
# the script, it does not count as empty; Wait-HaettyProcess returns an ended process's exit code and kills one
# past its limit (137). The whole environment (Set-HaettyRunEnv, Assert-HaettyRunEnv): ProgramFiles moved alone is
# refused (a child takes it from ProgramW6432) and Set-HaettyClaudeGuard repairs it, dropping a PATH folder with a
# tailscale.exe outside the run; USERPROFILE, HOME and CLAUDE_CONFIG_DIR outside before it, the Claude Code folder a
# child takes after it (CLAUDE_CONFIG_DIR, else USERPROFILE's, else HOME's .claude: haetty's order; RULES #150) is
# inside the run; from the complete one each half is refused again (ProgramW6432,
# ProgramFiles(x86), CommonProgramW6432, HOMEDRIVE+HOMEPATH, USERPROFILE, HOME, LOCALAPPDATA outside; a tailscale.exe or a
# haetty.exe on PATH outside; no HAETTY_SSH_CONFIG, GIT_CONFIG_GLOBAL or GIT_CONFIG_SYSTEM; SSH_AUTH_SOCK set;
# CLAUDE_CONFIG_DIR outside; PSModulePath with a folder of the real profile); NUL and GIT_CONFIG_NOSYSTEM pass; Restore-HaettyEnv removes what was unset; `ssh -G`
# with Windows' and Git's ssh.exe and the guard's HAETTY_SSH_CONFIG names an identity and known_hosts files inside
# the run and no agent.
$ErrorActionPreference = "Stop"
$guard = Join-Path $PSScriptRoot "test-guard.ps1"
$ok = Join-Path $env:PUBLIC "haetty-test\haetty-test-$PID-guard-selftest"
$cases = @(
    @("", "refuse"), @("relative\dir", "refuse"), @("C:relative", "refuse"), @("\rooted-no-drive", "refuse"),
    @("$env:APPDATA\haetty-test", "refuse"), @("$env:LOCALAPPDATA\x", "refuse"), @("$env:USERPROFILE", "refuse"),
    @($ok, "accept")
)
$fail = 0
function Invoke-Child([string]$Shell, [string]$Text) {
    $coded = [Convert]::ToBase64String([Text.Encoding]::Unicode.GetBytes($Text))
    $ErrorActionPreference = "Continue"
    & $Shell -NoProfile -ExecutionPolicy Bypass -EncodedCommand $coded 2>&1 | Out-String
}
foreach ($shell in "powershell.exe", "pwsh.exe") {
    if (-not (Get-Command $shell -ErrorAction SilentlyContinue)) { Write-Host "SKIP $shell (not installed)"; continue }
    foreach ($c in $cases) {
        $base, $want = $c
        $env:GUARD_SELFTEST_BASE = $base
        $script = "`$ErrorActionPreference='Continue'; `$env:HAETTY_TEST_TMP=`$env:GUARD_SELFTEST_BASE; Remove-Item env:HAETTY_RUN -ErrorAction SilentlyContinue; . '$guard'; try { `$r = Initialize-HaettyGuard -Name HAETTY_TEST_TMP; 'ACCEPT ' + `$r } catch { 'REFUSE ' + `$_ }"
        $out = Invoke-Child $shell $script
        $got = if ($out -match '(?m)^ACCEPT ') { "accept" } elseif ($out -match '(?m)^REFUSE test-guard: refusing') { "refuse" } else { "error" }
        $shown = if ($base) { $base } else { "(empty)" }
        if ($got -eq $want) { Write-Host "PASS $shell $want $shown" } else { Write-Host "FAIL $shell $shown -> $got (want $want): $($out.Trim())"; $fail++ }
    }
    $script = "`$inner = [powershell]::Create().AddScript(`". '$guard'; function Add-Type { }; 'SIZE [' + (Get-HaettyTreeBytes '$ok') + ']'`"); try { 'WENT-ON ' + (`$inner.Invoke() -join ' ') } catch { 'STOPPED ' + `$_.Exception.InnerException.Message }"
    $out = Invoke-Child $shell $script
    if ($out -match '(?m)^STOPPED test-guard: refusing: the size of ') { Write-Host "PASS $shell a size that cannot be measured stops the script" } else { Write-Host "FAIL $shell a size that cannot be measured does not stop the script: $($out.Trim())"; $fail++ }
}
$probe = @'
$ErrorActionPreference = 'Stop'
$env:HAETTY_TEST_TMP = $env:GUARD_SELFTEST_BASE; Remove-Item env:HAETTY_RUN -ErrorAction SilentlyContinue
. $env:GUARD_SELFTEST_GUARD
$outside = Join-Path $env:GUARD_SELFTEST_BASE 'outside-bin'
New-Item -ItemType Directory -Force $outside | Out-Null; Set-Content (Join-Path $outside 'claude.cmd') '@exit 9'
$run = Initialize-HaettyGuard -Name HAETTY_TEST_TMP
"OWNER-WRITTEN $((Get-Content (Join-Path $run '.owner') -TotalCount 1) -eq "$PID")"
$inside = Join-Path $run 'bin'; New-Item -ItemType Directory $inside | Out-Null; Set-Content (Join-Path $inside 'claude.cmd') '@exit 0'
$env:PATH = "$outside;$inside;$env:PATH"; $env:CLAUDECODE = '1'; $env:CLAUDE_CODE_ENTRYPOINT = 'x'; $env:CLAUDE_X_SESSION_ID = 'y'
Set-HaettyClaudeGuard
$paths = $env:PATH -split ';'
"OUTSIDE-DROPPED $(-not ($paths -contains $outside))"
"INSIDE-KEPT $($paths -contains $inside)"
"MARKERS-GONE $(-not ($env:CLAUDECODE -or $env:CLAUDE_CODE_ENTRYPOINT -or $env:CLAUDE_X_SESSION_ID))"
"FOUND $((Get-Command claude -All -ErrorAction SilentlyContinue | ForEach-Object Source) -join ',')"
$env:PATH = "$outside;$env:PATH"
try { Set-HaettyClaudeGuard; 'SECOND-GUARD ok' } catch { "SECOND-GUARD $_" }
$ro = Join-Path $run 'ro.txt'; Set-Content $ro 'x'; (Get-Item $ro).IsReadOnly = $true
Complete-HaettyRun 1
"KEPT-ON-FAIL $(Test-Path $run)"
Complete-HaettyRun 0
"REMOVED-ON-SUCCESS $(-not (Test-Path $run))"
$ps = Join-Path $env:SystemRoot 'System32\WindowsPowerShell\v1.0\powershell.exe'
$b = Join-Path $env:GUARD_SELFTEST_BASE 'sweep'; [void](Remove-HaettyTree $b); New-Item -ItemType Directory -Force $b | Out-Null
$ended = Start-Process $ps -ArgumentList '-NoProfile', '-Command', 'exit 5' -WindowStyle Hidden -PassThru
$code = Wait-HaettyProcess -Seconds 30 $ended
"WAIT-EXIT-CODE $code"
$live = Start-Process $ps -ArgumentList '-NoProfile', '-Command', 'Start-Sleep 300' -WindowStyle Hidden -PassThru
Start-Sleep -Milliseconds 2500
$dead = $ended.Id; $lp = $live.Id
$names = 'haetty-run.old', 'haetty-run.fresh', 'haetty-run.busy', 'haetty-run.reused', "haetty-test-$dead-1", "haetty-test-$lp-1", "haetty-test-$dead-2"
foreach ($n in $names) { New-Item -ItemType Directory (Join-Path $b $n) | Out-Null }
Set-Content (Join-Path $b 'haetty-run.old\.owner') $dead; Set-Content (Join-Path $b 'haetty-run.busy\.owner') $lp; Set-Content (Join-Path $b 'haetty-run.reused\.owner') $lp
New-Item -ItemType Directory (Join-Path $b 'haetty-run.old\sub') | Out-Null
$ro = Join-Path $b 'haetty-run.old\sub\ro.txt'; Set-Content $ro 'x'; (Get-Item $ro).IsReadOnly = $true
(Get-Item (Join-Path $b 'haetty-run.reused')).CreationTime = (Get-Date).AddDays(-2)
foreach ($n in 'haetty-run.old', 'haetty-run.busy', 'haetty-run.reused') { (Get-Item (Join-Path $b $n)).LastWriteTime = (Get-Date).AddHours(-30) }
foreach ($n in "haetty-test-$dead-1", "haetty-test-$lp-1") { (Get-Item (Join-Path $b $n)).LastWriteTime = (Get-Date).AddHours(-2) }
$said = ''
$old = [Console]::Error; $sw = New-Object System.IO.StringWriter; [Console]::SetError($sw)
try { Invoke-HaettySweep $b } finally { [Console]::SetError($old); $said = $sw.ToString() }
$left = (Get-ChildItem $b -Directory -Force | ForEach-Object { $_.Name.Replace("-$dead-", '-DEAD-').Replace("-$lp-", '-LIVE-') } | Sort-Object) -join ' '
"SWEEP-LEFT $left"
"SWEEP-SAID $($said.Trim() -match 'removed 3 old test folder')"
[IO.File]::WriteAllBytes((Join-Path $b 'haetty-run.fresh\big'), (New-Object byte[] 2000000))
$env:HAETTY_TEST_TMP_MAX_MB = '1'
try { Invoke-HaettySweep $b; 'SWEEP-LIMIT not refused' } catch { "SWEEP-LIMIT $("$_" -match 'limit 1 MB')" }
$t = Join-Path $env:GUARD_SELFTEST_BASE 'links'; [void](Remove-HaettyTree $t); New-Item -ItemType Directory -Force (Join-Path $t 'sub') | Out-Null
$one = Join-Path $t 'one'; [IO.File]::WriteAllBytes($one, (New-Object byte[] 600000))
foreach ($n in 'two', 'sub\three', 'sub\four') { New-Item -ItemType HardLink -Path (Join-Path $t $n) -Target $one | Out-Null }
"LINKS-ONCE $(Get-HaettyTreeBytes $t)"
try { Invoke-HaettySweep $t; 'LINKS-UNDER-LIMIT True' } catch { "LINKS-UNDER-LIMIT $_" }
Copy-Item -LiteralPath $one (Join-Path $t 'copy')
New-Item -ItemType HardLink -Path (Join-Path $t 'sub\copy-link') -Target (Join-Path $t 'copy') | Out-Null
"COPY-TWICE $(Get-HaettyTreeBytes $t)"
try { Invoke-HaettySweep $t; 'COPY-OVER-LIMIT not refused' } catch { "COPY-OVER-LIMIT $("$_" -match 'limit 1 MB')" }
Remove-Item env:HAETTY_TEST_TMP_MAX_MB
$t0 = Get-Date
$old = [Console]::Error; [Console]::SetError((New-Object System.IO.StringWriter))
try { $code = Wait-HaettyProcess -Seconds 1 $lp } finally { [Console]::SetError($old) }
"WAIT-LIMIT $code $(((Get-Date) - $t0).TotalSeconds -le 8) $($null -eq (Get-Process -Id $lp -ErrorAction SilentlyContinue))"
'@
$env:GUARD_SELFTEST_GUARD = $guard
foreach ($shell in "powershell.exe", "pwsh.exe") {
    if (-not (Get-Command $shell -ErrorAction SilentlyContinue)) { continue }
    $env:GUARD_SELFTEST_BASE = $ok
    $out = Invoke-Child $shell $probe
    $want = @('OUTSIDE-DROPPED True', 'INSIDE-KEPT True', 'MARKERS-GONE True', 'SECOND-GUARD ok', 'KEPT-ON-FAIL True', 'REMOVED-ON-SUCCESS True',
        'OWNER-WRITTEN True', 'WAIT-EXIT-CODE 5', 'SWEEP-LEFT haetty-run.busy haetty-run.fresh haetty-test-DEAD-2 haetty-test-LIVE-1',
        'SWEEP-SAID True', 'SWEEP-LIMIT True', 'LINKS-ONCE 600000', 'LINKS-UNDER-LIMIT True', 'COPY-TWICE 1200000', 'COPY-OVER-LIMIT True',
        'WAIT-LIMIT 137 True True')
    foreach ($w in $want) {
        if ($out -match "(?m)^$([regex]::Escape($w))\s*$") { Write-Host "PASS $shell $w" } else { Write-Host "FAIL $shell $w"; $fail++ }
    }
    $found = if ($out -match '(?m)^FOUND (.*)$') { $Matches[1].Trim() } else { "?" }
    if ($found -and $found -ne "?" -and -not (($found -split ',') | Where-Object { $_ -and -not $_.StartsWith($ok, [StringComparison]::OrdinalIgnoreCase) })) {
        Write-Host "PASS $shell only the run directory's claude is found ($found)"
    } else { Write-Host "FAIL $shell claude found outside the run directory: $found"; $fail++; Write-Host $out }
}
$halves = @'
$ErrorActionPreference = 'Stop'
$env:HAETTY_TEST_TMP = $env:GUARD_SELFTEST_BASE; Remove-Item env:HAETTY_RUN -ErrorAction SilentlyContinue
. $env:GUARD_SELFTEST_GUARD
$run = Initialize-HaettyGuard -Name HAETTY_TEST_TMP
$outside = Join-Path $env:GUARD_SELFTEST_BASE 'outside-programs'
New-Item -ItemType Directory -Force "$outside\ts", "$outside\app", "$outside\pf" | Out-Null
foreach ($f in "$outside\ts\tailscale.exe", "$outside\app\haetty.exe") { Set-Content -LiteralPath $f 'not a program' }
$env:ProgramFiles = "$run\pf-only"; New-Item -ItemType Directory -Force $env:ProgramFiles | Out-Null
$env:PATH = "$outside\ts;$env:PATH"; $env:SSH_AUTH_SOCK = 'x'
try { Assert-HaettyRunEnv; 'CASE only-programfiles ACCEPT' } catch { "CASE only-programfiles REFUSE $("$_" -match 'PROGRAMW6432')" }
$saved = Save-HaettyEnv
$env:H1_SELFTEST_UNSET = 'x'; $s2 = Save-HaettyEnv @('H1_SELFTEST_NEVER'); $env:H1_SELFTEST_NEVER = 'y'; Restore-HaettyEnv $s2
"CASE restore-removes $(-not (Test-Path env:H1_SELFTEST_NEVER))"
$env:USERPROFILE = "$outside\home"; $env:HOME = "$outside\home"; $env:CLAUDE_CONFIG_DIR = "$outside\claude"
Set-HaettyClaudeGuard
"CASE repaired ACCEPT $(-not (($env:PATH -split ';') -contains "$outside\ts"))"
$c = Get-HaettyChildEnv (Join-Path $env:SystemRoot 'System32\cmd.exe')
$cf = if ($c['CLAUDE_CONFIG_DIR']) { $c['CLAUDE_CONFIG_DIR'] } elseif ($c['USERPROFILE']) { Join-Path $c['USERPROFILE'] '.claude' } elseif ($c['HOME']) { Join-Path $c['HOME'] '.claude' } else { '' }
"CASE claude-folder-in-run $([bool]$cf -and (Test-HaettyInside $cf $run))"
$cases = [ordered]@{
    'real-programw6432' = { $env:ProgramW6432 = "$outside\pf" }
    'real-programfiles-x86' = { [Environment]::SetEnvironmentVariable('ProgramFiles(x86)', "$outside\pf") }
    'real-commonprogramw6432' = { $env:CommonProgramW6432 = "$outside\pf" }
    'only-userprofile' = { $env:HOMEDRIVE = 'C:'; $env:HOMEPATH = '\Windows' }
    'userprofile-outside' = { $env:USERPROFILE = "$outside\pf" }
    'home-outside' = { $env:HOME = "$outside\pf" }
    'localappdata-outside' = { $env:LOCALAPPDATA = "$outside\pf" }
    'tailscale-on-path' = { $env:PATH = "$outside\ts;$env:PATH" }
    'haetty-on-path' = { $env:PATH = "$outside\app;$env:PATH" }
    'no-ssh-config' = { Remove-Item env:HAETTY_SSH_CONFIG }
    'no-git-global' = { Remove-Item env:GIT_CONFIG_GLOBAL }
    'no-git-system' = { Remove-Item env:GIT_CONFIG_SYSTEM }
    'agent-socket' = { $env:SSH_AUTH_SOCK = 'x' }
    'claude-config-outside' = { $env:CLAUDE_CONFIG_DIR = "$outside\pf" }
    'module-path-in-real-profile' = { $env:PSModulePath = "$env:HAETTY_REAL_HOME\Documents\WindowsPowerShell\Modules;$env:PSModulePath" }
}
$complete = Save-HaettyEnv
foreach ($name in $cases.Keys) {
    Restore-HaettyEnv $complete
    & $cases[$name]
    try { Assert-HaettyRunEnv; "CASE $name ACCEPT" } catch { "CASE $name REFUSE" }
}
Restore-HaettyEnv $complete
try { Assert-HaettyRunEnv; 'CASE complete ACCEPT' } catch { "CASE complete REFUSE $_" }
$env:GIT_CONFIG_GLOBAL = 'NUL'; $env:GIT_CONFIG_NOSYSTEM = '1'; Remove-Item env:GIT_CONFIG_SYSTEM
try { Assert-HaettyRunEnv; 'CASE git-nul-nosystem ACCEPT' } catch { "CASE git-nul-nosystem REFUSE $_" }
Restore-HaettyEnv $complete
$sys = Join-Path $env:SystemRoot 'System32\OpenSSH\ssh.exe'
$gitSsh = Join-Path $env:HAETTY_REAL_PROGRAMFILES 'Git\usr\bin\ssh.exe'
foreach ($ssh in $sys, $gitSsh) {
    if (-not (Test-Path -LiteralPath $ssh)) { "SSH-G skipped $ssh"; continue }
    $psi = New-Object System.Diagnostics.ProcessStartInfo $ssh
    $psi.Arguments = "-G -F `"$env:HAETTY_SSH_CONFIG`" guard-selftest-host"
    $psi.UseShellExecute = $false; $psi.RedirectStandardOutput = $true; $psi.RedirectStandardError = $true; $psi.RedirectStandardInput = $true; $psi.CreateNoWindow = $true
    $p = [System.Diagnostics.Process]::Start($psi); $p.StandardInput.Close(); $o = $p.StandardOutput.ReadToEndAsync(); [void]$p.StandardError.ReadToEndAsync()
    if (-not $p.WaitForExit(15000)) { try { $p.Kill() } catch {}; "SSH-G timeout $ssh"; continue }
    $g = @($o.Result -split "`r?`n")
    $inside = foreach ($k in 'identityfile', 'userknownhostsfile', 'globalknownhostsfile') {
        $v = @($g | Where-Object { $_ -match "^$k " } | ForEach-Object { $_.Substring($k.Length + 1) -split ' ' } | Where-Object { $_ })
        $v.Count -and -not ($v | Where-Object { -not (Test-HaettyInside ($_ -replace '/', '\') $run) })
    }
    $agent = [bool]($g -contains 'identityagent none')
    "SSH-G $(if ($ssh -eq $sys) { 'windows' } else { 'git' }) $((@($inside) -notcontains $false) -and $agent)"
}
Complete-HaettyRun 0
'@
foreach ($shell in "powershell.exe", "pwsh.exe") {
    if (-not (Get-Command $shell -ErrorAction SilentlyContinue)) { continue }
    $env:GUARD_SELFTEST_BASE = $ok
    $out = Invoke-Child $shell $halves
    $want = @('CASE only-programfiles REFUSE True', 'CASE restore-removes True', 'CASE repaired ACCEPT True', 'CASE claude-folder-in-run True', 'CASE complete ACCEPT', 'CASE git-nul-nosystem ACCEPT') +
        @('real-programw6432', 'real-programfiles-x86', 'real-commonprogramw6432', 'only-userprofile', 'userprofile-outside', 'home-outside', 'localappdata-outside', 'tailscale-on-path',
            'haetty-on-path', 'no-ssh-config', 'no-git-global', 'no-git-system', 'agent-socket', 'claude-config-outside', 'module-path-in-real-profile' | ForEach-Object { "CASE $_ REFUSE" })
    foreach ($w in $want) {
        if ($out -match "(?m)^$([regex]::Escape($w))\s*$") { Write-Host "PASS $shell $w" } else { Write-Host "FAIL $shell $w"; $fail++ }
    }
    foreach ($kind in "windows", "git") {
        if ($out -match "(?m)^SSH-G $kind True\s*$") { Write-Host "PASS $shell ssh -G ($kind ssh.exe) with the guard's HAETTY_SSH_CONFIG: identity, known_hosts files inside the run directory, no agent" }
        elseif ($out -match "(?m)^SSH-G skipped") { Write-Host "SKIP $shell ssh -G ($kind ssh.exe): not installed" }
        else { Write-Host "FAIL $shell ssh -G ($kind ssh.exe) with the guard's HAETTY_SSH_CONFIG"; $fail++ }
    }
    if ($out -notmatch '(?m)^CASE complete ACCEPT\s*$') { Write-Host $out }
}
Remove-Item env:GUARD_SELFTEST_BASE, env:GUARD_SELFTEST_GUARD
if (Test-Path $ok) { Remove-Item -Recurse -Force $ok }
Write-Host "TOTAL guard self-test: $fail failed"
exit $fail
