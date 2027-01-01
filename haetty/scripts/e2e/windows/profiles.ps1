param([Parameter(Mandatory = $true)][string]$Exe)
$env:HAETTY_E2E_QUIET = "1"
. (Join-Path $PSScriptRoot "lib.ps1")
. (Join-Path $PSScriptRoot "kit.ps1")
$W = New-HaettyRun "profilesrun"
if (-not $W) { throw "profiles.ps1: no run folder (lib.ps1 failed)" }

function Leaf([string]$Path) { (Split-Path -Leaf $Path).ToLowerInvariant() }
function Tabs { @(Last | ForEach-Object { $f = $_ -split "`t"; [pscustomobject]@{ Program = (Leaf $f[2]); Args = (@($f[3] -split [string][char]0x1f | Where-Object { $_ }) -join " ") } }) }
function Tab-Text { (Tabs | ForEach-Object { "$($_.Program) $($_.Args)".Trim() }) -join " | " }
function Config([string]$Text) { [IO.File]::WriteAllText("$W\cfg\config", $Text) }
function Start-Default([string[]]$Extra = @()) {
    $al = @("--notifications", "false", "--cols", "100", "--rows", "26", "--restore-tabs", "false", "--start-folder", "launch") + (Engine-Args) + $Extra
    if ($script:Quiet) { $script:Gui = Start-Quiet (@($Exe) + $al) $W; Quiet-Up $script:Gui.Id; Start-Sleep 2; return }
    $script:Gui = Start-Process -FilePath $Exe -ArgumentList $al -WorkingDirectory $W -PassThru
    for ($i = 0; $i -lt 60; $i++) { Start-Sleep -Milliseconds 250; $script:Gui.Refresh(); if ($script:Gui.MainWindowHandle -ne 0) { break } }
    Start-Sleep 2
    Focus-Diag "window up"
}
function Finish { Stop-Gui; Start-Sleep 1 }
function Log-Lines([string]$Pattern) { (@(Select-String -Path "$W\gui.log" -Pattern $Pattern -ErrorAction SilentlyContinue | Select-Object -Last 3 | ForEach-Object { $_.Line }) -join " | ") }

function Wsl-Distributions {
    $wsl = Join-Path $env:SystemRoot "System32\wsl.exe"
    if (-not (Test-Path $wsl)) { return @() }
    $job = Start-Job -ScriptBlock {
        param($wsl)
        [Console]::OutputEncoding = [Text.Encoding]::Unicode
        @(& $wsl -l -q 2>$null)
    } -ArgumentList $wsl
    $done = Wait-Job $job -Timeout 8
    $lines = if ($done) { @(Receive-Job $job) } else { @() }
    Remove-Job $job -Force
    @($lines | ForEach-Object { ([string]$_ -replace "[\0\uFEFF]", "").Trim() } | Where-Object { $_ -and $_ -match '^[A-Za-z0-9._-]+$' -and $_ -notlike "docker-desktop*" })
}

function Expected-Profiles {
    $list = @()
    $list += [pscustomobject]@{ Name = "cmd"; Program = "cmd.exe"; Args = "" }
    $ps5 = Join-Path $env:SystemRoot "System32\WindowsPowerShell\v1.0\powershell.exe"
    if (Test-Path $ps5) { $list += [pscustomobject]@{ Name = "powershell"; Program = "powershell.exe"; Args = "-NoLogo" } }
    $pwsh = Get-Command pwsh.exe -ErrorAction SilentlyContinue
    if ($pwsh -or (Test-Path (Join-Path $env:ProgramFiles "PowerShell\7\pwsh.exe"))) { $list += [pscustomobject]@{ Name = "pwsh"; Program = "pwsh.exe"; Args = "-NoLogo" } }
    $git = @($env:ProgramFiles, $env:ProgramW6432, ${env:ProgramFiles(x86)}) | Where-Object { $_ } | ForEach-Object { Join-Path $_ "Git\bin\bash.exe" }
    $git += Join-Path $env:LocalAppData "Programs\Git\bin\bash.exe"
    if (@($git | Where-Object { Test-Path $_ }).Count) { $list += [pscustomobject]@{ Name = "git-bash"; Program = "bash.exe"; Args = "--login -i" } }
    foreach ($d in (Wsl-Distributions)) { $list += [pscustomobject]@{ Name = "wsl-$d"; Program = "wsl.exe"; Args = "-d $d" } }
    if (Test-Path "C:\msys64\usr\bin\bash.exe") { $list += [pscustomobject]@{ Name = "msys2"; Program = "bash.exe"; Args = "--login -i" } }
    if (Test-Path "C:\cygwin64\bin\bash.exe") { $list += [pscustomobject]@{ Name = "cygwin"; Program = "bash.exe"; Args = "--login -i" } }
    @($list | Select-Object -First 9)
}

