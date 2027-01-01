param([Parameter(Mandatory = $true)][string]$Exe, [string]$GitRoot = "")
$ErrorActionPreference = "Continue"
. (Join-Path $PSScriptRoot "..\..\test-guard.ps1")
. (Join-Path $PSScriptRoot "sshd.ps1")
$Exe = (Resolve-Path -LiteralPath $Exe).ProviderPath
$env:HAETTY_E2E_QUIET = "1"
. (Join-Path $PSScriptRoot "lib.ps1")
. (Join-Path $PSScriptRoot "kit.ps1")
Require-Idle
$script:RealNames = @($env:USERNAME, $env:COMPUTERNAME)
function Plain([string]$Text) {
    $t = $Text -replace [regex]::Escape($env:HAETTY_REAL_HOME), '%USERPROFILE%' -replace [regex]::Escape(($env:HAETTY_REAL_HOME -replace '\\', '/')), '%USERPROFILE%'
    foreach ($n in $script:RealNames) { if ($n) { $t = $t -replace "(?i)\b$([regex]::Escape($n))\b", '<name>' } }
    $t
}
$tools = Get-TestSshdTools $GitRoot
if (-not $tools) { Write-Host "SKIP fleet.ps1: no Git for Windows sshd.exe (<Git>\usr\bin\sshd.exe)"; Write-Host "TOTAL fleet (Windows): 0 passed, 0 failed"; exit 0 }
$ssh = if ($tools.WindowsSsh) { $tools.WindowsSsh } else { $tools.GitSsh }
$run = Initialize-HaettyGuard -Name HAETTY_TEST_TMP
Set-HaettyClaudeGuard
$W = Join-Path $run "fleetrun"; Assert-HaettyPath $W
foreach ($d in $W, "$W\state\tabs", "$W\cfg", "$W\claude", "$W\home\local", "$W\home\roaming", "$W\pf") { New-Item -ItemType Directory -Force $d | Out-Null }

function Add-CmdHost {
    $key = "$($S.Dir)\k\win"
    $r = Complete-TestSshdTool (Start-TestSshdTool $tools.Keygen @("-q", "-t", "ed25519", "-N", "", "-C", "test-win", "-f", ($key -replace '\\', '/')) $S.ListenerEnvironment -OnlyEnvironment)
    if ($r.Rc -ne 0) { throw "ssh-keygen: $($r.Err.Trim())" }
    Protect-TestSshFile $key
    $login = "$($S.Dir)\cmdlogin.sh"
    $text = 'f="$HOME/cmdlogin-$$.cmd"' + "`n" + 'printf ''@%s\r\n'' "$SSH_ORIGINAL_COMMAND" > "$f"' + "`n" + 'exec cmd.exe //d //c "$(cygpath -w "$f")"' + "`n"
    [IO.File]::WriteAllText($login, $text)
    $pub = (Get-Content -LiteralPath "$key.pub" -Raw).Trim()
    [IO.File]::AppendAllText($S.AuthorizedKeys, "command=""sh $(ConvertTo-TestSshdPosix $login)"",no-pty,no-port-forwarding $pub`n")
    $script:Config = "$W\ssh_config"
    Write-TestSshConfig $S $script:Config "Host test-w`n  HostName 127.0.0.1`n  Port $($S.Port)`n  User $($S.User)`n  IdentityFile $($key -replace '\\', '/')`n  BatchMode yes`n" -NoDefaultIdentity
    foreach ($l in (Test-TestSshConfigIsolation $S "test-w" -Config $script:Config)) { Write-Host "INFO $(Plain $l)" }
    $r = Invoke-TestSsh $S $ssh @("-T", "test-w", "echo cmd-login=%COMSPEC%") -Config $script:Config
    if ($r.Rc -ne 0 -or $r.Out -notmatch 'cmd-login=\S*cmd\.exe') { throw "test-w's login does not run cmd.exe: exit $($r.Rc): $(Plain $r.Out.Trim()) $(Plain $r.Err.Trim())" }
    Ok "test-w: a login whose command cmd.exe runs"
}

