param([Parameter(Mandatory = $true)][string]$Exe)
$env:HAETTY_E2E_QUIET = "1"
. (Join-Path $PSScriptRoot "lib.ps1")
. (Join-Path $PSScriptRoot "kit.ps1")
. (Join-Path $PSScriptRoot "shared-read.ps1")
$Exe = (Resolve-Path -LiteralPath $Exe).ProviderPath
$W = New-HaettyRun "panel"
if (-not $W) { throw "panel.ps1: no run folder (lib.ps1 failed)" }
[void](New-Fakes)
$env:HAETTY_DUMP_FRAME = "$W\f.ppm"
$SID = "1b7e3c52-5f0e-4c1c-9f1b-3c2d8a1f6a11"
$Work = "$W\work"; New-Item -ItemType Directory -Force $Work | Out-Null
$PK = Claude-ProjectDir $Work; New-Item -ItemType Directory -Force $PK | Out-Null
$TP = "$PK\$SID.jsonl"; [IO.File]::WriteAllText($TP, '{"type":"user","message":{"content":"hi"}}' + "`n")

function Resizes { Log-Count "resize session" }
function Reads { Log-Count "panel: reading" }
function Files { Log-Count "panel: view file read started" }
function Ui-State { $f = "$W\state\ui"; Read-Shared $f }
function Ui-Line { (Ui-State) -replace '\s+', ' ' }
function State-Has([string]$Text) { Wait-Until { (Ui-State).Contains($Text) } $SlowMs }
function Hook([string]$Event, [hashtable]$More = @{}) {
    $j = @{ session_id = $SID; transcript_path = $TP; cwd = $Work }
    foreach ($k in $More.Keys) { $j[$k] = $More[$k] }
    Report $script:S "hook $Event" ($j | ConvertTo-Json -Compress -Depth 8)
}
function Todo([string]$Id, [object[]]$Items, [int]$Used) {
    $list = @($Items | ForEach-Object { @{ content = $_[0]; status = $_[1]; activeForm = $_[2] } })
    $line = @{ type = "assistant"; message = @{ role = "assistant"; content = @(@{ type = "tool_use"; id = $Id; name = "TodoWrite"; input = @{ todos = $list } }) } } | ConvertTo-Json -Compress -Depth 8
    [IO.File]::AppendAllText($TP, "$line`n")
    Hook PostToolUse @{ tool_name = "TodoWrite"; tool_use_id = $Id; tool_input = @{ todos = $list } }
    Report $script:S "statusline" (@{ context_window = @{ used_percentage = $Used } } | ConvertTo-Json -Compress)
}
function Open-Panel([string]$Config) {
    [IO.File]::WriteAllText("$W\cfg\config", "restore-tabs = false`nobserve-new-tabs = true`n$Config")
    Open-Gui 130 36 "cmd.exe" @("/d", "/k") $Work
    [void](Wait-Until { (Sess id) } 10000)
    $script:S = Sess id
}

