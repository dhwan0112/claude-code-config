# Windows: the coordinator's commands end to end (the Linux coordinator.sh; stage P2b). Without a daemon `haetty task
# new` refuses before anything is made. A GUI with one cmd tab: its proxy folder holds claude.exe and haetty.exe (the
# console program haetty-headless.exe) and haetty.path naming this haetty.exe; `haetty task new` run as from a Claude Code tab (CLAUDECODE, the proxy folder first on PATH) makes the
# task, its worktree and a detached worker (the fake claude of kit.ps1: folder, arguments, environment) without a
# window change; the worker's environment has no CLAUDECODE and no proxy of the coordinator's tab; `haetty workers`
# (text, --json) and `haetty wait worker` (a change, --until, exit 124, an unknown task) follow the hooks a worker
# sends (running, background, a question, a report); no title or brief in the logs; a click on the worker's line in the
# sidebar's Workers opens the detached worker as a second tab and the tab set keeps no task prompt; observe-workers
# starts a worker observable and `haetty screen` reads it. Not ported: the frame dumps (PNG files only). Writes only in
# its run directory.
#   $env:HAETTY_TEST_TMP = "$env:PUBLIC\haetty-test"; pwsh -File coordinator.ps1 -Exe C:\...\haetty.exe
# haetty-headless.exe must be beside haetty.exe (the proxy folder needs it). The haetty window must stay in the
# foreground. Exit code: the number of failed checks; 77 the desktop was in use (SKIP); 2 stopped.
param([Parameter(Mandatory = $true)][string]$Exe)
. (Join-Path $PSScriptRoot "lib.ps1")
. (Join-Path $PSScriptRoot "kit.ps1")
$W = New-HaettyRun "coord"
if (-not $W) { throw "coordinator.ps1: no run folder (lib.ps1 failed)" }
[void](New-Fakes)
"worker-command = $W\bin\claude.exe`nsidebar = true" | Set-Content "$W\cfg\config" -Encoding ascii
$R = "$W\proj"; New-Item -ItemType Directory -Force $R | Out-Null
RepoGit $R init -q -b main; Set-Content "$R\a.txt" "one" -Encoding ascii; RepoGit $R add .; RepoGit $R commit -qm one
[IO.File]::WriteAllText("$W\brief.md", "# Fix the parser`n`nHandle CRLF line ends; cargo test passes.`n")
$WT = "$W\proj-tasks\t1-fix-the-parser"
function Hk([string]$Session, [string]$Event, [string]$Json) { Report $Session "hook $Event" $Json }
function Tabs-Count { @(Get-Content "$W\state\tabs\last.tsv" -Encoding utf8 -ErrorAction SilentlyContinue | Where-Object { $_ -and -not $_.StartsWith("#") }).Count }
function Worker-Line([string]$Id) { @((Run-Cli @("workers")).out -split "`r?`n" | Where-Object { ($_ -split '\s+')[0] -eq $Id }) -join "" }
function Session-Where([scriptblock]$Pick) { @(Sessions | Where-Object $Pick) | Select-Object -First 1 }

