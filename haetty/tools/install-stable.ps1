<#
Install a stable haetty on Windows.

  install-stable.ps1 REF                  build REF (commit or tag; a tag haetty-vX.Y.Z must carry crate version
                                          X.Y.Z, else refused before building) natively in its own temporary git
                                          worktree (dist profile, x86_64-pc-windows-gnu, this checkout's toolchain:
                                          tools\windows-env.ps1), install haetty.exe and haetty-headless.exe, activate
  install-stable.ps1 -List                installed versions (* = active)
  install-stable.ps1 -Activate VERSION    make an installed version the active one (rollback)
  Options: -Prefix DIR (default %LOCALAPPDATA%), -Repo PATH (the repository REF is taken from; default the one
           this script lives in), -TargetDir DIR (the cargo cache, default <this checkout>\haetty\target-win\
           stable-install), -NoPath, -NoShortcut
           -Distro NAME and -WslRepo /path: build in WSL instead (install-stable.sh --build-only); also the
           default when this script lives in \\wsl.localhost\<distro>\...

Layout (written by `haetty install-layout` when the built haetty.exe has it, else by this script):
  <Prefix>\Programs\haetty\<version>\   haetty.exe, haetty-headless.exe, LICENSE, THIRD-PARTY-NOTICES.md,
                                        README.md, INSTALLED; every file with the read-only attribute; never
                                        changed again
  <Prefix>\Programs\haetty\current      directory junction to the active version: the one fixed path
                                        (PATH, the Start menu shortcut, a taskbar pin all use current\haetty.exe)
<version> = <crate version>-<12-digit commit>. Older versions stay; rollback = -Activate VERSION (re-points
the junction). Nothing running is stopped: an open stable haetty keeps its version until all its windows are
closed and its daemon has exited. The worktree is removed after the build; the cargo cache is kept.

Test isolation: with HAETTY_TEST_TMP or HAETTY_RUN set, every path written must lie in the test run directory
(scripts/test-guard.ps1; the worktree goes there too), and the user PATH is never changed.
#>
param(
    [Parameter(Position = 0)][string]$Ref,
    [switch]$List,
    [string]$Activate,
    [string]$Prefix = $env:LOCALAPPDATA,
    [string]$Repo,
    [string]$TargetDir,
    [string]$Distro,
    [string]$WslRepo,
    [switch]$NoPath,
    [switch]$NoShortcut
)
$ErrorActionPreference = 'Stop'

$Testing = [bool]($env:HAETTY_TEST_TMP -or $env:HAETTY_RUN)
if ($Testing) {
    . (Join-Path $PSScriptRoot "..\scripts\test-guard.ps1")
    [void](Initialize-HaettyGuard -Name HAETTY_TEST_TMP)
}
function Guard([string]$p) { if ($Testing) { Assert-HaettyPath $p } }

$Root = Join-Path $Prefix "Programs\haetty"
$Current = Join-Path $Root "current"
# In a test, refuse a real prefix before building anything.
Guard $Root

$Checkout = (Resolve-Path (Join-Path $PSScriptRoot "..")).ProviderPath
$UseWsl = [bool]($Distro -or $WslRepo -or $PSScriptRoot -match '^\\\\wsl(?:\.localhost|\$)\\')
if (-not $Repo) { $Repo = Join-Path $Checkout ".." }
$Repo = $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($Repo)
if (-not $TargetDir) { $TargetDir = Join-Path $Checkout "target-win\stable-install" }
$TargetDir = $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($TargetDir)
$Triple = "x86_64-pc-windows-gnu"

