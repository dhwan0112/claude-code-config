# Windows: messages between sessions end to end (the Linux messages.sh; stage PT). A GUI whose tab runs the fake claude
# of kit.ps1 (the coordinator) and a worker t1 made with `haetty task new` from it (detached); every fake records the
# keys it reads. HAETTY_COORDINATOR in the worker and parent= in its task record; `haetty send` queues and the daemon
# delivers after the turn ends (nothing before the first turn, nothing during a permission question; a header line,
# the text, Enter), `--list` (text, --json), `--cancel`; `haetty ask` from the worker reaches the idle coordinator and
# is answered by `haetty send` (printed by ask, not pasted into the worker), waits while the coordinator is busy and is
# answered by the person in the sidebar's asks line (Ctrl+Shift+E, Enter, the answer typed), times out with 124; "Stop
# messages to this tab" (refused afterwards, the waiting one withdrawn, nothing delivered) and "Receive messages";
# `haetty handoff` (the request to itself, then with a summary a new detached session t2 whose first prompt carries
# the summary, `wait worker t2` gets its report); "Move tab to new window" (a second GUI process shows the worker; the
# first window's tab set no longer has it); no message text in the logs; message lines in the event log. Not ported:
# the frame dumps. Writes only in its run directory.
#   $env:HAETTY_TEST_TMP = "$env:PUBLIC\haetty-test"; pwsh -File messages.ps1 -Exe C:\...\haetty.exe
# The haetty window must stay in the foreground. Exit code: the number of failed checks; 77 the desktop was in use
# (SKIP); 2 stopped.
param([Parameter(Mandatory = $true)][string]$Exe)
. (Join-Path $PSScriptRoot "lib.ps1")
. (Join-Path $PSScriptRoot "kit.ps1")
$W = New-HaettyRun "msg"
if (-not $W) { throw "messages.ps1: no run folder (lib.ps1 failed)" }
[void](New-Fakes)
"worker-command = $W\bin\claude.exe`nsidebar = true" | Set-Content "$W\cfg\config" -Encoding ascii
$R = "$W\proj"; New-Item -ItemType Directory -Force $R | Out-Null
RepoGit $R init -q -b main; Set-Content "$R\a.txt" "one" -Encoding ascii; RepoGit $R add .; RepoGit $R commit -qm one
$WT = "$W\proj-tasks\t1-port-the-tests"
function Hk([string]$Id, [string]$Event, [string]$Json) { Report $Id "hook $Event" $Json }
function Sub([string]$Id) { Hk $Id UserPromptSubmit "{`"session_id`":`"c-$Id`"}" }
function Turn-End([string]$Id, [string]$Msg = "ok") { Hk $Id Stop "{`"session_id`":`"c-$Id`",`"last_assistant_message`":`"$Msg`"}" }
function As([string]$Id, [string[]]$Arguments, [hashtable]$More = @{}) { $e = @{ HAETTY_SESSION_ID = $Id }; foreach ($k in $More.Keys) { $e[$k] = $More[$k] }; Run-Cli $Arguments -Env $e -Cwd $R }
function Bg-As([string]$Id, [string[]]$Arguments, [hashtable]$More = @{}) { $e = @{ HAETTY_SESSION_ID = $Id }; foreach ($k in $More.Keys) { $e[$k] = $More[$k] }; Start-Cli $Arguments -Env $e -Cwd $R }
function Session-Of([string]$Id) { @(Sessions | Where-Object { $_.id -eq $Id }) | Select-Object -First 1 }
function In-Of([string]$Id) { Fake-In ([int](Session-Of $Id).pid) }
function Lines-Of([string]$Text) { @($Text -split "\r\n|\r|\n") }

try {
Open-Gui 160 32 "$W\bin\claude.exe" @() $R
$CS = (@(Sessions | Where-Object { $_.cwd.TrimEnd('\') -eq $R }) | Select-Object -First 1).id
if ($CS) { Ok "coordinator tab: session $CS" } else { Bad "coordinator" ((Sessions | ConvertTo-Json -Compress)) }
Hk $CS SessionStart "{`"session_id`":`"c-$CS`"}"; Sub $CS; Turn-End $CS
$res = As $CS @("task", "new", "--title", "Port the tests")
Start-Sleep 1
$S = (@(Sessions | Where-Object { $_.cwd.TrimEnd('\') -eq $WT }) | Select-Object -First 1).id
if ($S -and $res.out -match '^t1 on ') { Ok "task new: worker $S" } else { Bad "task new" "$($res.rc) $($res.all)" }
$wpid = [int](Session-Of $S).pid
$envText = if (Test-Path "$W\fake\in\$wpid.env") { [IO.File]::ReadAllText("$W\fake\in\$wpid.env") } else { "" }
if ($envText -match "(?m)^HAETTY_COORDINATOR=$CS\r?$") { Ok "worker environment: HAETTY_COORDINATOR is the coordinator's session" } else { Bad "coordinator env" "pid $wpid" }
if ((Get-Content "$W\state\tasks\t1.task" -Raw -ErrorAction SilentlyContinue) -match "(?m)^parent=$CS\r?$") { Ok "task record: parent is the coordinator" } else { Bad "parent" (Get-Content "$W\state\tasks\t1.task" -Raw -ErrorAction SilentlyContinue) }
$res = As $CS @("send", "t1", "Start with the parser tests.")
if ($res.out -match "^message 1 queued for ${S}: delivered when its turn ends") { Ok "send t1: queued (no turn yet)" } else { Bad "send queued" $res.all }
$res = As $CS @("send", "--list")
if ($res.out -match "(?m)^1 message queued $CS → ${S}: Start with the parser tests\.$") { Ok "send --list: the waiting message" } else { Bad "list" $res.all }
$lj = @((As $CS @("send", "--list", "--json")).out | ConvertFrom-Json)
if ($lj.Count -ge 1 -and $lj[0].id -eq 1 -and $lj[0].state -eq "queued" -and $lj[0].to -eq $S) { Ok "send --list --json" } else { Bad "list json" ($lj | ConvertTo-Json -Compress) }
Start-Sleep 0.5
if (-not (In-Of $S)) { Ok "0 bytes before the worker's first turn" } else { Bad "early" (In-Of $S) }
Hk $S SessionStart "{`"session_id`":`"c-$S`"}"; Sub $S
Hk $S PermissionRequest "{`"session_id`":`"c-$S`",`"tool_name`":`"Bash`"}"
Start-Sleep 0.5
if (-not (In-Of $S)) { Ok "0 bytes while a permission question waits" } else { Bad "during question" (In-Of $S) }
Turn-End $S; Start-Sleep 1
$in = In-Of $S; $ls = Lines-Of $in
if (($ls | Where-Object { $_.StartsWith("[haetty: message 1 from $CS; answer with: haetty send $CS") }) -and ($ls -contains "Start with the parser tests.")) { Ok "delivered after the turn: header and text" } else { Bad "delivery" ($in -replace "`r", '\r' -replace "`n", '\n') }
$cr = ([regex]::Matches($in, "`r")).Count; $lf = ([regex]::Matches($in, "`n")).Count
Write-Host "INFO the worker read $($in.Length) characters, $cr CR and $lf LF (a paste's newline and one Enter through ConPTY)"
if ($cr -eq 2 -and $lf -eq 0) { Ok "one paste (its newline) and one Enter: two CRs" } else { Bad "enter" "$cr CR, $lf LF" }
Sub $S
$res = As $CS @("send", $S, "never"); $mid = ($res.out -split '\s+')[1]
if ((As $CS @("send", "--cancel", $mid)).out -match "(?m)^message $mid withdrawn$") { Ok "send --cancel $mid" } else { Bad "cancel" $res.all }
Turn-End $S; Start-Sleep 1
if ((In-Of $S) -match "never") { Bad "cancelled" "arrived" } else { Ok "a withdrawn message never arrives" }
$job = Bg-As $S @("ask", "--timeout", "20", "Which branch is the base?") @{ HAETTY_COORDINATOR = $CS }
Start-Sleep 1.5
if ((Lines-Of (In-Of $CS)) | Where-Object { $_ -match "^\[haetty: question \d+ from t1, waiting for your answer; answer with: haetty send $S" }) { Ok "ask: the question reaches the coordinator's tab, from t1" } else { Bad "question" (In-Of $CS) }
if ((As $CS @("send", "t1", "main")).out -match "answered the question of $S") { Ok "send to an asking worker answers it" } else { Bad "answer" "?" }
$res = Finish-Cli $job
if ($res.rc -eq 0 -and $res.out -eq "main") { Ok "haetty ask printed the answer, exit 0" } else { Bad "ask result" "$($res.rc) $($res.all)" }
if ((Lines-Of (In-Of $S)) -contains "main") { Bad "answer pasted" "the answer reached the worker's input" } else { Ok "the answer is not pasted into the worker" }
Sub $CS
$job = Bg-As $S @("ask", "--timeout", "30", "Run the slow tests too?") @{ HAETTY_COORDINATOR = $CS }
Start-Sleep 4
if ((In-Of $CS) -match "Run the slow tests") { Bad "busy" "the question reached a busy coordinator" } else { Ok "the question waits while the coordinator is busy" }
Keys "^+e"; Keys "{DOWN}" 200; Keys "{DOWN}"; Keys "{ENTER}"
Keys "yes, all of them" 300; Keys "{ENTER}"
$res = Finish-Cli $job
if ($res.rc -eq 0 -and $res.out -eq "yes, all of them") { Ok "the person answered in the sidebar's asks line" } else { Bad "person answer" "$($res.rc) $($res.all)" }
if ((As $CS @("send", "--list")).out -match "slow tests") { Bad "answered" "the question still waits for the coordinator" } else { Ok "an answered question no longer waits for the coordinator" }
Keys "{ESC}"
$res = As $S @("ask", "--timeout", "2", "Anyone?")
if ($res.rc -eq 124 -and $res.all -match "no answer within 2 s") { Ok "ask: no answer: exit 124, withdrawn" } else { Bad "ask timeout" "$($res.rc) $($res.all)" }
if ((As $CS @("send", "--list")).out -match "Anyone") { Bad "timeout" "still listed" } else { Ok "a timed-out question is not listed" }
Turn-End $CS
Sub $CS
[void](As $S @("send", $CS, "status: halfway"))
Start-Sleep 0.5
Palette "stop messages"; Start-Sleep 0.5
$res = As $S @("send", $CS, "more")
if ($res.rc -eq 1 -and $res.all -match "does not receive messages") { Ok "Stop messages: refused afterwards" } else { Bad "stopped" "$($res.rc) $($res.all)" }
if ((As $CS @("send", "--list")).out -match "halfway") { Bad "stop" "the waiting one stayed" } else { Ok "Stop messages: the waiting one withdrawn" }
Turn-End $CS; Start-Sleep 0.8
if ((In-Of $CS) -match "halfway") { Bad "stop" "delivered" } else { Ok "nothing delivered after Stop messages" }
Palette "receive messages"; Start-Sleep 0.3
$hdir = "$W\state\handoffs\"
$res = As $CS @("handoff", "--model", "haiku")
if ($res.all -match "this session writes the hand-over summary to $([regex]::Escape($hdir))") { Ok "handoff: asked this session for the summary" } else { Bad "handoff ask" $res.all }
Start-Sleep 1
if ((Lines-Of (In-Of $CS)) | Where-Object { $_ -match "^haetty handoff --summary `"?$([regex]::Escape(($hdir -replace '\\', '/'))).* --to new-tab --model haiku" }) { Ok "the request reached the idle tab (a message to itself)" } else { Bad "handoff request" ((Lines-Of (In-Of $CS)) | Select-Object -Last 3) }
[IO.File]::WriteAllText("$W\sum.md", "# Parser port`n`nDone: lexer. Left: the CRLF tests.`nFiles: src/parser.rs`nEnd: cargo test passes.`n")
$res = As $CS @("handoff", "--summary", "$W\sum.md", "--model", "haiku")
if ($res.out -match "^t2: session .* detached .*; summary $([regex]::Escape("$($hdir)t2.md")); its report: haetty wait worker t2") { Ok "handoff --summary: t2, a detached session" } else { Bad "handoff" $res.all }
$t2 = Get-Content "$W\state\tasks\t2.task" -Raw -ErrorAction SilentlyContinue
if ($t2 -match "(?m)^parent=$CS\r?$" -and $t2 -match "(?m)^session=.") { Ok "t2's record: its session and parent" } else { Bad "t2 record" $t2 }
$S2 = if ($t2 -match "(?m)^session=(\S+)") { $Matches[1] } else { "" }
Start-Sleep 1
$a2 = (@(Fake-Args ([int](Session-Of $S2).pid)) -join "`n")
if ($a2 -match "haetty handoff t2: you continue the work of session $CS" -and $a2 -match "Done: lexer" -and (@(Fake-Args ([int](Session-Of $S2).pid)) -contains "--model")) { Ok "the new session's first prompt: the summary and the report" } else { Bad "t2 args" ($a2.Substring(0, [Math]::Min(200, $a2.Length))) }
if (@((Run-Cli @("workers")).out -split "`r?`n") -match "^t2 +no_report +$S2 ") { Ok "workers: t2" } else { Bad "workers t2" (Run-Cli @("workers")).out }
$job = Start-Cli @("wait", "--timeout", "20", "worker", "t2", "--until", "needs_review")
Start-Sleep 1.5; Hk $S2 SessionStart "{`"session_id`":`"c-$S2`"}"; Sub $S2; Turn-End $S2 'STATUS: needs_review\nEVIDENCE: cargo test'
$res = Finish-Cli $job
if ($res.rc -eq 0 -and $res.out -match "^t2 is needs_review") { Ok "the original receives the new session's report: wait worker t2" } else { Bad "wait t2" "$($res.rc) $($res.all)" }
Palette "attach detached"; Start-Sleep 1
$n0 = "$((Session-Of $S).attached)"
$known = @($script:Gui.Id, ((Run-Cli @("status", "--json")).out | ConvertFrom-Json).daemon_pid)
Keys "%2"; Palette "move tab to new window"; Start-Sleep 3
$exeFull = (Resolve-Path -LiteralPath $Exe).ProviderPath
$second = @(Get-CimInstance Win32_Process | Where-Object { $_.ExecutablePath -ieq $exeFull -and $known -notcontains $_.ProcessId -and $known -contains $_.ParentProcessId })
$second = @($second | Where-Object { (Get-Process -Id $_.ProcessId -ErrorAction SilentlyContinue).MainWindowHandle -ne 0 })
$script:Extra = @($second.ProcessId)
$n1 = "$((Session-Of $S).attached)"
if ($n0 -eq "1" -and $n1 -eq "1" -and $second.Count -eq 1) { Ok "Move tab to new window: a second window (pid $($second[0].ProcessId)) shows the worker" } else { Bad "move" "attached $n0 -> $n1, second windows: $($second.Count)" }
$tabs = @(Get-Content "$W\state\tabs\last.tsv" -Encoding utf8 -ErrorAction SilentlyContinue | Where-Object { $_ -and -not $_.StartsWith("#") })
if ($tabs.Count -ge 1 -and -not ($tabs -match "t1-port-the-tests")) { Ok "the tab set is the first window's: the moved tab is not in it" } else { Bad "tab set" ($tabs -join ' / ') }
$leak = Log-Has @("parser tests", "Which branch", "slow tests", "all of them", "halfway", "Done: lexer")
if (-not $leak) { $leak = @(Get-ChildItem "$W\state" -Filter "events*" -ErrorAction SilentlyContinue | Select-String -Pattern "parser tests|Which branch|slow tests|halfway|Done: lexer" -List).Count }
if ($leak) { Bad "log" "message text in a log: $leak" } else { Ok "no message text in the logs" }
if (Get-ChildItem "$W\state" -Recurse -File -ErrorAction SilentlyContinue | Select-String -Pattern "message_delivered" -SimpleMatch -List) { Ok "event log: message lines" } else { Bad "events" ((Get-ChildItem "$W\state").Name -join ' ') }
} catch { Script-Error $_ } finally { Stop-All }
Total "messages (Windows)"
Complete-HaettyRun (Get-HaettyFailed)
exit (Get-HaettyFailed)
