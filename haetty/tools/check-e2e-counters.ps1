param([string]$Root = (Join-Path $PSScriptRoot ".."), [string[]]$Extra = @())
$ErrorActionPreference = "Stop"
$Legacy = @("p", "f", "pass", "fail")
$ownTree = -not $PSBoundParameters.ContainsKey("Root")
$Root = (Resolve-Path -LiteralPath $Root).ProviderPath
$NoEnding = [ordered]@{
    "scripts\e2e\windows\count.ps1" = "the pass and fail counts, dot-sourced"
    "scripts\e2e\windows\idle.ps1" = "the desktop's idle time, dot-sourced"
    "scripts\e2e\windows\kit.ps1" = "functions for the window scripts, dot-sourced"
    "scripts\e2e\windows\lib.ps1" = "the run folder, keys and Total, dot-sourced"
    "scripts\e2e\windows\own.ps1" = "finds, holds and ends the caller's processes, dot-sourced"
    "scripts\e2e\windows\quiet.ps1" = "the desktop of the run's own, dot-sourced"
    "scripts\e2e\windows\real-claude.ps1" = "functions dot-sourced by real-claude-check.ps1 and real-runs.ps1"
    "scripts\e2e\windows\remote-install-lib.ps1" = "functions dot-sourced by remote-install.ps1 and remote-install-win.ps1, which end on their own counts"
    "scripts\e2e\windows\shared-read.ps1" = "reads a file another program writes, dot-sourced by lessons, messages, orchestrator and panel"
    "scripts\e2e\windows\soak-verdict.ps1" = "the soak's rule, dot-sourced"
    "scripts\e2e\windows\sshd.ps1" = "the test sshd, dot-sourced"
    "scripts\e2e\windows\terminal-starts.ps1" = "reads the Windows log; its exit code is its answer: 0 none, 1 found, 2 not known"
    "scripts\e2e\windows\soak.ps1" = "a known gap: it ends with 0 on VERDICT FAIL too; overnight-soak.ps1 and windows-catchup.ps1 read the VERDICT line; to be changed when a soak can run"
}
$e2e = Join-Path $Root "scripts\e2e\windows"
$Asts = "System.Management.Automation.Language."
$transparent = @("ForEach-Object", "%", "foreach", "Where-Object", "?", "where")
$varCommands = @("Set-Variable", "sv", "set", "New-Variable", "nv", "Get-Variable", "gv", "Clear-Variable", "clv", "Remove-Variable", "rv")
$aliasCommands = @("Set-Alias", "sal", "New-Alias", "nal")
$commonVar = '^(OutVariable|OutVar|ov|PipelineVariable|PipelineVar|pv|ErrorVariable|ErrorVar|ev|WarningVariable|WarningVar|wv|InformationVariable|InformationVar|iv)$'