try {
    $expected = @(Expected-Profiles)
    Write-Host "this PC should list: $(($expected | ForEach-Object { $_.Name }) -join ', ')"
    $sw = [Diagnostics.Stopwatch]::StartNew()
    [void](Wsl-Distributions)
    Write-Host "wsl.exe -l -q took $([int]$sw.ElapsedMilliseconds) ms"

    Config ""
    Start-Default
    [void](Wait-Until { (Tabs).Count -eq 1 } 10000)
    $clock = [Diagnostics.Stopwatch]::StartNew()
    $n = 1
    foreach ($e in $expected) {
        Keys "^+$n" 1500
        $t = @(Tabs)
        $want = "$($e.Program) $($e.Args)".Trim()
        $got = if ($t.Count -eq $n + 1) { "$($t[$n].Program) $($t[$n].Args)".Trim() } else { "no new tab: $(Tab-Text)" }
        if ($got -eq $want) { Ok "Ctrl+Shift+$n opens $($e.Name): $want" } else { Bad "Ctrl+Shift+$n ($($e.Name))" "want [$want] got [$got]" }
        $n++
    }
    Write-Host "all profile keys took $([int]$clock.ElapsedMilliseconds) ms"
    if ($n -le 9) {
        $before = @(Tabs).Count
        Keys "^+$n" 1200
        if (@(Tabs).Count -eq $before) { Ok "Ctrl+Shift+$n has no profile and opens nothing" } else { Bad "no profile" (Tab-Text) }
    }
    Finish

    Config "profile.fake.command = cmd.exe /k`nprofile-order = fake`n"
    Start-Default
    [void](Wait-Until { (Tabs).Count -eq 1 } 10000)
    Keys "^+1" 1500
    $t = @(Tabs)
    if ($t.Count -eq 2 -and $t[1].Program -eq "cmd.exe" -and $t[1].Args -eq "/k") { Ok "a written profile named in profile-order is Ctrl+Shift+1" } else { Bad "written profile" (Tab-Text) }
    Finish

    Config "profile.fake.command = cmd.exe /k`nnew-tab-program = fake`n"
    Start-Default
    [void](Wait-Until { (Tabs).Count -eq 1 } 10000)
    $t = @(Tabs)
    if ($t.Count -eq 1 -and $t[0].Program -eq "cmd.exe" -and $t[0].Args -eq "/k") { Ok "new-tab-program naming a profile opens its program and arguments" } else { Bad "named profile" (Tab-Text) }
    Finish

    Config "profile.cmd.hidden = true`n"
    Start-Default
    [void](Wait-Until { (Tabs).Count -eq 1 } 10000)
    Keys "^+1" 1500
    $t = @(Tabs)
    if ($expected.Count -ge 2 -and $t.Count -eq 2 -and $t[1].Program -ne "cmd.exe") { Ok "a hidden profile leaves the numbering: Ctrl+Shift+1 is the next one" } else { Bad "hidden" (Tab-Text) }
    Finish

    Config "profile.gone.command = $W\no\such\prog.exe -l`nprofile-order = gone`n"
    Start-Default
    [void](Wait-Until { (Tabs).Count -eq 1 } 10000)
    Keys "^+1" 1500
    $t = @(Tabs)
    if ($t.Count -eq 2 -and $t[1].Program -eq "powershell.exe") { Ok "a profile whose program is missing opens the default shell" } else { Bad "missing program" (Tab-Text) }
    if (Wait-Until { (Log-Count 'profile gone: ".*prog\.exe" is not a file') -ge 1 } 5000) { Ok "and the log says why" } else { Bad "missing log" (Log-Lines 'profile gone') }
    Finish
} catch { Script-Error $_ } finally { Stop-Gui }
Total "profiles (Windows)"
Complete-HaettyRun (Get-HaettyFailed)
exit (Get-HaettyFailed)
