param(
    [string]$From,
    [string]$Old,
    [string]$New,
    [string]$Server,
    [string]$Ca,
    [switch]$SetupOnly
)
if ($From) {
    if (-not $Old) { $Old = Join-Path $From "haetty-0.90.0.exe" }
    if (-not $New) { $New = Join-Path $From "haetty-0.90.1.exe" }
    if (-not $Server) { $Server = Join-Path $From "fake_release_server.exe" }
}
if (-not $Ca) { $Ca = Join-Path $PSScriptRoot "..\..\..\crates\haetty-update\tests\TEST-ONLY-ca.pem" }
foreach ($given in $Old, $New, $Server, $Ca) {
    if (-not $given -or -not (Test-Path -LiteralPath $given -PathType Leaf)) { throw "update.ps1: missing '$given' (-From <the folder tools\build.ps1 -UpdateTest prints>, or -Old, -New and -Server)" }
}
$Old, $New, $Server, $Ca = $Old, $New, $Server, $Ca | ForEach-Object { (Resolve-Path -LiteralPath $_).ProviderPath }
$env:HAETTY_E2E_QUIET = "1"
. (Join-Path $PSScriptRoot "lib.ps1")
. (Join-Path $PSScriptRoot "own.ps1")
$W = New-HaettyRun "update" -NoDesktop:$SetupOnly
if (-not $W) { throw "update.ps1: no run folder (lib.ps1 failed)" }
$A = "aaaaaaaaaaaa0000000000000000000000000000"; $B = "bbbbbbbbbbbb0000000000000000000000000000"; $C = "cccccccccccc0000000000000000000000000000"
$realRoot = Join-Path $env:HAETTY_REAL_LOCALAPPDATA "Programs\haetty"
$realLnk = Join-Path $env:HAETTY_REAL_APPDATA "Microsoft\Windows\Start Menu\Programs\haetty.lnk"
function Real-State {
    $r = if (Test-Path -LiteralPath $realRoot) { (Get-ChildItem -LiteralPath $realRoot -Force | ForEach-Object { "$($_.Name)@$($_.LastWriteTimeUtc.Ticks)" }) -join "," } else { "absent" }
    $l = if (Test-Path -LiteralPath $realLnk) { (Get-Item -LiteralPath $realLnk).LastWriteTimeUtc.Ticks } else { "absent" }
    "$r|$l"
}
$real0 = Real-State
Remove-Item env:HAETTY_INSTANCE -ErrorAction SilentlyContinue
if ($env:HAETTY_SOCKET -cne "\\.\pipe\haetty-e2e-update-$PID") { throw "update.ps1: refusing without its own HAETTY_SOCKET (got '$env:HAETTY_SOCKET')" }
foreach ($d in "$W\local", "$W\roaming", "$W\srv", "$W\pack", "$W\stage", "$W\single") { New-Item -ItemType Directory -Force $d | Out-Null }
$env:LOCALAPPDATA = "$W\local"; $env:APPDATA = "$W\roaming"
$env:HAETTY_UPDATE_TEST = "1"; $env:HAETTY_UPDATE_TEST_FIRST_MS = "1500"; $env:HAETTY_UPDATE_TEST_ROOT = $Ca
foreach ($k in "HTTPS_PROXY", "ALL_PROXY", "NO_PROXY") { Remove-Item "env:$k" -ErrorAction SilentlyContinue }
$OPT = "$W\local\Programs\haetty"; $LINK = "$OPT\current\haetty.exe"

function Run-Exe([string]$File, [string[]]$Arguments) {
    $psi = New-Object System.Diagnostics.ProcessStartInfo
    $psi.FileName = $File; foreach ($a in $Arguments) { [void]$psi.ArgumentList.Add($a) }
    $psi.UseShellExecute = $false; $psi.CreateNoWindow = $true; $psi.RedirectStandardOutput = $true; $psi.RedirectStandardError = $true
    $r = Read-Process ([System.Diagnostics.Process]::Start($psi)) 120000
    if ($r.Why) { Bad "$(Split-Path -Leaf $File) $($Arguments[0])" $r.Why }
    @{ rc = $r.Rc; out = $r.Out; err = $r.Err }
}
function Version-Of([string]$File) { ((Run-Exe $File @("--version")).out).Trim() }

