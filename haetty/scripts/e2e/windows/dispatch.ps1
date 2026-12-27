param([Parameter(Mandatory = $true)][string]$Exe, [string]$GitRoot = "")
$ErrorActionPreference = "Continue"
. (Join-Path $PSScriptRoot "..\..\test-guard.ps1")
. (Join-Path $PSScriptRoot "sshd.ps1")
$Exe = (Resolve-Path -LiteralPath $Exe).ProviderPath
. (Join-Path $PSScriptRoot "lib.ps1")
. (Join-Path $PSScriptRoot "kit.ps1")
. (Join-Path $PSScriptRoot "own.ps1")
$script:RealNames = @($env:USERNAME, $env:COMPUTERNAME)
function Plain([string]$Text) {
    $t = $Text -replace [regex]::Escape($env:HAETTY_REAL_HOME), '%USERPROFILE%' -replace [regex]::Escape(($env:HAETTY_REAL_HOME -replace '\\', '/')), '%USERPROFILE%'
    foreach ($n in $script:RealNames) { if ($n) { $t = $t -replace "(?i)\b$([regex]::Escape($n))\b", '<name>' } }
    $t
}
$tools = Get-TestSshdTools $GitRoot
if (-not $tools) { Write-Host "SKIP dispatch.ps1: no Git for Windows sshd.exe (<Git>\usr\bin\sshd.exe)"; Write-Host "TOTAL dispatch (Windows): 0 passed, 0 failed"; exit 0 }
$realSsh = if ($tools.WindowsSsh) { $tools.WindowsSsh } else { $tools.GitSsh }
$headless = Join-Path (Split-Path $Exe) "haetty-headless.exe"
if (-not (Test-Path -LiteralPath $headless)) { Write-Host "dispatch.ps1: no haetty-headless.exe beside $(Plain $Exe)"; exit 2 }
$run = Initialize-HaettyGuard -Name HAETTY_TEST_TMP
Set-HaettyClaudeGuard
$W = Join-Path $run "dispatchrun"; Assert-HaettyPath $W
foreach ($d in $W, "$W\bin", "$W\in", "$W\state", "$W\cfg", "$W\claude", "$W\home\projects", "$W\home\local", "$W\home\roaming", "$W\pf") { New-Item -ItemType Directory -Force $d | Out-Null }
$GIB = [int64]1073741824
$RUNNING = '{"task":"t1","state":"running","seen":"alive"}'
$script:Daemons = @{}
$script:Holders = @{}

$fakeSource = @'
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
      if (child.WaitForExit(120000)) return child.ExitCode;
      try { child.Kill(); } catch (Exception) { }
      child.WaitForExit(5000);
      Console.Error.WriteLine("recording ssh: the real ssh still ran after 120 s and was ended");
      return 253;
    }
  }
}
'@

function New-Key([string]$Name) {
    $key = "$($S.Dir)\k\$Name"
    $r = Complete-TestSshdTool (Start-TestSshdTool $tools.Keygen @("-q", "-t", "ed25519", "-N", "", "-C", "test-$Name", "-f", ($key -replace '\\', '/')) $S.ListenerEnvironment -OnlyEnvironment)
    if ($r.Rc -ne 0) { throw "ssh-keygen ${Name}: $($r.Err.Trim())" }
    Protect-TestSshFile $key
    $key
}

function Host-Env([string]$H) {
    [ordered]@{
        HAETTY_FAKE_HOST = $H; HAETTY_SOCKET = "\\.\pipe\haetty-e2e-dispatch-$PID-$H"
        HAETTY_STATE_DIR = "$W\rstate-$H"; HAETTY_CONFIG_DIR = "$W\rcfg-$H"
    }
}

function Add-FakeHost([string]$H) {
    foreach ($d in "$W\rstate-$H", "$W\rcfg-$H") { New-Item -ItemType Directory -Force $d | Out-Null }
    [IO.File]::WriteAllText("$W\rcfg-$H\config", "worker-command = $($S.RemoteHome)\worker.cmd`n")
    $key = New-Key "host-$H"
    $login = "$($S.Dir)\login-$H.sh"
    $e = Host-Env $H
    $lines = @($e.Keys | ForEach-Object { "export $_='$($e[$_])'" }) + 'exec sh -c "$SSH_ORIGINAL_COMMAND"'
    [IO.File]::WriteAllText($login, ($lines -join "`n") + "`n")
    $pub = (Get-Content -LiteralPath "$key.pub" -Raw).Trim()
    [IO.File]::AppendAllText($S.AuthorizedKeys, "command=""sh $(ConvertTo-TestSshdPosix $login)"",no-pty,no-port-forwarding $pub`n")
    $key
}

