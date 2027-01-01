param([Parameter(Mandatory = $true)][string]$Exe, [int]$Rows = 24, [int]$Tries = 6)
$env:HAETTY_E2E_QUIET = "1"
. (Join-Path $PSScriptRoot "lib.ps1")
. (Join-Path $PSScriptRoot "own.ps1")
$Exe = (Resolve-Path -LiteralPath $Exe).ProviderPath
$W = New-HaettyRun "startset" -NoDesktop
if (-not $W) { throw "startup-tabset.ps1: no run folder (lib.ps1 failed)" }
New-Item -ItemType Directory -Force "$W\work" | Out-Null
$Tabs = "$W\state\tabs"
$Utf8 = New-Object Text.UTF8Encoding $false
Add-Type -Namespace HaettyE2E -Name Halt -MemberDefinition '[DllImport("ntdll.dll")] public static extern int NtSuspendProcess(IntPtr h); [DllImport("ntdll.dll")] public static extern int NtResumeProcess(IntPtr h);'
Write-Host "INFO every window runs on the desktop $(Quiet-Desktop), never the one in use; no key or pointer input is sent"

function Row([string]$Mark, [string]$Cwd = "$W\work", [string]$Program = "cmd.exe") {
    (@($Mark, $Cwd, $Program, (@("/d", "/k", "rem", $Mark) -join [char]0x1f), "", "0", "", "", "", "", "") | ForEach-Object { $_ -replace '\\', '\\' }) -join "`t"
}
function Seed([string[]]$Lines) {
    Remove-Item -LiteralPath $Tabs -Recurse -Force -ErrorAction SilentlyContinue
    New-Item -ItemType Directory -Force $Tabs | Out-Null
    [IO.File]::WriteAllText("$Tabs\last.tsv", "# startup-tabset.ps1`n" + ($Lines -join "`n") + "`n", $Utf8)
    Remove-Item -LiteralPath "$W\gui.log" -Force -ErrorAction SilentlyContinue
}
function Marks([string]$Set) {
    @(Get-Content "$Tabs\$Set.tsv" -Encoding utf8 -ErrorAction SilentlyContinue | Where-Object { $_ -and -not $_.StartsWith("#") } | ForEach-Object { (($_ -split "`t")[3] -split [char]0x1f)[-1] })
}
function Log-Text {
    try {
        $s = New-Object IO.FileStream "$W\gui.log", ([IO.FileMode]::Open), ([IO.FileAccess]::Read), ([IO.FileShare]::ReadWrite -bor [IO.FileShare]::Delete)
        try { (New-Object IO.StreamReader $s).ReadToEnd() } finally { $s.Dispose() }
    } catch { "" }
}
function Start-Window { Start-Quiet @($Exe, "--cols", "90", "--rows", "20") "$W\work" }
function Wait-Opening([int]$Starts = 1, [int]$Ms = 20000) {
    $until = [DateTime]::UtcNow.AddMilliseconds($Ms)
    while ([DateTime]::UtcNow -lt $until) { if ([regex]::Matches((Log-Text), 'opening tabs at a ').Count -ge $Starts) { return $true }; Start-Sleep -Milliseconds 5 }
    $false
}
function Wait-Settled([int]$Starts = 1, [int]$Ms = 60000) {
    if (-not (Wait-Opening $Starts)) { Write-Host "DIAG start ${Starts} of this seed never logged that it opens its tabs"; return -1 }
    $until = [DateTime]::UtcNow.AddMilliseconds($Ms); $last = -1; $same = 0
    while ([DateTime]::UtcNow -lt $until) {
        Start-Sleep -Milliseconds 1000
        $n = @(Running).Count
        if ($n -eq $last -and $n -gt 0) { $same++ } else { $same = 0 }
        $last = $n
        if ($same -ge 3) { return $n }
    }
    $last
}
function End-Run {
    Stop-Gui
    $script:Gui = $null
}
function Wait-Log([string]$Pattern, [int]$Ms) {
    $until = [DateTime]::UtcNow.AddMilliseconds($Ms)
    while ([DateTime]::UtcNow -lt $until) { if ((Log-Text) -match $Pattern) { return $true }; Start-Sleep -Milliseconds 250 }
    $false
}
function Opened { ([regex]::Matches((Log-Text), 'tab \d+ = session ')).Count }
function Refused { ([regex]::Matches((Log-Text), 'tab set: "t\d+": ')).Count }
function End-Window {
    try { if ($script:Gui -and -not $script:Gui.HasExited) { $script:Gui.Kill() } } catch {}
    $script:Gui = $null
    Start-Sleep -Milliseconds 500
}

