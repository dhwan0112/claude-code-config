<#
  Builds haetty.exe and haetty-headless.exe on Windows without WSL (docs/dev-commands.md, "Building on Windows
  (without WSL)"); the tools and their folders: tools\windows-env.ps1. Takes one heavy slot (tools\heavy.ps1).

    pwsh -NoProfile -File tools\build.ps1                       # release
    pwsh -NoProfile -File tools\build.ps1 -Profile release,dist # both
    pwsh -NoProfile -File tools\build.ps1 -Profile debug -Tests # the debug build and the test executables

  Prints each executable's path, size and --version line. Exit code: cargo's (0 when everything built).
#>
param(
    [string[]]$Profile = @('release'),
    [switch]$Tests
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
    }
} finally { Exit-HaettyHeavy }
exit $rc