function Invoke-Haetty([string]$Exe, [string[]]$Arguments) {
    $psi = New-Object System.Diagnostics.ProcessStartInfo $Exe
    foreach ($a in $Arguments) { $psi.ArgumentList.Add($a) }
    $psi.UseShellExecute = $false; $psi.CreateNoWindow = $true
    $psi.RedirectStandardOutput = $true; $psi.RedirectStandardError = $true
    $psi.StandardOutputEncoding = [Text.Encoding]::UTF8; $psi.StandardErrorEncoding = [Text.Encoding]::UTF8
    foreach ($n in "HAETTY_INSTANCE", "CCTERM_INSTANCE") { [void]$psi.Environment.Remove($n) }
    $p = [System.Diagnostics.Process]::Start($psi)
    $o = $p.StandardOutput.ReadToEndAsync(); $e = $p.StandardError.ReadToEndAsync()
    if (-not $p.WaitForExit(120000)) { $p.Kill(); [void]$p.WaitForExit(5000) }
    [void][System.Threading.Tasks.Task]::WaitAll(@($o, $e), 5000)
    $text = $(if ($o.IsCompleted) { $o.Result } else { "" }) + $(if ($e.IsCompleted) { $e.Result } else { "" })
    [pscustomobject]@{ Code = $p.ExitCode; Out = $text.Trim() }
}

function Test-Layout([string]$Exe) {
    if (-not $Exe -or -not (Test-Path -LiteralPath $Exe)) { return $false }
    (Invoke-Haetty $Exe @("--help")).Out -match "install-layout"
}

function Get-LayoutExe([string]$Preferred) {
    $installed = if (Test-Path -LiteralPath $Root) {
        Get-ChildItem -LiteralPath $Root -Directory -Force |
            Where-Object { $_.Name -ne "current" -and -not $_.Name.StartsWith(".") -and -not ($_.Attributes -band [IO.FileAttributes]::ReparsePoint) } |
            Sort-Object LastWriteTime -Descending | ForEach-Object { Join-Path $_.FullName "haetty.exe" }
    }
    foreach ($b in @($Preferred) + @($installed)) {
        if ($b -and (Test-Layout $b)) { return $b }
    }
    $null
}

function Get-Active {
    $i = Get-Item -LiteralPath $Current -Force -ErrorAction SilentlyContinue
    if ($i -and ($i.Attributes -band [IO.FileAttributes]::ReparsePoint)) { return Split-Path ([string]$i.Target) -Leaf }
    $null
}

function Show-List {
    if (-not (Test-Path $Root)) { "nothing installed in $Root"; return }
    $lb = Get-LayoutExe
    if ($lb) {
        $r = Invoke-Haetty $lb @("install-layout", "list", "--opt", $Root)
        if ($r.Code -ne 0) { throw "list failed: $($r.Out)" }
        $r.Out; return
    }
    $active = Get-Active
    Get-ChildItem -LiteralPath $Root -Directory | Where-Object { $_.Name -ne "current" -and -not $_.Name.StartsWith(".") } | ForEach-Object {
        $info = Get-Content -LiteralPath (Join-Path $_.FullName "INSTALLED") -ErrorAction SilentlyContinue | Where-Object { $_ -match '^(ref|installed)=' }
        "{0} {1}  {2}" -f $(if ($_.Name -eq $active) { "*" } else { " " }), $_.Name, ($info -join " ")
    }
}

function Set-Active([string]$Name) {
    $target = Join-Path $Root $Name
    if (-not (Test-Path (Join-Path $target "haetty.exe"))) { throw "version $Name is not installed (see -List)" }
    Guard $Current
    $lb = Get-LayoutExe (Join-Path $target "haetty.exe")
    if ($lb) {
        $r = Invoke-Haetty $lb @("install-layout", "activate", $Name, "--opt", $Root)
        if ($r.Code -ne 0) { throw "activation failed: $($r.Out)" }
        $r.Out -split "`r?`n" | ForEach-Object {
            if ($_ -match '^previous: (\S+)$') { "$_  (roll back: install-stable.ps1 -Activate $($Matches[1]))" } else { $_ }
        }
        return
    }
    $prev = Get-Active
    $i = Get-Item -LiteralPath $Current -Force -ErrorAction SilentlyContinue
    if ($i) {
        if (-not ($i.Attributes -band [IO.FileAttributes]::ReparsePoint)) { throw "$Current is a real folder, not the junction; move it away first" }
        cmd /c rmdir "$Current" | Out-Null      # removes the junction only, never its target
    }
    New-Item -ItemType Junction -Path $Current -Target $target | Out-Null
    "active: $Name  ($Current -> $target)"
    if ($prev -and $prev -ne $Name) { "previous: $prev  (roll back: install-stable.ps1 -Activate $prev)" }
}