$all = @(1..$Rows | ForEach-Object { "t$_" })
$want = $all -join ","
$k = -1; $delay = 120
for ($try = 1; $try -le $Tries; $try++) {
    Seed @($all | ForEach-Object { Row $_ })
    $script:Gui = Start-Window
    if (-not (Wait-Opening)) { Write-Host "DIAG try ${try}: the window never logged that it opens its tabs"; End-Run; continue }
    Start-Sleep -Milliseconds $delay
    try { if (-not $script:Gui.HasExited) { $script:Gui.Kill() } } catch {}
    Start-Sleep -Milliseconds 500
    $k = @(Running).Count
    Write-Host "INFO try ${try}: the window was ended $delay ms after it began to open its tabs; $k of $Rows sessions run"
    if ($k -ge 1 -and $k -lt $Rows) { break }
    $delay = if ($k -lt 1) { $delay * 2 } else { [Math]::Max(10, [int]($delay / 3)) }
    End-Run
    $k = -1
}
if ($k -lt 1) {
    Bad "a start cut short" "not measured: in $Tries tries the window never ended with some but not all of its $Rows tabs open"
} else {
    $got = (Marks "last") -join ","
    if ($got -eq $want) { Ok "a start ended after $k of $Rows tabs leaves the tab set whole" } else { Bad "a start cut short" "the tab set holds $(@(Marks 'last').Count) of $Rows rows after a start that was ended at tab $k ($got)" }
    $script:Gui = Start-Window
    $n = Wait-Settled 2
    if ($n -eq $Rows) { Ok "the next start ends with $Rows sessions: the $k left running came back, the rest opened once" } else { Bad "the next start" "$n sessions run, not $Rows (the start before it had opened $k)" }
    $got = (Marks "previous") -join ","
    if ($got -eq $want) { Ok "the set of the start before, as that start found it, is whole in previous" } else { Bad "previous" "previous holds $(@(Marks 'previous').Count) of $Rows rows ($got)" }
    $got = (Marks "last") -join ","
    if ($got -eq $want) { Ok "the finished start saved all $Rows rows" } else { Bad "the finished start" "the tab set holds $(@(Marks 'last').Count) of $Rows rows ($got)" }
    End-Run
}

