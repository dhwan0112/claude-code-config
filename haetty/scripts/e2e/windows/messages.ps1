param([Parameter(Mandatory = $true)][string]$Exe)
$env:HAETTY_E2E_QUIET = "1"
. (Join-Path $PSScriptRoot "lib.ps1")
. (Join-Path $PSScriptRoot "kit.ps1")
. (Join-Path $PSScriptRoot "shared-read.ps1")
$W = New-HaettyRun "msg"
if (-not $W) { throw "messages.ps1: no run folder (lib.ps1 failed)" }
[void](New-Fakes)
"notifications = false`nworker-command = $W\bin\claude.exe`nsidebar = auto" | Set-Content "$W\cfg\config" -Encoding ascii
$R = "$W\proj"; New-Item -ItemType Directory -Force $R | Out-Null
RepoGit $R init -q -b main; Set-Content "$R\a.txt" "one" -Encoding ascii; RepoGit $R add .; RepoGit $R commit -qm one
$WT = "$W\proj-tasks\t1-port-the-tests"
function Hk([string]$Id, [string]$Event, [string]$Json) { Report $Id "hook $Event" $Json }
function Sub([string]$Id) { Hk $Id UserPromptSubmit "{`"session_id`":`"c-$Id`"}" }
function Turn-End([string]$Id, [string]$Msg = "ok") { Hk $Id Stop "{`"session_id`":`"c-$Id`",`"last_assistant_message`":`"$Msg`"}" }
function As([string]$Id, [string[]]$Arguments, [hashtable]$More = @{}) { $e = @{ HAETTY_SESSION_ID = $Id }; foreach ($k in $More.Keys) { $e[$k] = $More[$k] }; Run-Cli $Arguments -Env $e -Cwd $R }
function Bg-As([string]$Id, [string[]]$Arguments, [hashtable]$More = @{}) { $e = @{ HAETTY_SESSION_ID = $Id }; foreach ($k in $More.Keys) { $e[$k] = $More[$k] }; Start-Cli $Arguments -Env $e -Cwd $R }
function Session-Of([string]$Id) { @(Sessions | Where-Object { $_.id -eq $Id }) | Select-Object -First 1 }
function Try-In([string]$Id, [ref]$Why) {
    $p = [int](Session-Of $Id).pid
    if ($p -le 0) { $Why.Value = "no pid for session $Id"; return $null }
    Try-ReadShared "$script:W\fake\in\$p.in" $Why
}
function In-Of([string]$Id) { Read-Shared "$W\fake\in\$([int](Session-Of $Id).pid).in" }
function Got-Line([string]$Id, [string]$Pattern) { [bool](Lines-Of (In-Of $Id) | Where-Object { $_ -match $Pattern }) }
function Worker-Id { (@(Sessions | Where-Object { $_.cwd.TrimEnd('\') -eq $WT }) | Select-Object -First 1).id }
function Env-Of([string]$Id) { Read-Shared "$W\fake\in\$([int](Session-Of $Id).pid).env" }
function Args-Of([string]$Id) { @((Read-Shared "$W\fake\in\$([int](Session-Of $Id).pid).args") -split "`n") }
function Saved-Tabs { @(Shared-Lines "$W\state\tabs\last.tsv" | Where-Object { -not $_.StartsWith("#") }) }
function Second-Windows {
    @(Get-CimInstance Win32_Process | Where-Object { $_.ExecutablePath -ieq $exeFull -and $known -notcontains $_.ProcessId -and $known -contains $_.ParentProcessId } | Where-Object { Has-Window $_.ProcessId })
}
function Lines-Of([string]$Text) { @($Text -split "\r\n|\r|\n") }

try {
Open-Gui 160 32 "$W\bin\claude.exe" @() $R
$CS = (@(Sessions | Where-Object { $_.cwd.TrimEnd('\') -eq $R }) | Select-Object -First 1).id
if ($CS) { Ok "coordinator tab: session $CS" } else { Bad "coordinator" ((Sessions | ConvertTo-Json -Compress)) }
Hk $CS SessionStart "{`"session_id`":`"c-$CS`"}"; Sub $CS; Turn-End $CS
$res = As $CS @("task", "new", "--title", "Port the tests")
[void](Wait-Until { [bool](Worker-Id) } $SlowMs)
$S = Worker-Id
if ($S -and $res.out -match '^t1 on ') { Ok "task new: worker $S" } else { Bad "task new" "$($res.rc) $($res.all)" }
$wpid = [int](Session-Of $S).pid
if (Wait-Until { (Env-Of $S) -match "(?m)^HAETTY_COORDINATOR=$CS\r?$" } $SlowMs) { Ok "worker environment: HAETTY_COORDINATOR is the coordinator's session" } else { Bad "coordinator env" "pid $wpid" }
[void](Wait-Until { $errText = ""; $null -ne (Try-In $S ([ref]$errText)) } $SlowMs)
if ((Get-Content "$W\state\tasks\t1.task" -Raw -ErrorAction SilentlyContinue) -match "(?m)^parent=$CS\r?$") { Ok "task record: parent is the coordinator" } else { Bad "parent" (Get-Content "$W\state\tasks\t1.task" -Raw -ErrorAction SilentlyContinue) }
$res = As $CS @("send", "t1", "Start with the parser tests.")
if ($res.out -match "^message 1 queued for ${S}: delivered when its turn ends") { Ok "send t1: queued (no turn yet)" } else { Bad "send queued" $res.all }
$res = As $CS @("send", "--list")
if ($res.out -match "(?m)^1 message queued $CS → ${S}: Start with the parser tests\.$") { Ok "send --list: the waiting message" } else { Bad "list" $res.all }
$lj = @((As $CS @("send", "--list", "--json")).out | ConvertFrom-Json)
if ($lj.Count -ge 1 -and $lj[0].id -eq 1 -and $lj[0].state -eq "queued" -and $lj[0].to -eq $S) { Ok "send --list --json" } else { Bad "list json" ($lj | ConvertTo-Json -Compress) }
Start-Sleep 0.5
$why = ""; $in0 = Try-In $S ([ref]$why)
if ($null -ne $in0 -and $in0.Length -eq 0) { Ok "0 bytes before the worker's first turn" } else { Bad "early" $(if ($null -eq $in0) { "read failed: $why" } else { $in0 }) }
Hk $S SessionStart "{`"session_id`":`"c-$S`"}"; Sub $S
Hk $S PermissionRequest "{`"session_id`":`"c-$S`",`"tool_name`":`"Bash`"}"
Start-Sleep 0.5
$why = ""; $in1 = Try-In $S ([ref]$why)
if ($null -ne $in1 -and $in1.Length -eq 0) { Ok "0 bytes while a permission question waits" } else { Bad "during question" $(if ($null -eq $in1) { "read failed: $why" } else { $in1 }) }
Turn-End $S
[void](Wait-Until { ([regex]::Matches((In-Of $S), "`r")).Count -ge 3 } $SlowMs); Start-Sleep 1
$in = In-Of $S; $ls = Lines-Of $in
if (($ls | Where-Object { $_.StartsWith("[haetty: message 1 from $CS, another session, not typed by the person; answer with: haetty send $CS") }) -and ($ls -contains "Start with the parser tests.")) { Ok "delivered after the turn: header and text" } else { Bad "delivery" ($in -replace "`r", '\r' -replace "`n", '\n') }
$cr = ([regex]::Matches($in, "`r")).Count; $lf = ([regex]::Matches($in, "`n")).Count
Write-Host "INFO the worker read $($in.Length) characters, $cr CR and $lf LF (a paste's newline and one Enter through ConPTY)"
if ($cr -eq 3 -and $lf -eq 0) { Ok "one paste (its two newlines) and one Enter: three CRs" } else { Bad "enter" "$cr CR, $lf LF" }
Sub $S
$res = As $CS @("send", $S, "never"); $mid = ($res.out -split '\s+')[1]
if ((As $CS @("send", "--cancel", $mid)).out -match "(?m)^message $mid withdrawn$") { Ok "send --cancel $mid" } else { Bad "cancel" $res.all }
Turn-End $S; Start-Sleep 1
$why = ""; $inCancel = Try-In $S ([ref]$why)
if ($null -eq $inCancel) { Bad "cancelled" "read failed: $why" } elseif ($inCancel -match "never") { Bad "cancelled" "arrived" } else { Ok "a withdrawn message never arrives" }
$job = Bg-As $S @("ask", "--timeout", "60", "Which branch is the base?") @{ HAETTY_COORDINATOR = $CS }
if (Wait-Until { Got-Line $CS "^\[haetty: question \d+ from t1, another session, not typed by the person, waiting for your answer; answer with: haetty send $S" } $SlowMs) { Ok "ask: the question reaches the coordinator's tab, from t1" } else { Bad "question" (In-Of $CS) }
if ((As $CS @("send", "t1", "main")).out -match "answered the question of $S") { Ok "send to an asking worker answers it" } else { Bad "answer" "?" }
$res = Finish-Cli $job
if ($res.rc -eq 0 -and $res.out -eq "main") { Ok "haetty ask printed the answer, exit 0" } else { Bad "ask result" "$($res.rc) $($res.all)" }
$why = ""; $inAns = Try-In $S ([ref]$why)
if ($null -eq $inAns) { Bad "answer pasted" "read failed: $why" } elseif ((Lines-Of $inAns) -contains "main") { Bad "answer pasted" "the answer reached the worker's input" } else { Ok "the answer is not pasted into the worker" }
Sub $CS
$job = Bg-As $S @("ask", "--timeout", "60", "Run the slow tests too?") @{ HAETTY_COORDINATOR = $CS }
if (-not (Wait-Until { (As $CS @("send", "--list")).out -match "slow tests" } 20000)) { Bad "asked" "the question is not listed" }
Start-Sleep 4
$why = ""; $inBusy = Try-In $CS ([ref]$why)
if ($null -eq $inBusy) { Bad "busy" "read failed: $why" } elseif ($inBusy -match "Run the slow tests") { Bad "busy" "the question reached a busy coordinator" } else { Ok "the question waits while the coordinator is busy" }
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
Palette "stop messages"
$gone = Wait-Until { $res = As $CS @("send", "--list"); $res.rc -eq 0 -and $res.out -notmatch "halfway" } $SlowMs
$res = As $S @("send", $CS, "more")
if ($res.rc -eq 1 -and $res.all -match "does not receive messages") { Ok "Stop messages: refused afterwards" } else { Bad "stopped" "$($res.rc) $($res.all)" }
if (-not $gone) { Bad "stop" "the waiting one stayed" } else { Ok "Stop messages: the waiting one withdrawn" }
Turn-End $CS; Start-Sleep 0.8
$why = ""; $inStop = Try-In $CS ([ref]$why)
if ($null -eq $inStop) { Bad "stop" "read failed: $why" } elseif ($inStop -match "halfway") { Bad "stop" "delivered" } else { Ok "nothing delivered after Stop messages" }
Palette "receive messages"
$hdir = "$W\state\handoffs\"
[void](Wait-Until { $script:res = As $CS @("handoff", "--model", "haiku"); $script:res.all -notmatch "does not receive messages" } $SlowMs)
if ($res.all -match "this session writes the hand-over summary to $([regex]::Escape($hdir))") { Ok "handoff: asked this session for the summary" } else { Bad "handoff ask" $res.all }
if (Wait-Until { Got-Line $CS "^haetty handoff --summary `"?$([regex]::Escape(($hdir -replace '\\', '/'))).* --to new-tab --model haiku" } $SlowMs) { Ok "the request reached the idle tab (a message to itself)" } else { Bad "handoff request" ((Lines-Of (In-Of $CS)) | Select-Object -Last 3) }
[IO.File]::WriteAllText("$W\sum.md", "# Parser port`n`nDone: lexer. Left: the CRLF tests.`nFiles: src/parser.rs`nEnd: cargo test passes.`n")
$res = As $CS @("handoff", "--summary", "$W\sum.md", "--model", "haiku")
if ($res.out -match "^t2: session .* detached .*; summary $([regex]::Escape("$($hdir)t2.md")); its report: haetty wait worker t2") { Ok "handoff --summary: t2, a detached session" } else { Bad "handoff" $res.all }
$t2 = Get-Content "$W\state\tasks\t2.task" -Raw -ErrorAction SilentlyContinue
if ($t2 -match "(?m)^parent=$CS\r?$" -and $t2 -match "(?m)^session=.") { Ok "t2's record: its session and parent" } else { Bad "t2 record" $t2 }
$S2 = if ($t2 -match "(?m)^session=(\S+)") { $Matches[1] } else { "" }
[void](Wait-Until { (Args-Of $S2) -contains "--model" } $SlowMs)
$a2 = (Args-Of $S2) -join "`n"
if ($a2 -match "haetty handoff t2: you continue the work of session $CS" -and $a2 -match "Done: lexer" -and ((Args-Of $S2) -contains "--model")) { Ok "the new session's first prompt: the summary and the report" } else { Bad "t2 args" ($a2.Substring(0, [Math]::Min(200, $a2.Length))) }
if (@((Run-Cli @("workers")).out -split "`r?`n") -match "^t2 +no_report +$S2 ") { Ok "workers: t2" } else { Bad "workers t2" (Run-Cli @("workers")).out }
$job = Start-Cli @("wait", "--timeout", "20", "worker", "t2", "--until", "needs_review")
Start-Sleep 1.5; Hk $S2 SessionStart "{`"session_id`":`"c-$S2`"}"; Sub $S2; Turn-End $S2 'STATUS: needs_review\nEVIDENCE: cargo test'
$res = Finish-Cli $job
if ($res.rc -eq 0 -and $res.out -match "^t2 is needs_review") { Ok "the original receives the new session's report: wait worker t2" } else { Bad "wait t2" "$($res.rc) $($res.all)" }
Palette "attach detached"
[void](Wait-Until { "$((Session-Of $S).attached)" -eq "1" } $SlowMs)
$n0 = "$((Session-Of $S).attached)"
$known = @($script:Gui.Id, ((Run-Cli @("status", "--json")).out | ConvertFrom-Json).daemon_pid)
$exeFull = (Resolve-Path -LiteralPath $Exe).ProviderPath
$shown = Wait-Until { (Saved-Tabs) -match "t1-port-the-tests" } $SlowMs
Keys "%2"; Palette "move tab to new window"
[void](Wait-Until { (Second-Windows).Count -ge 1 -and "$((Session-Of $S).attached)" -eq "1" -and -not ((Saved-Tabs) -match "t1-port-the-tests") } $SlowMs); Start-Sleep 1
$second = @(Second-Windows)
foreach ($moved in $second) { Register-Stop $moved.ProcessId }
$n1 = "$((Session-Of $S).attached)"
if ($n0 -eq "1" -and $n1 -eq "1" -and $second.Count -eq 1) { Ok "Move tab to new window: a second window (pid $($second[0].ProcessId)) shows the worker" } else { Bad "move" "attached $n0 -> $n1, second windows: $($second.Count)" }
$tabs = @(Saved-Tabs)
if ($shown -and $tabs.Count -ge 1 -and -not ($tabs -match "t1-port-the-tests")) { Ok "the tab set is the first window's: the moved tab is not in it" } else { Bad "tab set" "listed before the move: $shown; after: $($tabs -join ' / ')" }
$leak = Log-Has @("parser tests", "Which branch", "slow tests", "all of them", "halfway", "Done: lexer")
if (-not $leak) { $leak = @(Get-ChildItem "$W\state" -Filter "events*" -ErrorAction SilentlyContinue | Select-String -Pattern "parser tests|Which branch|slow tests|halfway|Done: lexer" -List).Count }
if ($leak) { Bad "log" "message text in a log: $leak" } else { Ok "no message text in the logs" }
if (Get-ChildItem "$W\state" -Recurse -File -ErrorAction SilentlyContinue | Select-String -Pattern "message_delivered" -SimpleMatch -List) { Ok "event log: message lines" } else { Bad "events" ((Get-ChildItem "$W\state").Name -join ' ') }
} catch { Script-Error $_ } finally { Stop-All }
Total "messages (Windows)"
Complete-HaettyRun (Get-HaettyFailed)
exit (Get-HaettyFailed)
