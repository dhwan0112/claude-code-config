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
        Why = "Remote-Cli: USERPROFILE comes in the loop over the fixture's RemoteEnv right after (sshd.ps1: USERPROFILE = the remote home, the same folder as HOME), a name the check cannot see" }
)
$NoGuard = [ordered]@{
    "scripts\e2e\windows\count.ps1" = "the pass and fail counts; it starts nothing"
    "scripts\e2e\windows\idle.ps1" = "the desktop's idle time; it starts nothing"
    "scripts\e2e\windows\leftovers.ps1" = "lists processes and run folders at a catch-up's start and end; it starts nothing"
    "scripts\e2e\windows\soak-verdict.ps1" = "reads a soak's samples; it starts nothing"
    "scripts\e2e\windows\test-quiet.ps1" = "quiet.ps1's self-test: its window is a small program of its own; it starts no haetty"
    "scripts\e2e\windows\test-own.ps1" = "own.ps1's self-test; it starts cmd.exe and ping.exe, no haetty"
    "scripts\e2e\windows\test-idle.ps1" = "idle.ps1's self-test; it starts no haetty"
    "scripts\e2e\windows\test-kit.ps1" = "kit.ps1's self-test; it starts no haetty"
    "scripts\e2e\windows\test-soak-verdict.ps1" = "soak-verdict.ps1's self-test; it starts no haetty"
    "scripts\e2e\windows\quiet.ps1" = "Start-Quiet, dot-sourced by lib.ps1, daemon-crash.ps1 and daemon-kill-shells.ps1, which guard before they start a window; it starts only what its caller gives"
    "scripts\e2e\windows\own.ps1" = "finds, holds and ends processes that the calling script started; it starts nothing"
    "scripts\e2e\windows\real-claude.ps1" = "functions dot-sourced by real-claude-check.ps1 after New-HaettyRun"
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
function Add-ChildName($Children, $EnvAst, [string]$Name, $At) {
    if (-not $Name) { return }
    $f = $EnvAst.Parent
    while ($f -and -not (Is $f "FunctionDefinitionAst")) { $f = $f.Parent }
    $key = "$(if ($f) { $f.Extent.StartOffset })|$($EnvAst.Expression.Extent.Text)"
    if (-not $Children.Contains($key)) { $Children[$key] = @{ Name = "$($EnvAst.Expression.Extent.Text)$(if ($f) { " in $($f.Name)" })"; Keys = @{} } }
    if (-not $Children[$key].Keys.ContainsKey($Name)) { $Children[$key].Keys[$Name] = $At }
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
    $children = [ordered]@{}
    foreach ($a in $ast.FindAll({ param($n) Is $n "AssignmentStatementAst" }, $true)) {
        $l = $a.Left
        if ((Is $l "VariableExpressionAst") -and $l.VariablePath.DriveName -eq "env") {
            $n = $l.VariablePath.UserPath.Substring(4); if (-not $process.ContainsKey($n)) { $process[$n] = $a }
        } elseif ((Is $l "IndexExpressionAst") -and (Is-ChildEnv $l.Target)) {
            Add-ChildName $children $l.Target (Get-Const $l.Index) $a
        }
    }
    foreach ($m in $ast.FindAll({ param($n) (Is $n "InvokeMemberExpressionAst") -and $n.Member.Extent.Text -in "Add", "Remove" -and (Is-ChildEnv $n.Expression) }, $true)) {
        if ($m.Arguments.Count) { Add-ChildName $children $m.Expression (Get-Const $m.Arguments[0]) $m }
    }
    foreach ($m in $ast.FindAll({ param($n) (Is $n "InvokeMemberExpressionAst") -and $n.Member.Extent.Text -eq "SetEnvironmentVariable" -and $n.Expression.Extent.Text -match 'Environment\]$' }, $true)) {
        $n = if ($m.Arguments.Count) { Get-Const $m.Arguments[0] } else { $null }
        if ($n -and -not $process.ContainsKey($n)) { $process[$n] = $m }
    }
    foreach ($c in $ast.FindAll({ param($n) (Is $n "CommandAst") -and $n.GetCommandName() -in "Set-Item", "si", "New-Item", "ni" }, $true)) {
        foreach ($e in $c.CommandElements) { $v = Get-Const $e; if ($v -match '^env:(.+)$' -and -not $process.ContainsKey($Matches[1])) { $process[$Matches[1]] = $c } }
    }
    $units = @(@{ Name = ""; Keys = $process; Hash = $null })
    foreach ($c in $children.Values) { $units += @{ Name = $c.Name; Keys = $c.Keys; Hash = $null; Child = $true } }
    foreach ($h in $ast.FindAll({ param($n) Is $n "HashtableAst" }, $true)) {
        $keys = @{}
        foreach ($kv in $h.KeyValuePairs) { $k = Get-Const $kv.Item1; if ($k -and -not $keys.ContainsKey($k)) { $keys[$k] = $kv.Item1 } }
        if ($keys.Count) { $units += @{ Name = (Get-Unit $h); Keys = $keys; Hash = $h } }
    }
    foreach ($u in $units) {
        $names = @($u.Keys.Keys | ForEach-Object { $_.ToUpperInvariant() })
        foreach ($p in $Pairs) {
            foreach ($side in @(@($p[0], $p[1]), @($p[1], $p[0]))) {
                if ($names -notcontains $side[0].ToUpperInvariant() -or $names -contains $side[1].ToUpperInvariant()) { continue }
                $at = $u.Keys[($u.Keys.Keys | Where-Object { $_ -ieq $side[0] } | Select-Object -First 1)]
                $ex = if ($u.Hash -and -not $NoExempt) { $Exempt | Where-Object { $_.File -ieq $rel -and $_.Unit -ieq $u.Name -and $_.Name -ieq $side[0] } | Select-Object -First 1 }
                if ($ex) { $used["$($ex.File)|$($ex.Unit)|$($ex.Name)"] = $true; continue }
                $where = if ($u.Hash) { "a hashtable$(if ($u.Name) { " ($($u.Name))" })" } elseif ($u.Child) { "a child's environment ($($u.Name))" } else { "the environment" }
                $stmt = ($at.Extent.Text -split "`r?`n")[0]
                if ($stmt.Length -gt 120) { $stmt = $stmt.Substring(0, 120) + "…" }
                Write-Host "$($rel):$($at.Extent.StartLineNumber): $where names $($side[0]) without $($side[1]) ($($p[2])) :: $stmt"
                $found++
            }
        }
    }
}
if (-not $NoExempt) {
    foreach ($ex in $Exempt) {
        if ((Test-Path -LiteralPath (Join-Path $Root $ex.File)) -and -not $used.ContainsKey("$($ex.File)|$($ex.Unit)|$($ex.Name)")) { Write-Host "$($ex.File): the exemption for $($ex.Unit) ($($ex.Name)) matches nothing: remove it"; $found++ }
    }
    if ($Root -eq (Resolve-Path -LiteralPath (Join-Path $PSScriptRoot "..")).ProviderPath) {
        foreach ($k in $NoGuard.Keys) { if (-not (Test-Path -LiteralPath (Join-Path $Root $k) -PathType Leaf)) { Write-Host "$($k): the entry in `$NoGuard names no file: remove it"; $found++ } }
    }
}
Write-Host "check-test-env: $($files.Count) files, $found finding(s)"
if ($found) { exit 1 }
exit 0