function Host-Block([string]$Alias, [string]$Key) {
    "Host $Alias`n  HostName 127.0.0.1`n  Port $($S.Port)`n  User $($S.User)`n  IdentityFile $($Key -replace '\\', '/')`n  ConnectTimeout 5`n"
}

function Write-RemoteSide {
    Copy-Item -LiteralPath $Exe (Join-Path $S.RemoteBin "haetty.exe")
    Copy-Item -LiteralPath $headless (Join-Path $S.RemoteBin "haetty-headless.exe")
    $lb = Join-Path $S.RemoteHome ".local\bin"
    New-Item -ItemType Directory -Force $lb | Out-Null
    $wp = ConvertTo-TestSshdPosix $W
    $wrapper = @(
        '#!/bin/sh'
        'h=${HAETTY_FAKE_HOST:-x}'
        ('if [ "$1 $2 $3" = "fleet --json --self" ] && [ -f "' + $wp + '/self-$h.json" ]; then')
        ('  echo "$h" >> "' + $wp + '/asked-$h"')
        ('  cat "' + $wp + '/self-$h.json"')
        '  exit 0'
        'fi'
        ('exec "' + (ConvertTo-TestSshdPosix (Join-Path $S.RemoteBin "haetty.exe")) + '" "$@"')
    )
    [IO.File]::WriteAllText((Join-Path $lb "haetty"), ($wrapper -join "`n") + "`n")
    [IO.File]::WriteAllText((Join-Path $S.RemoteHome "worker.cmd"), "@ping -n 600 127.0.0.1 > nul`r`n")
    foreach ($r in "$W\home\projects\repo", "$($S.RemoteHome)\projects\repo") {
        New-Item -ItemType Directory -Force $r | Out-Null
        [void](RepoGit $r init -q -b main)
        [IO.File]::WriteAllText("$r\a.txt", "one`n")
        [void](RepoGit $r add .)
        [void](RepoGit $r commit -qm one)
    }
}

function Initialize-Here {
    [IO.File]::WriteAllText("$W\fakes.cs", $fakeSource)
    $ps5 = Join-Path $env:SystemRoot "System32\WindowsPowerShell\v1.0\powershell.exe"
    & $ps5 -NoProfile -NonInteractive -Command "Add-Type -TypeDefinition ([IO.File]::ReadAllText('$W\fakes.cs')) -OutputAssembly '$W\bin\ssh.exe' -OutputType ConsoleApplication" | Out-Null
    if (-not (Test-Path -LiteralPath "$W\bin\ssh.exe")) { throw "the recording ssh.exe was not built" }
    $sys = Join-Path $env:SystemRoot "System32"
    foreach ($v in @(Get-ChildItem env: | Where-Object { $_.Name -match '^(HAETTY_SESSION_ID|HAETTY_PROXY_DIR|HAETTY_PROXIED|SSH_AUTH_SOCK|SSH_AGENT_PID|SSH_ASKPASS|SSH_ASKPASS_REQUIRE|DISPLAY|CLAUDE_CODE_.*|CLAUDECODE)$' })) { Remove-Item -LiteralPath "env:$($v.Name)" }
    $env:HAETTY_INSTANCE = "dev"; $env:HAETTY_SOCKET = "\\.\pipe\haetty-e2e-dispatch-$PID-here"
    $env:HAETTY_STATE_DIR = "$W\state"; $env:HAETTY_CONFIG_DIR = "$W\cfg"; $env:HAETTY_LOG = "warn"; $env:HAETTY_LOG_FILE = "$W\cli.log"
    $env:CLAUDE_CONFIG_DIR = "$W\claude"; $env:USERPROFILE = "$W\home"; $env:HOME = "$W\home"; $env:LOCALAPPDATA = "$W\home\local"; $env:APPDATA = "$W\home\roaming"
    $env:ProgramFiles = "$W\pf"; $env:ProgramW6432 = "$W\pf"; ${env:ProgramFiles(x86)} = "$W\pf"
    $env:GIT_CONFIG_NOSYSTEM = "1"; $env:GIT_CONFIG_GLOBAL = "NUL"
    $env:HAETTY_SSH_CONFIG = "$W\ssh_config"; $env:HAETTY_TEST_RECORD = "$W\in"; $env:HAETTY_TEST_SSH_REAL = $realSsh
    $env:PATH = @("$W\bin", (Split-Path $script:GitExe), $sys, $env:SystemRoot, "$sys\Wbem", "$sys\WindowsPowerShell\v1.0") -join ';'
    Set-HaettyClaudeGuard
    $ts = @(($env:PATH -split ';') + "$W\pf\Tailscale" | Where-Object { $_ -and (Test-Path -LiteralPath (Join-Path $_ "tailscale.exe")) })
    if ($ts.Count) { throw "refusing: a tailscale.exe haetty would run: $(Plain ($ts -join ', '))" }
    $ssh = @(($env:PATH -split ';') | Where-Object { $_ -and (Test-Path -LiteralPath (Join-Path $_ "ssh.exe")) })
    if ($ssh[0] -ne "$W\bin") { throw "refusing: the first ssh.exe on PATH is not the recording one: $(Plain ($ssh -join ', '))" }
}

