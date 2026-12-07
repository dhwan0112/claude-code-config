# Test isolation for PowerShell scripts. Dot-source it, then
#
#   Initialize-HaettyGuard -Name HAETTY_TEST_TMP   # the NAME of the environment variable holding the base
#   Assert-HaettyPath $path                        # before writing or removing $path
#   Set-HaettyClaudeGuard                          # no claude outside the run directory on PATH; markers removed
#   Complete-HaettyRun $rc                         # at the end: the run directory goes when $rc is 0
#   Wait-HaettyProcess -Seconds 20 $proc           # the only wait for a process: its exit code, or 137 after a kill
#
# Initialize-HaettyGuard first sweeps the base (Invoke-HaettySweep): a kept run folder (haetty-run.*) older than
# HAETTY_KEEP_HOURS (24) goes once its owner ended (the PID in its .owner file; a process that started after the
# folder was made is another one with a reused PID), a test process's haetty-test-<pid>-* folder an hour after that
# process ended; then it throws while the base holds HAETTY_TEST_TMP_MAX_MB (4096) or more (Get-HaettyTreeBytes: a
# file with several hard links counts once, by its volume and file id, as `du` counts it; a size that cannot be
# measured refuses too). Wait-HaettyProcess waits at most -Seconds for each process (a Process object or a PID),
# kills the ones still running and says so. Same rules: scripts/test-guard.sh (haetty_sweep, haetty_reap; RULES
# #138, #139).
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
    Invoke-HaettySweep $base
    $run = Join-Path $base ("haetty-run." + [IO.Path]::GetRandomFileName().Replace('.', ''))
    New-Item -ItemType Directory $run | Out-Null
    Set-Content -LiteralPath (Join-Path $run ".owner") -Value $PID
    $env:HAETTY_RUN = $run
    $script:HaettyRunOwner = $run
    $run
}

function Remove-HaettyTree([string]$Dir) {
    $di = New-Object System.IO.DirectoryInfo $Dir
    if (-not $di.Exists) { return $true }
    try {
        if (-not ($di.Attributes -band [System.IO.FileAttributes]::ReparsePoint)) {
            foreach ($f in $di.GetFiles()) { try { $f.Attributes = [System.IO.FileAttributes]::Normal; $f.Delete() } catch {} }
            foreach ($d in $di.GetDirectories()) { [void](Remove-HaettyTree $d.FullName) }
        }
        $di.Delete()
    } catch {}
    -not (Test-Path -LiteralPath $Dir)
}

