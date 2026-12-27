param([string]$Root = (Join-Path $PSScriptRoot ".."))
$ErrorActionPreference = "Stop"
$Root = (Resolve-Path -LiteralPath $Root).ProviderPath
$read = '\.\s*Standard(Output|Error)[\s)]*\.\s*ReadToEnd\s*\('
$result = '(?<name>[$\w][\w.:]*(\[[^\]\n]*\])?)\.Result\b'
$never = '\)\s*\.\s*Result\b|\.\s*GetResult\s*\(\s*\)|\.\s*Wait\s*\(\s*\)'
$waitAll = '\bWaitA(ll|ny)\s*\((?<args>(?:[^()]|(?<d>\()|(?<-d>\)))*(?(d)(?!)))\)'
$skip = "tools\test-check-child-reads.ps1"
$count = 0; $found = 0
function Add-Finding([string]$Name, [string]$Text, [int]$At, [string]$What) {
    $script:found++
    Write-Host "${Name}:$($Text.Substring(0, $At).Split("`n").Count): $What"
}
foreach ($dir in (Join-Path $Root "scripts"), (Join-Path $Root "tools")) {
    if (-not (Test-Path -LiteralPath $dir)) { continue }
    foreach ($file in Get-ChildItem -LiteralPath $dir -Filter *.ps1 -File -Recurse | Sort-Object FullName) {
        $name = $file.FullName.Substring($Root.TrimEnd('\').Length + 1)
        if ($name -eq $skip) { continue }
        $count++
        $text = [IO.File]::ReadAllText($file.FullName)
        foreach ($m in [regex]::Matches($text, $read, 'IgnoreCase')) {
            Add-Finding $name $text $m.Index "a child's stream is read to its end with no time limit: a child that hangs never lets the script reach the limit after it (Read-Process of lib.ps1, or ReadToEndAsync before WaitForExit(MS))"
        }
        foreach ($m in [regex]::Matches($text, $never, 'IgnoreCase')) {
            Add-Finding $name $text $m.Index "$($m.Value.Trim()) waits for a task without a limit: keep the task, ask .Wait(MS), then take its .Result"
        }
        foreach ($m in [regex]::Matches($text, $waitAll, 'IgnoreCase')) {
            $given = $m.Groups['args'].Value
            do { $old = $given; $given = $given -replace '\([^()]*\)|\[[^\[\]]*\]|\{[^{}]*\}', '' } while ($given -ne $old)
            if (-not $given.Contains(',')) { Add-Finding $name $text $m.Index "WaitA$($m.Groups[1].Value) without a time: give it MS as its last argument" }
        }
        foreach ($m in [regex]::Matches($text, $result, 'IgnoreCase')) {
            $before = $text.Substring(0, $m.Index).Split("`n")
            $near = ($before | Select-Object -Last 4) -join "`n"
            $asked = '\b(else)?if\b[^\n]*(?<![\w$.:])' + [regex]::Escape($m.Groups['name'].Value) + '\.(Wait\s*\(\s*[^)\s]|IsCompleted|Status\b)'
            if ($near -notmatch $asked) { Add-Finding $name $text $m.Index "the result of $($m.Groups['name'].Value) is taken unasked, which waits without a limit while the task is not over: ask first, on this line or the three before it (if ($($m.Groups['name'].Value).Wait(MS)), .IsCompleted, .Status)" }
        }
    }
}
if (-not $count) { Write-Host "check-child-reads: no .ps1 file under $Root\scripts and $Root\tools: nothing was checked"; exit 2 }
Write-Host "check-child-reads: $found finding(s) in $count files"
exit ([int]($found -gt 0))
