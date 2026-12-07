# Self-test of install-stable.ps1 (Windows). Installs two commits under a prefix inside the test run directory
# (never the real %LOCALAPPDATA%; APPDATA, for the Start menu shortcut, points into the run too) and checks the
# read-only files (haetty-headless.exe among them), the `current` junction, --version, the shortcut, rollback,
# reinstall, that the user PATH and the real install folder are untouched, that a real prefix is refused, that no
# temporary worktree is left and that the run directory is removed after a run without failures.
#   $env:HAETTY_TEST_TMP = "$env:PUBLIC\haetty-test"; pwsh -File tools\test-install-stable.ps1 REF1 REF2
param(
    [Parameter(Mandatory, Position = 0)][string]$Ref1,
    [Parameter(Mandatory, Position = 1)][string]$Ref2
)
. (Join-Path $PSScriptRoot "..\scripts\test-guard.ps1")
foreach ($h in (Join-Path $PSScriptRoot "heavy.ps1")) { if (Test-Path $h) { . $h; break } }
if (-not (Get-Command Enter-HaettyHeavy -ErrorAction SilentlyContinue)) { Write-Host "test-install-stable.ps1: tools\heavy.ps1 not found"; exit 2 }
Enter-HaettyHeavy "test-install-stable.ps1 $args"   # at most two heavy jobs, Linux and Windows together (tools/heavy.ps1)
$run = Initialize-HaettyGuard -Name HAETTY_TEST_TMP
Set-HaettyClaudeGuard
$inst = Join-Path $PSScriptRoot "install-stable.ps1"
$repoRoot = (Resolve-Path (Join-Path $PSScriptRoot "..\..")).ProviderPath
$script:pass = 0; $script:fail = 0
function Ok([string]$m) { $script:pass++; "PASS $m" }
function Bad([string]$m, [string]$why) { $script:fail++; "FAIL ${m}: $why" }
function Inst([string[]]$a) {
    $out = & pwsh -NoProfile -ExecutionPolicy Bypass -File $inst @a 2>&1 | Out-String
    @{ rc = $LASTEXITCODE; out = $out }
}
function Get-StableVersion([string]$Exe) {
    $psi = New-Object System.Diagnostics.ProcessStartInfo $Exe
    $psi.ArgumentList.Add("--version")
    $psi.UseShellExecute = $false; $psi.CreateNoWindow = $true
    $psi.RedirectStandardOutput = $true; $psi.RedirectStandardError = $true
    foreach ($n in "HAETTY_INSTANCE", "CCTERM_INSTANCE") { [void]$psi.Environment.Remove($n) }
    $proc = [System.Diagnostics.Process]::Start($psi)
    $o = $proc.StandardOutput.ReadToEndAsync(); $e = $proc.StandardError.ReadToEndAsync()
    if (-not $proc.WaitForExit(30000)) { $proc.Kill(); [void]$proc.WaitForExit(5000) }
    [void][System.Threading.Tasks.Task]::WaitAll(@($o, $e), 5000)
    ($(if ($o.IsCompleted) { $o.Result } else { "" }) + $(if ($e.IsCompleted) { $e.Result } else { "" })).Trim()
}
function Get-CrateVersion([string]$Repo, [string]$c) {
    $in = $false
    foreach ($l in (git -C $Repo show "${c}:haetty/Cargo.toml")) {
        if ($l -match '^\s*\[') { $in = $l.Trim() -eq '[workspace.package]'; continue }
        if ($in -and $l -match '^version\s*=\s*"([^"]*)"') { return $Matches[1] }
    }
    ""
}
function Commit([string]$r) { "$(git -C $repoRoot rev-parse "$r^{commit}")".Trim() }
$realRoot = Join-Path $env:HAETTY_REAL_LOCALAPPDATA "Programs\haetty"
$realLnk = Join-Path $env:HAETTY_REAL_APPDATA "Microsoft\Windows\Start Menu\Programs\haetty.lnk"
$realState = { "{0}|{1}|{2}" -f (Test-Path $realRoot), (Test-Path $realLnk), [Environment]::GetEnvironmentVariable("PATH", "User") }
$before = & $realState
$savedAppData = $env:APPDATA
$c1 = Commit $Ref1; $c2 = Commit $Ref2
function Pinned([string]$r, [string]$c) {
    git -C $repoRoot rev-parse -q --verify "refs/tags/$r" | Out-Null
    if ($LASTEXITCODE -eq 0) { $r } else { $c }
}
$i1 = Pinned $Ref1 $c1; $i2 = Pinned $Ref2 $c2
$v1 = (Get-CrateVersion $repoRoot $c1) + "-" + $c1.Substring(0, 12); $v2 = (Get-CrateVersion $repoRoot $c2) + "-" + $c2.Substring(0, 12)
$P = Join-Path $run "local"; $Root = Join-Path $P "Programs\haetty"; $Cur = Join-Path $Root "current"
try {
    # 1. A real prefix is refused before anything is built or written.
    $r = Inst @("-Prefix", $env:HAETTY_REAL_LOCALAPPDATA, $i1)
    if ($r.rc -ne 0 -and $r.out -match "refusing" -and (& $realState) -eq $before) { Ok "real prefix refused, nothing written" } else { Bad "real prefix" "rc=$($r.rc) $($r.out)" }

    $clone = Join-Path $run "tagclone"
    Assert-HaettyPath $clone
    $head = Commit HEAD
    git clone -q --no-checkout $repoRoot $clone 2>&1 | Out-Null
    git -C $clone tag haetty-v9.9.9 $head 2>&1 | Out-Null
    $have = Get-CrateVersion $clone $head
    $out = & pwsh -NoProfile -ExecutionPolicy Bypass -File $inst -Repo $clone -Prefix $P haetty-v9.9.9 2>&1 | Out-String
    $rc = $LASTEXITCODE
    Remove-Item -LiteralPath $clone -Recurse -Force -ErrorAction SilentlyContinue
    if (-not $have) { Bad "tag/version mismatch" "no crate version read from the clone" }
    elseif ($rc -ne 0 -and $out -match "crate version is $([regex]::Escape($have)), not 9\.9\.9" -and $out -notmatch "(?m)^building" -and -not (Test-Path $Root)) { Ok "tag haetty-v9.9.9 on a $have commit refused before building" } else { Bad "tag/version mismatch" "rc=$rc $out" }
    if (-not (Test-Path -LiteralPath $clone)) { Ok "throwaway clone removed" } else { Bad "clone" "$clone is still there" }

    $env:APPDATA = Join-Path $run "roaming"; New-Item -ItemType Directory -Force $env:APPDATA | Out-Null
    # 2. First install.
    $r1 = Inst @("-Prefix", $P, $i1)
    if ($r1.rc -eq 0) { Ok "install $Ref1" } else { Bad "install $Ref1" "rc=$($r1.rc) $($r1.out)" }
    $files = Get-ChildItem (Join-Path $Root $v1) -File
    if ($files.Count -ge 4 -and -not ($files | Where-Object { -not $_.IsReadOnly })) { Ok ("files read-only: " + (($files.Name) -join " ")) } else { Bad "read-only" (($files | ForEach-Object { "$($_.Name)=$($_.IsReadOnly)" }) -join " ") }
    $hl = Get-Item -LiteralPath (Join-Path $Root "$v1\haetty-headless.exe") -ErrorAction SilentlyContinue
    if ($hl -and $hl.IsReadOnly) { Ok "haetty-headless.exe installed beside haetty.exe (read-only)" } else { Bad "haetty-headless.exe" "missing or writable in $(Join-Path $Root $v1)" }
    $j = Get-Item $Cur -Force
    if (($j.Attributes -band [IO.FileAttributes]::ReparsePoint) -and (Split-Path ([string]$j.Target) -Leaf) -eq $v1) { Ok "current -> $v1 (junction)" } else { Bad "junction" "$($j.Attributes) $($j.Target)" }
    $ver = Get-StableVersion (Join-Path $Cur "haetty.exe")
    if ($ver -match "commit $($c1.Substring(0,12)),.*instance stable\)") { Ok "--version: $ver" } else { Bad "--version" $ver }
    if ($r1.out -match "check: OK") { Ok "installer's own check OK" } else { Bad "installer check" $r1.out }
    $lnk = Join-Path $env:APPDATA "Microsoft\Windows\Start Menu\Programs\haetty.lnk"
    $t = (New-Object -ComObject WScript.Shell).CreateShortcut($lnk).TargetPath
    if ($t -eq (Join-Path $Cur "haetty.exe")) { Ok "Start menu shortcut -> current\haetty.exe" } else { Bad "shortcut" $t }
    if ($r1.out -match "PATH: not changed") { Ok "user PATH left alone in a test" } else { Bad "PATH" $r1.out }
    $rule = "Edit(//" + ($Root.Substring(0, 1).ToLower()) + "/" + ($Root.Substring(3) -replace '\\', '/') + "/**)"
    if ($r1.out.Contains($rule) -and $r1.out -match "blockWritesOutsideWorkingDirectories") { Ok "printed suggestion with $rule" } else { Bad "suggestion" "no $rule" }

    # 3. Second version.
    $r2 = Inst @("-Prefix", $P, $i2)
    $j = Get-Item $Cur -Force
    if ($r2.rc -eq 0 -and (Split-Path ([string]$j.Target) -Leaf) -eq $v2 -and (Test-Path (Join-Path $Root "$v1\haetty.exe"))) { Ok "install ${Ref2}: current -> $v2, $v1 kept" } else { Bad "install $Ref2" "rc=$($r2.rc) $($j.Target) $($r2.out)" }
    if ($r2.out -match "previous: $v1") { Ok "installer names the previous version" } else { Bad "previous" $r2.out }
    $hl = Get-Item -LiteralPath (Join-Path $Root "$v2\haetty-headless.exe") -ErrorAction SilentlyContinue
    if ($hl -and $hl.IsReadOnly) { Ok "haetty-headless.exe in $v2 (read-only)" } else { Bad "haetty-headless.exe $v2" "missing or writable" }
    $l = (Inst @("-Prefix", $P, "-List")).out
    if ($l -match "\* $v2" -and $l -match "  $v1") { Ok "-List marks $v2 active" } else { Bad "-List" $l }

    # 4. Rollback.
    $ra = Inst @("-Prefix", $P, "-Activate", $v1)
    $ver = Get-StableVersion (Join-Path $Cur "haetty.exe")
    if ($ra.rc -eq 0 -and $ver -match $c1.Substring(0, 12)) { Ok "-Activate ${v1}: rolled back ($ver)" } else { Bad "rollback" "rc=$($ra.rc) $ver" }
    $rx = Inst @("-Prefix", $P, "-Activate", "nonexistent")
    if ($rx.rc -ne 0) { Ok "unknown version refused" } else { Bad "unknown version" "accepted" }

    # 5. Reinstall: only activates.
    $r3 = Inst @("-Prefix", $P, $i2)
    if ($r3.out -match "already installed" -and (Split-Path ([string](Get-Item $Cur -Force).Target) -Leaf) -eq $v2) { Ok "reinstall ${Ref2}: activated, not copied again" } else { Bad "reinstall" $r3.out }
} finally {
    $env:APPDATA = $savedAppData
    if (Test-Path $Root) { Get-ChildItem $Root -Recurse -File -Force | ForEach-Object { $_.IsReadOnly = $false } }
}
if ((& $realState) -eq $before) { Ok "real %LOCALAPPDATA%\Programs\haetty, Start menu, user PATH unchanged" } else { Bad "real state" "changed" }
$wt = (git -C $repoRoot worktree list) -join "`n"
if ($wt -notmatch "haetty-install") { Ok "temporary worktrees removed" } else { Bad "worktrees" $wt }
$code = if ($script:fail) { 1 } else { 0 }
Complete-HaettyRun $code
if ($code -eq 0 -and -not $env:HAETTY_KEEP_RUN) {
    if (-not (Test-Path -LiteralPath $run)) { Ok "run directory removed" } else { Bad "run directory" "$run is still there"; $code = 1 }
}
"TOTAL install-stable.ps1: $script:pass passed, $script:fail failed"
exit $code
