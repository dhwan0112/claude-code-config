param([Parameter(Mandatory = $true)][string]$Exe)
$env:HAETTY_E2E_QUIET = "1"
. (Join-Path $PSScriptRoot "lib.ps1")
. (Join-Path $PSScriptRoot "kit.ps1")
$W = New-HaettyRun "diff-dock"
if (-not $W) { throw "diff-dock.ps1: no run folder (lib.ps1 failed)" }
[void](New-Fakes)
$env:HAETTY_DUMP_FRAME = "$W\f.ppm"
$SID = "5e2a1d66-7b54-4c6f-8a1f-4a2d3c8e9f01"
$R = "$W\work"; New-Item -ItemType Directory -Force "$R\src" | Out-Null
function Write-Lf([string]$Path, [string[]]$Lines) { [IO.File]::WriteAllText($Path, (($Lines -join "`n") + "`n")) }
RepoGit $R init -q -b main
Write-Lf "$R\src\main.rs" (1..40 | ForEach-Object { "fn f$_() -> u32 { $_ }" })
Write-Lf "$R\src\lib.rs" (1..30 | ForEach-Object { "pub const C${_}: u32 = $_;" })
RepoGit $R add .; RepoGit $R commit -qm base
$PK = Claude-ProjectDir $R; New-Item -ItemType Directory -Force $PK | Out-Null
$TP = "$PK\$SID.jsonl"; Set-Content $TP '{"type":"user","message":{"content":"hi"}}' -Encoding ascii
"restore-tabs = false`ndiff-dock = auto" | Set-Content "$W\cfg\config" -Encoding ascii

function Hook([string]$Event, [hashtable]$More = @{}) {
    $j = @{ session_id = $SID; transcript_path = $TP; cwd = $R }
    foreach ($k in $More.Keys) { $j[$k] = $More[$k] }
    Report $script:S "hook $Event" ($j | ConvertTo-Json -Compress -Depth 6)
}
function Edit-File([string]$File, [string]$Old, [string]$New, [string]$Id) {
    $in = @{ file_path = "$R\$File"; old_string = $Old; new_string = $New }
    Hook PreToolUse @{ tool_name = "Edit"; tool_use_id = "e$Id"; tool_input = $in }
    $p = "$R\$File"; [IO.File]::WriteAllText($p, ([IO.File]::ReadAllText($p)).Replace($Old, $New))
    Hook PostToolUse @{ tool_name = "Edit"; tool_use_id = "e$Id"; tool_input = $in; tool_response = @{} }
}
function Claude-Turn {
    $script:S = Sess id
    Hook SessionStart @{ source = "startup"; model = "claude-sonnet-5-5" }
    Hook UserPromptSubmit
    Edit-File "src\lib.rs" "C3: u32 = 3;" "C3: u32 = 33;" 1
    Edit-File "src\main.rs" "f5() -> u32 { 5 }" "f5() -> u32 { 50 }" 2
    Hook Stop @{ last_assistant_message = "done" }
    Start-Sleep 2
}
function Differs([string]$A, [string]$B) { -not (Same-Left $A $B) }
function Info([string]$Text) { Write-Host "INFO $Text" }
function Resizes { @(Select-String -Path "$W\gui.log" -Pattern "resize session" -SimpleMatch -ErrorAction SilentlyContinue).Count }
function Cpu-Percent([int]$Seconds) {
    $p = Get-Process -Id $script:Gui.Id
    $a = $p.TotalProcessorTime.TotalMilliseconds
    Start-Sleep $Seconds
    $p.Refresh()
    [math]::Round(($p.TotalProcessorTime.TotalMilliseconds - $a) / ($Seconds * 10), 2)
}

