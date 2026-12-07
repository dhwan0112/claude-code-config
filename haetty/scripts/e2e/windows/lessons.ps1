# Windows: from hand corrections to checks, end to end (the Linux lessons.sh; stage PL, record
# docs/history/2026-12-01-pl.md). First, without a window: the lessons file's lock on NTFS ($LockRounds rounds of
# $LockCalls `haetty lesson add` calls started at once in one repository: every call exits 0, every note lands under
# its own id, no .lock or .tmp file stays). Then a GUI whose tab runs the fake claude of kit.ps1 in a repository with
# a small docs\RULES.md; hook events sent by this script (Windows paths, JSON-escaped) make a rejected write and a
# repeated failing command; the dim mark comes, the note line keeps a note with its group (Ctrl+Shift+N and the
# palette), the second note in a group asks for a check, `e` in the Lessons overlay starts a worker (a fake one) whose
# verified report turns the group encoded; `haetty lesson encoded --rule` changes one RULES.md row; a failed command
# naming the check logs "caught by"; x and m in the overlay; `haetty send --wait`. No note, prompt or command text in
# a log. Not ported: the four frame PNGs. Writes only in its run directory.
#   $env:HAETTY_TEST_TMP = "$env:PUBLIC\haetty-test"; pwsh -File lessons.ps1 -Exe C:\...\haetty.exe [-LockOnly]
# -LockOnly runs the lock check alone: no window, no keys, no daemon, so it needs no idle desktop. Without it the
# haetty window must stay in the foreground. Exit code: the number of failed checks; 77 the desktop was in use
# (SKIP); 2 stopped.
param([Parameter(Mandatory = $true)][string]$Exe, [switch]$LockOnly)
. (Join-Path $PSScriptRoot "lib.ps1")
. (Join-Path $PSScriptRoot "kit.ps1")
$LockRounds = 6; $LockCalls = 8
function New-WindowlessRun([string]$Name) {
    $run = Initialize-HaettyGuard -Name HAETTY_TEST_TMP
    Set-HaettyClaudeGuard
    $w = Join-Path $run $Name; Assert-HaettyPath $w
    foreach ($d in $w, "$w\state", "$w\cfg", "$w\home") { New-Item -ItemType Directory -Force $d | Out-Null }
    $env:HAETTY_INSTANCE = "dev"; $env:HAETTY_SOCKET = "\\.\pipe\haetty-e2e-$Name-$PID"
    $env:HAETTY_STATE_DIR = "$w\state"; $env:HAETTY_CONFIG_DIR = "$w\cfg"; $env:USERPROFILE = "$w\home"; $env:HOME = "$w\home"
    $w
}
function Test-LessonLock {
    $repo = "$W\lockrepo"; Assert-HaettyPath $repo
    New-Item -ItemType Directory -Force "$repo\.git" | Out-Null
    $failed = @()
    for ($round = 1; $round -le $LockRounds; $round++) {
        $started = @(for ($i = 1; $i -le $LockCalls; $i++) { Start-Cli @("lesson", "add", "lock round $round call $i", "--group", "lock") -Cwd $repo })
        foreach ($call in $started) { $res = Finish-Cli $call 30000; if ($res.rc -ne 0) { $failed += "round ${round}: exit $($res.rc): $($res.all)" } }
    }
    $want = $LockRounds * $LockCalls
    $rows = @(Get-Content "$repo\.haetty\lessons.tsv" -Encoding utf8 -ErrorAction SilentlyContinue | Where-Object { $_ -cmatch '^L\d+\t' })
    $ids = @($rows | ForEach-Object { ($_ -split "`t")[0] } | Sort-Object -Unique)
    $notes = @($rows | ForEach-Object { ($_ -split "`t")[4] } | Sort-Object -Unique)
    $stray = @(Get-ChildItem "$repo\.haetty" -Force -ErrorAction SilentlyContinue | Where-Object { $_.Name -match '\.(lock|tmp)$' } | ForEach-Object { $_.Name })
    if (-not $failed.Count -and $rows.Count -eq $want -and $ids.Count -eq $want -and $notes.Count -eq $want -and -not $stray.Count) {
        Ok "the lessons file's lock on NTFS: $LockRounds rounds of $LockCalls ``haetty lesson add`` at once, $want of $want notes landed, each under its own id, no .lock or .tmp left"
    } else {
        Bad "lesson lock" "$($rows.Count) rows, $($ids.Count) ids, $($notes.Count) different notes of $want; $($failed.Count) call(s) failed: $(($failed | Select-Object -First 3) -join ' | '); left behind: $($stray -join ', ')"
    }
}
if ($LockOnly) {
    $W = New-WindowlessRun "lessonlock"
    try { Test-LessonLock } catch { Script-Error $_ }
    Total "lessons -LockOnly (Windows)"
    Complete-HaettyRun (Get-HaettyFailed)
    exit (Get-HaettyFailed)
}
$W = New-HaettyRun "lessonrun"
if (-not $W) { throw "lessons.ps1: no run folder (lib.ps1 failed)" }
[void](New-Fakes)
"worker-command = $W\bin\claude.exe`nsidebar = true" | Set-Content "$W\cfg\config" -Encoding ascii
$Utf8 = New-Object Text.UTF8Encoding $false
$R = "$W\proj"; New-Item -ItemType Directory -Force "$R\docs", "$R\src" | Out-Null
$RulesFile = "$R\docs\RULES.md"
$rules = @'
# Rules and what enforces them

