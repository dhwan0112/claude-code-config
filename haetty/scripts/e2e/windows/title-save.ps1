# Windows: a title that shows the running command never reaches the disk (the Linux title-save.sh; commit 3a34d1f). A
# cmd tab (cmd itself puts "<title> - <command line>" into its title while a command runs) and a Windows PowerShell
# tab whose prompt functions set $Host.UI.RawUI.WindowTitle to the typed line each run
# `fakeclaude --api-key=sk-ant-NEW<n> "<a prompt>"` (a program of the run directory that only sleeps); the tab set
# "last" starts with a line an older version saved, named `fakeclaude --api-key=sk-ant-OLD0 "old prompt"`. Checked at
# the points of the Linux script: two tabs after the start and the old name gone from last.tsv; the window still shows
# each running command; no sk-ant-NEW string in the state folder (tabs\last.tsv, closed.tsv, previous.tsv and every
# other file there) or the GUI log; the running cmd tab closed into closed.tsv without its command line; after the
# window is stopped (the daemon stays) and started again, no sk-ant-OLD0 and no sk-ant-NEW anywhere there. The tabs'
# APPDATA and LOCALAPPDATA are folders of the run directory. Writes only in its run directory.
#   $env:HAETTY_TEST_TMP = "$env:PUBLIC\haetty-test"; pwsh -File title-save.ps1 -Exe C:\...\haetty.exe
# The haetty window must stay in the foreground. Exit code: the number of failed checks; 77 the desktop was in use
# (SKIP); 2 stopped.
param([Parameter(Mandatory = $true)][string]$Exe)
. (Join-Path $PSScriptRoot "lib.ps1")
. (Join-Path $PSScriptRoot "kit.ps1")
$W = New-HaettyRun "titlesave"
if (-not $W) { throw "title-save.ps1: no run folder (lib.ps1 failed)" }
foreach ($d in "$W\prog", "$W\appdata", "$W\localappdata") { New-Item -ItemType Directory -Force $d | Out-Null }
$env:APPDATA = "$W\appdata"; $env:LOCALAPPDATA = "$W\localappdata"
$ps5 = Join-Path $env:SystemRoot "System32\WindowsPowerShell\v1.0\powershell.exe"
[IO.File]::WriteAllText("$W\sleeper.cs", 'public static class Sleeper { public static int Main(string[] a) { System.Threading.Thread.Sleep(60000); return 0; } }')
& $ps5 -NoProfile -NonInteractive -Command "Add-Type -TypeDefinition ([IO.File]::ReadAllText('$W\sleeper.cs')) -OutputAssembly '$W\prog\fakeclaude.exe' -OutputType ConsoleApplication" | Out-Null
if (-not (Test-Path "$W\prog\fakeclaude.exe")) { throw "title-save.ps1: fakeclaude.exe was not built" }
$env:PATH = "$W\prog;$env:PATH"
Set-HaettyClaudeGuard
@'
function prompt { $Host.UI.RawUI.WindowTitle = 'ps idle'; 'PS> ' }
function PSConsoleHostReadLine { $l = [Console]::ReadLine(); $Host.UI.RawUI.WindowTitle = $l; $l }
'@ | Set-Content "$W\ps-title.ps1" -Encoding ascii
function Tsv-Field([string]$S) { $S.Replace('\', '\\') }
$psArgs = @("-NoLogo", "-NoProfile", "-NoExit", "-ExecutionPolicy", "Bypass", "-File", "$W\ps-title.ps1")
$oldLine = @('fakeclaude --api-key=sk-ant-OLD0 "old prompt"', (Tsv-Field $W), (Tsv-Field $ps5), (($psArgs | ForEach-Object { Tsv-Field $_ }) -join [string][char]0x1f), "", "0", "0") -join "`t"
[IO.File]::WriteAllText("$W\state\tabs\last.tsv", "# t`n$oldLine`n", (New-Object Text.UTF8Encoding $false))

function Tab-Lines([string]$Set) { @(Get-Content "$W\state\tabs\$Set.tsv" -Encoding utf8 -ErrorAction SilentlyContinue | Where-Object { $_ -and -not $_.StartsWith("#") }) }
function Tab-Names([string]$Set) { (Tab-Lines $Set | ForEach-Object { ($_ -split "`t")[0] }) -join "|" }
function Tab-Index([string]$ProgramEnd) {
    $i = 0
    foreach ($l in Tab-Lines last) { $i++; if (($l -split "`t")[2].EndsWith($ProgramEnd, [StringComparison]::OrdinalIgnoreCase)) { return $i } }
    0
}
function Read-Shared([string]$Path) {
    $fs = [IO.File]::Open($Path, [IO.FileMode]::Open, [IO.FileAccess]::Read, ([IO.FileShare]::ReadWrite -bor [IO.FileShare]::Delete))
    try { (New-Object IO.StreamReader($fs, [Text.Encoding]::UTF8)).ReadToEnd() } finally { $fs.Dispose() }
}
function Leaks([string]$Key) {
    $hit = @()
    $files = @(Get-ChildItem "$W\state" -Recurse -File -Force -ErrorAction SilentlyContinue | ForEach-Object { $_.FullName }) + @("$W\gui.log")
    foreach ($f in $files) {
        if (-not (Test-Path -LiteralPath $f)) { continue }
        $text = $null
        try { $text = Read-Shared $f } catch { if (Test-Path -LiteralPath $f) { $hit += "$($f.Substring($W.Length + 1)) (could not be read: $($_.Exception.Message))" }; continue }
        if ($text.Contains("sk-ant-$Key")) { $hit += $f.Substring($W.Length + 1) }
    }
    $hit -join " "
}
function Window-Title { $script:Gui.Refresh(); "$($script:Gui.MainWindowTitle)" }
function Stop-Window {
    if ($script:Gui -and -not $script:Gui.HasExited) {
        Stop-Process -Id $script:Gui.Id -Force -ErrorAction SilentlyContinue
        if (-not $script:Gui.WaitForExit(20000)) { throw "title-save.ps1: the window (pid $($script:Gui.Id)) did not end within 20 s" }
    }
}

try {
Open-Gui 100 24 "cmd.exe" @("/k") $W -Restore
[void](Wait-Until { (Tab-Lines last).Count -eq 2 } 8000)
if ((Tab-Lines last).Count -eq 2) { Ok "the window command and the restored PowerShell tab: 2 tabs" } else { Bad "start" (Tab-Names last) }
if ((Tab-Names last) -cnotmatch "OLD0") { Ok "an old saved command line left last.tsv at the next save ($(Tab-Names last))" } else { Bad "old line" (Tab-Names last) }
$cmdTab = Tab-Index "cmd.exe"; $psTab = Tab-Index "powershell.exe"
if (-not $cmdTab -or -not $psTab) { throw "title-save.ps1: last.tsv names no cmd.exe tab or no powershell.exe tab: $((Tab-Lines last) -join ' / ')" }
Write-Host "INFO tab $cmdTab runs cmd.exe, tab $psTab runs Windows PowerShell (from last.tsv's program column)"
if (-not (Wait-Until { @(Sessions | Where-Object { $_.title -ceq "ps idle" }).Count -ge 1 } 20000)) { Write-Host "INFO the PowerShell tab did not set its idle title within 20 s: $((Sessions | ForEach-Object { $_.program }) -join ', ')" }
Keys "%$cmdTab"
Keys 'fakeclaude --api-key=sk-ant-NEW1 "fix the parser"{ENTER}' 1000
if (Wait-Until { (Window-Title).Contains("sk-ant-NEW1") } 5000) { Ok "the window still shows cmd's title (the running command)" } else { Bad "window title" (Window-Title) }
Keys "%$psTab"
Keys 'fakeclaude --api-key=sk-ant-NEW2 "second prompt"{ENTER}' 1000
if (Wait-Until { (Window-Title).Contains("sk-ant-NEW2") } 5000) { Ok "the window still shows PowerShell's title (the typed line)" } else { Bad "window title PowerShell" (Window-Title) }
$l = Leaks "NEW1"; if (-not $l) { Ok "cmd's own title: the command line is not saved or logged" } else { Bad "cmd title saved" "${l}: $(Tab-Names last)" }
$l = Leaks "NEW2"; if (-not $l) { Ok "PowerShell's title: the command line is not saved or logged" } else { Bad "PowerShell title saved" "${l}: $(Tab-Names last)" }
Keys "%$cmdTab"; Keys "^+w"; Keys "^+w" 1000
if ((Tab-Lines closed).Count -eq 1) { Ok "the running cmd tab closed into closed.tsv" } else { Bad "close" (Tab-Names closed) }
$l = Leaks "NEW1"; if (-not $l) { Ok "closed.tsv holds no command line ($(Tab-Names closed))" } else { Bad "closed saved" "${l}: $(Tab-Names closed)" }
Stop-Window
Open-Gui 100 24 "" @() $W -Restore
$l = Leaks "OLD0"; if (-not $l) { Ok "after the next start no file holds the old line (previous: $(Tab-Names previous))" } else { Bad "old line kept" $l }
$l = Leaks "NEW"; if (-not $l) { Ok "nothing of the typed command lines on disk after a restart" } else { Bad "after restart" $l }
} catch { Script-Error $_ } finally { Stop-All }
Total "title-save (Windows)"
Complete-HaettyRun (Get-HaettyFailed)
exit (Get-HaettyFailed)
