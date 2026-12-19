param([Parameter(Mandatory = $true)][string]$Exe)
. (Join-Path $PSScriptRoot "lib.ps1")
. (Join-Path $PSScriptRoot "kit.ps1")
$W = New-HaettyRun "select"
if (-not $W) { throw "select.ps1: no run folder (lib.ps1 failed)" }
[void](New-Fakes)
$env:HAETTY_DUMP_FRAME = "$W\f.ppm"
$clip0 = Clip-Seq
$clipText = Get-Clipboard -Raw -ErrorAction SilentlyContinue
"restore-tabs = false" | Set-Content "$W\cfg\config" -Encoding ascii
$R = "$W\work"; New-Item -ItemType Directory -Force "$R\src" | Out-Null
$LONG = "long-" + ("x" * 140) + "-end"
[IO.File]::WriteAllText("$R\lines.txt", "alpha beta-gamma (delta) end`n한글 텍스트 abc`n$LONG`nrect11 rect12 rect13`nrect21 rect22 rect23`n")
$SID = "7c3e1a90-2b4d-4f6a-8e1c-5d9b0a2f3e41"
RepoGit $R init -q -b main
[IO.File]::WriteAllText("$R\src\main.rs", ((1..20 | ForEach-Object { "fn f$_() -> u32 { $_ }" }) -join "`n") + "`n")
RepoGit $R add src; RepoGit $R commit -qm base
$PK = Claude-ProjectDir $R; New-Item -ItemType Directory -Force $PK | Out-Null
$TP = "$PK\$SID.jsonl"; Set-Content $TP '{"type":"user","message":{"content":"hi"}}' -Encoding ascii
function Copied([scriptblock]$Action) {
    $n0 = Log-Count "copied \d+ bytes"
    & $Action
    Start-Sleep -Milliseconds 300
    $l = @(Select-String -Path "$W\gui.log" -Pattern 'copied (\d+) bytes to (\w+)' -ErrorAction SilentlyContinue)
    if ($l.Count -le $n0) { return "none" }
    "$($l[-1].Matches[0].Groups[1].Value) $($l[-1].Matches[0].Groups[2].Value)"
}
function Hook([string]$Event, [hashtable]$More = @{}) {
    $j = @{ session_id = $SID; transcript_path = $TP; cwd = $R }
    foreach ($k in $More.Keys) { $j[$k] = $More[$k] }
    Report $script:S "hook $Event" ($j | ConvertTo-Json -Compress -Depth 6)
}
function Screen-Text { (Run-Cli @("screen", $script:S)).out }
function Size-Of([string]$File) { if (Test-Path $File) { (Get-Item $File).Length } else { 0 } }

