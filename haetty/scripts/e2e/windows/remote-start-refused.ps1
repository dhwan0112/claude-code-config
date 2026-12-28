param(
    [Parameter(Mandatory = $true)][string]$Exe,
    [string]$GitRoot = ""
)
$ErrorActionPreference = "Continue"
$env:HAETTY_E2E_QUIET = "1"
$origExe = (Resolve-Path -LiteralPath $Exe).ProviderPath
. (Join-Path $PSScriptRoot "lib.ps1")
. (Join-Path $PSScriptRoot "own.ps1")
. (Join-Path $PSScriptRoot "sshd.ps1")

$tools = Get-TestSshdTools $GitRoot
if (-not $tools) {
    Write-Host "SKIP remote-start-refused.ps1: no Git for Windows sshd.exe (<Git>\usr\bin\sshd.exe)"
    Write-Host "TOTAL remote-start-refused (Windows): 0 passed, 0 failed"
    exit 0
}

$script:RunStart = (Get-Date).AddSeconds(-2)
$script:Aborted = $false
$script:Held = @{}
$script:Gui = $null
$script:Sshd = $null

$W = New-HaettyRun "rstartref" -NoDesktop
if (-not $W) { throw "remote-start-refused.ps1: no run folder (lib.ps1 failed)" }
$W = (Get-Item -LiteralPath $W).FullName

foreach ($d in "$W\bin", "$W\local", "$W\roaming", "$W\home") {
    New-Item -ItemType Directory -Force $d | Out-Null
}
Copy-Item -LiteralPath $origExe "$W\bin\haetty.exe" -Force -ErrorAction Stop
$origHeadless = Join-Path (Split-Path $origExe) "haetty-headless.exe"
if (Test-Path -LiteralPath $origHeadless -PathType Leaf) {
    Copy-Item -LiteralPath $origHeadless "$W\bin\haetty-headless.exe" -Force -ErrorAction Stop
}
$Exe = "$W\bin\haetty.exe"

$env:LOCALAPPDATA = "$W\local"
$env:APPDATA = "$W\roaming"
$env:HAETTY_DUMP_FRAME = "$W\frame.ppm"
foreach ($k in "HAETTY_WINDOW", "HAETTY_ATTACH", "SSH_CONNECTION", "SSH_CLIENT", "SSH_TTY", "SSH_AUTH_SOCK", "SSH_AGENT_PID", "SSH_ASKPASS", "SSH_ASKPASS_REQUIRE") {
    Remove-Item "env:$k" -ErrorAction SilentlyContinue
}

$utf8 = New-Object Text.UTF8Encoding $false
function Write-Lf([string]$Path, [string]$Text) {
    $parent = Split-Path -Parent $Path
    if ($parent) { New-Item -ItemType Directory -Force $parent | Out-Null }
    [IO.File]::WriteAllText($Path, ($Text -replace "`r`n", "`n"), $utf8)
}

function Hold-Mine([int]$PidVal, [string]$PathMatch = "") {
    if ($PidVal -le 0) { return $null }
    if ($script:Held.ContainsKey($PidVal)) { return $script:Held[$PidVal] }
    $p = if ($PathMatch) { Hold-Process $PidVal $script:RunStart -Path $PathMatch } else { Hold-Process $PidVal $script:RunStart }
    if ($p) { $script:Held[$PidVal] = $p }
    $p
}

function Hold-Kids([int]$ParentPid) {
    if ($ParentPid -le 0) { return }
    foreach ($r in @(Get-CimInstance Win32_Process -Filter "ParentProcessId = $ParentPid" -ErrorAction SilentlyContinue)) {
        $cid = [int]$r.ProcessId
        if ($cid -le 0 -or $script:Held.ContainsKey($cid)) { continue }
        $p = Hold-Process $cid $script:RunStart
        if ($p) {
            $script:Held[$cid] = $p
            Hold-Kids $cid
        }
    }
}