try {
Open-Gui 240 30 "$W\bin\claude.exe" @() $R
Claude-Turn
$g0 = Grid; $tc = [int]($g0 -split 'x')[0]; $script:TermPx = $WW; $r0 = Resizes
if ((Sess claude_session) -eq $SID) { Ok "a Claude Code tab beside the docked sidebar (grid $g0)" } else { Bad "claude tab" (Sess claude_session) }
Snap idle
$n = Grey-Count idle; if ($n -eq 0) { Ok "the idle tab has 0 non-grey pixels" } else { Bad "idle grey" "$n" }
$c0 = Cpu-Percent 10
Keys "^+d"; Snap docked 1000
$g1 = Grid
if ([int]($g1 -split 'x')[0] -eq ($tc - 100)) { Ok "docked: the program's grid narrows by the panel's 100 columns ($g0 -> $g1)" } else { Bad "dock grid" "$g0 -> $g1" }
if ((Resizes) - $r0 -eq 1) { Ok "docked: exactly one resize on opening" } else { Bad "open resize" "$((Resizes) - $r0)" }
$n = Grey-Count docked; if ($n -gt 0) { Ok "docked: the panel shows the diff ($n px)" } else { Bad "dock shows" "$n" }
$c1 = Cpu-Percent 10
Info "window CPU over 10 s: no panel $c0 %, docked panel $c1 %"
if ($c1 -lt 3.0) { Ok "docked: window CPU $c1 % < 3 %" } else { Bad "idle CPU" "$c1 %" }
Keys "^+g"; Snap f0; Keys "n"; Snap f1
if (Differs f0 f1) { Ok "focus_diff: n shows the next file in the docked panel" } else { Bad "focus_diff" "n did not change the panel" }
Keys "{ESC}"
if ((Grid) -eq $g1) { Ok "Esc gives the keyboard back and keeps the panel docked" } else { Bad "esc" (Grid) }
Keys "^+d"; Keys "^+d"; Keys "^+g"; Keys "m"; Keys "m"; Keys "m"; Keys "{ESC}"; Snap live0 1500
Add-Content -Path "$R\src\lib.rs" -Value "pub const EXTRA: u32 = 1;" -Encoding ascii
Snap live1 4500
if (Differs live0 live1) { Ok "the docked working tree shows a file changed outside the hooks within one poll" } else { Bad "live" "the change did not reach the panel" }
$c2 = Cpu-Percent 10
Info "window CPU over 10 s while the docked working tree is polled every 3 s: $c2 %"
if ($c2 -lt 3.0) { Ok "the poll keeps the window under 3 % CPU ($c2 %)" } else { Bad "poll CPU" "$c2 %" }
$r1 = Resizes
Keys "^+d"; Snap closed 1000
if ((Grid) -eq $g0) { Ok "closed: the grid is back ($g0)" } else { Bad "close grid" (Grid) }
if ((Resizes) - $r1 -eq 1) { Ok "closed: exactly one resize on closing" } else { Bad "close resize" "$((Resizes) - $r1)" }
$n = Grey-Count closed; if ($n -eq 0) { Ok "closed: 0 non-grey pixels again" } else { Bad "grey again" "$n" }
$leak = Log-Has @("C3: u32", "f5() -> u32", "EXTRA")
if ($leak) { Bad "log" "file contents in a log: $leak" } else { Ok "no file contents in the logs" }
Stop-Gui

RepoGit $R checkout -q -- .
Remove-Item "$W\state\tabs\last.tsv" -ErrorAction SilentlyContinue
Open-Gui 200 30 "$W\bin\claude.exe" @() $R
Claude-Turn
$g2 = Grid; $r2 = Resizes
Keys "^+d"; Snap narrow 1000
$n = Grey-Count narrow; if ($n -gt 0) { Ok "200 columns: too narrow to dock, the overlay opens ($n px)" } else { Bad "narrow overlay" "$n" }
if (((Grid) -eq $g2) -and ((Resizes) -eq $r2)) { Ok "200 columns: the grid unchanged, no resize" } else { Bad "narrow grid" (Grid) }
Keys "{ESC}"
Stop-Gui
} catch { Script-Error $_ } finally { Stop-All }
Total "diff-dock (Windows)"
Complete-HaettyRun (Get-HaettyFailed)
exit (Get-HaettyFailed)
