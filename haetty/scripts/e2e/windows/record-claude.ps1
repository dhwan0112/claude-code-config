param(
    [Parameter(Mandatory = $true)][string]$Exe,
    [string]$Headless = "",
    [string]$Claude = "",
    [string]$Out = ""
)
$env:HAETTY_E2E_QUIET = "1"
. (Join-Path $PSScriptRoot "lib.ps1")
. (Join-Path $PSScriptRoot "own.ps1")

$W = New-HaettyRun "recclaude" -NoDesktop
if (-not $W) { throw "record-claude.ps1: no run folder (lib.ps1 failed)" }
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

function Hold-Mine([int]$PidVal) {
    if ($PidVal -le 0 -or $PidVal -eq $PID) { return $null }
    if ($script:Held.ContainsKey($PidVal)) { return $script:Held[$PidVal] }
    $pr = Hold-Process $PidVal $script:RunStart
    if ($pr) { Store-Held $pr }
    $pr
}

function Hold-RunTree {
    $rows = @(Get-CimInstance Win32_Process -ErrorAction SilentlyContinue)
    foreach ($row in @($rows | Where-Object { $_.ExecutablePath -and $_.ExecutablePath.StartsWith("$W\", [StringComparison]::OrdinalIgnoreCase) })) {
        [void](Hold-Mine ([int]$row.ProcessId))
    }
    foreach ($parentObj in @($script:Held.Values)) {
        try { if ($parentObj.HasExited) { continue } } catch { continue }
        foreach ($kid in @(Hold-Children $parentObj $rows)) { Store-Held $kid }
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

function Invoke-Bounded([string]$FileName, [string[]]$ArgList, [string]$WorkDir, [int]$TimeoutMs = 95000, [hashtable]$ExtraEnv = @{}, [string[]]$RemoveEnv = @()) {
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
    foreach ($rk in $RemoveEnv) { [void]$psi.Environment.Remove($rk) }
    foreach ($ek in $ExtraEnv.Keys) {
        if ($null -eq $ExtraEnv[$ek]) { [void]$psi.Environment.Remove($ek) }
        else { $psi.Environment[$ek] = [string]$ExtraEnv[$ek] }
    }
    $proc = [System.Diagnostics.Process]::Start($psi)
    Store-Held $proc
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
    } finally {}
}

function Find-Bytes([byte[]]$Haystack, [byte[]]$Needle) {
    if ($Needle.Length -eq 0 -or $Haystack.Length -lt $Needle.Length) { return @() }
    $hits = New-Object System.Collections.Generic.List[int]
    $limit = $Haystack.Length - $Needle.Length
    $idx = 0
    while ($idx -le $limit) {
        $matched = $true
        for ($j = 0; $j -lt $Needle.Length; $j++) {
            if ($Haystack[$idx + $j] -ne $Needle[$j]) { $matched = $false; break }
        }
        if ($matched) {
            $hits.Add($idx)
            $idx += $Needle.Length
        } else {
            $idx++
        }
    }
    $hits.ToArray()
}

function Replace-ByteSlice([byte[]]$Data, [byte[]]$Needle, [byte[]]$Repl, [ref]$Counter) {
    $positions = @(Find-Bytes $Data $Needle)
    if ($positions.Count -eq 0) { return ,$Data }
    $Counter.Value += $positions.Count
    $ms = New-Object System.IO.MemoryStream
    $cursor = 0
    foreach ($pos in $positions) {
        if ($pos -gt $cursor) { $ms.Write($Data, $cursor, $pos - $cursor) }
        $ms.Write($Repl, 0, $Repl.Length)
        $cursor = $pos + $Needle.Length
    }
    if ($cursor -lt $Data.Length) { $ms.Write($Data, $cursor, $Data.Length - $cursor) }
    ,$ms.ToArray()
}

$fakeRecorderSrc = @'
using System;
using System.IO;
using System.Runtime.InteropServices;
using System.Text;
public static class FakeClaudeTui {
  [DllImport("kernel32.dll")] static extern IntPtr GetStdHandle(int n);
  [DllImport("kernel32.dll")] static extern bool GetConsoleMode(IntPtr h, out uint m);
  [DllImport("kernel32.dll")] static extern bool SetConsoleMode(IntPtr h, uint m);
  [DllImport("kernel32.dll", CharSet = CharSet.Unicode)] static extern bool ReadConsoleW(IntPtr h, [Out] char[] b, uint n, out uint got, IntPtr ctl);
  public static int Main(string[] a) {
    Encoding u = new UTF8Encoding(false);
    Console.InputEncoding = u;
    Console.OutputEncoding = u;
    IntPtr ho = GetStdHandle(-11); uint mo;
    if (GetConsoleMode(ho, out mo)) SetConsoleMode(ho, mo | 0x0004);
    IntPtr hi = GetStdHandle(-10); uint mi;
    bool keys = GetConsoleMode(hi, out mi);
    if (keys) SetConsoleMode(hi, (mi & ~0x0007u) | 0x0200u);
    string nf = Environment.GetEnvironmentVariable("CLAUDE_CODE_NO_FLICKER") ?? "0";
    string key = Environment.GetEnvironmentVariable("ANTHROPIC_API_KEY") ?? "";
    string cwd = Environment.CurrentDirectory;
    if (nf == "1") Console.Write("\u001b[?1049h");
    Console.Write("\u001b[2J\u001b[HClaude TUI fake (nf=" + nf + ") cwd=" + cwd + " key=" + key + "\r\n> ");
    Console.Out.Flush();
    Stream sin = Console.OpenStandardInput();
    byte[] buf = new byte[256];
    char[] wide = new char[256];
    string held = "";
    int ctrlC = 0;
    while (true) {
      string chunk;
      if (keys) {
        uint got;
        if (!ReadConsoleW(hi, wide, (uint)wide.Length, out got, IntPtr.Zero) || got == 0) break;
        chunk = held + new string(wide, 0, (int)got);
        held = "";
        if (Char.IsHighSurrogate(chunk[chunk.Length - 1])) {
          held = chunk.Substring(chunk.Length - 1);
          chunk = chunk.Substring(0, chunk.Length - 1);
        }
      } else {
        int n = sin.Read(buf, 0, buf.Length);
        if (n <= 0) break;
        chunk = u.GetString(buf, 0, n);
      }
      foreach (char c in chunk) {
        if (c == (char)3) {
          ctrlC++;
          if (ctrlC >= 2) {
            if (nf == "1") Console.Write("\u001b[?1049l");
            Console.Write("\r\nbye\r\n");
            Console.Out.Flush();
            return 0;
          }
        }
      }
      Console.Write(chunk);
      Console.Out.Flush();
    }
    if (nf == "1") Console.Write("\u001b[?1049l");
    return 0;
  }
}
'@

try {
    if (-not (Test-Path -LiteralPath $Exe -PathType Leaf)) {
        throw "record-claude.ps1: missing -Exe $Exe"
    }
    $origExe = (Resolve-Path -LiteralPath $Exe).ProviderPath
    if (-not $Headless) { $Headless = Join-Path (Split-Path $origExe) "haetty-headless.exe" }
    if (-not (Test-Path -LiteralPath $Headless -PathType Leaf)) {
        throw "record-claude.ps1: missing haetty-headless.exe at $Headless"
    }
    $origHl = (Resolve-Path -LiteralPath $Headless).ProviderPath

    $OutDir = if ($Out) { Assert-HaettyPath $Out; $Out } else { "$W\out" }
    $HomeDir = "$W\home"
    $ProjDir = "$W\project"
    foreach ($dirPath in "$W\bin", "$HomeDir\.claude", $ProjDir, $OutDir) {
        New-Item -ItemType Directory -Force $dirPath | Out-Null
    }
    Copy-Item -LiteralPath $origExe "$W\bin\haetty.exe" -Force -ErrorAction Stop
    Copy-Item -LiteralPath $origHl "$W\bin\haetty-headless.exe" -Force -ErrorAction Stop
    $HlBin = "$W\bin\haetty-headless.exe"

    $usingFake = (-not $Claude)
    if ($usingFake) {
        Write-Lf "$W\fake-tui.cs" $fakeRecorderSrc
        $ps5 = Join-Path $env:SystemRoot "System32\WindowsPowerShell\v1.0\powershell.exe"
        $comp = Invoke-Bounded $ps5 @(
            "-NoProfile", "-NonInteractive", "-Command",
            "Add-Type -TypeDefinition ([IO.File]::ReadAllText('$W\fake-tui.cs')) -OutputAssembly '$W\bin\fake-claude-tui.exe' -OutputType ConsoleApplication"
        ) $W 60000
        if ($comp.Rc -ne 0 -or -not (Test-Path -LiteralPath "$W\bin\fake-claude-tui.exe" -PathType Leaf)) {
            throw "record-claude.ps1: failed to build fake TUI binary: $($comp.Err)"
        }
        $claudeBin = "$W\bin\fake-claude-tui.exe"
        $idleStart = "400 10000"
        $idleStep = "250 5000"
    } else {
        if (-not (Test-Path -LiteralPath $Claude -PathType Leaf)) {
            Write-Host "SKIP record-claude.ps1: no $Claude"
            exit 0
        }
        $claudeBin = (Resolve-Path -LiteralPath $Claude).ProviderPath
        $idleStart = "3000 60000"
        $idleStep = "800 5000"
    }

    $pJson = $ProjDir.Replace('\', '\\')
    $approvedSuffix = "FAKEKEY0000"
    $claudeJson = "{`"hasCompletedOnboarding`":true,`"theme`":`"dark`",`"customApiKeyResponses`":{`"approved`":[`"$approvedSuffix`"],`"rejected`":[]},`"projects`":{`"$pJson`":{`"hasTrustDialogAccepted`":true,`"hasCompletedProjectOnboarding`":true}}}`n"
    Write-Lf "$HomeDir\.claude.json" $claudeJson
    Write-Lf "$HomeDir\.claude\.claude.json" $claudeJson

    $stripVars = @(
        Get-ChildItem env: |
        Where-Object { $_.Name -match '^(CLAUDE_CODE_[A-Z0-9_]*|CLAUDECODE|CLAUDE_[A-Z0-9_]*SESSION[A-Z0-9_]*)$' } |
        ForEach-Object { $_.Name }
    )
    $keyVal = "sk-ant-fake-not-a-real-key-FAKEKEY0000"

    foreach ($tui in "fullscreen", "default") {
        $rawTmp = "$W\raw-$tui.log"
        Remove-Item -LiteralPath $rawTmp -Force -ErrorAction SilentlyContinue
        $extra = @{
            HOME = $HomeDir
            USERPROFILE = $HomeDir
            CLAUDE_CONFIG_DIR = "$HomeDir\.claude"
            ANTHROPIC_API_KEY = $keyVal
        }
        if ($tui -ceq "fullscreen") { $extra["CLAUDE_CODE_NO_FLICKER"] = "1" }
        else { $extra["CLAUDE_CODE_NO_FLICKER"] = $null }

        $hlArgs = (Engine-Args) + @(
            "--cols", "120", "--rows", "36", "--timeout", "90",
            "--raw-log", $rawTmp, "--cwd", $ProjDir,
            "-e", "wait-idle $idleStart",
            "-e", "type 안녕 hello world",
            "-e", "key shift+Enter",
            "-e", "type second line with 한글 and emoji 🎉",
            "-e", "wait-idle $idleStep",
            "-e", "type /",
            "-e", "wait-idle $idleStep",
            "-e", "key Escape",
            "-e", "key ctrl+u",
            "-e", "type ?",
            "-e", "wait-idle $idleStep",
            "-e", "key Escape",
            "-e", "key ctrl+c",
            "-e", "key ctrl+c",
            "-e", "wait-exit 15000",
            "--dump", "none", "--", $claudeBin
        )
        $res = Invoke-Bounded $HlBin $hlArgs $ProjDir 95000 $extra $stripVars
        $rawOut = "$OutDir\claude-$tui.raw"
        if (Test-Path -LiteralPath $rawTmp -PathType Leaf) {
            Copy-Item -LiteralPath $rawTmp $rawOut -Force -ErrorAction Stop
        }
        $sz = if (Test-Path -LiteralPath $rawOut -PathType Leaf) { (Get-Item -LiteralPath $rawOut).Length } else { 0 }
        Write-Host "${tui}: $sz bytes (rc=$($res.Rc))"
        if ($res.Rc -eq 0 -and $sz -gt 0) {
            Ok "recorded non-empty claude-$tui.raw ($sz bytes)"
        } else {
            Bad "record $tui" "rc=$($res.Rc) size=$sz err='$($res.Err.Trim())'"
        }
    }

    $keyBytes = $utf8NoBom.GetBytes($keyVal)
    $keyMask = $utf8NoBom.GetBytes("K" * $keyVal.Length)
    $wBack = $utf8NoBom.GetBytes($W)
    $wFwd = $utf8NoBom.GetBytes(($W -replace '\\', '/'))
    $wMaskBack = $utf8NoBom.GetBytes("/" + ("r" * ($wBack.Length - 1)))
    $wMaskFwd = $utf8NoBom.GetBytes("/" + ("r" * ($wFwd.Length - 1)))

    $totalRepl = 0
    $leaked = @()
    foreach ($tui in "fullscreen", "default") {
        $rawOut = "$OutDir\claude-$tui.raw"
        if (-not (Test-Path -LiteralPath $rawOut -PathType Leaf)) {
            $leaked += "$tui(missing)"
            continue
        }
        $rawBytes = [IO.File]::ReadAllBytes($rawOut)
        $repCount = 0
        $rawBytes = Replace-ByteSlice $rawBytes $keyBytes $keyMask ([ref]$repCount)
        $rawBytes = Replace-ByteSlice $rawBytes $wBack $wMaskBack ([ref]$repCount)
        $rawBytes = Replace-ByteSlice $rawBytes $wFwd $wMaskFwd ([ref]$repCount)
        [IO.File]::WriteAllBytes($rawOut, $rawBytes)
        Write-Host "${rawOut}: $($rawBytes.Length) bytes, $repCount replacements"
        $totalRepl += $repCount
        if (@(Find-Bytes $rawBytes $keyBytes).Count -gt 0 -or
            @(Find-Bytes $rawBytes $wBack).Count -gt 0 -or
            @(Find-Bytes $rawBytes $wFwd).Count -gt 0) {
            $leaked += $tui
        }
    }

    if ($leaked.Count -eq 0 -and ((-not $usingFake) -or $totalRepl -ge 4)) {
        Ok "scrubbed dummy API key and run folder path from both .raw files ($totalRepl replacements, 0 leaks)"
    } else {
        Bad "scrub" "replacements=$totalRepl leaked=$($leaked -join ',')"
    }

    if ($usingFake) {
        $fsTxt = [Text.Encoding]::UTF8.GetString([IO.File]::ReadAllBytes("$OutDir\claude-fullscreen.raw"))
        $dfTxt = [Text.Encoding]::UTF8.GetString([IO.File]::ReadAllBytes("$OutDir\claude-default.raw"))
        if ($fsTxt.Contains("?1049h") -and (-not $dfTxt.Contains("?1049h")) -and
            $fsTxt.Contains("안녕") -and $dfTxt.Contains("한글") -and $dfTxt.Contains("🎉")) {
            Ok "fullscreen alt-screen (?1049h), Hangul, and emoji reached --raw-log"
        } else {
            Bad "raw content" "fs1049=$($fsTxt.Contains('?1049h')) df1049=$($dfTxt.Contains('?1049h')) hangul=$($fsTxt.Contains('안녕') -and $dfTxt.Contains('한글')) emoji=$($dfTxt.Contains('🎉'))"
        }
    }

    Assert-HaettyPath $HomeDir
    Assert-HaettyPath "$HomeDir\.claude"
    if ($HomeDir.StartsWith("$W\", [StringComparison]::OrdinalIgnoreCase)) {
        Ok "isolated HOME, USERPROFILE, and CLAUDE_CONFIG_DIR stay strictly inside the run folder"
    } else {
        Bad "isolation" "HomeDir=$HomeDir W=$W"
    }
} catch {
    Bad "script error" "$($_.InvocationInfo.ScriptName):$($_.InvocationInfo.ScriptLineNumber): $($_.Exception.Message)"
} finally {
    Stop-AllHeld
    Start-Sleep -Milliseconds 300
    $alive = @(Alive-Held)
    if ($alive.Count -eq 0) {
        Ok "no process of this run is left"
    } else {
        Bad "leftovers" "held=$($alive -join ',')"
    }
    foreach ($procObj in @($script:Held.Values)) {
        try { $procObj.Dispose() } catch {}
    }
}
Total "record-claude (Windows)"
Complete-HaettyRun (Get-HaettyFailed)
exit (Get-HaettyFailed)
