# Windows: the sidebar and the claude proxy in a GUI tab (the Linux sidebar.sh; stage PH, H1 and H2; DESIGN.md 13). A cmd
# tab in a wide window: `claude --model haiku` typed in it runs through the proxy folder's claude.cmd and
# haetty-headless claude-proxy (the fake claude of kit.ps1 records its arguments: --settings added, --model kept); the
# hooks of Claude Code's order (sent by this script for the tab's session: SessionStart, a prompt, five agents of which
# one nested and one in the background, a question of one agent) make it a Claude Code tab with the sidebar's Agents;
# `haetty agents` lists them (a Windows path's file name as the target); the grid never changes; idle CPU with five
# agents running; q and Enter end it and the tab is a cmd tab again; the tab set keeps the conversation (no key-like
# value, no prompt, the tab named cmd after its program; readable by no other account) and a restart types
# `claude <its arguments> --resume ID` into cmd (a Hangul folder with a space), through the proxy again;
# restore-claude-args = none. A narrow window: the sidebar
# over the terminal (Ctrl+Shift+S), an agent's record (Enter). The docked sidebar from the keyboard (Ctrl+Shift+E):
# typed text stays out of the program, Esc gives the keyboard back. Not ported: zsh with ~/.local/bin first (the
# shell integration is not done on Windows: README), the themes' frame dumps. Writes only in its run directory.
#   $env:HAETTY_TEST_TMP = "$env:PUBLIC\haetty-test"; pwsh -File sidebar.ps1 -Exe C:\...\haetty.exe
# haetty-headless.exe must be beside haetty.exe (the proxy runs it). The haetty window must stay in the foreground.
# Exit code: the number of failed checks; 77 the desktop was in use (SKIP); 2 stopped.
param([Parameter(Mandatory = $true)][string]$Exe)
. (Join-Path $PSScriptRoot "lib.ps1")
. (Join-Path $PSScriptRoot "kit.ps1")
$W = New-HaettyRun "sidebar"
if (-not $W) { throw "sidebar.ps1: no run folder (lib.ps1 failed)" }
[void](New-Fakes)
$SID = "0f0fc5c9-9b5a-4538-81fb-def23b2a894b"
$Work = "$W\work"; New-Item -ItemType Directory -Force $Work | Out-Null
$PK = Claude-ProjectDir $Work; New-Item -ItemType Directory -Force "$PK\$SID\subagents" | Out-Null
$TP = "$PK\$SID.jsonl"; Set-Content $TP '{"type":"user","message":{"content":"hi"}}' -Encoding ascii
@'
{"type":"user","timestamp":"2026-11-17T12:00:00.000Z","message":{"role":"user","content":"List the files of the parser crate"}}
{"type":"assistant","timestamp":"2026-11-17T12:00:02.000Z","message":{"content":[{"type":"tool_use","name":"Glob","input":{"pattern":"src/**/*.rs"}}],"usage":{"input_tokens":3,"cache_read_input_tokens":14000,"output_tokens":120}}}
{"type":"assistant","timestamp":"2026-11-17T12:00:09.000Z","message":{"content":[{"type":"text","text":"The parser crate has 4 files; parser.rs holds the loop."}],"usage":{"input_tokens":1,"output_tokens":40}}}
'@ | Set-Content "$PK\$SID\subagents\agent-a1.jsonl" -Encoding utf8
"observe-new-tabs = true" | Set-Content "$W\cfg\config" -Encoding ascii

