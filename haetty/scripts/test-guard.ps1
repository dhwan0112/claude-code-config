if (-not $env:HAETTY_REAL_HOME) { $env:HAETTY_REAL_HOME = $env:USERPROFILE }
if ($null -eq $env:HAETTY_REAL_APPDATA) { $env:HAETTY_REAL_APPDATA = "$env:APPDATA" }
if ($null -eq $env:HAETTY_REAL_LOCALAPPDATA) { $env:HAETTY_REAL_LOCALAPPDATA = "$env:LOCALAPPDATA" }
if ($null -eq $env:HAETTY_REAL_HOMEVAR) { $env:HAETTY_REAL_HOMEVAR = "$env:HOME" }
if (-not $env:HAETTY_REAL_PROGRAMFILES) { $env:HAETTY_REAL_PROGRAMFILES = [Environment]::GetFolderPath("ProgramFiles") }

function Get-HaettyNormPath([string]$p) {
    if (-not $p) { return "" }
    $p = $p -replace '^[\\/]{2}[?.][\\/](?=[A-Za-z]:[\\/])', '' -replace '^[\\/]{2}[?.][\\/]UNC[\\/]', '\\'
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

function Test-HaettyAbsolute([string]$p) {
    ($p -match '^[A-Za-z]:[\\/]') -or ($p -match '^[\\/]{2}[^\\/]')
}

$script:HaettyInherited = '^(HAETTY_SESSION_ID|HAETTY_PROXY_DIR|HAETTY_PROXIED|HAETTY_CLAUDE_SETTINGS|HAETTY_IDE_PORT|CLAUDECODE|CLAUDE_CODE_.*)$'
function Clear-HaettyInherited {
    foreach ($v in @(Get-ChildItem env: | Where-Object { $_.Name -match $script:HaettyInherited })) { Remove-Item -LiteralPath "env:$($v.Name)" }
}

function Get-HaettyIndexed {
    @($(if ($env:SystemDrive) { "$env:SystemDrive\Users" }), $env:PUBLIC) | Where-Object { $_ } | ForEach-Object { Get-HaettyNormPath $_ }
}

function Assert-HaettyTestBase([string]$Name, [string]$Base) {
    if (-not $Base) { throw "test-guard: refusing: `$env:$Name is unset or empty" }
    if (-not (Test-HaettyAbsolute $Base)) { throw "test-guard: refusing: `$env:$Name=$Base is not an absolute path" }
    foreach ($d in Get-HaettyProtected) {
        if (Test-HaettyInside $Base $d) { throw "test-guard: refusing: `$env:$Name=$Base is (inside) the real $d" }
    }
    foreach ($d in Get-HaettyIndexed) {
        if (Test-HaettyInside $Base $d) {
            throw "test-guard: refusing: `$env:$Name=$Base is (inside) $d; Windows Search adds a rule for every git repository there. Leave `$env:$Name unset or name a folder elsewhere"
        }
    }
}

function Get-HaettyTestBase {
    $base = $env:HAETTY_TEST_TMP
    if (-not $base) {
        if (-not $env:SystemDrive) { throw "test-guard: refusing: neither `$env:HAETTY_TEST_TMP nor `$env:SystemDrive is set" }
        $base = "$env:SystemDrive\haetty-test"
    }
    Assert-HaettyTestBase HAETTY_TEST_TMP $base
    $base
}

function Get-HaettyOutDir([string]$Given, [string]$Leaf) {
    if (-not $Given -and -not $env:SystemDrive) { throw "refusing: neither -OutDir nor `$env:SystemDrive is set" }
    $dir = if ($Given) { [IO.Path]::GetFullPath([IO.Path]::Combine((Get-Location -PSProvider FileSystem).ProviderPath, $Given)) } else { "$env:SystemDrive\haetty-night\$Leaf" }
    foreach ($d in Get-HaettyIndexed) {
        if (Test-HaettyInside $dir $d) { throw "refusing: the output folder $dir is (inside) $d; Windows Search adds a rule for every git repository there. Give -OutDir a folder elsewhere, or leave it out" }
    }
    $dir
}

function New-HaettyTestFolder([string]$Dir) {
    try { [void][System.IO.Directory]::CreateDirectory($Dir) }
    catch { throw "test-guard: refusing: the test folder $Dir cannot be made ($($_.Exception.Message)). Set `$env:HAETTY_TEST_TMP to a folder outside $((Get-HaettyIndexed) -join ' and ')" }
}

function Initialize-HaettyGuard([string]$Name) {
    $base = [Environment]::GetEnvironmentVariable($Name)
    Assert-HaettyTestBase $Name $base
    Clear-HaettyInherited
    if ($env:HAETTY_RUN -and (Test-Path $env:HAETTY_RUN) -and (Test-HaettyInside $env:HAETTY_RUN $base) -and
        ((Get-HaettyNormPath $env:HAETTY_RUN) -ne (Get-HaettyNormPath $base))) { return $env:HAETTY_RUN }
    New-HaettyTestFolder $base
    Invoke-HaettySweep $base
    $run = Join-Path $base ("haetty-run." + [IO.Path]::GetRandomFileName().Replace('.', ''))
    New-HaettyTestFolder $run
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

if (-not (Get-Command Hold-Process -ErrorAction SilentlyContinue)) { . (Join-Path $PSScriptRoot "e2e\windows\own.ps1") }

function Wait-HaettyProcess([int]$Seconds, [object[]]$Process) {
    $rc = 0
    foreach ($one in $Process) {
        $p = $one
        $own = $false
        if ($p -isnot [System.Diagnostics.Process]) {
            $n = 0
            if (-not [int]::TryParse("$one", [ref]$n)) { continue }
            $p = Hold-Process $n
            if (-not $p) { continue }
            $own = $true
        }
        try {
            if ($p.WaitForExit($Seconds * 1000)) {
                try { $rc = $p.ExitCode } catch { $rc = 0 }
            } else {
                [Console]::Error.WriteLine("test-guard: $($p.Id) still running after $Seconds s: killed")
                try { $p.Kill() } catch {}
                [void]$p.WaitForExit(5000)
                $rc = 137
            }
        } finally {
            if ($own) { $p.Dispose() }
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
    Set-HaettyRunEnv
}

function Get-HaettyRunEnvNames {
    "ProgramFiles", "ProgramW6432", "ProgramFiles(x86)", "CommonProgramFiles", "CommonProgramW6432", "CommonProgramFiles(x86)",
    "USERPROFILE", "HOME", "HOMEDRIVE", "HOMEPATH", "LOCALAPPDATA", "APPDATA", "HAETTY_SSH_CONFIG", "GIT_CONFIG_GLOBAL",
    "GIT_CONFIG_SYSTEM", "GIT_CONFIG_NOSYSTEM", "SSH_AUTH_SOCK", "SSH_AGENT_PID", "CLAUDE_CONFIG_DIR", "XDG_CONFIG_HOME",
    "HAETTY_CONFIG_DIR", "HAETTY_STATE_DIR", "XDG_STATE_HOME", "PATH",
    "PSModulePath", "CARGO_HOME", "RUSTUP_HOME", "HAETTY_TOOLS", "ZIG_GLOBAL_CACHE_DIR"
}

function Save-HaettyEnv([string[]]$Also = @()) {
    $saved = @{}
    foreach ($k in @(Get-HaettyRunEnvNames) + $Also) { $saved[$k] = [Environment]::GetEnvironmentVariable($k) }
    $saved
}

function Restore-HaettyEnv([hashtable]$Saved) {
    foreach ($k in $Saved.Keys) {
        if ($null -eq $Saved[$k]) { Remove-Item -LiteralPath "env:$k" -ErrorAction SilentlyContinue }
        else { [Environment]::SetEnvironmentVariable($k, $Saved[$k]) }
    }
}

function Test-HaettyTailscaleIn([string]$Dir) {
    foreach ($n in "tailscale", "tailscale.exe", "tailscale.cmd", "tailscale.bat", "tailscale.ps1", "tailscale.com") {
        if (Test-Path -LiteralPath (Join-Path $Dir $n) -PathType Leaf) { return $true }
    }
    $false
}

function Test-HaettyMayHoldHaetty([string]$Dir, [string]$Run) {
    (Test-HaettyInside $Dir $Run) -or ($env:CARGO_TARGET_DIR -and (Test-HaettyInside $Dir $env:CARGO_TARGET_DIR))
}

function New-HaettyRunFile([string]$Path, [string]$Text) {
    Assert-HaettyPath $Path
    New-Item -ItemType Directory -Force (Split-Path $Path) | Out-Null
    [IO.File]::WriteAllText($Path, $Text)
}

function Set-HaettyRunEnv {
    $run = $env:HAETTY_RUN
    if (-not $run) { throw "test-guard: refusing: Initialize-HaettyGuard was not called" }
    $realHome = $env:HAETTY_REAL_HOME
    if (-not $env:CARGO_HOME) { $env:CARGO_HOME = Join-Path $realHome ".cargo" }
    if (-not $env:RUSTUP_HOME) { $env:RUSTUP_HOME = Join-Path $realHome ".rustup" }
    if (-not $env:HAETTY_TOOLS) { $env:HAETTY_TOOLS = Join-Path $realHome "haetty-tools" }
    if (-not $env:ZIG_GLOBAL_CACHE_DIR -and $env:HAETTY_REAL_LOCALAPPDATA) { $env:ZIG_GLOBAL_CACHE_DIR = Join-Path $env:HAETTY_REAL_LOCALAPPDATA "zig" }
    $out = { param([string]$k) -not (Test-HaettyInside ([Environment]::GetEnvironmentVariable($k) + "") $run) }
    $prof = Join-Path $run "profile"
    $dirs = @{ USERPROFILE = $prof; HOME = $prof; LOCALAPPDATA = (Join-Path $prof "AppData\Local"); APPDATA = (Join-Path $prof "AppData\Roaming")
        "ProgramFiles(x86)" = (Join-Path $run "programs\x86"); "CommonProgramFiles(x86)" = (Join-Path $run "programs\common-x86") }
    foreach ($k in "USERPROFILE", "HOME", "LOCALAPPDATA", "APPDATA", "ProgramFiles(x86)", "CommonProgramFiles(x86)") {
        if (& $out $k) { [Environment]::SetEnvironmentVariable($k, $dirs[$k]) }
    }
    foreach ($pair in @("ProgramFiles", "ProgramW6432", "programs\x64"), @("CommonProgramFiles", "CommonProgramW6432", "programs\common-x64")) {
        if ((& $out $pair[0]) -or (& $out $pair[1])) {
            $to = if (& $out $pair[0]) { Join-Path $run $pair[2] } else { [Environment]::GetEnvironmentVariable($pair[0]) }
            [Environment]::SetEnvironmentVariable($pair[0], $to); [Environment]::SetEnvironmentVariable($pair[1], $to)
        }
    }
    if (-not (Test-HaettyInside "$env:HOMEDRIVE$env:HOMEPATH" $run)) {
        if ($prof -match '^([A-Za-z]:)(\\.*)$') { $env:HOMEDRIVE = $Matches[1]; $env:HOMEPATH = $Matches[2] }
        else { Remove-Item env:HOMEDRIVE, env:HOMEPATH -ErrorAction SilentlyContinue }
    }
    foreach ($k in "USERPROFILE", "HOME", "LOCALAPPDATA", "APPDATA", "ProgramFiles", "ProgramFiles(x86)", "CommonProgramFiles", "CommonProgramFiles(x86)") {
        $d = [Environment]::GetEnvironmentVariable($k); Assert-HaettyPath $d; New-Item -ItemType Directory -Force $d | Out-Null
    }
    if (& $out "HAETTY_SSH_CONFIG") {
        $ssh = Join-Path $run "ssh"
        $f = { param([string]$n) '"' + ((Join-Path $ssh $n) -replace '\\', '/') + '"' }
        New-HaettyRunFile (Join-Path $ssh "config") ((@("Host *", "  IdentityFile $(& $f 'id_none')", "  IdentitiesOnly yes", "  IdentityAgent none",
            "  UserKnownHostsFile $(& $f 'known_hosts')", "  GlobalKnownHostsFile $(& $f 'known_hosts_global')", "  ControlMaster no", "  ControlPath none") -join "`n") + "`n")
        $env:HAETTY_SSH_CONFIG = Join-Path $ssh "config"
    }
    foreach ($pair in @("GIT_CONFIG_GLOBAL", "global"), @("GIT_CONFIG_SYSTEM", "system")) {
        if ([Environment]::GetEnvironmentVariable($pair[0]) -ne "NUL" -and (& $out $pair[0])) {
            $g = Join-Path $run "git\$($pair[1])"; New-HaettyRunFile $g ""; [Environment]::SetEnvironmentVariable($pair[0], $g)
        }
    }
    Remove-Item env:SSH_AUTH_SOCK, env:SSH_AGENT_PID -ErrorAction SilentlyContinue
    foreach ($k in "CLAUDE_CONFIG_DIR", "XDG_CONFIG_HOME", "HAETTY_CONFIG_DIR", "HAETTY_STATE_DIR", "XDG_STATE_HOME") {
        if ([Environment]::GetEnvironmentVariable($k) -and (& $out $k)) { Remove-Item -LiteralPath "env:$k" }
    }
    $env:PATH = @(foreach ($d in ($env:PATH -split ';')) {
            if (-not $d) { continue }
            if (-not (Test-HaettyInside $d $run) -and (Test-HaettyTailscaleIn $d)) { continue }
            if (-not (Test-HaettyMayHoldHaetty $d $run) -and (Test-Path -LiteralPath (Join-Path $d "haetty.exe") -PathType Leaf)) { continue }
            $d
        }) -join ';'
    if ($env:PSModulePath) { $env:PSModulePath = @(($env:PSModulePath -split ';') | Where-Object { $_ -and -not (Test-HaettyInside $_ $realHome) }) -join ';' }
    Assert-HaettyRunEnv
}

function Get-HaettyChildEnv([string]$Exe, [int]$PipeMs = 10000) {
    $psi = New-Object System.Diagnostics.ProcessStartInfo $Exe
    $psi.Arguments = "/d /c set"
    $psi.UseShellExecute = $false; $psi.RedirectStandardOutput = $true; $psi.RedirectStandardError = $true; $psi.CreateNoWindow = $true
    $p = [System.Diagnostics.Process]::Start($psi)
    $text = $p.StandardOutput.ReadToEndAsync(); [void]$p.StandardError.ReadToEndAsync()
    if (-not $p.WaitForExit(15000)) { try { $p.Kill() } catch {}; throw "test-guard: refusing: $Exe /d /c set did not end within 15 s" }
    if (-not $text.Wait($PipeMs)) { throw "test-guard: refusing: the output of $Exe /d /c set stayed open for $PipeMs ms" }
    $seen = @{}
    foreach ($l in ($text.Result -split "`r?`n")) { $i = $l.IndexOf('='); if ($i -gt 0) { $seen[$l.Substring(0, $i).ToUpperInvariant()] = $l.Substring($i + 1) } }
    $seen
}

function Get-HaettyRunEnvRefusal([hashtable]$Seen, [string]$Run, [switch]$Wow64) {
    $why = @()
    $inside = { param([string]$k) $Seen.ContainsKey($k) -and $Seen[$k] -and (Test-HaettyInside $Seen[$k] $Run) }
    $names = if ($Wow64) { "PROGRAMFILES", "COMMONPROGRAMFILES" } else {
        "PROGRAMFILES", "PROGRAMW6432", "PROGRAMFILES(X86)", "COMMONPROGRAMFILES", "COMMONPROGRAMW6432", "COMMONPROGRAMFILES(X86)",
        "USERPROFILE", "HOME", "LOCALAPPDATA", "APPDATA", "HAETTY_SSH_CONFIG"
    }
    foreach ($k in $names) { if (-not (& $inside $k)) { $why += "$k is '$($Seen[$k])', not inside the run directory" } }
    if ($Wow64) { return $why }
    if (($Seen["HOMEDRIVE"] -or $Seen["HOMEPATH"]) -and -not (Test-HaettyInside ("" + $Seen["HOMEDRIVE"] + $Seen["HOMEPATH"]) $Run)) {
        $why += "HOMEDRIVE+HOMEPATH is '$($Seen['HOMEDRIVE'])$($Seen['HOMEPATH'])', not inside the run directory"
    }
    foreach ($k in "GIT_CONFIG_GLOBAL", "GIT_CONFIG_SYSTEM") {
        if ($k -eq "GIT_CONFIG_SYSTEM" -and $Seen["GIT_CONFIG_NOSYSTEM"] -and $Seen["GIT_CONFIG_NOSYSTEM"] -notin "0", "false", "no") { continue }
        if ($Seen[$k] -ne "NUL" -and -not (& $inside $k)) { $why += "$k is '$($Seen[$k])', neither NUL nor inside the run directory" }
    }
    foreach ($k in "SSH_AUTH_SOCK", "SSH_AGENT_PID") { if ($Seen.ContainsKey($k)) { $why += "$k is set" } }
    foreach ($k in "CLAUDE_CONFIG_DIR", "XDG_CONFIG_HOME", "HAETTY_CONFIG_DIR", "HAETTY_STATE_DIR", "XDG_STATE_HOME") { if ($Seen[$k] -and -not (& $inside $k)) { $why += "$k is '$($Seen[$k])', outside the run directory" } }
    foreach ($d in ("" + $Seen["PSMODULEPATH"]) -split ';') {
        if ($d -and $env:HAETTY_REAL_HOME -and (Test-HaettyInside $d $env:HAETTY_REAL_HOME)) { $why += "PSModulePath holds a folder of the real profile: $d" }
    }
    foreach ($d in ("" + $Seen["PATH"]) -split ';') {
        if (-not $d -or -not (Test-HaettyAbsolute $d) -or (Test-HaettyInside $d $Run)) { continue }
        if (Test-HaettyTailscaleIn $d) { $why += "PATH holds a tailscale outside the run directory: $d" }
        if (Test-HaettyClaudeIn $d) { $why += "PATH holds a claude outside the run directory: $d" }
        if (-not (Test-HaettyMayHoldHaetty $d $Run) -and (Test-Path -LiteralPath (Join-Path $d "haetty.exe") -PathType Leaf)) {
            $why += "PATH holds a haetty.exe outside the run directory and CARGO_TARGET_DIR: $d"
        }
    }
    $why
}

function Assert-HaettyRunEnv {
    $run = $env:HAETTY_RUN
    if (-not $run) { throw "test-guard: refusing: Initialize-HaettyGuard was not called" }
    $why = @(Get-HaettyRunEnvRefusal (Get-HaettyChildEnv (Join-Path $env:SystemRoot "System32\cmd.exe")) $run)
    $wow = Join-Path $env:SystemRoot "SysWOW64\cmd.exe"
    if (Test-Path -LiteralPath $wow) { $why += @(Get-HaettyRunEnvRefusal (Get-HaettyChildEnv $wow) $run -Wow64 | ForEach-Object { "a 32-bit child's $_" }) }
    if ($why.Count) { throw "test-guard: refusing: a child started now would reach outside the run directory: $($why -join '; ')" }
}

function Assert-HaettyPath([string]$Path) {
    if (-not $Path) { throw "test-guard: refusing: empty path" }
    if (-not $env:HAETTY_RUN) { throw "test-guard: refusing: Initialize-HaettyGuard was not called" }
    foreach ($d in Get-HaettyProtected) {
        if (Test-HaettyInside $Path $d) { throw "test-guard: refusing: $Path is (inside) the real $d" }
    }
    if (-not (Test-HaettyInside $Path $env:HAETTY_RUN)) { throw "test-guard: refusing: $Path is outside this run's directory $env:HAETTY_RUN" }
}

function Stop-HaettyDaemon([string]$Exe) {
    if (-not $env:HAETTY_RUN) { throw "test-guard: refusing: Initialize-HaettyGuard was not called" }
    $sock = $env:HAETTY_SOCKET
    if (-not $sock -or -not ($sock -match '-test' -or $sock -match [regex]::Escape((Split-Path $env:HAETTY_RUN -Leaf)))) {
        throw "test-guard: refusing: Stop-HaettyDaemon needs `$env:HAETTY_SOCKET set to this run's own pipe (contains '-test' or the run id)"
    }
    $exePath = (Resolve-Path -LiteralPath $Exe).ProviderPath
    $env:HAETTY_LOG = "warn"
    $j = & $exePath status --json 2>$null | ConvertFrom-Json
    if ($j -and $j.daemon_pid) {
        $d = Hold-Process ([int]$j.daemon_pid) -Path $exePath
        if ($d) { try { Stop-Held $d } finally { $d.Dispose() } }
    }
}