$dying = "$W\haetty-0.90.2.exe"
$src = 'public static class P { public static int Main(string[] a) { if (a.Length > 0 && a[0] == "--version") { System.Console.WriteLine("haetty 0.90.2 (commit cccccccccccc, built 2026-11-20, instance stable)"); return 0; } return 3; } }'
& (Join-Path $env:SystemRoot "System32\WindowsPowerShell\v1.0\powershell.exe") -NoProfile -Command "Add-Type -TypeDefinition '$src' -OutputAssembly '$dying' -OutputType WindowsApplication" 2>&1 | Out-Null
if ((Test-Path $dying) -and (Version-Of $dying) -match "0\.90\.2 \(commit cccccccccccc") { Ok "the stand-in for 0.90.2 (ends at once) was made" } else { Bad "stand-in 0.90.2" "not built" }

function Release([string]$Ver, [string]$Commit, [string]$Binary) {
    Remove-Item "$W\pack\*" -Force -ErrorAction SilentlyContinue
    Copy-Item $Binary "$W\pack\haetty.exe"; Set-Content "$W\pack\LICENSE" "MIT" -Encoding ascii
    Get-ChildItem "$W\srv" -Filter "haetty-*" | Remove-Item -Force
    $zip = "$W\srv\haetty-$Ver-x86_64-windows.zip"
    Compress-Archive -Path "$W\pack\haetty.exe", "$W\pack\LICENSE" -DestinationPath $zip
    Set-Content "$W\notes.md" "### Fixed`n- release $Ver" -Encoding ascii
    $m = Run-Exe $New @("release-manifest", "--version", $Ver, "--commit", $Commit, "--built", "2026-11-20T00:00:00Z", "--protocol", "12", "--notes", "$W\notes.md", "--asset", "x86_64-windows=${zip}:haetty.exe,LICENSE")
    if ($m.rc -ne 0 -or -not $m.out) { Bad "release-manifest $Ver" "$($m.rc) $($m.err)" }
    [IO.File]::WriteAllText("$W\srv\manifest.json", $m.out)
    Set-Content "$W\srv\reload" "x"; Start-Sleep -Milliseconds 900
}
Release "0.90.1" $B $New

$srvProc = Start-Process $Server -ArgumentList "`"$W\srv`"" -PassThru -WindowStyle Hidden; [void]$srvProc.Handle
function Stop-Server {
    if ($srvProc) { try { if (-not $srvProc.HasExited) { $srvProc.Kill() } } catch {} }
}
for ($i = 0; $i -lt 100 -and -not (Test-Path "$W\srv\port"); $i++) { Start-Sleep -Milliseconds 100 }
if (-not (Test-Path "$W\srv\port")) { Stop-Server; try { $srvProc.Dispose() } catch {}; Bad "release server" "no port file in $W\srv"; Total "update.ps1"; exit 1 }
$port = (Get-Content "$W\srv\port").Trim()
[IO.File]::WriteAllText("$W\cfg\config", "notifications = false`nupdate-url = https://localhost:$port/r`n")

$Seeds = 1..4 | ForEach-Object { "0.89.$_-eeeeeeeeeeee" }
New-Item -ItemType Directory -Force "$W\seed" | Out-Null
Copy-Item (Join-Path $env:SystemRoot "System32\cmd.exe") "$W\seed\haetty.exe"
Set-Content "$W\seed\haetty-headless.exe" "not a program" -Encoding ascii
$seeded = foreach ($s in $Seeds) {
    (Run-Exe $Old @("install-layout", "put", "--opt", $OPT, "--name", $s, "--commit", "eeeeeeeeeeee", "--", "$W\seed\haetty.exe", "$W\seed\haetty-headless.exe")).rc
    Start-Sleep -Milliseconds 1100
}
function Files-Of([string]$Version) { (@(Get-ChildItem -LiteralPath "$OPT\$Version" -File -Force -ErrorAction SilentlyContinue).Name | Sort-Object) -join " " }
$seedFiles = Files-Of $Seeds[0]
if (-not ($seeded | Where-Object { $_ -ne 0 }) -and ($seedFiles -split " ").Count -eq 3) { Ok "four older versions lie beside: $($Seeds -join ' ')" } else { Bad "older versions" "rc $($seeded -join ' '), files: $seedFiles" }

