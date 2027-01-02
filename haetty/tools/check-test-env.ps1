param([string]$Root = (Join-Path $PSScriptRoot ".."), [string[]]$Extra = @(), [switch]$NoExempt)
$ErrorActionPreference = "Stop"
$Root = (Resolve-Path -LiteralPath $Root).ProviderPath
$Asts = "System.Management.Automation.Language."
$Pairs = @(
    @("ProgramFiles", "ProgramW6432", "a new 64-bit process takes ProgramFiles from ProgramW6432"),
    @("CommonProgramFiles", "CommonProgramW6432", "a new 64-bit process takes CommonProgramFiles from CommonProgramW6432"),
    @("USERPROFILE", "HOME", "Git takes the profile from HOME, haetty and Windows' ssh.exe from USERPROFILE")
)
$Exempt = @(
    @{ File = "scripts\e2e\windows\sshd.ps1"; Unit = "remote"; Name = "USERPROFILE"
        Why = "the SetEnv of a login under the test sshd: MSYS's login sets HOME itself, Test-TestSshdLogin checks it is the fixture's" },
    @{ File = "scripts\e2e\windows\sshd.ps1"; Unit = "ListenerEnvironment"; Name = "ProgramFiles"
        Why = "the test sshd's environment, built from nothing (-OnlyEnvironment and the job's own block): without ProgramW6432 the given ProgramFiles stays, and Test-TestSshdLogin checks a login's cmd.exe sees it" },
    @{ File = "scripts\e2e\windows\sessions.ps1"; Unit = "Read-List"; Name = "HOME"
        Why = "a call's change on top of the guarded environment (USERPROFILE already the run's): which of HOME and USERPROFILE haetty takes for ~/.claude is what it checks" },
    @{ File = "scripts\e2e\windows\remote.ps1"; Unit = "local"; Name = "HOME"
        Why = "the unit test's changes on top of the guarded environment: USERPROFILE stays the run's (Set-HaettyClaudeGuard ran before), HOME is the fixture's client home" },
    @{ File = "scripts\e2e\windows\remote.ps1"; Unit = "e"; Name = "HOME"
        Why = "Remote-Cli: USERPROFILE comes in the loop over the fixture's RemoteEnv right after (sshd.ps1: USERPROFILE = the remote home, the same folder as HOME), a name the check cannot see" },
    @{ File = "scripts\e2e\windows\git-remote.ps1"; Unit = "e"; Name = "HOME"
        Why = "Remote-Sessions: USERPROFILE comes in the loop over the fixture's RemoteEnv right after (sshd.ps1: USERPROFILE = the remote home, the same folder as HOME), a name the check cannot see" }
)
$NoGuard = [ordered]@{
    "scripts\e2e\windows\count.ps1" = "the pass and fail counts; it starts nothing"
    "scripts\e2e\windows\idle.ps1" = "the desktop's idle time; it starts nothing"
    "scripts\e2e\windows\leftovers.ps1" = "lists processes and run folders at a catch-up's start and end; it starts nothing"
    "scripts\e2e\windows\soak-verdict.ps1" = "reads a soak's samples; it starts nothing"
    "scripts\e2e\windows\test-own.ps1" = "own.ps1's self-test; it starts cmd.exe and ping.exe, no haetty"
    "scripts\e2e\windows\test-idle.ps1" = "idle.ps1's self-test; it starts no haetty"
    "scripts\e2e\windows\test-kit.ps1" = "kit.ps1's self-test; it starts no haetty"
    "scripts\e2e\windows\terminal-starts.ps1" = "reads the Windows log for starts of Windows Terminal; it starts no program"
    "scripts\e2e\windows\test-soak-verdict.ps1" = "soak-verdict.ps1's self-test; it starts no haetty"
    "scripts\e2e\windows\quiet.ps1" = "Start-Quiet, dot-sourced by lib.ps1, daemon-crash.ps1 and daemon-kill-shells.ps1, which guard before they start a window; it starts only what its caller gives"
    "scripts\e2e\windows\own.ps1" = "finds, holds and ends processes that the calling script started; it starts nothing"
    "scripts\e2e\windows\real-claude.ps1" = "functions dot-sourced by real-claude-check.ps1 after New-HaettyRun"
    "scripts\e2e\windows\remote-install-lib.ps1" = "functions dot-sourced by remote-install.ps1 and remote-install-win.ps1, which call New-HaettyRun before they use them"
    "scripts\e2e\windows\shared-read.ps1" = "reads a file another program writes; dot-sourced by scripts that guard; it starts nothing"
    "scripts\e2e\windows\sshd.ps1" = "the test sshd, dot-sourced by scripts that guard; Test-TestSshdLogin refuses a login whose Claude Code folder is outside the fixture"
    "scripts\test-guard.ps1" = "defines the guard; Stop-HaettyDaemon runs in scripts that called it"
    "scripts\test-guard-selftest.ps1" = "the guard's self-test: its haetty.exe is a planted file that is no program, and its children call the guard"
    "tools\test-heavy.ps1" = "its `$exe is the job's powershell.exe, not haetty"
    "tools\build.ps1" = "runs the built haetty only with --version, which reads no Claude Code folder"
    "tools\overnight-soak.ps1" = "runs haetty only with --version; the e2e scripts it starts guard themselves"
    "tools\windows-catchup.ps1" = "runs haetty only with --version; the e2e scripts it starts guard themselves"
    "tools\install-stable.ps1" = "the person's install of the stable haetty, not a test"
    "tools\dev-run.ps1" = "the person's dev instance beside the stable one, with the person's own Claude Code folder, as tools/dev-run.sh"
}
$GuardCalls = "Set-HaettyClaudeGuard", "New-HaettyRun", "Enter-HaettyTestEnv"
$HaettyCalls = "Start-Gui", "Open-Gui", "Run-Haetty", "Start-Cli", "Run-Cli"
$RealCheckKeys = "HAETTY_CONFIG_DIR", "HAETTY_STATE_DIR", "APPDATA", "LOCALAPPDATA", "USERPROFILE", "HOME", "CLAUDE_CONFIG_DIR", "XDG_CONFIG_HOME", "XDG_STATE_HOME"
$RealPat = '\bHAETTY_REAL_(HOME|HOMEVAR|APPDATA|LOCALAPPDATA)\b'
$FallbackPairs = @(
    @("APPDATA", "HAETTY_CONFIG_DIR", "paths::config_dir falls back to temp_dir outside the run directory"),
    @("LOCALAPPDATA", "HAETTY_STATE_DIR", "paths::state_dir falls back to temp_dir outside the run directory")
)
$RealExempt = @(
    @{ File = "scripts\e2e\windows\real-runs.ps1"; Unit = "script:Person"
        Why = "RULES #150's -Real exception for Claude Code's own login; New-HaettyRun keeps HAETTY_CONFIG_DIR and HAETTY_STATE_DIR inside the run folder" }
)
$skip = @("tools\check-test-env.ps1", "tools\test-check-test-env.ps1")