function Hook([string]$Event, [hashtable]$More = @{}) {
    $j = @{ session_id = $SID; transcript_path = $TP; cwd = $Work }
    foreach ($k in $More.Keys) { $j[$k] = $More[$k] }
    Report $script:S "hook $Event" ($j | ConvertTo-Json -Compress -Depth 6)
}
function Start-Turn { Hook SessionStart @{ source = "startup"; model = "claude-haiku-5-5" }; Hook UserPromptSubmit; Start-Sleep 1 }
function Agents-Start {
    foreach ($a in "a1:Explore", "a2:general-purpose", "a4:Plan", "a5:Explore") {
        $id, $ty = $a -split ':'
        Hook PreToolUse @{ tool_name = "Agent"; tool_use_id = "t$id"; tool_input = @{ subagent_type = $ty } }
        Hook SubagentStart @{ agent_id = $id; agent_type = $ty }
        $st = if ($id -eq "a5") { "async_launched" } else { "completed" }
        Hook PostToolUse @{ tool_name = "Agent"; tool_use_id = "t$id"; tool_response = @{ status = $st; agentId = $id; resolvedModel = "claude-haiku-5-5" } }
    }
    Hook PreToolUse @{ agent_id = "a2"; agent_type = "general-purpose"; tool_name = "Agent"; tool_use_id = "ta3"; tool_input = @{ subagent_type = "Explore"; isolation = "worktree" } }
    Hook SubagentStart @{ agent_id = "a3"; agent_type = "Explore" }
    Hook PostToolUse @{ agent_id = "a2"; agent_type = "general-purpose"; tool_name = "Agent"; tool_use_id = "ta3"; tool_response = @{ status = "async_launched"; agentId = "a3"; resolvedModel = "claude-sonnet-5-5" } }
    Hook PreToolUse @{ agent_id = "a1"; agent_type = "Explore"; tool_name = "Read"; tool_input = @{ file_path = "$Work\src\very\long\folder\parser.rs" } }
    Hook PreToolUse @{ agent_id = "a3"; agent_type = "Explore"; tool_name = "Grep"; tool_input = @{ pattern = "fn parse" } }
    Hook PostToolUse @{ agent_id = "a4"; agent_type = "Plan"; tool_name = "Edit"; tool_input = @{ file_path = "$Work\src\lib.rs"; old_string = "a"; new_string = "b" } }
    Start-Sleep 1.5
}
function Cpu-Percent([int]$ProcId, [int]$Seconds) {
    $a = (Get-Process -Id $ProcId).TotalProcessorTime.TotalMilliseconds; Start-Sleep $Seconds
    $b = (Get-Process -Id $ProcId).TotalProcessorTime.TotalMilliseconds
    [Math]::Round(($b - $a) / 10 / $Seconds, 2)
}
function Wait-Start([int]$Before) { if (Wait-Until { @(Fake-Starts).Count -gt $Before } 15000) { Start-Sleep 1; Fake-LastPid } else { 0 } }
function Restored-Args([int]$FakePid) { @(Fake-Args $FakePid | Where-Object { $_ -ne "--settings" -and $_ -notmatch 'settings.*\.json$' }) -join "|" }
function Screen-Of([string]$Id) { (Run-Cli @("screen", $Id)).out }

