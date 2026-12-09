<#
  The claude proxy of a shell tab on Windows (stage PH; console fix PW, W4), end to end without a window: a dev
  daemon of the given build writes its proxy folder (claude.exe and haetty.exe: links or copies of haetty-headless.exe;
  haetty.path); each
  shell (cmd, Windows PowerShell 5.1, pwsh 7, Git Bash) runs in a ConPTY under haetty-headless with that folder
  first on PATH and types `claude …`; a fake real claude (a console program in the run directory) records what it
  got. Checked per shell: injection of --settings, the arguments (a quoted one and a Hangul one), the exit code,
  that the real claude has the tab's console, -p, claude-integration off, no recursion, the npm form
  (claude.cmd), no claude on PATH (127 and one line), `haetty --version` and haetty's output, error line and exit
  code through the console haetty.exe, values with %, " and & whole, nothing typed lost after Ctrl+C while the real
  claude waits, and the arguments of `haetty send` (%, &, a quote, Hangul, an empty one) through the console
  haetty.exe compared with a program started directly (a copy of the console haetty.exe whose haetty.path names the
  recording fake). Also: a build without haetty-headless.exe beside haetty.exe makes no proxy folder; and a command
  line that cannot be used gives exit code 2 and its line on the error stream, read through pipes from haetty.exe
  and from the proxy folder's console haetty.exe, typed in each shell's tab, and with the error stream sent to a
  file (check 15). A worker of `haetty task new` whose program is not Claude Code (a dev daemon of this build that
  keeps running, the command line started with its search path spelled Path, PATH or path, and once as from a
  haetty tab): the session has one PATH, the proxy folder once and first, then the command line's own entries in
  their order (not the daemon's), and claude run there through cmd is the proxy, which starts the real one.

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
. (Join-Path $PSScriptRoot "count.ps1")
function Check([bool]$c, [string]$m, [string]$why = "") { if ($c) { Ok $m } else { Bad $m $why } }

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
Check (-not (Test-Path "$lonelyBin\claude.exe") -and -not (Test-Path "$lonelyBin\haetty.exe")) "without haetty-headless.exe beside haetty.exe: no claude proxy is made"
$bin = Start-TestDaemon $Exe "main"
$same = { param($file) (Test-Path $file) -and ([IO.File]::ReadAllBytes($file).Length -eq [IO.File]::ReadAllBytes($headless).Length) }
Check ((& $same "$bin\claude.exe") -and (& $same "$bin\haetty.exe")) "claude.exe and haetty.exe are haetty-headless.exe"
Check ((Test-Path "$bin\haetty.path") -and (Get-Content -Raw "$bin\haetty.path").Trim() -eq $Exe) "haetty.path names this haetty.exe"
Check (-not (Get-ChildItem $bin -Filter *.cmd)) "no .cmd in the proxy folder"
if (-not (Test-Path "$bin\claude.exe")) { Write-Host "proxy-tab.ps1: the daemon made no proxy folder"; exit ((Get-HaettyFailed) + 1) }

function Invoke-Piped([string]$program, [string[]]$a) {
    $psi = New-Object System.Diagnostics.ProcessStartInfo $program
    foreach ($x in $a) { $psi.ArgumentList.Add($x) }
    $psi.UseShellExecute = $false; $psi.CreateNoWindow = $true
    $psi.RedirectStandardInput = $true; $psi.RedirectStandardOutput = $true; $psi.RedirectStandardError = $true
    $psi.Environment["HAETTY_INSTANCE"] = "dev"
    $psi.Environment["HAETTY_SOCKET"] = "\\.\pipe\haetty-test-proxytab-none-$PID"
    $psi.Environment["HAETTY_STATE_DIR"] = "$w\state-none"
    $psi.Environment["HAETTY_CONFIG_DIR"] = "$w\cfg-none"
    $psi.Environment["USERPROFILE"] = "$w\home"; $psi.Environment["HOME"] = "$w\home"
    $psi.Environment["LOCALAPPDATA"] = "$w\home\local"; $psi.Environment["APPDATA"] = "$w\home\roaming"
    [void]$psi.Environment.Remove("HAETTY_SESSION_ID")
    $p = [System.Diagnostics.Process]::Start($psi)
    $p.StandardInput.Close()
    $o = $p.StandardOutput.ReadToEndAsync(); $e = $p.StandardError.ReadToEndAsync()
    if (-not $p.WaitForExit(30000)) { Stop-Process -Id $p.Id -Force -ErrorAction SilentlyContinue; return [pscustomobject]@{ Code = $null; Out = ""; Err = "did not end within 30 s" } }
    [void]$o.Wait(10000); [void]$e.Wait(10000)
    [pscustomobject]@{ Code = $p.ExitCode; Out = $o.Result.Trim(); Err = $e.Result.Trim() }
}
$pe = [IO.File]::ReadAllBytes($Exe); $at = [BitConverter]::ToInt32($pe, 0x3c); $subsystem = [BitConverter]::ToUInt16($pe, $at + 92)
Write-Host "INFO haetty.exe is $(if ($subsystem -eq 2) { 'a GUI-subsystem program' } else { "a console program (subsystem $subsystem): the redirected checks below do not show the GUI-subsystem case" })"
$refused = @(
    @{ a = @("handoff", "--to", "x"); line = "usage: haetty handoff [--to new-tab|new-window|worktree]" },
    @{ a = @("handoff", "--model"); line = "usage: haetty handoff" },
    @{ a = @("send"); line = "usage: haetty send" },
    @{ a = @("task"); line = "usage: haetty task" },
    @{ a = @("task", "new"); line = "a task needs --title" },
    @{ a = @("status", "--bogus"); line = "" },
    @{ a = @("sessions", "x"); line = "" },
    @{ a = @("--cols", "x"); line = "" }
)
foreach ($form in @{ name = "haetty.exe, its output read through pipes"; exe = $Exe }, @{ name = "the proxy folder's console haetty.exe, its output read through pipes"; exe = "$bin\haetty.exe" }) {
    $bad = foreach ($c in $refused) {
        $r = Invoke-Piped $form.exe $c.a
        if ($r.Code -ne 2 -or $r.Out -ne "" -or $r.Err -eq "" -or -not $r.Err.StartsWith($c.line)) { "[$($c.a -join ' ')] exit $($r.Code), output '$($r.Out)', error line '$(($r.Err -split "`n")[0])'" }
    }
    Check (-not $bad) "$($form.name): $($refused.Count) command lines that cannot be used exit 2 with their line on the error stream" ($bad -join '; ')
    $r = Invoke-Piped $form.exe @("handoff", "--help")
    Check ($r.Code -eq 0 -and $r.Out.StartsWith("usage: haetty handoff") -and $r.Err -eq "") "$($form.name): the help asked for exits 0 with its text on the output (exit $($r.Code))" $r.Err
}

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
      Process p = Process.Start(i); if (!p.WaitForExit(60000)) { p.Kill(); p.WaitForExit(5000); } Console.WriteLine("INNER-EXIT=" + p.ExitCode);
    }
    if (Array.IndexOf(a, "--wait") >= 0) { Console.WriteLine("FAKE-CLAUDE-WAITING"); try { Console.ReadKey(true); } catch (Exception) { } Console.WriteLine("FAKE-CLAUDE-GOT-KEY"); }
    return 7;
  }
}
'@
[IO.File]::WriteAllText("$w\fake.cs", $src)
& (Join-Path $env:SystemRoot "System32\WindowsPowerShell\v1.0\powershell.exe") -NoProfile -Command "Add-Type -TypeDefinition ([IO.File]::ReadAllText('$w\fake.cs')) -OutputAssembly '$w\real\claude.exe' -OutputType ConsoleApplication" | Out-Null
[IO.File]::WriteAllText("$w\realcmd\claude.cmd", "@echo --- cmd form>> `"%FAKE_CLAUDE_OUT%`"`r`n@echo args=%*>> `"%FAKE_CLAUDE_OUT%`"`r`n@echo proxied=%HAETTY_PROXIED%>> `"%FAKE_CLAUDE_OUT%`"`r`n@echo FAKE-CLAUDE-CMD-RAN`r`n@exit /b 7`r`n")
if (-not (Test-Path "$w\real\claude.exe")) { Write-Host "proxy-tab.ps1: the fake claude.exe was not built"; exit ((Get-HaettyFailed) + 1) }

$git = "C:\Program Files\Git"
$sys = @("$env:SystemRoot\System32", $env:SystemRoot, "$env:SystemRoot\System32\WindowsPowerShell\v1.0", (Split-Path (Get-Command pwsh).Source), "$git\usr\bin", "$git\bin")
foreach ($d in @($sys) + @($bin)) {
    if ((Test-HaettyClaudeIn $d) -and -not (Test-HaettyInside $d $run)) { Write-Host "proxy-tab.ps1: refusing: a claude outside the run directory is in $d"; exit 3 }
}

$dumpSrc = @'
using System; using System.IO; using System.Text; using System.Diagnostics; using System.Runtime.InteropServices;
public static class EnvDump {
  [DllImport("kernel32.dll")] static extern IntPtr GetEnvironmentStringsW();
  [DllImport("kernel32.dll")] static extern bool FreeEnvironmentStringsW(IntPtr p);
  static string Run(string line, bool capture) {
    ProcessStartInfo i = new ProcessStartInfo(Path.Combine(Environment.GetEnvironmentVariable("SystemRoot"), "System32\\cmd.exe"), "/d /c " + line);
    i.UseShellExecute = false; i.RedirectStandardOutput = capture;
    Process p = Process.Start(i); string o = capture ? p.StandardOutput.ReadToEnd() : "";
    if (!p.WaitForExit(60000)) { p.Kill(); p.WaitForExit(5000); return "timeout"; }
    return capture ? o : p.ExitCode.ToString();
  }
  public static int Main(string[] a) {
    string rec = Environment.GetEnvironmentVariable("ENV_DUMP_OUT");
    StringBuilder o = new StringBuilder();
    IntPtr b = GetEnvironmentStringsW(); long at = b.ToInt64();
    while (true) {
      string s = Marshal.PtrToStringUni(new IntPtr(at));
      if (String.IsNullOrEmpty(s)) break;
      at += (s.Length + 1) * 2;
      int eq = s.IndexOf('=', 1); string name = eq > 0 ? s.Substring(0, eq) : s;
      if (name.Equals("PATH", StringComparison.OrdinalIgnoreCase)) o.AppendLine("var=" + s);
      if (name == "HAETTY_CLAUDE_SETTINGS") o.AppendLine("has=" + name);
    }
    FreeEnvironmentStringsW(b);
    if (Array.IndexOf(a, "--claude") >= 0) {
      foreach (string w in Run("where claude", true).Split(new char[] { '\r', '\n' }, StringSplitOptions.RemoveEmptyEntries)) o.AppendLine("where=" + w);
      o.AppendLine("claude_exit=" + Run("claude --from-worker", false));
    }
    File.WriteAllText(rec + ".part", o.ToString(), new UTF8Encoding(false));
    File.Move(rec + ".part", rec);
    return 0;
  }
}
'@
[IO.File]::WriteAllText("$w\envdump.cs", $dumpSrc)
& (Join-Path $env:SystemRoot "System32\WindowsPowerShell\v1.0\powershell.exe") -NoProfile -Command "Add-Type -TypeDefinition ([IO.File]::ReadAllText('$w\envdump.cs')) -OutputAssembly '$w\envdump.exe' -OutputType ConsoleApplication" | Out-Null
$gitExe = "$git\cmd\git.exe"
$env:GIT_CONFIG_NOSYSTEM = "1"; $env:GIT_CONFIG_GLOBAL = "NUL"
$repo = "$w\proj"; New-Item -ItemType Directory -Force $repo, "$w\daemonmark", "$w\tabmark", "$w\cfg-wk" | Out-Null
& $gitExe -C $repo init -q -b main; [IO.File]::WriteAllText("$repo\a.txt", "one"); & $gitExe -C $repo add a.txt; & $gitExe -C $repo -c user.name=t -c user.email=t@example.invalid commit -qm one
[IO.File]::WriteAllText("$w\cfg-wk\config", "worker-command = `"$w\envdump.exe`" --claude`n")
function Set-Env($psi, [hashtable]$vars, [string]$pathName, [string]$pathValue) {
    foreach ($k in @($psi.Environment.Keys)) { if ($k -ieq "PATH" -or $k -eq "HAETTY_SESSION_ID" -or $k -like "HAETTY_PROXI*" -or $k -eq "HAETTY_PROXY_DIR" -or $k -eq "HAETTY_CLAUDE_SETTINGS") { [void]$psi.Environment.Remove($k) } }
    $psi.Environment.Add($pathName, $pathValue)
    foreach ($k in $vars.Keys) { $psi.Environment[$k] = $vars[$k] }
}
$wkState = "$w\state-wk"
$wkVars = @{ HAETTY_INSTANCE = "dev"; HAETTY_SOCKET = "\\.\pipe\haetty-test-proxy-$PID-wk"; HAETTY_STATE_DIR = $wkState; HAETTY_CONFIG_DIR = "$w\cfg-wk"
    USERPROFILE = "$w\home"; HOME = "$w\home"; LOCALAPPDATA = "$wkState\local"; APPDATA = "$w\home\roaming" }
$psi = New-Object System.Diagnostics.ProcessStartInfo $Exe
$psi.ArgumentList.Add("daemon"); $psi.UseShellExecute = $false; $psi.CreateNoWindow = $true
Set-Env $psi ($wkVars + @{ HAETTY_LOG = "info" }) "Path" ((@("$w\daemonmark") + $sys) -join ';')
$daemon = [System.Diagnostics.Process]::Start($psi); $daemonStart = $daemon.StartTime
$wkBin = "$wkState\run\bin"
for ($i = 0; $i -lt 40 -and -not (Test-Path "$wkBin\claude.exe"); $i++) { Start-Sleep -Milliseconds 250 }
Start-Sleep -Milliseconds 500
$own = @("$w\tabmark", "$w\real") + $sys
$norm = { param($entry) $entry.TrimEnd('\').ToLowerInvariant() }
$cases = @(
    @{ name = "Path"; spelling = "Path"; own = $own; extra = @{} },
    @{ name = "PATH"; spelling = "PATH"; own = $own; extra = @{} },
    @{ name = "path"; spelling = "path"; own = $own; extra = @{} },
    @{ name = "Path, from a haetty tab"; spelling = "Path"; own = @($wkBin) + $own; extra = @{ HAETTY_PROXY_DIR = $wkBin } }
)
$n = 0
foreach ($c in $cases) {
    $n++
    $dump = "$w\envdump-$n.txt"; $rec = "$w\worker-claude-$n.txt"
    $vars = $wkVars + @{ ENV_DUMP_OUT = "$dump-direct"; FAKE_CLAUDE_OUT = $rec; GIT_CONFIG_NOSYSTEM = "1"; GIT_CONFIG_GLOBAL = "NUL" } + $c.extra
    $psi = New-Object System.Diagnostics.ProcessStartInfo "$w\envdump.exe"
    $psi.UseShellExecute = $false; $psi.CreateNoWindow = $true
    Set-Env $psi $vars $c.spelling ($c.own -join ';')
    $proc = [System.Diagnostics.Process]::Start($psi)
    if (-not $proc.WaitForExit(30000)) { Stop-Process -Id $proc.Id -Force -ErrorAction SilentlyContinue }
    $direct = @(if (Test-Path "$dump-direct") { Get-Content "$dump-direct" | Where-Object { $_ -like 'var=*' } })
    $vars.ENV_DUMP_OUT = $dump
    $psi = New-Object System.Diagnostics.ProcessStartInfo $Exe
    foreach ($x in "task", "new", "--title", "worker path $n") { $psi.ArgumentList.Add($x) }
    $psi.UseShellExecute = $false; $psi.CreateNoWindow = $true; $psi.WorkingDirectory = $repo
    $psi.RedirectStandardInput = $true; $psi.RedirectStandardOutput = $true; $psi.RedirectStandardError = $true
    Set-Env $psi $vars $c.spelling ($c.own -join ';')
    $proc = [System.Diagnostics.Process]::Start($psi)
    $proc.StandardInput.Close()
    $o = $proc.StandardOutput.ReadToEndAsync(); $e = $proc.StandardError.ReadToEndAsync()
    if (-not $proc.WaitForExit(30000)) { Stop-Process -Id $proc.Id -Force -ErrorAction SilentlyContinue }
    [void]$o.Wait(10000); [void]$e.Wait(10000)
    $made = "exit $($proc.ExitCode): $($o.Result.Trim()) $($e.Result.Trim())"
    for ($i = 0; $i -lt 120 -and -not (Test-Path $dump); $i++) { Start-Sleep -Milliseconds 250 }
    $got = @(if (Test-Path $dump) { Get-Content $dump -Encoding utf8 })
    $vs = @($got | Where-Object { $_ -like 'var=*' })
    $value = if ($vs.Count -eq 1) { $vs[0].Substring($vs[0].IndexOf('=', 5) + 1) } else { "" }
    $want = @($wkBin) + $own
    $entries = @($value -split ';' | Where-Object { $_ })
    $same = ($entries.Count -eq $want.Count) -and -not (@(0..($want.Count - 1)) | Where-Object { (& $norm $entries[$_]) -ne (& $norm $want[$_]) })
    $where = @($got | Where-Object { $_ -like 'where=*' } | ForEach-Object { $_.Substring(6) })
    $real = if (Test-Path $rec) { [IO.File]::ReadAllText($rec, [Text.Encoding]::UTF8) } else { "" }
    Write-Host "INFO worker [$($c.name)]: given as $(($direct | ForEach-Object { $_.Split('=')[1] }) -join ', '); the session's: $(($vs | ForEach-Object { $_.Split('=')[1] }) -join ', ') = $(($entries | Select-Object -First 3) -join ';');..."
    Check ($direct.Count -eq 1 -and $direct[0].StartsWith("var=$($c.spelling)=", [StringComparison]::Ordinal)) "worker [$($c.name)] 1: the command line's own search path is spelled $($c.spelling)" ($direct -join ' | ')
    Check ($proc.ExitCode -eq 0 -and $got.Count -gt 0) "worker [$($c.name)] 2: haetty task new starts a worker whose program is not Claude Code" "$made; dump: $($got.Count) lines"
    Check ($vs.Count -eq 1 -and $vs[0].StartsWith("var=PATH=", [StringComparison]::Ordinal)) "worker [$($c.name)] 3: the worker's environment has one search-path variable, PATH" ($vs -join ' | ')
    Check $same "worker [$($c.name)] 4: its value is the proxy folder once, then the command line's own entries in their order" "got [$value] want [$($want -join ';')]"
    Check ($where.Count -ge 1 -and (& $norm $where[0]) -eq (& $norm "$wkBin\claude.exe") -and $real -match '(?m)^proxied=1\r?$' -and $real -match '(?m)^arg=--settings\r?$' -and $real -match '(?m)^arg=--from-worker\r?$' -and $got -contains 'claude_exit=7') "worker [$($c.name)] 5: claude run by the worker through cmd is the proxy, which starts the real one with --settings (exit 7)" "where: $($where -join ', '); $(($got | Where-Object { $_ -like 'claude_exit=*' }) -join ''); real: $($real -replace "`r?`n", ' ')"
}
if (-not $daemon.HasExited) { $daemon.Kill() }
Check ($daemon.WaitForExit(10000)) "the workers' daemon (pid $($daemon.Id), started $($daemonStart.ToString('HH:mm:ss.fff'))) has ended"
$shellDefs = @{
    cmd        = @{ prog = @("cmd.exe"); code = 'echo EXITCODE=%errorlevel%' }
    powershell = @{ prog = @("powershell.exe", "-NoLogo", "-NoProfile"); code = 'Write-Host "EXITCODE=$LASTEXITCODE"' }
    pwsh       = @{ prog = @("pwsh.exe", "-NoLogo", "-NoProfile"); code = 'Write-Host "EXITCODE=$LASTEXITCODE"' }
    gitbash    = @{ prog = @("$git\bin\bash.exe", "--norc", "--noprofile", "-i"); code = 'echo EXITCODE=$?' }
}
function Invoke-Tab([string]$shell, [string]$line, [string]$realDir, [bool]$settings, [string[]]$extra = @(), [string[]]$more = @(), [string[]]$prog = @()) {
    $out = "$w\out-$shell-$([IO.Path]::GetRandomFileName().Replace('.', '')).txt"
    $d = $shellDefs[$shell]
    $path = (@($bin, $realDir) + $sys) -join ';'
    $a = @("--cols", "150", "--rows", "30", "--timeout", "70", "--cwd", $w, "--env", "PATH=$path", "--env", "HAETTY_PROXY_DIR=$bin",
        "--env", "FAKE_CLAUDE_OUT=$out", "--env", "USERPROFILE=$w\home", "--env", "HOME=$w\home", "--env", "HAETTY_INSTANCE=dev",
        "--env", "LOCALAPPDATA=$w\home\local", "--env", "APPDATA=$w\home\roaming",
        "--env", "HAETTY_SOCKET=\\.\pipe\haetty-test-proxytab-none-$PID", "--env", "HAETTY_STATE_DIR=$w\state-none")
    if ($settings) { $a += @("--env", "HAETTY_CLAUDE_SETTINGS=$w\settings-s1.json") }
    $a += $more
    $a += @("-e", "wait-idle 1500 25000", "-e", "type $line\n") + $extra + @("-e", "wait-idle 1500 12000", "-e", "type $($d.code)\n",
        "-e", "wait-text EXITCODE= 8000", "-e", "wait-idle 800 4000", "-e", "print", "-e", "type exit\n", "-e", "wait-exit 8000", "--dump", "none", "--") + $(if ($prog) { $prog } else { $d.prog })
    $screen = (& $headless @a 2>&1 | Out-String)
    $rec = if (Test-Path $out) { [IO.File]::ReadAllText($out, [Text.Encoding]::UTF8) } else { "" }
    [pscustomobject]@{ Screen = $screen; Rec = $rec; Code = $(if ($screen -match 'EXITCODE=(-?\d+)') { [int]$Matches[1] } else { $null }) }
}
$shellName = @{ cmd = "cmd"; powershell = "powershell"; pwsh = "pwsh"; gitbash = "bash" }
$shimOnly = "$w\shim-only"; New-Item -ItemType Directory -Force $shimOnly | Out-Null
Copy-Item -LiteralPath "$bin\haetty.exe" "$shimOnly\haetty.exe"
[IO.File]::WriteAllText("$shimOnly\haetty.path", "$w\real\claude.exe")
foreach ($shell in ($Shells -split ',')) {
    Write-Host "=== $shell"
    $r = Invoke-Tab $shell 'claude --model haiku "two words"' "$w\real" $true
    Check ($r.Rec -match '(?m)^arg=--settings\r?$' -and $r.Rec -match [regex]::Escape("arg=$w\settings-s1.json")) "$shell 1: --settings injected" $r.Rec
    Check ($r.Rec -match '(?m)^arg=two words\r?$' -and $r.Rec -match '(?m)^arg=haiku\r?$') "$shell 1: the arguments kept, the quoted one whole" $r.Rec
    Check ($r.Rec -match 'stdout_terminal=True' -and $r.Rec -match "attached=\[[^\]]*\b$($shellName[$shell])\b") "$shell 1: the real claude has the tab's console" $r.Rec
    Check ($r.Screen -match 'FAKE-CLAUDE-RAN' -and $r.Code -eq 7) "$shell 1: its output on the tab's screen, exit code 7 (got $($r.Code))"
    $r = Invoke-Tab $shell 'claude --model haiku "한글 두 단어"' "$w\real" $true
    Check ($r.Rec -match '(?m)^arg=한글 두 단어\r?$') "$shell 2: a Hangul argument arrives whole" $r.Rec
    $r = Invoke-Tab $shell 'claude --model haiku "two words"' "$w\real" $false
    Check ($r.Rec -match 'FAKE|arg=haiku' -and $r.Rec -notmatch 'arg=--settings' -and $r.Code -eq 7) "$shell 3: claude-integration off: unchanged, exit 7" $r.Rec
    $r = Invoke-Tab $shell 'claude -p hi' "$w\real" $true
    Check ($r.Rec -match 'arg=-p' -and $r.Rec -notmatch 'arg=--settings') "$shell 4: -p passes unchanged" $r.Rec
    $r = Invoke-Tab $shell 'claude --inner' "$w\real" $true
    $inner = ($r.Rec -split '--- pid=') | Where-Object { $_ -match 'arg=--from-inner' }
    Check ($inner -and $inner -match 'proxied=1' -and $inner -notmatch 'arg=--settings' -and $inner -match 'path_has_proxy_folder=False') "$shell 5: a claude started by claude is not proxied again" $r.Rec
    $r = Invoke-Tab $shell 'claude --model haiku "two words"' "$w\realcmd" $true
    Check ($r.Rec -match 'cmd form' -and $r.Rec -match '--settings') "$shell 6: the npm form (claude.cmd) gets --settings" $r.Rec
    $r = Invoke-Tab $shell 'claude --model haiku' "$w\nothing" $true
    Check ($r.Screen -match 'claude: command not found' -and $r.Code -eq 127) "$shell 7: no claude: one line, exit 127 (got $($r.Code))"
    $r = Invoke-Tab $shell 'haetty --version' "$w\real" $true
    Check ($r.Screen -match 'haetty \d+\.\d+\.\d+ \(commit') "$shell 8: haetty in the tab is this build (haetty.cmd)"
    $pipe = @{ cmd = 'findstr daemon_pid'; powershell = 'Select-String daemon_pid'; pwsh = 'Select-String daemon_pid'; gitbash = 'grep daemon_pid' }[$shell]
    $r = Invoke-Tab $shell "haetty status --json | $pipe" "$w\real" $true
    Check ($r.Screen -match '"daemon_pid":null') "$shell 10: haetty's output through a pipe in the tab (status --json)"
    $r = Invoke-Tab $shell 'haetty wait pid 4 --timeout 1' "$w\real" $true
    Check ($r.Screen -match 'timed out after 1 s' -and $r.Code -eq 124) "$shell 11: haetty's exit code and error line in the tab (wait: 124, got $($r.Code))"
    $r = Invoke-Tab $shell 'haetty handoff --to x' "$w\real" $true
    Check ($r.Screen -match 'usage: haetty handoff \[--to new-tab\|new-window\|worktree\]' -and $r.Code -eq 2) "$shell 15: a destination that cannot be used: the usage line in the tab and exit 2 (got $($r.Code))"
    $errFile = "$w\err-$shell.txt"; Remove-Item -LiteralPath $errFile -ErrorAction SilentlyContinue
    $to = if ($shell -eq 'gitbash') { $errFile -replace '\\', '/' } else { $errFile -replace '\\', '\\' }
    $r = Invoke-Tab $shell "haetty task 2> `"$to`"" "$w\real" $true
    $kept = if (Test-Path -LiteralPath $errFile) { [IO.File]::ReadAllText($errFile) } else { "" }
    Check ($kept -match 'usage: haetty task' -and $r.Code -eq 2 -and $r.Screen -notmatch 'usage: haetty task new') "$shell 15: its error stream sent to a file: the line is in the file, exit 2 (got $($r.Code))" $kept
    $vals = @{
        cmd = 'claude --p "100%" --v "a&b" --y "a\"b"'; powershell = "claude --p '100%' --v 'a&b'"
        pwsh = "claude --p '100%' --v 'a&b' --y 'a`"b'"; gitbash = "claude --p '100%' --v 'a&b' --y 'a`"b'"
    }[$shell]
    $r = Invoke-Tab $shell $vals "$w\real" $true
    $want = @('arg=100%', 'arg=a&b') + $(if ($shell -ne 'powershell') { @('arg=a"b') } else { @() })
    Check (-not ($want | Where-Object { $r.Rec -notmatch "(?m)^$([regex]::Escape($_))\r?$" })) "$shell 12: values with %, & and quotes arrive whole ($($want -join ' '))" $r.Rec
    $r = Invoke-Tab $shell 'claude --wait' "$w\real" $true @("-e", "wait-text FAKE-CLAUDE-WAITING 15000", "-e", "key ctrl+c", "-e", "wait-idle 1500 8000", "-e", "print")
    $seen = ($r.Screen -split "`r?`n" | Where-Object { $_ -match 'FAKE-CLAUDE|EXITCODE=|Terminate|\^C' } | ForEach-Object { $_.Trim() } | Select-Object -Unique) -join ' ; '
    $fake = "$w\real\claude.exe"
    $direct = @{ cmd = "`"$fake`" --wait"; powershell = "& '$fake' --wait"; pwsh = "& '$fake' --wait"; gitbash = "'$($fake -replace '\\', '/')' --wait" }[$shell] -replace '\\', '\\'
    $b = Invoke-Tab $shell $direct "$w\real" $true @("-e", "wait-text FAKE-CLAUDE-WAITING 15000", "-e", "key ctrl+c", "-e", "wait-idle 1500 8000", "-e", "print")
    Check (($null -eq $r.Code) -eq ($null -eq $b.Code) -and $r.Screen -notmatch 'Terminate batch') "$shell 9: after Ctrl+C in the real claude the next line typed fares as without the proxy (proxied: $($null -ne $r.Code), direct: $($null -ne $b.Code); $seen)"
    $msg = if ($shell -eq 'cmd') { 'send t1 "100%" "a&b" "a\"b" "한글 두 단어" ""' } else { "send t1 '100%' 'a&b' 'a`"b' '한글 두 단어' ''" }
    $typed = { param($program) @{ cmd = "`"$program`" $msg"; powershell = "& '$program' $msg"; pwsh = "& '$program' $msg"; gitbash = "'$($program -replace '\\', '/')' $msg" }[$shell] -replace '\\', '\\' }
    $got = foreach ($program in "$shimOnly\haetty.exe", "$w\real\claude.exe") {
        $r = Invoke-Tab $shell (& $typed $program) "$w\real" $true
        (($r.Rec -split "`r?`n") | Where-Object { $_ -like 'arg=*' }) -join ' | '
    }
    Check ($got[0] -match '^arg=send \| arg=t1 \| ' -and $got[0] -ceq $got[1]) "$shell 14: haetty send typed in the tab: the console haetty.exe hands every argument on as a program started directly gets it" "through haetty.exe: [$($got[0])] directly: [$($got[1])]"
    if ($got[0] -ceq $got[1]) { Write-Host "INFO $shell 14: $($got[0])" }
}
if (($Shells -split ',') -contains 'gitbash') {
    $src = [IO.File]::ReadAllText((Join-Path $PSScriptRoot "..\..\..\crates\haetty-cc\src\shell.rs"))
    $func = [regex]::Match($src, '(?s)const BASH_FUNC: &str = "(.*?)";\r?\n').Groups[1].Value -replace '\\"', '"'
    $posix = { param($winPath) '/' + $winPath.Substring(0, 1).ToLower() + ($winPath.Substring(2) -replace '\\', '/') }
    [IO.File]::WriteAllText("$w\home\.bashrc", "export PATH=`"$(& $posix "$w\real"):`$PATH`"`n")
    $hook = @("--env", "BASH_FUNC__haetty_path_first%%=$func", "--env", "PROMPT_COMMAND=_haetty_path_first", "--env", "HAETTY_PROXY_DIR_POSIX=$(& $posix $bin)")
    $login = @("$git\bin\bash.exe", "-i")
    $r = Invoke-Tab gitbash 'claude --model haiku x' "$w\real" $true @() @() $login
    Check ($r.Rec -match 'arg=haiku' -and $r.Rec -notmatch 'arg=--settings') "gitbash 13: without haetty's hook a .bashrc that puts the real claude first wins" $r.Rec
    $r = Invoke-Tab gitbash 'claude --model haiku x' "$w\real" $true @() $hook $login
    Check ($r.Rec -match 'arg=--settings') "gitbash 13: with haetty's hook the proxy is first again after .bashrc" $r.Rec
    Remove-Item "$w\home\.bashrc"
}
$left = @(Get-CimInstance Win32_Process | Where-Object { $_.ExecutablePath -and $_.ExecutablePath.StartsWith($w, [StringComparison]::OrdinalIgnoreCase) })
Check ($left.Count -eq 0) "no process of this run is left" (($left | ForEach-Object { "$($_.ProcessId) $($_.Name)" }) -join ', ')
foreach ($leftover in $left) { Stop-Process -Id $leftover.ProcessId -Force -ErrorAction SilentlyContinue }
Write-Host "TOTAL proxy-tab.ps1: $(Get-HaettyPassed) passed, $(Get-HaettyFailed) failed"
Exit-HaettyHeavy
Complete-HaettyRun (Get-HaettyFailed)
exit (Get-HaettyFailed)
