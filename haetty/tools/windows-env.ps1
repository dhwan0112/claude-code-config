$script:HaettyRoot = (Resolve-Path (Join-Path $PSScriptRoot "..")).ProviderPath
$script:HaettyTarget = "x86_64-pc-windows-gnu"
. (Join-Path $script:HaettyRoot "scripts\test-guard.ps1")

function Get-HaettyToolsDir {
    if ($env:HAETTY_TOOLS) { return $env:HAETTY_TOOLS }
    Join-Path $env:USERPROFILE "haetty-tools"
}

function Get-HaettyRustVersion {
    if ($env:HAETTY_RUST_VERSION) { return $env:HAETTY_RUST_VERSION }
    $names = @(& rustup toolchain list 2>$null | ForEach-Object { ($_ -split '\s+')[0] })
    $both = $names | Where-Object { $_ -like '*-x86_64-pc-windows-gnu' } | ForEach-Object { $_ -replace '-x86_64-pc-windows-gnu$', '' } |
        Where-Object { $names -contains "$_-x86_64-pc-windows-msvc" }
    $versioned = @($both | Where-Object { $_ -match '^\d+\.\d+(\.\d+)?$' } | Sort-Object { [version]$_ } -Descending)
    if ($versioned.Count) { return $versioned[0] }
    if ($both -contains 'stable') { return 'stable' }
    $null
}

function Get-HaettyMingwTool([string]$Name) {
    $bin = if ($env:HAETTY_MINGW_BIN) { $env:HAETTY_MINGW_BIN } else { Join-Path (Get-HaettyToolsDir) "mingw64\bin" }
    foreach ($n in "x86_64-w64-mingw32-$Name.exe", "$Name.exe") {
        $p = Join-Path $bin $n
        if (Test-Path -LiteralPath $p) { return $p }
    }
    $null
}

function Set-HaettyBuildEnv {
    $tools = Get-HaettyToolsDir
    $zig = if ($env:HAETTY_ZIG_BIN) { $env:HAETTY_ZIG_BIN } else { Join-Path $tools "zig-x86_64-windows-0.15.2" }
    if (-not (Test-Path -LiteralPath (Join-Path $zig "zig.exe"))) {
        throw "windows-env: no zig.exe in $zig (Zig 0.15.2: docs/dev-commands.md, 'Building on Windows (without WSL)')"
    }
    $zv = (& (Join-Path $zig "zig.exe") version).Trim()
    if ($zv -ne "0.15.2") { throw "windows-env: $zig\zig.exe is $zv, libghostty-vt needs 0.15.2" }
    if (-not (Get-Command rustup -ErrorAction SilentlyContinue)) { throw "windows-env: rustup is not on PATH" }
    $v = Get-HaettyRustVersion
    $install = "rustup toolchain install <version>-x86_64-pc-windows-msvc --profile minimal -c clippy -c rustfmt -t x86_64-pc-windows-gnu; rustup toolchain install <version>-x86_64-pc-windows-gnu --profile minimal"
    if (-not $v) { throw "windows-env: no Rust version installed for both hosts: $install" }
    $tc = "$v-x86_64-pc-windows-msvc"; $linkTc = "$v-x86_64-pc-windows-gnu"
    if (-not (@(& rustup target list --installed --toolchain $tc 2>$null) -contains $script:HaettyTarget)) {
        throw "windows-env: $tc lacks the target $($script:HaettyTarget): rustup target add $($script:HaettyTarget) --toolchain $tc"
    }
    $env:RUSTUP_TOOLCHAIN = $tc
    $cargoBin = if ($env:CARGO_HOME) { Join-Path $env:CARGO_HOME "bin" } else { Join-Path $env:USERPROFILE ".cargo\bin" }
    $dropped = @()
    $kept = foreach ($d in ($env:PATH -split ';')) {
        if (-not $d) { continue }
        if ((Test-Path -LiteralPath (Join-Path $d "gcc.exe")) -or (Test-Path -LiteralPath (Join-Path $d "x86_64-w64-mingw32-gcc.exe")) -or
            (Test-Path -LiteralPath (Join-Path $d "zig.exe"))) { $dropped += $d; continue }
        $d
    }
    $sysroot = (& rustup run $linkTc rustc --print sysroot 2>$null)
    if (-not $sysroot) { throw "windows-env: $linkTc is not installed: $install" }
    $gnu = Join-Path $sysroot.Trim() "lib\rustlib\$($script:HaettyTarget)"
    $bin = Join-Path $gnu "bin\self-contained"; $lib = Join-Path $gnu "lib\self-contained"
    foreach ($f in (Join-Path $bin "x86_64-w64-mingw32-gcc.exe"), (Join-Path $bin "ld.exe"), (Join-Path $lib "libgcc.a")) {
        if (-not (Test-Path -LiteralPath $f)) { throw "windows-env: $f is missing (the rust-mingw part of $linkTc)" }
    }
    $as = Get-HaettyMingwTool as
    if (-not $as) { throw "windows-env: no as.exe (MinGW-w64, WinLibs) in $(Get-HaettyToolsDir)\mingw64\bin: dlltool needs it" }
    $env:PATH = (@($zig, $cargoBin, (Split-Path $as), $bin) + @($kept)) -join ';'
    $windres = Get-HaettyMingwTool windres
    if (-not $windres) { throw "windows-env: no windres.exe (MinGW-w64, WinLibs): haetty.exe would get no icon resource" }
    $env:WINDRES = $windres
    $env:CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER = Join-Path $bin "x86_64-w64-mingw32-gcc.exe"
    $env:CARGO_TARGET_X86_64_PC_WINDOWS_GNU_RUSTFLAGS = "-C link-self-contained=yes -C link-arg=-B$($bin -replace '\\', '/') -C link-arg=-L$($lib -replace '\\', '/')"
    $env:HAETTY_ZIG_BIN = $zig
    if (-not $env:CARGO_HOME) { $env:CARGO_HOME = Join-Path $env:USERPROFILE ".cargo" }
    if (-not $env:RUSTUP_HOME) { $env:RUSTUP_HOME = Join-Path $env:USERPROFILE ".rustup" }
    if (-not $env:ZIG_GLOBAL_CACHE_DIR) { $env:ZIG_GLOBAL_CACHE_DIR = Join-Path $env:LOCALAPPDATA "zig" }
    if (-not $env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR = Join-Path $script:HaettyRoot "target-win" }
    [pscustomobject]@{ Toolchain = "$tc, linker from $linkTc"; Zig = $zig; Rustc = (& rustc --version); TargetDir = $env:CARGO_TARGET_DIR; Dropped = $dropped }
}