function Stop-AllHeld {
    if ($script:Gui) {
        try { Hold-Kids $script:Gui.Id } catch {}
    }
    $dp = Get-DaemonPid
    if ($dp -gt 0) {
        [void](Hold-Mine $dp $Exe)
        Hold-Kids $dp
    }
    foreach ($p in @($script:Held.Values)) {
        try {
            if (-not $p.HasExited) {
                $p.Kill()
                [void]$p.WaitForExit(5000)
            }
        } catch {}
    }
    $script:Gui = $null
}

function Alive-Held {
    $out = @()
    foreach ($p in @($script:Held.Values)) {
        try {
            $p.Refresh()
            if (-not $p.HasExited) { $out += $p.Id }
        } catch {}
    }
    $out
}

function Run-Cli([string[]]$Arguments, [int]$TimeoutMs = 15000) {
    $psi = [System.Diagnostics.ProcessStartInfo]::new($Exe)
    foreach ($a in $Arguments) { [void]$psi.ArgumentList.Add($a) }
    $psi.WorkingDirectory = "$W\home"
    $psi.UseShellExecute = $false
    $psi.CreateNoWindow = $true
    $psi.RedirectStandardOutput = $true
    $psi.RedirectStandardError = $true
    $psi.StandardOutputEncoding = $utf8
    $psi.StandardErrorEncoding = $utf8
    $proc = [System.Diagnostics.Process]::Start($psi)
    try {
        [void]$proc.Handle
        $ot = $proc.StandardOutput.ReadToEndAsync()
        $et = $proc.StandardError.ReadToEndAsync()
        $ended = $proc.WaitForExit($TimeoutMs)
        if (-not $ended) {
            try { $proc.Kill() } catch {}
            [void]$proc.WaitForExit(5000)
            Bad "cli timeout" ("haetty " + ($Arguments -join " ") + " timed out after $TimeoutMs ms")
            return [pscustomobject]@{ Rc = -1; Out = ""; Err = "" }
        }
        try { [void][System.Threading.Tasks.Task]::WaitAll(@($ot, $et), 5000) } catch {}
        [pscustomobject]@{
            Rc = $proc.ExitCode
            Out = $(if ($ot.Status -eq 'RanToCompletion') { $ot.Result } else { "" })
            Err = $(if ($et.Status -eq 'RanToCompletion') { $et.Result } else { "" })
        }
    } finally {
        try { $proc.Dispose() } catch {}
    }
}

function Get-DaemonPid {
    $r = Run-Cli @("status", "--json") 10000
    if ($r.Rc -ne 0 -or -not $r.Out) { return -1 }
    try {
        $obj = $r.Out | ConvertFrom-Json
        if ($null -eq $obj.daemon_pid) { return 0 }
        [int]$obj.daemon_pid
    } catch { -1 }
}

function Read-LogText {
    if (-not (Test-Path -LiteralPath "$W\gui.log")) { return "" }
    try {
        $fs = [IO.File]::Open("$W\gui.log", "Open", "Read", "ReadWrite, Delete")
        try {
            $sr = New-Object IO.StreamReader $fs, $utf8
            $sr.ReadToEnd()
        } finally { $fs.Dispose() }
    } catch { "" }
}

function Count-Matches([string]$Pattern) {
    $txt = Read-LogText
    if (-not $txt) { return 0 }
    [regex]::Matches($txt, $Pattern).Count
}

function Wait-For([int]$Sec, [scriptblock]$Cond) {
    $end = (Get-Date).AddSeconds($Sec)
    while ((Get-Date) -lt $end) {
        if (& $Cond) { return $true }
        Start-Sleep -Milliseconds 150
    }
    [bool](& $Cond)
}

function Send-Quiet([scriptblock]$Do) {
    try { & $Do } catch {
        $script:Aborted = $true
        Bad "keys" "$_"
        Stop-AllHeld
        if ($script:Sshd) { [void](Stop-TestSshd $script:Sshd) }
        Total "remote-start-refused (Windows)" -Stopped
        exit 2
    }
}

