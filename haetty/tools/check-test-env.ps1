<#
  Windows refills one environment variable from another: a new 64-bit process takes ProgramFiles from ProgramW6432
  and CommonProgramFiles from CommonProgramW6432 when those are there, whatever it was given; Git takes the profile
  from HOME, haetty and Windows' programs from USERPROFILE. A test that moves one of such a pair and not the other
  still reaches the real one (PW5: ssh.ps1 set ProgramFiles alone, and `haetty ssh --list` ran the real
  tailscale.exe). scripts\test-guard.ps1's Set-HaettyClaudeGuard moves every pair at once; this check reads every
  .ps1 under scripts\ and tools\ with PowerShell's parser and fails where a script names one member of a pair
  without the other:
    - in the process environment, anywhere in the file: `$env:NAME = …`, `${env:NAME} = …`,
      [Environment]::SetEnvironmentVariable("NAME", …), Set-Item env:NAME;
    - in one child's environment (a ProcessStartInfo), its own unit apart from the process's and from every other
      child's: `<x>.Environment["NAME"] = …`, `<x>.EnvironmentVariables["NAME"] = …` (.NET Framework, PowerShell
      5.1), `<x>.Environment.Add("NAME", …)` and `.Remove("NAME")` (removing counts as naming), the same `<x>` text
      in one function (or outside every function) being one child: a child that is given ProgramW6432 alone sees
      that one's ProgramFiles, whatever the process holds;
    - in one hashtable literal (an environment handed to a child, `-Environment @{…}`): its keys, a $null value
      (removing the variable) counting as named.
  It cannot see a name that is not a constant (`$psi.Environment[$k] = …` in a loop over a table: that table, when
  a literal, is checked as a hashtable), a child's environment reached through another variable
  (`$e = $psi.Environment; $e["NAME"] = …`), or two children that one function keeps in one variable.
  The pairs: ProgramFiles and ProgramW6432, CommonProgramFiles and CommonProgramW6432, USERPROFILE and HOME. An
  environment built from nothing may leave a pair half on purpose; such a hashtable is listed in $Exempt below with
  its reason (file, and the variable or property it is assigned to or the command it is passed to), and an entry
  that matches nothing fails too.

    pwsh -NoProfile -File tools\check-test-env.ps1 [-Root <a haetty folder>] [-Extra <more .ps1 files>]

  Prints one line per finding (file:line: what :: the statement). Exit code: 0 clean, 1 findings, 2 a file does not
  parse.
#>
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
        Why = "a call's change on top of the guarded environment (USERPROFILE already the run's): which of HOME and USERPROFILE haetty takes for ~/.claude is what it checks" }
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
                $rel = Show-Path $file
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
}
Write-Host "check-test-env: $($files.Count) files, $found finding(s)"
if ($found) { exit 1 }
exit 0