try {
$res = Run-Cli @("task", "new", "--title", "Fix the parser") -Cwd $R
if ($res.rc -eq 1 -and $res.all -match "no haetty daemon runs" -and -not (Test-Path "$W\proj-tasks")) { Ok "no daemon: refused before anything is made" } else { Bad "no daemon" "$($res.rc) $($res.all)" }
Open-Gui 150 30 "cmd.exe" @("/k") $R
$PD = "$W\state\run\bin"
$hp = if (Test-Path "$PD\haetty.path") { (Get-Content -Raw "$PD\haetty.path").Trim() } else { "" }
$exeFull = (Resolve-Path -LiteralPath $Exe).ProviderPath
if ((Test-Path "$PD\claude.exe") -and (Test-Path "$PD\haetty.exe") -and ($hp -replace '^\\\\\?\\', '') -ieq $exeFull) { Ok "proxy folder: haetty.exe beside claude.exe, haetty.path names this haetty.exe" } else { Bad "proxy haetty" "${PD}: $((Get-ChildItem $PD -ErrorAction SilentlyContinue).Name -join ' '); haetty.path: $hp" }
$res = Run-Cli @("task", "new", "--title", "Fix the parser", "--brief", "$W\brief.md", "--model", "haiku") -Cwd $R -Env @{ CLAUDECODE = "1"; HAETTY_PROXY_DIR = $PD; PATH = "$PD;$env:PATH" }
if ($res.out -match "^t1 on task/t1-fix-the-parser in $([regex]::Escape($WT)): session .*, detached") { Ok "task new: one line (id, branch, worktree, session, detached)" } else { Bad "task new" "$($res.rc) $($res.all)" }
if ((Test-Path $WT) -and ((RepoGit $WT branch --show-current) -eq "task/t1-fix-the-parser") -and (Test-Path "$W\state\tasks\t1.task")) { Ok "worktree beside the repository, task record" } else { Bad "worktree" ((Get-ChildItem "$W\proj-tasks" -ErrorAction SilentlyContinue).Name -join ' ') }
Start-Sleep 1
$wp = Fake-LastPid
$st = @(Fake-Starts)[-1]
if ($st -and ($st -split '\|')[1].TrimEnd('\') -eq $WT) { Ok "worker started in the worktree" } else { Bad "worker cwd" "$st" }
$argText = (Fake-Args $wp) -join "`n"
if (($st -split '\|', 3)[2].StartsWith("[--model][haiku]") -and $argText -match "Handle CRLF line ends" -and $argText -match [regex]::Escape("STATUS: verified | blocked | needs_review")) {
    Ok "worker arguments: --model, the prompt with the brief and the report request" } else { Bad "worker args" ($argText.Substring(0, [Math]::Min(300, $argText.Length))) }
$envText = if (Test-Path "$W\fake\in\$wp.env") { [IO.File]::ReadAllText("$W\fake\in\$wp.env") } else { "" }
$pathLine = ($envText -split "`n" | Where-Object { $_ -match '^PATH=' }) -join ''
if ($envText -and $envText -notmatch '(?m)^(CLAUDECODE|HAETTY_PROXY_DIR|HAETTY_CLAUDE_SETTINGS)=' -and $pathLine.IndexOf($PD, [StringComparison]::OrdinalIgnoreCase) -lt 0) {
    Ok "worker environment: no CLAUDECODE, no proxy of the coordinator's tab" } else { Bad "worker env" (($envText -split "`n" | Where-Object { $_ -notmatch '^PATH=' }) -join ' ; ') }
$ws = Session-Where { $_.cwd.TrimEnd('\') -eq $WT }
$S = $ws.id
if ($S -and "$($ws.attached)" -eq "0") { Ok "worker session detached" } else { Bad "attached" "$S $($ws.attached)" }
Start-Sleep 3.5; Keys "%1"
if ((Tabs-Count) -eq 1) { Ok "the window still has one tab" } else { Bad "tabs" (Tabs-Count) }
if ((Worker-Line t1) -match "^t1 +no_report +$S +Fix the parser +\(detached\)$") { Ok "workers: t1 no_report, session, title, detached" } else { Bad "workers" (Run-Cli @("workers")).out }
$wj = @((Run-Cli @("workers", "--json")).out | ConvertFrom-Json)
if ($wj.Count -ge 1 -and $wj[0].id -eq "t1" -and $wj[0].state -eq "no_report" -and $wj[0].session -eq $S -and $wj[0].detached -eq $true) { Ok "workers --json" } else { Bad "workers json" ($wj | ConvertTo-Json -Compress) }
$job = Start-Cli @("wait", "--timeout", "20", "worker", "t1")
Start-Sleep 1.5; Hk $S SessionStart '{"session_id":"cc-1"}'; Hk $S UserPromptSubmit '{"session_id":"cc-1"}'
$res = Finish-Cli $job
if ($res.rc -eq 0 -and $res.out -match '^t1: no_report -> running after [0-9.]+ s$') { Ok "wait worker t1: no_report -> running" } else { Bad "wait change" "$($res.rc) $($res.all)" }
$job = Start-Cli @("wait", "--timeout", "20", "worker", "any", "--until", "needs_review,verified")
Start-Sleep 1.5; Hk $S Stop '{"session_id":"cc-1","last_assistant_message":"Gate runs.","background_tasks":[{"id":"b1","type":"shell","status":"running","description":"gate"}]}'
Start-Sleep 1.5
if ((Worker-Line t1) -match '^t1 +background ') { Ok "turn ended with a background shell: background" } else { Bad "background" (Worker-Line t1) }
if (-not $job.HasExited) { Ok "wait --until is not over at a state it does not name" } else { Bad "until early" $job.OutTask.Result }
Hk $S UserPromptSubmit '{"session_id":"cc-1"}'; Hk $S Stop '{"session_id":"cc-1","last_assistant_message":"STATUS: needs_review\nEVIDENCE: cargo test"}'
$res = Finish-Cli $job
if ($res.rc -eq 0 -and $res.out -match '^t1 is needs_review after') { Ok "wait worker any --until: t1 is needs_review" } else { Bad "wait until" "$($res.rc) $($res.all)" }
$res = Run-Cli @("wait", "--timeout", "2", "worker", "t1")
if ($res.rc -eq 124 -and $res.all -match "timed out after 2 s: worker t1 changes state") { Ok "no change: exit 124" } else { Bad "timeout" "$($res.rc) $($res.all)" }
$res = Run-Cli @("wait", "--timeout", "2", "worker", "t9")
if ($res.rc -eq 1 -and $res.all -match "no task t9") { Ok "an unknown task: exit 1" } else { Bad "unknown" "$($res.rc) $($res.all)" }
Hk $S UserPromptSubmit '{"session_id":"cc-1"}'; Hk $S PermissionRequest '{"session_id":"cc-1","tool_name":"Bash"}'
if ((Worker-Line t1) -match '^t1 +asks ') { Ok "a question: asks" } else { Bad "asks" (Worker-Line t1) }
$leak = Log-Has @("Fix the parser", "Handle CRLF")
if ($leak) { Bad "log" "typed text in a log: $leak" } else { Ok "no title or brief in the logs" }
Start-Sleep 3.5
$sideCol = 150 - 42 + 14
Click-Cell $sideCol 5 "" 1500
if ((Tabs-Count) -eq 2) { Ok "a click on the worker's line in the sidebar opens it: a second tab" } else { Bad "attach" "$(Tabs-Count) tab(s) after a click on column $sideCol, row 5" }
if ("$((Session-Where { $_.id -eq $S }).attached)" -eq "1") { Ok "worker session attached" } else { Bad "attached after" "$((Session-Where { $_.id -eq $S }).attached)" }
$second = @(Get-Content "$W\state\tabs\last.tsv" -Encoding utf8 -ErrorAction SilentlyContinue | Where-Object { $_ -and -not $_.StartsWith("#") })
if ($second.Count -ge 2 -and ($second[1] -split "`t")[3] -match "haetty task") { Bad "saved args" "the task prompt in the tab set" } else { Ok "the tab set stores no task prompt" }
"worker-command = $W\bin\claude.exe`nsidebar = true`nobserve-workers = true" | Set-Content "$W\cfg\config" -Encoding ascii
$res = Run-Cli @("task", "new", "--title", "Second", "--base", "main", "--json") -Cwd $R
$j = $null; try { $j = $res.out | ConvertFrom-Json } catch {}
if ($j -and $j.id -eq "t2" -and $j.observable -eq $true) { Ok "observe-workers: the worker starts observable" } else { Bad "observable" "$($res.rc) $($res.all)" }
if ($j -and (Run-Cli @("screen", $j.session)).rc -eq 0) { Ok "haetty screen reads the worker" } else { Bad "screen" "$($j.session)" }
} catch { Script-Error $_ } finally { Stop-All }
Total "coordinator (Windows)"
Complete-HaettyRun (Get-HaettyFailed)
exit (Get-HaettyFailed)