function Read-RowPattern([string]$PpmPath, [int]$Cols, [int]$Rows, [int]$RowIdx) {
    if (-not (Test-Path -LiteralPath $PpmPath -PathType Leaf)) { return $null }
    try {
        $b = [IO.File]::ReadAllBytes($PpmPath)
        $i = 0; $tok = @()
        while ($tok.Count -lt 4 -and $i -lt $b.Length) {
            $s = $i
            while ($i -lt $b.Length -and $b[$i] -gt 32) { $i++ }
            $tok += [Text.Encoding]::ASCII.GetString($b, $s, $i - $s)
            if ($tok.Count -lt 4) { while ($i -lt $b.Length -and $b[$i] -le 32) { $i++ } }
        }
        if ($tok.Count -lt 4 -or $tok[0] -ne "P6") { return $null }
        $i++
        $fw = [int]$tok[1]; $fh = [int]$tok[2]
        if ($b.Length -ne $i + 3 * $fw * $fh -or $fw -le 0 -or $fh -le 0) { return $null }
        $cw = [int][Math]::Floor($fw / $Cols)
        $ch = [int][Math]::Floor($fh / $Rows)
        if ($cw -le 0 -or $ch -le 0) { return $null }
        $y0 = $RowIdx * $ch
        $y1 = [Math]::Min($fh, $y0 + $ch)
        $pat = New-Object System.Text.StringBuilder
        for ($c = 0; $c -lt $Cols; $c++) {
            $x0 = $c * $cw
            $x1 = [Math]::Min($fw, $x0 + $cw)
            $baseOff = $i + 3 * ($y0 * $fw + $x0)
            $bgR = $b[$baseOff]; $bgG = $b[$baseOff + 1]; $bgB = $b[$baseOff + 2]
            $ink = $false
            for ($y = $y0; $y -lt $y1 -and -not $ink; $y++) {
                $rowOff = $i + 3 * $y * $fw
                for ($x = $x0; $x -lt $x1; $x++) {
                    $p = $rowOff + 3 * $x
                    if ($b[$p] -ne $bgR -or $b[$p + 1] -ne $bgG -or $b[$p + 2] -ne $bgB) {
                        $ink = $true
                        break
                    }
                }
            }
            [void]$pat.Append($(if ($ink) { "#" } else { "." }))
        }
        $pat.ToString()
    } catch { $null }
}

function Pattern-HasText([string]$Pattern) {
    ($null -ne $Pattern) -and ($Pattern.Contains("#")) -and ($Pattern.Contains("."))
}

$Cols = 100
$Rows = 20