function Write-RemoteClaude {
    $script:Sid = "7d2b8a4f-3c51-4f1a-8e66-1b3a2d4c5e6f"
    $script:AskFile = Join-Path $S.RemoteHome "ask"
    $fake = Join-Path $S.RemoteHome "fakeclaude.ps1"
    $body = @'
[Console]::InputEncoding = New-Object System.Text.UTF8Encoding $false
$base = @{ session_id = '<<SID>>'; transcript_path = '<<HOME>>\t.jsonl'; cwd = '<<HOME>>' }
function Send-Hook([string]$Name, [hashtable]$More) {
    $j = @{}; foreach ($k in $base.Keys) { $j[$k] = $base[$k] }; foreach ($k in $More.Keys) { $j[$k] = $More[$k] }
    $psi = New-Object System.Diagnostics.ProcessStartInfo '<<HAETTY>>'
    $psi.Arguments = "hook $Name"; $psi.UseShellExecute = $false; $psi.RedirectStandardInput = $true; $psi.CreateNoWindow = $true
    $p = [System.Diagnostics.Process]::Start($psi)
    $b = [Text.UTF8Encoding]::new($false).GetBytes(($j | ConvertTo-Json -Compress)); $p.StandardInput.BaseStream.Write($b, 0, $b.Length); $p.StandardInput.Close()
    [void]$p.WaitForExit(10000)
}
Send-Hook "SessionStart" @{ source = "startup"; model = "claude-haiku-5-5" }
Send-Hook "UserPromptSubmit" @{}
Write-Host "fake claude on the remote"
while (-not (Test-Path -LiteralPath '<<ASK>>')) { Start-Sleep -Milliseconds 200 }
Send-Hook "PermissionRequest" @{ tool_name = "Bash" }
while ($true) { [void][Console]::ReadLine() }
'@
    [IO.File]::WriteAllText($fake, $body.Replace('<<SID>>', $script:Sid).Replace('<<HOME>>', $S.RemoteHome).Replace('<<HAETTY>>', (Join-Path $S.RemoteBin "haetty.exe")).Replace('<<ASK>>', $script:AskFile))
    [IO.File]::WriteAllText((Join-Path $S.RemoteBin "claude.cmd"), "@powershell.exe -NoProfile -ExecutionPolicy Bypass -File `"$fake`" %*`r`n")
    Copy-Item -LiteralPath $Exe (Join-Path $S.RemoteBin "haetty.exe")
    $headless = Join-Path (Split-Path $Exe) "haetty-headless.exe"
    if (-not (Test-Path -LiteralPath $headless)) { throw "no haetty-headless.exe beside $(Plain $Exe): the remote daemon would make no claude proxy" }
    Copy-Item -LiteralPath $headless (Join-Path $S.RemoteBin "haetty-headless.exe")
}

function Initialize-WindowSide {
    $sys = Join-Path $env:SystemRoot "System32"
    foreach ($v in @(Get-ChildItem env: | Where-Object { $_.Name -match '^(HAETTY_SESSION_ID|HAETTY_PROXY_DIR|HAETTY_PROXIED|SSH_AUTH_SOCK|SSH_AGENT_PID|SSH_ASKPASS|SSH_ASKPASS_REQUIRE|DISPLAY|CLAUDE_CODE_.*|CLAUDECODE)$' })) { Remove-Item -LiteralPath "env:$($v.Name)" }
    $env:HAETTY_INSTANCE = "dev"; $env:HAETTY_SOCKET = "\\.\pipe\haetty-e2e-fleet-$PID"
    $env:HAETTY_STATE_DIR = "$W\state"; $env:HAETTY_CONFIG_DIR = "$W\cfg"; $env:HAETTY_LOG = "debug"; $env:HAETTY_LOG_FILE = "$W\gui.log"; $env:HAETTY_DUMP_FRAME = "$W\f.ppm"
    $env:CLAUDE_CONFIG_DIR = "$W\claude"; $env:USERPROFILE = "$W\home"; $env:HOME = "$W\home"; $env:LOCALAPPDATA = "$W\home\local"; $env:APPDATA = "$W\home\roaming"
    $env:ProgramFiles = "$W\pf"; $env:ProgramW6432 = "$W\pf"; ${env:ProgramFiles(x86)} = "$W\pf"
    $env:GIT_CONFIG_NOSYSTEM = "1"; $env:GIT_CONFIG_GLOBAL = "NUL"
    $env:HAETTY_SSH_CONFIG = $script:Config
    $env:PATH = @((Split-Path $ssh), $sys, $env:SystemRoot, "$sys\Wbem", "$sys\WindowsPowerShell\v1.0") -join ';'
    Set-HaettyClaudeGuard
    $ts = @(($env:PATH -split ';') + "$W\pf\Tailscale" | Where-Object { $_ -and (Test-Path -LiteralPath (Join-Path $_ "tailscale.exe")) })
    if ($ts.Count) { throw "refusing: a tailscale.exe the window would run: $(Plain ($ts -join ', '))" }
    [IO.File]::WriteAllText("$W\cfg\config", "ssh-host.test-w.daemon = yes`nssh-host.test-w.shell = cmd`nsidebar = auto`nobserve-new-tabs = yes`n")
}

function Fleet-Json { $r = Run-Cli @("fleet", "--json"); if ($r.rc -eq 0 -and $r.out) { try { $r.out | ConvertFrom-Json } catch { $null } } else { $null } }
function Fleet-Text { (Run-Cli @("fleet", "--json")).out }
function Host-States { $j = Fleet-Json; if ($j) { (@($j.hosts) | ForEach-Object { $_.state }) -join "," } else { "" } }
function Waiting-Count { $j = Fleet-Json; if ($j) { @($j.waiting).Count } else { -1 } }
function Row-Count { $j = Fleet-Json; if ($j) { (@($j.hosts) | ForEach-Object { @($_.workers).Count } | Measure-Object -Sum).Sum } else { -1 } }
function Flines { Log-Count "fleet:" }
function Asks { Log-Count "fleet: ask" }
function Reads { (@(Select-String -Path "$W\gui.log" -Pattern 'fleet: closed after (\d+)' -ErrorAction SilentlyContinue | ForEach-Object { [int]$_.Matches[0].Groups[1].Value }) | Measure-Object -Sum).Sum }
function Wait-Log([string]$Pattern, [int]$N = 1, [int]$TimeoutMs = 20000) { Wait-Until { (Log-Count $Pattern) -ge $N } $TimeoutMs }
function Log-Lines([string]$Pattern) { Plain ((@(Select-String -Path "$W\gui.log" -Pattern $Pattern -ErrorAction SilentlyContinue | Select-Object -Last 3 | ForEach-Object { $_.Line }) -join ' | ')) }
function Send-Text([string]$Text) { Keys ((@($Text.ToCharArray()) | ForEach-Object { if ('+^%~(){}[]'.Contains([string]$_)) { "{$_}" } else { [string]$_ } }) -join '') 300 }
function Host-Tab([string]$Name, [string]$Last = "{ENTER}") {
    $n = Log-Count 'hosts: \d+ rows'
    Palette "SSH: connect"
    [void](Wait-Until { (Log-Count 'hosts: \d+ rows') -gt $n } 20000)
    Keys "/"; Send-Text $Name; Keys "{ENTER}"; Keys $Last
}
function Connections { @(Get-TestSshdConnection $S).Count }
function Host-File { $f = "$W\state\fleet-on-test-w.json"; if (Test-Path -LiteralPath $f) { [IO.File]::ReadAllText($f) } else { "" } }

$S = $null
try {
    $S = Start-TestSshd -Dir "$W\s" -GitRoot $GitRoot
    foreach ($l in $S.Evidence) { Write-Host "INFO $(Plain $l)" }
    Ok "the test sshd on 127.0.0.1:$($S.Port), its probe passed; the link's ssh: $(Plain $ssh)"
    Add-CmdHost
    Write-RemoteClaude
    Initialize-WindowSide
    if (Someone-Active) { Stop-ForInput "before the window" }

    Open-Gui 140 30 "cmd.exe" @("/d") $W
    $sid = (@(Sessions)[0]).id
    Report $sid "hook SessionStart" '{"session_id":"cc-fleet","source":"startup"}'
    Report $sid "hook UserPromptSubmit" '{"session_id":"cc-fleet"}'
    Start-Sleep -Milliseconds 3500
    if ((Flines) -eq 0 -and (Asks) -eq 0 -and (Connections) -eq 0) { Ok "closed: the window logged no fleet line, asked nothing and opened no ssh connection in 3.5 s" } else { Bad "closed" "$(Log-Lines 'fleet:') connections $(Connections)" }
    $j = Fleet-Json
    if ($j -and @($j.hosts).Count -eq 1 -and $j.hosts[0].name -eq "local" -and @($j.waiting).Count -eq 0) { Ok "fleet --json before the screen opens: this machine only, nothing waiting" } else { Bad "json 0" (Plain (Fleet-Text)) }
    $st = if ($j) { "$(@($j.hosts[0].workers)[0].state)" } else { "" }
    if ($st -in "running", "no_report") { Ok "the local Claude Code tab is a row ($st; no command line, no typed text)" } else { Bad "row" (Plain (Fleet-Text)) }

    Palette "Fleet"
    if (Wait-Log "fleet: opened") { Ok "the palette opens the Fleet screen" } else { Bad "open" (Log-Lines 'fleet:') }
    Report $sid "hook PermissionRequest" '{"session_id":"cc-fleet","tool_name":"Bash"}'
    if (Wait-Log "fleet: 1 row\(s\), 1 waiting" 1 15000) { Ok "the waiting line: this machine's tab asks" } else { Bad "waiting" (Log-Lines 'fleet:') }
    $j = Fleet-Json
    if ($j -and @($j.waiting).Count -eq 1 -and $j.waiting[0].state -eq "asks") { Ok "fleet --json names the same waiting tab" } else { Bad "json waiting" (Plain (Fleet-Text)) }
    Snap "fleet-waiting"
    Keys "{HOME}"
    Keys "{ENTER}"
    if (Wait-Log "fleet: closed after") { Ok "Enter on the waiting line goes to the tab and closes the screen" } else { Bad "enter" (Log-Lines 'fleet:') }
    $n = Flines; $ak = Asks; Start-Sleep 4
    if ((Flines) -eq $n -and (Asks) -eq $ak) { Ok "closed again: no fleet line and no question in 4 s" } else { Bad "after close" (Log-Lines 'fleet:') }
    if ((Asks) -eq (Reads)) { Ok "every question the window asked is one the screen counted while open ($ak)" } else { Bad "reads" "asked $(Asks), counted $(Reads)" }

    Host-Tab "test-w" "c"
    if (Wait-Log "remote test-w: connected" 1 40000) { Ok "the host's tab connected through the bridge" } else { Bad "connect" (Log-Lines 'remote|hosts') }
    if (Wait-Log "Claude Code reported its conversation \(on test-w\)" 1 40000) { Ok "the remote Claude Code is known here" } else { Bad "remote claude" (Log-Lines 'remote|Claude') }
    Palette "Observing: allow"
    [IO.File]::WriteAllText($script:AskFile, "")
    Start-Sleep 2
    $nc = Connections
    if ((Asks) -eq (Reads)) { Ok "with the host connected and the screen closed the window still asked nothing" } else { Bad "closed asks" "asked $(Asks), counted $(Reads)" }
    $b2 = Log-Count "fleet: .* row\(s\), 2 waiting"
    Palette "Fleet"
    if (Wait-Log "fleet: opened" 2) { Ok "opened again with a host connected" } else { Bad "open 2" (Log-Lines 'fleet:') }
    if (Wait-Until { (Waiting-Count) -eq 2 } 30000) { Ok "fleet --json: two waiting, one on each machine" } else { Bad "json 2" (Plain (Fleet-Text)) }
    if (Wait-Until { (Host-States) -eq "local,connected" } 5000) { Ok "fleet --json says the host is connected: the window's file is flagged and fresh" } else { Bad "states" (Plain (Fleet-Text)) }
    $rows = Row-Count
    if (Wait-Log "fleet: $rows row\(s\), 2 waiting" ($b2 + 1) 15000) { Ok "the screen's counts equal fleet --json (rows $rows, waiting 2)" } else { Bad "equal" "$(Log-Lines 'fleet:') json rows $rows" }
    if ((Host-File) -match '"connected":true') { Ok "the host's file is flagged connected" } else { Bad "flag" (Plain (Host-File)) }
    Snap "fleet-list"
    Start-Sleep 3
    if ((Connections) -eq $nc) { Ok "opening the screen opened no ssh connection ($nc to the test sshd)" } else { Bad "ssh" "$nc -> $(Connections)" }
    Keys "{ESC}"
    if (Wait-Log "fleet: closed after" 2) { Ok "Esc closes it" } else { Bad "esc" (Log-Lines 'fleet:') }
    $ak = Asks; Start-Sleep 4
    if ((Asks) -eq $ak -and (Asks) -eq (Reads)) { Ok "closed with a host connected: no question in 4 s" } else { Bad "closed 2" "asked $(Asks), counted $(Reads)" }

    Palette "Fleet"
    if (-not (Wait-Log "fleet: opened" 3)) { Bad "open 3" (Log-Lines 'fleet:') }
    $b1 = Log-Count "fleet: $rows row\(s\), 1 waiting"
    Stop-TestSshdListener $S
    $ended = Stop-TestSshdConnection $S
    if (Wait-Log "remote test-w: connection lost" 1 20000) { Ok "the drop is seen ($ended connection process(es) of sshd.exe ended by PID and start time, the listener stopped)" } else { Bad "lost" (Log-Lines 'remote') }
    if (Wait-Until { (Host-States) -eq "local,as_of" } 20000) { Ok "fleet --json after the drop: the host from its last list" } else { Bad "as_of" (Plain (Fleet-Text)) }
    $j = Fleet-Json
    if ($j -and [int64]$j.hosts[1].as_of -gt 0 -and @($j.waiting).Count -eq 1) { Ok "as_of is set and the stale host does not make the person wait" } else { Bad "as_of 2" (Plain (Fleet-Text)) }
    if ((Host-File) -match '"connected":false') { Ok "the host's file was flagged not connected at the loss" } else { Bad "flag 2" (Plain (Host-File)) }
    if (Wait-Log "fleet: $rows row\(s\), 1 waiting" ($b1 + 1) 15000) { Ok "the screen agrees: one waiting" } else { Bad "stale" (Log-Lines 'fleet:') }
    Start-Sleep -Milliseconds 3500
    Snap "fleet-as-of"
    Keys "{ESC}"
    if (-not (Wait-Log "fleet: closed after" 3)) { Bad "close 3" (Log-Lines 'fleet:') }
    Palette "Fleet"
    if (-not (Wait-Log "fleet: opened" 4)) { Bad "open 4" (Log-Lines 'fleet:') }
    Keys "{DOWN}"; Keys "{DOWN}"; Keys "{DOWN}"; Keys "z"
    Snap "fleet-folded" 500
    Keys "{ESC}"
    if (Wait-Log "fleet: closed after" 4) { Ok "folded and closed" } else { Bad "close 4" (Log-Lines 'fleet:') }
    if ((Asks) -eq (Reads)) { Ok "the questions asked equal the reads counted over four openings ($(Asks))" } else { Bad "reads end" "asked $(Asks), counted $(Reads)" }
    if ((Host-File) -match 'cmd\.exe|PermissionRequest|Bash|fakeclaude') { Bad "file" "unexpected text in the host's file: $(Plain (Host-File))" } else { Ok "the host's file holds rows only: no command line, no blocker text" }
    $shown = @(Get-TestSshdWindows $S)
    if ($shown.Count -eq 0) { Ok "no process of the fixture showed a window" } else { Bad "windows" ($shown -join '; ') }
} catch {
    Script-Error $_
} finally {
    try { Stop-Gui } catch {}
    if ($S) {
        $left = @(Stop-TestSshd $S)
        if ($left.Count -eq 0) { Ok "Stop-TestSshd: no process of the fixture left (the remote daemon and its sessions included)" } else { Bad "Stop-TestSshd" "left: $($left -join ', ')" }
    }
}
Total "fleet (Windows)"
exit (Get-HaettyFailed)
