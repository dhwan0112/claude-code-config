<#
  The Windows end-to-end scripts count their checks in scripts\e2e\windows\count.ps1 (a static class: `Ok` and `Bad`
  raise it, Get-HaettyPassed and Get-HaettyFailed read it). Until PW5 lib.ps1 kept the counts in $script:P and
  $script:F, which any script statement could set: PowerShell names are case-insensitive and lib.ps1 is
  dot-sourced, so `$P = "$W\p\proj"` in connections.ps1 broke its count. This check reads every .ps1 in
  scripts\e2e\windows and every .ps1 under scripts\ and tools\ that dot-sources lib.ps1 or count.ps1 with
  PowerShell's parser and fails on:
    - a variable named p, f, pass or fail (any case; the names lib.ps1 and the scripts with a pair of their own
      counted in) used outside a function: a write in any form
      (assignment, foreach, param, ++, [ref]) or a read, also inside a ForEach-Object, Where-Object or other
      script block at script level;
    - $script:p, $global:fail and the like anywhere; a function reading one of them without its own of that name;
    - Set-Variable and the other variable commands, or -OutVariable / -PipelineVariable and the like, naming one;
    - in a file that shares lib.ps1's scope (it dot-sources lib.ps1 or count.ps1, or one of them dot-sources it):
      a function or alias with the name of a function count.ps1 defines, and Ok with more than one argument or Bad
      with more than two (`Ok ($cond) "what"`, a Check of a script's own written as Ok, would count a pass whatever
      $cond says);
    - an accessor of count.ps1 passed as a bare word (`exit Get-HaettyFailed` runs it, `Complete-HaettyRun
      Get-HaettyFailed` passes its name);
    - count.ps1 keeping anything in a $script: or $global: variable.

    pwsh -NoProfile -File tools\check-e2e-counters.ps1 [-Root <a haetty folder>] [-Extra <more .ps1 files>]

  -Root checks another tree (an old revision's export); its own count.ps1 gives the function names. Prints one line
  per finding (file:line: what :: the statement). Exit code: 0 clean, 1 findings, 2 a file does not parse.
#>
param([string]$Root = (Join-Path $PSScriptRoot ".."), [string[]]$Extra = @())
$ErrorActionPreference = "Stop"
$Legacy = @("p", "f", "pass", "fail")
$Root = (Resolve-Path -LiteralPath $Root).ProviderPath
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

$findings | ForEach-Object { Write-Host $_ }
Write-Host "check-e2e-counters: $($findings.Count) finding(s) in $($parsed.Count) files ($(Show-Path $e2e) and every .ps1 that dot-sources lib.ps1 or count.ps1; names $($Legacy -join ', '); count.ps1's functions: $(if ($protected.Count) { $protected -join ', ' } else { 'none (no count.ps1)' }))"
if ($findings.Count) { exit 1 }
exit 0