function Get-HaettyTreeBytes([string]$Dir) {
    try {
        if (-not ('HaettyTestGuardTree' -as [type])) {
            Add-Type -ErrorAction Stop -TypeDefinition @'
using System;
using System.Collections.Generic;
using System.IO;
using System.Runtime.InteropServices;
using Microsoft.Win32.SafeHandles;
public static class HaettyTestGuardTree {
    const uint ShareAll = 7, OpenExisting = 3, OpenReparsePoint = 0x00200000;
    [StructLayout(LayoutKind.Sequential)]
    struct ByHandle { public uint Attributes, CreatedLow, CreatedHigh, AccessedLow, AccessedHigh, WrittenLow, WrittenHigh, Volume, SizeHigh, SizeLow, Links, IndexHigh, IndexLow; }
    [DllImport("kernel32.dll", CharSet = CharSet.Unicode, SetLastError = true)]
    static extern SafeFileHandle CreateFileW(string name, uint access, uint share, IntPtr security, uint disposition, uint flags, IntPtr template);
    [DllImport("kernel32.dll", SetLastError = true)]
    static extern bool GetFileInformationByHandle(SafeFileHandle file, out ByHandle info);
    static string Extended(string path) {
        if (path.StartsWith(@"\\?\") || path.StartsWith(@"\\.\")) return path;
        return path.StartsWith(@"\\") ? @"\\?\UNC\" + path.Substring(2) : @"\\?\" + path;
    }
    static long Uncounted(FileInfo file, HashSet<Tuple<uint, ulong>> counted) {
        ByHandle i;
        using (SafeFileHandle h = CreateFileW(Extended(file.FullName), 0, ShareAll, IntPtr.Zero, OpenExisting, OpenReparsePoint, IntPtr.Zero)) {
            if (h.IsInvalid || !GetFileInformationByHandle(h, out i)) return file.Length;
        }
        if (i.Links > 1 && !counted.Add(Tuple.Create(i.Volume, ((ulong)i.IndexHigh << 32) | i.IndexLow))) return 0;
        return ((long)i.SizeHigh << 32) | i.SizeLow;
    }
    public static long Bytes(string dir) {
        HashSet<Tuple<uint, ulong>> counted = new HashSet<Tuple<uint, ulong>>();
        Stack<DirectoryInfo> todo = new Stack<DirectoryInfo>();
        long n = 0;
        try { todo.Push(new DirectoryInfo(dir)); } catch (Exception) { }
        while (todo.Count > 0) {
            try {
                foreach (FileSystemInfo e in todo.Pop().EnumerateFileSystemInfos()) {
                    try {
                        if ((e.Attributes & FileAttributes.Directory) == 0) n += Uncounted((FileInfo)e, counted);
                        else if ((e.Attributes & FileAttributes.ReparsePoint) == 0) todo.Push((DirectoryInfo)e);
                    } catch (Exception) { }
                }
            } catch (Exception) { }
        }
        return n;
    }
}
'@
        }
        [HaettyTestGuardTree]::Bytes($Dir)
    } catch { throw "test-guard: refusing: the size of $Dir cannot be measured: $_" }
}

function Test-HaettyOwnerAlive([string]$OwnerPid, [datetime]$MadeAt) {
    if ($OwnerPid -notmatch '^\d+$') { return $false }
    $p = Get-Process -Id ([int]$OwnerPid) -ErrorAction SilentlyContinue
    if (-not $p) { return $false }
    try { $p.StartTime -le $MadeAt.AddSeconds(2) } catch { $true }
}

function Invoke-HaettySweep([string]$Base) {
    if (-not (Test-Path -LiteralPath $Base -PathType Container)) { return }
    $hours = if ($env:HAETTY_KEEP_HOURS -match '^\d+$') { [int]$env:HAETTY_KEEP_HOURS } else { 24 }
    $max = if ($env:HAETTY_TEST_TMP_MAX_MB -match '^\d+$') { [int]$env:HAETTY_TEST_TMP_MAX_MB } else { 4096 }
    $now = Get-Date
    $gone = 0
    foreach ($d in @(Get-ChildItem -LiteralPath $Base -Directory -Force -Filter "haetty-run.*" -ErrorAction SilentlyContinue)) {
        if ($d.LastWriteTime -gt $now.AddHours(-$hours)) { continue }
        $owner = Get-Content -LiteralPath (Join-Path $d.FullName ".owner") -TotalCount 1 -ErrorAction SilentlyContinue
        if (Test-HaettyOwnerAlive ("$owner".Trim()) $d.CreationTime) { continue }
        if (Remove-HaettyTree $d.FullName) { $gone++ }
    }
    foreach ($d in @(Get-ChildItem -LiteralPath $Base -Directory -Force -Filter "haetty-test-*-*" -ErrorAction SilentlyContinue)) {
        if ($d.LastWriteTime -gt $now.AddMinutes(-60) -or $d.Name -notmatch '^haetty-test-(\d+)-') { continue }
        if (Test-HaettyOwnerAlive $Matches[1] $d.CreationTime) { continue }
        if (Remove-HaettyTree $d.FullName) { $gone++ }
    }
    if ($gone) { [Console]::Error.WriteLine("test-guard: removed $gone old test folder(s) in $Base") }
    $mb = [long][Math]::Floor((Get-HaettyTreeBytes $Base) / 1MB)
    if ($mb -ge $max) {
        throw "test-guard: refusing: $Base holds $mb MB (limit $max MB, HAETTY_TEST_TMP_MAX_MB); remove kept haetty-run.* folders"
    }
}

function Wait-HaettyProcess([int]$Seconds, [object[]]$Process) {
    $rc = 0
    foreach ($one in $Process) {
        $p = $one
        if ($p -isnot [System.Diagnostics.Process]) {
            try { $p = [System.Diagnostics.Process]::GetProcessById([int]$one) } catch { continue }
        }
        if ($p.WaitForExit($Seconds * 1000)) {
            try { $rc = $p.ExitCode } catch { $rc = 0 }
        } else {
            [Console]::Error.WriteLine("test-guard: $($p.Id) still running after $Seconds s: killed")
            try { $p.Kill() } catch {}
            [void]$p.WaitForExit(5000)
            $rc = 137
        }
    }
    $rc
}

function Complete-HaettyRun([int]$Rc) {
    $run = $env:HAETTY_RUN
    if (-not $run -or -not (Test-Path -LiteralPath $run) -or $script:HaettyRunOwner -ne $run) { return }
    if ($Rc -eq 0 -and -not $env:HAETTY_KEEP_RUN) {
        Assert-HaettyPath $run
        $gone = Remove-HaettyTree $run
        for ($i = 0; $i -lt 20 -and -not $gone; $i++) { Start-Sleep -Milliseconds 500; $gone = Remove-HaettyTree $run }
        if (-not $gone) { [Console]::Error.WriteLine("test-guard: could not remove $run") }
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

