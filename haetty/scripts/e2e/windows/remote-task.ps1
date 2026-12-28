param([Parameter(Mandatory = $true)][string]$Exe, [string]$GitRoot = "")
$ErrorActionPreference = "Continue"
$env:HAETTY_E2E_QUIET = "1"
. (Join-Path $PSScriptRoot "..\..\test-guard.ps1")
. (Join-Path $PSScriptRoot "sshd.ps1")
$Exe = (Resolve-Path -LiteralPath $Exe).ProviderPath
. (Join-Path $PSScriptRoot "lib.ps1")
. (Join-Path $PSScriptRoot "kit.ps1")
$script:RealNames = @($env:USERNAME, $env:COMPUTERNAME)
function Plain([string]$Text) {
    $t = $Text -replace [regex]::Escape($env:HAETTY_REAL_HOME), '%USERPROFILE%' -replace [regex]::Escape(($env:HAETTY_REAL_HOME -replace '\\', '/')), '%USERPROFILE%'
    foreach ($n in $script:RealNames) { if ($n) { $t = $t -replace "(?i)\b$([regex]::Escape($n))\b", '<name>' } }
    $t
}
$tools = Get-TestSshdTools $GitRoot
if (-not $tools) { Write-Host "SKIP remote-task.ps1: no Git for Windows sshd.exe (<Git>\usr\bin\sshd.exe)"; Write-Host "TOTAL remotetask (Windows): 0 passed, 0 failed"; exit 0 }
$realSsh = if ($tools.WindowsSsh) { $tools.WindowsSsh } else { $tools.GitSsh }
$headless = Join-Path (Split-Path $Exe) "haetty-headless.exe"
if (-not (Test-Path -LiteralPath $headless)) { Write-Host "remote-task.ps1: no haetty-headless.exe beside $(Plain $Exe)"; exit 2 }
$run = Initialize-HaettyGuard -Name HAETTY_TEST_TMP
Set-HaettyClaudeGuard
$W = Join-Path $run "remotetask"; Assert-HaettyPath $W
foreach ($d in $W, "$W\bin", "$W\in", "$W\state\tabs", "$W\cfg", "$W\claude", "$W\home\projects\repo", "$W\home\local", "$W\home\roaming", "$W\pf", "$W\go") {
    New-Item -ItemType Directory -Force $d | Out-Null
}

$sshRecSrc = @'
using System; using System.IO; using System.Text; using System.Diagnostics; using System.Runtime.InteropServices;
public static class RecordingSsh {
  [DllImport("kernel32.dll", CharSet = CharSet.Unicode)] static extern IntPtr GetCommandLineW();
  static string Rest(string line) {
    int i = 0;
    if (line.Length > 0 && line[0] == '"') { i = line.IndexOf('"', 1); i = i < 0 ? line.Length : i + 1; }
    else { for (; i < line.Length && line[i] != ' ' && line[i] != '\t'; i++) { } }
    for (; i < line.Length && (line[i] == ' ' || line[i] == '\t'); i++) { }
    return line.Substring(i);
  }
  public static int Main(string[] a) {
    string dir = Environment.GetEnvironmentVariable("HAETTY_TEST_RECORD");
    if (!string.IsNullOrEmpty(dir)) {
      StringBuilder sb = new StringBuilder();
      foreach (string x in a) sb.Append(x + "\n");
      File.WriteAllText(Path.Combine(dir, "ssh-" + DateTime.UtcNow.Ticks.ToString("d20") + "-" + Process.GetCurrentProcess().Id + ".args"), sb.ToString(), new UTF8Encoding(false));
    }
    string real = Environment.GetEnvironmentVariable("HAETTY_TEST_SSH_REAL");
    if (string.IsNullOrEmpty(real)) { Console.Error.WriteLine("recording ssh: HAETTY_TEST_SSH_REAL names no ssh"); return 254; }
    ProcessStartInfo start = new ProcessStartInfo(real, Rest(Marshal.PtrToStringUni(GetCommandLineW())));
    start.UseShellExecute = false;
    using (Process child = Process.Start(start)) {
      if (child.WaitForExit(600000)) return child.ExitCode;
      try { child.Kill(); } catch (Exception) { }
      child.WaitForExit(5000);
      return 253;
    }
  }
}
'@