try {
    Open-Panel "sidebar-panel = on`n"
    $g0 = Grid
    if ($script:S -and $g0 -match '^(\d+)x' -and [int]$Matches[1] -le 90) { Ok "sidebar-panel = on: a cmd tab with the sidebar docked, the session has $g0" } else { Bad "start" "grid '$g0'" }
    if ((Reads) -eq 0) { Ok "a cmd tab has no transcript: nothing is read" } else { Bad "shell reads" "$(Reads)" }
    Snap "shell"

    Keys "claude{ENTER}" 300
    if (-not (Wait-Until { @(Fake-Starts).Count -ge 1 } 15000)) { throw "the fake claude did not start" }
    Hook SessionStart @{ source = "startup"; model = "claude-haiku-5-5" }
    Hook UserPromptSubmit
    [void](Wait-Until { (Reads) -ge 1 -and (Sess claude_session) -eq $SID } $SlowMs)
    Start-Sleep 1
    if ((Sess claude_session) -eq $SID -and (Grid) -eq $g0) { Ok "the cmd tab became a Claude Code tab with the grid unchanged ($g0)" } else { Bad "claude tab" "$(Sess claude_session), $(Grid)" }
    if ((Reads) -ge 1) { Ok "the tab's transcript was read when its Claude Code state arrived ($(Reads) read)" } else { Bad "first read" "$(Reads)" }
    Snap "claude"

    $r0 = Resizes
    Keys "^+h"; Keys "^+h"
    if (State-Has "sidebar-panel-fold = folded") { Ok "Ctrl+Shift+H twice leaves the panel folded for every tab, and the state file says so" } else { Bad "fold state" (Ui-Line) }
    Keys "^+h"
    if (State-Has "sidebar-panel-fold = open") { Ok "Ctrl+Shift+H again opens it, the state file says open" } else { Bad "open state" (Ui-Line) }
    Keys "^+j"
    if (State-Has "sidebar-panel-view = todo") { Ok "Ctrl+Shift+J goes to the next view (To-do), kept in the state file" } else { Bad "view state" (Ui-Line) }
    Keys "^+j"; Keys "^+j"
    if ((Resizes) -eq $r0 -and (Grid) -eq $g0) { Ok "folding, unfolding and three view changes: zero resize lines, the grid is unchanged" } else { Bad "keys resize" "$((Resizes) - $r0) lines, $(Grid)" }
    if (-not (Wait-Until { $u = Ui-State; $u -and -not $u.Contains("sidebar-panel-view") } $SlowMs)) { Bad "view back to the default" (Ui-Line) } else { Ok "three view changes come back to Workflow: the default is not written" }

    Keys "^+j"
    $n0 = Reads
    Todo "t1" @(@("Read the code", "in_progress", "Reading"), @("Write the panel", "pending", "Writing")) 21
    if (Wait-Until { (Reads) -gt $n0 }) { Ok "a to-do list written to the transcript was read when the tab's state changed ($n0 -> $(Reads) reads)" } else { Bad "list read" "$n0 -> $(Reads)" }
    Start-Sleep 1
    if ((Resizes) -eq $r0 -and (Grid) -eq $g0) { Ok "new data in the transcript: zero resize lines, the grid is unchanged" } else { Bad "data resize" "$((Resizes) - $r0) lines, $(Grid)" }
    Snap "todo-1"
    $n0 = Reads
    Todo "t2" @(@("Read the code", "completed", "Reading"), @("Write the panel", "in_progress", "Writing"), @("Check it", "pending", "Checking")) 34
    $again = Wait-Until { (Reads) -gt $n0 }
    Start-Sleep 1
    if ($again -and (Resizes) -eq $r0) { Ok "a second list: read again, zero resize lines" } else { Bad "second list" "$n0 -> $(Reads), $((Resizes) - $r0) lines" }
    Snap "todo-2"
    Keys "^+j"; Keys "^+j"

    $r0 = Resizes; $g1 = Grid
    Palette "Workflow graph"
    if (Wait-Until { (Log-Count "workflow graph: opened") -eq 1 }) { Ok "the palette's Workflow graph opens the overlay" } else { Bad "graph open" "$(Log-Count 'workflow graph: opened')" }
    Snap "graph"
    Keys "{DOWN}"; Keys "{UP}"; Keys "{ESC}"
    if (Wait-Until { (Log-Count "workflow graph: closed") -eq 1 }) { Ok "Esc closes the graph" } else { Bad "graph close" "$(Log-Count 'workflow graph: closed')" }
    if ((Resizes) -eq $r0 -and (Grid) -eq $g1) { Ok "opening, moving in and closing the graph: zero resize lines, the grid is unchanged" } else { Bad "graph resize" "$((Resizes) - $r0) lines, $(Grid)" }
    $n0 = Reads
    Start-Sleep 8
    if ((Reads) -eq $n0) { Ok "no read without an event, however long the panel stays up or the graph was opened (0 reads in 8 s)" } else { Bad "idle reads" "$n0 -> $(Reads)" }
    Stop-Gui

    [IO.File]::WriteAllText("$W\diagram.txt", "a ┌──┐`n`tb └──┘`n")
    Open-Panel "sidebar-panel = on`npanel-view.diagram.file = $W\diagram.txt`n"
    $f0 = Files; $r0 = Resizes; $g0 = Grid
    Keys "^+j"; Keys "^+j"
    [void](Wait-Until { (Files) - $f0 -ge 1 } $SlowMs); Start-Sleep 1
    if ((Files) - $f0 -eq 1) { Ok "switching to the Diagram view read its file once" } else { Bad "file read" "$((Files) - $f0)" }
    Snap "diagram"
    Start-Sleep 5
    if ((Files) - $f0 -eq 1) { Ok "no read of the file without a trigger (idle 5 s)" } else { Bad "file idle" "$((Files) - $f0)" }
    Keys "^+h"; Keys "^+h"
    [void](Wait-Until { (Files) - $f0 -ge 2 } $SlowMs); Start-Sleep 1
    if ((Files) - $f0 -eq 2) { Ok "folding and unfolding again read it once more" } else { Bad "file unfold" "$((Files) - $f0)" }
    if ((Resizes) -eq $r0 -and (Grid) -eq $g0) { Ok "file reads: zero resize lines, the grid is unchanged" } else { Bad "file resize" "$((Resizes) - $r0) lines, $(Grid)" }
    Stop-Gui

    Open-Panel "sidebar-panel = off`n"
    $r0 = Resizes; $n0 = Reads; $f0 = Files; $g0 = Grid; $u0 = Ui-State
    Keys "^+h"; Keys "^+j"
    Start-Sleep 1
    Snap "off"
    if ((Resizes) -eq $r0 -and (Reads) -eq $n0 -and (Files) -eq $f0 -and (Grid) -eq $g0 -and (Ui-State) -eq $u0) { Ok "sidebar-panel = off: the keys change nothing and nothing is read" } else { Bad "off" "$((Resizes) - $r0) resizes, $((Reads) - $n0) reads, $(Grid), $(Ui-Line)" }
} catch { Script-Error $_ } finally { Stop-All }
Total "panel (Windows)"
exit (Get-HaettyFailed)