try {
Open-Gui 130 30 "cmd.exe" @("/k") $Work
$script:S = Sess id
$cols0 = Sess cols; $rows0 = Sess rows
if ($cols0 -and [int]$cols0 -le 90) { Ok "a cmd tab with the sidebar docked: $cols0 terminal columns of 130" } else { Bad "docked" "cols=$cols0" }
$n0 = (Fake-Starts).Count
Keys "claude --model haiku{ENTER}" 300
$fp = Wait-Start $n0
$fa = @(Fake-Args $fp)
if ($fp -and ($fa -contains "--settings") -and ($fa -contains "--model") -and ($fa -contains "haiku")) { Ok "the proxy added --settings and kept --model haiku" } else { Bad "args" "pid ${fp}: $($fa -join ' ')" }
Start-Turn
if ((Sess claude_session) -eq $SID) { Ok "the cmd tab is a Claude Code tab at SessionStart" } else { Bad "claude tab" (Sess claude_session) }
if ((Grid) -eq "${cols0}x$rows0") { Ok "the grid is unchanged (${cols0}x$rows0)" } else { Bad "grid" (Grid) }
Agents-Start
$A = (Run-Cli @("agents", "--json")).out
try {
    $d = @(($A | ConvertFrom-Json).sessions[0].agents); $ids = @{}; foreach ($x in $d) { $ids[$x.id] = $x }
    $a3 = $ids["a3"]; $why = @()
    if ($d.Count -ne 5) { $why += "$($d.Count) agents" }
    if (-not ($a3.parent -eq "a2" -and $a3.depth -eq 2 -and $a3.worktree -and $a3.model -eq "claude-sonnet-5-5")) { $why += "a3 $($a3 | ConvertTo-Json -Compress)" }
    if ($ids["a5"].state -ne "background") { $why += "a5 $($ids['a5'].state)" }
    if (-not ($ids["a1"].tool -eq "Read" -and $ids["a1"].target -eq "parser.rs")) { $why += "a1 $($ids['a1'].tool) $($ids['a1'].target)" }
    if ($why.Count) { Bad "agents" ($why -join '; ') } else { Ok "haetty agents: 5 agents, a3 nested under a2 (worktree, sonnet), a5 in the background, a1 reads parser.rs (a Windows path)" }
} catch { Bad "agents" "no JSON: $A" }
$T = (Run-Cli @("agents")).out
if ($T -match [regex]::Escape("◌ Explore haiku")) { Ok "haetty agents (text): $(@($T -split "`n").Count) lines" } else { Bad "agents text" $T }
if ((Grid) -eq "${cols0}x$rows0") { Ok "agents starting changed no grid" } else { Bad "grid" (Grid) }
$cg = Cpu-Percent $script:Gui.Id 10
$dp = ((Run-Cli @("status", "--json")).out | ConvertFrom-Json).daemon_pid
$cd = if ($dp) { Cpu-Percent $dp 5 } else { "?" }
Write-Host "INFO idle CPU with 5 agents running: GUI $cg% (10 s), daemon $cd% (5 s)"
if ($cg -lt 3.0) { Ok "GUI idle CPU $cg% < 3% with agents running" } else { Bad "idle CPU" "$cg%" }
Hook PermissionRequest @{ agent_id = "a3"; agent_type = "Explore"; tool_name = "Bash" }; Start-Sleep 1.2
if ((Sess attention) -eq "Ask") { Ok "an agent's question: the tab asks (attention Ask)" } else { Bad "ask" (Sess attention) }
New-Item -ItemType File -Force "$W\fake\exit-on-enter" | Out-Null
Keys "q{ENTER}" 300
Hook SessionEnd @{ reason = "prompt_input_exit" }; Start-Sleep 1.2
if (-not (Sess claude_session)) { Ok "claude ended: a cmd tab again" } else { Bad "shell again" (Sess claude_session) }
if ((Grid) -eq "${cols0}x$rows0") { Ok "back to cmd: the grid unchanged" } else { Bad "grid" (Grid) }
Remove-Item "$W\fake\exit-on-enter"
$n0 = (Fake-Starts).Count
Keys "claude --model haiku --add-dir `"$Work\my dir 한글`" --permission-mode=acceptEdits --api-key=sk-ant-0000 --dangerously-skip-permissions `"fix the parser`"{ENTER}" 300
[void](Wait-Start $n0)
Start-Turn
Stop-Gui
$tsv = "$W\state\tabs\last.tsv"
$text = if (Test-Path $tsv) { [IO.File]::ReadAllText($tsv, [Text.Encoding]::UTF8) } else { "" }
$cols = @(($text -split "`n" | Where-Object { $_ -and -not $_.StartsWith("#") } | Select-Object -First 1) -split "`t")
$names = "name", "folder", "program", "args", "session", "active", "custom", "claude's arguments"
if ($cols.Count -ge 8 -and $cols[7] -match "my dir 한글") { Ok "the tab set keeps claude's arguments" } else { Bad "tab set" ($text -replace "`t", ' | ') }
$where = @(for ($i = 0; $i -lt $cols.Count; $i++) { if ($cols[$i] -match "sk-ant|fix the parser") { $names[[Math]::Min($i, 7)] } })
if ($where.Count) { Bad "kept" "a key or the prompt in the tab set's column(s): $($where -join ', ')" } else { Ok "no key-like value and no prompt in the tab set" }
if ($cols[0] -ceq "cmd") { Ok "the tab is saved under its program's name (cmd), not under the title cmd sets while claude runs" } else { Bad "saved name" "the name column is '$($cols[0])'; a cmd.exe tab without a name of its own is saved as cmd (no session name, no repo:branch for a shell tab)" }
$acl = @((Get-Acl -LiteralPath $tsv -ErrorAction SilentlyContinue).Access | ForEach-Object { "$($_.IdentityReference)$(if ($_.IsInherited) { ' (inherited)' })" })
Write-Host "INFO the tab set's ACL (no 0600 counterpart on Windows: it is the state folder's): $($acl -join ', ')"
$n0 = (Fake-Starts).Count
Open-Gui 130 30 "" @() $Work -Restore
$fp = Wait-Start $n0
$want = "--model|haiku|--add-dir|$Work\my dir 한글|--permission-mode=acceptEdits|--dangerously-skip-permissions|--resume|$SID"
$got = Restored-Args $fp
if ($got -eq $want) { Ok "restored: claude <its arguments> --resume $SID, in order, quoted for cmd" } else { Bad "restore" "got $got" }
if ((Fake-Args $fp) -contains "--settings") { Ok "the resumed claude went through the proxy too" } else { Bad "resume proxy" ((Fake-Args $fp) -join ' ') }
$script:S = Sess id; Start-Turn
Stop-Gui
"observe-new-tabs = true`nrestore-claude-args = none" | Set-Content "$W\cfg\config" -Encoding ascii
$n0 = (Fake-Starts).Count
Open-Gui 130 30 "" @() $Work -Restore
$fp = Wait-Start $n0
$got = Restored-Args $fp
if ($got -eq "--resume|$SID") { Ok "restore-claude-args = none: claude --resume $SID only" } else { Bad "none" "got $got" }
Stop-Gui
"observe-new-tabs = true" | Set-Content "$W\cfg\config" -Encoding ascii

Remove-Item "$W\state\tabs\last.tsv" -ErrorAction SilentlyContinue
Open-Gui 100 30 "cmd.exe" @("/k") $Work
$script:S = Sess id
$c0 = Sess cols; if ("$c0" -eq "100") { Ok "narrow: no sidebar, the terminal has all 100 columns" } else { Bad "narrow" "$c0" }
$n0 = (Fake-Starts).Count
Keys "claude{ENTER}" 300
[void](Wait-Start $n0)
Start-Turn; Agents-Start
Keys "^+s"
if ("$(Sess cols)" -eq "100") { Ok "the sidebar over the terminal: the grid stays 100 columns" } else { Bad "overlay grid" (Sess cols) }
Keys "{DOWN}"; Keys "{ENTER}" 1000
Keys "{ESC}"; Keys "^+s"
Stop-Gui
Write-Host "SKIP zsh with ~/.local/bin first: the shell integration is not done on Windows (README); claude typed in cmd went through the proxy above"

Remove-Item "$W\state\tabs\last.tsv" -ErrorAction SilentlyContinue
Open-Gui 130 30 "cmd.exe" @("/k") $Work
$S2 = Sess id
Keys "^+e"; Keys "zzqq" 300; Keys "{DOWN}"; Keys "{DOWN}"
if ((Screen-Of $S2) -match "zzqq") { Bad "sidebar focus" "typed text reached the program" } else { Ok "Ctrl+Shift+E: typed text did not reach the program" }
Keys "{ESC}"; Keys "yyww" 800
if ((Screen-Of $S2) -match "yyww") { Ok "Esc: the terminal has the keyboard again" } else { Bad "sidebar unfocus" (((Screen-Of $S2) -split "`n" | Where-Object { $_.Trim() } | Select-Object -Last 3) -join ' / ') }
Keys "{BS}{BS}{BS}{BS}"
Stop-Gui
} catch { Script-Error $_ } finally { Stop-All }
Total "sidebar (Windows)"
Complete-HaettyRun (Get-HaettyFailed)
exit (Get-HaettyFailed)
