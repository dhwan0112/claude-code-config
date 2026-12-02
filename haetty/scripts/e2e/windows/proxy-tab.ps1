<#
  The claude proxy of a shell tab on Windows (stage PH; console fix PW, W4), end to end without a window: a dev
  daemon of the given build writes its proxy folder (claude.cmd and the sh form for Git Bash, haetty.cmd); each
  shell (cmd, Windows PowerShell 5.1, pwsh 7, Git Bash) runs in a ConPTY under haetty-headless with that folder
  first on PATH and types `claude …`; a fake real claude (a console program in the run directory) records what it
  got. Checked per shell: injection of --settings, the arguments (a quoted one and a Hangul one), the exit code,
  that the real claude has the tab's console, -p, claude-integration off, no recursion, the npm form
  (claude.cmd), no claude on PATH (127 and one line), `haetty --version` through haetty.cmd; Ctrl+C while the
  real claude waits is recorded. Also: a build without haetty-headless.exe beside haetty.exe makes no proxy
  folder.

    $env:HAETTY_TEST_TMP = "$env:PUBLIC\haetty-test"
    pwsh -NoProfile -File scripts\e2e\windows\proxy-tab.ps1 -Exe <release haetty.exe, haetty-headless.exe beside it>

  The installed claude is never started: PATH is made of the run directory, Windows' own folders and Git's, and
  the script stops (exit 3) before any shell runs if a claude outside the run directory is on it. Use a release
  or dist build: a debug haetty.exe is a console program and hides the defect this checks.
  Exit code: the number of failed checks (3: refused before running).
#>
param(
    [Parameter(Mandatory = $true)][string]$Exe,
    [string]$Shells = "cmd,powershell,pwsh,gitbash"
)
$ErrorActionPreference = "Continue"
. (Join-Path $PSScriptRoot "..\..\test-guard.ps1")
foreach ($h in (Join-Path $PSScriptRoot "..\..\..\tools\heavy.ps1"), (Join-Path $PSScriptRoot "heavy.ps1")) { if (Test-Path $h) { . $h; break } }
if (-not (Get-Command Enter-HaettyHeavy -ErrorAction SilentlyContinue)) { Write-Host "proxy-tab.ps1: tools\heavy.ps1 not found"; exit 2 }
Enter-HaettyHeavy "proxy-tab.ps1"
$run = Initialize-HaettyGuard -Name HAETTY_TEST_TMP
Set-HaettyClaudeGuard
$Exe = (Resolve-Path -LiteralPath $Exe).ProviderPath
$headless = Join-Path (Split-Path $Exe) "haetty-headless.exe"
if (-not (Test-Path -LiteralPath $headless)) { Write-Host "proxy-tab.ps1: no haetty-headless.exe beside $Exe"; exit 2 }
$w = Join-Path $run "proxy"; Assert-HaettyPath $w
foreach ($d in "$w\real", "$w\realcmd", "$w\home", "$w\lonely") { New-Item -ItemType Directory -Force $d | Out-Null }
$script:pass = 0; $script:fail = 0
function Ok([bool]$c, [string]$m, [string]$why = "") { if ($c) { $script:pass++; Write-Host "PASS $m" } else { $script:fail++; Write-Host "FAIL $m $why" } }

function Start-TestDaemon([string]$exe, [string]$tag) {
    $psi = New-Object System.Diagnostics.ProcessStartInfo $exe
    $psi.ArgumentList.Add("daemon"); $psi.UseShellExecute = $false; $psi.CreateNoWindow = $true
    $psi.Environment["HAETTY_INSTANCE"] = "dev"
    $psi.Environment["HAETTY_SOCKET"] = "\\.\pipe\haetty-test-proxy-$PID-$tag"
    $psi.Environment["HAETTY_STATE_DIR"] = "$w\state-$tag"
    $psi.Environment["HAETTY_CONFIG_DIR"] = "$w\cfg-$tag"
    $psi.Environment["HAETTY_LOG"] = "info"
    $psi.Environment["LOCALAPPDATA"] = "$w\state-$tag\local"
    $p = [System.Diagnostics.Process]::Start($psi)
    $bin = "$w\state-$tag\run\bin"
    for ($i = 0; $i -lt 40 -and -not (Test-Path "$w\state-$tag\events.log"); $i++) { Start-Sleep -Milliseconds 250 }
    Start-Sleep -Milliseconds 500
    if (-not $p.HasExited) { Stop-Process -Id $p.Id -Force -ErrorAction SilentlyContinue }
    $bin
}

