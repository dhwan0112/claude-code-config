<#
  SSH tabs and the Hosts screen on Windows (stage P6; the counterpart of scripts/e2e/ssh.sh), against the test sshd of
  sshd.ps1 (Git for Windows' sshd.exe on 127.0.0.1, everything in the run folder) with Windows' own ssh.exe and with
  Git's. Every ssh of the run gets -F (HAETTY_SSH_CONFIG): Windows' own ssh.exe takes `~` from the account whatever
  the environment says, so nothing else keeps it out of the real %USERPROFILE%\.ssh.

    $env:HAETTY_TEST_TMP = "$env:PUBLIC\haetty-test"
    pwsh -NoProfile -File scripts\e2e\windows\ssh.ps1 -Exe <release haetty.exe, haetty-headless.exe beside it> [-Window] [-GitRoot <Git for Windows>]

  Without -Window: no window, no key, no daemon; it needs no idle desktop (about a minute and a half). In ssh.sh's
  order:
    1. `haetty ssh --list --json` and the text list over a config with an Include, a wildcard host and a Match, and a
       fake tailscale.exe: the Include followed, the wildcard left out, the Match applied, both aliases of the
       tailscale device merged with it; the arguments haetty gave `ssh -G` (-F first, `--` before the host), and
       tailscale asked for nothing but `status --json`. Through Windows' ssh.exe and through Git's.
    2. Which file `ssh` is: for haetty's own `ssh -G` and for a session's program `ssh`, with two recording ssh.exe in
       two folders of PATH (both must take the first), and what the same does with an ssh.cmd in the first folder
       and with an ssh.exe beside haetty.exe (printed, not judged). That PATH has no tailscale.exe: the list must
       be the config's hosts alone, which it is not when a program of the run reaches the PC's own Tailscale.
    3. `haetty ssh` with a command line that cannot be used: the usage line, exit 2, no window.
    4. A session under haetty-headless whose program is the client with the arguments of hosts::ssh_args (-F, -t, --,
       the host, the remote command with the folder), in the ConPTY haetty ships and in Windows' own console host
       (a file where the shipped copy's folder would be; the `[pty]` line of --trace says which ran): the remote
       side has a terminal of the session's size, a resize reaches it, COLORTERM, TERM_PROGRAM and TERM, the folder
       with a space, the alternate screen, a 24-bit and a 256-colour cell, Hangul two cells wide, Hangul typed and
       edited on the remote shell's line. After the resize an Enter is typed first and the script prints whether
       it arrived: a program of Git for Windows, Git's ssh.exe among them, sometimes loses the first key after a
       resize, in both console hosts and without any ssh; and through Git's ssh.exe the resize itself sometimes
       does not reach the remote side. Both are printed and not judged for Git's ssh.exe; through Windows' own
       the resize is a check.
    5. The host's command (-l -c '…' with quotes and a `$`) with `exit` giving 0, and `exit 3` giving 3.
    6. The drop (the connection's sshd.exe ended by PID and start time, after the remote prompt was seen): the
       session's exit status is 255, hosts::LOST. A stopped listener: 255 at once.
    7. No process of the run left (none whose program lies in the run's folder and none whose command line names
       that folder, which is how a real ssh.exe or a haetty-headless.exe of the run is seen; the remote side's by
       the fixture's job), no key material in anything the run wrote.
  Without Git for Windows' sshd.exe it says so and runs 1 to 3, then what a fake ssh can show: the exit status 255, 3
  and 0 of a session whose program is `ssh`.

  -Window adds, after 1, what needs the haetty window in the foreground (lib.ps1's rules: an idle desktop, else SKIP
  and exit 77; it stops, exit 2, the moment the window is not in front or somebody uses the computer; about two more
  minutes). A recording ssh.exe first on PATH hands on to Windows' own (Git's when there is no other): the Hosts
  screen from the palette (3 rows, both sources), Enter on test-a in a new tab with ssh-host.test-a.dir, the
  arguments the tab's ssh got (-F, -t, --, the host, the remote command; nothing that forwards), the remote side's
  COLORTERM, TERM_PROGRAM, TERM and folder on the tab's screen, a 24-bit colour in the window's frame, Hangul; the
  drop (the tab stays, the log says so, the session's exit code 255), Enter reconnecting and the old session gone;
  `c` with ssh-host.test-b.command; a saved tab set starting ssh again; `haetty ssh test-a` as a window of its
  own (the first window and its daemon are ended and its tab sets removed before, so the new window reopens no
  tab of the first and its newest session is that connection). Not ported: OSC 52 (these scripts never touch
  the real clipboard) and the frame PNGs. Without the remote (no Git for Windows) -Window adds nothing and says
  so.

  A config per client, with the same hosts: Windows' own ssh.exe gets one whose Include is an absolute path with a
  drive letter (a relative one it would look up in the account's .ssh), Git's gets <home>\.ssh\config with a relative
  Include (it does not follow one written with a drive letter). The session of 4 is left without a logout: Git's
  /etc/bash.bash_logout clears the screen, and the colours are read from the screen at the end.

  The recording ssh.exe (the fake of 1 and 2, and with -Window the `ssh` of every tab) waits for the ssh it hands on
  to for HAETTY_TEST_SSH_SECONDS at most (900 when that is unset or no number: several times the whole run), then
  ends it and ends itself with 253, which is none of the codes the checks look for (0, 3, 255). Before it starts
  the real ssh it puts itself into a job of its own that Windows ends with its last handle, so the real ssh ends
  with it also when haetty ends the recording one (`ssh -G` that gave no answer in 5 s).

  Isolation: test-guard.ps1's run folder; a dev instance with a pipe of its own; USERPROFILE, HOME, LOCALAPPDATA,
  APPDATA and ProgramFiles in the run folder (ProgramW6432 with it: a new 64-bit process takes its ProgramFiles
  from that one, so the script asks a cmd.exe what it got); PATH made here of the run folder's bin and Windows' own
  folders. The script stops (exit 3) before anything runs when the tailscale haetty would find, or a claude or an
  ssh.exe on that PATH, lies outside the run folder, and every later call of haetty.exe or haetty-headless.exe is
  refused when, with that call's own PATH, haetty would find a tailscale outside it. Exit code: the number of
  failed checks (3: refused before running; with -Window also 77 and 2, as lib.ps1 gives them).
#>
param([Parameter(Mandatory = $true)][string]$Exe, [switch]$Window, [string]$GitRoot = "")
$ErrorActionPreference = "Continue"
. (Join-Path $PSScriptRoot "..\..\test-guard.ps1")
. (Join-Path $PSScriptRoot "sshd.ps1")
if ($Window) {
    . (Join-Path $PSScriptRoot "lib.ps1")
    . (Join-Path $PSScriptRoot "kit.ps1")
    Require-Idle
} else {
    foreach ($h in (Join-Path $PSScriptRoot "..\..\..\tools\heavy.ps1"), (Join-Path $PSScriptRoot "heavy.ps1")) { if (Test-Path $h) { . $h; break } }
    if (-not (Get-Command Enter-HaettyHeavy -ErrorAction SilentlyContinue)) { Write-Host "ssh.ps1: tools\heavy.ps1 not found"; exit 2 }
    Enter-HaettyHeavy "ssh.ps1"
}
$script:P = 0; $script:F = 0
function Ok($what) { $script:P++; Write-Host "PASS $what" }
function Bad($what, $why) { $script:F++; Write-Host "FAIL $what :: $why" }
function Plain([string]$Text) {
    $t = $Text -replace [regex]::Escape($env:HAETTY_REAL_HOME), '%USERPROFILE%' -replace [regex]::Escape(($env:HAETTY_REAL_HOME -replace '\\', '/')), '%USERPROFILE%'
    foreach ($n in $script:RealNames) { if ($n) { $t = $t -replace "(?i)\b$([regex]::Escape($n))\b", '<name>' } }
    $t
}
function Rows-Shown($Rows) {
    (@($Rows) | ForEach-Object {
        if ("$($_.name)" -match '^(in-[ab](-included)?|test-[ab]|far\.t\.ts\.net)$') { "$($_.name) [$($_.source); $($_.address); online $($_.online)]" } else { "<a row this test did not make>" }
    }) -join ', '
}
function Last-Lines([string]$Text, [int]$N = 3) { Plain ((@($Text -split "`r?`n" | Where-Object { $_.Trim() }) | Select-Object -Last $N) -join ' | ') }
function Wait-For([scriptblock]$Cond, [int]$Ms) {
    $end = (Get-Date).AddMilliseconds($Ms)
    while ((Get-Date) -lt $end) { if (& $Cond) { return $true }; Start-Sleep -Milliseconds 100 }
    [bool](& $Cond)
}
function Version-Of([string]$File) { Plain (((Complete-TestSshdTool (Start-TestSshdTool $File @("-V"))).Err -split "`r?`n" | Where-Object { $_.Trim() } | Select-Object -Last 1) + "") }
$script:RealNames = @($env:USERNAME, $env:COMPUTERNAME)

$Exe = (Resolve-Path -LiteralPath $Exe).ProviderPath
$headless = Join-Path (Split-Path $Exe) "haetty-headless.exe"
if (-not (Test-Path -LiteralPath $headless)) { Write-Host "ssh.ps1: no haetty-headless.exe beside $Exe"; exit 2 }
$me = [Security.Principal.WindowsIdentity]::GetCurrent()
$elevated = ([Security.Principal.WindowsPrincipal]$me).IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)
Write-Host "INFO run as: $(if ($elevated) { 'an administrator (elevated)' } else { 'not elevated' }), pwsh $($PSVersionTable.PSVersion)$(if ($Window) { '; with the window half' })"
$sys = Join-Path $env:SystemRoot "System32"
$winSsh = Join-Path $sys "OpenSSH\ssh.exe"
if (-not (Test-Path -LiteralPath $winSsh -PathType Leaf)) { $winSsh = $null }
$tools = Get-TestSshdTools $GitRoot
$realTailscale = Test-Path -LiteralPath (Join-Path ([Environment]::GetFolderPath("ProgramFiles")) "Tailscale\tailscale.exe") -PathType Leaf
$inherited = @(Get-Command ssh.exe -All -CommandType Application -ErrorAction SilentlyContinue | Select-Object -First 1)
Write-Host "INFO on the PATH this run was started with, the first ssh.exe is $(if ($inherited.Count) { "$(Plain $inherited[0].Source) ($(Version-Of $inherited[0].Source))" } else { 'none' })"
$clients = @()
if ($winSsh) { $clients += @{ Name = "Windows' ssh.exe"; Tag = "win"; Path = $winSsh } } else { Write-Host "INFO no Windows ssh.exe ($sys\OpenSSH\ssh.exe)" }
if ($tools) { $clients += @{ Name = "Git's ssh.exe"; Tag = "git"; Path = $tools.GitSsh } }
foreach ($c in $clients) { Write-Host "INFO $($c.Name): $($c.Path), $(Version-Of $c.Path)" }
if (-not $clients.Count) { Write-Host "SKIP ssh.ps1: no ssh.exe (neither Windows' own nor Git for Windows')"; Write-Host "TOTAL ssh.ps1: 0 passed, 0 failed"; exit 0 }

$run = Initialize-HaettyGuard -Name HAETTY_TEST_TMP
Set-HaettyClaudeGuard
$W = Join-Path $run "ssh"; Assert-HaettyPath $W
foreach ($d in $W, "$W\state\tabs", "$W\cfg", "$W\bin", "$W\home\local", "$W\home\roaming", "$W\claude", "$W\rec", "$W\out", "$W\inc", "$W\pf", "$W\inbox\haetty", "$W\w1", "$W\w2", "$W\app") { New-Item -ItemType Directory -Force $d | Out-Null }
[IO.File]::WriteAllText("$W\inbox\haetty\conpty", "a file where the shipped ConPTY's folder would be`n")
foreach ($v in @(Get-ChildItem env: | Where-Object { $_.Name -match '^(CLAUDE_CODE_.*|CLAUDECODE|CLAUDE_.*SESSION.*|HAETTY_SESSION_ID|HAETTY_PROXY_DIR|HAETTY_PROXIED|HAETTY_DUMP_FRAME|SSH_AUTH_SOCK|SSH_AGENT_PID|SSH_ASKPASS|SSH_ASKPASS_REQUIRE|DISPLAY)$' })) { Remove-Item -LiteralPath "env:$($v.Name)" }
$env:HAETTY_INSTANCE = "dev"; $env:HAETTY_SOCKET = "\\.\pipe\haetty-e2e-ssh-$PID"
$env:HAETTY_STATE_DIR = "$W\state"; $env:HAETTY_CONFIG_DIR = "$W\cfg"; $env:HAETTY_LOG = "debug"; $env:HAETTY_LOG_FILE = "$W\gui.log"
$env:CLAUDE_CONFIG_DIR = "$W\claude"; $env:USERPROFILE = "$W\home"; $env:HOME = "$W\home"
$env:LOCALAPPDATA = "$W\home\local"; $env:APPDATA = "$W\home\roaming"; $env:ProgramFiles = "$W\pf"; $env:ProgramW6432 = "$W\pf"
$env:GIT_CONFIG_NOSYSTEM = "1"; $env:GIT_CONFIG_GLOBAL = "NUL"
$env:HAETTY_SSH_CONFIG = "$W\ssh_config"
$base = @($sys, $env:SystemRoot, "$sys\Wbem", "$sys\WindowsPowerShell\v1.0")
$env:PATH = (@("$W\bin") + $base) -join ';'
Set-HaettyClaudeGuard

$asked = Complete-TestSshdTool (Start-TestSshdTool (Join-Path $sys "cmd.exe") @("/d", "/c", "echo %ProgramFiles%"))
$script:ChildProgramFiles = $asked.Out.Trim()
if ($asked.Rc -ne 0 -or -not (Test-HaettyInside $script:ChildProgramFiles $W)) {
    Write-Host "ssh.ps1: refusing: a program started from here has ProgramFiles '$(Plain $script:ChildProgramFiles)', not the run folder's (a new 64-bit process takes it from ProgramW6432)"; exit 3
}
function Get-TailscaleAsHaetty([string]$Path = $env:PATH) {
    foreach ($d in ($Path -split ';')) {
        if ($d -and [IO.Path]::IsPathRooted($d) -and (Test-Path -LiteralPath (Join-Path $d "tailscale.exe") -PathType Leaf)) { return (Join-Path $d "tailscale.exe") }
    }
    $inFiles = Join-Path $script:ChildProgramFiles "Tailscale\tailscale.exe"
    if (Test-Path -LiteralPath $inFiles -PathType Leaf) { return $inFiles }
    $null
}
function Assert-RunFolderTailscale([hashtable]$Environment) {
    foreach ($k in $Environment.Keys) { if ($k -match '^(ProgramFiles|ProgramW6432)$') { throw "ssh.ps1: refusing: a call may not change $k" } }
    $found = Get-TailscaleAsHaetty $(if ($Environment.ContainsKey("PATH")) { $Environment["PATH"] } else { $env:PATH })
    if ($found -and -not (Test-HaettyInside $found $W)) { throw "ssh.ps1: refusing: with this call's PATH haetty would run $(Plain $found), a tailscale outside the run folder" }
}

$fakeSource = @'
using System; using System.IO; using System.Text; using System.Diagnostics; using System.Runtime.InteropServices;
public static class SshFakes {
  [StructLayout(LayoutKind.Sequential)] struct IOC { public ulong r, w, o, rb, wb, ob; }
  [StructLayout(LayoutKind.Sequential)] struct BASIC { public long PerProcessUserTimeLimit; public long PerJobUserTimeLimit; public uint LimitFlags; public UIntPtr MinimumWorkingSetSize; public UIntPtr MaximumWorkingSetSize; public uint ActiveProcessLimit; public UIntPtr Affinity; public uint PriorityClass; public uint SchedulingClass; }
  [StructLayout(LayoutKind.Sequential)] struct EXT { public BASIC Basic; public IOC Io; public UIntPtr ProcessMemoryLimit; public UIntPtr JobMemoryLimit; public UIntPtr PeakProcessMemoryUsed; public UIntPtr PeakJobMemoryUsed; }
  [DllImport("kernel32.dll", CharSet = CharSet.Unicode)] static extern IntPtr GetCommandLineW();
  [DllImport("kernel32.dll", CharSet = CharSet.Unicode)] static extern IntPtr CreateJobObjectW(IntPtr sa, string name);
  [DllImport("kernel32.dll")] static extern bool SetInformationJobObject(IntPtr job, int cls, ref EXT info, int len);
  [DllImport("kernel32.dll")] static extern bool AssignProcessToJobObject(IntPtr job, IntPtr process);
  [DllImport("kernel32.dll")] static extern IntPtr GetCurrentProcess();
  static void EndMineWithMe() {
    IntPtr job = CreateJobObjectW(IntPtr.Zero, null);
    if (job == IntPtr.Zero) return;
    EXT x = new EXT(); x.Basic.LimitFlags = 0x2000;
    if (SetInformationJobObject(job, 9, ref x, Marshal.SizeOf(typeof(EXT)))) AssignProcessToJobObject(job, GetCurrentProcess());
  }
  static readonly Encoding Utf8 = new UTF8Encoding(false);
  static string Rest(string line) {
    int i = 0;
    if (line.Length > 0 && line[0] == '"') { i = line.IndexOf('"', 1); i = i < 0 ? line.Length : i + 1; }
    else { for (; i < line.Length && line[i] != ' ' && line[i] != '\t'; i++) { } }
    for (; i < line.Length && (line[i] == ' ' || line[i] == '\t'); i++) { }
    return line.Substring(i);
  }
  public static int Main(string[] a) {
    string self = Process.GetCurrentProcess().MainModule.FileName;
    string me = Path.GetFileNameWithoutExtension(self).ToLowerInvariant();
    string dir = Environment.GetEnvironmentVariable("HAETTY_TEST_RECORD");
    if (!string.IsNullOrEmpty(dir)) {
      StringBuilder sb = new StringBuilder("self=" + self + "\n");
      foreach (string x in a) sb.Append("arg=" + x + "\n");
      File.WriteAllText(Path.Combine(dir, me + "-" + DateTime.UtcNow.Ticks.ToString("d20") + "-" + Process.GetCurrentProcess().Id + ".txt"), sb.ToString(), Utf8);
    }
    if (me == "tailscale") {
      if (a.Length != 2 || a[0] != "status" || a[1] != "--json") return 2;
      Console.Out.Write(File.ReadAllText(Path.Combine(Path.GetDirectoryName(self), "tailscale-status.json"), Utf8));
      return 0;
    }
    string code = Environment.GetEnvironmentVariable("HAETTY_TEST_SSH_EXIT");
    if (!string.IsNullOrEmpty(code)) { Console.WriteLine("fake ssh: ending with " + code); return int.Parse(code); }
    string real = Environment.GetEnvironmentVariable("HAETTY_TEST_SSH_REAL");
    if (string.IsNullOrEmpty(real)) { Console.Error.WriteLine("recording ssh: HAETTY_TEST_SSH_REAL names no ssh"); return 254; }
    int seconds;
    if (!int.TryParse(Environment.GetEnvironmentVariable("HAETTY_TEST_SSH_SECONDS"), out seconds) || seconds < 1 || seconds > 86400) seconds = 900;
    ProcessStartInfo start = new ProcessStartInfo(real, Rest(Marshal.PtrToStringUni(GetCommandLineW())));
    start.UseShellExecute = false;
    Console.CancelKeyPress += delegate(object sender, ConsoleCancelEventArgs e) { e.Cancel = true; };
    EndMineWithMe();
    using (Process child = Process.Start(start)) {
      if (child.WaitForExit(seconds * 1000)) return child.ExitCode;
      try { child.Kill(); } catch (Exception) { }
      child.WaitForExit(5000);
      Console.Error.WriteLine("recording ssh: the real ssh still ran after " + seconds + " s and was ended");
      return 253;
    }
  }
}
'@
[IO.File]::WriteAllText("$W\fakes.cs", $fakeSource)
$ps5 = Join-Path $sys "WindowsPowerShell\v1.0\powershell.exe"
& $ps5 -NoProfile -NonInteractive -Command "Add-Type -TypeDefinition ([IO.File]::ReadAllText('$W\fakes.cs')) -OutputAssembly '$W\bin\ssh.exe' -OutputType ConsoleApplication" | Out-Null
if (-not (Test-Path -LiteralPath "$W\bin\ssh.exe")) { Write-Host "ssh.ps1: the recording ssh.exe was not built"; exit 2 }
Copy-Item -LiteralPath "$W\bin\ssh.exe" "$W\bin\tailscale.exe"
foreach ($d in "$W\w1", "$W\w2", "$W\app") { Copy-Item -LiteralPath "$W\bin\ssh.exe" (Join-Path $d "ssh.exe") }
$status = '{"BackendState":"Running","Self":{"HostName":"here","DNSName":"here.t.ts.net.","Online":true},' +
    '"Peer":{"k1":{"HostName":"127.0.0.1","DNSName":"","TailscaleIPs":["127.0.0.1"],"Online":true,"sshHostKeys":["x"]},' +
    '"k2":{"HostName":"far","DNSName":"far.t.ts.net.","TailscaleIPs":["100.64.0.9"],"Online":false}}}'
[IO.File]::WriteAllText("$W\bin\tailscale-status.json", $status + "`n")
$found = Get-TailscaleAsHaetty
if (-not $found -or -not (Test-HaettyInside $found $W)) { Write-Host "ssh.ps1: refusing: the tailscale haetty would run is $(if ($found) { Plain $found } else { 'none' }), not the run folder's"; exit 3 }
foreach ($d in ($env:PATH -split ';')) {
    if ($d -and -not (Test-HaettyInside $d $W) -and ((Test-HaettyClaudeIn $d) -or (Test-Path -LiteralPath (Join-Path $d "tailscale.exe")) -or (Test-Path -LiteralPath (Join-Path $d "ssh.exe")))) {
        Write-Host "ssh.ps1: refusing: $(Plain $d), a folder of this run's PATH outside the run folder, holds a claude, a tailscale.exe or an ssh.exe"; exit 3
    }
}
Write-Host "INFO this run's PATH: its bin folder, then $(($base | ForEach-Object { $_ -replace [regex]::Escape($env:SystemRoot), '%SystemRoot%' }) -join ', '); the tailscale haetty finds: the run folder's bin\tailscale.exe; ProgramFiles as a program started from here has it (asked of cmd.exe): an empty folder of the run; a Tailscale\tailscale.exe in this PC's own ProgramFiles: $(if ($realTailscale) { 'there is one (never run from here)' } else { 'none' })"

function Invoke-Haetty([string[]]$Arguments, [hashtable]$Environment = @{}, [int]$TimeoutMs = 60000, [string]$File = $Exe) {
    Assert-RunFolderTailscale $Environment
    $with = @{ HAETTY_LOG = "warn"; HAETTY_LOG_FILE = $null }
    foreach ($k in $Environment.Keys) { $with[$k] = $Environment[$k] }
    Complete-TestSshdTool (Start-TestSshdTool $File $Arguments $with) $TimeoutMs
}
function Start-Session([string]$Name, [string[]]$Program, [string[]]$Steps, [hashtable]$Environment = @{}, [int]$Cols = 100, [int]$Rows = 30, [int]$Seconds = 90) {
    $al = @("--cols", "$Cols", "--rows", "$Rows", "--timeout", "$Seconds", "--trace", "--dump", "vt", "--cwd", $W)
    foreach ($one in $Steps) { $al += @("-e", $one) }
    $al += @("--") + $Program
    Assert-RunFolderTailscale $Environment
    $with = @{ HAETTY_LOG = "warn"; HAETTY_LOG_FILE = $null }
    foreach ($k in $Environment.Keys) { $with[$k] = $Environment[$k] }
    [pscustomobject]@{ Name = $Name; Run = (Start-TestSshdTool $headless $al $with); Seconds = $Seconds }
}
function Complete-Session($Session) {
    $r = Complete-TestSshdTool $Session.Run (($Session.Seconds + 20) * 1000)
    [IO.File]::WriteAllText("$W\out\$($Session.Name).trace.txt", $r.Err)
    [IO.File]::WriteAllText("$W\out\$($Session.Name).vt.txt", $r.Out)
    $exit = $null
    if ($r.Err -match '\[event\] exited ExitStatus \{ code: Some\((\d+)\)') { $exit = [int64]$Matches[1] }
    $pty = if ($r.Err -match '(?m)^\[pty\] (.*?) pid=') { $Matches[1] } else { "" }
    $failed = if ($r.Err -match '(?m)^haetty-headless: (step .*)$') { $Matches[1].Trim() } else { "" }
    $modes = @([regex]::Matches($r.Err, '(?m)^\[modes\] Modes \{ alt_screen: (true|false)') | ForEach-Object { $_.Groups[1].Value })
    [pscustomobject]@{ Name = $Session.Name; Rc = $r.Rc; TimedOut = $r.TimedOut; Exit = $exit; Pty = $pty; Failed = $failed; Modes = $modes; Vt = $r.Out; Trace = $r.Err }
}
function Invoke-Session([string]$Name, [string[]]$Program, [string[]]$Steps, [hashtable]$Environment = @{}, [int]$Cols = 100, [int]$Rows = 30, [int]$Seconds = 90) {
    Complete-Session (Start-Session $Name $Program $Steps $Environment $Cols $Rows $Seconds)
}
function Saved([string]$Name) { $f = "$W\out\$Name.txt"; if (Test-Path -LiteralPath $f) { [IO.File]::ReadAllText($f, [Text.Encoding]::UTF8) } else { "" } }
function Why($Result) { "exit status $($Result.Exit), headless $($Result.Rc)$(if ($Result.TimedOut) { ' (timed out)' }), $($Result.Failed); the end of the trace: $(Last-Lines $Result.Trace 4)" }
function Records([string]$Dir, [string]$Kind) {
    foreach ($file in @(Get-ChildItem -LiteralPath $Dir -Filter "$Kind-*.txt" -ErrorAction SilentlyContinue | Sort-Object Name)) {
        $lines = @([IO.File]::ReadAllText($file.FullName, [Text.Encoding]::UTF8) -split "`n" | Where-Object { $_ })
        [pscustomobject]@{ Self = ($lines | Where-Object { $_ -like 'self=*' } | Select-Object -First 1).Substring(5); Args = @($lines | Where-Object { $_ -like 'arg=*' } | ForEach-Object { $_.Substring(4) }) }
    }
}
function New-RecordDir([string]$Name) { $made = "$W\rec\$Name"; New-Item -ItemType Directory -Force $made | Out-Null; $made }
function Invoke-WindowHalf {
    $client = $clients[0]
    $rec = New-RecordDir "window"
    $env:HAETTY_TEST_SSH_REAL = $client.Path; $env:HAETTY_TEST_RECORD = $rec; $env:HAETTY_SSH_CONFIG = $client.Config; $env:HAETTY_DUMP_FRAME = "$W\f.ppm"
    [IO.File]::WriteAllText("$W\cfg\config", "ssh-host.test-a.dir = `"$subDir`"`nssh-host.test-b.command = echo `"ran on b: `$TERM_PROGRAM`"; exec sh`n")
    $newest = { @(Sessions | Sort-Object created_ms)[-1].id }
    $screen = { (Run-Cli @("status", "--screen", (& $newest))).out }
    $shows = { param([string]$Text, [int]$Ms = 30000) Wait-For { (& $screen) -match [regex]::Escape($Text) } $Ms }
    $started = { @(Records $rec "ssh" | Where-Object { $_.Args -notcontains "-G" }) }
    $tail = { Plain ((@((& $screen) -split "`r?`n" | Where-Object { $_.Trim() }) | Select-Object -Last 4) -join ' | ') }
    $log = { param([string]$Pattern) Plain ((@(Select-String -Path "$W\gui.log" -Pattern $Pattern -ErrorAction SilentlyContinue | Select-Object -Last 2 | ForEach-Object { $_.Line }) -join ' | ')) }
    try {
        Assert-RunFolderTailscale @{}
        Open-Gui 120 30 "cmd.exe" @("/k") $W
        $n0 = @(Sessions).Count
        Palette "SSH: connect"
        if (Wait-For { (Log-Count 'hosts: 3 rows \(tailscale installed\)') -ge 1 } 20000) { Ok "window: the Hosts screen read both sources (3 rows, tailscale installed)" } else { Bad "window: hosts read" (& $log 'hosts:') }
        Keys "{DOWN}"; Keys "{ENTER}"
        if (& $shows 'remote$') { Ok "window: Enter on test-a: a remote shell in a new tab" } else { Bad "window: connect" (& $tail) }
        if (@(Sessions).Count -eq $n0 + 1) { Ok "window: one new tab" } else { Bad "window: tab" "$(@(Sessions).Count) sessions, $n0 before" }
        $got = @(@(& $started) | Select-Object -Last 1 | ForEach-Object { $_.Args })
        $want = @("-F", $client.Config, "-t", "--", "test-a", "cd '$subDir' && $remoteShell")
        if (($got -join "`n") -ceq ($want -join "`n")) { Ok "window: the tab's ssh got -F, -t, --, the host, and the folder and the environment as one argument" } else { Bad "window: arguments" (Plain ($got -join ' | ')) }
        $options = @($got | Select-Object -First ([Math]::Max(0, [array]::IndexOf($got, "--"))))
        if ($got.Count -and -not @($options | Where-Object { $_ -cmatch '^-(A|L|R|D|o)' }).Count) { Ok "window: no forwarding and no option of haetty's own" } else { Bad "window: forwarding" (Plain ($options -join ' ')) }
        Keys "show-env{ENTER}"
        if (& $shows "C=truecolor P=haetty T=xterm-256color D=[sub dir]") { Ok "window: COLORTERM, TERM_PROGRAM and TERM reach the remote shell, in ssh-host.test-a.dir" } else { Bad "window: environment" (& $tail) }
        Keys "show-colour{ENTER}"
        [void](& $shows "COLOUR-DONE")
        Snap "colour"
        $frame = [Text.Encoding]::GetEncoding(28591).GetString([IO.File]::ReadAllBytes("$W\colour.ppm"))
        if ($frame.Contains(("" + [char]17 + [char]34 + [char]51) * 4)) { Ok "window: a 24-bit colour from the remote shell is drawn as given (17,34,51)" } else { Bad "window: 24-bit" "not in the window's frame" }
        Keys "show-hangul{ENTER}"
        if (& $shows "ab한글|d") { Ok "window: Hangul is two cells wide over ssh (ab한글|d)" } else { Bad "window: Hangul" (& $tail) }

        $lost = & $newest
        [void](Wait-For { @(Get-TestSshdConnection $S).Count -eq 1 } 10000)
        $dropped = Stop-TestSshdConnection $S
        if ($dropped -eq 1 -and (Wait-For { (Log-Count 'the connection dropped') -ge 1 } 20000)) { Ok "window: the drop: the tab stays ($(& $log 'the connection dropped'))" } else { Bad "window: drop" "dropped $dropped; $(& $log 'exited')" }
        $code = @(Sessions | Where-Object { $_.id -eq $lost } | ForEach-Object { $_.exit_code })
        if ($code.Count -eq 1 -and $code[0] -eq 255) { Ok "window: the session exited 255" } else { Bad "window: 255" "exit code '$($code -join ' ')'" }
        Keys "{ENTER}"
        if (Wait-For { (Log-Count 'hosts: tab \d+ reconnected') -ge 1 } 20000) { Ok "window: Enter reconnected" } else { Bad "window: reconnect" (& $log 'hosts:') }
        if (& $shows 'remote$') { Ok "window: a remote shell again" } else { Bad "window: again" (& $tail) }
        if (-not @(Sessions | Where-Object { $_.id -eq $lost }).Count) { Ok "window: the dropped session was closed" } else { Bad "window: old session" "still listed" }

        Palette "SSH: connect"
        [void](Wait-For { (Log-Count 'hosts: 3 rows') -ge 2 } 20000)
        Keys "c"
        if (& $shows "ran on b: haetty") { Ok "window: c: ssh-host.test-b.command on the host, with TERM_PROGRAM" } else { Bad "window: c" "$(& $tail); $(Plain ((@(& $started) | Select-Object -Last 1 | ForEach-Object { $_.Args }) -join ' | '))" }

        Palette "Save tabs"
        $saved = Wait-For { @(Get-ChildItem "$W\state\tabs" -File -Recurse -ErrorAction SilentlyContinue | Where-Object { Select-String -LiteralPath $_.FullName -Pattern "test-b" -SimpleMatch -Quiet }).Count -ge 1 } 10000
        if ($saved) { Ok "window: the connection is in the saved tab set" } else { Bad "window: saved" ((Get-ChildItem "$W\state\tabs" -File -Recurse -ErrorAction SilentlyContinue | ForEach-Object { $_.Name }) -join ' ') }
        $n1 = @(& $started).Count
        Palette "Open saved tabs"
        if (Wait-For { @(& $started).Count -ge $n1 + 2 } 30000) { Ok "window: opening the set started ssh once per connection tab" } else { Bad "window: restore" "$n1 -> $(@(& $started).Count); $(& $log 'tab set|palette|action')" }
        Stop-Gui
        foreach ($set in @(Get-ChildItem -LiteralPath "$W\state\tabs" -File -ErrorAction SilentlyContinue)) { Remove-Item -LiteralPath $set.FullName -Force }

        $script:Gui = Start-Process -FilePath $Exe -ArgumentList @("ssh", "test-a") -WorkingDirectory $W -PassThru
        [void](Wait-For { $script:Gui.Refresh(); $script:Gui.MainWindowHandle -ne 0 } 15000)
        Start-Sleep 2
        Focus-Diag "window up (haetty ssh test-a)"
        if (& $shows 'remote$' 40000) { Ok "window: haetty ssh test-a: a window whose tab is the connection" } else { Bad "window: haetty ssh" (& $tail) }
        if (Log-Has @("PRIVATE KEY")) { Bad "window: log" "key material in a log" } else { Ok "window: no key material in any log" }
    } catch { Script-Error $_ } finally {
        Stop-All
        foreach ($v in "HAETTY_TEST_SSH_REAL", "HAETTY_TEST_RECORD", "HAETTY_DUMP_FRAME") { Remove-Item -LiteralPath "env:$v" -ErrorAction SilentlyContinue }
        $env:HAETTY_SSH_CONFIG = $clients[0].Config
    }
}
$hosts = @(
    @{ Name = "the ConPTY haetty ships"; Tag = "shipped"; Env = @{}; Want = '^conpty embedded ' },
    @{ Name = "Windows' own console host"; Tag = "inbox"; Env = @{ LOCALAPPDATA = "$W\inbox" }; Want = '^conpty in-box conhost' }
)
$remoteShell = 'exec env COLORTERM=truecolor TERM_PROGRAM=haetty "$SHELL" -l'
$S = $null
try {
    $user = ""
    if ($tools) {
        $S = Start-TestSshd -Dir "$W\sshd" -GitRoot $tools.Root
        $S.ClientHome = "$W\home"
        Ok "an isolated sshd on 127.0.0.1:$($S.Port) (pid $($S.ListenerPid)), its probe passed"
        foreach ($line in $S.Evidence) { Write-Host "INFO $(Plain $line)" }
        $user = $S.User
        $script:RealNames += $user
        $port = $S.Port
        $subDir = "$(ConvertTo-TestSshdPosix $S.RemoteHome)/sub dir"
        New-Item -ItemType Directory -Force (Join-Path $S.RemoteHome "sub dir") | Out-Null
        [IO.File]::WriteAllText((Join-Path $S.RemoteHome ".profile"), "PS1='remote`$ '`n")
        $remoteScripts = @{
            "show-tty"    = 'printf ''TTY=%s SIZE=%s\n'' "$(tty)" "$(stty size)"'
            "show-env"    = 'printf ''C=%s P=%s T=%s D=[%s]\n'' "$COLORTERM" "$TERM_PROGRAM" "$TERM" "$(basename "$(pwd)")"'
            "show-alt"    = "printf '\033[?1049h\033[H\033[2JALT-SCREEN-ON\n'`nread -r line`nprintf '\033[?1049l'`necho ALT-SCREEN-OFF"
            "show-colour" = 'printf ''\033[48;2;17;34;51m          \033[0m \033[38;5;196mRED\033[0m COLOUR-DONE\n'''
            "show-hangul" = 'printf ''ab\355\225\234\352\270\200cd\r\033[6C|\n'''
        }
        foreach ($k in $remoteScripts.Keys) { [IO.File]::WriteAllText((Join-Path $S.RemoteBin $k), "#!/bin/sh`n$($remoteScripts[$k])`n") }
    } else {
        Write-Host "INFO no Git for Windows sshd.exe (<Git>\usr\bin\sshd.exe): no remote; the list, the resolution of ``ssh`` and what a fake ssh can show"
        $port = 9
        $user = "nobody"
        New-Item -ItemType Directory -Force "$W\sshd\k" | Out-Null
    }

    $fwd = { param($x) $x -replace '\\', '/' }
    $blocks = "Host test-a`n  HostName 127.0.0.1`n  Port $port`nHost *.wild`n  User nobody`nMatch originalhost test-b`n  Port $port`nHost *`n  User $user`n  BatchMode yes`n"
    foreach ($c in $clients) {
        $c.Config = if ($c.Tag -eq "git") { "$W\home\.ssh\config" } else { "$W\ssh_config" }
        $include = if ($c.Tag -eq "git") { "inc/*.conf" } else { "$(& $fwd "$W\inc")/*.conf" }
        $included = if ($c.Tag -eq "git") { "$W\home\.ssh\inc\more.conf" } else { "$W\inc\more.conf" }
        New-Item -ItemType Directory -Force (Split-Path $included) | Out-Null
        [IO.File]::WriteAllText($included, "Host test-b`n  HostName 127.0.0.1`n")
        Protect-TestSshFile $included
        if ($S) {
            Write-TestSshConfig $S $c.Config "Include $include`n$blocks"
            foreach ($alias in "test-a", "test-b") { foreach ($line in @(Test-TestSshConfigIsolation $S $alias -Config $c.Config -Ssh @($c.Path))) { Write-Host "INFO $(Plain $line)" } }
        } else {
            $keep = "Host *`n  IdentityFile $(& $fwd "$W\sshd\k\none")`n  IdentitiesOnly yes`n  IdentityAgent none`n  UserKnownHostsFile $(& $fwd "$W\sshd\known_hosts")`n  GlobalKnownHostsFile $(& $fwd "$W\sshd\known_hosts_global")`n  StrictHostKeyChecking yes`n  ControlMaster no`n  ControlPath none`n"
            [IO.File]::WriteAllText($c.Config, "Include $include`n$blocks$keep")
        }
    }
    $env:HAETTY_SSH_CONFIG = $clients[0].Config
    Write-Host "INFO a config per client, the same hosts: Windows' own ssh.exe gets one whose Include is an absolute path with a drive letter (ssh_config(5): a relative one is looked up in ~/.ssh, which for it is the account's, whatever -F says); Git's gets <home>\.ssh\config with a relative Include, as a person's config has it (seen: it does not follow an Include written with a drive letter)"

    foreach ($c in $clients) {
        $rec = New-RecordDir "list-$($c.Tag)"
        $with = @{ HAETTY_TEST_RECORD = $rec; HAETTY_TEST_SSH_REAL = $c.Path; HAETTY_SSH_CONFIG = $c.Config }
        $r = Invoke-Haetty @("ssh", "--list", "--json") $with
        $rows = $null
        try { $rows = @($r.Out | ConvertFrom-Json) } catch {}
        $by = @{}; foreach ($row in @($rows)) { $by[$row.name] = $row }
        $names = (@($rows) | ForEach-Object { $_.name }) -join ' '
        $merged = @("test-a", "test-b" | Where-Object { $by[$_] -and $by[$_].source -eq "ssh config, tailscale" -and $by[$_].online -eq $true -and $by[$_].tailscale_ssh -eq $true }).Count
        if ($r.Rc -eq 0 -and $names -eq "test-b test-a far.t.ts.net" -and $merged -eq 2 -and $by["test-b"].address -eq "$user@127.0.0.1:$port" -and $by["test-a"].address -eq "$user@127.0.0.1:$port" -and
            $by["far.t.ts.net"].source -eq "tailscale" -and $by["far.t.ts.net"].online -eq $false) {
            Ok "ssh --list --json ($($c.Name)): the Include followed, no wildcard host, the Match applied (test-b's port), both aliases of the tailscale device merged with it"
        } else { Bad "list ($($c.Name))" "exit $($r.Rc): $(Plain (Rows-Shown $rows)) $(Last-Lines $r.Err)" }
        $asked = @(Records $rec "ssh")
        $shape = @($asked | Where-Object { $_.Args.Count -eq 5 -and $_.Args[0] -eq "-F" -and $_.Args[1] -eq $c.Config -and $_.Args[2] -eq "-G" -and $_.Args[3] -eq "--" })
        $told = @(Records $rec "tailscale")
        if ($asked.Count -eq 2 -and $shape.Count -eq 2 -and (($asked | ForEach-Object { $_.Args[4] }) -join ' ') -eq "test-b test-a" -and $told.Count -eq 1 -and ($told[0].Args -join ' ') -eq "status --json") {
            Ok "ssh --list ($($c.Name)): haetty ran ``ssh -F <the config> -G -- HOST`` once per config host and asked tailscale only for ``status --json``"
        } else { Bad "list's commands ($($c.Name))" "ssh: $(($asked | ForEach-Object { Plain ($_.Args -join ' ') }) -join ' ; '); tailscale: $(($told | ForEach-Object { $_.Args -join ' ' }) -join ' ; ')" }
        $r = Invoke-Haetty @("ssh", "--list") $with
        $text = @($r.Out -split "`r?`n" | Where-Object { $_ } | ForEach-Object { ($_ -replace '\s+', ' ').Trim() })
        if ($r.Rc -eq 0 -and ($text -join ' / ') -eq "test-b online ssh config, tailscale $user@127.0.0.1:$port / test-a online ssh config, tailscale $user@127.0.0.1:$port / far.t.ts.net offline tailscale") {
            Ok "ssh --list ($($c.Name)): the text list, one row per machine"
        } else { Bad "text list ($($c.Name))" "exit $($r.Rc): $(Plain (($text | ForEach-Object { if ($_ -match '^(test-[ab]|far\.t\.ts\.net) ') { $_ } else { '<a row this test did not make>' } }) -join ' / '))" }
    }

    if ($Window) {
        if ($S) { Invoke-WindowHalf } else { Write-Host "INFO -Window: nothing added: the window half needs the remote (no Git for Windows sshd.exe)" }
    }

    $first = $clients[0]
    $two = (@("$W\w1", "$W\w2") + $base) -join ';'
    $rec = New-RecordDir "which-own"
    $r = Invoke-Haetty @("ssh", "--list", "--json") @{ PATH = $two; HAETTY_TEST_RECORD = $rec; HAETTY_TEST_SSH_REAL = $first.Path }
    $rows = $null
    try { $rows = @($r.Out | ConvertFrom-Json) } catch {}
    if ($r.Rc -eq 0 -and ((@($rows) | ForEach-Object { $_.name }) -join ' ') -eq "test-b test-a") {
        Ok "no tailscale.exe on PATH and none in the ProgramFiles the run's programs get: the list is the config's two hosts alone$(if ($realTailscale) { ' (this PC''s own Tailscale was not asked)' })"
    } else { Bad "a list without tailscale" "exit $($r.Rc): $(Plain (Rows-Shown $rows))" }
    $own = @(Records $rec "ssh" | ForEach-Object { $_.Self } | Sort-Object -Unique)
    $rec = New-RecordDir "which-tab"
    $t = Invoke-Session "which-tab" @("ssh", "-V") @("wait-exit 20000") @{ PATH = $two; HAETTY_TEST_RECORD = $rec; HAETTY_TEST_SSH_REAL = $first.Path }
    $tab = @(Records $rec "ssh" | ForEach-Object { $_.Self } | Sort-Object -Unique)
    if ($own.Count -eq 1 -and $own[0] -ieq "$W\w1\ssh.exe" -and $tab.Count -eq 1 -and $tab[0] -ieq "$W\w1\ssh.exe" -and $t.Exit -eq 0) {
        Ok "which ssh: with an ssh.exe in two folders of PATH, haetty's own ``ssh -G`` and a session's program ``ssh`` are both the first folder's"
    } else { Bad "which ssh" "haetty's own: $(Plain ($own -join ', ')); a session's: $(Plain ($tab -join ', ')); $(Why $t)" }
    Move-Item -LiteralPath "$W\w1\ssh.exe" "$W\w1\ssh.kept"
    [IO.File]::WriteAllText("$W\w1\ssh.cmd", "@echo self=%~f0> `"%HAETTY_TEST_RECORD%\ssh-cmd-%RANDOM%.txt`"`r`n@`"$W\w2\ssh.exe`" %*`r`n")
    $rec = New-RecordDir "which-cmd-own"
    $r = Invoke-Haetty @("ssh", "--list", "--json") @{ PATH = $two; HAETTY_TEST_RECORD = $rec; HAETTY_TEST_SSH_REAL = $first.Path }
    $ownCmd = @(Get-ChildItem -LiteralPath $rec -Filter "ssh-cmd-*.txt").Count
    $rec = New-RecordDir "which-cmd-tab"
    $t = Invoke-Session "which-cmd-tab" @("ssh", "-V") @("wait-exit 20000") @{ PATH = $two; HAETTY_TEST_RECORD = $rec; HAETTY_TEST_SSH_REAL = $first.Path }
    $tabCmd = @(Get-ChildItem -LiteralPath $rec -Filter "ssh-cmd-*.txt").Count
    Remove-Item -LiteralPath "$W\w1\ssh.cmd"
    Move-Item -LiteralPath "$W\w1\ssh.kept" "$W\w1\ssh.exe"
    Write-Host "INFO which ssh, an ssh.cmd in the first folder and an ssh.exe in the second: haetty's own ``ssh -G`` $(if ($ownCmd) { 'ran the ssh.cmd' } else { 'passed the ssh.cmd by (it looks for ssh.exe)' }); a session's program ``ssh`` $(if ($tabCmd) { 'is the ssh.cmd (PATHEXT, folder by folder)' } else { 'is not the ssh.cmd' })"
    $linked = $false
    try { New-Item -ItemType HardLink -Path "$W\app\haetty.exe" -Target $Exe -ErrorAction Stop | Out-Null; $linked = $true } catch {}
    if ($linked) {
        $rec = New-RecordDir "which-beside"
        $r = Invoke-Haetty @("ssh", "--list", "--json") @{ PATH = $two; HAETTY_TEST_RECORD = $rec; HAETTY_TEST_SSH_REAL = $first.Path } 60000 "$W\app\haetty.exe"
        $beside = @(Records $rec "ssh" | ForEach-Object { $_.Self } | Sort-Object -Unique)
        Write-Host "INFO which ssh, an ssh.exe beside haetty.exe and others on PATH: haetty's own ``ssh -G`` ran $(($beside | ForEach-Object { if ($_ -ieq "$W\app\ssh.exe") { 'the one beside haetty.exe' } elseif ($_ -ieq "$W\w1\ssh.exe") { "PATH's first" } else { Plain $_ } }) -join ', ') (a session's program is looked up on PATH alone)"
        Remove-Item -LiteralPath "$W\app\haetty.exe" -Force
    } else { Write-Host "INFO which ssh, an ssh.exe beside haetty.exe: not tried (no hard link to haetty.exe from the run folder)" }

    $refused = @(@("ssh"), @("ssh", "--list", "--bogus"), @("ssh", "--claude"))
    $wrong = foreach ($line in $refused) {
        $r = Invoke-Haetty $line
        if ($r.Rc -ne 2 -or $r.Out.Trim() -or -not $r.Err.Trim().StartsWith("usage: haetty ssh [--claude] HOST | haetty ssh --list [--json]")) { "[$($line -join ' ')] exit $($r.Rc), '$(Last-Lines $r.Err 1)'" }
    }
    if (-not $wrong) { Ok "haetty ssh with a command line that cannot be used ($($refused.Count) of them): the usage line on the error stream, exit 2, no window" } else { Bad "usage" ($wrong -join '; ') }

    foreach ($made in @("a", "in-a"), @("b", "in-b")) {
        New-Item -ItemType Directory -Force "$W\two\$($made[0])\.ssh\more" | Out-Null
        [IO.File]::WriteAllText("$W\two\$($made[0])\.ssh\more\one.conf", "Host $($made[1])-included`n  HostName 127.0.0.1`n")
        [IO.File]::WriteAllText("$W\two\$($made[0])\.ssh\config", "Include ~/.ssh/more/*.conf`nHost $($made[1])`n  HostName 127.0.0.1`n  Port 9`n")
    }
    $twoHomes = @{ HAETTY_SSH_CONFIG = $null; USERPROFILE = "$W\two\a"; HOME = "$W\two\b"; HOMEDRIVE = $null; HOMEPATH = $null }
    $rec = New-RecordDir "two-homes-own"
    $r = Invoke-Haetty @("ssh", "--list", "--json") ($twoHomes + @{ PATH = (@("$W\w1") + $base) -join ';'; HAETTY_TEST_RECORD = $rec; HAETTY_TEST_SSH_EXIT = "0" })
    $rows = $null
    try { $rows = @($r.Out | ConvertFrom-Json) } catch {}
    $names = (@($rows) | ForEach-Object { $_.name }) -join ' '
    $asked = @(Records $rec "ssh")
    $noFile = @($asked | Where-Object { $_.Args -contains "-F" }).Count -eq 0
    if ($r.Rc -eq 0 -and $names -eq "in-a-included in-a" -and $asked.Count -eq 2 -and $noFile) {
        Ok "two made-up homes, no HAETTY_SSH_CONFIG, an ssh.exe on PATH that is no MSYS program (a fake; no ssh ran): the list is USERPROFILE's config (in-a and its ``Include ~/…``), the one Windows' own ssh.exe reads whatever HOME says"
    } else { Bad "two homes, Windows' own ssh.exe" "the list: $(Plain (Rows-Shown $rows)) (wanted in-a-included and in-a alone); ssh was asked $($asked.Count) times, without -F: $noFile; $(Last-Lines $r.Err 2)" }
    if ($tools) {
        $probe = Complete-TestSshdTool (Start-TestSshdTool $tools.GitSsh @("-F", "$W\two\b\.ssh\config", "-G", "in-b") $twoHomes)
        $known = @(@($probe.Out -split "`r?`n" | Where-Object { $_ -like 'userknownhostsfile *' } | Select-Object -First 1) -split ' ' | Select-Object -Skip 1 | Where-Object { $_ })
        $follows = $known.Count -gt 0 -and -not @($known | Where-Object { -not (Test-HaettyInside (ConvertFrom-TestSshdPosix $_) "$W\two\b") }).Count
        if (-not $follows) {
            Write-Host "INFO two made-up homes, Git's ssh.exe: not tried: asked with -F, its ~ is not the HOME it was given (userknownhostsfile: $(Plain ($known -join ' '))), so it must not run without -F here"
        } else {
            $r = Invoke-Haetty @("ssh", "--list", "--json") ($twoHomes + @{ PATH = (@("$($tools.Root)\usr\bin") + $base) -join ';' })
            $rows = $null
            try { $rows = @($r.Out | ConvertFrom-Json) } catch {}
            $names = (@($rows) | ForEach-Object { $_.name }) -join ' '
            if ($r.Rc -eq 0 -and $names -eq "in-b-included in-b" -and "$($rows[1].address)" -match '@127\.0\.0\.1:9$') {
                Ok "two made-up homes, no HAETTY_SSH_CONFIG, Git's ssh.exe first on PATH (its ~ seen to be HOME first, with -F): the list is HOME's config (in-b and its ``Include ~/…``), and Git's own ``ssh -G in-b`` without -F read the same file (127.0.0.1:9)"
            } else { Bad "two homes, Git's ssh.exe" "the list: $(Plain (Rows-Shown $rows)) (wanted in-b-included and in-b at 127.0.0.1:9, alone); $(Last-Lines $r.Err 2)" }
        }
    }

    if ($S) {
        foreach ($c in $clients) {
            foreach ($h in $hosts) {
                $n = "term-$($c.Tag)-$($h.Tag)"
                $program = @($c.Path, "-F", $c.Config, "-t", "--", "test-a", "cd '$subDir' && $remoteShell")
                $steps = @(
                    "wait-text remote`$ 40000", "type show-tty\n", "wait-text SIZE=30 100 20000", "type show-env\n", "wait-text C=truecolor P=haetty T=xterm-256color 20000", "save $W\out\$n-first.txt",
                    "resize 90 24", "sleep 800", "type \n", "sleep 600", "save $W\out\$n-resized.txt", "type show-tty\n", "wait-idle 700 10000", "save $W\out\$n-size.txt",
                    "type show-alt\n", "wait-text ALT-SCREEN-ON 20000", "modes", "save $W\out\$n-alt.txt", "type \n", "wait-text ALT-SCREEN-OFF 20000", "modes",
                    "type show-colour\n", "wait-text COLOUR-DONE 20000", "type show-hangul\n", "wait-text ab한글|d 20000",
                    "type printf 'typed=[%s]\\n' 한글X", "key left", "type Y\n", "wait-text typed=[한글YX] 20000", "save $W\out\$n-last.txt"
                )
                $t = Invoke-Session $n $program $steps $h.Env
                $firstScreen = Saved "$n-first"; $altScreen = Saved "$n-alt"; $lastScreen = Saved "$n-last"
                $where = "$($c.Name) in $($h.Name)"
                if ($t.Pty -notmatch $h.Want) { Bad "$where" "the session ran in '$($t.Pty)'; $(Why $t)"; continue }
                Write-Host "INFO ${where}: $($t.Pty)"
                $afterResize = @((Saved "$n-resized") -split "`r?`n" | Where-Object { $_.Trim() })
                $prompts = 0
                for ($at = $afterResize.Count - 1; $at -ge 0 -and $afterResize[$at].Trim() -eq 'remote$'; $at--) { $prompts++ }
                Write-Host "INFO ${where}: the Enter typed first after the resize $(if ($prompts -ge 2) { 'arrived' } elseif ($prompts -eq 1) { 'was LOST (not judged here: a program of Git for Windows sometimes loses the first key after a resize, with and without ssh)' } else { "left $prompts prompt lines at the end of the screen" })"
                if ($firstScreen -match 'TTY=/dev/pty\d+ SIZE=30 100') { Ok "${where}: the remote side has a terminal ($($Matches[0])) of the session's 100x30" } else { Bad "$where terminal" (Why $t) }
                if ($firstScreen -match [regex]::Escape("C=truecolor P=haetty T=xterm-256color D=[sub dir]")) { Ok "${where}: COLORTERM, TERM_PROGRAM and TERM reach the remote shell, in the folder with a space" } else { Bad "$where environment" "$(Last-Lines $firstScreen 4); $(Why $t)" }
                $sizes = @([regex]::Matches((Saved "$n-size"), 'SIZE=(\d+ \d+)') | ForEach-Object { $_.Groups[1].Value })
                $reached = $sizes.Count -eq 2 -and $sizes[1] -eq "24 90"
                if ($c.Tag -eq "git") {
                    Write-Host "INFO ${where}: the resize of the session to 90x24 $(if ($reached) { 'reached the remote terminal (stty size 24 90)' } else { "did NOT reach the remote terminal (stty size: $($sizes -join ', then '); not judged for a program of Git for Windows)" })"
                } elseif ($reached) { Ok "${where}: a resize of the session to 90x24 reaches the remote terminal (stty size 24 90)" } else { Bad "$where resize" "stty size: $($sizes -join ', then '); $(Why $t)" }
                if ($t.Modes.Count -eq 2 -and $t.Modes[0] -eq "true" -and $t.Modes[1] -eq "false" -and $altScreen -match 'ALT-SCREEN-ON' -and $altScreen -notmatch 'show-tty' -and $lastScreen -match 'show-tty' -and $lastScreen -match 'ALT-SCREEN-OFF') {
                    Ok "${where}: the remote program's alternate screen arrives (the mode on, its screen alone; off again, the lines from before are back)"
                } else { Bad "$where alternate screen" "modes $($t.Modes -join ','); $(Why $t)" }
                if ($t.Vt -match '48;2;17;34;51' -and $t.Vt -match '38;5;196') { Ok "${where}: a 24-bit background (17,34,51) and a 256-colour foreground (196) are in the session's cells" } else { Bad "$where colours" "the screen's VT text has no 48;2;17;34;51 or no 38;5;196; $(Why $t)" }
                if ($lastScreen -match [regex]::Escape("ab한글|d")) { Ok "${where}: Hangul from the remote side is two cells wide (ab한글|d)" } else { Bad "$where Hangul" "$(Last-Lines $lastScreen 4); $(Why $t)" }
                if ($lastScreen -match [regex]::Escape("typed=[한글YX]")) { Ok "${where}: Hangul typed, then Left and a letter: the remote shell's line took it as two cells each (typed=[한글YX])" } else { Bad "$where Hangul typed" "$(Last-Lines $lastScreen 4); $(Why $t)" }
            }
            $n = "command-$($c.Tag)"
            $program = @($c.Path, "-F", $c.Config, "-t", "--", "test-b", "$remoteShell -c 'echo `"ran on b: `$TERM_PROGRAM`"; exec sh'")
            $t = Invoke-Session $n $program @("wait-text ran on b: haetty 40000", "type exit\n", "wait-exit 20000")
            if ($t.Exit -eq 0 -and -not $t.Failed) { Ok "$($c.Name): the host's command (-l -c '…' with quotes and a `$) ran on test-b with TERM_PROGRAM; ``exit`` gives the exit status 0" } else { Bad "$($c.Name) command" (Why $t) }
            $t = Invoke-Session "exit3-$($c.Tag)" @($c.Path, "-F", $c.Config, "-t", "--", "test-a", $remoteShell) @("wait-text remote`$ 40000", "type exit 3\n", "wait-exit 20000")
            if ($t.Exit -eq 3) { Ok "$($c.Name): ``exit 3`` in the remote shell is the session's exit status 3 (not a lost connection)" } else { Bad "$($c.Name) exit 3" (Why $t) }

            foreach ($h in $hosts) {
                $n = "drop-$($c.Tag)-$($h.Tag)"
                $ready = "$W\out\$n-ready.txt"
                $program = @($c.Path, "-F", $c.Config, "-t", "--", "test-a", $remoteShell)
                [void](Wait-For { -not @(Get-TestSshdConnection $S).Count } 15000)
                $session = Start-Session $n $program @("wait-text remote`$ 40000", "save $ready", "wait-exit 40000") $h.Env
                $up = Wait-For { (Test-Path -LiteralPath $ready) -and @(Get-TestSshdConnection $S).Count -eq 1 } 45000
                $dropped = if ($up) { Stop-TestSshdConnection $S } else { 0 }
                $t = Complete-Session $session
                if ($dropped -eq 1 -and $t.Exit -eq 255 -and $t.Pty -match $h.Want) {
                    Ok "$($c.Name) in $($h.Name): the drop (the connection's sshd.exe ended by PID and start time): the session's exit status is 255 ($(Last-Lines $t.Vt 1))"
                } else { Bad "$($c.Name) in $($h.Name) drop" "the remote prompt was seen: $up; dropped $dropped; pty '$($t.Pty)'; $(Why $t)" }
            }
            $listener = $null
            try { $listener = Test-TestSshdListener $S } catch {}
            Stop-TestSshdListener $S
            $t = Invoke-Session "refused-$($c.Tag)" @($c.Path, "-F", $c.Config, "-t", "--", "test-a", $remoteShell) @("wait-exit 30000") @{} 100 30 60
            if (-not (Start-TestSshdListener $S)) { throw "ssh.ps1: port $($S.Port) was taken while the listener was down" }
            if ($listener -and $t.Exit -eq 255) { Ok "$($c.Name): a stopped listener: the session's exit status is 255 at once ($(Last-Lines $t.Vt 1))" } else { Bad "$($c.Name) refused" "the listener before: $listener; $(Why $t)" }
        }
    } else {
        foreach ($code in 255, 3, 0) {
            $t = Invoke-Session "fake-$code" @("ssh", "-F", $clients[0].Config, "-t", "--", "test-a", $remoteShell) @("wait-exit 20000") @{ HAETTY_TEST_SSH_EXIT = "$code" }
            if ($t.Exit -eq $code) { Ok "a session whose program is ``ssh`` (a fake that ends with $code): the session's exit status is $code$(if ($code -eq 255) { ', hosts::LOST' })" } else { Bad "fake $code" (Why $t) }
        }
    }
} catch {
    Bad "script error" "$($_.InvocationInfo.ScriptName):$($_.InvocationInfo.ScriptLineNumber): $(Plain $_.Exception.Message)"
    if ($S) { Write-Host "INFO the end of sshd.log: $(Plain ((Get-Content -LiteralPath $S.Log -Tail 6 -ErrorAction SilentlyContinue) -join ' | '))" }
} finally {
    if ($S) {
        $left = @(Stop-TestSshd $S)
        if ($left.Count) { Bad "sshd" "left in the fixture's job: $($left -join ' ')" }
    }
}
$named = [regex]::new([regex]::Escape($W) + '(?![\w.-])', [Text.RegularExpressions.RegexOptions]::IgnoreCase)
$mine = @(foreach ($row in @(Get-CimInstance Win32_Process)) {
        $under = [bool]($row.ExecutablePath -and $row.ExecutablePath.StartsWith("$W\", [StringComparison]::OrdinalIgnoreCase))
        if ($row.ProcessId -eq $PID -or -not ($under -or ($row.CommandLine -and $named.IsMatch($row.CommandLine)))) { continue }
        $proc = Get-Process -Id $row.ProcessId -ErrorAction SilentlyContinue
        $start = $null
        try { $start = $proc.StartTime } catch {}
        if ($start) { [pscustomobject]@{ Id = [int]$row.ProcessId; Start = $start; Name = $row.Name; Under = $under } }
    })
if (-not $mine.Count) { Ok "no process of this run is left (none whose program lies in the run's folder, none whose command line names that folder)" } else { Bad "leftovers" (($mine | ForEach-Object { "$($_.Id) $($_.Name)$(if (-not $_.Under) { ' (its command line names the folder; not stopped here)' })" }) -join ', ') }
foreach ($one in $mine) { if ($one.Under) { [void](Stop-TestSshdProcess $one.Id $one.Start) } }
$secret = @(Get-ChildItem -LiteralPath "$W\out", "$W\state", "$W\rec" -Recurse -File -ErrorAction SilentlyContinue | Where-Object { Select-String -LiteralPath $_.FullName -Pattern 'PRIVATE KEY' -SimpleMatch -Quiet })
if (Test-Path -LiteralPath "$W\gui.log") { if (Select-String -LiteralPath "$W\gui.log" -Pattern 'PRIVATE KEY' -SimpleMatch -Quiet) { $secret += Get-Item "$W\gui.log" } }
if (-not $secret.Count) { Ok "no key material in the screens, traces, records and logs the run wrote" } else { Bad "key material" (($secret | ForEach-Object { $_.Name }) -join ', ') }
Write-Host "TOTAL ssh.ps1: $script:P passed, $script:F failed"
Exit-HaettyHeavy
Complete-HaettyRun $script:F
exit $script:F
