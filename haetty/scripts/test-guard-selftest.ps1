$ErrorActionPreference = "Stop"
$guard = Join-Path $PSScriptRoot "test-guard.ps1"
. $guard
$ok = Join-Path (Get-HaettyTestBase) "haetty-test-$PID-guard-selftest"
New-HaettyTestFolder $ok
$blocked = Join-Path $ok "a-file"
Set-Content -LiteralPath $blocked "not a folder"
$world = [ordered]@{
    HAETTY_REAL_HOME = "$ok\home"; HAETTY_REAL_HOMEVAR = "$ok\home"; USERPROFILE = "$ok\home"; HOME = "$ok\home"
    HAETTY_REAL_APPDATA = "$ok\roaming"; APPDATA = "$ok\roaming"; HAETTY_REAL_LOCALAPPDATA = "$ok\local"; LOCALAPPDATA = "$ok\local"
    PUBLIC = "$ok\public"; TEMP = "$ok\temp"; TMP = "$ok\temp"
}
$drive = "$ok\drive"; New-HaettyTestFolder "$drive\Users"
foreach ($d in $world.Values) { New-HaettyTestFolder $d }
$judged = @(
    @("", "is unset or empty"), @("relative\dir", "is not an absolute path"), @("C:relative", "is not an absolute path"), @("\rooted-no-drive", "is not an absolute path"),
    @("$ok\home", "the real"), @("$ok\home\tests", "the real"), @("$ok\roaming\haetty-test", "the real"), @("$ok\local\x", "the real"),
    @("$ok\public\tests", "Windows Search"), @("$drive\Users\someone-else\tests", "Windows Search"), @("$drive/USERS", "Windows Search"),
    @("\\?\$ok\home\tests", "the real"), @("\\.\$ok\home\tests", "the real"), @("\\?\$drive\Users\someone-else\tests", "Windows Search"),
    @("//?/$drive/Users/someone-else/tests", "Windows Search"), @("\\?\$ok", "TAKEN"), @($ok, "TAKEN")
)
$made = @(@("$ok\home\made", "refuse"), @("$ok\public\made", "refuse"), @("$drive\Users\made", "refuse"), @("$blocked\below", "refuse"), @($ok, "accept"))
$outs = @(
    @("", "[$drive\haetty-night\leaf]"), @("$ok\out", "[$ok\out]"), @("below\out", "[$ok\below\out]"),
    @("$ok\public\out", "Windows Search"), @("$drive\Users\someone-else\out", "Windows Search"), @("\\?\$drive\Users\someone-else\out", "Windows Search"),
    @("$drive\haetty-night\..\USERS\someone-else\out", "Windows Search")
)
$fail = 0
function Invoke-Child([string]$Shell, [string]$Text) {
    $coded = [Convert]::ToBase64String([Text.Encoding]::Unicode.GetBytes($Text))
    $ErrorActionPreference = "Continue"
    $was = @{}
    foreach ($n in $world.Keys) { $was[$n] = [Environment]::GetEnvironmentVariable($n) }
    try {
        foreach ($n in $world.Keys) { [Environment]::SetEnvironmentVariable($n, $world[$n]) }
        & $Shell -NoProfile -ExecutionPolicy Bypass -EncodedCommand $coded 2>&1 | Out-String
    } finally { foreach ($n in $was.Keys) { Set-Item -LiteralPath "env:$n" -Value $was[$n] } }
}
foreach ($shell in "powershell.exe", "pwsh.exe") {
    if (-not (Get-Command $shell -ErrorAction SilentlyContinue)) { Write-Host "SKIP $shell (not installed)"; continue }
    foreach ($c in $judged) {
        $env:GUARD_SELFTEST_BASE = $c[0]
        $out = Invoke-Child $shell "`$ErrorActionPreference='Continue'; . '$guard'; `$env:SystemDrive='$drive'; try { Assert-HaettyTestBase HAETTY_TEST_TMP `$env:GUARD_SELFTEST_BASE; 'TAKEN' } catch { `"REFUSED `$_`" }"
        $shown = if ($c[0]) { $c[0] } else { "(empty)" }
        if ($out.Contains($c[1])) { Write-Host "PASS $shell judged: $shown ($($c[1]))" } else { Write-Host "FAIL $shell judged: $shown (want $($c[1])): $($out.Trim())"; $fail++ }
    }
    foreach ($c in $outs) {
        $env:GUARD_SELFTEST_BASE = $c[0]
        $out = Invoke-Child $shell "`$ErrorActionPreference='Continue'; . '$guard'; `$env:SystemDrive='$drive'; Set-Location -LiteralPath '$ok'; try { '[' + (Get-HaettyOutDir `$env:GUARD_SELFTEST_BASE 'leaf') + ']' } catch { `"REFUSED `$_`" }"
        $shown = if ($c[0]) { $c[0] } else { "(none given)" }
        $left = @("$drive\haetty-night", "$ok\out", "$ok\below", "$ok\public\out", "$drive\Users\someone-else" | Where-Object { Test-Path -LiteralPath $_ })
        if (($out -replace '\r?\n', '').Contains($c[1]) -and -not $left.Count) { Write-Host "PASS $shell output folder: $shown ($($c[1]))" } else { Write-Host "FAIL $shell output folder: $shown (want $($c[1]), and no folder made): $($out.Trim()) $left"; $fail++ }
    }
    foreach ($c in $made) {
        $base, $want = $c
        $stop = if ($want -eq "refuse" -and $base -notlike "$blocked*") { "function New-HaettyTestFolder { throw 'NOT REFUSED' }; " }
        $env:GUARD_SELFTEST_BASE = $base
        $script = "`$ErrorActionPreference='Continue'; `$env:HAETTY_TEST_TMP=`$env:GUARD_SELFTEST_BASE; Remove-Item env:HAETTY_RUN -ErrorAction SilentlyContinue; . '$guard'; `$env:SystemDrive='$drive'; $($stop)try { `$r = Initialize-HaettyGuard -Name HAETTY_TEST_TMP; 'ACCEPT ' + `$r } catch { 'REFUSE ' + `$_ }"
        $out = Invoke-Child $shell $script
        $got = if ($out -match '(?m)^ACCEPT ') { "accept" } elseif ($out -match '(?m)^REFUSE test-guard: refusing') { "refuse" } else { "error" }
        if ($got -eq $want -and ($want -eq "accept" -or -not (Test-Path -LiteralPath $base))) { Write-Host "PASS $shell $want $base" } else { Write-Host "FAIL $shell $base -> $got (want $want, and no folder for a refusal): $($out.Trim())"; $fail++ }
    }
    $script = "`$ErrorActionPreference='Continue'; . '$guard'; `$env:SystemDrive='$drive'; `$env:HAETTY_TEST_TMP=''; 'DEFAULT [' + (Get-HaettyTestBase) + ']'; `$env:HAETTY_TEST_TMP='$ok'; 'GIVEN [' + (Get-HaettyTestBase) + ']'; `$env:HAETTY_TEST_TMP=`$env:PUBLIC; try { Get-HaettyTestBase } catch { 'WHY ' + `$_ }; `$env:HAETTY_TEST_TMP='$blocked\below'; try { Initialize-HaettyGuard -Name HAETTY_TEST_TMP } catch { 'UNMADE ' + `$_ }"
    $out = Invoke-Child $shell $script
    foreach ($w in @("DEFAULT [$drive\haetty-test]", "the default test folder"), @("GIVEN [$ok]", "a test folder that was given is kept"),
        @("Windows Search adds a rule for every git repository there", "a refusal under the users' folders says why"), @("a-file\below cannot be made (", "a test folder that cannot be made is an error that names it")) {
        if (($out -replace '\r?\n', '').Contains($w[0])) { Write-Host "PASS $shell $($w[1])" } else { Write-Host "FAIL $shell $($w[1]): $($out.Trim())"; $fail++ }
    }
    $script = "`$ErrorActionPreference='Continue'; `$env:HAETTY_TEST_TMP='$ok'; Remove-Item env:HAETTY_RUN -ErrorAction SilentlyContinue; foreach (`$v in 'HAETTY_SESSION_ID', 'HAETTY_PROXY_DIR', 'HAETTY_PROXIED', 'HAETTY_CLAUDE_SETTINGS', 'HAETTY_IDE_PORT', 'CLAUDECODE', 'CLAUDE_CODE_ENTRYPOINT') { Set-Item -LiteralPath env:`$v -Value 'from-the-outer-tab' }; `$env:HAETTY_INSTANCE_KEEP = 'kept'; . '$guard'; [void](Initialize-HaettyGuard -Name HAETTY_TEST_TMP); 'LEFT [' + ((Get-ChildItem env: | Where-Object { `$_.Value -eq 'from-the-outer-tab' } | ForEach-Object { `$_.Name }) -join ' ') + '] KEEP [' + `$env:HAETTY_INSTANCE_KEEP + ']'"
    $out = Invoke-Child $shell $script
    if ($out -match '(?m)^LEFT \[\] KEEP \[kept\]') { Write-Host "PASS $shell the run starts without the variables of a haetty tab it was started from (session id, proxy folder, proxied, settings, Claude Code's own)" } else { Write-Host "FAIL $shell inherited variables kept: $($out.Trim())"; $fail++ }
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
$open = Join-Path $env:GUARD_SELFTEST_BASE 'open.cmd'; [IO.File]::WriteAllText($open, "@start /b %SystemRoot%\System32\ping.exe -n 5 127.0.0.1`r`n")
try { [void](Get-HaettyChildEnv $open 1000); 'OPEN-PIPE not refused' } catch { "OPEN-PIPE $("$_" -match 'refusing: the output of .* stayed open for 1000 ms')" }
'@
$env:GUARD_SELFTEST_GUARD = $guard
foreach ($shell in "powershell.exe", "pwsh.exe") {
    if (-not (Get-Command $shell -ErrorAction SilentlyContinue)) { continue }
    $env:GUARD_SELFTEST_BASE = $ok
    $out = Invoke-Child $shell $probe
    $want = @('OUTSIDE-DROPPED True', 'INSIDE-KEPT True', 'MARKERS-GONE True', 'SECOND-GUARD ok', 'KEPT-ON-FAIL True', 'REMOVED-ON-SUCCESS True',
        'OWNER-WRITTEN True', 'WAIT-EXIT-CODE 5', 'SWEEP-LEFT haetty-run.busy haetty-run.fresh haetty-test-DEAD-2 haetty-test-LIVE-1',
        'SWEEP-SAID True', 'SWEEP-LIMIT True', 'LINKS-ONCE 600000', 'LINKS-UNDER-LIMIT True', 'COPY-TWICE 1200000', 'COPY-OVER-LIMIT True',
        'WAIT-LIMIT 137 True True', 'OPEN-PIPE True')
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
$env:HAETTY_CONFIG_DIR = "$outside\cfg"; $env:HAETTY_STATE_DIR = "$outside\state"; $env:XDG_STATE_HOME = "$outside\xdg-state"
Set-HaettyClaudeGuard
"CASE repaired ACCEPT $(-not (($env:PATH -split ';') -contains "$outside\ts"))"
$c = Get-HaettyChildEnv (Join-Path $env:SystemRoot 'System32\cmd.exe')
$cf = if ($c['CLAUDE_CONFIG_DIR']) { $c['CLAUDE_CONFIG_DIR'] } elseif ($c['USERPROFILE']) { Join-Path $c['USERPROFILE'] '.claude' } elseif ($c['HOME']) { Join-Path $c['HOME'] '.claude' } else { '' }
"CASE claude-folder-in-run $([bool]$cf -and (Test-HaettyInside $cf $run))"
$hc = if ($c['HAETTY_CONFIG_DIR']) { $c['HAETTY_CONFIG_DIR'] } elseif ($c['APPDATA']) { Join-Path $c['APPDATA'] 'haetty' } else { '' }
$hs = if ($c['HAETTY_STATE_DIR']) { $c['HAETTY_STATE_DIR'] } elseif ($c['LOCALAPPDATA']) { Join-Path $c['LOCALAPPDATA'] 'haetty' } else { '' }
"CASE haetty-folders-in-run $([bool]$hc -and (Test-HaettyInside $hc $run) -and [bool]$hs -and (Test-HaettyInside $hs $run))"
$env:HAETTY_CONFIG_DIR = "$run\my-cfg"; $env:HAETTY_STATE_DIR = "$run\my-state"
Set-HaettyClaudeGuard
"CASE haetty-folders-kept $($env:HAETTY_CONFIG_DIR -eq "$run\my-cfg" -and $env:HAETTY_STATE_DIR -eq "$run\my-state")"
Remove-Item env:HAETTY_CONFIG_DIR, env:HAETTY_STATE_DIR
$cases = [ordered]@{
    'real-programw6432' = { $env:ProgramW6432 = "$outside\pf" }
    'real-programfiles-x86' = { [Environment]::SetEnvironmentVariable('ProgramFiles(x86)', "$outside\pf") }
    'real-commonprogramw6432' = { $env:CommonProgramW6432 = "$outside\pf" }
    'only-userprofile' = { $env:HOMEDRIVE = 'C:'; $env:HOMEPATH = '\Windows' }
    'userprofile-outside' = { $env:USERPROFILE = "$outside\pf" }
    'home-outside' = { $env:HOME = "$outside\pf" }
    'localappdata-outside' = { $env:LOCALAPPDATA = "$outside\pf" }
    'appdata-outside' = { $env:APPDATA = "$outside\pf" }
    'tailscale-on-path' = { $env:PATH = "$outside\ts;$env:PATH" }
    'haetty-on-path' = { $env:PATH = "$outside\app;$env:PATH" }
    'no-ssh-config' = { Remove-Item env:HAETTY_SSH_CONFIG }
    'no-git-global' = { Remove-Item env:GIT_CONFIG_GLOBAL }
    'no-git-system' = { Remove-Item env:GIT_CONFIG_SYSTEM }
    'agent-socket' = { $env:SSH_AUTH_SOCK = 'x' }
    'claude-config-outside' = { $env:CLAUDE_CONFIG_DIR = "$outside\pf" }
    'haetty-config-outside' = { $env:HAETTY_CONFIG_DIR = "$outside\pf" }
    'haetty-state-outside' = { $env:HAETTY_STATE_DIR = "$outside\pf" }
    'xdg-config-outside' = { $env:XDG_CONFIG_HOME = "$outside\pf" }
    'xdg-state-outside' = { $env:XDG_STATE_HOME = "$outside\pf" }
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
    if (-not $o.Wait(10000)) { "SSH-G output open $ssh"; continue }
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
    $want = @('CASE only-programfiles REFUSE True', 'CASE restore-removes True', 'CASE repaired ACCEPT True', 'CASE claude-folder-in-run True', 'CASE haetty-folders-in-run True', 'CASE haetty-folders-kept True', 'CASE complete ACCEPT', 'CASE git-nul-nosystem ACCEPT') +
        @('real-programw6432', 'real-programfiles-x86', 'real-commonprogramw6432', 'only-userprofile', 'userprofile-outside', 'home-outside', 'localappdata-outside', 'appdata-outside', 'tailscale-on-path',
            'haetty-on-path', 'no-ssh-config', 'no-git-global', 'no-git-system', 'agent-socket', 'claude-config-outside', 'haetty-config-outside', 'haetty-state-outside', 'xdg-config-outside', 'xdg-state-outside', 'module-path-in-real-profile' | ForEach-Object { "CASE $_ REFUSE" })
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
