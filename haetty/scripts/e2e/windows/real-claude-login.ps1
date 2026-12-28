param(
    [Parameter(Mandatory = $true)][string]$Exe,
    [string]$Claude = "",
    [int]$Secs = 0
)
$env:HAETTY_E2E_QUIET = "1"
. (Join-Path $PSScriptRoot "lib.ps1")
. (Join-Path $PSScriptRoot "own.ps1")
. (Join-Path $PSScriptRoot "real-claude.ps1")

$W = New-HaettyRun "loginrun" -NoDesktop
if (-not $W) { throw "real-claude-login.ps1: no run folder (lib.ps1 failed)" }
Set-HaettyClaudeGuard

$utf8NoBom = New-Object Text.UTF8Encoding $false
$script:RunStart = (Get-Date).AddSeconds(-2)
$script:Held = @{}

function Write-Lf([string]$Path, [string]$Text) {
    $parent = Split-Path -Parent $Path
    if ($parent) { New-Item -ItemType Directory -Force $parent | Out-Null }
    [IO.File]::WriteAllText($Path, ($Text -replace "`r`n", "`n"), $utf8NoBom)
}

function Store-Held([System.Diagnostics.Process]$Proc) {
    if (-not $Proc) { return }
    if ($script:Held.ContainsKey($Proc.Id)) {
        if (-not [object]::ReferenceEquals($script:Held[$Proc.Id], $Proc)) { try { $Proc.Dispose() } catch {} }
        return
    }
    $script:Held[$Proc.Id] = $Proc
}

function Hold-Mine([int]$PidVal, [string]$WantPath = "") {
    if ($PidVal -le 0 -or $PidVal -eq $PID) { return $null }
    if ($script:Held.ContainsKey($PidVal)) { return $script:Held[$PidVal] }
    $pr = if ($WantPath) {
        Hold-Process $PidVal $script:RunStart -Path $WantPath
    } else {
        Hold-Process $PidVal $script:RunStart
    }
    if ($pr) { Store-Held $pr }
    $pr
}

function Hold-Kids([int]$ParentPid) {
    if (-not $script:Held.ContainsKey($ParentPid)) { return }
    $parent = $script:Held[$ParentPid]
    try { if ($parent.HasExited) { return } } catch { return }
    $rows = @(Get-CimInstance Win32_Process -ErrorAction SilentlyContinue)
    foreach ($kid in @(Hold-Children $parent $rows)) { Store-Held $kid }
}

