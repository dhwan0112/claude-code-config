# Test isolation for PowerShell scripts. Dot-source it, then
#
#   Initialize-HaettyGuard -Name HAETTY_TEST_TMP   # the NAME of the environment variable holding the base
#   Assert-HaettyPath $path                        # before writing or removing $path
#   Set-HaettyClaudeGuard                          # no claude outside the run directory on PATH; markers removed
#   Complete-HaettyRun $rc                         # at the end: the run directory goes when $rc is 0
#
# Complete-HaettyRun removes the run directory (read-only files included) when the script ends well and is the one
# that made it; a failed run keeps it and says where; HAETTY_KEEP_RUN=1 keeps every run. Set-HaettyClaudeGuard
# drops every PATH folder outside the run directory that holds a claude (claude.exe, .cmd, .bat, .ps1 or npm's
# extensionless file), removes CLAUDECODE, CLAUDE_CODE_* and CLAUDE_*SESSION*, and throws when a claude outside the
# run directory is still found. Same rules: scripts/test-guard.sh (haetty_guard_claude, the exit trap).
#
# Initialize-HaettyGuard throws when the variable is unset, empty or not a
# fully qualified path (a relative base, or `C:foo`, lands in the current
# folder), or when
# the base is, or is inside, the real %USERPROFILE%, ~\.config, ~\.local,
# ~\.claude, %APPDATA% or %LOCALAPPDATA% (so %TEMP% is refused: use e.g.
# $env:PUBLIC\haetty-test). It creates the run directory $env:HAETTY_RUN
# (base\haetty-run.<random>). Assert-HaettyPath throws for every path
# outside it. Same rules: crates/haetty-testkit, scripts/test-guard.sh.

# The real directories, taken once — before a test points USERPROFILE, HOME,
# APPDATA or LOCALAPPDATA into its run directory — and exported, so that
# nested scripts (child processes) protect the same real ones.
if (-not $env:HAETTY_REAL_HOME) { $env:HAETTY_REAL_HOME = $env:USERPROFILE }
if ($null -eq $env:HAETTY_REAL_APPDATA) { $env:HAETTY_REAL_APPDATA = "$env:APPDATA" }
if ($null -eq $env:HAETTY_REAL_LOCALAPPDATA) { $env:HAETTY_REAL_LOCALAPPDATA = "$env:LOCALAPPDATA" }
if ($null -eq $env:HAETTY_REAL_HOMEVAR) { $env:HAETTY_REAL_HOMEVAR = "$env:HOME" }