function Is($Node, [string]$Type) { $null -ne $Node -and $Node.GetType().FullName -eq ($Asts + $Type) }
function Read-Ast([string]$File) {
    $tokens = $null; $errors = $null
    $ast = [System.Management.Automation.Language.Parser]::ParseFile($File, [ref]$tokens, [ref]$errors)
    if ($errors.Count) {
        Write-Host "$(Show-Path $File):$($errors[0].Extent.StartLineNumber): does not parse: $($errors[0].Message)"
        exit 2
    }
    $ast
}
function Show-Path([string]$File) {
    if ($File.StartsWith($Root + "\", [StringComparison]::OrdinalIgnoreCase)) { $File.Substring($Root.Length + 1) } else { $File }
}
function Get-DotSourced($Ast) {
    @($Ast.FindAll({ param($n) (Is $n "CommandAst") -and "$($n.InvocationOperator)" -eq "Dot" }, $true) |
        ForEach-Object { [regex]::Matches($_.CommandElements[0].Extent.Text, '[\w.-]+\.ps1') | ForEach-Object { $_.Value.ToLowerInvariant() } })
}
function Get-Function($Node) {
    for ($n = $Node.Parent; $n; $n = $n.Parent) { if (Is $n "FunctionDefinitionAst") { return $n } }
    $null
}
function Get-WriteKind($Var) {
    $child = $Var; $up = $Var.Parent
    while ((Is $up "AttributedExpressionAst") -or (Is $up "ConvertExpressionAst") -or (Is $up "ArrayLiteralAst") -or (Is $up "ParenExpressionAst")) {
        if ((Is $up "ConvertExpressionAst") -and $up.Type.TypeName.Name -eq "ref") { return "[ref]" }
        $child = $up; $up = $up.Parent
    }
    if ((Is $up "AssignmentStatementAst") -and $up.Left -eq $child) { return "assignment" }
    if ((Is $up "UnaryExpressionAst") -and "$($up.TokenKind)" -match 'PlusPlus|MinusMinus') { return "$($up.TokenKind)" }
    if ((Is $up "ForEachStatementAst") -and $up.Variable -eq $child) { return "foreach variable" }
    if ((Is $up "ParameterAst") -and $up.Name -eq $child) { return "param" }
    $null
}
function Get-Bare($Var) {
    $path = $Var.VariablePath
    if ($path.IsDriveQualified -and $path.DriveName -ne "variable") { return $null }
    ($path.UserPath -replace '^[^:]*:', '').ToLowerInvariant()
}
function Get-Statement($Node) {
    $n = $Node
    while ($n.Parent -and -not ((Is $n.Parent "NamedBlockAst") -or (Is $n.Parent "StatementBlockAst") -or (Is $n.Parent "ScriptBlockAst"))) { $n = $n.Parent }
    $t = $n.Extent.Text -replace '\s+', ' '
    if ($t.Length -gt 120) { $t = $t.Substring(0, 117) + "..." }
    $t
}
function Get-NameArgument($Command) {
    $els = @($Command.CommandElements)
    for ($i = 1; $i -lt $els.Count; $i++) {
        if ((Is $els[$i] "CommandParameterAst") -and $els[$i].ParameterName -match '^(Name|N)$') {
            $a = if ($els[$i].Argument) { $els[$i].Argument } elseif ($i + 1 -lt $els.Count) { $els[$i + 1] } else { $null }
            if ($a) { return $a.Extent.Text }
        }
    }
    for ($i = 1; $i -lt $els.Count; $i++) {
        if (Is $els[$i] "CommandParameterAst") { if (-not $els[$i].Argument) { $i++ }; continue }
        return $els[$i].Extent.Text
    }
    $null
}
function Split-Names([string]$Text) {
    @($Text -split ',' | ForEach-Object { ($_.Trim() -replace '^[@(''"+\s]+|[)''"\s]+$', '').ToLowerInvariant() } | Where-Object { $_ })
}

function Test-Counts($Ast, $Node) {
    if (-not $Node) { return $false }
    if (@($Node.FindAll({ param($n) (Is $n "CommandAst") -and $n.GetCommandName() -eq "Get-HaettyFailed" }, $true)).Count) { return $true }
    foreach ($v in @($Node.FindAll({ param($n) Is $n "VariableExpressionAst" }, $true))) {
        $bare = Get-Bare $v
        foreach ($w in @($Ast.FindAll({ param($n) (Is $n "VariableExpressionAst") -and (Get-Bare $n) -eq $bare }, $true))) {
            $kind = Get-WriteKind $w
            if ($kind -eq "PlusPlus" -or $kind -eq "PostfixPlusPlus") { return $true }
            if ($kind -ne "assignment") { continue }
            $set = $w.Parent; while (-not (Is $set "AssignmentStatementAst")) { $set = $set.Parent }
            if ($set.Right.Extent.Text.Trim() -notmatch '^(0|\$null|\$false)$') { return $true }
        }
    }
    $false
}
function Test-Ending($Ast, $Block, [int]$Depth = 0) {
    if (-not $Block -or -not $Block.Statements.Count -or $Depth -gt 3) { return $false }
    $last = $Block.Statements[$Block.Statements.Count - 1]
    if (Is $last "ExitStatementAst") { return (Test-Counts $Ast $last.Pipeline) }
    if ((Is $last "IfStatementAst") -and (Test-Counts $Ast $last.Clauses[0].Item1)) {
        $body = $last.Clauses[0].Item2
        $end = if ($body.Statements.Count) { $body.Statements[$body.Statements.Count - 1] } else { $null }
        return ((Is $end "ExitStatementAst") -and $end.Pipeline -and ($end.Pipeline.Extent.Text -match '^[1-9]\d*$' -or (Test-Counts $Ast $end.Pipeline)))
    }
    if ((Is $last "PipelineAst") -and $last.PipelineElements.Count -eq 1 -and (Is $last.PipelineElements[0] "CommandAst")) {
        $called = $last.PipelineElements[0].GetCommandName()
        $fn = @($Ast.FindAll({ param($n) (Is $n "FunctionDefinitionAst") -and $n.Name -eq $called }, $true)) | Select-Object -First 1
        if ($fn) { return (Test-Ending $Ast $fn.Body.EndBlock ($Depth + 1)) }
    }
    $false
}

function Get-OpenTries($Ast) {
    $sets = @(foreach ($n in @($Ast.FindAll({ param($n) (Is $n "AssignmentStatementAst") -or (Is $n "CommandAst") }, $true))) {
        $in = $n.Parent; while ($in -and -not (Is $in "FunctionDefinitionAst")) { $in = $in.Parent }
        if ($in) { continue }
        if (Is $n "CommandAst") {
            if ("$($n.InvocationOperator)" -eq "Dot" -and $n.Extent.Text -match '\blib\.ps1\b') { [pscustomobject]@{ At = $n.Extent.StartOffset; Stop = $false } }
        } elseif ($n.Left.Extent.Text -match '^\$(\w+:)?ErrorActionPreference$') {
            [pscustomobject]@{ At = $n.Extent.StartOffset; Stop = ((Is $n.Parent "NamedBlockAst") -and $n.Right.Extent.Text.Trim("'", '"') -eq "Stop") }
        }
    })
    foreach ($t in @($Ast.FindAll({ param($n) Is $n "TryStatementAst" }, $true))) {
        if (@($t.CatchClauses | Where-Object { $_.Body.Statements.Count }).Count) { continue }
        $inner = $false
        for ($n = $t.Parent; $n; $n = $n.Parent) { if ((Is $n "TryStatementAst") -or (Is $n "FunctionDefinitionAst")) { $inner = $true; break } }
        if ($inner) { continue }
        $set = $sets | Where-Object { $_.At -lt $t.Extent.StartOffset } | Sort-Object At | Select-Object -Last 1
        if ($set -and $set.Stop) { continue }
        $checks = @($t.Body.FindAll({ param($n) (Is $n "CommandAst") -and $n.GetCommandName() -in "Ok", "Bad", "Check" }, $true)).Count
        if ($checks -or (Is $t.Parent "NamedBlockAst")) { $t }
    }
}

$storeFile = Join-Path $e2e "count.ps1"
$protected = @()
$accessors = @()
$findings = New-Object System.Collections.Generic.List[string]
function Add-Finding([string]$File, $Node, [string]$What) {
    $script:findings.Add("$(Show-Path $File):$($Node.Extent.StartLineNumber): $What :: $(Get-Statement $Node)")
}
if (Test-Path -LiteralPath $storeFile) {
    $storeAst = Read-Ast $storeFile
    $protected = @($storeAst.FindAll({ param($n) Is $n "FunctionDefinitionAst" }, $false) | ForEach-Object { $_.Name.ToLowerInvariant() })
    $accessors = @($protected | Where-Object { $_ -like "get-*" })
    foreach ($v in $storeAst.FindAll({ param($n) Is $n "VariableExpressionAst" }, $true)) {
        if ($v.VariablePath.IsScript -or $v.VariablePath.IsGlobal) { Add-Finding $storeFile $v "count.ps1 keeps `$$($v.VariablePath.UserPath): the counts belong in its class only" }
    }
}

$files = @{}
if (Test-Path -LiteralPath $e2e) { Get-ChildItem -LiteralPath $e2e -Filter *.ps1 -File | ForEach-Object { $files[$_.FullName] = $true } }
foreach ($dir in (Join-Path $Root "scripts"), (Join-Path $Root "tools")) {
    if (-not (Test-Path -LiteralPath $dir)) { continue }
    foreach ($item in Get-ChildItem -LiteralPath $dir -Filter *.ps1 -File -Recurse) {
        if ($files.ContainsKey($item.FullName)) { continue }
        if (Select-String -LiteralPath $item.FullName -Pattern '(lib|count)\.ps1' -Quiet) {
            $names = Get-DotSourced (Read-Ast $item.FullName)
            if ($names -contains "lib.ps1" -or $names -contains "count.ps1") { $files[$item.FullName] = $true }
        }
    }
}
foreach ($x in $Extra) { $files[(Resolve-Path -LiteralPath $x).ProviderPath] = $true }

$parsed = @{}
foreach ($file in $files.Keys) { $parsed[$file] = Read-Ast $file }
$shared = @{}
foreach ($file in $parsed.Keys) {
    $names = Get-DotSourced $parsed[$file]
    if ($names -contains "lib.ps1" -or $names -contains "count.ps1") {
        $shared[$file] = $true
        foreach ($n in $names) { $h = Join-Path $e2e $n; if ($parsed.ContainsKey($h)) { $shared[$h] = $true } }
    }
}
$shared.Remove($storeFile)

foreach ($file in @($parsed.Keys | Sort-Object)) {
    $ast = $parsed[$file]
    $ends = Test-Ending $ast $ast.EndBlock
    $lastOne = if ($ast.EndBlock -and $ast.EndBlock.Statements.Count) { $ast.EndBlock.Statements[$ast.EndBlock.Statements.Count - 1] } else { $ast }
    if ($NoEnding.Contains((Show-Path $file))) {
        if ($ends) { Add-Finding $file $lastOne "listed in `$NoEnding, but it ends on its failure count: take it out of the list" }
    } elseif (-not $ends) { Add-Finding $file $lastOne "the script does not end on its failure count, so a failed check can end with 0: make the last statement exit (Get-HaettyFailed)" }
    if (-not $NoEnding.Contains((Show-Path $file))) {
        foreach ($t in @(Get-OpenTries $ast)) { Add-Finding $file $t "a try around checks without a catch: an error of a .NET method skips the rest of it and the script goes on to 0 failed; add catch { Bad ... } or set `$ErrorActionPreference = `"Stop`" after lib.ps1" }
    }
    $vars = @($ast.FindAll({ param($n) Is $n "VariableExpressionAst" }, $true))
    foreach ($v in $vars) {
        $bare = Get-Bare $v
        if (-not $bare -or $Legacy -notcontains $bare) { continue }
        $kind = Get-WriteKind $v
        $use = if ($kind) { "a write ($kind)" } else { "a read" }
        $path = $v.VariablePath
        if ($path.IsScript -or $path.IsGlobal) { Add-Finding $file $v "`$$($path.UserPath): $use of the old counter name with its scope (count.ps1 keeps the counts)"; continue }
        $fn = Get-Function $v
        if (-not $fn) { Add-Finding $file $v "`$$($path.UserPath) outside a function: $use in the scope lib.ps1 counted in (give it a name that says what it is)"; continue }
        if ($kind) { continue }
        $own = @($fn.FindAll({ param($n) (Is $n "VariableExpressionAst") -and (Get-Bare $n) -eq $bare -and (Get-WriteKind $n) }, $true))
        if (-not $own.Count) { Add-Finding $file $v "function $($fn.Name) reads `$$($path.UserPath) without its own: that is the caller's (the old counter)" }
    }
    foreach ($c in @($ast.FindAll({ param($n) Is $n "CommandAst" }, $true))) {
        $cn = $c.GetCommandName()
        $els = @($c.CommandElements)
        if ($cn -and $varCommands -contains $cn) {
            $arg = Get-NameArgument $c
            $hit = @(if ($arg) { Split-Names $arg | Where-Object { $Legacy -contains $_ } })
            if ($hit.Count) { Add-Finding $file $c "$cn names the old counter variable $($hit -join ', ')" }
        }
        for ($i = 1; $i -lt $els.Count; $i++) {
            $e = $els[$i]
            if ((Is $e "CommandParameterAst") -and ($e.ParameterName -match $commonVar -or ($cn -in "Tee-Object", "tee" -and $e.ParameterName -match '^Var'))) {
                $a = if ($e.Argument) { $e.Argument } elseif ($i + 1 -lt $els.Count) { $els[$i + 1] } else { $null }
                $hit = @(if ($a) { Split-Names $a.Extent.Text | Where-Object { $Legacy -contains $_ } })
                if ($hit.Count) { Add-Finding $file $c "-$($e.ParameterName) names the old counter variable $($hit -join ', ')" }
            }
            if ((Is $e "StringConstantExpressionAst") -and "$($e.StringConstantType)" -eq "BareWord" -and $accessors -contains $e.Value.ToLowerInvariant()) {
                Add-Finding $file $c "$($e.Value) as a bare word passes its name, not the count: write ($($e.Value))"
            }
        }
        if ($shared.ContainsKey($file) -and $cn -in "Ok", "Bad") {
            $given = @($els | Select-Object -Skip 1 | Where-Object { -not (Is $_ "CommandParameterAst") }).Count
            $most = if ($cn -eq "Ok") { 1 } else { 2 }
            if ($given -gt $most) { Add-Finding $file $c "$cn with $given arguments: count.ps1's $cn takes $most (what$(if ($most -eq 2) { ', why' })); a condition first is a Check of the script's own, else it counts whatever the condition says" }
        }
        if ($shared.ContainsKey($file) -and $cn -and $aliasCommands -contains $cn) {
            $arg = Get-NameArgument $c
            $hit = @(if ($arg) { Split-Names $arg | Where-Object { $protected -contains $_ } })
            if ($hit.Count) { Add-Finding $file $c "$cn replaces count.ps1's $($hit -join ', ')" }
        }
    }
    if ($shared.ContainsKey($file)) {
        foreach ($d in @($ast.FindAll({ param($n) Is $n "FunctionDefinitionAst" }, $true))) {
            if ($protected -contains $d.Name.ToLowerInvariant()) { Add-Finding $file $d "function $($d.Name) replaces count.ps1's: the counts would bypass the store" }
        }
    }
}

if ($ownTree) { foreach ($gone in @($NoEnding.Keys | Where-Object { -not (Test-Path -LiteralPath (Join-Path $Root $_)) })) { $findings.Add("${gone}:1: listed in `$NoEnding, but there is no such file") } }
$findings | ForEach-Object { Write-Host $_ }
Write-Host "check-e2e-counters: $($findings.Count) finding(s) in $($parsed.Count) files ($(Show-Path $e2e) and every .ps1 that dot-sources lib.ps1 or count.ps1; names $($Legacy -join ', '); count.ps1's functions: $(if ($protected.Count) { $protected -join ', ' } else { 'none (no count.ps1)' }))"
if ($findings.Count) { exit 1 }
exit 0