$workerSrc = @'
using System; using System.IO; using System.Text; using System.Threading; using System.Diagnostics; using System.Runtime.InteropServices;
public static class RemoteFakeWorker {
  [DllImport("kernel32.dll")] static extern IntPtr GetStdHandle(int n);
  [DllImport("kernel32.dll")] static extern bool GetConsoleMode(IntPtr h, out uint m);
  [DllImport("kernel32.dll")] static extern bool SetConsoleMode(IntPtr h, uint m);
  const string RunDir = @"__RUN__";
  const string HaettyExe = @"__HAETTY__";
  static readonly Encoding Utf8 = new UTF8Encoding(false);
  static void Hook(string ev, string json) {
    ProcessStartInfo psi = new ProcessStartInfo(HaettyExe, "hook " + ev);
    psi.UseShellExecute = false; psi.CreateNoWindow = true;
    psi.RedirectStandardInput = true; psi.RedirectStandardOutput = true; psi.RedirectStandardError = true;
    using (Process pr = Process.Start(psi)) {
      pr.StandardInput.Write(json);
      pr.StandardInput.Close();
      pr.WaitForExit(15000);
    }
  }
  public static int Main(string[] a) {
    string cwd = Environment.CurrentDirectory;
    string leaf = Path.GetFileName(cwd.TrimEnd('\\', '/'));
    int dash = leaf.IndexOf('-');
    string t = dash > 0 ? leaf.Substring(0, dash) : leaf;
    string log = Path.Combine(RunDir, "fake.log");
    for (int i = 0; i < 20; i++) {
      try { File.AppendAllText(log, t + " " + Process.GetCurrentProcess().Id + " " + cwd + "\n", Utf8); break; } catch (IOException) { Thread.Sleep(50); }
    }
    Hook("SessionStart", "{\"session_id\":\"cc-" + t + "\",\"source\":\"startup\"}");
    Hook("UserPromptSubmit", "{\"session_id\":\"cc-" + t + "\"}");
    Console.WriteLine("fake worker " + t);
    Console.Out.Flush();
    string go = Path.Combine(RunDir, "go", t);
    string tick = Path.Combine(RunDir, "go", "tick-" + t);
    while (!File.Exists(go)) {
      try { File.WriteAllText(tick, DateTime.UtcNow.Ticks.ToString(), Utf8); } catch (IOException) { }
      Thread.Sleep(200);
    }
    string mode = File.ReadAllText(go, Utf8).Trim();
    if (mode == "ask") {
      Hook("PermissionRequest", "{\"session_id\":\"cc-" + t + "\",\"tool_name\":\"Bash\"}");
      IntPtr h = GetStdHandle(-10); uint m; if (GetConsoleMode(h, out m)) SetConsoleMode(h, m & ~7u);
      string got = Path.Combine(RunDir, "go", "got-" + t);
      Stream s = Console.OpenStandardInput();
      byte[] buf = new byte[4096];
      while (true) {
        int n = s.Read(buf, 0, buf.Length);
        if (n <= 0) break;
        using (FileStream fs = new FileStream(got, FileMode.Append, FileAccess.Write, FileShare.ReadWrite)) fs.Write(buf, 0, n);
      }
      return 0;
    }
    Hook("Stop", "{\"session_id\":\"cc-" + t + "\",\"last_assistant_message\":\"STATUS: verified\\nEVIDENCE: fake\"}");
    Thread.Sleep(600000);
    return 0;
  }
}
'@