function Install-Version([string]$Name, [string]$Commit, [string]$Source, [string[]]$Files) {
    $dest = Join-Path $Root $Name
    $partial = Join-Path $Root ".$Name.partial"
    Guard $dest; Guard $partial
    $exe = $Files | Where-Object { (Split-Path $_ -Leaf) -eq "haetty.exe" } | Select-Object -First 1
    if (-not $exe) { throw "the build produced no haetty.exe" }
    if (Test-Layout $exe) {
        $r = Invoke-Haetty $exe (@("install-layout", "put", "--opt", $Root, "--name", $Name, "--ref", $Ref, "--commit", $Commit, "--source", $Source, "--") + $Files)
        if ($r.Code -ne 0) { throw "install failed: $($r.Out)" }
        $r.Out; return
    }
    New-Item -ItemType Directory -Force $Root | Out-Null
    if (Test-Path $partial) { Get-ChildItem $partial -File | ForEach-Object { $_.IsReadOnly = $false }; Remove-Item -Recurse -Force $partial }
    New-Item -ItemType Directory $partial | Out-Null
    foreach ($f in $Files) { Copy-Item -LiteralPath $f $partial }
    @("version=$Name", "ref=$Ref", "commit=$Commit", "installed=$((Get-Date).ToUniversalTime().ToString('yyyy-MM-ddTHH:mm:ssZ'))", "source=$Source") |
        Set-Content -Path (Join-Path $partial "INSTALLED") -Encoding utf8
    Get-ChildItem $partial -File | ForEach-Object { $_.IsReadOnly = $true }
    Rename-Item -LiteralPath $partial -NewName $Name
    "installed: $dest (files read-only)"
}

function Get-CrateVersion([string[]]$Toml) {
    $in = $false
    foreach ($l in $Toml) {
        if ($l -match '^\s*\[') { $in = $l.Trim() -eq '[workspace.package]'; continue }
        if ($in -and $l -match '^version\s*=\s*"([^"]*)"') { return $Matches[1] }
    }
    $null
}

function Get-RepoLocation {
    if ($WslRepo -and $Distro) { return @($Distro, $WslRepo) }
    $m = [regex]::Match($PSScriptRoot, '^\\\\wsl(?:\.localhost|\$)\\([^\\]+)(\\.*)\\haetty\\tools$')
    if (-not $m.Success) { throw "cannot tell the WSL repository from $PSScriptRoot; give -Distro and -WslRepo" }
    @($m.Groups[1].Value, ($m.Groups[2].Value -replace '\\', '/'))
}

function ConvertTo-WslPath([string]$p) {
    $full = [IO.Path]::GetFullPath($p)
    if ($full -notmatch '^([A-Za-z]):\\(.*)$') { throw "not a drive path: $full" }
    "/mnt/" + $Matches[1].ToLower() + "/" + ($Matches[2] -replace '\\', '/')
}

function Show-Suggestion {
    # Claude Code matches Windows paths in POSIX form: C:\Users\x -> //c/Users/x (an absolute rule).
    $full = [IO.Path]::GetFullPath($Root)
    $rule = if ($full -match '^([A-Za-z]):\\(.*)$') { "//" + $Matches[1].ToLower() + "/" + ($Matches[2] -replace '\\', '/') } else { $full -replace '\\', '/' }
    @"

Suggested Claude Code settings (printed only - nothing was changed; put them into your own
%USERPROFILE%\.claude\settings.json yourself if you want them):

  {
    "permissions": {
      "deny": [
        "PowerShell(*Stop-Process*haetty*)",
        "PowerShell(*taskkill*haetty*)",
        "Bash(*taskkill*haetty*)",
        "Bash(*pkill*haetty*)",
        "Bash(*killall*haetty*)",
        "Edit(${rule}/**)"
      ],
      "blockWritesOutsideWorkingDirectories": true
    }
  }

- Deny rules apply in every permission mode, bypassPermissions included. The command patterns match the
  command text only (not "Stop-Process -Id <pid>"); they also refuse e.g. a search for those words.
- Edit deny rules cover Claude's file tools, ">" redirections and tee - not Copy-Item/cp in a shell
  command; the installed files also carry the read-only attribute. Native Windows has no Claude Code
  sandbox (it needs WSL2), so nothing stronger is available for shell commands here.
- blockWritesOutsideWorkingDirectories (Claude Code 2.1.314+) makes Write/Edit/NotebookEdit refuse paths
  outside the working directories in every mode; it does not limit shell commands, and it also removes
  the EnterWorktree/ExitWorktree tools (worktrees then have to be made with git yourself).
"@
}