function Is($Node, [string]$Type) { $null -ne $Node -and $Node.GetType().FullName -eq ($Asts + $Type) }
function Show-Path([string]$File) {
    if ($File.StartsWith($Root + "\", [StringComparison]::OrdinalIgnoreCase)) { $File.Substring($Root.Length + 1) } else { $File }
}
function Get-Const($Node) {
    if ((Is $Node "StringConstantExpressionAst") -or (Is $Node "ExpandableStringExpressionAst" -and -not $Node.NestedExpressions.Count)) { return $Node.Value }
    $null
}
function Get-Unit($Hash) {
    $p = $Hash.Parent
    while ($p -and -not (Is $p "AssignmentStatementAst") -and -not (Is $p "HashtableAst") -and -not (Is $p "CommandAst")) { $p = $p.Parent }
    if (Is $p "AssignmentStatementAst") {
        $l = $p.Left
        if (Is $l "ConvertExpressionAst") { $l = $l.Child }
        if (Is $l "VariableExpressionAst") { return $l.VariablePath.UserPath }
        if (Is $l "MemberExpressionAst") { return $l.Member.Extent.Text }
    }
    if (Is $p "HashtableAst") {
        foreach ($kv in $p.KeyValuePairs) { if ($kv.Item2.Extent.StartOffset -le $Hash.Extent.StartOffset -and $kv.Item2.Extent.EndOffset -ge $Hash.Extent.EndOffset) { return (Get-Const $kv.Item1) } }
    }
    if (Is $p "CommandAst") { return "$($p.GetCommandName())" }
    ""
}
function Is-ChildEnv($Node) { (Is $Node "MemberExpressionAst") -and $Node.Member.Extent.Text -in "Environment", "EnvironmentVariables" }
function Is-NullAst($Node) { $null -ne $Node -and $Node.Extent.Text.Trim() -ieq '$null' }
function Get-ElementConsts($Node) {
    if (Is $Node "ArrayLiteralAst") { return @($Node.Elements | ForEach-Object { Get-ElementConsts $_ }) }
    if (Is $Node "ArrayExpressionAst") { return @($Node.SubExpression.Statements | ForEach-Object { Get-ElementConsts $_ }) }
    if (Is $Node "ParenExpressionAst") { return @(Get-ElementConsts $Node.Pipeline) }
    if ((Is $Node "PipelineAst") -and $Node.PipelineElements.Count -eq 1) { return @(Get-ElementConsts $Node.PipelineElements[0]) }
    if (Is $Node "CommandExpressionAst") { return @(Get-ElementConsts $Node.Expression) }
    $c = Get-Const $Node
    if ($null -ne $c) { return @($c) }
    @()
}
function Add-ChildName($Children, $EnvAst, [string]$Name, $At, $Val = $null, [bool]$Removed = $false) {
    if (-not $Name) { return }
    $f = $EnvAst.Parent
    while ($f -and -not (Is $f "FunctionDefinitionAst")) { $f = $f.Parent }
    $key = "$(if ($f) { $f.Extent.StartOffset })|$($EnvAst.Expression.Extent.Text)"
    if (-not $Children.Contains($key)) { $Children[$key] = @{ Name = "$($EnvAst.Expression.Extent.Text)$(if ($f) { " in $($f.Name)" })"; Keys = @{}; Entries = @(); Removed = @{} } }
    if (-not $Children[$key].Keys.ContainsKey($Name)) { $Children[$key].Keys[$Name] = $At }
    if ($null -ne $Val) { $Children[$key].Entries += @{ Key = $Name; At = $At; Val = $Val } }
    if ($Removed -and -not $Children[$key].Removed.ContainsKey($Name)) { $Children[$key].Removed[$Name] = $At }
}

$files = @(Get-ChildItem -LiteralPath (Join-Path $Root "scripts"), (Join-Path $Root "tools") -Recurse -Filter *.ps1 -File |
        Where-Object { $skip -notcontains (Show-Path $_.FullName) } | ForEach-Object { $_.FullName }) + @($Extra | ForEach-Object { (Resolve-Path -LiteralPath $_).ProviderPath })
$found = 0
$used = @{}
foreach ($file in $files) {
    $tokens = $null; $errors = $null
    $ast = [System.Management.Automation.Language.Parser]::ParseFile($file, [ref]$tokens, [ref]$errors)
    if ($errors.Count) { Write-Host "$(Show-Path $file):$($errors[0].Extent.StartLineNumber): does not parse: $($errors[0].Message)"; exit 2 }
    $rel = Show-Path $file
    $calls = @($ast.FindAll({ param($n) Is $n "CommandAst" }, $true) | ForEach-Object { "$($_.GetCommandName())" })
    $guarded = [bool]@($calls | Where-Object { $GuardCalls -contains $_ }).Count
    $runs = ($rel -like "scripts\e2e\windows\*") -or [bool]@($calls | Where-Object { $HaettyCalls -contains $_ }).Count -or
        [bool]$ast.Find({ param($n) ((Is $n "VariableExpressionAst") -and $n.VariablePath.UserPath -in "Exe", "Headless") -or
                (((Is $n "StringConstantExpressionAst") -or (Is $n "ExpandableStringExpressionAst")) -and $n.Value -match 'haetty(-headless)?\.exe') }, $true)
    if ($NoGuard.Contains($rel) -and -not $NoExempt) {
        if ($guarded -or -not $runs) { Write-Host "$($rel): the entry in `$NoGuard matches nothing (it $(if ($guarded) { 'calls the guard' } else { 'runs no haetty' })): remove it"; $found++ }
    } elseif ($runs -and -not $guarded) {
        $what = if ($rel -like "scripts\e2e\windows\*") { "a Windows e2e script" } else { "runs haetty" }
        Write-Host "$($rel): $what without Set-HaettyClaudeGuard, New-HaettyRun or Enter-HaettyTestEnv: haetty would read the real Claude Code folder (RULES #150; or list it in `$NoGuard with its reason)"
        $found++
    }
    $process = @{}
    $processEntries = @()
    $processRemoved = @{}
    $children = [ordered]@{}
    foreach ($a in $ast.FindAll({ param($n) Is $n "AssignmentStatementAst" }, $true)) {
        $l = $a.Left
        if ((Is $l "VariableExpressionAst") -and $l.VariablePath.DriveName -eq "env") {
            $n = $l.VariablePath.UserPath.Substring(4)
            if (-not $process.ContainsKey($n)) { $process[$n] = $a }
            $processEntries += @{ Key = $n; At = $a; Val = $a.Right }
            if ((Is-NullAst $a.Right) -and -not $processRemoved.ContainsKey($n)) { $processRemoved[$n] = $a }
        } elseif ((Is $l "IndexExpressionAst") -and (Is-ChildEnv $l.Target)) {
            Add-ChildName $children $l.Target (Get-Const $l.Index) $a $a.Right (Is-NullAst $a.Right)
        }
    }
    foreach ($m in $ast.FindAll({ param($n) (Is $n "InvokeMemberExpressionAst") -and $n.Member.Extent.Text -in "Add", "Remove" -and (Is-ChildEnv $n.Expression) }, $true)) {
        if ($m.Arguments.Count) {
            $isRem = $m.Member.Extent.Text -eq "Remove"
            $val = if (-not $isRem -and $m.Arguments.Count -ge 2) { $m.Arguments[1] } else { $null }
            Add-ChildName $children $m.Expression (Get-Const $m.Arguments[0]) $m $val ($isRem -or (Is-NullAst $val))
        }
    }
    foreach ($m in $ast.FindAll({ param($n) (Is $n "InvokeMemberExpressionAst") -and $n.Member.Extent.Text -eq "SetEnvironmentVariable" -and $n.Expression.Extent.Text -match 'Environment\]$' }, $true)) {
        $n = if ($m.Arguments.Count) { Get-Const $m.Arguments[0] } else { $null }
        if ($n) {
            if (-not $process.ContainsKey($n)) { $process[$n] = $m }
            if ($m.Arguments.Count -ge 2) { $processEntries += @{ Key = $n; At = $m; Val = $m.Arguments[1] } }
            if ($m.Arguments.Count -ge 2 -and (Is-NullAst $m.Arguments[1]) -and -not $processRemoved.ContainsKey($n)) { $processRemoved[$n] = $m }
        }
    }
    foreach ($c in $ast.FindAll({ param($n) (Is $n "CommandAst") -and $n.GetCommandName() -in "Set-Item", "si", "New-Item", "ni" }, $true)) {
        foreach ($e in $c.CommandElements) {
            foreach ($v in (Get-ElementConsts $e)) {
                if ($v -match '^env:(.+)$') {
                    $n = $Matches[1]
                    if (-not $process.ContainsKey($n)) { $process[$n] = $c }
                    $processEntries += @{ Key = $n; At = $c; Val = $c }
                }
            }
        }
    }
    foreach ($c in $ast.FindAll({ param($n) (Is $n "CommandAst") -and $n.GetCommandName() -in "Remove-Item", "ri", "del", "erase", "rm" }, $true)) {
        foreach ($e in $c.CommandElements) {
            foreach ($v in (Get-ElementConsts $e)) {
                if ($v -match '^env:(.+)$' -and -not $processRemoved.ContainsKey($Matches[1])) { $processRemoved[$Matches[1]] = $c }
            }
        }
    }
    $units = @(@{ Name = ""; Keys = $process; Entries = $processEntries; Removed = $processRemoved; Hash = $null })
    foreach ($c in $children.Values) { $units += @{ Name = $c.Name; Keys = $c.Keys; Entries = $c.Entries; Removed = $c.Removed; Hash = $null; Child = $true } }
    foreach ($h in $ast.FindAll({ param($n) Is $n "HashtableAst" }, $true)) {
        $keys = @{}; $entries = @(); $rems = @{}
        foreach ($kv in $h.KeyValuePairs) {
            $k = Get-Const $kv.Item1
            if ($k) {
                if (-not $keys.ContainsKey($k)) { $keys[$k] = $kv.Item1 }
                $entries += @{ Key = $k; At = $kv.Item1; Val = $kv.Item2 }
                if ((Is-NullAst $kv.Item2) -and -not $rems.ContainsKey($k)) { $rems[$k] = $kv.Item1 }
            }
        }
        if ($keys.Count) { $units += @{ Name = (Get-Unit $h); Keys = $keys; Entries = $entries; Removed = $rems; Hash = $h } }
    }
    foreach ($u in $units) {
        $names = @($u.Keys.Keys | ForEach-Object { $_.ToUpperInvariant() })
        $where = if ($u.Hash) { "a hashtable$(if ($u.Name) { " ($($u.Name))" })" } elseif ($u.Child) { "a child's environment ($($u.Name))" } else { "the environment" }
        foreach ($p in $Pairs) {
            foreach ($side in @(@($p[0], $p[1]), @($p[1], $p[0]))) {
                if ($names -notcontains $side[0].ToUpperInvariant() -or $names -contains $side[1].ToUpperInvariant()) { continue }
                $at = $u.Keys[($u.Keys.Keys | Where-Object { $_ -ieq $side[0] } | Select-Object -First 1)]
                $ex = if ($u.Hash -and -not $NoExempt) { $Exempt | Where-Object { $_.File -ieq $rel -and $_.Unit -ieq $u.Name -and $_.Name -ieq $side[0] } | Select-Object -First 1 }
                if ($ex) { $used["$($ex.File)|$($ex.Unit)|$($ex.Name)"] = $true; continue }
                $stmt = ($at.Extent.Text -split "`r?`n")[0]
                if ($stmt.Length -gt 120) { $stmt = $stmt.Substring(0, 120) + "…" }
                Write-Host "$($rel):$($at.Extent.StartLineNumber): $where names $($side[0]) without $($side[1]) ($($p[2])) :: $stmt"
                $found++
            }
        }
        if (-not $NoGuard.Contains($rel)) {
            foreach ($entry in $u.Entries) {
                $k = $entry.Key
                if ($RealCheckKeys -notcontains $k.ToUpperInvariant()) { continue }
                if ($entry.Val.Extent.Text -notmatch $RealPat) { continue }
                $rex = if ($u.Hash -and -not $NoExempt) { $RealExempt | Where-Object { $_.File -ieq $rel -and $_.Unit -ieq $u.Name } | Select-Object -First 1 }
                if ($rex) { $used["real|$($rex.File)|$($rex.Unit)"] = $true; continue }
                $at = $entry.At
                $stmt = ($at.Extent.Text -split "`r?`n")[0]
                if ($stmt.Length -gt 120) { $stmt = $stmt.Substring(0, 120) + "…" }
                Write-Host "$($rel):$($at.Extent.StartLineNumber): $where sets $k from HAETTY_REAL_* (haetty would read the real folder; RULES #150) :: $stmt"
                $found++
            }
            foreach ($fp in $FallbackPairs) {
                $remKey = $u.Removed.Keys | Where-Object { $_ -ieq $fp[0] } | Select-Object -First 1
                if (-not $remKey) { continue }
                $hasAlt = [bool](($u.Keys.Keys | Where-Object { $_ -ieq $fp[1] }) -and -not ($u.Removed.Keys | Where-Object { $_ -ieq $fp[1] }))
                if ($hasAlt) { continue }
                $at = $u.Removed[$remKey]
                $stmt = ($at.Extent.Text -split "`r?`n")[0]
                if ($stmt.Length -gt 120) { $stmt = $stmt.Substring(0, 120) + "…" }
                Write-Host "$($rel):$($at.Extent.StartLineNumber): $where removes $remKey without $($fp[1]) ($($fp[2]); RULES #150) :: $stmt"
                $found++
            }
        }
    }
}
$textRoots = @("scripts", "tools", "crates", "docs\code", "docs\dev-commands.md") | ForEach-Object { Join-Path $Root $_ } | Where-Object { Test-Path -LiteralPath $_ }
$texts = @(Get-ChildItem -LiteralPath $textRoots -Recurse -File -Include *.ps1, *.sh, *.rs, *.md | Where-Object { $skip -notcontains (Show-Path $_.FullName) })
foreach ($hit in @($texts | Select-String -Pattern '\bPUBLIC\b.{0,60}haetty-test')) {
    Write-Host "$(Show-Path $hit.Path):$($hit.LineNumber): a test folder under the public folder, where Windows Search adds a rule for every git repository; the default is in Get-HaettyTestBase (scripts\test-guard.ps1) and haetty-testkit :: $($hit.Line.Trim())"
    $found++
}
if (-not $NoExempt) {
    foreach ($ex in $Exempt) {
        if ((Test-Path -LiteralPath (Join-Path $Root $ex.File)) -and -not $used.ContainsKey("$($ex.File)|$($ex.Unit)|$($ex.Name)")) { Write-Host "$($ex.File): the exemption for $($ex.Unit) ($($ex.Name)) matches nothing: remove it"; $found++ }
    }
    foreach ($rex in $RealExempt) {
        if ((Test-Path -LiteralPath (Join-Path $Root $rex.File)) -and -not $used.ContainsKey("real|$($rex.File)|$($rex.Unit)")) { Write-Host "$($rex.File): the real-folder exemption for $($rex.Unit) matches nothing: remove it"; $found++ }
    }
    if ($Root -eq (Resolve-Path -LiteralPath (Join-Path $PSScriptRoot "..")).ProviderPath) {
        foreach ($k in $NoGuard.Keys) { if (-not (Test-Path -LiteralPath (Join-Path $Root $k) -PathType Leaf)) { Write-Host "$($k): the entry in `$NoGuard names no file: remove it"; $found++ } }
    }
}
Write-Host "check-test-env: $($files.Count) files, $found finding(s)"
if ($found) { exit 1 }
exit 0