function Norm([string]$Path) {
    if (-not $Path) { return "" }
    try { [IO.Path]::GetFullPath($Path.Trim()).TrimEnd('\') } catch { ($Path.Trim() -replace '/', '\').TrimEnd('\') }
}
function Write-Lf([string]$Path, [string]$Text) { [IO.File]::WriteAllText($Path, $Text, (New-Object Text.UTF8Encoding $false)) }
function Args-Count { @(Get-ChildItem -LiteralPath "$W\in" -Filter "*.args" -ErrorAction SilentlyContinue).Count }
function Recent-Args([int]$Count = 3) {
    $fs = @(Get-ChildItem -LiteralPath "$W\in" -Filter "*.args" -ErrorAction SilentlyContinue | Sort-Object LastWriteTimeUtc -Descending | Select-Object -First $Count)
    (($fs | ForEach-Object { Get-Content -LiteralPath $_.FullName -Encoding utf8 }) -join ' ')
}
function Remote-Env {
    $e = @{}
    foreach ($k in $S.RemoteEnv.Keys) { $e["$k"] = [string]$S.RemoteEnv[$k] }
    $e["HOME"] = $S.RemoteHome
    $e["HAETTY_LOG"] = "warn"
    $e["HAETTY_LOG_FILE"] = "$($S.Dir)\rcli.log"
    $e["HAETTY_SSH_CONFIG"] = "NUL"
    $e
}
function RCli([string[]]$Arguments) { Run-Cli $Arguments (Remote-Env) "$($S.RemoteHome)\projects\repo" 60000 }
function Here-Cli([string[]]$Arguments) { Run-Cli $Arguments @{} "$W\home\projects\repo" 90000 }
function Wait-Log([string]$Pattern, [int]$N = 1, [int]$TimeoutMs = 20000) { Wait-Until { (Log-Count $Pattern) -ge $N } $TimeoutMs }
function Log-Tail([string]$Pattern) { Plain ((@(Select-String -Path "$W\gui.log" -Pattern $Pattern -ErrorAction SilentlyContinue | Select-Object -Last 4 | ForEach-Object { $_.Line }) -join ' | ')) }
function Show($R) { Plain "exit $($R.rc): $($R.all -replace "`r?`n", ' | ')" }

$env:HAETTY_INSTANCE = "dev"; $env:HAETTY_SOCKET = "\\.\pipe\haetty-e2e-rtask-$PID-here"
$S = $null
$waitProc = $null
try {
    $S = Start-TestSshd -Dir "$W\s" -GitRoot $GitRoot -HostAlias "test-r"
    foreach ($l in $S.Evidence) { Write-Host "INFO $(Plain $l)" }
    Ok "isolated sshd on 127.0.0.1:$($S.Port) (probe passed)"

    Copy-Item -LiteralPath $Exe (Join-Path $S.RemoteBin "haetty.exe")
    Copy-Item -LiteralPath $headless (Join-Path $S.RemoteBin "haetty-headless.exe")
    $rHaetty = Join-Path $S.RemoteBin "haetty.exe"
    $lb = Join-Path $S.RemoteHome ".local\bin"
    New-Item -ItemType Directory -Force $lb | Out-Null

    $ps5 = Join-Path $env:SystemRoot "System32\WindowsPowerShell\v1.0\powershell.exe"
    Write-Lf "$W\rec-ssh.cs" $sshRecSrc
    & $ps5 -NoProfile -NonInteractive -Command "Add-Type -TypeDefinition ([IO.File]::ReadAllText('$W\rec-ssh.cs')) -OutputAssembly '$W\bin\ssh.exe' -OutputType ConsoleApplication" | Out-Null
    if (-not (Test-Path -LiteralPath "$W\bin\ssh.exe")) { throw "recording ssh.exe was not built" }

    Write-Lf "$W\worker.cs" ($workerSrc.Replace("__RUN__", $W).Replace("__HAETTY__", $rHaetty))
    $workerExe = Join-Path $S.RemoteBin "claude.exe"
    & $ps5 -NoProfile -NonInteractive -Command "Add-Type -TypeDefinition ([IO.File]::ReadAllText('$W\worker.cs')) -OutputAssembly '$workerExe' -OutputType ConsoleApplication" | Out-Null
    if (-not (Test-Path -LiteralPath $workerExe)) { throw "remote fake claude.exe was not built" }

    $wp = ConvertTo-TestSshdPosix $W
    $rhp = ConvertTo-TestSshdPosix $rHaetty
    $wrapper = @(
        '#!/bin/sh'
        ('if [ "$1" = "--version" ] && [ -f "' + $wp + '/fake-ver" ]; then')
        '  echo "haetty 0.0.1 (commit abcdef0, built x, instance dev)"'
        '  exit 0'
        'fi'
        ('exec "' + $rhp + '" "$@"')
    )
    Write-Lf (Join-Path $lb "haetty") (($wrapper -join "`n") + "`n")

    $rcfg = [string]$S.RemoteEnv["HAETTY_CONFIG_DIR"]
    $rstate = [string]$S.RemoteEnv["HAETTY_STATE_DIR"]
    New-Item -ItemType Directory -Force $rcfg, $rstate | Out-Null
    Write-Lf (Join-Path $rcfg "config") "worker-command = $workerExe`n"

    foreach ($repoDir in "$W\home\projects\repo", "$($S.RemoteHome)\projects\repo") {
        New-Item -ItemType Directory -Force $repoDir | Out-Null
        [void](RepoGit $repoDir init -q -b main)
        Write-Lf "$repoDir\a.txt" "one`n"
        [void](RepoGit $repoDir add .)
        [void](RepoGit $repoDir commit -qm one)
    }

    $cfgText = (Get-Content -LiteralPath $S.Config -Raw) -replace '(?m)^Host test-r$', 'Host test-r test-n'
    $sshCfg = "$W\ssh_config"
    Write-Lf $sshCfg $cfgText
    Protect-TestSshFile $sshCfg

    $sys = Join-Path $env:SystemRoot "System32"
    foreach ($v in @(Get-ChildItem env: | Where-Object { $_.Name -match '^(HAETTY_SESSION_ID|HAETTY_PROXY_DIR|HAETTY_PROXIED|HAETTY_COORDINATOR|SSH_AUTH_SOCK|SSH_AGENT_PID|SSH_ASKPASS|SSH_ASKPASS_REQUIRE|DISPLAY|CLAUDE_CODE_.*|CLAUDECODE)$' })) {
        Remove-Item -LiteralPath "env:$($v.Name)"
    }
    $env:HAETTY_INSTANCE = "dev"; $env:HAETTY_SOCKET = "\\.\pipe\haetty-e2e-rtask-$PID-here"
    $env:HAETTY_STATE_DIR = "$W\state"; $env:HAETTY_CONFIG_DIR = "$W\cfg"; $env:HAETTY_LOG = "debug"; $env:HAETTY_LOG_FILE = "$W\gui.log"
    $env:CLAUDE_CONFIG_DIR = "$W\claude"; $env:USERPROFILE = "$W\home"; $env:HOME = "$W\home"; $env:LOCALAPPDATA = "$W\home\local"; $env:APPDATA = "$W\home\roaming"
    $env:ProgramFiles = "$W\pf"; $env:ProgramW6432 = "$W\pf"; ${env:ProgramFiles(x86)} = "$W\pf"
    $env:GIT_CONFIG_NOSYSTEM = "1"; $env:GIT_CONFIG_GLOBAL = "NUL"
    $env:HAETTY_SSH_CONFIG = $sshCfg; $env:HAETTY_TEST_RECORD = "$W\in"; $env:HAETTY_TEST_SSH_REAL = $realSsh
    $env:PATH = @("$W\bin", (Split-Path $script:GitExe), $sys, $env:SystemRoot, "$sys\Wbem", "$sys\WindowsPowerShell\v1.0") -join ';'
    Set-HaettyClaudeGuard

    $ts = @(($env:PATH -split ';') + "$W\pf\Tailscale" | Where-Object { $_ -and (Test-Path -LiteralPath (Join-Path $_ "tailscale.exe")) })
    if ($ts.Count) { throw "refusing: a tailscale.exe haetty would run: $(Plain ($ts -join ', '))" }
    $sshs = @(($env:PATH -split ';') | Where-Object { $_ -and (Test-Path -LiteralPath (Join-Path $_ "ssh.exe")) })
    if ($sshs[0] -ne "$W\bin") { throw "refusing: first ssh.exe on PATH is not recording ssh: $(Plain ($sshs -join ', '))" }

    Write-Lf "$W\cfg\config" "ssh-host.test-r.daemon = yes`n"
    Write-Lf "$W\brief.md" "# Fix the parser`n`nHandle CRLF; cargo test passes.`n"
    Write-Lf "$W\sum.md" "# Continue the parser`n`nWhat is left: the CRLF case.`n"
    $pwn = "$W\pwned"

    $na = Args-Count
    $r = Here-Cli @("task", "new", "--host", "test-n", "--title", "x")
    if ($r.all -match 'ssh-host\.test-n\.daemon = yes' -and (Args-Count) -eq $na) { Ok "a host without daemon = yes: refused, no ssh run" } else { Bad "no daemon line" (Show $r) }

    $r = Here-Cli @("task", "new", "--host", "test-r", "--title", "x", "--repo", "~/projects/none")
    if ($r.all.Contains("test-r: ~/projects/none is not a git repository there; nothing was made") -and $r.all.Contains("ssh test-r 'git -C ~/projects/none fetch origin'")) { Ok "no repository: the path and the fetch command named" } else { Bad "no repo" (Show $r) }

    $r = Here-Cli @("task", "new", "--host", "test-r", "--title", "x", "--base", "nosuchbranch")
    if ($r.all.Contains("test-r: ~/projects/repo has no commit nosuchbranch; nothing was made") -and $r.all.Contains("ssh test-r 'git -C ~/projects/repo fetch origin'")) { Ok "no commit: the commit and the fetch command named (default repo ~/projects/repo)" } else { Bad "no commit" (Show $r) }

    if (-not (Test-Path "$($S.RemoteHome)\projects\repo-tasks") -and -not (Test-Path "$W\home\projects\repo-tasks") -and -not (Test-Path "$rstate\tasks") -and -not (Test-Path "$W\state\tasks")) { Ok "nothing was made, here or there" } else { Bad "made" "unexpected tasks or worktrees created" }

    $hereVer = ""
    if ((Here-Cli @("--version")).out -match '^haetty (\S+) \(commit ([^,]+),') { $hereVer = "$($Matches[1]) (commit $($Matches[2]))" }
    Write-Lf "$W\fake-ver" "1"
    $wantVer = "test-r: remote haetty 0.0.1 (commit abcdef0), here $hereVer $([char]0x00B7) haetty remote install test-r"
    $r = Here-Cli @("task", "new", "--host", "test-r", "--title", "x")
    if ($r.all.Contains($wantVer)) { Ok "another version: both numbers and the install hint" } else { Bad "version" (Show $r) }

    $r = Here-Cli @("wait", "worker", "t1", "--host", "test-r", "--until", "verified", "--timeout", "5")
    if ($r.rc -eq 1 -and $r.all.Contains($wantVer)) { Ok "wait worker --host: another version is refused the same way, exit 1" } else { Bad "wait version" (Show $r) }

    $r = Here-Cli @("handoff", "--host", "test-r", "--summary", "$W\sum.md", "--to", "new-tab")
    if ($r.rc -eq 1 -and $r.all.Contains($wantVer) -and -not (Test-Path "$rstate\handoffs")) { Ok "handoff --host: another version is refused the same way, nothing kept there" } else { Bad "handoff version" (Show $r) }
    Remove-Item -LiteralPath "$W\fake-ver" -ErrorAction SilentlyContinue

    $r = Here-Cli @("task", "new", "--host", "test-r", "--title", "x", "--brief")
    if ($r.all -match 'needs a value') { Ok "--host with a bad command line: usage before anything" } else { Bad "usage" (Show $r) }

    Write-Lf "$W\state\tabs\last.tsv" ("# remote-task.ps1`n" + (@("test-r", "", "cmd.exe", "/d", "", "1", "", "", "test-r", "", "") -join "`t") + "`n")
    $script:Gui = Start-Quiet (@($Exe, "--cols", "150", "--rows", "30") + (Engine-Args) + (Cmd-Tab-Args)) "$W\home\projects\repo"
    Start-Sleep 3
    $fg = [HW]::GetForegroundWindow(); $fp = 0; [void][HW]::GetWindowThreadProcessId($fg, [ref]$fp)
    if ($fp -ne $script:Gui.Id) { Ok "quiet desktop: the desktop in use kept its foreground window" } else { Bad "focus" "haetty took the active desktop foreground" }
    if (Wait-Log "remote test-r: connected" 1 25000) { Ok "a tab of test-r's daemon: the bridge is up" } else { Bad "bridge" (Log-Tail "remote") }

    $pwnPosix = ConvertTo-TestSshdPosix $pwn
    $title = "it's; touch $pwnPosix `$(touch ${pwnPosix}2) ``touch ${pwnPosix}3``"
    $r = Here-Cli @("task", "new", "--host", "test-r", "--title", $title, "--brief", "$W\brief.md", "--model", "haiku", "--json")
    $d = $null; try { $d = $r.out | ConvertFrom-Json } catch {}
    $wantWtPrefix = Norm "$($S.RemoteHome)\projects\repo-tasks\t1-"
    if ($r.rc -eq 0 -and $d -and $d.id -eq "t1" -and "$($d.branch)" -like "task/t1-*" -and (Norm "$($d.worktree)").StartsWith($wantWtPrefix, [StringComparison]::OrdinalIgnoreCase)) {
        Ok "task new --host --json: the remote's own answer, exit 0 (t1)"
    } else {
        Bad "task new" (Show $r)
    }
    $wt = if ($d) { Norm "$($d.worktree)" } else { "" }
    $wtBranch = if ($wt -and (Test-Path -LiteralPath $wt)) { "$(RepoGit $wt branch --show-current)".Trim() } else { "" }
    if ($wtBranch -and (Test-Path -LiteralPath "$rstate\tasks\t1.task")) { Ok "the worktree and the record are in the remote run folder" } else { Bad "remote made" "branch='$wtBranch' task=$(Test-Path "$rstate\tasks\t1.task")" }
    if (-not (Test-Path "$W\state\tasks\t1.task") -and -not (Test-Path "$W\home\projects\repo-tasks")) { Ok "no worktree and no record here" } else { Bad "local made" "unexpected local task files" }
    $t1Text = if (Test-Path "$rstate\tasks\t1.task") { [IO.File]::ReadAllText("$rstate\tasks\t1.task") } else { "" }
    if (-not (Test-Path $pwn) -and -not (Test-Path "${pwn}2") -and -not (Test-Path "${pwn}3") -and $t1Text.Contains("title=it's; touch $pwnPosix")) {
        Ok "a title with quotes, semicolon, command substitution and backticks arrived as one word, nothing ran"
    } else {
        Bad "injection" (Plain $t1Text)
    }
    $briefText = if (Test-Path "$rstate\tasks\t1.briefing.md") { [IO.File]::ReadAllText("$rstate\tasks\t1.briefing.md") } else { "" }
    if ($briefText.Contains("Handle CRLF")) { Ok "the brief came on standard input (its text is in the remote's briefing)" } else { Bad "brief" "missing Handle CRLF" }
    $rec = Recent-Args 3
    if (-not $rec) { Bad "brief in argv" "no ssh invocation recorded" } elseif ($rec.Contains("CRLF")) { Bad "brief in argv" (Plain $rec) } else { Ok "the brief is not on any ssh command line" }
    if (-not $rec) { Bad "forwarding" "no ssh invocation recorded" } elseif ($rec -cmatch '(^| )-(A|L|R|D|o)( |$)') { Bad "forwarding" (Plain $rec) } else { Ok "no forwarding and no ssh option of haetty's own" }

    [void](Wait-Until { (Test-Path "$W\fake.log") -and (Select-String -LiteralPath "$W\fake.log" -Pattern '^t1 ' -Quiet) } 15000)
    $fake1 = @(if (Test-Path "$W\fake.log") { Get-Content -LiteralPath "$W\fake.log" -Encoding utf8 | Where-Object { $_ -match '^t1 \d+ (.+)$' } })
    $fakeDir = ""
    if ($fake1.Count -ge 1 -and $fake1[0] -match '^t1 \d+ (.+)$') { $fakeDir = Norm $Matches[1] }
    if ($fakeDir -and $fakeDir -ieq $wt) { Ok "the fake claude on the remote runs in the worktree" } else { Bad "fake" (Plain "got='$fakeDir' want='$wt' log='$($fake1 -join ' | ')'") }

    if (Wait-Log "remote test-r: worker t1 is running" 1 20000) { Ok "the local window reads t1 on test-r as running" } else { Bad "running" (Log-Tail "remote test-r") }
    Write-Lf "$W\go\t1" "verified`n"
    if (Wait-Log "remote test-r: worker t1 is verified" 1 20000) { Ok "the fake's report (STATUS: verified) reached the local Workers" } else { Bad "report" (Log-Tail "remote test-r") }

    $r = Here-Cli @("wait", "worker", "t1", "--host", "test-r", "--until", "verified", "--timeout", "20")
    if ($r.rc -eq 0 -and $r.all -match '(?m)^t1 is verified after') { Ok "wait worker --host: the remote's line and exit 0" } else { Bad "wait host" (Show $r) }
    $r = Here-Cli @("wait", "worker", "t1", "--host", "test-r", "--until", "blocked", "--timeout", "3")
    if ($r.rc -eq 124 -and $r.all -match 'timed out after \d+ s: worker t1 is blocked') { Ok "wait worker --host: 124 on timeout" } else { Bad "wait timeout" (Show $r) }
    $r = Here-Cli @("wait", "worker", "t9", "--host", "test-r", "--timeout", "3")
    if ($r.rc -eq 1 -and $r.all -match 'no task t9') { Ok "wait worker --host: an unknown task is exit 1, the remote's line" } else { Bad "wait unknown" (Show $r) }

    $r = Here-Cli @("task", "new", "--host", "test-r", "--title", "second")
    $wantT2 = Norm "$($S.RemoteHome)\projects\repo-tasks\t2-second"
    if ($r.rc -eq 0 -and $r.out -match '^t2 on task/t2-second in (.+): session ' -and (Norm $Matches[1]) -ieq $wantT2) { Ok "task new --host (text output): t2" } else { Bad "t2" (Show $r) }
    if (Wait-Log "remote test-r: worker t2 is running" 1 20000) { Ok "the local window reads t2 on test-r as running" } else { Bad "t2 running" (Log-Tail "remote test-r") }

    $waitProc = Start-Cli @("wait", "worker", "t2", "--host", "test-r", "--until", "verified", "--timeout", "60") @{} "$W\home\projects\repo"
    Start-Sleep 2
    [void](Stop-TestSshdListener $S)
    [void](Stop-TestSshdConnection $S)
    if (Wait-Log "remote test-r: connection lost" 1 20000) { Ok "the drop is seen (connection lost)" } else { Bad "lost" (Log-Tail "remote") }
    if (Wait-Log "worker\(s\) keep their last state \(host unreachable\)" 1 15000) { Ok "the local Workers keep the last known state, host unreachable" } else { Bad "unreachable" (Log-Tail "remote") }
    $tk1 = if (Test-Path "$W\go\tick-t2") { [IO.File]::ReadAllText("$W\go\tick-t2") } else { "" }
    Start-Sleep 1
    $tk2 = if (Test-Path "$W\go\tick-t2") { [IO.File]::ReadAllText("$W\go\tick-t2") } else { "" }
    if ($tk1 -and $tk2 -and $tk1 -ne $tk2) { Ok "the fake worker keeps writing during the drop" } else { Bad "fake stopped" "$tk1 vs $tk2" }
    Write-Lf "$W\go\t2" "verified`n"
    Start-Sleep 1
    if (-not $waitProc.HasExited) { Ok "the wait did not report a state it did not read (still waiting)" } else { Bad "early" "wait exited during drop" }
    if (Start-TestSshdListener $S) { Ok "the test sshd listener came back up" } else { Bad "sshd restart" "Start-TestSshdListener failed" }
    $wr = Finish-Cli $waitProc 60000
    $waitProc = $null
    if ($wr.rc -eq 0 -and $wr.all -match '(?m)^t2 is verified after') { Ok "after the reconnect the wait read the report: t2 is verified" } else { Bad "wait after drop" (Show $wr) }
    if (Wait-Log "remote test-r: worker t2 is verified" 1 40000) { Ok "the local Workers have the report after the reconnect" } else { Bad "t2 verified" (Log-Tail "remote test-r") }

    $r = Here-Cli @("handoff", "--host", "test-r", "--summary", "$W\sum.md", "--to", "new-tab")
    $ht = if ($r.out -match '(?m)^(t\d+): session ') { $Matches[1] } else { "" }
    $hf = if ($ht) { "$rstate\handoffs\$ht.md" } else { "" }
    if ($r.rc -eq 0 -and $ht -and (Test-Path -LiteralPath $hf) -and ([IO.File]::ReadAllText($hf)).Contains("Continue the parser")) {
        Ok "handoff --host: the summary is the remote's handoffs/$ht.md"
    } else {
        Bad "handoff" (Show $r)
    }
    if (-not (Test-Path "$W\state\handoffs")) { Ok "handoff --host: nothing in this machine's handoffs folder" } else { Bad "local handoff" "unexpected local handoffs" }
    $r = Here-Cli @("handoff", "--host", "test-r", "--summary", "$W\sum.md", "--to", "new-window")
    if ($r.all.Contains("new-window is for this machine")) { Ok "handoff --host --to new-window is refused" } else { Bad "new-window" (Show $r) }

    $r = Here-Cli @("task", "new", "--host", "test-r", "--title", "asks")
    $at = if ($r.out -match '(?m)^(t\d+) on ') { $Matches[1] } else { "" }
    if ($at) { Write-Lf "$W\go\$at" "ask`n" }
    $asked = Wait-Until { $at -and ((RCli @("workers")).out -match "(?m)^$at\s+.*asks") } 15000
    if ($asked) { Ok "the remote worker $at asks a permission question" } else { Bad "asks" (Show (RCli @("workers"))) }
    [void](Invoke-TestSsh $S $realSsh @("-F", $sshCfg, "test-r", "`$HOME/.local/bin/haetty send $at 'y'"))
    Start-Sleep 3
    $gotLen = if ($at -and (Test-Path "$W\go\got-$at")) { (Get-Item "$W\go\got-$at").Length } else { 0 }
    if ($gotLen -eq 0) { Ok "a Program paste to the asking worker through ssh HOST haetty send: 0 bytes delivered" } else { Bad "delivered" "$gotLen bytes" }
    $q = RCli @("send", "--list")
    if ($q.all -match '(?i)queued') { Ok "the message waits in the remote's queue (queued)" } else { Bad "queue" (Show $q) }
    $gotLen2 = if ($at -and (Test-Path "$W\go\got-$at")) { (Get-Item "$W\go\got-$at").Length } else { 0 }
    if ($gotLen2 -eq 0 -and ((RCli @("workers")).out -match "(?m)^$at\s+.*asks")) { Ok "the worker still asks: nothing answered it" } else { Bad "answered" (Show (RCli @("workers"))) }
} catch {
    Bad "script error" (Plain "$($_.InvocationInfo.ScriptName):$($_.InvocationInfo.ScriptLineNumber): $($_.Exception.Message)")
} finally {
    if ($waitProc -and -not $waitProc.HasExited) { Stop-Process -Id $waitProc.Id -Force -ErrorAction SilentlyContinue }
    try { Stop-Gui } catch {}
    if ($S) {
        try {
            $rd = (RCli @("status", "--json")).out | ConvertFrom-Json
            if ($rd.daemon_pid) { Stop-Process -Id ([int]$rd.daemon_pid) -Force -ErrorAction SilentlyContinue }
        } catch {}
        $left = @(Stop-TestSshd $S)
        if ($left.Count -eq 0) { Ok "no process of the test sshd fixture is left" } else { Bad "leftover sshd" ($left -join ', ') }
    }
    Stop-All
}
Total "remotetask (Windows)"
exit (Get-HaettyFailed)