function Build-Wsl {
    $wslDistro, $wslRepoPath = Get-RepoLocation
    $base = if ($Testing) { $env:HAETTY_RUN } else { $env:TEMP }
    $stage = Join-Path $base ("haetty-install-" + [IO.Path]::GetRandomFileName().Replace(".", ""))
    Guard $stage
    New-Item -ItemType Directory -Force $stage | Out-Null
    try {
        # --exec: no login shell in between (zsh would re-split the arguments).
        & wsl.exe -d $wslDistro --exec bash "$wslRepoPath/haetty/tools/install-stable.sh" --build-only --target $Triple --out (ConvertTo-WslPath $stage) $Ref | Out-Host
        if ($LASTEXITCODE -ne 0) { throw "build failed (exit $LASTEXITCODE)" }
        $info = @{}; Get-Content (Join-Path $stage "BUILDINFO") | ForEach-Object { $k, $val = $_ -split '=', 2; $info[$k] = $val }
        $dest = Join-Path $Root $info.version
        Guard $dest
        if (Test-Path $dest) { "$($info.version) is already installed; activating it" }
        else {
            $files = foreach ($f in "haetty.exe", "haetty-headless.exe", "LICENSE", "THIRD-PARTY-NOTICES.md", "README.md") {
                $p = Join-Path $stage $f; if (Test-Path $p) { $p }
            }
            Install-Version $info.version $info.commit $info.source @($files)
        }
        $script:Version = $info.version; $script:Commit = $info.commit
    } finally {
        Remove-Item -Recurse -Force $stage -ErrorAction SilentlyContinue
    }
}