function Get-HaettyLinuxCheckPackages {
    "haetty-startlock", "haetty-cc", "haetty-proto", "haetty-pty", "haetty-testkit", "haetty-update", "haetty-vt", "haetty-core",
    "haetty-daemon", "haetty-headless", "haetty-gui"
}

function Enter-HaettyLinuxCheckEnv {
    $triple = "x86_64-unknown-linux-gnu"
    $tc = $env:RUSTUP_TOOLCHAIN
    if (-not (@(& rustup target list --installed --toolchain $tc 2>$null) -contains $triple)) {
        throw "windows-env: $tc lacks the target ${triple}: rustup target add $triple --toolchain $tc"
    }
    $saved = @{}
    foreach ($k in "CARGO_TARGET_DIR", "CC_x86_64_unknown_linux_gnu", "AR_x86_64_unknown_linux_gnu", "CRATE_CC_NO_DEFAULTS") {
        $saved[$k] = [Environment]::GetEnvironmentVariable($k)
    }
    $env:CARGO_TARGET_DIR = "$($env:CARGO_TARGET_DIR)-linux"
    $dir = Join-Path $env:CARGO_TARGET_DIR "zig-cc"
    New-Item -ItemType Directory -Force $dir | Out-Null
    $zig = Join-Path $env:HAETTY_ZIG_BIN "zig.exe"
    Set-Content -LiteralPath (Join-Path $dir "cc.cmd") -Value "@echo off", "`"$zig`" cc -target x86_64-linux-gnu %*"
    Set-Content -LiteralPath (Join-Path $dir "ar.cmd") -Value "@echo off", "`"$zig`" ar %*"
    $env:CC_x86_64_unknown_linux_gnu = Join-Path $dir "cc.cmd"
    $env:AR_x86_64_unknown_linux_gnu = Join-Path $dir "ar.cmd"
    $env:CRATE_CC_NO_DEFAULTS = "1"
    $saved
}

function Exit-HaettyLinuxCheckEnv([hashtable]$Saved) {
    Restore-HaettyEnv $Saved
}

function Get-HaettyNativeOnlyPath {
    (($env:PATH -split ';') | Where-Object { $_ -and $_ -ne $env:HAETTY_ZIG_BIN }) -join ';'
}

function Enter-HaettyTestEnv {
    if (-not $env:HAETTY_TEST_TMP) { $env:HAETTY_TEST_TMP = Join-Path $env:PUBLIC "haetty-test" }
    $run = Initialize-HaettyGuard -Name HAETTY_TEST_TMP
    $env:HAETTY_TEST_TMP = $run
    Set-HaettyClaudeGuard
    $run
}