Copy-Item $Old "$W\stage\haetty.exe"
$r = Run-Exe $Old @("install-layout", "put", "--opt", $OPT, "--name", "0.90.0-aaaaaaaaaaaa", "--commit", $A, "--", "$W\stage\haetty.exe")
$r2 = Run-Exe $Old @("install-layout", "activate", "0.90.0-aaaaaaaaaaaa", "--opt", $OPT)
function Active { $j = Get-Item -LiteralPath "$OPT\current" -Force -ErrorAction SilentlyContinue; if ($j) { Split-Path ([string]$j.Target) -Leaf } else { "" } }
if ((Active) -eq "0.90.0-aaaaaaaaaaaa" -and (Version-Of $LINK) -match "0\.90\.0 \(commit aaaaaaaaaaaa") { Ok "0.90.0 installed as a version folder and junction" } else { Bad "setup" "$(Active) $($r.out) $($r.err) $($r2.out) $($r2.err)" }
$lnk = "$W\roaming\Microsoft\Windows\Start Menu\Programs\haetty.lnk"
New-Item -ItemType Directory -Force (Split-Path $lnk) | Out-Null
$sc = (New-Object -ComObject WScript.Shell).CreateShortcut($lnk); $sc.TargetPath = $LINK; $sc.Save()
function Shortcut-Version { Version-Of ((New-Object -ComObject WScript.Shell).CreateShortcut($lnk).TargetPath) }
$chk = (Run-Exe $LINK @("update", "--check", "--json")).out.Trim()
if ($chk -match '"latest":"0\.90\.1","newer":true') { Ok "update --check over HTTPS (Schannel, the test CA): $chk" } else { Bad "update --check" $chk }

if ($SetupOnly) {
    Stop-Server
    if ((Real-State) -eq $real0) { Ok "the real install folder and Start menu are as before" } else { Bad "real" "changed" }
    Total "update.ps1 (-SetupOnly: no window, no key)"
    exit (Get-HaettyFailed)
}