function Build-Native {
    $c = git -C $Repo rev-parse --verify --quiet "$Ref^{commit}"
    if ($LASTEXITCODE -ne 0 -or -not $c) { throw "no such commit or tag: $Ref (in $Repo)" }
    $c = "$c".Trim()
    $toml = git -C $Repo show "${c}:haetty/Cargo.toml"
    if ($LASTEXITCODE -ne 0) { throw "$Ref has no haetty/ project" }
    $have = Get-CrateVersion $toml
    if (-not $have) { throw "no [workspace.package] version in haetty/Cargo.toml of $Ref" }
    if ($Ref -match '^haetty-v[0-9]') {
        git -C $Repo rev-parse -q --verify "refs/tags/$Ref" | Out-Null
        if ($LASTEXITCODE -eq 0) {
            $want = $Ref.Substring("haetty-v".Length)
            if ($have -ne $want) { throw "refusing: tag $Ref points at $($c.Substring(0, 12)), whose crate version is $have, not $want" }
        }
    }
    $script:Commit = $c
    $script:Version = "$have-$($c.Substring(0, 12))"
    $dest = Join-Path $Root $script:Version
    Guard $dest
    if (Test-Path $dest) { "$($script:Version) is already installed; activating it"; return }

    $base = if ($Testing) { $env:HAETTY_RUN } else { $env:TEMP }
    $stage = Join-Path $base ("haetty-install-" + [IO.Path]::GetRandomFileName().Replace(".", ""))
    Guard $stage
    New-Item -ItemType Directory -Force $stage | Out-Null
    $wt = Join-Path $stage "src"
    $savedEnv = [Environment]::GetEnvironmentVariables()
    $here = Get-Location
    $held = $false
    try {
        git -C $Repo worktree add --detach --quiet $wt $c | Out-Host
        if ($LASTEXITCODE -ne 0) { throw "git worktree add failed (exit $LASTEXITCODE)" }
        $src = Join-Path $wt "haetty"
        if (-not (Test-Path (Join-Path $src "Cargo.toml"))) { throw "$Ref has no haetty/ project" }
        "building $Ref = $c ($($script:Version)) for $Triple in a worktree; cache $TargetDir"
        . (Join-Path $PSScriptRoot "windows-env.ps1")
        . (Join-Path $PSScriptRoot "heavy.ps1")
        Set-HaettyBuildEnv | Out-Null
        $env:CARGO_TARGET_DIR = $TargetDir
        $env:HAETTY_BUILD_COMMIT = $c
        Enter-HaettyHeavy "install-stable.ps1 $Ref"; $held = $true
        Set-Location -LiteralPath $src
        & cargo build --locked --profile dist --target $Triple -p haetty-gui -p haetty-headless | Out-Host
        if ($LASTEXITCODE -ne 0) { throw "build failed (exit $LASTEXITCODE)" }
        Set-Location -LiteralPath $here
        $out = Join-Path $TargetDir "$Triple\dist"
        $files = @((Join-Path $out "haetty.exe"), (Join-Path $out "haetty-headless.exe"))
        foreach ($f in $files) { if (-not (Test-Path -LiteralPath $f)) { throw "build produced no $f" } }
        $files += foreach ($f in "LICENSE", "THIRD-PARTY-NOTICES.md", "README.md") { $p = Join-Path $src $f; if (Test-Path $p) { $p } }
        Install-Version $script:Version $c $Repo $files
    } finally {
        if ($held) { Exit-HaettyHeavy }
        Set-Location -LiteralPath $here
        foreach ($k in @([Environment]::GetEnvironmentVariables().Keys)) { if (-not $savedEnv.Contains($k)) { [Environment]::SetEnvironmentVariable($k, $null) } }
        foreach ($k in $savedEnv.Keys) { [Environment]::SetEnvironmentVariable($k, $savedEnv[$k]) }
        if (Test-Path -LiteralPath $wt) { git -C $Repo worktree remove --force $wt 2>&1 | Out-Null }
        git -C $Repo worktree prune 2>&1 | Out-Null
        Remove-Item -LiteralPath $stage -Recurse -Force -ErrorAction SilentlyContinue
    }
}

if ($List) { Show-List; return }
if ($Activate) { Set-Active $Activate; return }
if (-not $Ref) { Get-Content $PSCommandPath -TotalCount 14 | Select-Object -Skip 1; exit 2 }

if ($UseWsl) { Build-Wsl } else { Build-Native }
$ver = $script:Version; $commit = $script:Commit

Set-Active $ver
$exe = Join-Path $Current "haetty.exe"
if (-not $NoShortcut) {
    $lnk = Join-Path $env:APPDATA "Microsoft\Windows\Start Menu\Programs\haetty.lnk"
    Guard $lnk
    New-Item -ItemType Directory -Force (Split-Path $lnk) | Out-Null
    $s = (New-Object -ComObject WScript.Shell).CreateShortcut($lnk)
    $s.TargetPath = $exe; $s.WorkingDirectory = "%USERPROFILE%"; $s.Description = "haetty"; $s.Save()
    "Start menu: $lnk -> $exe"
}
$userPath = [Environment]::GetEnvironmentVariable("PATH", "User")
if (($userPath -split ';') -notcontains $Current) {
    if ($Testing -or $NoPath) { "PATH: not changed ($Current is not on the user PATH)" }
    else { [Environment]::SetEnvironmentVariable("PATH", ($userPath.TrimEnd(';') + ";" + $Current), "User"); "PATH: added $Current (new shells)" }
}

(Invoke-Haetty $exe @("install-desktop")).Out
$vt = (Invoke-Haetty $exe @("--version")).Out
"check: $vt"
if ($vt -match "commit $($commit.Substring(0, 12)),.*instance stable\)") { "check: OK (commit $($commit.Substring(0, 12)), stable instance)" }
else { "check: the installed binary does not report commit $($commit.Substring(0, 12)) (older than --version build info?)" }
if (-not $Testing) {
    $st = (Invoke-Haetty $exe @("status", "--json")).Out
    if ($st -match '"daemon_pid":\d+') { "note: a stable haetty daemon is running; open windows keep the old version until all are closed" }
}
Show-Suggestion