function Get-HaettyNormPath([string]$p) {
    if (-not $p) { return "" }
    [System.IO.Path]::GetFullPath($p).TrimEnd('\', '/').ToLowerInvariant()
}

function Get-HaettyProtected {
    $h = $env:HAETTY_REAL_HOME
    @($h, "$h\.config", "$h\.local", "$h\.claude", $env:HAETTY_REAL_APPDATA, $env:HAETTY_REAL_LOCALAPPDATA, $env:HAETTY_REAL_HOMEVAR) |
        Where-Object { $_ } | ForEach-Object { Get-HaettyNormPath $_ }
}

function Test-HaettyInside([string]$path, [string]$dir) {
    $p = Get-HaettyNormPath $path; $d = Get-HaettyNormPath $dir
    ($p -eq $d) -or $p.StartsWith($d + '\')
}

# A drive-qualified (C:\...) or UNC (\\server\share) path. Not [IO.Path]::
# IsPathFullyQualified: Windows PowerShell 5.1 (.NET Framework) lacks it, and
# there the failed call let a relative base through (stage S4).
function Test-HaettyAbsolute([string]$p) {
    ($p -match '^[A-Za-z]:[\\/]') -or ($p -match '^[\\/]{2}[^\\/]')
}

function Initialize-HaettyGuard([string]$Name) {
    $base = [Environment]::GetEnvironmentVariable($Name)
    if (-not $base) { throw "test-guard: refusing: `$env:$Name is unset or empty" }
    if (-not (Test-HaettyAbsolute $base)) { throw "test-guard: refusing: `$env:$Name=$base is not an absolute path" }
    foreach ($d in Get-HaettyProtected) {
        if (Test-HaettyInside $base $d) { throw "test-guard: refusing: `$env:$Name=$base is (inside) the real $d" }
    }
    # Nested scripts share the run directory of the outer one.
    if ($env:HAETTY_RUN -and (Test-Path $env:HAETTY_RUN) -and (Test-HaettyInside $env:HAETTY_RUN $base) -and
        ((Get-HaettyNormPath $env:HAETTY_RUN) -ne (Get-HaettyNormPath $base))) { return $env:HAETTY_RUN }
    New-Item -ItemType Directory -Force $base | Out-Null
    $run = Join-Path $base ("haetty-run." + [IO.Path]::GetRandomFileName().Replace('.', ''))
    New-Item -ItemType Directory $run | Out-Null
    $env:HAETTY_RUN = $run
    $script:HaettyRunOwner = $run
    $run
}

function Complete-HaettyRun([int]$Rc) {
    $run = $env:HAETTY_RUN
    if (-not $run -or -not (Test-Path -LiteralPath $run) -or $script:HaettyRunOwner -ne $run) { return }
    if ($Rc -eq 0 -and -not $env:HAETTY_KEEP_RUN) {
        Assert-HaettyPath $run
        Get-ChildItem -LiteralPath $run -Recurse -Force -ErrorAction SilentlyContinue |
            Where-Object { -not $_.PSIsContainer -and $_.IsReadOnly } | ForEach-Object { $_.IsReadOnly = $false }
        Remove-Item -LiteralPath $run -Recurse -Force -ErrorAction SilentlyContinue
        if (Test-Path -LiteralPath $run) { [Console]::Error.WriteLine("test-guard: could not remove $run") }
    } else {
        [Console]::Error.WriteLine("test-guard: kept $run (exit $Rc)")
    }
}

function Test-HaettyClaudeIn([string]$Dir) {
    foreach ($n in "claude", "claude.exe", "claude.cmd", "claude.bat", "claude.ps1", "claude.com") {
        if (Test-Path -LiteralPath (Join-Path $Dir $n) -PathType Leaf) { return $true }
    }
    $false
}

function Set-HaettyClaudeGuard {
    if (-not $env:HAETTY_RUN) { throw "test-guard: refusing: Initialize-HaettyGuard was not called" }
    foreach ($v in @(Get-ChildItem env: | Where-Object { $_.Name -eq 'CLAUDECODE' -or $_.Name -like 'CLAUDE_CODE_*' -or $_.Name -like 'CLAUDE_*SESSION*' })) {
        Remove-Item -LiteralPath "env:$($v.Name)"
    }
    $keep = foreach ($d in ($env:PATH -split ';')) {
        if (-not $d) { continue }
        if ((Test-HaettyClaudeIn $d) -and -not (Test-HaettyInside $d $env:HAETTY_RUN)) { continue }
        $d
    }
    $env:PATH = $keep -join ';'
    foreach ($c in @(Get-Command claude -All -CommandType Application, ExternalScript -ErrorAction SilentlyContinue)) {
        if (-not (Test-HaettyInside $c.Source $env:HAETTY_RUN)) { throw "test-guard: refusing: a claude outside the run directory is on PATH: $($c.Source)" }
    }
}

function Assert-HaettyPath([string]$Path) {
    if (-not $Path) { throw "test-guard: refusing: empty path" }
    if (-not $env:HAETTY_RUN) { throw "test-guard: refusing: Initialize-HaettyGuard was not called" }
    foreach ($d in Get-HaettyProtected) {
        if (Test-HaettyInside $Path $d) { throw "test-guard: refusing: $Path is (inside) the real $d" }
    }
    if (-not (Test-HaettyInside $Path $env:HAETTY_RUN)) { throw "test-guard: refusing: $Path is outside this run's directory $env:HAETTY_RUN" }
}

# Stops the daemon this run started: the PID `<exe> status --json` reports for
# this run's own pipe ($env:HAETTY_SOCKET must be set and name a pipe with
# "-test" or the run's id in it, so the stable instance's pipe is never used).
# Never by process name.
function Stop-HaettyDaemon([string]$Exe) {
    if (-not $env:HAETTY_RUN) { throw "test-guard: refusing: Initialize-HaettyGuard was not called" }
    $sock = $env:HAETTY_SOCKET
    if (-not $sock -or -not ($sock -match '-test' -or $sock -match [regex]::Escape((Split-Path $env:HAETTY_RUN -Leaf)))) {
        throw "test-guard: refusing: Stop-HaettyDaemon needs `$env:HAETTY_SOCKET set to this run's own pipe (contains '-test' or the run id)"
    }
    $env:HAETTY_LOG = "warn"
    $j = & $Exe status --json 2>$null | ConvertFrom-Json
    if ($j.daemon_pid) { Stop-Process -Id $j.daemon_pid -Force -ErrorAction SilentlyContinue }
}

