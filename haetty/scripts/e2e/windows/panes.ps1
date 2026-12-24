param([Parameter(Mandatory = $true)][string]$Exe)
$env:HAETTY_E2E_QUIET = "1"
. (Join-Path $PSScriptRoot "lib.ps1")
$Exe = (Resolve-Path -LiteralPath $Exe).ProviderPath
$W = New-HaettyRun "panes" -NoDesktop
if (-not $W) { throw "panes.ps1: no run folder (lib.ps1 failed)" }
$cmd = Join-Path $env:SystemRoot "System32\cmd.exe"
$SID = "7c2e91a4-5b0d-4f38-8a61-2d9e4c7b1f03"
Write-Host "INFO every window runs on the desktop $(Quiet-Desktop), never the one in use; no key or pointer input is sent"

function Row([string]$Mark, [int]$Pane, [bool]$Active, [string[]]$Run = @("rem")) {
    $a = @("/d", "/k") + $Run + @("&", "rem", $Mark)
    New-Item -ItemType Directory -Force "$W\$Mark" | Out-Null
    (@($Mark, "$W\$Mark", $cmd, ($a -join [char]0x1f), "", [int]$Active, "", "", "", "", "", $Pane) | ForEach-Object { "$_" -replace '\\', '\\' }) -join "`t"
}
function Sessions { @((Status).sessions) }
function Of([string]$Mark) { Sessions | Where-Object { "$($_.cwd)".TrimEnd('\') -ieq "$W\$Mark" } | Select-Object -First 1 }
function Grid([string]$Mark) { $s = Of $Mark; if ($s) { "$($s.cols)x$($s.rows)" } else { "none" } }
function LogLines { @(Get-Content -LiteralPath "$W\gui.log" -ErrorAction SilentlyContinue) }
function Since([int]$From, [string]$Pattern) { @(LogLines | Select-Object -Skip $From | Where-Object { $_ -match $Pattern }) }
function Diag-Start([string]$Case, [int]$From) {
    $l = @(Since $From "resize session|scale|panes:|window size|grid|DPI|inner size" | Select-Object -First 14 | ForEach-Object { ($_ -replace [regex]::Escape($W), '<run>') -replace '^\S+ \S+ ', '' })
    Write-Host "DIAG ${Case}: $($l -join ' | ')"
}
function Cpu-Percent([int]$Seconds) {
    $a = (Get-Process -Id $script:Gui.Id).TotalProcessorTime.TotalMilliseconds
    Start-Sleep $Seconds
    $b = (Get-Process -Id $script:Gui.Id).TotalProcessorTime.TotalMilliseconds
    [math]::Round(($b - $a) / ($Seconds * 10), 2)
}
function Open-Set([string]$Config, [string]$Layout, [string[]]$Rows, [int]$Cols, [int]$Want) {
    [IO.File]::WriteAllText("$W\cfg\config", $Config, (New-Object Text.UTF8Encoding $false))
    $text = "# panes.ps1`n"
    if ($Layout) { $text += "#layout $Layout`n" }
    $text += (($Rows -join "`n") + "`n")
    [IO.File]::WriteAllText("$W\state\tabs\last.tsv", $text, (New-Object Text.UTF8Encoding $false))
    $from = (LogLines).Count
    $script:Gui = Start-Quiet (@($Exe, "--cols", "$Cols", "--rows", "30", "--start-folder", "launch") + (Engine-Args)) $W
    for ($i = 0; $i -lt 80; $i++) {
        Start-Sleep -Milliseconds 250
        $n = 0; try { $n = @(Sessions | Where-Object { $_.state -eq "running" }).Count } catch {}
        if ($n -ge $Want) { break }
    }
    Start-Sleep 2
    $from
}
function Close-Set { Stop-Gui; $script:Gui = $null; Start-Sleep 1 }

[IO.File]::WriteAllText("$W\cfg\config", "restore-tabs = false`nsidebar = hide`n", (New-Object Text.UTF8Encoding $false))
New-Item -ItemType Directory -Force "$W\base" | Out-Null
$script:Gui = Start-Quiet (@($Exe, "--cols", "200", "--rows", "30", "--restore-tabs", "false", "--start-folder", "launch") + (Engine-Args) + @($cmd, "/d", "/k", "rem", "base")) "$W\base"
for ($i = 0; $i -lt 60 -and -not (Of "base"); $i++) { Start-Sleep -Milliseconds 250 }
Start-Sleep 2
$b = Of "base"
$CC = [int]$b.cols; $RR = [int]$b.rows
if ($CC -ge 161) { Ok "one tab, no sidebar: the program grid is the pane area (${CC}x$RR)" } else { Bad "start" "grid $(Grid base)" }
Close-Set
Remove-Item -LiteralPath "$W\gui.log" -ErrorAction SilentlyContinue

$cfg = "restore-tabs = true`nsidebar = hide`nobserve-new-tabs = true`n"
$cols = "cols=0,0.5,1 rows=0,1 cells=0,0,1,1;1,0,2,1 focus=1"
$from = Open-Set $cfg $cols @((Row "p0a" 0 $true), (Row "p0b" 0 $false), (Row "p0x" 0 $false @("ping", "-n", "8", "127.0.0.1", ">nul", "&", "exit")), (Row "p1a" 1 $true)) 200 4
$L = Of "p0a"; $L2 = Of "p0b"; $R1 = Of "p1a"
Write-Host "INFO side by side: p0a $(Grid p0a), p0b $(Grid p0b), p0x $(Grid p0x), p1a $(Grid p1a); one pane was ${CC}x$RR"
if ($L -and $L2 -and $R1) { Ok "(A) the saved side-by-side set came back: four tabs, three of them in the left pane" } else { Bad "(A) restore" "$((Sessions | ForEach-Object { "$($_.args -join ' ')=$($_.cols)x$($_.rows)" }) -join '; ')" }
if ($L -and $R1 -and ([int]$L.cols + [int]$R1.cols -eq $CC - 1) -and [math]::Abs([int]$L.cols - [int]$R1.cols) -le 1) { Ok "(A) the two panes split the columns: $($L.cols) + 1 + $($R1.cols) = $CC" } else { Bad "(A) columns" "left $(Grid p0a), right $(Grid p1a), one pane $CC" }
if ($L -and $L2 -and (Grid "p0a") -eq (Grid "p0b") -and (Grid "p0a") -eq (Grid "p0x")) { Ok "(A) the left pane's tabs share one grid ($(Grid p0a))" } else { Bad "(A) left tabs" "$(Grid p0a) $(Grid p0b) $(Grid p0x)" }
if ($L -and $R1 -and [int]$R1.rows -eq [int]$L.rows + 1) { Ok "(A) the left pane's tab row takes a row; the right pane with one tab has none" } else { Bad "(A) tab row" "left $(Grid p0a), right $(Grid p1a)" }
if ($R1 -and ([int]$R1.rows -eq $RR -or [int]$R1.rows -eq $RR - 1)) { Ok "(A) a pane without a tab row has the window's rows ($($R1.rows) of $RR$(if ([int]$R1.rows -eq $RR - 1) { ', one for the title row while split' }))" } else { Bad "(A) rows" "right $(Grid p1a), one pane $RR rows" }
$rz = Since $from "resize session"
if ($rz.Count -eq 0) { Ok "(A) the restored sessions started at their pane's size: no resize line" } else { Bad "(A) resizes" "$($rz.Count): $(($rz | Select-Object -First 3) -join ' | ')"; Diag-Start "A" $from }
if ((Since $from "panes: restoring a Some\(Cols\) split, focus 2").Count -ge 1) { Ok "(A) the GUI restored the side-by-side split with the focus on pane 2" } else { Bad "(A) log" "$((Since $from 'panes:') -join ' | ')" }
$last = Get-Content -LiteralPath "$W\state\tabs\last.tsv" -Encoding utf8
if (@($last | Where-Object { $_ -like "#layout cols=0,0.5,1 rows=0,1 *" }).Count -eq 1) { Ok "(A) the tab set is written again with its layout line" } else { Bad "(A) layout line" "$(@($last | Where-Object { $_ -like '#*' }) -join ' | ')" }
$panes = @(Last | ForEach-Object { ($_ -split "`t")[11] })
if (@($panes | Where-Object { $_ -eq "0" }).Count -eq 3 -and @($panes | Where-Object { $_ -eq "1" }).Count -eq 1) { Ok "(A) every row has the pane column: three tabs in pane 0, one in pane 1" } else { Bad "(A) pane column" "$($panes -join ',')" }

$n0 = (Since $from "resize session").Count
for ($i = 0; $i -lt 60; $i++) { $x = Of "p0x"; if ($x -and $x.state -ne "running") { break }; Start-Sleep -Milliseconds 250 }
Start-Sleep 1
if ((Of "p0x").state -ne "running") { Ok "(B) the program of a left-pane tab exited on its own" } else { Bad "(B) exit" "$((Of 'p0x').state)" }
if ((Since $from "resize session").Count -eq $n0 -and (Grid "p0a") -eq (Grid "p0b") -and [int](Of "p1a").rows -eq [int]$R1.rows) { Ok "(B) a tab whose program exits: no resize line, the panes keep their grids" } else { Bad "(B) exit resizes" "$(((Since $from 'resize session').Count) - $n0) new; $(Grid p0a) $(Grid p1a)" }

$n0 = (Since $from "resize session").Count
$base = "`"session_id`":`"$SID`",`"cwd`":`"$($W -replace '\\', '\\')`""
Report $L.id "hook SessionStart" "{$base,`"source`":`"startup`",`"model`":`"claude-sonnet-5-5`"}"
Report $L.id "hook UserPromptSubmit" "{$base}"
Report $L.id "hook PermissionRequest" "{$base,`"tool_name`":`"Bash`"}"
for ($i = 0; $i -lt 20 -and (Of "p0a").attention -ne "Ask"; $i++) { Start-Sleep -Milliseconds 250 }
if ((Of "p0a").attention -eq "Ask") { Ok "(C) a permission question in the unfocused pane's tab is reported (Ask)" } else { Bad "(C) attention" "$((Of 'p0a').attention), claude session '$((Of 'p0a').claude_session)'" }
Start-Sleep 1
if ((Since $from "resize session").Count -eq $n0 -and (Grid "p0a") -eq "$($L.cols)x$($L.rows)" -and (Grid "p1a") -eq "$($R1.cols)x$($R1.rows)") { Ok "(C) the question changed no layout: no resize line, both panes as they were" } else { Bad "(C) layout" "$(((Since $from 'resize session').Count) - $n0) resize lines; $(Grid p0a) $(Grid p1a)" }

$c = Cpu-Percent 10
Write-Host "INFO GUI idle CPU over 10 s with two panes: $c%"
if ($c -lt 3.0) { Ok "(D) two panes: GUI idle CPU $c% < 3%" } else { Bad "(D) idle CPU" "$c%" }
Close-Set

$rowsLayout = "cols=0,1 rows=0,0.5,1 cells=0,0,1,1;0,1,1,2 focus=0"
$from = Open-Set $cfg $rowsLayout @((Row "r0" 0 $true), (Row "r1" 1 $true)) 200 2
$T = Of "r0"; $B2 = Of "r1"
Write-Host "INFO one above the other: r0 $(Grid r0), r1 $(Grid r1)"
if ($T -and $B2 -and [int]$T.cols -eq $CC -and [int]$B2.cols -eq $CC) { Ok "(E) one above the other: both panes have the window's $CC columns" } else { Bad "(E) columns" "$(Grid r0) $(Grid r1), one pane $CC" }
$sum = if ($T -and $B2) { [int]$T.rows + [int]$B2.rows } else { 0 }
if ($T -and $B2 -and ($sum -eq $RR - 1 -or $sum -eq $RR - 2) -and [math]::Abs([int]$T.rows - [int]$B2.rows) -le 1) { Ok "(E) the two panes split the rows: $($T.rows) + 1 + $($B2.rows)$(if ($sum -eq $RR - 2) { ' + the title row' }) = $RR" } else { Bad "(E) rows" "$(Grid r0) $(Grid r1), one pane $RR rows" }
$rz = Since $from "resize session"
if ($rz.Count -eq 0) { Ok "(E) no resize line on the restore" } else { Bad "(E) resizes" "$($rz.Count)"; Diag-Start "E" $from }
if ((Since $from "panes: restoring a Some\(Rows\) split, focus 1").Count -ge 1) { Ok "(E) the GUI restored the split one above the other with the focus on pane 1" } else { Bad "(E) log" "$((Since $from 'panes:') -join ' | ')" }
Close-Set

$from = Open-Set $cfg $cols @((Row "f0" 0 $true), (Row "f1" 1 $true)) 140 2
$F0 = Of "f0"; $F1 = Of "f1"
Write-Host "INFO a window of 140 columns: f0 $(Grid f0), f1 $(Grid f1)"
if ($F1 -and [int]$F1.cols -ge 100 -and [int]$F1.cols -lt 161) { Ok "(F) a narrow window: the focused pane alone is full width ($(Grid f1))" } else { Bad "(F) fold" "$(Grid f1)" }
if ($F1 -and ([int]$F1.rows -eq $RR - 1 -or [int]$F1.rows -eq $RR - 2)) { Ok "(F) the folded pane shows its tab row ($($F1.rows) rows of $RR)" } else { Bad "(F) fold rows" "$(Grid f1), one pane $RR rows" }
if ($F0 -and (Grid "f0") -eq (Grid "f1")) { Ok "(F) the folded-away pane's tab already has the size it gets when shown" } else { Bad "(F) hidden size" "$(Grid f0) vs $(Grid f1)" }
$rz = Since $from "resize session"
if ($rz.Count -eq 0) { Ok "(F) no resize line on the folded restore" } else { Bad "(F) resizes" "$($rz.Count): $(($rz | Select-Object -First 3) -join ' | ')"; Diag-Start "F" $from }
if ((Since $from "panes: restoring a Some\(Cols\) split, focus 2").Count -ge 1) { Ok "(F) the side-by-side split is restored folded, the focus on pane 2" } else { Bad "(F) log" "$((Since $from 'panes:') -join ' | ')" }
Close-Set
Total "panes (Windows)"