try {
Open-Gui 100 24 "cmd.exe" @("/k") $R
$script:S = Sess id
Keys "chcp 65001>nul{ENTER}" 800
Keys "cls & type lines.txt{ENTER}" 1200
$g0 = Grid; $r0 = Log-Count "resize session"; $script:TermPx = $WW
Write-Host "SKIP Ctrl+Shift+C into the clipboard: not sent (it writes the person's clipboard; Windows has no test clipboard)"
$c = Copied { Drag-Cells 0 0 4 0 }
if ($c -eq "5 Clipboard") { Ok "a drag over alpha: a 5-byte selection, to copy-on-select's target (the clipboard on Windows)" } else { Bad "drag" $c }
$c = Copied { Drag-Cells 0 1 3 1 }
if ($c -eq "6 Clipboard") { Ok "a drag over two Hangul characters gives both (6 bytes of UTF-8)" } else { Bad "hangul" $c }
$c = Copied { Drag-Cells 1 1 2 1 }
if ($c -eq "6 Clipboard") { Ok "from the second cell of 한 to the first of 글: both whole (6 bytes)" } else { Bad "wide cells" $c }
$c = Copied { Clicks-Cell 12 0 2 }
if ($c -eq "10 Clipboard") { Ok "double click: the word beta-gamma (10 bytes; - is a word character)" } else { Bad "double" $c }
$c = Copied { Clicks-Cell 30 3 3 }
if ($c -eq "$($LONG.Length) Clipboard") { Ok "triple click on a wrapped line's second row: the whole line, no newline ($($LONG.Length) bytes)" } else { Bad "triple" $c }
Drag-Cells 0 0 4 0
$c = Copied { Click-Cell 9 0 "shift" }
if ($c -eq "10 Clipboard") { Ok "Shift+click extends the selection to alpha beta (10 bytes)" } else { Bad "shift+click" $c }
$c = Copied { Drag-Cells 0 4 5 5 "alt" }
if ($c -eq "13 Clipboard") { Ok "Alt+drag: a rectangle, rect11 and rect21, one line per row (13 bytes)" } else { Bad "rect" $c }
Write-Host "SKIP output pushing the selected row into the scrollback, then a copy: observed through Ctrl+Shift+C only"
Keys "{ESC}" 300; Snap plain
Drag-Cells 0 0 4 0; Snap selected
if (-not (Same-Left plain selected)) { Ok "a selection is drawn" } else { Bad "drawn" "the frame did not change" }
Keys "{ESC}"; Snap esc
if (Same-Left plain esc) { Ok "Esc clears the selection (the frame as before)" } else { Bad "esc" "frames differ" }
Drag-Cells 0 0 4 0; Keys "q" 300; Keys "{BS}"; Snap typed
if (Same-Left plain typed) { Ok "typing clears the selection (the frame as before)" } else { Bad "typing" "frames differ" }
Write-Host "SKIP Ctrl+Shift+C without a selection: not sent (it may write the person's clipboard)"
Drag-Cells 0 0 4 0
$t0 = Screen-Text
Clicks-Cell 10 10 1 "" 800 "middle"
$t1 = Screen-Text
if ($t0 -eq $t1) { Ok "a middle click pastes nothing (Windows has no primary selection)" } else { Bad "middle" "the screen changed" }
Keys "{ESC}"
Write-Host "SKIP OSC 52 from a program: it would write the person's clipboard"
if ((Grid) -eq $g0 -and (Log-Count "resize session") -eq $r0) { Ok "while selecting: the grid unchanged ($g0), 0 resize lines" } else { Bad "resize" "$(Grid) $(Log-Count 'resize session') vs $r0" }
$leak = Log-Has @("alpha", "beta-gamma", "rect11", $LONG)
if ($leak) { Bad "log" "selected text in a log: $leak" } else { Ok "no selected text in the logs" }
Keys "cls{ENTER}" 500
Keys "$W\bin\mouseprog.exe{ENTER}" 1500
$c = Copied { Drag-Cells 0 0 2 0 }
$mb = if (Test-Path "$W\fake\mouse.bin") { [IO.File]::ReadAllText("$W\fake\mouse.bin") } else { "" }
if ($mb.Contains("$([char]27)[<")) { Ok "mouse reporting on (through ConPTY): a plain drag goes to the program" } else { Bad "to the program" "$($mb.Length) bytes: $(($mb -replace [char]27, '\e').Substring(0, [Math]::Min(60, $mb.Length)))" }
if ($c -eq "none") { Ok "...and selects nothing" } else { Bad "plain drag selected" $c }
$s0 = Size-Of "$W\fake\mouse.bin"
$c = Copied { Drag-Cells 0 0 6 0 "shift" }
if ((Size-Of "$W\fake\mouse.bin") -eq $s0) { Ok "Shift+drag: no byte reaches the program" } else { Bad "shift to program" "$(Size-Of "$W\fake\mouse.bin") vs $s0" }
if ($c -eq "7 Clipboard") { Ok "Shift+drag on the alternate screen selects ALT one (7 bytes)" } else { Bad "alt select" $c }
Write-Host "SKIP the selection gone when the program rewrites its row: observed through Ctrl+Shift+C only"
New-Item -ItemType File -Force "$W\fake\quit" | Out-Null; Start-Sleep 1
Keys "cls{ENTER}" 500
$n0 = (Fake-Starts).Count
Keys "claude{ENTER}" 300
[void](Wait-Until { (Fake-Starts).Count -gt $n0 } 15000); Start-Sleep 1
$in = @{ file_path = "$R\src\main.rs"; old_string = "f5() -> u32 { 5 }"; new_string = "f5() -> u32 { 50 }" }
Hook SessionStart @{ source = "startup"; model = "claude-sonnet-5-5" }; Hook UserPromptSubmit
Hook PreToolUse @{ tool_name = "Edit"; tool_use_id = "e1"; tool_input = $in }
[IO.File]::WriteAllText("$R\src\main.rs", ([IO.File]::ReadAllText("$R\src\main.rs")).Replace($in.old_string, $in.new_string))
Hook PostToolUse @{ tool_name = "Edit"; tool_use_id = "e1"; tool_input = $in; tool_response = @{} }
Hook Stop @{ last_assistant_message = "done" }; Start-Sleep 1
Keys "^+d" 1000
$c = Copied { Drag-Cells 0 2 99 8 }
if ($c -match '^(\d+) Clipboard$' -and [int]$Matches[1] -gt 20) { Ok "a selection inside the diff overlay ($c bytes)" } else { Bad "diff" $c }
Keys "{ESC}"; Keys "{ESC}"
if ((Grid) -eq $g0) { Ok "the grid is still $g0" } else { Bad "grid end" (Grid) }
New-Item -ItemType File -Force "$W\fake\exit-on-enter" | Out-Null
Keys "{ENTER}" 1000
Keys "^+t" 1500
Keys "%1"
Keys "cls & for /L {%}i in {(}1,1,400{)} do @echo {%}i{ENTER}" 2500
$c = Copied { Drag-Cells 0 3 2 0 "" 2000 }
if ($c -match '^(\d+) Clipboard$' -and [int]$Matches[1] -gt 130) { Ok "a drag onto the tab bar scrolls into the scrollback: $c bytes, more than the screen holds" } else { Bad "autoscroll" $c }
} catch { Script-Error $_ } finally { Stop-All }
if ((Clip-Seq) -ne $clip0) { Ok "the clipboard's sequence number changed: copy-on-select wrote it (the clipboard's text is put back below)" } else { Bad "clipboard" "sequence $clip0 unchanged: copy-on-select wrote nothing to the clipboard" }
if ($null -ne $clipText) { Set-Clipboard -Value $clipText }
Total "select (Windows)"
Complete-HaettyRun (Get-HaettyFailed)
exit (Get-HaettyFailed)
