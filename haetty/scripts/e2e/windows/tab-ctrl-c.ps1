param([Parameter(Mandatory)][string]$Exe)
$ErrorActionPreference = "Continue"
$env:HAETTY_E2E_QUIET = "1"
. (Join-Path $PSScriptRoot "lib.ps1")
. (Join-Path $PSScriptRoot "own.ps1")

$W = New-HaettyRun "tabctrlc" -NoDesktop
if (-not $W) { throw "tab-ctrl-c.ps1: no run folder" }
$W = (Get-Item -LiteralPath $W).FullName
foreach ($d in "app", "home", "local", "roaming") { New-Item -ItemType Directory -Force "$W\$d" | Out-Null }
$from = Split-Path (Resolve-Path -LiteralPath $Exe).ProviderPath
Copy-Item -LiteralPath "$from\haetty.exe" "$W\app\haetty.exe" -ErrorAction Stop
Copy-Item -LiteralPath "$from\haetty-headless.exe" "$W\app\haetty-headless.exe" -ErrorAction Stop
$Exe = "$W\app\haetty.exe"
Get-ChildItem env: | Where-Object { $_.Name -match '^HAETTY_(SESSION_ID|PROXY_DIR|PROXIED|COORDINATOR|CONSOLE_INPUT|WINDOW|ATTACH)$' } | ForEach-Object { Remove-Item -LiteralPath "env:$($_.Name)" }
$env:LOCALAPPDATA = "$W\local"; $env:APPDATA = "$W\roaming"
Set-HaettyClaudeGuard
Add-Type -Namespace TabCtrlC -Name Native -MemberDefinition '[DllImport("kernel32.dll")] public static extern bool SetConsoleCtrlHandler(IntPtr h, bool add);'
[void][TabCtrlC.Native]::SetConsoleCtrlHandler([IntPtr]::Zero, $false)

function Wait-For([scriptblock]$Cond, [int]$Seconds = 15) {
    $end = (Get-Date).AddSeconds($Seconds)
    while ((Get-Date) -lt $end) { if (& $Cond) { return $true }; Start-Sleep -Milliseconds 200 }
    [bool](& $Cond)
}
function Ids { @((Status).sessions | ForEach-Object { $_.id }) }
function Started([int]$Count) {
    Keys "ping -n $Count 127.0.0.1{ENTER}" 300
    $script:Row = $null
    [void](Wait-For { $script:Row = @(Get-CimInstance Win32_Process -Filter "Name='PING.EXE'" | Where-Object { "$($_.CommandLine)" -match "-n $Count " })[0]; [bool]$script:Row })
    Start-Sleep 2
    if ($script:Row) { Hold-Process $script:Row.ProcessId }
}
$held = @()
try {
    [IO.File]::WriteAllText("$W\cfg\config", "restore-tabs = false`nsidebar = hide`n")
    Start-Gui "cmd.exe" @("/d") "$W\home" @("--cols", "110", "--rows", "28", "--new-tab-program", "cmd.exe")
    $daemon = [int](Status).daemon_pid
    $base = 40000 + ($PID % 10000)
    $keeps = Started $base; $held += $keeps
    if ($keeps) { Ok "a first tab runs a ping that is left alone" } else { Bad "first tab" "no ping started" }
    $had = (Ids).Count
    Keys "^+t" 1500
    if (Wait-For { (Ids).Count -eq $had + 1 }) { Ok "a second tab" } else { Bad "second tab" "not opened" }
    $n = 0
    foreach ($shell in "", "powershell.exe -NoLogo -NoProfile") {
        $n++; $name = if ($shell) { "Windows PowerShell" } else { "cmd" }
        if ($shell) { Keys "$shell{ENTER}" 4000 }
        $ping = Started ($base + $n); $held += $ping
        if (-not $ping) { Bad "$name" "no ping started"; continue }
        Keys "^c" 500
        if (Wait-For { $ping.HasExited } 8) { Ok "${name}: Ctrl+C ends a ping" } else { Bad "${name}: Ctrl+C" "the ping runs on"; Stop-Held $ping; Start-Sleep 1 }
    }
    if ($keeps -and -not $keeps.HasExited) { Ok "the first tab's ping runs on" } else { Bad "first tab" "its ping ended with the other tab's Ctrl+C" }
    if ([int](Status).daemon_pid -eq $daemon -and (Ids).Count -eq $had + 1) { Ok "the daemon and both tabs are still there" } else { Bad "daemon" "another daemon, or a tab is gone" }
} catch {
    Bad "script error" "$($_.InvocationInfo.ScriptLineNumber): $($_.Exception.Message)"
} finally {
    $dp = 0; try { $dp = [int](Status).daemon_pid } catch {}
    $dh = if ($dp) { Hold-Process $dp }
    if ($script:Gui) { Stop-HeldTree $script:Gui }
    if ($dh) { Stop-HeldTree $dh }
    Stop-Held $held
    $left = { @(Get-CimInstance Win32_Process | Where-Object { "$($_.ExecutablePath)".StartsWith($W, [StringComparison]::OrdinalIgnoreCase) }).Count + @($held | Where-Object { $_ -and -not $_.HasExited }).Count }
    if (Wait-For { (& $left) -eq 0 } 10) { Ok "no program of this run is left" } else { Bad "left" "$(& $left) programs" }
}
Total "tabctrlc (Windows)"
exit (Get-HaettyFailed)