$k = -1; $delay = 150; $daemon = $null
for ($try = 1; $try -le $Tries; $try++) {
    Seed @($all | ForEach-Object { Row $_ })
    $script:Gui = Start-Window
    if (-not (Wait-Opening)) { Write-Host "DIAG try ${try}: the window never logged that it opens its tabs"; End-Run; continue }
    $daemon = if ((Log-Text) -match 'daemon (\d+) listening on ') { Hold-Process ([int]$Matches[1]) -Path $Exe }
    if (-not $daemon) { Write-Host "DIAG try ${try}: the log names no daemon that this run started"; End-Run; continue }
    Start-Sleep -Milliseconds $delay
    try { $daemon.Kill() } catch {}
    Start-Sleep -Milliseconds 2500
    $k = ([regex]::Matches((Log-Text), 'tab \d+ = session ')).Count
    Write-Host "INFO try ${try}: the daemon was ended $delay ms after the window began to open its tabs; $k of $Rows tabs had opened"
    if ($k -ge 1 -and $k -lt $Rows) { break }
    $delay = if ($k -lt 1) { $delay * 2 } else { [Math]::Max(10, [int]($delay / 3)) }
    End-Window
    $k = -1
}
if ($k -lt 1) {
    Bad "a daemon lost during a start" "not measured: in $Tries tries the daemon never ended with some but not all of the $Rows tabs open"
} else {
    $got = (Marks "last") -join ","
    if ($got -eq $want) { Ok "a daemon lost after $k of $Rows tabs leaves the tab set whole" } else { Bad "a daemon lost during a start" "the tab set holds $(@(Marks 'last').Count) of $Rows rows after the daemon ended at tab $k ($got)" }
    $got = (Marks "closed") -join ","
    if ($got -eq "") { Ok "no row went to the closed tabs for a daemon that was lost" } else { Bad "closed tabs" "the closed tabs hold '$got' after the daemon was lost" }
    if ($script:Gui -and -not $script:Gui.HasExited) { Ok "the window stays" } else { Bad "window" "the window closed with the daemon" }
    End-Window
    $script:Gui = Start-Window
    $n = Wait-Settled 2
    $got = (Marks "last") -join ","
    if ($n -eq $Rows -and $got -eq $want) { Ok "the next start, with a new daemon, opens all $Rows rows" } else { Bad "the start after a lost daemon" "$n sessions run; the tab set holds $(@(Marks 'last').Count) of $Rows rows" }
    End-Run
}

$few = @(1..6 | ForEach-Object { "t$_" })
$k = -1; $delay = 60; $daemon = $null
for ($try = 1; $try -le $Tries; $try++) {
    Seed @($few | ForEach-Object { Row $_ })
    $script:Gui = Start-Window
    if (-not (Wait-Opening)) { Write-Host "DIAG try ${try}: the window never logged that it opens its tabs"; End-Run; continue }
    $daemon = if ((Log-Text) -match 'daemon (\d+) listening on ') { Hold-Process ([int]$Matches[1]) -Path $Exe }
    if (-not $daemon) { Write-Host "DIAG try ${try}: the log names no daemon that this run started"; End-Run; continue }
    Start-Sleep -Milliseconds $delay
    [void][HaettyE2E.Halt]::NtSuspendProcess($daemon.Handle)
    try {
        $until = [DateTime]::UtcNow.AddSeconds(150)
        while ([DateTime]::UtcNow -lt $until -and ((Opened) + (Refused)) -lt $few.Count) { Start-Sleep -Milliseconds 500 }
        $k = Opened
        Write-Host "INFO try ${try}: the daemon was halted $delay ms after the window began to open its tabs; $k of $($few.Count) tabs had opened, $(Refused) got no answer"
        if ($k -ge 1 -and $k -lt $few.Count -and ($k + (Refused)) -eq $few.Count) {
            Start-Sleep -Seconds 8
            $got = (Marks "last") -join ","
            if ($got -eq ($few -join ",")) { Ok "a daemon that stops answering after $k of $($few.Count) tabs leaves the tab set whole" } else { Bad "a daemon that stops answering" "the tab set holds '$got' while the daemon is silent" }
            if ((Marks "closed").Count -eq 0) { Ok "no row goes to the closed tabs while the daemon is silent" } else { Bad "closed tabs" "the closed tabs hold '$((Marks 'closed') -join ',')' while the daemon is silent" }
        }
    } catch {
        Bad "a daemon that stops answering" "the checks ended with an error: $_"
    } finally {
        [void][HaettyE2E.Halt]::NtResumeProcess($daemon.Handle)
    }
    if ($k -ge 1 -and $k -lt $few.Count -and ($k + (Refused)) -eq $few.Count) { break }
    $delay = if ($k -lt 1) { $delay * 2 } else { [Math]::Max(10, [int]($delay / 3)) }
    End-Run
    $k = -1
}
if ($k -lt 1) {
    Bad "a daemon that stops answering" "not measured: in $Tries tries the daemon was never halted with some but not all of the $($few.Count) tabs open"
} else {
    if (Wait-Log 'this window.s start has ended' 30000) { Ok "the start ends once the daemon answers again" } else { Bad "the daemon answers again" "no log line says that the start ended after the daemon went on" }
    $last = @(Marks "last"); $closed = @(Marks "closed")
    $both = @($last + $closed | Sort-Object) -join ","
    if ($last.Count -eq $k -and $both -eq (@($few | Sort-Object) -join ",")) { Ok "then the $k tabs that opened are the set and the other $($few.Count - $k) rows are in the closed tabs: no row is in no file" } else { Bad "after the daemon went on" "the tab set holds '$($last -join ',')', the closed tabs '$($closed -join ',')'" }
    Write-Host "INFO after the daemon went on: $(@(Running).Count) sessions run for $k tabs (a request the window gave up on may still have been carried out)"
    End-Run
}

