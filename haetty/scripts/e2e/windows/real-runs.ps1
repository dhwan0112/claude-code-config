<#
  The four real Claude Code runs PW's list owes on Windows (stage PW5, item G2), one scenario each, in a dev instance
  of -Exe in a test run folder (scripts\test-guard.ps1), in the run folder's working folder, with the model haiku:
    ide    a dev window's tab runs claude with ide-integration = true: the editor server's lock file <port>.lock is
           in Claude Code's ide folder (-Real: looked up by that one name, nothing else there is listed or opened;
           with the fake also its access list: one entry, the user's), Claude Code connects (the daemon's log), the
           lock goes when claude ends and stays gone after the daemon ended. No edit is asked for.
    ctrlc  `claude --model haiku` typed in a dev window's cmd tab goes through the tab's claude proxy (the claude it
           starts has --settings in the dev run folder on its command line); Ctrl+C twice ends it, the shell's prompt
           is back, a line typed right after reaches the shell, no claude process of the tab is left.
    mcp    claude with --mcp-config naming `<Exe> mcp` and --strict-mcp-config (Claude Code's CLI reference: only the
           servers given load, so the person's own stay out and nothing is added to their configuration): `haetty
           mcp` runs as claude's child (PID, start time and command line in mcp-process.txt), the handshake (haetty
           mcp's written bytes against this script's own handshake with it: indirect, nothing logs it; when that
           counter does not match, FAIL before claude starts), no MCP tool call (the daemon sees no `mcp` client),
           and it ends with claude.
    npm    a worker made by `haetty task new` whose worker-command is npm's claude.cmd (-Real: installed into the run
           folder from the npm registry, the native claude's version, install scripts not run, npm's global folder
           unchanged), started as cmd.exe /e:ON /v:OFF /d /s /c "...claude.cmd" with --settings, its hooks reporting
           to the dev daemon (events.log, haetty workers --json), a one-line task that needs no tool, then ended.
  Window steps (a haetty window, keys): ide, ctrlc and mcp make their tab in a dev window; the folder-trust question
  is answered only through real-claude.ps1's Confirm-RealClaudeTrust (Down, then Enter once the screen shows the
  selection on "Yes, I trust this folder"); a detached npm worker that asks it is shown in a window of its own
  (HAETTY_ATTACH) for that. -NoWindow runs the rest: with the fake, mcp then runs as a detached worker.

  Without -Real every claude is a fake built here (C#: the trust question, a prompt, Ctrl+C twice, the editor
  connection with the lock's token, the MCP handshake, the injected hooks); -Claude, when given, must be a file
  inside this run's folder. With -Real, -Claude is the person's claude.exe (default: the first claude on PATH): the
  run starts a copy of it from the run folder, never the person's file, and the dev window keeps the person's
  USERPROFILE, HOME, APPDATA, LOCALAPPDATA and CLAUDE_CONFIG_DIR, so Claude Code finds its own login. They are put
  back after scripts\test-guard.ps1's Set-HaettyClaudeGuard (which moves them into the run folder) and a cmd.exe
  child must see exactly them before any claude starts, else the script refuses: RULES #150's one exception on
  Windows, as scripts/e2e/real-claude.sh on Linux, so the dev daemon reads the person's Claude Code folder too
  (reads only). The script reads nothing of the real .claude and logs nothing typed or shown. Before each scenario:
  not started from inside Claude Code (-Real), the screen not locked, and the desk idle for 120 s (waiting at most -IdleWaitSeconds; the
  script's own keys count); else that scenario is NOT-RUN. Every start of claude counts, and nothing else starts it
  (no --help or version probe): a start whose claude never reaches its prompt (it ended, no claude process was
  found, no prompt showed in time, the trust question went unanswered) fails that scenario, and no further start
  follows in the run (fakes too). The dev instance gets no ANTHROPIC_* and no CLAUDE_* variable but CLAUDE_CONFIG_DIR
  (their names are printed, never a value), and DISABLE_AUTOUPDATER=1 and DISABLE_UPDATES=1 (Claude Code's
  documented switches), so no claude of the run updates an install. One claude start per
  scenario, at most -MaxRuns (4) per run; readiness is the prompt on the screen or the SessionStart hook (with no
  known question on the screen), and ctrlc sends Ctrl+C only while the screen shows Claude Code's prompt (else
  FAIL, nothing pressed). No permission question
  is ever answered: seen (status attention Ask, the hook's `ask` event, or the prompt on the screen, which every
  check reads), nothing is pressed, claude is ended by its process handle, FAIL (asked for permission). No login:
  NOT-RUN (no login) and no further start.
    pwsh -NoProfile -File scripts\e2e\windows\real-runs.ps1 -Exe <haetty.exe> [-NoWindow]
    pwsh -NoProfile -File scripts\e2e\windows\real-runs.ps1 -Exe <haetty.exe> -Real [-Claude <claude.exe>]
         [-Only ide,ctrlc,mcp,npm] [-MaxRuns N] [-ClaudeVersion X.Y.Z]
  -FakeTrust: the fake asks the trust question (always in a window run); -PermissionDrill: the fake's worker asks
  for permission (fake only); -ScreenDrill: once its prompt showed, the fake shows a permission prompt on the screen
  with no hook (fake only; each drilled scenario starts without it, so each tests the check after its readiness).
  Exit code: the number of failed checks; 77 no scenario ran; 3 refused; 2 stopped. Two or three failed checks
  also exit 2 or 3: read the output, not the code (a refusal prints "refusing", a stop "TOTAL aborted", a run
  "TOTAL real-runs: N passed, M failed").
#>
param(
    [Parameter(Mandatory = $true)][string]$Exe,
    [string]$Claude = "",
    [switch]$Real,
    [string[]]$Only = @(),
    [int]$MaxRuns = 4,
    [string]$ClaudeVersion = "",
    [int]$IdleWaitSeconds = 300,
    [switch]$NoWindow,
    [switch]$FakeTrust,
    [switch]$PermissionDrill,
    [switch]$ScreenDrill
)
$script:InClaudeCode = [bool]($env:CLAUDECODE -or $env:CLAUDE_CODE_ENTRYPOINT)
$script:GivenPath = $env:PATH
$script:ScriptStart = Get-Date
$script:Person = [ordered]@{
    USERPROFILE       = $(if ($env:HAETTY_REAL_HOME) { $env:HAETTY_REAL_HOME } else { $env:USERPROFILE })
    HOME              = $(if ($null -ne $env:HAETTY_REAL_HOMEVAR) { $env:HAETTY_REAL_HOMEVAR } else { $env:HOME })
    APPDATA           = $(if ($env:HAETTY_REAL_APPDATA) { $env:HAETTY_REAL_APPDATA } else { $env:APPDATA })
    LOCALAPPDATA      = $(if ($env:HAETTY_REAL_LOCALAPPDATA) { $env:HAETTY_REAL_LOCALAPPDATA } else { $env:LOCALAPPDATA })
    CLAUDE_CONFIG_DIR = $env:CLAUDE_CONFIG_DIR
}
function Refuse([string]$Why) { Write-Host "real-runs.ps1: refusing: $Why"; exit 3 }
if ($PSVersionTable.PSVersion.Major -lt 7) { Refuse "it needs PowerShell 7 (pwsh)" }
$Scenarios = @("ide", "ctrlc", "mcp", "npm")
$want = @($Only | ForEach-Object { "$_" -split "," } | ForEach-Object { $_.Trim().ToLowerInvariant() } | Where-Object { $_ })
$unknown = @($want | Where-Object { $Scenarios -notcontains $_ })
if ($unknown.Count) { Refuse "unknown scenario(s) for -Only: $($unknown -join ', ') (known: $($Scenarios -join ', '))" }
$Selected = if ($want.Count) { @($Scenarios | Where-Object { $want -contains $_ }) } else { $Scenarios }
if ($MaxRuns -lt 1 -or $MaxRuns -gt 4) { Refuse "-MaxRuns ${MaxRuns}: 1 to 4 (the approved runs; give what is left of them)" }
if ($Real -and ($FakeTrust -or $PermissionDrill -or $ScreenDrill)) { Refuse "-FakeTrust, -PermissionDrill and -ScreenDrill are for the fake" }
if ($ClaudeVersion -and $ClaudeVersion -notmatch '^\d+\.\d+\.\d+$') { Refuse "-ClaudeVersion $ClaudeVersion is not X.Y.Z" }
if ($IdleWaitSeconds -lt 0) { Refuse "-IdleWaitSeconds $IdleWaitSeconds" }
if (-not (Test-Path -LiteralPath $Exe -PathType Leaf)) { Refuse "no file $Exe" }
$Exe = (Resolve-Path -LiteralPath $Exe).ProviderPath
if (-not (Test-Path -LiteralPath (Join-Path (Split-Path $Exe) "haetty-headless.exe"))) { Refuse "no haetty-headless.exe beside $Exe (the claude proxy runs it)" }
if ($Exe -match '\s') { Refuse "a path with a space: $Exe" }
. (Join-Path $PSScriptRoot "..\..\test-guard.ps1")
if ($Real) {
    if (-not $Claude) {
        $found = @(Get-Command claude -CommandType Application -All -ErrorAction SilentlyContinue | Where-Object { $_.Source })
        if (-not $found.Count) { Refuse "-Real without -Claude: no claude on PATH" }
        $Claude = $found[0].Source
    }
    if (-not (Test-Path -LiteralPath $Claude -PathType Leaf)) { Refuse "no file $Claude" }
    $Claude = (Resolve-Path -LiteralPath $Claude).ProviderPath
    if (-not ((Split-Path -Leaf $Claude) -ieq "claude.exe" -or $Claude -match '\\claude\\versions\\\d+\.\d+\.\d+$')) {
        Refuse "-Real runs the native install's claude.exe (or its ...\claude\versions\X.Y.Z), not $(Split-Path -Leaf $Claude)"
    }
    if ((Test-HaettyInside $Claude $env:HAETTY_TEST_TMP) -or ($env:HAETTY_RUN -and (Test-HaettyInside $Claude $env:HAETTY_RUN))) {
        Refuse "-Real with a fake: $Claude lies in the test folder"
    }
} elseif ($Claude) {
    if (-not ($env:HAETTY_RUN -and (Test-Path -LiteralPath $Claude -PathType Leaf) -and (Test-HaettyInside $Claude $env:HAETTY_RUN))) {
        Refuse "without -Real, -Claude must be a fake inside this run's folder (HAETTY_RUN): $Claude"
    }
    $Claude = (Resolve-Path -LiteralPath $Claude).ProviderPath
}

. (Join-Path $PSScriptRoot "lib.ps1")
. (Join-Path $PSScriptRoot "kit.ps1")
. (Join-Path $PSScriptRoot "real-claude.ps1")
$W = New-HaettyRun "realruns" -NoDesktop
if (-not $W) { throw "real-runs.ps1: no run folder (lib.ps1 failed)" }
$Work = "$W\work"; $Fake = "$W\fake"; $Repo = "$Work\repo"
foreach ($d in $Work, $Fake, "$W\fake-bin", "$W\real-claude-bin") { New-Item -ItemType Directory -Force $d | Out-Null }
[IO.File]::WriteAllText("$W\ssh_config", "")
$env:HAETTY_SSH_CONFIG = "$W\ssh_config"
$script:Rows = [ordered]@{}; foreach ($n in $Selected) { $script:Rows[$n] = "NOT-RUN" }
$script:Runs = 0; $script:StartedIn = @(); $script:Halt = $null; $script:Seen = @(); $script:Daemon = $null
$script:Unready = $null; $script:ClaudeVerified = $false
$script:LockPath = $null; $script:FailNames = @(); $script:TrustAnswers = 0; $script:Gui = $null
$script:NpmCmd = $null
foreach ($d in ($script:GivenPath -split ';')) { if ($d -and (Test-Path -LiteralPath (Join-Path $d "npm.cmd") -PathType Leaf)) { $script:NpmCmd = Join-Path $d "npm.cmd"; break } }

function Fail-Check([string]$What, [string]$Why) { $script:FailNames += $What; Bad $What $Why }
function Scenario-Error($E) { Fail-Check "script error" "$($E.InvocationInfo.ScriptName):$($E.InvocationInfo.ScriptLineNumber): $($E.Exception.Message)" }
function Info([string]$Text) { Write-Host "INFO $Text" }
function Row([string]$Name, [string]$Text) { $script:Rows[$Name] = $Text; Write-Host "RESULT ${Name}: $Text" }
function Shown([string]$P) {
    $h = $script:Person.USERPROFILE
    if ($h -and $P -and $P.StartsWith($h, [StringComparison]::OrdinalIgnoreCase)) { "%USERPROFILE%" + $P.Substring($h.Length) } else { $P }
}
function Write-Config([string[]]$Lines) {
    $all = @("restore-tabs = false", "observe-new-tabs = true", "observe-workers = true") + $Lines
    [IO.File]::WriteAllText("$W\cfg\config", ($all -join "`n") + "`n")
}
function Status-Json {
    $j = $null; try { $j = (Run-Cli @("status", "--json") -TimeoutMs 20000).out | ConvertFrom-Json } catch {}
    if ($j -and $j.daemon_pid -and -not ($script:Daemon -and $script:Daemon.Id -eq [int]$j.daemon_pid)) {
        $st = Proc-Start ([int]$j.daemon_pid)
        if ($st -and $st -ge $script:ScriptStart.AddSeconds(-1)) { $script:Daemon = [pscustomobject]@{ Id = [int]$j.daemon_pid; Start = $st } }
    }
    $j
}
function Session-Of([string]$Id) { $j = Status-Json; if ($j) { @($j.sessions | Where-Object { $_.id -eq $Id }) | Select-Object -First 1 } }
function Gone-Note([string]$Id) { $x = Session-Of $Id; if ($x) { " (status: the session is $($x.state), $(if ($null -ne $x.exit_code -and "$($x.exit_code)" -ne '') { "exit code $($x.exit_code)" } else { 'no exit code yet' }))" } else { "" } }
function Screen-Text([string]$Id) { "$((Run-Cli @("screen", $Id) -TimeoutMs 15000).out)" }
function Created-Of($S) { [DateTimeOffset]::FromUnixTimeMilliseconds([int64]$S.created_ms).LocalDateTime }
function Proc-Start([int]$ProcId) { try { ([System.Diagnostics.Process]::GetProcessById($ProcId)).StartTime } catch { $null } }
function Proc-Of([int]$ProcId, [datetime]$NotBefore) {
    try { $p = [System.Diagnostics.Process]::GetProcessById($ProcId); [void]$p.Handle } catch { return $null }
    if ($p.StartTime -lt $NotBefore.AddSeconds(-2)) { return $null }
    $p
}
function Tree-Of([int]$RootId, [datetime]$RootStart) {
    $all = @(Get-CimInstance Win32_Process -ErrorAction SilentlyContinue)
    $found = @(); $front = @([pscustomobject]@{ Id = $RootId; Start = $RootStart })
    while ($front.Count) {
        $next = @()
        foreach ($f in $front) {
            foreach ($c in @($all | Where-Object { $_.ParentProcessId -eq $f.Id -and $_.CreationDate -and $_.CreationDate -ge $f.Start.AddMilliseconds(-50) })) {
                $found += $c; $next += [pscustomobject]@{ Id = [int]$c.ProcessId; Start = $c.CreationDate }
            }
        }
        $front = $next
    }
    $found
}
function Stop-ByStart([int]$ProcId, [datetime]$Start) {
    try { $p = [System.Diagnostics.Process]::GetProcessById($ProcId) } catch { return }
    try { if ([Math]::Abs(($p.StartTime - $Start).TotalSeconds) -gt 1) { return } } catch { return }
    try { $p.Kill() } catch {}
    [void]$p.WaitForExit(5000)
}
function End-Tree([int]$RootId, [datetime]$RootStart) {
    $t = @(Tree-Of $RootId $RootStart)
    [array]::Reverse($t)
    foreach ($c in $t) { Stop-ByStart ([int]$c.ProcessId) $c.CreationDate }
    Stop-ByStart $RootId $RootStart
}
function End-Claude($Proc) {
    if (-not $Proc) { return $true }
    try { if (-not $Proc.HasExited) { $Proc.Kill() } } catch {}
    $Proc.WaitForExit(10000)
}
function Events-Of([string]$Sid) {
    @(Get-Content -LiteralPath "$env:HAETTY_STATE_DIR\events.log" -Encoding utf8 -ErrorAction SilentlyContinue |
        ForEach-Object { $f = $_ -split "`t"; if ($f.Count -ge 4 -and $f[3] -eq $Sid) { $f[2] } })
}
function Log-Match([string]$Regex) {
    $m = Select-String -LiteralPath "$W\gui.log" -Pattern $Regex -ErrorAction SilentlyContinue | Select-Object -First 1
    if ($m) { $m.Matches[0] } else { $null }
}
function Screen-Kind([string]$Text) {
    if ($Text -match 'Select login method|Please run /login|Invalid API key|Not logged in|Choose the text style') { return "login" }
    if ($Text -match 'Do you want to (proceed|make this edit|create|allow|run)|No, and tell Claude what to do differently') { return "permission" }
    if ($Text.Contains("Yes, I trust this folder")) { return "trust" }
    if ($Text.Contains("for shortcuts") -or $Text.Contains("esc to interrupt")) { return "prompt" }
    ""
}
function Asked-Now([string]$Sid, $Text = $null) {
    $s = Session-Of $Sid
    if ($s -and "$($s.attention)" -eq "Ask") { return "status: attention Ask" }
    if ((Events-Of $Sid) -contains "ask") { return "the event log: ask (the PermissionRequest hook)" }
    if ($null -eq $Text) { $Text = Screen-Text $Sid }
    if ((Screen-Kind $Text) -eq "permission") { return "the screen: a permission prompt" }
    $null
}
function Check-FakeEnv([string]$Name) {
    if ($Real) { return }
    $starts = @(Fake-Log | Where-Object { $_ -match '^start pid=' })
    $off = @($starts | Where-Object { $_ -notmatch ' env: autoupdater-off=True updates-off=True anthropic=0 oauth-token=False claude-other=0$' } | ForEach-Object { ($_ -split ' env: ')[-1] })
    if ($starts.Count -and -not $off.Count) { Ok "${Name}: every fake start saw DISABLE_AUTOUPDATER=1, DISABLE_UPDATES=1, no ANTHROPIC_* and no CLAUDE_* but CLAUDE_CONFIG_DIR and haetty's CLAUDE_CODE_SSE_PORT" } else { Fail-Check "$Name environment" "$($off.Count) of $($starts.Count) fake start(s): $($off -join ' / ')" }
}
function Drill-Screen([string]$Name) {
    if (-not $ScreenDrill) { return }
    $script:ShownBefore = @(Fake-Log | Where-Object { $_ -match '^screen: permission shown' }).Count
    [IO.File]::WriteAllText("$Fake\show-permission", "")
    if (Wait-Until { @(Fake-Log | Where-Object { $_ -match '^screen: permission shown' }).Count -gt $script:ShownBefore } 10000) { Info "${Name}: the fake shows a permission prompt on the screen only (no hook)" } else { Fail-Check "$Name screen drill" "the fake showed no permission prompt" }
}
function Fake-Tail([string]$Sid) {
    if ($Real) { return "(the screen is not printed in a real run)" }
    (@((Screen-Text $Sid) -split "`r?`n" | Where-Object { $_.Trim() }) | Select-Object -Last 3) -join ' / '
}

