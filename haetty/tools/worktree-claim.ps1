$bash = @("C:\Program Files\Git\bin\bash.exe", (Get-Command bash -ErrorAction SilentlyContinue).Source) | Where-Object { $_ -and (Test-Path $_) } | Select-Object -First 1
if (-not $bash) { Write-Host "worktree-claim.ps1: no bash (Git Bash): tools/worktree-claim.sh cannot run"; exit 2 }
$global:LASTEXITCODE = 1
& $bash ((Join-Path $PSScriptRoot "worktree-claim.sh") -replace '\\', '/') @args
exit $LASTEXITCODE
