# Windows: the diff overlay end to end (the Linux diff.sh; stage PM, P3b; DESIGN.md 13.4). A Claude Code tab (the fake
# claude of kit.ps1; the hooks of seven edits of three files in a git repository sent by this script, each file changed
# between PreToolUse and PostToolUse as Claude Code's Edit does) in a wide window with the sidebar docked: a click on a
# file of the sidebar's Files opens the overlay over the terminal; v (top and bottom, back), ] (nothing to scroll), n,
# p, j/k move and switch; Esc closes and the terminal's part of the frame is the one before; Ctrl+Shift+D, m (vs HEAD,
# working tree), ] [ g; diff-after-edit opens it on an edit by itself after "reload config"; the grid never changes; no
# file contents in the log. A narrow window: the sidebar over the terminal (Ctrl+Shift+S), Enter on a file, Esc.
# Not ported: the themes' frame dumps (PNG files only). Writes only in its run directory.
#   $env:HAETTY_TEST_TMP = "$env:PUBLIC\haetty-test"; pwsh -File diff.ps1 -Exe C:\...\haetty.exe
# The haetty window must stay in the foreground while it runs (keys and clicks are sent to it). Exit code: the number
# of failed checks; 77 the desktop was in use (SKIP); 2 stopped (input from somebody, or the window lost the front).
param([Parameter(Mandatory = $true)][string]$Exe)
. (Join-Path $PSScriptRoot "lib.ps1")
. (Join-Path $PSScriptRoot "kit.ps1")
$W = New-HaettyRun "diff"
if (-not $W) { throw "diff.ps1: no run folder (lib.ps1 failed)" }
[void](New-Fakes)
$env:HAETTY_DUMP_FRAME = "$W\f.ppm"
$SID = "4d1f0c55-6a43-4b5e-9a0e-3f1c2b7d8e90"
$R = "$W\work"; New-Item -ItemType Directory -Force "$R\src" | Out-Null
function Write-Lf([string]$Path, [string[]]$Lines) { [IO.File]::WriteAllText($Path, (($Lines -join "`n") + "`n")) }
RepoGit $R init -q -b main
Write-Lf "$R\src\main.rs" (1..40 | ForEach-Object { "fn f$_() -> u32 { $_ }" })
Write-Lf "$R\src\lib.rs" (1..30 | ForEach-Object { "pub const C${_}: u32 = $_;" })
Write-Lf "$R\src\util.rs" (1..60 | ForEach-Object { "pub fn u$_() {}" })
RepoGit $R add .; RepoGit $R commit -qm base
$PK = Claude-ProjectDir $R; New-Item -ItemType Directory -Force $PK | Out-Null
$TP = "$PK\$SID.jsonl"; Set-Content $TP '{"type":"user","message":{"content":"hi"}}' -Encoding ascii
"restore-tabs = false" | Set-Content "$W\cfg\config" -Encoding ascii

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
    Edit-File "src\util.rs" "u4() {}" "u4() { u3() }" 6
    Edit-File "src\util.rs" "u30() {}" "u30() { u29() }" 7
    Edit-File "src\util.rs" "u55() {}" "u55() { u54() }" 8
    Edit-File "src\lib.rs" "C3: u32 = 3;" "C3: u32 = 33;" 1
    Edit-File "src\lib.rs" "C20: u32 = 20;" "C20: u64 = 20;" 2
    Edit-File "src\main.rs" "f5() -> u32 { 5 }" "f5() -> u32 { 50 }" 3
    Edit-File "src\main.rs" "f30() -> u32 { 30 }" "f30() -> u64 { 30 }" 4
    Hook Stop @{ last_assistant_message = "done" }
    Start-Sleep 2
}
function Differs([string]$A, [string]$B) { -not (Same-Left $A $B) }

