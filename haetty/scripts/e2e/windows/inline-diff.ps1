# Windows: Claude Code's edit blocks redrawn side by side (the Linux inline-diff.sh; stage PD; DESIGN.md 2.5), through
# ConPTY. The fake claude of kit.ps1 prints blocks in Claude Code 2.1.330's shape (inline-claude.py's: a number column
# from column 6, the mark, 24-bit line backgrounds over 108 columns) and this script sends the edits' hooks. With a
# docked sidebar the block is redrawn while the program area is at least inline-diff-min-cols; `haetty screen` still
# reads Claude Code's own rows; a block whose hook comes later is redrawn when it comes; a drag over the left side
# selects the line before, whole (the byte count haetty logs: the clipboard is not used); the mark turns a block back;
# unified (the palette, saved) redraws nothing; window widths 150 (docked sidebar, narrow area), 120 (no sidebar) and
# 100 (narrow). The program gets 0 bytes and the redraw resizes nothing; no file text in the log. Left out:
# Ctrl+Shift+C into the clipboard (the person's clipboard), the frame dumps. Writes only in its run directory.
#   $env:HAETTY_TEST_TMP = "$env:PUBLIC\haetty-test"; pwsh -File inline-diff.ps1 -Exe C:\...\haetty.exe
# The haetty window must stay in the foreground. Exit code: the number of failed checks; 77 the desktop was in use
# (SKIP); 2 stopped.
param([Parameter(Mandatory = $true)][string]$Exe)
. (Join-Path $PSScriptRoot "lib.ps1")
. (Join-Path $PSScriptRoot "kit.ps1")
$W = New-HaettyRun "inline"
if (-not $W) { throw "inline-diff.ps1: no run folder (lib.ps1 failed)" }
[void](New-Fakes)
if (-not ('HaettyWinPos' -as [type])) {
    Add-Type @'
using System; using System.Runtime.InteropServices;
public static class HaettyWinPos {
  [StructLayout(LayoutKind.Sequential)] public struct RC { public int l; public int t; public int r; public int b; }
  [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out RC r);
  [DllImport("user32.dll")] public static extern bool GetClientRect(IntPtr h, out RC r);
  [DllImport("user32.dll")] public static extern bool SetWindowPos(IntPtr h, IntPtr after, int x, int y, int cx, int cy, uint flags);
}
'@
}
"restore-tabs = false`nobserve-new-tabs = true" | Set-Content "$W\cfg\config" -Encoding ascii
$Work = "$W\work"; New-Item -ItemType Directory -Force $Work | Out-Null
$File = "$Work\a.py"
[IO.File]::WriteAllText($File, "`"`"`"calc`"`"`"`n`nimport math`n`nSCALE = 10`n`n`ndef add(a, b):`n    # add two numbers`n    return a + b`n")
$SID = "5b2c9e0d-1a3f-4c6b-9d8e-7f6a5b4c3d2e"
$E = [char]27; $DEL = "$E[48;2;61;1;0m"; $INS = "$E[48;2;2;40;0m"
function Hook([string]$Event, [hashtable]$More = @{}) {
    $j = @{ session_id = $SID; cwd = $Work }
    foreach ($k in $More.Keys) { $j[$k] = $More[$k] }
    Report $script:S "hook $Event" ($j | ConvertTo-Json -Compress -Depth 8)
}
function Block([string]$Path, [int]$Start, [string[]]$Lines) {
    $nw = "$($Start + $Lines.Count)".Length; $o = $Start; $n = $Start
    $s = "`n$E[32m●$E[0m $E[1mUpdate$E[0m($Path)`n  ⎿  Added 1 line, removed 1 line`n"
    foreach ($l in $Lines) {
        $m = [string]$l[0]; $t = $l.Substring(1)
        $num = if ($m -eq " " -or $m -eq "+") { $n } else { $o }
        if ($m -eq " ") { $o++; $n++ } elseif ($m -eq "-") { $o++ } else { $n++ }
        $text = "$("$num".PadLeft($nw)) $m$t"
        $bg = if ($m -eq "-") { $DEL } elseif ($m -eq "+") { $INS } else { "" }
        $s += "      $bg$($text.PadRight(108))$E[0m`n"
    }
    $s
}
function Edit-Py([string]$Id, [string]$Old, [string]$New, [string[]]$Lines, [int]$Start) {
    $in = @{ file_path = $File; old_string = $Old; new_string = $New }
    Hook PreToolUse @{ tool_name = "Edit"; tool_use_id = $Id; tool_input = $in }
    $t = [IO.File]::ReadAllText($File); $i = $t.IndexOf($Old)
    if ($i -ge 0) { [IO.File]::WriteAllText($File, $t.Substring(0, $i) + $New + $t.Substring($i + $Old.Length)) }
    $patch = @(@{ oldStart = $Start; oldLines = 0; newStart = $Start; newLines = 0; lines = $Lines })
    Hook PostToolUse @{ tool_name = "Edit"; tool_use_id = $Id; tool_input = $in; tool_response = @{ structuredPatch = $patch } }
}
function Redrawn { $l = Select-String -Path "$W\gui.log" -Pattern 'inline diff: (\d+) block\(s\) redrawn' -ErrorAction SilentlyContinue | Select-Object -Last 1; if ($l) { $l.Matches[0].Groups[1].Value } else { "" } }
function Until-Redrawn([string]$N) { Wait-Until { (Redrawn) -eq $N } 4000 }
function Cols { "$(Sess cols)" }
function Screen-Lines { @(((Run-Cli @("screen", "--json", $script:S)).out | ConvertFrom-Json).lines) }
function Row-Of([string]$Text) { $l = Screen-Lines; for ($i = 0; $i -lt $l.Count; $i++) { if ($l[$i].Contains($Text)) { return $i } }; -1 }
function Grid-To([int]$Cols) {
    $h = $script:Gui.MainWindowHandle
    $wr = New-Object HaettyWinPos+RC; $cr = New-Object HaettyWinPos+RC
    [void][HaettyWinPos]::GetWindowRect($h, [ref]$wr); [void][HaettyWinPos]::GetClientRect($h, [ref]$cr)
    $extra = ($wr.r - $wr.l) - ($cr.r - $cr.l)
    [void][HaettyWinPos]::SetWindowPos($h, [IntPtr]::Zero, 0, 0, $Cols * $script:CW + 20 + $extra, $wr.b - $wr.t, 0x0002 -bor 0x0004 -bor 0x0010)
    Start-Sleep 1.5
    Set-Cells $Cols 40
}
$L1 = @(" SCALE = 10", " ", " ", "-def add(a, b):", "+def add_numbers(a, b):", "     # add two numbers", "     return a + b")
$L2 = @(" def add_numbers(a, b):", "-    # add two numbers", "+    # add two numbers, then return them", "     return a + b")