Seed @((Row "ok1"), (Row "gone" "$W\no-such-folder"), (Row "noprog" "$W\work" "$W\bin\no-such-program.exe"), (Row "ok2"))
$script:Gui = Start-Window
$n = Wait-Settled
$got = (Marks "last") -join ","
if ($n -eq 2 -and $got -eq "ok1,ok2") { Ok "rows that cannot open leave the set once the start is done; the others run" } else { Bad "rows that cannot open" "$n sessions run; the tab set holds '$got', not 'ok1,ok2'" }
$got = (Marks "closed") -join ","
if ($got -eq "gone,noprog") { Ok "the rows that did not open are kept in the closed tabs, the first on top" } else { Bad "closed tabs" "the closed tabs hold '$got', not 'gone,noprog'" }
if ((Log-Text) -match '2 tab\(s\) did not open; 2 kept in the closed tabs') { Ok "the log says how many tabs did not open" } else { Bad "log" "no line says that 2 tabs did not open" }
End-Run

$four = "ok1,gone,noprog,ok2"
Seed @((Row "ok1"), (Row "gone" "$W\no-such-folder"), (Row "noprog" "$W\work" "$W\bin\no-such-program.exe"), (Row "ok2"))
New-Item -ItemType Directory -Force "$Tabs\closed.tsv" | Out-Null
$script:Gui = Start-Window
$n = Wait-Settled
Start-Sleep -Seconds 2
$got = (Marks "last") -join ","
if ($n -eq 2 -and $got -eq $four) { Ok "while the closed tabs cannot be written the tab set is not saved: the rows that did not open are still in it" } else { Bad "closed tabs that cannot be written" "$n sessions run; the tab set holds '$got', not '$four'" }
Remove-Item -LiteralPath "$Tabs\closed.tsv" -Recurse -Force
if (Wait-Log 'this window.s start has ended' 30000) { Ok "the start ends once the closed tabs can be written" } else { Bad "closed tabs writable again" "no log line says that the start ended" }
Start-Sleep -Milliseconds 500
$got = "$((Marks 'last') -join ',')|$((Marks 'closed') -join ',')"
if ($got -eq "ok1,ok2|gone,noprog") { Ok "then the two rows are in the closed tabs and the set holds the other two" } else { Bad "after the closed tabs were written" "the tab set and the closed tabs hold '$got', not 'ok1,ok2|gone,noprog'" }
End-Run

Seed @((Row "ok1"), (Row "gone" "$W\no-such-folder"), (Row "noprog" "$W\work" "$W\bin\no-such-program.exe"), (Row "ok2"))
New-Item -ItemType Directory -Force "$Tabs\closed.tsv" | Out-Null
$script:Gui = Start-Window
$n = Wait-Settled
$again = Wait-Log '(?s)row\(s\) not written.*row\(s\) not written' 25000
Remove-Item -LiteralPath "$Tabs\closed.tsv" -Recurse -Force
$script:QuietVk["f4"] = 0x73
$sent = try { Quiet-Chord $script:Gui.Id "alt+f4"; "" } catch { "$_" }
$gone = $script:Gui.WaitForExit(10000)
$got = "$((Marks 'last') -join ',')|$((Marks 'closed') -join ',')"
if (-not $again -or -not $gone) { Bad "a window closed before its start had ended" "not measured: the window tried a second time $again, closed $gone ($sent); the files hold '$got'" }
elseif ($got -eq "ok1,ok2|gone,noprog") { Ok "a window that is closed before its start had ended ends it first: the two rows are in the closed tabs, the set holds the other two" }
else { Bad "a window closed before its start had ended" "the tab set and the closed tabs hold '$got', not 'ok1,ok2|gone,noprog'" }
End-Run

