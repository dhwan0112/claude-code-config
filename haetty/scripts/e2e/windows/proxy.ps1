param([string]$Exe)
$ErrorActionPreference = "Continue"
. (Join-Path $PSScriptRoot "..\..\test-guard.ps1")
. (Join-Path $PSScriptRoot "count.ps1")
$run = Initialize-HaettyGuard -Name HAETTY_TEST_TMP
Set-HaettyClaudeGuard
$w = Join-Path $run "proxy"; Assert-HaettyPath $w
foreach ($d in "$w", "$w\bin", "$w\real") { New-Item -ItemType Directory -Force $d | Out-Null }
[IO.File]::WriteAllText("$w\bin\claude.cmd", "@`"$Exe`" claude-proxy %*`r`n")
[IO.File]::WriteAllText("$w\real\claude.cmd", "@echo %* > `"$w\args.txt`"`r`n@exit /b 7`r`n")
[IO.File]::WriteAllText("$w\settings-s1.json", '{"hooks":{},"statusLine":{"type":"command","command":"x"}}')
$env:PATH = "$w\bin;$w\real;$env:SystemRoot\System32;$env:SystemRoot;$env:SystemRoot\System32\WindowsPowerShell\v1.0"
$env:HAETTY_PROXY_DIR = "$w\bin"; $env:HAETTY_CLAUDE_SETTINGS = "$w\settings-s1.json"
$env:USERPROFILE = $w; $env:HOME = $w
Remove-Item Env:HAETTY_PROXIED -ErrorAction SilentlyContinue
function Check($name, $ok, $why) { if ($ok) { Ok $name } else { Bad $name $why } }
foreach ($shell in @("cmd", "powershell")) {
    Remove-Item "$w\args.txt" -ErrorAction SilentlyContinue
    if ($shell -eq "cmd") { cmd /c "claude --model haiku hello" | Out-Null } else { powershell -NoProfile -Command "claude --model haiku hello; exit `$LASTEXITCODE" | Out-Null }
    $code = $LASTEXITCODE
    $args_ = (Get-Content "$w\args.txt" -Raw -ErrorAction SilentlyContinue)
    Check "$shell finds claude.cmd in the proxy folder; the real claude ran with the same arguments" ($args_ -match "--model haiku hello") "args: $args_"
    Check "${shell}: the real claude's exit code (7)" ($code -eq 7) "exit $code"
}
Remove-Item "$w\args.txt" -ErrorAction SilentlyContinue
cmd /c "claude -p hi" | Out-Null
Check "-p passes unchanged (no --settings)" (-not ((Get-Content "$w\args.txt" -Raw) -match "--settings")) (Get-Content "$w\args.txt" -Raw)
Remove-Item "$w\real\claude.cmd"
$out = cmd /c "claude 2>&1"; $code = $LASTEXITCODE
Check "no real claude: exit 127" ($code -eq 127) "exit $code"
Check "no real claude: one line" ("$out" -match "haetty: claude: command not found") "$out"
Write-Host "TOTAL proxy.ps1: $(Get-HaettyPassed) passed, $(Get-HaettyFailed) failed"
Complete-HaettyRun (Get-HaettyFailed)
if ((Get-HaettyFailed) -gt 0) { exit 1 }