function Gate {
    if ($script:Halt) { return "after an earlier scenario: $script:Halt" }
    if ($script:Runs -ge $MaxRuns) { return "the limit of $MaxRuns claude start(s) in one run is reached" }
    $why = @()
    if ($Real -and $script:InClaudeCode) { $why += "started from inside Claude Code (CLAUDECODE or CLAUDE_CODE_ENTRYPOINT is set)" }
    if ($Real -or -not $NoWindow) {
        $until = (Get-Date).AddSeconds($IdleWaitSeconds)
        while (-not $why.Count -and (Get-HaettyIdleSeconds) -lt $script:MinIdle -and (Get-Date) -lt $until) { Start-Sleep -Seconds 5 }
        $idle = Get-HaettyIdleSeconds
        if ($idle -lt $script:MinIdle) { $why += "the desk is in use (last input $idle s ago; needs $script:MinIdle s)" } else { Info "the desk has been idle $idle s" }
        $desk = [HW]::InputDesktop()
        if ($desk -ne "Default") { $why += "the screen is locked (the input desktop is $desk)" }
    }
    if ($why.Count) { return ($why -join "; ") }
    Mark-Sent
    $null
}
function Count-Start([string]$Scenario) {
    if ($script:StartedIn -contains $Scenario) { throw "a second claude start in scenario $Scenario" }
    if ($script:Runs -ge $MaxRuns) { throw "more than $MaxRuns claude starts" }
    $script:Runs++; $script:StartedIn += $Scenario; $script:Unready = $Scenario
    Info "claude start $script:Runs of at most $MaxRuns in this run ($Scenario; $(if ($Real) { 'the real Claude Code' } else { 'a fake' }))"
}
function Ensure-Claude {
    if (-not $Real -or $script:ClaudeVerified) { return }
    $why = $null; $a = 0
    try {
        if (Test-Path -LiteralPath $script:ClaudePath) { Remove-Item -LiteralPath $script:ClaudePath -Force -ErrorAction Stop }
        Copy-Item -LiteralPath $Claude -Destination $script:ClaudePath -ErrorAction Stop
        $a = (Get-Item -LiteralPath $Claude -ErrorAction Stop).Length
        if ((Get-FileHash -LiteralPath $script:ClaudePath -ErrorAction Stop).Hash -ne (Get-FileHash -LiteralPath $Claude -ErrorAction Stop).Hash) { $why = "the copy of the real claude differs from the original (SHA-256)" }
    } catch { $why = "the real claude could not be copied into the run folder ($($_.Exception.GetType().Name))" }
    if ($why) {
        Remove-Item -LiteralPath $script:ClaudePath -Force -ErrorAction SilentlyContinue
        $script:Halt = $why
        throw "NOTRUN: $why"
    }
    $script:ClaudeVerified = $true
    Info "the real claude ($(Shown $Claude), $a bytes) copied into the run folder: every real start of this run is that copy"
}
function Use-PersonProfile {
    foreach ($k in $script:Person.Keys) { if ($script:Person[$k]) { Set-Item "env:$k" $script:Person[$k] } else { Remove-Item "env:$k" -ErrorAction SilentlyContinue } }
    $seen = Get-HaettyChildEnv (Join-Path $env:SystemRoot "System32\cmd.exe")
    $off = @($script:Person.Keys | Where-Object { "$($seen[$_.ToUpperInvariant()])" -ne "$($script:Person[$_])" })
    if ($off.Count) { Refuse "-Real: a child would not see the person's $($off -join ', ') (Claude Code would find no login): no claude was started" }
    Info "a child sees the person's $($script:Person.Keys -join ', ') (RULES #150's exception for -Real: Claude Code's own login)"
}
function Run-Program([string]$File, [string[]]$Arguments, [int]$TimeoutMs) {
    $psi = New-Object System.Diagnostics.ProcessStartInfo $File
    foreach ($a in $Arguments) { [void]$psi.ArgumentList.Add($a) }
    $psi.UseShellExecute = $false; $psi.CreateNoWindow = $true
    $psi.RedirectStandardOutput = $true; $psi.RedirectStandardError = $true; $psi.RedirectStandardInput = $true
    $psi.StandardOutputEncoding = [Text.Encoding]::UTF8; $psi.StandardErrorEncoding = [Text.Encoding]::UTF8
    $p = [System.Diagnostics.Process]::Start($psi); $p.StandardInput.Close()
    $o = $p.StandardOutput.ReadToEndAsync(); $e = $p.StandardError.ReadToEndAsync()
    if (-not $p.WaitForExit($TimeoutMs)) { try { $p.Kill($true) } catch {}; [void]$p.WaitForExit(5000) }
    [void][System.Threading.Tasks.Task]::WaitAll(@($o, $e), 5000)
    [pscustomobject]@{ rc = $(if ($p.HasExited) { $p.ExitCode } else { $null }); out = "$($o.Result)"; err = "$($e.Result)" }
}
function Ensure-Daemon {
    $j = Status-Json
    if ($j -and $j.daemon_pid) { return }
    $psi = New-Object System.Diagnostics.ProcessStartInfo $Exe
    [void]$psi.ArgumentList.Add("daemon"); $psi.UseShellExecute = $false; $psi.CreateNoWindow = $true
    $psi.RedirectStandardOutput = $true; $psi.RedirectStandardError = $true
    $p = [System.Diagnostics.Process]::Start($psi)
    [void]$p.StandardOutput.ReadToEndAsync(); [void]$p.StandardError.ReadToEndAsync()
    if (-not (Wait-Until { $x = Status-Json; [bool]($x -and $x.daemon_pid) } 15000)) { throw "the dev daemon did not start" }
}
function Make-Repo {
    if (Test-Path -LiteralPath "$Repo\.git") { return }
    New-Item -ItemType Directory -Force $Repo | Out-Null
    RepoGit $Repo init -q -b main; [IO.File]::WriteAllText("$Repo\README.txt", "a test repository`n")
    RepoGit $Repo add .; RepoGit $Repo commit -qm one
}
function Wait-NewSession([int]$Ms = 20000) {
    $script:NewOne = $null
    [void](Wait-Until { $j = Status-Json; $script:NewOne = @($j.sessions | Where-Object { $script:Seen -notcontains $_.id }) | Select-Object -First 1; [bool]$script:NewOne } $Ms)
    if ($script:NewOne) { $script:Seen += $script:NewOne.id }
    $script:NewOne
}
function Watch-Claude([string]$Sid, $Proc, [int]$Seconds, [switch]$Detached) {
    $end = (Get-Date).AddSeconds($Seconds); $answered = $false
    while ((Get-Date) -lt $end) {
        if ($Proc -and $Proc.HasExited) { $script:WatchNote = "exit code $($Proc.ExitCode)"; return "ended" }
        $text = Screen-Text $Sid
        $asked = Asked-Now $Sid $text
        if ($asked) { $script:WatchNote = $asked; return "permission" }
        $kind = Screen-Kind $text
        if ($kind -eq "login") { return "login" }
        if ($kind -eq "prompt") { return "ready" }
        if ($kind -eq "trust" -and -not $answered) {
            if ($Detached) { return "trust-detached" }
            if (-not (Confirm-RealClaudeTrust $Exe $Sid 15)) { return "trust" }
            $answered = $true; $script:TrustAnswers++
        }
        if ($kind -eq "" -and "$((Session-Of $Sid).claude_session)") {
            Start-Sleep -Milliseconds 1500
            if ((Screen-Kind (Screen-Text $Sid)) -eq "") { Info "Claude Code's SessionStart hook reached the dev daemon and no known question is on the screen"; return "ready" }
            continue
        }
        Start-Sleep -Milliseconds 500
    }
    "timeout"
}
function Outcome([string]$Kind, $Proc, [string]$Name) {
    $script:Unready = $null
    if ($Kind -eq "ready") { return $true }
    [void](End-Claude $Proc)
    switch ($Kind) {
        "login" { $script:Halt = "no login"; Row $Name "NOT-RUN (no login)" }
        "permission" { Fail-Check "$Name permission" "Claude Code asked for permission ($script:WatchNote): nothing was pressed, claude was ended by its process handle"; Row $Name "FAIL (asked for permission)" }
        "trust" { $script:Halt = "the folder-trust question was not answered"; Fail-Check "$Name trust" "Confirm-RealClaudeTrust confirmed nothing; claude was ended by its process handle"; Row $Name "FAIL (the folder-trust question)" }
        "ended" { $script:Halt = "claude ended before its prompt showed"; Fail-Check "$Name start" "claude ended before its prompt showed ($script:WatchNote)"; Row $Name "FAIL (claude ended at once)" }
        default { $script:Halt = "no prompt in time"; Fail-Check "$Name prompt" "neither Claude Code's prompt nor a question showed in time; claude was ended by its process handle"; Row $Name "FAIL (no prompt)" }
    }
    $false
}
function Stop-Gui {
    $j = Status-Json
    $d = $script:Daemon
    if ($j -and $j.sessions) {
        foreach ($s in @($j.sessions | Where-Object { $_.state -eq "running" -and $_.pid })) {
            $st = Proc-Start ([int]$s.pid)
            if ($st -and $st -ge (Created-Of $s).AddSeconds(-2)) { End-Tree ([int]$s.pid) $st }
        }
        [void](Wait-Until { -not @((Status-Json).sessions | Where-Object { $_.state -eq "running" }).Count } 10000)
    }
    if ($script:LockPath -and -not (Wait-Until { -not (Test-Path -LiteralPath $script:LockPath) } 10000)) {
        Write-Host "FOR THE PERSON: this run's editor lock file is still there: $(Shown $script:LockPath) (this script removes nothing in Claude Code's folder; haetty's next editor server removes it as stale)"
    }
    if ($script:Gui) { try { if (-not $script:Gui.HasExited) { $script:Gui.Kill() } } catch {}; [void]$script:Gui.WaitForExit(5000) }
    $script:Gui = $null
    if ($d) {
        Stop-ByStart $d.Id $d.Start; $script:Daemon = $null
        $still = Proc-Start $d.Id
        Info "the dev daemon (pid $($d.Id), started $($d.Start.ToString('HH:mm:ss.fff')), recorded when status first named it) $(if ($still -and [Math]::Abs(($still - $d.Start).TotalSeconds) -le 1) { 'still runs' } else { 'has ended' })"
    }
}