function Start-RemoteDaemon([string]$H) {
    $e = @{}
    foreach ($k in $S.ListenerEnvironment.Keys) { $e["$k"] = [string]$S.ListenerEnvironment[$k] }
    foreach ($k in $S.RemoteEnv.Keys) { $e["$k"] = [string]$S.RemoteEnv[$k] }
    $he = Host-Env $H
    foreach ($k in $he.Keys) { $e["$k"] = [string]$he[$k] }
    $e["HAETTY_LOG"] = "info"; $e["HAETTY_LOG_FILE"] = "$W\rdaemon-$H.log"
    $t = Start-TestSshdTool (Join-Path $S.RemoteBin "haetty.exe") @("daemon") $e -OnlyEnvironment
    $script:Daemons[$H] = [pscustomobject]@{ Id = $t.Process.Id; Start = $t.Process.StartTime; Run = $t; Env = $e }
}

function Hold-RemoteDaemon([string]$H) {
    $e = @{}
    foreach ($k in $script:Daemons[$H].Env.Keys) { $e[$k] = $script:Daemons[$H].Env[$k] }
    $e["HAETTY_LOG_FILE"] = "$W\rhold-$H.log"
    $t = Start-TestSshdTool (Join-Path $S.RemoteBin "haetty.exe") @("events", "--follow") $e -OnlyEnvironment
    $script:Holders[$H] = [pscustomobject]@{ Id = $t.Process.Id; Start = $t.Process.StartTime; Run = $t }
}

function Stop-RemoteDaemons {
    $left = @()
    foreach ($h in @($script:Holders.Keys)) {
        $d = $script:Holders[$h]
        [void](Stop-TestSshdProcess $d.Id $d.Start 5000)
        if (Get-Process -Id $d.Id -ErrorAction SilentlyContinue | Where-Object { $_.StartTime -eq $d.Start }) { $left += "events --follow of $h ($($d.Id))" }
    }
    foreach ($h in @($script:Daemons.Keys)) {
        $d = $script:Daemons[$h]
        [void](Stop-TestSshdProcess $d.Id $d.Start 5000)
        if (Get-Process -Id $d.Id -ErrorAction SilentlyContinue | Where-Object { $_.StartTime -eq $d.Start }) { $left += "daemon $h ($($d.Id))" }
    }
    $left
}

