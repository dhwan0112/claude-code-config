param([Parameter(Mandatory = $true)][string]$Exe)
. (Join-Path $PSScriptRoot "..\scripts\test-guard.ps1")
$run = Initialize-HaettyGuard -Name HAETTY_TEST_TMP
Set-HaettyClaudeGuard
$pass = 0; $fail = 0
function Ok([bool]$c, [string]$m) { if ($c) { $script:pass++; "PASS $m" } else { $script:fail++; "FAIL $m" } }
try {
    $F = Join-Path $run "dev-run"; Assert-HaettyPath $F
    $env:LOCALAPPDATA = "$F\local"; $env:APPDATA = "$F\roaming"
    Get-ChildItem env: | Where-Object { $_.Name -match '^HAETTY_' -and $_.Name -notmatch '^HAETTY_(REAL_.*|SSH_CONFIG|RUN|KEEP_RUN)$' } | ForEach-Object { Remove-Item "env:$($_.Name)" }
    New-Item -ItemType Directory -Force "$F\local\haetty-dev\bin", "$F\roaming\haetty-dev" | Out-Null
    Copy-Item $Exe "$F\local\haetty-dev\bin\haetty.exe"
    $D = Join-Path $PSScriptRoot "dev-run.ps1"
    $sid = [System.Security.Principal.WindowsIdentity]::GetCurrent().User.Value
    function Run { $o = & pwsh -NoProfile -File $D -NoBuild -Check 2>&1 | Out-String; @{ rc = $LASTEXITCODE; out = $o } }
    function Refused([string]$name, [string]$value) {
        Set-Item "env:$name" $value; $r = Run; Remove-Item "env:$name"
        ($r.rc -eq 3) -and ($r.out -match 'REFUSED')
    }
    $r = Run
    Ok ($r.rc -eq 0) "checks pass with nothing shared (exit $($r.rc))"
    Ok ($r.out -match [regex]::Escape("\\.\pipe\haetty-dev-$sid") -and $r.out -match [regex]::Escape("\\.\pipe\haetty-$sid")) "pipe: dev and stable both shown"
    Ok ($r.out -match [regex]::Escape("$F\local\haetty-dev") -and $r.out -match 'instance dev') "state haetty-dev; the build reports instance dev"
    Ok (Refused "HAETTY_STATE_DIR" "$F\local\haetty") "refused: HAETTY_STATE_DIR = the stable state directory"
    Ok (Refused "HAETTY_CONFIG_DIR" "$F\roaming\haetty\sub") "refused: HAETTY_CONFIG_DIR inside the stable config directory"
    Ok (Refused "HAETTY_LOG_FILE" "$F\local\Programs\haetty\x.log") "refused: a path in the stable install"
    "theme = $F\roaming\haetty\themes\mine" | Set-Content "$F\roaming\haetty-dev\config"
    $r = Run; Ok ($r.rc -eq 3 -and $r.out -match 'names') "refused: the dev config names a stable path"
    Remove-Item "$F\roaming\haetty-dev\config"

    $ps5 = Join-Path $env:SystemRoot "System32\WindowsPowerShell\v1.0\powershell.exe"
    New-Item -ItemType Directory -Force "$F\fake-local\haetty-dev\bin", "$F\fake-roaming\haetty-dev" | Out-Null
    $fakeCs = "$F\fake.cs"
    $fakeBin = "$F\fake-local\haetty-dev\bin\haetty.exe"
    [IO.File]::WriteAllText($fakeCs, @'
using System;
using System.IO;
using System.IO.Pipes;
using System.Reflection;
using System.Threading;
class P {
    static int Main(string[] args) {
        if (args.Length > 0 && args[0] == "--version") {
            Console.WriteLine("haetty 0.0.0-test (instance dev)");
            if (Environment.GetEnvironmentVariable("HAETTY_TEST_RENAME_SELF") == "1") {
                var me = Assembly.GetExecutingAssembly().Location;
                File.Move(me, me + ".gone");
            }
            return 0;
        }
        var sock = Environment.GetEnvironmentVariable("HAETTY_SOCKET") ?? "";
        var name = Path.GetFileName(sock);
        if (string.IsNullOrEmpty(name)) return 2;
        using (var s = new NamedPipeServerStream(name, PipeDirection.InOut, 1)) {
            Thread.Sleep(1500);
        }
        return 0;
    }
}
'@)
    & $ps5 -NoProfile -NonInteractive -Command "Add-Type -TypeDefinition ([IO.File]::ReadAllText('$fakeCs')) -ReferencedAssemblies System.Core -OutputAssembly '$fakeBin' -OutputType WindowsApplication" | Out-Null
    $env:LOCALAPPDATA = "$F\fake-local"; $env:APPDATA = "$F\fake-roaming"
    $env:HAETTY_SOCKET = "\\.\pipe\haetty-dev-test-$PID"
    $o5 = & $ps5 -NoProfile -NonInteractive -ExecutionPolicy Bypass -File $D -NoBuild 2>&1 | Out-String
    $rc5 = $LASTEXITCODE
    if ($o5 -match 'started: dev window pid (\d+)') {
        $fpid = [int]$Matches[1]
        $fp = Get-Process -Id $fpid -ErrorAction SilentlyContinue
        if ($fp) { [void]$fp.WaitForExit(5000) }
    }
    Ok ($rc5 -eq 0 -and $o5 -match 'started: dev window pid \d+') "Windows PowerShell 5.1 starts -NoBuild with no extra arguments (exit $rc5)"

    $env:HAETTY_TEST_RENAME_SELF = "1"
    $oFail = & $ps5 -NoProfile -NonInteractive -ExecutionPolicy Bypass -File $D -NoBuild 2>&1 | Out-String
    $rcFail = $LASTEXITCODE
    Remove-Item env:HAETTY_TEST_RENAME_SELF -ErrorAction SilentlyContinue
    Ok ($rcFail -eq 4 -and $oFail -match 'dev-run: cannot start ' -and $oFail -notmatch 'pipe did not appear') "failed Start-Process stops with the real start error (exit $rcFail)"
} catch {
    $fail++
    "FAIL unhandled error: $_"
} finally {
    if ($fail -eq 0 -and -not $env:HAETTY_KEEP_RUN -and $run -and (Test-Path -LiteralPath $run)) {
        Remove-Item -LiteralPath $run -Recurse -Force -ErrorAction SilentlyContinue
    }
}
"TOTAL dev-run.ps1: $pass passed, $fail failed"
exit $fail