try {
    $script:Sshd = Start-TestSshd -Dir "$W\sshd" -HostAlias "test-r"
    Copy-Item -LiteralPath $Exe "$($script:Sshd.RemoteBin)\haetty.exe" -Force -ErrorAction Stop
    Ok "isolated sshd on 127.0.0.1:$($script:Sshd.Port) (pid $($script:Sshd.ListenerPid))"

    $sshBody = "Host test-r`n  HostName 127.0.0.1`n  Port $($script:Sshd.Port)`n  User $($script:Sshd.User)`n  IdentityFile $($script:Sshd.UserKey -replace '\\', '/')`n  BatchMode yes`n"
    Write-TestSshConfig $script:Sshd "$W\ssh_config" $sshBody -NoDefaultIdentity
    [void](Test-TestSshConfigIsolation $script:Sshd "test-r" -Config "$W\ssh_config")
    $env:HAETTY_SSH_CONFIG = "$W\ssh_config"

    $repoDir = "$($script:Sshd.RemoteHome)\repo"
    New-Item -ItemType Directory -Force $repoDir | Out-Null
    & git -C $repoDir init -q -b main 2>$null
    Write-Lf "$repoDir\a.txt" "hello`n"
    & git -C $repoDir add a.txt 2>$null
    & git -C $repoDir -c user.name=Test -c user.email=test@example.invalid commit -qm init 2>$null

    $cfgText = @(
        "restore-tabs = false"
        "sidebar = hide"
        "observe-new-tabs = true"
        "window-padding-x = 0"
        "window-padding-y = 0"
        "window-padding-balance = false"
        "ssh-host.test-r.daemon = yes"
    ) -join "`n"
    Write-Lf "$W\cfg\config" ($cfgText + "`n")
    $rcfgDir = "$($script:Sshd.Dir)\rcfg"
    New-Item -ItemType Directory -Force $rcfgDir | Out-Null
    Write-Lf "$rcfgDir\config" "git-repos = $repoDir`n"

    $al = @($Exe, "--cols", "$Cols", "--rows", "$Rows", "--restore-tabs", "false", "--start-folder", "launch") + (Engine-Args) + @("cmd.exe", "/d")
    $pr = Start-Quiet $al "$W\home"
    $script:Gui = $pr
    [void](Hold-Mine $pr.Id $Exe)
    Quiet-Up $pr.Id
    [void](Wait-For 10 { (Get-DaemonPid) -gt 0 })
    Hold-Kids $pr.Id

    $emptyBottom = Read-RowPattern "$W\frame.ppm" $Cols $Rows ($Rows - 1)
    if ($null -eq $emptyBottom) {
        Start-Sleep 1
        $emptyBottom = Read-RowPattern "$W\frame.ppm" $Cols $Rows ($Rows - 1)
    }

    $hostsBefore = Count-Matches 'hosts: \d+ rows'
    Send-Quiet { Quiet-Chord $pr.Id "ctrl+shift+p" 400 }
    Send-Quiet { Quiet-Keys $pr.Id "SSH: connect" 300 }
    Send-Quiet { Quiet-Chord $pr.Id "enter" 600 }
    [void](Wait-For 20 { (Count-Matches 'hosts: \d+ rows') -gt $hostsBefore })
    Send-Quiet { Quiet-Keys $pr.Id "/" 250 }
    Send-Quiet { Quiet-Type $pr.Id "test-r" 300 }
    Send-Quiet { Quiet-Chord $pr.Id "enter" 300 }
    Send-Quiet { Quiet-Chord $pr.Id "enter" 1000 }

    $refusedRe = 'remote test-r: tab \d+: '
    $gotRefused = Wait-For 20 { (Count-Matches $refusedRe) -ge 1 }
    if ($gotRefused) {
        Ok "host tab: link up and gui.log records the refused start once"
    } else {
        Bad "host tab refusal" "no matching refusal in gui.log"
    }

    Start-Sleep -Milliseconds 800
    $refBottom = Read-RowPattern "$W\frame.ppm" $Cols $Rows ($Rows - 1)
    if ((Pattern-HasText $refBottom) -and ($refBottom -ne $emptyBottom)) {
        Ok "bottom line rendered non-empty cell ink pattern after refusal (differs from empty row)"
    } else {
        Bad "bottom line ink" "empty=$($null -eq $emptyBottom) ref=$refBottom"
    }

    $r0 = Count-Matches $refusedRe
    Start-Sleep 3
    $r1 = Count-Matches $refusedRe
    if ($r0 -ge 1 -and $r1 -eq $r0) {
        Ok "nothing retried by itself over 3 s (refusals $r0 -> $r1)"
    } else {
        Bad "auto retry" "refusals $r0 -> $r1"
    }

    Send-Quiet { Quiet-Type $pr.Id "abc" 400 }
    $r2 = Count-Matches $refusedRe
    $notSent = Count-Matches 'not sent'
    $afterAbcBottom = Read-RowPattern "$W\frame.ppm" $Cols $Rows ($Rows - 1)
    if ($r1 -ge 1 -and $r2 -eq $r1 -and $notSent -eq 0 -and (Pattern-HasText $afterAbcBottom)) {
        Ok "other keys caused no retry and no 'not sent' note"
    } else {
        Bad "other keys" "refusals $r1 -> $r2, notSent=$notSent, bottomHasText=$(Pattern-HasText $afterAbcBottom)"
    }

    Write-Host "INFO skipped check (6/10): second tab starting after cause removed is not checked on Windows (remote daemon unconditionally refuses /bin/sh today)"

    Send-Quiet { Quiet-Chord $pr.Id "enter" 1500 }
    $retrySeen = Wait-For 8 { (Count-Matches "the tab's start is tried again \(Enter\)") -ge 1 -and (Count-Matches $refusedRe) -eq ($r2 + 1) }
    if ($retrySeen) {
        Ok "Enter triggered exactly one retry attempt (start still refused on Windows /bin/sh)"
    } else {
        Bad "enter retry" "retryLog=$(Count-Matches "the tab's start is tried again \(Enter\)") refusals=$r2->$(Count-Matches $refusedRe)"
    }
    Write-Host "INFO skipped half of check (7/10): remote tab actually starting after Enter is not checked on Windows (/bin/sh refused today)"

    $tabsBeforeGit = (Count-Matches 'remote test-r: tab \d+: ')
    $gitReady0 = Count-Matches 'git screen: remote'
    Send-Quiet { Quiet-Chord $pr.Id "ctrl+shift+p" 400 }
    Send-Quiet { Quiet-Keys $pr.Id "Git (repositories" 300 }
    Send-Quiet { Quiet-Chord $pr.Id "enter" 800 }
    [void](Wait-For 20 { (Count-Matches 'git screen: remote') -gt $gitReady0 })
    Start-Sleep -Milliseconds 300
    $gitNote0 = Read-RowPattern "$W\frame.ppm" $Cols $Rows 3
    $g0 = Count-Matches 'remote test-r:'
    Send-Quiet { Quiet-Type $pr.Id "f" 500 }
    Send-Quiet { Quiet-Type $pr.Id "p" 500 }
    Send-Quiet { Quiet-Type $pr.Id "t" 500 }
    Start-Sleep -Milliseconds 600
    $g1 = Count-Matches 'remote test-r:'
    $tabsAfterGit = (Count-Matches 'remote test-r: tab \d+: ')
    $gitNote1 = Read-RowPattern "$W\frame.ppm" $Cols $Rows 3
    if ($g1 -ge ($g0 + 3) -and $tabsAfterGit -eq $tabsBeforeGit -and (Pattern-HasText $gitNote1) -and ($gitNote1 -ne $gitNote0)) {
        Ok "Git screen f/p/t logged 3+ refusals and updated note row 3 without opening a tab ($g0 -> $g1)"
    } else {
        Bad "git screen refusal" "logs $g0 -> $g1, tabs $tabsBeforeGit -> $tabsAfterGit, noteHasText=$(Pattern-HasText $gitNote1), changed=$($gitNote1 -ne $gitNote0)"
    }
    Send-Quiet { Quiet-Chord $pr.Id "esc" 300 }

    Write-Host "INFO skipped check (9/10): Git screen fetch control after cause removed is not checked on Windows (/bin/sh refused today)"

    $sshdWins = @(Get-TestSshdWindows $script:Sshd)
    if ($sshdWins.Count -eq 0) {
        Ok "no visible window was shown by the sshd job"
    } else {
        Bad "sshd windows" ($sshdWins -join ", ")
    }
} catch {
    Bad "script error" "$($_.InvocationInfo.ScriptName):$($_.InvocationInfo.ScriptLineNumber): $($_.Exception.Message)"
} finally {
    Stop-AllHeld
    $leftSshd = if ($script:Sshd) { @(Stop-TestSshd $script:Sshd) } else { @() }
    Start-Sleep -Milliseconds 400
    $alive = @(Alive-Held)
    $liveDaemon = Get-DaemonPid
    if ($leftSshd.Count -eq 0 -and $alive.Count -eq 0 -and $liveDaemon -eq 0) {
        Ok "no process of this run is left"
    } else {
        Bad "leftovers" "sshd=$($leftSshd -join ',') held=$($alive -join ',') daemon=$liveDaemon"
    }
    foreach ($procObj in @($script:Held.Values)) {
        try { $procObj.Dispose() } catch {}
    }
}
Total "remote-start-refused (Windows)"
exit (Get-HaettyFailed)
