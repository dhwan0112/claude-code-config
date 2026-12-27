param([string]$Root = (Join-Path $PSScriptRoot ".."))
$ErrorActionPreference = "Stop"
$Root = (Resolve-Path -LiteralPath $Root).ProviderPath
$read = '\.\s*Standard(Output|Error)[\s)]*\.\s*ReadToEnd\s*\('
$skip = "tools\test-check-child-reads.ps1"
$count = 0; $found = 0
foreach ($dir in (Join-Path $Root "scripts"), (Join-Path $Root "tools")) {
    if (-not (Test-Path -LiteralPath $dir)) { continue }
    foreach ($file in Get-ChildItem -LiteralPath $dir -Filter *.ps1 -File -Recurse | Sort-Object FullName) {
        $name = $file.FullName.Substring($Root.TrimEnd('\').Length + 1)
        if ($name -eq $skip) { continue }
        $count++
        $text = [IO.File]::ReadAllText($file.FullName)
        foreach ($m in [regex]::Matches($text, $read, 'IgnoreCase')) {
            $found++
            $line = $text.Substring(0, $m.Index).Split("`n").Count
            Write-Host "${name}:${line}: a child's stream is read to its end with no time limit: a child that hangs never lets the script reach the limit after it (Read-Process of lib.ps1, or ReadToEndAsync before WaitForExit(MS))"
        }
    }
}
if (-not $count) { Write-Host "check-child-reads: no .ps1 file under $Root\scripts and $Root\tools: nothing was checked"; exit 2 }
Write-Host "check-child-reads: $found finding(s) in $count files"
exit ([int]($found -gt 0))