function Cfg([string[]]$Lines) { [IO.File]::WriteAllText("$W\cfg\config", ($Lines -join "`n") + "`n") }
function Canned([string]$H, [string]$Load, [string]$Cpus, [string]$Mem, [string]$Workers) {
    [IO.File]::WriteAllText("$W\self-$H.json", "{""self"":true,""version"":""x"",""load1"":$Load,""cpus"":$Cpus,""mem_available"":$Mem,""other_running"":0,""workers"":[$Workers]}`n")
}
function Asked([string]$H) { if (Test-Path -LiteralPath "$W\asked-$H") { @(Get-Content -LiteralPath "$W\asked-$H").Count } else { 0 } }
$Repo = "$W\home\projects\repo"
function D([string]$Spec) { Run-Cli @("task", "new", "--title", "x", "--dry-run", "--host", $Spec) @{} $Repo 90000 }
function Has($R, [string]$Text) { $R.all.Contains($Text) }
function Show($R) { Plain "exit $($R.rc): $($R.all -replace "`r?`n", ' | ')" }
function Args-Files { @(Get-ChildItem -LiteralPath "$W\in" -Filter "ssh-*.args" -ErrorAction SilentlyContinue) }
function Dispatch-Json { $f = "$W\state\dispatch.json"; if (Test-Path -LiteralPath $f) { Get-Content -LiteralPath $f -Raw | ConvertFrom-Json } else { $null } }

