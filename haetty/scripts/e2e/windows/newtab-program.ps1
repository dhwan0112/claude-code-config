param([Parameter(Mandatory = $true)][string]$Exe)
$env:HAETTY_E2E_QUIET = "1"
. (Join-Path $PSScriptRoot "lib.ps1")
. (Join-Path $PSScriptRoot "kit.ps1")
$W = New-HaettyRun "newtabrun"
if (-not $W) { throw "newtab-program.ps1: no run folder (lib.ps1 failed)" }
$ps5 = Join-Path $env:SystemRoot "System32\WindowsPowerShell\v1.0\powershell.exe"
$cmdExe = Join-Path $env:SystemRoot "System32\cmd.exe"
if (-not (Test-Path $ps5)) { throw "newtab-program.ps1: no Windows PowerShell at $ps5" }

function Leaf([string]$Path) { (Split-Path -Leaf $Path).ToLowerInvariant() }
function Tabs { @(Last | ForEach-Object { $f = $_ -split "`t"; [pscustomobject]@{ Program = (Leaf $f[2]); Args = @($f[3] -split [string][char]0x1f | Where-Object { $_ }) } }) }
function Tab-Programs { (Tabs | ForEach-Object { $_.Program }) -join "|" }
function Config([string]$Text) { [IO.File]::WriteAllText("$W\cfg\config", $Text) }
function Start-Default([string[]]$Extra = @(), [switch]$Restore) {
    $al = @("--notifications", "false", "--cols", "100", "--rows", "26", "--start-folder", "launch") + $(if ($Restore) { @() } else { @("--restore-tabs", "false") }) + (Engine-Args) + $Extra
    if ($script:Quiet) { $script:Gui = Start-Quiet (@($Exe) + $al) $W; Quiet-Up $script:Gui.Id; Start-Sleep 2; return }
    $script:Gui = Start-Process -FilePath $Exe -ArgumentList $al -WorkingDirectory $W -PassThru
    for ($i = 0; $i -lt 60; $i++) { Start-Sleep -Milliseconds 250; $script:Gui.Refresh(); if ($script:Gui.MainWindowHandle -ne 0) { break } }
    Start-Sleep 2
    Focus-Diag "window up"
}
function Screen-Of([int]$Index) {
    $id = @((Status).sessions)[$Index].id
    if (-not $id) { return "" }
    (Run-Haetty @("status", "--screen", $id))
}
function Screen-Matches([int]$Index, [string]$Pattern, [int]$TimeoutMs = 15000) { Wait-Until { (Screen-Of $Index) -match $Pattern } $TimeoutMs }
function New-Tab { Keys "^+t" 1500 }
function Finish { Stop-Gui; Start-Sleep 1 }
function Log-Lines([string]$Pattern) { (@(Select-String -Path "$W\gui.log" -Pattern $Pattern -ErrorAction SilentlyContinue | Select-Object -Last 3 | ForEach-Object { $_.Line }) -join " | ") }

try {
    Config ""
    Start-Default
    [void](Wait-Until { (Tabs).Count -eq 1 } 10000)
    $t = @(Tabs)
    if ($t.Count -eq 1 -and $t[0].Program -eq "powershell.exe" -and $t[0].Args -contains "-NoLogo") { Ok "unset: the first tab runs Windows PowerShell with -NoLogo" } else { Bad "default first tab" "$(Tab-Programs) args: $((Tabs | ForEach-Object { $_.Args -join ' ' }) -join ' / ')" }
    if (Screen-Matches 0 '(?m)^PS [A-Za-z]:\\') { Ok "unset: the tab shows a PowerShell prompt" } else { Bad "default prompt" (Screen-Of 0) }
    New-Tab
    if ((Tab-Programs) -eq "powershell.exe|powershell.exe") { Ok "unset: a new tab runs Windows PowerShell too" } else { Bad "default new tab" (Tab-Programs) }
    Finish

    Config "new-tab-program = cmd.exe`n"
    Start-Default
    [void](Wait-Until { (Tabs).Count -eq 1 } 10000)
    if ((Tab-Programs) -eq "cmd.exe") { Ok "new-tab-program = cmd.exe: the first tab runs cmd.exe" } else { Bad "cmd first tab" (Tab-Programs) }
    if (Screen-Matches 0 '(?m)^[A-Za-z]:\\[^>]*>') { Ok "cmd.exe: the tab shows cmd's prompt" } else { Bad "cmd prompt" (Screen-Of 0) }
    New-Tab
    if ((Tab-Programs) -eq "cmd.exe|cmd.exe") { Ok "new-tab-program = cmd.exe: a new tab runs cmd.exe" } else { Bad "cmd new tab" (Tab-Programs) }
    Finish

    Config "new-tab-program = $ps5 -NoProfile -NoLogo`n"
    Start-Default -Restore
    [void](Wait-Until { (Tabs).Count -eq 2 } 15000)
    if ((Tab-Programs) -eq "cmd.exe|cmd.exe") { Ok "a saved tab set keeps the program its tabs had after the setting changed" } else { Bad "restore" (Tab-Programs) }
    New-Tab
    $t = @(Tabs)
    if ($t.Count -eq 3 -and $t[2].Program -eq "powershell.exe" -and $t[2].Args -contains "-NoProfile" -and $t[2].Args -contains "-NoLogo") { Ok "the new tab follows the changed setting, with its arguments" } else { Bad "changed setting" "$(Tab-Programs) args: $((Tabs | ForEach-Object { $_.Args -join ' ' }) -join ' / ')" }
    Finish

    Config "new-tab-program = $W\no\such\prog.exe -l`n"
    Start-Default
    [void](Wait-Until { (Tabs).Count -eq 1 } 10000)
    if ((Tab-Programs) -eq "powershell.exe") { Ok "a program that is not found: the default shell opens, no dead tab" } else { Bad "not found" (Tab-Programs) }
    if (Wait-Until { (Log-Count 'new-tab-program: ".*prog\.exe" is not a file') -ge 1 } 5000) { Ok "and the log says why" } else { Bad "not found log" (Log-Lines 'new-tab') }
    Finish

    Config "new-tab-program = $ps5 -NoLogo`n"
    Start-Default -Extra @($cmdExe, "/k")
    [void](Wait-Until { (Tabs).Count -eq 1 } 10000)
    New-Tab
    if ((Tab-Programs) -eq "cmd.exe|cmd.exe") { Ok "a window started with a program keeps opening that program" } else { Bad "explicit program" (Tab-Programs) }
    Finish
} catch { Script-Error $_ } finally { Stop-Gui }
Total "newtab-program (Windows)"
Complete-HaettyRun (Get-HaettyFailed)
exit (Get-HaettyFailed)
