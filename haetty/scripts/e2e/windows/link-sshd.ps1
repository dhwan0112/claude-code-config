param([string]$GitRoot = "")
$ErrorActionPreference = "Continue"
. (Join-Path $PSScriptRoot "..\..\test-guard.ps1")
. (Join-Path $PSScriptRoot "sshd.ps1")
$env:HAETTY_TEST_TMP = Get-HaettyTestBase
$run = Initialize-HaettyGuard -Name HAETTY_TEST_TMP
Set-HaettyClaudeGuard
. (Join-Path $PSScriptRoot "count.ps1")
function Plain([string]$Text) {
    $t = $Text -replace [regex]::Escape($env:HAETTY_REAL_HOME), '%USERPROFILE%'
    foreach ($n in $env:USERNAME, $env:COMPUTERNAME) { if ($n) { $t = $t -replace "(?i)\b$([regex]::Escape($n))\b", '<name>' } }
    $t
}
function Finish { Write-Host "TOTAL link-sshd.ps1: $(Get-HaettyPassed) passed, $(Get-HaettyFailed) failed"; Complete-HaettyRun (Get-HaettyFailed); exit (Get-HaettyFailed) }

$tools = Get-TestSshdTools $GitRoot
if (-not $tools) { Write-Host "SKIP link-sshd.ps1: no Git for Windows sshd.exe (<Git>\usr\bin\sshd.exe)"; Finish }
if (-not $tools.WindowsSsh) { Write-Host "SKIP link-sshd.ps1: no Windows ssh.exe ($env:SystemRoot\System32\OpenSSH\ssh.exe)"; Finish }
$W = Join-Path $run "link-sshd"; Assert-HaettyPath $W
New-Item -ItemType Directory -Force $W | Out-Null
$passphrase = "pw " + [IO.Path]::GetRandomFileName().Replace('.', '')
$S = $null
try {
    $S = Start-TestSshd -Dir (Join-Path $W "s") -Passphrase $passphrase -AskHostKey -GitRoot $GitRoot
    foreach ($l in $S.Evidence) { Write-Host "INFO $(Plain $l)" }
    $second = Join-Path $S.Dir "ssh_config_second"; $secondKnown = Join-Path $S.Dir "known_hosts_second"
    [IO.File]::WriteAllText($secondKnown, "")
    $locked = "Host test-p`n  HostName 127.0.0.1`n  Port $($S.Port)`n  User $($S.User)`n  IdentityFile $($S.LockedKey -replace '\\', '/')`n  BatchMode no`n"
    Write-TestSshConfig $S $second $locked -NoDefaultIdentity -KnownHosts $secondKnown -HostKeyChecking ask
    foreach ($l in @(Test-TestSshConfigIsolation $S "test-p" -Config $second)) { Write-Host "INFO $(Plain $l)" }
    $version = (Complete-TestSshdTool (Start-TestSshdTool $tools.WindowsSsh @("-V"))).Err.Trim()
    Ok "the test sshd is up on 127.0.0.1:$($S.Port) with two empty known_hosts files and a locked key, and its probe passed; the link's ssh: $($tools.WindowsSsh) ($version)"
    $before = (Get-TestSshdListening $S.Log $S.Port).Text.Length
    Write-Host "NAMED ssh $($tools.WindowsSsh)"
    Write-Host "NAMED host test-p"
    Write-Host "NAMED passphrase $passphrase"
    Write-Host "NAMED config $($S.Config)"
    Write-Host "NAMED config $second"
    Write-Host "READY"
    $told = [Console]::In.ReadLineAsync()
    $line = if ($told.Wait(600000)) { $told.Result } else { $null }
    if ($line -match '^(\d+) (\d+)$') {
        $log = (Get-TestSshdListening $S.Log $S.Port).Text.Substring($before)
        $connections = [regex]::Matches($log, 'Connection from 127\.0\.0\.1 ').Count
        $logins = [regex]::Matches($log, 'Accepted publickey for ').Count
        if ($connections -eq [int]$Matches[1] -and $logins -eq [int]$Matches[2]) { Ok "the sshd saw $connections connections, one for each attempt and none by itself, and $logins logins, one for each right passphrase" }
        else { Bad "the sshd's log" "$connections connections and $logins logins ($($Matches[1]) and $($Matches[2]) made)" }
        foreach ($knownFile in $S.KnownHosts, $secondKnown) {
            $known = (Get-Content -LiteralPath $knownFile -Raw -ErrorAction SilentlyContinue) + ""
            if ($known -match '^\[127\.0\.0\.1\]:\d+ ') { Ok "$(Split-Path -Leaf $knownFile) in the fixture's folder holds the host's key after the typed yes" } else { Bad "$(Split-Path -Leaf $knownFile)" "$($known.Length) bytes" }
        }
    } else { Bad "the test" "it ended or stayed silent without saying what it made" }
} catch {
    Bad "script error" "$($_.InvocationInfo.ScriptName):$($_.InvocationInfo.ScriptLineNumber): $(Plain $_.Exception.Message)"
} finally {
    if ($S) {
        $left = @(Stop-TestSshd $S)
        if ($left.Count -eq 0) { Ok "Stop-TestSshd: nothing of the fixture is left running" } else { Bad "leftovers" "$($left -join ' ')" }
    }
}
Finish
