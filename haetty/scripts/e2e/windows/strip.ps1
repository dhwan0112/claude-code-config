param([Parameter(Mandatory = $true)][string]$Exe)
$env:HAETTY_E2E_QUIET = "1"
. (Join-Path $PSScriptRoot "lib.ps1")
. (Join-Path $PSScriptRoot "kit.ps1")
$Exe = (Resolve-Path -LiteralPath $Exe).ProviderPath
$W = New-HaettyRun "strip"
if (-not $W) { throw "strip.ps1: no run folder (lib.ps1 failed)" }
$FD = New-Fakes
$env:HAETTY_DUMP_FRAME = "$W\f.ppm"
$R = "$W\work\repo"; New-Item -ItemType Directory -Force $R | Out-Null
RepoGit $R init -q -b main
foreach ($i in 1..4) { [IO.File]::WriteAllText("$R\f", "$i`n"); RepoGit $R add .; RepoGit $R commit -qm "commit $i" }

function Resizes { Log-Count "resize session" }
function Reads { Log-Count "git strip: reading" }
function Grid-Is([string]$Want) { Wait-Until { (Grid) -eq $Want } 8000 }
function Mouse-Text { $f = "$FD\mouse.bin"; if (Test-Path -LiteralPath $f) { [Text.Encoding]::ASCII.GetString([IO.File]::ReadAllBytes($f)) } else { "" } }
function Mouse-Shown { (Mouse-Text) -replace [string][char]27, '<ESC>' }
function Ui-State { $f = "$W\state\ui"; if (Test-Path -LiteralPath $f) { [IO.File]::ReadAllText($f) } else { "" } }
function Click-Quiet([int]$Col, [int]$Row) { Quiet-Click $script:Gui.Id (Cell-X $Col) (Cell-Y $Row) -WaitMs 1000 }
function Key-Resizes([string]$Key, [string]$Want, [string]$What) {
    $r0 = Resizes
    Keys $Key
    if (Grid-Is $Want) { Ok "${What}: the session has $Want" } else { Bad "$What grid" "$(Grid), not $Want" }
    Start-Sleep -Milliseconds 700
    $n = (Resizes) - $r0
    if ($n -eq 1) { Ok "${What}: exactly one resize line" } else { Bad "$What resize" "$n lines" }
}
function Open-Strip([string]$Setting) {
    [IO.File]::WriteAllText("$W\cfg\config", "restore-tabs = false`nsidebar = hide`ngit-strip = $Setting`n")
    Open-Gui 200 30 "cmd.exe" @("/d", "/k") $R
}