| # | Rule | Enforcement | Where |
|---|---|---|---|
| 1 | Every change builds on both targets. | The gate builds both. | `scripts/gate.sh` |
| 2 | Tests never talk to the stable daemon. | `none` | CLAUDE.md |
| 3 | Names follow the glossary. | `none` | CLAUDE.md |

## Rules without an enforcement

Rows whose enforcement is `none` (a person or a session has to remember them): 2 of 3.

#2, #3
'@
[IO.File]::WriteAllText($RulesFile, $rules.Replace("`r`n", "`n") + "`n", $Utf8)
[IO.File]::WriteAllText("$R\src\b.py", "def area(w, h):`n    return w * h`n", $Utf8)
RepoGit $R init -q -b main; RepoGit $R add .; RepoGit $R commit -qm one
$L = "$R\.haetty\lessons.tsv"
function Hk([string]$Id, [string]$Event, [hashtable]$More = @{}) {
    $j = @{ session_id = "c-$Id" }; foreach ($k in $More.Keys) { $j[$k] = $More[$k] }
    Report $Id "hook $Event" ($j | ConvertTo-Json -Compress -Depth 8)
}
function Sub([string]$Id) { Hk $Id UserPromptSubmit }
function Turn-End([string]$Id, [string]$Msg = "ok") { Hk $Id Stop @{ last_assistant_message = $Msg } }
function As([string]$Id, [string[]]$Arguments) { Run-Cli $Arguments -Env @{ HAETTY_SESSION_ID = $Id } -Cwd $R }
function Col([string]$Id, [int]$N) {
    foreach ($line in @(Get-Content $L -Encoding utf8 -ErrorAction SilentlyContinue)) { $f = $line -split "`t"; if ($f[0] -ceq $Id) { return "$($f[$N - 1])" } }
    ""
}
function Book-Text { (@(Get-Content $L -Encoding utf8 -ErrorAction SilentlyContinue) -join ' / ') -replace "`t", ' | ' }
function Log-Lines([string]$Text) { @(Select-String -LiteralPath "$W\gui.log" -Pattern $Text -SimpleMatch -CaseSensitive -ErrorAction SilentlyContinue).Count }
function Wait-Log([string]$Text, [int]$Count = 1) { Wait-Until { (Log-Lines $Text) -ge $Count } 10000 }
function Lesson-Log { (@(Select-String -LiteralPath "$W\gui.log" -Pattern "lessons:" -SimpleMatch -ErrorAction SilentlyContinue | ForEach-Object { $_.Line }) | Select-Object -Last 6) -join ' / ' }
function Press([string]$Key, [int]$Times) { for ($i = 0; $i -lt $Times; $i++) { Keys $Key } }
function Task-Field([string]$Text, [string]$Name) { if ($Text -cmatch "(?m)^$Name=(.*?)\r?$") { $Matches[1].Replace('\\', '\') } else { "" } }
function Same-Folder([string]$A, [string]$B) { $A -and $B -and ($A.Replace('/', '\').TrimEnd('\') -ieq $B.Replace('/', '\').TrimEnd('\')) }
function Read-Text([string]$Path) { if ($Path -and (Test-Path -LiteralPath $Path)) { [IO.File]::ReadAllText($Path, [Text.Encoding]::UTF8) } else { "" } }

try {
Test-LessonLock
Open-Gui 160 32 "$W\bin\claude.exe" @() $R
$C = (@(Sessions | Where-Object { Same-Folder $_.cwd $R }) | Select-Object -First 1).id
if ($C) { Ok "Claude Code tab: session $C" } else { Bad "tab" ((Sessions | ConvertTo-Json -Compress)) }
Hk $C SessionStart; Sub $C; Turn-End $C
[void](Wait-Log "lessons: 0 group(s)")
$write = @{ file_path = "$R\src\a.py"; content = "x = 1" }
Sub $C
Hk $C PreToolUse @{ tool_name = "Write"; tool_use_id = "w1"; tool_input = $write }
Hk $C PermissionRequest @{ tool_name = "Write"; tool_input = $write }
Start-Sleep -Milliseconds 500
if ((Log-Lines "correction mark shown") -eq 0) { Ok "no mark while the question is open" } else { Bad "early mark" (Lesson-Log) }
Sub $C
if (Wait-Log "correction mark shown") { Ok "the rejected write: the dim mark" } else { Bad "mark" (Lesson-Log) }
if (-not (Test-Path $L)) { Ok "nothing recorded by itself" } else { Bad "auto record" (Book-Text) }
Keys "^+n"; Keys "Wrote a.py instead of renaming it" 300; Keys "{ENTER}"; Keys "names" 300; Keys "{ENTER}"; Start-Sleep -Milliseconds 500
if ((Col L1 4) -ceq "rejected" -and (Col L1 3) -ceq "src/a.py" -and (Col L1 6) -ceq "names" -and (Col L1 7) -ceq "open") { Ok "L1: rejected, src/a.py, group names, open" } else { Bad "note 1" (Book-Text) }
if (Wait-Log "correction mark gone") { Ok "the mark goes once the note is written" } else { Bad "mark gone" (Lesson-Log) }
Start-Sleep -Milliseconds 1100; Turn-End $C; Sub $C
foreach ($n in 1, 2) { Hk $C PostToolUseFailure @{ tool_name = "Bash"; tool_use_id = "b$n"; cwd = $R; tool_input = @{ command = "make lint" }; error = "exit 2"; is_interrupt = $false } }
if (-not (Wait-Log "correction mark shown" 2)) { Bad "second mark" (Lesson-Log) }
Palette "note a correction"; Keys "Ran the linter again without reading it" 300; Keys "{ENTER}"; Keys "nam" 300; Keys "{ENTER}"; Start-Sleep -Milliseconds 500
if ((Col L2 4) -ceq "repeated-failure" -and (Col L2 6) -ceq "names" -and -not (Col L2 3)) { Ok "L2: repeated-failure, the known group chosen by typing part of it" } else { Bad "note 2" (Book-Text) }
if (Wait-Log "lessons: 1 group(s) waiting") { Ok "two open notes in names: the sidebar's encode line" } else { Bad "waiting" (Lesson-Log) }
$res = As $C @("lesson", "list")
if ($res.out.Contains('names: 2 open · encode: haetty lesson encode "names"')) { Ok "lesson list: names waits" } else { Bad "list" $res.all }
Start-Sleep -Milliseconds 1100; Turn-End $C; Sub $C
$patch = @{ oldStart = 2; oldLines = 1; newStart = 2; newLines = 1; lines = @("-    return w * h", "+    return w * h") }
Hk $C PostToolUse @{ tool_name = "Edit"; tool_use_id = "e1"; tool_input = @{ file_path = "$R\src\b.py"; old_string = "w * h"; new_string = "w * h" }; tool_response = @{ structuredPatch = @($patch) } }
Turn-End $C; Start-Sleep -Milliseconds 300
[IO.File]::WriteAllText("$R\src\b.py", "def area(w, h):`n    return w * h * 1`n", $Utf8)
Sub $C; Start-Sleep -Milliseconds 800
$res = As $C @("lesson", "add", "The test talked to the stable daemon", "--group", "stable", "--incident")
if ($res.all -cmatch '(?m)^L3 noted in "stable" \(person-edit\)' -and (Col L3 3) -ceq "src/b.py:2-2" -and (Col L3 10) -ceq "yes" -and (Col L3 9) -ceq "edit:e1@$C") {
    Ok "lesson add: person-edit at src/b.py:2-2, incident, an edit snapshot as evidence" } else { Bad "add" "$($res.all) / $(Book-Text)" }
$res = As $C @("lesson", "show", "L3")
if ($res.out -cmatch "(?m)^evidence  $([regex]::Escape("edit:e1@$C")) \(kept\)\r?$") { Ok "lesson show: the snapshot is kept" } else { Bad "show" $res.all }
if (Wait-Log "lessons: 2 group(s) waiting") { Ok "one incident alone asks for a check" } else { Bad "incident" (Lesson-Log) }
Palette "lessons"; Start-Sleep -Milliseconds 500
Press "{DOWN}" 4; Keys "m"; Keys "misc" 300; Keys "{ENTER}"; Start-Sleep -Milliseconds 500
if ((Col L3 6) -ceq "misc") { Ok "m: L3 moved to misc" } else { Bad "move" (Book-Text) }
Palette "lessons"; Start-Sleep -Milliseconds 500
Press "{DOWN}" 4; Keys "x"; Start-Sleep -Milliseconds 500
if ((Col L3 7) -ceq "dropped") { Ok "x: L3 dropped" } else { Bad "drop" (Book-Text) }
Press "{UP}" 4; Keys "e" 2000
$task = Read-Text "$W\state\tasks\t1.task"
if ($task -cmatch '(?m)^lesson=names\r?$') { Ok "e: task t1 encodes names" } else { Bad "encode" "the task record: $($task -replace "`r?`n", ' / '); $(Lesson-Log)" }
$brief = Read-Text (Task-Field $task "briefing")
if ($brief.Contains("Follow the encode-in-structure skill") -and $brief.Contains("L1") -and $brief.Contains("L2") -and $brief.Contains("CHECK: <name>")) { Ok "the briefing: the notes, the instruction, CHECK" } else { Bad "briefing" ((@($brief -split "`r?`n") | Select-Object -First 20) -join ' / ') }
if ($brief -and -not $brief.Contains("make lint")) { Ok "no command string in the briefing" } else { Bad "briefing command" $(if ($brief) { "make lint" } else { "no briefing was read" }) }
$WT = Task-Field $task "worktree"; Start-Sleep 1
$S = (@(Sessions | Where-Object { Same-Folder $_.cwd $WT }) | Select-Object -First 1).id
if ($S) { Ok "the worker runs (detached): $S" } else { Bad "worker" "worktree '$WT'; sessions in: $((Sessions | ForEach-Object { $_.cwd }) -join ', ')" }
Hk $S SessionStart; Sub $S
Turn-End $S "Done.`n`nSTATUS: verified`nARTIFACT: CHECK: tools/check-names.sh; docs/RULES.md row 3`nEVIDENCE: tools/check-names.sh failed on the old a.py, passes now`nBLOCKERS: none`nNEXT_ACTION: merge t1"
[void](Wait-Until { (Col L1 7) -ceq "encoded" } 10000)
if ((Col L1 7) -ceq "encoded" -and (Col L2 7) -ceq "encoded" -and (Col L1 8) -ceq "tools/check-names.sh") { Ok "verified: L1 and L2 encoded by tools/check-names.sh" } else { Bad "encoded" (Book-Text) }
[void](As $C @("lesson", "add", "Named the helper badly", "--group", "glossary"))
$before = Read-Text $RulesFile
$res = As $C @("lesson", "encoded", "glossary", "--by", "tools/check-glossary.sh", "--rule", "999")
$open = @(Get-Content $L -Encoding utf8 -ErrorAction SilentlyContinue | Where-Object { $_ -cmatch "`tglossary`topen`t" }).Count
if ($res.all.Contains("no row #999") -and $open -ge 1 -and (Read-Text $RulesFile) -ceq $before) { Ok "encoded --rule with no such row: refused, the lesson stays open" } else { Bad "rule 999" "$($res.all) / $open open in glossary" }
$res = As $C @("lesson", "encoded", "glossary", "--by", "tools/check-glossary.sh", "--rule", "3")
if ($res.all.Contains("row #3 now names it")) { Ok "lesson encoded --rule 3" } else { Bad "encoded by hand" $res.all }
$d = @(Compare-Object @($before -split "`n") @((Read-Text $RulesFile) -split "`n") -CaseSensitive | ForEach-Object { $_.InputObject })
$row3 = '| 3 | Names follow the glossary. | Check: `tools/check-glossary.sh` (lessons, "glossary"). | CLAUDE.md |'
if (($d -ccontains $row3) -and @($d | Where-Object { $_ -cmatch '1 of 3\.$' }).Count -and ($d -ccontains '#2') -and $d.Count -eq 6) { Ok "RULES.md: row 3, the count and the list, nothing else" } else { Bad "rules" "$($d.Count) changed lines: $(($d | ForEach-Object { $_ -replace "`r", '\r' }) -join ' / ')" }
Hk $C PostToolUseFailure @{ tool_name = "Bash"; tool_use_id = "b9"; cwd = $R; tool_input = @{ command = "tools/check-names.sh" }; error = "FAIL tools/check-names.sh: src/a.py"; is_interrupt = $false }
Start-Sleep -Milliseconds 500
$events = @(Get-Content "$W\state\events.log" -Encoding utf8 -ErrorAction SilentlyContinue)
if (@($events | Where-Object { $_ -cmatch "`tlesson_caught`t" -and $_ -cmatch "names" }).Count) { Ok "caught by names (event log; the sidebar's Log: caught by names)" } else { Bad "caught" ((@($events | Where-Object { $_ -cmatch "`t(lesson_caught|correction)" }) | Select-Object -Last 3) -join ' / ') }
Sub $S
$res = As $C @("send", $S, "later", "--wait", "--timeout", "2")
if ($res.rc -eq 124 -and $res.all.Contains("still waits for $S after 2 s")) { Ok "send --wait: 124 while the worker's turn runs" } else { Bad "wait busy" "rc $($res.rc): $($res.all)" }
if ($res.all -cmatch 'message (\d+) still waits') { [void](As $C @("send", "--cancel", $Matches[1])) }
Turn-End $S; Start-Sleep -Milliseconds 300
$res = As $C @("send", $S, "now", "--wait", "--timeout", "10")
if ($res.rc -eq 0 -and $res.all.Contains("delivered to $S")) { Ok "send --wait: delivered (exit 0)" } else { Bad "wait delivered" "rc $($res.rc): $($res.all)" }
$logs = @("$W\gui.log", "$W\state\events.log" | Where-Object { Test-Path -LiteralPath $_ })
$leak = @("instead of renaming", "without reading", "stable daemon", "make lint", "Named the helper" | Where-Object { Select-String -LiteralPath $logs -Pattern $_ -SimpleMatch -CaseSensitive -Quiet })
if ($leak.Count -or $logs.Count -ne 2) { Bad "log" "text in a log: $($leak -join ', ') ($($logs.Count) of the 2 logs read)" } else { Ok "no note or command text in the logs" }
Write-Host "SKIP the four frame PNGs of lessons.sh (pl-e2e-*): pictures for a person, no check; the Windows reference frames lessons-* (reftest) cover the look"
} catch { Script-Error $_ } finally { Stop-All }
Total "lessons (Windows)"
Complete-HaettyRun (Get-HaettyFailed)
exit (Get-HaettyFailed)