$old = @("ok1", "gone", "noprog", "ok2")
Seed @((Row "ok1"), (Row "gone" "$W\no-such-folder"), (Row "noprog" "$W\work" "$W\bin\no-such-program.exe"), (Row "ok2"))
New-Item -ItemType Directory -Force "$Tabs\closed.tsv" | Out-Null
$script:Gui = Start-Window
$n = Wait-Settled
$again = Wait-Log '(?s)row\(s\) not written.*row\(s\) not written' 25000
Remove-Item -LiteralPath "$Tabs\closed.tsv" -Recurse -Force
for ($i = 0; $i -lt 8 -and -not $script:Gui.HasExited; $i++) { try { Quiet-Keys $script:Gui.Id "^+w" 0 } catch {}; [void]$script:Gui.WaitForExit(1500) }
$gone = $script:Gui.WaitForExit(10000)
$last = @(Marks "last" | Where-Object { $old -contains $_ }); $closed = @(Marks "closed")
if (-not $again -or -not $gone) { Bad "a window that ends with its last tab" "not measured: the window tried a second time $again, ended $gone; the tab set holds '$($last -join ',')'" }
elseif ($last.Count -eq 0 -and $closed -contains "gone" -and $closed -contains "noprog") { Ok "a window that ends with its last tab ends its start first: no row of the old set stays in it, and the two that did not open are in the closed tabs" }
else { Bad "a window that ends with its last tab" "the tab set still holds '$($last -join ',')'; the closed tabs hold '$($closed -join ',')'" }
if ($gone) {
    $script:Gui = Start-Window
    $n = Wait-Settled 2
    $last = @(Marks "last" | Where-Object { $old -contains $_ })
    if ($n -eq 1 -and $last.Count -eq 0) { Ok "the start after it opens one new tab and none of the rows of the old set" } else { Bad "the start after a window that ended with its last tab" "$n sessions run; the tab set holds '$($last -join ',')' of the old rows" }
}
End-Run

$asked = 0; $n = -1; $measured = $false
for ($try = 1; $try -le 3 -and -not $measured; $try++) {
    Seed @($few | ForEach-Object { Row $_ })
    $script:Gui = Start-Window
    $n = Wait-Settled
    $daemon = if ((Log-Text) -match 'daemon (\d+) listening on ') { Hold-Process ([int]$Matches[1]) -Path $Exe }
    End-Window
    if ($n -ne $few.Count -or -not $daemon) { Write-Host "DIAG try ${try}: $n sessions after the first start, daemon known $([bool]$daemon)"; End-Run; continue }
    $clients = ([regex]::Matches((Log-Text), '\(gui\) connected as ')).Count
    $script:Gui = Start-Window
    $halted = $false
    $until = [DateTime]::UtcNow.AddSeconds(15)
    while ([DateTime]::UtcNow -lt $until -and -not $halted) {
        if (([regex]::Matches((Log-Text), '\(gui\) connected as ')).Count -gt $clients) { [void][HaettyE2E.Halt]::NtSuspendProcess($daemon.Handle); $halted = $true }
    }
    try {
        if ($halted -and (Wait-Opening 2 30000)) { [void](Wait-Log 'the daemon gave no list of its sessions' 8000) }
    } finally {
        [void][HaettyE2E.Halt]::NtResumeProcess($daemon.Handle)
    }
    $n = Wait-Settled 2
    $asked = ([regex]::Matches((Log-Text), 'the daemon gave no list of its sessions')).Count
    Write-Host "INFO try ${try}: the daemon was halted as the second window connected ($halted); the window logged $asked session list(s) that did not come; $n sessions run for $($few.Count) rows"
    $measured = $asked -ge 1 -or $n -ne $few.Count
    if (-not $measured) { End-Run }
}
$got = (Marks "last") -join ","
$shown = if ($measured) { @(Running | Where-Object { "$($_.attached)" -eq "1" }).Count } else { -1 }
if (-not $measured) { Bad "a first session list that does not come" "not measured: in 3 tries the daemon was never silent when the window asked for its sessions" }
elseif ($asked -eq 1 -and $n -eq $few.Count -and $shown -eq $few.Count -and $got -eq ($few -join ",")) { Ok "a first session list that did not come is asked for once more: the window shows the $n running sessions and no row opens twice" }
else { Bad "a first session list that does not come" "$n sessions run for $($few.Count) rows, the window shows $shown; the window logged $asked list(s) that did not come; the tab set holds '$got'" }
End-Run

