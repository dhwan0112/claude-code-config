param(
    [Parameter(Mandatory = $true)][ValidateSet("before", "after")][string]$Mode,
    [Parameter(Mandatory = $true)][string]$State,
    [int]$Failed = 0,
    [string]$StableRoot = "",
    [string]$Built = ""
)
$ErrorActionPreference = "Continue"
New-Item -ItemType Directory -Force $State | Out-Null
$base = if ($env:HAETTY_TEST_TMP) { $env:HAETTY_TEST_TMP } else { Join-Path $env:PUBLIC "haetty-test" }
if (-not $StableRoot) {
    if (-not $env:HAETTY_REAL_LOCALAPPDATA) { Write-Host "leftovers.ps1: refusing: neither -StableRoot nor HAETTY_REAL_LOCALAPPDATA (scripts\test-guard.ps1 sets it)"; exit 3 }
    $StableRoot = Join-Path $env:HAETTY_REAL_LOCALAPPDATA "Programs\haetty"
}
function Norm([string]$P) { if ($P) { [IO.Path]::GetFullPath($P).TrimEnd('\').ToLowerInvariant() } else { "" } }
function Inside([string]$P, [string]$Dir) { $p = Norm $P; $d = Norm $Dir; $p -and $d -and ($p -eq $d -or $p.StartsWith("$d\")) }
function All-Processes { @(Get-CimInstance Win32_Process -ErrorAction SilentlyContinue) }
function Stable-Lines {
    @(All-Processes | Where-Object { $_.ExecutablePath -and (Inside $_.ExecutablePath $StableRoot) } |
        ForEach-Object { "$($_.ProcessId) $($_.CreationDate.ToUniversalTime().ToString('o')) $($_.ExecutablePath)" } | Sort-Object)
}
function Folders { @(Get-ChildItem -LiteralPath $base -Directory -Filter "haetty-run.*" -ErrorAction SilentlyContinue | ForEach-Object { $_.FullName } | Sort-Object) }
function Plain([string]$Text) {
    $t = $Text
    foreach ($h in $env:HAETTY_REAL_HOME, $env:USERPROFILE) { if ($h) { $t = $t -replace [regex]::Escape($h), '%USERPROFILE%' } }
    foreach ($n in $env:USERNAME, $env:COMPUTERNAME) { if ($n) { $t = $t -replace "(?i)\b$([regex]::Escape($n))\b", '<name>' } }
    $t
}

if ($Mode -eq "before") {
    [IO.File]::WriteAllText("$State\start", [DateTime]::UtcNow.ToString('o'))
    [IO.File]::WriteAllText("$State\stable", ((Stable-Lines) -join "`n"))
    [IO.File]::WriteAllText("$State\folders", ((Folders) -join "`n"))
    [IO.File]::WriteAllText("$State\root", $StableRoot)
    exit 0
}

. (Join-Path $PSScriptRoot "count.ps1")
$missing = @("start", "stable", "folders", "root" | Where-Object { -not (Test-Path -LiteralPath "$State\$_") })
if ($missing.Count) {
    Bad "state" "no $($missing -join ', ') in $(Plain $State): the before half did not run or did not finish"
    Write-Host "TOTAL leftovers: $(Get-HaettyPassed) passed, $(Get-HaettyFailed) failed"
    exit 1
}
$start = [DateTime]::Parse([IO.File]::ReadAllText("$State\start"), $null, [Globalization.DateTimeStyles]::RoundtripKind)
$StableRoot = [IO.File]::ReadAllText("$State\root")
$roots = @($base) + @($Built -split ';' | Where-Object { $_ })
$left = @(foreach ($pr in All-Processes) {
        if ($pr.ProcessId -eq $PID -or -not $pr.CreationDate -or $pr.CreationDate.ToUniversalTime() -le $start) { continue }
        $cmd = "$($pr.CommandLine)"
        if ($cmd -like "*leftovers.ps1*") { continue }
        $hit = @($roots | Where-Object { $_ -and ((Inside $pr.ExecutablePath $_) -or $cmd.ToLowerInvariant().Contains((Norm $_))) })
        if ($hit.Count) { "$($pr.ProcessId) $($cmd.Substring(0, [Math]::Min(140, $cmd.Length)))" }
    })
if (-not $left.Count) { Ok "no process the tests started is still running" } else { Bad "left running" (Plain ($left -join '; ')) }
$before = @(Get-Content -LiteralPath "$State\stable" -ErrorAction SilentlyContinue | Where-Object { $_ })
$now = @(Stable-Lines)
if (($before -join "`n") -eq ($now -join "`n")) { Ok "the stable processes (under $(Plain $StableRoot)) have the same PIDs and start times ($($now.Count))" }
else { Bad "stable" (Plain "before: $($before -join '; ') after: $($now -join '; ')") }
$had = @(Get-Content -LiteralPath "$State\folders" -ErrorAction SilentlyContinue | Where-Object { $_ })
$new = @(Folders | Where-Object { $had -notcontains $_ })
if ($Failed -eq 0) {
    if (-not $new.Count) { Ok "the tests removed their folders" } else { Bad "folders left" (Plain ($new -join ' ')) }
} else {
    Write-Host "INFO $Failed script(s) failed: their run directories are kept ($($new.Count) new)"
}
Write-Host "TOTAL leftovers: $(Get-HaettyPassed) passed, $(Get-HaettyFailed) failed"
exit $(if ((Get-HaettyFailed) -eq 0) { 0 } else { 1 })
