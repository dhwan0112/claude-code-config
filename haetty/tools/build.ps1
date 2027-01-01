param(
    [string[]]$Profile = @('release'),
    [switch]$Tests,
    [switch]$UpdateTest
)
$ErrorActionPreference = "Stop"
$Profile = @($Profile | ForEach-Object { $_ -split ',' } | Where-Object { $_ })
foreach ($p in $Profile) { if ($p -notin 'release', 'dist', 'debug') { Write-Host "build.ps1: unknown profile $p (release, dist, debug)"; exit 2 } }
. (Join-Path $PSScriptRoot "windows-env.ps1")
. (Join-Path $PSScriptRoot "heavy.ps1")
Enter-HaettyHeavy "build.ps1 $($Profile -join ',')"
try {
    $e = Set-HaettyBuildEnv
    Write-Host "build: $($e.Rustc), toolchain $($e.Toolchain), zig $($e.Zig), target dir $($e.TargetDir)"
    foreach ($d in $e.Dropped) { Write-Host "build: left off PATH (gcc or zig): $d" }
    Set-Location $script:HaettyRoot
    $rc = 0
    if ($UpdateTest) {
        $Profile = @()
        $td = "$($env:CARGO_TARGET_DIR)-ut"
        $out = Join-Path $td "update-test"
        New-Item -ItemType Directory -Force $out | Out-Null
        $env:CARGO_TARGET_DIR = $td
        $env:CARGO_PROFILE_RELEASE_DEBUG = "0"
        $env:CARGO_PROFILE_RELEASE_STRIP = "symbols"
        $builds = @(@("0.90.0", "aaaaaaaaaaaa0000000000000000000000000000"), @("0.90.1", "bbbbbbbbbbbb0000000000000000000000000000"))
        foreach ($b in $builds) {
            $env:HAETTY_BUILD_VERSION = $b[0]; $env:HAETTY_BUILD_COMMIT = $b[1]
            & cargo build --release --target $script:HaettyTarget -p haetty-gui --features update-test
            if ($LASTEXITCODE -ne 0) { $rc = $LASTEXITCODE; break }
            Copy-Item -LiteralPath (Join-Path $td "$script:HaettyTarget\release\haetty.exe") (Join-Path $out "haetty-$($b[0]).exe") -Force
        }
        Remove-Item env:HAETTY_BUILD_VERSION, env:HAETTY_BUILD_COMMIT, env:CARGO_PROFILE_RELEASE_DEBUG, env:CARGO_PROFILE_RELEASE_STRIP -ErrorAction SilentlyContinue
        if ($rc -eq 0) {
            & cargo build --target $script:HaettyTarget -p haetty-update --example fake_release_server
            $rc = $LASTEXITCODE
            if ($rc -eq 0) { Copy-Item -LiteralPath (Join-Path $td "$script:HaettyTarget\debug\examples\fake_release_server.exe") $out -Force }
        }
        if ($rc -eq 0) { Write-Host "update-test: $out" }
    }
    foreach ($p in $Profile) {
        $sel = @(switch ($p) { 'release' { '--release' } 'dist' { '--profile'; 'dist' } default { } })
        & cargo build @sel --target $script:HaettyTarget -p haetty-gui -p haetty-headless
        if ($LASTEXITCODE -ne 0) { $rc = $LASTEXITCODE; break }
        if ($Tests) {
            & cargo test @sel --target $script:HaettyTarget --no-run
            if ($LASTEXITCODE -ne 0) { $rc = $LASTEXITCODE; break }
        }
        $dir = Join-Path $env:CARGO_TARGET_DIR "$script:HaettyTarget\$p"
        foreach ($n in "haetty.exe", "haetty-headless.exe") {
            $f = Join-Path $dir $n
            $psi = New-Object System.Diagnostics.ProcessStartInfo $f, "--version"
            $psi.UseShellExecute = $false; $psi.RedirectStandardOutput = $true; $psi.RedirectStandardError = $true
            $psi.Environment["HAETTY_INSTANCE"] = "dev"
            $pr = [System.Diagnostics.Process]::Start($psi)
            $so = $pr.StandardOutput.ReadToEndAsync(); $se = $pr.StandardError.ReadToEndAsync()
            if (-not $pr.WaitForExit(30000)) { $pr.Kill(); [void]$pr.WaitForExit(5000) }
            [void][System.Threading.Tasks.Task]::WaitAll(@($so, $se), 5000)
            $v = if ($so.IsCompleted) { $so.Result.Trim() } else { "" }; $er = if ($se.IsCompleted) { $se.Result.Trim() } else { "" }
            if (-not $v) { $v = "(no --version output, exit $($pr.ExitCode): $er)" }
            Write-Host ("{0}  {1,10} bytes  {2}" -f $f, (Get-Item -LiteralPath $f).Length, $v)
        }
        if ($p -ne 'debug') {
            $bash = @("C:\Program Files\Git\bin\bash.exe", (Get-Command bash -ErrorAction SilentlyContinue).Source) | Where-Object { $_ -and (Test-Path $_) } | Select-Object -First 1
            $objdump = Get-HaettyMingwTool objdump
            if (-not $bash -or -not $objdump) { Write-Host "build.ps1: the executables' DLL lists cannot be read (Git Bash '$bash', MinGW-w64 objdump '$objdump')"; $rc = 1; break }
            $env:HAETTY_SHAPE_ELF = "none"; $env:HAETTY_SHAPE_OBJDUMP = $objdump
            $env:HAETTY_SHAPE_EXE = ("haetty.exe", "haetty-headless.exe" | ForEach-Object { (Join-Path $dir $_) -replace '\\', '/' }) -join ' '
            try { & $bash tools/check-build-shape.sh } finally { Remove-Item env:HAETTY_SHAPE_ELF, env:HAETTY_SHAPE_OBJDUMP, env:HAETTY_SHAPE_EXE }
            if ($LASTEXITCODE -ne 0) { $rc = 1; break }
        }
    }
} finally { Exit-HaettyHeavy }
exit $rc
