$ErrorActionPreference = "Continue"
. (Join-Path $PSScriptRoot "test-guard.ps1")
foreach ($h in (Join-Path $PSScriptRoot "..\tools\heavy.ps1"), (Join-Path $PSScriptRoot "heavy.ps1")) { if (Test-Path $h) { . $h; break } }
if (-not (Get-Command Enter-HaettyHeavy -ErrorAction SilentlyContinue)) { Write-Host "windows-smoke.ps1: tools\heavy.ps1 not found"; exit 2 }
Enter-HaettyHeavy "windows-smoke.ps1 $args"
$run = Initialize-HaettyGuard -Name HAETTY_TEST_TMP
Set-HaettyClaudeGuard
Write-Host "run directory: $run"
$exe = Join-Path $PSScriptRoot "haetty-headless.exe"
if (-not (Test-Path $exe)) { $exe = "haetty-headless.exe" }
$fail = 0

function Check($name, [string[]]$hargs) {
    $out = & $exe @hargs 2>&1 | Out-String
    if ($LASTEXITCODE -eq 0) { Write-Host "PASS $name" }
    else { Write-Host "FAIL $name (exit $LASTEXITCODE)"; Write-Host $out; $script:fail++ }
    return $out
}

& $exe --trace --cols 80 --rows 10 -e "wait-exit 5000" --dump none -- cmd.exe /c "echo hi" 2>&1 | Select-String "\[pty\]"

Check "cmd echo" @("--cols","80","--rows","10","-e","wait-text ok-한글 5000","-e","wait-exit 5000","--","cmd.exe","/c","echo ok-한글")

Check "pwsh input" @("--cols","100","--rows","20","-e","wait-idle 1500 15000","-e","type Write-Output (6*7)\n","-e","wait-text 42 10000","--","powershell.exe","-NoLogo","-NoProfile")

Check "resize" @("--cols","100","--rows","20","-e","wait-idle 1500 15000","-e","resize 77 21","-e","type `$Host.UI.RawUI.WindowSize.Width\n","-e","wait-text 77 10000","--","powershell.exe","-NoLogo","-NoProfile")

$claude = Get-Command claude -ErrorAction SilentlyContinue
if ($claude) {
    $home_ = Join-Path $run "claude-home"; $proj = Join-Path $run "project"
    foreach ($p in $home_, "$home_\.claude", $proj) { Assert-HaettyPath $p; New-Item -ItemType Directory -Force $p | Out-Null }
    $cfg = @{ hasCompletedOnboarding = $true; theme = "dark"; customApiKeyResponses = @{ approved = @("A" * 20); rejected = @() }
              projects = @{ $proj = @{ hasTrustDialogAccepted = $true; hasCompletedProjectOnboarding = $true }
                            ($proj -replace "\\", "/") = @{ hasTrustDialogAccepted = $true; hasCompletedProjectOnboarding = $true } } } | ConvertTo-Json -Depth 5
    foreach ($f in "$home_\.claude.json", "$home_\.claude\.claude.json") { Assert-HaettyPath $f; Set-Content -Path $f -Value $cfg -Encoding utf8 }
    Get-ChildItem env: | Where-Object { $_.Name -match '^CLAUDE_CODE_|^CLAUDECODE$|^CLAUDE_.*SESSION' } | ForEach-Object { Remove-Item "env:$($_.Name)" }
    $key = "sk-ant-api03-" + ("A" * 95)
    $out = & $exe --cols 120 --rows 36 --timeout 90 --cwd $proj --env CLAUDE_CODE_NO_FLICKER=1 `
        --env "USERPROFILE=$home_" --env "HOME=$home_" --env "CLAUDE_CONFIG_DIR=$home_\.claude" --env "ANTHROPIC_API_KEY=$key" `
        -e "wait-idle 3000 60000" -e "modes" -e "print" -e "type 안녕 hello" -e "key shift+Enter" -e "type second line" `
        -e "wait-idle 800 5000" -e "print" -e "key ctrl+c" -e "key ctrl+c" -e "wait-exit 15000" --dump none -- $claude.Source 2>&1 | Out-String
    Write-Host $out
    if ($out -match "alt_screen: true" -and $out -match "mouse_tracking: true") { Write-Host "PASS claude fullscreen modes" }
    else { Write-Host "FAIL claude fullscreen modes (alt screen / mouse tracking not seen)"; $fail++ }
    if ($out -match "second line") { Write-Host "PASS claude multi-line input" } else { Write-Host "FAIL claude multi-line input"; $fail++ }
} else {
    Write-Host "SKIP claude (not on PATH)"
}

Write-Host "`n$fail failure(s)"
exit $fail
