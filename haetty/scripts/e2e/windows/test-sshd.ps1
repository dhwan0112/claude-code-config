<#
  The self-test of scripts\e2e\windows\sshd.ps1 (the test sshd of the Windows end-to-end scripts). No window, no key:

    $env:HAETTY_TEST_TMP = "$env:PUBLIC\haetty-test"
    pwsh -NoProfile -File scripts\e2e\windows\test-sshd.ps1 [-Exe <haetty.exe>] [-GitRoot <Git for Windows>]

  Checks: the listener starts and the fixture's probe passes (its lines are printed); listener.pid; a command's output
  and exit code and a Windows program's environment through Windows' own ssh.exe and through Git's; a login with a
  terminal (-tt: tty, stty, the exit code) through both, and a Windows program in such a login while no process of
  the fixture shows a window (the windows of all processes are counted first: a desktop that lists none would let
  the check pass blind); a fixture whose login would give haetty a Claude Code folder outside it refused; the second key
  and its passphrase; with -Exe, that haetty.exe in the remote side's bin folder is the `haetty` of a login, a dev
  instance with no daemon; the drop (the connection's sshd.exe ended by PID: ssh ends with 255, the listener stays,
  the next connection works); the listener stopped (a new connection is refused with 255, the one that was up stays)
  and started again on the same port; Stop-TestSshd (no process of the fixture left, nothing listening); and a
  PowerShell that started a fixture and is ended without stopping it (the fixture's job ends the listener).
  Without Git for Windows' sshd.exe it says so and passes nothing. Exit code: the number of failed checks.
#>
param([string]$Exe = "", [string]$GitRoot = "")
$ErrorActionPreference = "Continue"
. (Join-Path $PSScriptRoot "..\..\test-guard.ps1")
. (Join-Path $PSScriptRoot "sshd.ps1")
$run = Initialize-HaettyGuard -Name HAETTY_TEST_TMP
Set-HaettyClaudeGuard
. (Join-Path $PSScriptRoot "count.ps1")
function Plain([string]$Text) {
    $t = $Text -replace [regex]::Escape($env:HAETTY_REAL_HOME), '%USERPROFILE%'
    foreach ($n in $env:USERNAME, $env:COMPUTERNAME) { if ($n) { $t = $t -replace "(?i)\b$([regex]::Escape($n))\b", '<name>' } }
    $t
}
function Last-Line([string]$Text) { Plain ((@($Text -split "`r?`n" | Where-Object { $_.Trim() }) | Select-Object -Last 1) + "") }
function Wait-For([scriptblock]$Cond, [int]$Ms) {
    $end = (Get-Date).AddMilliseconds($Ms)
    while ((Get-Date) -lt $end) { if (& $Cond) { return $true }; Start-Sleep -Milliseconds 100 }
    [bool](& $Cond)
}
function Alive($One) { $p = Get-Process -Id $One.Id -ErrorAction SilentlyContinue; try { [bool]($p -and $p.StartTime -eq $One.Start) } catch { $false } }
function Version-Of([string]$File) { Last-Line ((Complete-TestSshdTool (Start-TestSshdTool $File @("-V"))).Err) }

$me = [Security.Principal.WindowsIdentity]::GetCurrent()
$elevated = ([Security.Principal.WindowsPrincipal]$me).IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)
Write-Host "INFO run as: $(if ($elevated) { 'an administrator (elevated)' } else { 'not elevated' }), pwsh $($PSVersionTable.PSVersion)"
$tools = Get-TestSshdTools $GitRoot
if (-not $tools) {
    Write-Host "SKIP test-sshd.ps1: no Git for Windows sshd.exe (<Git>\usr\bin\sshd.exe)"
    Write-Host "TOTAL test-sshd.ps1: 0 passed, 0 failed"
    Complete-HaettyRun 0
    exit 0
}
$W = Join-Path $run "sshd-selftest"; Assert-HaettyPath $W
New-Item -ItemType Directory -Force $W | Out-Null
$clients = @()
if ($tools.WindowsSsh) { $clients += @{ Name = "Windows' ssh.exe"; Path = $tools.WindowsSsh } } else { Write-Host "INFO no Windows ssh.exe ($env:SystemRoot\System32\OpenSSH\ssh.exe)" }
$clients += @{ Name = "Git's ssh.exe"; Path = $tools.GitSsh }
Write-Host "INFO sshd: $($tools.Sshd), $(Version-Of $tools.Sshd)"
foreach ($c in $clients) { Write-Host "INFO $($c.Name): $($c.Path), $(Version-Of $c.Path)" }
$S = $null
$seen = @()
try {
    $S = Start-TestSshd -Dir (Join-Path $W "s") -Passphrase "pass phrase b1" -GitRoot $GitRoot
    Ok "the listener is up on 127.0.0.1:$($S.Port) (pid $($S.ListenerPid)) and the probe passed"
    foreach ($l in $S.Evidence) { Write-Host "INFO $(Plain $l)" }
    Write-Host "INFO a login's shell: $($S.Facts.Shell); /tmp there: $(Plain $S.Facts.Tmp)$(if (-not (Test-HaettyInside $S.Facts.Tmp $S.Dir)) { ' (MSYS usertemp, shared with every Git Bash of the user: not the fixture''s; TMP, TEMP and TMPDIR are)' })"
    $owner = (Get-Acl -LiteralPath $S.UserKey)
    Write-Host "INFO the user key's access entries: $(Plain (($owner.Access | ForEach-Object { "$($_.IdentityReference) $($_.FileSystemRights)" }) -join ', ')); owner $(Plain "$($owner.Owner)")"
    $seen += [pscustomobject]@{ Id = $S.ListenerPid; Start = $S.ListenerStart }
    $mine = (Get-Content -LiteralPath (Join-Path $S.Dir "listener.pid") -Raw).Trim() -split ' '
    $theirs = (Get-Content -LiteralPath (Join-Path $S.Dir "sshd.pid") -Raw -ErrorAction SilentlyContinue) + ""
    if ([int]$mine[0] -eq $S.ListenerPid -and [datetime]$mine[1] -eq $S.ListenerStart) { Ok "listener.pid holds the listener's Windows PID and start time (sshd's own PidFile says $($theirs.Trim()), an MSYS PID)" } else { Bad "listener.pid" "$mine" }

    foreach ($c in $clients) {
        $r = Invoke-TestSsh $S $c.Path @($S.HostAlias, "echo over-ssh; exit 3")
        if ($r.Rc -eq 3 -and $r.Out.Trim() -eq "over-ssh") { Ok "$($c.Name): a command's output and its exit code (3) come back" } else { Bad "$($c.Name) command" "exit $($r.Rc), output '$($r.Out.Trim())', $(Last-Line $r.Err)" }
        $r = Invoke-TestSsh $S $c.Path @($S.HostAlias, "cmd.exe //c set LOCALAPPDATA")
        if ($r.Rc -eq 0 -and $r.Out.Trim() -eq "LOCALAPPDATA=$($S.RemoteEnv.LOCALAPPDATA)") { Ok "$($c.Name): a Windows program started by a login has LOCALAPPDATA in the fixture's folder" } else { Bad "$($c.Name) LOCALAPPDATA" "exit $($r.Rc), '$(Plain $r.Out.Trim())', $(Last-Line $r.Err)" }
        $r = Invoke-TestSsh $S $c.Path @("-tt", $S.HostAlias, "tty; stty size; exit 5")
        $o = @($r.Out -split "`r?`n" | Where-Object { $_ })
        if ($r.Rc -eq 5 -and $o.Count -eq 2 -and $o[0] -match '^/dev/pty\d+$' -and $o[1] -match '^\d+ \d+$') { Ok "$($c.Name): a login with a terminal (-tt): tty says $($o[0]), stty size '$($o[1])' (ssh's own input is no terminal here), the exit code 5 comes back" } else { Bad "$($c.Name) terminal" "exit $($r.Rc), '$(Plain ($o -join ' / '))', $(Last-Line $r.Err)" }
    }

    $onDesktop = @(Get-TestSshdWindows).Count
    $through = $clients[0]
    $h = Start-TestSsh $S $through.Path @("-tt", $S.HostAlias, 'cmd.exe //c "echo native-ran & ping -n 3 127.0.0.1 > NUL"')
    $shown = @{}; $programs = @{}
    $end = (Get-Date).AddSeconds(20)
    while ((Get-Date) -lt $end -and -not $h.Process.HasExited) {
        foreach ($one in @(Get-TestSshdProcesses $S)) { $programs[$one.Name] = 1 }
        foreach ($one in @(Get-TestSshdWindows $S)) { $shown[($one -replace '^\d+ ', '')] = 1 }
        Start-Sleep -Milliseconds 50
    }
    $r = Complete-TestSshdTool $h 15000
    if ($r.Rc -eq 0 -and $r.Out -match 'native-ran' -and $programs.ContainsKey("cmd") -and -not $shown.Count -and $onDesktop) {
        Ok "$($through.Name): a Windows program in a login with a terminal ran, and no process of the fixture showed a window meanwhile (in its job: $(($programs.Keys | Sort-Object) -join ', '); visible windows of all processes on this desktop: $onDesktop)"
    } else { Bad "window" "exit $($r.Rc); output has native-ran: $($r.Out -match 'native-ran'); in the job: $(($programs.Keys | Sort-Object) -join ', '); windows of the fixture's processes: $(($shown.Keys | Sort-Object) -join ', '); visible windows of all processes: $onDesktop" }

    $open = Complete-TestSshdTool (Start-TestSshdTool $tools.Keygen @("-y", "-P", "pass phrase b1", "-f", ($S.LockedKey -replace '\\', '/')) $S.ListenerEnvironment -OnlyEnvironment)
    $shut = Complete-TestSshdTool (Start-TestSshdTool $tools.Keygen @("-y", "-P", "not it", "-f", ($S.LockedKey -replace '\\', '/')) $S.ListenerEnvironment -OnlyEnvironment)
    if ($open.Rc -eq 0 -and $open.Out -match '^ssh-ed25519 ' -and $shut.Rc -ne 0) { Ok "the second key (host alias test-p) opens with its passphrase and not with another" } else { Bad "locked key" "right: exit $($open.Rc); wrong: exit $($shut.Rc)" }

    $loose = Join-Path $W "loose_config"
    [IO.File]::WriteAllText($loose, "Host $($S.HostAlias)`n  HostName 127.0.0.1`n  Port $($S.Port)`n  User $($S.User)`n")
    foreach ($c in $clients) {
        $said = ""
        try { [void](Test-TestSshConfigIsolation $S $S.HostAlias -Config $loose -Ssh @($c.Path)) } catch { $said = Plain $_.Exception.Message }
        if ($said -match 'refusing: .* would use (identityfile|userknownhostsfile|globalknownhostsfile) ') { Ok "$($c.Name): the probe refuses a config that names no identity and known-hosts files ($($said -replace '^sshd\.ps1: refusing: ', '' -replace [regex]::Escape($c.Path), 'it'))" } else { Bad "$($c.Name) loose config" "not refused: $said" }
    }
    $other = $S.PSObject.Copy()
    $other.ListenerPid = $PID
    $said = ""
    try { [void](Test-TestSshdListener $other) } catch { $said = $_.Exception.Message }
    if ($said -match 'refusing: port ') { Ok "the probe refuses a listening socket that another process owns" } else { Bad "listener owner" "not refused: $said" }
    $other = $S.PSObject.Copy()
    $other.RemoteEnv = [ordered]@{}
    foreach ($k in $S.RemoteEnv.Keys) { $other.RemoteEnv[$k] = $S.RemoteEnv[$k] }
    $other.RemoteEnv.HAETTY_SOCKET = $S.RemoteEnv.HAETTY_SOCKET.Substring(1)
    $said = ""
    try { [void](Test-TestSshdLogin $other $clients[0].Path) } catch { $said = $_.Exception.Message }
    if ($said -match ('refusing: .*' + [regex]::Escape('HAETTY_SOCKET is ''\\.\pipe\'))) { Ok "the probe refuses a login whose HAETTY_SOCKET differs by one backslash from the one set" } else { Bad "login environment" "not refused: $said" }
    $said = ""; $extra = $null
    try { $extra = Start-TestSshd -Dir (Join-Path $W "claude-outside") -RemoteEnv @{ CLAUDE_CONFIG_DIR = (Join-Path $W "not-the-fixture\.claude") } } catch { $said = $_.Exception.Message }
    if ($extra) { [void](Stop-TestSshd $extra) }
    if (-not $extra -and $said -match 'refusing: .*the Claude Code folder a haetty there takes .* is outside the fixture') { Ok "a fixture whose login would give haetty a Claude Code folder outside it (-RemoteEnv CLAUDE_CONFIG_DIR) is refused (RULES #150)" } else { Bad "remote Claude Code folder" "started: $([bool]$extra); $(Plain (($said -split "`r?`n")[0]))" }
    $said = ""
    try { [void](Start-TestSshd -Dir $S.Dir) } catch { $said = $_.Exception.Message }
    if ($said -match 'exists already') { Ok "a fixture folder is not used twice" } else { Bad "second use" "not refused: $said" }
    $spaced = Join-Path $W "with space"
    $said = ""; $extra = $null
    try { $extra = Start-TestSshd -Dir (Join-Path $spaced "s") } catch { $said = $_.Exception.Message }
    if ($extra) { [void](Stop-TestSshd $extra) }
    if (-not $extra -and $said -match 'refusing: .* has a space in its path' -and -not (Test-Path -LiteralPath $spaced)) { Ok "a fixture folder with a space in its path is refused before anything is made (sshd_config and ssh_config would end the path at the space)" } else { Bad "space" "started: $([bool]$extra); something was made: $(Test-Path -LiteralPath $spaced); $(Plain (($said -split "`r?`n")[0]))" }

    if ($Exe) {
        $Exe = (Resolve-Path -LiteralPath $Exe).ProviderPath
        Copy-Item -LiteralPath $Exe (Join-Path $S.RemoteBin "haetty.exe")
        $through = $clients[0]
        $r = Invoke-TestSsh $S $through.Path @($S.HostAlias, "command -v haetty; haetty --version; haetty status --json")
        $o = @($r.Out -split "`r?`n" | Where-Object { $_ })
        if ($r.Rc -eq 0 -and $o.Count -ge 3 -and $o[0] -eq "$(ConvertTo-TestSshdPosix $S.RemoteBin)/haetty" -and $o[1] -match 'instance dev' -and $o[2] -match '"daemon_pid":null') {
            Ok "$($through.Name): haetty.exe in rhome\bin is a command's ``haetty``: $($o[1]); status --json: no daemon"
        } else { Bad "remote haetty" "exit $($r.Rc), '$(Plain ($o -join ' / '))', $(Last-Line $r.Err)" }
        $r = Invoke-TestSsh $S $through.Path @($S.HostAlias, "`$SHELL -lc 'command -v haetty; haetty --version'") -TimeoutMs 60000
        $o = @($r.Out -split "`r?`n" | Where-Object { $_ })
        if ($r.Rc -eq 0 -and $o.Count -ge 2 -and $o[0] -eq "$(ConvertTo-TestSshdPosix $S.RemoteBin)/haetty" -and $o[1] -match 'instance dev') { Ok "$($through.Name): and a login shell's ``haetty``" } else { Bad "remote haetty (login shell)" "exit $($r.Rc), '$(Plain ($o -join ' / '))', $(Last-Line $r.Err)" }
    }

    $n = 0
    foreach ($c in $clients) {
        $n++
        $marker = Join-Path $S.RemoteEnv.TEMP "up-$n"
        $h = Start-TestSsh $S $c.Path @($S.HostAlias, "touch $(ConvertTo-TestSshdPosix $marker); sleep 300")
        [void](Wait-For { (Test-Path -LiteralPath $marker) -and @(Get-TestSshdConnection $S).Count -eq 1 } 20000)
        $conn = @(Get-TestSshdConnection $S)
        $seen += $conn
        if ($conn.Count -eq 1 -and $n -eq 1) {
            $parent = (Get-CimInstance Win32_Process -Filter "ProcessId=$($conn[0].Id)").ParentProcessId
            $is = if ($parent -eq $S.ListenerPid) { "the listener" } elseif (Get-Process -Id $parent -ErrorAction SilentlyContinue) { "another running process" } else { "no running process (MSYS replaced the forked one on exec)" }
            Write-Host "INFO the connection's sshd.exe (pid $($conn[0].Id)) names the Windows parent PID ${parent}: $is; the fixture finds it in its job, not by its parent"
        }
        $dropped = if ($conn.Count -eq 1) { Stop-TestSshdConnection $S } else { 0 }
        $r = Complete-TestSshdTool $h 15000
        if ($dropped -eq 1 -and $r.Rc -eq 255) { Ok "$($c.Name): the drop (the connection's sshd.exe, pid $($conn[0].Id), ended by PID and start time): ssh ends with 255 ($(Last-Line $r.Err))" } else { Bad "$($c.Name) drop" "connections $($conn.Count), dropped $dropped, exit $($r.Rc), timed out $($r.TimedOut), $(Last-Line $r.Err)" }
        $still = $null
        try { $still = Test-TestSshdListener $S } catch { $still = $null }
        $r = Invoke-TestSsh $S $c.Path @($S.HostAlias, "echo again")
        if ($still -and $r.Rc -eq 0 -and $r.Out.Trim() -eq "again") { Ok "$($c.Name): the listener stayed, the next connection works" } else { Bad "$($c.Name) after the drop" "listener: $still; exit $($r.Rc), $(Last-Line $r.Err)" }
    }
    $rest = @(Get-TestSshdProcesses $S | Where-Object { $_.Id -ne $S.ListenerPid })
    Write-Host "INFO after the drops, still in the fixture's job besides the listener: $(if ($rest.Count) { ($rest | ForEach-Object { "$($_.Name) $($_.Id)" }) -join ', ' } else { 'nothing' }) (a dropped command without a terminal runs on until Stop-TestSshd)"
    $seen += $rest

    $through = $clients[0]
    $marker = Join-Path $S.RemoteEnv.TEMP "up-listener"
    $h = Start-TestSsh $S $through.Path @($S.HostAlias, "touch $(ConvertTo-TestSshdPosix $marker); sleep 300")
    [void](Wait-For { (Test-Path -LiteralPath $marker) -and @(Get-TestSshdConnection $S).Count -eq 1 } 20000)
    $conn = @(Get-TestSshdConnection $S)
    $seen += $conn
    $old = $S.ListenerPid
    Stop-TestSshdListener $S
    $listening = @(Get-NetTCPConnection -LocalPort $S.Port -State Listen -ErrorAction SilentlyContinue)
    if (-not $listening.Count -and $conn.Count -eq 1 -and (Alive $conn[0]) -and -not $h.Process.HasExited) { Ok "the listener ended by PID and start time: nothing listens on $($S.Port); the connection that was up stays" } else { Bad "listener stop" "listening $($listening.Count), connections $($conn.Count), ssh ended $($h.Process.HasExited)" }
    $r = Invoke-TestSsh $S $through.Path @($S.HostAlias, "echo never")
    if ($r.Rc -eq 255 -and -not $r.Out.Trim()) { Ok "$($through.Name): a connection to the stopped listener is refused: 255 ($(Last-Line $r.Err))" } else { Bad "refused" "exit $($r.Rc), '$($r.Out.Trim())', $(Last-Line $r.Err)" }
    $back = Restart-TestSshdListener $S
    $seen += [pscustomobject]@{ Id = $S.ListenerPid; Start = $S.ListenerStart }
    $r = Invoke-TestSsh $S $through.Path @($S.HostAlias, "echo back")
    if ($S.ListenerPid -and $S.ListenerPid -ne $old -and $r.Rc -eq 0 -and $r.Out.Trim() -eq "back") { Ok "the listener is back on the same port (pid $($S.ListenerPid)): $back; a new connection works" } else { Bad "listener restart" "pid $($S.ListenerPid) (was $old), exit $($r.Rc), $(Last-Line $r.Err)" }
    $dropped = Stop-TestSshdConnection $S
    $r = Complete-TestSshdTool $h 15000
    if ($dropped -eq 1 -and $r.Rc -eq 255) { Ok "the connection from before the restart, dropped now: 255" } else { Bad "drop after the restart" "dropped $dropped, exit $($r.Rc), $(Last-Line $r.Err)" }

    $inJob = @(Get-TestSshdProcesses $S)
    $seen += $inJob
    $port = $S.Port
    $left = @(Stop-TestSshd $S)
    $alive = @($seen | Where-Object { Alive $_ })
    $listening = @(Get-NetTCPConnection -LocalPort $port -State Listen -ErrorAction SilentlyContinue)
    if (-not $left.Count -and -not $alive.Count -and -not $listening.Count) { Ok "Stop-TestSshd: the fixture's job is empty ($($inJob.Count) processes were in it), none of the $(@($seen | ForEach-Object { $_.Id } | Sort-Object -Unique).Count) processes seen during the run is alive (PID and start time), nothing listens on $port" } else { Bad "stop" "left in the job: $($left -join ' '); alive: $(($alive | ForEach-Object { $_.Id }) -join ' '); listening: $($listening.Count)" }

    $note = Join-Path $W "orphan.txt"
    $child = Join-Path $W "orphan.ps1"
    $lines = ". '$(Join-Path $PSScriptRoot "..\..\test-guard.ps1")'", ". '$(Join-Path $PSScriptRoot "sshd.ps1")'",
        '[void](Initialize-HaettyGuard -Name HAETTY_TEST_TMP)', 'Set-HaettyClaudeGuard',
        "`$O = Start-TestSshd -Dir '$(Join-Path $W "o")' -GitRoot '$GitRoot'",
        "[IO.File]::WriteAllText('$note', `"`$(`$O.ListenerPid) `$(`$O.ListenerStart.ToString('o')) `$(`$O.Port)`")", 'Start-Sleep 120'
    [IO.File]::WriteAllText($child, ($lines -join "`n") + "`n")
    $h = Start-TestSshdTool (Get-Process -Id $PID).Path @("-NoProfile", "-ExecutionPolicy", "Bypass", "-File", $child)
    [void](Wait-For { (Test-Path -LiteralPath $note) -or $h.Process.HasExited } 90000)
    if (Test-Path -LiteralPath $note) {
        $told = (Get-Content -LiteralPath $note -Raw).Trim() -split ' '
        $orphan = [pscustomobject]@{ Id = [int]$told[0]; Start = [datetime]$told[1] }
        $was = Alive $orphan
        $h.Process.Kill()
        [void]$h.Process.WaitForExit(10000)
        $gone = Wait-For { -not (Alive $orphan) -and -not @(Get-NetTCPConnection -LocalPort ([int]$told[2]) -State Listen -ErrorAction SilentlyContinue).Count } 10000
        if ($was -and $gone) { Ok "a PowerShell that started a fixture and was ended without Stop-TestSshd: the fixture's job ended its listener (pid $($orphan.Id)), nothing listens on $($told[2])" } else { Bad "orphan" "the listener was alive before: $was; gone after: $gone" }
    } else {
        $r = Complete-TestSshdTool $h 1000
        Bad "orphan" "the second PowerShell started no fixture: $(Last-Line $r.Err) $(Last-Line $r.Out)"
    }
} catch {
    Bad "script error" "$($_.InvocationInfo.ScriptName):$($_.InvocationInfo.ScriptLineNumber): $(Plain $_.Exception.Message)"
    if ($S) { Write-Host "INFO the end of sshd.log: $(Plain ((Get-Content -LiteralPath $S.Log -Tail 6 -ErrorAction SilentlyContinue) -join ' | '))" }
} finally {
    if ($S) { [void](Stop-TestSshd $S) }
}
Write-Host "TOTAL test-sshd.ps1: $(Get-HaettyPassed) passed, $(Get-HaettyFailed) failed"
Complete-HaettyRun (Get-HaettyFailed)
exit (Get-HaettyFailed)