function Wait-Log([string]$Pattern, [int]$Tries = 100) {
    for ($i = 0; $i -lt $Tries; $i++) { if (Select-String -Path "$W\gui.log" -Pattern $Pattern -Quiet -ErrorAction SilentlyContinue) { return $true }; Start-Sleep -Milliseconds 200 }
    $false
}
function Last-Log([string]$Pattern) { (Select-String -Path "$W\gui.log" -Pattern $Pattern -ErrorAction SilentlyContinue | Select-Object -Last 1).Line }
function Count-Log([string]$Pattern) { @(Select-String -Path "$W\gui.log" -Pattern $Pattern -ErrorAction SilentlyContinue).Count }
function Restarted-Pid { $m = Select-String -Path "$W\gui.log" -Pattern 'started(?: again)? \(pid (\d+)\)' -ErrorAction SilentlyContinue | Select-Object -Last 1; if ($m) { [int]$m.Matches[0].Groups[1].Value } else { 0 } }
$script:Held = New-Object System.Collections.Generic.List[Diagnostics.Process]
$script:Windows = New-Object System.Collections.Generic.List[Diagnostics.Process]
function Hold-Ours([int]$Id, [switch]$Window) {
    if ($Id -le 0) { return $null }
    $kept = $script:Held | Where-Object { $_.Id -eq $Id } | Select-Object -First 1
    if ($kept) {
        if ($Window -and -not ($script:Windows | Where-Object { $_.Id -eq $Id })) { $script:Windows.Add($kept) }
        return $(if ($kept.HasExited) { $null } else { $kept })
    }
    $p = Hold-Process $Id
    if (-not $p) { return $null }
    $fn = ""; for ($i = 0; $i -lt 100 -and -not $p.HasExited; $i++) { try { $fn = "$($p.MainModule.FileName)" } catch {}; if ($fn) { break }; Start-Sleep -Milliseconds 20; $p.Refresh() }
    if ($fn.StartsWith("$W\", [StringComparison]::OrdinalIgnoreCase)) {
        $script:Held.Add($p)
        if ($Window) { $script:Windows.Add($p) }
        return $p
    }
    $p.Dispose()
    $null
}
function Take-Window([int]$Id) {
    $p = Hold-Ours $Id -Window
    if (-not $p) { return $false }
    $script:Gui = $p
    if ($script:Quiet) {
        for ($i = 0; $i -lt 60; $i++) { if (Has-Window $Id) { break }; Start-Sleep -Milliseconds 250 }
        Start-Sleep -Milliseconds 1500
        return (Has-Window $Id)
    }
    for ($i = 0; $i -lt 60; $i++) { Start-Sleep -Milliseconds 250; $script:Gui.Refresh(); if ($script:Gui.MainWindowHandle -ne 0) { break } }
    Start-Sleep -Milliseconds 1500
    Focus-Diag "window of pid $Id"
    $script:Gui.MainWindowHandle -ne 0
}
function Start-Window([string]$File, [string[]]$Program) {
    $al = @("--notifications", "false", "--cols", "90", "--rows", "20") + $Program
    $win = if ($script:Quiet) { Start-Quiet (@($File) + $al) $W } else { Start-Process -FilePath $File -ArgumentList $al -WorkingDirectory $W -PassThru }
    [void]$win.Handle
    $script:Held.Add($win)
    $script:Windows.Add($win)
    $script:Gui = $win
    [void](Take-Window $win.Id)
}
function Stop-Ours([int[]]$Ids, [switch]$Window) {
    $targets = foreach ($id in ($Ids | Sort-Object -Unique)) { Hold-Ours $id -Window:$Window }
    Stop-Held $targets
}
function Stop-Everything {
    Stop-Held $script:Windows
    Stop-Ours @(Select-String -Path "$W\gui.log" -Pattern 'started(?: again)? \(pid (\d+)\)' -ErrorAction SilentlyContinue | ForEach-Object { [int]$_.Matches[0].Groups[1].Value }) -Window
    Start-Sleep 1
    Stop-Ours @(Select-String -Path "$W\gui.log" -Pattern 'daemon (\d+) listening' -ErrorAction SilentlyContinue | ForEach-Object { [int]$_.Matches[0].Groups[1].Value })
    Start-Sleep 1
}
function Stop-Left {
    try { $left = @(Hold-Under $W) } catch { Bad "left running" "the processes could not be read: $($_.Exception.Message)"; return }
    if (-not $left.Count) { Ok "no program of the run folder still runs"; return }
    $logged = @(Select-String -Path "$W\gui.log" -Pattern '(?:started(?: again)? \(pid|daemon) (\d+)' -ErrorAction SilentlyContinue | ForEach-Object { [int]$_.Matches[0].Groups[1].Value })
    $said = foreach ($p in $left) {
        $from = (Get-CimInstance Win32_Process -Filter "ProcessId = $($p.Id)" -ErrorAction SilentlyContinue).ParentProcessId
        "$($p.ProcessName) $($p.Id) started $($p.StartTime.ToString('HH:mm:ss.fff')) by $from, its number in gui.log: $($logged -contains $p.Id), held before: $([bool]($script:Held | Where-Object { $_.Id -eq $p.Id }))"
    }
    Stop-Held $left
    $still = @(foreach ($p in $left) { if (-not $p.WaitForExit(5000)) { $p.Id } })
    Bad "left running" "$($said -join '; '); $(if ($still.Count) { "still there: $($still -join ' ')" } else { 'ended now' })"
    foreach ($p in $left) { $p.Dispose() }
}
function Remove-Run {
    $run = $env:HAETTY_RUN
    if ($env:HAETTY_KEEP_RUN -or (Get-HaettyFailed) -or -not $run -or $script:HaettyRunOwner -ne $run) { return }
    Assert-HaettyPath $run
    $gone = Remove-HaettyTree $run
    for ($i = 0; $i -lt 20 -and -not $gone; $i++) { Start-Sleep -Milliseconds 500; $gone = Remove-HaettyTree $run }
    if ($gone) { Ok "the run folder is removed" } else { Bad "run folder" "could not be removed: something still uses it" }
}
function Updates-Row([int]$N) { Palette "updates"; for ($i = 0; $i -lt $N; $i++) { Keys "{DOWN}" 300 } }
function Closing-Enter {
    if (-not $script:Quiet) { Keys "{ENTER}"; return }
    $id = $script:Gui.Id; $before = Count-Log "window .*: closing"
    $old = $script:QuietLimitMs; $script:QuietLimitMs = 1500
    try { Quiet-Keys $id "{ENTER}" 0 } catch {
        for ($i = 0; $i -lt 40 -and (Count-Log "window .*: closing") -le $before -and -not $script:Gui.HasExited; $i++) { Start-Sleep -Milliseconds 250 }
        if ((Count-Log "window .*: closing") -le $before -and -not $script:Gui.HasExited) { Bad "keys" "$_"; Stop-Gui; Total "aborted" -Stopped; exit 2 }
    } finally { $script:QuietLimitMs = $old }
}
function Install-Line([int]$Before) {
    for ($i = 0; $i -lt 300 -and (Count-Log "update install: ") -eq $Before; $i++) { Start-Sleep -Milliseconds 200 }
    Last-Log "update install: "
}

if (-not ('HaettyTestHold' -as [type])) {
    Add-Type -TypeDefinition @'
using System; using System.Runtime.InteropServices; using Microsoft.Win32.SafeHandles;
public static class HaettyTestHold {
  [DllImport("kernel32.dll", CharSet = CharSet.Unicode, SetLastError = true)]
  static extern SafeFileHandle CreateFileW(string path, uint access, uint share, IntPtr security, uint disposition, uint flags, IntPtr template);
  public static SafeFileHandle Junction(string path) { return CreateFileW(path, 1, 1, IntPtr.Zero, 3, 0x02200000, IntPtr.Zero); }
}
'@
}
function Beside { (@(Get-ChildItem -LiteralPath $OPT -Force | Where-Object { $_.Name -like "current?*" -or $_.Name -like ".*" }).Name | Sort-Object) -join " " }
function Start-Seed([string]$Version) {
    $psi = New-Object System.Diagnostics.ProcessStartInfo "$OPT\$Version\haetty.exe", "/d /c pause >nul"
    $psi.UseShellExecute = $false; $psi.CreateNoWindow = $true; $psi.RedirectStandardInput = $true
    $p = [System.Diagnostics.Process]::Start($psi)
    [void]$p.Handle
    $script:Held.Add($p)
    $script:Windows.Add($p)
    $p
}
function Refused-First-Rename {
    $hold = [HaettyTestHold]::Junction("$OPT\current")
    if ($hold.IsInvalid) { Bad "hold current" "not opened"; return $false }
    try {
        $n = Count-Log "update install: "
        Updates-Row 3; Keys "{ENTER}"
        $line = Install-Line $n
    } finally { $hold.Dispose() }
    if ($line -match "update install: not installed: ") { Ok "with current held by another program its first rename is refused, and the panel says not installed" } else { Bad "refused first rename" $line }
    if ((Active) -eq "0.90.0-aaaaaaaaaaaa" -and (Version-Of $LINK) -match "0\.90\.0 " -and -not (Beside)) { Ok "after that refusal current still starts 0.90.0, and nothing is left beside it" } else { Bad "after the refused first rename" "$(Active) beside: $(Beside)" }
    Keys "{ESC}"
    $line -match "update install: not installed: "
}

function Form-A {
    Start-Window $LINK @("cmd.exe", "/k")
    $first = $script:Gui
    if (Wait-Log "update check: 0.90.1 available") { Ok "the check found 0.90.1 (the window's own check, 1.5 s after the start)" } else { Bad "check" (Last-Log "update check"); return }
    $seed = Start-Seed $Seeds[0]
    [void](Refused-First-Rename)
    $n = Count-Log "update install: "
    Updates-Row 3; Keys "{ENTER}"
    $line = Install-Line $n
    if ($line -match "update install: 0\.90\.1-bbbbbbbbbbbb installed") { Ok "downloaded, verified, installed beside 0.90.0, by the window whose first try was refused" }
    else {
        Bad "install" $line; Keys "{ESC}"
        Write-Host "form (a) stops here: the install did not happen, so Restart now, Roll back and the watch are not run"
        return
    }
    if ((Active) -eq "0.90.1-bbbbbbbbbbbb" -and (Test-Path "$OPT\0.90.0-aaaaaaaaaaaa\haetty.exe")) { Ok "the junction points at 0.90.1; 0.90.0 stays" } else { Bad "junction" (Active) }
    if (-not $seed.HasExited -and (Files-Of $Seeds[0]) -eq $seedFiles) { Ok "an old version that still runs is left whole" } else { Bad "running old version" "ended: $($seed.HasExited), files: $(Files-Of $Seeds[0])" }
    if (-not (Test-Path "$OPT\$($Seeds[1])") -and (Test-Path "$OPT\$($Seeds[2])") -and (Test-Path "$OPT\$($Seeds[3])") -and -not (Beside)) { Ok "the other old version is gone, the newest two stay (update-keep 2)" } else { Bad "clean-up" "$((Get-ChildItem -LiteralPath $OPT -Force).Name -join ' ')" }
    Stop-Held @($seed)
    $nf = @(Get-ChildItem "$OPT\0.90.1-bbbbbbbbbbbb" -File -ErrorAction SilentlyContinue)
    if ($nf.Count -ge 2 -and -not ($nf | Where-Object { -not $_.IsReadOnly })) { Ok "the new folder's files are read-only: $(($nf.Name) -join ' ')" } else { Bad "read-only" (($nf | ForEach-Object { "$($_.Name)=$($_.IsReadOnly)" }) -join " ") }
    if ((Shortcut-Version) -match "0\.90\.1 \(commit bbbbbbbbbbbb") { Ok "the Start menu shortcut (through current) starts 0.90.1" } else { Bad "shortcut" (Shortcut-Version) }
    if (-not $first.HasExited) { Ok "installing changed nothing running (0.90.0's window still up)" } else { Bad "running" "window gone" }
    Keys "{ESC}"; Updates-Row 3; Keys "{ENTER}"; Closing-Enter
    [void]$first.WaitForExit(30000)
    if (Wait-Log "restart: .* started" 150) { Ok "Restart now: the window closed, the daemon ended, the new version started" } else { Bad "restart" (Last-Log "restart:"); return }
    $np = Restarted-Pid; Start-Sleep 3
    $v = Version-Of $LINK
    if ($v -match "0\.90\.1 \(commit bbbbbbbbbbbb") { Ok "0.90.1 runs: $v" } else { Bad "version" $v }
    if (@((Status).sessions).Count -ge 1) { Ok "the tab is back after the restart" } else { Bad "tabs" "no session in status --json" }
    Start-Sleep 21
    if (-not (Test-Path "$W\state\update\pending")) { Ok "the new version stayed up 20 s: confirmed" } else { Bad "confirm" (Get-Content "$W\state\update\pending" -Raw) }
    Release "0.90.2" $C $dying
    if (-not (Take-Window $np)) { Bad "restarted window" "pid $np has no window"; return }
    Updates-Row 1; Keys "{ENTER}"; Closing-Enter
    for ($i = 0; $i -lt 150 -and (Restarted-Pid) -eq $np; $i++) { Start-Sleep -Milliseconds 200 }
    if ((Active) -eq "0.90.0-aaaaaaaaaaaa") { Ok "Roll back: the junction points at 0.90.0 again" } else { Bad "rollback" (Active); return }
    $np = Restarted-Pid; Start-Sleep 3
    $v = Version-Of $LINK
    if ($v -match "0\.90\.0 \(commit aaaaaaaaaaaa") { Ok "0.90.0 runs again" } else { Bad "version after rollback" $v }
    if ((Shortcut-Version) -match "0\.90\.0 \(commit aaaaaaaaaaaa") { Ok "the Start menu shortcut starts 0.90.0 again" } else { Bad "shortcut after rollback" (Shortcut-Version) }
    if (-not (Take-Window $np)) { Bad "rolled-back window" "pid $np has no window"; return }
    if (Wait-Log "update check: 0.90.2 available" 100) { Ok "0.90.2 found" } else { Bad "check 0.90.2" (Last-Log "update check"); return }
    $n = Count-Log "update install: "
    Updates-Row 3; Keys "{ENTER}"
    $line = Install-Line $n
    if ($line -notmatch "update install: 0\.90\.2-cccccccccccc installed") { Bad "install 0.90.2" $line; Keys "{ESC}"; return }
    if (-not (Test-Path "$OPT\$($Seeds[0])") -and -not (Beside)) { Ok "the old version that has ended goes with the next install" } else { Bad "ended old version" "$((Get-ChildItem -LiteralPath $OPT -Force).Name -join ' ')" }
    Keys "{ESC}"; Updates-Row 3; Keys "{ENTER}"; Closing-Enter
    if (Wait-Log "restart: the new version ended" 250) { Ok "0.90.2 ended at its start: noticed within 20 s" } else { Bad "watch" (Last-Log "restart:") }
    for ($i = 0; $i -lt 100 -and (Active) -ne "0.90.0-aaaaaaaaaaaa"; $i++) { Start-Sleep -Milliseconds 200 }
    if ((Active) -eq "0.90.0-aaaaaaaaaaaa") { Ok "rolled back to 0.90.0 by itself" } else { Bad "auto rollback" (Active) }
    Start-Sleep 3
    $note = if (Test-Path "$W\state\update\note") { Get-Content "$W\state\update\note" -Raw } else { "" }
    if ($note -match "rolled back to 0\.90\.0" -or (Select-String -Path "$W\gui.log" -Pattern "the new version ended" -Quiet)) { Ok "the reason is kept for the panel" } else { Bad "note" "-" }
}
function Form-B {
    Release "0.90.1" $B $New
    Remove-Item -Recurse -Force "$W\state\update" -ErrorAction SilentlyContinue
    Copy-Item $Old "$W\single\haetty.exe"
    $script:Exe = "$W\single\haetty.exe"
    $checks = Count-Log "update check: 0.90.1 available"
    Start-Window $script:Exe @("cmd.exe", "/k")
    $win = $script:Gui
    for ($i = 0; $i -lt 100 -and (Count-Log "update check: 0.90.1 available") -eq $checks; $i++) { Start-Sleep -Milliseconds 200 }
    if ((Count-Log "update check: 0.90.1 available") -eq $checks) { Bad "(b) check" (Last-Log "update check"); return }
    $n = Count-Log "update install: "
    Updates-Row 3; Keys "{ENTER}"
    $line = Install-Line $n
    if ($line -match "update install: single installed") { Ok "(b) the single executable replaced while it runs" } else { Bad "(b) install" $line; Keys "{ESC}"; return }
    $v = Version-Of $script:Exe
    if ($v -match "bbbbbbbbbbbb") { Ok "(b) the file is 0.90.1: $v" } else { Bad "(b) version" $v }
    if (Test-Path "$W\single\haetty.exe.old") { Ok "(b) the running file was renamed to haetty.exe.old" } else { Bad "(b) old" "missing" }
    if (-not $win.HasExited) { Ok "(b) the window of the old file keeps running" } else { Bad "(b) running" "window gone" }
    Stop-Everything
    Start-Window $script:Exe @("cmd.exe", "/k")
    for ($i = 0; $i -lt 150 -and (Test-Path "$W\state\update\pending"); $i++) { Start-Sleep -Milliseconds 200 }
    $watched = -not (Test-Path "$W\state\update\pending")
    if ($watched -and (Test-Path "$W\single\haetty.exe.old")) { Ok "(b) the next start is the watched one: confirmed after 20 s, haetty.exe.old kept for a rollback until then" } else { Bad "(b) watched start" "confirmed: $watched; haetty.exe.old there: $(Test-Path "$W\single\haetty.exe.old")" }
    Stop-Everything
    Start-Window $script:Exe @("cmd.exe", "/k")
    Start-Sleep 2
    if (-not (Test-Path "$W\single\haetty.exe.old")) { Ok "(b) haetty.exe.old is gone at the start after the confirmed one" } else { Bad "(b) old kept" "still there" }
}
$whole = $false
try {
    $script:Exe = $LINK
    Form-A
    Stop-Everything
    Form-B
    $whole = $true
}
catch { Bad "script error" "$($_.InvocationInfo.ScriptName):$($_.InvocationInfo.ScriptLineNumber): $($_.Exception.Message)" }
finally {
    Stop-Everything
    Stop-Left
    Stop-Server
    foreach ($h in $script:Held) { try { $h.Dispose() } catch {} }
    if ($srvProc) { try { $srvProc.Dispose() } catch {} }
    if ((Real-State) -eq $real0) { Ok "the real install folder and Start menu are as before" } else { Bad "real" "changed" }
    Get-ChildItem $OPT -Recurse -File -Force -ErrorAction SilentlyContinue | ForEach-Object { $_.IsReadOnly = $false }
    if ($whole) { Remove-Run }
    Total $(if ($whole) { "update.ps1" } else { "update.ps1 (stopped before its end)" }) -Stopped:(-not $whole)
}
exit (Get-HaettyFailed)