$two = $false; $exited = $false; $row = @()
for ($try = 1; $try -le 3 -and -not $two; $try++) {
    Seed @($few | ForEach-Object { Row $_ })
    $script:Gui = Start-Window
    $n = Wait-Settled
    $daemon = if ((Log-Text) -match 'daemon (\d+) listening on ') { Hold-Process ([int]$Matches[1]) -Path $Exe }
    End-Window
    if ($n -ne $few.Count -or -not $daemon) { Write-Host "DIAG try ${try}: $n sessions after the first start, daemon known $([bool]$daemon)"; End-Run; continue }
    $clients = ([regex]::Matches((Log-Text), '\(gui\) connected as ')).Count
    $script:Gui = Start-Window
    $halted = $false
    $until = [DateTime]::UtcNow.AddSeconds(15)
    while ([DateTime]::UtcNow -lt $until -and -not $halted) {
        if (([regex]::Matches((Log-Text), '\(gui\) connected as ')).Count -gt $clients) { [void][HaettyE2E.Halt]::NtSuspendProcess($daemon.Handle); $halted = $true }
    }
    try {
        if ($halted -and (Wait-Opening 2 30000)) {
            $two = Wait-Log '(?s)the daemon gave no list of its sessions.*the daemon gave no list of its sessions' 20000
            $exited = $script:Gui.WaitForExit(45000)
        }
    } finally {
        [void][HaettyE2E.Halt]::NtResumeProcess($daemon.Handle)
    }
    Write-Host "INFO try ${try}: the daemon was halted as the second window connected ($halted) and stayed silent; two session lists did not come: $two; the window ended: $exited"
    if (-not $two) { End-Run }
}
if (-not $two) { Bad "a start without a session list" "not measured: in 3 tries the daemon was never silent for both of the window's requests" }
else {
    $row = @(Get-Content "$Tabs\last\windows.tsv" -Encoding utf8 -ErrorAction SilentlyContinue | Where-Object { $_ -and -not $_.StartsWith("#") } | ForEach-Object { , ($_ -split "`t") } | Where-Object { $_[1] -eq "$($script:Gui.Id)" })
    $got = (Marks "last") -join ","
    $mark = if ($row.Count -eq 1) { "closed $($row[0][11]), ended $($row[0][12])" } else { "$($row.Count) rows of this window" }
    if ($exited -and $got -eq ($few -join ",") -and $mark -eq "closed 0, ended 1") { Ok "a start without a session list opens nothing and ends: the tab set is whole and the window's row is marked as ended, not as closed by the person" }
    else { Bad "a start without a session list" "the window ended: $exited; its row: $mark; the tab set holds '$got'" }
    $script:Gui = Start-Window
    $n = Wait-Settled 3
    $shown = @(Running | Where-Object { "$($_.attached)" -eq "1" }).Count
    $got = (Marks "last") -join ","
    if ($n -eq $few.Count -and $shown -eq $few.Count -and $got -eq ($few -join ",")) { Ok "the start after it shows the $n sessions, none twice, and the tab set is whole" } else { Bad "the start after one without a session list" "$n sessions run for $($few.Count) rows, the window shows $shown; the tab set holds '$got'" }
    End-Run
}
Total "startup-tabset (Windows)"
exit (Get-HaettyFailed)
