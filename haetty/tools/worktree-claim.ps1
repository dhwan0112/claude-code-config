# The Windows side of tools/worktree-claim.sh (one helper per worktree, RULES #21): the same commands, run by that
# script in Git Bash, on the worktree this checkout is. The door in tools\heavy.ps1 does not need this file or Git
# Bash: it reads the claim itself.
#   pwsh -NoProfile -File tools\worktree-claim.ps1 claim NAME [NOTE]
#   pwsh -NoProfile -File tools\worktree-claim.ps1 check [NAME] | release NAME | take-over NAME REASON | status
# Exit code: the script's (0 done or passing, 1 refused, 2 usage); 2 without Git Bash.
$bash = @("C:\Program Files\Git\bin\bash.exe", (Get-Command bash -ErrorAction SilentlyContinue).Source) | Where-Object { $_ -and (Test-Path $_) } | Select-Object -First 1
if (-not $bash) { Write-Host "worktree-claim.ps1: no bash (Git Bash): tools/worktree-claim.sh cannot run"; exit 2 }
& $bash ((Join-Path $PSScriptRoot "worktree-claim.sh") -replace '\\', '/') @args
exit $LASTEXITCODE