function Measure-Mcp([System.Collections.IDictionary]$McpEnv) {
    $psi = New-Object System.Diagnostics.ProcessStartInfo $Exe
    [void]$psi.ArgumentList.Add("mcp"); $psi.UseShellExecute = $false; $psi.CreateNoWindow = $true
    $psi.RedirectStandardInput = $true; $psi.RedirectStandardOutput = $true; $psi.RedirectStandardError = $true
    $enc = New-Object Text.UTF8Encoding $false
    $psi.StandardInputEncoding = $enc; $psi.StandardOutputEncoding = $enc
    foreach ($k in $McpEnv.Keys) { $psi.Environment[$k] = $McpEnv[$k] }
    $p = [System.Diagnostics.Process]::Start($psi)
    [void]$p.StandardError.ReadToEndAsync()
    $p.StandardInput.Write('{"jsonrpc":"2.0","id":0,"method":"initialize","params":{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"real-runs","version":"0"}}}' + "`n"); $p.StandardInput.Flush()
    $t = $p.StandardOutput.ReadLineAsync(); $init = if ($t.Wait(15000)) { $t.Result } else { $null }
    $p.StandardInput.Write('{"jsonrpc":"2.0","method":"notifications/initialized"}' + "`n")
    $p.StandardInput.Write('{"jsonrpc":"2.0","id":1,"method":"tools/list"}' + "`n"); $p.StandardInput.Flush()
    $t = $p.StandardOutput.ReadLineAsync(); $tools = if ($t.Wait(15000)) { $t.Result } else { $null }
    Start-Sleep -Milliseconds 300
    $written = [int64](Get-CimInstance Win32_Process -Filter "ProcessId = $($p.Id)" -ErrorAction SilentlyContinue).WriteTransferCount
    $p.StandardInput.Close()
    if (-not $p.WaitForExit(10000)) { try { $p.Kill() } catch {} }
    [pscustomobject]@{
        InitBytes = $(if ($init) { $enc.GetByteCount($init) + 1 } else { 0 }); InitOk = "$init".Contains('"protocolVersion"')
        ToolsBytes = $(if ($tools) { $enc.GetByteCount($tools) + 1 } else { 0 }); ToolCount = ([regex]::Matches("$tools", '"inputSchema"')).Count
        Written = $written
    }
}
function Claude-Version {
    if ($ClaudeVersion) { return $ClaudeVersion }
    if ($Claude -match '\\versions\\(\d+\.\d+\.\d+)$') { return $Matches[1] }
    $dir = Join-Path (Split-Path (Split-Path $Claude)) "share\claude\versions"
    if (-not (Test-Path -LiteralPath $dir)) { return $null }
    $len = (Get-Item -LiteralPath $Claude).Length
    $same = @(Get-ChildItem -LiteralPath $dir -File | Where-Object { $_.Name -match '^\d+\.\d+\.\d+$' -and $_.Length -eq $len })
    if ($same.Count -ne 1) { return $null }
    if ((Get-FileHash -LiteralPath $same[0].FullName).Hash -ne (Get-FileHash -LiteralPath $Claude).Hash) { return $null }
    Info "the native claude is $($same[0].Name) (the same file as $(Shown $same[0].FullName); nothing was started for it)"
    $same[0].Name
}
function Folder-State([string]$Dir) {
    if (-not $Dir -or -not (Test-Path -LiteralPath $Dir)) { return "none" }
    (@(Get-ChildItem -LiteralPath $Dir -Force -Recurse -Depth 1 -ErrorAction SilentlyContinue | ForEach-Object { "$($_.FullName)|$($_.LastWriteTimeUtc.Ticks)" }) | Sort-Object) -join "`n"
}
function Npm-Install([string]$Version, [string]$Spec, [string]$Prefix, [switch]$Offline) {
    if (-not $script:NpmCmd) { return "no npm.cmd on PATH" }
    $rc = "$W\npm-userconfig"; [IO.File]::WriteAllText($rc, "")
    $common = @("--userconfig", $rc, "--cache", "$W\npm-cache", "--no-audit", "--no-fund", "--no-update-notifier", "--loglevel=error") + $(if ($Offline) { @("--offline") } else { @() })
    $global = "$((Run-Program $script:NpmCmd (@("prefix", "-g") + $common) 60000).out)".Trim()
    if (-not $global) { return "npm prefix -g named no folder" }
    $before = Folder-State $global
    Info "npm: $(Shown $script:NpmCmd); installing $(if ($Offline) { 'a local package' } else { $Spec }) into $(Shown $Prefix) (install scripts not run)"
    $r = Run-Program $script:NpmCmd (@("install", "--prefix", $Prefix, "--ignore-scripts") + $common + @($Spec)) 600000
    if ((Folder-State $global) -ne $before) { return "npm changed its global folder $(Shown $global)" }
    Info "npm's global folder $(Shown $global) is unchanged"
    if ($r.rc -ne 0) { return "npm install ended with $($r.rc) (its log: $W\npm-cache\_logs)" }
    $pj = $null; try { $pj = Get-Content -Raw -LiteralPath "$Prefix\node_modules\@anthropic-ai\claude-code\package.json" | ConvertFrom-Json } catch {}
    if (-not $pj -or "$($pj.version)" -ne $Version) { return "npm installed no @anthropic-ai/claude-code $Version" }
    $scripts = @("preinstall", "install", "postinstall" | Where-Object { $pj.scripts -and $pj.scripts.$_ })
    if ($scripts.Count) { return "the package has install scripts ($($scripts -join ', ')), which this run does not run" }
    if (-not (Test-Path -LiteralPath "$Prefix\node_modules\.bin\claude.cmd")) { return "npm made no node_modules\.bin\claude.cmd" }
    $null
}
function Fake-Npm {
    $pkg = "$W\npm\node_modules\@anthropic-ai\claude-code"; $bin = "$W\npm\node_modules\.bin"
    New-Item -ItemType Directory -Force $pkg, $bin | Out-Null
    Copy-Item -LiteralPath "$W\fake-bin\claude.exe" "$pkg\fake-claude.exe"
    [IO.File]::WriteAllText("$bin\claude.cmd", "@ECHO off`r`n`"%~dp0\..\@anthropic-ai\claude-code\fake-claude.exe`" %*`r`n")
}
function Fake-Build {
    $src = @'
using System; using System.IO; using System.Text; using System.Threading; using System.Diagnostics;
using System.Collections.Generic; using System.Net.Sockets; using System.Runtime.InteropServices;
using System.Text.RegularExpressions; using System.Web.Script.Serialization;
public static class RealRunsFake {
  [DllImport("kernel32.dll")] static extern IntPtr GetStdHandle(int n);
  [DllImport("kernel32.dll")] static extern bool GetConsoleMode(IntPtr h, out uint m);
  [DllImport("kernel32.dll")] static extern bool SetConsoleMode(IntPtr h, uint m);
  const string Dir = @"__DIR__";
  static readonly Encoding Utf8 = new UTF8Encoding(false);
  static readonly object Lk = new object();
  static readonly string Sid = "fake-" + Process.GetCurrentProcess().Id;
  static Process server;
  static TcpClient ide;
  static int toolCount;
  static void Note(string s) {
    lock (Lk) {
      for (int i = 0; i < 20; i++) {
        try { File.AppendAllText(Path.Combine(Dir, "log.txt"), s + "\n", Utf8); return; } catch (IOException) { Thread.Sleep(50); }
      }
    }
  }
  static void Out(string s) { lock (Lk) { Console.Write(s.Replace("\r\n", "\n").Replace("\n", "\r\n")); Console.Out.Flush(); } }
  static bool Has(string name) { return File.Exists(Path.Combine(Dir, name)); }
  static string Value(string[] a, string flag) { int i = Array.IndexOf(a, flag); return i >= 0 && i + 1 < a.Length ? a[i + 1] : null; }
  static string Esc(string s) { return s.Replace("\\", "\\\\").Replace("\"", "\\\""); }
  static void Put(Stream s, string text) { byte[] b = Utf8.GetBytes(text); s.Write(b, 0, b.Length); s.Flush(); }
  static string Quote(object[] items) { StringBuilder b = new StringBuilder(); foreach (object x in items) b.Append(" \"" + x + "\""); return b.ToString().Trim(); }
  static string Prompt(string[] a) {
    string[] valued = { "--settings", "--model", "--mcp-config", "--effort", "--resume", "--permission-mode" };
    for (int i = 0; i < a.Length; i++) {
      if (Array.IndexOf(valued, a[i]) >= 0) { i++; continue; }
      if (!a[i].StartsWith("-")) return a[i];
    }
    return null;
  }
  public static int Main(string[] a) {
    Console.OutputEncoding = Utf8;
    try { Console.InputEncoding = Utf8; } catch (Exception) { }
    IntPtr o = GetStdHandle(-11); uint m; if (GetConsoleMode(o, out m)) SetConsoleMode(o, m | 0x0004);
    string settings = Value(a, "--settings"), mcp = Value(a, "--mcp-config"), prompt = Prompt(a);
    string port = Environment.GetEnvironmentVariable("CLAUDE_CODE_SSE_PORT");
    int anthropic = 0;
    List<string> other = new List<string>();
    foreach (System.Collections.DictionaryEntry e in Environment.GetEnvironmentVariables()) {
      string k = (string)e.Key;
      if (k.StartsWith("ANTHROPIC_", StringComparison.OrdinalIgnoreCase)) anthropic++;
      else if (k.StartsWith("CLAUDE_", StringComparison.OrdinalIgnoreCase) && !k.Equals("CLAUDE_CONFIG_DIR", StringComparison.OrdinalIgnoreCase) && !k.Equals("CLAUDE_CODE_SSE_PORT", StringComparison.OrdinalIgnoreCase)) other.Add(k);
    }
    other.Sort(StringComparer.OrdinalIgnoreCase);
    Note("start pid=" + Process.GetCurrentProcess().Id + " settings=" + (settings != null) + " model=" + Value(a, "--model") + " mcp-config=" + (mcp != null) + " strict=" + (Array.IndexOf(a, "--strict-mcp-config") >= 0) + " prompt=" + (prompt != null) + " sse-port=" + !string.IsNullOrEmpty(port) + " env: autoupdater-off=" + (Environment.GetEnvironmentVariable("DISABLE_AUTOUPDATER") == "1") + " updates-off=" + (Environment.GetEnvironmentVariable("DISABLE_UPDATES") == "1") + " anthropic=" + anthropic + " oauth-token=" + (Environment.GetEnvironmentVariable("CLAUDE_CODE_OAUTH_TOKEN") != null) + " claude-other=" + other.Count + (other.Count > 0 ? " (" + string.Join(",", other.ToArray()) + ")" : ""));
    if (Has("trust-ask") && !Has("trusted") && !Trust()) { Note("trust: No, exit"); return 1; }
    Console.TreatControlCAsInput = true;
    Out("\u001b[2J\u001b[H> \n  ? for shortcuts\n");
    Dictionary<string, object> hooks = Hooks(settings);
    Hook(hooks, "SessionStart", "\"source\":\"startup\"");
    if (!string.IsNullOrEmpty(port)) { Thread t = new Thread(() => Ide(port)); t.IsBackground = true; t.Start(); }
    if (mcp != null) Mcp(mcp);
    if (prompt != null) {
      Hook(hooks, "UserPromptSubmit", "\"prompt\":\"(fake)\"");
      if (Has("permission")) {
        Hook(hooks, "PermissionRequest", "\"tool_name\":\"Bash\",\"tool_input\":{\"command\":\"echo drill\"}");
        Out("\n Bash command\n   echo drill\n Do you want to proceed?\n \u276f 1. Yes\n   2. No, and tell Claude what to do differently (esc)\n");
        Note("asked for permission");
      } else {
        Out("\n ready\n");
        Hook(hooks, "Stop", "\"stop_hook_active\":false,\"last_assistant_message\":\"ready\\n\\nSTATUS: verified\\nARTIFACT: none\\nEVIDENCE: none\\nBLOCKERS: none\\nNEXT_ACTION: none\"");
      }
    }
    if (Has("screen-drill")) { Thread d = new Thread(ScreenAsk); d.IsBackground = true; d.Start(); }
    Keys();
    return 0;
  }
  static void Keys() {
    DateTime last = DateTime.MinValue;
    while (true) {
      ConsoleKeyInfo k;
      try { k = Console.ReadKey(true); } catch (Exception) { Thread.Sleep(Timeout.Infinite); return; }
      bool ctrlC = k.Key == ConsoleKey.C && (k.Modifiers & ConsoleModifiers.Control) != 0;
      if (!ctrlC) { Note(Has("permission") || Has("show-permission") ? "key while asked" : "key"); continue; }
      if (Has("show-permission")) Note("ctrl-c while asked");
      if ((DateTime.Now - last).TotalMilliseconds < 1500) { Note("ctrl-c twice: exit"); Environment.Exit(0); }
      last = DateTime.Now; Note("ctrl-c once");
      Out("\n Press Ctrl-C again to exit\n");
    }
  }
  static void ScreenAsk() {
    while (!Has("show-permission")) Thread.Sleep(100);
    Out("\n Bash command\n   echo drill\n Do you want to proceed?\n > 1. Yes\n   2. No, and tell Claude what to do differently (esc)\n");
    Note("screen: permission shown (no hook)");
  }
  static bool Trust() {
    string[] opts = { "No, exit", "Yes, I trust this folder" };
    int sel = 0;
    while (true) {
      StringBuilder o = new StringBuilder("\u001b[2J\u001b[H Accessing workspace:\n\n " + Environment.CurrentDirectory + "\n\n Quick safety check: Is this a project you created or one you trust?\n\n");
      for (int i = 0; i < opts.Length; i++) o.Append((i == sel ? " \u276f " : "   ") + opts[i] + "\n");
      o.Append("\n Enter to confirm \u00b7 Esc to cancel\n");
      Out(o.ToString());
      ConsoleKeyInfo k;
      try { k = Console.ReadKey(true); } catch (Exception) { return false; }
      if (k.Key == ConsoleKey.DownArrow) sel = 1;
      else if (k.Key == ConsoleKey.UpArrow) sel = 0;
      else if (k.Key == ConsoleKey.Enter) {
        if (sel == 0) return false;
        File.WriteAllText(Path.Combine(Dir, "trusted"), "", Utf8); Note("trust: Yes"); return true;
      }
    }
  }
  static Dictionary<string, object> Hooks(string file) {
    if (file == null || !File.Exists(file)) return null;
    try {
      Dictionary<string, object> root = new JavaScriptSerializer().DeserializeObject(File.ReadAllText(file, Utf8)) as Dictionary<string, object>;
      return root != null && root.ContainsKey("hooks") ? root["hooks"] as Dictionary<string, object> : null;
    } catch (Exception e) { Note("settings: " + e.GetType().Name); return null; }
  }
  static void Hook(Dictionary<string, object> hooks, string ev, string fields) {
    if (hooks == null || !hooks.ContainsKey(ev)) { Note("hook " + ev + ": none in the settings"); return; }
    string json = "{\"session_id\":\"" + Sid + "\",\"transcript_path\":\"\",\"cwd\":\"" + Esc(Environment.CurrentDirectory) + "\",\"hook_event_name\":\"" + ev + "\"," + fields + "}";
    foreach (object e in (object[])hooks[ev]) {
      Dictionary<string, object> entry = e as Dictionary<string, object>;
      if (entry == null || !entry.ContainsKey("hooks")) continue;
      foreach (object h in (object[])entry["hooks"]) {
        Dictionary<string, object> hd = h as Dictionary<string, object>;
        if (hd == null || !hd.ContainsKey("command")) continue;
        ProcessStartInfo psi = new ProcessStartInfo((string)hd["command"], hd.ContainsKey("args") ? Quote((object[])hd["args"]) : "");
        psi.UseShellExecute = false; psi.CreateNoWindow = true;
        psi.RedirectStandardInput = true; psi.RedirectStandardOutput = true; psi.RedirectStandardError = true;
        try {
          Process p = Process.Start(psi);
          p.StandardOutput.ReadToEndAsync(); p.StandardError.ReadToEndAsync();
          Put(p.StandardInput.BaseStream, json); p.StandardInput.BaseStream.Close();
          bool done = p.WaitForExit(15000);
          if (!done) { try { p.Kill(); } catch (Exception) { } }
          Note("hook " + ev + ": " + (done ? "exit " + p.ExitCode : "killed after 15 s") + ", input preamble " + p.StandardInput.Encoding.GetPreamble().Length + " bytes");
        } catch (Exception x) { Note("hook " + ev + ": " + x.GetType().Name); }
      }
    }
  }
  static void Send(NetworkStream s, string text) {
    byte[] p = Utf8.GetBytes(text); List<byte> f = new List<byte>(); f.Add(0x81);
    if (p.Length < 126) f.Add((byte)(0x80 | p.Length)); else { f.Add((byte)(0x80 | 126)); f.Add((byte)(p.Length >> 8)); f.Add((byte)(p.Length & 0xff)); }
    byte[] mk = Guid.NewGuid().ToByteArray(); for (int i = 0; i < 4; i++) f.Add(mk[i]);
    for (int i = 0; i < p.Length; i++) f.Add((byte)(p[i] ^ mk[i % 4]));
    byte[] all = f.ToArray(); s.Write(all, 0, all.Length);
  }
  static byte[] Exact(NetworkStream s, int n) {
    byte[] b = new byte[n]; int got = 0;
    while (got < n) { int r = s.Read(b, got, n - got); if (r <= 0) throw new EndOfStreamException(); got += r; }
    return b;
  }
  static string Recv(NetworkStream s) {
    byte[] h = Exact(s, 2); long n = h[1] & 0x7f;
    if (n == 126) { byte[] e = Exact(s, 2); n = (e[0] << 8) | e[1]; }
    else if (n == 127) { byte[] e = Exact(s, 8); n = 0; for (int i = 0; i < 8; i++) n = (n << 8) | e[i]; }
    return Utf8.GetString(Exact(s, (int)n));
  }
  static void Ide(string port) {
    try {
      string cfg = Environment.GetEnvironmentVariable("CLAUDE_CONFIG_DIR");
      if (string.IsNullOrEmpty(cfg)) cfg = Path.Combine(Environment.GetEnvironmentVariable("USERPROFILE") ?? "", ".claude");
      Match t = Regex.Match(File.ReadAllText(Path.Combine(Path.Combine(cfg, "ide"), port + ".lock"), Utf8), "\"authToken\"\\s*:\\s*\"([^\"]+)\"");
      ide = new TcpClient("127.0.0.1", int.Parse(port));
      NetworkStream s = ide.GetStream(); s.ReadTimeout = 10000;
      string req = "GET / HTTP/1.1\r\nHost: 127.0.0.1:" + port + "\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Key: " + Convert.ToBase64String(Guid.NewGuid().ToByteArray()) + "\r\nSec-WebSocket-Version: 13\r\nSec-WebSocket-Protocol: mcp\r\nX-Claude-Code-Ide-Authorization: " + t.Groups[1].Value + "\r\n\r\n";
      byte[] rb = Encoding.ASCII.GetBytes(req); s.Write(rb, 0, rb.Length);
      StringBuilder head = new StringBuilder();
      while (!head.ToString().EndsWith("\r\n\r\n")) { int b = s.ReadByte(); if (b < 0) break; head.Append((char)b); }
      if (!head.ToString().StartsWith("HTTP/1.1 101")) { Note("ide: refused"); return; }
      Send(s, "{\"jsonrpc\":\"2.0\",\"id\":0,\"method\":\"initialize\",\"params\":{\"protocolVersion\":\"2025-06-18\",\"capabilities\":{},\"clientInfo\":{\"name\":\"real-runs-fake\",\"version\":\"0\"}}}");
      string reply = Recv(s);
      Note("ide: connected, initialize " + (reply.Contains("protocolVersion") ? "answered" : "not answered"));
      s.ReadTimeout = Timeout.Infinite;
      while (true) Recv(s);
    } catch (Exception e) { Note("ide: " + e.GetType().Name); }
  }
  static int Ask(string line, string want) {
    Put(server.StandardInput.BaseStream, line + "\n");
    System.Threading.Tasks.Task<string> t = server.StandardOutput.ReadLineAsync();
    if (!t.Wait(15000) || t.Result == null) return -1;
    if (want == "\"inputSchema\"") toolCount = Regex.Matches(t.Result, want).Count;
    return t.Result.Contains(want) ? Utf8.GetByteCount(t.Result) + 1 : 0;
  }
  static void Mcp(string file) {
    try {
      Dictionary<string, object> root = new JavaScriptSerializer().DeserializeObject(File.ReadAllText(file, Utf8)) as Dictionary<string, object>;
      foreach (KeyValuePair<string, object> kv in (Dictionary<string, object>)root["mcpServers"]) {
        Dictionary<string, object> sv = (Dictionary<string, object>)kv.Value;
        ProcessStartInfo psi = new ProcessStartInfo((string)sv["command"], sv.ContainsKey("args") ? Quote((object[])sv["args"]) : "");
        psi.UseShellExecute = false; psi.CreateNoWindow = true; psi.RedirectStandardInput = true; psi.RedirectStandardOutput = true;
        psi.StandardOutputEncoding = Utf8;
        if (sv.ContainsKey("env")) foreach (KeyValuePair<string, object> e in (Dictionary<string, object>)sv["env"]) psi.EnvironmentVariables[e.Key] = (string)e.Value;
        server = Process.Start(psi);
        int init = Ask("{\"jsonrpc\":\"2.0\",\"id\":0,\"method\":\"initialize\",\"params\":{\"protocolVersion\":\"2025-06-18\",\"capabilities\":{},\"clientInfo\":{\"name\":\"real-runs-fake\",\"version\":\"0\"}}}", "\"protocolVersion\"");
        Put(server.StandardInput.BaseStream, "{\"jsonrpc\":\"2.0\",\"method\":\"notifications/initialized\"}\n");
        int tools = Ask("{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"tools/list\"}", "\"inputSchema\"");
        Note("mcp " + kv.Key + ": pid " + server.Id + ", initialize answered " + init + " bytes, tools/list answered " + tools + " bytes, " + toolCount + " tools");
        break;
      }
    } catch (Exception e) { Note("mcp: " + e.GetType().Name + " " + e.Message); }
  }
}
'@
    [IO.File]::WriteAllText("$Fake\fake.cs", $src.Replace("__DIR__", $Fake))
    $ps5 = Join-Path $env:SystemRoot "System32\WindowsPowerShell\v1.0\powershell.exe"
    & $ps5 -NoProfile -NonInteractive -Command "Add-Type -TypeDefinition ([IO.File]::ReadAllText('$Fake\fake.cs')) -ReferencedAssemblies System.Web.Extensions -OutputAssembly '$W\fake-bin\claude.exe' -OutputType ConsoleApplication" | Out-Null
    if (-not (Test-Path -LiteralPath "$W\fake-bin\claude.exe")) { throw "real-runs.ps1: the fake claude was not built" }
}
function Fake-Log { @(Get-Content -LiteralPath "$Fake\log.txt" -Encoding utf8 -ErrorAction SilentlyContinue) }

function Scenario-ide {
    Write-Config @("ide-integration = true")
    Info "ide: Claude Code's ide folder for this run: $(Shown $script:LockDir)$(if ($Real) { ' (only the lock named for this run''s port is looked up there)' })"
    if ($NoWindow) { Row "ide" "NOT-RUN (window step: the tab is a dev window's; -NoWindow)"; return }
    Ensure-Claude
    Count-Start "ide"
    Open-Gui 120 32 $script:ClaudePath @("--model", "haiku") $Work
    $s = Wait-NewSession
    if (-not $s) { Fail-Check "ide session" "the dev window made no session"; return }
    $proc = Proc-Of ([int]$s.pid) (Created-Of $s)
    if (-not $proc) { Fail-Check "ide claude" "no claude process for session $($s.id)$(Gone-Note $s.id)"; return }
    $script:Port = $null
    [void](Wait-Until { $m = Log-Match "session $([regex]::Escape($s.id)): editor server on 127\.0\.0\.1:(\d+)"; if ($m) { $script:Port = $m.Groups[1].Value }; [bool]$script:Port } 15000)
    $port = $script:Port
    if ($port) {
        Ok "ide: the dev daemon's editor server for the tab on 127.0.0.1:$port (its log)"
        $script:LockPath = Join-Path $script:LockDir "$port.lock"
        if (Test-Path -LiteralPath $script:LockPath -PathType Leaf) { Ok "ide: the lock file $port.lock is in Claude Code's ide folder (looked up by that name)" } else { Fail-Check "ide lock" "no $port.lock in $(Shown $script:LockDir)" }
        if (-not $Real) {
            $acl = @(& icacls.exe $script:LockPath 2>$null | Where-Object { $_ -match ':\(' })
            if ($acl.Count -eq 1 -and $acl[0].TrimEnd().EndsWith(":(F)") -and $acl[0] -notmatch '\(I\)') { Ok "ide: the lock file has one access entry, the user's (icacls)" } else { Fail-Check "ide lock access" "$($acl.Count) entries: $($acl -join ' / ')" }
        }
    } else { Fail-Check "ide server" "no 'editor server on 127.0.0.1:PORT' line for session $($s.id) in the daemon's log" }
    $kind = Watch-Claude $s.id $proc 120
    if (-not (Outcome $kind $proc "ide")) { return }
    Ok "ide: Claude Code's prompt in the dev window's tab"
    Check-FakeEnv "ide"
    Drill-Screen "ide"
    if ($port) {
        $re = "session $([regex]::Escape($s.id)): editor connection \d+\s*$"
        if (Wait-Until { [bool](Log-Match $re) -or [bool](Asked-Now $s.id) } 60000) {
            if (Log-Match $re) { Ok "ide: Claude Code connected to the editor server with the lock's token (the daemon's log)" }
        } else { Fail-Check "ide connect" "no 'editor connection' line for session $($s.id) within 60 s" }
        if (-not $Real) { if (Wait-Until { @(Fake-Log | Where-Object { $_ -match '^ide: connected, initialize answered' }).Count -gt 0 } 10000) { Ok "ide: the fake's editor connection got its initialize answered" } else { Fail-Check "ide fake" "$((Fake-Log | Where-Object { $_ -match '^ide' }) -join ' / ')" } }
    }
    $asked = Asked-Now $s.id
    if ($asked) { [void](End-Claude $proc); Fail-Check "ide permission" "Claude Code asked for permission ($asked): nothing was pressed, claude was ended by its process handle"; Row "ide" "FAIL (asked for permission)"; return }
    if (End-Claude $proc) { Ok "ide: claude ended by its process handle" } else { Fail-Check "ide end" "claude still runs 10 s after it was ended" }
    if ($script:LockPath) {
        if (Wait-Until { -not (Test-Path -LiteralPath $script:LockPath) } 10000) { Ok "ide: the lock file is gone once claude ended" } else { Fail-Check "ide lock gone" "$port.lock is still there 10 s after claude ended" }
    }
    if ($port) {
        if (Log-Match "session $([regex]::Escape($s.id)): editor connection \d+ closed") { Ok "ide: the editor connection closed (the daemon's log)" } else { Fail-Check "ide closed" "no 'editor connection N closed' line" }
    }
    Stop-Gui
    if ($script:LockPath) {
        if (-not (Test-Path -LiteralPath $script:LockPath)) { Ok "ide: still no lock file after the dev daemon ended" } else { Fail-Check "ide lock after" "the lock file is back after the daemon ended" }
        $script:LockPath = $null
    }
}

function Scenario-ctrlc {
    Write-Config @()
    if ($NoWindow) { Row "ctrlc" "NOT-RUN (window step: claude is typed in a dev window's cmd tab; -NoWindow)"; return }
    Ensure-Claude
    Open-Gui 120 32 "cmd.exe" @() $Work
    $s = Wait-NewSession
    if (-not $s) { Fail-Check "ctrlc session" "the dev window made no session"; return }
    $sh = Proc-Of ([int]$s.pid) (Created-Of $s)
    if (-not $sh) { Fail-Check "ctrlc shell" "no cmd.exe process for session $($s.id)"; return }
    if (-not (Wait-Until { (Screen-Text $s.id) -match '>\s*$' } 15000)) { Fail-Check "ctrlc shell" "no cmd prompt in the tab: $(Fake-Tail $s.id)"; return }
    $proxy = "$env:HAETTY_STATE_DIR\run\bin\claude.exe"
    Count-Start "ctrlc"
    Keys "claude --model haiku{ENTER}" 1500
    $script:Found = $null
    [void](Wait-Until { $script:Found = @(Tree-Of $sh.Id $sh.StartTime | Where-Object { $_.ExecutablePath -and $_.ExecutablePath -ieq $script:ClaudePath }) | Select-Object -First 1; [bool]$script:Found } 20000)
    if (-not $script:Found) { Fail-Check "ctrlc start" "no claude under the cmd tab within 20 s: $(Fake-Tail $s.id)"; return }
    $cp = Proc-Of ([int]$script:Found.ProcessId) $sh.StartTime
    if (-not $cp) { Fail-Check "ctrlc claude" "the claude under the cmd tab ended before it could be watched"; return }
    $chain = @(Tree-Of $sh.Id $sh.StartTime | Where-Object { $_.ExecutablePath -and $_.ExecutablePath -ieq $proxy })
    if ($chain.Count -and [int]$script:Found.ParentProcessId -eq [int]$chain[0].ProcessId) { Ok "ctrlc: the typed claude went through the tab's claude proxy (cmd.exe > the proxy's claude.exe > claude)" } else { Fail-Check "ctrlc proxy" "the claude under the tab is not the proxy's child" }
    $cl = "$($script:Found.CommandLine)"
    if ($cl -match '(^|\s)"?--settings"?\s' -and $cl.IndexOf("$env:HAETTY_STATE_DIR\", [StringComparison]::OrdinalIgnoreCase) -ge 0) { Ok "ctrlc: the claude it started has --settings in the dev run folder on its command line" } else { Fail-Check "ctrlc settings" "no --settings into the dev run folder on claude's command line" }
    $kind = Watch-Claude $s.id $cp 120
    if (-not (Outcome $kind $cp "ctrlc")) { return }
    Ok "ctrlc: Claude Code's prompt in the cmd tab"
    Check-FakeEnv "ctrlc"
    Drill-Screen "ctrlc"
    Start-Sleep -Seconds 3
    $asked = Asked-Now $s.id
    if ($asked) { [void](End-Claude $cp); Fail-Check "ctrlc permission" "Claude Code asked for permission ($asked): nothing was pressed, claude was ended by its process handle"; Row "ctrlc" "FAIL (asked for permission)"; return }
    $before = Screen-Kind (Screen-Text $s.id)
    if ($before -ne "prompt") { [void](End-Claude $cp); Fail-Check "ctrlc screen" "the screen is not Claude Code's prompt ($(if ($before) { $before } else { 'no known screen' })): no Ctrl+C was sent, claude was ended by its process handle"; Row "ctrlc" "FAIL (not at Claude Code's prompt)"; return }
    Keys "^c" 400
    Keys "^c" 1500
    if ($cp.WaitForExit(10000)) { Ok "ctrlc: Ctrl+C twice ended Claude Code" } else { Fail-Check "ctrlc exit" "claude still runs 10 s after Ctrl+C twice: $(Fake-Tail $s.id)"; [void](End-Claude $cp); return }
    if (Wait-Until { @((Screen-Text $s.id) -split "`r?`n" | Where-Object { $_.Trim() }) | Select-Object -Last 1 | Where-Object { $_ -match '>\s*$' } } 8000) { Ok "ctrlc: the shell's prompt is back" } else { Fail-Check "ctrlc prompt" "no cmd prompt after claude ended: $(Fake-Tail $s.id)" }
    Keys "set /a 6*7{ENTER}" 800
    if (Wait-Until { @((Screen-Text $s.id) -split "`r?`n" | Where-Object { $_.Trim() -eq "42" }).Count -gt 0 } 6000) { Ok "ctrlc: a line typed right after reached the shell (set /a 6*7 printed 42)" } else { Fail-Check "ctrlc typed" "the shell did not answer the line typed after claude ended: $(Fake-Tail $s.id)" }
    $left = @(Tree-Of $sh.Id $sh.StartTime | Where-Object { $_.ExecutablePath -and ($_.ExecutablePath -ieq $script:ClaudePath -or $_.ExecutablePath -ieq $proxy) })
    if (-not $left.Count) { Ok "ctrlc: no claude process of the tab is left" } else { Fail-Check "ctrlc left" "$($left.Count) claude process(es) of the tab still run" }
}

function Scenario-mcp {
    $cfg = "$W\mcp.json"
    $mcpEnv = [ordered]@{ HAETTY_INSTANCE = "dev"; HAETTY_SOCKET = $env:HAETTY_SOCKET; HAETTY_STATE_DIR = $env:HAETTY_STATE_DIR; HAETTY_CONFIG_DIR = $env:HAETTY_CONFIG_DIR }
    $doc = [ordered]@{ mcpServers = [ordered]@{ "haetty-dev" = [ordered]@{ type = "stdio"; command = $Exe; args = @("mcp"); env = $mcpEnv } } }
    [IO.File]::WriteAllText($cfg, ($doc | ConvertTo-Json -Depth 6), (New-Object Text.UTF8Encoding $false))
    $cal = Measure-Mcp $mcpEnv
    if ($cal.InitOk -and $cal.ToolCount -gt 0) { Ok "mcp: haetty mcp answers this script's initialize ($($cal.InitBytes) bytes) and tools/list ($($cal.ToolCount) tools, $($cal.ToolsBytes) bytes)" } else { Fail-Check "mcp calibration" "initialize answered: $($cal.InitOk); tools: $($cal.ToolCount)" }
    $byBytes = $cal.InitOk -and $cal.Written -eq ($cal.InitBytes + $cal.ToolsBytes)
    if (-not $byBytes) { Fail-Check "mcp handshake" "the written-bytes counter ($($cal.Written)) is not the $($cal.InitBytes + $cal.ToolsBytes) bytes received: the handshake could not be shown, so no claude was started"; return }
    Info "mcp: the process's written-bytes counter ($($cal.Written)) equals the bytes this script received: it stands for the handshake below"
    if ($NoWindow -and $Real) { Row "mcp" "NOT-RUN (window step: the tab is a dev window's; -NoWindow)"; return }
    $cargs = @("--model", "haiku", "--mcp-config", $cfg, "--strict-mcp-config")
    Info "mcp: --strict-mcp-config (Claude Code's CLI reference: only the servers given by --mcp-config load)"
    Ensure-Claude
    if ($NoWindow) {
        Write-Config @("worker-command = $script:ClaudePath $(($cargs | Where-Object { $_ -ne '--model' -and $_ -ne 'haiku' }) -join ' ')")
        Make-Repo; Ensure-Daemon
        Count-Start "mcp"
        $r = Run-Cli @("task", "new", "--title", "mcp check", "--model", "haiku", "--repo", $Repo, "--json") -Cwd $Repo
        $j = $null; try { $j = $r.out | ConvertFrom-Json } catch {}
        if (-not $j -or -not $j.session) { Fail-Check "mcp task" "task new: exit $($r.rc) $($r.err)"; return }
        Info "mcp: -NoWindow with the fake: the tab is a detached session made by haetty task new with the same arguments"
        $s = Session-Of $j.session; $script:Seen += $j.session
    } else {
        Write-Config @()
        Count-Start "mcp"
        Open-Gui 120 32 $script:ClaudePath $cargs $Work
        $s = Wait-NewSession
    }
    if (-not $s) { Fail-Check "mcp session" "no session"; return }
    $proc = Proc-Of ([int]$s.pid) (Created-Of $s)
    if (-not $proc) { Fail-Check "mcp claude" "no claude process for session $($s.id)$(Gone-Note $s.id)"; return }
    $kind = Watch-Claude $s.id $proc 120 -Detached:$NoWindow
    if ($kind -eq "trust-detached") { $script:Unready = $null; [void](End-Claude $proc); Row "mcp" "NOT-RUN (the folder-trust question in a detached session needs a window: -NoWindow)"; return }
    if (-not (Outcome $kind $proc "mcp")) { return }
    Ok "mcp: Claude Code's prompt"
    Check-FakeEnv "mcp"
    Drill-Screen "mcp"
    $script:McpProc = $null
    [void](Wait-Until { $script:McpProc = @(Tree-Of $proc.Id $proc.StartTime | Where-Object { $_.ExecutablePath -ieq $Exe }) | Select-Object -First 1; [bool]$script:McpProc } 30000)
    $mp = $script:McpProc
    if (-not $mp) { Fail-Check "mcp child" "no $Exe started under claude within 30 s"; [void](End-Claude $proc); return }
    $mline = "$($mp.CommandLine)".Trim()
    $direct = [int]$mp.ParentProcessId -eq $proc.Id
    $via = if ($direct) { "as claude's child" } else { "under claude, through pid $($mp.ParentProcessId) ($((Get-CimInstance Win32_Process -Filter "ProcessId = $($mp.ParentProcessId)" -ErrorAction SilentlyContinue).Name))" }
    [IO.File]::WriteAllText("$W\mcp-process.txt", "pid $($mp.ProcessId)`nstarted $($mp.CreationDate.ToString('o'))`nparent $($mp.ParentProcessId)$(if ($direct) { ' (claude)' })`nclaude $($proc.Id)`ncommand line $mline`n")
    if ($mline -match '\s"?mcp"?$') { Ok "mcp: haetty mcp runs $via (pid $($mp.ProcessId), started $($mp.CreationDate.ToString('HH:mm:ss.fff')), command line in mcp-process.txt)" } else { Fail-Check "mcp command line" "the process's command line does not end with mcp (mcp-process.txt)" }
    $mproc = Proc-Of ([int]$mp.ProcessId) $proc.StartTime
    $script:McpWritten = 0
    $enough = Wait-Until { $x = Get-CimInstance Win32_Process -Filter "ProcessId = $($mp.ProcessId)" -ErrorAction SilentlyContinue; $script:McpWritten = if ($x) { [int64]$x.WriteTransferCount } else { 0 }; $script:McpWritten -ge $cal.InitBytes } 30000
    if ($enough) { Ok "mcp: haetty mcp wrote $script:McpWritten bytes to claude, at least its initialize answer ($($cal.InitBytes)): the handshake (indirect)" } else { Fail-Check "mcp handshake" "haetty mcp wrote $script:McpWritten bytes, less than its initialize answer ($($cal.InitBytes))" }
    if ($script:McpWritten -ge $cal.InitBytes + $cal.ToolsBytes) { Info "mcp: enough bytes for the tools/list answer too ($($cal.InitBytes + $cal.ToolsBytes))" }
    if (-not $Real) { if (Wait-Until { @(Fake-Log | Where-Object { $_ -match '^mcp haetty-dev: .*initialize answered \d+ bytes, tools/list answered \d+ bytes, [1-9]\d* tools' }).Count -gt 0 } 10000) { Ok "mcp: the fake's handshake with haetty mcp (initialize and tools/list answered)" } else { Fail-Check "mcp fake" "$((Fake-Log | Where-Object { $_ -match '^mcp' }) -join ' / ')" } }
    Start-Sleep -Seconds 2
    $asked = Asked-Now $s.id
    if ($asked) { [void](End-Claude $proc); Fail-Check "mcp permission" "Claude Code asked for permission ($asked): nothing was pressed, claude was ended by its process handle"; Row "mcp" "FAIL (asked for permission)"; return }
    if (-not (Log-Match 'client \d+ \(mcp\) connected')) { Ok "mcp: no MCP tool was called (the dev daemon saw no mcp client)" } else { Fail-Check "mcp tool call" "the dev daemon saw an mcp client: a tool was called" }
    if (End-Claude $proc) { Ok "mcp: claude ended by its process handle" } else { Fail-Check "mcp end" "claude still runs 10 s after it was ended" }
    if (-not $mproc -or $mproc.WaitForExit(10000)) { Ok "mcp: haetty mcp ended with claude" } else { Fail-Check "mcp left" "haetty mcp still runs 10 s after claude ended"; Stop-ByStart ([int]$mp.ProcessId) $mp.CreationDate }
}

function Scenario-npm {
    if ($Real) {
        $v = Claude-Version
        if (-not $v) { Row "npm" "NOT-RUN (the native claude's version is not known without starting it: give -ClaudeVersion X.Y.Z)"; return }
        $why = Npm-Install $v "@anthropic-ai/claude-code@$v" "$W\npm"
        if ($why) { Row "npm" "NOT-RUN ($why)"; return }
        Ok "npm: @anthropic-ai/claude-code@$v installed into the run folder by npm (no install script run; nothing global changed)"
    } else {
        $pkg = "$W\npm-src\package"; New-Item -ItemType Directory -Force $pkg | Out-Null
        [IO.File]::WriteAllText("$pkg\package.json", '{"name":"@anthropic-ai/claude-code","version":"9.9.9","bin":{"claude":"cli.js"}}')
        [IO.File]::WriteAllText("$pkg\cli.js", "#!/usr/bin/env node`nprocess.exit(0)`n")
        & (Join-Path ([Environment]::GetFolderPath("System")) "tar.exe") -czf "$W\npm-src\package.tgz" -C "$W\npm-src" package
        $why = Npm-Install "9.9.9" "$W\npm-src\package.tgz" "$W\npm-check" -Offline
        if ($why) { Fail-Check "npm install step" $why } else { Ok "npm: the install step (the same npm command line, offline from a local package) made claude.cmd without an install script and left npm's global folder unchanged" }
        Fake-Npm
    }
    $shim = "$W\npm\node_modules\.bin\claude.cmd"
    Write-Config @("worker-command = $shim")
    Make-Repo; Ensure-Daemon
    [IO.File]::WriteAllText("$W\brief-npm.md", "Reply with the single word ready. Use no tool: read no file and run no command.`n")
    if ($Real) {
        $idle = Get-HaettyIdleSeconds; $desk = [HW]::InputDesktop()
        if ($idle -lt $script:MinIdle -or $desk -ne "Default") { Row "npm" "NOT-RUN (the desk is not idle any more after the install: last input $idle s ago, input desktop $desk)"; return }
    }
    Count-Start "npm"
    $r = Run-Cli @("task", "new", "--title", "Reply with the word ready", "--brief", "$W\brief-npm.md", "--model", "haiku", "--repo", $Repo, "--json") -Cwd $Repo
    $j = $null; try { $j = $r.out | ConvertFrom-Json } catch {}
    if (-not $j -or -not $j.session) { Fail-Check "npm task" "task new: exit $($r.rc) $($r.err)"; return }
    $script:Seen += $j.session
    $s = Session-Of $j.session
    $wp = if ($s) { Proc-Of ([int]$s.pid) (Created-Of $s) } else { $null }
    if (-not $wp) { Fail-Check "npm worker" "no process for the worker session $($j.session)"; return }
    $wc = Get-CimInstance Win32_Process -Filter "ProcessId = $($wp.Id)" -ErrorAction SilentlyContinue
    $line = "$($wc.CommandLine)"
    if ((Split-Path -Leaf "$($wc.ExecutablePath)") -ieq "cmd.exe" -and $line -match '/e:ON /v:OFF /d /s /c "' -and $line.IndexOf($shim, [StringComparison]::OrdinalIgnoreCase) -ge 0 -and $line -match '--settings') {
        Ok "npm: the worker runs as cmd.exe /e:ON /v:OFF /d /s /c `"...claude.cmd`" with --settings (its command line is not printed: it holds the task)"
    } else { Fail-Check "npm command line" "the worker's program is not cmd.exe /e:ON /v:OFF /d /s /c with npm's claude.cmd and --settings" }
    $script:Cp = $null
    [void](Wait-Until { $script:Cp = @(Tree-Of $wp.Id $wp.StartTime | Where-Object { $_.Name -notin @("cmd.exe", "conhost.exe", "OpenConsole.exe") }) | Select-Object -First 1; [bool]$script:Cp } 20000)
    if (-not $script:Cp) { Fail-Check "npm claude" "no program under the worker's cmd.exe within 20 s"; End-Tree $wp.Id $wp.StartTime; return }
    $cp = Proc-Of ([int]$script:Cp.ProcessId) $wp.StartTime
    if (-not $cp) { Fail-Check "npm claude" "the program under the worker's cmd.exe ended before it could be watched"; End-Tree $wp.Id $wp.StartTime; return }
    Info "npm: the worker's claude is $($script:Cp.Name) (pid $($script:Cp.ProcessId)) under cmd.exe (pid $($wp.Id))"
    $kind = Watch-Claude $j.session $cp 180 -Detached
    if ($kind -eq "trust-detached") {
        if ($NoWindow) { $script:Unready = $null; [void](End-Claude $cp); End-Tree $wp.Id $wp.StartTime; Row "npm" "NOT-RUN (the folder-trust question in the detached worker needs a window: -NoWindow)"; return }
        Info "npm: the worker asks the folder-trust question: shown in a window of its own (HAETTY_ATTACH) to answer it"
        $env:HAETTY_ATTACH = $j.session
        try { Open-Gui 120 36 "" @() $Work } finally { Remove-Item env:HAETTY_ATTACH -ErrorAction SilentlyContinue }
        $kind = Watch-Claude $j.session $cp 120
    }
    if (-not (Outcome $kind $cp "npm")) { End-Tree $wp.Id $wp.StartTime; return }
    Ok "npm: the worker's Claude Code started (its prompt showed)"
    Check-FakeEnv "npm"
    Drill-Screen "npm"
    $script:Ev = @()
    [void](Wait-Until { $script:Ev = Events-Of $j.session; ($script:Ev -contains "turn_end") -or ($script:Ev -contains "ask") } 180000)
    $asked = Asked-Now $j.session
    if ($asked) { [void](End-Claude $cp); End-Tree $wp.Id $wp.StartTime; Fail-Check "npm permission" "Claude Code asked for permission ($asked): nothing was pressed, the worker's claude was ended by its process handle"; Row "npm" "FAIL (asked for permission)"; return }
    if ($script:Ev -contains "turn_end") { Ok "npm: the worker's Stop hook reached the dev daemon (events.log: turn_end)" } else { Fail-Check "npm hooks" "no turn_end for the worker in 180 s (events: $(($script:Ev | Select-Object -Unique) -join ', '))" }
    $s = Session-Of $j.session
    if ($s -and "$($s.claude_session)") { Ok "npm: the worker's SessionStart hook reached the dev daemon (status: claude_session set)" } else { Fail-Check "npm session start" "status shows no claude_session for the worker" }
    $wj = @((Run-Cli @("workers", "--json")).out | ConvertFrom-Json) | Where-Object { $_.id -eq $j.id } | Select-Object -First 1
    $word = "$($wj.state)"
    if ($script:Ev -contains "turn_end" -and $word -in @("verified", "needs_review", "blocked", "no_report")) { Ok "npm: haetty workers --json: $($j.id) is $word after the turn" } else { Fail-Check "npm state" "haetty workers --json: $($j.id) is '$word'$(if ($script:Ev -notcontains 'turn_end') { ' and no turn ended' })" }
    if (End-Claude $cp) { Ok "npm: the worker's claude ended by its process handle" } else { Fail-Check "npm end" "the worker's claude still runs 10 s after it was ended" }
    if (Wait-Until { "$((Session-Of $j.session).state)" -ne "running" } 10000) { Ok "npm: the worker's session ended with it" } else { Fail-Check "npm session" "the worker's session still runs" }
    $left = @(Tree-Of $wp.Id $wp.StartTime)
    if (-not $left.Count) { Ok "npm: no process of the worker is left" } else { Fail-Check "npm left" "$($left.Count) process(es) under the worker's cmd.exe still run"; End-Tree $wp.Id $wp.StartTime }
}

try {
    if ($Real) {
        $script:LockDir = if ($script:Person.CLAUDE_CONFIG_DIR) { Join-Path $script:Person.CLAUDE_CONFIG_DIR "ide" } else { Join-Path $script:Person.USERPROFILE ".claude\ide" }
        $script:ClaudePath = "$W\real-claude-bin\claude.exe"
        Info "real Claude Code: $(Shown $Claude) (started only as its copy in the run folder); the dev window keeps the person's profile variables"
    } else {
        $script:LockDir = "$env:CLAUDE_CONFIG_DIR\ide"
        Fake-Build
        $script:ClaudePath = if ($Claude) { $Claude } else { "$W\fake-bin\claude.exe" }
        if ($FakeTrust -or -not $NoWindow) { [IO.File]::WriteAllText("$Fake\trust-ask", "") }
        if ($PermissionDrill) { [IO.File]::WriteAllText("$Fake\permission", "") }
        if ($ScreenDrill) { [IO.File]::WriteAllText("$Fake\screen-drill", "") }
        Info "fake claude: $script:ClaudePath"
    }
    $env:PATH = "$(Split-Path $script:ClaudePath);$env:PATH"
    Set-HaettyClaudeGuard
    if ($Real) { Use-PersonProfile }
    $dropped = @(Get-ChildItem env: | Where-Object { ($_.Name -like 'ANTHROPIC_*' -or $_.Name -like 'CLAUDE_*') -and $_.Name -ne 'CLAUDE_CONFIG_DIR' } | ForEach-Object { $_.Name } | Sort-Object)
    foreach ($n in $dropped) { Remove-Item -LiteralPath "env:$n" }
    if ($dropped.Count) { Info "not passed to the dev instance (names only): $($dropped -join ', ')" }
    $env:DISABLE_AUTOUPDATER = "1"; $env:DISABLE_UPDATES = "1"
    foreach ($n in $Selected) {
        $why = Gate
        if ($why) { Row $n "NOT-RUN ($why)"; continue }
        $script:Rows[$n] = $null
        $failedBefore = (Get-HaettyFailed); $script:FailNames = @(); $script:Unready = $null
        if (-not $Real) { Remove-Item -LiteralPath "$Fake\show-permission" -ErrorAction SilentlyContinue }
        Write-Host "== $n"
        try { & "Scenario-$n" } catch {
            if ("$($_.Exception.Message)".StartsWith("NOTRUN: ")) { Row $n "NOT-RUN ($($_.Exception.Message.Substring(8)))" } else { Scenario-Error $_ }
        } finally { try { Stop-Gui } catch { Scenario-Error $_ } }
        if ($script:Unready) {
            if (-not $script:Halt) { $script:Halt = "the claude started for $n never reached its prompt" }
            Info "no further claude start in this run: $script:Halt"
            $script:Unready = $null
        }
        if (-not $script:Rows[$n]) { Row $n $(if ((Get-HaettyFailed) -eq $failedBefore) { "PASS" } else { "FAIL ($($script:FailNames -join ', '))" }) }
    }
} catch { Script-Error $_ } finally {
    try { Stop-Gui } catch {}
    $left = @(Get-CimInstance Win32_Process -ErrorAction SilentlyContinue | Where-Object { $_.ExecutablePath -and $_.ExecutablePath.StartsWith("$W\", [StringComparison]::OrdinalIgnoreCase) })
    foreach ($leftover in $left) { Stop-ByStart ([int]$leftover.ProcessId) $leftover.CreationDate }
    if ($left.Count) { Info "stopped $($left.Count) leftover process(es) of the run folder by PID and start time" }
}
Write-Host ""
Write-Host "real-runs: claude starts $script:Runs of at most $MaxRuns ($(if ($Real) { 'the real Claude Code' } else { 'fakes' })); nothing else started claude; folder-trust questions answered $script:TrustAnswers"
foreach ($k in $script:Rows.Keys) { Write-Host ("  {0,-6} {1}" -f $k, $script:Rows[$k]) }
$ran = @($script:Rows.Values | Where-Object { "$_" -notmatch '^NOT-RUN' }).Count
Total "real-runs"
if (-not $ran -and -not (Get-HaettyFailed)) { exit 77 }
exit (Get-HaettyFailed)
