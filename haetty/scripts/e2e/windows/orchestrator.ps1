param([Parameter(Mandatory = $true)][string]$Exe)
$env:HAETTY_E2E_QUIET = "1"
. (Join-Path $PSScriptRoot "lib.ps1")
. (Join-Path $PSScriptRoot "kit.ps1")
. (Join-Path $PSScriptRoot "shared-read.ps1")
$W = New-HaettyRun "orch"
if (-not $W) { throw "orchestrator.ps1: no run folder (lib.ps1 failed)" }
$R = "$W\proj"; New-Item -ItemType Directory $R | Out-Null
RepoGit $R init -q -b main; Set-Content "$R\a.txt" "one" -Encoding ascii; RepoGit $R add .; RepoGit $R commit -qm one
$fc = Fake-Claude $W
"worker-command = $($fc[0]) $($fc[1] -join ' ')" | Set-Content "$W\cfg\config" -Encoding utf8
function Worker { (Status).workers | Select-Object -First 1 }
function Worker-Is([string]$State) { Wait-Until { (Worker).state -eq $State } $SlowMs }
function Tab-Field([int]$N) { $rows = @(Shared-Lines "$W\state\tabs\last.tsv" | Where-Object { -not $_.StartsWith("#") }); if ($rows.Count -gt 1) { "$(($rows[1] -split "`t")[$N])" } else { "" } }
function Typed { Read-Shared "$W\claude-input.txt" }
function Last-Start { Shared-Lines "$W\claude-starts.log" | Select-Object -Last 1 }
Start-Gui "cmd.exe" @("/k") $R
Palette "new task"; Keys "Fix the parser" 300; Keys "{ENTER}"; Keys "Handle CRLF" 300; Keys "{ENTER}"; 1..4 | ForEach-Object { Keys "{ENTER}" }; Keys "{ENTER}"
$WT = "$W\proj-tasks\t1-fix-the-parser"
[void](Wait-Until { (Last-Start) -and (Test-Path "$W\state\tasks\t1.task") -and (Worker).session } $SlowMs)
if ((Test-Path $WT) -and ((RepoGit $WT branch --show-current) -eq "task/t1-fix-the-parser")) { Ok "worktree beside the repository on task/t1-fix-the-parser" } else { Bad "worktree" (Get-ChildItem "$W\proj-tasks" -ErrorAction SilentlyContinue | Out-String) }
if (Test-Path "$W\state\tasks\t1.task") { Ok "task file tasks\t1.task" } else { Bad "task file" "missing" }
$st = Last-Start
$parts = "$st" -split '\|', 3
if ($parts.Count -eq 3 -and $parts[1].TrimEnd('\') -eq $WT) { Ok "worker started in the worktree" } else { Bad "worker folder" "$st" }
if ($parts.Count -eq 3 -and $parts[2] -match '^\[--settings\]\[[^\]]+\]\[haetty task t1: Fix the parser\]' -and ([regex]::Matches($parts[2], '\[--[a-z]')).Count -eq 1 -and $parts[2] -notmatch 'dangerously|permission-mode') {
    Ok "worker arguments: only haetty's --settings, then the task prompt" } else { Bad "worker args" "$st" }
$S = (Worker).session
if ((Worker).state -eq "no report" -and $S) { Ok "status --json: worker t1, its session, no report yet" } else { Bad "status json" ((Status).workers | ConvertTo-Json -Compress) }
Report $S "hook SessionStart" '{"session_id":"cc-1"}'; Report $S "hook UserPromptSubmit" '{"session_id":"cc-1"}'
if (Worker-Is "running") { Ok "UserPromptSubmit -> running" } else { Bad "running" (Worker).state }
Keys "%1"; Keys "%2"
[void](Wait-Until { (Tab-Field 0) -ceq "… Fix the parser" } $SlowMs); $n = Tab-Field 0
if ($n -eq "… Fix the parser") { Ok "tab name: … Fix the parser" } else { Bad "tab name" $n }
$row = Tab-Field 0; $saved = Tab-Field 3
if ($row -and $saved -notmatch 'Fix the parser|STATUS') { Ok "the tab set stores no task prompt" } else { Bad "saved args" "the tab's row: $([bool]$row); the task prompt in its arguments: $($saved -match 'Fix the parser|STATUS')" }
Report $S "hook PermissionRequest" '{"session_id":"cc-1","tool_name":"Bash"}'; Start-Sleep 0.4
Palette "message"
$len = if (Test-Path "$W\claude-input.txt") { (Get-Item "$W\claude-input.txt").Length } else { 0 }
if ($len -eq 0) { Ok "question waiting: Message the worker does not open, nothing sent" } else { Bad "held on ask" "$len bytes" }
Keys "{ESC}"
Report $S "hook PostToolUse" '{"session_id":"cc-1","tool_name":"Bash"}'
Report $S "hook Stop" '{"session_id":"cc-1","last_assistant_message":"Done.\nSTATUS: verified\nARTIFACT: src/parser.rs\nEVIDENCE: cargo test -> 12 passed\nBLOCKERS: none\nNEXT_ACTION: review task/t1-fix-the-parser"}'
if ((Worker-Is "verified") -and (Worker).evidence -eq "cargo test -> 12 passed") { Ok "Stop report -> verified, evidence in status --json" } else { Bad "verified" "$((Worker).state) / $((Worker).evidence)" }
Keys "%1"; Keys "%2"
[void](Wait-Until { (Tab-Field 0) -ceq "✓ Fix the parser" } $SlowMs); $n = Tab-Field 0
if ($n -eq "✓ Fix the parser") { Ok "tab name: ✓ Fix the parser" } else { Bad "tab name verified" $n }
Palette "message"; Keys "please add tests" 300; Keys "{ENTER}"
[void](Wait-Until { $t = Typed; $t -match "please add tests" -and $t.EndsWith("`r") } $SlowMs)
$in = Typed
if ($in -match "please add tests" -and $in.EndsWith("`r")) { Ok "message delivered (text + Enter)" } else { Bad "message" ($in -replace "`r", '\r') }
foreach ($t in "Fix the parser", "Handle CRLF", "please add tests") { if (Select-String -Path "$W\gui.log" -Pattern $t -SimpleMatch -Quiet) { Bad "log" "typed text in the log: $t" } }
Ok "no task title, description or message in the debug log (unless reported above)"
Report $S "hook UserPromptSubmit" '{"session_id":"cc-1"}'; Report $S "hook Stop" '{"session_id":"cc-1","last_assistant_message":"STATUS: blocked\nBLOCKERS: no network"}'
if (Worker-Is "blocked") { Ok "-> blocked" } else { Bad "blocked" (Worker).state }
Palette "remove a task"; Keys "{ENTER}"
if (Test-Path $WT) { Ok "worker open: worktree not removed" } else { Bad "remove while open" "removed" }
Keys "^+w"; Keys "^+w"
if (-not (Wait-Until { -not (Running | Where-Object { $_.cwd.TrimEnd('\') -eq $WT }) } $SlowMs)) { Bad "close worker" "its session still runs" }
Set-Content "$WT\new.txt" "dirty"; Palette "remove a task"; Keys "{ENTER}" 1500
if ((Test-Path $WT) -and (Test-Path "$W\state\tasks\t1.task")) { Ok "untracked file in the worktree: refused (no --force)" } else { Bad "dirty remove" "removed" }
Remove-Item "$WT\new.txt"; Palette "remove a task"; Keys "{ENTER}"
[void](Wait-Until { -not (Test-Path $WT) -and -not (Test-Path "$W\state\tasks\t1.task") } $SlowMs)
if (-not (Test-Path $WT) -and -not (Test-Path "$W\state\tasks\t1.task") -and (RepoGit $R rev-parse -q --verify refs/heads/task/t1-fix-the-parser)) { Ok "removed on command; branch kept" } else { Bad "remove" "worktree $(Test-Path $WT)" }
Stop-Gui
Total "orchestrator (Windows)"
exit (Get-HaettyFailed)