try {
Open-Gui 170 34 "$W\bin\claude.exe" @() $R
Claude-Turn
$g0 = Grid; $script:TermPx = $OX + [int]($g0 -split 'x')[0] * $CW
if ((Sess claude_session) -eq $SID) { Ok "a Claude Code tab with edits of three files (grid $g0)" } else { Bad "claude tab" (Sess claude_session) }
Snap before
$n = Grey-Count before; if ($n -eq 0) { Ok "2.3: the idle tab with the sidebar has 0 non-grey pixels" } else { Bad "idle grey" "$n" }
Click-Cell 140 4; Snap split
$n = Grey-Count split; if ($n -gt 0) { Ok "a click on src\lib.rs in the sidebar's Files opens the overlay (diff colours: $n px)" } else { Bad "click open" "$n" }
if ((Grid) -eq $g0) { Ok "the overlay open: the grid unchanged ($g0)" } else { Bad "grid open" (Grid) }
Keys "v"; Snap stacked
if (Differs split stacked) { Ok "v: top and bottom" } else { Bad "v" "the frame did not change" }
Keys "v"; Snap split2
if (Same-Left split split2) { Ok "v again: side by side, the same frame" } else { Bad "v back" "frames differ" }
Keys "{]}"; Snap fits
if (Same-Left split2 fits) { Ok "]: one file's two hunks fit on the screen, nothing to scroll" } else { Bad "] fits" "the view moved" }
Keys "n"; Snap next
if (Differs split2 next) { Ok "n: the next file" } else { Bad "n" "the file did not change" }
Keys "p"; Snap prev
if (Same-Left split2 prev) { Ok "p: back to the first file" } else { Bad "p" "frames differ" }
Keys "j"; Keys "k"; Snap jk
if (Same-Left split2 jk) { Ok "j then k: the same place" } else { Bad "j/k" "frames differ" }
Keys "{ESC}"; Snap after
if (Same-Left before after) { Ok "Esc: the terminal's part of the frame is exactly the one before the overlay" } else { Bad "close" "frames differ" }
if ((Grid) -eq $g0) { Ok "closed: the grid unchanged" } else { Bad "grid closed" (Grid) }
$n = Grey-Count after; if ($n -eq 0) { Ok "closed: 0 non-grey pixels again" } else { Bad "grey again" "$n" }
Keys "^+d"; Snap last
$n = Grey-Count last; if ($n -gt 0) { Ok "Ctrl+Shift+D: the last edit" } else { Bad "ctrl+shift+d" "$n" }
Keys "m"; Snap head
if (Differs last head) { Ok "m: the next view (vs HEAD)" } else { Bad "m" "the view did not change" }
Keys "m"; Snap tree
if (Differs head tree) { Ok "m again: the working tree (three files, taller than the screen)" } else { Bad "m" "the view did not change" }
Keys "{]}"; Snap hunk2
if (Differs tree hunk2) { Ok "]: the next hunk" } else { Bad "]" "no move to the next hunk" }
Keys "{[}"; Snap hunk1
if (Differs hunk2 hunk1) { Ok "[: back to the previous hunk" } else { Bad "[" "no move back" }
Keys "g"; Snap top
if (Same-Left tree top) { Ok "g: the top again, the same frame" } else { Bad "g" "frames differ" }
Keys "{ESC}"
"diff-after-edit = true`nrestore-tabs = false" | Set-Content "$W\cfg\config" -Encoding ascii
Palette "reload config"; Start-Sleep -Milliseconds 500
Hook UserPromptSubmit
Edit-File "src\lib.rs" "C10: u32 = 10;" "C10: u32 = 100;" 5
Hook Stop @{ last_assistant_message = "done" }
Snap afteredit 2000
$n = Grey-Count afteredit; if ($n -gt 0) { Ok "diff-after-edit: the edit opened the overlay by itself ($n px)" } else { Bad "after edit" "$n" }
if ((Grid) -eq $g0) { Ok "after-edit: the grid unchanged" } else { Bad "grid after-edit" (Grid) }
Keys "{ESC}"
$leak = Log-Has @("C10: u32", "C3: u32", "f5() -> u32", "u4() { u3() }")
if ($leak) { Bad "log" "file contents in a log: $leak" } else { Ok "no file contents in the logs" }
Stop-Gui

RepoGit $R checkout -q -- .
Remove-Item "$W\state\tabs\last.tsv" -ErrorAction SilentlyContinue
"restore-tabs = false" | Set-Content "$W\cfg\config" -Encoding ascii
Open-Gui 90 30 "$W\bin\claude.exe" @() $R
Claude-Turn
$g1 = Grid; $script:TermPx = $WW
if (($g1 -split 'x')[0] -eq "90") { Ok "narrow: the terminal has all 90 columns ($g1)" } else { Bad "narrow grid" $g1 }
Snap nbefore
Keys "^+s"; Keys "{DOWN}"; Keys "{ENTER}"; Snap narrow
$n = Grey-Count narrow; if ($n -gt 0) { Ok "narrow: the sidebar over the terminal, Enter on a file opens the overlay ($n px)" } else { Bad "narrow open" "$n" }
if ((Grid) -eq $g1) { Ok "narrow: the grid unchanged" } else { Bad "narrow grid open" (Grid) }
Keys "{ESC}"; Snap nafter
if (Same-Left nbefore nafter) { Ok "narrow: Esc leaves the frame as before" } else { Bad "narrow close" "frames differ" }
Stop-Gui
} catch { Script-Error $_ } finally { Stop-All }
Total "diff (Windows)"
Complete-HaettyRun (Get-HaettyFailed)
exit (Get-HaettyFailed)