try {
    Open-Strip "auto"
    if (Grid-Is "188x30") { Ok "git-strip = auto: the strip takes 12 of 200 columns, the session has 188x30" } else { Bad "start" "grid '$(Grid)'" }
    [void](Wait-Until { (Reads) -ge 1 })
    $n0 = Reads
    if ($n0 -ge 1) { Ok "the strip read the repository when it became visible ($n0 read)" } else { Bad "first read" "$n0" }
    Snap "strip-narrow"

    Key-Resizes "^+b" "200x30" "(a) Ctrl+Shift+B hides the strip"
    Key-Resizes "^+b" "188x30" "(a) Ctrl+Shift+B shows it again"
    Start-Sleep 11
    $n1 = Reads
    if ($n1 - $n0 -le 1) { Ok "(a) hiding and showing again: at most one more read, the one the 10 s limit held back ($n0 -> $n1)" } else { Bad "show reads" "$n0 -> $n1" }

    $r0 = Resizes; $n0 = $n1
    [IO.File]::WriteAllText("$R\f", "more`n"); RepoGit $R add .; RepoGit $R commit -qm "a new commit"
    RepoGit $R branch side; RepoGit $R branch side2
    $made = @(RepoGit $R for-each-ref "--format=%(refname:short)" refs/heads).Count
    if ($made -ne 3) { Bad "fixture" "$made branches, not 3" }
    Start-Sleep 3
    if ((Resizes) -eq $r0 -and (Grid) -eq "188x30") { Ok "(b) a new commit and new branches: zero resize lines, the grid is unchanged" } else { Bad "commit resize" "$((Resizes) - $r0) lines, $(Grid)" }
    Start-Sleep 8
    if ((Reads) -eq $n0) { Ok "(b) no read without an event, however long the strip stays up (0 reads in 11 s)" } else { Bad "idle reads" "$n0 -> $(Reads)" }

    Key-Resizes "^+]" "160x30" "(c) Ctrl+Shift+] selects the wide strip (40 columns)"
    Snap "strip-wide"
    Key-Resizes "^+[" "188x30" "(c) Ctrl+Shift+[ selects the narrow strip again"

    Keys "mouseprog{ENTER}" 500
    if (-not (Wait-Until { Test-Path -LiteralPath "$FD\mouse.bin" } 10000)) { throw "the fake mouse program did not start" }
    Start-Sleep 1
    Click-Quiet 22 5
    $down = "$([char]27)[<0;11;6M"; $up = "$([char]27)[<0;11;6m"
    if (Wait-Until { $m = Mouse-Text; $m.Contains($down) -and $m.Contains($up) }) { Ok "(d) a click at window column 22, row 5 reaches the program as column 11, row 6 (the program's own coordinates)" } else { Bad "mouse coords" (Mouse-Shown) }
    $m1 = Mouse-Text; $r0 = Resizes
    $o0 = Log-Count "git screen: opened"; $c0 = Log-Count "git screen: closed"
    Click-Quiet 3 2
    if ((Wait-Until { (Log-Count "git screen: opened") -eq $o0 + 1 }) -and (Log-Count "git strip: a commit row opens the Git screen") -eq 1) { Ok "(d) a click on a commit row opened the Git screen" } else { Bad "git screen" "opened $((Log-Count 'git screen: opened') - $o0)" }
    if ((Mouse-Text) -eq $m1) { Ok "(d) a click on the strip reaches the program with no report" } else { Bad "strip click reached" (Mouse-Shown) }
    Keys "{ESC}" 1000
    if ((Log-Count "git screen: closed") -eq $c0) { Ok "(d) Esc goes from the commit's log to the repositories, the Git screen stays" } else { Bad "first Esc" "the Git screen closed" }
    Keys "{ESC}"
    if (Wait-Until { (Log-Count "git screen: closed") -eq $c0 + 1 }) { Ok "(d) a second Esc closes the Git screen" } else { Bad "git screen close" "$((Log-Count 'git screen: closed') - $c0)" }
    if ((Resizes) -eq $r0) { Ok "(d) opening and closing the Git screen: zero resize lines" } else { Bad "git screen resize" "$((Resizes) - $r0)" }
    $m2 = Mouse-Text
    Click-Quiet 11 8
    if ((Mouse-Text) -eq $m2 -and (Resizes) -eq $r0) { Ok "(d) a click on the strip's line sends nothing and resizes nothing" } else { Bad "line click" "$((Resizes) - $r0) resizes; $(Mouse-Shown)" }

    $script:Held = ""
    Snap "strip-before-drag"
    Quiet-Drag $script:Gui.Id (Cell-X 11) (Cell-Y 8) (Cell-X 25) (Cell-Y 8) -WaitMs 1000 -BeforeRelease {
        Start-Sleep -Milliseconds 800
        $script:Held = "$((Resizes) - $r0) lines, $(Grid)"
        Snap "strip-outline"
    }
    if ($script:Held -eq "0 lines, 188x30") { Ok "(e) while the line is dragged only an outline moves: no resize, the grid is unchanged" } else { Bad "drag early resize" $script:Held }
    if (Same-Left "strip-before-drag" "strip-outline") { Bad "outline" "the frame during the drag is the frame before" } else { Ok "(e) the frame during the drag is not the one right before it: the outline is drawn" }
    if (Grid-Is "174x30") { Ok "(e) released at column 25: the strip is 26 columns wide, the session has 174x30" } else { Bad "drag grid" (Grid) }
    $n = (Resizes) - $r0
    if ($n -eq 1) { Ok "(e) the drag's release: exactly one resize line" } else { Bad "drag resize" "$n" }
    if ((Mouse-Text) -eq $m2) { Ok "(e) no part of the drag reached the program" } else { Bad "drag reached" (Mouse-Shown) }
    $ui = Ui-State
    if ($ui.Contains("git-strip-wide-width = 26") -and $ui.Contains("git-strip-select = wide")) { Ok "(e) the width and the selection are kept in the state file" } else { Bad "state file" ($ui -replace '\s+', ' ') }
    New-Item -ItemType File -Force "$FD\quit" | Out-Null
    Stop-Gui

    Open-Strip "off"
    if (-not (Grid-Is "200x30")) { Bad "off start" (Grid) }
    $r0 = Resizes; $n0 = Reads
    Keys "^+b" 1500
    if ((Resizes) -eq $r0 -and (Reads) -eq $n0 -and (Grid) -eq "200x30") { Ok "git-strip = off: the key changes nothing and no strip is read" } else { Bad "off" "$((Resizes) - $r0) resizes, $((Reads) - $n0) reads, $(Grid)" }
} catch { Script-Error $_ } finally { Stop-All }
Total "strip (Windows)"
exit (Get-HaettyFailed)