$env:HAETTY_INSTANCE = "dev"; $env:HAETTY_SOCKET = "\\.\pipe\haetty-e2e-dispatch-$PID-here"
$S = $null
try {
    $S = Start-TestSshd -Dir "$W\s" -GitRoot $GitRoot
    foreach ($l in $S.Evidence) { Write-Host "INFO $(Plain $l)" }
    Ok "one test sshd on 127.0.0.1:$($S.Port), its probe passed; the real ssh behind the recording one: $(Plain $realSsh)"
    $ka = Add-FakeHost "a"; $kb = Add-FakeHost "b"; $kother = New-Key "other"
    $body = (Host-Block "test-a" $ka) + (Host-Block "test-b" $kb) + (Host-Block "test-bad" $kother) + (Host-Block "test-n" $S.UserKey)
    Write-TestSshConfig $S "$W\ssh_config" $body -NoDefaultIdentity
    foreach ($h in "test-a", "test-b", "test-bad", "test-n") { foreach ($l in (Test-TestSshConfigIsolation $S $h -Config "$W\ssh_config")) { Write-Host "INFO $(Plain $l)" } }
    Write-RemoteSide
    Initialize-Here
    foreach ($h in "a", "b") {
        $r = Invoke-TestSsh $S $realSsh @("-T", "test-$h", 'printf "%s %s\n" "$HAETTY_FAKE_HOST" "$(cygpath -w "$HAETTY_STATE_DIR" 2>/dev/null || echo "$HAETTY_STATE_DIR")"') -Config "$W\ssh_config"
        if ($r.Rc -eq 0 -and $r.Out.Trim().StartsWith("$h ") -and $r.Out.Contains("rstate-$h")) { Ok "test-${h}: the forced login sets this host's own state folder ($h)" } else { throw "test-$h's login: exit $($r.Rc): $(Plain $r.Out.Trim()) $(Plain $r.Err.Trim())" }
    }

    Cfg 'ssh-host.test-a.daemon = yes', 'ssh-host.test-b.daemon = yes', 'ssh-host.test-bad.daemon = yes'
    Canned a 0.4 2 (8 * $GIB) "$RUNNING,{""task"":""t2"",""state"":""running"",""seen"":""alive""}"
    Canned b 1.0 2 (8 * $GIB) $RUNNING
    $r = D "any:test-a,test-b"
    if ($r.rc -eq 0 -and (Has $r "chose test-b: 1 worker, load 0.5; test-a: 2 workers, load 0.2") -and (Has $r "nothing was started")) { Ok "fewest running workers wins, whatever the load; the line names both" } else { Bad "workers" (Show $r) }
    if (-not (Test-Path "$W\rstate-a\tasks") -and -not (Test-Path "$W\rstate-b\tasks") -and -not (Test-Path "$W\state\dispatch.json")) { Ok "a dry run made no task on either host and wrote no state file" } else { Bad "dry run made" "something was made" }
    Canned a 0.4 2 (8 * $GIB) $RUNNING
    Canned b 1.0 2 (8 * $GIB) $RUNNING
    $r = D "any:test-a,test-b"
    if (Has $r "chose test-a: 1 worker, load 0.2; test-b: 1 worker, load 0.5") { Ok "equal workers: the lower load per CPU wins" } else { Bad "load" (Show $r) }
    Canned a 0.4 2 ($GIB / 2) $RUNNING
    $r = D "any:test-a,test-b"
    if (Has $r "chose test-b: 1 worker, load 0.5; test-a: 1 worker, memory full") { Ok "available memory under 1 GiB counts as full" } else { Bad "mem" (Show $r) }
    Canned a 0.4 2 (8 * $GIB) $RUNNING
    Canned b 0.4 2 (8 * $GIB) $RUNNING
    $r = D "any:test-b,test-a"
    if (Has $r "chose test-a:") { Ok "all equal: the name decides, not the order given" } else { Bad "name" (Show $r) }
    Cfg 'ssh-host.test-a.daemon = yes', 'ssh-host.test-b.daemon = yes', 'ssh-host.test-b.priority = 3'
    $r = D "any:test-a,test-b"
    if (Has $r "chose test-b:") { Ok "ssh-host.NAME.priority: higher first when load and workers are equal" } else { Bad "priority" (Show $r) }
    Cfg 'ssh-host.test-a.daemon = yes', 'ssh-host.test-b.daemon = yes', 'ssh-host.test-a.max-workers = 1'
    Canned b 0.4 2 (8 * $GIB) ''
    $r = D "any:test-a,test-b"
    if (Has $r "chose test-b: 0 workers, load 0.2; test-a: excluded (max-workers 1 reached)") { Ok "max-workers reached: excluded with the number" } else { Bad "max" (Show $r) }
    [IO.File]::WriteAllText("$W\self-a.json", "{""self"":true,""version"":""x"",""load1"":null,""cpus"":4,""mem_available"":null,""workers"":[]}`n")
    Canned b 3.0 2 (8 * $GIB) ''
    Cfg 'ssh-host.test-a.daemon = yes', 'ssh-host.test-b.daemon = yes'
    $r = D "any:test-a,test-b"
    if (Has $r "chose test-b: 0 workers, load 1.5; test-a: 0 workers, load unknown") { Ok "an unknown load ranks after every known one" } else { Bad "unknown" (Show $r) }

    Cfg 'ssh-host.test-a.daemon = yes', 'ssh-host.test-bad.daemon = yes'
    Canned a 0.4 2 (8 * $GIB) ''
    $r = D "any:test-a,test-bad,test-n"
    if ((Has $r "chose test-a:") -and $r.all -match "test-bad: excluded \(ssh failed without a question \(BatchMode\)") { Ok "a host whose key is refused is excluded in BatchMode with its reason, the choice goes on" } else { Bad "batch" (Show $r) }
    if ($r.all -match "test-n: excluded \(.*ssh-host\.test-n\.daemon = yes") { Ok "a host without daemon = yes is excluded with the config line to set" } else { Bad "no daemon" (Show $r) }
    $named = @(Args-Files | Where-Object { @(Get-Content -LiteralPath $_.FullName) -contains "test-n" })
    if ($named.Count -eq 0) { Ok "no ssh was ever started for the daemon = no host ($(@(Args-Files).Count) ssh calls recorded)" } else { Bad "contacted" "$($named.Count) call(s) named test-n" }
    $flags = @(Args-Files | Where-Object { $a = @(Get-Content -LiteralPath $_.FullName); ($a -contains "test-bad") -and ($a -contains "-oBatchMode=yes") -and (@($a | Where-Object { $_ -like "-oConnectTimeout=*" }).Count) })
    if ($flags.Count) { Ok "the probe ssh runs with -oBatchMode=yes and a connect timeout" } else { Bad "flags" (Plain ((Get-Content -LiteralPath (Args-Files)[-1].FullName) -join ' ')) }
    $r = D "any:test-bad,test-n"
    if ($r.rc -eq 1 -and $r.all -match "(?m)^haetty dispatch: no host fits; test-bad: excluded \(.*\); test-n: excluded \(") { Ok "no fitting host: refused with every reason, exit 1" } else { Bad "none fits" (Show $r) }
    $r = Run-Cli @("task", "new", "--title", "x", "--host", "any:test-bad,test-n") @{} $Repo 90000
    if ($r.rc -eq 1 -and -not (Test-Path "$W\rstate-a\tasks") -and -not (Test-Path "$W\rstate-b\tasks")) { Ok "without --dry-run nothing starts either, and nothing waits or retries" } else { Bad "refuse" (Show $r) }
    $r = Run-Cli @("task", "new", "--title", "x", "--host", "auto", "--dry-run") @{} $Repo 90000
    if ($r.rc -eq 1 -and (Has $r "test-a: not a dispatch host")) { Ok "--host auto with no dispatch = yes host: refused, the daemon hosts named as not dispatch hosts" } else { Bad "auto none" (Show $r) }
    Cfg 'ssh-host.test-a.daemon = yes', 'ssh-host.test-a.dispatch = yes', 'ssh-host.test-b.daemon = yes'
    Canned a 0.4 2 (8 * $GIB) $RUNNING
    Canned b 0.0 2 (8 * $GIB) ''
    $nb = Asked b
    $r = D "auto"
    if ((Has $r "chose test-a: 1 worker, load 0.2; test-b: not a dispatch host") -and (Asked b) -eq $nb) { Ok "--host auto: only dispatch = yes hosts are asked; the others are named and never contacted" } else { Bad "auto" (Show $r) }
    $r = Run-Cli @("task", "new", "--title", "x", "--host", "test-a", "--dry-run") @{} $Repo 90000
    if ($r.rc -eq 2) { Ok "--dry-run with one named host is a usage error" } else { Bad "dry one" (Show $r) }

    foreach ($h in "a", "b") { Start-RemoteDaemon $h }
    foreach ($h in "a", "b") {
        $he = Host-Env $h
        if (-not (Wait-Until { Test-Path -LiteralPath $he["HAETTY_SOCKET"] } 15000)) { Bad "daemon $h" "its pipe did not appear: $(Plain ((Get-Content -LiteralPath "$W\rdaemon-$h.log" -Tail 3 -ErrorAction SilentlyContinue) -join ' | '))" }
        Hold-RemoteDaemon $h
    }
    Cfg 'ssh-host.test-a.daemon = yes', 'ssh-host.test-b.daemon = yes'
    Canned a 0.1 2 (8 * $GIB) ''
    Canned b 0.9 2 (8 * $GIB) ''
    $r = Run-Cli @("task", "new", "--title", "pick one", "--host", "any:test-a,test-b") @{ HAETTY_SESSION_ID = "s-test" } $Repo 120000
    if ($r.rc -eq 0 -and $r.out -match "(?m)^t1 on task/t1-pick-one in .*repo-tasks[/\\]t1-pick-one: session") { Ok "the task starts on the chosen host with the remote's own answer on standard output" } else { Bad "start" (Show $r) }
    if ($r.err.Contains("chose test-a: 0 workers, load 0.1; test-b: 0 workers, load 0.5")) { Ok "the line with the choice came on standard error" } else { Bad "stderr" (Plain $r.err) }
    if ((Test-Path "$W\rstate-a\tasks\t1.task") -and -not (Test-Path "$W\rstate-b\tasks")) { Ok "the record is on test-a only" } else { Bad "where" "a: $(Test-Path "$W\rstate-a\tasks\t1.task") b: $(Test-Path "$W\rstate-b\tasks")" }
    $j = Dispatch-Json
    if ($j -and $j.hosts.'test-a'.pending[0].task -eq "t1" -and $j.choices[0].session -eq "s-test" -and "$($j.choices[0].text)".StartsWith("chose test-a: 0 workers")) { Ok "the state file keeps the start and the Log line for the tab s-test" } else { Bad "state file" (Plain "$(Get-Content -LiteralPath "$W\state\dispatch.json" -Raw -ErrorAction SilentlyContinue)") }

    Canned a 0.1 2 (8 * $GIB) '{"task":"t1","state":"no_report","seen":"silent"}'
    Canned b 0.5 2 (8 * $GIB) "$RUNNING,{""task"":""t2"",""state"":""running"",""seen"":""alive""}"
    $r = D "any:test-a,test-b"
    if (Has $r "chose test-a:") { Ok "before 10 minutes a worker without a sign marks nothing" } else { Bad "early" (Show $r) }
    $markFile = "$W\state\dispatch.json"
    $text = Get-Content -LiteralPath $markFile -Raw
    $old = [int64]([DateTimeOffset]::UtcNow.ToUnixTimeMilliseconds()) - 11 * 60 * 1000
    $moved = [regex]::Replace($text, '"at"\s*:\s*\d+', "`"at`":$old")
    [IO.File]::WriteAllText($markFile, $moved)
    $sum = (Get-FileHash -LiteralPath $markFile).Hash
    $r = D "any:test-a,test-b"
    if ((Has $r "chose test-b:") -and (Has $r "test-a: excluded (not now (a worker did not start: t1))") -and (Get-FileHash -LiteralPath $markFile).Hash -eq $sum) { Ok "a dry run judges in memory and writes nothing" } else { Bad "dry judge" (Show $r) }
    $r = Run-Cli @("task", "new", "--title", "two", "--host", "any:test-a,test-b") @{} $Repo 120000
    if ($r.rc -eq 0 -and (Test-Path "$W\rstate-b\tasks\t1.task")) { Ok "a real choice after 10 minutes without a sign starts on test-b" } else { Bad "real choice" (Show $r) }
    $j = Dispatch-Json
    if ($j -and $j.hosts.'test-a'.mark.task -eq "t1") { Ok "the mark was written by that real choice" } else { Bad "mark file" (Plain "$(Get-Content -LiteralPath $markFile -Raw -ErrorAction SilentlyContinue)") }
    $n1 = Asked a
    $r = D "any:test-a,test-b"
    if ((Asked a) -eq $n1 -and (Has $r "not now (a worker did not start: t1)")) { Ok "a marked host is not contacted again" } else { Bad "marked contacted" "$n1 $(Asked a) $(Show $r)" }
    Canned a 0.1 2 (8 * $GIB) '{"task":"t1","state":"running"}'
    $r = D "any:test-a,test-b"
    if (Has $r "not now") { Ok "a later report does not lift the mark by itself" } else { Bad "lifted" (Show $r) }
    $r = Run-Cli @("hosts") @{} $Repo
    if ((Has $r "test-a") -and (Has $r "not now (a worker did not start: t1)")) { Ok "haetty hosts shows the mark" } else { Bad "hosts list" (Show $r) }
    $r = Run-Cli @("hosts", "--dispatch-again", "test-a") @{} $Repo
    if ($r.out.Trim() -eq "test-a: dispatch is on again; the mark is gone") { Ok "haetty hosts --dispatch-again lifts it" } else { Bad "lift" (Show $r) }
    $r = D "any:test-a,test-b"
    if (Has $r "chose test-a:") { Ok "after the person lifted it, test-a is contacted and chosen again" } else { Bad "again" (Show $r) }

    Remove-Item -LiteralPath "$W\self-a.json"
    $r = D "any:test-a"
    if ($r.all -match "(?m)^chose test-a: [0-9]+ workers?, load [0-9]") { Ok "the built binary's own fleet --json --self answered on the Windows remote with a known load: $(($r.all -split "`r?`n")[0])" } else { Bad "real self" (Show $r) }
    $shown = @(Get-TestSshdWindows $S)
    if ($shown.Count -eq 0) { Ok "no process of the fixture showed a window" } else { Bad "windows" ($shown -join '; ') }
} catch {
    Script-Error $_
} finally {
    $left = @(Stop-RemoteDaemons)
    if ($left.Count -eq 0) { Ok "the two remote dev daemons were stopped by PID and start time" } else { Bad "daemons" ($left -join ', ') }
    if ($env:HAETTY_INSTANCE -eq "dev" -and $env:HAETTY_SOCKET -eq "\\.\pipe\haetty-e2e-dispatch-$PID-here" -and (Test-Path -LiteralPath $env:HAETTY_SOCKET)) {
        $dp = 0; try { $dp = [int]((Run-Cli @("status", "--json")).out | ConvertFrom-Json).daemon_pid } catch {}
        $d = if ($dp -gt 0) { Hold-Process $dp -Path $Exe } else { $null }
        Write-Host "INFO a dev daemon of this side was running (pid $dp): $(if ($d) { 'stopped by held handle' } else { 'not a running process of this binary' })"
        if ($d) { try { Stop-Held $d } finally { $d.Dispose() } }
    }
    if ($S) {
        $left = @(Stop-TestSshd $S)
        if ($left.Count -eq 0) { Ok "Stop-TestSshd: no process of the fixture left" } else { Bad "Stop-TestSshd" "left: $($left -join ', ')" }
    }
}
Total "dispatch (Windows)"
exit (Get-HaettyFailed)