function Hold-RunTree {
    $rows = @(Get-CimInstance Win32_Process -ErrorAction SilentlyContinue)
    foreach ($row in @($rows | Where-Object { $_.ExecutablePath -and $_.ExecutablePath.StartsWith("$W\", [StringComparison]::OrdinalIgnoreCase) })) {
        [void](Hold-Mine ([int]$row.ProcessId))
    }
    foreach ($keyPid in @($script:Held.Keys)) {
        Hold-Kids $keyPid
    }
}

function Stop-AllHeld {
    Hold-RunTree
    foreach ($procObj in @($script:Held.Values)) {
        try {
            if (-not $procObj.HasExited) {
                $procObj.Kill()
                [void]$procObj.WaitForExit(5000)
            }
        } catch {}
    }
}

function Alive-Held {
    $out = @()
    foreach ($procObj in @($script:Held.Values)) {
        try {
            $procObj.Refresh()
            if (-not $procObj.HasExited) { $out += $procObj.Id }
        } catch {}
    }
    $out
}

function Invoke-Bounded([string]$FileName, [string[]]$ArgList, [string]$WorkDir, [int]$TimeoutMs = 20000, [hashtable]$ExtraEnv = @{}) {
    $psi = New-Object System.Diagnostics.ProcessStartInfo
    $psi.FileName = $FileName
    foreach ($argItem in $ArgList) { [void]$psi.ArgumentList.Add($argItem) }
    if ($WorkDir) { $psi.WorkingDirectory = $WorkDir }
    $psi.UseShellExecute = $false
    $psi.CreateNoWindow = $true
    $psi.RedirectStandardOutput = $true
    $psi.RedirectStandardError = $true
    $psi.StandardOutputEncoding = $utf8NoBom
    $psi.StandardErrorEncoding = $utf8NoBom
    foreach ($ek in $ExtraEnv.Keys) {
        if ($null -eq $ExtraEnv[$ek]) { [void]$psi.Environment.Remove($ek) }
        else { $psi.Environment[$ek] = [string]$ExtraEnv[$ek] }
    }
    $proc = [System.Diagnostics.Process]::Start($psi)
    try {
        $outTask = $proc.StandardOutput.ReadToEndAsync()
        $errTask = $proc.StandardError.ReadToEndAsync()
        $done = $proc.WaitForExit($TimeoutMs)
        if (-not $done) {
            try { $proc.Kill() } catch {}
            [void]$proc.WaitForExit(5000)
            return [pscustomobject]@{ Rc = -1; Out = ""; Err = "timed out after $TimeoutMs ms" }
        }
        $outTxt = if ($outTask.Wait(5000)) { [string]$outTask.Result } else { "" }
        $errTxt = if ($errTask.Wait(5000)) { [string]$errTask.Result } else { "" }
        [pscustomobject]@{ Rc = $proc.ExitCode; Out = $outTxt; Err = $errTxt }
    } finally {
        $proc.Dispose()
    }
}

$BinExe = "$W\bin\haetty.exe"

function Run-Haetty([string[]]$Arguments, [string]$WorkDir = $W, [int]$TimeoutMs = 20000) {
    Invoke-Bounded $BinExe $Arguments $WorkDir $TimeoutMs @{ HAETTY_LOG = "warn"; HAETTY_LOG_FILE = $null }
}

function Get-DaemonPid {
    $res = Run-Haetty @("status", "--json") $W 10000
    if ($res.Rc -ne 0 -or -not $res.Out) { return 0 }
    try {
        $st = $res.Out | ConvertFrom-Json
        if ($null -ne $st.daemon_pid -and [int]$st.daemon_pid -gt 0) {
            $dp = [int]$st.daemon_pid
            [void](Hold-Mine $dp $BinExe)
            return $dp
        }
    } catch {}
    0
}

function Wait-Cond([int]$LimitSec, [scriptblock]$Cond) {
    $deadline = (Get-Date).AddSeconds($LimitSec)
    while ((Get-Date) -lt $deadline) {
        if (& $Cond) { return $true }
        Start-Sleep -Milliseconds 150
    }
    [bool](& $Cond)
}

$fakeLoginSrc = @'
using System;
using System.IO;
using System.Runtime.InteropServices;
using System.Text;
using System.Threading;
public static class FakeLoginWorker {
  [DllImport("kernel32.dll")] static extern IntPtr GetStdHandle(int n);
  [DllImport("kernel32.dll")] static extern bool GetConsoleMode(IntPtr h, out uint m);
  [DllImport("kernel32.dll")] static extern bool SetConsoleMode(IntPtr h, uint m);
  public static int Main(string[] a) {
    Encoding u = new UTF8Encoding(false);
    Console.OutputEncoding = u;
    IntPtr h = GetStdHandle(-11); uint m;
    if (GetConsoleMode(h, out m)) SetConsoleMode(h, m | 0x0004);
    string cfgDir = Environment.GetEnvironmentVariable("CLAUDE_CONFIG_DIR") ?? "";
    string homeDir = Environment.GetEnvironmentVariable("USERPROFILE") ?? "";
    if (cfgDir.Length > 0) {
      Directory.CreateDirectory(cfgDir);
      File.WriteAllText(Path.Combine(cfgDir, "login-state.json"), "{\"awaitingLogin\":true,\"args\":" + a.Length + "}\n", u);
    }
    if (homeDir.Length > 0 && Directory.Exists(homeDir)) {
      File.WriteAllText(Path.Combine(homeDir, ".claude-login-probe"), "isolated\n", u);
    }
    Console.Write("\u001b[2J\u001b[HWelcome to Claude Code\r\nSign in required (unanswered worker probe)\r\ncwd: " + Environment.CurrentDirectory + "\r\n");
    Console.Out.Flush();
    Thread.Sleep(120000);
    return 0;
  }
}
'@

try {
    if (-not (Test-Path -LiteralPath $Exe -PathType Leaf)) {
        throw "real-claude-login.ps1: missing -Exe $Exe"
    }
    $origExe = (Resolve-Path -LiteralPath $Exe).ProviderPath
    foreach ($dirPath in "$W\bin", "$W\proj", "$W\home", "$W\claude", "$W\cfg", "$W\state") {
        New-Item -ItemType Directory -Force $dirPath | Out-Null
    }
    Copy-Item -LiteralPath $origExe $BinExe -Force -ErrorAction Stop
    $origHl = Join-Path (Split-Path $origExe) "haetty-headless.exe"
    if (Test-Path -LiteralPath $origHl -PathType Leaf) {
        Copy-Item -LiteralPath $origHl "$W\bin\haetty-headless.exe" -Force -ErrorAction Stop
    }

    $env:HAETTY_INSTANCE = "dev"
    $env:HAETTY_SOCKET = "\\.\pipe\haetty-e2e-login-$PID"
    $env:HAETTY_STATE_DIR = "$W\state"
    $env:HAETTY_CONFIG_DIR = "$W\cfg"
    $env:HOME = "$W\home"
    $env:USERPROFILE = "$W\home"
    $env:CLAUDE_CONFIG_DIR = "$W\claude"
    $env:DISABLE_AUTOUPDATER = "1"
    $env:CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC = "1"
    $env:GIT_CONFIG_NOSYSTEM = "1"
    $env:GIT_CONFIG_GLOBAL = "NUL"

    $usingFake = (-not $Claude)
    if ($usingFake) {
        $verDir = "$W\share\claude\versions"
        New-Item -ItemType Directory -Force $verDir | Out-Null
        $verBin = "$verDir\9.9.9"
        Write-Lf "$W\fake-login.cs" $fakeLoginSrc
        $ps5 = Join-Path $env:SystemRoot "System32\WindowsPowerShell\v1.0\powershell.exe"
        $comp = Invoke-Bounded $ps5 @(
            "-NoProfile", "-NonInteractive", "-Command",
            "Add-Type -TypeDefinition ([IO.File]::ReadAllText('$W\fake-login.cs')) -OutputAssembly '$W\fake-login.exe' -OutputType ConsoleApplication"
        ) $W 60000
        if ($comp.Rc -ne 0 -or -not (Test-Path -LiteralPath "$W\fake-login.exe" -PathType Leaf)) {
            throw "real-claude-login.ps1: failed to build fake login binary: $($comp.Err)"
        }
        Move-Item -LiteralPath "$W\fake-login.exe" -Destination $verBin -Force
        $claudeTarget = $verBin
        $effSecs = if ($Secs -gt 0) { $Secs } else { 3 }
    } else {
        if (-not (Test-Path -LiteralPath $Claude -PathType Leaf)) {
            Write-Host "SKIP real-claude-login.ps1: no $Claude"
            exit 0
        }
        $claudeTarget = (Resolve-Path -LiteralPath $Claude).ProviderPath
        $effSecs = if ($Secs -gt 0) { $Secs } else { 25 }
    }

    $linkedClaude = Get-RealClaudePath $claudeTarget
    if ((Split-Path -Leaf $linkedClaude) -in "claude", "claude.exe", "claude.cmd", "claude.bat") {
        Ok "worker binary linked inside run folder as $(Split-Path -Leaf $linkedClaude)"
    } else {
        Bad "claude link" $linkedClaude
    }

    Write-Lf "$W\cfg\config" "worker-command = $linkedClaude`nobserve-workers = true`n"

    $repoDir = "$W\proj"
    foreach ($gitArgs in @(
        @("-C", $repoDir, "init", "-q", "-b", "main"),
        @("-C", $repoDir, "add", "."),
        @("-C", $repoDir, "-c", "user.name=t", "-c", "user.email=t@example.invalid", "-c", "commit.gpgsign=false", "commit", "-qm", "one")
    )) {
        if ($gitArgs[2] -ceq "add") { Write-Lf "$repoDir\a.txt" "one`n" }
        $gr = Invoke-Bounded "git" $gitArgs $repoDir 15000
        if ($gr.Rc -ne 0) { throw "git setup failed: $($gr.Err)" }
    }

    $dPsi = New-Object System.Diagnostics.ProcessStartInfo
    $dPsi.FileName = $BinExe
    [void]$dPsi.ArgumentList.Add("daemon")
    $dPsi.WorkingDirectory = $W
    $dPsi.UseShellExecute = $false
    $dPsi.CreateNoWindow = $true
    $dPsi.Environment["HAETTY_LOG"] = "warn"
    $dPsi.Environment["HAETTY_LOG_FILE"] = "$W\daemon.log"
    $dProc = [System.Diagnostics.Process]::Start($dPsi)
    Store-Held $dProc

    $pipeReady = Wait-Cond 15 { (Get-DaemonPid) -gt 0 }
    if ($pipeReady) {
        Ok "windowless dev daemon listening on $($env:HAETTY_SOCKET)"
    } else {
        Bad "daemon start" "pipe did not come up within 15 s"
    }

    $tn = Run-Haetty @("task", "new", "--title", "login check") $repoDir 25000
    $tnText = ($tn.Out + "`n" + $tn.Err).Trim()
    Write-Host "task new: $tnText"
    $sid = ""
    if ($tnText -match 'session\s+([^\s,;]+)') { $sid = $Matches[1] }
    $stRes = Run-Haetty @("status", "--json") $repoDir 10000
    $workerPid = 0
    if ($sid -and $stRes.Rc -eq 0 -and $stRes.Out) {
        $stObj = $stRes.Out | ConvertFrom-Json
        $sess = @($stObj.sessions | Where-Object { $_.id -ceq $sid }) | Select-Object -First 1
        if ($sess -and $sess.pid) {
            $workerPid = [int]$sess.pid
            [void](Hold-Mine $workerPid)
        }
    }
    Hold-RunTree
    if ($tn.Rc -eq 0 -and $sid -and $workerPid -gt 0) {
        Ok "task new started unanswered worker session $sid (pid $workerPid)"
    } else {
        Bad "task new" "rc=$($tn.Rc) sid='$sid' pid=$workerPid out='$tnText'"
    }

    Start-Sleep -Seconds $effSecs

    $scrRes = Run-Haetty @("screen", $sid) $repoDir 15000
    $scrTxt = ($scrRes.Out + "`n" + $scrRes.Err).Trim()
    if ($scrRes.Rc -eq 0 -and $scrTxt.Length -gt 0 -and ((-not $usingFake) -or $scrTxt.Contains("Sign in required"))) {
        Ok "haetty screen observed unanswered worker output after $effSecs s"
    } else {
        Bad "screen" "rc=$($scrRes.Rc) text='$scrTxt'"
    }

    $evRes = Run-Haetty @("events") $repoDir 15000
    $evTxt = ($evRes.Out + "`n" + $evRes.Err).Trim()
    if ($evRes.Rc -eq 0 -and $evTxt.Contains($sid)) {
        Ok "haetty events recorded session $sid lifecycle"
    } else {
        Bad "events" "rc=$($evRes.Rc) text='$evTxt'"
    }

    $wkRes = Run-Haetty @("workers") $repoDir 15000
    $wkTxt = ($wkRes.Out + "`n" + $wkRes.Err).Trim()
    if ($wkRes.Rc -eq 0 -and $wkTxt.Contains("login check")) {
        Ok "haetty workers listed 'login check' worker"
    } else {
        Bad "workers" "rc=$($wkRes.Rc) text='$wkTxt'"
    }

    $isoFiles = @(
        Get-ChildItem -LiteralPath "$W\claude", "$W\home" -Recurse -Force -ErrorAction SilentlyContinue |
        Where-Object { -not $_.PSIsContainer }
    )
    if ($usingFake) {
        if ($isoFiles.Count -ge 2) {
            Ok "worker wrote state inside isolated run folders ($($isoFiles.Count) file(s) in claude/home)"
        } else {
            Bad "isolated files" "count=$($isoFiles.Count)"
        }
    } else {
        Write-Host "INFO isolated files under claude/home: $($isoFiles.Count)"
    }

    Assert-HaettyPath $env:HOME
    Assert-HaettyPath $env:USERPROFILE
    Assert-HaettyPath $env:CLAUDE_CONFIG_DIR
    if ($env:HOME.StartsWith("$W\", [StringComparison]::OrdinalIgnoreCase) -and
        $env:USERPROFILE.StartsWith("$W\", [StringComparison]::OrdinalIgnoreCase) -and
        $env:CLAUDE_CONFIG_DIR.StartsWith("$W\", [StringComparison]::OrdinalIgnoreCase)) {
        Ok "HOME, USERPROFILE, and CLAUDE_CONFIG_DIR point strictly inside the isolated run folder"
    } else {
        Bad "isolation" "HOME=$($env:HOME) USERPROFILE=$($env:USERPROFILE) CLAUDE_CONFIG_DIR=$($env:CLAUDE_CONFIG_DIR)"
    }
} catch {
    Bad "script error" "$($_.InvocationInfo.ScriptName):$($_.InvocationInfo.ScriptLineNumber): $($_.Exception.Message)"
} finally {
    Stop-AllHeld
    Start-Sleep -Milliseconds 400
    $alive = @(Alive-Held)
    $liveD = Get-DaemonPid
    if ($alive.Count -eq 0 -and $liveD -eq 0) {
        Ok "no process of this run is left"
    } else {
        Bad "leftovers" "held=$($alive -join ',') daemon=$liveD"
    }
    foreach ($procObj in @($script:Held.Values)) {
        try { $procObj.Dispose() } catch {}
    }
}
Total "real-claude-login (Windows)"
Complete-HaettyRun (Get-HaettyFailed)
exit (Get-HaettyFailed)
