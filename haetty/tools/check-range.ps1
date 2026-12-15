param(
    [Parameter(Mandatory = $true, Position = 0)][string]$Range,
    [string]$Distro,
    [string]$WslRepo,
    [string]$WslTestTmp = "/tmp/haetty-test",
    [Parameter(ValueFromRemainingArguments = $true)][string[]]$Rest
)
$ErrorActionPreference = "Stop"
if (-not $Distro -or -not $WslRepo) {
    $m = [regex]::Match($PSScriptRoot, '^\\\\wsl(?:\.localhost|\$)\\([^\\]+)(\\.*)\\haetty\\tools$')
    if (-not $m.Success) { throw "check-range.ps1: give -Distro and -WslRepo (script not under \\wsl.localhost\...)" }
    if (-not $Distro) { $Distro = $m.Groups[1].Value }
    if (-not $WslRepo) { $WslRepo = $m.Groups[2].Value -replace '\\', '/' }
}
if (-not $WslTestTmp.StartsWith("/")) { throw "check-range.ps1: -WslTestTmp must be an absolute WSL path" }
$cmd = "export HAETTY_TEST_TMP='$WslTestTmp'; . ~/.cargo/env 2>/dev/null; cd '$WslRepo/haetty' && tools/check-range.sh $($Rest -join ' ') '$Range'"
& wsl.exe -d $Distro --exec bash -c $cmd
exit $LASTEXITCODE