Copy-Item -LiteralPath $Exe "$w\lonely\haetty.exe"
$lonelyBin = Start-TestDaemon "$w\lonely\haetty.exe" "lonely"
Ok (-not (Test-Path "$lonelyBin\claude.cmd") -and -not (Test-Path "$lonelyBin\claude")) "without haetty-headless.exe beside haetty.exe: no claude proxy is made"
$bin = Start-TestDaemon $Exe "main"
$cmdText = if (Test-Path "$bin\claude.cmd") { (Get-Content -Raw "$bin\claude.cmd").Trim() } else { "" }
Ok ($cmdText -eq "@`"$headless`" claude-proxy %*") "claude.cmd runs haetty-headless claude-proxy ($cmdText)"
Ok ((Test-Path "$bin\haetty.cmd") -and (Get-Content -Raw "$bin\haetty.cmd").Trim() -eq "@`"$Exe`" %*") "haetty.cmd runs this haetty.exe"
Ok ((Test-Path "$bin\claude") -and (Get-Content -Raw "$bin\claude") -match '^#!/bin/sh') "the sh form of claude for Git Bash"
if (-not (Test-Path "$bin\claude.cmd")) { Write-Host "proxy-tab.ps1: the daemon made no proxy folder"; exit ($script:fail + 1) }

[IO.File]::WriteAllText("$w\settings-s1.json", '{"hooks":{},"statusLine":{"type":"command","command":"x"}}')
$src = @'
using System; using System.IO; using System.Text; using System.Diagnostics; using System.Runtime.InteropServices;
public static class FakeClaude {
  [DllImport("kernel32.dll")] static extern uint GetConsoleProcessList(uint[] list, uint n);
  static string Attached() { uint[] l = new uint[64]; uint n = GetConsoleProcessList(l, 64); string o = ""; for (int i = 0; i < n && i < 64; i++) { string nm = "?"; try { nm = Process.GetProcessById((int)l[i]).ProcessName; } catch (Exception) { } o += nm + " "; } return o.Trim(); }
  public static int Main(string[] a) {
    string rec = Environment.GetEnvironmentVariable("FAKE_CLAUDE_OUT");
    string proxy = (Environment.GetEnvironmentVariable("HAETTY_PROXY_DIR") ?? "?").ToLowerInvariant();
    using (StreamWriter w = new StreamWriter(rec, true, new UTF8Encoding(false))) {
      w.WriteLine("--- pid=" + Process.GetCurrentProcess().Id);
      w.WriteLine("proxied=" + Environment.GetEnvironmentVariable("HAETTY_PROXIED"));
      w.WriteLine("stdout_terminal=" + (!Console.IsOutputRedirected));
      w.WriteLine("attached=[" + Attached() + "]");
      w.WriteLine("path_has_proxy_folder=" + (Environment.GetEnvironmentVariable("PATH") ?? "").ToLowerInvariant().Contains(proxy));
      foreach (string x in a) w.WriteLine("arg=" + x);
    }
    Console.WriteLine("FAKE-CLAUDE-RAN args=" + a.Length);
    if (Array.IndexOf(a, "--inner") >= 0) {
      ProcessStartInfo i = new ProcessStartInfo("cmd.exe", "/c claude --from-inner"); i.UseShellExecute = false;
      Process p = Process.Start(i); p.WaitForExit(); Console.WriteLine("INNER-EXIT=" + p.ExitCode);
    }
    if (Array.IndexOf(a, "--wait") >= 0) { Console.WriteLine("FAKE-CLAUDE-WAITING"); try { Console.ReadKey(true); } catch (Exception) { } Console.WriteLine("FAKE-CLAUDE-GOT-KEY"); }
    return 7;
  }
}
'@
[IO.File]::WriteAllText("$w\fake.cs", $src)
& (Join-Path $env:SystemRoot "System32\WindowsPowerShell\v1.0\powershell.exe") -NoProfile -Command "Add-Type -TypeDefinition ([IO.File]::ReadAllText('$w\fake.cs')) -OutputAssembly '$w\real\claude.exe' -OutputType ConsoleApplication" | Out-Null
[IO.File]::WriteAllText("$w\realcmd\claude.cmd", "@echo --- cmd form>> `"%FAKE_CLAUDE_OUT%`"`r`n@echo args=%*>> `"%FAKE_CLAUDE_OUT%`"`r`n@echo proxied=%HAETTY_PROXIED%>> `"%FAKE_CLAUDE_OUT%`"`r`n@echo FAKE-CLAUDE-CMD-RAN`r`n@exit /b 7`r`n")
if (-not (Test-Path "$w\real\claude.exe")) { Write-Host "proxy-tab.ps1: the fake claude.exe was not built"; exit ($script:fail + 1) }

$git = "C:\Program Files\Git"
$sys = @("$env:SystemRoot\System32", $env:SystemRoot, "$env:SystemRoot\System32\WindowsPowerShell\v1.0", (Split-Path (Get-Command pwsh).Source), "$git\usr\bin", "$git\bin")
foreach ($d in @($sys) + @($bin)) {
    if ((Test-HaettyClaudeIn $d) -and -not (Test-HaettyInside $d $run)) { Write-Host "proxy-tab.ps1: refusing: a claude outside the run directory is in $d"; exit 3 }
}
$shellDefs = @{
    cmd        = @{ prog = @("cmd.exe"); code = 'echo EXITCODE=%errorlevel%' }
    powershell = @{ prog = @("powershell.exe", "-NoLogo", "-NoProfile"); code = 'Write-Host "EXITCODE=$LASTEXITCODE"' }
    pwsh       = @{ prog = @("pwsh.exe", "-NoLogo", "-NoProfile"); code = 'Write-Host "EXITCODE=$LASTEXITCODE"' }
    gitbash    = @{ prog = @("$git\bin\bash.exe", "--norc", "--noprofile", "-i"); code = 'echo EXITCODE=$?' }
}
function Invoke-Tab([string]$shell, [string]$line, [string]$realDir, [bool]$settings, [string[]]$extra = @()) {
    $out = "$w\out-$shell-$([IO.Path]::GetRandomFileName().Replace('.', '')).txt"
    $d = $shellDefs[$shell]
    $path = (@($bin, $realDir) + $sys) -join ';'
    $a = @("--cols", "150", "--rows", "30", "--timeout", "70", "--cwd", $w, "--env", "PATH=$path", "--env", "HAETTY_PROXY_DIR=$bin",
        "--env", "FAKE_CLAUDE_OUT=$out", "--env", "USERPROFILE=$w\home", "--env", "HOME=$w\home", "--env", "HAETTY_INSTANCE=dev",
        "--env", "LOCALAPPDATA=$w\home\local", "--env", "APPDATA=$w\home\roaming",
        "--env", "HAETTY_SOCKET=\\.\pipe\haetty-test-proxytab-none-$PID", "--env", "HAETTY_STATE_DIR=$w\state-none")
    if ($settings) { $a += @("--env", "HAETTY_CLAUDE_SETTINGS=$w\settings-s1.json") }
    $a += @("-e", "wait-idle 1500 25000", "-e", "type $line\n") + $extra + @("-e", "wait-idle 1500 12000", "-e", "type $($d.code)\n",
        "-e", "wait-text EXITCODE= 8000", "-e", "wait-idle 800 4000", "-e", "print", "-e", "type exit\n", "-e", "wait-exit 8000", "--dump", "none", "--") + $d.prog
    $screen = (& $headless @a 2>&1 | Out-String)
    $rec = if (Test-Path $out) { [IO.File]::ReadAllText($out, [Text.Encoding]::UTF8) } else { "" }
    [pscustomobject]@{ Screen = $screen; Rec = $rec; Code = $(if ($screen -match 'EXITCODE=(-?\d+)') { [int]$Matches[1] } else { $null }) }
}
$shellName = @{ cmd = "cmd"; powershell = "powershell"; pwsh = "pwsh"; gitbash = "bash" }
foreach ($shell in ($Shells -split ',')) {
    Write-Host "=== $shell"
    $r = Invoke-Tab $shell 'claude --model haiku "two words"' "$w\real" $true
    Ok ($r.Rec -match '(?m)^arg=--settings\r?$' -and $r.Rec -match [regex]::Escape("arg=$w\settings-s1.json")) "$shell 1: --settings injected" $r.Rec
    Ok ($r.Rec -match '(?m)^arg=two words\r?$' -and $r.Rec -match '(?m)^arg=haiku\r?$') "$shell 1: the arguments kept, the quoted one whole" $r.Rec
    Ok ($r.Rec -match 'stdout_terminal=True' -and $r.Rec -match "attached=\[[^\]]*\b$($shellName[$shell])\b") "$shell 1: the real claude has the tab's console" $r.Rec
    Ok ($r.Screen -match 'FAKE-CLAUDE-RAN' -and $r.Code -eq 7) "$shell 1: its output on the tab's screen, exit code 7 (got $($r.Code))"
    $r = Invoke-Tab $shell 'claude --model haiku "한글 두 단어"' "$w\real" $true
    Ok ($r.Rec -match '(?m)^arg=한글 두 단어\r?$') "$shell 2: a Hangul argument arrives whole" $r.Rec
    $r = Invoke-Tab $shell 'claude --model haiku "two words"' "$w\real" $false
    Ok ($r.Rec -match 'FAKE|arg=haiku' -and $r.Rec -notmatch 'arg=--settings' -and $r.Code -eq 7) "$shell 3: claude-integration off: unchanged, exit 7" $r.Rec
    $r = Invoke-Tab $shell 'claude -p hi' "$w\real" $true
    Ok ($r.Rec -match 'arg=-p' -and $r.Rec -notmatch 'arg=--settings') "$shell 4: -p passes unchanged" $r.Rec
    $r = Invoke-Tab $shell 'claude --inner' "$w\real" $true
    $inner = ($r.Rec -split '--- pid=') | Where-Object { $_ -match 'arg=--from-inner' }
    Ok ($inner -and $inner -match 'proxied=1' -and $inner -notmatch 'arg=--settings' -and $inner -match 'path_has_proxy_folder=False') "$shell 5: a claude started by claude is not proxied again" $r.Rec
    $r = Invoke-Tab $shell 'claude --model haiku "two words"' "$w\realcmd" $true
    Ok ($r.Rec -match 'cmd form' -and $r.Rec -match '--settings') "$shell 6: the npm form (claude.cmd) gets --settings" $r.Rec
    $r = Invoke-Tab $shell 'claude --model haiku' "$w\nothing" $true
    Ok ($r.Screen -match 'claude: command not found' -and $r.Code -eq 127) "$shell 7: no claude: one line, exit 127 (got $($r.Code))"
    $r = Invoke-Tab $shell 'haetty --version' "$w\real" $true
    Ok ($r.Screen -match 'haetty \d+\.\d+\.\d+ \(commit') "$shell 8: haetty in the tab is this build (haetty.cmd)"
    $pipe = @{ cmd = 'findstr daemon_pid'; powershell = 'Select-String daemon_pid'; pwsh = 'Select-String daemon_pid'; gitbash = 'grep daemon_pid' }[$shell]
    $r = Invoke-Tab $shell "haetty status --json | $pipe" "$w\real" $true
    Ok ($r.Screen -match '"daemon_pid":null') "$shell 10: haetty's output through a pipe in the tab (status --json)"
    $r = Invoke-Tab $shell 'haetty wait pid 4 --timeout 1' "$w\real" $true
    if ($shell -eq 'gitbash') {
        Ok ($r.Code -eq 124) "$shell 11: haetty's exit code in the tab (wait: 124, got $($r.Code))"
        Write-Host "INFO $shell 11: haetty's error line on the screen: $($r.Screen -match 'timed out after 1 s') (known: a GUI-subsystem haetty.exe gets bash's console handles without a console)"
    } else {
        Ok ($r.Screen -match 'timed out after 1 s' -and $r.Code -eq 124) "$shell 11: haetty's exit code and error line in the tab (wait: 124, got $($r.Code))"
    }
    $r = Invoke-Tab $shell 'claude --wait' "$w\real" $true @("-e", "wait-text FAKE-CLAUDE-WAITING 15000", "-e", "key ctrl+c", "-e", "wait-idle 1500 8000", "-e", "print")
    $seen = ($r.Screen -split "`r?`n" | Where-Object { $_ -match 'FAKE-CLAUDE|EXITCODE=|Terminate|\^C' } | ForEach-Object { $_.Trim() } | Select-Object -Unique) -join ' ; '
    Write-Host "INFO $shell 9: Ctrl+C while the real claude waits for a key: $seen"
}
$left = @(Get-CimInstance Win32_Process | Where-Object { $_.ExecutablePath -and $_.ExecutablePath.StartsWith($w, [StringComparison]::OrdinalIgnoreCase) })
Ok ($left.Count -eq 0) "no process of this run is left" (($left | ForEach-Object { "$($_.ProcessId) $($_.Name)" }) -join ', ')
foreach ($p in $left) { Stop-Process -Id $p.ProcessId -Force -ErrorAction SilentlyContinue }
Write-Host "TOTAL proxy-tab.ps1: $script:pass passed, $script:fail failed"
Exit-HaettyHeavy
Complete-HaettyRun $script:fail
exit $script:fail