try {
Open-Gui 160 40 "$W\bin\claude.exe" @() $Work
$script:S = Sess id
$fp = Fake-LastPid
Hook SessionStart @{ source = "startup"; model = "claude-haiku-5-5" }; Hook UserPromptSubmit
if ((Run-Cli @("screen", $script:S)).out -match "fake claude ready") { Ok "the fake claude runs in a Claude Code tab" } else { Bad "start" "no ready line" }
$c0 = Cols; $r0 = Log-Count "resize session"
if ([int]$c0 -ge 110) { Ok "a docked sidebar leaves $c0 columns of program area" } else { Bad "area" $c0 }
Edit-Py "t1" "def add(a, b):" "def add_numbers(a, b):" $L1 5
Fake-Print "01" ((Block "a.py" 5 $L1) + "`n$E[37m●$E[0m Done with the first edit.`n")
Start-Sleep 1.5
if (Until-Redrawn "1") { Ok "the block matching the edit is redrawn side by side (docked sidebar)" } else { Bad "redraw" (Redrawn) }
if ((Run-Cli @("screen", $script:S)).out -match [regex]::Escape("8 -def add(a, b):")) { Ok "haetty screen reads Claude Code's own rows" } else { Bad "screen" "the original rows are not in haetty screen" }
Fake-Print "02" ((Block "a.py" 8 $L2) + "`n")
Start-Sleep 1.5
if ((Redrawn) -eq "1") { Ok "a block whose edit is not reported yet is left as drawn" } else { Bad "late hook first" (Redrawn) }
Edit-Py "t2" "    # add two numbers`n" "    # add two numbers, then return them`n" $L2 8
if (Until-Redrawn "2") { Ok "it is redrawn once its hook comes" } else { Bad "late hook" (Redrawn) }
if ((Cols) -eq $c0 -and (Log-Count "resize session") -eq $r0) { Ok "the redraw resized nothing ($c0 columns, 0 resize lines)" } else { Bad "resize" "$(Cols) $(Log-Count 'resize session') vs $r0" }
$y = Row-Of "-    # add two numbers"
$n0 = Log-Count "copied \d+ bytes"
Drag-Cells 12 $y 30 $y
$cl = @(Select-String -Path "$W\gui.log" -Pattern 'copied (\d+) bytes' -ErrorAction SilentlyContinue)
$got = if ($cl.Count -gt $n0) { $cl[-1].Matches[0].Groups[1].Value } else { "none" }
if ($got -eq "21") { Ok "a drag over the left side selects the line before, whole (21 bytes: '    # add two numbers')" } else { Bad "copy" "row $y, $got bytes" }
Keys "{ESC}" 300
$h = Row-Of "Added 1 line"
Click-Cell 113 $h "" 800
if (Until-Redrawn "1") { Ok "a click on the mark turns that block back" } else { Bad "mark" "row $h, $(Redrawn)" }
Palette "inline diff"; Start-Sleep 0.8
if (Until-Redrawn "0") { Ok "unified (palette): nothing redrawn" } else { Bad "unified" (Redrawn) }
if ((Get-Content "$W\cfg\config" -Raw) -match '(?m)^inline-diff = unified') { Ok "the palette's choice is saved" } else { Bad "saved" (Get-Content "$W\cfg\config" -Raw) }
Palette "inline diff"; Start-Sleep 0.8
if (Until-Redrawn "1") { Ok "split again" } else { Bad "split again" (Redrawn) }
Grid-To 150
if ([int](Cols) -lt 110 -and (Until-Redrawn "0")) { Ok "the docked sidebar leaves $(Cols) columns: as drawn" } else { Bad "sidebar narrow" "$(Cols) $(Redrawn)" }
Grid-To 120
if ([int](Cols) -ge 110 -and (Until-Redrawn "1")) { Ok "no docked sidebar at 120: $(Cols) columns, redrawn" } else { Bad "undocked" "$(Cols) $(Redrawn)" }
Grid-To 100
if (Until-Redrawn "0") { Ok "a narrow window ($(Cols) columns): as drawn" } else { Bad "narrow" "$(Cols) $(Redrawn)" }
if (-not $script:Gui.HasExited) { Ok "the window outlived every resize" } else { Bad "window" "the GUI process ended" }
$bytes = (Fake-In $fp).Length
if ($bytes -eq 0) { Ok "the program got 0 bytes" } else { Bad "input" "$bytes characters" }
$leak = Log-Has @("add_numbers", "# add two numbers")
if ($leak) { Bad "logs" "file text in a log: $leak" } else { Ok "no file text in the logs" }
} catch { Script-Error $_ } finally { Stop-All }
Total "inline-diff (Windows)"
Complete-HaettyRun (Get-HaettyFailed)
exit (Get-HaettyFailed)
